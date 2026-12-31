//! The one nudge of the tests that wait for the probe or the measure: `tests/l2_probe.rs` and
//! `tests/l5_commands.rs` share it, each with its own wait under its bound.

use core::time::Duration;

use t3dd_tasks::{Band, Scheduler, TaskTraits};

/// Posts a task of a frame and waits, by `until`, until it ran, then leaves a millisecond: the
/// worker that ran it goes to rest with nothing in flight, where the probe and the measure
/// take their turn. A task posted while the one before still waits would keep a frame in
/// flight at every rest of a loaded machine, and the probe would never run. At rest with
/// nothing to do, no worker wakes for them (D16).
pub fn nudge(scheduler: &Scheduler, until: fn(&mut dyn FnMut() -> bool) -> bool) -> bool {
    if let Ok(posted) = scheduler.spawn_boxed(Band::Frame, TaskTraits::default(), Box::new(|_| {}))
    {
        assert!(
            until(&mut || scheduler.is_finished(posted)),
            "a task posted never ran"
        );
    }
    std::thread::sleep(Duration::from_millis(1));
    true
}
