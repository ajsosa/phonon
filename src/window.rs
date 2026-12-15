use std::path::PathBuf;

use adw::gdk::Display;
use gio::glib::subclass::types::ObjectSubclassIsExt;
use gtk::{
    gio,
    glib::{self, clone},
    prelude::*,
};
use std::thread;

use crate::{
    artist_list::ArtistList,
    models::{MusicLibrary, MusicLoadError},
    music_loading::collect_songs,
};

const WELCOME_PAGE: &str = "welcome";
const LOADING_PAGE: &str = "loading";

mod imp {
    use adw::subclass::application_window::AdwApplicationWindowImpl;
    use glib::subclass::{InitializingObject, object::ObjectImpl, types::ObjectSubclass};
    use gtk::TemplateChild;
    use gtk::subclass::{prelude::ApplicationWindowImpl, widget::WidgetImpl, window::WindowImpl};
    use gtk::{
        glib,
        subclass::{
            prelude::ObjectImplExt,
            widget::{CompositeTemplateClass, CompositeTemplateInitializingExt, WidgetClassExt},
        },
    };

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
        pub provider: gtk::CssProvider,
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

        win.imp()
            .provider
            .load_from_string(include_str!("../resources/style.css"));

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

        let artist_list = ArtistList::new();
        win.imp().split_view.set_sidebar(Some(&artist_list));

        win.imp().app_stack.set_visible_child_name(WELCOME_PAGE);

        win.imp().folder_button.connect_clicked(clone!(
            #[weak]
            win,
            move |_| {
                select_folder(win);
            }
        ));

        win
    }

    pub fn queue_load_music(&self, path: PathBuf) {
        let (sender, receiver) = async_channel::unbounded::<Option<MusicLibrary>>();

        // let path_copy = path.clone();
        glib::spawn_future_local(clone!(
            #[weak(rename_to = win)]
            self,
            async move {
                while let Ok(msg) = receiver.recv().await {
                    match msg {
                        Some(_music_lib) => match win.load_music_done() {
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
                        },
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

    fn load_music_done(&self) -> Result<(), MusicLoadError> {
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
                            //win.teardown();
                            win.queue_load_music(path);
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
