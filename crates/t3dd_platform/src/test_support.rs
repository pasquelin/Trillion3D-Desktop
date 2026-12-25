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
//! `test-support` turns on no dependency (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/001-mires-sommaire-et-validation.md`).

use winit::application::ApplicationHandler;
use winit::event::WindowEvent;
use winit::event_loop::{ActiveEventLoop, EventLoop};
use winit::window::WindowId;

mod no_screen;
/// How a test ended, written once in the foundation, beside the runner of the programs without the
/// standard harness, included by path: the option `test-support` turns nothing on.
#[path = "../../t3dd_base/tests/common/outcome.rs"]
pub mod outcome;

use no_screen::NO_SCREEN;
use outcome::Ran;

/// The name of the variable of the environment that asks the tests that open a window (`1` runs
/// them), written once for its reading and the reason a test not asked gives.
macro_rules! window_loop_tests {
    () => {
        "T3DD_WINDOW_LOOP_TESTS"
    };
}

/// What a test that opens a window says when the variable `T3DD_WINDOW_LOOP_TESTS` does not ask
/// it.
pub const WINDOW_LOOP_NOT_ASKED: &str = concat!(
    "it opens a window: set ",
    window_loop_tests!(),
    "=1 on a machine with a screen"
);

/// Whether the variable `T3DD_WINDOW_LOOP_TESTS` asks the tests that open a window.
pub fn window_loop_tests_asked() -> bool {
    std::env::var(window_loop_tests!()).as_deref() == Ok("1")
}

/// Fixed (test): the longest time of a test whose menu of the system holds the main thread: far above
/// the few seconds such a test takes.
const HELD_MAIN_THREAD_MAX: core::time::Duration = core::time::Duration::from_secs(90);

/// Ends the process, its test failed and the reason written, when it still runs after 90 seconds: a
/// menu of the system nothing closes holds the main thread for ever, and the test with it.
pub fn end_if_main_thread_stays_held(test: &'static str) {
    std::thread::spawn(move || {
        std::thread::sleep(HELD_MAIN_THREAD_MAX);
        eprintln!(
            "{test}: failed, not over after {HELD_MAIN_THREAD_MAX:?}: a menu nothing closed holds the main thread"
        );
        std::process::exit(1);
    });
}

/// Whether the system sees no screen, read from the loop of events: a test of a window is then
/// skipped, with the reason that says it.
pub fn skipped_without_screen(event_loop: &ActiveEventLoop) -> Option<&'static str> {
    event_loop
        .available_monitors()
        .next()
        .is_none()
        .then_some(NO_SCREEN)
}

/// The reason a test of a window skipped on a machine where no loop of windows can be made gives.
const NO_LOOP: &str = "no loop of windows here";

/// A test of a window: what runs on the loop of events, and how it ended once the loop is over.
pub trait WindowTest: ApplicationHandler {
    /// How the test ended, read once the loop is over; `None` when the loop ended before the
    /// test. What the test still holds may be let go here, on the main thread.
    fn ran(&mut self) -> Option<Ran>;
}

/// What a machine where no loop of windows can be made makes of a test of a window: the test is
/// skipped, or it fails.
#[derive(Clone, Copy, Debug)]
pub enum WithoutLoop {
    /// It is skipped, and passes.
    Skips,
    /// It fails.
    Fails,
}

/// Runs `test` on the loop of events of the main thread; when `only_when_asked`, skipped unless
/// the variable `T3DD_WINDOW_LOOP_TESTS` asks it ([`window_loop_tests_asked`]). `without_loop`
/// says what a machine without a loop of windows makes of it; the error of the system is written
/// on the error output.
pub fn run_window_test(
    only_when_asked: bool,
    without_loop: WithoutLoop,
    test: &mut dyn WindowTest,
) -> Ran {
    if only_when_asked && !window_loop_tests_asked() {
        return Ok(Some(WINDOW_LOOP_NOT_ASKED));
    }
    let event_loop = match EventLoop::new() {
        Ok(event_loop) => event_loop,
        Err(error) => {
            return match without_loop {
                WithoutLoop::Skips => {
                    eprintln!("{NO_LOOP}: {error}");
                    Ok(Some(NO_LOOP))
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
