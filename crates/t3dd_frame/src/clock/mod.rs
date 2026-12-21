//! Simulated time: the instants, the clock and the step of a track, its rate anchor (a
//! step is due at the start of its interval), the clock modes, the time scale, pause,
//! catch-up and abandonment, and the exact integer conversions between an instant and a
//! step index.
//!
//! Written by the lot frame-L1 (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` §3.3, §3.6, §3.16 points 1 to 3).
//!
//! - **Three times, three types.** Real time is a `Nanos` the conductor reads once per
//!   cycle and passes in; the simulated time of a track is a `SimInstant`; a step is a
//!   `TickIndex`. No time is a floating-point sum.
//! - **The instant of a step, exact.** A `RateAnchor` `(k₀, instant₀, rate)` with a rational
//!   rate gives `tick_start(k) = instant₀ + ⌊(k − k₀) × 10⁹ × den / num⌋`, in 128-bit
//!   integers; `tick_at` is its exact inverse (`Rate::index_at_ns`): no drift against a
//!   video at 29.97 images per second, no step lost or doubled.
//! - **When a step is due.** A `RealAnchor` and the track's speed (`SimSpeed`, the value of
//!   `frame.time_scale`) make step k due at the start of its interval; the speed spaces the
//!   steps, never changes their size. Four clock modes, two step modes.
//! - **Catching up, then dropping.** A late track plays lots of up to `max_ticks_per_job`
//!   steps, its `auto` default the steps that cover `frame.sim.catchup_span_ms` at its rate;
//!   past `max_backlog_ticks` steps due, the lag is dropped, counted, and the track restarts
//!   on time. A lot never holds more steps than the segment index of a slot was reserved for.

mod anchor;
mod catchup;
mod real;
mod track_clock;

pub use anchor::{RateAnchor, SimClock, SimInstant, SimStep, tick_at, tick_start};
pub use catchup::{
    CatchupLimits, DropCause, DropTotals, LotPlan, TimeDropped, ticks_per_job_for_span,
};
pub use real::{RealAnchor, SimSpeed};
pub use track_clock::{
    ClockMode, ClockSettings, Due, StepMode, TrackClock, VariableBounds, lockstep_rate,
    lockstep_substeps,
};
