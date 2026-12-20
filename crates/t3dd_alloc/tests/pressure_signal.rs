//! On the Apple systems, the level the system's signal holds reaches the pressure the engine
//! reads, and a level under pressure whose event back never comes is read again from the key
//! (`001-socle-du-moteur-et-reglages/amendements/045-la-pression-des-systemes-d-apple-sans-allocation-le-signal.md`): in a binary of its own, so that the levels posted here reach no
//! other test. Once this test posts, the real events of the machine are left out.

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
#[test]
fn a_level_without_its_event_back_is_read_again_from_the_key() -> t3dd_base::test_support::Outcome {
    use t3dd_alloc::test_support::{desktop_values, kernel_pressure_now, signal_pressure_now};
    use t3dd_alloc::{MemoryPressure, PressureSource, PressureWatcher, pressure};
    use t3dd_apple_pressure_signal::{SystemPressure, deliver_for_test};

    let facts =
        t3dd_alloc::read_machine_memory_facts(t3dd_alloc::settings::DEFAULT_UNREAD_TOTAL_BYTES);
    let values = desktop_values(facts.page_bytes, facts.allowed_bytes);
    let mut watcher = PressureWatcher::new(&values, facts.total_bytes, facts.allowed_bytes)?;
    // At the normal level, the signal's level is the reading, and reaches the engine.
    deliver_for_test(SystemPressure::Normal);
    let poll = watcher.poll(false);
    assert_eq!(poll.reading.source, PressureSource::SystemSignal);
    assert_eq!(poll.in_force, MemoryPressure::Normal);
    assert_eq!(pressure(), MemoryPressure::Normal);
    // A warning, and no event back: the next pass reads the key, whose level the engine then
    // sees and the signal then holds. The machine's level may move during the pass: the key
    // read just before or just after it.
    deliver_for_test(SystemPressure::Warning);
    let before = kernel_pressure_now();
    let poll = watcher.poll(false);
    let after = kernel_pressure_now();
    assert_eq!(poll.reading.source, PressureSource::KernelLevel);
    // Both readings around the pass come from the key, not from a failed reading taken as
    // normal.
    assert_eq!(before.source, PressureSource::KernelLevel);
    assert_eq!(after.source, PressureSource::KernelLevel);
    let read = poll.reading.level;
    assert!(read == before.level || read == after.level, "{read:?}");
    assert_eq!(poll.in_force, read);
    assert_eq!(pressure(), read);
    assert_eq!(signal_pressure_now(), Some(read));
    Ok(())
}
