//! The overrides of an instance and of the variants of a composition (docs/design/scene.md
//! §3.9): read from their tables, aimed at the final identity of their target, decoded
//! through the reader of the format — the version of the type they carry brings them up by
//! the same migration steps — and said when they cannot apply. Nothing is ever dropped: an
//! override that does not apply stays in its document, listed with why.

use t3dd_base::{FieldPath, StableId};
use t3dd_ecs::{ComponentKey, DetachedColumn, FrozenTypes};
use t3dd_reflect::{FieldDesc, Reflect, TypeDesc, TypeKind};

use crate::document::{DocumentKey, OverrideTable};
use crate::format::syntax::scalars::write_key;
use crate::format::{KeptBlock, ObjectHead, RecordSink, SceneError};
use crate::identity::derived_id;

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
    /// A change this version does not apply yet (a new parent): kept as written.
    Unsupported,
    /// Its table or its value cannot be read: kept as written.
    Unreadable,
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
    /// The canonical text of `value`, or of `add`.
    pub(crate) value: Option<&'t str>,
    pub(crate) kind: Option<OverrideKind>,
}

/// Reads the texts of the override `table`. `kind` is `None` when the table says
/// no change this version knows, or says one without what it needs.
pub(crate) fn read_override(table: OverrideTable<'_>) -> OverrideTexts<'_> {
    let component = table.text("component");
    let field = table.text("field");
    let (kind, value) = if let Some(value) = table.value("value") {
        (
            (component.is_some() && field.is_some()).then_some(OverrideKind::Field),
            Some(value),
        )
    } else if let Some(added) = table.value("add") {
        (component.map(|_| OverrideKind::AddComponent), Some(added))
    } else if table.value("remove") == Some("true") {
        let kind = match component {
            Some(_) => OverrideKind::RemoveComponent,
            None => OverrideKind::RemoveObject,
        };
        (Some(kind), None)
    } else if table.text("parent").is_some() {
        (Some(OverrideKind::Parent), None)
    } else {
        (None, None)
    };
    OverrideTexts {
        target: table.text("target"),
        component,
        field,
        value,
        kind,
    }
}

/// The final identity of the target `target` (`"<J>/<origin>"`) of an override whose instance
/// lies at the end of `chain` (origin identities from the document resolved): `None` for a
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
    last.map(|origin| derived_id(scratch, origin))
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
