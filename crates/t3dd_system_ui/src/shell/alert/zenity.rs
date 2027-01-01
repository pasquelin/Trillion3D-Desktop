//! The alerts of Linux shown by the program `zenity`, when the person chose it
//! (`system_ui.os_dialog.linux_alert`), never one for a person alone: a program of the person that takes its
//! name would answer for them. Where the program is not here, the alert is left to the interface.

use std::ffi::OsString;
use std::sync::Arc;

use t3dd_module::ModuleOpener;
use t3dd_platform::HeaderWindow;

use super::fitting;
use crate::alert::{AlertLevel, AlertRequest, AlertShared, AlertState, given_to_program};
use crate::asked::AnswerOrigin;
use crate::settings::OsDialogSettings;
use crate::shell::file_dialog::desktop::{OpenBoxes, zenity};
use crate::shell::sheet::{Chosen, Opening, SheetsBridge};
use crate::state::Shared;

/// Fixed (format): the name of the thread of an alert, in the list of the threads, before its number.
const THREAD_NAME: &str = "system_ui.alert";

/// Wakes the loop, from any thread.
type Wake = Arc<dyn Fn() + Send + Sync>;

/// Leaves the alert to the interface as it goes, and wakes the loop, which may rest: the program reads it
/// at a turn. Nothing once the alert is answered.
struct LeftToInterface(Arc<AlertShared>, u64, Wake);

impl Drop for LeftToInterface {
    fn drop(&mut self) {
        if self.0.say(self.1, AlertState::Absent) {
            (self.2)();
        }
    }
}

/// The alerts of the program, on the main thread.
pub(crate) struct ZenityAlerts {
    shared: Arc<Shared>,
    /// The alerts asked, where one the program did not show is left to the interface.
    asked: Arc<AlertShared>,
    wake: Wake,
    open: OpenBoxes,
}

impl ZenityAlerts {
    pub(crate) fn new(
        shared: Arc<Shared>,
        asked: Arc<AlertShared>,
        wake: Wake,
        opener: ModuleOpener,
    ) -> Self {
        Self {
            shared,
            asked,
            wake,
            open: OpenBoxes::new(opener),
        }
    }
}

impl SheetsBridge<AlertRequest> for ZenityAlerts {
    fn open(
        &mut self,
        request: u64,
        window: &dyn HeaderWindow,
        asked: &AlertRequest,
        chosen: Chosen<AlertRequest>,
    ) -> Opening {
        let values = self.shared.values.load();
        // The person may have changed their choice since it was asked.
        let allowed = given_to_program(values.os_dialog.linux_alert, asked.person_only);
        let Some(hold) = window.keep_alive().filter(|_| allowed) else {
            return Opening::Absent;
        };
        let (alert, rules) = (asked.clone(), values.os_dialog.clone());
        let left = LeftToInterface(Arc::clone(&self.asked), request, Arc::clone(&self.wake));
        self.open.starts(THREAD_NAME, request, move |closing| {
            let _left = left;
            let window = zenity::x11_window(&hold);
            let Some(program) = zenity::run(arguments(&alert, &rules, window)) else {
                return;
            };
            let ended = zenity::waited(program, closing);
            // The window may close once its alert is answered.
            drop(hold);
            if let Some(button) = ended.and_then(|(said, code)| pressed(&alert, &said, code)) {
                chosen(Some(button), AnswerOrigin::Person);
            }
        })
    }

    fn close(&mut self, request: u64) {
        self.open.close(request);
    }

    /// An alert for a person alone never comes here: none waits for the mouse.
    fn mouse_held(&self) -> bool {
        false
    }
}

/// `words` as the program shows them on a button: a sign `_` alone would mark the letter after it.
fn on_button(words: &str) -> String {
    words.replace('_', "__")
}

/// What the program is asked for `alert`, over the window `window` of X11. Its own button is the one Enter
/// presses; the others follow.
fn arguments(alert: &AlertRequest, rules: &OsDialogSettings, window: Option<u64>) -> Vec<OsString> {
    let level = match alert.level {
        AlertLevel::Info => "--info",
        AlertLevel::Warning => "--warning",
        AlertLevel::Error => "--error",
    };
    let mut asked: Vec<OsString> = vec![level.into(), "--no-markup".into()];
    asked.extend(zenity::over(window));
    asked.push(format!("--title={}", alert.title).into());
    // Without markup, the program shows the words as they are, a sign `\` comprised.
    let words = format!("{}\n\n{}", alert.title, alert.message);
    let words = fitting(&words, rules.text_lines_most, rules.text_signs_most);
    asked.push(format!("--text={words}").into());
    let enter = alert.enter_button();
    for (place, button) in (0..).zip(&alert.buttons) {
        let part = if place == enter {
            "--ok-label"
        } else {
            "--extra-button"
        };
        asked.push(format!("{part}={}", on_button(&button.words)).into());
    }
    asked
}

/// The button pressed as the program ends with the number `code`, having written `said`; none when it
/// showed nothing. A box closed, or words two buttons have, give the button that loses nothing.
fn pressed(alert: &AlertRequest, said: &[u8], code: Option<i32>) -> Option<u32> {
    let said = said.strip_suffix(b"\n").unwrap_or(said);
    match code? {
        0 if said.is_empty() => return Some(alert.enter_button()),
        // Pressed, a button more is written, whatever the number.
        _ if !said.is_empty() => {}
        zenity::CLOSED => return Some(alert.safe_button()),
        _ => return None,
    }
    let mut named = (0..)
        .zip(&alert.buttons)
        .filter(|(place, button)| {
            *place != alert.enter_button() && on_button(&button.words).as_bytes() == said
        })
        .map(|(place, _)| place);
    match (named.next(), named.next()) {
        (Some(place), None) => Some(place),
        _ => Some(alert.safe_button()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::alert::AlertRole;
    use crate::alert::tests::{button, delete, rooms, shared};

    /// Fixed (test): what the program ends with as another button is pressed, and as it fails.
    const OTHER: Option<i32> = Some(1);

    /// An alert the program did not show is the interface's, which rests: the loop is woken, once. Fault
    /// posed: no wake → red.
    #[test]
    fn an_alert_left_to_the_interface_wakes_the_loop() -> Result<(), t3dd_base::EngineError> {
        use core::sync::atomic::{AtomicU32, Ordering};
        let (alerts, _heard) = shared();
        let request = alerts.ask(None, delete(false), AlertState::Asked, &rooms())?;
        let woken = Arc::new(AtomicU32::new(0));
        let left = || {
            let woken = Arc::clone(&woken);
            let wake = Arc::new(move || {
                woken.fetch_add(1, Ordering::Relaxed);
            });
            LeftToInterface(Arc::clone(&alerts), request, wake)
        };
        drop(left());
        assert_eq!(woken.load(Ordering::Relaxed), 1);
        assert_eq!(
            alerts.view(request).map(|view| view.state),
            Some(AlertState::Absent)
        );
        assert!(alerts.answer(request, Some(1), AnswerOrigin::Person));
        drop(left());
        assert_eq!(
            woken.load(Ordering::Relaxed),
            1,
            "answered: nothing to read"
        );
        Ok(())
    }

    /// Enter presses the button of the program itself, never one that loses work; each other one is named by
    /// its words, and what names none loses nothing.
    #[test]
    fn each_button_of_the_program_is_one_of_the_alert() {
        let mut alert = AlertRequest {
            title: r"C:\new".to_owned(),
            buttons: vec![
                button("Leave", AlertRole::Destructive),
                button("Save_all", AlertRole::Action),
                button("Stay", AlertRole::Cancel),
            ],
            ..AlertRequest::default()
        };
        let asked = arguments(&alert, &OsDialogSettings::default(), Some(7));
        let wanted = [
            "--info",
            "--no-markup",
            "--modal",
            "--attach=7",
            r"--title=C:\new",
            r"--text=C:\new",
            "--extra-button=Leave",
            "--extra-button=Save__all",
            "--ok-label=Stay",
        ];
        assert_eq!(asked, wanted);
        for (said, code, pressed_one) in [
            ("", Some(0), Some(2)),
            ("Leave\n", OTHER, Some(0)),
            ("Save__all\n", OTHER, Some(1)),
            ("", Some(zenity::CLOSED), Some(2)),
            ("Other\n", OTHER, Some(2)),
            ("", OTHER, None),
            ("", None, None),
        ] {
            assert_eq!(
                pressed(&alert, said.as_bytes(), code),
                pressed_one,
                "{said}"
            );
        }
        // Two buttons of the same words: which one was pressed is not known.
        alert.buttons[1].words = "Leave".to_owned();
        assert_eq!(pressed(&alert, b"Leave\n", OTHER), Some(2));
    }
}
