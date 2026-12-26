//! Alerts of the system over a real window, without the harness: they live on the main thread
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/405-fenetre-alertes-et-notifications/001-fenetre-alertes-et-notifications.md`).
//!
//! **Run only when asked**: it opens two windows, and alerts it answers itself. Leave the mouse and the
//! keyboard alone meanwhile. To run it, on a machine with a screen:
//!
//! ```text
//! T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_system_ui --test window_alert
//! ```

/// The `main` of a program of one test of a window, shared by such programs.
#[macro_use]
#[path = "../../t3dd_platform/tests/common/one_test_on_main.rs"]
mod one_test_on_main;

#[cfg(all(debug_assertions, any(target_os = "macos", windows)))]
#[path = "common/hosted.rs"]
mod hosted;

#[cfg(all(debug_assertions, windows))]
#[path = "common/powershell.rs"]
mod powershell;

/// The name of the one test of the binary.
const NAME: &str = "window_alert";

/// The alert of macOS, read and answered on the main thread.
#[cfg(all(debug_assertions, target_os = "macos"))]
mod hand {
    use std::sync::mpsc;

    use dispatch2::DispatchQueue;
    use objc2::MainThreadMarker;
    use objc2::rc::Retained;
    use objc2_app_kit::{NSApplication, NSEvent, NSEventModifierFlags, NSEventType, NSWindow};
    use objc2_foundation::{NSPoint, NSString};
    use t3dd_base::test_support::TEST_WAIT_LIMIT;

    use crate::real_window::until;

    /// Fixed (format): the keys pressed: what they type, and their place on the keyboard.
    pub(crate) const ENTER: (&str, u16) = ("\r", 36);
    pub(crate) const ESCAPE: (&str, u16) = ("\u{1b}", 53);

    /// What `act` gives on the main thread, whose loop an alert never holds.
    fn on_main<T: Send + 'static>(
        act: impl FnOnce(MainThreadMarker) -> T + Send + 'static,
    ) -> Result<T, String> {
        let (give, given) = mpsc::channel();
        DispatchQueue::main().exec_async(move || {
            if let Some(main) = MainThreadMarker::new() {
                let _heard = give.send(act(main));
            }
        });
        given
            .recv_timeout(TEST_WAIT_LIMIT)
            .map_err(|error| format!("the main thread: {error}"))
    }

    /// The alert attached to a window of the application.
    fn sheet(main: MainThreadMarker) -> Option<Retained<NSWindow>> {
        let windows = NSApplication::sharedApplication(main).windows();
        windows
            .to_vec()
            .iter()
            .find_map(|window| window.attachedSheet())
    }

    /// Presses a key in the alert on the screen, which hands it to its buttons.
    pub(crate) fn press((typed, place): (&'static str, u16)) -> Result<(), String> {
        // Only the window in front takes a key: the alert is put there, as by a click on it.
        until(
            &format!("a button of the alert takes the key {place}"),
            || {
                on_main(move |main| {
                    let Some(sheet) = sheet(main) else {
                        return false;
                    };
                    sheet.makeKeyWindow();
                    let typed = NSString::from_str(typed);
                    let event = NSEvent::keyEventWithType_location_modifierFlags_timestamp_windowNumber_context_characters_charactersIgnoringModifiers_isARepeat_keyCode(
                NSEventType::KeyDown,
                NSPoint::new(0.0, 0.0),
                NSEventModifierFlags::empty(),
                0.0,
                sheet.windowNumber(),
                None,
                &typed,
                &typed,
                false,
                place,
            );
                    event.is_some_and(|event| sheet.performKeyEquivalent(&event))
                }) == Ok(true)
            },
        )
    }

    /// Whether an alert is on the screen.
    pub(crate) fn on_screen() -> Result<bool, String> {
        on_main(|main| sheet(main).is_some())
    }
}

/// The alert of Windows, found by the title of its bar and answered by the keys of a person.
#[cfg(all(debug_assertions, windows))]
mod hand {
    use crate::powershell::powershell;

    /// Fixed (format): the keys pressed, by the numbers of Windows.
    pub(crate) const ENTER: u32 = 0x0D;
    pub(crate) const ESCAPE: u32 = 0x1B;

    /// Fixed (format): the message of a key pressed, and that of a button clicked.
    const KEY: u32 = 0x0100;
    const CLICK: u32 = 0x0111;

    /// The title of an alert: the name of this program, which chose none.
    fn title() -> Result<String, String> {
        let file = std::env::current_exe().map_err(|error| error.to_string())?;
        let name = file.file_stem().ok_or("the program has a name")?;
        Ok(name.to_string_lossy().into_owned())
    }

    /// What `question` gives, `Next` finding the window after another by its title.
    fn asked(question: &str) -> Result<String, String> {
        powershell(&format!(
            "Add-Type -Namespace Test -Name User32 -MemberDefinition '\
             [DllImport(\"user32.dll\", CharSet = CharSet.Unicode)] public static extern \
             IntPtr FindWindowEx(IntPtr parent, IntPtr after, string kind, string title); \
             [DllImport(\"user32.dll\")] \
             public static extern bool IsWindowEnabled(IntPtr window); \
             [DllImport(\"user32.dll\")] public static extern \
             bool PostMessage(IntPtr window, uint message, IntPtr button, IntPtr from);'; \
             function Next($after, $title) {{ \
             [Test.User32]::FindWindowEx(0, $after, [NullString]::Value, $title) }}; {question}"
        ))
    }

    /// Fixed (format): the numbers Windows gives to Yes and No, whatever its language.
    pub(crate) const YES: u32 = 6;
    pub(crate) const NO: u32 = 7;

    /// Hands a message to the alert on the screen: the machines of GitHub give the keys of a real
    /// keyboard to another window at times.
    fn tell(message: u32, number: u32) -> Result<(), String> {
        let said = asked(&format!(
            "[Test.User32]::PostMessage((Next 0 '{}'), {message}, {number}, 0)",
            title()?
        ))?;
        (said == "True")
            .then_some(())
            .ok_or_else(|| format!("the alert takes no message: {said}"))
    }

    /// Presses a key in the alert on the screen.
    pub(crate) fn press(key: u32) -> Result<(), String> {
        tell(KEY, key)
    }

    /// Presses the button `number` of the alert on the screen.
    pub(crate) fn click(number: u32) -> Result<(), String> {
        tell(CLICK, number)
    }

    /// Whether an alert is on the screen.
    pub(crate) fn on_screen() -> Result<bool, String> {
        Ok(asked(&format!("(Next 0 '{}') -ne 0", title()?))? == "True")
    }

    /// How many windows of the test take neither the mouse nor the keys.
    pub(crate) fn windows_held() -> Result<String, String> {
        asked(
            "$held = 0; $window = Next 0 'header'; while ($window -ne 0) { \
             if (-not [Test.User32]::IsWindowEnabled($window)) { $held += 1 }; \
             $window = Next $window 'header' }; $held",
        )
    }
}

#[cfg(all(debug_assertions, any(target_os = "macos", windows)))]
mod real_window {
    use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
    use t3dd_base::{HostKind, HostSet};
    use t3dd_module::PresentModule;
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_platform::test_support::{WINDOW_LOOP_NOT_ASKED, window_loop_tests_asked};
    use t3dd_platform::winit_backend::WinitBackend;
    use t3dd_platform::{WindowClient, WindowHeader, WindowId};
    use t3dd_system_ui::{
        AlertAnswer, AlertButton, AlertOrigin, AlertRequest, AlertRole, AlertState, SystemUi,
        system_ui,
    };

    use crate::hand::{ENTER, ESCAPE, on_screen, press};
    use crate::hosted::{Hosted, args, client, run_loop};

    static SYSTEM_UI: PresentModule = PresentModule::new(
        t3dd_system_ui::MODULE_NAME,
        &[],
        HostSet::of(&[HostKind::Game]),
        &t3dd_system_ui::MODULE,
    );

    pub(crate) fn until(what: &str, mut done: impl FnMut() -> bool) -> Result<(), String> {
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || done())
            .then_some(())
            .ok_or_else(|| what.to_owned())
    }

    fn button(words: &str, role: AlertRole) -> AlertButton {
        AlertButton {
            words: words.to_owned(),
            role,
            enter: false,
        }
    }

    /// « Supprimer / Annuler » over `parent`; for a person only where the system shows such an alert.
    fn delete(parent: WindowId) -> AlertRequest {
        AlertRequest {
            parent: Some(parent),
            title: "Supprimer le niveau ?".to_owned(),
            message: "The test of the alerts answers by itself.".to_owned(),
            buttons: vec![
                button("Supprimer", AlertRole::Destructive),
                button("Annuler", AlertRole::Cancel),
            ],
            person_only: cfg!(target_os = "macos"),
            ..AlertRequest::default()
        }
    }

    /// Asks `alert` and waits until the system shows it.
    fn shown(ui: &SystemUi, alert: AlertRequest) -> Result<u64, String> {
        let request = ui.open_alert(alert).map_err(|error| format!("{error:?}"))?;
        until("the alert shows", || {
            ui.alert(request) == Some(AlertState::Open)
        })?;
        Ok(request)
    }

    /// Checks that `request` is answered by `button`, given by `origin`, and leaves the screen.
    fn check(
        ui: &SystemUi,
        what: &str,
        request: u64,
        (button, origin): (u32, AlertOrigin),
    ) -> Result<(), String> {
        let answer = || ui.alert(request).and_then(AlertState::answer);
        until(&format!("{what}: an answer"), || answer().is_some())?;
        if answer() != Some(AlertAnswer { button, origin }) {
            return Err(format!("{what}: {:?}", answer()));
        }
        until("the alert leaves the screen", || on_screen() == Ok(false))?;
        #[cfg(windows)]
        until(&format!("{what}: the window is given back"), || {
            crate::hand::windows_held().as_deref() == Ok("0")
        })?;
        eprintln!("{what}: button {button}, {}", origin.name());
        Ok(())
    }

    fn drive(client: WindowClient) -> Result<(), String> {
        let mut hosted = Hosted::new(&SYSTEM_UI, client.clone(), &[]);
        let ui = system_ui(&hosted.world).ok_or("the module runs")?;
        let window = hosted.window(WindowHeader::System);

        // Enter keeps the work; the loop opens another window and answers for it meanwhile, which a
        // box that holds the main thread would not let it do.
        let request = shown(&ui, delete(window))?;
        // Windows serves the alerts, not the headers yet: it answers by a refusal, as soon.
        let served = cfg!(target_os = "macos");
        let other = hosted.window(if served {
            WindowHeader::Own
        } else {
            WindowHeader::System
        });
        let row = ",\"top_pt\":8.0,\"height_pt\":24.0,\"left_pt\":12.0";
        let placed = hosted.call("system_ui.buttons.set", &args(other, row));
        if placed.contains("\"failed\"") == served {
            return Err(format!("the buttons of the other window: {placed}"));
        }
        if ui.alert(request) != Some(AlertState::Open) {
            return Err("the alert did not stay open".to_owned());
        }
        press(ENTER)?;
        check(&ui, "Enter", request, (1, AlertOrigin::Person))?;

        // Escape gives up where Enter does something else: a button of AppKit has one key.
        let mut save = delete(window);
        save.buttons[0].role = AlertRole::Action;
        save.buttons[0].enter = true;
        let request = shown(&ui, save)?;
        press(ESCAPE)?;
        check(&ui, "Escape", request, (1, AlertOrigin::Person))?;

        // The button of the system alone, in its language.
        let told = AlertRequest {
            parent: Some(window),
            title: "The import is done".to_owned(),
            ..AlertRequest::default()
        };
        let request = shown(&ui, told)?;
        press(ENTER)?;
        check(&ui, "OK", request, (0, AlertOrigin::Person))?;

        let request = shown(&ui, delete(window))?;
        hosted.call(
            "system_ui.alert.destroy",
            &format!("{{\"request\":\"{request}\"}}"),
        );
        check(
            &ui,
            "a command closes it",
            request,
            (1, AlertOrigin::Command),
        )?;

        #[cfg(windows)]
        windows_alone(&mut hosted, &ui, window)?;

        for closing in [window, other] {
            let request = shown(&ui, delete(closing))?;
            client
                .request_destroy(closing)
                .map_err(|error| format!("{error:?}"))?;
            let ended = (1, AlertOrigin::System);
            check(&ui, "its window closes", request, ended)?;
            until("the window closes", || client.window(closing).is_err())?;
        }
        eprintln!("{}", hosted.call("system_ui.status", "{}"));
        Ok(())
    }

    /// Fixed (test): how many alerts are closed at the very moment they open.
    #[cfg(windows)]
    const CLOSED_AT_ONCE: u32 = 20;

    /// The buttons of the system, wherever the request puts the one that gives up; those of an alert for
    /// a person alone would not say enough; and an alert closed as it opens.
    #[cfg(windows)]
    fn windows_alone(hosted: &mut Hosted, ui: &SystemUi, window: WindowId) -> Result<(), String> {
        let save = || AlertRequest {
            parent: Some(window),
            title: "Save the level?".to_owned(),
            buttons: vec![
                button("Cancel", AlertRole::Cancel),
                button("Save", AlertRole::Action),
                button("Do not save", AlertRole::Destructive),
            ],
            ..AlertRequest::default()
        };
        let request = shown(ui, save())?;
        press(ENTER)?;
        check(ui, "Cancel, by Enter", request, (0, AlertOrigin::Person))?;
        for (what, number, place) in [("Yes", crate::hand::YES, 1), ("No", crate::hand::NO, 2)] {
            let request = shown(ui, save())?;
            crate::hand::click(number)?;
            check(ui, what, request, (place, AlertOrigin::Person))?;
        }

        let alone = AlertRequest {
            person_only: true,
            ..save()
        };
        let request = ui.open_alert(alone).map_err(|error| format!("{error:?}"))?;
        if ui.alert(request) != Some(AlertState::Absent) {
            return Err(format!("for a person alone: {:?}", ui.alert(request)));
        }
        ui.close_alert(request)
            .map_err(|error| format!("{error:?}"))?;

        for _ in 0..CLOSED_AT_ONCE {
            let request = shown(ui, save())?;
            hosted.call(
                "system_ui.alert.destroy",
                &format!("{{\"request\":\"{request}\"}}"),
            );
        }
        // One of a single button, whose closing Windows may answer by that button.
        for _ in 0..CLOSED_AT_ONCE / 4 {
            let told = AlertRequest {
                buttons: Vec::new(),
                ..save()
            };
            let request = shown(ui, told)?;
            hosted.call(
                "system_ui.alert.destroy",
                &format!("{{\"request\":\"{request}\"}}"),
            );
            check(ui, "one button", request, (0, AlertOrigin::Command))?;
        }
        // The one that closes gives the window back: were the next one open already, it would lose it.
        let request = shown(ui, save())?;
        until("the last alert shows", || on_screen() == Ok(true))?;
        let held = crate::hand::windows_held()?;
        if held != "1" {
            return Err(format!("under the alert, {held} windows are held"));
        }
        press(ESCAPE)?;
        check(ui, "the last one", request, (0, AlertOrigin::Person))
    }

    pub(crate) fn run() -> Ran {
        if !window_loop_tests_asked() {
            return Ok(Some(WINDOW_LOOP_NOT_ASKED));
        }
        let backend = WinitBackend::new()
            .map_err(|refused| format!("the loop of winit is refused: {refused}"))?;
        let client = client();
        let driven = client.clone();
        // `Hosted` asks the loop to leave as it drops, a panic included.
        let driver = std::thread::spawn(move || drive(driven));
        run_loop(&client, Box::new(backend));
        driver
            .join()
            .unwrap_or_else(|_| Err("the driver panicked".to_owned()))
            .map(|()| None)
    }
}

one_test_on_main!(
    NAME,
    all(debug_assertions, any(target_os = "macos", windows)),
    real_window::run
);
