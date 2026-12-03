//! C-2 for the conductor (`docs/design/frame.md` §6): its passages — a cycle with nothing to
//! do, a lot launched and taken back, a slot published and read, an image, a pause and a
//! resume, catching up and dropping time, many tracks and stages, an image a host asks for, a
//! lot refused — allocate nothing on its thread in a steady state; a witness shows the counter
//! sees an allocation.

use core::cell::Cell;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::sync::Arc;
use std::time::Instant;

use t3dd_base::{Nanos, Rate, TickIndex, TrackId};
use t3dd_frame::conductor::{ConductorDrive, FrameSettings, MAIN_OUTPUT};
use t3dd_frame::ring::{FrameRing, FrameSlot, RingOrder};
use t3dd_frame::track::TrackState;
use t3dd_tasks::Band;

use super::lots::{jam, short_queues};
use crate::l2_common::settings::key;
use crate::l2_common::{
    ImageProbe, Lift, Probe, Rig, STEP_120, ServiceScript, TestStage, idle_service, image_graph,
    images_made, locked, main_service, settle_but_held, within,
};

#[test]
fn conductor_passages_allocate_nothing() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let first = Arc::new(Probe::default());
        let second = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let a = rig.add_track("l2.alloc_a", Rate::whole(120), false, &first, service);
        let service = idle_service(&rig.scheduler);
        let b = rig.add_track("l2.alloc_b", Rate::whole(60), false, &second, service);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        let stage = rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 90, start));
        let mut now = start.0;
        let mut paused = 0_u32;
        let mut play = |rig: &mut Rig, cycles: u64| {
            for cycle in 0..cycles {
                // A hitch now and then: caught up, or dropped.
                now += match cycle % 500 {
                    0 => 300 * 1_000_000,
                    250 => 60 * 1_000_000,
                    _ => STEP_120 / 3,
                };
                match cycle % 1_000 {
                    100 => {
                        if let Some(track) = rig.conductor.tracks_mut().get_mut(b) {
                            let _ = track.pause(Nanos(now));
                            if matches!(track.state, TrackState::Paused { .. }) {
                                paused += 1;
                            }
                        }
                    }
                    200 => {
                        if let Some(track) = rig.conductor.tracks_mut().get_mut(b) {
                            track.resume(Nanos(now));
                        }
                    }
                    _ => {}
                }
                rig.settle(Nanos(now));
            }
        };
        play(&mut rig, 1_000);
        let dropped = |rig: &Rig| {
            rig.conductor
                .tracks()
                .get(a)
                .map_or(0, |track| track.clock.dropped().events)
        };
        let (dropped_before, made_before) = (dropped(&rig), images_made(&rig, stage));
        let allocations = allocation_counter::measure(|| play(&mut rig, 10_000));
        assert_eq!(
            allocations.count_total, 0,
            "the conductor's passages allocate nothing"
        );
        // Each passage took place in the window measured.
        assert!(dropped(&rig) > dropped_before, "time was dropped");
        assert!(images_made(&rig, stage) > made_before, "images were made");
        assert_eq!(paused, 11, "the track paused at each thousand cycles");
        assert!(first.steps_of(a).len() > 1_000);
        assert!(!second.steps_of(b).is_empty());
        assert_eq!(rig.conductor.port_lost(), 0);
    });
}

/// The counter counts what this thread allocates: a box made in its window is seen, so that a
/// window that counts nothing proves nothing was allocated.
#[test]
fn the_counter_sees_an_allocation() {
    let witness = allocation_counter::measure(|| {
        let boxed = std::hint::black_box(Box::new(STEP_120));
        drop(boxed);
    });
    assert!(witness.count_total >= 1, "a box made is counted");
}

/// C-2 for a table of five tracks at five cadences and three stages, one track waiting on
/// another's lot at each of its steps: the passes over the tracks and the stages, the counts
/// kept beside them, and what wakes the loop (`wakes_awaited`) allocate nothing.
#[test]
fn many_tracks_and_stages_allocate_nothing() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let mut tracks = Vec::new();
        for (name, hz) in [
            ("l2.many_30", 30),
            ("l2.many_60", 60),
            ("l2.many_90", 90),
            ("l2.many_120", 120),
            ("l2.many_240", 240),
        ] {
            let probe = Arc::new(Probe::default());
            let service = idle_service(&rig.scheduler);
            let track = rig.add_track(name, Rate::whole(hz), false, &probe, service);
            tracks.push((track, probe));
        }
        let (Some(&(waiting, _)), Some(&(waited, _))) = (tracks.first(), tracks.get(3)) else {
            panic!("the tracks");
        };
        let _holding = rig.hold_at_home(waiting, waited);
        let start = rig.conductor.time();
        let mut stages = Vec::new();
        for (name, hz) in [(MAIN_OUTPUT, 120), (key("wall"), 60), (key("side"), 30)] {
            let images = Arc::new(ImageProbe::default());
            let graph = rig.install(image_graph(&rig.scheduler, &images));
            stages.push(rig.add_stage(name, TestStage::new(graph, hz, start)));
        }
        let mut now = start.0;
        let mut play = |rig: &mut Rig, cycles: u64| {
            for _ in 0..cycles {
                now += STEP_120 / 3;
                // One cycle, then what would wake the loop with the lots of that cycle in flight.
                let _ = rig.cycle(Nanos(now));
                std::hint::black_box(rig.conductor.wakes_awaited(Some(Nanos(now + STEP_120))));
                rig.settle(Nanos(now));
            }
        };
        play(&mut rig, 1_000);
        let steps = |tracks: &[(TrackId, Arc<Probe>)]| -> Vec<usize> {
            tracks
                .iter()
                .map(|(track, probe)| probe.count_of(*track))
                .collect()
        };
        let made = |rig: &Rig| -> Vec<u64> {
            stages
                .iter()
                .map(|&stage| images_made(rig, stage))
                .collect()
        };
        let (steps_before, made_before) = (steps(&tracks), made(&rig));
        let allocations = allocation_counter::measure(|| play(&mut rig, 5_000));
        assert_eq!(
            allocations.count_total, 0,
            "the passes over many tracks and stages allocate nothing"
        );
        // Each track but the one held played, and each stage drew, in the window measured.
        for (rank, (before, after)) in steps_before.iter().zip(steps(&tracks)).enumerate() {
            assert!(rank == 0 || after > *before, "the track {rank} played");
        }
        for (before, after) in made_before.iter().zip(made(&rig)) {
            assert!(after > *before, "the stage drew");
        }
    });
}

/// C-2 for a conductor a host drives (§3.17 point 9): an image asked for at each call, the
/// deadline it computes only for a board, allocate nothing.
#[test]
fn host_driven_images_allocate_nothing() {
    within(|| {
        let mut rig = Rig::with(
            &crate::l2_common::config(2, None),
            &FrameSettings::default(),
            ConductorDrive::Host,
        );
        let probe = Arc::new(Probe::default());
        let images = Arc::new(ImageProbe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.alloc_host", Rate::whole(120), false, &probe, service);
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 60, Nanos(0)));
        let mut image = 0_u64;
        let mut play = |rig: &mut Rig, count: u64| {
            for _ in 0..count {
                // An image of 60 per second, at the host's time.
                let host_time = Nanos(1_000_000_000 + image * 16_666_667);
                image += 1;
                if let Err(error) =
                    rig.conductor
                        .run_one_image(&rig.scheduler, &mut rig.services, host_time, None)
                {
                    panic!("{error}");
                }
                let started = Instant::now();
                while rig.conductor.lots_back() < rig.conductor.in_flight() {
                    std::thread::yield_now();
                    assert!(started.elapsed() < Duration::from_secs(10), "the lots back");
                }
            }
        };
        play(&mut rig, 200);
        let (steps_before, images_before) = (probe.count_of(track), images.images_count());
        let allocations = allocation_counter::measure(|| play(&mut rig, 2_000));
        assert_eq!(
            allocations.count_total, 0,
            "the images a host asks for allocate nothing"
        );
        assert!(probe.count_of(track) > steps_before, "steps were played");
        assert!(images.images_count() > images_before, "images were made");
    });
}

/// C-2 for a lot refused by a full queue: the input that comes back home, the retry looked at
/// at each cycle, and the deadline it gives allocate nothing.
#[test]
fn a_refused_lot_allocates_nothing() {
    within(|| {
        let config = short_queues();
        let mut rig = Rig::with(&config, &FrameSettings::default(), ConductorDrive::Owned);
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.alloc_refused", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        rig.settle(start);
        let release = Arc::new(AtomicBool::new(false));
        let _lift = Lift::new(&release, true);
        jam(&rig, &release, &config, &[Band::Frame]);
        let refused = |rig: &Rig| {
            rig.conductor
                .track_lots(track)
                .map_or(0, |(_, refused)| refused[0])
        };
        let mut now = start.0 + STEP_120;
        let _ = rig.cycle(Nanos(now));
        let before = refused(&rig);
        assert!(before >= 1, "the lot was refused");
        let allocations = allocation_counter::measure(|| {
            for _ in 0..200 {
                now += STEP_120 / 2;
                let _ = rig.cycle(Nanos(now));
            }
        });
        assert_eq!(
            allocations.count_total, 0,
            "a lot refused and retried allocates nothing"
        );
        assert!(refused(&rig) > before, "the lot was retried, and refused");
        assert!(!rig.conductor.in_flight_of(track), "its input is home");
    });
}

/// C-2 for the passages of two stages (`frame.md` amendment 9, points 28 to 31): a slot read
/// by the master passes on to the second stage, a lot that finds nothing takes back a slot of
/// the second stage, which skips its steps, and an image of the second stage takes only its
/// newest slot, its older ones free at once (point 31), or leaves it when the track would have
/// nothing: none allocates on the conductor's thread.
#[test]
fn two_stages_that_skip_allocate_nothing() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.alloc_skip", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let master_images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &master_images));
        let master = rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
        let wall_images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &wall_images));
        let wall = rig.add_stage(key("wall"), TestStage::new(graph, 30, start));
        let mut now = start.0;
        // The images of the second stage held now and then: its slots wait, and are taken back.
        // A phase holds for 30 steps once an image of the second stage is out (it is held when
        // it runs), then lets it go for 10: the same passages whatever the load of the machine.
        let mut play = |rig: &mut Rig, phases: u32| {
            for _ in 0..phases {
                wall_images.hold.store(true, Ordering::Release);
                let mut held = 0;
                let mut cycles = 0_u32;
                while held < 30 {
                    now += STEP_120;
                    settle_but_held(rig, Nanos(now), wall, &wall_images);
                    let made = images_made(rig, wall);
                    if made > wall_images.done.load(Ordering::Acquire) {
                        held += 1;
                    }
                    cycles += 1;
                    if cycles >= 10_000 {
                        // Let go before failing: a worker held would never stop.
                        wall_images.hold.store(false, Ordering::Release);
                        panic!("the second stage never drew");
                    }
                }
                wall_images.hold.store(false, Ordering::Release);
                for _ in 0..10 {
                    now += STEP_120;
                    settle_but_held(rig, Nanos(now), wall, &wall_images);
                }
            }
            now += STEP_120;
            rig.settle(Nanos(now));
        };
        play(&mut rig, 10);
        let skipped = |rig: &Rig| rig.conductor.steps_skipped(wall).unwrap_or(0);
        let (skipped_before, wall_before) = (skipped(&rig), wall_images.images_count());
        let allocations = allocation_counter::measure(|| play(&mut rig, 100));
        assert_eq!(
            allocations.count_total, 0,
            "the passages of two stages allocate nothing"
        );
        // Each passage took place in the window measured.
        assert!(skipped(&rig) > skipped_before, "steps were skipped");
        assert!(
            wall_images.images_count() > wall_before,
            "the second stage drew"
        );
        assert_eq!(rig.conductor.steps_skipped(master), Some(0));
        assert_eq!(rig.conductor.status().slot_blocked, 0);
        assert!(probe.count_of(track) > 4_000, "{}", probe.count_of(track));
    });
}

/// C-2 when a stage is added while a lot and an image are out (`frame.md` amendment 9, point
/// 29): the rings and the lists of slots are reserved at the adding, off the frame; the lot
/// and the image that come back, and the cycles after them, allocate nothing.
#[test]
fn a_stage_added_while_slots_are_out_allocates_nothing_at_their_return() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let service = idle_service(&rig.scheduler);
        let track = rig.add_track("l2.alloc_added", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        let master = rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
        let mut now = start.0;
        for _ in 0..50 {
            now += STEP_120;
            rig.settle(Nanos(now));
        }
        // A lot and an image held out.
        probe.hold.store(true, Ordering::Release);
        images.hold.store(true, Ordering::Release);
        now += STEP_120;
        let started = Instant::now();
        rig.cycle(Nanos(now));
        while rig.conductor.in_flight() < 2 {
            assert!(started.elapsed() < Duration::from_secs(10), "nothing out");
            std::thread::yield_now();
            rig.cycle(Nanos(now));
        }
        assert!(rig.conductor.in_flight_of(track));
        let slots = rig.conductor.pipeline_slots(track).map(|(_, slots)| slots);
        // A second stage while they are out: one slot more in the ring.
        let wall_images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &wall_images));
        rig.add_stage(key("wall"), TestStage::new(graph, 60, start));
        let grown = rig.conductor.pipeline_slots(track).map(|(_, slots)| slots);
        assert_eq!(grown, slots.map(|slots| slots + 1));
        let mut paused = false;
        let allocations = allocation_counter::measure(|| {
            probe.hold.store(false, Ordering::Release);
            images.hold.store(false, Ordering::Release);
            rig.settle(Nanos(now));
            // Paused, the track publishes nothing: both stages read everything, and every slot
            // of the grown ring comes home, free.
            if let Some(track) = rig.conductor.tracks_mut().get_mut(track) {
                let _ = track.pause(Nanos(now));
                paused = matches!(track.state, TrackState::Paused { .. });
            }
            for _ in 0..12 {
                now += STEP_120;
                rig.settle(Nanos(now));
            }
        });
        assert!(paused);
        assert_eq!(
            allocations.count_total, 0,
            "the lot and the image back allocate nothing"
        );
        let free = rig.conductor.ring(track).map(FrameRing::free_slots);
        assert_eq!(free, grown, "every slot came home");
        assert!(images_made(&rig, master) > 50);
        assert!(wall_images.images_count() > 0);
    });
}

/// C-2 for the ring itself: every passage of a slot (taken, continued, published, read on to
/// a second stage, given back unread, taken back from a stage that may skip, freed by an image
/// of that stage which takes only its newest, point 31) allocates nothing.
#[test]
fn ring_passages_allocate_nothing() {
    let mut ring = match FrameRing::new(TrackId::from_raw(0), 4, 16, RingOrder::new(2, 1)) {
        Ok(ring) => ring,
        Err(error) => panic!("a ring of 4 slots: {error}"),
    };
    let mut taken: Vec<FrameSlot> = Vec::with_capacity(8);
    // The steps of the slots taken back by the lots, and of those freed by the second stage.
    let skipped = Cell::new(0_u32);
    let freed = Cell::new(0_u32);
    let round = |ring: &mut FrameRing, taken: &mut Vec<FrameSlot>, first: u64| {
        // Two lots, the second continuing the first while no image took it.
        for at in [first, first + 1] {
            let slot = ring.take_for_steps(TickIndex(at)).or_else(|| {
                ring.take_back_for_steps(TickIndex(at))
                    .map(|(slot, _, ticks)| {
                        skipped.set(skipped.get() + ticks);
                        slot
                    })
            });
            let Some(mut slot) = slot else {
                panic!("a slot for steps");
            };
            assert!(
                slot.close_tick(t3dd_frame::clock::SimClock::default())
                    .is_ok()
            );
            ring.publish(slot);
        }
        // The master takes them, now and then gives them back unread once, then reads them.
        for _ in 0..2 {
            ring.take_for_image(0, |slot| {
                taken.push(slot);
                Ok(())
            });
            if first.is_multiple_of(3) {
                for slot in taken.drain(..).rev() {
                    ring.give_back_unread(slot, 0);
                }
            }
        }
        for slot in taken.drain(..) {
            ring.read_by(slot, 0);
        }
        // The second stage reads only now and then: it takes its newest slot, and frees the
        // older ones (amendment 9, point 31).
        if first.is_multiple_of(8) {
            let older = ring.take_for_image(1, |slot| {
                taken.push(slot);
                Ok(())
            });
            freed.set(freed.get() + older);
            for slot in taken.drain(..) {
                ring.read_by(slot, 1);
            }
        }
    };
    for at in 0..64 {
        round(&mut ring, &mut taken, at * 2);
    }
    let (skipped_before, freed_before) = (skipped.get(), freed.get());
    let allocations = allocation_counter::measure(|| {
        for at in 64..4_096 {
            round(&mut ring, &mut taken, at * 2);
        }
    });
    assert_eq!(allocations.count_total, 0, "the ring allocates nothing");
    // Each passage took place in the window measured.
    assert!(skipped.get() > skipped_before, "slots were taken back");
    assert!(
        freed.get() > freed_before,
        "slots were freed by the second stage"
    );
}

/// C-2 when a stage is added while the main track's lot of service is out (`frame.md`
/// amendment 9, point 30): the lists of the main service state are reserved at the adding,
/// and the lot that comes back takes them in exchange for its own: nothing is allocated at its
/// return.
#[test]
fn a_service_lot_back_after_an_adding_allocates_nothing() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let main = rig.add_track("l2.alloc_service", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
        let mut now = start.0;
        for _ in 0..20 {
            now += STEP_120;
            rig.settle(Nanos(now));
        }
        // The lot of service held out.
        script.hold.store(true, Ordering::Release);
        rig.ask_service(main);
        let lots = |rig: &Rig| {
            rig.conductor
                .track_lots(main)
                .map_or(0, |(lots, _)| lots[1])
        };
        let before = lots(&rig);
        let started = Instant::now();
        while lots(&rig) == before || !rig.conductor.in_flight_of(main) {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "no lot of service"
            );
            std::thread::yield_now();
            now += STEP_120;
            rig.cycle(Nanos(now));
        }
        assert!(
            rig.conductor.main_service_load().is_none(),
            "the state is out"
        );
        // A stage while it is out: one owner more.
        let graph = rig.install(image_graph(
            &rig.scheduler,
            &Arc::new(ImageProbe::default()),
        ));
        rig.add_stage(key("wall"), TestStage::new(graph, 60, start));
        // The lot asked does nothing, which the conductor says once in the journal: the ring of
        // this thread in the journal is made before, as at the first write of any thread.
        t3dd_journal::journal!(
            info,
            "frame",
            "the journal of the conductor of the test opens"
        );
        let allocations = allocation_counter::measure(|| {
            script.hold.store(false, Ordering::Release);
            rig.settle(Nanos(now));
        });
        assert_eq!(
            allocations.count_total, 0,
            "the lot of service back allocates nothing"
        );
        assert!(
            rig.conductor.main_service_load().is_some(),
            "the state is home"
        );
    });
}

/// C-2 when stages are added while the lot of service is out with lists of returns
/// (`frame.md` amendment 9, points 30 and 32): the spare lists of returns are reserved at the
/// adding, past their first room, and the lists the lot brings back find their place without
/// growing anything.
#[test]
fn a_service_lot_back_with_its_lists_allocates_nothing() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let main = rig.add_track("l2.alloc_lists", Rate::whole(120), false, &probe, service);
        let start = rig.conductor.time();
        // Three stages that take the settings of the outputs: each fills its list of returns.
        for name in ["main", "wall_a", "wall_b"] {
            let graph = rig.install(image_graph(
                &rig.scheduler,
                &Arc::new(ImageProbe::default()),
            ));
            let output = rig.add_stage(key(name), TestStage::new(graph, 120, start));
            let copies = locked(&script.settings).output_born(name);
            if let Some(input) = rig.conductor.image_input(output) {
                input.copies = copies;
            }
        }
        let mut now = start.0;
        script.write("trial.output.rate", 50);
        rig.ask_service(main);
        for _ in 0..6 {
            now += STEP_120;
            rig.settle(Nanos(now));
        }
        // The lot of service held out, with the three lists of returns.
        script.hold.store(true, Ordering::Release);
        rig.ask_service(main);
        let lots = |rig: &Rig| {
            rig.conductor
                .track_lots(main)
                .map_or(0, |(lots, _)| lots[1])
        };
        let before = lots(&rig);
        let started = Instant::now();
        while lots(&rig) == before || !rig.conductor.in_flight_of(main) {
            assert!(
                started.elapsed() < Duration::from_secs(10),
                "no lot of service"
            );
            std::thread::yield_now();
            now += STEP_120;
            rig.cycle(Nanos(now));
        }
        // Stages while it is out, past the first room of the spare lists.
        for name in ["late_a", "late_b", "late_c", "late_d"] {
            let graph = rig.install(image_graph(
                &rig.scheduler,
                &Arc::new(ImageProbe::default()),
            ));
            rig.add_stage(key(name), TestStage::new(graph, 60, start));
        }
        let given_back = script.given_back.load(Ordering::Acquire);
        let allocations = allocation_counter::measure(|| {
            script.hold.store(false, Ordering::Release);
            rig.settle(Nanos(now));
        });
        assert_eq!(
            allocations.count_total, 0,
            "the lot of service back with its lists allocates nothing"
        );
        assert!(
            script.given_back.load(Ordering::Acquire) >= given_back + 3,
            "the three lists went out with the lot"
        );
    });
}

/// The master's list of returns, gathered when its image comes back and poured into the next
/// lot of service (`frame.md` amendment 9, point 32), allocates nothing: at each round a lot of
/// service puts a version in the master's mailbox, the master's image applies it and comes
/// back with its list, gathered at once (the master's own list is then empty), and the next
/// lot of service gives the buffer back.
#[test]
fn the_gathered_returns_of_the_master_allocate_nothing() {
    within(|| {
        const ROUNDS: u64 = 8;
        const MEASURED: u64 = 6;
        let mut rig = Rig::new(2, &FrameSettings::default());
        let probe = Arc::new(Probe::default());
        let script = Arc::new(ServiceScript::new(rig.scheduler.clock()));
        let service = main_service(&rig.scheduler, &script);
        let main = rig.add_track(
            "l2.alloc_gathered",
            Rate::whole(120),
            false,
            &probe,
            service,
        );
        let start = rig.conductor.time();
        let images = Arc::new(ImageProbe::default());
        let graph = rig.install(image_graph(&rig.scheduler, &images));
        let stage = rig.add_stage(MAIN_OUTPUT, TestStage::new(graph, 120, start));
        let copies = locked(&script.settings).output_born("main");
        if let Some(input) = rig.conductor.image_input(stage) {
            input.copies = copies;
        }
        for value in 0..ROUNDS {
            script.write("trial.output.rate", 50 + value);
        }
        let now = Cell::new(start.0);
        let gathered = Cell::new(0_u64);
        let round = |rig: &mut Rig| {
            // A lot of service: the version reaches the master's mailbox, and the list gathered
            // at the round before goes back. The master's image applies it, and comes back with
            // its list: gathered at once.
            let applied = images.applied_count();
            rig.ask_service(main);
            for _ in 0..8 {
                now.set(now.get() + STEP_120);
                rig.settle(Nanos(now.get()));
                if images.applied_count() > applied {
                    break;
                }
            }
            if images.applied_count() > applied
                && rig
                    .conductor
                    .image_input(stage)
                    .is_some_and(|input| input.returns.is_empty())
            {
                gathered.set(gathered.get() + 1);
            }
        };
        for _ in 0..ROUNDS - MEASURED {
            round(&mut rig);
        }
        let (given_back, before) = (script.given_back.load(Ordering::Acquire), gathered.get());
        let allocations = allocation_counter::measure(|| {
            for _ in 0..MEASURED {
                round(&mut rig);
            }
        });
        assert_eq!(
            allocations.count_total, 0,
            "the gathered returns of the master allocate nothing"
        );
        assert_eq!(gathered.get() - before, MEASURED, "gathered at each image");
        assert!(
            script.given_back.load(Ordering::Acquire) >= given_back + MEASURED,
            "the gathered lists went back"
        );
    });
}
