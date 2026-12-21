//! The tests of lot frame-L3, the graph of a step and the lot of service
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` §3.7, §3.8, §3.15, §3.16 point 9, §3.17 point 5, §12): one
//! program, whose cases share the scheduler and the conductor of the tests of frame-L2 and the
//! worlds, systems and tracks of `l3_cases::trial`.

#[expect(
    dead_code,
    reason = "the helpers of frame-L2's tests, shared whole: this program uses the scheduler, the conductor, the bound of time and the settings of the tests, not the probes of its test tracks"
)]
mod l2_common;
mod l3_cases;
