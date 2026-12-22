//! The header of the one window of a program that turns its loop itself, without the module
//! `window`: the same line, over the same system, as the module hands to the loop of the windows.
//! Whoever turns the loop says the moments of the window ([`HeaderLine`]) and serves the line at
//! each turn.

use core::cell::Cell;
use core::num::NonZeroU32;
use core::sync::atomic::Ordering;
use std::rc::Rc;
use std::sync::Arc;

use t3dd_base::{Nanos, RawHandle};
use t3dd_platform::{HeaderLine, HeaderMoment, HeaderWindow, HeaderWindows, WindowId};

use crate::settings::{ButtonsSettings, FullScreenSettings, HeaderSettings, Values};
use crate::shell::header::line::{BridgeMaker, ButtonsLine, Told};
use crate::state::{Shared, SystemUi, Windows};

/// Fixed (structure): the handle of the one window: the first slot, its first generation.
const SOLE_WINDOW: WindowId = WindowId::from_raw(RawHandle::new(0, NonZeroU32::MIN));

/// Fixed (structure): the slots of the windows: one.
const SOLE_SLOTS: usize = 1;

/// The header of the one window of a program that turns its loop itself, on the main thread.
pub struct SoleHeader {
    ui: SystemUi,
    line: ButtonsLine,
    /// The sends of an exit from the full screen just given up, not taken yet.
    given_up: Rc<Cell<Option<u64>>>,
}

impl core::fmt::Debug for SoleHeader {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SoleHeader")
            .field("ui", &self.ui)
            .finish_non_exhaustive()
    }
}

impl SoleHeader {
    /// The header of `window`, open now, under the settings of the module; it follows them by
    /// [`Self::follow`].
    #[cfg(target_os = "macos")]
    pub fn new(
        settings: (&ButtonsSettings, &HeaderSettings, &FullScreenSettings),
        window: &dyn HeaderWindow,
        now: Nanos,
    ) -> Self {
        Self::over(
            Box::new(crate::shell::header::appkit::boxed),
            settings,
            window,
            now,
        )
    }

    /// As [`Self::new`], over the calls to the system `make` gives.
    pub(crate) fn over(
        make: BridgeMaker,
        settings: (&ButtonsSettings, &HeaderSettings, &FullScreenSettings),
        window: &dyn HeaderWindow,
        now: Nanos,
    ) -> Self {
        let shared = Arc::new(Shared::new(SOLE_SLOTS, values_of(settings)));
        let given_up = Rc::new(Cell::new(None));
        let told = Rc::clone(&given_up);
        let mut line = ButtonsLine::new(
            Arc::clone(&shared),
            make,
            Box::new(move |_, what| {
                if let Told::ExitGivenUp(sends) = what {
                    told.set(Some(sends));
                }
            }),
        );
        line.moment(SOLE_WINDOW, HeaderMoment::Opened, window, now);
        Self {
            ui: SystemUi {
                shared,
                windows: Windows::Sole(SOLE_WINDOW),
                available: true,
            },
            line,
            given_up,
        }
    }

    /// The service of the header: its row, its parts, where its buttons are.
    pub fn ui(&self) -> &SystemUi {
        &self.ui
    }

    /// The window, as the service names it.
    pub fn window(&self) -> WindowId {
        SOLE_WINDOW
    }

    /// The line, told of the moments of the window and served at each turn of the loop.
    pub fn line(&mut self) -> &mut dyn HeaderLine {
        &mut self.line
    }

    /// Follows `settings` from the next turn on.
    pub fn follow(&self, settings: (&ButtonsSettings, &HeaderSettings, &FullScreenSettings)) {
        self.ui.shared.values.store(Arc::new(values_of(settings)));
    }

    /// The sends of an exit from the full screen just given up, told once.
    pub fn take_given_up(&self) -> Option<u64> {
        self.given_up.take()
    }

    /// Switched off: everything given back to the system, and the service given before refused from
    /// now on.
    pub fn stop(mut self, windows: &mut dyn HeaderWindows, now: Nanos) {
        self.ui.shared.stopping.store(true, Ordering::Release);
        self.line.serve(windows, now);
    }
}

/// The values the line reads.
fn values_of(
    (buttons, header, full_screen): (&ButtonsSettings, &HeaderSettings, &FullScreenSettings),
) -> Values {
    Values {
        buttons: buttons.clone(),
        header: header.clone(),
        full_screen: full_screen.clone(),
    }
}
