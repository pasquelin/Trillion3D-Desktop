//! What follows the alerts asked, at each turn of the main thread: one alert at a time attached to a
//! window, the others after it, those answered or left without a window taken away.
//!
//! At rest a turn reads one flag: no call to the system, no allocation, no wake asked. An alert open
//! never holds the main thread.

use core::time::Duration;
use std::sync::Arc;

use t3dd_base::Nanos;
use t3dd_platform::{HeaderWindow, HeaderWindows, WindowId};

use crate::alert::{AlertOrigin, AlertRequest, AlertShared, AlertState};
use crate::shell::SystemPart;
use crate::state::Shared;

/// What became of an alert to show.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Opening {
    /// It shows.
    Open,
    /// Another sheet is on the window.
    Busy,
    /// The system does not show it.
    Absent,
}

/// What receives the place of the button a person pressed; none when the alert left the screen without
/// one.
pub(crate) type Pressed = Box<dyn Fn(Option<u32>)>;

/// The calls to the system for the alerts, on the main thread.
pub(crate) trait AlertsBridge {
    /// Shows `alert` over `window` and returns at once; `pressed` receives the button, at a later turn.
    fn open(
        &mut self,
        request: u64,
        window: &dyn HeaderWindow,
        alert: &AlertRequest,
        pressed: Pressed,
    ) -> Opening;
    /// Takes the alert of `request` off the screen if it is still there, and lets it go.
    fn close(&mut self, request: u64);
    /// Whether a button of the mouse is held down now.
    fn mouse_held(&self) -> bool;
}

/// The alerts of the main thread.
pub(crate) struct AlertsLine {
    alerts: Arc<AlertShared>,
    shared: Arc<Shared>,
    bridge: Box<dyn AlertsBridge>,
    /// The alerts the system shows, and their windows.
    open: Vec<(u64, WindowId)>,
    /// When an alert that could not show yet is tried again.
    again: Option<Nanos>,
    ended: bool,
}

impl AlertsLine {
    pub(crate) fn new(
        alerts: Arc<AlertShared>,
        shared: Arc<Shared>,
        bridge: Box<dyn AlertsBridge>,
    ) -> Self {
        Self {
            alerts,
            shared,
            bridge,
            open: Vec::new(),
            again: None,
            ended: false,
        }
    }

    /// Shows the first alert that waits over each window that has none.
    fn open_next(&mut self, windows: &mut dyn HeaderWindows, now: Nanos) {
        let mut taken: Vec<WindowId> = self.open.iter().map(|&(_, window)| window).collect();
        for asked in self.alerts.pending() {
            let Some(id) = asked.parent.filter(|id| !taken.contains(id)) else {
                continue;
            };
            if asked.state != AlertState::Asked {
                continue;
            }
            let Some(window) = windows.window(id) else {
                self.alerts.answer(asked.request, None, AlertOrigin::System);
                continue;
            };
            // A press begun before the alert shows must not end on one of its buttons.
            let opening = if asked.alert.person_only && self.bridge.mouse_held() {
                Opening::Busy
            } else {
                let (alerts, request) = (Arc::clone(&self.alerts), asked.request);
                let pressed = Box::new(move |button: Option<u32>| {
                    // An alert never waits for an answer that cannot come any more.
                    let origin = button.map_or(AlertOrigin::System, |_| AlertOrigin::Person);
                    alerts.answer(request, button, origin);
                });
                self.bridge.open(request, window, &asked.alert, pressed)
            };
            match opening {
                Opening::Open => {
                    taken.push(id);
                    self.open.push((asked.request, id));
                    // Closed by a command meanwhile: the answer asks another turn, which takes it away.
                    self.alerts.say(asked.request, AlertState::Open);
                }
                Opening::Busy => {
                    taken.push(id);
                    let every = self.shared.values.load().os_dialog.look_every_ms;
                    let every = Duration::from_millis(every).as_nanos();
                    let every = u64::try_from(every).unwrap_or(u64::MAX);
                    self.again = Some(Nanos(now.0.saturating_add(every)));
                }
                Opening::Absent => {
                    self.alerts.say(asked.request, AlertState::Absent);
                }
            }
        }
    }
}

impl SystemPart for AlertsLine {
    /// Allocates nothing while nothing changed.
    fn serve(&mut self, windows: &mut dyn HeaderWindows, now: Nanos) {
        if self.alerts.ended() {
            for (request, _) in self.open.drain(..) {
                self.bridge.close(request);
            }
            self.ended = true;
            return;
        }
        let changed = self.alerts.take_changed();
        if !changed && self.open.is_empty() && self.again.is_none() {
            return;
        }
        let (alerts, bridge) = (&self.alerts, &mut self.bridge);
        let mut closed = false;
        self.open.retain(|&(request, window)| {
            if windows.window(window).is_none() {
                alerts.answer(request, None, AlertOrigin::System);
            }
            let stays = alerts.waits(request);
            if !stays {
                bridge.close(request);
                closed = true;
            }
            stays
        });
        if changed || closed || self.again.is_some_and(|again| again <= now) {
            self.again = None;
            self.open_next(windows, now);
        }
    }

    fn closing(&mut self, window: WindowId) {
        let (alerts, bridge) = (&self.alerts, &mut self.bridge);
        self.open.retain(|&(request, of)| {
            if of == window {
                alerts.answer(request, None, AlertOrigin::System);
                bridge.close(request);
            }
            of != window
        });
    }

    fn due(&self) -> Option<Nanos> {
        self.again
    }

    fn ended(&self) -> bool {
        self.ended
    }
}
