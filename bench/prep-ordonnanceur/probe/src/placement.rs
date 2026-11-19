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
//! separates; otherwise the method is inoperative. Both calibrations are published. When the
//! bench's command gives references (E2: those of the main result), a calibration of the day
//! that does not separate is published as such and the series run against the references
//! given.
//!
//! The series of the modes run in an order drawn from the seed the command gives. When asked,
//! each mix runs next to a run of its frame threads alone (`frame-alone`), which the rule reads
//! it against; whether that run comes before or after the mix is drawn, once per mix, from a
//! sequence of its own derived from the same seed.

use crate::args::Args;
use crate::order;
use crate::platform::{self, Class};
use crate::stats::{clock_step, quantile, summary, to_u64};
use crate::throttle;
use serde_json::{Value, json};
use std::hint::black_box;
use std::sync::Barrier;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// The mixes, by name: frame threads with service threads in the utility class, and with
/// service threads in the background class.
const MIXES: [&str; 2] = ["mix-utility", "mix-background"];
/// The run of the frame threads alone next to a mix, against which the mix is read.
const FRAME_ALONE: &str = "frame-alone";
/// The role of the frame threads of a mix.
const FRAME: &str = "frame";
/// What the seed of the order is mixed with (exclusive or) to seed the sides of the frame-alone
/// runs: a sequence apart from the shuffle of the modes. Any number but zero would do; part of
/// what the order is, not a setting (README.md, « Ce qui n'est pas un réglage »).
const SIDES_SEED: u64 = 0x5DE5_0FA1_0E5E_5EED;

/// The service series of the calm remeasure (`ordonnanceur.md` §3.25 point 1): the frame threads
/// compute images at a pace, the service threads beside them in a class: by name, the class
/// posed first, and whether it switches (`idle` while an image computes, `economy` otherwise).
const SERVICE_KINDS: [(&str, Class, bool); 3] = [
    ("economy", Class::Utility, false),
    ("idle", Class::Background, false),
    ("idle-while-imaging", Class::Utility, true),
];

/// The service series asked: which, and the pace of the images.
struct ServiceSeries {
    kinds: Vec<String>,
    imaging: Imaging,
}

impl ServiceSeries {
    /// The series of `--service-series`, when given, with `--image-period-us` and
    /// `--imaging-share` (the part of a period an image computes).
    fn read(args: &mut Args) -> Result<Option<ServiceSeries>, String> {
        let Some(kinds) = args.optional_list::<String>("service-series")? else {
            return Ok(None);
        };
        for kind in &kinds {
            if !SERVICE_KINDS.iter().any(|(name, _, _)| name == kind) {
                return Err(format!("unknown service series '{kind}'"));
            }
        }
        let period = Duration::from_micros(args.value("image-period-us")?);
        let share: f64 = args.value("imaging-share")?;
        if period.is_zero() || !(share > 0.0 && share < 1.0) {
            return Err("--image-period-us must be positive, --imaging-share within (0, 1)".into());
        }
        Ok(Some(ServiceSeries {
            kinds,
            imaging: Imaging {
                period,
                busy: period.mul_f64(share),
            },
        }))
    }
}

/// Whether the next frame-alone run comes after its mix: the next draw of the sequence of the
/// sides (seeded by the seed of the order mixed with [`SIDES_SEED`]), its top bit.
fn frame_alone_after(sides: &mut u64) -> bool {
    order::next(sides) >> 63 == 1
}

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
/// held in registers (a core of the measuring machine has 32 vector registers), enough to keep
/// every vector unit of a core busy whatever its latency. Part of the kernel's definition,
/// published in the result.
const LANES: usize = 64;

/// The dependent chain of multiply-adds: its factor, its addend and its start. They define the
/// chain kernel of part A and the load of B4 (`wake::burn`), not settings (README.md, « Ce qui
/// n'est pas un réglage »).
pub const CHAIN_MULTIPLIER: f64 = 0.999_999;
pub const CHAIN_ADDEND: f64 = 1e-6;
pub const CHAIN_START: f64 = 0.5;

/// `iterations` steps of the chain from `value`: each result depends on the one before.
pub fn chain(mut value: f64, multiplier: f64, addend: f64, iterations: u64) -> f64 {
    for _ in 0..iterations {
        value = value.mul_add(multiplier, addend);
    }
    value
}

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
    /// A switching service thread (`Pace::Service`): the classes it posed during the measure,
    /// and the poses that failed, warm-up included.
    class_switches: u64,
    switch_failures: usize,
    /// The duration of each switch of the measure (a pose), in nanoseconds.
    switch_costs_ns: Vec<f64>,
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
    let beside_mixes = args.flag("frame-alone-beside-mixes")?;
    let frame_threads: usize = args.value("mix-frame-threads")?;
    let service_threads: usize = args.value("mix-service-threads")?;
    let asked_kernel = Kernel::named(&args.text("kernel")?)?;
    let mut shape = Shape {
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
    if shape.interrupt_factor <= 1.0 {
        return Err(
            "--interrupt-factor must be above 1: at 1 or less, a slice of the asked duration is interrupted"
                .into(),
        );
    }
    let pause = Duration::from_millis(args.value("pause-ms")?);
    let service_series = ServiceSeries::read(args)?;
    let probe_settings = throttle::Settings::read(args)?;
    let probe_given = throttle::given(args)?;
    let probe_speeds = throttle::speeds(args)?;
    let calibrate = args.flag("calibrate")?;
    let calibration_ms: u64 = args.value("calibration-ms")?;
    let least_separation: f64 = args.value("least-separation")?;
    let saturation_threads: usize = args.value("saturation-threads")?;
    let seed: u64 = args.value("seed")?;
    // The step of the clock, read once: a gap of speed under what it lets one read is no gap.
    let clock_step = clock_step();
    let given = match args.optional_list::<f64>("references")?.as_deref() {
        None => None,
        Some(&[performance, efficiency]) => Some(References {
            performance,
            efficiency,
            source: "given by the bench's command",
        }),
        Some(_) => return Err("--references needs two speeds: performance,efficiency".into()),
    };
    if given.is_some() && asked_kernel.is_none() {
        return Err("--references needs the kernel they were measured with, not auto".into());
    }

    let mut calibrations = Vec::new();
    let mut references: Vec<References> = Vec::new();
    // Whether this run's calibration separates the references (none asked: null), and why not.
    let mut calibration = json!({ "operative": null, "why": null });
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
        let not_separated = format!(
            "no kernel tried separates the two reference speeds by {least_separation}: the method does not tell the cores apart"
        );
        match kept {
            Some((kernel, p, e)) => {
                shape.kernel = kernel;
                references.push(References {
                    performance: p,
                    efficiency: e,
                    source: "this run's calibration",
                });
                calibration["operative"] = json!(true);
            }
            // The references given still class the slices (E2): the series run, and the
            // result says the calibration of the day did not separate.
            None if given.is_some() => {
                calibration = json!({
                    "operative": false,
                    "why": format!("{not_separated}; the series are classed by the references given only"),
                });
            }
            None => {
                let why = format!("{not_separated}; part A stops here");
                return Ok(json!({
                    "calibrations": calibrations,
                    "calibration": { "operative": false, "why": why },
                    "method_operative": false,
                    "why": why,
                    "runs": [],
                }));
            }
        }
    } else if asked_kernel.is_none() {
        return Err("--kernel auto needs a calibration".into());
    }
    if let Some(given) = given {
        references.push(given);
    }
    if references.is_empty() {
        return Err("no reference speeds: calibrate, or give --references".into());
    }

    // Every mode at every thread count, in the order drawn from the seed.
    let mut series: Vec<(usize, Class)> = threads
        .iter()
        .flat_map(|&n| modes.iter().map(move |&mode| (n, mode)))
        .collect();
    order::shuffle(&mut series, seed);
    let mut runs = Vec::new();
    for (n, mode) in series {
        std::thread::sleep(pause);
        let group = run_group(&[("thread", mode, n)], shape);
        runs.push(describe(mode.name(), n, &group, &references, &shape));
    }
    // The side of each mix's frame-alone run: one draw per mix, only when that run is asked,
    // from a sequence of its own, apart from the order of the modes.
    let mut sides = seed ^ SIDES_SEED;
    let mut mix_order = Vec::new();
    for mix in &mixes {
        let alone_after = beside_mixes && frame_alone_after(&mut sides);
        let service = match mix.as_str() {
            "mix-utility" => Class::Utility,
            _ => Class::Background,
        };
        let mut steps = vec![(mix.as_str(), true)];
        if beside_mixes {
            steps.insert(usize::from(alone_after), (FRAME_ALONE, false));
        }
        for (mode, with_service) in steps {
            let mut groups = vec![(FRAME, Class::Interactive, frame_threads)];
            if with_service {
                groups.push(("service", service, service_threads));
            }
            std::thread::sleep(pause);
            let group = run_group(&groups, shape);
            let asked: usize = groups.iter().map(|(_, _, n)| n).sum();
            let mut run = describe(mode, asked, &group, &references, &shape);
            if !with_service {
                run["beside"] = json!(mix);
                run["side"] = json!(if alone_after { "after" } else { "before" });
            }
            mix_order.push(mode);
            runs.push(run);
        }
    }
    // The service series, in an order drawn from the seed.
    let mut service_order = Vec::new();
    if let Some(series) = &service_series {
        let mut kinds: Vec<&(&str, Class, bool)> = SERVICE_KINDS
            .iter()
            .filter(|(name, _, _)| series.kinds.iter().any(|k| k == name))
            .collect();
        order::shuffle(&mut kinds, seed);
        for &&(name, class, switching) in &kinds {
            let groups = [
                (FRAME, Class::Interactive, frame_threads, Pace::Frame),
                (
                    "service",
                    class,
                    service_threads,
                    Pace::Service { switching },
                ),
            ];
            std::thread::sleep(pause);
            let ran = run_paced(&groups, Some(series.imaging), shape);
            let mut run = describe(
                &format!("service-{name}"),
                frame_threads + service_threads,
                &ran.threads,
                &references,
                &shape,
            );
            // The conductor's failed pose counts with those of the threads it paces.
            if let Some(failures) = ran.conductor_failures {
                run["conductor_pose_failures"] = json!(failures);
                run["pose_failures"] = json!(pose_failures(ran.threads.iter()) + failures);
            }
            // The images the conductor skipped, late: published, read by no rule.
            run["conductor_images_skipped"] = json!(ran.images_skipped);
            // The share of the measure each frame thread computed, measured, beside the share
            // asked: a slice that would end past an image is not begun.
            let measure_ns = shape.measure.as_secs_f64() * 1e9;
            let mut computed: Vec<f64> = ran
                .threads
                .iter()
                .filter(|t| t.role == FRAME)
                .map(|t| t.slices.iter().map(|s| s.1 as f64).sum::<f64>() / measure_ns)
                .collect();
            run["frame_share_of_the_period_computed"] = json!({
                "asked": series.imaging.busy.as_secs_f64() / series.imaging.period.as_secs_f64(),
                "measured_by_frame_thread": summary(&mut computed),
            });
            run["service_series"] = json!(name);
            service_order.push(name);
            runs.push(run);
        }
    }
    let speed_probe = probe_settings.map(|s| {
        throttle::play(
            &s,
            probe_speeds.as_ref(),
            probe_given.as_ref(),
            &[throttle::Phase::AsIs],
        )
    });
    Ok(json!({
        "service_series": service_series.as_ref().map(|s| json!({
            "kinds": s.kinds,
            "order": service_order,
            "period_us": to_u64(s.imaging.period.as_micros()),
            "imaging_us": to_u64(s.imaging.busy.as_micros()),
            "reading": "a conductor thread raises the atomic flag « an image computes » at the start of each period and lowers it after imaging_us, the end of the computing part published as it raises it; the frame threads compute while it is up, beginning no slice that would end past that end, and sleep until the next image otherwise; the service threads spin all the time, each slice a task taken: economy in the utility class, idle in the background class, idle-while-imaging posing at each take the background class if an image computes and the utility class otherwise, only when its class must change (each switch timed, class_switch_cost_ns, and counted, class_switches_per_second; a failed one a failed pose)",
        })),
        "speed_probe": speed_probe,
        "clock_step": clock_step,
        // The asked duration of a slice: with the step, what turns a speed into steps of the clock.
        "slice_us": to_u64(shape.slice.as_micros()),
        // The slice in steps of the clock: what one step weighs in a slice, the resolution of a speed.
        "slice_in_clock_steps": clock_step["step_ns"].as_f64().map(|step| shape.slice.as_secs_f64() * 1e9 / step),
        "calibrations": calibrations,
        "calibration": calibration,
        "kernel_used": shape.kernel.name(),
        "throughput_lanes": LANES,
        "chain": { "multiplier": CHAIN_MULTIPLIER, "addend": CHAIN_ADDEND, "start": CHAIN_START },
        "order_seed": seed,
        "order": "the series of the modes in the order they ran (drawn from the seed), then the mixes in the order asked, each with its frame-alone run (beside) before or after it, the side drawn once per mix from a sequence of its own derived from the seed",
        "mix_order": mix_order,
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
    // `summary` sorts the rates, which the medians read.
    let (fast_summary, slow_summary) = (summary(&mut fast_rates), summary(&mut slow_rates));
    let (p, e) = (quantile(&fast_rates, 0.5), quantile(&slow_rates, 0.5));
    let read = |group: &[ThreadRun]| {
        group
            .first()
            .map_or(json!([]), |t| json!([t.class_at_start, t.class_at_end]))
    };
    let figures = json!({
        "pose_failures": platform::pose_failures(fast.iter().chain(&slow).map(|t| &t.posed)),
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
    let share = cut as f64 / rates.len().max(1) as f64;
    let (slower, faster) = rates.split_at_mut(cut);
    let (slow, fast) = (summary(slower), summary(faster));
    let (p, e) = (quantile(faster, 0.5), quantile(slower, 0.5));
    let figures = json!({
        "threads": threads,
        "pose_failures": platform::pose_failures(group.iter().map(|t| &t.posed)),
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

/// How a thread of a group spends its time.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Pace {
    /// It spins without a pause (the modes and the mixes).
    Free,
    /// A frame thread of the service series: it computes while the conductor says an image
    /// computes, and sleeps until the next image otherwise.
    Frame,
    /// A service thread of the service series: it spins all the time (each slice a task taken);
    /// when `switching`, at each take it poses `idle` (background) if an image computes and
    /// `economy` (utility) otherwise, only when its class must change.
    Service { switching: bool },
}

/// The pace of the images of the service series: a period, the first `busy` of which an image
/// computes.
#[derive(Clone, Copy)]
struct Imaging {
    period: Duration,
    busy: Duration,
}

impl Imaging {
    /// Where `elapsed` falls in its period.
    fn phase(&self, elapsed: Duration) -> Duration {
        let period = self.period.as_nanos().max(1);
        Duration::from_nanos(to_u64(elapsed.as_nanos() % period))
    }

    /// A conductor woken `late` after the start of an image: the periods it moves on to reach
    /// the last start passed (the images of those periods missed), and whether that image is
    /// missed too (late on its start by at least its busy part; otherwise it is raised, shortened).
    fn behind(&self, late: Duration) -> (u32, bool) {
        let passed = late.as_nanos() / self.period.as_nanos().max(1);
        let on_the_last =
            late.saturating_sub(self.period * u32::try_from(passed).unwrap_or(u32::MAX));
        (
            u32::try_from(passed).unwrap_or(u32::MAX),
            on_the_last >= self.busy,
        )
    }
}

/// What a paced thread shares: the origin of time, the pace of the images, and the conductor's
/// flag « an image computes ».
#[derive(Clone, Copy)]
struct Paced<'a> {
    origin: Instant,
    imaging: Option<Imaging>,
    image_in_flight: &'a AtomicBool,
    /// When the computing part of the image in flight ends, in ns from `origin`: written by the
    /// conductor as it raises the flag.
    image_ends_ns: &'a AtomicU64,
}

/// Whether a slice of `slice_ns` begun `now_ns` from the origin ends by `ends_ns`, the end of the
/// image's computing part: a frame thread begins only a slice that does.
fn slice_fits(now_ns: u64, slice_ns: u64, ends_ns: u64) -> bool {
    now_ns.saturating_add(slice_ns) <= ends_ns
}

/// How long a frame thread whose slice does not fit sleeps: until the start of the next image,
/// told by the end published (`ends_ns` + the idle part of a period); nothing when that start
/// has passed (the flag of an image still up in the next period: the thread then waits as out of
/// an image, [`out_of_an_image`], rather than sleep through the next one).
fn until_the_next_image(now_ns: u64, ends_ns: u64, imaging: Imaging) -> Duration {
    let idle = to_u64(imaging.period.saturating_sub(imaging.busy).as_nanos());
    Duration::from_nanos(ends_ns.saturating_add(idle).saturating_sub(now_ns))
}

/// How a frame thread waits with no slice to begin.
#[derive(Debug, PartialEq)]
enum Wait {
    /// In the computing part of a period, the conductor's flag not yet right: a spin, so as to
    /// begin as soon as it is.
    Spin,
    /// In the idle part: a sleep until the next period starts.
    Sleep(Duration),
}

impl Wait {
    fn take(self) {
        match self {
            Wait::Spin => std::hint::spin_loop(),
            Wait::Sleep(d) => std::thread::sleep(d),
        }
    }
}

/// How a frame thread waits out of an image, `elapsed` from the origin: a spin in the computing
/// part of the period (the conductor's flag late), a sleep to the next period in its idle part.
/// The one rule of the flag down and of the flag of an image still up in the next period: in the
/// latter, a late conductor costs the service threads no core in the idle part.
fn out_of_an_image(imaging: Imaging, elapsed: Duration) -> Wait {
    let into = imaging.phase(elapsed);
    if into < imaging.busy {
        Wait::Spin
    } else {
        Wait::Sleep(imaging.period.saturating_sub(into))
    }
}

/// What a frame thread does before a slice, `now` from the origin, the conductor's flag `up`
/// (and then the end it published, `ends_ns`): `None`, it begins a slice, one that fits in the
/// image; otherwise how it waits. A slice that does not fit: a sleep until the next image told by
/// the end published ([`until_the_next_image`]); that image already started (the flag late to
/// fall), or the flag down, as out of an image ([`out_of_an_image`]). Without images (no
/// conductor, never the case of a frame thread), a spin.
fn frame_step(
    up: bool,
    now: Duration,
    ends_ns: u64,
    slice_ns: u64,
    imaging: Option<Imaging>,
) -> Option<Wait> {
    let now_ns = to_u64(now.as_nanos());
    if up && slice_fits(now_ns, slice_ns, ends_ns) {
        return None;
    }
    let Some(imaging) = imaging else {
        return Some(Wait::Spin);
    };
    if up {
        let wait = until_the_next_image(now_ns, ends_ns, imaging);
        if !wait.is_zero() {
            return Some(Wait::Sleep(wait));
        }
    }
    Some(out_of_an_image(imaging, now))
}

/// What runs a group: each part a role, a class, a number of threads and a pace.
type Groups<'a> = &'a [(&'static str, Class, usize, Pace)];

/// Runs the groups together, every thread started at once, and returns every thread.
fn run_group(groups: &[(&'static str, Class, usize)], shape: Shape) -> Vec<ThreadRun> {
    let free: Vec<_> = groups
        .iter()
        .map(|&(role, class, n)| (role, class, n, Pace::Free))
        .collect();
    run_paced(&free, None, shape).threads
}

/// What a group gave: every thread, and, paced, the failed pose of its conductor (0 or 1; a
/// conductor lost counts as one) and the images it skipped, late.
struct Ran {
    threads: Vec<ThreadRun>,
    conductor_failures: Option<usize>,
    images_skipped: Option<u64>,
}

/// [`run_group`], each part at its pace; with `imaging`, a conductor thread raises the flag « an
/// image computes » at the start of each period and lowers it after its busy part, until every
/// thread of the group is done.
fn run_paced(groups: Groups<'_>, imaging: Option<Imaging>, shape: Shape) -> Ran {
    let total: usize = groups.iter().map(|(_, _, n, _)| n).sum();
    let barrier = Barrier::new(total);
    let image_in_flight = AtomicBool::new(false);
    let image_ends_ns = AtomicU64::new(0);
    let stop = AtomicBool::new(false);
    let paced = Paced {
        origin: Instant::now(),
        imaging,
        image_in_flight: &image_in_flight,
        image_ends_ns: &image_ends_ns,
    };
    std::thread::scope(|scope| {
        let conductor = imaging.map(|pace| {
            let (flag, ends, stop) = (&image_in_flight, &image_ends_ns, &stop);
            scope.spawn(move || {
                let posed = platform::pose(Class::Interactive);
                let mut start = paced.origin;
                let mut skipped = 0_u64;
                while !stop.load(Ordering::Acquire) {
                    std::thread::sleep(start.saturating_duration_since(Instant::now()));
                    // Late (taken off its core): on to the last start passed, the images of the
                    // periods before it skipped; that one skipped too if late on it past its busy
                    // part (none of no length), otherwise raised, shortened. Each skip counted.
                    let late = Instant::now().saturating_duration_since(start);
                    let (passed, missed) = pace.behind(late);
                    start += pace.period * passed;
                    skipped += u64::from(passed) + u64::from(missed);
                    if missed {
                        start += pace.period;
                        continue;
                    }
                    // The end of this image's computing part, published before the flag.
                    let busy_end = start + pace.busy;
                    let ends_at = busy_end.saturating_duration_since(paced.origin);
                    ends.store(to_u64(ends_at.as_nanos()), Ordering::Release);
                    flag.store(true, Ordering::Release);
                    std::thread::sleep(busy_end.saturating_duration_since(Instant::now()));
                    flag.store(false, Ordering::Release);
                    start += pace.period;
                }
                (platform::pose_failed(&posed), skipped)
            })
        });
        let handles: Vec<_> = groups
            .iter()
            .flat_map(|&(role, class, n, pace)| std::iter::repeat_n((role, class, pace), n))
            .map(|(role, class, pace)| {
                let barrier = &barrier;
                scope.spawn(move || spin_thread(role, class, pace, paced, shape, barrier))
            })
            .collect();
        let threads = handles.into_iter().filter_map(|h| h.join().ok()).collect();
        stop.store(true, Ordering::Release);
        // A conductor lost: its pose failed, its skips unknown.
        let conductor = conductor.map(|c| c.join().map_or((true, None), |(f, s)| (f, Some(s))));
        Ran {
            threads,
            conductor_failures: conductor.map(|(failed, _)| usize::from(failed)),
            images_skipped: conductor.and_then(|(_, skipped)| skipped),
        }
    })
}

/// What a switching service thread counts: its class now, the switches and their failures, and
/// the duration of each switch (a pose) while `timing`.
struct Switching {
    current: Class,
    switches: u64,
    failures: usize,
    costs_ns: Vec<f64>,
}

/// What a thread at `pace` does before its next slice: whether it runs one. A frame thread out
/// of an image sleeps until the next one; the conductor late, it spins in the computing part and
/// sleeps in the idle part ([`out_of_an_image`]); what it does is [`frame_step`]'s. A switching
/// service thread poses the class the flag says, when it must change.
fn before_slice(
    pace: Pace,
    paced: Paced<'_>,
    slice_ns: u64,
    switching: &mut Switching,
    timing: bool,
) -> bool {
    // Only a paced thread reads the conductor's flag: a free one adds nothing to its slices.
    let in_flight = || paced.image_in_flight.load(Ordering::Acquire);
    match pace {
        Pace::Free | Pace::Service { switching: false } => true,
        Pace::Frame => {
            let up = in_flight();
            let now = paced.origin.elapsed();
            // The end published is read only while an image computes.
            let ends = if up {
                paced.image_ends_ns.load(Ordering::Acquire)
            } else {
                0
            };
            match frame_step(up, now, ends, slice_ns, paced.imaging) {
                None => true,
                Some(wait) => {
                    wait.take();
                    false
                }
            }
        }
        Pace::Service { switching: true } => {
            let wanted = if in_flight() {
                Class::Background
            } else {
                Class::Utility
            };
            if wanted != switching.current {
                // The call to the system alone is timed; nothing is built around it.
                let (took, failed) = platform::pose_timed(wanted);
                switching.failures += usize::from(failed);
                switching.current = wanted;
                if timing {
                    switching.switches += 1;
                    switching.costs_ns.push(took as f64);
                }
            }
            true
        }
    }
}

fn spin_thread(
    role: &'static str,
    class: Class,
    pace: Pace,
    paced: Paced<'_>,
    shape: Shape,
    barrier: &Barrier,
) -> ThreadRun {
    let posed = platform::pose(class);
    let class_at_start = platform::read_class();
    // At most one slice per asked slice duration, plus the last.
    let capacity = usize::try_from(shape.measure.as_nanos() / shape.slice.as_nanos())
        .unwrap_or(usize::MAX)
        .saturating_add(2);
    let mut slices = Vec::with_capacity(capacity);
    let mut work = Work::new();
    // A switching service thread: at most two switches a period of the measure, and two more;
    // no other thread switches.
    let switch_room = match (pace, paced.imaging) {
        (Pace::Service { switching: true }, Some(i)) => {
            usize::try_from(shape.measure.as_nanos() / i.period.as_nanos().max(1))
                .unwrap_or(usize::MAX)
                .saturating_mul(2)
                .saturating_add(2)
        }
        _ => 0,
    };
    let mut switching = Switching {
        current: class,
        switches: 0,
        failures: 0,
        costs_ns: Vec::with_capacity(switch_room),
    };
    // The asked slice in ns, converted once: a frame thread begins only a slice that fits.
    let slice_ns = to_u64(shape.slice.as_nanos());
    barrier.wait();
    let warm = Instant::now();
    while warm.elapsed() < shape.warmup {
        if before_slice(pace, paced, slice_ns, &mut switching, false) {
            let _slice = slice(&shape, &mut work);
        }
    }
    let measured = Instant::now();
    while measured.elapsed() < shape.measure && slices.len() < capacity {
        if before_slice(pace, paced, slice_ns, &mut switching, true) {
            slices.push(slice(&shape, &mut work));
        }
    }
    black_box(&work);
    ThreadRun {
        role,
        class,
        posed,
        class_at_start,
        class_at_end: platform::read_class(),
        slices,
        class_switches: switching.switches,
        switch_failures: switching.failures,
        switch_costs_ns: switching.costs_ns,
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
            multiplier: black_box(CHAIN_MULTIPLIER),
            addend: black_box(CHAIN_ADDEND),
            chain: black_box(CHAIN_START),
            // Single precision, as the throughput kernel takes them.
            lanes: black_box([CHAIN_START as f32; LANES]),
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
                let value = chain(work.chain, work.multiplier, work.addend, shape.chunk);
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
            return (iterations, to_u64(elapsed.as_nanos()));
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

/// The kind of each uninterrupted slice by `references`, in order: performance or not.
fn classify<'a>(
    slices: impl Iterator<Item = &'a (u64, u64)>,
    references: &References,
    shape: &Shape,
) -> Vec<bool> {
    slices
        .filter(|s| !interrupted(**s, shape))
        .map(|s| references.is_performance(rate(*s)))
        .collect()
}

/// The slices classed performance, and their share of the classed ones (none: null).
fn performance_share(kinds: &[bool]) -> (usize, Value) {
    let performance = kinds.iter().filter(|p| **p).count();
    let share = if kinds.is_empty() {
        Value::Null
    } else {
        json!(performance as f64 / kinds.len() as f64)
    };
    (performance, share)
}

/// What one thread measured, against each set of references, then its p10 and median speeds
/// (none: not a number).
fn thread_figures(
    thread: &ThreadRun,
    references: &[References],
    shape: &Shape,
) -> (Value, f64, f64) {
    let mut rates: Vec<f64> = thread.slices.iter().map(|s| rate(*s)).collect();
    // `summary` sorts the rates, which the two quantiles read.
    let speeds = summary(&mut rates);
    let (p10, p50) = (quantile(&rates, 0.10), quantile(&rates, 0.50));
    let interrupted_slices = thread
        .slices
        .iter()
        .filter(|s| interrupted(**s, shape))
        .count();
    let classed: Vec<Value> = references
        .iter()
        .map(|r| {
            let kinds = classify(thread.slices.iter(), r, shape);
            let (performance, share) = performance_share(&kinds);
            let migrations = kinds.windows(2).filter(|w| w[0] != w[1]).count();
            json!({
                "references": r.source,
                "classed_slices": kinds.len(),
                "performance_slices": performance,
                "performance_share": share,
                "apparent_migrations": migrations,
            })
        })
        .collect();
    let figures = json!({
        "role": thread.role,
        "class_asked": thread.class.name(),
        "posed": thread.posed,
        "class_read_at_start": thread.class_at_start,
        "class_read_at_end": thread.class_at_end,
        "slices": thread.slices.len(),
        "interrupted_slices": interrupted_slices,
        "slices_per_second": thread.slices.len() as f64 / shape.measure.as_secs_f64(),
        "iterations_per_second": speeds,
        "classification": classed,
    });
    (figures, p10, p50)
}

/// The failed poses of `threads`: at their start, and of a switching service thread's later
/// classes.
fn pose_failures<'a>(threads: impl Iterator<Item = &'a ThreadRun> + Clone) -> usize {
    platform::pose_failures(threads.clone().map(|t| &t.posed))
        + threads.map(|t| t.switch_failures).sum::<usize>()
}

/// A run of one mode at one thread count, or of a mix: every thread, then each role together.
fn describe(
    mode: &str,
    n: usize,
    group: &[ThreadRun],
    references: &[References],
    shape: &Shape,
) -> Value {
    let figures: Vec<(Value, f64, f64)> = group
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
        // The p10 and median of each thread of the role that has slices.
        let of_role = || {
            group
                .iter()
                .zip(&figures)
                .filter(move |(t, _)| t.role == role)
                .map(|(_, f)| f)
        };
        let mut thread_p10: Vec<f64> = of_role().map(|f| f.1).filter(|v| !v.is_nan()).collect();
        let mut thread_p50: Vec<f64> = of_role().map(|f| f.2).filter(|v| !v.is_nan()).collect();
        let least_progress = members
            .iter()
            .map(|t| t.slices.len() as f64 / shape.measure.as_secs_f64())
            .fold(f64::INFINITY, f64::min);
        // `summary` sorts the pooled speeds, which the median reads.
        let pooled_summary = summary(&mut pooled);
        let pooled_median = (!pooled.is_empty()).then(|| quantile(&pooled, 0.5));
        let shares: Vec<Value> = references
            .iter()
            .map(|r| {
                let kinds = classify(members.iter().flat_map(|t| t.slices.iter()), r, shape);
                let (_, share) = performance_share(&kinds);
                json!({
                    "references": r.source,
                    "classed_slices": kinds.len(),
                    "performance_share": share,
                    "pooled_median_is_performance": pooled_median.map(|m| r.is_performance(m)),
                })
            })
            .collect();
        let classes_at_start: Vec<&str> = members.iter().map(|t| t.class_at_start).collect();
        let classes_at_end: Vec<&str> = members.iter().map(|t| t.class_at_end).collect();
        // How far each thread went over the whole measure, pauses included: the progress of a
        // service thread beside paced frame threads.
        let measure_s = shape.measure.as_secs_f64();
        let mut progress: Vec<f64> = members
            .iter()
            .map(|t| t.slices.iter().map(|s| s.0 as f64).sum::<f64>() / measure_s)
            .collect();
        let class_switches: u64 = members.iter().map(|t| t.class_switches).sum();
        roles.insert(
            role.to_owned(),
            json!({
                "threads": members.len(),
                "pooled_iterations_per_second": pooled_summary,
                "thread_p10_iterations_per_second": summary(&mut thread_p10),
                "thread_p50_iterations_per_second": summary(&mut thread_p50),
                "thread_iterations_per_second_of_the_measure": summary(&mut progress),
                "least_slices_per_second": least_progress,
                "class_switches": class_switches,
                "class_switches_per_second": class_switches as f64 / measure_s,
                "class_switch_cost_ns": summary(
                    &mut members.iter().flat_map(|t| t.switch_costs_ns.iter().copied()).collect::<Vec<_>>()
                ),
                "pose_failures": pose_failures(members.iter().copied()),
                "classes_read_at_start": classes_at_start,
                "classes_read_at_end": classes_at_end,
                "classification": shares,
            }),
        );
    }
    let per_thread: Vec<Value> = figures.into_iter().map(|f| f.0).collect();
    json!({
        "mode": mode,
        "threads": n,
        "pose_failures": pose_failures(group.iter()),
        "roles": roles,
        "per_thread": per_thread,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 120 images a second, half of each period computing: images of 8 333 µs, 4 167 µs
    /// computing.
    fn half_busy_at_120() -> Imaging {
        Imaging {
            period: Duration::from_micros(8_333),
            busy: Duration::from_micros(4_167),
        }
    }

    /// A thread's switching counts, before any switch.
    fn no_switch_yet() -> Switching {
        Switching {
            current: Class::Interactive,
            switches: 0,
            failures: 0,
            costs_ns: Vec::new(),
        }
    }

    #[test]
    fn a_flag_late_to_fall_takes_no_core_in_the_idle_part() {
        let imaging = half_busy_at_120();
        // In the computing part of a period: a spin, to begin as soon as the flag is right.
        assert_eq!(
            out_of_an_image(imaging, Duration::from_micros(8_333 + 1_000)),
            Wait::Spin
        );
        // In the idle part: a sleep to the next period.
        assert_eq!(
            out_of_an_image(imaging, Duration::from_micros(8_333 + 5_000)),
            Wait::Sleep(Duration::from_micros(3_333))
        );
        // The flag of image N still up more than a period after, its next image started and in
        // its idle part (N ended at 4 167 µs, now 13 333 µs): no spin, a sleep to the next period.
        let (now_ns, ends) = (13_333_000, 4_167_000);
        assert_eq!(until_the_next_image(now_ns, ends, imaging), Duration::ZERO);
        assert_eq!(
            out_of_an_image(imaging, Duration::from_nanos(now_ns)),
            Wait::Sleep(Duration::from_micros(3_333))
        );
        // A thread of that kind begins no slice, and sleeps rather than spins.
        assert_eq!(
            frame_step(
                true,
                Duration::from_nanos(now_ns),
                ends,
                1_000_000,
                Some(imaging)
            ),
            Some(Wait::Sleep(Duration::from_micros(3_333)))
        );
    }

    #[test]
    fn a_frame_step_decides_at_fixed_instants() {
        // Images of 8 333 µs, 4 167 µs computing; slices of 1 000 µs; the image N ends at
        // 4 167 µs. Instants fixed, nothing timed.
        let imaging = Some(half_busy_at_120());
        let (ends, slice) = (4_167_000, 1_000_000);
        let at = |us: u64| Duration::from_micros(us);
        let step = |up: bool, now_us: u64| frame_step(up, at(now_us), ends, slice, imaging);
        // The flag up, the slice ending by the image's end: begun.
        assert_eq!(step(true, 0), None);
        assert_eq!(step(true, 3_167), None);
        // The flag up, the slice ending past it: a sleep until N + 1 starts, 8 333 µs.
        assert_eq!(step(true, 3_500), Some(Wait::Sleep(at(4_833))));
        // The flag of N still up in N + 1: in its computing part a spin, in its idle part a
        // sleep to the next period (16 666 µs).
        assert_eq!(step(true, 9_000), Some(Wait::Spin));
        assert_eq!(step(true, 13_333), Some(Wait::Sleep(at(3_333))));
        // The flag down: the same rule, a spin in the computing part (the conductor late), a
        // sleep in the idle part.
        assert_eq!(step(false, 1_000), Some(Wait::Spin));
        assert_eq!(step(false, 5_000), Some(Wait::Sleep(at(3_333))));
        // The flag down, the end of an old image left: no slice is begun, whatever it says.
        assert_eq!(
            frame_step(false, at(0), u64::MAX, slice, imaging),
            Some(Wait::Spin)
        );
        // Without images: a spin, never a slice by the flag down.
        assert_eq!(frame_step(false, at(0), 0, slice, None), Some(Wait::Spin));
    }

    #[test]
    fn a_slice_that_does_not_fit_sleeps_to_the_next_image_not_past_it() {
        // The image N ends at 4 167 µs, N + 1 starts at 8 333 µs.
        let imaging = half_busy_at_120();
        let ends = 4_167_000;
        // In the image, its slice not fitting: until the next image starts.
        assert_eq!(
            until_the_next_image(3_000_000, ends, imaging),
            Duration::from_micros(5_333)
        );
        // The flag of N still up while N + 1 has started (a share near 0.99, a late conductor):
        // no sleep, not nearly a period that would miss N + 1.
        assert_eq!(
            until_the_next_image(8_500_000, ends, imaging),
            Duration::ZERO
        );
        // Near the share's top: an image computing 8 250 µs of 8 333, a thread in the next one.
        let nearly_all = Imaging {
            period: Duration::from_micros(8_333),
            busy: Duration::from_micros(8_250),
        };
        assert_eq!(
            until_the_next_image(8_400_000, 8_250_000, nearly_all),
            Duration::ZERO
        );
    }

    #[test]
    fn a_frame_thread_begins_no_slice_that_would_end_after_the_image() {
        // An image computing until 4 167 µs, slices of 2 000 µs: begun at 0 and 2 000, not at
        // 4 000 (it would end at 6 000, past the image).
        let ends = 4_167_000;
        assert!(slice_fits(0, 2_000_000, ends));
        assert!(slice_fits(2_000_000, 2_000_000, ends));
        assert!(!slice_fits(4_000_000, 2_000_000, ends));
        assert!(slice_fits(2_167_000, 2_000_000, ends));
        // The flag up, the image ending before the slice would: no slice, the thread waits for
        // the next image; a thread of part A (free) begins its slices whatever the flag.
        let flag = AtomicBool::new(true);
        let ends_ns = AtomicU64::new(1);
        let paced = Paced {
            origin: Instant::now(),
            imaging: Some(Imaging {
                period: Duration::from_millis(1),
                busy: Duration::from_micros(500),
            }),
            image_in_flight: &flag,
            image_ends_ns: &ends_ns,
        };
        let mut switching = no_switch_yet();
        // A slice of 200 µs.
        let slice_ns = 200_000;
        assert!(!before_slice(
            Pace::Frame,
            paced,
            slice_ns,
            &mut switching,
            false
        ));
        assert!(before_slice(
            Pace::Free,
            paced,
            slice_ns,
            &mut switching,
            false
        ));
        // The image ending far ahead: the slice is begun.
        ends_ns.store(u64::MAX, Ordering::Release);
        assert!(before_slice(
            Pace::Frame,
            paced,
            slice_ns,
            &mut switching,
            false
        ));
    }

    #[test]
    fn a_late_conductor_skips_only_the_images_it_missed() {
        let pace = half_busy_at_120();
        let ms = |m: f64| Duration::from_secs_f64(m / 1e3);
        // On time, or late within the busy part: raised, shortened.
        assert_eq!(pace.behind(Duration::ZERO), (0, false));
        assert_eq!(pace.behind(ms(2.0)), (0, false));
        // Late past the busy part: that image skipped.
        assert_eq!(pace.behind(ms(5.0)), (0, true));
        // Late by 9 ms: one image missed, the next begun 0.67 ms ago, raised.
        assert_eq!(pace.behind(ms(9.0)), (1, false));
        // Late by 13 ms: one missed, and the next past its busy part too.
        assert_eq!(pace.behind(ms(13.0)), (1, true));
        assert_eq!(pace.behind(ms(17.0)), (2, false));
    }

    #[test]
    fn the_side_of_a_frame_alone_run_is_apart_from_the_order_of_the_modes() {
        // Over many seeds, the first mix's frame-alone run comes after it about half the time,
        // whichever mode the shuffle of 40 series puts first.
        let mut after = [[0_u32; 2]; 2];
        for seed in 0..4_000_u64 {
            let mut series: Vec<u32> = (0..40).collect();
            order::shuffle(&mut series, seed);
            let mut sides = seed ^ SIDES_SEED;
            let side = usize::from(frame_alone_after(&mut sides));
            after[(series[0] % 2) as usize][side] += 1;
        }
        for [before, later] in after {
            let share = f64::from(later) / f64::from(before + later);
            assert!((0.45..0.55).contains(&share), "{share}");
        }
    }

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

    /// Long enough to hold on a machine loaded by other tests: every thread is there with its
    /// class; the slices of one thread may be few, so only the group's are asked for.
    #[test]
    fn a_short_group_runs_and_reads_its_classes() {
        let shape = Shape {
            kernel: Kernel::Throughput,
            warmup: Duration::from_millis(1),
            measure: Duration::from_millis(50),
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
        assert!(group.iter().any(|t| !t.slices.is_empty()));
        assert_eq!(group[0].class_at_end, "interactive");
        assert_eq!(group[2].class_at_end, "utility");
        let references = [References {
            performance: 2e6,
            efficiency: 1e6,
            source: "test",
        }];
        let run = describe("mix-utility", 3, &group, &references, &shape);
        assert_eq!(run["pose_failures"], 0);
    }

    #[test]
    fn a_series_counts_its_failed_poses_by_role() {
        let thread = |role: &'static str, posed: Value| ThreadRun {
            role,
            class: Class::RoundRobin47,
            posed,
            class_at_start: "other",
            class_at_end: "other",
            slices: vec![(200, 200_000)],
            class_switches: 0,
            switch_failures: 0,
            switch_costs_ns: Vec::new(),
        };
        let group = [
            thread(
                "frame",
                json!({ "asked": "round-robin-47", "error": "denied" }),
            ),
            thread(
                "frame",
                json!({ "asked": "round-robin-47", "degraded": false }),
            ),
            thread("service", json!({ "asked": "utility", "degraded": true })),
        ];
        let shape = Shape {
            kernel: Kernel::Chain,
            warmup: Duration::ZERO,
            measure: Duration::from_millis(1),
            slice: Duration::from_micros(200),
            chunk: 1,
            interrupt_factor: 2.0,
        };
        let references = [References {
            performance: 2e6,
            efficiency: 1e6,
            source: "test",
        }];
        let run = describe("mix-utility", 3, &group, &references, &shape);
        assert_eq!(run["pose_failures"], 2);
        assert_eq!(run["roles"]["frame"]["pose_failures"], 1);
        assert_eq!(run["roles"]["service"]["pose_failures"], 1);
    }

    #[test]
    fn the_chain_steps_as_its_constants_say() {
        let once = CHAIN_START.mul_add(CHAIN_MULTIPLIER, CHAIN_ADDEND);
        assert_eq!(chain(CHAIN_START, CHAIN_MULTIPLIER, CHAIN_ADDEND, 1), once);
        assert_eq!(
            chain(CHAIN_START, CHAIN_MULTIPLIER, CHAIN_ADDEND, 0),
            CHAIN_START
        );
    }
}
