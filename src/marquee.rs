use async_channel::{Receiver, Sender};
use gtk::{
    glib::{self, clone, object::ObjectExt, subclass::types::ObjectSubclassIsExt},
    prelude::ToggleButtonExt,
};

use crate::music_controller::{MusicAction, MusicStatus};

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
    pub fn new(sender: Sender<MusicAction>, receiver: Receiver<MusicStatus>) -> Self {
        let marquee = glib::Object::builder::<Marquee>().build();

        let handler = marquee.imp().play_button.connect_toggled(move |button| {
            if button.is_active() {
                let _ = sender.try_send(MusicAction::Play { song: None });
            } else {
                let _ = sender.try_send(MusicAction::Pause);
            }
        });

        glib::spawn_future_local(clone!(
            #[weak]
            marquee,
            async move {
                while let Ok(msg) = receiver.recv().await {
                    match msg {
                        MusicStatus::Playing => {
                            marquee.imp().play_button.block_signal(&handler);
                            marquee.imp().play_button.set_active(true);
                            marquee
                                .imp()
                                .play_button_image
                                .set_icon_name(Some("media-playback-pause-symbolic"));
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
