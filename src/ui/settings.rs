//! The preferences dialog (`AdwPreferencesDialog`).

use std::rc::Rc;

use adw::prelude::*;
use gtk::gio;

use crate::app::App;
use crate::config::{self, ModelType};
use crate::render::animation::ANIMATION_LIST;

/// Build and present the preferences dialog. `on_folder_changed` is invoked when
/// the skins folder is reselected so the window can re-point the library.
pub fn present(app: &App, parent: &impl IsA<gtk::Widget>, on_folder_changed: Rc<dyn Fn()>) {
    let dialog = adw::PreferencesDialog::new();
    dialog.set_title("Настройки");

    let page = adw::PreferencesPage::new();
    page.set_title("Общие");
    page.set_icon_name(Some("preferences-system-symbolic"));

    page.add(&library_group(app, parent, on_folder_changed));
    page.add(&appearance_group(app));
    page.add(&export_group(app, parent));
    page.add(&defaults_group(app));

    dialog.add(&page);
    dialog.present(Some(parent));
}

fn library_group(app: &App, parent: &impl IsA<gtk::Widget>, on_folder_changed: Rc<dyn Fn()>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::new();
    group.set_title("Библиотека");

    let row = adw::ActionRow::builder()
        .title("Папка со скинами")
        .subtitle(folder_subtitle(&app.settings.string("skins-folder")))
        .build();
    let button = gtk::Button::from_icon_name("folder-open-symbolic");
    button.add_css_class("flat");
    button.set_valign(gtk::Align::Center);
    button.set_tooltip_text(Some("Выбрать папку"));
    row.add_suffix(&button);
    row.set_activatable_widget(Some(&button));

    button.connect_clicked({
        let app = app.clone();
        let parent = parent.clone().upcast::<gtk::Widget>();
        let row = row.clone();
        let on_folder_changed = on_folder_changed.clone();
        move |_| {
            let dialog = gtk::FileDialog::builder().title("Папка со скинами").build();
            let window = parent.root().and_downcast::<gtk::Window>();
            let app = app.clone();
            let row = row.clone();
            let on_folder_changed = on_folder_changed.clone();
            dialog.select_folder(window.as_ref(), gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res {
                    if let Some(path) = file.path() {
                        let s = path.to_string_lossy().to_string();
                        let _ = app.settings.set_string("skins-folder", &s);
                        row.set_subtitle(folder_subtitle(&s));
                        on_folder_changed();
                    }
                }
            });
        }
    });

    group.add(&row);
    group
}

fn appearance_group(app: &App) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::new();
    group.set_title("Внешний вид");

    // Background color.
    let color_row = adw::ActionRow::builder().title("Цвет фона предпросмотра").build();
    let color_btn = gtk::ColorDialogButton::new(Some(gtk::ColorDialog::new()));
    color_btn.set_valign(gtk::Align::Center);
    color_btn.set_rgba(&config::parse_rgba(&app.settings.string("bg-color")));
    color_btn.connect_rgba_notify({
        let settings = app.settings.clone();
        move |btn| {
            let _ = settings.set_string("bg-color", &config::rgba_to_hex(&btn.rgba()));
        }
    });
    color_row.add_suffix(&color_btn);
    group.add(&color_row);

    // Model type.
    let model_store = gtk::StringList::new(&["Авто", "Classic", "Slim"]);
    let model_row = adw::ComboRow::builder().title("Тип модели по умолчанию").model(&model_store).build();
    model_row.set_selected(match app.model_default() {
        ModelType::Auto => 0,
        ModelType::Classic => 1,
        ModelType::Slim => 2,
    });
    model_row.connect_selected_notify({
        let settings = app.settings.clone();
        move |row| {
            let nick = match row.selected() {
                1 => "classic",
                2 => "slim",
                _ => "auto",
            };
            let _ = settings.set_string("model-type", nick);
        }
    });
    group.add(&model_row);

    // Overlay toggle.
    let overlay_row = adw::SwitchRow::builder().title("Показывать второй слой (overlay)").build();
    app.settings.bind("show-overlay", &overlay_row, "active").build();
    group.add(&overlay_row);

    group
}

fn export_group(app: &App, parent: &impl IsA<gtk::Widget>) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::new();
    group.set_title("Экспорт");

    let row = adw::ActionRow::builder()
        .title("Папка сохранения рендеров")
        .subtitle(folder_subtitle(&app.settings.string("render-folder")))
        .build();
    let button = gtk::Button::from_icon_name("folder-open-symbolic");
    button.add_css_class("flat");
    button.set_valign(gtk::Align::Center);
    row.add_suffix(&button);
    row.set_activatable_widget(Some(&button));
    button.connect_clicked({
        let app = app.clone();
        let parent = parent.clone().upcast::<gtk::Widget>();
        let row = row.clone();
        move |_| {
            let dialog = gtk::FileDialog::builder().title("Папка рендеров").build();
            let window = parent.root().and_downcast::<gtk::Window>();
            let app = app.clone();
            let row = row.clone();
            dialog.select_folder(window.as_ref(), gio::Cancellable::NONE, move |res| {
                if let Ok(file) = res {
                    if let Some(path) = file.path() {
                        let s = path.to_string_lossy().to_string();
                        let _ = app.settings.set_string("render-folder", &s);
                        row.set_subtitle(folder_subtitle(&s));
                    }
                }
            });
        }
    });
    group.add(&row);

    let adj = gtk::Adjustment::new(
        app.settings.int("export-resolution") as f64,
        256.0,
        4096.0,
        64.0,
        256.0,
        0.0,
    );
    let res_row = adw::SpinRow::builder()
        .title("Разрешение PNG (px)")
        .adjustment(&adj)
        .build();
    res_row.connect_value_notify({
        let settings = app.settings.clone();
        move |row| {
            let _ = settings.set_int("export-resolution", row.value() as i32);
        }
    });
    group.add(&res_row);

    group
}

fn defaults_group(app: &App) -> adw::PreferencesGroup {
    let group = adw::PreferencesGroup::new();
    group.set_title("По умолчанию");

    let store = gtk::StringList::new(&ANIMATION_LIST.iter().map(|(_, l)| *l).collect::<Vec<_>>());
    let row = adw::ComboRow::builder().title("Анимация по умолчанию").model(&store).build();
    let cur = app.settings.string("default-animation");
    let idx = ANIMATION_LIST.iter().position(|(id, _)| *id == cur).unwrap_or(0);
    row.set_selected(idx as u32);
    row.connect_selected_notify({
        let settings = app.settings.clone();
        move |row| {
            if let Some((id, _)) = ANIMATION_LIST.get(row.selected() as usize) {
                let _ = settings.set_string("default-animation", id);
            }
        }
    });
    group.add(&row);

    group
}

fn folder_subtitle(path: &str) -> &str {
    if path.is_empty() {
        "Не выбрана"
    } else {
        path
    }
}
