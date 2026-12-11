//! What the programs of tests of other crates share to run one test of a window on the loop of
//! winit, on the main thread, without the harness, and nothing the crate ships: under the two
//! barriers of the rule of the test aids (`docs/regles/07-conventions-rust.md`), and where winit
//! has a path (not under tvOS nor visionOS).
//!
//! A surface on a window wants the main thread, and the standard harness runs each test on a
//! thread of its own: such a program's `main` runs its one test on the main thread through the
//! runner of the programs without the harness (`tests/common/one_test_on_main.rs`), and the body
//! of that test hands the loop to [`run_window_test`] or to [`run_once_on_main`], which run the
//! test and say how it ended ([`outcome::Ran`]). The arguments are not read here: the option
//! `test-support` turns on no dependency (`docs/design/presentation.md` amendment 32).

use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::WindowId;

pub mod outcome;

use outcome::{Outcome, Ran};

/// The name of the variable of the environment that asks the tests that open a window, written
/// once for the name and the reason a test not asked gives.
macro_rules! window_loop_tests {
    () => {
        "T3DD_WINDOW_LOOP_TESTS"
    };
}

/// The variable of the environment that asks the tests that open a window: `1` runs them.
pub const WINDOW_LOOP_TESTS: &str = window_loop_tests!();

/// What a test that opens a window says when [`WINDOW_LOOP_TESTS`] does not ask it.
pub const WINDOW_LOOP_NOT_ASKED: &str = concat!(
    "it opens a window: set ",
    window_loop_tests!(),
    "=1 on a machine with a screen"
);

/// Whether [`WINDOW_LOOP_TESTS`] asks the tests that open a window.
pub fn window_loop_tests_asked() -> bool {
    std::env::var(WINDOW_LOOP_TESTS).as_deref() == Ok("1")
}

/// What a test of a window says on a machine where no loop of windows can be made.
const NO_LOOP: &str = "no loop of windows here";

/// A test of a window: what runs on the loop of events, and how it ended once the loop is over.
pub trait WindowTest: ApplicationHandler {
    /// How the test ended, read once the loop is over; `None` when the loop ended before the
    /// test. What the test still holds may be let go here, on the main thread.
    fn ran(&mut self) -> Option<Ran>;
}

/// What a test of a window says on a machine where no loop of windows can be made.
#[derive(Clone, Copy, Debug)]
pub enum WithoutLoop {
    /// It is skipped, and passes.
    Skips,
    /// It fails.
    Fails,
}

/// Runs `test` on the loop of events of the main thread; when `only_when_asked`, skipped unless
/// [`WINDOW_LOOP_TESTS`] asks it. `without_loop` says what a machine without a loop of windows
/// makes of it; the error of the system is written on the error output.
pub fn run_window_test(
    only_when_asked: bool,
    without_loop: WithoutLoop,
    test: &mut dyn WindowTest,
) -> Ran {
    if only_when_asked && !window_loop_tests_asked() {
        return Ok(Outcome::Skipped(WINDOW_LOOP_NOT_ASKED));
    }
    let event_loop = match EventLoop::new() {
        Ok(event_loop) => event_loop,
        Err(error) => {
            return match without_loop {
                WithoutLoop::Skips => {
                    eprintln!("{NO_LOOP}: {error}");
                    Ok(Outcome::Skipped(NO_LOOP))
                }
                WithoutLoop::Fails => Err(format!("an event loop: {error}")),
            };
        }
    };
    event_loop
        .run_app(&mut &mut *test)
        .map_err(|error| format!("the event loop: {error}"))?;
    test.ran()
        .unwrap_or_else(|| Err("the loop ended before the test".to_owned()))
}

/// The test of a window that runs once, at the first resumption of the loop, then ends the loop.
struct RunsOnce {
    /// The test.
    body: fn(&ActiveEventLoop) -> Ran,
    /// How it ended.
    ran: Option<Ran>,
}

impl ApplicationHandler for RunsOnce {
    fn resumed(&mut self, event_loop: &ActiveEventLoop) {
        if self.ran.is_none() {
            self.ran = Some((self.body)(event_loop));
            event_loop.exit();
        }
    }

    fn window_event(&mut self, _: &ActiveEventLoop, _: WindowId, _: WindowEvent) {}
}

impl WindowTest for RunsOnce {
    fn ran(&mut self) -> Option<Ran> {
        self.ran.take()
    }
}

/// Runs `body` once on the main thread at the first resumption of the loop, as
/// [`run_window_test`] runs a test, skipped on a machine without a loop of windows.
pub fn run_once_on_main(only_when_asked: bool, body: fn(&ActiveEventLoop) -> Ran) -> Ran {
    run_window_test(
        only_when_asked,
        WithoutLoop::Skips,
        &mut RunsOnce { body, ran: None },
    )
}
