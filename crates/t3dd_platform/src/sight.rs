//! The sight of a window just shown, for whoever holds windows of the system: the module `window` and the
//! editor, whose loop holds its own. macOS says a window out of sight as it is shown, in sight a moment
//! later, and tells no change to a window that stays out of sight from its start: it draws first, and
//! its sight is asked again once `window.sight_settle_ms` passed.

use t3dd_base::Nanos;

use crate::backend::{NativeWindowId, NativeWindows};

/// When the sight of a window is asked again of the system, which said it out of sight as it was shown.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SettlingSight {
    pub(crate) due: Option<Nanos>,
}

impl SettlingSight {
    /// Asks the system the sight of the window `native`, just shown. Said out of sight, it is asked again
    /// at `again`. Whether the system answered: the window draws then whatever the answer, for its first
    /// image must not wait for the system to draw it.
    pub fn shown(
        &mut self,
        out: &mut dyn NativeWindows,
        native: NativeWindowId,
        again: Nanos,
    ) -> bool {
        let Some(occluded) = out.occluded(native) else {
            return false;
        };
        self.due = occluded.then_some(again);
        true
    }

    /// Asks it again at `again`: what was asked of the window may not have been done.
    pub(crate) fn ask_again(&mut self, again: Nanos) {
        self.due = Some(again);
    }

    /// When the sight is asked again; none when nothing waits.
    pub const fn due(self) -> Option<Nanos> {
        self.due
    }

    /// Whether the moment to ask it again came at `now`: said once.
    pub fn comes_due(&mut self, now: Nanos) -> bool {
        self.due.take_if(|due| *due <= now).is_some()
    }
}
