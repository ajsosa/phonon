use gtk::glib;

mod imp {
    use super::*;
    use glib::subclass::prelude::{ObjectImpl, ObjectSubclass};
    use gtk::subclass::prelude::{
        BoxImpl, CompositeTemplateClass, CompositeTemplateInitializingExt, ObjectImplExt,
        WidgetImpl,
    };

    #[derive(gtk::CompositeTemplate, Default)]
    #[template(file = "resources/artist_list.blp")]
    pub struct ArtistList {}

    #[glib::object_subclass]
    impl ObjectSubclass for ArtistList {
        const NAME: &'static str = "PhononArtistList";
        type Type = super::ArtistList;
        type ParentType = gtk::Box;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for ArtistList {
        fn constructed(&self) {
            self.parent_constructed();
        }
    }

    impl WidgetImpl for ArtistList {}
    impl BoxImpl for ArtistList {}
}

glib::wrapper! {
    pub struct ArtistList(ObjectSubclass<imp::ArtistList>)
    @extends gtk::Widget, gtk::Box,
    @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl ArtistList {
    pub fn new() -> Self {
        let artist_list = glib::Object::builder::<ArtistList>().build();
        artist_list
    }
}
