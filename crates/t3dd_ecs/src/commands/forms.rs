//! The arguments and the results of the commands of the world (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md §9). A
//! version, a count of bytes or a cursor of 64 bits travels as a decimal text where its range
//! passes 2⁵³ (the reflection writes it so). Every text of a result says where it comes from:
//! the names of types, of modules and of kinds come from the code (`trusted`); a name an author
//! gave an entity comes from data (`untrusted`).

use t3dd_base::{NAME_MAX_BYTES, RAW_HANDLE_TEXT_BYTES, STABLE_ID_TEXT_BYTES};
use t3dd_command::ValueText;
use t3dd_command::settings::bounds::LIST_LIMIT_MAX_MOST;

/// Read from `t3dd_base::RAW_HANDLE_TEXT_BYTES` and `STABLE_ID_TEXT_BYTES`: the longest text of
/// an entity in an argument, its handle or its stable identity; narrowed exactly, at compile
/// time.
pub(crate) const ENTITY_TEXT_MAX: u32 =
    t3dd_base::exact_u32_of_usize(if RAW_HANDLE_TEXT_BYTES > STABLE_ID_TEXT_BYTES {
        RAW_HANDLE_TEXT_BYTES
    } else {
        STABLE_ID_TEXT_BYTES
    });

/// Read from `t3dd_base::NAME_MAX_BYTES`: the longest stable name of a type or of a module in
/// an argument.
pub(crate) const TYPE_TEXT_MAX: u32 = t3dd_base::exact_u32_of_usize(NAME_MAX_BYTES);

/// Read from `t3dd_command::settings::bounds::LIST_LIMIT_MAX_MOST`: the longest page a list of
/// the world gives, the bound of the pages of every command.
pub(crate) const PAGE_MAX: u32 = LIST_LIMIT_MAX_MOST;

/// Fixed (format): the most types a filter names, as many as a query of the world filters
/// (`ecs.query_refused` beyond).
pub(crate) const FILTER_TYPES_MAX: u32 = 16;

/// Fixed (format): the most entities one call names, a page of a list.
pub(crate) const ENTITIES_MAX: u32 = PAGE_MAX;

/// Fixed (format): the digits of a seed of 128 bits written in hexadecimal.
pub(crate) const SEED_TEXT_CHARS: u32 = 32;

/// Fixed (format): the longest path of a field in an argument, a text.
pub(crate) const FIELD_TEXT_MAX: u32 = 1024;

/// Read from `t3dd_base::TrackId::NUMBERS`: the greatest number of a track.
pub(crate) const TRACK_MAX: u32 = t3dd_base::exact_u32_of_usize(t3dd_base::TrackId::NUMBERS - 1);

// ----- entities ------------------------------------------------------------------------------

/// One component given to `entity.create`: its type and its value.
#[t3dd_command::command_args]
#[reflect(name = "entity.component_given", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComponentGiven {
    /// The type, by stable name.
    #[reflect(length(1..=TYPE_TEXT_MAX))]
    pub r#type: String,
    /// Its value, a JSON of that type: the fields it does not name keep the starting value of
    /// the type; the whole starting value when absent.
    pub value: ValueText,
}

/// The arguments of `entity.create`.
#[t3dd_command::command_args]
#[reflect(name = "entity.create_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntityCreateArgs {
    /// The components of each entity created, each type once; none makes an entity without a
    /// component.
    #[reflect(length(0..=PAGE_MAX))]
    pub components: Vec<ComponentGiven>,
    /// The parent of each entity created, its last child; none when absent.
    #[reflect(length(1..=ENTITY_TEXT_MAX))]
    pub parent: Option<String>,
    /// The entities created, all the same; 1 when absent.
    #[reflect(range(1..=ENTITIES_MAX), unit = "count(entities)")]
    pub count: Option<u32>,
}

/// What `entity.create` made.
#[t3dd_command::command_result]
#[reflect(name = "entity.create_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntityCreateResult {
    /// The entities created, by their handles, in the order they were made.
    #[reflect(trusted)]
    pub entities: Vec<String>,
    /// The stable identity given to the one entity created; absent when none was given.
    #[reflect(trusted)]
    pub stable_id: Option<String>,
    /// The number of their archetype in this world.
    pub archetype: u32,
}

/// The arguments of `entity.get`.
#[t3dd_command::command_args]
#[reflect(name = "entity.get_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntityGetArgs {
    /// The entity.
    #[reflect(length(1..=ENTITY_TEXT_MAX))]
    pub entity: String,
    /// Only the components of these types, each held by the entity; every one when empty.
    #[reflect(length(0..=PAGE_MAX))]
    pub types: Vec<String>,
}

/// One component of an entity, with its value.
#[t3dd_command::command_result]
#[reflect(name = "entity.component_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComponentValueRow {
    /// The stable name of its type.
    #[reflect(trusted)]
    pub r#type: String,
    /// Its value; absent when it has no JSON (a number that is not finite, a marker without a
    /// starting value).
    pub value: ValueText,
    /// Whether its switch is on; absent for a type without a switch.
    pub enabled: Option<bool>,
}

/// What `entity.get` reads of an entity.
#[t3dd_command::command_result]
#[reflect(name = "entity.get_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntityGetResult {
    /// The handle of the entity.
    #[reflect(trusted)]
    pub entity: String,
    /// Its stable identity; absent when it has none.
    #[reflect(trusted)]
    pub stable_id: Option<String>,
    /// The number of its archetype in this world.
    pub archetype: u32,
    /// Its components, in the order of the stable names of their types; its links are read by
    /// `entity.relation.list`.
    pub components: Vec<ComponentValueRow>,
}

/// The arguments of `entity.list`.
#[t3dd_command::command_args]
#[reflect(name = "entity.list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntityListArgs {
    /// The types every entity listed has, by stable name; every entity when empty.
    #[reflect(length(0..=FILTER_TYPES_MAX))]
    pub with: Vec<String>,
    /// The types no entity listed has.
    #[reflect(length(0..=FILTER_TYPES_MAX))]
    pub without: Vec<String>,
    /// Only the entities a row of a type of `with` of which changed after this version of the
    /// world.
    pub changed_since: Option<u64>,
    /// Only the entities whose switch of this type is on.
    #[reflect(length(1..=TYPE_TEXT_MAX))]
    pub enabled: Option<String>,
    /// The entities of the page at most; `command.list_limit` when 0 or absent, at most
    /// `command.list_limit_max`.
    #[reflect(range(0..=PAGE_MAX), unit = "count(entities)")]
    pub limit: u32,
    /// Where the page starts: the `next` of the page before; the first page when absent.
    pub cursor: Option<u64>,
}

/// A page of entities.
#[t3dd_command::command_result]
#[reflect(name = "entity.list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntityListResult {
    /// The entities of the page, by their handles, archetype after archetype.
    #[reflect(trusted)]
    pub entities: Vec<String>,
    /// The entities the filter keeps, every page together.
    pub total: u64,
    /// The cursor of the next page; none on the last.
    pub next: Option<u64>,
}

/// The arguments of `entity.search`.
#[t3dd_command::command_args]
#[reflect(name = "entity.search_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntitySearchArgs {
    /// The stable identity, `<16 hex>-<16 hex>`.
    #[reflect(length(1..=ENTITY_TEXT_MAX))]
    pub stable_id: Option<String>,
    /// The readable name, as an author gave it.
    #[reflect(length(1..=TYPE_TEXT_MAX))]
    pub name: Option<String>,
    /// The entities found at most; `command.list_limit` when 0 or absent, at most
    /// `command.list_limit_max`.
    #[reflect(range(0..=PAGE_MAX), unit = "count(entities)")]
    pub limit: u32,
}

/// The entities found.
#[t3dd_command::command_result]
#[reflect(name = "entity.search_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntitySearchResult {
    /// The entities, by their handles.
    #[reflect(trusted)]
    pub entities: Vec<String>,
    /// Whether more entities matched than `limit`.
    pub more: bool,
}

/// The arguments of `entity.destroy`.
#[t3dd_command::command_args]
#[reflect(name = "entity.destroy_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntityDestroyArgs {
    /// The entities, by their handles or their stable identities.
    #[reflect(length(1..=ENTITIES_MAX))]
    pub entities: Vec<String>,
    /// Whether their children are destroyed with them, down the whole tree; otherwise they
    /// are detached and stay where they are in the world.
    pub recursive: bool,
}

/// What `entity.destroy` did.
#[t3dd_command::command_result]
#[reflect(name = "entity.destroy_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntityDestroyResult {
    /// The entities destroyed, those of the trees included.
    pub destroyed_count: u64,
    /// The first of them, a page of `command.list_limit` at most, leaves before their parents.
    #[reflect(trusted)]
    pub destroyed: Vec<String>,
    /// The children detached, kept alive.
    pub detached_count: u64,
    /// The first of them, a page of `command.list_limit` at most.
    #[reflect(trusted)]
    pub detached: Vec<String>,
    /// Whether a list holds fewer entities than its count.
    pub more: bool,
}

/// The arguments of `entity.set_parent`.
#[t3dd_command::command_args]
#[reflect(name = "entity.set_parent_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetParentArgs {
    /// The child.
    #[reflect(length(1..=ENTITY_TEXT_MAX))]
    pub entity: String,
    /// The new parent; none detaches the child.
    #[reflect(length(1..=ENTITY_TEXT_MAX))]
    pub parent: Option<String>,
    /// Its rank among the children of the parent: 0 the first; the last when absent or past
    /// the last.
    #[reflect(range(0..=u32::MAX), unit = "count(children)")]
    pub position: Option<u32>,
    /// Whether the child keeps its place in the world: its placement local to the new parent
    /// is computed again; otherwise it keeps its local placement and moves with its parent.
    pub keep_global: bool,
}

/// What `entity.set_parent` did, and what it replaced: calling it again with `parent_before`
/// and `position_before` puts the child back.
#[t3dd_command::command_result]
#[reflect(name = "entity.set_parent_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SetParentResult {
    /// The parent now; none when detached.
    #[reflect(trusted)]
    pub parent: Option<String>,
    /// The rank among the children of the parent now.
    pub position: u32,
    /// The parent before; none when it had none.
    #[reflect(trusted)]
    pub parent_before: Option<String>,
    /// The rank among the children of the parent before.
    pub position_before: u32,
    /// Whether anything changed: a child set at its own place changes nothing.
    pub changed: bool,
    /// Whether, with `keep_global`, the child keeps its place in the world only near: its new
    /// parent shears it, which a local placement cannot say; the nearest rotation and scale
    /// are taken.
    pub sheared: bool,
}

/// The arguments of `entity.relation.add`.
#[t3dd_command::command_args]
#[reflect(name = "entity.relation_add_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RelationAddArgs {
    /// The type of link, by stable name.
    #[reflect(length(1..=TYPE_TEXT_MAX))]
    pub r#type: String,
    /// The source of the link.
    #[reflect(length(1..=ENTITY_TEXT_MAX))]
    pub source: String,
    /// The target of the link.
    #[reflect(length(1..=ENTITY_TEXT_MAX))]
    pub target: String,
    /// The payload of the pair, a JSON of the type of link: the starting value of the type for
    /// a new pair when absent, and a pair already made is then left as it is.
    pub payload: ValueText,
}

/// The arguments of `entity.relation.remove`.
#[t3dd_command::command_args]
#[reflect(name = "entity.relation_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RelationArgs {
    /// The type of link, by stable name.
    #[reflect(length(1..=TYPE_TEXT_MAX))]
    pub r#type: String,
    /// The source of the link.
    #[reflect(length(1..=ENTITY_TEXT_MAX))]
    pub source: String,
    /// The target of the link.
    #[reflect(length(1..=ENTITY_TEXT_MAX))]
    pub target: String,
}

/// What a command of links did, and what it replaced.
#[t3dd_command::command_result]
#[reflect(name = "entity.relation_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RelationResult {
    /// Whether a pair was made or undone, or its payload replaced.
    pub changed: bool,
    /// For a type of one target, the target the source had before, whose pair was replaced:
    /// `entity.relation.add` with it and `payload_before` puts the pair back.
    #[reflect(trusted)]
    pub replaced_target: Option<String>,
    /// The payload of the pair now; absent once the pair is undone, or when there was none.
    pub payload: Option<ValueText>,
    /// The payload of the pair undone or replaced, or the one the same pair had before its
    /// payload was replaced; absent when nothing was.
    pub payload_before: Option<ValueText>,
}

/// The arguments of `entity.relation.list`.
#[t3dd_command::command_args]
#[reflect(name = "entity.relation_list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RelationListArgs {
    /// The entity.
    #[reflect(length(1..=ENTITY_TEXT_MAX))]
    pub entity: String,
    /// Which side of the pairs the entity is: `source` (its targets) or `target` (its
    /// sources).
    #[reflect(pattern = "^(source|target)$")]
    pub side: String,
    /// Only this type of link; every type when absent.
    #[reflect(length(1..=TYPE_TEXT_MAX))]
    pub r#type: Option<String>,
    /// The pairs of the page at most; `command.list_limit` when 0 or absent, at most
    /// `command.list_limit_max`.
    #[reflect(range(0..=PAGE_MAX), unit = "count(pairs)")]
    pub limit: u32,
    /// Where the page starts: the `next` of the page before.
    pub cursor: Option<u64>,
}

/// One pair of a link.
#[t3dd_command::command_result]
#[reflect(name = "entity.relation_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RelationRow {
    /// The type of link; the hierarchy reads as `spatial.parent`.
    #[reflect(trusted)]
    pub r#type: String,
    /// The entity on the other side.
    #[reflect(trusted)]
    pub other: String,
    /// The payload of the pair; absent for the hierarchy, which carries none.
    pub payload: Option<ValueText>,
}

/// A page of pairs.
#[t3dd_command::command_result]
#[reflect(name = "entity.relation_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RelationListResult {
    /// The pairs, type by type in the order of their stable names, then in the order of the
    /// links.
    pub pairs: Vec<RelationRow>,
    /// The cursor of the next page; none on the last.
    pub next: Option<u64>,
}

/// The arguments of `entity.move`.
#[t3dd_command::command_args]
#[reflect(name = "entity.move_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntityMoveArgs {
    /// The entities, by their handles or their stable identities in the world of `from_track`;
    /// empty to take those `with` and `without` keep.
    #[reflect(length(0..=ENTITIES_MAX))]
    pub entities: Vec<String>,
    /// Without `entities`, the types every entity taken has, by stable name.
    #[reflect(length(0..=FILTER_TYPES_MAX))]
    pub with: Vec<String>,
    /// Without `entities`, the types no entity taken has.
    #[reflect(length(0..=FILTER_TYPES_MAX))]
    pub without: Vec<String>,
    /// The track whose world the entities leave, or are copied from.
    #[reflect(range(0..=TRACK_MAX))]
    pub from_track: u32,
    /// The track whose world they join: another one.
    #[reflect(range(0..=TRACK_MAX))]
    pub to_track: u32,
    /// `move` (they leave the first world) or `copy` (they stay there too).
    #[reflect(pattern = "^(move|copy)$")]
    pub mode: String,
    /// The types of link followed: the sources of such a link to an entity taken come with it;
    /// `spatial.parent` takes the descendants of the entities named or kept by the filter.
    #[reflect(length(0..=FILTER_TYPES_MAX))]
    pub follow: Vec<String>,
}

/// A window of versions of the world of a track.
#[t3dd_command::command_result]
#[reflect(name = "entity.version_window", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct VersionWindow {
    /// The version before the window: what `world.change.list` takes as `after`.
    pub from: u64,
    /// The last version of the window.
    pub to: u64,
}

/// What `entity.move` did.
#[t3dd_command::command_result]
#[reflect(name = "entity.move_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EntityMoveResult {
    /// The entities arrived.
    pub count: u32,
    /// Their new handles in the world of `to_track`, a page of `command.list_limit` at most.
    #[reflect(trusted)]
    pub entities: Vec<String>,
    /// Whether more arrived than `entities` lists.
    pub more: bool,
    /// The window of the log of the world of arrival they landed in: `world.change.list` on
    /// `to_track`, with `after` its `from` and `kinds` `["create"]`, gives every creation of it.
    pub arrived: VersionWindow,
    /// Where the rest starts in that log: the `cursor` of `world.change.list` that goes on from
    /// `entities`; absent when nothing follows.
    pub next: Option<ChangeCursor>,
    /// The entities arrived with their stable identity.
    pub identities_kept: u32,
    /// The references to an entity left behind, which name nothing in the world of arrival.
    pub dangling_refs: u32,
    /// The types the world of arrival does not have, their values left out.
    #[reflect(trusted)]
    pub types_absent: Vec<String>,
}

// ----- components ----------------------------------------------------------------------------

/// The arguments of `component.list`.
#[t3dd_command::command_args]
#[reflect(name = "component.list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComponentListArgs {
    /// Only the types of this module; every type when absent.
    #[reflect(length(1..=TYPE_TEXT_MAX))]
    pub module: Option<String>,
}

/// One declared type of component.
#[t3dd_command::command_result]
#[reflect(name = "component.row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComponentRow {
    /// Its stable name.
    #[reflect(trusted)]
    pub name: String,
    /// Its module.
    #[reflect(trusted)]
    pub module: String,
    /// Where its values live: `dense` (in the archetypes) or `keyed` (by entity).
    #[reflect(trusted)]
    pub storage: String,
    /// How its changes are marked: `rows` or `chunks`.
    #[reflect(trusted)]
    pub tracking: String,
    /// Its role: `runtime`, `authored` or `derived`.
    #[reflect(trusted)]
    pub role: String,
    /// Whether it has a switch per row.
    pub toggle: bool,
    /// Whether it is replicated.
    pub replicated: bool,
    /// Whether a client predicts it.
    pub predicted: bool,
    /// Whether it is a link between entities.
    pub relation: bool,
    /// Its version, set by its author.
    pub version: u32,
}

/// The declared types.
#[t3dd_command::command_result]
#[reflect(name = "component.list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComponentListResult {
    /// The types, in the order of their stable names.
    pub types: Vec<ComponentRow>,
}

/// The arguments of `component.describe`.
#[t3dd_command::command_args]
#[reflect(name = "component.describe_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComponentDescribeArgs {
    /// The type, by stable name or a former name.
    #[reflect(length(1..=TYPE_TEXT_MAX))]
    pub r#type: String,
}

/// One field of a described type.
#[t3dd_command::command_result]
#[reflect(name = "component.field_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FieldRow {
    /// Its name.
    #[reflect(trusted)]
    pub name: String,
    /// Its former names.
    #[reflect(trusted)]
    pub aliases: Vec<String>,
    /// What its value is: a kind of the reflection.
    #[reflect(trusted)]
    pub kind: String,
    /// The stable name of its type.
    #[reflect(trusted)]
    pub r#type: String,
    /// Its range, `least..=most`; empty when it has none.
    #[reflect(trusted)]
    pub range: String,
    /// The length of a text or a list, `least..=most`; empty when it has none.
    #[reflect(trusted)]
    pub length: String,
    /// Its unit; empty when it has none.
    #[reflect(trusted)]
    pub unit: String,
    /// Whether a command may not write it.
    pub read_only: bool,
}

/// The description of a type, as its reflection gives it.
#[t3dd_command::command_result]
#[reflect(name = "component.describe_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComponentDescribeResult {
    /// What `component.list` says of it.
    pub row: ComponentRow,
    /// Its former stable names.
    #[reflect(trusted)]
    pub aliases: Vec<String>,
    /// Its shape: `struct`, `enum`, `tuple` or `opaque`.
    #[reflect(trusted)]
    pub shape: String,
    /// What a value of the type is, standing alone.
    #[reflect(trusted)]
    pub kind: String,
    /// The fingerprint of its shape.
    pub shape_hash: u64,
    /// Its fields, in their order.
    pub fields: Vec<FieldRow>,
    /// The variants of an enumeration, in their order.
    #[reflect(trusted)]
    pub variants: Vec<String>,
    /// The value it starts from, which a value given fills; absent for a type without
    /// one, or whose starting value has no JSON (a number that is not finite).
    pub default_value: Option<ValueText>,
}

/// The arguments of `component.get`.
#[t3dd_command::command_args]
#[reflect(name = "component.get_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComponentGetArgs {
    /// The entity.
    #[reflect(length(1..=ENTITY_TEXT_MAX))]
    pub entity: String,
    /// The type, by stable name.
    #[reflect(length(1..=TYPE_TEXT_MAX))]
    pub r#type: String,
    /// The path of one field inside the value (`/spawn/count`, `/items/3/count`,
    /// `/shape/sphere/radius`), as a refusal writes it; the whole value when absent.
    #[reflect(length(1..=FIELD_TEXT_MAX))]
    pub field: Option<String>,
}

/// A value read.
#[t3dd_command::command_result]
#[reflect(name = "component.value_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ValueResult {
    /// The value, or that of the field asked.
    pub value: ValueText,
}

/// The arguments of `component.set`.
#[t3dd_command::command_args]
#[reflect(name = "component.set_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComponentSetArgs {
    /// The entity.
    #[reflect(length(1..=ENTITY_TEXT_MAX))]
    pub entity: String,
    /// The type, by stable name: a component the entity has.
    #[reflect(length(1..=TYPE_TEXT_MAX))]
    pub r#type: String,
    /// The path of the one field written (`/spawn/count`), the others kept; the whole value
    /// when absent.
    #[reflect(length(1..=FIELD_TEXT_MAX))]
    pub field: Option<String>,
    /// The value, a JSON of the type or of the field. A whole value takes the starting value of
    /// the type for the fields it does not name, and keeps those a command may not write.
    pub value: ValueText,
}

/// A value written, and the value it replaced: the same command with `value_before` puts it
/// back.
#[t3dd_command::command_result]
#[reflect(name = "component.set_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ValueSetResult {
    /// The value held now, read again after the write: whole, or that of the field.
    pub value: ValueText,
    /// The value held before: whole, or that of the field; absent when it has no JSON (a number
    /// that is not finite).
    pub value_before: ValueText,
}

/// The arguments of `component.add`.
#[t3dd_command::command_args]
#[reflect(name = "component.add_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComponentAddArgs {
    /// The entity.
    #[reflect(length(1..=ENTITY_TEXT_MAX))]
    pub entity: String,
    /// The type, by stable name.
    #[reflect(length(1..=TYPE_TEXT_MAX))]
    pub r#type: String,
    /// The value, a JSON of the type: the starting value of the type when absent, and for each
    /// field it does not name.
    pub value: ValueText,
    /// For a type with a switch, whether the component is on; absent, as at a birth when it is
    /// added, as it was when it is replaced.
    pub enabled: Option<bool>,
}

/// What `component.add` did.
#[t3dd_command::command_result]
#[reflect(name = "component.add_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComponentAddResult {
    /// Whether the entity had the component already, its value then replaced.
    pub replaced: bool,
    /// The value held now, read again after the write.
    pub value: ValueText,
    /// The value replaced: `component.set` with it puts it back; absent when the component was
    /// added.
    pub value_before: Option<ValueText>,
    /// Whether the component is switched on now, for a type with a switch.
    pub enabled: Option<bool>,
    /// Whether the component replaced was switched on, for a type with a switch.
    pub enabled_before: Option<bool>,
    /// The number of the archetype of the entity now.
    pub archetype: u32,
}

/// The arguments of `component.remove`.
#[t3dd_command::command_args]
#[reflect(name = "component.remove_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComponentRemoveArgs {
    /// The entity.
    #[reflect(length(1..=ENTITY_TEXT_MAX))]
    pub entity: String,
    /// The type, by stable name: a component the entity has.
    #[reflect(length(1..=TYPE_TEXT_MAX))]
    pub r#type: String,
}

/// What `component.remove` did.
#[t3dd_command::command_result]
#[reflect(name = "component.remove_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ComponentRemoveResult {
    /// The value removed: `component.add` with it puts the component back; absent when it has no
    /// JSON (a number that is not finite, a marker without a starting value).
    pub value_before: ValueText,
    /// Whether it was switched on, for a type with a switch: `component.add` with it as
    /// `enabled` puts that back.
    pub enabled_before: Option<bool>,
    /// The number of the archetype of the entity now.
    pub archetype: u32,
}

/// The arguments of `component.enable` and `component.disable`.
#[t3dd_command::command_args]
#[reflect(name = "component.switch_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SwitchArgs {
    /// The entity.
    #[reflect(length(1..=ENTITY_TEXT_MAX))]
    pub entity: String,
    /// The type, a switch (`toggle`).
    #[reflect(length(1..=TYPE_TEXT_MAX))]
    pub r#type: String,
}

/// What a switch did.
#[t3dd_command::command_result]
#[reflect(name = "component.switch_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SwitchResult {
    /// The rows whose switch changed: 0 when it already was as asked, 1 otherwise.
    pub switched: u32,
}

// ----- the world -----------------------------------------------------------------------------

/// The arguments of `world.archetype.list`.
#[t3dd_command::command_args]
#[reflect(name = "world.archetype_list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArchetypeListArgs {
    /// The archetypes of the page at most; `command.list_limit` when 0 or absent, at most
    /// `command.list_limit_max`.
    #[reflect(range(0..=PAGE_MAX), unit = "count(archetypes)")]
    pub limit: u32,
    /// Where the page starts: the `next` of the page before.
    pub cursor: Option<u64>,
}

/// One archetype.
#[t3dd_command::command_result]
#[reflect(name = "world.archetype_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArchetypeRow {
    /// Its number in this world.
    pub archetype: u32,
    /// Its types, in the order of their stable names.
    #[reflect(trusted)]
    pub types: Vec<String>,
    /// Its rows.
    pub rows: u32,
    /// Its chunks, used or kept in reserve.
    pub chunks: u64,
    /// The rows a chunk holds.
    pub rows_per_chunk: u32,
    /// The bytes of the columns of its chunks that hold rows.
    pub used_bytes: u64,
    /// The bytes of the rows left empty in the last chunk of each group.
    pub empty_bytes: u64,
    /// The type whose value groups its rows; empty when it groups none.
    #[reflect(trusted)]
    pub group_key: String,
}

/// A page of archetypes.
#[t3dd_command::command_result]
#[reflect(name = "world.archetype_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ArchetypeListResult {
    /// The archetypes, in the order of their numbers.
    pub archetypes: Vec<ArchetypeRow>,
    /// The cursor of the next page; none on the last.
    pub next: Option<u64>,
}

/// The arguments of `world.resource.list`.
#[t3dd_command::command_args]
#[reflect(name = "world.resource_list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResourceListArgs {
    /// Only the resources of this module; every one when absent.
    #[reflect(length(1..=TYPE_TEXT_MAX))]
    pub module: Option<String>,
}

/// One declared resource.
#[t3dd_command::command_result]
#[reflect(name = "world.resource_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResourceRow {
    /// Its stable name.
    #[reflect(trusted)]
    pub name: String,
    /// Its module.
    #[reflect(trusted)]
    pub module: String,
    /// The version of the world at which it last changed.
    pub version: u64,
    /// Whether a client predicts it.
    pub predicted: bool,
    /// Whether it changes at each step.
    pub changes_every_step: bool,
}

/// The declared resources.
#[t3dd_command::command_result]
#[reflect(name = "world.resource_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResourceListResult {
    /// The resources, in the order of their declarations.
    pub resources: Vec<ResourceRow>,
}

/// The arguments of `world.resource.get`.
#[t3dd_command::command_args]
#[reflect(name = "world.resource_get_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResourceGetArgs {
    /// The resource, by stable name.
    #[reflect(length(1..=TYPE_TEXT_MAX))]
    pub r#type: String,
    /// The path of one field inside the value (`/spawn/count`); the whole value when absent.
    #[reflect(length(1..=FIELD_TEXT_MAX))]
    pub field: Option<String>,
}

/// The arguments of `world.resource.set`.
#[t3dd_command::command_args]
#[reflect(name = "world.resource_set_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ResourceSetArgs {
    /// The resource, by stable name: one the world holds.
    #[reflect(length(1..=TYPE_TEXT_MAX))]
    pub r#type: String,
    /// The path of the one field written (`/spawn/count`), the others kept; the whole value
    /// when absent.
    #[reflect(length(1..=FIELD_TEXT_MAX))]
    pub field: Option<String>,
    /// The value, a JSON of the type or of the field. A whole value takes the starting value of
    /// the type for the fields it does not name, and keeps those a command may not write.
    pub value: ValueText,
}

/// The arguments of `world.change.list`.
#[t3dd_command::command_args]
#[reflect(name = "world.change_list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChangeListArgs {
    /// The records made after this version of the world.
    pub after: u64,
    /// Only the records of these kinds (`create`, `destroy`, `add`, `remove`, `relate`,
    /// `unrelate`, `link_target`, `replace`); every kind when empty.
    #[reflect(length(0..=FILTER_TYPES_MAX))]
    pub kinds: Vec<String>,
    /// Only the records of these types; every type, and the records of no type, when empty.
    #[reflect(length(0..=FILTER_TYPES_MAX))]
    pub types: Vec<String>,
    /// The records at most; `command.list_limit` when 0 or absent, at most
    /// `command.list_limit_max`. A pair of a link (`relate` or `unrelate`, then its
    /// `link_target`) is never cut: a page may end one record past it.
    #[reflect(range(0..=PAGE_MAX), unit = "count(records)")]
    pub limit: u32,
    /// Where the page starts: the `next` of the page before, which `after` then no longer
    /// bounds; the first record after `after` when absent.
    pub cursor: Option<ChangeCursor>,
}

/// A place in the structure log: the record of rank `rank` among those of `version`.
#[t3dd_command::command_args]
#[reflect(name = "world.change_cursor", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct ChangeCursor {
    /// The version of the world.
    pub version: u64,
    /// The rank among the records of that version.
    pub rank: u32,
}

/// One record of the structure log.
#[t3dd_command::command_result]
#[reflect(name = "world.change_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChangeRow {
    /// The version of the world it was made at.
    pub version: u64,
    /// What was done.
    #[reflect(trusted)]
    pub kind: String,
    /// The entity changed.
    #[reflect(trusted)]
    pub entity: String,
    /// The type added, removed, replaced or of the link; empty for a creation or a
    /// destruction.
    #[reflect(trusted)]
    pub r#type: String,
}

/// The records of the structure log.
#[t3dd_command::command_result]
#[reflect(name = "world.change_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ChangeListResult {
    /// The records, in the order they were made.
    pub records: Vec<ChangeRow>,
    /// Where the next page starts, in the log: the cursor of the next call; none on the last. A
    /// version cut between two pages loses no record and gives none twice.
    pub next: Option<ChangeCursor>,
    /// The first version lost to the log, when versions after `after` are no longer kept: the
    /// whole world is then to be read again.
    pub gap_start: Option<u64>,
    /// The version after the last lost.
    pub gap_end: Option<u64>,
}

/// The arguments of `world.get_fingerprint`.
#[t3dd_command::command_args]
#[reflect(name = "world.get_fingerprint_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FingerprintArgs {
    /// `layout` (every entity, in the order of its index, with its generation and its
    /// archetype) or `content` (the entities that have a stable identity, by it).
    #[reflect(pattern = "^(layout|content)$")]
    pub form: String,
    /// Whether to give the fingerprint of each type too.
    pub by_component: bool,
    /// The types of the fingerprints by component; every type when empty.
    #[reflect(length(0..=PAGE_MAX))]
    pub components: Vec<String>,
    /// What orders the rows of the fingerprints by component: `layout` (the handles) or
    /// `identity` (the stable identities, the same on every machine).
    #[reflect(pattern = "^(layout|identity)$")]
    pub keys: Option<String>,
}

/// The fingerprint of one type.
#[t3dd_command::command_result]
#[reflect(name = "world.fingerprint_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FingerprintRow {
    /// The stable name of the type.
    #[reflect(trusted)]
    pub r#type: String,
    /// Its fingerprint, in hexadecimal.
    #[reflect(trusted)]
    pub fingerprint: String,
}

/// The fingerprint of the world.
#[t3dd_command::command_result]
#[reflect(name = "world.get_fingerprint_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct FingerprintResult {
    /// The fingerprint, in hexadecimal.
    #[reflect(trusted)]
    pub fingerprint: String,
    /// The fingerprints by type, in the order of their stable names.
    pub components: Vec<FingerprintRow>,
}

/// The arguments of `world.random.set`.
#[t3dd_command::command_args]
#[reflect(name = "world.random_set_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RandomSetArgs {
    /// The seed of the world, 128 bits in hexadecimal.
    #[reflect(length(1..=SEED_TEXT_CHARS), pattern = "^[0-9a-f]+$")]
    pub seed: String,
}

/// The seed set, and the seed it replaced: `world.random.set` with `seed_before` puts it back.
#[t3dd_command::command_result]
#[reflect(name = "world.random_set_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RandomSetResult {
    /// The seed now, in hexadecimal.
    #[reflect(trusted)]
    pub seed: String,
    /// The seed before, in hexadecimal: zero for a world whose seed was never set.
    #[reflect(trusted)]
    pub seed_before: String,
}

/// What `world.types.reload` did.
#[t3dd_command::command_result]
#[reflect(name = "world.types_reload_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TypesReloadResult {
    /// Whether the types took new keys: false when the freeze is the one the world has.
    pub rekeyed: bool,
    /// The types of the world, kept at their new keys.
    pub types: u32,
    /// The archetypes kept.
    pub archetypes: u32,
    /// The records of the structure log written again at the new keys.
    pub log_records: u64,
    /// Whether the reload was left to the service of a running host, which gives the new keys
    /// out of the frame: `world.status` says it waiting, then its outcome, and the event
    /// `world.types_reloaded` says it. Always false until the service of the reload
    /// (`frame-regel`) is written: a running host refuses the reload (`ecs.binding_open`).
    pub scheduled: bool,
}

// ----- state of the world --------------------------------------------------------------------

/// The outcome of the last reload of the types done by the service, refusal included.
#[t3dd_command::command_result]
#[reflect(name = "world.types_reload_outcome", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct TypesReloadOutcomeRow {
    /// The number of the call that asked it; 0 for a reload no call asked.
    pub invocation: u64,
    /// Whether the types took new keys.
    pub rekeyed: bool,
    /// The types kept at their new keys.
    pub types: u32,
    /// The archetypes kept.
    pub archetypes: u32,
    /// The records of the structure log written again at the new keys.
    pub log_records: u64,
    /// The code of the refusal; empty when the reload was done.
    #[reflect(trusted)]
    pub refused: String,
}

/// What `world.status` reads of the world: its sizes, its memory, its version, its counters
/// since it was made, and what waits.
#[t3dd_command::command_result]
#[reflect(name = "world.status_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct WorldStatusResult {
    /// The identity of the world in its process.
    pub world: u64,
    /// The live entities.
    pub entities: u32,
    /// The handles reserved, their entity not created yet.
    pub reserved: u32,
    /// The archetypes.
    pub archetypes: u32,
    /// The chunks, used or kept in reserve.
    pub chunks: u64,
    /// The bytes the world holds.
    pub resident_bytes: u64,
    /// The size of a chunk (`ecs.chunk.target_bytes`).
    pub chunk_target_bytes: u32,
    /// Whether the size of a chunk was drawn from the first-level cache read on the machine.
    pub chunk_rule_read_the_cache: bool,
    /// The stable identities indexed.
    pub identities: u64,
    /// The identities refused.
    pub identities_refused: u64,
    /// The changes refused for a reference to an entity too deep in a value.
    pub values_refused: u64,
    /// The shares of the storage held by nodes.
    pub storage_shares: u32,
    /// Whether a binding of the storage is open.
    pub storage_binding_open: bool,
    /// The bytes kept after the last trim where memory never returns to the system.
    pub trim_kept_bytes: u64,
    /// The values of the keyed stores.
    pub keyed_values: u64,
    /// The pairs of the links between entities.
    pub links: u64,
    /// The current version of the world.
    pub version: u64,
    /// The gaps of the structure log met by its readers.
    pub log_gaps: u64,
    /// The steps whose segment of the log alone passed `ecs.log.max_bytes`.
    pub log_oversized_steps: u64,
    /// The deferred changes refused.
    pub deferred_refused: u64,
    /// The changes of an entity of another machine refused.
    pub authority_refused: u64,
    /// The records refused because their system said no row.
    pub rows_unsaid: u64,
    /// The first system whose records were refused so; empty while none was.
    #[reflect(trusted)]
    pub rows_unsaid_first: String,
    /// The groups of creation batches bigger than their bound, applied alone.
    pub oversized_groups: u64,
    /// The batches of the world that went past their part of the step.
    pub world_batch_over_budget: u64,
    /// The events lost by their readers, summed (`world.event.list` gives each).
    pub events_lost: u64,
    /// The bytes of the rows left empty in the last chunks.
    pub tail_empty_bytes: u64,
    /// The bytes of the columns of the chunks that hold rows.
    pub chunk_used_bytes: u64,
    /// The times the rows left empty passed their warning, each said in the journal.
    pub tail_fragmented_warnings: u64,
    /// The settings of the world given and not yet taken, by name (`facts` for the facts of
    /// the machine).
    #[reflect(trusted)]
    pub rules_waiting: Vec<String>,
    /// The mode of authority that waits for the graph bound to be let go; empty when none.
    #[reflect(trusted)]
    pub authority_check_waiting: String,
    /// Whether a reload of the types was asked and waits for the service.
    pub types_waiting: bool,
    /// The outcome of the last reload of the types; absent before the first.
    pub last_types_reload: Option<TypesReloadOutcomeRow>,
}

/// The arguments of `world.event.list`.
#[t3dd_command::command_args]
#[reflect(name = "world.event_list_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventListArgs {
    /// Only the types of events of this module; every one when absent.
    #[reflect(length(1..=TYPE_TEXT_MAX))]
    pub module: Option<String>,
    /// Where the page starts: the `next` of the page before; the first type when absent.
    pub cursor: Option<u32>,
    /// The types at most; `command.list_limit` when 0 or absent, at most
    /// `command.list_limit_max`.
    #[reflect(range(0..=PAGE_MAX), unit = "count(items)")]
    pub limit: u32,
}

/// One reader of a type of event.
#[t3dd_command::command_result]
#[reflect(name = "world.event_reader_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventReaderRow {
    /// Its name: the system that reads.
    #[reflect(trusted)]
    pub name: String,
    /// The events it lost.
    pub lost: u64,
}

/// One declared type of event.
#[t3dd_command::command_result]
#[reflect(name = "world.event_row", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventRow {
    /// Its stable name.
    #[reflect(trusted)]
    pub name: String,
    /// Its module.
    #[reflect(trusted)]
    pub module: String,
    /// The bytes of one event.
    pub bytes: u64,
    /// Whether it is an event of presentation.
    pub presentation: bool,
    /// The steps its queues keep.
    pub steps_kept: u32,
    /// The events of each queue kept, from the oldest.
    pub queued: Vec<u64>,
    /// Its readers, with their losses.
    pub readers: Vec<EventReaderRow>,
}

/// The declared types of events: a page.
#[t3dd_command::command_result]
#[reflect(name = "world.event_list_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventListResult {
    /// The types, in the order of their declarations.
    pub events: Vec<EventRow>,
    /// Where the next page starts: the cursor of the next call; none on the last.
    pub next: Option<u32>,
}

/// The arguments of `world.event.read`.
#[t3dd_command::command_args]
#[reflect(name = "world.event_read_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventReadArgs {
    /// The type of event, by stable name.
    #[reflect(length(1..=TYPE_TEXT_MAX))]
    pub r#type: String,
    /// The number of the first event wanted: the `next` of the call before; the oldest kept
    /// when absent.
    pub cursor: Option<u64>,
    /// The events at most; `command.list_limit` when 0 or absent, at most
    /// `command.list_limit_max`.
    #[reflect(range(0..=PAGE_MAX), unit = "count(events)")]
    pub limit: u32,
}

/// One event kept by the world.
#[t3dd_command::command_result]
#[reflect(name = "world.event_kept", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventKept {
    /// Its number among the events of its type, since the world was made.
    pub number: u64,
    /// The step of the track it is of.
    pub step: u64,
    /// Its rank among the events of its type of that step, from zero.
    pub rank: u64,
    /// Its value; absent when it has no JSON (a number that is not finite).
    pub value: ValueText,
}

/// The events read, nothing taken from the systems that read them.
#[t3dd_command::command_result]
#[reflect(name = "world.event_read_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventReadResult {
    /// The events, from the oldest.
    pub events: Vec<EventKept>,
    /// The `cursor` of the next call: the number after the last event read.
    pub next: u64,
    /// The events from `cursor` on the world no longer keeps; 0 without a cursor.
    pub lost: u64,
}

/// The arguments of `world.event.add`.
#[t3dd_command::command_args]
#[reflect(name = "world.event_add_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct EventAddArgs {
    /// The type of event, by stable name.
    #[reflect(length(1..=TYPE_TEXT_MAX))]
    pub r#type: String,
    /// The value, a JSON of the type: the starting value of the type when absent, and for each
    /// field it does not name.
    pub value: ValueText,
}
