//! GObject wrapper for a single skin file, used as the item type of the grid's
//! `GListStore`.

use std::cell::{Cell, RefCell};

use gtk::glib;
use gtk::prelude::*;
use gtk::subclass::prelude::*;

mod imp {
    use super::*;

    #[derive(Default)]
    pub struct SkinObject {
        pub path: RefCell<String>,
        pub name: RefCell<String>,
        /// File mtime as seconds since the Unix epoch.
        pub modified: Cell<i64>,
        /// Set if the file failed to load/validate.
        pub error: Cell<bool>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for SkinObject {
        const NAME: &'static str = "Skins42SkinObject";
        type Type = super::SkinObject;
    }

    impl ObjectImpl for SkinObject {
        fn properties() -> &'static [glib::ParamSpec] {
            use std::sync::OnceLock;
            static P: OnceLock<Vec<glib::ParamSpec>> = OnceLock::new();
            P.get_or_init(|| {
                vec![
                    glib::ParamSpecString::builder("path").build(),
                    glib::ParamSpecString::builder("name").build(),
                    glib::ParamSpecInt64::builder("modified").build(),
                    glib::ParamSpecBoolean::builder("error").build(),
                ]
            })
        }

        fn set_property(&self, _id: usize, value: &glib::Value, pspec: &glib::ParamSpec) {
            match pspec.name() {
                "path" => *self.path.borrow_mut() = value.get().unwrap_or_default(),
                "name" => *self.name.borrow_mut() = value.get().unwrap_or_default(),
                "modified" => self.modified.set(value.get().unwrap_or_default()),
                "error" => self.error.set(value.get().unwrap_or_default()),
                _ => unimplemented!(),
            }
        }

        fn property(&self, _id: usize, pspec: &glib::ParamSpec) -> glib::Value {
            match pspec.name() {
                "path" => self.path.borrow().to_value(),
                "name" => self.name.borrow().to_value(),
                "modified" => self.modified.get().to_value(),
                "error" => self.error.get().to_value(),
                _ => unimplemented!(),
            }
        }
    }
}

glib::wrapper! {
    pub struct SkinObject(ObjectSubclass<imp::SkinObject>);
}

impl SkinObject {
    pub fn new(path: &str, name: &str, modified: i64) -> Self {
        glib::Object::builder()
            .property("path", path)
            .property("name", name)
            .property("modified", modified)
            .build()
    }

    pub fn path(&self) -> String {
        self.property("path")
    }

    pub fn name(&self) -> String {
        self.property("name")
    }

    pub fn modified(&self) -> i64 {
        self.property("modified")
    }

    pub fn set_error(&self, e: bool) {
        self.set_property("error", e);
    }

    pub fn error(&self) -> bool {
        self.property("error")
    }
}
