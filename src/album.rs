use crate::artist::ArtistObj;
use crate::models::Album;
use crate::song::SongObj;
use crate::utils::animate_opacity;
use adw::subclass::prelude::*;
use glib::ParamSpecBuilderExt;
use glib::prelude::ObjectExt;
use gtk::glib;
use gtk::prelude::WidgetExt;

use std::cell::{Cell, RefCell};
use std::sync::LazyLock;

const ALBUM_OBJ: &str = "AlbumObj";

mod imp {
    use super::*;
    use crate::artist::ArtistObj;
    use crate::song::SongObj;
    use crate::utils::{print_gobject_prop_set_err, print_gobject_prop_set_err_or_none};
    use gtk::prelude::ToValue;
    use std::rc::Rc;

    static PROPERTIES: LazyLock<Vec<glib::ParamSpec>> = LazyLock::new(|| {
        vec![
            glib::ParamSpecUInt::builder("index").construct().build(),
            glib::ParamSpecString::builder("artist-name")
                .construct()
                .build(),
            glib::ParamSpecString::builder("cover-hash")
                .construct()
                .build(),
            glib::ParamSpecBoolean::builder("active")
                .construct()
                .build(),
            glib::ParamSpecString::builder("album-name")
                .construct()
                .build(),
            glib::ParamSpecUInt::builder("release-date")
                .construct()
                .build(),
            glib::ParamSpecUInt::builder("song-count")
                .construct()
                .build(),
            glib::ParamSpecUInt64::builder("runtime")
                .construct()
                .build(),
            glib::ParamSpecFloat::builder("opacity").construct().build(),
        ]
    });

    pub struct AlbumObj {
        pub index: Cell<u32>,
        pub artist_name: RefCell<String>,
        pub album_name: RefCell<String>,
        pub cover_hash: RefCell<String>,
        pub release_date: Cell<u32>,
        pub song_count: Cell<u32>,
        pub songs: RefCell<Vec<SongObj>>,
        pub runtime: Cell<u64>,
        pub active: Cell<bool>,
        pub opacity: Cell<f32>,
        pub opacity_binding: RefCell<Option<glib::Binding>>,
        pub artist_obj: RefCell<Option<ArtistObj>>,
        pub playing_image: RefCell<Option<gtk::Image>>,
        pub fade_timeout: Rc<RefCell<Option<glib::SourceId>>>,
    }

    impl Default for AlbumObj {
        fn default() -> Self {
            Self {
                index: Cell::new(0),
                artist_name: RefCell::new(String::new()),
                album_name: RefCell::new(String::new()),
                cover_hash: RefCell::new(String::new()),
                release_date: Cell::new(0),
                song_count: Cell::new(0),
                songs: RefCell::new(vec![]),
                runtime: Cell::new(0),
                active: Cell::new(false),
                opacity: Cell::new(0.0),
                opacity_binding: RefCell::new(None),
                artist_obj: RefCell::new(None),
                playing_image: RefCell::new(None),
                fade_timeout: Rc::new(RefCell::new(None)),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for AlbumObj {
        const NAME: &'static str = "BSPlayerAlbum";
        type Type = super::AlbumObj;
        type ParentType = glib::Object;

        fn class_init(_klass: &mut Self::Class) {}

        fn instance_init(_obj: &glib::subclass::InitializingObject<Self>) {}
    }

    impl ObjectImpl for AlbumObj {
        fn properties() -> &'static [glib::ParamSpec] {
            PROPERTIES.as_slice()
        }

        fn set_property(&self, _id: usize, value: &glib::Value, prop: &glib::ParamSpec) {
            match prop.name() {
                "index" => match value.get() {
                    Ok(val) => self.index.set(val),
                    Err(e) => print_gobject_prop_set_err(prop.name(), ALBUM_OBJ, e),
                },
                "artist-name" => match value.get() {
                    Ok(val) => *self.artist_name.borrow_mut() = val,
                    Err(e) => print_gobject_prop_set_err_or_none(prop.name(), ALBUM_OBJ, e),
                },
                "cover-hash" => match value.get() {
                    Ok(val) => *self.cover_hash.borrow_mut() = val,
                    Err(e) => print_gobject_prop_set_err_or_none(prop.name(), ALBUM_OBJ, e),
                },
                "album-name" => match value.get() {
                    Ok(val) => *self.album_name.borrow_mut() = val,
                    Err(e) => print_gobject_prop_set_err_or_none(prop.name(), ALBUM_OBJ, e),
                },
                "active" => match value.get() {
                    Ok(val) => {
                        self.active.set(val);
                        self.opacity.set(if val { 1.0 } else { 0.0 });
                    }
                    Err(e) => {
                        print_gobject_prop_set_err(prop.name(), ALBUM_OBJ, e);
                    }
                },
                "release-date" => match value.get() {
                    Ok(val) => self.release_date.set(val),
                    Err(e) => print_gobject_prop_set_err(prop.name(), ALBUM_OBJ, e),
                },
                "song-count" => match value.get() {
                    Ok(val) => self.song_count.set(val),
                    Err(e) => print_gobject_prop_set_err(prop.name(), ALBUM_OBJ, e),
                },
                "runtime" => match value.get() {
                    Ok(val) => self.runtime.set(val),
                    Err(e) => print_gobject_prop_set_err(prop.name(), ALBUM_OBJ, e),
                },
                "opacity" => match value.get() {
                    Ok(val) => self.opacity.set(val),
                    Err(e) => print_gobject_prop_set_err(prop.name(), ALBUM_OBJ, e),
                },
                _ => unimplemented!(),
            }
        }

        fn property(&self, _id: usize, prop: &glib::ParamSpec) -> glib::Value {
            match prop.name() {
                "index" => self.index.get().to_value(),
                "artist-name" => self.artist_name.borrow().to_value(),
                "album-name" => self.album_name.borrow().to_value(),
                "cover-hash" => self.cover_hash.borrow().to_value(),
                "release-date" => self.release_date.get().to_value(),
                "song-count" => self.song_count.get().to_value(),
                "runtime" => self.runtime.get().to_value(),
                "active" => self.active.get().to_value(),
                "opacity" => self.opacity.get().to_value(),
                _ => unimplemented!(),
            }
        }

        fn constructed(&self) {
            self.parent_constructed();
        }
    }
}

glib::wrapper! {
    pub struct AlbumObj(ObjectSubclass<imp::AlbumObj>);
}

impl AlbumObj {
    pub fn from_model(album: &Album) -> Self {
        glib::Object::builder()
            .property("artist-name", &album.artist_name)
            .property("cover-hash", &album.cover_hash)
            .property("album-name", &album.album_name)
            .property("active", album.active)
            .property("release-date", album.release_date)
            .property("song-count", album.song_count)
            .property("runtime", album.runtime)
            .build()
    }

    pub fn from_iter<'a, I: Iterator<Item = &'a Album>>(iter: I) -> Vec<Self> {
        iter.map(Self::from_model).collect()
    }

    pub fn artist_name(&self) -> String {
        self.property("artist-name")
    }

    pub fn cover_hash(&self) -> String {
        self.property("cover-hash")
    }

    pub fn album_name(&self) -> String {
        self.property("album-name")
    }

    pub fn song_count(&self) -> u32 {
        self.property("song-count")
    }

    pub fn runtime(&self) -> u64 {
        self.property("runtime")
    }

    pub fn index(&self) -> u32 {
        self.imp().index.get()
    }

    pub fn set_index(&self, index: u32) {
        self.set_property("index", glib::Value::from(index));
    }

    pub fn active(&self) -> bool {
        self.property("active")
    }

    pub fn set_active(&self, active: bool) {
        if self.active() == active {
            return;
        }

        let target = if active { 1.0 } else { 0.0 };
        if let Some(playing_image) = self.imp().playing_image.borrow().clone() {
            if active {
                playing_image.set_visible(true);
            }
            animate_opacity(playing_image, target, &self.imp().fade_timeout);
        }

        self.set_property("active", glib::Value::from(active));
        self.notify("opacity");
    }

    pub fn release_date(&self) -> u32 {
        self.property("release-date")
    }

    pub fn set_artist_obj(&self, artist_obj: ArtistObj) {
        *self.imp().artist_obj.borrow_mut() = Some(artist_obj);
    }
    pub fn get_artist_obj(&self) -> Option<ArtistObj> {
        self.imp().artist_obj.borrow().clone()
    }

    pub fn set_playing_image(&self, image: gtk::Image) {
        *self.imp().playing_image.borrow_mut() = Some(image);
    }

    pub fn get_playing_image(&self) -> Option<gtk::Image> {
        self.imp().playing_image.borrow().clone()
    }

    pub fn compare(&self, other: &AlbumObj) -> bool {
        self.index() == other.index()
    }

    pub fn add_song(&self, song: SongObj) {
        self.imp().songs.borrow_mut().push(song);
    }

    pub fn get_songs(&self) -> Vec<SongObj> {
        self.imp().songs.borrow().to_vec()
    }
}
