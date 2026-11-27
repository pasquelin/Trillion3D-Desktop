//! The queues, the rings, the small containers and the lookups of names allocate nothing
//! once created: counted per thread, so that the other tests running meanwhile do not count.

use core::hash::BuildHasher;
use core::num::NonZeroUsize;

use t3dd_collections::{
    BitSet, BoundedQueue, ContentHasher, FastHash, FastMap, FixedRecord, InlineVec, NameError,
    RingRead, SequencedRing, SpscRing, find_name, intern, name_text,
};

/// Counts the allocations `work` makes on this thread.
fn allocations(work: impl FnOnce()) -> u64 {
    allocation_counter::measure(work).count_total
}

/// The counter sees an allocation: a count of zero below means something.
#[test]
fn the_counter_sees_an_allocation() {
    assert_eq!(
        allocations(|| drop(std::hint::black_box(Box::new(1_u64)))),
        1
    );
}

fn capacity(slots: usize) -> NonZeroUsize {
    NonZeroUsize::new(slots).unwrap_or(NonZeroUsize::MIN)
}

/// A million messages through the bounded queue, by blocks that fill it.
#[test]
fn a_bounded_queue_moves_a_million_messages_without_allocating() {
    const MESSAGES: u64 = 1_000_000;
    const SLOTS: u64 = 1024;
    let queue = BoundedQueue::new(capacity(SLOTS as usize));
    let mut sum = 0;
    let counted = allocations(|| {
        let mut sent = 0;
        while sent < MESSAGES {
            while sent < MESSAGES && queue.push(sent).is_ok() {
                sent += 1;
            }
            while let Some(value) = queue.pop() {
                sum += value;
            }
        }
    });
    assert_eq!(counted, 0);
    assert_eq!(sum, MESSAGES * (MESSAGES - 1) / 2);
}

#[test]
fn a_ring_of_one_producer_allocates_nothing() {
    let (mut ring, mut consumer) = SpscRing::new(capacity(256));
    let mut sum = 0_u64;
    let counted = allocations(|| {
        for round in 0..1000_u64 {
            while ring.push(round).is_ok() {}
            while let Some(value) = consumer.pop() {
                sum += value;
            }
        }
    });
    assert_eq!(counted, 0);
    assert_eq!(sum, 256 * 999 * 1000 / 2);
}

/// A record of the size of the log's: 16 words.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Wide([u64; 16]);

impl FixedRecord for Wide {
    const WORDS: usize = 16;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        out.copy_from_slice(&self.0);
    }

    fn from_words(words: &[u64]) -> Self {
        let mut record = [0; 16];
        record.copy_from_slice(words);
        Self(record)
    }
}

#[test]
fn a_ring_of_numbered_reads_allocates_nothing() {
    let mut ring = SequencedRing::<Wide>::new(capacity(1024));
    let reader = ring.reader();
    let mut seen = 0_u64;
    let counted = allocations(|| {
        let mut last = 0;
        for round in 0..100_u64 {
            for at in 0..512 {
                ring.push(Wide([round * 512 + at; 16]));
            }
            last = reader
                .read_after(last, |sequence, record| {
                    seen += 1;
                    assert_eq!(record.0[15] + 1, sequence);
                })
                .last;
            assert!(matches!(reader.get(last), RingRead::Record(_)));
        }
    });
    assert_eq!(counted, 0);
    assert_eq!(seen, 100 * 512);
}

#[test]
fn small_containers_allocate_nothing_within_their_room() {
    let mut bits = BitSet::with_capacity(4096);
    let mut other = BitSet::with_capacity(4096);
    let mut inline: InlineVec<u64, 8> = InlineVec::new();
    let counted = allocations(|| {
        for bit in (0..4096).step_by(3) {
            bits.insert(bit);
            other.insert(bit / 2);
        }
        bits.union_with(&other);
        bits.intersect_with(&other);
        std::hint::black_box(bits.iter().sum::<usize>());
        bits.clear();
        for value in 0..20 {
            if inline.push(value).is_err() {
                inline.clear();
            }
        }
        std::hint::black_box(inline.as_slice());
    });
    assert_eq!(counted, 0);
}

#[test]
fn a_content_hash_in_pieces_allocates_nothing() {
    let piece = [7_u8; 4096];
    let mut hashes = Vec::with_capacity(1);
    let counted = allocations(|| {
        let mut hasher = ContentHasher::new();
        for _ in 0..256 {
            hasher.update(&piece);
        }
        hashes.push(hasher.finish());
    });
    assert_eq!(counted, 0);
    assert_eq!(hashes.len(), 1);
}

#[test]
fn reading_names_and_tables_allocates_nothing() -> Result<(), NameError> {
    let id = intern("test.no_allocation.name")?;
    let mut table: FastMap<u64, u64> = FastMap::with_capacity_and_hasher(1024, FastHash::default());
    let counted = allocations(|| {
        for _ in 0..1000 {
            std::hint::black_box(name_text(id));
            std::hint::black_box(find_name("test.no_allocation.name"));
            std::hint::black_box(find_name("test.no_allocation.absent"));
        }
        for key in 0..512 {
            table.insert(key, key);
        }
        std::hint::black_box(FastHash::default().hash_one(table.get(&7)));
    });
    assert_eq!(counted, 0);
    Ok(())
}
