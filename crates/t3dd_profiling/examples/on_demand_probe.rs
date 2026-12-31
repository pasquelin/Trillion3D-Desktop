//! The program `tests/on_demand.rs` runs to compare how the memory of a process grows when
//! no profiler is connected, recording from the start or on demand.
//!
//! It runs [`WARM_UP_FRAMES`] frames, reads its resident memory, runs [`FRAMES`] frames
//! more, reads it again, and prints the two readings, in kibibytes, on one line. Each frame
//! opens and closes [`ZONES_PER_FRAME`] zones, then marks its end.
//!
//! Its port is the one the variable of the client gives, which the test sets: no profiler
//! left listening on the machine connects to it.

use std::process::{Command, ExitCode};

use t3dd_profiling::{cpu_zone, mark_frame};

/// Frames run before the first reading: the client, its threads and the first pages of its
/// queues are in place by then.
const WARM_UP_FRAMES: u32 = 1_000;

/// Frames run between the two readings: the run of the design of the test
/// (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md`, §15.9).
const FRAMES: u32 = 10_000;

/// Zones each frame opens and closes. Recorded from the start, with no profiler to read
/// them, the events of these zones stay in the memory of the client: enough of them that
/// its growth stands far above what the rest of the process moves.
const ZONES_PER_FRAME: u32 = 50;

/// The resident memory of this process, in kibibytes, as `ps` reads it; `None` when it
/// cannot be read.
fn resident_kib() -> Option<u64> {
    let output = Command::new("ps")
        .args(["-o", "rss=", "-p", &std::process::id().to_string()])
        .output()
        .ok()?;
    String::from_utf8(output.stdout).ok()?.trim().parse().ok()
}

/// Runs `count` frames.
fn run_frames(count: u32) {
    for _ in 0..count {
        for _ in 0..ZONES_PER_FRAME {
            let _zone = cpu_zone!("on-demand probe zone");
        }
        mark_frame();
    }
}

fn main() -> ExitCode {
    run_frames(WARM_UP_FRAMES);
    let warm = resident_kib();
    run_frames(FRAMES);
    match (warm, resident_kib()) {
        (Some(warm), Some(end)) => {
            println!("{warm} {end}");
            ExitCode::SUCCESS
        }
        _ => {
            eprintln!("the resident memory of the process cannot be read with `ps`");
            ExitCode::FAILURE
        }
    }
}
