use gtk::{
    gio::{self, Settings, SettingsBindFlags, prelude::SettingsExtManual},
    glib::{self, clone, object::ObjectExt, subclass::types::ObjectSubclassIsExt},
    prelude::{AdjustmentExt, BoxExt, ButtonExt, ToggleButtonExt, WidgetExt},
};

use crate::{
    models::GS_VOLUME,
    music_controller::{MusicAction, MusicStatus},
    song::SongObj,
    utils::{format_time, set_cover_art_on_stack},
    waveform::WaveForm,
};

mod imp {
    use std::cell::RefCell;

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

    use crate::waveform::WaveForm;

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
        pub song_label: TemplateChild<gtk::Inscription>,
        #[template_child]
        pub artist_label: TemplateChild<gtk::Inscription>,
        #[template_child]
        pub next_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub prev_button: TemplateChild<gtk::Button>,
        #[template_child]
        pub volume_button: TemplateChild<gtk::MenuButton>,
        #[template_child]
        pub volume_popover: TemplateChild<gtk::Popover>,
        #[template_child]
        pub shuffle_button: TemplateChild<gtk::ToggleButton>,
        #[template_child]
        pub volume_adj: TemplateChild<gtk::Adjustment>,
        #[template_child]
        pub waveform_box: TemplateChild<gtk::Box>,
        #[template_child]
        pub elapsed_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub remaining_label: TemplateChild<gtk::Label>,
        #[template_child]
        pub volume_image: TemplateChild<gtk::Image>,
        #[template_child]
        pub menu_button: TemplateChild<gtk::MenuButton>,
        #[template_child]
        pub currently_playing_box: TemplateChild<gtk::Box>,
        pub waveform: RefCell<Option<WaveForm>>,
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
        sender: async_channel::Sender<MusicAction>,
        mut receiver: async_broadcast::Receiver<MusicStatus>,
        settings: &Settings,
    ) -> Self {
        let marquee = glib::Object::builder::<Marquee>().build();

        settings
            .bind(GS_VOLUME, &*marquee.imp().volume_adj, "value")
            .flags(SettingsBindFlags::DEFAULT)
            .build();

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

        let tx4 = sender.clone();
        marquee.imp().volume_adj.connect_value_changed(clone!(
            #[weak]
            marquee,
            move |adj| {
                let mut new_volume = adj.value() * 0.01;
                new_volume *= new_volume;
                let _ = tx4.try_send(MusicAction::Volume { val: new_volume });

                if new_volume <= 0.0 {
                    marquee
                        .imp()
                        .volume_image
                        .set_icon_name(Some("audio-volume-muted-symbolic"));
                } else {
                    marquee
                        .imp()
                        .volume_image
                        .set_icon_name(Some("audio-volume-medium-symbolic"));
                }
            }
        ));

        let tx5 = sender.clone();
        marquee.imp().shuffle_button.connect_toggled(move |button| {
            let _ = tx5.try_send(MusicAction::Shuffle {
                val: button.is_active(),
            });
        });

        let tx6 = sender.clone();
        let wave = WaveForm::new(tx6);
        wave.set_hexpand(true);
        wave.set_vexpand(true);
        wave.set_size_request(300, 64);
        wave.set_height_request(50);
        marquee.imp().waveform_box.append(&wave);
        marquee.imp().waveform.replace(Some(wave));

        glib::spawn_future_local(clone!(
            #[weak]
            marquee,
            async move {
                while let Ok(msg) = receiver.recv().await {
                    match msg {
                        MusicStatus::SongSet { song } => {
                            marquee.update_marquee(song);
                        }
                        MusicStatus::Playing { song } => {
                            marquee.imp().play_button.block_signal(&handler);
                            marquee.imp().play_button.set_active(true);
                            marquee
                                .imp()
                                .play_button_image
                                .set_icon_name(Some("media-playback-pause-symbolic"));

                            if let Some(song) = song {
                                marquee.update_marquee(song);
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
                        MusicStatus::UpdatePosition { position, duration } => {
                            let normalized = position / duration;
                            if let Some(wave) = marquee.imp().waveform.borrow().as_ref() {
                                wave.set_position(normalized.clamp(0.0, 1.0));
                            }
                            marquee
                                .imp()
                                .elapsed_label
                                .set_text(format_time(position as u64, false).as_str());
                            marquee.imp().remaining_label.set_label(
                                format_time((duration - position) as u64, true).as_str(),
                            );
                        }
                    }
                }
            }
        ));

        marquee
            .imp()
            .currently_playing_box
            .add_css_class("clickable-box");

        let menu = gio::Menu::new();
        marquee.imp().menu_button.set_menu_model(Some(&menu));
        marquee.imp().menu_button.set_direction(gtk::ArrowType::Up);

        let open_dir_menu_items =
            gio::MenuItem::new(Some("Open new directory"), Some("win.open-folder"));
        menu.insert_item(0, &open_dir_menu_items);
        let match_cover_menu_item =
            gio::MenuItem::new(Some("Match album covers"), Some("win.cover"));
        menu.insert_item(1, &match_cover_menu_item);
        let docker_marquee = gio::MenuItem::new(Some("Dock marquee"), Some("win.dock"));
        menu.insert_item(2, &docker_marquee);
        let rebind_keys_menu_item =
            gio::MenuItem::new(Some("Rebind playback controls"), Some("win.rebind"));
        menu.insert_item(3, &rebind_keys_menu_item);

        marquee
    }

    fn update_marquee(&self, song: SongObj) {
        let album = song.imp().album_obj.borrow().as_ref().map(|a| a.clone());

        set_cover_art_on_stack(&self.imp().album_cover_stack, album);
        self.imp()
            .song_label
            .set_text(Some(song.song_name().as_str()));
        self.imp()
            .artist_label
            .set_text(Some(song.artist_name().as_str()));

        self.imp()
            .elapsed_label
            .set_text(format_time(0, false).as_str());
        self.imp()
            .remaining_label
            .set_label(format_time(song.duration(), true).as_str());

        if let Some(peaks) = song.peaks() {
            if let Some(waveform) = self.imp().waveform.borrow().as_ref() {
                waveform.set_peaks(Some(peaks));
            }
        } else {
            if let Some(receiver) = song.load_peaks() {
                let waveform = self.imp().waveform.borrow().clone();
                let song_ref = song.clone();
                glib::spawn_future_local(clone!(async move {
                    if let Ok(peaks) = receiver.recv().await {
                        song_ref.set_peaks(peaks.clone());
                        if let Some(wf) = waveform {
                            wf.set_peaks(Some(peaks));
                        }
                    }
                }));
            }
        }
    }
}
