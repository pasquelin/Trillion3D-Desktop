//! The pause, the steps and the resume of a track alone
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` and
//! `002-architecture-conducteur-et-lots.md` and `006-multijoueur-par-defaut.md`, `003-graphe-d-un-pas.md` A14.121 to 127,
//! A17.149 to 156): one program, whose cases share the scheduler and
//! the conductor of the tests of the conductor, the tracks of the tests of the graph of a step, and
//! the commands of the boundary of `l3b_cases::tally`.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the scheduler, the conductor and the bound of time, not the probes of its test tracks"
)]
mod l2_common;
mod l6b_cases;
