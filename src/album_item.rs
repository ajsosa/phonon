use async_channel::Sender;
use gtk::{
    gio::{self, prelude::ListModelExt},
    glib::{self, clone, object::Cast, subclass::types::ObjectSubclassIsExt},
    prelude::{BoxExt, ListBoxRowExt, WidgetExt},
};

use crate::{music_controller::MusicAction, song::SongObj, utils::format_time};

mod imp {
    use gtk::subclass::prelude::WidgetClassExt;
    use gtk::{
        TemplateChild,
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
    #[template(file = "resources/album_item.blp")]
    pub struct AlbumItem {
        #[template_child]
        pub cover_stack: TemplateChild<gtk::Stack>,
        #[template_child]
        pub cover_image: TemplateChild<gtk::Image>,
        #[template_child]
        pub album_title: TemplateChild<gtk::Label>,
        #[template_child]
        pub album_year: TemplateChild<gtk::Label>,
        #[template_child]
        pub album_runtime: TemplateChild<gtk::Label>,
        #[template_child]
        pub song_list: TemplateChild<gtk::ListBox>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for AlbumItem {
        const NAME: &'static str = "AlbumItem";
        type Type = super::AlbumItem;
        type ParentType = gtk::Box;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }
        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for AlbumItem {
        fn constructed(&self) {
            self.parent_constructed();
        }
    }

    impl WidgetImpl for AlbumItem {}
    impl BoxImpl for AlbumItem {}
}

glib::wrapper! {
    pub struct AlbumItem(ObjectSubclass<imp::AlbumItem>)
    @extends gtk::Widget, gtk::Box,
    @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl AlbumItem {
    pub fn new(songs: &[SongObj], sender: Sender<MusicAction>) -> Self {
        let item = glib::Object::builder::<AlbumItem>().build();
        item.imp().cover_stack.set_visible_child_name("no-cover");

        let song_store = gio::ListStore::new::<SongObj>();
        let lmt = gtk::FilterListModel::new(Some(song_store.clone()), None::<gtk::Filter>);

        let factory = |item: &glib::Object| -> gtk::Widget {
            let song = item
                .downcast_ref::<SongObj>()
                .expect("Factory item should be a SongObj");
            create_song_item(song.clone()).upcast()
        };
        item.imp().song_list.bind_model(Some(&lmt), factory);

        for song in songs.iter() {
            song_store.append(song);
        }

        item.imp().song_list.connect_row_activated(clone!(
            #[weak(rename_to = store)]
            lmt,
            move |_list, row| {
                let index = row.index() as u32;
                let song_cast = store
                    .item(index)
                    .and_then(|a| a.dynamic_cast::<SongObj>().ok());
                let song = song_cast.expect("Song object should be a SongObj");
                let _ = sender.try_send(MusicAction::Play { song: Some(song) });
            }
        ));

        item
    }
}

fn create_song_item(song: SongObj) -> gtk::Box {
    let main_box = gtk::Box::builder()
        .margin_top(5)
        .margin_bottom(5)
        .orientation(gtk::Orientation::Vertical)
        .build();

    let entry_box = gtk::Box::builder()
        .margin_start(20)
        .orientation(gtk::Orientation::Horizontal)
        .build();
    main_box.append(&entry_box);

    let track_label = gtk::Label::new(Some(format!("{:2}", song.track_number()).as_str()));
    track_label.set_margin_end(20);
    track_label.add_css_class("dim-label");
    track_label.add_css_class("monospace");
    entry_box.append(&track_label);

    let track_name = gtk::Label::new(Some(song.song_name().as_str()));
    track_name.set_halign(gtk::Align::Start);
    track_name.set_hexpand(true);
    track_name.set_ellipsize(gtk::pango::EllipsizeMode::End);
    entry_box.append(&track_name);

    let playing_image = gtk::Image::new();
    playing_image.set_icon_name(Some("audio-headphones-symbolic"));
    playing_image.set_pixel_size(16);
    playing_image.set_valign(gtk::Align::Center);
    playing_image.set_halign(gtk::Align::Center);
    if !song.active() {
        playing_image.set_opacity(0.0);
    }
    playing_image.set_margin_end(10);
    song.set_playing_image(playing_image.clone());
    entry_box.append(&playing_image);

    let duration = gtk::Label::new(Some(format_time(song.duration(), false).as_str()));
    duration.set_halign(gtk::Align::End);
    duration.set_margin_end(10);
    duration.add_css_class("dim-label");
    duration.add_css_class("monospace");
    entry_box.append(&duration);

    main_box
}
