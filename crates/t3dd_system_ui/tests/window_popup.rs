//! Surfaces raised over a real window, without the harness: they live on the main thread
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/407-fenetre-surfaces/001-fenetre-surfaces.md`).
//!
//! **Run only when asked**: it opens a window, and surfaces it closes itself, transparent and empty.
//! Leave the mouse and the keyboard alone meanwhile. To run it, on a machine with a screen:
//!
//! ```text
//! T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_system_ui --test window_popup
//! ```

/// The `main` of a program of one test of a window, shared by such programs.
#[macro_use]
#[path = "../../t3dd_platform/tests/common/one_test_on_main.rs"]
mod one_test_on_main;

#[cfg(all(debug_assertions, target_os = "macos"))]
#[path = "common/hosted.rs"]
mod hosted;

/// The name of the one test of the binary.
const NAME: &str = "window_popup";

#[cfg(all(debug_assertions, target_os = "macos"))]
mod apple {
    use std::time::{Duration, Instant};

    use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
    use t3dd_base::{HostKind, HostSet};
    use t3dd_math::Rect;
    use t3dd_module::PresentModule;
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_platform::test_support::{WINDOW_LOOP_NOT_ASKED, window_loop_tests_asked};
    use t3dd_platform::winit_backend::WinitBackend;
    use t3dd_platform::{WindowClient, WindowHeader, WindowId, WindowView};
    use t3dd_system_ui::{RaisedWindowPlaced, RaisedWindowRequest, SystemUi, system_ui};

    use crate::hosted::{Hosted, args, client, run_loop};

    /// How long the focus is looked at after a surface is raised again.
    const FOCUS_LOOKED_AT: Duration = Duration::from_millis(500);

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

    /// Whether the system put the window `view` where `placed` says, to one pixel.
    fn is_there(view: &WindowView, placed: &RaisedWindowPlaced) -> bool {
        let [left, top] = view.position_px.map(f64::from);
        let [width, height] = view.size_px.map(f64::from);
        view.visible && Rect::of([left, top, width, height]).near(&placed.rect_px, 1.0)
    }

    /// Raises a list of 200 by 300 under `anchor_px` in `owner`, and waits until it is where it says.
    fn raised(
        ui: &SystemUi,
        client: &WindowClient,
        owner: WindowId,
        anchor_px: Rect,
    ) -> Result<(u64, RaisedWindowPlaced), String> {
        let request = RaisedWindowRequest::new(owner, anchor_px, [200, 300]);
        let mut opened = None;
        until("the surface is raised", || {
            opened = ui.open_popup(request).ok();
            opened.is_some()
        })?;
        let (id, placed) = opened.ok_or("a surface")?;
        in_place(client, &placed)?;
        Ok((id, placed))
    }

    /// Waits until the surface is where `placed` says.
    fn in_place(client: &WindowClient, placed: &RaisedWindowPlaced) -> Result<(), String> {
        let seen = || client.window(placed.window);
        until("the surface is in its place", || {
            seen().is_ok_and(|view| is_there(&view, placed))
        })
        .map_err(|error| format!("{error}: {placed:?}, {:?}", seen()))
    }

    /// Looks at the focus without a pause for longer than the system takes to move it: whether `owner`
    /// had it all along.
    fn keeps_focus(client: &WindowClient, owner: WindowId) -> bool {
        let start = Instant::now();
        while start.elapsed() < FOCUS_LOOKED_AT {
            if !client.window(owner).is_ok_and(|view| view.focused) {
                return false;
            }
            std::thread::yield_now();
        }
        true
    }

    fn drive(client: WindowClient) -> Result<(), String> {
        let mut hosted = Hosted::new(&SYSTEM_UI, client.clone(), &[]);
        let ui = system_ui(&hosted.world).ok_or("the module runs")?;
        // A window whose header is ours, as the one of an interface that raises lists.
        let owner = hosted.window(WindowHeader::Own);
        let row = ",\"top_pt\":8.0,\"height_pt\":24.0,\"left_pt\":12.0";
        hosted.call("system_ui.buttons.set", &args(owner, row));
        until("the window has the focus", || {
            client.window(owner).is_ok_and(|view| view.focused)
        })?;
        let button = Rect::of([20.0, 20.0, 100.0, 20.0]);
        let (list, first) = raised(&ui, &client, owner, button)?;
        until("the keyboard is back to the owner", || {
            client.window(owner).is_ok_and(|view| view.focused)
        })?;
        if ui.popup(list).is_none() {
            return Err("the surface closed as it opened".to_owned());
        }
        ui.close_popup(list).map_err(|error| format!("{error:?}"))?;
        until("the window is hidden", || {
            client.window(first.window).is_ok_and(|view| !view.visible)
        })?;

        // The same window again, at another place, the keyboard never taken; then with its owner, which
        // goes. Fault seen failing: the window shown by the library of windows.
        until("the keyboard stays with the owner", || {
            client.window(owner).is_ok_and(|view| view.focused)
        })?;
        let below = Rect::of([200.0, 100.0, 100.0, 20.0]);
        let request = RaisedWindowRequest::new(owner, below, [200, 300]);
        let (list, second) = ui
            .open_popup(request)
            .map_err(|error| format!("{error:?}"))?;
        if !keeps_focus(&client, owner) {
            return Err("the surface raised again took the keyboard".to_owned());
        }
        in_place(&client, &second)?;
        if second.window != first.window {
            return Err("the window did not come from the pool".to_owned());
        }
        client
            .request_destroy(owner)
            .map_err(|error| format!("{error:?}"))?;
        until("the surface closes with its owner", || {
            ui.popup(list).is_none() && client.window(second.window).is_err()
        })?;
        // Over another window, and still raised as the loop is asked to leave: it holds nothing back.
        let other = hosted.window(WindowHeader::System);
        let (list, _) = raised(&ui, &client, other, button)?;
        eprintln!("{}", hosted.call("system_ui.popup.list", "{}"));
        if ui.popup(list).is_none() {
            return Err("the last surface closed by itself".to_owned());
        }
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
