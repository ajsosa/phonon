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

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum DockMode {
    Float,
    Permanent,
}

#[derive(Debug)]
pub struct MarqueeDock {
    overlay: gtk::Overlay,
    dock: gtk::Box,
    marquee: Marquee,
    adj_artist: Adjustment,
    adj_disc: Adjustment,
    sw_artist: SmoothScrolledWindow,
    sw_disc: SmoothScrolledWindow,
    state: Cell<State>,
    docked_source: Cell<Option<ListSource>>,
    content_pending: Cell<bool>,
    timer: RefCell<Option<SourceId>>,
    remaining_ms: Cell<f64>,
    from_h: Cell<f64>,
    to_h: Cell<f64>,
    float_margins: Cell<(i32, i32, i32)>,
    m_from: Cell<(i32, i32, i32)>,
    m_to: Cell<(i32, i32, i32)>,
    mode: Cell<DockMode>,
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
        mode: DockMode,
    ) -> Rc<Self> {
        let float_margins = (
            marquee.margin_start(),
            marquee.margin_end(),
            marquee.margin_bottom(),
        );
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
            float_margins: Cell::new(float_margins),
            m_from: Cell::new((0, 0, 0)),
            m_to: Cell::new((0, 0, 0)),
            mode: Cell::new(mode),
            this: RefCell::new(None),
        });
        *me.this.borrow_mut() = Some(Rc::clone(&me));
        me.wire();
        if mode == DockMode::Permanent {
            me.dock(ListSource::Artist);
        }
        me
    }

    fn wire(self: &Rc<Self>) {
        let me = self.clone();
        self.adj_artist.connect_value_changed(move |adj| {
            me.evaluate(adj, ListSource::Artist);
        });

        let me = self.clone();
        self.adj_disc.connect_value_changed(move |adj| {
            me.evaluate(adj, ListSource::Discography);
        });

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

    pub fn on_content_changed(&self) {
        self.content_pending.set(true);
    }

    pub fn set_mode(&self, mode: DockMode) {
        if self.mode.get() == mode {
            return;
        }
        self.mode.set(mode);
        match (mode, self.state.get()) {
            (DockMode::Permanent, State::Floating | State::Undocking) => {
                self.dock(ListSource::Artist);
            }
            (DockMode::Float, State::Docked | State::Undocking | State::Docking) => {
                self.undock();
            }
            _ => {}
        }
    }

    fn evaluate(&self, adj: &Adjustment, source: ListSource) {
        if self.content_pending.get() && source == ListSource::Discography {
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
                if self.mode.get() == DockMode::Permanent {
                    return;
                }
                if Some(source) == self.docked_source.get() {
                    if self.is_far_from_bottom(adj) {
                        self.undock();
                    }
                } else if self.is_at_bottom(adj) {
                    self.docked_source.set(Some(source));
                }
            }
            State::Docking | State::Undocking => {}
        }
    }

    fn after_content_change(&self) {
        if self.mode.get() == DockMode::Permanent {
            if self.state.get() == State::Floating {
                self.dock(ListSource::Artist);
            }
            return;
        }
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
                    if self.is_obscured_but_fits(&self.adj_artist, ListSource::Artist) {
                        self.docked_source.set(Some(ListSource::Artist));
                    } else if self.is_obscured_but_fits(&self.adj_disc, ListSource::Discography) {
                        self.docked_source.set(Some(ListSource::Discography));
                    } else {
                        self.undock();
                    }
                    return;
                }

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

    fn content_height(&self, source: ListSource) -> f64 {
        let sw = match source {
            ListSource::Artist => &self.sw_artist,
            ListSource::Discography => &self.sw_disc,
        };
        if let Some(child) = sw.inner().child() {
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

    fn is_obscured_but_fits(&self, adj: &Adjustment, source: ListSource) -> bool {
        if self.state.get() != State::Floating {
            return false;
        }
        let page = adj.page_size();
        if page <= SCROLLABLE_EPS {
            return false;
        }

        let band = self.marquee_height();
        let content = self.content_height(source);

        if content > page + SCROLLABLE_EPS {
            return false;
        }
        if adj.upper() - page > SCROLLABLE_EPS {
            return false;
        }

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
        self.marquee.add_css_class("docked");

        let h = self.marquee_height() - self.float_margins.get().2 as f64;
        self.docked_source.set(Some(source));

        let from = if self.state.get() == State::Undocking {
            self.dock.size_request().1.max(0) as f64
        } else {
            0.0
        };
        self.start_anim(from, h);
    }

    fn undock(&self) {
        self.marquee.remove_css_class("docked");
        let h = self.marquee_height();

        let from = if self.state.get() == State::Docking {
            self.dock.size_request().1.max(0) as f64
        } else {
            h
        };

        self.dock.set_size_request(-1, from.round() as i32);
        self.marquee.unparent();
        self.overlay.add_overlay(&self.marquee);
        self.docked_source.set(None);
        self.start_anim(from, 0.0);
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

        let cur = (
            self.marquee.margin_start(),
            self.marquee.margin_end(),
            self.marquee.margin_bottom(),
        );
        let (fs, fe, fb) = self.float_margins.get();
        self.m_from.set(cur);
        self.m_to
            .set(if to > from { (0, 0, 0) } else { (fs, fe, fb) });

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

        let (m_from, m_to) = (self.m_from.get(), self.m_to.get());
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
                self.marquee.set_margin_start(0);
                self.marquee.set_margin_end(0);
                self.marquee.set_margin_bottom(0);
                self.marquee.unparent();
                self.dock.append(&self.marquee);
                self.dock.set_size_request(-1, -1);
                self.state.set(State::Docked);
            }
            State::Undocking => {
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
