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
//! machine expects it; such a run first prints its head (the commit, the files changed, the machine
//! and the command). Each window lives only for its test; every wait has its bound, and the bound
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
        NSAlert, NSApplication, NSButton, NSControl, NSEvent, NSEventModifierFlags, NSEventType,
        NSMenu, NSScreen, NSView, NSWindow, NSWindowButton, NSWindowStyleMask,
    };
    use objc2_foundation::{NSPoint, NSProcessInfo, NSRect, NSSize};
    use t3dd_metal_bridge::{
        BarRead, BarState, BarValues, BridgeError, ButtonsPlacement, ContentIn, FullScreenHead,
        GiveBackOrder, GiveBackPlan, GiveBackRead, HeadAnswer, HeadBack, HeadGivenBack, HeadPlan,
        HeadRead, HeadStep, HeadWrite, HeldBarRead, MainThreadMarker, PlaceNumbers, TitleBarPlace,
        TitleBarPlan, TitleBarRead, TitleBarStep, TitleBarWrite, UnheldWhy, hold_full_screen_head,
        leave_full_screen, place_system_buttons, read_menu_band, release_full_screen_head,
        restore_system_buttons, show_full_screen_signs,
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
    use winit::window::{Fullscreen, Window, WindowAttributes, WindowId};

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
    const TESTS: [Test<Body>; 40] = [
        Test {
            name: "own_flags_leave_the_defaults_of_the_system_to_appkit",
            allocation: false,
            body: Body::Alone(own_flags_leave_the_defaults_of_the_system_to_appkit),
        },
        Test {
            name: "skip_leaves_out_the_names_it_filters",
            allocation: false,
            body: Body::Alone(skip_leaves_out_the_names_it_filters),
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
            name: "full_screen_exit_leaves_one_set_of_buttons_and_the_frame",
            allocation: false,
            body: Body::WithSession(full_screen_exit_leaves_one_set_of_buttons_and_the_frame),
        },
        Test {
            name: "full_screen_bar_back_after_a_put_away",
            allocation: false,
            body: Body::WithSession(full_screen_bar_back_after_a_put_away),
        },
        Test {
            name: "full_screen_head_released_in_full_screen_puts_nothing_away",
            allocation: false,
            body: Body::WithSession(full_screen_head_released_in_full_screen_puts_nothing_away),
        },
        Test {
            name: "full_screen_bar_window_left_on_screen_is_put_away",
            allocation: false,
            body: Body::WithSession(full_screen_bar_window_left_on_screen_is_put_away),
        },
        Test {
            name: "full_screen_head_dropped_after_the_exit_puts_nothing_away",
            allocation: false,
            body: Body::WithSession(full_screen_head_dropped_after_the_exit_puts_nothing_away),
        },
        Test {
            name: "full_screen_exit_asked_during_the_entry_is_kept",
            allocation: false,
            body: Body::WithSession(full_screen_exit_asked_during_the_entry_is_kept),
        },
        Test {
            name: "leave_full_screen_never_enters",
            allocation: false,
            body: Body::WithSession(leave_full_screen_never_enters),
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
    /// its fields copied from one type to the other, nothing computed (presentation.md 16.17 (d));
    /// it keeps what the bridge read, for a test that judges the read itself.
    struct RealGiveBack {
        /// Whether the caller takes the exit from the full screen as finished.
        exit_finished: bool,
        /// What the bridge read, once asked.
        read: Option<GiveBackRead>,
    }

    impl RealGiveBack {
        /// The plan for an exit said finished or not, nothing read yet.
        fn new(exit_finished: bool) -> Self {
            RealGiveBack {
                exit_finished,
                read: None,
            }
        }
    }

    impl GiveBackPlan for RealGiveBack {
        fn order(&mut self, read: &GiveBackRead) -> GiveBackOrder {
            self.read = Some(*read);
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
        /// caller would never be asked for its buttons again.
        to_toggle_full_screen: Option<Retained<NSWindow>>,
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
            if let Some(window) = self.to_toggle_full_screen.take() {
                window.toggleFullScreen(None);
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

    /// The handler of a turn: the one of the windows, then `call` at the wait of the loop, inside
    /// it, as a service calls the bridge from its own handler (a change asked outside the loop
    /// gives its events while winit has no handler, [`Windows::to_toggle_full_screen`]).
    struct Calling<'w, F: FnMut()> {
        windows: &'w mut Windows,
        call: F,
    }

    impl<F: FnMut()> ApplicationHandler for Calling<'_, F> {
        fn resumed(&mut self, event_loop: &ActiveEventLoop) {
            self.windows.resumed(event_loop);
        }

        fn window_event(&mut self, event_loop: &ActiveEventLoop, id: WindowId, event: WindowEvent) {
            self.windows.window_event(event_loop, id, event);
        }

        fn about_to_wait(&mut self, event_loop: &ActiveEventLoop) {
            self.windows.about_to_wait(event_loop);
            (self.call)();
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
            self.turn_calling(|| {})
        }

        /// `leave_full_screen` on `handle`, called once inside the loop, at the wait of one turn:
        /// its answer.
        fn leave_once(
            &mut self,
            handle: &WindowHandle<'_>,
        ) -> Result<Result<bool, BridgeError>, String> {
            let main = self.main;
            let mut answer = None;
            self.turn_calling(|| {
                if answer.is_none() {
                    answer = Some(leave_full_screen(handle, main));
                }
            })?;
            answer.ok_or_else(|| "the loop never reached its wait".to_owned())
        }

        /// One slice of the loop of events, `call` run inside it, at its wait, after the windows
        /// are handled ([`Calling`]): where a service calls the bridge from.
        fn turn_calling(&mut self, call: impl FnMut()) -> Result<(), String> {
            let mut calling = Calling {
                windows: &mut self.windows,
                call,
            };
            match self.events.pump_app_events(Some(SLICE), &mut calling) {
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
            let start = Instant::now();
            let mut last = window.frame();
            let mut same = 0;
            while same < turns {
                if start.elapsed() > FAULT_DELAY {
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
            self.open_still_for(attributes, STILL_TURNS)
        }

        /// The window `attributes` describe, shown, its frame still for `turns` turns.
        fn open_still_for(
            &mut self,
            attributes: WindowAttributes,
            turns: u32,
        ) -> Result<Made, String> {
            self.windows.asked = Some(attributes.with_visible(self.shown));
            self.until("the window made", |windows| windows.made.is_some())?;
            let window = self
                .windows
                .made
                .take()
                .ok_or("the window made was taken")??;
            let appkit = appkit_window(self.main, &window)?;
            self.still_for(&appkit, turns)?;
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

        /// The window taken to full screen (`true`) or out of it by AppKit, by `toggleFullScreen`,
        /// inside the loop of events ([`Windows::to_toggle_full_screen`]), its animation done. A
        /// change AppKit gives up (another animation under way, such as the change of space of a
        /// window just shown) is asked again; the delay bounds a fault.
        fn full_screen(&mut self, made: &Made, on: bool) -> Result<(), String> {
            let start = Instant::now();
            let mut asked = 0;
            while in_full_screen(&made.appkit) != on {
                if start.elapsed() > FAULT_DELAY {
                    return Err(format!("never: full screen {on}, asked {asked} times"));
                }
                self.windows.to_toggle_full_screen = Some(made.appkit.clone());
                asked += 1;
                self.still_for(&made.appkit, FULL_SCREEN_STILL_TURNS)?;
            }
            if asked > 1 {
                println!("    note: full screen {on} asked {asked} times");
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
            release_full_screen_head(self.main, head, &mut RealGiveBack::new(exit_finished))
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

        /// A window of the tests of the exit, from `start`: the options of the editor's window, of
        /// [`SIZE`], maximized by winit at its making for [`Start::Maximized`]; laid out, and, when
        /// maximized, its frame still for [`FULL_SCREEN_STILL_TURNS`] turns, the end fact of an
        /// animation of the system (presentation.md 16.17 (f), start (B)). Nothing touches its
        /// size or its place after (16.17 (c), rule (3)).
        fn started(&mut self, start: Start) -> Result<Made, String> {
            let (maximized, turns) = match start {
                Start::Smaller => (false, STILL_TURNS),
                Start::Maximized => (true, FULL_SCREEN_STILL_TURNS),
            };
            self.open_still_for(editor_attributes(SIZE).with_maximized(maximized), turns)
        }

        /// The click of a person on `button` of `made`, played (presentation.md 16.17 (f) 2): the
        /// left button pressed, then released, at the centre of the button, two events of the
        /// mouse made by AppKit with the number of our window and the time of the system, posted
        /// to the application in this turn; AppKit then runs them as a person's click: the event
        /// to the window, the view hit, the button that follows the click, its action by the chain
        /// of responders. Red, before anything is posted, if the hit test at that point does not
        /// give the button ("the click would go elsewhere").
        fn click(&self, made: &Made, button: &NSButton) -> Result<(), String> {
            let rect = button.convertRect_toView(button.bounds(), None);
            let frame = from_top_left(made.appkit.frame().size.height, rect);
            let hit = hit_at_centre(&made.appkit, &frame)?;
            check(hit.is_some_and(|hit| hit.isDescendantOf(button)), || {
                format!("the click would go elsewhere: at the centre of {frame:?}")
            })?;
            let at = NSPoint::new(
                rect.origin.x + rect.size.width / 2.0,
                rect.origin.y + rect.size.height / 2.0,
            );
            let time = NSProcessInfo::processInfo().systemUptime();
            let event = |kind| {
                NSEvent::mouseEventWithType_location_modifierFlags_timestamp_windowNumber_context_eventNumber_clickCount_pressure(
                    kind,
                    at,
                    NSEventModifierFlags::empty(),
                    time,
                    made.appkit.windowNumber(),
                    None,
                    CLICK_EVENT_NUMBER,
                    CLICK_COUNT,
                    CLICK_PRESSURE,
                )
                .ok_or("AppKit made no event of the mouse")
            };
            // Both made before either is posted: a press posted alone would leave AppKit tracking
            // the button for a release that never comes.
            let events = [
                event(NSEventType::LeftMouseDown)?,
                event(NSEventType::LeftMouseUp)?,
            ];
            let application = NSApplication::sharedApplication(self.main);
            for event in &events {
                application.postEvent_atStart(event, false);
            }
            Ok(())
        }

        /// The full screen of `made` left by `exit`, and its head followed as the service will
        /// (presentation.md 16.6 and 16.17 (d)): at each turn of the loop, the state of winit and
        /// the mask read; while the mask still says full screen, the head held again at each event
        /// of 15.4, on the mask; in the transition (winit says full screen, the mask no longer
        /// does) nothing called; at the « out » of winit (the first turn `fullscreen()` gives
        /// `None`), `before_giving_back` run, the head given back with the plan, the exit said
        /// finished, then the buttons placed (F35); then the loop runs until the frame has stood
        /// still for [`FULL_SCREEN_STILL_TURNS`] turns. Each call made in the transition is noted
        /// with its turn. Red if that is not reached within [`FULL_SCREEN_SETTLE_LIMIT`] ("never
        /// settled", "never: the exit by …" if winit never said the window out). From F35 on, the
        /// place of the three buttons of the system is read at each turn, every change noted
        /// ([`ExitSeen::buttons`]), and the stillness asks for them too: the window's frame and
        /// theirs the same for those turns.
        fn leave(
            &mut self,
            made: &Made,
            head: &mut Option<FullScreenHead>,
            exit: Exit,
            before_giving_back: &mut dyn FnMut(),
        ) -> Result<ExitSeen, String> {
            let start = Instant::now();
            match exit {
                Exit::Click => {
                    let [_, _, zoom] = made_buttons(&made.appkit, seen(&made.appkit)?.side())?;
                    self.click(made, &zoom)?;
                }
                Exit::Toggle => self.windows.to_toggle_full_screen = Some(made.appkit.clone()),
                Exit::Command => match self.leave_once(&handle_of(&made.window)?)? {
                    Ok(true) => {}
                    Ok(false) => {
                        return Err("leave_full_screen sent nothing: not in full screen".to_owned());
                    }
                    Err(error) => return Err(format!("leave_full_screen refused: {error}")),
                },
            }
            let mut exit_seen = ExitSeen {
                states: StatesSeen::in_full_screen(),
                ..ExitSeen::default()
            };
            let mut events = self.windows.layout_events;
            let mut last_frame = made.appkit.frame();
            let mut still = 0;
            let mut turn = 0;
            while still < FULL_SCREEN_STILL_TURNS {
                if start.elapsed() > FULL_SCREEN_SETTLE_LIMIT {
                    return Err(if exit_seen.states.out.is_none() {
                        format!("never: the exit by {exit:?}")
                    } else {
                        format!("never settled: the exit by {exit:?}")
                    });
                }
                self.turn()?;
                turn += 1;
                let now = start.elapsed();
                let winit_full = made.window.fullscreen().is_some();
                let mask_full = in_full_screen(&made.appkit);
                exit_seen.states.note(turn, now, winit_full, mask_full);
                let in_transition = winit_full && !mask_full;
                if head.is_some() {
                    if !winit_full {
                        before_giving_back();
                        let given = head.take().map(|head| self.release(head, true));
                        exit_seen.given = given;
                        let _ = self.place(made, &ROW)?;
                        exit_seen.called(turn, in_transition, "the giving back, then F35");
                    } else if mask_full && self.windows.layout_events != events {
                        exit_seen.called(turn, in_transition, "hold");
                        if let HeadAnswer::Unheld { why } = self.hold(made, head)? {
                            exit_seen.unheld.push(why);
                        }
                    }
                }
                events = self.windows.layout_events;
                let frame = made.appkit.frame();
                let moved = head.is_none() && exit_seen.buttons_read(&made.appkit, turn, now)?;
                still =
                    if head.is_none() && !winit_full && !mask_full && frame == last_frame && !moved
                    {
                        still + 1
                    } else {
                        0
                    };
                last_frame = frame;
            }
            exit_seen.still = Some(start.elapsed());
            Ok(exit_seen)
        }
    }

    /// How a test leaves the full screen (presentation.md 16.17 (f)).
    #[derive(Debug, Clone, Copy)]
    enum Exit {
        /// The click of a person on the head's green, played ([`Session::click`]).
        Click,
        /// `toggleFullScreen`, the message of the menu and of the keys of AppKit.
        Toggle,
        /// The command: `leave_full_screen` of the bridge, the way of `window.set { mode: windowed }`
        /// and of the editor's command under macOS, called inside the loop as a service does: an
        /// exit of AppKit, whose end winit says at the end of its animation.
        Command,
    }

    /// Where a window of the tests of the exit starts from (presentation.md 16.17 (f)).
    #[derive(Debug, Clone, Copy)]
    enum Start {
        /// Smaller than the screen.
        Smaller,
        /// Left maximized by the person: maximized by winit at its making.
        Maximized,
    }

    /// Fixed (format): one click (`clickCount` of the two events of the mouse).
    const CLICK_COUNT: isize = 1;

    /// Fixed (format): the number of the events of the click (`eventNumber`), which AppKit only
    /// passes on.
    const CLICK_EVENT_NUMBER: isize = 0;

    /// Fixed (format): the pressure of a press of the left button, full.
    const CLICK_PRESSURE: f32 = 1.0;

    /// The bound of the end of an exit from the full screen: more than three times the stillness
    /// asked ([`FULL_SCREEN_STILL_TURNS`] turns of [`SLICE`]), and ten times the exit seen in the
    /// journal of the editor (about half a second).
    const FULL_SCREEN_SETTLE_LIMIT: Duration = Duration::from_secs(5);

    /// What a pass through an exit from the full screen saw, for the judgment and the notes.
    #[derive(Default)]
    struct ExitSeen {
        /// What the giving back answered.
        given: Option<HeadGivenBack>,
        /// Each call made at a turn of the transition (winit says full screen, the mask no longer
        /// does), with its turn: none is due.
        in_transition: Vec<(u32, &'static str)>,
        /// What winit and the mask said at each turn, from the full screen on.
        states: StatesSeen,
        /// Each `Unheld` answered during the exit.
        unheld: Vec<UnheldWhy>,
        /// The place of the three buttons of the system read at F35, then each change of it until
        /// the stillness: its turn, its time since the « out » of winit, the place.
        buttons: Vec<(u32, Duration, ButtonsPlace)>,
        /// The time the frame was taken as still.
        still: Option<Duration>,
    }

    impl ExitSeen {
        /// The place of the three buttons of the system of `window` read at the turn `turn`, at
        /// `now`, noted if it is the first read or differs from the last; whether it was noted.
        fn buttons_read(
            &mut self,
            window: &NSWindow,
            turn: u32,
            now: Duration,
        ) -> Result<bool, String> {
            let place = buttons_place(window)?;
            let changed = self
                .buttons
                .last()
                .is_none_or(|&(_, _, last)| last != place);
            if changed {
                let since_out = self
                    .states
                    .out
                    .map_or(Duration::ZERO, |(_, out)| now.saturating_sub(out));
                self.buttons.push((turn, since_out, place));
            }
            Ok(changed)
        }

        /// `call` made at the turn `turn`, noted if that turn is in the transition.
        fn called(&mut self, turn: u32, in_transition: bool, call: &'static str) {
            if in_transition {
                self.in_transition.push((turn, call));
            }
        }

        /// The faults of the exit itself in presentation.md 16.17 (f) 1, each judged whatever the
        /// others gave, since (f) and (g) share their posed fault: (f) a call made in the
        /// transition; a return to the full screen, or else the stop of (h) (5), which a return
        /// leaves unjudged ([`StatesSeen::back_in_or_stop_fault`]); (g) the three
        /// buttons, the window and they still, more than [`TOLERANCE`] from `placed_before`, their
        /// place read before the entry, or one of them out of our window.
        fn faults(&self, placed_before: &ButtonsPlace) -> Vec<String> {
            let mut faults = Vec::new();
            faults.extend(
                check(self.in_transition.is_empty(), || {
                    format!(
                        "(f) called in the transition (turn, call): {:?}",
                        self.in_transition
                    )
                })
                .err(),
            );
            faults.extend(self.states.back_in_or_stop_fault());
            faults.extend(match self.buttons.last() {
                None => Some("(g) the buttons never read after F35".to_owned()),
                Some((_, _, at_the_end)) => {
                    check(at_the_end.in_ours && at_the_end.near(placed_before), || {
                        format!(
                            "(g) the buttons are not at their place from before the entry: \
                             {at_the_end:?}, where {placed_before:?} was read"
                        )
                    })
                    .err()
                }
            });
            faults
        }
    }

    /// What winit and the mask of a window said, turn after turn, through the full screen
    /// (presentation.md 16.17 (f) 1 and 8): each change, the taking and the loss of the mask, the
    /// « out » of winit, and a return to the full screen after it.
    #[derive(Default)]
    struct StatesSeen {
        /// Each change of (winit says full screen, the mask says it): its turn and its time.
        changes: Vec<(u32, Duration, bool, bool)>,
        /// Winit has said the window in full screen.
        winit_was_full: bool,
        /// The turn and the time the mask took the full screen.
        mask_took: Option<(u32, Duration)>,
        /// The turn and the time the mask first lost the full screen, after taking it.
        mask_lost: Option<(u32, Duration)>,
        /// The « out » of winit: the turn and the time it first said the window out of the full
        /// screen, after saying it in.
        out: Option<(u32, Duration)>,
        /// A return to the full screen: the turn, the time, and what winit and the mask said, when
        /// one of them said the full screen again after the « out », or the mask after its loss.
        back_in: Option<(u32, Duration, bool, bool)>,
    }

    impl StatesSeen {
        /// The states of a window already in full screen, its entry done: winit and the mask say
        /// it from the start.
        fn in_full_screen() -> Self {
            StatesSeen {
                winit_was_full: true,
                mask_took: Some((0, Duration::ZERO)),
                ..StatesSeen::default()
            }
        }

        /// The turn `turn` at `now`: winit says the window in full screen (`winit_full`), the
        /// mask says it (`mask_full`).
        fn note(&mut self, turn: u32, now: Duration, winit_full: bool, mask_full: bool) {
            if self
                .changes
                .last()
                .is_none_or(|&(_, _, winit, mask)| (winit, mask) != (winit_full, mask_full))
            {
                self.changes.push((turn, now, winit_full, mask_full));
            }
            let again = (self.out.is_some() && (winit_full || mask_full))
                || (self.mask_lost.is_some() && mask_full);
            if again && self.back_in.is_none() {
                self.back_in = Some((turn, now, winit_full, mask_full));
            }
            self.winit_was_full |= winit_full;
            if mask_full && self.mask_took.is_none() {
                self.mask_took = Some((turn, now));
            }
            if !mask_full && self.mask_took.is_some() && self.mask_lost.is_none() {
                self.mask_lost = Some((turn, now));
            }
            if !winit_full && self.winit_was_full && self.out.is_none() {
                self.out = Some((turn, now));
            }
        }

        /// Whether winit has said the window out, and winit and the mask say it out still.
        fn out_and_out_still(&self) -> bool {
            self.out.is_some()
                && self
                    .changes
                    .last()
                    .is_some_and(|&(_, _, winit, mask)| !winit && !mask)
        }

        /// A return to the full screen (presentation.md 16.17 (f) 8): winit or the mask said the
        /// full screen again after the « out » of winit, or the mask after its loss and before
        /// any « out » (the mask lost without « out »).
        fn back_in_fault(&self) -> Option<String> {
            let back_in = self.back_in?;
            Some(match self.out {
                Some((out, _)) if out < back_in.0 => format!(
                    "back to full screen after the « out » of winit (pass, time, winit says it, \
                     the mask says it): {back_in:?}"
                ),
                _ => format!(
                    "back to full screen after the loss of the mask, before any « out » of winit \
                     (the mask lost without « out »; pass, time, winit says it, the mask says \
                     it): {back_in:?}"
                ),
            })
        }

        /// The fault of a part of (f) 8 about its states: a return to the full screen
        /// ([`StatesSeen::back_in_fault`]), or else, once winit said the window out, the stop
        /// (h) (5) ([`StatesSeen::out_after_the_mask`]).
        fn back_in_or_stop_fault(&self) -> Option<String> {
            self.back_in_fault().or_else(|| self.out_after_the_mask())
        }

        /// The stop of presentation.md 16.17 (h) (5), one of its branches, judged once winit said
        /// the window out: red if the mask had not lost the full screen by that « out », or if the
        /// « out » came at the turn the mask lost it (the « out » would no longer be the end); not
        /// judged if the mask never took the full screen (the entry failed: the mask never said it).
        fn out_after_the_mask(&self) -> Option<String> {
            let (out_turn, _) = self.out?;
            self.mask_took?;
            match self.mask_lost {
                Some((lost_turn, _)) if lost_turn < out_turn => None,
                Some((lost_turn, _)) if lost_turn == out_turn => Some(format!(
                    "stop (h) (5): the « out » of winit came at the turn the mask lost the full \
                     screen (turn {out_turn})"
                )),
                _ => Some(
                    "stop (h) (5): the mask still said full screen at the « out » of winit"
                        .to_owned(),
                ),
            }
        }
    }

    /// The buttons a person can see that act as `action`, in every window of the application: a
    /// window shown and not transparent, a button neither hidden nor under a hidden view, the views
    /// walked from the frame of each window (the parent of its content view), so that the buttons of
    /// a title bar count with those of a content view, and those of a bar AppKit keeps in a window of
    /// its own with those of ours (the frame is found as the view the content view shares with a
    /// button of the window: reading the parent of a view is not offered safely). Each says
    /// whether it is in `ours`, and where, in the coordinates of its window.
    fn seen_acting_as(main: MainThreadMarker, action: Sel, ours: &NSWindow) -> Vec<(bool, NSRect)> {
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
                            seen.push((
                                core::ptr::eq::<NSWindow>(&*window, ours),
                                button.convertRect_toView(button.bounds(), None),
                            ));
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
    /// on the screen). For the notes, each with what it is among `known` (a window the test can
    /// name, and its name), its class, its level and its frame.
    fn windows_over_the_buttons(
        main: MainThreadMarker,
        ours: &NSWindow,
        known: &[(&str, Option<Retained<NSWindow>>)],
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
                let name = known
                    .iter()
                    .find(|(_, one)| {
                        one.as_deref()
                            .is_some_and(|one| core::ptr::eq::<NSWindow>(one, &*window))
                    })
                    .map_or("another window", |(name, _)| *name);
                format!(
                    "{name}: {:?} at level {} framed {:?}",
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

    /// Whether each pair of numbers of two rectangles is the same within [`TOLERANCE`].
    fn all_near(pairs: [(f64, f64); 4]) -> bool {
        pairs.iter().all(|(a, b)| (a - b).abs() <= TOLERANCE)
    }

    /// Whether two frames of a window, in the coordinates of the screens, are the same within
    /// [`TOLERANCE`].
    fn same_frame(one: NSRect, other: NSRect) -> bool {
        all_near([
            (one.origin.x, other.origin.x),
            (one.origin.y, other.origin.y),
            (one.size.width, other.size.width),
            (one.size.height, other.size.height),
        ])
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
            all_near([
                (self.left, other.left),
                (self.top, other.top),
                (self.width, other.width),
                (self.height, other.height),
            ])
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
                && frames_near(&self.buttons, &other.buttons)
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
            buttons: frames_of(size.height, &buttons),
            window_width: size.width,
        })
    }

    /// The frames of three buttons of a window `window_height` high, from its top-left corner.
    fn frames_of(window_height: f64, buttons: &[Retained<NSButton>; 3]) -> [Frame; 3] {
        buttons.each_ref().map(|button| {
            from_top_left(
                window_height,
                button.convertRect_toView(button.bounds(), None),
            )
        })
    }

    /// Whether each of three frames is within [`TOLERANCE`] of the same one of `theirs`.
    fn frames_near(mine: &[Frame; 3], theirs: &[Frame; 3]) -> bool {
        mine.iter()
            .zip(theirs.iter())
            .all(|(mine, theirs)| mine.near(theirs))
    }

    /// Where the three buttons of the system of a window are, read on the real window
    /// ([`buttons_place`]).
    #[derive(Debug, Clone, Copy, PartialEq)]
    struct ButtonsPlace {
        /// Close, minimize and zoom, each from the top-left corner of the window, in points.
        frames: [Frame; 3],
        /// Each of the three is in the window.
        in_ours: bool,
    }

    impl ButtonsPlace {
        /// Each frame within [`TOLERANCE`] of the one of `other`.
        fn near(&self, other: &ButtonsPlace) -> bool {
            frames_near(&self.frames, &other.frames)
        }
    }

    /// The place of the three buttons of the system of `window` (`standardWindowButton`), brought
    /// to the window's coordinates, and whether each is in it (presentation.md 16.17 (f) 1 (g)).
    fn buttons_place(window: &NSWindow) -> Result<ButtonsPlace, String> {
        let buttons = buttons_of(window)?;
        Ok(ButtonsPlace {
            frames: frames_of(window.frame().size.height, &buttons),
            in_ours: buttons.iter().all(|button| {
                button
                    .window()
                    .is_some_and(|its| core::ptr::eq(&*its, window))
            }),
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
            buttons: frames_of(size.height, buttons),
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

    /// presentation.md 16.17 (f) 1: one set of buttons, and the frame as the person left it, after
    /// every exit from the full screen, and the three buttons where they were. For each start
    /// ([`Start`]) and each exit ([`Exit`]): the window laid out, the three buttons of the system
    /// placed by F35 on the row of the test and their place read; the frame read; the entry by
    /// `toggleFullScreen`; the head held (`Held { bar: Hidden }`); the signs shown; the exit, the
    /// head followed as the service will ([`Session::leave`]: nothing called in the transition,
    /// the head given back with the plan at the « out » of winit, then F35), the place of the
    /// buttons read at each turn from F35 to the stillness. Red if (a) more than one button acts as
    /// close or as the green, or one of them is out of our window, or a button made is left in the
    /// content view; (b) another window of the application is seen over the buttons; (c) the frame,
    /// the exit finished, differs from the one read before the entry by more than [`TOLERANCE`]
    /// (its posed fault: the frame changed by the test between the « out » of winit and the
    /// stillness); (d) the frame moved between its reading and the asking of the entry, read again
    /// after the loop has run until the frame stood still; (e) the full screen was not left by the
    /// way asked; (f) the head was given back, F35 called or `hold` called at a turn of the
    /// transition (winit still saying the window in full screen, the mask no longer; its posed
    /// fault: the giving back and F35 at the first turn the mask lost the full screen); (g) the
    /// window and the buttons still, one of the three buttons is more than [`TOLERANCE`] from its
    /// place read before the entry, or out of our window (its posed fault: the same as (f)); and,
    /// in every exit, if the mask still said full screen at the « out » of winit, or if that
    /// « out » came at the turn the mask lost the full screen (the stop of 16.17 (h) (5)). Every
    /// case runs, and every judgment of a case after its exit, so that (g) is judged on the posed
    /// fault (f) shares with it; their faults are given together. Notes: what the giving back
    /// answered, each `Unheld` of the exit, the turns of winit and of the mask, and their times;
    /// the place of the buttons of AppKit, the one F35 gave before the entry, and each change of
    /// it from F35 to the stillness, with its turn and its time since the « out ».
    fn full_screen_exit_leaves_one_set_of_buttons_and_the_frame(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let mut faults = Vec::new();
        for start in [Start::Smaller, Start::Maximized] {
            for exit in [Exit::Click, Exit::Toggle, Exit::Command] {
                if let Err(fault) = exit_case(session, start, exit) {
                    faults.push(format!("{start:?}, by {exit:?}: {fault}"));
                }
            }
        }
        check(faults.is_empty(), || faults.join("; "))?;
        Ok(Outcome::Passed)
    }

    /// One case of [`full_screen_exit_leaves_one_set_of_buttons_and_the_frame`].
    fn exit_case(session: &mut Session, start: Start, exit: Exit) -> Result<(), String> {
        let made = session.started(start)?;
        let of_appkit = buttons_place(&made.appkit)?;
        let _ = placed(session.place(&made, &ROW)?)?;
        let placed_before = buttons_place(&made.appkit)?;
        let before = made.appkit.frame();
        let actions = {
            let [close, _, zoom] = buttons_of(&made.appkit)?;
            [
                close.action().ok_or("the window's close has no action")?,
                zoom.action().ok_or("the window's zoom has no action")?,
            ]
        };
        // Turns of the loop between the reading and the entry, until the frame stands still: a
        // change the system animates shows only there.
        session.still_for(&made.appkit, FULL_SCREEN_STILL_TURNS)?;
        let at_entry = made.appkit.frame();
        check(same_frame(at_entry, before), || {
            format!("the frame moved before the entry: {at_entry:?} where {before:?} was read")
        })?;
        session.full_screen(&made, true)?;
        let bar = detached_bar(&made.appkit)
            .map(|(window, content)| (Weak::from_retained(&window), Weak::from_retained(&content)));
        let mut head = None;
        let main = session.main;
        let left = session.hold(&made, &mut head).and_then(|answer| {
            let (_, bar, _) = held(answer)?;
            check(bar == BarState::Hidden, || {
                format!("the bar is {bar:?} where Hidden was due")
            })?;
            if let Some(held) = head.as_ref() {
                show_full_screen_signs(main, held, true);
            }
            session.leave(&made, &mut head, exit, &mut || {})
        });
        if let Some(head) = head.take() {
            session.release(head, false);
        }
        let out = session.full_screen(&made, false);
        let exit_seen = left?;
        out?;
        println!(
            "    note: {start:?}, by {exit:?}: given back {:?}; unheld during the exit {:?}; \
             (turn, time, winit says full screen, the mask says it) {:?}; the « out » of winit \
             (turn, time) {:?}, the mask lost (turn, time) {:?}, still at {:?}",
            exit_seen.given,
            exit_seen.unheld,
            exit_seen.states.changes,
            exit_seen.states.out,
            exit_seen.states.mask_lost,
            exit_seen.still,
        );
        println!(
            "    note: {start:?}, by {exit:?}: the buttons at the place of AppKit {of_appkit:?}, \
             placed by F35 before the entry {placed_before:?}; from F35 at the « out » to the \
             stillness (turn, time since the « out », place) {:?}",
            exit_seen.buttons
        );
        // Every case judged, its faults given together: the posed fault of (g) is the one of (f).
        let mut faults = exit_seen.faults(&placed_before);
        let seen = actions.map(|action| seen_acting_as(main, action, &made.appkit));
        faults.extend(
            check(
                seen.iter()
                    .all(|found| found.len() == 1 && found.iter().all(|(ours, _)| *ours)),
                || {
                    format!(
                        "two sets of buttons seen, or one out of our window (ours, frame): \
                         {seen:?}"
                    )
                },
            )
            .err(),
        );
        faults.extend(
            buttons_in_content(&made.appkit)
                .and_then(|left_made| {
                    check(left_made.is_empty(), || {
                        format!(
                            "{} buttons made left in the content view after the exit",
                            left_made.len()
                        )
                    })
                })
                .err(),
        );
        let known = bar.map_or_else(Vec::new, |(window, content)| {
            vec![
                ("the window of the bar held", window.load()),
                (
                    "the window of the bar's content view",
                    content.load().and_then(|content| content.window()),
                ),
            ]
        });
        faults.extend(
            windows_over_the_buttons(main, &made.appkit, &known)
                .and_then(|over| {
                    check(over.is_empty(), || {
                        format!("other windows seen over the buttons: {over:?}")
                    })
                })
                .err(),
        );
        let after = made.appkit.frame();
        faults.extend(
            check(same_frame(after, before), || {
                format!("the frame after the exit is {after:?}, where {before:?} was left")
            })
            .err(),
        );
        check(faults.is_empty(), || faults.join(", "))
    }

    /// The window of the bar a head holds, as the test reads it in full screen before the head
    /// holds (the window of the window's own close), weak: the test never keeps it alive.
    fn bar_window_held(made: &Made) -> Result<Weak<NSWindow>, String> {
        detached_bar(&made.appkit)
            .map(|(window, _)| Weak::from_retained(&window))
            .ok_or_else(|| "no detached bar in full screen".to_owned())
    }

    /// The reason the parts of a test after a putting away are skipped: AppKit did not put the
    /// window of the bar back on the screen.
    const NO_WINDOW_TO_PUT_AWAY: &str = "skipped: no window to put away";

    /// presentation.md 16.17 (f) 3: the bar back after a putting away. Entry, the head held; exit
    /// by the click (by `toggleFullScreen` if the click does not act, noted); the exit finished,
    /// before the giving back, the window of the bar held read on the screen or not; put back on
    /// it by the test if not (`orderFront`); then the head given back with the plan. Red if that
    /// window is on the screen at the giving back and was not put away; noted, whether AppKit had
    /// left it there or the test put it back. Then entry again, the head held: red if the call
    /// does not answer `Held { bar: Hidden }`; noted, whether the window of the bar is the same as
    /// at the first entry, and whether it is on the screen. Then exit, and entry without a head
    /// (as `hold_head` false): red if the content view of the bar is hidden or its window ignores
    /// the mouse. Skipped after the giving back if the window of the bar is not on the screen even
    /// once put back.
    fn full_screen_bar_back_after_a_put_away(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let made = session.started(Start::Smaller)?;
        session.full_screen(&made, true)?;
        let first = bar_window_held(&made)?;
        let mut head = None;
        let _ = held(session.hold(&made, &mut head)?)?;
        let mut on_screen = (false, false);
        let mut read_then_put_back = || {
            if let Some(window) = first.load() {
                on_screen.0 = window.isVisible();
                if !on_screen.0 {
                    window.orderFront(None);
                }
                on_screen.1 = window.isVisible();
            }
        };
        let left = match session.leave(&made, &mut head, Exit::Click, &mut read_then_put_back) {
            Err(fault) if fault.starts_with("never: the exit") => {
                println!("    note: the click did not act ({fault}): left by toggleFullScreen");
                session.leave(&made, &mut head, Exit::Toggle, &mut read_then_put_back)
            }
            left => left,
        };
        if let Some(head) = head.take() {
            session.release(head, false);
        }
        let exit_seen = left?;
        let given = exit_seen.given.ok_or("the head was not given back")?;
        let (left_there, at_giving_back) = on_screen;
        println!(
            "    note: the window of the bar {} at the giving back; given back {given:?}",
            match (left_there, at_giving_back) {
                (true, _) => "left on the screen by AppKit (the case seen in the editor)",
                (false, true) => "put back on the screen by the test",
                (false, false) => "not on the screen, even put back",
            }
        );
        if !at_giving_back {
            return Ok(Outcome::Skipped(NO_WINDOW_TO_PUT_AWAY));
        }
        check(given.bar_window_put_away, || {
            "the window of the bar on the screen at the giving back was not put away".to_owned()
        })?;
        session.full_screen(&made, true)?;
        let second = bar_window_held(&made)?;
        let same = matches!(
            (first.load(), second.load()),
            (Some(one), Some(other)) if Retained::as_ptr(&one) == Retained::as_ptr(&other)
        );
        let shown = second.load().is_some_and(|window| window.isVisible());
        println!("    note: entry again: the same window of the bar {same}, on the screen {shown}");
        let again = session.hold(&made, &mut head).and_then(|answer| {
            let (_, bar, _) = held(answer)?;
            check(bar == BarState::Hidden, || {
                format!("entry again: the bar is {bar:?} where Hidden was due")
            })
        });
        let left_again = session.leave(&made, &mut head, Exit::Toggle, &mut || {});
        if let Some(head) = head.take() {
            session.release(head, false);
        }
        again?;
        left_again?;
        let without_head = session.through_full_screen(&made, |_| {
            let (window, content) = detached_bar(&made.appkit)
                .ok_or("no detached bar in full screen without a head")?;
            Ok((content.isHidden(), window.ignoresMouseEvents()))
        })?;
        check(without_head == (false, false), || {
            format!("entry without a head: the bar (hidden, ignoring the mouse) {without_head:?}")
        })?;
        Ok(Outcome::Passed)
    }

    /// presentation.md 16.17 (f) 4: in full screen, the head held then given back, as when
    /// `hold_head` turns false: the plan takes nothing off the screen, and the bar gets its values.
    /// Red if the window of the bar was put away, or if its content view stays hidden; red too if
    /// the bridge did not read our window, in full screen (its mask), for the plan: the plan
    /// refuses on that mask whatever the caller says of the exit, and only the bridge reads it.
    fn full_screen_head_released_in_full_screen_puts_nothing_away(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let made = session.started(Start::Smaller)?;
        session.through_full_screen(&made, |session| {
            let (_, content) =
                detached_bar(&made.appkit).ok_or("no detached bar in full screen")?;
            let mut head = None;
            let _ = held(session.hold(&made, &mut head)?)?;
            let head = head.ok_or("no head held")?;
            let mut plan = RealGiveBack::new(false);
            let given = release_full_screen_head(session.main, head, &mut plan);
            println!(
                "    note: given back in full screen: {given:?}; read {:?}",
                plan.read
            );
            check(
                plan.read
                    .is_some_and(|read| read.our_window && read.full_screen),
                || {
                    format!(
                        "the bridge did not read our window in full screen: {:?}",
                        plan.read
                    )
                },
            )?;
            check(!given.bar_window_put_away, || {
                "the window of the bar was put away in full screen".to_owned()
            })?;
            check(!content.isHidden(), || {
                "the content view of the bar stays hidden".to_owned()
            })?;
            Ok(Outcome::Passed)
        })
    }

    /// presentation.md 16.17 (f) 7: the window of the bar left on the screen is put away. Exit by
    /// `toggleFullScreen`; the exit finished, before the giving back, the test puts the window of
    /// the bar held back on the screen (`orderFront`), the state the double set in the editor
    /// came from; then the head is given back with the plan. Red if the window was not put away,
    /// if it is still on the screen, or if more than one button that closes is seen. Skipped if
    /// AppKit does not put that window back on the screen.
    fn full_screen_bar_window_left_on_screen_is_put_away(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let made = session.started(Start::Smaller)?;
        let close = {
            let [close, ..] = buttons_of(&made.appkit)?;
            close.action().ok_or("the window's close has no action")?
        };
        session.full_screen(&made, true)?;
        let bar = bar_window_held(&made)?;
        let mut head = None;
        let _ = held(session.hold(&made, &mut head)?)?;
        let mut put_back = false;
        let left = session.leave(&made, &mut head, Exit::Toggle, &mut || {
            if let Some(window) = bar.load() {
                window.orderFront(None);
                put_back = window.isVisible();
            }
        });
        if let Some(head) = head.take() {
            session.release(head, false);
        }
        let given = left?.given.ok_or("the head was not given back")?;
        println!("    note: put back on the screen {put_back}; given back {given:?}");
        if !put_back {
            return Ok(Outcome::Skipped(NO_WINDOW_TO_PUT_AWAY));
        }
        let still_shown = bar.load().is_some_and(|window| window.isVisible());
        let closes = seen_acting_as(session.main, close, &made.appkit);
        check(given.bar_window_put_away && !still_shown, || {
            format!(
                "the window of the bar left on the screen: put away {}, on the screen {still_shown}",
                given.bar_window_put_away
            )
        })?;
        check(closes.len() == 1, || {
            format!("more than one button that closes seen: {closes:?}")
        })?;
        Ok(Outcome::Passed)
    }

    /// presentation.md 16.17 (d), (f) 6, on the real AppKit: a head dropped, without a plan, takes
    /// no window off the screen. Entry, the head held; exit by `toggleFullScreen`, the head still
    /// held; the exit finished, the test puts the window of the bar held back on the screen
    /// (`orderFront`), then drops the head. Red if that window is no longer on the screen. The test
    /// then takes it off the screen itself (`orderOut`), so that no test after it sees its buttons.
    /// Skipped if AppKit does not put that window back on the screen.
    fn full_screen_head_dropped_after_the_exit_puts_nothing_away(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let made = session.started(Start::Smaller)?;
        session.full_screen(&made, true)?;
        let bar = bar_window_held(&made);
        let mut head = None;
        let holding = session.hold(&made, &mut head).and_then(held);
        let out = session.full_screen(&made, false);
        let bar = bar?;
        let _ = holding?;
        out?;
        let head = head.ok_or("no head held")?;
        let (left_there, put_back) = bar.load().map_or((false, false), |window| {
            let left_there = window.isVisible();
            window.orderFront(None);
            (left_there, window.isVisible())
        });
        drop(head);
        let still_shown = bar.load().is_some_and(|window| {
            let shown = window.isVisible();
            window.orderOut(None);
            shown
        });
        println!(
            "    note: the window of the bar left on the screen by AppKit {left_there}, on the screen \
             before the drop {put_back}, after it {still_shown}"
        );
        if !put_back {
            return Ok(Outcome::Skipped(NO_WINDOW_TO_PUT_AWAY));
        }
        check(still_shown, || {
            "the drop of the head took the window of the bar off the screen".to_owned()
        })?;
        Ok(Outcome::Passed)
    }

    /// presentation.md 16.17 (f) 8: an exit asked during an entry is kept or sent, then sent again
    /// until AppKit takes it. Three parts, each in both starts ([`Start`]): (a) the entry asked by
    /// `set_fullscreen(Some(Borderless(None)))`, as the command does, and the exit asked at the
    /// first pass that follows; (b) the entry by `toggleFullScreen`, sent from the loop (the way
    /// of the green, the menu and the keys), winit and the mask read right after it in the same
    /// call, and the exit asked at the first pass winit says the window in full screen (in both,
    /// the binary plays the caller, [`KeptExit`]); (c) the resending at the start of an exit of
    /// AppKit ([`ExitOfAppKit`]). Green when the three parts are green in both starts: no part
    /// says « skipped », and the whole test says it only in hidden windows. The faults of each
    /// part are said in [`KeptExit::faults`] and [`ExitOfAppKit::faults`].
    fn full_screen_exit_asked_during_the_entry_is_kept(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let mut faults = Vec::new();
        for start in [Start::Smaller, Start::Maximized] {
            for entry in [Entry::ByWinit, Entry::ByAppKit] {
                if let Err(fault) = exit_asked_during_the_entry(session, start, entry) {
                    faults.push(format!("{start:?}, {}: {fault}", entry.part()));
                }
            }
            if let Err(fault) = resending_at_an_exit_of_appkit(session, start) {
                faults.push(format!("{start:?}, {}: {fault}", ExitOfAppKit::PART));
            }
        }
        check(faults.is_empty(), || faults.join("; "))?;
        Ok(Outcome::Passed)
    }

    /// The part (a) or (b) of [`full_screen_exit_asked_during_the_entry_is_kept`], by `entry`:
    /// the window made from `start`, its frame still, then followed ([`follow`]) with the binary
    /// as the caller; the window taken out of the full screen whatever failed.
    fn exit_asked_during_the_entry(
        session: &mut Session,
        start: Start,
        entry: Entry,
    ) -> Result<(), String> {
        let made = session.started(start)?;
        session.still_for(&made.appkit, FULL_SCREEN_STILL_TURNS)?;
        let mut caller = KeptExit::new(entry);
        let settled = follow(session, &made, &mut caller);
        let out = session.full_screen(&made, false);
        caller.note(start);
        let mut faults = caller.faults(settled?);
        faults.extend(out.err());
        check(faults.is_empty(), || faults.join(", "))
    }

    /// The part (c) of [`full_screen_exit_asked_during_the_entry_is_kept`]: the window made from
    /// `start`, taken to full screen, its entry done (winit and the mask say it, then the frame
    /// still for [`FULL_SCREEN_STILL_TURNS`] turns), then followed ([`follow`]) through the exit
    /// [`ExitOfAppKit`] launches; the window taken out of the full screen whatever failed.
    fn resending_at_an_exit_of_appkit(session: &mut Session, start: Start) -> Result<(), String> {
        let made = session.started(start)?;
        let mut part = ExitOfAppKit::new();
        let settled = session.through_full_screen(&made, |session| {
            check(made.window.fullscreen().is_some(), || {
                "winit does not say the window in full screen, its entry done".to_owned()
            })?;
            follow(session, &made, &mut part)
        });
        part.note(start);
        let faults = part.faults(settled?);
        check(faults.is_empty(), || faults.join(", "))
    }

    /// A part of presentation.md 16.17 (f) 8, run at the wait of each pass of the loop.
    trait Part {
        /// One pass of the loop, at its wait, inside it.
        fn turn(&mut self, made: &Made, handle: &WindowHandle<'_>, main: MainThreadMarker);
        /// What winit and the mask said so far.
        fn states(&self) -> &StatesSeen;
    }

    /// Runs the loop, `part` at the wait of each pass, until winit has said the window out and the
    /// window stays out (winit and the mask say it out, its frame the same) for
    /// [`FULL_SCREEN_STILL_TURNS`] turns of [`SLICE`]: whether that came within
    /// [`FULL_SCREEN_SETTLE_LIMIT`], before any return to the full screen. Winit and the mask are
    /// read at every pass until then, and not only until the « out »: a window that went back in
    /// after it, then stood still, does not come out green.
    fn follow(session: &mut Session, made: &Made, part: &mut impl Part) -> Result<bool, String> {
        let handle = handle_of(&made.window)?;
        let main = session.main;
        let begun = Instant::now();
        let mut last_frame = made.appkit.frame();
        let mut still = 0;
        while still < FULL_SCREEN_STILL_TURNS {
            if begun.elapsed() > FULL_SCREEN_SETTLE_LIMIT || part.states().back_in.is_some() {
                return Ok(false);
            }
            session.turn_calling(|| part.turn(made, &handle, main))?;
            let frame = made.appkit.frame();
            still = if part.states().out_and_out_still() && frame == last_frame {
                still + 1
            } else {
                0
            };
            last_frame = frame;
        }
        Ok(true)
    }

    /// The bound of the answer to an exit sent: past it, an exit the mask says not taken is sent
    /// again. The default of `system_ui.full_screen.exit_answer_wait_ms` (500 ms, nine times the
    /// longest loss of the mask seen after a sending, 56.5 ms), which the binary does not read: it
    /// plays the caller with the defaults (presentation.md 16.17 (d) (i), (n) (1)).
    const EXIT_ANSWER_WAIT: Duration = Duration::from_millis(500);

    /// The span the resendings of an exit cover after its first sending. The default of
    /// `system_ui.full_screen.exit_resend_span_ms` (2 s, twice the second a change of space lasts
    /// by what winit writes), which the binary does not read (presentation.md 16.17 (n) (2)).
    const EXIT_RESEND_SPAN: Duration = Duration::from_secs(2);

    /// The resendings an exit may have, fixed at its first sending: [`EXIT_RESEND_SPAN`] over
    /// [`EXIT_ANSWER_WAIT`], rounded down (four).
    fn resendings_allowed() -> u32 {
        u32::try_from(EXIT_RESEND_SPAN.as_millis() / EXIT_ANSWER_WAIT.as_millis())
            .unwrap_or(u32::MAX)
    }

    /// What made a sending of the exit ([`Sent::by`]): the request, sent at once.
    const BY_REQUEST: &str = "the request";
    /// The request kept in the transition, made again once winit and the mask say the full screen.
    const BY_KEPT_REQUEST: &str = "the request kept";
    /// A resending, past the bound of the sending before.
    const BY_RESENDING: &str = "a resending";
    /// The second request, which never sends: a sending it made is a fault ([`KeptExit::faults`]).
    /// The label a fault posed by hand on the second request carries (presentation.md 16.17 (f) 8):
    /// the caller of this test never sends with it.
    const BY_SECOND_REQUEST: &str = "the second request";

    /// How the window enters the full screen in the parts (a) and (b) of presentation.md
    /// 16.17 (f) 8.
    #[derive(Debug, Clone, Copy, PartialEq, Eq)]
    enum Entry {
        /// (a) Asked of winit, `set_fullscreen(Some(Borderless(None)))`, as the command does: winit
        /// sets its state, then sends `toggleFullScreen`, in the same call.
        ByWinit,
        /// (b) `toggleFullScreen`, sent from the loop: the way of the green, the menu and the
        /// keys, where winit sets its state at its call « will enter ».
        ByAppKit,
    }

    impl Entry {
        /// The name of the part, for the faults and the notes.
        fn part(self) -> &'static str {
            match self {
                Entry::ByWinit => "(a) the entry by winit",
                Entry::ByAppKit => "(b) the entry by AppKit",
            }
        }
    }

    /// A sending of the exit by `leave_full_screen`: what made it, its pass, its time since the
    /// entry asked, what winit and the mask said just before it, and its answer.
    #[derive(Debug)]
    struct Sent {
        by: &'static str,
        pass: u32,
        at: Duration,
        winit_full: bool,
        mask_full: bool,
        answer: Result<bool, BridgeError>,
    }

    /// The caller of the parts (a) and (b) of [`full_screen_exit_asked_during_the_entry_is_kept`],
    /// at the wait of each pass of the loop, as the service and the editor (presentation.md
    /// 16.17 (d) and (n)): the entry asked at the first pass, by `entry`; the exit asked at the
    /// first pass that follows in (a), at the first pass winit says the window in full screen in
    /// (b); the request kept if the window is in the transition (winit says full screen, the mask
    /// not yet) and made again at the first pass both say it, or served without sending if winit
    /// says the window out first; sent at once if both say it. Once sent and answered `true`, the
    /// state « exit asked »: at the first pass past [`EXIT_ANSWER_WAIT`] after the last sending,
    /// winit and the mask still saying full screen (read by the binary before it sends), the exit
    /// is sent again, at most [`resendings_allowed`] times, fixed at the first sending; past the
    /// bound of the last, the mask still saying it, the exit is given up; the « out » of winit or
    /// the mask lost ends that state (an exit under way). At the pass after the first sending, in
    /// the bound, winit still saying full screen, a second request, answered « exit already under
    /// way » without sending anything ((d) (i)).
    struct KeptExit {
        /// How the entry is asked.
        entry: Entry,
        /// The passes run.
        pass: u32,
        /// When the entry was asked: the times of the notes count from it.
        begun: Instant,
        /// What winit and the mask said at each pass.
        states: StatesSeen,
        /// What winit and the mask said right after the entry asked, in the same call.
        after_entry_asked: Option<(bool, bool)>,
        /// The request of the exit: its pass, its time, what winit and the mask said.
        asked: Option<(u32, Duration, bool, bool)>,
        /// A request kept in the transition, not yet sent nor served.
        pending: bool,
        /// The requests kept.
        kept: u32,
        /// The pass a kept request was served without sending: winit said the window out before
        /// the mask took the full screen, an entry that failed.
        served_unsent: Option<u32>,
        /// Each sending.
        sends: Vec<Sent>,
        /// The state « exit asked »: the time of the last sending answered `true`.
        exit_asked: Option<Duration>,
        /// The resendings still allowed, fixed at the first sending.
        resendings_left: u32,
        /// The second request: its pass, its time, and whether it fell in the bound of the first
        /// sending, winit saying full screen (then answered « exit already under way »).
        second: Option<(u32, Duration, bool)>,
        /// The pass and the time the exit was given up.
        given_up: Option<(u32, Duration)>,
    }

    impl Part for KeptExit {
        /// One pass of the caller: at the first, the entry asked, then winit and the mask read
        /// right after it, in the same call; at each other, winit and the mask read, then the
        /// caller's decisions ([`KeptExit::step`]).
        fn turn(&mut self, made: &Made, handle: &WindowHandle<'_>, main: MainThreadMarker) {
            self.pass += 1;
            if self.pass == 1 {
                self.begun = Instant::now();
                match self.entry {
                    Entry::ByWinit => made
                        .window
                        .set_fullscreen(Some(Fullscreen::Borderless(None))),
                    Entry::ByAppKit => made.appkit.toggleFullScreen(None),
                }
                let read = (
                    made.window.fullscreen().is_some(),
                    in_full_screen(&made.appkit),
                );
                self.after_entry_asked = Some(read);
                self.states.note(1, self.begun.elapsed(), read.0, read.1);
                return;
            }
            self.step(
                self.begun.elapsed(),
                made.window.fullscreen().is_some(),
                in_full_screen(&made.appkit),
                || leave_full_screen(handle, main),
            );
        }

        fn states(&self) -> &StatesSeen {
            &self.states
        }
    }

    impl KeptExit {
        /// The caller of a part, before its first pass.
        fn new(entry: Entry) -> Self {
            KeptExit {
                entry,
                pass: 0,
                begun: Instant::now(),
                states: StatesSeen::default(),
                after_entry_asked: None,
                asked: None,
                pending: false,
                kept: 0,
                served_unsent: None,
                sends: Vec::new(),
                exit_asked: None,
                resendings_left: 0,
                second: None,
                given_up: None,
            }
        }

        /// The decisions of the caller at a pass after the first, at `now` since the entry asked,
        /// winit saying the window in full screen (`winit_full`), the mask saying it
        /// (`mask_full`); `leave` sends the exit. See [`KeptExit`].
        fn step(
            &mut self,
            now: Duration,
            winit_full: bool,
            mask_full: bool,
            mut leave: impl FnMut() -> Result<bool, BridgeError>,
        ) {
            let pass = self.pass;
            self.states.note(pass, now, winit_full, mask_full);
            // One decision a pass, the entry pass 1's: winit full in the sending, the request waits.
            if self.asked.is_none() && (self.entry == Entry::ByWinit || winit_full) {
                self.asked = Some((pass, now, winit_full, mask_full));
                if winit_full && !mask_full {
                    self.pending = true;
                    self.kept += 1;
                } else if winit_full {
                    self.send(BY_REQUEST, now, winit_full, mask_full, &mut leave);
                }
            } else if self.second.is_none()
                && let Some(first_at) = self
                    .sends
                    .first()
                    .filter(|first| first.pass + 1 == pass)
                    .map(|first| first.at)
            {
                // In the bound of the first sending, the request is answered « exit already under
                // way », and nothing is sent ((d) (i)).
                let in_bound = winit_full && now.saturating_sub(first_at) < EXIT_ANSWER_WAIT;
                self.second = Some((pass, now, in_bound));
            }
            if self.pending && winit_full && mask_full {
                self.pending = false;
                self.send(BY_KEPT_REQUEST, now, winit_full, mask_full, &mut leave);
            } else if self.pending && !winit_full && self.states.winit_was_full {
                self.pending = false;
                self.served_unsent = Some(pass);
            } else if let Some(last) = self.exit_asked {
                if !(winit_full && mask_full) {
                    // The « out », or the mask lost: an exit under way, the resending ends.
                    self.exit_asked = None;
                } else if now.saturating_sub(last) >= EXIT_ANSWER_WAIT {
                    if self.resendings_left == 0 {
                        // Past the bound of the last resending, the mask still says the full
                        // screen: the exit is given up.
                        self.exit_asked = None;
                        self.given_up = Some((pass, now));
                    } else {
                        self.resendings_left -= 1;
                        self.send(BY_RESENDING, now, winit_full, mask_full, &mut leave);
                    }
                }
            }
        }

        /// The exit sent by `leave`, made `by`, at `now`, winit and the mask saying `winit_full`
        /// and `mask_full`: the resendings allowed fixed at the first sending; the state « exit
        /// asked » from `now` if the answer is `true`, ended otherwise.
        fn send(
            &mut self,
            by: &'static str,
            now: Duration,
            winit_full: bool,
            mask_full: bool,
            leave: &mut impl FnMut() -> Result<bool, BridgeError>,
        ) {
            let answer = leave();
            if self.sends.is_empty() {
                self.resendings_left = resendings_allowed();
            }
            self.exit_asked = matches!(answer, Ok(true)).then_some(now);
            self.sends.push(Sent {
                by,
                pass: self.pass,
                at: now,
                winit_full,
                mask_full,
                answer,
            });
        }

        /// What became of the second request, for the note.
        fn second_request(&self) -> String {
            let sent = self.sends.iter().any(|sent| sent.by == BY_SECOND_REQUEST);
            match (self.second, self.sends.first()) {
                (Some((pass, at, true)), _) if sent => {
                    format!("made at pass {pass}, {at:?}, in the bound: the exit sent")
                }
                (Some((pass, at, true)), _) => format!(
                    "made at pass {pass}, {at:?}, in the bound: answered « exit already under \
                     way », nothing sent"
                ),
                (Some((pass, at, false)), _) => format!(
                    "not made: at pass {pass}, {at:?}, past the bound of the first sending or \
                     winit saying the window out"
                ),
                (None, Some(_)) => "not made: no pass after the first sending".to_owned(),
                (None, None) => "not made: nothing sent".to_owned(),
            }
        }

        /// In (b), what the entry sent showed of the gap of presentation.md 16.17 (n) (7): winit
        /// saying the full screen already in the sending, or the passes of the loop between the
        /// sending and the first pass winit says it; and the mask saying the entry before winit,
        /// which goes back to the architect.
        fn winit_after_the_entry(&self) -> String {
            let first_in = self
                .states
                .changes
                .iter()
                .find(|&&(_, _, winit, _)| winit)
                .map(|&(pass, ..)| pass);
            let gap = match first_in {
                Some(1) => {
                    "winit said the full screen in the sending itself: the gap nil".to_owned()
                }
                Some(2) => "no pass between the sending and the first pass winit said the full \
                            screen"
                    .to_owned(),
                Some(pass) => format!(
                    "{} passes between the sending and the first pass winit said the full screen",
                    pass.saturating_sub(2)
                ),
                None => "winit never said the full screen".to_owned(),
            };
            if self.after_entry_asked == Some((false, true)) {
                format!(
                    "{gap}; the mask said the full screen before winit, right after the sending: \
                     (n) (7) goes back to the architect"
                )
            } else {
                gap
            }
        }

        /// The notes of the part, each with its pass and its time since the entry asked: what
        /// winit and the mask said right after the entry asked (and, in (b), the gap of (n) (7));
        /// the request, and whether the window was in the transition then; each sending and its
        /// answer; the second request; the sending AppKit took (the last before the mask was
        /// lost) and the one before it, which frame the end of the animation of the entry; each
        /// change of winit and of the mask until the stillness; the taking and the loss of the
        /// mask, the « out » of winit; a request served without sending; the giving up.
        fn note(&self, start: Start) {
            let part = self.entry.part();
            let sent_before_the_loss: Vec<(&str, u32, Duration)> =
                self.states.mask_lost.map_or_else(Vec::new, |(lost, _)| {
                    self.sends
                        .iter()
                        .filter(|sent| sent.pass < lost)
                        .map(|sent| (sent.by, sent.pass, sent.at))
                        .collect()
                });
            let taken_and_before =
                &sent_before_the_loss[sent_before_the_loss.len().saturating_sub(2)..];
            println!(
                "    note: {start:?}, {part}: right after the entry asked (winit says full screen, \
                 the mask says it) {:?}{}; asked (pass, time, winit, mask) {:?}, in the \
                 transition {}; requests kept {}, served without sending at {:?}",
                self.after_entry_asked,
                if self.entry == Entry::ByAppKit {
                    format!(", {}", self.winit_after_the_entry())
                } else {
                    String::new()
                },
                self.asked,
                self.asked.is_some_and(|(_, _, winit, mask)| winit && !mask),
                self.kept,
                self.served_unsent,
            );
            println!(
                "    note: {start:?}, {part}: sent {:?}; the second request {}; the sending AppKit \
                 took and the one before it (by, pass, time) {taken_and_before:?}; given up at \
                 {:?}",
                self.sends,
                self.second_request(),
                self.given_up,
            );
            println!(
                "    note: {start:?}, {part}: (pass, time, winit says full screen, the mask says \
                 it) {:?}; the mask took the full screen at {:?}, lost it at {:?}; the « out » of \
                 winit at {:?}",
                self.states.changes, self.states.mask_took, self.states.mask_lost, self.states.out,
            );
        }

        /// The faults of the part, each judged whatever the others gave (`settled`: the window
        /// out and still within [`FULL_SCREEN_SETTLE_LIMIT`], before any return to the full
        /// screen): the exit never asked; a sending within [`EXIT_ANSWER_WAIT`] of the one before;
        /// a sending while the mask had lost the full screen or winit said the window out; a
        /// sending answered other than `true`; more than `1 +` [`resendings_allowed`] sendings;
        /// the second request that sends; more than one request kept; the entry failed (the
        /// request served without sending: the test would prove nothing); the exit asked, nothing
        /// sent nor served; a return to the full screen, or the stop (h) (5); then the end: the
        /// mask lost without the « out » of winit, the window never out (the stop (h) (9) named
        /// only when a sending was made and every sending was right), or never still.
        fn faults(&self, settled: bool) -> Vec<String> {
            let not_second = || {
                self.sends
                    .iter()
                    .filter(|sent| sent.by != BY_SECOND_REQUEST)
            };
            let too_soon: Vec<(u32, Duration)> = not_second()
                .zip(not_second().skip(1))
                .filter(|(before, sent)| sent.at.saturating_sub(before.at) < EXIT_ANSWER_WAIT)
                .map(|(_, sent)| (sent.pass, sent.at))
                .collect();
            let out_of_full: Vec<(u32, bool, bool)> = self
                .sends
                .iter()
                .filter(|sent| !(sent.winit_full && sent.mask_full))
                .map(|sent| (sent.pass, sent.winit_full, sent.mask_full))
                .collect();
            let not_true: Vec<(u32, &Result<bool, BridgeError>)> = self
                .sends
                .iter()
                .filter(|sent| !matches!(sent.answer, Ok(true)))
                .map(|sent| (sent.pass, &sent.answer))
                .collect();
            let most = usize::try_from(resendings_allowed())
                .unwrap_or(usize::MAX)
                .saturating_add(1);
            let mut faults: Vec<String> = [
                check(self.asked.is_some(), || {
                    "the exit never asked: winit never said the window in full screen".to_owned()
                }),
                check(too_soon.is_empty(), || {
                    format!(
                        "a sending within {EXIT_ANSWER_WAIT:?} of the one before (pass, time): \
                         {too_soon:?}"
                    )
                }),
                check(out_of_full.is_empty(), || {
                    format!(
                        "a sending while the mask had lost the full screen or winit said the \
                         window out (pass, winit, mask): {out_of_full:?}"
                    )
                }),
                check(not_true.is_empty(), || {
                    format!("a sending answered other than true (pass, answer): {not_true:?}")
                }),
                check(self.sends.len() <= most, || {
                    format!("{} sendings, more than {most}", self.sends.len())
                }),
                check(
                    self.sends.iter().all(|sent| sent.by != BY_SECOND_REQUEST),
                    || {
                        "the second request sent the exit, where « exit already under way » was due"
                            .to_owned()
                    },
                ),
                check(self.kept <= 1, || {
                    format!("more than one request kept ({})", self.kept)
                }),
                check(
                    self.asked.is_none() || !self.sends.is_empty() || self.served_unsent.is_some(),
                    || "the exit asked, nothing sent nor served".to_owned(),
                ),
                check(self.served_unsent.is_none(), || {
                    format!(
                        "the entry failed: winit said the window out at pass {:?}, the request \
                         kept served without sending: the sending not tried",
                        self.served_unsent
                    )
                }),
            ]
            .into_iter()
            .filter_map(Result::err)
            .collect();
            faults.extend(self.states.back_in_or_stop_fault());
            if !settled && self.states.back_in.is_none() {
                let lost_after_a_sending = self.states.mask_lost.is_some_and(|(lost, _)| {
                    self.sends.first().is_some_and(|sent| sent.pass < lost)
                });
                faults.push(match (self.states.out, lost_after_a_sending) {
                    (None, true) => "the mask lost without the « out » of winit".to_owned(),
                    (None, false) if faults.is_empty() => {
                        "never: the exit asked during the entry (AppKit ignored every sending: \
                         the stop (h) (9))"
                            .to_owned()
                    }
                    (None, false) => "never: the exit asked during the entry".to_owned(),
                    (Some(_), _) => "never settled: the exit asked during the entry".to_owned(),
                });
            }
            faults
        }
    }

    /// The part (c) of [`full_screen_exit_asked_during_the_entry_is_kept`], the resending at the
    /// start of an exit of AppKit (presentation.md 16.17 (f) 8 (c), (n), the second written
    /// limit): the window in full screen, its entry done; at the first pass, an exit launched by
    /// `toggleFullScreen`, as a person by the menu, and in the same call, right after it, the mask
    /// read, then, if it still says the full screen, `leave_full_screen` called, as a resending
    /// that would fall then; the mask read at the first pass that follows, the true earliest
    /// moment of a resending, noted apart; then the exit followed to the stillness. Either reading
    /// right after the launch is a result, never « skipped ».
    struct ExitOfAppKit {
        /// The passes run.
        pass: u32,
        /// When the exit was launched: the times of the notes count from it.
        begun: Instant,
        /// What winit and the mask said at each pass.
        states: StatesSeen,
        /// Whether the mask still said the full screen right after the exit launched, in the same
        /// call.
        right_after: Option<bool>,
        /// The time `leave_full_screen` was called right after the launch, the mask still saying
        /// the full screen, and its answer.
        resent: Option<(Duration, Result<bool, BridgeError>)>,
        /// Whether the mask said the full screen at the first pass that follows.
        first_pass_after: Option<bool>,
    }

    impl Part for ExitOfAppKit {
        /// One pass: at the first, the exit launched, the mask read right after it and
        /// `leave_full_screen` called if it still says the full screen; at the second, the mask
        /// kept apart; at each, winit and the mask noted.
        fn turn(&mut self, made: &Made, handle: &WindowHandle<'_>, main: MainThreadMarker) {
            self.pass += 1;
            if self.pass == 1 {
                self.begun = Instant::now();
                made.appkit.toggleFullScreen(None);
                let mask_full = in_full_screen(&made.appkit);
                self.right_after = Some(mask_full);
                self.resent =
                    mask_full.then(|| (self.begun.elapsed(), leave_full_screen(handle, main)));
            }
            let mask_full = in_full_screen(&made.appkit);
            if self.pass == 2 {
                self.first_pass_after = Some(mask_full);
            }
            self.states.note(
                self.pass,
                self.begun.elapsed(),
                made.window.fullscreen().is_some(),
                mask_full,
            );
        }

        fn states(&self) -> &StatesSeen {
            &self.states
        }
    }

    impl ExitOfAppKit {
        /// The name of the part, for the faults and the notes.
        const PART: &str = "(c) the resending at the start of an exit of AppKit";

        /// The part before its first pass, the window in full screen.
        fn new() -> Self {
            ExitOfAppKit {
                pass: 0,
                begun: Instant::now(),
                states: StatesSeen::in_full_screen(),
                right_after: None,
                resent: None,
                first_pass_after: None,
            }
        }

        /// What AppKit did with the call of `leave_full_screen` right after the launch, for the
        /// note: nothing was sent (the mask already lost: the gap nil on this way), the window
        /// went back in, winit never said the window out, the « out » of winit came at or before
        /// the loss of the mask, or the sending was ignored.
        fn what_appkit_did(&self) -> &'static str {
            match self.right_after {
                None => "the exit never launched",
                Some(false) => "nothing sent: the mask already lost right after the launch",
                Some(true) if self.states.back_in.is_some() => "the window went back in",
                Some(true) if self.states.out.is_none() => "never out",
                Some(true) if self.states.out_after_the_mask().is_some() => {
                    "the « out » of winit came at or before the loss of the mask"
                }
                Some(true) => "the sending ignored",
            }
        }

        /// The notes of the part, each with its pass and its time since the exit launched: the
        /// reading right after the launch, and the time and the answer of the call; the mask at
        /// the first pass that follows; what AppKit did; each change of winit and of the mask
        /// until the stillness, the loss of the mask, the « out » of winit.
        fn note(&self, start: Start) {
            println!(
                "    note: {start:?}, {}: right after the launch, the mask says full screen {:?}, \
                 leave_full_screen called (time, answer) {:?}; the mask at the first pass after \
                 {:?}; {}; (pass, time, winit says full screen, the mask says it) {:?}; the mask \
                 lost at {:?}; the « out » of winit at {:?}",
                Self::PART,
                self.right_after,
                self.resent,
                self.first_pass_after,
                self.what_appkit_did(),
                self.states.changes,
                self.states.mask_lost,
                self.states.out,
            );
        }

        /// The faults of the part (`settled` as in [`KeptExit::faults`]): a return to the full
        /// screen, or the stop (h) (5); the window not out and still within
        /// [`FULL_SCREEN_SETTLE_LIMIT`]. A red here reads « possible, not proved on the way of the
        /// person », with the mask at the first pass after (presentation.md 16.17 (h) (9)).
        fn faults(&self, settled: bool) -> Vec<String> {
            let mut faults: Vec<String> = self.states.back_in_or_stop_fault().into_iter().collect();
            if !settled && self.states.back_in.is_none() {
                faults
                    .push("never out and still: the exit launched by toggleFullScreen".to_owned());
            }
            faults
        }
    }

    /// presentation.md 16.17 (f) 9, its part on the real AppKit: `leave_full_screen` never enters
    /// the full screen. Out of it, it answers `false`, and after [`FULL_SCREEN_STILL_TURNS`] turns
    /// neither the mask nor winit says the window in full screen; in it, it answers `true`, and
    /// the window leaves it (winit and the mask out within [`FULL_SCREEN_SETTLE_LIMIT`]). Each call
    /// inside the loop. The window taken out of the full screen whatever failed.
    fn leave_full_screen_never_enters(session: &mut Session) -> Ran {
        if !session.shown {
            return Ok(Outcome::Skipped(NEEDS_SHOWN));
        }
        let made = session.started(Start::Smaller)?;
        let handle = handle_of(&made.window)?;
        let out_of_it = session.leave_once(&handle);
        let waited = session.still_for(&made.appkit, FULL_SCREEN_STILL_TURNS);
        let entered = in_full_screen(&made.appkit) || made.window.fullscreen().is_some();
        let back = session.full_screen(&made, false);
        println!("    note: out of the full screen: {out_of_it:?}, entered {entered}");
        check(matches!(out_of_it, Ok(Ok(false))), || {
            format!("out of the full screen, {out_of_it:?} where false was due")
        })?;
        check(!entered, || {
            "leave_full_screen took the window into the full screen".to_owned()
        })?;
        waited?;
        back?;
        session.full_screen(&made, true)?;
        let in_it = session.leave_once(&handle);
        let left = session.until_within(
            "the exit by leave_full_screen",
            FULL_SCREEN_SETTLE_LIMIT,
            |_| made.window.fullscreen().is_none() && !in_full_screen(&made.appkit),
        );
        let back = session.full_screen(&made, false);
        println!("    note: in the full screen: {in_it:?}");
        check(matches!(in_it, Ok(Ok(true))), || {
            format!("in the full screen, {in_it:?} where true was due")
        })?;
        left?;
        back?;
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

    /// `--skip` leaves out the tests whose name holds its filter, in its two forms and given more
    /// than once, as the step `bridge-alloc` of `tools/check.sh` gives it, and keeps the others;
    /// without its filter, it is refused. Fails if a test named by a `--skip` is taken, or one
    /// named by none is left out.
    fn skip_leaves_out_the_names_it_filters() -> Ran {
        let test = |name: &'static str| main_thread_runner::Test {
            name,
            allocation: true,
            body: (),
        };
        let choice = chosen(
            &["--ignored", "--skip", "by_hand::", "--skip=slow_"],
            OWN_FLAGS,
        )
        .map_err(|refused| format!("`{refused}` refused"))?;
        check(!choice.takes(&test("table::by_hand::a_measure")), || {
            "a test named by `--skip <filter>` taken".to_owned()
        })?;
        check(!choice.takes(&test("slow_wait")), || {
            "a test named by `--skip=<filter>` taken".to_owned()
        })?;
        check(choice.takes(&test("table::kept")), || {
            "a test named by no `--skip` left out".to_owned()
        })?;
        check(chosen(&["--skip"], OWN_FLAGS).is_err(), || {
            "`--skip` without its filter taken".to_owned()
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
        if shown {
            print_run_head();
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

    /// The head of the notes of a run in shown windows, so that each journal of a pass says what
    /// ran (presentation.md 16.17 (n)): the commit of the tree of the crate and the count of the
    /// files changed in what the test is built from (the crate, its test dependency
    /// `t3dd_platform`, the manifest, the lock, the toolchain and the cargo configuration of the
    /// workspace: a fault posed by hand shows there), the machine (its model, its processor, the
    /// version of its system) and the command; each read from a program of the system, « unknown »
    /// where it gives nothing.
    fn print_run_head() {
        let tree = env!("CARGO_MANIFEST_DIR");
        let unknown = || "unknown".to_owned();
        let commit = output_of("git", &["-C", tree, "rev-parse", "HEAD"]).unwrap_or_else(unknown);
        let changed = output_of(
            "git",
            &[
                "-C",
                tree,
                "status",
                "--porcelain",
                "--",
                ".",
                "../t3dd_platform",
                "../../Cargo.toml",
                "../../Cargo.lock",
                "../../rust-toolchain.toml",
                "../../.cargo/config.toml",
            ],
        )
        .map_or_else(unknown, |changed| changed.lines().count().to_string());
        let machine = output_of(
            "sysctl",
            &[
                "-n",
                "hw.model",
                "machdep.cpu.brand_string",
                "kern.osproductversion",
            ],
        )
        .map_or_else(unknown, |machine| machine.replace('\n', ", "));
        let command = std::env::args().collect::<Vec<_>>().join(" ");
        println!(
            "=== run: commit {commit}, {changed} files changed; machine {machine}; command \
             {command}"
        );
    }

    /// What `program` run with `arguments` writes, trimmed, if it runs and succeeds.
    fn output_of(program: &str, arguments: &[&str]) -> Option<String> {
        let output = std::process::Command::new(program)
            .args(arguments)
            .output()
            .ok()?;
        output
            .status
            .success()
            .then(|| String::from_utf8_lossy(&output.stdout).trim().to_owned())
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
