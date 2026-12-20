use std::rc::Rc;

use async_broadcast::Receiver;
use async_channel::Sender;
use gtk::{
    gio::{self, prelude::FileExt},
    glib::{self, clone, subclass::types::ObjectSubclassIsExt},
};
use mpris_server::{
    Metadata,
    PlaybackStatus::{self, Paused, Playing},
    Player, Time,
};

use crate::{
    music_controller::{MusicAction, MusicStatus},
    song::SongObj,
};

const ID: &str = "io.binarysystem.phonon";

pub struct Mpris {
    player: Rc<mpris_server::Player>,
}

impl Mpris {
    pub async fn init_mpris(sender: Sender<MusicAction>, receiver: Receiver<MusicStatus>) {
        let builder = Player::builder(ID)
            .identity("Phonon")
            .desktop_entry(ID)
            .can_play(true)
            .can_pause(true)
            .can_go_next(true)
            .can_go_previous(true);

        match builder.build().await {
            Ok(player) => {
                let mpris_task = player.run();
                let mpris = Self {
                    player: Rc::new(player),
                };
                mpris.init(sender, receiver);
                glib::spawn_future_local(mpris_task);
            }
            Err(err) => {
                eprintln!("Failed to create mpris server: {}", err);
            }
        }
    }

    fn init(self, sender: Sender<MusicAction>, mut receiver: Receiver<MusicStatus>) {
        self.player.connect_play_pause(clone!(
            #[strong]
            sender,
            move |_| {
                if let Err(e) = sender.send_blocking(MusicAction::TogglePlay) {
                    eprintln!("Failed to send toggle play: {}", e);
                }
            }
        ));

        self.player.connect_play(clone!(
            #[strong]
            sender,
            move |_| {
                if let Err(e) = sender.send_blocking(MusicAction::Play { song: None }) {
                    eprintln!("Failed to send play: {}", e);
                }
            }
        ));

        self.player.connect_next(clone!(
            #[strong]
            sender,
            move |_| {
                if let Err(e) = sender.send_blocking(MusicAction::Next) {
                    eprintln!("Failed to send next: {}", e);
                }
            }
        ));

        self.player.connect_previous(clone!(
            #[strong]
            sender,
            move |_| {
                if let Err(e) = sender.send_blocking(MusicAction::Previous) {
                    eprintln!("Failed to send previous: {}", e);
                }
            }
        ));

        glib::spawn_future_local(async move {
            while let Ok(msg) = receiver.recv().await {
                match msg {
                    MusicStatus::SongSet { song } => {
                        update_metadata(self.player.clone(), &song);
                    }
                    MusicStatus::Playing { song } => {
                        set_playback_state(self.player.clone(), Playing);

                        if let Some(song) = song {
                            update_metadata(self.player.clone(), &song);
                        }
                    }
                    MusicStatus::Stopped => set_playback_state(self.player.clone(), Paused),
                    _ => {}
                }
            }
        });
    }
}

fn set_playback_state(mpris: Rc<Player>, status: PlaybackStatus) {
    glib::spawn_future_local(clone!(
        #[weak]
        mpris,
        async move {
            if let Err(err) = mpris.set_can_play(true).await {
                eprintln!("Unable to set MPRIS play capability: {err:?}");
            }
            if let Err(err) = mpris.set_playback_status(status).await {
                eprintln!("Unable to set MPRIS playback status: {err:?}");
            }
        }
    ));
}

fn update_metadata(mpris: Rc<Player>, song: &SongObj) {
    let mut metadata = Metadata::new();

    metadata.set_artist(Some(vec![song.artist_name()]));
    metadata.set_title(Some(song.song_name()));
    metadata.set_album(Some(song.album_name()));
    let length = Time::from_secs(song.duration() as i64);
    metadata.set_length(Some(length));

    let mut no_cover = true;
    if let Some(album) = song.imp().album_obj.borrow().as_ref()
        && let Some(cover) = album.imp().cover.borrow().as_ref()
    {
        let file = gio::File::for_path(cover.file_path.clone());
        match file.query_info(
            "standard::type",
            gio::FileQueryInfoFlags::NONE,
            gio::Cancellable::NONE,
        ) {
            Ok(info) if info.file_type() == gio::FileType::Regular => {
                metadata.set_art_url(Some(file.uri()));
                no_cover = false;
            }
            _ => {}
        }
    }

    if no_cover {
        metadata.set_art_url(None::<String>);
    }

    glib::spawn_future_local(clone!(
        #[weak]
        mpris,
        async move {
            if let Err(err) = mpris.set_metadata(metadata).await {
                eprintln!("Unable to set MPRIS metadata: {err:?}");
            }
        }
    ));
}
