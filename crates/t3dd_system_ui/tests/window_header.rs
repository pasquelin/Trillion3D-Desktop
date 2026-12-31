//! The header of a real window, with the buttons of the system on it, without the harness: the
//! windows of the system live on the main thread
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/403-fenetre-en-tete/001-fenetre-en-tete.md`).
//!
//! **Run only when asked**: it opens windows, takes one to full screen and back, then two at once,
//! each state seen to last longer than the animation of the system. To run it, on a machine with a screen:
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
    use std::time::{Duration, Instant};

    use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};
    use t3dd_base::{HostKind, HostSet};
    use t3dd_module::PresentModule;
    use t3dd_platform::test_support::outcome::Ran;
    use t3dd_platform::test_support::{WINDOW_LOOP_NOT_ASKED, window_loop_tests_asked};
    use t3dd_platform::winit_backend::WinitBackend;
    use t3dd_platform::{
        SystemButtonsRow, WindowChange, WindowClient, WindowHeader, WindowId, WindowMode,
    };
    use t3dd_system_ui::{
        ButtonsPlace, FullScreenBar, FullScreenSettings, SystemButtonsState, SystemUi, system_ui,
    };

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
    /// Fixed (test): the row of the second window, and the wrong place of the first: what
    /// [`on_row`] must tell from [`ROW`].
    const OTHER_ROW: SystemButtonsRow = SystemButtonsRow {
        top_pt: 14.0,
        ..ROW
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

    /// Whether the buttons are on `row`, under the band kept free above it: their first one at its
    /// margin, all of them centred in it.
    fn on_row(said: &SystemButtonsState, row: &SystemButtonsRow) -> bool {
        let band_pt = said.top_band.map_or(0.0, |band| band.pt);
        said.rect_pt.is_some_and(|rect| {
            let middle = rect.top + rect.height / 2.0;
            (middle - (band_pt + row.top_pt + row.height_pt / 2.0)).abs() <= NEAR_PT
                && (rect.left - row.left_pt).abs() <= NEAR_PT
        })
    }

    /// Fixed (test): how long a state lasts to be the one the animation of the full screen ends in,
    /// which takes half a second to a second; and the longest wait for it.
    const LASTS: Duration = Duration::from_secs(2);
    const LASTS_WITHIN: Duration = Duration::from_secs(10);

    /// The buttons of `window` once `held` said yes without a break for [`LASTS`]: the time it took
    /// from `asked` on, written out.
    fn lasting(
        ui: &SystemUi,
        window: WindowId,
        (what, asked): (&str, Instant),
        held: impl Fn(&SystemButtonsState) -> bool,
    ) -> Result<Duration, String> {
        let mut since = None;
        let came = until_within(LASTS_WITHIN, TEST_PAUSE, &mut || {
            if !held(&ui.buttons(window)) {
                since = None;
                return false;
            }
            since.get_or_insert_with(Instant::now).elapsed() >= LASTS
        });
        let said = ui.buttons(window);
        let after = since.map(|since| since.duration_since(asked));
        eprintln!("{what}, there {after:?} after it was asked: {said:?}");
        after
            .filter(|_| came)
            .ok_or_else(|| format!("{what} does not last: {said:?}"))
    }

    /// Whether the buttons are at the same place in both.
    fn same_place(one: &SystemButtonsState, other: &SystemButtonsState) -> bool {
        let near = |one: f64, other: f64| (one - other).abs() <= NEAR_PT;
        one.rect_pt.zip(other.rect_pt).is_some_and(|(one, other)| {
            near(one.left, other.left)
                && near(one.top, other.top)
                && near(one.width, other.width)
                && near(one.height, other.height)
        })
    }

    /// Whether the buttons are on `row`, out of the full screen.
    fn placed_on(said: &SystemButtonsState, row: &SystemButtonsRow) -> bool {
        said.place == ButtonsPlace::Placed && on_row(said, row)
    }

    /// Whether the header is held whole in full screen, its buttons on `row`, the title bar of the
    /// system hidden.
    fn held_on(said: &SystemButtonsState, row: &SystemButtonsRow) -> bool {
        said.place == ButtonsPlace::FullScreen
            && said.bar == Some(FullScreenBar::Hidden)
            && on_row(said, row)
    }

    /// The row of `window` asked by the command.
    fn ask_row(hosted: &mut Hosted, window: WindowId, row: &SystemButtonsRow) {
        let asked = format!(
            ",\"top_pt\":{},\"height_pt\":{},\"left_pt\":{}",
            row.top_pt, row.height_pt, row.left_pt
        );
        hosted.call("system_ui.buttons.set", &args(window, &asked));
    }

    /// The whole life of a header, by the thread of the test.
    fn drive(client: WindowClient) -> Result<(), String> {
        let mut hosted = Hosted::new(&SYSTEM_UI, client.clone(), &[]);
        let ui = system_ui(&hosted.world).ok_or("the module runs")?;
        let window = hosted.window(WindowHeader::Own);
        let change = |change: WindowChange| {
            client
                .request_changes(window, &[change])
                .map_err(|error| format!("{error:?}"))
        };
        let until = |what: &str, done: &dyn Fn() -> bool| {
            until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || done())
                .then_some(())
                .ok_or_else(|| what.to_owned())
        };
        buttons(&ui, window, "as opened", |said| {
            said.place == ButtonsPlace::System
        })?;
        ask_row(&mut hosted, window, &ROW);
        let placed = buttons(&ui, window, "on the row", |said| placed_on(said, &ROW))?;
        change(WindowChange::Size([900, 600]))?;
        until("the window takes its size", &|| {
            client
                .window(window)
                .is_ok_and(|view| view.size_px == [900, 600])
        })?;
        std::thread::sleep(TEST_PAUSE);
        let after = buttons(&ui, window, "resized", |said| placed_on(said, &ROW))?;
        if !same_place(&after, &placed) {
            return Err(format!("the size moved the buttons: {after:?}"));
        }
        // The system may take no notice of one exit, not of two on end: an exit whose first order is
        // always lost is a defect, which the order sent again would hide.
        if full_screen(&mut hosted, &ui, window, &change)? > 0
            && full_screen(&mut hosted, &ui, window, &change)? > 0
        {
            return Err("the first order of the exit was ignored twice on end".to_owned());
        }
        let back = buttons(&ui, window, "back from the full screen", |said| {
            placed_on(said, &ROW)
        })?;
        if !same_place(&back, &placed) {
            return Err(format!("the full screen moved the buttons: {back:?}"));
        }
        beside_another(&mut hosted, &ui, window)?;
        two_at_once(&mut hosted, &ui, window)?;
        hosted.call("system_ui.buttons.set", &args(window, ""));
        buttons(&ui, window, "given back", |said| {
            said.place == ButtonsPlace::System
        })?;
        client
            .request_destroy(window)
            .map_err(|error| format!("{error:?}"))?;
        until("the window closes", &|| client.window(window).is_err())
    }

    /// A second window takes the focus of `window`, its buttons on a row of its own, then closes:
    /// those of `window` stay on theirs.
    fn beside_another(hosted: &mut Hosted, ui: &SystemUi, window: WindowId) -> Result<(), String> {
        let client = hosted.client.clone();
        let other = hosted.window(WindowHeader::Own);
        ask_row(hosted, other, &OTHER_ROW);
        buttons(ui, other, "the second window", |said| {
            placed_on(said, &OTHER_ROW)
        })?;
        let lost = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            client.window(window).is_ok_and(|view| !view.focused)
                && client.window(other).is_ok_and(|view| view.focused)
        });
        if !lost {
            return Err("the second window takes the focus".to_owned());
        }
        buttons(ui, window, "without the focus", |said| {
            placed_on(said, &ROW)
        })?;
        client
            .request_destroy(other)
            .map_err(|error| format!("{error:?}"))?;
        let closed = until_within(TEST_WAIT_LIMIT, TEST_PAUSE, &mut || {
            client.window(other).is_err()
        });
        if !closed {
            return Err("the second window closes".to_owned());
        }
        buttons(ui, window, "alone again", |said| placed_on(said, &ROW)).map(drop)
    }

    /// The full screen entered then left: the header held on its row in between, for longer than the
    /// animation, then back on the row of the window. The orders of the exit the system ignored.
    fn full_screen(
        hosted: &mut Hosted,
        ui: &SystemUi,
        window: WindowId,
        change: &dyn Fn(WindowChange) -> Result<(), String>,
    ) -> Result<u32, String> {
        let ignored_before = exits_ignored(hosted)?;
        let asked = Instant::now();
        change(WindowChange::Mode(WindowMode::Borderless { display: None }))?;
        lasting(ui, window, ("in full screen", asked), |said| {
            held_on(said, &ROW)
        })?;
        // The buttons put on a wrong place are seen there: the check above can be red.
        ask_row(hosted, window, &OTHER_ROW);
        let wrong = buttons(ui, window, "in full screen, misplaced", |said| {
            held_on(said, &OTHER_ROW)
        })?;
        if held_on(&wrong, &ROW) {
            return Err(format!("buttons misplaced are taken as placed: {wrong:?}"));
        }
        ask_row(hosted, window, &ROW);
        buttons(ui, window, "in full screen again", |said| {
            held_on(said, &ROW)
        })?;
        let asked = Instant::now();
        change(WindowChange::Mode(WindowMode::Windowed))?;
        // The place out of the full screen is said only once the library of windows says that the
        // exit ended.
        let took = lasting(ui, window, ("out of the full screen", asked), |said| {
            placed_on(said, &ROW)
        })?;
        // The system may take no notice of an exit: it is then sent again, once its wait is over and
        // never before. One it took is not counted: `an_exit_the_system_took_is_not_counted_ignored`.
        let ignored = exits_ignored(hosted)?.saturating_sub(ignored_before);
        let wait = Duration::from_millis(FullScreenSettings::EXIT_ANSWER_WAIT_MS_DEFAULT);
        if wait.saturating_mul(ignored) > took {
            return Err(format!(
                "the exit was sent again before its wait: {ignored} times in {took:?}"
            ));
        }
        Ok(ignored)
    }

    /// The orders of an exit the system took no notice of since the module started.
    fn exits_ignored(hosted: &mut Hosted) -> Result<u32, String> {
        let status = hosted.call("system_ui.status", "{}");
        eprintln!("{status}");
        status
            .split_once("\"full_screen_exits_ignored\":\"")
            .and_then(|(_, rest)| rest.split_once('"'))
            .and_then(|(count, _)| count.parse().ok())
            .ok_or_else(|| format!("no count of the exits ignored: {status}"))
    }

    /// Two windows asked for the full screen at once: the system animates one at a time, and each ends
    /// in it; then both leave it.
    fn two_at_once(hosted: &mut Hosted, ui: &SystemUi, window: WindowId) -> Result<(), String> {
        let client = hosted.client.clone();
        let other = hosted.window(WindowHeader::Own);
        ask_row(hosted, other, &OTHER_ROW);
        buttons(ui, other, "the window beside", |said| {
            placed_on(said, &OTHER_ROW)
        })?;
        let both = [(window, &ROW), (other, &OTHER_ROW)];
        let ask = |id: WindowId, mode: WindowMode| {
            client
                .request_changes(id, &[WindowChange::Mode(mode)])
                .map_err(|error| format!("{error:?}"))
        };
        let asked = Instant::now();
        for (id, _) in both {
            ask(id, WindowMode::Borderless { display: None })?;
        }
        for (id, row) in both {
            lasting(ui, id, ("in full screen, both asked", asked), |said| {
                held_on(said, row)
            })?;
        }
        for (id, row) in both {
            let asked = Instant::now();
            ask(id, WindowMode::Windowed)?;
            lasting(ui, id, ("out of it, one after the other", asked), |said| {
                placed_on(said, row)
            })?;
        }
        client
            .request_destroy(other)
            .map_err(|error| format!("{error:?}"))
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
