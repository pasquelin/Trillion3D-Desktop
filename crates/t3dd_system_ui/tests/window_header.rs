//! The header of a real window, with the buttons of the system on it, without the harness: the
//! windows of the system live on the main thread
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/403-fenetre-en-tete/001-fenetre-en-tete.md`).
//!
//! **Run only when asked**: it opens a window, and takes it to full screen and back. To run it, on a
//! machine with a screen:
//!
//! ```text
//! T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_system_ui --test window_header
//! ```

/// The `main` of a program of one test of a window, shared by such programs.
#[macro_use]
#[path = "../../t3dd_platform/tests/common/one_test_on_main.rs"]
mod one_test_on_main;

#[cfg(all(debug_assertions, target_os = "macos"))]
#[path = "common/hosted.rs"]
mod hosted;

/// The name of the one test of the binary.
const NAME: &str = "window_header";

#[cfg(all(debug_assertions, target_os = "macos"))]
mod apple {
    use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
    use t3dd_base::{HostKind, HostSet};
    use t3dd_module::PresentModule;
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_platform::test_support::{WINDOW_LOOP_NOT_ASKED, window_loop_tests_asked};
    use t3dd_platform::winit_backend::WinitBackend;
    use t3dd_platform::{
        SystemButtonsRow, WindowChange, WindowClient, WindowHeader, WindowId, WindowMode,
    };
    use t3dd_system_ui::{ButtonsPlace, SystemButtonsState, SystemUi, system_ui};

    use crate::hosted::{Hosted, args, client, run_loop};

    static SYSTEM_UI: PresentModule = PresentModule::new(
        t3dd_system_ui::MODULE_NAME,
        &[],
        HostSet::of(&[HostKind::Game]),
        &t3dd_system_ui::MODULE,
    );

    const ROW: SystemButtonsRow = SystemButtonsRow {
        top_pt: 8.0,
        height_pt: 36.0,
        left_pt: 20.0,
    };
    /// Fixed (test): how far from its place a rectangle counts as on the row, in points.
    const NEAR_PT: f64 = 1.0;

    /// The buttons of `window` once `held` says yes, or what they are at the end of the wait.
    fn buttons(
        ui: &SystemUi,
        window: WindowId,
        what: &str,
        held: impl Fn(&SystemButtonsState) -> bool,
    ) -> Result<SystemButtonsState, String> {
        let came = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            held(&ui.buttons(window))
        });
        let said = ui.buttons(window);
        eprintln!("{what}: {said:?}");
        if came {
            Ok(said)
        } else {
            Err(format!("{what}: {said:?}"))
        }
    }

    /// Whether the buttons are on `ROW`: their first one at its margin, all of them centred in it.
    fn on_row(said: &SystemButtonsState) -> bool {
        said.place == ButtonsPlace::Placed
            && said.rect_pt.is_some_and(|rect| {
                let middle = rect.top + rect.height / 2.0;
                (middle - (ROW.top_pt + ROW.height_pt / 2.0)).abs() <= NEAR_PT
                    && (rect.left - ROW.left_pt).abs() <= NEAR_PT
            })
    }

    /// The whole life of a header, by the thread of the test.
    fn drive(client: WindowClient) -> Result<(), String> {
        let mut hosted = Hosted::new(&SYSTEM_UI, client.clone());
        let ui = system_ui(&hosted.world).ok_or("the module runs")?;
        let window = hosted.window(WindowHeader::Own);
        let change = |change: WindowChange| {
            client
                .request_changes(window, &[change])
                .map_err(|error| format!("{error:?}"))
        };
        buttons(&ui, window, "as opened", |said| {
            said.place == ButtonsPlace::System
        })?;
        let asked = format!(
            ",\"top_pt\":{},\"height_pt\":{},\"left_pt\":{}",
            ROW.top_pt, ROW.height_pt, ROW.left_pt
        );
        hosted.call("system_ui.buttons.set", &args(window, &asked));
        let placed = buttons(&ui, window, "on the row", on_row)?;
        change(WindowChange::Size([900, 600]))?;
        let resized = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            client
                .window(window)
                .is_ok_and(|view| view.size_px == [900, 600])
        });
        if !resized {
            return Err("the window takes its size".to_owned());
        }
        std::thread::sleep(TEST_PAUSE);
        let after = buttons(&ui, window, "resized", on_row)?;
        if after.rect_pt != placed.rect_pt {
            return Err(format!("the size moved the buttons: {after:?}"));
        }
        change(WindowChange::Mode(WindowMode::Borderless { display: None }))?;
        buttons(&ui, window, "in full screen", |said| {
            said.place == ButtonsPlace::FullScreen
        })?;
        change(WindowChange::Mode(WindowMode::Windowed))?;
        buttons(&ui, window, "back from the full screen", on_row)?;
        hosted.call("system_ui.buttons.set", &args(window, ""));
        buttons(&ui, window, "given back", |said| {
            said.place == ButtonsPlace::System
        })?;
        client
            .request_destroy(window)
            .map_err(|error| format!("{error:?}"))?;
        let closed = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            client.window(window).is_err()
        });
        if closed {
            Ok(())
        } else {
            Err("the window closes".to_owned())
        }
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
