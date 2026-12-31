//! No allocation in steady state for the graphs (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md §6, §3.22, C-2):
//! lots of steps re-armed, ranges cut, children, values per participant and outputs ranged by
//! block; then rafales of resimulation between steps and services, on the three graphs of a
//! track that predicts (`burst_rearms_and_never_overlaps`); and the faults that follow the
//! first one of a new code; and the installation of a graph whose names
//! were kept before it (`BoundGraph::keep_names`). The counting allocator of
//! t3dd_alloc sees every allocation of the process; the tests of this program run without the
//! standard harness, one after the other on the main thread, so that nothing else
//! allocates while a window is open: no other test, whose end allocates after it let go of any turn
//! — its end sent to the harness, its line written, its thread gone —, which a loaded machine may
//! delay into the window of the next one; and no warning of the standard harness, which writes one
//! for a test still running after 60 s.

mod born;
mod bound;
mod l3_common;

use core::ops::Range;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, Ordering};
use core::time::Duration;
use std::process::ExitCode;
use std::sync::{Arc, OnceLock};
use std::time::Instant;

use l3_common::{
    Harness, Par, Track, back_track, config, drain_fillers, excl, fill_queues, one_level, par,
    small_queues, step_end, track, within,
};
use t3dd_alloc::counting::AllocationWindow;
use t3dd_base::ErrorCode;
use t3dd_base::test_support::{
    Draws, TEST_INNER_WAIT_LIMIT, TEST_MODULE, TEST_WAIT_LIMIT, half_below, until_within,
};
use t3dd_tasks::test_support::{bound, install_bound, reserved_slot};
use t3dd_tasks::{
    Band, BlockOutput, ExclusiveOutcome, ExclusiveTask, FrameTask, GraphSpec, NoThreads, NodeKind,
    NodeOrigin, NodeSpec, PlanInput, RunInput, RunOutcome, SchedulerConfig, TaskContext, TaskFault,
    TaskKind, TaskPayload, VersionBase, WorkPlan, WorkerLocal, graph_codes,
};
use t3dd_topology::CpuTopology;

/// The `main` of the programs whose windows count every allocation, shared by them, included by
/// path.
#[path = "../../t3dd_base/tests/common/window_tests.rs"]
mod window_tests;

t3dd_alloc::install_counting_allocator!();

/// Runs the tests of the program one after the other on the main thread, as the arguments choose
/// them; a failure, a panic included, ends the run.
fn main() -> ExitCode {
    window_tests::run_window_tests(&[
        (
            "a_graph_in_steady_state_allocates_nothing",
            a_graph_in_steady_state_allocates_nothing,
        ),
        (
            "burst_rearms_and_never_overlaps",
            burst_rearms_and_never_overlaps,
        ),
        (
            "the_first_run_of_a_graph_on_each_worker_allocates_nothing",
            the_first_run_of_a_graph_on_each_worker_allocates_nothing,
        ),
        (
            "every_queue_full_during_a_run_allocates_nothing",
            every_queue_full_during_a_run_allocates_nothing,
        ),
        (
            "faults_after_the_first_of_a_code_allocate_nothing",
            faults_after_the_first_of_a_code_allocate_nothing,
        ),
        (
            "the_names_kept_before_an_installation_cost_it_nothing",
            the_names_kept_before_an_installation_cost_it_nothing,
        ),
        (
            "the_first_task_of_a_process_allocates_nothing",
            the_first_task_of_a_process_allocates_nothing,
        ),
    ])
}

/// A harness on `topology` with `config`, each of its workers born: none makes what it keeps
/// inside a window.
fn born_harness(config: &SchedulerConfig, topology: &CpuTopology) -> Harness {
    let harness = Harness::new(config, topology);
    born::wait_until_born(&harness.scheduler);
    harness
}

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

fn a_graph_in_steady_state_allocates_nothing() {
    let allocated = within(|| {
        let mut harness = born_harness(&config(3), &one_level(4));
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
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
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
                    TEST_MODULE,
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
        ));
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
static VERSIONS: l3_common::Versions = l3_common::Versions::new();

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
    VERSIONS.see(ctx.version());
    ExclusiveOutcome::Continue
}

/// The final node of any of the three graphs: the step counted; the lot closes at its end.
fn closes(ctx: &TaskContext<'_>, input: &mut dyn t3dd_tasks::RunInput) -> ExclusiveOutcome {
    VERSIONS.see(ctx.version());
    let track = track(input);
    track.step += 1;
    if track.step < track.until {
        return ExclusiveOutcome::RepeatStep;
    }
    track.end_at = None;
    IN_FLIGHT.fetch_sub(1, Ordering::AcqRel);
    ExclusiveOutcome::Finish
}

/// A graph of the track: its first node, `systems` parallel nodes that check no other lot
/// is in flight, its final node.
fn graph(systems: usize, origin: NodeOrigin) -> GraphSpec {
    let mut nodes = vec![excl("opens", opens)];
    for _ in 0..systems {
        nodes.push(par("system", 16, |_, _| {
            if IN_FLIGHT.load(Ordering::Acquire) != 1 {
                OVERLAPPED.store(true, Ordering::Release);
            }
        }));
    }
    let mut end = excl("closes", closes);
    end.origin = origin;
    nodes.push(end);
    GraphSpec::new("test", nodes)
}

fn burst_rearms_and_never_overlaps() {
    let (allocated, played, expected) = within(|| {
        let mut harness = born_harness(&config(3), &one_level(4));
        let step = harness.install(graph(2, NodeOrigin::Template));
        let service = harness.install(graph(1, NodeOrigin::Template));
        let resim = harness.install(graph(3, NodeOrigin::Template));
        let mut input: Option<Box<dyn t3dd_tasks::RunInput>> = Some(Box::new(Track::default()));
        let mut base = VersionBase(0);
        let mut played = 0_u64;
        let mut expected = 0_u64;
        let mut draw = Draws::new(0x2545_F491_4F6C_DD1D);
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
                let ordinary = draw.within(1, 4);
                *played += lot(step, Band::Frame, ordinary, input);
                *expected += ordinary;
                *played += lot(service, Band::Frame, 1, input);
                *expected += 1;
                // A rafale of 1 to 24 steps, in the band `Urgent`: one time in four cut in
                // two lots by `Finish`, the second going on from the first.
                let burst = draw.within(1, 24);
                if burst > 1 && draw.within(1, 4) == 1 {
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
        assert!(
            started.elapsed() < ALONE_PLAYS_WITHIN,
            "the test thread alone waited for a worker"
        );
        let _ = back_track(&mut back);
        (allocated, played, expected)
    });
    assert!(
        !OVERLAPPED.load(Ordering::Acquire),
        "two lots of the track were in flight"
    );
    assert!(!VERSIONS.fell(), "a version went down across the rafales");
    assert_eq!(played, expected, "steps played");
    assert_eq!(
        allocated, 0,
        "bytes allocated by the rafales in steady state"
    );
}

/// Fixed (test): the time under which the test thread, alone with no worker, played the lot of
/// the rafales by itself, and did not wait for a worker that never comes until the bound of the
/// wait of the lot (`TEST_WAIT_LIMIT`, in `Harness::lot`): half of that bound, far above what the
/// lot takes on a loaded machine, and far below the bound. A threshold of what the test measures,
/// not a bound of a wait.
const ALONE_PLAYS_WITHIN: Duration = half_below(TEST_WAIT_LIMIT);

/// The workers of frame of the test of the first run.
const FRAME: u32 = 3;

fn the_first_run_of_a_graph_on_each_worker_allocates_nothing() {
    let (allocated, met) = within(|| {
        // The participants of a frame: the workers of frame and the test thread; the worker of
        // service never takes a part.
        let mut config = config(FRAME);
        config.service_helps_frame = t3dd_tasks::Choice::Off;
        let mut harness = born_harness(&config, &one_level(4));
        let small = harness.install(GraphSpec::new(
            "test",
            vec![par("small", BLOCKS, |_, _| {}), step_end("end")],
        ));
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
        // The instant the lot of the new graph starts, taken once by the test: every node waits
        // until one deadline, the bound of an inner wait from that instant, and not that bound
        // each, so that participants that never come let the lot end before the wait of the
        // test around it (`Harness::lot`), and the message read is the test's own. Read without
        // an allocation: the window counts the lot.
        let lot_began = Arc::new(OnceLock::<Instant>::new());
        let mut nodes: Vec<NodeSpec> = (0..32)
            .map(|_| {
                let (seen, lot_began) = (Arc::clone(&seen), Arc::clone(&lot_began));
                par("wide", BLOCKS, move |ctx, _| {
                    seen.fetch_or(1 << ctx.participant().0, Ordering::AcqRel);
                    let left = lot_began.get().map_or(Duration::ZERO, |began| {
                        TEST_INNER_WAIT_LIMIT.saturating_sub(began.elapsed())
                    });
                    let _met = until_within(left, Duration::ZERO, &mut || {
                        seen.load(Ordering::Acquire).count_ones() > FRAME
                    });
                })
            })
            .collect();
        nodes.push(step_end("end"));
        let wide = harness.install(GraphSpec::new("test", nodes));
        // The participants rest between the lots of the other graph: their caches make a place
        // for the new slot there, at rest, never during the first run of the new graph.
        for _ in 0..20 {
            lot(&mut harness, small);
        }
        assert!(lot_began.set(Instant::now()).is_ok(), "the lot began once");
        let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
        lot(&mut harness, wide);
        let allocated = window.allocated_bytes();
        (allocated, seen.load(Ordering::Acquire).count_ones())
    });
    assert_eq!(allocated, 0, "bytes allocated by the first run of a graph");
    assert_eq!(met, FRAME + 1, "a participant never met the new graph");
}

fn every_queue_full_during_a_run_allocates_nothing() {
    let allocated = within(|| {
        let mut harness =
            Harness::with_provider(&small_queues(0), &one_level(1), Box::new(NoThreads));
        // A narrow graph warms the participant — its arena, its cache, the port — with room in
        // its queues; then the first run of a wide one, whose forty nodes released at once
        // find every queue full: all but one wait in the list of the participant.
        let narrow = harness.install(GraphSpec::new(
            "test",
            vec![par("narrow", 1, |_, _| {}), step_end("end")],
        ));
        let mut nodes: Vec<NodeSpec> = (0..40).map(|_| par("wide", 4, |_, _| {})).collect();
        nodes.push(step_end("end"));
        let wide = harness.install(GraphSpec::new("test", nodes));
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
        // The room reserved held them all: the list never grew.
        assert_eq!(harness.scheduler.status().graph_spill_growths, 0);
        drain_fillers(&mut harness, 0, filled);
        allocated
    });
    assert_eq!(allocated, 0, "bytes allocated while every queue was full");
}

/// A code of fault out of the closed lists of the scheduler, given by a node of the test.
const NEW_CODE: ErrorCode = ErrorCode::declare("test.fault_of_a_node");

/// No node fails.
const NO_FAULT: u8 = 0;
/// The exclusive node fails with `NEW_CODE`.
const WHOLE_NEW: u8 = 1;
/// The batches of the parallel node fail with `NEW_CODE`.
const BLOCKS_NEW: u8 = 2;
/// The exclusive node fails with a code of the lists.
const WHOLE_LISTED: u8 = 3;
/// The batches of the parallel node fail with a code of the lists.
const BLOCKS_LISTED: u8 = 4;

/// Which node fails in the next lot, and with which code.
static FAULT_AT: AtomicU8 = AtomicU8::new(NO_FAULT);

/// The fault of a node when `FAULT_AT` names it: `new` with the new code, `listed` with one of
/// the lists.
fn fault_of(new: u8, listed: u8) -> Result<(), TaskFault> {
    match FAULT_AT.load(Ordering::Acquire) {
        at if at == new => Err(TaskFault { code: NEW_CODE }),
        at if at == listed => Err(TaskFault {
            code: graph_codes::INPUT_BUSY,
        }),
        _ => Ok(()),
    }
}

/// An exclusive node that fails when `FAULT_AT` says so.
struct FailingWhole;

impl ExclusiveTask for FailingWhole {
    fn run(
        &self,
        _: &TaskContext<'_>,
        _: &mut dyn RunInput,
    ) -> Result<ExclusiveOutcome, TaskFault> {
        fault_of(WHOLE_NEW, WHOLE_LISTED).map(|()| ExclusiveOutcome::Continue)
    }
}

/// A parallel node whose batches fail when `FAULT_AT` says so.
struct FailingBlocks;

impl FrameTask for FailingBlocks {
    fn plan(&self, _: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: BLOCKS,
            rows: None,
        }
    }

    fn run(&self, _: &TaskContext<'_>, _: Range<u32>) -> Result<(), TaskFault> {
        fault_of(BLOCKS_NEW, BLOCKS_LISTED)
    }
}

/// The lots in a row that fail, after the first fault of the new code.
const FAULTS_IN_A_ROW: usize = 50;

fn faults_after_the_first_of_a_code_allocate_nothing() {
    let allocated = within(|| {
        let mut harness = born_harness(&config(3), &one_level(4));
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
                NodeSpec::new(
                    "whole",
                    TEST_MODULE,
                    NodeKind::Exclusive(Box::new(FailingWhole)),
                ),
                NodeSpec::new(
                    "blocks",
                    TEST_MODULE,
                    NodeKind::Parallel(Box::new(FailingBlocks)),
                ),
                step_end("end"),
            ],
        ));
        let mut input: Option<Box<dyn RunInput>> = Some(Box::new(Track::default()));
        let mut base = VersionBase(0);
        // One lot of one step, failing as `at` says: how it ended.
        let mut lot = |at: u8| {
            let Some(mut taken) = input.take() else {
                panic!("the input is lost");
            };
            rearm(track(taken.as_mut()), 1);
            harness.scheduler.advance_stage();
            FAULT_AT.store(at, Ordering::Release);
            let back = harness.lot(slot, Band::Frame, base, taken);
            base = back.report.version_base_end;
            input = Some(back.input);
            back.outcome
        };
        // Each kind of fault: what `FAULT_AT` says, the node and the code the lot ends with.
        let faults = [
            (WHOLE_NEW, "whole", NEW_CODE),
            (BLOCKS_NEW, "blocks", NEW_CODE),
            (WHOLE_LISTED, "whole", graph_codes::INPUT_BUSY),
            (BLOCKS_LISTED, "blocks", graph_codes::INPUT_BUSY),
        ];
        // Warmed by lots that end well, then by one fault of each kind: the first one of the
        // new code names it, once for the life of the process.
        for _ in 0..20 {
            assert_eq!(lot(NO_FAULT), RunOutcome::Done);
        }
        for (at, node, code) in faults {
            assert_eq!(
                lot(at),
                RunOutcome::Failed {
                    node,
                    origin: NodeOrigin::System,
                    code
                },
                "the warm-up fault {at}"
            );
        }
        let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
        for round in 0..FAULTS_IN_A_ROW {
            let (at, node, code) = faults[round % faults.len()];
            assert_eq!(
                lot(at),
                RunOutcome::Failed {
                    node,
                    origin: NodeOrigin::System,
                    code
                },
                "the lot of the fault {at}"
            );
        }
        let allocated = window.allocated_bytes();
        // The graph still ends well after its faults.
        assert_eq!(lot(NO_FAULT), RunOutcome::Done);
        allocated
    });
    assert_eq!(
        allocated, 0,
        "bytes allocated by the faults after the first of their code"
    );
}

fn the_names_kept_before_an_installation_cost_it_nothing() {
    let allocated = within(|| {
        let harness = born_harness(&config(1), &one_level(2));
        let slot = reserved_slot(&harness.scheduler);
        // Names no graph of this program had before: the table of names holds none of them.
        let graph = bound(
            &harness.scheduler,
            GraphSpec::new(
                "test.names",
                vec![
                    par("test.names.first", 1, |_, _| {}),
                    par("test.names.second", 1, |_, _| {}),
                    step_end("test.names.end"),
                ],
            ),
        );
        graph.keep_names();
        let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
        install_bound(&harness.scheduler, slot, graph);
        window.allocated_bytes()
    });
    assert_eq!(
        allocated, 0,
        "bytes allocated by the installation of a graph whose names were kept"
    );
}

/// The first task off a graph a process runs allocates nothing, however late it comes: a service
/// a loaded machine keeps off the cores runs it in the middle of the images. The check of the
/// repository runs each test in a process of its own, so that this task is the first one; run
/// after the others of this program, it proves nothing. Fault seen failing, in the build with
/// instrumentation: the first task built the site of its zone, 59 bytes.
fn the_first_task_of_a_process_allocates_nothing() {
    let allocated = within(|| {
        let harness = born_harness(&config(1), &one_level(2));
        let before = CHILDREN.load(Ordering::Acquire);
        let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
        let posted = harness
            .scheduler
            .spawn_fixed(&CHILD, TaskPayload::default(), Band::Service);
        let ran = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            CHILDREN.load(Ordering::Acquire) > before
        });
        let allocated = window.allocated_bytes();
        assert!(posted.is_ok() && ran, "the task ran");
        allocated
    });
    assert_eq!(allocated, 0, "bytes allocated by the first task");
}
