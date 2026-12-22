use std::path::PathBuf;

use adw::gdk::Display;
use color_thief::Color;
use gio::glib::subclass::types::ObjectSubclassIsExt;
use gtk::gio::prelude::SettingsExt;
use gtk::{
    gio::{self, Settings, SettingsBindFlags, SimpleAction},
    glib::{self, Variant, clone},
    prelude::*,
};
use std::thread;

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
        let music_dir = settings.string("music-dir");
        let volume = settings.double("volume");
        let match_covers = settings.boolean("match-covers");
        let dock_marquee = settings.boolean("dock-marquee");

        settings
            .bind("width", &win, "default-width")
            .flags(SettingsBindFlags::DEFAULT)
            .build();

        settings
            .bind("height", &win, "default-height")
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
            settings.connect_changed(Some("dock-marquee"), move |settings, _| {
                let mode = if settings.boolean("dock-marquee") {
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

                            if let Some(artist) = song.get_artist_obj() {
                                win.artist_clicked(artist);
                            }
                        }
                        MusicStatus::Playing { song: Some(song) } => {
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

        let open_folder_action = gio::SimpleAction::new("open-folder", None);
        open_folder_action.connect_activate(clone!(
            #[weak]
            win,
            move |_, _| {
                select_folder(win);
            }
        ));
        win.add_action(&open_folder_action);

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
            .set_label(format!("{} albums - {} songs", artist.album_count(), song_count).as_str());

        if let Some(view) = self.imp().disc_view.get() {
            view.clear();
            view.set_albums(&artist.get_albums());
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

                                    for song in songs.iter() {
                                        let song_obj = SongObj::from_model(song);
                                        song_obj.set_artist_obj(artist_obj.clone());
                                        song_obj.set_album_obj(album_obj.clone());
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
                                match settings.set_string("music-dir", path) {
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

        artist_list.populate_list()?;

        let song_index = match self.imp().settings.get() {
            Some(settings) => settings.uint("current-song"),
            None => 0,
        };

        if let Some(sender) = self.imp().action_sender.borrow().as_ref() {
            if !is_from_dialog
                && (song_index as usize) < self.imp().songs.borrow().len() - 1
                && let Some(song) = self.imp().songs.borrow().get(song_index as usize)
            {
                let _ = sender.try_send(MusicAction::SetSong { song: song.clone() });
            } else if let Some(song) = self.imp().songs.borrow().first() {
                let _ = sender.try_send(MusicAction::SetSong { song: song.clone() });
            }
        }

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

fn connect_dock_action(win: &Window, action: &SimpleAction) {
    action.connect_change_state(clone!(
        #[weak]
        win,
        move |action, value| {
            let is_active = process_bool_action(action, value, false);
            if let Some(settings) = win.imp().settings.get() {
                let _ = settings.set_boolean("dock-marquee", is_active);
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
                match settings.set_boolean("match-covers", is_active) {
                    Ok(_) => {}
                    Err(e) => {
                        eprintln!("Failed to set cover state: {}", e);
                    }
                }
            }
        }
    ));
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
