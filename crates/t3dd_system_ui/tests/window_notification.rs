//! The notifications of Windows, handed to the system by the module and read back in its centre, without
//! the harness: the loop of the windows lives on the main thread
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/405-fenetre-alertes-et-notifications/001-fenetre-alertes-et-notifications.md`).
//!
//! **Run only when asked**: it shows three notifications, and takes them away. To run it, on a Windows
//! with a screen:
//!
//! ```text
//! T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_system_ui --test window_notification
//! ```

/// The `main` of a program of one test of a window, shared by such programs.
#[macro_use]
#[path = "../../t3dd_platform/tests/common/one_test_on_main.rs"]
mod one_test_on_main;

#[cfg(all(debug_assertions, windows))]
#[path = "common/hosted.rs"]
mod hosted;

#[cfg(all(debug_assertions, windows))]
#[path = "common/powershell.rs"]
mod powershell;

/// The name of the one test of the binary.
const NAME: &str = "window_notification";

#[cfg(all(debug_assertions, windows))]
mod real_centre {
    use std::time::{Duration, Instant};

    use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
    use t3dd_base::{HostKind, HostSet};
    use t3dd_module::PresentModule;
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_platform::test_support::{WINDOW_LOOP_NOT_ASKED, window_loop_tests_asked};
    use t3dd_platform::winit_backend::WinitBackend;
    use t3dd_platform::{WindowClient, WindowHeader};
    use t3dd_system_ui::{
        AnswerOrigin, NotificationAnswer, NotificationEnd, NotificationRequest, NotificationState,
        SystemUi, system_ui,
    };

    use crate::hosted::{Hosted, args, client, run_loop};
    use crate::powershell::powershell;

    /// How long the loop takes at most to leave once asked: far above the turn it needs, far below the
    /// minutes of a loop that waits for a message.
    const LEAVES_WITHIN: Duration = Duration::from_secs(20);

    static SYSTEM_UI: PresentModule = PresentModule::new(
        t3dd_system_ui::MODULE_NAME,
        &[],
        HostSet::of(&[HostKind::Game]),
        &t3dd_system_ui::MODULE,
    );

    /// The name of this program, which its identity ends with and its notifications show.
    fn program() -> Result<String, String> {
        let file = std::env::current_exe().map_err(|error| error.to_string())?;
        let name = file.file_stem().ok_or("the program has a name")?;
        Ok(name.to_string_lossy().into_owned())
    }

    /// Where Windows keeps the entry of `program`, under the registry of the person.
    fn entry(program: &str) -> String {
        format!(r"Software\Classes\AppUserModelId\Trillion3D.{program}")
    }

    /// The titles of the notifications of `program` in the centre of Windows, the newest first.
    fn in_the_centre(program: &str) -> Result<String, String> {
        powershell(&format!(
            "$centre = [Windows.UI.Notifications.ToastNotificationManager, \
             Windows.UI.Notifications, ContentType = WindowsRuntime]; \
             ($centre::History.GetHistory('Trillion3D.{program}') | ForEach-Object {{ \
             $_.Content.GetElementsByTagName('text').Item(0).InnerText }}) -join ','"
        ))
    }

    fn notify(ui: &SystemUi, title: &str, replaces: Option<u64>) -> Result<u64, String> {
        let notification = NotificationRequest {
            title: title.to_owned(),
            // Longer than Windows takes, each sign written in five: what it is handed is cut.
            body: "&".repeat(8000),
            action: Some("Show".to_owned()),
            replaces,
            ..NotificationRequest::default()
        };
        let request = match ui.notify(notification) {
            Ok(NotificationAnswer::Asked(request)) => request,
            other => return Err(format!("{title}: {other:?}")),
        };
        match ended(ui, request) {
            Some(NotificationState::Shown) => Ok(request),
            other => Err(format!("{title}: {other:?}")),
        }
    }

    /// The state of `request` once Windows answered.
    fn ended(ui: &SystemUi, request: u64) -> Option<NotificationState> {
        let state = || ui.notification(request);
        let over = |state| {
            !matches!(
                state,
                Some(NotificationState::Asked | NotificationState::Allowed)
            )
        };
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || over(state()));
        state()
    }

    /// Notifies while Windows does not let the program be registered: the notification is refused, and the
    /// next one registers it.
    fn refused_once(ui: &SystemUi, program: &str) -> Result<(), String> {
        /// The right to write the entry of a program, refused until the drop: a failure gives it back too.
        struct Denied<'a>(&'a str);
        impl Drop for Denied<'_> {
            fn drop(&mut self) {
                if let Err(error) = denial(self.0, "RemoveAccessRule") {
                    eprintln!("the registry is not given back: {error}");
                }
            }
        }
        fn denial(program: &str, change: &str) -> Result<String, String> {
            let entry = entry(program);
            powershell(&format!(
                "$ErrorActionPreference = 'Stop'; \
                 $at = 'HKCU:\\{entry}'; \
                 if (-not (Test-Path $at)) {{ [void](New-Item $at -Force) }}; \
                 $key = [Microsoft.Win32.Registry]::CurrentUser.OpenSubKey(\
                 '{entry}', 'ReadWriteSubTree', \
                 'ReadPermissions, ChangePermissions'); \
                 $me = [System.Security.Principal.WindowsIdentity]::GetCurrent().User; \
                 $rule = New-Object System.Security.AccessControl.RegistryAccessRule(\
                 $me, 'SetValue', 'Deny'); \
                 $rights = $key.GetAccessControl(); \
                 [void]$rights.{change}($rule); $key.SetAccessControl($rights)"
            ))
        }
        let denied = Denied(program);
        denial(program, "AddAccessRule")?;
        let asked = ui.notify(NotificationRequest {
            title: "Not registered".to_owned(),
            ..NotificationRequest::default()
        });
        let state = match asked {
            Ok(NotificationAnswer::Asked(request)) => ended(ui, request),
            _ => None,
        };
        drop(denied);
        eprintln!("not registered: {state:?}");
        matches!(
            state,
            Some(NotificationState::Ended(NotificationEnd::Refused(_), _))
        )
        .then_some(())
        .ok_or_else(|| format!("not registered: {state:?}"))
    }

    /// Waits until the centre holds `wanted` alone.
    fn holds(program: &str, wanted: &str) -> Result<(), String> {
        let mut last = Ok(String::new());
        let found = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            last = in_the_centre(program);
            last.as_deref() == Ok(wanted)
        });
        eprintln!("the centre: {last:?}");
        found
            .then_some(())
            .ok_or_else(|| format!("the centre holds {last:?} instead of {wanted:?}"))
    }

    fn lead(hosted: &mut Hosted, ui: &SystemUi) -> Result<(), String> {
        let program = &program()?;
        // The program is in front, where a notification shows all the same. Its header is the system's,
        // which has no buttons to place: that refuses nothing here.
        let window = hosted.window(WindowHeader::System);
        let row = ",\"top_pt\":8.0,\"height_pt\":24.0,\"left_pt\":12.0";
        let placed = hosted.call("system_ui.buttons.set", &args(window, row));
        if !placed.contains("system_ui.buttons.header_not_own") {
            return Err(format!("the buttons of a window: {placed}"));
        }
        // To read what the person chose writes nothing.
        let key = format!("HKCU:\\{}", entry(program));
        eprintln!("{}", hosted.call("system_ui.notification.status", "{}"));
        let registered = powershell(&format!("Test-Path '{key}'"))?;
        if registered != "False" {
            return Err(format!("registered before a notification: {registered:?}"));
        }
        refused_once(ui, program)?;
        let first = notify(ui, "The import is done", None)?;
        eprintln!("{}", hosted.call("system_ui.notification.status", "{}"));
        let name = powershell(&format!("(Get-ItemProperty '{key}').DisplayName"))?;
        if name != *program {
            return Err(format!("registered under the name {name:?}"));
        }
        holds(program, "The import is done")?;

        // The new one takes the place of the other, whose end is told.
        let second = notify(ui, "A & B <are> \"done\"", Some(first))?;
        holds(program, "A & B <are> \"done\"")?;
        let gone = NotificationState::Ended(NotificationEnd::Dismissed, AnswerOrigin::Command);
        if ui.notification(first) != Some(gone) {
            return Err(format!("the one replaced: {:?}", ui.notification(first)));
        }

        hosted.call(
            "system_ui.notification.destroy",
            &format!("{{\"request\":\"{second}\"}}"),
        );
        if ui.notification(second) != Some(gone) {
            return Err(format!("the one closed: {:?}", ui.notification(second)));
        }
        holds(program, "")?;

        // What Windows keeps of the program goes with its notifications; the next one registers it again.
        notify(ui, "Cleared", None)?;
        holds(program, "Cleared")?;
        let cleared = hosted.call("system_ui.notification.clear", "{}");
        if !cleared.contains(&format!("\"identity\":\"Trillion3D.{program}\"")) {
            return Err(format!("cleared: {cleared}"));
        }
        if !until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            powershell(&format!("Test-Path '{key}'")).is_ok_and(|there| there == "False")
        }) {
            return Err("the registry keeps the program".to_owned());
        }
        holds(program, "")?;
        // Left there: the end of the module takes it away.
        notify(ui, "The last one", None)?;
        holds(program, "The last one")
    }

    /// What the test found, and when the loop was asked to leave.
    fn drive(client: WindowClient) -> (Result<(), String>, Instant) {
        let mut hosted = Hosted::new(&SYSTEM_UI, client, &[]);
        let led = system_ui(&hosted.world)
            .ok_or_else(|| "the module runs".to_owned())
            .and_then(|ui| lead(&mut hosted, &ui));
        eprintln!("{}", hosted.call("system_ui.notification.status", "{}"));
        // `Hosted` asks the loop to leave as it drops, a panic included.
        drop(hosted);
        let asked = Instant::now();
        let ended = program().and_then(|program| {
            let left = led.and_then(|()| holds(&program, ""));
            // The registry of the machine keeps nothing of the test.
            let cleaned = powershell(&format!("Remove-Item 'HKCU:\\{}'", entry(&program)));
            left.and(cleaned.map(drop))
        });
        (ended, asked)
    }

    pub(crate) fn run() -> Ran {
        if !window_loop_tests_asked() {
            return Ok(Some(WINDOW_LOOP_NOT_ASKED));
        }
        let backend = WinitBackend::new()
            .map_err(|refused| format!("the loop of winit is refused: {refused}"))?;
        let client = client();
        let driven = client.clone();
        let driver = std::thread::spawn(move || drive(driven));
        run_loop(&client, Box::new(backend));
        let left = Instant::now();
        let (led, asked) = driver
            .join()
            .map_err(|_| "the driver panicked".to_owned())?;
        led?;
        let late = left.saturating_duration_since(asked);
        if late > LEAVES_WITHIN {
            return Err(format!("the loop left {late:?} after it was asked"));
        }
        Ok(None)
    }
}

one_test_on_main!(NAME, all(debug_assertions, windows), real_centre::run);
