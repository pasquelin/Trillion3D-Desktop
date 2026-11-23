//! The graph of a step (docs/design/ordonnanceur.md §3.7, §3.8, §3.18, §3.23 point 8, §3.24
//! point 1; lot L3): compilation and its refusals, steps re-armed with their versions, the
//! early end, the chain of exclusive nodes on one worker, absent modules, the binding,
//! children, milestones, a run armed after another, the same results at any number of
//! participants, graphs installed again under load, nodes bound to a thread, zero worker
//! threads, and a panic caught at the frontier of a batch.

mod l3_common;

use core::any::Any;
use core::ops::Range;
use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use std::time::Instant;

use atomic_refcell::AtomicRefCell;
use l3_common::{
    Back, Excl, Harness, LIMIT, MODULE, Par, Track, back_track, config, excl, one_level, par,
    step_end, track, within,
};
use t3dd_base::{HasErrorCode, NanoDuration};
use t3dd_tasks::{
    AccessKey, AccessSet, Band, BindError, BlockOutput, Determinism, ExclusiveOutcome, FrameTask,
    GpuVariantId, GraphError, GraphSpec, MilestoneRef, ModulePresence, NoThreads, NodeKind,
    NodeOrigin, NodeSpec, OrderConstraint, PanicPolicy, PlanInput, RunOutcome, TaskContext,
    TaskFault, TaskKind, TaskPayload, VersionBase, WaitReport, WorkPlan, WorkerLocal, graph_codes,
};

/// A lot of `until` steps on a fresh track.
fn steps(until: u64) -> Box<Track> {
    Box::new(Track {
        until,
        ..Track::default()
    })
}

/// The version of the last exclusive node of a test (`NONE` before the first), and whether
/// every one was above it.
struct Versions {
    last: AtomicU64,
    fell: AtomicBool,
}

/// No version seen yet.
const NONE: u64 = u64::MAX;

impl Default for Versions {
    fn default() -> Self {
        Self {
            last: AtomicU64::new(NONE),
            fell: AtomicBool::new(false),
        }
    }
}

impl Versions {
    fn see(&self, version: u64) {
        let before = self.last.swap(version, Ordering::AcqRel);
        if before != NONE && before >= version {
            self.fell.store(true, Ordering::Release);
        }
    }
}

/// The nodes ran, by kind of test.
fn counter() -> Arc<AtomicU64> {
    Arc::new(AtomicU64::new(0))
}

#[test]
fn the_same_spec_gives_the_same_graph() {
    within(|| {
        let harness = Harness::new(&config(2), &one_level(4));
        let spec = || GraphSpec {
            nodes: vec![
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
            code(GraphSpec {
                nodes: vec![first, second]
            }),
            Some(graph_codes::GRAPH_CYCLE)
        );
        let mut background = par("background", 1, |_, _| {});
        background.band = Band::Deferred;
        let mut frame = par("frame", 1, |_, _| {});
        frame.order = vec![OrderConstraint::After(0)];
        assert_eq!(
            code(GraphSpec {
                nodes: vec![background, frame]
            }),
            Some(graph_codes::GRAPH_BAND_INVERSION)
        );
        let mut lost = par("lost", 1, |_, _| {});
        lost.order = vec![OrderConstraint::Before(9)];
        assert_eq!(
            code(GraphSpec { nodes: vec![lost] }),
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
            .compile_graph(GraphSpec { nodes: vec![node] })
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
        let slot = harness.install(GraphSpec {
            nodes: vec![effects, step_end("end")],
        });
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
                &one_level(u16::try_from(workers).unwrap_or(u16::MAX)),
            )
        };
        const BLOCKS: u32 = 16;
        let hits: Arc<Vec<AtomicU64>> = Arc::new((0..BLOCKS).map(|_| AtomicU64::new(0)).collect());
        let versions = Arc::new(Versions::default());
        let seen = Arc::clone(&versions);
        let counted = Arc::clone(&hits);
        let seen_end = Arc::clone(&versions);
        let slot = harness.install(GraphSpec {
            nodes: vec![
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
        });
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
        assert!(
            !versions.fell.load(Ordering::Acquire),
            "a version went down"
        );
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
        let slot = harness.install(GraphSpec {
            nodes: vec![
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
        });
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
        let slot = harness.install(GraphSpec { nodes });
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
        MODULE,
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
        let slot = harness.install(GraphSpec {
            nodes: vec![
                excl("frontier", |_, _| ExclusiveOutcome::Continue),
                module_node,
                module_exclusive,
                par("core_system", 2, move |_, blocks| {
                    core_runs.fetch_add(u64::from(blocks.end - blocks.start), Ordering::AcqRel);
                }),
                step_end("end"),
            ],
        });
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
        let slot = harness.install(GraphSpec {
            nodes: vec![
                excl("frontier", |_, _| ExclusiveOutcome::Continue),
                module_node,
                par("core_system", 1, move |_, _| {
                    core_runs.fetch_add(1, Ordering::AcqRel);
                }),
                step_end("end"),
            ],
        });
        let back = harness.lot(slot, Band::Frame, VersionBase(0), steps(2));
        assert_eq!(runs.load(Ordering::Acquire), 2 * 4);
        // The module stops (S3 sets it absent), then the graph without it does not bind.
        presence.set_absent();
        let compiled = match harness.scheduler.compile_graph(GraphSpec {
            nodes: vec![
                excl("frontier", |_, _| ExclusiveOutcome::Continue),
                NodeSpec::new("refuses", MODULE, NodeKind::Parallel(Box::new(Refuses))),
                step_end("end"),
            ],
        }) {
            Ok(compiled) => compiled,
            Err(error) => panic!("{error}"),
        };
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
        let compiled = match harness.scheduler.compile_graph(GraphSpec {
            nodes: vec![
                NodeSpec::new(
                    "needs_share",
                    MODULE,
                    NodeKind::Parallel(Box::new(NeedsShare {
                        share: None,
                        seen: Arc::clone(&seen),
                    })),
                ),
                step_end("end"),
            ],
        }) {
            Ok(compiled) => compiled,
            Err(error) => panic!("{error}"),
        };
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
        let slot = match harness.scheduler.reserve_graph_slot() {
            Ok(slot) => slot,
            Err(error) => panic!("{error}"),
        };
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
        let slot = harness.install(GraphSpec {
            nodes: vec![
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
        });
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
        let slot = harness.install(GraphSpec {
            nodes: vec![
                NodeSpec::new("loaded", MODULE, NodeKind::Milestone),
                excl("after", |_, _| ExclusiveOutcome::Finish),
            ],
        });
        let ticket = match harness.me.run_graph(slot, Band::Frame, VersionBase(0)) {
            Ok(ticket) => ticket,
            Err(error) => panic!("{error}"),
        };
        let started = Instant::now();
        while started.elapsed().as_millis() < 20 {
            harness.me.pump(NanoDuration(1_000));
        }
        assert!(
            !harness.me.is_done(ticket),
            "a milestone ended without its signal"
        );
        let rank = match harness.scheduler.graph_nodes(slot) {
            Ok(nodes) => nodes
                .iter()
                .find(|node| node.name == "loaded")
                .map(|node| node.rank),
            Err(error) => panic!("{error}"),
        };
        let Some(node) = rank else {
            panic!("no milestone");
        };
        assert!(
            harness
                .scheduler
                .signal_milestone(MilestoneRef { slot, node })
                .is_ok()
        );
        assert_eq!(harness.me.wait(ticket), Ok(WaitReport::Done));
    });
}

#[test]
fn a_run_armed_after_another_starts_at_its_end() {
    within(|| {
        let mut harness = Harness::new(&config(3), &one_level(4));
        let first_done = Arc::new(AtomicBool::new(false));
        let too_early = Arc::new(AtomicBool::new(false));
        let done = Arc::clone(&first_done);
        let first = harness.install(GraphSpec {
            nodes: vec![
                par("slow", 2, |_, _| {
                    std::thread::sleep(core::time::Duration::from_millis(10))
                }),
                excl("first_end", move |_, _| {
                    done.store(true, Ordering::Release);
                    ExclusiveOutcome::Finish
                }),
            ],
        });
        let seen = Arc::clone(&first_done);
        let early = Arc::clone(&too_early);
        let second = harness.install(GraphSpec {
            nodes: vec![excl("second", move |_, _| {
                if !seen.load(Ordering::Acquire) {
                    early.store(true, Ordering::Release);
                }
                ExclusiveOutcome::Finish
            })],
        });
        for _ in 0..20 {
            first_done.store(false, Ordering::Release);
            let ticket = match harness.me.run_graph(first, Band::Frame, VersionBase(0)) {
                Ok(ticket) => ticket,
                Err(error) => panic!("{error}"),
            };
            let after = match harness.me.run_graph_after(second, Band::Frame, ticket) {
                Ok(after) => after,
                Err(error) => panic!("{error}"),
            };
            assert_eq!(harness.me.wait(after), Ok(WaitReport::Done));
            assert!(harness.me.is_done(ticket));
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
                &one_level(u16::try_from(workers).unwrap_or(u16::MAX)),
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
        let slot = harness.install(GraphSpec {
            nodes: vec![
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
        });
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

/// A node whose drop is counted, with the thread it happens on.
struct Counted;

impl FrameTask for Counted {
    fn plan(&self, _: &PlanInput) -> WorkPlan {
        WorkPlan {
            blocks: 2,
            rows: None,
        }
    }

    fn run(&self, _: &TaskContext<'_>, _: Range<u32>) -> Result<(), TaskFault> {
        Ok(())
    }
}

impl Drop for Counted {
    fn drop(&mut self) {
        if std::thread::current()
            .name()
            .is_some_and(|name| name.starts_with("t3dd-frame"))
        {
            DROPPED_ON_FRAME_WORKER.store(true, Ordering::Release);
        }
        DROPPED.fetch_add(1, Ordering::AcqRel);
    }
}

#[test]
fn graph_reinstall_under_load() {
    within(|| {
        let mut harness = Harness::new(&config(3), &one_level(4));
        let spec = || GraphSpec {
            nodes: vec![
                NodeSpec::new("counted", MODULE, NodeKind::Parallel(Box::new(Counted))),
                step_end("end"),
            ],
        };
        let other = harness.install(GraphSpec {
            nodes: vec![par("other", 8, |_, _| {}), step_end("end")],
        });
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
        let started = Instant::now();
        while DROPPED.load(Ordering::Acquire) < INSTALLS {
            harness.me.pump(NanoDuration(10_000));
            std::thread::sleep(core::time::Duration::from_millis(1));
            assert!(
                started.elapsed() < LIMIT,
                "replaced graphs were never freed"
            );
        }
        assert_eq!(DROPPED.load(Ordering::Acquire), INSTALLS);
        assert!(!DROPPED_ON_FRAME_WORKER.load(Ordering::Acquire));
    });
}

#[test]
fn bound_batch_never_lost_and_a_small_inbox_refused() {
    within(|| {
        let mut config = config(3);
        config.attached_inbox_slots = 1;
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
        let slot = harness.install(GraphSpec {
            nodes: vec![par("free", 8, |_, _| {}), bound, step_end("end")],
        });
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
        // Its one place of inbox is kept: a second graph that binds a node there is refused.
        let mut again = par("bound_again", 1, |_, _| {});
        again.affinity = Some(me);
        let compiled = match harness
            .scheduler
            .compile_graph(GraphSpec { nodes: vec![again] })
        {
            Ok(compiled) => compiled,
            Err(error) => panic!("{error}"),
        };
        let Ok(bound) = compiled.bind(&mut ()) else {
            panic!("not bound");
        };
        let Ok(other) = harness.scheduler.reserve_graph_slot() else {
            panic!("no slot");
        };
        match harness.scheduler.install_graph(other, bound) {
            Err(refused) => assert_eq!(refused.error, GraphError::InboxTooSmall),
            Ok(()) => panic!("installed past the room of the inbox"),
        }
    });
}

#[test]
fn zero_worker_threads_run_a_graph_on_the_caller() {
    within(|| {
        let mut harness = Harness::with_provider(&config(0), &one_level(1), Box::new(NoThreads));
        let Some(me) = harness.me.id() else {
            panic!("the test thread runs tasks");
        };
        let elsewhere = counter();
        let (left, right) = (Arc::clone(&elsewhere), Arc::clone(&elsewhere));
        let slot = harness.install(GraphSpec {
            nodes: vec![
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
        });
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
        let slot = harness.install(GraphSpec { nodes });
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
        let slot = harness.install(GraphSpec {
            nodes: vec![
                system("first", &first),
                NodeSpec::new(
                    "failing",
                    MODULE,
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
        });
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
        let slot = harness.install(GraphSpec {
            nodes: vec![
                frontier,
                par("system", 4, move |_, _| {
                    later.fetch_add(1, Ordering::AcqRel);
                }),
                step_end("end"),
            ],
        });
        let mut back = harness.lot(slot, Band::Frame, VersionBase(0), steps(10));
        // The run stops in order: failed with the node and the code, the input given back,
        // nothing after the panic played, no step armed again.
        assert_eq!(
            back.outcome,
            RunOutcome::Failed {
                node: "frontier",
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
        let slot = harness.install(GraphSpec {
            nodes: vec![
                NodeSpec::new(
                    "failing",
                    MODULE,
                    NodeKind::Parallel(Box::new(Panics {
                        at_step: 2,
                        held: Arc::new(AtomicRefCell::new(0)),
                        ran: counter(),
                        step: Arc::clone(&step),
                    })),
                ),
                NodeSpec::new(
                    "end",
                    MODULE,
                    NodeKind::Exclusive(Box::new(Excl(Box::new(move |_, input| {
                        let track = track(input);
                        track.step += 1;
                        seen.store(track.step, Ordering::Release);
                        if track.step < track.until {
                            ExclusiveOutcome::RepeatStep
                        } else {
                            ExclusiveOutcome::Finish
                        }
                    })))),
                ),
            ],
        });
        let back = harness.lot(slot, Band::Frame, VersionBase(0), steps(10));
        assert_eq!(
            back.outcome,
            RunOutcome::Failed {
                node: "failing",
                code: graph_codes::NODE_PANICKED
            }
        );
        assert!(harness.scheduler.suspended_systems().is_empty());
    });
}
