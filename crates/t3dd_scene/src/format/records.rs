//! The reading of the meaning of a scene file (docs/design/scene.md §3.4 to §3.6, §3.12):
//! the records of its objects, given to the caller's sink — the document in edit mode, the
//! creation batches of the world in play mode.
//!
//! One block at a time. Its pieces are read once (`toml_parser`), and kept as they come, so
//! that nothing is read twice. A component block at the version of the code goes **straight
//! to the reader of values** of the reflection, event by event, into a value kept per type
//! from one object to the next: no tree, and the buffers of the reading kept from block to
//! block (the reader of values itself takes its frames anew for each value: it offers no
//! reuse). This runs in the background jobs of a loading, never in a frame. Only what needs a tree
//! pays for one: the keys of the object, its overrides, tracks and metadata, and a block to
//! migrate, which goes through its declared steps before the same reader. What the code does
//! not know is kept **byte for byte** and said: a block of an absent module, of a retired
//! type, more recent than the code, without its migration, or with an invalid value.
//!
//! A block written in a shape the direct reading does not follow — a dotted key or a
//! sub-table inside a component, two objects in one block — or whose migration is a step of
//! the whole object, is read again from its kept pieces through a tree, with the same
//! result; then the blocks kept are written in canonical text.

use core::ops::Range;

use t3dd_base::{ErrorCode, FieldPath, StableId};
use t3dd_ecs::{ComponentKey, EcsError, FrozenTypes};
use t3dd_reflect::{
    FieldDesc, FieldFlags, NameRule, ReadError, Reflect, ReflectReader, TextSpan, TypeDesc,
    UnknownFields, UnknownSink, ValueEvent, ValueKind, copy_value,
};

use crate::format::codes;
use crate::format::error::{ParseProblem, SceneError, SourceSpot};
use crate::format::remarks::Remarks;
use crate::format::syntax::events::{DriveMode, KeyPath, Piece, PieceSink};
use crate::format::syntax::position::spot_at;
use crate::format::syntax::read::{
    Flush, SyntaxReader, component_key, copy_comments, parse_failure,
};
use crate::format::syntax::scalars::write_key;
use crate::format::syntax::value::{NONE, NodeKind, ROOT, ValueTree, WalkFrame, flag, to_u32};
use crate::format::syntax::{
    Blocks, DocumentClass, DocumentFormat, LoadMode, SourceTree, SyntaxEvent, cut_blocks,
};
use crate::format::translate::{EntityIds, Translator, holds_entities};
use crate::migrate::{BlockValue, MigrationRegistry, ObjectValue, codes as migration_codes};

/// What a reading needs from its host.
pub struct ReadContext<'a> {
    /// The component types of the build, frozen: their stable names, former names, versions.
    pub types: &'a FrozenTypes,
    /// The migration steps of the present modules.
    pub migrations: &'a MigrationRegistry,
    /// The handles of the objects in the world being filled.
    pub entities: &'a mut dyn EntityIds,
}

/// The keys of an object, as read.
#[derive(Clone, Copy, Debug)]
pub struct ObjectHead<'t> {
    /// Its identity.
    pub id: StableId,
    /// Its name, when it has one.
    pub name: Option<&'t str>,
    /// Its parent, when it has one.
    pub parent: Option<StableId>,
    /// Its order key among its siblings (empty when absent).
    pub order: &'t str,
    /// The document it is an instance of.
    pub instance_of: Option<StableId>,
    /// The path hint of that document.
    pub instance_path: Option<&'t str>,
    /// The variant it chooses.
    pub variant: Option<&'t str>,
    /// When it is projected.
    pub load: LoadMode,
    /// Its key in its file of origin.
    pub source_key: Option<&'t str>,
    /// Where it starts.
    pub spot: SourceSpot,
    /// The object alone, by syntax: its keys and their comments, its overrides, tracks and
    /// metadata, in canonical text (its components are given one by one).
    pub syntax: &'t SourceTree,
}

/// Why a block is kept as it is, not read.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum KeptReason {
    /// A component of a module the project does not take.
    ModuleAbsent,
    /// A type its module no longer declares.
    TypeRetired,
    /// A block more recent than the code.
    TooNew,
    /// An older block that no declared step brings to the version of the code.
    MigrationMissing,
    /// A step of its migration refused it.
    MigrationFailed,
    /// A value out of its bounds or of the wrong kind, or a type without a starting value.
    ValueInvalid,
    /// A block that is not TOML, or that breaks the grammar of the format.
    ParseFailed,
}

impl KeptReason {
    /// The code that says it.
    pub fn code(self) -> ErrorCode {
        match self {
            Self::ModuleAbsent => codes::MODULE_MISSING,
            Self::TypeRetired => codes::TYPE_RETIRED,
            Self::TooNew => codes::TYPE_VERSION_TOO_NEW,
            Self::MigrationMissing => codes::MIGRATION_MISSING,
            Self::MigrationFailed => migration_codes::MIGRATION_FAILED,
            Self::ValueInvalid => codes::VALUE_INVALID,
            Self::ParseFailed => codes::PARSE_FAILED,
        }
    }
}

/// A block kept as it is.
#[derive(Clone, Copy, Debug)]
pub struct KeptBlock<'t> {
    /// Why.
    pub reason: KeptReason,
    /// The stable type name it names, as written; empty for a whole block unreadable.
    pub type_name: &'t str,
    /// The version it carries.
    pub version: u32,
    /// Its text: byte for byte, its comments included, as the file has it.
    pub text: &'t str,
    /// Where it starts.
    pub spot: SourceSpot,
}

/// Where a comment of a component read goes.
#[derive(Clone, Copy, Debug)]
pub struct CommentPlace<'t> {
    /// The component.
    pub component: ComponentKey,
    /// The field it is on, by its name as written; `None` for the header of the block.
    pub field: Option<&'t str>,
    /// Whether it ends the line of its element, rather than standing on the line before.
    pub trailing: bool,
}

/// A field absent from blocks of a type, filled with the starting value of its type.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FilledField {
    /// The type.
    pub component: ComponentKey,
    /// The field.
    pub field: &'static str,
    /// The count of blocks it was absent from.
    pub blocks: u32,
}

/// What a reading reports, besides its records.
#[derive(Debug, Default)]
pub struct ReadReport {
    /// What is said, each with its spot: blocks kept, fields unknown, values invalid…
    pub remarks: Remarks,
    /// The objects read.
    pub objects: u32,
    /// The components read.
    pub components: u32,
    /// The blocks kept as they are.
    pub kept: u32,
    /// The blocks brought up to the version of the code.
    pub migrated: u32,
    /// The blocks read under a former name of their type: renames to write.
    pub renamed: u32,
    /// The fields filled, by type and field.
    pub filled: Vec<FilledField>,
}

impl ReadReport {
    /// An empty report.
    pub fn new() -> Self {
        Self::default()
    }

    /// Empties the report, keeping its capacity.
    pub fn clear(&mut self) {
        self.remarks.clear();
        self.objects = 0;
        self.components = 0;
        self.kept = 0;
        self.migrated = 0;
        self.renamed = 0;
        self.filled.clear();
    }

    fn filled(&mut self, component: ComponentKey, field: &'static str) {
        match self
            .filled
            .iter_mut()
            .find(|found| found.component == component && found.field == field)
        {
            Some(found) => found.blocks += 1,
            None => self.filled.push(FilledField {
                component,
                field,
                blocks: 1,
            }),
        }
    }
}

/// Where the records go: the document (edit mode) or the creation batches of the world
/// (play mode). Per object: `object`, then its kept blocks, then for each component its
/// unknown fields, filled fields and comments before the component itself, then
/// `end_object`.
pub trait RecordSink {
    /// The header of the document, by syntax: its format, identity, settings, inclusions,
    /// variants.
    fn header(&mut self, head: &SourceTree) -> Result<(), SceneError> {
        let _ = head;
        Ok(())
    }
    /// An object begins.
    fn object(&mut self, head: &ObjectHead<'_>) -> Result<(), SceneError>;
    /// A component of the object, read and checked.
    fn component(&mut self, key: ComponentKey, value: &dyn Reflect) -> Result<(), SceneError>;
    /// A block of the object kept as it is: unknown, too new, invalid.
    fn kept_block(&mut self, block: &KeptBlock<'_>);
    /// The object ends.
    fn end_object(&mut self);
    /// A field of the next component that its type does not know: its path in the value,
    /// its name, and its value as written.
    fn unknown_field(&mut self, component: ComponentKey, path: &FieldPath, name: &str, text: &str) {
        let _ = (component, path, name, text);
    }
    /// A field of the next component absent from its block, filled with its starting value.
    fn field_filled(&mut self, component: ComponentKey, field: &'static FieldDesc) {
        let _ = (component, field);
    }
    /// A comment of the next component.
    fn comment(&mut self, place: CommentPlace<'_>, text: &str) {
        let _ = (place, text);
    }
}

// ---- the pieces of a block, kept ----

/// A text of a piece: where it lies in the file, or in the buffer of the copies.
#[derive(Clone, Copy, Debug)]
enum TextRef {
    Source(u32, u32),
    Copy(u32, u32),
}

/// An event of a value, kept.
#[derive(Clone, Copy, Debug)]
enum KeptEvent {
    TableStart,
    TableEnd,
    Key(TextRef),
    ListStart,
    ListEnd,
    Int(i64),
    Float(f64),
    Bool(bool),
    Text(TextRef),
    DateTime(TextRef),
}

/// A piece of a block, kept: offsets in the file.
#[derive(Clone, Copy, Debug)]
enum Kept {
    Header {
        path: (u32, u32),
        array: bool,
        start: u32,
        end: u32,
    },
    Entry {
        path: (u32, u32),
        start: u32,
    },
    Value {
        event: KeptEvent,
        start: u32,
        end: u32,
    },
    EntryEnd {
        end: u32,
    },
    Comment {
        text: TextRef,
        start: u32,
        own_line: bool,
    },
}

/// The pieces of the block being read, and the texts they need.
#[derive(Default)]
struct Store {
    pieces: Vec<Kept>,
    copies: String,
    keys: String,
    parts: Vec<(u32, u32)>,
}

impl Store {
    fn clear(&mut self) {
        self.pieces.clear();
        self.copies.clear();
        self.keys.clear();
        self.parts.clear();
    }

    fn text<'a>(&'a self, file: &'a str, text: TextRef) -> &'a str {
        let (source, start, end) = match text {
            TextRef::Source(start, end) => (file, start, end),
            TextRef::Copy(start, end) => (self.copies.as_str(), start, end),
        };
        source.get(start as usize..end as usize).unwrap_or_default()
    }

    fn path(&self, (start, end): (u32, u32)) -> KeyPath<'_> {
        KeyPath::new(
            &self.keys,
            self.parts
                .get(start as usize..end as usize)
                .unwrap_or_default(),
        )
    }

    fn event<'a>(&'a self, file: &'a str, event: KeptEvent) -> SyntaxEvent<'a> {
        match event {
            KeptEvent::TableStart => SyntaxEvent::TableStart,
            KeptEvent::TableEnd => SyntaxEvent::TableEnd,
            KeptEvent::Key(text) => SyntaxEvent::Key(self.text(file, text)),
            KeptEvent::ListStart => SyntaxEvent::ListStart,
            KeptEvent::ListEnd => SyntaxEvent::ListEnd,
            KeptEvent::Int(value) => SyntaxEvent::Int(value),
            KeptEvent::Float(value) => SyntaxEvent::Float(value),
            KeptEvent::Bool(value) => SyntaxEvent::Bool(value),
            KeptEvent::Text(text) => SyntaxEvent::Text(self.text(file, text)),
            KeptEvent::DateTime(text) => SyntaxEvent::DateTime(self.text(file, text)),
        }
    }

    fn piece<'a>(&'a self, file: &'a str, piece: Kept) -> Piece<'a> {
        match piece {
            Kept::Header {
                path,
                array,
                start,
                end,
            } => Piece::Header {
                path: self.path(path),
                array,
                start: start as usize,
                end: end as usize,
            },
            Kept::Entry { path, start } => Piece::Entry {
                path: self.path(path),
                start: start as usize,
            },
            Kept::Value { event, start, end } => Piece::Value {
                event: self.event(file, event),
                start: start as usize,
                end: end as usize,
            },
            Kept::EntryEnd { end } => Piece::EntryEnd { end: end as usize },
            Kept::Comment {
                text,
                start,
                own_line,
            } => Piece::Comment {
                text: self.text(file, text),
                start: start as usize,
                own_line,
            },
        }
    }

    /// Where a piece starts in the file.
    fn start(&self, index: usize) -> u32 {
        match self.pieces.get(index) {
            Some(
                Kept::Header { start, .. }
                | Kept::Entry { start, .. }
                | Kept::Value { start, .. }
                | Kept::Comment { start, .. },
            ) => *start,
            Some(Kept::EntryEnd { end }) => *end,
            None => 0,
        }
    }
}

/// Keeps the pieces the driver gives.
struct Collect<'s> {
    block: &'s str,
    base: usize,
    store: &'s mut Store,
}

impl Collect<'_> {
    /// A text of the block where it lies, or copied when the driver decoded it elsewhere.
    fn text(&mut self, text: &str) -> TextRef {
        let block = self.block.as_ptr().addr();
        let at = text.as_ptr().addr();
        if at >= block && at + text.len() <= block + self.block.len() {
            let start = self.base + (at - block);
            return TextRef::Source(to_u32(start), to_u32(start + text.len()));
        }
        let start = to_u32(self.store.copies.len());
        self.store.copies.push_str(text);
        TextRef::Copy(start, to_u32(self.store.copies.len()))
    }

    fn path(&mut self, path: KeyPath<'_>) -> (u32, u32) {
        let first = to_u32(self.store.parts.len());
        for index in 0..path.len() {
            let start = to_u32(self.store.keys.len());
            self.store.keys.push_str(path.get(index));
            self.store
                .parts
                .push((start, to_u32(self.store.keys.len())));
        }
        (first, to_u32(self.store.parts.len()))
    }
}

impl PieceSink for Collect<'_> {
    fn piece(&mut self, piece: Piece<'_>) {
        let kept = match piece {
            Piece::Header {
                path,
                array,
                start,
                end,
            } => Kept::Header {
                path: self.path(path),
                array,
                start: to_u32(start),
                end: to_u32(end),
            },
            Piece::Entry { path, start } => Kept::Entry {
                path: self.path(path),
                start: to_u32(start),
            },
            Piece::Value { event, start, end } => {
                let event = match event {
                    SyntaxEvent::TableStart => KeptEvent::TableStart,
                    SyntaxEvent::TableEnd => KeptEvent::TableEnd,
                    SyntaxEvent::Key(key) => KeptEvent::Key(self.text(key)),
                    SyntaxEvent::ListStart => KeptEvent::ListStart,
                    SyntaxEvent::ListEnd => KeptEvent::ListEnd,
                    SyntaxEvent::Int(value) => KeptEvent::Int(value),
                    SyntaxEvent::Float(value) => KeptEvent::Float(value),
                    SyntaxEvent::Bool(value) => KeptEvent::Bool(value),
                    SyntaxEvent::Text(text) => KeptEvent::Text(self.text(text)),
                    SyntaxEvent::DateTime(text) => KeptEvent::DateTime(self.text(text)),
                };
                Kept::Value {
                    event,
                    start: to_u32(start),
                    end: to_u32(end),
                }
            }
            Piece::EntryEnd { end } => Kept::EntryEnd { end: to_u32(end) },
            Piece::Comment {
                text,
                start,
                own_line,
            } => Kept::Comment {
                text: self.text(text),
                start: to_u32(start),
                own_line,
            },
        };
        self.store.pieces.push(kept);
    }
}

// ---- the state of one object ----

/// A value of each type read, kept from one object to the next.
struct TypeValue {
    start: Box<dyn Reflect>,
    value: Box<dyn Reflect>,
    follow: bool,
}

/// The values of the types, by key.
#[derive(Default)]
struct TypeValues {
    by_key: Vec<Option<TypeValue>>,
    seen: Vec<&'static TypeDesc>,
}

impl TypeValues {
    /// The value of `key`, set to the starting value of its type; `None` for a type without
    /// one.
    fn fresh(&mut self, key: ComponentKey, desc: &'static TypeDesc) -> Option<&mut TypeValue> {
        let index = usize::from(key.raw());
        if self.by_key.len() <= index {
            self.by_key.resize_with(index + 1, || None);
        }
        let slot = self.by_key.get_mut(index)?;
        if slot.is_none() {
            let make = desc.default_value?;
            let follow = holds_entities(desc, &mut self.seen);
            *slot = Some(TypeValue {
                start: make(),
                value: make(),
                follow,
            });
        }
        let entry = slot.as_mut()?;
        copy_value(&mut *entry.value, &*entry.start).ok()?;
        Some(entry)
    }

    fn value(&self, key: ComponentKey) -> Option<&dyn Reflect> {
        self.by_key
            .get(usize::from(key.raw()))
            .and_then(Option::as_ref)
            .map(|entry| &*entry.value)
    }
}

/// Where a text of the object lies: in the file, in the copies or the keys of the pieces,
/// or in the buffer of the object.
#[derive(Clone, Copy, Debug)]
enum Place {
    File(u32, u32),
    Copy(u32, u32),
    Key(u32, u32),
    Own(u32, u32),
}

impl Place {
    fn of(text: TextRef) -> Self {
        match text {
            TextRef::Source(start, end) => Self::File(start, end),
            TextRef::Copy(start, end) => Self::Copy(start, end),
        }
    }
}

/// A component of the object, in the order of the file.
#[derive(Clone, Copy, Debug)]
struct Component {
    key: ComponentKey,
    desc: &'static TypeDesc,
    /// The node of a block read through the tree; `NONE` for a block read directly.
    node: u32,
    /// The version read.
    version: u32,
    valid: bool,
    /// The text of the block, given when it is invalid.
    text: Place,
    offset: u32,
    unknown: (u32, u32),
    filled: (u32, u32),
    comments: (u32, u32),
}

impl Component {
    fn new(
        key: ComponentKey,
        desc: &'static TypeDesc,
        node: u32,
        version: u32,
        offset: u32,
    ) -> Self {
        Self {
            key,
            desc,
            node,
            version,
            valid: false,
            text: Place::Own(0, 0),
            offset,
            unknown: (0, 0),
            filled: (0, 0),
            comments: (0, 0),
        }
    }
}

/// A block kept.
#[derive(Clone, Copy, Debug)]
struct KeptRecord {
    reason: KeptReason,
    name: (u32, u32),
    version: u32,
    text: Place,
    offset: u32,
}

/// A field unknown to its type.
#[derive(Clone, Copy, Debug)]
struct UnknownRecord {
    path: FieldPath,
    name: (u32, u32),
    text: Place,
}

/// A comment of a component.
#[derive(Clone, Copy, Debug)]
struct CommentRecord {
    field: Option<Place>,
    trailing: bool,
    text: Place,
}

/// Something to say about the object, once its identity is known.
#[derive(Clone, Copy, Debug)]
struct Note {
    code: ErrorCode,
    offset: u32,
    subject: (u32, u32),
}

/// The records of the object being read.
#[derive(Default)]
struct ObjectState {
    components: Vec<Component>,
    kept: Vec<KeptRecord>,
    unknown: Vec<UnknownRecord>,
    filled: Vec<&'static FieldDesc>,
    comments: Vec<CommentRecord>,
    notes: Vec<Note>,
    texts: String,
    errors: Vec<ReadError>,
    seen: Vec<bool>,
    /// The blocks read under a former name of their type.
    renamed: u32,
    /// The blocks brought up to the version of the code by a step of an object.
    migrated: u32,
}

impl ObjectState {
    fn clear(&mut self) {
        self.components.clear();
        self.kept.clear();
        self.unknown.clear();
        self.filled.clear();
        self.comments.clear();
        self.notes.clear();
        self.texts.clear();
        self.errors.clear();
        self.seen.clear();
        self.renamed = 0;
        self.migrated = 0;
    }

    fn has(&self, key: ComponentKey) -> bool {
        self.components.iter().any(|found| found.key == key)
    }

    /// Whether a block of the type named `name` is already kept.
    fn keeps(&self, name: &str) -> bool {
        self.kept
            .iter()
            .any(|kept| own_text(&self.texts, kept.name) == name)
    }
}

/// Stores `text` in `texts`; its span.
fn own(texts: &mut String, text: &str) -> (u32, u32) {
    let start = to_u32(texts.len());
    texts.push_str(text);
    (start, to_u32(texts.len()))
}

/// A span of `texts`.
fn own_text(texts: &str, (start, end): (u32, u32)) -> &str {
    texts.get(start as usize..end as usize).unwrap_or_default()
}

/// Says the errors of the reader of values, each with its field path in names.
fn note_errors(
    errors: &[ReadError],
    notes: &mut Vec<Note>,
    texts: &mut String,
    desc: &'static TypeDesc,
    offset_of: impl Fn(&ReadError) -> u32,
) {
    for error in errors {
        let start = to_u32(texts.len());
        // Writing to a `String` never fails.
        let _ = error.write_with_names(desc, texts);
        notes.push(Note {
            code: codes::VALUE_INVALID,
            offset: offset_of(error),
            subject: (start, to_u32(texts.len())),
        });
    }
}

/// Whether a field absent from a block is filled with its starting value, and said: a
/// saved field that is not an optional value (an absent optional value is none).
fn fills(field: &FieldDesc) -> bool {
    field.flags.contains(FieldFlags::SAVED) && field.value_kind != ValueKind::Optional
}

/// The fields of `desc` absent from a block (`seen` false), filled: into `filled`.
fn push_filled(desc: &'static TypeDesc, seen: &[bool], filled: &mut Vec<&'static FieldDesc>) {
    for (rank, field) in desc.fields.iter().enumerate() {
        if !seen.get(rank).copied().unwrap_or(true) && fills(field) {
            filled.push(field);
        }
    }
}

/// The unknown fields the reader of values gives, kept.
struct Unknowns<'a> {
    list: &'a mut Vec<UnknownRecord>,
    texts: &'a mut String,
    /// When reading a tree: its spans name nodes, whose value is written in canonical text.
    tree: Option<(&'a ValueTree, &'a mut Vec<WalkFrame>)>,
}

impl UnknownSink for Unknowns<'_> {
    fn keep(&mut self, path: &FieldPath, name: &str, value_span: TextSpan) {
        let name = own(self.texts, name);
        let text = match &mut self.tree {
            Some((values, walk)) => {
                let start = to_u32(self.texts.len());
                values.write_value(to_u32(value_span.start), true, walk, self.texts);
                Place::Own(start, to_u32(self.texts.len()))
            }
            None => Place::File(to_u32(value_span.start), to_u32(value_span.end)),
        };
        self.list.push(UnknownRecord {
            path: *path,
            name,
            text,
        });
    }
}

/// Pushes an event to the reader of values, its errors kept.
fn push_event(
    reader: &mut ReflectReader<'_>,
    errors: &mut Vec<ReadError>,
    event: ValueEvent<'_>,
    span: TextSpan,
) {
    if let Err(error) = reader.push(event, span) {
        errors.push(error);
        while let Some(more) = reader.next_error() {
            errors.push(more);
        }
    }
}

/// The text of `text` from `start` to `end`, the blanks and line breaks at its end removed.
fn trimmed(text: &str, start: usize, end: usize) -> &str {
    text.get(start..end.max(start))
        .unwrap_or_default()
        .trim_end_matches([' ', '\t', '\r', '\n'])
}

/// The object of a block read into a tree: the first table of its list `object`.
fn object_item(values: &ValueTree) -> Option<u32> {
    let list = values.find(ROOT, "object")?;
    (values.kind(list) == NodeKind::List)
        .then(|| values.children(list).next())
        .flatten()
}

/// The text of the block `node` of the tree, to keep: byte for byte from the file when it
/// was one table there, to the end of its last line; in canonical text otherwise.
fn table_text(
    file: &str,
    values: &ValueTree,
    node: u32,
    walk: &mut Vec<WalkFrame>,
    texts: &mut String,
) -> Place {
    let Some(found) = values.node(node).copied() else {
        return Place::Own(0, 0);
    };
    let one_table = found.flags & flag::HEADER != 0
        && values.children(node).all(|child| {
            values
                .node(child)
                .is_some_and(|inner| inner.flags & flag::HEADER == 0)
        });
    if one_table {
        let end = found.end as usize;
        let line_end = file
            .as_bytes()
            .get(end..)
            .and_then(|rest| memchr::memchr(b'\n', rest))
            .map_or(file.len(), |at| end + at);
        let piece = trimmed(file, found.start as usize, line_end);
        return Place::File(found.start, found.start + to_u32(piece.len()));
    }
    let start = to_u32(texts.len());
    texts.push_str("[object.");
    write_key(values.key(node), texts);
    texts.push_str("]\n");
    for child in values.children(node) {
        write_key(values.key(child), texts);
        texts.push_str(" = ");
        values.write_value(child, true, walk, texts);
        texts.push('\n');
    }
    Place::Own(start, to_u32(texts.len()))
}

/// What a classification of a component header gives.
enum Route {
    /// Read directly.
    Direct(ComponentKey, &'static TypeDesc),
    /// Read through the tree, after its migration.
    Migrate(ComponentKey, &'static TypeDesc),
    /// Kept as it is.
    Keep(KeptReason),
}

/// How the reading of a block in one pass ended.
enum Pass {
    /// Read: one object, the node of its keys in the tree.
    Done(u32),
    /// To read again through the tree.
    Again,
    /// Unreadable: the whole block is kept.
    Unreadable(SceneError),
}

/// A component block read directly: where it lies among the pieces.
#[derive(Clone, Copy)]
struct DirectBlock {
    header: usize,
    leading: Option<(usize, usize)>,
    key: ComponentKey,
    desc: &'static TypeDesc,
    version: u32,
    table_start: u32,
    block_end: u32,
}

/// The reader of the records of scene files: its buffers kept from one block, and one file,
/// to the next.
#[derive(Default)]
pub struct RecordReader {
    syntax: SyntaxReader,
    blocks: Blocks,
    head: SourceTree,
    object_tree: SourceTree,
    store: Store,
    types: TypeValues,
    object: ObjectState,
    translator: Translator,
    /// A second walk, for the text of unknown fields while a tree is read.
    walk: Vec<WalkFrame>,
}

impl RecordReader {
    /// A reader with empty buffers.
    pub fn new() -> Self {
        Self {
            syntax: SyntaxReader::new(),
            ..Self::default()
        }
    }

    /// Reads the whole of `text`: its header, then its objects, into `sink`.
    pub fn read(
        &mut self,
        text: &str,
        context: &mut ReadContext<'_>,
        sink: &mut dyn RecordSink,
        report: &mut ReadReport,
    ) -> Result<DocumentFormat, SceneError> {
        if u32::try_from(text.len()).is_err() {
            return Err(SceneError::FileTooLarge);
        }
        let mut blocks = core::mem::take(&mut self.blocks);
        cut_blocks(text, &mut blocks);
        let read = self.read_head(text, &blocks, sink).and_then(|format| {
            self.read_objects(text, &blocks.objects, format, context, sink, report)
                .map(|()| format)
        });
        self.blocks = blocks;
        read
    }

    /// Reads the header of `text`, cut into `blocks`, and gives it to `sink`. A format more
    /// recent than the engine is refused; for a game save, as a save newer than the game.
    pub fn read_head(
        &mut self,
        text: &str,
        blocks: &Blocks,
        sink: &mut dyn RecordSink,
    ) -> Result<DocumentFormat, SceneError> {
        let format = match self.syntax.read_head(text, blocks, &mut self.head) {
            Err(SceneError::FormatTooNew { read, engine }) => {
                let save = self
                    .head
                    .head_text("format")
                    .and_then(DocumentFormat::parse)
                    .is_some_and(|format| format.class == DocumentClass::Save);
                return Err(if save {
                    SceneError::SaveNewerThanGame {
                        file: read,
                        game: engine,
                        spot: spot_at(text, 0, None),
                    }
                } else {
                    SceneError::FormatTooNew { read, engine }
                });
            }
            other => other?,
        };
        sink.header(&self.head)?;
        Ok(format)
    }

    /// The header the last reading gave.
    pub fn head(&self) -> &SourceTree {
        &self.head
    }

    /// Reads the blocks `blocks` of `text`, a document of `format`. A block that cannot be
    /// read is kept whole and said; the others are read. A block of a game save more recent
    /// than the game refuses the whole reading.
    pub fn read_objects(
        &mut self,
        text: &str,
        blocks: &[Range<usize>],
        format: DocumentFormat,
        context: &mut ReadContext<'_>,
        sink: &mut dyn RecordSink,
        report: &mut ReadReport,
    ) -> Result<(), SceneError> {
        for block in blocks {
            self.read_block(text, block.clone(), format, context, sink, report)?;
        }
        Ok(())
    }

    fn read_block(
        &mut self,
        text: &str,
        block: Range<usize>,
        format: DocumentFormat,
        context: &mut ReadContext<'_>,
        sink: &mut dyn RecordSink,
        report: &mut ReadReport,
    ) -> Result<(), SceneError> {
        let piece = text.get(block.clone()).unwrap_or_default();
        self.store.clear();
        let mut collect = Collect {
            block: piece,
            base: block.start,
            store: &mut self.store,
        };
        if let Some(at) = self
            .syntax
            .driver
            .run(piece, block.start, DriveMode::Full, &mut collect)
        {
            let error = parse_failure(text, &block, at, &mut self.syntax.lines);
            keep_unreadable(text, &block, error, sink, report);
            return Ok(());
        }
        match self.one_pass(text, &block, format, context)? {
            Pass::Done(item) => self.give(text, item, sink, report),
            Pass::Again => self.through_tree(text, &block, format, context, sink, report),
            Pass::Unreadable(error) => {
                keep_unreadable(text, &block, error, sink, report);
                Ok(())
            }
        }
    }

    /// Reads the block in one pass; `Again` when it needs the tree.
    fn one_pass(
        &mut self,
        text: &str,
        block: &Range<usize>,
        format: DocumentFormat,
        context: &mut ReadContext<'_>,
    ) -> Result<Pass, SceneError> {
        self.syntax.values.clear();
        self.object.clear();
        let count = self.store.pieces.len();
        let mut index = 0;
        let mut pending: Option<(usize, usize)> = None;
        let mut keeping: Option<usize> = None;
        let mut objects = 0;
        while index < count {
            let Some(&piece) = self.store.pieces.get(index) else {
                break;
            };
            let Kept::Header {
                path, array, start, ..
            } = piece
            else {
                if let Kept::Comment { own_line: true, .. } = piece {
                    pending =
                        Some(pending.map_or((index, index + 1), |(first, _)| (first, index + 1)));
                } else if keeping.is_none() {
                    self.feed_pending(text, pending.take());
                    self.feed(text, index);
                } else {
                    pending = None;
                }
                index += 1;
                continue;
            };
            let table_start = pending.map_or(start, |(first, _)| self.store.start(first));
            if let Some(kept) = keeping.take() {
                self.end_kept(kept, text, table_start);
            }
            let keys = self.store.path(path);
            let first = keys.get(0);
            if first == "object" && keys.len() == 1 && array {
                objects += 1;
                if objects > 1 {
                    return Ok(Pass::Again);
                }
            }
            let component = (first == "object" && keys.len() >= 2)
                .then(|| component_key(keys.get(1)))
                .flatten();
            match component {
                Some((name, version)) if keys.len() == 2 && !array => {
                    let route = self.route(name, version, format, context, start, text)?;
                    if let Route::Direct(_, desc) | Route::Migrate(_, desc) = route
                        && desc.stable_name != name
                    {
                        self.object.renamed += 1;
                    }
                    match route {
                        Route::Direct(key, desc) => {
                            if self.object.has(key) {
                                return Ok(Pass::Again);
                            }
                            let at = DirectBlock {
                                header: index,
                                leading: pending.take(),
                                key,
                                desc,
                                version,
                                table_start,
                                block_end: to_u32(block.end),
                            };
                            match self.direct(text, at, context.entities) {
                                Some((next, waiting)) => {
                                    index = next;
                                    pending = waiting;
                                    continue;
                                }
                                None => return Ok(Pass::Again),
                            }
                        }
                        Route::Migrate(key, desc) => {
                            let by_object = context.migrations.chain_needs_object(
                                desc.stable_name,
                                version,
                                desc.version,
                            );
                            if self.object.has(key) || by_object {
                                return Ok(Pass::Again);
                            }
                            self.feed_pending(text, pending.take());
                            self.feed(text, index);
                            let node = self.syntax.values.current_table();
                            self.object
                                .components
                                .push(Component::new(key, desc, node, version, start));
                        }
                        Route::Keep(reason) => {
                            if self.object.keeps(name) {
                                // The same block twice: the tree says so.
                                return Ok(Pass::Again);
                            }
                            let name = own(&mut self.object.texts, name);
                            self.object.kept.push(KeptRecord {
                                reason,
                                name,
                                version,
                                text: Place::File(table_start, table_start),
                                offset: start,
                            });
                            keeping = Some(self.object.kept.len() - 1);
                        }
                    }
                }
                Some((name, _)) => {
                    // A table inside a component block: only a block read through the tree
                    // takes one; any other is read again through the tree.
                    let in_tree = self
                        .object
                        .components
                        .iter()
                        .any(|found| found.node != NONE && found.desc.stable_name == name);
                    if !in_tree || array {
                        return Ok(Pass::Again);
                    }
                    self.feed_pending(text, pending.take());
                    self.feed(text, index);
                }
                None => {
                    self.feed_pending(text, pending.take());
                    self.feed(text, index);
                }
            }
            pending = None;
            index += 1;
        }
        if let Some(kept) = keeping.take() {
            self.end_kept(kept, text, to_u32(block.end));
        }
        self.feed_pending(text, pending.take());
        if let Some((at, problem)) = self.syntax.values.error() {
            return Ok(Pass::Unreadable(SceneError::ParseFailed(
                self.syntax.lines.spot(text, at as usize, None),
                problem,
            )));
        }
        let Some(item) = object_item(&self.syntax.values) else {
            return Ok(Pass::Unreadable(SceneError::ParseFailed(
                self.syntax.lines.spot(text, block.start, None),
                ParseProblem::Grammar("a block that starts with `[[object]]`"),
            )));
        };
        for rank in 0..self.object.components.len() {
            self.read_node(text, rank, true, context);
        }
        Ok(Pass::Done(item))
    }

    /// Classifies the header of a component block.
    fn route(
        &self,
        name: &str,
        version: u32,
        format: DocumentFormat,
        context: &ReadContext<'_>,
        offset: u32,
        text: &str,
    ) -> Result<Route, SceneError> {
        let key = match context.types.type_by_name(name) {
            Ok(key) => key,
            Err(EcsError::ModuleAbsent { .. }) => return Ok(Route::Keep(KeptReason::ModuleAbsent)),
            Err(_) => return Ok(Route::Keep(KeptReason::TypeRetired)),
        };
        let Ok(decl) = context.types.decl(key) else {
            return Ok(Route::Keep(KeptReason::TypeRetired));
        };
        let desc = decl.desc;
        if version == desc.version {
            return Ok(Route::Direct(key, desc));
        }
        if version > desc.version {
            if format.class == DocumentClass::Save {
                return Err(SceneError::SaveNewerThanGame {
                    file: version,
                    game: desc.version,
                    spot: spot_at(text, offset as usize, None),
                });
            }
            return Ok(Route::Keep(KeptReason::TooNew));
        }
        match context
            .migrations
            .chain(desc.stable_name, version, desc.version)
        {
            Some(_) => Ok(Route::Migrate(key, desc)),
            None => Ok(Route::Keep(KeptReason::MigrationMissing)),
        }
    }

    /// Ends the text of the kept block `kept` before `end`.
    fn end_kept(&mut self, kept: usize, text: &str, end: u32) {
        if let Some(record) = self.object.kept.get_mut(kept)
            && let Place::File(start, _) = record.text
        {
            let piece = trimmed(text, start as usize, end as usize);
            record.text = Place::File(start, start + to_u32(piece.len()));
        }
    }

    /// Feeds the piece `index` to the tree.
    fn feed(&mut self, text: &str, index: usize) {
        if let Some(&piece) = self.store.pieces.get(index) {
            self.syntax.values.piece(self.store.piece(text, piece));
        }
    }

    /// Feeds the comments waiting to the tree.
    fn feed_pending(&mut self, text: &str, pending: Option<(usize, usize)>) {
        if let Some((first, end)) = pending {
            for index in first..end {
                self.feed(text, index);
            }
        }
    }

    /// Reads a component block directly, from its header; the index of the next header and
    /// the comments waiting before it, or `None` when the block needs the tree.
    fn direct(
        &mut self,
        text: &str,
        at: DirectBlock,
        entities: &mut dyn EntityIds,
    ) -> Option<(usize, Option<(usize, usize)>)> {
        let Self {
            store,
            types,
            object,
            translator,
            ..
        } = self;
        let ObjectState {
            components,
            unknown,
            filled,
            comments,
            notes,
            texts,
            errors,
            seen,
            ..
        } = object;
        let header = match store.pieces.get(at.header) {
            Some(Kept::Header { start, end, .. }) => TextSpan {
                start: *start as usize,
                end: *end as usize,
            },
            _ => TextSpan::NONE,
        };
        let comments_start = to_u32(comments.len());
        if let Some((first, end)) = at.leading {
            for index in first..end {
                if let Some(Kept::Comment { text, .. }) = store.pieces.get(index) {
                    comments.push(CommentRecord {
                        field: None,
                        trailing: false,
                        text: Place::of(*text),
                    });
                }
            }
        }
        let unknown_start = to_u32(unknown.len());
        let filled_start = to_u32(filled.len());
        errors.clear();
        seen.clear();
        seen.resize(at.desc.fields.len(), false);
        let mut index = at.header + 1;
        let mut waiting: Option<(usize, usize)> = None;
        let mut last_field: Option<Place> = None;
        let valid = match types.fresh(at.key, at.desc) {
            None => {
                // A type without a starting value cannot be read.
                let subject = own(texts, "a type without a starting value");
                notes.push(Note {
                    code: codes::VALUE_INVALID,
                    offset: to_u32(header.start),
                    subject,
                });
                while let Some(piece) = store.pieces.get(index) {
                    if matches!(piece, Kept::Header { .. }) {
                        break;
                    }
                    index += 1;
                }
                false
            }
            Some(value) => {
                translator.begin(at.desc, value.follow);
                let mut unknowns = Unknowns {
                    list: unknown,
                    texts,
                    tree: None,
                };
                let mut reader = ReflectReader::new(
                    &mut *value.value,
                    UnknownFields::Keep(&mut unknowns),
                    NameRule::Intern,
                );
                translator.translate(SyntaxEvent::TableStart, entities, |event| {
                    push_event(&mut reader, errors, event, header);
                });
                while let Some(&piece) = store.pieces.get(index) {
                    match piece {
                        Kept::Header { .. } => break,
                        Kept::Comment {
                            text: comment,
                            own_line,
                            ..
                        } => {
                            if own_line {
                                waiting =
                                    Some(waiting.map_or((index, index + 1), |(first, _)| {
                                        (first, index + 1)
                                    }));
                            } else {
                                comments.push(CommentRecord {
                                    field: last_field,
                                    trailing: true,
                                    text: Place::of(comment),
                                });
                            }
                        }
                        Kept::Entry { path, start } => {
                            let keys = store.path(path);
                            if keys.len() != 1 {
                                return None;
                            }
                            let name = keys.get(0);
                            if let Some(rank) = at.desc.field_rank(name)
                                && let Some(mark) = seen.get_mut(rank)
                            {
                                *mark = true;
                            }
                            let field = store
                                .parts
                                .get(path.0 as usize)
                                .map(|&(first, end)| Place::Key(first, end));
                            if let Some((first, end)) = waiting.take() {
                                for comment in first..end {
                                    if let Some(Kept::Comment { text, .. }) =
                                        store.pieces.get(comment)
                                    {
                                        comments.push(CommentRecord {
                                            field,
                                            trailing: false,
                                            text: Place::of(*text),
                                        });
                                    }
                                }
                            }
                            last_field = field;
                            let span = TextSpan {
                                start: start as usize,
                                end: start as usize + name.len(),
                            };
                            translator.translate(SyntaxEvent::Key(name), entities, |event| {
                                push_event(&mut reader, errors, event, span);
                            });
                        }
                        Kept::Value { event, start, end } => {
                            let span = TextSpan {
                                start: start as usize,
                                end: end as usize,
                            };
                            translator.translate(store.event(text, event), entities, |event| {
                                push_event(&mut reader, errors, event, span);
                            });
                        }
                        Kept::EntryEnd { .. } => {}
                    }
                    index += 1;
                }
                translator.translate(SyntaxEvent::TableEnd, entities, |event| {
                    push_event(&mut reader, errors, event, header);
                });
                if let Err(error) = reader.finish() {
                    errors.push(error);
                }
                errors.is_empty()
            }
        };
        if valid {
            push_filled(at.desc, seen, filled);
        } else {
            note_errors(errors, notes, texts, at.desc, |error| {
                to_u32(error.span.start)
            });
        }
        let table_end = match waiting {
            Some((first, _)) => store.start(first),
            None if index < store.pieces.len() => store.start(index),
            None => at.block_end,
        };
        let piece = trimmed(text, at.table_start as usize, table_end as usize);
        let mut component = Component::new(at.key, at.desc, NONE, at.version, to_u32(header.start));
        component.valid = valid;
        component.text = Place::File(at.table_start, at.table_start + to_u32(piece.len()));
        component.unknown = (unknown_start, to_u32(unknown.len()));
        component.filled = (filled_start, to_u32(filled.len()));
        component.comments = (comments_start, to_u32(comments.len()));
        components.push(component);
        Some((index, waiting))
    }

    /// Reads the component `rank`, whose block lies in the tree: migrated first by its steps
    /// of a block when `migrate`.
    fn read_node(&mut self, file: &str, rank: usize, migrate: bool, context: &mut ReadContext<'_>) {
        let Some(component) = self.object.components.get(rank).copied() else {
            return;
        };
        if component.node == NONE {
            return;
        }
        let Self {
            syntax,
            types,
            object,
            translator,
            walk,
            ..
        } = self;
        let SyntaxReader {
            values,
            walk: events,
            ..
        } = syntax;
        let ObjectState {
            components,
            unknown,
            filled,
            notes,
            texts,
            errors,
            seen,
            ..
        } = object;
        let desc = component.desc;
        let node = component.node;
        if migrate && component.version < desc.version {
            let mut block = BlockValue::new(values, node);
            let migrated = context.migrations.migrate_block(
                &mut block,
                desc.stable_name,
                component.version,
                desc.version,
            );
            if let Err(error) = migrated {
                let subject = own(texts, error.reason());
                notes.push(Note {
                    code: migration_codes::MIGRATION_FAILED,
                    offset: component.offset,
                    subject,
                });
                if let Some(found) = components.get_mut(rank) {
                    found.text = table_text(file, values, node, walk, texts);
                }
                return;
            }
        }
        let unknown_start = to_u32(unknown.len());
        let filled_start = to_u32(filled.len());
        // The fields a step set aside, kept as fields the type does not know.
        for &(block, aside) in &values.set_aside {
            if block == node {
                let name = own(texts, values.key(aside));
                let start = to_u32(texts.len());
                values.write_value(aside, true, walk, texts);
                unknown.push(UnknownRecord {
                    path: FieldPath::EMPTY,
                    name,
                    text: Place::Own(start, to_u32(texts.len())),
                });
            }
        }
        errors.clear();
        seen.clear();
        seen.resize(desc.fields.len(), false);
        for child in values.children(node) {
            if let Some(field_rank) = desc.field_rank(values.key(child))
                && let Some(mark) = seen.get_mut(field_rank)
            {
                *mark = true;
            }
        }
        let valid = match types.fresh(component.key, desc) {
            None => false,
            Some(value) => {
                translator.begin(desc, value.follow);
                let tree: &ValueTree = values;
                let mut unknowns = Unknowns {
                    list: unknown,
                    texts,
                    tree: Some((tree, walk)),
                };
                let mut reader = ReflectReader::new(
                    &mut *value.value,
                    UnknownFields::Keep(&mut unknowns),
                    NameRule::Intern,
                );
                tree.walk(node, events, &mut |event, id| {
                    let span = TextSpan {
                        start: id as usize,
                        end: id as usize + 1,
                    };
                    translator.translate(event, context.entities, |event| {
                        push_event(&mut reader, errors, event, span);
                    });
                });
                if let Err(error) = reader.finish() {
                    errors.push(error);
                }
                errors.is_empty()
            }
        };
        if valid {
            push_filled(desc, seen, filled);
        } else {
            let offset_of = |error: &ReadError| {
                values
                    .node(to_u32(error.span.start))
                    .map(|found| found.value_start)
                    .filter(|&offset| offset > 0)
                    .unwrap_or(component.offset)
            };
            note_errors(errors, notes, texts, desc, offset_of);
        }
        let kept_text = if valid {
            Place::Own(0, 0)
        } else {
            table_text(file, values, node, walk, texts)
        };
        if let Some(found) = components.get_mut(rank) {
            found.valid = valid;
            found.text = kept_text;
            found.unknown = (unknown_start, to_u32(unknown.len()));
            found.filled = (filled_start, to_u32(filled.len()));
        }
    }

    /// Reads a block again, every piece through the tree: every object it holds, every
    /// migration step of an object, every shape of TOML.
    fn through_tree(
        &mut self,
        text: &str,
        block: &Range<usize>,
        format: DocumentFormat,
        context: &mut ReadContext<'_>,
        sink: &mut dyn RecordSink,
        report: &mut ReadReport,
    ) -> Result<(), SceneError> {
        self.syntax.values.clear();
        for index in 0..self.store.pieces.len() {
            self.feed(text, index);
        }
        if let Some((at, problem)) = self.syntax.values.error() {
            let error =
                SceneError::ParseFailed(self.syntax.lines.spot(text, at as usize, None), problem);
            keep_unreadable(text, block, error, sink, report);
            return Ok(());
        }
        let Some(list) = self.syntax.values.find(ROOT, "object") else {
            let error = SceneError::ParseFailed(
                self.syntax.lines.spot(text, block.start, None),
                ParseProblem::Grammar("a block that starts with `[[object]]`"),
            );
            keep_unreadable(text, block, error, sink, report);
            return Ok(());
        };
        // Only a block of an unusual shape takes this path: it may allocate.
        let items: Vec<u32> = self.syntax.values.children(list).collect();
        for item in items {
            self.object.clear();
            self.tree_object(text, item, format, context)?;
            self.give(text, item, sink, report)?;
        }
        Ok(())
    }

    /// Migrates, classifies and reads the components of the object `item` of the tree: every
    /// step first, of a block or of the object, then every block of the object as the steps
    /// left it — a step of an object may add, move or remove blocks.
    fn tree_object(
        &mut self,
        text: &str,
        item: u32,
        format: DocumentFormat,
        context: &mut ReadContext<'_>,
    ) -> Result<(), SceneError> {
        // Only a block of an unusual shape takes this path: it may allocate.
        let children: Vec<u32> = self.syntax.values.children(item).collect();
        let mut failed: Vec<u32> = Vec::new();
        for child in children {
            let Some((name, version, offset)) = self.block_header(child) else {
                continue;
            };
            let (Route::Direct(_, desc) | Route::Migrate(_, desc)) =
                self.route(&name, version, format, context, offset, text)?
            else {
                continue;
            };
            if name != desc.stable_name {
                self.object.renamed += 1;
                let renamed = self
                    .syntax
                    .values
                    .store_block_key(desc.stable_name, version);
                self.syntax.values.set_key(child, renamed);
            }
            if version == desc.version {
                continue;
            }
            let mut object = ObjectValue::new(&mut self.syntax.values, item);
            let migrated =
                context
                    .migrations
                    .migrate_in_object(&mut object, desc.stable_name, desc.version);
            if let Err(error) = migrated {
                let subject = own(&mut self.object.texts, error.reason());
                self.object.notes.push(Note {
                    code: migration_codes::MIGRATION_FAILED,
                    offset,
                    subject,
                });
                let name = own(&mut self.object.texts, &name);
                let kept = table_text(
                    text,
                    &self.syntax.values,
                    child,
                    &mut self.walk,
                    &mut self.object.texts,
                );
                self.object.kept.push(KeptRecord {
                    reason: KeptReason::MigrationFailed,
                    name,
                    version,
                    text: kept,
                    offset,
                });
                failed.push(child);
            } else {
                self.object.migrated += 1;
            }
        }
        let children: Vec<u32> = self.syntax.values.children(item).collect();
        for child in children {
            if failed.contains(&child) {
                continue;
            }
            let Some((name, version, offset)) = self.block_header(child) else {
                continue;
            };
            match self.route(&name, version, format, context, offset, text)? {
                Route::Direct(key, desc) => {
                    self.object
                        .components
                        .push(Component::new(key, desc, child, version, offset));
                    let rank = self.object.components.len() - 1;
                    self.read_node(text, rank, false, context);
                }
                Route::Migrate(..) => {}
                Route::Keep(reason) => {
                    let name = own(&mut self.object.texts, &name);
                    let kept = table_text(
                        text,
                        &self.syntax.values,
                        child,
                        &mut self.walk,
                        &mut self.object.texts,
                    );
                    self.object.kept.push(KeptRecord {
                        reason,
                        name,
                        version,
                        text: kept,
                        offset,
                    });
                }
            }
        }
        Ok(())
    }

    /// The stable type name, the version and the offset of the block `child` of an object of
    /// the tree; `None` for a child that is no block.
    fn block_header(&self, child: u32) -> Option<(String, u32, u32)> {
        let values = &self.syntax.values;
        if values.kind(child) != NodeKind::Table {
            return None;
        }
        let (name, version) = component_key(values.key(child))?;
        let offset = values.node(child).map_or(0, |found| found.start);
        Some((name.to_owned(), version, offset))
    }

    /// Gives the object `item` of the tree and its records to `sink`.
    fn give(
        &mut self,
        text: &str,
        item: u32,
        sink: &mut dyn RecordSink,
        report: &mut ReadReport,
    ) -> Result<(), SceneError> {
        self.object_tree.clear();
        self.object_tree.begin_head();
        let mut flush = Flush {
            values: &self.syntax.values,
            walk: &mut self.syntax.walk,
            lines: &mut self.syntax.lines,
            text,
            out: &mut self.object_tree,
        };
        let object_read = flush.object(item, false);
        if let Some(range) = self.syntax.values.tail_comments() {
            self.object_tree.tail =
                copy_comments(&self.syntax.values, range, &mut self.object_tree);
        }
        let id = match object_read {
            Ok(id) => id,
            Err(error) => {
                let found = self.syntax.values.node(item).copied();
                let start = found.map_or(0, |node| node.start as usize);
                let end = found.map_or(start, |node| node.end as usize);
                keep_unreadable(text, &(start..end.max(start)), error, sink, report);
                return Ok(());
            }
        };
        let Some(object) = self.object_tree.objects().first().copied() else {
            return Ok(());
        };
        let tree = &self.object_tree;
        let state = &self.object;
        let store = &self.store;
        // The lines counted forward to the object, then from it for what lies inside.
        let base = *self.syntax.lines.advance(text, object.offset());
        let at = |offset: u32| {
            let mut cursor = base;
            cursor.spot(text, offset as usize, Some(id))
        };
        let spot = at(to_u32(object.offset()));
        sink.object(&ObjectHead {
            id,
            name: tree.object_name(&object),
            parent: object.parent(),
            order: tree.object_order(&object),
            instance_of: object.instance_of(),
            instance_path: tree.instance_path(&object),
            variant: tree.object_variant(&object),
            load: object.load(),
            source_key: tree.source_key(&object),
            spot,
            syntax: tree,
        })?;
        report.objects += 1;
        report.renamed += state.renamed;
        report.migrated += state.migrated;
        for remark in tree.remarks().list() {
            report
                .remarks
                .add(remark.code, remark.spot, tree.remarks().subject(remark));
        }
        for note in &state.notes {
            let spot = at(note.offset);
            report
                .remarks
                .add(note.code, spot, own_text(&state.texts, note.subject));
        }
        let place = |found: Place| place_text(text, store, &state.texts, found);
        for kept in &state.kept {
            let spot = at(kept.offset);
            let type_name = own_text(&state.texts, kept.name);
            sink.kept_block(&KeptBlock {
                reason: kept.reason,
                type_name,
                version: kept.version,
                text: place(kept.text),
                spot,
            });
            report.remarks.add(kept.reason.code(), spot, type_name);
            report.kept += 1;
        }
        for component in &state.components {
            if !component.valid {
                sink.kept_block(&KeptBlock {
                    reason: KeptReason::ValueInvalid,
                    type_name: component.desc.stable_name,
                    version: component.version,
                    text: place(component.text),
                    spot: at(component.offset),
                });
                report.kept += 1;
                continue;
            }
            let Some(value) = self.types.value(component.key) else {
                continue;
            };
            for unknown in slice(&state.unknown, component.unknown) {
                let name = own_text(&state.texts, unknown.name);
                sink.unknown_field(component.key, &unknown.path, name, place(unknown.text));
                report
                    .remarks
                    .add(codes::FIELD_UNKNOWN, at(component.offset), name);
            }
            for &field in slice(&state.filled, component.filled) {
                sink.field_filled(component.key, field);
                report.filled(component.key, field.name);
            }
            for comment in slice(&state.comments, component.comments) {
                let place_of = CommentPlace {
                    component: component.key,
                    field: comment.field.map(place),
                    trailing: comment.trailing,
                };
                sink.comment(place_of, place(comment.text));
            }
            sink.component(component.key, value)?;
            report.components += 1;
            if component.version != component.desc.version {
                report.migrated += 1;
            }
        }
        sink.end_object();
        Ok(())
    }
}

/// The records of `range` of `list`.
fn slice<T>(list: &[T], (start, end): (u32, u32)) -> &[T] {
    list.get(start as usize..end as usize).unwrap_or_default()
}

/// The text a place names.
fn place_text<'a>(file: &'a str, store: &'a Store, texts: &'a str, place: Place) -> &'a str {
    let (source, start, end) = match place {
        Place::File(start, end) => (file, start, end),
        Place::Copy(start, end) => (store.copies.as_str(), start, end),
        Place::Key(start, end) => (store.keys.as_str(), start, end),
        Place::Own(start, end) => (texts, start, end),
    };
    source.get(start as usize..end as usize).unwrap_or_default()
}

/// Keeps a whole block that cannot be read, and says why.
fn keep_unreadable(
    text: &str,
    block: &Range<usize>,
    error: SceneError,
    sink: &mut dyn RecordSink,
    report: &mut ReadReport,
) {
    let kept = trimmed(text, block.start, block.end).trim_start_matches(['\n', '\r']);
    let spot = error.spot().unwrap_or_default();
    sink.kept_block(&KeptBlock {
        reason: KeptReason::ParseFailed,
        type_name: "",
        version: 0,
        text: kept,
        spot,
    });
    let reason = match error {
        SceneError::ParseFailed(_, problem) => problem.reason(),
        _ => ParseProblem::Syntax.reason(),
    };
    report.remarks.add(codes::PARSE_FAILED, spot, reason);
    report.kept += 1;
}
