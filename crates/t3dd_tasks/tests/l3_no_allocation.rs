//! No allocation in steady state for the graphs (docs/design/ordonnanceur.md §6, §3.22, C-2):
//! lots of steps re-armed, ranges cut, children, values per participant and outputs ranged by
//! block; then rafales of resimulation between steps and services, on the three graphs of a
//! track that predicts (`burst_rearms_and_never_overlaps`). The counting allocator of
//! t3dd_alloc sees every allocation of the process; the tests of this program take turns, so
//! that a window never sees another test.

mod l3_common;

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Instant;

use l3_common::{
    Excl, Harness, LIMIT, MODULE, Par, Track, back_track, config, drain_fillers, excl, fill_queues,
    one_level, par, small_queues, step_end, track, within,
};
use t3dd_alloc::counting::AllocationWindow;
use t3dd_tasks::{
    Band, BlockOutput, ExclusiveOutcome, GraphSpec, NoThreads, NodeKind, NodeOrigin, NodeSpec,
    RunOutcome, TaskContext, TaskKind, TaskPayload, VersionBase, WorkPlan, WorkerLocal,
};

t3dd_alloc::install_counting_allocator!();

/// One test at a time in this program.
static TURN: Mutex<()> = Mutex::new(());

/// The children run.
static CHILDREN: AtomicU64 = AtomicU64::new(0);

fn child(_: &TaskContext<'_>, _: TaskPayload) {
    CHILDREN.fetch_add(1, Ordering::Relaxed);
}

static CHILD: TaskKind = TaskKind {
    name: "test.child",
    run: child,
};

/// The blocks of the parallel nodes.
const BLOCKS: u32 = 64;

/// A lot of `until` steps on a track, given back for the next lot.
fn rearm(track_back: &mut Track, until: u64) {
    track_back.step = 0;
    track_back.until = until;
}

#[test]
fn a_graph_in_steady_state_allocates_nothing() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let allocated = within(|| {
        let mut harness = Harness::new(&config(3), &one_level(4));
        let output = Arc::new(BlockOutput::with_capacity(BLOCKS, || 0.0_f64));
        let local = Arc::new(atomic_refcell::AtomicRefCell::new(WorkerLocal::new(
            &harness.scheduler,
            || 0_u64,
        )));
        let (begin, write, read) = (
            Arc::clone(&output),
            Arc::clone(&output),
            Arc::clone(&output),
        );
        let (add, reduce) = (Arc::clone(&local), Arc::clone(&local));
        let slot = harness.install(GraphSpec {
            name: "test",
            nodes: vec![
                excl("begin", move |_, _| {
                    let _ = begin.begin(BLOCKS);
                    ExclusiveOutcome::Continue
                }),
                par("output", BLOCKS, move |ctx, blocks| {
                    for block in blocks {
                        let _ = write.write(block, |case| *case = f64::from(block) * 0.5);
                    }
                    let _ = ctx.scratch().alloc_slice_fill_copy(8, 1_u64);
                }),
                par("local", BLOCKS, move |ctx, blocks| {
                    if let Ok(local) = add.try_borrow() {
                        let _ = local.with_mut(ctx, |sum| *sum += u64::from(blocks.end));
                    }
                }),
                par("parent", 4, |ctx, _| {
                    let _ = ctx.spawn_child(&CHILD, TaskPayload::default());
                }),
                NodeSpec::new(
                    "empty",
                    MODULE,
                    NodeKind::Parallel(Box::new(Par {
                        plan: Box::new(|_| WorkPlan::default()),
                        run: Box::new(|_, _| {}),
                    })),
                ),
                excl("reduce", move |_, _| {
                    let _: f64 = read
                        .read_in_order()
                        .filter_map(|case| case.value().copied())
                        .sum();
                    if let Ok(mut local) = reduce.try_borrow_mut() {
                        local.iter_mut().for_each(|sum| *sum = 0);
                    }
                    ExclusiveOutcome::Continue
                }),
                step_end("end"),
            ],
        });
        let mut input: Option<Box<dyn t3dd_tasks::RunInput>> = Some(Box::new(Track::default()));
        let mut base = VersionBase(0);
        let mut lots = |count: u32, input: &mut Option<Box<dyn t3dd_tasks::RunInput>>| {
            for _ in 0..count {
                let Some(mut taken) = input.take() else {
                    panic!("the input is lost");
                };
                rearm(track(taken.as_mut()), 8);
                // A lot is a stage: each participant resets its arena before its next task.
                harness.scheduler.advance_stage();
                let mut back = harness.lot(slot, Band::Frame, base, taken);
                assert_eq!(back.outcome, RunOutcome::Done);
                assert_eq!(back_track(&mut back).step, 8);
                base = back.report.version_base_end;
                *input = Some(back.input);
            }
        };
        lots(200, &mut input);
        let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
        lots(1_000, &mut input);
        window.allocated_bytes()
    });
    assert_eq!(allocated, 0, "bytes allocated by graphs in steady state");
}

/// The track of the test of rafales: what each graph checks of the others.
static IN_FLIGHT: AtomicU64 = AtomicU64::new(0);
static OVERLAPPED: AtomicBool = AtomicBool::new(false);
static LAST_VERSION: AtomicU64 = AtomicU64::new(u64::MAX);
static VERSION_FELL: AtomicBool = AtomicBool::new(false);

/// The first node of a step of any of the three graphs: the lot opens at its first step;
/// its version is above every version seen before.
fn opens(ctx: &TaskContext<'_>, input: &mut dyn t3dd_tasks::RunInput) -> ExclusiveOutcome {
    let track = track(input);
    if track.end_at.is_none() {
        // A lot opens: no other lot of the track may be in flight.
        if IN_FLIGHT.fetch_add(1, Ordering::AcqRel) != 0 {
            OVERLAPPED.store(true, Ordering::Release);
        }
        track.end_at = Some(0);
    }
    see(ctx.version());
    ExclusiveOutcome::Continue
}

/// The final node of any of the three graphs: the step counted; the lot closes at its end.
fn closes(ctx: &TaskContext<'_>, input: &mut dyn t3dd_tasks::RunInput) -> ExclusiveOutcome {
    see(ctx.version());
    let track = track(input);
    track.step += 1;
    if track.step < track.until {
        return ExclusiveOutcome::RepeatStep;
    }
    track.end_at = None;
    IN_FLIGHT.fetch_sub(1, Ordering::AcqRel);
    ExclusiveOutcome::Finish
}

fn see(version: u64) {
    let before = LAST_VERSION.swap(version, Ordering::AcqRel);
    if before != u64::MAX && before >= version {
        VERSION_FELL.store(true, Ordering::Release);
    }
}

/// A graph of the track: its first node, `systems` parallel nodes that check no other lot
/// is in flight, its final node.
fn graph(systems: usize, origin: NodeOrigin) -> GraphSpec {
    let mut nodes = vec![NodeSpec::new(
        "opens",
        MODULE,
        NodeKind::Exclusive(Box::new(Excl(Box::new(opens)))),
    )];
    for _ in 0..systems {
        nodes.push(par("system", 16, |_, _| {
            if IN_FLIGHT.load(Ordering::Acquire) != 1 {
                OVERLAPPED.store(true, Ordering::Release);
            }
        }));
    }
    let mut end = NodeSpec::new(
        "closes",
        MODULE,
        NodeKind::Exclusive(Box::new(Excl(Box::new(closes)))),
    );
    end.origin = origin;
    nodes.push(end);
    GraphSpec {
        name: "test",
        nodes,
    }
}

/// A generator of the lengths of the rafales (xorshift: its shifts are its definition).
struct Draw(u64);

impl Draw {
    fn next(&mut self, most: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0 % most + 1
    }
}

#[test]
fn burst_rearms_and_never_overlaps() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let (allocated, played, expected) = within(|| {
        let mut harness = Harness::new(&config(3), &one_level(4));
        let step = harness.install(graph(2, NodeOrigin::Template));
        let service = harness.install(graph(1, NodeOrigin::Template));
        let resim = harness.install(graph(3, NodeOrigin::Template));
        let mut input: Option<Box<dyn t3dd_tasks::RunInput>> = Some(Box::new(Track::default()));
        let mut base = VersionBase(0);
        let mut played = 0_u64;
        let mut expected = 0_u64;
        let mut draw = Draw(0x2545_F491_4F6C_DD1D);
        // One lot of `steps` steps of `slot` in `band`; the input comes back each time.
        let mut lot =
            |slot, band, steps: u64, input: &mut Option<Box<dyn t3dd_tasks::RunInput>>| {
                let Some(mut taken) = input.take() else {
                    panic!("the input is lost");
                };
                let track_now = track(taken.as_mut());
                let before = track_now.step;
                track_now.until = before + steps;
                let mut back = harness.lot(slot, band, base, taken);
                assert_eq!(back.outcome, RunOutcome::Done);
                assert!(back.report.version_base_end > base);
                base = back.report.version_base_end;
                let after = back_track(&mut back).step;
                *input = Some(back.input);
                after - before
            };
        let mut round = |count: u32,
                         input: &mut Option<Box<dyn t3dd_tasks::RunInput>>,
                         played: &mut u64,
                         expected: &mut u64| {
            for _ in 0..count {
                let ordinary = draw.next(4);
                *played += lot(step, Band::Frame, ordinary, input);
                *expected += ordinary;
                *played += lot(service, Band::Frame, 1, input);
                *expected += 1;
                // A rafale of 1 to 24 steps, in the band `Urgent`: one time in four cut in
                // two lots by `Finish`, the second going on from the first.
                let burst = draw.next(24);
                if burst > 1 && draw.next(4) == 1 {
                    let first = burst / 2;
                    *played += lot(resim, Band::Urgent, first, input);
                    *played += lot(resim, Band::Urgent, burst - first, input);
                } else {
                    *played += lot(resim, Band::Urgent, burst, input);
                }
                *expected += burst;
            }
        };
        round(100, &mut input, &mut played, &mut expected);
        let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
        round(1_000, &mut input, &mut played, &mut expected);
        let allocated = window.allocated_bytes();
        // The same rounds with no thread at all: the test thread plays everything.
        drop(harness);
        let mut alone = Harness::with_provider(&config(0), &one_level(1), Box::new(NoThreads));
        let slot = alone.install(graph(1, NodeOrigin::System));
        let started = Instant::now();
        let Some(input) = input else {
            panic!("the input is lost");
        };
        let mut back = alone.lot(slot, Band::Urgent, base, input);
        assert_eq!(back.outcome, RunOutcome::Done);
        assert!(started.elapsed() < LIMIT);
        let _ = back_track(&mut back);
        (allocated, played, expected)
    });
    assert!(
        !OVERLAPPED.load(Ordering::Acquire),
        "two lots of the track were in flight"
    );
    assert!(
        !VERSION_FELL.load(Ordering::Acquire),
        "a version went down across the rafales"
    );
    assert_eq!(played, expected, "steps played");
    assert_eq!(
        allocated, 0,
        "bytes allocated by the rafales in steady state"
    );
}

/// The workers of frame of the test of the first run.
const FRAME: u32 = 3;

#[test]
fn the_first_run_of_a_graph_on_each_worker_allocates_nothing() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let (allocated, met) = within(|| {
        // The participants of a frame: the workers of frame and the test thread; the worker of
        // service never takes a part.
        let mut config = config(FRAME);
        config.service_helps_frame = t3dd_tasks::Choice::Off;
        let mut harness = Harness::new(&config, &one_level(4));
        let small = harness.install(GraphSpec {
            name: "test",
            nodes: vec![par("small", BLOCKS, |_, _| {}), step_end("end")],
        });
        let mut input: Option<Box<dyn t3dd_tasks::RunInput>> = Some(Box::new(Track::default()));
        let mut lot = |harness: &mut Harness, slot| {
            let Some(mut taken) = input.take() else {
                panic!("the input is lost");
            };
            rearm(track(taken.as_mut()), 2);
            harness.scheduler.advance_stage();
            let back = harness.lot(slot, Band::Frame, VersionBase(0), taken);
            assert_eq!(back.outcome, RunOutcome::Done);
            input = Some(back.input);
        };
        for _ in 0..50 {
            lot(&mut harness, small);
        }
        // A graph newly installed, wider than any run so far, met by every participant at once:
        // the participants that ran its nodes, as a set of bits. Each one waits in its first
        // batch until every other took one, so that none runs it all alone, however a loaded
        // machine hands out its cores.
        let seen = Arc::new(AtomicU64::new(0));
        let mut nodes: Vec<NodeSpec> = (0..32)
            .map(|_| {
                let seen = Arc::clone(&seen);
                par("wide", BLOCKS, move |ctx, _| {
                    seen.fetch_or(1 << ctx.participant().0, Ordering::AcqRel);
                    let started = Instant::now();
                    while seen.load(Ordering::Acquire).count_ones() < FRAME + 1
                        && started.elapsed() < LIMIT
                    {
                        std::thread::yield_now();
                    }
                })
            })
            .collect();
        nodes.push(step_end("end"));
        let wide = harness.install(GraphSpec {
            name: "test",
            nodes,
        });
        // The participants rest between the lots of the other graph: their caches make a place
        // for the new slot there, at rest, never during the first run of the new graph.
        for _ in 0..20 {
            lot(&mut harness, small);
        }
        let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
        lot(&mut harness, wide);
        let allocated = window.allocated_bytes();
        (allocated, seen.load(Ordering::Acquire).count_ones())
    });
    assert_eq!(allocated, 0, "bytes allocated by the first run of a graph");
    assert_eq!(met, FRAME + 1, "a participant never met the new graph");
}

#[test]
fn every_queue_full_during_a_run_allocates_nothing() {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let allocated = within(|| {
        let mut harness =
            Harness::with_provider(&small_queues(0), &one_level(1), Box::new(NoThreads));
        // A narrow graph warms the participant — its arena, its cache, the port — with room in
        // its queues; then the first run of a wide one, whose forty nodes released at once
        // find every queue full: all but one wait in the list of the participant.
        let narrow = harness.install(GraphSpec {
            name: "test",
            nodes: vec![par("narrow", 1, |_, _| {}), step_end("end")],
        });
        let mut nodes: Vec<NodeSpec> = (0..40).map(|_| par("wide", 4, |_, _| {})).collect();
        nodes.push(step_end("end"));
        let wide = harness.install(GraphSpec {
            name: "test",
            nodes,
        });
        let mut input: Option<Box<dyn t3dd_tasks::RunInput>> = Some(Box::new(Track::default()));
        let mut run = |harness: &mut Harness, slot, window: bool| {
            let Some(mut taken) = input.take() else {
                panic!("the input is lost");
            };
            rearm(track(taken.as_mut()), 3);
            harness.scheduler.advance_stage();
            let opened = window.then(|| AllocationWindow::open(&COUNTING_ALLOCATOR));
            let back = harness.lot(slot, Band::Frame, VersionBase(0), taken);
            let bytes = opened.map_or(0, |opened| opened.allocated_bytes());
            assert_eq!(back.outcome, RunOutcome::Done);
            input = Some(back.input);
            bytes
        };
        for _ in 0..3 {
            let _ = run(&mut harness, narrow, false);
        }
        let filled = fill_queues(&mut harness, 0);
        let allocated = run(&mut harness, wide, true);
        // The room reserved held them all: the list never grew (amendment 18 point 6).
        assert_eq!(harness.scheduler.status().graph_spill_growths, 0);
        drain_fillers(&mut harness, 0, filled);
        allocated
    });
    assert_eq!(allocated, 0, "bytes allocated while every queue was full");
}
