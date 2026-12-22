//! The program `tests/zero_cost.rs` builds several times to compare the executables.
//!
//! It runs a frame loop in one of three variants, chosen when it is compiled by the
//! environment variable `T3DD_PROFILING_PROBE`:
//!
//! - unset: the bare loop, with no instrumentation call at all;
//! - `instrumented`: the same loop, calling the whole interface of `t3dd_profiling`;
//! - `control`: the bare loop with one visible extra operation per frame, which the proof
//!   uses to check that it can tell two programs apart.
//!
//! The proof never runs this program: it compares the files the builds produce.

use std::hint::black_box;
use std::process::ExitCode;

use t3dd_profiling::{
    GpuApi, GpuClock, GpuTimeline, GpuTimelineError, cpu_zone, is_profiler_connected,
    let_last_events_leave, mark_frame, name_current_thread, plot, start_client, zone_site,
};

/// Which loop this build contains.
enum Variant {
    Bare,
    Instrumented,
    Control,
}

/// Read at compile time. A value the proof does not know stops the build, so that a
/// misspelt variant cannot pass for the bare loop.
const VARIANT: Variant = match option_env!("T3DD_PROFILING_PROBE") {
    None => Variant::Bare,
    Some(name) => match name.as_bytes() {
        b"instrumented" => Variant::Instrumented,
        b"control" => Variant::Control,
        _ => panic!("T3DD_PROFILING_PROBE must be unset, `instrumented` or `control`"),
    },
};

/// Frames the loop runs and the state it starts from. The values do not matter: both pass
/// through `black_box`, so the compiler cannot fold the loop whatever they are.
const FRAMES: u32 = 1_000;
const SEED: u64 = 1;

/// A clock for the probe's GPU timeline. Made up: no GPU is involved.
const CLOCK: GpuClock = GpuClock {
    now_ticks: 0,
    nanoseconds_per_tick: 1.0,
};

/// The work of one frame: any cheap arithmetic that depends on its two inputs.
#[inline(always)]
fn advance(state: u64, frame: u32) -> u64 {
    state
        .rotate_left(u64::BITS / 2)
        .wrapping_add(u64::from(frame))
}

#[inline(always)]
fn bare_frames(frames: u32, seed: u64) -> Result<u64, GpuTimelineError> {
    let mut state = seed;
    for frame in 0..frames {
        state = advance(state, frame);
    }
    Ok(state)
}

/// The bare loop with every entry point of the interface called around the same work.
#[inline(always)]
fn instrumented_frames(frames: u32, seed: u64) -> Result<u64, GpuTimelineError> {
    start_client();
    name_current_thread("probe");
    let mut timeline = GpuTimeline::new("probe queue", GpuApi::Metal, CLOCK)?;
    let mut state = seed;
    for frame in 0..frames {
        let frame_zone = cpu_zone!("probe frame");
        frame_zone.attach_text("probe text");
        let begin = timeline.begin_zone(zone_site!("probe pass"));
        state = advance(state, frame);
        let end = timeline.end_zone();
        if let Some(slot) = begin {
            timeline.resolve(slot, i64::from(frame))?;
        }
        if let Some(slot) = end {
            timeline.resolve(slot, i64::from(frame))?;
        }
        let named = timeline.begin_named_zone("probe named pass");
        let named_end = timeline.end_zone();
        if let Some(slot) = named {
            timeline.resolve(slot, i64::from(frame))?;
        }
        if let Some(slot) = named_end {
            timeline.resolve(slot, i64::from(frame))?;
        }
        timeline.resynchronize(i64::from(frame));
        plot!("probe state bits", f64::from(state.count_ones()));
        plot!(Memory, "probe state zeros", f64::from(state.count_zeros()));
        mark_frame();
    }
    if is_profiler_connected() {
        name_current_thread("probe, watched");
    }
    let_last_events_leave();
    Ok(state)
}

/// The bare loop, except that each frame number is made opaque to the compiler.
#[inline(always)]
fn control_frames(frames: u32, seed: u64) -> Result<u64, GpuTimelineError> {
    let mut state = seed;
    for frame in 0..frames {
        state = advance(state, black_box(frame));
    }
    Ok(state)
}

/// The loop of this build. Never inlined: its inputs stay unknown to the compiler, as
/// the inputs of a real frame loop are.
#[inline(never)]
fn run_frames(frames: u32, seed: u64) -> Result<u64, GpuTimelineError> {
    match VARIANT {
        Variant::Bare => bare_frames(frames, seed),
        Variant::Instrumented => instrumented_frames(frames, seed),
        Variant::Control => control_frames(frames, seed),
    }
}

fn main() -> ExitCode {
    match run_frames(black_box(FRAMES), black_box(SEED)) {
        Ok(state) => {
            println!("{state}");
            ExitCode::SUCCESS
        }
        Err(error) => {
            eprintln!("{error}");
            ExitCode::FAILURE
        }
    }
}
