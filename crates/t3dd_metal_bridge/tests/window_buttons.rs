//! The tests of the buttons of the system in a row of the header (F35), and of the head of a window
//! held in the full screen of the system (F36), in real windows, without the harness
//! (`docs/design/presentation.md` 15.9 and 16.10).
//!
//! AppKit and the loop of events of winit need the main thread, and the standard harness runs each
//! test on a thread of its own: this binary's `main` runs on the main thread of the process. Its
//! windows are made by winit, with the options of the window of the editor (a transparent title
//! bar, the title hidden, the content under the bar); the window of AppKit is found among the
//! windows of the application, by comparing the address of its content view with the pointer of
//! the handle, never reading the pointer: the binary holds no `unsafe` (15.6). The frames are read
//! by the test itself, never from the answer of the function alone.
//!
//! The runner the binaries without the harness share (`tests/main_thread_runner.rs`) chooses, runs
//! and reports the tests; each test prints its notes (what AppKit did). Its two tests of allocation
//! (the head held in full screen: a second call, and its signs) run under `--ignored`, as the step
//! `bridge-alloc` runs them, without debug assertions (under which `objc2` allocates to check each
//! message); being in full screen, they need `--shown` too. Its own flags are `--shown`, and the two defaults
//! of the system that simulate a language written from right to left without changing the session
//! (`-AppleTextDirection YES -NSForceRightToLeftWritingDirection YES`), which AppKit reads itself
//! from the arguments of the process (`docs/design/presentation.md` 15.9): the tests then read the
//! buttons from the side the system started them from, the right edge. The context of a test
//! is the session (the loop of events of winit and the marker of the main thread); without a
//! screen, there is none, and every test of a window says "skipped" (the test of the arguments,
//! which opens no window, runs all the same).
//!
//! **The windows are hidden by default**: never shown, made by an application of the background
//! (no icon in the dock, no menu bar, never brought to the front), so that a run of the tests puts
//! nothing on the screen of the person working on the machine. The place of the buttons, their
//! frames, the hit test, a resizing, the answer of the head out of full screen and what the search
//! of AppKit for a button by its kind gives are read on a hidden window. The tests that need a
//! window on the screen (the focus, a sheet, full screen, so every test of the head held) say
//! "skipped" then; `--shown` shows the windows and runs them, a pass to make when the person at the
//! machine expects it. Each window lives only for its test; every wait has its bound, and the bound
//! is a failure.
//!
//! **The exceptions of Objective-C are traced**: one thrown by AppKit crosses a test without the
//! hook of Rust and cannot be caught by the runner, so the binary runs itself again with the
//! variables of the runtime that print each throw and its stack (`traced`): the stack names the
//! call that threw, even when a destructor raises again on the way out and the process aborts.

/// The runner of the test binaries without the harness (`tests/main_thread_runner.rs`).
#[cfg(target_os = "macos")]
mod main_thread_runner;

/// The bound of the waits of the tests of the crate (`tests/fault_delay.rs`).
#[cfg(target_os = "macos")]
mod fault_delay;

#[cfg(target_os = "macos")]
mod apple {
    use core::ffi::c_void;
    use core::time::Duration;
    use std::os::unix::process::ExitStatusExt;
    use std::time::Instant;

    use objc2::MainThreadOnly;
    use objc2::rc::{Retained, Weak, autoreleasepool};
    use objc2::runtime::{NSObjectProtocol, Sel};
    use objc2_app_kit::{
        NSAlert, NSApplication, NSButton, NSControl, NSMenu, NSScreen, NSView, NSWindow,
        NSWindowButton, NSWindowStyleMask,
    };
    use objc2_foundation::{NSPoint, NSRect, NSSize};
    use t3dd_metal_bridge::{
        BarRead, BarState, BarValues, BridgeError, ButtonsPlacement, ContentIn, FullScreenHead,
        GiveBackOrder, GiveBackPlan, GiveBackRead, HeadAnswer, HeadBack, HeadGivenBack, HeadPlan,
        HeadRead, HeadStep, HeadWrite, HeldBarRead, MainThreadMarker, PlaceNumbers, TitleBarPlace,
        TitleBarPlan, TitleBarRead, TitleBarStep, TitleBarWrite, UnheldWhy, hold_full_screen_head,
        place_system_buttons, read_menu_band, release_full_screen_head, restore_system_buttons,
        show_full_screen_signs,
    };
    use t3dd_platform::{
        BarWindowReading, ButtonsOnRow, ContentPlace, DetachedBarReading, DetachedBarValues,
        GiveBackReading, HeadDecision, HeadOnRow, HeadReadBack, HeadReading, HeldBarReading,
        PlaceBack, PlaceKept, SystemButtonsRow, TitleBarDecision, TitleBarReading, TitleBarWriting,
        bar_window_to_put_away, button_group,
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

    use super::fault_delay::FAULT_DELAY;
    use super::main_thread_runner::{self, Outcome, Ran, Test, check};

    /// The row of the header of the editor, comfortable density: 40 points under a gutter of 6,
    /// the first button 6 points from the side ((48 - 36) / 2), the reading of the web editor; a
    /// tolerance of half a point beside it.
    const ROW: SystemButtonsRow = SystemButtonsRow {
        top_pt: 6.0,
        height_pt: 40.0,
        left_pt: 6.0,
    };

    /// How far a frame read may be from its target and still be at it, in points.
    const TOLERANCE: f64 = 0.5;

    /// The middle of the row, in points down from the window's top.
    const ROW_CENTRE: f64 = ROW.top_pt + ROW.height_pt / 2.0;

    /// The bottom of the row, in points down from the window's top.
    const ROW_BOTTOM: f64 = ROW.top_pt + ROW.height_pt;

    /// A row of the same height that ends lower (at 52 points): the one placed before the row of
    /// the header when the header gets lower (presentation.md 15.13 (d)).
    const ROW_ENDING_LOWER: SystemButtonsRow = SystemButtonsRow {
        top_pt: 12.0,
        ..ROW
    };

    /// The size of the windows of the tests, in points.
    const SIZE: LogicalSize<f64> = LogicalSize::new(800.0, 500.0);

    /// A larger size, then a narrower one, for the resizing.
    const LARGER: LogicalSize<f64> = LogicalSize::new(1000.0, 600.0);
    const NARROWER: LogicalSize<f64> = LogicalSize::new(640.0, 420.0);

    /// The steps of a resizing from [`SIZE`] to [`LARGER`], as a drag of the corner gives them: a
    /// call after each, as on `Resized`, and a turn of the loop between two.
    const RESIZE_STEPS: u32 = 8;

    /// The points of the row beside the group of buttons, toward the far side (right of the group
    /// in a language written from left to right), where the header has its controls, from the
    /// window's far edge (the reading of the web editor: the settings, the project, the readout of
    /// the engine), and one just beside the group, from its far edge.
    const CONTROLS_FROM_THE_FAR_EDGE: [f64; 3] = [68.0, 209.0, 387.0];
    const BESIDE_THE_GROUP: f64 = 8.0;

    /// How far above the bottom of the row a click is tried, in the band the container gained.
    const INSIDE_THE_ROW: f64 = 1.0;

    /// The slice of time the loop of events runs for, between two looks at a condition.
    const SLICE: Duration = Duration::from_millis(10);

    /// The turns a window's frame must stay the same to be taken as laid out (its animations
    /// done), a slice each.
    const STILL_TURNS: u32 = 30;

    /// The turns the frame of a window taken in or out of full screen must stay the same: the
    /// animation of the system lasts under a second, and the frame may reach its end before the
    /// animation does.
    const FULL_SCREEN_STILL_TURNS: u32 = 150;

    /// The time the system has to move the focus between the windows of the test: past it, the
    /// application is taken as not active (another one is in front), and the test says so.
    const FOCUS_DELAY: Duration = Duration::from_secs(2);

    /// The reason a test is skipped when the windows are hidden (the default): the focus, a sheet
    /// and full screen need a window on the screen.
    const NEEDS_SHOWN: &str = "needs a shown window: run with `--shown`";

    /// The reason every test is skipped on a machine where the system sees no screen.
    const NO_SCREEN: &str = "the system sees no screen";

    /// The own flags of the binary: `--shown`, then the two defaults of the system that simulate a
    /// language written from right to left, each followed by its value, left to AppKit.
    const OWN_FLAGS: [&str; 3] = [
        "--shown",
        "-AppleTextDirection",
        "-NSForceRightToLeftWritingDirection",
    ];

    /// The body of a test of this binary: one that receives the session (its windows), or one that
    /// opens no window and runs without it, even where the system sees no screen.
    enum Body {
        WithSession(fn(&mut Session) -> Ran),
        Alone(fn() -> Ran),
    }

    /// Every test of the binary; the two tests of allocation are those of the head held in full
    /// screen (run under `--ignored`, by the step `bridge-alloc`, without debug assertions).
    const TESTS: [Test<Body>; 34] = [
        Test {
            name: "own_flags_leave_the_defaults_of_the_system_to_appkit",
            allocation: false,
            body: Body::Alone(own_flags_leave_the_defaults_of_the_system_to_appkit),
        },
        Test {
            name: "system_buttons_follow_the_row",
            allocation: false,
            body: Body::WithSession(system_buttons_follow_the_row),
        },
        Test {
            name: "system_buttons_second_call_moves_nothing",
            allocation: false,
            body: Body::WithSession(system_buttons_second_call_moves_nothing),
        },
        Test {
            name: "button_row_invalid_is_refused",
            allocation: false,
            body: Body::WithSession(button_row_invalid_is_refused),
        },
        Test {
            name: "button_row_invalid_is_refused_on_a_bar_built_otherwise",
            allocation: false,
            body: Body::WithSession(button_row_invalid_is_refused_on_a_bar_built_otherwise),
        },
        Test {
            name: "system_buttons_absent_without_title_bar",
            allocation: false,
            body: Body::WithSession(system_buttons_absent_without_title_bar),
        },
        Test {
            name: "system_buttons_clicks_reach_them_and_the_header_beside",
            allocation: false,
            body: Body::WithSession(system_buttons_clicks_reach_them_and_the_header_beside),
        },
        Test {
            name: "system_buttons_lower_row_after_restore_frees_the_header",
            allocation: false,
            body: Body::WithSession(system_buttons_lower_row_after_restore_frees_the_header),
        },
        Test {
            name: "system_buttons_follow_after_resize",
            allocation: false,
            body: Body::WithSession(system_buttons_follow_after_resize),
        },
        Test {
            name: "system_buttons_restore_returns_the_system_place",
            allocation: false,
            body: Body::WithSession(system_buttons_restore_returns_the_system_place),
        },
        Test {
            name: "system_buttons_kept_across_focus_change",
            allocation: false,
            body: Body::WithSession(system_buttons_kept_across_focus_change),
        },
        Test {
            name: "system_buttons_back_after_sheet",
            allocation: false,
            body: Body::WithSession(system_buttons_back_after_sheet),
        },
        Test {
            name: "system_buttons_left_alone_in_full_screen",
            allocation: false,
            body: Body::WithSession(system_buttons_left_alone_in_full_screen),
        },
        Test {
            name: "system_buttons_back_after_full_screen",
            allocation: false,
            body: Body::WithSession(system_buttons_back_after_full_screen),
        },
        Test {
            name: "system_buttons_restore_after_resize",
            allocation: false,
            body: Body::WithSession(system_buttons_restore_after_resize),
        },
        Test {
            name: "full_screen_head_answers_out_of_full_screen",
            allocation: false,
            body: Body::WithSession(full_screen_head_answers_out_of_full_screen),
        },
        Test {
            name: "system_button_lookup_gives_a_made_button",
            allocation: false,
            body: Body::WithSession(system_button_lookup_gives_a_made_button),
        },
        Test {
            name: "menu_band_read",
            allocation: false,
            body: Body::WithSession(menu_band_read),
        },
        Test {
            name: "full_screen_head_buttons_on_the_row",
            allocation: false,
            body: Body::WithSession(full_screen_head_buttons_on_the_row),
        },
        Test {
            name: "full_screen_head_hides_the_bar",
            allocation: false,
            body: Body::WithSession(full_screen_head_hides_the_bar),
        },
        Test {
            name: "full_screen_head_second_call_writes_nothing",
            allocation: false,
            body: Body::WithSession(full_screen_head_second_call_writes_nothing),
        },
        Test {
            name: "full_screen_head_raise_undone",
            allocation: false,
            body: Body::WithSession(full_screen_head_raise_undone),
        },
        Test {
            name: "full_screen_head_signs_follow_the_pointer",
            allocation: false,
            body: Body::WithSession(full_screen_head_signs_follow_the_pointer),
        },
        Test {
            name: "full_screen_head_given_back_then_system_buttons_back",
            allocation: false,
            body: Body::WithSession(full_screen_head_given_back_then_system_buttons_back),
        },
        Test {
            name: "full_screen_head_one_set_of_buttons_after_the_full_screen",
            allocation: false,
            body: Body::WithSession(full_screen_head_one_set_of_buttons_after_the_full_screen),
        },
        Test {
            name: "full_screen_head_one_set_of_buttons_after_leaving_by_the_green_button",
            allocation: false,
            body: Body::WithSession(
                full_screen_head_one_set_of_buttons_after_leaving_by_the_green_button,
            ),
        },
        Test {
            name: "window_closed_by_the_loop_destroyed_and_freed",
            allocation: false,
            body: Body::WithSession(window_closed_by_the_loop_destroyed_and_freed),
        },
        Test {
            name: "full_screen_head_given_back_after_close",
            allocation: false,
            body: Body::WithSession(full_screen_head_given_back_after_close),
        },
        Test {
            name: "full_screen_head_dropped_gives_back_all_the_same",
            allocation: false,
            body: Body::WithSession(full_screen_head_dropped_gives_back_all_the_same),
        },
        Test {
            name: "full_screen_head_buttons_act",
            allocation: false,
            body: Body::WithSession(full_screen_head_buttons_act),
        },
        Test {
            name: "full_screen_head_second_call_allocates_nothing",
            allocation: true,
            body: Body::WithSession(full_screen_head_second_call_allocates_nothing),
        },
        Test {
            name: "full_screen_head_signs_allocate_nothing",
            allocation: true,
            body: Body::WithSession(full_screen_head_signs_allocate_nothing),
        },
        Test {
            name: "title_bar_guard_round_trip_exact",
            allocation: false,
            body: Body::WithSession(title_bar_guard_round_trip_exact),
        },
        Test {
            name: "exceptions_of_the_system_traced",
            allocation: false,
            body: Body::Alone(exceptions_of_the_system_traced),
        },
    ];

    /// The plan the tests drive the bridge with: the real one, of `t3dd_platform`, its fields
    /// copied from one type to the other and back, nothing computed (presentation.md 16.16 (c)).
    enum RealPlan {
        /// A placement in a row.
        Row(ButtonsOnRow),
        /// A putting back of a place kept.
        Back(PlaceBack),
    }

    impl RealPlan {
        /// The placement in `row`, at the tolerance of the tests.
        fn on(row: &SystemButtonsRow) -> Self {
            RealPlan::Row(ButtonsOnRow::new(*row, TOLERANCE))
        }
    }

    fn reading(read: &TitleBarRead) -> TitleBarReading {
        TitleBarReading {
            window_pt: read.window_pt,
            container_pt: read.container_pt,
            container_in_frame_pt: read.container_in_frame_pt,
            buttons_pt: read.buttons_pt,
        }
    }

    fn writing(write: TitleBarWriting) -> TitleBarWrite {
        TitleBarWrite {
            container_pt: write.container_pt,
            origins_pt: write.origins_pt,
        }
    }

    impl TitleBarPlan for RealPlan {
        fn judge_alone(&mut self) -> bool {
            match self {
                RealPlan::Row(plan) => plan.judge_alone(),
                RealPlan::Back(plan) => plan.judge_alone(),
            }
        }

        fn first(&mut self, read: &TitleBarRead, kept: Option<&PlaceNumbers>) -> TitleBarStep {
            let read = reading(read);
            let kept = kept.map(|kept| PlaceKept {
                height_pt: kept.height_pt,
                from_right: kept.from_right,
                offsets_pt: kept.offsets_pt,
            });
            let decision = match self {
                RealPlan::Row(plan) => plan.first(&read),
                RealPlan::Back(plan) => plan.first(&read, kept.as_ref()),
            };
            match decision {
                TitleBarDecision::Refused => TitleBarStep::Refused,
                TitleBarDecision::OtherForm => TitleBarStep::OtherForm,
                TitleBarDecision::Keep => TitleBarStep::Keep,
                TitleBarDecision::Write { write, before } => TitleBarStep::Write {
                    write: writing(write),
                    before: PlaceNumbers {
                        height_pt: before.height_pt,
                        from_right: before.from_right,
                        offsets_pt: before.offsets_pt,
                    },
                },
            }
        }

        fn holds(&mut self, back: &TitleBarRead) -> bool {
            match self {
                RealPlan::Row(plan) => plan.holds(&reading(back)),
                RealPlan::Back(plan) => plan.holds(&reading(back)),
            }
        }

        fn put_back(&mut self, now: &TitleBarRead) -> TitleBarWrite {
            writing(match self {
                RealPlan::Row(plan) => plan.put_back(&reading(now)),
                RealPlan::Back(plan) => plan.put_back(&reading(now)),
            })
        }

        fn as_before(&mut self, back: &TitleBarRead) -> bool {
            match self {
                RealPlan::Row(plan) => plan.as_before(&reading(back)),
                RealPlan::Back(plan) => plan.as_before(&reading(back)),
            }
        }
    }

    /// The plan of the head the tests drive the bridge with: the real one, of `t3dd_platform`, its
    /// fields copied from one type to the other and back, nothing computed (presentation.md
    /// 16.16 (c)).
    struct RealHead(HeadOnRow);

    impl RealHead {
        /// The head held in the row of the tests, at their tolerance.
        fn on_row() -> Self {
            RealHead(HeadOnRow::new(ROW, TOLERANCE))
        }
    }

    fn bar_values(values: BarValues) -> DetachedBarValues {
        DetachedBarValues {
            hidden: values.hidden,
            ignores_mouse: values.ignores_mouse,
        }
    }

    fn bar_values_back(values: DetachedBarValues) -> BarValues {
        BarValues {
            hidden: values.hidden,
            ignores_mouse: values.ignores_mouse,
        }
    }

    impl HeadPlan for RealHead {
        fn judge_alone(&mut self) -> bool {
            self.0.judge_alone()
        }

        fn first(&mut self, read: &HeadRead) -> HeadStep {
            let reading = HeadReading {
                window_pt: read.window_pt,
                system_buttons_pt: read.system_buttons_pt,
                buttons_pt: read.buttons_pt,
                made: read.made,
                minimise_enabled: read.minimise_enabled,
                covered: read.covered,
                bar: match read.bar {
                    BarRead::Guarded(values) => DetachedBarReading::Guarded(bar_values(values)),
                    BarRead::NotFound => DetachedBarReading::NotFound,
                    BarRead::InWindow => DetachedBarReading::InWindow,
                },
                held_bar: match read.held_bar {
                    HeldBarRead::None => HeldBarReading::None,
                    HeldBarRead::Held {
                        same_window,
                        same_content,
                        kept,
                    } => HeldBarReading::Held {
                        same_window,
                        same_content,
                        kept: bar_values(kept),
                    },
                },
            };
            match self.0.first(&reading) {
                HeadDecision::Refused => HeadStep::Refused,
                HeadDecision::NoSystemGap => HeadStep::Unheld(UnheldWhy::NoSystemGap),
                HeadDecision::Keep => HeadStep::Keep,
                HeadDecision::Write(write) => HeadStep::Write(HeadWrite {
                    origins_pt: write.origins_pt,
                    raise: write.raise,
                    grey_minimise: write.grey_minimise,
                    hide_bar: write.hide_bar,
                    keep_bar: write.keep_bar.map(bar_values_back),
                    give_back_held: write.give_back_held,
                }),
            }
        }

        fn holds(&mut self, back: &HeadBack) -> bool {
            self.0.holds(&HeadReadBack {
                buttons_pt: back.buttons_pt,
                covered: back.covered,
            })
        }
    }

    /// The plan of the giving back the tests drive the bridge with: the real one, of `t3dd_platform`,
    /// its fields copied from one type to the other, nothing computed (presentation.md 16.17 (d)).
    struct RealGiveBack {
        /// Whether the caller takes the exit from the full screen as finished.
        exit_finished: bool,
    }

    impl GiveBackPlan for RealGiveBack {
        fn order(&mut self, read: &GiveBackRead) -> GiveBackOrder {
            let reading = GiveBackReading {
                our_window: read.our_window,
                full_screen: read.full_screen,
                bar_window: BarWindowReading {
                    exists: read.bar_window.exists,
                    ours: read.bar_window.ours,
                    on_screen: read.bar_window.on_screen,
                },
                content_in: match read.content_in {
                    ContentIn::Gone => ContentPlace::Gone,
                    ContentIn::OurWindow => ContentPlace::OurWindow,
                    ContentIn::BarWindow => ContentPlace::BarWindow,
                    ContentIn::Another { on_screen } => ContentPlace::Another { on_screen },
                },
            };
            GiveBackOrder {
                put_away_bar_window: bar_window_to_put_away(&reading, self.exit_finished),
            }
        }
    }

    /// The windows the loop of events makes, the window it closes, the window it takes to full
    /// screen or out of it, the changes of focus it saw, the windows it saw destroyed, and the
    /// count of the events at which a caller asks for the buttons again (presentation.md 15.4: a
    /// new size, a new scale, a new theme, the focus).
    #[derive(Default)]
    struct Windows {
        asked: Option<WindowAttributes>,
        made: Option<Result<Window, String>>,
        /// The window the loop drops, inside its handler: there winit hands the handler the
        /// `Destroyed` of the close. A window dropped outside the loop is closed all the same, but
        /// winit then finds no handler for the event and drops it.
        to_close: Option<Window>,
        focus: Vec<(WindowId, bool)>,
        destroyed: Vec<WindowId>,
        layout_events: u32,
        /// The window the loop takes to full screen or out of it, inside its handler, as AppKit
        /// runs the click of the green button inside its loop: a change of a window asked outside
        /// the loop gives its events while winit has no handler, and winit drops them (a resizing
        /// asked so, in hidden windows, gave no `Resized`; asked inside the loop, one), so that a
        /// caller would never be asked for its buttons again. With the way it is asked.
        to_change_full_screen: Option<(Retained<NSWindow>, FullScreenBy)>,
    }

    /// How a test asks a window into full screen or out of it.
    #[derive(Debug, Clone, Copy)]
    enum FullScreenBy {
        /// `toggleFullScreen`, as the menu or the keys of the system do.
        Toggle,
        /// `performZoom`, the click on the window's green button that AppKit simulates (the
        /// button lit a moment, then its work): with a head held in full screen, the window's
        /// green found by its kind is the head's (presentation.md 16.16 (a)), the one a person
        /// clicks to leave.
        GreenButton,
    }

    impl ApplicationHandler for Windows {
        fn resumed(&mut self, _event_loop: &ActiveEventLoop) {}

        fn window_event(&mut self, _loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
            if matches!(
                event,
                WindowEvent::Resized(_)
                    | WindowEvent::ScaleFactorChanged { .. }
                    | WindowEvent::ThemeChanged(_)
                    | WindowEvent::Focused(_)
            ) {
                self.layout_events += 1;
            }
            match event {
                WindowEvent::Focused(focused) => self.focus.push((id, focused)),
                WindowEvent::Destroyed => self.destroyed.push(id),
                _ => {}
            }
        }

        fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
            self.to_close = None;
            match self.to_change_full_screen.take() {
                Some((window, FullScreenBy::Toggle)) => window.toggleFullScreen(None),
                Some((window, FullScreenBy::GreenButton)) => window.performZoom(None),
                None => {}
            }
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
        /// Whether the windows of the run are shown or hidden, for the notes: what AppKit does
        /// with a hidden window may differ from what it does on the screen.
        fn windows_seen(&self) -> &'static str {
            if self.shown {
                "shown windows"
            } else {
                "hidden windows"
            }
        }

        /// One slice of the loop of events.
        fn turn(&mut self) -> Result<(), String> {
            match self.events.pump_app_events(Some(SLICE), &mut self.windows) {
                PumpStatus::Continue => Ok(()),
                PumpStatus::Exit(code) => Err(format!("the loop of events ended ({code})")),
            }
        }

        /// Runs the loop until `fact` holds; the delay only bounds a fault.
        fn until(&mut self, what: &str, fact: impl FnMut(&Windows) -> bool) -> Result<(), String> {
            self.until_within(what, FAULT_DELAY, fact)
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
            self.still_for_each_turn(window, turns, &mut |_| Ok(()))
        }

        /// Runs the loop until the window's frame has stayed the same for `turns` turns,
        /// `each_turn` run after each turn.
        fn still_for_each_turn(
            &mut self,
            window: &NSWindow,
            turns: u32,
            each_turn: &mut dyn FnMut(&mut Self) -> Result<(), String>,
        ) -> Result<(), String> {
            let start = Instant::now();
            let mut last = window.frame();
            let mut same = 0;
            while same < turns {
                if start.elapsed() > FAULT_DELAY {
                    return Err("the window never stood still".to_owned());
                }
                self.turn()?;
                each_turn(self)?;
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

        /// The window closed by winit, until the loop sees its `Destroyed`: the loop drops it
        /// inside its handler ([`Windows::to_close`]), where winit hands it the event; the delay
        /// only bounds a fault.
        fn close(&mut self, made: Made) -> Result<(), String> {
            let Made { window, appkit } = made;
            let id = window.id();
            drop(appkit);
            self.windows.to_close = Some(window);
            self.until("the window destroyed", |windows| {
                windows.destroyed.contains(&id)
            })
        }

        /// Runs the loop until nothing keeps `window` alive; the delay only bounds a fault.
        fn until_freed(&mut self, what: &str, window: &Weak<NSWindow>) -> Result<(), String> {
            let start = Instant::now();
            while window.load().is_some() {
                if start.elapsed() > FAULT_DELAY {
                    return Err(format!("never: {what}"));
                }
                self.turn()?;
            }
            Ok(())
        }

        /// The window taken to full screen (`true`) or out of it by AppKit, as the green button
        /// does, inside the loop of events ([`Windows::to_change_full_screen`]), by
        /// `toggleFullScreen`, its animation done. A change AppKit gives up (another animation
        /// under way, such as the change of space of a window just shown) is asked again; the delay
        /// bounds a fault.
        fn full_screen(&mut self, made: &Made, on: bool) -> Result<(), String> {
            self.full_screen_each_turn(made, on, FullScreenBy::Toggle, &mut |_| Ok(()))
        }

        /// The window taken to full screen (`true`) or out of it `by` the way given, as
        /// [`Session::full_screen`] does, `each_turn` run after each turn of the loop while it
        /// waits.
        fn full_screen_each_turn(
            &mut self,
            made: &Made,
            on: bool,
            by: FullScreenBy,
            each_turn: &mut dyn FnMut(&mut Self) -> Result<(), String>,
        ) -> Result<(), String> {
            let start = Instant::now();
            let mut asked = 0;
            while in_full_screen(&made.appkit) != on {
                if start.elapsed() > FAULT_DELAY {
                    return Err(format!(
                        "never: full screen {on} by {by:?}, asked {asked} times"
                    ));
                }
                self.windows.to_change_full_screen = Some((made.appkit.clone(), by));
                asked += 1;
                self.still_for_each_turn(&made.appkit, FULL_SCREEN_STILL_TURNS, each_turn)?;
            }
            if asked > 1 {
                println!("    note: full screen {on} by {by:?} asked {asked} times");
            }
            Ok(())
        }

        /// The window taken to full screen, `inside` run there if it entered, then the window
        /// taken out of full screen, whatever failed before. The first failure is given back (the
        /// entry's, then `inside`'s), saying the one of the exit if it failed too.
        fn through_full_screen<T>(
            &mut self,
            made: &Made,
            inside: impl FnOnce(&mut Self) -> Result<T, String>,
        ) -> Result<T, String> {
            let inside = self.full_screen(made, true).and_then(|()| inside(self));
            let left = self.full_screen(made, false);
            match (inside, left) {
                (Ok(value), Ok(())) => Ok(value),
                (Err(first), Ok(())) | (Ok(_), Err(first)) => Err(first),
                (Err(first), Err(exit)) => Err(format!("{first} (leaving full screen: {exit})")),
            }
        }

        /// The placement of `row` on the window, by the function, with the real plan.
        fn place(&self, made: &Made, row: &SystemButtonsRow) -> Result<ButtonsPlacement, String> {
            place_system_buttons(&handle_of(&made.window)?, self.main, &mut RealPlan::on(row))
                .map_err(|error| format!("place_system_buttons refused: {error}"))
        }

        /// The putting back of `place` on the window, by the function, with the real plan.
        fn restore(&self, made: &Made, place: &TitleBarPlace) -> Result<ButtonsPlacement, String> {
            restore_system_buttons(
                &handle_of(&made.window)?,
                self.main,
                place,
                &mut RealPlan::Back(PlaceBack::new(TOLERANCE)),
            )
            .map_err(|error| format!("restore_system_buttons refused: {error}"))
        }

        /// The head of the window held on the row, by the function.
        fn hold(
            &self,
            made: &Made,
            head: &mut Option<FullScreenHead>,
        ) -> Result<HeadAnswer, String> {
            hold_full_screen_head(
                &handle_of(&made.window)?,
                self.main,
                &mut RealHead::on_row(),
                head,
            )
            .map_err(|error| format!("hold_full_screen_head refused: {error}"))
        }

        /// The head given back, by the function, with the real plan, the exit said finished or not
        /// as the caller knows it: it takes no window and cannot fail.
        fn release(&self, head: FullScreenHead, exit_finished: bool) -> HeadGivenBack {
            release_full_screen_head(self.main, head, &mut RealGiveBack { exit_finished })
        }

        /// The window taken to full screen, `before` read there, its head held, `inside` run with
        /// the head, the answer of the first call and what `before` read, the head given back, then
        /// the window taken out of full screen; the first failure is given back.
        fn with_head_after<B, T>(
            &mut self,
            made: &Made,
            before: impl FnOnce(&Made) -> Result<B, String>,
            inside: impl FnOnce(
                &mut Self,
                &mut Option<FullScreenHead>,
                HeadAnswer,
                B,
            ) -> Result<T, String>,
        ) -> Result<T, String> {
            self.through_full_screen(made, |session| {
                let read = before(made)?;
                let mut head = None;
                let ran = session
                    .hold(made, &mut head)
                    .and_then(|answer| inside(session, &mut head, answer, read));
                if let Some(head) = head.take() {
                    session.release(head, false);
                }
                ran
            })
        }

        /// The window taken to full screen, its head held, `inside` run with the head and the
        /// answer of the first call, the head given back, then the window taken out of full
        /// screen; the first failure is given back. The window's own buttons are not read: the
        /// test holds none of them.
        fn with_head<T>(
            &mut self,
            made: &Made,
            inside: impl FnOnce(&mut Self, &mut Option<FullScreenHead>, HeadAnswer) -> Result<T, String>,
        ) -> Result<T, String> {
            self.with_head_after(
                made,
                |_| Ok(()),
                |session, head, answer, ()| inside(session, head, answer),
            )
        }

        /// As [`Session::with_head`], `inside` given also weak references to the window's own
        /// close, minimize and zoom, read in full screen before the first call, while the head
        /// holds none of its own: once its buttons are in the content view, the search by kind
        /// gives one of them (presentation.md 16.16 (a), the original buttons kept by the head).
        /// Weak, so that the test never keeps them alive: a head whose references give nothing
        /// says so (`SystemButtonsGone`), the test does not hide it; `inside` loads them with
        /// [`loaded`] when it judges.
        fn with_head_and_originals<T>(
            &mut self,
            made: &Made,
            inside: impl FnOnce(
                &mut Self,
                &mut Option<FullScreenHead>,
                HeadAnswer,
                [Weak<NSButton>; 3],
            ) -> Result<T, String>,
        ) -> Result<T, String> {
            self.with_head_after(
                made,
                |made| {
                    Ok(buttons_of(&made.appkit)?
                        .each_ref()
                        .map(Weak::from_retained))
                },
                inside,
            )
        }

        /// A moment of a caller (presentation.md 16.6) on the window of `made`, asked for by
        /// `cause`: the band read; out of full screen, the head given back first, then the buttons
        /// placed on the row (F35); in full screen, the head held on the row.
        fn moment(
            &self,
            made: &Made,
            head: &mut Option<FullScreenHead>,
            cause: &'static str,
        ) -> Result<Moment, String> {
            let band = read_menu_band(&handle_of(&made.window)?, self.main)
                .map_err(|error| format!("read_menu_band refused: {error}"))?;
            if band.full_screen {
                let answer = self.hold(made, head)?;
                return Ok(Moment {
                    cause,
                    full_screen: true,
                    held: head.is_some(),
                    gave_back: false,
                    said: format!("{answer:?}"),
                });
            }
            let given = head.take().map(|head| self.release(head, true));
            let placed = self.place(made, &ROW)?;
            Ok(Moment {
                cause,
                full_screen: false,
                held: false,
                gave_back: given.is_some(),
                said: format!("given back {given:?}, placed {placed:?}"),
            })
        }

        /// The window taken to full screen (`on`) or out of it by AppKit, `by` the way given, a
        /// moment run at each event at which a caller asks for the buttons again (presentation.md
        /// 15.4, 16.6), and at each change of the window's mask between full screen and not, until
        /// the frame stands still; each moment noted in `moments`.
        fn full_screen_with_moments(
            &mut self,
            made: &Made,
            (on, by): (bool, FullScreenBy),
            head: &mut Option<FullScreenHead>,
            moments: &mut Vec<Moment>,
        ) -> Result<(), String> {
            let mut events = self.windows.layout_events;
            let mut mask = in_full_screen(&made.appkit);
            self.full_screen_each_turn(made, on, by, &mut |session| {
                let events_now = session.windows.layout_events;
                let mask_now = in_full_screen(&made.appkit);
                let cause = if events_now != events {
                    Some(MOMENT_AT_AN_EVENT)
                } else if mask_now != mask {
                    Some(MOMENT_AT_THE_MASK)
                } else {
                    None
                };
                events = events_now;
                mask = mask_now;
                if let Some(cause) = cause {
                    moments.push(session.moment(made, head, cause)?);
                }
                Ok(())
            })
        }
    }

    /// What asks for a moment: an event at which a caller asks for the buttons again
    /// (presentation.md 15.4), a change of the window's mask between full screen and not, or the
    /// window just shown.
    const MOMENT_AT_AN_EVENT: &str = "an event";
    const MOMENT_AT_THE_MASK: &str = "the mask";
    const MOMENT_AT_THE_START: &str = "the window shown";

    /// What a moment of a caller saw and did (presentation.md 16.6), for the judgment and the
    /// notes.
    struct Moment {
        /// What asked for it (`MOMENT_AT_…`).
        cause: &'static str,
        /// Whether the band read said full screen.
        full_screen: bool,
        /// In full screen: whether a head is held after the call.
        held: bool,
        /// Out of full screen: whether a head was given back before the buttons were placed.
        gave_back: bool,
        /// What the calls answered.
        said: String,
    }

    impl core::fmt::Display for Moment {
        fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
            let place = if self.full_screen {
                "in full screen"
            } else {
                "out of full screen"
            };
            write!(f, "(at {}) {place}: {}", self.cause, self.said)
        }
    }

    /// The moments of a pass through full screen judged: one in full screen held the head, then
    /// one out of it gave the head back before placing the buttons (presentation.md 16.6). Red,
    /// naming the first that never came: without them, the judgment of the buttons left after the
    /// full screen would hold whatever the calls do.
    fn through_full_screen_judged(moments: &[Moment]) -> Result<(), String> {
        let held = moments
            .iter()
            .position(|moment| moment.full_screen && moment.held)
            .ok_or("never: a moment in full screen that held the head")?;
        check(
            moments
                .iter()
                .skip(held + 1)
                .any(|moment| !moment.full_screen && moment.gave_back),
            || "never: a moment back out of full screen that gave the head back".to_owned(),
        )
    }

    /// The buttons a person can see that act as `action`, in every window of the application: a
    /// window shown and not transparent, a button neither hidden nor under a hidden view, the views
    /// walked from the frame of each window (the parent of its content view), so that the buttons of
    /// a title bar count with those of a content view, and those of a bar AppKit keeps in a window of
    /// its own with those of ours (the frame is found as the view the content view shares with a
    /// button of the window: reading the parent of a view is not offered safely). For the notes,
    /// each says whether it is in `ours`, and where, in the coordinates of its window.
    fn seen_acting_as(main: MainThreadMarker, action: Sel, ours: &NSWindow) -> Vec<String> {
        let mut seen = Vec::new();
        for window in NSApplication::sharedApplication(main).windows().iter() {
            if !window.isVisible() || window.alphaValue() <= 0.0 {
                continue;
            }
            let Some(content) = window.contentView() else {
                continue;
            };
            // The frame: the view the content view shares with a button of the window's title
            // bar, if one is outside it; else the content view alone.
            let root = [
                NSWindowButton::CloseButton,
                NSWindowButton::MiniaturizeButton,
                NSWindowButton::ZoomButton,
            ]
            .into_iter()
            .filter_map(|kind| window.standardWindowButton(kind))
            .filter_map(|button| button.ancestorSharedWithView(&content))
            .find(|shared| !core::ptr::eq::<NSView>(&**shared, &*content))
            .unwrap_or(content);
            let mut views = vec![root];
            while let Some(view) = views.pop() {
                match view.downcast::<NSButton>() {
                    Ok(button) => {
                        if !button.isHiddenOrHasHiddenAncestor() && button.action() == Some(action)
                        {
                            let place = if core::ptr::eq::<NSWindow>(&*window, ours) {
                                "our window"
                            } else {
                                "another window"
                            };
                            let frame = button.convertRect_toView(button.bounds(), None);
                            seen.push(format!("{place} at {frame:?}"));
                        }
                    }
                    Err(view) => views.extend(view.subviews().iter()),
                }
            }
        }
        seen
    }

    /// The other windows of the application a person sees over the buttons of `ours` (the
    /// rectangle of the three, in the coordinates of the screens): a window shown and not
    /// transparent whose frame meets it, buttons in it or not (an image or a bar the system left
    /// on the screen). For the notes, each with its class, its level and its frame.
    fn windows_over_the_buttons(
        main: MainThreadMarker,
        ours: &NSWindow,
    ) -> Result<Vec<String>, String> {
        let [first, rest @ ..] = buttons_of(ours)?
            .map(|b| ours.convertRectToScreen(b.convertRect_toView(b.bounds(), None)));
        let group = rest.iter().fold(first, |group, rect| {
            let left = group.origin.x.min(rect.origin.x);
            let bottom = group.origin.y.min(rect.origin.y);
            let right = (group.origin.x + group.size.width).max(rect.origin.x + rect.size.width);
            let top = (group.origin.y + group.size.height).max(rect.origin.y + rect.size.height);
            NSRect::new(
                NSPoint::new(left, bottom),
                NSSize::new(right - left, top - bottom),
            )
        });
        let meets = |frame: NSRect| {
            frame.origin.x < group.origin.x + group.size.width
                && group.origin.x < frame.origin.x + frame.size.width
                && frame.origin.y < group.origin.y + group.size.height
                && group.origin.y < frame.origin.y + frame.size.height
        };
        Ok(NSApplication::sharedApplication(main)
            .windows()
            .iter()
            .filter(|window| !core::ptr::eq::<NSWindow>(&**window, ours))
            .filter(|window| window.isVisible() && window.alphaValue() > 0.0)
            .filter(|window| meets(window.frame()))
            .map(|window| {
                format!(
                    "{:?} at level {} framed {:?}",
                    window.class().name(),
                    window.level(),
                    window.frame()
                )
            })
            .collect())
    }

    /// Whether the window's mask says full screen.
    fn in_full_screen(window: &NSWindow) -> bool {
        window.styleMask().contains(NSWindowStyleMask::FullScreen)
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
            .all(|(a, b)| (a - b).abs() <= TOLERANCE)
        }
    }

    /// The frames the test reads itself: the container of the title bar (when found as the child,
    /// holding a button, of the view that button shares with the content view; the first of
    /// close, minimize and zoom still in the frame of the window gives it) and the three buttons;
    /// and the width of the window, from whose edges a side is measured.
    #[derive(Debug, Clone, Copy)]
    struct Seen {
        bar: Option<Frame>,
        buttons: [Frame; 3],
        window_width: f64,
    }

    /// The side of the window the buttons start from: the left, or the right in a language written
    /// from right to left.
    #[derive(Debug, Clone, Copy)]
    enum Side {
        Left,
        Right,
    }

    impl Side {
        /// What the distance of a frame from this side's edge is said as, in a failure.
        fn said(self) -> &'static str {
            match self {
                Side::Left => "",
                Side::Right => " from the right edge",
            }
        }
    }

    impl Seen {
        /// The side the buttons start from, read in their order: close right of zoom is the right.
        fn side(&self) -> Side {
            if self.buttons[0].left > self.buttons[2].left {
                Side::Right
            } else {
                Side::Left
            }
        }

        /// How far `frame` is from the edge of `side` of the window: its near edge.
        fn across(&self, frame: &Frame, side: Side) -> f64 {
            match side {
                Side::Left => frame.left,
                Side::Right => self.window_width - frame.right(),
            }
        }

        /// The point across (from the window's left edge) `distance` beside the group of the
        /// buttons, toward the far side of `side`.
        fn beside_the_group(&self, side: Side, distance: f64) -> f64 {
            match side {
                Side::Left => self.group().right() + distance,
                Side::Right => self.group().left - distance,
            }
        }

        /// The point across (from the window's left edge) `distance` from the window's far edge,
        /// the one opposite `side`.
        fn short_of_the_far_edge(&self, side: Side, distance: f64) -> f64 {
            match side {
                Side::Left => self.window_width - distance,
                Side::Right => distance,
            }
        }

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

    /// The window's own button behind `kept`, or the failure if AppKit let it go: the head's
    /// reference then gives nothing too, and the first call to see it answers
    /// `Unheld { SystemButtonsGone }` (presentation.md 16.16 (a)). A test keeps only the weak
    /// reference and loads it when it judges, so that it never keeps the button alive.
    fn loaded(kept: &Weak<NSButton>) -> Result<Retained<NSButton>, String> {
        kept.load()
            .ok_or_else(|| "a button of the window, read before the first call, is gone".to_owned())
    }

    /// The frame of the window: the view a button of its title bar shares with the content view.
    fn frame_view(
        window: &NSWindow,
        button: &objc2_app_kit::NSButton,
    ) -> Result<Retained<NSView>, String> {
        let content = window
            .contentView()
            .ok_or("the window has no content view")?;
        button
            .ancestorSharedWithView(&content)
            .ok_or_else(|| "the button and the content share no view".to_owned())
    }

    /// A rectangle in the coordinates of a window `window_height` high (origin at the bottom), from
    /// its top-left corner.
    fn from_top_left(window_height: f64, rect: NSRect) -> Frame {
        Frame {
            left: rect.origin.x,
            top: window_height - rect.origin.y - rect.size.height,
            width: rect.size.width,
            height: rect.size.height,
        }
    }

    /// The frames of the title bar of `window`, as the test reads them.
    fn seen(window: &NSWindow) -> Result<Seen, String> {
        let size = window.frame().size;
        let top_left = |rect: NSRect| from_top_left(size.height, rect);
        let buttons = buttons_of(window)?;
        let bar = buttons.iter().find_map(|button| {
            let frame = frame_view(window, button).ok()?;
            frame
                .subviews()
                .iter()
                .find(|child| button.isDescendantOf(child))
                .map(|container| top_left(frame.convertRect_toView(container.frame(), None)))
        });
        Ok(Seen {
            bar,
            buttons: buttons
                .each_ref()
                .map(|button| top_left(button.convertRect_toView(button.bounds(), None))),
            window_width: size.width,
        })
    }

    /// Whether the buttons are at the row: each centred in it, the first at the margin, the gaps
    /// the system put between them (read in `system`) kept. The margin and the gaps are measured
    /// from the side the system started the buttons from (read in `system`, before any call): the
    /// left edge, or the right edge in a language written from right to left.
    fn at_row(seen: &Seen, system: &Seen) -> Result<(), String> {
        let side = system.side();
        for (index, button) in seen.buttons.iter().enumerate() {
            check(
                (button.centre_down() - ROW_CENTRE).abs() <= TOLERANCE,
                || {
                    format!(
                        "button {index} centred at {} down, the row at {ROW_CENTRE}",
                        button.centre_down()
                    )
                },
            )?;
        }
        let first = seen.across(&seen.buttons[0], side);
        check((first - ROW.left_pt).abs() <= TOLERANCE, || {
            format!(
                "the first button at {first}{}, the margin is {}",
                side.said(),
                ROW.left_pt
            )
        })?;
        for index in 1..seen.buttons.len() {
            let gap = seen.across(&seen.buttons[index], side) - first;
            let system_gap = system.across(&system.buttons[index], side)
                - system.across(&system.buttons[0], side);
            check((gap - system_gap).abs() <= TOLERANCE, || {
                format!("button {index} at {gap} from the first, the system had {system_gap}")
            })?;
        }
        Ok(())
    }

    /// The parts of a placement: the group of the frames answered (the rectangle of the plan),
    /// whether it wrote, the place before; or the failure.
    fn placed(answer: ButtonsPlacement) -> Result<([f64; 4], bool, Option<TitleBarPlace>), String> {
        match answer {
            ButtonsPlacement::Placed {
                buttons_pt,
                moved,
                before,
            } => Ok((button_group(&buttons_pt), moved, before)),
            other => Err(format!("{other:?} where Placed was due")),
        }
    }

    /// A window placed at the row by a first call, which wrote.
    struct PlacedWindow {
        made: Made,
        /// The frames the system had, read before the placement.
        system: Seen,
        /// The group of the buttons the placement answered.
        group: Frame,
        /// The place before, the placement gave.
        before: TitleBarPlace,
    }

    /// A window placed at the row, checked; the system's frames read before, the group answered,
    /// and the place before.
    fn placed_window(session: &mut Session) -> Result<PlacedWindow, String> {
        let made = session.editor_window(SIZE)?;
        let system = seen(&made.appkit)?;
        let ([left, top, width, height], moved, before) = placed(session.place(&made, &ROW)?)?;
        check(moved, || "the first placement wrote nothing".to_owned())?;
        let before = before.ok_or("a placement that wrote gave no place")?;
        at_row(&seen(&made.appkit)?, &system)?;
        Ok(PlacedWindow {
            made,
            system,
            group: Frame {
                left,
                top,
                width,
                height,
            },
            before,
        })
    }

    /// The buttons follow the row: centred, the first at the margin, the gaps of the system kept;
    /// the group answered is the one read; the weak reference to the container holds (AppKit
    /// takes it).
    fn system_buttons_follow_the_row(session: &mut Session) -> Ran {
        let PlacedWindow {
            made,
            system,
            group,
            before,
        } = placed_window(session)?;
        println!("    note: the system place: {system:?}");
        let now = seen(&made.appkit)?;
        println!("    note: placed: {now:?}");
        let read = now.group();
        check(group.near(&read), || {
            format!("the group answered {group:?}, read {read:?}")
        })?;
        check(before.bar_alive(), || {
            "the weak reference to the bar is empty".to_owned()
        })?;
        Ok(Outcome::Passed)
    }

    /// A second call finds the buttons in place: it answers `moved: false`, no place, and nothing
    /// moves.
    fn system_buttons_second_call_moves_nothing(session: &mut Session) -> Ran {
        let PlacedWindow { made, .. } = placed_window(session)?;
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
            (
                SystemButtonsRow {
                    top_pt: f64::NAN,
                    ..ROW
                },
                TOLERANCE,
            ),
            (
                SystemButtonsRow {
                    left_pt: -1.0,
                    ..ROW
                },
                TOLERANCE,
            ),
            (
                SystemButtonsRow {
                    height_pt: low,
                    ..ROW
                },
                TOLERANCE,
            ),
            (ROW, 0.0),
        ];
        let handle = handle_of(&made.window)?;
        for (row, tolerance) in rows {
            let mut plan = RealPlan::Row(ButtonsOnRow::new(row, tolerance));
            let answer = place_system_buttons(&handle, session.main, &mut plan);
            check(matches!(answer, Err(BridgeError::ButtonRowInvalid)), || {
                format!("{row:?} at {tolerance} answered {answer:?}")
            })?;
            check(seen(&made.appkit)?.same(&system), || {
                format!("a frame moved before the refusal of {row:?} at {tolerance}")
            })?;
        }
        Ok(Outcome::Passed)
    }

    /// Two title bars not built as the function expects, each made by a safe call of AppKit, no
    /// frame moved on either.
    ///
    /// Minimize moved out of the bar, into the content view: the container is found, but the three
    /// buttons are not the children of one view of it; a valid row, which would write, answers
    /// `Unplaced { as_before: true }` (the parent checked before the first write).
    ///
    /// Close taken out of the bar: the container is not found; a valid row and a row lower than a
    /// button both answer `Unplaced { as_before: true }`, the plan judging the row on the reading,
    /// after the search of the container (presentation.md 16.16 (a), the differences of order).
    /// Minimize in the content: the container is found, and the low row is refused by the plan
    /// before the parent of the buttons is checked.
    ///
    /// Red if a valid row answers anything but `Unplaced { as_before: true }`, if the low row
    /// answers otherwise than said, or if a frame moved: the container's (found by the test
    /// through minimize when close is out) and the three buttons'.
    fn button_row_invalid_is_refused_on_a_bar_built_otherwise(session: &mut Session) -> Ran {
        /// How the bar is built otherwise.
        enum Otherwise {
            MinimizeInTheContent,
            CloseTakenOut,
        }
        for how in [Otherwise::MinimizeInTheContent, Otherwise::CloseTakenOut] {
            let made = session.editor_window(SIZE)?;
            let buttons = buttons_of(&made.appkit)?;
            let (taken, out) = match how {
                Otherwise::MinimizeInTheContent => {
                    let content = made.appkit.contentView().ok_or("no content view")?;
                    content.addSubview(&buttons[1]);
                    (1, "minimize")
                }
                Otherwise::CloseTakenOut => {
                    buttons[0].removeFromSuperview();
                    (0, "close")
                }
            };
            let otherwise = seen(&made.appkit)?;
            // The container is compared too: found by close, or by minimize once close is out.
            check(otherwise.bar.is_some(), || {
                format!("{out} out of the bar: the test finds no container to compare")
            })?;
            let answer = session.place(&made, &ROW)?;
            check(
                matches!(answer, ButtonsPlacement::Unplaced { as_before: true }),
                || format!("{out} out of the bar: a valid row answered {answer:?}"),
            )?;
            let low = SystemButtonsRow {
                height_pt: otherwise.buttons[taken].height - 1.0,
                ..ROW
            };
            let answer = place_system_buttons(
                &handle_of(&made.window)?,
                session.main,
                &mut RealPlan::on(&low),
            );
            let due = match how {
                Otherwise::MinimizeInTheContent => {
                    matches!(answer, Err(BridgeError::ButtonRowInvalid))
                }
                Otherwise::CloseTakenOut => {
                    matches!(answer, Ok(ButtonsPlacement::Unplaced { as_before: true }))
                }
            };
            check(due, || {
                format!("{out} out of the bar: {low:?} answered {answer:?}")
            })?;
            check(seen(&made.appkit)?.same(&otherwise), || {
                format!("{out} out of the bar: a frame moved")
            })?;
        }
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
    /// of the row beside the group toward the far side (right of it from left to right, left of it
    /// from right to left), where the header has its controls, give the content view (or
    /// a view in it), at the middle of the row and in the band the container gained by growing
    /// (from the bottom of the system's bar to the bottom of the row: its middle, and one point
    /// above the row's bottom): the grown container takes no click of the header. First, the band
    /// is checked to be one: the system's container ends above the row's bottom, and the placed one
    /// reaches it. Red if the container did not grow to the row's bottom, if a button is not given
    /// at its centre, or if one of those points gives another view.
    fn system_buttons_clicks_reach_them_and_the_header_beside(session: &mut Session) -> Ran {
        let PlacedWindow { made, system, .. } = placed_window(session)?;
        let system_bar = system
            .bar
            .ok_or("the container of the system is not found")?;
        let system_bottom = system_bar.top + system_bar.height;
        let now = seen(&made.appkit)?;
        let bar = now
            .bar
            .ok_or("the container is not found after the placement")?;
        check(system_bottom < ROW_BOTTOM, || {
            format!("the system's container ends at {system_bottom}, past the row's bottom")
        })?;
        check(bar.top + bar.height >= ROW_BOTTOM - TOLERANCE, || {
            format!(
                "the container ends at {}, short of the row's bottom at {ROW_BOTTOM}: no band \
                     was gained",
                bar.top + bar.height
            )
        })?;
        let downs = [
            ROW_CENTRE,
            (system_bottom + ROW_BOTTOM) / 2.0,
            ROW_BOTTOM - INSIDE_THE_ROW,
        ];
        let buttons = buttons_of(&made.appkit)?;
        let frame = frame_view(&made.appkit, &buttons[0])?;
        let content = made.appkit.contentView().ok_or("no content view")?;
        let size = made.appkit.frame().size;
        let at = |left: f64, down: f64| hit_at(&frame, size.height, left, down);
        for (index, (button, read)) in buttons.iter().zip(now.buttons.iter()).enumerate() {
            let hit = at(read.left + read.width / 2.0, read.centre_down());
            check(
                hit.as_ref().is_some_and(|view| view.isDescendantOf(button)),
                || format!("the centre of button {index} gives {hit:?}"),
            )?;
        }
        let side = system.side();
        let beside = now.beside_the_group(side, BESIDE_THE_GROUP);
        let controls = CONTROLS_FROM_THE_FAR_EDGE
            .iter()
            .map(|&from_far| now.short_of_the_far_edge(side, from_far));
        for left in core::iter::once(beside).chain(controls) {
            for down in downs {
                let hit = at(left, down);
                check(
                    hit.as_ref()
                        .is_some_and(|view| view.isDescendantOf(&content)),
                    || {
                        format!(
                            "the row at {left} across, {down} down gives {hit:?}, not the \
                             content view"
                        )
                    },
                )?;
            }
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
    /// beside the group toward the far side, between the two bottoms, does not give the content
    /// view (or a view in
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
        check(bar.height <= highest + TOLERANCE, || {
            format!(
                "the container is {} high, past {highest}: it overflows under the header",
                bar.height
            )
        })?;
        let buttons = buttons_of(&made.appkit)?;
        let frame = frame_view(&made.appkit, &buttons[0])?;
        let content = made.appkit.contentView().ok_or("no content view")?;
        let left = now.beside_the_group(system.side(), BESIDE_THE_GROUP);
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

    /// A resizing by winit in [`RESIZE_STEPS`] steps, the call again after each, as on `Resized`
    /// during a drag of the corner: after each call, and once the window is laid out, the buttons
    /// are at the row. A note says how many of the calls wrote (a call that writes makes two
    /// copies of a list of children, one that only reads makes one: presentation.md 15.13 (g)),
    /// and how many times AppKit had laid the buttons out again before the call; then whether a
    /// call once the window is laid out, without a resizing, wrote.
    fn system_buttons_follow_after_resize(session: &mut Session) -> Ran {
        let PlacedWindow { made, system, .. } = placed_window(session)?;
        let mut wrote = 0;
        let mut laid_out_again = 0;
        for step in 1..=RESIZE_STEPS {
            let part = f64::from(step) / f64::from(RESIZE_STEPS);
            let size = LogicalSize::new(
                SIZE.width + (LARGER.width - SIZE.width) * part,
                SIZE.height + (LARGER.height - SIZE.height) * part,
            );
            // The call comes right after the resizing, before the layout of the next image, as
            // the call on `Resized` does.
            let _ = made.window.request_inner_size(size);
            if at_row(&seen(&made.appkit)?, &system).is_err() {
                laid_out_again += 1;
            }
            let (_, moved, _) = placed(session.place(&made, &ROW)?)?;
            if moved {
                wrote += 1;
            }
            at_row(&seen(&made.appkit)?, &system)
                .map_err(|off| format!("step {step}, after the call: {off}"))?;
            session.turn()?;
        }
        session.still(&made.appkit)?;
        println!(
            "    note: {}, resized by winit: of {RESIZE_STEPS} calls after a resizing, {wrote} \
             wrote (two copies of a list each) and {} only read (one); before the call, AppKit \
             had laid the buttons out again {laid_out_again} times",
            session.windows_seen(),
            RESIZE_STEPS - wrote
        );
        at_row(&seen(&made.appkit)?, &system)
            .map_err(|off| format!("after the calls and the layout: {off}"))?;
        let (_, moved, _) = placed(session.place(&made, &ROW)?)?;
        println!("    note: a call once laid out, without a resizing, wrote: {moved}");
        Ok(Outcome::Passed)
    }

    /// A placement, then the putting back of its place: the frames are those read before any
    /// placement.
    fn system_buttons_restore_returns_the_system_place(session: &mut Session) -> Ran {
        let PlacedWindow {
            made,
            system,
            before,
            ..
        } = placed_window(session)?;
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
        let PlacedWindow { made, system, .. } = placed_window(session)?;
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
        let PlacedWindow { made, system, .. } = placed_window(session)?;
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

    /// In full screen, the function answers `SystemPlaced` and writes nothing. The window leaves
    /// full screen before any failure is given back.
    fn system_buttons_left_alone_in_full_screen(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let PlacedWindow { made, .. } = placed_window(session)?;
        let (before, answer, after) = session.through_full_screen(&made, |session| {
            let before = seen(&made.appkit)?;
            let answer = session.place(&made, &ROW)?;
            let after = seen(&made.appkit)?;
            Ok((before, answer, after))
        })?;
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
        let PlacedWindow { made, system, .. } = placed_window(session)?;
        session.through_full_screen(&made, |_| Ok(()))?;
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

    /// Three rounds, each on a window of its own, placed, then put back with the place kept after
    /// a change: resized larger; resized narrower; taken in and out of full screen (shown windows
    /// only). Each time, the container and the buttons are those of a second window of the same
    /// options and size, never placed. In the third round, `SystemPlaced` is taken if AppKit
    /// rebuilt the bar; a note says which, and whether the weak reference of the old container
    /// emptied. The notes say whether the windows were shown or hidden.
    fn system_buttons_restore_after_resize(session: &mut Session) -> Ran {
        for size in [LARGER, NARROWER] {
            let PlacedWindow { made, before, .. } = placed_window(session)?;
            // Put back right after the resizing, the container already at the new width, before
            // AppKit lays the bar out again for the next image.
            let _ = made.window.request_inner_size(size);
            let (_, moved, _) = placed(session.restore(&made, &before)?)?;
            session.still(&made.appkit)?;
            println!(
                "    note: {}, {size:?}: the putting back moved: {moved}",
                session.windows_seen()
            );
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
        let PlacedWindow { made, before, .. } = placed_window(session)?;
        session.through_full_screen(&made, |_| Ok(()))?;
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

    /// A window of a size that is not a whole number of points.
    const UNEVEN: LogicalSize<f64> = LogicalSize::new(800.5, 499.5);

    /// The real plan of a placement, read back off the target, whose putting back is not finite:
    /// the guard of the bridge writes back the frames it read.
    struct PutBackNotFinite(RealPlan);

    impl TitleBarPlan for PutBackNotFinite {
        fn judge_alone(&mut self) -> bool {
            self.0.judge_alone()
        }

        fn first(&mut self, read: &TitleBarRead, kept: Option<&PlaceNumbers>) -> TitleBarStep {
            self.0.first(read, kept)
        }

        fn holds(&mut self, _back: &TitleBarRead) -> bool {
            false
        }

        fn put_back(&mut self, now: &TitleBarRead) -> TitleBarWrite {
            let mut put = self.0.put_back(now);
            put.container_pt[3] = f64::NAN;
            put
        }

        fn as_before(&mut self, _back: &TitleBarRead) -> bool {
            false
        }
    }

    /// `title_bar_guard_round_trip_exact` (presentation.md 16.16 (f)): on a window of a size that
    /// is not a whole number of points, a placement whose putting back is not finite; the guard
    /// writes back the frames read before the first write, through the change of coordinates of
    /// every write, and the bridge compares the frames read back to them, to the bit. Red if the
    /// answer is not `Unplaced { as_before: true }` (the round trip not exact), or if a frame
    /// moved.
    fn title_bar_guard_round_trip_exact(session: &mut Session) -> Ran {
        let made = session.editor_window(UNEVEN)?;
        let system = seen(&made.appkit)?;
        let answer = place_system_buttons(
            &handle_of(&made.window)?,
            session.main,
            &mut PutBackNotFinite(RealPlan::on(&ROW)),
        );
        check(
            matches!(answer, Ok(ButtonsPlacement::Unplaced { as_before: true })),
            || format!("the guard answered {answer:?}"),
        )?;
        check(seen(&made.appkit)?.same(&system), || {
            "a frame moved".to_owned()
        })?;
        Ok(Outcome::Passed)
    }

    /// The parts of a head held: the group, the bar, whether the call wrote; or the failure.
    fn held(answer: HeadAnswer) -> Result<([f64; 4], BarState, bool), String> {
        match answer {
            HeadAnswer::Held {
                buttons_pt,
                bar,
                wrote,
            } => Ok((button_group(&buttons_pt), bar, wrote)),
            other => Err(format!("{other:?} where Held was due")),
        }
    }

    /// The rank of close, minimize and zoom among the three buttons.
    const CLOSE: usize = 0;
    const MINIMIZE: usize = 1;
    const ZOOM: usize = 2;

    /// The buttons among the children of the content view of `window`: the ones made by AppKit.
    fn buttons_in_content(window: &NSWindow) -> Result<Vec<Retained<NSButton>>, String> {
        let content = window.contentView().ok_or("no content view")?;
        Ok(content
            .subviews()
            .iter()
            .filter_map(|child| child.downcast::<NSButton>().ok())
            .collect())
    }

    /// The buttons made by AppKit in the content view of `window`, read by the test among the
    /// children of the content view, in their order from the starting side of `side`: close,
    /// minimize, zoom. Red if there are not three.
    fn made_buttons(window: &NSWindow, side: Side) -> Result<[Retained<NSButton>; 3], String> {
        let mut found = buttons_in_content(window)?;
        found.sort_by(|a, b| {
            let (a, b) = (a.frame().origin.x, b.frame().origin.x);
            match side {
                Side::Left => a.total_cmp(&b),
                Side::Right => b.total_cmp(&a),
            }
        });
        let count = found.len();
        <[Retained<NSButton>; 3]>::try_from(found).map_err(|_| {
            format!("{count} buttons in the content view where the three made were due")
        })
    }

    /// The frames of the buttons made, read by the test from the window's top-left corner.
    fn made_seen(window: &NSWindow, buttons: &[Retained<NSButton>; 3]) -> Seen {
        let size = window.frame().size;
        Seen {
            bar: None,
            buttons: buttons.each_ref().map(|button| {
                from_top_left(
                    size.height,
                    button.convertRect_toView(button.bounds(), None),
                )
            }),
            window_width: size.width,
        }
    }

    /// The view the hit test of the content view gives at the centre of `frame` (from the
    /// window's top-left corner), the point in the coordinates of the parent of the content view,
    /// those of the window (presentation.md 16.4 step 8).
    fn hit_at_centre(window: &NSWindow, frame: &Frame) -> Result<Option<Retained<NSView>>, String> {
        let content = window.contentView().ok_or("no content view")?;
        Ok(hit_at(
            &content,
            window.frame().size.height,
            frame.left + frame.width / 2.0,
            frame.centre_down(),
        ))
    }

    /// presentation.md 16.10: out of full screen, the call answers `NotFullScreen`, on a window
    /// without decorations `NoButtons`; no head is held and no frame moved. Runs in hidden windows
    /// too. Red if an answer is another, a head is held, or a frame moved.
    fn full_screen_head_answers_out_of_full_screen(session: &mut Session) -> Ran {
        let made = session.editor_window(SIZE)?;
        let before = seen(&made.appkit)?;
        let mut head = None;
        let answer = session.hold(&made, &mut head)?;
        check(matches!(answer, HeadAnswer::NotFullScreen), || {
            format!("out of full screen the answer is {answer:?}")
        })?;
        check(head.is_none(), || {
            "a head held out of full screen".to_owned()
        })?;
        check(seen(&made.appkit)?.same(&before), || {
            "a frame moved out of full screen".to_owned()
        })?;
        drop(made);
        let bare = session.open(
            Window::default_attributes()
                .with_inner_size(SIZE)
                .with_decorations(false),
        )?;
        let before = seen(&bare.appkit).ok();
        let answer = session.hold(&bare, &mut head)?;
        check(matches!(answer, HeadAnswer::NoButtons), || {
            format!("a window without decorations answered {answer:?}")
        })?;
        check(head.is_none(), || {
            "a head held on a window without decorations".to_owned()
        })?;
        let after = seen(&bare.appkit).ok();
        check(
            both_or_neither(before.as_ref(), after.as_ref(), Seen::same),
            || "a frame of a window without decorations moved".to_owned(),
        )?;
        Ok(Outcome::Passed)
    }

    /// presentation.md 16.16 (a), the original buttons kept by the head: what the search of
    /// AppKit for a button by its kind (`standardWindowButton`) gives, three states read one after
    /// the other, out of full screen. Case A: the window's own close in its place, a close made by
    /// the factory in the content view: the window's own. Case B: the window's own taken out of its
    /// view, none made in the window: the window's own still, against the letter of its page, which
    /// says none (the call that makes the head's buttons at the ordinary entry depends on it: the
    /// window's own are then in the detached bar). Case C: the window's own out of its view, a close
    /// made in the content view: the one made. It tests AppKit, not our code: red one day, AppKit
    /// changed the fact, and the head goes back to its design (16.16 (a), (2) and (4)). In its own
    /// window, closed at the end: the window's own close taken out of its view is not put back.
    /// Runs in hidden windows.
    fn system_button_lookup_gives_a_made_button(session: &mut Session) -> Ran {
        let made = session.editor_window(SIZE)?;
        let kind = NSWindowButton::CloseButton;
        let original = made
            .appkit
            .standardWindowButton(kind)
            .ok_or("no close button")?;
        let ours = NSWindow::standardWindowButton_forStyleMask(
            kind,
            made.appkit.styleMask(),
            session.main,
        )
        .ok_or("the factory made no close button")?;
        let content = made.appkit.contentView().ok_or("no content view")?;
        let lookup = || {
            made.appkit
                .standardWindowButton(kind)
                .map(|found| Retained::as_ptr(&found))
        };
        content.addSubview(&ours);
        let case_a = lookup();
        ours.removeFromSuperview();
        original.removeFromSuperview();
        let case_b = lookup();
        content.addSubview(&ours);
        let case_c = lookup();
        ours.removeFromSuperview();
        drop(made);
        let (original, ours) = (Retained::as_ptr(&original), Retained::as_ptr(&ours));
        println!(
            "    note: {}: the window's own {original:?}, the one made {ours:?}; case A {case_a:?}, \
             case B {case_b:?}, case C {case_c:?}",
            session.windows_seen()
        );
        check(case_a == Some(original), || {
            format!("case A gives {case_a:?}, not the window's own")
        })?;
        check(case_b == Some(original), || {
            format!("case B gives {case_b:?}, not the window's own out of its view")
        })?;
        check(case_c == Some(ours), || {
            format!("case C gives {case_c:?}, not the one made")
        })?;
        Ok(Outcome::Passed)
    }

    /// presentation.md 16.10 and 16.15 (a): the band read out of full screen, then in it (shown
    /// windows). Red if, out of full screen, the band says full screen, or the height of the menu
    /// bar shown is zero while the system says the menu bar is visible; then, judging the margin,
    /// first if the band does not say full screen, and on a screen with a housing of a camera (its
    /// safe area not zero) if the system leaves less room above the window than the safe area. The
    /// room left is raw in and out of full screen: out of it, it is noted, never expected zero.
    /// The values are noted (the unit of the height the main menu reports among them); on a screen
    /// without a housing, its part says "skipped" in a note. The reserved band itself is computed
    /// and tested outside the bridge (`t3dd_platform`, `reserved_menu_band`).
    fn menu_band_read(session: &mut Session) -> Ran {
        let made = session.editor_window(SIZE)?;
        let handle = handle_of(&made.window)?;
        let band = read_menu_band(&handle, session.main)
            .map_err(|error| format!("read_menu_band refused: {error}"))?;
        println!(
            "    note: {}, out of full screen: {band:?}; the room left above the window, raw: {}",
            session.windows_seen(),
            band.left_by_system_pt
        );
        check(!band.full_screen, || {
            format!("out of full screen, said full screen: {band:?}")
        })?;
        if band.scale == 0.0 {
            println!("    note: the window has no screen: the band reads zeros");
        } else if NSMenu::menuBarVisible(session.main) {
            check(band.menu_shown_pt > 0.0, || {
                format!("the menu bar visible, its height read is zero: {band:?}")
            })?;
        } else {
            println!("    note: the menu bar is not visible: its height shown is not checked");
        }
        if !session.shown {
            println!("    note: the part in full screen: {NEEDS_SHOWN}");
            return Ok(Outcome::Passed);
        }
        let main = session.main;
        let band = session.through_full_screen(&made, |_| {
            read_menu_band(&handle, main)
                .map_err(|error| format!("read_menu_band refused: {error}"))
        })?;
        println!("    note: in full screen: {band:?}");
        check(band.full_screen, || {
            format!("the margin judged on a band not in full screen: {band:?}")
        })?;
        if band.safe_top_pt > 0.0 {
            check(
                band.left_by_system_pt + TOLERANCE >= band.safe_top_pt,
                || {
                    format!(
                        "a screen with a housing, the system leaves less than its safe area: {band:?}"
                    )
                },
            )?;
        } else {
            println!(
                "    note: the part of a screen without a housing of a camera: skipped (none \
                 plugged in); the values above are those of this screen"
            );
        }
        Ok(Outcome::Passed)
    }

    /// presentation.md 16.10: in full screen and after the call, the three buttons made are in the
    /// content view of our window, centred on the row to the tolerance, the first at the margin,
    /// at the gaps of the system; each takes the hit test of the content view at its centre. Red
    /// if one of those is not so.
    fn full_screen_head_buttons_on_the_row(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let made = session.editor_window(SIZE)?;
        let system = seen(&made.appkit)?;
        session.with_head(&made, |_, _, answer| {
            let (group, bar, wrote) = held(answer)?;
            println!("    note: held: the bar {bar:?}, wrote {wrote}, the group {group:?}");
            let buttons = made_buttons(&made.appkit, system.side())?;
            let now = made_seen(&made.appkit, &buttons);
            println!("    note: the buttons made: {now:?}");
            at_row(&now, &system)?;
            for (index, (button, frame)) in buttons.iter().zip(now.buttons.iter()).enumerate() {
                let hit = hit_at_centre(&made.appkit, frame)?;
                check(
                    hit.as_ref().is_some_and(|view| view.isDescendantOf(button)),
                    || format!("the centre of button {index} gives {hit:?}"),
                )?;
            }
            Ok(Outcome::Passed)
        })
    }

    /// presentation.md 16.10: the window that holds our close button in full screen (read before
    /// the first call, while the head holds no button: presentation.md 16.16 (a)) is not ours, its
    /// content view hidden, and it ignores the mouse; the state says `Hidden`. A note says whether
    /// it existed at the call that follows the entry. Red if one of those is not so (the stop of
    /// presentation.md 16.12 (a)).
    fn full_screen_head_hides_the_bar(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let made = session.editor_window(SIZE)?;
        session.with_head_and_originals(&made, |_, _, answer, originals| {
            let (_, bar, _) = held(answer)?;
            println!("    note: at the call that follows the entry, the bar is {bar:?}");
            check(bar == BarState::Hidden, || {
                format!("the state of the bar is {bar:?}")
            })?;
            let close = loaded(&originals[CLOSE])?;
            let (window, content) = bar_of(&made.appkit, &close)?;
            check(content.isHidden(), || {
                "the content view of the bar is not hidden".to_owned()
            })?;
            check(window.ignoresMouseEvents(), || {
                "the window of the bar does not ignore the mouse".to_owned()
            })?;
            Ok(Outcome::Passed)
        })
    }

    /// presentation.md 16.10: a second call, nothing changed, answers `wrote: false`, finds the
    /// bar and keeps it hidden (`Hidden`), and no frame of the buttons made moves. Red if it says
    /// it wrote, if the bar is another (the window's own buttons looked for by their kind at every
    /// call: `InWindow`, presentation.md 16.16 (a)), or a frame moved. (Its allocations:
    /// `full_screen_head_second_call_allocates_nothing`.)
    fn full_screen_head_second_call_writes_nothing(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let made = session.editor_window(SIZE)?;
        let system = seen(&made.appkit)?;
        session.with_head(&made, |session, head, answer| {
            let _ = held(answer)?;
            let buttons = made_buttons(&made.appkit, system.side())?;
            let first = made_seen(&made.appkit, &buttons);
            let (_, bar, wrote) = held(session.hold(&made, head)?)?;
            check(!wrote, || "the second call wrote".to_owned())?;
            check(bar == BarState::Hidden, || {
                format!("at the second call, the bar is {bar:?}")
            })?;
            check(made_seen(&made.appkit, &buttons).same(&first), || {
                "a frame of a button made moved".to_owned()
            })?;
            Ok(Outcome::Passed)
        })
    }

    /// The real plan of the head, whose read back never holds: what it wrote must be undone.
    /// It keeps what the real plan gave to put above, and the read back it was given: what proves
    /// the buttons were put above before being put back.
    struct NeverHolds {
        plan: RealHead,
        raise: Option<[bool; 3]>,
        back: Option<HeadBack>,
    }

    impl HeadPlan for NeverHolds {
        fn judge_alone(&mut self) -> bool {
            self.plan.judge_alone()
        }

        fn first(&mut self, read: &HeadRead) -> HeadStep {
            let step = self.plan.first(read);
            if let HeadStep::Write(write) = step {
                self.raise = Some(write.raise);
            }
            step
        }

        fn holds(&mut self, back: &HeadBack) -> bool {
            self.back = Some(*back);
            false
        }
    }

    /// The children of the content view of `window`, by address, from the lowest.
    fn children_of(window: &NSWindow) -> Result<Vec<*const NSView>, String> {
        let content = window.contentView().ok_or("no content view")?;
        Ok(content
            .subviews()
            .iter()
            .map(|child| Retained::as_ptr(&child))
            .collect())
    }

    /// presentation.md 16.16 (b) and (f): a view put above the buttons of a head held (as the
    /// surface recreated is); the real plan puts them above again, then the read back does not
    /// hold: the call answers `Unheld { OffTarget }`, the three buttons were above the cover at the
    /// read back, and the order of the children of the content view, read again, is the one of
    /// before the call. Red if the rank is not undone, or if the buttons were never put above.
    fn full_screen_head_raise_undone(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let made = session.editor_window(SIZE)?;
        session.with_head(&made, |session, head, answer| {
            let _ = held(answer)?;
            let content = made.appkit.contentView().ok_or("no content view")?;
            let cover = NSView::initWithFrame(NSView::alloc(session.main), content.bounds());
            content.addSubview(&cover);
            let before = children_of(&made.appkit)?;
            let mut plan = NeverHolds {
                plan: RealHead::on_row(),
                raise: None,
                back: None,
            };
            let answer = handle_of(&made.window).and_then(|handle| {
                hold_full_screen_head(&handle, session.main, &mut plan, head)
                    .map_err(|error| format!("hold_full_screen_head refused: {error}"))
            });
            let after = children_of(&made.appkit);
            // Taken out before any early return: the views after this test see no cover.
            cover.removeFromSuperview();
            let (answer, after) = (answer?, after?);
            let why = UnheldWhy::OffTarget;
            check(answer == HeadAnswer::Unheld { why }, || {
                format!("{answer:?} where Unheld {{ OffTarget }} was due")
            })?;
            // The three buttons were put above the cover before being put back: the plan gave
            // them to put above, and each took the hit test at the read back.
            check(plan.raise == Some([true; 3]), || {
                format!("the plan did not put the three above: {:?}", plan.raise)
            })?;
            let covered = plan.back.map(|back| back.covered);
            check(covered == Some([false; 3]), || {
                format!("the buttons were not above the cover at the read back: {covered:?}")
            })?;
            check(after == before, || {
                format!("the order of the children changed: {before:?}, then {after:?}")
            })?;
            Ok(Outcome::Passed)
        })
    }

    /// presentation.md 16.10, 16.4 (costs): `read_menu_band` then a second `hold`, nothing changed,
    /// allocate nothing. Before the count is read, the answer measured is checked to be `Held {
    /// bar: Hidden, wrote: false }`: the path measured is the one of a bar found and compared to
    /// the one held, the window's own buttons read through the references the head keeps
    /// (presentation.md 16.16 (a)). Red if the path is another, or if they allocate (a test of
    /// allocation, without debug assertions: the step `bridge-alloc`, with `--shown`).
    fn full_screen_head_second_call_allocates_nothing(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let made = session.editor_window(SIZE)?;
        let handle = handle_of(&made.window)?;
        let main = session.main;
        session.with_head(&made, |_, head, answer| {
            let _ = held(answer)?;
            let mut read = None;
            let mut plan = RealHead::on_row();
            let counted = allocation_counter::measure(|| {
                let band = read_menu_band(&handle, main);
                read = Some((band, hold_full_screen_head(&handle, main, &mut plan, head)));
            });
            let (band, answer) = read.ok_or("the measure ran nothing")?;
            band.map_err(|error| format!("read_menu_band refused: {error}"))?;
            let (_, bar, wrote) = held(answer.map_err(|error| format!("hold refused: {error}"))?)?;
            check(!wrote, || "the second call wrote".to_owned())?;
            check(bar == BarState::Hidden, || {
                format!("the path measured is not the one of a bar found: the bar {bar:?}")
            })?;
            check(counted.count_total == 0, || {
                format!("{} allocations", counted.count_total)
            })?;
            Ok(Outcome::Passed)
        })
    }

    /// presentation.md 16.10: after `show_full_screen_signs(…, true)`, close and zoom made are in
    /// relief and minimize is not; after `false`, none is. The buttons are read by the hit test of
    /// the content view at their centres, the view given taken as a control by the safe
    /// conversion of `objc2`, never through the head. Red if one of those is not so. (The sign
    /// itself is looked at by hand; its allocations: `full_screen_head_signs_allocate_nothing`.)
    fn full_screen_head_signs_follow_the_pointer(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let made = session.editor_window(SIZE)?;
        let system = seen(&made.appkit)?;
        let main = session.main;
        session.with_head(&made, |_, head, answer| {
            let _ = held(answer)?;
            let head = head.as_ref().ok_or("no head held")?;
            let buttons = made_buttons(&made.appkit, system.side())?;
            let frames = made_seen(&made.appkit, &buttons).buttons;
            let mut controls = Vec::new();
            for (index, frame) in frames.iter().enumerate() {
                let hit = hit_at_centre(&made.appkit, frame)?
                    .ok_or_else(|| format!("nothing at the centre of button {index}"))?;
                controls.push(hit.downcast::<NSControl>().map_err(|_| {
                    format!("the view at the centre of button {index} is no control")
                })?);
            }
            for shown in [true, false] {
                show_full_screen_signs(main, head, shown);
                let relief: Vec<bool> = controls.iter().map(|c| c.isHighlighted()).collect();
                let wanted = [shown, false, shown];
                check(relief == wanted, || {
                    format!("after {shown}, close, minimize and zoom in relief: {relief:?}")
                })?;
            }
            Ok(Outcome::Passed)
        })
    }

    /// presentation.md 16.10, 16.4 (costs): `show_full_screen_signs`, both ways, allocates
    /// nothing. Red if it does (a test of allocation, without debug assertions: the step
    /// `bridge-alloc`, with `--shown`).
    fn full_screen_head_signs_allocate_nothing(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let made = session.editor_window(SIZE)?;
        let main = session.main;
        session.with_head(&made, |_, head, answer| {
            let _ = held(answer)?;
            let head = head.as_ref().ok_or("no head held")?;
            let counted = allocation_counter::measure(|| {
                show_full_screen_signs(main, head, true);
                show_full_screen_signs(main, head, false);
            });
            check(counted.count_total == 0, || {
                format!("{} allocations", counted.count_total)
            })?;
            Ok(Outcome::Passed)
        })
    }

    /// presentation.md 16.10: the head held, the window out of full screen, then the head given
    /// back and the buttons of the system placed (F35). The window's own close is read in full
    /// screen before the first call, while the head holds no button, kept by a weak reference
    /// only, and the bar through it (presentation.md 16.16 (a)). Red if the bar is not found while
    /// the head holds (what is read said, presentation.md 16.12 (a)), if a button made is still in
    /// a window, if the content view of the bar given back is still hidden, if a button of the
    /// window has a hidden ancestor, or if they are not at the row. Notes say whether, out of full
    /// screen and before the giving back, the hidden view came back with the bar into our window
    /// (presentation.md 16.12 (f)), and whether close is still there.
    fn full_screen_head_given_back_then_system_buttons_back(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let PlacedWindow { made, system, .. } = placed_window(session)?;
        let (head, buttons, close, bar_content) =
            session.through_full_screen(&made, |session| {
                let [close, ..] = buttons_of(&made.appkit)?
                    .each_ref()
                    .map(Weak::from_retained);
                let mut head = None;
                let _ = held(session.hold(&made, &mut head)?)?;
                let buttons = made_buttons(&made.appkit, system.side())?;
                let read = loaded(&close)?;
                let (_, bar_content) = bar_of(&made.appkit, &read)
                    .map_err(|read| format!("the head held, the bar not found: {read}"))?;
                Ok((head, buttons, close, bar_content))
            })?;
        let head = head.ok_or("no head held")?;
        let close_is = match close.load().map(|close| close.window()) {
            None => "gone",
            Some(Some(window)) if Retained::as_ptr(&window) == Retained::as_ptr(&made.appkit) => {
                "in our window"
            }
            Some(_) => "out of our window",
        };
        println!(
            "    note: out of full screen, before the giving back: close is {close_is}; the \
             content view of the bar {}",
            if bar_content.isHidden() {
                "still hidden"
            } else {
                "shown"
            }
        );
        let given = session.release(head, true);
        println!("    note: given back: {given:?}");
        for (index, button) in buttons.iter().enumerate() {
            check(button.window().is_none(), || {
                format!("button {index} made is still in a window")
            })?;
        }
        check(!bar_content.isHidden(), || {
            "the content view of the bar given back is still hidden".to_owned()
        })?;
        for (index, button) in buttons_of(&made.appkit)?.iter().enumerate() {
            check(!button.isHiddenOrHasHiddenAncestor(), || {
                format!("button {index} of the window has a hidden ancestor")
            })?;
        }
        let _ = placed(session.place(&made, &ROW)?)?;
        at_row(&seen(&made.appkit)?, &system)?;
        Ok(Outcome::Passed)
    }

    /// Two sets of buttons on a window back from full screen (the fault seen in the window of the
    /// editor). The window placed on the row, taken to full screen and back as the green button
    /// does, inside the loop of events, the head held and given back by the calls a caller makes
    /// at each event that asks for the buttons again (presentation.md 15.4, 16.6), and at each
    /// change of the window's mask between full screen and not. Red if no moment in full screen
    /// held the head, or none after it, out of full screen, gave it back before placing the
    /// buttons (the judgment below would then hold whatever the calls do); red if, the window back
    /// and still, a button made by AppKit is left in its content view beside the buttons of the
    /// window, or a head is still held; red if, then, a person would see more than one button that
    /// closes or more than one that zooms, in any window of the application (a bar AppKit keeps
    /// in a window of its own counts). The window fills the screen first (zoomed, as the window of
    /// the editor), so that winit fills it again at the exit, as for the editor. Notes give each
    /// moment (what asked for it, in full screen or not, and the answers): one at an event says
    /// winit gave it to the loop; then every button seen that closes or zooms, and where. Red too
    /// if another window of the application is seen over the window's buttons (an image or a bar
    /// the system left on the screen, buttons or not). Left by `toggleFullScreen`, as the menu or
    /// the keys of the system do.
    fn full_screen_head_one_set_of_buttons_after_the_full_screen(session: &mut Session) -> Ran {
        one_set_of_buttons_after_leaving(session, FullScreenBy::Toggle)
    }

    /// As [`full_screen_head_one_set_of_buttons_after_the_full_screen`], the full screen left by
    /// the head's green button (`performZoom`), as the person at the machine leaves it: the double
    /// set seen in the editor came after that exit, not after the other.
    fn full_screen_head_one_set_of_buttons_after_leaving_by_the_green_button(
        session: &mut Session,
    ) -> Ran {
        one_set_of_buttons_after_leaving(session, FullScreenBy::GreenButton)
    }

    /// The window zoomed, taken to full screen by `toggleFullScreen` and out of it `by` the way
    /// given, its head followed at each moment; then judged (see
    /// [`full_screen_head_one_set_of_buttons_after_the_full_screen`]).
    fn one_set_of_buttons_after_leaving(session: &mut Session, by: FullScreenBy) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let made = session.editor_window(SIZE)?;
        let actions = {
            let [close, _, zoom] = buttons_of(&made.appkit)?;
            [
                close.action().ok_or("the window's close has no action")?,
                zoom.action().ok_or("the window's zoom has no action")?,
            ]
        };
        made.appkit.zoom(None);
        session.still(&made.appkit)?;
        println!("    note: the window zoomed: {}", made.appkit.isZoomed());
        let mut head = None;
        let mut moments = vec![session.moment(&made, &mut head, MOMENT_AT_THE_START)?];
        let entry = (true, FullScreenBy::Toggle);
        let ran = session
            .full_screen_with_moments(&made, entry, &mut head, &mut moments)
            .and_then(|()| {
                // The pointer of a person who clicks the green is over the group: the signs shown.
                if let (FullScreenBy::GreenButton, Some(held)) = (by, head.as_ref()) {
                    show_full_screen_signs(session.main, held, true);
                }
                session.full_screen_with_moments(&made, (false, by), &mut head, &mut moments)
            });
        for (index, moment) in moments.iter().enumerate() {
            println!("    note: moment {index} {moment}");
        }
        let left_made = buttons_in_content(&made.appkit).map(|found| found.len());
        let seen = actions.map(|action| seen_acting_as(session.main, action, &made.appkit));
        for (what, found) in ["close", "zoom"].iter().zip(&seen) {
            println!("    note: seen that act as {what}: {found:?}");
        }
        let over = windows_over_the_buttons(session.main, &made.appkit);
        println!("    note: other windows over the buttons: {over:?}");
        let still_held = head.is_some();
        if let Some(head) = head.take() {
            session.release(head, false);
        }
        let out = session.full_screen(&made, false);
        ran?;
        out?;
        through_full_screen_judged(&moments)?;
        let left_made = left_made?;
        check(left_made == 0 && !still_held, || {
            format!(
                "two sets of buttons after the full screen: {left_made} buttons made left in the \
                 content view, a head still held: {still_held}"
            )
        })?;
        let [closes, zooms] = seen.each_ref().map(Vec::len);
        check(closes == 1 && zooms == 1, || {
            format!(
                "two sets of buttons seen after the full screen: {closes} that close, {zooms} \
                 that zoom"
            )
        })?;
        let over = over?;
        check(over.is_empty(), || {
            format!("other windows seen over the buttons after the full screen: {over:?}")
        })?;
        Ok(Outcome::Passed)
    }

    /// The close the test of the head given back after a close stands on (presentation.md
    /// 16.15 (b): the window closed by winit until `Destroyed`), with three buttons made by the
    /// factory in its content view and held by strong references, as a head holds its own: a
    /// window closed by [`Session::close`] gives its `Destroyed` to the loop, and once the pool of
    /// the test is drained nothing keeps it alive, the buttons still held. Red if the window is
    /// dropped outside the loop (AppKit closes it, but winit finds no handler for the event and
    /// drops it: the wait never ends); red if the closed window lives on (what the test's own calls
    /// left to a pool never drained, or a strong hold on a button that kept its window).
    /// Whether a button held is still in a window is not judged: AppKit takes the window from the
    /// views it held when it frees it. Runs in hidden windows.
    fn window_closed_by_the_loop_destroyed_and_freed(session: &mut Session) -> Ran {
        let (window, buttons) = autoreleasepool(|_| {
            let made = session.editor_window(SIZE)?;
            let buttons = factory_buttons_in_content(&made.appkit, session.main)?;
            let window = Weak::from_retained(&made.appkit);
            session.close(made)?;
            Ok::<_, String>((window, buttons))
        })?;
        session.until_freed("the window closed freed, the buttons still held", &window)?;
        drop(buttons);
        Ok(Outcome::Passed)
    }

    /// Close, minimize and zoom made by the factory for the style of `window`, added to its
    /// content view, and held.
    fn factory_buttons_in_content(
        window: &NSWindow,
        main: MainThreadMarker,
    ) -> Result<[Retained<NSButton>; 3], String> {
        let content = window.contentView().ok_or("no content view")?;
        let make = |kind| {
            NSWindow::standardWindowButton_forStyleMask(kind, window.styleMask(), main)
                .ok_or("the factory made no button")
        };
        let buttons = [
            make(NSWindowButton::CloseButton)?,
            make(NSWindowButton::MiniaturizeButton)?,
            make(NSWindowButton::ZoomButton)?,
        ];
        for button in &buttons {
            content.addSubview(button);
        }
        Ok(buttons)
    }

    /// presentation.md 16.15 (b): the head held in full screen, the window closed by winit until
    /// `Destroyed` ([`Session::close`]), then the head given back, which takes no window. Red if
    /// the giving back panics (the runner says so) or brings the binary down. The window is made,
    /// held and closed in a pool drained before the giving back, so that what the test's own calls
    /// left there keeps nothing alive; the loop then runs until the window is freed, its delay
    /// only bounding the wait (AppKit may keep a window of a space it is leaving). Notes say, just
    /// before the call, whether the window was freed and how many buttons made are still in a
    /// window, and after it whether the bar was given back (a bar already freed by AppKit is not
    /// given back). The head is given back whatever failed before; then the loop runs while the
    /// system leaves the space of the window closed, and a new window is taken to full screen and
    /// out, then closed: a fault the close and the giving back leave behind in AppKit, which would
    /// bring the binary down at the next full screen, falls in this test, not in the next one.
    fn full_screen_head_given_back_after_close(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let mut head = None;
        let (window, entered, closed) = autoreleasepool(|_| {
            let made = session.editor_window(SIZE)?;
            let side = seen(&made.appkit)?.side();
            let window = Weak::from_retained(&made.appkit);
            let entered = session.full_screen(&made, true).and_then(|()| {
                let answer = session.hold(&made, &mut head)?;
                let buttons = made_buttons(&made.appkit, side)?;
                held(answer).map(|_| buttons)
            });
            let closed = session.close(made);
            Ok::<_, String>((window, entered, closed))
        })?;
        let freed = if session
            .until_freed("the window closed freed", &window)
            .is_ok()
        {
            "freed"
        } else {
            "still alive past the delay"
        };
        if let Some(head) = head.take() {
            if let Ok(buttons) = &entered {
                let in_a_window = buttons
                    .iter()
                    .filter(|button| button.window().is_some())
                    .count();
                println!(
                    "    note: the window closed, before the giving back: the window {freed}; \
                     {in_a_window} of the three buttons made still in a window"
                );
            }
            let given = session.release(head, false);
            println!("    note: given back after the close: {given:?}");
        }
        for _ in 0..FULL_SCREEN_STILL_TURNS {
            session.turn()?;
        }
        closed?;
        let _ = entered?;
        let after = session.editor_window(SIZE)?;
        let cycle = session.through_full_screen(&after, |_| Ok(()));
        let closed_after = session.close(after);
        println!(
            "    note: after the giving back, a new window taken to full screen and out: {}",
            if cycle.is_ok() { "done" } else { "failed" }
        );
        cycle?;
        closed_after?;
        Ok(Outcome::Passed)
    }

    /// The window that holds our close button, if it is not ours (the detached bar of the full
    /// screen), and its content view; close looked for by its kind, which gives the window's own
    /// only while no button of a head is in the content view (presentation.md 16.16 (a)).
    fn detached_bar(window: &NSWindow) -> Option<(Retained<NSWindow>, Retained<NSView>)> {
        let close = window.standardWindowButton(NSWindowButton::CloseButton)?;
        bar_of(window, &close).ok()
    }

    /// The window that holds `close`, the window's own close, and its content view; what is read
    /// if it is in no window, in our own window, or in a window without a content view.
    fn bar_of(
        window: &NSWindow,
        close: &NSButton,
    ) -> Result<(Retained<NSWindow>, Retained<NSView>), String> {
        let bar = close.window().ok_or("our close button is in no window")?;
        if Retained::as_ptr(&bar) == core::ptr::from_ref(window) {
            return Err("our close button is in our own window".to_owned());
        }
        let content = bar
            .contentView()
            .ok_or("the window of the bar has no content view")?;
        Ok((bar, content))
    }

    /// A head dropped without the giving back (an owner that lets it go, a `?` that returns early)
    /// gives back what it holds all the same. In full screen: the detached bar read, the head held,
    /// then dropped. Red if a button made is still in a window, or if, the head dropped, the
    /// content view of the bar and its mouse are not as they were before the call. The fault it
    /// catches: a head that gives nothing back when dropped (the buttons made left beside those of
    /// the system after the full screen). A bar the call did not hide is noted, and only the
    /// buttons are judged. A bar replaced in part between two calls is proven without a window:
    /// on the double (`replaced_in_part_then_given_back_gives_each_part_its_value`), on the real
    /// runtime of Objective-C (`weak_reference_still_gives_only_its_object`), and by the plan
    /// (presentation.md 16.16, the bar replaced in part).
    fn full_screen_head_dropped_gives_back_all_the_same(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let made = session.editor_window(SIZE)?;
        let side = seen(&made.appkit)?.side();
        session.through_full_screen(&made, |session| {
            head_dropped(session, &made, side)?;
            Ok(Outcome::Passed)
        })
    }

    /// The pass of [`full_screen_head_dropped_gives_back_all_the_same`]: the detached bar read, the
    /// head held, then dropped and the bar judged against its values before the call.
    fn head_dropped(session: &Session, made: &Made, side: Side) -> Result<(), String> {
        let values_before = detached_bar(&made.appkit)
            .map(|(window, content)| (content.isHidden(), window.ignoresMouseEvents()));
        let mut head = None;
        let answer = session.hold(made, &mut head)?;
        let buttons = made_buttons(&made.appkit, side)?;
        let (_, bar, _) = held(answer)?;
        drop(head);
        for (index, button) in buttons.iter().enumerate() {
            check(button.window().is_none(), || {
                format!("button {index} made is still in a window, the head dropped")
            })?;
        }
        if bar != BarState::Hidden {
            println!("    note: the bar is {bar:?}: only the buttons are judged");
            return Ok(());
        }
        let before = values_before.ok_or("no detached bar before the call that hid one")?;
        let (window, content) =
            detached_bar(&made.appkit).ok_or("the bar hidden is no longer found")?;
        let after = (content.isHidden(), window.ignoresMouseEvents());
        check(after == before, || {
            format!(
                "the bar, the head dropped: (hidden, ignoring the mouse) {after:?} where \
                 {before:?} was due"
            )
        })
    }

    /// presentation.md 16.10: close and zoom made have an action, minimize made is greyed, and our
    /// window answers the action of close and of zoom (without a target, the action goes up from
    /// our view, the first responder, to the window). Notes say the names of the actions, whether
    /// the factory gave a target, and whether each action is the one of the button of the window of
    /// the same rank, read in full screen before the first call, while the head holds no button
    /// (presentation.md 16.16 (a)). Red if one of those is not so: the stop of presentation.md
    /// 16.12 (c); red too if a button of the window so read is one of the head's (compared by
    /// address). The click itself is looked at by hand.
    fn full_screen_head_buttons_act(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let made = session.editor_window(SIZE)?;
        let system = seen(&made.appkit)?;
        session.with_head_and_originals(&made, |_, _, answer, originals| {
            let _ = held(answer)?;
            let buttons = made_buttons(&made.appkit, system.side())?;
            for (rank, original) in originals.iter().enumerate() {
                let original = loaded(original)?;
                check(
                    buttons
                        .iter()
                        .all(|button| Retained::as_ptr(button) != Retained::as_ptr(&original)),
                    || format!("button {rank} of the window read is one of the head's"),
                )?;
            }
            for rank in [CLOSE, ZOOM] {
                let action = buttons[rank]
                    .action()
                    .ok_or_else(|| format!("button {rank} made has no action"))?;
                let original = loaded(&originals[rank])?.action();
                println!(
                    "    note: button {rank} made: action {:?}, a target given by the factory: \
                     {}; the action of the button of the window: {:?} (the same: {})",
                    action.name(),
                    buttons[rank].target().is_some(),
                    original.map(|sel| sel.name()),
                    original == Some(action),
                );
                check(made.appkit.respondsToSelector(action), || {
                    format!("our window does not answer {:?}", action.name())
                })?;
            }
            check(!buttons[MINIMIZE].isEnabled(), || {
                "minimize made is not greyed".to_owned()
            })?;
            Ok(Outcome::Passed)
        })
    }

    /// The runtime of Objective-C of this process prints each exception it throws, with the stack
    /// of the throw: every variable of [`TRACE_EXCEPTIONS`] is set, by [`traced`] or by the person
    /// running the binary. Red if the tests run without one of them (`main` calling [`run`]
    /// itself): an exception of AppKit would then cross a test unseen, and one raised again by a
    /// destructor on the way out would leave only "panic in a destructor during cleanup".
    fn exceptions_of_the_system_traced() -> Ran {
        let unset = untraced();
        check(unset.is_empty(), || {
            format!("the runtime of Objective-C runs the tests without {unset:?}")
        })?;
        Ok(Outcome::Passed)
    }

    /// The choice of the runner on `arguments`, with `own_flags`.
    fn chosen<const N: usize>(
        arguments: &[&str],
        own_flags: [&str; N],
    ) -> Result<main_thread_runner::Choice<N>, String> {
        main_thread_runner::choice(
            arguments.iter().map(|&argument| argument.to_owned()),
            own_flags,
        )
    }

    /// The two defaults of the system that simulate a language written from right to left are taken
    /// with their values and left to AppKit, the filter after them kept; every other argument
    /// unknown stays refused, and a binary that does not declare them refuses them. Fails if the
    /// value of a default is taken as the filter (the run would then refuse the second value), or
    /// if an argument of one dash that the binary does not declare passes.
    fn own_flags_leave_the_defaults_of_the_system_to_appkit() -> Ran {
        let right_to_left = [
            "-AppleTextDirection",
            "YES",
            "-NSForceRightToLeftWritingDirection",
            "YES",
            "system_buttons_follow",
        ];
        let choice = chosen(&right_to_left, OWN_FLAGS)
            .map_err(|refused| format!("`{refused}` refused with the right-to-left defaults"))?;
        check(
            choice.filter.as_deref() == Some("system_buttons_follow"),
            || format!("the filter read is {:?}", choice.filter),
        )?;
        check(choice.own == [false, true, true], || {
            format!("the own flags read are {:?}", choice.own)
        })?;
        check(
            chosen(&["-AppleLanguages", "(he)"], OWN_FLAGS).is_err(),
            || "a default of the system the binary does not declare passed".to_owned(),
        )?;
        check(chosen(&right_to_left, []).is_err(), || {
            "a binary that declares no default of the system took one".to_owned()
        })?;
        Ok(Outcome::Passed)
    }

    /// The session of a run, made once a test is to run: none if the system sees no screen (every
    /// test is then skipped). Hidden windows (the default): an application of the background,
    /// never brought to the front, with no icon in the dock and no menu bar of its own.
    fn session(main: MainThreadMarker, shown: bool) -> Result<Option<Session>, String> {
        if NSScreen::screens(main).is_empty() {
            return Ok(None);
        }
        let mut builder = EventLoop::builder();
        builder
            .with_activation_policy(if shown {
                ActivationPolicy::Regular
            } else {
                ActivationPolicy::Accessory
            })
            .with_activate_ignoring_other_apps(shown);
        let events = builder
            .build()
            .map_err(|error| format!("the loop of events is not made: {error}"))?;
        Ok(Some(Session {
            main,
            shown,
            events,
            windows: Windows::default(),
        }))
    }

    /// Fixed (format): the variables the runtime of Objective-C reads when a process starts, and
    /// the value that makes it print each exception it throws (`objc[pid]: EXCEPTIONS: throwing
    /// …, a NSException`) with the stack of the throw, whether a handler catches it or not.
    const TRACE_EXCEPTIONS: [(&str, &str); 2] = [
        ("OBJC_PRINT_EXCEPTIONS", "YES"),
        ("OBJC_PRINT_EXCEPTION_THROW", "YES"),
    ];

    /// The variables of [`TRACE_EXCEPTIONS`] this process runs without, with their value.
    fn untraced() -> Vec<(&'static str, &'static str)> {
        TRACE_EXCEPTIONS
            .into_iter()
            .filter(|(name, _)| std::env::var_os(name).is_none())
            .collect()
    }

    /// Runs the tests with the exceptions of Objective-C traced; the code of the process. An
    /// exception of AppKit unwinds through a test without the hook of Rust, so nothing says it:
    /// the runner cannot catch it (Rust aborts), and a destructor that calls AppKit on the way out
    /// may raise one again, which leaves only "panic in a destructor during cleanup". Traced, the
    /// stack of each throw names the call that threw it. The runtime reads its variables only when
    /// a process starts: if one of [`TRACE_EXCEPTIONS`] is unset, the binary runs itself again,
    /// with the same arguments and those set (a value given by the person running it is kept),
    /// and takes the child's code; a child ended by a signal gives a failure, which it names.
    pub(crate) fn traced() -> i32 {
        let unset = untraced();
        if unset.is_empty() {
            return run();
        }
        let binary = match std::env::current_exe() {
            Ok(binary) => binary,
            Err(error) => {
                eprintln!("error: the binary is not found to run it traced: {error}");
                return 1;
            }
        };
        match std::process::Command::new(binary)
            .args(std::env::args_os().skip(1))
            .envs(unset)
            .status()
        {
            Ok(status) => status.code().unwrap_or_else(|| {
                eprintln!(
                    "error: the run traced ended by the signal {}",
                    status
                        .signal()
                        .map_or_else(|| "unknown".to_owned(), |signal| signal.to_string())
                );
                1
            }),
            Err(error) => {
                eprintln!("error: the binary is not run again traced: {error}");
                1
            }
        }
    }

    /// Runs the tests the arguments choose, each with the session if it needs one (without a
    /// screen, those say "skipped"), in this process.
    fn run() -> i32 {
        main_thread_runner::run(
            "the tests of the buttons of a window",
            &TESTS,
            OWN_FLAGS,
            |main, [shown, _, _]| session(main, shown),
            |session, body| match (body, session) {
                (Body::Alone(test), _) => test(),
                (Body::WithSession(test), Some(session)) => test(session),
                (Body::WithSession(_), None) => Ok(Outcome::Skipped(NO_SCREEN)),
            },
        )
    }
}

fn main() {
    #[cfg(target_os = "macos")]
    std::process::exit(apple::traced());
}
