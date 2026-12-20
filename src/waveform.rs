use adw::subclass::prelude::*;
use glib::ParamSpecBuilderExt;
use gtk::glib;
use std::cell::RefCell;
use std::sync::OnceLock;

type SeekCallback = RefCell<Option<Box<dyn FnMut(f64)>>>;

const Y_SCALE: f32 = 1.0;

// Collapse/expand animation timings, in milliseconds.
const COLLAPSE_DURATION_MS: f64 = 180.0;
const EXPAND_DURATION_MS: f64 = 280.0;

#[derive(Debug, Default, Clone, Copy)]
pub struct Peak {
    pub left: f64,
    pub right: f64,
}

/// Phase of the collapse/expand waveform animation.
#[derive(Debug, Default, Clone, Copy, PartialEq, Eq)]
enum AnimPhase {
    #[default]
    Idle,
    Collapsing,
    Expanding,
}

/// Smoothstep easing curve: eases in and out of the transition.
fn ease(t: f64) -> f64 {
    t * t * (3.0 - 2.0 * t)
}

// Peak smoothing: each pass averages every peak with its neighbours within
// `SMOOTH_RADIUS` (a window of 2 * SMOOTH_RADIUS + 1 taps), clamped at the
// ends. Raise either value for a softer, more rounded waveform.
const SMOOTH_PASSES: usize = 2;
const SMOOTH_RADIUS: usize = 2;

/// Moving-average smoothing of peak amplitudes, applied when peaks are set
/// so the drawn silhouette is softer and less angular.
fn smooth_peaks(peaks: &[Peak]) -> Vec<Peak> {
    if peaks.is_empty() || SMOOTH_RADIUS == 0 {
        return peaks.to_vec();
    }

    let n = peaks.len();
    let mut result = peaks.to_vec();

    for _ in 0..SMOOTH_PASSES {
        let smoothed: Vec<Peak> = (0..n)
            .map(|i| {
                let start = i.saturating_sub(SMOOTH_RADIUS);
                let end = std::cmp::min(i + SMOOTH_RADIUS + 1, n);
                let mut sum = Peak::default();
                for p in &result[start..end] {
                    sum.left += p.left;
                    sum.right += p.right;
                }
                let count = (end - start) as f64;
                Peak {
                    left: sum.left / count,
                    right: sum.right / count,
                }
            })
            .collect();
        result = smoothed;
    }

    result
}

/// Append a Catmull-Rom smoothed cubic chain through `pts`. The first point
/// must already be the path's current position; every subsequent point is
/// reached with a cubic Bézier segment derived from its neighbours.
fn curve_chain(path: &gtk::gsk::PathBuilder, pts: &[(f32, f32)]) {
    let n = pts.len();
    for j in 0..n.saturating_sub(1) {
        let prev = pts[j.saturating_sub(1)];
        let cur = pts[j];
        let next = pts[j + 1];
        let next2 = pts[std::cmp::min(j + 2, n - 1)];

        // Catmull-Rom tangents converted to cubic Bézier control points.
        let cp1x = cur.0 + (next.0 - prev.0) / 6.0;
        let cp1y = cur.1 + (next.1 - prev.1) / 6.0;
        let cp2x = next.0 - (next2.0 - cur.0) / 6.0;
        let cp2y = next.1 - (next2.1 - cur.1) / 6.0;

        path.cubic_to(cp1x, cp1y, cp2x, cp2y, next.0, next.1);
    }
}

mod imp {
    use glib::subclass::types::ObjectSubclassIsExt;
    use gtk::prelude::{SnapshotExt, WidgetExt, WidgetExtManual};
    use gtk::{gdk, glib, gsk};

    use super::*;

    pub struct WaveForm {
        peaks: RefCell<Option<Vec<Peak>>>,
        next_peaks: RefCell<Option<Vec<Peak>>>,
        anim_phase: RefCell<AnimPhase>,
        anim_progress: RefCell<f64>,
        collapse_from: RefCell<f32>,
        last_frame_time: RefCell<i64>,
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
                anim_phase: RefCell::new(AnimPhase::Idle),
                anim_progress: RefCell::new(0.0),
                collapse_from: RefCell::new(1.0),
                last_frame_time: RefCell::new(0),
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
            self.obj().add_tick_callback(|widget, frame_clock| {
                widget.imp().tick(frame_clock.frame_time());
                glib::ControlFlow::Continue
            });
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

                let scale = self.anim_scale();

                let pad = 8.0;
                let usable_w = w - 2.0 * pad;
                let x_scale = usable_w / n_peaks as f32;
                let mid = h / 2.0;
                let usable_h = (mid - pad) * Y_SCALE;

                // Precompute the mirrored envelope points once; the curve
                // helper derives its control points from neighbours.
                let mut top_pts: Vec<(f32, f32)> = Vec::with_capacity(n_peaks);
                let mut bottom_pts: Vec<(f32, f32)> = Vec::with_capacity(n_peaks);
                for i in 0..n_peaks {
                    let x = pad + i as f32 * x_scale;
                    let amp = sample_peaks[i]
                        .left
                        .max(sample_peaks[i].right)
                        .clamp(0.0, 1.0) as f32
                        * scale;
                    top_pts.push((x, mid - amp * usable_h));
                    bottom_pts.push((x, mid + amp * usable_h));
                }

                // Build a closed, mirrored path: smooth top envelope
                // left-to-right, bottom envelope right-to-left, then filled.
                let path = gsk::PathBuilder::new();

                path.move_to(top_pts[0].0, top_pts[0].1);
                curve_chain(&path, &top_pts);
                // Straight cap at the right edge, then the bottom envelope
                // runs right-to-left as another smooth chain.
                path.line_to(bottom_pts[n_peaks - 1].0, bottom_pts[n_peaks - 1].1);
                bottom_pts.reverse();
                curve_chain(&path, &bottom_pts);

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
            let Some(peaks) = peaks else {
                *self.peaks.borrow_mut() = None;
                *self.next_peaks.borrow_mut() = None;
                *self.anim_phase.borrow_mut() = AnimPhase::Idle;
                *self.anim_progress.borrow_mut() = 0.0;
                *self.last_frame_time.borrow_mut() = 0;
                self.obj().queue_resize();
                self.obj().queue_draw();
                return;
            };

            let peaks = smooth_peaks(&peaks);

            if self.peaks.borrow().is_some() {
                // There is a current waveform: collapse it to a flat line,
                // then expand into the new peaks.
                *self.next_peaks.borrow_mut() = Some(peaks);
                // If we are already collapsing, keep collapsing and just
                // retarget the incoming waveform; otherwise start collapsing
                // from the current on-screen amplitude.
                if *self.anim_phase.borrow() != AnimPhase::Collapsing {
                    let from = self.anim_scale();
                    *self.collapse_from.borrow_mut() = from;
                    *self.anim_phase.borrow_mut() = AnimPhase::Collapsing;
                    *self.anim_progress.borrow_mut() = 0.0;
                    *self.last_frame_time.borrow_mut() = 0;
                }
            } else {
                // First waveform: there is no old wave to collapse, so start
                // as a straight line and expand straight out into it.
                *self.peaks.borrow_mut() = Some(peaks);
                *self.anim_phase.borrow_mut() = AnimPhase::Expanding;
                *self.anim_progress.borrow_mut() = 0.0;
                *self.last_frame_time.borrow_mut() = 0;
            }

            self.obj().queue_resize();
        }

        /// Advance the collapse/expand animation by one frame. `now_us` is the
        /// frame clock's current time, in microseconds.
        fn tick(&self, now_us: i64) {
            let phase = *self.anim_phase.borrow();
            if phase == AnimPhase::Idle {
                return;
            }

            // Delta time since the previous frame, in milliseconds. The
            // sentinel 0 means the animation was just (re)started, so the
            // first tick contributes no elapsed time.
            let mut last = self.last_frame_time.borrow_mut();
            let dt_ms = if *last > 0 {
                now_us.saturating_sub(*last) as f64 / 1000.0
            } else {
                0.0
            };
            *last = now_us;

            let duration = match phase {
                AnimPhase::Collapsing => COLLAPSE_DURATION_MS,
                AnimPhase::Expanding => EXPAND_DURATION_MS,
                AnimPhase::Idle => return,
            };

            let progress = (*self.anim_progress.borrow() + dt_ms / duration).clamp(0.0, 1.0);

            if progress >= 1.0 {
                match phase {
                    AnimPhase::Collapsing => {
                        // The wave has collapsed to a flat line: swap in the
                        // incoming waveform and expand back out from it.
                        if let Some(next) = self.next_peaks.borrow_mut().take() {
                            *self.peaks.borrow_mut() = Some(next);
                        }
                        *self.anim_phase.borrow_mut() = AnimPhase::Expanding;
                        self.obj().queue_resize();
                    }
                    AnimPhase::Expanding => {
                        *self.anim_phase.borrow_mut() = AnimPhase::Idle;
                    }
                    AnimPhase::Idle => {}
                }
                *self.anim_progress.borrow_mut() = 0.0;
                self.obj().queue_draw();
                return;
            }

            *self.anim_progress.borrow_mut() = progress;
            self.obj().queue_draw();
        }

        /// Current animation amplitude scale: `1.0` when idle, easing from
        /// `collapse_from` down to `0` while collapsing, and from `0` up to
        /// `1` while expanding.
        fn anim_scale(&self) -> f32 {
            let t = ease(self.anim_progress.borrow().clamp(0.0, 1.0));
            match *self.anim_phase.borrow() {
                AnimPhase::Idle => 1.0,
                AnimPhase::Collapsing => (*self.collapse_from.borrow() as f64 * (1.0 - t)) as f32,
                AnimPhase::Expanding => t as f32,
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
