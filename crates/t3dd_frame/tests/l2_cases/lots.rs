//! The lots of the conductor: two tracks at once, the back-pressure of a stalled output, a lot
//! refused and retried, the lockstep cycle, and the probe of the scheduler that never runs on
//! the conductor.

use core::sync::atomic::Ordering;
use core::time::Duration;
use std::sync::Arc;
use std::time::Instant;
use t3dd_base::test_support::{Lift, TEST_WAIT_LIMIT, held_until};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::name_key;
use t3dd_base::{NanoDuration, Nanos, Rate, TickIndex, TrackId};
use t3dd_frame::conductor::{
    ConductorDrive, FrameSettings, LockstepPhase, MAIN_OUTPUT, TrackClockSettings, codes,
};
use t3dd_frame::track::TrackState;
use t3dd_settings::PublishTarget;
use t3dd_tasks::{
    AttachedRole, Band, Count, Counter, ExclusiveOutcome, TaskContext, TaskKind, TaskPayload,
    TaskTraits, ThreadKind,
};

use crate::l2_common::journal::{journal_holds, journal_holds_after};
use crate::l2_common::settings::TrialSettings;
use crate::l2_common::source::lockstep;
use crate::l2_common::{
    ImageProbe, MS, Probe, Rig, STEP_120, ServiceScript, TestStage, config, graph_of, idle_service,
    image_graph, images_made, main_service, overlap, settle_but_held, wait_for, within,
};

#[test]
fn tracks_run_concurrently() {
    within(|| {
        let mut rig = Rig::new(4, &FrameSettings::default());
        let first = Arc::new(Probe::default());
        let second = Arc::new(Probe::default());
        // Each step turns for two milliseconds: two lots launched at once overlap.
        first.spin_ns.store(2 * MS, Ordering::Release);
        second.spin_ns.store(2 * MS, Ordering::Release);
        let service = idle_service(&rig.scheduler);
        let a = rig.add_track("l2.first", Rate::whole(120), false, &first, service);
        let service = idle_service(&rig.scheduler);
        let b = rig.add_track("l2.second", Rate::whole(120), false, &second, service);
        let start = rig.conductor.time();
        for step in 0..20 {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        }
        let lots_a = first.lots.locked().clone();
        let lots_b = second.lots.locked().clone();
        assert_eq!(first.steps_of(a), (0..20).collect::<Vec<_>>());
        assert_eq!(second.steps_of(b), (0..20).collect::<Vec<_>>());
        let overlapped = lots_a.iter().any(|lot_a| {
            lots_b
                .iter()
                .any(|lot_b| overlap(lot_a, lot_b) && lot_a.thread != lot_b.thread)
        });
        assert!(overlapped, "the lots of two tracks never ran at once");
    });
}

#[test]
fn output_stall_bounded() {
    within(|| {
        // Four steps pending at most, eight of lag before time is dropped: a stall of five
        // steps is caught up, one of twenty drops time.
        let settings = FrameSettings {
            track_clock: TrackClockSettings {
                max_backlog_ticks: Some(8),
                max_pending_ticks: Some(4),
                ..FrameSettings::default().track_clock
            },
            ..FrameSettings::default()
        };
        let mut rig = Rig::new(2, &settings);
        let probe = Arc::new(Probe::default());
        let images = Arc::new(ImageProbe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.stall", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let graph = image_graph(&rig.scheduler, &images);
        let stage = TestStage::new(graph, 120, start);
        let stalled = Arc::clone(&stage.stalled);
        rig.add_stage(MAIN_OUTPUT, stage);
        let mut step = 0;
        let mut run = |rig: &mut Rig, count: u64| {
            for _ in 0..count {
                step += 1;
                rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
            }
        };
        run(&mut rig, 10);
        let dropped = |rig: &Rig| {
            rig.conductor
                .tracks()
                .get(track)
                .map_or(u64::MAX, |track| track.clock.dropped().events)
        };
        let dropped_ticks = |rig: &Rig| {
            rig.conductor
                .tracks()
                .get(track)
                .map_or(u64::MAX, |track| track.clock.dropped().ticks)
        };
        stalled.store(true, Ordering::Release);
        run(&mut rig, 5);
        stalled.store(false, Ordering::Release);
        run(&mut rig, 10);
        assert_eq!(dropped(&rig), 0, "a stall of five steps drops nothing");
        let played = probe.steps_of(track);
        assert_eq!(
            played,
            (0..played.len() as u64).collect::<Vec<_>>(),
            "no step lost"
        );
        // Every step of the time gone by is played: at 25 periods, the steps 0 to 25.
        assert_eq!(played.len(), 26, "the steps of the time elapsed");
        let caught_up = played.len();
        stalled.store(true, Ordering::Release);
        run(&mut rig, 20);
        stalled.store(false, Ordering::Release);
        run(&mut rig, 10);
        assert!(dropped(&rig) >= 1, "a stall of twenty steps drops time");
        let played = probe.steps_of(track);
        assert!(played.len() > caught_up);
        // What was not played was dropped, and counted: at 55 periods, 56 steps in all.
        assert_eq!(played.len() as u64 + dropped_ticks(&rig), 56);
        assert_eq!(
            played,
            (0..played.len() as u64).collect::<Vec<_>>(),
            "no step played twice"
        );
        // No slot ever held more steps than its index was reserved for.
        assert!(images.images.locked().iter().all(|seen| seen.ticks() <= 4));
    });
}

/// A task that counts nothing: what fills the queues.
fn fill(_: &TaskContext<'_>, _: TaskPayload) {}

static FILL: TaskKind = TaskKind {
    name: "test.fill",
    run: fill,
};

/// A track of 120 steps a second, `probe` its probe, at home at `start`, whose next lot is
/// refused: every worker of `rig` held until `release` falls, every queue of the bands of a
/// frame full. `release` comes first, to fall before the rig: never a rig that waits for its
/// held workers.
pub(super) struct RefusedTrack<'a> {
    pub release: Option<Lift<'a>>,
    pub rig: Rig,
    pub probe: Arc<Probe>,
    pub track: TrackId,
    pub start: Nanos,
}

/// Runs `body` on a `RefusedTrack` named `name`. The workers are released once `body` is done,
/// or has failed, before the rig goes: never a rig that waits for its held workers.
pub(super) fn with_refused_track(name: &str, body: impl FnOnce(&mut RefusedTrack<'_>)) {
    let config = short_queues();
    let mut rig = Rig::with(&config, &FrameSettings::default(), ConductorDrive::Owned);
    let probe = Arc::new(Probe::default());
    let service = idle_service(&rig.scheduler);
    let track = rig.add_track(name, Rate::whole(120), false, &probe, service);
    let start = rig.conductor.time();
    rig.settle(start);
    let release = Arc::new(core::sync::atomic::AtomicBool::new(false));
    let mut refused = RefusedTrack {
        release: Some(Lift::releasing(&release)),
        rig,
        probe,
        track,
        start,
    };
    jam(&refused.rig, &release, &config, &[Band::Frame]);
    body(&mut refused);
}

#[test]
fn refused_run_is_retried() {
    within(|| {
        with_refused_track("l2.refused", |refused| {
            let RefusedTrack {
                rig,
                probe,
                track,
                start,
                release,
            } = refused;
            let (track, start) = (*track, *start);
            let now = start.saturating_add(NanoDuration(STEP_120));
            let report = rig.cycle(now);
            // Refused, the lot is tried again within a period, or when a lot comes back: the
            // loop never spins on a full queue.
            assert!(
                report.deadline.is_some_and(|deadline| deadline > now),
                "{report:?}"
            );
            let refused = rig
                .conductor
                .track_lots(track)
                .map_or(0, |(_, refused)| refused[0]);
            assert!(refused >= 1, "the lot was refused");
            assert_eq!(rig.conductor.status().run_refused[0], refused);
            assert!(!rig.conductor.in_flight_of(track), "the input came back");
            drop(release.take());
            wait_for("the lot retried", || {
                rig.settle(start.saturating_add(NanoDuration(STEP_120)));
                probe.count_of(track) >= 2
            });
            assert_eq!(
                probe.steps_of(track),
                vec![0, 1],
                "no step lost nor played twice"
            );
        });
    });
}

#[test]
fn lockstep_alternates_steps_and_images() {
    within(|| {
        let settings = lockstep(2);
        let mut rig = Rig::new(2, &settings);
        let probe = Arc::new(Probe::default());
        let images = Arc::new(ImageProbe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.lockstep", Rate::whole(120), false, &probe, service);
        // Without an output, the mode is refused.
        let refused = rig
            .conductor
            .cycle(&rig.scheduler, &mut rig.services, rig.conductor.time());
        assert!(refused.is_err_and(|error| error.code == codes::LOCKSTEP_NEEDS_OUTPUT));
        let start = rig.conductor.time();
        let graph = image_graph(&rig.scheduler, &images);
        rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 60, start));
        // Whatever the time, each image shows two steps, and the next steps wait for it. The
        // cycle never rests: a lot is always in flight, steps or image.
        wait_for("fifty images", || {
            rig.cycle(start);
            images.images_count() >= 50
        });
        // Every lot in flight ends before anything is read; no cycle launches another.
        wait_for("the lots back", || {
            rig.conductor.lots_back() >= rig.conductor.in_flight()
        });
        let seen = images.images.locked().clone();
        assert!(seen.iter().all(|image| image.ticks() == 2), "{seen:?}");
        assert!(
            seen.windows(2)
                .all(|pair| pair[1].image == pair[0].image + 1),
            "no image skipped"
        );
        let played = probe.steps_of(track).len() as u64;
        assert!(played == 2 * seen.len() as u64 || played == 2 * seen.len() as u64 + 2);
        assert!(matches!(
            rig.conductor.lockstep_phase(),
            LockstepPhase::Steps | LockstepPhase::Image
        ));
    });
}

#[test]
fn conductor_never_runs_the_probe() {
    within(|| {
        let mut rig = Rig::with(
            &config(
                2,
                Some(t3dd_tasks::ThrottleConfig::SHORTEST_INTERVAL.0 / t3dd_base::NS_PER_MS),
            ),
            &FrameSettings::default(),
            ConductorDrive::Owned,
        );
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.probe", Rate::whole(120), false, &probe, service);
        // Stopped once the track played in real time for two intervals of the probe, the
        // shortest its setting admits: a state, not a pause.
        let interval = t3dd_tasks::ThrottleConfig::SHORTEST_INTERVAL.0;
        let frames =
            usize::try_from(2 * 120 * interval / t3dd_base::NS_PER_SECOND).unwrap_or(usize::MAX);
        // Played by windows of two intervals until the probe ran: a loaded machine may leave
        // no rest to the workers within one window, so the fact is waited for, under a bound.
        let (started, limit) = (Instant::now(), TEST_WAIT_LIMIT);
        let mut played = 0;
        loop {
            played += frames;
            let counting = Arc::clone(&probe);
            let target = played;
            // One bound for the whole wait: each window has what the loop has left.
            rig.run_until(limit.saturating_sub(started.elapsed()), move || {
                counting.count_of(track) > target
            });
            // Both facts read, then judged: the bound fails the test, it never excuses one.
            let reached = probe.count_of(track) > played;
            let status = rig.scheduler.status();
            let probes = status.counters[Counter::ProbesRun.rank()];
            // What is missing, said before any exit: the probe at the bound, or else the track.
            assert!(
                probes > 0 || started.elapsed() < limit,
                "the probe ran, on the workers"
            );
            assert!(reached, "the track played in real time");
            if probes > 0 {
                break;
            }
        }
        // The conductor has no place of participant: it runs no task, the probe neither.
        let threads = rig.scheduler.thread_list();
        let conductor = threads
            .iter()
            .find(|record| record.kind == ThreadKind::Attached(AttachedRole::Conductor));
        assert!(conductor.is_some_and(|record| record.participant.is_none()));
    });
}

#[test]
fn close_takes_back_its_lots_and_unregisters_its_port() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.close", Rate::whole(120), false, &probe, service);
        let Some(slots) = rig.conductor.track_slots(track).cloned() else {
            panic!("the slots of the track");
        };
        let port = rig.conductor.port_id();
        std::thread::scope(|scope| {
            // A lot in flight when the conductor closes: it waits for it.
            let held = Lift::holding(&probe.hold);
            rig.cycle(rig.conductor.time());
            assert!(rig.conductor.in_flight_of(track));
            let releaser = scope.spawn(move || {
                std::thread::sleep(Duration::from_millis(30));
                drop(held);
            });
            let Rig {
                conductor,
                scheduler,
                mut services,
            } = rig;
            if let Err(error) = conductor.close(&scheduler, &mut services) {
                panic!("{error}");
            }
            // Read before the releaser is joined: a close that did not wait would return before
            // the block was lifted.
            assert!(
                !probe.hold.load(Ordering::Acquire),
                "close waited for its lot"
            );
            assert_eq!(
                probe.steps_of(track),
                vec![0],
                "the lot came back before the close"
            );
            assert!(releaser.join().is_ok());
            // The port and the slots are the scheduler's again: unknown to it now.
            assert!(scheduler.unregister_port(port).is_err());
            assert!(scheduler.release_graph_slot(slots.step).is_err());
            assert!(scheduler.release_graph_slot(slots.service).is_err());
        });
    });
}

#[test]
fn lockstep_raise_of_pending_ticks_is_journaled() {
    within(|| {
        let mut settings = lockstep(6);
        settings.track_clock.max_pending_ticks = Some(3);
        let mut rig = Rig::new(2, &settings);
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.raised", Rate::whole(120), false, &probe, service);
        let limits = rig
            .conductor
            .tracks()
            .get(track)
            .map(|track| track.clock.limits().max_pending_ticks);
        assert_eq!(limits, Some(6), "raised to the steps of one image");
        assert!(journal_holds("max_pending_ticks raised from 3 to 6"));
        // Without lockstep, nothing is raised.
        let plain = FrameSettings {
            track_clock: TrackClockSettings {
                max_pending_ticks: Some(3),
                ..FrameSettings::default().track_clock
            },
            ..FrameSettings::default()
        };
        let raise = plain
            .track_clock
            .lockstep_raise(plain.clock_mode, Rate::whole(120), None);
        assert_eq!(raise, None);
    });
}

/// A scheduler of one worker of frame whose queues hold the fewest tasks their settings admit:
/// what `jam` fills.
pub(super) fn short_queues() -> t3dd_tasks::SchedulerConfig {
    let mut config = config(1, None);
    config.global_queue_slots =
        Count::Set(*t3dd_tasks::TaskSettings::GLOBAL_QUEUE_SLOTS_RANGE.start());
    config.local_queue_slots = *t3dd_tasks::TaskSettings::LOCAL_QUEUE_SLOTS_RANGE.start();
    config
}

/// The workers of `config`: those of frame and those of service, as the tests set them.
fn workers_of(config: &t3dd_tasks::SchedulerConfig) -> u32 {
    let count = |count: Count| match count {
        Count::Set(count) => count,
        Count::Auto => panic!("the tests set their workers"),
    };
    count(config.frame_workers) + count(config.service_workers)
}

/// Holds every worker of `rig` until `release`, then fills the queues of `bands`: the next run
/// asked on them is refused.
pub(super) fn jam(
    rig: &Rig,
    release: &Arc<core::sync::atomic::AtomicBool>,
    config: &t3dd_tasks::SchedulerConfig,
    bands: &[Band],
) {
    hold_workers(rig, release, workers_of(config));
    for &band in bands {
        while rig
            .scheduler
            .spawn_fixed(&FILL, TaskPayload::default(), band)
            .is_ok()
        {}
    }
}

/// Holds every worker of `rig`, `workers` of them, with a task held until `release` rises, and
/// waits until each holds one: `workers` tasks in each band, so that each worker finds one it
/// takes, whichever the others took first.
fn hold_workers(rig: &Rig, release: &Arc<core::sync::atomic::AtomicBool>, workers: u32) {
    let started = Arc::new(core::sync::atomic::AtomicU32::new(0));
    for band in [Band::Frame, Band::Deferred]
        .into_iter()
        .flat_map(|band| (0..workers).map(move |_| band))
    {
        let release = Arc::clone(release);
        let started = Arc::clone(&started);
        let held = rig.scheduler.spawn_boxed(
            band,
            TaskTraits::default(),
            Box::new(move |_| {
                started.fetch_add(1, Ordering::AcqRel);
                held_until(&release);
            }),
        );
        assert!(held.is_ok());
    }
    wait_for("every worker held", || {
        started.load(Ordering::Acquire) >= workers
    });
}

#[test]
fn refused_image_keeps_its_slots_in_order() {
    within(|| {
        let config = short_queues();
        let mut rig = Rig::with(&config, &FrameSettings::default(), ConductorDrive::Owned);
        let probe = Arc::new(Probe::default());
        let images = Arc::new(ImageProbe::default());
        let service = idle_service(&rig.scheduler);
        let _track = rig.add_track("l2.ordered", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let graph = image_graph(&rig.scheduler, &images);
        let stage = TestStage::new(graph, 60, start);
        let stalled = Arc::clone(&stage.stalled);
        stalled.store(true, Ordering::Release);
        rig.add_stage(MAIN_OUTPUT, stage);
        // Two slots published for the stage, oldest first.
        rig.settle(start);
        rig.settle(start.saturating_add(NanoDuration(STEP_120)));
        // Every worker held, every queue full: the image is refused, its slots go back.
        let release = Arc::new(core::sync::atomic::AtomicBool::new(false));
        let lift = Lift::releasing(&release);
        jam(&rig, &release, &config, &[Band::Urgent]);
        stalled.store(false, Ordering::Release);
        rig.cycle(start.saturating_add(NanoDuration(2 * STEP_120)));
        assert!(
            rig.conductor.status().run_refused[2] >= 1,
            "the image was refused"
        );
        drop(lift);
        for step in 3..8 {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        }
        // The next image took them in their order.
        let seen = images.images.locked().clone();
        let Some(first) = seen.first() else {
            panic!("an image after the refusal");
        };
        let firsts: Vec<u64> = first.spans.iter().map(|(first, _)| *first).collect();
        assert!(firsts.len() >= 2, "{first:?}");
        assert!(
            firsts.windows(2).all(|pair| pair[0] < pair[1]),
            "the slots in their order: {firsts:?}"
        );
        assert_eq!(firsts.first(), Some(&0));
    });
}

#[test]
fn service_lot_moves_the_version_base_on() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let seen = Arc::clone(&probe);
        let service = graph_of(&rig.scheduler, "test.versioned_service", move |ctx, _| {
            seen.versions.locked().push(ctx.version());
            Ok(ExclusiveOutcome::Finish)
        });
        let track = rig.add_track("l2.versions", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        rig.settle(start);
        rig.ask_service(track);
        rig.settle(start);
        rig.settle(start.saturating_add(NanoDuration(STEP_120)));
        // A step, a lot of service, a step: each later lot starts from the base the lot
        // before reached (§3.6).
        let versions = probe.versions.locked().clone();
        assert_eq!(versions.len(), 3, "{versions:?}");
        assert!(
            versions.windows(2).all(|pair| pair[0] < pair[1]),
            "versions in order, none used twice: {versions:?}"
        );
    });
}

#[test]
fn a_second_run_starts_again() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.twice", Rate::whole(120), false, &probe, service);
        let counting = Arc::clone(&probe);
        rig.run_until(TEST_WAIT_LIMIT, move || counting.count_of(track) >= 3);
        let first = probe.count_of(track);
        assert!(first >= 3);
        let counting = Arc::clone(&probe);
        rig.run_until(TEST_WAIT_LIMIT, move || {
            counting.count_of(track) >= first + 3
        });
        assert!(probe.count_of(track) >= first + 3, "the second run played");
    });
}

#[test]
fn two_stages_pass_each_slot_on_and_bound_the_pending_steps() {
    within(|| {
        let settings = FrameSettings {
            track_clock: TrackClockSettings {
                max_pending_ticks: Some(4),
                max_backlog_ticks: Some(64),
                ..FrameSettings::default().track_clock
            },
            ..FrameSettings::default()
        };
        let mut rig = Rig::new(2, &settings);
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.two_stages", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let main_images = Arc::new(ImageProbe::default());
        let wall_images = Arc::new(ImageProbe::default());
        let graph = image_graph(&rig.scheduler, &main_images);
        rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
        let graph = image_graph(&rig.scheduler, &wall_images);
        let mut wall = TestStage::new(graph, 120, start);
        // It must show every step: it never skips, and its steps count as pending.
        wall.every_step = true;
        let stalled = Arc::clone(&wall.stalled);
        stalled.store(true, Ordering::Release);
        rig.add_stage(name_key("wall"), wall);
        // The port holds a lot per track and one per stage.
        assert!(rig.conductor.port_capacity() >= settings.tracks_limit + 2);
        let pending = |rig: &Rig| {
            rig.conductor
                .ring(track)
                .map_or(u32::MAX, t3dd_frame::ring::FrameRing::pending_ticks)
        };
        // The second stage stalled: the first reads each slot, which waits for the second;
        // its steps count until the second takes them, and the track holds.
        for step in 1..=12 {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
            assert!(pending(&rig) <= 4, "{} pending", pending(&rig));
        }
        assert!(pending(&rig) >= 1);
        let ticks = |probe: &ImageProbe| -> u64 {
            probe
                .images
                .locked()
                .iter()
                .map(|image| u64::from(image.ticks()))
                .sum()
        };
        assert!(ticks(&main_images) > 0);
        assert_eq!(ticks(&wall_images), 0);
        assert!(probe.count_of(track) < 12, "the track held");
        // The second stage goes on: it takes each slot after the first, and every step played
        // is shown by both.
        stalled.store(false, Ordering::Release);
        for step in 13..=30 {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        }
        if let Some(track) = rig.conductor.tracks_mut().get_mut(track) {
            let _ = track.pause(start.saturating_add(NanoDuration(30 * STEP_120)));
        }
        for step in 31..=36 {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        }
        let played = probe.count_of(track) as u64;
        assert_eq!(ticks(&main_images), played);
        assert_eq!(ticks(&wall_images), played);
        assert_eq!(pending(&rig), 0);
    });
}

/// The last record of the journal so far, once what was written is drained into its history.
fn journal_mark() -> u64 {
    struct Last(u64);
    impl t3dd_journal::JournalSink for Last {
        fn record(&mut self, entry: &t3dd_journal::JournalEntry<'_>) {
            self.0 = self.0.max(entry.sequence());
        }

        fn gap(&mut self, _: &t3dd_journal::JournalGap) {}
    }
    let _ = t3dd_journal::drain();
    let mut last = Last(0);
    let _ = t3dd_journal::read_after(0, &t3dd_journal::JournalFilter::ALL, &mut last);
    last.0
}

/// Dropped without `close`, the conductor says in the journal what stays taken: the line is
/// looked for after a mark taken just before.
#[test]
fn conductor_dropped_without_close_says_so() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        for rank in 0..7 {
            let service = idle_service(&rig.scheduler);
            let _ = rig.add_track(
                &format!("l2.dropped{rank}"),
                Rate::whole(120),
                false,
                &probe,
                service,
            );
        }
        let mark = journal_mark();
        drop(rig);
        assert!(journal_holds_after(
            mark,
            "a frame conductor was dropped without close: its port of end and the slots of the graphs of its 7 tracks stay taken"
        ));
    });
}

/// A stop asked before `run` is kept: the loop takes back what is in flight and returns at
/// once; the run after it goes on as usual.
#[test]
fn a_stop_asked_before_run_is_kept() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.stopped", Rate::whole(120), false, &probe, service);
        rig.conductor.stop_handle().request();
        if let Err(error) = rig.conductor.run(&rig.scheduler, &mut rig.services) {
            panic!("{error}");
        }
        assert!(probe.count_of(track) <= 1, "it returned at once");
        let counting = Arc::clone(&probe);
        rig.run_until(TEST_WAIT_LIMIT, move || counting.count_of(track) >= 3);
        assert!(probe.count_of(track) >= 3, "the next run played");
    });
}

/// A lot of no step of the main track refused by the scheduler, nothing in flight, no stage:
/// the conductor tries it again at its deadline, and the main track and its service go on.
#[test]
fn refused_lot_of_no_step_is_tried_again() {
    within(|| {
        let config = short_queues();
        let settings = FrameSettings {
            settings_mailbox_slots: 2,
            ..FrameSettings::default()
        };
        let mut rig = Rig::with(&config, &settings, ConductorDrive::Owned);
        let probe = Arc::new(Probe::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let main = rig.add_track("l2.main", Rate::whole(120), false, &probe, service);
        let _ = script.settings.locked().track_born(main, "main");
        for value in 1..=3 {
            script.write("trial.track.weight@main", value);
        }
        // Its own mailbox full, a version waiting on the route, its lot asking for its
        // service: only a lot of no step lets it go on.
        let start = rig.conductor.time();
        rig.settle(start);
        for _ in 0..3 {
            rig.ask_service(main);
            rig.settle(start);
        }
        rig.ask_service(main);
        let release = Arc::new(core::sync::atomic::AtomicBool::new(false));
        let lift = Lift::releasing(&release);
        jam(&rig, &release, &config, &[Band::Frame]);
        let report = rig.cycle(start);
        assert!(
            rig.conductor.status().run_refused[0] >= 1,
            "the lot was refused"
        );
        assert_eq!(rig.conductor.in_flight(), 0);
        assert!(
            report.deadline.is_some_and(|deadline| deadline > start),
            "tried again at a deadline: {report:?}"
        );
        drop(lift);
        wait_for("the service again", || {
            rig.settle(start.saturating_add(NanoDuration(STEP_120)));
            script.lots.locked().len() >= 4
        });
    });
}

/// In a cycle, the master's image leaves before the lots of steps: when steps and images fall at
/// the same instant and a second stage holds the slots (stalled, it may skip), no lot continues the
/// slot the master was about to read, and the master shows each step at its next image.
#[test]
fn the_master_sees_each_step_at_its_next_image() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.seen", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = image_graph(&rig.scheduler, &images);
        rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
        let graph = image_graph(&rig.scheduler, &Arc::new(ImageProbe::default()));
        let wall = TestStage::new(graph, 120, start);
        wall.stalled.store(true, Ordering::Release);
        let wall = rig.add_stage(name_key("wall"), wall);
        for step in 1..=60 {
            rig.settle(start.saturating_add(NanoDuration(step * STEP_120)));
        }
        assert!(probe.count_of(track) >= 59);
        assert!(
            rig.conductor
                .steps_skipped(wall)
                .is_some_and(|skipped| skipped > 0)
        );
        // Past the first images, each shows the one step played since the one before.
        let seen: Vec<u32> = images
            .images
            .locked()
            .iter()
            .skip(2)
            .map(crate::l2_common::ImageSeen::ticks)
            .collect();
        assert!(seen.len() >= 50, "{} images", seen.len());
        assert!(seen.iter().all(|&ticks| ticks == 1), "{seen:?}");
        assert_eq!(rig.conductor.status().holds.pending_blocked, 0);
    });
}

/// A slow stage that may skip, with long images, never starves the master nor holds the track: its
/// image takes only its newest slot. A master at 120 Hz, a third of a step after the steps; a stage
/// at 30 Hz, two thirds after them, so that it leaves while the lots and the master are home and
/// every slot waits for it, its images 40 ms long, then 200 ms (5, then 24 steps): past the
/// warm-up, each image of the master shows a new step, and the track is held neither for want of a
/// slot nor by `max_pending_ticks`. Before the rule, the slow stage took every slot but one, and
/// the master showed nothing for five images out of eight.
#[test]
fn a_slow_skipping_stage_never_starves_the_master() {
    within(|| {
        for steps_out in [5_u32, 24] {
            let mut rig = Rig::new(2, &FrameSettings::default());
            let probe = Arc::new(Probe::default());
            let service = idle_service(&rig.scheduler);
            let track = rig.add_track("l2.never_starved", Rate::whole(120), false, &probe, service);
            let start = rig.conductor.time();
            let master_images = Arc::new(ImageProbe::default());
            let graph = image_graph(&rig.scheduler, &master_images);
            // A third of a step after the steps, the master; two thirds after, the slow stage.
            let third = STEP_120 / 3;
            let master = rig.add_stage(
                MAIN_OUTPUT,
                TestStage::new(graph, 120, start.saturating_add(NanoDuration(third))),
            );
            let slow = Arc::new(ImageProbe::default());
            let graph = image_graph(&rig.scheduler, &slow);
            let wall = rig.add_stage(
                name_key("wall"),
                TestStage::new(graph, 30, start.saturating_add(NanoDuration(2 * third))),
            );
            let mut now = start.0;
            let mut out_for = 0;
            // The hold of the slow stage's images, raised while one stays out.
            let mut slow_held = None;
            // Three cycles a step: the step, the master, the slow stage.
            for _ in 0..720 {
                now += third;
                // Each image of the slow stage stays out `steps_out` steps.
                let made = images_made(&rig, wall);
                if made > slow.done.load(Ordering::Acquire) {
                    out_for += 1;
                } else {
                    out_for = 0;
                }
                if out_for < 3 * steps_out {
                    if slow_held.is_none() {
                        slow_held = Some(Lift::holding(&slow.hold));
                    }
                } else {
                    slow_held = None;
                    // Let go: wait for it to end, whatever the load of the machine.
                    wait_for("the slow stage's image", || {
                        slow.done.load(Ordering::Acquire) >= made
                    });
                }
                settle_but_held(&mut rig, Nanos(now), wall, &slow);
            }
            drop(slow_held);
            rig.settle(Nanos(now));
            let status = rig.conductor.status();
            assert_eq!(status.holds.slot_blocked, 0, "{steps_out}: {status:?}");
            assert_eq!(status.holds.pending_blocked, 0, "{steps_out}: {status:?}");
            assert_eq!(rig.conductor.steps_skipped(master), Some(0));
            assert!(
                rig.conductor
                    .steps_skipped(wall)
                    .is_some_and(|skipped| skipped > 0)
            );
            assert!(slow.images_count() >= 4, "{steps_out}: the slow stage drew");
            assert!(probe.count_of(track) >= 240);
            // Past the warm-up, never an image of the master without a new step.
            let seen: Vec<u32> = master_images
                .images
                .locked()
                .iter()
                .skip(8)
                .map(crate::l2_common::ImageSeen::ticks)
                .collect();
            assert!(!seen.contains(&0), "{steps_out}: {seen:?}");
        }
    });
}

/// In lockstep, the master's image leaves no slot behind: a recording that must show every step
/// holds its slots with long images, and still each image of the master shows the steps of its
/// own turn, never two turns at once.
#[test]
fn in_lockstep_each_image_shows_its_own_turn() {
    within(|| {
        let settings = lockstep(2);
        let mut rig = Rig::new(2, &settings);
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.turns", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = image_graph(&rig.scheduler, &images);
        rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 60, start));
        let recorded = Arc::new(ImageProbe::default());
        let graph = image_graph(&rig.scheduler, &recorded);
        let mut recording = TestStage::new(graph, 60, start);
        recording.every_step = true;
        let recording = rig.add_stage(name_key("recording"), recording);
        // The recording's images held 12 cycles each, while the steps and images go on.
        let mut now = start.0;
        let mut out_for = 0;
        // The hold of the recording's images, raised while one stays out.
        let mut recorded_held = None;
        for _ in 0..600 {
            now += STEP_120;
            let made = images_made(&rig, recording);
            if made > recorded.done.load(Ordering::Acquire) {
                out_for += 1;
            } else {
                out_for = 0;
            }
            if out_for < 12 {
                if recorded_held.is_none() {
                    recorded_held = Some(Lift::holding(&recorded.hold));
                }
            } else {
                recorded_held = None;
                // Let go: wait for it to end, whatever the load of the machine.
                wait_for("the recording's image", || {
                    recorded.done.load(Ordering::Acquire) >= made
                });
            }
            settle_but_held(&mut rig, Nanos(now), recording, &recorded);
        }
        drop(recorded_held);
        rig.settle(Nanos(now));
        assert!(probe.count_of(track) >= 40, "the track went on");
        let seen: Vec<u32> = images
            .images
            .locked()
            .iter()
            .map(crate::l2_common::ImageSeen::ticks)
            .collect();
        assert!(seen.len() >= 20, "{} images", seen.len());
        assert!(seen.iter().all(|&ticks| ticks == 2), "{seen:?}");
        assert_eq!(rig.conductor.steps_skipped(recording), Some(0));
    });
}

/// In lockstep, a track that wakes plays only in its turn: two tracks in lockstep; B falls asleep,
/// and wakes at the cycle where A has done its turn and the image leaves. B's step waits for the
/// next turn: each image shows one step of each track, never two of B.
#[test]
fn in_lockstep_a_track_that_wakes_waits_for_its_turn() {
    within(|| {
        let settings = lockstep(1);
        let mut rig = Rig::new(2, &settings);
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let a = rig.add_track("l2.turn_a", Rate::whole(120), false, &probe, service);
        let service = idle_service(&rig.scheduler);
        let b = rig.add_track("l2.turn_b", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = image_graph(&rig.scheduler, &images);
        rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 60, start));
        let cycle = |rig: &mut Rig| {
            rig.cycle(start);
            wait_for("the lots back", || {
                rig.conductor.lots_back() >= rig.conductor.in_flight()
            });
        };
        let mut slept = 0;
        for round in 0..30 {
            // Both lots of steps out: B falls asleep, to wake at the next cycle, when A's lot
            // is back and the image leaves. The image is held until any lot of B is back, so
            // that the order of their returns is always the same.
            let asleep = round % 5 == 2
                && rig.conductor.lockstep_phase() == LockstepPhase::Steps
                && rig.conductor.in_flight() == 2;
            if !asleep {
                cycle(&mut rig);
                continue;
            }
            slept += 1;
            if let Some(track) = rig.conductor.tracks_mut().get_mut(b) {
                track.state = TrackState::Asleep {
                    since: TickIndex(0),
                    until: Some(TickIndex(0)),
                };
            }
            let held = Lift::holding(&images.hold);
            rig.cycle(start);
            wait_for("every lot back but the image", || {
                rig.conductor.lots_back() + 1 >= rig.conductor.in_flight()
            });
            drop(held);
            wait_for("the image back", || {
                rig.conductor.lots_back() >= rig.conductor.in_flight()
            });
        }
        let seen: Vec<u32> = images
            .images
            .locked()
            .iter()
            .map(crate::l2_common::ImageSeen::ticks)
            .collect();
        assert!(seen.len() >= 8, "{seen:?}");
        assert!(seen.iter().all(|&ticks| ticks <= 2), "{seen:?}");
        // Every lot back: both tracks played the same turns, B never one ahead.
        let (played_a, played_b) = (probe.steps_of(a).len(), probe.steps_of(b).len());
        assert_eq!(played_a, played_b, "{seen:?}");
        assert!(slept >= 1, "B never fell asleep: {seen:?}");
    });
}

/// What changes the tracks of `while_the_image_waits` while the image of a turn waits.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum WhileWaiting {
    /// B, asleep without a deadline since the image before, receives a version of its
    /// settings by the route of the main service: the loop wakes it as it delivers it.
    MailWakes,
    /// B, paused from the start, is resumed.
    Resumed,
    /// A third track is added.
    Added,
}

/// Plays two tracks in lockstep, A and B, until the image of a turn that follows A's lot is
/// refused; `change` happens while that image waits; the image leaves, and turns follow. The
/// next steps of A and of the track `change` acted on, and the steps that track skipped.
fn while_the_image_waits(change: WhileWaiting) -> (Option<TickIndex>, Option<TickIndex>, u64) {
    within(move || {
        let config = short_queues();
        let mut rig = Rig::with(&config, &lockstep(1), ConductorDrive::Owned);
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let a = rig.add_track("l2.waits_a", Rate::whole(120), false, &probe, service);
        let service = idle_service(&rig.scheduler);
        let paused = change == WhileWaiting::Resumed;
        let b = rig.add_track("l2.waits_b", Rate::whole(120), paused, &probe, service);
        let mut settings = TrialSettings::new();
        let _ = settings.track_born(b, "waits_b");
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = image_graph(&rig.scheduler, &images);
        rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 60, start));
        let cycle = |rig: &mut Rig| {
            let now = rig.scheduler.clock().now();
            rig.cycle(now);
        };
        let both_home =
            |rig: &Rig| !rig.conductor.in_flight_of(a) && !rig.conductor.in_flight_of(b);
        // The image of a turn out, both tracks home: B falls asleep, without a deadline.
        wait_for("an image of a turn out", || {
            cycle(&mut rig);
            rig.conductor.lockstep_phase() == LockstepPhase::Image && both_home(&rig)
        });
        if change == WhileWaiting::MailWakes
            && let Some(track) = rig.conductor.tracks_mut().get_mut(b)
        {
            let since = track.clock.next_tick();
            track.state = TrackState::Asleep { since, until: None };
        }
        // A's lot of the next turn back, not yet taken: the image that follows it is refused.
        wait_for("A's turn back", || {
            cycle(&mut rig);
            rig.conductor.lockstep_phase() == LockstepPhase::Steps
                && rig.conductor.in_flight_of(a)
                && rig.conductor.lots_back() >= rig.conductor.in_flight()
        });
        let refused_before = rig.conductor.status().run_refused[2];
        let release = Arc::new(core::sync::atomic::AtomicBool::new(false));
        let lift = Lift::releasing(&release);
        jam(&rig, &release, &config, &[Band::Urgent]);
        cycle(&mut rig);
        assert_eq!(rig.conductor.lockstep_phase(), LockstepPhase::Image);
        assert!(
            rig.conductor.status().run_refused[2] > refused_before,
            "the image was refused"
        );
        let watched = match change {
            WhileWaiting::MailWakes => {
                let mut version = settings.written("trial.track.weight", 1);
                let Some(delta) = version.take_delta(PublishTarget::Track(b)) else {
                    panic!("a buffer for B");
                };
                settings.give_back_version(version);
                let at = rig
                    .conductor
                    .tracks()
                    .get(b)
                    .map_or(TickIndex(0), |sim| sim.clock.next_tick());
                let Some(load) = rig.conductor.main_service_load() else {
                    panic!("the load of the main service at home");
                };
                assert!(
                    load.route
                        .push(PublishTarget::Track(b), delta, at)
                        .is_none()
                );
                // The route delivers it while the image waits, and wakes it.
                cycle(&mut rig);
                assert_eq!(
                    rig.conductor.tracks().get(b).map(|sim| sim.state),
                    Some(TrackState::Awake)
                );
                b
            }
            WhileWaiting::Resumed => {
                let now = rig.scheduler.clock().now();
                rig.sim_mut(b).resume(now);
                b
            }
            WhileWaiting::Added => {
                let service = idle_service(&rig.scheduler);
                rig.add_track("l2.waits_c", Rate::whole(120), false, &probe, service)
            }
        };
        drop(lift);
        let shown = images.images_count();
        wait_for("turns after the refusal", || {
            cycle(&mut rig);
            images.images_count() >= shown + 4
                && rig.conductor.lockstep_phase() == LockstepPhase::Image
                && !rig.conductor.in_flight_of(watched)
                && both_home(&rig)
        });
        let next = |id| {
            rig.conductor
                .tracks()
                .get(id)
                .map(|track| track.clock.next_tick())
        };
        let skipped = rig.conductor.steps_slept(watched).unwrap_or(0);
        (next(a), next(watched), skipped)
    })
}

/// In lockstep, a track the loop wakes while the image of a turn waits, refused, plays none of
/// that turn: asleep through its steps, it skips them when the image leaves, as an asleep track
/// does, and stays at the turn of the other track. Woken by a version of its settings, which
/// the route delivers.
#[test]
fn in_lockstep_a_track_woken_while_the_image_waits_keeps_the_turn() {
    let (a, b, _) = while_the_image_waits(WhileWaiting::MailWakes);
    assert_eq!(b, a, "B a turn behind A");
}

/// In lockstep, a track resumed or added while the image of a turn waits never slept: it skips
/// nothing when the image leaves, and plays its next turn whole.
#[test]
fn in_lockstep_a_track_resumed_or_added_while_the_image_waits_skips_nothing() {
    for change in [WhileWaiting::Resumed, WhileWaiting::Added] {
        let (_, _, skipped) = while_the_image_waits(change);
        assert_eq!(skipped, 0, "{change:?}");
    }
}

/// Puts a version of the settings of `track` in its mailbox at home, made by `settings`.
fn mail_to(rig: &mut Rig, settings: &mut TrialSettings, track: TrackId, value: u64) {
    let mut version = settings.written("trial.track.weight", value);
    let Some(delta) = version.take_delta(PublishTarget::Track(track)) else {
        panic!("a buffer for the track");
    };
    settings.give_back_version(version);
    let at = rig
        .conductor
        .tracks()
        .get(track)
        .map_or(TickIndex(0), |sim| sim.clock.next_tick());
    assert!(rig.home_lot(track).mailbox.push(delta, at).is_ok());
}

/// Cycles `rig` until the image of a turn that follows A's lot is refused, and asserts it: A's
/// lot back, not yet taken, every worker held until `release` rises. What raises it.
fn refuse_the_next_image<'a>(
    rig: &mut Rig,
    a: TrackId,
    config: &t3dd_tasks::SchedulerConfig,
    release: &'a Arc<core::sync::atomic::AtomicBool>,
) -> Lift<'a> {
    let cycle = |rig: &mut Rig| {
        let now = rig.scheduler.clock().now();
        rig.cycle(now);
    };
    wait_for("A's turn back", || {
        cycle(rig);
        rig.conductor.lockstep_phase() == LockstepPhase::Steps
            && rig.conductor.in_flight_of(a)
            && rig.conductor.lots_back() >= rig.conductor.in_flight()
    });
    let refused_before = rig.conductor.status().run_refused[2];
    let lift = Lift::releasing(release);
    jam(rig, release, config, &[Band::Urgent]);
    cycle(rig);
    assert_eq!(rig.conductor.lockstep_phase(), LockstepPhase::Image);
    assert!(
        rig.conductor.status().run_refused[2] > refused_before,
        "the image was refused"
    );
    lift
}

/// In lockstep, the main track asleep as the image of a turn began to wait, woken while it
/// waits, then held back for its service as it leaves, is not skipped: its turn is done. Paused,
/// then resumed while the image of a later turn waits, it skips nothing when that image leaves:
/// it was not asleep as that image began to wait, and nothing of the first image is left on it.
#[test]
fn in_lockstep_the_main_track_held_then_paused_and_resumed_skips_nothing() {
    within(|| {
        let config = short_queues();
        let mut rig = Rig::with(&config, &lockstep(1), ConductorDrive::Owned);
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let a = rig.add_track("l2.held_a", Rate::whole(120), false, &probe, service);
        let service = idle_service(&rig.scheduler);
        let b = rig.add_track("l2.held_b", Rate::whole(120), false, &probe, service);
        assert!(rig.conductor.set_main_track(b).is_ok());
        let mut settings = TrialSettings::new();
        let _ = settings.track_born(a, "held_a");
        let _ = settings.track_born(b, "held_b");
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = image_graph(&rig.scheduler, &images);
        rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 60, start));
        let cycle = |rig: &mut Rig| {
            let now = rig.scheduler.clock().now();
            rig.cycle(now);
        };
        let both_home =
            |rig: &Rig| !rig.conductor.in_flight_of(a) && !rig.conductor.in_flight_of(b);
        wait_for("an image of a turn out", || {
            cycle(&mut rig);
            rig.conductor.lockstep_phase() == LockstepPhase::Image && both_home(&rig)
        });
        // B falls asleep, without a deadline: asleep as the image of the next turn waits.
        if let Some(track) = rig.conductor.tracks_mut().get_mut(b) {
            let since = track.clock.next_tick();
            track.state = TrackState::Asleep { since, until: None };
        }
        let release = Arc::new(core::sync::atomic::AtomicBool::new(false));
        let lift = refuse_the_next_image(&mut rig, a, &config, &release);
        // Its mail wakes it while the image waits. A's mailbox full, a version for A waits on
        // the route until A plays its next turn, and B asks for its service: B is held back
        // until then.
        mail_to(&mut rig, &mut settings, b, 1);
        cycle(&mut rig);
        assert_eq!(
            rig.conductor.tracks().get(b).map(|sim| sim.state),
            Some(TrackState::Awake)
        );
        let mut value = 2;
        while !rig.home_lot(a).mailbox.is_full() {
            mail_to(&mut rig, &mut settings, a, value);
            value += 1;
        }
        let mut version = settings.written("trial.track.weight", value);
        let Some(delta) = version.take_delta(PublishTarget::Track(a)) else {
            panic!("a buffer for A");
        };
        settings.give_back_version(version);
        let at = rig
            .conductor
            .tracks()
            .get(a)
            .map_or(TickIndex(0), |sim| sim.clock.next_tick());
        let Some(load) = rig.conductor.main_service_load() else {
            panic!("the load of the main service at home");
        };
        assert!(
            load.route
                .push(PublishTarget::Track(a), delta, at)
                .is_none()
        );
        rig.ask_service(b);
        // The image leaves, B held back: its turn is done, it is not skipped.
        let slept = rig.conductor.steps_slept(b).unwrap_or(0);
        let shown = images.images_count();
        drop(lift);
        wait_for("the image out", || {
            cycle(&mut rig);
            images.images_count() > shown
        });
        assert_eq!(rig.conductor.steps_slept(b).unwrap_or(0), slept);
        // B paused, then resumed while the image of a later turn waits: that image skips
        // nothing of it.
        let now = rig.scheduler.clock().now();
        let _ = rig.sim_mut(b).pause(now);
        let release = Arc::new(core::sync::atomic::AtomicBool::new(false));
        let lift = refuse_the_next_image(&mut rig, a, &config, &release);
        let now = rig.scheduler.clock().now();
        rig.sim_mut(b).resume(now);
        let slept = rig.conductor.steps_slept(b).unwrap_or(0);
        let shown = images.images_count();
        drop(lift);
        wait_for("the image out", || {
            cycle(&mut rig);
            images.images_count() > shown
        });
        assert_eq!(rig.conductor.steps_slept(b).unwrap_or(0), slept);
    });
}

/// In lockstep, a track in pause paces nothing. While another track in lockstep plays, the images
/// follow its turns. Once none plays, the phase master follows its own cadence: an image only with
/// something new to show, and its next image bounds the sleep of the conductor. A track woken
/// while such an image is out plays its next turn, shown once by the image after it: no image lost,
/// none twice.
#[test]
fn a_paused_lockstep_track_does_not_pace_its_master() {
    within(|| {
        let settings = lockstep(1);
        let mut rig = Rig::new(2, &settings);
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let a = rig.add_track("l2.paced_a", Rate::whole(120), false, &probe, service);
        let service = idle_service(&rig.scheduler);
        let b = rig.add_track("l2.paced_b", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = image_graph(&rig.scheduler, &images);
        rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 60, start));
        let Ok(period) = u64::try_from(Rate::whole(60).instant_ns(1)) else {
            panic!("a period of 1/60 s out of range");
        };
        let cycle = |rig: &mut Rig, at: Nanos| {
            let report = rig.cycle(at);
            wait_for("the lots back", || {
                rig.conductor.lots_back() >= rig.conductor.in_flight()
            });
            report
        };
        // Cycles until a lot of steps left and came back, not yet taken: the turn it played
        // has not been shown.
        let turn_played = |rig: &mut Rig, at: Nanos| loop {
            cycle(rig, at);
            if rig.conductor.lockstep_phase() == LockstepPhase::Steps
                && rig.conductor.in_flight() > 0
            {
                break;
            }
        };
        let set_paused = |rig: &mut Rig, track: TrackId, at: Nanos, paused: bool| {
            let sim = rig.sim_mut(track);
            if paused {
                sim.pause(at);
            } else {
                sim.resume(at);
            }
        };
        for _ in 0..6 {
            cycle(&mut rig, start);
        }
        // B paused: A alone paces the images, each showing its one step.
        turn_played(&mut rig, start);
        set_paused(&mut rig, b, start, true);
        let mixed = images.images_count();
        while images.images_count() < mixed + 6 {
            cycle(&mut rig, start);
        }
        // A paused too, its turn shown: nothing new, so no image, however often the conductor
        // cycles, and it sleeps until the next image of the master is due.
        let resting = images.images_count();
        set_paused(&mut rig, a, start, true);
        let mut report = cycle(&mut rig, start);
        for _ in 0..8 {
            report = cycle(&mut rig, start);
        }
        assert_eq!(images.images_count(), resting, "an image without news");
        assert_eq!(rig.conductor.in_flight(), 0);
        let due = start.saturating_add(NanoDuration(period));
        assert_eq!(report.deadline, Some(due), "{report:?}");
        // Due, still nothing new: no image, and the next one bounds the sleep.
        let report = cycle(&mut rig, due);
        assert_eq!(images.images_count(), resting, "an image without news");
        let next = due.saturating_add(NanoDuration(period));
        assert_eq!(report.deadline, Some(next), "{report:?}");
        // A plays a turn, then pauses before its image: the master's next image shows it, held
        // out while A wakes and plays its next turn.
        set_paused(&mut rig, a, due, false);
        turn_played(&mut rig, due);
        set_paused(&mut rig, a, due, true);
        {
            let _held = Lift::holding(&images.hold);
            rig.cycle(next);
            assert_eq!(rig.conductor.in_flight(), 1, "the image of the turn out");
            set_paused(&mut rig, a, next, false);
            rig.cycle(next);
            assert_eq!(rig.conductor.in_flight(), 2, "A plays its next turn");
            wait_for("the step of A back, its image held", || {
                rig.conductor.lots_back() == 1
            });
            // Its turn played, A waits for the image out: the next one leaves once it is back.
            rig.cycle(next);
            assert_eq!(rig.conductor.lockstep_phase(), LockstepPhase::Steps);
        }
        let woken = images.images_count();
        while images.images_count() < woken + 6 {
            cycle(&mut rig, next);
        }
        let seen: Vec<u32> = images
            .images
            .locked()
            .iter()
            .map(crate::l2_common::ImageSeen::ticks)
            .collect();
        // Both tracks, one step each per image, up to the image that showed B's last turn; then
        // A alone.
        assert!(
            seen.iter().take(mixed + 1).all(|&ticks| ticks == 2),
            "{seen:?}"
        );
        assert!(
            seen.iter().skip(mixed + 1).all(|&ticks| ticks == 1),
            "{seen:?}"
        );
        // Every step shown once, the last image back.
        let shown: u64 = seen.iter().map(|&ticks| u64::from(ticks)).sum();
        let played = (probe.steps_of(a).len() + probe.steps_of(b).len()) as u64;
        assert_eq!(played, shown, "{seen:?}");
    });
}

/// In lockstep, an image of the master refused by a full queue is tried again by its deadline: with
/// no lot out and no service due, nothing else would wake the conductor.
#[test]
fn in_lockstep_a_refused_image_gives_a_deadline() {
    within(|| {
        let config = short_queues();
        let settings = lockstep(1);
        let mut rig = Rig::with(&config, &settings, ConductorDrive::Owned);
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.refused_image", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = image_graph(&rig.scheduler, &images);
        rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 60, start));
        refused_image_is_tried_again(&mut rig, &config, &images, start, u64::MAX);
        assert!(probe.count_of(track) >= 1);
    });
}

/// In lockstep, the steps of the turn out then back; every worker held and every queue full,
/// the image of the turn is refused at the next step, and the cycle gives a deadline after it,
/// within `bound` nanoseconds. From that deadline on, the queues free again, the image leaves.
fn refused_image_is_tried_again(
    rig: &mut Rig,
    config: &t3dd_tasks::SchedulerConfig,
    images: &ImageProbe,
    start: Nanos,
    bound: u64,
) {
    rig.cycle(start);
    wait_for("the steps back", || {
        rig.conductor.lots_back() >= rig.conductor.in_flight()
    });
    let release = Arc::new(core::sync::atomic::AtomicBool::new(false));
    let lift = Lift::releasing(&release);
    jam(rig, &release, config, &[Band::Frame, Band::Urgent]);
    let now = start.saturating_add(NanoDuration(STEP_120));
    let report = rig.cycle(now);
    assert!(
        rig.conductor.status().run_refused[2] >= 1,
        "the image was refused"
    );
    assert_eq!(rig.conductor.in_flight(), 0, "nothing out");
    let Some(retry) = report
        .deadline
        .filter(|&deadline| deadline > now && deadline.0 - now.0 <= bound)
    else {
        panic!("no deadline within {bound} ns: {report:?}");
    };
    drop(lift);
    let mut at = retry;
    wait_for("the image again", || {
        rig.cycle(at);
        at = at.saturating_add(NanoDuration(STEP_120));
        images.images_count() >= 1
    });
}

/// The period of an image given to the scheduler falls back on the shortest step of the tracks
/// when no stage has a cadence and the main track is gone: an image of a master in lockstep,
/// refused by a full queue, still has a deadline to be tried again by.
#[test]
fn in_lockstep_a_refused_image_of_a_master_without_cadence_gives_a_deadline() {
    within(|| {
        let config = short_queues();
        let settings = lockstep(1);
        let mut rig = Rig::with(&config, &settings, ConductorDrive::Owned);
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let main = rig.add_track("l2.gone", Rate::whole(120), false, &probe, service);
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.left", Rate::whole(120), false, &probe, service);
        // The main track leaves the table: no step of a main track to fall back on.
        assert!(rig.conductor.tracks_mut().remove(main).is_some());
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = image_graph(&rig.scheduler, &images);
        let mut master = TestStage::new(graph, 60, start);
        master.rateless = true;
        rig.add_stage(MAIN_OUTPUT, master);
        // Tried again within a step of the track left.
        refused_image_is_tried_again(&mut rig, &config, &images, start, STEP_120);
        assert!(probe.count_of(track) >= 1);
    });
}

/// After a lot of service, the steps due go first; refused by a full queue, the track is done for
/// the cycle: no lot of service is tried behind them, which the same queue would refuse (DEC-080).
#[test]
fn a_refused_lot_of_steps_tries_no_service_behind_it() {
    within(|| {
        let config = short_queues();
        let mut rig = Rig::with(&config, &FrameSettings::default(), ConductorDrive::Owned);
        let probe = Arc::new(Probe::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let main = rig.add_track("l2.refused_first", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        rig.settle(start);
        // A lot of service, back: the next steps go first.
        rig.ask_service(main);
        rig.settle(start);
        assert_eq!(script.lots.locked().len(), 1);
        rig.ask_service(main);
        // Every worker held, every queue full: the lot of steps due is refused.
        let played = probe.count_of(main);
        let release = Arc::new(core::sync::atomic::AtomicBool::new(false));
        let lift = Lift::releasing(&release);
        jam(&rig, &release, &config, &[Band::Frame]);
        let now = start.saturating_add(NanoDuration(STEP_120));
        rig.cycle(now);
        let refused = rig.conductor.status().run_refused;
        assert!(refused[0] >= 1, "the lot of steps was refused: {refused:?}");
        assert_eq!(refused[1], 0, "no lot of service tried behind it");
        drop(lift);
        wait_for("the steps, then the service", || {
            rig.settle(start.saturating_add(NanoDuration(STEP_120)));
            probe.count_of(main) > played && script.lots.locked().len() >= 2
        });
    });
}

/// A service due already past never spins the conductor's own loop on a full queue (DEC-080):
/// a lot of the main track refused waits for its retry, and so does its service, which the
/// same queue would refuse. The loop wakes about once a step while the queue stays full.
#[test]
fn a_service_due_never_spins_the_loop_on_a_full_queue() {
    within(|| {
        let config = short_queues();
        let mut rig = Rig::with(&config, &FrameSettings::default(), ConductorDrive::Owned);
        let probe = Arc::new(Probe::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let main = rig.add_track("l2.due_on_full", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        rig.settle(start);
        // A lot of service, back, whose deadline is past by the time the loop runs.
        script
            .dues
            .locked()
            .push_back(Some(start.saturating_add(NanoDuration(MS))));
        rig.ask_service(main);
        rig.settle(start);
        assert_eq!(script.lots.locked().len(), 1);
        // Every worker held, every queue full, for a while: each lot is refused.
        let release = Arc::new(core::sync::atomic::AtomicBool::new(false));
        let _lift = Lift::releasing(&release);
        jam(&rig, &release, &config, &[Band::Frame]);
        wait_for("the deadline past", || {
            rig.scheduler.clock().now().0 > start.0 + MS
        });
        let before = rig.conductor.status();
        let blocked = Instant::now();
        rig.run_until(Duration::from_millis(100), || false);
        let elapsed = blocked.elapsed();
        let after = rig.conductor.status();
        let cycles = after.tally.cycles - before.tally.cycles;
        let refused = after.run_refused[0] + after.run_refused[1]
            - before.run_refused[0]
            - before.run_refused[1];
        assert!(refused >= 1, "the lots were refused: {after:?}");
        // About one cycle a step (8.3 ms) and the stop: a spinning loop makes thousands.
        let steps = u64::try_from(elapsed.as_nanos() / u128::from(STEP_120)).unwrap_or(u64::MAX);
        assert!(
            cycles <= 2 * steps + 8,
            "{cycles} cycles in {elapsed:?}: {after:?}"
        );
        assert_eq!(script.lots.locked().len(), 1, "no lot of service left");
    });
}

/// Without a stage, the period of an image given to the scheduler is the step of the main
/// track: another main track, of another step, gives its own at the next cycle.
#[test]
fn the_period_follows_a_new_main_track() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let first = rig.add_track("l2.first_main", Rate::whole(120), false, &probe, service);
        let service = idle_service(&rig.scheduler);
        let second = rig.add_track("l2.second_main", Rate::whole(30), false, &probe, service);
        let step_of = |rig: &Rig, track| {
            rig.conductor
                .tracks()
                .get(track)
                .map(|track| track.clock.step().duration_ns)
        };
        let period = |rig: &Rig| rig.conductor.target_frame_period().map(|period| period.0);
        assert_ne!(step_of(&rig, first), step_of(&rig, second));
        assert_eq!(period(&rig), step_of(&rig, first));
        if let Err(error) = rig.conductor.set_main_track(second) {
            panic!("{error}");
        }
        let start = rig.conductor.time();
        rig.settle(start);
        assert!(probe.count_of(first) >= 1, "a lot back");
        assert_eq!(period(&rig), step_of(&rig, second));
    });
}

/// A service due, refused by a full queue while the main track waits for a slot, is tried
/// again by its deadline, put off to the retry, never dropped: in lockstep, the track waiting
/// for a slot gives none, the master follows the steps, and the stage that holds the slots is
/// stopped.
#[test]
fn a_service_refused_while_its_track_waits_for_a_slot_keeps_a_deadline() {
    within(|| {
        let config = short_queues();
        let settings = lockstep(1);
        let mut rig = Rig::with(&config, &settings, ConductorDrive::Owned);
        let probe = Arc::new(Probe::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let main = rig.add_track("l2.due_no_slot", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        // A second stage that shows every step, stopped: every slot the master read ends up
        // waiting for it.
        let images = Arc::new(ImageProbe::default());
        let graph = image_graph(&rig.scheduler, &images);
        rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 60, start));
        let recorded = Arc::new(ImageProbe::default());
        let graph = image_graph(&rig.scheduler, &recorded);
        let mut recording = TestStage::new(graph, 120, start);
        recording.every_step = true;
        recording.stalled.store(true, Ordering::Release);
        rig.add_stage(name_key("recording"), recording);
        let mut now = start.0;
        while rig
            .conductor
            .ring(main)
            .is_some_and(|ring| ring.free_slots() > 0)
        {
            now += STEP_120;
            rig.settle(Nanos(now));
            assert!(now < start.0 + 64 * STEP_120, "the ring never filled");
        }
        for _ in 0..4 {
            now += STEP_120;
            rig.settle(Nanos(now));
        }
        assert_eq!(
            rig.conductor.lockstep_phase(),
            LockstepPhase::Steps,
            "the turn waits for a slot"
        );
        // A lot of service, back, whose deadline is the next instant: the steps go first after
        // it, and find no slot.
        script.dues.locked().push_back(Some(Nanos(now + 1)));
        rig.ask_service(main);
        rig.settle(Nanos(now));
        assert_eq!(script.lots.locked().len(), 1);
        let played = probe.count_of(main);
        // Every worker held, every queue full: the service due is refused.
        let release = Arc::new(core::sync::atomic::AtomicBool::new(false));
        let _lift = Lift::releasing(&release);
        jam(&rig, &release, &config, &[Band::Frame]);
        let at = Nanos(now + STEP_120);
        let report = rig.cycle(at);
        let status = rig.conductor.status();
        assert!(
            status.run_refused[1] >= 1,
            "the service refused: {status:?}"
        );
        // By the rule of the conductor itself: no slot free, to continue or to take back.
        let conductor = &rig.conductor;
        assert!(
            conductor
                .tracks()
                .get(main)
                .zip(conductor.ring(main))
                .is_some_and(|(track, ring)| !ring.can_take_for_steps(track.clock.next_tick())),
            "no slot for the steps: {status:?}"
        );
        assert_eq!(probe.count_of(main), played, "no step");
        // Tried again within a step at the latest, not sooner.
        assert!(
            report
                .deadline
                .is_some_and(|deadline| deadline > at && deadline.0 <= at.0 + STEP_120),
            "{report:?}"
        );
    });
}
