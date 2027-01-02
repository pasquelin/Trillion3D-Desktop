//! A document taken into another (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md
//! §3.12, step 4): the objects of one slice of a file, read apart into a document of their own,
//! put after those already read. The values are moved, never copied; what the objects hold by
//! range — texts, kept blocks, unknown fields, comments — moves with its ranges shifted; the
//! references take the numbers the reading in one piece would give them. The document is then
//! the same, byte for byte, as if the slice had been read after the ones before it.

use t3dd_ecs::{EcsError, FrozenTypes};

use crate::document::read::DocumentReading;
use crate::document::store::{
    Column, CommentEntry, Document, KeptEntry, Link, NONE, ObjectRecord, TextRange, UnknownEntry,
    range_after,
};
use crate::document::syntax_copy::copy_object;
use crate::format::SceneError;
use crate::format::syntax::value::to_u32;

/// `range`, in a buffer put after `base` bytes of another.
fn text_after(base: u32, range: TextRange) -> TextRange {
    TextRange {
        start: base.saturating_add(range.start),
        len: range.len,
    }
}

/// `range` of a list put after `base` entries of another.
fn entries_after(base: u32, (first, end): (u32, u32)) -> (u32, u32) {
    (base.saturating_add(first), base.saturating_add(end))
}

impl Document {
    /// Whether the document, one slice of a file read apart in `reading`, holds nothing that
    /// depends on the slices before it or ends its file: no block outside its objects, no table
    /// nor comment after them, no identity twice, no value to keep once every reference is
    /// known. Such a slice is taken by `absorb`; another is read again in its place.
    pub(crate) fn stands_alone(&self, reading: &DocumentReading) -> bool {
        self.loose.is_empty()
            && self.tail.is_empty()
            && self.head.trailer_tables().is_empty()
            && self.head.tail_comments().next().is_none()
            && reading.stands_alone()
    }

    /// Takes the objects of `slice`, a slice that stands alone (`stands_alone`) read in
    /// `slice_reading`, after those of the document, read so far in `reading`. `false`, nothing
    /// changed, when an identity of the slice is in the document already: the slice is then read
    /// again in its place, which says it. What the slice held is moved: it is to be dropped.
    ///
    /// # Errors
    ///
    /// Texts, rows or records past their 32 bits (`FileTooLarge`): the reading stops.
    pub(crate) fn absorb(
        &mut self,
        (slice, slice_reading): (&mut Self, &mut DocumentReading),
        reading: &mut DocumentReading,
        types: &FrozenTypes,
    ) -> Result<bool, SceneError> {
        if slice
            .records
            .iter()
            .any(|record| self.index.contains_key(&record.id))
        {
            return Ok(false);
        }
        let first = to_u32(self.records.len());
        let end = self.records.len().saturating_add(slice.records.len());
        if to_u32(end) == NONE || range_after(self.texts.len(), slice.texts.len()).is_none() {
            return Err(SceneError::FileTooLarge);
        }
        let texts = to_u32(self.texts.len());
        self.texts.push_str(&slice.texts);
        self.absorb_links(slice, first, types)
            .map_err(|_| SceneError::FileTooLarge)?;
        self.absorb_rare(slice, first, texts);
        // The records last: the counts the ranges shift by are those before the slice.
        let (links, aux) = (
            to_u32(self.links.len() - slice.links.len()),
            to_u32(self.aux.len() - slice.aux.len()),
        );
        self.records.reserve(slice.records.len());
        self.index.reserve(slice.records.len());
        for (at, record) in (first..).zip(&slice.records) {
            self.index.insert(record.id, at);
            self.records.push(ObjectRecord {
                name: text_after(texts, record.name),
                order: text_after(texts, record.order),
                links: entries_after(links, record.links),
                aux: if record.aux == NONE {
                    NONE
                } else {
                    aux.saturating_add(record.aux)
                },
                ..*record
            });
        }
        reading.absorb(slice_reading);
        Ok(true)
    }

    /// Moves the values of `slice` after those of the document, and links them to its objects,
    /// the first of them at the record `first`.
    fn absorb_links(
        &mut self,
        slice: &mut Self,
        first: u32,
        types: &FrozenTypes,
    ) -> Result<(), EcsError> {
        // In the order of their first use in the slice: the numbers of a reading in one piece.
        for &id in &slice.references.ids {
            self.references.handle_of_id(id);
        }
        let mut rows = core::mem::take(&mut self.references);
        let mut bases = vec![0_u32; slice.columns.len()];
        let mut moved = Ok(());
        for key in types.keys() {
            let at = usize::from(key.raw());
            let (Some(Some(from)), Some(base)) = (slice.columns.get_mut(at), bases.get_mut(at))
            else {
                continue;
            };
            moved = self.column_mut(types, key).and_then(|to| {
                *base = to.values.len();
                append_column(from, to, first)?;
                if to.holds_references {
                    for row in *base..to.values.len() {
                        if let Some(value) = to.values.row_mut(row) {
                            slice.references.renumber(value, true, &mut rows);
                        }
                    }
                }
                Ok(())
            });
            if moved.is_err() {
                break;
            }
        }
        self.references = rows;
        moved?;
        self.links.extend(slice.links.iter().map(|link| {
            Link {
                key: link.key,
                row: bases
                    .get(usize::from(link.key.raw()))
                    .map_or(link.row, |base| base.saturating_add(link.row)),
            }
        }));
        Ok(())
    }

    /// Takes what few objects of `slice` have: their keys and tables by syntax, their kept
    /// blocks, unknown fields and comments, their key of source, the text of their blocks
    /// migrated; its texts lie after `texts` bytes of the document.
    fn absorb_rare(&mut self, slice: &Self, first: u32, texts: u32) {
        let (kept, unknown, comments) = (
            to_u32(self.kept.len()),
            to_u32(self.unknown.len()),
            to_u32(self.comments.len()),
        );
        self.kept.extend(slice.kept.iter().map(|entry| KeptEntry {
            type_name: text_after(texts, entry.type_name),
            text: text_after(texts, entry.text),
            ..*entry
        }));
        self.unknown
            .extend(slice.unknown.iter().map(|entry| UnknownEntry {
                name: text_after(texts, entry.name),
                text: text_after(texts, entry.text),
                ..*entry
            }));
        self.comments
            .extend(slice.comments.iter().map(|entry| CommentEntry {
                field: entry.field.map(|field| text_after(texts, field)),
                text: text_after(texts, entry.text),
                ..*entry
            }));
        for aux in &slice.aux {
            let mut taken = *aux;
            taken.owner = first.saturating_add(aux.owner);
            taken.kept = entries_after(kept, aux.kept);
            taken.unknown = entries_after(unknown, aux.unknown);
            taken.comments = entries_after(comments, aux.comments);
            taken.source_key = aux.source_key.map(|key| text_after(texts, key));
            if let Some(object) = slice.syntax.objects().get(aux.syntax as usize)
                && let Some(record) = slice.records.get(aux.owner as usize)
            {
                taken.syntax = copy_object(&slice.syntax, object, record.id, &[], &mut self.syntax);
            }
            self.aux.push(taken);
        }
        self.misplaced.extend(slice.misplaced.iter().copied());
        self.origins.absorb(&slice.origins, first);
    }
}

/// Moves every row of `from` after those of `to`, the column of the same type of the document
/// whose objects `from` belongs to start at the record `first`.
fn append_column(from: &mut Column, to: &mut Column, first: u32) -> Result<(), EcsError> {
    from.values.append_to(&mut *to.values)?;
    to.owners
        .extend(from.owners.iter().map(|owner| first.saturating_add(*owner)));
    Ok(())
}
