//! Part A: how precisely, and at what CPU cost, each form waits until a deadline, under one
//! load. The waits run on waiting threads made for the part, one per class asked (`class.rs`),
//! as the engine makes its conductor, born before the load threads; every form runs on each,
//! with the same deadlines, the same measuring code and the same load around it. At the relative
//! deadlines, the forms take turns in rounds whose order is shuffled at every round, and each
//! form runs its round in every class in turn, the first class drawn from the seed: a drift of
//! the machine falls on all of them, and the two classes of a form alternate (A-B-A-B). On a
//! grid, a form runs its whole series in one piece (the drift is read over all of it), in every
//! class in turn: the forms follow one another, in an order drawn once per rate, and the thermal
//! pressure of the machine is read before and after each series, so that a series that ran on a
//! hotter machine shows it.

use crate::drift::{DELAYS_GROW, DELAYS_SHRINK};
use crate::energy;
use crate::fields;
use crate::stats;
use crate::{class, load, thread_cpu};
use bench_runner::NANOS_PER_SECOND;
use bench_runner::whole_nanos;
use bench_runner::{Gap, ParamsReader, SplitMix64};
use serde_json::{Value, json};
use spin_sleep::{SpinSleeper, SpinStrategy};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc;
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
    /// W5: a wait on a semaphore of the dispatch library of Apple, with what is left as its
    /// deadline (`002-boucle-d-image` A22.7, way A2'). The primitive wakes by `signal`; the bench
    /// does not wake it.
    Semaphore,
    /// W6: a wait on a queue of events of the kernel (`kqueue`) whose timer is asked without the
    /// margin the system gives itself (`NOTE_CRITICAL`), with what is left as its delay
    /// (`002-boucle-d-image` A22.7, way A3 without `unsafe`). The primitive wakes by an event of
    /// the user; the bench does not wake it.
    StrictTimer,
}

/// A form by its name: `W1`, `W2`, `W3-<margin in µs>`, `W4-default`, `W4-spin-hint`, `W5`, `W6`.
fn form(id: &str) -> Result<Form, String> {
    match id {
        fields::W1 => Ok(Form::Park),
        fields::W2 => Ok(Form::Sleep),
        fields::W4_DEFAULT => Ok(Form::SpinSleep(SpinSleeper::default())),
        fields::W4_SPIN_HINT => Ok(Form::SpinSleep(
            SpinSleeper::default().with_spin_strategy(SpinStrategy::SpinLoopHint),
        )),
        fields::W5 if semaphore::EXISTS => Ok(Form::Semaphore),
        fields::W5 => Err(format!(
            "the form {} waits on the dispatch library of Apple: not on this system",
            fields::W5
        )),
        fields::W6 if strict_timer::EXISTS => Ok(Form::StrictTimer),
        fields::W6 => Err(format!(
            "the form {} waits on a strict timer of Apple's kernel: not on this system",
            fields::W6
        )),
        _ => {
            let margin_us: u64 = id
                .strip_prefix(fields::W3)
                .and_then(|m| m.parse().ok())
                .ok_or_else(|| bench_runner::unknown(fields::FORM, id))?;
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
    /// How early, in ns, the first of them in each wait: one entry per wait at most, so the
    /// capacity of a series holds and no wait allocates.
    earliness: Vec<u64>,
    /// Time spent spinning (W3).
    spin: Duration,
}

/// Calls `call(target, left)` until the clock reaches `target`, counting the calls that come
/// back early and keeping how early the first one was; the instant read after the last one.
fn until(target: Instant, tally: &mut Tally, mut call: impl FnMut(Instant, Duration)) -> Instant {
    let mut now = Instant::now();
    let mut first_early = true;
    while now < target {
        call(target, target - now);
        tally.calls += 1;
        now = Instant::now();
        if now < target {
            tally.early += 1;
            if first_early {
                tally.earliness.push(whole_nanos(target - now));
                first_early = false;
            }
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
        Form::Semaphore => until(deadline, tally, |_, left| semaphore::wait(left)),
        Form::StrictTimer => until(deadline, tally, |_, left| strict_timer::wait(left)),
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

/// W5: the semaphore of the calling thread, made by [`semaphore::make`] when its waiting thread is
/// born, before any wait is timed, even with no warm-up wait; never signalled here: each wait ends
/// at its deadline, as W1 does when nobody wakes it. A time left that the library cannot write
/// (past `i64::MAX` ns) waits for no time, and the rule of the early returns waits again.
#[cfg(target_vendor = "apple")]
mod semaphore {
    use dispatch2::{DispatchRetained, DispatchSemaphore, DispatchTime};
    use std::cell::OnceCell;
    use std::time::Duration;

    /// The form exists on this system.
    pub const EXISTS: bool = true;

    thread_local! {
        static SEMAPHORE: OnceCell<DispatchRetained<DispatchSemaphore>> = const { OnceCell::new() };
    }

    /// A new semaphore, at 0.
    fn new() -> DispatchRetained<DispatchSemaphore> {
        DispatchSemaphore::new(0)
    }

    /// Makes the semaphore of the calling thread if it has none yet.
    pub fn make() {
        SEMAPHORE.with(|cell| {
            cell.get_or_init(new);
        });
    }

    /// Whether the calling thread has its semaphore.
    #[cfg(test)]
    pub fn made() -> bool {
        SEMAPHORE.with(|cell| cell.get().is_some())
    }

    /// Waits on the semaphore of the calling thread for at most `left`; one made before a timed
    /// wait is only read here.
    pub fn wait(left: Duration) {
        let deadline = DispatchTime::try_from(left).unwrap_or(DispatchTime::NOW);
        // The plain wait of the library: a signal, which nobody sends here, would be taken and
        // kept, as a wake is; its answer (zero for a signal) is not read, the clock is.
        SEMAPHORE.with(|cell| {
            cell.get_or_init(new).wait(deadline);
        });
    }
}

/// W5 outside Apple's systems: the form is refused when the settings are read.
#[cfg(not(target_vendor = "apple"))]
mod semaphore {
    use std::time::Duration;

    /// The form does not exist on this system.
    pub const EXISTS: bool = false;

    /// Never called with W5 asked: the form is refused first.
    pub fn make() {}

    /// Never called: the form is refused first.
    pub fn wait(_left: Duration) {}
}

/// W6: the queue of events of the calling thread, made by [`strict_timer::make`] when its waiting
/// thread is born, before any wait is timed; each wait arms its one timer again, for once, and
/// sleeps until it fires. A time left past `isize::MAX` ns waits that long, and the rule of the
/// early returns waits again.
#[cfg(target_vendor = "apple")]
mod strict_timer {
    use nix::sys::event::{EvFlags, EventFilter, FilterFlag, KEvent, Kqueue};
    use std::cell::OnceCell;
    use std::time::Duration;

    /// The form exists on this system.
    pub const EXISTS: bool = true;

    /// The one timer of the queue.
    const TIMER: usize = 1;

    thread_local! {
        static QUEUE: OnceCell<Kqueue> = const { OnceCell::new() };
    }

    /// Makes the queue of the calling thread, just born, or says why the system refused it.
    pub fn make() -> Result<(), String> {
        let queue = Kqueue::new().map_err(|e| format!("the queue of events of W6: {e}"))?;
        QUEUE.with(|cell| {
            cell.set(queue)
                .map_err(|_| "the queue of events of W6 is made twice".to_owned())
        })
    }

    /// Sleeps on the queue of the calling thread for `left`. A thread without a queue, or a call
    /// the system refuses, comes back at once: the rule of the early returns counts it.
    pub fn wait(left: Duration) {
        let armed = KEvent::new(
            TIMER,
            EventFilter::EVFILT_TIMER,
            EvFlags::EV_ADD | EvFlags::EV_ONESHOT,
            // `nix` does not name `NOTE_CRITICAL`: its bit is the one `libc` gives.
            FilterFlag::NOTE_NSECONDS | FilterFlag::from_bits_retain(nix::libc::NOTE_CRITICAL),
            isize::try_from(left.as_nanos()).unwrap_or(isize::MAX),
            0,
        );
        let mut fired = [armed];
        QUEUE.with(|cell| {
            if let Some(queue) = cell.get() {
                // Said by the clock, read after.
                let _ = queue.kevent(&[armed], &mut fired, None);
            }
        });
    }
}

/// W6 outside Apple's systems: the form is refused when the settings are read.
#[cfg(not(target_vendor = "apple"))]
mod strict_timer {
    use std::time::Duration;

    /// The form does not exist on this system.
    pub const EXISTS: bool = false;

    /// Never called with W6 asked: the form is refused first.
    pub fn make() -> Result<(), String> {
        Ok(())
    }

    /// Never called: the form is refused first.
    pub fn wait(_left: Duration) {}
}

/// One form's series at one deadline.
struct Series {
    lateness: Vec<u64>,
    tally: Tally,
    cpu: Duration,
    wall: Duration,
    /// The energy of the process over the runs of the series' waits, in nanojoules (B8); none as
    /// soon as one reading is missing (`energy.rs`).
    energy_nj: Option<u64>,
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
            energy_nj: Some(0),
        }
    }

    /// Runs `waits`, given the instant it starts, on the calling thread (a waiting thread), and adds
    /// the elapsed time, the CPU time of the thread and the energy of the process around it.
    fn metered(mut self, waits: impl FnOnce(&mut Self, Instant)) -> Result<Self, String> {
        let energy_before = energy::process_nj();
        let cpu = thread_cpu()?;
        let start = Instant::now();
        waits(&mut self, start);
        self.wall += start.elapsed();
        self.cpu += thread_cpu()?.saturating_sub(cpu);
        self.energy_nj = energy::added(self.energy_nj, energy_before, energy::process_nj());
        Ok(self)
    }

    /// The summary, the raw delays taken out for the raw file. Below `least` waits, the 99.9th
    /// percentile is not published (null) and the series says it is under-sampled.
    fn finish(mut self, id: &str, form: Form, least: u64, more: Value) -> (Value, Value) {
        let spins = matches!(form, Form::ParkThenSpin { .. });
        let raw = json!(self.lateness);
        let mut lateness = stats::durations(&mut self.lateness);
        let under_sampled = (self.lateness.len() as u64) < least;
        if under_sampled {
            lateness[fields::P99_9] = Value::Null;
        }
        let wall = self.wall.as_secs_f64();
        let mut out = json!({
            fields::FORM: id,
            fields::WAITS: self.lateness.len(),
            "under_sampled_for_p99_9": under_sampled,
            fields::LATENESS_NS: lateness,
            "early_returns": self.tally.early,
            "earliness_ns": stats::durations(&mut self.tally.earliness),
            "calls": self.tally.calls,
            "thread_cpu_ns": whole_nanos(self.cpu),
            "wall_ns": whole_nanos(self.wall),
            fields::CPU_SHARE_OF_A_CORE: if wall > 0.0 { self.cpu.as_secs_f64() / wall } else { 0.0 },
            "process_energy_nj": self.energy_nj,
            "energy_nj_per_frame": energy::per_frame(self.energy_nj, self.lateness.len()),
            "energy_not_measured": if self.energy_nj.is_some() { Value::Null } else { json!(energy::NOT_MEASURED) },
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
    /// The classes of the load threads, taken in turn: load thread k takes the class k modulo
    /// their count (`unset` alone by default; `critical`, the class of the conductor of the
    /// engine; several, a mixed load).
    load_classes: Vec<String>,
    /// The classes of the waiting threads, one thread each: `unset` (none posed), `critical`.
    conductor_classes: Vec<String>,
    forms: Vec<(String, Form)>,
    deadlines_ns: Vec<u64>,
    waits: u64,
    series_limit_ns: u64,
    round_waits: u64,
    grid_hz: Vec<u64>,
    /// The rates of the measure that ran in launches before this one: a grid run in a launch of
    /// its own keeps the orders and the first classes of a launch of every rate.
    grid_rates_before: usize,
    grid_seconds: u64,
    warmup_waits: u64,
    settle_ms: u64,
    /// The fewest waits of a series whose 99.9th percentile is published.
    p99_9_least_waits: u64,
    /// The changes of the clock whose mean step gives the step of the clock.
    tick_changes: u64,
    seed: u64,
}

fn params(r: &ParamsReader) -> Result<Params, String> {
    let forms = r
        .texts(fields::FORMS)?
        .into_iter()
        .map(|id| form(&id).map(|f| (id, f)))
        .collect::<Result<Vec<_>, _>>()?;
    let p = Params {
        load: r.text(fields::LOAD)?.to_owned(),
        load_threads: r.whole(fields::LOAD_THREADS)?,
        load_classes: r.texts(fields::LOAD_CLASSES)?,
        conductor_classes: r.texts(fields::CONDUCTOR_CLASSES)?,
        forms,
        deadlines_ns: r.wholes(fields::DEADLINES_NS)?,
        waits: r.whole(fields::WAITS)?,
        series_limit_ns: r.whole(fields::SERIES_LIMIT_NS)?,
        round_waits: r.whole(fields::ROUND_WAITS)?,
        grid_hz: r.wholes(fields::GRID_HZ)?,
        grid_rates_before: r.count(fields::GRID_RATES_BEFORE)?,
        grid_seconds: r.whole(fields::GRID_SECONDS)?,
        warmup_waits: r.whole(fields::WARMUP_WAITS)?,
        settle_ms: r.whole(fields::SETTLE_MS)?,
        p99_9_least_waits: r.whole(fields::P99_9_LEAST_WAITS)?,
        tick_changes: r.whole(fields::TICK_CHANGES)?,
        seed: r.whole(fields::SEED)?,
    };
    if p.forms.is_empty()
        || p.round_waits == 0
        || p.waits == 0
        || p.conductor_classes.is_empty()
        || p.load_classes.is_empty()
    {
        return Err("part A needs forms, classes, load classes, waits and round waits".into());
    }
    if p.deadlines_ns.contains(&0) || p.grid_hz.contains(&0) {
        return Err("a deadline or a grid rate of zero".into());
    }
    Ok(p)
}

/// Work given to a waiting thread: it runs there, and gives a series back.
type Task<'a> = Box<dyn FnOnce() -> Result<Series, String> + Send + 'a>;

/// A waiting thread, made for part A in one class, which runs every wait of that class: the
/// conductor of the engine is a thread it makes, not a main thread. It poses its class at its
/// birth, makes what W5 and W6 sleep on when those forms are asked (before any wait, timed or not), then
/// runs the tasks it is given, one at a time, and gives each series back; it ends when it is given
/// no more.
struct Waiter<'a> {
    class: String,
    /// What the thread read and posed at its birth (`class::pose_at_birth`).
    born: Value,
    tasks: mpsc::Sender<Task<'a>>,
    done: mpsc::Receiver<Result<Series, String>>,
}

impl<'a> Waiter<'a> {
    fn start<'env>(
        scope: &'a thread::Scope<'a, 'env>,
        class: &str,
        asked_forms: &[(String, Form)],
    ) -> Result<Self, String> {
        let (tasks, to_run) = mpsc::channel::<Task<'a>>();
        let (give_back, done) = mpsc::channel();
        let (say_born, born) = mpsc::channel();
        let asked = class.to_owned();
        let semaphore_asked = asked_forms
            .iter()
            .any(|(_, f)| matches!(f, Form::Semaphore));
        let strict_timer_asked = asked_forms
            .iter()
            .any(|(_, f)| matches!(f, Form::StrictTimer));
        scope.spawn(move || {
            let posed = class::pose_at_birth(&asked);
            if semaphore_asked {
                semaphore::make();
            }
            let queue = if strict_timer_asked {
                strict_timer::make()
            } else {
                Ok(())
            };
            if say_born.send(queue.and(posed)).is_err() {
                return;
            }
            for task in to_run {
                if give_back.send(task()).is_err() {
                    return;
                }
            }
        });
        let born = born
            .recv()
            .map_err(|e| format!("the waiting thread of the class {class}: {e}"))??;
        Ok(Waiter {
            class: class.to_owned(),
            born,
            tasks,
            done,
        })
    }

    /// Runs `task` on this waiting thread, and waits for its series.
    fn run(&self, task: Task<'a>) -> Result<Series, String> {
        self.tasks.send(task).map_err(|e| self.failed(e))?;
        self.done.recv().map_err(|e| self.failed(e))?
    }

    /// The refusal of this waiting thread, `e` what failed.
    fn failed(&self, e: impl std::fmt::Display) -> String {
        format!("the waiting thread of the class {}: {e}", self.class)
    }
}

/// The class of load thread `k` among `classes`, taken in turn; `None` when there is none.
fn load_class(k: u64, classes: &[String]) -> Option<&str> {
    let count = u64::try_from(classes.len()).ok().filter(|&n| n > 0)?;
    // Under the count of `classes`, a usize: the remainder fits.
    classes.get((k % count) as usize).map(String::as_str)
}

/// Part A under one load: the waiting threads of the classes, born before the load threads, each
/// load thread in its class (`load_class`); the relative deadlines, then the grids.
pub fn run(r: &ParamsReader) -> Result<(Value, Value), String> {
    let p = params(r)?;
    let tick = bench_runner::clock_step_ns(p.tick_changes);
    let woken = AtomicBool::new(false);
    let stop = AtomicBool::new(false);
    let mut rng = SplitMix64::new(p.seed);
    let (mut series, mut raw, mut born) = (Vec::new(), Vec::new(), Vec::new());
    let mut load_classes_born = Vec::new();
    let outcome = thread::scope(|scope| {
        let waiters = p
            .conductor_classes
            .iter()
            .map(|c| Waiter::start(scope, c, &p.forms))
            .collect::<Result<Vec<_>, _>>()?;
        born = waiters
            .iter()
            .map(|w| json!({ fields::CLASS: w.class, fields::BORN: w.born }))
            .collect();
        let (say_born, load_born) = mpsc::channel();
        for k in 0..p.load_threads {
            let (stop, say_born) = (&stop, say_born.clone());
            let class = load_class(k, &p.load_classes).ok_or("a load thread with no class")?;
            scope.spawn(move || {
                let posed = class::pose_at_birth(class);
                let refused = posed.is_err();
                // The launch stops on a refusal: this thread computes nothing then.
                if say_born
                    .send(posed.map(|b| json!({ fields::CLASS: class, fields::BORN: b })))
                    .is_err()
                    || refused
                {
                    return 0;
                }
                // The launch waits until every sender is gone before it measures, and stops the load
                // only after: a sender kept while computing would block both for ever.
                drop(say_born);
                load::until(stop, p.seed.wrapping_add(k))
            });
        }
        drop(say_born);
        load_classes_born = match load_born.iter().collect::<Result<Vec<_>, _>>() {
            Ok(born) => born,
            Err(e) => {
                stop.store(true, Ordering::Relaxed);
                return Err(e);
            }
        };
        thread::sleep(Duration::from_millis(p.settle_ms));
        let measured = measure(&p, &waiters, &woken, tick, &mut rng, &mut series, &mut raw);
        stop.store(true, Ordering::Relaxed);
        // The waiting threads end when their tasks are dropped.
        drop(waiters);
        measured
    });
    outcome?;
    Ok((
        json!({
            fields::LOAD: p.load,
            fields::LOAD_THREADS: p.load_threads,
            fields::LOAD_CLASSES: load_classes_born,
            fields::CONDUCTOR_CLASSES: born,
            "class_alternation": "relative deadlines: each form runs a round in each class in turn, the class that goes first turning at every round (A-B, B-A, A-B...), from a first class drawn from the seed for the series (first_class); grids: each form runs its whole grid in each class in turn, the class that goes first drawn from the seed once for the launch, then moved on by the index of the form (in the setting, not in the shuffled order it runs in) and by the rate, so that every form alternates from one rate to the next (first_class); a pair of grids not run under the same thermal pressure is given no verdict",
            fields::CLOCK_TICK_NS: tick,
            "load_rounds_per_look": bench_runner::ROUNDS_PER_LOOK,
            fields::SETTLE_MS: p.settle_ms,
            fields::SERIES: series,
        }),
        json!(raw),
    ))
}

/// The classes in the order a series takes them: from `first` (taken modulo `classes`), each in
/// turn.
fn class_order(first: usize, classes: usize) -> impl Iterator<Item = usize> {
    (0..classes).map(move |j| (first + j) % classes)
}

/// The class that goes first on the grids of form `k` (its index in the forms of the setting,
/// not its place in the shuffled order of a rate) at the rate of index `rate_index`: the class
/// `drawn` for the launch, moved on by the form and by the rate, so that a form alternates from
/// one rate to the next and two forms of consecutive indices start apart at a rate, wherever
/// the shuffle puts them.
fn grid_first(drawn: usize, k: usize, rate_index: usize, classes: usize) -> usize {
    (drawn + k + rate_index) % classes
}

/// A first class drawn from the seed, among `classes`.
fn first_class(rng: &mut SplitMix64, classes: usize) -> usize {
    // At most `classes`, a usize: the remainder fits.
    rng.below(classes as u64) as usize
}

/// The first class of the grids of a launch, drawn from the seed, `rng` then moved past the orders
/// of the `rates_before` rates that ran in launches before this one: with no relative deadline, the
/// launches of one rate each draw what one launch of every rate draws.
fn first_grid_draw(
    rng: &mut SplitMix64,
    forms: usize,
    classes: usize,
    rates_before: usize,
) -> usize {
    let drawn = first_class(rng, classes);
    for _ in 0..rates_before {
        rng.order(forms);
    }
    drawn
}

/// Runs `waits` waits of `form` until `deadline` after each start, on the calling thread (a
/// waiting thread), into `s`, metered ([`Series::metered`]).
fn relative_chunk(
    s: Series,
    form: Form,
    d: Duration,
    waits: usize,
    woken: &AtomicBool,
) -> Result<Series, String> {
    s.metered(|s, _| {
        for _ in 0..waits {
            let deadline = Instant::now() + d;
            let back = wait(form, deadline, woken, &mut s.tally);
            s.lateness
                .push(whole_nanos(back.saturating_duration_since(deadline)));
        }
    })
}

/// Warms `form` up on the calling thread: `waits` waits of `d`, not kept.
fn warm_up(form: Form, d: Duration, waits: u64, woken: &AtomicBool) -> Result<Series, String> {
    let mut scratch = Series::new(0);
    for _ in 0..waits {
        wait(form, Instant::now() + d, woken, &mut scratch.tally);
    }
    Ok(scratch)
}

/// A whole grid of `form` at `hz` for `steps` steps, after a warm-up, on the calling thread.
fn grid_series(
    form: Form,
    hz: u64,
    steps: u64,
    warmup_waits: u64,
    woken: &AtomicBool,
) -> Result<Series, String> {
    let capacity = usize::try_from(steps).map_err(|e| e.to_string())?;
    let step = Duration::from_nanos(grid_offset_ns(1, hz));
    warm_up(form, step, warmup_waits, woken)?;
    Series::new(capacity).metered(|s, t0| {
        for n in 1..=steps {
            let deadline = t0 + Duration::from_nanos(grid_offset_ns(n, hz));
            let back = wait(form, deadline, woken, &mut s.tally);
            s.lateness
                .push(whole_nanos(back.saturating_duration_since(deadline)));
        }
    })
}

fn measure<'a>(
    p: &'a Params,
    waiters: &[Waiter<'a>],
    woken: &'a AtomicBool,
    tick: Option<f64>,
    rng: &mut SplitMix64,
    series: &mut Vec<Value>,
    raw: &mut Vec<Value>,
) -> Result<(), String> {
    let classes = waiters.len();
    for &deadline_ns in &p.deadlines_ns {
        eprintln!("{}: relative deadline {deadline_ns} ns", p.load);
        let d = Duration::from_nanos(deadline_ns);
        let target = p.waits.min((p.series_limit_ns / deadline_ns).max(1));
        // Bounded by `waits`, a setting read as a whole number of this machine's width.
        let target = usize::try_from(target).map_err(|e| e.to_string())?;
        // One series per form and class, form k in class c at k * classes + c; each moves to
        // its waiting thread for a round and comes back.
        let mut all: Vec<Option<Series>> = (0..p.forms.len() * classes)
            .map(|_| Some(Series::new(target)))
            .collect();
        for waiter in waiters {
            for &(_, form) in &p.forms {
                waiter.run(Box::new(move || warm_up(form, d, p.warmup_waits, woken)))?;
            }
        }
        let firsts: Vec<usize> = p.forms.iter().map(|_| first_class(rng, classes)).collect();
        let round = usize::try_from(p.round_waits).map_err(|e| e.to_string())?;
        let kept =
            |all: &[Option<Series>], k: usize| all[k].as_ref().map_or(0, |s| s.lateness.len());
        // The class that goes first turns at every round: A-B, then B-A, then A-B…, from the
        // first class drawn for the series.
        let mut turn = 0;
        while (0..all.len()).any(|k| kept(&all, k) < target) {
            for k in rng.order(p.forms.len()) {
                let form = p.forms[k].1;
                for c in class_order(firsts[k] + turn, classes) {
                    let slot = k * classes + c;
                    let chunk = round.min(target - kept(&all, slot));
                    if chunk == 0 {
                        continue;
                    }
                    let s = all[slot].take().ok_or("a series left its slot")?;
                    let back = waiters[c]
                        .run(Box::new(move || relative_chunk(s, form, d, chunk, woken)))?;
                    all[slot] = Some(back);
                }
            }
            turn += 1;
        }
        for (k, (id, form)) in p.forms.iter().enumerate() {
            for (c, waiter) in waiters.iter().enumerate() {
                let s = all[k * classes + c]
                    .take()
                    .ok_or("a series left its slot")?;
                let (out, samples) = s.finish(
                    id,
                    *form,
                    p.p99_9_least_waits,
                    json!({
                        fields::KIND: fields::RELATIVE,
                        fields::DEADLINE_NS: deadline_ns,
                        fields::CLASS: waiter.class,
                        fields::FIRST_CLASS: waiters[firsts[k]].class,
                    }),
                );
                series.push(out);
                raw.push(json!({ fields::FORM: id, fields::CLASS: waiter.class, fields::DEADLINE_NS: deadline_ns, fields::LATENESS_NS: samples }));
            }
        }
    }
    let mut pressure = bench_runner::notified_thermal_level();
    // A grid runs in one piece: its classes follow one another. The class that goes first is
    // drawn once for the launch, then turns with the index of the form (in the setting, not in
    // the shuffled order) and with the rate (`grid_first`): every form, W1 included, goes first
    // in each class at every other rate. The thermal
    // pressure around each grid is published: a pair whose two grids did not run under the same
    // pressure is given no verdict (`rules.rs`).
    let drawn = first_grid_draw(rng, p.forms.len(), classes, p.grid_rates_before);
    for (rate_index, &hz) in (p.grid_rates_before..).zip(&p.grid_hz) {
        let steps = p.grid_seconds * hz;
        let step_ns = grid_offset_ns(1, hz);
        for (position, k) in rng.order(p.forms.len()).into_iter().enumerate() {
            let (id, form) = (&p.forms[k].0, p.forms[k].1);
            let first = grid_first(drawn, k, rate_index, classes);
            for c in class_order(first, classes) {
                let waiter = &waiters[c];
                eprintln!("{}: grid {hz} Hz, {id}, class {}", p.load, waiter.class);
                let s = waiter.run(Box::new(move || {
                    grid_series(form, hz, steps, p.warmup_waits, woken)
                }))?;
                let missed = s.lateness.iter().filter(|&&l| l >= step_ns).count();
                let drift = drift(&s.lateness, hz, tick);
                // Read once the series is over, outside the timed waits.
                let before =
                    std::mem::replace(&mut pressure, bench_runner::notified_thermal_level());
                let (out, samples) = s.finish(
                    id,
                    form,
                    p.p99_9_least_waits,
                    json!({
                        fields::KIND: fields::GRID,
                        fields::GRID_HZ: hz,
                        fields::GRID_SECONDS: p.grid_seconds,
                        fields::STEP_NS: step_ns,
                        fields::CLASS: waiter.class,
                        fields::FIRST_CLASS: waiters[first].class,
                        "position_at_this_rate": position,
                        "missed_deadlines": missed,
                        fields::DRIFT: drift,
                        fields::THERMAL_BEFORE: before,
                        fields::THERMAL_AFTER: pressure,
                    }),
                );
                series.push(out);
                raw.push(json!({ fields::FORM: id, fields::CLASS: waiter.class, fields::GRID_HZ: hz, fields::LATENESS_NS: samples }));
            }
        }
    }
    Ok(())
}

/// The offset of deadline `n` of a grid at `hz` from its start, in whole nanoseconds:
/// `n · 10⁹ / hz`, computed from `n` each time, never by adding steps, so that the grid itself
/// does not drift.
fn grid_offset_ns(n: u64, hz: u64) -> u64 {
    n * NANOS_PER_SECOND / hz
}

/// The drift of a grid compares its first and its last `1 / DRIFT_PARTS` of the deadlines: a
/// tenth, 6 s of a 60 s grid (360 deadlines at 60 Hz), enough deadlines for a median and its
/// interquartile range at each end, and the two ends far apart. The demand fixes no share: the
/// default of the bench's author, fixed by the commit; the result names it in its fields
/// (`first_tenth_median_ns`, `last_tenth_median_ns`), as does `tenth` in `drift`: a change of
/// this value means renaming them. A grid of fewer deadlines than this has no drift verdict.
const DRIFT_PARTS: usize = 10;

/// Whether the delays accumulate over a grid: the median of the first tenth of the deadlines
/// against that of the last tenth, read by the noise rule with the step of the clock (`tick`);
/// and the least-squares slope of the delay over time, in ns per second.
fn drift(lateness: &[u64], hz: u64, tick: Option<f64>) -> Value {
    let tenth = lateness.len() / DRIFT_PARTS;
    if tenth == 0 {
        return Value::Null;
    }
    let part = |slice: &[u64]| {
        let mut sorted: Vec<f64> = slice.iter().map(|&x| x as f64).collect();
        sorted.sort_by(f64::total_cmp);
        bench_runner::median_iqr(&sorted)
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
        fields::VERDICT: match bench_runner::noise_gap((first, first_iqr), (last, last_iqr), tick) {
            Gap::FirstLower => DELAYS_GROW,
            Gap::SecondLower => DELAYS_SHRINK,
            Gap::InTheNoise | Gap::BelowTheClock => "no accumulation",
            Gap::NotMeasured => bench_runner::NOT_MEASURED,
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
        assert_eq!(
            matches!(form("W5"), Ok(Form::Semaphore)),
            cfg!(target_vendor = "apple")
        );
        assert_eq!(
            matches!(form("W6"), Ok(Form::StrictTimer)),
            cfg!(target_vendor = "apple")
        );
        assert!(form("W7").is_err());
    }

    /// W5 sleeps on its semaphore until its deadline, never before it, in a call or two.
    #[cfg(target_vendor = "apple")]
    #[test]
    fn the_semaphore_waits_until_its_deadline() {
        let woken = AtomicBool::new(false);
        let mut tally = Tally::default();
        let start = Instant::now();
        let deadline = start + Duration::from_millis(2);
        let back = wait(Form::Semaphore, deadline, &woken, &mut tally);
        assert!(back >= deadline);
        // It sleeps: a call or two (one more when it comes back a tick early), never a spin.
        assert!((1..=3).contains(&tally.calls), "{} calls", tally.calls);
        // A second wait on the same thread reuses its semaphore, and waits again.
        let again = back + Duration::from_millis(1);
        assert!(wait(Form::Semaphore, again, &woken, &mut tally) >= again);
    }

    /// The waiting thread of W5 has its semaphore before its first task, so that no timed wait
    /// makes it, even with no warm-up wait; without W5 it makes none.
    #[cfg(target_vendor = "apple")]
    #[test]
    fn the_semaphore_is_made_before_any_timed_wait() {
        let made = |forms: &[(String, Form)]| {
            let seen = AtomicBool::new(false);
            thread::scope(|scope| {
                let waiter = Waiter::start(scope, fields::UNSET, forms)?;
                let seen = &seen;
                waiter.run(Box::new(move || {
                    seen.store(semaphore::made(), Ordering::Relaxed);
                    Ok(Series::new(0))
                }))?;
                Ok::<(), String>(())
            })
            .map(|()| seen.load(Ordering::Relaxed))
        };
        assert_eq!(made(&[(fields::W5.to_owned(), Form::Semaphore)]), Ok(true));
        assert_eq!(made(&[(fields::W1.to_owned(), Form::Park)]), Ok(false));
    }

    /// W6 sleeps on its queue until its deadline, never before it, in a call or two: a queue that
    /// was not made, or a timer the system refuses, would come back at once and spin.
    #[cfg(target_vendor = "apple")]
    #[test]
    fn the_strict_timer_waits_until_its_deadline() {
        let calls = thread::scope(|scope| {
            let forms = [(fields::W6.to_owned(), Form::StrictTimer)];
            let waiter = Waiter::start(scope, fields::UNSET, &forms)?;
            waiter.run(Box::new(|| {
                let woken = AtomicBool::new(false);
                let mut series = Series::new(0);
                // The second wait arms again the timer the first one spent.
                for _ in 0..2 {
                    let deadline = Instant::now() + Duration::from_millis(2);
                    if wait(Form::StrictTimer, deadline, &woken, &mut series.tally) < deadline {
                        return Err("back before its deadline".to_owned());
                    }
                }
                Ok(series)
            }))
        })
        .map(|series| series.tally.calls);
        assert!(
            calls.as_ref().is_ok_and(|calls| (2..=6).contains(calls)),
            "{calls:?}"
        );
    }

    /// A whole launch under a load: it measures, then its load threads stop. On a thread of its own,
    /// so that a launch that never ends fails the test and does not block it.
    #[test]
    fn a_launch_under_load_ends() {
        let (say, ended) = mpsc::channel();
        thread::spawn(move || {
            let params = json!({
                fields::LOAD: "A-charge",
                fields::LOAD_THREADS: 2,
                fields::LOAD_CLASSES: ["unset"],
                fields::CONDUCTOR_CLASSES: ["unset"],
                fields::FORMS: ["W1"],
                fields::DEADLINES_NS: [1_000_000],
                fields::WAITS: 2,
                fields::SERIES_LIMIT_NS: 1_000_000_000,
                fields::ROUND_WAITS: 1,
                fields::GRID_HZ: [1000],
                fields::GRID_RATES_BEFORE: 0,
                fields::GRID_SECONDS: 1,
                fields::WARMUP_WAITS: 1,
                fields::SETTLE_MS: 1,
                fields::P99_9_LEAST_WAITS: 1000,
                fields::TICK_CHANGES: 10,
                fields::SEED: 1,
            });
            // Nobody listens any more once the test has failed.
            let _ = say.send(run(&ParamsReader::new(&params)).map(|_| ()));
        });
        assert_eq!(ended.recv_timeout(Duration::from_secs(60)), Ok(Ok(())));
    }

    /// The load threads take the classes in turn: one class for all, or a mixed load.
    #[test]
    fn the_load_threads_take_their_classes_in_turn() {
        let classes = |names: &[&str]| names.iter().map(|&n| n.to_owned()).collect::<Vec<_>>();
        let one = classes(&["critical"]);
        assert!((0..4).all(|k| load_class(k, &one) == Some("critical")));
        let mixed = classes(&["unset", "critical"]);
        let taken: Vec<_> = (0..4).map(|k| load_class(k, &mixed)).collect();
        assert_eq!(
            taken,
            [
                Some("unset"),
                Some("critical"),
                Some("unset"),
                Some("critical")
            ]
        );
        assert_eq!(load_class(0, &[]), None);
    }

    /// The class that goes first turns at every round: A-B, B-A, A-B.
    #[test]
    fn the_order_of_the_classes_turns() {
        let order = |turn: usize| class_order(1 + turn, 2).collect::<Vec<_>>();
        assert_eq!(order(0), [1, 0]);
        assert_eq!(order(1), [0, 1]);
        assert_eq!(order(2), [1, 0]);
        assert_eq!(class_order(0, 1).collect::<Vec<_>>(), [0]);
    }

    /// W1, the first form, goes first in each of two classes on two of four rates, whatever
    /// class the launch drew.
    #[test]
    fn every_form_is_balanced_over_the_rates() {
        for drawn in 0..2 {
            for k in 0..3 {
                let firsts: Vec<usize> = (0..4).map(|r| grid_first(drawn, k, r, 2)).collect();
                assert_eq!(firsts.iter().filter(|&&c| c == 0).count(), 2, "{firsts:?}");
                assert_ne!(firsts[0], firsts[1]);
            }
        }
    }

    /// A launch of the third rate alone draws the first class and the order of the forms that a
    /// launch of every rate draws for its third rate.
    #[test]
    fn a_grid_in_its_own_launch_keeps_the_draws_of_a_whole_one() {
        let (forms, classes) = (7, 3);
        for seed in 0..8 {
            let mut whole = SplitMix64::new(seed);
            let drawn = first_grid_draw(&mut whole, forms, classes, 0);
            let orders: Vec<_> = (0..3).map(|_| whole.order(forms)).collect();
            let mut alone = SplitMix64::new(seed);
            assert_eq!(first_grid_draw(&mut alone, forms, classes, 2), drawn);
            assert_eq!(alone.order(forms), orders[2]);
        }
    }

    #[test]
    fn the_grid_is_whole_nanoseconds_from_its_start() {
        assert_eq!(grid_offset_ns(1, 60), 16_666_666);
        assert_eq!(grid_offset_ns(3, 60), 50_000_000);
        assert_eq!(grid_offset_ns(144, 144), NANOS_PER_SECOND);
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

    /// A series publishes the energy of the process over its waits and its energy per frame (B8):
    /// read on macOS when the machine counts it, said not measured otherwise.
    #[test]
    fn a_series_publishes_its_energy_per_frame() {
        let woken = AtomicBool::new(false);
        let waits = 4;
        let s = relative_chunk(
            Series::new(waits),
            Form::Park,
            Duration::from_micros(200),
            waits,
            &woken,
        );
        let Ok(s) = s else {
            panic!("the waits run: {s:?}", s = s.err());
        };
        let (out, _) = s.finish("W1", Form::Park, 1, json!({}));
        // Read on macOS when the machine counts the energy; said not measured otherwise (another
        // system, or a machine that does not count it, a virtual one for example).
        if energy::process_nj().is_some() {
            assert!(out["process_energy_nj"].is_u64(), "{out}");
            assert!(out["energy_nj_per_frame"].is_f64(), "{out}");
            assert_eq!(out["energy_not_measured"], Value::Null, "{out}");
        } else {
            assert_eq!(out["energy_nj_per_frame"], Value::Null, "{out}");
            assert_eq!(out["energy_not_measured"], json!(energy::NOT_MEASURED));
        }
    }

    /// A primitive that comes back early many times in one wait: every call counted, one
    /// earliness kept, so a series never grows past its capacity during a wait.
    #[test]
    fn a_wait_keeps_one_earliness_however_often_it_comes_back_early() {
        let mut tally = Tally::default();
        let deadline = Instant::now() + Duration::from_micros(200);
        let back = until(deadline, &mut tally, |_, _| std::hint::spin_loop());
        assert!(back >= deadline);
        assert!(tally.early > 1, "{} early returns", tally.early);
        assert_eq!(tally.earliness.len(), 1);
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
        assert_eq!(drift(&flat, 100, None)["verdict"], "no accumulation");
        let growing: Vec<u64> = (0..100).map(|i| 1000 + 100 * i).collect();
        assert_eq!(drift(&growing, 100, None)["verdict"], DELAYS_GROW);
        let slope = drift(&growing, 100, None)["slope_ns_per_second"]
            .as_f64()
            .unwrap_or(0.0);
        assert!((slope - 10_000.0).abs() < 1e-6, "{slope}");
        assert_eq!(drift(&[1, 2], 100, None), Value::Null);
    }
}
