//! Sink of an instrumented build: every event goes to the Tracy client.
//!
//! The client starts with the process, before `main`. `Client::start()` only returns a
//! handle to it: calling it on every event costs nothing and cannot fail.

use tracy_client::{Client, Span, SpanLocation};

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
