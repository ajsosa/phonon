#![allow(clippy::unwrap_used)]

use glib::ControlFlow;
use glib::clone;
use glib::subclass::prelude::{ObjectImpl, ObjectSubclass};
use gtk::glib;
use gtk::prelude::AdjustmentExt;
use gtk::prelude::{Cast, WidgetExt};
use gtk::subclass::prelude::{
    BoxImpl, CompositeTemplateClass, CompositeTemplateInitializingExt, ObjectImplExt,
    ObjectSubclassExt, ObjectSubclassIsExt, TemplateChild, WidgetClassExt, WidgetImpl,
};
use std::cell::RefCell;

const SCROLL_LERP_DURATION: f64 = 180.0;
const SCROLL_LERP_FPS: i32 = 144;
const SCROLL_ACCUM_COEFFICIENT: f64 = 0.1;

mod imp {
    use super::*;

    #[derive(Default, gtk::CompositeTemplate)]
    #[template(file = "resources/smooth_scrolled_window.blp")]
    pub struct SmoothScrolledWindow {
        #[template_child]
        pub inner_scrolled: TemplateChild<gtk::ScrolledWindow>,
        pub adj: RefCell<Option<gtk::Adjustment>>,
        pub start_value: RefCell<f64>,
        pub total_delta: RefCell<f64>,
        pub remaining: RefCell<f64>,
        pub timer_id: RefCell<Option<glib::SourceId>>,
        pub accumulated_clicks: RefCell<f64>,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for SmoothScrolledWindow {
        const NAME: &'static str = "SmoothScrolledWindow";
        type Type = super::SmoothScrolledWindow;
        type ParentType = gtk::Box;

        fn class_init(klass: &mut Self::Class) {
            klass.bind_template();
        }

        fn instance_init(obj: &glib::subclass::InitializingObject<Self>) {
            obj.init_template();
        }
    }

    impl ObjectImpl for SmoothScrolledWindow {
        fn constructed(&self) {
            self.parent_constructed();

            let scroll = &*self.inner_scrolled;

            let scroll_event_controller = gtk::EventControllerScroll::new(
                gtk::EventControllerScrollFlags::VERTICAL
                    | gtk::EventControllerScrollFlags::DISCRETE,
            );
            let widget: super::SmoothScrolledWindow = self.obj().clone().downcast().unwrap();
            scroll_event_controller.connect_scroll(clone!(
                #[strong]
                widget,
                move |_, _delta_x, delta_y| -> glib::Propagation {
                    widget.handle_scroll(delta_y * 200.0);
                    glib::Propagation::Stop
                }
            ));

            scroll.add_controller(scroll_event_controller);
        }
    }

    impl WidgetImpl for SmoothScrolledWindow {}
    impl BoxImpl for SmoothScrolledWindow {}
}

glib::wrapper! {
    pub struct SmoothScrolledWindow(ObjectSubclass<imp::SmoothScrolledWindow>)
    @extends gtk::Widget, gtk::Box,
    @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget;
}

impl SmoothScrolledWindow {
    pub fn new() -> Self {
        glib::Object::builder::<SmoothScrolledWindow>().build()
    }

    pub fn inner(&self) -> &gtk::ScrolledWindow {
        self.imp().inner_scrolled.as_ref()
    }

    fn handle_scroll(&self, delta: f64) {
        let imp = self.imp();
        let scroll = &*imp.inner_scrolled;
        let adj = scroll.vadjustment();

        if let Some(timer_id) = imp.timer_id.borrow_mut().take() {
            timer_id.remove();
        }

        let was_running = *imp.total_delta.borrow() > 1e-10 || *imp.total_delta.borrow() < -1e-10;

        imp.adj.borrow_mut().replace(adj.clone());
        *imp.start_value.borrow_mut() = adj.value();
        *imp.remaining.borrow_mut() = SCROLL_LERP_DURATION;

        if was_running {
            *imp.accumulated_clicks.borrow_mut() += 1.0;
            let multiplier =
                1.0 + (imp.accumulated_clicks.borrow().sqrt() * SCROLL_ACCUM_COEFFICIENT);
            *imp.total_delta.borrow_mut() += delta * multiplier;
        } else {
            *imp.total_delta.borrow_mut() = delta;
            *imp.accumulated_clicks.borrow_mut() = 1.0;
        }

        let widget = self.clone();
        let callback = scroll_callback(widget);

        let timer_id = glib::timeout_add_local(
            std::time::Duration::from_millis((1000.0 / SCROLL_LERP_FPS as f64) as u64),
            callback,
        );
        imp.timer_id.borrow_mut().replace(timer_id);
    }

    pub fn scroll_row_to_visible(&self, list_box: &gtk::ListBox, target_index: i32, animate: bool) {
        let row = match list_box.row_at_index(target_index) {
            Some(r) => r,
            None => return,
        };

        let row_y = row.compute_bounds(list_box).map(|b| b.y() as f64);
        let adj = self.inner().vadjustment();
        let page_size = adj.page_size();
        let upper = adj.upper();

        if row_y.is_none() || row_y.unwrap() < 0.0 {
            let widget = self.clone();
            let lb = list_box.clone();
            let ti = target_index;
            let anim = animate;
            glib::idle_add_local(clone!(
                #[strong]
                widget,
                #[strong]
                lb,
                move || {
                    widget.scroll_row_to_visible(&lb, ti, anim);
                    ControlFlow::Break
                }
            ));
            return;
        }

        let row_y = row_y.unwrap();
        let row_height = row.height() as f64;

        let mut target_scroll = row_y + row_height / 2.0 - page_size / 2.0;

        if target_scroll < 0.0 {
            target_scroll = 0.0;
        }

        if target_scroll > (upper - page_size) {
            target_scroll = upper - page_size;
        }

        let delta = target_scroll - adj.value();
        if delta.abs() < 0.5 {
            adj.set_value(target_scroll);
        } else if animate {
            let imp = self.imp();
            imp.adj.borrow_mut().replace(adj.clone());
            *imp.start_value.borrow_mut() = adj.value();
            *imp.remaining.borrow_mut() = SCROLL_LERP_DURATION;
            *imp.total_delta.borrow_mut() = target_scroll - adj.value();
            *imp.accumulated_clicks.borrow_mut() = 1.0;

            if let Some(timer_id) = imp.timer_id.borrow_mut().take() {
                timer_id.remove();
            }

            let widget = self.clone();
            let callback = scroll_callback(widget);

            let timer_id = glib::timeout_add_local(
                std::time::Duration::from_millis((1000.0 / SCROLL_LERP_FPS as f64) as u64),
                callback,
            );
            self.imp().timer_id.borrow_mut().replace(timer_id);
        } else {
            adj.set_value(target_scroll);
        }
    }
}

fn scroll_callback(widget: SmoothScrolledWindow) -> impl Fn() -> ControlFlow {
    move || {
        let imp = widget.imp();
        let total_delta = *imp.total_delta.borrow();

        if total_delta.abs() < 1e-10 {
            reset_state(imp);
            return ControlFlow::Break;
        }

        let remaining = *imp.remaining.borrow();
        let t_norm = remaining / SCROLL_LERP_DURATION;
        if t_norm <= 0.0 {
            reset_state(imp);
            return ControlFlow::Break;
        }

        let eased = 1.0 - t_norm * t_norm;
        let start_value = *imp.start_value.borrow();
        let total_delta = *imp.total_delta.borrow();
        if let Some(adj) = imp.adj.borrow().as_ref() {
            adj.set_value(start_value + total_delta * eased);
        }

        let frame_duration = 1000.0 / SCROLL_LERP_FPS as f64;
        *imp.remaining.borrow_mut() -= frame_duration;

        if *imp.remaining.borrow() <= 0.0 {
            reset_state(imp);
            return ControlFlow::Break;
        }

        ControlFlow::Continue
    }
}

fn reset_state(state: &imp::SmoothScrolledWindow) {
    *state.total_delta.borrow_mut() = 0.0;
    *state.remaining.borrow_mut() = 0.0;
    *state.accumulated_clicks.borrow_mut() = 0.0;
    *state.start_value.borrow_mut() = 0.0;
    state.timer_id.borrow_mut().take();
    state.adj.borrow_mut().take();
}
