//! Writing, without making everything "changed" to the readers that follow
//! (docs/design/ecs.md §3.6): a row is marked only when it is really written, a tracked slice
//! marks only the rows whose value changed, a raw slice marks the whole run and is declared.

use core::ops::{Deref, DerefMut};

use atomic_refcell::AtomicRef;

use crate::query::same_bits::SameBits;
use crate::registry::decl::Component;
use crate::storage::ChunkMeta;

/// A row written through a query, one at a time: its row is marked only when it is taken to
/// write (`DerefMut`), once; `set_if_changed` compares before it writes, `set_toggle` flips its
/// switch. Reading through it marks nothing.
pub struct TrackedMut<'r, T> {
    pub(crate) value: &'r mut T,
    /// The marks and the switches of the chunk of the row: one reference, as for a type
    /// without a switch (docs/design/ecs.md amendment 27 point 22 (a)).
    pub(crate) marks: &'r mut ChunkMeta,
    pub(crate) row: usize,
    pub(crate) version: u64,
    pub(crate) marked: bool,
}

impl<T> TrackedMut<'_, T> {
    /// Marks the row, once.
    fn mark(&mut self) {
        mark_once(self.marks, self.row, self.version, &mut self.marked);
    }
}

/// Marks the row `row` of the chunk at `version`, once: `marked` says whether it is already.
fn mark_once(meta: &mut ChunkMeta, row: usize, version: u64, marked: &mut bool) {
    if !*marked {
        *marked = true;
        meta.marks_mut().mark(row, version);
    }
}

/// The flip of a switch (docs/design/ecs.md amendment 27 point 7), the one rule of every access
/// that sets one: the switch of the row `row` of the chunk set to `on`, the count of rows on
/// kept, and the row marked at `version`, once (`marked`), only when the bit changes; whether
/// it did.
pub(crate) fn set_row_switch(
    meta: &mut ChunkMeta,
    row: usize,
    on: bool,
    version: u64,
    marked: &mut bool,
) -> bool {
    // The fallback never happens: the row is an offset in its chunk, which a row of the
    // storage holds in fewer than 32 bits, so it always fits. The row stays a `usize` as the
    // query hands it, so that a switch costs no conversion where the row is made; and were it
    // ever too large, `u32::MAX` names no word of the switches: nothing is written.
    let offset = u32::try_from(row).unwrap_or(u32::MAX);
    let changed = meta.set_switch(offset, on);
    if changed {
        mark_once(meta, row, version, marked);
    }
    changed
}

impl<T: Component> TrackedMut<'_, T> {
    /// Sets the switch of the row (docs/design/ecs.md amendment 27 point 7): the row is marked
    /// as any write, once, only when the bit changes; returns whether it did. Refused when the
    /// code compiles for a type without a switch (`toggle`):
    ///
    /// ```compile_fail,E0080
    /// #[derive(Clone, Copy, Default, t3dd_reflect::Reflect, t3dd_ecs::Component)]
    /// #[reflect(name = "demo.plain")]
    /// struct Plain(u32);
    ///
    /// fn flip(row: &mut t3dd_ecs::query::TrackedMut<'_, Plain>) -> bool {
    ///     row.set_toggle(true)
    /// }
    /// let _ = flip as fn(&mut t3dd_ecs::query::TrackedMut<'_, Plain>) -> bool;
    /// ```
    pub fn set_toggle(&mut self, on: bool) -> bool {
        const {
            assert!(
                T::DECL.toggle,
                "`set_toggle` flips the switch of a row: the type is not `toggle`"
            );
        }
        set_row_switch(self.marks, self.row, on, self.version, &mut self.marked)
    }

    /// Whether the switch of the row is on; false for a type without one.
    pub fn toggle(&self) -> bool {
        u32::try_from(self.row).is_ok_and(|offset| self.marks.switch(offset))
    }
}

impl<T: SameBits> TrackedMut<'_, T> {
    /// Writes `value` when its bits differ from those of the value held (`SameBits`), and
    /// marks the row then; whether it wrote.
    pub fn set_if_changed(&mut self, value: T) -> bool {
        if self.value.same_bits(&value) {
            return false;
        }
        *self.value = value;
        self.mark();
        true
    }
}

impl<T> Deref for TrackedMut<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        self.value
    }
}

impl<T> DerefMut for TrackedMut<'_, T> {
    /// Marks the row (once), then lends it to write.
    fn deref_mut(&mut self) -> &mut T {
        self.mark();
        self.value
    }
}

/// A run of rows of one chunk written through a query: a tracked slice by default.
pub struct ChunkWrite<'r, T> {
    pub(crate) rows: &'r mut [T],
    /// The marks and the switches of the chunk.
    pub(crate) marks: &'r mut ChunkMeta,
    /// The first row of the run in its chunk.
    pub(crate) start: usize,
    /// Whether the run is the whole chunk.
    pub(crate) whole: bool,
    pub(crate) version: u64,
}

impl<T> ChunkWrite<'_, T> {
    /// The rows of the run.
    pub fn len(&self) -> usize {
        self.rows.len()
    }

    /// Whether the run has no row.
    pub fn is_empty(&self) -> bool {
        self.rows.is_empty()
    }

    /// The rows, to read: nothing is marked.
    pub fn rows(&self) -> &[T] {
        self.rows
    }

    /// The row `at` of the run, to write it alone: marked only when written.
    pub fn row_mut(&mut self, at: usize) -> Option<TrackedMut<'_, T>> {
        let value = self.rows.get_mut(at)?;
        Some(TrackedMut {
            value,
            marks: self.marks,
            row: self.start.saturating_add(at),
            version: self.version,
            marked: false,
        })
    }

    /// The raw slice of the run, declared: every row of the run is marked written, in one
    /// write for a whole chunk. For a run where the author knows every row changes (a counter
    /// raised everywhere); never by default.
    pub fn write_all(&mut self) -> &mut [T] {
        let marks = self.marks.marks_mut();
        if self.whole {
            marks.mark_whole(self.version);
        } else if !self.rows.is_empty() {
            // One offset for the run, set in one fill.
            if marks.by_row() {
                let offset = marks.offset_for(self.version);
                let end = self.start.saturating_add(self.rows.len());
                marks.offsets_mut(self.start, end).fill(offset);
            }
            marks.note_changed(self.version);
        }
        self.rows
    }

    /// The offset a tracked write of the run sets, for a type marked by row: the chunk rebased
    /// first when the version is past the span of its offsets; `None` when nothing changes, so
    /// that a chunk written with its own values is never touched.
    fn offset(&mut self, changes: impl FnOnce(&[T]) -> bool) -> Option<u32> {
        let marks = self.marks.marks_mut();
        if marks.rebases_at(self.version) && !changes(self.rows) {
            return None;
        }
        Some(marks.offset_for(self.version))
    }

    /// Notes a change of the chunk when `any` row changed.
    fn note(&mut self, any: bool) {
        if any {
            self.marks.marks_mut().note_changed(self.version);
        }
    }
}

impl<T: Copy + SameBits> ChunkWrite<'_, T> {
    /// The tracked slice: writes `f` of each row, and marks only the rows whose bits changed
    /// (`SameBits`: every field compared, the floats by their bits), by a selection without a
    /// branch (the loop vectorises); a run written with its own
    /// values marks nothing, and raises no version. A type marked by chunk has no offset to
    /// set: one pass, its chunk marked when a row changed.
    pub fn write_tracked(&mut self, f: impl Fn(&T) -> T) {
        let mut any = false;
        if !self.marks.marks().by_row() {
            for value in self.rows.iter_mut() {
                let new = f(value);
                any |= !new.same_bits(value);
                *value = new;
            }
            self.note(any);
            return;
        }
        let Some(offset) = self.offset(|rows| rows.iter().any(|row| !f(row).same_bits(row))) else {
            return;
        };
        let end = self.start.saturating_add(self.rows.len());
        let marks = self.marks.marks_mut().offsets_mut(self.start, end);
        for (value, mark) in self.rows.iter_mut().zip(marks.iter_mut()) {
            let new = f(value);
            let changed = !new.same_bits(value);
            *value = new;
            *mark = if changed { offset } else { *mark };
            any |= changed;
        }
        self.note(any);
    }

    /// The tracked slice, each row written from itself and the row of the same rank in
    /// `other` (another column of the same run): as `write_tracked`. Rows past the end of
    /// `other` are left as they are.
    pub fn write_tracked_with<U>(&mut self, other: &[U], f: impl Fn(&T, &U) -> T) {
        let mut any = false;
        if !self.marks.marks().by_row() {
            for (value, other) in self.rows.iter_mut().zip(other) {
                let new = f(value, other);
                any |= !new.same_bits(value);
                *value = new;
            }
            self.note(any);
            return;
        }
        let Some(offset) = self.offset(|rows| {
            rows.iter()
                .zip(other)
                .any(|(row, other)| !f(row, other).same_bits(row))
        }) else {
            return;
        };
        let end = self.start.saturating_add(self.rows.len());
        let marks = self.marks.marks_mut().offsets_mut(self.start, end);
        for ((value, mark), other) in self.rows.iter_mut().zip(marks.iter_mut()).zip(other) {
            let new = f(value, other);
            let changed = !new.same_bits(value);
            *value = new;
            *mark = if changed { offset } else { *mark };
            any |= changed;
        }
        self.note(any);
    }
}

/// A row read by its handle (`Query::get`), borrowed with its chunk in shared mode, or the
/// value of a keyed type, borrowed with its store by the query.
pub struct RowRef<'q, T>(RowSource<'q, T>);

/// Where a row read by its handle is.
enum RowSource<'q, T> {
    /// In its chunk, borrowed with it.
    Column(AtomicRef<'q, T>),
    /// In a keyed store the query holds.
    Keyed(&'q T),
}

impl<'q, T> RowRef<'q, T> {
    /// A row of a chunk.
    pub(crate) fn column(row: AtomicRef<'q, T>) -> Self {
        Self(RowSource::Column(row))
    }

    /// A value of a keyed store.
    pub(crate) fn keyed(value: &'q T) -> Self {
        Self(RowSource::Keyed(value))
    }
}

impl<T> Deref for RowRef<'_, T> {
    type Target = T;

    fn deref(&self) -> &T {
        match &self.0 {
            RowSource::Column(row) => row,
            RowSource::Keyed(value) => value,
        }
    }
}
