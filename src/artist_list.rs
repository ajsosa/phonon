use adw::prelude::BinExt;
use gtk::gio::prelude::ListModelExt;
use gtk::prelude::{EditableExt, ListBoxRowExt, ToggleButtonExt, WidgetExt};
use gtk::subclass::prelude::ObjectSubclassIsExt;
use gtk::{
    gio,
    glib::{self, clone, object::Cast},
};

use crate::album::AlbumObj;
use crate::models::MusicLoadError;
use crate::utils::set_cover_art_on_stack;
use crate::{artist::ArtistObj, smooth_scrolled_window::SmoothScrolledWindow, window::Window};

mod imp {
    use super::*;
    use glib::subclass::prelude::{ObjectImpl, ObjectSubclass};
    use gtk::{
        TemplateChild,
        subclass::prelude::{
            BoxImpl, CompositeTemplateClass, CompositeTemplateInitializingExt, ObjectImplExt,
            WidgetClassExt, WidgetImpl,
        },
    };
    use std::cell::{OnceCell, RefCell};

    #[derive(gtk::CompositeTemplate, Default)]
    #[template(file = "resources/artist_list.blp")]
    pub struct ArtistList {
        #[template_child]
        pub scroll_container: TemplateChild<adw::Bin>,
        #[template_child]
        pub subtitle: TemplateChild<gtk::Label>,
        #[template_child]
        pub search_button: TemplateChild<gtk::ToggleButton>,
        #[template_child]
        pub search_bar: TemplateChild<gtk::SearchBar>,
        #[template_child]
        pub search_entry: TemplateChild<gtk::SearchEntry>,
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
            .imp()
            .search_entry
            .set_placeholder_text(Some("Search Artists"));

        artist_list
            .imp()
            .search_entry
            .connect_search_changed(clone!(
                #[weak]
                artist_list,
                move |data| {
                    let text = data.text();
                    let filter = gtk::CustomFilter::new(move |item| {
                        if let Some(artist) = item.downcast_ref::<ArtistObj>() {
                            return artist
                                .artist_name()
                                .to_lowercase()
                                .contains(&text.to_lowercase());
                        }

                        eprintln!("Failed to downcast ArtistObj during search filtering.");
                        true
                    });

                    if let Some(store) = artist_list.imp().artist_store.get() {
                        store.set_filter(Some(&filter));
                    } else {
                        eprintln!("Failed to filter artist playlist");
                    }
                }
            ));

        let search_bar = &artist_list.imp().search_bar;
        search_bar.connect_entry(&*artist_list.imp().search_entry);
        search_bar.connect_search_mode_enabled_notify(clone!(
            #[weak]
            artist_list,
            move |bar| {
                if !bar.is_search_mode() && artist_list.imp().search_button.is_active() {
                    artist_list.imp().search_button.set_active(false);
                }
            }
        ));

        artist_list.imp().search_button.connect_toggled(clone!(
            #[weak]
            search_bar,
            move |button| {
                let current_mode = search_bar.is_search_mode();
                if button.is_active() && !current_mode {
                    search_bar.set_search_mode(true);
                } else if current_mode {
                    search_bar.set_search_mode(false);
                }
            }
        ));

        artist_list
    }

    pub fn populate_list(&self, current_artist: Option<ArtistObj>) -> Result<(), MusicLoadError> {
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

        if let Some(scroll) = self.imp().artist_scrolled_window.borrow().as_ref()
            && let Some(list_box) = self.imp().artist_list_box.borrow().as_ref()
            && let Some(artist) = current_artist
        {
            scroll.scroll_row_to_visible(list_box, artist.index() as i32, false);
        }

        Ok(())
    }

    pub fn set_artists(&self, artists: Vec<ArtistObj>) {
        let album_count: u32 = artists.iter().map(|item| item.album_count()).sum();
        self.imp()
            .subtitle
            .set_label(format!("{} Artists - {} Albums", artists.len(), album_count).as_str());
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

    pub fn scrolled_window(&self) -> Option<SmoothScrolledWindow> {
        self.imp().artist_scrolled_window.borrow().clone()
    }

    pub fn seek_to_artist(&self, artist: ArtistObj) {
        if let Some(scroll) = self.scrolled_window()
            && let Some(list_box) = self.imp().artist_list_box.borrow().as_ref()
        {
            scroll.scroll_row_to_visible(list_box, artist.index() as i32, true);
        }
    }
}

fn setup_artist_list(win: &Window, artist_list: &ArtistList) -> SmoothScrolledWindow {
    let scroll = SmoothScrolledWindow::new();
    let scroll_inner = scroll.inner().clone();

    let artist_store = gio::ListStore::new::<ArtistObj>();
    let lmt = gtk::FilterListModel::new(Some(artist_store.clone()), None::<gtk::Filter>);

    let list_box = gtk::ListBox::new();

    let factory = clone!(move |item: &glib::Object| -> gtk::Widget {
        let artist = item
            .downcast_ref::<ArtistObj>()
            .expect("Factory item should be an ArtistObj");

        let entry: ArtistListItem = glib::Object::builder().build();
        let imp = entry.imp();
        let cover_stack = imp.artist_cover_stack.get();
        let artist_name_label = imp.artist_name_label.get();

        artist_name_label.set_label(artist.artist_name().as_str());
        let album: Option<AlbumObj> = artist.imp().albums.borrow().last().cloned();
        set_cover_art_on_stack(&cover_stack, album);

        let playing_image = imp.playing_image.get();
        playing_image.set_opacity(if artist.is_active() { 1.0 } else { 0.0 });
        artist.set_playing_image(playing_image.clone());

        entry.upcast()
    });
    list_box.bind_model(Some(&lmt), factory);

    list_box.connect_row_activated(clone!(
        #[weak(rename_to = store)]
        lmt,
        #[weak]
        win,
        move |_list, row| {
            let index = row.index() as u32;
            let artist_cast = store
                .item(index)
                .and_then(|a| a.dynamic_cast::<ArtistObj>().ok());
            let artist = artist_cast.expect("Artist object should be a ArtistObject");
            win.artist_clicked(artist);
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
