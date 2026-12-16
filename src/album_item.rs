use gtk::{
    gdk,
    glib::{self, subclass::types::ObjectSubclassIsExt},
};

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
    pub fn new(cover: Option<gdk::Texture>) -> Self {
        let item = glib::Object::builder::<AlbumItem>().build();
        if let Some(c) = cover {
            item.imp().cover_image.set_paintable(Some(&c));
            item.imp().cover_stack.set_visible_child_name("cover");
        } else {
            item.imp().cover_stack.set_visible_child_name("no-cover");
        }

        item
    }
}
