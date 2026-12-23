//! The sub-allocator of the blocks of a device: two levels of free lists (a class per power of
//! two, cut in subdivisions), so that taking and giving back a range cost a constant time and
//! the fragmentation stays bounded. Its ranges are nodes of one array reserved at the opening
//! for every range the device can hold (two per resource it can hold, one per block): taking a
//! range allocates nothing on the processor, and the array is touched only as far as it is
//! used.

use crate::retire::widen;

/// Fixed (structure): the subdivisions of a class of a power of two, as a power of two: sixteen
/// lists per class, a range at most 1/16 larger than the one asked.
const SUBDIVISION_BITS: u32 = 4;
/// Fixed (structure): the subdivisions of a class.
const SUBDIVISIONS: usize = 1 << SUBDIVISION_BITS;
/// Fixed (structure): the classes of a power of two a 64-bit size falls in.
const CLASSES: usize = u64::BITS as usize;
/// Fixed (structure): the mark of « no node ».
const NONE: u32 = u32::MAX;
/// Fixed (structure): the nodes a range taken may add, its padding and its rest.
const SPLIT_NODES: usize = 2;

/// A range of a block: taken, or free in its list.
#[derive(Clone, Copy, Debug)]
struct Node {
    offset: u64,
    bytes: u64,
    block: u32,
    free: bool,
    /// Raised at each take of the node as a range: a range given back, or the range of an
    /// owner before, never matches the node again.
    generation: u32,
    /// The ranges before and after it in the block.
    previous: u32,
    next: u32,
    /// Its neighbours in its free list, or in the list of nodes to take again.
    previous_free: u32,
    next_free: u32,
}

/// The free lists of one block, kept once made: a block closed keeps them for the next block
/// of its number, so that a block opens again without allocating.
#[derive(Clone, Debug)]
pub(crate) struct Lists {
    open: bool,
    classes: u64,
    subdivisions: [u16; CLASSES],
    heads: [[u32; SUBDIVISIONS]; CLASSES],
    bytes: u64,
    /// The bytes of its free ranges.
    free_bytes: u64,
}

/// A range taken: what gives it back.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) struct Range {
    /// The block.
    pub(crate) block: u32,
    /// Its offset in the block.
    pub(crate) offset: u64,
    node: u32,
    generation: u32,
}

impl Range {
    /// The number of its node, below the nodes the sub-allocator was made for: a range taken
    /// has its own until it is given back.
    pub(crate) fn node(&self) -> u32 {
        self.node
    }
}

/// The ranges of every block of a device.
#[derive(Debug)]
pub(crate) struct SubAllocator {
    nodes: Vec<Node>,
    /// The nodes given back, to take again first, and their count.
    spare: u32,
    spares: usize,
    /// The free lists of each number of block, made the first time a block of that number
    /// opens, outside the lock of the blocks, and kept.
    blocks: Vec<Option<Box<Lists>>>,
}

impl Lists {
    /// The lists of a block, empty and closed: made off the lock, given to `open_block`.
    pub(crate) fn new() -> Box<Self> {
        Box::new(Self::closed())
    }

    /// The lists of a block, empty and closed.
    const fn closed() -> Self {
        Self {
            open: false,
            classes: 0,
            subdivisions: [0; CLASSES],
            heads: [[NONE; SUBDIVISIONS]; CLASSES],
            bytes: 0,
            free_bytes: 0,
        }
    }
}

/// The class and the subdivision of a range of `bytes`, not zero.
fn class_of(bytes: u64) -> (usize, usize) {
    let class = bytes.ilog2();
    let subdivision = if class >= SUBDIVISION_BITS {
        bytes >> (class - SUBDIVISION_BITS)
    } else {
        bytes << (SUBDIVISION_BITS - class)
    };
    (
        usize::try_from(class).unwrap_or(0),
        usize::try_from(subdivision).unwrap_or(0) & (SUBDIVISIONS - 1),
    )
}

/// The first class and subdivision whose every range holds `bytes`: `bytes` rounded up to the
/// next boundary of a subdivision.
fn class_holding(bytes: u64) -> Option<(usize, usize)> {
    let class = bytes.ilog2();
    let rounded = if class >= SUBDIVISION_BITS {
        bytes.checked_add((1 << (class - SUBDIVISION_BITS)) - 1)?
    } else {
        bytes
    };
    Some(class_of(rounded))
}

/// The class and subdivision a take of `bytes` aligned on `align` (a power of two, at least
/// one) asks: room for any padding the alignment may need, rounded up as the lists round.
fn class_asked(bytes: u64, align: u64) -> Option<(usize, usize)> {
    bytes.checked_add(align - 1).and_then(class_holding)
}

impl SubAllocator {
    /// A sub-allocator for at most `blocks` blocks and `nodes` ranges, reserved now.
    pub(crate) fn new(blocks: u32, nodes: u32) -> Self {
        Self {
            nodes: Vec::with_capacity(widen(nodes)),
            spare: NONE,
            spares: 0,
            blocks: (0..blocks).map(|_| None).collect(),
        }
    }

    /// A node for a range, the spare ones first; `None` when every node is in use.
    fn take_node(&mut self, node: Node) -> Option<u32> {
        if self.spare != NONE {
            let index = self.spare;
            let slot = &mut self.nodes[widen(index)];
            self.spare = slot.next_free;
            // The generation stays with the node, so that a range of an owner before never
            // matches it again.
            *slot = Node {
                generation: slot.generation,
                ..node
            };
            self.spares -= 1;
            return Some(index);
        }
        if self.nodes.len() == self.nodes.capacity() {
            return None;
        }
        let index = u32::try_from(self.nodes.len()).ok()?;
        self.nodes.push(node);
        Some(index)
    }

    /// Gives the node `index` back.
    fn give_node(&mut self, index: u32) {
        self.nodes[widen(index)].next_free = self.spare;
        self.spare = index;
        self.spares += 1;
    }

    /// The nodes it was made for.
    pub(crate) fn node_capacity(&self) -> u32 {
        t3dd_base::saturated_u32(self.nodes.capacity())
    }

    /// Whether `count` nodes can be taken now.
    fn nodes_left(&self, count: usize) -> bool {
        self.spares + (self.nodes.capacity() - self.nodes.len()) >= count
    }

    /// Whether a block of the number `block` has no lists yet: `open_block` needs them given.
    pub(crate) fn needs_lists(&self, block: u32) -> bool {
        matches!(self.blocks.get(widen(block)), Some(None))
    }

    /// Whether a take of `bytes` aligned on `align` finds its room in an empty block of
    /// `block_bytes`: its one free range starts at zero, on every alignment, and needs no padding.
    pub(crate) fn empty_block_holds(block_bytes: u64, bytes: u64, align: u64) -> bool {
        bytes > 0 && bytes <= block_bytes && align.is_power_of_two()
    }

    /// The lists of the open block `block`.
    fn open_lists(&self, block: u32) -> Option<&Lists> {
        match self.blocks.get(widen(block)) {
            Some(Some(lists)) if lists.open => Some(lists),
            _ => None,
        }
    }

    /// Opens the block `block` of `bytes`, one free range, on the lists it kept or on `lists`
    /// when it has none yet; false when its number is past the blocks reserved, when it has no
    /// lists, or when no node is left.
    pub(crate) fn open_block(&mut self, block: u32, bytes: u64, lists: Option<Box<Lists>>) -> bool {
        if bytes == 0 || widen(block) >= self.blocks.len() {
            return false;
        }
        let place = &mut self.blocks[widen(block)];
        if place.is_none() {
            *place = lists;
        }
        let Some(kept) = place.as_deref_mut() else {
            return false;
        };
        if kept.open {
            return false;
        }
        let Some(node) = self.take_node(Node {
            offset: 0,
            bytes,
            block,
            free: true,
            generation: 0,
            previous: NONE,
            next: NONE,
            previous_free: NONE,
            next_free: NONE,
        }) else {
            return false;
        };
        if let Some(Some(kept)) = self.blocks.get_mut(widen(block)) {
            **kept = Lists {
                open: true,
                bytes,
                ..Lists::closed()
            };
        }
        self.insert_free(node);
        true
    }

    /// Closes the block `block`, empty: its one free range given back, its lists kept for the
    /// next block of its number.
    pub(crate) fn close_block(&mut self, block: u32) {
        let Some(lists) = self.open_lists(block) else {
            return;
        };
        if lists.free_bytes != lists.bytes {
            return;
        }
        // The one free range of an empty block, found by the two bit searches of a take
        // rather than a walk of every head of its lists.
        if let Some(node) = self.find_free(block, 0, 0) {
            self.remove_free(node);
            self.give_node(node);
        }
        if let Some(Some(kept)) = self.blocks.get_mut(widen(block)) {
            kept.open = false;
        }
    }

    /// Whether the block `block` is open and holds no range taken.
    pub(crate) fn is_empty(&self, block: u32) -> bool {
        self.open_lists(block)
            .is_some_and(|lists| lists.free_bytes == lists.bytes)
    }

    /// The bytes taken in the block `block`.
    pub(crate) fn taken_bytes(&self, block: u32) -> u64 {
        self.open_lists(block)
            .map_or(0, |lists| lists.bytes - lists.free_bytes)
    }

    /// Takes `bytes` aligned on `align` (a power of two) in the block `block`: a constant time,
    /// no allocation. `None` when no free range of the block holds it, or no node is left.
    pub(crate) fn take(&mut self, block: u32, bytes: u64, align: u64) -> Option<Range> {
        // A padding before the range and a rest after it may each take a node.
        if bytes == 0 || !align.is_power_of_two() || !self.nodes_left(SPLIT_NODES) {
            return None;
        }
        let node = class_asked(bytes, align)
            .and_then(|(class, subdivision)| self.find_free(block, class, subdivision))
            .or_else(|| self.find_fitting(block, bytes, align))?;
        self.remove_free(node);
        let found = self.nodes[widen(node)];
        let aligned = found.offset.checked_add(align - 1)? & !(align - 1);
        let before = aligned - found.offset;
        // The padding before the range, then what is left after it, become free ranges of
        // their own.
        let taken = if before > 0 {
            self.split(node, before)?
        } else {
            node
        };
        let rest = self.nodes[widen(taken)].bytes - bytes;
        if rest > 0 {
            let after = self.split(taken, bytes)?;
            self.insert_free(after);
        }
        if before > 0 {
            self.insert_free(node);
        }
        let entry = &mut self.nodes[widen(taken)];
        entry.free = false;
        entry.generation = entry.generation.wrapping_add(1);
        Some(Range {
            block,
            offset: aligned,
            node: taken,
            generation: entry.generation,
        })
    }

    /// Whether `range` is taken now, by the owner it was given to: one comparison of its node.
    pub(crate) fn holds(&self, range: Range) -> bool {
        self.nodes.get(widen(range.node)).is_some_and(|node| {
            !node.free
                && node.generation == range.generation
                && node.offset == range.offset
                && node.block == range.block
        })
    }

    /// Cuts the node `node` at `bytes`: it keeps its first `bytes`, a new node after it takes
    /// the rest. Neither is in a free list.
    fn split(&mut self, node: u32, bytes: u64) -> Option<u32> {
        let cut = self.nodes[widen(node)];
        let after = self.take_node(Node {
            offset: cut.offset + bytes,
            bytes: cut.bytes - bytes,
            block: cut.block,
            free: true,
            generation: 0,
            previous: node,
            next: cut.next,
            previous_free: NONE,
            next_free: NONE,
        })?;
        if cut.next != NONE {
            self.nodes[widen(cut.next)].previous = after;
        }
        let first = &mut self.nodes[widen(node)];
        first.bytes = bytes;
        first.next = after;
        Some(after)
    }

    /// Gives `range` back, merged with the free ranges beside it; false, and nothing changed,
    /// for a range not taken now (given back already, or taken again by another since).
    pub(crate) fn give(&mut self, range: Range) -> bool {
        if !self.holds(range) {
            return false;
        }
        let mut node = range.node;
        let given = self.nodes[widen(node)];
        self.nodes[widen(node)].free = true;
        if given.next != NONE && self.nodes[widen(given.next)].free {
            let next = given.next;
            self.remove_free(next);
            self.merge(node, next);
        }
        let previous = self.nodes[widen(node)].previous;
        if previous != NONE && self.nodes[widen(previous)].free {
            self.remove_free(previous);
            self.merge(previous, node);
            node = previous;
        }
        self.insert_free(node);
        true
    }

    /// Merges `second`, right after `first`, into `first`.
    fn merge(&mut self, first: u32, second: u32) {
        let gone = self.nodes[widen(second)];
        if gone.next != NONE {
            self.nodes[widen(gone.next)].previous = first;
        }
        let kept = &mut self.nodes[widen(first)];
        kept.bytes += gone.bytes;
        kept.next = gone.next;
        self.give_node(second);
    }

    /// The first free node of the block `block` in the class `class` and subdivision
    /// `subdivision` or above: two bit searches.
    fn find_free(&self, block: u32, class: usize, subdivision: usize) -> Option<u32> {
        let lists = self.open_lists(block)?;
        let above = u32::try_from(subdivision).ok()?;
        let in_class =
            u32::from(lists.subdivisions[class]) & u32::MAX.checked_shl(above).unwrap_or(0);
        let (class, subdivisions) = if in_class != 0 {
            (class, in_class)
        } else {
            let next = u32::try_from(class + 1).ok()?;
            let classes = lists.classes & u64::MAX.checked_shl(next).unwrap_or(0);
            if classes == 0 {
                return None;
            }
            let class = usize::try_from(classes.trailing_zeros()).ok()?;
            (class, u32::from(lists.subdivisions[class]))
        };
        let subdivision = usize::try_from(subdivisions.trailing_zeros()).ok()?;
        let head = lists.heads[class][subdivision];
        (head != NONE).then_some(head)
    }

    /// A free node of the block `block` that holds `bytes` aligned on `align` without the room the
    /// lists ask for any padding and any rounding: the last range of a block cut in ranges of its
    /// alignment has none to spare. The heads of two lists read, a constant time.
    #[cold]
    fn find_fitting(&self, block: u32, bytes: u64, align: u64) -> Option<u32> {
        let fits = |node: &u32| {
            let free = self.nodes[widen(*node)];
            let aligned = free.offset.checked_next_multiple_of(align);
            aligned
                .and_then(|start| start.checked_add(bytes))
                .is_some_and(|end| end <= free.offset + free.bytes)
        };
        [class_holding(bytes), Some(class_of(bytes))]
            .into_iter()
            .flatten()
            .filter_map(|(class, subdivision)| self.find_free(block, class, subdivision))
            .find(fits)
    }

    /// Puts the free node `node` at the head of its list.
    fn insert_free(&mut self, node: u32) {
        let entry = self.nodes[widen(node)];
        let (class, subdivision) = class_of(entry.bytes);
        let Some(Some(lists)) = self.blocks.get_mut(widen(entry.block)) else {
            return;
        };
        let head = lists.heads[class][subdivision];
        lists.heads[class][subdivision] = node;
        lists.classes |= 1 << class;
        lists.subdivisions[class] |= 1 << subdivision;
        lists.free_bytes += entry.bytes;
        if head != NONE {
            self.nodes[widen(head)].previous_free = node;
        }
        let entry = &mut self.nodes[widen(node)];
        entry.free = true;
        entry.previous_free = NONE;
        entry.next_free = head;
    }

    /// Takes the free node `node` out of its list.
    fn remove_free(&mut self, node: u32) {
        let entry = self.nodes[widen(node)];
        let (class, subdivision) = class_of(entry.bytes);
        if entry.previous_free != NONE {
            self.nodes[widen(entry.previous_free)].next_free = entry.next_free;
        }
        if entry.next_free != NONE {
            self.nodes[widen(entry.next_free)].previous_free = entry.previous_free;
        }
        let Some(Some(lists)) = self.blocks.get_mut(widen(entry.block)) else {
            return;
        };
        if lists.heads[class][subdivision] == node {
            lists.heads[class][subdivision] = entry.next_free;
            if entry.next_free == NONE {
                lists.subdivisions[class] &= !(1 << subdivision);
                if lists.subdivisions[class] == 0 {
                    lists.classes &= !(1 << class);
                }
            }
        }
        lists.free_bytes -= entry.bytes;
        let entry = &mut self.nodes[widen(node)];
        entry.previous_free = NONE;
        entry.next_free = NONE;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_are_aligned_disjoint_and_merge_back() {
        let mut ranges = SubAllocator::new(2, 64);
        assert!(ranges.open_block(0, 1 << 20, Some(Lists::new())));
        let a = ranges
            .take(0, 1000, 256)
            .unwrap_or_else(|| panic!("a range"));
        let b = ranges
            .take(0, 3000, 4096)
            .unwrap_or_else(|| panic!("a range"));
        let c = ranges.take(0, 10, 1).unwrap_or_else(|| panic!("a range"));
        for range in [a, b] {
            assert_eq!(range.offset % 256, 0);
        }
        assert_eq!(b.offset % 4096, 0);
        let mut spans = [(a.offset, 1000), (b.offset, 3000), (c.offset, 10)];
        spans.sort_unstable();
        for pair in spans.windows(2) {
            assert!(pair[0].0 + pair[0].1 <= pair[1].0, "{spans:?}");
        }
        assert!(!ranges.is_empty(0));
        for range in [b, a, c] {
            assert!(ranges.give(range));
        }
        assert!(ranges.is_empty(0));
        let whole = ranges
            .take(0, 1 << 20, 1)
            .unwrap_or_else(|| panic!("a range"));
        assert_eq!(whole.offset, 0);
        assert!(ranges.take(0, 1, 1).is_none());
    }

    /// A block cut whole in ranges of its alignment gives the last one too, and a block of one range
    /// gives it. Fault seen failing: the room of a padding asked of a free range aligned already, the
    /// last range of every buffer of ranges refused.
    #[test]
    fn a_block_gives_its_last_aligned_range() {
        for (block, bytes, align) in [(4096, 2048, 256), (48, 48, 16), (1040, 1040, 16)] {
            let mut ranges = SubAllocator::new(1, 8);
            assert!(ranges.open_block(0, block, Some(Lists::new())));
            for rank in 0..block / bytes {
                let taken = ranges.take(0, bytes, align);
                assert_eq!(taken.map(|range| range.offset), Some(rank * bytes));
            }
            assert!(ranges.take(0, align, align).is_none());
        }
    }

    #[test]
    fn a_block_too_full_refuses_and_takes_no_node() {
        let mut ranges = SubAllocator::new(1, 8);
        assert!(ranges.needs_lists(0));
        assert!(ranges.open_block(0, 4096, Some(Lists::new())));
        let a = ranges.take(0, 4000, 1).unwrap_or_else(|| panic!("a range"));
        assert!(ranges.take(0, 200, 1).is_none());
        assert!(ranges.give(a));
        ranges.close_block(0);
        assert!(!ranges.is_empty(0));
        // Its lists kept: it opens again without being given new ones.
        assert!(!ranges.needs_lists(0));
        assert!(ranges.open_block(0, 4096, None));
        assert!(ranges.take(0, 4096, 1).is_some());
    }

    /// Fixed (test): the bytes of the block of the tests of closing.
    const CLOSED_BLOCK_BYTES: u64 = 1 << 20;
    /// Fixed (test): the nodes of the sub-allocator of those tests: one per block and two per
    /// range taken.
    const CLOSING_NODES: u32 = 5;

    #[test]
    fn a_closed_block_gives_its_one_range_back() {
        let mut ranges = SubAllocator::new(1, CLOSING_NODES);
        assert!(ranges.open_block(0, CLOSED_BLOCK_BYTES, Some(Lists::new())));
        // More rounds than nodes: a node a closing kept would leave the block unopenable.
        for _ in 0..CLOSING_NODES * 2 {
            let a = ranges
                .take(0, 1000, 256)
                .unwrap_or_else(|| panic!("a range"));
            let b = ranges.take(0, 3000, 1).unwrap_or_else(|| panic!("a range"));
            assert!(ranges.give(b) && ranges.give(a));
            ranges.close_block(0);
            assert!(!ranges.is_empty(0), "closed");
            assert!(ranges.open_block(0, CLOSED_BLOCK_BYTES, None));
            // Open again, whole: its one free range is the block.
            assert!(ranges.is_empty(0));
            let whole = ranges
                .take(0, CLOSED_BLOCK_BYTES, 1)
                .unwrap_or_else(|| panic!("the whole block"));
            assert_eq!(whole.offset, 0);
            assert!(ranges.give(whole));
        }
    }

    #[test]
    fn a_block_number_makes_its_lists_once() {
        let mut ranges = SubAllocator::new(1, CLOSING_NODES);
        // The first opening of its number takes lists, made by the caller off the lock.
        assert!(ranges.needs_lists(0));
        assert!(ranges.open_block(
            0,
            CLOSED_BLOCK_BYTES,
            ranges.needs_lists(0).then(Lists::new)
        ));
        ranges.close_block(0);
        // Opened again: its lists kept, nothing allocated.
        let mut opened = false;
        let counted = t3dd_base::test_support::allocations_of!(|| {
            let lists = ranges.needs_lists(0).then(Lists::new);
            opened = ranges.open_block(0, CLOSED_BLOCK_BYTES, lists);
        });
        assert!(opened);
        assert_eq!(counted, 0);
    }

    #[test]
    fn an_empty_block_holds_what_a_take_finds_in_it() {
        // A size that is no power of two, as a block set by hand may be.
        let block = 5_000_000;
        for align in [1, 256, 4096] {
            for bytes in [1, 4_096, 4_500_000, 4_700_000, 4_999_000, block] {
                let mut ranges = SubAllocator::new(1, 4);
                assert!(ranges.open_block(0, block, Some(Lists::new())));
                assert_eq!(
                    SubAllocator::empty_block_holds(block, bytes, align),
                    ranges.take(0, bytes, align).is_some(),
                    "{bytes} bytes aligned on {align}"
                );
            }
        }
    }
}
