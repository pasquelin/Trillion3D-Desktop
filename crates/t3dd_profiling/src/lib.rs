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
//!   by itself when the program is loaded, before `main`, on every system: nothing has to
//!   be called to start it, and no call of this crate pays for its threads or its socket.
//!   The program pays at its start instead: wherever the client reads a hardware counter
//!   for its clock, as it does on the reference machine, it holds the program there for
//!   200 ms, the time it takes to calibrate that counter. What the client records is kept
//!   in memory until a profiler connects and reads it. An instrumented build is a
//!   profiling build: left running with no profiler, its capture keeps growing. And on
//!   Apple systems the client is never stopped: what a program emits just before it ends
//!   may never be sent, unless it calls [`let_last_events_leave`] first.
//!
//! A binary forwards the setting with a feature of its own, and instrumented builds use
//! the `profiling` Cargo profile, which keeps the symbols the profiler needs.
//!
//! # Which profiler to open
//!
//! An instrumented executable embeds the client of Tracy [`TRACY_RELEASE`] and speaks
//! version [`TRACY_PROTOCOL_VERSION`] of its network protocol: a profiler that speaks
//! another version is turned away.
//!
//! The client listens on the loopback interface only, at [`TRACY_ADDRESS`], and does not
//! announce itself: the profiler is connected by hand. Its port is not fixed. The client
//! takes the first free one of the [`TRACY_PORT_ATTEMPTS`] ports that start at
//! [`TRACY_FIRST_PORT`]: a second instrumented program running at the same time listens
//! one port higher, and nothing says so. To give a program a port of its own, set the
//! environment variable named by [`TRACY_PORT_VARIABLE`].
//!
//! A capture holds what the profiler received while the program ran. On Apple systems the
//! client library never stops its client. The limit is a known one: the manual of Tracy
//! states it in its section "Apple woes", where it says that the `TRACY_NO_EXIT` mode is
//! not supported and that "profiling is interrupted when the application exits", which
//! "will result in missing zones". Neither the `TRACY_NO_EXIT` variable nor the
//! `flush-on-exit` option of the client library changes it: both only act when the client
//! is stopped, which never happens there. Two things follow.
//!
//! - Nothing holds a program back once it is done: a short program waits for the profiler
//!   itself before it records, with [`is_profiler_connected`]. A profiler started before
//!   the program is not to be counted on: on macOS, the command-line capture tool of
//!   Tracy 0.14.1 was seen to give up when started before the program, with exit
//!   status 3 and the message "The client you are trying to connect to has disconnected
//!   during the initial connection handshake". The command
//!   `tracy-capture -o <file> -a 127.0.0.1 -p <port> -f`, started while nothing listens
//!   on that port, does it again. Its source retries a connection without limit: this is
//!   an observation on that system, not the general behaviour of the tool.
//! - Nothing sends what the client still holds when the process ends. Its sending thread
//!   looks for events at a fixed period when it has none to send: what is emitted within
//!   its last period may not leave, and the capture then lacks the end of the last frame.
//!   A program calls [`let_last_events_leave`] once, just before it ends.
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
//! | Let the last events reach the profiler | [`let_last_events_leave`] |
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
//! t3dd_profiling::let_last_events_leave();
//! ```

use std::net::Ipv4Addr;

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

pub use cpu::{
    CpuZone, ZoneSite, is_profiler_connected, let_last_events_leave, mark_frame,
    name_current_thread,
};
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

/// Address the client of an instrumented executable listens on: the loopback interface,
/// in IPv4 only.
///
/// Fixed by the `only-localhost` option this crate builds the client library with, not a
/// setting: the capture protocol has no authentication.
pub const TRACY_ADDRESS: Ipv4Addr = Ipv4Addr::LOCALHOST;

/// First port the client of an instrumented executable tries to listen on.
///
/// Fixed by the client library, not a setting of this crate. The port of one program is
/// set from outside, with the environment variable named by [`TRACY_PORT_VARIABLE`].
pub const TRACY_FIRST_PORT: u16 = 8086;

/// Number of ports the client tries, counting up from [`TRACY_FIRST_PORT`], before it
/// gives up listening. Fixed by the client library, not a setting.
pub const TRACY_PORT_ATTEMPTS: u16 = 20;

/// Name of the environment variable that gives the client one port to listen on, instead
/// of the first free one from [`TRACY_FIRST_PORT`]. Fixed by the client library.
pub const TRACY_PORT_VARIABLE: &str = "TRACY_PORT";

/// Declares an instrumented place in the code and returns its [`ZoneSite`].
///
/// The site records the given name with the file, the line and the function of the macro
/// call. It is built once and reused on every pass. [`cpu_zone!`] declares its own site;
/// call this macro directly for GPU zones ([`GpuTimeline::begin_zone`]).
///
/// The name is a string literal: zone names are static, so that a zone copies no text.
///
/// With instrumentation, the first pass through a site builds it, which allocates once;
/// after it, opening a zone there only queues an event for the client. That queue is the
/// client's: the first zone or plot of a thread sets up the thread's end of it, once, and
/// it takes memory as it fills. Without instrumentation there is no site to build and no
/// event to queue.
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
