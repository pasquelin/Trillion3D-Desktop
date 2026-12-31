//! Whether the tests that open a window are asked, written once: included by path by the tests of the
//! crates under this one, as `no_screen.rs`.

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
