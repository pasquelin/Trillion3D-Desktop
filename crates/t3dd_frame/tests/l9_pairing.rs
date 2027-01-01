//! The paired tracks of the option `paired-tracks`, and, with the option `rollback` too, the
//! tracks that go back
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/006-multijoueur-par-defaut.md` §3.15 and
//! `011-plan-de-tests-et-mesures.md`): one program, whose cases share the scheduler and the
//! conductor of the tests of the conductor, and the bench of the tests of control.
#![cfg(feature = "paired-tracks")]

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the scheduler, the conductor and the bound of time, not the probes of its test tracks"
)]
mod l2_common;
mod l9_cases;
