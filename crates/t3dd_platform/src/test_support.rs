//! What the programs of tests of other crates share to run one test of a window on the loop of
//! winit, on the main thread, without the harness, and nothing the crate ships: under the two
//! barriers of the rule of the test aids (`docs/regles/07-conventions-rust.md`), and where winit
//! has a path (not under tvOS nor visionOS).
//!
//! A surface on a window wants the main thread, and the standard harness runs each test on a
//! thread of its own: such a program's `main` hands the main thread to [`run_window_test`] or to
//! [`run_once_on_main`], which say the name and the result of the test, then the counts passed
//! and skipped, and give the code of the process; [`check`] turns a fact of such a test into its
//! failure.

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

/// Runs the test `name` on the loop of events of the main thread; the code of the process.
/// `--list` names the test; `asked_by`, when given, names the variable of the environment that
/// must be `1` for the test to run, skipped otherwise, as it is on a machine without a loop of
/// windows.
pub fn run_window_test(name: &str, asked_by: Option<&str>, test: &mut dyn WindowTest) -> i32 {
    if std::env::args().any(|argument| argument == "--list") {
        println!("{name}: test");
        return 0;
    }
    if let Some(asked_by) = asked_by
        && std::env::var(asked_by).as_deref() != Ok("1")
    {
        println!("test {name} ... skipped: it opens a window; {asked_by}=1 asks it");
        println!("test result: ok. 0 passed; 1 skipped");
        return 0;
    }
    let event_loop = match EventLoop::new() {
        Ok(event_loop) => event_loop,
        Err(error) => {
            println!("test {name} ... skipped: no loop of windows here ({error})");
            return 0;
        }
    };
    if let Err(error) = event_loop.run_app(&mut &mut *test) {
        eprintln!("test {name} ... FAILED: the event loop: {error}");
        return 1;
    }
    match test.ran() {
        Some(Ok(WindowTestOutcome::Passed(said))) => {
            match said {
                Some(said) => println!("test {name} ... ok ({said})"),
                None => println!("test {name} ... ok"),
            }
            println!("test result: ok. 1 passed; 0 skipped");
            0
        }
        Some(Ok(WindowTestOutcome::Skipped(reason))) => {
            println!("test {name} ... skipped: {reason}");
            println!("test result: ok. 0 passed; 1 skipped");
            0
        }
        Some(Err(error)) => {
            eprintln!("test {name} ... FAILED: {error}");
            1
        }
        None => {
            eprintln!("test {name} ... FAILED: the loop ended before the test");
            1
        }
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

/// Runs the test `name`, `body`, once on the main thread at the first resumption of the loop, as
/// [`run_window_test`] runs a test; the code of the process.
pub fn run_once_on_main(
    name: &str,
    asked_by: Option<&str>,
    body: fn(&ActiveEventLoop) -> WindowTestResult,
) -> i32 {
    run_window_test(name, asked_by, &mut RunsOnce { body, ran: None })
}
