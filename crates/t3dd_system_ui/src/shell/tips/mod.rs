//! What follows the bubbles of help of the system, at each turn of the main thread: the text of the one
//! whose part of the window is under the pointer is given to the system, and taken back as the pointer
//! leaves it. Where the pointer is is asked of the system, so a program that keeps the events of its windows
//! to itself has its bubbles all the same: each of them turns the loop.
//!
//! With no bubble asked, an event and a turn each read one flag: no call to the system, no allocation, no
//! wake asked.

#[cfg(target_os = "macos")]
pub(crate) mod appkit;
#[cfg(test)]
mod tests;

use core::sync::atomic::Ordering;
use std::sync::Arc;

use t3dd_base::Nanos;
use t3dd_math::PAIR_PARTS;
use t3dd_platform::{HeaderWindow, HeaderWindows, PlatformEvent, WindowId};

use super::SystemPart;
use crate::state::Shared;
use crate::tip::{Tip, TipShared};

/// What the bubbles ask of the system, on the main thread.
pub(crate) trait TipDesk {
    /// Gives `window` the text of its bubble, or takes it back: whether the system took it.
    fn give(&self, window: &dyn HeaderWindow, text: Option<&str>) -> bool;
    /// Where the pointer is in `window` now, in pixels from its top left corner.
    fn pointer_px(&self, window: &dyn HeaderWindow) -> Option<[f64; PAIR_PARTS]>;
}

/// The bubbles of the system, on the main thread.
pub(crate) struct TipsLine {
    tips: Arc<TipShared>,
    shared: Arc<Shared>,
    desk: Box<dyn TipDesk>,
    ended: bool,
}

impl TipsLine {
    pub(crate) const fn new(
        tips: Arc<TipShared>,
        shared: Arc<Shared>,
        desk: Box<dyn TipDesk>,
    ) -> Self {
        Self {
            tips,
            shared,
            desk,
            ended: false,
        }
    }

    /// Puts `tip` as it is asked now on its window: whether it is done with.
    fn follow(&self, tip: &mut Tip, window: &dyn HeaderWindow) -> bool {
        let inside = !tip.cleared
            && self
                .desk
                .pointer_px(window)
                .is_some_and(|at| tip.rect_px.contains(at));
        tip.put_away &= inside;
        if !inside || tip.put_away {
            tip.refused = false;
            self.take_back(tip, window);
            return tip.cleared;
        }
        let same_part = tip.held == Some(tip.rect_px);
        if (same_part || tip.refused) && !tip.stale {
            return false;
        }
        if !same_part {
            // One given for another part shows there still: it goes first.
            self.take_back(tip, window);
        }
        tip.refused = !self.desk.give(window, Some(&tip.text));
        tip.held = (!tip.refused).then_some(tip.rect_px);
        tip.stale = false;
        false
    }

    /// Takes the text of `tip` back from the system, if it holds one.
    fn take_back(&self, tip: &mut Tip, window: &dyn HeaderWindow) {
        if tip.held.take().is_some() {
            let _ = self.desk.give(window, None);
        }
    }
}

impl SystemPart for TipsLine {
    fn opened(&mut self, _window: WindowId) {}

    /// Allocates nothing.
    fn event(&mut self, _window: Option<WindowId>, event: &PlatformEvent<'_>) {
        if !self.tips.any() {
            return;
        }
        let puts_away = match *event {
            PlatformEvent::Key {
                down: true,
                synthetic: false,
                ..
            } => true,
            // Two fingers put on a trackpad tell a wheel that did not turn.
            PlatformEvent::Wheel { delta, .. } => delta.iter().any(|&turned| turned != 0.0),
            _ => event.presses(),
        };
        if puts_away {
            self.tips.put_away();
        }
    }

    fn pressed(&mut self, _window: WindowId) {
        if self.tips.any() {
            self.tips.put_away();
        }
    }

    fn closing(&mut self, _window: WindowId) {}

    /// The window may outlive this call, in a program that lends it: its view keeps no text of ours.
    fn let_go(&mut self, id: WindowId, window: &dyn HeaderWindow) {
        self.tips.let_go(|tip| {
            let gone = tip.window == id;
            if gone {
                self.take_back(tip, window);
            }
            gone
        });
    }

    fn closed(&mut self, id: WindowId) {
        self.tips.let_go(|tip| tip.window == id);
    }

    fn serve(&mut self, windows: &mut dyn HeaderWindows, _now: Nanos) {
        if self.shared.stopping.load(Ordering::Acquire) {
            self.tips.let_go(|tip| {
                if let Some(window) = windows.window(tip.window) {
                    self.take_back(tip, window);
                }
                true
            });
            self.ended = true;
            return;
        }
        if !self.tips.any() {
            return;
        }
        self.tips.let_go(|tip| match windows.window(tip.window) {
            Some(window) => self.follow(tip, window),
            None => !windows.asked(tip.window),
        });
    }

    fn due(&self) -> Option<Nanos> {
        None
    }

    fn ended(&self) -> bool {
        self.ended
    }
}
