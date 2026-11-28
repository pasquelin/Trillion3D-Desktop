//! The settings fixed by the build (docs/design/core.md amendment 24 points 7 and 18,
//! amendment 25 points 11 and 12): read by `setting.get`, refused on a write with
//! `setting.build_time`. Each holds the value this build was compiled with, read from the
//! constant of the crate that compiles it: the option of a crate, or the variable of the build
//! its crate reads.

use t3dd_profiling::{
    ZONE_CALL_STACK_DEPTH_LEAST, ZONE_CALL_STACK_DEPTH_MOST, ZONE_TEXT_MAX_BYTES_LEAST,
    ZONE_TEXT_MAX_BYTES_MOST,
};
use t3dd_reflect::{
    PATTERN_INTERVAL_CAPACITY, PATTERN_INTERVAL_CAPACITY_MAX, PATTERN_INTERVAL_CAPACITY_MIN,
    PATTERN_KEPT_ON_STACK, PATTERN_KEPT_ON_STACK_MAX, PATTERN_KEPT_ON_STACK_MIN,
    PATTERN_PROGRAM_CAPACITY, PATTERN_PROGRAM_CAPACITY_MAX, PATTERN_PROGRAM_CAPACITY_MIN,
    PATTERN_STACK_ROOM_BYTES, PATTERN_STACK_ROOM_BYTES_MAX, PATTERN_STACK_ROOM_BYTES_MIN, Reflect,
};
use t3dd_settings::{SettingSetDecl, Settings};

/// A length compiled in, as the setting holds it.
fn compiled(length: usize) -> u64 {
    u64::try_from(length).unwrap_or(u64::MAX)
}

/// The settings `math.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "math.settings", version = 1, default)]
#[settings(domain = "math", group = none)]
pub struct MathSettings {
    /// Whether the maths give the same bits on every machine (the option `deterministic`).
    #[setting(default = t3dd_math::DETERMINISTIC_BUILT, machine = none,
              origin = "reasoning: speed unless the project asks the same results on every machine (DEC-136)",
              writer = author,
              takes_effect = build(reason = "the option deterministic of t3dd_math chooses the code of the maths"))]
    pub deterministic: bool,
}

/// The settings `reflect.*`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "reflect.settings", version = 1, default)]
#[settings(domain = "reflect", group = none)]
pub struct ReflectSettings {
    /// Whether the texts of the commands, the settings and the types are built in (the option
    /// `descriptions`).
    #[setting(default = t3dd_reflect::DESCRIPTIONS_BUILT, machine = none,
              origin = "reasoning: the texts serve a development or a test output; a shipped game is built without them",
              writer = author,
              takes_effect = build(reason = "the option descriptions of t3dd_reflect builds the texts in"))]
    pub descriptions: bool,
}

/// The settings `reflect.pattern.*`: the patterns of the texts a reflected value checks.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "reflect.pattern_settings", version = 1, default)]
#[settings(domain = "reflect.pattern", group = none)]
pub struct PatternSettings {
    /// The compiled patterns kept on the stack of a check.
    #[reflect(range(PATTERN_KEPT_ON_STACK_MIN..=PATTERN_KEPT_ON_STACK_MAX), unit = "count(patterns)")]
    #[setting(default = compiled(PATTERN_KEPT_ON_STACK), machine = none,
              origin = "reasoning: a value nests a few patterns; past them a pattern is compiled again",
              writer = author,
              takes_effect = build(reason = "the stack of a check is sized when the engine is compiled"))]
    pub kept_on_stack: u64,

    /// The room a check takes on the stack of its thread.
    #[reflect(range(PATTERN_STACK_ROOM_BYTES_MIN..=PATTERN_STACK_ROOM_BYTES_MAX), unit = "bytes")]
    #[setting(default = compiled(PATTERN_STACK_ROOM_BYTES), machine = none,
              origin = "reasoning: the patterns kept and their programs, with the room of the walk",
              writer = author,
              takes_effect = build(reason = "the stack of a check is sized when the engine is compiled"))]
    pub stack_room_bytes: u64,

    /// The instructions of one compiled pattern.
    #[reflect(range(PATTERN_PROGRAM_CAPACITY_MIN..=PATTERN_PROGRAM_CAPACITY_MAX), unit = "count(instructions)")]
    #[setting(default = compiled(PATTERN_PROGRAM_CAPACITY), machine = none,
              origin = "reasoning: the patterns of the engine compile in a few dozen instructions",
              writer = author,
              takes_effect = build(reason = "a program is a fixed array compiled in"))]
    pub program_capacity: u64,

    /// The intervals of the classes of one compiled pattern.
    #[reflect(range(PATTERN_INTERVAL_CAPACITY_MIN..=PATTERN_INTERVAL_CAPACITY_MAX), unit = "count(intervals)")]
    #[setting(default = compiled(PATTERN_INTERVAL_CAPACITY), machine = none,
              origin = "reasoning: the classes of the patterns of the engine hold a few intervals",
              writer = author,
              takes_effect = build(reason = "the intervals are a fixed array compiled in"))]
    pub interval_capacity: u64,
}

/// The settings `profiling.*`: what the profiler of this build records.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "profiling.settings", version = 1, default)]
#[settings(domain = "profiling", group = none)]
pub struct ProfilingSettings {
    /// Whether the client of the profiler is built (the option `instrumentation`).
    #[setting(default = t3dd_profiling::INSTRUMENTED, machine = none,
              origin = "reasoning: a figure is published from a build without instrumentation (DEC-094)",
              writer = author,
              takes_effect = build(reason = "the option instrumentation builds the client of the profiler"))]
    pub instrumentation: bool,

    /// Whether it records only while a profiler is connected.
    #[setting(default = t3dd_profiling::INSTRUMENTATION_ON_DEMAND_BUILT, machine = none,
              origin = "reasoning: recording from the start shows the start; on demand costs nothing until connected",
              writer = author,
              takes_effect = build(reason = "the option instrumentation-on-demand chooses when it records"))]
    pub instrumentation_on_demand: bool,

    /// Whether the tracer of the platform is built.
    #[setting(default = t3dd_profiling::SINK_PLATFORM_BUILT, machine = none,
              origin = "reasoning: reserved for the tracer of each platform, compiled to nothing for now",
              writer = author,
              takes_effect = build(reason = "the option sink-platform builds the tracer of the platform"))]
    pub sink_platform: bool,

    /// The longest text a zone keeps; empty where the profiler is not built.
    #[reflect(range(ZONE_TEXT_MAX_BYTES_LEAST..=ZONE_TEXT_MAX_BYTES_MOST), unit = "bytes")]
    #[setting(default = t3dd_profiling::ZONE_TEXT_MAX_BYTES_BUILT.map(compiled), machine = none,
              origin = "reasoning: a short note, not a log: the context of a trace fits",
              writer = author,
              takes_effect = build(reason = "the length of a text of a zone is compiled into the profiler"))]
    pub zone_text_max_bytes: Option<u64>,

    /// The frames of the call stack the client takes when a zone opens; empty where the
    /// profiler is not built.
    #[reflect(range(ZONE_CALL_STACK_DEPTH_LEAST..=ZONE_CALL_STACK_DEPTH_MOST), unit = "count(frames)")]
    #[setting(default = t3dd_profiling::ZONE_CALL_STACK_DEPTH_BUILT.map(u64::from), machine = none,
              origin = "reasoning: taking a call stack at the opening of a zone costs far more than the zone itself",
              writer = author,
              takes_effect = build(reason = "the depth of the call stack of a zone is compiled into the profiler"))]
    pub zone_call_stack_depth: Option<u64>,
}

/// Every set fixed by the build that the facade declares.
pub const BUILD_SETS: &[&SettingSetDecl] = &[
    MathSettings::DECL,
    ReflectSettings::DECL,
    PatternSettings::DECL,
    ProfilingSettings::DECL,
];
