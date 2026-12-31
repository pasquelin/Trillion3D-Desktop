//! The kernels on the card, each result compared with the calculation on the processor
//! (`reference`): the package of the sealed test shaders the tooling makes
//! (`dev.test_shaders.generate`, which compiles `tests/shaders/kernels.slang` with the test shaders),
//! verified for real under the key of the build, its artifact of the kernels made into their
//! pipelines on a device of Metal. Each test is ignored by default and run by the step
//! `sealed-draw` of `tools/check.sh`; without the package or without an adapter at the floor it
//! says it is skipped, never fails; a package asked for whose files cannot be read fails it.
//!
//! The data are drawn by a fixed sequence, the same at each run; no test reads the clock: a wait
//! is bounded by `TEST_WAIT_LIMIT`, which only a hang reaches.

use core::num::NonZeroU32;

use t3dd_base::test_support::{Draws, TEST_WAIT_LIMIT};
use t3dd_collections::intern;
use t3dd_gpu::conformance::{COPY_TO_COMPUTE, SealedPackage, ServedCard};
use t3dd_gpu::{BindIndex, BufferId, PassRecorder, SealedArtifact};

use crate::format::{DRAW_WORDS, RECORD_WORDS, TILE_ITEMS};
use crate::reference;
use crate::{
    CompactBuffers, CompactPlan, CompactRule, ItemCount, Kernel, KernelPipelines, ScanBuffers,
    ScanPlan, SortBuffers, SortPlan, Sorted, check_limits, pipeline_desc, record_compaction,
    record_encoding, record_scan, record_sort,
};

/// Fixed (format): the artifact the seal compiles from `tests/shaders/kernels.slang`.
const KERNELS: &str = "kernels";
/// Fixed (test): the bytes of one upload or one reading back, under the least region of the
/// upload ring (`gpu.upload.bytes_per_image`, 1 MiB at least).
const CHUNK_BYTES: u32 = 1 << 18;
/// Fixed (format): the bytes of a word.
const WORD_BYTES: u64 = 4;

/// `count` words, each `shape` of a word `draws` gives.
fn words(draws: &mut Draws, count: u32, shape: impl Fn(u32) -> u32) -> Vec<u32> {
    (0..count).map(|_| shape(word(draws))).collect()
}

/// The next word of `draws`: the high half of its number.
fn word(draws: &mut Draws) -> u32 {
    u32::try_from(draws.number() >> u32::BITS).unwrap_or(u32::MAX)
}

/// A device of Metal with the pipelines of the kernels: the buffers made go with the device.
struct KernelCard {
    card: ServedCard,
    pipelines: KernelPipelines,
}

impl KernelCard {
    /// `None`, said "skipped", without an adapter at the floor or without the package.
    fn open() -> Option<Self> {
        let card = ServedCard::for_a_test(
            &t3dd_gpu_metal::REALIZATION,
            "test.gpu_kernels",
            CHUNK_BYTES,
            TEST_WAIT_LIMIT,
        )?;
        let package = SealedPackage::for_a_test()?;
        let limits = card.device().capabilities().profile().limits;
        assert_eq!(check_limits(&limits), Ok(()), "the device runs the kernels");
        let pipelines = Self::pipelines(&card, &package);
        Some(Self { card, pipelines })
    }

    /// The pipeline of each kernel, made now.
    fn pipelines(card: &ServedCard, package: &SealedPackage) -> KernelPipelines {
        let verified = package.verified(card.device()).unwrap_or_else(|error| {
            panic!("the package verifies under the key of the build: {error:?}")
        });
        let (bytes, index) = package
            .artifact(KERNELS)
            .unwrap_or_else(|fault| panic!("{fault}"));
        KernelPipelines::new(Kernel::ALL.map(|kernel| {
            let entry = intern(kernel.function())
                .unwrap_or_else(|error| panic!("the name of a function: {error:?}"));
            let artifact = SealedArtifact {
                bytes: &bytes,
                package: &verified,
                index,
            };
            card.pipeline(&pipeline_desc(artifact, entry, entry, card.account()))
                .unwrap_or_else(|error| panic!("{kernel:?}: {error}"))
        }))
    }

    /// A buffer of `words` words the kernels read and write, resident, and its case.
    fn buffer(&self, words: u32) -> (BufferId, BindIndex) {
        self.card
            .buffer(u64::from(words.max(1)) * WORD_BYTES)
            .unwrap_or_else(|error| panic!("a buffer: {error}"))
    }

    /// A buffer of `words`, written.
    fn filled(&self, words: &[u32]) -> (BufferId, BindIndex) {
        let made = self.buffer(t3dd_base::saturated_u32(words.len()));
        self.card
            .write(made.0, bytemuck::cast_slice(words))
            .unwrap_or_else(|error| panic!("the words are written: {error}"));
        made
    }

    /// The first `words` words of `buffer`.
    fn read(&self, buffer: BufferId, words: u32) -> Vec<u32> {
        let read = self
            .card
            .read(buffer, u64::from(words) * WORD_BYTES)
            .unwrap_or_else(|error| panic!("the words are read back: {error}"));
        let words = read.as_chunks::<4>().0.iter();
        words.map(|word| u32::from_le_bytes(*word)).collect()
    }

    /// Runs the kernels `record` records, in one pass of compute after the copies.
    fn run(&self, record: &mut dyn FnMut(&mut PassRecorder<'_>, &KernelPipelines)) {
        self.card
            .compute(&mut |pass| {
                pass.cuts(&[COPY_TO_COMPUTE]);
                record(pass, &self.pipelines);
                Ok(())
            })
            .unwrap_or_else(|error| panic!("the kernels run: {error}"));
    }
}

/// Fixed (test): a scan of more tiles than one round of the spine (256 tiles), the last tile
/// partial.
const LONG_SCAN: u32 = 300 * TILE_ITEMS + 77;

/// `prefix_sum_matches_the_processor` (spec `333-carte-graphique-noyaux-somme-prefixe-et-tri`):
/// the exclusive sum of more than a round of tiles of the spine, words large enough to wrap, is
/// the sum of the processor, item for item, and the total lies at its word of the spine. Fault
/// seen failing: the carry of the spine from one round to the next left out, every sum past the
/// first 256 tiles short.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn prefix_sum_matches_the_processor() {
    let Some(card) = KernelCard::open() else {
        return;
    };
    let items = words(&mut Draws::new(0x9E37_79B9), LONG_SCAN, |word| word >> 4);
    let mut expected = vec![0; items.len()];
    reference::exclusive_scan(&items, None, &mut expected);
    let plan = ScanPlan::new(LONG_SCAN).unwrap_or_else(|error| panic!("{error}"));
    let (source, source_case) = card.filled(&items);
    let (target, target_case) = card.buffer(LONG_SCAN);
    let (spine, spine_case) = card.buffer(plan.spine_words());
    let buffers = ScanBuffers {
        source: source_case,
        target: target_case,
        spine: spine_case,
        heads: None,
    };
    card.run(&mut |pass, pipelines| {
        let recorded = record_scan(
            pass,
            &pipelines.scans(),
            &plan,
            &buffers,
            ItemCount::Capacity,
        );
        assert_eq!(recorded, Ok(()));
    });
    assert!(
        card.read(target, LONG_SCAN) == expected,
        "the sums of the card"
    );
    let total = items
        .iter()
        .fold(0_u32, |sum, item| sum.wrapping_add(*item));
    let total_word = usize::try_from(plan.total_word()).unwrap_or(usize::MAX);
    let spine_words = card.read(spine, plan.spine_words());
    assert_eq!(spine_words.get(total_word), Some(&total), "the total");
    assert_eq!(
        card.read(source, 1),
        [items[0]],
        "the source is left as it was"
    );
}

/// `segmented_prefix_sum_matches_the_processor`: the sum restarts at each start of a segment,
/// in place; with a count written on the card under the capacity, the items past it are left as
/// they are. Fault seen failing: the start of a segment ignored across the boundary of two
/// tiles (the spine told no segment starts in a tile), the first sums of the next tile carrying
/// the segment before.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn segmented_prefix_sum_matches_the_processor() {
    /// Fixed (test): the capacity, five tiles and a part.
    const CAPACITY: u32 = 5 * TILE_ITEMS + 300;
    /// Fixed (test): the items the card counts, under the capacity.
    const COUNTED: u32 = 4 * TILE_ITEMS + 9;
    let Some(card) = KernelCard::open() else {
        return;
    };
    let mut draws = Draws::new(0x2545_F491);
    let items = words(&mut draws, CAPACITY, |word| word & 0xFFFF);
    // One start in about fifty, and one on the first item of a tile.
    let mut heads = words(&mut draws, CAPACITY, |word| u32::from(word % 50 == 0));
    heads[usize::try_from(TILE_ITEMS * 2).unwrap_or(0)] = 1;
    let counted = usize::try_from(COUNTED).unwrap_or(0);
    let mut expected = items.clone();
    reference::exclusive_scan(
        &items[..counted],
        Some(&heads[..counted]),
        &mut expected[..counted],
    );
    let plan = ScanPlan::new(CAPACITY).unwrap_or_else(|error| panic!("{error}"));
    let (values, values_case) = card.filled(&items);
    let (_, heads_case) = card.filled(&heads);
    let (_, spine_case) = card.buffer(plan.spine_words());
    let (_, count_case) = card.filled(&[0, COUNTED]);
    let buffers = ScanBuffers {
        source: values_case,
        target: values_case,
        spine: spine_case,
        heads: Some(heads_case),
    };
    let count = ItemCount::Written {
        buffer: count_case,
        word: 1,
    };
    card.run(&mut |pass, pipelines| {
        assert_eq!(
            record_scan(pass, &pipelines.scans(), &plan, &buffers, count),
            Ok(())
        );
    });
    assert!(
        card.read(values, CAPACITY) == expected,
        "the sums of the card"
    );
}

/// `one_tile_is_summed_by_one_dispatch`: a scan whose items fit in a tile, in place, the count written
/// on the card, reads nothing of the spine, which holds an older content, and leaves the total there;
/// no item at all gives a total of zero. Faults seen failing: the sum before the tile read in a
/// spine nothing wrote; the total left to the dispatch that is not recorded.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn one_tile_is_summed_by_one_dispatch() {
    let Some(card) = KernelCard::open() else {
        return;
    };
    let plan = ScanPlan::new(TILE_ITEMS).unwrap_or_else(|error| panic!("{error}"));
    let items = words(&mut Draws::new(0x51ED_270B), TILE_ITEMS, |word| {
        word & 0xFFFF
    });
    for counted in [TILE_ITEMS - 5, TILE_ITEMS, 1, 0] {
        let kept = usize::try_from(counted).unwrap_or(0);
        let mut expected = items.clone();
        reference::exclusive_scan(&items[..kept], None, &mut expected[..kept]);
        let (values, values_case) = card.filled(&items);
        // The spine of a larger plan, as a caller that sums fewer items than its room gives it.
        let (spine, spine_case) = card.filled(&[0xDEAD_BEEF; 9]);
        let (_, count_case) = card.filled(&[counted]);
        let buffers = ScanBuffers {
            source: values_case,
            target: values_case,
            spine: spine_case,
            heads: None,
        };
        let count = ItemCount::Written {
            buffer: count_case,
            word: 0,
        };
        card.run(&mut |pass, pipelines| {
            assert_eq!(
                record_scan(pass, &pipelines.scans(), &plan, &buffers, count),
                Ok(())
            );
        });
        assert!(
            card.read(values, TILE_ITEMS) == expected,
            "the sums of {counted} items"
        );
        let total: u32 = items[..kept].iter().sum();
        assert_eq!(card.read(spine, plan.total_word() + 1), [total]);
    }
}

/// The keys and values of a sort, the sorted pair of the processor, and the buffers on the card.
fn sorted_on_the_card(
    card: &KernelCard,
    (keys, values): (&[u32], Option<&[u32]>),
    key_bits: u32,
) -> (Sorted, Vec<u32>, Option<Vec<u32>>) {
    let capacity = t3dd_base::saturated_u32(keys.len());
    let plan = SortPlan::new(capacity, key_bits).unwrap_or_else(|error| panic!("{error}"));
    let first = card.filled(keys);
    let second = card.buffer(capacity);
    let value_pair = values.map(|values| (card.filled(values), card.buffer(capacity)));
    let (_, table_case) = card.buffer(plan.table_words());
    let (_, spine_case) = card.buffer(plan.spine_words());
    let buffers = SortBuffers {
        keys: [first.1, second.1],
        values: value_pair.map(|(first, second)| [first.1, second.1]),
        table: table_case,
        spine: spine_case,
    };
    let mut sorted = None;
    card.run(&mut |pass, pipelines| {
        sorted = Some(
            record_sort(pass, pipelines, &plan, &buffers, ItemCount::Capacity)
                .unwrap_or_else(|error| panic!("the sort is recorded: {error:?}")),
        );
    });
    let sorted = sorted.unwrap_or_else(|| panic!("a result"));
    let (keys_buffer, values_buffer) = match sorted {
        Sorted::First => (first.0, value_pair.map(|(first, _)| first.0)),
        Sorted::Second => (second.0, value_pair.map(|(_, second)| second.0)),
    };
    (
        sorted,
        card.read(keys_buffer, capacity),
        values_buffer.map(|buffer| card.read(buffer, capacity)),
    )
}

/// `radix_sort_matches_the_processor`: keys of 24 bits with many equal ones, their rank as their
/// values, sorted on the card in three passes as the stable sort of the processor sorts them:
/// equal keys keep the order of their values; keys of 20 bits under bits that vary, whose last
/// pass reads 4 bits alone; then keys alone of 32 bits in four passes. Faults seen failing: the
/// split of a bit of the local sort placing its ones in the reverse order, the order of equal keys
/// lost; the last pass of the keys of 20 bits sorting the 4 bits above them too.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn radix_sort_matches_the_processor() {
    /// Fixed (test): the keys, three tiles and a part.
    const KEYS: u32 = 3 * TILE_ITEMS + 333;
    let Some(card) = KernelCard::open() else {
        return;
    };
    let mut draws = Draws::new(0x1234_5678);
    // Few distinct keys of 24 bits, so that many are equal; bits above 24 that the sort ignores.
    let keys = words(&mut draws, KEYS, |word| {
        (word & 0xFF00_0000) | ((word % 97) * 0x0001_0101)
    });
    let ranks: Vec<u32> = (0..KEYS).collect();
    let (mut expected_keys, mut expected_ranks) = (keys.clone(), ranks.clone());
    reference::stable_sort_by_bits(&mut expected_keys, Some(&mut expected_ranks), 24);
    let (sorted, card_keys, card_ranks) = sorted_on_the_card(&card, (&keys, Some(&ranks)), 24);
    assert_eq!(sorted, Sorted::Second, "three passes");
    assert!(
        card_ranks == Some(expected_ranks),
        "the values follow their keys, stable"
    );
    assert!(card_keys == expected_keys, "the keys of the card");

    // Keys of 20 bits, many equal, under bits that vary: the last pass reads its 4 bits alone.
    let keys = words(&mut draws, KEYS, |word| (word & 0xFFF0_0000) | (word % 61));
    let (mut expected_keys, mut expected_ranks) = (keys.clone(), ranks.clone());
    reference::stable_sort_by_bits(&mut expected_keys, Some(&mut expected_ranks), 20);
    let (sorted, card_keys, card_ranks) = sorted_on_the_card(&card, (&keys, Some(&ranks)), 20);
    assert_eq!(sorted, Sorted::Second, "three passes, the last of 4 bits");
    assert!(
        card_ranks == Some(expected_ranks),
        "the bits above the 20 sorted are not sorted"
    );
    assert!(
        card_keys == expected_keys,
        "the keys of 20 bits of the card"
    );

    let keys = words(&mut draws, KEYS, |word| word);
    let mut expected = keys.clone();
    reference::stable_sort_by_bits(&mut expected, None, 32);
    let (sorted, card_keys, card_values) = sorted_on_the_card(&card, (&keys, None), 32);
    assert_eq!(sorted, Sorted::First, "four passes");
    assert!(card_values.is_none());
    assert!(card_keys == expected, "the keys alone of the card");
}

/// `compaction_matches_the_processor`: records of draw arguments, some past the bound of the
/// pipelines, some drawing nothing, counted on the card under the capacity: the draws kept are
/// those of the processor in their order, with their pipelines, their count written, and zeros in
/// every slot past it. Fault seen failing: a record past the bound kept, its draw given to the API
/// with a pipeline outside the list.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn compaction_matches_the_processor() {
    /// Fixed (test): the capacity of the records.
    const CAPACITY: u32 = 2 * TILE_ITEMS + 452;
    /// Fixed (test): the records the card counts.
    const COUNTED: u32 = 2 * TILE_ITEMS + 52;
    /// Fixed (test): the pipelines of the list.
    const BOUND: u32 = 3;
    let Some(card) = KernelCard::open() else {
        return;
    };
    let mut draws = Draws::new(0xCAFE_F00D);
    let records: Vec<u32> = (0..CAPACITY)
        .flat_map(|_| {
            let word = word(&mut draws);
            [
                word % 4,
                (word >> 2) % 5,
                (word >> 5) % 3,
                word >> 8,
                word >> 16,
            ]
        })
        .collect();
    let plan = CompactPlan::new(CAPACITY).unwrap_or_else(|error| panic!("{error}"));
    let counted = usize::try_from(COUNTED * RECORD_WORDS).unwrap_or(0);
    let mut expected_draws = vec![u32::MAX; usize::try_from(plan.draw_words()).unwrap_or(0)];
    let mut expected_pipelines = vec![u32::MAX; usize::try_from(CAPACITY).unwrap_or(0)];
    let kept = reference::compact_args(
        &records[..counted],
        BOUND,
        &mut expected_draws,
        Some(&mut expected_pipelines),
        true,
    );
    let (_, records_case) = card.filled(&records);
    let (draws_buffer, draws_case) = card.filled(&vec![u32::MAX; expected_draws.len()]);
    let (pipelines_buffer, pipelines_case) = card.filled(&vec![u32::MAX; expected_pipelines.len()]);
    let (_, marks_case) = card.buffer(plan.marks_words());
    let (_, spine_case) = card.buffer(plan.spine_words());
    let (count_buffer, count_case) = card.filled(&[COUNTED, u32::MAX]);
    let buffers = CompactBuffers {
        records: records_case,
        draws: draws_case,
        pipelines: Some(pipelines_case),
        marks: marks_case,
        spine: spine_case,
        count: count_case,
        count_word: 1,
    };
    let rule = CompactRule {
        bound: NonZeroU32::new(BOUND).unwrap_or(NonZeroU32::MIN),
        zero_tail: true,
    };
    let count = ItemCount::Written {
        buffer: count_case,
        word: 0,
    };
    card.run(&mut |pass, pipelines| {
        let recorded = record_compaction(pass, pipelines, &plan, &buffers, count, rule);
        assert_eq!(recorded, Ok(()));
    });
    assert_eq!(
        card.read(count_buffer, 2),
        [COUNTED, kept],
        "the count of draws kept"
    );
    assert!(
        kept > 0 && kept < COUNTED,
        "some records left out, some kept"
    );
    assert!(
        card.read(draws_buffer, plan.draw_words()) == expected_draws,
        "the draws of the card, {DRAW_WORDS} words each"
    );
    assert!(
        card.read(pipelines_buffer, CAPACITY) == expected_pipelines,
        "the pipelines of the card"
    );
}

/// `encoding_matches_the_processor`: records of draw arguments, some past the bound of the pipelines,
/// some drawing nothing, counted on the card under the capacity: each draw lies at the place of its
/// record, zeros where nothing is drawn. Fault to see failing: a record that draws nothing left as the
/// words an earlier image wrote.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn encoding_matches_the_processor() {
    /// Fixed (test): the capacity of the records.
    const CAPACITY: u32 = TILE_ITEMS + 100;
    /// Fixed (test): the records the card counts.
    const COUNTED: u32 = TILE_ITEMS + 60;
    /// Fixed (test): the pipelines of the list.
    const BOUND: NonZeroU32 = NonZeroU32::MIN.saturating_add(2);
    let Some(card) = KernelCard::open() else {
        return;
    };
    let mut draws = Draws::new(0x0BAD_5EED);
    let records: Vec<u32> = (0..CAPACITY)
        .flat_map(|_| {
            let word = word(&mut draws);
            [
                word % 4,
                (word >> 2) % 5,
                (word >> 5) % 3,
                word >> 8,
                word >> 16,
            ]
        })
        .collect();
    let plan = CompactPlan::new(CAPACITY).unwrap_or_else(|error| panic!("{error}"));
    let counted = usize::try_from(COUNTED * RECORD_WORDS).unwrap_or(0);
    let mut expected = vec![u32::MAX; usize::try_from(plan.draw_words()).unwrap_or(0)];
    reference::encode_args(&records[..counted], BOUND.get(), &mut expected);
    let (_, records_case) = card.filled(&records);
    let (draws_buffer, draws_case) = card.filled(&vec![u32::MAX; expected.len()]);
    let (_, count_case) = card.filled(&[COUNTED]);
    let count = ItemCount::Written {
        buffer: count_case,
        word: 0,
    };
    card.run(&mut |pass, pipelines| {
        let pipeline = pipelines.of(Kernel::ArgsEncode);
        let cases = (records_case, draws_case);
        assert_eq!(
            record_encoding(pass, pipeline, &plan, cases, count, BOUND),
            Ok(())
        );
    });
    assert!(
        card.read(draws_buffer, plan.draw_words()) == expected,
        "the draws of the card, each at the place of its record"
    );
}

/// `recording_allocates_nothing_once_warm`: once a first pass took its chunks, recording a scan,
/// a sort and a compaction into a pass allocates nothing on the thread that records (the part
/// of an image). Fault seen failing: the block of pushed data copied into a `Vec` per dispatch.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn recording_allocates_nothing_once_warm() {
    /// Fixed (test): the items of each kernel.
    const ITEMS: u32 = 2 * TILE_ITEMS;
    let Some(card) = KernelCard::open() else {
        return;
    };
    let scan = ScanPlan::new(ITEMS).unwrap_or_else(|error| panic!("{error}"));
    let sort = SortPlan::new(ITEMS, 32).unwrap_or_else(|error| panic!("{error}"));
    let compact = CompactPlan::new(ITEMS).unwrap_or_else(|error| panic!("{error}"));
    let case = |card: &KernelCard, words: u32| card.buffer(words).1;
    let words = ITEMS * RECORD_WORDS;
    let scan_buffers = ScanBuffers {
        source: case(&card, ITEMS),
        target: case(&card, ITEMS),
        spine: case(&card, scan.spine_words()),
        heads: None,
    };
    let sort_buffers = SortBuffers {
        keys: [case(&card, ITEMS), case(&card, ITEMS)],
        values: None,
        table: case(&card, sort.table_words()),
        spine: case(&card, sort.spine_words()),
    };
    let compact_buffers = CompactBuffers {
        records: case(&card, words),
        draws: case(&card, compact.draw_words()),
        pipelines: None,
        marks: case(&card, compact.marks_words()),
        spine: case(&card, compact.spine_words()),
        count: case(&card, 1),
        count_word: 0,
    };
    let rule = CompactRule {
        bound: NonZeroU32::MIN,
        zero_tail: false,
    };
    let mut allocated = Vec::new();
    for _ in 0..2 {
        card.run(&mut |pass, pipelines| {
            let counted = allocation_counter::measure(|| {
                let scanned = record_scan(
                    pass,
                    &pipelines.scans(),
                    &scan,
                    &scan_buffers,
                    ItemCount::Capacity,
                );
                let sorted =
                    record_sort(pass, pipelines, &sort, &sort_buffers, ItemCount::Capacity);
                let compacted = record_compaction(
                    pass,
                    pipelines,
                    &compact,
                    &compact_buffers,
                    ItemCount::Capacity,
                    rule,
                );
                assert!(scanned.is_ok() && sorted.is_ok() && compacted.is_ok());
            });
            allocated.push(counted.count_total);
        });
    }
    assert_eq!(
        allocated.last(),
        Some(&0),
        "the second recording: {allocated:?}"
    );
}
