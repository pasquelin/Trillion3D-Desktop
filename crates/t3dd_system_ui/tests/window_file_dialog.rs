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

#[cfg(all(debug_assertions, any(target_os = "macos", windows)))]
#[path = "common/hosted.rs"]
mod hosted;

#[cfg(all(debug_assertions, windows))]
#[path = "common/powershell.rs"]
mod powershell;

#[cfg(all(debug_assertions, windows))]
#[path = "common/user32.rs"]
mod user32;

/// The name of the one test of the binary.
const NAME: &str = "window_file_dialog";

#[cfg(all(debug_assertions, any(target_os = "macos", windows)))]
mod real_window {
    use core::time::Duration;

    use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
    use t3dd_base::{HostKind, HostSet};
    use t3dd_module::PresentModule;
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_platform::test_support::{WINDOW_LOOP_NOT_ASKED, window_loop_tests_asked};
    use t3dd_platform::winit_backend::WinitBackend;
    use t3dd_platform::{WindowClient, WindowHeader, WindowId};
    use t3dd_system_ui::{
        AlertRequest, AlertState, AnswerOrigin, FileDialogAnswer, FileDialogKind,
        FileDialogRequest, FileDialogState, SystemUi, system_ui,
    };

    use crate::hosted::{Hosted, args, client, run_loop};

    /// The words of every box of the test.
    pub(crate) const TITLE: &str = "The test of the boxes of files closes it by itself.";

    /// Fixed (test): how long a box is seen waiting under an alert: ten of its tries.
    const UNDER_ALERT: Duration = Duration::from_millis(500);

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

    /// Asks a box of `kind` over `parent`.
    fn asked(ui: &SystemUi, parent: WindowId, kind: FileDialogKind) -> Result<u64, String> {
        let dialog = FileDialogRequest {
            parent: Some(parent),
            kind,
            title: TITLE.to_owned(),
            ..FileDialogRequest::default()
        };
        ask(ui, dialog)
    }

    pub(crate) fn ask(ui: &SystemUi, dialog: FileDialogRequest) -> Result<u64, String> {
        ui.open_file_dialog(dialog)
            .map_err(|error| format!("{error:?}"))
    }

    /// Asks a box of `kind` over `parent`, and waits until the system shows it.
    pub(crate) fn shown(
        ui: &SystemUi,
        parent: WindowId,
        kind: FileDialogKind,
    ) -> Result<u64, String> {
        let request = asked(ui, parent, kind)?;
        until("the box shows", || {
            ui.file_dialog(request) == Some(FileDialogState::Open)
        })?;
        Ok(request)
    }

    /// The answer of `request`, once it is given and the box is off the screen.
    pub(crate) fn answered(ui: &SystemUi, request: u64) -> Result<FileDialogAnswer, String> {
        let answer = || {
            let state = ui.file_dialog(request)?;
            state.answer().cloned()
        };
        until("the box is closed", || answer().is_some())?;
        #[cfg(windows)]
        crate::windows::gone()?;
        answer().ok_or_else(|| "the answer is kept".to_owned())
    }

    /// Checks that `request` ends without a choice, closed by `origin`.
    pub(crate) fn cancelled(
        ui: &SystemUi,
        request: u64,
        origin: AnswerOrigin,
    ) -> Result<(), String> {
        let answer = answered(ui, request)?;
        (answer.cancelled() && answer.origin == origin)
            .then_some(())
            .ok_or_else(|| format!("{}: {answer:?}", origin.name()))
    }

    fn drive(client: WindowClient) -> Result<(), String> {
        let mut hosted = Hosted::new(&SYSTEM_UI, client.clone());
        let ui = system_ui(&hosted.world).ok_or("the module runs")?;
        let window = hosted.window(WindowHeader::System);

        // Windows serves the boxes, not the headers yet: it answers by a refusal, as soon.
        let served = cfg!(target_os = "macos");
        // Each kind shows once the one before has left the window, which holds one sheet at a time.
        for kind in FileDialogKind::ALL {
            let request = shown(&ui, window, kind)?;
            // The loop opens another window and answers for it meanwhile, which a box that holds the
            // main thread would not let it do.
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

        #[cfg(windows)]
        crate::windows::alone(&mut hosted, &ui, window)?;

        // A box waits for the end of an alert of the same window, then shows.
        let alert = ui
            .open_alert(AlertRequest {
                parent: Some(window),
                title: TITLE.to_owned(),
                ..AlertRequest::default()
            })
            .map_err(|error| format!("{error:?}"))?;
        until("the alert shows", || {
            ui.alert(alert) == Some(AlertState::Open)
        })?;
        let request = asked(&ui, window, FileDialogKind::Open)?;
        if until_within(UNDER_ALERT, TEST_PAUSE, &mut || {
            ui.file_dialog(request) != Some(FileDialogState::Asked)
        }) {
            return Err("the box did not wait for the alert".to_owned());
        }
        ui.close_alert(alert)
            .map_err(|error| format!("{error:?}"))?;
        until("the box shows after the alert", || {
            ui.file_dialog(request) == Some(FileDialogState::Open)
        })?;
        client
            .request_destroy(window)
            .map_err(|error| format!("{error:?}"))?;
        cancelled(&ui, request, AnswerOrigin::System)?;
        until("the window closes", || client.window(window).is_err())?;
        eprintln!("{}", hosted.call("system_ui.status", "{}"));
        #[cfg(windows)]
        crate::windows::module_off(&mut hosted, &ui)?;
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

/// The boxes of Windows, answered as a person does: the paths chosen, the files that exist, the question
/// before one is taken, and the box closed at any moment.
#[cfg(all(debug_assertions, windows))]
mod windows {
    use core::time::Duration;
    use std::path::{Path, PathBuf};
    use std::time::Instant;

    use t3dd_module::{Switch, SwitchSense};
    use t3dd_platform::{WindowHeader, WindowId};
    use t3dd_system_ui::{
        AnswerOrigin, FileDialogKind, FileDialogRequest, FileDialogState, FileFilter, SystemUi,
        system_ui,
    };

    use crate::hosted::Hosted;
    use crate::real_window::{TITLE, answered, ask, cancelled, shown, until};
    use crate::user32::{CLICK, on_screen, tell, user32, windows_held};

    /// Fixed (format): the numbers Windows gives to the button that chooses and to the one that gives up.
    const CHOOSE: u32 = 1;
    const GIVE_UP: u32 = 2;

    /// Fixed (format): the message that writes the text of a field.
    const SET_TEXT: u32 = 0x000C;

    /// Fixed (format): the name Windows gives to the place that lists the disks, which has no path.
    const NO_PATH: &str = "::{20D04FE0-3AEA-1069-A2D8-08002B30309D}";

    /// Fixed (test): how many times a place without a path is asked: the first only opens it.
    const NO_PATH_ASKED: usize = 4;

    /// Fixed (format): the start of the addresses kept for documents (RFC 5737): no computer answers
    /// there.
    const FAR_ADDRESSES: &str = r"\\192.0.2.";
    /// Fixed (format): how many computers these addresses name.
    const FAR_COUNT: u32 = 254;

    /// Fixed (test): how long the thread of a box has to ask that computer.
    const FAR_ASKED: Duration = Duration::from_millis(500);

    /// Fixed (test): how long a window or the module may take to end while a box waits for that
    /// computer: well under what Windows waits for it.
    const ENDS_WITHIN: Duration = Duration::from_secs(5);

    /// Fixed (test): how many boxes are closed at the very moment they open.
    const CLOSED_AT_ONCE: usize = 12;

    /// Waits until the box is on the screen.
    fn seen() -> Result<(), String> {
        until("the box shows", || on_screen(TITLE) == Ok(true))
    }

    /// Waits until the box is off the screen, and its window takes the mouse and the keys again.
    pub(crate) fn gone() -> Result<(), String> {
        until("the box leaves the screen", || {
            on_screen(TITLE) == Ok(false)
        })?;
        until("the window is given back", || {
            windows_held().as_deref() == Ok("0")
        })
    }

    /// Presses the button that chooses, again while the box is not ready to hear it: the paths chosen.
    fn choose(ui: &SystemUi, request: u64) -> Result<Vec<PathBuf>, String> {
        let waits = || {
            ui.file_dialog(request)
                .is_some_and(|state| state.answer().is_none())
        };
        seen()?;
        until("the box takes the choice", || {
            // Gone meanwhile, it takes no message.
            let _taken = tell(TITLE, CLICK, CHOOSE);
            !waits()
        })?;
        let answer = answered(ui, request)?;
        if answer.origin != AnswerOrigin::Person {
            return Err(format!("chosen by a person: {answer:?}"));
        }
        eprintln!("chosen: {:?}", answer.paths);
        Ok(answer.paths)
    }

    /// Writes `text` in the field of the names of a box to open.
    fn write_names(text: &str) -> Result<(), String> {
        write(text, "In (In (In $box 'ComboBoxEx32') 'ComboBox') 'Edit'")
    }

    /// Writes `text` in the field `field` of the box.
    fn write(text: &str, field: &str) -> Result<(), String> {
        let found = format!(
            "function In($of, $kind) {{ [Test.User32]::FindWindowEx($of, 0, $kind, \
             [NullString]::Value) }}; $box = Next 0 '{TITLE}'; $field = 0; \
             if ($box -ne 0) {{ $field = {field} }}"
        );
        until("the field of the names", || {
            let said = user32(&format!(
                "{found}; if ($field -ne 0) {{ \
                 [Test.User32]::SendMessage($field, {SET_TEXT}, 0, '{text}') }}"
            ));
            said.as_deref() == Ok("1")
        })
    }

    /// Whether `paths` are the files `names` of `folder`, in any order.
    fn same(paths: &[PathBuf], folder: &Path, names: &[&str]) -> Result<(), String> {
        let whole = |path: &Path| path.canonicalize().map_err(|error| error.to_string());
        let folder = whole(folder)?;
        let mut found = Vec::new();
        for path in paths {
            let at = path.parent().ok_or("a path in a folder")?;
            if whole(at)? != folder {
                return Err(format!("{path:?} is not in {folder:?}"));
            }
            let name = path.file_name().ok_or("a path with a name")?;
            found.push(name.to_string_lossy().into_owned());
        }
        found.sort();
        (found == names)
            .then_some(())
            .ok_or_else(|| format!("{found:?} instead of {names:?}"))
    }

    pub(crate) fn alone(
        hosted: &mut Hosted,
        ui: &SystemUi,
        window: WindowId,
    ) -> Result<(), String> {
        let folder = std::env::temp_dir().join(format!("t3dd_boxes_{}", std::process::id()));
        std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        let works_in = std::env::current_dir().ok();
        let led = in_folder(hosted, ui, window, &folder).and_then(|()| {
            (std::env::current_dir().ok() == works_in)
                .then_some(())
                .ok_or_else(|| "a box changed the folder the program works in".to_owned())
        });
        let cleaned = std::fs::remove_dir_all(&folder).map_err(|error| error.to_string());
        led.and(cleaned)
    }

    fn in_folder(
        hosted: &mut Hosted,
        ui: &SystemUi,
        window: WindowId,
        folder: &Path,
    ) -> Result<(), String> {
        let of = |kind| FileDialogRequest {
            parent: Some(window),
            kind,
            title: TITLE.to_owned(),
            // As `canonicalize` writes it: a box refuses such a path as it is.
            start_dir: folder.canonicalize().ok(),
            ..FileDialogRequest::default()
        };
        let filters = |end: &str| {
            vec![FileFilter {
                name: "Files of the test".to_owned(),
                extensions: vec![end.to_owned()],
            }]
        };
        let save = |name: &str| FileDialogRequest {
            name: name.to_owned(),
            filters: filters("t3ddtest"),
            ..of(FileDialogKind::Save)
        };

        // The name given takes the end of the filter, and no file is written.
        let request = ask(ui, save("level"))?;
        let paths = choose(ui, request)?;
        same(&paths, folder, &["level.t3ddtest"])?;
        if paths[0].exists() {
            return Err("a box wrote a file".to_owned());
        }

        // Windows asks before a file that exists is taken; a command closes its question too.
        for name in ["a.png", "b.png", "level.t3ddtest"] {
            std::fs::write(folder.join(name), name).map_err(|error| error.to_string())?;
        }
        let request = ask(ui, save("level.t3ddtest"))?;
        seen()?;
        until("Windows asks before the file is taken", || {
            let _taken = tell(TITLE, CLICK, CHOOSE);
            let held = format!("[Test.User32]::IsWindowEnabled((Next 0 '{TITLE}'))");
            user32(&held).as_deref() == Ok("False")
        })?;
        destroy(hosted, request);
        cancelled(ui, request, AnswerOrigin::Command)?;
        eprintln!("the question before a file is taken: closed by a command");

        let request = ask(
            ui,
            FileDialogRequest {
                many: true,
                filters: filters("png"),
                ..of(FileDialogKind::Open)
            },
        )?;
        write_names("\"a.png\" \"b.png\"")?;
        same(&choose(ui, request)?, folder, &["a.png", "b.png"])?;
        let request = ask(ui, of(FileDialogKind::Open))?;
        write_names("a.png")?;
        same(&choose(ui, request)?, folder, &["a.png"])?;

        let request = ask(ui, of(FileDialogKind::Folder))?;
        let name = folder.file_name().unwrap_or_default().to_string_lossy();
        let above = folder.parent().ok_or("a folder in another")?;
        same(&choose(ui, request)?, above, &[&name])?;

        // A place without a path is never taken: the box stays.
        let request = ask(ui, of(FileDialogKind::Folder))?;
        seen()?;
        write(NO_PATH, "In $box 'Edit'")?;
        for _ in 0..NO_PATH_ASKED {
            // Windows may hold the box under a word of its own, which says why.
            let _taken = tell(TITLE, CLICK, CHOOSE);
        }
        destroy(hosted, request);
        cancelled(ui, request, AnswerOrigin::Command)?;
        eprintln!("a place without a path: not taken");

        for kind in FileDialogKind::ALL {
            let request = shown(ui, window, kind)?;
            seen()?;
            let held = windows_held()?;
            if held != "1" {
                return Err(format!("under the box, {held} windows are held"));
            }
            tell(TITLE, CLICK, GIVE_UP)?;
            cancelled(ui, request, AnswerOrigin::Person)?;
        }

        for kind in FileDialogKind::ALL.into_iter().cycle().take(CLOSED_AT_ONCE) {
            let request = shown(ui, window, kind)?;
            destroy(hosted, request);
        }
        gone()
    }

    fn destroy(hosted: &mut Hosted, request: u64) {
        hosted.call(
            "system_ui.file_dialog.destroy",
            &format!("{{\"request\":\"{request}\"}}"),
        );
    }

    /// A window whose box waits for a computer that does not answer, the one at `place`: Windows
    /// remembers for a while the one it looked for, and another run asks another.
    fn far_box(hosted: &mut Hosted, ui: &SystemUi, place: u32) -> Result<(WindowId, u64), String> {
        let address = (std::process::id() + place) % FAR_COUNT + 1;
        let window = hosted.window(WindowHeader::System);
        let far = FileDialogRequest {
            parent: Some(window),
            title: TITLE.to_owned(),
            start_dir: Some(PathBuf::from(format!(r"{FAR_ADDRESSES}{address}\t3dd"))),
            ..FileDialogRequest::default()
        };
        let request = ask(ui, far)?;
        until("the thread of the box starts", || {
            ui.file_dialog(request) == Some(FileDialogState::Open)
        })?;
        std::thread::sleep(FAR_ASKED);
        if on_screen(TITLE)? {
            return Err(
                "the far folder answered at once, by no network: nothing is proven".to_owned(),
            );
        }
        Ok((window, request))
    }

    /// Checks that what was asked at `asked` did not wait for that computer, nor the main thread: it
    /// opens another window after.
    fn soon(hosted: &mut Hosted, what: &str, asked: Instant) -> Result<(), String> {
        let after = hosted.window(WindowHeader::System);
        let took = asked.elapsed();
        hosted
            .client
            .request_destroy(after)
            .map_err(|error| format!("{error:?}"))?;
        eprintln!("{what} under a box on a far folder: {took:?}");
        (took < ENDS_WITHIN)
            .then_some(())
            .ok_or_else(|| format!("{what} waited for the far folder: {took:?}"))
    }

    /// The module switched off takes away the box it shows. Neither it nor a window waits for a box
    /// whose folder does not answer.
    pub(crate) fn module_off(hosted: &mut Hosted, ui: &SystemUi) -> Result<(), String> {
        let (window, far) = far_box(hosted, ui, 0)?;
        let asked = Instant::now();
        hosted
            .client
            .request_destroy(window)
            .map_err(|error| format!("{error:?}"))?;
        until("the window closes", || {
            hosted.client.window(window).is_err()
        })?;
        soon(hosted, "the window closed", asked)?;
        cancelled(ui, far, AnswerOrigin::System)?;

        let (_, far) = far_box(hosted, ui, 1)?;
        let window = hosted.window(WindowHeader::System);
        let request = shown(ui, window, FileDialogKind::Open)?;
        seen()?;
        let off = Switch {
            sense: SwitchSense::Off { cascade: false },
            admin: true,
            invocation: 0,
        };
        let asked = Instant::now();
        let _ = hosted
            .host
            .board()
            .request(t3dd_system_ui::MODULE_NAME.0, off)
            .map_err(|error| error.to_string())?;
        hosted.serves_until("the module stops", |hosted| {
            system_ui(&hosted.world).is_none()
        });
        soon(hosted, "the module stopped", asked)?;
        cancelled(ui, far, AnswerOrigin::System)?;
        cancelled(ui, request, AnswerOrigin::System)?;
        eprintln!("the module off: the box is gone");
        Ok(())
    }
}

one_test_on_main!(
    NAME,
    all(debug_assertions, any(target_os = "macos", windows)),
    real_window::run
);
