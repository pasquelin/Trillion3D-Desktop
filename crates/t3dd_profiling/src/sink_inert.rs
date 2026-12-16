//! Sink of a build without instrumentation: nothing is recorded, nothing is emitted.
//!
//! Every type here is zero-sized and has no destructor; every function is empty and
//! always inlined. The assertions at the end of this file hold the first half of that
//! claim at compile time; `tests/zero_cost.rs` checks the result on built executables.

use crate::gpu::{GpuApi, GpuClock, GpuTimelineError};

#[derive(Clone, Copy)]
pub struct ZoneSite;

pub struct CpuZone;

impl CpuZone {
    #[inline(always)]
    pub const fn enter(_site: ZoneSite) -> Self {
        Self
    }

    #[inline(always)]
    pub const fn attach_text(&self, _text: &str) {}
}

#[inline(always)]
pub const fn mark_frame() {}

#[inline(always)]
pub const fn name_current_thread(_name: &str) {}

#[inline(always)]
pub const fn is_profiler_connected() -> bool {
    false
}

#[inline(always)]
pub const fn let_last_events_leave() {}

/// No value of this type exists: without instrumentation no GPU timestamp is ever pending.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TimestampSlot {}

pub struct GpuTimeline;

impl GpuTimeline {
    #[inline(always)]
    pub const fn new(
        _name: &str,
        _api: GpuApi,
        _clock: GpuClock,
    ) -> Result<Self, GpuTimelineError> {
        Ok(Self)
    }

    #[inline(always)]
    pub const fn begin_zone(&mut self, _site: ZoneSite) -> Option<TimestampSlot> {
        None
    }

    #[inline(always)]
    pub const fn begin_named_zone(
        &mut self,
        _key: u32,
        _name: &'static str,
    ) -> Option<TimestampSlot> {
        None
    }

    #[inline(always)]
    pub const fn end_zone(&mut self) -> Option<TimestampSlot> {
        None
    }

    #[inline(always)]
    pub const fn resolve(
        &mut self,
        slot: TimestampSlot,
        _gpu_ticks: i64,
    ) -> Result<(), GpuTimelineError> {
        match slot {}
    }

    #[inline(always)]
    pub const fn resynchronize(&mut self, _gpu_ticks: i64) {}
}

/// What the exported macros expand to in this build.
pub mod macro_support {
    use super::ZoneSite;

    /// A site that holds nothing.
    #[inline(always)]
    #[must_use]
    pub const fn zone_site() -> crate::ZoneSite {
        crate::ZoneSite { site: ZoneSite }
    }

    /// Never called: `plot!` guards it with a constant that is false in this build. It
    /// only gives the value expression the same type check as the instrumented build.
    #[inline(always)]
    pub const fn record_plot(_value: f64) {}
}

/// Declares a zone site. Without instrumentation a site holds nothing.
#[doc(hidden)]
#[macro_export]
macro_rules! __t3dd_zone_site {
    ($name:literal) => {
        $crate::macro_support::zone_site()
    };
}

/// Records a plot point. Without instrumentation the value is type-checked and dropped.
#[doc(hidden)]
#[macro_export]
macro_rules! __t3dd_record_plot {
    ($name:expr, $value:expr) => {
        $crate::macro_support::record_plot($value)
    };
}

// What "costs nothing" rests on, checked on every build without instrumentation: the
// values the interface hands out occupy no memory and run no code when they are dropped.
const _: () = {
    use std::mem::{needs_drop, size_of};

    assert!(size_of::<crate::ZoneSite>() == 0);
    assert!(size_of::<crate::CpuZone>() == 0 && !needs_drop::<crate::CpuZone>());
    assert!(size_of::<crate::GpuTimeline>() == 0 && !needs_drop::<crate::GpuTimeline>());
    assert!(size_of::<Option<crate::GpuTimestampSlot>>() == 0);
};
