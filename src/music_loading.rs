use crate::models::{Album, Artist, Cover, MusicLibrary, ScaledImage, Song, SongMetadata};
use color_thief::{Color, ColorFormat, get_palette};
use fast_image_resize as fr;
use glib::prelude::Cast;
use gtk::gdk::{MemoryFormat, MemoryTexture, Texture};
use gtk::glib;
use image::ImageEncoder;
use image::codecs::png::PngEncoder;
use lofty::prelude::{Accessor, AudioFile, ItemKey, TaggedFileExt};
use lofty::read_from_path;
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::collections::HashMap;
use std::error::Error;
use std::fs;
use std::fs::{File, create_dir};
use std::io::BufWriter;
use std::path::{Path, PathBuf};
use url::Url;

const IMAGE_CACHE_SIZE: u32 = 200;

const UNKNOWN_ARTIST: &str = "Unknown Artist";
const UNKNOWN_ALBUM: &str = "Unknown Album";
const UNKNOWN_SONG: &str = "Unknown Song";

// TODO: Cleanup error handling
// TODO: Change directory to phonon and make getting cache flatpak friendly
pub fn collect_songs(music_dir: PathBuf) -> Result<MusicLibrary, Box<dyn Error>> {
    let cache_dir = glib::user_cache_dir().join("bs-player");
    let covers_dir = cache_dir.clone().join("covers");
    let mut covers: HashMap<String, Cover>;
    let mut cover_dir_exists = covers_dir.exists();

    if !cover_dir_exists {
        match create_dir(&covers_dir) {
            Ok(_) => cover_dir_exists = true,
            Err(e) => {
                let msg = format!(
                    "Failed to create covers directory at {}: {}",
                    covers_dir.as_path().display(),
                    e
                );

                println!("{}", msg);
            }
        }
    }

    if cover_dir_exists {
        covers = collect_cached_covers(covers_dir)?;
    } else {
        covers = HashMap::new();
    }

    let mut artists: HashMap<String, Artist> = HashMap::new();
    walk_collect_songs(music_dir, &mut artists, &mut covers)?;

    let mut artists_sorted: Vec<Artist> = artists.into_values().collect();
    artists_sorted.sort_by_key(|a| a.artist_name.to_lowercase());

    let mut songs_sorted: Vec<Song> = Vec::new();
    let mut index: u32 = 0;

    for (artist_index, artist) in artists_sorted.iter_mut().enumerate() {
        artist.index = artist_index;
        if let Some(albums) = artist.albums.take() {
            let mut albums_sorted: Vec<Album> = albums.into_values().collect();
            albums_sorted.sort_by_key(|a| a.album_name.to_lowercase());
            albums_sorted.sort_by_key(|a| a.release_date);
            artist.albums_ordered = Some(albums_sorted);
            artist.albums = None;

            if let Some(albums) = artist.albums_ordered.as_mut() {
                if let Some(a) = albums.last() {
                    artist.cover_hash = a.cover_hash.to_string()
                }

                for album in albums {
                    if let Some(mut songs) = album.songs.take() {
                        songs.sort_by_key(|s| s.track_number);
                        album.song_count = songs.len() as u32;
                        let mut runtime = 0;
                        songs.iter_mut().enumerate().for_each(|(i, song)| {
                            runtime += song.duration;
                            song.index = (i + index as usize) as u32;
                        });
                        album.runtime = runtime;
                        songs_sorted.extend(songs);
                        index += album.song_count;
                    }
                    album.songs = None;
                }
            }
        }
    }

    Ok(MusicLibrary {
        covers: Some(covers),
        artists: Some(artists_sorted),
        songs: Some(songs_sorted),
    })
}

fn collect_cached_covers(covers_dir: PathBuf) -> Result<HashMap<String, Cover>, Box<dyn Error>> {
    let mut covers: HashMap<String, Cover> = HashMap::new();

    for entry in fs::read_dir(covers_dir)? {
        let file = entry?;
        let file_path = file.path();
        let is_png = match file_path.extension() {
            Some(ext) => ext == "png",
            None => false,
        };

        if file.file_type()?.is_dir() || !is_png {
            continue;
        }

        let key = match file.file_name().to_str() {
            Some(k) => k[..k.len() - 4].to_string(),
            None => {
                eprintln!("Failed to get cached cover art name from filesystem");
                continue;
            }
        };

        let cover_bytes = match fs::read(file.path()) {
            Ok(bytes) => glib::Bytes::from(&bytes),
            Err(e) => {
                eprintln!("Failed to read cover art file: {}", e);
                continue;
            }
        };

        let (image, colors) = match get_cached_image_and_palette(&cover_bytes) {
            Ok((i, c)) => (i, c),
            Err(e) => return Err(format!("failed to get cached image: {}", e).into()),
        };

        let texture = get_texture(&image);

        let cover = Cover {
            file_path,
            texture,
            palette: colors,
        };

        covers.insert(key, cover);
    }

    Ok(covers)
}

fn walk_collect_songs(
    music_dir: PathBuf,
    artists: &mut HashMap<String, Artist>,
    covers: &mut HashMap<String, Cover>,
) -> Result<(), Box<dyn Error>> {
    for entry in fs::read_dir(music_dir)? {
        let file = entry?;
        let file_path = file.path();
        let file_name = match file_path.file_name() {
            None => {
                eprintln!("Failed to get file name from filesystem");
                continue;
            }
            Some(f) => f.to_string_lossy().to_string(),
        };

        if file_name.starts_with('.') {
            continue;
        }

        if file.file_type()?.is_dir() {
            walk_collect_songs(file_path, artists, covers)?;
            continue;
        }

        let file_ext = match file_path.extension() {
            None => continue,
            Some(f) => f,
        };

        let path = file_path.parent().and_then(|p| p.to_str()).unwrap_or("");
        let hash = if path.is_empty() {
            "".to_string()
        } else {
            hash_str(path)
        };

        if file_ext == "png" || file_ext == "jpeg" || file_ext == "jpg" {
            if covers.contains_key(&hash) {
                continue;
            }

            let cover = match process_new_cover(&file_path, &hash) {
                Ok(c) => c,
                Err(e) => {
                    eprintln!("{}", e);
                    continue;
                }
            };

            covers.insert(hash, cover);
            continue;
        }

        match file_ext.to_str() {
            Some(s) => {
                if !is_music_file(s) {
                    continue;
                }
            }
            None => continue,
        };

        // TODO: Look into whether I need g_streamer backup to get duration
        let metadata = match get_metadata(&file_path) {
            Ok(m) => m,
            Err(e) => {
                eprintln!("{}", e);
                continue;
            }
        };

        // TODO: Handle errors gracefully and surface it to UI
        let file_path_uri = match Url::from_file_path(&file_path) {
            Ok(u) => u,
            Err(e) => {
                eprintln!("Failed to convert path to URI: {:?}", e);
                continue;
            }
        };

        let mut artist_name = metadata.artist_name;
        let mut album_artist = metadata.album_artist;
        if artist_name.is_empty() {
            if album_artist.is_empty() {
                artist_name = UNKNOWN_ARTIST.to_string();
                album_artist = UNKNOWN_ARTIST.to_string();
            } else {
                artist_name = album_artist.to_string();
            }
        } else if album_artist.is_empty() {
            album_artist = artist_name.to_string();
        }

        let mut artist_key = album_artist.clone();
        artist_key.make_ascii_lowercase();

        let artist = artists.entry(artist_key).or_insert(Artist {
            artist_name: album_artist.to_string(),
            cover_hash: "".to_string(),
            albums: Some(HashMap::new()),
            albums_ordered: None,
            active: false,
            index: 0,
        });

        let album = match &mut artist.albums {
            Some(albums) => albums
                .entry(metadata.album_name.to_string())
                .or_insert(Album {
                    album_name: metadata.album_name.to_string(),
                    artist_name: album_artist.to_string(),
                    cover_hash: if metadata.album_name == UNKNOWN_ALBUM {
                        "".to_string()
                    } else {
                        hash.to_string()
                    },
                    release_date: metadata.year as u32,
                    song_count: 0,
                    runtime: 0,
                    songs: Some(vec![]),
                    active: false,
                }),
            None => {
                eprintln!(
                    "Album key {} is missing. This should not happen!",
                    metadata.album_name
                );
                continue;
            }
        };

        if let Some(songs) = album.songs.as_mut() {
            songs.push(Song {
                index: 0,
                file_path: file_path.display().to_string(),
                file_uri: file_path_uri.to_string(),
                song_name: metadata.song_name.to_string(),
                album_name: metadata.album_name.to_string(),
                artist_name: artist_name.to_string(),
                album_artist: album_artist.to_string(),
                cover_hash: if metadata.orphan {
                    "".to_string()
                } else {
                    hash
                },
                track_number: metadata.track_number,
                duration: metadata.duration,
                active: false,
            })
        }
    }

    Ok(())
}

fn get_metadata(song_path: &PathBuf) -> Result<SongMetadata, Box<dyn Error>> {
    let tagged_file = read_from_path(song_path)?;

    let props = tagged_file.properties();
    let duration = props.duration().as_secs();

    let tag = match tagged_file.primary_tag() {
        None => {
            eprintln!("Failed to get song metadata for {}", song_path.display());
            let metadata = SongMetadata {
                duration,
                ..SongMetadata::default()
            };
            return Ok(metadata);
        }
        Some(t) => t,
    };

    let song = tag.title().unwrap_or(Cow::from(UNKNOWN_SONG));
    let artist = tag.artist().unwrap_or(Cow::from(""));
    let album = tag.album().unwrap_or(song.clone());
    let album_artist = tag.get_string(ItemKey::AlbumArtist).unwrap_or("");
    let track_number = tag.track().unwrap_or(0);
    let year = match tag.date() {
        None => 0,
        Some(d) => d.year,
    };

    Ok(SongMetadata {
        song_name: song.to_string(),
        artist_name: artist.to_string(),
        album_name: album.to_string(),
        album_artist: album_artist.to_string(),
        year,
        track_number,
        duration,
        orphan: false,
    })
}

fn process_new_cover(file_path: &PathBuf, hash: &str) -> Result<Cover, Box<dyn Error>> {
    let cover_bytes = match fs::read(file_path) {
        Ok(bytes) => glib::Bytes::from(&bytes),
        Err(e) => return Err(format!("Failed to read cover art file: {}", e).into()),
    };

    let cache_dir = glib::user_cache_dir();
    let cover_dir = cache_dir.as_path().join("bs-player/covers");
    let cover_path = cover_dir.join(format!("{}.png", hash));

    let scaled_cover = match scale_and_cache_image(&cover_bytes, cover_path.as_path()) {
        Ok(s) => s,
        Err(e) => {
            return Err(format!("Failed to process cover: {}", e).into());
        }
    };

    let colors = palette(&scaled_cover);
    let texture = get_texture(&scaled_cover);

    Ok(Cover {
        file_path: cover_path,
        texture,
        palette: colors,
    })
}

fn palette(image: &ScaledImage) -> Vec<Color> {
    get_palette(
        &image.image_bytes,
        if image.has_alpha {
            ColorFormat::Rgba
        } else {
            ColorFormat::Rgb
        },
        5,
        4,
    )
    .unwrap_or_else(|e| {
        eprintln!("Failed to get palette from cover art file: {}", e);
        vec![]
    })
}

fn get_cached_image_and_palette(
    raw_downloaded_bytes: &[u8],
) -> Result<(ScaledImage, Vec<Color>), Box<dyn Error + Send + Sync>> {
    let img = image::load_from_memory(raw_downloaded_bytes)?;
    let width = img.width();
    let height = img.height();
    let has_alpha = img.color().has_alpha();

    let image = ScaledImage {
        image_bytes: img.into_bytes(),
        width,
        height,
        has_alpha,
    };

    let colors = palette(&image);

    Ok((image, colors))
}

fn scale_and_cache_image(
    raw_downloaded_bytes: &[u8],
    cache_path: &Path,
) -> Result<ScaledImage, Box<dyn Error + Send + Sync>> {
    let img = image::load_from_memory(raw_downloaded_bytes)?;
    let has_alpha = img.color().has_alpha();

    let scale_factor: f64;
    let new_width: u32;
    let new_height: u32;

    if img.width() > IMAGE_CACHE_SIZE {
        scale_factor = IMAGE_CACHE_SIZE as f64 / img.width() as f64;
        new_height = (img.height() as f64 * scale_factor) as u32;
        new_width = IMAGE_CACHE_SIZE;
    } else if img.height() > IMAGE_CACHE_SIZE {
        scale_factor = IMAGE_CACHE_SIZE as f64 / img.height() as f64;
        new_width = (img.width() as f64 * scale_factor) as u32;
        new_height = IMAGE_CACHE_SIZE;
    } else {
        new_width = img.width();
        new_height = img.height();
    }

    let raw_bytes = resize(img, new_width, new_height)?;

    let file = File::create(cache_path)?;
    let mut writer = BufWriter::new(file);

    if has_alpha {
        PngEncoder::new(&mut writer).write_image(
            &raw_bytes,
            new_width,
            new_height,
            image::ExtendedColorType::Rgba8,
        )?;
    } else {
        PngEncoder::new(&mut writer).write_image(
            &raw_bytes,
            new_width,
            new_height,
            image::ExtendedColorType::Rgb8,
        )?;
    }

    Ok(ScaledImage {
        image_bytes: raw_bytes,
        width: new_width,
        height: new_height,
        has_alpha,
    })
}

fn resize(
    dynamic_img: image::DynamicImage,
    target_width: u32,
    target_height: u32,
) -> Result<Vec<u8>, Box<dyn Error + Send + Sync>> {
    let src_width = dynamic_img.width();
    let src_height = dynamic_img.height();

    let (raw_pixels, pixel_type) = match dynamic_img.color().has_alpha() {
        true => (dynamic_img.to_rgba8().into_raw(), fr::PixelType::U8x4),
        false => (dynamic_img.to_rgb8().into_raw(), fr::PixelType::U8x3),
    };

    let src_image = fr::images::Image::from_vec_u8(src_width, src_height, raw_pixels, pixel_type)?;

    let mut dst_image = fr::images::Image::new(target_width, target_height, pixel_type);

    let mut resizer = fr::Resizer::new();
    let options =
        fr::ResizeOptions::new().resize_alg(fr::ResizeAlg::Convolution(fr::FilterType::CatmullRom));

    match resizer.resize(&src_image, &mut dst_image, &options) {
        Ok(()) => {}
        Err(e) => {
            eprintln!("Failed to resize image: {}", e);
        }
    }

    Ok(dst_image.into_vec())
}

fn get_texture(scaled_image: &ScaledImage) -> Texture {
    let bytes_per_pixel = if scaled_image.has_alpha { 4 } else { 3 };
    let row_stride = scaled_image.width * bytes_per_pixel;

    let glib_bytes = glib::Bytes::from(&scaled_image.image_bytes);

    let format = if scaled_image.has_alpha {
        MemoryFormat::R8g8b8a8
    } else {
        MemoryFormat::R8g8b8
    };

    let memory_texture = MemoryTexture::new(
        scaled_image.width as i32,
        scaled_image.height as i32,
        format,
        &glib_bytes,
        row_stride as usize,
    );

    memory_texture.upcast::<Texture>()
}

pub fn hash_str(val: &str) -> String {
    let mut hasher = Sha256::new();
    hasher.update(val.as_bytes());
    let hash_bytes = hasher.finalize();

    let mut result = String::with_capacity(64);
    for &byte in hash_bytes.iter() {
        result.push_str(&format!("{:02x}", byte));
    }

    result
}

pub fn is_music_file(file: &str) -> bool {
    file.ends_with("mp3")
        || file.ends_with("mp4")
        || file.ends_with("wav")
        || file.ends_with("ogg")
        || file.ends_with("flac")
        || file.ends_with("m4a")
}
