//! The skin grid: a `GtkGridView` over a sorted, single-selection model, with a
//! sort dropdown above it and an empty-state status page.

use std::cell::Cell;
use std::rc::Rc;

use adw::prelude::*;
use gtk::{GridView, ScrolledWindow, SignalListItemFactory, SingleSelection, SortListModel};

use crate::app::App;
use crate::config::SortMode;
use crate::data::skin_object::SkinObject;

pub struct SkinGrid {
    pub root: gtk::Box,
    pub selection: SingleSelection,
}

const SORT_LABELS: &[(&str, SortMode)] = &[
    ("Имя (А→Я)", SortMode::NameAsc),
    ("Имя (Я→А)", SortMode::NameDesc),
    ("Дата (сначала новые)", SortMode::DateNew),
    ("Дата (сначала старые)", SortMode::DateOld),
];

pub fn build(app: &App, on_choose_folder: Rc<dyn Fn()>) -> SkinGrid {
    let mode = Rc::new(Cell::new(app.sort_mode()));

    // Sorter reads the shared mode cell.
    let sorter = gtk::CustomSorter::new({
        let mode = mode.clone();
        move |a, b| {
            let a = a.downcast_ref::<SkinObject>().unwrap();
            let b = b.downcast_ref::<SkinObject>().unwrap();
            match mode.get() {
                SortMode::NameAsc => a.name().to_lowercase().cmp(&b.name().to_lowercase()).into(),
                SortMode::NameDesc => b.name().to_lowercase().cmp(&a.name().to_lowercase()).into(),
                SortMode::DateNew => b.modified().cmp(&a.modified()).into(),
                SortMode::DateOld => a.modified().cmp(&b.modified()).into(),
            }
        }
    });

    let sort_model = SortListModel::new(Some(app.library.store()), Some(sorter.clone()));
    let selection = SingleSelection::new(Some(sort_model));
    selection.set_autoselect(false);
    selection.set_can_unselect(true);

    // Cell factory: a 3D preview picture + filename label.
    let factory = SignalListItemFactory::new();
    factory.connect_setup(|_, item| {
        let item = item.downcast_ref::<gtk::ListItem>().unwrap();
        let bx = gtk::Box::new(gtk::Orientation::Vertical, 4);
        bx.set_margin_top(6);
        bx.set_margin_bottom(6);

        let picture = gtk::Picture::new();
        picture.set_size_request(96, 96);
        picture.set_content_fit(gtk::ContentFit::Contain);

        let label = gtk::Label::new(None);
        label.set_ellipsize(gtk::pango::EllipsizeMode::End);
        label.set_max_width_chars(14);
        label.set_justify(gtk::Justification::Center);

        bx.append(&picture);
        bx.append(&label);
        item.set_child(Some(&bx));
    });

    factory.connect_bind({
        let app = app.clone();
        move |_, item| {
            let item = item.downcast_ref::<gtk::ListItem>().unwrap();
            let obj = item.item().and_downcast::<SkinObject>().unwrap();
            let bx = item.child().and_downcast::<gtk::Box>().unwrap();
            let picture = bx.first_child().and_downcast::<gtk::Picture>().unwrap();
            let label = picture.next_sibling().and_downcast::<gtk::Label>().unwrap();

            label.set_text(&obj.name());
            if obj.error() {
                picture.set_paintable(gtk::gdk::Paintable::NONE);
                label.add_css_class("error");
            } else {
                label.remove_css_class("error");
                app.request_thumb(&picture, &obj.path(), obj.modified());
            }
        }
    });

    let grid_view = GridView::new(Some(selection.clone()), Some(factory));
    grid_view.set_min_columns(1);
    grid_view.set_max_columns(12);
    grid_view.set_enable_rubberband(false);
    grid_view.set_single_click_activate(false);

    let scrolled = ScrolledWindow::builder()
        .hscrollbar_policy(gtk::PolicyType::Never)
        .vexpand(true)
        .child(&grid_view)
        .build();

    // Empty state.
    let status = adw::StatusPage::builder()
        .icon_name("image-missing-symbolic")
        .title("Нет скинов")
        .description("Выберите папку со скинами Minecraft, чтобы начать.")
        .build();
    let choose_btn = gtk::Button::with_label("Выбрать папку");
    choose_btn.add_css_class("pill");
    choose_btn.add_css_class("suggested-action");
    choose_btn.set_halign(gtk::Align::Center);
    choose_btn.connect_clicked(move |_| on_choose_folder());
    status.set_child(Some(&choose_btn));

    let stack = gtk::Stack::new();
    stack.add_named(&scrolled, Some("grid"));
    stack.add_named(&status, Some("empty"));

    let update_empty = {
        let stack = stack.downgrade();
        let store = app.library.store();
        move || {
            if let Some(stack) = stack.upgrade() {
                stack.set_visible_child_name(if store.n_items() == 0 { "empty" } else { "grid" });
            }
        }
    };
    app.library.store().connect_items_changed({
        let update_empty = update_empty.clone();
        move |_, _, _, _| update_empty()
    });
    update_empty();

    // Sort dropdown bar.
    let sort_store = gtk::StringList::new(&SORT_LABELS.iter().map(|(l, _)| *l).collect::<Vec<_>>());
    let dropdown = gtk::DropDown::builder().model(&sort_store).build();
    let init_idx = SORT_LABELS.iter().position(|(_, m)| *m == mode.get()).unwrap_or(0);
    dropdown.set_selected(init_idx as u32);
    dropdown.connect_selected_notify({
        let mode = mode.clone();
        let sorter = sorter.clone();
        let settings = app.settings.clone();
        move |dd| {
            if let Some((_, m)) = SORT_LABELS.get(dd.selected() as usize) {
                mode.set(*m);
                let _ = settings.set_string("sort-mode", m.nick());
                sorter.changed(gtk::SorterChange::Different);
            }
        }
    });

    let sort_label = gtk::Label::new(Some("Сортировка:"));
    sort_label.add_css_class("dim-label");
    let sort_bar = gtk::Box::new(gtk::Orientation::Horizontal, 8);
    sort_bar.set_margin_start(12);
    sort_bar.set_margin_end(12);
    sort_bar.set_margin_top(8);
    sort_bar.set_margin_bottom(8);
    sort_bar.append(&sort_label);
    sort_bar.append(&dropdown);

    let root = gtk::Box::new(gtk::Orientation::Vertical, 0);
    root.append(&sort_bar);
    root.append(&gtk::Separator::new(gtk::Orientation::Horizontal));
    root.append(&stack);

    SkinGrid { root, selection }
}

/// Find a `SkinObject` in the selection model by path (used to restore last skin).
pub fn select_path(selection: &SingleSelection, path: &str) {
    let model = selection.model().unwrap();
    for i in 0..model.n_items() {
        if let Some(obj) = model.item(i).and_downcast::<SkinObject>() {
            if obj.path() == path {
                selection.set_selected(i);
                return;
            }
        }
    }
}
