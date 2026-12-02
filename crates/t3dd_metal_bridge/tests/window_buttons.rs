//! The tests of the buttons of the system in a row of the header (F35), in real windows, without
//! the harness (`docs/design/presentation.md` 15.9).
//!
//! AppKit and the loop of events of winit need the main thread, and the standard harness runs each
//! test on a thread of its own: this binary's `main` runs on the main thread of the process. Its
//! windows are made by winit, with the options of the window of the editor (a transparent title
//! bar, the title hidden, the content under the bar); the window of AppKit is found among the
//! windows of the application, by comparing the address of its content view with the pointer of
//! the handle, never reading the pointer: the binary holds no `unsafe` (15.6). The frames are read
//! by the test itself, never from the answer of the function alone.
//!
//! It says the name and the result of each test, its notes (what AppKit did), then the counts
//! passed and skipped; it ends in failure at the first failure. It takes the arguments of a run of
//! the tests: a filter of names, `--exact`, `--list`, `--ignored` (it has no ignored test: it runs
//! nothing), `--include-ignored`, `--shown`; `--nocapture`, `--quiet` and `--test-threads` taken
//! without effect; any other argument is refused by its name. Without a screen, every test says
//! "skipped".
//!
//! **The windows are hidden by default**: never shown, made by an application of the background
//! (no icon in the dock, no menu bar, never brought to the front), so that a run of the tests puts
//! nothing on the screen of the person working on the machine. The place of the buttons, their
//! frames, the hit test and a resizing are read on a hidden window. The tests that need a window on
//! the screen (the focus, a sheet, full screen) say "skipped" then; `--shown` shows the windows and
//! runs them, a pass to make when the person at the machine expects it. Each window lives only for
//! its test; every wait has its bound, and the bound is a failure.

#[cfg(target_os = "macos")]
mod apple {
    use core::ffi::c_void;
    use core::time::Duration;
    use std::panic::AssertUnwindSafe;
    use std::time::Instant;

    use objc2::rc::Retained;
    use objc2_app_kit::{
        NSAlert, NSApplication, NSScreen, NSView, NSWindow, NSWindowButton, NSWindowStyleMask,
    };
    use objc2_foundation::{NSPoint, NSRect};
    use t3dd_metal_bridge::{
        BridgeError, ButtonRow, ButtonsPlacement, MainThreadMarker, TitleBarPlace,
        place_system_buttons, restore_system_buttons,
    };
    use winit::application::ApplicationHandler;
    use winit::dpi::LogicalSize;
    use winit::event::WindowEvent;
    use winit::event_loop::{ActiveEventLoop, EventLoop};
    use winit::platform::macos::{
        ActivationPolicy, EventLoopBuilderExtMacOS, WindowAttributesExtMacOS,
    };
    use winit::platform::pump_events::{EventLoopExtPumpEvents, PumpStatus};
    use winit::raw_window_handle::{HasWindowHandle, RawWindowHandle, WindowHandle};
    use winit::window::{Window, WindowAttributes, WindowId};

    /// The row of the header of the editor, comfortable density: 40 points under a gutter of 6,
    /// the first button 6 points from the side ((48 - 36) / 2), the reading of the web editor; a
    /// tolerance of half a point.
    const ROW: ButtonRow = ButtonRow {
        top_pt: 6.0,
        height_pt: 40.0,
        left_pt: 6.0,
        tolerance_pt: 0.5,
    };

    /// The middle of the row, in points down from the window's top.
    const ROW_CENTRE: f64 = ROW.top_pt + ROW.height_pt / 2.0;

    /// The bottom of the row, in points down from the window's top.
    const ROW_BOTTOM: f64 = ROW.top_pt + ROW.height_pt;

    /// A row of the same height that ends lower (at 52 points): the one placed before the row of
    /// the header when the header gets lower (presentation.md 15.13 (d)).
    const ROW_ENDING_LOWER: ButtonRow = ButtonRow {
        top_pt: 12.0,
        ..ROW
    };

    /// The size of the windows of the tests, in points.
    const SIZE: LogicalSize<f64> = LogicalSize::new(800.0, 500.0);

    /// A larger size, then a narrower one, for the resizing.
    const LARGER: LogicalSize<f64> = LogicalSize::new(1000.0, 600.0);
    const NARROWER: LogicalSize<f64> = LogicalSize::new(640.0, 420.0);

    /// The points of the row right of the group of buttons where the header has its controls, from
    /// the window's right edge (the reading of the web editor: the settings, the project, the
    /// readout of the engine), and one just right of the group, from its right edge.
    const CONTROLS_FROM_RIGHT: [f64; 3] = [68.0, 209.0, 387.0];
    const BESIDE_THE_GROUP: f64 = 8.0;

    /// The slice of time the loop of events runs for, between two looks at a condition.
    const SLICE: Duration = Duration::from_millis(10);

    /// The turns a window's frame must stay the same to be taken as laid out (its animations
    /// done), a slice each.
    const STILL_TURNS: u32 = 30;

    /// The turns the frame of a window taken in or out of full screen must stay the same: the
    /// animation of the system lasts under a second, and the frame may reach its end before the
    /// animation does.
    const FULL_SCREEN_STILL_TURNS: u32 = 150;

    /// The bound of every wait of a window: never a condition of success, only the bound of a
    /// fault (an animation of full screen lasts about a second).
    const WINDOW_DELAY: Duration = Duration::from_secs(10);

    /// The time the system has to move the focus between the windows of the test: past it, the
    /// application is taken as not active (another one is in front), and the test says so.
    const FOCUS_DELAY: Duration = Duration::from_secs(2);

    /// The reason a test is skipped when the windows are hidden (the default): the focus, a sheet
    /// and full screen need a window on the screen.
    const NEEDS_SHOWN: &str = "needs a shown window: run with `--shown`";

    /// What a test gives: passed, or skipped with its reason.
    enum Outcome {
        Passed,
        Skipped(&'static str),
    }

    /// The result of a test: its outcome, or the message of its failure.
    type Ran = Result<Outcome, String>;

    /// A test: its name and its body.
    struct Test {
        name: &'static str,
        body: fn(&mut Session) -> Ran,
    }

    /// Every test of the binary.
    const TESTS: [Test; 14] = [
        Test {
            name: "system_buttons_follow_the_row",
            body: system_buttons_follow_the_row,
        },
        Test {
            name: "system_buttons_second_call_moves_nothing",
            body: system_buttons_second_call_moves_nothing,
        },
        Test {
            name: "button_row_invalid_is_refused",
            body: button_row_invalid_is_refused,
        },
        Test {
            name: "button_row_invalid_is_refused_on_a_bar_built_otherwise",
            body: button_row_invalid_is_refused_on_a_bar_built_otherwise,
        },
        Test {
            name: "system_buttons_absent_without_title_bar",
            body: system_buttons_absent_without_title_bar,
        },
        Test {
            name: "system_buttons_clicks_reach_them_and_the_header_beside",
            body: system_buttons_clicks_reach_them_and_the_header_beside,
        },
        Test {
            name: "system_buttons_lower_row_after_restore_frees_the_header",
            body: system_buttons_lower_row_after_restore_frees_the_header,
        },
        Test {
            name: "system_buttons_follow_after_resize",
            body: system_buttons_follow_after_resize,
        },
        Test {
            name: "system_buttons_restore_returns_the_system_place",
            body: system_buttons_restore_returns_the_system_place,
        },
        Test {
            name: "system_buttons_kept_across_focus_change",
            body: system_buttons_kept_across_focus_change,
        },
        Test {
            name: "system_buttons_back_after_sheet",
            body: system_buttons_back_after_sheet,
        },
        Test {
            name: "system_buttons_left_alone_in_full_screen",
            body: system_buttons_left_alone_in_full_screen,
        },
        Test {
            name: "system_buttons_back_after_full_screen",
            body: system_buttons_back_after_full_screen,
        },
        Test {
            name: "system_buttons_restore_after_resize",
            body: system_buttons_restore_after_resize,
        },
    ];

    /// Which tests a run takes: none under `--ignored` (the binary has no ignored test), else
    /// those the filter names.
    struct Choice {
        none: bool,
        shown: bool,
        exact: bool,
        list: bool,
        filter: Option<String>,
    }

    impl Choice {
        fn takes(&self, test: &Test) -> bool {
            !self.none
                && match &self.filter {
                    None => true,
                    Some(filter) if self.exact => test.name == filter,
                    Some(filter) => test.name.contains(filter.as_str()),
                }
        }
    }

    /// The arguments, or the one refused.
    fn choice(arguments: impl Iterator<Item = String>) -> Result<Choice, String> {
        let mut choice = Choice {
            none: false,
            shown: false,
            exact: false,
            list: false,
            filter: None,
        };
        let mut include_ignored = false;
        let mut arguments = arguments.peekable();
        while let Some(argument) = arguments.next() {
            match argument.as_str() {
                "--ignored" => choice.none = true,
                "--shown" => choice.shown = true,
                "--include-ignored" => include_ignored = true,
                "--exact" => choice.exact = true,
                "--list" => choice.list = true,
                "--nocapture" | "--quiet" | "-q" => {}
                "--test-threads" => {
                    arguments.next();
                }
                other if other.starts_with("--test-threads=") => {}
                other if other.starts_with('-') => return Err(other.to_owned()),
                other if choice.filter.is_none() => choice.filter = Some(other.to_owned()),
                other => return Err(other.to_owned()),
            }
        }
        choice.none &= !include_ignored;
        Ok(choice)
    }

    /// The windows the loop of events makes, and the changes of focus it saw.
    #[derive(Default)]
    struct Windows {
        asked: Option<WindowAttributes>,
        made: Option<Result<Window, String>>,
        focus: Vec<(WindowId, bool)>,
    }

    impl ApplicationHandler for Windows {
        fn resumed(&mut self, _event_loop: &ActiveEventLoop) {}

        fn window_event(&mut self, _loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
            if let WindowEvent::Focused(focused) = event {
                self.focus.push((id, focused));
            }
        }

        fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
            if let Some(attributes) = self.asked.take() {
                self.made = Some(
                    event_loop
                        .create_window(attributes)
                        .map_err(|error| format!("the window is not made: {error}")),
                );
            }
        }
    }

    /// The loop of events of the binary (one per process) and the marker of the main thread.
    struct Session {
        main: MainThreadMarker,
        /// Whether the windows are shown on the screen (`--shown`); hidden by default.
        shown: bool,
        events: EventLoop<()>,
        windows: Windows,
    }

    /// A window of a test: winit's, and AppKit's, found among the windows of the application.
    struct Made {
        window: Window,
        appkit: Retained<NSWindow>,
    }

    impl Session {
        /// One slice of the loop of events.
        fn turn(&mut self) -> Result<(), String> {
            match self.events.pump_app_events(Some(SLICE), &mut self.windows) {
                PumpStatus::Continue => Ok(()),
                PumpStatus::Exit(code) => Err(format!("the loop of events ended ({code})")),
            }
        }

        /// Runs the loop until `fact` holds; the delay only bounds a fault.
        fn until(&mut self, what: &str, fact: impl FnMut(&Windows) -> bool) -> Result<(), String> {
            self.until_within(what, WINDOW_DELAY, fact)
        }

        /// Runs the loop until `fact` holds, for at most `delay`.
        fn until_within(
            &mut self,
            what: &str,
            delay: Duration,
            mut fact: impl FnMut(&Windows) -> bool,
        ) -> Result<(), String> {
            let start = Instant::now();
            while !fact(&self.windows) {
                if start.elapsed() > delay {
                    return Err(format!("never: {what}"));
                }
                self.turn()?;
            }
            Ok(())
        }

        /// Runs the loop until the window's frame has stayed the same for [`STILL_TURNS`] turns:
        /// laid out, its animations done.
        fn still(&mut self, window: &NSWindow) -> Result<(), String> {
            self.still_for(window, STILL_TURNS)
        }

        /// Runs the loop until the window's frame has stayed the same for `turns` turns.
        fn still_for(&mut self, window: &NSWindow, turns: u32) -> Result<(), String> {
            let start = Instant::now();
            let mut last = window.frame();
            let mut same = 0;
            while same < turns {
                if start.elapsed() > WINDOW_DELAY {
                    return Err("the window never stood still".to_owned());
                }
                self.turn()?;
                let now = window.frame();
                same = if now == last { same + 1 } else { 0 };
                last = now;
            }
            Ok(())
        }

        /// A window of the editor's options, of `size` points, shown and laid out.
        fn editor_window(&mut self, size: LogicalSize<f64>) -> Result<Made, String> {
            self.open(editor_attributes(size))
        }

        /// The window `attributes` describe, shown and laid out.
        fn open(&mut self, attributes: WindowAttributes) -> Result<Made, String> {
            self.windows.asked = Some(attributes.with_visible(self.shown));
            self.until("the window made", |windows| windows.made.is_some())?;
            let window = self
                .windows
                .made
                .take()
                .ok_or("the window made was taken")??;
            let appkit = appkit_window(self.main, &window)?;
            self.still(&appkit)?;
            Ok(Made { window, appkit })
        }

        /// The window taken to full screen (`true`) or out of it by AppKit, as the green button
        /// does, its animation done. A change AppKit gives up (another animation under way, such
        /// as the change of space of a window just shown) is asked again; the delay bounds a fault.
        fn full_screen(&mut self, made: &Made, on: bool) -> Result<(), String> {
            let start = Instant::now();
            let mut asked = 0;
            while made
                .appkit
                .styleMask()
                .contains(NSWindowStyleMask::FullScreen)
                != on
            {
                if start.elapsed() > WINDOW_DELAY {
                    return Err(format!("never: full screen {on}, asked {asked} times"));
                }
                made.appkit.toggleFullScreen(None);
                asked += 1;
                self.still_for(&made.appkit, FULL_SCREEN_STILL_TURNS)?;
            }
            if asked > 1 {
                println!("    note: full screen {on} asked {asked} times");
            }
            Ok(())
        }

        /// The placement of `row` on the window, by the function.
        fn place(&self, made: &Made, row: &ButtonRow) -> Result<ButtonsPlacement, String> {
            place_system_buttons(&handle_of(&made.window)?, self.main, row)
                .map_err(|error| format!("place_system_buttons refused: {error}"))
        }

        /// The putting back of `place` on the window, by the function.
        fn restore(&self, made: &Made, place: &TitleBarPlace) -> Result<ButtonsPlacement, String> {
            restore_system_buttons(
                &handle_of(&made.window)?,
                self.main,
                place,
                ROW.tolerance_pt,
            )
            .map_err(|error| format!("restore_system_buttons refused: {error}"))
        }
    }

    /// The attributes of a window of the editor's options (a transparent title bar, the title
    /// hidden, the content under the bar), of `size` points.
    fn editor_attributes(size: LogicalSize<f64>) -> WindowAttributes {
        Window::default_attributes()
            .with_title("window buttons")
            .with_inner_size(size)
            .with_titlebar_transparent(true)
            .with_title_hidden(true)
            .with_fullsize_content_view(true)
    }

    /// The handle of a window of winit.
    fn handle_of(window: &Window) -> Result<WindowHandle<'_>, String> {
        window
            .window_handle()
            .map_err(|error| format!("the handle: {error}"))
    }

    /// The window of AppKit of a window of winit: among the windows of the application, the one
    /// whose content view has the address of the handle's view (winit's handle names the content
    /// view of its window). The pointer is compared, never read.
    fn appkit_window(
        main: MainThreadMarker,
        window: &Window,
    ) -> Result<Retained<NSWindow>, String> {
        let handle = handle_of(window)?;
        let RawWindowHandle::AppKit(appkit) = handle.as_raw() else {
            return Err("a handle of another kind than AppKit".to_owned());
        };
        let view = appkit.ns_view.as_ptr();
        NSApplication::sharedApplication(main)
            .windows()
            .iter()
            .find(|candidate| {
                candidate.contentView().is_some_and(|content| {
                    Retained::as_ptr(&content).cast::<c_void>() == view.cast_const()
                })
            })
            .ok_or_else(|| "no window of the application has the view of the handle".to_owned())
    }

    /// A rectangle in points from the window's top-left corner, `top` going down.
    #[derive(Debug, Clone, Copy, PartialEq)]
    struct Frame {
        left: f64,
        top: f64,
        width: f64,
        height: f64,
    }

    impl Frame {
        fn right(&self) -> f64 {
            self.left + self.width
        }

        fn centre_down(&self) -> f64 {
            self.top + self.height / 2.0
        }

        fn near(&self, other: &Frame) -> bool {
            [
                (self.left, other.left),
                (self.top, other.top),
                (self.width, other.width),
                (self.height, other.height),
            ]
            .iter()
            .all(|(a, b)| (a - b).abs() <= ROW.tolerance_pt)
        }
    }

    /// The frames the test reads itself: the container of the title bar (when found as the child,
    /// holding close, of the view close shares with the content view) and the three buttons.
    #[derive(Debug, Clone, Copy)]
    struct Seen {
        bar: Option<Frame>,
        buttons: [Frame; 3],
    }

    impl Seen {
        fn same(&self, other: &Seen) -> bool {
            both_or_neither(self.bar.as_ref(), other.bar.as_ref(), Frame::near)
                && self
                    .buttons
                    .iter()
                    .zip(other.buttons.iter())
                    .all(|(mine, theirs)| mine.near(theirs))
        }

        /// The rectangle that holds the three buttons.
        fn group(&self) -> Frame {
            let left = self
                .buttons
                .iter()
                .map(|b| b.left)
                .fold(f64::INFINITY, f64::min);
            let top = self
                .buttons
                .iter()
                .map(|b| b.top)
                .fold(f64::INFINITY, f64::min);
            let right = self
                .buttons
                .iter()
                .map(Frame::right)
                .fold(f64::NEG_INFINITY, f64::max);
            let bottom = self
                .buttons
                .iter()
                .map(|b| b.top + b.height)
                .fold(f64::NEG_INFINITY, f64::max);
            Frame {
                left,
                top,
                width: right - left,
                height: bottom - top,
            }
        }
    }

    /// Whether two values that may be absent are both absent, or both present and `same`.
    fn both_or_neither<T>(mine: Option<&T>, theirs: Option<&T>, same: fn(&T, &T) -> bool) -> bool {
        match (mine, theirs) {
            (Some(mine), Some(theirs)) => same(mine, theirs),
            (None, None) => true,
            _ => false,
        }
    }

    /// The three standard buttons of a window, or the failure if one is missing.
    fn buttons_of(window: &NSWindow) -> Result<[Retained<objc2_app_kit::NSButton>; 3], String> {
        let [Some(close), Some(minimize), Some(zoom)] = [
            NSWindowButton::CloseButton,
            NSWindowButton::MiniaturizeButton,
            NSWindowButton::ZoomButton,
        ]
        .map(|kind| window.standardWindowButton(kind)) else {
            return Err("a standard button is missing".to_owned());
        };
        Ok([close, minimize, zoom])
    }

    /// The frame of the window: the view its close button shares with the content view.
    fn frame_view(
        window: &NSWindow,
        close: &objc2_app_kit::NSButton,
    ) -> Result<Retained<NSView>, String> {
        let content = window
            .contentView()
            .ok_or("the window has no content view")?;
        close
            .ancestorSharedWithView(&content)
            .ok_or_else(|| "close and the content share no view".to_owned())
    }

    /// The frames of the title bar of `window`, as the test reads them.
    fn seen(window: &NSWindow) -> Result<Seen, String> {
        let height = window.frame().size.height;
        let top_left = |rect: NSRect| Frame {
            left: rect.origin.x,
            top: height - rect.origin.y - rect.size.height,
            width: rect.size.width,
            height: rect.size.height,
        };
        let buttons = buttons_of(window)?;
        let bar = frame_view(window, &buttons[0]).ok().and_then(|frame| {
            frame
                .subviews()
                .iter()
                .find(|child| buttons[0].isDescendantOf(child))
                .map(|container| top_left(frame.convertRect_toView(container.frame(), None)))
        });
        Ok(Seen {
            bar,
            buttons: buttons
                .each_ref()
                .map(|button| top_left(button.convertRect_toView(button.bounds(), None))),
        })
    }

    /// A failure of a test, with what came instead, unless `holds`.
    fn check(holds: bool, what: impl FnOnce() -> String) -> Result<(), String> {
        if holds { Ok(()) } else { Err(what()) }
    }

    /// Whether the buttons are at the row: each centred in it, the first at the margin, the gaps
    /// the system put between them (read in `system`) kept.
    fn at_row(seen: &Seen, system: &Seen) -> Result<(), String> {
        for (index, button) in seen.buttons.iter().enumerate() {
            check(
                (button.centre_down() - ROW_CENTRE).abs() <= ROW.tolerance_pt,
                || {
                    format!(
                        "button {index} centred at {} down, the row at {ROW_CENTRE}",
                        button.centre_down()
                    )
                },
            )?;
        }
        check(
            (seen.buttons[0].left - ROW.left_pt).abs() <= ROW.tolerance_pt,
            || {
                format!(
                    "the first button at {}, the margin is {}",
                    seen.buttons[0].left, ROW.left_pt
                )
            },
        )?;
        for index in 1..seen.buttons.len() {
            let gap = seen.buttons[index].left - seen.buttons[0].left;
            let system_gap = system.buttons[index].left - system.buttons[0].left;
            check((gap - system_gap).abs() <= ROW.tolerance_pt, || {
                format!("button {index} at {gap} from the first, the system had {system_gap}")
            })?;
        }
        Ok(())
    }

    /// The parts of a placement: the group, whether it wrote, the place before; or the failure.
    fn placed(answer: ButtonsPlacement) -> Result<([f64; 4], bool, Option<TitleBarPlace>), String> {
        match answer {
            ButtonsPlacement::Placed {
                group_pt,
                moved,
                before,
            } => Ok((group_pt, moved, before)),
            other => Err(format!("{other:?} where Placed was due")),
        }
    }

    /// A window placed at the row, checked; the system's frames read before, and the place before.
    fn placed_window(session: &mut Session) -> Result<(Made, Seen, TitleBarPlace), String> {
        let made = session.editor_window(SIZE)?;
        let system = seen(&made.appkit)?;
        let (_, moved, before) = placed(session.place(&made, &ROW)?)?;
        check(moved, || "the first placement wrote nothing".to_owned())?;
        let before = before.ok_or("a placement that wrote gave no place")?;
        at_row(&seen(&made.appkit)?, &system)?;
        Ok((made, system, before))
    }

    /// The buttons follow the row: centred, the first at the margin, the gaps of the system kept;
    /// the group answered is the one read; the weak reference to the container holds (AppKit
    /// takes it).
    fn system_buttons_follow_the_row(session: &mut Session) -> Ran {
        let made = session.editor_window(SIZE)?;
        let system = seen(&made.appkit)?;
        println!("    note: the system place: {system:?}");
        let (group, moved, before) = placed(session.place(&made, &ROW)?)?;
        check(moved, || "the placement wrote nothing".to_owned())?;
        let now = seen(&made.appkit)?;
        println!("    note: placed: {now:?}");
        at_row(&now, &system)?;
        let [left, top, width, height] = group;
        let group = Frame {
            left,
            top,
            width,
            height,
        };
        let read = now.group();
        check(group.near(&read), || {
            format!("the group answered {group:?}, read {read:?}")
        })?;
        let before = before.ok_or("a placement that wrote gave no place")?;
        check(before.bar_alive(), || {
            "the weak reference to the bar is empty".to_owned()
        })?;
        Ok(Outcome::Passed)
    }

    /// A second call finds the buttons in place: it answers `moved: false`, no place, and nothing
    /// moves.
    fn system_buttons_second_call_moves_nothing(session: &mut Session) -> Ran {
        let (made, _, _) = placed_window(session)?;
        let first = seen(&made.appkit)?;
        let (_, moved, before) = placed(session.place(&made, &ROW)?)?;
        check(!moved, || "the second call moved".to_owned())?;
        check(before.is_none(), || {
            "a call that only read gave a place".to_owned()
        })?;
        check(seen(&made.appkit)?.same(&first), || {
            "a frame moved".to_owned()
        })?;
        Ok(Outcome::Passed)
    }

    /// A row not finite, negative, lower than a button, or a tolerance of zero, is refused, and no
    /// frame moved before the refusal.
    fn button_row_invalid_is_refused(session: &mut Session) -> Ran {
        let made = session.editor_window(SIZE)?;
        let system = seen(&made.appkit)?;
        let low = system.buttons[0].height - 1.0;
        let rows = [
            ButtonRow {
                top_pt: f64::NAN,
                ..ROW
            },
            ButtonRow {
                left_pt: -1.0,
                ..ROW
            },
            ButtonRow {
                height_pt: low,
                ..ROW
            },
            ButtonRow {
                tolerance_pt: 0.0,
                ..ROW
            },
        ];
        let handle = handle_of(&made.window)?;
        for row in rows {
            let answer = place_system_buttons(&handle, session.main, &row);
            check(matches!(answer, Err(BridgeError::ButtonRowInvalid)), || {
                format!("{row:?} answered {answer:?}")
            })?;
            check(seen(&made.appkit)?.same(&system), || {
                format!("a frame moved before the refusal of {row:?}")
            })?;
        }
        Ok(Outcome::Passed)
    }

    /// A row lower than a button is refused on a title bar not built as the function expects
    /// (minimize moved out of the bar, into the content view, by a safe call of AppKit): the
    /// refusal comes with the reading of the buttons, before the container is looked for, and no
    /// frame moved. Red if the low row answers anything but the refusal (a refusal made after the
    /// search of the container answers `Unplaced`), or if a frame moved.
    fn button_row_invalid_is_refused_on_a_bar_built_otherwise(session: &mut Session) -> Ran {
        let made = session.editor_window(SIZE)?;
        let [_, minimize, _] = buttons_of(&made.appkit)?;
        let content = made.appkit.contentView().ok_or("no content view")?;
        content.addSubview(&minimize);
        let otherwise = seen(&made.appkit)?;
        // The bar is not the one the function knows: a valid row is not placed, nothing written.
        let answer = session.place(&made, &ROW)?;
        check(
            matches!(answer, ButtonsPlacement::Unplaced { as_before: true }),
            || format!("a valid row on a bar built otherwise answered {answer:?}"),
        )?;
        let low = ButtonRow {
            height_pt: otherwise.buttons[1].height - 1.0,
            ..ROW
        };
        let answer = place_system_buttons(&handle_of(&made.window)?, session.main, &low);
        check(matches!(answer, Err(BridgeError::ButtonRowInvalid)), || {
            format!("{low:?} on a bar built otherwise answered {answer:?}")
        })?;
        check(seen(&made.appkit)?.same(&otherwise), || {
            "a frame of a bar built otherwise moved".to_owned()
        })?;
        Ok(Outcome::Passed)
    }

    /// A window without decorations, then a window whose buttons are hidden: `NoButtons`, and no
    /// frame moved.
    fn system_buttons_absent_without_title_bar(session: &mut Session) -> Ran {
        let bare = session.open(
            Window::default_attributes()
                .with_inner_size(SIZE)
                .with_decorations(false),
        )?;
        let before = seen(&bare.appkit).ok();
        let answer = session.place(&bare, &ROW)?;
        check(matches!(answer, ButtonsPlacement::NoButtons), || {
            format!("a window without decorations answered {answer:?}")
        })?;
        let after = seen(&bare.appkit).ok();
        check(
            both_or_neither(before.as_ref(), after.as_ref(), Seen::same),
            || "a frame of a window without decorations moved".to_owned(),
        )?;
        drop(bare);
        let hidden = session.open(editor_attributes(SIZE).with_titlebar_buttons_hidden(true))?;
        let before = seen(&hidden.appkit)?;
        let answer = session.place(&hidden, &ROW)?;
        check(matches!(answer, ButtonsPlacement::NoButtons), || {
            format!("a window with its buttons hidden answered {answer:?}")
        })?;
        check(seen(&hidden.appkit)?.same(&before), || {
            "a frame of a window with its buttons hidden moved".to_owned()
        })?;
        Ok(Outcome::Passed)
    }

    /// The hit test of the frame of the window: each button in its centre gives the button; points
    /// of the row right of the group, where the header has its controls, give the content view (or
    /// a view in it): the grown container takes no click of the header.
    fn system_buttons_clicks_reach_them_and_the_header_beside(session: &mut Session) -> Ran {
        let (made, _, _) = placed_window(session)?;
        let buttons = buttons_of(&made.appkit)?;
        let frame = frame_view(&made.appkit, &buttons[0])?;
        let content = made.appkit.contentView().ok_or("no content view")?;
        let now = seen(&made.appkit)?;
        let size = made.appkit.frame().size;
        let at = |left: f64, down: f64| hit_at(&frame, size.height, left, down);
        for (index, (button, read)) in buttons.iter().zip(now.buttons.iter()).enumerate() {
            let hit = at(read.left + read.width / 2.0, read.centre_down());
            check(
                hit.as_ref().is_some_and(|view| view.isDescendantOf(button)),
                || format!("the centre of button {index} gives {hit:?}"),
            )?;
        }
        let beside = now.group().right() + BESIDE_THE_GROUP;
        let controls = CONTROLS_FROM_RIGHT
            .iter()
            .map(|from_right| size.width - from_right);
        for left in core::iter::once(beside).chain(controls) {
            let hit = at(left, ROW_CENTRE);
            check(
                hit.as_ref()
                    .is_some_and(|view| view.isDescendantOf(&content)),
                || format!("the row at {left} across gives {hit:?}, not the content view"),
            )?;
        }
        Ok(Outcome::Passed)
    }

    /// The view the hit test of the frame of a window gives at a point, in points from the
    /// window's top-left corner (`window_height`, the window's height, turns it to the window's
    /// coordinates).
    fn hit_at(
        frame: &NSView,
        window_height: f64,
        left: f64,
        down: f64,
    ) -> Option<Retained<NSView>> {
        frame.hitTest(NSPoint::new(left, window_height - down))
    }

    /// presentation.md 15.13 (d): a row ending at 52 points placed, its place before kept and put
    /// back, then the row of the header, ending at 46, placed in the same turn of the main thread,
    /// as the service does when the header gets lower. Red if the container read back is higher
    /// than the larger of its height of the system and 46 points, or if the hit test of the frame,
    /// right of the group between the two bottoms, does not give the content view (or a view in
    /// it); the fault it catches: the second row placed without the putting back (the container
    /// stays at 52).
    fn system_buttons_lower_row_after_restore_frees_the_header(session: &mut Session) -> Ran {
        let made = session.editor_window(SIZE)?;
        let system = seen(&made.appkit)?;
        let system_bar = system
            .bar
            .ok_or("the container of the system is not found")?;
        let (_, moved, before) = placed(session.place(&made, &ROW_ENDING_LOWER)?)?;
        check(moved, || "the row ending lower wrote nothing".to_owned())?;
        let before = before.ok_or("a placement that wrote gave no place")?;
        let _ = placed(session.restore(&made, &before)?)?;
        let _ = placed(session.place(&made, &ROW)?)?;
        let now = seen(&made.appkit)?;
        at_row(&now, &system)?;
        let bar = now
            .bar
            .ok_or("the container is not found after the placement")?;
        let highest = system_bar.height.max(ROW_BOTTOM);
        check(bar.height <= highest + ROW.tolerance_pt, || {
            format!(
                "the container is {} high, past {highest}: it overflows under the header",
                bar.height
            )
        })?;
        let buttons = buttons_of(&made.appkit)?;
        let frame = frame_view(&made.appkit, &buttons[0])?;
        let content = made.appkit.contentView().ok_or("no content view")?;
        let left = now.group().right() + BESIDE_THE_GROUP;
        let down = (ROW_BOTTOM + ROW_ENDING_LOWER.top_pt + ROW_ENDING_LOWER.height_pt) / 2.0;
        let hit = hit_at(&frame, made.appkit.frame().size.height, left, down);
        check(
            hit.as_ref()
                .is_some_and(|view| view.isDescendantOf(&content)),
            || {
                format!(
                    "the point at {left} across, {down} down gives {hit:?}, not the content view"
                )
            },
        )?;
        Ok(Outcome::Passed)
    }

    /// After a resizing by winit and the call again, the buttons are at the row; a note says
    /// whether AppKit had laid them out again at the resizing.
    fn system_buttons_follow_after_resize(session: &mut Session) -> Ran {
        let (made, system, _) = placed_window(session)?;
        // The call comes right after the resizing, before the layout of the next image, as the
        // call on `Resized` does; then the loop lays the window out and draws it.
        let _ = made.window.request_inner_size(LARGER);
        let kept = at_row(&seen(&made.appkit)?, &system).is_ok();
        let (_, moved, _) = placed(session.place(&made, &ROW)?)?;
        session.still(&made.appkit)?;
        println!(
            "    note: at the resizing, before the call, the buttons {}; the call moved: {moved}",
            if kept {
                "were still at the row"
            } else {
                "were laid out again"
            }
        );
        at_row(&seen(&made.appkit)?, &system)
            .map_err(|off| format!("after the call and the layout: {off}"))?;
        Ok(Outcome::Passed)
    }

    /// A placement, then the putting back of its place: the frames are those read before any
    /// placement.
    fn system_buttons_restore_returns_the_system_place(session: &mut Session) -> Ran {
        let (made, system, before) = placed_window(session)?;
        let (_, moved, _) = placed(session.restore(&made, &before)?)?;
        check(moved, || "the putting back wrote nothing".to_owned())?;
        let now = seen(&made.appkit)?;
        check(now.same(&system), || {
            format!("put back at {now:?}, the system had {system:?}")
        })?;
        Ok(Outcome::Passed)
    }

    /// The focus lost to a second window, then given back, and the call again: the buttons are at
    /// the row; a note says whether the call had to move them.
    fn system_buttons_kept_across_focus_change(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let (made, system, _) = placed_window(session)?;
        let id = made.window.id();
        session.windows.focus.clear();
        let other = session.editor_window(NARROWER)?;
        other.window.focus_window();
        let lost = session.until_within("the focus lost", FOCUS_DELAY, |windows| {
            windows.focus.contains(&(id, false))
        });
        if lost.is_err() {
            return Ok(Outcome::Skipped(
                "the system gave the focus to no window of the test",
            ));
        }
        made.window.focus_window();
        drop(other);
        let back = session.until_within("the focus back", FOCUS_DELAY, |windows| {
            windows.focus.contains(&(id, true))
        });
        session.still(&made.appkit)?;
        let (_, moved, _) = placed(session.place(&made, &ROW)?)?;
        println!("    note: the call after the change of focus moved: {moved}");
        at_row(&seen(&made.appkit)?, &system)?;
        match back {
            Ok(()) => Ok(Outcome::Passed),
            Err(_) => Ok(Outcome::Skipped(
                "the system never gave the focus back (the application not active): checked \
                 after its loss only",
            )),
        }
    }

    /// An alert shown as a sheet, then ended, and the call again: the buttons are at the row; a
    /// note says whether the call had to move them.
    fn system_buttons_back_after_sheet(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let (made, system, _) = placed_window(session)?;
        let alert = NSAlert::new(session.main);
        alert.beginSheetModalForWindow_completionHandler(&made.appkit, None);
        session.until("the sheet shown", |_| made.appkit.attachedSheet().is_some())?;
        session.still(&alert.window())?;
        made.appkit.endSheet(&alert.window());
        session.until("the sheet ended", |_| made.appkit.attachedSheet().is_none())?;
        session.still(&made.appkit)?;
        let (_, moved, _) = placed(session.place(&made, &ROW)?)?;
        println!("    note: the call after the sheet moved: {moved}");
        at_row(&seen(&made.appkit)?, &system)?;
        Ok(Outcome::Passed)
    }

    /// In full screen, the function answers `SystemPlaced` and writes nothing.
    fn system_buttons_left_alone_in_full_screen(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let (made, _, _) = placed_window(session)?;
        session.full_screen(&made, true)?;
        let before = seen(&made.appkit)?;
        let answer = session.place(&made, &ROW)?;
        let after = seen(&made.appkit)?;
        session.full_screen(&made, false)?;
        check(matches!(answer, ButtonsPlacement::SystemPlaced), || {
            format!("in full screen the answer is {answer:?}")
        })?;
        check(after.same(&before), || {
            "a frame moved in full screen".to_owned()
        })?;
        Ok(Outcome::Passed)
    }

    /// Out of full screen, and the call again: the buttons are at the row.
    fn system_buttons_back_after_full_screen(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let (made, system, _) = placed_window(session)?;
        session.full_screen(&made, true)?;
        session.full_screen(&made, false)?;
        let kept = at_row(&seen(&made.appkit)?, &system).is_ok();
        println!(
            "    note: out of full screen, before the call: AppKit {}",
            if kept {
                "kept the buttons at the row"
            } else {
                "laid the buttons out again"
            }
        );
        let (_, moved, _) = placed(session.place(&made, &ROW)?)?;
        println!("    note: the call out of full screen moved: {moved}");
        at_row(&seen(&made.appkit)?, &system)?;
        Ok(Outcome::Passed)
    }

    /// A window placed, resized larger, then narrower, then taken in and out of full screen, each
    /// time put back with the place kept: the container and the buttons are those of a second
    /// window of the same options and size, never placed. In the third round, `SystemPlaced` is
    /// taken if AppKit rebuilt the bar; a note says which, and whether the weak reference of the
    /// old container emptied.
    fn system_buttons_restore_after_resize(session: &mut Session) -> Ran {
        for size in [LARGER, NARROWER] {
            let (made, _, before) = placed_window(session)?;
            // Put back right after the resizing, the container already at the new width, before
            // AppKit lays the bar out again for the next image.
            let _ = made.window.request_inner_size(size);
            let (_, moved, _) = placed(session.restore(&made, &before)?)?;
            session.still(&made.appkit)?;
            println!("    note: {size:?}: the putting back moved: {moved}");
            let now = seen(&made.appkit)?;
            drop(made);
            let fresh = session.editor_window(size)?;
            let system = seen(&fresh.appkit)?;
            check(now.same(&system), || {
                format!("{size:?}: put back at {now:?}, a window never placed has {system:?}")
            })?;
        }
        if !session.shown {
            println!("    note: the third round, in and out of full screen: {NEEDS_SHOWN}");
            return Ok(Outcome::Passed);
        }
        let (made, _, before) = placed_window(session)?;
        session.full_screen(&made, true)?;
        session.full_screen(&made, false)?;
        let answer = session.restore(&made, &before)?;
        let rebuilt = matches!(answer, ButtonsPlacement::SystemPlaced);
        println!(
            "    note: out of full screen, AppKit {} the bar; the weak reference of the old one {}",
            if rebuilt { "rebuilt" } else { "kept" },
            if before.bar_alive() {
                "still holds"
            } else {
                "emptied"
            },
        );
        if !rebuilt {
            let _ = placed(answer)?;
        }
        let content = made.appkit.contentRectForFrameRect(made.appkit.frame());
        let now = seen(&made.appkit)?;
        drop(made);
        let fresh =
            session.editor_window(LogicalSize::new(content.size.width, content.size.height))?;
        let system = seen(&fresh.appkit)?;
        check(now.same(&system), || {
            format!("out of full screen: put back at {now:?}, a window never placed has {system:?}")
        })?;
        Ok(Outcome::Passed)
    }

    /// Runs the tests the arguments choose; the code of the process.
    pub(crate) fn run() -> i32 {
        let Some(main) = MainThreadMarker::new() else {
            eprintln!("error: the tests of the buttons of a window run on the main thread");
            return 1;
        };
        let choice = match choice(std::env::args().skip(1)) {
            Ok(choice) => choice,
            Err(refused) => {
                eprintln!("error: unknown argument `{refused}`");
                return 1;
            }
        };
        let chosen: Vec<&Test> = TESTS.iter().filter(|test| choice.takes(test)).collect();
        if choice.list {
            for test in &chosen {
                println!("{}: test", test.name);
            }
            return 0;
        }
        if chosen.is_empty() {
            println!("test result: ok. 0 passed; 0 skipped");
            return 0;
        }
        if NSScreen::screens(main).is_empty() {
            for test in &chosen {
                println!("test {} ... skipped: the system sees no screen", test.name);
            }
            println!("test result: ok. 0 passed; {} skipped", chosen.len());
            return 0;
        }
        // Hidden windows (the default): an application of the background, never brought to the
        // front, with no icon in the dock and no menu bar of its own.
        let mut builder = EventLoop::builder();
        builder
            .with_activation_policy(if choice.shown {
                ActivationPolicy::Regular
            } else {
                ActivationPolicy::Accessory
            })
            .with_activate_ignoring_other_apps(choice.shown);
        let events = match builder.build() {
            Ok(events) => events,
            Err(error) => {
                eprintln!("error: the loop of events is not made: {error}");
                return 1;
            }
        };
        let mut session = Session {
            main,
            shown: choice.shown,
            events,
            windows: Windows::default(),
        };
        let (mut passed, mut skipped) = (0, 0);
        for test in chosen {
            let ran = std::panic::catch_unwind(AssertUnwindSafe(|| (test.body)(&mut session)));
            match ran {
                Ok(Ok(Outcome::Passed)) => {
                    passed += 1;
                    println!("test {} ... ok", test.name);
                }
                Ok(Ok(Outcome::Skipped(reason))) => {
                    skipped += 1;
                    println!("test {} ... skipped: {reason}", test.name);
                }
                Ok(Err(message)) => {
                    println!("test {} ... FAILED: {message}", test.name);
                    return 1;
                }
                Err(_) => {
                    println!("test {} ... FAILED (panicked)", test.name);
                    return 1;
                }
            }
        }
        println!("test result: ok. {passed} passed; {skipped} skipped");
        0
    }
}

fn main() {
    #[cfg(target_os = "macos")]
    std::process::exit(apple::run());
}
