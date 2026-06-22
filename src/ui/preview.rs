//! The 3D preview panel: a live `GtkGLArea`, an animation dropdown, an orbital
//! camera, and the "Render to PNG" export action.

use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Instant;

use adw::prelude::*;
use gtk::gdk;
use gtk::gio;
use gtk::glib;

use crate::app::{App, RenderCtx};
use crate::render::animation::{self, Animation, ANIMATION_LIST};
use crate::render::gl_area::{Camera, Renderer};
use crate::render::skeleton::Pose;
use crate::render::skin::SkinImage;

pub struct Preview {
    pub root: gtk::Box,
    inner: Rc<Inner>,
}

struct Inner {
    app: App,
    area: gtk::GLArea,
    renderer: RefCell<Option<Renderer>>,
    camera: Cell<Camera>,
    drag_base: Cell<Camera>,
    anim: Cell<Animation>,
    start: Cell<Instant>,
    skin_path: RefCell<Option<String>>,
    toast: adw::ToastOverlay,
    /// Cached appearance settings so the render loop never touches GSettings.
    bg: Cell<(f32, f32, f32, f32)>,
    overlay: Cell<bool>,
}

impl Preview {
    pub fn selection_loaded(&self, path: &str) {
        self.inner.load_skin(path);
    }

    pub fn root(&self) -> &gtk::Box {
        &self.root
    }
}

pub fn build(app: &App, toast: adw::ToastOverlay) -> Preview {
    let area = gtk::GLArea::new();
    area.set_has_depth_buffer(true);
    area.set_required_version(3, 3);
    area.set_auto_render(false);
    area.set_hexpand(true);
    area.set_vexpand(true);

    let anim_init = Animation::from_id(&app.settings.string("default-animation"));
    let bg_init = app.bg_color();

    let inner = Rc::new(Inner {
        app: app.clone(),
        area: area.clone(),
        renderer: RefCell::new(None),
        camera: Cell::new(Camera::default()),
        drag_base: Cell::new(Camera::default()),
        anim: Cell::new(anim_init),
        start: Cell::new(Instant::now()),
        skin_path: RefCell::new(None),
        toast,
        bg: Cell::new((bg_init.red(), bg_init.green(), bg_init.blue(), bg_init.alpha())),
        overlay: Cell::new(app.show_overlay()),
    });

    // Keep the cached appearance settings in sync, redrawing on change.
    app.settings.connect_changed(Some("bg-color"), {
        let inner = inner.clone();
        move |_, _| {
            let c = inner.app.bg_color();
            inner.bg.set((c.red(), c.green(), c.blue(), c.alpha()));
            inner.area.queue_render();
        }
    });
    app.settings.connect_changed(Some("show-overlay"), {
        let inner = inner.clone();
        move |_, _| {
            inner.overlay.set(inner.app.show_overlay());
            inner.area.queue_render();
        }
    });

    // --- GL realize: build the glow context + renderers ---
    area.connect_realize({
        let inner = inner.clone();
        move |area| {
            area.make_current();
            if let Some(err) = area.error() {
                glib::g_warning!("skins42", "GL realize error: {err}");
                return;
            }
            let gl = unsafe {
                glow::Context::from_loader_function(|s| epoxy::get_proc_addr(s) as *const _)
            };
            let gl = Rc::new(gl);

            match (Renderer::new(gl.clone()), Renderer::new(gl.clone())) {
                (Ok(preview_r), Ok(thumb_r)) => {
                    *inner.renderer.borrow_mut() = Some(preview_r);
                    if let Some(ctx) = area.context() {
                        inner.app.set_render_ctx(RenderCtx { gl_context: ctx, thumb: thumb_r });
                    }
                    // Load whatever skin is pending.
                    let pending = inner.skin_path.borrow().clone();
                    if let Some(p) = pending {
                        inner.load_skin(&p);
                    }
                }
                (Err(e), _) | (_, Err(e)) => {
                    glib::g_warning!("skins42", "renderer init failed: {e}");
                }
            }
        }
    });

    // --- Render ---
    area.connect_render({
        let inner = inner.clone();
        move |area, _ctx| {
            let scale = area.scale_factor();
            let w = (area.width() * scale).max(1);
            let h = (area.height() * scale).max(1);
            let pose = inner.current_pose();
            let mats = pose.matrices();
            if let Some(r) = inner.renderer.borrow().as_ref() {
                r.draw(w, h, &inner.camera.get(), &mats, Some(inner.bg.get()), inner.overlay.get());
            }
            glib::Propagation::Stop
        }
    });

    area.connect_resize({
        let inner = inner.clone();
        move |_, _, _| inner.app.pause_background_work()
    });

    // --- Animation ticker: redraw only while a dynamic animation plays ---
    area.add_tick_callback({
        let inner = inner.clone();
        move |area, _clock| {
            if inner.anim.get().is_dynamic() {
                area.queue_render();
            }
            glib::ControlFlow::Continue
        }
    });

    // --- Orbital camera: drag to rotate ---
    let drag = gtk::GestureDrag::new();
    drag.connect_drag_begin({
        let inner = inner.clone();
        move |_, _, _| {
            inner.app.pause_background_work();
            inner.drag_base.set(inner.camera.get());
        }
    });
    drag.connect_drag_update({
        let inner = inner.clone();
        move |_, dx, dy| {
            inner.app.pause_background_work();
            let base = inner.drag_base.get();
            let mut c = base;
            c.yaw = base.yaw + dx as f32 * 0.01;
            c.pitch = (base.pitch + dy as f32 * 0.01).clamp(-1.4, 1.4);
            inner.camera.set(c);
            inner.area.queue_render();
        }
    });
    area.add_controller(drag);

    // --- Zoom with scroll wheel ---
    let scroll = gtk::EventControllerScroll::new(gtk::EventControllerScrollFlags::VERTICAL);
    scroll.connect_scroll({
        let inner = inner.clone();
        move |_, _dx, dy| {
            inner.app.pause_background_work();
            let mut c = inner.camera.get();
            c.distance = (c.distance + dy as f32 * 4.0).clamp(20.0, 160.0);
            inner.camera.set(c);
            inner.area.queue_render();
            glib::Propagation::Stop
        }
    });
    area.add_controller(scroll);

    // --- Toolbar: render button + reset + animation dropdown ---
    let render_btn = gtk::Button::from_icon_name("camera-photo-symbolic");
    render_btn.set_tooltip_text(Some("Рендер в PNG"));
    render_btn.add_css_class("flat");
    render_btn.connect_clicked({
        let inner = inner.clone();
        move |_| inner.export_png()
    });

    let reset_btn = gtk::Button::from_icon_name("view-restore-symbolic");
    reset_btn.set_tooltip_text(Some("Сбросить камеру"));
    reset_btn.add_css_class("flat");
    reset_btn.connect_clicked({
        let inner = inner.clone();
        move |_| {
            inner.camera.set(Camera::default());
            inner.area.queue_render();
        }
    });

    let anim_store = gtk::StringList::new(&ANIMATION_LIST.iter().map(|(_, l)| *l).collect::<Vec<_>>());
    let anim_dd = gtk::DropDown::builder().model(&anim_store).build();
    let init_idx = ANIMATION_LIST.iter().position(|(id, _)| *id == anim_init.id()).unwrap_or(0);
    anim_dd.set_selected(init_idx as u32);
    anim_dd.connect_selected_notify({
        let inner = inner.clone();
        move |dd| {
            if let Some((id, _)) = ANIMATION_LIST.get(dd.selected() as usize) {
                let a = Animation::from_id(id);
                inner.anim.set(a);
                inner.start.set(Instant::now());
                let _ = inner.app.settings.set_string("default-animation", id);
                inner.area.queue_render();
            }
        }
    });

    let toolbar = gtk::Box::new(gtk::Orientation::Horizontal, 6);
    toolbar.set_margin_start(8);
    toolbar.set_margin_end(8);
    toolbar.set_margin_top(8);
    toolbar.set_margin_bottom(8);
    toolbar.append(&render_btn);
    toolbar.append(&reset_btn);
    let spacer = gtk::Box::new(gtk::Orientation::Horizontal, 0);
    spacer.set_hexpand(true);
    toolbar.append(&spacer);
    toolbar.append(&gtk::Label::new(Some("Анимация:")));
    toolbar.append(&anim_dd);

    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&toolbar);
    root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    root.append(&area);

    Preview { root, inner }
}

impl Inner {
    fn elapsed(&self) -> f32 {
        self.start.get().elapsed().as_secs_f32()
    }

    fn current_pose(&self) -> Pose {
        let t = if self.anim.get().is_dynamic() { self.elapsed() } else { 0.0 };
        animation::evaluate(self.anim.get(), t)
    }

    fn load_skin(&self, path: &str) {
        *self.skin_path.borrow_mut() = Some(path.to_string());
        let Some(area_ctx) = self.area.context() else { return };
        area_ctx.make_current();
        let model = self.app.model_default();
        match SkinImage::load(std::path::Path::new(path)) {
            Ok(skin) => {
                if let Some(r) = self.renderer.borrow_mut().as_mut() {
                    r.set_skin(&skin, model);
                }
                self.area.queue_render();
            }
            Err(e) => glib::g_warning!("skins42", "failed to load skin {path}: {e}"),
        }
    }

    fn export_png(&self) {
        let Some(path) = self.skin_path.borrow().clone() else {
            self.notify("Сначала выберите скин", None);
            return;
        };
        let Some(ctx) = self.area.context() else { return };
        ctx.make_current();

        let target = self.app.settings.int("export-resolution").clamp(256, 4096) as u32;
        let ssaa = 2u32;
        let pose = self.current_pose();
        let mats = pose.matrices();
        let cam = self.camera.get();
        let overlay = self.app.show_overlay();

        let render = |res: u32| -> Option<image::RgbaImage> {
            let big = (res * ssaa) as i32;
            let r = self.renderer.borrow();
            let r = r.as_ref()?;
            let img = r.render_to_image(big, big, &cam, &mats, None, overlay).ok()?;
            Some(image::imageops::resize(&img, res, res, image::imageops::FilterType::Lanczos3))
        };

        // Render, then keep file weight within ~2 MB by stepping resolution down.
        let mut res = target;
        let (img, png) = loop {
            let Some(img) = render(res) else {
                self.notify("Не удалось отрендерить", None);
                return;
            };
            let mut buf = std::io::Cursor::new(Vec::new());
            if img.write_to(&mut buf, image::ImageFormat::Png).is_err() {
                self.notify("Ошибка кодирования PNG", None);
                return;
            }
            let bytes = buf.into_inner();
            if bytes.len() <= 2 * 1024 * 1024 || res <= 256 {
                break (img, bytes);
            }
            res = (res as f32 * 0.8) as u32;
        };

        // Destination folder.
        let folder = self.render_folder();
        if std::fs::create_dir_all(&folder).is_err() {
            self.notify("Не удалось создать папку рендеров", None);
            return;
        }
        let name = std::path::Path::new(&path)
            .file_stem()
            .and_then(|s| s.to_str())
            .unwrap_or("skin")
            .to_string();
        let stamp = glib::DateTime::now_local()
            .and_then(|d| d.format("%Y%m%d-%H%M%S"))
            .map(|s| s.to_string())
            .unwrap_or_default();
        let filename = format!("{name}_{}_{stamp}.png", self.anim.get().id());
        let out = folder.join(&filename);

        if std::fs::write(&out, &png).is_err() {
            self.notify("Не удалось сохранить файл", None);
            return;
        }

        // Copy to clipboard.
        if let Some(display) = gdk::Display::default() {
            let tex = crate::render::thumbnail::texture_from_image(&img);
            display.clipboard().set_texture(&tex);
        }

        self.notify("Рендер сохранён и скопирован", Some(folder));
    }

    fn render_folder(&self) -> std::path::PathBuf {
        let s = self.app.settings.string("render-folder");
        if !s.is_empty() {
            std::path::PathBuf::from(s.as_str())
        } else {
            let dir = glib::user_special_dir(glib::UserDirectory::Pictures)
                .unwrap_or_else(glib::home_dir)
                .join("42skins");
            let _ = self.app.settings.set_string("render-folder", &dir.to_string_lossy());
            dir
        }
    }

    fn notify(&self, text: &str, open_folder: Option<std::path::PathBuf>) {
        let toast = adw::Toast::new(text);
        if let Some(folder) = open_folder {
            toast.set_button_label(Some("Открыть папку"));
            let action = format!("app.open-folder::{}", folder.to_string_lossy());
            // Use a direct callback instead of an action target for simplicity.
            toast.set_button_label(Some("Открыть папку"));
            let _ = action;
            toast.connect_button_clicked(move |_| {
                let file = gio::File::for_path(&folder);
                let launcher = gtk::FileLauncher::new(Some(&file));
                launcher.launch(gtk::Window::NONE, gio::Cancellable::NONE, |_| {});
            });
        }
        self.toast.add_toast(toast);
    }
}
