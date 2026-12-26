//! The one line the module hands the loop of the windows: the headers first, then the other
//! parts.

use t3dd_base::Nanos;
use t3dd_math::PAIR_PARTS;
#[cfg(target_os = "macos")]
use t3dd_metal_bridge::{closes_release_no_window, main_thread};
use t3dd_platform::{
    CursorIcon, HeaderLine, HeaderMoment, HeaderPress, HeaderWindow, HeaderWindows, PlatformEvent,
    WindowError, WindowId,
};

use super::SystemPart;

/// The line of the module `system_ui`.
pub(crate) struct SystemLine {
    /// The headers: their buttons are the system's, or the interface draws them.
    pub(crate) header: Box<dyn HeaderLine>,
    /// The others, in the order they are served.
    pub(crate) parts: Vec<Box<dyn SystemPart>>,
    /// The pointer as last said, in pixels of the window it is over: the loop says it again before a
    /// press, when the window moved under it.
    pub(crate) pointer_px: Option<[f64; PAIR_PARTS]>,
}

impl SystemLine {
    /// The parts told that the header took `press`, which no event tells; then what the loop does of it:
    /// nothing more once a part opens the menu it asks.
    fn left_to_loop(
        &mut self,
        id: WindowId,
        press: HeaderPress,
        second_click_px: Option<[f64; PAIR_PARTS]>,
    ) -> HeaderPress {
        if press != HeaderPress::Passed {
            for part in &mut self.parts {
                part.pressed(id);
            }
        }
        let opens = press == HeaderPress::WindowMenu
            && self
                .parts
                .iter_mut()
                .any(|part| part.window_menu(id, second_click_px));
        if opens { HeaderPress::Taken } else { press }
    }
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
                part.closing(id, window);
            }
        }
        self.header.moment(id, moment, window, now);
    }

    fn placed(&mut self, id: WindowId, position_px: [i32; PAIR_PARTS]) {
        self.header.placed(id, position_px);
    }

    fn draws_buttons(&self) -> bool {
        self.header.draws_buttons()
    }

    fn pointer(
        &mut self,
        id: WindowId,
        at_px: Option<[f64; PAIR_PARTS]>,
        window: &dyn HeaderWindow,
    ) {
        self.pointer_px = at_px;
        self.header.pointer(id, at_px, window);
    }

    fn pressed(&mut self, id: WindowId, window: &dyn HeaderWindow) -> HeaderPress {
        let press = self.header.pressed(id, window);
        self.left_to_loop(id, press, None)
    }

    fn released(&mut self, id: WindowId, window: &dyn HeaderWindow) -> HeaderPress {
        self.header.released(id, window)
    }

    fn second_pressed(&mut self, id: WindowId, window: &dyn HeaderWindow) -> HeaderPress {
        let press = self.header.second_pressed(id, window);
        self.left_to_loop(id, press, self.pointer_px)
    }

    fn cursor(&self, id: WindowId) -> Option<CursorIcon> {
        self.header.cursor(id)
    }

    fn refused(&mut self, id: WindowId, asked: HeaderPress, refusal: &WindowError) {
        self.header.refused(id, asked, refusal);
    }

    fn leave_full_screen(&mut self, id: WindowId, window: &dyn HeaderWindow, now: Nanos) -> bool {
        self.header.leave_full_screen(id, window, now)
    }

    fn show_raised(&mut self, _id: WindowId, window: &dyn HeaderWindow) -> bool {
        self.parts.iter_mut().any(|part| part.show_raised(window))
    }

    fn serve(&mut self, windows: &mut dyn HeaderWindows, now: Nanos) {
        self.header.serve(windows, now);
        for part in &mut self.parts {
            part.serve(windows, now);
        }
    }

    fn due(&self) -> Option<Nanos> {
        let parts = self.parts.iter().filter_map(|part| part.due());
        parts.chain(self.header.due()).min()
    }

    fn ended(&self) -> bool {
        self.header.ended() && self.parts.iter().all(|part| part.ended())
    }

    #[cfg(not(target_os = "macos"))]
    fn at_loop_end(&self) -> Option<Box<dyn Fn()>> {
        self.header.at_loop_end()
    }

    #[cfg(target_os = "macos")]
    fn at_loop_end(&self) -> Option<Box<dyn Fn()>> {
        let header = self.header.at_loop_end();
        Some(Box::new(move || {
            if let Some(call) = &header {
                call();
            }
            // The glass of a menu still fading out is a window of AppKit.
            if let Ok(main) = main_thread() {
                closes_release_no_window(main);
            }
        }))
    }
}
