//! The marks of one chunk of a column (docs/design/ecs.md §3.6): the version of its last
//! change, of its last write of every row at once, and, for a type marked by row, an offset of
//! 32 bits per row from the epoch of the chunk.
//!
//! A row changed since `v` when the chunk was written whole after `v`, or when its epoch plus
//! its offset passes `v`. When a write falls past 2³² versions from the epoch, the chunk
//! rebases once, at that write: the new epoch is the version less 2³¹, the offsets of the rows
//! changed in the last 2³¹ versions are made again exactly, the older ones fall to zero. No
//! change is ever lost; a reader idle for more than 2³¹ versions sees the chunk as changed. No
//! periodic pass: a chunk never written is never touched.
//!
//! Kept in the chunk itself, beside its rows, so that one borrow takes both; the storage keeps
//! them in step with the rows it moves, the rest of the crate reads and writes them here.

/// Fixed (format): the distance from its epoch at which a chunk rebases: the offsets of the
/// marks are 32 bits (§9).
const REBASE_SPAN: u64 = 1 << 32;

/// Fixed (format): the versions a rebase keeps exact, before the version of the write: half
/// the span of the offsets of the marks (§9).
const REBASE_KEEP: u64 = 1 << 31;

/// Fixed (structure): the bits of a word of bits.
pub(crate) const WORD_BITS: usize = u64::BITS as usize;

/// The rows of a word of marks: a row to a bit.
pub(crate) const WORD_ROWS: usize = WORD_BITS;

/// The marks of one chunk.
#[derive(Debug, Default)]
pub(crate) struct ChunkMarks {
    /// The version the offsets of the rows start from.
    epoch: u64,
    /// The version of the last change of any row of the chunk, the writes of every row
    /// included: never below `whole`.
    changed: u64,
    /// The version of the last write of every row at once.
    whole: u64,
    /// The offset of each row from `epoch`, for a type marked by row; empty otherwise.
    rows: Vec<u32>,
    /// Whether the type is marked by row.
    by_row: bool,
}

impl ChunkMarks {
    /// The marks of an empty chunk: marked by row when `by_row`.
    pub(crate) fn new(by_row: bool) -> Self {
        Self {
            by_row,
            ..Self::default()
        }
    }

    /// Whether the type is marked by row.
    pub(crate) fn by_row(&self) -> bool {
        self.by_row
    }

    /// Gives the marks room for `rows` rows, once, with the chunk.
    pub(crate) fn reserve(&mut self, rows: usize) {
        if self.by_row && self.rows.capacity() < rows {
            self.rows.reserve_exact(rows - self.rows.len());
        }
    }

    /// The bytes the marks hold.
    pub(crate) fn held(&self) -> usize {
        self.rows.capacity().saturating_mul(size_of::<u32>())
    }

    /// Gives the room of the marks back, with the memory of the chunk.
    pub(crate) fn release(&mut self) {
        self.rows = Vec::new();
    }

    /// The version of the last change of any row of the chunk.
    pub(crate) fn changed(&self) -> u64 {
        self.changed
    }

    /// Whether a row of the chunk changed after `since`: one comparison.
    pub(crate) fn changed_since(&self, since: u64) -> bool {
        self.changed > since
    }

    /// Whether every row of the chunk was written after `since`, or the type is marked by
    /// chunk and the chunk changed after it: every row then reads as changed.
    pub(crate) fn whole_since(&self, since: u64) -> bool {
        self.whole > since || (!self.by_row && self.changed > since)
    }

    /// The version of the last change of the row `row`: the chunk's for a type marked by
    /// chunk.
    pub(crate) fn row_version(&self, row: usize) -> u64 {
        if !self.by_row {
            return self.changed;
        }
        let offset = self.rows.get(row).copied().unwrap_or(0);
        self.whole.max(self.epoch.saturating_add(u64::from(offset)))
    }

    /// The rows of the word `word` (rows `64 × word` on, under `len`) changed after `since`,
    /// one bit each: every comparison made, none cut short, so that the loop vectorises.
    pub(crate) fn word_changed_since(&self, word: usize, since: u64, len: usize) -> u64 {
        let rows = word_rows(word, len);
        if self.whole_since(since) {
            return rows;
        }
        if !self.by_row {
            return 0;
        }
        let start = word.saturating_mul(WORD_ROWS);
        let end = start
            .saturating_add(WORD_ROWS)
            .min(len)
            .min(self.rows.len());
        let Some(offsets) = self.rows.get(start..end) else {
            return 0;
        };
        // A row changed after `since` when its offset passes `since - epoch`; every offset
        // does when the epoch passes `since`.
        let Some(floor) = since.checked_sub(self.epoch) else {
            return rows;
        };
        let floor = t3dd_base::noise::saturated_u32_of(floor);
        let mut bits = 0_u64;
        for (at, offset) in offsets.iter().enumerate() {
            bits |= u64::from(*offset > floor) << at;
        }
        bits
    }

    /// The offset of `version` from the epoch, the chunk rebased first when the version is
    /// past the span of the offsets: what a tracked write of this chunk at `version` sets.
    pub(crate) fn offset_for(&mut self, version: u64) -> u32 {
        if self.rebases_at(version) {
            self.rebase(version);
        }
        t3dd_base::noise::saturated_u32_of(version.saturating_sub(self.epoch))
    }

    /// Whether a write at `version` rebases the chunk.
    pub(crate) fn rebases_at(&self, version: u64) -> bool {
        version.saturating_sub(self.epoch) >= REBASE_SPAN
    }

    /// Rebases the chunk for a write at `version`: the new epoch is `version - 2³¹`; the
    /// offsets of the rows changed since then are made again exactly, the older fall to zero.
    /// One pass over the rows of this chunk.
    fn rebase(&mut self, version: u64) {
        let epoch = version.saturating_sub(REBASE_KEEP);
        if epoch <= self.epoch {
            return;
        }
        let old = self.epoch;
        for offset in &mut self.rows {
            let at = old.saturating_add(u64::from(*offset));
            *offset = t3dd_base::noise::saturated_u32_of(at.saturating_sub(epoch));
        }
        self.epoch = epoch;
    }

    /// Marks the row `row` written at `version`.
    pub(crate) fn mark(&mut self, row: usize, version: u64) {
        if self.by_row {
            let offset = self.offset_for(version);
            if let Some(slot) = self.rows.get_mut(row) {
                *slot = offset;
            }
        }
        self.changed = self.changed.max(version);
    }

    /// Notes that rows marked at `version` by their offsets (`offset_for`) changed.
    pub(crate) fn note_changed(&mut self, version: u64) {
        self.changed = self.changed.max(version);
    }

    /// Marks every row of the chunk written at `version`, in one write.
    pub(crate) fn mark_whole(&mut self, version: u64) {
        self.whole = self.whole.max(version);
        self.changed = self.changed.max(version);
    }

    /// The offsets of the rows `start..end`, to set in place (empty for a type marked by
    /// chunk).
    pub(crate) fn offsets_mut(&mut self, start: usize, end: usize) -> &mut [u32] {
        self.rows.get_mut(start..end).unwrap_or_default()
    }

    /// The first row of an empty chunk comes, last changed at `version`: the marks of the rows
    /// that left go with them, so that a chunk taken again is never read as written by them.
    /// The epoch starts 2³¹ versions before it, as a rebase keeps them: a row moved in after
    /// it, last changed up to 2³¹ versions earlier, keeps its exact mark.
    pub(crate) fn restart(&mut self, version: u64) {
        self.rows.clear();
        self.epoch = version.saturating_sub(REBASE_KEEP);
        self.whole = 0;
        self.changed = 0;
    }

    /// A row pushed, last of the chunk, last changed at `version`.
    pub(crate) fn push(&mut self, version: u64) {
        if self.by_row {
            let offset = self.offset_for(version);
            self.rows.push(offset);
        }
        self.changed = self.changed.max(version);
    }

    /// The last row taken out: the version of its last change.
    pub(crate) fn pop(&mut self) -> u64 {
        let version = self.row_version(self.rows.len().saturating_sub(1));
        if self.by_row {
            self.rows.pop();
        }
        version
    }

    /// The row `row` given the version of the last change of the row that takes its place: a
    /// mark at that version. Older than the epoch, it reads as the epoch (`offset_for` gives
    /// 0): a change seen once more by a reader idle for 2³¹ versions, never a change lost.
    pub(crate) fn set(&mut self, row: usize, version: u64) {
        self.mark(row, version);
    }
}

/// The rank of the lowest bit set of `bits`.
pub(crate) fn bit_rank(bits: u64) -> usize {
    usize::try_from(bits.trailing_zeros()).unwrap_or(0)
}

/// The bits set of one word, in increasing order, each given past `base`.
pub(crate) struct WordBits {
    word: u64,
    base: usize,
}

impl WordBits {
    /// The bits set of `word`, given past `base`.
    pub(crate) const fn new(word: u64, base: usize) -> Self {
        Self { word, base }
    }
}

impl Iterator for WordBits {
    type Item = usize;

    fn next(&mut self) -> Option<usize> {
        if self.word == 0 {
            return None;
        }
        let bit = bit_rank(self.word);
        self.word &= self.word - 1;
        Some(self.base.saturating_add(bit))
    }
}

/// The bits of the rows of the word `word` under `len`.
pub(crate) fn word_rows(word: usize, len: usize) -> u64 {
    let start = word.saturating_mul(WORD_ROWS);
    match len.saturating_sub(start) {
        0 => 0,
        rows if rows >= WORD_ROWS => u64::MAX,
        rows => (1_u64 << rows) - 1,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rows_changed_after_a_version() {
        let mut marks = ChunkMarks::new(true);
        marks.reserve(4);
        for version in [1, 2, 3, 4] {
            marks.push(version);
        }
        assert_eq!(marks.word_changed_since(0, 2, 4), 0b1100);
        marks.mark(0, 9);
        assert!(marks.row_version(0) > 8);
        assert!(marks.row_version(1) <= 8);
        assert_eq!(marks.word_changed_since(0, 4, 4), 0b0001);
        marks.mark_whole(12);
        assert_eq!(marks.word_changed_since(0, 11, 4), 0b1111);
        assert_eq!(marks.pop(), 12);
        assert_eq!(word_rows(0, 3), 0b111);
        assert_eq!(word_rows(1, 64), 0);
        assert_eq!(word_rows(0, 64), u64::MAX);
    }

    #[test]
    fn a_rebase_keeps_every_recent_change() {
        let mut marks = ChunkMarks::new(true);
        marks.reserve(3);
        let recent = (1_u64 << 31) + 200;
        marks.push(10);
        marks.push(recent);
        marks.push(5);
        let far = (1_u64 << 32) + 100;
        assert!(marks.rebases_at(far));
        marks.mark(2, far);
        // The row changed long ago reads as changed to a reader older than the epoch only;
        // the two recent ones keep their exact versions.
        assert_eq!(marks.row_version(1), recent);
        assert_eq!(marks.row_version(2), far);
        assert_eq!(marks.row_version(0), far - (1 << 31));
        assert!(marks.row_version(1) <= recent);
        assert!(marks.row_version(1) > recent - 1);
    }
}
