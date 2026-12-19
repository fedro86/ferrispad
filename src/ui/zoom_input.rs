//! The mouse and keys that zoom the editor (T0219).
//!
//! View → Zoom's menu shortcuts are Ctrl+= (Zoom In), Ctrl+- (Zoom Out)
//! and Ctrl+0 (Reset Zoom), rebindable like every built-in shortcut. Two
//! more inputs are read here, as in Notepad and the browsers:
//! - Ctrl + the mouse wheel over an editor pane (the main editor, the split
//!   view's panes): up zooms in, down zooms out;
//! - Ctrl and "+" (Shift+= on a US keyboard, its own key on many others)
//!   and the keypad's "+", "-" and "0".
//!
//! Ctrl is the Control key on every system, as for FerrisPad's other
//! shortcuts: on macOS FLTK reports Command as Meta, not Ctrl.

use std::cell::Cell;
use std::time::{Duration, Instant};

use fltk::enums::{Key, Shortcut};

use crate::app::domain::zoom::ZoomStep;

/// Ctrl held, and neither Alt nor Meta (Cmd). Shift does not matter: it
/// gives "+" on a US keyboard.
fn ctrl_only(state: Shortcut) -> bool {
    state.contains(Shortcut::Ctrl) && !state.intersects(Shortcut::Alt | Shortcut::Meta)
}

/// How wheel events turn into zoom steps on this system (`WheelBurst`).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WheelTuning {
    /// Events of one direction closer than this are one burst.
    pub gap: Duration,
    /// Within a burst, after its first step, one more step each time this
    /// many wheel units (`|Fl::event_dy|`) have added up.
    pub threshold: u32,
}

/// X11 and Windows: one event is one notch, `dy` = ±1. X11 sends a button
/// press per notch (a touchpad's smooth scroll too, in notch-sized
/// clicks); Windows' FLTK adds `WM_MOUSEWHEEL` deltas up to whole notches
/// of 120. So every unit is a step, as before: a notch zooms one step, also
/// when the wheel is spun fast.
pub const NOTCH_TUNING: WheelTuning = WheelTuning {
    gap: Duration::from_millis(50),
    threshold: 1,
};

/// macOS: the gap that ends a burst, in milliseconds. To tune on the
/// user's hardware (T0219): the events of one swipe or one smoothed notch
/// are frame paced, 8 to 17 ms apart.
pub const COCOA_BURST_GAP_MS: u64 = 80;

/// macOS: the wheel units that make one more step inside a burst, after
/// its first. To tune on the user's hardware (T0219): one notch of a
/// smooth-scrolling mouse must stay under it (the modelled MagSpeed notch
/// in the tests is 67 units), a long fast spin a few times over it.
pub const COCOA_STEP_UNITS: u32 = 200;

/// macOS: FLTK's Cocoa handler (`cocoaMouseWheelHandler`) rounds each
/// `NSEvent` delta and adds one, so every event counts at least 1. A
/// trackpad or Magic Mouse swipe, and one notch of a mouse with macOS
/// scroll acceleration and smooth scrolling (the user's Logitech MX Master
/// 3S, MagSpeed wheel, Logi Options+), send a stream of small
/// pixel-precise events with a momentum tail, frame paced. One step per
/// event made one notch zoom 40 % → 250 % (T0219, the user's test of
/// a252d1a). Events less than `COCOA_BURST_GAP_MS` apart, one direction,
/// are one burst: its first event is one step, and one more comes for each
/// `COCOA_STEP_UNITS` units after it. So one notch or one short swipe is
/// one step, a long fast spin a few. A classic wheel's notch (`deltaY`
/// 1.0, so `dy` 2) spaced from the next is a burst of its own: one step.
pub const COCOA_TUNING: WheelTuning = WheelTuning {
    gap: Duration::from_millis(COCOA_BURST_GAP_MS),
    threshold: COCOA_STEP_UNITS,
};

/// This system's tuning.
pub const WHEEL_TUNING: WheelTuning = if cfg!(target_os = "macos") {
    COCOA_TUNING
} else {
    NOTCH_TUNING
};

/// What a wheel event does.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum WheelOutcome {
    /// No Ctrl: the widget scrolls as usual.
    Scroll,
    /// Ctrl held: the event is the zoom's, with a step or (inside a burst,
    /// or a sideways turn) none. Either way it does not scroll.
    Zoom(Option<ZoomStep>),
}

/// The state of a run of Ctrl + wheel events (T0219). Updated only by
/// wheel events, timed by the events themselves: no timer, nothing runs
/// between two events.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct WheelBurst {
    /// When the last event of the burst came.
    last: Option<Instant>,
    /// Its direction: -1 up (zoom in), 1 down (zoom out).
    dir: i32,
    /// Units added up since the burst's last step.
    acc: u32,
}

impl WheelBurst {
    /// One wheel event at `now`, with the modifiers `state` and FLTK's
    /// vertical amount `dy` (`Fl::event_dy`: negative up).
    pub fn feed(
        &mut self,
        tuning: WheelTuning,
        now: Instant,
        state: Shortcut,
        dy: i32,
    ) -> WheelOutcome {
        if !ctrl_only(state) {
            // Ctrl let go: what follows (a momentum tail) scrolls, and the
            // next Ctrl + wheel starts afresh.
            *self = Self::default();
            return WheelOutcome::Scroll;
        }
        if dy == 0 {
            // Sideways, inside a swipe: neither a step nor a scroll, and
            // the burst goes on.
            if self.last.is_some() {
                self.last = Some(now);
            }
            return WheelOutcome::Zoom(None);
        }
        let dir = dy.signum();
        let step = if dir < 0 { ZoomStep::In } else { ZoomStep::Out };
        let continues = self.dir == dir
            && self
                .last
                .is_some_and(|t| now.saturating_duration_since(t) <= tuning.gap);
        self.last = Some(now);
        if !continues {
            // A new burst, or the other direction: one step at once.
            self.dir = dir;
            self.acc = 0;
            return WheelOutcome::Zoom(Some(step));
        }
        self.acc = self.acc.saturating_add(dy.unsigned_abs());
        if self.acc >= tuning.threshold {
            // At most one step an event, and no backlog of steps.
            self.acc = (self.acc - tuning.threshold).min(tuning.threshold.saturating_sub(1));
            WheelOutcome::Zoom(Some(step))
        } else {
            WheelOutcome::Zoom(None)
        }
    }
}

thread_local! {
    /// The one burst of the UI thread: the editor and the split view's
    /// panes share it, so a swipe that crosses from one to the other is
    /// still one swipe.
    static BURST: Cell<WheelBurst> = Cell::new(WheelBurst::default());
}

/// The current FLTK wheel event, with this system's tuning: Ctrl + wheel up
/// zooms in, down zooms out, by bursts ([`WheelBurst`]). Without Ctrl the
/// wheel scrolls.
pub fn wheel_event() -> WheelOutcome {
    let state = fltk::app::event_state();
    let dy = fltk::app::event_dy_value();
    BURST.with(|b| {
        let mut burst = b.get();
        let out = burst.feed(WHEEL_TUNING, Instant::now(), state, dy);
        b.set(burst);
        out
    })
}

/// FLTK's keypad keys are the ASCII key plus `FL_KP` (0xff80).
const KP: i32 = 0xff80;

/// The zoom step of a key press the menu's shortcuts do not take: Ctrl and
/// "+" (the key `key`, or the text `text` it types) or the keypad's "+",
/// "-" and "0". The main keys "=", "-" and "0" are left to the menu, so a
/// rebound shortcut is never fired twice.
pub fn key_zoom_alias(state: Shortcut, key: Key, text: &str) -> Option<ZoomStep> {
    if !ctrl_only(state) {
        return None;
    }
    let bits = key.bits();
    if bits == KP + i32::from(b'+') {
        Some(ZoomStep::In)
    } else if bits == KP + i32::from(b'-') {
        Some(ZoomStep::Out)
    } else if bits == KP + i32::from(b'0') {
        Some(ZoomStep::Reset)
    } else if bits == i32::from(b'+') || text == "+" {
        Some(ZoomStep::In)
    } else {
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const UP: i32 = -1;
    const DOWN: i32 = 1;

    /// Feeds `events` (milliseconds from the start, `dy`) with Ctrl held
    /// and returns the steps taken.
    fn steps(tuning: WheelTuning, events: &[(u64, i32)]) -> Vec<ZoomStep> {
        let start = Instant::now();
        let mut burst = WheelBurst::default();
        events
            .iter()
            .filter_map(|&(ms, dy)| {
                match burst.feed(
                    tuning,
                    start + Duration::from_millis(ms),
                    Shortcut::Ctrl,
                    dy,
                ) {
                    WheelOutcome::Zoom(step) => step,
                    WheelOutcome::Scroll => panic!("Ctrl held, yet it scrolls"),
                }
            })
            .collect()
    }

    #[test]
    fn zoom_wheel_needs_ctrl() {
        let now = Instant::now();
        let mut b = WheelBurst::default();
        for state in [
            Shortcut::None,
            Shortcut::Shift,
            Shortcut::Meta,
            Shortcut::Ctrl | Shortcut::Alt,
            Shortcut::Ctrl | Shortcut::Meta,
        ] {
            assert_eq!(b.feed(NOTCH_TUNING, now, state, UP), WheelOutcome::Scroll);
        }
        assert_eq!(
            b.feed(NOTCH_TUNING, now, Shortcut::Ctrl, UP),
            WheelOutcome::Zoom(Some(ZoomStep::In))
        );
        let mut b = WheelBurst::default();
        assert_eq!(
            b.feed(NOTCH_TUNING, now, Shortcut::Ctrl | Shortcut::Shift, DOWN),
            WheelOutcome::Zoom(Some(ZoomStep::Out))
        );
        // Sideways with Ctrl: the zoom's, no step, no scroll.
        assert_eq!(
            WheelBurst::default().feed(NOTCH_TUNING, now, Shortcut::Ctrl, 0),
            WheelOutcome::Zoom(None)
        );
    }

    /// The user's case on macOS: one trackpad swipe, 30 small events 16 ms
    /// apart (each counts 1 after FLTK's rounding), is one step, where it
    /// was 30.
    #[test]
    fn zoom_wheel_burst_of_small_events_is_one_step() {
        let swipe: Vec<(u64, i32)> = (0..30).map(|i| (i * 16, UP)).collect();
        assert_eq!(steps(COCOA_TUNING, &swipe), vec![ZoomStep::In]);
        // With its momentum tail: 60 more, 8 ms apart (120 Hz), still a
        // step or two, not 90.
        let tail: Vec<(u64, i32)> = (0..60).map(|i| (480 + i * 8, UP)).collect();
        let n = steps(COCOA_TUNING, &[swipe.clone(), tail].concat()).len();
        assert!((1..=3).contains(&n), "{n} steps");
        // A long deliberate swipe: a few steps, in one direction.
        let long: Vec<(u64, i32)> = (0..100).map(|i| (i * 16, 3 * DOWN)).collect();
        let got = steps(COCOA_TUNING, &long);
        assert!((2..=6).contains(&got.len()), "{got:?}");
        assert!(got.iter().all(|s| *s == ZoomStep::Out));
    }

    /// The user's mouse on macOS: one MagSpeed notch, smoothed, is a stream
    /// of about 25 events 8 to 16 ms apart, larger first and decaying (the
    /// momentum). One step. A long fast spin, 12 such notches running into
    /// each other: a few steps, never one a notch or one an event.
    #[test]
    fn zoom_wheel_smooth_mouse_notch_is_one_step() {
        let notch_dys = [
            8, 7, 6, 5, 5, 4, 4, 3, 3, 3, 2, 2, 2, 2, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1, 1,
        ];
        let notch = |start: u64| -> Vec<(u64, i32)> {
            notch_dys
                .iter()
                .enumerate()
                .map(|(i, &d)| (start + 8 + i as u64 * 12, d * UP))
                .collect()
        };
        assert_eq!(steps(COCOA_TUNING, &notch(0)), vec![ZoomStep::In]);
        // Two notches a second apart: one step each.
        assert_eq!(
            steps(COCOA_TUNING, &[notch(0), notch(1000)].concat()),
            vec![ZoomStep::In; 2]
        );
        // A fast spin: a notch every 60 ms, the streams overlapping.
        let mut spin: Vec<(u64, i32)> = (0..12).flat_map(|n| notch(n * 60)).collect();
        spin.sort_by_key(|&(ms, _)| ms);
        let got = steps(COCOA_TUNING, &spin);
        assert!((2..=6).contains(&got.len()), "{} steps", got.len());
    }

    /// A classic wheel: each notch one step. Cocoa: spaced notches (dy 2,
    /// `deltaY` 1.0 plus FLTK's 1). X11 and Windows: dy 1 a notch, also
    /// spun fast (10 ms apart).
    #[test]
    fn zoom_wheel_notches_are_one_step_each() {
        let spaced: Vec<(u64, i32)> = (0..5).map(|i| (i * 120, 2 * UP)).collect();
        assert_eq!(steps(COCOA_TUNING, &spaced), vec![ZoomStep::In; 5]);
        let fast: Vec<(u64, i32)> = (0..8).map(|i| (i * 10, DOWN)).collect();
        assert_eq!(steps(NOTCH_TUNING, &fast), vec![ZoomStep::Out; 8]);
        let slow: Vec<(u64, i32)> = (0..3).map(|i| (i * 300, UP)).collect();
        assert_eq!(steps(NOTCH_TUNING, &slow), vec![ZoomStep::In; 3]);
    }

    /// The other direction starts a new burst: its first event is a step at
    /// once, even inside the gap.
    #[test]
    fn zoom_wheel_direction_change_resets() {
        let mut events: Vec<(u64, i32)> = (0..20).map(|i| (i * 16, UP)).collect();
        events.extend((0..20).map(|i| (320 + i * 16, DOWN)));
        assert_eq!(
            steps(COCOA_TUNING, &events),
            vec![ZoomStep::In, ZoomStep::Out]
        );
    }

    /// Ctrl let go ends the burst: the next Ctrl + wheel is a step at once.
    #[test]
    fn zoom_wheel_ctrl_release_resets() {
        let t = Instant::now();
        let ms = |n| t + Duration::from_millis(n);
        let mut b = WheelBurst::default();
        let zoom = WheelOutcome::Zoom(Some(ZoomStep::In));
        assert_eq!(b.feed(COCOA_TUNING, ms(0), Shortcut::Ctrl, UP), zoom);
        assert_eq!(
            b.feed(COCOA_TUNING, ms(10), Shortcut::Ctrl, UP),
            WheelOutcome::Zoom(None)
        );
        assert_eq!(
            b.feed(COCOA_TUNING, ms(20), Shortcut::None, UP),
            WheelOutcome::Scroll
        );
        assert_eq!(b.feed(COCOA_TUNING, ms(30), Shortcut::Ctrl, UP), zoom);
    }

    #[test]
    fn zoom_key_aliases() {
        let kp = |c: u8| Key::from_i32(KP + i32::from(c));
        let ctrl = Shortcut::Ctrl;
        let shift = Shortcut::Ctrl | Shortcut::Shift;
        assert_eq!(key_zoom_alias(ctrl, kp(b'+'), "+"), Some(ZoomStep::In));
        assert_eq!(key_zoom_alias(ctrl, kp(b'-'), "-"), Some(ZoomStep::Out));
        assert_eq!(key_zoom_alias(ctrl, kp(b'0'), "0"), Some(ZoomStep::Reset));
        // US keyboard: Shift+= types "+".
        assert_eq!(
            key_zoom_alias(shift, Key::from_char('='), "+"),
            Some(ZoomStep::In)
        );
        // Its own "+" key (Italian, German).
        assert_eq!(
            key_zoom_alias(ctrl, Key::from_char('+'), ""),
            Some(ZoomStep::In)
        );
        // The menu's own shortcuts are not aliases.
        assert_eq!(key_zoom_alias(ctrl, Key::from_char('='), "="), None);
        assert_eq!(key_zoom_alias(ctrl, Key::from_char('-'), "-"), None);
        assert_eq!(key_zoom_alias(ctrl, Key::from_char('0'), "0"), None);
        // Without Ctrl, or with Cmd, "+" is just a key.
        assert_eq!(key_zoom_alias(Shortcut::None, kp(b'+'), "+"), None);
        assert_eq!(
            key_zoom_alias(Shortcut::Meta, Key::from_char('+'), "+"),
            None
        );
    }
}
