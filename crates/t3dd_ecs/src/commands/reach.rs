//! How a command of the world reaches it (docs/design/ecs.md §3.16): a read goes through the
//! cells the world shares with the share of its storage, so that the same code reads the world
//! at node 1 and the share at node 2, several reads at once; a write takes the world itself.
//! The references the arguments give (an entity, a type) are read here once, and every refusal
//! of the world is said with its own code.

use t3dd_base::{HasErrorCode, StableId, message};
use t3dd_command::grammar::cited_below;
use t3dd_command::{COMMAND_DESCRIBE, CommandError, WorldAccess, WorldRead, codes};

use super::{
    ComponentDescribeCommand, ComponentListCommand, EntityListCommand, EntityRelationListCommand,
    EntitySearchCommand,
};
use crate::entity::EntityHandle;
use crate::entity::world::{StorageShare, World, WorldCells};
use crate::registry::ComponentKey;
use crate::registry::error::{EcsError, RekeyRefusal};

/// The cells of the world a read reaches: those of the world itself, or of the share of its
/// storage a node of reads holds. `unavailable` when the call reads no world of this crate.
pub(crate) fn read_cells(world: Option<&dyn WorldRead>) -> Result<&WorldCells, CommandError> {
    let any = world.ok_or_else(no_world)?.as_any();
    if let Some(world) = any.downcast_ref::<World>() {
        // The bytes of the lists of the applications, counted again if a plan ended since.
        world.note_apply_held_if_stale();
        return Ok(&world.cells);
    }
    any.downcast_ref::<StorageShare>()
        .map(|share| &*share.cells)
        .ok_or_else(no_world)
}

/// The world a write reaches.
pub(crate) fn write_world(world: &mut dyn WorldAccess) -> Result<&mut World, CommandError> {
    world
        .as_any_mut()
        .downcast_mut::<World>()
        .ok_or_else(no_world)
}

/// The refusal of a call whose track lends no world of this crate.
fn no_world() -> CommandError {
    CommandError::new(
        codes::UNAVAILABLE,
        message!("this command reads the world of a track; call it on a track that has one"; hint_command = cited_below::FRAME_TRACK_LIST),
    )
}

/// A refusal of the world, said with its own code: a handle that names nothing any more is a
/// stale reference, never another entity.
pub(crate) fn refused(error: EcsError) -> CommandError {
    match error {
        EcsError::Stale | EcsError::Reserved => stale(),
        EcsError::UnknownType => CommandError::new(
            error.code(),
            message!("no type of this world has this name"; hint_command = ComponentListCommand::NAME),
        ),
        EcsError::NoComponent => CommandError::new(
            error.code(),
            message!("the entity does not have this component"; hint_command = EntityListCommand::NAME),
        ),
        EcsError::NotToggle => CommandError::new(
            error.code(),
            message!("this type has no switch: declare it `toggle` to switch it"; hint_command = ComponentDescribeCommand::NAME),
        ),
        EcsError::NotRelation => CommandError::new(
            error.code(),
            message!("this type is not a link between entities"; hint_command = ComponentListCommand::NAME),
        ),
        EcsError::ParentRefused(_) => CommandError::new(
            error.code(),
            message!("this parent is refused: not live, the entity itself, one of its descendants, or a tree too deep; nothing changed"; hint_command = EntityRelationListCommand::NAME),
        ),
        EcsError::RekeyRefused { ty, reason } => rekey_refused(error.code(), ty, reason),
        EcsError::Busy => CommandError::new(
            codes::BUSY,
            message!("a part of the world is in use by a node of the step; call again at the next boundary"),
        )
        .worth_retrying(),
        other => CommandError::new(
            other.code(),
            message!("the world refused: {reason}", reason = other.to_string()),
        ),
    }
}

/// The refusal of new keys for the types of the world, the world as it was: why, in the words of
/// `RekeyRefusal::cause`, the type when one is named, what to do (`RekeyRefusal::remedy`), and a
/// registered command that shows what is in the way when one does.
fn rekey_refused(
    code: t3dd_base::ErrorCode,
    ty: Option<&'static str>,
    reason: RekeyRefusal,
) -> CommandError {
    let (cause, remedy) = (reason.cause(), reason.remedy());
    let message = match (reason, ty) {
        (RekeyRefusal::SharesAlive { shares }, _) => message!(
            "the types keep their keys, nothing changed: {shares} {cause}; {remedy}",
            shares = shares,
            cause = cause,
            remedy = remedy;
            hint_command = t3dd_tasks::GraphListCommand::NAME
        ),
        (RekeyRefusal::DeferredPending, _) | (_, None) => message!(
            "the types keep their keys, nothing changed: {cause}; {remedy}",
            cause = cause,
            remedy = remedy
        ),
        (_, Some(ty)) => message!(
            "the types keep their keys, nothing changed: `{ty}` {cause}; {remedy}",
            ty = ty,
            cause = cause,
            remedy = remedy;
            hint_command = ComponentDescribeCommand::NAME
        ),
    };
    CommandError::new(code, message)
}

/// The refusal of a reference to an entity that no longer exists.
fn stale() -> CommandError {
    CommandError::new(
        codes::STALE_REFERENCE,
        message!("this entity no longer exists: its handle never names another"; hint_command = EntitySearchCommand::NAME),
    )
}

/// The refusal of an argument that cannot be read.
pub(crate) fn invalid(text: &'static str) -> CommandError {
    CommandError::new(
        codes::INVALID_ARGUMENTS,
        message!("{what}", what = text; hint_command = COMMAND_DESCRIBE),
    )
}

/// The live entity `text` names: its handle (`17v3`) or its stable identity
/// (`<16 hex>-<16 hex>`). A path in a document is resolved by the scene, never here.
pub(crate) fn entity_of(cells: &WorldCells, text: &str) -> Result<EntityHandle, CommandError> {
    if text.starts_with('/') {
        return Err(invalid(
            "a path names an object of a document: the commands `scene.*` resolve it; an entity is named here by its handle or its stable identity",
        ));
    }
    if let Ok(id) = StableId::parse(text) {
        return cells.index().map_err(refused)?.find(id).ok_or_else(stale);
    }
    let entity = EntityHandle::parse(text).map_err(|_| {
        invalid("an entity is its handle `<index>v<generation>` or its stable identity `<16 hex>-<16 hex>`")
    })?;
    cells
        .entities()
        .map_err(refused)?
        .locate(entity)
        .map_err(refused)?;
    Ok(entity)
}

/// The type of the world named `text`, by its stable name or a former name.
pub(crate) fn type_of(cells: &WorldCells, text: &str) -> Result<ComponentKey, CommandError> {
    cells.types.type_by_name(text).map_err(refused)
}

/// The text of `entity`, as the commands write it and read it back.
pub(crate) fn entity_text(entity: EntityHandle) -> String {
    entity.to_string()
}
