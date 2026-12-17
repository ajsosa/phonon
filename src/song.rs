use crate::album::AlbumObj;
use crate::utils::animate_opacity;
// use crate::wave_form::Peak;
use adw::subclass::prelude::*;
use glib::ParamSpecBuilderExt;
use glib::prelude::ObjectExt;
use gtk::glib;
use gtk::prelude::WidgetExt;

use std::cell::{Cell, RefCell};
use std::fmt::Display;
use std::path::PathBuf;
use std::rc::Rc;
use std::sync::LazyLock;

const SONG_OBJ: &str = "SongObj";

mod imp {
    use super::*;
    use crate::album::AlbumObj;
    use crate::utils::{print_gobject_prop_set_err, print_gobject_prop_set_err_or_none};
    // use crate::wave_form::Peak;
    use gtk::prelude::ToValue;
    use std::path::PathBuf;

    static PROPERTIES: LazyLock<Vec<glib::ParamSpec>> = LazyLock::new(|| {
        vec![
            glib::ParamSpecUInt::builder("index").construct().build(),
            glib::ParamSpecString::builder("file-uri")
                .construct()
                .build(),
            glib::ParamSpecString::builder("file-path")
                .construct()
                .build(),
            glib::ParamSpecString::builder("song-name")
                .construct()
                .build(),
            glib::ParamSpecString::builder("album-name")
                .construct()
                .build(),
            glib::ParamSpecString::builder("artist-name")
                .construct()
                .build(),
            glib::ParamSpecString::builder("album-artist")
                .construct()
                .build(),
            glib::ParamSpecString::builder("cover-hash")
                .construct()
                .build(),
            glib::ParamSpecUInt::builder("track-number")
                .construct()
                .build(),
            glib::ParamSpecUInt::builder("album-song-index")
                .construct()
                .build(),
            glib::ParamSpecUInt64::builder("duration")
                .construct()
                .build(),
            glib::ParamSpecBoolean::builder("active")
                .construct()
                .build(),
            glib::ParamSpecFloat::builder("opacity").construct().build(),
        ]
    });

    pub struct SongObj {
        pub index: Cell<u32>,
        pub file_uri: RefCell<PathBuf>,
        pub file_path: RefCell<PathBuf>,
        pub song_name: RefCell<String>,
        pub album_name: RefCell<String>,
        pub artist_name: RefCell<String>,
        pub album_artist: RefCell<String>,
        pub cover_hash: RefCell<String>,
        // pub peaks: RefCell<Option<Vec<Peak>>>,
        pub track_number: Cell<u32>,
        pub album_song_index: Cell<u32>,
        pub duration: Cell<u64>,
        pub active: Cell<bool>,
        pub opacity: Cell<f32>,
        pub opacity_binding: RefCell<Option<glib::Binding>>,
        pub album_obj: RefCell<Option<AlbumObj>>,
        pub playing_image: RefCell<Option<gtk::Image>>,
        pub fade_timeout: Rc<RefCell<Option<glib::SourceId>>>,
    }

    impl Default for SongObj {
        fn default() -> Self {
            Self {
                index: Cell::new(0),
                file_uri: RefCell::new(PathBuf::new()),
                file_path: RefCell::new(PathBuf::new()),
                song_name: RefCell::new(String::new()),
                album_name: RefCell::new(String::new()),
                artist_name: RefCell::new(String::new()),
                album_artist: RefCell::new(String::new()),
                cover_hash: RefCell::new(String::new()),
                // peaks: RefCell::new(None),
                track_number: Cell::new(0),
                album_song_index: Cell::new(0),
                duration: Cell::new(0),
                active: Cell::new(false),
                opacity: Cell::new(0.0),
                opacity_binding: RefCell::new(None),
                album_obj: RefCell::new(None),
                playing_image: RefCell::new(None),
                fade_timeout: Rc::new(RefCell::new(None)),
            }
        }
    }

    #[glib::object_subclass]
    impl ObjectSubclass for SongObj {
        const NAME: &'static str = "BSPlayerSong";
        type Type = super::SongObj;
        type ParentType = glib::Object;

        fn instance_init(_obj: &glib::subclass::InitializingObject<Self>) {}
    }

    impl ObjectImpl for SongObj {
        fn properties() -> &'static [glib::ParamSpec] {
            PROPERTIES.as_slice()
        }

        fn set_property(&self, _id: usize, value: &glib::Value, prop: &glib::ParamSpec) {
            match prop.name() {
                "index" => match value.get() {
                    Ok(val) => self.index.set(val),
                    Err(e) => print_gobject_prop_set_err(prop.name(), SONG_OBJ, e),
                },
                "file-uri" => match value.get::<String>() {
                    Ok(val) => *self.file_uri.borrow_mut() = PathBuf::from(val),
                    Err(e) => print_gobject_prop_set_err_or_none(prop.name(), SONG_OBJ, e),
                },
                "file-path" => match value.get::<String>() {
                    Ok(val) => *self.file_path.borrow_mut() = PathBuf::from(val),
                    Err(e) => print_gobject_prop_set_err_or_none(prop.name(), SONG_OBJ, e),
                },
                "song-name" => match value.get() {
                    Ok(val) => *self.song_name.borrow_mut() = val,
                    Err(e) => print_gobject_prop_set_err_or_none(prop.name(), SONG_OBJ, e),
                },
                "album-name" => match value.get() {
                    Ok(val) => *self.album_name.borrow_mut() = val,
                    Err(e) => print_gobject_prop_set_err_or_none(prop.name(), SONG_OBJ, e),
                },
                "artist-name" => match value.get() {
                    Ok(val) => *self.artist_name.borrow_mut() = val,
                    Err(e) => print_gobject_prop_set_err_or_none(prop.name(), SONG_OBJ, e),
                },
                "album-artist" => match value.get() {
                    Ok(val) => *self.album_artist.borrow_mut() = val,
                    Err(e) => print_gobject_prop_set_err_or_none(prop.name(), SONG_OBJ, e),
                },
                "cover-hash" => match value.get() {
                    Ok(val) => *self.cover_hash.borrow_mut() = val,
                    Err(e) => print_gobject_prop_set_err_or_none(prop.name(), SONG_OBJ, e),
                },
                "track-number" => match value.get() {
                    Ok(val) => self.track_number.set(val),
                    Err(e) => print_gobject_prop_set_err(prop.name(), SONG_OBJ, e),
                },
                "album-song-index" => match value.get() {
                    Ok(val) => self.album_song_index.set(val),
                    Err(e) => print_gobject_prop_set_err(prop.name(), SONG_OBJ, e),
                },
                "duration" => match value.get() {
                    Ok(val) => self.duration.set(val),
                    Err(e) => print_gobject_prop_set_err(prop.name(), SONG_OBJ, e),
                },
                "active" => match value.get() {
                    Ok(val) => {
                        self.active.set(val);
                        self.opacity.set(if val { 1.0 } else { 0.0 });
                    }
                    Err(e) => print_gobject_prop_set_err(prop.name(), SONG_OBJ, e),
                },
                "opacity" => match value.get() {
                    Ok(val) => self.opacity.set(val),
                    Err(e) => print_gobject_prop_set_err(prop.name(), SONG_OBJ, e),
                },
                _ => unimplemented!(),
            }
        }

        fn property(&self, _id: usize, prop: &glib::ParamSpec) -> glib::Value {
            match prop.name() {
                "index" => self.index.get().to_value(),
                "file-uri" => self.file_uri.borrow().to_str().to_value(),
                "file-path" => self.file_path.borrow().to_str().to_value(),
                "song-name" => self.song_name.borrow().to_value(),
                "album-name" => self.album_name.borrow().to_value(),
                "artist-name" => self.artist_name.borrow().to_value(),
                "album-artist" => self.album_artist.borrow().to_value(),
                "cover-hash" => self.cover_hash.borrow().to_value(),
                "track-number" => self.track_number.get().to_value(),
                "album-song-index" => self.album_song_index.get().to_value(),
                "duration" => self.duration.get().to_value(),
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
    pub struct SongObj(ObjectSubclass<imp::SongObj>);
}

impl Display for SongObj {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.song_name())
    }
}

impl SongObj {
    pub fn from_model(song: &crate::models::Song) -> Self {
        glib::Object::builder()
            .property("index", song.index)
            .property("file-uri", &song.file_uri)
            .property("file-path", &song.file_path)
            .property("song-name", &song.song_name)
            .property("album-name", &song.album_name)
            .property("artist-name", &song.artist_name)
            .property("album-artist", &song.album_artist)
            .property("cover-hash", &song.cover_hash)
            .property("track-number", song.track_number)
            .property("duration", song.duration)
            .property("active", song.active)
            .build()
    }

    pub fn from_iter<'a, I: Iterator<Item = &'a crate::models::Song>>(iter: I) -> Vec<Self> {
        iter.map(Self::from_model).collect()
    }

    pub fn index(&self) -> u32 {
        self.property("index")
    }

    pub fn file_uri(&self) -> PathBuf {
        PathBuf::from(self.property::<String>("file-uri"))
    }

    pub fn file_path(&self) -> PathBuf {
        PathBuf::from(self.property::<String>("file-path"))
    }

    pub fn song_name(&self) -> String {
        self.property("song-name")
    }

    pub fn album_name(&self) -> String {
        self.property("album-name")
    }

    pub fn artist_name(&self) -> String {
        self.property("artist-name")
    }

    pub fn album_artist(&self) -> String {
        self.property("album-artist")
    }

    pub fn cover_hash(&self) -> String {
        self.property("cover-hash")
    }

    pub fn track_number(&self) -> u32 {
        self.property("track-number")
    }

    pub fn album_song_index(&self) -> u32 {
        self.property("album-song-index")
    }

    pub fn set_album_song_index(&mut self, index: u32) {
        self.imp().album_song_index.set(index);
    }

    pub fn duration(&self) -> u64 {
        self.property("duration")
    }

    pub fn active(&self) -> bool {
        self.property("active")
    }

    pub fn set_active(&self, active: bool) {
        let target = if active { 1.0 } else { 0.0 };
        if let Some(playing_image) = self.imp().playing_image.borrow().clone() {
            if active {
                playing_image.set_visible(true);
            }
            animate_opacity(playing_image, target, &self.imp().fade_timeout);
        }

        self.set_property("active", glib::Value::from(active));
        //self.notify("opacity");
    }

    // pub fn peaks(&self) -> Option<Vec<Peak>> {
    //     self.imp().peaks.borrow().clone()
    // }
    //
    // pub fn set_peaks(&self, peaks: Vec<Peak>) {
    //     *self.imp().peaks.borrow_mut() = Some(peaks);
    // }

    pub fn set_album_obj(&self, album_obj: AlbumObj) {
        *self.imp().album_obj.borrow_mut() = Some(album_obj);
    }

    pub fn get_album_obj(&self) -> Option<AlbumObj> {
        self.imp().album_obj.borrow().clone()
    }

    pub fn set_playing_image(&self, image: gtk::Image) {
        *self.imp().playing_image.borrow_mut() = Some(image);
    }

    pub fn get_playing_image(&self) -> Option<gtk::Image> {
        self.imp().playing_image.borrow().clone()
    }

    // pub fn load_peaks(&self) -> Option<async_channel::Receiver<Vec<Peak>>> {
    //     if self.peaks().is_some() {
    //         return None;
    //     }
    //
    //     let file_uri = self.file_uri().to_str().map(|s| s.to_owned());
    //     let (tx, rx) = async_channel::unbounded();
    //
    //     let tx_clone = tx.clone();
    //     std::thread::spawn(move || {
    //         if let Some(uri) = file_uri {
    //             let path = PathBuf::from(&uri);
    //             if let Some(peaks) = crate::waveform_generator::generate_waveform_blocking(&path) {
    //                 let _ = tx_clone.send_blocking(peaks);
    //             }
    //         }
    //     });
    //
    //     Some(rx)
    // }
}
