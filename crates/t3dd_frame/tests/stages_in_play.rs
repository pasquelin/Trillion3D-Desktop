//! The output stages a module adds and removes while the conductor runs (`docs/design/frame.md`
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

use t3dd_base::{ModuleName, Nanos, Rate};
use t3dd_command::test_support::{call_now, listen, local_person, result_of, test_registry};
use t3dd_command::{CallRequest, Registry, SourceId};
use t3dd_frame::commands::{FRAME_SET, FrameStatus, StatusBoard};
use t3dd_frame::conductor::{
    ConductorDrive, ConductorWaiter, FrameConductor, FrameSettings, ImageGroup, ImageReport,
    ImageRequest, LatenessReader, LatenessWindow, NoServices, OutputBoard, OutputId, OutputRedraw,
    OutputStage, StageLease, StageRequest, StageState, WaitMethod, WaitPrecision, WakeCause,
    WakeHandle,
};
use t3dd_frame::settings::OutputBoardSettings;
use t3dd_settings::PublishedCopies;
use t3dd_tasks::test_support::exclusive_node;
use t3dd_tasks::{
    AttachedRole, BoundGraph, CoreOccupancy, ExclusiveOutcome, GraphSpec, Scheduler,
    SchedulerConfig, graph_codes,
};

use l2_common::settings::key;
use l2_common::{
    INNER_LIMIT, MODULE, Probe, Rig, config, graph_of, locked, wait_for, wakes, within,
};

/// A millisecond, in nanoseconds: what the cycles of these tests move their time by.
const MS: u64 = 1_000_000;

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
        locked(&self.seen)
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
        locked(&shots.seen).push(id);
        // Held at most half the bound of a wait of the tests: a test that fails still ends with
        // its own message.
        let held = Instant::now();
        while shots.hold.load(Ordering::Acquire) && held.elapsed() < INNER_LIMIT / 2 {
            std::thread::yield_now();
        }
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

/// A stage never due: what the tests that add and remove stages by the thousand add.
struct Quiet;

impl OutputStage for Quiet {
    fn image_due(&mut self, _: Nanos) -> Option<ImageRequest> {
        None
    }

    fn next_due(&self) -> Option<Nanos> {
        None
    }

    fn rate(&self) -> Option<Rate> {
        None
    }

    fn image_done(&mut self, _: &ImageReport, _: &PublishedCopies) {}

    fn redraw(&self) -> OutputRedraw {
        OutputRedraw::OnDemand
    }
}

/// Waits until `count` threads arrived at `arrived`, spinning: they leave together, within a few
/// tens of nanoseconds, never after the wake of a sleeping thread. One use per counter.
fn meet(arrived: &AtomicU32, count: u32) {
    arrived.fetch_add(1, Ordering::AcqRel);
    while arrived.load(Ordering::Acquire) < count {
        core::hint::spin_loop();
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
        name: key(name),
        stage: Box::new(stage),
        graph,
    }
}

/// A request of a quiet stage named `name`, its graph drawing nothing.
fn quiet(scheduler: &Scheduler, name: &str) -> StageRequest {
    asked(
        name,
        Quiet,
        graph_of(scheduler, "test.quiet", |_, _| Ok(ExclusiveOutcome::Finish)),
    )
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

/// A waiter that parks the thread until its deadline and is woken by `handle`: two conductors
/// made one after the other on one board wake the same handle.
struct SharedWait {
    clock: t3dd_base::MonotonicClock,
    handle: WakeHandle,
    window: LatenessWindow,
}

impl ConductorWaiter for SharedWait {
    fn wait_until(&mut self, deadline: Option<Nanos>) -> WakeCause {
        let Some(deadline) = deadline else {
            std::thread::park();
            return WakeCause::Woken;
        };
        let now = self.clock.now();
        if now < deadline {
            std::thread::park_timeout(core::time::Duration::from_nanos(deadline.0 - now.0));
        }
        self.window.outcome(self.clock.now(), Some(deadline))
    }

    fn wake_handle(&self) -> WakeHandle {
        self.handle.clone()
    }

    fn precision(&self) -> WaitPrecision {
        self.window.precision(WaitMethod::Park)
    }

    fn lateness(&self) -> LatenessReader {
        self.window.reader(WaitMethod::Park)
    }
}

/// A scheduler of `config` started on the machine of the tests.
fn scheduler(config: &SchedulerConfig) -> Scheduler {
    Scheduler::start(config, &t3dd_topology::test_support::one_level_machine(8))
        .unwrap_or_else(|error| panic!("the scheduler did not start: {error}"))
}

/// A conductor on `scheduler`, the calling thread attached as its conductor, on `board`, woken
/// by `handle`, driven as `drive`.
fn conductor_on(
    scheduler: &Scheduler,
    board: OutputBoard,
    handle: &WakeHandle,
    drive: ConductorDrive,
) -> FrameConductor {
    let settings = FrameSettings::default();
    let attached = scheduler
        .attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)
        .unwrap_or_else(|error| panic!("the conductor was not attached: {error}"));
    let waiter = SharedWait {
        clock: scheduler.clock(),
        handle: handle.clone(),
        window: LatenessWindow::new(wakes(settings.wait_precision_window)),
    };
    FrameConductor::with_output_board(
        &settings,
        Box::new(waiter),
        attached,
        scheduler,
        drive,
        board,
    )
    .unwrap_or_else(|error| panic!("the conductor did not start: {error}"))
}

/// A board of `board_settings` and a rig on it, its scheduler of `config`: the board, given to
/// the modules, is made before the conductor, as a host makes it.
fn board_rig(config: &SchedulerConfig, board_settings: &OutputBoardSettings) -> (Rig, OutputBoard) {
    let scheduler = scheduler(config);
    let handle = WakeHandle::of_current_thread();
    let board = OutputBoard::new(handle.clone(), scheduler.clock(), 4, board_settings);
    let conductor = conductor_on(&scheduler, board.clone(), &handle, ConductorDrive::Owned);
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

/// Cycles at `now` until the images of `shots` launched are all back and taken: at most `spins`
/// cycles; the test fails past the bound of a wait.
fn settle_images(rig: &mut Rig, now: Nanos) {
    let started = Instant::now();
    loop {
        rig.cycle(now);
        if rig.conductor.in_flight() == 0 {
            return;
        }
        assert!(
            started.elapsed() < INNER_LIMIT,
            "the images never came back"
        );
        std::thread::yield_now();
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

/// What `frame.status` answers now.
fn status(registry: &Registry) -> FrameStatus {
    let envelope = call_now(
        registry,
        &mut local_person(false),
        CallRequest::json("frame.status", "{}"),
    );
    result_of("frame.status", &envelope).unwrap_or_else(|said| panic!("{said}"))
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
        let lease: Arc<Mutex<Option<StageLease>>> = Arc::new(Mutex::new(None));
        let held = Arc::new(AtomicBool::new(true));
        let service = {
            let (pending, lease, held, board) = (
                Arc::clone(&pending),
                Arc::clone(&lease),
                Arc::clone(&held),
                board.clone(),
            );
            graph_of(&rig.scheduler, "test.deposit", move |_, _| {
                if let Some(request) = locked(&pending).take() {
                    *locked(&lease) = Some(deposit(&board, request));
                }
                let started = Instant::now();
                while held.load(Ordering::Acquire) && started.elapsed() < INNER_LIMIT / 2 {
                    std::thread::yield_now();
                }
                Ok(ExclusiveOutcome::Finish)
            })
        };
        let probe = Arc::new(Probe::default());
        let track = rig.add_track_with(
            l2_common::spec(
                "stages.main",
                Rate::whole(120),
                t3dd_frame::clock::StepMode::Fixed,
                true,
            ),
            &probe,
            service,
            Vec::new(),
        );
        assert_eq!(rig.conductor.main_track(), Some(track));
        let start = rig.conductor.time();
        rig.ask_service(track);
        rig.cycle(start);
        wait_for("the request deposited", || locked(&lease).is_some());
        // The lot of service is out: the stage waits for its return, however many cycles.
        for ms in 1..5 {
            rig.cycle(Nanos(start.0 + ms * MS));
        }
        assert_eq!(
            rig.conductor.stage_count(),
            0,
            "not added while the lot is out"
        );
        let state = locked(&lease).as_mut().map(StageLease::state);
        assert_eq!(state, Some(StageState::Waiting));
        held.store(false, Ordering::Release);
        rig.settle(Nanos(start.0 + 5 * MS));
        let state = locked(&lease).as_mut().map(StageLease::state);
        let Some(StageState::Added { output, generation }) = state else {
            panic!("added at the return of the lot: {state:?}");
        };
        assert_eq!((output.to_raw(), generation), (0, 0));
        assert_eq!(rig.conductor.stage_count(), 1);
        // It draws.
        settle_images(&mut rig, Nanos(start.0 + 6 * MS));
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
        shots.hold.store(true, Ordering::Release);
        let start = rig.conductor.time();
        rig.cycle(start);
        let (output, _) = added(&mut lease);
        let activity = board
            .output_activity(output, ACTIVITY_MODULE)
            .unwrap_or_else(|error| panic!("{error}"));
        let key = activity
            .register("camera")
            .unwrap_or_else(|error| panic!("{error}"));
        wait_for("its image out", || locked(&shots.seen).len() == 1);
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
        shots.hold.store(false, Ordering::Release);
        settle_images(&mut rig, Nanos(start.0 + 10 * MS));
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
                .output_activity(output, ACTIVITY_MODULE)
                .err()
                .map(|error| error.code.as_str()),
            Some("frame.unknown_output"),
            "its places of activity given back with it"
        );
        let hold = key.hold();
        assert!(!hold.holds(), "the key of a stage gone holds nothing");
        assert_eq!(rig.conductor.status().stages_removed, 1);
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
        assert_eq!((status.stages_added, status.stages_removed), (3, 3));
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
        let deposited = allocation_counter::measure(|| {
            if let Some(request) = request.take() {
                lease = board.add_stage(request).ok();
            }
        });
        assert!(lease.is_some(), "deposited");
        let dropped = allocation_counter::measure(|| drop(lease.take()));
        assert_eq!(
            (deposited.count_total, dropped.count_total),
            (0, 0),
            "nothing allocated by the deposit nor by the drop"
        );
        let start = rig.conductor.time();
        rig.settle(start);
        assert_eq!(rig.conductor.stage_count(), 0, "nothing added");
        assert_eq!(rig.conductor.status().stages_added, 0);
        let conductor = status(&registry).conductor;
        assert_eq!(
            (
                conductor.stage_requests_cancelled,
                conductor.stage_requests_in_flight
            ),
            (1, 0),
            "cancelled, its case given back"
        );
    });
}

#[test]
fn a_lease_dropped_while_its_stage_is_added_never_leaks_it() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let start = rig.conductor.time().0;
        let bound = OutputBoardSettings::default().stage_requests_max;
        const ROUNDS: u64 = 3_000;
        // The drops sweep the application of the requests, which the conductor answers one after
        // the other: each round starts them later, by steps of this many nanoseconds, up to
        // `SWEEP` steps.
        const STEP_NS: u64 = 25;
        const SWEEP: u64 = 400;
        for round in 0..ROUNDS {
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
            // The drops applied, wherever they fell.
            rig.cycle(Nanos(start + round * MS + MS / 2));
        }
        assert_eq!(rig.conductor.stage_count(), 0, "no stage left");
        let status = rig.conductor.status();
        assert_eq!(
            status.stages_added, status.stages_removed,
            "each stage added was removed"
        );
        // Every case free: the bound of requests in flight taken whole.
        let leases: Vec<StageLease> = (0..OutputBoardSettings::default().stage_requests_max)
            .map(|_| deposit(&board, quiet(&rig.scheduler, "window")))
            .collect();
        drop(leases);
    });
}

#[test]
fn a_lease_read_gives_its_case_back() {
    within(|| {
        let (mut rig, board) = board_rig(&config(2, None), &bounded(1));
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
        let (mut rig, board) = board_rig(&config, &bounded(1));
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
        assert_eq!(
            again.state(),
            StageState::Refused(graph_codes::PORT_TABLE_FULL)
        );
    });
}

#[test]
fn an_old_lease_never_removes_a_place_taken_again() {
    within(|| {
        let scheduler = scheduler(&config(2, None));
        let handle = WakeHandle::of_current_thread();
        let board = OutputBoard::new(
            handle.clone(),
            scheduler.clock(),
            4,
            &OutputBoardSettings::default(),
        );
        let mut conductor = conductor_on(&scheduler, board.clone(), &handle, ConductorDrive::Owned);
        let mut old = deposit(&board, quiet(&scheduler, "window"));
        let start = conductor.time();
        let _ = conductor.cycle(&scheduler, &mut NoServices, start);
        let (place, generation) = added(&mut old);
        // Its stage leaves with the conductor; another conductor on the board takes the place
        // again, one generation higher, while the old lease still lives.
        let _ = conductor
            .close(&scheduler, &mut NoServices)
            .unwrap_or_else(|error| panic!("{error}"));
        let mut again = conductor_on(&scheduler, board.clone(), &handle, ConductorDrive::Owned);
        let taken = again
            .add_output_stage(
                &scheduler,
                key("window"),
                Box::new(Quiet),
                graph_of(&scheduler, "test.quiet", |_, _| {
                    Ok(ExclusiveOutcome::Finish)
                }),
            )
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(taken, place, "the place taken again");
        let _ = generation;
        drop(old);
        for ms in 1..5 {
            let _ = again.cycle(&scheduler, &mut NoServices, Nanos(start.0 + ms * MS));
        }
        assert_eq!(again.stage_count(), 1, "the old lease removed nothing");
        let _ = again
            .close(&scheduler, &mut NoServices)
            .unwrap_or_else(|error| panic!("{error}"));
    });
}

#[test]
fn a_full_board_gives_the_request_back() {
    within(|| {
        let (mut rig, board) = board_rig(&config(2, None), &bounded(1));
        let registry = watched(&mut rig, &board);
        let first = deposit(&board, quiet(&rig.scheduler, "first"));
        let Err(back) = board.add_stage(quiet(&rig.scheduler, "second")) else {
            panic!("a second request in flight passed the bound of one");
        };
        assert_eq!(back.name, key("second"), "the request comes back whole");
        let start = rig.conductor.time();
        rig.settle(start);
        let conductor = status(&registry).conductor;
        assert_eq!(
            (
                conductor.stage_requests_refused,
                conductor.stage_requests_in_flight,
                conductor.stage_requests_max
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
        let (mut rig, board) = board_rig(&config, &OutputBoardSettings::default());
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
            let mut node =
                exclusive_node("test.unplaced", MODULE, |_, _| Ok(ExclusiveOutcome::Finish));
            node.affinity = Some(gone);
            t3dd_tasks::test_support::bound(scheduler, GraphSpec::new("test.unplaced", vec![node]))
        };
        // The first stage fits the port the conductor started with.
        let mut main = deposit(&board, quiet(&rig.scheduler, "main"));
        rig.settle(start);
        let _ = added(&mut main);
        let slots_before = free_slots(&rig.scheduler);
        // Refused by the port: nothing of it was made.
        let mut by_port = deposit(&board, asked("wall", Quiet, unplaced(&rig.scheduler)));
        rig.settle(Nanos(start.0 + MS));
        assert_eq!(
            by_port.state(),
            StageState::Refused(graph_codes::PORT_TABLE_FULL)
        );
        // The port grown by a stage of the facade first, room for one more: the graph refused at
        // its installation, every step before it undone.
        drop(main);
        rig.settle(Nanos(start.0 + 2 * MS));
        let mut by_install = deposit(&board, asked("wall", Quiet, unplaced(&rig.scheduler)));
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
        let (mut rig, board) = board_rig(&config(2, None), &OutputBoardSettings::default());
        let events = Arc::new(
            test_registry(&[&FRAME_SET], Vec::new()).unwrap_or_else(|said| {
                panic!("{said}");
            }),
        );
        assert!(board.send_events_to(Arc::clone(&events)));
        let (topics, mut sorter) = listen(&events, &["frame.output_removed"], SourceId::live(7))
            .unwrap_or_else(|said| panic!("{said}"));
        let mut held = deposit(&board, quiet(&rig.scheduler, "held"));
        let start = rig.conductor.time();
        rig.settle(start);
        let (output, generation) = added(&mut held);
        let mut waiting = deposit(&board, quiet(&rig.scheduler, "waiting"));
        let (status, scheduler) = close(rig);
        assert_eq!(status.stages_removed, 1, "the stage held left");
        assert_eq!(
            waiting.state(),
            StageState::Refused(t3dd_frame::conductor::codes::CONDUCTOR_CLOSED)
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
        // A request that races the close ends refused or given back, never waiting: its case
        // taken last, after a scan of every case the refusals hold.
        drop(scheduler);
        let bound = 64;
        // One place of port: each stage past the first is refused, at once.
        let mut racing_config = config(2, None);
        racing_config.graph.ports_max = 1;
        let scheduler = self::scheduler(&racing_config);
        for round in 0..600 {
            let handle = WakeHandle::of_current_thread();
            let board = OutputBoard::new(handle.clone(), scheduler.clock(), 4, &bounded(bound));
            let mut conductor =
                conductor_on(&scheduler, board.clone(), &handle, ConductorDrive::Owned);
            let _ = conductor
                .add_output_stage(
                    &scheduler,
                    key("main"),
                    Box::new(Quiet),
                    graph_of(&scheduler, "test.quiet", |_, _| {
                        Ok(ExclusiveOutcome::Finish)
                    }),
                )
                .unwrap_or_else(|error| panic!("{error}"));
            // Every case but one held by a refusal not read: the scheduler's port is the
            // conductor's alone, so each stage more is refused.
            let refused: Vec<StageLease> = (1..bound)
                .map(|_| deposit(&board, quiet(&scheduler, "wall")))
                .collect();
            let now = conductor.time();
            let _ = conductor.cycle(&scheduler, &mut NoServices, now);
            let arrived = AtomicU32::new(0);
            let request = quiet(&scheduler, "racing");
            let racing = std::thread::scope(|scope| {
                let racing = scope.spawn(|| {
                    meet(&arrived, 2);
                    // A start a little later at each round: the deposit sweeps the close.
                    spin_for(round % 8 * 50);
                    board.add_stage(request).ok()
                });
                meet(&arrived, 2);
                let _ = conductor
                    .close(&scheduler, &mut NoServices)
                    .unwrap_or_else(|error| panic!("{error}"));
                racing.join().ok().flatten()
            });
            if let Some(mut racing) = racing {
                assert_ne!(
                    racing.state(),
                    StageState::Waiting,
                    "round {round}: a request deposited as the conductor closed waits for ever"
                );
            }
            drop(refused);
        }
    });
}

#[test]
fn a_place_taken_again_refuses_an_old_activity() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let board = rig.conductor.output_board();
        let start = rig.conductor.time();
        let mut first = deposit(&board, quiet(&rig.scheduler, "first"));
        rig.settle(start);
        let (place, _) = added(&mut first);
        let old = board
            .output_activity(place, ACTIVITY_MODULE)
            .unwrap_or_else(|error| panic!("{error}"));
        drop(first);
        let mut second = deposit(&board, quiet(&rig.scheduler, "second"));
        rig.settle(Nanos(start.0 + MS));
        let (again, _) = added(&mut second);
        assert_eq!(again, place, "the place taken again");
        assert_eq!(
            old.register("camera")
                .err()
                .map(|error| error.code.as_str()),
            Some("frame.unknown_output"),
            "an activity of the stage gone takes no place of the new one"
        );
        // The new stage's own activity takes its places.
        let new = board
            .output_activity(again, ACTIVITY_MODULE)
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
        for round in 0..20_u64 {
            // Both stages of the group and the stage apart due at the start of the round.
            let at = start + round * 10_000 * MS;
            grouped.hold.store(true, Ordering::Release);
            apart.hold.store(true, Ordering::Release);
            for cycle in 0..4 {
                rig.cycle(Nanos(at + cycle));
            }
            assert_eq!(
                rig.conductor.in_flight(),
                2,
                "round {round}: one image of the group out, and the stage apart's"
            );
            grouped.hold.store(false, Ordering::Release);
            apart.hold.store(false, Ordering::Release);
            // The other stage of the group draws once the first image is home.
            settle_images(&mut rig, Nanos(at + 4));
        }
        drop(leases);
        assert_eq!(grouped.most_out.load(Ordering::Acquire), 1);
        assert_eq!(
            (grouped.of(1), grouped.of(2)),
            (20, 20),
            "both drew at each round"
        );
    });
}

#[test]
fn a_led_image_waits_for_its_group() {
    within(|| {
        let scheduler = scheduler(&config(2, None));
        let handle = WakeHandle::of_current_thread();
        let board = OutputBoard::new(
            handle.clone(),
            scheduler.clock(),
            4,
            &OutputBoardSettings::default(),
        );
        let conductor = conductor_on(&scheduler, board, &handle, ConductorDrive::Host);
        let mut rig = Rig {
            conductor,
            scheduler,
            services: NoServices,
        };
        let shots = Arc::new(Shots::default());
        // The master, led by the host, and a window due at each image, in one group.
        let mut outputs = Vec::new();
        for (name, id) in [("main", 1), ("window", 2)] {
            let graph = shot_graph(&rig.scheduler, &shots, id);
            outputs.push(
                rig.conductor
                    .add_output_stage(
                        &rig.scheduler,
                        key(name),
                        Box::new(Window::new(0, Some(3))),
                        graph,
                    )
                    .unwrap_or_else(|error| panic!("{error}")),
            );
        }
        let (master, window) = (outputs[0], outputs[1]);
        let mut at = 0;
        let mut host = |rig: &mut Rig| {
            at += MS;
            rig.conductor
                .run_one_image(&rig.scheduler, &mut rig.services, Nanos(at), None)
                .unwrap_or_else(|error| panic!("{error}"))
        };
        let launched = |rig: &Rig, output: OutputId| {
            rig.conductor
                .output_images(output)
                .map_or(0, |(launched, _)| launched)
        };
        shots.hold.store(true, Ordering::Release);
        let first = host(&mut rig);
        assert!(first.image.is_some(), "the master's image left");
        assert_eq!(
            rig.conductor.in_flight(),
            1,
            "the window waits for the group"
        );
        shots.hold.store(false, Ordering::Release);
        wait_for("the master's image ended", || shots.done() == 1);
        shots.hold.store(true, Ordering::Release);
        // Until the window's turn comes: the image the host leads waits for it.
        let started = Instant::now();
        let turn = loop {
            let outcome = host(&mut rig);
            if launched(&rig, window) == 1 {
                break outcome;
            }
            assert!(started.elapsed() < INNER_LIMIT, "the window never drew");
            std::thread::yield_now();
        };
        assert!(turn.image.is_none(), "the led image waits for its group");
        assert_eq!(rig.conductor.in_flight(), 1, "the window's image alone out");
        shots.hold.store(false, Ordering::Release);
        let started = Instant::now();
        loop {
            let outcome = host(&mut rig);
            if launched(&rig, master) == 2 {
                assert!(
                    outcome.image.is_some(),
                    "the led image leaves with the group free"
                );
                break;
            }
            assert!(
                started.elapsed() < INNER_LIMIT,
                "the master never drew again"
            );
            std::thread::yield_now();
        }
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
        let leases: Vec<StageLease> = [("first", 1), ("second", 2)]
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
        for image in 0..40_u64 {
            let now = Nanos(start + image * MS);
            let started = Instant::now();
            // One image of the group at a time: the next leaves at the cycle that takes the last
            // back.
            while locked(&shots.seen).len() <= usize::try_from(image).unwrap_or(usize::MAX) {
                rig.cycle(now);
                assert!(started.elapsed() < INNER_LIMIT, "no image left");
                std::thread::yield_now();
            }
        }
        wait_for("the last image ended", || shots.done() == 40);
        let (first, second) = (shots.of(1), shots.of(2));
        assert!(
            first.abs_diff(second) <= 1 && first + second == 40,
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
        let events = Arc::new(
            test_registry(&[&FRAME_SET], Vec::new()).unwrap_or_else(|said| {
                panic!("{said}");
            }),
        );
        assert!(board.send_events_to(Arc::clone(&events)));
        let (topics, mut sorter) = listen(
            &events,
            &[
                "frame.output_added",
                "frame.output_removed",
                "frame.output_activity_released",
            ],
            SourceId::live(7),
        )
        .unwrap_or_else(|said| panic!("{said}"));
        let start = rig.conductor.time();
        let mut lease = deposit(&board, quiet(&rig.scheduler, "window"));
        rig.settle(start);
        let (output, generation) = added(&mut lease);
        let key = board
            .output_activity(output, ACTIVITY_MODULE)
            .and_then(|activity| activity.register("camera"))
            .unwrap_or_else(|error| panic!("{error}"));
        drop(lease);
        rig.settle(Nanos(start.0 + MS));
        events.sort_events(&mut sorter);
        // The words of each event of the topic of rank `rank` in `topics`.
        let words_of = |rank: usize| -> Vec<[u64; t3dd_command::EVENT_PAYLOAD_WORDS]> {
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
        shots.hold.store(true, Ordering::Release);
        let start = rig.conductor.time();
        rig.cycle(start);
        let (grouped_at, _) = added(&mut grouped);
        let (plain_at, _) = added(&mut plain);
        // Its lease dropped, its image out: it leaves.
        drop(grouped);
        wait_for("its image out", || locked(&shots.seen).len() == 1);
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
            (leaving.generation, leaving.leaving, leaving.group),
            (0, true, Some(9))
        );
        let kept = entry(plain_at);
        assert_eq!((kept.leaving, kept.group), (false, None));
        assert_eq!(read.conductor.stages_added, 2);
        assert_eq!(
            read.conductor.stage_requests_in_flight, 0,
            "both answers read"
        );
        assert_eq!(read.conductor.stage_requests_max, 16);
        shots.hold.store(false, Ordering::Release);
        settle_images(&mut rig, Nanos(start.0 + 2 * MS));
        let read = status(&registry);
        assert_eq!(read.outputs.len(), 1, "a stage gone is said no more");
        assert_eq!(read.conductor.stages_removed, 1);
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
        let allocations = allocation_counter::measure(|| play(&mut rig, 3_000));
        assert_eq!(
            allocations.count_total, 0,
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
        let scheduler = scheduler(&config(2, None));
        let handle = WakeHandle::of_current_thread();
        let board = OutputBoard::new(
            handle.clone(),
            scheduler.clock(),
            4,
            &OutputBoardSettings::default(),
        );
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
            vec![exclusive_node("test.compiled", MODULE, move |_, _| {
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
        settle_images(&mut rig, Nanos(start.0 + MS));
        assert_eq!(
            drawn.load(Ordering::Acquire),
            1,
            "the stage drew by its graph"
        );
    });
}
