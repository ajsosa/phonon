use adw::prelude::BinExt;
use gtk::prelude::WidgetExt;
use gtk::subclass::prelude::ObjectSubclassIsExt;
use gtk::{
    gio,
    glib::{self, clone, object::Cast},
};

use crate::models::MusicLoadError;
use crate::{artist::ArtistObj, smooth_scrolled_window::SmoothScrolledWindow, window::Window};

const COVER: &str = "cover";
const NO_COVER: &str = "no-cover";

mod imp {
    use std::cell::{OnceCell, RefCell};

    use super::*;
    use glib::subclass::prelude::{ObjectImpl, ObjectSubclass};
    use gtk::{
        TemplateChild,
        subclass::prelude::{
            BoxImpl, CompositeTemplateClass, CompositeTemplateInitializingExt, ObjectImplExt,
            WidgetClassExt, WidgetImpl,
        },
    };

    #[derive(gtk::CompositeTemplate, Default)]
    #[template(file = "resources/artist_list.blp")]
    pub struct ArtistList {
        #[template_child]
        pub scroll_container: TemplateChild<adw::Bin>,
        pub artist_list_box: RefCell<Option<gtk::ListBox>>,
        pub artist_store: OnceCell<gtk::FilterListModel>,
        pub artist_scrolled_window: RefCell<Option<SmoothScrolledWindow>>,
        pub artist_objects: RefCell<Vec<ArtistObj>>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ArtistList {
        const NAME: &'static str = "PhononArtistList";
        type Type = super::ArtistList;
        type ParentType = gtk::Box;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for ArtistList {
        fn constructed(&self) {
            self.parent_constructed();
        }
    }

    impl WidgetImpl for ArtistList {}
    impl BoxImpl for ArtistList {}

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(file = "resources/artist_list_item.blp")]
    pub struct ArtistListItem {
        #[template_child]
        pub artist_cover_stack: TemplateChild<gtk::Stack>,
        #[template_child]
        pub artist_name_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub playing_image: TemplateChild<gtk::Image>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ArtistListItem {
        const NAME: &'static str = "ArtistListItem";
        type Type = super::ArtistListItem;
        type ParentType = gtk::Box;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for ArtistListItem {}
    impl WidgetImpl for ArtistListItem {}
    impl BoxImpl for ArtistListItem {}
}

glib::wrapper! {
    pub struct ArtistList(ObjectSubclass<imp::ArtistList>)
    @extends gtk::Widget, gtk::Box,
    @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

glib::wrapper! {
    pub struct ArtistListItem(ObjectSubclass<imp::ArtistListItem>)
    @extends gtk::Widget, gtk::Box,
    @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl ArtistList {
    pub fn new(win: &Window) -> Self {
        let artist_list = glib::Object::builder::<ArtistList>().build();
        setup_artist_list(win, &artist_list);
        artist_list
    }

    pub fn populate_list(&self) -> Result<(), MusicLoadError> {
        let artists = self.imp().artist_objects.borrow().clone();

        let store = match self.imp().artist_store.get() {
            Some(s) => s,
            None => return Err(MusicLoadError::Borrow("artist_store".to_string())),
        };

        let list_store_cast = store
            .model()
            .and_then(|m| m.dynamic_cast::<gio::ListStore>().ok());
        let list_store = match list_store_cast {
            Some(s) => s,
            None => return Err(MusicLoadError::GtkCast("artist_store".to_string())),
        };

        for artist in artists.iter() {
            list_store.append(artist);
        }

        Ok(())
    }

    pub fn set_artists(&self, artists: Vec<ArtistObj>) {
        self.imp().artist_objects.replace(artists);
    }

    pub fn clear(&self) {
        if let Some(artist_store) = self.imp().artist_store.get() {
            let store = artist_store
                .model()
                .and_then(|m| m.downcast::<gio::ListStore>().ok());
            if let Some(store) = store {
                store.remove_all();
            }
        }

        self.imp().artist_objects.borrow_mut().clear();
    }
}

fn setup_artist_list(win: &Window, artist_list: &ArtistList) -> SmoothScrolledWindow {
    let scroll = SmoothScrolledWindow::new();
    let scroll_inner = scroll.inner().clone();

    let artist_store = gio::ListStore::new::<ArtistObj>();
    let lmt = gtk::FilterListModel::new(Some(artist_store.clone()), None::<gtk::Filter>);

    let list_box = gtk::ListBox::new();

    let factory = clone!(
        #[weak]
        win,
        #[upgrade_or_else]
        || gtk::Box::new(gtk::Orientation::Horizontal, 0).upcast::<gtk::Widget>(),
        move |item: &glib::Object| -> gtk::Widget {
            let artist = item
                .downcast_ref::<ArtistObj>()
                .expect("Factory item should be an ArtistObj");

            let entry: ArtistListItem = glib::Object::builder().build();
            let imp = entry.imp();
            let cover_stack = imp.artist_cover_stack.get();
            let artist_name_label = imp.artist_name_label.get();

            artist_name_label.set_label(artist.artist_name().as_str());
            set_cover_art_on_stack(&win, &cover_stack, artist.cover_hash().as_str());

            let playing_image = imp.playing_image.get();
            playing_image.set_opacity(if artist.is_active() { 1.0 } else { 0.0 });
            artist.set_playing_image(playing_image.clone());

            entry.upcast()
        }
    );
    list_box.bind_model(Some(&lmt), factory);

    // TODO: Finish clicking action
    list_box.connect_row_activated(clone!(
        #[weak(rename_to = store)]
        lmt,
        #[weak]
        artist_list,
        move |_list, _row| {
            println!("artist clicked");
        }
    ));

    scroll_inner.set_child(Some(&list_box));

    artist_list
        .imp()
        .artist_store
        .set(lmt)
        .expect("Failed to set OnceLock artists");
    artist_list
        .imp()
        .artist_list_box
        .borrow_mut()
        .replace(list_box);
    artist_list
        .imp()
        .artist_scrolled_window
        .borrow_mut()
        .replace(scroll.clone());

    artist_list
        .imp()
        .scroll_container
        .set_child(Some(&scroll.clone()));

    scroll
}

fn set_cover_art_on_stack(win: &Window, cover_stack: &gtk::Stack, hash: &str) {
    if let Some(music_lib) = win.imp().music_library.borrow().as_ref()
        && let Some(covers) = music_lib.covers.as_ref()
    {
        let cover = covers.get(hash);
        cover_stack.set_visible_child_name(NO_COVER);

        if let Some(c) = cover {
            cover_stack.set_visible_child_name(COVER);
            if let Some(image) = cover_stack
                .visible_child()
                .and_then(|child| child.dynamic_cast::<gtk::Image>().ok())
            {
                image.set_paintable(Some(&c.texture));
            } else {
                cover_stack.set_visible_child_name(NO_COVER);
            }
        }
    }
}
