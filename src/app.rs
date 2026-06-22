//! Shared application state: GSettings, the skin library, and the live GL
//! render context (created once the preview's GLArea is realized).

use std::cell::{Cell, RefCell};
use std::collections::{HashMap, VecDeque};
use std::rc::Rc;
use std::time::{Duration, Instant};

use gtk::gdk;
use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use crate::config::{ModelType, SortMode};
use crate::data::library::Library;
use crate::data::skin_object::SkinObject;
use crate::render::gl_area::Renderer;
use crate::render::thumbnail;

/// The shared GL resources, available after the preview GLArea realizes.
pub struct RenderCtx {
    pub gl_context: gdk::GLContext,
    /// Dedicated renderer used for offscreen thumbnail passes.
    pub thumb: Renderer,
}

pub struct AppState {
    pub settings: gio::Settings,
    pub library: Rc<Library>,
    pub render: RefCell<Option<RenderCtx>>,
    /// In-memory thumbnail cache (path -> (mtime, texture)) so grid reflow and
    /// scrolling never touch the disk or re-decode PNGs.
    pub thumb_cache: RefCell<HashMap<String, (i64, gdk::Texture)>>,
    /// Thumbnails requested before the GL context was ready: (picture, path, mtime).
    pub pending_thumbs: RefCell<VecDeque<(gtk::Picture, String, i64)>>,
    /// Background prefetch queue (path, mtime) rendered in idle batches.
    prefetch: RefCell<VecDeque<(String, i64)>>,
    prefetch_running: Cell<bool>,
    /// Background GL work is kept away from latency-sensitive redraws.
    background_paused_until: Cell<Instant>,
}

pub type App = Rc<AppState>;

impl AppState {
    pub fn new(settings: gio::Settings) -> App {
        Rc::new(AppState {
            settings,
            library: Rc::new(Library::new()),
            render: RefCell::new(None),
            thumb_cache: RefCell::new(HashMap::new()),
            pending_thumbs: RefCell::new(VecDeque::new()),
            prefetch: RefCell::new(VecDeque::new()),
            prefetch_running: Cell::new(false),
            background_paused_until: Cell::new(Instant::now()),
        })
    }

    pub fn model_default(&self) -> ModelType {
        match self.settings.enum_("model-type") {
            1 => ModelType::Classic,
            2 => ModelType::Slim,
            _ => ModelType::Auto,
        }
    }

    pub fn sort_mode(&self) -> SortMode {
        match self.settings.enum_("sort-mode") {
            1 => SortMode::NameDesc,
            2 => SortMode::DateNew,
            3 => SortMode::DateOld,
            _ => SortMode::NameAsc,
        }
    }

    pub fn show_overlay(&self) -> bool {
        self.settings.boolean("show-overlay")
    }

    pub fn bg_color(&self) -> gdk::RGBA {
        crate::config::parse_rgba(&self.settings.string("bg-color"))
    }

    /// Fill a grid cell from memory, or queue all I/O and GL work for later.
    pub fn request_thumb(self: &App, picture: &gtk::Picture, path: &str, mtime: i64) {
        // 1. Memory cache — instant on rebind.
        if let Some((m, tex)) = self.thumb_cache.borrow().get(path) {
            if *m == mtime {
                picture.set_paintable(Some(tex));
                return;
            }
        }

        // Disk reads, PNG decoding and live rendering must never happen from
        // GtkGridView's bind callback. Binding runs during layout/reflow, so
        // even a disk-cache hit used to make resizing visibly stall.
        picture.set_paintable(gdk::Paintable::NONE);
        let mut pending = self.pending_thumbs.borrow_mut();
        // A recycled grid cell only needs its most recent request.
        pending.retain(|(p, _, _)| p != picture);
        pending.push_back((picture.clone(), path.to_string(), mtime));
        drop(pending);
        self.start_thumb_worker();
    }

    /// Install the GL context and render any thumbnails that were waiting.
    pub fn set_render_ctx(self: &App, ctx: RenderCtx) {
        *self.render.borrow_mut() = Some(ctx);
        self.schedule_prefetch();
    }

    /// Enqueue every library item that isn't cached yet, and start rendering them
    /// in small idle batches so the main loop stays responsive.
    pub fn schedule_prefetch(self: &App) {
        {
            let cache = self.thumb_cache.borrow();
            let mut q = self.prefetch.borrow_mut();
            let store = self.library.store();
            for i in 0..store.n_items() {
                if let Some(o) = store.item(i).and_downcast::<SkinObject>() {
                    let p = o.path();
                    let fresh = matches!(cache.get(&p), Some((m, _)) if *m == o.modified());
                    let queued = q.iter().any(|(qp, _)| *qp == p);
                    if !fresh && !queued {
                        q.push_back((p, o.modified()));
                    }
                }
            }
        }

        self.start_thumb_worker();
    }

    fn start_thumb_worker(self: &App) {
        if self.prefetch_running.get() || self.render.borrow().is_none() {
            return;
        }
        self.prefetch_running.set(true);
        let app = self.clone();
        // Rate limiting gives GTK a chance to present frames between the
        // necessarily synchronous GL readbacks used for thumbnails.
        glib::timeout_add_local(Duration::from_millis(32), move || app.prefetch_step());
    }

    fn prefetch_step(self: &App) -> glib::ControlFlow {
        let model = self.model_default();
        let overlay = self.show_overlay();

        // No thumbnail work (including visible-cell cache reads) may interrupt
        // resize or pointer interaction. The queued cells are filled as soon
        // as the short interaction grace period expires.
        if Instant::now() < self.background_paused_until.get() {
            return glib::ControlFlow::Continue;
        }

        // Visible cells have priority over speculative background prefetch.
        if let Some((picture, path, mtime)) = self.pending_thumbs.borrow_mut().pop_front() {
            if let Some((m, tex)) = self.thumb_cache.borrow().get(&path) {
                if *m == mtime {
                    picture.set_paintable(Some(tex));
                    return glib::ControlFlow::Continue;
                }
            }
            if let Some(ctx) = self.render.borrow_mut().as_mut() {
                ctx.gl_context.make_current();
                if let Ok(bytes) = std::fs::read(&path) {
                    if let Some(tex) = thumbnail::load_cached(&bytes, model, overlay) {
                        self.thumb_cache
                            .borrow_mut()
                            .insert(path, (mtime, tex.clone()));
                        picture.set_paintable(Some(&tex));
                        return glib::ControlFlow::Continue;
                    }
                    if let Ok(tex) = thumbnail::render_and_cache(&mut ctx.thumb, &bytes, model, overlay) {
                        self.thumb_cache.borrow_mut().insert(path, (mtime, tex.clone()));
                        picture.set_paintable(Some(&tex));
                    }
                }
            }
            return glib::ControlFlow::Continue;
        }

        while let Some((path, mtime)) = self.prefetch.borrow_mut().pop_front() {
            let fresh = matches!(self.thumb_cache.borrow().get(&path), Some((m, _)) if *m == mtime);
            if fresh {
                continue;
            }
            if let Some(ctx) = self.render.borrow_mut().as_mut() {
                ctx.gl_context.make_current();
                if let Ok(bytes) = std::fs::read(&path) {
                    if let Some(tex) = thumbnail::load_cached(&bytes, model, overlay) {
                        self.thumb_cache.borrow_mut().insert(path, (mtime, tex));
                        return glib::ControlFlow::Continue;
                    }
                    if let Ok(tex) = thumbnail::render_and_cache(&mut ctx.thumb, &bytes, model, overlay) {
                        self.thumb_cache.borrow_mut().insert(path, (mtime, tex));
                    }
                }
            }
            return glib::ControlFlow::Continue;
        }

        if self.pending_thumbs.borrow().is_empty() {
            self.prefetch_running.set(false);
            glib::ControlFlow::Break
        } else {
            glib::ControlFlow::Continue
        }
    }

    /// Postpone all thumbnail work after latency-sensitive input.
    pub fn pause_background_work(&self) {
        self.background_paused_until.set(Instant::now() + Duration::from_millis(180));
    }
}
