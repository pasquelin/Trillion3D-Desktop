//! The commands that read and write a value whose type the call names (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md
//! precision 52 point 1): a component, a resource, an event, the payload of a link. A value
//! given is read over the starting value of its type (`edited`), its bounds checked, before
//! anything is written; a value given back is written by the reflection while it is borrowed.
//! Each write reads what it left again, and gives what it replaced (precision 32 point 1).

use t3dd_base::{FieldPath, HasErrorCode, StableId, message};
use t3dd_command::{CommandError, Plan, ValueText, codes, read_value_json, write_value_json};
use t3dd_reflect::{
    FieldDesc, FieldFlags, Reflect, ReflectError, TypeDesc, TypeKind, ValueKind,
    check_reached_bounds_keeping_infinities, copy_value, fields_of, read_path_names, resolve,
    resolve_field, resolve_mut, value_as,
};

use crate::ReflectedValues;
use crate::commands::forms::{
    ComponentAddArgs, ComponentAddResult, ComponentGetArgs, ComponentRemoveArgs,
    ComponentRemoveResult, ComponentSetArgs, ComponentValueRow, EntityCreateArgs,
    EntityCreateResult, EntityGetArgs, EntityGetResult, EventAddArgs, EventKept, EventReadArgs,
    EventReadResult, ResourceGetArgs, ResourceSetArgs, ValueResult, ValueSetResult,
};
use crate::commands::observe::range_text;
use crate::commands::reach::{entity_of, entity_text, invalid, refused, type_of};
use crate::entity::EntityHandle;
use crate::entity::world::{World, WorldCells, identity_at};
use crate::event::EventKey;
use crate::identity::StableIdentity;
use crate::registry::ComponentKey;
use crate::registry::decl::{Component, ComponentDecl};
use crate::registry::error::EcsError;
use crate::resource::ResourceKey;
use crate::spatial::{ChildPlace, ParentLink};

// ----- values --------------------------------------------------------------------------------

/// The JSON of `value`.
fn json_of(value: &dyn Reflect) -> Result<ValueText, CommandError> {
    let mut out = ValueText::default();
    write_value_json(value, &mut out)?;
    Ok(out)
}

/// The JSON of `value` as an answer says it beside what it does: absent when it has none (a number
/// that is not finite), so that a value never keeps a command from replacing it, from removing
/// it, or from reading the others.
pub(crate) fn said(value: &dyn Reflect) -> ValueText {
    json_of(value).unwrap_or_default()
}

/// `said` of the part of `value` at `path`.
fn part_said(value: &dyn Reflect, path: &FieldPath) -> Result<ValueText, CommandError> {
    Ok(said(resolve(value, path).map_err(field_refused)?))
}

/// The JSON of the part of `value` at `path`, the whole value for an empty path.
fn part_of(value: &dyn Reflect, path: &FieldPath) -> Result<ValueText, CommandError> {
    json_of(resolve(value, path).map_err(field_refused)?)
}

/// The text of `value`, as a plan shows it.
pub(crate) fn plain(value: &ValueText) -> &str {
    value.json().unwrap_or("null")
}

/// The path of the argument `name` of `args`, then of the steps `inside`: where a refusal of
/// the value it holds is placed.
pub(crate) fn place_of(args: &dyn Reflect, name: &str) -> FieldPath {
    let mut place = FieldPath::EMPTY;
    let rank = args.type_desc().field_rank(name);
    if let Some(rank) = rank.and_then(|rank| u32::try_from(rank).ok())
        && place.push(rank).is_err()
    {
        place.mark_truncated();
    }
    place
}

/// The path the argument `field` names inside a value of `desc`; the whole value for none.
fn path_of(desc: &'static TypeDesc, field: Option<&str>) -> Result<FieldPath, CommandError> {
    let Some(field) = field else {
        return Ok(FieldPath::EMPTY);
    };
    read_path_names(desc, field).ok_or_else(|| {
        CommandError::new(
            codes::INVALID_ARGUMENTS,
            message!(
                "`{ty}` has no field `{field}`: a field is named by its path, `/spawn/count` or `/items/3/count`",
                ty = desc.stable_name,
                field = field.to_owned();
                hint_command = super::ComponentDescribeCommand::NAME
            ),
        )
    })
}

/// The refusal of the path of a field in the value held.
fn field_refused(error: ReflectError) -> CommandError {
    CommandError::new(
        codes::INVALID_ARGUMENTS,
        message!("the field is refused: {reason}", reason = error.reason(); hint_command = super::ComponentDescribeCommand::NAME),
    )
}

/// The refusal of a type without a starting value: a value read has nothing to fill.
fn no_start() -> CommandError {
    CommandError::new(
        EcsError::NotCopyable.code(),
        message!("this type has no starting value: no command makes or changes a value of it"; hint_command = super::ComponentDescribeCommand::NAME),
    )
}

/// The starting value of `desc`.
fn started(desc: &'static TypeDesc) -> Result<Box<dyn Reflect>, CommandError> {
    desc.default_value.map(|made| made()).ok_or_else(no_start)
}

/// Why the value of `field` is refused with `error`: the range or the length it is outside of,
/// or the reason of the error. One or the other: the room of the values of a message does not
/// hold both.
fn bound_text(field: &FieldDesc, error: ReflectError) -> String {
    match (error, field.range, field.length) {
        (ReflectError::OutOfRange, Some(range), _) => format!("outside `{}`", range_text(range)),
        (ReflectError::TooLong | ReflectError::TooShort, _, Some(length)) => {
            format!("length outside `{}..={}`", length.min, length.max)
        }
        _ => error.reason().to_owned(),
    }
}

/// A new value of `desc` made of the starting value filled by `given`, whole; the starting
/// value itself for an absent value. A stable identity has no starting value, since no two
/// entities share one: `given` says it whole, over a blank that never leaves this function.
pub(crate) fn filled(
    desc: &'static TypeDesc,
    given: &ValueText,
) -> Result<Box<dyn Reflect>, CommandError> {
    let mut made: Box<dyn Reflect> = if desc.stable_name != StableIdentity::DECL.desc.stable_name {
        started(desc)?
    } else if given.json().is_some() {
        Box::new(StableIdentity(StableId::from_parts(0, 0)))
    } else {
        return Err(invalid(
            "a stable identity has no starting value: give it as the `value`",
        ));
    };
    read_value_json(&mut *made, given)?;
    Ok(made)
}

/// The value a write of `given` leaves in place of `held`, nothing written yet: the whole value
/// read over the starting value of its type, the fields a command may not write kept as held;
/// or, with a `path`, a copy of `held` whose value at that path alone is read, its bounds
/// checked against its field. An absent value empties an optional field; anywhere else it is
/// refused, except for a type that has nothing to say.
fn edited(
    held: &dyn Reflect,
    path: &FieldPath,
    given: &ValueText,
) -> Result<Box<dyn Reflect>, CommandError> {
    let desc = held.type_desc();
    let missing = || invalid("give the `value` to write");
    if path.is_empty() {
        if given.json().is_none() && !(desc.fields.is_empty() && desc.variants.is_empty()) {
            return Err(missing());
        }
        let mut made = filled(desc, given)?;
        keep_read_only(&mut *made, held).map_err(field_refused)?;
        return Ok(made);
    }
    let mut made = started(desc)?;
    copy_value(&mut *made, held).map_err(field_refused)?;
    let target = resolve_mut(&mut *made, path).map_err(field_refused)?;
    if given.json().is_none() {
        let field = target.type_desc();
        if field.value_kind != ValueKind::Optional {
            return Err(missing());
        }
        copy_value(target, &*started(field)?).map_err(field_refused)?;
        return Ok(made);
    }
    read_value_json(target, given)?;
    keep_read_only(target, resolve(held, path).map_err(field_refused)?).map_err(field_refused)?;
    let (value, reached) = resolve_field(&*made, path).map_err(field_refused)?;
    if let Some(reached) = reached {
        check_reached_bounds_keeping_infinities(reached, value).map_err(|error| {
            CommandError::new(
                codes::INVALID_ARGUMENTS,
                message!(
                    "the value of `{field}` is refused: {reason}",
                    field = reached.field.name,
                    reason = bound_text(reached.field, error);
                    hint_command = super::ComponentDescribeCommand::NAME
                ),
            )
        })?;
    }
    Ok(made)
}

/// Gives `made` the read-only fields of `held`, of the same type, at every depth of its
/// structures: a command never changes them.
pub(crate) fn keep_read_only(
    made: &mut dyn Reflect,
    held: &dyn Reflect,
) -> Result<(), ReflectError> {
    if made.type_desc().kind == TypeKind::Opaque || made.variant_rank() != held.variant_rank() {
        return Ok(());
    }
    for (rank, field) in fields_of(held).iter().enumerate() {
        let (Some(made), Some(held)) = (made.field_mut(rank), held.field(rank)) else {
            continue;
        };
        if field.flags.contains(FieldFlags::READ_ONLY) {
            copy_value(made, held)?;
        } else {
            keep_read_only(made, held)?;
        }
    }
    Ok(())
}

/// The plan of a write that leaves `after` in place of `before`, said of `what`.
fn write_plan(what: &str, before: Option<&ValueText>, after: &ValueText) -> Plan {
    let summary = match before {
        // Two values without a JSON are never told the same.
        Some(before) if before == after && after.json().is_some() => {
            format!("{what} holds this value already")
        }
        Some(_) => format!("{what} would be replaced"),
        None => format!("{what} would be added"),
    };
    let mut changes = Vec::new();
    if let Some(before) = before {
        changes.push(format!("before {}", plain(before)));
    }
    changes.push(format!("after {}", plain(after)));
    Plan {
        summary,
        changes,
        ..Plan::default()
    }
}

// ----- components ----------------------------------------------------------------------------

/// The type of component named `name`, a link refused: its pairs have commands of their own.
fn component_of(cells: &WorldCells, name: &str) -> Result<ComponentKey, CommandError> {
    let key = type_of(cells, name)?;
    if cells.types.decl(key).map_err(refused)?.relation.is_some() {
        return Err(CommandError::new(
            EcsError::WrongType.code(),
            message!("this type is a link: its pairs and their payloads are read by `entity.relation.list` and changed by `entity.relation.add` and `entity.relation.remove`"; hint_command = super::EntityRelationListCommand::NAME),
        ));
    }
    Ok(key)
}

/// The refusal of `spatial.parent`, whose values the hierarchy checks: the one command that
/// changes it.
pub(crate) fn refuse_parent_link(
    cells: &WorldCells,
    key: ComponentKey,
    code: t3dd_base::ErrorCode,
) -> Result<(), CommandError> {
    if Some(key) != cells.types.key_of::<ParentLink>() {
        return Ok(());
    }
    Err(CommandError::new(
        code,
        message!(
            t3dd_base::joined_text!(
                "the hierarchy reads as the link `spatial.parent`, and is changed by `",
                super::EntitySetParentCommand::NAME,
                "`"
            );
            hint_command = super::EntitySetParentCommand::NAME
        ),
    ))
}

/// The type of component named `name`, one a command writes: neither a link nor the hierarchy.
fn written_of(cells: &WorldCells, name: &str) -> Result<ComponentKey, CommandError> {
    let key = component_of(cells, name)?;
    refuse_parent_link(cells, key, EcsError::WrongType.code())?;
    Ok(key)
}

/// What `f` makes of the component `key` of `entity`, borrowed in shared mode.
fn read_component<R>(
    cells: &WorldCells,
    entity: EntityHandle,
    key: ComponentKey,
    f: impl Fn(&dyn Reflect) -> Result<R, CommandError>,
) -> Result<R, CommandError> {
    let mut made = None;
    cells
        .with_component(entity, key, &mut |value| made = Some(f(value)))
        .map_err(refused)?;
    made.unwrap_or_else(|| Err(refused(EcsError::NoComponent)))
}

/// Refuses `made` when it is a stable identity that another entity than `entity` holds: the
/// plan says what the write would.
fn check_identity(
    cells: &WorldCells,
    made: &dyn Reflect,
    entity: EntityHandle,
) -> Result<(), CommandError> {
    let Some(identity) = value_as::<StableIdentity>(made) else {
        return Ok(());
    };
    cells
        .index()
        .and_then(|index| index.check_free(identity.0, entity))
        .map_err(refused)
}

/// The number of the archetype of `entity`.
fn archetype_of(cells: &WorldCells, entity: EntityHandle) -> Result<u32, CommandError> {
    let entities = cells.entities().map_err(refused)?;
    Ok(entities.locate(entity).map_err(refused)?.archetype.raw())
}

/// `component.get`.
pub(crate) fn component_get(
    cells: &WorldCells,
    args: &ComponentGetArgs,
) -> Result<ValueResult, CommandError> {
    let entity = entity_of(cells, &args.entity)?;
    let key = component_of(cells, &args.r#type)?;
    let desc = cells.types.decl(key).map_err(refused)?.desc;
    let path = path_of(desc, args.field.as_deref())?;
    let value = read_component(cells, entity, key, |value| part_of(value, &path))?;
    Ok(ValueResult { value })
}

/// A write of one value decided: what it leaves, whole, and the part of the value held before.
struct Edit {
    path: FieldPath,
    made: Box<dyn Reflect>,
    before: ValueText,
}

/// The write of `given`, the `value` of `args`, at `path` of `held`, decided.
fn edit_of(
    held: &dyn Reflect,
    path: FieldPath,
    args: &dyn Reflect,
    given: &ValueText,
) -> Result<Edit, CommandError> {
    Ok(Edit {
        path,
        made: edited(held, &path, given)
            .map_err(|error| error.at_field(place_of(args, "value")))?,
        before: part_said(held, &path)?,
    })
}

/// What `component.set` with `args` writes, every refusal of the write said first.
fn component_edit(
    cells: &WorldCells,
    args: &ComponentSetArgs,
) -> Result<(EntityHandle, ComponentKey, Edit), CommandError> {
    let entity = entity_of(cells, &args.entity)?;
    let key = written_of(cells, &args.r#type)?;
    let desc = cells.types.decl(key).map_err(refused)?.desc;
    let path = path_of(desc, args.field.as_deref())?;
    let edit = read_component(cells, entity, key, |held| {
        edit_of(held, path, args, &args.value)
    })?;
    check_identity(cells, &*edit.made, entity)?;
    Ok((entity, key, edit))
}

/// `component.set`.
pub(crate) fn component_set(
    world: &mut World,
    args: &ComponentSetArgs,
) -> Result<ValueSetResult, CommandError> {
    let (entity, key, edit) = component_edit(&world.cells, args)?;
    world
        .insert_reflected(entity, key, &*edit.made)
        .map_err(refused)?;
    Ok(ValueSetResult {
        value: read_component(&world.cells, entity, key, |value| {
            part_said(value, &edit.path)
        })?,
        value_before: edit.before,
    })
}

/// The plan of `component.set`.
pub(crate) fn component_set_plan(
    cells: &WorldCells,
    args: &ComponentSetArgs,
) -> Result<Plan, CommandError> {
    let (entity, _, edit) = component_edit(cells, args)?;
    let after = part_said(&*edit.made, &edit.path)?;
    let what = format!("the value of `{}` of {entity}", args.r#type);
    Ok(write_plan(&what, Some(&edit.before), &after))
}

/// What `component.add` with `args` writes, and the value it replaces, if the entity has one.
#[expect(
    clippy::type_complexity,
    reason = "read by its two callers only, each naming its parts at once"
)]
fn component_added(
    cells: &WorldCells,
    args: &ComponentAddArgs,
) -> Result<
    (
        EntityHandle,
        ComponentKey,
        Box<dyn Reflect>,
        Option<ValueText>,
    ),
    CommandError,
> {
    let entity = entity_of(cells, &args.entity)?;
    let key = written_of(cells, &args.r#type)?;
    let desc = cells.types.decl(key).map_err(refused)?.desc;
    let mut made =
        filled(desc, &args.value).map_err(|error| error.at_field(place_of(args, "value")))?;
    check_identity(cells, &*made, entity)?;
    if args.enabled.is_some() && !cells.types.decl(key).map_err(refused)?.toggle {
        return Err(refused(EcsError::NotToggle));
    }
    let mut before = None;
    let held = cells.with_component(entity, key, &mut |held| {
        let kept = keep_read_only(&mut *made, held).map_err(field_refused);
        before = Some(kept.map(|()| said(held)));
    });
    match held {
        Ok(()) | Err(EcsError::NoComponent) => {}
        Err(error) => return Err(refused(error)),
    }
    Ok((entity, key, made, before.transpose()?))
}

/// `component.add`: a component the entity has already is replaced, and the result says it.
pub(crate) fn component_add(
    world: &mut World,
    args: &ComponentAddArgs,
) -> Result<ComponentAddResult, CommandError> {
    let (entity, key, made, before) = component_added(&world.cells, args)?;
    let enabled_before = match before {
        Some(_) => switch_of(&world.cells, entity, key).map_err(refused)?,
        None => None,
    };
    world
        .insert_reflected(entity, key, &*made)
        .map_err(refused)?;
    if let Some(on) = args.enabled {
        world.set_enabled_now(entity, key, on).map_err(refused)?;
    }
    Ok(ComponentAddResult {
        enabled: switch_of(&world.cells, entity, key).map_err(refused)?,
        enabled_before,
        replaced: before.is_some(),
        value: read_component(&world.cells, entity, key, |value| Ok(said(value)))?,
        value_before: before,
        archetype: archetype_of(&world.cells, entity)?,
    })
}

/// The plan of `component.add`.
pub(crate) fn component_add_plan(
    cells: &WorldCells,
    args: &ComponentAddArgs,
) -> Result<Plan, CommandError> {
    let (entity, _, made, before) = component_added(cells, args)?;
    let what = format!("the component `{}` of {entity}", args.r#type);
    Ok(write_plan(&what, before.as_ref(), &said(&*made)))
}

/// The value of the component `key` of `entity` as an answer says it (`said`); absent too for a
/// marker that declares no starting value.
fn component_said(
    cells: &WorldCells,
    entity: EntityHandle,
    key: ComponentKey,
) -> Result<ValueText, EcsError> {
    let mut value = ValueText::default();
    match cells.with_component(entity, key, &mut |held| value = said(held)) {
        Ok(()) | Err(EcsError::NotCopyable) => Ok(value),
        Err(error) => Err(error),
    }
}

/// Whether the component `key` of `entity` is switched on; `None` for a type without a switch.
fn switch_of(
    cells: &WorldCells,
    entity: EntityHandle,
    key: ComponentKey,
) -> Result<Option<bool>, EcsError> {
    let at = cells.entities()?.locate(entity)?;
    cells
        .types
        .decl(key)?
        .toggle
        .then(|| cells.stores.switch(key, at.archetype, at.row))
        .transpose()
}

/// The entity, the type and the value `component.remove` with `args` takes away.
fn component_removed(
    cells: &WorldCells,
    args: &ComponentRemoveArgs,
) -> Result<(EntityHandle, ComponentKey, ValueText), CommandError> {
    let entity = entity_of(cells, &args.entity)?;
    let key = written_of(cells, &args.r#type)?;
    let value = component_said(cells, entity, key).map_err(refused)?;
    Ok((entity, key, value))
}

/// `component.remove`.
pub(crate) fn component_remove(
    world: &mut World,
    args: &ComponentRemoveArgs,
) -> Result<ComponentRemoveResult, CommandError> {
    let (entity, key, value_before) = component_removed(&world.cells, args)?;
    let enabled_before = switch_of(&world.cells, entity, key).map_err(refused)?;
    world.remove_now(entity, key).map_err(refused)?;
    Ok(ComponentRemoveResult {
        value_before,
        enabled_before,
        archetype: archetype_of(&world.cells, entity)?,
    })
}

/// The plan of `component.remove`.
pub(crate) fn component_remove_plan(
    cells: &WorldCells,
    args: &ComponentRemoveArgs,
) -> Result<Plan, CommandError> {
    let (entity, _, before) = component_removed(cells, args)?;
    Ok(Plan {
        summary: format!(
            "the component `{}` of {entity} would be removed",
            args.r#type
        ),
        changes: vec![format!("before {}", plain(&before))],
        ..Plan::default()
    })
}

// ----- entities ------------------------------------------------------------------------------

/// What `entity.create` with `args` makes, everything it can refuse refused.
struct Creation {
    values: Vec<(&'static ComponentDecl, Box<dyn Reflect>)>,
    parent: Option<EntityHandle>,
    count: u32,
}

/// `entity.create` with `args`, decided.
fn creation(cells: &WorldCells, args: &EntityCreateArgs) -> Result<Creation, CommandError> {
    let count = args.count.unwrap_or(1);
    let identity = cells.types.key_of::<StableIdentity>();
    let mut keys = Vec::with_capacity(args.components.len());
    let mut values = Vec::with_capacity(args.components.len());
    for (index, given) in args.components.iter().enumerate() {
        let key = written_of(cells, &given.r#type)?;
        if keys.contains(&key) {
            return Err(refused(EcsError::DuplicateComponent));
        }
        if count > 1 && Some(key) == identity {
            return Err(invalid(
                "a stable identity names one entity: create one at a time with it",
            ));
        }
        keys.push(key);
        let decl = cells.types.decl(key).map_err(refused)?;
        let made = filled(decl.desc, &given.value).map_err(|error| {
            let mut place = place_of(args, "components");
            let inside = place_of(given, "value");
            let index = u32::try_from(index).unwrap_or(u32::MAX);
            for step in core::iter::once(index).chain(inside.steps()) {
                if place.push(step).is_err() {
                    place.mark_truncated();
                    break;
                }
            }
            error.at_field(place)
        })?;
        // No entity has this handle yet: any that holds the identity refuses it.
        check_identity(cells, &*made, EntityHandle::DANGLING)?;
        values.push((decl, made));
    }
    let parent = args
        .parent
        .as_deref()
        .map(|parent| {
            let parent = entity_of(cells, parent)?;
            // No entity has this handle: what is judged is the place under the parent alone.
            cells
                .check_parent(EntityHandle::DANGLING, parent)
                .map_err(refused)?;
            Ok::<_, CommandError>(parent)
        })
        .transpose()?;
    Ok(Creation {
        values,
        parent,
        count,
    })
}

/// Makes the entities of `decided`, each written in `made`.
fn create_all(
    world: &mut World,
    decided: &Creation,
    made: &mut Vec<EntityHandle>,
) -> Result<(), EcsError> {
    let values: Vec<(&'static ComponentDecl, &dyn Reflect)> = decided
        .values
        .iter()
        .map(|(decl, value)| (*decl, &**value))
        .collect();
    for _ in 0..decided.count {
        let entity = world.create_now(&mut ReflectedValues(&values))?;
        made.push(entity);
        if decided.parent.is_some() {
            world.set_parent_now(entity, decided.parent, ChildPlace::Last)?;
        }
    }
    Ok(())
}

/// `entity.create`: every entity asked, or none.
pub(crate) fn entity_create(
    world: &mut World,
    args: &EntityCreateArgs,
) -> Result<EntityCreateResult, CommandError> {
    let decided = creation(&world.cells, args)?;
    let mut made = Vec::new();
    if let Err(error) = create_all(world, &decided, &mut made) {
        for entity in made {
            world.destroy_now(entity).map_err(refused)?;
        }
        return Err(refused(error));
    }
    let archetype = match made.first() {
        Some(&entity) => archetype_of(&world.cells, entity)?,
        None => 0,
    };
    Ok(EntityCreateResult {
        entities: made.into_iter().map(entity_text).collect(),
        stable_id: decided
            .values
            .iter()
            .find_map(|(_, value)| value_as::<StableIdentity>(&**value))
            .map(|identity| identity.0.to_string()),
        archetype,
    })
}

/// The plan of `entity.create`.
pub(crate) fn entity_create_plan(
    cells: &WorldCells,
    args: &EntityCreateArgs,
) -> Result<Plan, CommandError> {
    let decided = creation(cells, args)?;
    let mut changes = Vec::with_capacity(decided.values.len());
    for (decl, value) in &decided.values {
        let value = said(&**value);
        changes.push(format!(
            "with `{}` {}",
            decl.desc.stable_name,
            plain(&value)
        ));
    }
    Ok(Plan {
        summary: match decided.parent {
            Some(parent) => format!("{} entities would be created under {parent}", decided.count),
            None => format!("{} entities would be created", decided.count),
        },
        changes,
        ..Plan::default()
    })
}

/// `entity.get`: the components of the types asked, or every one the entity has, in the order
/// of their stable names.
pub(crate) fn entity_get(
    cells: &WorldCells,
    args: &EntityGetArgs,
) -> Result<EntityGetResult, CommandError> {
    let entity = entity_of(cells, &args.entity)?;
    let at = cells
        .entities()
        .map_err(refused)?
        .locate(entity)
        .map_err(refused)?;
    let asked = args
        .types
        .iter()
        .map(|name| component_of(cells, name))
        .collect::<Result<Vec<_>, _>>()?;
    let mut components = Vec::new();
    for &key in cells.types.keys_by_name() {
        let decl = cells.types.decl(key).map_err(refused)?;
        if decl.relation.is_some() || !(asked.is_empty() || asked.contains(&key)) {
            continue;
        }
        let value = match component_said(cells, entity, key) {
            Ok(value) => value,
            // Passed when every component is read; a type asked is one the entity has.
            Err(EcsError::NoComponent) if asked.is_empty() => continue,
            Err(error) => return Err(refused(error)),
        };
        components.push(ComponentValueRow {
            r#type: decl.desc.stable_name.to_owned(),
            value,
            enabled: switch_of(cells, entity, key).map_err(refused)?,
        });
    }
    Ok(EntityGetResult {
        entity: entity_text(entity),
        stable_id: identity_at(cells, at)
            .map_err(refused)?
            .map(|id| id.to_string()),
        archetype: at.archetype.raw(),
        components,
    })
}

// ----- resources -----------------------------------------------------------------------------

/// The key and the description of the resource named `name`.
fn resource_of(
    cells: &WorldCells,
    name: &str,
) -> Result<(ResourceKey, &'static TypeDesc), CommandError> {
    let resources = cells.types.resources();
    resources
        .key_by_name(name)
        .and_then(|key| Some((key, resources.decl(key)?.desc)))
        .ok_or_else(|| {
            CommandError::new(
                EcsError::UnknownType.code(),
                message!("no resource of this world has this name"; hint_command = super::WorldResourceListCommand::NAME),
            )
        })
}

/// What `f` makes of the resource `key`, borrowed in shared mode: the refusals said of a
/// resource.
fn read_resource<R>(
    cells: &WorldCells,
    key: ResourceKey,
    f: impl Fn(&dyn Reflect) -> Result<R, CommandError>,
) -> Result<R, CommandError> {
    let mut made = None;
    let read = cells.with_resource_reflected(key, &mut |value| made = Some(f(value)));
    match (read, made) {
        (Ok(()), Some(made)) => made,
        (Ok(()) | Err(EcsError::NoComponent), _) => Err(CommandError::new(
            EcsError::NoComponent.code(),
            message!("the world does not hold this resource now: its module places it when it starts"; hint_command = super::WorldResourceListCommand::NAME),
        )),
        (Err(EcsError::NotCopyable), _) => Err(CommandError::new(
            EcsError::NotCopyable.code(),
            message!("this resource is not described by the reflection: no command reads or writes it"; hint_command = super::WorldResourceListCommand::NAME),
        )),
        (Err(error), _) => Err(refused(error)),
    }
}

/// `world.resource.get`.
pub(crate) fn resource_get(
    cells: &WorldCells,
    args: &ResourceGetArgs,
) -> Result<ValueResult, CommandError> {
    let (key, desc) = resource_of(cells, &args.r#type)?;
    let path = path_of(desc, args.field.as_deref())?;
    Ok(ValueResult {
        value: read_resource(cells, key, |value| part_of(value, &path))?,
    })
}

/// What `world.resource.set` with `args` writes, every refusal of the write said first.
fn resource_edit(
    cells: &WorldCells,
    args: &ResourceSetArgs,
) -> Result<(ResourceKey, Edit), CommandError> {
    let (key, desc) = resource_of(cells, &args.r#type)?;
    let path = path_of(desc, args.field.as_deref())?;
    let edit = read_resource(cells, key, |held| edit_of(held, path, args, &args.value))?;
    Ok((key, edit))
}

/// `world.resource.set`.
pub(crate) fn resource_set(
    world: &mut World,
    args: &ResourceSetArgs,
) -> Result<ValueSetResult, CommandError> {
    let (key, edit) = resource_edit(&world.cells, args)?;
    world
        .set_resource_reflected(key, &*edit.made)
        .map_err(refused)?;
    Ok(ValueSetResult {
        value: read_resource(&world.cells, key, |value| part_said(value, &edit.path))?,
        value_before: edit.before,
    })
}

/// The plan of `world.resource.set`.
pub(crate) fn resource_set_plan(
    cells: &WorldCells,
    args: &ResourceSetArgs,
) -> Result<Plan, CommandError> {
    let (_, edit) = resource_edit(cells, args)?;
    let after = part_said(&*edit.made, &edit.path)?;
    let what = format!("the value of the resource `{}`", args.r#type);
    Ok(write_plan(&what, Some(&edit.before), &after))
}

// ----- events --------------------------------------------------------------------------------

/// The key and the description of the type of event named `name`.
fn event_of(cells: &WorldCells, name: &str) -> Result<(EventKey, &'static TypeDesc), CommandError> {
    let events = cells.types.events();
    events
        .key_by_name(name)
        .and_then(|key| Some((key, events.decl(key)?.desc)))
        .ok_or_else(|| {
            CommandError::new(
                EcsError::UnknownType.code(),
                message!("no type of event of this world has this name"; hint_command = super::WorldEventListCommand::NAME),
            )
        })
}

/// The events of `key` kept from `cursor` on, `most` at most.
fn events_from(
    cells: &WorldCells,
    key: EventKey,
    cursor: u64,
    most: usize,
) -> Result<EventReadResult, CommandError> {
    let mut events = Vec::new();
    let (next, lost) = cells
        .read_events(key, cursor, most, &mut |place, value| {
            events.push(EventKept {
                number: place.number,
                step: place.step.0,
                rank: place.rank,
                value: said(value),
            });
        })
        .map_err(refused)?;
    Ok(EventReadResult { events, next, lost })
}

/// `world.event.read`: nothing is taken from the systems that read the events.
pub(crate) fn event_read(
    cells: &WorldCells,
    args: &EventReadArgs,
    limit: usize,
) -> Result<EventReadResult, CommandError> {
    let (key, _) = event_of(cells, &args.r#type)?;
    let read = events_from(cells, key, args.cursor.unwrap_or(0), limit)?;
    Ok(EventReadResult {
        // Without a cursor nothing was asked before the oldest kept.
        lost: if args.cursor.is_some() { read.lost } else { 0 },
        ..read
    })
}

/// The type and the value of the event `world.event.add` with `args` ranges.
fn event_made(
    cells: &WorldCells,
    args: &EventAddArgs,
) -> Result<(EventKey, Box<dyn Reflect>), CommandError> {
    let (key, desc) = event_of(cells, &args.r#type)?;
    let made =
        filled(desc, &args.value).map_err(|error| error.at_field(place_of(args, "value")))?;
    Ok((key, made))
}

/// `world.event.add`: the event ranged, read again.
pub(crate) fn event_add(world: &mut World, args: &EventAddArgs) -> Result<EventKept, CommandError> {
    let (key, made) = event_made(&world.cells, args)?;
    let number = world.add_event(key, &*made).map_err(refused)?;
    events_from(&world.cells, key, number, 1)?
        .events
        .pop()
        .ok_or_else(|| refused(EcsError::NoSuchRow))
}

/// The plan of `world.event.add`.
pub(crate) fn event_add_plan(
    cells: &WorldCells,
    args: &EventAddArgs,
) -> Result<Plan, CommandError> {
    let (_, made) = event_made(cells, args)?;
    let what = format!("an event `{}`", args.r#type);
    Ok(write_plan(&what, None, &said(&*made)))
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::{Outcome, allocations_of};
    use t3dd_reflect::Reflect;

    use super::*;
    use crate::registry::decl::ComponentSet;
    use crate::registry::frozen::TypeRegistry;
    use crate::{ReflectedValues, component_set};

    /// A value kept by entity: no change of archetype when it is written.
    #[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, crate::Component)]
    #[reflect(name = "held.load", default)]
    #[component(storage = "keyed")]
    struct Load {
        weight: u32,
        rest: u32,
    }

    static HELD: ComponentSet = component_set!(held: Load);

    /// The value before costs a write no more than the value it reads back: the two together, at
    /// most the double of that one alone.
    #[test]
    fn way_back_values_allocate_no_more_than_the_effective_value() -> Outcome {
        let mut types = TypeRegistry::new();
        types.declare(&HELD);
        let mut world = crate::test_support::test_world(types)?;
        let load = Load { weight: 1, rest: 2 };
        let entity = world.create_now(&mut ReflectedValues(&[(Load::DECL, &load)]))?;
        let (entity, r#type) = (entity_text(entity), "held.load".to_owned());
        let get = ComponentGetArgs {
            entity: entity.clone(),
            r#type: r#type.clone(),
            field: None,
        };
        let value = component_get(&world.cells, &get)?.value;
        let set = ComponentSetArgs {
            entity,
            r#type,
            field: None,
            value,
        };
        component_set(&mut world, &set)?;
        let desc = Load::DECL.desc;
        let alone = allocations_of!(|| drop(component_get(&world.cells, &get)));
        let made = allocations_of!(|| drop(filled(desc, &set.value)));
        let written = allocations_of!(|| drop(component_set(&mut world, &set)));
        assert!(alone > 0, "the value read back is a text");
        assert!(
            written <= made + 2 * alone,
            "{written} for a write, {made} to read its value, {alone} for one value said"
        );
        Ok(())
    }
}
