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
    Flush, Part, SyntaxReader, component_key, copy_comment_list, parse_failure,
};
use crate::format::syntax::scalars::write_key;
use crate::format::syntax::value::{
    NONE, NodeKind, ROOT, SET_ASIDE_MARK, ValueTree, WalkFrame, flag, to_u32,
};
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
    /// A block that is not TOML, or that breaks the grammar of the format: an object whose
    /// keys are invalid, kept whole; the second block of a type in one object.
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
    DottedTable,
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
        match text {
            TextRef::Source(start, end) => own_text(file, (start, end)),
            TextRef::Copy(start, end) => own_text(&self.copies, (start, end)),
        }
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
            KeptEvent::DottedTable => SyntaxEvent::DottedTable,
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
                    SyntaxEvent::DottedTable => KeptEvent::DottedTable,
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
    /// Why the block is kept, when it is not valid.
    reason: KeptReason,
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
            reason: KeptReason::ValueInvalid,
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
    /// The comments that wait for the next node, by the index of their piece: on their own
    /// lines, or ending a line whose element already has one. As the tree of values places
    /// them, so that both readings give the same comments.
    waiting: Vec<u32>,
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
        self.waiting.clear();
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

    /// Whether the object already has a block of the type a route names: read as `key`,
    /// or kept under the name `name`, or read under it.
    fn has_type(&self, route: Route, name: &str) -> bool {
        let read = match route {
            Route::Direct(key, desc) | Route::Migrate(key, desc) => {
                self.has(key) || self.keeps(desc.stable_name)
            }
            Route::Keep(_) => false,
        };
        read || self.keeps(name)
            || self
                .components
                .iter()
                .any(|found| found.desc.stable_name == name)
    }
}

/// What a type without a starting value is said with.
const NO_STARTING_VALUE: &str = "a type without a starting value";

/// What a block of the objects must start with.
const OBJECT_BLOCK_EXPECTED: &str = "a block that starts with `[[object]]`";

/// Stores `text` in `texts`; its span.
fn own(texts: &mut String, text: &str) -> (u32, u32) {
    let start = to_u32(texts.len());
    texts.push_str(text);
    (start, to_u32(texts.len()))
}

/// The span `(start, end)` of `texts`; empty when it lies outside.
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
        // A field a step set aside comes under its marked key: its own name is kept.
        let name = own(
            self.texts,
            name.strip_prefix(SET_ASIDE_MARK).unwrap_or(name),
        );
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

/// Gives the comments `waiting` to `field` (`None`: the block itself), on the lines before it.
fn give_waiting(
    store: &Store,
    waiting: &mut Vec<u32>,
    comments: &mut Vec<CommentRecord>,
    field: Option<Place>,
) {
    for &index in waiting.iter() {
        if let Some(Kept::Comment { text, .. }) = store.pieces.get(index as usize) {
            comments.push(CommentRecord {
                field,
                trailing: false,
                text: Place::of(*text),
            });
        }
    }
    waiting.clear();
}

/// The comments of the block `node` of a tree, in the order the direct reading gives them:
/// those of its header, then those of each field.
fn tree_comments(
    values: &ValueTree,
    node: u32,
    comments: &mut Vec<CommentRecord>,
    texts: &mut String,
) {
    node_comments(values, node, false, comments, texts);
    for child in values.children(node) {
        node_comments(values, child, true, comments, texts);
    }
}

/// The comments of the node `id`: on the lines before it, then at the end of its line; to its
/// field when `field`, to the block otherwise.
fn node_comments(
    values: &ValueTree,
    id: u32,
    field: bool,
    comments: &mut Vec<CommentRecord>,
    texts: &mut String,
) {
    let Some(node) = values.node(id).copied() else {
        return;
    };
    let (start, end) = node.leading;
    if start == end && node.trailing == NONE {
        return;
    }
    let place = field.then(|| {
        let (key_start, key_end) = own(texts, values.key(id));
        Place::Own(key_start, key_end)
    });
    let trailing = (node.trailing != NONE).then_some(node.trailing);
    for (index, is_trailing) in (start..end)
        .map(|index| (index, false))
        .chain(trailing.into_iter().map(|index| (index, true)))
    {
        let (text_start, text_end) = own(texts, values.comment(index));
        comments.push(CommentRecord {
            field: place,
            trailing: is_trailing,
            text: Place::Own(text_start, text_end),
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

/// Whether a block read into a tree holds more than one object.
fn several_objects(values: &ValueTree) -> bool {
    values
        .find(ROOT, "object")
        .is_some_and(|list| values.children(list).nth(1).is_some())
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
#[derive(Clone, Copy)]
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

/// A block of an object read through the tree, classified once: its node, its key there
/// when classified, its type name as written (in the texts of the object), its version, where
/// it starts, its route, and whether it is already kept.
#[derive(Clone, Copy)]
struct TreeBlock {
    child: u32,
    key: (u32, u32),
    name: (u32, u32),
    version: u32,
    offset: u32,
    route: Route,
    kept: bool,
    /// A second block of a type the object already has: kept, never migrated.
    duplicate: bool,
}

/// Whether two blocks of an object hold the same type: the same key read, the same name, or
/// the current name of one written as the other (a former name and the current one).
fn same_type(a: &TreeBlock, b: &TreeBlock, texts: &str) -> bool {
    let read = |block: &TreeBlock| match block.route {
        Route::Direct(key, desc) | Route::Migrate(key, desc) => Some((key, desc.stable_name)),
        Route::Keep(_) => None,
    };
    let (name_a, name_b) = (own_text(texts, a.name), own_text(texts, b.name));
    match (read(a), read(b)) {
        (Some((key_a, _)), Some((key_b, _))) if key_a == key_b => true,
        _ if name_a == name_b => true,
        (Some((_, current)), _) if current == name_b => true,
        (_, Some((_, current))) => current == name_a,
        _ => false,
    }
}

/// A component block read directly: where it lies among the pieces.
#[derive(Clone, Copy)]
struct DirectBlock {
    header: usize,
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
    /// The blocks of the object read through the tree, and its children.
    tree_blocks: Vec<TreeBlock>,
    tree_children: Vec<u32>,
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
        let read = self
            .read_head(text, &blocks, context, sink, report)
            .and_then(|format| {
                self.read_objects(text, &blocks.objects, format, context, sink, report)
                    .map(|()| format)
            });
        self.blocks = blocks;
        read
    }

    /// Reads the header of `text`, cut into `blocks`, and gives it to `sink`; then the objects
    /// the header writes inline (`object = [{ … }]`), each through the tree, as the other
    /// objects. A format more recent than the engine is refused; for a game save, as a save
    /// newer than the game.
    pub fn read_head(
        &mut self,
        text: &str,
        blocks: &Blocks,
        context: &mut ReadContext<'_>,
        sink: &mut dyn RecordSink,
        report: &mut ReadReport,
    ) -> Result<DocumentFormat, SceneError> {
        let read = self
            .syntax
            .read_head(text, blocks, &mut self.head, Part::HeadOfRecords);
        if read.is_ok() {
            // The comments after the last node of the header end it.
            let tail = self.syntax.values.tail_comments();
            self.head.tail = copy_comment_list(&self.syntax.values, tail, &mut self.head);
        }
        let format = match read {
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
        self.head_objects(text, &blocks.header, format, context, sink, report)?;
        Ok(format)
    }

    /// The objects the header of `text`, at `header`, writes inline, its tree of values still
    /// in hand: each read through the tree and given to `sink`.
    fn head_objects(
        &mut self,
        text: &str,
        header: &Range<usize>,
        format: DocumentFormat,
        context: &mut ReadContext<'_>,
        sink: &mut dyn RecordSink,
        report: &mut ReadReport,
    ) -> Result<(), SceneError> {
        let Some(list) = self.syntax.values.find(ROOT, "object") else {
            return Ok(());
        };
        // Only a header of an unusual shape holds objects: this may allocate.
        let items: Vec<u32> = self.syntax.values.children(list).collect();
        for item in items {
            // An object written inline ends with its closing brace.
            let end = self
                .syntax
                .values
                .node(item)
                .map_or(header.end, |found| found.value_end as usize);
            self.object.clear();
            self.tree_object(text, item, format, context)?;
            // The comments after the header are its own (`head().tail`).
            self.give(text, item, (end, false), sink, report)?;
        }
        Ok(())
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
            Pass::Done(item) => self.give(text, item, (block.end, true), sink, report),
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
        // The first comment waiting outside any value: where the next table starts.
        let mut outer: Option<usize> = None;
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
                    self.object.waiting.push(to_u32(index));
                    outer.get_or_insert(index);
                } else if keeping.is_none() {
                    outer = None;
                    self.feed_after(text, index);
                } else {
                    outer = None;
                    self.object.waiting.clear();
                }
                index += 1;
                continue;
            };
            let table_start = outer.map_or(start, |first| self.store.start(first));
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
                            if self.object.has_type(route, name) {
                                // The same type twice: the tree keeps the second.
                                return Ok(Pass::Again);
                            }
                            let at = DirectBlock {
                                header: index,
                                key,
                                desc,
                                version,
                                table_start,
                                block_end: to_u32(block.end),
                            };
                            match self.direct(text, at, context.entities) {
                                Some((next, waiting_outer)) => {
                                    index = next;
                                    outer = waiting_outer;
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
                            if self.object.has_type(route, name) || by_object {
                                return Ok(Pass::Again);
                            }
                            self.feed_after(text, index);
                            let node = self.syntax.values.current_table();
                            self.object
                                .components
                                .push(Component::new(key, desc, node, version, start));
                        }
                        Route::Keep(reason) => {
                            if self.object.has_type(route, name) {
                                // The same type twice: the tree keeps the second.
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
                    self.feed_after(text, index);
                }
                None => self.feed_after(text, index),
            }
            // The comments before a kept block are in its text.
            self.object.waiting.clear();
            outer = None;
            index += 1;
        }
        if let Some(kept) = keeping.take() {
            // The kept text stops before the comments after it, which end the block.
            let end = outer.map_or(to_u32(block.end), |first| self.store.start(first));
            self.end_kept(kept, text, end);
        }
        self.feed_waiting(text);
        if let Some((at, problem)) = self.syntax.values.error() {
            return Ok(Pass::Unreadable(SceneError::ParseFailed(
                self.syntax.lines.spot(text, at as usize, None),
                problem,
            )));
        }
        let Some(item) = object_item(&self.syntax.values) else {
            return Ok(Pass::Unreadable(SceneError::ParseFailed(
                self.syntax.lines.spot(text, block.start, None),
                ParseProblem::Grammar(OBJECT_BLOCK_EXPECTED),
            )));
        };
        if several_objects(&self.syntax.values) {
            // Objects written inline, `object = [{ … }, { … }]`: each read through the tree.
            return Ok(Pass::Again);
        }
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
    fn feed_waiting(&mut self, text: &str) {
        for rank in 0..self.object.waiting.len() {
            if let Some(&comment) = self.object.waiting.get(rank) {
                self.feed(text, comment as usize);
            }
        }
        self.object.waiting.clear();
    }

    /// Feeds the comments waiting, then the piece `index`, to the tree.
    fn feed_after(&mut self, text: &str, index: usize) {
        self.feed_waiting(text);
        self.feed(text, index);
    }

    /// Reads a component block directly, from its header; the index of the next header and
    /// the first comment waiting outside a value before it (the comments that wait stay in
    /// `waiting`), or `None` when the block needs the tree. The comments go where the tree of
    /// values puts them: one at the end of a line to its field, inside a value to the field
    /// being read; one on its own line, inside a value or not, to the next field.
    fn direct(
        &mut self,
        text: &str,
        at: DirectBlock,
        entities: &mut dyn EntityIds,
    ) -> Option<(usize, Option<usize>)> {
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
            waiting,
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
        // The comments waiting before the header are those of the block.
        give_waiting(store, waiting, comments, None);
        let unknown_start = to_u32(unknown.len());
        let filled_start = to_u32(filled.len());
        errors.clear();
        seen.clear();
        seen.resize(at.desc.fields.len(), false);
        let mut index = at.header + 1;
        // The first comment waiting outside a value: where the text of the block ends.
        let mut outer: Option<usize> = None;
        let mut last_field: Option<Place> = None;
        // Whether the element of the line (the header, then the field) has its comment.
        let mut trailing_taken = false;
        // How deep the value being read is.
        let mut depth = 0_u32;
        let valid = match types.fresh(at.key, at.desc) {
            None => {
                // A type without a starting value cannot be read.
                let subject = own(texts, NO_STARTING_VALUE);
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
                            if !own_line && !trailing_taken {
                                trailing_taken = true;
                                comments.push(CommentRecord {
                                    field: last_field,
                                    trailing: true,
                                    text: Place::of(comment),
                                });
                            } else {
                                waiting.push(to_u32(index));
                                if depth == 0 {
                                    outer.get_or_insert(index);
                                }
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
                            give_waiting(store, waiting, comments, field);
                            outer = None;
                            trailing_taken = false;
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
                            match event {
                                // A table a dotted key opens inside a value: the tree reads it.
                                KeptEvent::DottedTable => return None,
                                KeptEvent::TableStart | KeptEvent::ListStart => depth += 1,
                                KeptEvent::TableEnd | KeptEvent::ListEnd => {
                                    depth = depth.saturating_sub(1);
                                }
                                _ => {}
                            }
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
        // A comment inside a value lies inside the text of the block.
        let table_end = match outer {
            Some(first) => store.start(first),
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
        Some((index, outer))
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
            comments,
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
                    found.reason = KeptReason::MigrationFailed;
                    found.text = table_text(file, values, node, walk, texts);
                }
                return;
            }
        }
        let unknown_start = to_u32(unknown.len());
        let filled_start = to_u32(filled.len());
        let comments_start = to_u32(comments.len());
        tree_comments(values, node, comments, texts);
        errors.clear();
        seen.clear();
        seen.resize(desc.fields.len(), false);
        // A field a step set aside is read as unknown, at its path: never as the field.
        for child in values.children(node) {
            if !values.is_set_aside(child)
                && let Some(field_rank) = desc.field_rank(values.key(child))
                && let Some(mark) = seen.get_mut(field_rank)
            {
                *mark = true;
            }
        }
        let valid = match types.fresh(component.key, desc) {
            None => {
                let subject = own(texts, NO_STARTING_VALUE);
                notes.push(Note {
                    code: codes::VALUE_INVALID,
                    offset: component.offset,
                    subject,
                });
                false
            }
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
            // A value a step made lies nowhere in the file: said at its block.
            let offset_of = |error: &ReadError| {
                values
                    .node(to_u32(error.span.start))
                    .map(|found| found.value_start)
                    .filter(|&offset| offset != NONE)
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
            found.comments = (comments_start, to_u32(comments.len()));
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
                ParseProblem::Grammar(OBJECT_BLOCK_EXPECTED),
            );
            keep_unreadable(text, block, error, sink, report);
            return Ok(());
        };
        // Only a block of an unusual shape takes this path: it may allocate.
        let items: Vec<u32> = self.syntax.values.children(list).collect();
        for (rank, &item) in items.iter().enumerate() {
            // An object ends where the next one starts, or with the block.
            let end = items
                .get(rank + 1)
                .and_then(|&next| self.syntax.values.node(next))
                .map_or(block.end, |next| next.start as usize);
            self.object.clear();
            self.tree_object(text, item, format, context)?;
            let last = rank + 1 == items.len();
            self.give(text, item, (end, last), sink, report)?;
        }
        Ok(())
    }

    /// Migrates, classifies and reads the components of the object `item` of the tree: every
    /// step first, of a block or of the object, then every block of the object as the steps
    /// left it — a step of an object may add, move or remove blocks. Each block is classified
    /// once; only a block a step added or changed is classified again.
    fn tree_object(
        &mut self,
        text: &str,
        item: u32,
        format: DocumentFormat,
        context: &mut ReadContext<'_>,
    ) -> Result<(), SceneError> {
        let mut blocks = core::mem::take(&mut self.tree_blocks);
        let mut children = core::mem::take(&mut self.tree_children);
        let done = self.tree_blocks_of(text, item, format, context, &mut blocks, &mut children);
        self.tree_blocks = blocks;
        self.tree_children = children;
        done
    }

    /// The work of `tree_object`, its buffers lent.
    fn tree_blocks_of(
        &mut self,
        text: &str,
        item: u32,
        format: DocumentFormat,
        context: &mut ReadContext<'_>,
        blocks: &mut Vec<TreeBlock>,
        children: &mut Vec<u32>,
    ) -> Result<(), SceneError> {
        blocks.clear();
        children.clear();
        children.extend(self.syntax.values.children(item));
        for &child in children.iter() {
            if let Some(mut block) = self.classify(text, child, format, context)? {
                // A second block of a type the object has: kept as written, never migrated.
                block.duplicate = blocks
                    .iter()
                    .any(|earlier| same_type(earlier, &block, &self.object.texts));
                blocks.push(block);
            }
        }
        // Every step first.
        for block in blocks.iter_mut() {
            if block.duplicate {
                continue;
            }
            let (Route::Direct(key, desc) | Route::Migrate(key, desc)) = block.route else {
                continue;
            };
            if own_text(&self.object.texts, block.name) != desc.stable_name {
                self.object.renamed += 1;
                let renamed = self
                    .syntax
                    .values
                    .store_block_key(desc.stable_name, block.version);
                self.syntax.values.set_key(block.child, renamed);
                block.key = renamed;
            }
            if block.version == desc.version {
                continue;
            }
            let mut object = ObjectValue::new(&mut self.syntax.values, item);
            let migrated =
                context
                    .migrations
                    .migrate_in_object(&mut object, desc.stable_name, desc.version);
            match migrated {
                Ok(_) => {
                    self.object.migrated += 1;
                    block.route = Route::Direct(key, desc);
                    block.version = desc.version;
                    block.key = self
                        .syntax
                        .values
                        .node(block.child)
                        .map_or(block.key, |found| found.key);
                }
                Err(error) => {
                    // Said once, by this note: the kept block is not said again.
                    let subject = own(&mut self.object.texts, error.reason());
                    self.object.notes.push(Note {
                        code: migration_codes::MIGRATION_FAILED,
                        offset: block.offset,
                        subject,
                    });
                    let kept = table_text(
                        text,
                        &self.syntax.values,
                        block.child,
                        &mut self.walk,
                        &mut self.object.texts,
                    );
                    self.object.kept.push(KeptRecord {
                        reason: KeptReason::MigrationFailed,
                        name: block.name,
                        version: block.version,
                        text: kept,
                        offset: block.offset,
                    });
                    block.kept = true;
                }
            }
        }
        // Then every block as the steps left it.
        children.clear();
        children.extend(self.syntax.values.children(item));
        for &child in children.iter() {
            let key = self
                .syntax
                .values
                .node(child)
                .map_or((0, 0), |found| found.key);
            let cached = blocks
                .iter()
                .find(|block| block.child == child && block.key == key)
                .copied();
            let block = match cached {
                Some(block) => block,
                None => match self.classify(text, child, format, context)? {
                    Some(block) => block,
                    None => continue,
                },
            };
            if block.kept {
                continue;
            }
            // A duplicate classified at first, or one a step of the object made.
            let duplicate = block.duplicate
                || self
                    .object
                    .has_type(block.route, own_text(&self.object.texts, block.name));
            let reason = match block.route {
                // A second block of a type the object has (a former name and the current one).
                _ if duplicate => KeptReason::ParseFailed,
                Route::Direct(key, desc) => {
                    self.object.components.push(Component::new(
                        key,
                        desc,
                        child,
                        block.version,
                        block.offset,
                    ));
                    let rank = self.object.components.len() - 1;
                    self.read_node(text, rank, false, context);
                    continue;
                }
                // A block no step brought up: a step of the object added it at an old version.
                Route::Migrate(..) => KeptReason::MigrationMissing,
                Route::Keep(reason) => reason,
            };
            let kept = table_text(
                text,
                &self.syntax.values,
                child,
                &mut self.walk,
                &mut self.object.texts,
            );
            self.object.kept.push(KeptRecord {
                reason,
                name: block.name,
                version: block.version,
                text: kept,
                offset: block.offset,
            });
        }
        Ok(())
    }

    /// Classifies the child `child` of an object of the tree: its route, its name kept in the
    /// texts of the object; `None` for a child that is no block.
    fn classify(
        &mut self,
        text: &str,
        child: u32,
        format: DocumentFormat,
        context: &ReadContext<'_>,
    ) -> Result<Option<TreeBlock>, SceneError> {
        let values = &self.syntax.values;
        let Some(node) = values.node(child).copied() else {
            return Ok(None);
        };
        if node.kind != NodeKind::Table {
            return Ok(None);
        }
        let Some((name, version)) = component_key(values.key(child)) else {
            return Ok(None);
        };
        let route = self.route(name, version, format, context, node.start, text)?;
        let name = own(&mut self.object.texts, name);
        Ok(Some(TreeBlock {
            child,
            key: node.key,
            name,
            version,
            offset: node.start,
            route,
            kept: false,
            duplicate: false,
        }))
    }

    /// Gives the object `item` of the tree, which ends at `end` in the file, and its records
    /// to `sink`; with `last`, the comments after the last node of the block end it. An object
    /// whose keys break the grammar (`id`, `parent`, `instance_of`) is kept whole, its blocks
    /// included, and said.
    fn give(
        &mut self,
        text: &str,
        item: u32,
        (end, last): (usize, bool),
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
        let id = match flush.object(item, false) {
            Ok(id) => id,
            Err(error) => {
                let start = self
                    .syntax
                    .values
                    .node(item)
                    .map_or(end, |found| found.start as usize);
                keep_unreadable(text, &(start.min(end)..end), error, sink, report);
                return Ok(());
            }
        };
        if last {
            let tail = self.syntax.values.tail_comments();
            self.object_tree.tail =
                copy_comment_list(&self.syntax.values, tail, &mut self.object_tree);
        }
        let Some(object) = self.object_tree.objects().first().copied() else {
            return Ok(());
        };
        let Self {
            object_tree: tree,
            object: state,
            store,
            syntax,
            types,
            ..
        } = self;
        // One cursor, which moves from spot to spot: no line is counted from the start again.
        let lines = &mut syntax.lines;
        let mut at = |offset: u32| lines.spot(text, offset as usize, Some(id));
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
            // A failed migration is said once, by its note, with its reason.
            if kept.reason != KeptReason::MigrationFailed {
                report.remarks.add(kept.reason.code(), spot, type_name);
            }
            report.kept += 1;
        }
        for component in &state.components {
            if !component.valid {
                sink.kept_block(&KeptBlock {
                    reason: component.reason,
                    type_name: component.desc.stable_name,
                    version: component.version,
                    text: place(component.text),
                    spot: at(component.offset),
                });
                report.kept += 1;
                continue;
            }
            let Some(value) = types.value(component.key) else {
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
    let (source, range) = match place {
        Place::File(start, end) => (file, (start, end)),
        Place::Copy(start, end) => (store.copies.as_str(), (start, end)),
        Place::Key(start, end) => (store.keys.as_str(), (start, end)),
        Place::Own(start, end) => (texts, (start, end)),
    };
    own_text(source, range)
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
