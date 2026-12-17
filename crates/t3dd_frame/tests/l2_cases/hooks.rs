//! The hooks of the conductor: the track hook asked again when the track it waits on ends a
//! lot, hooks that cost nothing when none is placed, and the hook of end of a run, called on
//! the worker before the lot is deposited.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use t3dd_base::test_support::allocations_of;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{FrameIndex, NanoDuration, Nanos, Rate, TrackId};
use t3dd_frame::clock::StepMode;
use t3dd_frame::conductor::{FrameSettings, LotChoice, LotKind, MAIN_OUTPUT, TrackHook};
use t3dd_frame::pacing::{DisplayCadence, PacingMarker, PacingMarkers, PresentationClock};
use t3dd_frame::track::{TrackState, codes};
use t3dd_tasks::{ExclusiveOutcome, GraphSlot, GraphSpec, RunInput, RunOutcome, TaskFault};

use crate::l2_common::{
    ImageProbe, Probe, Rig, STEP_120, ServiceScript, TestStage, first_step_time, graph_of,
    idle_service, image_graph, lot, main_service, service_lots, spec, wait_for, within,
};
use t3dd_base::test_support::Lift;

/// A hook that answers « not yet » `refusals` times, then plays one step at a time.
struct Hesitant {
    graph: GraphSlot,
    wake_on: TrackId,
    refusals: u64,
    asked: Arc<AtomicU64>,
}

impl TrackHook for Hesitant {
    fn next_lot(&mut self, _track: TrackId) -> LotChoice {
        let asked = self.asked.fetch_add(1, Ordering::AcqRel);
        if asked < self.refusals {
            LotChoice::NotYet {
                wake_on: self.wake_on,
            }
        } else {
            LotChoice::Run {
                graph: self.graph,
                max_ticks: 1,
            }
        }
    }
}

#[test]
fn track_hook_not_yet_is_reasked() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let waiting = Arc::new(Probe::default());
        let other = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let a = rig.add_track("l2.waiting", Rate::whole(120), false, &waiting, service);
        let service = idle_service(&rig.scheduler);
        let b = rig.add_track("l2.other", Rate::whole(120), false, &other, service);
        let asked = Arc::new(AtomicU64::new(0));
        let Some(graph) = rig.conductor.track_slots(a).map(|slots| slots.step) else {
            panic!("the slots of the track");
        };
        let hook = Hesitant {
            graph,
            wake_on: b,
            refusals: 1,
            asked: Arc::clone(&asked),
        };
        if let Err(error) = rig.conductor.set_track_hook(a, Some(Box::new(hook))) {
            panic!("{error}");
        }
        // The other track's lot is held: the hook is asked once, and not again while it runs.
        let held = Lift::holding(&other.hold);
        let start = rig.conductor.time();
        rig.cycle(start);
        assert_eq!(asked.load(Ordering::Acquire), 1);
        for _ in 0..20 {
            rig.cycle(start.saturating_add(NanoDuration(3 * STEP_120)));
            std::thread::yield_now();
        }
        assert_eq!(
            asked.load(Ordering::Acquire),
            1,
            "not asked again before the other's lot ends"
        );
        assert_eq!(waiting.count_of(a), 0);
        // The other's lot ends: the hook is asked again, and the track plays, one step a lot.
        drop(held);
        rig.settle(start.saturating_add(NanoDuration(3 * STEP_120)));
        assert!(asked.load(Ordering::Acquire) >= 2);
        assert!(!waiting.steps_of(a).is_empty());
        let lots = waiting.lots.locked().clone();
        assert!(lots.iter().all(|seen| seen.ticks == 1));
        assert!(
            lots.windows(2)
                .all(|pair| pair[1].first == pair[0].first + 1)
        );
    });
}

/// Pacing markers that count.
struct Counting(Arc<Mutex<Vec<(PacingMarker, FrameIndex)>>>);

impl PacingMarkers for Counting {
    fn mark(&self, marker: PacingMarker, image: FrameIndex) {
        self.0.locked().push((marker, image));
    }
}

#[test]
fn hooks_cost_nothing_when_empty() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let images = Arc::new(ImageProbe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.empty_hooks", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let graph = image_graph(&rig.scheduler, &images);
        rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
        for step in 0..10 {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        }
        // Without a track hook, markers or a presentation clock: nothing is asked or set, and
        // the steady state allocates nothing on the conductor.
        let allocations = allocations_of!(|| {
            for step in 10..200 {
                rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
            }
        });
        assert_eq!(allocations, 0);
        let status = rig.conductor.status();
        assert_eq!(status.hook_calls, 0);
        assert_eq!(status.markers, 0);
        assert!(rig.conductor.presentation_clock().is_none());
        assert_eq!(probe.steps_of(track).len(), 200);
        // With markers: the start and end of each lot of the main track, and of each image of
        // the phase master.
        let marks = Arc::new(Mutex::new(Vec::new()));
        rig.conductor
            .set_pacing_markers(Some(Box::new(Counting(Arc::clone(&marks)))));
        for step in 200..210 {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        }
        let marks = marks.locked().clone();
        let count = |marker| marks.iter().filter(|(seen, _)| *seen == marker).count();
        assert_eq!(count(PacingMarker::SimStart), 10);
        assert_eq!(count(PacingMarker::SimEnd), 10);
        assert_eq!(
            count(PacingMarker::RenderPrepStart),
            count(PacingMarker::RenderPrepEnd)
        );
        assert!(count(PacingMarker::RenderPrepStart) >= 9);
    });
}

/// The threads the hook of end ran on, and the lots it saw.
static HOOK_CALLS: AtomicU64 = AtomicU64::new(0);
/// Set by the conductor's test thread: the hook compares it with its own thread.
static CONDUCTOR_THREAD: Mutex<Option<std::thread::ThreadId>> = Mutex::new(None);
static HOOK_ON_CONDUCTOR: AtomicU64 = AtomicU64::new(0);

/// The hook of end of the test, placed on the lots of service: it counts, checks its thread,
/// and marks the lot it closes, so that the conductor finds the mark when the lot comes back.
fn mark_failed_lot(input: &mut dyn RunInput, outcome: &RunOutcome) {
    HOOK_CALLS.fetch_add(1, Ordering::AcqRel);
    if *CONDUCTOR_THREAD.locked() == Some(std::thread::current().id()) {
        HOOK_ON_CONDUCTOR.fetch_add(1, Ordering::AcqRel);
    }
    if matches!(outcome, RunOutcome::Failed { .. })
        && let Some(lot) = input
            .as_any_mut()
            .downcast_mut::<t3dd_frame::conductor::TrackLot>()
    {
        lot.wants_service = true;
    }
}

/// A graph of steps whose node fails at each step.
fn failing(rig: &Rig) -> t3dd_tasks::BoundGraph {
    graph_of(&rig.scheduler, "test.failing", |_, input| {
        let _ = lot(input);
        Err(TaskFault {
            code: codes::UNKNOWN_TRACK,
        })
    })
}

/// Set when the failing lot of steps of the test opened its step.
static STEP_OPENED: AtomicBool = AtomicBool::new(false);

#[test]
fn run_end_hook_called_on_worker_before_deposit() {
    within(|| {
        *CONDUCTOR_THREAD.locked() = Some(std::thread::current().id());
        let mut rig = Rig::new(2, &FrameSettings::default());
        // The conductor placed the hook of the lots of steps when it was made: one hook a
        // kind, a second is refused.
        assert!(
            !rig.conductor
                .set_run_end_hook(LotKind::Step, mark_failed_lot),
            "one hook a kind: the conductor's is there"
        );
        // A hook of the test on another kind: the port calls every kind the same way.
        assert!(
            rig.conductor
                .set_run_end_hook(LotKind::Service, mark_failed_lot)
        );
        let probe = Arc::new(Probe::default());
        // A lot of service that fails once, then ends.
        let failed_once = Arc::new(AtomicBool::new(false));
        let once = Arc::clone(&failed_once);
        let service = graph_of(&rig.scheduler, "test.failing_service", move |_, input| {
            let _ = lot(input);
            if once.swap(true, Ordering::AcqRel) {
                Ok(ExclusiveOutcome::Finish)
            } else {
                Err(TaskFault {
                    code: codes::UNKNOWN_TRACK,
                })
            }
        });
        let track = rig.add_track("l2.end_hook", Rate::whole(120), false, &probe, service);
        let Some(slot) = rig.conductor.track_slots(track).map(|slots| slots.step) else {
            panic!("the slots");
        };
        // Lots that end `Done` call no hook.
        let start = rig.conductor.time();
        rig.settle(start);
        assert_eq!(HOOK_CALLS.load(Ordering::Acquire), 0);
        // A lot of service that fails calls the hook of its kind on the worker, before it is
        // deposited: its mark comes back with the lot, and the track asks for its lot of
        // service again, which only the mark asks for here, once the wait after a lot of
        // service that failed is over (`frame.service.fail_retry_ms`): the time moves on.
        rig.ask_service(track);
        rig.settle(start);
        let mut later = start;
        wait_for("the failed lot of service is asked again", || {
            later = later.saturating_add(NanoDuration(STEP_120));
            rig.settle(later);
            service_lots(&rig, track) == 2
        });
        assert!(failed_once.load(Ordering::Acquire));
        assert_eq!(HOOK_CALLS.load(Ordering::Acquire), 1);
        assert_eq!(
            HOOK_ON_CONDUCTOR.load(Ordering::Acquire),
            0,
            "never on the conductor"
        );
        // A lot of steps that fails inside a step: the conductor's own hook leaves the step on
        // the worker, so the world comes back out of it.
        let failing = graph_of(&rig.scheduler, "test.failing_in_a_step", |_, input| {
            let lot = lot(input);
            let time = first_step_time(lot);
            let world = &mut lot.world;
            let step = t3dd_ecs::change::VersionRange::after(world.version(), 1);
            if world.open_step(step, time).is_err() {
                return Ok(ExclusiveOutcome::Finish);
            }
            STEP_OPENED.store(true, Ordering::Release);
            Err(TaskFault {
                code: codes::UNKNOWN_TRACK,
            })
        });
        if let Err(refused) = rig.scheduler.install_graph(slot, failing) {
            panic!("{}", refused.error);
        }
        // The failed lot of service paused the track: it runs again.
        let later = start.saturating_add(NanoDuration(STEP_120));
        if let Some(track) = rig.conductor.tracks_mut().get_mut(track) {
            track.resume(later);
        }
        rig.settle(later);
        let lot = rig.home_lot(track);
        assert!(
            STEP_OPENED.load(Ordering::Acquire),
            "the failing lot opened its step"
        );
        assert!(lot.world.step().is_none(), "the step left on the worker");
        assert!(lot.world.storage_binding().is_ok());
        // The track that failed pauses: frame.stage_failed.
        assert!(matches!(
            rig.conductor.tracks().get(track).map(|track| track.state),
            Some(TrackState::Paused { .. })
        ));
        // One lot of steps failed, and one lot of service; the hook of the test saw only its
        // own kind.
        assert_eq!(rig.conductor.status().stage_failed[0], 1);
        assert_eq!(rig.conductor.status().stage_failed[1], 1);
        assert_eq!(HOOK_CALLS.load(Ordering::Acquire), 1);
        assert_eq!(rig.conductor.port_lost(), 0);
    });
}

#[test]
fn conductor_end_hook_costs_nothing() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.no_end_hook", Rate::whole(120), false, &probe, service);
        let Some(slot) = rig.conductor.track_slots(track).map(|slots| slots.step) else {
            panic!("the slots");
        };
        let failing = failing(&rig);
        if let Err(refused) = rig.scheduler.install_graph(slot, failing) {
            panic!("{}", refused.error);
        }
        let start = rig.conductor.time();
        rig.settle(start);
        assert_eq!(rig.conductor.status().stage_failed[0], 1);
        // With the conductor's hook alone, which finds no step open here, a failed lot comes
        // back unmarked; resumed, it fails again, and the passage allocates nothing.
        assert!(
            rig.conductor
                .track_lots(track)
                .is_some_and(|(lots, _)| lots[1] == 0)
        );
        let allocations = allocations_of!(|| {
            for step in 1..100 {
                if let Some(track) = rig.conductor.tracks_mut().get_mut(track) {
                    track.resume(start.saturating_add(NanoDuration(step * STEP_120)));
                }
                rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
            }
        });
        assert_eq!(allocations, 0);
        assert_eq!(rig.conductor.status().stage_failed[0], 100);
        assert_eq!(rig.conductor.port_lost(), 0);
    });
}

#[test]
fn markers_of_one_image_carry_its_number() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let images = Arc::new(ImageProbe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.marked", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let graph = image_graph(&rig.scheduler, &images);
        rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 60, start));
        // 120 Hz under 60 Hz: two steps an image, so 1 + 2 + 1 slots, past the 3 asked; with
        // them, the slot in reserve never hides a step done from the image that leaves
        // (`frame.md` amendment 9, point 27).
        assert_eq!(rig.conductor.pipeline_slots(track), Some((3, 4)));
        let marks = Arc::new(Mutex::new(Vec::new()));
        rig.conductor
            .set_pacing_markers(Some(Box::new(Counting(Arc::clone(&marks)))));
        for step in 0..20 {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        }
        let marks = marks.locked().clone();
        let numbers = |marker| -> Vec<u64> {
            marks
                .iter()
                .filter(|(seen, _)| *seen == marker)
                .map(|(_, image)| image.0)
                .collect()
        };
        // The start and the end of the preparation of an image carry the number the image
        // itself carries; the steps it shows carry it too, never a later one.
        let shown: Vec<u64> = images
            .images
            .locked()
            .iter()
            .map(|image| image.image)
            .collect();
        assert!(!shown.is_empty());
        assert_eq!(numbers(PacingMarker::RenderPrepStart), shown);
        assert_eq!(numbers(PacingMarker::RenderPrepEnd), shown);
        // Each lot of steps: its start and its end carry the image that shows its first step.
        let shows = |tick: u64| -> Option<u64> {
            images
                .images
                .locked()
                .iter()
                .find(|image| {
                    image
                        .spans
                        .iter()
                        .any(|(first, ticks)| (*first..*first + u64::from(*ticks)).contains(&tick))
                })
                .map(|image| image.image)
        };
        let lots: Vec<Option<u64>> = probe
            .lots
            .locked()
            .iter()
            .map(|lot| shows(lot.first))
            .collect();
        let starts = numbers(PacingMarker::SimStart);
        let ends = numbers(PacingMarker::SimEnd);
        assert_eq!(starts.len(), lots.len());
        assert_eq!(ends.len(), lots.len());
        for ((start, end), shown) in starts.iter().zip(&ends).zip(&lots) {
            // The last lots may not be shown yet.
            if let Some(shown) = shown {
                assert_eq!(start, shown, "starts {starts:?}, shown {lots:?}");
                assert_eq!(end, shown, "ends {ends:?}, shown {lots:?}");
            }
        }
        assert!(lots.iter().filter(|shown| shown.is_some()).count() >= 10);
    });
}

/// A hook that plays one of the track's other graphs, one step a lot.
struct OtherGraph {
    graph: GraphSlot,
}

impl TrackHook for OtherGraph {
    fn next_lot(&mut self, _track: TrackId) -> LotChoice {
        LotChoice::Run {
            graph: self.graph,
            max_ticks: 1,
        }
    }
}

#[test]
fn track_with_more_graphs_plays_the_one_its_hook_chooses() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let ran = Arc::new(AtomicU64::new(0));
        let counting = Arc::clone(&ran);
        let other = graph_of(&rig.scheduler, "test.other_graph", move |_, input| {
            let _ = lot(input);
            counting.fetch_add(1, Ordering::AcqRel);
            Ok(ExclusiveOutcome::Finish)
        });
        let service = idle_service(&rig.scheduler);
        let spec = spec("l2.more_graphs", Rate::whole(120), StepMode::Fixed, false);
        let track = rig.add_track_with(spec, &probe, service, vec![other]);
        let Some(slots) = rig.conductor.track_slots(track).cloned() else {
            panic!("the slots");
        };
        assert_eq!(slots.more.len(), 1, "a third graph");
        let mut hook = OtherGraph {
            graph: slots.more[0],
        };
        // Its check of a graph compiled (frame-L3 calls it) accepts by default.
        assert!(
            hook.validate_graph(track, &GraphSpec::new("test", Vec::new()))
                .is_ok()
        );
        if let Err(error) = rig.conductor.set_track_hook(track, Some(Box::new(hook))) {
            panic!("{error}");
        }
        let start = rig.conductor.time();
        for step in 0..5 {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        }
        assert!(ran.load(Ordering::Acquire) >= 5, "the chosen graph played");
        assert_eq!(probe.count_of(track), 0, "not the graph of steps");
    });
}

/// A lot of steps refused for its graph, not for a full queue, never holds the service of its
/// track back (`frame.md` amendment 9, point 33): the hook of the main track names a graph no
/// longer installed, every lot of its steps is refused (`task.unknown_graph`), and its lots of
/// service still leave, one after the other: every version reaches the other track.
#[test]
fn steps_refused_for_their_graph_never_hold_the_service_back() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let main_probe = Arc::new(Probe::default());
        let other_probe = Arc::new(Probe::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let main = rig.add_track("l2.main", Rate::whole(120), false, &main_probe, service);
        let service = idle_service(&rig.scheduler);
        let other = rig.add_track("l2.other", Rate::whole(120), false, &other_probe, service);
        let _ = script.settings.locked().track_born(other, "other");
        // A slot reserved, never installed: the scheduler refuses every run of it.
        let unknown = match rig.scheduler.reserve_graph_slot() {
            Ok(slot) => slot,
            Err(error) => panic!("{error}"),
        };
        let hook = OtherGraph { graph: unknown };
        if let Err(error) = rig.conductor.set_track_hook(main, Some(Box::new(hook))) {
            panic!("{error}");
        }
        let start = rig.conductor.time();
        let mut step = 0;
        for value in 1..=3 {
            script.write("trial.track.weight@other", value);
            rig.ask_service(main);
            for _ in 0..3 {
                step += 1;
                rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
            }
        }
        assert!(
            rig.conductor.status().run_refused[0] >= 3,
            "the steps refused"
        );
        assert_eq!(main_probe.count_of(main), 0, "no step of the main track");
        assert_eq!(script.lots.locked().len(), 3, "each lot of service left");
        let applied: Vec<u64> = other_probe
            .applied
            .locked()
            .iter()
            .map(|(_, version, _)| *version)
            .collect();
        assert_eq!(applied, script.versions.locked().clone(), "every version");
        assert_eq!(applied.len(), 3);
    });
}

/// A presentation clock of the tests: a display at 120 images a second.
struct TestPresentation;

impl PresentationClock for TestPresentation {
    fn cadence(&self) -> DisplayCadence {
        DisplayCadence {
            nominal_ns: 8_333_333,
            variable_range: None,
        }
    }

    fn next_target(&self) -> Option<Nanos> {
        Some(Nanos(1))
    }

    fn last_gpu_end(&self) -> Option<Nanos> {
        None
    }

    fn last_presented(&self) -> Option<(FrameIndex, Nanos)> {
        None
    }

    fn frame_generation(&self) -> bool {
        false
    }

    fn may_follow_sim(&self) -> bool {
        true
    }
}

#[test]
fn presentation_clock_is_kept() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        rig.conductor
            .set_presentation_clock(Some(Box::new(TestPresentation)));
        let clock = rig.conductor.presentation_clock();
        assert!(
            clock.is_some_and(|clock| clock.cadence().nominal_ns == 8_333_333
                && clock.next_target() == Some(Nanos(1))
                && clock.may_follow_sim())
        );
        rig.conductor.set_presentation_clock(None);
        assert!(rig.conductor.presentation_clock().is_none());
    });
}
