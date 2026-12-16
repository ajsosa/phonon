use crate::album::AlbumObj;
use crate::models::Artist;
use crate::utils::animate_opacity;
use adw::subclass::prelude::*;
use glib::ParamSpecBuilderExt;
use glib::prelude::ObjectExt;
use gtk::glib;
use gtk::prelude::WidgetExt;
use std::cell::{Cell, RefCell};
use std::sync::LazyLock;

const ARTIST_OBJ: &str = "ArtistObj";

mod imp {
    use super::*;
    use crate::{
        album::AlbumObj,
        utils::{print_gobject_prop_set_err, print_gobject_prop_set_err_or_none},
    };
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
            glib::ParamSpecUInt::builder("album-count")
                .construct()
                .build(),
            glib::ParamSpecBoolean::builder("active")
                .construct()
                .build(),
            glib::ParamSpecFloat::builder("opacity").construct().build(),
        ]
    });

    pub struct ArtistObj {
        pub index: Cell<u32>,
        pub artist_name: RefCell<String>,
        pub cover_hash: RefCell<String>,
        pub album_count: Cell<u32>,
        pub albums: RefCell<Vec<AlbumObj>>,
        pub active: Cell<bool>,
        pub opacity: Cell<f32>,
        pub opacity_binding: RefCell<Option<glib::Binding>>,
        pub playing_image: RefCell<Option<gtk::Image>>,
        pub fade_timeout: Rc<RefCell<Option<glib::SourceId>>>,
    }

    impl Default for ArtistObj {
        fn default() -> Self {
            Self {
                index: Cell::new(0),
                artist_name: RefCell::new(String::new()),
                cover_hash: RefCell::new(String::new()),
                albums: RefCell::new(vec![]),
                album_count: Cell::new(0),
                active: Cell::new(false),
                opacity: Cell::new(0.0),
                opacity_binding: RefCell::new(None),
                playing_image: RefCell::new(None),
                fade_timeout: Rc::new(RefCell::new(None)),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for ArtistObj {
        const NAME: &'static str = "BSPlayerArtist";
        type Type = super::ArtistObj;
        type ParentType = glib::Object;

        fn class_init(_klass: &mut Self::Class) {}

        fn instance_init(_obj: &glib::subclass::InitializingObject<Self>) {}
    }

    impl ObjectImpl for ArtistObj {
        fn properties() -> &'static [glib::ParamSpec] {
            PROPERTIES.as_slice()
        }

        fn set_property(&self, _id: usize, value: &glib::Value, prop: &glib::ParamSpec) {
            match prop.name() {
                "index" => match value.get() {
                    Ok(val) => self.index.set(val),
                    Err(e) => print_gobject_prop_set_err(prop.name(), ARTIST_OBJ, e),
                },
                "artist-name" => match value.get() {
                    Ok(val) => *self.artist_name.borrow_mut() = val,
                    Err(e) => print_gobject_prop_set_err_or_none(prop.name(), ARTIST_OBJ, e),
                },
                "cover-hash" => match value.get() {
                    Ok(val) => *self.cover_hash.borrow_mut() = val,
                    Err(e) => print_gobject_prop_set_err_or_none(prop.name(), ARTIST_OBJ, e),
                },
                "album-count" => match value.get() {
                    Ok(val) => self.album_count.set(val),
                    Err(e) => print_gobject_prop_set_err(prop.name(), ARTIST_OBJ, e),
                },
                "active" => match value.get() {
                    Ok(val) => {
                        self.active.set(val);
                        self.opacity.set(if val { 1.0 } else { 0.0 });
                    }
                    Err(e) => print_gobject_prop_set_err(prop.name(), ARTIST_OBJ, e),
                },
                "opacity" => match value.get() {
                    Ok(val) => self.opacity.set(val),
                    Err(e) => print_gobject_prop_set_err(prop.name(), ARTIST_OBJ, e),
                },
                _ => unimplemented!(),
            }
        }

        fn property(&self, _id: usize, prop: &glib::ParamSpec) -> glib::Value {
            match prop.name() {
                "index" => self.index.get().to_value(),
                "artist-name" => self.artist_name.borrow().to_value(),
                "cover-hash" => self.cover_hash.borrow().to_value(),
                "album-count" => self.album_count.get().to_value(),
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
    pub struct ArtistObj(ObjectSubclass<imp::ArtistObj>);
}

impl ArtistObj {
    pub fn from_model(artist: &Artist) -> Self {
        glib::Object::builder()
            .property("index", artist.index as u32)
            .property("artist-name", &artist.artist_name)
            .property("cover-hash", &artist.cover_hash)
            .property(
                "album-count",
                match &artist.albums_ordered {
                    None => 0,
                    Some(a) => a.len() as u32,
                },
            )
            .property("active", artist.active)
            .build()
    }

    pub fn from_iter<'a, I: Iterator<Item = &'a Artist>>(iter: I) -> Vec<Self> {
        iter.map(Self::from_model).collect()
    }

    pub fn index(&self) -> u32 {
        self.property("index")
    }

    pub fn artist_name(&self) -> String {
        self.property("artist-name")
    }

    pub fn cover_hash(&self) -> String {
        self.property("cover-hash")
    }

    pub fn album_count(&self) -> u32 {
        self.property("album-count")
    }

    pub fn is_active(&self) -> bool {
        self.property("active")
    }

    pub fn set_active(&self, active: bool) {
        if self.is_active() == active {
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

    pub fn set_playing_image(&self, image: gtk::Image) {
        *self.imp().playing_image.borrow_mut() = Some(image);
    }

    pub fn get_playing_image(&self) -> Option<gtk::Image> {
        self.imp().playing_image.borrow().clone()
    }

    pub fn add_album(&self, album: AlbumObj) {
        self.imp().albums.borrow_mut().push(album);
    }

    pub fn get_albums(&self) -> Vec<AlbumObj> {
        self.imp().albums.borrow().to_vec()
    }
}
