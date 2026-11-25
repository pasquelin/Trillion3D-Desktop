//! What lot L5 puts on the path of a frame allocates nothing (C-2): the facade gives
//! `ThrottleEvents` the reading of the probe at each of its service points, and the topics
//! `task.throttled` and `task.unthrottled` cost one comparison when nothing changes, one fixed
//! record when the fact changes.

use t3dd_base::{HostKind, HostProfile, NanoDuration, SessionSeed};
use t3dd_command::{
    Capabilities, CommandSettingsValues, HostFacts, Registry, RegistryBuilder, ShippedOutput,
    SourceId,
};
use t3dd_tasks::{TASK_SET, ThrottleEvents, ThrottleReading};

/// A registry with the commands `task.*`.
fn registry() -> Registry {
    let settings = CommandSettingsValues::with_rules(None, 1 << 30);
    let mut builder = RegistryBuilder::new(
        &[],
        &settings,
        HostFacts {
            kind: HostKind::Game,
            profile: HostProfile::Development,
            output: ShippedOutput::Development,
            capabilities: Capabilities::NONE,
            caller_may_wait: true,
            session_seed: SessionSeed(0x52),
            steps_per_second: 120,
            project_fingerprint: 0x7a5d,
        },
    );
    if let Err(error) = builder.add_set(&TASK_SET) {
        panic!("{error}");
    }
    match builder.freeze() {
        Ok(registry) => registry,
        Err(error) => panic!("{error}"),
    }
}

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

#[test]
fn throttle_events_allocate_nothing() {
    let registry = registry();
    let topics: Vec<_> = ["task.throttled", "task.unthrottled"]
        .iter()
        .filter_map(|name| registry.topic(name))
        .collect();
    // A subscriber: the queues of the topics are made now, before the count.
    assert!(registry.subscribe(SourceId::live(1), &topics).is_some());
    let mut events = ThrottleEvents::new(&registry);
    let (calm, bridled, absent) = (reading(Some(false)), reading(Some(true)), reading(None));
    let mut emitted = 0_u32;
    let info = allocation_counter::measure(|| {
        for round in 0..1_000_u32 {
            let now = match round % 4 {
                0 | 1 => &calm,
                2 => &bridled,
                _ => &absent,
            };
            if events.observe(&registry, now) {
                emitted += 1;
            }
        }
    });
    assert_eq!(info.count_total, 0, "allocations at the service point");
    assert!(emitted > 0, "events were emitted");
}
