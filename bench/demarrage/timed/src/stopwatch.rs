//! The stopwatch alone: what a start, a reading and a lap cost on the clock of the system, how
//! long the calibration holds its thread, and what the same calls cost on the counter.

use std::hint::black_box;
use std::time::Instant;

use bench_runner::ParamsReader;
use serde_json::{Value, json};
use t3dd_base::ThreadStopwatch;

use crate::fields;

/// Fixed (format): the milliseconds of a second.
const MILLIS: f64 = 1e3;
/// Fixed (format): the nanoseconds of a second.
const NANOS: f64 = 1e9;

/// The stopwatch measured before its calibration, calibrated, then measured again.
pub fn run(reader: &ParamsReader<'_>) -> Result<Value, String> {
    let (calls, samples) = (
        reader.whole_u32(fields::CALLS)?.max(1),
        reader.whole_u32(fields::SAMPLES)?,
    );
    if ThreadStopwatch::calibrated() {
        return Err("the stopwatch is calibrated before its first measure".to_owned());
    }
    let before = both(calls, samples);
    let started = Instant::now();
    ThreadStopwatch::calibrate();
    let calibration = started.elapsed();
    Ok(json!({
        fields::BEFORE: before,
        fields::CALIBRATION_MS: calibration.as_secs_f64() * MILLIS,
        fields::AFTER: both(calls, samples),
    }))
}

/// The samples of each way of calling the stopwatch, in nanoseconds a call.
fn both(calls: u32, samples: u32) -> Value {
    let mut lapped = ThreadStopwatch::start();
    json!({
        fields::START_ELAPSED_NS: sampled(calls, samples, || {
            black_box(ThreadStopwatch::start().elapsed());
        }),
        fields::LAP_NS: sampled(calls, samples, || {
            black_box(lapped.lap());
        }),
    })
}

/// `samples` times of `calls` calls of `call`, in nanoseconds a call.
fn sampled(calls: u32, samples: u32, mut call: impl FnMut()) -> Vec<f64> {
    (0..samples)
        .map(|_| {
            let started = Instant::now();
            for _ in 0..calls {
                call();
            }
            started.elapsed().as_secs_f64() * NANOS / f64::from(calls)
        })
        .collect()
}
