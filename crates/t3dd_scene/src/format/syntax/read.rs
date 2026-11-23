//! The reading of a source file into its syntax tree: cut into blocks, each block read alone
//! into a tree of values, then put into the syntax tree in canonical order and text. Any TOML
//! that respects the grammar of the format is read; what this reader does not know is kept,
//! and what the format reserves is kept and said (`scene.reserved_key_kept`).

use t3dd_base::{StableId, read_unsigned_decimal};

use crate::format::codes;
use crate::format::error::{ParseProblem, SceneError};
use crate::format::syntax::class::DocumentFormat;
use crate::format::syntax::cut::{Blocks, SCHEMA_PREFIX, cut_blocks};
use crate::format::syntax::events::{DriveMode, Driver};
use crate::format::syntax::position::{LineCursor, conflict_marker, spot_at};
use crate::format::syntax::scalars::write_key;
use crate::format::syntax::tree::{Section, SourceTree, Span32, TableKind, ValueShape};
use crate::format::syntax::value::{NONE, NodeKind, ROOT, ValueTree, WalkFrame, flag, to_u32};

/// The keys of the header the format reserves for a later use: kept and written again by
/// this version, which says so (docs/design/scene.md §3.20, §3.22.2, §3.22.7).
pub const RESERVED_HEAD_KEYS: [&str; 6] = [
    "sublayers",
    "up_axis",
    "meters_per_unit",
    "source_units",
    "purpose",
    "thumbnail",
];

/// The keys of an `instance_of` the format reserves (§3.20).
pub const RESERVED_INSTANCE_KEYS: [&str; 2] = ["time_offset", "time_scale"];

/// The kinds of curve this version knows; any other is kept, never evaluated (§3.20).
pub const KNOWN_CURVE_KINDS: [&str; 5] = ["step", "linear", "hermite", "bezier", "event"];

/// The edges of a curve this version knows (`before`, `after`).
pub const KNOWN_CURVE_EDGES: [&str; 3] = ["hold", "repeat", "extend"];

/// The kind of curve whose keys trigger named events (§3.22.3).
const EVENT_CURVE: &str = "event";

/// What a stable type name and its version are separated by, in the key of a block.
pub(crate) const VERSION_SEPARATOR: char = '@';

/// The buffers of a reading of syntax, kept from one file to the next: a warm reader
/// allocates nothing more than the tree it fills.
#[derive(Default)]
pub struct SyntaxReader {
    pub(crate) driver: Driver,
    pub(crate) values: ValueTree,
    blocks: Blocks,
    pub(crate) walk: Vec<WalkFrame>,
    /// The lines of the remarks, counted forward.
    pub(crate) lines: LineCursor,
}

/// Reads `text` into `out`, by syntax only: the tree the merge and the diff work on.
pub fn read_source_tree(text: &str, out: &mut SourceTree) -> Result<(), SceneError> {
    SyntaxReader::new().read(text, out)
}

impl SyntaxReader {
    /// A reader with empty buffers.
    pub fn new() -> Self {
        Self {
            values: ValueTree::new(),
            ..Self::default()
        }
    }

    /// Reads `text` into `out`.
    pub fn read(&mut self, text: &str, out: &mut SourceTree) -> Result<(), SceneError> {
        if u32::try_from(text.len()).is_err() {
            return Err(SceneError::FileTooLarge);
        }
        let mut blocks = core::mem::take(&mut self.blocks);
        cut_blocks(text, &mut blocks);
        let read = self.read_head(text, &blocks, out).and_then(|_| {
            let mut tail = self.values.tail_comments();
            for block in &blocks.objects {
                self.read_block(text, block.clone(), out, Part::Objects)?;
                tail = self.values.tail_comments();
            }
            if let Some(range) = tail {
                out.tail = copy_comments(&self.values, range, out);
            }
            Ok(())
        });
        self.blocks = blocks;
        read
    }

    /// Reads the header of `text`, already cut into `blocks`, into `out`: the schema
    /// directive, the keys, the tables of the header; the format they name.
    pub(crate) fn read_head(
        &mut self,
        text: &str,
        blocks: &Blocks,
        out: &mut SourceTree,
    ) -> Result<DocumentFormat, SceneError> {
        out.clear();
        self.lines = LineCursor::new();
        if let Some(schema) = blocks.schema.clone() {
            let path = text
                .get(schema)
                .and_then(|line| line.strip_prefix(SCHEMA_PREFIX))
                .unwrap_or_default();
            out.set_schema(Some(path.trim()));
        }
        self.read_block(text, blocks.header.clone(), out, Part::Head)?;
        let format = head_format(out, text)?;
        out.set_format(format);
        out.end_head();
        Ok(format)
    }

    /// Reads one block of `text` and puts it in `out`.
    fn read_block(
        &mut self,
        text: &str,
        block: core::ops::Range<usize>,
        out: &mut SourceTree,
        part: Part,
    ) -> Result<(), SceneError> {
        let piece = text.get(block.clone()).unwrap_or_default();
        self.values.clear();
        if let Some(at) = self
            .driver
            .run(piece, block.start, DriveMode::Full, &mut self.values)
        {
            return Err(parse_failure(text, &block, at, &mut LineCursor::new()));
        }
        if let Some((at, problem)) = self.values.error() {
            return Err(SceneError::ParseFailed(
                spot_at(text, at as usize, None),
                problem,
            ));
        }
        let mut flush = Flush {
            values: &self.values,
            walk: &mut self.walk,
            lines: &mut self.lines,
            text,
            out,
        };
        flush.root(part)
    }
}

/// The error of a block that is not TOML: at the conflict marker it holds, if any; its
/// spot counted forward by `lines`.
pub(crate) fn parse_failure(
    text: &str,
    block: &core::ops::Range<usize>,
    at: usize,
    lines: &mut LineCursor,
) -> SceneError {
    let piece = text.get(block.clone()).unwrap_or_default();
    match conflict_marker(piece) {
        Some(marker) => SceneError::ParseFailed(
            lines.spot(text, block.start + marker, None),
            ParseProblem::ConflictMarker,
        ),
        None => SceneError::ParseFailed(lines.spot(text, at, None), ParseProblem::Syntax),
    }
}

/// The format of the tree from its `format` key.
fn head_format(out: &SourceTree, text: &str) -> Result<DocumentFormat, SceneError> {
    let unknown = SceneError::FormatUnknown(spot_at(text, 0, None));
    let format = out
        .head_text("format")
        .and_then(DocumentFormat::parse)
        .ok_or(unknown)?;
    if format.is_too_new() {
        return Err(SceneError::FormatTooNew {
            read: format.version,
            engine: format.class.current_version(),
        });
    }
    Ok(format)
}

/// The part of the file a block comes from.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Part {
    /// The header, before the first object.
    Head,
    /// The blocks of the objects.
    Objects,
}

/// Puts the tree of values of one block into the syntax tree.
pub(crate) struct Flush<'a> {
    pub(crate) values: &'a ValueTree,
    pub(crate) walk: &'a mut Vec<WalkFrame>,
    pub(crate) lines: &'a mut LineCursor,
    pub(crate) text: &'a str,
    pub(crate) out: &'a mut SourceTree,
}

impl Flush<'_> {
    fn grammar(&mut self, node: u32, expected: &'static str) -> SceneError {
        let at = self.values.node(node).map_or(0, |node| node.start);
        SceneError::ParseFailed(
            self.lines.spot(self.text, at as usize, None),
            ParseProblem::Grammar(expected),
        )
    }

    fn remark(
        &mut self,
        code: t3dd_base::ErrorCode,
        node: u32,
        object: Option<StableId>,
        subject: &str,
    ) {
        let at = self.values.node(node).map_or(0, |node| node.start);
        let spot = self.lines.spot(self.text, at as usize, object);
        self.out.remarks.add(code, spot, subject);
    }

    /// Whether `node` is a list of tables.
    fn is_table_list(&self, node: u32) -> bool {
        is_table_list(self.values, node)
    }

    /// Puts the children of the root, the part of the file being `part`.
    fn root(&mut self, part: Part) -> Result<(), SceneError> {
        if part == Part::Head {
            self.out.begin_head();
            for child in self.values.children(ROOT) {
                if !self.is_section(child) {
                    self.entry(child);
                    self.head_key_remarks(child);
                }
            }
        }
        for child in self.values.children(ROOT) {
            if !self.is_section(child) {
                if part == Part::Objects {
                    return Err(self.grammar(child, "a key of the header before the objects"));
                }
                continue;
            }
            let key = self.values.key(child);
            match key {
                "object" => {
                    if self.out.section == Section::Trailer {
                        return Err(
                            self.grammar(child, "the objects before the tables that end the file")
                        );
                    }
                    for item in self.values.children(child) {
                        self.object(item, true)?;
                    }
                }
                "merge_conflict" => {
                    self.out.begin_trailer();
                    self.other_tables(child, key)?;
                }
                _ if part == Part::Objects || self.out.section != Section::Head => {
                    return Err(self.grammar(child, "the tables of the header before the objects"));
                }
                "settings" => self.settings(child),
                "include" => self.list_of(child, TableKind::Include),
                "variant" => self.variants(child)?,
                "override" => self.list_of(child, TableKind::Override),
                "removed" => self.list_of(child, TableKind::Removed),
                _ => self.other_tables(child, key)?,
            }
        }
        Ok(())
    }

    /// Whether a child of the root is a table section rather than a key of the header: a
    /// table opened by a header line or a dotted key, or a list of `[[…]]` tables.
    fn is_section(&self, node: u32) -> bool {
        self.values
            .node(node)
            .is_some_and(|found| match found.kind {
                NodeKind::Table => found.flags & flag::INLINE == 0,
                NodeKind::List => found.flags & flag::TABLE_ARRAY != 0,
                _ => false,
            })
    }

    fn head_key_remarks(&mut self, node: u32) {
        let key = self.values.key(node);
        if RESERVED_HEAD_KEYS.contains(&key) {
            self.remark(codes::RESERVED_KEY_KEPT, node, None, key);
        }
    }

    /// One table per child table of `[settings]`; its other keys in a table `[settings]`.
    fn settings(&mut self, node: u32) {
        let mut loose = false;
        for child in self.values.children(node) {
            if self.values.kind(child) == NodeKind::Table {
                let name = self.values.key(child);
                self.table(child, TableKind::Settings, name, 0, NONE);
            } else {
                loose = true;
            }
        }
        if loose {
            self.out
                .begin_table(TableKind::Other { array: false }, "settings", 0);
            self.copy_comments_of(node);
            for child in self.values.children(node) {
                if self.values.kind(child) != NodeKind::Table {
                    self.entry(child);
                }
            }
        }
    }

    /// One table of `kind` per item of the list of tables `node`.
    fn list_of(&mut self, node: u32, kind: TableKind) {
        for item in self.values.children(node) {
            self.table(item, kind, "", 0, NONE);
        }
    }

    /// The variants, each followed by its overrides.
    fn variants(&mut self, node: u32) -> Result<(), SceneError> {
        if !self.is_table_list(node) {
            return Err(self.grammar(node, "`variant` as a list of tables"));
        }
        for item in self.values.children(node) {
            let overrides = self.values.find(item, "override");
            self.table(item, TableKind::Variant, "", 0, overrides.unwrap_or(NONE));
            if let Some(overrides) = overrides {
                self.list_of(overrides, TableKind::VariantOverride);
            }
        }
        Ok(())
    }

    /// A table this reader does not know, kept under its path.
    fn other_tables(&mut self, node: u32, key: &str) -> Result<(), SceneError> {
        // The path once, in canonical text; every table of the list names it.
        let start = to_u32(self.out.text.len());
        write_key(key, &mut self.out.text);
        let path = Span32 {
            start,
            end: to_u32(self.out.text.len()),
        };
        match self.values.kind(node) {
            NodeKind::List => {
                for item in self.values.children(node) {
                    self.table_named(item, TableKind::Other { array: true }, path, 0, NONE);
                }
            }
            NodeKind::Table => {
                self.table_named(node, TableKind::Other { array: false }, path, 0, NONE);
            }
            _ => return Err(self.grammar(node, "a table")),
        }
        Ok(())
    }

    /// Puts the table `node` as a table of `kind`, its children as entries but `skip`.
    fn table(&mut self, node: u32, kind: TableKind, name: &str, version: u32, skip: u32) {
        let name = self.out.store(name);
        self.table_named(node, kind, name, version, skip);
    }

    /// The same, the name already in the buffer of the tree.
    fn table_named(&mut self, node: u32, kind: TableKind, name: Span32, version: u32, skip: u32) {
        self.out.begin_table_span(kind, name, version);
        self.copy_comments_of(node);
        for child in self.values.children(node) {
            if child != skip {
                self.entry(child);
            }
        }
    }

    /// Copies the comments of the table `node` to the last table of the tree.
    fn copy_comments_of(&mut self, node: u32) {
        let Some(found) = self.values.node(node).copied() else {
            return;
        };
        let leading = copy_comments(self.values, found.leading, self.out);
        let trailing = copy_comment(self.values, found.trailing, self.out);
        if let Some(table) = self.out.tables.last_mut() {
            table.leading = leading;
            table.trailing = trailing;
        }
    }

    /// Puts the node `node` as an entry of the last table: its key, its canonical text, its
    /// decoded text and its comments.
    pub(crate) fn entry(&mut self, node: u32) {
        let Some(found) = self.values.node(node).copied() else {
            return;
        };
        let key = self.out.store(self.values.key(node));
        let start = to_u32(self.out.text.len());
        self.values
            .write_value(node, true, self.walk, &mut self.out.text);
        let value = Span32 {
            start,
            end: to_u32(self.out.text.len()),
        };
        let (shape, decoded) = match found.kind {
            NodeKind::Text(..) => (
                ValueShape::Text,
                self.out
                    .store(self.values.text_of(node).unwrap_or_default()),
            ),
            NodeKind::Int(_) => (ValueShape::Integer, Span32::EMPTY),
            NodeKind::Float(_) => (ValueShape::Float, Span32::EMPTY),
            NodeKind::Bool(_) => (ValueShape::Boolean, Span32::EMPTY),
            NodeKind::DateTime(..) => (ValueShape::DateTime, Span32::EMPTY),
            NodeKind::List => (ValueShape::List, Span32::EMPTY),
            NodeKind::Table | NodeKind::Unset => (ValueShape::Table, Span32::EMPTY),
        };
        self.out.push_stored(key, value, decoded, shape);
        let leading = copy_comments(self.values, found.leading, self.out);
        let trailing = copy_comment(self.values, found.trailing, self.out);
        if let Some(entry) = self.out.entries.last_mut() {
            entry.leading = leading;
            entry.trailing = trailing;
        }
    }

    /// Puts the object `node`: its keys, then, with `components`, its blocks; its overrides,
    /// tracks and metadata always.
    pub(crate) fn object(&mut self, node: u32, components: bool) -> Result<StableId, SceneError> {
        let id_node = self
            .values
            .find(node, "id")
            .ok_or_else(|| self.grammar(node, "an object with an `id`"))?;
        let id = self
            .values
            .text_of(id_node)
            .and_then(|text| StableId::parse(text).ok())
            .ok_or_else(|| self.grammar(id_node, "an `id` of the form `<16 hex>-<16 hex>`"))?;
        self.out.begin_object(id);
        if let Some(object) = self.out.objects.last_mut() {
            object.offset = self.values.node(node).map_or(0, |found| found.start);
        }
        self.copy_comments_of(node);
        // The key `id`, which `begin_object` wrote, takes the comments it had.
        if let Some(found) = self.values.node(id_node).copied() {
            let leading = copy_comments(self.values, found.leading, self.out);
            let trailing = copy_comment(self.values, found.trailing, self.out);
            if let Some(entry) = self.out.entries.last_mut() {
                entry.leading = leading;
                entry.trailing = trailing;
            }
        }
        let values = self.values;
        for child in values.children(node) {
            if child != id_node && block_of(values, child).is_none() {
                self.object_key(child, id)?;
            }
        }
        for child in values.children(node) {
            match block_of(values, child) {
                Some(Block::Component(name, version)) if components => {
                    self.table(child, TableKind::Component, name, version, NONE);
                }
                Some(Block::Overrides) => self.list_of(child, TableKind::ObjectOverride),
                Some(Block::Tracks) => self.tracks(child, id),
                Some(Block::Meta) => self.table(child, TableKind::Meta, "", 0, NONE),
                Some(Block::Component(..)) | None => {}
            }
        }
        self.out.end_object();
        Ok(id)
    }

    /// A key of an object.
    fn object_key(&mut self, node: u32, id: StableId) -> Result<(), SceneError> {
        let key = self.values.key(node);
        match key {
            "parent" => {
                let valid = self
                    .values
                    .text_of(node)
                    .is_some_and(|text| StableId::parse(text).is_ok());
                if !valid {
                    return Err(self.grammar(node, "a `parent` of the form `<16 hex>-<16 hex>`"));
                }
            }
            "instance_of" => self.instance_of(node, id)?,
            _ => {}
        }
        self.entry(node);
        Ok(())
    }

    /// The key `instance_of`: the document, its path hint, the reserved keys said.
    fn instance_of(&mut self, node: u32, id: StableId) -> Result<(), SceneError> {
        let document = self
            .values
            .find(node, "document")
            .and_then(|found| self.values.text_of(found))
            .and_then(|text| StableId::parse(text).ok())
            .ok_or_else(|| {
                self.grammar(
                    node,
                    "an `instance_of` with a `document` of the form `<16 hex>-<16 hex>`",
                )
            })?;
        let path = self
            .values
            .find(node, "path")
            .and_then(|found| self.values.text_of(found));
        self.out.set_instance(document, path);
        for child in self.values.children(node) {
            let key = self.values.key(child);
            if RESERVED_INSTANCE_KEYS.contains(&key) {
                self.remark(codes::RESERVED_KEY_KEPT, child, Some(id), key);
            }
        }
        Ok(())
    }

    /// The tracks of an object, each followed by its curve; kinds and events checked.
    fn tracks(&mut self, node: u32, id: StableId) {
        for item in self.values.children(node) {
            let curve = self
                .values
                .find(item, "curve")
                .filter(|&curve| self.values.kind(curve) == NodeKind::Table);
            self.table(item, TableKind::Track, "", 0, curve.unwrap_or(NONE));
            if let Some(curve) = curve {
                self.table(curve, TableKind::Curve, "", 0, NONE);
                self.check_curve(curve, id);
            }
        }
    }

    /// Says a kind or an edge of curve this version does not know, and a path given where
    /// the name of an event is due.
    fn check_curve(&mut self, curve: u32, id: StableId) {
        let kind = self
            .values
            .find(curve, "kind")
            .and_then(|found| self.values.text_of(found).map(|text| (found, text)));
        if let Some((found, kind)) = kind
            && !KNOWN_CURVE_KINDS.contains(&kind)
        {
            self.remark(codes::CURVE_KIND_UNKNOWN, found, Some(id), kind);
        }
        for edge in ["before", "after"] {
            let value = self
                .values
                .find(curve, edge)
                .and_then(|found| self.values.text_of(found).map(|text| (found, text)));
            if let Some((found, value)) = value
                && !KNOWN_CURVE_EDGES.contains(&value)
            {
                self.remark(codes::CURVE_KIND_UNKNOWN, found, Some(id), value);
            }
        }
        if kind.is_some_and(|(_, kind)| kind == EVENT_CURVE)
            && let Some(keys) = self.values.find(curve, "keys")
        {
            for key in self.values.children(keys) {
                let event = self
                    .values
                    .find(key, "v")
                    .and_then(|value| self.values.find(value, "event"))
                    .and_then(|found| self.values.text_of(found).map(|text| (found, text)));
                if let Some((found, name)) = event
                    && is_a_path(name)
                {
                    self.remark(codes::ASSET_PATH_REFUSED, found, Some(id), name);
                }
            }
        }
    }
}

/// Whether `node` is a list of tables.
fn is_table_list(values: &ValueTree, node: u32) -> bool {
    values.kind(node) == NodeKind::List
        && values
            .children(node)
            .all(|item| values.kind(item) == NodeKind::Table)
}

/// What the child `node` of an object is, when it is a block rather than a key.
pub(crate) fn block_of(values: &ValueTree, node: u32) -> Option<Block<'_>> {
    let key = values.key(node);
    let kind = values.kind(node);
    match key {
        "override" if is_table_list(values, node) => Some(Block::Overrides),
        "track" if is_table_list(values, node) => Some(Block::Tracks),
        "meta" if kind == NodeKind::Table => Some(Block::Meta),
        _ if kind == NodeKind::Table => {
            component_key(key).map(|(name, version)| Block::Component(name, version))
        }
        _ => None,
    }
}

/// What a child of an object is, when it is a block.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Block<'t> {
    /// A component block: its stable type name and its version.
    Component(&'t str, u32),
    /// The overrides.
    Overrides,
    /// The tracks.
    Tracks,
    /// The metadata.
    Meta,
}

/// The stable type name and the version of the key of a component block
/// (`"spatial.placement@1"`); `None` for any other key.
pub(crate) fn component_key(key: &str) -> Option<(&str, u32)> {
    let (name, version) = key.rsplit_once(VERSION_SEPARATOR)?;
    let version = u32::try_from(read_unsigned_decimal(version)?).ok()?;
    (!name.is_empty()).then_some((name, version))
}

/// Whether a text is a path to a file rather than a name: a name never holds a slash.
pub(crate) fn is_a_path(text: &str) -> bool {
    text.contains('/') || text.contains('\\')
}

/// Copies the comments `range` of `values` into `out`; their range there.
pub(crate) fn copy_comments(
    values: &ValueTree,
    (start, end): (u32, u32),
    out: &mut SourceTree,
) -> (u32, u32) {
    let first = to_u32(out.comments.len());
    for index in start..end {
        out.store_comment(values.comment(index));
    }
    (first, to_u32(out.comments.len()))
}

/// Copies the comment `index` of `values` into `out`; its index there.
pub(crate) fn copy_comment(values: &ValueTree, index: u32, out: &mut SourceTree) -> u32 {
    if index == NONE {
        return NONE;
    }
    out.store_comment(values.comment(index))
}
