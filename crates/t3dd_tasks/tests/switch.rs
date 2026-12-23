//! A system switched off and on, and the counts of each node (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md
//! amendment 50): the word that holds a node — its suspension after a panic and its switch,
//! each cleared only by its own call —, the runs counted at the end of a run, the skips read
//! off the steps of the graph, never below zero, and nothing written for a skip. That nothing is
//! allocated is the program `switch_no_allocation`, alone in its program.

use core::ops::Range;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use core::time::Duration;
use std::sync::{Arc, Mutex, mpsc};
use std::time::Instant;
use t3dd_base::test_support::{Lift, TEST_MODULE, TEST_WAIT_LIMIT, until_within, within_limit};

use t3dd_base::HasErrorCode;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_tasks::test_support::{KeptRuns, exclusive_node};
use t3dd_tasks::{
    AttachedId, AttachedThread, Band, ExclusiveOutcome, FrameTask, GraphError, GraphSlot,
    GraphSpec, HostWake, ModulePresence, NodeActivity, NodeId, NodeKind, NodeOrigin, NodeRank,
    NodeSpec, PlanInput, RunInput, RunOutcome, RunWait, Scheduler, SuspensionMark, TaskContext,
    TaskFault, VersionBase, WorkPlan, graph_codes,
};

mod l5_graphs;
mod switch_common;

use switch_common::{
    BLOCKS, STEPS, System, always, install, play, rank, reading, start, system_node,
};

/// The systems more of the graph read while its runs end, and its runs.
const READ_SYSTEMS: usize = 32;
const READ_RUNS: u32 = 3_000;

/// What node `name` of the graph of `slot` kept of its plans and its runs.
fn activity(scheduler: &Scheduler, slot: GraphSlot, name: &str) -> NodeActivity {
    reading(scheduler, slot, name).activity
}

/// The steps `runs` runs play.
fn steps(runs: u32) -> u64 {
    u64::from(runs * STEPS)
}

impl System {
    /// The blocks it ran.
    fn ran(&self) -> u64 {
        self.ran.load(Ordering::Acquire)
    }
}

/// A graph of one system that panicked at its first run, suspended since: what a test of it
/// holds.
struct Suspended {
    scheduler: Scheduler,
    me: AttachedThread,
    system: System,
    slot: GraphSlot,
    node: NodeId,
}

/// The graph of one system installed and run once, the system panicking then: it is suspended,
/// and panics no more.
fn suspended() -> Suspended {
    let (scheduler, mut me) = start(false);
    let system = System::new();
    let slot = install(&scheduler, vec![system_node("system", &system)]);
    let node = rank(&scheduler, slot, "system");
    system.panics.store(true, Ordering::Release);
    play(&mut me, slot, 1);
    system.panics.store(false, Ordering::Release);
    Suspended {
        scheduler,
        me,
        system,
        slot,
        node,
    }
}

/// Switched off, a system plans nothing from its next step, and each step it misses reads as a
/// skip; switched on again, it runs from the next run. Switching twice changes nothing the
/// second time.
#[test]
fn a_switched_off_node_plans_nothing_and_counts_a_skip() {
    within_limit(|| {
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
        let off = activity(&scheduler, slot, "system");
        assert!(off.switched_off && !off.suspended, "{off:?}");
        assert_eq!((off.runs, off.skips), (0, steps(2)), "{off:?}");
        assert_eq!((off.plan_blocks, off.last_batches), (0, 0), "{off:?}");
        let first = activity(&scheduler, slot, "first");
        assert_eq!((first.runs, first.skips), (steps(2), 0), "{first:?}");
        assert!(!first.switched_off);

        assert_eq!(scheduler.switch_system(slot, node, true), Ok(true));
        assert_eq!(scheduler.switch_system(slot, node, true), Ok(false));
        play(&mut me, slot, 1);
        assert_eq!(system.ran(), steps(1) * u64::from(BLOCKS));
        let on = activity(&scheduler, slot, "system");
        assert!(!on.switched_off, "{on:?}");
        assert_eq!((on.runs, on.skips), (steps(1), steps(2)), "{on:?}");
    });
}

/// A system that panicked is suspended; switched off too, a resume clears only its suspension:
/// it stays switched off, and plans nothing until it is switched on.
#[test]
fn resume_keeps_a_switch_off() {
    within_limit(|| {
        let Suspended {
            scheduler,
            mut me,
            system,
            slot,
            node,
        } = suspended();
        assert!(activity(&scheduler, slot, "system").suspended);
        assert_eq!(scheduler.switch_system(slot, node, false), Ok(true));
        assert_eq!(scheduler.resume_system(slot, node), Ok(()));
        let resumed = activity(&scheduler, slot, "system");
        assert!(!resumed.suspended && resumed.switched_off, "{resumed:?}");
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
    within_limit(|| {
        let Suspended {
            scheduler,
            mut me,
            system,
            slot,
            node,
        } = suspended();
        assert_eq!(
            scheduler.switch_system(slot, node, true),
            Ok(false),
            "a suspended system is not switched off"
        );
        assert_eq!(scheduler.switch_system(slot, node, false), Ok(true));
        assert_eq!(scheduler.switch_system(slot, node, true), Ok(true));
        let held = activity(&scheduler, slot, "system");
        assert!(held.suspended && !held.switched_off, "{held:?}");
        play(&mut me, slot, 1);
        assert_eq!(system.ran(), 0, "switching on never resumes a system");
        assert_eq!(scheduler.resume_system(slot, node), Ok(()));
        play(&mut me, slot, 1);
        assert_eq!(system.ran(), steps(1) * u64::from(BLOCKS));
    });
}

/// A system of two passes, both suspended, resumed while a step stands between them: neither runs
/// in that step, both run from the next one. The later pass alone would read what the first never
/// wrote.
#[test]
fn a_resume_during_a_step_reaches_every_pass_from_the_next() {
    within_limit(|| {
        let (scheduler, mut me) = start(false);
        let passes = [System::new(), System::new()];
        let (stands, stood) = mpsc::channel();
        let (go_on, resumed) = mpsc::channel();
        let resumed = Mutex::new(resumed);
        // Whether the node between the two passes waits, once, for the resume.
        let waits = Arc::new(AtomicBool::new(false));
        let waiting = Arc::clone(&waits);
        let between = exclusive_node("between", TEST_MODULE, move |_, _| {
            if waiting.swap(false, Ordering::AcqRel) {
                let _told = stands.send(());
                let _resumed = resumed.locked().recv_timeout(TEST_WAIT_LIMIT);
            }
            Ok(ExclusiveOutcome::Continue)
        });
        // What the last node of each step reads of the first pass: the mark a track goes to sleep
        // with, and whether the pass is suspended.
        let reads = Arc::new(Mutex::new(Vec::new()));
        let kept = Arc::clone(&reads);
        let reader = exclusive_node("reader", TEST_MODULE, move |ctx, _| {
            let mark = ctx.suspensions();
            kept.locked().push((mark, ctx.is_suspended(NodeRank(0))));
            Ok(ExclusiveOutcome::Continue)
        });
        let slot = install(
            &scheduler,
            vec![
                system_node("system", &passes[0]),
                between,
                system_node("system", &passes[1]),
                reader,
            ],
        );
        for pass in &passes {
            pass.panics.store(true, Ordering::Release);
        }
        play(&mut me, slot, 1);
        assert_eq!(scheduler.suspended_systems().len(), passes.len());
        for pass in &passes {
            pass.panics.store(false, Ordering::Release);
        }
        reads.locked().clear();
        waits.store(true, Ordering::Release);
        let resumer = &scheduler;
        std::thread::scope(|scope| {
            scope.spawn(move || {
                assert_eq!(stood.recv_timeout(TEST_WAIT_LIMIT), Ok(()));
                for system in resumer.suspended_systems() {
                    // The first resume takes both passes: the second finds nothing suspended.
                    let _resumed = resumer.resume_system(system.slot, system.node);
                }
                assert!(resumer.suspended_systems().is_empty());
                assert_eq!(go_on.send(()), Ok(()));
            });
            play(&mut me, slot, 1);
        });
        // The step the resume crossed leaves its track told of it: what it read is not of now.
        let read = core::mem::take(&mut *reads.locked());
        let crossed = read[0];
        let last = read[read.len() - 1];
        let moved = |mark: Option<SuspensionMark>| {
            mark.is_some_and(|mark| scheduler.suspensions_moved(mark))
        };
        assert!(crossed.1 && moved(crossed.0), "{read:?}");
        assert!(!last.1 && !moved(last.0), "{read:?}");
        let from_the_next = (steps(1) - 1) * u64::from(BLOCKS);
        assert_eq!(
            passes.each_ref().map(System::ran),
            [from_the_next, from_the_next]
        );
        play(&mut me, slot, 1);
        let after = from_the_next + steps(1) * u64::from(BLOCKS);
        assert_eq!(passes.each_ref().map(System::ran), [after, after]);
    });
}

/// What `suspension_reader` read at its last run: the mark of its slot, and whether the node of
/// rank 0 is suspended.
type SuspensionRead = Arc<Mutex<Option<(SuspensionMark, bool)>>>;

/// A node that reads what is suspended in its graph, and where it leaves it.
fn suspension_reader() -> (NodeSpec, SuspensionRead) {
    let read = SuspensionRead::default();
    let kept = Arc::clone(&read);
    let node = exclusive_node("reader", TEST_MODULE, move |ctx, _| {
        let mark = ctx.suspensions();
        *kept.locked() = mark.map(|mark| (mark, ctx.is_suspended(NodeRank(0))));
        Ok(ExclusiveOutcome::Continue)
    });
    (node, read)
}

/// What the last node of a step reads of the systems suspended, and what it kept of it that a
/// change since moves: a panic, a resume, which also tells the host, and a graph that takes the
/// place of the one a system is suspended in; never another graph, nor a slot given back.
#[test]
fn a_change_of_what_is_suspended_moves_what_a_node_read() {
    within_limit(|| {
        let (scheduler, mut me) = start(false);
        let told = Arc::new(AtomicU32::new(0));
        let counted = Arc::clone(&told);
        assert!(scheduler.set_host_waker(Box::new(move |why| {
            if why == HostWake::SystemResumed {
                counted.fetch_add(1, Ordering::AcqRel);
            }
        })));
        let system = System::new();
        let (reader, read) = suspension_reader();
        let slot = install(&scheduler, vec![system_node("system", &system), reader]);
        let node = rank(&scheduler, slot, "system");
        assert_eq!(node, NodeRank(0));
        let mut played = |panics: bool| {
            system.panics.store(panics, Ordering::Release);
            play(&mut me, slot, 1);
            match *read.locked() {
                Some(read) => read,
                None => panic!("the node read its graph"),
            }
        };
        let (at_first, suspended) = played(false);
        assert!(!suspended && !scheduler.suspensions_moved(at_first));
        let (panicked, suspended) = played(true);
        assert!(suspended && !scheduler.suspensions_moved(panicked));
        assert!(scheduler.suspensions_moved(at_first));
        assert_eq!(told.load(Ordering::Acquire), 0);
        assert_eq!(scheduler.resume_system(slot, node), Ok(()));
        assert_eq!(told.load(Ordering::Acquire), 1);
        assert!(scheduler.suspensions_moved(panicked));
        let (resumed, suspended) = played(false);
        assert!(!suspended && !scheduler.suspensions_moved(resumed));
        // Another graph in the slot: nothing moves while nothing was suspended.
        l5_graphs::install(
            &scheduler,
            slot,
            GraphSpec::new("other", vec![always("first")]),
        );
        assert!(!scheduler.suspensions_moved(resumed));
        let again = install(&scheduler, vec![system_node("system", &system)]);
        system.panics.store(true, Ordering::Release);
        play(&mut me, again, 1);
        assert!(!scheduler.suspensions_moved(resumed));
        assert_eq!(scheduler.release_graph_slot(slot), Ok(()));
        assert!(!scheduler.suspensions_moved(at_first));
    });
}

/// The graph a system is suspended in goes: what is suspended changed.
#[test]
fn a_graph_replaced_takes_its_suspension_with_it() {
    within_limit(|| {
        let (scheduler, mut me) = start(false);
        let system = System::new();
        let (reader, read) = suspension_reader();
        let slot = install(&scheduler, vec![system_node("system", &system), reader]);
        system.panics.store(true, Ordering::Release);
        play(&mut me, slot, 1);
        let Some((mark, _)) = *read.locked() else {
            panic!("the node read its graph");
        };
        assert!(!scheduler.suspensions_moved(mark));
        l5_graphs::install(
            &scheduler,
            slot,
            GraphSpec::new("other", vec![always("first")]),
        );
        assert!(scheduler.suspensions_moved(mark));
    });
}

/// A node the engine poses is never switched off: refused with its code, and it keeps running;
/// a rank the graph does not have names no graph.
#[test]
fn a_switch_of_a_template_node_is_refused() {
    within_limit(|| {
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
        let read = activity(&scheduler, slot, "end");
        assert!(!read.switched_off);
        assert_eq!((read.runs, read.skips), (steps(1), 0), "{read:?}");
    });
}

/// A milestone is never switched off: switched off, it would end on the spot and release its
/// successors without its signal.
#[test]
fn a_switch_of_a_milestone_is_refused() {
    within_limit(|| {
        let (scheduler, _me) = start(false);
        let slot = install(
            &scheduler,
            vec![NodeSpec::new("milestone", TEST_MODULE, NodeKind::Milestone)],
        );
        let milestone = reading(&scheduler, slot, "milestone");
        assert_eq!(milestone.origin, NodeOrigin::System);
        assert_eq!(
            scheduler.switch_system(slot, milestone.rank, false),
            Err(GraphError::NodeNotASystem)
        );
        assert!(!activity(&scheduler, slot, "milestone").switched_off);
    });
}

/// A node whose bound thread left before it ran is not counted as run: the run fails, the node
/// reads one skip and no run.
#[test]
fn a_node_whose_thread_left_is_not_counted_as_run() {
    within_limit(|| {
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
            let bound = activity(scheduler, slot, "bound");
            assert_eq!((bound.runs, bound.skips), (0, 1), "{bound:?}");
            // The run failed: the final node after it ends on the spot, a skip too.
            let end = activity(scheduler, slot, "end");
            assert_eq!((end.runs, end.skips), (0, 1), "{end:?}");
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
    within_limit(|| {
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
            // bound of the whole test (`within_limit`).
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
            let bound = activity(scheduler, slot, "bound");
            assert_eq!((bound.runs, bound.skips), (0, 1), "{bound:?}");
        });
    });
}

/// A milestone ends by its signal: one that declares the presence of a module, which would
/// end it on the spot when the module is absent, is refused at the compilation.
#[test]
fn a_milestone_with_a_presence_is_refused() {
    within_limit(|| {
        let (scheduler, _me) = start(false);
        let mut milestone = NodeSpec::new("milestone", TEST_MODULE, NodeKind::Milestone);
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
    within_limit(|| {
        let (scheduler, mut me) = start(false);
        let (sometimes, switched) = (System::new(), System::new());
        let alternate = Alternate {
            system: sometimes.clone(),
            plans: AtomicU32::new(0),
        };
        let nodes = vec![
            always("always"),
            NodeSpec::new(
                "sometimes",
                TEST_MODULE,
                NodeKind::Parallel(Box::new(alternate)),
            ),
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
        let count = |name| activity(&scheduler, slot, name).runs;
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
    within_limit(|| {
        let (scheduler, mut me) = start(false);
        let system = System::new();
        let mut nodes = vec![always("first"), system_node("system", &system)];
        nodes.extend((0..READ_SYSTEMS).map(|_| system_node("other", &System::new())));
        let slot = install(&scheduler, nodes);
        let node = rank(&scheduler, slot, "system");
        let (started, ended, done) = (AtomicU64::new(0), AtomicU64::new(0), AtomicBool::new(false));
        let readings = AtomicU64::new(0);
        std::thread::scope(|scope| {
            // The reader stops as the guard falls, whatever way the test ends.
            let stopped = Lift::releasing(&done);
            let reader = scope.spawn(|| {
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
                    readings.fetch_add(1, Ordering::AcqRel);
                }
            });
            // Past its runs, the test plays on until the reader read or fell, at most the bound of
            // a wait: workers of a high class may keep it off the cores of a loaded machine
            // meanwhile.
            let begun = Instant::now();
            let unread = || {
                readings.load(Ordering::Acquire) == 0
                    && !reader.is_finished()
                    && begun.elapsed() < TEST_WAIT_LIMIT
            };
            for run in (0_u32..).take_while(|run| *run < READ_RUNS || unread()) {
                assert!(scheduler.switch_system(slot, node, run % 3 != 0).is_ok());
                started.fetch_add(1, Ordering::AcqRel);
                play(&mut me, slot, 1);
                ended.fetch_add(1, Ordering::AcqRel);
            }
            drop(stopped);
            assert!(reader.join().is_ok(), "the reader failed");
        });
        assert!(
            readings.load(Ordering::Acquire) > 0,
            "the reader never read"
        );
    });
}

/// A node that skips every step of timed runs writes nothing of its own: no run, no time — its
/// summed time stays absent until it runs —, and its other counts are those it had.
#[test]
fn a_skipped_node_writes_nothing() {
    within_limit(|| {
        let (scheduler, mut me) = start(true);
        let (never, once) = (System::new(), System::new());
        let slot = install(
            &scheduler,
            vec![system_node("never", &never), system_node("once", &once)],
        );
        let never_node = rank(&scheduler, slot, "never");
        assert_eq!(scheduler.switch_system(slot, never_node, false), Ok(true));
        play(&mut me, slot, 2);
        let never_read = activity(&scheduler, slot, "never");
        assert_eq!(
            (never_read.runs, never_read.total_ns),
            (0, None),
            "{never_read:?}"
        );
        assert_eq!(never_read.skips, steps(2));

        let once_node = rank(&scheduler, slot, "once");
        let before = activity(&scheduler, slot, "once");
        assert_eq!(before.runs, steps(2));
        assert!(before.total_ns.is_some(), "{before:?}");
        assert_eq!(scheduler.switch_system(slot, once_node, false), Ok(true));
        play(&mut me, slot, 2);
        let after = activity(&scheduler, slot, "once");
        assert_eq!(
            (
                after.runs,
                after.total_ns,
                after.cost_per_row_ns,
                after.overruns,
                after.longest_ns
            ),
            (
                before.runs,
                before.total_ns,
                before.cost_per_row_ns,
                before.overruns,
                before.longest_ns
            ),
            "a node that skipped wrote nothing of its own"
        );
        assert_eq!(after.skips, steps(2));
    });
}
