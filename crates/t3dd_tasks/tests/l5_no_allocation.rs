//! What lot L5 puts on the path of a frame allocates nothing (C-2): the facade gives
//! `ThrottleEvents` the reading of the probe at each of its service points, and the topics
//! `task.throttled` and `task.unthrottled` cost one comparison when nothing changes, one fixed
//! record when the fact changes; the pump of the topics of the state reads its counters and
//! tells a change in fixed words.

mod l5_common;

use t3dd_base::NanoDuration;
use t3dd_command::{Registry, SourceId, TopicId};
use t3dd_tasks::{Count, TaskEvents, ThrottleEvents, ThrottleReading};

use l5_common::{one_level, quiet, registry, start, within};

/// A reading of the probe that says `throttled`.
fn reading(throttled: Option<bool>) -> ThrottleReading {
    ThrottleReading {
        throttled,
        last_ratio: Some(1.0),
        age: Some(NanoDuration(1)),
        blocked: None,
        main_thread_says: Some(false),
        slowdown_factor: Some(1.25),
        level_ratio: Some(1.0),
        main_thread_rereads: 1,
    }
}

/// The topics `names` of `registry`, every one of them declared.
fn topics(registry: &Registry, names: &[&str]) -> Vec<TopicId> {
    let found: Vec<_> = names
        .iter()
        .filter_map(|name| registry.topic(name))
        .collect();
    assert_eq!(found.len(), names.len(), "every topic is declared");
    found
}

#[test]
fn throttle_events_allocate_nothing() {
    within(|| {
        let registry = registry(None);
        let topics = topics(&registry, &["task.throttled", "task.unthrottled"]);
        // A subscriber: the queues of the topics are made now, before the count.
        assert!(registry.subscribe(SourceId::live(1), &topics).is_some());
        let mut events = ThrottleEvents::new(&registry);
        let (calm, bridled, absent) = (reading(Some(false)), reading(Some(true)), reading(None));
        let mut emitted = 0_u32;
        let info = allocation_counter::measure(|| {
            // Calm, bridled, calm again, absent: both topics are told, and an absent fact
            // between two values tells nothing.
            for round in 0..1_000_u32 {
                let now = match round % 4 {
                    0 | 2 => &calm,
                    1 => &bridled,
                    _ => &absent,
                };
                if events.observe(&registry, now) {
                    emitted += 1;
                }
            }
        });
        assert_eq!(info.count_total, 0, "allocations at the service point");
        assert_eq!(emitted, 500, "bridled then calm, at each turn");
    });
}

#[test]
fn state_topics_pump_allocates_nothing() {
    within(|| {
        let mut config = quiet();
        let scheduler = start(&config, &one_level(4));
        let registry = registry(None);
        let topics = topics(
            &registry,
            &[
                "task.workers.changed",
                "task.overflowed",
                "task.system_suspended",
            ],
        );
        assert!(registry.subscribe(SourceId::live(2), &topics).is_some());
        let mut events = TaskEvents::new(&registry, &scheduler);
        // A change made before the count: the pump tells it inside the count.
        config.frame_workers = Count::Set(1);
        if let Err(error) = scheduler.apply(&config, &one_level(4)) {
            panic!("{error}");
        }
        let mut emitted = 0_u32;
        let info = allocation_counter::measure(|| {
            for _ in 0..1_000 {
                emitted += events.observe(&registry, &scheduler);
            }
        });
        assert_eq!(info.count_total, 0, "allocations of the pump");
        assert_eq!(emitted, 1, "the change told once");
    });
}
