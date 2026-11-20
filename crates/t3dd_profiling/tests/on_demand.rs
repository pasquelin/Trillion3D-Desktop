//! Proof that recording on demand stops the growth of a process no profiler reads.
//!
//! The program `examples/on_demand_probe.rs` is built twice, recording from the start
//! (`instrumentation`) and on demand (`instrumentation-on-demand`), and each build is run
//! with no profiler connected. Each run reports its resident memory after a warm-up and at
//! its end. On demand, the growth between the two stays under [`GROWTH_MARGIN_KIB`];
//! recording from the start, it goes past it: that second run is the control, which shows
//! that the comparison can tell a growing process from one that does not grow.
//!
//! Run with the feature `instrumentation-on-demand`, on macOS, where `ps` reads the
//! resident memory of a process: the build of the probe compiles the profiler client
//! twice, so the default run of the tests leaves it out. Both builds use the profile and
//! the directory of `tests/zero_cost.rs`: the one recording from the start reuses the
//! profiler client that test compiled with the same features.

#![cfg(all(target_os = "macos", feature = "instrumentation-on-demand"))]

mod support;

use std::error::Error;
use std::net::TcpListener;
use std::process::Command;

use support::build_example;
use t3dd_profiling::{TRACY_ADDRESS, TRACY_PORT_VARIABLE};

/// The example that is built and run.
const PROBE: &str = "on_demand_probe";

/// The Cargo profile of the builds: one `tests/zero_cost.rs` builds with too.
const PROFILE: &str = "release";

/// The growth of the resident memory, in kibibytes, past which a run counts as growing.
/// Recorded from the start, the probe queues 500 000 zones of two events each, tens of
/// mebibytes; on demand it queues none, and its memory only moves by what reading it
/// costs. Not a setting: a bound of this test, wide on both sides.
const GROWTH_MARGIN_KIB: u64 = 4 * 1024;

#[test]
fn recording_on_demand_does_not_grow_without_a_profiler() -> Result<(), Box<dyn Error>> {
    let on_demand = growth("instrumentation-on-demand")?;
    let full = growth("instrumentation")?;
    assert!(
        full > GROWTH_MARGIN_KIB,
        "recording from the start grew by {full} KiB only: this comparison cannot tell a \
         growing process from one that does not grow",
    );
    assert!(
        on_demand <= GROWTH_MARGIN_KIB,
        "recording on demand, with no profiler connected, grew by {on_demand} KiB, more \
         than {GROWTH_MARGIN_KIB} KiB",
    );
    Ok(())
}

/// Builds the probe with `feature` and runs it with no profiler connected: how much its
/// resident memory grew past the warm-up, in kibibytes.
fn growth(feature: &str) -> Result<u64, Box<dyn Error>> {
    let executable = build_example(PROBE, PROFILE, |build| {
        build.args(["--features", feature]);
    })?;

    // A port nothing listens on, so that no profiler left waiting on the machine connects.
    let port = TcpListener::bind((TRACY_ADDRESS, 0))?.local_addr()?.port();
    let run = Command::new(&executable)
        .env(TRACY_PORT_VARIABLE, port.to_string())
        .output()?;
    if !run.status.success() {
        return Err(format!(
            "the probe built with `{feature}` failed ({}):\n{}",
            run.status,
            String::from_utf8_lossy(&run.stderr),
        )
        .into());
    }
    let printed = String::from_utf8(run.stdout)?;
    let readings: Vec<u64> = printed
        .split_whitespace()
        .map(str::parse)
        .collect::<Result<_, _>>()?;
    match readings[..] {
        [warm, end] => Ok(end.saturating_sub(warm)),
        _ => Err(format!("the probe printed `{printed}`, not two readings").into()),
    }
}
