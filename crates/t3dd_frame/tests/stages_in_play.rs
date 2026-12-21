//! The output stages a module adds and removes while the conductor runs (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
//! amendment 39): a request deposited on the board of the outputs, applied by the conductor when
//! the load of the main track is home; the lease, whose case comes back once its answer is read,
//! and whose drop removes the stage once its image is home; the places taken again with a higher
//! generation; the refusals undone; the close; the groups of images, never two images of one
//! group out, their stages taking turns; what `frame.status` and the events say; and a cycle
//! without news that allocates nothing. The cycles are led by hand at instants given.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the scheduler, the conductor, the test tracks and the graphs of the tests, not the scripts of service nor the probes of images"
)]
mod l2_common;

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Instant;
use t3dd_base::test_support::{
    Lift, TEST_INNER_WAIT_LIMIT, TEST_MODULE, TEST_WAIT_LIMIT, allocations_of, held_while,
};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::name_key;
use t3dd_base::{ModuleName, NanoDuration, Nanos, Rate, TrackId};
use t3dd_command::test_support::{listen, result_at_once, test_registry};
use t3dd_command::{EventSorter, Registry, SourceId, TopicId};
use t3dd_frame::clock::{ClockMode, StepMode};
use t3dd_frame::commands::{FRAME_SET, FrameStatus, StatusBoard};
use t3dd_frame::conductor::{
    ConductorDrive, FrameConductor, FrameSettings, ImageGroup, ImageOutcome, ImageReport,
    ImageRequest, NoServices, OutputBoard, OutputId, OutputRedraw, OutputStage, ParkWaiter,
    StageLease, StageRequest, StageState, WakeHandle, codes,
};
use t3dd_frame::settings::OutputBoardSettings;
use t3dd_frame::test_support::NeverDueStage;
use t3dd_frame::track::FrameError;
use t3dd_settings::PublishedCopies;
use t3dd_tasks::test_support::exclusive_node;
use t3dd_tasks::{
    AttachedRole, BoundGraph, CoreOccupancy, ExclusiveOutcome, GraphSpec, Scheduler,
    SchedulerConfig, graph_codes,
};

use l2_common::source::lockstep;
use l2_common::{
    MS, Probe, Rig, ServiceScript, config, graph_of, idle_service, images_made, main_service,
    start_scheduler, step_lots, wait_by, wait_for, wakes, within, within_alone,
};
use t3dd_frame::commands::FrameStatusCommand;

/// The modules that hold activities on the board of the outputs of these tests.
const BOARD_MODULES: usize = 4;

/// The module of the activities of these tests.
const ACTIVITY_MODULE: ModuleName = ModuleName("test.stages");

/// What the images of the stages of a test saw: which stage drew, in their order; how many
/// images are out at once, and the most ever; the images ended. While `hold` is set, an image
/// holds before it ends.
#[derive(Default)]
struct Shots {
    seen: Mutex<Vec<u32>>,
    out: AtomicU32,
    most_out: AtomicU32,
    done: AtomicU64,
    hold: AtomicBool,
}

impl Shots {
    /// The images ended.
    fn done(&self) -> u64 {
        self.done.load(Ordering::Acquire)
    }

    /// The images the stage `id` drew.
    fn of(&self, id: u32) -> usize {
        self.seen
            .locked()
            .iter()
            .filter(|&&seen| seen == id)
            .count()
    }
}

/// The graph of the image of the stage `id`: it notes that it drew, and how many images are out.
fn shot_graph(scheduler: &Scheduler, shots: &Arc<Shots>, id: u32) -> BoundGraph {
    let shots = Arc::clone(shots);
    graph_of(scheduler, "test.shot", move |_, _| {
        let out = shots.out.fetch_add(1, Ordering::AcqRel) + 1;
        shots.most_out.fetch_max(out, Ordering::AcqRel);
        shots.seen.locked().push(id);
        held_while(&shots.hold);
        shots.out.fetch_sub(1, Ordering::AcqRel);
        shots.done.fetch_add(1, Ordering::AcqRel);
        Ok(ExclusiveOutcome::Finish)
    })
}

/// A window of the tests: an image due every `period` (at each call when 0), drawn whatever is
/// new, in its group when it has one; it counts the calls of `image_due`.
struct Window {
    period: u64,
    next: u64,
    group: Option<ImageGroup>,
    asked: Arc<AtomicU64>,
}

impl Window {
    /// A window due every `period` from its first call, of the group `group`.
    fn new(period: u64, group: Option<u32>) -> Self {
        Self {
            period,
            next: 0,
            group: group.map(ImageGroup),
            asked: Arc::new(AtomicU64::new(0)),
        }
    }
}

impl OutputStage for Window {
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest> {
        self.asked.fetch_add(1, Ordering::AcqRel);
        if now.0 < self.next {
            return None;
        }
        self.next = now.0.saturating_add(self.period);
        Some(ImageRequest {
            redraw: true,
            ..ImageRequest::at(now)
        })
    }

    fn next_due(&self) -> Option<Nanos> {
        Some(Nanos(self.next))
    }

    fn rate(&self) -> Option<Rate> {
        None
    }

    fn image_done(&mut self, _: &ImageReport, _: &PublishedCopies) {}

    fn redraw(&self) -> OutputRedraw {
        OutputRedraw::Continuous
    }

    fn image_group(&self) -> Option<ImageGroup> {
        self.group
    }
}

/// A stage never due, drawn on demand: what the tests that add and remove stages by the thousand
/// add.
const QUIET: NeverDueStage = NeverDueStage(OutputRedraw::OnDemand);

/// The spins of `meet` between two looks at the clock: rare enough that the clock costs nothing
/// to the meeting.
const MEET_SPINS_PER_LOOK: u32 = 1 << 12;

/// Waits until `count` threads arrived at `arrived`, spinning: they leave together, within a few
/// tens of nanoseconds, never after the wake of a sleeping thread. One use per counter. Inside
/// the bound of the round that meets (`TEST_WAIT_LIMIT`), at most the bound of an inner wait: a
/// partner that never comes fails the test with this message.
fn meet(arrived: &AtomicU32, count: u32) {
    arrived.fetch_add(1, Ordering::AcqRel);
    let started = Instant::now();
    let mut spins = 0_u32;
    while arrived.load(Ordering::Acquire) < count {
        core::hint::spin_loop();
        spins = spins.wrapping_add(1);
        if spins.is_multiple_of(MEET_SPINS_PER_LOOK) {
            assert!(
                started.elapsed() < TEST_INNER_WAIT_LIMIT,
                "the other thread never came to the meeting"
            );
        }
    }
}

/// Spins for `ns` nanoseconds from now.
fn spin_for(ns: u64) {
    let started = Instant::now();
    while started.elapsed() < core::time::Duration::from_nanos(ns) {
        core::hint::spin_loop();
    }
}

/// A request of the stage `stage` named `name`, the graph of its image `graph`.
fn asked(name: &str, stage: impl OutputStage + 'static, graph: BoundGraph) -> StageRequest {
    StageRequest {
        name: name_key(name),
        stage: Box::new(stage),
        graph,
    }
}

/// A graph that draws nothing: the image of a quiet stage.
fn quiet_graph(scheduler: &Scheduler) -> BoundGraph {
    graph_of(scheduler, "test.quiet", |_, _| Ok(ExclusiveOutcome::Finish))
}

/// A request of a quiet stage named `name`, its graph drawing nothing.
fn quiet(scheduler: &Scheduler, name: &str) -> StageRequest {
    asked(name, QUIET, quiet_graph(scheduler))
}

/// A request of a stage named `name` due at each image, its images recorded in `shots` as `id`.
fn drawing(scheduler: &Scheduler, shots: &Arc<Shots>, name: &str, id: u32) -> StageRequest {
    asked(name, Window::new(0, None), shot_graph(scheduler, shots, id))
}

/// Whether the stage of `output` at `generation` has left the board.
fn gone(board: &OutputBoard, output: OutputId, generation: u32) -> bool {
    board
        .output_activity(output, generation, ACTIVITY_MODULE)
        .is_err()
}

/// One image the host of `rig` asks, a millisecond after `at`, which moves to it.
fn host_image(rig: &mut Rig, at: &mut u64) -> ImageOutcome {
    *at += MS;
    rig.conductor
        .run_one_image(&rig.scheduler, &mut rig.services, Nanos(*at), None)
        .unwrap_or_else(|error| panic!("{error}"))
}

/// Deposits `request` on `board`: the test fails here when it comes back.
fn deposit(board: &OutputBoard, request: StageRequest) -> StageLease {
    match board.add_stage(request) {
        Ok(lease) => lease,
        Err(request) => panic!("the request of {} came back", request.name.as_str()),
    }
}

/// The stage of `lease` and the generation of its place, once added: the test fails otherwise.
fn added(lease: &mut StageLease) -> (OutputId, u32) {
    match lease.state() {
        StageState::Added { output, generation } => (output, generation),
        state => panic!("the stage was not added: {state:?}"),
    }
}

/// A conductor on `scheduler`, the calling thread attached as its conductor, on `board`, woken
/// by `handle`, driven as `drive`.
fn conductor_on(
    scheduler: &Scheduler,
    board: OutputBoard,
    handle: &WakeHandle,
    drive: ConductorDrive,
) -> FrameConductor {
    conductor_with(scheduler, board, handle, drive, &FrameSettings::default())
}

/// The same, of `settings`.
fn conductor_with(
    scheduler: &Scheduler,
    board: OutputBoard,
    handle: &WakeHandle,
    drive: ConductorDrive,
    settings: &FrameSettings,
) -> FrameConductor {
    try_conductor_with(scheduler, board, handle, drive, settings)
        .unwrap_or_else(|error| panic!("the conductor did not start: {error}"))
}

/// The same, its refusal given back.
fn try_conductor_with(
    scheduler: &Scheduler,
    board: OutputBoard,
    handle: &WakeHandle,
    drive: ConductorDrive,
    settings: &FrameSettings,
) -> Result<FrameConductor, FrameError> {
    let attached = scheduler
        .attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)
        .unwrap_or_else(|error| panic!("the conductor was not attached: {error}"));
    let waiter = ParkWaiter::woken_by(
        handle.clone(),
        scheduler.clock(),
        NanoDuration(0),
        wakes(settings.wait_precision_window),
    );
    FrameConductor::with_output_board(
        settings,
        Box::new(waiter),
        attached,
        scheduler,
        drive,
        board,
    )
}

/// A board of `settings` (`board_on`), its handle, and a conductor on it driven as
/// `ConductorDrive::Owned`, the conductor of the default `FrameSettings` (`conductor_on`).
fn owned_conductor(
    scheduler: &Scheduler,
    settings: &OutputBoardSettings,
) -> (OutputBoard, WakeHandle, FrameConductor) {
    let (board, handle) = board_on(scheduler, settings);
    let conductor = conductor_on(scheduler, board.clone(), &handle, ConductorDrive::Owned);
    (board, handle, conductor)
}

/// A board of `settings` on the clock of `scheduler`, woken by the handle of the calling thread,
/// and that handle: the board, given to the modules, is made before the conductor, as a host
/// makes it.
fn board_on(scheduler: &Scheduler, settings: &OutputBoardSettings) -> (OutputBoard, WakeHandle) {
    let handle = WakeHandle::of_current_thread();
    let board = OutputBoard::new(handle.clone(), scheduler.clock(), BOARD_MODULES, settings);
    (board, handle)
}

/// A board of `board_settings` and a rig on it, its scheduler of `config`, its conductor driven
/// as `drive`.
fn board_rig(
    config: &SchedulerConfig,
    board_settings: &OutputBoardSettings,
    drive: ConductorDrive,
) -> (Rig, OutputBoard) {
    board_rig_with(config, board_settings, drive, &FrameSettings::default())
}

/// The same, its conductor of `settings`.
fn board_rig_with(
    config: &SchedulerConfig,
    board_settings: &OutputBoardSettings,
    drive: ConductorDrive,
    settings: &FrameSettings,
) -> (Rig, OutputBoard) {
    let scheduler = start_scheduler(config);
    let (board, handle) = board_on(&scheduler, board_settings);
    let conductor = conductor_with(&scheduler, board.clone(), &handle, drive, settings);
    let rig = Rig {
        conductor,
        scheduler,
        services: NoServices,
    };
    (rig, board)
}

/// The settings of a board whose requests in flight are bounded by `bound`.
fn bounded(bound: u32) -> OutputBoardSettings {
    OutputBoardSettings {
        stage_requests_max: bound,
        ..OutputBoardSettings::default()
    }
}

/// The registry of the commands `frame.*`, with the reading end of a board of the state set on
/// the conductor of `rig`, and the board of the outputs published.
fn watched(rig: &mut Rig, board: &OutputBoard) -> Registry {
    let (status, reader) = StatusBoard::new();
    rig.conductor.set_status_board(Some(Box::new(status)));
    test_registry(
        &[&FRAME_SET],
        vec![Box::new(reader), Box::new(board.clone())],
    )
    .unwrap_or_else(|said| panic!("{said}"))
}

/// A registry of the commands `frame.*` that `board` sends its events to, and the topics `names`
/// listened to in it, with their sorter.
fn events_of(board: &OutputBoard, names: &[&str]) -> (Arc<Registry>, Vec<TopicId>, EventSorter) {
    let events =
        Arc::new(test_registry(&[&FRAME_SET], Vec::new()).unwrap_or_else(|said| panic!("{said}")));
    assert!(board.send_events_to(Arc::clone(&events)));
    let (topics, sorter) =
        listen(&events, names, SourceId::live(7)).unwrap_or_else(|said| panic!("{said}"));
    (events, topics, sorter)
}

/// What `frame.status` answers now.
fn status(registry: &Registry) -> FrameStatus {
    result_at_once(registry, FrameStatusCommand::NAME, "{}")
}

#[test]
fn a_stage_asked_through_the_board_is_added_at_the_main_lot_return() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let shots = Arc::new(Shots::default());
        // The point of service of a module: the main lot of service deposits the request.
        let pending = Arc::new(Mutex::new(Some(asked(
            "window",
            Window::new(1_000 * MS, None),
            shot_graph(&rig.scheduler, &shots, 1),
        ))));
        let lease: Arc<Mutex<Option<Result<StageLease, StageRequest>>>> =
            Arc::new(Mutex::new(None));
        let held = Arc::new(AtomicBool::new(false));
        let release = Lift::holding(&held);
        let service = {
            let (pending, lease, held, board) = (
                Arc::clone(&pending),
                Arc::clone(&lease),
                Arc::clone(&held),
                board.clone(),
            );
            graph_of(&rig.scheduler, "test.deposit", move |_, _| {
                if let Some(request) = pending.locked().take() {
                    *lease.locked() = Some(board.add_stage(request));
                }
                held_while(&held);
                Ok(ExclusiveOutcome::Finish)
            })
        };
        let probe = Arc::new(Probe::default());
        let track = rig.add_track_with(
            l2_common::spec("stages.main", Rate::whole(120), StepMode::Fixed, true),
            &probe,
            service,
            Vec::new(),
        );
        assert_eq!(rig.conductor.main_track(), Some(track));
        let start = rig.conductor.time();
        rig.ask_service(track);
        rig.cycle(start);
        wait_for("the request deposited", || lease.locked().is_some());
        assert!(
            lease.locked().as_ref().is_some_and(Result::is_ok),
            "the request taken by the board"
        );
        // The lot of service is out: the stage waits for its return, however many cycles.
        for ms in 1..5 {
            rig.cycle(Nanos(start.0 + ms * MS));
        }
        assert_eq!(
            rig.conductor.stage_count(),
            0,
            "not added while the lot is out"
        );
        // The state of the lease the board gave.
        let state_of = || {
            lease
                .locked()
                .as_mut()
                .and_then(|lease| lease.as_mut().ok())
                .map(StageLease::state)
        };
        assert_eq!(state_of(), Some(StageState::Waiting));
        drop(release);
        rig.settle(Nanos(start.0 + 5 * MS));
        let state = state_of();
        let Some(StageState::Added { output, generation }) = state else {
            panic!("added at the return of the lot: {state:?}");
        };
        assert_eq!((output.to_raw(), generation), (0, 0));
        assert_eq!(rig.conductor.stage_count(), 1);
        // It draws.
        rig.settle(Nanos(start.0 + 6 * MS));
        assert!(shots.of(1) >= 1, "the stage drew");
    });
}

#[test]
fn a_stage_removed_leaves_once_its_image_is_home() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let shots = Arc::new(Shots::default());
        let window = Window::new(1_000 * MS, None);
        let calls = Arc::clone(&window.asked);
        let mut lease = deposit(
            &board,
            asked("window", window, shot_graph(&rig.scheduler, &shots, 1)),
        );
        let held = Lift::holding(&shots.hold);
        let start = rig.conductor.time();
        rig.cycle(start);
        let (output, generation) = added(&mut lease);
        let activity = board
            .output_activity(output, generation, ACTIVITY_MODULE)
            .unwrap_or_else(|error| panic!("{error}"));
        let key = activity
            .register("camera")
            .unwrap_or_else(|error| panic!("{error}"));
        wait_for("its image out", || shots.seen.locked().len() == 1);
        // The lease dropped, its image out: it asks no image any more, and stays until the image
        // is home, its graph with it.
        drop(lease);
        rig.cycle(Nanos(start.0 + MS));
        let asked_then = calls.load(Ordering::Acquire);
        for ms in 2..6 {
            rig.cycle(Nanos(start.0 + ms * MS + 2_000 * MS));
        }
        assert_eq!(calls.load(Ordering::Acquire), asked_then, "no image asked");
        assert_eq!(
            rig.conductor.stage_count(),
            1,
            "kept while its image is out"
        );
        assert!(
            rig.conductor.output_graph(output).is_some(),
            "its graph kept"
        );
        drop(held);
        rig.settle(Nanos(start.0 + 2_010 * MS));
        assert_eq!(
            rig.conductor.stage_count(),
            0,
            "gone once its image is home"
        );
        assert!(
            rig.conductor.output_graph(output).is_none(),
            "its graph given back"
        );
        assert_eq!(
            board
                .output_activity(output, generation, ACTIVITY_MODULE)
                .err()
                .map(|error| error.code.as_str()),
            Some("frame.unknown_output"),
            "its places of activity given back with it"
        );
        let hold = key.hold();
        assert!(!hold.holds(), "the key of a stage gone holds nothing");
        assert_eq!(rig.conductor.status().events.stages_removed, 1);
    });
}

/// A module of the tests: its lease, kept while it lives.
struct Module {
    lease: StageLease,
}

#[test]
fn a_dropped_lease_removes_its_stage() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let start = rig.conductor.time();
        let mut now = start.0;
        let mut turn = |rig: &mut Rig| {
            now += MS;
            rig.settle(Nanos(now));
        };
        let start_module = |rig: &Rig| Module {
            lease: deposit(&board, quiet(&rig.scheduler, "window")),
        };
        // Started, then stopped: its stage leaves with its lease.
        let mut module = start_module(&rig);
        turn(&mut rig);
        let (place, first) = added(&mut module.lease);
        drop(module);
        turn(&mut rig);
        assert_eq!(rig.conductor.stage_count(), 0, "stopped, its stage left");
        // Started again, then it panics: the lease drops as the panic unwinds.
        let module = start_module(&rig);
        turn(&mut rig);
        let panicked = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
            let mut module = module;
            let _ = module.lease.state();
            panic!("the module panics");
        }));
        assert!(panicked.is_err());
        // Restarted, its stage asked again before the conductor applied the drop: both in one
        // application, the drop first, the place taken again.
        let mut module = start_module(&rig);
        turn(&mut rig);
        assert_eq!(
            rig.conductor.stage_count(),
            1,
            "the panic removed its stage"
        );
        let (again, generation) = added(&mut module.lease);
        assert_eq!(again, place, "the place taken again");
        assert_eq!(generation, first + 2, "one generation more per stage gone");
        drop(module);
        turn(&mut rig);
        assert_eq!(rig.conductor.stage_count(), 0);
        let status = rig.conductor.status();
        assert_eq!(
            (status.events.stages_added, status.events.stages_removed),
            (3, 3)
        );
    });
}

#[test]
fn a_lease_dropped_while_waiting_adds_nothing() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let registry = watched(&mut rig, &board);
        // The deposit and the drop of the lease allocate nothing, on the thread of the module.
        let mut request = Some(quiet(&rig.scheduler, "window"));
        let mut lease = None;
        let deposited = allocations_of!(|| {
            if let Some(request) = request.take() {
                lease = board.add_stage(request).ok();
            }
        });
        assert!(lease.is_some(), "deposited");
        let dropped = allocations_of!(|| drop(lease.take()));
        assert_eq!(
            (deposited, dropped),
            (0, 0),
            "nothing allocated by the deposit nor by the drop"
        );
        let start = rig.conductor.time();
        rig.settle(start);
        assert_eq!(rig.conductor.stage_count(), 0, "nothing added");
        assert_eq!(rig.conductor.status().events.stages_added, 0);
        let conductor = status(&registry).conductor;
        assert_eq!(
            (
                conductor.tallies.stage_requests_cancelled,
                conductor.tallies.stage_requests_in_flight
            ),
            (1, 0),
            "cancelled, its case given back"
        );
        // The drop of a lease whose stage was added allocates nothing either, read or not.
        let mut read = deposit(&board, quiet(&rig.scheduler, "read"));
        let unread = deposit(&board, quiet(&rig.scheduler, "unread"));
        rig.settle(Nanos(start.0 + MS));
        let _ = added(&mut read);
        let dropped = allocations_of!(move || drop((read, unread)));
        assert_eq!(
            dropped, 0,
            "nothing allocated by the drop of an added lease"
        );
        rig.settle(Nanos(start.0 + 2 * MS));
        assert_eq!(rig.conductor.stage_count(), 0, "both stages gone");
    });
}

#[test]
fn a_lease_dropped_while_its_stage_is_added_never_leaks_it() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let start = rig.conductor.time().0;
        let bound = OutputBoardSettings::default().stage_requests_max;
        // The drops sweep the application of the requests, which the conductor answers one after
        // the other: each round starts them later, by steps of this many nanoseconds, up to
        // `SWEEP` steps; rounds go on until each path of the race is seen, within the bound of a
        // wait, whatever the speed of the machine.
        const STEP_NS: u64 = 25;
        const SWEEP: u64 = 400;
        let registry = watched(&mut rig, &board);
        // The stages removed at the cycle that applies their request (their lease dropped as they
        // were added), and at the cycle after (their lease dropped once added).
        let (mut removed_first, mut removed_second, mut cancelled) = (0, 0, 0);
        let started = Instant::now();
        let mut round = 0;
        while removed_first == 0 || removed_second == 0 || cancelled == 0 {
            assert!(
                started.elapsed() < TEST_WAIT_LIMIT,
                "not every path of the race seen within the bound: removed at the first cycle {removed_first}, at the second {removed_second}, cancelled {cancelled}"
            );
            let before = rig.conductor.status().events.stages_removed;
            let leases: Vec<StageLease> = (0..bound)
                .map(|_| deposit(&board, quiet(&rig.scheduler, "window")))
                .collect();
            let arrived = AtomicU32::new(0);
            std::thread::scope(|scope| {
                scope.spawn(|| {
                    meet(&arrived, 2);
                    spin_for(round % SWEEP * STEP_NS);
                    for lease in leases {
                        drop(lease);
                        spin_for(STEP_NS);
                    }
                });
                meet(&arrived, 2);
                rig.cycle(Nanos(start + round * MS));
            });
            let removed = rig.conductor.status().events.stages_removed;
            // The drops applied, wherever they fell.
            rig.cycle(Nanos(start + round * MS + MS / 2));
            let after = rig.conductor.status().events.stages_removed;
            removed_first += removed - before;
            removed_second += after - removed;
            cancelled = status(&registry).conductor.tallies.stage_requests_cancelled;
            round += 1;
        }
        assert_eq!(rig.conductor.stage_count(), 0, "no stage left");
        let status = rig.conductor.status();
        assert_eq!(
            status.events.stages_added, status.events.stages_removed,
            "each stage added was removed"
        );
        // Every case free: the bound of requests in flight taken whole.
        let leases: Vec<StageLease> = (0..bound)
            .map(|_| deposit(&board, quiet(&rig.scheduler, "window")))
            .collect();
        drop(leases);
    });
}

#[test]
fn a_lease_read_gives_its_case_back() {
    within(|| {
        let (mut rig, board) = board_rig(&config(2, None), &bounded(1), ConductorDrive::Owned);
        let start = rig.conductor.time();
        let mut first = deposit(&board, quiet(&rig.scheduler, "first"));
        rig.settle(start);
        let _ = added(&mut first);
        // Read, its case came back: a second request passes, the first stage kept.
        let mut second = deposit(&board, quiet(&rig.scheduler, "second"));
        rig.settle(Nanos(start.0 + MS));
        let _ = added(&mut second);
        assert_eq!(rig.conductor.stage_count(), 2);
    });
}

#[test]
fn a_lease_dropped_unread_after_a_refusal_gives_its_case_back() {
    within(|| {
        // One place of port: a second stage needs a larger port, refused.
        let mut config = config(2, None);
        config.graph.ports_max = 1;
        let (mut rig, board) = board_rig(&config, &bounded(1), ConductorDrive::Owned);
        let registry = watched(&mut rig, &board);
        let start = rig.conductor.time();
        let mut main = deposit(&board, quiet(&rig.scheduler, "main"));
        rig.settle(start);
        let _ = added(&mut main);
        let refused = deposit(&board, quiet(&rig.scheduler, "wall"));
        rig.settle(Nanos(start.0 + MS));
        // Dropped without its answer read: its case comes back all the same.
        drop(refused);
        let mut again = deposit(&board, quiet(&rig.scheduler, "wall"));
        rig.settle(Nanos(start.0 + 2 * MS));
        // Its case still held, unread: a request more comes back at once.
        assert!(board.add_stage(quiet(&rig.scheduler, "full")).is_err());
        assert_eq!(
            again.state(),
            StageState::Refused(graph_codes::PORT_TABLE_FULL)
        );
        // Each refusal counted: the two the conductor answered, and the one given back at once.
        rig.settle(Nanos(start.0 + 3 * MS));
        assert_eq!(
            status(&registry).conductor.tallies.stage_requests_refused,
            3
        );
    });
}

#[test]
fn a_board_serves_one_conductor() {
    within(|| {
        let scheduler = start_scheduler(&config(2, None));
        let (board, handle, conductor) =
            owned_conductor(&scheduler, &OutputBoardSettings::default());
        let _ = conductor
            .close(&scheduler, &mut NoServices)
            .unwrap_or_else(|error| panic!("{error}"));
        // Closed, its desk closed for good: a second conductor on it is refused by name.
        let refused = try_conductor_with(
            &scheduler,
            board,
            &handle,
            ConductorDrive::Owned,
            &FrameSettings::default(),
        );
        assert_eq!(
            refused.err().map(|error| error.code),
            Some(codes::BOARD_SERVED)
        );
    });
}

#[test]
fn a_full_board_gives_the_request_back() {
    within(|| {
        let (mut rig, board) = board_rig(&config(2, None), &bounded(1), ConductorDrive::Owned);
        let registry = watched(&mut rig, &board);
        let first = deposit(&board, quiet(&rig.scheduler, "first"));
        let Err(back) = board.add_stage(quiet(&rig.scheduler, "second")) else {
            panic!("a second request in flight passed the bound of one");
        };
        assert_eq!(
            back.name,
            name_key("second"),
            "the request comes back whole"
        );
        let start = rig.conductor.time();
        rig.settle(start);
        let conductor = status(&registry).conductor;
        assert_eq!(
            (
                conductor.tallies.stage_requests_refused,
                conductor.tallies.stage_requests_in_flight,
                conductor.tallies.stage_requests_max
            ),
            (1, 1, 1),
            "refused, counted; the first in flight"
        );
        drop(first);
    });
}

#[test]
fn a_refused_add_is_undone() {
    within(|| {
        let mut config = config(2, None);
        config.graph.ports_max = 1;
        config.graph.graphs_limit = 64;
        let (mut rig, board) = board_rig(
            &config,
            &OutputBoardSettings::default(),
            ConductorDrive::Owned,
        );
        let start = rig.conductor.time();
        // The slots of graph the scheduler still has: reserved until refused, then given back.
        let free_slots = |scheduler: &Scheduler| {
            let mut taken = Vec::new();
            while let Ok(slot) = scheduler.reserve_graph_slot() {
                taken.push(slot);
            }
            let free = taken.len();
            for slot in taken {
                let _ = scheduler.release_graph_slot(slot);
            }
            free
        };
        // A graph whose node runs on an attached thread gone: refused at its installation.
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
                .ok()
                .flatten()
        });
        let Some(gone) = gone else {
            panic!("an attached thread had a place");
        };
        let unplaced = |scheduler: &Scheduler| {
            let mut node = exclusive_node("test.unplaced", TEST_MODULE, |_, _| {
                Ok(ExclusiveOutcome::Finish)
            });
            node.affinity = Some(gone);
            t3dd_tasks::test_support::bound(scheduler, GraphSpec::new("test.unplaced", vec![node]))
        };
        // The first stage fits the port the conductor started with.
        let mut main = deposit(&board, quiet(&rig.scheduler, "main"));
        rig.settle(start);
        let _ = added(&mut main);
        let slots_before = free_slots(&rig.scheduler);
        // Refused by the port: nothing of it was made.
        let mut by_port = deposit(&board, asked("wall", QUIET, unplaced(&rig.scheduler)));
        rig.settle(Nanos(start.0 + MS));
        assert_eq!(
            by_port.state(),
            StageState::Refused(graph_codes::PORT_TABLE_FULL)
        );
        // The first stage removed, the port has room for one stage again: the graph refused at its
        // installation, every step before it undone.
        drop(main);
        rig.settle(Nanos(start.0 + 2 * MS));
        let mut by_install = deposit(&board, asked("wall", QUIET, unplaced(&rig.scheduler)));
        rig.settle(Nanos(start.0 + 3 * MS));
        assert_eq!(
            by_install.state(),
            StageState::Refused(graph_codes::INBOX_TOO_SMALL)
        );
        assert_eq!(rig.conductor.stage_count(), 0, "no stage");
        assert_eq!(
            free_slots(&rig.scheduler),
            slots_before + 1,
            "the slot of the graph given back, and the one of the stage removed"
        );
        // Its place given back: the next stage takes it.
        let mut next = deposit(&board, quiet(&rig.scheduler, "next"));
        rig.settle(Nanos(start.0 + 4 * MS));
        let (place, _) = added(&mut next);
        assert_eq!(place.to_raw(), 0, "the place given back taken again");
    });
}

/// The conductor of `rig` closed: its counts.
fn close(rig: Rig) -> (t3dd_frame::conductor::ConductorStatus, Scheduler) {
    let Rig {
        conductor,
        scheduler,
        mut services,
    } = rig;
    let status = conductor
        .close(&scheduler, &mut services)
        .unwrap_or_else(|error| panic!("{error}"));
    (status, scheduler)
}

#[test]
fn a_closed_conductor_refuses_what_waits() {
    within(|| {
        let (mut rig, board) = board_rig(
            &config(2, None),
            &OutputBoardSettings::default(),
            ConductorDrive::Owned,
        );
        let (events, topics, mut sorter) = events_of(&board, &["frame.output_removed"]);
        let mut held = deposit(&board, quiet(&rig.scheduler, "held"));
        let start = rig.conductor.time();
        rig.settle(start);
        let (output, generation) = added(&mut held);
        let mut waiting = deposit(&board, quiet(&rig.scheduler, "waiting"));
        let (status, scheduler) = close(rig);
        assert_eq!(status.events.stages_removed, 1, "the stage held left");
        assert_eq!(
            waiting.state(),
            StageState::Refused(codes::CONDUCTOR_CLOSED)
        );
        events.sort_events(&mut sorter);
        let removed = events.read_events(&topics, 0, usize::MAX).events;
        let words = removed
            .first()
            .map(|event| event.payload)
            .unwrap_or_default();
        assert_eq!(
            (removed.len(), words[0], words[1], words[2]),
            (1, u64::from(output.to_raw()), u64::from(generation), 1),
            "left with the cause conductor_closed"
        );
        // A request after the close comes back at once.
        assert!(board.add_stage(quiet(&scheduler, "late")).is_err());
        drop(held);
        drop(scheduler);
        // A request that races the close ends refused or given back, never waiting.
        race_a_deposit_against(|conductor, scheduler| {
            let _ = conductor
                .close(scheduler, &mut NoServices)
                .unwrap_or_else(|error| panic!("{error}"));
        });
    });
}

/// Races a deposit against `end`, the end of a conductor, round after round, each on a scheduler
/// of its own, until the deposit is seen both given back and leased, within the bound of a wait:
/// leased, its answer is never `Waiting`. Every case but one of the board is held by a refusal
/// not read first: the deposit that races scans them before it takes the last, a window wide
/// enough for the end to fall in. Each round starts the deposit later, by `STEP_NS`, up to
/// `SWEEP` steps.
fn race_a_deposit_against(end: impl Fn(FrameConductor, &Scheduler)) {
    const BOUND: u32 = 64;
    const STEP_NS: u64 = 50;
    const SWEEP: u64 = 8;
    // One place of port: each stage past the first is refused, at once.
    let mut racing_config = config(2, None);
    racing_config.graph.ports_max = 1;
    let (mut given_back, mut leased) = (0, 0);
    let started = Instant::now();
    let mut round: u64 = 0;
    while given_back == 0 || leased == 0 {
        assert!(
            started.elapsed() < TEST_WAIT_LIMIT,
            "the race not seen both ways within the bound: {given_back} given back, {leased} leased"
        );
        let scheduler = start_scheduler(&racing_config);
        let (board, _handle, mut conductor) = owned_conductor(&scheduler, &bounded(BOUND));
        let _ = conductor
            .add_output_stage(
                &scheduler,
                name_key("main"),
                Box::new(QUIET),
                quiet_graph(&scheduler),
            )
            .unwrap_or_else(|error| panic!("{error}"));
        let refused: Vec<StageLease> = (1..BOUND)
            .map(|_| deposit(&board, quiet(&scheduler, "wall")))
            .collect();
        let now = conductor.time();
        let _ = conductor.cycle(&scheduler, &mut NoServices, now);
        let arrived = AtomicU32::new(0);
        let request = quiet(&scheduler, "racing");
        let racing = std::thread::scope(|scope| {
            let racing = scope.spawn(|| {
                meet(&arrived, 2);
                spin_for(round % SWEEP * STEP_NS);
                board.add_stage(request)
            });
            meet(&arrived, 2);
            end(conductor, &scheduler);
            racing
                .join()
                .unwrap_or_else(|_| panic!("round {round}: the racing deposit panicked"))
        });
        match racing {
            Ok(mut racing) => {
                leased += 1;
                assert_ne!(
                    racing.state(),
                    StageState::Waiting,
                    "round {round}: a request deposited as the conductor ended waits for ever"
                );
            }
            Err(_) => given_back += 1,
        }
        drop(refused);
        round += 1;
    }
}

#[test]
fn a_place_taken_again_refuses_an_old_activity() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let start = rig.conductor.time();
        let mut first = deposit(&board, quiet(&rig.scheduler, "first"));
        rig.settle(start);
        let (place, first_generation) = added(&mut first);
        let old = board
            .output_activity(place, first_generation, ACTIVITY_MODULE)
            .unwrap_or_else(|error| panic!("{error}"));
        drop(first);
        let mut second = deposit(&board, quiet(&rig.scheduler, "second"));
        rig.settle(Nanos(start.0 + MS));
        let (again, generation) = added(&mut second);
        assert_eq!(again, place, "the place taken again");
        assert_eq!(
            board
                .output_activity(again, first_generation, ACTIVITY_MODULE)
                .err()
                .map(|error| error.code.as_str()),
            Some("frame.unknown_output"),
            "the old identifier never reaches the new stage"
        );
        assert_eq!(
            old.register("camera")
                .err()
                .map(|error| error.code.as_str()),
            Some("frame.unknown_output"),
            "an activity of the stage gone takes no place of the new one"
        );
        // The new stage's own activity takes its places.
        let new = board
            .output_activity(again, generation, ACTIVITY_MODULE)
            .unwrap_or_else(|error| panic!("{error}"));
        assert!(new.register("camera").is_ok());
    });
}

#[test]
fn two_stages_of_one_group_never_have_two_images_out() {
    within(|| {
        let mut rig = Rig::new(4, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let grouped = Arc::new(Shots::default());
        let apart = Arc::new(Shots::default());
        let mut leases = Vec::new();
        for (name, id) in [("first", 1), ("second", 2)] {
            leases.push(deposit(
                &board,
                asked(
                    name,
                    Window::new(1_000 * MS, Some(7)),
                    shot_graph(&rig.scheduler, &grouped, id),
                ),
            ));
        }
        // A stage of no group: its images go beside the group's.
        leases.push(deposit(
            &board,
            asked(
                "apart",
                Window::new(1_000 * MS, None),
                shot_graph(&rig.scheduler, &apart, 3),
            ),
        ));
        let start = rig.conductor.time().0;
        // The rounds played: each stage of the group draws once in each.
        const ROUNDS: u64 = 20;
        for round in 0..ROUNDS {
            // Both stages of the group and the stage apart due at the start of the round.
            let at = start + round * 10_000 * MS;
            let held = (Lift::holding(&grouped.hold), Lift::holding(&apart.hold));
            for cycle in 0..4 {
                rig.cycle(Nanos(at + cycle));
            }
            assert_eq!(
                rig.conductor.in_flight(),
                2,
                "round {round}: one image of the group out, and the stage apart's"
            );
            drop(held);
            // The other stage of the group draws once the first image is home.
            rig.settle(Nanos(at + 4));
        }
        drop(leases);
        assert_eq!(grouped.most_out.load(Ordering::Acquire), 1);
        assert_eq!(
            (grouped.of(1), grouped.of(2)),
            (ROUNDS as usize, ROUNDS as usize),
            "both drew at each round"
        );
    });
}

#[test]
fn a_led_image_waits_for_its_group() {
    within(|| {
        let (mut rig, _) = board_rig(
            &config(2, None),
            &OutputBoardSettings::default(),
            ConductorDrive::Host,
        );
        let shots = Arc::new(Shots::default());
        // The master, led by the host, and a window due at each image, in one group.
        let mut outputs = Vec::new();
        for (name, id) in [("main", 1), ("window", 2)] {
            let graph = shot_graph(&rig.scheduler, &shots, id);
            let (output, _) =
                rig.add_output(name_key(name), Box::new(Window::new(0, Some(3))), graph);
            outputs.push(output);
        }
        let (master, window) = (outputs[0], outputs[1]);
        let mut at = 0;
        let mut host = |rig: &mut Rig| host_image(rig, &mut at);
        let held = Lift::holding(&shots.hold);
        let first = host(&mut rig);
        assert!(first.image.is_some(), "the master's image left");
        assert_eq!(
            rig.conductor.in_flight(),
            1,
            "the window waits for the group"
        );
        drop(held);
        wait_for("the master's image ended", || shots.done() == 1);
        let held = Lift::holding(&shots.hold);
        // Until the window's turn comes: the image the host leads waits for it.
        let mut turn = None;
        wait_for("the window drew", || {
            let outcome = host(&mut rig);
            let drew = images_made(&rig, window) == 1;
            if drew {
                turn = Some(outcome.image.is_none());
            }
            drew
        });
        assert_eq!(turn, Some(true), "the led image waits for its group");
        assert_eq!(rig.conductor.in_flight(), 1, "the window's image alone out");
        drop(held);
        let mut again = None;
        wait_for("the master drew again", || {
            let outcome = host(&mut rig);
            let drew = images_made(&rig, master) == 2;
            if drew {
                again = Some(outcome.image.is_some());
            }
            drew
        });
        assert_eq!(
            again,
            Some(true),
            "the led image leaves with the group free"
        );
        assert!(rig.conductor.status().group_waits >= 1);
        wait_for("the last image ended", || shots.done() == 3);
    });
}

#[test]
fn stages_of_one_group_always_due_take_turns() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let shots = Arc::new(Shots::default());
        // Both due at each cycle, each image longer than its period: without turns, the first
        // would draw for ever.
        let mut leases: Vec<StageLease> = [("first", 1), ("second", 2)]
            .into_iter()
            .map(|(name, id)| {
                deposit(
                    &board,
                    asked(
                        name,
                        Window::new(0, Some(5)),
                        shot_graph(&rig.scheduler, &shots, id),
                    ),
                )
            })
            .collect();
        let start = rig.conductor.time().0;
        // The images drawn, by the two stages in turn.
        const IMAGES: u64 = 40;
        // The cycle that applies the requests launches the first image.
        rig.cycle(Nanos(start));
        let outputs: Vec<OutputId> = leases.iter_mut().map(|lease| added(lease).0).collect();
        // The images launched, as the conductor counts them: what stops the cycles, never what
        // the images recorded, which lags behind their launch.
        let launched =
            |rig: &Rig| -> u64 { outputs.iter().map(|&output| images_made(rig, output)).sum() };
        for drawn in 0..IMAGES {
            let now = Nanos(start + drawn * MS);
            // One image of the group at a time: the next leaves at the cycle that takes the last
            // back.
            wait_for("an image left", || {
                if launched(&rig) > drawn {
                    return true;
                }
                rig.cycle(now);
                false
            });
        }
        wait_for("the last image ended", || shots.done() == IMAGES);
        let (first, second) = (shots.of(1), shots.of(2));
        assert!(
            first.abs_diff(second) <= 1 && u64::try_from(first + second) == Ok(IMAGES),
            "in turn: {first} and {second}"
        );
        drop(leases);
    });
}

#[test]
fn stage_events_are_emitted() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let (events, topics, mut sorter) = events_of(
            &board,
            &[
                "frame.output_added",
                "frame.output_removed",
                "frame.output_activity_released",
            ],
        );
        let start = rig.conductor.time();
        let mut lease = deposit(&board, quiet(&rig.scheduler, "window"));
        rig.settle(start);
        let (output, generation) = added(&mut lease);
        let key = board
            .output_activity(output, generation, ACTIVITY_MODULE)
            .and_then(|activity| activity.register("camera"))
            .unwrap_or_else(|error| panic!("{error}"));
        drop(lease);
        rig.settle(Nanos(start.0 + MS));
        events.sort_events(&mut sorter);
        // The words of each event of the topic of rank `rank` in `topics`.
        let words_of = |rank: usize| -> Vec<t3dd_command::EventPayload> {
            events
                .read_events(topics.get(rank..=rank).unwrap_or_default(), 0, usize::MAX)
                .events
                .iter()
                .map(|event| event.payload)
                .collect()
        };
        let name = u64::from(
            t3dd_collections::find_name("window")
                .unwrap_or_else(|| panic!("the name kept"))
                .raw(),
        );
        let (place, generation) = (u64::from(output.to_raw()), u64::from(generation));
        assert_eq!(
            words_of(0),
            [[place, generation, name, 0, 0, 0]],
            "added: its place, its generation, its name"
        );
        assert_eq!(
            words_of(1),
            [[place, generation, 0, 0, 0, 0]],
            "removed: its place, its generation, lease_dropped"
        );
        let released = words_of(2);
        assert_eq!(
            released
                .iter()
                .map(|words| (words[0], words[4]))
                .collect::<Vec<_>>(),
            [(place, 3)],
            "its place of activity released, stage_removed"
        );
        drop(key);
    });
}

#[test]
fn frame_status_says_the_stages() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let registry = watched(&mut rig, &board);
        let shots = Arc::new(Shots::default());
        let mut grouped = deposit(
            &board,
            asked(
                "grouped",
                Window::new(1_000 * MS, Some(9)),
                shot_graph(&rig.scheduler, &shots, 1),
            ),
        );
        let mut plain = deposit(&board, quiet(&rig.scheduler, "plain"));
        let shots_held = Lift::holding(&shots.hold);
        let start = rig.conductor.time();
        rig.cycle(start);
        let (grouped_at, _) = added(&mut grouped);
        let (plain_at, _) = added(&mut plain);
        // Its lease dropped, its image out: it leaves.
        drop(grouped);
        wait_for("its image out", || shots.seen.locked().len() == 1);
        rig.cycle(Nanos(start.0 + MS));
        let read = status(&registry);
        let entry = |output: OutputId| {
            read.outputs
                .iter()
                .find(|entry| entry.output == u32::from(output.to_raw()))
                .cloned()
                .unwrap_or_else(|| panic!("the stage {} said", output.to_raw()))
        };
        let leaving = entry(grouped_at);
        assert_eq!(
            (
                leaving.place.generation,
                leaving.place.leaving,
                leaving.place.group
            ),
            (0, true, Some(9))
        );
        let kept = entry(plain_at);
        assert_eq!((kept.place.leaving, kept.place.group), (false, None));
        assert_eq!(read.conductor.tallies.events.stages_added, 2);
        assert_eq!(
            read.conductor.tallies.stage_requests_in_flight, 0,
            "both answers read"
        );
        assert_eq!(
            read.conductor.tallies.stage_requests_max,
            OutputBoardSettings::default().stage_requests_max
        );
        drop(shots_held);
        rig.settle(Nanos(start.0 + 2 * MS));
        let read = status(&registry);
        assert_eq!(read.outputs.len(), 1, "a stage gone is said no more");
        assert_eq!(read.conductor.tallies.events.stages_removed, 1);
    });
}

#[test]
fn a_cycle_without_stage_news_allocates_nothing() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let shots = Arc::new(Shots::default());
        let leases: Vec<StageLease> = [("first", Some(1)), ("second", Some(1)), ("apart", None)]
            .into_iter()
            .zip(1..)
            .map(|((name, group), id)| {
                deposit(
                    &board,
                    asked(
                        name,
                        Window::new(MS, group),
                        shot_graph(&rig.scheduler, &shots, id),
                    ),
                )
            })
            .collect();
        let start = rig.conductor.time().0;
        let mut now = start;
        let mut play = |rig: &mut Rig, cycles: u64| {
            for _ in 0..cycles {
                now += MS / 3;
                rig.settle(Nanos(now));
            }
        };
        play(&mut rig, 300);
        let before = shots.done();
        let allocations = allocations_of!(|| play(&mut rig, 3_000));
        assert_eq!(
            allocations, 0,
            "a cycle without news of the stages allocates nothing"
        );
        assert!(shots.done() > before, "the stages drew, in turn");
        assert!(rig.conductor.status().group_waits > 0, "the group waited");
        drop(leases);
    });
}

#[test]
fn the_board_lends_the_compiler_of_its_conductor() {
    within(|| {
        let scheduler = start_scheduler(&config(2, None));
        let (board, handle) = board_on(&scheduler, &OutputBoardSettings::default());
        assert!(board.graph_compiler().is_none(), "no conductor took it yet");
        let conductor = conductor_on(&scheduler, board.clone(), &handle, ConductorDrive::Owned);
        let mut rig = Rig {
            conductor,
            scheduler,
            services: NoServices,
        };
        let Some(compiler) = board.graph_compiler() else {
            panic!("the conductor lent its compiler");
        };
        // A module compiles the graph of its stage and binds it, on its own thread.
        let drawn = Arc::new(AtomicU64::new(0));
        let seen = Arc::clone(&drawn);
        let spec = GraphSpec::new(
            "test.compiled",
            vec![exclusive_node("test.compiled", TEST_MODULE, move |_, _| {
                seen.fetch_add(1, Ordering::AcqRel);
                Ok(ExclusiveOutcome::Finish)
            })],
        );
        let graph = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    compiler
                        .compile_graph(spec)
                        .ok()
                        .and_then(|compiled| compiled.bind(&mut ()).ok())
                })
                .join()
                .ok()
                .flatten()
        });
        let Some(graph) = graph else {
            panic!("compiled and bound by the compiler lent");
        };
        let mut lease = deposit(
            &board,
            asked("window", Window::new(1_000 * MS, None), graph),
        );
        let start = rig.conductor.time();
        rig.cycle(start);
        let _ = added(&mut lease);
        rig.settle(Nanos(start.0 + MS));
        assert_eq!(
            drawn.load(Ordering::Acquire),
            1,
            "the stage drew by its graph"
        );
    });
}

#[test]
fn a_stage_that_leaves_asks_no_image_while_the_main_lot_is_out() {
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
        let probe = Arc::new(Probe::default());
        let track = rig.add_track_with(
            l2_common::spec("stages.held", Rate::whole(120), StepMode::Fixed, true),
            &probe,
            service,
            Vec::new(),
        );
        let shots = Arc::new(Shots::default());
        let window = Window::new(MS, None);
        let calls = Arc::clone(&window.asked);
        let mut lease = deposit(
            &board,
            asked("window", window, shot_graph(&rig.scheduler, &shots, 1)),
        );
        let shots_held = Lift::holding(&shots.hold);
        let start = rig.conductor.time().0;
        rig.cycle(Nanos(start));
        let _ = added(&mut lease);
        wait_for("its image out", || shots.seen.locked().len() == 1);
        // Its lease dropped, its image out: marked leaving, kept.
        drop(lease);
        rig.cycle(Nanos(start + MS));
        let asked_then = calls.load(Ordering::Acquire);
        // The main lot out, then the image home: the removal waits for the lot, the window is due
        // at each cycle, and nothing asks it an image.
        let release = Lift::holding(&held);
        rig.ask_service(track);
        rig.cycle(Nanos(start + 2 * MS));
        drop(shots_held);
        wait_for("its image ended", || shots.done() == 1);
        for ms in 3..10 {
            rig.cycle(Nanos(start + ms * MS));
        }
        assert_eq!(rig.conductor.in_flight(), 1, "the lot of service alone out");
        assert_eq!(calls.load(Ordering::Acquire), asked_then, "no image asked");
        assert_eq!(rig.conductor.stage_count(), 1, "kept while the lot is out");
        drop(release);
        rig.settle(Nanos(start + 10 * MS));
        assert_eq!(rig.conductor.stage_count(), 0, "gone at the lot's return");
        assert_eq!(calls.load(Ordering::Acquire), asked_then, "no image asked");
    });
}

#[test]
fn an_activity_taken_as_its_stage_leaves_keeps_no_place() {
    within(|| {
        // One place of activity per stage: a place left taken would refuse the next stage's.
        let settings = OutputBoardSettings {
            activity_holders_max: 1,
            ..OutputBoardSettings::default()
        };
        let (mut rig, board) = board_rig(&config(2, None), &settings, ConductorDrive::Owned);
        let start = rig.conductor.time().0;
        // The taking sweeps the removal: each round starts it later by `STEP_NS`, up to `SWEEP`
        // steps; rounds go on until both issues are seen, within the bound of a wait.
        const STEP_NS: u64 = 20;
        const SWEEP: u64 = 500;
        let (mut taken, mut refused) = (0, 0);
        let started = Instant::now();
        let mut round = 0;
        while taken == 0 || refused == 0 {
            assert!(
                started.elapsed() < TEST_WAIT_LIMIT,
                "both issues not seen within the bound: {taken} taken, {refused} refused"
            );
            let now = Nanos(start + 2 * round * MS);
            let mut lease = deposit(&board, quiet(&rig.scheduler, "window"));
            rig.settle(now);
            let (output, generation) = added(&mut lease);
            let activity = board
                .output_activity(output, generation, ACTIVITY_MODULE)
                .unwrap_or_else(|error| panic!("{error}"));
            let arrived = AtomicU32::new(0);
            let key = std::thread::scope(|scope| {
                let racing = scope.spawn(|| {
                    meet(&arrived, 2);
                    spin_for(round % SWEEP * STEP_NS);
                    activity.register("camera")
                });
                meet(&arrived, 2);
                drop(lease);
                rig.cycle(Nanos(now.0 + MS / 2));
                racing
                    .join()
                    .unwrap_or_else(|_| panic!("round {round}: the taking panicked"))
            });
            assert_eq!(
                rig.conductor.stage_count(),
                0,
                "round {round}: the stage left"
            );
            match &key {
                Ok(key) => {
                    taken += 1;
                    assert!(
                        !key.hold().holds(),
                        "round {round}: a key of a stage gone holds nothing"
                    );
                }
                Err(error) => {
                    assert_eq!(error.code, codes::UNKNOWN_OUTPUT, "round {round}");
                    refused += 1;
                }
            }
            // The next stage takes the place again: its one place of activity is free, the old key
            // still kept.
            let mut next = deposit(&board, quiet(&rig.scheduler, "window"));
            rig.settle(Nanos(now.0 + MS));
            let (again, generation) = added(&mut next);
            let fresh = board
                .output_activity(again, generation, ACTIVITY_MODULE)
                .and_then(|activity| activity.register("camera"));
            assert!(
                fresh.is_ok(),
                "round {round}: the place of activity of the stage gone was given back"
            );
            drop((fresh, key, next));
            rig.settle(Nanos(now.0 + 3 * MS / 2));
            round += 1;
        }
    });
}

/// How long a track in lockstep without a stage is watched for a lot: four steps of the track at
/// 120 steps a second.
const STEPS_WATCHED: core::time::Duration = core::time::Duration::from_millis(4 * 1000 / 120);

/// A conductor in lockstep, two steps per image, on a board, its scheduler of two workers of the
/// frame, driven as `drive`; a track at 120 steps a second that plays.
fn lockstep_rig(drive: ConductorDrive) -> (Rig, OutputBoard, TrackId, Arc<Probe>) {
    let settings = lockstep(2);
    let (mut rig, board) = board_rig_with(
        &config(2, None),
        &OutputBoardSettings::default(),
        drive,
        &settings,
    );
    let probe = Arc::new(Probe::default());
    let service = idle_service(&rig.scheduler);
    let track = rig.add_track("stages.lockstep", Rate::whole(120), false, &probe, service);
    (rig, board, track, probe)
}

#[test]
fn a_track_in_lockstep_waits_without_a_stage_then_plays_with_the_next() {
    within_alone(|| {
        let (mut rig, board, track, probe) = lockstep_rig(ConductorDrive::Owned);
        let registry = Arc::new(watched(&mut rig, &board));
        let shots = Arc::new(Shots::default());
        // The first stage deposited before the loop starts: applied at its first cycle.
        let first = deposit(&board, drawing(&rig.scheduler, &shots, "main", 1));
        let steps = Arc::new(AtomicU64::new(0));
        let done = Arc::new(AtomicBool::new(false));
        let seen = Arc::clone(&steps);
        let module = {
            let (board, shots, probe, done, registry) = (
                board.clone(),
                Arc::clone(&shots),
                Arc::clone(&probe),
                Arc::clone(&done),
                Arc::clone(&registry),
            );
            let second = drawing(&rig.scheduler, &shots, "window", 2);
            // Whether a lot of the track is out, and its lots of steps, as the loop last wrote
            // them.
            let lots_of = move || {
                status(&registry)
                    .tracks
                    .iter()
                    .find(|entry| entry.track == u32::from(track.to_raw()))
                    .map(|entry| (entry.counts.in_flight, entry.counts.step_lots))
            };
            std::thread::spawn(move || {
                // The loop below stops as this thread ends, done or not: a wait that fails
                // stops it too, and the test fails with the message of that wait.
                let _done = Lift::releasing(&done);
                // The four waits of this thread follow one another inside the wait of the loop
                // below (`run_until`, `TEST_WAIT_LIMIT`): one deadline for all, the bound of an
                // inner wait, so that they end before it and the message read is theirs.
                let deadline = Instant::now() + TEST_INNER_WAIT_LIMIT;
                let mut first = first;
                wait_by(deadline, "images of the first stage", || shots.of(1) >= 3);
                let (output, generation) = added(&mut first);
                drop(first);
                wait_by(deadline, "the first stage gone", || {
                    gone(&board, output, generation)
                });
                // The last turn in flight comes back, then none more leaves: no lot of the track
                // out, and its steps and lots read again the same a few steps of the track later.
                // No lot is out, so a loop that waits as it should launches nothing whatever the
                // load; a loop that still played would launch one within these steps.
                wait_by(deadline, "no lot of the track out", || {
                    lots_of().is_some_and(|(out, _)| !out)
                });
                let (lots, before) = (lots_of(), probe.steps_of(track).len());
                std::thread::sleep(STEPS_WATCHED);
                assert_eq!(lots_of(), lots, "no lot of steps without a stage");
                assert_eq!(
                    probe.steps_of(track).len(),
                    before,
                    "no step without a stage"
                );
                // The loop goes on without a stage: a request deposited now is applied.
                seen.store(before as u64, Ordering::Release);
                let mut second = deposit(&board, second);
                wait_by(deadline, "images of the second stage", || shots.of(2) >= 3);
                let _ = added(&mut second);
                second
            })
        };
        let watched = Arc::clone(&done);
        rig.run_until(TEST_WAIT_LIMIT, move || watched.load(Ordering::Acquire));
        let second = module
            .join()
            .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
        assert!(
            probe.steps_of(track).len() as u64 > steps.load(Ordering::Acquire),
            "the track played again with the second stage"
        );
        drop(second);
    });
}

#[test]
fn a_track_in_lockstep_led_by_its_host_waits_without_a_stage() {
    within(|| {
        let (mut rig, board, track, probe) = lockstep_rig(ConductorDrive::Host);
        let shots = Arc::new(Shots::default());
        let mut at = rig.conductor.time().0;
        // Images the host asks, a millisecond apart, until `done`, within the bound of a wait.
        let mut host_until = |rig: &mut Rig, what: &str, done: &dyn Fn(&Rig) -> bool| {
            wait_for(what, || {
                let _ = host_image(rig, &mut at);
                done(rig)
            });
        };
        let mut first = deposit(&board, drawing(&rig.scheduler, &shots, "main", 1));
        host_until(&mut rig, "images of the first stage", &|_| shots.of(1) >= 3);
        let (output, generation) = added(&mut first);
        assert!(
            !probe.steps_of(track).is_empty(),
            "the track played with its stage"
        );
        drop(first);
        // The image that removes the stage launches no lot of steps, nor does any after it.
        let started = Instant::now();
        let lots = loop {
            let lots = step_lots(&rig, track);
            host_until(&mut rig, "one image", &|_| true);
            if gone(&board, output, generation) {
                break lots;
            }
            assert!(
                started.elapsed() < TEST_WAIT_LIMIT,
                "the first stage never left"
            );
        };
        host_until(&mut rig, "its lots back", &|rig| {
            rig.conductor.in_flight() == 0
        });
        // Without a stage: no error, no step, its game time still.
        let steps = probe.steps_of(track).len();
        for _ in 0..6 {
            host_until(&mut rig, "nothing out", &|rig| {
                rig.conductor.in_flight() == 0
            });
        }
        assert_eq!(
            step_lots(&rig, track),
            lots,
            "no lot of steps without a stage"
        );
        assert_eq!(
            probe.steps_of(track).len(),
            steps,
            "no step without a stage"
        );
        // At a later cycle, a stage asked: the turn starts again.
        let mut second = deposit(&board, drawing(&rig.scheduler, &shots, "window", 2));
        host_until(&mut rig, "images of the second stage", &|_| {
            shots.of(2) >= 3
        });
        let _ = added(&mut second);
        assert!(probe.steps_of(track).len() > steps, "the track plays again");
    });
}

/// A conductor started in lockstep, its stage come and gone: lockstep stays in force (A42.8), so
/// a track added then is born in lockstep and waits as the other, every image of the host `Ok`
/// (`007-temps-du-film-et-horloges.md`, the precision beside A42.8).
#[test]
fn a_track_born_in_a_lockstep_started_whose_stage_left_waits_as_the_others() {
    within(|| {
        let (mut rig, board, _, _) = lockstep_rig(ConductorDrive::Host);
        let shots = Arc::new(Shots::default());
        let mut at = rig.conductor.time().0;
        let mut first = deposit(&board, drawing(&rig.scheduler, &shots, "main", 1));
        wait_for("images of the stage", || {
            let _ = host_image(&mut rig, &mut at);
            shots.of(1) >= 3
        });
        let (output, generation) = added(&mut first);
        drop(first);
        wait_for("the stage gone", || {
            let _ = host_image(&mut rig, &mut at);
            gone(&board, output, generation) && rig.conductor.in_flight() == 0
        });
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let born = rig.add_track("stages.born", Rate::whole(120), false, &probe, service);
        assert_eq!(
            rig.track_clock(born).mode(),
            ClockMode::Lockstep,
            "born in lockstep in force"
        );
        for _ in 0..6 {
            // An image of the host fails the test on an error of the cycle.
            let _ = host_image(&mut rig, &mut at);
        }
        assert!(probe.steps_of(born).is_empty(), "it waits without a stage");
    });
}

#[test]
fn a_stage_removed_gives_its_returns_to_the_service() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let probe = Arc::new(Probe::default());
        let track = rig.add_track("stages.returns", Rate::whole(120), true, &probe, service);
        let start = rig.conductor.time().0;
        let mut lease = deposit(&board, quiet(&rig.scheduler, "window"));
        rig.settle(Nanos(start));
        let (output, _) = added(&mut lease);
        // Buffers of settings its image applied, in its list of returns at home.
        let mut version = {
            let mut settings = script.settings.locked();
            let _ = settings.track_born(track, "main");
            settings.written("trial.track.weight@main", 7)
        };
        let mut applied = 0;
        if let Some(input) = rig.conductor.image_input(output) {
            for delta in version.drain() {
                assert!(input.returns.push(delta).is_ok(), "room for the buffer");
                applied += 1;
            }
        }
        assert!(applied > 0, "buffers applied");
        drop(lease);
        rig.settle(Nanos(start + MS));
        assert_eq!(rig.conductor.stage_count(), 0);
        let before = script.given_back.load(Ordering::Acquire);
        rig.ask_service(track);
        rig.settle(Nanos(start + 2 * MS));
        assert_eq!(
            script.given_back.load(Ordering::Acquire),
            before + applied,
            "the buffers of the stage gone back to the service"
        );
    });
}

#[test]
fn a_conductor_dropped_without_close_refuses_what_waits() {
    within(|| {
        let scheduler = start_scheduler(&config(2, None));
        let (board, _handle, conductor) =
            owned_conductor(&scheduler, &OutputBoardSettings::default());
        let mut waiting = deposit(&board, quiet(&scheduler, "waiting"));
        drop(conductor);
        assert_eq!(
            waiting.state(),
            StageState::Refused(codes::CONDUCTOR_CLOSED)
        );
        assert!(
            board.add_stage(quiet(&scheduler, "late")).is_err(),
            "a request after it comes back at once"
        );
        // A request that races the drop ends refused or given back, never waiting.
        drop(scheduler);
        race_a_deposit_against(|conductor, _| drop(conductor));
    });
}

#[test]
fn a_stage_removed_in_play_allocates_nothing() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        // A track that plays, whose rings follow the stages, and a stage that stays.
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let _track = rig.add_track("stages.alloc", Rate::whole(120), false, &probe, service);
        let mut kept = deposit(&board, quiet(&rig.scheduler, "kept"));
        let mut now = rig.conductor.time().0;
        let mut turn = |rig: &mut Rig| {
            now += MS;
            rig.settle(Nanos(now));
            now
        };
        // A stage added and removed once: what the scheduler keeps for a slot of graph given back
        // is made then (its own lists, outside the conductor).
        let mut first = deposit(&board, quiet(&rig.scheduler, "window"));
        let _ = turn(&mut rig);
        let _ = added(&mut first);
        drop(first);
        let _ = turn(&mut rig);
        let mut lease = deposit(&board, quiet(&rig.scheduler, "window"));
        let _ = turn(&mut rig);
        let _ = added(&mut lease);
        let _ = added(&mut kept);
        let at = turn(&mut rig);
        // The drop of the lease and the cycle that removes the stage, in play.
        let mut lease = Some(lease);
        let allocations = allocations_of!(|| {
            drop(lease.take());
            rig.cycle(Nanos(at + MS));
        });
        assert_eq!(
            rig.conductor.stage_count(),
            1,
            "the stage removed, the other kept"
        );
        assert_eq!(allocations, 0, "a removal in play allocates nothing");
        drop(kept);
    });
}
