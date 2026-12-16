//! The settings of the world, each declared once with its default and its bounds, by the
//! derivation of `t3dd_settings` (docs/design/ecs.md §9, amendment 25).
//!
//! One file per lot that declares (docs/design/reglages.md amendment 19 point 13): a
//! declaration is born with its reader, and no file is shared between two lots.
//!
//! - `world`: the settings the merged code of the world reads (lot levee-ecs-a),
//!   `EcsSettings`;
//! - `spatial`: those of the placement and the hierarchy (lot ecs-L7);
//! - `commands`: those of the commands of the world (lot ecs-L8);
//! - `relation`: the rule of each type of link, inscribed only with its keys (lot ecs-L8b,
//!   `declare_relation_settings`).
//!
//! The facade inscribes them (lot core-L7a).

use t3dd_settings::SettingSetDecl;

mod commands;
mod relation;
mod spatial;
mod world;

pub(crate) use relation::RelationRules;
pub use relation::{
    EcsRelationSettings, RELATION_KEYS, RELATION_SETS, RelationKeyRefusal, RelationSettingsRefusal,
    declare_relation_settings, relation_keys,
};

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
/// placement's, which every world reads (docs/design/ecs.md amendment 46 point 2).
pub fn inscribed_sets() -> impl Iterator<Item = &'static SettingSetDecl> {
    EcsSettings::SETS
        .iter()
        .copied()
        .chain([EcsSpatialSettings::DECL])
}
pub(crate) use world::{CACHED_TYPES_SETTING, JUDGED_ROOM_SETTING};
