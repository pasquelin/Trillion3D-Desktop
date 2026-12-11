//! What the programs of tests of other crates share to run one test of a window on the loop of
//! winit, on the main thread, without the harness, and nothing the crate ships: under the two
//! barriers of the rule of the test aids (`docs/regles/07-conventions-rust.md`), and where winit
//! has a path (not under tvOS nor visionOS).
//!
//! A surface on a window wants the main thread, and the standard harness runs each test on a
//! thread of its own: such a program's `main` hands the main thread to [`run_window_test`] or to
//! [`run_once_on_main`], which take the arguments of the standard harness, say the name and the
//! result of the test, then the counts passed and skipped, and give the code of the process;
//! [`check`] turns a fact of such a test into its failure.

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

/// The options of the standard harness whose value is the next argument: that value is passed
/// over. Any other option, and any `option=value`, is let be.
const WITH_A_VALUE: [&str; 6] = [
    "--test-threads",
    "--color",
    "--format",
    "--logfile",
    "--shuffle-seed",
    "-Z",
];

/// Whether the arguments of the process choose the test `name`, and whether they ask its listing,
/// as the standard harness reads them: the filters of names, the test chosen when one of them
/// names it (or when none is given), those `--skip` leaves out (`--exact` taken), and the test is
/// not ignored, so none under `--ignored` alone. The options not read here are let be, with the
/// value of those of [`WITH_A_VALUE`].
fn chosen(name: &str) -> (bool, bool) {
    let (mut ignored, mut include, mut exact, mut list) = (false, false, false, false);
    let mut filters = Vec::new();
    let mut skips = Vec::new();
    let mut arguments = std::env::args().skip(1);
    while let Some(argument) = arguments.next() {
        if let Some(skipped) = argument.strip_prefix("--skip=") {
            skips.push(skipped.to_owned());
            continue;
        }
        match argument.as_str() {
            "--ignored" => ignored = true,
            "--include-ignored" => include = true,
            "--exact" => exact = true,
            "--list" => list = true,
            "--skip" => skips.extend(arguments.next()),
            other if WITH_A_VALUE.contains(&other) => {
                arguments.next();
            }
            other if other.starts_with('-') => {}
            _ => filters.push(argument),
        }
    }
    let matches = |filter: &str| {
        if exact {
            name == filter
        } else {
            name.contains(filter)
        }
    };
    let named = (filters.is_empty() || filters.iter().map(String::as_str).any(matches))
        && !skips.iter().map(String::as_str).any(matches);
    (named && (include || !ignored), list)
}

/// What a test of a window says on a machine where no loop of windows can be made.
#[derive(Clone, Copy, Debug)]
pub enum WithoutLoop {
    /// It is skipped, and passes.
    Skips,
    /// It fails.
    Fails,
}

/// Runs the test `name` on the loop of events of the main thread, if the arguments of the
/// process choose it as the standard harness would (filters, `--skip`, `--exact`, `--ignored`,
/// `--include-ignored`, `--list`); the code of the process. `asked_by`, when given, names the
/// variable of the environment that must be `1` for the test to run, skipped otherwise;
/// `without_loop` says what a machine without a loop of windows makes of it.
pub fn run_window_test(
    name: &str,
    asked_by: Option<&str>,
    without_loop: WithoutLoop,
    test: &mut dyn WindowTest,
) -> i32 {
    let (takes, list) = chosen(name);
    if list {
        if takes {
            println!("{name}: test");
        }
        return 0;
    }
    if !takes {
        println!("test result: ok. 0 passed; 0 skipped");
        return 0;
    }
    if let Some(asked_by) = asked_by
        && std::env::var(asked_by).as_deref() != Ok("1")
    {
        return skipped(
            name,
            &format_args!("it opens a window; {asked_by}=1 asks it"),
        );
    }
    let event_loop = match EventLoop::new() {
        Ok(event_loop) => event_loop,
        Err(error) => {
            return match without_loop {
                WithoutLoop::Skips => {
                    skipped(name, &format_args!("no loop of windows here ({error})"))
                }
                WithoutLoop::Fails => {
                    eprintln!("test {name} ... FAILED: an event loop: {error}");
                    1
                }
            };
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
        Some(Ok(WindowTestOutcome::Skipped(reason))) => skipped(name, &reason),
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

/// Says the test `name` skipped for `reason`, then the counts; the code of the process.
fn skipped(name: &str, reason: &dyn core::fmt::Display) -> i32 {
    println!("test {name} ... skipped: {reason}");
    println!("test result: ok. 0 passed; 1 skipped");
    0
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
/// [`run_window_test`] runs a test, skipped on a machine without a loop of windows; the code of
/// the process.
pub fn run_once_on_main(
    name: &str,
    asked_by: Option<&str>,
    body: fn(&ActiveEventLoop) -> WindowTestResult,
) -> i32 {
    run_window_test(
        name,
        asked_by,
        WithoutLoop::Skips,
        &mut RunsOnce { body, ran: None },
    )
}
