//! The compaction of the buffers of a document (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md §6, amendment 11 point
//! 3, amendment 13 point 7): a change never writes a text, a list of components or a kept
//! block in place — it appends — so the room of what it replaced is dead. Each buffer is built
//! again from the live objects as soon as it has dead room and its whole length passes the
//! factor `scene.documents.compact_dead_factor` times its live room — by default, when its
//! dead room passes its live room (the rule of a growing array, the other way round) —, the
//! others left as they are; and, on demand (`Document::compact`), each one that has dead room,
//! as the texts are before a change is refused for want of room. A pass walks
//! the entries of its buffer — the rare buffers through the auxiliary records, each knowing its
//! object — never every object for a buffer a few objects use. The memory follows the size of
//! the document, not the count of its edits.
//! Texts are shared between a copy and its source, so a buffer is rebuilt, never rewritten in
//! place, and a shared text is moved once, its holders still sharing it; the old buffer is kept
//! for the next compaction.

use std::sync::OnceLock;

use t3dd_collections::FastMap;

use crate::document::Document;
use crate::document::store::{
    CommentEntry, KeptEntry, NONE, ObjectAux, SharedTexts, TextRange, UnknownEntry, Waste,
    empty_map, flag, slice, slice_mut, text_in,
};
use crate::document::syntax_copy::copy_object;
use crate::format::syntax::value::to_u32;
use crate::settings::{SceneDocumentsSettings, SettingOutOfRange};

/// Copies the text `range` of `from` to the end of `to`; its range there.
pub(crate) fn moved(from: &str, range: TextRange, to: &mut String) -> TextRange {
    let at = to_u32(to.len());
    to.push_str(text_in(from, range));
    TextRange {
        start: at,
        len: range.len,
    }
}

/// The move of the texts of a document into a new buffer.
struct TextMove<'a> {
    from: &'a str,
    to: String,
    /// The shared texts, before the move.
    shared: &'a SharedTexts,
    /// Where each of them went, by its range before, and how many holders it has there.
    placed: FastMap<(u32, u32), (TextRange, u32)>,
}

impl TextMove<'_> {
    /// Moves the text `range`, or finds where another of its holders moved it.
    fn text(&mut self, range: TextRange) -> TextRange {
        let before = (range.start, range.len);
        if !self.shared.contains_key(&before) {
            return moved(self.from, range, &mut self.to);
        }
        let (from, to) = (self.from, &mut self.to);
        let place = self.placed.entry(before);
        let (there, holders) = place.or_insert_with(|| (moved(from, range, to), 0));
        *holders = holders.saturating_add(1);
        *there
    }
}

/// An entry whose texts live in a text buffer.
pub(crate) trait WithTexts: Copy {
    /// The entry, each of its texts replaced by what `map` makes of it.
    fn with_texts(self, map: impl FnMut(TextRange) -> TextRange) -> Self;
}

impl WithTexts for KeptEntry {
    fn with_texts(self, mut map: impl FnMut(TextRange) -> TextRange) -> Self {
        Self {
            type_name: map(self.type_name),
            text: map(self.text),
            ..self
        }
    }
}

impl WithTexts for UnknownEntry {
    fn with_texts(self, mut map: impl FnMut(TextRange) -> TextRange) -> Self {
        Self {
            name: map(self.name),
            text: map(self.text),
            ..self
        }
    }
}

impl WithTexts for CommentEntry {
    fn with_texts(self, mut map: impl FnMut(TextRange) -> TextRange) -> Self {
        Self {
            field: self.field.map(&mut map),
            text: map(self.text),
            ..self
        }
    }
}

/// Calls `each` with each text of `entries`.
pub(crate) fn each_text<T: WithTexts>(entries: &[T], mut each: impl FnMut(TextRange)) {
    for entry in entries {
        entry.with_texts(|range| {
            each(range);
            range
        });
    }
}

/// The bytes of the texts of `entries`: what a copy of them adds to a buffer of texts.
pub(crate) fn texts_of<T: WithTexts>(entries: &[T]) -> usize {
    let mut bytes = 0_usize;
    each_text(entries, |range| {
        bytes = bytes.saturating_add(range.len as usize);
    });
    bytes
}

/// Appends to `to` the entries of `from`, their texts copied from `from_texts` to the end of
/// `to_texts`; the range they take there.
pub(crate) fn copied_entries<T: WithTexts>(
    (from, from_texts): (&[T], &str),
    (to, to_texts): (&mut Vec<T>, &mut String),
) -> (u32, u32) {
    let first = to_u32(to.len());
    to.extend(
        from.iter()
            .map(|entry| entry.with_texts(|range| moved(from_texts, range, to_texts))),
    );
    (first, to_u32(to.len()))
}

/// Appends to `to` the entries of `range` of `from`; the range they take there.
fn moved_entries<T: Copy>(from: &[T], range: (u32, u32), to: &mut Vec<T>) -> (u32, u32) {
    let first = to_u32(to.len());
    to.extend_from_slice(slice(from, range));
    (first, to_u32(to.len()))
}

/// Builds `to` again from the entries of `from` the live objects hold: the range of each,
/// that `range` gives in its auxiliary record, moved there. The auxiliary records are walked,
/// not the objects; the turns of the walk, its steps.
fn compact_ranges<T: Copy>(
    aux: &mut [ObjectAux],
    from: &[T],
    to: &mut Vec<T>,
    range: fn(&mut ObjectAux) -> &mut (u32, u32),
) -> usize {
    to.clear();
    let mut turns = 0;
    for entry in aux.iter_mut() {
        turns += 1;
        if entry.owner != NONE {
            let held = range(entry);
            *held = moved_entries(from, *held, to);
        }
    }
    turns
}

/// When a buffer is built again.
#[derive(Clone, Copy)]
enum Due {
    /// After a change: when it has dead room and its whole length passes this factor times
    /// its live room (`scene.documents.compact_dead_factor`; at 2, when the dead room passes
    /// the live room). A buffer stays at most this factor times its content.
    Wasteful(usize),
    /// On demand: as soon as it has dead room.
    Any,
}

impl Due {
    /// Whether `dead` of `length` is enough.
    fn holds(self, dead: usize, length: usize) -> bool {
        match self {
            Self::Wasteful(factor) => {
                dead > 0 && length > length.saturating_sub(dead).saturating_mul(factor)
            }
            Self::Any => dead > 0,
        }
    }
}

impl Document {
    /// Builds again each buffer that has dead room and whose whole length passes the factor of
    /// compaction times its live room: called after each change. A buffer mostly alive is not
    /// touched.
    pub(crate) fn compact_if_wasteful(&mut self) {
        let factor = usize::try_from(self.compact_dead_factor).unwrap_or(usize::MAX);
        self.compact_due(Due::Wasteful(factor));
    }

    /// Sets the factor of compaction after a change (`scene.documents.compact_dead_factor`),
    /// taken by the next change.
    ///
    /// # Errors
    ///
    /// A factor out of the range of the setting (`setting.out_of_range`): the factor before
    /// stays.
    pub fn set_compact_dead_factor(&mut self, factor: u32) -> Result<(), SettingOutOfRange> {
        SettingOutOfRange::check(
            SceneDocumentsSettings::COMPACT_DEAD_FACTOR,
            factor,
            &SceneDocumentsSettings::COMPACT_DEAD_FACTOR_RANGE,
        )?;
        self.compact_dead_factor = factor;
        Ok(())
    }

    /// Builds again every buffer of the document that has dead room: texts (those a copy shares
    /// with its source stay shared), components, auxiliary records, kept blocks, unknown fields,
    /// comments, keys held by syntax, and the identities the values refer to. A buffer without
    /// dead room is left as it is. A save needs no call of it: its snapshot copies the live
    /// objects alone. A reference given by `reference_to` is valid until the next change of the document.
    pub fn compact(&mut self) {
        self.compact_due(Due::Any);
    }

    /// Builds again each buffer whose dead room `due` finds enough of its length.
    fn compact_due(&mut self, due: Due) {
        let Waste {
            texts: dead_texts,
            links,
            aux,
            kept,
            unknown,
            comments,
            syntax,
            syntax_text,
            ..
        } = self.waste;
        if due.holds(links, self.links.len()) {
            self.compact_links();
        }
        if due.holds(aux, self.aux.len()) {
            self.compact_aux();
        }
        if due.holds(kept, self.kept.len()) {
            self.compact_kept();
        }
        if due.holds(unknown, self.unknown.len()) {
            self.compact_unknown();
        }
        if due.holds(comments, self.comments.len()) {
            self.compact_comments();
        }
        if due.holds(syntax, self.syntax.objects().len())
            || due.holds(syntax_text, self.syntax.text.len())
        {
            self.compact_syntax();
        }
        if due.holds(dead_texts, self.texts.len()) {
            self.compact_texts();
        }
        // The identities no value names any more: the index of the references knows them.
        let numbered = self.references.ids.len();
        if due.holds(numbered.saturating_sub(self.referrers.named()), numbered) {
            self.compact_references();
        }
    }

    /// The components of the live objects, each range of them again.
    fn compact_links(&mut self) {
        let mut links = core::mem::take(&mut self.work.spare_links);
        links.clear();
        let Self {
            records,
            links: old,
            ..
        } = self;
        let mut turns = 0;
        for record in records.iter_mut() {
            turns += 1;
            if record.has(flag::LIVE) {
                record.links = moved_entries(old, record.links, &mut links);
            }
        }
        self.work.spare_links = core::mem::replace(&mut self.links, links);
        self.waste.links = 0;
        self.steps_of(turns);
    }

    /// The auxiliary records of the live objects, walked by their entries: each knows its
    /// object.
    fn compact_aux(&mut self) {
        let mut aux = core::mem::take(&mut self.work.spare_aux);
        aux.clear();
        let Self {
            records, aux: old, ..
        } = self;
        let mut turns = 0;
        for &entry in old.iter() {
            turns += 1;
            if entry.owner == NONE {
                continue;
            }
            if let Some(record) = records.get_mut(entry.owner as usize) {
                record.aux = to_u32(aux.len());
                aux.push(entry);
            }
        }
        self.work.spare_aux = core::mem::replace(&mut self.aux, aux);
        self.waste.aux = 0;
        self.steps_of(turns);
    }

    /// The kept blocks of the live objects.
    fn compact_kept(&mut self) {
        self.compact_list(
            |doc| {
                (
                    &mut doc.aux,
                    &mut doc.kept,
                    &mut doc.work.spare_kept,
                    &mut doc.waste.kept,
                )
            },
            |aux| &mut aux.kept,
        );
    }

    /// The unknown fields of the live objects.
    fn compact_unknown(&mut self) {
        self.compact_list(
            |doc| {
                (
                    &mut doc.aux,
                    &mut doc.unknown,
                    &mut doc.work.spare_unknown,
                    &mut doc.waste.unknown,
                )
            },
            |aux| &mut aux.unknown,
        );
    }

    /// The comments of the live objects.
    fn compact_comments(&mut self) {
        self.compact_list(
            |doc| {
                (
                    &mut doc.aux,
                    &mut doc.comments,
                    &mut doc.work.spare_comments,
                    &mut doc.waste.comments,
                )
            },
            |aux| &mut aux.comments,
        );
    }

    /// A list of the live objects compacted into its spare (`parts`: the auxiliary records,
    /// the list, its spare and its waste), each record's range of it (`range`) moved; the old
    /// list kept as the next spare.
    fn compact_list<T: Copy>(
        &mut self,
        parts: impl FnOnce(&mut Self) -> (&mut Vec<ObjectAux>, &mut Vec<T>, &mut Vec<T>, &mut usize),
        range: fn(&mut ObjectAux) -> &mut (u32, u32),
    ) {
        let (aux, list, spare, waste) = parts(self);
        let mut fresh = core::mem::take(spare);
        let turns = compact_ranges(aux, list, &mut fresh, range);
        *spare = core::mem::replace(list, fresh);
        *waste = 0;
        self.steps_of(turns);
    }

    /// The keys and tables held by syntax of the live objects, walked by their auxiliary
    /// records.
    fn compact_syntax(&mut self) {
        let mut syntax = core::mem::take(&mut self.work.spare_syntax);
        syntax.clear();
        let Self {
            records,
            aux,
            syntax: old,
            ..
        } = self;
        let mut turns = 0;
        for entry in aux.iter_mut() {
            turns += 1;
            if entry.owner == NONE {
                continue;
            }
            let id = records.get(entry.owner as usize).map(|record| record.id);
            if let (Some(id), Some(object)) =
                (id, old.objects().get(entry.syntax as usize).copied())
            {
                entry.syntax = copy_object(old, &object, id, &[], &mut syntax);
            }
        }
        self.work.spare_syntax = core::mem::replace(&mut self.syntax, syntax);
        self.waste.syntax = 0;
        self.waste.syntax_text = 0;
        self.steps_of(turns);
    }

    /// Counts `count` steps of a walk — one per turn of its loops — for the tests.
    pub(crate) fn steps_of(&self, count: usize) {
        for _ in 0..count {
            self.step();
        }
    }

    /// The bytes the texts take once each object has its own, as a save writes them: more than now
    /// when copies share theirs with their source.
    pub(crate) fn texts_apart(&self) -> usize {
        let mut bytes = 0_usize;
        let mut add = |len: usize| bytes = bytes.saturating_add(len);
        for record in self.records.iter().filter(|record| record.has(flag::LIVE)) {
            add(record.name.len as usize);
            add(record.order.len as usize);
        }
        for aux in self.aux.iter().filter(|aux| aux.owner != NONE) {
            add(aux.source_key.map_or(0, |key| key.len as usize));
            add(texts_of(slice(&self.kept, aux.kept)));
            add(texts_of(slice(&self.unknown, aux.unknown)));
            add(texts_of(slice(&self.comments, aux.comments)));
        }
        for loose in &self.loose {
            add(texts_of(core::slice::from_ref(&loose.block)));
        }
        for comment in &self.tail {
            add(comment.text.len as usize);
        }
        bytes
    }

    /// The texts of the live objects, of the blocks kept outside any object and of the end of
    /// the file, each once: the texts only get shorter.
    pub(crate) fn compact_texts(&mut self) {
        let mut to = core::mem::take(&mut self.work.spare_texts);
        to.clear();
        let mut placed = core::mem::take(&mut self.work.placed_texts);
        empty_map(&mut placed);
        let Self {
            records,
            aux,
            kept,
            unknown,
            comments,
            texts: old,
            loose,
            tail,
            ..
        } = self;
        let mut texts = TextMove {
            from: old,
            to,
            shared: &self.waste.holders,
            placed,
        };
        let none_shared = texts.shared.is_empty();
        let mut turns = 0;
        for record in records.iter_mut() {
            turns += 1;
            if record.has(flag::LIVE) {
                record.name = texts.text(record.name);
                record.order = texts.text(record.order);
                if none_shared {
                    record.flags &= !flag::SHARED;
                }
            }
        }
        for entry in aux.iter_mut() {
            turns += 1;
            if entry.owner == NONE {
                continue;
            }
            let ObjectAux {
                kept: kept_range,
                unknown: unknown_range,
                comments: comments_range,
                ..
            } = *entry;
            entry.source_key = entry.source_key.map(|key| texts.text(key));
            for block in slice_mut(kept, kept_range) {
                turns += 1;
                *block = block.with_texts(|range| texts.text(range));
            }
            for field in slice_mut(unknown, unknown_range) {
                turns += 1;
                *field = field.with_texts(|range| texts.text(range));
            }
            for comment in slice_mut(comments, comments_range) {
                turns += 1;
                *comment = comment.with_texts(|range| texts.text(range));
            }
        }
        for loose in loose.iter_mut() {
            turns += 1;
            loose.block = loose.block.with_texts(|range| texts.text(range));
        }
        for comment in tail.iter_mut() {
            turns += 1;
            comment.text = texts.text(comment.text);
        }
        let TextMove { to, placed, .. } = texts;
        self.work.spare_texts = core::mem::replace(&mut self.texts, to);
        self.waste.texts = 0;
        self.waste.share_again(&placed);
        self.work.placed_texts = placed;
        // The holders of the keys of source of the objects removed go: the next search reads the
        // keys again.
        self.source_keys = OnceLock::new();
        self.steps_of(turns);
    }

    /// Numbers again the identities the values refer to, keeping only those a value holds.
    fn compact_references(&mut self) {
        let Self {
            columns,
            references,
            work,
            ..
        } = self;
        let mut fresh = core::mem::take(&mut work.spare_references);
        fresh.clear();
        let mut turns = 0;
        for column in columns.iter_mut() {
            turns += 1;
            let Some(column) = column else {
                continue;
            };
            if !column.holds_references {
                continue;
            }
            for row in 0..column.values.len() {
                turns += 1;
                if let Some(value) = column.values.row_mut(row) {
                    references.renumber(value, true, &mut fresh);
                }
            }
        }
        work.spare_references = core::mem::replace(references, fresh);
        self.steps_of(turns);
    }
}
