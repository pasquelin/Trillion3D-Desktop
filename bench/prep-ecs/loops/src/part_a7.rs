//! A7: the integration of A1 on several threads, in one launch per number of threads (the pool
//! of `bevy_ecs` is a global set once per process). On k threads, every form computes on k
//! threads at most: T0, T1 and `hecs` by `std::thread::scope`, k − 1 threads made at each pass
//! and the last part on the calling thread (none made at k = 1); T1-B on its k persistent
//! workers, the calling thread waiting (a dispatch even at k = 1); `hecs` also by
//! `iter_batched` on a pool of persistent threads of its own; `bevy_ecs` by its parallel queries
//! on its own pool sized to k (its calling thread takes batches too, k batches in all; at k = 1
//! it traverses in sequence on the calling thread). Every thread that computes poses the class
//! of service « interactive » at its start (`class`): the calling thread once per launch, the
//! threads of a pool once when the pool is made (the pools of `bevy_tasks` by their hook of a
//! thread's start), the threads of a scope at each pass, the cost of which the witness
//! `scope-empty` pays too; `scope-empty-unposed`, the same threads made without the pose, gives
//! that of the pose apart. T1 is also measured with the chunks of its column side by side in
//! segments (`scope-segmented`, second round), cut into the same ranges. Placement on the performance cores is not asked for: the system of
//! the measuring machine does not pin a thread to a core (README.md, « Protocole »).

use crate::class::Tally;
use crate::components::{Position, Velocity};
use crate::data::Population;
use crate::fields;
use crate::kernel::{Case, GroupFields, Kernel};
use crate::part_a::{
    BevyIntegrate, bevy_position, bevy_state, integrate_kernel, pass_kernel, t1_position,
    t1b_position,
};
use crate::pool::{Pool, Task};
use crate::segmented::{self, SegmentedWorld};
use crate::t1::{self, ChunkRule, Handle};
use crate::t1b::{self, CellWorld};
use crate::worlds::{self, Shape};
use serde_json::json;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};

/// What the threads of a pool made once read back.
const AT_A_POOL_START: &str = "once per thread, when its pool is made";
/// What the threads of a scope read back.
const AT_EACH_PASS: &str = "at each pass, by each thread the scope makes (read during one untimed pass before the warm-up)";

/// The pool of `bevy_ecs`, sized to `threads` once for the process, each of its threads posing
/// the class at its start; what they read back. An error if it was already made.
pub fn size_bevy_pool(threads: usize) -> Result<Arc<Tally>, String> {
    let classes = Arc::new(Tally::new(AT_A_POOL_START));
    let mut made = false;
    let pool = bevy_tasks::ComputeTaskPool::get_or_init(|| {
        made = true;
        posed_pool(threads, &classes).build()
    });
    if made && pool.thread_num() == threads {
        Ok(classes)
    } else {
        Err(format!(
            "the pool of bevy_ecs could not be sized to {threads} threads"
        ))
    }
}

/// A pool of `bevy_tasks` of `threads` threads, each posing the class of `classes` at its
/// start (the hook of `bevy_tasks` for a thread's start) and reading it back.
fn posed_pool(threads: usize, classes: &Arc<Tally>) -> bevy_tasks::TaskPoolBuilder {
    let classes = Arc::clone(classes);
    bevy_tasks::TaskPoolBuilder::new()
        .num_threads(threads)
        .on_thread_spawn(move || classes.pose_and_read())
}

/// `work` on each part of `parts`, taken in order: the parts but the last on threads made in a
/// scope, each posing the class of `classes` first (none: no pose), the last on the calling
/// thread (one part: no thread made).
fn scoped<P: Send>(
    parts: impl Iterator<Item = P>,
    classes: Option<&Tally>,
    work: impl Fn(P) + Sync,
) {
    let mut parts = parts.peekable();
    std::thread::scope(|scope| {
        while let Some(part) = parts.next() {
            if parts.peek().is_none() {
                work(part);
                break;
            }
            let work = &work;
            scope.spawn(move || {
                if let Some(classes) = classes {
                    classes.pose();
                }
                work(part);
            });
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

/// The cases of A7 at `n` entities on `threads` threads; `bevy_classes`: what the threads of
/// the pool of `bevy_ecs` read back.
pub fn cases(
    pop: &Population,
    threads: usize,
    rule: ChunkRule,
    bevy_classes: &Arc<Tally>,
) -> Result<Vec<Case>, String> {
    let n = pop.len();
    // The rows of a T1 chunk (the batch of the scheduler), and of one part per thread made of
    // whole such batches: the batches `hecs` is given, so that it walks the same parts. Read
    // from a built world of T1 (one column without chunks: one batch of every row).
    let layout = worlds::chunk_layout(rule, Shape::Moving, false)?;
    let rows_per_batch = layout.rows_per_chunk.unwrap_or(n).min(n).max(1);
    let rows_per_thread = n.div_ceil(rows_per_batch).div_ceil(threads).max(1) * rows_per_batch;
    let group = GroupFields {
        part: fields::A,
        op: fields::A7,
        n,
        config: json!({
            "shape": Shape::Moving.name(),
            fields::THREADS: threads,
            "chunk_layout": layout.json(),
            "hecs_rows_per_batch": rows_per_thread,
        }),
    };
    let rows_per_thread = u32::try_from(rows_per_thread).map_err(|e| format!("hecs: {e}"))?;
    let mut cases = Vec::new();
    let mut case = |candidate: &'static str,
                    form: &str,
                    how: &'static str,
                    kernel,
                    classes: Option<&Arc<Tally>>| {
        let mut made = group.case(candidate, format!("{form}@{threads}"), how, kernel);
        made.classes = classes.cloned();
        cases.push(made);
    };
    let scope_classes = || Arc::new(Tally::new(AT_EACH_PASS));
    let pool_classes = || Arc::new(Tally::new(AT_A_POOL_START));

    let classes = scope_classes();
    let posing = Arc::clone(&classes);
    case(
        fields::T0,
        "scope",
        "reference loop: the two Vecs cut into one contiguous part per thread, `std::thread::scope` (the last part on the calling thread)",
        integrate_kernel(
            worlds::t0(pop, Shape::Moving),
            pop,
            move |s: &mut worlds::T0, dt| {
                let per = s.positions.len().div_ceil(threads).max(1);
                scoped(
                    s.positions.chunks_mut(per).zip(s.velocities.chunks(per)),
                    Some(&posing),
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
        Some(&classes),
    );

    let (w, handles) = worlds::t1(pop, Shape::Moving, rule)?;
    let archetypes = w.matching(t1::bit(t1::POSITION) | t1::bit(t1::VELOCITY));
    let classes = scope_classes();
    let posing = Arc::clone(&classes);
    case(
        fields::T1,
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
                        Some(&posing),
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
        Some(&classes),
    );

    let (w, handles) = worlds::t1(pop, Shape::Moving, rule)?;
    let archetypes = w.matching(t1::bit(t1::POSITION) | t1::bit(t1::VELOCITY));
    let s = SegmentedWorld::of_the_witness(w, rule.segment_blocks)?;
    let classes = scope_classes();
    let posing = Arc::clone(&classes);
    case(
        fields::T1,
        "scope-segmented",
        "reference loop: the chunks of the column side by side in segments (second round, correction 2), cut into one contiguous range of chunks per thread as `scope` cuts them (a range is the end of a segment, whole segments, the start of the next, cut by `split_at_mut`), the velocities cut at the same places and walked with them, `std::thread::scope` (the last range on the calling thread), each chunk marked at once",
        integrate_kernel(
            (s, archetypes, handles),
            pop,
            move |s: &mut (SegmentedWorld, Vec<usize>, Vec<Handle>), dt| {
                let version = s.0.next_version();
                let (ps, vs) = (&mut s.0.positions, &s.0.velocities);
                for &a in &s.1 {
                    let (Some(colp), Some(colv)) = (ps.column_mut(a), vs.column(a)) else {
                        return false;
                    };
                    let rows_per_chunk = colp.rows_per_chunk();
                    let per = colp.chunks.len().div_ceil(threads).max(1);
                    let missed = AtomicBool::new(false);
                    scoped(
                        colp.cut(per).zip(colv.read_cut(per)),
                        Some(&posing),
                        |(part, vs)| {
                            if !segmented::integrate_part(part, vs, rows_per_chunk, dt, version) {
                                missed.store(true, Ordering::Relaxed);
                            }
                        },
                    );
                    if missed.load(Ordering::Relaxed) {
                        return false;
                    }
                    colp.version = version;
                }
                ps.version = version;
                true
            },
            |s, i| s.0.position(*s.2.get(i)?),
        ),
        Some(&classes),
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
        let classes = pool_classes();
        let pool = Pool::new(threads, Some(Arc::clone(&classes)))?;
        let dispatch = |s: &mut (Pool, Arc<RangesTask>, Arc<CellWorld>, Vec<Handle>), dt: f32| {
            let task = &s.1;
            t1b::dispatch_pass(&s.0, task, &task.step, &task.version, &task.refused, dt)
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
                    let version = dispatch(s, dt);
                    t1b::mark_pass_written(&s.2, s.1.archetype, version)
                },
                |s, i| t1b_position(&s.2, *s.3.get(i)?),
            )
        };
        case(
            fields::T1B,
            if borrows_only {
                fields::WORKERS_BORROWS_ONLY
            } else {
                "workers"
            },
            if borrows_only {
                "the same dispatch and the same borrows (the stores shared by each task, each chunk exclusive or shared), the loop left out"
            } else {
                "reference loop on persistent workers: each task takes the stores shared and each chunk through its cell, one contiguous range of chunks per worker; the versions of the column and the store set once after the pass"
            },
            kernel,
            Some(&classes),
        );
    }

    {
        let (w, entities) = worlds::hecs(pop, Shape::Moving)?;
        let classes = scope_classes();
        let posing = Arc::clone(&classes);
        case(
            fields::HECS,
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
                                let posing = &posing;
                                scope.spawn(move || {
                                    posing.pose();
                                    work();
                                });
                            } else {
                                work();
                            }
                        }
                    });
                    true
                },
                |s, i| s.0.get::<&Position>(*s.1.get(i)?).ok().map(|p| *p),
            ),
            Some(&classes),
        );
    }
    {
        let (w, entities) = worlds::hecs(pop, Shape::Moving)?;
        let classes = pool_classes();
        let tasks = posed_pool(threads, &classes)
            .thread_name("prep-ecs-hecs-pool".to_owned())
            .build();
        case(
            fields::HECS,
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
            Some(&classes),
        );
    }

    for contiguous in [false, true] {
        case(
            fields::BEVY_ECS,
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
            Some(bevy_classes),
        );
    }

    let classes = scope_classes();
    let posing = Arc::clone(&classes);
    case(
        fields::OVERHEAD,
        fields::SCOPE_EMPTY,
        "`std::thread::scope` making the k − 1 threads of a pass, each posing the class and doing nothing else: what the scoped forms pay per pass besides the loop",
        pass_kernel((), n, move |_, _| {
            scoped(0..threads, Some(&posing), |_| {});
            true
        }),
        Some(&classes),
    );
    case(
        fields::OVERHEAD,
        fields::SCOPE_EMPTY_UNPOSED,
        "`scope-empty` less the pose: the same k − 1 threads of a pass, doing nothing, the class not posed; what `scope-empty` costs more is the pose",
        pass_kernel((), n, move |_, _| {
            scoped(0..threads, None, |_| {});
            true
        }),
        None,
    );
    {
        struct Nothing;
        impl Task for Nothing {
            fn run(&self, _: usize, _: usize) {}
        }
        let classes = pool_classes();
        let pool = Pool::new(threads, Some(Arc::clone(&classes)))?;
        let task: Arc<dyn Task> = Arc::new(Nothing);
        case(
            fields::OVERHEAD,
            fields::WORKERS_EMPTY,
            "a dispatch to the persistent workers, each doing nothing: what T1-B pays per pass besides its borrows and its loop",
            pass_kernel((pool, task), n, |s, _| s.0.run(&s.1)),
            Some(&classes),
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
            segment_blocks: 4,
        };
        for threads in [1, 3] {
            let cases = cases(&pop, threads, rule, &Arc::new(Tally::new("test")));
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

    /// Set in the process that [`a_timed_pass_allocates_no_more_than_its_witness`] launches for
    /// [`passes_counted_alone`]: the count of the allocations is global to the process, so it
    /// runs alone there, no other test beside it.
    const COUNTING_ALONE: &str = "PREP_ECS_LOOPS_COUNTING_ALONE";

    /// The witness of the scope forms: its pass makes the threads of a `std::thread::scope`,
    /// and allocates in every window at more than one thread while the counter is on.
    const SCOPE_WITNESS: &str = "overhead/scope-empty";

    /// The witness of overhead whose pass makes the same threads, or dispatches to the same
    /// workers, as each parallel form of ours or of `hecs` on our threads: what the form
    /// allocates beyond it would be its own allocation in the timed pass.
    const WITNESS_OF: [(&str, &str); 6] = [
        ("t0/scope", SCOPE_WITNESS),
        ("t1/scope", SCOPE_WITNESS),
        ("t1/scope-segmented", SCOPE_WITNESS),
        ("hecs/iter-batched-scope", SCOPE_WITNESS),
        ("t1b/workers", "overhead/workers-empty"),
        ("t1b/workers-borrows-only", "overhead/workers-empty"),
    ];

    #[test]
    fn a_timed_pass_allocates_no_more_than_its_witness() {
        // The check that the counter is on reads the scope witness: it must be counted.
        assert!(WITNESS_OF.iter().any(|(_, w)| *w == SCOPE_WITNESS));
        let exe = std::env::current_exe();
        assert!(exe.is_ok(), "{exe:?}");
        let Ok(exe) = exe else { return };
        let out = std::process::Command::new(exe)
            .args([
                "--exact",
                "part_a7::tests::passes_counted_alone",
                "--ignored",
                "--test-threads=1",
                "--nocapture",
            ])
            .env(COUNTING_ALONE, "1")
            .output();
        assert!(out.is_ok(), "{out:?}");
        let Ok(out) = out else { return };
        let said = format!(
            "{}{}",
            String::from_utf8_lossy(&out.stdout),
            String::from_utf8_lossy(&out.stderr)
        );
        assert!(out.status.success(), "{said}");
        // The test ran there, not filtered out.
        assert!(said.contains("1 passed"), "{said}");
    }

    /// Run only in the process launched for it (see [`COUNTING_ALONE`]; ignored in a plain
    /// `cargo test`, where it would count beside other tests): in every A7 form of ours, and in
    /// `hecs` on threads of a scope, the allocations of the timed passes, after a warm-up, are
    /// those of the witness that makes the same threads or the same dispatch (std's scope and
    /// its threads, which every scoped form pays alike); the loops, the borrows, the cuts and
    /// the query of `hecs` add none. `bevy_ecs` is left out (its pool is set once per process
    /// by the launch of A7, its parallel query is serial without the variant
    /// `bevy-multi-threaded`), and so is the pool of `hecs`: what they allocate is inside the
    /// call to their library.
    #[test]
    #[ignore = "launched alone by a_timed_pass_allocates_no_more_than_its_witness"]
    fn passes_counted_alone() {
        assert!(
            std::env::var_os(COUNTING_ALONE).is_some(),
            "to be launched alone, by a_timed_pass_allocates_no_more_than_its_witness"
        );
        const WARMUP: u64 = 3;
        const PASSES: u64 = 8;
        const WINDOWS: usize = 5;
        const ATTEMPTS: usize = 5;
        // 96 chunks of 32 rows: three whole parts at three threads, in every form.
        let pop = Population::draw(3072, 5, "t");
        let rule = ChunkRule {
            target_bytes: Some(1024),
            min_rows: 8,
            max_rows: 1024,
            spare_per_column: 1,
            segment_blocks: 4,
        };
        let name_of = |c: &Case| {
            let form = c.form.split('@').next().unwrap_or_default();
            format!("{}/{form}", c.candidate)
        };
        // The (allocations, reallocations) of each window of PASSES passes of the form `name`
        // on `threads` threads, after a warm-up. Each form is counted alone: the cases are
        // made again and every other one dropped (with its threads) before it runs. Making a
        // thread allocates more when other threads are alive in the process (seen: the scope
        // witness at three threads, 7 allocations a pass alone, 9 to 11 beside nine idle
        // threads, whatever the form), so every count is made in the same state, one case
        // alive. Every window is kept: an allocation that comes back only now and then is seen.
        let count = |name: &str, threads: usize| -> Vec<(u64, u64)> {
            let made = cases(&pop, threads, rule, &Arc::new(Tally::new("test")));
            assert!(made.is_ok(), "{:?}", made.as_ref().err());
            let case = made
                .unwrap_or_default()
                .into_iter()
                .find(|c| name_of(c) == name);
            assert!(case.is_some(), "{name} not made");
            let Some(mut case) = case else {
                return Vec::new();
            };
            let mut times = vec![Duration::ZERO; case.kernel.metrics().len()];
            case.kernel.run(WARMUP, &mut times);
            let mut windows = Vec::with_capacity(WINDOWS);
            for _ in 0..WINDOWS {
                let c =
                    crate::alloc_count::per_pass(PASSES, || case.kernel.run(PASSES, &mut times));
                assert!(c.is_some(), "the tests count allocations");
                let c = c.unwrap_or_default();
                let total = |key: &str| {
                    let read = c[key].as_u64();
                    assert!(read.is_some(), "{name}: no count '{key}' in {c}");
                    read.unwrap_or_default()
                };
                windows.push((total("allocations"), total("reallocations")));
            }
            let checked = case.kernel.check();
            assert!(checked.is_ok(), "{}: {checked:?}", case.id());
            windows
        };
        for threads in [1, 3] {
            for (form, witness) in WITNESS_OF {
                // Every window of the form is every window of its witness. Std's channels,
                // which carry the dispatch of the workers, allocate a few times now and then
                // when the machine is loaded (seen beside other tests: 2 or 3 in one window, in
                // the form and in its witness alike): a form and its witness are counted again,
                // up to ATTEMPTS times, until one count of both is steady. An allocation of the
                // form itself, back at least once every WINDOWS × PASSES passes, would be in
                // every count, and fail it.
                let mut seen = Vec::new();
                let held = (0..ATTEMPTS).any(|_| {
                    let (got, expected) = (count(form, threads), count(witness, threads));
                    // The counter is on: the threads a scope makes, at more than one thread,
                    // allocate in every window.
                    if threads > 1 && witness == SCOPE_WITNESS {
                        assert!(
                            !expected.is_empty() && expected.iter().all(|w| w.0 > 0),
                            "no allocation counted where std's scope allocates: {expected:?}"
                        );
                    }
                    let first = expected.first().copied();
                    let steady =
                        first.is_some() && got.iter().chain(&expected).all(|w| Some(*w) == first);
                    seen.push((got, expected));
                    steady
                });
                eprintln!("{form} against {witness}, at {threads} threads: {seen:?}");
                assert!(
                    held,
                    "{form} against {witness}, at {threads} threads, never steady: {seen:?}"
                );
            }
        }
    }

    #[test]
    fn a_scope_makes_one_thread_fewer_than_its_parts() {
        let caller = std::thread::current().id();
        let on_caller = std::sync::atomic::AtomicUsize::new(0);
        let classes = Tally::new("test");
        classes.reading(true);
        scoped(0..4, Some(&classes), |_| {
            if std::thread::current().id() == caller {
                on_caller.fetch_add(1, Ordering::Relaxed);
            }
        });
        assert_eq!(on_caller.load(Ordering::Relaxed), 1);
        // Each thread made posed the class and read it back; the calling thread did not.
        assert_eq!(classes.summary()["threads_read"], 3);
        scoped(0..1, Some(&classes), |_| {
            assert_eq!(std::thread::current().id(), caller)
        });
        assert_eq!(classes.summary()["threads_read"], 3);
    }
}
