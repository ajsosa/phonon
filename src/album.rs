use crate::models::{Album, Cover};
use crate::song::SongObj;
use adw::subclass::prelude::*;
use glib::ParamSpecBuilderExt;
use glib::prelude::ObjectExt;
use gtk::glib;

use std::cell::{Cell, RefCell};
use std::sync::LazyLock;

const ALBUM_OBJ: &str = "AlbumObj";

mod imp {
    use super::*;
    use crate::models::Cover;
    use crate::song::SongObj;
    use crate::utils::{print_gobject_prop_set_err, print_gobject_prop_set_err_or_none};
    use gtk::prelude::ToValue;

    static PROPERTIES: LazyLock<Vec<glib::ParamSpec>> = LazyLock::new(|| {
        vec![
            glib::ParamSpecString::builder("album-name")
                .construct()
                .build(),
            glib::ParamSpecUInt::builder("release-date")
                .construct()
                .build(),
            glib::ParamSpecUInt64::builder("runtime")
                .construct()
                .build(),
        ]
    });

    pub struct AlbumObj {
        pub album_name: RefCell<String>,
        pub cover: RefCell<Option<Cover>>,
        pub release_date: Cell<u32>,
        pub songs: RefCell<Vec<SongObj>>,
        pub runtime: Cell<u64>,
    }

    impl Default for AlbumObj {
        fn default() -> Self {
            Self {
                album_name: RefCell::new(String::new()),
                cover: RefCell::new(None),
                release_date: Cell::new(0),
                songs: RefCell::new(vec![]),
                runtime: Cell::new(0),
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
                "album-name" => match value.get() {
                    Ok(val) => *self.album_name.borrow_mut() = val,
                    Err(e) => print_gobject_prop_set_err_or_none(prop.name(), ALBUM_OBJ, e),
                },
                "release-date" => match value.get() {
                    Ok(val) => self.release_date.set(val),
                    Err(e) => print_gobject_prop_set_err(prop.name(), ALBUM_OBJ, e),
                },
                "runtime" => match value.get() {
                    Ok(val) => self.runtime.set(val),
                    Err(e) => print_gobject_prop_set_err(prop.name(), ALBUM_OBJ, e),
                },
                _ => unimplemented!(),
            }
        }

        fn property(&self, _id: usize, prop: &glib::ParamSpec) -> glib::Value {
            match prop.name() {
                "album-name" => self.album_name.borrow().to_value(),
                "release-date" => self.release_date.get().to_value(),
                "runtime" => self.runtime.get().to_value(),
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
            .property("album-name", &album.album_name)
            .property("release-date", album.release_date)
            .property("runtime", album.runtime)
            .build()
    }

    pub fn album_name(&self) -> String {
        self.property("album-name")
    }

    pub fn song_count(&self) -> u32 {
        self.imp().songs.borrow().len() as u32
    }

    pub fn runtime(&self) -> u64 {
        self.property("runtime")
    }

    pub fn release_date(&self) -> u32 {
        self.property("release-date")
    }

    pub fn add_song(&self, song: SongObj) {
        self.imp().songs.borrow_mut().push(song);
    }

    pub fn get_songs(&self) -> Vec<SongObj> {
        self.imp().songs.borrow().to_vec()
    }

    pub fn set_cover(&self, cover: Cover) {
        *self.imp().cover.borrow_mut() = Some(cover);
    }
}
