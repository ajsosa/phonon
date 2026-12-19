use adw::subclass::prelude::*;
use glib::ParamSpecBuilderExt;
use gtk::glib;
use std::cell::RefCell;
use std::sync::OnceLock;

type SeekCallback = RefCell<Option<Box<dyn FnMut(f64)>>>;

const Y_SCALE: f32 = 1.0;

#[derive(Debug, Default, Clone, Copy)]
pub struct Peak {
    pub left: f64,
    pub right: f64,
}

mod imp {
    use gtk::prelude::{SnapshotExt, WidgetExt};
    use gtk::{gdk, glib, gsk};

    use super::*;

    pub struct WaveForm {
        peaks: RefCell<Option<Vec<Peak>>>,
        next_peaks: RefCell<Option<Vec<Peak>>>,
        factor: RefCell<f64>,
        first_frame_time: RefCell<i64>,
        position: RefCell<f64>,
        hover_position: RefCell<f64>,
        pub seek_callback: SeekCallback,
    }

    #[glib::object_subclass]
    impl ObjectSubclass for WaveForm {
        const NAME: &'static str = "WaveForm";
        type Type = super::WaveForm;
        type ParentType = gtk::Widget;

        fn class_init(klass: &mut Self::Class) {
            klass.set_layout_manager_type::<gtk::BinLayout>();
        }

        fn new() -> Self {
            Self {
                peaks: RefCell::new(None),
                next_peaks: RefCell::new(None),
                factor: RefCell::new(-1.0),
                first_frame_time: RefCell::new(0),
                position: RefCell::new(0.0),
                hover_position: RefCell::new(0.0),
                seek_callback: RefCell::new(None),
            }
        }
    }

    impl ObjectImpl for WaveForm {
        fn properties() -> &'static [glib::ParamSpec] {
            static PROPERTIES: OnceLock<Vec<glib::ParamSpec>> = OnceLock::new();
            PROPERTIES.get_or_init(|| {
                vec![
                    glib::ParamSpecDouble::builder("position")
                        .minimum(f64::NEG_INFINITY)
                        .maximum(f64::MAX)
                        .default_value(0.0)
                        .readwrite()
                        .build(),
                ]
            })
        }

        fn set_property(&self, _id: usize, value: &glib::Value, pspec: &glib::ParamSpec) {
            if pspec.name() == "position" {
                match value.get() {
                    Ok(v) => {
                        *self.position.borrow_mut() = v;
                        self.obj().queue_draw();
                    }
                    Err(e) => eprintln!("Failed to set position property on wave_form: {}", e),
                }
            }
        }

        fn constructed(&self) {
            self.parent_constructed();
            // setup_gestures(&self.obj());
        }
    }

    impl WidgetImpl for WaveForm {
        fn measure(&self, orientation: gtk::Orientation, _for_size: i32) -> (i32, i32, i32, i32) {
            if orientation == gtk::Orientation::Horizontal {
                let peaks = self.peaks.borrow();
                if let Some(ref p) = *peaks {
                    let width = std::cmp::min(p.len() as i32 * 4, 256);
                    return (width, width, -1, -1);
                }
                (256, 256, -1, -1)
            } else {
                (48, 48, -1, -1)
            }
        }

        fn snapshot(&self, snapshot: &gtk::Snapshot) {
            let obj = self.obj();

            if obj.width() == 0 || obj.height() == 0 {
                return;
            }

            let w = obj.width() as f32;
            let h = obj.height() as f32;

            let peaks = self.peaks.borrow();
            if let Some(ref sample_peaks) = *peaks {
                let n_peaks = sample_peaks.len();
                if n_peaks == 0 {
                    return;
                }

                let pad = 8.0;
                let usable_w = w - 2.0 * pad;
                let x_scale = usable_w / n_peaks as f32;
                let mid = h / 2.0;
                let usable_h = (mid - pad) * Y_SCALE;

                // Build a closed, mirrored path: top envelope left-to-right,
                // bottom envelope right-to-left, then filled.
                let path = gsk::PathBuilder::new();

                (0..n_peaks).for_each(|i| {
                    let x = pad + i as f32 * x_scale;
                    let amp = sample_peaks[i]
                        .left
                        .max(sample_peaks[i].right)
                        .clamp(0.0, 1.0) as f32;
                    let y = mid - amp * usable_h;

                    if i == 0 {
                        path.move_to(x, y);
                    } else {
                        path.line_to(x, y);
                    }
                });

                for i in (0..n_peaks).rev() {
                    let x = pad + i as f32 * x_scale;
                    let amp = sample_peaks[i]
                        .left
                        .max(sample_peaks[i].right)
                        .clamp(0.0, 1.0) as f32;
                    let y = mid + amp * usable_h;

                    path.line_to(x, y);
                }

                path.close();

                snapshot.append_fill(
                    &path.to_path(),
                    gsk::FillRule::EvenOdd,
                    &gdk::RGBA::new(1.0, 1.0, 1.0, 0.3),
                );
            }
        }
    }

    impl WaveForm {
        pub fn set_peaks(&self, peaks: Option<Vec<Peak>>) {
            if let Some(ref p) = peaks {
                *self.next_peaks.borrow_mut() = Some(p.clone());

                self.factor.replace(-1.0);
                self.first_frame_time.replace(-1);

                // let obj = self.obj().clone();
                // glib::timeout_add_local(std::time::Duration::from_millis(16), move || {
                //     obj.tick_callback()
                // });
                self.peaks.replace(Some(p.clone()));
                self.obj().queue_resize();
            }
        }

        pub fn position(&self) -> f64 {
            *self.position.borrow()
        }

        pub fn set_position(&self, position: f64) {
            *self.position.borrow_mut() = position;
            self.obj().queue_draw();
        }

        pub fn set_hover_position(&self, position: f64) {
            *self.hover_position.borrow_mut() = position;
            self.obj().queue_draw();
        }
    }
}

glib::wrapper!(
    pub struct WaveForm(ObjectSubclass<imp::WaveForm>)
        @extends gtk::Widget,
        @implements gtk::Accessible, gtk::Buildable, gtk::ConstraintTarget, gtk::Native, gtk::ShortcutManager;
);

impl WaveForm {
    pub fn new() -> Self {
        glib::Object::builder().build()
    }
    pub fn set_peaks(&self, peaks: Option<Vec<Peak>>) {
        self.imp().set_peaks(peaks);
    }

    pub fn position(&self) -> f64 {
        self.imp().position()
    }

    pub fn set_position(&self, position: f64) {
        self.imp().set_position(position);
    }

    pub fn set_hover_position(&self, position: f64) {
        self.imp().set_hover_position(position);
    }

    pub fn set_seek_callback<F: FnMut(f64) + 'static>(&self, callback: F) {
        self.imp().seek_callback.replace(Some(Box::new(callback)));
    }
}
