//! Part E: whether the counter of this build counts right. Its cost per allocation is A1 run in
//! this build, against A1 in the build of the allocator it wraps (the command compares them).
//!
//! The work counted is known: `blocks` blocks of known sizes allocated then freed, and one
//! `Vec<u8>` grown by single pushes to `grow_bytes`, whose capacity changes are watched (the
//! first one is an allocation, the others reallocations). It runs on the main thread, alone,
//! then while `others` threads allocate and free without pause.

use crate::fields;
use crate::global::{self, Count};
use crate::harness::{Record, low_byte};
use bench_runner::ParamsReader;
use serde_json::json;
use std::hint::{black_box, spin_loop};
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

/// What the known work does, counted by the bench itself.
#[derive(Default, Clone, Copy)]
struct Known {
    allocations: u64,
    reallocations: u64,
    deallocations: u64,
    /// The bytes asked for by the allocations.
    allocated_bytes: u64,
    /// The new sizes asked for by the reallocations.
    reallocated_bytes: u64,
    /// What the reallocations added: the sum of each new size less the old one.
    grown_bytes: u64,
}

/// The sizes of the known blocks: `BLOCK_STEP × (1 + i mod BLOCK_SIZES)` bytes, 16 B to 1 KiB.
/// Constants of the load (README.md, « Restent des constantes »): the check needs sizes known
/// and varied across the small classes of an allocator, not a size to tune.
const BLOCK_STEP: usize = 16;
const BLOCK_SIZES: usize = 64;

/// The known work. `holder` is reserved beforehand: pushing into it allocates nothing.
fn known_work(blocks: usize, grow_bytes: usize, holder: &mut Vec<Vec<u8>>) -> Known {
    let mut known = Known::default();
    for i in 0..blocks {
        let size = BLOCK_STEP * (1 + i % BLOCK_SIZES);
        let mut block = Vec::with_capacity(size);
        block.push(1u8);
        holder.push(black_box(block));
        known.allocations += 1;
        known.allocated_bytes += size as u64;
    }
    for block in holder.drain(..) {
        drop(black_box(block));
        known.deallocations += 1;
    }
    let mut grown: Vec<u8> = Vec::new();
    let mut capacity = 0usize;
    for i in 0..grow_bytes {
        grown.push(low_byte(i));
        if grown.capacity() != capacity {
            if capacity == 0 {
                known.allocations += 1;
                known.allocated_bytes += grown.capacity() as u64;
            } else {
                known.reallocations += 1;
                known.reallocated_bytes += grown.capacity() as u64;
                known.grown_bytes += (grown.capacity() - capacity) as u64;
            }
            capacity = grown.capacity();
        }
    }
    drop(black_box(grown));
    if capacity > 0 {
        known.deallocations += 1;
    }
    known
}

/// Counts the known work once: by the thread's counter when the library counts by thread, by
/// the difference of the process's counts otherwise.
fn count_once(
    blocks: usize,
    grow_bytes: usize,
    holder: &mut Vec<Vec<u8>>,
) -> (Known, Option<Count>) {
    let before = global::process_count();
    let (known, own) = global::thread_count(|| known_work(blocks, grow_bytes, holder));
    let after = global::process_count();
    (
        known,
        own.or_else(|| after.zip(before).map(|(a, b)| a.since(&b))),
    )
}

/// Records the verdict for one count: whether it is exact, as a sample, and the detail, as a note.
fn record_verdict(record: &mut Record, known: Known, count: Option<Count>) {
    let (exact, detail) = verdict(known, count);
    record.samples("exact", "boolean", &[f64::from(u8::from(exact))]);
    record.note(detail);
}

/// The verdicts for one count: each field the library gives against the known work, under the
/// definition the library documents (see README.md, part E); whether all of them hold.
fn verdict(known: Known, count: Option<Count>) -> (bool, serde_json::Value) {
    let Some(c) = count else {
        return (false, json!({ "counted": null }));
    };
    let name = global::COUNTER.unwrap_or("");
    let exact = match name {
        // `stats_alloc` adds the bytes of each allocation, and what each reallocation adds.
        fields::STATS_ALLOC => {
            c.allocations == Some(known.allocations)
                && c.reallocations == Some(known.reallocations)
                && c.deallocations == Some(known.deallocations)
                && c.bytes == Some(known.allocated_bytes + known.grown_bytes)
        }
        // `cap` adds the bytes of each allocation, and the new size of each reallocation.
        fields::CAP => c.bytes == Some(known.allocated_bytes + known.reallocated_bytes),
        // `allocation-counter` counts a reallocation as one allocation of the new size (the
        // trait's default reallocation allocates, copies and frees).
        fields::ALLOCATION_COUNTER => {
            c.allocations == Some(known.allocations + known.reallocations)
                && c.bytes == Some(known.allocated_bytes + known.reallocated_bytes)
        }
        _ => false,
    };
    let detail = json!({
        "counted": c.to_json(),
        "known": {
            "allocations": known.allocations,
            "reallocations": known.reallocations,
            "deallocations": known.deallocations,
            fields::ALLOCATED_BYTES: known.allocated_bytes,
            "reallocated_bytes": known.reallocated_bytes,
            "grown_bytes": known.grown_bytes,
        },
        "exact": exact,
    });
    (exact, detail)
}

/// Part E's exactness, alone and among `others` busy threads.
pub fn exactness(p: &ParamsReader) -> Result<Vec<Record>, String> {
    let blocks = p.count(fields::E_EXACT_BLOCKS)?;
    let grow_bytes = p.count(fields::E_EXACT_GROW_BYTES)?;
    let others = p.count(fields::E_OTHER_THREADS)?;
    let busy_bytes = p.count(fields::E_BUSY_BYTES)?.max(1);
    let counter = global::COUNTER.unwrap_or("none");
    let mut holder: Vec<Vec<u8>> = Vec::with_capacity(blocks);
    // Once untimed and uncounted: any allocation made once by the first use of a path is done.
    known_work(blocks, grow_bytes, &mut holder);

    let mut alone = Record::new(fields::E_EXACT, counter, json!({ "other_threads": 0 }));
    let (known, count) = count_once(blocks, grow_bytes, &mut holder);
    record_verdict(&mut alone, known, count);

    let mut crowded = Record::new(fields::E_EXACT, counter, json!({ "other_threads": others }));
    let stop = AtomicBool::new(false);
    let started = AtomicUsize::new(0);
    let (known, count) = std::thread::scope(|scope| {
        let mut handles = Vec::with_capacity(others);
        for _ in 0..others {
            handles.push(scope.spawn(|| {
                started.fetch_add(1, Ordering::SeqCst);
                while !stop.load(Ordering::Relaxed) {
                    let mut block = Vec::with_capacity(busy_bytes);
                    block.push(1u8);
                    drop(black_box(block));
                }
            }));
        }
        while started.load(Ordering::SeqCst) < others {
            spin_loop();
        }
        let counted = count_once(blocks, grow_bytes, &mut holder);
        stop.store(true, Ordering::SeqCst);
        for h in handles {
            let _ = h.join();
        }
        counted
    });
    record_verdict(&mut crowded, known, count);
    Ok(vec![alone, crowded])
}
