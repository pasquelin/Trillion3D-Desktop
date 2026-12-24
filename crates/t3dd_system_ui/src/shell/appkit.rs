//! The boxes of the system over AppKit: each kind makes its box of a request and reads its end; the
//! boundary crate (`t3dd_metal_bridge`) attaches it to its window. Main thread only, no `unsafe`.

use objc2::MainThreadMarker;
use objc2_app_kit::NSEvent;
use t3dd_metal_bridge::{Sheet, SheetEnded, SheetOpening, SystemBox, main_thread, open_sheet};
use t3dd_platform::HeaderWindow;

use super::sheet::{Chosen, Opening, SheetsBridge};
use crate::asked::Asked;

/// A request AppKit has a box for.
pub(crate) trait AppKitBox: Asked {
    /// The box, not shown, and what reads the code of its end into `chosen`.
    fn made_for(&self, main: MainThreadMarker, chosen: Chosen<Self>) -> (SystemBox, SheetEnded)
    where
        Self: Sized;
}

/// The boxes attached to their windows.
#[derive(Debug, Default)]
pub(crate) struct AppKitSheets {
    open: Vec<(u64, Sheet)>,
}

impl<R: AppKitBox> SheetsBridge<R> for AppKitSheets {
    fn open(
        &mut self,
        request: u64,
        window: &dyn HeaderWindow,
        asked: &R,
        chosen: Chosen<R>,
    ) -> Opening {
        let (Ok(main), Some(handle)) = (main_thread(), window.handle()) else {
            return Opening::Absent;
        };
        let make = Box::new(move || asked.made_for(main, chosen));
        match open_sheet(&handle, main, make) {
            Ok(SheetOpening::Open(sheet)) => {
                self.open.push((request, sheet));
                Opening::Open
            }
            Ok(SheetOpening::Busy) => Opening::Busy,
            Ok(SheetOpening::NoWindow) | Err(_) => Opening::Absent,
        }
    }

    fn close(&mut self, request: u64) {
        if let Some(at) = self.open.iter().position(|(of, _)| *of == request) {
            self.open.swap_remove(at).1.close();
        }
    }

    fn mouse_held(&self) -> bool {
        NSEvent::pressedMouseButtons() != 0
    }
}
