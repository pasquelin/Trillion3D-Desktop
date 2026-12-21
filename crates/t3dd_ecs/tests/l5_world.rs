//! The tests of the lot L5 of `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md` (§14): the deferred changes, their order
//! and their application, in a graph and without one; the links, the operations in bulk, the
//! groups; the creation batches and the passage from one world to another; the resources, the
//! random draws, the events and the commands the systems send.

#[path = "common/machine.rs"]
mod machine;
#[path = "common/rows_rules.rs"]
mod rows_rules;

#[path = "common/game_settings.rs"]
mod game_settings;

#[path = "common/track.rs"]
#[expect(
    dead_code,
    reason = "the track of the tests is shared by every program of tests; these open steps at its next one and play none by hand"
)]
mod track;

#[path = "l5_world/support.rs"]
mod support;

#[path = "l5_world/script.rs"]
mod script;

#[path = "l5_world/apply.rs"]
mod apply;

#[path = "l5_world/graph.rs"]
mod graph;

#[path = "l5_world/failures.rs"]
mod failures;

#[path = "l5_world/batches.rs"]
mod batches;

#[path = "l5_world/batch.rs"]
mod batch;

#[path = "l5_world/bulk.rs"]
mod bulk;

#[path = "l5_world/links.rs"]
mod links;

#[path = "l5_world/hooks.rs"]
mod hooks;

#[path = "l5_world/extract.rs"]
mod extract;

#[path = "l5_world/resources.rs"]
mod resources;

#[path = "l5_world/commands.rs"]
mod commands;
