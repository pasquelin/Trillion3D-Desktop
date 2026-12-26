//! Boxes of files of the system over a real window, without the harness: they live on the main thread
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/406-fenetre-boites-de-fichiers/001-fenetre-boites-de-fichiers.md`).
//!
//! **Run only when asked**: it opens a window, and boxes of files it closes itself. Leave the mouse and
//! the keyboard alone meanwhile. To run it, on a machine with a screen:
//!
//! ```text
//! T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_system_ui --test window_file_dialog
//! ```

/// The `main` of a program of one test of a window, shared by such programs.
#[macro_use]
#[path = "../../t3dd_platform/tests/common/one_test_on_main.rs"]
mod one_test_on_main;

#[cfg(all(debug_assertions, target_os = "macos"))]
#[path = "common/hosted.rs"]
mod hosted;

/// The name of the one test of the binary.
const NAME: &str = "window_file_dialog";

#[cfg(all(debug_assertions, target_os = "macos"))]
mod apple {
    use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
    use t3dd_base::{HostKind, HostSet};
    use t3dd_module::PresentModule;
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_platform::test_support::{WINDOW_LOOP_NOT_ASKED, window_loop_tests_asked};
    use t3dd_platform::winit_backend::WinitBackend;
    use t3dd_platform::{WindowClient, WindowHeader, WindowId};
    use t3dd_system_ui::{
        AlertRequest, AlertState, AnswerOrigin, FileDialogKind, FileDialogRequest, FileDialogState,
        SystemUi, system_ui,
    };

    use crate::hosted::{Hosted, args, client, run_loop};

    static SYSTEM_UI: PresentModule = PresentModule::new(
        t3dd_system_ui::MODULE_NAME,
        &[],
        HostSet::of(&[HostKind::Game]),
        &t3dd_system_ui::MODULE,
    );

    fn until(what: &str, mut done: impl FnMut() -> bool) -> Result<(), String> {
        until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || done())
            .then_some(())
            .ok_or_else(|| what.to_owned())
    }

    /// Asks a box of `kind` over `parent`.
    fn asked(ui: &SystemUi, parent: WindowId, kind: FileDialogKind) -> Result<u64, String> {
        let dialog = FileDialogRequest {
            parent: Some(parent),
            kind,
            title: "The test of the boxes of files closes it by itself.".to_owned(),
            ..FileDialogRequest::default()
        };
        ui.open_file_dialog(dialog)
            .map_err(|error| format!("{error:?}"))
    }

    /// Asks a box of `kind` over `parent`, and waits until the system shows it.
    fn shown(ui: &SystemUi, parent: WindowId, kind: FileDialogKind) -> Result<u64, String> {
        let request = asked(ui, parent, kind)?;
        until("the box shows", || {
            ui.file_dialog(request) == Some(FileDialogState::Open)
        })?;
        Ok(request)
    }

    /// Checks that `request` ends without a choice, closed by `origin`.
    fn cancelled(ui: &SystemUi, request: u64, origin: AnswerOrigin) -> Result<(), String> {
        let state = || ui.file_dialog(request);
        until("the box is closed", || {
            state().is_some_and(|state| state.answer().is_some())
        })?;
        match state() {
            Some(FileDialogState::Answered(answer))
                if answer.cancelled() && answer.origin == origin =>
            {
                Ok(())
            }
            other => Err(format!("{}: {other:?}", origin.name())),
        }
    }

    fn drive(client: WindowClient) -> Result<(), String> {
        let mut hosted = Hosted::new(&SYSTEM_UI, client.clone(), &[]);
        let ui = system_ui(&hosted.world).ok_or("the module runs")?;
        let window = hosted.window(WindowHeader::System);

        // Each kind shows once the one before has left the window, which holds one sheet at a time.
        for kind in [
            FileDialogKind::Open,
            FileDialogKind::Save,
            FileDialogKind::Folder,
        ] {
            let request = shown(&ui, window, kind)?;
            // The loop opens another window and answers for it meanwhile, which a box that holds the
            // main thread would not let it do.
            let other = hosted.window(WindowHeader::Own);
            let row = ",\"top_pt\":8.0,\"height_pt\":24.0,\"left_pt\":12.0";
            let placed = hosted.call("system_ui.buttons.set", &args(other, row));
            if placed.contains("\"failed\"") {
                return Err(format!("the buttons of the other window: {placed}"));
            }
            if ui.file_dialog(request) != Some(FileDialogState::Open) {
                return Err("the box did not stay open".to_owned());
            }
            client
                .request_destroy(other)
                .map_err(|error| format!("{error:?}"))?;
            hosted.call(
                "system_ui.file_dialog.destroy",
                &format!("{{\"request\":\"{request}\"}}"),
            );
            cancelled(&ui, request, AnswerOrigin::Command)?;
            eprintln!("{}: shown, then closed by a command", kind.name());
        }

        // A box waits for the end of an alert of the same window, then shows.
        let alert = ui
            .open_alert(AlertRequest {
                parent: Some(window),
                title: "The test of the boxes of files closes it by itself.".to_owned(),
                ..AlertRequest::default()
            })
            .map_err(|error| format!("{error:?}"))?;
        until("the alert shows", || {
            ui.alert(alert) == Some(AlertState::Open)
        })?;
        let request = asked(&ui, window, FileDialogKind::Open)?;
        // A window opened after the box was asked: the loop came to the box, and left it to its turn.
        let other = hosted.window(WindowHeader::System);
        if ui.file_dialog(request) != Some(FileDialogState::Asked) {
            return Err("the box did not wait for the alert".to_owned());
        }
        ui.close_alert(alert)
            .map_err(|error| format!("{error:?}"))?;
        until("the box shows after the alert", || {
            ui.file_dialog(request) == Some(FileDialogState::Open)
        })?;
        client
            .request_destroy(other)
            .map_err(|error| format!("{error:?}"))?;
        client
            .request_destroy(window)
            .map_err(|error| format!("{error:?}"))?;
        cancelled(&ui, request, AnswerOrigin::System)?;
        until("the window closes", || client.window(window).is_err())?;
        eprintln!("{}", hosted.call("system_ui.status", "{}"));
        Ok(())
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

one_test_on_main!(NAME, all(debug_assertions, target_os = "macos"), apple::run);
