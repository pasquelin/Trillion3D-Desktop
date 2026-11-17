//! Part E: the parallel traversal of A1 on the persistent workers, the chunks given either as
//! one contiguous range per worker (stealing only once its own range is done) or one by one in
//! turn (round robin), cut into batches of at least `m` chunks (`tasks.min_blocks_per_batch`
//! of the scheduler), at two chunk sizes. Each chunk is reached through its cell (witness
//! T1-B): claiming a batch is one atomic operation on a cursor; the cell proves, in safe Rust,
//! that no two workers hold the same chunk. Each task takes the stores shared once, before its
//! batches; the one who dispatched the pass sets the versions of the column and the store once,
//! after it.

use crate::data::Population;
use crate::kernel::{Case, Kernel};
use crate::part_a::{self, Forms, T1Form, t1b_position};
use crate::pool::{CacheLine, Pool, Task};
use crate::t1::{self, ChunkRule, Handle};
use crate::t1b::{self, CellWorld};
use crate::worlds::{self, Shape};
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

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
    /// The cursor of each worker's own sequence, each on its own line of cache.
    cursors: Vec<CacheLine<AtomicUsize>>,
    step: AtomicU32,
    version: AtomicU64,
    probe: Probe,
    refused: AtomicUsize,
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
            c.store(0, Ordering::Relaxed);
        }
    }
}

impl Task for Stealing {
    fn run(&self, worker: usize, workers: usize) {
        let dt = f32::from_bits(self.step.load(Ordering::Relaxed));
        let version = self.version.load(Ordering::Relaxed);
        // The stores taken shared once by the task, before its batches (the claims alone take
        // nothing).
        let stores = if self.probe == Probe::ClaimsOnly {
            None
        } else {
            match self.world.integration_stores() {
                Ok(stores) => Some(stores),
                Err(_) => {
                    self.refused.fetch_add(1, Ordering::Relaxed);
                    return;
                }
            }
        };
        for o in 0..workers {
            let t = (worker + o) % workers;
            let Some(cursor) = self.cursors.get(t) else {
                continue;
            };
            loop {
                let i = cursor.fetch_add(1, Ordering::Relaxed);
                let Some(b) = self.own(t, i, workers) else {
                    break;
                };
                let range = b * self.batch..((b + 1) * self.batch).min(self.chunks);
                let Some(stores) = &stores else {
                    std::hint::black_box(range);
                    continue;
                };
                let borrows_only = self.probe == Probe::BorrowsOnly;
                if stores
                    .integrate_range(self.archetype, range, dt, version, borrows_only)
                    .is_err()
                {
                    self.refused.fetch_add(1, Ordering::Relaxed);
                }
            }
        }
    }
}

/// The cases of E at one chunk size: the sequential baselines (T1 on one thread, and the same
/// scheduler as below on one worker at every least batch), and the stealing scheduler in both
/// spreads at every least batch, with its two probes.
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
    // On one worker, the scheduler's own baseline (its dispatch and its borrows paid as on k):
    // made only when k is more than one, the k cases being their own baseline otherwise.
    let one_worker = (threads > 1).then_some((1, Spread::Contiguous, Probe::Loop));
    for &m in least_batches {
        for (workers, spread, probe) in one_worker.into_iter().chain([
            (threads, Spread::Contiguous, Probe::Loop),
            (threads, Spread::Interleaved, Probe::Loop),
            (threads, Spread::Contiguous, Probe::BorrowsOnly),
            (threads, Spread::Contiguous, Probe::ClaimsOnly),
        ]) {
            let (w, handles) = worlds::t1(&pop, Shape::Moving, rule)?;
            let archetype = w.single_archetype(bits)?;
            let world = Arc::new(CellWorld::from_world(w));
            let chunks = t1b::chunk_count(&world, archetype).map_err(|e| format!("{e:?}"))?;
            let task = Arc::new(Stealing {
                world: Arc::clone(&world),
                archetype,
                chunks,
                batch: m,
                batches: chunks.div_ceil(m),
                spread,
                cursors: (0..workers)
                    .map(|_| CacheLine(AtomicUsize::new(0)))
                    .collect(),
                step: AtomicU32::new(0),
                version: AtomicU64::new(1),
                probe,
                refused: AtomicUsize::new(0),
            });
            let state = (Pool::new(workers)?, task, world, handles);
            // One pass: the cursors reset, the step and the version given, the pass dispatched;
            // its version when every task did its work.
            let dispatch = |s: &mut (Pool, Arc<Stealing>, Arc<CellWorld>, Vec<Handle>), dt: f32| {
                s.1.reset();
                s.1.step.store(dt.to_bits(), Ordering::Relaxed);
                let version = s.1.version.fetch_add(1, Ordering::Relaxed) + 1;
                let dispatched: Arc<dyn Task> = s.1.clone();
                (s.0.run(&dispatched) && s.1.refused.load(Ordering::Relaxed) == 0)
                    .then_some(version)
            };
            let kernel: Box<dyn Kernel> = if probe == Probe::Loop {
                part_a::integrate_kernel(
                    state,
                    &pop,
                    move |s, dt| {
                        dispatch(s, dt).is_some_and(|version| {
                            s.2.integration_stores()
                                .and_then(|stores| stores.mark_written(&[s.1.archetype], version))
                                .is_ok()
                        })
                    },
                    |s, i| t1b_position(&s.2, *s.3.get(i)?),
                )
            } else {
                // Nothing written: no position to read back, only each pass's own answer.
                part_a::pass_kernel(state, n, move |s, dt| dispatch(s, dt).is_some())
            };
            let form = if probe == Probe::Loop {
                spread.name().to_owned()
            } else {
                format!("{}-{}", spread.name(), probe.name())
            };
            cases.push(Case {
                part: "E",
                op: "A1",
                n,
                candidate: "t1b",
                form: format!("{form}@m{m}@{workers}-threads@{label}"),
                how: match probe {
                    Probe::Loop => "reference loop on persistent workers, batches claimed by an atomic cursor, chunks reached through their cells, the stores taken once per task",
                    Probe::BorrowsOnly => "the same scheduler and borrows, the loop left out",
                    Probe::ClaimsOnly => "the same scheduler, its claims alone: no borrow, no loop",
                },
                config: json!({
                    "threads": workers,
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
        assert_eq!(cases.len(), 1 + 2 * 5);
        for mut case in cases {
            let mut times = [Duration::ZERO];
            case.kernel.run(5, &mut times);
            let checked = case.kernel.check();
            assert!(checked.is_ok(), "{}: {checked:?}", case.id());
        }
    }
}
