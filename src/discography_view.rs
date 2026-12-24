use async_channel::Sender;
use gtk::{
    gio, glib::{self, clone, object::Cast, subclass::types::ObjectSubclassIsExt}, prelude::{AdjustmentExt, BoxExt, ListBoxRowExt, WidgetExt},
};

use crate::{
    album::AlbumObj,
    album_item::AlbumItem,
    music_controller::MusicAction,
    smooth_scrolled_window::SmoothScrolledWindow,
    utils::{format_time_to_mins, set_cover_art_on_stack},
};

mod imp {
    use std::cell::RefCell;

    use gtk::gio;
    use gtk::{
        glib::{
            self,
            subclass::{
                object::{ObjectImpl, ObjectImplExt},
                types::ObjectSubclass,
            },
        },
        subclass::{
            box_::BoxImpl,
            widget::{CompositeTemplateClass, CompositeTemplateInitializingExt as _, WidgetImpl},
        },
    };

    use crate::album::AlbumObj;
    use crate::smooth_scrolled_window::SmoothScrolledWindow;

    #[derive(gtk::CompositeTemplate)]
    #[template(file = "resources/discography_view.blp")]
    pub struct DiscographyView {
        pub disc_store: RefCell<gio::ListStore>,
        pub disc_scroll: RefCell<Option<SmoothScrolledWindow>>,
        pub adjustment: RefCell<Option<gtk::Adjustment>>,
    }

    impl Default for DiscographyView {
        fn default() -> Self {
            Self {
                disc_store: RefCell::new(gio::ListStore::new::<AlbumObj>()),
                disc_scroll: RefCell::new(None),
                adjustment: RefCell::new(None),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for DiscographyView {
        const NAME: &'static str = "DiscographyView";
        type Type = super::DiscographyView;
        type ParentType = gtk::Box;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }
        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for DiscographyView {
        fn constructed(&self) {
            self.parent_constructed();
        }
    }

    impl WidgetImpl for DiscographyView {}
    impl BoxImpl for DiscographyView {}
}

glib::wrapper! {
    pub struct DiscographyView(ObjectSubclass<imp::DiscographyView>)
    @extends gtk::Widget, gtk::Box,
    @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl DiscographyView {
    pub fn new(sender: Sender<MusicAction>) -> Self {
        let dv = glib::Object::builder::<DiscographyView>().build();

        let scroll = SmoothScrolledWindow::new();
        let scroll_inner = scroll.inner().clone();
        let disc_store = gio::ListStore::new::<AlbumObj>();
        let list_box = gtk::ListBox::new();
        list_box.set_selection_mode(gtk::SelectionMode::None);
        list_box.add_css_class("disc-list");

        let factory = clone!(move |item: &glib::Object| -> gtk::Widget {
            let album = item
                .downcast_ref::<AlbumObj>()
                .expect("Factory item should be an AlbumObj");

            let entry = AlbumItem::new(&album.get_songs(), sender.clone());
            let imp = entry.imp();
            let cover_stack = imp.cover_stack.get();
            set_cover_art_on_stack(&cover_stack, Some(album.clone()));
            imp.album_title.get().set_label(&album.album_name());

            let mut year = String::from("  -");
            if album.release_date() > 1900 {
                year = format!("{}", album.release_date());
            }

            imp.album_year.get().set_label(&year);
            imp.album_runtime
                .get()
                .set_label(format_time_to_mins(album.runtime()).as_str());

            gtk::ListBoxRow::builder()
                .activatable(false)
                .selectable(false)
                .focusable(false)
                .child(&entry)
                .build()
                .upcast::<gtk::Widget>()
        });
        list_box.bind_model(Some(&disc_store), factory);

        list_box.set_header_func(|row, before| {
            if before.is_some() {
                if row.header().is_none() {
                    let sep = gtk::Separator::builder()
                        .orientation(gtk::Orientation::Horizontal)
                        .margin_top(10)
                        .margin_bottom(10)
                        .margin_start(10)
                        .margin_end(10)
                        .build();
                    row.set_header(Some(&sep));
                }
            } else {
                row.set_header(gtk::Widget::NONE);
            }
        });

        scroll_inner.set_child(Some(&list_box));
        dv.imp().adjustment.replace(Some(scroll_inner.vadjustment()));

        dv.imp().disc_store.replace(disc_store);
        dv.imp().disc_scroll.replace(Some(scroll.clone()));
        dv.append(&scroll);
        dv
    }

    pub fn scrolled_window(&self) -> Option<SmoothScrolledWindow> {
        self.imp().disc_scroll.borrow().clone()
    }

    pub fn set_albums(&self, albums: &[AlbumObj]) {
        for album in albums.iter() {
            self.imp().disc_store.borrow().append(album);
        }
    }

    pub fn clear(&self) {
        self.imp().disc_store.borrow_mut().remove_all();
    }

    pub fn reset_scroll(&self) {
       if let Some(adj) = self.imp().adjustment.borrow().as_ref() {
            adj.set_value(0.0);
       } 
    }
}
