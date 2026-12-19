use gtk::{
    glib::{self, clone, object::ObjectExt, subclass::types::ObjectSubclassIsExt},
    prelude::{ButtonExt, ToggleButtonExt},
};

use crate::{
    music_controller::{MusicAction, MusicStatus},
    utils::set_cover_art_on_stack,
    window::Window,
};

mod imp {
    use gtk::TemplateChild;
    use gtk::subclass::prelude::WidgetClassExt;
    use gtk::{
        glib::{
            self,
            subclass::{
                object::{ObjectImpl, ObjectImplExt},
                types::ObjectSubclass,
            },
        },
        subclass::{
            box_::BoxImpl,
            widget::{CompositeTemplateClass, CompositeTemplateInitializingExt as _, WidgetImpl},
        },
    };

    #[derive(gtk::CompositeTemplate, Default)]
    #[template(file = "resources/marquee.blp")]
    pub struct Marquee {
        #[template_child]
        pub play_button: TemplateChild<gtk::ToggleButton>,
        #[template_child]
        pub play_button_image: TemplateChild<gtk::Image>,
        #[template_child]
        pub album_cover_stack: TemplateChild<gtk::Stack>,
        #[template_child]
        pub song_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub artist_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub next_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub prev_button: TemplateChild<gtk::Button>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for Marquee {
        const NAME: &'static str = "Marquee";
        type Type = super::Marquee;
        type ParentType = gtk::Box;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }
        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for Marquee {
        fn constructed(&self) {
            self.parent_constructed();
        }
    }

    impl WidgetImpl for Marquee {}
    impl BoxImpl for Marquee {}
}

glib::wrapper! {
    pub struct Marquee(ObjectSubclass<imp::Marquee>)
    @extends gtk::Widget, gtk::Box,
    @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl Marquee {
    pub fn new(
        win: &Window,
        sender: async_channel::Sender<MusicAction>,
        mut receiver: async_broadcast::Receiver<MusicStatus>,
    ) -> Self {
        let marquee = glib::Object::builder::<Marquee>().build();

        let tx = sender.clone();
        let handler = marquee.imp().play_button.connect_toggled(move |button| {
            if button.is_active() {
                let _ = tx.try_send(MusicAction::Play { song: None });
            } else {
                let _ = tx.try_send(MusicAction::Pause);
            }
        });

        let tx2 = sender.clone();
        marquee.imp().next_button.connect_clicked(move |_| {
            let _ = tx2.try_send(MusicAction::Next);
        });

        let tx3 = sender.clone();
        marquee.imp().prev_button.connect_clicked(move |_| {
            let _ = tx3.try_send(MusicAction::Previous);
        });

        glib::spawn_future_local(clone!(
            #[weak]
            marquee,
            #[weak]
            win,
            async move {
                while let Ok(msg) = receiver.recv().await {
                    match msg {
                        MusicStatus::Playing { song } => {
                            marquee.imp().play_button.block_signal(&handler);
                            marquee.imp().play_button.set_active(true);
                            marquee
                                .imp()
                                .play_button_image
                                .set_icon_name(Some("media-playback-pause-symbolic"));

                            if let Some(song) = song {
                                set_cover_art_on_stack(
                                    &win,
                                    &marquee.imp().album_cover_stack,
                                    song.clone().cover_hash().as_str(),
                                );
                                marquee
                                    .imp()
                                    .song_label
                                    .set_label(song.song_name().as_str());
                                marquee
                                    .imp()
                                    .artist_label
                                    .set_label(song.artist_name().as_str());
                            }
                            marquee.imp().play_button.unblock_signal(&handler);
                        }
                        MusicStatus::Stopped => {
                            marquee.imp().play_button.block_signal(&handler);
                            marquee.imp().play_button.set_active(false);
                            marquee
                                .imp()
                                .play_button_image
                                .set_icon_name(Some("media-playback-start-symbolic"));
                            marquee.imp().play_button.unblock_signal(&handler);
                        }
                    }
                }
            }
        ));

        marquee
    }
}
