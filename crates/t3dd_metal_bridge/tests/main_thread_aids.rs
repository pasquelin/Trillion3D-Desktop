//! What the two test programs of the bridge without the harness share beyond the runner, written
//! once: the check of a fact of a test, the reading of the screens of the system, and what a test
//! says where it sees none. Included as a module by each, with `#[macro_use]` (`autotests = false`
//! keeps it from being a program of its own).

use objc2_app_kit::NSScreen;
use t3dd_metal_bridge::MainThreadMarker;

/// What a test of a window says, skipped, where the system sees no screen, written once with the
/// aids of the tests of `t3dd_platform` and included by path: the step `bridge-alloc` builds these
/// programs without the debug assertions, where those aids do not exist.
#[path = "../../t3dd_platform/src/test_support/no_screen.rs"]
mod no_screen;

pub(crate) use no_screen::NO_SCREEN;

/// Whether the system sees no screen (`NSScreen::screens`, safe, of `objc2-app-kit`).
pub(crate) fn sees_no_screen(main: MainThreadMarker) -> bool {
    NSScreen::screens(main).is_empty()
}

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
