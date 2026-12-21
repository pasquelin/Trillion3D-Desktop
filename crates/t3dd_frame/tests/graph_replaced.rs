//! The graph of the image of an output stage replaced by its module while the conductor runs
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/008-api-publique.md` F1): deposited on the board from any thread, taken when
//! the load of the main track is home, exchanged between two images of the stage; the refusals,
//! put off or for good; the last graph of a lease, the lease dropped, the close; where the graph
//! replaced falls; what `frame.status` and the event say; and an exchange that allocates nothing.
//! The cycles are led by hand at instants given.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the scheduler, the conductor, the graphs and the probes of images, not the scripts of service"
)]
mod l2_common;

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{Lift, TEST_MODULE, allocations_of, held_while, name_key};
use t3dd_base::{HasErrorCode, NanoDuration, Nanos, Rate};
use t3dd_command::test_support::{listen, result_at_once, test_registry};
use t3dd_command::{Registry, SourceId};
use t3dd_frame::clock::StepMode;
use t3dd_frame::commands::{FRAME_SET, FrameStatus, FrameStatusCommand, StatusBoard};
use t3dd_frame::conductor::{
    ConductorDrive, FrameConductor, FrameSettings, GraphState, ImageReport, ImageRequest, LotKind,
    NoServices, OutputBoard, OutputId, OutputStage, ParkWaiter, StageLease, StageRequest,
    StageState, WakeHandle, codes,
};
use t3dd_frame::settings::{FrameOutputSettings, OutputBoardSettings};
use t3dd_frame::test_support::OnDemandStage;
use t3dd_settings::PublishedCopies;
use t3dd_tasks::test_support::{
    WorkerRole, bound, current_worker_role, exclusive_node, install_bound, reserved_slot,
};
use t3dd_tasks::{
    AttachedRole, Band, BoundGraph, CoreOccupancy, ExclusiveOutcome, GraphSpec, InstallRefused,
    Scheduler, SchedulerConfig, TaskTraits, graph_codes,
};

use l2_common::{
    ImageProbe, MS, Probe, Rig, config, graph_of, image_graph, images_made, start_scheduler,
    wait_for, wakes, within,
};

/// The bound of the graphs retired of the scheduler of the test that fills their list: enough for
/// the slots of the test, few enough to fill at once.
const RETIRED_MOST: u32 = 8;

/// A stage drawn only when the system asks it, never while it is hidden: a window reduced.
struct Hidden {
    stage: OnDemandStage,
    shown: Arc<AtomicBool>,
}

impl OutputStage for Hidden {
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest> {
        self.shown
            .load(Ordering::Acquire)
            .then(|| self.stage.image_due(now))
            .flatten()
    }

    fn next_due(&self) -> Option<Nanos> {
        self.shown
            .load(Ordering::Acquire)
            .then(|| self.stage.next_due())
            .flatten()
    }

    fn rate(&self) -> Option<Rate> {
        self.stage.rate()
    }

    fn image_done(&mut self, report: &ImageReport, copies: &PublishedCopies) {
        self.stage.image_done(report, copies);
    }

    fn system_image_requested(&mut self) {
        self.stage.system_image_requested();
    }
}

/// Says on which thread it falls: held by the nodes of a graph, it falls with it.
struct Falls {
    on: Arc<Mutex<Option<Option<WorkerRole>>>>,
}

impl Drop for Falls {
    fn drop(&mut self) {
        *self.on.locked() = Some(current_worker_role());
    }
}

/// A graph of an image whose node holds `held`, which falls with the graph.
fn graph_holding<T: Send + Sync + 'static>(scheduler: &Scheduler, held: T) -> BoundGraph {
    graph_of(scheduler, "test.holding", move |_, _| {
        let _ = &held;
        Ok(ExclusiveOutcome::Finish)
    })
}

/// A probe of images, and a graph whose images it records.
fn probed(scheduler: &Scheduler) -> (Arc<ImageProbe>, BoundGraph) {
    let probe = Arc::new(ImageProbe::default());
    let graph = image_graph(scheduler, &probe);
    (probe, graph)
}

/// Deposits `stage` under `name`, its images drawn by `graph`, and settles at `now`: its lease and
/// its place.
fn stage_added(
    rig: &mut Rig,
    name: &str,
    stage: impl OutputStage + 'static,
    graph: BoundGraph,
    now: Nanos,
) -> (StageLease, OutputId) {
    let request = StageRequest {
        name: name_key(name),
        stage: Box::new(stage),
        graph,
    };
    let Ok(mut lease) = rig.conductor.output_board().add_stage(request) else {
        panic!("the request of {name} came back");
    };
    rig.settle(now);
    let StageState::Added { output, .. } = lease.state() else {
        panic!("the stage {name} was not added");
    };
    (lease, output)
}

/// Deposits `graph` for the stage of `lease`: the test fails here when it comes back.
#[track_caller]
fn replace(board: &OutputBoard, lease: &StageLease, graph: BoundGraph) {
    assert!(
        board.replace_graph(lease, graph).is_ok(),
        "the graph came back"
    );
}

/// Asks an image of `output` as the system does, then settles at `now`.
fn draw(rig: &mut Rig, output: OutputId, now: Nanos) {
    rig.conductor.image_requests().request(output);
    rig.settle(now);
}

/// An image of `output` out, held by `probe`: the guard that lets it go.
fn image_held<'p>(rig: &mut Rig, output: OutputId, probe: &'p ImageProbe, now: Nanos) -> Lift<'p> {
    let drawn = probe.images_count();
    let held = Lift::holding(&probe.hold);
    rig.conductor.image_requests().request(output);
    rig.cycle(now);
    wait_for("an image out", || probe.images_count() == drawn + 1);
    held
}

/// `n` milliseconds after `start`.
fn after(start: Nanos, n: u64) -> Nanos {
    start.saturating_add(NanoDuration(n * MS))
}

/// A rig on a board of `settings`, its scheduler of `config`: the board made before the conductor,
/// as a host makes it.
fn rig_on(config: &SchedulerConfig, settings: &OutputBoardSettings) -> Rig {
    let scheduler = start_scheduler(config);
    let handle = WakeHandle::of_current_thread();
    let board = OutputBoard::new(handle.clone(), scheduler.clock(), 1, settings);
    let attached = scheduler
        .attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)
        .unwrap_or_else(|error| panic!("the conductor was not attached: {error}"));
    let frame = FrameSettings::default();
    let waiter = ParkWaiter::woken_by(
        handle,
        scheduler.clock(),
        NanoDuration(0),
        wakes(frame.wait_precision_window),
    );
    let conductor = FrameConductor::with_output_board(
        &frame,
        Box::new(waiter),
        attached,
        &scheduler,
        ConductorDrive::Owned,
        board,
    )
    .unwrap_or_else(|error| panic!("the conductor did not start: {error}"));
    Rig {
        conductor,
        scheduler,
        services: NoServices,
    }
}

/// The settings of a board that holds one graph in flight.
fn one_graph() -> OutputBoardSettings {
    OutputBoardSettings {
        graph_requests_max: 1,
        ..OutputBoardSettings::default()
    }
}

/// The registry of the commands `frame.*`, the board of the state of the conductor of `rig` read
/// by it.
fn watched(rig: &mut Rig) -> Registry {
    let (status, reader) = StatusBoard::new();
    rig.conductor.set_status_board(Some(Box::new(status)));
    test_registry(
        &[&FRAME_SET],
        vec![Box::new(reader), Box::new(rig.conductor.output_board())],
    )
    .unwrap_or_else(|said| panic!("{said}"))
}

/// What `frame.status` answers now.
fn status(registry: &Registry) -> FrameStatus {
    result_at_once(registry, FrameStatusCommand::NAME, "{}")
}

/// The graphs of `frame.status`: refused, cancelled, in flight, their bound.
fn graph_requests(registry: &Registry) -> (u64, u64, u32, u32) {
    let tallies = status(registry).conductor.tallies;
    (
        tallies.graph_requests_refused,
        tallies.graph_requests_cancelled,
        tallies.graph_requests_in_flight,
        tallies.graph_requests_max,
    )
}

#[test]
fn a_replaced_graph_takes_over_once_its_image_is_home() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let start = rig.conductor.time();
        let (old, graph) = probed(&rig.scheduler);
        let (mut lease, output) =
            stage_added(&mut rig, "window", OnDemandStage::new(), graph, start);
        assert_eq!(lease.graph_state(), GraphState::Idle, "none deposited");
        let held = image_held(&mut rig, output, &old, after(start, 1));
        // From another thread, the image out.
        let (new, graph) = probed(&rig.scheduler);
        std::thread::scope(|scope| {
            scope.spawn(|| replace(&board, &lease, graph));
        });
        for ms in 2..6 {
            rig.cycle(after(start, ms));
        }
        assert_eq!(lease.graph_state(), GraphState::Waiting);
        assert_eq!(new.images_count(), 0, "the image out ends with its graph");
        let (awaited, _) = rig.conductor.wakes_awaited(Some(after(start, 1_000)));
        assert!(
            awaited.contains(LotKind::Image),
            "the return of the image wakes the conductor for the exchange"
        );
        drop(held);
        rig.settle(after(start, 6));
        assert_eq!(lease.graph_state(), GraphState::InForce);
        assert_eq!(lease.graph_state(), GraphState::Idle, "read once");
        assert_eq!(
            (old.images_count(), new.images_count()),
            (1, 1),
            "the image after is of the new graph"
        );
        assert_eq!(
            rig.conductor.output_images(output),
            Some((2, 0)),
            "no image refused"
        );
        assert_eq!(
            rig.conductor.status().events.graph_swaps_put_off,
            0,
            "never tried with the image out"
        );
    });
}

#[test]
fn replace_allocates_nothing_on_the_image() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let events = Arc::new(
            test_registry(&[&FRAME_SET], Vec::new()).unwrap_or_else(|said| panic!("{said}")),
        );
        assert!(board.send_events_to(Arc::clone(&events)));
        let start = rig.conductor.time();
        let quiet = |name| graph_of(&rig.scheduler, name, |_, _| Ok(ExclusiveOutcome::Finish));
        // The names of the nodes of both graphs are of this test alone: new to the process.
        let graphs = [
            quiet("test.replaced.first"),
            quiet("test.replaced.warm"),
            quiet("test.replaced.fresh"),
        ];
        let [first, warm, fresh] = graphs;
        let (mut lease, output) =
            stage_added(&mut rig, "window", OnDemandStage::new(), first, start);
        // Warmed: images, and one exchange.
        for ms in 1..20 {
            draw(&mut rig, output, after(start, ms));
        }
        replace(&board, &lease, warm);
        rig.settle(after(start, 20));
        assert_eq!(lease.graph_state(), GraphState::InForce);
        replace(&board, &lease, fresh);
        let images = images_made(&rig, output);
        let allocations = allocations_of!(|| {
            // The cycle that exchanges, the image it asks, then one more.
            rig.settle(after(start, 21));
            draw(&mut rig, output, after(start, 22));
        });
        assert_eq!(lease.graph_state(), GraphState::InForce);
        assert_eq!(images_made(&rig, output), images + 2, "both images left");
        assert_eq!(
            allocations, 0,
            "allocations of the conductor for an exchange and the image after"
        );
    });
}

#[test]
fn a_graph_is_taken_at_the_return_of_the_main_lot() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let held = Arc::new(AtomicBool::new(false));
        let service = {
            let held = Arc::clone(&held);
            graph_of(&rig.scheduler, "test.held_service", move |_, _| {
                held_while(&held);
                Ok(ExclusiveOutcome::Finish)
            })
        };
        let track = rig.add_track_with(
            l2_common::spec("replaced.main", Rate::whole(120), StepMode::Fixed, true),
            &Arc::new(Probe::default()),
            service,
            Vec::new(),
        );
        let start = rig.conductor.time();
        let (old, graph) = probed(&rig.scheduler);
        let (mut lease, output) =
            stage_added(&mut rig, "window", OnDemandStage::new(), graph, start);
        let release = Lift::holding(&held);
        rig.ask_service(track);
        rig.cycle(after(start, 1));
        assert_eq!(rig.conductor.in_flight(), 1, "the lot of service out");
        let (new, graph) = probed(&rig.scheduler);
        replace(&board, &lease, graph);
        for ms in 2..5 {
            let drawn = old.done.load(Ordering::Acquire);
            rig.conductor.image_requests().request(output);
            rig.cycle(after(start, ms));
            wait_for("the graph before draws", || {
                old.done.load(Ordering::Acquire) > drawn || new.images_count() > 0
            });
            // Its image home at the next cycle: the stage is free for the next.
            wait_for("its image home", || rig.conductor.lots_back() > 0);
            rig.cycle(after(start, ms));
        }
        assert_eq!(new.images_count(), 0, "not taken while the lot is out");
        assert_eq!(lease.graph_state(), GraphState::Waiting);
        drop(release);
        rig.settle(after(start, 5));
        assert_eq!(lease.graph_state(), GraphState::InForce);
        assert_eq!(new.images_count(), 1, "it draws once taken");
    });
}

#[test]
fn a_replaced_graph_draws_one_image_at_rest() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let start = rig.conductor.time();
        let (old, graph) = probed(&rig.scheduler);
        let stage = OnDemandStage::new();
        let calls = stage.calls();
        let (lease, _) = stage_added(&mut rig, "window", stage, graph, start);
        for ms in 1..5 {
            rig.settle(after(start, ms));
        }
        assert_eq!(old.images_count(), 0, "the scene still, nothing drawn");
        let (new, graph) = probed(&rig.scheduler);
        replace(&board, &lease, graph);
        for ms in 5..20 {
            rig.settle(after(start, ms));
        }
        assert_eq!(new.images_count(), 1, "one image, one alone");
        assert_eq!(calls.load(Ordering::Acquire), 1, "asked once");
        assert_eq!(old.images_count(), 0);
    });
}

#[test]
fn a_hidden_stage_takes_its_graph_without_an_image() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let start = rig.conductor.time();
        let shown = Arc::new(AtomicBool::new(false));
        let stage = Hidden {
            stage: OnDemandStage::new(),
            shown: Arc::clone(&shown),
        };
        let (old, graph) = probed(&rig.scheduler);
        let (mut lease, _) = stage_added(&mut rig, "window", stage, graph, start);
        let (new, graph) = probed(&rig.scheduler);
        replace(&board, &lease, graph);
        for ms in 1..5 {
            rig.settle(after(start, ms));
        }
        assert_eq!(lease.graph_state(), GraphState::InForce, "hidden or not");
        assert_eq!((old.images_count(), new.images_count()), (0, 0));
        wait_for("the graph before given back", || {
            Arc::strong_count(&old) == 1
        });
        shown.store(true, Ordering::Release);
        rig.settle(after(start, 5));
        assert_eq!(
            (old.images_count(), new.images_count()),
            (0, 1),
            "shown again, it draws by the new graph"
        );
    });
}

#[test]
fn the_last_of_two_graphs_wins() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let registry = watched(&mut rig);
        let start = rig.conductor.time();
        let (old, graph) = probed(&rig.scheduler);
        let (mut lease, output) =
            stage_added(&mut rig, "window", OnDemandStage::new(), graph, start);
        // The first taken by the conductor, waiting for the image, then the second deposited.
        let held = image_held(&mut rig, output, &old, after(start, 1));
        let (first, graph) = probed(&rig.scheduler);
        replace(&board, &lease, graph);
        rig.cycle(after(start, 2));
        let (second, graph) = probed(&rig.scheduler);
        replace(&board, &lease, graph);
        rig.cycle(after(start, 3));
        assert_eq!(lease.graph_state(), GraphState::Waiting);
        drop(held);
        rig.settle(after(start, 4));
        assert_eq!(lease.graph_state(), GraphState::InForce);
        assert_eq!((first.images_count(), second.images_count()), (0, 1));
        // Both deposited before the conductor takes any.
        let (third, graph) = probed(&rig.scheduler);
        replace(&board, &lease, graph);
        let (last, graph) = probed(&rig.scheduler);
        replace(&board, &lease, graph);
        rig.settle(after(start, 5));
        assert_eq!(lease.graph_state(), GraphState::InForce);
        assert_eq!((third.images_count(), last.images_count()), (0, 1));
        wait_for("the graphs given up fell", || {
            Arc::strong_count(&first) == 1 && Arc::strong_count(&third) == 1
        });
        rig.cycle(after(start, 6));
        assert_eq!(
            graph_requests(&registry),
            (0, 2, 0, OutputBoardSettings::default().graph_requests_max),
            "two let go, no case lost"
        );
    });
}

#[test]
fn a_refused_graph_leaves_the_one_before() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let start = rig.conductor.time();
        let (old, graph) = probed(&rig.scheduler);
        let (mut lease, output) =
            stage_added(&mut rig, "window", OnDemandStage::new(), graph, start);
        // A node bound to an attached thread that left: refused at its installation.
        let gone = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    rig.scheduler
                        .attach_current_thread(
                            AttachedRole::Participant("test.gone"),
                            CoreOccupancy::Sleeping,
                        )
                        .ok()
                        .and_then(|attached| attached.id())
                })
                .join()
        });
        let Ok(Some(gone)) = gone else {
            panic!("an attached thread had a place");
        };
        let kept = Arc::new(());
        let held = Arc::clone(&kept);
        let mut node = exclusive_node("test.unplaced", TEST_MODULE, move |_, _| {
            let _ = &held;
            Ok(ExclusiveOutcome::Finish)
        });
        node.affinity = Some(gone);
        let refused = bound(&rig.scheduler, GraphSpec::new("test.unplaced", vec![node]));
        replace(&board, &lease, refused);
        rig.settle(after(start, 1));
        assert_eq!(
            lease.graph_state(),
            GraphState::Refused(graph_codes::INBOX_TOO_SMALL)
        );
        assert_eq!(old.images_count(), 0, "no image asked for a refusal");
        draw(&mut rig, output, after(start, 2));
        assert_eq!(old.images_count(), 1, "the graph before draws");
        assert_eq!(rig.conductor.output_images(output), Some((1, 0)));
        wait_for("the graph refused fell", || Arc::strong_count(&kept) == 1);
    });
}

#[test]
fn a_graph_put_off_is_tried_again_at_rest() {
    within(|| {
        let mut config = config(2, None);
        config.graph.graphs_limit = RETIRED_MOST;
        let mut rig = rig_on(&config, &OutputBoardSettings::default());
        let board = rig.conductor.output_board();
        let start = rig.conductor.time();
        let (old, graph) = probed(&rig.scheduler);
        let (mut lease, output) =
            stage_added(&mut rig, "window", OnDemandStage::new(), graph, start);
        // The one worker of service held: nothing frees the graphs retired, whose list fills.
        let hold = Arc::new(AtomicBool::new(false));
        let release = Lift::holding(&hold);
        let (busy, held) = (Arc::new(AtomicBool::new(false)), Arc::clone(&hold));
        let taken = Arc::clone(&busy);
        let holding = rig.scheduler.spawn_boxed(
            Band::Service,
            TaskTraits::default(),
            Box::new(move |_| {
                taken.store(true, Ordering::Release);
                held_while(&held);
            }),
        );
        assert!(holding.is_ok(), "the task that holds the service");
        wait_for("the worker of service held", || {
            busy.load(Ordering::Acquire)
        });
        let spare = reserved_slot(&rig.scheduler);
        install_bound(&rig.scheduler, spare, graph_holding(&rig.scheduler, ()));
        let mut full = false;
        for _ in 0..=RETIRED_MOST {
            full = match rig
                .scheduler
                .install_graph(spare, graph_holding(&rig.scheduler, ()))
            {
                Ok(()) => false,
                Err(InstallRefused { error, .. }) => {
                    assert_eq!(error.code(), graph_codes::GRAPH_RETIRED_FULL);
                    true
                }
            };
        }
        assert!(full, "the list of the graphs retired is full");
        let (new, graph) = probed(&rig.scheduler);
        replace(&board, &lease, graph);
        let mut now = after(start, 1);
        let report = rig.cycle(now);
        assert_eq!(lease.graph_state(), GraphState::Waiting);
        assert_eq!(rig.conductor.status().events.graph_swaps_put_off, 1);
        let retry = u64::from(FrameOutputSettings::GRAPH_RETRY_MS_DEFAULT);
        assert_eq!(
            report.deadline,
            Some(now.saturating_add(NanoDuration::from_millis(retry))),
            "at rest, it wakes to try again"
        );
        // The graph before draws meanwhile.
        draw(&mut rig, output, now);
        assert_eq!((old.images_count(), new.images_count()), (1, 0));
        drop(release);
        // Led by its own deadlines alone, as its loop at rest is.
        wait_for("the exchange", || {
            let report = rig.cycle(now);
            if lease.graph_state() == GraphState::InForce {
                return true;
            }
            now = report
                .deadline
                .unwrap_or_else(|| panic!("a graph put off without a deadline"));
            false
        });
        rig.settle(now);
        assert_eq!((old.images_count(), new.images_count()), (1, 1));
    });
}

#[test]
fn a_failed_image_of_a_new_graph_keeps_it_until_the_module_replaces_it() {
    within(|| {
        // One graph in flight: a case not given back refuses the second deposit.
        let mut rig = rig_on(&config(2, None), &one_graph());
        let board = rig.conductor.output_board();
        let registry = watched(&mut rig);
        let start = rig.conductor.time();
        let (old, graph) = probed(&rig.scheduler);
        let (mut lease, output) =
            stage_added(&mut rig, "window", OnDemandStage::new(), graph, start);
        let (failing, graph) = probed(&rig.scheduler);
        failing.fail.store(true, Ordering::Release);
        replace(&board, &lease, graph);
        rig.settle(after(start, 1));
        assert_eq!(lease.graph_state(), GraphState::InForce);
        assert_eq!(status(&registry).conductor.image_lots_failed, 1, "said");
        draw(&mut rig, output, after(start, 2));
        assert_eq!(
            (old.images_count(), failing.images_count()),
            (0, 2),
            "the conductor never puts the graph before back by itself"
        );
        // The module puts its form before back.
        replace(&board, &lease, image_graph(&rig.scheduler, &old));
        rig.settle(after(start, 3));
        assert_eq!(lease.graph_state(), GraphState::InForce);
        assert_eq!((old.images_count(), failing.images_count()), (1, 2));
    });
}

#[test]
fn a_dropped_lease_lets_its_graph_go() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let registry = watched(&mut rig);
        let start = rig.conductor.time();
        // In the queue.
        let (_, graph) = probed(&rig.scheduler);
        let (lease, _) = stage_added(&mut rig, "queued", OnDemandStage::new(), graph, start);
        let queued = Arc::new(());
        replace(
            &board,
            &lease,
            graph_holding(&rig.scheduler, Arc::clone(&queued)),
        );
        drop(lease);
        rig.settle(after(start, 1));
        assert_eq!(rig.conductor.stage_count(), 0, "the stage left");
        wait_for("the graph in the queue fell", || {
            Arc::strong_count(&queued) == 1
        });
        assert_eq!(graph_requests(&registry).2, 0, "its case free");
        // Taken, the image out.
        let (old, graph) = probed(&rig.scheduler);
        let (lease, output) = stage_added(
            &mut rig,
            "taken",
            OnDemandStage::new(),
            graph,
            after(start, 2),
        );
        let held = image_held(&mut rig, output, &old, after(start, 3));
        let taken = Arc::new(());
        replace(
            &board,
            &lease,
            graph_holding(&rig.scheduler, Arc::clone(&taken)),
        );
        rig.cycle(after(start, 4));
        drop(lease);
        rig.cycle(after(start, 5));
        assert_eq!(
            rig.conductor.stage_count(),
            1,
            "kept while its image is out"
        );
        drop(held);
        rig.settle(after(start, 6));
        assert_eq!(rig.conductor.stage_count(), 0, "the stage left");
        wait_for("the graph taken fell", || Arc::strong_count(&taken) == 1);
        assert_eq!(graph_requests(&registry).2, 0, "its case free");
    });
}

#[test]
fn a_closed_conductor_refuses_the_graphs_that_wait() {
    within(|| {
        for closed in [true, false] {
            let mut rig = Rig::new(2, &FrameSettings::default());
            let board = rig.conductor.output_board();
            let start = rig.conductor.time();
            let (old, graph) = probed(&rig.scheduler);
            let (mut taken, output) =
                stage_added(&mut rig, "taken", OnDemandStage::new(), graph, start);
            let (_, graph) = probed(&rig.scheduler);
            let (mut queued, _) =
                stage_added(&mut rig, "queued", OnDemandStage::new(), graph, start);
            let held = image_held(&mut rig, output, &old, after(start, 1));
            replace(&board, &taken, graph_holding(&rig.scheduler, ()));
            rig.cycle(after(start, 2));
            replace(&board, &queued, graph_holding(&rig.scheduler, ()));
            drop(held);
            let late = graph_holding(&rig.scheduler, ());
            let Rig {
                conductor,
                scheduler,
                mut services,
            } = rig;
            if closed {
                let _ = conductor
                    .close(&scheduler, &mut services)
                    .unwrap_or_else(|error| panic!("{error}"));
            } else {
                drop(conductor);
            }
            let refused = GraphState::Refused(codes::CONDUCTOR_CLOSED);
            assert_eq!(taken.graph_state(), refused, "taken, closed: {closed}");
            assert_eq!(
                queued.graph_state(),
                refused,
                "in the queue, closed: {closed}"
            );
            assert!(
                board.replace_graph(&queued, late).is_err(),
                "a deposit after comes back"
            );
        }
    });
}

#[test]
fn a_full_desk_gives_the_graph_back() {
    within(|| {
        let mut rig = rig_on(&config(2, None), &one_graph());
        let board = rig.conductor.output_board();
        let registry = watched(&mut rig);
        let start = rig.conductor.time();
        let quiet = |rig: &Rig| graph_holding(&rig.scheduler, ());
        let graph = quiet(&rig);
        let (mut first, _) = stage_added(&mut rig, "first", OnDemandStage::new(), graph, start);
        let graph = quiet(&rig);
        let (mut second, _) = stage_added(&mut rig, "second", OnDemandStage::new(), graph, start);
        replace(&board, &first, quiet(&rig));
        let (probe, graph) = probed(&rig.scheduler);
        let Err(graph) = board.replace_graph(&second, graph) else {
            panic!("a second graph in flight passed the bound of one");
        };
        rig.settle(after(start, 1));
        assert_eq!(
            graph_requests(&registry),
            (1, 0, 1, 1),
            "refused, counted; the first in flight, its answer not read"
        );
        assert_eq!(second.graph_state(), GraphState::Idle);
        assert_eq!(first.graph_state(), GraphState::InForce);
        // Whole: deposited again, it draws.
        replace(&board, &second, graph);
        rig.settle(after(start, 2));
        assert_eq!(second.graph_state(), GraphState::InForce);
        assert_eq!(probe.images_count(), 1);
        // A stage not added yet, and a lease of another board: the graph comes back, counted.
        let request = StageRequest {
            name: name_key("third"),
            stage: Box::new(OnDemandStage::new()),
            graph: quiet(&rig),
        };
        let Ok(third) = board.add_stage(request) else {
            panic!("the request of a stage came back");
        };
        assert!(board.replace_graph(&third, quiet(&rig)).is_err());
        let other = OutputBoard::new(
            WakeHandle::of_current_thread(),
            rig.scheduler.clock(),
            1,
            &OutputBoardSettings::default(),
        );
        assert!(other.replace_graph(&first, quiet(&rig)).is_err());
        rig.settle(after(start, 3));
        assert_eq!(graph_requests(&registry), (2, 0, 0, 1));
    });
}

#[test]
fn the_graph_replaced_falls_off_the_conductor() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let start = rig.conductor.time();
        let on = Arc::new(Mutex::new(None));
        let graph = graph_holding(
            &rig.scheduler,
            Falls {
                on: Arc::clone(&on),
            },
        );
        let (mut lease, output) =
            stage_added(&mut rig, "window", OnDemandStage::new(), graph, start);
        // Drawn once: the workers of the frame hold it in their caches.
        draw(&mut rig, output, after(start, 1));
        replace(&board, &lease, graph_holding(&rig.scheduler, ()));
        rig.settle(after(start, 2));
        assert_eq!(lease.graph_state(), GraphState::InForce);
        wait_for("the graph replaced fell", || on.locked().is_some());
        let role = on.locked().flatten();
        assert!(
            role.is_some_and(WorkerRole::of_service_family),
            "on a worker of service, not on {role:?}"
        );
    });
}

#[test]
fn a_replaced_graph_is_said() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let registry = watched(&mut rig);
        let events = Arc::new(
            test_registry(&[&FRAME_SET], Vec::new()).unwrap_or_else(|said| panic!("{said}")),
        );
        assert!(board.send_events_to(Arc::clone(&events)));
        let (topics, mut sorter) =
            listen(&events, &["frame.output_graph_replaced"], SourceId::live(7))
                .unwrap_or_else(|said| panic!("{said}"));
        let mut said = || -> Vec<t3dd_command::EventPayload> {
            events.sort_events(&mut sorter);
            events
                .read_events(&topics, 0, usize::MAX)
                .events
                .iter()
                .map(|event| event.payload)
                .collect()
        };
        // What `frame.status` says of the one stage: its exchanges, a graph that waits.
        let exchanges = || {
            let outputs = status(&registry).outputs;
            assert_eq!(outputs.len(), 1);
            (
                outputs[0].place.graphs_replaced,
                outputs[0].place.graph_waiting,
            )
        };
        let start = rig.conductor.time();
        let (old, graph) = probed(&rig.scheduler);
        let (lease, output) = stage_added(&mut rig, "window", OnDemandStage::new(), graph, start);
        assert_eq!(exchanges(), (0, false));
        let held = image_held(&mut rig, output, &old, after(start, 1));
        let (new, graph) = probed(&rig.scheduler);
        replace(&board, &lease, graph);
        rig.cycle(after(start, 2));
        assert_eq!(exchanges(), (0, true), "taken, its image out");
        assert!(said().is_empty(), "nothing said before the exchange");
        drop(held);
        rig.settle(after(start, 3));
        assert_eq!(exchanges(), (1, false));
        let first = new.images.locked().first().map(|image| image.image);
        let Some(first) = first else {
            panic!("the new graph drew");
        };
        // Its place 0, its generation 0, its first exchange, the first image of the new graph.
        assert_eq!(said(), [[u64::from(output.to_raw()), 0, 1, first, 0, 0]]);
        assert_eq!(
            graph_requests(&registry),
            (0, 0, 1, OutputBoardSettings::default().graph_requests_max),
            "its answer not read yet"
        );
        assert_eq!(rig.conductor.status().events.graph_swaps_put_off, 0);
    });
}
