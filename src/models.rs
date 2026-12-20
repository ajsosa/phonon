use std::{
    cell::RefCell, collections::HashMap, fmt::Display, path::PathBuf, rc::Rc, time::Instant,
};

use color_thief::Color;
use gtk::{gdk, glib};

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
