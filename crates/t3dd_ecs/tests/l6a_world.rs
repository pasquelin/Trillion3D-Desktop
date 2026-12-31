//! The tests of the lot L6a of `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md` (§14, `006-systemes-ressources-et-couts.md` precision 24): the systems, their
//! parameters and their nodes; the derivations; the world prepared for the systems of a graph,
//! then bound; the systems run alone and on the workers of the scheduler; what a run dropped
//! leaves; the tracked writes compared by their bits; the queries by handle and of the keyed
//! types.

#[path = "common/machine.rs"]
mod machine;

#[path = "common/page_rules.rs"]
mod page_rules;
#[path = "common/rows_of.rs"]
mod rows_of;

#[path = "common/track.rs"]
#[expect(
    dead_code,
    reason = "the track of the tests is shared by every program of tests; these open steps at its next one and play none by hand"
)]
mod track;

#[path = "l6a_world/support.rs"]
mod support;

#[path = "common/runner.rs"]
mod runner;

#[path = "l6a_world/runner.rs"]
mod runner_l6a;

#[path = "l6a_world/params.rs"]
mod params;

#[path = "l6a_world/bits.rs"]
mod bits;

#[path = "l6a_world/handles.rs"]
mod handles;

#[path = "l6a_world/binding.rs"]
mod binding;

#[path = "l6a_world/graph.rs"]
mod graph;

#[path = "l6a_world/alone.rs"]
mod alone;

#[path = "l6a_world/rewind.rs"]
mod rewind;

#[path = "l6a_world/macros.rs"]
mod macros;
