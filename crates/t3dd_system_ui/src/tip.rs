//! The bubble of help the system draws over a part of a window: its text, and the part it belongs to.
//!
//! One bubble by window, the one of the control under the pointer: the interface asks it as the pointer
//! comes on a control ([`SystemUi::set_tip`]), and takes it back as it leaves
//! ([`SystemUi::clear_tip`]). The system draws it, places it under the pointer and shows it after its own
//! delay. The bubble the interface draws itself is a raised surface (`crate::popup`).

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Mutex, MutexGuard};

use t3dd_base::EngineError;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_math::Rect;
use t3dd_platform::WindowId;

use crate::codes;
use crate::state::SystemUi;

/// Fixed (structure): the longest text of a bubble, in bytes: past what a person reads in one
/// (the hint of `checked` says it).
pub(crate) const TEXT_MAX_BYTES: u32 = 4096;

/// Who draws the bubbles of help.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TipPath {
    /// The system, which the engine asks.
    System,
    /// Nobody of the system yet: it has bubbles, and the part of the engine that asks them is to be
    /// written.
    Blocked,
    /// The interface: the system has none.
    Interface,
}

impl TipPath {
    /// On this system.
    pub const HERE: Self = if cfg!(target_os = "macos") {
        Self::System
    } else if cfg!(target_os = "windows") {
        Self::Blocked
    } else {
        Self::Interface
    };

    /// Whether the engine asks them of the system.
    pub const fn is_system(self) -> bool {
        matches!(self, Self::System)
    }

    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::System => "system",
            Self::Blocked => "blocked",
            Self::Interface => "interface",
        }
    }

    /// Refuses a bubble where the system draws none, with the reason.
    fn served(self) -> Result<(), EngineError> {
        let why = match self {
            Self::System => return Ok(()),
            Self::Blocked => {
                t3dd_base::message!("the engine does not ask this system its bubbles of help yet: that part is to be written";
                    hint = "the interface draws its own meanwhile: system_ui.popup.create with passes_pointer, or the bubbles of the editor")
            }
            Self::Interface => {
                t3dd_base::message!("this system has no bubble of help";
                    hint = "the interface draws its own: system_ui.popup.create with passes_pointer, or the bubbles of the editor")
            }
        };
        Err(EngineError::new(codes::UNAVAILABLE, why))
    }
}

/// Where a bubble of the system is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum TipState {
    /// The pointer is not on its part of the window.
    Waiting,
    /// The system has it: it shows it once the pointer has rested, after its own delay.
    Given,
    /// A press, the wheel or a key put it away, until the pointer leaves its part of the window.
    PutAway,
    /// The system did not take it: the window is none of the system's.
    Refused,
}

impl TipState {
    /// Fixed (format): its name in a command.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Waiting => "waiting",
            Self::Given => "given",
            Self::PutAway => "put_away",
            Self::Refused => "refused",
        }
    }
}

/// A bubble of the system asked over a window.
#[derive(Clone, PartialEq, Debug)]
pub struct TipView {
    /// The window.
    pub window: WindowId,
    /// The part of the window it belongs to, in pixels from the top left corner of its inner area.
    pub rect_px: Rect,
    /// What it says.
    pub text: String,
    /// Where it is.
    pub state: TipState,
}

/// The bubble of a window, and what the system holds of it.
#[derive(Debug)]
pub(crate) struct Tip {
    pub(crate) window: WindowId,
    pub(crate) rect_px: Rect,
    pub(crate) text: String,
    /// Taken back: the row goes once the system gave its text back.
    pub(crate) cleared: bool,
    /// Put away until the pointer leaves its part.
    pub(crate) put_away: bool,
    /// The part the system holds a text for.
    pub(crate) held: Option<Rect>,
    /// Whether that text is another than [`Self::text`].
    pub(crate) stale: bool,
    pub(crate) refused: bool,
}

impl Tip {
    fn state(&self) -> TipState {
        if self.put_away {
            TipState::PutAway
        } else if self.refused {
            TipState::Refused
        } else if self.held.is_some() {
            TipState::Given
        } else {
            TipState::Waiting
        }
    }
}

/// What the interface, the commands and the main thread share of the bubbles of the system.
#[derive(Debug, Default)]
pub(crate) struct TipShared {
    tips: Mutex<Vec<Tip>>,
    /// A bubble is asked: the main thread follows the pointer, the presses and the keys.
    any: AtomicBool,
}

impl TipShared {
    pub(crate) fn tips(&self) -> MutexGuard<'_, Vec<Tip>> {
        self.tips.locked()
    }

    /// Asks the bubble `text` for the part `rect_px` of `window`, in place of the one before: whether
    /// anything changed. Another text for the same part changes it where it shows; the one put away
    /// stays so. Allocates nothing while nothing changes.
    pub(crate) fn set(&self, window: WindowId, rect_px: Rect, text: &str) -> bool {
        let mut tips = self.tips();
        match tips.iter_mut().find(|tip| tip.window == window) {
            Some(tip) => {
                let same_part = !tip.cleared && tip.rect_px == rect_px;
                if same_part && tip.text == text {
                    return false;
                }
                if tip.text != text {
                    tip.text.clear();
                    tip.text.push_str(text);
                    tip.stale = true;
                }
                if !same_part {
                    tip.rect_px = rect_px;
                    (tip.cleared, tip.put_away, tip.refused) = (false, false, false);
                }
            }
            None => tips.push(Tip {
                window,
                rect_px,
                text: text.to_owned(),
                cleared: false,
                put_away: false,
                held: None,
                stale: false,
                refused: false,
            }),
        }
        self.any.store(true, Ordering::Release);
        true
    }

    /// Whether a bubble is asked: one load.
    pub(crate) fn any(&self) -> bool {
        self.any.load(Ordering::Acquire)
    }

    /// Takes back the bubble of `window`: whether there was one.
    pub(crate) fn clear(&self, window: WindowId) -> bool {
        if !self.any() {
            return false;
        }
        let mut tips = self.tips();
        let asked = tips
            .iter_mut()
            .find(|tip| tip.window == window && !tip.cleared);
        let Some(tip) = asked else {
            return false;
        };
        tip.cleared = true;
        true
    }

    fn views(&self) -> Vec<TipView> {
        let tips = self.tips();
        let asked = tips.iter().filter(|tip| !tip.cleared);
        asked
            .map(|tip| TipView {
                window: tip.window,
                rect_px: tip.rect_px,
                text: tip.text.clone(),
                state: tip.state(),
            })
            .collect()
    }

    /// Whether `window` has one.
    fn has(&self, window: WindowId) -> bool {
        let tips = self.tips();
        tips.iter().any(|tip| tip.window == window && !tip.cleared)
    }

    /// The bubbles asked.
    pub(crate) fn count(&self) -> usize {
        self.tips().iter().filter(|tip| !tip.cleared).count()
    }
}

/// What the main thread tells and asks of the bubbles.
#[cfg(any(target_os = "macos", test))]
impl TipShared {
    /// Puts every bubble away: a press, the wheel or a key. With none asked, one load.
    pub(crate) fn put_away(&self) {
        if !self.any() {
            return;
        }
        for tip in self.tips().iter_mut() {
            tip.put_away = true;
        }
    }

    /// Lets go of the bubbles `gone` says, which the system no longer holds.
    pub(crate) fn let_go(&self, mut gone: impl FnMut(&mut Tip) -> bool) {
        let mut tips = self.tips();
        tips.retain_mut(|tip| !gone(tip));
        self.any.store(!tips.is_empty(), Ordering::Release);
    }
}

/// Refuses a part that is no rectangle, a text empty or too long.
fn checked(rect_px: &Rect, text: &str) -> Result<(), EngineError> {
    let is_rect = rect_px.parts().iter().all(|part| part.is_finite())
        && rect_px.width > 0.0
        && rect_px.height > 0.0;
    if is_rect && !text.is_empty() && t3dd_base::saturated_u32(text.len()) <= TEXT_MAX_BYTES {
        return Ok(());
    }
    Err(EngineError::new(
        codes::TOOLTIP_INVALID,
        t3dd_base::message!("the part of the window or the text of the bubble is not one";
            hint = "give rect_px as left, top, width, height, the last two above zero, and a text of 1 to 4096 bytes"),
    ))
}

impl SystemUi {
    /// Whether the system draws the bubbles of help here; elsewhere the interface draws its own.
    pub const fn tips_available(&self) -> bool {
        TipPath::HERE.is_system()
    }

    /// Asks the system the bubble `text` for the part `rect_px` of `window`, in place of the one this
    /// window had. It shows while the pointer is on that part, after the delay of the system; a press,
    /// the wheel or a key puts it away until the pointer leaves the part.
    ///
    /// Asked again unchanged, it does nothing: call it at each turn. `text` is already in the language
    /// of the person.
    ///
    /// # Errors
    ///
    /// `system_ui.unavailable`; `system_ui.tooltip.invalid`; the refusals of `WindowClient::window`.
    pub fn set_tip(&self, window: WindowId, rect_px: Rect, text: &str) -> Result<(), EngineError> {
        self.checked_tip(window, &rect_px, text)?;
        if self.tips.set(window, rect_px, text) {
            self.windows.wake_loop();
        }
        Ok(())
    }

    /// The checks of [`SystemUi::set_tip`], nothing asked.
    pub(crate) fn checked_tip(
        &self,
        window: WindowId,
        rect_px: &Rect,
        text: &str,
    ) -> Result<(), EngineError> {
        checked(rect_px, text)?;
        TipPath::HERE.served()?;
        self.running()?;
        self.known(window)
    }

    /// Whether `window` has a bubble of the system.
    pub(crate) fn has_tip(&self, window: WindowId) -> bool {
        self.tips.has(window)
    }

    /// Takes back the bubble of `window`, which goes at once: whether there was one.
    pub fn clear_tip(&self, window: WindowId) -> bool {
        let cleared = self.tips.clear(window);
        if cleared {
            self.windows.wake_loop();
        }
        cleared
    }

    /// The bubbles asked of the system.
    pub fn tips(&self) -> Vec<TipView> {
        self.tips.views()
    }
}
