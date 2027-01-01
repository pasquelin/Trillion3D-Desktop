//! Surfaces raised over a real window, without the harness: they live on the main thread
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/407-fenetre-surfaces/001-fenetre-surfaces.md`).
//!
//! **Run only when asked**: it opens windows, and surfaces it closes itself, transparent and empty; under
//! Windows and X11 it takes the pointer. Leave the mouse and the keyboard alone meanwhile. Under Wayland it
//! looks at the refusal alone. To run it, on a machine with a screen (or, under Linux, in `xvfb-run` with a
//! manager of windows):
//!
//! ```text
//! T3DD_WINDOW_LOOP_TESTS=1 cargo test -p t3dd_system_ui --test window_popup
//! ```

/// The `main` of a program of one test of a window, shared by such programs.
#[macro_use]
#[path = "../../t3dd_platform/tests/common/one_test_on_main.rs"]
mod one_test_on_main;

#[cfg(all(
    debug_assertions,
    any(target_os = "macos", target_os = "linux", windows)
))]
#[path = "common/hosted.rs"]
mod hosted;

#[cfg(all(debug_assertions, windows))]
#[path = "common/powershell.rs"]
mod powershell;

/// The server of X11, played with by the hand of the test.
#[cfg(all(debug_assertions, target_os = "linux"))]
#[path = "common/x11_server.rs"]
mod x11_server;

/// The name of the one test of the binary.
const NAME: &str = "window_popup";

#[cfg(all(
    debug_assertions,
    any(target_os = "macos", target_os = "linux", windows)
))]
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

    /// Whether `window` has the focus.
    fn has_focus(client: &WindowClient, window: WindowId) -> bool {
        client.window(window).is_ok_and(|view| view.focused)
    }

    /// Looks at the focus without a pause for longer than the system takes to move it: whether `owner`
    /// had it all along. A read that crossed the writes of the loop (`window.busy`) says nothing of
    /// the focus, and is no loss: the loop writes as the surface is raised; one read at least says
    /// it. Fault seen failing: such a read taken for a keyboard lost.
    fn keeps_focus(client: &WindowClient, owner: WindowId) -> bool {
        let start = Instant::now();
        let mut seen = false;
        while start.elapsed() < FOCUS_LOOKED_AT {
            match client.window(owner) {
                Ok(view) if view.focused => seen = true,
                Err(error) if error.code() == t3dd_platform::codes::BUSY => {}
                Ok(_) | Err(_) => return false,
            }
            std::thread::yield_now();
        }
        seen
    }

    fn drive(client: WindowClient) -> Result<(), String> {
        let mut hosted = Hosted::new(&SYSTEM_UI, client.clone(), &[]);
        let ui = system_ui(&hosted.world).ok_or("the module runs")?;
        // A window whose header is ours, as the one of an interface that raises lists.
        #[cfg(target_os = "linux")]
        let wayland = std::env::var_os("WAYLAND_DISPLAY").is_some();
        #[cfg(target_os = "linux")]
        if !wayland {
            under_x11::waits_for_the_manager().map_err(|error| error.to_string())?;
        }
        let owner = hosted.window(WindowHeader::Own);
        let row = ",\"top_pt\":8.0,\"height_pt\":24.0,\"left_pt\":12.0";
        hosted.call("system_ui.buttons.set", &args(owner, row));
        #[cfg(windows)]
        under_windows::takes_the_keyboard(&client, owner)?;
        #[cfg(target_os = "linux")]
        if wayland {
            return under_wayland(&mut hosted, &ui, owner);
        }
        #[cfg(target_os = "linux")]
        under_x11::takes_the_keyboard(&client, owner).map_err(|error| error.to_string())?;
        until("the window has the focus", || has_focus(&client, owner))?;
        let button = Rect::of([20.0, 20.0, 100.0, 20.0]);
        let (list, first) = raised(&ui, &client, owner, button)?;
        until("the keyboard is back to the owner", || {
            has_focus(&client, owner)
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
            has_focus(&client, owner)
        })?;
        let below = Rect::of([200.0, 100.0, 100.0, 20.0]);
        let request = RaisedWindowRequest::new(owner, below, [200, 300]);
        let (list, second) = ui
            .open_popup(request)
            .map_err(|error| format!("{error:?}"))?;
        if !keeps_focus(&client, owner) {
            let taken = has_focus(&client, second.window);
            return Err(format!(
                "the owner lost the keyboard as the surface was raised again; taken by it: {taken}"
            ));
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
        // The program is in use there while one of its windows has the keyboard, and none has it now.
        #[cfg(target_os = "linux")]
        under_x11::takes_the_keyboard(&client, other).map_err(|error| error.to_string())?;
        let (list, _) = raised(&ui, &client, other, button)?;
        eprintln!("{}", hosted.call("system_ui.popup.list", "{}"));
        if ui.popup(list).is_none() {
            return Err("the last surface closed by itself".to_owned());
        }
        #[cfg(windows)]
        under_windows::drive(&mut hosted, &ui, &client, other, list)?;
        #[cfg(target_os = "linux")]
        under_x11::drive(&mut hosted, &ui, &client, other).map_err(|error| error.to_string())?;
        Ok(())
    }

    /// No surface is raised, and the commands say who draws the list. Fault seen failing: the surfaces
    /// said served whatever the session.
    #[cfg(target_os = "linux")]
    fn under_wayland(hosted: &mut Hosted, ui: &SystemUi, owner: WindowId) -> Result<(), String> {
        until("the session puts no window over another", || {
            !ui.popup_available()
        })?;
        let anchor = Rect::of([20.0, 20.0, 100.0, 20.0]);
        let refused = ui.open_popup(RaisedWindowRequest::new(owner, anchor, [200, 300]));
        let code = refused.map_err(|error| error.code);
        if code != Err(t3dd_system_ui::codes::UNAVAILABLE) || !ui.popup_inside_window() {
            return Err(format!("the surface: {code:?}"));
        }
        let rest = "\"anchor_px\":[20.0,20.0,100.0,20.0],\"size_px\":[200,300]";
        let create = format!("{{\"owner\":\"{owner}\",{rest}}}");
        for (name, args, words) in [
            (
                "system_ui.popup.create",
                create.as_str(),
                "system_ui.unavailable",
            ),
            ("system_ui.status", "{}", "\"popup\":\"inside_window\""),
        ] {
            let said = hosted.call(name, args);
            eprintln!("{said}");
            if !said.contains(words) {
                return Err(format!("{name}: {words} instead of {said}"));
            }
        }
        Ok(())
    }

    /// Fixed (test): between two gestures of the hand.
    #[cfg(any(target_os = "linux", windows))]
    const PAUSE: Duration = Duration::from_millis(60);
    /// Fixed (test): how long a surface that is to stay is looked at.
    #[cfg(any(target_os = "linux", windows))]
    const REST: Duration = Duration::from_millis(500);

    #[cfg(any(target_os = "linux", windows))]
    fn stays(ui: &SystemUi, id: u64, what: &str) -> Result<(), String> {
        std::thread::sleep(REST);
        (ui.popup(id).is_some())
            .then_some(())
            .ok_or_else(|| format!("{what}: it closed"))
    }

    #[cfg(any(target_os = "linux", windows))]
    fn closes(ui: &SystemUi, id: u64, what: &str) -> Result<(), String> {
        until(what, || ui.popup(id).is_none())
    }

    #[cfg(any(target_os = "linux", windows))]
    fn focused(client: &WindowClient, window: WindowId) -> Result<(), String> {
        until("the window has the focus", || has_focus(client, window))
    }

    #[cfg(any(target_os = "linux", windows))]
    fn moves(client: &WindowClient, window: WindowId, to: [i32; 2]) -> Result<(), String> {
        client
            .request_changes(window, &[t3dd_platform::WindowChange::Position(to)])
            .map_err(|error| format!("{error:?}"))?;
        until("the window moves", || {
            let view = client.window(window);
            view.is_ok_and(|view| view.position_px == to)
        })?;
        // The main thread reads its new place at its next turn.
        std::thread::sleep(REST);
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

        /// Presses in the only window of the test, as a person does to work in it: Windows may
        /// open a window behind the program in use, and then refuses to put it in front.
        pub(super) fn takes_the_keyboard(
            client: &WindowClient,
            owner: WindowId,
        ) -> Result<(), String> {
            let hand = Hand::over_title("header").ok_or("the window of the test")?;
            until("a press gives the keyboard to the window", || {
                if has_focus(client, owner) {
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

            // Its owner minimised closes the list, and brings none of the hidden windows back with it.
            // Fault seen failing: Windows left to show again what it hid with the owner.
            let (list, _) = raised(ui, client, owner, button)?;
            let minimised = |on| {
                client
                    .request_changes(owner, &[WindowChange::Minimized(on)])
                    .map_err(|error| format!("{error:?}"))
            };
            minimised(true)?;
            closes(ui, list, "its owner minimised closes the surface")?;
            // The loop asks to hide it at its next turn.
            std::thread::sleep(REST);
            minimised(false)?;
            until("the owner is given back", || {
                let view = client.window(owner);
                view.is_ok_and(|view| view.visible && !view.minimized)
            })?;
            std::thread::sleep(REST);
            if hand.surface().is_some() {
                return Err("a closed surface came back with its owner".to_owned());
            }
            // Asked by the program and not by the person, it may come back behind the one in use.
            takes_the_keyboard(client, owner)?;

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

    /// What X11 alone does otherwise: the surfaces are out of the hands of the manager of the windows.
    #[cfg(target_os = "linux")]
    mod under_x11 {
        use t3dd_platform::{
            ChildRole, ChildWindow, RaisedSide, WindowChange, WindowMode, WindowPlace,
            WindowPlacement, WindowSpec,
        };
        use x11rb::COPY_FROM_PARENT;
        use x11rb::properties::{WmSizeHints, WmSizeHintsSpecification};
        use x11rb::protocol::xproto::{
            AtomEnum, ConnectionExt as _, CreateWindowAux, MapState, PropMode, WindowClass,
        };
        use x11rb::wrapper::ConnectionExt as _;

        use super::*;
        use crate::x11_server::{Done, MAIN_BUTTON, Server};

        /// Fixed (test): the button of the pointer a turn of the wheel down is.
        const WHEEL_DOWN: u8 = 5;
        /// Fixed (test): where the owner is put, and the size `hosted` gives it.
        const PLACE: [i32; 2] = [60, 60];
        const OWNER_SIZE: [u16; 2] = [640, 480];
        /// Fixed (test): the button the lists hang under, in the owner.
        const BUTTON: Rect = Rect::of([20.0, 20.0, 100.0, 20.0]);
        /// Fixed (test): a place of the owner no list covers, from its corner.
        const CLEAR: [i16; 2] = [500, 440];
        /// Fixed (test): how thick the bar of the test is, at the bottom of the screen.
        const BAR: u16 = 100;

        impl Server {
            /// Goes to `at` of the screen, one pixel aside first: a pointer already there makes no event.
            fn goes(&self, at: [i16; 2]) -> Done<()> {
                for aside in [1, 0] {
                    self.points_at([at[0] + aside, at[1]])?;
                    std::thread::sleep(PAUSE);
                }
                Ok(())
            }

            fn clicks(&self, button: u8, at: [i16; 2]) -> Done<()> {
                self.goes(at)?;
                for down in [true, false] {
                    self.button(button, down)?;
                    std::thread::sleep(PAUSE);
                }
                Ok(())
            }

            /// Presses in the surface of `owner` at `placed`: the focus never leaves the owner.
            fn presses_in(
                &self,
                client: &WindowClient,
                owner: WindowId,
                placed: &RaisedWindowPlaced,
            ) -> Done<()> {
                self.goes(centre(placed))?;
                self.button(MAIN_BUTTON, true)?;
                let kept = keeps_focus(client, owner);
                self.button(MAIN_BUTTON, false)?;
                kept.then_some(())
                    .ok_or_else(|| "a press in the surface took the keyboard".into())
            }

            /// Waits until the surface is shown at `placed`: a window the manager does not list. The engine
            /// says it shown once it asked it of the server, which does it after, and may answer the
            /// test, another of its programs, before. Fault seen failing: one look alone.
            fn surface(&self, placed: &RaisedWindowPlaced) -> Done<u32> {
                let mut read = Err("the surface was not looked for".into());
                until("the surface is on the screen", || {
                    read = self.surface_at(&placed.rect_px);
                    read.is_ok()
                })
                .map_err(|error| format!("{error}: {:?}", placed.rect_px))?;
                read
            }

            /// The surface shown at `rect` of the screen now.
            fn surface_at(&self, rect: &Rect) -> Done<u32> {
                for window in self.x11.query_tree(self.root)?.reply()?.children {
                    // One gone meanwhile is not it.
                    let Ok(read) = self.x11.get_window_attributes(window)?.reply() else {
                        continue;
                    };
                    let Ok((corner, size)) = self.frame_of(window) else {
                        continue;
                    };
                    let [left, top] = corner.map(f64::from);
                    let [width, height] = size.map(f64::from);
                    let frame = Rect::of([left, top, width, height]);
                    if read.override_redirect
                        && read.map_state == MapState::VIEWABLE
                        && frame.near(rect, 1.0)
                    {
                        return Ok(window);
                    }
                }
                Err(format!("no surface at {rect:?}").into())
            }

            /// Where `window`, or the frame of the manager around it, is in the stack of the screen: the
            /// highest number is on top.
            fn height(&self, mut window: u32) -> Done<usize> {
                loop {
                    let tree = self.x11.query_tree(window)?.reply()?;
                    if tree.parent == self.root {
                        break;
                    }
                    window = tree.parent;
                }
                let order = self.x11.query_tree(self.root)?.reply()?.children;
                let at = order.iter().position(|&one| one == window);
                at.ok_or_else(|| "a window out of the screen".into())
            }

            /// Waits until `windows` are in this order, from the bottom to the top.
            fn stacked(&self, what: &str, windows: &[u32]) -> Done<()> {
                let read = || -> Done<Vec<usize>> {
                    windows.iter().map(|&window| self.height(window)).collect()
                };
                let sorted = || read().is_ok_and(|heights| heights.is_sorted());
                until(what, sorted).map_err(|error| format!("{error}: {:?}", read()).into())
            }

            /// Waits until the manager lists no window.
            fn lists_none(&self) -> Done<()> {
                until("the manager lists no window", || {
                    self.clients().is_ok_and(|clients| clients.is_empty())
                })?;
                Ok(())
            }

            /// Waits until the manager lists a window that is not in `before`.
            fn new_client(&self, before: &[u32]) -> Done<u32> {
                let mut found = None;
                until("the manager lists the window", || {
                    let clients = self.clients().unwrap_or_default();
                    found = clients.into_iter().find(|one| !before.contains(one));
                    found.is_some()
                })?;
                Ok(found.ok_or("a window")?)
            }

            /// A window of another program, shown at `area`, after `with` told the manager of it.
            fn program(
                &self,
                [left, top, width, height]: [u16; 4],
                with: impl FnOnce(u32) -> Done<()>,
            ) -> Done<u32> {
                let window = x11rb::connection::Connection::generate_id(&self.x11)?;
                let [x, y] = [left, top].map(|at| at as i16);
                let (class, aux) = (WindowClass::INPUT_OUTPUT, CreateWindowAux::new());
                let depth = COPY_FROM_PARENT as u8;
                self.x11
                    .create_window(
                        depth, window, self.root, x, y, width, height, 0, class, 0, &aux,
                    )?
                    .check()?;
                let chosen = WmSizeHintsSpecification::UserSpecified;
                let hints = WmSizeHints {
                    position: Some((chosen, x.into(), y.into())),
                    ..WmSizeHints::new()
                };
                hints.set_normal_hints(&self.x11, window)?.check()?;
                with(window)?;
                self.x11.map_window(window)?.check()?;
                Ok(window)
            }
        }

        fn centre(placed: &RaisedWindowPlaced) -> [i16; 2] {
            placed.rect_px.centre().map(|part| part.round() as i16)
        }

        /// What was asked, or its refusal in words.
        fn asked<T, E: core::fmt::Debug>(answer: Result<T, E>) -> Done<T> {
            answer.map_err(|error| format!("{error:?}").into())
        }

        /// A window of the program at [`PLACE`], with the focus, and its number.
        fn owner(
            hosted: &mut Hosted,
            client: &WindowClient,
            server: &Server,
        ) -> Done<(WindowId, u32)> {
            let before = server.clients()?;
            let window = hosted.window(WindowHeader::Own);
            let number = server.new_client(&before)?;
            moves(client, window, PLACE)?;
            focused(client, window)?;
            Ok((window, number))
        }

        /// Waits until the manager of the windows takes a window in hand: it says its name before it does,
        /// and a window shown meanwhile may never get the keyboard. The window of the trial goes at once.
        pub(super) fn waits_for_the_manager() -> Done<()> {
            let server = Server::new()?;
            let trial = server.program([0, 0, 100, 100], |_| Ok(()))?;
            until("a manager of the windows runs", || {
                // Asked again: the first time may have been before it listened.
                let shown = server.x11.map_window(trial).map(|asked| asked.check());
                matches!(shown, Ok(Ok(())))
                    && (server.clients()).is_ok_and(|clients| clients.contains(&trial))
            })?;
            server.x11.destroy_window(trial)?.check()?;
            server.lists_none()
        }

        /// Presses in `window`, the only one the manager lists, until it has the keyboard, as a person does.
        pub(super) fn takes_the_keyboard(client: &WindowClient, window: WindowId) -> Done<()> {
            let server = Server::new()?;
            until("the window pressed has the focus", || {
                if has_focus(client, window) {
                    return true;
                }
                // The window before may still be listed, and gone.
                if let Ok([one]) = server.clients().as_deref()
                    && let Ok(([left, top], _)) = server.frame_of(*one)
                {
                    let pressed = server.clicks(MAIN_BUTTON, [left + CLEAR[0], top + CLEAR[1]]);
                    return pressed.is_ok() && has_focus(client, window);
                }
                false
            })
            .map_err(|error| format!("{error}: listed {:?}", server.clients()))?;
            // The last press is read before a surface is raised.
            std::thread::sleep(REST);
            Ok(())
        }

        /// `last` is the window of what went before.
        pub(super) fn drive(
            hosted: &mut Hosted,
            ui: &SystemUi,
            client: &WindowClient,
            last: WindowId,
        ) -> Done<()> {
            let server = Server::new()?;
            asked(client.request_destroy(last))?;
            until("the window before goes", || client.window(last).is_err())?;
            server.lists_none()?;
            let (owner, number) = owner(hosted, client, &server)?;
            let clear = [PLACE[0] as i16 + CLEAR[0], PLACE[1] as i16 + CLEAR[1]];
            closes_by_the_hand(ui, client, &server, (owner, clear))?;
            keeps_clear_of_a_bar(ui, client, &server, owner)?;
            leaves_the_other_programs(ui, client, &server, (owner, number))?;
            goes_with_its_desktop(ui, client, &server, (owner, number))?;
            stays_over_a_palette(hosted, ui, client, &server, (owner, number))?;
            changes_owner(hosted, ui, client, &server, owner)
        }

        /// A press in the list and the wheel over it keep it, the keyboard never leaves its owner; a press
        /// or the wheel elsewhere closes it; the pointer goes through a bubble.
        fn closes_by_the_hand(
            ui: &SystemUi,
            client: &WindowClient,
            server: &Server,
            (owner, clear): (WindowId, [i16; 2]),
        ) -> Done<()> {
            let (list, placed) = raised(ui, client, owner, BUTTON)?;
            server.presses_in(client, owner, &placed)?;
            server.clicks(WHEEL_DOWN, centre(&placed))?;
            stays(ui, list, "pressed, then the wheel turned in it")?;
            server.clicks(MAIN_BUTTON, clear)?;
            closes(ui, list, "a press elsewhere closes the surface")?;

            let (list, _) = raised(ui, client, owner, BUTTON)?;
            server.clicks(WHEEL_DOWN, clear)?;
            closes(ui, list, "the wheel elsewhere closes the surface")?;

            let mut request = RaisedWindowRequest::new(owner, BUTTON, [200, 100]);
            request.passes_pointer = true;
            let (bubble, placed) = asked(ui.open_popup(request))?;
            in_place(client, &placed)?;
            server.clicks(MAIN_BUTTON, centre(&placed))?;
            closes(ui, bubble, "the press goes through the bubble")?;
            Ok(())
        }

        /// A bar of the desktop comes at the bottom of the screen: a list that had room under its button
        /// goes above it. Fault seen failing: the work area not read.
        fn keeps_clear_of_a_bar(
            ui: &SystemUi,
            client: &WindowClient,
            server: &Server,
            owner: WindowId,
        ) -> Done<()> {
            let ([_, _], [width, height]) = server.frame_of(server.root)?;
            let top = i32::from(height - BAR - OWNER_SIZE[1]);
            moves(client, owner, [PLACE[0], top])?;
            // It would end between the bar and the end of the screen.
            let button = Rect::of([20.0, 210.0, 100.0, 20.0]);
            let (list, placed) = raised(ui, client, owner, button)?;
            if placed.side != RaisedSide::Below {
                return Err(format!("room for the list under its button: {placed:?}").into());
            }
            asked(ui.close_popup(list))?;

            let area = [0, height - BAR, width, BAR];
            let bar = server.program(area, |bar| {
                let kind = server.atom("_NET_WM_WINDOW_TYPE")?;
                let dock = [server.atom("_NET_WM_WINDOW_TYPE_DOCK")?];
                let strut = server.atom("_NET_WM_STRUT_PARTIAL")?;
                let end = u32::from(width) - 1;
                let reserved = [0, 0, 0, u32::from(BAR), 0, 0, 0, 0, 0, 0, 0, end];
                let (atom, cardinal) = (AtomEnum::ATOM, AtomEnum::CARDINAL);
                let x11 = &server.x11;
                let mode = PropMode::REPLACE;
                x11.change_property32(mode, bar, kind, atom, &dock)?
                    .check()?;
                x11.change_property32(mode, bar, strut, cardinal, &reserved)?
                    .check()?;
                Ok(())
            })?;
            std::thread::sleep(REST);
            // The first one opened reads the bar, and is placed again.
            let (list, _) =
                asked(ui.open_popup(RaisedWindowRequest::new(owner, button, [200, 300])))?;
            let above = || {
                ui.popup(list).filter(|placed| {
                    placed.side == RaisedSide::Above
                        && placed.rect_px.bottom() <= f64::from(height - BAR)
                })
            };
            until("the list goes above its button", || above().is_some())
                .map_err(|error| format!("{error}: {:?}", ui.popup(list)))?;
            in_place(client, &above().ok_or("the list")?)?;
            asked(ui.close_popup(list))?;
            server.x11.destroy_window(bar)?.check()?;
            moves(client, owner, PLACE)?;
            Ok(())
        }

        /// Another program in use closes a list. A chooser of colours stays, over its owner and under
        /// that program; it comes back over all with its owner. Faults seen failing: the surfaces left to
        /// the level the manager gives; the program always said in use.
        fn leaves_the_other_programs(
            ui: &SystemUi,
            client: &WindowClient,
            server: &Server,
            (owner, number): (WindowId, u32),
        ) -> Done<()> {
            let mut request = RaisedWindowRequest::new(owner, BUTTON, [200, 300]);
            request.stays_open = true;
            let (colours, placed) = asked(ui.open_popup(request))?;
            in_place(client, &placed)?;
            let chooser = server.surface(&placed)?;
            let aside = Rect::of([400.0, 20.0, 100.0, 20.0]);
            let (list, _) = raised(ui, client, owner, aside)?;
            // Over a part of the chooser and of the owner, whose bottom stays in sight.
            let area = [150, 150, 800, 200];
            let program = server.program(area, |_| Ok(()))?;
            server.new_client(&[number])?;
            until("the other program is shown", || {
                server.height(program).is_ok()
            })?;
            let (corner, _) = server.frame_of(program)?;
            server.clicks(MAIN_BUTTON, [corner[0] + 700, corner[1] + 100])?;
            closes(ui, list, "another program in use closes the surface")?;
            let under = [number, chooser, program];
            server.stacked("the chooser goes under the other program", &under)?;
            stays(ui, colours, "a chooser, the person in another program")?;

            server.clicks(
                MAIN_BUTTON,
                [PLACE[0] as i16 + 10, PLACE[1] as i16 + CLEAR[1]],
            )?;
            focused(client, owner)?;
            let over = [program, number, chooser];
            server.stacked("the chooser comes back with its owner", &over)?;
            stays(ui, colours, "a chooser, its owner pressed")?;
            asked(ui.close_popup(colours))?;
            server.x11.destroy_window(program)?.check()?;
            Ok(())
        }

        /// A chooser of colours goes out of sight with its window as the person shows another desktop, and
        /// comes back with it, over it. A bubble opened meanwhile waits for that return to be shown. Fault
        /// seen failing: the desktop shown not watched.
        fn goes_with_its_desktop(
            ui: &SystemUi,
            client: &WindowClient,
            server: &Server,
            (owner, number): (WindowId, u32),
        ) -> Done<()> {
            focused(client, owner)?;
            let mut request = RaisedWindowRequest::new(owner, BUTTON, [200, 300]);
            request.stays_open = true;
            let (colours, placed) = asked(ui.open_popup(request))?;
            in_place(client, &placed)?;
            let chooser = server.surface(&placed)?;
            let desktops = server.atom("_NET_NUMBER_OF_DESKTOPS")?;
            let two = || {
                let now = server.words(server.root, desktops);
                now.is_some_and(|now| now.first().is_some_and(|&count| count >= 2))
            };
            if !two() {
                server.asks_manager(server.root, "_NET_NUMBER_OF_DESKTOPS", [2, 0, 0, 0, 0])?;
            }
            until("the manager has two desktops", two)?;
            let mut bubble = None;
            let [x, y, width, height] = [320_u16, 260, 60, 40];
            let bubble_rect = Rect::of([x, y, width, height].map(f64::from));
            for (desktop, in_sight) in [(1, false), (0, true)] {
                server.asks_manager(
                    server.root,
                    "_NET_CURRENT_DESKTOP",
                    [desktop, x11rb::CURRENT_TIME, 0, 0, 0],
                )?;
                until("the chooser follows its desktop", || {
                    server.surface_at(&placed.rect_px).is_ok() == in_sight
                })
                .map_err(|error| {
                    format!("{error}: {desktop}, {:?}", client.window(placed.window))
                })?;
                stays(ui, colours, "a chooser, another desktop shown")?;
                if in_sight {
                    until("the bubble is shown with its window", || {
                        server.surface_at(&bubble_rect).is_ok()
                    })?;
                } else {
                    let opened = asked(client.request_create(&WindowSpec {
                        title: "bubble".into(),
                        size_px: Some([width.into(), height.into()]),
                        mode: WindowMode::Windowed,
                        decorations: false,
                        header: WindowHeader::System,
                        ime: false,
                        placement: WindowPlacement {
                            place: Some(WindowPlace::Desktop([x.into(), y.into()])),
                            child: Some(ChildWindow {
                                parent: owner,
                                role: ChildRole::Tooltip,
                            }),
                            ..WindowPlacement::default()
                        },
                    }))?;
                    bubble = Some(opened);
                    until("the bubble is made", || {
                        client.window(opened).is_ok_and(|view| view.created)
                    })?;
                    std::thread::sleep(REST);
                    if server.surface_at(&bubble_rect).is_ok() {
                        return Err("a bubble floats alone on another desktop".into());
                    }
                }
            }
            let bubble = bubble.ok_or("a bubble")?;
            asked(client.request_destroy(bubble))?;
            until("the bubble closes", || client.window(bubble).is_err())?;
            server.stacked("the chooser is over its window again", &[number, chooser])?;
            let clear = [PLACE[0] as i16 + CLEAR[0], PLACE[1] as i16 + CLEAR[1]];
            if !has_focus(client, owner) {
                server.clicks(MAIN_BUTTON, clear)?;
            }
            focused(client, owner)?;
            asked(ui.close_popup(colours))?;
            Ok(())
        }

        /// A chooser raised over a palette stays over it, and over the main window, as the person goes to
        /// another program: the manager puts its windows in order after the engine put the chooser. Fault
        /// seen failing: the order of the windows not watched.
        fn stays_over_a_palette(
            hosted: &mut Hosted,
            ui: &SystemUi,
            client: &WindowClient,
            server: &Server,
            (owner, number): (WindowId, u32),
        ) -> Done<()> {
            let before = server.clients()?;
            let palette = asked(client.request_create(&WindowSpec {
                title: "palette".into(),
                size_px: Some([400, 300]),
                mode: WindowMode::Windowed,
                decorations: false,
                header: WindowHeader::Own,
                ime: false,
                placement: WindowPlacement {
                    place: Some(WindowPlace::Desktop([100, 100])),
                    child: Some(ChildWindow {
                        parent: owner,
                        role: ChildRole::Palette,
                    }),
                    ..WindowPlacement::default()
                },
            }))?;
            hosted.opens(palette);
            let palette_number = server.new_client(&before)?;
            // The manager puts it somewhere as it opens, and a surface closes as its window moves: this
            // move is the last, read before the chooser is raised.
            moves(client, palette, [110, 110])?;
            std::thread::sleep(REST);
            let mut request = RaisedWindowRequest::new(palette, BUTTON, [200, 200]);
            request.stays_open = true;
            // Refused until the palette is seen shown.
            let mut opened = None;
            until("the chooser is raised over the palette", || {
                opened = ui.open_popup(request).ok();
                opened.is_some()
            })?;
            let (colours, placed) = opened.ok_or("a chooser")?;
            in_place(client, &placed)?;
            let chooser = server.surface(&placed)?;
            let listed = server.clients()?;
            let program = server.program([150, 150, 800, 200], |_| Ok(()))?;
            server.new_client(&listed)?;
            until("the other program is shown", || {
                server.height(program).is_ok()
            })?;
            let (corner, _) = server.frame_of(program)?;
            server.clicks(MAIN_BUTTON, [corner[0] + 700, corner[1] + 100])?;
            // Twice, the second after all the manager had to do. The palette itself goes under the
            // ordinary windows, the one it is over comprised where the manager puts it so (openbox).
            for _ in 0..2 {
                server.stacked("over the window", &[number, chooser, program])?;
                server.stacked("over the palette", &[palette_number, chooser])?;
                std::thread::sleep(REST);
            }
            stays(ui, colours, "a chooser over a palette")?;
            server.x11.destroy_window(program)?.check()?;
            asked(client.request_destroy(palette))?;
            closes(ui, colours, "the palette closes its chooser")?;
            until("the palette closes", || client.window(palette).is_err())?;
            let clear = [PLACE[0] as i16 + CLEAR[0], PLACE[1] as i16 + CLEAR[1]];
            until("the owner has the focus again", || {
                has_focus(client, owner) || {
                    let pressed = server.clicks(MAIN_BUTTON, clear);
                    pressed.is_ok() && has_focus(client, owner)
                }
            })?;
            Ok(())
        }

        /// A window of the pool, made over `first`, is raised over another window: it is tied to that
        /// one, stays when `first` goes, and closes as the other is minimised. Fault seen failing: the
        /// window still tied to its first owner.
        fn changes_owner(
            hosted: &mut Hosted,
            ui: &SystemUi,
            client: &WindowClient,
            server: &Server,
            first: WindowId,
        ) -> Done<()> {
            let (second, number) = owner(hosted, client, server)?;
            let (list, placed) = raised(ui, client, second, BUTTON)?;
            let surface = server.surface(&placed)?;
            let over = server.words(surface, AtomEnum::WM_TRANSIENT_FOR.into());
            if over.as_deref() != Some(&[number]) {
                return Err(format!("the surface is said over {over:?}, not {number}").into());
            }
            server.stacked("in front of its new owner", &[number, surface])?;
            server.presses_in(client, second, &placed)?;
            asked(client.request_destroy(first))?;
            until("the first window closes", || client.window(first).is_err())?;
            stays(ui, list, "its first owner gone")?;
            asked(client.request_changes(second, &[WindowChange::Minimized(true)]))?;
            closes(ui, list, "its owner minimised closes the surface")?;
            until("no surface stays on the screen", || {
                server.surface_at(&placed.rect_px).is_err()
            })?;
            eprintln!("{}", hosted.call("system_ui.popup.list", "{}"));
            eprintln!("{}", hosted.call("system_ui.status", "{}"));
            Ok(())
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
    all(
        debug_assertions,
        any(target_os = "macos", target_os = "linux", windows)
    ),
    real_window::run
);
