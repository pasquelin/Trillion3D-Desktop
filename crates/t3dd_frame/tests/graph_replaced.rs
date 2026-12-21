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

#[path = "l2_common/board.rs"]
mod board;

use core::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::{Lift, allocations_of, held_while};
use t3dd_base::{HasErrorCode, NanoDuration, Nanos, Rate};
use t3dd_command::Registry;
use t3dd_frame::clock::StepMode;
use t3dd_frame::conductor::{
    ConductorDrive, FrameSettings, GraphState, ImageReport, ImageRequest, LotKind, OutputBoard,
    OutputId, OutputStage, StageLease, WakeHandle, codes,
};
use t3dd_frame::settings::{FrameOutputSettings, OutputBoardSettings};
use t3dd_frame::test_support::OnDemandStage;
use t3dd_settings::PublishedCopies;
use t3dd_tasks::test_support::{WorkerRole, current_worker_role, install_bound, reserved_slot};
use t3dd_tasks::{
    Band, BoundGraph, ExclusiveOutcome, InstallRefused, Scheduler, TaskTraits, graph_codes,
};

use board::{
    added, asked, board_rig, close, deposit, events_of, events_sent, gone_thread, held_service,
    payloads_of, quiet_graph, status, unplaced_graph, watched,
};
use l2_common::{
    ImageProbe, MS, Probe, Rig, config, graph_of, image_graph, images_made, wait_for, within,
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
    let mut lease = deposit(&rig.conductor.output_board(), asked(name, stage, graph));
    rig.settle(now);
    let (output, _) = added(&mut lease);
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

/// The settings of a board that holds one graph in flight.
fn one_graph() -> OutputBoardSettings {
    OutputBoardSettings {
        graph_requests_max: 1,
        ..OutputBoardSettings::default()
    }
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
        let _events = events_sent(&board);
        let start = rig.conductor.time();
        let quiet = |name| graph_of(&rig.scheduler, name, |_, _| Ok(ExclusiveOutcome::Finish));
        // The names of the nodes of both graphs are of this test alone: new to the process.
        let [first, warm, fresh] = [
            "test.replaced.first",
            "test.replaced.warm",
            "test.replaced.fresh",
        ]
        .map(quiet);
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
        let service = held_service(&rig.scheduler, &held);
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
        let registry = watched(&mut rig, &board);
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
fn a_graph_taken_then_let_go_never_draws() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let registry = watched(&mut rig, &board);
        let held = Arc::new(AtomicBool::new(false));
        let service = held_service(&rig.scheduler, &held);
        let track = rig.add_track_with(
            l2_common::spec("replaced.let_go", Rate::whole(120), StepMode::Fixed, true),
            &Arc::new(Probe::default()),
            service,
            Vec::new(),
        );
        let start = rig.conductor.time();
        let (old, graph) = probed(&rig.scheduler);
        let (mut lease, output) =
            stage_added(&mut rig, "window", OnDemandStage::new(), graph, start);
        // The first taken by the conductor, waiting for the image out.
        let image = image_held(&mut rig, output, &old, after(start, 1));
        let (first, graph) = probed(&rig.scheduler);
        replace(&board, &lease, graph);
        rig.cycle(after(start, 2));
        assert!(status(&registry).outputs[0].place.graph_waiting, "taken");
        // The second deposited while the main lot is out: it stays in the queue, the first let go.
        let release = Lift::holding(&held);
        rig.ask_service(track);
        rig.cycle(after(start, 3));
        assert_eq!(
            rig.conductor.in_flight(),
            2,
            "the image and the lot of service out"
        );
        let (second, graph) = probed(&rig.scheduler);
        replace(&board, &lease, graph);
        drop(image);
        wait_for("the image home", || rig.conductor.lots_back() > 0);
        rig.conductor.image_requests().request(output);
        rig.cycle(after(start, 4));
        wait_for("an image after", || {
            old.images_count() == 2 || first.images_count() > 0
        });
        assert_eq!(first.images_count(), 0, "let go, it never draws");
        assert_eq!(lease.graph_state(), GraphState::Waiting, "the second waits");
        drop(release);
        rig.settle(after(start, 5));
        assert_eq!(lease.graph_state(), GraphState::InForce);
        assert_eq!((first.images_count(), second.images_count()), (0, 1));
        rig.cycle(after(start, 6));
        assert_eq!(
            graph_requests(&registry),
            (0, 1, 0, OutputBoardSettings::default().graph_requests_max),
            "one let go, no case lost"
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
        let gone = gone_thread(&rig.scheduler);
        let kept = Arc::new(());
        let held = Arc::clone(&kept);
        let refused = unplaced_graph(&rig.scheduler, gone, move |_, _| {
            let _ = &held;
            Ok(ExclusiveOutcome::Finish)
        });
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
        let (mut rig, board) = board_rig(
            &config,
            &OutputBoardSettings::default(),
            ConductorDrive::Owned,
        );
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
        install_bound(&rig.scheduler, spare, quiet_graph(&rig.scheduler));
        let mut full = false;
        for _ in 0..=RETIRED_MOST {
            full = match rig
                .scheduler
                .install_graph(spare, quiet_graph(&rig.scheduler))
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
        let (mut rig, board) = board_rig(&config(2, None), &one_graph(), ConductorDrive::Owned);
        let registry = watched(&mut rig, &board);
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
fn a_deposit_gives_back_the_answer_not_read() {
    within(|| {
        // One graph in flight: the case of the answer not read is the only one.
        let (mut rig, board) = board_rig(&config(2, None), &one_graph(), ConductorDrive::Owned);
        let registry = watched(&mut rig, &board);
        let start = rig.conductor.time();
        let graph = quiet_graph(&rig.scheduler);
        let (mut lease, _) = stage_added(&mut rig, "window", OnDemandStage::new(), graph, start);
        replace(&board, &lease, quiet_graph(&rig.scheduler));
        rig.settle(after(start, 1));
        assert_eq!(
            graph_requests(&registry),
            (0, 0, 1, 1),
            "answered, not read"
        );
        let (last, graph) = probed(&rig.scheduler);
        replace(&board, &lease, graph);
        rig.settle(after(start, 2));
        assert_eq!(lease.graph_state(), GraphState::InForce);
        assert_eq!(last.images_count(), 1, "the graph deposited last draws");
        rig.cycle(after(start, 3));
        assert_eq!(graph_requests(&registry), (0, 0, 0, 1), "no case lost");
        // A graph that waits keeps its case: the one after comes back, and it goes on waiting.
        replace(&board, &lease, quiet_graph(&rig.scheduler));
        assert!(
            board
                .replace_graph(&lease, quiet_graph(&rig.scheduler))
                .is_err()
        );
        rig.settle(after(start, 4));
        assert_eq!(lease.graph_state(), GraphState::InForce);
        rig.cycle(after(start, 5));
        assert_eq!(graph_requests(&registry), (1, 0, 0, 1), "none let go");
    });
}

#[test]
fn a_dropped_lease_lets_its_graph_go() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let registry = watched(&mut rig, &board);
        let start = rig.conductor.time();
        // In the queue.
        let graph = quiet_graph(&rig.scheduler);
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
            let graph = quiet_graph(&rig.scheduler);
            let (mut queued, _) =
                stage_added(&mut rig, "queued", OnDemandStage::new(), graph, start);
            let held = image_held(&mut rig, output, &old, after(start, 1));
            replace(&board, &taken, quiet_graph(&rig.scheduler));
            rig.cycle(after(start, 2));
            replace(&board, &queued, quiet_graph(&rig.scheduler));
            drop(held);
            let late = quiet_graph(&rig.scheduler);
            let _scheduler = if closed {
                close(rig).1
            } else {
                let Rig {
                    conductor,
                    scheduler,
                    ..
                } = rig;
                drop(conductor);
                scheduler
            };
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
        let (mut rig, board) = board_rig(&config(2, None), &one_graph(), ConductorDrive::Owned);
        let registry = watched(&mut rig, &board);
        let start = rig.conductor.time();
        let graph = quiet_graph(&rig.scheduler);
        let (mut first, _) = stage_added(&mut rig, "first", OnDemandStage::new(), graph, start);
        let graph = quiet_graph(&rig.scheduler);
        let (mut second, _) = stage_added(&mut rig, "second", OnDemandStage::new(), graph, start);
        replace(&board, &first, quiet_graph(&rig.scheduler));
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
        let graph = quiet_graph(&rig.scheduler);
        let third = deposit(&board, asked("third", OnDemandStage::new(), graph));
        assert!(
            board
                .replace_graph(&third, quiet_graph(&rig.scheduler))
                .is_err()
        );
        let other = OutputBoard::new(
            WakeHandle::of_current_thread(),
            rig.scheduler.clock(),
            1,
            &OutputBoardSettings::default(),
        );
        assert!(
            other
                .replace_graph(&first, quiet_graph(&rig.scheduler))
                .is_err()
        );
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
        replace(&board, &lease, quiet_graph(&rig.scheduler));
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
        let registry = watched(&mut rig, &board);
        let (events, topics, mut sorter) = events_of(&board, &["frame.output_graph_replaced"]);
        let mut said = || {
            events.sort_events(&mut sorter);
            payloads_of(&events, &topics)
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
