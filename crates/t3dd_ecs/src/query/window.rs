//! The window of rows of the first query of a node (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md
//! amendment 28 point 1): `len` rows from the rank `start` in the order of the query —
//! archetypes in their order of creation, then their groups by key, then their rows, the same
//! for any size of block — `start` taken modulo the rows of the query, the window running on
//! past the last row to the first, one lap at most.
//!
//! The node finds the window once per plan, after the plans of all its parameters, from the
//! ranks its first query keeps for it (`RowSpan`, written only when the query sums its
//! archetypes again): a search by halves in the archetypes, then one in the groups of each of
//! the two archetypes that hold its first and its last row. It plans the blocks the window
//! touches and nothing else; each task walks its range of them, the rows of the first and of
//! the last block cut (`RowCut`). Nothing per entity, and no row out of the window is visited.

use core::ops::Range;

use crate::registry::ArchetypeId;
use crate::registry::error::EcsError;
use crate::storage::LayoutsGuard;

/// Fixed (structure): the stretches a window makes of a line it runs on past the end of: from the
/// start, then up to the end. The blocks of a range of the window, and the rows of the block it
/// started in and comes back to, are never in more.
const STRETCHES: usize = 2;

/// One archetype the query that gives the blocks of a node matched, in the order of the query,
/// with the ranks, in that order, past its last block and past its last row.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RowSpan {
    pub(crate) archetype: ArchetypeId,
    pub(crate) blocks_end: u32,
    pub(crate) rows_end: u32,
}

/// How the window cuts the blocks of the query. Its blocks are ranks of the plan of the query, in
/// the order of the plan: the ranks `0..head` first, for a window that ran on past the last row to
/// the first, then those from `head + skip` on. It starts at the row `from` of the block `first`,
/// and ends before the row `to` of the block `last`. When both are one block, `from < to` is the
/// one stretch `from..to`; otherwise (the window ran on to the block it started in) the block
/// keeps `0..to` and `from..`, the rows between them out of the window.
///
/// Its rows are thus always taken in the order of the query, whatever the size of the blocks: a
/// window that starts its walk at `first` would give the rows `0..to` of a block it comes back to
/// before or after the others according to the rows a block holds, and the deferred records of the
/// node, ordered by block, with them.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct RowCut {
    pub(crate) head: u32,
    pub(crate) skip: u32,
    pub(crate) first: u32,
    pub(crate) from: u32,
    pub(crate) last: u32,
    pub(crate) to: u32,
}

impl RowCut {
    /// The ranks of the plan of the query the blocks `blocks` of the window are, in one or two
    /// stretches (either may be empty): those before the blocks out of the window, those after.
    pub(crate) fn plan_ranks(&self, blocks: Range<u32>) -> [Range<u32>; STRETCHES] {
        let after = |block: u32| block.max(self.head).saturating_add(self.skip);
        [
            blocks.start..blocks.end.min(self.head),
            after(blocks.start)..after(blocks.end),
        ]
    }

    /// The rows of the block of rank `rank` in the plan of the query, of `rows` rows, that the
    /// window keeps: one stretch, or two when the window ran on to the block it started in.
    pub(crate) fn rows_of(&self, rank: u32, rows: u32) -> [Range<u32>; STRETCHES] {
        match (rank == self.first, rank == self.last) {
            (true, true) if self.from < self.to => [self.from..self.to, 0..0],
            (true, true) => [0..self.to, self.from..rows],
            (true, false) => [self.from..rows, 0..0],
            (false, true) => [0..self.to, 0..0],
            (false, false) => [0..rows, 0..0],
        }
    }
}

/// What a window keeps of the plan of the query: the blocks it touches, how it cuts them, and
/// its rows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct RowWindow {
    pub(crate) cut: RowCut,
    pub(crate) blocks: u32,
    pub(crate) rows: u32,
}

/// The block, by its rank in the plan of the query, and the row in it, of the row of rank
/// `rank` in the order of the query (below the rows of the last span).
fn locate(
    spans: &[RowSpan],
    layouts: &LayoutsGuard<'_>,
    rank: u32,
) -> Result<(u32, u32), EcsError> {
    let at = spans.partition_point(|span| span.rows_end <= rank);
    let span = spans.get(at).ok_or(EcsError::NoSuchRow)?;
    let (blocks_before, rows_before) = at
        .checked_sub(1)
        .and_then(|before| spans.get(before))
        .map_or((0, 0), |before| (before.blocks_end, before.rows_end));
    let (chunk, row) = layouts.chunk_at_rank(span.archetype, rank - rows_before)?;
    Ok((blocks_before.saturating_add(chunk), row))
}

/// The window of `len` rows from the rank `start` of the query whose archetypes are `spans`
/// (the plan of the query, in its order), found in `layouts`: `None` for a window of every row
/// (the whole plan, in its order); no block for a window of no row.
///
/// # Errors
///
/// `NoSuchRow` when the layouts no longer hold the rows of the plan: they changed since it, a
/// defect.
pub(crate) fn narrow_rows(
    spans: &[RowSpan],
    layouts: &LayoutsGuard<'_>,
    start: u64,
    len: u32,
) -> Result<Option<RowWindow>, EcsError> {
    let (total_blocks, total_rows) = spans
        .last()
        .map_or((0, 0), |span| (span.blocks_end, span.rows_end));
    if len >= total_rows {
        return Ok(None);
    }
    if len == 0 {
        return Ok(Some(RowWindow {
            cut: RowCut::default(),
            blocks: 0,
            rows: 0,
        }));
    }
    // Below `total_rows`, a u32: the remainder of a division by it.
    let first_rank = u32::try_from(start % u64::from(total_rows)).map_err(|_| EcsError::Full)?;
    let past = u64::from(first_rank) + u64::from(len);
    let wraps = past > u64::from(total_rows);
    let last_rank =
        u32::try_from((past - 1) % u64::from(total_rows)).map_err(|_| EcsError::Full)?;
    let (first, from) = locate(spans, layouts, first_rank)?;
    let (last, last_row) = locate(spans, layouts, last_rank)?;
    // The last row before the first when the window runs on: its block at or before the first.
    let (blocks, head, skip) = match (wraps, last == first) {
        (false, _) => (last - first + 1, 0, first),
        (true, true) => (total_blocks, 0, 0),
        (true, false) => (total_blocks - first + last + 1, last + 1, first - last - 1),
    };
    Ok(Some(RowWindow {
        cut: RowCut {
            head,
            skip,
            first,
            from,
            last,
            to: last_row + 1,
        },
        blocks,
        rows: len,
    }))
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The cut of a plan of ten blocks whose window starts at the row 3 of the block 7 and ends
    /// before the row 2 of the block 1.
    const WRAPPED: RowCut = RowCut {
        head: 2,
        skip: 5,
        first: 7,
        from: 3,
        last: 1,
        to: 2,
    };

    #[test]
    fn the_blocks_of_a_window_that_runs_on_are_in_the_order_of_the_plan() {
        // Five blocks: 0 and 1, then 7, 8, 9; whatever the cutting, each once.
        assert_eq!(WRAPPED.plan_ranks(0..5), [0..2, 7..10]);
        for middle in 0..=5 {
            let ranks: Vec<u32> = [0..middle, middle..5]
                .into_iter()
                .flat_map(|blocks| WRAPPED.plan_ranks(blocks))
                .flatten()
                .collect();
            assert_eq!(ranks, [0, 1, 7, 8, 9], "cut at {middle}");
        }
    }

    #[test]
    fn the_rows_of_the_first_and_last_blocks_are_cut() {
        assert_eq!(WRAPPED.rows_of(7, 8), [3..8, 0..0]);
        assert_eq!(WRAPPED.rows_of(1, 8), [0..2, 0..0]);
        assert_eq!(WRAPPED.rows_of(9, 8), [0..8, 0..0]);
        // One block, one stretch; or the window ran on to the block it started in.
        let one = RowCut {
            last: 7,
            to: 6,
            ..WRAPPED
        };
        assert_eq!(one.rows_of(7, 8), [3..6, 0..0]);
        let around = RowCut {
            last: 7,
            to: 2,
            ..WRAPPED
        };
        assert_eq!(around.rows_of(7, 8), [0..2, 3..8]);
    }
}
