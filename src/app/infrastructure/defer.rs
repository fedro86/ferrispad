//! Deferred message sending via FLTK event loop.

use crate::app::domain::messages::Message;
use fltk::app::{Sender, TimeoutHandle};

/// Post a message to be dispatched on the next event loop iteration (or after `delay` seconds).
/// Useful for deferring heavy work so the UI can update first.
pub fn defer_send(sender: Sender<Message>, delay: f64, msg: Message) -> TimeoutHandle {
    let mut msg = Some(msg);
    fltk::app::add_timeout3(delay, move |_| {
        if let Some(m) = msg.take() {
            sender.send(m);
        }
    })
}

/// The timer that hides something shown for a time (T0268). There is one at
/// most: a new start takes the place of the one before.
#[derive(Default)]
pub struct HideTimer(Option<TimeoutHandle>);

impl HideTimer {
    /// Send `msg` after `delay` seconds, counted from now.
    pub fn start(&mut self, sender: Sender<Message>, delay: f64, msg: Message) {
        self.stop();
        self.0 = Some(defer_send(sender, delay, msg));
    }

    /// Nothing is shown any more: no timer runs.
    pub fn stop(&mut self) {
        if let Some(timer) = self.0.take() {
            fltk::app::remove_timeout3(timer);
        }
    }

    /// Whether the time is not over yet. A message that arrives now is from
    /// an earlier timer: it went off before `start` or `stop` removed it.
    /// Asking FLTK about a timer that went off is sound: fltk-rs never frees
    /// its closure, so no other timer gets the same address.
    pub fn running(&self) -> bool {
        self.0.is_some_and(fltk::app::has_timeout3)
    }
}
