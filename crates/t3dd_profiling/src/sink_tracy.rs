//! Sink of an instrumented build: every event goes to the Tracy client.
//!
//! The client library starts its client by itself: with the process or, on Apple systems,
//! at the first call that reaches it. `Client::start()` only returns a handle to it:
//! calling it on every event costs nothing and cannot fail.

use tracy_client::{
    Client, GpuContext, GpuContextCreationError, GpuContextType, Span, SpanLocation,
};

use crate::gpu::{GpuApi, GpuClock, GpuTimelineError};
use crate::timestamp_ring::{OutOfOrder, TimestampRing};

/// Depth of the call stack captured when a zone opens: none. Capturing one costs far more
/// than the zone itself, and reading it needs client options this crate leaves off.
const NO_CALL_STACK: u16 = 0;

#[derive(Clone, Copy)]
pub struct ZoneSite {
    location: &'static SpanLocation,
}

pub struct CpuZone {
    /// Closes the zone when dropped.
    _span: Span,
}

impl CpuZone {
    #[inline]
    pub fn enter(site: ZoneSite) -> Self {
        Self {
            _span: Client::start().span(site.location, NO_CALL_STACK),
        }
    }
}

#[inline]
pub fn mark_frame() {
    Client::start().frame_mark();
}

pub fn name_current_thread(name: &str) {
    // The client reads the name as a C string: it would stop at a NUL, and refuses a name
    // that contains one.
    let visible = match name.split_once('\0') {
        Some((before_nul, _)) => before_nul,
        None => name,
    };
    Client::start().set_thread_name(visible);
}

#[inline]
pub fn is_profiler_connected() -> bool {
    Client::is_connected()
}

/// Number of a pending GPU timestamp, as the capture protocol identifies it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TimestampSlot(u16);

pub struct GpuTimeline {
    context: GpuContext,
    ring: TimestampRing,
}

impl GpuTimeline {
    pub fn new(name: &str, api: GpuApi, clock: GpuClock) -> Result<Self, GpuTimelineError> {
        let created = Client::start().new_gpu_context(
            Some(name),
            context_type(api),
            clock.now_ticks,
            clock.nanoseconds_per_tick,
        );
        match created {
            Ok(context) => Ok(Self {
                context,
                ring: TimestampRing::new(),
            }),
            Err(GpuContextCreationError::TooManyContextsCreated) => {
                Err(GpuTimelineError::TooManyTimelines)
            }
        }
    }

    #[inline]
    pub fn begin_zone(&mut self, site: ZoneSite) -> Option<TimestampSlot> {
        let slot = self.ring.begin_zone()?;
        self.context.begin_span(site.location, slot);
        Some(TimestampSlot(slot))
    }

    #[inline]
    pub fn end_zone(&mut self) -> Option<TimestampSlot> {
        let slot = self.ring.end_zone()?;
        self.context.end_span(slot);
        Some(TimestampSlot(slot))
    }

    #[inline]
    pub fn resolve(&mut self, slot: TimestampSlot, gpu_ticks: i64) -> Result<(), GpuTimelineError> {
        match self.ring.resolve(slot.0) {
            Ok(()) => {
                self.context.upload_gpu_timestamp(slot.0, gpu_ticks);
                Ok(())
            }
            Err(OutOfOrder) => Err(GpuTimelineError::TimestampOutOfOrder),
        }
    }

    #[inline]
    pub fn resynchronize(&mut self, gpu_ticks: i64) {
        self.context.sync_gpu_time(gpu_ticks);
    }
}

/// The label the profiler shows next to the name of a timeline.
///
/// The client library does not offer the Metal label yet, and the profiler refuses a
/// timeline without a label. Until it does, a Metal timeline carries the label of the
/// other explicit interface whose zones the profiler lays out the same way; its name
/// tells it apart.
const fn context_type(api: GpuApi) -> GpuContextType {
    match api {
        GpuApi::Metal | GpuApi::Vulkan => GpuContextType::Vulkan,
        GpuApi::Direct3D12 => GpuContextType::Direct3D12,
    }
}

/// What the exported macros expand to in this build.
pub mod macro_support {
    pub use tracy_client;

    use super::{Client, ZoneSite};

    /// Wraps the static location the client library built for a call site.
    #[inline]
    #[must_use]
    pub fn zone_site(location: &'static tracy_client::SpanLocation) -> crate::ZoneSite {
        crate::ZoneSite::from_sink(ZoneSite { location })
    }

    /// Adds a point to `plot`.
    #[inline]
    pub fn record_plot(plot: tracy_client::PlotName, value: f64) {
        Client::start().plot(plot, value);
    }
}

/// Declares a zone site: a static location, built on first use, kept for the whole run.
#[doc(hidden)]
#[macro_export]
macro_rules! __t3dd_zone_site {
    ($name:literal) => {
        $crate::macro_support::zone_site($crate::macro_support::tracy_client::span_location!($name))
    };
}

/// Records a plot point under a static, NUL-terminated name.
#[doc(hidden)]
#[macro_export]
macro_rules! __t3dd_record_plot {
    ($name:literal, $value:expr) => {
        $crate::macro_support::record_plot(
            $crate::macro_support::tracy_client::plot_name!($name),
            $value,
        )
    };
}
