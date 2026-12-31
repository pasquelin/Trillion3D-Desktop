//! The tests of the lot L4 of `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/015-plan-de-tests-et-de-mesures.md` (§12): the versions and the marks of the
//! changes, the step and `written_in`, the structure log, the queries and their walks, the
//! groups, the rows changed, and the observers that change nothing.

#[path = "common/accesses.rs"]
mod accesses;
#[path = "common/machine.rs"]
mod machine;
#[path = "common/rows_rules.rs"]
mod rows_rules;

#[path = "common/track.rs"]
#[expect(
    dead_code,
    reason = "the track of the tests is shared by every program of tests; these open steps at its next one and play none by hand"
)]
mod track;

#[path = "l4_world/support.rs"]
mod support;

#[path = "l4_world/step.rs"]
mod step;

#[path = "l4_world/marks.rs"]
mod marks;

#[path = "l4_world/queries.rs"]
mod queries;

#[path = "l4_world/observers.rs"]
mod observers;
