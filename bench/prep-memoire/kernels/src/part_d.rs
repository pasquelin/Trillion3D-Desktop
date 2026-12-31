//! Part D: the clock (`std` against `quanta`) and one reading of the memory pressure by
//! `sysctl`.

use crate::Timing;
use crate::fields;
use crate::global;
use crate::harness::{Job, Record, on_threads, sample, split, warm};
use crate::platform;
use bench_runner::ParamsReader;
use serde_json::json;
use std::hint::black_box;
use std::time::Instant;
use sysctl::Sysctl as _;

/// Calls of a clock per step of a sample: a constant of the load (README.md, « Restent des
/// constantes »). A step of 1 000 calls lasts tens of µs, far above the step of the clock, and a
/// sample of at least `sample_ms` holds hundreds of them.
const CALLS_PER_STEP: u64 = 1000;

/// The cases of D1 timed per call, as one group: `std` and `quanta` in turn.
pub fn clock_cases<'a>(timing: &'a Timing) -> Vec<(Record, Job<'a>)> {
    let std_job: Job<'a> = Box::new(move |record, round| {
        let samples = split(timing.samples, timing.rounds, round);
        let mut step = || {
            for _ in 0..CALLS_PER_STEP {
                black_box(Instant::now());
            }
            CALLS_PER_STEP
        };
        warm(timing.warmup, &mut step);
        let taken: Vec<(f64, u64)> = (0..samples)
            .map(|_| sample(timing.sample, &mut step))
            .collect();
        record.timed_samples(fields::NS_PER_CALL, "ns", &taken, timing.clock_step_ns);
        Ok(())
    });
    let quanta_job: Job<'a> = Box::new(move |record, round| {
        let samples = split(timing.samples, timing.rounds, round);
        let mut step = || {
            for _ in 0..CALLS_PER_STEP {
                black_box(quanta::Instant::now());
            }
            CALLS_PER_STEP
        };
        warm(timing.warmup, &mut step);
        let taken: Vec<(f64, u64)> = (0..samples)
            .map(|_| sample(timing.sample, &mut step))
            .collect();
        record.timed_samples(fields::NS_PER_CALL, "ns", &taken, timing.clock_step_ns);
        Ok(())
    });
    vec![
        (Record::new(fields::D1, fields::STD, json!({})), std_job),
        (
            Record::new(fields::D1, fields::QUANTA, json!({})),
            quanta_job,
        ),
    ]
}

/// D1, monotony and background threads: the thread count before and after the first call of
/// `quanta`, then `calls` calls of each clock split over `threads` threads, each thread
/// counting the readings below its previous one. Run alone in its process, before any other
/// thread was ever made (the command gives it a launch of its own).
pub fn monotony(p: &ParamsReader) -> Result<Vec<Record>, String> {
    let calls = p.whole(fields::D1_MONOTONY_CALLS)?;
    let threads = p.count(fields::D1_MONOTONY_THREADS)?.max(1);
    let per_thread = calls / threads as u64;
    let made = per_thread * threads as u64;
    let threads_before = platform::threads();
    black_box(quanta::Instant::now());
    let threads_after_first = platform::threads();
    let mut out = Vec::new();
    for clock in [fields::STD, fields::QUANTA] {
        let start = Instant::now();
        let results = on_threads(threads, |_, barrier| {
            barrier.wait();
            let mut backwards = 0u64;
            match clock {
                fields::STD => {
                    let mut last = Instant::now();
                    for _ in 0..per_thread {
                        let now = Instant::now();
                        backwards += u64::from(now < last);
                        last = now;
                    }
                }
                _ => {
                    let mut last = quanta::Instant::now();
                    for _ in 0..per_thread {
                        let now = quanta::Instant::now();
                        backwards += u64::from(now < last);
                        last = now;
                    }
                }
            }
            backwards
        })?;
        let elapsed = start.elapsed();
        let mut record = Record::new(
            fields::D1_MONOTONY,
            clock,
            json!({ fields::THREADS: threads }),
        );
        record.samples(
            "backward_readings",
            fields::COUNT,
            &[results.iter().sum::<u64>() as f64],
        );
        record.samples(
            "ns_per_call_all_threads",
            "ns",
            &[elapsed.as_nanos() as f64 * threads as f64 / made.max(1) as f64],
        );
        record.note(json!({ "calls": made }));
        if clock == fields::QUANTA {
            record.note(json!({
                "threads_before_first_call": threads_before,
                "threads_after_first_call": threads_after_first,
                "threads_after_all_calls": platform::threads(),
            }));
        }
        out.push(record);
    }
    Ok(out)
}

/// D2: one reading of the pressure level by `sysctl` (`Ctl::new` once, then `value`), in µs per
/// reading; in a counting build, the global allocations per reading.
pub fn pressure<'a>(
    p: &ParamsReader,
    timing: &'a Timing,
    counting: bool,
) -> Result<Vec<(Record, Job<'a>)>, String> {
    let name = p.text(fields::D2_SYSCTL_NAME)?.to_owned();
    let reads = p.count(fields::D2_COUNT_READS)?.max(1);
    let job: Job<'a> = Box::new(move |record, round| {
        let (ctl, value) = platform::open_sysctl(&name)?;
        if round == 0 {
            record.note(json!({ "name": name, "first_value": value }));
        }
        if counting {
            // Warm: the first readings may allocate once.
            for _ in 0..reads {
                black_box(ctl.value().ok());
            }
            let before = global::process_count();
            let (_, own) = global::thread_count(|| {
                for _ in 0..reads {
                    black_box(ctl.value().ok());
                }
            });
            let after = global::process_count();
            let count = own.or_else(|| after.zip(before).map(|(a, b)| a.since(&b)));
            if let Some(c) = count {
                if let Some(a) = c.allocations {
                    record.samples(
                        "allocations_per_read",
                        "allocations",
                        &[a as f64 / reads as f64],
                    );
                }
                if let Some(b) = c.bytes {
                    record.samples("bytes_per_read", fields::BYTES, &[b as f64 / reads as f64]);
                }
            }
            return Ok(());
        }
        let samples = split(timing.samples, timing.rounds, round);
        let mut step = || {
            black_box(ctl.value().ok());
            1
        };
        warm(timing.warmup, &mut step);
        let taken: Vec<(f64, u64)> = (0..samples)
            .map(|_| {
                let (ns, reads) = sample(timing.sample, &mut step);
                (ns / 1e3, reads)
            })
            .collect();
        record.timed_samples("us_per_read", "us", &taken, timing.clock_step_ns / 1e3);
        Ok(())
    });
    Ok(vec![(
        Record::new(fields::D2, fields::SYSCTL, json!({})),
        job,
    )])
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::Duration;

    /// D2's one case, for the control `name`, run once.
    fn run_d2(name: &str) -> Result<Record, String> {
        let params = json!({ "d2_sysctl_name": name, "d2_count_reads": 4 });
        let timing = Timing {
            samples: 1,
            rounds: 1,
            sample: Duration::from_millis(1),
            warmup: Duration::from_millis(1),
            clock_step_ns: 41.0,
        };
        let mut cases = pressure(&ParamsReader::new(&params), &timing, false)?;
        let (mut record, mut job) = cases.pop().ok_or("no case")?;
        job(&mut record, 0)?;
        Ok(record)
    }

    #[test]
    fn d2_reads_a_whole_number_or_refuses_like_the_check_before_the_measure() {
        // The default of the command's setting `T3DD_PREP_MEMOIRE_D2_SYSCTL_NAME` (the command
        // is another project, `bench/prep-memoire/src/main.rs`).
        let record = run_d2("kern.memorystatus_vm_pressure_level");
        assert!(record.is_ok(), "{:?}", record.err());
        // Its first value written as a number, as `--describe` writes it.
        let first = record.map(|r| r.to_json()["info"][0]["first_value"].clone());
        assert!(first.as_ref().is_ok_and(|v| v.is_u64()), "{first:?}");
        // A control that is text, which the check before the measure refuses too, and why.
        let refused = |e: &Result<_, String>| {
            e.as_ref()
                .err()
                .is_some_and(|m| m.contains("is not a whole number"))
        };
        let d2 = run_d2("kern.ostype").map(|_| ());
        assert!(refused(&d2), "{d2:?}");
        let check = platform::read_sysctl_whole("kern.ostype").map(|_| ());
        assert!(refused(&check), "{check:?}");
    }
}
