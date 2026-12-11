//! The own flags of the program of the tests of the buttons of a window, written once: included as
//! a module by that program (`window_buttons.rs`) and by path by the tests of the reading of the
//! arguments of the runner (`t3dd_platform/tests/main_thread_arguments.rs`).

/// The own flags of the program: `--shown`, then the two defaults of the system that simulate a
/// language written from right to left, each followed by its value, left to AppKit.
pub(crate) const OWN_FLAGS: [&str; 3] = [
    "--shown",
    "-AppleTextDirection",
    "-NSForceRightToLeftWritingDirection",
];
