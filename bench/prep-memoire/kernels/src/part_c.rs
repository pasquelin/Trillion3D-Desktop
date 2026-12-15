//! Part C: pools of generational handles, the libraries against the two witnesses in safe Rust
//! (`pools.rs`).

use crate::fields;
use crate::harness::{Histogram, Job, Record, laid_out, split};
use crate::part_b::Obj;
use crate::pools::{BlockPool, FlatPool, Handle};
use crate::{Timing, with_words};
use bench_runner::ParamsReader;
use bench_runner::SplitMix64;
use bench_runner::whole_nanos;
use serde_json::json;
use std::hint::black_box;
use std::rc::Rc;
use std::time::{Duration, Instant};

/// What the bench asks of a pool.
trait Pool<T> {
    type Key: Copy;
    fn make(block_bytes: usize, reserved_slots: usize) -> Self;
    fn insert(&mut self, value: T) -> Self::Key;
    fn get(&self, key: Self::Key) -> Option<&T>;
    fn remove(&mut self, key: Self::Key) -> bool;
    /// Visits every live value; the sum of their first words.
    fn sum(&self) -> u64;
    fn capacity(&self) -> usize;
}

fn first<const W: usize>(o: &Obj<W>) -> u64 {
    o.0.first().copied().unwrap_or(0)
}

impl<const W: usize> Pool<Obj<W>> for slotmap::SlotMap<slotmap::DefaultKey, Obj<W>> {
    type Key = slotmap::DefaultKey;
    fn make(_: usize, _: usize) -> Self {
        Self::new()
    }
    fn insert(&mut self, value: Obj<W>) -> Self::Key {
        slotmap::SlotMap::insert(self, value)
    }
    fn get(&self, key: Self::Key) -> Option<&Obj<W>> {
        slotmap::SlotMap::get(self, key)
    }
    fn remove(&mut self, key: Self::Key) -> bool {
        slotmap::SlotMap::remove(self, key).is_some()
    }
    fn sum(&self) -> u64 {
        self.values().map(first).sum()
    }
    fn capacity(&self) -> usize {
        slotmap::SlotMap::capacity(self)
    }
}

impl<const W: usize> Pool<Obj<W>> for slotmap::DenseSlotMap<slotmap::DefaultKey, Obj<W>> {
    type Key = slotmap::DefaultKey;
    fn make(_: usize, _: usize) -> Self {
        Self::new()
    }
    fn insert(&mut self, value: Obj<W>) -> Self::Key {
        slotmap::DenseSlotMap::insert(self, value)
    }
    fn get(&self, key: Self::Key) -> Option<&Obj<W>> {
        slotmap::DenseSlotMap::get(self, key)
    }
    fn remove(&mut self, key: Self::Key) -> bool {
        slotmap::DenseSlotMap::remove(self, key).is_some()
    }
    fn sum(&self) -> u64 {
        self.values().map(first).sum()
    }
    fn capacity(&self) -> usize {
        slotmap::DenseSlotMap::capacity(self)
    }
}

impl<const W: usize> Pool<Obj<W>> for slab::Slab<Obj<W>> {
    type Key = usize;
    fn make(_: usize, _: usize) -> Self {
        Self::new()
    }
    fn insert(&mut self, value: Obj<W>) -> Self::Key {
        slab::Slab::insert(self, value)
    }
    fn get(&self, key: Self::Key) -> Option<&Obj<W>> {
        slab::Slab::get(self, key)
    }
    fn remove(&mut self, key: Self::Key) -> bool {
        self.try_remove(key).is_some()
    }
    fn sum(&self) -> u64 {
        self.iter().map(|(_, o)| first(o)).sum()
    }
    fn capacity(&self) -> usize {
        slab::Slab::capacity(self)
    }
}

impl<const W: usize> Pool<Obj<W>> for thunderdome::Arena<Obj<W>> {
    type Key = thunderdome::Index;
    fn make(_: usize, _: usize) -> Self {
        Self::new()
    }
    fn insert(&mut self, value: Obj<W>) -> Self::Key {
        thunderdome::Arena::insert(self, value)
    }
    fn get(&self, key: Self::Key) -> Option<&Obj<W>> {
        thunderdome::Arena::get(self, key)
    }
    fn remove(&mut self, key: Self::Key) -> bool {
        thunderdome::Arena::remove(self, key).is_some()
    }
    fn sum(&self) -> u64 {
        self.iter().map(|(_, o)| first(o)).sum()
    }
    fn capacity(&self) -> usize {
        thunderdome::Arena::capacity(self)
    }
}

impl<const W: usize> Pool<Obj<W>> for FlatPool<Obj<W>> {
    type Key = Handle;
    fn make(_: usize, _: usize) -> Self {
        Self::new()
    }
    fn insert(&mut self, value: Obj<W>) -> Self::Key {
        FlatPool::insert(self, value)
    }
    fn get(&self, key: Self::Key) -> Option<&Obj<W>> {
        FlatPool::get(self, key)
    }
    fn remove(&mut self, key: Self::Key) -> bool {
        FlatPool::remove(self, key).is_some()
    }
    fn sum(&self) -> u64 {
        self.values().map(first).sum()
    }
    fn capacity(&self) -> usize {
        FlatPool::capacity(self)
    }
}

impl<const W: usize> Pool<Obj<W>> for BlockPool<Obj<W>> {
    type Key = Handle;
    fn make(block_bytes: usize, reserved_slots: usize) -> Self {
        Self::new(block_bytes, reserved_slots)
    }
    fn insert(&mut self, value: Obj<W>) -> Self::Key {
        BlockPool::insert(self, value)
    }
    fn get(&self, key: Self::Key) -> Option<&Obj<W>> {
        BlockPool::get(self, key)
    }
    fn remove(&mut self, key: Self::Key) -> bool {
        BlockPool::remove(self, key).is_some()
    }
    fn sum(&self) -> u64 {
        self.values().map(first).sum()
    }
    fn capacity(&self) -> usize {
        BlockPool::capacity(self)
    }
}

const CANDIDATES: [&str; 6] = [
    fields::SLOTMAP,
    fields::SLOTMAP_DENSE,
    fields::SLAB,
    fields::THUNDERDOME,
    fields::WITNESS_FLAT,
    fields::WITNESS_BLOCKS,
];

/// The operations of a sequence, in its order, as the metrics name them (ns per operation).
const OPERATIONS: [&str; 7] = [
    "insert",
    "get_valid_random",
    "remove_half_random",
    "get_stale_free_slot",
    "iterate_live",
    "reinsert_half",
    "get_stale_reused_slot",
];

/// The orders of a size, drawn once and shared by every candidate.
struct Orders {
    get: Vec<usize>,
    remove: Vec<usize>,
}

/// The cases of part C, as one group.
pub fn cases<'a>(p: &ParamsReader, timing: &'a Timing) -> Result<Vec<(Record, Job<'a>)>, String> {
    let counts = p.counts(fields::C_COUNTS)?;
    let sizes = p.counts(fields::C_SIZES)?;
    let block_bytes = p.count(fields::C_BLOCK_BYTES)?;
    let reserved = counts.iter().copied().max().unwrap_or(0);
    let seed = p.whole(fields::SEED)?;
    let mut out: Vec<(Record, Job<'a>)> = Vec::new();
    for &n in &counts {
        let mut rng = SplitMix64::labelled(seed, &format!("part C orders {n}"));
        let orders = Rc::new(Orders {
            get: rng.order(n),
            remove: rng.order(n),
        });
        for &bytes in &sizes {
            for candidate in CANDIDATES {
                let params = json!({ fields::COUNT: n, fields::BYTES: bytes });
                let shape = Shape {
                    n,
                    block_bytes,
                    reserved,
                };
                let orders = orders.clone();
                let job = with_words!(bytes / 8, W, {
                    match candidate {
                        fields::SLOTMAP => job::<W, slotmap::SlotMap<slotmap::DefaultKey, Obj<W>>>(
                            shape, orders, timing,
                        ),
                        fields::SLOTMAP_DENSE => job::<
                            W,
                            slotmap::DenseSlotMap<slotmap::DefaultKey, Obj<W>>,
                        >(shape, orders, timing),
                        fields::SLAB => job::<W, slab::Slab<Obj<W>>>(shape, orders, timing),
                        fields::THUNDERDOME => {
                            job::<W, thunderdome::Arena<Obj<W>>>(shape, orders, timing)
                        }
                        fields::WITNESS_FLAT => job::<W, FlatPool<Obj<W>>>(shape, orders, timing),
                        _ => job::<W, BlockPool<Obj<W>>>(shape, orders, timing),
                    }
                })?;
                let mut record = Record::new(fields::C, candidate, params);
                if candidate == fields::WITNESS_BLOCKS {
                    let probe = with_words!(bytes / 8, W, {
                        BlockPool::<Obj<W>>::new(block_bytes, reserved).slots_per_block()
                    })?;
                    record.note(json!({ "block_bytes": block_bytes, "slots_per_block": probe, "reserved_slots": reserved }));
                }
                out.push((record, job));
            }
        }
    }
    Ok(out)
}

#[derive(Clone, Copy)]
struct Shape {
    n: usize,
    block_bytes: usize,
    reserved: usize,
}

fn job<'a, const W: usize, P: Pool<Obj<W>> + 'a>(
    shape: Shape,
    orders: Rc<Orders>,
    t: &'a Timing,
) -> Job<'a> {
    Box::new(move |record, round| {
        let samples = split(t.samples, t.rounds, round);
        let mut keys = Lists::<P::Key>::with_capacity(shape.n);
        // Warm-up: whole sequences, untimed, for `warmup`.
        let start = Instant::now();
        while start.elapsed() < t.warmup {
            sequence::<W, P>(shape, &orders, &mut keys)?;
        }
        let mut per_op: Vec<Vec<f64>> = vec![Vec::with_capacity(samples); OPERATIONS.len()];
        let (mut worst, mut worst_growing, mut growths, mut answered) = (
            Vec::with_capacity(samples),
            Vec::with_capacity(samples),
            Vec::with_capacity(samples),
            Vec::with_capacity(samples),
        );
        // The operations of one sequence, by step of [`OPERATIONS`]: N insertions, N reads,
        // N/2 removals and stale reads, N - N/2 live values visited, N/2 insertions and reads.
        let (n, half) = (shape.n, shape.n / 2);
        let per = [n, n, half, half, n - half, half, half].map(|c| c.max(1) as f64);
        let mut growing = Histogram::new();
        // The fewest sequences a sample held: its operations, each a sum of whole timings, give
        // the resolution of the coarsest sample.
        let mut fewest = u32::MAX;
        for _ in 0..samples {
            // A sample: whole sequences, each on a fresh pool, until `sample` has passed.
            let mut total = [Duration::ZERO; OPERATIONS.len()];
            let mut reps = 0u32;
            let mut stale_answered = 0;
            let start = Instant::now();
            while reps == 0 || start.elapsed() < t.sample {
                let (spent, found) = sequence::<W, P>(shape, &orders, &mut keys)?;
                for (sum, d) in total.iter_mut().zip(spent) {
                    *sum += d;
                }
                stale_answered = found;
                reps += 1;
            }
            answered.push(stale_answered as f64);
            fewest = fewest.min(reps);
            for ((list, d), count) in per_op.iter_mut().zip(total).zip(per) {
                list.push(d.as_nanos() as f64 / (f64::from(reps) * count));
            }
            let (w, wg, g) = growth::<W, P>(shape, &mut growing);
            worst.push(w);
            worst_growing.push(wg);
            growths.push(g);
        }
        for ((name, list), count) in OPERATIONS.iter().zip(&per_op).zip(per) {
            let metric = format!("{name}_ns_per_op");
            record.samples(&metric, "ns", list);
            record.resolution(&metric, t.clock_step_ns / (f64::from(fewest) * count));
        }
        record.samples(fields::WORST_INSERT_US, "us", &worst);
        record.samples(fields::WORST_GROWING_INSERT_US, "us", &worst_growing);
        for name in [fields::WORST_INSERT_US, fields::WORST_GROWING_INSERT_US] {
            record.resolution(name, t.clock_step_ns / 1e3);
        }
        record.histogram(fields::GROWING_INSERT_NS, &growing);
        record.resolution(fields::GROWING_INSERT_NS, t.clock_step_ns);
        record.samples(fields::GROWTHS_PER_FILL, fields::COUNT, &growths);
        record.samples(fields::STALE_HANDLES_ANSWERED, fields::COUNT, &answered);
        Ok(())
    })
}

/// The handles of a sequence, made once per case and reused: in their order of insertion
/// (`keys`), the same laid out in the order of the valid reads (`shuffled`), and those removed
/// (`stale`). Every list a timed loop reads is laid out before its timing, and read in turn.
struct Lists<K> {
    keys: Vec<K>,
    shuffled: Vec<K>,
    stale: Vec<K>,
}

impl<K> Lists<K> {
    fn with_capacity(n: usize) -> Self {
        Self {
            keys: Vec::with_capacity(n),
            shuffled: Vec::with_capacity(n),
            stale: Vec::with_capacity(n / 2),
        }
    }
}

/// One sequence on a fresh pool; the time of each operation of [`OPERATIONS`], and how many
/// stale handles found a value once their slots were reused (none for a generational pool).
/// Checks what the pool returns: a wrong answer stops the bench.
fn sequence<const W: usize, P: Pool<Obj<W>>>(
    shape: Shape,
    orders: &Orders,
    lists: &mut Lists<P::Key>,
) -> Result<([Duration; OPERATIONS.len()], usize), String> {
    let n = shape.n;
    let mut pool = P::make(shape.block_bytes, shape.reserved);
    let Lists {
        keys,
        shuffled,
        stale,
    } = lists;
    keys.clear();
    let mut spent = [Duration::ZERO; OPERATIONS.len()];

    let start = Instant::now();
    for i in 0..n {
        keys.push(pool.insert(Obj::<W>::new(i)));
    }
    spent[0] = start.elapsed();

    // Untimed: the handles in the order of the reads, so that the timed loop reads each in turn
    // rather than through a random index, as the reads of stale handles do: a random read of a
    // key the stale reads would not pay, the same for every candidate, which drew the ratios
    // together in the first measure.
    laid_out(keys, &orders.get, shuffled);
    let start = Instant::now();
    let mut sum = 0u64;
    for &key in shuffled.iter() {
        sum += pool.get(key).map_or(0, first);
    }
    spent[1] = start.elapsed();
    let expected = (n as u64) * (n as u64).saturating_sub(1) / 2;
    if black_box(sum) != expected {
        return Err(format!("part C: a pool read {sum}, not {expected}"));
    }

    laid_out(keys, &orders.remove[..n / 2], stale);
    let start = Instant::now();
    let mut removed = 0usize;
    for &key in stale.iter() {
        removed += usize::from(pool.remove(key));
    }
    spent[2] = start.elapsed();

    let start = Instant::now();
    let mut found = 0usize;
    for &key in stale.iter() {
        found += usize::from(pool.get(key).is_some());
    }
    spent[3] = start.elapsed();
    if black_box(removed) != n / 2 || black_box(found) != 0 {
        return Err(format!(
            "part C: {removed} removed, {found} stale handles found"
        ));
    }

    let start = Instant::now();
    let live = pool.sum();
    spent[4] = start.elapsed();
    black_box(live);

    let start = Instant::now();
    for i in 0..n / 2 {
        black_box(pool.insert(Obj::<W>::new(i)));
    }
    spent[5] = start.elapsed();

    let start = Instant::now();
    let mut reused = 0usize;
    for &key in stale.iter() {
        reused += usize::from(pool.get(key).is_some());
    }
    spent[6] = start.elapsed();
    drop(pool);
    Ok((spent, black_box(reused)))
}

/// Fills a fresh pool one timed insertion at a time: the worst insertion, the worst of those
/// that made the pool grow (in µs), and how many grew; each insertion that grew is added to
/// `growing` (its 99th centile is read beside the worst, which may hold an interruption of the
/// system).
fn growth<const W: usize, P: Pool<Obj<W>>>(
    shape: Shape,
    growing: &mut Histogram,
) -> (f64, f64, f64) {
    let mut pool = P::make(shape.block_bytes, shape.reserved);
    let (mut worst, mut worst_growing, mut growths) = (Duration::ZERO, Duration::ZERO, 0u32);
    for i in 0..shape.n {
        let capacity = pool.capacity();
        let start = Instant::now();
        black_box(pool.insert(Obj::<W>::new(i)));
        let took = start.elapsed();
        worst = worst.max(took);
        if pool.capacity() != capacity {
            growths += 1;
            worst_growing = worst_growing.max(took);
            growing.add(whole_nanos(took));
        }
    }
    (
        worst.as_secs_f64() * 1e6,
        worst_growing.as_secs_f64() * 1e6,
        f64::from(growths),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_valid_reads_go_through_handles_laid_out_in_their_order() {
        let n = 256;
        let mut rng = SplitMix64::labelled(3, "test");
        let orders = Orders {
            get: rng.order(n),
            remove: rng.order(n),
        };
        let shape = Shape {
            n,
            block_bytes: 4096,
            reserved: n,
        };
        let mut lists = Lists::with_capacity(n);
        let run = sequence::<2, slotmap::SlotMap<slotmap::DefaultKey, Obj<2>>>(
            shape, &orders, &mut lists,
        );
        assert!(run.is_ok_and(|(_, reused)| reused == 0));
        // The reads took the handles in turn, laid out in their shuffled order, not through a
        // random index; the stale ones likewise, in the order of the removals.
        let expect = |order: &[usize]| order.iter().map(|&i| lists.keys[i]).collect::<Vec<_>>();
        assert_eq!(lists.shuffled, expect(&orders.get));
        assert_eq!(lists.stale, expect(&orders.remove[..n / 2]));
        assert_ne!(lists.shuffled, lists.keys);
        // The witnesses and the other pools pass the same checks.
        let mut flat = Lists::with_capacity(n);
        assert!(sequence::<2, FlatPool<Obj<2>>>(shape, &orders, &mut flat).is_ok());
        let mut blocks = Lists::with_capacity(n);
        assert!(sequence::<2, BlockPool<Obj<2>>>(shape, &orders, &mut blocks).is_ok());
    }
}
