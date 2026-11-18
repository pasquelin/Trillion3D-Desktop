//! Part A: how precisely, and at what CPU cost, each form waits until a deadline, under one
//! load. Every form runs on the same thread (the main thread of this process), with the same
//! deadlines, the same measuring code and the same load around it. At the relative deadlines,
//! the forms take turns in rounds whose order is shuffled at every round, so that a drift of
//! the machine falls on all of them. On a grid, a form runs its whole series in one piece (the
//! drift is read over all of it): the forms follow one another, in an order drawn once per
//! rate, and the thermal pressure of the machine is read before and after each of them, so
//! that a form that ran on a hotter machine shows it. The waiting thread takes the class the
//! settings ask for (`class.rs`) before the load threads start; they keep the class they are
//! born with.

use crate::params::Reader;
use crate::stats::{self, Rng};
use crate::{NS_PER_SECOND, class, load, nanos, thread_cpu};
use serde_json::{Value, json};
use spin_sleep::{SpinSleeper, SpinStrategy};
use std::sync::atomic::{AtomicBool, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// One way to wait until a deadline.
#[derive(Clone, Copy)]
enum Form {
    /// W1: `park_timeout` for what is left.
    Park,
    /// W2: `sleep` for what is left; cannot be woken by another thread.
    Sleep,
    /// W3: W1 up to the deadline less the margin, then a spin that reads the clock and a
    /// "wake requested" value.
    ParkThenSpin { margin: Duration },
    /// W4: `spin_sleep`, with the default sleeper or another spin strategy.
    SpinSleep(SpinSleeper),
}

/// A form by its name: `W1`, `W2`, `W3-<margin in µs>`, `W4-default`, `W4-spin-hint`.
fn form(id: &str) -> Result<Form, String> {
    match id {
        "W1" => Ok(Form::Park),
        "W2" => Ok(Form::Sleep),
        "W4-default" => Ok(Form::SpinSleep(SpinSleeper::default())),
        "W4-spin-hint" => Ok(Form::SpinSleep(
            SpinSleeper::default().with_spin_strategy(SpinStrategy::SpinLoopHint),
        )),
        _ => {
            let margin_us: u64 = id
                .strip_prefix("W3-")
                .and_then(|m| m.parse().ok())
                .ok_or(format!("unknown form '{id}'"))?;
            Ok(Form::ParkThenSpin {
                margin: Duration::from_micros(margin_us),
            })
        }
    }
}

/// What a series counts besides the delays.
#[derive(Default)]
struct Tally {
    /// Calls of the sleeping primitive.
    calls: u64,
    /// Calls that came back before the instant they were asked for.
    early: u64,
    /// How early, for each of them, in ns.
    earliness: Vec<u64>,
    /// Time spent spinning (W3).
    spin: Duration,
}

/// Calls `call(target, left)` until the clock reaches `target`, counting the calls that come
/// back early; the instant read after the last one.
fn until(target: Instant, tally: &mut Tally, mut call: impl FnMut(Instant, Duration)) -> Instant {
    let mut now = Instant::now();
    while now < target {
        call(target, target - now);
        tally.calls += 1;
        now = Instant::now();
        if now < target {
            tally.early += 1;
            tally.earliness.push(nanos(target - now));
        }
    }
    now
}

/// Waits by `form` until `deadline`; the instant it came back.
fn wait(form: Form, deadline: Instant, woken: &AtomicBool, tally: &mut Tally) -> Instant {
    match form {
        Form::Park => until(deadline, tally, |_, left| thread::park_timeout(left)),
        Form::Sleep => until(deadline, tally, |_, left| thread::sleep(left)),
        Form::SpinSleep(sleeper) => until(deadline, tally, |target, _| {
            sleeper.sleep_until(target);
        }),
        Form::ParkThenSpin { margin } => {
            let parked_until = deadline.checked_sub(margin).unwrap_or(deadline);
            let start = until(parked_until, tally, |_, left| thread::park_timeout(left));
            let mut now = start;
            while now < deadline && !woken.load(Ordering::Relaxed) {
                std::hint::spin_loop();
                now = Instant::now();
            }
            tally.spin += now.saturating_duration_since(start);
            now
        }
    }
}

/// One form's series at one deadline.
struct Series {
    lateness: Vec<u64>,
    tally: Tally,
    cpu: Duration,
    wall: Duration,
}

impl Series {
    fn new(capacity: usize) -> Self {
        Series {
            lateness: Vec::with_capacity(capacity),
            tally: Tally {
                earliness: Vec::with_capacity(capacity),
                ..Tally::default()
            },
            cpu: Duration::ZERO,
            wall: Duration::ZERO,
        }
    }

    /// The summary, the raw delays taken out for the raw file. Below `least` waits, the 99.9th
    /// percentile is not published (null) and the series says it is under-sampled.
    fn finish(mut self, id: &str, form: Form, least: u64, more: Value) -> (Value, Value) {
        let spins = matches!(form, Form::ParkThenSpin { .. });
        let raw = json!(self.lateness);
        let mut lateness = stats::durations(&mut self.lateness);
        let under_sampled = (self.lateness.len() as u64) < least;
        if under_sampled {
            lateness["p99_9"] = Value::Null;
        }
        let wall = self.wall.as_secs_f64();
        let mut out = json!({
            "form": id,
            "waits": self.lateness.len(),
            "under_sampled_for_p99_9": under_sampled,
            "lateness_ns": lateness,
            "early_returns": self.tally.early,
            "earliness_ns": stats::durations(&mut self.tally.earliness),
            "calls": self.tally.calls,
            "thread_cpu_ns": nanos(self.cpu),
            "wall_ns": nanos(self.wall),
            "cpu_share_of_a_core": if wall > 0.0 { self.cpu.as_secs_f64() / wall } else { 0.0 },
            "spin_share": if spins && wall > 0.0 { json!(self.tally.spin.as_secs_f64() / wall) } else { Value::Null },
        });
        if let (Some(out), Value::Object(more)) = (out.as_object_mut(), more) {
            out.extend(more);
        }
        (out, raw)
    }
}

/// The settings of part A for one load, as the command gives them.
struct Params {
    load: String,
    load_threads: u64,
    /// The class of the waiting thread: `unset` (none posed) or `critical`.
    conductor_class: String,
    forms: Vec<(String, Form)>,
    deadlines_ns: Vec<u64>,
    waits: u64,
    series_limit_ns: u64,
    round_waits: u64,
    grid_hz: Vec<u64>,
    grid_seconds: u64,
    warmup_waits: u64,
    settle_ms: u64,
    /// The fewest waits of a series whose 99.9th percentile is published.
    p99_9_least_waits: u64,
    seed: u64,
}

fn params(r: &Reader) -> Result<Params, String> {
    let forms = r
        .texts("forms")?
        .into_iter()
        .map(|id| form(&id).map(|f| (id, f)))
        .collect::<Result<Vec<_>, _>>()?;
    let p = Params {
        load: r.text("load")?,
        load_threads: r.whole("load_threads")?,
        conductor_class: r.text("conductor_class")?,
        forms,
        deadlines_ns: r.wholes("deadlines_ns")?,
        waits: r.whole("waits")?,
        series_limit_ns: r.whole("series_limit_ns")?,
        round_waits: r.whole("round_waits")?,
        grid_hz: r.wholes("grid_hz")?,
        grid_seconds: r.whole("grid_seconds")?,
        warmup_waits: r.whole("warmup_waits")?,
        settle_ms: r.whole("settle_ms")?,
        p99_9_least_waits: r.whole("p99_9_least_waits")?,
        seed: r.whole("seed")?,
    };
    if p.forms.is_empty() || p.round_waits == 0 || p.waits == 0 {
        return Err("part A needs forms, waits and round waits".into());
    }
    if p.deadlines_ns.contains(&0) || p.grid_hz.contains(&0) {
        return Err("a deadline or a grid rate of zero".into());
    }
    Ok(p)
}

/// Part A under one load: the relative deadlines, then the grids.
pub fn run(r: &Reader) -> Result<(Value, Value), String> {
    let p = params(r)?;
    // On this thread, the one that waits, before the load threads are made.
    let conductor_class = class::pose_here(&p.conductor_class)?;
    let woken = AtomicBool::new(false);
    let stop = AtomicBool::new(false);
    let mut rng = Rng::new(p.seed);
    let mut outcome = Ok(());
    let (mut series, mut raw) = (Vec::new(), Vec::new());
    thread::scope(|scope| {
        for k in 0..p.load_threads {
            let stop = &stop;
            scope.spawn(move || load::until(stop, p.seed.wrapping_add(k)));
        }
        thread::sleep(Duration::from_millis(p.settle_ms));
        outcome = measure(&p, &woken, &mut rng, &mut series, &mut raw);
        stop.store(true, Ordering::Relaxed);
    });
    outcome?;
    Ok((
        json!({
            "load": p.load,
            "load_threads": p.load_threads,
            "conductor_class": conductor_class,
            "load_rounds_per_look": load::ROUNDS_PER_LOOK,
            "settle_ms": p.settle_ms,
            "series": series,
        }),
        json!(raw),
    ))
}

fn measure(
    p: &Params,
    woken: &AtomicBool,
    rng: &mut Rng,
    series: &mut Vec<Value>,
    raw: &mut Vec<Value>,
) -> Result<(), String> {
    for &deadline_ns in &p.deadlines_ns {
        eprintln!("{}: relative deadline {deadline_ns} ns", p.load);
        let d = Duration::from_nanos(deadline_ns);
        let target = p.waits.min((p.series_limit_ns / deadline_ns).max(1));
        // Bounded by `waits`, a setting read as a whole number of this machine's width.
        let target = usize::try_from(target).map_err(|e| e.to_string())?;
        let mut all: Vec<Series> = p.forms.iter().map(|_| Series::new(target)).collect();
        let mut scratch = Tally::default();
        for &(_, form) in &p.forms {
            for _ in 0..p.warmup_waits {
                wait(form, Instant::now() + d, woken, &mut scratch);
            }
        }
        let round = usize::try_from(p.round_waits).map_err(|e| e.to_string())?;
        while all.iter().any(|s| s.lateness.len() < target) {
            for k in rng.order(p.forms.len()) {
                let form = p.forms[k].1;
                let s = &mut all[k];
                let chunk = round.min(target - s.lateness.len());
                if chunk == 0 {
                    continue;
                }
                let cpu = thread_cpu()?;
                let start = Instant::now();
                for _ in 0..chunk {
                    let deadline = Instant::now() + d;
                    let back = wait(form, deadline, woken, &mut s.tally);
                    s.lateness
                        .push(nanos(back.saturating_duration_since(deadline)));
                }
                s.wall += start.elapsed();
                s.cpu += thread_cpu()?.saturating_sub(cpu);
            }
        }
        for ((id, form), s) in p.forms.iter().zip(all) {
            let (out, samples) = s.finish(
                id,
                *form,
                p.p99_9_least_waits,
                json!({ "kind": "relative", "deadline_ns": deadline_ns }),
            );
            series.push(out);
            raw.push(json!({ "form": id, "deadline_ns": deadline_ns, "lateness_ns": samples }));
        }
    }
    let mut pressure = thermal_pressure();
    for &hz in &p.grid_hz {
        let steps = p.grid_seconds * hz;
        let capacity = usize::try_from(steps).map_err(|e| e.to_string())?;
        for (position, k) in rng.order(p.forms.len()).into_iter().enumerate() {
            let (id, form) = &p.forms[k];
            eprintln!("{}: grid {hz} Hz, {id}", p.load);
            let mut s = Series::new(capacity);
            let mut scratch = Tally::default();
            let step_ns = grid_offset_ns(1, hz);
            let step = Duration::from_nanos(step_ns);
            for _ in 0..p.warmup_waits {
                wait(*form, Instant::now() + step, woken, &mut scratch);
            }
            let cpu = thread_cpu()?;
            let t0 = Instant::now();
            for n in 1..=steps {
                let deadline = t0 + Duration::from_nanos(grid_offset_ns(n, hz));
                let back = wait(*form, deadline, woken, &mut s.tally);
                s.lateness
                    .push(nanos(back.saturating_duration_since(deadline)));
            }
            s.wall = t0.elapsed();
            s.cpu = thread_cpu()?.saturating_sub(cpu);
            let missed = s.lateness.iter().filter(|&&l| l >= step_ns).count();
            let drift = drift(&s.lateness, hz);
            // Read once the series is over, outside the timed waits.
            let before = std::mem::replace(&mut pressure, thermal_pressure());
            let (out, samples) = s.finish(
                id,
                *form,
                p.p99_9_least_waits,
                json!({
                    "kind": "grid",
                    "grid_hz": hz,
                    "grid_seconds": p.grid_seconds,
                    "step_ns": step_ns,
                    "position_at_this_rate": position,
                    "missed_deadlines": missed,
                    "drift": drift,
                    "thermal_pressure_level_before": before,
                    "thermal_pressure_level_after": pressure,
                }),
            );
            series.push(out);
            raw.push(json!({ "form": id, "grid_hz": hz, "lateness_ns": samples }));
        }
    }
    Ok(())
}

/// The thermal pressure level of the machine (0: nominal), as the system notifies it; `None`
/// where it cannot be read. The same reading as the conditions of the bench's command.
fn thermal_pressure() -> Option<u64> {
    let out = std::process::Command::new("notifyutil")
        .args(["-g", "com.apple.system.thermalpressurelevel"])
        .output()
        .ok()?;
    String::from_utf8_lossy(&out.stdout)
        .split_whitespace()
        .last()?
        .parse()
        .ok()
}

/// The offset of deadline `n` of a grid at `hz` from its start, in whole nanoseconds:
/// `n · 10⁹ / hz`, computed from `n` each time, never by adding steps, so that the grid itself
/// does not drift.
fn grid_offset_ns(n: u64, hz: u64) -> u64 {
    n * NS_PER_SECOND / hz
}

/// The drift of a grid compares its first and its last `1 / DRIFT_PARTS` of the deadlines: a
/// tenth, 6 s of a 60 s grid (360 deadlines at 60 Hz), enough deadlines for a median and its
/// interquartile range at each end, and the two ends far apart. The demand fixes no share: the
/// default of the bench's author, fixed by the commit; the result names it in its fields
/// (`first_tenth_median_ns`, `last_tenth_median_ns`), as does `tenth` in `drift`: a change of
/// this value means renaming them. A grid of fewer deadlines than this has no drift verdict.
const DRIFT_PARTS: usize = 10;

/// Whether the delays accumulate over a grid: the median of the first tenth of the deadlines
/// against that of the last tenth, read by the noise rule; and the least-squares slope of the
/// delay over time, in ns per second.
fn drift(lateness: &[u64], hz: u64) -> Value {
    let tenth = lateness.len() / DRIFT_PARTS;
    if tenth == 0 {
        return Value::Null;
    }
    let part = |slice: &[u64]| {
        let mut sorted: Vec<f64> = slice.iter().map(|&x| x as f64).collect();
        sorted.sort_by(f64::total_cmp);
        stats::median_iqr(&sorted)
    };
    let (first, first_iqr) = part(&lateness[..tenth]);
    let (last, last_iqr) = part(&lateness[lateness.len() - tenth..]);
    let count = lateness.len() as f64;
    let at = |i: usize| (i + 1) as f64 / hz as f64;
    let mean_t = (0..lateness.len()).map(at).sum::<f64>() / count;
    let mean_l = lateness.iter().map(|&x| x as f64).sum::<f64>() / count;
    let (mut num, mut den) = (0.0, 0.0);
    for (i, &l) in lateness.iter().enumerate() {
        let dt = at(i) - mean_t;
        num += dt * (l as f64 - mean_l);
        den += dt * dt;
    }
    json!({
        "first_tenth_median_ns": first,
        "first_tenth_iqr_ns": first_iqr,
        "last_tenth_median_ns": last,
        "last_tenth_iqr_ns": last_iqr,
        "verdict": match stats::noise_verdict(first, first_iqr, last, last_iqr) {
            "in the noise" => "no accumulation",
            "a lower" => "delays grow",
            _ => "delays shrink",
        },
        "slope_ns_per_second": if den > 0.0 { num / den } else { 0.0 },
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_forms_are_read_by_name() {
        assert!(matches!(form("W1"), Ok(Form::Park)));
        assert!(matches!(form("W2"), Ok(Form::Sleep)));
        assert!(
            matches!(form("W3-25"), Ok(Form::ParkThenSpin { margin }) if margin == Duration::from_micros(25))
        );
        assert!(matches!(form("W4-default"), Ok(Form::SpinSleep(_))));
        assert!(
            matches!(form("W4-spin-hint"), Ok(Form::SpinSleep(s)) if s.spin_strategy() == SpinStrategy::SpinLoopHint)
        );
        assert!(form("W3-").is_err());
        assert!(form("W5").is_err());
    }

    #[test]
    fn the_grid_is_whole_nanoseconds_from_its_start() {
        assert_eq!(grid_offset_ns(1, 60), 16_666_666);
        assert_eq!(grid_offset_ns(3, 60), 50_000_000);
        assert_eq!(grid_offset_ns(144, 144), NS_PER_SECOND);
        // Never the sum of rounded steps.
        assert_ne!(grid_offset_ns(3, 60), 3 * grid_offset_ns(1, 60));
    }

    #[test]
    fn every_form_waits_at_least_until_its_deadline() {
        let woken = AtomicBool::new(false);
        for id in ["W1", "W2", "W3-50", "W4-default", "W4-spin-hint"] {
            let f = form(id).unwrap_or(Form::Park);
            let mut tally = Tally::default();
            let deadline = Instant::now() + Duration::from_micros(300);
            let back = wait(f, deadline, &woken, &mut tally);
            assert!(back >= deadline, "{id}");
        }
    }

    #[test]
    fn a_spin_stops_when_a_wake_is_requested() {
        let woken = AtomicBool::new(true);
        let mut tally = Tally::default();
        let margin = Duration::from_secs(5);
        let deadline = Instant::now() + Duration::from_millis(1);
        let back = wait(Form::ParkThenSpin { margin }, deadline, &woken, &mut tally);
        assert!(back < deadline);
        assert_eq!(tally.calls, 0);
    }

    #[test]
    fn drift_reads_a_growing_delay() {
        let flat: Vec<u64> = (0..100).map(|i| 1000 + i % 3).collect();
        assert_eq!(drift(&flat, 100)["verdict"], "no accumulation");
        let growing: Vec<u64> = (0..100).map(|i| 1000 + 100 * i).collect();
        assert_eq!(drift(&growing, 100)["verdict"], "delays grow");
        let slope = drift(&growing, 100)["slope_ns_per_second"]
            .as_f64()
            .unwrap_or(0.0);
        assert!((slope - 10_000.0).abs() < 1e-6, "{slope}");
        assert_eq!(drift(&[1, 2], 100), Value::Null);
    }
}
