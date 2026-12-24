//! The one line the module hands the loop of the windows: the headers first, then the alerts.

use t3dd_base::Nanos;
use t3dd_math::PAIR_PARTS;
use t3dd_platform::{HeaderLine, HeaderMoment, HeaderPress, HeaderWindow, HeaderWindows, WindowId};

use super::alert::line::AlertsLine;
use super::header::line::ButtonsLine;

/// The line of the module `system_ui`.
pub(crate) struct SystemLine {
    pub(crate) header: ButtonsLine,
    pub(crate) alerts: AlertsLine,
}

impl HeaderLine for SystemLine {
    fn moment(
        &mut self,
        id: WindowId,
        moment: HeaderMoment,
        window: &dyn HeaderWindow,
        now: Nanos,
    ) {
        if moment == HeaderMoment::Closing {
            self.alerts.closing(id);
        }
        self.header.moment(id, moment, window, now);
    }

    fn pointer(
        &mut self,
        id: WindowId,
        at_px: Option<[f64; PAIR_PARTS]>,
        window: &dyn HeaderWindow,
    ) {
        self.header.pointer(id, at_px, window);
    }

    fn pressed(&mut self, id: WindowId, window: &dyn HeaderWindow) -> HeaderPress {
        self.header.pressed(id, window)
    }

    fn leave_full_screen(&mut self, id: WindowId, window: &dyn HeaderWindow, now: Nanos) -> bool {
        self.header.leave_full_screen(id, window, now)
    }

    fn serve(&mut self, windows: &mut dyn HeaderWindows, now: Nanos) {
        self.header.serve(windows, now);
        self.alerts.serve(windows, now);
    }

    fn due(&self) -> Option<Nanos> {
        [self.header.due(), self.alerts.due()]
            .into_iter()
            .flatten()
            .min()
    }

    fn ended(&self) -> bool {
        self.header.ended() && self.alerts.ended()
    }
}
