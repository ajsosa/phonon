use std::cell::{Cell, RefCell};
use std::rc::Rc;
use std::time::Duration;

use gtk::{
    Adjustment, Orientation,
    glib::{self, ControlFlow, SourceId},
    prelude::*,
};

use crate::{marquee::Marquee, smooth_scrolled_window::SmoothScrolledWindow};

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
    /// The two watched lists, used to measure their true content height
    /// (the adjustment's `upper` can be clamped for short content).
    sw_artist: SmoothScrolledWindow,
    sw_disc: SmoothScrolledWindow,
    state: Cell<State>,
    docked_source: Cell<Option<ListSource>>,
    /// Set when the discography content is being replaced: the dock decision
    /// is deferred until the new content has been laid out (its next
    /// adjustment signal), then applied by `after_content_change`.
    content_pending: Cell<bool>,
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
        sw_artist: &SmoothScrolledWindow,
        sw_disc: &SmoothScrolledWindow,
    ) -> Rc<Self> {
        let me = Rc::new(Self {
            overlay: overlay.clone(),
            dock: dock.clone(),
            marquee: marquee.clone(),
            adj_artist: adj_artist.clone(),
            adj_disc: adj_disc.clone(),
            sw_artist: sw_artist.clone(),
            sw_disc: sw_disc.clone(),
            state: Cell::new(State::Floating),
            docked_source: Cell::new(None),
            content_pending: Cell::new(false),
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
        // While floating, a page-size change (window resize) can put a list
        // into the obscured-but-fits catch-22, so re-check for that too.
        let me = self.clone();
        self.adj_artist
            .connect_notify_local(Some("page-size"), move |adj, _| {
                me.reanchor(adj, ListSource::Artist);
                me.maybe_dock_if_obscured(adj, ListSource::Artist);
            });

        let me = self.clone();
        self.adj_disc
            .connect_notify_local(Some("page-size"), move |adj, _| {
                me.reanchor(adj, ListSource::Discography);
                me.maybe_dock_if_obscured(adj, ListSource::Discography);
            });
    }

    /// Called when the selected artist changes (discography content replaced).
    ///
    /// The swap invalidates the discography list's scroll metrics, so the
    /// dock decision is deferred until the new content has been laid out
    /// (its next adjustment signal), then applied by `after_content_change`.
    pub fn on_content_changed(&self) {
        self.content_pending.set(true);
    }

    fn evaluate(&self, adj: &Adjustment, source: ListSource) {
        if self.content_pending.get() && source == ListSource::Discography {
            // The replaced discography content has settled: apply the
            // content-change rules instead of the normal scroll hysteresis.
            self.content_pending.set(false);
            self.after_content_change();
            return;
        }
        match self.state.get() {
            State::Floating => {
                if self.is_at_bottom(adj) || self.is_obscured_but_fits(adj, source) {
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

    /// Decides the dock state once replaced content has been laid out.
    ///
    /// Floating: auto-docks if either list fits the viewport but its last
    /// rows are hidden under the floating marquee (the obscured-but-fits
    /// catch-22). Docked: stays docked if either list is at its bottom
    /// (pointing the source at whichever list is), or if either is in the
    /// obscured-but-fits state; undocks otherwise.
    fn after_content_change(&self) {
        match self.state.get() {
            State::Floating => {
                if self.is_obscured_but_fits(&self.adj_artist, ListSource::Artist) {
                    self.dock(ListSource::Artist);
                } else if self.is_obscured_but_fits(&self.adj_disc, ListSource::Discography) {
                    self.dock(ListSource::Discography);
                }
            }
            State::Docked => {
                let artist_bottom = self.is_at_bottom(&self.adj_artist);
                let disc_bottom = self.is_at_bottom(&self.adj_disc);
                if !artist_bottom && !disc_bottom {
                    // Neither list is at its bottom: stay docked if either is
                    // in the obscured-but-fits catch-22, else undock.
                    if self.is_obscured_but_fits(&self.adj_artist, ListSource::Artist) {
                        self.docked_source.set(Some(ListSource::Artist));
                    } else if self.is_obscured_but_fits(&self.adj_disc, ListSource::Discography) {
                        self.docked_source.set(Some(ListSource::Discography));
                    } else {
                        self.undock();
                    }
                    return;
                }
                // Re-point the source at a list that is actually at the
                // bottom, so the hysteresis rules keep applying to the
                // right list.
                let switch = match self.docked_source.get() {
                    Some(ListSource::Artist) => !artist_bottom && disc_bottom,
                    Some(ListSource::Discography) => artist_bottom && !disc_bottom,
                    _ => false,
                };
                if switch {
                    let source = if artist_bottom {
                        ListSource::Artist
                    } else {
                        ListSource::Discography
                    };
                    self.docked_source.set(Some(source));
                }
            }
            _ => {}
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

    /// The list's true content height. The adjustment's `upper` is clamped
    /// for content shorter than the viewport, so the scrolled window's child
    /// is measured directly; `upper` is only a fallback.
    fn content_height(&self, source: ListSource) -> f64 {
        let sw = match source {
            ListSource::Artist => &self.sw_artist,
            ListSource::Discography => &self.sw_disc,
        };
        if let Some(child) = sw.inner().child() {
            // The child's natural height is the true content height, even
            // when it is zero (an empty list has no rows to obscure).
            let (_, natural, _, _) = child.measure(Orientation::Vertical, -1);
            return natural as f64;
        }
        self.adj_for(source).upper()
    }

    fn adj_for(&self, source: ListSource) -> &Adjustment {
        match source {
            ListSource::Artist => &self.adj_artist,
            ListSource::Discography => &self.adj_disc,
        }
    }

    /// True when the list fits the viewport (nothing to scroll) but its last
    /// rows are hidden under the floating marquee — unclickable and
    /// unreachable. Scrollable lists are excluded: the normal
    /// scroll-to-bottom mechanism docks them.
    fn is_obscured_but_fits(&self, adj: &Adjustment, source: ListSource) -> bool {
        // The catch-22 only exists while the marquee floats over the list;
        // while docked it is part of the layout and obscures nothing.
        if self.state.get() != State::Floating {
            return false;
        }
        let page = adj.page_size();
        if page <= SCROLLABLE_EPS {
            return false;
        }
        // While the dock box is collapsed, the marquee is pinned to the
        // overlay's bottom edge (valign: end), so it covers the viewport's
        // bottom `band` pixels: its full vertical footprint. The natural
        // height (content + margins) is used instead of the allocation so
        // the check stays valid while a resize is still settling — the
        // allocation can lag the overlay's new size for a frame or two.
        let band = self.marquee_height();
        let content = self.content_height(source);
        // A list whose true content overflows the viewport is scrollable:
        // the scroll-to-bottom mechanism docks it. Test the freshly
        // measured content, not `upper`, because right after a content
        // swap the adjustment can still carry the previous list's clamped
        // `upper` and make a long list momentarily look like it fits.
        if content > page + SCROLLABLE_EPS {
            return false;
        }
        if adj.upper() - page > SCROLLABLE_EPS {
            return false;
        }
        // An empty list has no last row to obscure, and a viewport no taller
        // than the marquee band is a transient layout state, not a real
        // window size.
        content > 0.0 && page > band && content + band > page
    }

    fn maybe_dock_if_obscured(&self, adj: &Adjustment, source: ListSource) {
        if self.state.get() != State::Floating {
            return;
        }
        if self.is_obscured_but_fits(adj, source) {
            self.dock(source);
        }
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
        self.marquee.set_margin_start(lerp(m_from.0, m_to.0, eased));
        self.marquee.set_margin_end(lerp(m_from.1, m_to.1, eased));
        self.marquee
            .set_margin_bottom(lerp(m_from.2, m_to.2, eased));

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

fn lerp(a: i32, b: i32, eased: f64) -> i32 {
    (a as f64 + (b as f64 - a as f64) * eased).round() as i32
}
