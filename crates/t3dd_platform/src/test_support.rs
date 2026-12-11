//! What the programs of tests of other crates share to run one test of a window on the loop of
//! winit, on the main thread, without the harness, and nothing the crate ships: under the two
//! barriers of the rule of the test aids (`docs/regles/07-conventions-rust.md`), and where winit
//! has a path (not under tvOS nor visionOS).
//!
//! A surface on a window wants the main thread, and the standard harness runs each test on a
//! thread of its own: such a program's `main` reads its arguments with `libtest-mimic`, runs its
//! one test on the main thread, and the body of that test hands the loop to [`run_window_test`]
//! or to [`run_once_on_main`], which run the test and say how it ended ([`WindowTestRun`]);
//! [`check`] turns a fact of such a test into its failure. The arguments are not read here: the
//! option `test-support` turns on no dependency (`docs/design/presentation.md` amendment 32).

use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::WindowId;

/// How a test of a window ended, when it did not fail.
pub enum WindowTestOutcome {
    /// Passed; what it says beside `ok`, if anything.
    Passed(Option<String>),
    /// Skipped, with its reason.
    Skipped(&'static str),
}

/// How a test of a window ended: its outcome, or the message of its failure.
pub type WindowTestResult = Result<WindowTestOutcome, String>;

/// A test of a window: what runs on the loop of events, and how it ended once the loop is over.
pub trait WindowTest: ApplicationHandler {
    /// How the test ended, read once the loop is over; `None` when the loop ended before the
    /// test. What the test still holds may be let go here, on the main thread.
    fn ran(&mut self) -> Option<WindowTestResult>;
}

/// What a test of a window says on a machine where no loop of windows can be made.
#[derive(Clone, Copy, Debug)]
pub enum WithoutLoop {
    /// It is skipped, and passes.
    Skips,
    /// It fails.
    Fails,
}

/// How a run of a test of a window ended: passed (`None`), skipped with its reason, or the message
/// of its failure.
pub type WindowTestRun = Result<Option<String>, String>;

/// Runs `test` on the loop of events of the main thread. `asked_by`, when given, names the
/// variable of the environment that must be `1` for the test to run, skipped otherwise;
/// `without_loop` says what a machine without a loop of windows makes of it. The note of a test
/// passed is printed.
pub fn run_window_test(
    asked_by: Option<&str>,
    without_loop: WithoutLoop,
    test: &mut dyn WindowTest,
) -> WindowTestRun {
    if let Some(asked_by) = asked_by
        && std::env::var(asked_by).as_deref() != Ok("1")
    {
        return Ok(Some(format!("it opens a window; {asked_by}=1 asks it")));
    }
    let event_loop = match EventLoop::new() {
        Ok(event_loop) => event_loop,
        Err(error) => {
            return match without_loop {
                WithoutLoop::Skips => Ok(Some(format!("no loop of windows here ({error})"))),
                WithoutLoop::Fails => Err(format!("an event loop: {error}")),
            };
        }
    };
    event_loop
        .run_app(&mut &mut *test)
        .map_err(|error| format!("the event loop: {error}"))?;
    match test.ran() {
        Some(Ok(WindowTestOutcome::Passed(said))) => {
            if let Some(said) = said {
                println!("{said}");
            }
            Ok(None)
        }
        Some(Ok(WindowTestOutcome::Skipped(reason))) => Ok(Some(reason.to_owned())),
        Some(Err(error)) => Err(error),
        None => Err("the loop ended before the test".to_owned()),
    }
}

/// `Ok` when `holds`, else the failure `what`.
pub fn check(holds: bool, what: &str) -> Result<(), String> {
    if holds { Ok(()) } else { Err(what.to_owned()) }
}

/// The test of a window that runs once, at the first resumption of the loop, then ends the loop.
struct RunsOnce {
    /// The test.
    body: fn(&ActiveEventLoop) -> WindowTestResult,
    /// How it ended.
    ran: Option<WindowTestResult>,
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
    fn ran(&mut self) -> Option<WindowTestResult> {
        self.ran.take()
    }
}

/// Runs `body` once on the main thread at the first resumption of the loop, as
/// [`run_window_test`] runs a test, skipped on a machine without a loop of windows.
pub fn run_once_on_main(
    asked_by: Option<&str>,
    body: fn(&ActiveEventLoop) -> WindowTestResult,
) -> WindowTestRun {
    run_window_test(
        asked_by,
        WithoutLoop::Skips,
        &mut RunsOnce { body, ran: None },
    )
}
