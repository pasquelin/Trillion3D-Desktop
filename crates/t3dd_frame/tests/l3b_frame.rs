//! The tests of the boundary in the step (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` §3.7, §3.15): one program,
//! whose cases share the scheduler and the conductor of the tests of the conductor, the worlds,
//! systems and tracks of the tests of the graph of a step, and the commands of the boundary of
//! `l3b_cases::tally`.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the scheduler, the conductor, the bound of time and the settings of the tests, not the probes of its test tracks"
)]
mod l2_common;
mod l3b_cases;
