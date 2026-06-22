//! 42skins — Minecraft skin viewer with 3D preview and animations.
//! Wayland-only; rendering via GtkGLArea + glow.

mod app;
mod config;
mod data;
mod render;
mod ui;

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use crate::app::AppState;
use crate::config::APP_ID;

fn main() -> glib::ExitCode {
    // Wayland only: force the GDK backend and fail cleanly if unavailable.
    std::env::set_var("GDK_BACKEND", "wayland");
    if std::env::var_os("WAYLAND_DISPLAY").is_none() && std::env::var_os("WAYLAND_SOCKET").is_none() {
        eprintln!("42skins: требуется Wayland-сессия (X11 не поддерживается).");
        return glib::ExitCode::FAILURE;
    }

    // Locate the locally compiled GSettings schema when not installed.
    if std::env::var_os("GSETTINGS_SCHEMA_DIR").is_none() {
        std::env::set_var("GSETTINGS_SCHEMA_DIR", env!("SKINS42_SCHEMA_DIR"));
    }

    let application = adw::Application::builder().application_id(APP_ID).build();

    application.connect_startup(|_| load_epoxy());

    application.connect_activate(|adw_app| {
        if let Some(win) = adw_app.active_window() {
            win.present();
            return;
        }
        let settings = gio::Settings::new(APP_ID);
        let state = AppState::new(settings);
        let window = ui::window::build(adw_app, &state);
        window.present();
    });

    application.run()
}

/// Wire up libepoxy as the GL function loader for glow.
fn load_epoxy() {
    let lib = unsafe {
        libloading::Library::new("libepoxy.so.0")
            .or_else(|_| libloading::Library::new("libepoxy.so"))
            .expect("libepoxy not found")
    };
    let lib: &'static libloading::Library = Box::leak(Box::new(lib));

    epoxy::load_with(move |name| {
        let cname = std::ffi::CString::new(name).unwrap();
        unsafe {
            lib.get::<*const std::ffi::c_void>(cname.as_bytes_with_nul())
                .map(|sym| *sym)
                .unwrap_or(std::ptr::null())
        }
    });
}
