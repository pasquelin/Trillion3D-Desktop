//! An alert made of its request by AppKit, and its end read. Main thread only, no `unsafe`.

use objc2::MainThreadMarker;
use objc2::rc::Retained;
use objc2_app_kit::{NSAlert, NSAlertFirstButtonReturn, NSAlertStyle, NSModalResponse};
use objc2_foundation::{NSString, ns_string};
use t3dd_metal_bridge::{SheetEnded, SystemBox};

use crate::alert::{AlertButton, AlertLevel, AlertRequest, AlertRole};
use crate::asked::AnswerOrigin;
use crate::shell::appkit::AppKitBox;
use crate::shell::sheet::Chosen;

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
/// for an alert that gives none, answers zero (read on macOS 2026-12-24), and an alert taken away a code
/// below zero.
fn place_of(code: NSModalResponse, count: u32) -> Option<u32> {
    if count == 0 {
        return (!code.is_negative()).then_some(0);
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

impl AppKitBox for AlertRequest {
    fn made_for(&self, main: MainThreadMarker, chosen: Chosen<Self>) -> (SystemBox, SheetEnded) {
        let count = t3dd_base::saturated_u32(self.buttons.len());
        let ended = Box::new(move |code| match place_of(code, count) {
            Some(place) => chosen(Some(place), AnswerOrigin::Person),
            None => chosen(None, AnswerOrigin::System),
        });
        (SystemBox::Alert(made(self, main)), ended)
    }
}
