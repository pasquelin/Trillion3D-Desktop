//! The calls of AppKit for the alerts: the request made into an alert of the system, attached to its
//! window by the boundary crate (`t3dd_metal_bridge`). Main thread only, no `unsafe`.

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSEvent, NSModalResponse};
use objc2_foundation::{NSString, ns_string};
use t3dd_metal_bridge::{AlertOpening, AlertSheet, main_thread, open_alert_sheet};
use t3dd_platform::HeaderWindow;

use super::line::{AlertsBridge, Opening, Pressed};
use crate::alert::{AlertButton, AlertLevel, AlertRequest, AlertRole};

/// The buttons of `alert` and their places, in the order AppKit is given them: the one Enter presses
/// first, as it expects, then the others as asked.
fn in_order(alert: &AlertRequest) -> Vec<(u32, &AlertButton)> {
    let enter = alert.enter_button();
    let mut buttons: Vec<_> = (0..).zip(&alert.buttons).collect();
    buttons.sort_by_key(|&(place, _)| place != enter);
    buttons
}

/// The code that names the button at `place`: ours, whatever the order.
fn code_of(place: u32) -> NSModalResponse {
    let place = NSModalResponse::try_from(place).unwrap_or(NSModalResponse::MAX);
    NSAlertFirstButtonReturn.saturating_add(place)
}

/// The button `code` names, among `count`; none for an alert taken away. The one button of the system,
/// for an alert that gives none, answers a code of its own: every one above zero is a press, those of an
/// alert taken away are not.
fn place_of(code: NSModalResponse, count: u32) -> Option<u32> {
    if count == 0 {
        return code.is_positive().then_some(0);
    }
    (0..count).find(|&place| code_of(place) == code)
}

/// The alert of the system `alert` asks, not shown.
pub(crate) fn made(alert: &AlertRequest, main: MainThreadMarker) -> Retained<NSAlert> {
    let native = NSAlert::new(main);
    native.setAlertStyle(match alert.level {
        AlertLevel::Info => NSAlertStyle::Informational,
        AlertLevel::Warning => NSAlertStyle::Warning,
        AlertLevel::Error => NSAlertStyle::Critical,
    });
    native.setMessageText(&NSString::from_str(&alert.title));
    native.setInformativeText(&NSString::from_str(&alert.message));
    let enter = alert.enter_button();
    for (place, button) in in_order(alert) {
        let shown = native.addButtonWithTitle(&NSString::from_str(&button.words));
        shown.setTag(code_of(place));
        shown.setHasDestructiveAction(button.role == AlertRole::Destructive);
        // The keys are said, never left to the words: AppKit knows « Cancel » in English alone.
        shown.setKeyEquivalent(if place == enter {
            ns_string!("\r")
        } else if button.role == AlertRole::Cancel {
            ns_string!("\u{1b}")
        } else {
            ns_string!("")
        });
    }
    native
}

/// The alerts attached to their windows.
#[derive(Debug, Default)]
pub(crate) struct AppKitAlerts {
    open: Vec<(u64, AlertSheet)>,
}

impl AlertsBridge for AppKitAlerts {
    fn open(
        &mut self,
        request: u64,
        window: &dyn HeaderWindow,
        alert: &AlertRequest,
        pressed: Pressed,
    ) -> Opening {
        let (Ok(main), Some(handle)) = (main_thread(), window.handle()) else {
            return Opening::Absent;
        };
        let count = t3dd_base::saturated_u32(alert.buttons.len());
        let ended = Box::new(move |code| {
            pressed(place_of(code, count));
        });
        match open_alert_sheet(&handle, main, made(alert, main), ended) {
            Ok(AlertOpening::Open(sheet)) => {
                self.open.push((request, sheet));
                Opening::Open
            }
            Ok(AlertOpening::Busy) => Opening::Busy,
            Ok(AlertOpening::NoWindow) | Err(_) => Opening::Absent,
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
