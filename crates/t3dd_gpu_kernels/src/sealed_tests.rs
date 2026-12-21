//! The kernels on the card, each result compared with the calculation on the processor
//! (`reference`): the package of the sealed test shaders the tooling makes
//! (`dev.test_shaders.generate`, which compiles `shaders/kernels.slang` with the test shaders),
//! verified for real under the key of the build, its artifact of the kernels made into their
//! pipelines on a device of Metal. Each test is ignored by default and run by the step
//! `sealed-draw` of `tools/check.sh`; without the package or without an adapter at the floor it
//! says it is skipped, never fails; a package asked for whose files cannot be read fails it.
//!
//! The data are drawn by a fixed sequence, the same at each run; no test reads the clock: a wait
//! is bounded by `TEST_WAIT_LIMIT`, which only a hang reaches.

use core::num::NonZeroU32;
use core::time::Duration;
use std::path::PathBuf;

use t3dd_alloc::{MemoryAccount, declare_account};
use t3dd_base::test_support::{TEST_WAIT_LIMIT, until_within};
use t3dd_collections::{ContentHash, NameId, intern};
use t3dd_gpu::conformance::{
    NO_ADAPTER_AT_THE_FLOOR, NO_TEST_SHADERS, TEST_SHADERS_VARIABLE, open_auto_device,
    service_point,
};
use t3dd_gpu::{
    AccessMask, BackgroundSubmit, BindIndex, BufferCopy, BufferDesc, BufferId, BufferRange,
    BufferRef, BufferUsage, DeviceOptions, GpuDevice, MemoryKind, PassHeader, PassRecorder,
    PipelineState, QueueRole, ReadOutcome, ReadSource, ReadbackRing, ResourceState,
    SIGNATURE_BYTES, SealedArtifact, StageMask, SyncCut, VerifiedPackage, ViewDesc, ViewResource,
};
use t3dd_gpu_words::SealTable;

use crate::format::{DRAW_WORDS, RECORD_WORDS, TILE_ITEMS};
use crate::reference;
use crate::{
    CompactBuffers, CompactPlan, CompactRule, ItemCount, Kernel, KernelPipelines, ScanBuffers,
    ScanPlan, SortBuffers, SortPlan, Sorted, check_limits, pipeline_desc, record_compaction,
    record_scan, record_sort,
};

/// Fixed (format): the file of the signed table of the package.
const TABLE_FILE: &str = "table";
/// Fixed (format): the file of the signature of the table.
const SIGNATURE_FILE: &str = "signature";
/// Fixed (format): the artifact the seal compiles from `shaders/kernels.slang`.
const KERNELS_FILE: &str = "kernels.metallib";
/// Fixed (test): the bytes of one upload or one reading back, under the least region of the
/// upload ring (`gpu.upload.bytes_per_image`, 1 MiB at least).
const CHUNK_BYTES: u64 = 1 << 18;
/// Fixed (test): the cases of the ring of reading back.
const READ_SLOTS: u32 = 2;
/// Fixed (test): no pause between two looks of a wait: the thread yields.
const NO_PAUSE: Duration = Duration::ZERO;
/// Fixed (format): the bytes of a word.
const WORD_BYTES: u64 = 4;

/// The copies of the processor's data made visible to the kernels.
const COPY_TO_COMPUTE: SyncCut = SyncCut::Stages {
    before: StageMask::COPY,
    after: StageMask::COMPUTE,
    before_access: AccessMask::COPY_WRITE,
    after_access: AccessMask::SHADER_READ.with(AccessMask::SHADER_WRITE),
};

/// The writes of the kernels made visible to the reading back.
const COMPUTE_TO_COPY: SyncCut = SyncCut::Stages {
    before: StageMask::COMPUTE,
    after: StageMask::COPY,
    before_access: AccessMask::SHADER_WRITE,
    after_access: AccessMask::COPY_READ,
};

/// A fixed sequence of words (xorshift of 32 bits), the same at each run.
struct Draws(u32);

impl Draws {
    /// The next word.
    fn next(&mut self) -> u32 {
        let mut word = self.0;
        word ^= word << 13;
        word ^= word >> 17;
        word ^= word << 5;
        self.0 = word;
        word
    }

    /// `count` words, each `shape` of a word drawn.
    fn words(&mut self, count: u32, shape: impl Fn(u32) -> u32) -> Vec<u32> {
        (0..count).map(|_| shape(self.next())).collect()
    }
}

/// The package of the sealed test shaders: its table, its signature and the artifact of the
/// kernels. `None`, said "skipped", without the variable; a file of a folder named that cannot be
/// read fails the test.
struct Package {
    table: Vec<u8>,
    signature: [u8; SIGNATURE_BYTES],
    kernels: Vec<u8>,
}

impl Package {
    fn read() -> Option<Self> {
        let Some(folder) = std::env::var_os(TEST_SHADERS_VARIABLE) else {
            eprintln!("skipped: {NO_TEST_SHADERS}");
            return None;
        };
        let folder = PathBuf::from(folder);
        let read = |name: &str| {
            std::fs::read(folder.join(name)).unwrap_or_else(|error| {
                panic!(
                    "{TEST_SHADERS_VARIABLE} names {folder:?}, whose {name} is unreadable: {error}"
                )
            })
        };
        let signature = <[u8; SIGNATURE_BYTES]>::try_from(read(SIGNATURE_FILE))
            .unwrap_or_else(|_| panic!("a signature of {SIGNATURE_BYTES} bytes"));
        Some(Self {
            table: read(TABLE_FILE),
            signature,
            kernels: read(KERNELS_FILE),
        })
    }

    /// The rank of the artifact of the kernels in the signed table, by its hash.
    fn rank(&self) -> u32 {
        let hash = ContentHash::of(&self.kernels);
        let mut found = None;
        let mut at = 0_u32;
        let read = SealTable::open(&self.table).and_then(|table| {
            table.read(&mut |entry| {
                if entry.hash == hash {
                    found.get_or_insert(at);
                }
                at += 1;
            })
        });
        assert!(read.is_some(), "the signed table reads");
        found.unwrap_or_else(|| panic!("{KERNELS_FILE} is in the signed table"))
    }
}

/// The account of the objects of these tests.
fn account() -> MemoryAccount {
    declare_account("test.gpu_kernels").unwrap_or_else(|error| panic!("an account: {error:?}"))
}

/// The name of the objects of these tests.
fn name() -> NameId {
    intern("gpu_kernels").unwrap_or_else(|error| panic!("a name: {error:?}"))
}

/// Waits until `done`, a service point of `device` before each look.
fn served(device: &GpuDevice, what: &str, done: &mut dyn FnMut() -> bool) {
    let came = until_within(TEST_WAIT_LIMIT, NO_PAUSE, &mut || {
        let _ = service_point(device);
        done()
    });
    assert!(came, "{what}");
}

/// A device of Metal with the pipelines of the kernels, a ring of reading back, and the buffers
/// made.
struct KernelCard {
    device: GpuDevice,
    ring: ReadbackRing,
    pipelines: KernelPipelines,
    buffers: Vec<BufferId>,
}

impl KernelCard {
    /// `None`, said "skipped", without an adapter at the floor or without the package.
    fn open() -> Option<Self> {
        let opened = open_auto_device(&t3dd_gpu_metal::REALIZATION, &DeviceOptions::default());
        let Some(device) = opened.unwrap_or_else(|error| panic!("a device opens: {error:?}"))
        else {
            eprintln!("skipped: {NO_ADAPTER_AT_THE_FLOOR}");
            return None;
        };
        let package = Package::read()?;
        let limits = device.capabilities().profile().limits;
        assert_eq!(check_limits(&limits), Ok(()), "the device runs the kernels");
        let verified = device
            .verify_package(&package.table, &package.signature)
            .unwrap_or_else(|error| {
                panic!("the package verifies under the key of the build: {error:?}")
            });
        let pipelines = Self::pipelines(&device, &package, &verified);
        let ring = device
            .create_readback_ring(READ_SLOTS, CHUNK_BYTES)
            .unwrap_or_else(|error| panic!("a ring of reading back: {error:?}"));
        served(&device, "the upload ring is made", &mut || {
            device.upload_ring().background_regions() > 0 && ring.is_ready(&device)
        });
        Some(Self {
            device,
            ring,
            pipelines,
            buffers: Vec::new(),
        })
    }

    /// The pipeline of each kernel, made now.
    fn pipelines(
        device: &GpuDevice,
        package: &Package,
        verified: &VerifiedPackage,
    ) -> KernelPipelines {
        let index = package.rank();
        KernelPipelines::new(Kernel::ALL.map(|kernel| {
            let entry = intern(kernel.function())
                .unwrap_or_else(|error| panic!("the name of a function: {error:?}"));
            let artifact = SealedArtifact {
                bytes: &package.kernels,
                package: verified,
                index,
            };
            let id = device.create_pipeline_now(&pipeline_desc(artifact, entry, name(), account()));
            assert_eq!(
                device.pipeline_state(id),
                PipelineState::Ready,
                "the pipeline of {kernel:?} is made"
            );
            id
        }))
    }

    /// A buffer of `words` words the kernels read and write, resident, and its case.
    fn buffer(&mut self, words: u32) -> (BufferId, BindIndex) {
        let desc = BufferDesc {
            bytes: u64::from(words.max(1)) * WORD_BYTES,
            kind: MemoryKind::Device,
            usage: BufferUsage::SHADER_READ
                .with(BufferUsage::SHADER_WRITE)
                .with(BufferUsage::COPY_SOURCE)
                .with(BufferUsage::COPY_DESTINATION),
            account: account(),
            name: name(),
        };
        let buffer = self
            .device
            .create_buffer(&desc, None)
            .unwrap_or_else(|error| panic!("a buffer: {error:?}"));
        self.buffers.push(buffer);
        let device = &self.device;
        served(device, "the buffer becomes resident", &mut || {
            device.buffer_state(buffer) == ResourceState::Ready
        });
        let view = ViewDesc {
            resource: ViewResource::Buffer(buffer),
            writable: true,
        };
        let mut case = None;
        served(device, "the view of the buffer is made", &mut || {
            case = device.create_view(&view).ok().map(|view| view.index());
            case.is_some()
        });
        (buffer, case.unwrap_or_else(|| panic!("a case")))
    }

    /// A buffer of `words`, written.
    fn filled(&mut self, words: &[u32]) -> (BufferId, BindIndex) {
        let made = self.buffer(t3dd_base::saturated_u32(words.len()));
        self.write(made.0, words);
        made
    }

    /// Submits the tape of a pass `record` fills, in the background on the main queue with a
    /// region of the upload ring, and waits for the card.
    fn submit(&self, copies: bool, record: &mut dyn FnMut(&mut PassRecorder<'_>)) {
        let device = &self.device;
        let mut lease = None;
        served(device, "a background region", &mut || {
            lease = device.begin_background_region().ok();
            lease.is_some()
        });
        let mut lease = lease.unwrap_or_else(|| panic!("a region"));
        let header = PassHeader::main(1, lease.pass_region());
        let begun = if copies {
            device.begin_copy(&header)
        } else {
            device.begin_compute(&header)
        };
        let mut pass = begun.unwrap_or_else(|error| panic!("a pass: {error:?}"));
        record(&mut pass);
        let tape = pass
            .finish()
            .unwrap_or_else(|error| panic!("a pass ends: {error:?}"));
        let submitted = device.submit_background(QueueRole::Main, &[&tape], &[], Some(&mut lease));
        let Ok(BackgroundSubmit::Submitted(point)) = submitted else {
            panic!("the tape is submitted: {submitted:?}");
        };
        drop(lease);
        served(device, "the card reaches the submission", &mut || {
            device.completed(QueueRole::Main) >= point.value
        });
    }

    /// Writes `words` at the start of `buffer`, a chunk per submission.
    fn write(&self, buffer: BufferId, words: &[u32]) {
        let chunk_words = usize::try_from(CHUNK_BYTES / WORD_BYTES).unwrap_or(usize::MAX);
        for (rank, chunk) in words.chunks(chunk_words).enumerate() {
            let bytes: &[u8] = bytemuck::cast_slice(chunk);
            let offset = u64::try_from(rank * chunk_words).unwrap_or(u64::MAX) * WORD_BYTES;
            self.submit(true, &mut |pass| {
                let from = pass
                    .upload(bytes.len(), &mut |slice| {
                        // The slice holds exactly the bytes asked: the write is never refused.
                        let _ = slice.write(0, bytes);
                    })
                    .unwrap_or_else(|error| panic!("an upload: {error:?}"));
                pass.copy_buffer(&BufferCopy {
                    from,
                    to: buffer,
                    to_offset: offset,
                });
            });
        }
    }

    /// The first `words` words of `buffer`, a chunk per reading back.
    fn read(&self, buffer: BufferId, words: u32) -> Vec<u32> {
        let total = u64::from(words) * WORD_BYTES;
        let mut read = Vec::new();
        let mut offset = 0;
        while offset < total {
            let bytes = CHUNK_BYTES.min(total - offset);
            let mut ticket = None;
            self.submit(true, &mut |pass| {
                pass.cuts(&[COMPUTE_TO_COPY]);
                let from = BufferRange {
                    buffer: BufferRef::Buffer(buffer),
                    offset,
                    bytes,
                };
                ticket = Some(
                    pass.read_back(&self.ring, ReadSource::Buffer(from))
                        .unwrap_or_else(|error| panic!("a reading back: {error:?}")),
                );
            });
            let mut ticket = Some(ticket.unwrap_or_else(|| panic!("a ticket")));
            let mut taken = false;
            served(&self.device, "the reading back is taken", &mut || {
                let Some(waiting) = ticket.take() else {
                    return true;
                };
                let outcome = self.ring.try_take(&self.device, waiting, &mut |bytes| {
                    let words = bytes.as_chunks::<4>().0.iter();
                    read.extend(words.map(|word| u32::from_le_bytes(*word)));
                });
                match outcome {
                    Ok(ReadOutcome::NotYet(again)) => {
                        ticket = Some(again);
                        false
                    }
                    Ok(ReadOutcome::Ready) => {
                        taken = true;
                        true
                    }
                    Ok(other) => panic!("a reading back is ready: {other:?}"),
                    Err(refused) => panic!("a reading back is taken: {:?}", refused.error),
                }
            });
            assert!(taken, "the reading back is ready");
            offset += bytes;
        }
        read
    }

    /// Runs the kernels `record` records, in one pass of compute after the copies.
    fn run(&self, record: &mut dyn FnMut(&mut PassRecorder<'_>, &KernelPipelines)) {
        let pipelines = self.pipelines;
        self.submit(false, &mut |pass| {
            pass.cuts(&[COPY_TO_COMPUTE]);
            record(pass, &pipelines);
        });
    }
}

/// Fixed (test): a scan of more tiles than one round of the spine (256 tiles), the last tile
/// partial.
const LONG_SCAN: u32 = 300 * TILE_ITEMS + 77;

/// `prefix_sum_matches_the_processor` (spec `333-carte-graphique-noyaux-somme-prefixe-et-tri`):
/// the exclusive sum of more than a round of tiles of the spine, words large enough to wrap, is
/// the sum of the processor, item for item, and the total lies at the end of the spine. Fault
/// seen failing: the carry of the spine from one round to the next left out, every sum past the
/// first 256 tiles short.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn prefix_sum_matches_the_processor() {
    let Some(mut card) = KernelCard::open() else {
        return;
    };
    let items = Draws(0x9E37_79B9).words(LONG_SCAN, |word| word >> 4);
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
        let recorded = record_scan(pass, pipelines, &plan, &buffers, ItemCount::Capacity);
        assert_eq!(recorded, Ok(()));
    });
    assert!(
        card.read(target, LONG_SCAN) == expected,
        "the sums of the card"
    );
    let total = items
        .iter()
        .fold(0_u32, |sum, item| sum.wrapping_add(*item));
    let spine_words = card.read(spine, plan.spine_words());
    assert_eq!(spine_words.last(), Some(&total), "the total");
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
    let Some(mut card) = KernelCard::open() else {
        return;
    };
    let mut draws = Draws(0x2545_F491);
    let items = draws.words(CAPACITY, |word| word & 0xFFFF);
    // One start in about fifty, and one on the first item of a tile.
    let mut heads = draws.words(CAPACITY, |word| u32::from(word % 50 == 0));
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
        assert_eq!(record_scan(pass, pipelines, &plan, &buffers, count), Ok(()));
    });
    assert!(
        card.read(values, CAPACITY) == expected,
        "the sums of the card"
    );
}

/// The keys and values of a sort, the sorted pair of the processor, and the buffers on the card.
fn sorted_on_the_card(
    card: &mut KernelCard,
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
    let Some(mut card) = KernelCard::open() else {
        return;
    };
    let mut draws = Draws(0x1234_5678);
    // Few distinct keys of 24 bits, so that many are equal; bits above 24 that the sort ignores.
    let keys = draws.words(KEYS, |word| {
        (word & 0xFF00_0000) | ((word % 97) * 0x0001_0101)
    });
    let ranks: Vec<u32> = (0..KEYS).collect();
    let (mut expected_keys, mut expected_ranks) = (keys.clone(), ranks.clone());
    reference::stable_sort_by_bits(&mut expected_keys, Some(&mut expected_ranks), 24);
    let (sorted, card_keys, card_ranks) = sorted_on_the_card(&mut card, (&keys, Some(&ranks)), 24);
    assert_eq!(sorted, Sorted::Second, "three passes");
    assert!(
        card_ranks == Some(expected_ranks),
        "the values follow their keys, stable"
    );
    assert!(card_keys == expected_keys, "the keys of the card");

    // Keys of 20 bits, many equal, under bits that vary: the last pass reads its 4 bits alone.
    let keys = draws.words(KEYS, |word| (word & 0xFFF0_0000) | (word % 61));
    let (mut expected_keys, mut expected_ranks) = (keys.clone(), ranks.clone());
    reference::stable_sort_by_bits(&mut expected_keys, Some(&mut expected_ranks), 20);
    let (sorted, card_keys, card_ranks) = sorted_on_the_card(&mut card, (&keys, Some(&ranks)), 20);
    assert_eq!(sorted, Sorted::Second, "three passes, the last of 4 bits");
    assert!(
        card_ranks == Some(expected_ranks),
        "the bits above the 20 sorted are not sorted"
    );
    assert!(
        card_keys == expected_keys,
        "the keys of 20 bits of the card"
    );

    let keys = draws.words(KEYS, |word| word);
    let mut expected = keys.clone();
    reference::stable_sort_by_bits(&mut expected, None, 32);
    let (sorted, card_keys, card_values) = sorted_on_the_card(&mut card, (&keys, None), 32);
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
    let Some(mut card) = KernelCard::open() else {
        return;
    };
    let mut draws = Draws(0xCAFE_F00D);
    let records: Vec<u32> = (0..CAPACITY)
        .flat_map(|_| {
            let word = draws.next();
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

/// `recording_allocates_nothing_once_warm`: once a first pass took its chunks, recording a scan,
/// a sort and a compaction into a pass allocates nothing on the thread that records (the part
/// of an image). Fault seen failing: the block of pushed data copied into a `Vec` per dispatch.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn recording_allocates_nothing_once_warm() {
    /// Fixed (test): the items of each kernel.
    const ITEMS: u32 = 2 * TILE_ITEMS;
    let Some(mut card) = KernelCard::open() else {
        return;
    };
    let scan = ScanPlan::new(ITEMS).unwrap_or_else(|error| panic!("{error}"));
    let sort = SortPlan::new(ITEMS, 32).unwrap_or_else(|error| panic!("{error}"));
    let compact = CompactPlan::new(ITEMS).unwrap_or_else(|error| panic!("{error}"));
    let case = |card: &mut KernelCard, words: u32| card.buffer(words).1;
    let words = ITEMS * RECORD_WORDS;
    let scan_buffers = ScanBuffers {
        source: case(&mut card, ITEMS),
        target: case(&mut card, ITEMS),
        spine: case(&mut card, scan.spine_words()),
        heads: None,
    };
    let sort_buffers = SortBuffers {
        keys: [case(&mut card, ITEMS), case(&mut card, ITEMS)],
        values: None,
        table: case(&mut card, sort.table_words()),
        spine: case(&mut card, sort.spine_words()),
    };
    let compact_buffers = CompactBuffers {
        records: case(&mut card, words),
        draws: case(&mut card, compact.draw_words()),
        pipelines: None,
        marks: case(&mut card, compact.marks_words()),
        spine: case(&mut card, compact.spine_words()),
        count: case(&mut card, 1),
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
                let scanned =
                    record_scan(pass, pipelines, &scan, &scan_buffers, ItemCount::Capacity);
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
