//! A7: the integration of A1 on several threads, in one launch per number of threads (the pool
//! of `bevy_ecs` is a global set once per process). T0 and T1 by `std::thread::scope` (threads
//! made at each pass), T1-B on its persistent workers, `hecs` by `iter_batched` in
//! `std::thread::scope`, `bevy_ecs` by its parallel queries on its own pool sized to the same
//! number. Placement on the performance cores and a class of service are not asked for: both
//! need a call to the system that safe Rust does not offer (README.md, « Limites »).

use crate::components::{Position, Velocity};
use crate::data::Population;
use crate::kernel::{Case, Kernel, Metric, timed_whole};
use crate::part_a::{t1_position, t1b_position};
use crate::pool::{Pool, Task};
use crate::t1::{self, ChunkRule, Handle};
use crate::t1b::{self, CellWorld};
use crate::worlds::{self, Shape};
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::time::Duration;

/// The pool of `bevy_ecs`, sized to `threads` once for the process. False if it was already
/// sized otherwise.
pub fn size_bevy_pool(threads: usize) -> bool {
    let pool = bevy_tasks::ComputeTaskPool::get_or_init(|| {
        bevy_tasks::TaskPoolBuilder::new()
            .num_threads(threads)
            .build()
    });
    pool.thread_num() == threads
}

/// The work of a pass with nothing in it (the cost of making threads, or of dispatching to
/// workers): what the parallel forms pay besides the loop, divided by the same entities.
struct Overhead<F> {
    pass: F,
    n: usize,
}

impl<F: FnMut()> Kernel for Overhead<F> {
    fn metrics(&self) -> Vec<Metric> {
        vec![Metric::new("pass", "entity", self.n)]
    }

    fn run(&mut self, passes: u64, times: &mut [Duration]) {
        let mut done = 0;
        let pass = &mut self.pass;
        timed_whole(times, passes, &mut done, |_| pass());
    }

    fn check(&mut self) -> Result<(), String> {
        Ok(())
    }
}

/// A pass of T1-B on the persistent workers: each worker takes its contiguous range of chunks.
struct RangesTask {
    world: Arc<CellWorld>,
    archetype: usize,
    chunks: usize,
    step: AtomicU32,
    version: AtomicU64,
    borrows_only: bool,
    refused: AtomicUsize,
}

impl Task for RangesTask {
    fn run(&self, worker: usize, workers: usize) {
        let range = worker * self.chunks / workers..(worker + 1) * self.chunks / workers;
        let dt = f32::from_bits(self.step.load(Ordering::Relaxed));
        let version = self.version.load(Ordering::Relaxed);
        if t1b::integrate_range(
            &self.world,
            self.archetype,
            range,
            dt,
            version,
            self.borrows_only,
        )
        .is_err()
        {
            self.refused.fetch_add(1, Ordering::Relaxed);
        }
    }
}

type T1State = (t1::World, Vec<usize>, Vec<Handle>);

/// The cases of A7 at `n` entities on `threads` threads.
pub fn cases(pop: &Population, threads: usize, rule: ChunkRule) -> Result<Vec<Case>, String> {
    let n = pop.len();
    let config = json!({ "shape": Shape::Moving.name(), "threads": threads });
    let mut cases = Vec::new();
    let mut case = |candidate: &'static str, form: &str, how: &'static str, kernel| {
        cases.push(Case {
            part: "A",
            op: "A7",
            n,
            candidate,
            form: format!("{form}@{threads}"),
            how,
            config: config.clone(),
            kernel,
        });
    };
    let check_entities = |s: &worlds::T0, i: usize| s.positions.get(i).copied();

    case(
        "t0",
        "scope",
        "reference loop: the two Vecs cut into one contiguous part per thread, `std::thread::scope`",
        crate::part_a::integrate_kernel(
            worlds::t0(pop, Shape::Moving),
            pop,
            move |s: &mut worlds::T0, dt| {
                let per = s.positions.len().div_ceil(threads).max(1);
                std::thread::scope(|scope| {
                    for (ps, vs) in s.positions.chunks_mut(per).zip(s.velocities.chunks(per)) {
                        scope.spawn(move || {
                            for (p, v) in ps.iter_mut().zip(vs) {
                                *p = p.integrated(v, dt);
                            }
                        });
                    }
                });
                true
            },
            check_entities,
        ),
    );

    let (w, handles) = worlds::t1(pop, Shape::Moving, rule)?;
    let archetypes = w.matching(t1::bit(t1::POSITION) | t1::bit(t1::VELOCITY));
    case(
        "t1",
        "scope",
        "reference loop: the chunks of the column cut into one contiguous range per thread, `std::thread::scope`, each chunk marked at once",
        crate::part_a::integrate_kernel(
            (w, archetypes, handles),
            pop,
            move |s: &mut T1State, dt| {
                let version = s.0.next_version();
                let Some((ps, vs)) = s.0.pair_mut::<Position, Velocity>() else {
                    return false;
                };
                for &a in &s.1 {
                    let (Some(cp), Some(cv)) = (ps.column_index(a), vs.column_index(a)) else {
                        return false;
                    };
                    let (Some(colp), Some(colv)) = (ps.columns.get_mut(cp), vs.columns.get(cv))
                    else {
                        return false;
                    };
                    let per = colp.chunks.len().div_ceil(threads).max(1);
                    std::thread::scope(|scope| {
                        for (gp, gv) in colp.chunks.chunks_mut(per).zip(colv.chunks.chunks(per)) {
                            scope.spawn(move || {
                                for (chp, chv) in gp.iter_mut().zip(gv) {
                                    t1::integrate_chunk(&mut chp.rows, &chv.rows, dt);
                                    chp.bulk_changed = version;
                                    chp.changed = version;
                                }
                            });
                        }
                    });
                    colp.version = version;
                }
                ps.version = version;
                true
            },
            |s, i| t1_position(&s.0, *s.2.get(i)?),
        ),
    );

    for borrows_only in [false, true] {
        let (w, handles) = worlds::t1(pop, Shape::Moving, rule)?;
        let archetype = *w
            .matching(t1::bit(t1::POSITION) | t1::bit(t1::VELOCITY))
            .first()
            .ok_or("T1-B: no archetype")?;
        let world = Arc::new(CellWorld::from_world(w));
        let chunks = t1b::chunk_count(&world, archetype).map_err(|e| format!("T1-B: {e:?}"))?;
        let task = Arc::new(RangesTask {
            world: Arc::clone(&world),
            archetype,
            chunks,
            step: AtomicU32::new(0),
            version: AtomicU64::new(1),
            borrows_only,
            refused: AtomicUsize::new(0),
        });
        let pool = Pool::new(threads)?;
        let kernel: Box<dyn Kernel> = if borrows_only {
            Box::new(Overhead {
                pass: move || {
                    let dispatched: Arc<dyn Task> = task.clone();
                    let _ = pool.run(&dispatched);
                },
                n,
            })
        } else {
            crate::part_a::integrate_kernel(
                (pool, task, world, handles),
                pop,
                |s: &mut (Pool, Arc<RangesTask>, Arc<CellWorld>, Vec<Handle>), dt| {
                    s.1.step.store(dt.to_bits(), Ordering::Relaxed);
                    s.1.version.fetch_add(1, Ordering::Relaxed);
                    let dispatched: Arc<dyn Task> = s.1.clone();
                    s.0.run(&dispatched) && s.1.refused.load(Ordering::Relaxed) == 0
                },
                |s, i| t1b_position(&s.2, *s.3.get(i)?),
            )
        };
        case(
            "t1b",
            if borrows_only {
                "workers-borrows-only"
            } else {
                "workers"
            },
            if borrows_only {
                "the same dispatch and the same borrows (stores shared, each chunk exclusive or shared), the loop left out"
            } else {
                "reference loop on persistent workers: each task takes the stores shared and each chunk through its cell, one contiguous range of chunks per worker"
            },
            kernel,
        );
    }

    {
        let (w, entities) = worlds::hecs(pop, Shape::Moving)?;
        let rows_per_batch = 1u32
            << rule
                .shift(size_of::<Position>() + size_of::<Velocity>())
                .min(31);
        case(
            "hecs",
            "iter-batched-scope",
            "its query on `&World` cut by `iter_batched` (batches of the rows of a T1 chunk), the batches cut into one contiguous range per thread, `std::thread::scope`",
            crate::part_a::integrate_kernel(
                (w, entities),
                pop,
                move |s: &mut (hecs::World, Vec<hecs::Entity>), dt| {
                    let mut query = s.0.query::<(&mut Position, &Velocity)>();
                    let mut batches: Vec<_> = query.iter_batched(rows_per_batch).collect();
                    let per = batches.len().div_ceil(threads).max(1);
                    std::thread::scope(|scope| {
                        for group in batches.chunks_mut(per) {
                            scope.spawn(move || {
                                for batch in group.iter_mut() {
                                    for (p, v) in batch {
                                        *p = p.integrated(v, dt);
                                    }
                                }
                            });
                        }
                    });
                    true
                },
                |s, i| s.0.get::<&Position>(*s.1.get(i)?).ok().map(|p| *p),
            ),
        );
    }

    for contiguous in [false, true] {
        let (mut w, entities) = worlds::bevy(pop, Shape::Moving)?;
        let state = w.query::<(&mut Position, &Velocity)>();
        case(
            "bevy_ecs",
            if contiguous {
                "contiguous-par-iter"
            } else {
                "par-iter"
            },
            if contiguous {
                "its parallel contiguous query (`QueryState::contiguous_par_iter_mut`) on its `ComputeTaskPool` sized to the threads"
            } else {
                "its parallel query (`QueryState::par_iter_mut`) on its `ComputeTaskPool` sized to the threads"
            },
            crate::part_a::integrate_kernel(
                (w, state, entities),
                pop,
                move |s: &mut crate::part_a::BevyIntegrate, dt| {
                    if contiguous {
                        let Ok(par) = s.1.contiguous_par_iter_mut(&mut s.0) else {
                            return false;
                        };
                        par.for_each(|(mut ps, vs)| {
                            let ps: &mut [Position] = &mut ps;
                            for (p, v) in ps.iter_mut().zip(vs) {
                                *p = p.integrated(v, dt);
                            }
                        });
                    } else {
                        s.1.par_iter_mut(&mut s.0).for_each(|(mut p, v)| {
                            *p = p.integrated(v, dt);
                        });
                    }
                    true
                },
                |s, i| s.0.get::<Position>(*s.2.get(i)?).copied(),
            ),
        );
    }

    case(
        "overhead",
        "scope-empty",
        "`std::thread::scope` making the threads of a pass, each doing nothing: what the scoped forms pay per pass besides the loop",
        Box::new(Overhead {
            pass: move || {
                std::thread::scope(|scope| {
                    for _ in 0..threads {
                        scope.spawn(|| {});
                    }
                });
            },
            n,
        }),
    );
    {
        struct Nothing;
        impl Task for Nothing {
            fn run(&self, _: usize, _: usize) {}
        }
        let pool = Pool::new(threads)?;
        let task: Arc<dyn Task> = Arc::new(Nothing);
        case(
            "overhead",
            "workers-empty",
            "a dispatch to the persistent workers, each doing nothing: what T1-B pays per pass besides its borrows and its loop",
            Box::new(Overhead {
                pass: move || {
                    let _ = pool.run(&task);
                },
                n,
            }),
        );
    }
    Ok(cases)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_parallel_form_does_the_same_work() {
        let pop = Population::draw(3000, 4, "t");
        let rule = ChunkRule {
            target_bytes: Some(1024),
            min_rows: 8,
            max_rows: 1024,
            spare_per_column: 1,
        };
        let cases = cases(&pop, 3, rule);
        assert!(cases.is_ok(), "{:?}", cases.as_ref().err());
        for mut case in cases.unwrap_or_default() {
            if case.id().contains("bevy_ecs") {
                // The pool of bevy_ecs is set once per process, by the launch of A7.
                continue;
            }
            let mut times = vec![Duration::ZERO; case.kernel.metrics().len()];
            case.kernel.run(3, &mut times);
            let checked = case.kernel.check();
            assert!(checked.is_ok(), "{}: {checked:?}", case.id());
        }
    }
}
