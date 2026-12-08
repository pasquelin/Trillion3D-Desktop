//! On the Apple systems, the level the system's signal holds reaches the pressure the engine
//! reads, and a level under pressure whose event back never comes is read again from the key
//! (`core.md` amendment 47): in a binary of its own, so that the levels posted here reach no
//! other test. The source is not active in the tests: only this test posts.

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
#[test]
fn a_level_without_its_event_back_is_read_again_from_the_key()
-> Result<(), Box<dyn std::error::Error>> {
    use t3dd_alloc::{MemoryPressure, PressureSource, PressureWatcher, pressure};
    use t3dd_apple_pressure_signal::{SystemPressure, deliver_for_test, posted};

    /// Fixed (standard): the kernel's warning and critical levels.
    const KERNEL_WARNING: u64 = 2;
    const KERNEL_CRITICAL: u64 = 4;

    let facts =
        t3dd_alloc::read_machine_memory_facts(t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES);
    let values = t3dd_alloc::test_support::desktop_values(facts.page_bytes, facts.allowed_bytes);
    let mut watcher = PressureWatcher::new(&values, facts.total_bytes, facts.allowed_bytes)?;
    // At the normal level, the signal's level is the reading, and reaches the engine.
    deliver_for_test(SystemPressure::Normal);
    let poll = watcher.poll(false);
    assert_eq!(poll.reading.source, PressureSource::SystemSignal);
    assert_eq!(poll.in_force, MemoryPressure::Normal);
    assert_eq!(pressure(), MemoryPressure::Normal);
    // A warning, and no event back: the next pass reads the key, whose level the engine then
    // sees and the signal then holds.
    deliver_for_test(SystemPressure::Warning);
    let kernel = t3dd_alloc::system_reads::kernel_integer("kern.memorystatus_vm_pressure_level")?;
    let poll = watcher.poll(false);
    let key_level = if kernel >= KERNEL_CRITICAL {
        MemoryPressure::Critical
    } else if kernel >= KERNEL_WARNING {
        MemoryPressure::Warning
    } else {
        MemoryPressure::Normal
    };
    assert_eq!(poll.reading.source, PressureSource::KernelLevel);
    assert_eq!(poll.reading.level, key_level);
    assert_eq!(poll.in_force, key_level);
    assert_eq!(pressure(), key_level);
    let held = posted().level().map(|level| match level {
        SystemPressure::Normal => MemoryPressure::Normal,
        SystemPressure::Warning => MemoryPressure::Warning,
        SystemPressure::Critical => MemoryPressure::Critical,
    });
    assert_eq!(held, Some(key_level));
    Ok(())
}
