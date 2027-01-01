//! What follows the boxes asked, alerts or boxes of files, at each turn of the main thread: one sheet at a
//! time attached to a window, the others after it, those answered or left without a window taken away.
//!
//! At rest a turn reads one flag: no call to the system, no allocation, no wake asked. A box open never
//! holds the main thread.

use std::sync::Arc;
use std::sync::atomic::Ordering;

use t3dd_base::Nanos;
use t3dd_platform::{HeaderWindow, HeaderWindows, WindowId};

use super::SystemPart;
use crate::asked::{AnswerOrigin, Asked, AskedShared};
use crate::state::Shared;

/// A box the main thread shows.
pub(crate) trait Shown: Asked {
    /// It waits for its turn.
    const ASKED: Self::State;
    /// The system shows it.
    const OPEN: Self::State;
    /// The system cannot show it, and the interface answers it; none to close it without a choice.
    const ABSENT: Option<Self::State>;

    /// Whether it opens only once every button of the mouse is released.
    fn after_release(&self) -> bool {
        false
    }
}

/// What became of a box to show.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Opening {
    /// It shows.
    Open,
    /// Another box is on the window, or has not given it back yet.
    Busy,
    /// The system does not show it.
    Absent,
}

/// What receives the end of a box, on any thread: the choice, none without one, and who ended it. Always
/// called, or the box would wait for ever.
pub(crate) type Chosen<R> = Box<dyn Fn(Option<<R as Asked>::Choice>, AnswerOrigin) + Send>;

/// The calls to the system for the boxes of one kind, on the main thread.
pub(crate) trait SheetsBridge<R: Asked> {
    /// Shows `asked` over `window` and returns at once; `chosen` receives the choice, at a later turn.
    fn open(
        &mut self,
        request: u64,
        window: &dyn HeaderWindow,
        asked: &R,
        chosen: Chosen<R>,
    ) -> Opening;
    /// Takes the box of `request` off the screen if it is still there, and lets it go.
    fn close(&mut self, request: u64);
    /// Whether a button of the mouse is held down now.
    fn mouse_held(&self) -> bool;
}

/// The boxes of one kind, on the main thread.
pub(crate) struct SheetsLine<R: Asked> {
    asked: Arc<AskedShared<R>>,
    shared: Arc<Shared>,
    bridge: Box<dyn SheetsBridge<R>>,
    /// The boxes the system shows, and their windows.
    open: Vec<(u64, WindowId)>,
    /// When a box that could not show yet is tried again.
    again: Option<Nanos>,
    ended: bool,
}

impl<R: Shown> SheetsLine<R> {
    pub(crate) fn new(
        asked: Arc<AskedShared<R>>,
        shared: Arc<Shared>,
        bridge: Box<dyn SheetsBridge<R>>,
    ) -> Self {
        Self {
            asked,
            shared,
            bridge,
            open: Vec::new(),
            again: None,
            ended: false,
        }
    }

    /// Shows the first box that waits over each window that has none.
    fn open_next(&mut self, windows: &mut dyn HeaderWindows, now: Nanos) {
        if self.shared.boxes_held.load(Ordering::Acquire) {
            // Another shows its own: one box at a time.
            self.again = self.asked.holds().then(|| self.shared.next_look(now));
            return;
        }
        let mut taken: Vec<WindowId> = self.open.iter().map(|&(_, window)| window).collect();
        for kept in self.asked.pending() {
            let Some(id) = kept.parent.filter(|id| !taken.contains(id)) else {
                continue;
            };
            if kept.state != R::ASKED {
                continue;
            }
            let unmade = windows.asked(id);
            let opening = match windows.window(id) {
                None if !unmade => {
                    self.asked.answer(kept.request, None, AnswerOrigin::System);
                    continue;
                }
                Some(window) if !(kept.asked.after_release() && self.bridge.mouse_held()) => {
                    let (asked, request) = (Arc::clone(&self.asked), kept.request);
                    let chosen = Box::new(move |choice, origin| {
                        asked.answer(request, choice, origin);
                    });
                    self.bridge.open(request, window, &kept.asked, chosen)
                }
                // Not made yet, or a button of the mouse is held: tried again.
                _ => Opening::Busy,
            };
            match opening {
                Opening::Open => {
                    taken.push(id);
                    self.open.push((kept.request, id));
                    // Closed by a command meanwhile: the answer asks another turn, which takes it away. Left
                    // to the interface by its thread meanwhile: it stays so.
                    self.asked.passes(kept.request, &R::ASKED, R::OPEN);
                }
                Opening::Busy => {
                    taken.push(id);
                    self.again = Some(self.shared.next_look(now));
                }
                Opening::Absent => {
                    if let Some(absent) = R::ABSENT {
                        self.asked.say(kept.request, absent);
                    } else {
                        self.asked.answer(kept.request, None, AnswerOrigin::System);
                    }
                }
            }
        }
    }

    /// Whether the system shows one of them that has no answer yet.
    #[cfg(any(target_os = "macos", test))]
    pub(crate) fn shows(&self) -> bool {
        let mut open = self.open.iter();
        open.any(|&(request, _)| self.asked.waits(request))
    }

    /// The window `window` is about to close: its box goes before it, answered by what loses nothing.
    pub(crate) fn let_go(&mut self, window: WindowId) {
        let (asked, bridge) = (&self.asked, &mut self.bridge);
        self.open.retain(|&(request, of)| {
            if of == window {
                asked.answer(request, None, AnswerOrigin::System);
                bridge.close(request);
            }
            of != window
        });
        self.note_shown();
    }

    /// Tells whether a box of this line is on the screen.
    fn note_shown(&self) {
        self.asked.note_shown(!self.open.is_empty());
    }
}

impl<R: Shown> SystemPart for SheetsLine<R> {
    /// Allocates nothing while nothing changed.
    fn serve(&mut self, windows: &mut dyn HeaderWindows, now: Nanos) {
        if self.asked.ended() {
            for (request, _) in self.open.drain(..) {
                self.bridge.close(request);
            }
            self.note_shown();
            self.again = None;
            self.ended = true;
            return;
        }
        let changed = self.asked.take_changed();
        if !changed && self.open.is_empty() && self.again.is_none() {
            return;
        }
        let (asked, bridge) = (&self.asked, &mut self.bridge);
        let mut closed = false;
        self.open.retain(|&(request, window)| {
            if windows.window(window).is_none() {
                asked.answer(request, None, AnswerOrigin::System);
            }
            let stays = asked.waits(request);
            if !stays {
                bridge.close(request);
                closed = true;
            }
            stays
        });
        if changed || closed || self.again.is_some_and(|again| again <= now) {
            self.again = None;
            self.open_next(windows, now);
            self.note_shown();
        }
    }

    fn closing(&mut self, window: WindowId, _: &dyn HeaderWindow) {
        self.let_go(window);
    }

    fn due(&self) -> Option<Nanos> {
        self.again
    }

    fn ended(&self) -> bool {
        self.ended
    }
}
