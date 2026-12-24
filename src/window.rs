use std::collections::HashMap;
use std::path::PathBuf;

use adw::gdk::Display;
use adw::prelude::AdwDialogExt;
use color_thief::Color;
use gio::glib::subclass::types::ObjectSubclassIsExt;
use gtk::gdk;
use gtk::gio::prelude::SettingsExt;
use gtk::{
    gio::{self, Settings, SettingsBindFlags, SimpleAction},
    glib::{self, Variant, clone},
    prelude::*,
};
use std::thread;

use crate::key_rebind::KeyRebind;
use crate::models::{
    GS_CURRENT_SONG, GS_DOCK_MARQUEE, GS_HEIGHT, GS_KEYBINDS, GS_MATCH_COVERS, GS_MUSIC_DIR,
    GS_VOLUME, GS_WIDTH, KEYBIND_NEXT_ALBUM_KEY, KEYBIND_NEXT_SONG_KEY, KEYBIND_PLAY_KEY,
    KEYBIND_PREV_ALBUM_KEY, KEYBIND_PREV_SONG_KEY, KEYBIND_SEEK_BACK_KEY, KEYBIND_SEEK_FORWARD_KEY,
    PlayerControlAction, PlayerControlKeys,
};
use crate::utils::gdk_key_from_u32;
use crate::{
    album::AlbumObj,
    artist::ArtistObj,
    artist_list::ArtistList,
    discography_view::DiscographyView,
    marquee::Marquee,
    marquee_dock::{DockMode, MarqueeDock},
    models::{MusicLibrary, MusicLoadError},
    mpris::Mpris,
    music_controller::{MusicAction, MusicController, MusicStatus},
    music_loading::collect_songs,
    song::SongObj,
};

const WELCOME_PAGE: &str = "welcome";
const LOADING_PAGE: &str = "loading";

mod imp {
    use std::cell::{OnceCell, RefCell};
    use std::rc::Rc;

    use adw::subclass::application_window::AdwApplicationWindowImpl;
    use async_channel::Sender;
    use glib::subclass::{InitializingObject, object::ObjectImpl, types::ObjectSubclass};
    use gtk::TemplateChild;
    use gtk::gio::Settings;
    use gtk::subclass::{prelude::ApplicationWindowImpl, widget::WidgetImpl, window::WindowImpl};
    use gtk::{
        glib,
        subclass::{
            prelude::ObjectImplExt,
            widget::{CompositeTemplateClass, CompositeTemplateInitializingExt, WidgetClassExt},
        },
    };

    use crate::artist_list::ArtistList;
    use crate::discography_view::DiscographyView;
    use crate::marquee_dock::MarqueeDock;
    use crate::models::PlayerControlKeys;
    use crate::music_controller::MusicAction;
    use crate::song::SongObj;

    #[derive(gtk::CompositeTemplate, Default)]
    #[template(file = "resources/window.blp")]
    pub struct Window {
        #[template_child]
        pub app_stack: TemplateChild<adw::ViewStack>,
        #[template_child]
        pub toast_overlay: TemplateChild<adw::ToastOverlay>,
        #[template_child]
        pub overlay: TemplateChild<gtk::Overlay>,
        #[template_child]
        pub split_view: TemplateChild<adw::OverlaySplitView>,
        #[template_child]
        pub folder_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub main_toolbar: TemplateChild<adw::ToolbarView>,
        #[template_child]
        pub main_title: TemplateChild<gtk::Label>,
        #[template_child]
        pub main_subtitle: TemplateChild<gtk::Label>,
        #[template_child]
        pub marquee_dock: TemplateChild<gtk::Box>,
        #[template_child]
        pub main_box: TemplateChild<adw::Bin>,
        pub provider: gtk::CssProvider,
        pub artist_list: OnceCell<ArtistList>,
        pub disc_view: OnceCell<DiscographyView>,
        pub marquee_controller: OnceCell<Rc<MarqueeDock>>,
        pub songs: RefCell<Vec<SongObj>>,
        pub action_sender: RefCell<Option<Sender<MusicAction>>>,
        pub settings: OnceCell<Settings>,
        pub player_control_keys: RefCell<PlayerControlKeys>,
        pub current_song: RefCell<Option<SongObj>>,
    }

    #[glib::object_subclass()]
    impl ObjectSubclass for Window {
        const NAME: &'static str = "PhononWindow";
        type Type = super::Window;
        type ParentType = adw::ApplicationWindow;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for Window {
        fn constructed(&self) {
            self.parent_constructed();
        }
    }

    impl WidgetImpl for Window {}
    impl WindowImpl for Window {}
    impl ApplicationWindowImpl for Window {}
    impl AdwApplicationWindowImpl for Window {}
}

glib::wrapper! {
    pub struct Window(ObjectSubclass<imp::Window>)
    @extends gtk::Widget, gtk::Window, gtk::ApplicationWindow, adw::ApplicationWindow,
    @implements gio::ActionGroup, gio::ActionMap, gtk::Accessible, gtk::Buildable,
    gtk::ConstraintTarget, gtk::Native, gtk::Root, gtk::ShortcutManager;
}

impl Window {
    pub fn new<P: IsA<gtk::Application>>(app: &P) -> Self {
        let win = glib::Object::builder::<Window>()
            .property("application", app)
            .build();

        let settings = Settings::new("io.binarysystem.phonon");
        let music_dir = settings.string(GS_MUSIC_DIR);
        let volume = settings.double(GS_VOLUME);
        let match_covers = settings.boolean(GS_MATCH_COVERS);
        let dock_marquee = settings.boolean(GS_DOCK_MARQUEE);

        let keybind_variant = settings.value(GS_KEYBINDS);
        if let Some(dict) = keybind_variant.get::<HashMap<String, u32>>() {
            let keys: HashMap<String, u32>;

            if dict.is_empty() {
                keys = get_default_bindings();

                let new_variant = keys.to_variant();
                match settings.set(GS_KEYBINDS, &new_variant) {
                    Ok(_) => {}
                    Err(e) => eprintln!("Failed to set initial keybindings: {}", e),
                }
            } else {
                keys = dict.clone();
            }

            let keybinds = PlayerControlKeys {
                play: gdk_key_from_u32(keys.get(KEYBIND_PLAY_KEY)),
                next_song: gdk_key_from_u32(keys.get(KEYBIND_NEXT_SONG_KEY)),
                prev_song: gdk_key_from_u32(keys.get(KEYBIND_PREV_SONG_KEY)),
                next_album: gdk_key_from_u32(keys.get(KEYBIND_NEXT_ALBUM_KEY)),
                prev_album: gdk_key_from_u32(keys.get(KEYBIND_PREV_ALBUM_KEY)),
                seek_forwards: gdk_key_from_u32(keys.get(KEYBIND_SEEK_FORWARD_KEY)),
                seek_backward: gdk_key_from_u32(keys.get(KEYBIND_SEEK_BACK_KEY)),
            };

            win.imp().player_control_keys.replace(keybinds);
        }

        settings
            .bind(GS_WIDTH, &win, "default-width")
            .flags(SettingsBindFlags::DEFAULT)
            .build();

        settings
            .bind(GS_HEIGHT, &win, "default-height")
            .flags(SettingsBindFlags::DEFAULT)
            .build();

        win.imp()
            .provider
            .load_from_string(include_str!("../resources/style.css"));

        if match_covers {
            win.imp().main_box.add_css_class("mesh-banner");
        }

        let mut get_display_failed: bool = false;
        if let Some(display) = Display::default() {
            gtk::style_context_add_provider_for_display(&display, &win.imp().provider, 900);
        } else {
            eprintln!(
                "Failed to get gdk::Display::default(). Custom theme stylings will probably not work"
            );
            get_display_failed = true;
        }

        if get_display_failed {
            eprintln!("Failed to load app theme");
        }

        let (action_sender, mut state_receiever) = MusicController::init_controller(&win, volume);

        let tx = action_sender.clone();
        let rx = state_receiever.clone();
        glib::spawn_future_local(async {
            Mpris::init_mpris(tx, rx).await;
        });

        win.imp().action_sender.replace(Some(action_sender.clone()));

        let artist_list = ArtistList::new(&win);
        win.imp().split_view.set_sidebar(Some(&artist_list));

        let discography_view = DiscographyView::new(action_sender.clone());
        win.imp().main_toolbar.set_content(Some(&discography_view));

        let marquee = Marquee::new(action_sender.clone(), state_receiever.clone(), &settings);
        win.imp().overlay.add_overlay(&marquee);

        let gesture = gtk::GestureClick::new();
        gesture.connect_released(clone!(
            #[weak]
            win,
            #[weak]
            artist_list,
            move |gesture, _, x, y| {
                if let Some(widget) = gesture.widget()
                    && widget.contains(x, y)
                    && let Some(song) = win.imp().current_song.borrow().as_ref()
                    && let Some(artist) = song.get_artist_obj()
                {
                    artist_list.seek_to_artist(artist.clone());
                }
            }
        ));
        marquee.imp().currently_playing_box.add_controller(gesture);

        let artist_sw = artist_list.scrolled_window();
        let disc_sw = discography_view.scrolled_window();
        let artist_adj = artist_sw.as_ref().map(|s| s.inner().vadjustment());
        let disc_adj = disc_sw.as_ref().map(|s| s.inner().vadjustment());

        if let Some(artist_adj) = artist_adj
            && let Some(disc_adj) = disc_adj
            && let Some(artist_sw) = artist_sw
            && let Some(disc_sw) = disc_sw
        {
            let controller = MarqueeDock::new(
                &win.imp().overlay.get(),
                &win.imp().marquee_dock.get(),
                &marquee,
                &artist_adj,
                &disc_adj,
                &artist_sw,
                &disc_sw,
                if dock_marquee {
                    DockMode::Permanent
                } else {
                    DockMode::Float
                },
            );
            let controller_rc = controller.clone();
            win.imp()
                .marquee_controller
                .set(controller)
                .expect("Failed to set marquee controller");

            // React to writes of the dock-marquee key (e.g. the marquee
            // menu toggle) by switching modes live, animated.
            settings.connect_changed(Some(GS_DOCK_MARQUEE), move |settings, _| {
                let mode = if settings.boolean(GS_DOCK_MARQUEE) {
                    DockMode::Permanent
                } else {
                    DockMode::Float
                };
                controller_rc.set_mode(mode);
            });
        } else {
            eprintln!("Failed to wire marquee dock: scrolled windows not ready");
        }

        win.imp()
            .disc_view
            .set(discography_view)
            .expect("Failed to set OnceCell for DiscographyView");

        win.imp().app_stack.set_visible_child_name(WELCOME_PAGE);

        win.imp()
            .artist_list
            .set(artist_list)
            .expect("Failed to set artist list");

        win.imp().folder_button.connect_clicked(clone!(
            #[weak]
            win,
            move |_| {
                select_folder(win);
            }
        ));

        glib::spawn_future_local(clone!(
            #[weak]
            win,
            async move {
                while let Ok(msg) = state_receiever.recv().await {
                    match msg {
                        MusicStatus::SongSet { song } => {
                            win.set_gradient(song.clone());
                            win.imp().current_song.replace(Some(song.clone()));

                            if let Some(artist) = song.get_artist_obj() {
                                win.artist_clicked(artist);
                            }
                        }
                        MusicStatus::Playing { song: Some(song) } => {
                            win.imp().current_song.replace(Some(song.clone()));
                            win.set_gradient(song);
                        }
                        _ => {}
                    }
                }
            }
        ));

        win.imp()
            .settings
            .set(settings)
            .expect("Failed to set gsettings on window");

        let cover_action =
            gio::SimpleAction::new_stateful("cover", None, &Variant::from(match_covers));
        connect_cover_action(&win, &cover_action);
        win.add_action(&cover_action);

        let dock_action =
            gio::SimpleAction::new_stateful("dock", None, &Variant::from(dock_marquee));
        connect_dock_action(&win, &dock_action);
        win.add_action(&dock_action);

        let rebind_action = gio::SimpleAction::new("rebind", None);
        connect_rebind_action(&win, &rebind_action);
        win.add_action(&rebind_action);

        let open_folder_action = gio::SimpleAction::new("open-folder", None);
        open_folder_action.connect_activate(clone!(
            #[weak]
            win,
            move |_, _| {
                select_folder(win);
            }
        ));
        win.add_action(&open_folder_action);

        let key_controller = gtk::EventControllerKey::new();
        key_controller.set_propagation_phase(gtk::PropagationPhase::Capture);
        key_controller.connect_key_pressed({
            let tx = action_sender.clone();
            let win_copy = win.clone();
            move |_, k, _, _| {
                let keys = &win_copy.imp().player_control_keys.borrow();

                if let Some(action) = keys.match_get_action(k) {
                    let _ = tx.try_send(action);
                    return glib::Propagation::Stop;
                }

                glib::Propagation::Proceed
            }
        });
        win.add_controller(key_controller);

        let mut loading_queued = false;
        if !music_dir.is_empty() {
            let music_path = PathBuf::from(music_dir);
            if music_path.exists() {
                win.queue_load_music(music_path, false);
                loading_queued = true;
            }
        }

        if loading_queued {
            win.imp().app_stack.set_visible_child_name(LOADING_PAGE);
        }

        win
    }

    fn set_gradient(&self, song: SongObj) {
        match &song.get_cover_palette() {
            None => {
                let new_style = get_new_style("#222831", "#393E46", "#948979");
                self.imp().provider.load_from_string(&new_style);
            }
            Some(palette) => {
                let p1 = get_color(palette, 0, "#222831");
                let p2 = get_color(palette, 1, "#393E46");
                let p3 = get_color(palette, 2, "#948979");

                let new_style = get_new_style(p1.as_str(), p2.as_str(), p3.as_str());
                self.imp().provider.load_from_string(&new_style);
            }
        }
    }

    pub fn artist_clicked(&self, artist: ArtistObj) {
        if let Some(controller) = self.imp().marquee_controller.get() {
            controller.on_content_changed();
        }

        self.imp()
            .main_title
            .set_label(artist.artist_name().as_str());

        let song_count: u32 = artist.get_albums().iter().map(|a| a.song_count()).sum();
        self.imp()
            .main_subtitle
            .get()
            .set_label(format!("{} Albums - {} Songs", artist.album_count(), song_count).as_str());

        if let Some(view) = self.imp().disc_view.get() {
            view.clear();
            view.set_albums(&artist.get_albums());
            view.reset_scroll();
        }
    }

    pub fn queue_load_music(&self, path: PathBuf, is_from_dialog: bool) {
        let (sender, receiver) = async_channel::unbounded::<Option<MusicLibrary>>();

        let path_copy = path.clone();
        glib::spawn_future_local(clone!(
            #[weak(rename_to = win)]
            self,
            async move {
                while let Ok(msg) = receiver.recv().await {
                    match msg {
                        Some(mut music_lib) => {
                            let mut artist_objs: Vec<ArtistObj> = vec![];
                            let mut song_objs: Vec<SongObj> = vec![];

                            let artists = match music_lib.artists.as_ref() {
                                Some(a) => a,
                                None => {
                                    eprintln!("Failed to load music library");
                                    win.load_music_failed();
                                    return;
                                }
                            };

                            let covers = match music_lib.covers.as_ref() {
                                Some(c) => c,
                                None => {
                                    eprintln!("Failed to load music library");
                                    win.load_music_failed();
                                    return;
                                }
                            };

                            for artist in artists.iter() {
                                let artist_obj = ArtistObj::from_model(artist);

                                let albums = match artist.albums_ordered.as_ref() {
                                    Some(a) => a,
                                    None => {
                                        eprintln!("Failed to load albums for artist {}", artist);
                                        continue;
                                    }
                                };

                                for album in albums.iter() {
                                    let album_obj = AlbumObj::from_model(album);
                                    if let Some(cover) = covers.get(&album.cover_hash) {
                                        album_obj.set_cover(cover.clone());
                                    }

                                    let songs = match album.songs.as_ref() {
                                        Some(s) => s,
                                        None => {
                                            eprintln!("Failed to load songs for album {}", album);
                                            continue;
                                        }
                                    };

                                    for (index, song) in (0_u32..).zip(songs.iter()) {
                                        let mut song_obj = SongObj::from_model(song);
                                        song_obj.set_artist_obj(artist_obj.clone());
                                        song_obj.set_album_obj(album_obj.clone());
                                        song_obj.set_album_song_index(index);
                                        album_obj.add_song(song_obj.clone());
                                        song_objs.push(song_obj);
                                    }

                                    artist_obj.add_album(album_obj);
                                }

                                artist_objs.push(artist_obj);
                            }

                            music_lib.artists = None;
                            win.imp().songs.replace(song_objs);

                            if let Some(artist_list) = win.imp().artist_list.get() {
                                artist_list.set_artists(artist_objs);
                            } else {
                                eprintln!("Failed to borrow playlist");
                                win.load_music_failed();
                                return;
                            }

                            if let Some(settings) = win.imp().settings.get()
                                && let Some(path) = path_copy.to_str()
                            {
                                match settings.set_string(GS_MUSIC_DIR, path) {
                                    Ok(_) => {}
                                    Err(e) => {
                                        eprintln!(
                                            "Failed to write g_settings property music-dir: {}",
                                            e
                                        );
                                    }
                                };
                            }

                            match win.load_music_done(is_from_dialog) {
                                Ok(_) => {}
                                Err(e) => {
                                    match e {
                                        MusicLoadError::NoSongsFound => {
                                            eprintln!("No songs found");
                                            win.fire_toast("No songs found");
                                        }
                                        _ => {
                                            eprintln!("{}", e);
                                            win.fire_toast("Music loading failed!");
                                        }
                                    }
                                    win.imp().app_stack.set_visible_child_name("welcome");
                                }
                            }
                        }
                        None => {
                            eprintln!("Failed to load music library");
                            win.load_music_failed();
                        }
                    }
                }
            }
        ));

        thread::spawn(move || {
            let music_lib = match collect_songs(path) {
                Ok(m) => m,
                Err(err) => {
                    eprintln!("collect_songs error: {}", err);
                    let _ = sender.send_blocking(None);
                    return;
                }
            };
            let _ = sender.send_blocking(Some(music_lib));
        });
    }

    fn load_music_done(&self, is_from_dialog: bool) -> Result<(), MusicLoadError> {
        if self.imp().songs.borrow().is_empty() {
            return Err(MusicLoadError::NoSongsFound);
        }

        let artist_list_bind = self.imp().artist_list.get();
        let artist_list = match artist_list_bind.as_ref() {
            Some(a) => a,
            None => {
                return Err(MusicLoadError::Borrow("artist_list".to_string()));
            }
        };

        let song_index = match self.imp().settings.get() {
            Some(settings) => settings.uint(GS_CURRENT_SONG),
            None => 0,
        };

        let mut current_artist: Option<ArtistObj> = None;

        if let Some(sender) = self.imp().action_sender.borrow().as_ref() {
            if !is_from_dialog
                && (song_index as usize) < self.imp().songs.borrow().len() - 1
                && let Some(song) = self.imp().songs.borrow().get(song_index as usize)
            {
                current_artist = song.get_artist_obj();
                let _ = sender.try_send(MusicAction::SetSong { song: song.clone() });
            } else if let Some(song) = self.imp().songs.borrow().first() {
                let _ = sender.try_send(MusicAction::SetSong { song: song.clone() });
                current_artist = song.get_artist_obj();
            }
        }

        artist_list.populate_list(current_artist)?;

        self.imp().app_stack.set_visible_child_name("main");
        Ok(())
    }

    fn load_music_failed(&self) {
        self.fire_toast("Failed to load music library!");
        self.imp().app_stack.set_visible_child_name("welcome");
    }

    pub fn fire_toast(&self, text: &str) {
        let toast = adw::Toast::new(text);
        self.imp().toast_overlay.add_toast(toast);
    }

    fn teardown(&self) {
        if let Some(artist_list) = self.imp().artist_list.get() {
            artist_list.clear();
        }
    }

    pub fn set_app_title(&self, title: &str) {
        self.set_title(Some(title));
    }
}

fn select_folder(win: Window) {
    let dialog = gtk::FileDialog::new();
    dialog.set_title("Select a must directory");

    let home_path = glib::home_dir();
    let home_folder = gio::File::for_path(home_path);
    dialog.set_initial_folder(Some(&home_folder));
    dialog.select_folder(
        Some(&win),
        None::<&gio::Cancellable>,
        clone!(
            #[weak]
            win,
            move |dir| {
                match dir {
                    Ok(d) => {
                        if let Some(path) = d.path() {
                            win.imp().app_stack.set_visible_child_name(LOADING_PAGE);
                            win.teardown();
                            win.queue_load_music(path, true);
                        } else {
                            win.imp().app_stack.set_visible_child_name(WELCOME_PAGE);
                            eprint!("Failed to unwrap directory path");
                        }
                    }
                    Err(e) => eprintln!("Failed to select directory: {}", e),
                }
            }
        ),
    );
}

fn process_bool_action(action: &SimpleAction, value: Option<&Variant>, default_val: bool) -> bool {
    let result = match value {
        Some(v) => {
            action.set_state(v);
            v.get::<bool>()
        }
        None => None,
    };

    match result {
        Some(v) => v,
        None => {
            eprintln!("Failed to read bool value from gsettings");
            default_val
        }
    }
}

fn connect_rebind_action(win: &Window, action: &SimpleAction) {
    let win_clone = win.clone();
    action.connect_activate(clone!(
        #[weak]
        win,
        #[weak]
        win_clone,
        move |_, _| {
            let win_clone2 = win_clone.clone();
            let rebind = KeyRebind::new();

            rebind.init_buttons(&win, move |action_name, keyval| {
                on_rebind(&win_clone, action_name, keyval);
            });
            rebind.init_reset_button(move || on_rebind_default(&win_clone2));
            rebind.present(Some(&win));
        }
    ));
}

fn connect_dock_action(win: &Window, action: &SimpleAction) {
    action.connect_change_state(clone!(
        #[weak]
        win,
        move |action, value| {
            let is_active = process_bool_action(action, value, false);
            if let Some(settings) = win.imp().settings.get() {
                let _ = settings.set_boolean(GS_DOCK_MARQUEE, is_active);
            }
        }
    ));
}

fn connect_cover_action(win: &Window, action: &SimpleAction) {
    action.connect_change_state(clone!(
        #[weak]
        win,
        move |action, value| {
            let is_active = process_bool_action(action, value, true);

            if is_active {
                win.imp().main_box.add_css_class("mesh-banner");
            } else {
                win.imp().main_box.remove_css_class("mesh-banner");
            }

            if let Some(settings) = win.imp().settings.get() {
                match settings.set_boolean(GS_MATCH_COVERS, is_active) {
                    Ok(_) => {}
                    Err(e) => {
                        eprintln!("Failed to set cover state: {}", e);
                    }
                }
            }
        }
    ));
}

fn on_rebind_default(win: &Window) -> PlayerControlKeys {
    let control_actions = PlayerControlKeys::default();
    win.imp()
        .player_control_keys
        .replace(control_actions.clone());
    let binds = get_default_bindings();

    if let Some(settings) = &win.imp().settings.get() {
        match settings.set(GS_KEYBINDS, binds.to_variant()) {
            Ok(_) => (),
            Err(e) => eprintln!("Failed to save reset bindings: {}", e),
        }
    }

    control_actions
}

fn on_rebind(win: &Window, action_name: PlayerControlAction, keyval: gdk::Key) {
    let mut keys = win.imp().player_control_keys.borrow_mut();
    let settings = win.imp().settings.get();
    let mut map = match settings {
        Some(s) => s.value("keybindings").get::<HashMap<String, u32>>(),
        None => None,
    };

    match action_name {
        PlayerControlAction::Play => {
            keys.play = keyval;
            if let Some(ref mut m) = map {
                insert_keybinds(m, keyval, KEYBIND_PLAY_KEY);
            }
        }
        PlayerControlAction::SeekForwards => {
            keys.seek_forwards = keyval;
            if let Some(ref mut m) = map {
                insert_keybinds(m, keyval, KEYBIND_SEEK_FORWARD_KEY);
            }
        }
        PlayerControlAction::SeekBackwards => {
            keys.seek_backward = keyval;
            if let Some(ref mut m) = map {
                insert_keybinds(m, keyval, KEYBIND_SEEK_BACK_KEY);
            }
        }
        PlayerControlAction::NextSong => {
            keys.next_song = keyval;
            if let Some(ref mut m) = map {
                insert_keybinds(m, keyval, KEYBIND_NEXT_SONG_KEY);
            }
        }
        PlayerControlAction::PreviousSong => {
            keys.prev_song = keyval;
            if let Some(ref mut m) = map {
                insert_keybinds(m, keyval, KEYBIND_PREV_SONG_KEY);
            }
        }
        PlayerControlAction::NextAlbum => {
            keys.next_album = keyval;
            if let Some(ref mut m) = map {
                insert_keybinds(m, keyval, KEYBIND_NEXT_ALBUM_KEY);
            }
        }
        PlayerControlAction::PreviousAlbum => {
            keys.prev_album = keyval;
            if let Some(ref mut m) = map {
                insert_keybinds(m, keyval, KEYBIND_PREV_ALBUM_KEY);
            }
        }
    }

    if let Some(m) = map {
        let var = m.to_variant();
        // If we have map then we have settings
        #[allow(clippy::expect_used)]
        match settings.expect("Impossible").set_value(GS_KEYBINDS, &var) {
            Ok(_) => {}
            Err(e) => eprintln!("Failed to save key bindings: {}", e),
        }
    }
}

pub fn get_default_bindings() -> HashMap<String, u32> {
    let mut map = HashMap::new();

    insert_keybinds(&mut map, gdk::Key::space, KEYBIND_PLAY_KEY);
    insert_keybinds(&mut map, gdk::Key::Right, KEYBIND_NEXT_SONG_KEY);
    insert_keybinds(&mut map, gdk::Key::Left, KEYBIND_PREV_SONG_KEY);
    insert_keybinds(&mut map, gdk::Key::Up, KEYBIND_PREV_ALBUM_KEY);
    insert_keybinds(&mut map, gdk::Key::Down, KEYBIND_NEXT_ALBUM_KEY);
    insert_keybinds(&mut map, gdk::Key::Page_Up, KEYBIND_SEEK_BACK_KEY);
    insert_keybinds(&mut map, gdk::Key::Page_Down, KEYBIND_SEEK_FORWARD_KEY);

    map
}

pub fn insert_keybinds(dict: &mut HashMap<String, u32>, key: gdk::Key, dict_key: &str) {
    match key.to_value().get::<u32>() {
        Ok(v) => {
            dict.insert(dict_key.to_string(), v);
        }
        Err(e) => {
            eprintln!("Failed to get default keybind keycode: {}", e);
        }
    }
}

fn get_new_style(color1: &str, color2: &str, color3: &str) -> String {
    let css = format!(
        r#":root {{
            --background-color-0: {};
            --background-color-1: {};
            --background-color-2: {};
            --background-color-3: var(--window-bg-color);
            --background-color-4: var(--window-bg-color);
                        }}"#,
        color1, color2, color3
    );
    format!("{}\n{}", css, include_str!("../resources/style.css"))
}

fn get_color(colors: &[Color], index: usize, default_color: &str) -> String {
    match colors.get(index) {
        Some(c) => quant_color_to_hex(c),
        None => default_color.to_string(),
    }
}

pub fn quant_color_to_hex(color: &Color) -> String {
    format!("#{:02x}{:02x}{:02x}ff", color.r, color.g, color.b)
}
