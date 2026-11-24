//! The hooks of the conductor: the track hook asked again when the track it waits on ends a
//! lot, hooks that cost nothing when none is placed, and the hook of end of a run, called on
//! the worker before the lot is deposited.

use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex};

use t3dd_base::{FrameIndex, Nanos, Rate, TrackId};
use t3dd_frame::conductor::{FrameSettings, LotChoice, LotKind, MAIN_OUTPUT, TrackHook};
use t3dd_frame::pacing::{PacingMarker, PacingMarkers};
use t3dd_frame::track::{TrackState, codes};
use t3dd_tasks::{GraphSlot, RunInput, RunOutcome, TaskFault};

use crate::l2_common::{
    ImageProbe, Probe, Rig, STEP_120, TestStage, graph_of, idle_service, image_graph, locked, lot,
    within,
};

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
        other.hold.store(true, Ordering::Release);
        let start = rig.conductor.time();
        rig.cycle(start);
        assert_eq!(asked.load(Ordering::Acquire), 1);
        for _ in 0..20 {
            rig.cycle(Nanos(start.0 + 3 * STEP_120));
            std::thread::yield_now();
        }
        assert_eq!(
            asked.load(Ordering::Acquire),
            1,
            "not asked again before the other's lot ends"
        );
        assert!(waiting.steps_of(a).is_empty());
        // The other's lot ends: the hook is asked again, and the track plays, one step a lot.
        other.hold.store(false, Ordering::Release);
        rig.settle(Nanos(start.0 + 3 * STEP_120));
        assert!(asked.load(Ordering::Acquire) >= 2);
        assert!(!waiting.steps_of(a).is_empty());
        let lots = locked(&waiting.lots).clone();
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
        locked(&self.0).push((marker, image));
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
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        let stage = TestStage::new(graph, 120, start);
        if let Err(error) =
            rig.conductor
                .add_output_stage(&rig.scheduler, MAIN_OUTPUT, Box::new(stage))
        {
            panic!("{error}");
        }
        for step in 0..10 {
            rig.settle(Nanos(start.0 + step * STEP_120));
        }
        // Without a track hook, markers or a presentation clock: nothing is asked or set, and
        // the steady state allocates nothing on the conductor.
        let allocations = allocation_counter::measure(|| {
            for step in 10..200 {
                rig.settle(Nanos(start.0 + step * STEP_120));
            }
        });
        assert_eq!(allocations.count_total, 0);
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
            rig.settle(Nanos(start.0 + step * STEP_120));
        }
        let marks = locked(&marks).clone();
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

/// The hook of end of the lots of steps of the test: it counts, checks its thread, and marks
/// the lot it closes, so that the conductor finds the mark when the lot comes back.
fn mark_failed_lot(input: &mut dyn RunInput, outcome: &RunOutcome) {
    HOOK_CALLS.fetch_add(1, Ordering::AcqRel);
    if *locked(&CONDUCTOR_THREAD) == Some(std::thread::current().id()) {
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

#[test]
fn run_end_hook_called_on_worker_before_deposit() {
    within(|| {
        *locked(&CONDUCTOR_THREAD) = Some(std::thread::current().id());
        let mut rig = Rig::new(2, &FrameSettings::default());
        assert!(
            rig.conductor
                .set_run_end_hook(LotKind::Step, mark_failed_lot)
        );
        assert!(
            !rig.conductor
                .set_run_end_hook(LotKind::Step, mark_failed_lot),
            "one hook a kind"
        );
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.end_hook", Rate::whole(120), false, &probe, service);
        let Some(slot) = rig.conductor.track_slots(track).map(|slots| slots.step) else {
            panic!("the slots");
        };
        // A lot that ends `Done` does not call the hook.
        let start = rig.conductor.time();
        rig.settle(start);
        assert_eq!(HOOK_CALLS.load(Ordering::Acquire), 0);
        // A lot that fails calls it, on the worker, before it is deposited: the conductor
        // takes back the lot with the hook's mark.
        let failing = failing(&rig);
        if let Err(refused) = rig.scheduler.install_graph(slot, failing) {
            panic!("{}", refused.error);
        }
        rig.settle(Nanos(start.0 + STEP_120));
        assert_eq!(HOOK_CALLS.load(Ordering::Acquire), 1);
        assert_eq!(
            HOOK_ON_CONDUCTOR.load(Ordering::Acquire),
            0,
            "never on the conductor"
        );
        // The mark came back with the lot: the track asked for its lot of service, which only
        // the hook's mark asks for here.
        assert!(
            rig.conductor
                .track_lots(track)
                .is_some_and(|(lots, _)| lots[1] == 1)
        );
        // The track that failed pauses: frame.stage_failed.
        assert!(matches!(
            rig.conductor.tracks().get(track).map(|track| track.state),
            Some(TrackState::Paused { .. })
        ));
        assert_eq!(rig.conductor.status().stage_failed[0], 1);
        assert_eq!(rig.conductor.port_lost(), 0);
    });
}

#[test]
fn run_end_hook_empty_costs_nothing() {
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
        // Without a hook, a failed lot comes back as it left; resumed, it fails again, and
        // the passage allocates nothing.
        assert!(
            rig.conductor
                .track_lots(track)
                .is_some_and(|(lots, _)| lots[1] == 0)
        );
        let allocations = allocation_counter::measure(|| {
            for step in 1..100 {
                if let Some(track) = rig.conductor.tracks_mut().get_mut(track) {
                    track.resume(Nanos(start.0 + step * STEP_120));
                }
                rig.settle(Nanos(start.0 + step * STEP_120));
            }
        });
        assert_eq!(allocations.count_total, 0);
        assert_eq!(rig.conductor.status().stage_failed[0], 100);
        assert_eq!(rig.conductor.port_lost(), 0);
    });
}
