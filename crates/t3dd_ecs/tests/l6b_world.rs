//! The tests of the lot L6b of `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md` (§14, `011-api-publique.md` precision 24 point 9): the
//! attributes of the components, the resources, the events and the systems; the classes of the
//! systems checked when they are built and over their graph; the systems of the authority left
//! out of a world whose authority is elsewhere; the filter of the entities predicted of a
//! resimulation; the families of a cadence and a budget, their gate and their passes.

#[path = "common/machine.rs"]
mod machine;

#[path = "common/page_rules.rs"]
mod page_rules;

#[path = "common/track.rs"]
#[expect(
    dead_code,
    reason = "the track of the tests is shared by every program of tests; these open steps at its next one and play none by hand"
)]
mod track;

#[path = "l6b_world/support.rs"]
mod support;

#[path = "common/runner.rs"]
mod runner;

#[path = "l6b_world/classes.rs"]
mod classes;

#[path = "l6b_world/family.rs"]
mod family;

#[path = "l6b_world/substeps.rs"]
mod substeps;

#[path = "l6b_world/authority.rs"]
mod authority;

#[path = "l6b_world/prediction.rs"]
mod prediction;
