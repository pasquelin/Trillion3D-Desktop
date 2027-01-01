//! The reading of a source file into its syntax tree: cut into blocks, each block read alone
//! into a tree of values, then put into the syntax tree in canonical order and text. Any TOML
//! that respects the grammar of the format is read; what this reader does not know is kept,
//! and what the format reserves is kept and said (`scene.reserved_key_kept`).

use t3dd_base::{StableId, read_unsigned_decimal};

use crate::format::codes;
use crate::format::error::{ParseProblem, SceneError};
use crate::format::syntax::class::DocumentFormat;
use crate::format::syntax::cut::{Blocks, SCHEMA_PREFIX, cut_blocks};
use crate::format::syntax::events::{DriveMode, Driver, Piece, PieceSink as _};
use crate::format::syntax::position::{LineCursor, conflict_marker};
use crate::format::syntax::scalars::write_key;
use crate::format::syntax::tree::{LoadMode, Section, SourceTree, Span32, TableKind, ValueShape};
use crate::format::syntax::value::{
    NONE, NodeKind, ROOT, ValueTree, WalkFrame, check_text_length, flag, to_u32,
};
use crate::format::syntax::write::{SHARD_COUNT_EXPECTED, is_shard_count};

/// Fixed (format): the keys of the header the format reserves for a later use: kept and
/// written again by this version, which says so (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md §3.20, §3.22.2, §3.22.7).
pub const RESERVED_HEAD_KEYS: [&str; 6] = [
    "sublayers",
    "up_axis",
    "meters_per_unit",
    "source_units",
    "purpose",
    "thumbnail",
];

/// Fixed (format): the keys of an `instance_of` the format reserves (§3.20).
pub const RESERVED_INSTANCE_KEYS: [&str; 2] = ["time_offset", "time_scale"];

/// Fixed (format): the kinds of curve this version knows; any other is kept, never evaluated
/// (§3.20).
pub const KNOWN_CURVE_KINDS: [&str; 5] = ["step", "linear", "hermite", "bezier", "event"];

/// Fixed (format): the edges of a curve this version knows (`before`, `after`).
pub const KNOWN_CURVE_EDGES: [&str; 3] = ["hold", "repeat", "extend"];

/// The kind of curve whose keys trigger named events (§3.22.3).
const EVENT_CURVE: &str = "event";

/// What a stable type name and its version are separated by, in the key of a block.
pub(crate) const VERSION_SEPARATOR: char = '@';

/// Fixed (format): the keys of the table of a component, `object` and its type
/// (`[object.<type>]`).
pub(crate) const COMPONENT_PATH_KEYS: usize = 2;

/// Fixed (format): the tables of the format at the root of a file: whatever the form they are
/// written in, they are read as tables, or refused.
const FORMAT_TABLES: [&str; 6] = [
    "settings", "include", "variant", "override", "removed", "object",
];

/// The key of the header that gives the count of shards of a document laid out in shards.
pub(crate) const SHARDS_KEY: &str = "shards";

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
    /// The comments that ended a block without a node after them (inside a value that ends
    /// it), carried to the next block, before its first node: their ranges in `carried_text`.
    carried: Vec<(u32, u32)>,
    carried_text: String,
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
        check_text_length(text.len())?;
        let mut blocks = core::mem::take(&mut self.blocks);
        cut_blocks(text, &mut blocks);
        let read = self
            .read_head(text, &blocks, out, Part::Head)
            .and_then(|_| self.read_objects(text, &blocks, out));
        self.blocks = blocks;
        read
    }

    /// Reads `text`, a file that holds objects alone (a shard of a document), into `out`: it
    /// names no format, and a key or a table of the header in it is refused.
    pub(crate) fn read_shard(
        &mut self,
        text: &str,
        out: &mut SourceTree,
    ) -> Result<(), SceneError> {
        check_text_length(text.len())?;
        let mut blocks = core::mem::take(&mut self.blocks);
        cut_blocks(text, &mut blocks);
        self.begin(out);
        out.section = Section::Objects;
        let read = self
            .read_block(text, blocks.header.clone(), out, Part::Objects)
            .and_then(|()| self.read_objects(text, &blocks, out));
        self.blocks = blocks;
        read
    }

    /// Empties `out` and what the reading of the file before left.
    fn begin(&mut self, out: &mut SourceTree) {
        out.clear();
        self.lines = LineCursor::new();
        self.carried.clear();
        self.carried_text.clear();
    }

    /// Reads the blocks of the objects of `text`, then the comments that end it.
    fn read_objects(
        &mut self,
        text: &str,
        blocks: &Blocks,
        out: &mut SourceTree,
    ) -> Result<(), SceneError> {
        for block in &blocks.objects {
            self.carry();
            self.read_block(text, block.clone(), out, Part::Objects)?;
        }
        // The comments after the last node of the file end it.
        out.tail = copy_comment_list(&self.values, self.values.tail_comments(), out);
        Ok(())
    }

    /// Keeps the comments after the last node of the block just read, for the next one.
    fn carry(&mut self) {
        self.carried.clear();
        self.carried_text.clear();
        for &index in self.values.tail_comments() {
            let start = to_u32(self.carried_text.len());
            self.carried_text.push_str(self.values.comment(index));
            self.carried.push((start, to_u32(self.carried_text.len())));
        }
    }

    /// Reads the header of `text`, already cut into `blocks`, into `out`: the schema
    /// directive, the keys, the tables of the header; the format they name. `part` says
    /// whether objects written inline in the header go to `out` (`Head`) or are left in the
    /// tree of values for the reader of records (`HeadOfRecords`).
    pub(crate) fn read_head(
        &mut self,
        text: &str,
        blocks: &Blocks,
        out: &mut SourceTree,
        part: Part,
    ) -> Result<DocumentFormat, SceneError> {
        self.begin(out);
        if let Some(schema) = blocks.schema.clone() {
            let path = text
                .get(schema)
                .and_then(|line| line.strip_prefix(SCHEMA_PREFIX))
                .unwrap_or_default();
            out.set_schema(Some(path.trim()));
        }
        self.read_block(text, blocks.header.clone(), out, part)?;
        // A missing or unknown format is said where its key lies, or where the header starts.
        let format_at = self
            .values
            .find(ROOT, "format")
            .and_then(|node| self.values.node(node))
            .map_or(blocks.header.start, |node| node.start as usize);
        let format = head_format(out, text, format_at, &mut self.lines)?;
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
        for &range in &self.carried {
            let comment = self
                .carried_text
                .get(range.0 as usize..range.1 as usize)
                .unwrap_or_default();
            self.values.piece(Piece::Comment {
                text: comment,
                start: block.start,
                own_line: true,
            });
        }
        self.carried.clear();
        if let Some(at) = self
            .driver
            .run(piece, block.start, DriveMode::Full, &mut self.values)
        {
            return Err(parse_failure(text, &block, at, &mut self.lines));
        }
        self.values.end_table();
        if let Some((at, problem)) = self.values.error() {
            return Err(SceneError::ParseFailed(
                self.lines.spot(text, at as usize, None),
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

/// The format of the tree from its `format` key, which lies at `at`.
fn head_format(
    out: &SourceTree,
    text: &str,
    at: usize,
    lines: &mut LineCursor,
) -> Result<DocumentFormat, SceneError> {
    let format = out
        .head_text("format")
        .and_then(DocumentFormat::parse)
        .ok_or_else(|| SceneError::FormatUnknown(lines.spot(text, at, None)))?;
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
    /// The header, its objects written inline left to the reader of records, which gives
    /// them one by one.
    HeadOfRecords,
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

    /// Puts the children of the root, the part of the file being `part`.
    fn root(&mut self, part: Part) -> Result<(), SceneError> {
        if part != Part::Objects {
            self.out.begin_head();
            for child in self.values.children(ROOT) {
                if !self.is_section(child) {
                    self.head_key(child)?;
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
                    self.list_of(child, None, "`object` as a list of tables, `[[object]]`")?;
                    if part == Part::HeadOfRecords {
                        // Read by the reader of records; what follows is after the objects.
                        self.out.section = Section::Objects;
                        continue;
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
                "settings" => self.settings(child)?,
                "include" => self.includes(child)?,
                "variant" => self.variants(child)?,
                "override" => self.list_of(
                    child,
                    Some(TableKind::Override),
                    "`override` as a list of tables, `[[override]]`",
                )?,
                "removed" => self.list_of(
                    child,
                    Some(TableKind::Removed),
                    "`removed` as a list of tables, `[[removed]]`",
                )?,
                _ => self.other_tables(child, key)?,
            }
        }
        Ok(())
    }

    /// Whether a child of the root is a table section rather than a key of the header: a
    /// table opened by a header line or a dotted key, a list of `[[…]]` tables, or any value
    /// of a table of the format, whatever its form (an inline form is read as the tables; any
    /// other is refused).
    fn is_section(&self, node: u32) -> bool {
        if FORMAT_TABLES.contains(&self.values.key(node)) {
            return true;
        }
        self.values
            .node(node)
            .is_some_and(|found| match found.kind {
                NodeKind::Table => found.flags & flag::INLINE == 0,
                NodeKind::List => found.flags & flag::TABLE_ARRAY != 0,
                _ => false,
            })
    }

    /// A key of the header: put as an entry; a reserved one said; `shards` checked.
    fn head_key(&mut self, node: u32) -> Result<(), SceneError> {
        let key = self.values.key(node);
        if key == SHARDS_KEY {
            let valid = match self.values.kind(node) {
                NodeKind::Int(count) => u32::try_from(count).is_ok_and(is_shard_count),
                _ => false,
            };
            if !valid {
                return Err(self.grammar(node, SHARD_COUNT_EXPECTED));
            }
        }
        self.entry(node);
        if RESERVED_HEAD_KEYS.contains(&key) {
            self.remark(codes::RESERVED_KEY_KEPT, node, None, key);
        }
        Ok(())
    }

    /// One table per child table of `[settings]`; its other keys in a table `[settings]`.
    /// Without other keys, the comments of `[settings]` go to its first table.
    fn settings(&mut self, node: u32) -> Result<(), SceneError> {
        if self.values.kind(node) != NodeKind::Table {
            return Err(self.grammar(node, "`settings` as a table, `[settings.<name>]`"));
        }
        let values = self.values;
        let loose = values
            .children(node)
            .any(|child| values.kind(child) != NodeKind::Table);
        let mut lead = (!loose).then_some(node);
        for child in values.children(node) {
            if values.kind(child) == NodeKind::Table {
                let name = self.out.store(values.key(child));
                self.out.begin_table_span(TableKind::Settings, name, 0);
                self.copy_table_comments(lead.take(), child);
                for entry in values.children(child) {
                    self.entry(entry);
                }
            }
        }
        if loose || lead.is_some() {
            self.out
                .begin_table(TableKind::Other { array: false }, "settings", 0);
            self.copy_comments_of(node);
            for child in values.children(node) {
                if values.kind(child) != NodeKind::Table {
                    self.entry(child);
                }
            }
        }
        Ok(())
    }

    /// Checks that `node` is a list of tables (`expected` says the form otherwise); with
    /// `kind`, puts one table of that kind per item.
    fn list_of(
        &mut self,
        node: u32,
        kind: Option<TableKind>,
        expected: &'static str,
    ) -> Result<(), SceneError> {
        if !is_table_list(self.values, node) {
            return Err(self.grammar(node, expected));
        }
        if let Some(kind) = kind {
            for item in self.values.children(node) {
                self.table(item, kind, "", 0, NONE);
            }
        }
        Ok(())
    }

    /// The `[[include]]` tables: each names the document it includes by its identity, or the
    /// file is refused at that table (`004-identites-compositions-et-documents.md` A15.7); a document that would vanish
    /// without a word is no inclusion.
    fn includes(&mut self, node: u32) -> Result<(), SceneError> {
        if is_table_list(self.values, node) {
            for item in self.values.children(node) {
                let named = self
                    .values
                    .find(item, "document")
                    .and_then(|document| self.values.text_of(document))
                    .is_some_and(|text| StableId::parse(text).is_ok());
                if !named {
                    return Err(self.grammar(item, "`document`, the identity of a document"));
                }
            }
        }
        self.list_of(
            node,
            Some(TableKind::Include),
            "`include` as a list of tables, `[[include]]`",
        )
    }

    /// The variants, each followed by its overrides.
    fn variants(&mut self, node: u32) -> Result<(), SceneError> {
        self.list_of(node, None, "`variant` as a list of tables, `[[variant]]`")?;
        for item in self.values.children(node) {
            let overrides = self.values.find(item, "override");
            self.table(item, TableKind::Variant, "", 0, overrides.unwrap_or(NONE));
            if let Some(overrides) = overrides {
                self.list_of(
                    overrides,
                    Some(TableKind::VariantOverride),
                    "`variant.override` as a list of tables, `[[variant.override]]`",
                )?;
            }
        }
        Ok(())
    }

    /// Puts the tables that end the file (`[[merge_conflict]]`) the root holds, after the
    /// objects: what the reader of records gives with the last block of the file.
    #[cfg(feature = "engine")]
    pub(crate) fn trailer(&mut self) -> Result<(), SceneError> {
        for child in self.values.children(ROOT) {
            let key = self.values.key(child);
            if key == crate::format::syntax::FILE_END_TABLE {
                self.out.begin_trailer();
                self.other_tables(child, key)?;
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
        self.copy_table_comments(None, node);
    }

    /// The same, the comments of the table `lead` before them: those of a table the tree
    /// does not keep, given to the first table under it.
    fn copy_table_comments(&mut self, lead: Option<u32>, node: u32) {
        let Some(found) = self.values.node(node).copied() else {
            return;
        };
        let first = to_u32(self.out.comments.len());
        if let Some(lead) = lead.and_then(|lead| self.values.node(lead).copied()) {
            copy_comments(self.values, lead.leading, self.out);
            copy_comment(self.values, lead.trailing, self.out);
        }
        copy_comments(self.values, found.leading, self.out);
        let leading = (first, to_u32(self.out.comments.len()));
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
                    .decoded_of(value, self.values.text_of(node).unwrap_or_default()),
            ),
            NodeKind::Int(_) => (ValueShape::Integer, Span32::EMPTY),
            NodeKind::Float(_) => (ValueShape::Float, Span32::EMPTY),
            NodeKind::Bool(_) => (ValueShape::Boolean, Span32::EMPTY),
            NodeKind::DateTime(..) => (ValueShape::DateTime, Span32::EMPTY),
            NodeKind::List => (ValueShape::List, Span32::EMPTY),
            NodeKind::Table | NodeKind::Unset => (ValueShape::Table, Span32::EMPTY),
        };
        self.out.push_stored(key, value, decoded, shape);
        self.copy_entry_comments(node);
    }

    /// Copies the comments of the node `node` to the last entry of the tree, with those of the
    /// tables a dotted key or a header line opened under it: the entry is one value on one line,
    /// which the first comment at the end of a line ends, the others going before it.
    fn copy_entry_comments(&mut self, node: u32) {
        let (values, out) = (self.values, &mut *self.out);
        let first = to_u32(out.comments.len());
        let mut ends_line = NONE;
        values.each_opened(node, &mut Vec::new(), &mut |id| {
            let Some(found) = values.node(id) else {
                return;
            };
            copy_comments(values, found.leading, out);
            if ends_line == NONE {
                ends_line = found.trailing;
            } else {
                copy_comment(values, found.trailing, out);
            }
        });
        let leading = (first, to_u32(out.comments.len()));
        let trailing = copy_comment(values, ends_line, out);
        if let Some(entry) = out.entries.last_mut() {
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
        self.copy_entry_comments(id_node);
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
                Some(Block::Overrides) => self.list_of(
                    child,
                    Some(TableKind::ObjectOverride),
                    "`object.override` as a list of tables, `[[object.override]]`",
                )?,
                Some(Block::Tracks) => self.tracks(child, id)?,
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
            "load" => {
                let known = matches!(self.values.kind(node), NodeKind::Text(..))
                    && self
                        .values
                        .text_of(node)
                        .and_then(LoadMode::parse)
                        .is_some();
                if !known {
                    // Kept as written, the object projected with its document.
                    self.remark(codes::VALUE_INVALID, node, Some(id), key);
                }
            }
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
    fn tracks(&mut self, node: u32, id: StableId) -> Result<(), SceneError> {
        self.list_of(
            node,
            None,
            "`object.track` as a list of tables, `[[object.track]]`",
        )?;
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
        Ok(())
    }

    /// Says a kind or an edge of curve this version does not know, and a path given where
    /// the name of an event is due.
    fn check_curve(&mut self, curve: u32, id: StableId) {
        let values = self.values;
        let kind = text_entry(values, curve, "kind");
        if let Some((found, kind)) = kind
            && !KNOWN_CURVE_KINDS.contains(&kind)
        {
            self.remark(codes::CURVE_KIND_UNKNOWN, found, Some(id), kind);
        }
        for edge in ["before", "after"] {
            if let Some((found, value)) = text_entry(values, curve, edge)
                && !KNOWN_CURVE_EDGES.contains(&value)
            {
                self.remark(codes::CURVE_KIND_UNKNOWN, found, Some(id), value);
            }
        }
        if kind.is_some_and(|(_, kind)| kind == EVENT_CURVE)
            && let Some(keys) = values.find(curve, "keys")
        {
            for key in values.children(keys) {
                let event = values
                    .find(key, "v")
                    .and_then(|value| text_entry(values, value, "event"));
                if let Some((found, name)) = event
                    && is_a_path(name)
                {
                    self.remark(codes::ASSET_PATH_REFUSED, found, Some(id), name);
                }
            }
        }
    }
}

/// The child `key` of the table `table` when it is a text: its node and its decoded text.
fn text_entry<'v>(values: &'v ValueTree, table: u32, key: &str) -> Option<(u32, &'v str)> {
    let found = values.find(table, key)?;
    values.text_of(found).map(|text| (found, text))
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
    let table_shaped = matches!(kind, NodeKind::Table | NodeKind::List);
    match key {
        // Any table shape: the reading checks it is a list of tables.
        "override" if table_shaped => Some(Block::Overrides),
        "track" if table_shaped => Some(Block::Tracks),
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

/// Copies the comments of `values` whose indices are `list` into `out`; their range there.
pub(crate) fn copy_comment_list(
    values: &ValueTree,
    list: &[u32],
    out: &mut SourceTree,
) -> (u32, u32) {
    let first = to_u32(out.comments.len());
    for &index in list {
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
