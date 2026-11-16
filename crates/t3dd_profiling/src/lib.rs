//! Instrumentation of the engine for the Tracy profiler: CPU zones, plots, thread names,
//! the frame mark, and the interface of timestamped GPU zones.
//!
//! Work package P0. Choices recorded in `docs/design/workspace.md`.
//!
//! # A build-time setting
//!
//! Instrumentation is the Cargo feature `instrumentation`, off by default.
//!
//! - **Off**: every function, macro and type of this crate compiles to nothing. Guards are
//!   zero-sized and have no destructor, entry points are empty and always inlined, and the
//!   Tracy client is not even built. `tests/zero_cost.rs` proves it: a program that calls
//!   the whole interface builds to the same executable, byte for byte, as the same program
//!   with the calls removed.
//! - **On**: events go to the Tracy client compiled into the executable. The client starts
//!   by itself: with the process or, on Apple systems, at the first call that reaches it.
//!   What it records is kept in memory until a profiler connects and reads it. An
//!   instrumented build is a profiling build: left running with no profiler, its capture
//!   keeps growing.
//!
//! A binary forwards the setting with a feature of its own, and instrumented builds use
//! the `profiling` Cargo profile, which keeps the symbols the profiler needs.
//!
//! # Which profiler to open
//!
//! An instrumented executable embeds the client of Tracy [`TRACY_RELEASE`] and speaks
//! version [`TRACY_PROTOCOL_VERSION`] of its network protocol: a profiler that speaks
//! another version is turned away. The client listens on the loopback interface only, on
//! port 8086 unless the environment variable `TRACY_PORT` says otherwise, and does not
//! announce itself: in the profiler, connect to `127.0.0.1` by hand.
//!
//! A capture holds what the profiler received while the program ran. On macOS nothing
//! holds a program back once it is done, not even the `TRACY_NO_EXIT` variable of Tracy:
//! a short program either finds the profiler already waiting for it, or waits for the
//! profiler itself, with [`is_profiler_connected`].
//!
//! # Interface
//!
//! | Need | Entry point |
//! |------|-------------|
//! | Time a scope on the CPU | [`cpu_zone!`] |
//! | Mark the end of a frame | [`mark_frame`] |
//! | Draw a value over time | [`plot!`] |
//! | Name a thread in the capture | [`name_current_thread`] |
//! | Time a pass on the GPU | [`GpuTimeline`], with [`zone_site!`] |
//! | Know whether someone is watching | [`is_profiler_connected`], [`INSTRUMENTED`] |
//!
//! ```
//! use t3dd_profiling::{cpu_zone, mark_frame, name_current_thread, plot};
//!
//! name_current_thread("main");
//! for frame in 0..3_u32 {
//!     let _frame_zone = cpu_zone!("frame");
//!     plot!("frame index", f64::from(frame));
//!     mark_frame();
//! }
//! ```

mod cpu;
mod gpu;
#[cfg(not(feature = "instrumentation"))]
mod sink_inert;
#[cfg(feature = "instrumentation")]
mod sink_tracy;
#[cfg(any(test, feature = "instrumentation"))]
mod timestamp_ring;

#[cfg(not(feature = "instrumentation"))]
use sink_inert as sink;
#[cfg(feature = "instrumentation")]
use sink_tracy as sink;

pub use cpu::{CpuZone, ZoneSite, is_profiler_connected, mark_frame, name_current_thread};
pub use gpu::{GpuApi, GpuClock, GpuTimeline, GpuTimelineError, GpuTimestampSlot};

/// What the exported macros expand to. Not part of the interface: it differs between the
/// two builds, and only the macros of this crate may name it.
#[doc(hidden)]
pub use sink::macro_support;

/// True when this crate was built with the `instrumentation` feature.
///
/// A constant: code guarded by it disappears from a build without instrumentation.
pub const INSTRUMENTED: bool = cfg!(feature = "instrumentation");

/// Release of the Tracy profiler whose client the `instrumentation` feature compiles in.
///
/// Fixed by the locked version of the client library, not a setting: it changes only when
/// that dependency is updated, and is then rewritten by hand, with
/// [`TRACY_PROTOCOL_VERSION`]. No test can read it from the client.
pub const TRACY_RELEASE: &str = "0.14.1";

/// Version of the Tracy network protocol spoken by an instrumented executable.
///
/// Fixed by the locked version of the client library, not a setting. A profiler that
/// speaks another version is refused at the handshake. The tests of
/// `examples/p0-profilage`, run with instrumentation, check this number against the
/// client itself.
pub const TRACY_PROTOCOL_VERSION: u32 = 82;

/// Declares an instrumented place in the code and returns its [`ZoneSite`].
///
/// The site records the given name with the file, the line and the function of the macro
/// call. It is built once and reused on every pass. [`cpu_zone!`] declares its own site;
/// call this macro directly for GPU zones ([`GpuTimeline::begin_zone`]).
///
/// The name is a string literal: zone names are static, so that opening a zone neither
/// allocates nor copies text.
///
/// ```
/// let site: t3dd_profiling::ZoneSite = t3dd_profiling::zone_site!("shadow pass");
/// # let _ = site;
/// ```
#[macro_export]
macro_rules! zone_site {
    ($name:literal) => {{
        const _: &str = $name;
        $crate::__t3dd_zone_site!($name)
    }};
}

/// Opens a CPU zone that lasts until the returned [`CpuZone`] is dropped.
///
/// Bind the guard to a named variable: `let _ = cpu_zone!(..)` drops it at once and
/// records an empty zone.
///
/// ```
/// fn simulate() {
///     let _zone = t3dd_profiling::cpu_zone!("simulate");
///     // Timed until the end of the function.
/// }
/// # simulate();
/// ```
#[macro_export]
macro_rules! cpu_zone {
    ($name:literal) => {
        $crate::CpuZone::enter($crate::zone_site!($name))
    };
}

/// Adds a point to the plot called `$name`: the `f64` value, at the current time.
///
/// The value expression is evaluated only when instrumentation is compiled in: keep it
/// free of side effects.
///
/// ```
/// let entities = 1024_u32;
/// t3dd_profiling::plot!("live entities", f64::from(entities));
/// ```
#[macro_export]
macro_rules! plot {
    ($name:literal, $value:expr) => {{
        const _: &str = $name;
        if $crate::INSTRUMENTED {
            $crate::__t3dd_record_plot!($name, $value);
        }
    }};
}
