//! The writing of a document (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/003-architecture-format-et-migration.md §3.4, §3.6): its syntax tree built from the
//! records — the header as read, each object with its keys, its components through the walk
//! of the reflection, its unknown fields after its known ones (or back inside their value),
//! its comments in their place, its kept blocks byte for byte, its keys and tables held by
//! syntax, a block kept outside any object after the object it followed — then written by
//! the canonical writer. A document opened and written without a change gives the bytes it
//! was read from, when they were canonical.

use std::borrow::Cow;

use t3dd_base::{STABLE_ID_TEXT_BYTES, StableId};
use t3dd_collections::{FastMap, FastSet};

use crate::document::read::RECORD_KEYS;
use crate::document::splice::splice_unknown;
use crate::document::store::{
    AS_READ, CommentEntry, Document, KeptEntry, LooseBlock, NONE, ObjectRecord, UnknownEntry, flag,
    id_text, slice, slot_of,
};
use crate::document::syntax_copy::shape_of;
use crate::document::values::{Level, ValueReader};
use crate::format::syntax::copy::{
    copy_entry, copy_entry_comments, copy_object_comments, copy_table,
};
use crate::format::syntax::tree::Table;
use crate::format::syntax::value::to_u32;
use crate::format::syntax::{
    OBJECT_LINE_TEXT, SourceTree, TableKind, TreeWriter, comments_under_blank, leaves_text_open,
    opens_object, shard_of, stays_apart,
};
use crate::format::{ComponentWriter, SceneError, Unwritable, WriteReport};
use crate::save::shard_count_of;

/// What a writing of a document reports.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct DocumentWritten {
    /// What the writing of the values reports (the NaN written `nan`).
    pub values: WriteReport,
    /// The unknown fields inside a value (not at the top of their block) whose place the
    /// value no longer has: kept in the document, not written.
    pub unknown_not_written: u32,
}

/// The writer of documents: its buffers kept from one writing to the next.
#[derive(Default)]
pub struct DocumentWriter {
    components: ComponentWriter,
    text: TreeWriter,
    tree: SourceTree,
    /// The component and kept tables of the object being written, being ordered.
    run: Vec<(Table, u32)>,
    /// The reader of a value an unknown field goes back into.
    values: ValueReader,
    /// A value with an unknown field put back into it.
    spliced: String,
    /// The entry each comment of a component goes to (`NONE`: its header).
    places: Vec<u32>,
    /// The blocks kept outside any object, by the object they follow: its identity, its rank
    /// among its twins, the rank of the block.
    loose: Vec<(StableId, u32, u32)>,
    /// The objects of each identity written twice, met so far: the rank of the next twin.
    twins: FastMap<StableId, u32>,
    /// Whether each of these blocks is written, by its rank.
    loose_written: Vec<bool>,
    /// Whether one of these blocks ends the file.
    ends_file: bool,
    /// Leaves out what is kept outside any object: the objects and the header alone.
    objects_alone: bool,
    /// Writes every block at the version of the code (`scene.save.migrate = all`); otherwise,
    /// a migrated block of an object not touched since the reading as the file had it.
    migrate_all: bool,
    /// The stable names of the blocks of the object being written kept as the file had them.
    origin_names: Vec<&'static str>,
}

/// What a save in shards writes.
#[derive(Clone, Copy)]
pub(crate) struct ShardsWritten<'a> {
    /// The count of shards.
    pub(crate) count: u32,
    /// Whether each record is written, by its place.
    pub(crate) records: &'a [bool],
}

impl ShardsWritten<'_> {
    /// Whether `shard`, kept from the reading, is one of these shards (`NONE` never is).
    fn holds(self, shard: u32) -> bool {
        shard < self.count
    }
}

/// Where a block kept outside any object is written.
#[derive(Clone, Copy, PartialEq, Eq)]
enum LoosePlace {
    /// Among the objects, after the one it followed.
    InTree,
    /// After everything else in the file of the document: it leaves a text open.
    EndOfFile,
    /// In its shard file, whose objects the one it followed is not one of.
    StartOfShard,
    /// After everything else in its shard file: it leaves a text open.
    EndOfShard,
}

/// What the files of a document hold outside any object, as a save writes them.
#[derive(Default)]
pub(crate) struct OutsideWritten<'d> {
    /// Before the objects of each shard file, and after them.
    starts: Vec<String>,
    ends: Vec<String>,
    /// After everything else in the file of the document.
    end: String,
    /// The blocks written among the objects, in their order by object.
    among: Vec<BlockWritten<'d>>,
}

/// A block written among the objects.
struct BlockWritten<'d> {
    /// The object it comes after, and its rank among those of its identity.
    place: (Option<StableId>, u32),
    /// Whether it lost the object it followed.
    gone: bool,
    text: Cow<'d, str>,
}

impl PartialEq for OutsideWritten<'_> {
    /// Whether the files hold the same: a block that lost its object is, in its file, one that
    /// follows the object before it.
    fn eq(&self, other: &Self) -> bool {
        self.starts == other.starts
            && self.ends == other.ends
            && self.end == other.end
            && self.among.len() == other.among.len()
            && self.among.iter().zip(&other.among).all(|(ours, theirs)| {
                let text =
                    |block: &BlockWritten<'_>| block.text.trim_end_matches(['\n', '\r']).len();
                ours.place == theirs.place
                    && ours.text.get(..text(ours)) == theirs.text.get(..text(theirs))
            })
    }
}

/// The text of the block `loose` of `document`, written anywhere but first in its shard file:
/// what opens no object — the text a shard file held before its first one — would be read there
/// as a part of what is above it, so that the line of an object opens it.
fn text_among_objects<'d>(document: &'d Document, loose: &LooseBlock) -> Cow<'d, str> {
    let text = document.text(loose.block.text);
    if opens_object(text) {
        return Cow::Borrowed(text);
    }
    Cow::Owned(format!("{OBJECT_LINE_TEXT}\n{text}"))
}

impl Document {
    /// The object of the document the block `loose` follows; `None` before every object, or when
    /// its object is gone.
    fn followed(&self, loose: &LooseBlock) -> Option<StableId> {
        loose
            .after
            .filter(|after| loose.past == 0 && self.index.contains_key(after))
    }

    /// What the files of the document hold outside any object, as a save writes them: what a
    /// reading of the files would say of it, whatever the blocks followed when they were read.
    pub(crate) fn outside_as_written(&self) -> OutsideWritten<'_> {
        let shards = shard_count_of(self).map(|count| ShardsWritten {
            count,
            records: &[],
        });
        let mut written = OutsideWritten::default();
        if let Some(shards) = shards {
            let count = shards.count as usize;
            let every = vec![true; count];
            for (start, outs) in [(true, &mut written.starts), (false, &mut written.ends)] {
                outs.resize_with(count, String::new);
                self.shard_texts((shards, &every), start, outs);
            }
        }
        let held = |shard| shards.is_some_and(|shards| shards.holds(shard));
        let of_objects = self.tail.iter().filter(|comment| !held(comment.shard));
        let of_objects = of_objects.map(|comment| self.text(comment.text));
        for comment in self.head.tail_comments().chain(of_objects) {
            written.end.push_str(comment);
            written.end.push('\n');
        }
        // The objects written last: what follows no object comes after them, but in the file of
        // a document in shards, which holds none.
        let mut last = NONE;
        if shards.is_none() {
            let mut next = self.last_child_of(NONE);
            while next != NONE {
                last = next;
                next = self.last_child_of(last);
            }
        }
        let last = self.records.get(last as usize).map(|record| record.id);
        for loose in &self.loose {
            match self.place_of(loose, shards) {
                LoosePlace::StartOfShard | LoosePlace::EndOfShard | LoosePlace::EndOfFile => {}
                LoosePlace::InTree => {
                    let followed = self.followed(loose);
                    let gone = loose.after.is_some() && followed.is_none();
                    let place = if gone {
                        (last, 0)
                    } else {
                        (followed, loose.twin)
                    };
                    written.among.push(BlockWritten {
                        place,
                        gone,
                        text: text_among_objects(self, loose),
                    });
                }
            }
        }
        let end = self.end_of_file(shards);
        if !end.is_empty() {
            if !written.end.is_empty() {
                written.end.push('\n');
            }
            written.end.push_str(&end);
            written.end.push('\n');
        }
        // Each object takes its own with it, in their order; those that lost theirs come last.
        written.among.sort_by_key(|block| (block.place, block.gone));
        written
    }

    /// The blocks that end the file of the document, each after a text the one above leaves open;
    /// without its last line break. The comments under a blank line in one of them are, once read
    /// again, those of the block under it: that blank line is written as between two blocks.
    fn end_of_file(&self, shards: Option<ShardsWritten<'_>>) -> String {
        let mut end = String::new();
        for loose in &self.loose {
            if self.place_of(loose, shards) != LoosePlace::EndOfFile {
                continue;
            }
            if !end.is_empty() {
                let comments = end.split_off(comments_under_blank(&end));
                end.truncate(end.trim_end().len());
                end.push_str("\n\n");
                if !comments.is_empty() {
                    end.push_str(comments.trim_start_matches(['\n', '\r']));
                    end.push_str("\n\n");
                }
            }
            end.push_str(text_among_objects(self, loose).trim_end_matches(['\n', '\r']));
        }
        end
    }

    /// Where the block `loose` is written, in one file or in `shards`.
    fn place_of(&self, loose: &LooseBlock, shards: Option<ShardsWritten<'_>>) -> LoosePlace {
        let open = leaves_text_open(self.text(loose.block.text));
        let Some(shards) = shards.filter(|shards| shards.holds(loose.shard)) else {
            return if open {
                LoosePlace::EndOfFile
            } else {
                LoosePlace::InTree
            };
        };
        if open {
            return LoosePlace::EndOfShard;
        }
        let follows = self
            .followed(loose)
            .is_some_and(|after| shard_of(after, shards.count) == loose.shard);
        if follows {
            LoosePlace::InTree
        } else {
            LoosePlace::StartOfShard
        }
    }

    /// What the files of the `count` shards hold outside any object: the shard file each text is
    /// written in, whatever the one it was read from, the object a block follows there, and the
    /// text.
    pub(crate) fn texts_of_shards(
        &self,
        count: u32,
    ) -> impl Iterator<Item = (u32, Option<StableId>, &str)> + '_ {
        let shards = ShardsWritten {
            count,
            records: &[],
        };
        let blocks = self.loose.iter().map(move |loose| {
            let followed = self.followed(loose);
            let shard = match self.place_of(loose, Some(shards)) {
                LoosePlace::StartOfShard | LoosePlace::EndOfShard => loose.shard,
                LoosePlace::InTree => followed.map_or(NONE, |after| shard_of(after, count)),
                LoosePlace::EndOfFile => NONE,
            };
            (shard, followed, self.text(loose.block.text))
        });
        let comments = self.tail.iter();
        blocks.chain(comments.map(|comment| (comment.shard, None, self.text(comment.text))))
    }

    /// Refuses the blocks that end one file, in one file or in `shards`, when one would end the
    /// text another leaves open: read again, it would be lost in it. Three of them always do, so
    /// that few are compared.
    pub(crate) fn refuse_texts_left_open(
        &self,
        shards: Option<ShardsWritten<'_>>,
    ) -> Result<(), SceneError> {
        let mut ends: Vec<(u32, &LooseBlock)> = Vec::new();
        for loose in &self.loose {
            match self.place_of(loose, shards) {
                LoosePlace::EndOfFile => ends.push((NONE, loose)),
                LoosePlace::EndOfShard => ends.push((loose.shard, loose)),
                LoosePlace::InTree | LoosePlace::StartOfShard => {}
            }
        }
        // Stable: the blocks of one file stay in the order they are written in.
        ends.sort_by_key(|&(file, _)| file);
        for file in ends.chunk_by(|a, b| a.0 == b.0) {
            for (rank, &(_, below)) in file.iter().enumerate() {
                for &(_, above) in file.get(..rank).unwrap_or_default() {
                    let texts = [above, below].map(|loose| text_among_objects(self, loose));
                    let [first, second] = &texts;
                    if !stays_apart(first, second) {
                        return Err(SceneError::ValueUnwritable(Unwritable::TextsLeftOpen {
                            first: above.block.spot,
                            second: below.block.spot,
                        }));
                    }
                }
            }
        }
        Ok(())
    }

    /// Adds to the text of each shard file the save `shards` writes (`dirty`, by its rank) what
    /// the tree of the objects does not hold: before its objects (`start`), the kept blocks that
    /// come first in it; after them, its last comments, then the kept blocks that end it.
    pub(crate) fn shard_texts(
        &self,
        (shards, dirty): (ShardsWritten<'_>, &[bool]),
        start: bool,
        outs: &mut [String],
    ) {
        let place = if start {
            LoosePlace::StartOfShard
        } else {
            LoosePlace::EndOfShard
        };
        let mut add = |shard: u32, text: &str, apart: bool| {
            let shard = shard as usize;
            if let (Some(true), Some(out)) = (dirty.get(shard), outs.get_mut(shard)) {
                if apart && !out.is_empty() {
                    out.push('\n');
                }
                out.push_str(text.trim_end_matches(['\n', '\r']));
                out.push('\n');
            }
        };
        if !start {
            let mut last = NONE;
            for comment in &self.tail {
                // A blank line before the first comment of each file.
                add(
                    comment.shard,
                    self.text(comment.text),
                    comment.shard != last,
                );
                last = comment.shard;
            }
        }
        let mut first = FastSet::default();
        for loose in &self.loose {
            if dirty.get(loose.shard as usize) != Some(&true)
                || self.place_of(loose, Some(shards)) != place
            {
                continue;
            }
            // The first text of the file is as it was read; one under another opens an object, or
            // the one above would take it.
            if start && first.insert(loose.shard) {
                add(loose.shard, self.text(loose.block.text), true);
            } else {
                add(loose.shard, &text_among_objects(self, loose), true);
            }
        }
    }
}

impl DocumentWriter {
    /// A writer with empty buffers.
    pub fn new() -> Self {
        Self::default()
    }

    /// `scene.save.migrate`: `true` (`all`) writes every block at the version of the code;
    /// `false` (`touched`, the default) writes a migrated block of an object not touched since
    /// the reading as the file had it.
    pub fn migrate_all(&mut self, all: bool) {
        self.migrate_all = all;
    }

    /// Writes `document` in canonical text into `out`; refused, and nothing written, when two of
    /// its blocks leave the same text open (`Unwritable::TextsLeftOpen`).
    pub fn write_text(
        &mut self,
        document: &Document,
        out: &mut String,
    ) -> Result<DocumentWritten, SceneError> {
        document.refuse_texts_left_open(None)?;
        let mut tree = core::mem::take(&mut self.tree);
        let written = self.write_tree(document, &mut tree);
        if written.is_ok() {
            self.text.write(&tree, out);
        }
        self.tree = tree;
        written
    }

    /// `write_tree` without the blocks kept outside any object, which an object would take with
    /// its own: what a comparison object by object reads.
    pub(crate) fn write_objects(
        &mut self,
        document: &Document,
        out: &mut SourceTree,
    ) -> Result<DocumentWritten, SceneError> {
        self.objects_alone = true;
        let written = self.write_tree(document, out);
        self.objects_alone = false;
        written
    }

    /// Builds the syntax tree of `document` into `out`, emptied first.
    pub fn write_tree(
        &mut self,
        document: &Document,
        out: &mut SourceTree,
    ) -> Result<DocumentWritten, SceneError> {
        self.write_tree_of(document, None, out)
    }

    /// Builds the syntax tree of `document` into `out`, emptied first: for a save in shards
    /// (`shards`), only the objects of the records it writes. A block kept outside any object
    /// that followed one left out is left out with it, never moved; one the tree cannot put in
    /// its shard file is left to `Document::shard_texts`.
    ///
    /// A kept block that leaves a text of several lines open ends its file: nothing written
    /// after it can be read as that text.
    pub(crate) fn write_tree_of(
        &mut self,
        document: &Document,
        shards: Option<ShardsWritten<'_>>,
        out: &mut SourceTree,
    ) -> Result<DocumentWritten, SceneError> {
        out.clear();
        let head = &document.head;
        out.set_schema(head.schema());
        if let Some(format) = head.format() {
            out.set_format(format);
        }
        for table in head.head_tables() {
            copy_table(head, table, out);
        }
        // The blocks kept outside any object: before every object, or by the one they follow.
        self.ends_file = false;
        self.loose.clear();
        self.loose_written.clear();
        self.twins.clear();
        let outside = if self.objects_alone {
            &[]
        } else {
            document.loose.as_slice()
        };
        for (rank, loose) in outside.iter().enumerate() {
            let place = document.place_of(loose, shards);
            self.loose_written.push(place != LoosePlace::InTree);
            if place != LoosePlace::InTree {
                self.ends_file |= place == LoosePlace::EndOfFile;
                continue;
            }
            match loose.after {
                Some(after) if loose.past == 0 => {
                    self.loose.push((after, loose.twin, to_u32(rank)));
                }
                // Its object is gone, whoever holds its identity now.
                Some(_) => {}
                None => {
                    out.begin_table(TableKind::Kept, &text_among_objects(document, loose), 0);
                    if let Some(written) = self.loose_written.last_mut() {
                        *written = true;
                    }
                }
            }
        }
        self.loose.sort_unstable();
        let mut written = DocumentWritten::default();
        for (at, record) in document.records.iter().enumerate() {
            if !record.has(flag::LIVE) {
                continue;
            }
            let left_out =
                shards.is_some_and(|only| !only.records.get(at).copied().unwrap_or(true));
            if left_out {
                self.loose_after(document, record, None);
            } else {
                self.object(document, at, record, out, &mut written)?;
            }
        }
        out.begin_trailer();
        // A block whose object is gone: at the end of the objects.
        for (loose, &done) in document.loose.iter().zip(&self.loose_written) {
            if !done {
                out.begin_table(TableKind::Kept, &text_among_objects(document, loose), 0);
            }
        }
        for table in head.trailer_tables() {
            copy_table(head, table, out);
        }
        let first = to_u32(out.comments.len());
        for comment in head.tail_comments() {
            out.store_comment(comment);
        }
        for comment in &document.tail {
            if !shards.is_some_and(|shards| shards.holds(comment.shard)) {
                out.store_comment(document.text(comment.text));
            }
        }
        if self.ends_file {
            // A blank line parts them from the text above, whose comments they would take.
            if first < to_u32(out.comments.len()) {
                out.store_comment("");
            }
            out.store_comment(&document.end_of_file(shards));
        }
        out.tail = (first, to_u32(out.comments.len()));
        Ok(written)
    }

    /// Writes one object.
    fn object(
        &mut self,
        document: &Document,
        at: usize,
        record: &ObjectRecord,
        out: &mut SourceTree,
        written: &mut DocumentWritten,
    ) -> Result<(), SceneError> {
        let syntax = &document.syntax;
        let aux = document.aux_of(record);
        let held = aux
            .filter(|aux| aux.syntax != NONE)
            .and_then(|aux| syntax.objects().get(aux.syntax as usize));
        let keys = held.and_then(|object| syntax.tables(object).first());
        out.begin_object(record.id);
        if let Some(keys) = keys {
            copy_object_comments(syntax, keys, out);
        }
        let comments_of = |out: &mut SourceTree, key: &str| {
            if let Some(entry) = keys.and_then(|keys| syntax.entry(keys, key)) {
                copy_entry_comments(syntax, entry, out);
            }
        };
        if record.has(flag::NAMED) {
            out.push_text("name", document.text(record.name));
            comments_of(out, "name");
        } else if let Some(entry) = keys
            .and_then(|keys| syntax.entry(keys, "name"))
            .filter(|&entry| syntax.text(entry).is_none())
        {
            // A name that is not a text, kept as the file wrote it until a name is given; a
            // text name taken away is gone.
            copy_entry(syntax, entry, out);
        }
        if let Some(parent) = document.written_parent(slot_of(at, record)) {
            let mut text = [0_u8; STABLE_ID_TEXT_BYTES];
            out.push_text("parent", id_text(parent, &mut text));
            comments_of(out, "parent");
        }
        let order = document.text(record.order);
        if !order.is_empty() {
            out.push_text("order", order);
            comments_of(out, "order");
        }
        if let (Some(object), Some(keys)) = (held, keys) {
            for entry in syntax.entries(keys) {
                let key = syntax.key(entry);
                if key != "id" && !RECORD_KEYS.contains(&key) {
                    copy_entry(syntax, entry, out);
                }
            }
            if let Some(source) = object.instance_of() {
                out.set_instance(source, syntax.instance_path(object));
            }
        }
        let unknown = aux.map_or((0, 0), |aux| aux.unknown);
        let comments = aux.map_or((0, 0), |aux| aux.comments);
        self.origin_names.clear();
        let as_read =
            !self.migrate_all && record.revision == AS_READ && !document.origins.is_empty();
        for link in document.links_of(record) {
            let Some(value) = document
                .column(link.key)
                .and_then(|column| column.values.row(link.row))
            else {
                continue;
            };
            // A block migrated at the reading, its object not touched since: as its file had
            // it, its comments in its text.
            if as_read && let Some((text, version)) = document.origins.of(to_u32(at), link.key) {
                out.begin_table(TableKind::Kept, text, version);
                self.origin_names.push(value.type_desc().stable_name);
                continue;
            }
            let report = self
                .components
                .write_component(value, &document.references, out)?;
            written.values.nan_written += report.nan_written;
            let desc = value.type_desc();
            for field in slice(&document.unknown, unknown)
                .iter()
                .filter(|field| field.key == link.key)
            {
                if field.path.is_empty() {
                    let text = document.text(field.text);
                    out.push_entry(document.text(field.name), text, shape_of(text));
                } else if !self.splice(document, field, desc, out) {
                    written.unknown_not_written += 1;
                }
            }
            let mine = slice(&document.comments, comments);
            self.place_comments(document, mine, link.key, out);
        }
        let kept = slice(&document.kept, aux.map_or((0, 0), |aux| aux.kept));
        for block in kept {
            out.begin_table(TableKind::Kept, document.text(block.text), block.version);
        }
        if let Some(object) = held {
            for table in syntax.tables(object).iter().skip(1) {
                copy_table(syntax, table, out);
            }
        }
        out.end_object();
        self.order_kept(document, kept, out);
        self.loose_after(document, record, Some(out));
        Ok(())
    }

    /// The rank of `record` among the objects of its identity met so far: 0 but for an
    /// identity written twice.
    fn twin_of(&mut self, record: &ObjectRecord) -> u32 {
        if !record.has(flag::DUPLICATE) {
            return 0;
        }
        let next = self.twins.entry(record.id).or_insert(0);
        let twin = *next;
        *next = next.saturating_add(1);
        twin
    }

    /// Writes, after the tables of the object just written, `record`, the blocks kept outside
    /// any object that followed it in its file: in the order they came; with no tree (`None`,
    /// an object left out of the writing), marks them done, unwritten.
    fn loose_after(
        &mut self,
        document: &Document,
        record: &ObjectRecord,
        mut out: Option<&mut SourceTree>,
    ) {
        let place = (record.id, self.twin_of(record));
        let first = self
            .loose
            .partition_point(|&(after, twin, _)| (after, twin) < place);
        for index in first..self.loose.len() {
            let Some(&(after, twin, rank)) = self.loose.get(index) else {
                break;
            };
            if (after, twin) != place {
                break;
            }
            let (Some(loose), Some(done)) = (
                document.loose.get(rank as usize),
                self.loose_written.get_mut(rank as usize),
            ) else {
                continue;
            };
            if *done {
                continue;
            }
            *done = true;
            let Some(out) = out.as_deref_mut() else {
                continue;
            };
            out.begin_table(TableKind::Kept, &text_among_objects(document, loose), 0);
            // The object is closed: its range of tables takes the block.
            let end = to_u32(out.tables.len());
            if let Some(object) = out.objects.last_mut() {
                object.tables.1 = end;
            }
        }
    }

    /// Puts the unknown field `field`, found inside a value, back into the text of that value
    /// in the component block just written; whether its place was found.
    fn splice(
        &mut self,
        document: &Document,
        field: &UnknownEntry,
        desc: &'static t3dd_reflect::TypeDesc,
        out: &mut SourceTree,
    ) -> bool {
        let mut steps = field.path.steps();
        let Some(root) = steps
            .next()
            .and_then(|first| desc.fields.get(first as usize))
        else {
            return false;
        };
        let Some(table) = out.tables.last().copied() else {
            return false;
        };
        let Some(at) = (table.entries.0..table.entries.1).find(|&at| {
            out.entries
                .get(at as usize)
                .is_some_and(|entry| out.key(entry) == root.name)
        }) else {
            return false;
        };
        let Some(entry) = out.entries.get(at as usize).copied() else {
            return false;
        };
        self.spliced.clear();
        let named = (document.text(field.name), document.text(field.text));
        if !splice_unknown(
            &mut self.values,
            out.value(&entry),
            Level::of_field(root),
            steps,
            named,
            &mut self.spliced,
        ) {
            return false;
        }
        let value = out.store(&self.spliced);
        if let Some(entry) = out.entries.get_mut(at as usize) {
            entry.value = value;
        }
        true
    }

    /// Puts the kept blocks of the object just written among its component blocks, by
    /// stable type name then version, as the order of a file read by syntax has them: the
    /// tree sorts them before the others, knowing only their text.
    fn order_kept(&mut self, document: &Document, kept: &[KeptEntry], out: &mut SourceTree) {
        if kept.is_empty() && self.origin_names.is_empty() {
            return;
        }
        let Some((first, end)) = out.objects.last().map(|object| object.tables) else {
            return;
        };
        let is_block =
            |table: &Table| matches!(table.kind(), TableKind::Component | TableKind::Kept);
        let start = first + 1;
        let mut stop = start;
        while stop < end && out.tables.get(stop as usize).is_some_and(is_block) {
            stop += 1;
        }
        self.run.clear();
        let origins = to_u32(self.origin_names.len());
        let mut next_kept = 0_u32;
        for table in out
            .tables
            .get(start as usize..stop as usize)
            .unwrap_or_default()
        {
            if table.kind() == TableKind::Kept {
                self.run.push((*table, next_kept));
                next_kept += 1;
            } else {
                self.run.push((*table, NONE));
            }
        }
        let origin_names = &self.origin_names;
        let name = |(table, rank): &(Table, u32)| -> &str {
            if *rank == NONE {
                return out.name(table);
            }
            match rank.checked_sub(origins) {
                None => origin_names
                    .get(*rank as usize)
                    .copied()
                    .unwrap_or_default(),
                Some(at) => kept
                    .get(at as usize)
                    .map_or_else(|| out.name(table), |block| document.text(block.type_name)),
            }
        };
        // A total order — two kept blocks of one name and version by their rank, a component
        // once per type —, so that a sort in place, which allocates nothing, gives the order
        // of a stable one.
        self.run.sort_unstable_by(|a, b| {
            name(a)
                .cmp(name(b))
                .then(a.0.version().cmp(&b.0.version()))
                .then((a.1 != NONE).cmp(&(b.1 != NONE)))
                .then(a.1.cmp(&b.1))
        });
        for (slot, (table, _)) in out
            .tables
            .get_mut(start as usize..stop as usize)
            .unwrap_or_default()
            .iter_mut()
            .zip(&self.run)
        {
            *slot = *table;
        }
    }

    /// Gives the component block just written the comments of its type: those of its header,
    /// those of each field (a comment whose field is not there goes before the block, never
    /// lost). The place of each comment is found once.
    fn place_comments(
        &mut self,
        document: &Document,
        comments: &[CommentEntry],
        key: t3dd_ecs::ComponentKey,
        out: &mut SourceTree,
    ) {
        let Some(table) = out.tables.last().copied() else {
            return;
        };
        if !comments.iter().any(|comment| comment.key == key) {
            return;
        }
        self.places.clear();
        for comment in comments {
            let place = comment
                .field
                .filter(|_| comment.key == key)
                .and_then(|field| {
                    let field = document.text(field);
                    (table.entries.0..table.entries.1).find(|&at| {
                        out.entries
                            .get(at as usize)
                            .is_some_and(|entry| out.key(entry) == field)
                    })
                })
                .unwrap_or(NONE);
            self.places.push(place);
        }
        let mine = || {
            comments
                .iter()
                .zip(&self.places)
                .filter(move |(comment, _)| comment.key == key)
        };
        // The header: its own comments, and those whose field is not there.
        let first = to_u32(out.comments.len());
        let mut header_trailing = None;
        for (comment, &place) in mine() {
            if place != NONE {
                continue;
            }
            if comment.trailing && comment.field.is_none() && header_trailing.is_none() {
                header_trailing = Some(comment.text);
                continue;
            }
            out.store_comment(document.text(comment.text));
        }
        let leading = (first, to_u32(out.comments.len()));
        let trailing = header_trailing.map_or(NONE, |text| out.store_comment(document.text(text)));
        if let Some(last) = out.tables.last_mut() {
            last.leading = leading;
            last.trailing = trailing;
        }
        for at in table.entries.0..table.entries.1 {
            if !self.places.contains(&at) {
                continue;
            }
            let first = to_u32(out.comments.len());
            let mut trailing = None;
            for (comment, _) in mine().filter(|&(_, &place)| place == at) {
                if comment.trailing && trailing.is_none() {
                    trailing = Some(comment.text);
                } else {
                    out.store_comment(document.text(comment.text));
                }
            }
            let leading = (first, to_u32(out.comments.len()));
            let trailing = trailing.map_or(NONE, |text| out.store_comment(document.text(text)));
            if let Some(entry) = out.entries.get_mut(at as usize) {
                entry.leading = leading;
                entry.trailing = trailing;
            }
        }
    }
}
