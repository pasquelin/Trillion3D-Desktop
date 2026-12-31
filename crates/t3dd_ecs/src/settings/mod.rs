//! The settings of the world, each declared once with its default and its bounds, by the
//! derivation of `t3dd_settings` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md §9, `003-architecture-crates-identites-et-stockage.md` precision 25).
//!
//! One file per lot that declares
//! (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md
//! point 13): a declaration is born with its reader, and no file is shared between two lots.
//!
//! - `world`: the settings the merged code of the world reads (lot levee-ecs-a),
//!   `EcsSettings`;
//! - `spatial`: those of the placement and the hierarchy (lot ecs-L7);
//! - `commands`: those of the commands of the world (lot ecs-L8);
//! - `relation`: the rule of each type of link, inscribed only once its keys are declared (lot
//!   ecs-L8b, `relation_keys`, `RELATION_SETS`).
//!
//! The facade inscribes them (lot core-L7a).

use t3dd_settings::SettingSetDecl;

mod commands;
mod relation;
mod spatial;
mod world;

pub use relation::{
    EcsRelationSettings, RELATION_KEYS, RELATION_SETS, RelationKeyRefusal, relation_keys,
};
pub(crate) use relation::{RelationRules, RelationSlots};

pub use spatial::EcsSpatialSettings;
pub use world::{
    DEFAULT_TRACKING, EcsApplySettings, EcsArchetypeSettings, EcsAuthoritySettings,
    EcsChangeSettings, EcsChunkSettings, EcsDeferredSettings, EcsEntitySettings, EcsEventsSettings,
    EcsLogSettings, EcsSettings, REFERENCE_DEPTH,
};

#[cfg(test)]
pub(crate) use world::{CACHED_TYPES_MOST, REFERENCE_DEPTH_MOST};

/// The sets of the domain `ecs` a host inscribes, the one list the facade and the editor read
/// (DEC-265): the world's (`EcsSettings::SETS`, in the order of its fields), then the
/// placement's, which every world reads (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 46 point 2), then, with
/// the option `rollback`, the going back's (`020-decoupage-en-lots.md` precision 75 point 6).
pub fn inscribed_sets() -> impl Iterator<Item = &'static SettingSetDecl> {
    let sets = EcsSettings::SETS
        .iter()
        .copied()
        .chain([EcsSpatialSettings::DECL]);
    #[cfg(feature = "rollback")]
    let sets = sets.chain([crate::rollback::EcsRollbackSettings::DECL]);
    sets
}
pub(crate) use world::{CACHED_TYPES_SETTING, JUDGED_ROOM_SETTING};
