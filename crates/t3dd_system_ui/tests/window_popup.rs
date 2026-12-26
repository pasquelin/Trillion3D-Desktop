//! Surfaces raised over a real window, without the harness: they live on the main thread
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/407-fenetre-surfaces/001-fenetre-surfaces.md`).
//!
//! **Run only when asked**: it opens windows, and surfaces it closes itself, transparent and empty; under
//! Windows it takes the pointer. Leave the mouse and the keyboard alone meanwhile. To run it, under macOS
//! or Windows, on a machine with a screen:
//!
//! ```text
//! T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_system_ui --test window_popup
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
const NAME: &str = "window_popup";

#[cfg(all(debug_assertions, any(target_os = "macos", windows)))]
mod real_window {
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
        let mut hosted = Hosted::new(&SYSTEM_UI, client.clone());
        let ui = system_ui(&hosted.world).ok_or("the module runs")?;
        // A window whose header is ours, as the one of an interface that raises lists.
        let owner = hosted.window(WindowHeader::Own);
        let row = ",\"top_pt\":8.0,\"height_pt\":24.0,\"left_pt\":12.0";
        hosted.call("system_ui.buttons.set", &args(owner, row));
        #[cfg(windows)]
        under_windows::takes_the_keyboard(&client, owner)?;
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
        #[cfg(windows)]
        under_windows::drive(&mut hosted, &ui, &client, other, list)?;
        Ok(())
    }

    /// What Windows alone does otherwise: the hand of a person over the surfaces, and their owner that
    /// changes.
    #[cfg(windows)]
    mod under_windows {
        use t3dd_platform::{RaisedSide, WindowChange};
        use t3dd_win32_bridge::test_support::{Hand, MouseButton, points_at, turns_wheel};
        use t3dd_win32_bridge::work_area;

        use super::*;
        use crate::powershell::powershell;

        /// Fixed (test): between two gestures of the hand.
        const PAUSE: Duration = Duration::from_millis(60);
        /// Fixed (test): how long a surface that is to stay is looked at.
        const REST: Duration = Duration::from_millis(500);

        /// Presses in the only window of the test, as a person does to work in it: Windows may
        /// open a window behind the program in use, and then refuses to put it in front.
        pub(super) fn takes_the_keyboard(
            client: &WindowClient,
            owner: WindowId,
        ) -> Result<(), String> {
            let hand = Hand::over_title("header").ok_or("the window of the test")?;
            until("a press gives the keyboard to the window", || {
                if client.window(owner).is_ok_and(|view| view.focused) {
                    return true;
                }
                hand.uncovers();
                // The middle of the content, far from the buttons of the header.
                let _taken = hand.moves([320.0, 300.0])
                    && hand.button(MouseButton::Main, true)
                    && hand.button(MouseButton::Main, false);
                std::thread::sleep(REST);
                false
            })
        }

        /// Presses the main button at `at_px` of the desktop, and lets it go; the focus of `owner` looked
        /// at from the press on: whether it kept it.
        fn clicks(
            hand: Hand,
            client: &WindowClient,
            owner: WindowId,
            at_px: [f64; 2],
        ) -> Result<bool, String> {
            for aside in [1.0, 0.0] {
                if !points_at([at_px[0] + aside, at_px[1]]) {
                    return Err("the pointer does not move".to_owned());
                }
                std::thread::sleep(PAUSE);
            }
            if !hand.button(MouseButton::Main, true) {
                return Err("no press taken".to_owned());
            }
            let kept = keeps_focus(client, owner);
            if !hand.button(MouseButton::Main, false) {
                return Err("no release taken".to_owned());
            }
            std::thread::sleep(PAUSE);
            Ok(kept)
        }

        fn stays(ui: &SystemUi, id: u64, what: &str) -> Result<(), String> {
            std::thread::sleep(REST);
            (ui.popup(id).is_some())
                .then_some(())
                .ok_or_else(|| format!("{what}: it closed"))
        }

        fn closes(ui: &SystemUi, id: u64, what: &str) -> Result<(), String> {
            until(what, || ui.popup(id).is_none())
        }

        fn focused(client: &WindowClient, window: WindowId) -> Result<(), String> {
            until("the window has the focus", || {
                client.window(window).is_ok_and(|view| view.focused)
            })
        }

        fn moves(client: &WindowClient, window: WindowId, to: [i32; 2]) -> Result<(), String> {
            client
                .request_changes(window, &[WindowChange::Position(to)])
                .map_err(|error| format!("{error:?}"))?;
            until("the window moves", || {
                let view = client.window(window);
                view.is_ok_and(|view| view.position_px == to)
            })?;
            // The main thread reads its new place at its next turn.
            std::thread::sleep(REST);
            Ok(())
        }

        /// `owner` has the surface `list` raised over it.
        pub(super) fn drive(
            hosted: &mut Hosted,
            ui: &SystemUi,
            client: &WindowClient,
            owner: WindowId,
            list: u64,
        ) -> Result<(), String> {
            let hand = Hand::over_title("header").ok_or("the window of the test")?;
            hand.brings_forward();
            focused(client, owner)?;
            ui.close_popup(list).map_err(|error| format!("{error:?}"))?;
            moves(client, owner, [60, 60])?;
            let button = Rect::of([20.0, 20.0, 100.0, 20.0]);
            // A place of the owner no list covers, in the same row.
            let clear = {
                let frame = hand.frame().ok_or("a window")?;
                [frame.right() - 40.0, frame.centre()[1]]
            };

            // A press in the list keeps it, and leaves the keyboard to its owner all along; the wheel
            // in it keeps it; a press elsewhere closes it.
            let (list, placed) = raised(ui, client, owner, button)?;
            if !clicks(hand, client, owner, placed.rect_px.centre())? {
                return Err("a press in the surface took the keyboard".to_owned());
            }
            if !turns_wheel() {
                return Err("no turn of the wheel taken".to_owned());
            }
            stays(ui, list, "pressed, then the wheel turned in it")?;
            clicks(hand, client, owner, clear)?;
            closes(ui, list, "a press elsewhere closes the surface")?;

            let (list, _) = raised(ui, client, owner, button)?;
            if !turns_wheel() {
                return Err("no turn of the wheel taken".to_owned());
            }
            closes(ui, list, "the wheel elsewhere closes the surface")?;

            // The pointer goes through a bubble: the press is one of its owner, which closes it.
            let mut request = RaisedWindowRequest::new(owner, button, [200, 100]);
            request.passes_pointer = true;
            let (bubble, placed) = ui
                .open_popup(request)
                .map_err(|error| format!("{error:?}"))?;
            in_place(client, &placed)?;
            let seen = || hand.surface().and_then(Hand::opacity);
            until("Windows shows the bubble whole", || seen() == Some(u8::MAX))
                .map_err(|error| format!("{error}: {:?}", seen()))?;
            clicks(hand, client, owner, placed.rect_px.centre())?;
            closes(ui, bubble, "the press goes through the bubble")?;

            // Near the bottom of the screen, a list goes above its button, inside the work area.
            let frame = hand.frame().ok_or("a window")?;
            let work = work_area(frame.centre()).ok_or("a work area")?;
            let said = powershell(
                "Add-Type -AssemblyName System.Windows.Forms; \
                 $area = [System.Windows.Forms.Screen]::PrimaryScreen.WorkingArea; \
                 \"$($area.X) $($area.Y) $($area.Width) $($area.Height)\"",
            )?;
            let ours = work.parts().map(|part| part.to_string()).join(" ");
            if said != ours {
                return Err(format!("the work area: {ours} instead of {said}"));
            }
            let top = work.bottom() - frame.height;
            moves(client, owner, [60, top.round() as i32])?;
            let low = Rect::of([20.0, 330.0, 100.0, 20.0]);
            let (list, placed) = raised(ui, client, owner, low)?;
            let rect = placed.rect_px;
            eprintln!("near the bottom of {work:?}: {placed:?}");
            if placed.side != RaisedSide::Above || rect.top < work.top {
                return Err("the list did not go above its button".to_owned());
            }
            ui.close_popup(list).map_err(|error| format!("{error:?}"))?;
            moves(client, owner, [60, 60])?;

            // Another program in use closes it; a press on the owner brings the person back.
            let (list, _) = raised(ui, client, owner, button)?;
            let desktop = Hand::over_title("Program Manager").ok_or("the desktop of Windows")?;
            desktop.brings_forward();
            closes(ui, list, "another program in use closes the surface")?;
            clicks(hand, client, owner, clear)?;
            focused(client, owner)?;

            changes_owner(hosted, ui, client, (hand, owner), button)
        }

        /// A window of the pool, made over `first`, is raised over another window, made after it and
        /// over the same place: it comes in front, stays when `first` goes, and goes with the other.
        fn changes_owner(
            hosted: &mut Hosted,
            ui: &SystemUi,
            client: &WindowClient,
            (hand, first): (Hand, WindowId),
            button: Rect,
        ) -> Result<(), String> {
            let (list, before) = raised(ui, client, first, button)?;
            ui.close_popup(list).map_err(|error| format!("{error:?}"))?;
            let second = hosted.window(WindowHeader::System);
            moves(client, second, [60, 60])?;
            focused(client, second)?;
            let (list, placed) = raised(ui, client, second, button)?;
            if placed.window != before.window {
                return Err("the window did not come from the pool".to_owned());
            }
            if !clicks(hand, client, second, placed.rect_px.centre())? {
                return Err("a press in it took the keyboard of its new owner".to_owned());
            }
            stays(ui, list, "in front of its new owner")?;
            client
                .request_destroy(first)
                .map_err(|error| format!("{error:?}"))?;
            until("the first window closes", || client.window(first).is_err())?;
            stays(ui, list, "its first owner gone")?;
            // Asked of Windows itself, which destroys a window along with the one that owns it.
            let shown = Hand::over_title("header")
                .and_then(Hand::surface)
                .and_then(Hand::frame);
            if !shown.is_some_and(|frame| frame.near(&placed.rect_px, 1.0)) {
                return Err(format!(
                    "it went with its first owner: {shown:?}, {placed:?}"
                ));
            }
            eprintln!("{}", hosted.call("system_ui.popup.list", "{}"));
            eprintln!("{}", hosted.call("system_ui.status", "{}"));
            client
                .request_destroy(second)
                .map_err(|error| format!("{error:?}"))?;
            until("the surface goes with its new owner", || {
                ui.popup(list).is_none() && client.window(placed.window).is_err()
            })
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

one_test_on_main!(
    NAME,
    all(debug_assertions, any(target_os = "macos", windows)),
    real_window::run
);
