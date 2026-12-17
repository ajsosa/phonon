use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::{
    Adjustment, Orientation,
    glib::{self, ControlFlow, SourceId},
    prelude::*,
};

use crate::marquee::Marquee;

const BOTTOM_EPS: f64 = 4.0;
const SCROLLABLE_EPS: f64 = 4.0;
const ANIM_DURATION_MS: f64 = 220.0;
const FRAME_MS: f64 = 1000.0 / 144.0;
const HYSTERESIS_FRACTION: f64 = 0.5;
const HYSTERESIS_MIN: f64 = 64.0;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ListSource {
    Artist,
    Discography,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum State {
    Floating,
    Docking,
    Docked,
    Undocking,
}

/// Controls the marquee's floating/docked behavior.
///
/// The marquee normally floats as an overlay child of the window overlay.
/// When either the artist list or the discography list is scrolled to its
/// bottom, the marquee docks into the layout: the `marquee_dock` box below
/// the split view grows to the marquee's content height while the marquee's
/// own margins morph from the floating pill insets to zero (flush bar), and
/// at the end of the animation the marquee is reparented from the overlay
/// into the dock box (the two occupy the same rectangle, so the swap is
/// pixel-seamless). The `docked` CSS class is toggled alongside, so GTK's
/// CSS transitions morph the background/border in sync. Scrolling the docked
/// list back up by at least half a page undocks it the same way in reverse.
#[derive(Debug)]
pub struct MarqueeDock {
    overlay: gtk::Overlay,
    dock: gtk::Box,
    marquee: Marquee,
    adj_artist: Adjustment,
    adj_disc: Adjustment,
    state: Cell<State>,
    docked_source: Cell<Option<ListSource>>,
    timer: RefCell<Option<SourceId>>,
    remaining_ms: Cell<f64>,
    from_h: Cell<f64>,
    to_h: Cell<f64>,
    /// The marquee's margins while floating (start, end, bottom), captured
    /// from the widget when docking begins. The dock morph animates between
    /// these and zero.
    float_margins: Cell<(i32, i32, i32)>,
    this: RefCell<Option<Rc<MarqueeDock>>>,
}

impl MarqueeDock {
    pub fn new(
        overlay: &gtk::Overlay,
        dock: &gtk::Box,
        marquee: &Marquee,
        adj_artist: &Adjustment,
        adj_disc: &Adjustment,
    ) -> Rc<Self> {
        let me = Rc::new(Self {
            overlay: overlay.clone(),
            dock: dock.clone(),
            marquee: marquee.clone(),
            adj_artist: adj_artist.clone(),
            adj_disc: adj_disc.clone(),
            state: Cell::new(State::Floating),
            docked_source: Cell::new(None),
            timer: RefCell::new(None),
            remaining_ms: Cell::new(0.0),
            from_h: Cell::new(0.0),
            to_h: Cell::new(0.0),
            float_margins: Cell::new((0, 0, 0)),
            this: RefCell::new(None),
        });
        *me.this.borrow_mut() = Some(Rc::clone(&me));
        me.wire();
        me
    }

    fn wire(self: &Rc<Self>) {
        // NOTE: `GtkAdjustment::changed` is NOT emitted for value updates
        // (only for batched non-value property changes), so scroll position
        // must be watched via `value-changed`.
        let me = self.clone();
        self.adj_artist.connect_value_changed(move |adj| {
            me.evaluate(adj, ListSource::Artist);
        });

        let me = self.clone();
        self.adj_disc.connect_value_changed(move |adj| {
            me.evaluate(adj, ListSource::Discography);
        });

        // Re-evaluate when the content size changes.
        let me = self.clone();
        self.adj_artist
            .connect_notify_local(Some("upper"), move |adj, _| {
                me.evaluate(adj, ListSource::Artist);
            });

        let me = self.clone();
        self.adj_disc
            .connect_notify_local(Some("upper"), move |adj, _| {
                me.evaluate(adj, ListSource::Discography);
            });

        // While the dock grows, the watched list's viewport shrinks; keep it
        // bottom-anchored so its content slides up instead of slipping out.
        let me = self.clone();
        self.adj_artist
            .connect_notify_local(Some("page-size"), move |adj, _| {
                me.reanchor(adj, ListSource::Artist);
            });

        let me = self.clone();
        self.adj_disc
            .connect_notify_local(Some("page-size"), move |adj, _| {
                me.reanchor(adj, ListSource::Discography);
            });
    }

    /// Called when the selected artist changes (discography content replaced).
    pub fn on_content_changed(&self) {
        if self.state.get() == State::Docked {
            self.undock();
        }
    }

    fn evaluate(&self, adj: &Adjustment, source: ListSource) {
        match self.state.get() {
            State::Floating => {
                if self.is_at_bottom(adj) {
                    self.dock(source);
                }
            }
            State::Docked => {
                if Some(source) == self.docked_source.get() {
                    if self.is_far_from_bottom(adj) {
                        self.undock();
                    }
                } else if self.is_at_bottom(adj) {
                    // The other list reached the bottom while docked: adopt it.
                    self.docked_source.set(Some(source));
                }
            }
            State::Docking | State::Undocking => {}
        }
    }

    fn is_at_bottom(&self, adj: &Adjustment) -> bool {
        let upper = adj.upper();
        let page = adj.page_size();
        upper - page > SCROLLABLE_EPS && adj.value() + page >= upper - BOTTOM_EPS
    }

    fn is_far_from_bottom(&self, adj: &Adjustment) -> bool {
        let upper = adj.upper();
        let page = adj.page_size();
        let threshold = (page * HYSTERESIS_FRACTION).max(HYSTERESIS_MIN);
        upper - page - adj.value() > threshold
    }

    fn reanchor(&self, adj: &Adjustment, source: ListSource) {
        if self.state.get() != State::Docking {
            return;
        }
        if Some(source) != self.docked_source.get() {
            return;
        }
        let target = adj.upper() - adj.page_size();
        if (adj.value() - target).abs() > 0.5 {
            adj.set_value(target);
        }
    }

    fn marquee_height(&self) -> f64 {
        let (_, natural, _, _) = self.marquee.measure(Orientation::Vertical, -1);
        natural as f64
    }

    fn dock(&self, source: ListSource) {
        // Capture the floating margins from the widget so the morph target
        // never desyncs from the template's values.
        self.float_margins.set((
            self.marquee.margin_start(),
            self.marquee.margin_end(),
            self.marquee.margin_bottom(),
        ));
        self.marquee.add_css_class("docked");
        // The margins morph to zero, so the dock's target height is the
        // marquee's content height (natural height minus the bottom margin).
        let h = self.marquee_height() - self.float_margins.get().2 as f64;
        self.docked_source.set(Some(source));
        self.start_anim(0.0, h);
    }

    fn undock(&self) {
        self.marquee.remove_css_class("docked");
        let h = self.marquee_height();
        // Pin the dock height before the marquee leaves, so the lists don't
        // snap down a frame before the shrink animation starts.
        self.dock.set_size_request(-1, h.round() as i32);
        self.marquee.unparent();
        self.overlay.add_overlay(&self.marquee);
        self.docked_source.set(None);
        self.start_anim(h, 0.0);
    }

    fn start_anim(&self, from: f64, to: f64) {
        if let Some(id) = self.timer.borrow_mut().take() {
            id.remove();
        }
        self.state.set(if to > from {
            State::Docking
        } else {
            State::Undocking
        });
        self.from_h.set(from);
        self.to_h.set(to);
        self.remaining_ms.set(ANIM_DURATION_MS);

        let Some(me) = self.this.borrow().clone() else {
            return;
        };
        let id = glib::timeout_add_local(Duration::from_millis(FRAME_MS as u64), move || me.tick());
        self.timer.borrow_mut().replace(id);
    }

    fn tick(&self) -> ControlFlow {
        let remaining = self.remaining_ms.get() - FRAME_MS;
        let from = self.from_h.get();
        let to = self.to_h.get();
        let t_norm = (remaining / ANIM_DURATION_MS).clamp(0.0, 1.0);
        let eased = 1.0 - t_norm * t_norm;
        let h = from + (to - from) * eased;
        self.dock.set_size_request(-1, h.round() as i32);

        // Morph the marquee's margins in sync with the dock height: the
        // floating pill insets spread out to a flush bar (and back). GTK
        // cannot animate margins via CSS, so this is driven per-frame.
        let (fs, fe, fb) = self.float_margins.get();
        let (m_from, m_to) = if self.state.get() == State::Docking {
            ((fs, fe, fb), (0, 0, 0))
        } else {
            ((0, 0, 0), (fs, fe, fb))
        };
        let lerp = |a: i32, b: i32| (a as f64 + (b as f64 - a as f64) * eased).round() as i32;
        self.marquee.set_margin_start(lerp(m_from.0, m_to.0));
        self.marquee.set_margin_end(lerp(m_from.1, m_to.1));
        self.marquee.set_margin_bottom(lerp(m_from.2, m_to.2));

        if remaining <= 0.0 {
            self.finish_anim();
            return ControlFlow::Break;
        }
        self.remaining_ms.set(remaining);
        ControlFlow::Continue
    }

    fn finish_anim(&self) {
        self.timer.borrow_mut().take();
        match self.state.get() {
            State::Docking => {
                // Settle the margins exactly at zero (no rounding drift).
                self.marquee.set_margin_start(0);
                self.marquee.set_margin_end(0);
                self.marquee.set_margin_bottom(0);
                // Reparent the marquee from the overlay into the dock box.
                // Both occupy the same rectangle, so this is seamless.
                self.marquee.unparent();
                self.dock.append(&self.marquee);
                self.dock.set_size_request(-1, -1);
                self.state.set(State::Docked);
            }
            State::Undocking => {
                // Restore the floating margins exactly.
                let (fs, fe, fb) = self.float_margins.get();
                self.marquee.set_margin_start(fs);
                self.marquee.set_margin_end(fe);
                self.marquee.set_margin_bottom(fb);
                self.dock.set_size_request(-1, -1);
                self.state.set(State::Floating);
            }
            _ => {}
        }
    }
}

