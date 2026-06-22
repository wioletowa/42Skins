//! The main window: adaptive layout that is a resizable `GtkPaned` in wide mode
//! and an `AdwNavigationView` in narrow mode, switched via an `AdwBreakpoint`.

use std::cell::Cell;
use std::path::Path;
use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;
use gtk::glib;

use crate::app::App;
use crate::data::skin_object::SkinObject;
use crate::ui::{about, grid, preview, settings};

pub fn build(adw_app: &adw::Application, app: &App) -> adw::ApplicationWindow {
    let window = adw::ApplicationWindow::builder()
        .application(adw_app)
        .title("42skins")
        .default_width(app.settings.int("window-width").max(360))
        .default_height(app.settings.int("window-height").max(480))
        .width_request(360)
        .height_request(480)
        .build();

    let toast_overlay = adw::ToastOverlay::new();
    window.set_content(Some(&toast_overlay));

    // --- Build the two reusable panels ---
    let preview = Rc::new(preview::build(app, toast_overlay.clone()));
    let preview_widget = preview.root().clone();

    // Folder picker shared by the empty state and first-run flow.
    let apply_folder: Rc<dyn Fn(&str)> = {
        let app = app.clone();
        Rc::new(move |path: &str| {
            app.library.set_folder(Path::new(path));
        })
    };

    let on_choose_folder: Rc<dyn Fn()> = {
        let app = app.clone();
        let window = window.clone();
        let apply_folder = apply_folder.clone();
        Rc::new(move || {
            let dialog = gtk::FileDialog::builder().title("Папка со скинами").build();
            let app = app.clone();
            let apply_folder = apply_folder.clone();
            dialog.select_folder(Some(&window), gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res {
                    if let Some(path) = file.path() {
                        let s = path.to_string_lossy().to_string();
                        let _ = app.settings.set_string("skins-folder", &s);
                        apply_folder(&s);
                    }
                }
            });
        })
    };

    let skin_grid = grid::build(app, on_choose_folder);
    let grid_widget = skin_grid.root.clone();
    let selection = skin_grid.selection.clone();

    // --- Menu + window actions ---
    let menu = gio::Menu::new();
    menu.append(Some("Настройки"), Some("win.settings"));
    menu.append(Some("О программе"), Some("win.about"));

    let settings_action = gio::SimpleAction::new("settings", None);
    settings_action.connect_activate({
        let app = app.clone();
        let window = window.clone();
        let apply_folder = apply_folder.clone();
        move |_, _| {
            let app2 = app.clone();
            let on_folder_changed: Rc<dyn Fn()> = {
                let apply_folder = apply_folder.clone();
                let app = app2.clone();
                Rc::new(move || apply_folder(&app.settings.string("skins-folder")))
            };
            settings::present(&app, &window, on_folder_changed);
        }
    });
    window.add_action(&settings_action);

    let about_action = gio::SimpleAction::new("about", None);
    about_action.connect_activate({
        let window = window.clone();
        move |_, _| about::present(&window)
    });
    window.add_action(&about_action);

    let make_menu_button = || {
        let btn = gtk::MenuButton::new();
        btn.set_icon_name("open-menu-symbolic");
        btn.set_menu_model(Some(&menu));
        btn.set_tooltip_text(Some("Главное меню"));
        btn
    };

    // --- Wide layout: header + GtkPaned ---
    let paned = gtk::Paned::new(gtk::Orientation::Horizontal);
    paned.set_shrink_start_child(false);
    paned.set_shrink_end_child(false);
    paned.set_resize_start_child(true);
    paned.set_resize_end_child(true);
    paned.set_position(app.settings.int("paned-position").max(120));
    // Position is persisted on close (see connect_close_request) rather than on
    // every motion event, to avoid GSettings write storms while dragging.

    let header_wide = adw::HeaderBar::new();
    header_wide.pack_end(&make_menu_button());
    let wide_root = adw::ToolbarView::new();
    wide_root.add_top_bar(&header_wide);
    wide_root.set_content(Some(&paned));

    // --- Narrow layout: AdwNavigationView with grid + preview pages ---
    let grid_page_content = adw::ToolbarView::new();
    let header_grid = adw::HeaderBar::new();
    header_grid.pack_end(&make_menu_button());
    grid_page_content.add_top_bar(&header_grid);
    let grid_page = adw::NavigationPage::builder()
        .title("42skins")
        .child(&grid_page_content)
        .build();

    let preview_page_content = adw::ToolbarView::new();
    preview_page_content.add_top_bar(&adw::HeaderBar::new());
    let preview_page = adw::NavigationPage::builder()
        .title("Предпросмотр")
        .child(&preview_page_content)
        .build();

    let nav = adw::NavigationView::new();

    let is_narrow = Rc::new(Cell::new(false));

    // --- Layout switchers (reparent grid/preview between containers) ---
    let set_wide: Rc<dyn Fn()> = {
        let (paned, grid_widget, preview_widget) = (paned.clone(), grid_widget.clone(), preview_widget.clone());
        let (grid_page_content, preview_page_content) = (grid_page_content.clone(), preview_page_content.clone());
        let (toast_overlay, wide_root, is_narrow) = (toast_overlay.clone(), wide_root.clone(), is_narrow.clone());
        Rc::new(move || {
            preview_page_content.set_content(gtk::Widget::NONE);
            grid_page_content.set_content(gtk::Widget::NONE);
            paned.set_start_child(Some(&grid_widget));
            paned.set_end_child(Some(&preview_widget));
            toast_overlay.set_child(Some(&wide_root));
            is_narrow.set(false);
        })
    };

    let set_narrow: Rc<dyn Fn()> = {
        let (paned, grid_widget) = (paned.clone(), grid_widget.clone());
        let (grid_page_content, grid_page, nav) = (grid_page_content.clone(), grid_page.clone(), nav.clone());
        let (toast_overlay, is_narrow) = (toast_overlay.clone(), is_narrow.clone());
        Rc::new(move || {
            paned.set_start_child(gtk::Widget::NONE);
            paned.set_end_child(gtk::Widget::NONE);
            grid_page_content.set_content(Some(&grid_widget));
            nav.replace(std::slice::from_ref(&grid_page));
            toast_overlay.set_child(Some(&nav));
            is_narrow.set(true);
        })
    };

    // Start wide; the breakpoint will switch to narrow if needed.
    set_wide();

    // --- Selection -> preview wiring ---
    selection.connect_selected_item_notify({
        let preview = preview.clone();
        let settings = app.settings.clone();
        let is_narrow = is_narrow.clone();
        let nav = nav.clone();
        let preview_page = preview_page.clone();
        let preview_page_content = preview_page_content.clone();
        let preview_widget = preview_widget.clone();
        move |sel| {
            let Some(obj) = sel.selected_item().and_downcast::<SkinObject>() else { return };
            let path = obj.path();
            preview.selection_loaded(&path);
            let _ = settings.set_string("last-skin", &path);

            if is_narrow.get() && nav.visible_page().as_ref() != Some(&preview_page) {
                preview_page_content.set_content(Some(&preview_widget));
                nav.push(&preview_page);
            }
        }
    });

    // --- Breakpoint at 600px ---
    let breakpoint = adw::Breakpoint::new(adw::BreakpointCondition::new_length(
        adw::BreakpointConditionLengthType::MaxWidth,
        600.0,
        adw::LengthUnit::Px,
    ));
    breakpoint.connect_apply({
        let set_narrow = set_narrow.clone();
        move |_| set_narrow()
    });
    breakpoint.connect_unapply({
        let set_wide = set_wide.clone();
        move |_| set_wide()
    });
    window.add_breakpoint(breakpoint);

    // --- Persist window geometry ---
    window.connect_close_request({
        let settings = app.settings.clone();
        let paned = paned.clone();
        move |w| {
            let _ = settings.set_int("window-width", w.default_width());
            let _ = settings.set_int("window-height", w.default_height());
            if paned.position() > 0 {
                let _ = settings.set_int("paned-position", paned.position());
            }
            glib::Propagation::Proceed
        }
    });

    // --- Initial library load + restore last skin ---
    // Re-run background thumbnail prefetch whenever the library changes
    // (auto-load adds/removes files).
    app.library.store().connect_items_changed({
        let app = app.clone();
        move |_, _, _, _| app.schedule_prefetch()
    });

    let folder = app.settings.string("skins-folder");
    if !folder.is_empty() && Path::new(folder.as_str()).is_dir() {
        app.library.set_folder(Path::new(folder.as_str()));
        restore_selection(app, &selection);
        app.schedule_prefetch();
    }

    window
}

/// Select the last-viewed skin, falling back to the first item.
fn restore_selection(app: &App, selection: &gtk::SingleSelection) {
    let last = app.settings.string("last-skin");
    if !last.is_empty() {
        grid::select_path(selection, &last);
    }
    if selection.selected() == u32::MAX {
        if let Some(model) = selection.model() {
            if model.n_items() > 0 {
                selection.set_selected(0);
            }
        }
    }
}
