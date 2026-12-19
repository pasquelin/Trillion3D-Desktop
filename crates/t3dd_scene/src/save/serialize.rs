//! The serialization of a save (docs/design/scene.md §3.13 step 3, §3.22.7): the canonical text
//! of a document, written by the one writer of the documents, after a check that no component
//! writes heavy data inline. Off the frame: a job of the background, on the owned snapshot of
//! the document, never on the document an edit track holds.

use core::any::TypeId;

use t3dd_base::{AssetId, Rate, RawHandle, StableId, Timecode, TimecodeFormat};
use t3dd_collections::FastMap;
use t3dd_reflect::{CellCoords, FieldDesc, TypeDesc, ValueKind, ValueVisitor, VariantDesc};

use crate::document::{
    Document, DocumentLimits, DocumentWriter, DocumentWritten, ObjectRecord, ShardsWritten,
};
use crate::format::SceneError;
use crate::format::syntax::value::{NONE, to_u32};
use crate::format::syntax::{SourceTree, TreeWriter};
use crate::save::error::SaveError;
use crate::save::shards::ShardLayout;
use crate::settings::{SaveMigrate, SceneSaveSettingSets};

/// What a save reads of its settings, once per save.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SaveLimits {
    /// `scene.inline_array.max_values`.
    pub inline_max_values: u32,
    /// `scene.file.shard_warn_bytes`.
    pub warn_bytes: u64,
    /// `scene.save.migrate = all`: the one reading of the setting, which commands the reading
    /// of a document (`reading`), its writer and the check of its canonical text
    /// (`Validator::follow_save`).
    pub migrate_all: bool,
}

impl Default for SaveLimits {
    /// The limits of the declared defaults.
    fn default() -> Self {
        Self::from_settings(&SceneSaveSettingSets::default())
    }
}

impl SaveLimits {
    /// The limits the settings give.
    pub fn from_settings(settings: &SceneSaveSettingSets) -> Self {
        Self {
            inline_max_values: settings.inline_array.max_values,
            warn_bytes: settings.file.shard_warn_bytes,
            migrate_all: settings.save.migrate == SaveMigrate::All,
        }
    }

    /// The bounds `limits` of a reading of a document that these saves write: a migrated block
    /// keeps the text its file had only under `scene.save.migrate = touched`, the only one that
    /// writes it again.
    pub fn reading(self, limits: DocumentLimits) -> DocumentLimits {
        limits.keeping_origins(!self.migrate_all)
    }
}

/// The serializer of the saves: the writer of the documents and the text it writes, their
/// capacity kept from one save to the next. The host keeps one and gives it to each save job
/// (`SaveWork::run`).
#[derive(Default)]
pub struct SaveSerializer {
    writer: DocumentWriter,
    text: String,
    lists: ListBound,
    tree: SourceTree,
    trees: TreeWriter,
    shards: Vec<String>,
    /// The types on the stack of the walk of `may_hold_list`.
    walked: Vec<TypeId>,
    /// Whether a value of each type met can hold a list past the bound `holds_bound`, by the
    /// address of its descriptor: walked once per type, kept from one save to the next while
    /// the bound stays.
    holds_list: FastMap<usize, bool>,
    holds_bound: u32,
    /// The records a save in shards writes, by their place.
    written: Vec<bool>,
    /// The rank of each record among `part`, by its place; `NONE` for one that is not there.
    needed: Vec<u32>,
    /// These records and all that is above them, by their place, and the rank of each in the
    /// tree when it holds it.
    part: Vec<(u32, Option<u32>)>,
}

impl SaveSerializer {
    /// A serializer with empty buffers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Writes `document` in canonical text: refused, and nothing written, when a component
    /// holds a list longer than `limits` allow (`scene.heavy_inline_refused`). The text lives
    /// until the next call.
    pub fn serialize(
        &mut self,
        document: &Document,
        limits: SaveLimits,
    ) -> Result<(&str, DocumentWritten), SaveError> {
        self.refuse_heavy_inline(document, limits, None)?;
        self.text.clear();
        self.writer.migrate_all(limits.migrate_all);
        let written = self.writer.write_text(document, &mut self.text)?;
        Ok((&self.text, written))
    }

    /// Writes `document`, laid out in shards by `layout`, only the objects of the shards
    /// `dirty` marks: the header text, then the text of each shard (that of a clean shard
    /// empty, and not to be written). Refused as `serialize` is, for the objects written.
    pub(crate) fn serialize_shards(
        &mut self,
        document: &Document,
        limits: SaveLimits,
        layout: &ShardLayout,
        dirty: &[bool],
    ) -> Result<(&str, &[String]), SaveError> {
        let mut written = core::mem::take(&mut self.written);
        written.clear();
        written.extend(layout.written(dirty));
        let shards = ShardsWritten {
            count: layout.count,
            records: &written,
        };
        let refused = self.refuse_heavy_inline(document, limits, Some(&written));
        let tree = refused.and_then(|()| {
            self.writer.migrate_all(limits.migrate_all);
            self.writer
                .write_tree_of(document, Some(shards), &mut self.tree)
                .map_err(SaveError::from)
        });
        if let Err(error) = tree {
            self.written = written;
            return Err(error);
        }
        self.text.clear();
        self.trees.write_head(&self.tree, &mut self.text);
        self.trees.write_end(&self.tree, &mut self.text);
        self.shards.resize_with(layout.count as usize, String::new);
        self.shards.iter_mut().for_each(String::clear);
        document.shard_texts((shards, dirty), true, &mut self.shards);
        let laid_out = if dirty.contains(&false) {
            self.write_dirty_shards(document, &written)
        } else {
            self.trees.write_shards(&self.tree, &mut self.shards)
        };
        document.shard_texts((shards, dirty), false, &mut self.shards);
        self.written = written;
        laid_out?;
        Ok((&self.text, &self.shards))
    }

    /// Writes the objects of the tree, those of the records `written` marks, each into its shard,
    /// in the order of the whole document: an object written may lie under one left out.
    fn write_dirty_shards(
        &mut self,
        document: &Document,
        written: &[bool],
    ) -> Result<(), SceneError> {
        let records = &document.records;
        let held = |at: usize| written.get(at) == Some(&true) && document.live_at(at).is_some();
        // The objects written, then all that is above them.
        self.needed.clear();
        self.needed.resize(records.len(), NONE);
        for at in (0..records.len()).filter(|&at| held(at)) {
            let mut above = at;
            while let Some(needed) = self.needed.get_mut(above).filter(|needed| **needed == NONE) {
                *needed = 0;
                above = records
                    .get(above)
                    .map_or(usize::MAX, |record| record.parent as usize);
            }
        }
        // Their rank among them, in the order of the records, and that of those the tree holds.
        self.part.clear();
        let mut in_tree = 0;
        for (at, needed) in self.needed.iter_mut().enumerate() {
            if *needed == NONE {
                continue;
            }
            *needed = to_u32(self.part.len());
            let rank = held(at).then_some(in_tree);
            in_tree += u32::from(rank.is_some());
            self.part.push((to_u32(at), rank));
        }
        let (needed, part) = (&self.needed, &self.part);
        let record = |rank: u32| {
            let &(at, _) = part.get(rank as usize)?;
            records.get(at as usize)
        };
        let parents = (0..to_u32(part.len())).map(|rank| {
            let parent = record(rank).map_or(NONE, |record| record.parent);
            needed.get(parent as usize).copied().unwrap_or(NONE)
        });
        let siblings = |a: u32, b: u32| {
            let key = |record: &ObjectRecord| (document.text(record.order), record.id);
            record(a).map(key).cmp(&record(b).map(key)).then(a.cmp(&b))
        };
        let rank_in_tree = |rank: u32| part.get(rank as usize).and_then(|&(_, rank)| rank);
        let part = (parents, siblings, rank_in_tree);
        self.trees
            .write_shards_of_part(&self.tree, part, &mut self.shards)
    }

    /// The first list of a component longer than the bound, as a refusal; only the objects of
    /// the records `only` marks, by their place, when given. A column whose type holds no list
    /// that can pass the bound is not walked.
    fn refuse_heavy_inline(
        &mut self,
        document: &Document,
        limits: SaveLimits,
        only: Option<&[bool]>,
    ) -> Result<(), SaveError> {
        let most = limits.inline_max_values;
        if self.holds_bound != most {
            self.holds_list.clear();
            self.holds_bound = most;
        }
        for column in document.columns.iter().flatten() {
            let desc = column.values.desc();
            let walked = &mut self.walked;
            let address = core::ptr::from_ref(desc).addr();
            let holds = *self.holds_list.entry(address).or_insert_with(|| {
                walked.clear();
                may_hold_list(desc, most, walked)
            });
            if !holds {
                continue;
            }
            for (row, &owner) in column.owners.iter().enumerate() {
                let live = document.live_at(owner as usize).is_some()
                    && only.is_none_or(|only| only.get(owner as usize).copied().unwrap_or(true));
                if !live {
                    continue;
                }
                let Some(value) = u32::try_from(row)
                    .ok()
                    .and_then(|row| column.values.row(row))
                else {
                    continue;
                };
                self.lists.start(most, desc.stable_name);
                value.visit(&mut self.lists);
                if let Some((field, count)) = self.lists.past {
                    return Err(SaveError::HeavyInline {
                        type_name: desc.stable_name,
                        field,
                        count: u64::try_from(count).unwrap_or(u64::MAX),
                        most,
                    });
                }
            }
        }
        Ok(())
    }
}

/// Whether a value of `desc` can hold a list longer than `most`: a list whose count is not
/// fixed, or fixed past `most`, in it or in any of its fields or variants. A type met again
/// while it is walked (a recursive type) can: its values are walked. `walked` holds the types
/// on the stack.
fn may_hold_list(desc: &'static TypeDesc, most: u32, walked: &mut Vec<TypeId>) -> bool {
    if let ValueKind::List { fixed } = desc.value_kind
        && fixed.is_none_or(|count| count > most)
    {
        return true;
    }
    if walked.contains(&desc.identity) {
        return true;
    }
    walked.push(desc.identity);
    let holds = desc
        .fields
        .iter()
        .chain(desc.variants.iter().flat_map(|variant| variant.fields))
        .any(|field| may_hold_list((field.kind)(), most, walked));
    walked.pop();
    holds
}

/// A walk of a value that finds its first list longer than a bound, and the field at the top of
/// the value that holds it.
#[derive(Default)]
struct ListBound {
    most: usize,
    /// The depth of the composites open: the top of the value is at one.
    depth: u32,
    /// The field at the top of the value being walked; the name of its type while none is
    /// (a value that is itself a list).
    top: &'static str,
    /// The first list past the bound: its top field and its count.
    past: Option<(&'static str, usize)>,
}

impl ListBound {
    fn start(&mut self, most: u32, type_name: &'static str) {
        self.most = usize::try_from(most).unwrap_or(usize::MAX);
        self.depth = 0;
        self.top = type_name;
        self.past = None;
    }
}

impl ValueVisitor for ListBound {
    fn begin_composite(&mut self, _desc: &'static TypeDesc) {
        self.depth += 1;
    }

    fn variant(&mut self, _variant: &'static VariantDesc, _rank: usize) {}

    fn field(&mut self, field: &'static FieldDesc, _rank: usize) {
        if self.depth == 1 {
            self.top = field.name;
        }
    }

    fn end_composite(&mut self) {
        self.depth = self.depth.saturating_sub(1);
    }

    fn begin_list(&mut self, count: usize) {
        if count > self.most && self.past.is_none() {
            self.past = Some((self.top, count));
        }
    }

    fn end_list(&mut self) {}
    fn none(&mut self) {}
    fn bool(&mut self, _value: bool) {}
    fn signed(&mut self, _value: i64, _bits: u8) {}
    fn unsigned(&mut self, _value: u64, _bits: u8) {}
    fn float(&mut self, _value: f64, _bits: u8) {}
    fn text(&mut self, _value: &str) {}
    fn name(&mut self, _value: &str) {}
    fn stable_id(&mut self, _value: StableId) {}
    fn entity(&mut self, _value: RawHandle) {}
    fn world_position(&mut self, _value: [f64; t3dd_math::AXES]) {}
    fn asset_ref(&mut self, _value: AssetId) {}
    fn rate(&mut self, _value: Rate) {}
    fn timecode(&mut self, _value: Timecode, _format: Option<TimecodeFormat>) {}
    fn cell_key(&mut self, _value: CellCoords) {}
    fn text_key(&mut self, _value: &str) {}
}
