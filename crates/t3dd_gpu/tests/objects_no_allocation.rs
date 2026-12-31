//! No allocation once warm (C-2): making resources in a block and of their own allocation, a
//! heap of its owner and a buffer placed in it, views of a texture and of a buffer, writing
//! cases of both tables, reading handles live, retiring and gone, taking slices of the upload
//! ring at their exact bytes and one it refuses, texels sent through the ring into a texture
//! (`upload_texels`), a region sealed that does not open yet,
//! writing a buffer of ranges, destroying everything, destructions refused, and releasing it at
//! the service point: a request at the head that waits, the heap (destroyed before the buffer
//! placed in it), the texture and the buffer (each destroyed before its view) parked out of
//! every queue and put back when what names them leaves, and, every other round, a critical
//! pressure that gives back the block a round emptied, which the next one opens again; a range
//! the region does not hold whole, sent in pieces, a range given back and written, a placement
//! in a block refused, a `retire` the realization refuses, and a service point that finds
//! another running, both set on the reference backend by its levers of the tests. None of
//! it allocates on any thread of the process. The counting allocator of t3dd_alloc sees every
//! allocation of the process; one test in this program, so that no other test allocates while
//! its window is open.

use std::process::ExitCode;

/// The `main` of the programs whose windows count every allocation, included by path: the standard
/// harness allocates on its own thread while a test runs.
#[path = "../../t3dd_base/tests/common/window_tests.rs"]
mod window_tests;

// The levers of the reference this program sets exist only with the debug assertions (the two
// barriers of the rule of the test aids): without them, as in a release build, it runs nothing.
#[cfg(debug_assertions)]
#[path = "objects_no_allocation/rounds.rs"]
mod rounds;

/// Runs the test of the program on the main thread, as the arguments choose it.
fn main() -> ExitCode {
    window_tests::run_window_tests(&[
        #[cfg(debug_assertions)]
        (
            "retire_without_allocation",
            rounds::retire_without_allocation,
        ),
    ])
}
