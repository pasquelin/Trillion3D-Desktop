//! The tests of the lot L7 of `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md` (§3.12, §3.18, §12, §14): the placement
//! and the hierarchy; the table of the hierarchy and its keeper; the propagation by dirty
//! trees and by levels, to the bit; the shear; the exactness at 2⁴²; the jump; the settings
//! `ecs.spatial.*` and their reader.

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

#[path = "common/runner.rs"]
#[expect(
    dead_code,
    reason = "the bench of a step is shared by the tests of the lots L6a, L6b and L7; these use only `Runner`, `Machine` and `Shape`"
)]
mod runner;

#[path = "l7_spatial/shared.rs"]
mod shared;

#[path = "l7_spatial/support.rs"]
mod support;

#[path = "l7_spatial/hierarchy.rs"]
mod hierarchy;

#[path = "l7_spatial/propagation.rs"]
mod propagation;

#[path = "l7_spatial/jump.rs"]
mod jump;

#[path = "l7_spatial/settings.rs"]
mod settings;

#[path = "l7_spatial/deferred.rs"]
mod deferred;
