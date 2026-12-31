//! The images the system asks for (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` §3.10, §3.17 point 8): one image per
//! stage asked, drawn without a new step from the last state published, however many requests
//! and sources come between two images; a request at rest wakes the conductor, never the
//! simulation of a sleeping track; and while nobody asks, a cycle pays one atomic read, nothing
//! allocated. The cycles are led by hand at instants given, but for the wake at rest, which
//! runs the conductor's own loop and waits for facts, never for a delay.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the scheduler, the conductor, the test tracks and the test stage, not the scripts of service nor the probes of images"
)]
mod l2_common;

#[path = "l2_common/asleep.rs"]
mod asleep;

#[path = "l2_common/rest.rs"]
mod rest;

use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU64, AtomicUsize, Ordering};
use core::time::Duration;
use std::sync::{Arc, Mutex};
use t3dd_base::test_support::allocations_of;
use t3dd_base::test_support::{Lift, TEST_WAIT_LIMIT, held_while, until_within};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::name_key;
use t3dd_base::{NameKey, NanoDuration, Nanos, Rate, TrackId};
use t3dd_command::test_support::{call_now, local_person, result_at_once, test_registry};
use t3dd_command::{CallRequest, Registry};
use t3dd_frame::commands::{
    FRAME_SET, FrameOutputRequestImageCommand, RequestImageResult, StatusBoard,
};
use t3dd_frame::conductor::{
    FrameSettings, ImageReport, ImageRequest, LotKind, MAIN_OUTPUT, OutputBoardDoor, OutputId,
    OutputStage,
};
use t3dd_frame::test_support::OnDemandStage;
use t3dd_frame::track::TrackState;
use t3dd_settings::PublishedCopies;
use t3dd_tasks::{BoundGraph, ExclusiveOutcome, GraphSlot, Scheduler};

use asleep::put_to_sleep;
use l2_common::{
    LetGo, Probe, Rig, STEP_120, TestStage, graph_of, idle_service, image, within, within_alone,
};
use rest::{Relay, seen_rig};

/// The paused track of the rigs that rest.
const PAUSED_TRACK: &str = "p2.paused";

/// What an image of the tests saw: whether it was asked with `redraw`, the slots it took, and
/// the newest step they hold.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Drawn {
    redraw: bool,
    slots: usize,
    newest: Option<u64>,
}

/// The images of a stage of the tests.
#[derive(Default)]
struct Drawings {
    images: Mutex<Vec<Drawn>>,
    /// The images ended.
    done: AtomicU64,
    /// While set, an image, once recorded, holds before it ends.
    hold: AtomicBool,
}

impl Drawings {
    fn count(&self) -> usize {
        self.images.locked().len()
    }

    fn all(&self) -> Vec<Drawn> {
        self.images.locked().clone()
    }
}

/// The graph of an image that records what it saw.
fn drawing_graph(scheduler: &Scheduler, drawings: &Arc<Drawings>) -> BoundGraph {
    let drawings = Arc::clone(drawings);
    graph_of(scheduler, "test.drawn", move |_, input| {
        let image = image(input);
        drawings.images.locked().push(Drawn {
            redraw: image.request.redraw,
            slots: image.taken.len(),
            newest: image
                .taken
                .iter()
                .filter(|slot| slot.ticks() > 0)
                .map(|slot| slot.end().0 - 1)
                .max(),
        });
        held_while(&drawings.hold);
        drawings.done.fetch_add(1, Ordering::AcqRel);
        Ok(ExclusiveOutcome::Finish)
    })
}

/// A stage on demand added to `rig` under `name`: its identifier, its images, its calls.
fn on_demand(rig: &mut Rig, name: &str) -> (OutputId, Arc<Drawings>, Arc<AtomicU64>) {
    let drawings = Arc::new(Drawings::default());
    let graph = drawing_graph(&rig.scheduler, &drawings);
    let (output, calls) = on_demand_of(rig, name, graph);
    (output, drawings, calls)
}

/// A stage on demand whose image is the graph `graph`, added to `rig` under `name`: its
/// identifier, its calls.
fn on_demand_of(rig: &mut Rig, name: &str, graph: BoundGraph) -> (OutputId, Arc<AtomicU64>) {
    let stage = OnDemandStage::new();
    let calls = stage.calls();
    let (output, _) = rig.add_output(name_key(name), Box::new(stage), graph);
    (output, calls)
}

/// A stage of the tests at 120 images per second, from `start`, that keeps no mark of a request
/// of its own: the conductor alone makes its image leave without news.
fn scheduled(rig: &mut Rig, name: NameKey, start: Nanos) -> (OutputId, Arc<Drawings>) {
    let drawings = Arc::new(Drawings::default());
    let graph = drawing_graph(&rig.scheduler, &drawings);
    (
        rig.add_stage(name, TestStage::new(graph, 120, start)),
        drawings,
    )
}

/// A rig with one paused track at 120 steps per second: no step is ever played, nothing is
/// published.
fn paused_rig() -> (Rig, TrackId, Arc<Probe>) {
    let mut rig = Rig::new(2, &FrameSettings::default());
    let probe = Arc::new(Probe::default());
    let service = idle_service(&rig.scheduler);
    let track = rig.add_track("p2.paused", Rate::whole(120), true, &probe, service);
    (rig, track, probe)
}

#[test]
fn a_system_image_request_draws_one_image_without_a_new_step() {
    within(|| {
        let (mut rig, track, probe) = paused_rig();
        let start = rig.conductor.time();
        let (window, shown, calls) = on_demand(&mut rig, "window");
        let (main, ticking) = scheduled(&mut rig, MAIN_OUTPUT, start);
        // Nothing new: neither stage draws, at its cadence or not.
        rig.play_steps(start, 0, 10);
        assert_eq!((shown.count(), ticking.count()), (0, 0));
        let requests = rig.conductor.image_requests();
        requests.request(window);
        requests.request(main);
        let now = start.saturating_add(NanoDuration(10 * STEP_120));
        rig.settle(now);
        // One image each, asked with `redraw`, from no slot: no step was played.
        let one = [Drawn {
            redraw: true,
            slots: 0,
            newest: None,
        }];
        assert_eq!(shown.all(), one);
        assert_eq!(ticking.all(), one);
        assert_eq!(calls.load(Ordering::Acquire), 1);
        assert_eq!(probe.count_of(track), 0);
        // And no other: the request is answered.
        rig.play_steps(start, 11, 9);
        assert_eq!((shown.count(), ticking.count()), (1, 1));
    });
}

/// The commands of the loop of `rig`, its state and its board of the outputs published, as a host
/// publishes them.
fn commands_of(rig: &mut Rig) -> Registry {
    let (board, reader) = StatusBoard::new();
    rig.conductor.set_status_board(Some(Box::new(board)));
    test_registry(
        &[&FRAME_SET],
        vec![
            Box::new(reader) as _,
            Box::new(OutputBoardDoor::of(&rig.conductor.output_board())) as _,
        ],
    )
    .unwrap_or_else(|said| panic!("{said}"))
}

/// The stages `frame.output.request_image`, called with `args`, says it asked.
fn asked_by_command(registry: &Registry, args: &str) -> Vec<u32> {
    let result: RequestImageResult =
        result_at_once(registry, FrameOutputRequestImageCommand::NAME, args);
    result.outputs
}

#[test]
fn request_image_command_draws_one_image() {
    within(|| {
        let (mut rig, track, probe) = paused_rig();
        let registry = commands_of(&mut rig);
        let start = rig.conductor.time();
        let (window, shown, calls) = on_demand(&mut rig, "window");
        let (side, beside, _) = on_demand(&mut rig, "side");
        let [window, side] = [window, side].map(|stage| u32::from(stage.to_raw()));
        // Nothing new: neither draws.
        rig.play_steps(start, 0, 10);
        assert_eq!((shown.count(), beside.count()), (0, 0));
        // What would be asked, said: nothing is drawn.
        let request = CallRequest {
            dry_run: true,
            ..CallRequest::json(
                FrameOutputRequestImageCommand::NAME,
                "{\"output\":\"window\"}",
            )
        };
        let planned = call_now(&registry, &mut local_person(false), request);
        assert!(planned.dry_run && planned.error.is_none());
        // A stage that does not exist is refused by name, and nothing is drawn.
        for unknown in ["{\"output\":\"nowhere\"}", "{\"output\":\"99\"}"] {
            let refused = call_now(
                &registry,
                &mut local_person(false),
                CallRequest::json(FrameOutputRequestImageCommand::NAME, unknown),
            );
            assert_eq!(
                refused.error.as_ref().map(|error| error.code().as_str()),
                Some("frame.unknown_output"),
                "{unknown}"
            );
        }
        rig.play_steps(start, 10, 10);
        assert_eq!((shown.count(), beside.count()), (0, 0));
        // By its name: one image of that stage, asked with `redraw`, by the route of the system,
        // and no other.
        assert_eq!(
            asked_by_command(&registry, "{\"output\":\"window\"}"),
            [window]
        );
        rig.play_steps(start, 20, 10);
        let one = [Drawn {
            redraw: true,
            slots: 0,
            newest: None,
        }];
        assert_eq!(shown.all(), one);
        assert_eq!(calls.load(Ordering::Acquire), 1);
        assert_eq!(beside.count(), 0);
        // By its number, twice before the loop serves them: one image.
        let by_number = format!("{{\"output\":\"{side}\"}}");
        assert_eq!(asked_by_command(&registry, &by_number), [side]);
        assert_eq!(asked_by_command(&registry, &by_number), [side]);
        rig.play_steps(start, 30, 10);
        assert_eq!((shown.count(), beside.count()), (1, 1));
        // Every stage: one image each.
        assert_eq!(asked_by_command(&registry, "{}"), [window, side]);
        rig.play_steps(start, 40, 10);
        assert_eq!((shown.count(), beside.count()), (2, 2));
        assert_eq!(probe.count_of(track), 0, "no step was played for them");
    });
}

#[test]
fn image_requests_from_several_sources_give_one_image_per_stage() {
    within(|| {
        let (mut rig, _, _) = paused_rig();
        let start = rig.conductor.time();
        let (a, shown_a, calls_a) = on_demand(&mut rig, "a");
        let (b, shown_b, calls_b) = on_demand(&mut rig, "b");
        let (_, ticking) = scheduled(&mut rig, MAIN_OUTPUT, start);
        // Three sources, between two images: the window of each stage, its presentation, and
        // the graphics card for all.
        let sources: Vec<_> = [vec![a], vec![b, a], vec![]]
            .into_iter()
            .map(|stages| {
                let requests = rig.conductor.image_requests();
                std::thread::spawn(move || {
                    for _ in 0..100 {
                        for &stage in &stages {
                            requests.request(stage);
                        }
                        if stages.is_empty() {
                            requests.request_all();
                        }
                    }
                })
            })
            .collect();
        for source in sources {
            assert!(source.join().is_ok());
        }
        rig.settle(start);
        rig.play_steps(start, 1, 9);
        assert_eq!(
            (shown_a.count(), shown_b.count(), ticking.count()),
            (1, 1, 1),
            "one image per stage"
        );
        assert_eq!(
            (
                calls_a.load(Ordering::Acquire),
                calls_b.load(Ordering::Acquire)
            ),
            (1, 1)
        );
        // Requests that race the cycles, the conductor cycling while each is made: each is
        // served at the cycle that sees it or at the next, never lost, never twice.
        const ROUNDS: usize = 1_000;
        let requests = rig.conductor.image_requests();
        // The round the source may send, raised by the test; the request of a round sent; the
        // source let go if the test ends first.
        let (turn, sent, aborted) = (
            AtomicUsize::new(0),
            AtomicBool::new(false),
            AtomicBool::new(false),
        );
        let now = start.saturating_add(NanoDuration(10 * STEP_120));
        std::thread::scope(|scope| {
            // Raised as the test ends, failed or not, before the scope joins the source.
            let _abort = Lift::releasing(&aborted);
            let source = scope.spawn(|| {
                for round in 1..=ROUNDS {
                    // Met at most `TEST_WAIT_LIMIT`, the source let go by the test.
                    let met = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
                        turn.load(Ordering::Acquire) >= round || aborted.load(Ordering::Acquire)
                    });
                    if !met || aborted.load(Ordering::Acquire) {
                        return;
                    }
                    requests.request(a);
                    sent.store(true, Ordering::Release);
                }
            });
            for round in 1..=ROUNDS {
                // The request of the last round seen and cleared: the source sends the next.
                turn.store(round, Ordering::Release);
                let came = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
                    let came = sent.load(Ordering::Acquire);
                    if !came {
                        rig.cycle(now);
                    }
                    came
                });
                assert!(came, "round {round}: the request never sent");
                sent.store(false, Ordering::Release);
                rig.settle(now);
                assert_eq!(shown_a.count(), 1 + round, "round {round}: one image");
            }
            assert!(source.join().is_ok());
        });
        assert_eq!((shown_b.count(), ticking.count()), (1, 1));
    });
}

#[test]
fn request_all_reaches_every_stage_once() {
    within(|| {
        let (mut rig, _, _) = paused_rig();
        let start = rig.conductor.time();
        let stages: Vec<_> = ["one", "two", "three"]
            .into_iter()
            .map(|name| on_demand(&mut rig, name))
            .collect();
        let counts = |stages: &[(OutputId, Arc<Drawings>, Arc<AtomicU64>)]| {
            stages
                .iter()
                .map(|(_, shown, calls)| (shown.count(), calls.load(Ordering::Acquire)))
                .collect::<Vec<_>>()
        };
        let requests = rig.conductor.image_requests();
        requests.request_all();
        requests.request_all();
        rig.settle(start);
        rig.settle(start.saturating_add(NanoDuration(STEP_120)));
        assert_eq!(counts(&stages), [(1, 1); 3]);
        // A stage added before the conductor serves the request is asked too.
        requests.request_all();
        let mut stages = stages;
        stages.push(on_demand(&mut rig, "four"));
        rig.settle(start.saturating_add(NanoDuration(2 * STEP_120)));
        assert_eq!(counts(&stages), [(2, 2), (2, 2), (2, 2), (1, 1)]);
        // A request of one stage and one of all: one image each.
        if let Some((first, _, _)) = stages.first() {
            requests.request(*first);
        }
        requests.request_all();
        rig.settle(start.saturating_add(NanoDuration(3 * STEP_120)));
        rig.settle(start.saturating_add(NanoDuration(4 * STEP_120)));
        assert_eq!(counts(&stages), [(3, 3), (3, 3), (3, 3), (2, 2)]);
    });
}

#[test]
fn an_image_request_at_rest_wakes_the_conductor_once() {
    // The conductor's own loop, in real time: alone, so that no other test's record in the log
    // wakes it at rest.
    within_alone(|| {
        let (mut rig, seen) = seen_rig(PAUSED_TRACK);
        let (window_stage, shown, calls) = on_demand(&mut rig, "window");
        let requests = rig.conductor.image_requests();
        // The steps of the test, on the thread that watches the loop: at rest, a request, then
        // a burst of them while the loop, woken, has not served the first; its image held until
        // the loop waits for it, so that the image's wake comes after a wait of its own; then
        // the rest again.
        let step = Arc::new(AtomicU8::new(0));
        // The waits woken and those with a deadline, from the rest before the request to the
        // rest after its image.
        let episode = Arc::new([AtomicU64::new(u64::MAX), AtomicU64::new(u64::MAX)]);
        let (watch, watched, said) = (Arc::clone(&seen), Arc::clone(&shown), Arc::clone(&step));
        let episode_said = Arc::clone(&episode);
        let base = Arc::new([AtomicU64::new(0), AtomicU64::new(0)]);
        // The gate and the hold the steps raise, lowered as the steps fall, done or not.
        let lowered = {
            let (waits, drawings) = (Arc::clone(&seen), Arc::clone(&shown));
            LetGo::new(move || {
                waits.gate.store(false, Ordering::Release);
                drawings.hold.store(false, Ordering::Release);
            })
        };
        rig.run_until(TEST_WAIT_LIMIT, move || {
            let _lowered = &lowered;
            match said.load(Ordering::Acquire) {
                0 if watch.resting.load(Ordering::Acquire) => {
                    for (base, count) in base.iter().zip([&watch.woken, &watch.timed]) {
                        base.store(count.load(Ordering::Acquire), Ordering::Release);
                    }
                    watch.gate.store(true, Ordering::Release);
                    watched.hold.store(true, Ordering::Release);
                    requests.request(window_stage);
                    said.store(1, Ordering::Release);
                }
                1 if watch.held.load(Ordering::Acquire) => {
                    // The summary is still raised: none of these wakes the loop again.
                    for _ in 0..3 {
                        requests.request(window_stage);
                    }
                    requests.request_all();
                    watch.gate.store(false, Ordering::Release);
                    said.store(2, Ordering::Release);
                }
                2 if watched.count() >= 1
                    && watch.resting.load(Ordering::Acquire)
                    && watch.woken.load(Ordering::Acquire)
                        == base[0].load(Ordering::Acquire).saturating_add(1) =>
                {
                    // The image drawn and held, the loop in a wait for it: let it come back.
                    watched.hold.store(false, Ordering::Release);
                    said.store(3, Ordering::Release);
                }
                3 if watched.done.load(Ordering::Acquire) >= 1
                    && watch.resting.load(Ordering::Acquire)
                    && watch.woken.load(Ordering::Acquire)
                        >= base[0].load(Ordering::Acquire).saturating_add(2) =>
                {
                    for ((said, base), count) in episode_said
                        .iter()
                        .zip(base.iter())
                        .zip([&watch.woken, &watch.timed])
                    {
                        said.store(
                            count
                                .load(Ordering::Acquire)
                                .saturating_sub(base.load(Ordering::Acquire)),
                            Ordering::Release,
                        );
                    }
                    said.store(4, Ordering::Release);
                }
                _ => {}
            }
            said.load(Ordering::Acquire) == 4
        });
        assert_eq!(
            step.load(Ordering::Acquire),
            4,
            "the test stopped before its end: the request never served, or a wake too many while \
             the image was held"
        );
        // One image for the request and the burst, one call; at rest again, its wait has no
        // deadline: nothing wakes it periodically.
        assert_eq!(shown.count(), 1);
        assert_eq!(calls.load(Ordering::Acquire), 1);
        let [woken, timed] = [&episode[0], &episode[1]].map(|count| count.load(Ordering::Acquire));
        assert_eq!(timed, 0, "a wait at rest had a deadline");
        // The request's wake, and the image's: none of the burst left a wake behind.
        assert_eq!(woken, 2, "{woken} wakes");
        // The first request woke it, and none of the burst did.
        assert_eq!(rig.conductor.status().events.system_image_wakes, 1);
    });
}

#[test]
fn an_image_request_in_play_wakes_nothing() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("p2.player", Rate::whole(120), false, &probe, service);
        let (window, shown, calls) = on_demand(&mut rig, "window");
        let requests = rig.conductor.image_requests();
        // The conductor's own loop, a track playing: the request comes between two steps.
        let (playing, watched, asked) = (
            Arc::clone(&probe),
            Arc::clone(&shown),
            Arc::new(AtomicBool::new(false)),
        );
        let played_before = Arc::new(AtomicU64::new(0));
        let before = Arc::clone(&played_before);
        let steps = move || u64::try_from(playing.count_of(track)).unwrap_or(u64::MAX);
        // Until the image is drawn and the track has played a step more since the request.
        rig.run_until(TEST_WAIT_LIMIT, move || {
            if !asked.load(Ordering::Acquire) && steps() >= 2 {
                before.store(steps(), Ordering::Release);
                requests.request(window);
                asked.store(true, Ordering::Release);
            }
            asked.load(Ordering::Acquire)
                && watched.done.load(Ordering::Acquire) >= 1
                && steps() > before.load(Ordering::Acquire)
        });
        // Served by a cycle the play brought, without a wake of its own.
        assert_eq!(shown.count(), 1, "the image was drawn");
        assert_eq!(calls.load(Ordering::Acquire), 1);
        assert_eq!(
            rig.conductor.status().events.system_image_wakes,
            0,
            "a request in play woke the conductor"
        );
        let played = u64::try_from(probe.count_of(track)).unwrap_or(u64::MAX);
        assert!(
            played > played_before.load(Ordering::Acquire),
            "the track played on after the request"
        );
    });
}

#[test]
fn an_image_request_does_not_wake_a_sleeping_track() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("p2.sleeper", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let registry = commands_of(&mut rig);
        let (window, shown, _) = on_demand(&mut rig, "window");
        rig.play_steps(start, 0, 4);
        let _ = put_to_sleep(&mut rig, track, None);
        rig.settle(start.saturating_add(NanoDuration(4 * STEP_120)));
        let played = probe.count_of(track);
        assert!(played > 0, "the track played before it slept");
        let asleep = |rig: &Rig| matches!(rig.track_state(track), TrackState::Asleep { .. });
        assert!(asleep(&rig));
        let before = shown.count();
        rig.conductor.image_requests().request(window);
        // Long after: a hundred steps would be due were the track awake.
        let later = start.0 + 100 * STEP_120;
        rig.settle(Nanos(later));
        assert_eq!(shown.count(), before + 1, "the image was drawn");
        assert_eq!(probe.count_of(track), played, "no step was played");
        // It shows the last step published before the track slept.
        let last = probe.steps_of(track).into_iter().max();
        assert!(last.is_some());
        assert_eq!(
            shown.all().last().and_then(|drawn| drawn.newest),
            last,
            "the image shows the last step published"
        );
        assert!(asleep(&rig), "the track still sleeps");
        rig.play_steps(Nanos(later), 1, 9);
        assert_eq!(probe.count_of(track), played);
        assert_eq!(shown.count(), before + 1);
        // Nor does a request by command, answered at once.
        let _ = asked_by_command(&registry, "{\"output\":\"window\"}");
        rig.play_steps(Nanos(later), 10, 10);
        assert_eq!(shown.count(), before + 2, "the image asked by command");
        assert_eq!(probe.count_of(track), played, "no step was played");
        assert!(asleep(&rig), "the track still sleeps");
    });
}

/// Without a request, a cycle serves nothing, calls no stage, draws nothing and allocates
/// nothing; and a request allocates nothing either. That the cycle pays one atomic read, and
/// only one, is the code's: the single read of the summary in the cycle of the conductor, which
/// no test counts.
#[test]
fn a_cycle_without_request_serves_draws_and_allocates_nothing() {
    within(|| {
        let (mut rig, _, _) = paused_rig();
        let start = rig.conductor.time();
        let (window, shown, calls) = on_demand(&mut rig, "window");
        let (_, ticking) = scheduled(&mut rig, MAIN_OUTPUT, start);
        let requests = rig.conductor.image_requests();
        // Once through every path first, off the measure.
        requests.request_all();
        rig.settle(start);
        rig.settle(start.saturating_add(NanoDuration(STEP_120)));
        let served = |rig: &Rig| rig.conductor.status().events.system_image_requests;
        let (served_before, calls_before) = (served(&rig), calls.load(Ordering::Acquire));
        let images_before = (shown.count(), ticking.count());
        let mut now = start.0 + 2 * STEP_120;
        // Cycles at the stage's cadence, nobody asking: the summary read alone, nothing served,
        // nothing drawn, nothing allocated.
        let allocations = allocations_of!(|| {
            for _ in 0..1_000 {
                now += STEP_120;
                rig.cycle(Nanos(now));
            }
        });
        assert_eq!(allocations, 0, "a cycle without request allocated");
        assert_eq!(
            served(&rig),
            served_before,
            "a cycle without request served"
        );
        assert_eq!(calls.load(Ordering::Acquire), calls_before);
        assert_eq!((shown.count(), ticking.count()), images_before);
        // A request, and the cycles that serve it and take its image back: nothing allocated.
        let allocations = allocations_of!(|| {
            requests.request(window);
            rig.settle(Nanos(now));
        });
        assert_eq!(allocations, 0, "a request allocated");
        assert_eq!(served(&rig), served_before + 1);
        assert_eq!(shown.count(), images_before.0 + 1);
    });
}

/// The graph of the image of `output` out of the slot the conductor holds: the scheduler refuses its
/// images until it is installed again.
fn without_its_graph(rig: &Rig, output: OutputId) -> (GraphSlot, BoundGraph) {
    let Some(graph) = rig.conductor.output_graph(output) else {
        panic!("the stage holds its graph");
    };
    match rig.scheduler.clear_graph(graph) {
        Ok(Some(kept)) => (graph, kept),
        Ok(None) => panic!("the slot held the graph of the image"),
        Err(error) => panic!("the graph was not cleared: {error}"),
    }
}

#[test]
fn a_requested_image_the_scheduler_refuses_leaves_once_it_is_taken() {
    within(|| {
        let (mut rig, _, _) = paused_rig();
        let start = rig.conductor.time();
        let shown = Arc::new(Drawings::default());
        let graph = drawing_graph(&rig.scheduler, &shown);
        let (window, calls) = on_demand_of(&mut rig, "window", graph);
        let (graph, kept) = without_its_graph(&rig, window);
        rig.conductor.image_requests().request(window);
        rig.cycle(start);
        assert!(
            rig.conductor.status().run_refused[LotKind::Image.rank()] >= 1,
            "the image was refused"
        );
        assert_eq!(shown.count(), 0);
        // The graph back: the stage, which took the request as answered, is asked again, and
        // one image leaves.
        t3dd_tasks::test_support::install_bound(&rig.scheduler, graph, kept);
        rig.play_steps(start, 1, 9);
        assert_eq!(shown.count(), 1);
        // Once for the request, once again after the refusal, and no more.
        assert_eq!(calls.load(Ordering::Acquire), 2, "asked again once");
    });
}

/// A stage that asks an image of its own, as a window whose last image was lost: its word falls as
/// the image is due, and the system asks nothing.
struct OwnWord(Arc<AtomicBool>);

impl OutputStage for OwnWord {
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest> {
        Some(ImageRequest {
            redraw: self.0.swap(false, Ordering::AcqRel),
            ..ImageRequest::at(now)
        })
    }

    fn next_due(&self) -> Option<Nanos> {
        self.0.load(Ordering::Acquire).then_some(Nanos(0))
    }

    fn rate(&self) -> Option<Rate> {
        None
    }

    fn image_done(&mut self, _: &ImageReport, _: &PublishedCopies) {}
}

/// An image a stage asks itself, refused by the scheduler, is not forgotten: its word was taken with
/// the image due, and at rest nothing else would ask it. Fault to see failing: only the requests of
/// the system asked again after a refusal (the window keeps what it showed before).
#[test]
fn an_image_the_stage_asked_itself_leaves_after_a_refusal() {
    within(|| {
        let (mut rig, _, _) = paused_rig();
        let start = rig.conductor.time();
        let shown = Arc::new(Drawings::default());
        let graph = drawing_graph(&rig.scheduler, &shown);
        let word = Arc::new(AtomicBool::new(true));
        let stage = Box::new(OwnWord(Arc::clone(&word)));
        let (window, _) = rig.add_output(name_key("window"), stage, graph);
        let (graph, kept) = without_its_graph(&rig, window);
        rig.cycle(start);
        assert!(
            rig.conductor.status().run_refused[LotKind::Image.rank()] >= 1,
            "the image was refused"
        );
        assert!(!word.load(Ordering::Acquire), "its word was taken");
        t3dd_tasks::test_support::install_bound(&rig.scheduler, graph, kept);
        rig.play_steps(start, 1, 9);
        assert_eq!(shown.count(), 1, "one image, and no more");
    });
}

#[test]
fn a_request_raised_before_the_rest_keeps_the_conductor_from_sleeping() {
    // The conductor's own loop at rest, alone: only the test wakes it.
    within_alone(|| {
        let (mut rig, seen) = seen_rig(PAUSED_TRACK);
        let (window, shown, _) = on_demand(&mut rig, "window");
        let unused = Arc::new(Drawings::default());
        let armed = Arc::new(AtomicBool::new(false));
        // Never asked by the system itself: it draws nothing.
        let relay = Relay::new(
            rig.conductor.image_requests(),
            Some(window),
            Arc::clone(&armed),
        );
        if let Err(error) = rig.conductor.add_output_stage(
            &rig.scheduler,
            name_key("relay"),
            Box::new(relay),
            drawing_graph(&rig.scheduler, &unused),
        ) {
            panic!("the relay was not added: {error}");
        }
        let wake = rig.conductor.wake_handle();
        let (watch, watched, step) = (
            Arc::clone(&seen),
            Arc::clone(&shown),
            Arc::new(AtomicU8::new(0)),
        );
        let said = Arc::clone(&step);
        // The wakes of the loop when the held image is let go.
        let woken_at = AtomicU64::new(0);
        // The hold the steps raise, lowered as the steps fall, done or not.
        let lowered = {
            let drawings = Arc::clone(&shown);
            LetGo::new(move || drawings.hold.store(false, Ordering::Release))
        };
        rig.run_until(TEST_WAIT_LIMIT, move || {
            let _lowered = &lowered;
            match said.load(Ordering::Acquire) {
                // At rest: one cycle, by a wake of the test, whose relay asks for the image.
                0 if watch.resting.load(Ordering::Acquire) => {
                    watched.hold.store(true, Ordering::Release);
                    armed.store(true, Ordering::Release);
                    wake.wake();
                    said.store(1, Ordering::Release);
                }
                // The image drawn and held, the loop waiting for it: its return comes during a
                // wait, never before a sleep.
                1 if watched.count() >= 1 && watch.resting.load(Ordering::Acquire) => {
                    woken_at.store(watch.woken.load(Ordering::Acquire), Ordering::Release);
                    watched.hold.store(false, Ordering::Release);
                    said.store(2, Ordering::Release);
                }
                // The loop woken by the return of the image, past it, and waiting again: not the
                // wait it was in when the image ended.
                2 if watched.done.load(Ordering::Acquire) >= 1
                    && watch.woken.load(Ordering::Acquire) > woken_at.load(Ordering::Acquire)
                    && watch.resting.load(Ordering::Acquire) =>
                {
                    said.store(3, Ordering::Release);
                }
                _ => {}
            }
            said.load(Ordering::Acquire) == 3
        });
        assert_eq!(
            step.load(Ordering::Acquire),
            3,
            "the image asked before the rest never came"
        );
        let status = rig.conductor.status();
        // The request found the conductor awake: it woke nothing; the conductor, going to rest,
        // found it, skipped its sleep once, and served it.
        assert_eq!(status.events.system_image_wakes, 0);
        assert_eq!(status.tally.sleeps_skipped, 1, "{status:?}");
        assert_eq!(shown.count(), 1);
    });
}
