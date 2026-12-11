//! The link `holds` the tests of the worlds of L3 and L4 declare, each in its own module: a
//! source holds many targets, unordered, and a target destroyed leaves its sources. Written once.

use t3dd_ecs::{OnTargetDestroyed, RelationDecl, RelationTargets};

/// The relation of the link `holds`.
pub const HOLDS_RELATION: RelationDecl = RelationDecl {
    targets: RelationTargets::Many,
    on_target_destroyed: OnTargetDestroyed::Remove,
    ordered: false,
};
