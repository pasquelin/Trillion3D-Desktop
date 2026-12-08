//! On the Apple systems, a change of level the system's signal posts reaches the pressure the
//! engine reads (`core.md` amendment 47): in a binary of its own, so that the levels posted here
//! reach no other test.

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
#[test]
fn a_level_the_signal_posts_reaches_the_engine() -> Result<(), Box<dyn std::error::Error>> {
    use t3dd_alloc::{MemoryPressure, PressureWatcher, pressure};
    use t3dd_apple_pressure_signal::{SystemPressure, deliver_for_test};

    let facts =
        t3dd_alloc::read_machine_memory_facts(t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES);
    let values = t3dd_alloc::test_support::desktop_values(facts.page_bytes, facts.allowed_bytes);
    let mut watcher = PressureWatcher::new(&values, facts.total_bytes, facts.allowed_bytes)?;
    // From a normal level, whatever the machine's own level now.
    deliver_for_test(SystemPressure::Normal);
    std::hint::black_box(watcher.poll(false));
    for (posted, expected) in [
        (SystemPressure::Critical, MemoryPressure::Critical),
        (SystemPressure::Warning, MemoryPressure::Warning),
        (SystemPressure::Normal, MemoryPressure::Normal),
    ] {
        deliver_for_test(posted);
        let poll = watcher.poll(false);
        assert_eq!(poll.reading.level, expected);
        assert_eq!(poll.in_force, expected);
        assert_eq!(pressure(), expected);
        assert!(poll.changed);
    }
    Ok(())
}
