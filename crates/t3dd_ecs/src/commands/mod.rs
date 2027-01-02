//! The commands of the world (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md §9, §3.16): the domains `entity`,
//! `component` and `world` of the foundation, declared once (`SET`) for the terminal, MCP and
//! UTCP. A write takes the world at node 1 of the boundary; a read takes the cells the world
//! shares with the share of its storage, so that the reads of node 2 run several at once.
//!
//! - `reach`: how a command reaches the world, and the references of its arguments;
//! - `forms`: the arguments and the results;
//! - `reads`: what the commands read of the cells of the world;
//! - `observe`: the bodies of the reads and the plans of the writes;
//! - `write`: the bodies of the writes;
//! - `values`: the reads and the writes of a value whose type the call names, their plans;
//! - `moving`: `entity.move`, between the worlds of two tracks;
//! - `play`: the world a game action writes, which refuses in a world in `remote` the value
//!   of an entity of another machine;
//! - `declared`: the declarations.

mod declared;
mod forms;
mod moving;
mod observe;
mod play;
mod reach;
mod reads;
mod values;
mod way_back;
mod write;

/// The set of the commands of the world (`SET`), and the marker of each: its name (`NAME`) and
/// its reference (`REF`).
pub use declared::*;
pub use forms::{
    ArchetypeListArgs, ArchetypeListResult, ArchetypeRow, ChangeCursor, ChangeListArgs,
    ChangeListResult, ChangeRow, ComponentAddArgs, ComponentAddResult, ComponentDescribeArgs,
    ComponentDescribeResult, ComponentGetArgs, ComponentGiven, ComponentListArgs,
    ComponentListResult, ComponentRemoveArgs, ComponentRemoveResult, ComponentRow,
    ComponentSetArgs, ComponentValueRow, EntityCreateArgs, EntityCreateResult, EntityDestroyArgs,
    EntityDestroyResult, EntityGetArgs, EntityGetResult, EntityListArgs, EntityListResult,
    EntityMoveArgs, EntityMoveResult, EntitySearchArgs, EntitySearchResult, EventAddArgs,
    EventKept, EventListArgs, EventListResult, EventReadArgs, EventReadResult, EventReaderRow,
    EventRow, FieldRow, FingerprintArgs, FingerprintResult, FingerprintRow, RandomSetArgs,
    RandomSetResult, RelationAddArgs, RelationArgs, RelationListArgs, RelationListResult,
    RelationResult, RelationRow, ResourceGetArgs, ResourceListArgs, ResourceListResult,
    ResourceRow, ResourceSetArgs, SetParentArgs, SetParentResult, SwitchArgs, SwitchResult,
    TypesReloadOutcomeRow, TypesReloadResult, ValueResult, ValueSetResult, VersionWindow,
    WorldStatusResult,
};
pub use play::PlayWorld;
/// How a command of another set of the world (the going back) reaches the cells of the world.
#[cfg(feature = "rollback")]
pub(crate) use reach::read_cells;

/// The sets of commands of the world a host inscribes, the one list a facade reads (DEC-265):
/// the world's (`SET`), then, with the option `rollback`, the going back's
/// (`rollback::commands::SET`, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md precision 75 point 7).
pub fn inscribed_sets() -> impl Iterator<Item = &'static t3dd_command::CommandSet> {
    let sets = [&SET].into_iter();
    #[cfg(feature = "rollback")]
    let sets = sets.chain([&crate::rollback::commands::SET]);
    sets
}
