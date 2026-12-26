//! The one line the module hands the loop of the windows: the headers first, then the other
//! parts.

use t3dd_base::Nanos;
use t3dd_math::PAIR_PARTS;
#[cfg(target_os = "macos")]
use t3dd_metal_bridge::{closes_release_no_window, main_thread};
use t3dd_platform::{
    HeaderLine, HeaderMoment, HeaderPress, HeaderWindow, HeaderWindows, PlatformEvent, WindowId,
};

use super::SystemPart;

/// The line of the module `system_ui`.
pub(crate) struct SystemLine {
    /// The headers whose buttons are the system's; none where they are not served.
    pub(crate) header: Option<Box<dyn HeaderLine>>,
    /// The others, in the order they are served.
    pub(crate) parts: Vec<Box<dyn SystemPart>>,
}

impl HeaderLine for SystemLine {
    fn opened(&mut self, id: WindowId) {
        for part in &mut self.parts {
            part.opened(id);
        }
    }

    fn event(&mut self, id: Option<WindowId>, event: &PlatformEvent<'_>) {
        for part in &mut self.parts {
            part.event(id, event);
        }
    }

    fn closed(&mut self, id: WindowId) {
        for part in &mut self.parts {
            part.closed(id);
        }
    }

    fn moment(
        &mut self,
        id: WindowId,
        moment: HeaderMoment,
        window: &dyn HeaderWindow,
        now: Nanos,
    ) {
        if moment == HeaderMoment::Closing {
            for part in &mut self.parts {
                part.closing(id);
            }
        }
        if let Some(header) = &mut self.header {
            header.moment(id, moment, window, now);
        }
    }

    fn pointer(
        &mut self,
        id: WindowId,
        at_px: Option<[f64; PAIR_PARTS]>,
        window: &dyn HeaderWindow,
    ) {
        if let Some(header) = &mut self.header {
            header.pointer(id, at_px, window);
        }
    }

    fn pressed(&mut self, id: WindowId, window: &dyn HeaderWindow) -> HeaderPress {
        let press = self
            .header
            .as_mut()
            .map_or(HeaderPress::Passed, |header| header.pressed(id, window));
        if press != HeaderPress::Passed {
            for part in &mut self.parts {
                part.pressed(id);
            }
        }
        press
    }

    fn leave_full_screen(&mut self, id: WindowId, window: &dyn HeaderWindow, now: Nanos) -> bool {
        self.header
            .as_mut()
            .is_some_and(|header| header.leave_full_screen(id, window, now))
    }

    fn show_raised(&mut self, _id: WindowId, window: &dyn HeaderWindow) -> bool {
        self.parts.iter_mut().any(|part| part.show_raised(window))
    }

    fn serve(&mut self, windows: &mut dyn HeaderWindows, now: Nanos) {
        if let Some(header) = &mut self.header {
            header.serve(windows, now);
        }
        for part in &mut self.parts {
            part.serve(windows, now);
        }
    }

    fn due(&self) -> Option<Nanos> {
        let parts = self.parts.iter().filter_map(|part| part.due());
        let header = self.header.as_ref().and_then(|header| header.due());
        parts.chain(header).min()
    }

    fn ended(&self) -> bool {
        self.header.as_ref().is_none_or(|header| header.ended())
            && self.parts.iter().all(|part| part.ended())
    }

    #[cfg(target_os = "macos")]
    fn at_loop_end(&self) -> Option<Box<dyn Fn()>> {
        // The glass of a menu still fading out is a window of AppKit.
        Some(Box::new(|| {
            if let Ok(main) = main_thread() {
                closes_release_no_window(main);
            }
        }))
    }
}
