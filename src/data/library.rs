//! The skin library: a `GListStore` of `SkinObject`s kept in sync with a folder
//! on disk via a `GFileMonitor` (auto-load, no refresh button, no drag & drop).

use std::path::{Path, PathBuf};

use gtk::gio;
use gtk::glib;
use gtk::prelude::*;

use super::skin_object::SkinObject;

pub struct Library {
    store: gio::ListStore,
    monitor: std::cell::RefCell<Option<gio::FileMonitor>>,
}

impl Library {
    pub fn new() -> Self {
        Library {
            store: gio::ListStore::new::<SkinObject>(),
            monitor: std::cell::RefCell::new(None),
        }
    }

    pub fn store(&self) -> gio::ListStore {
        self.store.clone()
    }

    /// Point the library at a folder: scan it and start monitoring for changes.
    pub fn set_folder(&self, folder: &Path) {
        self.sync(folder);
        let gfile = gio::File::for_path(folder);
        match gfile.monitor_directory(gio::FileMonitorFlags::WATCH_MOVES, gio::Cancellable::NONE) {
            Ok(monitor) => {
                let store = self.store.clone();
                let folder = folder.to_path_buf();
                monitor.connect_changed(move |_, _, _, _| {
                    sync_store(&store, &folder);
                });
                *self.monitor.borrow_mut() = Some(monitor);
            }
            Err(e) => {
                glib::g_warning!("skins42", "failed to monitor folder: {e}");
                *self.monitor.borrow_mut() = None;
            }
        }
    }

    pub fn sync(&self, folder: &Path) {
        sync_store(&self.store, folder);
    }
}

fn is_png(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).map(|e| e.eq_ignore_ascii_case("png")).unwrap_or(false)
}

fn mtime_secs(p: &Path) -> i64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs() as i64)
        .unwrap_or(0)
}

/// Diff the folder against the store, adding new files and removing gone ones so
/// that the current selection is preserved across changes.
fn sync_store(store: &gio::ListStore, folder: &Path) {
    let mut on_disk: Vec<PathBuf> = Vec::new();
    if let Ok(entries) = std::fs::read_dir(folder) {
        for e in entries.flatten() {
            let path = e.path();
            if path.is_file() && is_png(&path) {
                on_disk.push(path);
            }
        }
    }

    // Remove store items no longer on disk, refresh mtime on the rest.
    let mut i = 0;
    while i < store.n_items() {
        let obj = store.item(i).and_downcast::<SkinObject>().unwrap();
        let p = PathBuf::from(obj.path());
        if let Some(pos) = on_disk.iter().position(|d| *d == p) {
            let m = mtime_secs(&on_disk[pos]);
            if m != obj.modified() {
                obj.set_property("modified", m);
            }
            on_disk.remove(pos); // already present
            i += 1;
        } else {
            store.remove(i);
        }
    }

    // Whatever remains in `on_disk` is new.
    for path in on_disk {
        let name = path.file_stem().and_then(|s| s.to_str()).unwrap_or("skin").to_string();
        let obj = SkinObject::new(&path.to_string_lossy(), &name, mtime_secs(&path));
        store.append(&obj);
    }
}
