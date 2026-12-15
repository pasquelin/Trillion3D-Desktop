//! The commands of the world (docs/design/ecs.md §9, §3.16): the domains `entity`,
//! `component` and `world` of the foundation, declared once (`SET`) for the terminal, MCP and
//! UTCP. A write takes the world at node 1 of the boundary; a read takes the cells the world
//! shares with the share of its storage, so that the reads of node 2 run several at once.
//!
//! - `reach`: how a command reaches the world, and the references of its arguments;
//! - `forms`: the arguments and the results;
//! - `reads`: what the commands read of the cells of the world;
//! - `observe`: the bodies of the reads and the plans of the writes;
//! - `write`: the bodies of the writes;
//! - `play`: the world a game action writes, which refuses in a world in `remote` the value
//!   of an entity of another machine;
//! - `declared`: the declarations.

mod declared;
mod forms;
mod observe;
mod play;
mod reach;
mod reads;
mod write;

pub use declared::SET;
/// The marker of each command of the world: its name (`NAME`) and its reference (`REF`).
pub use declared::{
    ComponentDescribeCommand, ComponentDisableCommand, ComponentEnableCommand,
    ComponentListCommand, EntityDestroyCommand, EntityListCommand, EntityRelationAddCommand,
    EntityRelationListCommand, EntityRelationRemoveCommand, EntitySearchCommand,
    EntitySetParentCommand, WorldArchetypeListCommand, WorldChangeListCommand,
    WorldGetFingerprintCommand, WorldHierarchyStatusCommand, WorldRandomSetCommand,
    WorldResourceListCommand, WorldTypesReloadCommand,
};
pub use forms::{
    ArchetypeListArgs, ArchetypeListResult, ArchetypeRow, ChangeCursor, ChangeListArgs,
    ChangeListResult, ChangeRow, ComponentDescribeArgs, ComponentDescribeResult, ComponentListArgs,
    ComponentListResult, ComponentRow, EntityDestroyArgs, EntityDestroyResult, EntityListArgs,
    EntityListResult, EntitySearchArgs, EntitySearchResult, FieldRow, FingerprintArgs,
    FingerprintResult, FingerprintRow, RandomSetArgs, RandomSetResult, RelationArgs,
    RelationListArgs, RelationListResult, RelationResult, RelationRow, ResourceListArgs,
    ResourceListResult, ResourceRow, SetParentArgs, SetParentResult, SwitchArgs, SwitchResult,
    TypesReloadResult,
};
pub use play::PlayWorld;
