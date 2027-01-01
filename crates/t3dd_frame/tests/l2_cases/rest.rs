//! The output at rest
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` and
//! `007-temps-du-film-et-horloges.md` and `008-api-publique.md`, `005-scene-immobile-et-latence.md` A22.2, 3, 5, 10, 12
//! and 13; A24.3 and 4): a stage that draws on demand draws only with news, rests
//! otherwise and is told so once, wakes at the first news, serves a time of display at its time,
//! and holds its activity by places that always come back; the board of the outputs is made before
//! the conductor, and its paths allocate nothing. The cycles are led by hand at instants given, but
//! for the wake of a conductor at rest, which runs its own loop.

#[path = "../l2_common/asleep.rs"]
mod asleep;

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use t3dd_base::test_support::allocations_of;
use t3dd_base::test_support::{Lift, TEST_WAIT_LIMIT};

use t3dd_alloc::{MemoryAccount, declare_account};
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::name_key;
use t3dd_base::{ModuleName, NanoDuration, Nanos, Rate, TickIndex, TrackId};
use t3dd_command::test_support::{call_now, listen, local_person, result_at_once, test_registry};
use t3dd_command::{CallRequest, Registry, SourceId, WayBack};
use t3dd_frame::clock::{SimClock, tick_start};
use t3dd_frame::commands::{ActivityClearResult, FRAME_SET, OutputActivityList};
use t3dd_frame::conductor::{
    ConductorDrive, ConductorWaiter, FrameConductor, FrameSettings, ImageReason, ImageReport,
    ImageRequest, NoServices, OutputBoard, OutputBoardDoor, OutputId, OutputRedraw, OutputStage,
    ParkWaiter, TrackGraphs, WakeHandle,
};
use t3dd_frame::publish::PublishChannel;
use t3dd_frame::service::ServiceContext;
use t3dd_frame::settings::OutputBoardSettings;
use t3dd_settings::{PublishTarget, PublishedCopies};
use t3dd_tasks::{AttachedRole, BoundGraph, CoreOccupancy, ExclusiveOutcome, Scheduler};

use crate::l2_common::settings::TrialSettings;
use crate::l2_common::{
    MS, Rig, config, graph_of, idle_service, image, images_made, lot, main_graph, spec, wakes,
    within, within_alone, world,
};
use asleep::put_to_sleep;

/// The module of the activities of the tests.
const MODULE: ModuleName = ModuleName("frame_test.rest");

/// What the image of a stage of these tests saw.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Drawn {
    /// When it started.
    at: u64,
    /// Whether it was drawn without news, asked.
    redraw: bool,
    /// The newest step of the slots it took that changed something.
    changed: Option<u64>,
}

/// What a stage of these tests was told, and what its images saw.
struct Told {
    /// Each `rest` it was told, in order.
    rests: Mutex<Vec<bool>>,
    /// Each time of display it was given.
    dated: Mutex<Vec<u64>>,
    /// Its images.
    images: Mutex<Vec<Drawn>>,
    /// Whether it holds a mark that makes it due without a new signal.
    due: AtomicBool,
}

/// Fixed (structure): the entries a record of a stage of these tests holds without growing, so
/// that the stage itself allocates nothing on the conductor's thread in a window measured.
const TOLD_ROOM: usize = 4_096;

impl Told {
    fn new() -> Self {
        Self {
            rests: Mutex::new(Vec::with_capacity(TOLD_ROOM)),
            dated: Mutex::new(Vec::with_capacity(TOLD_ROOM)),
            images: Mutex::new(Vec::with_capacity(TOLD_ROOM)),
            due: AtomicBool::new(false),
        }
    }

    fn rests(&self) -> Vec<bool> {
        self.rests.locked().clone()
    }

    fn images(&self) -> Vec<Drawn> {
        self.images.locked().clone()
    }

    fn count(&self) -> usize {
        self.images.locked().len()
    }
}

/// The graph of an image of these tests: it applies the buffers of its settings, as the root of
/// every image does, and records what it saw.
fn drawing_graph(scheduler: &Scheduler, told: &Arc<Told>) -> BoundGraph {
    let told = Arc::clone(told);
    graph_of(scheduler, "test.rest_drawn", move |_, input| {
        let image = image(input);
        let _ = image.apply_settings();
        let changed = image
            .taken
            .iter()
            .filter_map(|slot| slot.last_change())
            .map(|step| step.clock.tick.0)
            .max();
        told.images.locked().push(Drawn {
            at: image.request.at.0,
            redraw: image.request.redraw,
            changed,
        });
        Ok(ExclusiveOutcome::Finish)
    })
}

/// A stage of these tests that draws on demand and follows its own schedule (`next_due`), as the
/// test stage of P1: due at each period; at rest it keeps its schedule but raises no mark, so
/// that its first image after the rest waits for its next due instant; a request of the system
/// makes it due at once; a time of display is served at its first due instant not earlier than
/// that time less half a period, at rest too. Its delay of display is one period.
struct RestStage {
    period: u64,
    next: u64,
    resting: bool,
    dated: Option<u64>,
    told: Arc<Told>,
}

impl RestStage {
    fn half(&self) -> u64 {
        self.period / 2
    }

    fn set_due(&self, due: bool) {
        self.told.due.store(due, Ordering::Release);
    }

    fn due(&self) -> bool {
        self.told.due.load(Ordering::Acquire)
    }
}

impl OutputStage for RestStage {
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest> {
        let scheduled = now.0 >= self.next;
        if scheduled {
            while self.next <= now.0 {
                self.next += self.period;
            }
        }
        let request = |redraw| ImageRequest {
            at: now,
            display_at: Some(now),
            redraw,
        };
        if scheduled
            && self
                .dated
                .is_some_and(|dated| now.0.saturating_add(self.half()) >= dated)
        {
            self.dated = None;
            return Some(request(true));
        }
        if scheduled && !self.resting {
            self.set_due(true);
        }
        self.due().then(|| request(false))
    }

    fn next_due(&self) -> Option<Nanos> {
        let Some(dated) = self.dated else {
            return Some(Nanos(self.next));
        };
        // The first due instant that serves the time held.
        let mut next = self.next;
        while next.saturating_add(self.half()) < dated {
            next += self.period;
        }
        Some(Nanos(next))
    }

    fn rate(&self) -> Option<Rate> {
        u32::try_from(1_000_000_000 / self.period)
            .ok()
            .map(Rate::whole)
    }

    fn image_done(&mut self, _: &ImageReport, _: &PublishedCopies) {
        self.set_due(false);
    }

    fn system_image_requested(&mut self) {
        self.set_due(true);
    }

    fn system_image_requested_at(&mut self, display_at: Nanos) -> bool {
        self.dated = Some(
            self.dated
                .map_or(display_at.0, |held| held.min(display_at.0)),
        );
        self.told.dated.locked().push(display_at.0);
        true
    }

    fn redraw(&self) -> OutputRedraw {
        OutputRedraw::OnDemand
    }

    fn shown_delay(&self) -> NanoDuration {
        NanoDuration(self.period)
    }

    fn rest(&mut self, resting: bool) {
        self.resting = resting;
        if resting {
            self.set_due(false);
        }
        self.told.rests.locked().push(resting);
    }
}

/// A stage on demand at `hz` images per second from `start`, added to `rig` as `name`.
fn rest_stage(rig: &mut Rig, name: &str, hz: u64, start: Nanos) -> (OutputId, Arc<Told>) {
    let told = Arc::new(Told::new());
    let graph = drawing_graph(&rig.scheduler, &told);
    let stage = RestStage {
        period: 1_000_000_000 / hz,
        next: start.0,
        resting: false,
        dated: None,
        told: Arc::clone(&told),
    };
    let (output, _) = rig.add_output(name_key(name), Box::new(stage), graph);
    (output, told)
}

/// The generation of the place of a stage added where no stage was before: every stage of these
/// tests, whose activities are taken with it.
const FIRST: u32 = 0;

/// The account of the values the steps of these tests publish.
fn account() -> MemoryAccount {
    declare_account("test.frame.rest").unwrap_or_else(|_| panic!("an account"))
}

/// What the steps of a track of these tests do: each writes a value in its channel while
/// `moves` is set (a step that changes something), nothing otherwise (a step awake that changes
/// nothing published).
struct Mover {
    moves: AtomicBool,
    steps: AtomicU64,
    channel: PublishChannel<u64>,
}

impl Mover {
    fn new(moves: bool) -> Arc<Self> {
        let board = OutputBoard::new(
            WakeHandle::of_current_thread(),
            t3dd_base::MonotonicClock::start(),
            0,
            &OutputBoardSettings::default(),
        );
        let Ok(channel) = board.channels().declare::<u64>(
            name_key("mover"),
            t3dd_base::ModuleName("frame_test"),
            account(),
        ) else {
            panic!("a channel");
        };
        Arc::new(Self {
            moves: AtomicBool::new(moves),
            steps: AtomicU64::new(0),
            channel,
        })
    }

    fn set(&self, moves: bool) {
        self.moves.store(moves, Ordering::Release);
    }
}

/// The graph of the steps of a track of these tests: one exclusive node that plays each step of
/// its lot, publishing a value when its mover moves, and closes the step in the slot under its
/// own clock.
fn moving_graph(scheduler: &Scheduler, mover: &Arc<Mover>) -> BoundGraph {
    let mover = Arc::clone(mover);
    graph_of(scheduler, "test.moving", move |_, input| {
        let lot = lot(input);
        let (first, ticks, anchor) = (lot.plan.first.0, lot.plan.ticks, lot.plan.anchor);
        if ticks == 0 {
            return Ok(ExclusiveOutcome::EndRun);
        }
        let Some(slot) = lot.slot.as_mut() else {
            panic!("a lot of steps carries a slot");
        };
        let done = slot.end().0.saturating_sub(first);
        let tick = first + done;
        if mover.moves.load(Ordering::Acquire)
            && let Some(lane) = slot
                .publication_mut()
                .channels_mut()
                .lane_mut(mover.channel)
        {
            lane.push(tick);
        }
        let clock = SimClock {
            tick: TickIndex(tick),
            start: tick_start(anchor, TickIndex(tick)),
            end: tick_start(anchor, TickIndex(tick + 1)),
        };
        if slot.close_tick(clock).is_err() {
            panic!("a slot holds every step of its lot");
        }
        mover.steps.fetch_add(1, Ordering::AcqRel);
        if done + 1 < u64::from(ticks) {
            Ok(ExclusiveOutcome::RepeatStep)
        } else {
            Ok(ExclusiveOutcome::Finish)
        }
    })
}

/// Adds a track `name` at `hz` steps per second whose steps `mover` plays.
fn moving_track(rig: &mut Rig, name: &str, hz: u32, paused: bool, mover: &Arc<Mover>) -> TrackId {
    let graphs = TrackGraphs {
        step: moving_graph(&rig.scheduler, mover),
        service: main_graph(idle_service(&rig.scheduler)),
        more: Vec::new(),
    };
    let spec = spec(
        name,
        Rate::whole(hz),
        t3dd_frame::clock::StepMode::Fixed,
        paused,
    );
    rig.conductor
        .add_track(&rig.scheduler, spec, world(), graphs)
        .unwrap_or_else(|error| panic!("the track was not added: {error}"))
}

/// The instant of the due image `period` of a stage of these tests at `hz` from `start`: its
/// period is a whole count of nanoseconds.
fn due(start: Nanos, hz: u64, period: u64) -> Nanos {
    start.saturating_add(NanoDuration(period * (1_000_000_000 / hz)))
}

/// The holds out on `stage`, as `frame.output.activity.list` reads them on `registry`.
fn holds(registry: &Registry, stage: OutputId) -> u64 {
    let list: OutputActivityList = result_at_once(
        registry,
        "frame.output.activity.list",
        &format!("{{\"output\":{}}}", stage.to_raw()),
    );
    list.outputs.first().map_or(0, |stage| stage.holds)
}

/// The instant `period` periods of `hz` after `start`.
fn at(start: Nanos, hz: u64, period: u64) -> Nanos {
    start.saturating_add(NanoDuration(period * 1_000_000_000 / hz))
}

/// Settles the cycles of each period of `hz` from `from` to `to`, excluded: what each makes due
/// is played and taken back.
fn play(rig: &mut Rig, start: Nanos, hz: u64, periods: core::ops::Range<u64>) {
    for period in periods {
        rig.settle(at(start, hz, period));
    }
}

/// A rig of two workers of frame, nothing added.
fn bare_rig() -> Rig {
    Rig::new(2, &FrameSettings::default())
}

#[test]
fn awake_track_without_published_change_draws_nothing() {
    within(|| {
        let mut rig = bare_rig();
        let mover = Mover::new(true);
        let _track = moving_track(&mut rig, "rest.awake", 120, false, &mover);
        let start = rig.conductor.time();
        let (stage, told) = rest_stage(&mut rig, "main", 120, start);
        // One step that moves, then steps awake that change nothing published.
        play(&mut rig, start, 120, 0..2);
        mover.set(false);
        play(&mut rig, start, 120, 2..12);
        let caught_up = told.count();
        assert!(caught_up >= 1, "the step that moved is shown");
        assert_eq!(
            told.rests().last(),
            Some(&true),
            "the stage rests once shown"
        );
        let rests = told.rests().len();
        let steps = mover.steps.load(Ordering::Acquire);
        // Ten seconds of steps awake that change nothing: no image, no wake of the stage.
        play(&mut rig, start, 120, 12..1_212);
        assert!(
            mover.steps.load(Ordering::Acquire) >= steps + 1_000,
            "the track plays on, awake"
        );
        assert_eq!(told.count(), caught_up, "no image for ten seconds");
        assert_eq!(told.rests().len(), rests, "the stage was told nothing more");
        assert!(
            rig.conductor
                .output_drawing(stage)
                .is_some_and(|drawing| drawing.rested_at.is_some()),
            "the state says since when it rests"
        );
        // A published value: images until the instant shown reaches that step, then nothing.
        mover.set(true);
        play(&mut rig, start, 120, 1_212..1_213);
        mover.set(false);
        play(&mut rig, start, 120, 1_213..1_230);
        let images = told.images();
        let after: Vec<&Drawn> = images.iter().skip(caught_up).collect();
        assert!(!after.is_empty(), "the change is drawn");
        assert!(
            after.iter().any(|drawn| drawn.changed.is_some()),
            "the image shows the step"
        );
        assert!(
            after.len() <= 4,
            "a few images, until the step is shown: {}",
            after.len()
        );
        assert_eq!(
            told.rests().last(),
            Some(&true),
            "then the stage rests again"
        );
        let settled = told.count();
        play(&mut rig, start, 120, 1_230..1_300);
        assert_eq!(told.count(), settled);
    });
}

#[test]
fn slow_steps_keep_drawing_until_caught_up() {
    within(|| {
        let mut rig = bare_rig();
        let mover = Mover::new(true);
        let _track = moving_track(&mut rig, "rest.slow", 10, false, &mover);
        let start = rig.conductor.time();
        let (_stage, told) = rest_stage(&mut rig, "main", 120, start);
        // One second at ten steps a second, each step moving: an image at each refresh once the
        // first step is shown.
        play(&mut rig, start, 120, 0..120);
        let rests = told.rests();
        let woken = rests.iter().position(|rest| !rest).unwrap_or(rests.len());
        assert!(
            rests.iter().skip(woken).all(|rest| !rest),
            "never at rest while the steps move: {rests:?}"
        );
        let images = told.count();
        assert!(images >= 105, "an image at each refresh: {images}");
        // The steps stop moving: images until the instant shown reaches the last that moved, then
        // nothing.
        mover.set(false);
        play(&mut rig, start, 120, 120..360);
        let drawn = told.count() - images;
        assert!(
            drawn <= 30,
            "a tail of at most a step and a period: {drawn}"
        );
        assert_eq!(told.rests().last(), Some(&true), "then the stage rests");
        let settled = told.count();
        play(&mut rig, start, 120, 360..480);
        assert_eq!(told.count(), settled);
    });
}

/// A rig with a paused track and a stage on demand at 120 images per second, at rest after its
/// first due image: its board, its stage and what it was told.
fn resting_rig() -> (Rig, Nanos, OutputId, Arc<Told>) {
    let mut rig = bare_rig();
    let mover = Mover::new(false);
    let _track = moving_track(&mut rig, "rest.paused", 120, true, &mover);
    let start = rig.conductor.time();
    let (stage, told) = rest_stage(&mut rig, "main", 120, start);
    rig.settle(start);
    assert_eq!(
        told.rests(),
        [true],
        "the first due image, without news, rests the stage"
    );
    assert_eq!(told.count(), 0);
    (rig, start, stage, told)
}

#[test]
fn output_activity_wakes_a_sleeping_stage() {
    within(|| {
        let (mut rig, start, stage, told) = resting_rig();
        let activity = rig
            .conductor
            .output_activity(stage, FIRST, MODULE)
            .unwrap_or_else(|error| panic!("{error}"));
        let key = activity
            .register("camera")
            .unwrap_or_else(|error| panic!("{error}"));
        // Taken from another thread while the stage sleeps.
        let hold = std::thread::scope(|scope| {
            scope
                .spawn(|| key.hold())
                .join()
                .unwrap_or_else(|_| panic!("the hold"))
        });
        assert!(hold.holds());
        rig.settle(at(start, 120, 1));
        assert_eq!(told.rests(), [true, false], "woken at the next cycle");
        // Held: an image at each due instant.
        play(&mut rig, start, 120, 2..6);
        let held = told.count();
        assert!(held >= 4, "drawn while held: {held}");
        assert_eq!(
            rig.conductor
                .output_drawing(stage)
                .and_then(|drawing| drawing.reason),
            Some(ImageReason::Activity)
        );
        // Given back: one last image, then the rest.
        drop(hold);
        play(&mut rig, start, 120, 6..12);
        assert_eq!(told.count(), held + 1, "one last image");
        assert_eq!(told.rests(), [true, false, true]);
        // A panic that unwinds gives the hold back.
        let unwound = std::thread::scope(|scope| {
            scope
                .spawn(|| {
                    let _hold = key.hold();
                    panic!("the holder panics, as a test asks");
                })
                .join()
        });
        assert!(unwound.is_err());
        play(&mut rig, start, 120, 12..20);
        assert_eq!(told.rests().last(), Some(&true), "at rest again");
        let registry = registry_with(&rig.conductor.output_board());
        assert_eq!(holds(&registry, stage), 0, "no hold left");
        drop(key);
    });
}

/// A registry with the commands `frame.*` and `board` published.
fn registry_with(board: &OutputBoard) -> Registry {
    test_registry(&[&FRAME_SET], vec![Box::new(OutputBoardDoor::of(board))])
        .unwrap_or_else(|said| panic!("{said}"))
}

#[test]
fn activity_places_come_back() {
    within(|| {
        let (rig, _start, stage, _told) = resting_rig();
        let activity = rig
            .conductor
            .output_activity(stage, FIRST, MODULE)
            .unwrap_or_else(|error| panic!("{error}"));
        // Thirty-three stops and starts of a module, with the bound of thirty-two places: each
        // key dropped with its module gives its place back.
        for _ in 0..33 {
            let key = activity
                .register("camera")
                .unwrap_or_else(|error| panic!("refused: {error}"));
            let hold = key.hold();
            drop(key);
            drop(hold);
        }
        let registry = registry_with(&rig.conductor.output_board());
        let list: OutputActivityList =
            result_at_once(&registry, "frame.output.activity.list", "{}");
        let entry = list.outputs.first().unwrap_or_else(|| panic!("one stage"));
        assert_eq!((entry.refused, entry.places.len(), entry.holds), (0, 0, 0));
        assert_eq!(entry.places_max, 32);
    });
}

#[test]
fn forgotten_hold_released_with_its_module() {
    within(|| {
        let (mut rig, start, stage, told) = resting_rig();
        let board = rig.conductor.output_board();
        let registry = Arc::new(registry_with(&board));
        assert!(board.send_events_to(Arc::clone(&registry)));
        let (topics, mut sorter) = listen(
            &registry,
            &["frame.output_activity_released"],
            SourceId::live(7),
        )
        .unwrap_or_else(|said| panic!("{said}"));
        let activity = board
            .output_activity(stage, FIRST, MODULE)
            .unwrap_or_else(|error| panic!("{error}"));
        let key = activity
            .register("camera")
            .unwrap_or_else(|error| panic!("{error}"));
        // A hold kept out of the module, then the module stopped while its key, kept elsewhere
        // by mistake, did not drop with it.
        let hold = key.hold();
        let kept_elsewhere = key;
        play(&mut rig, start, 120, 1..3);
        let drawn = told.count();
        assert_eq!(
            rig.conductor.release_activities(MODULE),
            1,
            "its place given back"
        );
        assert_eq!(holds(&registry, stage), 0, "its holds with it");
        registry.sort_events(&mut sorter);
        let events = registry.read_events(&topics, 0, usize::MAX).events;
        assert_eq!(events.len(), 1, "one event");
        let words = events
            .first()
            .map(|event| event.payload)
            .unwrap_or_default();
        assert_eq!(
            (words[0], words[3], words[4]),
            (u64::from(stage.to_raw()), 1, 1),
            "stage, holds, module_stopped"
        );
        // One last image, then the rest; the late drop of the hold lowers nothing.
        play(&mut rig, start, 120, 3..10);
        assert_eq!(told.count(), drawn + 1);
        assert_eq!(told.rests().last(), Some(&true));
        drop(hold);
        assert_eq!(holds(&registry, stage), 0);
        // Nor the late drop of its key: the place is no longer its own.
        drop(kept_elsewhere);
        registry.sort_events(&mut sorter);
        assert_eq!(registry.read_events(&topics, 0, usize::MAX).events.len(), 1);
        play(&mut rig, start, 120, 10..14);
        assert_eq!(told.count(), drawn + 1, "nothing asked by the late drop");
    });
}

/// The command that clears the holds of a place says that nothing undoes it: what the holder asked is
/// lost. Fault caught: a mark left out.
#[test]
fn activity_reset_carries_its_mark() {
    let clear = FRAME_SET
        .commands
        .iter()
        .find(|command| command.name == "frame.output.activity.clear")
        .and_then(|command| command.way_back);
    assert!(
        matches!(clear, Some(WayBack::Never { reason, loses_work: false }) if !reason.is_empty()),
        "{clear:?}"
    );
}

#[test]
fn activity_reset_by_command_keeps_the_place() {
    within(|| {
        let (rig, _start, stage, _told) = resting_rig();
        let board = rig.conductor.output_board();
        let registry = registry_with(&board);
        let activity = board
            .output_activity(stage, FIRST, MODULE)
            .unwrap_or_else(|error| panic!("{error}"));
        let key = activity
            .register("frame_test.stuck")
            .unwrap_or_else(|error| panic!("{error}"));
        let (first, second) = (key.hold(), key.hold());
        let cleared: ActivityClearResult = result_at_once(
            &registry,
            "frame.output.activity.clear",
            "{\"output\":0,\"module\":\"frame_test.rest\",\"holder\":\"frame_test.stuck\"}",
        );
        assert_eq!(cleared.holds, 2);
        let list: OutputActivityList =
            result_at_once(&registry, "frame.output.activity.list", "{}");
        let entry = list.outputs.first().unwrap_or_else(|| panic!("one stage"));
        assert_eq!(
            (entry.holds, entry.resets, entry.places.len()),
            (0, 1, 1),
            "the place stays"
        );
        assert_eq!(entry.places.first().map(|place| place.generation), Some(1));
        // The holds cleared lower nothing when they drop; the key stays valid.
        drop((first, second));
        assert_eq!(holds(&registry, stage), 0);
        let next = key.hold();
        assert!(next.holds());
        assert_eq!(holds(&registry, stage), 1);
        // An unknown holder is refused by name.
        let envelope = call_now(
            &registry,
            &mut local_person(false),
            CallRequest::json(
                "frame.output.activity.clear",
                "{\"output\":0,\"module\":\"frame_test.rest\",\"holder\":\"nobody\"}",
            ),
        );
        assert_eq!(
            envelope.error.as_ref().map(|error| error.code().as_str()),
            Some("frame.unknown_activity_holder")
        );
    });
}

#[test]
fn activity_holders_full_refused_by_name() {
    within(|| {
        let (mut rig, start, stage, told) = resting_rig();
        let activity = rig
            .conductor
            .output_activity(stage, FIRST, MODULE)
            .unwrap_or_else(|error| panic!("{error}"));
        let keys: Vec<_> = (0..32)
            .map(|place| {
                activity
                    .register(format!("holder_{place}").leak())
                    .unwrap_or_else(|error| panic!("{error}"))
            })
            .collect();
        let refused = activity.register("thirty_third");
        let Err(error) = refused else {
            panic!("the place thirty-three is refused");
        };
        assert_eq!(error.code.as_str(), "frame.activity_holders_full");
        // The module draws by its requests.
        let drawn = told.count();
        rig.conductor.image_requests().request(stage);
        rig.settle(at(start, 120, 1));
        assert_eq!(told.count(), drawn + 1, "its request draws");
        let registry = registry_with(&rig.conductor.output_board());
        let list: OutputActivityList =
            result_at_once(&registry, "frame.output.activity.list", "{}");
        let entry = list.outputs.first().unwrap_or_else(|| panic!("one stage"));
        assert_eq!((entry.refused, entry.places.len()), (1, 32));
        drop(keys);
    });
}

#[test]
fn activity_total_never_negative() {
    within(|| {
        let (rig, _start, stage, _told) = resting_rig();
        let board = rig.conductor.output_board();
        let activity = board
            .output_activity(stage, FIRST, MODULE)
            .unwrap_or_else(|error| panic!("{error}"));
        let registry = registry_with(&board);
        let clear = || {
            let _: ActivityClearResult = result_at_once(
                &registry,
                "frame.output.activity.clear",
                "{\"output\":0,\"module\":\"frame_test.rest\",\"holder\":\"racer\"}",
            );
        };
        let key = activity
            .register("racer")
            .unwrap_or_else(|error| panic!("{error}"));
        // Each order of a hold, its drop and a reset.
        for order in 0..6 {
            let hold = key.hold();
            match order {
                0 => {
                    drop(hold);
                    clear();
                }
                1 => {
                    clear();
                    drop(hold);
                }
                2 => {
                    clear();
                    let again = key.hold();
                    drop(hold);
                    drop(again);
                }
                3 => {
                    let again = key.hold();
                    clear();
                    drop(again);
                    drop(hold);
                }
                4 => {
                    drop(hold);
                    let again = key.hold();
                    clear();
                    drop(again);
                }
                _ => {
                    clear();
                    clear();
                    drop(hold);
                }
            }
            assert_eq!(holds(&registry, stage), 0, "order {order}");
        }
        // Holds and drops from four threads while resets come: the total stays within the holds
        // out, never wraps below zero, and ends at zero.
        let stop = AtomicBool::new(false);
        let seen_max = AtomicU64::new(0);
        std::thread::scope(|scope| {
            // The four threads stop as the guard falls, whatever way the test ends.
            let stopped = Lift::releasing(&stop);
            for _ in 0..4 {
                scope.spawn(|| {
                    while !stop.load(Ordering::Acquire) {
                        let hold = key.hold();
                        std::hint::black_box(&hold);
                        drop(hold);
                    }
                });
            }
            let started = std::time::Instant::now();
            while started.elapsed() < core::time::Duration::from_millis(200) {
                clear();
                seen_max.fetch_max(holds(&registry, stage), Ordering::AcqRel);
            }
            drop(stopped);
        });
        assert!(
            seen_max.load(Ordering::Acquire) <= 4,
            "never past the holds out"
        );
        assert_eq!(holds(&registry, stage), 0, "zero at the end");
        drop(key);
    });
}

/// One news at `period`: the stage woken at its cycle, then at rest again within twenty
/// periods; the period after.
fn woken_then_rests(rig: &mut Rig, start: Nanos, told: &Told, period: u64) -> u64 {
    play(rig, start, 120, period..period + 1);
    assert_eq!(
        told.rests().last(),
        Some(&false),
        "woken by the news at {period}"
    );
    play(rig, start, 120, period + 1..period + 20);
    assert_eq!(
        told.rests().last(),
        Some(&true),
        "at rest again after {period}"
    );
    period + 20
}

#[test]
fn resting_stage_told_once_and_woken_by_each_news() {
    within(|| {
        let mut rig = bare_rig();
        let mover = Mover::new(false);
        let _track = moving_track(&mut rig, "rest.news", 120, false, &mover);
        let start = rig.conductor.time();
        let (stage, told) = rest_stage(&mut rig, "main", 120, start);
        let mut settings = TrialSettings::new();
        if let Some(input) = rig.conductor.image_input(stage) {
            input.copies = settings.output_born("main");
        }
        play(&mut rig, start, 120, 0..20);
        assert_eq!(told.rests(), [true], "told once, however many refusals");
        // A step published that changed something.
        mover.set(true);
        play(&mut rig, start, 120, 20..21);
        mover.set(false);
        assert_eq!(told.rests().last(), Some(&false), "woken by a changed step");
        play(&mut rig, start, 120, 21..40);
        assert_eq!(told.rests().last(), Some(&true));
        // An input for its image.
        let mut version = settings.written("trial.output.rate", 120);
        let Some(delta) = version.take_delta(PublishTarget::Output(name_key("main"))) else {
            panic!("the buffer of the stage");
        };
        if let Some(input) = rig.conductor.image_input(stage) {
            assert!(input.mailbox.push(delta, TickIndex(0)).is_ok());
        }
        let period = woken_then_rests(&mut rig, start, &told, 40);
        // A request.
        rig.conductor.image_requests().request(stage);
        let period = woken_then_rests(&mut rig, start, &told, period);
        // A hold, taken and given back before the cycle.
        let key = rig
            .conductor
            .output_activity(stage, FIRST, MODULE)
            .and_then(|activity| activity.register("news"))
            .unwrap_or_else(|error| panic!("{error}"));
        drop(key.hold());
        let _ = woken_then_rests(&mut rig, start, &told, period);
        assert_eq!(told.rests().len(), 9, "{:?}", told.rests());
    });
}

#[test]
fn rest_then_unrequested_step_is_seen() {
    within(|| {
        let mut rig = bare_rig();
        let mover = Mover::new(true);
        let track = moving_track(&mut rig, "rest.wake_at", 120, false, &mover);
        let start = rig.conductor.time();
        let (_stage, told) = rest_stage(&mut rig, "main", 120, start);
        mover.set(false);
        play(&mut rig, start, 120, 0..10);
        // Asleep until step 40, by its deadline alone: neither request nor input.
        let _clock = put_to_sleep(&mut rig, track, Some(TickIndex(40)));
        play(&mut rig, start, 120, 10..20);
        let drawn = told.count();
        assert_eq!(told.rests().last(), Some(&true), "at rest");
        // The deadline of the loop is the wake of the track, not the schedule of the stage.
        let report = rig.cycle(at(start, 120, 20));
        assert!(
            report
                .deadline
                .is_some_and(|deadline| deadline > at(start, 120, 21)),
            "no wake for the stage at rest: {report:?}"
        );
        mover.set(true);
        play(&mut rig, start, 120, 20..45);
        let images = told.images();
        let shown = images
            .iter()
            .skip(drawn)
            .find(|drawn| drawn.changed.is_some())
            .unwrap_or_else(|| panic!("the step after the wake is shown: {images:?}"));
        assert!(
            shown.at <= at(start, 120, 42).0,
            "at the first refresh after its step"
        );
    });
}

#[test]
fn resting_offscreen_stage_does_not_wake_the_conductor() {
    within(|| {
        let (mut rig, start, _stage, _told) = resting_rig();
        // At rest, the next due instant of the stage is out of the sleep: none left.
        let report = rig.cycle(at(start, 120, 1));
        assert_eq!(report.deadline, None, "the conductor sleeps until a wake");
        let report = rig.cycle(at(start, 120, 7));
        assert_eq!(report.deadline, None);
    });
}

#[test]
fn dated_request_served_once_at_its_time() {
    within(|| {
        let (mut rig, start, stage, told) = resting_rig();
        let requests = rig.conductor.image_requests();
        // Two producers, from two threads: the nearest time is served at its time.
        let (near, far) = (at(start, 120, 30), at(start, 120, 60));
        std::thread::scope(|scope| {
            scope.spawn(|| requests.request_at(stage, far));
            scope.spawn(|| requests.request_at(stage, near));
        });
        play(&mut rig, start, 120, 1..40);
        let images = told.images();
        assert_eq!(images.len(), 1, "one image: {images:?}");
        assert_eq!(
            images.first().map(|drawn| drawn.at),
            Some(near.0),
            "at its time"
        );
        // The far one comes back by its next pose, as a producer poses its next time at each
        // image it prepares; posed while the conductor reads, nothing is lost.
        let posing = AtomicBool::new(false);
        std::thread::scope(|scope| {
            // The thread stops posing as the guard falls, whatever way the test ends.
            let posed = Lift::holding(&posing);
            scope.spawn(|| {
                while posing.load(Ordering::Acquire) {
                    requests.request_at(stage, far);
                    std::thread::yield_now();
                }
            });
            play(&mut rig, start, 120, 40..50);
            drop(posed);
        });
        requests.request_at(stage, far);
        play(&mut rig, start, 120, 50..70);
        let images = told.images();
        assert_eq!(images.len(), 2, "the far one once: {images:?}");
        assert_eq!(images.get(1).map(|drawn| drawn.at), Some(far.0));
        assert_eq!(
            rig.conductor
                .output_drawing(stage)
                .and_then(|drawing| drawing.reason),
            Some(ImageReason::DatedRequest)
        );
    });
}

/// A stage on demand that knows nothing of a time of display: the default of the trait. Due at
/// each period of its schedule, drawn at once when the system asks.
struct Untimed {
    period: u64,
    next: u64,
    asked: bool,
    redraw: OutputRedraw,
}

/// A stage that keeps no time, of the rule `redraw`, due at 120 images per second from
/// `start`, added to `rig` as `main`.
fn untimed_stage(rig: &mut Rig, start: Nanos, redraw: OutputRedraw) -> (OutputId, Arc<Told>) {
    let told = Arc::new(Told::new());
    let graph = drawing_graph(&rig.scheduler, &told);
    let stage = Untimed {
        period: 1_000_000_000 / 120,
        next: start.0,
        asked: false,
        redraw,
    };
    let (output, _) = rig.add_output(name_key("main"), Box::new(stage), graph);
    (output, told)
}

impl OutputStage for Untimed {
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest> {
        let request = |redraw| ImageRequest {
            at: now,
            display_at: Some(now),
            redraw,
        };
        if core::mem::take(&mut self.asked) {
            return Some(request(true));
        }
        if now.0 < self.next {
            return None;
        }
        while self.next <= now.0 {
            self.next += self.period;
        }
        Some(request(false))
    }

    fn next_due(&self) -> Option<Nanos> {
        Some(Nanos(if self.asked { 0 } else { self.next }))
    }

    fn rate(&self) -> Option<Rate> {
        u32::try_from(1_000_000_000 / self.period)
            .ok()
            .map(Rate::whole)
    }

    fn image_done(&mut self, _: &ImageReport, _: &PublishedCopies) {}

    fn system_image_requested(&mut self) {
        self.asked = true;
    }

    fn redraw(&self) -> OutputRedraw {
        self.redraw
    }
}

/// `continuous` keeps its sense of §9: an image at each due image, at rest too, never a rest.
#[test]
fn continuous_stage_draws_each_due_image_at_rest() {
    within(|| {
        let mut rig = bare_rig();
        let mover = Mover::new(false);
        let _track = moving_track(&mut rig, "rest.continuous", 120, true, &mover);
        let start = rig.conductor.time();
        let (stage, told) = untimed_stage(&mut rig, start, OutputRedraw::Continuous);
        play(&mut rig, start, 120, 0..10);
        assert_eq!(
            told.count(),
            10,
            "an image at each refresh, the track paused"
        );
        assert!(
            rig.conductor
                .output_drawing(stage)
                .is_some_and(|drawing| drawing.rested_at.is_none()
                    && drawing.reason == Some(ImageReason::Continuous)),
            "never at rest"
        );
    });
}

#[test]
fn untimed_stage_draws_a_dated_request_at_once_then_rests_without_a_wake() {
    within(|| {
        let mut rig = bare_rig();
        let mover = Mover::new(false);
        let _track = moving_track(&mut rig, "rest.untimed", 120, true, &mover);
        let start = rig.conductor.time();
        let (stage, told) = untimed_stage(&mut rig, start, OutputRedraw::OnDemand);
        rig.settle(start);
        assert_eq!(told.count(), 0);
        assert_eq!(rig.cycle(at(start, 120, 1)).deadline, None, "at rest");
        // A time of display far ahead: a stage that keeps no time draws it at once, as a request.
        let far = at(start, 120, 600);
        rig.conductor.image_requests().request_at(stage, far);
        play(&mut rig, start, 120, 2..4);
        assert_eq!(told.count(), 1, "one image, at once");
        assert_eq!(
            rig.conductor
                .output_drawing(stage)
                .and_then(|drawing| drawing.reason),
            Some(ImageReason::Request)
        );
        // Then the rest again, and no wake for the time it never kept.
        play(&mut rig, start, 120, 4..8);
        assert!(
            rig.conductor
                .output_drawing(stage)
                .is_some_and(|drawing| drawing.rested_at.is_some() && drawing.dated.is_none()),
            "at rest, no time held"
        );
        assert_eq!(rig.cycle(at(start, 120, 8)).deadline, None, "no wake");
        assert_eq!(told.count(), 1);
    });
}

#[test]
fn resting_next_due_stage_serves_a_dated_request_at_its_time() {
    within(|| {
        let (mut rig, start, stage, told) = resting_rig();
        let requests = rig.conductor.image_requests();
        let time = at(start, 120, 25).saturating_add(NanoDuration(MS));
        std::thread::scope(|scope| {
            scope.spawn(|| requests.request_at(stage, time));
        });
        let report = rig.cycle(at(start, 120, 1));
        // Its next due instant counts again: the first that serves the time, not before.
        assert_eq!(report.deadline, Some(due(start, 120, 25)));
        assert_eq!(told.dated.locked().clone(), [time.0]);
        play(&mut rig, start, 120, 2..30);
        let images = told.images();
        assert_eq!(images.len(), 1);
        assert_eq!(
            images.first().map(|drawn| drawn.at),
            Some(at(start, 120, 25).0)
        );
        assert_eq!(told.rests(), [true], "the stage stayed at rest");
        let report = rig.cycle(at(start, 120, 30));
        assert_eq!(
            report.deadline, None,
            "its next due instant out of the sleep again"
        );
    });
}

#[test]
fn dated_request_wakes_a_resting_conductor() {
    within_alone(|| {
        let (mut rig, _start, stage, told) = resting_rig();
        let requests = rig.conductor.image_requests();
        let time = rig
            .conductor
            .time()
            .saturating_add(NanoDuration(3_600 * 1_000 * MS));
        let posed = Arc::new(AtomicBool::new(false));
        let watched = Arc::clone(&told);
        let pose = Arc::clone(&posed);
        rig.run_until(TEST_WAIT_LIMIT, move || {
            if !pose.swap(true, Ordering::AcqRel) {
                // Posed from the watching thread while the loop rests.
                std::thread::sleep(core::time::Duration::from_millis(20));
                requests.request_at(stage, time);
            }
            !watched.dated.locked().is_empty()
        });
        assert_eq!(
            told.dated.locked().clone(),
            [time.0],
            "the time given to the stage"
        );
        assert!(
            rig.conductor.status().events.system_image_wakes >= 1,
            "the request woke the loop"
        );
        assert_eq!(told.count(), 0, "nothing drawn before its time");
    });
}

#[test]
fn rest_lowers_what_makes_a_stage_due() {
    within(|| {
        let mut rig = bare_rig();
        let mover = Mover::new(false);
        let _track = moving_track(&mut rig, "rest.mark", 120, false, &mover);
        let start = rig.conductor.time();
        let (_stage, told) = rest_stage(&mut rig, "main", 60, start);
        // Its mark raised by its due instant, then lowered by the rest.
        rig.settle(start);
        assert_eq!(told.rests(), [true]);
        assert!(
            !told.due.load(Ordering::Acquire),
            "the rest lowered its mark"
        );
        // The first news comes between two due instants: the image waits for the next one.
        mover.set(true);
        let between = at(start, 120, 3);
        rig.settle(between);
        mover.set(false);
        assert_eq!(told.rests(), [true, false]);
        assert_eq!(told.count(), 0, "no image before its due instant");
        rig.settle(at(start, 60, 2));
        assert_eq!(
            told.images().first().map(|drawn| drawn.at),
            Some(at(start, 60, 2).0)
        );
    });
}

#[test]
fn dated_request_survives_a_news_image_and_a_new_rest() {
    within(|| {
        let (mut rig, start, stage, told) = resting_rig();
        let requests = rig.conductor.image_requests();
        // A time at period 60; a news draws an image at period 12, some 400 ms before it.
        let time = at(start, 120, 60);
        requests.request_at(stage, time);
        play(&mut rig, start, 120, 1..12);
        requests.request(stage);
        play(&mut rig, start, 120, 12..30);
        let images = told.images();
        assert_eq!(images.len(), 1, "the news image: {images:?}");
        assert_eq!(told.rests().last(), Some(&true), "at rest again");
        play(&mut rig, start, 120, 30..80);
        let images = told.images();
        assert_eq!(images.len(), 2, "the dated image, once: {images:?}");
        assert_eq!(images.get(1).map(|drawn| drawn.at), Some(time.0));
    });
}

#[test]
fn output_rest_path_allocates_nothing() {
    within(|| {
        let mut rig = bare_rig();
        let mover = Mover::new(true);
        let _track = moving_track(&mut rig, "rest.alloc", 120, false, &mover);
        let start = rig.conductor.time();
        let (stage, told) = rest_stage(&mut rig, "main", 120, start);
        let requests = rig.conductor.image_requests();
        let activity = rig
            .conductor
            .output_activity(stage, FIRST, MODULE)
            .unwrap_or_else(|error| panic!("{error}"));
        let key = activity
            .register("alloc")
            .unwrap_or_else(|error| panic!("{error}"));
        // Each passage once before the window: images that leave, the rest, a hold, a dated
        // request.
        let mut period = 0;
        let mut round = |rig: &mut Rig| {
            mover.set(true);
            play(rig, start, 120, period..period + 4);
            mover.set(false);
            play(rig, start, 120, period + 4..period + 10);
            let hold = key.hold();
            play(rig, start, 120, period + 10..period + 12);
            drop(hold);
            requests.request_at(stage, at(start, 120, period + 16));
            play(rig, start, 120, period + 12..period + 20);
            period += 20;
        };
        for _ in 0..5 {
            round(&mut rig);
        }
        let (images, rests) = (told.count(), told.rests().len());
        let allocations = allocations_of!(|| {
            for _ in 0..20 {
                round(&mut rig);
            }
        });
        assert_eq!(allocations, 0, "the paths of the rest allocate nothing");
        assert!(
            told.count() > images && told.rests().len() > rests,
            "each passage ran"
        );
        assert!(images_made(&rig, stage) > 0);
    });
}

#[test]
fn releaser_sees_a_stage_added_later() {
    within(|| {
        let mut rig = bare_rig();
        let start = rig.conductor.time();
        let releaser = rig.conductor.activity_releaser();
        let (first, _) = rest_stage(&mut rig, "main", 120, start);
        let (later, _) = rest_stage(&mut rig, "window", 120, start);
        let keys: Vec<_> = [first, later]
            .into_iter()
            .map(|stage| {
                rig.conductor
                    .output_activity(stage, FIRST, MODULE)
                    .and_then(|activity| activity.register("seen"))
                    .unwrap_or_else(|error| panic!("{error}"))
            })
            .collect();
        assert_eq!(
            releaser.release(MODULE),
            2,
            "both stages, the later one too"
        );
        drop(keys);
    });
}

#[test]
fn release_of_a_module_without_places_reads_once() {
    within(|| {
        let (rig, _start, stage, _told) = resting_rig();
        let releaser = rig.conductor.activity_releaser();
        let other = ModuleName("frame_test.other");
        let key = rig
            .conductor
            .output_activity(stage, FIRST, other)
            .and_then(|activity| activity.register("kept"))
            .unwrap_or_else(|error| panic!("{error}"));
        let hold = key.hold();
        // A module never seen, and one seen without a place: nothing given back, nothing else
        // touched.
        assert_eq!(releaser.release(ModuleName("frame_test.never")), 0);
        let _activity = rig
            .conductor
            .output_activity(stage, FIRST, MODULE)
            .unwrap_or_else(|error| panic!("{error}"));
        assert_eq!(releaser.release(MODULE), 0);
        assert_eq!(
            holds(&registry_with(&rig.conductor.output_board()), stage),
            1
        );
        drop(hold);
        drop(key);
    });
}

/// What a module of these tests keeps of its installation: the board, and its handle of
/// requests, when the host has a conductor.
struct Installed {
    board: Option<OutputBoard>,
}

/// The installation of a module of these tests: it keeps a clone of the board, off the frame.
fn install(ctx: &mut ServiceContext<'_>) -> Installed {
    Installed {
        board: ctx.output.cloned(),
    }
}

#[test]
fn a_module_installed_before_the_conductor_gets_its_handles() {
    within(|| {
        let scheduler = Scheduler::start(
            &config(2, None),
            &t3dd_topology::test_support::one_level_machine(8),
        )
        .unwrap_or_else(|error| panic!("{error}"));
        let attach = || {
            scheduler
                .attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)
                .unwrap_or_else(|error| panic!("{error}"))
        };
        let settings = FrameSettings::default();
        let waiter = || {
            ParkWaiter::new(
                scheduler.clock(),
                NanoDuration(0),
                wakes(settings.wait_precision_window),
            )
        };
        let board_settings = OutputBoardSettings::default();
        // A board made with another wake than the conductor's wait is refused by name.
        let stranger = OutputBoard::new(
            WakeHandle::of_current_thread(),
            scheduler.clock(),
            1,
            &board_settings,
        );
        let refused = FrameConductor::with_output_board(
            &settings,
            Box::new(waiter()),
            attach(),
            &scheduler,
            ConductorDrive::Owned,
            stranger,
        );
        assert_eq!(
            refused.err().map(|error| error.code.as_str()),
            Some("frame.board_of_another_wait")
        );
        // The board first, on the thread of the conductor, with the wake of its wait.
        let wait = waiter();
        let board = OutputBoard::new(wait.wake_handle(), scheduler.clock(), 4, &board_settings);
        let mut installed_world = world();
        let installed = install(&mut ServiceContext {
            track: TrackId::MAIN,
            world: &mut installed_world,
            output: Some(&board),
        });
        let Some(module_board) = installed.board else {
            panic!("the module got the board");
        };
        let requests = module_board.image_requests();
        // Then the conductor, on that board.
        let conductor = FrameConductor::with_output_board(
            &settings,
            Box::new(wait),
            attach(),
            &scheduler,
            ConductorDrive::Owned,
            board,
        )
        .unwrap_or_else(|error| panic!("{error}"));
        let mut rig = Rig {
            conductor,
            scheduler,
            services: NoServices,
        };
        let start = rig.conductor.time();
        let (stage, told) = rest_stage(&mut rig, "main", 120, start);
        rig.settle(start);
        assert_eq!(told.rests(), [true]);
        // The request of the module reaches the conductor, and so does its activity.
        requests.request(stage);
        rig.settle(at(start, 120, 1));
        assert_eq!(told.count(), 1, "its request drew");
        let key = module_board
            .output_activity(stage, FIRST, MODULE)
            .and_then(|activity| activity.register("module"))
            .unwrap_or_else(|error| panic!("{error}"));
        let hold = key.hold();
        play(&mut rig, start, 120, 2..4);
        assert!(told.count() >= 3, "its activity drew");
        drop(hold);
        drop(key);
    });
}

#[test]
fn install_without_conductor_gets_no_board() {
    within(|| {
        let mut world = world();
        let installed = install(&mut ServiceContext::main(&mut world));
        assert!(
            installed.board.is_none(),
            "a host without a conductor lends no board"
        );
    });
}
