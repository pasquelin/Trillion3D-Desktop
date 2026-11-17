//! Part A: where the system runs a thread according to its class.
//!
//! No interface without a raw call gives the number of the current core, so the kind of core
//! is recognised by speed: each thread runs a kernel of floating multiply-adds that touches
//! no memory, in slices of a fixed wall time, and counts the iterations of each slice. A
//! slice is classed "performance" or "efficiency" by the nearest of two reference speeds
//! measured first: one thread alone in the interactive class, one thread alone in the
//! background class. A slice that lasted much longer than asked (the thread was taken off
//! its core) is counted as interrupted and not classed; its speed still counts in the
//! thread's speeds.
//!
//! Two kernels:
//! - `chain`, the demand's: one dependent chain (each result depends on the one before), so
//!   its speed follows the clock and the latency of one multiply-add;
//! - `throughput`: `lanes` independent multiply-adds per iteration, enough to fill every
//!   vector unit of a core, so its speed follows the clock and the number of units.
//!
//! `auto` calibrates the chain first and keeps it if its two references are apart by the
//! least separation; otherwise it calibrates the throughput kernel and keeps it if it
//! separates; otherwise the method is inoperative. Both calibrations are published.

use crate::args::Args;
use crate::platform::{self, Class};
use crate::stats::summary;
use serde_json::{Value, json};
use std::hint::black_box;
use std::sync::Barrier;
use std::time::{Duration, Instant};

/// The groups of threads of a mix, by name: frame threads alone, frame threads with service
/// threads in the utility class, and with service threads in the background class.
const MIXES: [&str; 3] = ["frame-alone", "mix-utility", "mix-background"];

/// What each thread computes.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Kernel {
    Chain,
    Throughput,
}

impl Kernel {
    fn name(self) -> &'static str {
        match self {
            Kernel::Chain => "chain",
            Kernel::Throughput => "throughput",
        }
    }

    fn named(name: &str) -> Result<Option<Kernel>, String> {
        match name {
            "chain" => Ok(Some(Kernel::Chain)),
            "throughput" => Ok(Some(Kernel::Throughput)),
            "auto" => Ok(None),
            other => Err(format!(
                "unknown kernel '{other}'; known: chain, throughput, auto"
            )),
        }
    }
}

/// Independent multiply-adds per iteration of the throughput kernel: sixteen vectors of four,
/// held in registers (a core of the reference machine has 32 vector registers), enough to keep
/// every vector unit of a core busy whatever its latency. Part of the kernel's definition,
/// published in the result.
const LANES: usize = 64;

/// How each thread spins.
#[derive(Clone, Copy)]
struct Shape {
    kernel: Kernel,
    warmup: Duration,
    measure: Duration,
    slice: Duration,
    /// Multiply-adds between two reads of the clock.
    chunk: u64,
    /// A slice longer than this many times the asked duration is interrupted.
    interrupt_factor: f64,
}

/// One thread of a group: its role, the class asked, and what it measured.
struct ThreadRun {
    role: &'static str,
    class: Class,
    posed: Value,
    class_at_start: &'static str,
    class_at_end: &'static str,
    /// Each slice: iterations, then wall nanoseconds.
    slices: Vec<(u64, u64)>,
}

/// The two reference speeds, in iterations per second.
#[derive(Clone, Copy)]
struct References {
    performance: f64,
    efficiency: f64,
    source: &'static str,
}

impl References {
    fn is_performance(&self, rate: f64) -> bool {
        (rate - self.performance).abs() < (rate - self.efficiency).abs()
    }
}

pub fn run(args: &mut Args) -> Result<Value, String> {
    let modes: Vec<String> = args.list("modes")?;
    let modes = modes
        .iter()
        .map(|m| Class::named(m))
        .collect::<Result<Vec<_>, _>>()?;
    let threads: Vec<usize> = args.list("threads")?;
    let mixes: Vec<String> = args.list("mixes")?;
    for mix in &mixes {
        if !MIXES.contains(&mix.as_str()) {
            return Err(format!("unknown mix '{mix}'; known: {}", MIXES.join(", ")));
        }
    }
    let frame_threads: usize = args.value("mix-frame-threads")?;
    let service_threads: usize = args.value("mix-service-threads")?;
    let asked_kernel = Kernel::named(&args.text("kernel")?)?;
    let shape = Shape {
        kernel: asked_kernel.unwrap_or(Kernel::Chain),
        warmup: Duration::from_millis(args.value("warmup-ms")?),
        measure: Duration::from_millis(args.value("measure-ms")?),
        slice: Duration::from_micros(args.value("slice-us")?),
        chunk: args.value("chunk")?,
        interrupt_factor: args.value("interrupt-factor")?,
    };
    if shape.chunk == 0 || shape.slice.is_zero() || shape.measure < shape.slice {
        return Err("chunk and slice must be positive, the measure at least a slice".into());
    }
    let pause = Duration::from_millis(args.value("pause-ms")?);
    let calibrate = args.flag("calibrate")?;
    let calibration_ms: u64 = args.value("calibration-ms")?;
    let least_separation: f64 = args.value("least-separation")?;
    let saturation_threads: usize = args.value("saturation-threads")?;
    let given = match args.optional("references") {
        None => None,
        Some(text) => {
            let pair: Vec<f64> = text
                .split(',')
                .map(|v| v.trim().parse::<f64>())
                .collect::<Result<_, _>>()
                .map_err(|_| format!("--references: cannot read '{text}'"))?;
            match pair.as_slice() {
                [p, e] => Some(References {
                    performance: *p,
                    efficiency: *e,
                    source: "given by the bench's command",
                }),
                _ => return Err("--references needs two speeds: performance,efficiency".into()),
            }
        }
    };

    let mut shape = shape;
    let mut calibrations = Vec::new();
    let mut references: Vec<References> = Vec::new();
    if calibrate {
        let kernels: &[Kernel] = match asked_kernel {
            Some(Kernel::Chain) => &[Kernel::Chain],
            Some(Kernel::Throughput) => &[Kernel::Throughput],
            None => &[Kernel::Chain, Kernel::Throughput],
        };
        // The demand's calibration (two lone threads) with each kernel, then, when asked, the
        // saturated one with the last kernel.
        let mut methods: Vec<(Kernel, usize)> = kernels.iter().map(|k| (*k, 0)).collect();
        if saturation_threads > 0
            && let Some(last) = kernels.last()
        {
            methods.push((*last, saturation_threads));
        }
        let mut kept = None;
        for (kernel, saturated) in methods {
            let calibration_shape = Shape {
                kernel,
                measure: Duration::from_millis(calibration_ms),
                ..shape
            };
            std::thread::sleep(pause);
            let (figures, p, e) = if saturated == 0 {
                calibrate_with(calibration_shape, pause)
            } else {
                calibrate_saturated(calibration_shape, saturated)
            };
            let separation = p / e;
            let operative = separation >= least_separation;
            calibrations.push(json!({
                "kernel": kernel.name(),
                "method": if saturated == 0 { "lone threads (the demand's)" } else { "saturated" },
                "figures": figures,
                "separation": separation,
                "least_separation": least_separation,
                "operative": operative,
            }));
            if operative {
                kept = Some((kernel, p, e));
                break;
            }
        }
        let Some((kernel, p, e)) = kept else {
            return Ok(json!({
                "calibrations": calibrations,
                "method_operative": false,
                "why": format!(
                    "no kernel tried separates the two reference speeds by {least_separation}: the method does not tell the cores apart; part A stops here"
                ),
                "runs": [],
            }));
        };
        shape.kernel = kernel;
        references.push(References {
            performance: p,
            efficiency: e,
            source: "this run's calibration",
        });
    } else if asked_kernel.is_none() {
        return Err("--kernel auto needs a calibration".into());
    }
    if let Some(given) = given {
        references.push(given);
    }
    if references.is_empty() {
        return Err("no reference speeds: calibrate, or give --references".into());
    }

    let mut runs = Vec::new();
    for &n in &threads {
        for &mode in &modes {
            std::thread::sleep(pause);
            let group = run_group(&[("thread", mode, n)], shape);
            runs.push(describe(mode.name(), n, &group, &references, &shape));
        }
    }
    for mix in &mixes {
        let groups: Vec<(&'static str, Class, usize)> = match mix.as_str() {
            "frame-alone" => vec![("frame", Class::Interactive, frame_threads)],
            "mix-utility" => vec![
                ("frame", Class::Interactive, frame_threads),
                ("service", Class::Utility, service_threads),
            ],
            _ => vec![
                ("frame", Class::Interactive, frame_threads),
                ("service", Class::Background, service_threads),
            ],
        };
        std::thread::sleep(pause);
        let group = run_group(&groups, shape);
        runs.push(describe(
            mix,
            frame_threads
                + if mix == "frame-alone" {
                    0
                } else {
                    service_threads
                },
            &group,
            &references,
            &shape,
        ));
    }
    Ok(json!({
        "calibrations": calibrations,
        "kernel_used": shape.kernel.name(),
        "throughput_lanes": LANES,
        "method_operative": true,
        "references": references.iter().map(|r| json!({
            "performance_iterations_per_second": r.performance,
            "efficiency_iterations_per_second": r.efficiency,
            "source": r.source,
        })).collect::<Vec<_>>(),
        "classification_rule": "a slice is classed by the nearer of the two reference speeds (absolute difference); a slice longer than interrupt_factor times the asked duration is interrupted and not classed",
        "process_class_of_main_thread": platform::read_class(),
        "runs": runs,
    }))
}

/// The two references with `shape`: their figures, then the median speed of each.
fn calibrate_with(shape: Shape, pause: Duration) -> (Value, f64, f64) {
    let fast = run_group(&[("reference", Class::Interactive, 1)], shape);
    std::thread::sleep(pause);
    let slow = run_group(&[("reference", Class::Background, 1)], shape);
    let mut fast_rates = uninterrupted_rates(&fast, &shape);
    let mut slow_rates = uninterrupted_rates(&slow, &shape);
    let (fast_summary, slow_summary) = (summary(&mut fast_rates), summary(&mut slow_rates));
    let p = fast_summary["p50"].as_f64().unwrap_or(f64::NAN);
    let e = slow_summary["p50"].as_f64().unwrap_or(f64::NAN);
    let read = |group: &[ThreadRun]| {
        group
            .first()
            .map_or(json!([]), |t| json!([t.class_at_start, t.class_at_end]))
    };
    let figures = json!({
        "performance_reference": {
            "class_asked": "interactive",
            "class_read": read(&fast),
            "iterations_per_second": fast_summary,
        },
        "efficiency_reference": {
            "class_asked": "background",
            "class_read": read(&slow),
            "iterations_per_second": slow_summary,
        },
    });
    (figures, p, e)
}

/// The saturated calibration: as many interactive threads as `threads` (every core of the
/// machine busy, so that each kind of core runs some), then the speeds of their slices split
/// in two groups by the cut that leaves the least spread within each (on the logarithm of the
/// speed); the median of the faster group is the performance reference, of the slower the
/// efficiency one. For a machine where a lone background thread does not stay on the
/// efficiency cores.
fn calibrate_saturated(shape: Shape, threads: usize) -> (Value, f64, f64) {
    let group = run_group(&[("reference", Class::Interactive, threads)], shape);
    let mut rates = uninterrupted_rates(&group, &shape);
    rates.sort_by(f64::total_cmp);
    let cut = two_groups(&rates);
    let (mut slower, mut faster) = (rates[..cut].to_vec(), rates[cut..].to_vec());
    let share = cut as f64 / rates.len().max(1) as f64;
    let (slow, fast) = (summary(&mut slower), summary(&mut faster));
    let p = fast["p50"].as_f64().unwrap_or(f64::NAN);
    let e = slow["p50"].as_f64().unwrap_or(f64::NAN);
    let figures = json!({
        "threads": threads,
        "classes_read_at_end": group.iter().map(|t| t.class_at_end).collect::<Vec<_>>(),
        "slower_group_share_of_slices": share,
        "performance_reference": { "iterations_per_second": fast },
        "efficiency_reference": { "iterations_per_second": slow },
    });
    (figures, p, e)
}

/// The cut of sorted values in two groups that leaves the least spread within each, on the
/// logarithm of the values: the index of the first value of the upper group.
fn two_groups(sorted: &[f64]) -> usize {
    let logs: Vec<f64> = sorted
        .iter()
        .map(|v| v.max(f64::MIN_POSITIVE).ln())
        .collect();
    let n = logs.len();
    if n < 2 {
        return n;
    }
    let total: f64 = logs.iter().sum();
    let total_squares: f64 = logs.iter().map(|v| v * v).sum();
    let (mut sum, mut squares) = (0.0, 0.0);
    let (mut best, mut best_cost) = (n, f64::INFINITY);
    for (k, v) in logs.iter().enumerate().take(n - 1) {
        sum += v;
        squares += v * v;
        let low = (k + 1) as f64;
        let high = (n - k - 1) as f64;
        let cost = (squares - sum * sum / low)
            + ((total_squares - squares) - (total - sum) * (total - sum) / high);
        if cost < best_cost {
            best_cost = cost;
            best = k + 1;
        }
    }
    best
}

/// Runs the groups together, every thread started at once, and returns every thread.
fn run_group(groups: &[(&'static str, Class, usize)], shape: Shape) -> Vec<ThreadRun> {
    let total: usize = groups.iter().map(|(_, _, n)| n).sum();
    let barrier = Barrier::new(total);
    std::thread::scope(|scope| {
        let handles: Vec<_> = groups
            .iter()
            .flat_map(|&(role, class, n)| std::iter::repeat_n((role, class), n))
            .map(|(role, class)| {
                let barrier = &barrier;
                scope.spawn(move || spin_thread(role, class, shape, barrier))
            })
            .collect();
        handles.into_iter().filter_map(|h| h.join().ok()).collect()
    })
}

fn spin_thread(role: &'static str, class: Class, shape: Shape, barrier: &Barrier) -> ThreadRun {
    let posed = platform::pose(class);
    let class_at_start = platform::read_class();
    // At most one slice per asked slice duration, plus the last.
    let capacity = (shape.measure.as_nanos() / shape.slice.as_nanos()) as usize + 2;
    let mut slices = Vec::with_capacity(capacity);
    let mut work = Work::new();
    barrier.wait();
    let warm = Instant::now();
    while warm.elapsed() < shape.warmup {
        let _slice = slice(&shape, &mut work);
    }
    let measured = Instant::now();
    while measured.elapsed() < shape.measure && slices.len() < capacity {
        slices.push(slice(&shape, &mut work));
    }
    black_box(&work);
    ThreadRun {
        role,
        class,
        posed,
        class_at_start,
        class_at_end: platform::read_class(),
        slices,
    }
}

/// The state a kernel carries from one slice to the next.
struct Work {
    multiplier: f64,
    addend: f64,
    chain: f64,
    lanes: [f32; LANES],
}

impl Work {
    fn new() -> Work {
        Work {
            multiplier: black_box(0.999_999),
            addend: black_box(1e-6),
            chain: black_box(0.5),
            lanes: black_box([0.5; LANES]),
        }
    }
}

/// One slice: iterations of the kernel, and the wall nanoseconds it took.
fn slice(shape: &Shape, work: &mut Work) -> (u64, u64) {
    let start = Instant::now();
    let mut iterations = 0;
    loop {
        match shape.kernel {
            Kernel::Chain => {
                let mut value = work.chain;
                for _ in 0..shape.chunk {
                    value = value.mul_add(work.multiplier, work.addend);
                }
                work.chain = black_box(value);
            }
            Kernel::Throughput => {
                // Single precision, as the vector units take four at a time.
                let (m, a) = (work.multiplier as f32, work.addend as f32);
                let mut lanes = work.lanes;
                for _ in 0..shape.chunk {
                    for lane in &mut lanes {
                        *lane = lane.mul_add(m, a);
                    }
                }
                work.lanes = black_box(lanes);
            }
        }
        iterations += shape.chunk;
        let elapsed = start.elapsed();
        if elapsed >= shape.slice {
            return (iterations, elapsed.as_nanos() as u64);
        }
    }
}

fn rate((iterations, nanoseconds): (u64, u64)) -> f64 {
    iterations as f64 * 1e9 / nanoseconds as f64
}

fn interrupted(slice: (u64, u64), shape: &Shape) -> bool {
    slice.1 as f64 > shape.interrupt_factor * shape.slice.as_nanos() as f64
}

fn uninterrupted_rates(group: &[ThreadRun], shape: &Shape) -> Vec<f64> {
    group
        .iter()
        .flat_map(|t| t.slices.iter())
        .filter(|s| !interrupted(**s, shape))
        .map(|s| rate(*s))
        .collect()
}

/// What one thread measured, against each set of references.
fn thread_figures(thread: &ThreadRun, references: &[References], shape: &Shape) -> Value {
    let mut rates: Vec<f64> = thread.slices.iter().map(|s| rate(*s)).collect();
    let interrupted_slices = thread
        .slices
        .iter()
        .filter(|s| interrupted(**s, shape))
        .count();
    let classed: Vec<Value> = references
        .iter()
        .map(|r| {
            let kinds: Vec<bool> = thread
                .slices
                .iter()
                .filter(|s| !interrupted(**s, shape))
                .map(|s| r.is_performance(rate(*s)))
                .collect();
            let performance = kinds.iter().filter(|p| **p).count();
            let migrations = kinds.windows(2).filter(|w| w[0] != w[1]).count();
            json!({
                "references": r.source,
                "classed_slices": kinds.len(),
                "performance_slices": performance,
                "performance_share": if kinds.is_empty() { Value::Null } else { json!(performance as f64 / kinds.len() as f64) },
                "apparent_migrations": migrations,
            })
        })
        .collect();
    json!({
        "role": thread.role,
        "class_asked": thread.class.name(),
        "posed": thread.posed,
        "class_read_at_start": thread.class_at_start,
        "class_read_at_end": thread.class_at_end,
        "slices": thread.slices.len(),
        "interrupted_slices": interrupted_slices,
        "slices_per_second": thread.slices.len() as f64 / shape.measure.as_secs_f64(),
        "iterations_per_second": summary(&mut rates),
        "classification": classed,
    })
}

/// A run of one mode at one thread count, or of a mix: every thread, then each role together.
fn describe(
    mode: &str,
    n: usize,
    group: &[ThreadRun],
    references: &[References],
    shape: &Shape,
) -> Value {
    let threads: Vec<Value> = group
        .iter()
        .map(|t| thread_figures(t, references, shape))
        .collect();
    let mut roles = serde_json::Map::new();
    let mut names: Vec<&str> = group.iter().map(|t| t.role).collect();
    names.dedup();
    for role in names {
        let members: Vec<&ThreadRun> = group.iter().filter(|t| t.role == role).collect();
        let mut pooled: Vec<f64> = members
            .iter()
            .flat_map(|t| t.slices.iter().map(|s| rate(*s)))
            .collect();
        let mut thread_p10: Vec<f64> = threads
            .iter()
            .filter(|t| t["role"] == role)
            .filter_map(|t| t["iterations_per_second"]["p10"].as_f64())
            .collect();
        let mut thread_p50: Vec<f64> = threads
            .iter()
            .filter(|t| t["role"] == role)
            .filter_map(|t| t["iterations_per_second"]["p50"].as_f64())
            .collect();
        let least_progress = members
            .iter()
            .map(|t| t.slices.len() as f64 / shape.measure.as_secs_f64())
            .fold(f64::INFINITY, f64::min);
        let shares: Vec<Value> = references
            .iter()
            .map(|r| {
                let kinds: Vec<bool> = members
                    .iter()
                    .flat_map(|t| t.slices.iter())
                    .filter(|s| !interrupted(**s, shape))
                    .map(|s| r.is_performance(rate(*s)))
                    .collect();
                let performance = kinds.iter().filter(|p| **p).count();
                json!({
                    "references": r.source,
                    "classed_slices": kinds.len(),
                    "performance_share": if kinds.is_empty() { Value::Null } else { json!(performance as f64 / kinds.len() as f64) },
                    "pooled_median_is_performance": summary(&mut pooled.clone())["p50"].as_f64().map(|m| r.is_performance(m)),
                })
            })
            .collect();
        let classes_at_end: Vec<&str> = members.iter().map(|t| t.class_at_end).collect();
        roles.insert(
            role.to_owned(),
            json!({
                "threads": members.len(),
                "pooled_iterations_per_second": summary(&mut pooled),
                "thread_p10_iterations_per_second": summary(&mut thread_p10),
                "thread_p50_iterations_per_second": summary(&mut thread_p50),
                "least_slices_per_second": least_progress,
                "classes_read_at_end": classes_at_end,
                "classification": shares,
            }),
        );
    }
    json!({
        "mode": mode,
        "threads": n,
        "roles": roles,
        "per_thread": threads,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_nearer_reference_classes_a_slice() {
        let r = References {
            performance: 100.0,
            efficiency: 60.0,
            source: "test",
        };
        assert!(r.is_performance(90.0));
        assert!(r.is_performance(81.0));
        assert!(!r.is_performance(79.0));
        assert!(!r.is_performance(10.0));
    }

    #[test]
    fn two_groups_are_found() {
        let values = [1.0, 1.1, 0.9, 1.05, 3.0, 3.1, 2.9];
        let mut sorted = values.to_vec();
        sorted.sort_by(f64::total_cmp);
        assert_eq!(two_groups(&sorted), 4);
        assert_eq!(two_groups(&[1.0]), 1);
    }

    #[test]
    fn a_long_slice_is_interrupted() {
        let shape = Shape {
            kernel: Kernel::Chain,
            warmup: Duration::ZERO,
            measure: Duration::from_millis(1),
            slice: Duration::from_micros(200),
            chunk: 1,
            interrupt_factor: 2.0,
        };
        assert!(!interrupted((10, 399_000), &shape));
        assert!(interrupted((10, 401_000), &shape));
        assert_eq!(rate((200, 200_000)), 1e6);
    }

    #[test]
    fn a_short_group_runs_and_reads_its_classes() {
        let shape = Shape {
            kernel: Kernel::Throughput,
            warmup: Duration::from_millis(1),
            measure: Duration::from_millis(5),
            slice: Duration::from_micros(200),
            chunk: 64,
            interrupt_factor: 2.0,
        };
        let group = run_group(
            &[
                ("frame", Class::Interactive, 2),
                ("service", Class::Utility, 1),
            ],
            shape,
        );
        assert_eq!(group.len(), 3);
        assert!(group.iter().all(|t| !t.slices.is_empty()));
        assert_eq!(group[0].class_at_end, "interactive");
        assert_eq!(group[2].class_at_end, "utility");
    }
}
