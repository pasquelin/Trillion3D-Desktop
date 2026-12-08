//! The tests of lot frame-L2, the conductor (`docs/design/frame.md` §3.5, §3.6, §3.8, §3.15,
//! §3.16, §3.17 point 9, amendment 7, §12): one program, whose cases share the scheduler, the
//! conductor and the test tracks and stages of `l2_common`.

mod l2_cases;
#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program does not read the settings service of its main track at home"
)]
mod l2_common;
