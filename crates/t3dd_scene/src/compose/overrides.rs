//! The overrides of an instance and of the variants of a composition (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/004-identites-compositions-et-documents.md
//! §3.9): read from their tables, aimed at the final identity of their target, decoded
//! through the reader of the format — the version of the type they carry brings them up by
//! the same migration steps — and said when they cannot apply. Nothing is ever dropped: an
//! override that does not apply stays in its document, listed with why.

use core::num::NonZeroU32;

use t3dd_base::{FieldPath, RawHandle, StableId};
use t3dd_ecs::{ComponentKey, DetachedColumn, FrozenTypes};
use t3dd_reflect::{FieldDesc, Reflect, TypeDesc, TypeKind, ValueKind, resolve_mut};

use crate::compose::resolution::final_id;
use crate::document::values::{Level, ValueReader};
use crate::document::{DocumentKey, OverrideTable};
use crate::format::syntax::scalars::write_key;
use crate::format::syntax::tree::{ADD, COMPONENT, FIELD, PARENT, REMOVE, TARGET, VALUE};
use crate::format::syntax::value::{NodeKind, ROOT, ValueTree, WalkFrame};
use crate::format::syntax::{SourceTree, TableKind};
use crate::format::{ComponentWriter, EntityIds, KeptBlock, ObjectHead, RecordSink, SceneError};
use crate::migrate::{BlockValue, MigrationRegistry};

// No index: the one of the syntax tree.
pub(crate) use crate::format::syntax::value::NONE;

/// What an override changes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OverrideKind {
    /// A field of a component (`value`).
    Field,
    /// A component added (`add`, a table of its fields).
    AddComponent,
    /// A component removed (`remove = true`, with `component`).
    RemoveComponent,
    /// The object removed, with everything under it (`remove = true`, without `component`).
    RemoveObject,
    /// The parent changed (`parent`).
    Parent,
}

/// Why an override does not apply.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OrphanReason {
    /// No object of the source has its target any more.
    TargetMissing,
    /// Its target is removed by a stronger override.
    TargetRemoved,
    /// Its target has no component of its type.
    ComponentMissing,
    /// The type of its component has no field of its path.
    FieldMissing,
    /// The new parent of a `parent` override is no object of the instance
    /// (`004-identites-compositions-et-documents.md` A21.2 (a)):
    /// the object stays under its parent of the source.
    ParentMissing,
    /// The new parent is removed by a stronger override (`004-identites-compositions-et-documents.md` A21.2 (b)).
    ParentRemoved,
    /// The new parent is no object of the composition of the instance, but an object of the
    /// resolution all the same (`004-identites-compositions-et-documents.md` A21.2 (f), point 8 (a)): an object of the host
    /// document named by its identity, one it added under the instance among them; or an
    /// object of another instance, its chain written from that instance or from an instance
    /// above it. A chain that names no object of the resolution is `ParentMissing`.
    ParentOutside,
}

/// Whether an override applies.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OverrideState {
    /// It applies.
    Applied,
    /// Its target is gone: kept, listed, applied again when it comes back.
    Orphaned(OrphanReason),
    /// Its target, or an object above it, is deferred: it waits, and applies when the
    /// target is projected. Neither applied nor orphaned.
    Deferred,
    /// A whole component added or removed by a stronger override replaces the field it sets:
    /// kept, without effect while that override stays.
    Superseded,
    /// The source of its instance is not open: kept until it is.
    SourceMissing,
    /// Its table or its value cannot be read: kept as written.
    Unreadable,
    /// A `parent` override that would close a cycle, the last in the order of application:
    /// (`004-identites-compositions-et-documents.md` A21.2 (e), point 8 (c)): kept without effect, said.
    Cycle,
}

/// A range of the texts of a resolution.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Span {
    pub(crate) start: u32,
    pub(crate) end: u32,
}

/// An override, met by the resolution.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OverrideEntry {
    /// The instance whose override it is: an object of the resolution.
    pub(crate) owner: u32,
    /// The document it is written in: the instance's, or the composition's for a variant.
    pub(crate) document: u32,
    /// The depth of its instance: the count of instances from the document resolved down to
    /// it, itself included. A deeper override is weaker.
    pub(crate) level: u32,
    /// Whether it comes from the variant the instance chooses: weaker than the instance's.
    pub(crate) variant: bool,
    /// The final identity of its target.
    pub(crate) target_id: StableId,
    pub(crate) target: Span,
    pub(crate) component: Span,
    pub(crate) field: Span,
    pub(crate) value: Span,
    pub(crate) kind: OverrideKind,
    pub(crate) state: OverrideState,
    /// The type of its component, once decoded or named.
    pub(crate) key: Option<ComponentKey>,
    /// The row of its decoded value in the column of its type.
    pub(crate) row: u32,
    /// The path of its field in the value, by ranks.
    pub(crate) path: FieldPath,
    /// The next override of the same target, while targets are matched.
    pub(crate) next: u32,
    /// Its rank among the overrides its table is written with: those of its instance, or
    /// those of its variant.
    pub(crate) table: u32,
    /// For a `parent` override, the final identity of the new parent: the object its chain
    /// names from the instance, or the instance itself for an empty chain.
    pub(crate) parent: Option<StableId>,
}

/// A view of an override of a resolution.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct OverrideView<'r> {
    /// The final identity of the instance whose override it is.
    pub owner: StableId,
    /// The document it is written in.
    pub document: DocumentKey,
    /// Whether it comes from the variant the instance chooses.
    pub from_variant: bool,
    /// Its target, as written: the chain of origin identities from its instance.
    pub target: &'r str,
    /// The final identity of its target, from its instance.
    pub target_id: StableId,
    /// The component it names, as written (`<type>@<version>`); empty when none.
    pub component: &'r str,
    /// The field it names; empty when none.
    pub field: &'r str,
    /// What it changes.
    pub kind: OverrideKind,
    /// Whether it applies.
    pub state: OverrideState,
}

/// The texts of an override table, as read.
pub(crate) struct OverrideTexts<'t> {
    pub(crate) target: Option<&'t str>,
    pub(crate) component: Option<&'t str>,
    pub(crate) field: Option<&'t str>,
    /// The canonical text of `value`, or of `add`; the chain of the new parent of a `parent`
    /// override.
    pub(crate) value: Option<&'t str>,
    pub(crate) kind: Option<OverrideKind>,
}

/// Reads the texts of the override `table`. `kind` is `None` when the table says
/// no change this version knows, or says one without what it needs.
pub(crate) fn read_override(table: OverrideTable<'_>) -> OverrideTexts<'_> {
    let component = table.text(COMPONENT);
    let field = table.text(FIELD);
    let (kind, value) = if let Some(value) = table.value(VALUE) {
        (
            (component.is_some() && field.is_some()).then_some(OverrideKind::Field),
            Some(value),
        )
    } else if let Some(added) = table.value(ADD) {
        (component.map(|_| OverrideKind::AddComponent), Some(added))
    } else if table.value(REMOVE) == Some("true") {
        let kind = match component {
            Some(_) => OverrideKind::RemoveComponent,
            None => OverrideKind::RemoveObject,
        };
        (Some(kind), None)
    } else if let Some(parent) = table.text(PARENT) {
        // The chain of the new parent, read where a value would be.
        (Some(OverrideKind::Parent), Some(parent))
    } else {
        (None, None)
    };
    OverrideTexts {
        target: table.text(TARGET),
        component,
        field,
        value,
        kind,
    }
}

/// Reads the texts of the table `table` of an object a delta removes (`[[removed]]`).
pub(crate) fn read_removal(table: OverrideTable<'_>) -> OverrideTexts<'_> {
    OverrideTexts {
        target: table.text(TARGET),
        component: None,
        field: None,
        value: None,
        kind: Some(OverrideKind::RemoveObject),
    }
}

/// The final identity of the target `target` (`"<J>/<origin>"`) of an override whose instance
/// lies at the end of `chain` (origin identities from the document resolved), or under no
/// instance, as those of a delta, for an empty chain: `None` for a
/// text that is no chain of identities. `scratch` is a buffer of the caller.
pub(crate) fn target_id(
    chain: &[StableId],
    target: &str,
    scratch: &mut Vec<StableId>,
) -> Option<StableId> {
    scratch.clear();
    scratch.extend_from_slice(chain);
    let mut last = None;
    for part in target.split('/') {
        scratch.extend(last);
        last = Some(StableId::parse(part).ok()?);
    }
    last.map(|origin| final_id(scratch, origin))
}

/// The field `field` (names separated by `.`) of a value of `desc` as a block writes it,
/// into `out`: a step into a tuple of one field takes no name, the format writing that field
/// alone (`003-architecture-format-et-migration.md` A14.4, `004-identites-compositions-et-documents.md` A16.13). `false`, `out` to be ignored, when
/// nothing changes or a name is not the type's.
pub(crate) fn written_field(desc: &'static TypeDesc, field: &str, out: &mut String) -> bool {
    out.clear();
    let mut current = desc;
    let mut changed = false;
    for name in field.split('.') {
        if !matches!(current.kind, TypeKind::Struct | TypeKind::Tuple) {
            return false;
        }
        let Some(found) = current
            .field_rank(name)
            .and_then(|rank| current.fields.get(rank))
        else {
            return false;
        };
        if current.is_wrapper() {
            changed = true;
        } else {
            if !out.is_empty() {
                out.push('.');
            }
            out.push_str(name);
        }
        current = found.type_desc();
    }
    changed && !out.is_empty()
}

/// The path, by ranks, of the field `field` (names separated by `.`) in a value of `desc`:
/// through the fields of structures and tuples; `None` for a name the type does not have, or
/// a path through anything else.
pub(crate) fn field_path(desc: &'static TypeDesc, field: &str) -> Option<FieldPath> {
    let mut path = FieldPath::EMPTY;
    let mut current = desc;
    for name in field.split('.') {
        if !matches!(current.kind, TypeKind::Struct | TypeKind::Tuple) {
            return None;
        }
        let rank = current.field_rank(name)?;
        let found: &FieldDesc = current.fields.get(rank)?;
        path.push(u32::try_from(rank).ok()?).ok()?;
        current = found.type_desc();
    }
    Some(path)
}

/// The identity of the object that carries the override at `rank` in the text decoded.
pub(crate) fn decode_id(rank: usize) -> StableId {
    StableId::from_parts(0, rank as u64 + 1)
}

/// Writes into `out` the object that carries the value of an override, an item of the list
/// `object = [ … ]` of the header: an object of its own, its component written inline, the
/// field alone (`value`) or the table added (`add`).
pub(crate) fn write_decode_item(
    rank: usize,
    kind: OverrideKind,
    component: &str,
    field: &str,
    value: &str,
    out: &mut String,
) {
    let mut id = [0_u8; t3dd_base::STABLE_ID_TEXT_BYTES];
    decode_id(rank).write_text(&mut id);
    out.push_str("{ id = \"");
    out.push_str(core::str::from_utf8(&id).unwrap_or_default());
    out.push_str("\", ");
    write_key(component, out);
    out.push_str(" = ");
    if kind == OverrideKind::AddComponent {
        out.push_str(value);
    } else {
        out.push_str("{ ");
        for (rank, name) in field.split('.').enumerate() {
            if rank > 0 {
                out.push('.');
            }
            write_key(name, out);
        }
        out.push_str(" = ");
        out.push_str(value);
        out.push_str(" }");
    }
    out.push_str(" },\n");
}

/// The sink of the decoding of the overrides: each value in the column of its type, each
/// refusal said on its override.
pub(crate) struct DecodeSink<'a> {
    pub(crate) overrides: &'a mut [OverrideEntry],
    pub(crate) values: &'a mut Vec<Option<Box<dyn DetachedColumn>>>,
    pub(crate) types: &'a FrozenTypes,
    pub(crate) current: Option<usize>,
}

impl DecodeSink<'_> {
    fn entry(&mut self) -> Option<&mut OverrideEntry> {
        self.overrides.get_mut(self.current?)
    }
}

impl RecordSink for DecodeSink<'_> {
    fn object(&mut self, head: &ObjectHead<'_>) -> Result<(), SceneError> {
        self.current = usize::try_from(head.id.rank())
            .ok()
            .and_then(|rank| rank.checked_sub(1));
        Ok(())
    }

    fn component(&mut self, key: ComponentKey, value: &dyn Reflect) -> Result<(), SceneError> {
        let index = usize::from(key.raw());
        if self.values.len() <= index {
            self.values.resize_with(index + 1, || None);
        }
        let row = match self.values.get_mut(index) {
            Some(slot) => {
                if slot.is_none() {
                    *slot = self.types.decl(key).ok().map(|decl| decl.detached());
                }
                slot.as_mut().map(|column| column.push_reflected(value))
            }
            None => None,
        };
        if let Some(entry) = self.entry() {
            match row {
                Some(Ok(row)) => {
                    entry.key = Some(key);
                    entry.row = row;
                }
                _ => entry.state = OverrideState::Unreadable,
            }
        }
        Ok(())
    }

    fn kept_block(&mut self, _block: &KeptBlock<'_>) {
        if let Some(entry) = self.entry() {
            entry.state = OverrideState::Unreadable;
        }
    }

    fn end_object(&mut self) {
        self.current = None;
    }

    fn unknown_field(
        &mut self,
        _component: ComponentKey,
        _path: &FieldPath,
        _name: &str,
        _text: &str,
    ) {
        if let Some(entry) = self.entry() {
            entry.state = match entry.kind {
                OverrideKind::Field => OverrideState::Orphaned(OrphanReason::FieldMissing),
                _ => OverrideState::Unreadable,
            };
        }
    }
}

/// The buffers that follow the field of an override through the migration steps of its type:
/// two blocks, kept from one override to the next.
#[derive(Default)]
pub(crate) struct FieldProbe {
    /// The block that holds the field alone, its value as written.
    with_field: ValueTree,
    /// The block that holds nothing: what the steps add by themselves. Kept for the type,
    /// the versions and the steps it was made for (`004-identites-compositions-et-documents.md` A16.9), its node `NONE`
    /// when a step refused it.
    empty: ValueTree,
    empty_node: u32,
    empty_type: String,
    empty_for: Option<(u32, u32, u64)>,
    value: String,
    /// The node of the field followed in `with_field`, and the stack its value is written
    /// with.
    leaf: u32,
    walk: Vec<WalkFrame>,
}

impl FieldProbe {
    /// Writes into `out` the value of the field `migrated_field` last found, as the steps
    /// left it: the value an override of an older version has at the version of the build.
    pub(crate) fn write_found(&mut self, out: &mut String) {
        out.clear();
        // What a step set aside is not the field's any more: left out.
        self.with_field
            .write_value_with(self.leaf, true, true, &mut self.walk, out);
    }
}

/// The name, in the version `to` of the type `type_name`, of the field `field` (names
/// separated by `.`) an override wrote at the version `from`, with the value `value`, into
/// `out` (emptied first) (`004-identites-compositions-et-documents.md` A15.9). The field, alone in a block, goes through the
/// steps of the type, as the reader takes a block; what the steps add to a block that holds
/// nothing is set apart; what is left is the field, where the steps put it. Three outcomes:
/// `Found`, its name in `out`; `Gone`, a step took the field away or set it aside, and the
/// override is orphaned whatever the type has of that name now; `Unknown`, it is not
/// followed — a step refuses, a step of an object needs the other blocks, the path is lost
/// — and the name written stays.
pub(crate) fn migrated_field(
    migrations: &MigrationRegistry,
    type_name: &str,
    (from, to): (u32, u32),
    (field, value): (&str, &str),
    probe: &mut FieldProbe,
    out: &mut String,
) -> Followed {
    out.clear();
    let mut parts = field.split('.');
    let Some(first) = parts.next() else {
        return Followed::Unknown;
    };
    // The rest of the path, as inline tables around the value.
    probe.value.clear();
    let mut depth = 0;
    for part in parts.clone() {
        probe.value.push_str("{ ");
        write_key(part, &mut probe.value);
        probe.value.push_str(" = ");
        depth += 1;
    }
    probe.value.push_str(value);
    for _ in 0..depth {
        probe.value.push_str(" }");
    }
    let Some(with_field) = migrated_probe(
        migrations,
        type_name,
        (from, to),
        Some((first, &probe.value)),
        &mut probe.with_field,
    ) else {
        return Followed::Unknown;
    };
    let made_for = Some((from, to, migrations.stamp()));
    if probe.empty_for != made_for || probe.empty_type != type_name {
        probe.empty_node =
            migrated_probe(migrations, type_name, (from, to), None, &mut probe.empty)
                .unwrap_or(NONE);
        probe.empty_type.clear();
        probe.empty_type.push_str(type_name);
        probe.empty_for = made_for;
    }
    let empty = probe.empty_node;
    let tree = &probe.with_field;
    let added = |key: &str| empty != NONE && probe.empty.find(empty, key).is_some();
    let mut found = NONE;
    let mut count = 0;
    for child in tree.children(with_field) {
        if !tree.is_set_aside(child) && !added(tree.key(child)) {
            count += 1;
            found = child;
        }
    }
    if count == 0 {
        // The steps took the field away, or set it aside: the type has it no more.
        return Followed::Gone;
    }
    if count > 1 {
        // Two fields left: the one of the name written, when it is one of them.
        match tree.find(with_field, first) {
            Some(child) if !tree.is_set_aside(child) => found = child,
            _ => return Followed::Unknown,
        }
    }
    out.push_str(tree.key(found));
    let mut at = found;
    for part in parts {
        let mut children = tree.children(at).filter(|&child| !tree.is_set_aside(child));
        let only = match (children.next(), children.next()) {
            (Some(child), None) => Some(child),
            _ => None,
        };
        let Some(next) = tree.find(at, part).or(only) else {
            out.clear();
            return Followed::Unknown;
        };
        out.push('.');
        out.push_str(tree.key(next));
        at = next;
    }
    probe.leaf = at;
    Followed::Found
}

/// What the steps of a type did with the field of an override.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Followed {
    /// Found under the name `migrated_field` wrote.
    Found,
    /// Taken away by a step: the override is orphaned, whatever the type has of that name.
    Gone,
    /// Not followed: the name written stays.
    Unknown,
}

/// Fills `tree` with one block of `type_name` at the version `from`, holding the field
/// `field` with its value, or nothing, and brings it to `to` by the steps of a block; the
/// node of the block, `None` when a step refuses.
fn migrated_probe(
    migrations: &MigrationRegistry,
    type_name: &str,
    (from, to): (u32, u32),
    field: Option<(&str, &str)>,
    tree: &mut ValueTree,
) -> Option<u32> {
    tree.clear();
    let key = tree.store_block_key(type_name, from);
    let node = tree.add(ROOT, key, NodeKind::Table);
    let mut block = BlockValue::new(tree, node);
    if let Some((name, value)) = field {
        block.set_value(name, value).ok()?;
    }
    migrations
        .migrate_block(&mut block, type_name, from, to)
        .ok()?;
    Some(node)
}

/// The identity every reference of a default value is written as: no object; only the field
/// of the path is taken from that value, and `override_names` reads that field alone.
const PLACEHOLDER_ID: StableId = StableId::from_bits(0);

/// The reference an empty optional reference at the end of a path is filled with, so that
/// the default value writes: replaced by the value of the override in the text.
const PLACEHOLDER_HANDLE: RawHandle = RawHandle::new(0, NonZeroU32::MIN);

/// The text a field through a tuple of several fields is decoded from
/// (`004-identites-compositions-et-documents.md` A16.14):
/// the format writes such a tuple whole, as a list, so its other ranks are written at
/// their default and only the field of the path is taken. The buffers are kept from one
/// text to the next.
#[derive(Default)]
pub(crate) struct TupleText {
    writer: ComponentWriter,
    tree: SourceTree,
    reader: ValueReader,
    steps: Vec<u32>,
    /// The value of the first field of the path, the value of the override inside.
    pub(crate) value: String,
}

/// Any reference written as one placeholder identity: the default value a text is made
/// from names nothing, and only the field of the path is taken from it.
struct AnyEntity;

impl EntityIds for AnyEntity {
    fn handle_of(&mut self, _id: StableId) -> Option<RawHandle> {
        None
    }

    fn id_of(&self, _handle: RawHandle) -> Option<StableId> {
        Some(PLACEHOLDER_ID)
    }
}

impl TupleText {
    /// When the path of `field` in a value of `desc` goes through a tuple of several fields:
    /// writes into `value` the value of its first field, the default of the type with the
    /// text `value` at the end of the path, and gives the name of that first field. `None`
    /// for another path, or one whose default cannot be written (an empty optional value
    /// beside the field, which the format cannot write in a list).
    pub(crate) fn make(
        &mut self,
        desc: &'static TypeDesc,
        field: &str,
        value: &str,
    ) -> Option<&'static str> {
        let mut current = desc;
        let mut through = false;
        for name in field.split('.') {
            let found = current
                .field_rank(name)
                .and_then(|rank| current.fields.get(rank))?;
            through |= current.kind == TypeKind::Tuple && !current.is_wrapper();
            current = found.type_desc();
        }
        if !through {
            return None;
        }
        let path = field_path(desc, field)?;
        // The default of the type, its field filled: an empty optional value is no text in a
        // list. A reference has no starting value: a placeholder, replaced below.
        let mut component = (desc.default_value?)();
        let leaf = resolve_mut(&mut *component, &path).ok()?;
        if leaf.type_desc().value_kind == ValueKind::Optional
            && leaf.item_count() == 0
            && leaf.resize_items(1).is_err()
        {
            leaf.set_from(&PLACEHOLDER_HANDLE).ok()?;
        }
        self.tree.clear();
        self.tree.begin_object(PLACEHOLDER_ID);
        let written = self
            .writer
            .write_component(&*component, &AnyEntity, &mut self.tree);
        self.tree.end_object();
        written.ok()?;
        self.steps.clear();
        self.steps.extend(path.steps());
        let (&first, rest) = self.steps.split_first()?;
        let first = desc.fields.get(first as usize)?;
        let tree = &self.tree;
        let text = tree.objects().first().and_then(|object| {
            let table = tree
                .tables(object)
                .iter()
                .find(|table| table.kind() == TableKind::Component)?;
            tree.entry(table, first.name).map(|entry| tree.value(entry))
        })?;
        let node = self.reader.read_value(text)?;
        self.value.clear();
        let level = Level::of_field(first);
        write_replacing(
            &mut self.reader,
            (node, level),
            rest,
            value,
            &mut self.value,
        )
        .then_some(first.name)
    }
}

/// Writes into `out` the value at `node`, of `level`, with the value at the end of the
/// ranks `steps` written `value`: through a structure, only that field; through a tuple of
/// one field, that field; through a tuple of several, every rank, the others as they are.
/// `false` for a step through anything else.
fn write_replacing(
    reader: &mut ValueReader,
    (node, level): (u32, Level),
    steps: &[u32],
    value: &str,
    out: &mut String,
) -> bool {
    let Some((&step, rest)) = steps.split_first() else {
        out.push_str(value);
        return true;
    };
    let Level::Value(desc, _, _) = ValueReader::skip_optional(level) else {
        return false;
    };
    match desc.kind {
        TypeKind::Struct => {
            let (Some(field), Some(inner)) = (
                desc.fields.get(step as usize),
                reader.enter(node, level, step),
            ) else {
                return false;
            };
            out.push_str("{ ");
            write_key(field.name, out);
            out.push_str(" = ");
            let written = write_replacing(reader, inner, rest, value, out);
            out.push_str(" }");
            written
        }
        TypeKind::Tuple if desc.is_wrapper() => reader
            .enter(node, level, step)
            .is_some_and(|inner| write_replacing(reader, inner, rest, value, out)),
        TypeKind::Tuple => {
            out.push('[');
            // True only once the rank of the path is met and written.
            let mut replaced = false;
            let count = reader.inner(node, level).count();
            for at in 0..count {
                let Some(inner) = reader.inner(node, level).nth(at) else {
                    return false;
                };
                if at > 0 {
                    out.push_str(", ");
                }
                if inner.step == step {
                    if !write_replacing(reader, (inner.node, inner.level), rest, value, out) {
                        return false;
                    }
                    replaced = true;
                } else {
                    reader.write(inner.node, out);
                }
            }
            out.push(']');
            replaced
        }
        _ => false,
    }
}
