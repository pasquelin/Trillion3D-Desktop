//! The bubbles of help of AppKit: the text of the view of a window. Main thread only, no `unsafe`.

use t3dd_math::PAIR_PARTS;
use t3dd_metal_bridge::{main_thread, pointer_in_window, set_system_tip};
use t3dd_platform::HeaderWindow;

use super::TipDesk;

/// The bubbles of AppKit.
pub(crate) struct AppKitTips;

impl TipDesk for AppKitTips {
    fn give(&self, window: &dyn HeaderWindow, text: Option<&str>) -> bool {
        let (Ok(main), Some(handle)) = (main_thread(), window.handle()) else {
            return false;
        };
        set_system_tip(&handle, text, main).is_ok()
    }

    fn pointer_px(&self, window: &dyn HeaderWindow) -> Option<[f64; PAIR_PARTS]> {
        let handle = window.handle()?;
        let at_pt = pointer_in_window(&handle, main_thread().ok()?).ok()??;
        Some(at_pt.map(|at| at * window.scale()))
    }
}
