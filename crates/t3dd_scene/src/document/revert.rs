//! Coming back to the content of a file (`scene.changes.clear`; scene amendment 20 points 5
//! and 6 (a), amendment 29 point 26): the document and the file are compared **record by
//! record**, on what the writer writes of each — never on a semantic difference, which leaves
//! comments, kept blocks, unknown fields and order keys out. Objects are paired by their
//! identity, as keyed children are, so a moved object is one record, not a removal and an
//! addition. What differs is replaced whole by what the file holds: an object of the document
//! the file lacks goes, an object that differs or that the document lacks comes from the file
//! with everything under it, the header and the blocks outside any object are taken whole.
//! The document then writes what the file writes, by construction.

use core::fmt;

use t3dd_base::StableId;
use t3dd_ecs::FrozenTypes;

use crate::document::compact::{WithTexts, moved, texts_of};
use crate::document::error::DocumentError;
use crate::document::head_edit::same_tables;
use crate::document::removed::Removed;
use crate::document::store::{Document, LooseBlock, ObjectSlot, TailComment, flag};
use crate::document::write::DocumentWriter;
use crate::format::syntax::SourceTree;

/// What differs between a document and a file of it, record by record (`Document::revert_diff`).
/// Its buffers, and its writer, keep their capacity from one comparison to the next.
#[derive(Default)]
pub struct RevertDiff {
    head: bool,
    loose: bool,
    /// The objects of the document that go: the top of each subtree the file lacks, then each
    /// object the file holds under one of `changed`, wherever the document holds it.
    going: Vec<StableId>,
    /// The objects of the file that differ in the document or that it lacks, parents first;
    /// nothing under one of them (it comes whole).
    changed: Vec<StableId>,
    /// What the writer writes of each.
    ours: SourceTree,
    theirs: SourceTree,
    /// The objects of the file left to walk.
    stack: Vec<ObjectSlot>,
    /// The records of a subtree of the file.
    subtree: Vec<u32>,
    /// What writes `ours` and `theirs`.
    writer: DocumentWriter,
}

impl fmt::Debug for RevertDiff {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("RevertDiff")
            .field("head", &self.head)
            .field("loose", &self.loose)
            .field("going", &self.going)
            .field("changed", &self.changed)
            .finish_non_exhaustive()
    }
}

impl RevertDiff {
    /// Whether the headers differ.
    pub fn head(&self) -> bool {
        self.head
    }

    /// Whether the blocks outside any object, or the comments that end the file, differ.
    pub fn loose(&self) -> bool {
        self.loose
    }

    /// The objects of the document that go, an object under another one listed included
    /// (it is gone once its ancestor is).
    pub fn going(&self) -> &[StableId] {
        &self.going
    }

    /// The objects of the file that differ in the document or that it lacks, parents first.
    pub fn changed(&self) -> &[StableId] {
        &self.changed
    }
}

/// The blocks outside any object and the comments that end a file, as they were: given back
/// by `Document::restore_loose`. The step of an undo owns it.
#[derive(Debug, Default)]
pub struct LooseReplaced {
    texts: String,
    loose: Vec<LooseBlock>,
    tail: Vec<TailComment>,
}

impl LooseReplaced {
    /// The bytes it holds beyond its own size.
    pub fn bytes(&self) -> usize {
        self.texts.capacity()
            + self.loose.capacity() * size_of::<LooseBlock>()
            + self.tail.capacity() * size_of::<TailComment>()
    }
}

impl Document {
    /// Compares the document with `file`, record by record, into `diff` (emptied first).
    ///
    /// # Errors
    ///
    /// An identity held twice by the document or by the file (`ReadOnly`: such objects do not
    /// change); a value the writer cannot write (`Unwritable`).
    pub fn revert_diff(&self, file: &Document, diff: &mut RevertDiff) -> Result<(), DocumentError> {
        if self.len() != self.index.len() || file.len() != file.index.len() {
            return Err(DocumentError::ReadOnly);
        }
        diff.going.clear();
        diff.changed.clear();
        diff.stack.clear();
        diff.writer
            .write_objects(self, &mut diff.ours)
            .map_err(|_| DocumentError::Unwritable)?;
        diff.writer
            .write_objects(file, &mut diff.theirs)
            .map_err(|_| DocumentError::Unwritable)?;
        diff.head = !self.same_head(file);
        diff.loose = !self.same_loose(file);
        // The comments that end the file are held by the header or by the objects: what is taken
        // of the file takes both, or one would be there twice.
        if (diff.head || diff.loose) && !self.holds_end_of(file) {
            (diff.head, diff.loose) = (true, true);
        }
        // The objects the file lacks, the top of each subtree.
        for record in &self.records {
            if !record.has(flag::LIVE) || file.index.contains_key(&record.id) {
                continue;
            }
            let parent_kept = self
                .records
                .get(record.parent as usize)
                .is_none_or(|parent| file.index.contains_key(&parent.id));
            if parent_kept {
                diff.going.push(record.id);
            }
        }
        // The objects of the file, parents first; under one that differs, nothing more.
        let RevertDiff {
            ours,
            theirs,
            stack,
            changed,
            going,
            subtree,
            ..
        } = diff;
        stack.extend(file.children(None));
        stack.reverse();
        while let Some(slot) = stack.pop() {
            let Some(id) = file.id(slot) else {
                continue;
            };
            let same = match (ours.object(id), theirs.object(id)) {
                (Some(our), Some(their)) => {
                    same_tables(ours, ours.tables(our), theirs, theirs.tables(their))
                }
                _ => false,
            };
            if same {
                let start = stack.len();
                stack.extend(file.children(Some(slot)));
                if let Some(added) = stack.get_mut(start..) {
                    added.reverse();
                }
            } else {
                changed.push(id);
            }
        }
        // What the file brings under an object that differs leaves the document first,
        // wherever it lies there: an identity is held once.
        for &id in changed.iter() {
            let Some(&at) = file.index.get(&id) else {
                continue;
            };
            subtree.clear();
            file.collect_subtree(at, subtree);
            for &under in subtree.iter() {
                if let Some(record) = file.records.get(under as usize)
                    && self.index.contains_key(&record.id)
                {
                    going.push(record.id);
                }
            }
        }
        Ok(())
    }

    /// Moves the object `id` of `file`, with everything under it, into the document: under
    /// its parent of the file, right after the last sibling whose order key (then identity)
    /// sorts before its own. `removed` is the buffer it passes through.
    ///
    /// # Errors
    ///
    /// The object is not in the file, or its parent not in the document: nothing changed. A
    /// refusal of the removal from the file changes neither; a refusal of the giving back
    /// leaves the document as it was and the subtree, taken out of the file, in `removed`:
    /// the file is spent.
    pub fn take_subtree_of(
        &mut self,
        file: &mut Document,
        id: StableId,
        types: &FrozenTypes,
        removed: &mut Removed,
    ) -> Result<(), DocumentError> {
        let slot = file.find(id).ok_or(DocumentError::Stale)?;
        let parent = file.parent(slot).and_then(|parent| file.id(parent));
        let parent = parent
            .map(|parent| self.find(parent).ok_or(DocumentError::Stale))
            .transpose()?;
        // The sibling right before it, by the keys of order.
        let key = (file.order(slot).unwrap_or_default(), id);
        let after = self.children(parent).take_while(|&sibling| {
            (
                self.order(sibling).unwrap_or_default(),
                self.id(sibling).unwrap_or(id),
            ) < key
        });
        let after = after.last();
        file.remove_subtree(slot, types, removed)?;
        self.restore_subtree(removed, after, types)?;
        Ok(())
    }

    /// Whether the blocks outside any object and the comments that end the file are those of
    /// `file`: held alike, or else written alike — the objects the blocks follow may have
    /// changed place since the reading.
    fn same_loose(&self, file: &Document) -> bool {
        self.holds_loose_of(file) || self.outside_as_written() == file.outside_as_written()
    }

    /// Whether these blocks and comments are held as `file` holds them: what `same_loose` asks
    /// first, with nothing copied.
    fn holds_loose_of(&self, file: &Document) -> bool {
        self.loose.len() == file.loose.len()
            && self.loose.iter().zip(&file.loose).all(|(ours, theirs)| {
                (ours.after, ours.twin, ours.past, ours.shard)
                    == (theirs.after, theirs.twin, theirs.past, theirs.shard)
                    && ours.block.reason == theirs.block.reason
                    && ours.block.version == theirs.block.version
                    && self.text(ours.block.type_name) == file.text(theirs.block.type_name)
                    && self.text(ours.block.text) == file.text(theirs.block.text)
            })
            && self.holds_end_of(file)
    }

    /// Whether the comments that end the file are held as `file` holds them.
    fn holds_end_of(&self, file: &Document) -> bool {
        self.head.tail_comments().eq(file.head.tail_comments())
            && self.tail.len() == file.tail.len()
            && self.tail.iter().zip(&file.tail).all(|(ours, theirs)| {
                ours.shard == theirs.shard && self.text(ours.text) == file.text(theirs.text)
            })
    }

    /// Gives the document the blocks outside any object and the comments that end the file of
    /// `file`; those it had go into `previous`.
    ///
    /// # Errors
    ///
    /// `TextsFull` when the texts of the document have no room for them: nothing changed.
    pub fn take_loose_of(
        &mut self,
        file: &Document,
        previous: &mut LooseReplaced,
    ) -> Result<(), DocumentError> {
        self.loose_from((&file.texts, &file.loose, &file.tail), previous)
    }

    /// Gives the document the blocks outside any object and the comments that end the file
    /// `from` holds; those it had go into `previous`.
    ///
    /// # Errors
    ///
    /// `TextsFull` when the texts of the document have no room for them: nothing changed.
    pub fn restore_loose(
        &mut self,
        from: &LooseReplaced,
        previous: &mut LooseReplaced,
    ) -> Result<(), DocumentError> {
        self.loose_from((&from.texts, &from.loose, &from.tail), previous)
    }

    /// Puts the blocks and comments `(texts, loose, tail)` in place of those of the document,
    /// which go into `previous`. Refused (`TextsFull`) before any change when their texts do
    /// not hold in those of the document.
    fn loose_from(
        &mut self,
        (texts, loose, tail): (&str, &[LooseBlock], &[TailComment]),
        previous: &mut LooseReplaced,
    ) -> Result<(), DocumentError> {
        let blocks: usize = loose
            .iter()
            .map(|block| texts_of(core::slice::from_ref(&block.block)))
            .sum();
        let comments: usize = tail.iter().map(|comment| comment.text.len as usize).sum();
        self.texts_fit(blocks.saturating_add(comments))?;
        previous.texts.clear();
        previous.loose.clear();
        previous.tail.clear();
        let Self {
            texts: ours,
            loose: our_loose,
            tail: our_tail,
            ..
        } = self;
        copy_loose(
            (ours.as_str(), our_loose.as_slice(), our_tail.as_slice()),
            (&mut previous.texts, &mut previous.loose, &mut previous.tail),
        );
        our_loose.clear();
        our_tail.clear();
        copy_loose((texts, loose, tail), (ours, our_loose, our_tail));
        // Their old texts, copied out whole, are dead room of the document.
        self.waste.texts += previous.texts.len();
        self.compact_if_wasteful();
        Ok(())
    }
}

/// Appends the blocks `loose` and the comments `tail`, their texts in `texts`, to `to_loose`
/// and `to_tail`, their texts copied to the end of `to_texts`.
fn copy_loose(
    (texts, loose, tail): (&str, &[LooseBlock], &[TailComment]),
    (to_texts, to_loose, to_tail): (&mut String, &mut Vec<LooseBlock>, &mut Vec<TailComment>),
) {
    for block in loose {
        to_loose.push(LooseBlock {
            block: block
                .block
                .with_texts(|range| moved(texts, range, to_texts)),
            ..*block
        });
    }
    for comment in tail {
        to_tail.push(TailComment {
            text: moved(texts, comment.text, to_texts),
            ..*comment
        });
    }
}
