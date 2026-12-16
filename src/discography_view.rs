use gtk::glib;

mod imp {
    use gtk::{
        TemplateChild, glib::{
            self, subclass::{object::{ObjectImpl, ObjectImplExt}, types::ObjectSubclass},
        }, subclass::{box_::BoxImpl, widget::{CompositeTemplateClass, CompositeTemplateInitializingExt as _, WidgetImpl}},
    };
    use gtk::subclass::prelude::WidgetClassExt;

    #[derive(gtk::CompositeTemplate, Default)]
    #[template(file = "resources/discography_view.blp")]
    pub struct DiscographyView {

    }

    #[glib::object_subclass]
    impl ObjectSubclass for DiscographyView {
        const NAME: &'static str = "DiscographyView";
        type Type = super::DiscographyView;
        type ParentType = gtk::Box;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }
        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for DiscographyView {
        fn constructed(&self) {
            self.parent_constructed();
        }
    }

    impl WidgetImpl for DiscographyView {}
    impl BoxImpl for DiscographyView {}
}

glib::wrapper! {
    pub struct DiscographyView(ObjectSubclass<imp::DiscographyView>)
    @extends gtk::Widget, gtk::Box,
    @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl DiscographyView {
    pub fn new() -> Self {
        glib::Object::builder::<DiscographyView>().build()
    }
}
