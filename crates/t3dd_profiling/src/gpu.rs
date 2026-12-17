//! Timestamped GPU zones: the interface a GPU backend drives.
//!
//! A GPU zone is timed by the GPU itself. The CPU only says where a zone begins and ends
//! in the command stream; the two instants are read back from the GPU several frames
//! later. This module defines that exchange and forwards it to the profiler. It reads no
//! GPU clock: a backend supplies every timestamp.
//!
//! What a backend does, once it exists:
//!
//! 1. reads the GPU clock and creates one [`GpuTimeline`] per command queue;
//! 2. while it encodes commands, calls [`GpuTimeline::begin_zone`] and
//!    [`GpuTimeline::end_zone`] around a pass and, for each [`GpuTimestampSlot`] it
//!    receives, asks the GPU to sample its clock at that point of the command stream;
//! 3. when the GPU has executed the commands, without ever waiting for it, hands each
//!    sampled instant back with [`GpuTimeline::resolve`], oldest slot first;
//! 4. from time to time, calls [`GpuTimeline::resynchronize`] so that the GPU clock and
//!    the CPU clock do not drift apart in the capture.
//!
//! Without instrumentation a slot cannot exist: `begin_zone` and `end_zone` always return
//! `None`. A backend that handles each slot under its own `if let Some(slot)` leaves
//! nothing in the executable, which `tests/zero_cost.rs` proves. Gathering the slots in a
//! collection first and iterating over it does leave code behind: the compiler does not
//! always remove a loop over a collection it could know to be empty.
//!
//! With instrumentation, a GPU zone is not free of locks: every event goes through a lock
//! inside the Tracy client, four times per zone, for its beginning, its end and their two
//! timestamps. And each timeline holds 128 KiB that the client library allocates for a
//! bookkeeping of its own, which this crate does not use. The safe interface of the client
//! library offers no way around either.

use std::error::Error;
use std::fmt;

use crate::ZoneSite;
use crate::sink;

/// The graphics interface a timeline belongs to. Only labels the timeline in the capture.
///
/// The profiler shows a Metal timeline under its Vulkan label for now: the client library
/// does not offer the Metal one yet. The name of the timeline tells it apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuApi {
    /// Metal.
    Metal,
    /// Vulkan.
    Vulkan,
    /// Direct3D 12.
    Direct3D12,
}

/// How the GPU clock relates to time, read when a timeline is created.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GpuClock {
    /// The GPU clock, read as close as possible to the creation of the timeline: the
    /// profiler pairs it with the CPU time of that call.
    pub now_ticks: i64,
    /// Duration of one tick of the GPU clock, in nanoseconds.
    pub nanoseconds_per_tick: f32,
}

/// A place for one GPU timestamp that has been requested and not yet read back.
///
/// Returned by [`GpuTimeline::begin_zone`] and [`GpuTimeline::end_zone`]. The backend
/// keeps it next to its own GPU clock sample and gives it back to
/// [`GpuTimeline::resolve`] with the instant the GPU recorded.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct GpuTimestampSlot {
    slot: sink::TimestampSlot,
}

/// Why a [`GpuTimeline`] refused an operation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GpuTimelineError {
    /// The profiler cannot register one more timeline in this process.
    TooManyTimelines,
    /// A timestamp was supplied for a slot that is not the oldest unresolved one.
    TimestampOutOfOrder,
}

impl fmt::Display for GpuTimelineError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter.write_str(match self {
            Self::TooManyTimelines => {
                "the profiler cannot register one more GPU timeline in this process: \
                 create one timeline per command queue and keep it"
            }
            Self::TimestampOutOfOrder => {
                "GPU timestamp supplied out of order: resolve the slots in the order \
                 begin_zone and end_zone returned them"
            }
        })
    }
}

impl Error for GpuTimelineError {}

/// The GPU zones of one command queue, as one row of the capture.
///
/// Zones nest: every [`begin_zone`](Self::begin_zone) is closed by one
/// [`end_zone`](Self::end_zone), innermost first.
///
/// ```
/// use t3dd_profiling::{GpuApi, GpuClock, GpuTimeline, GpuTimelineError, zone_site};
///
/// # fn main() -> Result<(), GpuTimelineError> {
/// // A backend reads these from the GPU; they are made up here.
/// let clock = GpuClock { now_ticks: 1_000, nanoseconds_per_tick: 1.0 };
/// let mut timeline = GpuTimeline::new("main queue", GpuApi::Metal, clock)?;
///
/// let begin = timeline.begin_zone(zone_site!("shadow pass"));
/// let end = timeline.end_zone();
///
/// // Frames later, once the GPU has run the pass:
/// if let (Some(begin), Some(end)) = (begin, end) {
///     timeline.resolve(begin, 1_200)?;
///     timeline.resolve(end, 1_750)?;
/// }
/// # Ok(())
/// # }
/// ```
pub struct GpuTimeline {
    timeline: sink::GpuTimeline,
}

impl GpuTimeline {
    /// Registers a timeline called `name` with the profiler.
    ///
    /// # Errors
    ///
    /// [`GpuTimelineError::TooManyTimelines`] when the profiler has no timeline left.
    #[inline(always)]
    pub fn new(name: &str, api: GpuApi, clock: GpuClock) -> Result<Self, GpuTimelineError> {
        sink::GpuTimeline::new(name, api, clock).map(|timeline| Self { timeline })
    }

    /// Begins a zone at `site` and returns the slot of its starting instant.
    ///
    /// `None` means the zone is not recorded and no GPU clock sample is needed: always the
    /// case without instrumentation, and otherwise when too many timestamps are still
    /// unresolved. The matching [`end_zone`](Self::end_zone) is still required.
    #[inline(always)]
    #[must_use = "the GPU must sample its clock for the returned slot"]
    pub fn begin_zone(&mut self, site: ZoneSite) -> Option<GpuTimestampSlot> {
        self.timeline
            .begin_zone(site.site)
            .map(|slot| GpuTimestampSlot { slot })
    }

    /// Begins a zone named `name`, a name known only at run time (the label of a range of
    /// timing of the card), and returns the slot of its starting instant.
    ///
    /// As [`begin_zone`](Self::begin_zone) otherwise. With instrumentation, the client copies
    /// the name, read by its length, into one allocation of its own per zone, freed once the
    /// zone is sent: the cost of a name not known at build time, paid in the build of
    /// development alone. Without instrumentation, it is nothing.
    #[inline(always)]
    #[must_use = "the GPU must sample its clock for the returned slot"]
    pub fn begin_named_zone(&mut self, name: &str) -> Option<GpuTimestampSlot> {
        self.timeline
            .begin_named_zone(name)
            .map(|slot| GpuTimestampSlot { slot })
    }

    /// Ends the innermost open zone and returns the slot of its ending instant.
    ///
    /// `None` when the zone was not recorded, and when no zone is open.
    #[inline(always)]
    #[must_use = "the GPU must sample its clock for the returned slot"]
    pub fn end_zone(&mut self) -> Option<GpuTimestampSlot> {
        self.timeline
            .end_zone()
            .map(|slot| GpuTimestampSlot { slot })
    }

    /// Supplies the instant the GPU recorded for `slot`, in ticks of the GPU clock.
    ///
    /// Slots are resolved in the order they were returned, each exactly once, and the
    /// instants never go backwards: the profiler reads a large step back as a wrapped
    /// counter. A slot whose sample was lost is still resolved, with the instant of the
    /// slot before it.
    ///
    /// # Errors
    ///
    /// [`GpuTimelineError::TimestampOutOfOrder`] when `slot` is not the oldest unresolved
    /// slot. Nothing is recorded in that case.
    #[inline(always)]
    pub fn resolve(
        &mut self,
        slot: GpuTimestampSlot,
        gpu_ticks: i64,
    ) -> Result<(), GpuTimelineError> {
        self.timeline.resolve(slot.slot, gpu_ticks)
    }

    /// Pairs the GPU clock, read just before this call, with the current CPU time.
    ///
    /// A GPU clock may jump or drift, for instance when the device changes power state.
    #[inline(always)]
    pub fn resynchronize(&mut self, gpu_ticks: i64) {
        self.timeline.resynchronize(gpu_ticks);
    }
}

#[cfg(test)]
mod tests {
    use super::{GpuApi, GpuClock, GpuTimeline, GpuTimelineError};
    use crate::{INSTRUMENTED, zone_site};

    /// Made-up clock: these tests exercise the bookkeeping, no GPU is involved.
    const TEST_CLOCK: GpuClock = GpuClock {
        now_ticks: 0,
        nanoseconds_per_tick: 1.0,
    };

    #[test]
    fn zones_are_recorded_exactly_when_instrumented() -> Result<(), GpuTimelineError> {
        let mut timeline = GpuTimeline::new("test recorded", GpuApi::Metal, TEST_CLOCK)?;
        let begin = timeline.begin_zone(zone_site!("test pass"));
        let end = timeline.end_zone();
        assert_eq!(begin.is_some(), INSTRUMENTED);
        assert_eq!(end.is_some(), INSTRUMENTED);
        if let (Some(begin), Some(end)) = (begin, end) {
            timeline.resolve(begin, 10)?;
            timeline.resolve(end, 20)?;
        }
        timeline.resynchronize(30);
        Ok(())
    }

    #[test]
    fn nested_zones_resolve_in_the_order_of_their_slots() -> Result<(), GpuTimelineError> {
        let mut timeline = GpuTimeline::new("test nested", GpuApi::Vulkan, TEST_CLOCK)?;
        let slots = [
            timeline.begin_zone(zone_site!("test outer pass")),
            timeline.begin_zone(zone_site!("test inner pass")),
            timeline.end_zone(),
            timeline.end_zone(),
        ];
        for (slot, gpu_ticks) in slots.into_iter().flatten().zip(100_i64..) {
            timeline.resolve(slot, gpu_ticks)?;
        }
        Ok(())
    }

    #[test]
    fn a_timestamp_out_of_order_is_refused() -> Result<(), GpuTimelineError> {
        let mut timeline = GpuTimeline::new("test order", GpuApi::Direct3D12, TEST_CLOCK)?;
        let begin = timeline.begin_zone(zone_site!("test pass"));
        let end = timeline.end_zone();
        if let (Some(begin), Some(end)) = (begin, end) {
            assert_eq!(
                timeline.resolve(end, 20),
                Err(GpuTimelineError::TimestampOutOfOrder)
            );
            timeline.resolve(begin, 10)?;
            timeline.resolve(end, 20)?;
            assert_eq!(
                timeline.resolve(end, 30),
                Err(GpuTimelineError::TimestampOutOfOrder)
            );
        }
        Ok(())
    }

    #[test]
    fn a_named_zone_is_recorded_exactly_when_instrumented() -> Result<(), GpuTimelineError> {
        let mut timeline = GpuTimeline::new("test named", GpuApi::Metal, TEST_CLOCK)?;
        for round in 0..2 {
            // A name made at run time, gone once the zone begins: the client keeps its copy.
            let name = format!("test pass named at run time {round}");
            let begin = timeline.begin_named_zone(&name);
            drop(name);
            let end = timeline.end_zone();
            assert_eq!(begin.is_some(), INSTRUMENTED);
            if let (Some(begin), Some(end)) = (begin, end) {
                timeline.resolve(begin, 10 + round)?;
                timeline.resolve(end, 20 + round)?;
            }
        }
        // A zero byte inside: the client reads a name by its length, so it is carried whole.
        let begin = timeline.begin_named_zone("test \0 zero byte");
        assert_eq!(begin.is_some(), INSTRUMENTED);
        let end = timeline.end_zone();
        if let (Some(begin), Some(end)) = (begin, end) {
            timeline.resolve(begin, 30)?;
            timeline.resolve(end, 40)?;
        }
        assert_eq!(timeline.end_zone(), None);
        Ok(())
    }

    #[test]
    fn an_end_without_a_begin_is_ignored() -> Result<(), GpuTimelineError> {
        let mut timeline = GpuTimeline::new("test unbalanced", GpuApi::Metal, TEST_CLOCK)?;
        assert_eq!(timeline.end_zone(), None);
        Ok(())
    }
}
