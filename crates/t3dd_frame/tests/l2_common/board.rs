//! What the tests that ask the board of the outputs, as a module does, share: a board made before
//! its conductor, as a host makes it, and a rig on it; the requests of stages; the graphs of a node
//! that draws nothing, that holds or that no thread takes; and what `frame.status` and the events
//! say. Included by the programs that use all of it, beside `l2_common`.

use core::sync::atomic::AtomicBool;
use std::sync::Arc;

use t3dd_base::NanoDuration;
use t3dd_base::test_support::{TEST_MODULE, held_while, name_key};
use t3dd_command::test_support::{listen, result_at_once, test_registry};
use t3dd_command::{EventPayload, EventSorter, Registry, SourceId, TopicId};
use t3dd_frame::commands::{FRAME_SET, FrameStatus, FrameStatusCommand, StatusBoard};
use t3dd_frame::conductor::{
    ConductorDrive, ConductorStatus, FrameConductor, FrameSettings, NoServices, OutputBoard,
    OutputBoardDoor, OutputId, OutputStage, ParkWaiter, StageLease, StageRequest, StageState,
    WakeHandle,
};
use t3dd_frame::settings::OutputBoardSettings;
use t3dd_frame::track::FrameError;
use t3dd_tasks::test_support::{bound, exclusive_node};
use t3dd_tasks::{
    AttachedId, AttachedRole, BoundGraph, CoreOccupancy, ExclusiveOutcome, GraphSpec, RunInput,
    Scheduler, SchedulerConfig, TaskContext, TaskFault,
};

use crate::l2_common::{Rig, graph_of, start_scheduler, wakes};

/// The modules that hold activities on the board of the outputs of these tests.
const BOARD_MODULES: usize = 4;

/// A request of the stage `stage` named `name`, the graph of its image `graph`.
pub fn asked(name: &str, stage: impl OutputStage + 'static, graph: BoundGraph) -> StageRequest {
    StageRequest {
        name: name_key(name),
        stage: Box::new(stage),
        graph,
    }
}

/// A graph that draws nothing: the image of a quiet stage.
pub fn quiet_graph(scheduler: &Scheduler) -> BoundGraph {
    graph_of(scheduler, "test.quiet", |_, _| Ok(ExclusiveOutcome::Finish))
}

/// A graph of service whose lot does not end while `held` is set.
pub fn held_service(scheduler: &Scheduler, held: &Arc<AtomicBool>) -> BoundGraph {
    let held = Arc::clone(held);
    graph_of(scheduler, "test.held_service", move |_, _| {
        held_while(&held);
        Ok(ExclusiveOutcome::Finish)
    })
}

/// An attached thread of `scheduler` that left.
pub fn gone_thread(scheduler: &Scheduler) -> AttachedId {
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                scheduler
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
    })
    .unwrap_or_else(|| panic!("an attached thread had a place"))
}

/// A graph whose node, running `run`, is bound to `gone`, an attached thread that left: refused at
/// its installation.
pub fn unplaced_graph(
    scheduler: &Scheduler,
    gone: AttachedId,
    run: impl Fn(&TaskContext<'_>, &mut dyn RunInput) -> Result<ExclusiveOutcome, TaskFault>
    + Send
    + Sync
    + 'static,
) -> BoundGraph {
    let mut node = exclusive_node("test.unplaced", TEST_MODULE, run);
    node.affinity = Some(gone);
    bound(scheduler, GraphSpec::new("test.unplaced", vec![node]))
}

/// Deposits `request` on `board`: the test fails here when it comes back.
pub fn deposit(board: &OutputBoard, request: StageRequest) -> StageLease {
    match board.add_stage(request) {
        Ok(lease) => lease,
        Err(request) => panic!("the request of {} came back", request.name.as_str()),
    }
}

/// The stage of `lease` and the generation of its place, once added: the test fails otherwise.
pub fn added(lease: &mut StageLease) -> (OutputId, u32) {
    match lease.state() {
        StageState::Added { output, generation } => (output, generation),
        state => panic!("the stage was not added: {state:?}"),
    }
}

/// A conductor on `scheduler`, the calling thread attached as its conductor, on `board`, woken
/// by `handle`, driven as `drive`, of `settings`.
pub fn conductor_with(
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
pub fn try_conductor_with(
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

/// A board of `settings` on the clock of `scheduler`, woken by the handle of the calling thread,
/// and that handle: the board, given to the modules, is made before the conductor, as a host
/// makes it.
pub fn board_on(
    scheduler: &Scheduler,
    settings: &OutputBoardSettings,
) -> (OutputBoard, WakeHandle) {
    let handle = WakeHandle::of_current_thread();
    let board = OutputBoard::new(handle.clone(), scheduler.clock(), BOARD_MODULES, settings);
    (board, handle)
}

/// A board of `board_settings` and a rig on it, its scheduler of `config`, its conductor driven
/// as `drive`.
pub fn board_rig(
    config: &SchedulerConfig,
    board_settings: &OutputBoardSettings,
    drive: ConductorDrive,
) -> (Rig, OutputBoard) {
    board_rig_with(config, board_settings, drive, &FrameSettings::default())
}

/// The same, its conductor of `settings`.
pub fn board_rig_with(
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

/// The conductor of `rig` closed: its counts.
pub fn close(rig: Rig) -> (ConductorStatus, Scheduler) {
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

/// The registry of the commands `frame.*`, with the reading end of a board of the state set on
/// the conductor of `rig`, and the board of the outputs published.
pub fn watched(rig: &mut Rig, board: &OutputBoard) -> Registry {
    let (status, reader) = StatusBoard::new();
    rig.conductor.set_status_board(Some(Box::new(status)));
    test_registry(
        &[&FRAME_SET],
        vec![Box::new(reader), Box::new(OutputBoardDoor::of(board))],
    )
    .unwrap_or_else(|said| panic!("{said}"))
}

/// What `frame.status` answers now.
pub fn status(registry: &Registry) -> FrameStatus {
    result_at_once(registry, FrameStatusCommand::NAME, "{}")
}

/// A registry of the commands `frame.*` that `board` sends its events to, none listened to.
pub fn events_sent(board: &OutputBoard) -> Arc<Registry> {
    let events =
        Arc::new(test_registry(&[&FRAME_SET], Vec::new()).unwrap_or_else(|said| panic!("{said}")));
    assert!(board.send_events_to(Arc::clone(&events)));
    events
}

/// A registry that `board` sends its events to (`events_sent`), and the topics `names` listened to
/// in it, with their sorter.
pub fn events_of(
    board: &OutputBoard,
    names: &[&str],
) -> (Arc<Registry>, Vec<TopicId>, EventSorter) {
    let events = events_sent(board);
    let (topics, sorter) =
        listen(&events, names, SourceId::live(7)).unwrap_or_else(|said| panic!("{said}"));
    (events, topics, sorter)
}

/// The words of each event of `topics` that `events` sorted.
pub fn payloads_of(events: &Registry, topics: &[TopicId]) -> Vec<EventPayload> {
    events
        .read_events(topics, 0, usize::MAX)
        .events
        .iter()
        .map(|event| event.payload)
        .collect()
}
