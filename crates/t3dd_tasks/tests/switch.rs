//! A system switched off and on, and the counts of each node (docs/design/ordonnanceur.md
//! amendment 50): the word that holds a node — its suspension after a panic and its switch,
//! each cleared only by its own call —, the runs counted at the end of a run, the skips read
//! off the steps of the graph, never below zero, nothing written for a skip, and nothing
//! allocated. The counting allocator of t3dd_alloc sees every allocation of the process; the
//! tests of this program take turns, so that a window never sees another test.

use core::ops::Range;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use core::time::Duration;
use std::sync::{Arc, Mutex, PoisonError, mpsc};
use t3dd_base::test_support::{Lift, TEST_WAIT_LIMIT, until_within};

use t3dd_alloc::counting::AllocationWindow;
use t3dd_base::{HasErrorCode, ModuleName};
use t3dd_tasks::test_support::{KeptRuns, exclusive_node};
use t3dd_tasks::{
    AttachedId, AttachedThread, Band, ExclusiveOutcome, FrameTask, GraphError, GraphSlot,
    GraphSpec, ModulePresence, NodeId, NodeKind, NodeOrigin, NodeReading, NodeSpec, PlanInput,
    RunInput, RunOutcome, RunWait, Scheduler, SchedulerConfig, TaskContext, TaskFault, VersionBase,
    WorkPlan, graph_codes,
};
use t3dd_topology::test_support::one_level_machine;

mod l5_graphs;

t3dd_alloc::install_counting_allocator!();

/// One test at a time in this program.
static TURN: Mutex<()> = Mutex::new(());

/// The module of the nodes of the tests.
const MODULE: ModuleName = ModuleName("test");

/// The blocks a parallel node plans when it plans something.
const BLOCKS: u32 = 8;

/// The steps of each run: its first, and those its final node plays again.
const STEPS: u32 = 5;

/// The systems more of the graph read while its runs end, and its runs.
const READ_SYSTEMS: usize = 32;
const READ_RUNS: u32 = 3_000;

/// A parallel system: it plans `blocks` (0: nothing), counts the blocks it runs, and panics
/// while `panics` is set.
#[derive(Clone, Default)]
struct System {
    blocks: Arc<AtomicU32>,
    planned: Arc<AtomicU64>,
    ran: Arc<AtomicU64>,
    panics: Arc<AtomicBool>,
}

impl System {
    fn new() -> Self {
        let system = Self::default();
        system.blocks.store(BLOCKS, Ordering::Release);
        system
    }

    fn ran(&self) -> u64 {
        self.ran.load(Ordering::Acquire)
    }
}

impl FrameTask for System {
    fn plan(&self, _: &PlanInput) -> WorkPlan {
        let blocks = self.blocks.load(Ordering::Acquire);
        if blocks > 0 {
            self.planned.fetch_add(1, Ordering::AcqRel);
        }
        WorkPlan { blocks, rows: None }
    }

    fn run(&self, _: &TaskContext<'_>, blocks: Range<u32>) -> Result<(), TaskFault> {
        assert!(
            !self.panics.load(Ordering::Acquire),
            "a system of the test fails"
        );
        self.ran
            .fetch_add(u64::from(blocks.end - blocks.start), Ordering::AcqRel);
        Ok(())
    }
}

/// The node of `system`, named `name`.
fn system_node(name: &'static str, system: &System) -> NodeSpec {
    NodeSpec::new(name, MODULE, NodeKind::Parallel(Box::new(system.clone())))
}

/// An exclusive system that always runs.
fn always(name: &'static str) -> NodeSpec {
    exclusive_node(name, MODULE, |_, _| Ok(ExclusiveOutcome::Continue))
}

/// The final node, of the template of the step: it plays the step again until the run has
/// played `STEPS`, then finishes. Exclusive and declared last, it follows every node.
fn final_node() -> NodeSpec {
    let played = AtomicU32::new(0);
    let mut node = exclusive_node("end", MODULE, move |_, _| {
        if played.fetch_add(1, Ordering::AcqRel) + 1 < STEPS {
            Ok(ExclusiveOutcome::RepeatStep)
        } else {
            played.store(0, Ordering::Release);
            Ok(ExclusiveOutcome::Finish)
        }
    });
    node.origin = NodeOrigin::Template;
    node
}

/// A scheduler of three workers of frame, `timed` or not, with the thread of the test attached
/// as the conductor of its graphs.
fn start(timed: bool) -> (Scheduler, AttachedThread) {
    let mut config = SchedulerConfig::for_tests(3, 1);
    config.graph.node_timing = timed;
    let scheduler = Scheduler::start(&config, &one_level_machine(4))
        .unwrap_or_else(|error| panic!("the scheduler did not start: {error}"));
    let me = l5_graphs::participant(&scheduler);
    (scheduler, me)
}

/// `nodes`, then the final node, installed in a new slot.
fn install(scheduler: &Scheduler, mut nodes: Vec<NodeSpec>) -> GraphSlot {
    let slot = l5_graphs::slot(scheduler);
    nodes.push(final_node());
    l5_graphs::install(scheduler, slot, GraphSpec::new("test", nodes));
    slot
}

/// `runs` runs of `slot`, each of `STEPS` steps, waited for one after the other.
fn play(me: &mut AttachedThread, slot: GraphSlot, runs: u32) {
    for _ in 0..runs {
        l5_graphs::run_once(me, slot);
    }
}

/// The reading of node `name` of the graph of `slot`.
fn reading(scheduler: &Scheduler, slot: GraphSlot, name: &str) -> NodeReading {
    scheduler
        .graph_nodes(slot)
        .unwrap_or_else(|error| panic!("the graph is read: {error}"))
        .into_iter()
        .find(|node| node.name == name)
        .unwrap_or_else(|| panic!("no node `{name}`"))
}

/// The rank of node `name` of the graph of `slot`.
fn rank(scheduler: &Scheduler, slot: GraphSlot, name: &str) -> NodeId {
    reading(scheduler, slot, name).rank
}

/// The steps `runs` runs play.
fn steps(runs: u32) -> u64 {
    u64::from(runs * STEPS)
}

/// Runs `body` on a thread of its own, its turn taken, and fails if it does not end within
/// `TEST_RUN_LIMIT`.
fn in_turn<T: Send + 'static>(body: impl FnOnce() -> T + Send + 'static) -> T {
    let _turn = TURN.lock().unwrap_or_else(PoisonError::into_inner);
    t3dd_base::test_support::within_limit(body)
}

/// Switched off, a system plans nothing from its next step, and each step it misses reads as a
/// skip; switched on again, it runs from the next run. Switching twice changes nothing the
/// second time.
#[test]
fn a_switched_off_node_plans_nothing_and_counts_a_skip() {
    in_turn(|| {
        let (scheduler, mut me) = start(false);
        let system = System::new();
        let slot = install(
            &scheduler,
            vec![always("first"), system_node("system", &system)],
        );
        let node = rank(&scheduler, slot, "system");
        assert_eq!(scheduler.switch_system(slot, node, false), Ok(true));
        assert_eq!(scheduler.switch_system(slot, node, false), Ok(false));
        play(&mut me, slot, 2);
        assert_eq!(system.ran(), 0, "a switched-off system runs no batch");
        assert_eq!(system.planned.load(Ordering::Acquire), 0, "nor plans");
        let off = reading(&scheduler, slot, "system");
        assert!(
            off.activity.switched_off && !off.activity.suspended,
            "{off:?}"
        );
        assert_eq!(
            (off.activity.runs, off.activity.skips),
            (0, steps(2)),
            "{off:?}"
        );
        assert_eq!(
            (off.activity.plan_blocks, off.activity.last_batches),
            (0, 0),
            "{off:?}"
        );
        let first = reading(&scheduler, slot, "first");
        assert_eq!(
            (first.activity.runs, first.activity.skips),
            (steps(2), 0),
            "{first:?}"
        );
        assert!(!first.activity.switched_off);

        assert_eq!(scheduler.switch_system(slot, node, true), Ok(true));
        assert_eq!(scheduler.switch_system(slot, node, true), Ok(false));
        play(&mut me, slot, 1);
        assert_eq!(system.ran(), steps(1) * u64::from(BLOCKS));
        let on = reading(&scheduler, slot, "system");
        assert!(!on.activity.switched_off, "{on:?}");
        assert_eq!(
            (on.activity.runs, on.activity.skips),
            (steps(1), steps(2)),
            "{on:?}"
        );
    });
}

/// A system that panicked is suspended; switched off too, a resume clears only its suspension:
/// it stays switched off, and plans nothing until it is switched on.
#[test]
fn resume_keeps_a_switch_off() {
    in_turn(|| {
        let (scheduler, mut me) = start(false);
        let system = System::new();
        let slot = install(&scheduler, vec![system_node("system", &system)]);
        let node = rank(&scheduler, slot, "system");
        system.panics.store(true, Ordering::Release);
        play(&mut me, slot, 1);
        system.panics.store(false, Ordering::Release);
        assert!(reading(&scheduler, slot, "system").activity.suspended);
        assert_eq!(scheduler.switch_system(slot, node, false), Ok(true));
        assert_eq!(scheduler.resume_system(slot, node), Ok(()));
        let resumed = reading(&scheduler, slot, "system");
        assert!(
            !resumed.activity.suspended && resumed.activity.switched_off,
            "{resumed:?}"
        );
        play(&mut me, slot, 1);
        assert_eq!(system.ran(), 0, "a resume never switches a system on");
        assert_eq!(scheduler.switch_system(slot, node, true), Ok(true));
        play(&mut me, slot, 1);
        assert_eq!(system.ran(), steps(1) * u64::from(BLOCKS));
    });
}

/// A suspended system switched on — or off, then on — stays suspended: only a resume runs it
/// again.
#[test]
fn a_switch_on_keeps_a_suspension() {
    in_turn(|| {
        let (scheduler, mut me) = start(false);
        let system = System::new();
        let slot = install(&scheduler, vec![system_node("system", &system)]);
        let node = rank(&scheduler, slot, "system");
        system.panics.store(true, Ordering::Release);
        play(&mut me, slot, 1);
        system.panics.store(false, Ordering::Release);
        assert_eq!(
            scheduler.switch_system(slot, node, true),
            Ok(false),
            "a suspended system is not switched off"
        );
        assert_eq!(scheduler.switch_system(slot, node, false), Ok(true));
        assert_eq!(scheduler.switch_system(slot, node, true), Ok(true));
        let held = reading(&scheduler, slot, "system");
        assert!(
            held.activity.suspended && !held.activity.switched_off,
            "{held:?}"
        );
        play(&mut me, slot, 1);
        assert_eq!(system.ran(), 0, "switching on never resumes a system");
        assert_eq!(scheduler.resume_system(slot, node), Ok(()));
        play(&mut me, slot, 1);
        assert_eq!(system.ran(), steps(1) * u64::from(BLOCKS));
    });
}

/// A node the engine poses is never switched off: refused with its code, and it keeps running;
/// a rank the graph does not have names no graph.
#[test]
fn a_switch_of_a_template_node_is_refused() {
    in_turn(|| {
        let (scheduler, mut me) = start(false);
        let slot = install(&scheduler, vec![always("first")]);
        let end = rank(&scheduler, slot, "end");
        let refused = scheduler.switch_system(slot, end, false);
        assert_eq!(refused, Err(GraphError::NodeNotASystem));
        assert_eq!(
            refused.map_err(|error| error.code()),
            Err(graph_codes::NODE_NOT_A_SYSTEM)
        );
        let beyond = t3dd_tasks::NodeRank(u32::from(u16::MAX));
        assert_eq!(
            scheduler.switch_system(slot, beyond, false),
            Err(GraphError::UnknownGraph)
        );
        play(&mut me, slot, 1);
        let read = reading(&scheduler, slot, "end");
        assert!(!read.activity.switched_off);
        assert_eq!(
            (read.activity.runs, read.activity.skips),
            (steps(1), 0),
            "{read:?}"
        );
    });
}

/// A milestone is never switched off: switched off, it would end on the spot and release its
/// successors without its signal.
#[test]
fn a_switch_of_a_milestone_is_refused() {
    in_turn(|| {
        let (scheduler, _me) = start(false);
        let slot = install(
            &scheduler,
            vec![NodeSpec::new("milestone", MODULE, NodeKind::Milestone)],
        );
        let milestone = reading(&scheduler, slot, "milestone");
        assert_eq!(milestone.origin, NodeOrigin::System);
        assert_eq!(
            scheduler.switch_system(slot, milestone.rank, false),
            Err(GraphError::NodeNotASystem)
        );
        assert!(!reading(&scheduler, slot, "milestone").activity.switched_off);
    });
}

/// A node whose bound thread left before it ran is not counted as run: the run fails, the node
/// reads one skip and no run.
#[test]
fn a_node_whose_thread_left_is_not_counted_as_run() {
    in_turn(|| {
        let (scheduler, mut me) = start(false);
        let scheduler = &scheduler;
        with_a_thread_that_leaves(scheduler, |id, leave| {
            let mut bound = system_node("bound", &System::new());
            bound.affinity = Some(id);
            let slot = install(scheduler, vec![bound]);
            leave();
            assert_eq!(
                l5_graphs::run_to_end(&mut me, slot),
                RunOutcome::Failed {
                    node: "bound",
                    origin: NodeOrigin::System,
                    code: graph_codes::BOUND_THREAD_GONE
                }
            );
            let bound = reading(scheduler, slot, "bound");
            assert_eq!(
                (bound.activity.runs, bound.activity.skips),
                (0, 1),
                "{bound:?}"
            );
            // The run failed: the final node after it ends on the spot, a skip too.
            let end = reading(scheduler, slot, "end");
            assert_eq!((end.activity.runs, end.activity.skips), (0, 1), "{end:?}");
        });
    });
}

/// Runs `check` with another thread attached to `scheduler`, which never pumps: `check` is
/// given its place and a call that makes it leave, back once it is gone.
fn with_a_thread_that_leaves(scheduler: &Scheduler, check: impl FnOnce(AttachedId, &dyn Fn())) {
    std::thread::scope(|scope| {
        let (place, leave, gone) = (mpsc::channel(), mpsc::channel::<()>(), mpsc::channel());
        let (give_place, leave_now, say_gone) = (place.0, leave.1, gone.0);
        scope.spawn(move || {
            let other = l5_graphs::participant(scheduler);
            let _ = give_place.send(other.id());
            let _ = leave_now.recv();
            drop(other);
            let _ = say_gone.send(());
        });
        let id = place
            .1
            .recv()
            .ok()
            .flatten()
            .unwrap_or_else(|| panic!("the other thread runs tasks"));
        check(id, &|| {
            let _ = leave.0.send(());
            let _ = gone.1.recv();
        });
    });
}

/// The input of a run that carries nothing.
struct Empty;

impl RunInput for Empty {
    fn as_any_mut(&mut self) -> &mut dyn core::any::Any {
        self
    }
}

/// A node bound to a thread, its task waiting in the inbox of that thread when the thread
/// leaves, never ran: the run fails, the node reads one skip and no run, and the report of the
/// run counts it skipped.
#[test]
fn a_node_left_in_the_inbox_of_a_thread_gone_is_not_counted_as_run() {
    in_turn(|| {
        let (scheduler, mut me) = start(false);
        let kept = Arc::new(KeptRuns::new(core::num::NonZeroUsize::MIN));
        let port = scheduler
            .register_port(Arc::clone(&kept) as Arc<dyn t3dd_tasks::CompletionPort>)
            .unwrap_or_else(|error| panic!("no port: {error}"));
        let scheduler = &scheduler;
        // Attached, the other thread never pumps: the task bound to it waits in its inbox.
        with_a_thread_that_leaves(scheduler, |id, leave| {
            let mut bound = system_node("bound", &System::new());
            bound.affinity = Some(id);
            let slot = install(scheduler, vec![always("before"), bound]);
            let ticket = me
                .run_graph_owned(slot, Band::Frame, VersionBase(0), Box::new(Empty), port)
                .unwrap_or_else(|refused| panic!("the run was refused: {}", refused.error));
            assert!(
                until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
                    scheduler.status().inbox_waiting > 0
                }),
                "the bound task never came to the inbox"
            );
            leave();
            // The wait of the run itself, which parks until its last node wakes it: bounded by the
            // bound of the whole test (`in_turn`).
            loop {
                match me.wait(ticket) {
                    Ok(RunWait::Finished(_)) => break,
                    Ok(RunWait::NotYet) => {}
                    Err(error) => panic!("the wait failed: {error}"),
                }
            }
            let mut back = None;
            let _came = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
                back = kept.take();
                back.is_some()
            });
            let back = back.unwrap_or_else(|| panic!("the port never received the run"));
            assert_eq!(
                back.outcome,
                RunOutcome::Failed {
                    node: "bound",
                    origin: NodeOrigin::System,
                    code: graph_codes::BOUND_THREAD_GONE
                }
            );
            // `before` ran; `bound` and the final node after the failure did not.
            assert_eq!(
                (back.report.nodes_run, back.report.nodes_skipped),
                (1, 2),
                "{:?}",
                back.report
            );
            let bound = reading(scheduler, slot, "bound");
            assert_eq!(
                (bound.activity.runs, bound.activity.skips),
                (0, 1),
                "{bound:?}"
            );
        });
    });
}

/// A milestone ends by its signal: one that declares the presence of a module, which would
/// end it on the spot when the module is absent, is refused at the compilation.
#[test]
fn a_milestone_with_a_presence_is_refused() {
    in_turn(|| {
        let (scheduler, _me) = start(false);
        let mut milestone = NodeSpec::new("milestone", MODULE, NodeKind::Milestone);
        milestone.presence = Some(ModulePresence::new_absent());
        let refused = scheduler
            .compile_graph(GraphSpec::new("test", vec![milestone]))
            .err();
        assert_eq!(
            refused,
            Some(GraphError::MilestoneWithPresence { node: "milestone" })
        );
        assert_eq!(
            refused.map(|error| error.code()),
            Some(graph_codes::MILESTONE_WITH_PRESENCE)
        );
    });
}

/// Over runs whose steps are played again by `RepeatStep`, the runs and the skips of each node
/// sum to the steps the graph played: a system always run, one whose plan is nothing one step
/// in two, one switched off one run in two, and the final node.
#[test]
fn runs_and_skips_sum_to_the_steps() {
    in_turn(|| {
        let (scheduler, mut me) = start(false);
        let (sometimes, switched) = (System::new(), System::new());
        let alternate = Alternate {
            system: sometimes.clone(),
            plans: AtomicU32::new(0),
        };
        let nodes = vec![
            always("always"),
            NodeSpec::new("sometimes", MODULE, NodeKind::Parallel(Box::new(alternate))),
            system_node("switched", &switched),
        ];
        let slot = install(&scheduler, nodes);
        let node = rank(&scheduler, slot, "switched");
        let runs = 6;
        for run in 0..runs {
            assert!(scheduler.switch_system(slot, node, run % 2 == 1).is_ok());
            play(&mut me, slot, 1);
        }
        let played = steps(runs);
        for read in scheduler
            .graph_nodes(slot)
            .unwrap_or_else(|error| panic!("the graph is read: {error}"))
        {
            assert_eq!(read.activity.runs + read.activity.skips, played, "{read:?}");
        }
        let count = |name| reading(&scheduler, slot, name).activity.runs;
        assert_eq!(count("always"), played);
        assert_eq!(count("end"), played);
        assert_eq!(count("switched"), steps(runs / 2));
        assert_eq!(
            count("sometimes"),
            sometimes.planned.load(Ordering::Acquire)
        );
        assert!(count("sometimes") > 0 && count("sometimes") < played);
    });
}

/// A system whose plan is nothing one plan in two.
struct Alternate {
    system: System,
    plans: AtomicU32,
}

impl FrameTask for Alternate {
    fn plan(&self, input: &PlanInput) -> WorkPlan {
        if self.plans.fetch_add(1, Ordering::AcqRel) % 2 == 1 {
            return WorkPlan::default();
        }
        self.system.plan(input)
    }

    fn run(&self, ctx: &TaskContext<'_>, blocks: Range<u32>) -> Result<(), TaskFault> {
        self.system.run(ctx, blocks)
    }
}

/// Readings made on another thread while runs end, one system switched off one run in three:
/// every node reads no more runs than steps, the raw steps read after its runs — the fence
/// at the end of a run keeps them in that order, so a skip is never below zero without its
/// bound at zero —, and the steps stay between those of the runs ended before the reading and
/// those of the runs started after it. Many nodes and many runs, so that readings fall while a
/// run writes its counts.
#[test]
fn skips_never_read_below_zero() {
    in_turn(|| {
        let (scheduler, mut me) = start(false);
        let system = System::new();
        let mut nodes = vec![always("first"), system_node("system", &system)];
        nodes.extend((0..READ_SYSTEMS).map(|_| system_node("other", &System::new())));
        let slot = install(&scheduler, nodes);
        let node = rank(&scheduler, slot, "system");
        let (started, ended, done) = (AtomicU64::new(0), AtomicU64::new(0), AtomicBool::new(false));
        let readings = std::thread::scope(|scope| {
            // The reader stops as the guard falls, whatever way the test ends.
            let stopped = Lift::releasing(&done);
            let reader = scope.spawn(|| {
                let mut readings = 0_u64;
                while !done.load(Ordering::Acquire) {
                    let least = steps(1) * ended.load(Ordering::Acquire);
                    let Ok(nodes) = scheduler.graph_runs_and_steps(slot) else {
                        continue;
                    };
                    let most = steps(1) * started.load(Ordering::Acquire);
                    for (rank, (runs, steps_read)) in nodes.into_iter().enumerate() {
                        assert!(
                            runs <= steps_read,
                            "node {rank}: {runs} runs read before {steps_read} steps"
                        );
                        assert!(
                            (least..=most).contains(&steps_read),
                            "node {rank}: {steps_read} steps out of {least}..={most}"
                        );
                    }
                    readings += 1;
                }
                readings
            });
            for run in 0..READ_RUNS {
                assert!(scheduler.switch_system(slot, node, run % 3 != 0).is_ok());
                started.fetch_add(1, Ordering::AcqRel);
                play(&mut me, slot, 1);
                ended.fetch_add(1, Ordering::AcqRel);
            }
            drop(stopped);
            reader
                .join()
                .unwrap_or_else(|_| panic!("the reader failed"))
        });
        assert!(readings > 0, "the reader read");
    });
}

/// A node that skips every step of timed runs writes nothing of its own: no run, no time — its
/// summed time stays absent until it runs —, and its other counts are those it had.
#[test]
fn a_skipped_node_writes_nothing() {
    in_turn(|| {
        let (scheduler, mut me) = start(true);
        let (never, once) = (System::new(), System::new());
        let slot = install(
            &scheduler,
            vec![system_node("never", &never), system_node("once", &once)],
        );
        let never_node = rank(&scheduler, slot, "never");
        assert_eq!(scheduler.switch_system(slot, never_node, false), Ok(true));
        play(&mut me, slot, 2);
        let never_read = reading(&scheduler, slot, "never");
        assert_eq!(
            (never_read.activity.runs, never_read.activity.total_ns),
            (0, None),
            "{never_read:?}"
        );
        assert_eq!(never_read.activity.skips, steps(2));

        let once_node = rank(&scheduler, slot, "once");
        let before = reading(&scheduler, slot, "once");
        assert_eq!(before.activity.runs, steps(2));
        assert!(before.activity.total_ns.is_some(), "{before:?}");
        assert_eq!(scheduler.switch_system(slot, once_node, false), Ok(true));
        play(&mut me, slot, 2);
        let after = reading(&scheduler, slot, "once");
        assert_eq!(
            (
                after.activity.runs,
                after.activity.total_ns,
                after.activity.cost_per_row_ns,
                after.activity.overruns,
                after.activity.longest_ns
            ),
            (
                before.activity.runs,
                before.activity.total_ns,
                before.activity.cost_per_row_ns,
                before.activity.overruns,
                before.activity.longest_ns
            ),
            "a node that skipped wrote nothing of its own"
        );
        assert_eq!(after.activity.skips, steps(2));
    });
}

/// Switching systems, and runs in which a system plans, skips and is counted, allocate
/// nothing in steady state.
#[test]
fn node_counters_allocate_nothing() {
    let allocated = in_turn(|| {
        let (scheduler, mut me) = start(true);
        let system = System::new();
        let slot = install(
            &scheduler,
            vec![always("first"), system_node("system", &system)],
        );
        let node = rank(&scheduler, slot, "system");
        let runs = |count: u32, me: &mut AttachedThread| {
            for run in 0..count {
                assert!(scheduler.switch_system(slot, node, run % 2 == 0).is_ok());
                play(me, slot, 1);
            }
        };
        runs(200, &mut me);
        let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
        runs(1_000, &mut me);
        window.allocated_bytes()
    });
    assert_eq!(allocated, 0, "bytes allocated by the counts of the nodes");
}
