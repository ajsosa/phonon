use gtk::{
    glib::{self, subclass::types::ObjectSubclassIsExt},
    prelude::{BoxExt, WidgetExt},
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
    #[template(file = "resources/marquee.blp")]
    pub struct Marquee {}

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
    pub fn new() -> Self {
        glib::Object::builder().build()
    }
}
