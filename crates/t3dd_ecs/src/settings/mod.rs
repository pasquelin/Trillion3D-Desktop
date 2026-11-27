//! The settings of the world, each declared once with its default and its bounds, by the
//! derivation of `t3dd_settings` (docs/design/ecs.md §9, amendment 25).
//!
//! One file per lot that declares (docs/design/reglages.md amendment 19 point 13): a
//! declaration is born with its reader, and no file is shared between two lots.
//!
//! - `world`: the settings the merged code of the world reads (lot levee-ecs-a),
//!   `EcsSettings`;
//! - `spatial`: those of the placement and the hierarchy (lot ecs-L7);
//! - `commands`: those of the commands of the world (lot ecs-L8), which inscribes them all.

mod commands;
mod spatial;
mod world;

pub use crate::registry::rules::{RuleField, RuleFields, RulesApplied};
pub use world::{
    EcsApplySettings, EcsArchetypeSettings, EcsAuthoritySettings, EcsChunkSettings,
    EcsDeferredSettings, EcsEntitySettings, EcsEventsSettings, EcsLogSettings, EcsSettings,
    LOG_BYTES_LEAST, LOG_BYTES_MOST, REFERENCE_DEPTH, REFERENCE_DEPTH_DEFAULT,
    REFERENCE_DEPTH_LEAST, REFERENCE_DEPTH_MOST,
};
