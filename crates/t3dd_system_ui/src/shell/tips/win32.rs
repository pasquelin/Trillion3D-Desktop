//! The bubbles of help of Windows, asked through the boundary crate. Main thread only, no `unsafe`.

use core::cell::RefCell;

use t3dd_math::PAIR_PARTS;
use t3dd_platform::HeaderWindow;
use t3dd_win32_bridge::{BoxOwner, SystemTip, pointer_in_window};

use super::TipDesk;

/// The bubbles of Windows, one by window that has one.
#[derive(Default)]
pub(crate) struct Win32Tips {
    held: RefCell<Vec<(BoxOwner, SystemTip)>>,
}

impl TipDesk for Win32Tips {
    fn give(&self, window: &dyn HeaderWindow, text: Option<&str>) -> bool {
        let Some(handle) = window.handle() else {
            return false;
        };
        let Some(owner) = BoxOwner::of(&handle) else {
            return false;
        };
        let mut held = self.held.borrow_mut();
        let at = held.iter().position(|(of, _)| *of == owner);
        match (at.and_then(|at| held.get(at)), text) {
            (Some((_, tip)), Some(text)) => tip.says(text),
            (Some(_), None) => held.retain(|(of, _)| *of != owner),
            (None, Some(text)) => {
                let Some(tip) = SystemTip::over(&handle, text) else {
                    return false;
                };
                held.push((owner, tip));
            }
            (None, None) => {}
        }
        true
    }

    fn pointer_px(&self, window: &dyn HeaderWindow) -> Option<[f64; PAIR_PARTS]> {
        pointer_in_window(&window.handle()?)
    }
}
