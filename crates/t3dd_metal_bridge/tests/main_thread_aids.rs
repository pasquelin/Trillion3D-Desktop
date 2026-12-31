//! What the test program of the surface and the one of the buttons of a window (`t3dd_platform`) share beyond the runner, written
//! once: the check of a fact of a test, the reading of the screens of the system, what a test says
//! where it sees none, and the program run again as a child. Included as a module by each, with
//! `#[macro_use]` (`autotests = false` keeps it from being a program of its own).

use std::ffi::OsString;
use std::process::{Child, ExitStatus, Stdio};
use std::time::{Duration, Instant};

use objc2_app_kit::NSScreen;
use t3dd_metal_bridge::MainThreadMarker;

/// What a test of a window says, skipped, where the system sees no screen, written once with the
/// aids of the tests of `t3dd_platform` and included by path: the step `bridge-alloc` builds these
/// programs without the debug assertions, where those aids do not exist.
#[path = "../../t3dd_platform/src/test_support/no_screen.rs"]
mod no_screen;

pub(crate) use no_screen::NO_SCREEN;

/// A failure of a test unless `$holds`, with the message the arguments of `format!` after it form,
/// formed only on the failure: `check!(holds, "…", …)?`.
macro_rules! check {
    ($holds:expr, $($what:tt)+) => {
        if $holds {
            Ok::<(), String>(())
        } else {
            Err(format!($($what)+))
        }
    };
}

/// Whether the system sees no screen (`NSScreen::screens`, safe, of `objc2-app-kit`).
pub(crate) fn sees_no_screen(main: MainThreadMarker) -> bool {
    NSScreen::screens(main).is_empty()
}

/// Fixed (format): the code `libtest-mimic` ends the process with on an argument it refuses (that
/// of `clap`).
const REFUSED_ARGUMENTS: i32 = 2;

/// This program run again as a child, under `--list` so that no test runs, with `arguments` and
/// the variables of the environment `variables` added, its output thrown away: a failure unless
/// the reading of the arguments refuses them and ends the child with the code of a refused
/// argument.
pub(crate) fn refused(arguments: &[&str], variables: &[(&str, &str)]) -> Result<(), String> {
    let status = rerun(
        ["--list"].iter().chain(arguments).map(OsString::from),
        variables,
        true,
    )?;
    check!(
        status.code() == Some(REFUSED_ARGUMENTS),
        "`{}`: the child ended with {status}, not with the code of a refused argument",
        arguments.join(" ")
    )
}

/// Fixed (format): the variable that tells a child of [`child`] what it does of the pipe on its
/// standard input, whose other end its parent holds: [`TESTED`] or [`WAITING`].
const LIFELINE: &str = "T3DD_TESTS_LIFELINE";
/// Fixed (format): the child runs its tests, and ends as soon as its parent ends.
const TESTED: &str = "tested";
/// Fixed (format): the child runs nothing and waits for the end of its parent.
const WAITING: &str = "waiting";
/// Fixed (format): the code a child ends with once its parent ended.
const ORPHANED: i32 = 3;
/// Fixed (test): the time a child has to end once its parent let it go, long beside the start of
/// a process on a loaded machine.
const ORPHAN_LIMIT: Duration = Duration::from_secs(30);
/// Fixed (test): the time between two looks at a child.
const ORPHAN_LOOK: Duration = Duration::from_millis(10);

/// This program run again, as a child, with `arguments` and the variables of the environment
/// `variables` added, its output on that of this process, or thrown away when `quiet`: how it
/// ended, or why it could not run. The child ends with this process, even killed: see
/// [`end_with_parent`].
pub(crate) fn rerun(
    arguments: impl IntoIterator<Item = OsString>,
    variables: &[(&str, &str)],
    quiet: bool,
) -> Result<ExitStatus, String> {
    let mut child = child(arguments, variables, quiet, TESTED)?;
    // Held until the child ended: `wait` would close it first, as if this process had ended.
    let lifeline = child.stdin.take();
    let status = child
        .wait()
        .map_err(|error| format!("the child is not waited for: {error}"));
    drop(lifeline);
    status
}

/// This program started as a child, its standard input a pipe this process holds the other end
/// of, told by [`LIFELINE`] to do `life`.
fn child(
    arguments: impl IntoIterator<Item = OsString>,
    variables: &[(&str, &str)],
    quiet: bool,
    life: &str,
) -> Result<Child, String> {
    let binary = std::env::current_exe()
        .map_err(|error| format!("the binary is not found to run it again: {error}"))?;
    let output = || {
        if quiet {
            Stdio::null()
        } else {
            Stdio::inherit()
        }
    };
    std::process::Command::new(binary)
        .args(arguments)
        .envs(variables.iter().copied())
        .env(LIFELINE, life)
        .stdin(Stdio::piped())
        .stdout(output())
        .stderr(output())
        .spawn()
        .map_err(|error| format!("the binary is not run again: {error}"))
}

/// In a child of [`rerun`], a thread that ends the process once its parent ended: the system
/// closes the parent's end of the pipe whatever ended it, a signal sent to it alone included, and
/// the reading of the standard input comes to its end. Nothing in a process started otherwise.
/// Called first by each program.
pub(crate) fn end_with_parent() {
    let Some(life) = std::env::var_os(LIFELINE) else {
        return;
    };
    let until_orphaned = || {
        // Nothing is ever written to the pipe: the reading ends with the parent, or fails.
        let _ = std::io::copy(&mut std::io::stdin(), &mut std::io::sink());
        std::process::exit(ORPHANED);
    };
    if life == WAITING {
        until_orphaned();
    }
    std::thread::spawn(until_orphaned);
}

/// A child ends once its parent let its end of the pipe go, as the system does for a parent
/// killed, and not before. Fault this test is made to see: a child that does not read the pipe.
pub(crate) fn a_child_ends_with_its_parent() -> Result<(), String> {
    let mut child = child([], &[], true, WAITING)?;
    let lifeline = child.stdin.take();
    let look = |child: &mut Child| {
        child
            .try_wait()
            .map_err(|error| format!("the child is not looked at: {error}"))
    };
    std::thread::sleep(ORPHAN_LOOK);
    let early = look(&mut child)?;
    drop(lifeline);
    let until = Instant::now() + ORPHAN_LIMIT;
    let mut ended = early;
    while ended.is_none() && Instant::now() < until {
        std::thread::sleep(ORPHAN_LOOK);
        ended = look(&mut child)?;
    }
    if ended.is_none() {
        // Never left behind by a test that fails.
        let _ = child.kill();
        let _ = child.wait();
    }
    check!(early.is_none(), "the child ended before its parent")?;
    check!(
        ended.and_then(|status| status.code()) == Some(ORPHANED),
        "the child outlives its parent: {ended:?}"
    )
}
