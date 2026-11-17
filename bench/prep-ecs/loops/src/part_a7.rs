//! A7: the integration of A1 on several threads, in one launch per number of threads (the pool
//! of `bevy_ecs` is a global set once per process). On k threads, every form computes on k
//! threads at most: T0, T1 and `hecs` by `std::thread::scope`, k − 1 threads made at each pass
//! and the last part on the calling thread (none made at k = 1); T1-B on its k persistent
//! workers, the calling thread waiting (a dispatch even at k = 1); `hecs` also by
//! `iter_batched` on a pool of persistent threads of its own; `bevy_ecs` by its parallel queries
//! on its own pool sized to k (its calling thread takes batches too, k batches in all; at k = 1
//! it traverses in sequence on the calling thread). Placement on the performance cores and a
//! class of service are not asked for: both need a call to the system that safe Rust does not
//! offer (README.md, « Protocole »).

use crate::components::{Position, Velocity};
use crate::data::Population;
use crate::kernel::{Case, GroupFields, Kernel};
use crate::part_a::{
    BevyIntegrate, bevy_position, bevy_state, integrate_kernel, pass_kernel, t1_position,
    t1b_position,
};
use crate::pool::{Pool, Task};
use crate::t1::{self, ChunkRule, Handle};
use crate::t1b::{self, CellWorld};
use crate::worlds::{self, Shape};
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering};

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

/// `work` on each part of `parts`: the parts but the last on threads made in a scope, the last
/// on the calling thread (one part: no thread made).
fn scoped<P: Send>(parts: impl DoubleEndedIterator<Item = P>, work: impl Fn(P) + Sync) {
    let mut parts = parts;
    let last = parts.next_back();
    std::thread::scope(|scope| {
        for part in parts {
            let work = &work;
            scope.spawn(move || work(part));
        }
        if let Some(part) = last {
            work(part);
        }
    });
}

/// A pass of T1-B on the persistent workers: each worker takes the stores shared (each task
/// takes them: what the form measures), then its contiguous range of chunks.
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
        let done = self.world.integration_stores().and_then(|stores| {
            stores.integrate_range(self.archetype, range, dt, version, self.borrows_only)
        });
        if done.is_err() {
            self.refused.fetch_add(1, Ordering::Relaxed);
        }
    }
}

type T1State = (t1::World, Vec<usize>, Vec<Handle>);

/// The cases of A7 at `n` entities on `threads` threads.
pub fn cases(pop: &Population, threads: usize, rule: ChunkRule) -> Result<Vec<Case>, String> {
    let n = pop.len();
    let group = GroupFields {
        part: "A",
        op: "A7",
        n,
        config: json!({ "shape": Shape::Moving.name(), "threads": threads }),
    };
    let mut cases = Vec::new();
    let mut case = |candidate: &'static str, form: &str, how: &'static str, kernel| {
        cases.push(group.case(candidate, format!("{form}@{threads}"), how, kernel));
    };

    case(
        "t0",
        "scope",
        "reference loop: the two Vecs cut into one contiguous part per thread, `std::thread::scope` (the last part on the calling thread)",
        integrate_kernel(
            worlds::t0(pop, Shape::Moving),
            pop,
            move |s: &mut worlds::T0, dt| {
                let per = s.positions.len().div_ceil(threads).max(1);
                scoped(
                    s.positions.chunks_mut(per).zip(s.velocities.chunks(per)),
                    |(ps, vs): (&mut [Position], &[Velocity])| {
                        for (p, v) in ps.iter_mut().zip(vs) {
                            *p = p.integrated(v, dt);
                        }
                    },
                );
                true
            },
            |s: &worlds::T0, i| s.positions.get(i).copied(),
        ),
    );

    let (w, handles) = worlds::t1(pop, Shape::Moving, rule)?;
    let archetypes = w.matching(t1::bit(t1::POSITION) | t1::bit(t1::VELOCITY));
    case(
        "t1",
        "scope",
        "reference loop: the chunks of the column cut into one contiguous range per thread, `std::thread::scope` (the last range on the calling thread), each chunk marked at once",
        integrate_kernel(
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
                    scoped(
                        colp.chunks.chunks_mut(per).zip(colv.chunks.chunks(per)),
                        |(gp, gv): (&mut [t1::Chunk<Position>], &[t1::Chunk<Velocity>])| {
                            for (chp, chv) in gp.iter_mut().zip(gv) {
                                t1::integrate_chunk(&mut chp.rows, &chv.rows, dt);
                                chp.bulk_changed = version;
                                chp.changed = version;
                            }
                        },
                    );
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
        let archetype = w
            .single_archetype(t1::bit(t1::POSITION) | t1::bit(t1::VELOCITY))
            .map_err(|e| format!("T1-B: {e}"))?;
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
        let dispatch = |s: &mut (Pool, Arc<RangesTask>, Arc<CellWorld>, Vec<Handle>), dt: f32| {
            s.1.step.store(dt.to_bits(), Ordering::Relaxed);
            let version = s.1.version.fetch_add(1, Ordering::Relaxed) + 1;
            let dispatched: Arc<dyn Task> = s.1.clone();
            (s.0.run(&dispatched) && s.1.refused.load(Ordering::Relaxed) == 0).then_some(version)
        };
        let state = (pool, task, world, handles);
        let kernel: Box<dyn Kernel> = if borrows_only {
            pass_kernel(state, n, move |s, dt| dispatch(s, dt).is_some())
        } else {
            integrate_kernel(
                state,
                pop,
                move |s, dt| {
                    // The versions of the column and the store set once, after the pass, by
                    // the one who dispatched it.
                    dispatch(s, dt).is_some_and(|version| {
                        s.2.integration_stores()
                            .and_then(|stores| stores.mark_written(&[s.1.archetype], version))
                            .is_ok()
                    })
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
                "the same dispatch and the same borrows (the stores shared by each task, each chunk exclusive or shared), the loop left out"
            } else {
                "reference loop on persistent workers: each task takes the stores shared and each chunk through its cell, one contiguous range of chunks per worker; the versions of the column and the store set once after the pass"
            },
            kernel,
        );
    }

    // The rows of a T1 chunk (the batch of the scheduler), and of one part per thread made of
    // whole such batches.
    let rows_per_batch =
        (1usize << rule.shift(size_of::<Position>() + size_of::<Velocity>())).min(n.max(1));
    let rows_per_thread = n.div_ceil(rows_per_batch).div_ceil(threads).max(1) * rows_per_batch;
    let rows_per_thread = u32::try_from(rows_per_thread).map_err(|e| format!("hecs: {e}"))?;
    {
        let (w, entities) = worlds::hecs(pop, Shape::Moving)?;
        case(
            "hecs",
            "iter-batched-scope",
            "its query on `&World` cut by `iter_batched` into one batch per thread (whole T1 chunks of rows), each batch on a thread made in `std::thread::scope`, the last on the calling thread",
            integrate_kernel(
                (w, entities),
                pop,
                move |s: &mut (hecs::World, Vec<hecs::Entity>), dt| {
                    let mut query = s.0.query::<(&mut Position, &Velocity)>();
                    let mut batches = query.iter_batched(rows_per_thread).peekable();
                    std::thread::scope(|scope| {
                        while let Some(batch) = batches.next() {
                            let work = move || batch.for_each(|(p, v)| *p = p.integrated(v, dt));
                            if batches.peek().is_some() {
                                scope.spawn(work);
                            } else {
                                work();
                            }
                        }
                    });
                    true
                },
                |s, i| s.0.get::<&Position>(*s.1.get(i)?).ok().map(|p| *p),
            ),
        );
    }
    {
        let (w, entities) = worlds::hecs(pop, Shape::Moving)?;
        let tasks = bevy_tasks::TaskPoolBuilder::new()
            .num_threads(threads)
            .thread_name("prep-ecs-hecs-pool".to_owned())
            .build();
        case(
            "hecs",
            "iter-batched-pool",
            "its query on `&World` cut by `iter_batched` into one batch per thread (whole T1 chunks of rows), each batch a task on a pool of persistent threads of its own (`bevy_tasks::TaskPool` sized to the threads, not that of bevy_ecs: the form of the switch on workers)",
            integrate_kernel(
                (w, entities, tasks),
                pop,
                move |s: &mut (hecs::World, Vec<hecs::Entity>, bevy_tasks::TaskPool), dt| {
                    let mut query = s.0.query::<(&mut Position, &Velocity)>();
                    let batches = query.iter_batched(rows_per_thread);
                    s.2.scope(|scope| {
                        for batch in batches {
                            scope.spawn(async move {
                                batch.for_each(|(p, v)| *p = p.integrated(v, dt));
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
            integrate_kernel(
                bevy_state(pop, Shape::Moving)?,
                pop,
                move |s: &mut BevyIntegrate, dt| {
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
                bevy_position,
            ),
        );
    }

    case(
        "overhead",
        "scope-empty",
        "`std::thread::scope` making the k − 1 threads of a pass, each doing nothing: what the scoped forms pay per pass besides the loop",
        pass_kernel((), n, move |_, _| {
            scoped(0..threads, |_| {});
            true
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
            pass_kernel((pool, task), n, |s, _| s.0.run(&s.1)),
        );
    }
    Ok(cases)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    #[test]
    fn every_parallel_form_does_the_same_work() {
        let pop = Population::draw(3000, 4, "t");
        let rule = ChunkRule {
            target_bytes: Some(1024),
            min_rows: 8,
            max_rows: 1024,
            spare_per_column: 1,
        };
        for threads in [1, 3] {
            let cases = cases(&pop, threads, rule);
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

    #[test]
    fn a_scope_makes_one_thread_fewer_than_its_parts() {
        let caller = std::thread::current().id();
        let on_caller = std::sync::atomic::AtomicUsize::new(0);
        scoped(0..4, |_| {
            if std::thread::current().id() == caller {
                on_caller.fetch_add(1, Ordering::Relaxed);
            }
        });
        assert_eq!(on_caller.load(Ordering::Relaxed), 1);
        scoped(0..1, |_| assert_eq!(std::thread::current().id(), caller));
    }
}
