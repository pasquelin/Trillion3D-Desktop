//! The reading of a document (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/003-architecture-format-et-migration.md §3.4 to §3.10): the records the reader of
//! the format gives, put in the document — the objects in the table, their values in the
//! columns of their types, what the code does not know kept with its text — then the
//! hierarchy built and what an opening says: identities twice, references to absent objects,
//! a path where the identity of an asset is due, a literal text in a screen.

use core::ops::Range;

use t3dd_base::{ErrorCode, FieldPath, STABLE_ID_TEXT_BYTES, StableId};
use t3dd_collections::FastMap;
use t3dd_ecs::{ComponentKey, EcsError, FrozenTypes, ReferenceJudgments};
use t3dd_reflect::{Reflect, TypeDesc, ValueKind, is_text_key};

use crate::document::error::{DocumentError, codes};
use crate::document::store::{
    AS_READ, CommentEntry, Document, KeptEntry, Link, LooseBlock, NONE, ObjectRecord, TailComment,
    TextRange, UnknownEntry, empty_map, flag, id_text,
};
use crate::document::syntax_copy::says_more;
use crate::document::values::{Level, ValueReader};
use crate::document::walk::each_held_handle;
use crate::format::codes as format_codes;
use crate::format::syntax::copy::{copy_comments, copy_object, copy_table};
use crate::format::syntax::read::is_a_path;
use crate::format::syntax::value::{ROOT, check_text_length, to_u32};
use crate::format::syntax::{
    Blocks, DocumentFormat, SceneText, SourceTree, TreeWriter, comments_below, cut_scene_text,
    first_content, leaves_text_open, opens_object, shard_of,
};
use crate::format::{
    CommentPlace, ComponentWriter, EntityIds, KeptBlock, KeptReason, NoEntities, ObjectHead,
    ReadContext, ReadReport, RecordReader, RecordSink, Remarks, SceneError, SourceSpot,
};
use crate::identity::is_order_key;
use crate::migrate::MigrationRegistry;
use crate::settings::{SceneDocumentSettings, SceneSourceKeySettings, SettingOutOfRange};

/// The keys an object record holds whole: an object with these keys only, uncommented, keeps
/// nothing by syntax.
const PLAIN_KEYS: &[&str] = &["id", "name", "parent", "order"];

/// The keys the record holds and the writing takes from it: never copied by syntax.
pub(crate) const RECORD_KEYS: &[&str] = &["name", "parent", "order"];

/// The value of the header key `purpose` of a screen of the interface (§3.22.2).
const UI_SCREEN: &str = "ui_screen";

/// The bounds of a reading, from the settings of the scene: made by `from_settings` from the
/// values the registry resolved and checked, or by `Default` from their declared defaults.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DocumentLimits {
    /// The longest key of source an object holds, in bytes (`scene.source_key.max_bytes`): a
    /// longer one is kept and said.
    source_key_max_bytes: u32,
    /// Whether a migrated block keeps the text its file had (`scene.save.migrate = touched`).
    keep_origins: bool,
}

impl DocumentLimits {
    /// The bound `source_key_max_bytes`, given by hand.
    ///
    /// # Errors
    ///
    /// A value out of the range its setting declares (`setting.out_of_range`).
    pub fn new(source_key_max_bytes: u32) -> Result<Self, SettingOutOfRange> {
        SettingOutOfRange::check(
            SceneSourceKeySettings::MAX_BYTES,
            source_key_max_bytes,
            &SceneSourceKeySettings::MAX_BYTES_RANGE,
        )?;
        Ok(Self {
            source_key_max_bytes,
            keep_origins: true,
        })
    }

    /// The same bounds, a migrated block keeping the text its file had only when `keep`
    /// (`scene.save.migrate = touched`; `all` writes every block at the version of the code):
    /// given by `SaveLimits::reading`, the one reading of the setting.
    pub fn keeping_origins(self, keep: bool) -> Self {
        Self {
            keep_origins: keep,
            ..self
        }
    }

    /// The longest key of source an object holds, in bytes.
    pub fn source_key_max_bytes(&self) -> u32 {
        self.source_key_max_bytes
    }

    /// The bounds `settings` give.
    pub fn from_settings(settings: &SceneDocumentSettings) -> Self {
        Self::of(&settings.source_key)
    }

    /// The bounds `source_key` gives.
    fn of(source_key: &SceneSourceKeySettings) -> Self {
        Self {
            source_key_max_bytes: source_key.max_bytes,
            keep_origins: true,
        }
    }
}

impl Default for DocumentLimits {
    /// The bounds of the declared defaults.
    fn default() -> Self {
        Self::of(&SceneSourceKeySettings::default())
    }
}

/// What a reading of a document needs from its host.
pub struct DocumentRead<'a> {
    /// The component types of the build, frozen.
    pub types: &'a FrozenTypes,
    /// The migration steps of the present modules.
    pub migrations: &'a MigrationRegistry,
    /// The bounds of the reading.
    pub limits: DocumentLimits,
}

impl Document {
    /// Reads `text` into the document, emptied first, with `reader` (its buffers kept from
    /// one reading to the next). A damaged document still opens: each faulty block is kept as
    /// it is and said in `report`; only a format the engine cannot read is refused.
    pub fn read(
        &mut self,
        text: &str,
        context: &DocumentRead<'_>,
        reader: &mut RecordReader,
        report: &mut ReadReport,
    ) -> Result<DocumentFormat, SceneError> {
        let mut reading = DocumentReading::new();
        self.clear();
        reader.keep_origins(context.limits.keep_origins);
        let format = self.with_builder(&mut reading, context, |builder, read_context| {
            reader.read(text, read_context, builder, report)
        })?;
        reading.texts_held()?;
        self.finish_reading(&mut reading, context, report)?;
        Ok(format)
    }

    /// Reads `text` as `read` does, the files of its shards each alone: what one leaves open —
    /// a text of several lines never closed — never reaches the next, and what it keeps outside
    /// any object stays its own.
    ///
    /// # Errors
    ///
    /// Those of `read`.
    pub fn read_scene_text(
        &mut self,
        text: &SceneText,
        context: &DocumentRead<'_>,
        reader: &mut RecordReader,
        report: &mut ReadReport,
    ) -> Result<DocumentFormat, SceneError> {
        if text.shards.is_empty() {
            return self.read(&text.text, context, reader, report);
        }
        check_text_length(text.text.len())?;
        let mut blocks = Blocks::new();
        cut_scene_text(text, &mut blocks);
        let mut reading = DocumentReading::new();
        let format = self.begin_reading(
            (text, &blocks),
            &mut reading,
            context,
            (&mut *reader, &mut *report),
        )?;
        let of_one_file =
            |a: &Range<usize>, b: &Range<usize>| text.shard_at(a.start) == text.shard_at(b.start);
        for blocks in blocks.objects.chunk_by(of_one_file) {
            self.read_blocks(
                (text, blocks, format),
                &mut reading,
                context,
                (&mut *reader, &mut *report),
            )?;
        }
        self.finish_reading(&mut reading, context, report)?;
        Ok(format)
    }

    /// Begins a reading in pieces (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md §3.12, `001-scene-sommaire-et-validation.md` A27): the document
    /// emptied, then the header of `text`, cut into `blocks` (`format::syntax::cut_scene_text`),
    /// read into it. The blocks of the objects follow by `read_blocks`, as many at a time as
    /// the caller wants, in the order of the file; `finish_reading` ends it. The same reading
    /// as `read`, cut where the caller yields.
    ///
    /// # Errors
    ///
    /// A format the engine cannot read, or a text of 4 GiB or more (`FileTooLarge`, as `read`
    /// refuses it): nothing more is read.
    pub fn begin_reading(
        &mut self,
        (text, blocks): (&SceneText, &Blocks),
        reading: &mut DocumentReading,
        context: &DocumentRead<'_>,
        (reader, report): (&mut RecordReader, &mut ReadReport),
    ) -> Result<DocumentFormat, SceneError> {
        if u32::try_from(text.text.len()).is_err() {
            return Err(SceneError::FileTooLarge);
        }
        reading.clear();
        reading.shard_count = to_u32(text.shards.len());
        self.clear();
        reader.keep_origins(context.limits.keep_origins);
        let format = self.with_builder(reading, context, |builder, read_context| {
            reader.read_head(&text.text, blocks, read_context, builder, report)
        })?;
        reading.texts_held()?;
        Ok(format)
    }

    /// Reads the blocks `blocks` of `text`, a document of `format`, all of one file, the next
    /// ones of the reading begun by `begin_reading`. A block that cannot be read is kept whole
    /// and said; in a shard file, its line is the one of that file, named by its rank
    /// (`SourceSpot::shard`).
    ///
    /// # Errors
    ///
    /// A block of a game save more recent than the game, or texts past 4 GiB
    /// (`FileTooLarge`): the reading stops.
    pub fn read_blocks(
        &mut self,
        (text, blocks, format): (&SceneText, &[Range<usize>], DocumentFormat),
        reading: &mut DocumentReading,
        context: &DocumentRead<'_>,
        (reader, report): (&mut RecordReader, &mut ReadReport),
    ) -> Result<(), SceneError> {
        reader.keep_origins(context.limits.keep_origins);
        reading.shard = blocks
            .first()
            .and_then(|block| text.shard_at(block.start))
            .map_or(NONE, to_u32);
        if reading.shard == NONE {
            // The file of the document alone: nothing of a shard file is read with it.
            let end = text.shards.first().copied().unwrap_or(text.text.len());
            let file_text = text.text.get(..end).unwrap_or_default();
            self.with_builder(reading, context, |builder, read_context| {
                reader.read_objects(file_text, blocks, format, read_context, builder, report)
            })?;
            return reading.texts_held();
        }
        // The shard file alone, its blocks from its start: a line is counted in it.
        let file = text.shard_range(reading.shard as usize);
        let mut file_blocks = core::mem::take(&mut reading.file_blocks);
        file_blocks.clear();
        file_blocks.extend(
            blocks
                .iter()
                .map(|block| block.start - file.start..block.end.min(file.end) - file.start),
        );
        let file_text = text.text.get(file).unwrap_or_default();
        let mut objects = file_blocks.as_slice();
        // The file begins: no object of another is followed, and what it holds before its first
        // object is kept as its own.
        let mut outside = None;
        if let Some((first, others)) = objects.split_first()
            && first.start == 0
        {
            (reading.last_object, reading.last_twin) = (None, 0);
            let piece = file_text.get(first.clone()).unwrap_or_default();
            if !opens_object(piece) {
                objects = others;
                if first_content(piece).is_some() || !holds_comments(piece) {
                    outside = Some(first);
                } else {
                    self.keep_tail(piece, reading.shard)?;
                }
            }
        }
        let said = report.remarks.list().len();
        let read = self.with_builder(reading, context, |builder, read_context| {
            if let Some(block) = outside {
                reader.keep_outside(file_text, block, builder, report)?;
            }
            reader.read_objects(file_text, objects, format, read_context, builder, report)
        });
        report.remarks.place_in_shard(said, reading.shard);
        reading.file_blocks = file_blocks;
        read.map_err(|error| error.in_shard(reading.shard))?;
        reading.texts_held()
    }

    /// Keeps the comments of `text`, which holds nothing else, as those that end the shard file
    /// `shard`.
    fn keep_tail(&mut self, text: &str, shard: u32) -> Result<(), SceneError> {
        for comment in text.lines().map(str::trim).filter(|line| !line.is_empty()) {
            let text = stored(self, comment)?;
            self.tail.push(TailComment { text, shard });
        }
        Ok(())
    }

    /// Ends a reading in pieces once every block is read: the values a column refused kept
    /// as blocks, the hierarchy built, who refers to whom indexed, and what an opening says
    /// given to `report`. `reading` is emptied, its room kept for the next one.
    ///
    /// # Errors
    ///
    /// Texts past 4 GiB (`FileTooLarge`): a refused value has no room to be kept.
    pub fn finish_reading(
        &mut self,
        reading: &mut DocumentReading,
        context: &DocumentRead<'_>,
        report: &mut ReadReport,
    ) -> Result<(), SceneError> {
        // A value its column refused is kept as a block, in canonical text: never lost.
        let references = core::mem::take(&mut self.references);
        let mut held = Ok(true);
        for (at, value, spot) in reading.refused.drain(..) {
            if held.is_ok() {
                held = self.keep_refused_value(at, &*value, spot, &references);
            }
        }
        self.references = references;
        if held.is_err() {
            reading.clear();
            return Err(SceneError::FileTooLarge);
        }
        let mut finish = Finish {
            parents: &reading.parents,
            spots: &reading.spots,
            remarks: core::mem::take(&mut reading.remarks),
        };
        finish.hierarchy(self);
        // Who refers to whom, kept from here by each change.
        self.refer_all();
        finish.dangling_values(self);
        finish.refused_texts(self, context.types);
        for remark in finish.remarks.list() {
            report
                .remarks
                .add(remark.code, remark.spot, finish.remarks.subject(remark));
        }
        reading.remarks = finish.remarks;
        reading.clear();
        Ok(())
    }

    /// Runs `read` with a builder of the document over `reading`, the references of the
    /// document lent to the reader as the handles of the objects being filled.
    fn with_builder<T>(
        &mut self,
        reading: &mut DocumentReading,
        context: &DocumentRead<'_>,
        read: impl FnOnce(&mut Builder<'_>, &mut ReadContext<'_>) -> T,
    ) -> T {
        let mut references = core::mem::take(&mut self.references);
        let mut builder = Builder {
            document: self,
            types: context.types,
            limits: context.limits,
            reading,
        };
        let mut read_context = ReadContext {
            types: context.types,
            migrations: context.migrations,
            entities: &mut references,
        };
        let outcome = read(&mut builder, &mut read_context);
        self.references = references;
        outcome
    }
}

/// What a reading of a document carries from one piece to the next: where it is, and what
/// it checks once every object is in. Its room is kept from one reading to the next.
pub struct DocumentReading {
    /// The record of the object being read; `NONE` between objects.
    open: u32,
    /// The parent each record names in its file.
    parents: Vec<Option<StableId>>,
    /// Where each record starts.
    spots: Vec<SourceSpot>,
    /// The lengths of the kept blocks, unknown fields and comments when the object began.
    started: (u32, u32, u32),
    /// The last object read: a block kept outside any object follows it.
    last_object: Option<StableId>,
    /// The rank of that object among those of its identity, from 0.
    last_twin: u32,
    /// How many objects of each identity written twice were read after the first.
    twins: FastMap<StableId, u32>,
    /// The blocks being read, as ranges of their shard file.
    file_blocks: Vec<Range<usize>>,
    /// The shard file being read; `NONE` for the file of the document.
    shard: u32,
    /// The count of shards of the document; 0 for one file.
    shard_count: u32,
    /// The values a column refused, each with its record and where it started: kept as
    /// blocks once the references of the reading are known.
    refused: Vec<(u32, Box<dyn Reflect>, SourceSpot)>,
    remarks: Remarks,
    /// Whether a text found no room in the texts of the document (past 4 GiB): the reading
    /// is refused once the piece that met it ends.
    texts_full: bool,
}

impl DocumentReading {
    /// A reading not begun.
    pub fn new() -> Self {
        Self {
            open: NONE,
            parents: Vec::new(),
            spots: Vec::new(),
            started: (0, 0, 0),
            last_object: None,
            last_twin: 0,
            twins: FastMap::default(),
            file_blocks: Vec::new(),
            shard: NONE,
            shard_count: 0,
            refused: Vec::new(),
            remarks: Remarks::new(),
            texts_full: false,
        }
    }

    /// The reading of one slice of a file of `shards` shard files, apart from the others.
    pub(crate) fn of_slice(shards: usize) -> Self {
        Self {
            shard_count: to_u32(shards),
            ..Self::new()
        }
    }

    /// Whether nothing read here waits for the end of the document: no identity twice, no value
    /// its column refused.
    pub(crate) fn stands_alone(&self) -> bool {
        self.twins.is_empty() && self.refused.is_empty() && !self.texts_full
    }

    /// Takes the reading `slice` of the blocks that follow those read here, whose objects are in
    /// the document: a slice that stands alone.
    pub(crate) fn absorb(&mut self, slice: &mut Self) {
        self.parents.append(&mut slice.parents);
        self.spots.append(&mut slice.spots);
        self.remarks.absorb(&slice.remarks);
        // A slice whose shard file begins there forgets the object read before it.
        if slice.last_object.is_some() || slice.shard != self.shard {
            self.last_object = slice.last_object;
            self.last_twin = 0;
        }
        self.shard = slice.shard;
    }

    /// Forgets where the last reading was, keeping the room.
    fn clear(&mut self) {
        self.open = NONE;
        self.parents.clear();
        self.spots.clear();
        self.started = (0, 0, 0);
        self.last_object = None;
        self.last_twin = 0;
        empty_map(&mut self.twins);
        self.shard = NONE;
        self.shard_count = 0;
        self.refused.clear();
        self.remarks.clear();
        self.texts_full = false;
    }

    /// `spot`, in the shard file being read.
    fn placed(&self, spot: SourceSpot) -> SourceSpot {
        SourceSpot {
            shard: (self.shard != NONE).then_some(self.shard),
            ..spot
        }
    }

    /// The object a block kept outside any object follows here, and the shard file it stays in,
    /// as the files will say them once saved: an object the file of the document holds takes the
    /// block to its shard with it, one another shard file holds leaves it there alone.
    fn followed(&self) -> (Option<StableId>, u32) {
        let Some(last) = self.last_object.filter(|_| self.shard_count > 0) else {
            return (self.last_object, self.shard);
        };
        let own = shard_of(last, self.shard_count);
        if self.shard == NONE || self.shard == own {
            (Some(last), own)
        } else {
            (None, self.shard)
        }
    }

    /// Refuses the reading (`FileTooLarge`) when a text found no room in the document.
    fn texts_held(&self) -> Result<(), SceneError> {
        if self.texts_full {
            return Err(SceneError::FileTooLarge);
        }
        Ok(())
    }
}

impl Default for DocumentReading {
    fn default() -> Self {
        Self::new()
    }
}

/// The sink of the records of one reading.
struct Builder<'d> {
    document: &'d mut Document,
    types: &'d FrozenTypes,
    limits: DocumentLimits,
    reading: &'d mut DocumentReading,
}

impl Builder<'_> {
    /// Stores `text` in the texts of the document; a text with no room left marks the reading
    /// refused, its range empty.
    fn store(&mut self, text: &str) -> TextRange {
        self.document.store_text(text).unwrap_or_else(|_| {
            self.reading.texts_full = true;
            TextRange::default()
        })
    }
}

/// Keeps the tables that end the file being read, in `tree`, then its last comments.
fn end_file_as(
    document: &mut Document,
    reading: &DocumentReading,
    tree: &SourceTree,
) -> Result<(), SceneError> {
    if !tree.trailer_tables().is_empty() {
        // They are written in the file of the document.
        document.misplaced.insert(reading.shard);
        document.head.begin_trailer();
        for table in tree.trailer_tables() {
            copy_table(tree, table, &mut document.head);
        }
    }
    end_file_with(document, reading, tree.tail_comments())
}

/// Keeps `comments`, those that end the file being read, as its own.
fn end_file_with<'c>(
    document: &mut Document,
    reading: &DocumentReading,
    comments: impl Iterator<Item = &'c str>,
) -> Result<(), SceneError> {
    if reading.shard_count > 0 && reading.shard == NONE {
        // The next save writes the objects in their shards: the comments end the header then.
        let head = &mut document.head;
        let mut every: Vec<String> = head.tail_comments().map(str::to_owned).collect();
        every.extend(comments.map(str::to_owned));
        let first = to_u32(head.comments.len());
        for comment in &every {
            head.store_comment(comment);
        }
        head.tail = (first, to_u32(head.comments.len()));
        return Ok(());
    }
    for comment in comments {
        let text = stored(document, comment)?;
        document.tail.push(TailComment {
            text,
            shard: reading.shard,
        });
    }
    Ok(())
}

/// Whether the lines of `text`, blank or comments, are ones TOML takes: no control character.
fn holds_comments(text: &str) -> bool {
    !text.lines().any(|line| {
        line.bytes()
            .any(|byte| byte.is_ascii_control() && byte != b'\t')
    })
}

/// Stores `text` in the texts of `document`; a text with no room left refuses the reading.
fn stored(document: &mut Document, text: &str) -> Result<TextRange, SceneError> {
    document
        .store_text(text)
        .map_err(|_| SceneError::FileTooLarge)
}

impl RecordSink for Builder<'_> {
    fn header(&mut self, head: &SourceTree) -> Result<(), SceneError> {
        let to = &mut self.document.head;
        to.clear();
        to.set_schema(head.schema());
        if let Some(format) = head.format() {
            to.set_format(format);
        }
        for table in head.head_tables() {
            copy_table(head, table, to);
        }
        // A file without objects ends its header with the tables that end the file.
        to.begin_trailer();
        for table in head.trailer_tables() {
            copy_table(head, table, to);
        }
        to.tail = copy_comments(head, head.tail, to);
        Ok(())
    }

    fn object(&mut self, head: &ObjectHead<'_>) -> Result<(), SceneError> {
        let spot = self.reading.placed(head.spot);
        let document = &mut *self.document;
        let at = to_u32(document.records.len());
        if at == NONE {
            return Err(SceneError::FileTooLarge);
        }
        let mut flags = flag::LIVE;
        match document.index.get(&head.id).copied() {
            Some(first) => {
                flags |= flag::DUPLICATE;
                let met = self.reading.twins.entry(head.id).or_insert(0);
                *met = met.saturating_add(1);
                self.reading.last_twin = *met;
                let first_spot = self
                    .reading
                    .spots
                    .get(first as usize)
                    .copied()
                    .unwrap_or_default();
                if let Some(record) = document.records.get_mut(first as usize) {
                    record.flags |= flag::DUPLICATE;
                }
                let mut text = [0_u8; STABLE_ID_TEXT_BYTES];
                let of_shard = first_spot
                    .shard
                    .map_or_else(String::new, |shard| format!(" of the shard {shard}"));
                let subject = format!(
                    "{}, first at line {}{of_shard}",
                    id_text(head.id, &mut text),
                    first_spot.line
                );
                self.reading
                    .remarks
                    .add(codes::OBJECT_ID_DUPLICATE, spot, &subject);
            }
            None => {
                document.index.insert(head.id, at);
                self.reading.last_twin = 0;
            }
        }
        let tree = head.syntax;
        let keys = tree
            .objects()
            .first()
            .and_then(|object| tree.tables(object).first());
        // An empty name is a name: the reader gives none, the keys of the object hold it. A
        // name that is not a text is none: its key is kept as written, by syntax.
        let (name, name_not_text) = match head.name {
            Some(name) => (Some(name), false),
            None => match keys.and_then(|keys| tree.entry(keys, "name")) {
                Some(entry) if tree.text(entry).is_none() => (None, true),
                entry => (entry.map(|_| ""), false),
            },
        };
        let name = match name {
            Some(name) => {
                flags |= flag::NAMED;
                stored(document, name)?
            }
            None => TextRange::default(),
        };
        if !is_order_key(head.order) {
            // Kept as it is; a sibling still finds a key next to it, by its bytes.
            self.reading
                .remarks
                .add(codes::ORDER_KEY_UNUSUAL, spot, "order");
        }
        let order = stored(document, head.order)?;
        let links = to_u32(document.links.len());
        document.records.push(ObjectRecord {
            id: head.id,
            revision: AS_READ,
            name,
            order,
            parent: NONE,
            first_child: NONE,
            next_sibling: NONE,
            prev_sibling: NONE,
            descendants: 0,
            links: (links, links),
            aux: NONE,
            generation: core::num::NonZeroU32::MIN,
            flags,
        });
        self.reading.parents.push(head.parent);
        self.reading.spots.push(spot);
        if let Some(key) = head.source_key {
            let range = stored(document, key)?;
            if let Some(aux) = document.aux_mut(at) {
                aux.source_key = Some(range);
            }
            if key.len() > self.limits.source_key_max_bytes as usize {
                self.reading
                    .remarks
                    .add(codes::SOURCE_KEY_TOO_LONG, spot, "source_key");
            }
        }
        if let Some(object) = tree.objects().first()
            && (name_not_text || says_more(tree, object, PLAIN_KEYS))
        {
            // The keys the record holds stay too: their comments are written with them.
            let kept = copy_object(tree, object, head.id, &[], &mut document.syntax);
            if let Some(aux) = document.aux_mut(at) {
                aux.syntax = kept;
            }
        }
        // Its own shard file is not the one it was read from: the next save writes both, or it
        // would be lost by the one, or twice in the two.
        if self.reading.shard_count > 0 {
            let own = shard_of(head.id, self.reading.shard_count);
            if own != self.reading.shard {
                document.misplaced.insert(own);
                document.misplaced.insert(self.reading.shard);
            }
        }
        // The last block of the file gives the tables that end it, then its last comments.
        end_file_as(document, self.reading, tree)?;
        self.reading.last_object = Some(head.id);
        self.reading.open = at;
        self.reading.started = (
            to_u32(document.kept.len()),
            to_u32(document.unknown.len()),
            to_u32(document.comments.len()),
        );
        Ok(())
    }

    fn component(&mut self, key: ComponentKey, value: &dyn Reflect) -> Result<(), SceneError> {
        let open = self.reading.open;
        let pushed = self
            .document
            .column_mut(self.types, key)
            .and_then(|column| {
                let row = column.values.push_reflected(value)?;
                column.owners.push(open);
                Ok(row)
            });
        match pushed {
            Ok(row) => {
                let document = &mut *self.document;
                document.links.push(Link { key, row });
                let end = to_u32(document.links.len());
                if let Some(record) = document.records.get_mut(open as usize) {
                    record.links.1 = end;
                }
                Ok(())
            }
            Err(EcsError::Full) => Err(SceneError::FileTooLarge),
            Err(_) => {
                // The reader checked the value as its type does: a refusal of the column is
                // said, and the value kept as a block, never lost. Its copy is written once
                // the references of the reading are known; a type without a starting value
                // is written at once, with none.
                let spot = self
                    .reading
                    .spots
                    .get(open as usize)
                    .copied()
                    .unwrap_or_default();
                self.reading.remarks.add(
                    format_codes::VALUE_INVALID,
                    spot,
                    value.type_desc().stable_name,
                );
                let copy = value.type_desc().default_value.and_then(|make| {
                    let mut copy = make();
                    copy.set_from(value).ok().map(|()| copy)
                });
                match copy {
                    Some(copy) => self.reading.refused.push((open, copy, spot)),
                    None => {
                        self.document
                            .keep_refused_value(open, value, spot, &NoEntities)
                            .map_err(|_| SceneError::FileTooLarge)?;
                    }
                }
                Ok(())
            }
        }
    }

    fn kept_block(&mut self, block: &KeptBlock<'_>) {
        let type_name = self.store(block.type_name);
        // The comments that end the file are its own, not those of its last block: an object may
        // come between the two since.
        let (mut kept, mut below) = (block.text, "");
        if self.reading.open == NONE {
            let (above, comments) = kept.split_at(comments_below(kept));
            if holds_comments(comments) {
                (kept, below) = (above, comments);
            }
        }
        let text = self.store(kept);
        let comments = below.lines().map(str::trim);
        let comments = comments.filter(|line| !line.is_empty());
        if end_file_with(self.document, self.reading, comments).is_err() {
            self.reading.texts_full = true;
        }
        let document = &mut *self.document;
        let entry = KeptEntry {
            reason: block.reason,
            type_name,
            version: block.version,
            text,
            spot: self.reading.placed(block.spot),
        };
        if self.reading.open == NONE {
            // One that leaves a text open ends its file, whatever it follows: gone to another file,
            // it would close, or be closed by, the text one leaves open there.
            let (after, shard) = if leaves_text_open(kept) {
                (self.reading.last_object, self.reading.shard)
            } else {
                self.reading.followed()
            };
            document.loose.push(LooseBlock {
                block: entry,
                after,
                // After an object read twice: which of its twins.
                twin: self.reading.last_twin,
                past: 0,
                shard,
            });
        } else {
            document.kept.push(entry);
        }
    }

    fn file_end(&mut self, tree: &SourceTree) -> Result<(), SceneError> {
        end_file_as(self.document, self.reading, tree)
    }

    fn end_object(&mut self) {
        let document = &mut *self.document;
        let (kept, unknown, comments) = self.reading.started;
        let ends = (
            to_u32(document.kept.len()),
            to_u32(document.unknown.len()),
            to_u32(document.comments.len()),
        );
        if ends != (kept, unknown, comments)
            && let Some(aux) = document.aux_mut(self.reading.open)
        {
            aux.kept = (kept, ends.0);
            aux.unknown = (unknown, ends.1);
            aux.comments = (comments, ends.2);
        }
        self.reading.open = NONE;
    }

    fn unknown_field(&mut self, component: ComponentKey, path: &FieldPath, name: &str, text: &str) {
        let name = self.store(name);
        let text = self.store(text);
        self.document.unknown.push(UnknownEntry {
            key: component,
            path: *path,
            name,
            text,
        });
    }

    fn migrated_from(&mut self, component: ComponentKey, version: u32, text: &str) {
        let open = self.reading.open;
        self.document.origins.keep(open, (component, version), text);
    }

    fn comment(&mut self, place: CommentPlace<'_>, text: &str) {
        let field = place.field.map(|field| self.store(field));
        let text = self.store(text);
        self.document.comments.push(CommentEntry {
            key: place.component,
            field,
            trailing: place.trailing,
            text,
        });
    }
}

/// What a reading checks once every object is in.
struct Finish<'b> {
    parents: &'b [Option<StableId>],
    spots: &'b [SourceSpot],
    remarks: Remarks,
}

impl Finish<'_> {
    fn spot(&self, at: u32) -> SourceSpot {
        self.spots.get(at as usize).copied().unwrap_or_default()
    }

    /// Builds the hierarchy: each parent found, the lists of children, the counts of
    /// descendants. A parent absent from the document, or a cycle, leaves the object a root,
    /// its parent kept as written and said.
    fn hierarchy(&mut self, document: &mut Document) {
        let count = to_u32(document.records.len());
        let mut subject = String::new();
        for at in 0..count {
            let Some(written) = self.parents.get(at as usize).copied().flatten() else {
                continue;
            };
            match document.index.get(&written).copied() {
                Some(parent) if parent != at => {
                    if let Some(record) = document.records.get_mut(at as usize) {
                        record.parent = parent;
                    }
                }
                found => {
                    if let Some(aux) = document.aux_mut(at) {
                        aux.written_parent = Some(written);
                    }
                    let mut text = [0_u8; STABLE_ID_TEXT_BYTES];
                    match found {
                        None => {
                            // The field and the identity it names.
                            dangling_subject(
                                "parent",
                                "",
                                id_text(written, &mut text),
                                &mut subject,
                            );
                            self.remarks
                                .add(codes::REFERENCE_DANGLING, self.spot(at), &subject);
                        }
                        Some(_) => {
                            self.remarks
                                .add(format_codes::VALUE_INVALID, self.spot(at), "parent");
                        }
                    }
                }
            }
        }
        // The lists of children, each in its order. A file the engine wrote lists the children
        // of each object in their order: each put last among its siblings, in one pass. Past
        // the first one out of its order, every record is sorted once by its parent, its key
        // and its identity, then each put last among its siblings.
        if !link_in_file_order(document, count) {
            let mut sorted: Vec<u32> = (0..count).collect();
            sorted.sort_unstable_by(|&a, &b| {
                let parent = |at: u32| document.records.get(at as usize).map_or(NONE, |r| r.parent);
                (parent(a), document.sort_key(a)).cmp(&(parent(b), document.sort_key(b)))
            });
            for at in sorted {
                let parent = document.records.get(at as usize).map_or(NONE, |r| r.parent);
                let last = document.last_child_of(parent);
                document.link_after(parent, last, at);
            }
        }
        let mut visited = vec![false; count as usize];
        let mut stack = Vec::new();
        let mut reached = 0_u32;
        let mut root = document.first_root;
        while let Some(record) = document.records.get(root as usize) {
            let next = record.next_sibling;
            count_descendants(document, root, &mut visited, &mut stack);
            reached = reached.saturating_add(
                document
                    .records
                    .get(root as usize)
                    .map_or(0, |r| r.descendants.saturating_add(1)),
            );
            root = next;
        }
        if reached >= count {
            return;
        }
        // What no root reaches lies in a cycle, or under one: the cycle is broken where the
        // walk up from it comes back, that object becomes a root. The roots made are put in
        // their places at the end, all in one walk of the roots.
        let mut broken = Vec::new();
        let mut walk = vec![NONE; count as usize];
        for start in 0..count {
            if visited.get(start as usize).copied().unwrap_or(true) {
                continue;
            }
            let mut at = start;
            while walk.get(at as usize).is_some_and(|&mark| mark != start) {
                if let Some(mark) = walk.get_mut(at as usize) {
                    *mark = start;
                }
                at = document.records.get(at as usize).map_or(NONE, |r| r.parent);
            }
            if at == NONE || visited.get(at as usize).copied().unwrap_or(true) {
                continue;
            }
            break_cycle(document, at);
            broken.push(at);
            self.remarks
                .add(format_codes::VALUE_INVALID, self.spot(at), "parent");
            count_descendants(document, at, &mut visited, &mut stack);
        }
        link_roots(document, &mut broken);
    }

    /// Says the references to entities of the values that name an object the document does
    /// not hold: the identity kept, the reference dangling.
    fn dangling_values(&mut self, document: &Document) {
        let any = document
            .references
            .ids
            .iter()
            .any(|id| !document.index.contains_key(id));
        if !any {
            return;
        }
        let (mut path, mut subject) = (String::new(), String::new());
        for column in document.columns.iter().flatten() {
            if !column.holds_references {
                continue;
            }
            let desc = column.values.desc();
            let mut judgments = ReferenceJudgments::new();
            for (row, &owner) in column.owners.iter().enumerate() {
                let Some(value) = column.values.row(u32::try_from(row).unwrap_or(NONE)) else {
                    continue;
                };
                each_held_handle(value, (&mut judgments, &mut path), &mut |handle, field| {
                    if let Some(id) = document.references.id_of_handle(handle)
                        && !document.index.contains_key(&id)
                    {
                        // The type, the field and the identity it names.
                        let mut text = [0_u8; STABLE_ID_TEXT_BYTES];
                        dangling_subject(
                            desc.stable_name,
                            field,
                            id_text(id, &mut text),
                            &mut subject,
                        );
                        self.remarks
                            .add(codes::REFERENCE_DANGLING, self.spot(owner), &subject);
                    }
                });
            }
        }
    }

    /// Says, in the blocks kept for an invalid value, a path where the identity of an asset
    /// is due, and, in a screen, a literal text where a key of text is due, at any depth of
    /// the value: each with its field and its line.
    fn refused_texts(&mut self, document: &Document, types: &FrozenTypes) {
        let screen = document.head_text("purpose") == Some(UI_SCREEN);
        // Made at the first block to read again: a rare path, for a block already refused.
        let mut reader: Option<ValueReader> = None;
        let mut seen = Vec::new();
        let mut stack: Vec<(u32, Level, u32)> = Vec::new();
        for kept in &document.kept {
            if kept.reason != KeptReason::ValueInvalid {
                continue;
            }
            let Ok(desc) = types
                .type_by_name(document.text(kept.type_name))
                .and_then(|key| types.decl(key))
                .map(|decl| decl.desc)
            else {
                continue;
            };
            if !may_refuse(desc, screen, &mut seen) {
                continue;
            }
            let block = document.text(kept.text);
            let reader = reader.get_or_insert_with(ValueReader::default);
            if !reader.read(block) {
                continue;
            }
            let tree = &reader.tree;
            let Some(table) = tree
                .find(ROOT, "object")
                .and_then(|object| tree.children(object).next())
            else {
                continue;
            };
            stack.clear();
            stack.push((
                table,
                Level::Value(desc, desc.value_kind, desc.value_kind),
                NONE,
            ));
            while let Some((node, level, named)) = stack.pop() {
                let level = ValueReader::skip_optional(level);
                // A text is tested; a list or a table of such texts is walked down.
                if let Some(text) = tree.text_of(node)
                    && let Level::Value(_, kind, _) = level
                    && let Some(code) = refusal(kind, screen)
                {
                    let refused = if code == codes::LITERAL_TEXT_REFUSED {
                        !is_text_key(text)
                    } else {
                        is_a_path(text)
                    };
                    if refused {
                        let at = tree.node(node).map_or(0, |found| found.value_start);
                        let mut spot = kept.spot;
                        spot.line += lines_before(block, at);
                        self.remarks.add(code, spot, tree.key(named));
                    }
                    continue;
                }
                for inner in reader.inner(node, level) {
                    let named = if inner.keyed { inner.node } else { named };
                    stack.push((inner.node, inner.level, named));
                }
            }
        }
    }
}

impl Document {
    /// Keeps the value `value` of the record `at`, which its column refused, as a block of
    /// canonical text (`scene.value_invalid` said it): written back as it came, never lost.
    /// `entities` gives the identities of its references. Whether it could be written;
    /// refused (`TextsFull`) when its texts find no room in the document.
    pub(crate) fn keep_refused_value(
        &mut self,
        at: u32,
        value: &dyn Reflect,
        spot: SourceSpot,
        entities: &dyn EntityIds,
    ) -> Result<bool, DocumentError> {
        let Some(id) = self.records.get(at as usize).map(|record| record.id) else {
            return Ok(false);
        };
        let mut tree = SourceTree::new();
        tree.begin_object(id);
        if ComponentWriter::new()
            .write_component(value, entities, &mut tree)
            .is_err()
        {
            return Ok(false);
        }
        let mut text = String::new();
        TreeWriter::new().write(&tree, &mut text);
        // The block alone: what follows the keys of its object.
        let Some(block) = text
            .find(BLOCK_START)
            .and_then(|start| text.get(start + 1..))
        else {
            return Ok(false);
        };
        let desc = value.type_desc();
        self.texts_fit(desc.stable_name.len().saturating_add(block.len()))?;
        let entry = KeptEntry {
            reason: KeptReason::ValueInvalid,
            type_name: self.store_text(desc.stable_name)?,
            version: desc.version,
            text: self.store_text(block)?,
            spot,
        };
        self.append_kept(at, entry);
        Ok(true)
    }
}

/// What starts the block of a component, on its own line, in canonical text.
const BLOCK_START: &str = "\n[object.";

/// Writes into `subject` (emptied first) what a dangling reference of a value says: its type,
/// its field and the identity it names (`test.crate.target 1f2c…`).
pub(crate) fn dangling_subject(type_name: &str, field: &str, target: &str, subject: &mut String) {
    dangling_field(type_name, field, subject);
    subject.push(' ');
    subject.push_str(target);
}

/// Writes into `out` (emptied first) the type and the field of a reference: `test.crate.target`,
/// or the type alone for a value that is a reference.
pub(crate) fn dangling_field(type_name: &str, field: &str, out: &mut String) {
    out.clear();
    out.push_str(type_name);
    if !field.is_empty() {
        out.push('.');
        out.push_str(field);
    }
}

/// What a value of `kind` refuses in a text: a path where the identity of an asset is due,
/// and, in a screen, a literal text where a key of text is due.
fn refusal(kind: ValueKind, screen: bool) -> Option<ErrorCode> {
    match kind {
        ValueKind::AssetRef => Some(format_codes::ASSET_PATH_REFUSED),
        ValueKind::TextKey if screen => Some(codes::LITERAL_TEXT_REFUSED),
        _ => None,
    }
}

/// Whether a value of `root` can hold, at any depth, the identity of an asset, or, in a
/// screen, a key of text; `seen` is a buffer of the walk.
fn may_refuse(root: &'static TypeDesc, screen: bool, seen: &mut Vec<&'static TypeDesc>) -> bool {
    seen.clear();
    seen.push(root);
    let mut at = 0;
    while let Some(&desc) = seen.get(at) {
        at += 1;
        let fields = desc
            .fields
            .iter()
            .chain(desc.variants.iter().flat_map(|variant| variant.fields));
        for field in fields {
            if refusal(field.value_kind, screen).is_some()
                || refusal(field.item_kind, screen).is_some()
            {
                return true;
            }
            let inner = field.type_desc();
            if !seen.iter().any(|known| core::ptr::eq(*known, inner)) {
                seen.push(inner);
            }
        }
    }
    false
}

/// The count of line breaks of `block` before the offset `at`.
fn lines_before(block: &str, at: u32) -> u32 {
    let end = (at as usize).min(block.len());
    to_u32(memchr::memchr_iter(b'\n', block.as_bytes().get(..end).unwrap_or_default()).count())
}

/// Puts each of the `count` records last among the children of its parent, in the order of the
/// file: whether each came after its siblings before it. At the first that does not, every
/// list is undone, for a sort.
fn link_in_file_order(document: &mut Document, count: u32) -> bool {
    for at in 0..count {
        let parent = document.records.get(at as usize).map_or(NONE, |r| r.parent);
        let last = document.last_child_of(parent);
        if last != NONE && document.sort_key(at) < document.sort_key(last) {
            for record in &mut document.records {
                record.first_child = NONE;
                record.next_sibling = NONE;
                record.prev_sibling = NONE;
            }
            document.first_root = NONE;
            return false;
        }
        document.link_after(parent, last, at);
    }
    true
}

/// Makes the record `at`, in a cycle, a root out of every list: its parent kept as written.
/// `link_roots` puts it among the roots.
fn break_cycle(document: &mut Document, at: u32) {
    document.unlink(at);
    let parent = document.records.get(at as usize).map_or(NONE, |r| r.parent);
    let written = document
        .records
        .get(parent as usize)
        .map(|record| record.id);
    if let Some(record) = document.records.get_mut(at as usize) {
        record.parent = NONE;
    }
    if let Some(aux) = document.aux_mut(at) {
        aux.written_parent = written;
    }
}

/// Puts the records `roots`, made roots, in their places among the roots: sorted, then merged
/// from the last root down, so that the roots are walked once, whatever their count.
fn link_roots(document: &mut Document, roots: &mut [u32]) {
    roots.sort_unstable_by(|&a, &b| document.sort_key(a).cmp(&document.sort_key(b)));
    let mut after = document.last_child_of(NONE);
    for &at in roots.iter().rev() {
        while after != NONE && document.sort_key(at) < document.sort_key(after) {
            document.step();
            after = document.previous_sibling(after);
        }
        document.link_after(NONE, after, at);
    }
}

/// Counts the descendants of every object under `top`, `top` included, by a walk in post
/// order; marks them visited.
fn count_descendants(
    document: &mut Document,
    top: u32,
    visited: &mut [bool],
    stack: &mut Vec<(u32, bool)>,
) {
    stack.clear();
    stack.push((top, false));
    while let Some((at, done)) = stack.pop() {
        if done {
            let mut total = 0_u32;
            let mut child = document
                .records
                .get(at as usize)
                .map_or(NONE, |r| r.first_child);
            while let Some(record) = document.records.get(child as usize) {
                total = total.saturating_add(record.descendants.saturating_add(1));
                child = record.next_sibling;
            }
            if let Some(record) = document.records.get_mut(at as usize) {
                record.descendants = total;
            }
            continue;
        }
        if visited.get(at as usize).copied().unwrap_or(true) {
            continue;
        }
        if let Some(mark) = visited.get_mut(at as usize) {
            *mark = true;
        }
        stack.push((at, true));
        let mut child = document
            .records
            .get(at as usize)
            .map_or(NONE, |r| r.first_child);
        while let Some(record) = document.records.get(child as usize) {
            stack.push((child, false));
            child = record.next_sibling;
        }
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use t3dd_base::test_support::Outcome;
    use t3dd_ecs::{Component, ComponentDecl, ComponentSet, Role};

    use super::*;
    use crate::document::DocumentWriter;
    use crate::format::RecordReader;

    /// A value of one number: a component of the tests of the documents, written once.
    #[derive(Clone, Debug, PartialEq, Default, t3dd_reflect::Reflect)]
    #[reflect(name = "test.thing")]
    pub(crate) struct Thing {
        pub(crate) level: u32,
    }

    impl Component for Thing {
        const DECL: &'static ComponentDecl =
            &ComponentDecl::of_cloneable::<Thing>().with_role(Role::Authored);
    }

    static THINGS: ComponentSet = ComponentSet {
        module: "test",
        components: &[Thing::DECL],
    };

    fn opened(text: &str) -> Outcome<Document> {
        let types = t3dd_ecs::test_support::types_of(&[&THINGS])?;
        let migrations = MigrationRegistry::new();
        let context = DocumentRead {
            types: &types,
            migrations: &migrations,
            limits: DocumentLimits::default(),
        };
        let mut document = Document::new();
        let mut report = ReadReport::new();
        document.read(text, &context, &mut RecordReader::new(), &mut report)?;
        Ok(document)
    }

    #[test]
    fn a_file_without_a_format_key_says_so() {
        let refused = opened("[[objects]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\n");
        let message = refused
            .err()
            .map(|error| error.to_string())
            .unwrap_or_default();
        assert!(message.contains("no `format` key"), "{message}");
    }

    #[test]
    fn a_block_kept_after_the_second_twin_is_written_after_it() -> Outcome {
        let id = "1f2c4a1b7e3d5f60-0000000000000001";
        let text = format!(
            "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"{id}\"\nname = \"first\"\n\n[[object]]\nid = \"after the first\"\n\n[[object]]\nid = \"{id}\"\nname = \"second\"\n\n[[object]]\nid = \"after the second\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\nname = \"third\"\n"
        );
        let document = opened(&text)?;
        assert_eq!(document.loose.len(), 2);
        let mut written = String::new();
        DocumentWriter::new().write_text(&document, &mut written)?;
        let at = |part: &str| written.find(part).ok_or("written");
        assert!(at("\"first\"")? < at("after the first")?);
        assert!(at("after the first")? < at("\"second\"")?);
        assert!(at("\"second\"")? < at("after the second")?);
        assert!(at("after the second")? < at("\"third\"")?);
        Ok(())
    }

    #[test]
    fn siblings_written_out_of_their_order_are_read_in_it() -> Outcome {
        let mut text = "format = \"t3dd.scene.v1\"\n".to_owned();
        for (rank, order) in [(1, "a"), (2, "c"), (3, "b")] {
            text.push_str(&format!(
                "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-{rank:016x}\"\norder = \"{order}\"\n"
            ));
        }
        let document = opened(&text)?;
        let orders: Vec<&str> = document
            .children(None)
            .filter_map(|slot| document.order(slot))
            .collect();
        assert_eq!(orders, ["a", "b", "c"]);
        Ok(())
    }

    #[test]
    fn many_cycles_of_parents_are_broken_in_one_walk_of_the_roots() -> Outcome {
        const COUNT: u64 = 300;
        let mut text = "format = \"t3dd.scene.v1\"\n".to_owned();
        // Roots whose keys sort after every object of a cycle.
        for rank in 0..COUNT {
            text.push_str(&format!(
                "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-{:016x}\"\norder = \"z\"\n",
                rank + 1
            ));
        }
        // Cycles of two objects, each naming the other.
        for rank in 0..COUNT {
            let (one, two) = (0x1000 + 2 * rank, 0x1001 + 2 * rank);
            for (id, parent) in [(one, two), (two, one)] {
                text.push_str(&format!(
                    "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-{id:016x}\"\nparent = \"1f2c4a1b7e3d5f60-{parent:016x}\"\norder = \"a\"\n"
                ));
            }
        }
        let document = opened(&text)?;
        let roots: Vec<crate::document::ObjectSlot> = document.children(None).collect();
        assert_eq!(roots.len(), 2 * usize::try_from(COUNT)?);
        let keys: Vec<_> = roots
            .iter()
            .map(|&slot| (document.order(slot).map(str::to_owned), document.id(slot)))
            .collect();
        assert!(keys.is_sorted(), "the roots in their order");
        let steps = document.steps.get();
        assert!(steps < COUNT * COUNT / 4, "{steps} steps");
        Ok(())
    }

    #[test]
    fn a_block_after_a_twin_follows_it_when_its_identity_changes() -> Outcome {
        let twin = "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\n";
        let text = format!(
            "format = \"t3dd.scene.v1\"\n{twin}\n[[object]]\nid = = 1\n{twin}\n[[object]]\nid = = 2\n"
        );
        let written = |document: &Document| -> Outcome<String> {
            let mut out = String::new();
            DocumentWriter::new().write_text(document, &mut out)?;
            Ok(out)
        };
        let id = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 1);
        let new = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 2);
        // The block of the occurrence changed, then the one of the other.
        for (occurrence, moved, stayed) in [(1, "= = 1", "= = 2"), (2, "= = 2", "= = 1")] {
            let mut document = opened(&text)?;
            assert_eq!(written(&document)?, text);
            document.reidentify_occurrence(id, occurrence, new)?;
            let renamed = written(&document)?;
            let place = |needle: &str| renamed.find(needle).ok_or("a place");
            // Both of one order key: written in the order of their identities.
            let order = [
                place("0000000000000001\"")?,
                place(stayed)?,
                place("0000000000000002\"")?,
                place(moved)?,
            ];
            assert!(order.is_sorted(), "{renamed}");
            document.restore_occurrence(new, id)?;
            assert_eq!(written(&document)?, text, "as it was");
        }
        Ok(())
    }

    #[test]
    fn a_block_whose_object_is_gone_follows_no_other_of_its_identity() -> Outcome {
        let object =
            |rank: u32| format!("\n[[object]]\nid = \"1f2c4a1b7e3d5f60-000000000000000{rank}\"\n");
        let text = format!(
            "format = \"t3dd.scene.v1\"\n{0}{0}\n[[object]]\nid = = 1\n{1}\n[[object]]\nid = = 2\n",
            object(1),
            object(2)
        );
        let id = |rank| StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, rank);
        let mut document = opened(&text)?;
        let types = crate::document::things()?;
        let gone = document.find(id(2)).ok_or("the last object")?;
        document.remove_subtree(gone, &types, &mut crate::document::Removed::default())?;
        let mut before = String::new();
        DocumentWriter::new().write_text(&document, &mut before)?;
        // A twin takes the identity of the object gone, then gives it back.
        document.reidentify_occurrence(id(1), 2, id(2))?;
        let after = |document: &Document, which: usize| {
            document
                .loose
                .get(which)
                .map(|block| (block.after, block.twin, block.past))
        };
        assert_eq!(
            after(&document, 0),
            Some((Some(id(2)), 0, 0)),
            "its own follows"
        );
        assert_eq!(
            after(&document, 1),
            Some((Some(id(2)), 0, 1)),
            "the other does not"
        );
        document.restore_occurrence(id(2), id(1))?;
        assert_eq!(after(&document, 0), Some((Some(id(1)), 1, 0)));
        assert_eq!(after(&document, 1), Some((Some(id(2)), 0, 0)), "as it was");
        let mut back = String::new();
        DocumentWriter::new().write_text(&document, &mut back)?;
        assert_eq!(back, before);
        Ok(())
    }

    #[test]
    fn a_block_whose_object_is_gone_follows_none_of_the_whole_document_renamed() -> Outcome {
        let text = "format = \"t3dd.scene.v1\"\nid = \"1f2c4a1b7e3d5f60-0000000000000009\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\n\n[[object]]\nid = = 1\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\n\n[[object]]\nid = = 2\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000003\"\norder = \"z\"\n";
        let id = |rank| StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, rank);
        let written = |document: &Document| -> Outcome<String> {
            let mut out = String::new();
            DocumentWriter::new().write_text(document, &mut out)?;
            Ok(out)
        };
        let types = crate::document::things()?;
        let mut document = opened(text)?;
        let gone = document.find(id(2)).ok_or("the second object")?;
        document.remove_subtree(gone, &types, &mut crate::document::Removed::default())?;
        let before = written(&document)?;
        let held = |document: &Document| -> Vec<_> {
            let loose = document.loose.iter();
            loose.map(|block| (block.after, block.past)).collect()
        };
        assert_eq!(held(&document), [(Some(id(1)), 0), (Some(id(2)), 0)]);
        // The first object takes the identity of the one gone; the last takes the first's.
        let pairs = [(id(1), id(2)), (id(3), id(1))];
        let mut keys = crate::document::KeysReplaced::default();
        let mut head = crate::document::HeadReplaced::default();
        document.reidentify(&pairs, None, &mut keys, &mut head)?;
        assert_eq!(
            held(&document),
            [(Some(id(2)), 0), (Some(id(2)), 1)],
            "its own follows, the other does not"
        );
        let renamed = written(&document)?;
        assert!(renamed.ends_with("\n[[object]]\nid = = 2\n"), "{renamed}");
        let of_first = "0000000000000002\"\n\n[[object]]\nid = = 1\n";
        assert!(renamed.contains(of_first), "{renamed}");
        document.reidentify_back(&pairs, &mut keys, &mut head)?;
        assert_eq!(held(&document), [(Some(id(1)), 0), (Some(id(2)), 0)]);
        assert_eq!(written(&document)?, before, "as it was");
        // Given back though never given: nothing follows another object.
        document
            .reidentify_back(&[(id(1), id(2))], &mut keys, &mut head)
            .ok();
        assert_eq!(held(&document), [(Some(id(1)), 0), (Some(id(2)), 0)]);
        Ok(())
    }

    #[test]
    fn a_block_whose_object_is_gone_follows_none_of_a_copy_renewed() -> Outcome {
        let text = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\n\n[[object]]\nid = = 2\n";
        let types = crate::document::things()?;
        let mut ids = t3dd_base::IdSource::new(t3dd_base::SessionSeed(0x1f2c_4a1b_7e3d_5f60), 2)?;
        let mut document = opened(text)?;
        let gone = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 2);
        let slot = document.find(gone).ok_or("the second object")?;
        document.remove_subtree(slot, &types, &mut crate::document::Removed::default())?;
        document.renew_identities(
            crate::document::DocumentKey(StableId::from_parts(1, 1)),
            &mut ids,
        );
        assert!(
            document.find(gone).is_some(),
            "the identity of the one gone, drawn"
        );
        let block = document.loose.first().ok_or("the block")?;
        assert_eq!((block.after, block.past), (Some(gone), 1), "not followed");
        Ok(())
    }

    #[test]
    fn each_block_after_many_twins_knows_the_one_it_follows() -> Outcome {
        const COUNT: u32 = 50;
        let mut text = "format = \"t3dd.scene.v1\"\n".to_owned();
        for rank in 0..COUNT {
            text.push_str(&format!(
                "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\n\n[[object]]\nid = = {rank}\n"
            ));
        }
        // An object of its own after them: the rank starts again.
        text.push_str(
            "\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\n\n[[object]]\nid = = 99\n",
        );
        let document = opened(&text)?;
        let twins: Vec<u32> = document.loose.iter().map(|block| block.twin).collect();
        let expected: Vec<u32> = (0..COUNT).chain([0]).collect();
        assert_eq!(twins, expected);
        Ok(())
    }

    #[test]
    fn a_name_that_is_not_a_text_is_written_back_as_read() -> Outcome {
        let text = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\nname = 5\n";
        let document = opened(text)?;
        let slot = document.slots().next().ok_or("the object")?;
        assert_eq!(document.name(slot), None, "no name");
        let mut written = String::new();
        DocumentWriter::new().write_text(&document, &mut written)?;
        assert_eq!(written, text);
        Ok(())
    }

    #[test]
    fn a_value_its_column_refuses_is_kept_and_written_back() -> Outcome {
        let head = "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\n";
        let whole = format!("{head}\n[object.\"test.thing@1\"]\nlevel = 3\n");
        let mut written = String::new();
        DocumentWriter::new().write_text(&opened(&whole)?, &mut written)?;
        // The same value, refused by its column: kept as a block, written back the same.
        let mut document = opened(head)?;
        assert!(document.keep_refused_value(
            0,
            &Thing { level: 3 },
            SourceSpot::default(),
            &NoEntities
        )?);
        let mut kept = String::new();
        DocumentWriter::new().write_text(&document, &mut kept)?;
        assert_eq!(kept, written);
        assert_eq!(document.kept.len(), 1);
        Ok(())
    }

    #[test]
    fn a_line_of_an_object_inside_a_text_stays_in_its_object() -> Outcome {
        let document = opened(
            "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\nnote = '''\n[[object]]\n# kept\n'''\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000002\"\n",
        )?;
        assert_eq!((document.slots().count(), document.loose.len()), (2, 0));
        // Written, then read again: the same two objects, the same text.
        let mut written = String::new();
        DocumentWriter::new().write_text(&document, &mut written)?;
        let again = opened(&written)?;
        assert_eq!((again.slots().count(), again.loose.len()), (2, 0));
        let mut twice = String::new();
        DocumentWriter::new().write_text(&again, &mut twice)?;
        assert_eq!(twice, written);
        Ok(())
    }

    #[test]
    fn a_key_of_source_is_found_without_a_walk() -> Outcome {
        use core::fmt::Write as _;
        /// Enough objects that a walk of them shows in the count of steps.
        const OBJECTS: u64 = 2_000;
        let mut text = String::from("format = \"t3dd.scene.v1\"\n");
        for number in 1..=OBJECTS {
            let key = if number > OBJECTS - 2 {
                "twin".to_owned()
            } else {
                format!("k{number}")
            };
            write!(
                text,
                "\n[[object]]\nid = \"{}\"\nsource_key = \"{key}\"\n",
                StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, number)
            )?;
        }
        let mut document = opened(&text)?;
        document.steps.set(0);
        let found: Vec<crate::document::ObjectSlot> = document.find_source_key("k1500").collect();
        assert_eq!(found.len(), 1);
        assert_eq!(document.find_source_key("nothing").count(), 0);
        assert_eq!(document.steps.get(), 0, "one lookup, no walk");
        assert_eq!(document.find_source_key("twin").count(), 2, "both twins");
        // A removed object is found no more; given back, found again.
        let types = t3dd_ecs::test_support::types_of(&[&THINGS])?;
        let mut removed = crate::document::Removed::default();
        let slot = *found.first().ok_or("the object")?;
        document.remove_subtree(slot, &types, &mut removed)?;
        assert_eq!(document.find_source_key("k1500").count(), 0, "removed");
        let after = removed.after().and_then(|id| document.find(id));
        document.restore_subtree(&removed, after, &types)?;
        assert_eq!(document.find_source_key("k1500").count(), 1, "given back");
        Ok(())
    }

    #[test]
    fn the_longest_key_of_source_follows_its_setting() -> Outcome {
        let types = t3dd_ecs::test_support::types_of(&[&THINGS])?;
        let migrations = MigrationRegistry::new();
        let key = "k".repeat(20);
        let text = format!(
            "format = \"t3dd.scene.v1\"\n\n[[object]]\nid = \"1f2c4a1b7e3d5f60-0000000000000001\"\nsource_key = \"{key}\"\n"
        );
        let said = |limits: DocumentLimits| -> Outcome<usize> {
            let context = DocumentRead {
                types: &types,
                migrations: &migrations,
                limits,
            };
            let mut document = Document::new();
            let mut report = ReadReport::new();
            document.read(&text, &context, &mut RecordReader::new(), &mut report)?;
            assert_eq!(document.find_source_key(&key).count(), 1, "kept");
            Ok(report
                .remarks
                .list()
                .iter()
                .filter(|remark| remark.code == codes::SOURCE_KEY_TOO_LONG)
                .count())
        };
        assert_eq!(said(DocumentLimits::default())?, 0);
        let mut settings = SceneDocumentSettings::default();
        settings.source_key.max_bytes = 16;
        assert_eq!(said(DocumentLimits::from_settings(&settings))?, 1);
        Ok(())
    }

    #[test]
    fn the_lines_before_a_value_are_counted_from_the_block() {
        let block = "# about\n[object.\"x@1\"]\nmesh = \"a/b\"";
        let at = block.find("\"a/b").map_or(0, to_u32);
        assert_eq!(lines_before(block, at), 2);
        assert_eq!(lines_before(block, 0), 0);
    }
}
