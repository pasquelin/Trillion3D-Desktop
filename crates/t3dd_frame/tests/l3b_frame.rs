//! The tests of lot frame-L3b, the boundary in the step (`docs/design/frame.md` §3.7, §3.15,
//! amendment 12 points 55 to 59, 71, amendment 13 point 81): one program, whose cases share the
//! scheduler and the conductor of the tests of frame-L2, the worlds, systems and tracks of the
//! tests of frame-L3, and the commands of the boundary of `l3b_cases::tally`.

#[expect(
    dead_code,
    reason = "the helpers of frame-L2's tests, shared whole: this program uses the scheduler, the conductor, the bound of time and the settings of the tests, not the probes of its test tracks"
)]
mod l2_common;
mod l3b_cases;
