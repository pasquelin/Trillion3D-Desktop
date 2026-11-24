//! The compaction of the buffers of a document (docs/design/scene.md §6, amendment 11 point
//! 3, amendment 13 point 7): a change never writes a text, a list of components or a kept
//! block in place — it appends — so the room of what it replaced is dead. Each buffer is built
//! again from the live objects as soon as its own dead room passes its live room (the rule of
//! a growing array, the other way round), the others left as they are; and all of them before
//! each saving. The memory follows the size of the document, not the count of its edits.
//! Texts are shared between a copy and its source, so a buffer is rebuilt, never rewritten in
//! place; the old one is kept for the next compaction.

use crate::document::Document;
use crate::document::store::{ObjectAux, TextRange, Waste, flag, slice, text_in};
use crate::document::syntax_copy::copy_object;
use crate::document::walk::map_handles;
use crate::format::syntax::value::to_u32;

/// How much the dead room of a buffer must outweigh: compacted when the dead room times this
/// factor passes the whole length, that is, when the dead room passes the live room. A format
/// constant of the design (§9), not a setting: below 2 the buffers would be rebuilt while most
/// of them is alive.
pub(crate) const COMPACT_DEAD_FACTOR: usize = 2;

/// Copies the text `range` of `from` to the end of `to`; its range there.
fn moved(from: &str, range: TextRange, to: &mut String) -> TextRange {
    let at = to_u32(to.len());
    to.push_str(text_in(from, range));
    TextRange {
        start: at,
        len: range.len,
    }
}

/// Appends to `to` the entries of `range` of `from`; the range they take there.
fn moved_entries<T: Copy>(from: &[T], range: (u32, u32), to: &mut Vec<T>) -> (u32, u32) {
    let first = to_u32(to.len());
    to.extend_from_slice(slice(from, range));
    (first, to_u32(to.len()))
}

/// Whether `dead` of `length` is enough to compact.
fn over(dead: usize, length: usize) -> bool {
    dead > 0 && dead.saturating_mul(COMPACT_DEAD_FACTOR) > length
}

impl Document {
    /// Builds again each buffer whose dead room passes its live room: called after each
    /// change. A buffer mostly alive is not touched.
    pub(crate) fn compact_if_wasteful(&mut self) {
        let Waste {
            texts,
            links,
            aux,
            kept,
            unknown,
            comments,
            syntax,
        } = self.waste;
        if over(links, self.links.len()) {
            self.compact_links();
        }
        if over(aux, self.aux.len()) {
            self.compact_aux();
        }
        if over(kept, self.kept.len()) {
            self.compact_kept();
        }
        if over(unknown, self.unknown.len()) {
            self.compact_unknown();
        }
        if over(comments, self.comments.len()) {
            self.compact_comments();
        }
        if over(syntax, self.syntax.objects().len()) {
            self.compact_syntax();
        }
        if over(texts, self.texts.len()) {
            self.compact_texts();
        }
    }

    /// Builds every buffer of the document again from its live objects: texts, components,
    /// auxiliary records, kept blocks, unknown fields, comments, keys held by syntax, and the
    /// identities the values refer to. The saving calls it before taking its snapshot. A
    /// reference given by `reference_to` is valid until the next change of the document.
    pub fn compact(&mut self) {
        self.compact_links();
        self.compact_aux();
        self.compact_kept();
        self.compact_unknown();
        self.compact_comments();
        self.compact_syntax();
        self.compact_texts();
        self.waste = Waste::default();
    }

    /// The components of the live objects, each range of them again; and the identities the
    /// values refer to, which a value taken away may have left unused.
    fn compact_links(&mut self) {
        let mut links = core::mem::take(&mut self.work.spare_links);
        links.clear();
        let Self {
            records,
            links: old,
            ..
        } = self;
        for record in records.iter_mut().filter(|record| record.has(flag::LIVE)) {
            record.links = moved_entries(old, record.links, &mut links);
        }
        self.work.spare_links = core::mem::replace(&mut self.links, links);
        self.waste.links = 0;
        self.compact_references();
    }

    /// The auxiliary records of the live objects.
    fn compact_aux(&mut self) {
        let mut aux = core::mem::take(&mut self.work.spare_aux);
        aux.clear();
        let Self {
            records, aux: old, ..
        } = self;
        for record in records.iter_mut().filter(|record| record.has(flag::LIVE)) {
            if let Some(&entry) = old.get(record.aux as usize) {
                record.aux = to_u32(aux.len());
                aux.push(entry);
            }
        }
        self.work.spare_aux = core::mem::replace(&mut self.aux, aux);
        self.waste.aux = 0;
    }

    /// The kept blocks of the live objects.
    fn compact_kept(&mut self) {
        let mut kept = core::mem::take(&mut self.work.spare_kept);
        kept.clear();
        let Self {
            records,
            aux,
            kept: old,
            ..
        } = self;
        for record in records.iter().filter(|record| record.has(flag::LIVE)) {
            if let Some(entry) = aux.get_mut(record.aux as usize) {
                entry.kept = moved_entries(old, entry.kept, &mut kept);
            }
        }
        self.work.spare_kept = core::mem::replace(&mut self.kept, kept);
        self.waste.kept = 0;
    }

    /// The unknown fields of the live objects.
    fn compact_unknown(&mut self) {
        let mut unknown = core::mem::take(&mut self.work.spare_unknown);
        unknown.clear();
        let Self {
            records,
            aux,
            unknown: old,
            ..
        } = self;
        for record in records.iter().filter(|record| record.has(flag::LIVE)) {
            if let Some(entry) = aux.get_mut(record.aux as usize) {
                entry.unknown = moved_entries(old, entry.unknown, &mut unknown);
            }
        }
        self.work.spare_unknown = core::mem::replace(&mut self.unknown, unknown);
        self.waste.unknown = 0;
    }

    /// The comments of the live objects.
    fn compact_comments(&mut self) {
        let mut comments = core::mem::take(&mut self.work.spare_comments);
        comments.clear();
        let Self {
            records,
            aux,
            comments: old,
            ..
        } = self;
        for record in records.iter().filter(|record| record.has(flag::LIVE)) {
            if let Some(entry) = aux.get_mut(record.aux as usize) {
                entry.comments = moved_entries(old, entry.comments, &mut comments);
            }
        }
        self.work.spare_comments = core::mem::replace(&mut self.comments, comments);
        self.waste.comments = 0;
    }

    /// The keys and tables held by syntax of the live objects.
    fn compact_syntax(&mut self) {
        let mut syntax = core::mem::take(&mut self.work.spare_syntax);
        syntax.clear();
        let Self {
            records,
            aux,
            syntax: old,
            ..
        } = self;
        for record in records.iter().filter(|record| record.has(flag::LIVE)) {
            if let Some(entry) = aux.get_mut(record.aux as usize)
                && let Some(object) = old.objects().get(entry.syntax as usize).copied()
            {
                entry.syntax = copy_object(old, &object, record.id, &[], &mut syntax);
            }
        }
        self.work.spare_syntax = core::mem::replace(&mut self.syntax, syntax);
        self.waste.syntax = 0;
    }

    /// The texts of the live objects, of the blocks kept outside any object and of the end of
    /// the file. Each object has its own texts again.
    fn compact_texts(&mut self) {
        let mut texts = core::mem::take(&mut self.work.spare_texts);
        texts.clear();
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
        for record in records.iter_mut().filter(|record| record.has(flag::LIVE)) {
            record.name = moved(old, record.name, &mut texts);
            record.order = moved(old, record.order, &mut texts);
            record.flags &= !flag::SHARED_TEXTS;
            let Some(entry) = aux.get_mut(record.aux as usize) else {
                continue;
            };
            let ObjectAux {
                kept: kept_range,
                unknown: unknown_range,
                comments: comments_range,
                ..
            } = *entry;
            entry.source_key = entry.source_key.map(|key| moved(old, key, &mut texts));
            for block in slice_mut(kept, kept_range) {
                block.type_name = moved(old, block.type_name, &mut texts);
                block.text = moved(old, block.text, &mut texts);
            }
            for field in slice_mut(unknown, unknown_range) {
                field.name = moved(old, field.name, &mut texts);
                field.text = moved(old, field.text, &mut texts);
            }
            for comment in slice_mut(comments, comments_range) {
                comment.field = comment.field.map(|field| moved(old, field, &mut texts));
                comment.text = moved(old, comment.text, &mut texts);
            }
        }
        for loose in loose.iter_mut() {
            loose.block.type_name = moved(old, loose.block.type_name, &mut texts);
            loose.block.text = moved(old, loose.block.text, &mut texts);
        }
        for comment in tail.iter_mut() {
            *comment = moved(old, *comment, &mut texts);
        }
        self.work.spare_texts = core::mem::replace(&mut self.texts, texts);
        self.waste.texts = 0;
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
        for (index, column) in columns.iter_mut().enumerate() {
            let Some(column) = column else {
                continue;
            };
            if !work.holds_entities(index, column.values.desc()) {
                continue;
            }
            for row in 0..column.values.len() {
                if let Some(value) = column.values.row_mut(row) {
                    // A reference set from a reference: never refused.
                    let _ = map_handles(value, &mut |handle| {
                        references
                            .id_of_handle(handle)
                            .map_or(handle, |id| fresh.handle_of_id(id))
                    });
                }
            }
        }
        work.spare_references = core::mem::replace(references, fresh);
    }
}

/// The entries of `range` of `list`, to write.
fn slice_mut<T>(list: &mut [T], (start, end): (u32, u32)) -> &mut [T] {
    list.get_mut(start as usize..end as usize)
        .unwrap_or_default()
}
