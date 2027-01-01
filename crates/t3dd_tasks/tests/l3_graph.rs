//! The graph of a step (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/004-ordonnanceur-le-graphe-d-une-etape.md §3.7, §3.8, §3.18, §3.23 point 8, §3.24
//! point 1; lot L3): compilation and its refusals, steps re-armed with their versions, the
//! early end, the chain of exclusive nodes on one worker, absent modules, the binding,
//! children, milestones, a run armed after another, the same results at any number of
//! participants, graphs installed again under load, nodes bound to a thread, zero worker
//! threads, a panic caught at the frontier of a batch, and the urgent band taken first by
//! every participant, a thread with nodes bound to it included.

use t3dd_base::test_support::{
    Lift, TEST_INNER_WAIT_LIMIT, TEST_MODULE, TEST_WAIT_LIMIT, held_until, held_while,
};
use t3dd_topology::CpuTopology;
mod bound;
mod image_period;
mod l3_common;
mod poll;
mod wait;

use core::any::Any;
use core::ops::Range;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use core::time::Duration;
use std::sync::Arc;
use std::time::Instant;

use atomic_refcell::AtomicRefCell;
use l3_common::{
    Back, FILL, FILLED, Harness, Par, Track, Versions, back_track, config, counter_at,
    drain_fillers, excl, fill_queues, one_level, par, small_queues, step_end, track, within,
};
use t3dd_base::{HasErrorCode, NanoDuration};
use t3dd_tasks::test_support::{
    AlwaysPanics, BindPanics, IdleBlocks, WorkerRole, bound, compiled, current_worker_role,
    installed, pose_wake_cost, pumped_until, reserved_slot, start_without_workers,
};
use t3dd_tasks::{
    AccessKey, AccessSet, AttachedRole, Band, BindError, BlockOutput, CoreOccupancy, Determinism,
    ExclusiveOutcome, FrameTask, GpuVariantId, GraphError, GraphSpec, MilestoneRef, ModulePresence,
    NoThreads, NodeKind, NodeOrigin, NodeSpec, OrderConstraint, PanicPolicy, PlanInput, RunOutcome,
    RunWait, TaskContext, TaskFault, TaskKind, TaskPayload, VersionBase, WorkPlan, WorkerLocal,
    graph_codes,
};
use wait::until;

/// A lot of `until` steps on a fresh track.
fn steps(until: u64) -> Box<Track> {
    Box::new(Track {
        until,
        ..Track::default()
    })
}

/// The nodes ran, by kind of test.
fn counter() -> Arc<AtomicU64> {
    Arc::new(AtomicU64::new(0))
}

/// Whether the current thread is a worker of `role`.
fn on_worker(role: WorkerRole) -> bool {
    current_worker_role() == Some(role)
}

/// Starts a run of the graph of `slot`, in `band`, without input nor port.
fn launch(
    me: &mut t3dd_tasks::AttachedThread,
    slot: t3dd_tasks::GraphSlot,
    band: Band,
) -> t3dd_tasks::RunTicket {
    match me.run_graph(slot, band, VersionBase(0)) {
        Ok(ticket) => ticket,
        Err(error) => panic!("{error}"),
    }
}

/// Arms a run of the graph of `slot`, in the band of a frame, to start at the end of `after`.
fn launch_after(
    me: &mut t3dd_tasks::AttachedThread,
    slot: t3dd_tasks::GraphSlot,
    after: t3dd_tasks::RunTicket,
) -> t3dd_tasks::RunTicket {
    match me.run_graph_after(slot, Band::Frame, after) {
        Ok(ticket) => ticket,
        Err(error) => panic!("{error}"),
    }
}

/// Waits, sleeping, until `flag` is set or `TEST_WAIT_LIMIT` passed: whether it was set.
fn comes(flag: &AtomicBool) -> bool {
    until(|| flag.load(Ordering::Acquire))
}

/// How the run of `ticket` ended, once it did: `None` past `TEST_WAIT_LIMIT`. It never pumps.
fn ended(me: &t3dd_tasks::AttachedThread, ticket: t3dd_tasks::RunTicket) -> Option<RunOutcome> {
    let mut outcome = None;
    let _ = until(|| {
        outcome = me.is_done(ticket);
        outcome.is_some()
    });
    outcome
}

/// Whether every worker of `scheduler` sleeps, but `awake` of them, and none searches.
fn asleep_but(scheduler: &t3dd_tasks::Scheduler, awake: u32) -> bool {
    let status = scheduler.status();
    status.searching == [0, 0] && status.asleep.iter().sum::<u32>() + awake >= status.live_workers
}

/// A gate of a run, in the place of a pause: its node says it is reached, then holds while the
/// test keeps it closed — until the workers the test wants asleep sleep, read in the status. Open
/// at first, for the lots that warm a graph up.
struct Gate {
    reached: AtomicBool,
    closed: AtomicBool,
}

impl Gate {
    fn new() -> Arc<Self> {
        Arc::new(Self {
            reached: AtomicBool::new(false),
            closed: AtomicBool::new(false),
        })
    }

    /// Its node: reached, then it holds while the gate is closed, at most the bound of a whole
    /// test, as a last resort (`held_while`): a gate still closed past it fails the node.
    fn pass(&self) {
        self.reached.store(true, Ordering::Release);
        held_while(&self.closed);
        assert!(
            !self.closed.load(Ordering::Acquire),
            "the gate was never opened"
        );
    }

    /// Closed for the next run, until the guard it gives falls, whatever way the test ends.
    fn close(&self) -> Lift<'_> {
        self.reached.store(false, Ordering::Release);
        Lift::holding(&self.closed)
    }

    /// Opened, `closed` dropped, once its node is reached and every worker of `scheduler` but
    /// `awake` sleeps.
    fn open_when_asleep(&self, closed: Lift<'_>, scheduler: &t3dd_tasks::Scheduler, awake: u32) {
        assert!(comes(&self.reached), "the gate was never reached");
        assert!(
            until(|| asleep_but(scheduler, awake)),
            "the workers never fell asleep"
        );
        drop(closed);
    }
}

/// An exclusive node that passes `gate`.
fn gate(gate: &Arc<Gate>) -> NodeSpec {
    let gate = Arc::clone(gate);
    excl("gate", move |_, _| {
        gate.pass();
        ExclusiveOutcome::Continue
    })
}

#[test]
fn the_same_spec_gives_the_same_graph() {
    within(|| {
        let harness = Harness::new(&config(2), &one_level(4));
        let spec = || {
            GraphSpec::new(
                "test",
                vec![
                    {
                        let mut node = par("write", 1, |_, _| {});
                        node.access = AccessSet::new().write(AccessKey(1));
                        node
                    },
                    {
                        let mut node = par("read", 1, |_, _| {});
                        node.access = AccessSet::new().read(AccessKey(1));
                        node
                    },
                    par("apart", 1, |_, _| {}),
                    excl("barrier", |_, _| ExclusiveOutcome::Continue),
                    par("after", 1, |_, _| {}),
                ],
            )
        };
        let first = harness.install(spec());
        let second = harness.install(spec());
        let read = |slot| match harness.scheduler.graph_nodes(slot) {
            Ok(nodes) => nodes
                .into_iter()
                .map(|node| (node.name, node.rank, node.successors))
                .collect::<Vec<_>>(),
            Err(error) => panic!("{error}"),
        };
        let nodes = read(first);
        assert_eq!(nodes, read(second));
        let names: Vec<&str> = nodes.iter().map(|node| node.0).collect();
        assert_eq!(names, ["write", "read", "apart", "barrier", "after"]);
        // A conflict orders the writer before the reader; the barrier follows every node
        // before it, the edge from the writer reduced away; the node after follows it.
        let successors: Vec<Vec<u32>> = nodes
            .iter()
            .map(|node| node.2.iter().map(|next| next.0).collect())
            .collect();
        assert_eq!(successors, [vec![1], vec![3], vec![3], vec![4], vec![]]);
    });
}

#[test]
fn compilation_refuses_what_cannot_run() {
    within(|| {
        let harness = Harness::new(&config(1), &one_level(2));
        let code = |spec: GraphSpec| match harness.scheduler.compile_graph(spec) {
            Ok(_) => None,
            Err(error) => Some(error.code()),
        };
        let mut first = par("first", 1, |_, _| {});
        first.order = vec![OrderConstraint::After(1)];
        let mut second = par("second", 1, |_, _| {});
        second.order = vec![OrderConstraint::After(0)];
        assert_eq!(
            code(GraphSpec::new("test", vec![first, second])),
            Some(graph_codes::GRAPH_CYCLE)
        );
        let mut background = par("background", 1, |_, _| {});
        background.band = Band::Deferred;
        let mut frame = par("frame", 1, |_, _| {});
        frame.order = vec![OrderConstraint::After(0)];
        assert_eq!(
            code(GraphSpec::new("test", vec![background, frame])),
            Some(graph_codes::GRAPH_BAND_INVERSION)
        );
        let mut lost = par("lost", 1, |_, _| {});
        lost.order = vec![OrderConstraint::Before(9)];
        assert_eq!(
            code(GraphSpec::new("test", vec![lost])),
            Some(graph_codes::GRAPH_UNKNOWN_NODE)
        );
    });
}

#[test]
fn gpu_variant_refused_on_deterministic_node() {
    within(|| {
        let harness = Harness::new(&config(1), &one_level(2));
        let mut node = par("simulation", 4, |_, _| {});
        node.gpu_variant = Some(GpuVariantId(3));
        node.determinism = Determinism::Required;
        match harness
            .scheduler
            .compile_graph(GraphSpec::new("test", vec![node]))
        {
            Err(GraphError::GpuVariantOnDeterministicNode { node }) => {
                assert_eq!(node, "simulation");
            }
            Err(error) => panic!("refused for another reason: {error}"),
            Ok(_) => panic!("a GPU version on a node of required determinism was compiled"),
        }
    });
}

#[test]
fn gpu_variant_declared_never_chosen_in_p1() {
    within(|| {
        let mut harness = Harness::new(&config(2), &one_level(4));
        let on_processor = counter();
        let ran = Arc::clone(&on_processor);
        let mut effects = par("effects", 8, move |_, blocks| {
            ran.fetch_add(u64::from(blocks.end - blocks.start), Ordering::AcqRel);
        });
        effects.gpu_variant = Some(GpuVariantId(7));
        effects.determinism = Determinism::Free;
        let slot = harness.install(GraphSpec::new("test", vec![effects, step_end("end")]));
        let nodes = match harness.scheduler.graph_nodes(slot) {
            Ok(nodes) => nodes,
            Err(error) => panic!("{error}"),
        };
        assert_eq!(nodes[0].gpu_variant, Some(GpuVariantId(7)));
        assert_eq!(nodes[0].determinism, Determinism::Free);
        let back = harness.lot(slot, Band::Frame, VersionBase(0), steps(5));
        assert_eq!(back.outcome, RunOutcome::Done);
        // Declared, kept, read — and the version of the processor runs every block of every
        // step: the GPU version is never chosen.
        assert_eq!(on_processor.load(Ordering::Acquire), 5 * 8);
    });
}

/// A lot of steps, three times, at `workers` workers (0: the test thread alone, no thread at
/// all): every block of every step once, the versions always up, the base carried.
fn steps_rearm_at(workers: u32) {
    within(move || {
        let config = config(workers);
        let mut harness = if workers == 0 {
            Harness::with_provider(&config, &one_level(1), Box::new(NoThreads))
        } else {
            Harness::new(
                &config,
                &one_level(t3dd_base::saturated_u16_of_u32(workers)),
            )
        };
        const BLOCKS: u32 = 16;
        let hits: Arc<Vec<AtomicU64>> = Arc::new((0..BLOCKS).map(|_| AtomicU64::new(0)).collect());
        let versions = Arc::new(Versions::new());
        let seen = Arc::clone(&versions);
        let counted = Arc::clone(&hits);
        let seen_end = Arc::clone(&versions);
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
                excl("frontier", move |ctx, _| {
                    seen.see(ctx.version());
                    ExclusiveOutcome::Continue
                }),
                par("systems", BLOCKS, move |_, blocks| {
                    for block in blocks {
                        counted[block as usize].fetch_add(1, Ordering::AcqRel);
                    }
                }),
                excl("end", move |ctx, input| {
                    seen_end.see(ctx.version());
                    let track = track(input);
                    track.step += 1;
                    if track.step < track.until {
                        ExclusiveOutcome::RepeatStep
                    } else {
                        ExclusiveOutcome::Finish
                    }
                }),
            ],
        ));
        let mut base = VersionBase(0);
        for lot in 1..=3_u64 {
            let mut back = harness.lot(slot, Band::Frame, base, steps(10));
            assert_eq!(back.outcome, RunOutcome::Done);
            assert_eq!(back.report.steps, 9);
            assert_eq!(back_track(&mut back).step, 10);
            assert!(back.report.version_base_end > base);
            base = back.report.version_base_end;
            for hit in hits.iter() {
                assert_eq!(hit.load(Ordering::Acquire), 10 * lot);
            }
        }
        assert!(!versions.fell(), "a version went down");
    });
}

#[test]
fn steps_rearm_at_one_participant() {
    steps_rearm_at(0);
}

#[test]
fn steps_rearm_at_two_participants() {
    steps_rearm_at(1);
}

#[test]
fn steps_rearm_at_three_participants() {
    steps_rearm_at(2);
}

#[test]
fn steps_rearm_at_sixty_four_participants() {
    steps_rearm_at(63);
}

#[test]
fn steps_rearm_at_two_hundred_fifty_six_participants() {
    steps_rearm_at(255);
}

#[test]
fn early_end_gives_the_input_back_and_the_next_lot_plays_whole() {
    within(|| {
        let mut harness = Harness::new(&config(3), &one_level(4));
        let systems = counter();
        let after = counter();
        let ran = Arc::clone(&systems);
        let later = Arc::clone(&after);
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
                excl("frontier", |_, input| {
                    let track = track(input);
                    if track.end_at == Some(track.step + 1) {
                        // A pause at step k: decided before the step opens.
                        ExclusiveOutcome::EndRun
                    } else {
                        ExclusiveOutcome::Continue
                    }
                }),
                par("systems", 4, move |_, blocks| {
                    ran.fetch_add(u64::from(blocks.end - blocks.start), Ordering::AcqRel);
                }),
                excl("after", move |_, _| {
                    later.fetch_add(1, Ordering::AcqRel);
                    ExclusiveOutcome::Continue
                }),
                step_end("end"),
            ],
        ));
        let mut back = harness.lot(
            slot,
            Band::Frame,
            VersionBase(0),
            Box::new(Track {
                until: 10,
                end_at: Some(4),
                ..Track::default()
            }),
        );
        assert_eq!(
            back.outcome,
            RunOutcome::Ended {
                node: "frontier",
                steps_completed: 3
            }
        );
        assert_eq!(back_track(&mut back).step, 3);
        assert_eq!(systems.load(Ordering::Acquire), 3 * 4);
        assert_eq!(after.load(Ordering::Acquire), 3);
        // The next lot plays all its steps.
        let track = back_track(&mut back);
        track.end_at = None;
        track.until = 8;
        let back = harness.lot(slot, Band::Frame, back.report.version_base_end, back.input);
        assert_eq!(back.outcome, RunOutcome::Done);
        assert_eq!(systems.load(Ordering::Acquire), 8 * 4);
        assert_eq!(after.load(Ordering::Acquire), 8);
    });
}

#[test]
fn empty_steps_chain_on_one_worker() {
    within(|| {
        let mut harness = Harness::new(&config(7), &one_level(8));
        let first = Arc::new(AtomicU64::new(u64::MAX));
        let elsewhere = counter();
        let exclusive = |name| {
            let first = Arc::clone(&first);
            let elsewhere = Arc::clone(&elsewhere);
            excl(name, move |ctx, _| {
                let me = ctx.participant().0 as u64;
                if let Err(other) =
                    first.compare_exchange(u64::MAX, me, Ordering::AcqRel, Ordering::Acquire)
                    && other != me
                {
                    elsewhere.fetch_add(1, Ordering::AcqRel);
                }
                ExclusiveOutcome::Continue
            })
        };
        let empty = |name| par(name, 0, |_, _| {});
        let mut nodes = Vec::new();
        for (exclusive_name, empty_name) in [
            ("frontier", "read"),
            ("plan", "stores"),
            ("entities", "react"),
            ("react_apply", "publish"),
            ("before_report", "late"),
        ] {
            nodes.push(exclusive(exclusive_name));
            nodes.push(empty(empty_name));
            nodes.push(empty(empty_name));
        }
        nodes.push(step_end("report"));
        let slot = harness.install(GraphSpec::new("test", nodes));
        let mut base = VersionBase(0);
        for _ in 0..20 {
            first.store(u64::MAX, Ordering::Release);
            let back = harness.lot(slot, Band::Frame, base, steps(50));
            assert_eq!(back.outcome, RunOutcome::Done);
            assert_eq!(back.report.steps, 49);
            assert_eq!(back.report.nodes_skipped, 50 * 10);
            base = back.report.version_base_end;
        }
        // A lot of steps where nothing changes runs whole on one participant: every
        // exclusive node of it, through the slot of continuation.
        assert_eq!(elsewhere.load(Ordering::Acquire), 0);
    });
}

/// A parallel node whose plans and batches are counted.
fn counted(
    name: &'static str,
    blocks: u32,
    plans: &Arc<AtomicU64>,
    runs: &Arc<AtomicU64>,
) -> NodeSpec {
    let plans = Arc::clone(plans);
    let runs = Arc::clone(runs);
    NodeSpec::new(
        name,
        TEST_MODULE,
        NodeKind::Parallel(Box::new(Par {
            plan: Box::new(move |_| {
                plans.fetch_add(1, Ordering::AcqRel);
                WorkPlan { blocks, rows: None }
            }),
            run: Box::new(move |_, blocks| {
                runs.fetch_add(u64::from(blocks.end - blocks.start), Ordering::AcqRel);
            }),
        })),
    )
}

#[test]
fn absent_node_plans_nothing() {
    within(|| {
        let mut harness = Harness::new(&config(3), &one_level(4));
        let presence = ModulePresence::new_absent();
        let (plans, runs, exclusive, core) = (counter(), counter(), counter(), counter());
        let mut module_node = counted("module_system", 4, &plans, &runs);
        module_node.presence = Some(presence.clone());
        let ran = Arc::clone(&exclusive);
        let mut module_exclusive = excl("module_exclusive", move |_, _| {
            ran.fetch_add(1, Ordering::AcqRel);
            ExclusiveOutcome::Continue
        });
        module_exclusive.presence = Some(presence.clone());
        let core_runs = Arc::clone(&core);
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
                excl("frontier", |_, _| ExclusiveOutcome::Continue),
                module_node,
                module_exclusive,
                par("core_system", 2, move |_, blocks| {
                    core_runs.fetch_add(u64::from(blocks.end - blocks.start), Ordering::AcqRel);
                }),
                step_end("end"),
            ],
        ));
        let back = harness.lot(slot, Band::Frame, VersionBase(0), steps(5));
        assert_eq!(back.outcome, RunOutcome::Done);
        // Absent: the plan is never called, no task, no borrow; the exclusive node is
        // skipped; the nodes after it are released all the same.
        assert_eq!(plans.load(Ordering::Acquire), 0);
        assert_eq!(runs.load(Ordering::Acquire), 0);
        assert_eq!(exclusive.load(Ordering::Acquire), 0);
        assert_eq!(core.load(Ordering::Acquire), 5 * 2);
        presence.set_present();
        let back = harness.lot(slot, Band::Frame, back.report.version_base_end, steps(5));
        assert_eq!(back.outcome, RunOutcome::Done);
        assert_eq!(plans.load(Ordering::Acquire), 5);
        assert_eq!(runs.load(Ordering::Acquire), 5 * 4);
        assert_eq!(exclusive.load(Ordering::Acquire), 5);
        assert_eq!(core.load(Ordering::Acquire), 10 * 2);
    });
}

/// A parallel node that refuses any binding.
struct Refuses;

impl FrameTask for Refuses {
    fn plan(&self, _: &PlanInput) -> WorkPlan {
        WorkPlan::default()
    }

    fn run(&self, _: &TaskContext<'_>, _: Range<u32>) -> Result<(), TaskFault> {
        Ok(())
    }

    fn bind(&mut self, _: &mut dyn Any) -> Result<(), BindError> {
        Err(BindError {
            code: graph_codes::BIND_FAILED,
        })
    }
}

#[test]
fn refused_bind_keeps_absent_nodes_idle() {
    within(|| {
        let mut harness = Harness::new(&config(3), &one_level(4));
        let presence = ModulePresence::new_absent();
        presence.set_present();
        let (plans, runs, core) = (counter(), counter(), counter());
        let mut module_node = counted("module_system", 4, &plans, &runs);
        module_node.presence = Some(presence.clone());
        let core_runs = Arc::clone(&core);
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
                excl("frontier", |_, _| ExclusiveOutcome::Continue),
                module_node,
                par("core_system", 1, move |_, _| {
                    core_runs.fetch_add(1, Ordering::AcqRel);
                }),
                step_end("end"),
            ],
        ));
        let back = harness.lot(slot, Band::Frame, VersionBase(0), steps(2));
        assert_eq!(runs.load(Ordering::Acquire), 2 * 4);
        // The module stops (S3 sets it absent), then the graph without it does not bind.
        presence.set_absent();
        let compiled = compiled(
            &harness.scheduler,
            GraphSpec::new(
                "test",
                vec![
                    excl("frontier", |_, _| ExclusiveOutcome::Continue),
                    NodeSpec::new(
                        "refuses",
                        TEST_MODULE,
                        NodeKind::Parallel(Box::new(Refuses)),
                    ),
                    step_end("end"),
                ],
            ),
        );
        assert!(compiled.bind(&mut ()).is_err());
        // The old graph serves on: a thousand steps, and none plays a node of the module.
        let plans_before = plans.load(Ordering::Acquire);
        let back = harness.lot(
            slot,
            Band::Frame,
            back.report.version_base_end,
            steps(1_000),
        );
        assert_eq!(back.outcome, RunOutcome::Done);
        assert_eq!(plans.load(Ordering::Acquire), plans_before);
        assert_eq!(runs.load(Ordering::Acquire), 2 * 4);
        assert_eq!(core.load(Ordering::Acquire), 2 + 1_000);
    });
}

/// What a node takes at its binding, standing for the share of storage of the world.
struct StandIn(u32);

/// A node that needs a `StandIn` at its binding.
struct NeedsShare {
    share: Option<u32>,
    seen: Arc<AtomicU64>,
}

impl FrameTask for NeedsShare {
    fn plan(&self, _: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: 1,
            rows: None,
        }
    }

    fn run(&self, _: &TaskContext<'_>, _: Range<u32>) -> Result<(), TaskFault> {
        self.seen
            .store(u64::from(self.share.unwrap_or(0)), Ordering::Release);
        Ok(())
    }

    fn bind(&mut self, binding: &mut dyn Any) -> Result<(), BindError> {
        match binding.downcast_mut::<StandIn>() {
            Some(share) => {
                self.share = Some(share.0);
                Ok(())
            }
            None => Err(BindError {
                code: graph_codes::BIND_FAILED,
            }),
        }
    }
}

#[test]
fn bind_refused_returns_graph() {
    within(|| {
        let mut harness = Harness::new(&config(1), &one_level(2));
        let seen = counter();
        let compiled = compiled(
            &harness.scheduler,
            GraphSpec::new(
                "test",
                vec![
                    NodeSpec::new(
                        "needs_share",
                        TEST_MODULE,
                        NodeKind::Parallel(Box::new(NeedsShare {
                            share: None,
                            seen: Arc::clone(&seen),
                        })),
                    ),
                    step_end("end"),
                ],
            ),
        );
        // Another value than the one awaited: refused, the node named, the graph given back.
        let refused = match compiled.bind(&mut 5_u64) {
            Ok(_) => panic!("bound to the wrong value"),
            Err(refused) => refused,
        };
        assert_eq!(refused.node, "needs_share");
        assert_eq!(refused.error.code, graph_codes::BIND_FAILED);
        let bound = match refused.graph.bind(&mut StandIn(42)) {
            Ok(bound) => bound,
            Err(refused) => panic!("refused again: {}", refused.node),
        };
        let slot = reserved_slot(&harness.scheduler);
        assert!(harness.scheduler.install_graph(slot, bound).is_ok());
        let back = harness.lot(slot, Band::Frame, VersionBase(0), steps(1));
        assert_eq!(back.outcome, RunOutcome::Done);
        assert_eq!(seen.load(Ordering::Acquire), 42);
    });
}

/// The children run, across the test of nesting.
static CHILDREN: AtomicU64 = AtomicU64::new(0);

fn child(_: &TaskContext<'_>, _: TaskPayload) {
    CHILDREN.fetch_add(1, Ordering::AcqRel);
}

static CHILD: TaskKind = TaskKind {
    name: "test.child",
    run: child,
};

#[test]
fn children_end_before_their_node() {
    within(|| {
        let mut harness = Harness::new(&config(3), &one_level(4));
        let short = counter();
        let missing = Arc::clone(&short);
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
                par("parent", 4, |ctx, blocks| {
                    for _ in blocks {
                        for _ in 0..3 {
                            assert!(ctx.spawn_child(&CHILD, TaskPayload::default()).is_ok());
                        }
                    }
                }),
                excl("after", move |_, input| {
                    // The node after the parent sees every child of every step done.
                    let step = track(input).step;
                    if CHILDREN.load(Ordering::Acquire) != (step + 1) * 12 {
                        missing.fetch_add(1, Ordering::AcqRel);
                    }
                    ExclusiveOutcome::Continue
                }),
                step_end("end"),
            ],
        ));
        let back = harness.lot(slot, Band::Frame, VersionBase(0), steps(20));
        assert_eq!(back.outcome, RunOutcome::Done);
        assert_eq!(CHILDREN.load(Ordering::Acquire), 20 * 12);
        assert_eq!(short.load(Ordering::Acquire), 0);
    });
}

#[test]
fn milestone_ends_when_signalled() {
    within(|| {
        let mut harness = Harness::new(&config(2), &one_level(4));
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
                NodeSpec::new("loaded", TEST_MODULE, NodeKind::Milestone),
                excl("after", |_, _| ExclusiveOutcome::Finish),
            ],
        ));
        let ticket = launch(&mut harness.me, slot, Band::Frame);
        let started = Instant::now();
        while started.elapsed().as_millis() < 20 {
            assert!(harness.me.pump(NanoDuration(1_000)).is_ok());
        }
        assert!(
            harness.me.is_done(ticket).is_none(),
            "a milestone ended without its signal"
        );
        let milestone = milestone_of(&harness, slot, "loaded");
        assert!(harness.scheduler.signal_milestone(milestone).is_ok());
        assert_eq!(
            harness.me.wait(ticket),
            Ok(RunWait::Finished(RunOutcome::Done))
        );
    });
}

#[test]
fn a_run_armed_after_another_starts_at_its_end() {
    within(|| {
        let mut harness = Harness::new(&config(3), &one_level(4));
        let first_done = Arc::new(AtomicBool::new(false));
        let too_early = Arc::new(AtomicBool::new(false));
        let done = Arc::clone(&first_done);
        let first = harness.install(GraphSpec::new(
            "test",
            vec![
                par("slow", 2, |_, _| {
                    std::thread::sleep(core::time::Duration::from_millis(10))
                }),
                excl("first_end", move |_, _| {
                    done.store(true, Ordering::Release);
                    ExclusiveOutcome::Finish
                }),
            ],
        ));
        let seen = Arc::clone(&first_done);
        let early = Arc::clone(&too_early);
        let second = harness.install(GraphSpec::new(
            "test",
            vec![excl("second", move |_, _| {
                if !seen.load(Ordering::Acquire) {
                    early.store(true, Ordering::Release);
                }
                ExclusiveOutcome::Finish
            })],
        ));
        for _ in 0..20 {
            first_done.store(false, Ordering::Release);
            let ticket = launch(&mut harness.me, first, Band::Frame);
            let after = launch_after(&mut harness.me, second, ticket);
            assert_eq!(
                harness.me.wait(after),
                Ok(RunWait::Finished(RunOutcome::Done))
            );
            assert_eq!(harness.me.is_done(ticket), Some(RunOutcome::Done));
        }
        assert!(!too_early.load(Ordering::Acquire));
    });
}

/// The blocks of the test of the same results.
const SAME_BLOCKS: u32 = 192;

/// A value of block `block` whose sum depends on the order it is made in: magnitudes so far
/// apart that the small ones are lost or kept by the grouping.
fn value(block: u32) -> f64 {
    match block % 3 {
        0 => 1.0e16,
        1 => 1.0 + f64::from(block) * 0.25,
        _ => -1.0e16,
    }
}

/// Holds the participant a while, so that the batches spread.
fn busy() {
    let started = Instant::now();
    while started.elapsed().as_micros() < 20 {
        core::hint::spin_loop();
    }
}

/// The fingerprint of three steps of the graph of the same results (§3.18): an integer
/// reduction by `WorkerLocal`, a sum of floats by `BlockOutput`, and — `faulty` — a sum of
/// floats in a `WorkerLocal`, which the type cannot forbid and this test catches.
fn fingerprint(workers: u32, seed: Option<u64>, faulty: bool) -> u64 {
    within(move || {
        let mut config = config(workers);
        config.graph.shuffle_seed = seed;
        let mut harness = if workers == 0 {
            Harness::with_provider(&config, &one_level(1), Box::new(NoThreads))
        } else {
            Harness::new(
                &config,
                &one_level(t3dd_base::saturated_u16_of_u32(workers)),
            )
        };
        let integers = Arc::new(AtomicRefCell::new(WorkerLocal::new(
            &harness.scheduler,
            || 0_u64,
        )));
        let floats = Arc::new(AtomicRefCell::new(WorkerLocal::new(
            &harness.scheduler,
            || 0.0_f64,
        )));
        let output = Arc::new(BlockOutput::with_capacity(SAME_BLOCKS, || 0.0_f64));
        let print = counter();
        let (begin_output, write_output, read_output) = (
            Arc::clone(&output),
            Arc::clone(&output),
            Arc::clone(&output),
        );
        let (write_integers, read_integers) = (Arc::clone(&integers), Arc::clone(&integers));
        let (write_floats, read_floats) = (Arc::clone(&floats), Arc::clone(&floats));
        let printed = Arc::clone(&print);
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
                excl("begin", move |_, _| {
                    assert!(begin_output.begin(SAME_BLOCKS).is_ok());
                    ExclusiveOutcome::Continue
                }),
                par("integers", SAME_BLOCKS, move |ctx, blocks| {
                    let Ok(local) = write_integers.try_borrow() else {
                        panic!("the reduction is borrowed");
                    };
                    for block in blocks {
                        busy();
                        let _ =
                            local.with_mut(ctx, |sum| *sum += u64::from(block) * u64::from(block));
                    }
                }),
                par("floats", SAME_BLOCKS, move |ctx, blocks| {
                    let Ok(local) = write_floats.try_borrow() else {
                        panic!("the faulty sum is borrowed");
                    };
                    for block in blocks {
                        assert!(
                            write_output
                                .write(block, |case| *case = value(block))
                                .is_ok()
                        );
                        if faulty {
                            let _ = local.with_mut(ctx, |sum| *sum += value(block));
                        }
                    }
                }),
                excl("reduce", move |_, input| {
                    let mut print = printed.load(Ordering::Acquire).rotate_left(7);
                    let Ok(mut integers) = read_integers.try_borrow_mut() else {
                        panic!("the reduction is borrowed at the barrier");
                    };
                    let total: u64 = integers.iter_mut().map(core::mem::take).sum();
                    print ^= total;
                    let ordered: f64 = read_output
                        .read_in_order()
                        .filter_map(|case| case.value().copied())
                        .sum();
                    print ^= ordered.to_bits();
                    let Ok(mut floats) = read_floats.try_borrow_mut() else {
                        panic!("the faulty sum is borrowed at the barrier");
                    };
                    let mixed: f64 = floats.iter_mut().map(core::mem::take).sum();
                    print ^= mixed.to_bits().rotate_left(13);
                    printed.store(print, Ordering::Release);
                    let track = track(input);
                    track.step += 1;
                    if track.step < track.until {
                        ExclusiveOutcome::RepeatStep
                    } else {
                        ExclusiveOutcome::Finish
                    }
                }),
            ],
        ));
        let back: Back = harness.lot(slot, Band::Frame, VersionBase(0), steps(3));
        assert_eq!(back.outcome, RunOutcome::Done);
        print.load(Ordering::Acquire)
    })
}

#[test]
fn same_results_at_any_number_of_participants_and_any_seed() {
    let reference = fingerprint(0, None, false);
    for workers in [1, 2, 7, 63, 255] {
        assert_eq!(
            fingerprint(workers, None, false),
            reference,
            "{workers} workers"
        );
    }
    for seed in 1..=10 {
        assert_eq!(fingerprint(7, Some(seed), false), reference, "seed {seed}");
    }
    // The faulty example kept: a sum of floats in a `WorkerLocal` depends on who stole what.
    let alone = fingerprint(0, None, true);
    let differs = (1..=10).any(|seed| fingerprint(7, Some(seed), true) != alone);
    assert!(
        differs,
        "a sum of floats per participant never moved: the test caught nothing"
    );
}

/// The bodies of graphs dropped, and whether one was dropped on a frame worker.
static DROPPED: AtomicU64 = AtomicU64::new(0);
static DROPPED_ON_FRAME_WORKER: AtomicBool = AtomicBool::new(false);

/// Counts a drop in `dropped`, and marks `on_frame` when a worker of frame did it.
fn count_drop(dropped: &AtomicU64, on_frame: &AtomicBool) {
    if on_worker(WorkerRole::Frame) {
        on_frame.store(true, Ordering::Release);
    }
    dropped.fetch_add(1, Ordering::AcqRel);
}

/// A node of two blocks whose drop is counted, with the thread it happens on.
fn counted_on_frame() -> IdleBlocks {
    IdleBlocks::counted(2, || count_drop(&DROPPED, &DROPPED_ON_FRAME_WORKER))
}

#[test]
fn graph_reinstall_under_load() {
    within(|| {
        let mut harness = Harness::new(&config(3), &one_level(4));
        let spec = || {
            GraphSpec::new(
                "test",
                vec![
                    NodeSpec::new(
                        "counted",
                        TEST_MODULE,
                        NodeKind::Parallel(Box::new(counted_on_frame())),
                    ),
                    step_end("end"),
                ],
            )
        };
        let other = harness.install(GraphSpec::new(
            "test",
            vec![par("other", 8, |_, _| {}), step_end("end")],
        ));
        let replaced = harness.install(spec());
        const INSTALLS: u64 = 1_000;
        for _ in 0..INSTALLS {
            harness.reinstall(replaced, spec());
            let back = harness.lot(replaced, Band::Frame, VersionBase(0), steps(2));
            assert_eq!(back.outcome, RunOutcome::Done);
            let back = harness.lot(other, Band::Frame, VersionBase(0), steps(2));
            assert_eq!(back.outcome, RunOutcome::Done);
        }
        // Every body replaced is freed — by a task of service, once every cache is clean of
        // it — and never on a frame worker.
        let freed = pumped_until(&mut harness.me, TEST_WAIT_LIMIT, &mut |_| {
            DROPPED.load(Ordering::Acquire) >= INSTALLS
        });
        assert_eq!(freed, Ok(true), "replaced graphs were never freed");
        assert_eq!(DROPPED.load(Ordering::Acquire), INSTALLS);
        assert!(!DROPPED_ON_FRAME_WORKER.load(Ordering::Acquire));
    });
}

#[test]
fn bound_batch_never_lost_and_a_small_inbox_refused() {
    within(|| {
        let mut config = config(3);
        config.attached_inbox_slots = INBOX;
        let mut harness = Harness::new(&config, &one_level(4));
        let Some(me) = harness.me.id() else {
            panic!("the test thread runs tasks");
        };
        let (bound_runs, wrong_thread) = (counter(), counter());
        let (runs, wrong) = (Arc::clone(&bound_runs), Arc::clone(&wrong_thread));
        let mut bound = par("bound", 6, move |ctx, blocks| {
            if ctx.participant() != me.participant() {
                wrong.fetch_add(1, Ordering::AcqRel);
            }
            runs.fetch_add(u64::from(blocks.end - blocks.start), Ordering::AcqRel);
        });
        bound.affinity = Some(me);
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![par("free", 8, |_, _| {}), bound, step_end("end")],
        ));
        const LOTS: u64 = 2_000;
        let mut base = VersionBase(0);
        for _ in 0..LOTS {
            let back = harness.lot(slot, Band::Frame, base, steps(5));
            assert_eq!(back.outcome, RunOutcome::Done);
            base = back.report.version_base_end;
        }
        // One task per run of the node, never cut, never stolen, never lost.
        assert_eq!(bound_runs.load(Ordering::Acquire), LOTS * 5 * 6);
        assert_eq!(wrong_thread.load(Ordering::Acquire), 0);
        // Each place of inbox is kept: past its room, a graph that binds a node there is
        // refused.
        let room = u64::from(INBOX);
        let mut installed = 0_u64;
        loop {
            let mut again = par("bound_again", 1, |_, _| {});
            again.affinity = Some(me);
            let graph = t3dd_tasks::test_support::bound(
                &harness.scheduler,
                GraphSpec::new("test", vec![again]),
            );
            let other = reserved_slot(&harness.scheduler);
            match harness.scheduler.install_graph(other, graph) {
                Err(refused) => {
                    assert_eq!(refused.error, GraphError::InboxTooSmall);
                    // Refused at the exact place: the first graph keeps one place, each
                    // graph since one more, and the inbox fills then, not sooner.
                    assert_eq!(installed, room - 1, "refused before the room was full");
                    break;
                }
                Ok(()) => {
                    installed += 1;
                    assert!(installed < room, "installed past the room of the inbox");
                }
            }
        }
    });
}

/// The fewest places of the inbox of an attached thread its setting admits.
const INBOX: u32 = *t3dd_tasks::TaskSettings::ATTACHED_INBOX_SLOTS_RANGE.start();

#[test]
fn zero_worker_threads_run_a_graph_on_the_caller() {
    within(|| {
        let mut harness = Harness::with_provider(&config(0), &one_level(1), Box::new(NoThreads));
        let Some(me) = harness.me.id() else {
            panic!("the test thread runs tasks");
        };
        let elsewhere = counter();
        let (left, right) = (Arc::clone(&elsewhere), Arc::clone(&elsewhere));
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
                excl("frontier", move |ctx, _| {
                    if ctx.participant() != me.participant() {
                        left.fetch_add(1, Ordering::AcqRel);
                    }
                    ExclusiveOutcome::Continue
                }),
                par("systems", 32, move |ctx, _| {
                    if ctx.participant() != me.participant() {
                        right.fetch_add(1, Ordering::AcqRel);
                    }
                }),
                step_end("end"),
            ],
        ));
        let back = harness.lot(slot, Band::Frame, VersionBase(0), steps(10));
        assert_eq!(back.outcome, RunOutcome::Done);
        assert_eq!(elsewhere.load(Ordering::Acquire), 0);
    });
}

#[test]
fn many_successors_are_planned_by_ranges_others_steal() {
    within(|| {
        let mut config = config(7);
        config.graph.inline_plans_max = 8;
        let mut harness = Harness::new(&config, &one_level(8));
        let leaves = counter();
        let mut nodes = vec![excl("frontier", |_, _| ExclusiveOutcome::Continue)];
        for _ in 0..300 {
            let leaves = Arc::clone(&leaves);
            nodes.push(par("leaf", 1, move |_, _| {
                leaves.fetch_add(1, Ordering::AcqRel);
            }));
        }
        nodes.push(step_end("end"));
        let slot = harness.install(GraphSpec::new("test", nodes));
        let back = harness.lot(slot, Band::Frame, VersionBase(0), steps(10));
        assert_eq!(back.outcome, RunOutcome::Done);
        assert_eq!(leaves.load(Ordering::Acquire), 10 * 300);
    });
}

/// The steps a system that panics ran, and the borrow it held when it panicked.
struct Panics {
    at_step: u64,
    held: Arc<AtomicRefCell<u64>>,
    ran: Arc<AtomicU64>,
    step: Arc<AtomicU64>,
}

impl FrameTask for Panics {
    fn plan(&self, _: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: 8,
            rows: None,
        }
    }

    fn run(&self, _: &TaskContext<'_>, blocks: Range<u32>) -> Result<(), TaskFault> {
        let Ok(mut held) = self.held.try_borrow_mut() else {
            // Another batch holds it: a batch of the same node, at the same time.
            return Ok(());
        };
        *held += u64::from(blocks.end - blocks.start);
        if self.step.load(Ordering::Acquire) + 1 == self.at_step {
            panic!("a system fails at step {}", self.at_step);
        }
        self.ran
            .fetch_add(u64::from(blocks.end - blocks.start), Ordering::AcqRel);
        Ok(())
    }
}

#[test]
fn panicking_system_is_suspended_others_run() {
    within(|| {
        let mut harness = Harness::new(&config(3), &one_level(4));
        let step = counter();
        let held = Arc::new(AtomicRefCell::new(0_u64));
        let (first, failing, third) = (counter(), counter(), counter());
        let system = |name, ran: &Arc<AtomicU64>| {
            let ran = Arc::clone(ran);
            par(name, 8, move |_, blocks| {
                ran.fetch_add(u64::from(blocks.end - blocks.start), Ordering::AcqRel);
            })
        };
        let seen = Arc::clone(&step);
        let mut end = excl("end", move |_, input| {
            let track = track(input);
            track.step += 1;
            seen.store(track.step, Ordering::Release);
            if track.step < track.until {
                ExclusiveOutcome::RepeatStep
            } else {
                ExclusiveOutcome::Finish
            }
        });
        end.origin = NodeOrigin::Template;
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
                system("first", &first),
                NodeSpec::new(
                    "failing",
                    TEST_MODULE,
                    NodeKind::Parallel(Box::new(Panics {
                        at_step: 5,
                        held: Arc::clone(&held),
                        ran: Arc::clone(&failing),
                        step: Arc::clone(&step),
                    })),
                ),
                system("third", &third),
                end,
            ],
        ));
        let back = harness.lot(slot, Band::Frame, VersionBase(0), steps(100));
        assert_eq!(back.outcome, RunOutcome::Done);
        // The two others ran every step; the failing one ran the four steps before its panic,
        // never again; its borrow came back with the unwinding.
        assert_eq!(first.load(Ordering::Acquire), 100 * 8);
        assert_eq!(third.load(Ordering::Acquire), 100 * 8);
        assert!(failing.load(Ordering::Acquire) <= 4 * 8);
        assert!(held.try_borrow_mut().is_ok());
        let suspended = harness.scheduler.suspended_systems();
        assert_eq!(suspended.len(), 1, "listed once");
        assert_eq!(suspended[0].name, "failing");
        assert_eq!(suspended[0].step, 4);
        // Resumed, it runs again from the next step.
        assert!(
            harness
                .scheduler
                .resume_system(suspended[0].slot, suspended[0].node)
                .is_ok()
        );
        assert!(harness.scheduler.suspended_systems().is_empty());
    });
}

#[test]
fn panic_in_template_node_stops_in_order() {
    within(|| {
        let mut harness = Harness::new(&config(3), &one_level(4));
        let after = counter();
        let later = Arc::clone(&after);
        let mut frontier = excl("frontier", |_, input| {
            assert!(track(input).step != 2, "the frontier fails at step 3");
            ExclusiveOutcome::Continue
        });
        frontier.origin = NodeOrigin::Template;
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
                frontier,
                par("system", 4, move |_, _| {
                    later.fetch_add(1, Ordering::AcqRel);
                }),
                step_end("end"),
            ],
        ));
        let mut back = harness.lot(slot, Band::Frame, VersionBase(0), steps(10));
        // The run stops in order: failed with the node and the code, the input given back,
        // nothing after the panic played, no step armed again.
        assert_eq!(
            back.outcome,
            RunOutcome::Failed {
                node: "frontier",
                origin: NodeOrigin::Template,
                code: graph_codes::NODE_PANICKED
            }
        );
        assert_eq!(back_track(&mut back).step, 2);
        assert!(harness.scheduler.suspended_systems().is_empty());
        let runs_before = after.load(Ordering::Acquire);
        // The engine goes on: the owner decides; a lot that does not reach the fault plays.
        back_track(&mut back).until = 2;
        let mut track_back = back;
        back_track(&mut track_back).step = 0;
        let back = harness.lot(slot, Band::Frame, VersionBase(100), track_back.input);
        assert_eq!(back.outcome, RunOutcome::Done);
        assert!(after.load(Ordering::Acquire) > runs_before);
    });
}

#[test]
fn a_system_panic_under_stop_fails_the_run() {
    within(|| {
        let mut config = config(2);
        config.graph.panic_on_system = PanicPolicy::Stop;
        let mut harness = Harness::new(&config, &one_level(4));
        let step = counter();
        let seen = Arc::clone(&step);
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
                NodeSpec::new(
                    "failing",
                    TEST_MODULE,
                    NodeKind::Parallel(Box::new(Panics {
                        at_step: 2,
                        held: Arc::new(AtomicRefCell::new(0)),
                        ran: counter(),
                        step: Arc::clone(&step),
                    })),
                ),
                excl("end", move |_, input| {
                    let track = track(input);
                    track.step += 1;
                    seen.store(track.step, Ordering::Release);
                    if track.step < track.until {
                        ExclusiveOutcome::RepeatStep
                    } else {
                        ExclusiveOutcome::Finish
                    }
                }),
            ],
        ));
        let back = harness.lot(slot, Band::Frame, VersionBase(0), steps(10));
        assert_eq!(
            back.outcome,
            RunOutcome::Failed {
                node: "failing",
                origin: NodeOrigin::System,
                code: graph_codes::NODE_PANICKED
            }
        );
        assert!(harness.scheduler.suspended_systems().is_empty());
    });
}

/// Under `task.panic.on_system = stop`, a run fails at the node that panicked and says where the
/// node comes from — a system of a module, then a node of the template of the step — as its
/// waiter reads it, from the outcome the slot keeps.
#[test]
fn a_failed_run_says_the_origin_of_its_node() {
    within(|| {
        let mut config = config(2);
        config.graph.panic_on_system = PanicPolicy::Stop;
        let mut harness = Harness::new(&config, &one_level(4));
        for origin in [NodeOrigin::System, NodeOrigin::Template] {
            let mut failing = NodeSpec::new(
                "failing",
                TEST_MODULE,
                NodeKind::Parallel(Box::new(Panics {
                    at_step: 1,
                    held: Arc::new(AtomicRefCell::new(0)),
                    ran: counter(),
                    step: counter(),
                })),
            );
            failing.origin = origin;
            let slot = harness.install(GraphSpec::new("test", vec![failing, step_end("end")]));
            let ticket = match harness.me.run_graph_owned(
                slot,
                Band::Frame,
                VersionBase(0),
                steps(1),
                harness.port,
            ) {
                Ok(ticket) => ticket,
                Err(refused) => panic!("the run was refused: {}", refused.error),
            };
            // The test thread may block: its wait returns once the run ended.
            assert_eq!(
                harness.me.wait(ticket),
                Ok(RunWait::Finished(RunOutcome::Failed {
                    node: "failing",
                    origin,
                    code: graph_codes::NODE_PANICKED
                }))
            );
        }
    });
}

/// A parallel node of `blocks` blocks, each of one row, running `run`: a cost per row it
/// learns, so that the engine may judge a wake not worth it.
fn rows(
    name: &'static str,
    blocks: u32,
    run: impl Fn(&TaskContext<'_>, Range<u32>) + Send + Sync + 'static,
) -> NodeSpec {
    NodeSpec::new(
        name,
        TEST_MODULE,
        NodeKind::Parallel(Box::new(Par {
            plan: Box::new(move |_| WorkPlan {
                blocks,
                rows: Some(blocks),
            }),
            run: Box::new(run),
        })),
    )
}

/// The grandchildren ended, across the test of their counting.
static GRANDCHILDREN: AtomicU64 = AtomicU64::new(0);

fn slow_grandchild(_: &TaskContext<'_>, _: TaskPayload) {
    std::thread::sleep(Duration::from_millis(3));
    GRANDCHILDREN.fetch_add(1, Ordering::AcqRel);
}

static SLOW_GRANDCHILD: TaskKind = TaskKind {
    name: "test.slow_grandchild",
    run: slow_grandchild,
};

fn spawning_child(ctx: &TaskContext<'_>, _: TaskPayload) {
    assert!(
        ctx.spawn_child(&SLOW_GRANDCHILD, TaskPayload::default())
            .is_ok()
    );
}

static SPAWNING_CHILD: TaskKind = TaskKind {
    name: "test.spawning_child",
    run: spawning_child,
};

#[test]
fn a_grandchild_counts_in_its_node() {
    within(|| {
        let mut harness = Harness::new(&config(3), &one_level(4));
        let short = counter();
        let missing = Arc::clone(&short);
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
                par("parent", 2, |ctx, blocks| {
                    for _ in blocks {
                        assert!(
                            ctx.spawn_child(&SPAWNING_CHILD, TaskPayload::default())
                                .is_ok()
                        );
                    }
                }),
                excl("after", move |_, input| {
                    // The node after the parent sees every grandchild of every step ended.
                    let step = track(input).step;
                    if GRANDCHILDREN.load(Ordering::Acquire) != (step + 1) * 2 {
                        missing.fetch_add(1, Ordering::AcqRel);
                    }
                    ExclusiveOutcome::Continue
                }),
                step_end("end"),
            ],
        ));
        let back = harness.lot(slot, Band::Frame, VersionBase(0), steps(10));
        assert_eq!(back.outcome, RunOutcome::Done);
        assert_eq!(short.load(Ordering::Acquire), 0);
        assert_eq!(GRANDCHILDREN.load(Ordering::Acquire), 20);
    });
}

/// The child of the test of cancellation saw its run fail; the node that fails was told the
/// child is posted.
static CANCEL_SEEN: AtomicBool = AtomicBool::new(false);
static CHILD_POSTED: AtomicBool = AtomicBool::new(false);

fn waits_for_cancel(ctx: &TaskContext<'_>, _: TaskPayload) {
    // Half the bound of the wait of the test around it: a cancellation never seen lets the worker
    // go first, and the message read is the test's own.
    if t3dd_base::test_support::until_within(TEST_INNER_WAIT_LIMIT, Duration::ZERO, &mut || {
        ctx.is_cancelled()
    }) {
        CANCEL_SEEN.store(true, Ordering::Release);
    }
}

static WAITS_FOR_CANCEL: TaskKind = TaskKind {
    name: "test.waits_for_cancel",
    run: waits_for_cancel,
};

/// A parallel node of one block that fails once a child elsewhere is posted.
struct FailsAfterPost;

impl FrameTask for FailsAfterPost {
    fn plan(&self, _: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: 1,
            rows: None,
        }
    }

    fn run(&self, _: &TaskContext<'_>, _: Range<u32>) -> Result<(), TaskFault> {
        let _ = comes(&CHILD_POSTED);
        Err(TaskFault {
            code: graph_codes::INPUT_BUSY,
        })
    }
}

#[test]
fn a_child_sees_its_run_fail() {
    within(|| {
        let mut harness = Harness::new(&config(3), &one_level(4));
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
                par("parent", 1, |ctx, _| {
                    assert!(
                        ctx.spawn_child(&WAITS_FOR_CANCEL, TaskPayload::default())
                            .is_ok()
                    );
                    CHILD_POSTED.store(true, Ordering::Release);
                }),
                NodeSpec::new(
                    "fails",
                    TEST_MODULE,
                    NodeKind::Parallel(Box::new(FailsAfterPost)),
                ),
                step_end("end"),
            ],
        ));
        let back = harness.lot(slot, Band::Frame, VersionBase(0), steps(1));
        assert_eq!(
            back.outcome,
            RunOutcome::Failed {
                node: "fails",
                origin: NodeOrigin::System,
                code: graph_codes::INPUT_BUSY
            }
        );
        assert!(
            CANCEL_SEEN.load(Ordering::Acquire),
            "the child never saw its run fail"
        );
    });
}

#[test]
fn an_attached_poster_always_wakes() {
    within(|| {
        let mut config = config(1);
        config.graph.node_timing = true;
        let mut harness = Harness::new(&config, &one_level(2));
        let ran = counter();
        let blocks_ran = Arc::clone(&ran);
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
                excl("gate", |_, _| {
                    std::thread::sleep(Duration::from_millis(30));
                    ExclusiveOutcome::Continue
                }),
                rows("many", 256, move |_, blocks| {
                    blocks_ran.fetch_add(u64::from(blocks.end - blocks.start), Ordering::AcqRel);
                }),
            ],
        ));
        // Lots that teach the cost of a row: blocks too cheap to be worth a wake.
        for _ in 0..4 {
            let back = harness.lot(slot, Band::Frame, VersionBase(0), steps(1));
            assert_eq!(back.outcome, RunOutcome::Done);
        }
        let ticket = launch(&mut harness.me, slot, Band::Frame);
        // It runs the start, the gate and a first batch, then leaves its pump for good: what
        // it posted to its own queue meanwhile was told to a worker.
        assert!(harness.me.pump(NanoDuration(1)).is_ok());
        assert_eq!(
            ended(&harness.me, ticket),
            Some(RunOutcome::Done),
            "a run left in the queue of an attached thread that left its pump"
        );
        assert_eq!(ran.load(Ordering::Acquire), 5 * 256);
    });
}

/// A plan that panics.
struct PlanPanics;

impl FrameTask for PlanPanics {
    fn plan(&self, _: &PlanInput) -> WorkPlan {
        panic!("a plan fails");
    }

    fn run(&self, _: &TaskContext<'_>, _: Range<u32>) -> Result<(), TaskFault> {
        Ok(())
    }
}

#[test]
fn a_panicking_plan_is_a_panic_of_its_node() {
    within(|| {
        let mut harness = Harness::with_provider(&config(0), &one_level(1), Box::new(NoThreads));
        let mut planless = NodeSpec::new(
            "planless",
            TEST_MODULE,
            NodeKind::Parallel(Box::new(PlanPanics)),
        );
        planless.origin = NodeOrigin::Template;
        let slot = harness.install(GraphSpec::new("test", vec![planless, step_end("end")]));
        let mut back = harness.lot(slot, Band::Frame, VersionBase(0), steps(3));
        assert_eq!(
            back.outcome,
            RunOutcome::Failed {
                node: "planless",
                origin: NodeOrigin::Template,
                code: graph_codes::NODE_PANICKED
            }
        );
        // The input came back; the thread that ran the plan lives on.
        assert_eq!(back_track(&mut back).step, 0);
        let other = harness.install(GraphSpec::new("test", vec![step_end("end")]));
        let back = harness.lot(other, Band::Frame, VersionBase(0), steps(2));
        assert_eq!(back.outcome, RunOutcome::Done);
    });
}

fn panicking_child(_: &TaskContext<'_>, _: TaskPayload) {
    panic!("a child fails");
}

static PANICKING_CHILD: TaskKind = TaskKind {
    name: "test.panicking_child",
    run: panicking_child,
};

#[test]
fn a_panicking_child_is_a_panic_of_its_node() {
    within(|| {
        let mut harness = Harness::with_provider(&config(0), &one_level(1), Box::new(NoThreads));
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
                par("parent", 2, |ctx, _| {
                    assert!(
                        ctx.spawn_child(&PANICKING_CHILD, TaskPayload::default())
                            .is_ok()
                    );
                }),
                step_end("end"),
            ],
        ));
        // A system: suspended, the run goes on to its end.
        let mut back = harness.lot(slot, Band::Frame, VersionBase(0), steps(3));
        assert_eq!(back.outcome, RunOutcome::Done);
        assert_eq!(back_track(&mut back).step, 3);
        let suspended = harness.scheduler.suspended_systems();
        assert_eq!(suspended.len(), 1);
        assert_eq!(suspended[0].name, "parent");
    });
}

/// Attaches a thread of its own that runs nothing, hands its place over, and leaves when
/// told: what a test of a node bound to a thread that leaves needs.
fn attach_elsewhere<'scope>(
    scheduler: &'scope t3dd_tasks::Scheduler,
    scope: &'scope std::thread::Scope<'scope, '_>,
) -> (
    t3dd_tasks::AttachedId,
    std::sync::mpsc::Sender<()>,
    std::sync::mpsc::Receiver<()>,
) {
    let (place_sender, place) = std::sync::mpsc::channel();
    let (leave, told) = std::sync::mpsc::channel::<()>();
    let (gone_sender, gone) = std::sync::mpsc::channel();
    scope.spawn(move || {
        let other = match scheduler
            .attach_current_thread(AttachedRole::Participant("bound"), CoreOccupancy::Sleeping)
        {
            Ok(other) => other,
            Err(error) => panic!("not attached: {error}"),
        };
        let _ = place_sender.send(other.id());
        let _ = told.recv();
        drop(other);
        let _ = gone_sender.send(());
    });
    match place.recv() {
        Ok(Some(id)) => (id, leave, gone),
        _ => panic!("the other thread runs no task"),
    }
}

#[test]
fn a_thread_gone_between_runs_fails_its_bound_node() {
    within(|| {
        let mut harness = Harness::new(&config(2), &one_level(4));
        let scheduler = &harness.scheduler;
        let me = &mut harness.me;
        std::thread::scope(|scope| {
            let (id, leave, gone) = attach_elsewhere(scheduler, scope);
            let mut bound = par("bound", 1, |_, _| {});
            bound.affinity = Some(id);
            let slot = reserved_slot(scheduler);
            installed(
                scheduler,
                slot,
                GraphSpec::new(
                    "test",
                    vec![bound, excl("end", |_, _| ExclusiveOutcome::Finish)],
                ),
            );
            // The thread leaves between two runs, the graph still installed.
            let _ = leave.send(());
            let _ = gone.recv();
            let ticket = launch(me, slot, Band::Frame);
            assert_eq!(
                me.wait(ticket),
                Ok(RunWait::Finished(RunOutcome::Failed {
                    node: "bound",
                    origin: NodeOrigin::System,
                    code: graph_codes::BOUND_THREAD_GONE
                }))
            );
        });
    });
}

/// A node bound to a thread that left between two runs, its place taken since by another
/// attached thread that pumps: the node never goes to that thread, it fails as gone.
#[test]
fn a_node_bound_to_a_thread_gone_never_goes_to_the_next_thread_of_its_place() {
    within(|| {
        let mut harness = Harness::new(&config(2), &one_level(4));
        let scheduler = &harness.scheduler;
        let me = &mut harness.me;
        std::thread::scope(|scope| {
            let (id, leave, gone) = attach_elsewhere(scheduler, scope);
            let ran = counter();
            let runs = Arc::clone(&ran);
            let mut bound = par("bound", 1, move |_, _| {
                runs.fetch_add(1, Ordering::AcqRel);
            });
            bound.affinity = Some(id);
            let slot = reserved_slot(scheduler);
            installed(
                scheduler,
                slot,
                GraphSpec::new(
                    "test",
                    vec![bound, excl("end", |_, _| ExclusiveOutcome::Finish)],
                ),
            );
            let _ = leave.send(());
            let _ = gone.recv();
            // Another thread takes the place, and pumps until told to leave.
            let (place_sender, place) = std::sync::mpsc::channel();
            let stop = Arc::new(AtomicBool::new(false));
            let stopped = Arc::clone(&stop);
            scope.spawn(move || {
                let mut next = match scheduler.attach_current_thread(
                    AttachedRole::Participant("next"),
                    CoreOccupancy::Sleeping,
                ) {
                    Ok(next) => next,
                    Err(error) => panic!("not attached: {error}"),
                };
                let _ = place_sender.send(next.id());
                while !stopped.load(Ordering::Acquire) {
                    let _ = next.pump(NanoDuration(100_000));
                }
            });
            let Ok(Some(next)) = place.recv() else {
                panic!("the next thread runs no task");
            };
            assert_eq!(next.participant(), id.participant(), "another place taken");
            assert_ne!(next, id);
            let ticket = launch(me, slot, Band::Frame);
            let outcome = me.wait(ticket);
            stop.store(true, Ordering::Release);
            assert_eq!(
                outcome,
                Ok(RunWait::Finished(RunOutcome::Failed {
                    node: "bound",
                    origin: NodeOrigin::System,
                    code: graph_codes::BOUND_THREAD_GONE
                }))
            );
            assert_eq!(
                ran.load(Ordering::Acquire),
                0,
                "the next thread ran the node"
            );
        });
    });
}

#[test]
fn a_thread_gone_with_its_bound_node_in_its_inbox_fails_it() {
    within(|| {
        let mut harness = Harness::new(&config(2), &one_level(4));
        let scheduler = &harness.scheduler;
        let me = &mut harness.me;
        std::thread::scope(|scope| {
            let (id, leave, gone) = attach_elsewhere(scheduler, scope);
            let posted = Arc::new(AtomicBool::new(false));
            let before_bound = Arc::clone(&posted);
            let mut bound = par("bound", 1, |_, _| {});
            bound.affinity = Some(id);
            bound.order = vec![OrderConstraint::After(0)];
            let slot = reserved_slot(scheduler);
            installed(
                scheduler,
                slot,
                GraphSpec::new(
                    "test",
                    vec![
                        par("before", 1, move |_, _| {
                            before_bound.store(true, Ordering::Release);
                        }),
                        bound,
                        excl("end", |_, _| ExclusiveOutcome::Finish),
                    ],
                ),
            );
            let ticket = launch(me, slot, Band::Frame);
            // The node bound waits in the inbox of a thread that never pumps; it leaves.
            assert!(comes(&posted));
            assert!(
                until(|| scheduler.status().inbox_waiting > 0),
                "the node bound never came to the inbox of its thread"
            );
            let _ = leave.send(());
            let _ = gone.recv();
            assert_eq!(
                me.wait(ticket),
                Ok(RunWait::Finished(RunOutcome::Failed {
                    node: "bound",
                    origin: NodeOrigin::System,
                    code: graph_codes::BOUND_THREAD_GONE
                }))
            );
        });
    });
}

/// The bodies of the graph a participant ran without ever pumping, dropped.
static DROPPED_UNPUMPED: AtomicU64 = AtomicU64::new(0);

/// A node of one block whose drop is counted.
fn counted_unpumped() -> IdleBlocks {
    IdleBlocks::counted(1, || {
        DROPPED_UNPUMPED.fetch_add(1, Ordering::AcqRel);
    })
}

#[test]
fn a_participant_that_only_launches_lets_replaced_graphs_go() {
    within(|| {
        let mut harness = Harness::new(&config(2), &one_level(4));
        let Some(me) = harness.me.id() else {
            panic!("the test thread runs tasks");
        };
        let spec = move || {
            let mut counted = NodeSpec::new(
                "counted",
                TEST_MODULE,
                NodeKind::Parallel(Box::new(counted_unpumped())),
            );
            // Bound to the test thread: its cache holds the body.
            counted.affinity = Some(me);
            GraphSpec::new("test", vec![counted, step_end("end")])
        };
        let replaced = harness.install(spec());
        let back = harness.lot(replaced, Band::Frame, VersionBase(0), steps(1));
        assert_eq!(back.outcome, RunOutcome::Done);
        let other = harness.install(GraphSpec::new(
            "test",
            vec![
                par("other", 4, |_, _| {}),
                excl("end", |_, _| ExclusiveOutcome::Finish),
            ],
        ));
        harness.reinstall(replaced, spec());
        // From here it only launches runs: never a pump, never a wait.
        // A launch between two looks, kept in the fact waited for.
        let dropped =
            t3dd_base::test_support::until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
                let dropped = DROPPED_UNPUMPED.load(Ordering::Acquire) > 0;
                if !dropped {
                    let ticket = launch(&mut harness.me, other, Band::Frame);
                    assert_eq!(ended(&harness.me, ticket), Some(RunOutcome::Done));
                }
                dropped
            });
        assert!(
            dropped,
            "a graph replaced was held by a participant that only launches"
        );
    });
}

#[test]
fn starts_posted_from_outside_wake_by_their_graph() {
    within(|| {
        // Past 64 participants, so that a wake spreads over several words of sleepers.
        // The worker of service never takes the work of a frame: only a worker of frame woken
        // by the start runs it.
        let mut config = config(200);
        config.service_helps_frame = t3dd_tasks::Choice::Off;
        let harness = Harness::new(&config, &one_level(201));
        let woken: Vec<Arc<AtomicU64>> =
            (0..3).map(|_| Arc::new(AtomicU64::new(u64::MAX))).collect();
        // Graphs in slots 0, 64 and 128: the slots between stay reserved, empty.
        let reserved: Vec<t3dd_tasks::GraphSlot> = (0..129)
            .map(|_| reserved_slot(&harness.scheduler))
            .collect();
        let slots: Vec<t3dd_tasks::GraphSlot> = woken
            .iter()
            .zip([0, 64, 128])
            .map(|(seen, at)| {
                let seen = Arc::clone(seen);
                let slot = reserved[at];
                harness.reinstall(
                    slot,
                    GraphSpec::new(
                        "test",
                        vec![excl("first", move |ctx, _| {
                            seen.store(ctx.participant().0 as u64, Ordering::Release);
                            ExclusiveOutcome::Finish
                        })],
                    ),
                );
                slot
            })
            .collect();
        // A thread that posts from outside: the main thread of a host.
        std::thread::scope(|scope| {
            scope.spawn(|| {
                let mut main = match harness
                    .scheduler
                    .attach_current_thread(AttachedRole::Main, CoreOccupancy::Sleeping)
                {
                    Ok(main) => main,
                    Err(error) => panic!("not attached: {error}"),
                };
                for &slot in &slots {
                    // Every worker asleep before each start.
                    assert!(
                        until(|| asleep_but(&harness.scheduler, 0)),
                        "the workers never fell asleep"
                    );
                    let ticket = launch(&mut main, slot, Band::Frame);
                    assert!(ended(&main, ticket).is_some());
                }
            });
        });
        let mut first: Vec<u64> = woken
            .iter()
            .map(|seen| seen.load(Ordering::Acquire))
            .collect();
        first.sort_unstable();
        first.dedup();
        assert!(
            first.len() > 1,
            "every start from outside woke the same worker first: {first:?}"
        );
    });
}

/// The slow children of the final node ended, across the test of the step that waits for them.
static STEP_CHILDREN: AtomicU64 = AtomicU64::new(0);

fn slow_step_child(_: &TaskContext<'_>, _: TaskPayload) {
    std::thread::sleep(Duration::from_millis(5));
    STEP_CHILDREN.fetch_add(1, Ordering::AcqRel);
}

static SLOW_STEP_CHILD: TaskKind = TaskKind {
    name: "test.slow_step_child",
    run: slow_step_child,
};

#[test]
fn a_step_repeated_waits_for_the_children_of_its_final_node() {
    within(|| {
        let mut harness = Harness::new(&config(3), &one_level(4));
        let ended_steps = counter();
        let early = counter();
        let (seen, early_seen) = (Arc::clone(&ended_steps), Arc::clone(&early));
        let counted = Arc::clone(&ended_steps);
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
                par("first", 1, move |_, _| {
                    // The step starts once every child of the step before ended.
                    if STEP_CHILDREN.load(Ordering::Acquire) != seen.load(Ordering::Acquire) {
                        early_seen.fetch_add(1, Ordering::AcqRel);
                    }
                }),
                excl("end", move |ctx, input| {
                    assert!(
                        ctx.spawn_child(&SLOW_STEP_CHILD, TaskPayload::default())
                            .is_ok()
                    );
                    let track = track(input);
                    track.step += 1;
                    counted.store(track.step, Ordering::Release);
                    if track.step < track.until {
                        ExclusiveOutcome::RepeatStep
                    } else {
                        ExclusiveOutcome::Finish
                    }
                }),
            ],
        ));
        let back = harness.lot(slot, Band::Frame, VersionBase(0), steps(10));
        assert_eq!(back.outcome, RunOutcome::Done);
        assert_eq!(early.load(Ordering::Acquire), 0);
        // The run ended after the last child too.
        assert_eq!(STEP_CHILDREN.load(Ordering::Acquire), 10);
    });
}

/// The slow child of a node that ends its run early, ended.
static END_CHILD: AtomicU64 = AtomicU64::new(0);

fn slow_end_child(_: &TaskContext<'_>, _: TaskPayload) {
    std::thread::sleep(Duration::from_millis(20));
    END_CHILD.fetch_add(1, Ordering::AcqRel);
}

static SLOW_END_CHILD: TaskKind = TaskKind {
    name: "test.slow_end_child",
    run: slow_end_child,
};

#[test]
fn a_run_ended_early_waits_for_the_children_of_its_node() {
    within(|| {
        let mut harness = Harness::new(&config(3), &one_level(4));
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![excl("ends", |ctx, _| {
                assert!(
                    ctx.spawn_child(&SLOW_END_CHILD, TaskPayload::default())
                        .is_ok()
                );
                ExclusiveOutcome::EndRun
            })],
        ));
        let back = harness.lot(slot, Band::Frame, VersionBase(0), steps(1));
        assert_eq!(
            back.outcome,
            RunOutcome::Ended {
                node: "ends",
                steps_completed: 0
            }
        );
        assert_eq!(
            END_CHILD.load(Ordering::Acquire),
            1,
            "the run ended before the child of its node"
        );
    });
}

/// The rank of the milestone of a graph installed in `slot`.
fn milestone_of(harness: &Harness, slot: t3dd_tasks::GraphSlot, name: &str) -> MilestoneRef {
    let rank = match harness.scheduler.graph_nodes(slot) {
        Ok(nodes) => nodes
            .iter()
            .find(|node| node.name == name)
            .map(|node| node.rank),
        Err(error) => panic!("{error}"),
    };
    let Some(node) = rank else {
        panic!("no milestone");
    };
    MilestoneRef { slot, node }
}

#[test]
fn a_milestone_takes_one_signal_per_step() {
    within(|| {
        let mut harness = Harness::new(&config(2), &one_level(4));
        let before_done = Arc::new(AtomicBool::new(false));
        let too_early = Arc::new(AtomicBool::new(false));
        let (done, seen, early) = (
            Arc::clone(&before_done),
            Arc::clone(&before_done),
            Arc::clone(&too_early),
        );
        let mut loaded = NodeSpec::new("loaded", TEST_MODULE, NodeKind::Milestone);
        loaded.order = vec![OrderConstraint::After(0)];
        let mut after = excl("after", move |_, _| {
            if !seen.load(Ordering::Acquire) {
                early.store(true, Ordering::Release);
            }
            ExclusiveOutcome::Finish
        });
        after.order = vec![OrderConstraint::After(1)];
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
                par("before", 1, move |_, _| {
                    std::thread::sleep(Duration::from_millis(30));
                    done.store(true, Ordering::Release);
                }),
                loaded,
                after,
            ],
        ));
        let milestone = milestone_of(&harness, slot, "loaded");
        // Out of a run: refused.
        assert_eq!(
            harness.scheduler.signal_milestone(milestone),
            Err(GraphError::MilestoneRefused)
        );
        let ticket = launch(&mut harness.me, slot, Band::Frame);
        // Two signals in one step: the second refused; the milestone still waits for the node
        // before it.
        assert_eq!(harness.scheduler.signal_milestone(milestone), Ok(()));
        assert_eq!(
            harness.scheduler.signal_milestone(milestone),
            Err(GraphError::MilestoneRefused)
        );
        assert_eq!(
            harness.me.wait(ticket),
            Ok(RunWait::Finished(RunOutcome::Done))
        );
        assert!(!too_early.load(Ordering::Acquire));
        // The run ended: refused again.
        assert_eq!(
            harness.scheduler.signal_milestone(milestone),
            Err(GraphError::MilestoneRefused)
        );
    });
}

#[test]
fn overruns_are_counted_per_run() {
    within(|| {
        let mut config = config(2);
        config.graph.node_timing = true;
        // The budget of a batch is a fraction of the period of the image: without one, no batch
        // overruns
        // (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/006-ordonnanceur-suivre-le-materiel-en-marche-de.md`
        // §3.20). The period the conductor gives at 120 Hz.
        config.initial_frame_period = Some(image_period::IMAGE_PERIOD);
        let mut harness = Harness::new(&config, &one_level(4));
        // `SLOW` nodes of one batch each, slow in the first run only. A loaded machine may make
        // a fast batch overrun too: the second run counts fewer than `SLOW`, never `SLOW` again.
        const SLOW: u32 = 4;
        let mut nodes: Vec<NodeSpec> = (0..SLOW)
            .map(|_| {
                let slow = AtomicBool::new(true);
                par("once_slow", 1, move |_, _| {
                    if slow.swap(false, Ordering::AcqRel) {
                        // Far past the budget of a batch, a fraction of the image.
                        std::thread::sleep(Duration::from_millis(100));
                    }
                })
            })
            .collect();
        nodes.push(step_end("end"));
        let slot = harness.install(GraphSpec::new("test", nodes));
        let back = harness.lot(slot, Band::Frame, VersionBase(0), steps(1));
        assert!(back.report.overruns >= SLOW, "{}", back.report.overruns);
        let back = harness.lot(slot, Band::Frame, VersionBase(0), steps(1));
        assert!(
            back.report.overruns < SLOW,
            "an overrun of a run before counted again: {}",
            back.report.overruns
        );
    });
}

#[test]
fn the_largest_graph_compiles_and_runs() {
    within(|| {
        let mut harness = Harness::new(&config(3), &one_level(4));
        let most = t3dd_tasks::MOST_NODES as usize;
        let ran = counter();
        let nodes = |count: usize| -> Vec<NodeSpec> {
            (0..count)
                .map(|_| {
                    let ran = Arc::clone(&ran);
                    par("leaf", 1, move |_, _| {
                        ran.fetch_add(1, Ordering::Relaxed);
                    })
                })
                .collect()
        };
        assert!(matches!(
            harness
                .scheduler
                .compile_graph(GraphSpec::new("test", nodes(most + 1))),
            Err(GraphError::TooLarge)
        ));
        let slot = harness.install(GraphSpec::new("test", nodes(most)));
        let back = harness.lot(slot, Band::Frame, VersionBase(0), steps(1));
        assert_eq!(back.outcome, RunOutcome::Done);
        assert_eq!(ran.load(Ordering::Acquire), most as u64);
    });
}

#[test]
fn a_cycle_is_named_by_one_of_its_nodes() {
    within(|| {
        let harness = Harness::new(&config(1), &one_level(2));
        // C, declared first, comes after B; A and B wait for each other.
        let mut c = par("c", 1, |_, _| {});
        c.order = vec![OrderConstraint::After(2)];
        let mut a = par("a", 1, |_, _| {});
        a.order = vec![OrderConstraint::After(2)];
        let mut b = par("b", 1, |_, _| {});
        b.order = vec![OrderConstraint::After(1)];
        match harness
            .scheduler
            .compile_graph(GraphSpec::new("test", vec![c, a, b]))
        {
            Err(GraphError::Cycle { node }) => {
                assert!(node == "a" || node == "b", "the cycle named by `{node}`");
            }
            Err(error) => panic!("{error}"),
            Ok(_) => panic!("a cycle compiled"),
        }
    });
}

/// A port of end that panics.
struct PanicPort;

impl t3dd_tasks::CompletionPort for PanicPort {
    fn finish(&self, _: Box<dyn t3dd_tasks::RunInput>, _: &t3dd_tasks::RunReport, _: RunOutcome) {
        panic!("a port fails");
    }
}

#[test]
fn a_panicking_port_leaves_the_engine_running() {
    within(|| {
        let mut harness = Harness::with_provider(&config(0), &one_level(1), Box::new(NoThreads));
        let panics = match harness.scheduler.register_port(Arc::new(PanicPort)) {
            Ok(port) => port,
            Err(error) => panic!("{error}"),
        };
        let slot = harness.install(GraphSpec::new("test", vec![step_end("end")]));
        let ticket =
            match harness
                .me
                .run_graph_owned(slot, Band::Frame, VersionBase(0), steps(2), panics)
            {
                Ok(ticket) => ticket,
                Err(refused) => panic!("{}", refused.error),
            };
        assert_eq!(
            harness.me.wait(ticket),
            Ok(RunWait::Finished(RunOutcome::Done))
        );
        // The thread that ended the run lives on: the next lot plays.
        let back = harness.lot(slot, Band::Frame, VersionBase(0), steps(2));
        assert_eq!(back.outcome, RunOutcome::Done);
    });
}

/// An input whose mark of step panics.
struct Brittle;

impl t3dd_tasks::RunInput for Brittle {
    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn step_mark(&self) -> u64 {
        panic!("a mark of step fails");
    }
}

#[test]
fn a_panicking_step_mark_gives_the_input_back() {
    within(|| {
        let mut harness = Harness::with_provider(&config(0), &one_level(1), Box::new(NoThreads));
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
                NodeSpec::new(
                    "failing",
                    TEST_MODULE,
                    NodeKind::Parallel(Box::new(AlwaysPanics)),
                ),
                excl("end", |_, _| ExclusiveOutcome::Finish),
            ],
        ));
        let mut back = harness.lot(slot, Band::Frame, VersionBase(0), Box::new(Brittle));
        assert_eq!(back.outcome, RunOutcome::Done);
        assert!(back.input.as_any_mut().downcast_mut::<Brittle>().is_some());
        let suspended = harness.scheduler.suspended_systems();
        assert_eq!(suspended.len(), 1);
        assert_eq!(suspended[0].step, 0);
    });
}

#[test]
fn a_panicking_binding_gives_the_graph_back() {
    within(|| {
        let harness = Harness::new(&config(1), &one_level(2));
        let compiled = compiled(
            &harness.scheduler,
            GraphSpec::new(
                "test",
                vec![NodeSpec::new(
                    "binds",
                    TEST_MODULE,
                    NodeKind::Parallel(Box::new(BindPanics)),
                )],
            ),
        );
        match compiled.bind(&mut ()) {
            Err(refused) => {
                assert_eq!(refused.node, "binds");
                assert_eq!(refused.error.code, graph_codes::BIND_FAILED);
            }
            Ok(_) => panic!("a binding that panicked was accepted"),
        }
        // Written to the journal with its message.
        assert!(
            in_journal("the binding of the node `binds` panicked: a binding fails"),
            "the panic of a binding is not in the journal"
        );
    });
}

/// A graph of one node whose drop runs `on_drop`.
fn falls(on_drop: fn()) -> GraphSpec {
    GraphSpec::new(
        "test",
        vec![NodeSpec::new(
            "falls",
            TEST_MODULE,
            NodeKind::Parallel(Box::new(IdleBlocks::counted(1, on_drop))),
        )],
    )
}

/// A destructor of the application that panics.
fn falls_badly() {
    panic!("a destructor fails");
}

/// A scheduler without workers, whose stop may wait.
fn without_workers() -> t3dd_tasks::Scheduler {
    start_without_workers(&one_level(1), Box::new(t3dd_tasks::NativeThreads))
        .unwrap_or_else(|error| panic!("{error}"))
}

/// The thread of the test, attached to `scheduler` as a participant.
fn attached_participant(scheduler: &t3dd_tasks::Scheduler) -> t3dd_tasks::AttachedThread {
    scheduler
        .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
        .unwrap_or_else(|error| panic!("{error}"))
}

/// One call of `me`'s pump, which plays every task: whether a panic came out of it.
fn pump_panics(me: &mut t3dd_tasks::AttachedThread) -> bool {
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _ = me.pump(NanoDuration(u64::MAX));
    }))
    .is_err()
}

/// R1: a graph replaced whose destructor panics in the task of retirement: the worker of service
/// is taken up, the panic one of the application, counted, and a graph replaced after is freed.
/// Fault posed: the thread not marked — a panic of the engine, and the worker leaves.
#[test]
fn a_retired_graph_that_panics_leaves_its_worker_and_the_next_is_freed() {
    static FREED: AtomicU64 = AtomicU64::new(0);
    within(|| {
        let scheduler = t3dd_tasks::Scheduler::start(&config(0), &one_level(4))
            .unwrap_or_else(|error| panic!("{error}"));
        let slot = reserved_slot(&scheduler);
        installed(&scheduler, slot, falls(falls_badly));
        installed(
            &scheduler,
            slot,
            falls(|| {
                FREED.fetch_add(1, Ordering::AcqRel);
            }),
        );
        let caught = || {
            let status = scheduler.status();
            (
                status.worker_panics_application,
                status.worker_panics_engine,
            )
        };
        assert!(until(|| caught() != (0, 0)), "no worker caught the panic");
        assert_eq!(caught(), (1, 0), "not taken as one of the application");
        assert!(until(|| scheduler.status().graph_retire_panics == 1));
        assert_eq!(scheduler.status().live_workers, 1, "the worker left");
        installed(
            &scheduler,
            slot,
            GraphSpec::new("test", vec![step_end("end")]),
        );
        assert!(
            until(|| FREED.load(Ordering::Acquire) == 1),
            "the graph replaced after the panic was never freed"
        );
    });
}

/// R2: graphs retired behind one whose destructor panics are freed by the next task of
/// retirement, which the panic posts: nothing else is installed, nobody rests behind. Fault posed:
/// no task posted on the unwinding — they wait in the list.
#[test]
fn the_graphs_behind_one_that_panics_are_freed_without_another_replacement() {
    static FREED: AtomicU64 = AtomicU64::new(0);
    within(|| {
        let scheduler = without_workers();
        let slot = reserved_slot(&scheduler);
        installed(&scheduler, slot, falls(falls_badly));
        for _ in 0..3 {
            installed(
                &scheduler,
                slot,
                falls(|| {
                    FREED.fetch_add(1, Ordering::AcqRel);
                }),
            );
        }
        // Three graphs retired: the one that panics, then two; the last stays installed.
        let mut me = attached_participant(&scheduler);
        assert!(pump_panics(&mut me), "the pump gives the panic of its task");
        assert_eq!(FREED.load(Ordering::Acquire), 0);
        assert!(!pump_panics(&mut me));
        assert_eq!(
            FREED.load(Ordering::Acquire),
            2,
            "the graphs behind the one that panicked wait in the list"
        );
        assert_eq!(scheduler.status().graph_retire_panics, 1);
    });
}

/// R3: more graphs that panic than the list of the retired ones has places: each gives its own
/// back. Fault posed: the place kept on the unwinding — `task.graph_retired_full` at the third.
#[test]
fn a_retired_graph_that_panics_gives_its_place_back() {
    const PLACES: u32 = 2;
    within(|| {
        let mut small = t3dd_tasks::SchedulerConfig::for_tests(0, 0);
        small.graph.graphs_initial = PLACES;
        small.graph.graphs_limit = PLACES;
        let scheduler =
            t3dd_tasks::Scheduler::start_with(&small, &one_level(1), Box::new(NoThreads))
                .unwrap_or_else(|error| panic!("{error}"));
        let mut me = attached_participant(&scheduler);
        let slot = reserved_slot(&scheduler);
        installed(&scheduler, slot, falls(falls_badly));
        let more = 2 * u64::from(PLACES);
        for done in 1..=more {
            // Refused, `installed` panics with the refusal.
            installed(&scheduler, slot, falls(falls_badly));
            // The pump a panic cut short did not rest: the next one rests first, and the body falls
            // in the one after.
            assert!(until(|| pump_panics(&mut me)));
            assert_eq!(scheduler.status().graph_retire_panics, done);
        }
        installed(
            &scheduler,
            slot,
            GraphSpec::new("test", vec![step_end("end")]),
        );
        assert!(until(|| pump_panics(&mut me)));
    });
}

/// R4: the stop frees the graphs retired on its own thread: those whose destructor panics are
/// caught, counted and told, the others are freed, and the stop returns. Fault posed: no catch in
/// the stop — the panic comes out of it.
#[test]
fn the_stop_frees_the_graphs_past_those_that_panic() {
    static FREED: AtomicU64 = AtomicU64::new(0);
    within(|| {
        let scheduler = without_workers();
        let slot = reserved_slot(&scheduler);
        let freed: fn() = || {
            FREED.fetch_add(1, Ordering::AcqRel);
        };
        for on_drop in [falls_badly, freed, falls_badly, freed] {
            installed(&scheduler, slot, falls(on_drop));
        }
        installed(
            &scheduler,
            slot,
            GraphSpec::new("test", vec![step_end("end")]),
        );
        assert_eq!(scheduler.status().graph_retire_panics, 0);
        let _report = scheduler.stop_here();
        assert_eq!(FREED.load(Ordering::Acquire), 2, "a graph was left");
        assert_eq!(scheduler.status().graph_retire_panics, 2);
        assert!(
            in_journal("panicked as the stop freed it; the stop goes on: a destructor fails"),
            "the panic is not in the journal"
        );
    });
}

/// The payload of a panic whose destructor panics with a text.
struct BrittlePayload;

impl Drop for BrittlePayload {
    fn drop(&mut self) {
        panic!("a payload fails");
    }
}

/// R5: the destructor of a graph panics at the stop with a payload whose own destructor panics:
/// that second panic is caught too, and the next graph is freed. Fault posed: the payload let go
/// out of a catch — the second panic comes out of the stop.
#[test]
fn the_stop_survives_the_payload_of_a_retired_graph_that_panics() {
    static FREED: AtomicU64 = AtomicU64::new(0);
    within(|| {
        let scheduler = without_workers();
        let slot = reserved_slot(&scheduler);
        installed(
            &scheduler,
            slot,
            falls(|| std::panic::panic_any(BrittlePayload)),
        );
        installed(
            &scheduler,
            slot,
            falls(|| {
                FREED.fetch_add(1, Ordering::AcqRel);
            }),
        );
        installed(
            &scheduler,
            slot,
            GraphSpec::new("test", vec![step_end("end")]),
        );
        let _report = scheduler.stop_here();
        assert_eq!(FREED.load(Ordering::Acquire), 1, "the next graph was left");
        assert_eq!(scheduler.status().graph_retire_panics, 1);
    });
}

/// R6: under `task.panic.on_system = stop`, a graph that panics as the stop frees it is a panic that
/// stops the engine, with its message, so that the exit fails for it; under `suspend` it is not.
/// Fault posed: the stop tells only the journal — the host finds no panic, and the exit succeeds.
#[test]
fn a_retired_graph_that_panics_at_the_stop_fails_the_exit_under_stop() {
    within(|| {
        for (policy, told) in [(PanicPolicy::Stop, 1), (PanicPolicy::Suspend, 0)] {
            let mut config = t3dd_tasks::SchedulerConfig::for_tests(0, 0);
            config.graph.panic_on_system = policy;
            let threads = Box::new(t3dd_tasks::NativeThreads);
            let scheduler = t3dd_tasks::Scheduler::start_with(&config, &one_level(1), threads)
                .unwrap_or_else(|error| panic!("{error}"));
            let slot = reserved_slot(&scheduler);
            installed(&scheduler, slot, falls(falls_badly));
            installed(
                &scheduler,
                slot,
                GraphSpec::new("test", vec![step_end("end")]),
            );
            let _report = scheduler.stop_here();
            assert_eq!(scheduler.stopping_worker_panic_count(), told, "{policy:?}");
            let words = scheduler.stopping_worker_panic_since(&mut 0);
            assert_eq!(
                words.map(|words| words[t3dd_tasks::WORKER_PANIC_HEAD] != 0),
                (told == 1).then_some(true),
                "the head of the message of the panic"
            );
        }
    });
}

/// Whether the channel `task` of the journal holds `text`, once the records written so far are
/// drained into its history, within `TEST_WAIT_LIMIT`.
fn in_journal(text: &str) -> bool {
    until(|| {
        let _ = t3dd_journal::drain();
        t3dd_journal::test_support::count_after(0, Some(t3dd_tasks::CHANNEL), text).0 > 0
    })
}

/// A code of fault of the game's own, outside every list of the engine.
const OWN_FAULT: t3dd_base::ErrorCode = t3dd_base::ErrorCode::declare("game.l3_own_fault");

/// A parallel node of one block that fails with a code of its own while its flag is set.
struct FailsWhile(Arc<AtomicBool>);

impl FrameTask for FailsWhile {
    fn plan(&self, _: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: 1,
            rows: None,
        }
    }

    fn run(&self, _: &TaskContext<'_>, _: Range<u32>) -> Result<(), TaskFault> {
        if self.0.load(Ordering::Acquire) {
            return Err(TaskFault { code: OWN_FAULT });
        }
        Ok(())
    }
}

#[test]
fn a_code_of_its_own_is_found_in_the_outcome() {
    within(|| {
        let mut harness = Harness::new(&config(2), &one_level(4));
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![NodeSpec::new(
                "own",
                TEST_MODULE,
                NodeKind::Parallel(Box::new(FailsWhile(Arc::new(AtomicBool::new(true))))),
            )],
        ));
        // Numbered on the path of the run that fails, and found again by the wait and by the
        // question that follows.
        let ticket = launch(&mut harness.me, slot, Band::Frame);
        let failed = RunOutcome::Failed {
            node: "own",
            origin: NodeOrigin::System,
            code: OWN_FAULT,
        };
        assert_eq!(harness.me.wait(ticket), Ok(RunWait::Finished(failed)));
        assert_eq!(harness.me.is_done(ticket), Some(failed));
    });
}

#[test]
fn a_run_without_port_tells_its_failure_to_its_wait() {
    within(|| {
        let mut harness = Harness::new(&config(2), &one_level(4));
        let mut frontier = excl("frontier", |_, _| panic!("the frontier fails"));
        frontier.origin = NodeOrigin::Template;
        let slot = harness.install(GraphSpec::new("test", vec![frontier]));
        let ticket = launch(&mut harness.me, slot, Band::Frame);
        let failed = RunOutcome::Failed {
            node: "frontier",
            origin: NodeOrigin::Template,
            code: graph_codes::NODE_PANICKED,
        };
        assert_eq!(harness.me.wait(ticket), Ok(RunWait::Finished(failed)));
        assert_eq!(harness.me.is_done(ticket), Some(failed));
    });
}

#[test]
fn a_start_that_finds_every_queue_full_runs_here() {
    within(|| {
        let mut harness =
            Harness::with_provider(&small_queues(0), &one_level(1), Box::new(NoThreads));
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![excl("whole", |_, _| ExclusiveOutcome::Finish)],
        ));
        let filled = fill_queues(&mut harness, 3);
        assert_eq!(
            counter_at(&FILLED, 3).load(Ordering::Acquire),
            0,
            "the queues hold the fillers"
        );
        let ticket = launch(&mut harness.me, slot, Band::Frame);
        // Every queue full: the start ran here, at once.
        assert_eq!(harness.me.is_done(ticket), Some(RunOutcome::Done));
        drain_fillers(&mut harness, 3, filled);
    });
}

/// The worker of frame of a test of the tail is held, until told: one pair of flags per test,
/// by the first word of the payload.
static HOLD_STARTED: [AtomicBool; 2] = [AtomicBool::new(false), AtomicBool::new(false)];
static HOLD_RELEASED: [AtomicBool; 2] = [AtomicBool::new(false), AtomicBool::new(false)];

fn hold(_: &TaskContext<'_>, payload: TaskPayload) {
    let at = usize::from(payload.0[0] == 1);
    HOLD_STARTED[at].store(true, Ordering::Release);
    // Let go by the guard of the test (`Lift`), or by the run the test plays; at most the bound
    // of a whole test, as a last resort.
    held_until(&HOLD_RELEASED[at]);
}

static HOLD: TaskKind = TaskKind {
    name: "test.hold",
    run: hold,
};

/// The settings of a test of the tail: one worker of each family, the slow one helping the
/// frame under the rule of the last batch, batches of one block.
fn tail_config() -> t3dd_tasks::SchedulerConfig {
    let mut config = config(1);
    config.service_helps_frame = t3dd_tasks::Choice::On;
    // The service of the standard class: these tests watch the slow helper run, which the
    // lowest class may keep off the cores of a loaded machine.
    config.service_class = Some(t3dd_topology::ThreadClass::Standard);
    config.graph.min_blocks_per_batch = 1;
    config
}

/// The machine of a test of the tail: two levels, where the rule of the last batch is on by
/// itself — a configuration may not force it, `task.tail_fast_only` offers `auto` and `off`
/// only.
fn tail_machine() -> t3dd_topology::CpuTopology {
    CpuTopology::given_levels(&[("Performance", 2), ("Efficiency", 2)])
        .unwrap_or_else(|error| panic!("a test topology: {error}"))
}

/// The blocks of the node of a test of the tail.
const TAIL_BLOCKS: u64 = 8;

/// The worker of frame held by `hold` number `at`, once it runs it.
fn held(harness: &mut Harness, at: u64) {
    assert!(
        harness
            .me
            .spawn_fixed(&HOLD, TaskPayload([at, 0, 0, 0]), Band::Frame)
            .is_ok()
    );
    assert!(comes(&HOLD_STARTED[usize::from(at == 1)]));
}

/// Two runs from the queue of the test thread, which runs nothing: the slow helper takes the
/// first from a queue of two; the other is a node that does nothing.
fn two_runs(harness: &mut Harness, work: GraphSpec) -> [t3dd_tasks::RunTicket; 2] {
    let first = harness.install(work);
    let second = harness.install(GraphSpec::new(
        "test",
        vec![excl("nothing", |_, _| ExclusiveOutcome::Finish)],
    ));
    [first, second].map(|slot| launch(&mut harness.me, slot, Band::Frame))
}

#[test]
fn the_last_batch_of_a_node_goes_to_the_fast_family() {
    within(|| {
        let mut config = tail_config();
        // The node is one batch: the first is the last.
        config.graph.min_blocks_per_batch = TAIL_BLOCKS as u32;
        let mut harness = Harness::new(&config, &tail_machine());
        let on_slow = Arc::new(AtomicBool::new(false));
        let ran_on_slow = Arc::clone(&on_slow);
        let fell_asleep = Gate::new();
        let closed = fell_asleep.close();
        let asleep = Arc::clone(&fell_asleep);
        let work = GraphSpec::new(
            "test",
            vec![
                // On the slow helper: the worker of frame goes free, runs what waits for it and
                // falls asleep before the node comes.
                excl("gate", move |_, _| {
                    HOLD_RELEASED[0].store(true, Ordering::Release);
                    asleep.pass();
                    ExclusiveOutcome::Continue
                }),
                par("work", TAIL_BLOCKS as u32, move |_, _| {
                    if on_worker(WorkerRole::Service) {
                        ran_on_slow.store(true, Ordering::Release);
                    }
                }),
            ],
        );
        // Let go by the gate's node; by the guard, whatever way the test ends.
        let _released = Lift::releasing(&HOLD_RELEASED[0]);
        held(&mut harness, 0);
        let tickets = two_runs(&mut harness, work);
        // Every worker asleep but the slow helper at the gate.
        fell_asleep.open_when_asleep(closed, &harness.scheduler, 1);
        for ticket in tickets {
            assert_eq!(ended(&harness.me, ticket), Some(RunOutcome::Done));
        }
        assert!(
            !on_slow.load(Ordering::Acquire),
            "the last batch of a node ran on a slow helper while a fast one slept"
        );
        // Given back once, and only once: no back and forth.
        assert_eq!(harness.scheduler.status().graph_tail_handoffs, 1);
    });
}

#[test]
fn a_slow_helper_runs_the_last_batch_when_the_fast_ones_are_busy() {
    within(|| {
        let mut harness = Harness::new(&tail_config(), &tail_machine());
        let work = GraphSpec::new(
            "test",
            vec![par("work", TAIL_BLOCKS as u32, |_, _| {
                std::thread::sleep(Duration::from_millis(2));
            })],
        );
        // The worker of frame stays held: no one to give the last batch to.
        let released = Lift::releasing(&HOLD_RELEASED[1]);
        held(&mut harness, 1);
        let [first, second] = two_runs(&mut harness, work);
        let ran = ended(&harness.me, first);
        // Released only now, on the order of the test.
        drop(released);
        assert_eq!(
            ran,
            Some(RunOutcome::Done),
            "the last batch went back and forth while every fast worker was busy"
        );
        assert_eq!(harness.scheduler.status().graph_tail_handoffs, 0);
        assert_eq!(ended(&harness.me, second), Some(RunOutcome::Done));
    });
}

/// Plays eight lots of `slot`, each to its end: the stopwatch learns the cost of its nodes.
fn taught(harness: &mut Harness, slot: t3dd_tasks::GraphSlot) {
    for _ in 0..8 {
        let back = harness.lot(slot, Band::Frame, VersionBase(0), steps(1));
        assert_eq!(back.outcome, RunOutcome::Done);
    }
}

/// One run of `slot` whose gate `quiet` opens once every other worker is asleep: the
/// participants its light or heavy nodes ran on, which they note in `seen` as a set of bits.
fn quiet_turn(
    harness: &mut Harness,
    quiet: &Gate,
    seen: &AtomicU64,
    slot: t3dd_tasks::GraphSlot,
) -> u32 {
    seen.store(0, Ordering::Release);
    let closed = quiet.close();
    let ticket = launch(&mut harness.me, slot, Band::Frame);
    quiet.open_when_asleep(closed, &harness.scheduler, 1);
    assert_eq!(ended(&harness.me, ticket), Some(RunOutcome::Done));
    seen.load(Ordering::Acquire).count_ones()
}

#[test]
fn light_nodes_stay_on_one_worker() {
    within(|| {
        let mut config = config(3);
        config.graph.node_timing = true;
        // The hundred released at once, planned by the one that releases them.
        config.graph.inline_plans_max = 128;
        let mut harness = Harness::new(&config, &one_level(4));
        // Never the wake the machine calibrated: this judges the rule, on a cost known.
        pose_wake_cost(&harness.scheduler, LIGHT_WAKE);
        let seen = counter();
        // A gate first: whoever woke for the start is asleep again when the stores are
        // released, by the one that ends the gate.
        let quiet = Gate::new();
        let mut nodes = vec![gate(&quiet)];
        nodes.extend((0..100).map(|_| {
            let seen = Arc::clone(&seen);
            // A node of a store of one row.
            rows("store", 1, move |ctx, _| {
                seen.fetch_or(1 << ctx.participant().0, Ordering::AcqRel);
            })
        }));
        nodes.push(excl("end", |_, _| ExclusiveOutcome::Finish));
        let slot = harness.install(GraphSpec::new("test", nodes));
        // Lots that teach the cost of a row.
        taught(&mut harness, slot);
        // The cost the plan weighs is learned by the stopwatch, which a preemption during the
        // timed stores can swell past a wake: a turn spread now and then says nothing of the rule
        // (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/011-ordonnanceur-plan-de-tests-et-de-mesures.md`
        // §12). The rule shows in a clear majority of the turns.
        let mut spread = 0;
        for _ in 0..LIGHT_TURNS {
            if quiet_turn(&mut harness, &quiet, &seen, slot) > 1 {
                spread += 1;
            }
        }
        assert!(
            spread <= LIGHT_TURNS_SPREAD_MOST,
            "light nodes woke other workers in {spread} turns of {LIGHT_TURNS}"
        );
    });
}

/// The cost of a wake `light_nodes_stay_on_one_worker` weighs its stores with: far above the sum
/// of a hundred stores, a few microseconds.
const LIGHT_WAKE: NanoDuration = NanoDuration(10_000_000);

/// The turns `light_nodes_stay_on_one_worker` plays.
const LIGHT_TURNS: u32 = 20;

/// The most of its turns that may spread: a quarter. Three turns in four on one worker is a
/// clear majority, which a rule that spread light nodes could not reach (it would spread
/// nearly every turn), while a preemption that swells the learned cost of one turn now and
/// then stays within it.
const LIGHT_TURNS_SPREAD_MOST: u32 = LIGHT_TURNS / 4;

/// The cost of a wake `heavy_nodes_spread` weighs its moves with: far below one node of 10^5 moves.
const HEAVY_WAKE: NanoDuration = NanoDuration(1_000);

#[test]
fn heavy_nodes_spread() {
    within(|| {
        let mut config = config(3);
        config.graph.node_timing = true;
        let mut harness = Harness::new(&config, &one_level(4));
        // Never the wake the machine calibrated: a loaded one may give it a cost above the moves.
        pose_wake_cost(&harness.scheduler, HEAVY_WAKE);
        let seen = counter();
        // Set once the cost of the moves is learned: from then on a node lasts until a second
        // participant took one, so that a worker woken but kept off the cores is waited for, and
        // the lot never ends before it. Nobody woken, the first node waits to its bound.
        let meets = Arc::new(AtomicBool::new(false));
        // A gate first: every other worker asleep when the moves are released.
        let quiet = Gate::new();
        let mut nodes = vec![gate(&quiet)];
        nodes.extend((0..8).map(|_| {
            let (seen, meets) = (Arc::clone(&seen), Arc::clone(&meets));
            // A node of a store of 10^5 moves, in one block.
            NodeSpec::new(
                "moves",
                TEST_MODULE,
                NodeKind::Parallel(Box::new(Par {
                    plan: Box::new(|_| WorkPlan {
                        blocks: 1,
                        rows: Some(100_000),
                    }),
                    run: Box::new(move |ctx, _| {
                        seen.fetch_or(1 << ctx.participant().0, Ordering::AcqRel);
                        let mut position = 0.0_f64;
                        for step in 0..100_000_u32 {
                            position = core::hint::black_box(position + f64::from(step) * 0.5);
                        }
                        if meets.load(Ordering::Acquire) {
                            let _met = poll::until_within(TEST_INNER_WAIT_LIMIT, || {
                                seen.load(Ordering::Acquire).count_ones() >= 2
                            });
                        }
                    }),
                })),
            )
        }));
        nodes.push(excl("end", |_, _| ExclusiveOutcome::Finish));
        let slot = harness.install(GraphSpec::new("test", nodes));
        taught(&mut harness, slot);
        meets.store(true, Ordering::Release);
        let spread = quiet_turn(&mut harness, &quiet, &seen, slot) >= 2;
        assert!(spread, "heavy nodes stayed on one participant");
    });
}

/// The bodies of the service graph replaced, dropped, and whether one was on a frame worker.
static SERVICE_DROPPED: AtomicU64 = AtomicU64::new(0);
static SERVICE_DROPPED_ON_FRAME: AtomicBool = AtomicBool::new(false);

/// The node of the service graph: its drop counted.
struct Serves(Arc<AtomicU64>);

impl FrameTask for Serves {
    fn plan(&self, _: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: 2,
            rows: None,
        }
    }

    fn run(&self, _: &TaskContext<'_>, blocks: Range<u32>) -> Result<(), TaskFault> {
        self.0
            .fetch_add(u64::from(blocks.end - blocks.start), Ordering::AcqRel);
        Ok(())
    }
}

impl Drop for Serves {
    fn drop(&mut self) {
        count_drop(&SERVICE_DROPPED, &SERVICE_DROPPED_ON_FRAME);
    }
}

#[test]
fn service_graph_replaced_between_lots() {
    within(|| {
        let mut harness = Harness::new(&config(3), &one_level(4));
        let (served, module) = (counter(), counter());
        // The service graph of a track: one module served more, then less, at each version.
        let version = {
            let (served, module) = (Arc::clone(&served), Arc::clone(&module));
            move |with_module: bool| {
                let mut nodes = vec![NodeSpec::new(
                    "serve",
                    TEST_MODULE,
                    NodeKind::Parallel(Box::new(Serves(Arc::clone(&served)))),
                )];
                if with_module {
                    let module = Arc::clone(&module);
                    nodes.push(par("module", 1, move |_, _| {
                        module.fetch_add(1, Ordering::AcqRel);
                    }));
                }
                for node in &mut nodes {
                    node.band = Band::Service;
                }
                GraphSpec::new("test", nodes)
            }
        };
        let service = harness.install(version(false));
        let other = harness.install(GraphSpec::new(
            "test",
            vec![
                par("other", 8, |_, _| {}),
                excl("end", |_, _| ExclusiveOutcome::Finish),
            ],
        ));
        let stop = AtomicBool::new(false);
        let (scheduler, me) = (&harness.scheduler, &mut harness.me);
        let mut installs = 0_u64;
        std::thread::scope(|scope| {
            // The other track stops as the guard falls, whatever way the test ends.
            let stopped = Lift::releasing(&stop);
            // Another track runs meanwhile.
            scope.spawn(|| {
                let mut track = match scheduler.attach_current_thread(
                    AttachedRole::Participant("other"),
                    CoreOccupancy::Sleeping,
                ) {
                    Ok(track) => track,
                    Err(error) => panic!("not attached: {error}"),
                };
                while !stop.load(Ordering::Acquire) {
                    let ticket = launch(&mut track, other, Band::Frame);
                    assert_eq!(track.wait(ticket), Ok(RunWait::Finished(RunOutcome::Done)));
                }
            });
            // The compiler of the conductor: a version asked, ready some lots later.
            let (ask, asked) = std::sync::mpsc::channel::<bool>();
            let (give, compiled) = std::sync::mpsc::channel();
            let compiler = scope.spawn(move || {
                while let Ok(with_module) = asked.recv() {
                    std::thread::sleep(Duration::from_micros(200));
                    let graph = t3dd_tasks::test_support::compiled(scheduler, version(with_module));
                    if give.send((with_module, graph)).is_err() {
                        return;
                    }
                }
            });
            let mut installed_module = false;
            let mut pending = false;
            let mut next = true;
            while installs < 1_000 {
                if !pending {
                    let _ = ask.send(next);
                    pending = true;
                }
                // A version not compiled yet waits for the next lot; a version ready is
                // installed between two lots, never refused as busy.
                if let Ok((with_module, graph)) = compiled.try_recv() {
                    let Ok(bound) = graph.bind(&mut ()) else {
                        panic!("not bound");
                    };
                    if let Err(refused) = scheduler.install_graph(service, bound) {
                        panic!("installed between two lots, refused: {}", refused.error);
                    }
                    installed_module = with_module;
                    installs += 1;
                    pending = false;
                    next = !next;
                }
                let before = module.load(Ordering::Acquire);
                let ticket = launch(me, service, Band::Service);
                assert_eq!(me.wait(ticket), Ok(RunWait::Finished(RunOutcome::Done)));
                // The lot ran the version installed before it.
                let ran_module = module.load(Ordering::Acquire) > before;
                assert_eq!(ran_module, installed_module);
            }
            drop(ask);
            let _ = compiler.join();
            drop(stopped);
        });
        // Every version replaced is freed, by a task of service, never on a frame worker.
        let freed = pumped_until(&mut harness.me, TEST_WAIT_LIMIT, &mut |_| {
            SERVICE_DROPPED.load(Ordering::Acquire) >= installs
        });
        assert_eq!(freed, Ok(true), "replaced versions were never freed");
        assert!(!SERVICE_DROPPED_ON_FRAME.load(Ordering::Acquire));
        assert!(served.load(Ordering::Acquire) > 0);
    });
}

#[test]
fn a_signal_refused_by_full_queues_does_not_count() {
    within(|| {
        let mut harness =
            Harness::with_provider(&small_queues(0), &one_level(1), Box::new(NoThreads));
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
                NodeSpec::new("loaded", TEST_MODULE, NodeKind::Milestone),
                excl("after", |_, _| ExclusiveOutcome::Finish),
            ],
        ));
        let milestone = milestone_of(&harness, slot, "loaded");
        let filled = fill_queues(&mut harness, 0);
        // Every queue full: the start runs here, and the milestone waits for its signal.
        let ticket = launch(&mut harness.me, slot, Band::Frame);
        assert_eq!(harness.me.is_done(ticket), None);
        assert_eq!(
            harness.scheduler.signal_milestone(milestone),
            Err(GraphError::Task(t3dd_tasks::TaskError::QueueFull))
        );
        // Room again: the next signal is taken, and the milestone ends.
        drain_fillers(&mut harness, 0, filled);
        assert_eq!(harness.scheduler.signal_milestone(milestone), Ok(()));
        assert_eq!(
            harness.me.wait(ticket),
            Ok(RunWait::Finished(RunOutcome::Done))
        );
    });
}

/// Waits a little, the test thread running nothing, and says whether the run of `ticket` is
/// still in flight.
fn still_waits(harness: &Harness, ticket: t3dd_tasks::RunTicket) -> bool {
    std::thread::sleep(Duration::from_millis(50));
    harness.me.is_done(ticket).is_none()
}

/// A milestone ended on the spot — its run failed before it, a node still in flight beside it
/// — drops a signal that comes late in that run; the next run waits for its own. (A milestone
/// never declares the presence of a module, and is never switched off: a failed run is what ends
/// one on the spot,
/// `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/009-ordonnanceur-api-publique.md` §4.)
#[test]
fn a_milestone_ended_on_the_spot_drops_a_late_signal() {
    within(|| {
        let mut harness = Harness::new(&config(2), &one_level(4));
        let go = Arc::new(AtomicBool::new(false));
        let told = Arc::clone(&go);
        let fails = Arc::new(AtomicBool::new(true));
        let mut loaded = NodeSpec::new("loaded", TEST_MODULE, NodeKind::Milestone);
        loaded.order = vec![OrderConstraint::After(1)];
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
                par("slow", 1, move |_, _| {
                    held_until(&told);
                }),
                NodeSpec::new(
                    "failing",
                    TEST_MODULE,
                    NodeKind::Parallel(Box::new(FailsWhile(Arc::clone(&fails)))),
                ),
                loaded,
            ],
        ));
        let milestone = milestone_of(&harness, slot, "loaded");
        // `slow` let go by the guard, whatever way the test ends.
        let released = Lift::releasing(&go);
        // The run fails at `failing`: the milestone after it ends on the spot while `slow`
        // still runs; the host signals it late, the run still in flight.
        let first = launch(&mut harness.me, slot, Band::Frame);
        std::thread::sleep(Duration::from_millis(30));
        let _late = harness.scheduler.signal_milestone(milestone);
        std::thread::sleep(Duration::from_millis(30));
        drop(released);
        assert_eq!(
            ended(&harness.me, first),
            Some(RunOutcome::Failed {
                node: "failing",
                origin: NodeOrigin::System,
                code: OWN_FAULT,
            })
        );
        // The next run waits for its own signal.
        fails.store(false, Ordering::Release);
        let second = launch(&mut harness.me, slot, Band::Frame);
        assert!(
            still_waits(&harness, second),
            "a signal of the run before ended the milestone of this one"
        );
        assert_eq!(harness.scheduler.signal_milestone(milestone), Ok(()));
        assert_eq!(ended(&harness.me, second), Some(RunOutcome::Done));
    });
}

#[test]
fn a_milestone_signalled_before_an_early_end_waits_again() {
    within(|| {
        let mut harness = Harness::new(&config(2), &one_level(4));
        let signalled = Arc::new(AtomicBool::new(false));
        let runs = counter();
        let (told, played) = (Arc::clone(&signalled), Arc::clone(&runs));
        let mut loaded = NodeSpec::new("loaded", TEST_MODULE, NodeKind::Milestone);
        loaded.order = vec![OrderConstraint::After(0)];
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![
                excl("gate", move |_, _| {
                    if played.fetch_add(1, Ordering::AcqRel) > 0 {
                        return ExclusiveOutcome::Continue;
                    }
                    // The first run ends here, once the milestone after the gate took its
                    // signal.
                    held_until(&told);
                    ExclusiveOutcome::EndRun
                }),
                loaded,
                excl("end", |_, _| ExclusiveOutcome::Finish),
            ],
        ));
        let milestone = milestone_of(&harness, slot, "loaded");
        // The gate let go by the guard, whatever way the test ends.
        let released = Lift::releasing(&signalled);
        let first = launch(&mut harness.me, slot, Band::Frame);
        assert_eq!(harness.scheduler.signal_milestone(milestone), Ok(()));
        std::thread::sleep(Duration::from_millis(30));
        drop(released);
        assert_eq!(
            ended(&harness.me, first),
            Some(RunOutcome::Ended {
                node: "gate",
                steps_completed: 0
            })
        );
        let second = launch(&mut harness.me, slot, Band::Frame);
        assert!(
            still_waits(&harness, second),
            "a signal of the run ended early ended the milestone of the next one"
        );
        assert_eq!(harness.scheduler.signal_milestone(milestone), Ok(()));
        assert_eq!(ended(&harness.me, second), Some(RunOutcome::Done));
    });
}

#[test]
fn runs_armed_after_a_refused_start_are_never_left_busy() {
    within(|| {
        // The worker of service never takes the work of a frame: the queues stay full.
        let mut config = small_queues(1);
        config.service_helps_frame = t3dd_tasks::Choice::Off;
        let mut harness = Harness::new(&config, &one_level(2));
        let go = Arc::new(AtomicBool::new(false));
        let running = Arc::new(AtomicBool::new(false));
        let (told, runs) = (Arc::clone(&go), Arc::clone(&running));
        let a = harness.install(GraphSpec::new(
            "test",
            vec![excl("a", move |_, _| {
                runs.store(true, Ordering::Release);
                held_until(&told);
                ExclusiveOutcome::Finish
            })],
        ));
        let b = harness.install(GraphSpec::new(
            "test",
            vec![excl("b", |_, _| ExclusiveOutcome::Finish)],
        ));
        let c = harness.install(GraphSpec::new(
            "test",
            vec![excl("c", |_, _| ExclusiveOutcome::Finish)],
        ));
        // A let go by the guard, whatever way the test ends.
        let released = Lift::releasing(&go);
        let first = launch(&mut harness.me, a, Band::Frame);
        // The worker of frame runs A; B is armed after A, C after B.
        assert!(comes(&running));
        let after_a = launch_after(&mut harness.me, b, first);
        let after_b = launch_after(&mut harness.me, c, after_a);
        // Every queue full when A ends: B cannot be posted.
        let filled = fill_queues(&mut harness, 1);
        drop(released);
        assert_eq!(ended(&harness.me, first), Some(RunOutcome::Done));
        let b_ended = ended(&harness.me, after_a);
        assert!(
            matches!(b_ended, Some(RunOutcome::Failed { .. })),
            "B: {b_ended:?}"
        );
        // C started or was closed, never left busy.
        assert!(
            ended(&harness.me, after_b).is_some(),
            "a run armed after a refused start was left busy"
        );
        drain_fillers(&mut harness, 1, filled);
        let again = match harness.me.run_graph(c, Band::Frame, VersionBase(0)) {
            Ok(ticket) => ticket,
            Err(error) => panic!("the slot of C stayed busy: {error}"),
        };
        assert_eq!(
            harness.me.wait(again),
            Ok(RunWait::Finished(RunOutcome::Done))
        );
    });
}

#[test]
fn a_task_bound_to_a_thread_gone_says_so() {
    within(|| {
        let harness = Harness::new(&config(1), &one_level(2));
        let scheduler = &harness.scheduler;
        std::thread::scope(|scope| {
            let (id, leave, gone) = attach_elsewhere(scheduler, scope);
            let _ = leave.send(());
            let _ = gone.recv();
            assert_eq!(
                scheduler.spawn_fixed_to(id, &FILL, TaskPayload([4, 0, 0, 0]), Band::Frame),
                Err(t3dd_tasks::TaskError::BoundThreadGone)
            );
        });
    });
}

/// The leaves run in the test of the long chain.
static CHAIN_LEAVES: AtomicU64 = AtomicU64::new(0);

#[test]
fn every_queue_full_through_a_long_chain_is_played_by_a_loop() {
    // A caterpillar: each link has a leaf and the next link as successors; the leaf, ranked
    // first, is kept, the next link posted — refused by full queues every time. A nested call
    // per refusal would go as deep as the chain.
    const LINKS: usize = 20_000;
    within(|| {
        let mut harness =
            Harness::with_provider(&small_queues(0), &one_level(1), Box::new(NoThreads));
        let mut nodes = Vec::with_capacity(2 * LINKS);
        for link in 0..LINKS {
            let mut leaf = par("leaf", 1, |_, _| {
                CHAIN_LEAVES.fetch_add(1, Ordering::Relaxed);
            });
            let mut next = par("link", 1, |_, _| {});
            if link > 0 {
                // Both after the link before: the leaf declared first.
                leaf.order = vec![OrderConstraint::After(2 * link - 1)];
                next.order = vec![OrderConstraint::After(2 * link - 1)];
            }
            nodes.push(leaf);
            nodes.push(next);
        }
        let slot = harness.install(GraphSpec::new("test", nodes));
        let filled = fill_queues(&mut harness, 2);
        let ticket = launch(&mut harness.me, slot, Band::Frame);
        assert_eq!(
            harness.me.wait(ticket),
            Ok(RunWait::Finished(RunOutcome::Done))
        );
        assert_eq!(CHAIN_LEAVES.load(Ordering::Acquire), LINKS as u64);
        drain_fillers(&mut harness, 2, filled);
    });
}

#[test]
fn a_long_cycle_is_named_at_once() {
    within(|| {
        let harness = Harness::new(&config(1), &one_level(2));
        let long = t3dd_tasks::MOST_NODES as usize;
        // A ring of the most nodes, each after the next; and the same nodes without an order, to
        // time the compilation of a graph of that size on this machine as it is loaded now —
        // linear, and without the rows of reach a chain would cost.
        let ring = |closed: bool| -> Vec<NodeSpec> {
            (0..long)
                .map(|at| {
                    let mut node = par("ring", 1, |_, _| {});
                    if closed {
                        node.order = vec![OrderConstraint::After((at + 1) % long)];
                    }
                    node
                })
                .collect()
        };
        // The shortest of a few tries of each: a spike of load on one try weighs on neither.
        let mut open = Duration::MAX;
        let mut closed = Duration::MAX;
        for _ in 0..3 {
            let started = Instant::now();
            assert!(
                harness
                    .scheduler
                    .compile_graph(GraphSpec::new("test", ring(false)))
                    .is_ok()
            );
            open = open.min(started.elapsed());
            let started = Instant::now();
            match harness
                .scheduler
                .compile_graph(GraphSpec::new("test", ring(true)))
            {
                Err(GraphError::Cycle { node }) => assert_eq!(node, "ring"),
                Err(error) => panic!("{error}"),
                Ok(_) => panic!("a cycle compiled"),
            }
            closed = closed.min(started.elapsed());
        }
        // Found in time linear in the graph: of the order of compiling it, never its square.
        assert!(
            closed < open * 4 + Duration::from_millis(200),
            "the node of a cycle took {closed:?}, the graph without order {open:?}"
        );
    });
}

/// A port of end that counts the inputs that came back.
struct CountsInputs(Arc<AtomicU64>);

impl t3dd_tasks::CompletionPort for CountsInputs {
    fn finish(&self, _: Box<dyn t3dd_tasks::RunInput>, _: &t3dd_tasks::RunReport, _: RunOutcome) {
        self.0.fetch_add(1, Ordering::AcqRel);
    }
}

/// The runs a test of the ports plays while another thread registers ports.
const PORT_RUNS: u64 = 300;

#[test]
fn ports_registered_meanwhile_never_take_an_input() {
    within(|| {
        let mut harness = Harness::new(&config(2), &one_level(4));
        let slot = harness.install(GraphSpec::new("test", vec![par("work", 4, |_, _| {})]));
        let back = counter();
        let port = match harness
            .scheduler
            .register_port(Arc::new(CountsInputs(Arc::clone(&back))))
        {
            Ok(port) => port,
            Err(error) => panic!("{error}"),
        };
        let scheduler = &harness.scheduler;
        let me = &mut harness.me;
        let done = AtomicBool::new(false);
        std::thread::scope(|scope| {
            // Another thread registers and unregisters ports without end: its search passes the
            // place of the port the runs end through.
            scope.spawn(|| {
                while !done.load(Ordering::Acquire) {
                    if let Ok(other) = scheduler.register_port(Arc::new(CountsInputs(counter()))) {
                        let _ = scheduler.unregister_port(other);
                    }
                }
            });
            // The registrations stop with the runs, failed or not.
            let _stop = Lift::releasing(&done);
            for run in 0..PORT_RUNS {
                let ticket = match me.run_graph_owned(
                    slot,
                    Band::Frame,
                    VersionBase(0),
                    Box::new(Track::default()),
                    port,
                ) {
                    Ok(ticket) => ticket,
                    Err(refused) => panic!("run {run} refused: {}", refused.error),
                };
                assert_eq!(ended(me, ticket), Some(RunOutcome::Done));
                assert!(
                    until(|| back.load(Ordering::Acquire) > run),
                    "the input of run {run} never came back"
                );
            }
        });
    });
}

#[test]
fn a_signal_still_to_play_keeps_a_new_graph_out() {
    within(|| {
        let mut harness = Harness::with_provider(&config(0), &one_level(1), Box::new(NoThreads));
        let mut loaded = NodeSpec::new("loaded", TEST_MODULE, NodeKind::Milestone);
        loaded.order = vec![OrderConstraint::After(0)];
        let slot = harness.install(GraphSpec::new(
            "test",
            vec![excl("gate", |_, _| ExclusiveOutcome::EndRun), loaded],
        ));
        let milestone = milestone_of(&harness, slot, "loaded");
        let ticket = launch(&mut harness.me, slot, Band::Frame);
        // Signalled, then the run ends early: the signal still waits on its shelf.
        assert_eq!(harness.scheduler.signal_milestone(milestone), Ok(()));
        assert!(matches!(
            harness.me.wait(ticket),
            Ok(RunWait::Finished(RunOutcome::Ended { .. }))
        ));
        let new_graph = || {
            bound(
                &harness.scheduler,
                GraphSpec::new("test", vec![par("other", 1, |_, _| {})]),
            )
        };
        match harness.scheduler.install_graph(slot, new_graph()) {
            Err(refused) => assert_eq!(refused.error, GraphError::Busy),
            Ok(()) => panic!("a graph installed under a signal still to play"),
        }
        // Played — dropped, its run gone — the slot takes the new graph.
        assert!(harness.me.pump(NanoDuration(1_000_000)).is_ok());
        assert!(harness.scheduler.install_graph(slot, new_graph()).is_ok());
    });
}

/// The names of the tasks of a test, in the order they ran.
type RunOrder = Arc<std::sync::Mutex<Vec<&'static str>>>;

/// `name` ran.
fn note_run(order: &std::sync::Mutex<Vec<&'static str>>, name: &'static str) {
    if let Ok(mut ran) = order.lock() {
        ran.push(name);
    }
}

/// The names noted in `order`, in their order.
fn ran(order: &std::sync::Mutex<Vec<&'static str>>) -> Vec<&'static str> {
    order.lock().map(|ran| ran.clone()).unwrap_or_default()
}

/// A node of one batch of `band`, bound to the attached thread `to`, that notes `name`.
fn bound_node(
    name: &'static str,
    band: Band,
    to: t3dd_tasks::AttachedId,
    order: &RunOrder,
) -> NodeSpec {
    let order = Arc::clone(order);
    let mut node = par(name, 1, move |_, _| note_run(&order, name));
    node.band = band;
    node.affinity = Some(to);
    node
}

/// The tasks `me` ran in a pump of `budget`; a pump refused fails the test.
fn pumped(me: &mut t3dd_tasks::AttachedThread, budget: NanoDuration) -> u32 {
    me.pump(budget)
        .unwrap_or_else(|refused| panic!("the pump was refused: {refused}"))
        .ran
}

/// Plays "urgent first" on the attached thread `to`, which takes its work by `take`: a node
/// of a frame bound to it waits in its inbox, then an urgent node bound to it comes; the first
/// task it takes — one task, its budget spent at once — is the urgent one. The two runs end.
fn urgent_first_on(
    harness: &mut Harness,
    to: t3dd_tasks::AttachedId,
    take: &mut dyn FnMut(&mut Harness, NanoDuration) -> u32,
    who: &str,
) {
    let order = RunOrder::default();
    let frame = harness.install(GraphSpec::new(
        "test",
        vec![bound_node("frame", Band::Frame, to, &order)],
    ));
    let urgent = harness.install(GraphSpec::new(
        "test",
        vec![bound_node("urgent", Band::Urgent, to, &order)],
    ));
    let frame_run = launch(&mut harness.me, frame, Band::Frame);
    // The node of a frame waits in the inbox, which nobody takes from yet.
    assert!(until(|| harness.scheduler.status().inbox_waiting == 1));
    let urgent_run = launch(&mut harness.me, urgent, Band::Urgent);
    assert!(until(|| harness.scheduler.status().inbox_waiting == 2));
    assert_eq!(take(harness, NanoDuration(0)), 1);
    assert_eq!(
        ran(&order),
        ["urgent"],
        "{who} took the node of a frame before the urgent one"
    );
    take(harness, NanoDuration(u64::MAX));
    assert_eq!(ran(&order), ["urgent", "frame"]);
    for ticket in [frame_run, urgent_run] {
        assert!(matches!(
            harness.me.wait(ticket),
            Ok(RunWait::Finished(RunOutcome::Done))
        ));
    }
}

/// The order the tasks of the worker of frame of `urgent_first` ran in.
static WORKER_ORDER: std::sync::Mutex<Vec<&'static str>> = std::sync::Mutex::new(Vec::new());

fn note_local(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    note_run(&WORKER_ORDER, "frame_local");
}

static NOTE_LOCAL: TaskKind = TaskKind {
    name: "test.note_local",
    run: note_local,
};

/// TSK-R3, TSK-R8, EX-1 (§3.6, §3.11): "urgent first" — a task of the band `Urgent` passes
/// before a task of a frame already waiting, on a worker of frame — the task of a frame in its
/// own queue or on the global shelf: the priority before the locality — and on an attached
/// thread with a node bound to it, `Participant` or `Main`: one order of taking for all.
#[test]
fn urgent_first() {
    within(|| {
        let mut config = config(1);
        // The worker of service takes no task of a frame: the one worker of frame takes them.
        config.service_helps_frame = t3dd_tasks::Choice::Off;
        let mut harness = Harness::new(&config, &one_level(4));
        let order = &WORKER_ORDER;
        let (started, release) = (
            Arc::new(AtomicBool::new(false)),
            Arc::new(AtomicBool::new(false)),
        );
        let (running, held) = (Arc::clone(&started), Arc::clone(&release));
        // A test that fails lets the holder go too.
        let released = Lift::releasing(&release);
        let holder = harness.scheduler.spawn_boxed(
            Band::Frame,
            t3dd_tasks::TaskTraits::default(),
            Box::new(move |ctx| {
                // A task of a frame posted from inside a task: in the worker's own queue.
                if ctx
                    .spawn_fixed(&NOTE_LOCAL, TaskPayload::default(), Band::Frame)
                    .is_err()
                {
                    note_run(&WORKER_ORDER, "refused");
                }
                running.store(true, Ordering::Release);
                held_until(&held);
            }),
        );
        let Ok(holder) = holder else {
            panic!("the holder was refused");
        };
        assert!(comes(&started));
        let post = |band, name| match harness.scheduler.spawn_boxed(
            band,
            t3dd_tasks::TaskTraits::default(),
            Box::new(move |_| note_run(order, name)),
        ) {
            Ok(handle) => handle,
            Err(error) => panic!("{error}"),
        };
        // The worker of frame held, a task of a frame waits in its own queue and another on the
        // global shelf, then an urgent one comes.
        let posted = [post(Band::Frame, "frame"), post(Band::Urgent, "urgent")];
        drop(released);
        assert!(until(|| {
            ran(order).len() == 3
                && posted
                    .iter()
                    .chain([&holder])
                    .all(|handle| harness.scheduler.is_finished(*handle))
        }));
        assert_eq!(
            ran(order),
            ["urgent", "frame_local", "frame"],
            "the worker of frame took a task of a frame before the urgent one"
        );
        let Some(me) = harness.me.id() else {
            panic!("the test thread runs tasks");
        };
        urgent_first_on(
            &mut harness,
            me,
            &mut |harness, budget| pumped(&mut harness.me, budget),
            "an attached participant",
        );
        let main = harness
            .scheduler
            .attach_current_thread(AttachedRole::Main, CoreOccupancy::Sleeping);
        let Ok(mut main) = main else {
            panic!("the main thread was not attached");
        };
        let Some(main_id) = main.id() else {
            panic!("the main thread runs tasks");
        };
        urgent_first_on(
            &mut harness,
            main_id,
            &mut |_, budget| pumped(&mut main, budget),
            "the main thread",
        );
    });
}
