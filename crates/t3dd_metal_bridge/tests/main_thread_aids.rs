//! What the two test programs of the bridge without the harness share beyond the runner, written
//! once: the check of a fact of a test, the reading of the screens of the system, what a test says
//! where it sees none, and the program run again as a child. Included as a module by each, with
//! `#[macro_use]` (`autotests = false` keeps it from being a program of its own).

use std::ffi::OsString;
use std::process::{ExitStatus, Stdio};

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

/// This program run again, as a child, with `arguments` and the variables of the environment
/// `variables` added, its output on that of this process, or thrown away when `quiet`: how it
/// ended, or why it could not run.
pub(crate) fn rerun(
    arguments: impl IntoIterator<Item = OsString>,
    variables: &[(&str, &str)],
    quiet: bool,
) -> Result<ExitStatus, String> {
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
        .stdout(output())
        .stderr(output())
        .status()
        .map_err(|error| format!("the binary is not run again: {error}"))
}
