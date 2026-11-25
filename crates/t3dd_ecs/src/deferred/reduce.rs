//! A sum of floats that enters the world, the same to the bit for any size of chunk, any count
//! of workers and any cutting (docs/design/ecs.md §3.8, Q-ECS11): a sum by pairs aligned on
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
    /// The nodes of one group, ended level by level: its room kept.
    level: Vec<Option<V>>,
}

impl<V: PairwiseSum> ReduceInOrder<V> {
    /// A sum for plans of `blocks` blocks at most; it grows past them, off the steady state.
    pub fn with_capacity(blocks: u32) -> Self {
        Self {
            cases: BlockOutput::with_capacity(blocks, BlockNode::default),
            level: Vec::with_capacity(usize::try_from(blocks).unwrap_or(0)),
        }
    }

    /// Starts a round of `blocks` blocks, at the plan of the node that sums: grows once past
    /// the capacity.
    pub fn begin(&mut self, blocks: u32) -> Result<(), EcsError> {
        if self.cases.capacity() < blocks {
            self.cases.grow(blocks, BlockNode::default);
            self.level.reserve(
                usize::try_from(blocks)
                    .unwrap_or(0)
                    .saturating_sub(self.level.len()),
            );
        }
        self.cases.begin(blocks).map_err(output_error)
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
    /// blocks, added by pairs level by level, then the groups and the archetypes in their
    /// order. `None` when no row counted.
    pub fn finish(&mut self) -> Option<V> {
        let Self { cases, level } = self;
        let mut total: Option<V> = None;
        let mut current: Option<(u32, u128)> = None;
        level.clear();
        for case in cases.read_in_order() {
            let Some(node) = case.value().copied().filter(|_| case.written) else {
                continue;
            };
            if current != Some((node.archetype, node.group)) {
                total = add_present(total, end_group(level));
                current = Some((node.archetype, node.group));
            }
            let chunk = usize::try_from(node.chunk).unwrap_or(usize::MAX);
            while level.len() < chunk {
                level.push(None);
            }
            level.push(node.value);
        }
        add_present(total, end_group(level))
    }
}

/// The error of an output ranged by block, in the world's terms.
fn output_error(error: OutputError) -> EcsError {
    match error {
        OutputError::NeedsGrowth { .. } => EcsError::Full,
        OutputError::Busy => EcsError::Busy,
        OutputError::OutOfRange { .. } => EcsError::NoSuchRow,
    }
}

/// The sum of the nodes of one group, by pairs level by level; the nodes are emptied.
fn end_group<V: PairwiseSum>(level: &mut Vec<Option<V>>) -> Option<V> {
    let total = pairwise_present(level);
    level.clear();
    total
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
    let mut len = values.len();
    while len > 1 {
        let half = len / 2;
        for at in 0..half {
            if let (Some(&left), Some(&right)) = (values.get(2 * at), values.get(2 * at + 1))
                && let Some(slot) = values.get_mut(at)
            {
                *slot = left + right;
            }
        }
        if len % 2 == 1
            && let Some(&last) = values.get(len - 1)
            && let Some(slot) = values.get_mut(half)
        {
            *slot = last;
        }
        len = len.div_ceil(2);
    }
    values.first().copied()
}

/// The same for values of which some are absent: an absent one lets the other pass.
pub fn pairwise_present<V: PairwiseSum>(values: &mut [Option<V>]) -> Option<V> {
    let mut len = values.len();
    while len > 1 {
        let half = len / 2;
        for at in 0..half {
            let left = values.get(2 * at).copied().flatten();
            let right = values.get(2 * at + 1).copied().flatten();
            if let Some(slot) = values.get_mut(at) {
                *slot = add_present(left, right);
            }
        }
        if len % 2 == 1
            && let Some(&last) = values.get(len - 1)
            && let Some(slot) = values.get_mut(half)
        {
            *slot = last;
        }
        len = len.div_ceil(2);
    }
    values.first().copied().flatten()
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
                let block = u32::try_from(block).unwrap_or(u32::MAX);
                sum.write_block(block, ArchetypeId(0), 0, block, &mut chunk.to_vec())?;
            }
            assert_eq!(
                sum.finish().map(f32::to_bits),
                whole.map(f32::to_bits),
                "chunks of {chunk_rows} rows"
            );
        }
        Ok(())
    }
}
