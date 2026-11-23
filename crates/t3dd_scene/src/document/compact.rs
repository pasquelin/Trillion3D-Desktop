//! The compaction of the buffers of a document (docs/design/scene.md §6, amendment 11 point
//! 3): a change never writes a text, a list of components or a kept block in place — it
//! appends — so the room of what it replaced is dead. The buffers are built again from the
//! live objects as soon as the dead room passes the live room (the rule of a growing array,
//! the other way round), and before each saving: the memory follows the size of the document,
//! not the count of its edits. Texts are shared between a copy and its source, so the buffers
//! are rebuilt, never rewritten in place; the old ones are kept for the next compaction.

use crate::document::Document;
use crate::document::store::{
    CommentEntry, KeptEntry, LooseBlock, NO, NONE, ObjectAux, TextRange, UNKNOWN, UnknownEntry,
    Waste, YES, flag,
};
use crate::document::syntax_copy::copy_object;
use crate::document::walk::{holds_entities, map_handles};
use crate::format::syntax::value::to_u32;

/// Copies the text `range` of `from` to the end of `to`; its range there.
fn moved(from: &str, range: TextRange, to: &mut String) -> TextRange {
    let start = range.start as usize;
    let text = from
        .get(start..start + range.len as usize)
        .unwrap_or_default();
    let at = to_u32(to.len());
    to.push_str(text);
    TextRange {
        start: at,
        len: range.len,
    }
}

impl Document {
    /// Builds the buffers again from the live objects when their dead room passes their live
    /// room: called after each change.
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
        let over = |dead: usize, length: usize| dead > 0 && dead * 2 > length;
        if over(texts, self.texts.len())
            || over(links, self.links.len())
            || over(aux, self.aux.len())
            || over(kept, self.kept.len())
            || over(unknown, self.unknown.len())
            || over(comments, self.comments.len())
            || over(syntax, self.syntax.objects().len())
        {
            self.compact();
        }
    }

    /// Builds the buffers of the document again from its live objects: texts, components,
    /// auxiliary records, kept blocks, unknown fields, comments, keys held by syntax, and the
    /// identities the values refer to. The saving calls it before taking its snapshot. A
    /// reference given by `reference_to` is valid until the next change of the document.
    pub fn compact(&mut self) {
        let work = &mut self.work;
        let mut texts = core::mem::take(&mut work.spare_texts);
        let mut links = core::mem::take(&mut work.spare_links);
        let mut aux = core::mem::take(&mut work.spare_aux);
        let mut kept = core::mem::take(&mut work.spare_kept);
        let mut unknown = core::mem::take(&mut work.spare_unknown);
        let mut comments = core::mem::take(&mut work.spare_comments);
        let mut syntax = core::mem::take(&mut work.spare_syntax);
        texts.clear();
        links.clear();
        aux.clear();
        kept.clear();
        unknown.clear();
        comments.clear();
        syntax.clear();
        for at in 0..self.records.len() {
            let Some(mut record) = self.records.get(at).copied() else {
                continue;
            };
            if !record.has(flag::LIVE) {
                continue;
            }
            record.name = moved(&self.texts, record.name, &mut texts);
            record.order = moved(&self.texts, record.order, &mut texts);
            let start = to_u32(links.len());
            links.extend_from_slice(self.links_of(&record));
            record.links = (start, to_u32(links.len()));
            if let Some(old) = self.aux.get(record.aux as usize).copied() {
                let mut new = ObjectAux {
                    source_key: old
                        .source_key
                        .map(|key| moved(&self.texts, key, &mut texts)),
                    ..old
                };
                let first = to_u32(kept.len());
                for entry in self
                    .kept
                    .get(old.kept.0 as usize..old.kept.1 as usize)
                    .unwrap_or_default()
                {
                    kept.push(KeptEntry {
                        type_name: moved(&self.texts, entry.type_name, &mut texts),
                        text: moved(&self.texts, entry.text, &mut texts),
                        ..*entry
                    });
                }
                new.kept = (first, to_u32(kept.len()));
                let first = to_u32(unknown.len());
                for entry in self
                    .unknown
                    .get(old.unknown.0 as usize..old.unknown.1 as usize)
                    .unwrap_or_default()
                {
                    unknown.push(UnknownEntry {
                        name: moved(&self.texts, entry.name, &mut texts),
                        text: moved(&self.texts, entry.text, &mut texts),
                        ..*entry
                    });
                }
                new.unknown = (first, to_u32(unknown.len()));
                let first = to_u32(comments.len());
                for entry in self
                    .comments
                    .get(old.comments.0 as usize..old.comments.1 as usize)
                    .unwrap_or_default()
                {
                    comments.push(CommentEntry {
                        field: entry
                            .field
                            .map(|field| moved(&self.texts, field, &mut texts)),
                        text: moved(&self.texts, entry.text, &mut texts),
                        ..*entry
                    });
                }
                new.comments = (first, to_u32(comments.len()));
                new.syntax = match self.syntax.objects().get(old.syntax as usize).copied() {
                    Some(object) => copy_object(&self.syntax, &object, record.id, &[], &mut syntax),
                    None => NONE,
                };
                record.aux = to_u32(aux.len());
                aux.push(new);
            }
            if let Some(slot) = self.records.get_mut(at) {
                *slot = record;
            }
        }
        for loose in &mut self.loose {
            *loose = LooseBlock {
                block: KeptEntry {
                    type_name: moved(&self.texts, loose.block.type_name, &mut texts),
                    text: moved(&self.texts, loose.block.text, &mut texts),
                    ..loose.block
                },
                ..*loose
            };
        }
        for comment in &mut self.tail {
            *comment = moved(&self.texts, *comment, &mut texts);
        }
        let work = &mut self.work;
        work.spare_texts = core::mem::replace(&mut self.texts, texts);
        work.spare_links = core::mem::replace(&mut self.links, links);
        work.spare_aux = core::mem::replace(&mut self.aux, aux);
        work.spare_kept = core::mem::replace(&mut self.kept, kept);
        work.spare_unknown = core::mem::replace(&mut self.unknown, unknown);
        work.spare_comments = core::mem::replace(&mut self.comments, comments);
        work.spare_syntax = core::mem::replace(&mut self.syntax, syntax);
        self.compact_references();
        self.waste = Waste::default();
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
            if work.holds.len() <= index {
                work.holds.resize(index + 1, UNKNOWN);
            }
            let holds = work.holds.get_mut(index);
            let known = holds.as_ref().map_or(UNKNOWN, |mark| **mark);
            let yes = match known {
                UNKNOWN => {
                    let yes = holds_entities(column.values.desc(), &mut work.seen);
                    if let Some(mark) = holds {
                        *mark = if yes { YES } else { NO };
                    }
                    yes
                }
                mark => mark == YES,
            };
            if !yes {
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
