//! Part E: the parallel traversal of A1 on the persistent workers, the chunks given either as
//! one contiguous range per worker (stealing only once its own range is done) or one by one in
//! turn (round robin), cut into batches of at least `m` chunks (`tasks.min_blocks_per_batch`
//! of the scheduler), at two chunk sizes. Each chunk is reached through its cell (witness
//! T1-B): claiming a batch is one atomic operation on a cursor; the cell proves, in safe Rust,
//! that no two workers hold the same chunk.

use crate::data::Population;
use crate::kernel::{Case, Kernel};
use crate::part_a::{self, Forms, T1Form, t1b_position};
use crate::pool::{Pool, Task};
use crate::t1::{self, ChunkRule, Handle};
use crate::t1b::{self, CellWorld};
use crate::worlds::{self, Shape};
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

/// A cursor on its own line of cache: two workers' cursors never share one.
#[repr(align(128))]
struct Cursor(AtomicUsize);

/// How the batches are given to the workers.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Spread {
    /// One contiguous range of batches per worker; a worker done with its own takes from the
    /// others' ranges, in order.
    Contiguous,
    /// Batch `b` to worker `b mod k`; stealing as above.
    Interleaved,
}

impl Spread {
    fn name(self) -> &'static str {
        match self {
            Spread::Contiguous => "contiguous",
            Spread::Interleaved => "interleaved",
        }
    }
}

/// What a pass of the scheduler does with each batch it claims.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Probe {
    /// The loop, through the cells.
    Loop,
    /// The borrows of the stores and chunks, the loop left out.
    BorrowsOnly,
    /// Nothing: the dispatch and the claims alone.
    ClaimsOnly,
}

impl Probe {
    fn name(self) -> &'static str {
        match self {
            Probe::Loop => "loop",
            Probe::BorrowsOnly => "borrows-only",
            Probe::ClaimsOnly => "claims-only",
        }
    }
}

struct Stealing {
    world: Arc<CellWorld>,
    archetype: usize,
    chunks: usize,
    batch: usize,
    batches: usize,
    spread: Spread,
    cursors: Vec<Cursor>,
    step: AtomicU32,
    version: AtomicU64,
    probe: Probe,
    refused: AtomicUsize,
    stolen: AtomicUsize,
}

impl Stealing {
    /// The `i`-th batch of worker `t`'s own sequence, if it has one.
    fn own(&self, t: usize, i: usize, workers: usize) -> Option<usize> {
        match self.spread {
            Spread::Contiguous => {
                let (start, end) = (t * self.batches / workers, (t + 1) * self.batches / workers);
                (start + i < end).then_some(start + i)
            }
            Spread::Interleaved => {
                let b = t + i * workers;
                (b < self.batches).then_some(b)
            }
        }
    }

    fn reset(&self) {
        for c in &self.cursors {
            c.0.store(0, Ordering::Relaxed);
        }
    }
}

impl Task for Stealing {
    fn run(&self, worker: usize, workers: usize) {
        let dt = f32::from_bits(self.step.load(Ordering::Relaxed));
        let version = self.version.load(Ordering::Relaxed);
        for o in 0..workers {
            let t = (worker + o) % workers;
            let Some(cursor) = self.cursors.get(t) else {
                continue;
            };
            loop {
                let i = cursor.0.fetch_add(1, Ordering::Relaxed);
                let Some(b) = self.own(t, i, workers) else {
                    break;
                };
                if o > 0 {
                    self.stolen.fetch_add(1, Ordering::Relaxed);
                }
                let range = b * self.batch..((b + 1) * self.batch).min(self.chunks);
                if self.probe == Probe::ClaimsOnly {
                    std::hint::black_box(range);
                    continue;
                }
                if t1b::integrate_range(
                    &self.world,
                    self.archetype,
                    range,
                    dt,
                    version,
                    self.probe == Probe::BorrowsOnly,
                )
                .is_err()
                {
                    self.refused.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    }
}

/// The cases of E at one chunk size: the sequential baseline (one thread), the scoped static
/// split, and the stealing scheduler in both spreads at every least batch.
pub fn cases(
    n: usize,
    seed: u64,
    threads: usize,
    rule: ChunkRule,
    label: &str,
    least_batches: &[usize],
) -> Result<Vec<Case>, String> {
    let pop = Population::draw(n, seed, "A1");
    let mut cases = part_a::integration_cases(
        "E",
        "A1",
        &pop,
        Shape::Moving,
        rule,
        &Forms {
            t0: false,
            t1: &[T1Form::RawSlices],
            t1b: false,
            libraries: false,
        },
        &format!("1-thread@{label}"),
    )?;
    for case in &mut cases {
        case.config["threads"] = json!(1);
    }
    let bits = t1::bit(t1::POSITION) | t1::bit(t1::VELOCITY);
    for &m in least_batches {
        for (spread, probe) in [
            (Spread::Contiguous, Probe::Loop),
            (Spread::Interleaved, Probe::Loop),
            (Spread::Contiguous, Probe::BorrowsOnly),
            (Spread::Contiguous, Probe::ClaimsOnly),
        ] {
            let measures_the_loop = probe == Probe::Loop;
            let (w, handles) = worlds::t1(&pop, Shape::Moving, rule)?;
            let archetype = *w.matching(bits).first().ok_or("no archetype")?;
            let world = Arc::new(CellWorld::from_world(w));
            let chunks = t1b::chunk_count(&world, archetype).map_err(|e| format!("{e:?}"))?;
            let task = Arc::new(Stealing {
                world: Arc::clone(&world),
                archetype,
                chunks,
                batch: m,
                batches: chunks.div_ceil(m),
                spread,
                cursors: (0..threads).map(|_| Cursor(AtomicUsize::new(0))).collect(),
                step: AtomicU32::new(0),
                version: AtomicU64::new(1),
                probe,
                refused: AtomicUsize::new(0),
                stolen: AtomicUsize::new(0),
            });
            let pool = Pool::new(threads)?;
            let kernel: Box<dyn Kernel> = part_a::integrate_kernel(
                (pool, task, world, handles),
                &pop,
                move |s: &mut (Pool, Arc<Stealing>, Arc<CellWorld>, Vec<Handle>), dt| {
                    s.1.reset();
                    s.1.step.store(dt.to_bits(), Ordering::Relaxed);
                    s.1.version.fetch_add(1, Ordering::Relaxed);
                    let dispatched: Arc<dyn Task> = s.1.clone();
                    s.0.run(&dispatched) && s.1.refused.load(Ordering::Relaxed) == 0
                },
                move |s, i| {
                    if !measures_the_loop {
                        // Nothing was written: the check would read the start positions.
                        return None;
                    }
                    t1b_position(&s.2, *s.3.get(i)?)
                },
            );
            let kernel = if measures_the_loop {
                kernel
            } else {
                skip_check(kernel)
            };
            let form = if measures_the_loop {
                spread.name().to_owned()
            } else {
                format!("{}-{}", spread.name(), probe.name())
            };
            cases.push(Case {
                part: "E",
                op: "A1",
                n,
                candidate: "t1b",
                form: format!("{form}@m{m}@{threads}-threads@{label}"),
                how: match probe {
                    Probe::Loop => "reference loop on persistent workers, batches claimed by an atomic cursor, chunks reached through their cells",
                    Probe::BorrowsOnly => "the same scheduler and borrows, the loop left out",
                    Probe::ClaimsOnly => "the same scheduler, its claims alone: no borrow, no loop",
                },
                config: json!({
                    "threads": threads,
                    "spread": spread.name(),
                    "least_chunks_per_batch": m,
                    "chunks": chunks,
                    "chunk": label,
                    "probe": probe.name(),
                }),
                kernel,
            });
        }
    }
    Ok(cases)
}

/// A load whose check has nothing to read (the borrows alone write nothing).
fn skip_check(inner: Box<dyn Kernel>) -> Box<dyn Kernel> {
    struct Unchecked(Box<dyn Kernel>);
    impl Kernel for Unchecked {
        fn metrics(&self) -> Vec<crate::kernel::Metric> {
            self.0.metrics()
        }
        fn run(&mut self, passes: u64, times: &mut [std::time::Duration]) {
            self.0.run(passes, times);
        }
        fn check(&mut self) -> Result<(), String> {
            // The pass reports a refused borrow as a failure: that part of the check stays.
            match self.0.check() {
                Err(e) if e == "a pass failed" => Err(e),
                _ => Ok(()),
            }
        }
    }
    Box::new(Unchecked(inner))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn every_spread_covers_every_chunk_once() {
        let rule = ChunkRule {
            target_bytes: Some(512),
            min_rows: 8,
            max_rows: 1024,
            spare_per_column: 1,
        };
        let cases = cases(5000, 2, 3, rule, "t", &[1, 4]);
        assert!(cases.is_ok(), "{:?}", cases.as_ref().err());
        let cases = cases.unwrap_or_default();
        assert_eq!(cases.len(), 1 + 2 * 4);
        for mut case in cases {
            let mut times = [Duration::ZERO];
            case.kernel.run(5, &mut times);
            let checked = case.kernel.check();
            assert!(checked.is_ok(), "{}: {checked:?}", case.id());
        }
    }
}
