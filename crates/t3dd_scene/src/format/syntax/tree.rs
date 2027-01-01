//! The tree of a source file, by syntax only (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md §3.19): the header, the
//! tables of the settings, the inclusions, the variants, the objects **by identity** — their
//! keys, their component blocks by stable type name with the version read, their overrides
//! and tracks by (target, component, field), their metadata — and the comments, each where
//! it belongs. Neither world nor reflection: the merge, the diff and the tools read it on a
//! machine where no game is built.
//!
//! Each value is held in its **canonical text**, the text the writer writes: two values are
//! the same when their texts are, and writing a tree copies texts. Tables are kept in the
//! canonical order as they are made, so that the writer only walks them.
//!
//! Every text lives in one buffer, every entry, table and object in one vector each: a tree
//! of a million objects is a few vectors, not millions of allocations.

use t3dd_base::StableId;
use t3dd_collections::FastMap;

use crate::format::remarks::Remarks;
use crate::format::syntax::class::DocumentFormat;
use crate::format::syntax::scalars::write_text;
use crate::format::syntax::value::{NONE, stored, to_u32};

/// A range of the buffer of a tree.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub(crate) struct Span32 {
    pub(crate) start: u32,
    pub(crate) end: u32,
}

impl Span32 {
    pub(crate) const EMPTY: Self = Self { start: 0, end: 0 };

    pub(crate) fn is_empty(self) -> bool {
        self.start == self.end
    }

    /// The text of the span in `text`; empty when it lies outside.
    pub(crate) fn of(self, text: &str) -> &str {
        text.get(self.start as usize..self.end as usize)
            .unwrap_or_default()
    }
}

/// What a value is, as read.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ValueShape {
    /// An integer.
    Integer,
    /// A float.
    Float,
    /// A boolean.
    Boolean,
    /// A text.
    Text,
    /// A date, a time, or both.
    DateTime,
    /// A list.
    List,
    /// A table.
    Table,
}

/// One entry of a table: its key, its value in canonical text, and its comments.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Entry {
    pub(crate) key: Span32,
    pub(crate) value: Span32,
    /// The decoded text of a text value; empty for another shape.
    pub(crate) decoded: Span32,
    pub(crate) shape: ValueShape,
    pub(crate) leading: (u32, u32),
    pub(crate) trailing: u32,
}

impl Entry {
    /// What the value is.
    pub fn shape(&self) -> ValueShape {
        self.shape
    }
}

/// The kind of a table, which gives its header line.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TableKind {
    /// The keys at the top of the file, before any header: `format`, `id`…
    Head,
    /// `[settings.<name>]`, the settings of the scene (`values`, `select`).
    Settings,
    /// `[[include]]`.
    Include,
    /// `[[variant]]`.
    Variant,
    /// `[[variant.override]]`, an override of the variant before it.
    VariantOverride,
    /// `[[override]]`, a change of a field of a cell delta.
    Override,
    /// `[[removed]]`, an object a cell delta removes.
    Removed,
    /// `[[object]]`, the keys of an object.
    ObjectKeys,
    /// `[object."<type>@<version>"]`, a component block.
    Component,
    /// `[[object.override]]`.
    ObjectOverride,
    /// `[[object.track]]`.
    Track,
    /// `[object.track.curve]`, the curve of the track before it.
    Curve,
    /// `[object.meta]`, free metadata.
    Meta,
    /// Another table, `[<path>]` or `[[<path>]]` (`array`), its path in canonical text: a
    /// table of the end of the file (`merge_conflict`), or one this reader does not know.
    Other {
        /// Whether it is an element of an array of tables.
        array: bool,
    },
    /// A block kept byte for byte (a component of an absent module, a block too new):
    /// its text, header and comments included, is its name, written as it is.
    Kept,
}

/// One table: its kind, its name (the settings name, the stable type name, the path), the
/// version of a component, its entries and its comments.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Table {
    pub(crate) kind: TableKind,
    pub(crate) name: Span32,
    pub(crate) version: u32,
    pub(crate) entries: (u32, u32),
    pub(crate) leading: (u32, u32),
    pub(crate) trailing: u32,
}

impl Table {
    /// The kind of the table.
    pub fn kind(&self) -> TableKind {
        self.kind
    }

    /// The version of a component block; 0 for another table.
    pub fn version(&self) -> u32 {
        self.version
    }
}

/// When an object is projected (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md §3.20).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum LoadMode {
    /// With its document (the key `load` absent).
    #[default]
    Eager,
    /// On demand (`load = "deferred"`): the projection skips it and its subtree.
    Deferred,
}

impl LoadMode {
    /// The text of the key `load`.
    pub const fn text(self) -> &'static str {
        match self {
            Self::Eager => "eager",
            Self::Deferred => "deferred",
        }
    }

    /// Reads the text of the key `load`.
    pub fn parse(text: &str) -> Option<Self> {
        [Self::Eager, Self::Deferred]
            .into_iter()
            .find(|mode| mode.text() == text)
    }
}

/// One object: its identity, the keys the order of the file and the projection need, and
/// its tables (the keys first, then its blocks).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ObjectNode {
    pub(crate) id: StableId,
    pub(crate) parent: Option<StableId>,
    pub(crate) order: Span32,
    pub(crate) name: Span32,
    pub(crate) instance_of: Option<StableId>,
    pub(crate) instance_path: Span32,
    pub(crate) variant: Span32,
    pub(crate) load: LoadMode,
    pub(crate) source_key: Span32,
    pub(crate) tables: (u32, u32),
    /// Where the object starts in the text read.
    pub(crate) offset: u32,
}

impl ObjectNode {
    /// The identity of the object.
    pub fn id(&self) -> StableId {
        self.id
    }

    /// The identity of its parent, when it has one.
    pub fn parent(&self) -> Option<StableId> {
        self.parent
    }

    /// The identity of the document it is an instance of, when it is one.
    pub fn instance_of(&self) -> Option<StableId> {
        self.instance_of
    }

    /// When it is projected.
    pub fn load(&self) -> LoadMode {
        self.load
    }

    /// Where it starts in the text read.
    pub fn offset(&self) -> usize {
        self.offset as usize
    }
}

/// The tree of a source file.
#[derive(Debug, Default)]
pub struct SourceTree {
    pub(crate) text: String,
    pub(crate) entries: Vec<Entry>,
    pub(crate) comments: Vec<Span32>,
    pub(crate) tables: Vec<Table>,
    pub(crate) objects: Vec<ObjectNode>,
    /// The tables of the header, the keys first.
    pub(crate) head: (u32, u32),
    /// The tables after the objects.
    pub(crate) trailer: (u32, u32),
    /// The comments after everything.
    pub(crate) tail: (u32, u32),
    pub(crate) schema: Option<Span32>,
    pub(crate) format: Option<DocumentFormat>,
    pub(crate) index: FastMap<StableId, u32>,
    pub(crate) remarks: Remarks,
    /// The object being built, while it is.
    pub(crate) open_object: Option<u32>,
    /// The section being built.
    pub(crate) section: Section,
    /// The keys of the tables being sorted, kept from one sort to the next.
    sort_scratch: Vec<(TableSortKey, Table)>,
}

/// What `SourceTree::mark` keeps.
#[cfg(feature = "engine")]
#[derive(Clone, Copy, Debug)]
pub(crate) struct TreeMark {
    text: u32,
    entries: u32,
    comments: u32,
    tables: u32,
    head: (u32, u32),
    trailer: (u32, u32),
    object_tables: Option<(u32, u32)>,
}

/// The part of the file the builder adds tables to.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum Section {
    #[default]
    Head,
    Objects,
    Trailer,
}

impl SourceTree {
    /// An empty tree.
    pub fn new() -> Self {
        Self::default()
    }

    /// Empties the tree, keeping its capacity.
    pub fn clear(&mut self) {
        self.text.clear();
        self.entries.clear();
        self.comments.clear();
        self.tables.clear();
        self.objects.clear();
        self.head = (0, 0);
        self.trailer = (0, 0);
        self.tail = (0, 0);
        self.schema = None;
        self.format = None;
        self.index.clear();
        self.remarks.clear();
        self.open_object = None;
        self.section = Section::Head;
    }

    // ---- reading ----

    /// The format named by the `format` key.
    pub fn format(&self) -> Option<DocumentFormat> {
        self.format
    }

    /// The path of the schema directive, when the file has one.
    pub fn schema(&self) -> Option<&str> {
        self.schema.map(|span| self.slice(span))
    }

    /// The remarks of the reading.
    pub fn remarks(&self) -> &Remarks {
        &self.remarks
    }

    /// The tables of the header, the keys first.
    pub fn head_tables(&self) -> &[Table] {
        self.table_range(self.head)
    }

    /// The tables after the objects.
    pub fn trailer_tables(&self) -> &[Table] {
        self.table_range(self.trailer)
    }

    /// The objects, in the order they were read or made.
    pub fn objects(&self) -> &[ObjectNode] {
        &self.objects
    }

    /// The first object of identity `id`.
    pub fn object(&self, id: StableId) -> Option<&ObjectNode> {
        self.index
            .get(&id)
            .and_then(|&at| self.objects.get(at as usize))
    }

    /// The tables of `object`: its keys first, then its blocks in canonical order.
    pub fn tables(&self, object: &ObjectNode) -> &[Table] {
        self.table_range(object.tables)
    }

    /// Takes the parent of the object `id` away, its key with it: the object lies at the root.
    pub(crate) fn take_parent(&mut self, id: StableId) {
        let Some(at) = self.index.get(&id).copied() else {
            return;
        };
        let Some(object) = self.objects.get_mut(at as usize) else {
            return;
        };
        object.parent = None;
        let keys = object.tables.0 as usize;
        let Some((start, end)) = self.tables.get(keys).map(|table| table.entries) else {
            return;
        };
        let place = (start..end).find(|&entry| {
            self.entries
                .get(entry as usize)
                .is_some_and(|entry| self.key(entry) == PARENT)
        });
        if let Some(place) = place {
            if let Some(after) = self.entries.get_mut(place as usize..end as usize) {
                after.rotate_left(1);
            }
            if let Some(table) = self.tables.get_mut(keys) {
                table.entries.1 = end - 1;
            }
        }
    }

    /// The entries of `table`.
    pub fn entries(&self, table: &Table) -> &[Entry] {
        self.entries
            .get(table.entries.0 as usize..table.entries.1 as usize)
            .unwrap_or_default()
    }

    /// The entry of `table` whose key is `key`.
    pub fn entry(&self, table: &Table, key: &str) -> Option<&Entry> {
        self.entries(table)
            .iter()
            .find(|entry| self.key(entry) == key)
    }

    /// The name of `table`: the name of a setting table, the stable type name of a
    /// component, the path of another table, the text of a kept block.
    pub fn name(&self, table: &Table) -> &str {
        self.slice(table.name)
    }

    /// The key of `entry`.
    pub fn key(&self, entry: &Entry) -> &str {
        self.slice(entry.key)
    }

    /// The value of `entry`, in canonical text.
    pub fn value(&self, entry: &Entry) -> &str {
        self.slice(entry.value)
    }

    /// The decoded text of a text value.
    pub fn text(&self, entry: &Entry) -> Option<&str> {
        (entry.shape == ValueShape::Text).then(|| self.slice(entry.decoded))
    }

    /// The comments on the lines before `entry`.
    pub fn leading_comments(&self, entry: &Entry) -> impl Iterator<Item = &str> {
        self.comment_range(entry.leading)
    }

    /// The comment that ends the line of `entry`.
    pub fn trailing_comment(&self, entry: &Entry) -> Option<&str> {
        self.comment(entry.trailing)
    }

    /// The comments after everything else, at the end of the file.
    pub fn tail_comments(&self) -> impl Iterator<Item = &str> {
        self.comment_range(self.tail)
    }

    /// The name of `object`.
    pub fn object_name(&self, object: &ObjectNode) -> Option<&str> {
        self.optional(object.name)
    }

    /// The order key of `object` among its siblings.
    pub fn object_order(&self, object: &ObjectNode) -> &str {
        self.slice(object.order)
    }

    /// The variant `object` chooses, when it is an instance.
    pub fn object_variant(&self, object: &ObjectNode) -> Option<&str> {
        self.optional(object.variant)
    }

    /// The path hint of the document `object` is an instance of.
    pub fn instance_path(&self, object: &ObjectNode) -> Option<&str> {
        self.optional(object.instance_path)
    }

    /// The key of `object` in its file of origin.
    pub fn source_key(&self, object: &ObjectNode) -> Option<&str> {
        self.optional(object.source_key)
    }

    /// The decoded text of the header key `key`.
    pub fn head_text(&self, key: &str) -> Option<&str> {
        let head = self.head_tables().first()?;
        self.entry(head, key).and_then(|entry| self.text(entry))
    }

    pub(crate) fn slice(&self, span: Span32) -> &str {
        span.of(&self.text)
    }

    fn optional(&self, span: Span32) -> Option<&str> {
        (!span.is_empty()).then(|| self.slice(span))
    }

    pub(crate) fn table_range(&self, (start, end): (u32, u32)) -> &[Table] {
        self.tables
            .get(start as usize..end as usize)
            .unwrap_or_default()
    }

    pub(crate) fn comment(&self, index: u32) -> Option<&str> {
        (index != NONE)
            .then(|| self.comments.get(index as usize))
            .flatten()
            .map(|&span| self.slice(span))
    }

    pub(crate) fn comment_range(&self, (start, end): (u32, u32)) -> impl Iterator<Item = &str> {
        self.comments
            .get(start as usize..end as usize)
            .unwrap_or_default()
            .iter()
            .map(|&span| self.slice(span))
    }

    // ---- building ----

    /// Stores a text; its span.
    pub(crate) fn store(&mut self, text: &str) -> Span32 {
        let (start, end) = stored(&mut self.text, text);
        Span32 { start, end }
    }

    /// Stores a comment; its index.
    pub(crate) fn store_comment(&mut self, text: &str) -> u32 {
        let span = self.store(text);
        self.comments.push(span);
        to_u32(self.comments.len() - 1)
    }

    /// Sets the schema directive.
    pub fn set_schema(&mut self, path: Option<&str>) {
        self.schema = path.map(|path| self.store(path));
    }

    /// Records the format of the tree; its `format` key is an entry of the header, pushed
    /// like the others.
    pub fn set_format(&mut self, format: DocumentFormat) {
        self.format = Some(format);
    }

    /// Begins a table of `kind`, named `name` (`version` for a component), in the current
    /// section; the entries pushed next go to it.
    pub fn begin_table(&mut self, kind: TableKind, name: &str, version: u32) {
        let name = self.store(name);
        self.begin_table_span(kind, name, version);
    }

    /// The same, the name already in the buffer.
    pub(crate) fn begin_table_span(&mut self, kind: TableKind, name: Span32, version: u32) {
        let at = to_u32(self.entries.len());
        self.tables.push(Table {
            kind,
            name,
            version,
            entries: (at, at),
            leading: (0, 0),
            trailing: NONE,
        });
        self.extend_section();
    }

    fn extend_section(&mut self) {
        let end = to_u32(self.tables.len());
        match self.section {
            Section::Head => {
                if self.head.1 == self.head.0 {
                    self.head.0 = end - 1;
                }
                self.head.1 = end;
            }
            Section::Trailer => {
                if self.trailer.1 == self.trailer.0 {
                    self.trailer.0 = end - 1;
                }
                self.trailer.1 = end;
            }
            Section::Objects => {
                if let Some(object) = self
                    .open_object
                    .and_then(|at| self.objects.get_mut(at as usize))
                {
                    object.tables.1 = end;
                }
            }
        }
    }

    /// Pushes an entry to the last table: `value` is its canonical text, as the writer of
    /// values writes it.
    pub fn push_entry(&mut self, key: &str, value: &str, shape: ValueShape) {
        let key = self.store(key);
        let value = self.store(value);
        self.push_stored(key, value, Span32::EMPTY, shape);
    }

    /// Pushes a text entry to the last table, written as a TOML string.
    pub fn push_text(&mut self, key: &str, text: &str) {
        let key = self.store(key);
        let start = to_u32(self.text.len());
        write_text(text, true, &mut self.text);
        let value = Span32 {
            start,
            end: to_u32(self.text.len()),
        };
        let decoded = self.decoded_of(value, text);
        self.push_stored(key, value, decoded, ValueShape::Text);
    }

    /// The decoded text `text` of the string written at `value`: the inside of its quotes
    /// when the writing added no escape, a copy stored after it otherwise.
    pub(crate) fn decoded_of(&mut self, value: Span32, text: &str) -> Span32 {
        let inside = Span32 {
            start: value.start.saturating_add(1),
            end: value.end.saturating_sub(1),
        };
        let quoted = self.slice(value).starts_with('"');
        if quoted && inside.start <= inside.end && self.slice(inside) == text {
            return inside;
        }
        self.store(text)
    }

    /// The lengths of the tree and the ranges a component being written changes: what a
    /// writing that fails comes back to.
    #[cfg(feature = "engine")]
    pub(crate) fn mark(&self) -> TreeMark {
        TreeMark {
            text: to_u32(self.text.len()),
            entries: to_u32(self.entries.len()),
            comments: to_u32(self.comments.len()),
            tables: to_u32(self.tables.len()),
            head: self.head,
            trailer: self.trailer,
            object_tables: self
                .open_object
                .and_then(|at| self.objects.get(at as usize))
                .map(|object| object.tables),
        }
    }

    /// Comes back to `mark`: what was added since is gone.
    #[cfg(feature = "engine")]
    pub(crate) fn rewind(&mut self, mark: TreeMark) {
        self.text.truncate(mark.text as usize);
        self.entries.truncate(mark.entries as usize);
        self.comments.truncate(mark.comments as usize);
        self.tables.truncate(mark.tables as usize);
        self.head = mark.head;
        self.trailer = mark.trailer;
        if let Some(tables) = mark.object_tables
            && let Some(object) = self
                .open_object
                .and_then(|at| self.objects.get_mut(at as usize))
        {
            object.tables = tables;
        }
        if let Some(table) = self.tables.last_mut() {
            table.entries.1 = table.entries.1.min(mark.entries);
        }
    }

    pub(crate) fn push_stored(
        &mut self,
        key: Span32,
        value: Span32,
        decoded: Span32,
        shape: ValueShape,
    ) {
        self.entries.push(Entry {
            key,
            value,
            decoded,
            shape,
            leading: (0, 0),
            trailing: NONE,
        });
        let end = to_u32(self.entries.len());
        if let Some(table) = self.tables.last_mut() {
            table.entries.1 = end;
        }
    }

    /// Begins the header: its keys table, then its tables.
    pub fn begin_head(&mut self) {
        self.section = Section::Head;
        self.begin_table(TableKind::Head, "", 0);
    }

    /// Begins an object of identity `id`: its keys table, whose first entry is `id`. The
    /// other keys and the blocks follow; `end_object` puts them in canonical order.
    pub fn begin_object(&mut self, id: StableId) {
        self.section = Section::Objects;
        let at = to_u32(self.objects.len());
        let first_table = to_u32(self.tables.len());
        self.objects.push(ObjectNode {
            id,
            parent: None,
            order: Span32::EMPTY,
            name: Span32::EMPTY,
            instance_of: None,
            instance_path: Span32::EMPTY,
            variant: Span32::EMPTY,
            load: LoadMode::Eager,
            source_key: Span32::EMPTY,
            tables: (first_table, first_table),
            offset: 0,
        });
        self.open_object = Some(at);
        self.index.entry(id).or_insert(at);
        self.begin_table(TableKind::ObjectKeys, "", 0);
        let mut text = [0_u8; t3dd_base::STABLE_ID_TEXT_BYTES];
        id.write_text(&mut text);
        self.push_text("id", core::str::from_utf8(&text).unwrap_or_default());
    }

    /// Records that the object being built is an instance of the document `document`,
    /// whose file was last at `path`: what its `instance_of` key holds.
    pub fn set_instance(&mut self, document: StableId, path: Option<&str>) {
        let path = path.map_or(Span32::EMPTY, |path| self.store(path));
        if let Some(object) = self
            .open_object
            .and_then(|at| self.objects.get_mut(at as usize))
        {
            object.instance_of = Some(document);
            object.instance_path = path;
        }
    }

    /// Ends the object being built: its keys and blocks in canonical order, the keys the
    /// tree reads directly taken from its keys table.
    pub fn end_object(&mut self) {
        let Some(at) = self.open_object.take() else {
            return;
        };
        let Some(object) = self.objects.get(at as usize).copied() else {
            return;
        };
        let (first, end) = object.tables;
        if let Some(keys) = self.tables.get(first as usize).copied() {
            self.sort_entries(keys.entries, object_key_rank);
            self.read_object_keys(at, keys);
        }
        self.sort_tables(first + 1, end);
    }

    /// Begins the tables after the objects.
    pub fn begin_trailer(&mut self) {
        self.section = Section::Trailer;
    }

    /// Ends the header: its keys and tables in canonical order.
    pub fn end_head(&mut self) {
        let (first, end) = self.head;
        if let Some(keys) = self.tables.get(first as usize).copied()
            && keys.kind == TableKind::Head
        {
            self.sort_entries(keys.entries, head_key_rank);
            self.sort_tables(first + 1, end);
        } else {
            self.sort_tables(first, end);
        }
    }

    /// Takes the keys the tree reads directly from the keys table of the object at `at`.
    fn read_object_keys(&mut self, at: u32, keys: Table) {
        let mut found = ObjectKeys::default();
        let entries = self
            .entries
            .get(keys.entries.0 as usize..keys.entries.1 as usize)
            .unwrap_or_default();
        for entry in entries {
            let key = self.slice(entry.key);
            match key {
                PARENT => found.parent = entry.decoded,
                "order" => found.order = entry.decoded,
                "name" => found.name = entry.decoded,
                "variant" => found.variant = entry.decoded,
                "source_key" => found.source_key = entry.decoded,
                "load" => found.load = LoadMode::parse(self.slice(entry.decoded)),
                _ => {}
            }
        }
        let parent = StableId::parse(self.slice(found.parent)).ok();
        if let Some(object) = self.objects.get_mut(at as usize) {
            object.parent = parent;
            object.order = found.order;
            object.name = found.name;
            object.variant = found.variant;
            object.source_key = found.source_key;
            object.load = found.load.unwrap_or_default();
        }
    }

    /// Sorts the entries of a range by the rank of their key, the others after in their
    /// order (the order their keys were stored in, which is the order they were pushed).
    fn sort_entries(&mut self, (start, end): (u32, u32), rank: fn(&str) -> u8) {
        let text = &self.text;
        if let Some(entries) = self.entries.get_mut(start as usize..end as usize) {
            entries.sort_unstable_by_key(|entry| (rank(entry.key.of(text)), entry.key.start));
        }
    }

    /// Sorts the tables of a range in canonical order.
    fn sort_tables(&mut self, start: u32, end: u32) {
        let Self {
            text,
            entries,
            tables,
            sort_scratch,
            ..
        } = self;
        let Some(range) = tables.get_mut(start as usize..end as usize) else {
            return;
        };
        let keys = TableKeys { text, entries };
        // The key of each table, its group read from the tables before it.
        let mut group = 0_u32;
        let mut track: ([Span32; ADDRESS_TEXTS], u32) = ([Span32::EMPTY; ADDRESS_TEXTS], 0);
        let order = sort_scratch;
        order.clear();
        for (index, table) in range.iter().enumerate() {
            let mut key = TableSortKey {
                rank: table_rank(table.kind),
                group: 0,
                major: 0,
                texts: [Span32::EMPTY; ADDRESS_TEXTS],
                owner: 0,
                minor: 0,
                version: 0,
                original: to_u32(index),
            };
            match table.kind {
                TableKind::Settings => key.texts[0] = table.name,
                TableKind::Component => {
                    key.texts[0] = table.name;
                    key.version = table.version;
                }
                TableKind::Variant => {
                    group += 1;
                    key.group = group;
                }
                TableKind::VariantOverride => {
                    key.group = group;
                    key.major = 1;
                    key.texts = keys.target_component_field(table);
                }
                TableKind::Override | TableKind::ObjectOverride | TableKind::Removed => {
                    key.texts = keys.target_component_field(table);
                }
                TableKind::Track => {
                    track = (keys.target_component_field(table), to_u32(index));
                    key.texts = track.0;
                    key.owner = track.1;
                }
                TableKind::Curve => {
                    // After its own track, even when two tracks have the same target.
                    key.texts = track.0;
                    key.owner = track.1;
                    key.minor = 1;
                }
                TableKind::Head
                | TableKind::Include
                | TableKind::ObjectKeys
                | TableKind::Meta
                | TableKind::Other { .. }
                | TableKind::Kept => {}
            }
            order.push((key, *table));
        }
        // Every key ends with the original rank: the order is total, the sort needs no
        // stability, and allocates nothing.
        order.sort_unstable_by(|(a, _), (b, _)| a.compare(b, keys.text));
        for (slot, (_, table)) in range.iter_mut().zip(order.iter()) {
            *slot = *table;
        }
    }
}

/// The keys of an object the tree reads directly.
#[derive(Default)]
struct ObjectKeys {
    parent: Span32,
    order: Span32,
    name: Span32,
    variant: Span32,
    source_key: Span32,
    load: Option<LoadMode>,
}

/// The keys of the header in the canonical order: the order of the variants is the order of
/// the file.
#[derive(Clone, Copy)]
enum HeadKey {
    Format,
    Id,
    Layout,
    Shards,
    /// The keys of a cell delta.
    Cell,
    Base,
    /// The others, after, in their order.
    Other,
}

/// The rank of a key of the header: `format`, `id`, `layout`, `shards`, then those of a
/// cell delta, then the others in their order.
fn head_key_rank(key: &str) -> u8 {
    (match key {
        "format" => HeadKey::Format,
        "id" => HeadKey::Id,
        "layout" => HeadKey::Layout,
        "shards" => HeadKey::Shards,
        "cell" => HeadKey::Cell,
        "base" => HeadKey::Base,
        _ => HeadKey::Other,
    }) as u8
}

/// The keys of an object in the canonical order (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/003-architecture-format-et-migration.md §3.4): the order of the
/// variants is the order of the file.
#[derive(Clone, Copy)]
enum ObjectKey {
    Id,
    Name,
    Parent,
    Order,
    InstanceOf,
    Variant,
    Load,
    SourceKey,
    /// The others, after, in their order.
    Other,
}

/// The rank of a key of an object (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/003-architecture-format-et-migration.md §3.4).
fn object_key_rank(key: &str) -> u8 {
    (match key {
        "id" => ObjectKey::Id,
        "name" => ObjectKey::Name,
        PARENT => ObjectKey::Parent,
        "order" => ObjectKey::Order,
        "instance_of" => ObjectKey::InstanceOf,
        "variant" => ObjectKey::Variant,
        "load" => ObjectKey::Load,
        "source_key" => ObjectKey::SourceKey,
        _ => ObjectKey::Other,
    }) as u8
}

/// The groups of tables in the canonical order: the order of the variants is the order of
/// the file.
#[derive(Clone, Copy)]
enum TableRank {
    /// The header and the keys of an object.
    Head,
    /// The settings, the components and the blocks kept.
    Values,
    /// The inclusions and the overrides of an object.
    Inclusions,
    /// The variants and the tracks, with their children.
    Groups,
    /// The overrides of an instance and the metadata.
    Overrides,
    /// The objects removed.
    Removed,
    /// Any other table.
    Other,
}

/// The rank of a kind of table in the canonical order.
fn table_rank(kind: TableKind) -> u8 {
    (match kind {
        TableKind::Head | TableKind::ObjectKeys => TableRank::Head,
        TableKind::Settings | TableKind::Component | TableKind::Kept => TableRank::Values,
        TableKind::Include | TableKind::ObjectOverride => TableRank::Inclusions,
        TableKind::Variant | TableKind::VariantOverride | TableKind::Track | TableKind::Curve => {
            TableRank::Groups
        }
        TableKind::Override | TableKind::Meta => TableRank::Overrides,
        TableKind::Removed => TableRank::Removed,
        TableKind::Other { .. } => TableRank::Other,
    }) as u8
}

/// Fixed (format): the key of an override, a track, a removed object that names the object
/// aimed at.
pub(crate) const TARGET: &str = "target";

/// Fixed (format): the key of an override or a track that names the component it changes.
pub(crate) const COMPONENT: &str = "component";

/// Fixed (format): the key of an override or a track that names the field it changes.
pub(crate) const FIELD: &str = "field";

/// Fixed (format): the key of an override that gives the new value of its field.
#[cfg(feature = "engine")]
pub(crate) const VALUE: &str = "value";

/// Fixed (format): the key of an override that adds its component, with its value.
#[cfg(feature = "engine")]
pub(crate) const ADD: &str = "add";

/// Fixed (format): the key of an override that removes its component, or its object.
#[cfg(feature = "engine")]
pub(crate) const REMOVE: &str = "remove";

/// Fixed (format): the key that names the parent of an object, in its record and in an
/// override that gives it a new one.
pub(crate) const PARENT: &str = "parent";

/// The keys by which an override, a track or a removed object is ordered and merged, in
/// their order: its target, its component and its field; the one list of them, which the
/// comparison reads too.
pub(crate) const ADDRESS_KEYS: &[&str] = &[TARGET, COMPONENT, FIELD];

/// The texts of those keys a table holds.
const ADDRESS_TEXTS: usize = ADDRESS_KEYS.len();

/// What the order of the tables compares.
#[derive(Clone, Copy, Debug)]
struct TableSortKey {
    rank: u8,
    group: u32,
    major: u8,
    texts: [Span32; ADDRESS_TEXTS],
    /// The original rank of the track a curve belongs to, and of a track itself.
    owner: u32,
    minor: u8,
    /// The version of a component block, after its name.
    version: u32,
    original: u32,
}

impl TableSortKey {
    fn compare(&self, other: &Self, text: &str) -> core::cmp::Ordering {
        self.rank
            .cmp(&other.rank)
            .then(self.group.cmp(&other.group))
            .then(self.major.cmp(&other.major))
            .then_with(|| {
                self.texts
                    .iter()
                    .zip(&other.texts)
                    .map(|(a, b)| a.of(text).cmp(b.of(text)))
                    .find(|ordering| ordering.is_ne())
                    .unwrap_or(core::cmp::Ordering::Equal)
            })
            .then(self.owner.cmp(&other.owner))
            .then(self.minor.cmp(&other.minor))
            .then(self.version.cmp(&other.version))
            .then(self.original.cmp(&other.original))
    }
}

/// Reads the keys of a table while the tables are sorted.
struct TableKeys<'a> {
    text: &'a str,
    entries: &'a [Entry],
}

impl TableKeys<'_> {
    /// The values of `target`, `component` and `field`, by which overrides and tracks are
    /// ordered and merged.
    fn target_component_field(&self, table: &Table) -> [Span32; ADDRESS_TEXTS] {
        let mut found = [Span32::EMPTY; ADDRESS_TEXTS];
        let entries = self
            .entries
            .get(table.entries.0 as usize..table.entries.1 as usize)
            .unwrap_or_default();
        for entry in entries {
            let key = entry.key.of(self.text);
            if let Some(slot) = found
                .iter_mut()
                .zip(ADDRESS_KEYS)
                .find_map(|(slot, &known)| (known == key).then_some(slot))
            {
                *slot = entry.value;
            }
        }
        found
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_text_written_without_escape_is_decoded_in_place() -> Result<(), &'static str> {
        let mut tree = SourceTree::new();
        tree.begin_head();
        tree.push_text("plain", "a text");
        tree.push_text("escaped", "a \"quoted\" text");
        let plain = tree.entries.first().copied().ok_or("the plain text")?;
        let inside = Span32 {
            start: plain.value.start + 1,
            end: plain.value.end - 1,
        };
        assert_eq!(plain.decoded, inside, "the inside of the quotes, no copy");
        assert_eq!(tree.text(&plain), Some("a text"));
        let escaped = tree.entries.get(1).copied().ok_or("the escaped text")?;
        assert_eq!(tree.text(&escaped), Some("a \"quoted\" text"));
        assert!(
            escaped.decoded.start >= escaped.value.end,
            "a copy after the value"
        );
        Ok(())
    }

    #[cfg(feature = "engine")]
    #[test]
    fn a_rewind_gives_back_the_lengths_before() {
        let mut tree = SourceTree::new();
        tree.begin_head();
        tree.push_text("format", "t3dd.scene.v1");
        tree.begin_object(StableId::from_parts(1, 2));
        tree.push_text("name", "kept");
        let lengths = |tree: &SourceTree| {
            (
                tree.text.len(),
                tree.entries.len(),
                tree.comments.len(),
                tree.tables.len(),
                tree.objects.first().map(|object| object.tables),
            )
        };
        let before = lengths(&tree);
        let mark = tree.mark();
        tree.begin_table(TableKind::Component, "test.gone", 1);
        tree.push_text("label", "gone");
        tree.store_comment("# gone");
        assert_ne!(lengths(&tree), before);
        tree.rewind(mark);
        assert_eq!(lengths(&tree), before);
    }
}
