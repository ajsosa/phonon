use futures::{StreamExt, stream};
use gstreamer::ClockTime;
use gtk::{
    gio::prelude::SettingsExt,
    glib::{self, ControlFlow, clone, subclass::types::ObjectSubclassIsExt},
};
use std::{
    cell::{Cell, RefCell},
    cmp::Ordering,
    ops::{Add, Sub},
    rc::Rc,
    time::Duration,
};

use crate::{models::GS_CURRENT_SONG, song::SongObj, window::Window};

const VOLUME_FADE_INTERVAL_MS: u64 = 20;
const SKIP_TIME_SECONDS: u64 = 5;

enum ControlEvent {
    Action(MusicAction),
    Gst(GstEvent),
}

pub enum GstEvent {
    UpdatePosition { position: f64 },
    SongEnded,
}

pub enum MusicAction {
    TogglePlay,
    SetSong { song: SongObj },
    Play { song: Option<SongObj> },
    Stop,
    Pause,
    Next,
    NextAlbum,
    PreviousAlbum,
    Previous,
    SeekForward,
    SeekBackward,
    Volume { val: f64 },
    Shuffle { val: bool },
    Seek { position: f64 },
}

#[derive(Clone)]
pub enum MusicStatus {
    SongSet { song: SongObj },
    Playing { song: Option<SongObj> },
    Stopped,
    UpdatePosition { position: f64, duration: f64 },
}

pub struct MusicController {
    action_receiver: async_channel::Receiver<MusicAction>,
    action_sender: async_channel::Sender<MusicAction>,
    status_sender: async_broadcast::Sender<MusicStatus>,
    gst_event_receiver: async_channel::Receiver<GstEvent>,
    gst_event_sender: async_channel::Sender<GstEvent>,
    gst_player: gstreamer_play::Play,
    current_song: Option<SongObj>,
    volume: f64,
    track_duration: f64,
    track_remaining: f64,
    track_total: f64,
    fade_engine: Rc<RefCell<FadeEngine>>,
    first_play: Cell<bool>,
    shuffle: Cell<bool>,
    is_playing: Cell<bool>,
}

impl MusicController {
    pub fn init_controller(
        win: &Window,
        volume: f64,
    ) -> (
        async_channel::Sender<MusicAction>,
        async_broadcast::Receiver<MusicStatus>,
    ) {
        gstreamer::init().expect("Failed to initialize gstreamer");
        let gst_player = gstreamer_play::Play::default();
        gst_player.set_video_track_enabled(false);
        gst_player.set_volume(0.0);

        let mut new_volume = volume * 0.01;
        new_volume *= new_volume;

        let (action_sender, action_receiver) = async_channel::unbounded();
        let (status_sender, status_receiver) = async_broadcast::broadcast(16);
        let (gst_event_sender, gst_event_receiver) = async_channel::unbounded();

        let controller = Self {
            action_receiver: action_receiver.clone(),
            action_sender: action_sender.clone(),
            status_sender: status_sender.clone(),
            gst_event_receiver,
            gst_event_sender,
            gst_player,
            current_song: None,
            volume: new_volume,
            track_duration: 0.0,
            track_remaining: 0.0,
            track_total: 0.0,
            fade_engine: Rc::new(RefCell::new(FadeEngine::new())),
            first_play: Cell::new(true),
            shuffle: Cell::new(false),
            is_playing: Cell::new(false),
        };

        controller.init(win);

        (action_sender, status_receiver)
    }

    fn init(self, win: &Window) {
        self.setup_signals();

        let stream = stream::select(
            self.action_receiver.clone().map(ControlEvent::Action),
            self.gst_event_receiver.clone().map(ControlEvent::Gst),
        );

        let status_sender = self.status_sender.clone();
        glib::spawn_future_local(clone!(
            #[weak]
            win,
            async move {
                let mut controller = self;
                let mut stream = std::pin::pin!(stream);
                while let Some(event) = stream.next().await {
                    match event {
                        ControlEvent::Action(action) => {
                            controller.handle_action(&win, action, status_sender.clone())
                        }
                        ControlEvent::Gst(event) => controller.handle_gst_event(event),
                    }
                }
            }
        ));
    }

    fn setup_signals(&self) {
        let bus = self.gst_player.message_bus();
        let sender = self.gst_event_sender.clone();
        bus.set_sync_handler(clone!(move |_bus, msg| {
            let Ok(play_msg) = gstreamer_play::PlayMessage::parse(msg) else {
                return gstreamer::BusSyncReply::Drop;
            };

            match play_msg {
                gstreamer_play::PlayMessage::Error(message) => {
                    eprintln!("GStreamer error: {}", message.error());
                }
                gstreamer_play::PlayMessage::Warning(message) => {
                    eprintln!("GStreamer warning: {}", message.error());
                }
                gstreamer_play::PlayMessage::EndOfStream(_) => {
                    let _ = sender.try_send(GstEvent::SongEnded);
                }
                gstreamer_play::PlayMessage::PositionUpdated(message) => {
                    if let Some(position) = message.position() {
                        let pos = position.seconds_f64();
                        let _ = sender.try_send(GstEvent::UpdatePosition { position: pos });
                    }
                }
                gstreamer_play::PlayMessage::SeekDone(message) => {
                    if let Some(position) = message.position() {
                        let pos = position.seconds_f64();
                        let _ = sender.try_send(GstEvent::UpdatePosition { position: pos });
                    }
                }
                _ => {}
            }

            gstreamer::BusSyncReply::Drop
        }));
    }

    pub fn set_new_song(&mut self, new_song: &SongObj) -> bool {
        if let Some(current) = self.current_song.as_ref() {
            if *current == *new_song {
                return false;
            }

            current.set_active(false);
        }

        self.current_song = Some(new_song.clone());
        new_song.set_active(true);

        self.gst_player.stop();
        self.track_duration = new_song.duration() as f64;
        self.track_remaining = self.track_duration;
        self.track_total = self.track_duration;

        if let Some(file_path) = new_song.file_uri().to_str() {
            self.gst_player.set_uri(Some(file_path));
        } else {
            eprintln!("Failed to set track uri");
        }

        true
    }

    pub fn play(&self) {
        if self.first_play.get() {
            self.gst_player.set_volume(self.volume);
            self.gst_player.play();
            self.first_play.set(false);
        }

        if self.fade_engine.borrow().fading_in {
            return;
        }

        let gst_player = self.gst_player.clone();
        let engine = Rc::clone(&self.fade_engine);

        {
            let mut engine = self.fade_engine.borrow_mut();
            engine.target_volume = self.volume;
            engine.fading_in = true;
            engine.fade_in_step = 0;
            engine.start_volume = self.gst_player.volume();
            engine.playing_state = MusicStatus::Playing { song: None };
        }

        self.is_playing.replace(true);
        self.gst_player.play();

        glib::timeout_add_local(Duration::from_millis(VOLUME_FADE_INTERVAL_MS), move || {
            let mut engine = engine.borrow_mut();
            engine.tick(&gst_player)
        });
    }

    pub fn pause(&mut self, stop: bool) {
        if self.fade_engine.borrow().fading_in {
            self.fade_engine.borrow_mut().fading_in = false;
        }

        let gst_player = self.gst_player.clone();
        let engine = Rc::clone(&self.fade_engine);

        {
            let mut engine = self.fade_engine.borrow_mut();
            engine.target_volume = 0.0;
            engine.fading_out = true;
            engine.fade_out_step = 0;
            engine.stop = stop;
            engine.start_volume = self.gst_player.volume();
        }

        self.is_playing.replace(false);

        glib::timeout_add_local(Duration::from_millis(VOLUME_FADE_INTERVAL_MS), move || {
            let mut engine = engine.borrow_mut();
            engine.tick(&gst_player)
        });
    }

    pub fn seek_to(&mut self, seconds: f64) {
        let position = ClockTime::from_seconds(seconds as u64);
        self.gst_player.seek(position);
    }

    // TODO: Is there a better way than to pass the whole damn window?
    // Maybe music controller should own the song list?
    fn handle_action(
        &mut self,
        win: &Window,
        action: MusicAction,
        sender: async_broadcast::Sender<MusicStatus>,
    ) {
        match action {
            MusicAction::SetSong { song } => {
                self.set_new_song(&song);
                win.set_app_title(
                    format!("{} - {}", song.artist_name(), song.song_name()).as_str(),
                );
                set_settings_current_song(win, song.clone());
                let _ = sender.try_broadcast(MusicStatus::SongSet { song });
            }
            MusicAction::TogglePlay => {
                if self.is_playing.get() {
                    self.pause(false);
                    let _ = sender.try_broadcast(MusicStatus::Stopped);
                } else {
                    self.play();
                    let _ = sender.try_broadcast(MusicStatus::Playing { song: None });
                }
            }
            MusicAction::Play { song } => {
                let mut song_clone = None;
                if let Some(song) = song {
                    win.set_app_title(
                        format!("{} - {}", song.artist_name(), song.song_name()).as_str(),
                    );
                    self.set_new_song(&song);
                    song_clone = Some(song.clone());
                    set_settings_current_song(win, song);
                }
                let _ = sender.try_broadcast(MusicStatus::Playing { song: song_clone });
                self.play();
            }
            MusicAction::Stop | MusicAction::Pause => {
                let _ = sender.try_broadcast(MusicStatus::Stopped);
                self.pause(false)
            }
            MusicAction::Seek { position } => {
                if let Some(song) = self.current_song.as_ref() {
                    let pos = position * song.duration() as f64;
                    self.seek_to(pos);
                    if !self.is_playing.get() {
                        self.play();
                        let _ = sender.try_broadcast(MusicStatus::Playing { song: None });
                    }
                }
            }
            MusicAction::Next => {
                if let Some(song) = self.current_song.as_ref() {
                    if song.index() as usize == win.imp().songs.borrow().len() - 1 {
                        let _ = self.status_sender.try_broadcast(MusicStatus::Stopped);
                        return;
                    }

                    let song_guard = win.imp().songs.borrow();

                    let new_song: Option<&SongObj> = if self.shuffle.get() {
                        let count = song_guard.len();
                        let index = rand::random_range(..count);
                        song_guard.get(index)
                    } else {
                        song_guard.get(song.index() as usize + 1)
                    };

                    if let Some(new_song) = new_song {
                        let _ = self.action_sender.try_send(MusicAction::Play {
                            song: Some(new_song.clone()),
                        });
                    }
                }
            }
            MusicAction::Previous => {
                if let Some(song) = self.current_song.as_ref() {
                    if song.index() == 0 {
                        return;
                    }

                    let song_guard = win.imp().songs.borrow();
                    let new_song = song_guard.get(song.index() as usize - 1);
                    if let Some(new_song) = new_song {
                        let _ = self.action_sender.try_send(MusicAction::Play {
                            song: Some(new_song.clone()),
                        });
                    }
                }
            }
            MusicAction::NextAlbum => {
                if let Some(song) = self.current_song.as_ref()
                    && let Some(album) = song.get_album_obj()
                {
                    let index = song.index() + album.song_count() - song.album_song_index();

                    if index as usize == win.imp().songs.borrow().len() - 1 {
                        return;
                    }

                    let song_guard = win.imp().songs.borrow();
                    let new_song = song_guard.get(index as usize);

                    if let Some(new_song) = new_song {
                        let _ = self.action_sender.try_send(MusicAction::Play {
                            song: Some(new_song.clone()),
                        });
                    }
                }
            }
            MusicAction::PreviousAlbum => {
                if let Some(song) = self.current_song.as_ref()
                    && let Some(album) = song.get_album_obj()
                {
                    if song.index() < album.song_count() {
                        return;
                    }

                    let index = song.index() - album.song_count();

                    let song_guard = win.imp().songs.borrow();
                    let new_song = song_guard.get(index as usize);

                    if let Some(new_song) = new_song {
                        let _ = self.action_sender.try_send(MusicAction::Play {
                            song: Some(new_song.clone()),
                        });
                    }
                }
            }
            MusicAction::SeekForward => {
                if let Some(position) = self.gst_player.position() {
                    if let Some(song) = self.current_song.as_ref() {
                        let new_pos = position.add(ClockTime::from_seconds(SKIP_TIME_SECONDS));
                        let song_length = ClockTime::from_seconds(song.duration());

                        if song_length.cmp(&new_pos) != Ordering::Less {
                            self.gst_player.seek(new_pos);
                            if !self.is_playing.get() {
                                self.play();
                                let _ = sender.try_broadcast(MusicStatus::Playing { song: None });
                            }
                        }
                    }
                } else {
                    println!("Failed to get gstreamer player position");
                }
            }
            MusicAction::SeekBackward => {
                if let Some(position) = self.gst_player.position() {
                    let seconds = ClockTime::from_seconds(SKIP_TIME_SECONDS);
                    if position.cmp(&seconds) != Ordering::Less {
                        let new_position = position.sub(seconds);
                        self.gst_player.seek(new_position);
                        if !self.is_playing.get() {
                            self.play();
                            let _ = sender.try_broadcast(MusicStatus::Playing { song: None });
                        }
                    }
                } else {
                    println!("Failed to get gstreamer player position");
                }
            }
            MusicAction::Volume { val } => {
                self.volume = val;
                let engine = self.fade_engine.borrow();
                if let MusicStatus::Playing { .. } = engine.playing_state
                    && !engine.fading_in
                    && !engine.fading_out
                {
                    self.gst_player.set_volume(val);
                }
            }
            MusicAction::Shuffle { val } => {
                self.shuffle.replace(val);
            }
        }
    }

    fn handle_gst_event(&mut self, event: GstEvent) {
        match event {
            GstEvent::UpdatePosition { position } => {
                if let Some(song) = self.current_song.as_ref() {
                    let _ = self
                        .status_sender
                        .try_broadcast(MusicStatus::UpdatePosition {
                            position,
                            duration: song.duration() as f64,
                        });
                }
            }
            GstEvent::SongEnded => {
                let _ = self.action_sender.try_send(MusicAction::Next);
            }
        }
    }
}

fn set_settings_current_song(win: &Window, song: SongObj) {
    if let Some(settings) = win.imp().settings.get() {
        match settings.set_uint(GS_CURRENT_SONG, song.index()) {
            Ok(_) => (),
            Err(e) => {
                eprintln!("Failed to write current song to gsettings: {}", e);
            }
        }
    }
}

struct FadeEngine {
    fading_in: bool,
    fading_out: bool,
    fade_in_step: i32,
    fade_out_step: i32,
    start_volume: f64,
    target_volume: f64,
    stop: bool,
    playing_state: MusicStatus,
}

impl FadeEngine {
    fn new() -> Self {
        Self {
            fading_in: false,
            fading_out: false,
            fade_in_step: 0,
            fade_out_step: 0,
            start_volume: 0.0,
            target_volume: 1.0,
            stop: false,
            playing_state: MusicStatus::Stopped,
        }
    }

    fn tick(&mut self, gst_player: &gstreamer_play::Play) -> ControlFlow {
        let fading_in: bool;
        let step = match self.target_volume {
            t if t < 0.01 => {
                fading_in = false;
                self.fade_out_step += 1;
                self.fade_out_step
            }
            _ => {
                fading_in = true;
                self.fade_in_step += 1;
                self.fade_in_step
            }
        };

        let progress = step as f64 * (VOLUME_FADE_INTERVAL_MS as f64 / 200.0);
        let volume = self.start_volume + (self.target_volume - self.start_volume) * progress;

        let at_target = match fading_in {
            true => volume >= 1.0,
            false => volume < 0.01,
        };

        if progress <= 1.0 && !at_target {
            gst_player.set_volume(volume);
            return ControlFlow::Continue;
        }

        gst_player.set_volume(self.target_volume);

        if !fading_in {
            self.fading_out = false;
            self.fade_out_step = 0;
            self.playing_state = MusicStatus::Stopped;
            if self.stop {
                gst_player.stop();
            } else {
                gst_player.pause();
            }
        } else {
            self.fading_in = false;
            self.fade_in_step = 0;
        }

        ControlFlow::Break
    }
}
