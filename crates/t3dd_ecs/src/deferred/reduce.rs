//! A sum of floats that enters the world, the same to the bit for any size of chunk, any count
//! of workers and any cutting (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md §3.8, Q-ECS11): a sum by pairs aligned on
//! the rank of the row in its group (the row 2i is added to the row 2i + 1, then the pairs two
//! by two, and so on; a row absent or filtered lets the other branch pass without an
//! addition). A chunk has a power of two of rows and starts at a multiple of it, so each chunk
//! computes exactly one node of that tree, written level by level (the addition of
//! neighbours, which the compiler vectorizes), in its case of the output ranged by block; the
//! node after reads the cases in the order of the blocks and ends the tree above, group by
//! group, then adds the groups and the archetypes in their order.

use core::ops::Add;

use t3dd_tasks::{BlockOutput, OutputError};

use crate::registry::ArchetypeId;
use crate::registry::error::EcsError;

/// A value a sum in order adds: a float.
pub trait PairwiseSum: Copy + Send + Sync + Add<Output = Self> + 'static {}

impl PairwiseSum for f32 {}
impl PairwiseSum for f64 {}

/// The node of the tree one block computed: where it sits (its archetype, its group, the rank
/// of its chunk in the group) and its value, absent when no row of the block counted.
#[derive(Clone, Copy, Debug)]
struct BlockNode<V> {
    archetype: u32,
    group: u128,
    chunk: u32,
    value: Option<V>,
}

impl<V> Default for BlockNode<V> {
    fn default() -> Self {
        Self {
            archetype: 0,
            group: 0,
            chunk: 0,
            value: None,
        }
    }
}

/// A sum by pairs aligned on the rank of the rows, the same for any machine.
pub struct ReduceInOrder<V> {
    cases: BlockOutput<BlockNode<V>>,
    /// Whether a round began and was not finished yet: its cases are the nodes of this round.
    open: bool,
}

impl<V: PairwiseSum> ReduceInOrder<V> {
    /// A sum for plans of `blocks` blocks at most; it grows past them, off the steady state.
    pub fn with_capacity(blocks: u32) -> Self {
        Self {
            cases: BlockOutput::with_capacity(blocks, BlockNode::default),
            open: false,
        }
    }

    /// Starts a round of `blocks` blocks, at the plan of the node that sums: grows once past
    /// the capacity. A `begin` refused leaves no round open, never the round before. Today no
    /// refusal can happen: under `&mut` no case is borrowed and the cases grew just before. The
    /// rule holds for the day the growth can be refused.
    pub fn begin(&mut self, blocks: u32) -> Result<(), EcsError> {
        if self.cases.capacity() < blocks {
            self.cases.grow(blocks, BlockNode::default);
        }
        self.open = false;
        self.cases.begin(blocks).map_err(output_error)?;
        self.open = true;
        Ok(())
    }

    /// The node of the block `block`, by the batch that treats it: the sum of `values`, the
    /// rows of the chunk of rank `chunk` in the group `group` of `archetype`, in the order of
    /// their rows (they are added in place, level by level).
    pub fn write_block(
        &self,
        block: u32,
        archetype: ArchetypeId,
        group: u128,
        chunk: u32,
        values: &mut [V],
    ) -> Result<(), EcsError> {
        let value = pairwise(values);
        self.write_node(block, archetype, group, chunk, value)
    }

    /// The same, for rows of which some are absent or filtered (`None`): an absent row lets
    /// the other branch pass without an addition.
    pub fn write_block_present(
        &self,
        block: u32,
        archetype: ArchetypeId,
        group: u128,
        chunk: u32,
        values: &mut [Option<V>],
    ) -> Result<(), EcsError> {
        let value = pairwise_present(values);
        self.write_node(block, archetype, group, chunk, value)
    }

    /// Writes the node of `block`.
    fn write_node(
        &self,
        block: u32,
        archetype: ArchetypeId,
        group: u128,
        chunk: u32,
        value: Option<V>,
    ) -> Result<(), EcsError> {
        self.cases
            .write(block, |node| {
                *node = BlockNode {
                    archetype: archetype.0,
                    group,
                    chunk,
                    value,
                };
            })
            .map_err(output_error)
    }

    /// Ends the tree, after every block wrote: the nodes of each group, in the order of the
    /// blocks, added by pairs aligned on the rank of their chunk, then the groups and the
    /// archetypes in their order. `None` when no row counted. The tree of a group holds one
    /// node per level, never one per rank: a plan that skips chunks allocates nothing.
    /// `NoSuchRow` when the ranks of the chunks of a group do not rise in the order of the
    /// blocks (two blocks of one chunk, or blocks out of order): their place in the tree is
    /// not known; the same when the archetypes, or the groups of an archetype, do not rise in
    /// the order of the blocks (a group that comes back after another). A block of the round
    /// that no batch wrote is refused (`NoSuchRow`): a hole in the tree would give a wrong sum,
    /// never an empty one (a block where no row counted writes its node, absent). Held by
    /// `&mut`, no case can be borrowed while the tree ends.
    /// `finish` closes the round, ended or refused: a `finish` without a `begin` since the
    /// last one is refused (`NoSuchRow`), never the sum of the round before.
    pub fn finish(&mut self) -> Result<Option<V>, EcsError> {
        if !core::mem::replace(&mut self.open, false) {
            return Err(EcsError::NoSuchRow);
        }
        let mut total: Option<V> = None;
        let mut current: Option<(u32, u128)> = None;
        let mut tree = GroupTree::new();
        for case in self.cases.read_in_order() {
            // Under `&mut` no case can be borrowed, so every case lends its value: only a case
            // this round did not write (`!written`) is refused here.
            let Some(&node) = case.value().filter(|_| case.written) else {
                return Err(EcsError::NoSuchRow);
            };
            let couple = Some((node.archetype, node.group));
            if current != couple {
                // The plan ranges its blocks by archetype (its rank of creation), then group
                // (the order of its key), and only that order is admitted (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/009-operations-en-masse-et-plateformes.md
                // §3.19). A couple that comes back cannot be known without a memory of the
                // couples seen, so the check is the order itself: a couple that does not rise
                // is refused.
                if current > couple {
                    return Err(EcsError::NoSuchRow);
                }
                total = add_present(total, tree.end());
                current = couple;
            }
            tree.push(node.chunk, node.value)?;
        }
        Ok(add_present(total, tree.end()))
    }
}

/// Fixed (structure): the most nodes the tree of one group waits on: one per level a node over
/// ranks of chunk can sit at (a rank is a `u32`: `u32::BITS + 1` levels, from the leaf to the
/// root), and the leaf that comes.
const TREE_NODES: usize = u32::BITS as usize + 2;

/// Fixed (structure): the neighbours a node of the tree of the sums adds, the pairs aligned on
/// their rank that fix the order of the additions, so the result is the same to the bit (§9,
/// constants kept: changing it would change every reduction, as a format would). It can only
/// be two: the walk takes a pair as a node and the one after it, and an odd count leaves one
/// alone; a check at compile time holds it.
const PAIR: usize = 2;

/// Fixed (structure): `PAIR` is two, by the form of the walk of the pairs.
const _: () = assert!(PAIR == 2);

/// A node of the tree of one group, waiting for a neighbour on its right: the first rank it
/// covers, and the sum of its present leaves.
#[derive(Clone, Copy)]
struct WaitingNode<V> {
    start: u64,
    value: V,
}

/// The tree of one group, ended as its leaves come in the order of their ranks: a node waits
/// until a leaf past its parent comes, then joins its left neighbour. The same additions, in
/// the same order, as the tree written level by level over every rank (an absent leaf lets the
/// other branch pass), on a fixed room.
struct GroupTree<V> {
    nodes: [Option<WaitingNode<V>>; TREE_NODES],
    len: usize,
    /// The rank of the last leaf: the next must be higher.
    last: Option<u64>,
}

impl<V: PairwiseSum> GroupTree<V> {
    fn new() -> Self {
        Self {
            nodes: [None; TREE_NODES],
            len: 0,
            last: None,
        }
    }

    /// The node on top of the stack, `back` places down.
    fn peek(&self, back: usize) -> Option<WaitingNode<V>> {
        self.len
            .checked_sub(back + 1)
            .and_then(|at| self.nodes.get(at).copied().flatten())
    }

    /// Joins the two nodes on top of the stack into their common parent.
    fn join_top(&mut self) {
        if let (Some(right), Some(left)) = (self.peek(0), self.peek(1)) {
            let level = common_level(left.start, right.start);
            self.len -= 1;
            if let Some(slot) = self
                .len
                .checked_sub(1)
                .and_then(|at| self.nodes.get_mut(at))
            {
                *slot = Some(WaitingNode {
                    start: left.start & !((1_u64 << level) - 1),
                    value: left.value + right.value,
                });
            }
        }
    }

    /// The leaf of the chunk of rank `chunk`, absent when no row of its block counted.
    fn push(&mut self, chunk: u32, value: Option<V>) -> Result<(), EcsError> {
        let start = u64::from(chunk);
        if self.last.is_some_and(|last| start <= last) {
            return Err(EcsError::NoSuchRow);
        }
        self.last = Some(start);
        let Some(value) = value else {
            return Ok(());
        };
        // The nodes on the left whose parent lies below the one this leaf joins are complete.
        while let (Some(top), Some(below)) = (self.peek(0), self.peek(1)) {
            if common_level(below.start, top.start) >= common_level(top.start, start) {
                break;
            }
            self.join_top();
        }
        let slot = self.nodes.get_mut(self.len).ok_or(EcsError::Full)?;
        *slot = Some(WaitingNode { start, value });
        self.len += 1;
        Ok(())
    }

    /// The sum of the group; the tree is emptied for the next.
    fn end(&mut self) -> Option<V> {
        while self.len > 1 {
            self.join_top();
        }
        let total = self.peek(0).map(|node| node.value);
        self.len = 0;
        self.last = None;
        total
    }
}

/// The level of the lowest node of the tree that covers both ranks `a` and `b`.
fn common_level(a: u64, b: u64) -> u32 {
    u64::BITS - (a ^ b).leading_zeros()
}

/// The error of an output ranged by block, in the world's terms.
fn output_error(error: OutputError) -> EcsError {
    match error {
        OutputError::NeedsGrowth { .. } => EcsError::Full,
        OutputError::Busy => EcsError::Busy,
        OutputError::OutOfRange { .. } => EcsError::NoSuchRow,
    }
}

/// `a + b`, an absent side letting the other pass.
fn add_present<V: PairwiseSum>(a: Option<V>, b: Option<V>) -> Option<V> {
    match (a, b) {
        (Some(a), Some(b)) => Some(a + b),
        (one, None) | (None, one) => one,
    }
}

/// The sum of `values` by pairs aligned on their rank, level by level, in place: at each
/// level the neighbours 2i and 2i + 1 are added, the last one passing alone when the count is
/// odd. `None` for no value.
pub fn pairwise<V: PairwiseSum>(values: &mut [V]) -> Option<V> {
    pairwise_by(values, |left, right| left + right)
}

/// The same for values of which some are absent: an absent one lets the other pass.
pub fn pairwise_present<V: PairwiseSum>(values: &mut [Option<V>]) -> Option<V> {
    pairwise_by(values, add_present).flatten()
}

/// The one writing of the tree by pairs aligned on their rank, in place, for any `add`: at
/// each level the neighbours 2i and 2i + 1 are added in that order, the last one passing alone
/// when the count is odd. `None` for no value.
fn pairwise_by<T: Copy>(values: &mut [T], add: impl Fn(T, T) -> T) -> Option<T> {
    let mut len = values.len();
    while len > 1 {
        let half = len / PAIR;
        for at in 0..half {
            if let (Some(&left), Some(&right)) = (values.get(PAIR * at), values.get(PAIR * at + 1))
                && let Some(slot) = values.get_mut(at)
            {
                *slot = add(left, right);
            }
        }
        if len % PAIR == 1
            && let Some(&last) = values.get(len - 1)
            && let Some(slot) = values.get_mut(half)
        {
            *slot = last;
        }
        len = len.div_ceil(PAIR);
    }
    values.first().copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The tree by pairs does not depend on the size of the chunks: a sum cut in chunks of 4
    /// or of 8 rows, ended above, is the same to the bit as the sum of all the rows at once.
    #[test]
    fn same_sum_any_chunk_size() -> Result<(), EcsError> {
        let rows: Vec<f32> = (0..37_u16)
            .map(|at| 1.0 / (f32::from(at) + 1.0) + f32::from(at) * 1e-3)
            .collect();
        let whole = pairwise(&mut rows.clone());
        for chunk_rows in [1_usize, 2, 4, 8, 16, 64] {
            let blocks = u32::try_from(rows.len().div_ceil(chunk_rows)).unwrap_or(0);
            let mut sum = ReduceInOrder::<f32>::with_capacity(blocks);
            sum.begin(blocks)?;
            for (block, chunk) in rows.chunks(chunk_rows).enumerate() {
                let block = t3dd_base::saturated_u32(block);
                sum.write_block(block, ArchetypeId(0), 0, block, &mut chunk.to_vec())?;
            }
            assert_eq!(
                sum.finish()?.map(f32::to_bits),
                whole.map(f32::to_bits),
                "chunks of {chunk_rows} rows"
            );
        }
        Ok(())
    }

    /// Both sums add the neighbours of each level in the order of their ranks, the odd last
    /// one passing alone, absent values letting the other pass, to the bit; values chosen so
    /// that a sum from left to right gives another result. In place, they allocate nothing.
    #[test]
    fn sums_by_pairs_keep_the_rank_tree_and_allocate_nothing() {
        let [a, b, c, d, e] = [1e8_f32, 1.0, -1e8, 3.0, 0.5];
        let expected = Some((((a + b) + (c + d)) + e).to_bits());
        assert_ne!(expected, Some(((((a + b) + c) + d) + e).to_bits()));
        let mut values = [a, b, c, d, e];
        let [p, q, r, s, t] = [1.0_f32, 1.0, 1.0, 1e8, -1e8];
        let mut present = [
            Some(p),
            Some(q),
            None,
            Some(r),
            Some(s),
            None,
            Some(t),
            None,
        ];
        let expected_present = Some((((p + q) + r) + (s + t)).to_bits());
        assert_ne!(expected_present, Some(((((p + q) + r) + s) + t).to_bits()));
        let mut sums = (None, None);
        let allocations = t3dd_base::test_support::allocations_of!(|| {
            sums = (pairwise(&mut values), pairwise_present(&mut present));
        });
        assert_eq!(sums.0.map(f32::to_bits), expected);
        assert_eq!(sums.1.map(f32::to_bits), expected_present);
        assert_eq!(allocations, 0, "a sum by pairs allocates nothing");
        assert_eq!(pairwise::<f32>(&mut []), None);
        assert_eq!(pairwise_present::<f32>(&mut [None, None, None]), None);
    }

    /// Rows absent or filtered inside the blocks let the other branch pass: the sum is the
    /// tree over every row, the same to the bit for any size of chunk, and a block where no
    /// row counted adds nothing.
    #[test]
    fn absent_rows_let_the_other_branch_pass() -> Result<(), EcsError> {
        let rows: Vec<Option<f32>> = (0..41_u16)
            .map(|at| {
                (at % 3 != 1 && !(16..24).contains(&at))
                    .then(|| 1.0 / (f32::from(at) + 0.3) + f32::from(at) * 1.7e3)
            })
            .collect();
        let whole = pairwise_present(&mut rows.clone());
        // The rows added one after the other give another float: the order counts here.
        let in_a_row = rows.iter().flatten().copied().reduce(|a, b| a + b);
        assert_ne!(in_a_row.map(f32::to_bits), whole.map(f32::to_bits));
        for chunk_rows in [1_usize, 2, 4, 8, 16, 64] {
            let blocks = u32::try_from(rows.len().div_ceil(chunk_rows)).unwrap_or(0);
            let mut sum = ReduceInOrder::<f32>::with_capacity(blocks);
            sum.begin(blocks)?;
            for (block, chunk) in (0_u32..).zip(rows.chunks(chunk_rows)) {
                sum.write_block_present(block, ArchetypeId(0), 0, block, &mut chunk.to_vec())?;
            }
            assert_eq!(
                sum.finish()?.map(f32::to_bits),
                whole.map(f32::to_bits),
                "chunks of {chunk_rows} rows"
            );
        }
        Ok(())
    }

    /// A plan that skips chunks (a filtered query) ends the tree as if every rank were there,
    /// absent ranks letting the other branch pass, without room for the ranks it skips.
    #[test]
    fn skipped_chunks_end_the_same_tree() -> Result<(), EcsError> {
        let ranks: [u32; 9] = [0, 3, 4, 5, 9, 17, 18, 1000, 70_000];
        let value = |rank: u32| 1.0 / (f64::from(rank) + 3.0) + f64::from(rank) * 1e-7;
        let mut dense = vec![None; 70_001];
        for &rank in &ranks {
            if let Some(slot) = dense.get_mut(usize::try_from(rank).unwrap_or(usize::MAX)) {
                *slot = Some(value(rank));
            }
        }
        let whole = pairwise_present(&mut dense);
        let blocks = u32::try_from(ranks.len()).unwrap_or(0);
        let mut sum = ReduceInOrder::<f64>::with_capacity(blocks);
        sum.begin(blocks)?;
        for (block, &rank) in (0_u32..).zip(&ranks) {
            sum.write_block(block, ArchetypeId(0), 0, rank, &mut [value(rank)])?;
        }
        let mut ended = Ok(None);
        let allocations = t3dd_base::test_support::allocations_of!(|| ended = sum.finish());
        assert_eq!(ended?.map(f64::to_bits), whole.map(f64::to_bits));
        assert_eq!(allocations, 0, "the end of the tree allocates nothing");
        Ok(())
    }

    /// Every subset of 64 ranks drawn from a fixed sequence ends the same tree as the ranks
    /// written level by level.
    #[test]
    fn any_subset_of_ranks_ends_the_same_tree() -> Result<(), EcsError> {
        let mut draws = t3dd_base::test_support::Draws::new(0x9e37_79b9_7f4a_7c15);
        for _ in 0..500 {
            let draw = draws.number();
            let mut dense = [None; 64];
            let mut sum = ReduceInOrder::<f32>::with_capacity(64);
            sum.begin(draw.count_ones())?;
            let mut block = 0;
            for (rank, slot) in (0_u32..).zip(dense.iter_mut()) {
                if draw >> rank & 1 == 1 {
                    let value = 1.0 / (f32::from(u16::try_from(rank).unwrap_or(0)) + 0.7);
                    *slot = Some(value);
                    sum.write_block(block, ArchetypeId(0), 0, rank, &mut [value])?;
                    block += 1;
                }
            }
            assert_eq!(
                sum.finish()?.map(f32::to_bits),
                pairwise_present(&mut dense).map(f32::to_bits),
                "ranks {draw:#x}"
            );
        }
        Ok(())
    }

    /// Two blocks of one chunk, or ranks that go down, have no place in the tree: refused.
    #[test]
    fn ranks_that_do_not_rise_are_refused() -> Result<(), EcsError> {
        for ranks in [[2_u32, 2], [5, 1]] {
            let mut sum = ReduceInOrder::<f32>::with_capacity(2);
            sum.begin(2)?;
            for (block, &rank) in (0_u32..).zip(&ranks) {
                sum.write_block(block, ArchetypeId(0), 0, rank, &mut [1.0])?;
            }
            assert_eq!(sum.finish(), Err(EcsError::NoSuchRow), "{ranks:?}");
        }
        Ok(())
    }

    /// One node per block, in the order of the blocks: its archetype, its group, the rank of
    /// its chunk.
    type Leaf = (u32, u128, u32);

    /// The plan ranges its blocks by archetype, then group: a group, or an archetype, that
    /// comes back after another, or that comes before the one ended, is refused, never a
    /// second tree counted.
    #[test]
    fn a_group_that_comes_back_is_refused() {
        for leaves in [
            [(0, 1, 0), (0, 2, 0), (0, 1, 0)],
            [(0, 1, 0), (0, 2, 0), (0, 1, 1)],
            [(3, 0, 0), (5, 0, 0), (3, 0, 1)],
            [(0, 5, 0), (0, 2, 0), (0, 7, 0)],
            [(2, 0, 0), (1, 0, 0), (3, 0, 0)],
        ] {
            assert_eq!(reduce(&leaves), Err(EcsError::NoSuchRow), "{leaves:?}");
        }
    }

    /// The order is that of the couple (archetype, group): a group key that falls while the
    /// archetype rises starts a new tree, never a refusal.
    #[test]
    fn a_group_key_that_falls_with_a_rising_archetype_passes() -> Result<(), EcsError> {
        let leaves: [Leaf; 2] = [(1, 9, 0), (2, 3, 0)];
        let wanted = by_levels(&leaves, |a, b| (a.0, a.1) == (b.0, b.1));
        assert_eq!(reduce(&leaves)?.map(f32::to_bits), wanted.map(f32::to_bits));
        assert_eq!(wanted, Some(leaf_value(0) + leaf_value(1)));
        Ok(())
    }

    /// The value of the block `block`, so the order of the additions counts: 2²⁴ first, where
    /// a float steps by two, then a one on each side of the seam of blocks 4 and 5; each one
    /// added alone to 2²⁴ is lost, the two added together first are not. A four on block 12
    /// survives any addition, so a tree after the seam that is never ended shows.
    fn leaf_value(block: u32) -> f32 {
        match block {
            0 => 16_777_216.0,
            4 | 5 => 1.0,
            12 => 4.0,
            _ => 0.0,
        }
    }

    /// The sum of `leaves` by `ReduceInOrder`, one row per block.
    fn reduce(leaves: &[Leaf]) -> Result<Option<f32>, EcsError> {
        let blocks = u32::try_from(leaves.len()).unwrap_or(0);
        let mut sum = ReduceInOrder::<f32>::with_capacity(blocks);
        sum.begin(blocks)?;
        for (block, &(archetype, group, chunk)) in (0_u32..).zip(leaves) {
            sum.write_block(
                block,
                ArchetypeId(archetype),
                group,
                chunk,
                &mut [leaf_value(block)],
            )?;
        }
        sum.finish()
    }

    /// The sum of `leaves` written level by level: one tree over every rank per run of blocks
    /// of one archetype and one group, as `same` cuts them, the trees added in their order.
    fn by_levels(leaves: &[Leaf], same: impl Fn(&Leaf, &Leaf) -> bool) -> Option<f32> {
        let mut total = None;
        let mut at = 0;
        while let Some(first) = leaves.get(at) {
            let run = leaves
                .iter()
                .skip(at)
                .take_while(|leaf| same(first, leaf))
                .count();
            let ranks = leaves
                .iter()
                .skip(at)
                .take(run)
                .map(|leaf| leaf.2 as usize + 1)
                .max()
                .unwrap_or(0);
            let mut dense = vec![None; ranks];
            for (block, leaf) in (0_u32..).zip(leaves).skip(at).take(run) {
                if let Some(slot) = dense.get_mut(leaf.2 as usize) {
                    *slot = Some(leaf_value(block));
                }
            }
            total = add_present(total, pairwise_present(&mut dense));
            at += run;
        }
        total
    }

    /// Each group ends its own tree, the groups added in their order: two groups whose ranks
    /// would fit in one tree are not merged into it.
    #[test]
    fn two_groups_each_end_their_tree() -> Result<(), EcsError> {
        each_ends_its_tree((0, 3), (0, 9), |a, b| a.1 == b.1)
    }

    /// Each archetype ends its own tree, even under one group, the archetypes added in their
    /// order.
    #[test]
    fn two_archetypes_each_end_their_tree() -> Result<(), EcsError> {
        each_ends_its_tree((1, 7), (4, 7), |a, b| a.0 == b.0)
    }

    /// Five chunks of the archetype and group `first`, then eight of `second`: the sum is the
    /// one where each run of leaves `same` keeps together ends its own tree, never the one tree
    /// of all the leaves, which differs from it.
    fn each_ends_its_tree(
        first: (u32, u128),
        second: (u32, u128),
        same: impl Fn(&Leaf, &Leaf) -> bool,
    ) -> Result<(), EcsError> {
        let leaves: Vec<Leaf> = (0..5)
            .map(|chunk| (first.0, first.1, chunk))
            .chain((5..13).map(|chunk| (second.0, second.1, chunk)))
            .collect();
        let wanted = by_levels(&leaves, same);
        let merged = by_levels(&leaves, |_, _| true);
        assert_ne!(wanted.map(f32::to_bits), merged.map(f32::to_bits));
        assert_eq!(reduce(&leaves)?.map(f32::to_bits), wanted.map(f32::to_bits));
        Ok(())
    }

    /// A round past the capacity grows the sum once, and every block of it counts; a block
    /// past the round is refused.
    #[test]
    fn a_round_past_the_capacity_grows() -> Result<(), EcsError> {
        let mut sum = ReduceInOrder::<f32>::with_capacity(2);
        sum.begin(5)?;
        assert_eq!(sum.cases.capacity(), 5);
        // Each block adds its own amount: a block lost changes the sum.
        for (block, value) in (0_u32..).zip([1.0, 2.0, 3.0, 4.0, 5.0]) {
            sum.write_block(block, ArchetypeId(0), 0, block, &mut [value])?;
        }
        assert_eq!(
            sum.write_block(5, ArchetypeId(0), 0, 5, &mut [1.0]),
            Err(EcsError::NoSuchRow)
        );
        assert_eq!(sum.finish(), Ok(Some(15.0)));
        Ok(())
    }

    /// `finish` closes the round: a second `finish` without a new `begin` is refused, never
    /// the sum of the round before, and the round after counts again.
    #[test]
    fn a_second_finish_without_a_round_is_refused() -> Result<(), EcsError> {
        let mut sum = ReduceInOrder::<f32>::with_capacity(2);
        sum.begin(2)?;
        sum.write_block(0, ArchetypeId(0), 0, 0, &mut [1.0])?;
        sum.write_block(1, ArchetypeId(0), 0, 1, &mut [2.0])?;
        assert_eq!(sum.finish(), Ok(Some(3.0)));
        assert_eq!(sum.finish(), Err(EcsError::NoSuchRow));
        sum.begin(1)?;
        sum.write_block(0, ArchetypeId(0), 0, 0, &mut [4.0])?;
        assert_eq!(sum.finish(), Ok(Some(4.0)));
        Ok(())
    }

    /// A round smaller than the capacity: a block past the round is refused by the bound of
    /// the round, though the capacity holds its case.
    #[test]
    fn a_block_past_a_round_under_the_capacity_is_refused() -> Result<(), EcsError> {
        let mut sum = ReduceInOrder::<f32>::with_capacity(8);
        sum.begin(5)?;
        assert_eq!(sum.cases.capacity(), 8);
        assert_eq!(
            sum.write_block(5, ArchetypeId(0), 0, 5, &mut [1.0]),
            Err(EcsError::NoSuchRow)
        );
        for block in 0_u32..5 {
            sum.write_block(block, ArchetypeId(0), 0, block, &mut [1.0])?;
        }
        assert_eq!(sum.finish(), Ok(Some(5.0)));
        Ok(())
    }

    /// A block written while its case is still borrowed is refused, never a wait.
    #[test]
    fn a_block_written_on_a_case_borrowed_is_refused() -> Result<(), EcsError> {
        let mut sum = ReduceInOrder::<f32>::with_capacity(2);
        sum.begin(2)?;
        let held = sum.cases.read_in_order().nth(1);
        assert!(held.is_some());
        assert_eq!(
            sum.write_block(1, ArchetypeId(0), 0, 1, &mut [1.0]),
            Err(EcsError::Busy)
        );
        drop(held);
        sum.write_block(0, ArchetypeId(0), 0, 0, &mut [1.0])?;
        sum.write_block(1, ArchetypeId(0), 0, 1, &mut [1.0])?;
        assert_eq!(sum.finish(), Ok(Some(2.0)));
        Ok(())
    }

    /// A block of the round that no batch wrote is a hole in the tree: refused, never counted
    /// as empty, wherever it sits.
    #[test]
    fn a_block_not_written_is_refused() -> Result<(), EcsError> {
        // The blocks written sit in group 1, at ranks 10 to 12; a case never written holds the
        // node of no block (group 0, rank 0).
        for forgotten in 0_u32..3 {
            let mut sum = ReduceInOrder::<f32>::with_capacity(3);
            sum.begin(3)?;
            for block in (0_u32..3).filter(|&block| block != forgotten) {
                sum.write_block(block, ArchetypeId(0), 1, 10 + block, &mut [1.5, 0.25])?;
            }
            assert_eq!(sum.finish(), Err(EcsError::NoSuchRow), "block {forgotten}");
        }
        // A round after a whole one: the case of the block not written keeps the node the
        // round before wrote there, in its place in the tree, so the order of the couples and
        // of the ranks never refuses it and the check of the hole alone speaks.
        for forgotten in 0_u32..3 {
            let mut sum = ReduceInOrder::<f32>::with_capacity(3);
            sum.begin(3)?;
            for block in 0_u32..3 {
                sum.write_block(block, ArchetypeId(0), 1, 10 + block, &mut [1.5, 0.25])?;
            }
            assert_eq!(sum.finish(), Ok(Some(5.25)));
            sum.begin(3)?;
            for block in (0_u32..3).filter(|&block| block != forgotten) {
                sum.write_block(block, ArchetypeId(0), 1, 10 + block, &mut [1.5, 0.25])?;
            }
            assert_eq!(
                sum.finish(),
                Err(EcsError::NoSuchRow),
                "block {forgotten}, second round"
            );
        }
        // A block where no row counted writes its node, absent: not a hole.
        let mut sum = ReduceInOrder::<f32>::with_capacity(2);
        sum.begin(2)?;
        sum.write_block(0, ArchetypeId(0), 0, 0, &mut [2.0])?;
        sum.write_block(1, ArchetypeId(0), 0, 1, &mut [])?;
        assert_eq!(sum.finish(), Ok(Some(2.0)));
        Ok(())
    }
}
