//! The alerts of the system, made and read back through AppKit on the main thread, without the
//! harness: no window, no alert shown
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/405-fenetre-alertes-et-notifications/001-fenetre-alertes-et-notifications.md`).

/// The `main` of a program of one test on the main thread.
#[macro_use]
#[path = "../../t3dd_platform/tests/common/one_test_on_main.rs"]
mod one_test_on_main;

/// The name of the one test of the binary.
const NAME: &str = "system_alerts";

#[cfg(all(debug_assertions, target_os = "macos"))]
mod apple {
    use objc2_app_kit::{NSAlert, NSAlertStyle};
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_system_ui::alert_test_support::unshown_alert;
    use t3dd_system_ui::{AlertButton, AlertLevel, AlertRequest, AlertRole};

    /// A button as AppKit has it: its words, its key, the code of its press, whether it loses work.
    type Seen = (String, String, isize, bool);

    fn seen(alert: &NSAlert) -> Vec<Seen> {
        alert
            .buttons()
            .to_vec()
            .iter()
            .map(|button| {
                (
                    button.title().to_string(),
                    button.keyEquivalent().to_string(),
                    button.tag(),
                    button.hasDestructiveAction(),
                )
            })
            .collect()
    }

    fn button(words: &str, role: AlertRole, enter: bool) -> AlertButton {
        AlertButton {
            words: words.to_owned(),
            role,
            enter,
        }
    }

    /// Checks the buttons AppKit has for `buttons`: `wanted`, in its order.
    fn check(
        buttons: Vec<AlertButton>,
        wanted: &[(&str, &str, isize, bool)],
    ) -> Result<(), String> {
        let request = AlertRequest {
            level: AlertLevel::Warning,
            title: "Delete « level »?".to_owned(),
            message: "It cannot be undone.".to_owned(),
            buttons,
            ..AlertRequest::default()
        };
        let alert = unshown_alert(&request).ok_or("off the main thread")?;
        let shown = seen(&alert);
        let right = shown
            .iter()
            .map(|(words, key, code, loses)| (words.as_str(), key.as_str(), *code, *loses))
            .eq(wanted.iter().copied());
        if !right {
            return Err(format!("{shown:?} instead of {wanted:?}"));
        }
        if alert.messageText().to_string() != request.title
            || alert.informativeText().to_string() != request.message
            || alert.alertStyle() != NSAlertStyle::Warning
        {
            return Err("the words or the level of the alert".to_owned());
        }
        Ok(())
    }

    pub(crate) fn run() -> Ran {
        use AlertRole::{Action, Cancel, Destructive};
        // Enter goes to the button that loses nothing, though asked last; the code names its place.
        check(
            vec![
                button("Supprimer", Destructive, false),
                button("Annuler", Cancel, false),
            ],
            &[
                ("Annuler", "\r", 1001, false),
                ("Supprimer", "", 1000, true),
            ],
        )?;
        // Escape gives up, in every language.
        check(
            vec![
                button("Enregistrer", Action, true),
                button("Ne pas enregistrer", Destructive, false),
                button("Annuler", Cancel, false),
            ],
            &[
                ("Enregistrer", "\r", 1000, false),
                ("Ne pas enregistrer", "", 1001, true),
                ("Annuler", "\u{1b}", 1002, false),
            ],
        )?;
        Ok(None)
    }
}

one_test_on_main!(NAME, all(debug_assertions, target_os = "macos"), apple::run);
