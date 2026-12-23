//! The tests of lot frame-L2, the conductor (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` §3.5, §3.6, §3.8, §3.15,
//! §3.16, §3.17 point 9, amendment 7, §12): one program, whose cases share the scheduler, the
//! conductor and the test tracks and stages of `l2_common`.

mod l2_cases;
#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses all of them but those of the trim of a track, which the programs of the trim use"
)]
mod l2_common;
