use std::{
    cell::RefCell, collections::HashMap, fmt::Display, path::PathBuf, rc::Rc, time::Instant,
};

use color_thief::Color;
use gtk::{
    gdk::{self, Key},
    glib,
};

use crate::music_controller::MusicAction;

pub const KEYBIND_PLAY_KEY: &str = "keybind-play";
pub const KEYBIND_NEXT_SONG_KEY: &str = "keybind-next-song";
pub const KEYBIND_PREV_SONG_KEY: &str = "keybind-prev-song";
pub const KEYBIND_NEXT_ALBUM_KEY: &str = "keybind-next-album";
pub const KEYBIND_PREV_ALBUM_KEY: &str = "keybind-prev-album";
pub const KEYBIND_SEEK_FORWARD_KEY: &str = "keybind-seek-forward";
pub const KEYBIND_SEEK_BACK_KEY: &str = "keybind-seek-back";

pub const GS_CURRENT_SONG: &str = "current-song";
pub const GS_WIDTH: &str = "width";
pub const GS_HEIGHT: &str = "height";
pub const GS_MUSIC_DIR: &str = "music-dir";
pub const GS_MATCH_COVERS: &str = "match-covers";
pub const GS_VOLUME: &str = "volume";
pub const GS_KEYBINDS: &str = "keybindings";
pub const GS_DOCK_MARQUEE: &str = "dock-marquee";

pub struct MusicLibrary {
    pub covers: Option<HashMap<String, Cover>>,
    pub artists: Option<Vec<Artist>>,
}

#[derive(Clone)]
pub struct Cover {
    pub file_path: PathBuf,
    pub texture: gdk::Texture,
    pub palette: Vec<Color>,
}

pub struct Artist {
    pub artist_name: String,
    pub cover_hash: String,
    pub albums: Option<HashMap<String, Album>>,
    pub albums_ordered: Option<Vec<Album>>,
    pub active: bool,
    pub index: usize,
}

impl Display for Artist {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.artist_name)
    }
}

pub struct Album {
    pub album_name: String,
    pub artist_name: String,
    pub cover_hash: String,
    pub release_date: u32,
    pub song_count: u32,
    pub runtime: u64,
    pub songs: Option<Vec<Song>>,
    pub active: bool,
}

impl Display for Album {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.album_name)
    }
}

#[derive(Default)]
pub struct Song {
    pub index: u32,
    pub file_uri: String,
    pub file_path: String,
    pub song_name: String,
    pub album_name: String,
    pub artist_name: String,
    pub album_artist: String,
    pub cover_hash: String,
    pub track_number: u32,
    pub duration: u64,
    pub active: bool,
}

impl Display for Song {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.song_name)
    }
}

pub struct ScaledImage {
    pub image_bytes: Vec<u8>,
    pub width: u32,
    pub height: u32,
    pub has_alpha: bool,
}

pub struct SongMetadata {
    pub song_name: String,
    pub artist_name: String,
    pub album_name: String,
    pub album_artist: String,
    pub year: u16,
    pub track_number: u32,
    pub duration: u64,
    pub orphan: bool,
}

impl Default for SongMetadata {
    fn default() -> SongMetadata {
        SongMetadata {
            song_name: "Unknown Song".to_string(),
            artist_name: "Unknown Artist".to_string(),
            album_name: "Unknown Album".to_string(),
            album_artist: "".to_string(),
            year: 0,
            track_number: 1,
            duration: 0,
            orphan: true,
        }
    }
}

// #[derive(Debug)]
// pub enum MusicSkipError {
//     Borrow,
//     Position,
//     SongBoundary,
// }

#[derive(Debug, Clone)]
pub enum PlayerControlAction {
    Play,
    SeekForwards,
    SeekBackwards,
    NextSong,
    PreviousSong,
    NextAlbum,
    PreviousAlbum,
}

#[derive(Debug, Clone)]
pub struct PlayerControlKeys {
    pub play: gdk::Key,
    pub next_song: gdk::Key,
    pub prev_song: gdk::Key,
    pub next_album: gdk::Key,
    pub prev_album: gdk::Key,
    pub seek_forwards: gdk::Key,
    pub seek_backward: gdk::Key,
}

impl Default for PlayerControlKeys {
    fn default() -> Self {
        Self {
            play: gdk::Key::space,
            next_song: gdk::Key::Right,
            prev_song: gdk::Key::Left,
            next_album: gdk::Key::Down,
            prev_album: gdk::Key::Up,
            seek_forwards: gdk::Key::Page_Down,
            seek_backward: gdk::Key::Page_Up,
        }
    }
}

impl PlayerControlKeys {
    pub fn match_get_action(&self, key: Key) -> Option<MusicAction> {
        if self.play == key {
            return Some(MusicAction::TogglePlay);
        }

        if self.next_song == key {
            return Some(MusicAction::Next);
        }

        if self.prev_song == key {
            return Some(MusicAction::Previous);
        }

        if self.next_album == key {
            return Some(MusicAction::NextAlbum);
        }

        if self.prev_album == key {
            return Some(MusicAction::PreviousAlbum);
        }

        if self.seek_forwards == key {
            return Some(MusicAction::SeekForward);
        }

        if self.seek_backward == key {
            return Some(MusicAction::SeekBackward);
        }

        None
    }
}

pub enum MusicLoadError {
    NoSongsFound,
    GtkCast(String),
    Borrow(String),
}

impl Display for MusicLoadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            MusicLoadError::NoSongsFound => write!(f, "No songs were found"),
            MusicLoadError::GtkCast(item) => write!(f, "Gtk cast to {} failed", item),
            MusicLoadError::Borrow(item) => write!(f, "Failed to {} from window", item),
        }
    }
}

pub struct FadeState {
    pub start_time: Instant,
    pub start_opacity: f64,
    pub target_opacity: f64,
    pub timeout_ref: Rc<RefCell<Option<glib::SourceId>>>,
}
