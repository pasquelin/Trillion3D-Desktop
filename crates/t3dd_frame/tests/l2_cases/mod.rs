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

/// A stage that must show every step never skips one, its runs led by `run_with`, in real
/// or in simulated time (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 9, points 28 and 30): with the defaults,
/// `max_pending_ticks` (16 steps at 120 Hz) never fills, the recording taking its steps
/// sooner; with slots to spare and few steps pending allowed, the track is held by
/// `max_pending_ticks` (`pending_blocked`), never by the want of a slot (`slot_blocked`).
///
/// What held the track otherwise, said: a fault in simulated time; in real time, a machine that
/// kept an image 16 steps long does it too, which a run made again tells from a fault.
fn every_step_kept(run_with: fn(&FrameSettings) -> ConductorStatus) -> Result<(), String> {
    let defaults = FrameSettings::default();
    let status = run_with(&defaults);
    if status.holds.pending_blocked != 0 {
        return Err(format!(
            "with the defaults, held by max_pending_ticks: {status:?}"
        ));
    }
    let settings = FrameSettings {
        track_clock: TrackClockSettings {
            max_pending_ticks: Some(3),
            ..defaults.track_clock
        },
        pipeline_slots: 16,
        ..defaults
    };
    let status = run_with(&settings);
    if status.holds.slot_blocked != 0 {
        return Err(format!(
            "with slots to spare, held for want of a slot: {status:?}"
        ));
    }
    if status.holds.pending_blocked == 0 {
        return Err(format!(
            "with few steps pending allowed, never held by max_pending_ticks: {status:?}"
        ));
    }
    Ok(())
}
