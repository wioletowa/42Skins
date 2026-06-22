//! The About dialog (`AdwAboutDialog`).

use adw::prelude::*;

use crate::config::{APP_NAME, DEVELOPERS, REPOSITORY, VERSION};

pub fn present(parent: &impl IsA<gtk::Widget>) {
    let about = adw::AboutDialog::builder()
        .application_name(APP_NAME)
        .application_icon("org.nullnomads.Skins42")
        .version(VERSION)
        .developer_name("Claude & wioletowa")
        .developers(DEVELOPERS.iter().map(|s| s.to_string()).collect::<Vec<_>>())
        .website(REPOSITORY)
        .issue_url(format!("{REPOSITORY}/issues"))
        .license_type(gtk::License::Gpl30)
        .comments("Просмотрщик скинов Minecraft с 3D-предпросмотром и анимациями.")
        .build();
    about.present(Some(parent));
}
