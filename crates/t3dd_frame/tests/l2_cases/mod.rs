//! The cases of lot frame-L2, by subject.

mod allocation;
mod clock_source;
mod declared;
mod hooks;
mod host;
mod lots;
mod outputs;
mod reserves;
mod rest;
mod settings;
mod simulated;
mod wait;
mod wakes;

use t3dd_frame::conductor::{ConductorStatus, FrameSettings, TrackClockSettings};

/// A stage that must show every step never skips one, the tries led by `try_with`, in real
/// or in simulated time (`frame.md` amendment 9, points 28 and 30): with the defaults,
/// `max_pending_ticks` (16 steps at 120 Hz) never fills, the recording taking its steps
/// sooner; with slots to spare and few steps pending allowed, the track is held by
/// `max_pending_ticks` (`pending_blocked`), never by the want of a slot (`slot_blocked`).
#[track_caller]
fn assert_every_step_kept(try_with: fn(&FrameSettings) -> ConductorStatus) {
    let defaults = FrameSettings::default();
    let status = try_with(&defaults);
    assert_eq!(
        status.holds.pending_blocked, 0,
        "with the defaults, held by max_pending_ticks: {status:?}"
    );
    let settings = FrameSettings {
        track_clock: TrackClockSettings {
            max_pending_ticks: Some(4),
            ..defaults.track_clock
        },
        pipeline_slots: 16,
        ..defaults
    };
    let status = try_with(&settings);
    assert_eq!(
        status.holds.slot_blocked, 0,
        "with slots to spare, held for want of a slot: {status:?}"
    );
    assert!(
        status.holds.pending_blocked > 0,
        "with few steps pending allowed, never held by max_pending_ticks: {status:?}"
    );
}
