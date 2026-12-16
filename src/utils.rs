use gtk::glib;
use gtk::glib::object::Cast;
use gtk::glib::subclass::types::ObjectSubclassIsExt;
use gtk::glib::value::{ValueTypeMismatchError, ValueTypeMismatchOrNoneError};
use gtk::prelude::WidgetExt;
use std::cmp::max;
use std::time::{Duration, Instant};
use std::{cell::RefCell, rc::Rc};

use crate::models::FadeState;
use crate::window::Window;

const PLAYING_IMAGE_FADE_DURATION_MS: u64 = 200;

const COVER: &str = "cover";
const NO_COVER: &str = "no-cover";

pub fn animate_opacity(
    widget: gtk::Image,
    target_opacity: f64,
    timeout: &Rc<RefCell<Option<glib::SourceId>>>,
) {
    if let Some(prev) = timeout.borrow_mut().take() {
        prev.remove();
    }

    let current_opacity = widget.opacity();
    if target_opacity > 0.0 {
        widget.set_visible(true);
    }
    if (current_opacity - target_opacity).abs() < 0.01 {
        return;
    }

    let state = Rc::new(RefCell::new(FadeState {
        start_time: Instant::now(),
        start_opacity: current_opacity,
        target_opacity,
        timeout_ref: Rc::clone(timeout),
    }));

    let id = glib::timeout_add_local(
        Duration::from_millis(max(1, PLAYING_IMAGE_FADE_DURATION_MS / 10)),
        move || fade_tick_cb(&widget, Rc::clone(&state)),
    );

    timeout.replace(Some(id));
}

pub fn fade_tick_cb(widget: &gtk::Image, state: Rc<RefCell<FadeState>>) -> glib::ControlFlow {
    let elapsed = state.borrow().start_time.elapsed().as_millis() as f64;
    let progress = (elapsed / PLAYING_IMAGE_FADE_DURATION_MS as f64).clamp(0.0, 1.0);
    let start = state.borrow().start_opacity;
    let target = state.borrow().target_opacity;
    let current_opacity = start + (progress * (target - start));
    widget.set_opacity(current_opacity);
    if progress >= 1.0 {
        if state.borrow().target_opacity <= 0.0 {
            widget.set_visible(false);
        }

        state.borrow().timeout_ref.borrow_mut().take();
        return glib::ControlFlow::Break;
    }
    glib::ControlFlow::Continue
}

pub fn print_gobject_prop_set_err(prop: &str, obj: &str, e: ValueTypeMismatchError) {
    eprintln!("error setting property {} on {}: {}", prop, obj, e);
}

pub fn print_gobject_prop_set_err_or_none(
    prop: &str,
    obj: &str,
    e: ValueTypeMismatchOrNoneError<ValueTypeMismatchError>,
) {
    eprintln!("error setting property {} on {}: {}", prop, obj, e);
}

pub fn set_cover_art_on_stack(win: &Window, cover_stack: &gtk::Stack, hash: &str) {
    if let Some(music_lib) = win.imp().music_library.borrow().as_ref()
        && let Some(covers) = music_lib.covers.as_ref()
    {
        let cover = covers.get(hash);
        cover_stack.set_visible_child_name(NO_COVER);

        if let Some(c) = cover {
            cover_stack.set_visible_child_name(COVER);
            if let Some(image) = cover_stack
                .visible_child()
                .and_then(|child| child.dynamic_cast::<gtk::Image>().ok())
            {
                image.set_paintable(Some(&c.texture));
            } else {
                cover_stack.set_visible_child_name(NO_COVER);
            }
        }
    }
}

pub fn format_time(t: u64, negative: bool) -> String {
    if negative {
        format!("-{}:{:02}", t / 60, t % 60)
    } else {
        format!("{}:{:02}", t / 60, t % 60)
    }
}

pub fn format_time_to_mins(t: u64) -> String {
    format!("{} mins", t / 60)
}
