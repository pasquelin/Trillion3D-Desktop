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
//! # Recording on demand
//!
//! The feature `instrumentation-on-demand` turns `instrumentation` on, and has the client
//! record only while a profiler is connected: a session left running without one no
//! longer grows in memory, and a capture lacks what came before the connection, start-up
//! included. Take it for long sessions, an editor or a game started by hand; keep the full
//! recording for a capture that starts with the program. Features add up in Cargo: if one
//! crate of a build turns it on, the whole process records on demand.
//! [`INSTRUMENTATION_MODE`] says which recording a build has.
//!
//! The feature `sink-platform` is reserved for the tracer of each platform, beside the
//! Tracy client. It compiles to nothing for now.
//!
//! Each feature is a build setting of the engine, read like any setting and changed only by
//! the build: `profiling.instrumentation` ([`INSTRUMENTED`]),
//! `profiling.instrumentation_on_demand` ([`INSTRUMENTATION_ON_DEMAND_BUILT`]) and
//! `profiling.sink_platform` ([`SINK_PLATFORM_BUILT`]).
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
//! | Draw a value over time, in its domain | [`plot!`], [`ProfileDomain`] |
//! | Name a thread in the capture | [`name_current_thread`] |
//! | Time a pass on the GPU | [`GpuTimeline`], with [`zone_site!`] |
//! | Know whether someone is watching | [`is_profiler_connected`], [`INSTRUMENTED`] |
//! | Know how this build records | [`INSTRUMENTATION_MODE`] |
//! | Let the last events reach the profiler | [`let_last_events_leave`] |
//!
//! ```
//! use t3dd_profiling::{cpu_zone, mark_frame, name_current_thread, plot};
//!
//! name_current_thread("main");
//! for frame in 0..3_u32 {
//!     let _frame_zone = cpu_zone!("frame");
//!     plot!(Cpu, "frame index", f64::from(frame));
//!     mark_frame();
//! }
//! t3dd_profiling::let_last_events_leave();
//! ```

use std::net::Ipv4Addr;

#[cfg(feature = "instrumentation")]
use t3dd_base::{BuildSetting, build_setting};

mod cpu;
mod gpu;
#[cfg(not(feature = "instrumentation"))]
mod sink_inert;
#[cfg(feature = "sink-platform")]
mod sink_platform;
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

/// True when this crate was built with the `instrumentation` feature: the build setting
/// `profiling.instrumentation`.
///
/// A constant: code guarded by it disappears from a build without instrumentation.
pub const INSTRUMENTED: bool = cfg!(feature = "instrumentation");

/// Setting default (profiling.zone_text_max_bytes): 1 024 bytes, a short note, not a log (the
/// context of trace of a call, `traceparent` and its `tracestate` of at most 512 characters,
/// fits).
pub const ZONE_TEXT_MAX_BYTES_DEFAULT: u64 = 1_024;

/// Setting bound (profiling.zone_text_max_bytes): one byte, the least text.
pub const ZONE_TEXT_MAX_BYTES_LEAST: u64 = 1;

/// Setting bound (profiling.zone_text_max_bytes): one byte under the most a length of 16 bits
/// counts: the client of the profiler takes the length of a text in 16 bits, and stops the
/// process on a text of exactly `u16::MAX` bytes (its length must be strictly under it).
// A widening cast: exact.
pub const ZONE_TEXT_MAX_BYTES_MOST: u64 = (u16::MAX - 1) as u64;

/// The build setting `profiling.zone_text_max_bytes`, read once, at compile time, with
/// instrumentation only: the one build where a text is cut.
#[cfg(feature = "instrumentation")]
const ZONE_TEXT_MAX_BYTES_SETTING: BuildSetting = build_setting!(
    "profiling.zone_text_max_bytes",
    "T3DD_PROFILING_ZONE_TEXT_MAX_BYTES",
    ZONE_TEXT_MAX_BYTES_DEFAULT,
    ZONE_TEXT_MAX_BYTES_LEAST,
    ZONE_TEXT_MAX_BYTES_MOST
);

/// The longest text [`CpuZone::attach_text`] attaches to a zone, in bytes, as this build was
/// compiled with it: the build setting `profiling.zone_text_max_bytes`, given by the variable
/// `T3DD_PROFILING_ZONE_TEXT_MAX_BYTES` of the build, else its default. Longer, a text is cut
/// at the last character boundary before this length.
#[cfg(feature = "instrumentation")]
const ZONE_TEXT_MAX_BYTES: usize = ZONE_TEXT_MAX_BYTES_SETTING.value_usize();

/// The value this build was compiled with of the build setting `profiling.zone_text_max_bytes`
/// (the longest text [`CpuZone::attach_text`] attaches to a zone, in bytes), or `None` when
/// the profiler is not built. With `instrumentation`, the variable
/// `T3DD_PROFILING_ZONE_TEXT_MAX_BYTES` of the build gives it, else its default, and a value
/// outside its bounds stops the compilation. Without, no text is ever kept and the setting
/// is not read: a module turned off judges none of its settings, so any value of the variable
/// compiles.
#[cfg(feature = "instrumentation")]
pub const ZONE_TEXT_MAX_BYTES_BUILT: Option<usize> = Some(ZONE_TEXT_MAX_BYTES);

/// The value this build was compiled with of the build setting `profiling.zone_text_max_bytes`:
/// none, the profiler is not built, and the setting is not read (see the build with
/// `instrumentation`).
#[cfg(not(feature = "instrumentation"))]
pub const ZONE_TEXT_MAX_BYTES_BUILT: Option<usize> = None;

/// Setting default (profiling.zone_call_stack_depth): no call stack, 0 frames: taking one at
/// the opening of a zone costs far more than the zone itself.
pub const ZONE_CALL_STACK_DEPTH_DEFAULT: u64 = 0;

/// Setting bound (profiling.zone_call_stack_depth): 0 frames, no call stack.
pub const ZONE_CALL_STACK_DEPTH_LEAST: u64 = 0;

/// Setting bound (profiling.zone_call_stack_depth): 62 frames, the deepest call stack the
/// pinned client of the profiler keeps on every system: its `Callstack`, in
/// `tracy/client/TracyCallstack.hpp` of `tracy-client-sys` 0.30.1, asserts
/// `depth >= 1 && depth < 63` where it walks the frames of Windows and where it unwinds them
/// (Android and the other systems of that walker), and `tracy-client` 0.19 lowers a deeper
/// one to 62 on Windows.
pub const ZONE_CALL_STACK_DEPTH_MOST: u64 = 62;

/// The build setting `profiling.zone_call_stack_depth`, read once, at compile time, with
/// instrumentation only: the one build where a zone opens.
#[cfg(feature = "instrumentation")]
const ZONE_CALL_STACK_DEPTH_SETTING: BuildSetting = build_setting!(
    "profiling.zone_call_stack_depth",
    "T3DD_PROFILING_ZONE_CALL_STACK_DEPTH",
    ZONE_CALL_STACK_DEPTH_DEFAULT,
    ZONE_CALL_STACK_DEPTH_LEAST,
    ZONE_CALL_STACK_DEPTH_MOST
);

/// The frames of the call stack the client takes when a zone opens, as this build was
/// compiled with it: the build setting `profiling.zone_call_stack_depth`, given by the
/// variable `T3DD_PROFILING_ZONE_CALL_STACK_DEPTH` of the build, else its default. A
/// constant the compiler folds: at 0, a zone opens without a call stack, and nothing is
/// read when it opens. Read in 16 bits, the width the client takes it in: a most value past
/// them would stop the compilation.
#[cfg(feature = "instrumentation")]
const ZONE_CALL_STACK_DEPTH: u16 = ZONE_CALL_STACK_DEPTH_SETTING.value_u16();

/// The value this build was compiled with of the build setting
/// `profiling.zone_call_stack_depth` (the frames of the call stack the client takes when a
/// zone opens), or `None` when the profiler is not built. With `instrumentation`, the
/// variable `T3DD_PROFILING_ZONE_CALL_STACK_DEPTH` of the build gives it, else its default,
/// and a value outside its bounds stops the compilation. Without, no zone ever opens and the
/// setting is not read: a module turned off judges none of its settings, so any value of the
/// variable compiles.
///
/// A depth above 0 costs far more than the zone at every opening, and shows a call stack
/// only where the client has a walker of the stack: Windows on the desktop, Linux, Android,
/// Apple's systems and the BSDs; elsewhere the client takes none. The frames are named by
/// the symbols of the executable (the `profiling` Cargo profile keeps them), in the fast mode
/// of the client: this crate leaves off its option `callstack-inlines`, so a function inlined
/// into another shows as the one it was inlined into, and its option `demangle`, so the
/// client writes the names of the frames with its own demangler, made for C++, not with the
/// demangler of Rust.
#[cfg(feature = "instrumentation")]
pub const ZONE_CALL_STACK_DEPTH_BUILT: Option<u16> = Some(ZONE_CALL_STACK_DEPTH);

/// The value this build was compiled with of the build setting
/// `profiling.zone_call_stack_depth`: none, the profiler is not built, and the setting is not
/// read (see the build with `instrumentation`).
#[cfg(not(feature = "instrumentation"))]
pub const ZONE_CALL_STACK_DEPTH_BUILT: Option<u16> = None;

/// How an executable records: not at all, from its start, or while a profiler is
/// connected.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InstrumentationMode {
    /// Built without instrumentation: nothing is recorded.
    Off,
    /// Built with `instrumentation`: everything is recorded from the start of the program.
    Full,
    /// Built with `instrumentation-on-demand`: recorded only while a profiler is connected.
    OnDemand,
}

impl InstrumentationMode {
    /// The mode as a command reports it: `off`, `full` or `on_demand`.
    #[must_use]
    pub const fn label(self) -> &'static str {
        match self {
            Self::Off => "off",
            Self::Full => "full",
            Self::OnDemand => "on_demand",
        }
    }
}

/// True when this crate was built with the `instrumentation-on-demand` feature: the build
/// setting `profiling.instrumentation_on_demand`, as [`INSTRUMENTED`] is
/// `profiling.instrumentation`.
pub const INSTRUMENTATION_ON_DEMAND_BUILT: bool = cfg!(feature = "instrumentation-on-demand");

/// True when this crate was built with the `sink-platform` feature, reserved for the tracer
/// of each platform and compiled to nothing for now: the build setting
/// `profiling.sink_platform`.
pub const SINK_PLATFORM_BUILT: bool = cfg!(feature = "sink-platform");

/// How this build records, fixed by its features.
pub const INSTRUMENTATION_MODE: InstrumentationMode = if INSTRUMENTATION_ON_DEMAND_BUILT {
    InstrumentationMode::OnDemand
} else if INSTRUMENTED {
    InstrumentationMode::Full
} else {
    InstrumentationMode::Off
};

/// The domain a plot belongs to, so that the plots of one domain can be read together
/// (DEC-144). The profiler shows the name of a plot after the label of its domain:
/// `memory: heap bytes`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ProfileDomain {
    /// The processor: frame times, tasks, queues.
    Cpu,
    /// The graphics card: passes, memory of the card.
    Gpu,
    /// The memory of the process: heaps, pools, caches.
    Memory,
    /// The network: messages, bytes, delays.
    Network,
    /// Loading: files read, assets prepared.
    Loading,
}

impl ProfileDomain {
    /// Fixed (structure): every domain, the five variants, in the order of the
    /// documentation.
    pub const ALL: [Self; 5] = [
        Self::Cpu,
        Self::Gpu,
        Self::Memory,
        Self::Network,
        Self::Loading,
    ];

    /// The label of the domain, as the profiler shows it before the name of a plot.
    #[must_use]
    pub const fn label(self) -> &'static str {
        // The labels are written once, in the macro the names of the plots are built with.
        match self {
            Self::Cpu => crate::__t3dd_domain_label!(Cpu),
            Self::Gpu => crate::__t3dd_domain_label!(Gpu),
            Self::Memory => crate::__t3dd_domain_label!(Memory),
            Self::Network => crate::__t3dd_domain_label!(Network),
            Self::Loading => crate::__t3dd_domain_label!(Loading),
        }
    }
}

/// Release of the Tracy profiler whose client the `instrumentation` feature compiles in.
///
/// Fixed by the locked version of the client library, not a setting: it changes only when
/// that dependency is updated, and is then rewritten by hand, with
/// [`TRACY_PROTOCOL_VERSION`]. No test can read it from the client.
pub const TRACY_RELEASE: &str = "0.14.1";

/// Fixed (format): version of the Tracy network protocol spoken by an instrumented
/// executable.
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

/// Fixed (standard): first port the client of an instrumented executable tries to listen
/// on.
///
/// Fixed by the client library, not a setting of this crate. The port of one program is
/// set from outside, with the environment variable named by [`TRACY_PORT_VARIABLE`].
pub const TRACY_FIRST_PORT: u16 = 8086;

/// Fixed (standard): number of ports the client tries, counting up from
/// [`TRACY_FIRST_PORT`], before it gives up listening. Fixed by the client library, not a
/// setting.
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

/// Adds a point to the plot called `$name` of the domain `$domain`: the `f64` value, at
/// the current time.
///
/// The domain is a variant of [`ProfileDomain`], written bare: `Memory`. The profiler
/// shows the plot under the label of its domain and its name: `memory: live entities`.
/// Without a domain, the plot belongs to [`ProfileDomain::Cpu`].
///
/// The value expression is evaluated only when instrumentation is compiled in: keep it
/// free of side effects.
///
/// ```
/// let entities = 1024_u32;
/// t3dd_profiling::plot!(Memory, "live entities", f64::from(entities));
/// t3dd_profiling::plot!("frame time (ms)", 16.6);
/// ```
#[macro_export]
macro_rules! plot {
    ($domain:ident, $name:literal, $value:expr) => {{
        const _: $crate::ProfileDomain = $crate::ProfileDomain::$domain;
        const _: &str = $name;
        if $crate::INSTRUMENTED {
            $crate::__t3dd_record_plot!($crate::__t3dd_plot_name!($domain, $name), $value);
        }
    }};
    ($name:literal, $value:expr) => {
        $crate::plot!(Cpu, $name, $value)
    };
}

/// The name a plot of `$domain` called `$name` takes in the profiler: the label of its
/// domain, then its name. A string literal, built when the program is compiled.
#[doc(hidden)]
#[macro_export]
macro_rules! __t3dd_plot_name {
    ($domain:ident, $name:literal) => {
        concat!($crate::__t3dd_domain_label!($domain), ": ", $name)
    };
}

/// The label of a domain, as a string literal: the one [`ProfileDomain::label`] gives.
#[doc(hidden)]
#[macro_export]
macro_rules! __t3dd_domain_label {
    (Cpu) => {
        "cpu"
    };
    (Gpu) => {
        "gpu"
    };
    (Memory) => {
        "memory"
    };
    (Network) => {
        "network"
    };
    (Loading) => {
        "loading"
    };
}

#[cfg(test)]
mod tests {
    use super::{INSTRUMENTATION_MODE, InstrumentationMode, ProfileDomain};

    // One test per build: each states, under the features that make it, the mode that
    // build must have, written out rather than worked out as the constant is.

    #[cfg(not(feature = "instrumentation"))]
    #[test]
    fn without_instrumentation_the_mode_is_off() {
        assert_eq!(INSTRUMENTATION_MODE, InstrumentationMode::Off);
    }

    #[cfg(all(
        feature = "instrumentation",
        not(feature = "instrumentation-on-demand")
    ))]
    #[test]
    fn with_instrumentation_alone_the_mode_is_full() {
        assert_eq!(INSTRUMENTATION_MODE, InstrumentationMode::Full);
    }

    #[cfg(feature = "instrumentation-on-demand")]
    #[test]
    fn with_instrumentation_on_demand_the_mode_is_on_demand() {
        assert_eq!(INSTRUMENTATION_MODE, InstrumentationMode::OnDemand);
    }

    /// Each feature reads as its build setting: on in the build that has it, off in the
    /// others.
    #[test]
    fn each_feature_reads_as_its_build_setting() {
        #[cfg(feature = "sink-platform")]
        const {
            assert!(super::SINK_PLATFORM_BUILT)
        };
        #[cfg(not(feature = "sink-platform"))]
        const {
            assert!(!super::SINK_PLATFORM_BUILT)
        };
        #[cfg(feature = "instrumentation-on-demand")]
        const {
            assert!(super::INSTRUMENTATION_ON_DEMAND_BUILT && super::INSTRUMENTED)
        };
        #[cfg(not(feature = "instrumentation-on-demand"))]
        const {
            assert!(!super::INSTRUMENTATION_ON_DEMAND_BUILT)
        };
    }

    /// The variable of the build may give the upper bound of `profiling.zone_text_max_bytes`,
    /// the most the client of the profiler takes; the value after it is refused, outside the
    /// bounds, which stops the compilation of a build given it.
    #[cfg(feature = "instrumentation")]
    #[test]
    fn the_zone_text_length_admits_its_upper_bound_and_refuses_the_next() {
        let most = super::ZONE_TEXT_MAX_BYTES_MOST;
        // The first value refused is the first length the client refuses.
        assert_eq!(most + 1, u64::from(u16::MAX));
        assert_eq!(declared(super::ZONE_TEXT_MAX_BYTES_SETTING, most), Ok(most));
        assert_eq!(
            declared(super::ZONE_TEXT_MAX_BYTES_SETTING, most + 1),
            Err(t3dd_base::BuildSettingFault::Outside(most + 1))
        );
    }

    /// The variable of the build may give the lower bound of `profiling.zone_text_max_bytes`;
    /// the value under it is refused, outside the bounds.
    #[cfg(feature = "instrumentation")]
    #[test]
    fn the_zone_text_length_admits_its_lower_bound_and_refuses_the_one_under() {
        let least = super::ZONE_TEXT_MAX_BYTES_LEAST;
        assert_eq!(
            declared(super::ZONE_TEXT_MAX_BYTES_SETTING, least),
            Ok(least)
        );
        assert_eq!(
            declared(super::ZONE_TEXT_MAX_BYTES_SETTING, least - 1),
            Err(t3dd_base::BuildSettingFault::Outside(least - 1))
        );
    }

    /// What the declaration of `setting` gives when the variable of the build says `given`:
    /// the value, or why it is refused.
    #[cfg(feature = "instrumentation")]
    fn declared(
        setting: t3dd_base::BuildSetting,
        given: u64,
    ) -> Result<u64, t3dd_base::BuildSettingFault> {
        let text = given.to_string();
        t3dd_base::BuildSetting::declare(
            setting.key(),
            setting.variable(),
            Some(&text),
            setting.default(),
            setting.bounds(),
        )
        .map(|declared| declared.value())
        .map_err(|refusal| refusal.fault())
    }

    /// The value a build given `given` by the variable of `setting` must have, worked out apart
    /// from what the setting resolved: the text the test reads itself, with the default and
    /// the bounds the crate declares, resolved by the one reading of a build setting (the
    /// default when nothing is given, a bound for its word, else the number).
    #[cfg(feature = "instrumentation")]
    fn expected(
        setting: t3dd_base::BuildSetting,
        given: Option<&str>,
        default: u64,
        bounds: (u64, u64),
    ) -> u64 {
        match t3dd_base::BuildSetting::declare(
            setting.key(),
            setting.variable(),
            given,
            default,
            bounds,
        ) {
            Ok(declared) => declared.value(),
            Err(refusal) => panic!("{}", refusal.message().as_str()),
        }
    }

    /// The length of the text of a zone is the build setting `profiling.zone_text_max_bytes`:
    /// the value the setting reads from the variable of the build, a number or a bound, else
    /// its default.
    #[cfg(feature = "instrumentation")]
    #[test]
    fn the_zone_text_length_is_its_build_setting() {
        let setting = super::ZONE_TEXT_MAX_BYTES_SETTING;
        assert_eq!(setting.key(), "profiling.zone_text_max_bytes");
        assert_eq!(setting.variable(), "T3DD_PROFILING_ZONE_TEXT_MAX_BYTES");
        assert_eq!(setting.default(), super::ZONE_TEXT_MAX_BYTES_DEFAULT);
        assert_eq!(
            setting.bounds(),
            (
                super::ZONE_TEXT_MAX_BYTES_LEAST,
                super::ZONE_TEXT_MAX_BYTES_MOST
            )
        );
        let value = expected(
            setting,
            option_env!("T3DD_PROFILING_ZONE_TEXT_MAX_BYTES"),
            super::ZONE_TEXT_MAX_BYTES_DEFAULT,
            (
                super::ZONE_TEXT_MAX_BYTES_LEAST,
                super::ZONE_TEXT_MAX_BYTES_MOST,
            ),
        );
        assert_eq!(setting.value(), value);
        assert_eq!(u64::try_from(super::ZONE_TEXT_MAX_BYTES).ok(), Some(value));
        assert_eq!(
            super::ZONE_TEXT_MAX_BYTES_BUILT,
            Some(super::ZONE_TEXT_MAX_BYTES)
        );
    }

    /// Without the profiler, the build setting is not read: no value is compiled, whatever
    /// the variable of the build says.
    #[cfg(not(feature = "instrumentation"))]
    #[test]
    fn without_instrumentation_no_zone_text_length_is_compiled() {
        assert_eq!(super::ZONE_TEXT_MAX_BYTES_BUILT, None);
    }

    /// The variable of the build may give the upper bound of
    /// `profiling.zone_call_stack_depth`, the deepest call stack the client of the profiler
    /// keeps; the depth after it is refused, outside the bounds, which stops the compilation
    /// of a build given it.
    #[cfg(feature = "instrumentation")]
    #[test]
    fn the_zone_call_stack_depth_admits_its_upper_bound_and_refuses_the_next() {
        let setting = super::ZONE_CALL_STACK_DEPTH_SETTING;
        let most = super::ZONE_CALL_STACK_DEPTH_MOST;
        assert_eq!(declared(setting, most), Ok(most));
        assert_eq!(
            declared(setting, most + 1),
            Err(t3dd_base::BuildSettingFault::Outside(most + 1))
        );
    }

    /// The variable of the build may give the lower bound of
    /// `profiling.zone_call_stack_depth`, no call stack; there is no depth under it.
    #[cfg(feature = "instrumentation")]
    #[test]
    fn the_zone_call_stack_depth_admits_no_call_stack() {
        let setting = super::ZONE_CALL_STACK_DEPTH_SETTING;
        let least = super::ZONE_CALL_STACK_DEPTH_LEAST;
        assert_eq!(least, u64::MIN);
        assert_eq!(declared(setting, least), Ok(least));
    }

    /// The depth of the call stack a zone opens with is the build setting
    /// `profiling.zone_call_stack_depth`: the value the setting reads from the variable of the
    /// build, a number or a bound, else its default.
    #[cfg(feature = "instrumentation")]
    #[test]
    fn the_zone_call_stack_depth_is_its_build_setting() {
        let setting = super::ZONE_CALL_STACK_DEPTH_SETTING;
        assert_eq!(setting.key(), "profiling.zone_call_stack_depth");
        assert_eq!(setting.variable(), "T3DD_PROFILING_ZONE_CALL_STACK_DEPTH");
        assert_eq!(setting.default(), super::ZONE_CALL_STACK_DEPTH_DEFAULT);
        assert_eq!(
            setting.bounds(),
            (
                super::ZONE_CALL_STACK_DEPTH_LEAST,
                super::ZONE_CALL_STACK_DEPTH_MOST
            )
        );
        let value = expected(
            setting,
            option_env!("T3DD_PROFILING_ZONE_CALL_STACK_DEPTH"),
            super::ZONE_CALL_STACK_DEPTH_DEFAULT,
            (
                super::ZONE_CALL_STACK_DEPTH_LEAST,
                super::ZONE_CALL_STACK_DEPTH_MOST,
            ),
        );
        assert_eq!(setting.value(), value);
        assert_eq!(u64::from(super::ZONE_CALL_STACK_DEPTH), value);
        assert_eq!(
            super::ZONE_CALL_STACK_DEPTH_BUILT,
            Some(super::ZONE_CALL_STACK_DEPTH)
        );
    }

    /// Without the profiler, the build setting is not read: no depth is compiled, whatever
    /// the variable of the build says.
    #[cfg(not(feature = "instrumentation"))]
    #[test]
    fn without_instrumentation_no_zone_call_stack_depth_is_compiled() {
        assert_eq!(super::ZONE_CALL_STACK_DEPTH_BUILT, None);
    }

    #[test]
    fn each_mode_has_its_label() {
        assert_eq!(
            [
                InstrumentationMode::Off,
                InstrumentationMode::Full,
                InstrumentationMode::OnDemand
            ]
            .map(InstrumentationMode::label),
            ["off", "full", "on_demand"]
        );
    }

    /// The labels the macros write into the names of the plots are those of the domains,
    /// in every build; the plots of each domain run in the build under test, with
    /// instrumentation or without.
    #[test]
    fn a_plot_carries_the_label_of_its_domain() {
        let written = [
            crate::__t3dd_plot_name!(Cpu, "a"),
            crate::__t3dd_plot_name!(Gpu, "a"),
            crate::__t3dd_plot_name!(Memory, "a"),
            crate::__t3dd_plot_name!(Network, "a"),
            crate::__t3dd_plot_name!(Loading, "a"),
        ];
        let expected = ProfileDomain::ALL.map(|domain| format!("{}: a", domain.label()));
        assert_eq!(written, expected);

        crate::plot!(Cpu, "test domain cpu", 1.0);
        crate::plot!(Gpu, "test domain gpu", 1.0);
        crate::plot!(Memory, "test domain memory", 1.0);
        crate::plot!(Network, "test domain network", 1.0);
        crate::plot!(Loading, "test domain loading", 1.0);
        crate::plot!("test domain by default", 1.0);
    }
}
