//! One run of a series (a form and a writer) for some passes: the readers, each on its own
//! thread and its own column; the writer, on a thread of its own for R2 to R4; the leader, on
//! the calling thread, which starts each pass for every reader at once, waits for all of them,
//! and writes R1 between two passes. Who writes is decided once ([`Writing::of`]).

use crate::fields;
use crate::forms::{Form, Sources};
use bench_runner::NANOS_PER_SECOND;
use bench_runner::whole_nanos;
use std::hint::black_box;
use std::sync::Barrier;
use std::sync::atomic::{AtomicBool, AtomicU8, Ordering};
use std::thread;
use std::time::{Duration, Instant};

/// The column of one reader: the values it reads, the values it writes.
pub struct Column {
    /// Read at each element.
    pub x: Vec<f32>,
    /// Written at each element.
    pub y: Vec<f32>,
}

/// When the setting is written while the readers read.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Writer {
    /// Never.
    None,
    /// Once per step, at the rate of the steps.
    Rate,
    /// Without a stop: the worst case of the rivals.
    Continuous,
}

impl Writer {
    /// Every writer, in the order of the demand.
    pub const ALL: [Writer; 3] = [Writer::None, Writer::Rate, Writer::Continuous];

    /// Its name, as the settings and the result write it.
    pub fn id(self) -> &'static str {
        match self {
            Writer::None => fields::NONE,
            Writer::Rate => fields::RATE,
            Writer::Continuous => fields::CONTINUOUS,
        }
    }

    /// The writer named `id`.
    pub fn from_id(id: &str) -> Option<Writer> {
        Writer::ALL.into_iter().find(|w| w.id() == id)
    }
}

/// How often a writer writes: once per step, or without a stop.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Schedule {
    /// Once per step, at the rate of the steps.
    Rate,
    /// Without a stop.
    Continuous,
}

/// Who writes the setting of a series, and when: the one decision, read by the run, by the
/// leader and by the result.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Writing {
    /// Nobody: R0, or any form without a writer.
    Nobody,
    /// The leader, between two passes, in exclusive: R1.
    Leader(Schedule),
    /// A thread of its own, during the reads: R2 to R4.
    Thread(Schedule),
}

impl Writing {
    /// Who writes `form`'s setting under `writer`.
    pub fn of(form: Form, writer: Writer) -> Writing {
        let schedule = match writer {
            Writer::None => return Writing::Nobody,
            Writer::Rate => Schedule::Rate,
            Writer::Continuous => Schedule::Continuous,
        };
        match form {
            Form::Local => Writing::Nobody,
            Form::Published => Writing::Leader(schedule),
            _ => Writing::Thread(schedule),
        }
    }

    /// Who writes, as the result says it.
    pub fn words(self) -> &'static str {
        match self {
            Writing::Nobody => "nobody",
            Writing::Leader(_) => "the leader, between two passes, in exclusive",
            Writing::Thread(_) => "a thread of its own, during the reads",
        }
    }
}

/// What one run of a series is asked.
pub struct Run {
    pub form: Form,
    pub writer: Writer,
    /// Passes run first and not kept, at most.
    pub warmup: u64,
    /// Past this time since the first warm-up pass, no other warm-up pass starts.
    pub warmup_limit_ns: u64,
    /// Passes kept, at most.
    pub passes: u64,
    /// Past this time since the first kept pass, no other pass starts.
    pub limit_ns: u64,
    /// The steps per second of [`Writer::Rate`].
    pub rate_hz: u64,
}

/// What one reader kept: per pass, its duration and the allocations of its thread.
#[derive(Default)]
pub struct Kept {
    pub ns: Vec<u64>,
    pub allocations: Vec<u64>,
}

/// What a run of a series gives.
pub struct Ran {
    /// One per reader, in the order of the columns.
    pub readers: Vec<Kept>,
    /// The writes made, by the writer's thread or by the leader.
    pub writes: u64,
    /// The time over which they were made, in ns.
    pub write_span_ns: u64,
    /// The allocations of the writer's thread after its first write (none for R0 and R1).
    pub writer_allocations: Option<u64>,
    /// The warm-up passes run.
    pub warmed: u64,
    /// Whether the limit stopped the run before its passes.
    pub cut_short: bool,
}

/// What the leader tells the readers at the start of a pass.
const STOP: u8 = 0;
const WARMUP: u8 = 1;
const KEEP: u8 = 2;

/// Runs `asked` with one reader per column.
pub fn run_series(asked: &Run, columns: &mut [Column]) -> Result<Ran, String> {
    let sources = Sources::new();
    let start = Barrier::new(columns.len() + 1);
    let end = Barrier::new(columns.len() + 1);
    let next = AtomicU8::new(STOP);
    let stop_writer = AtomicBool::new(false);
    // At least one ns: a rate above a billion steps per second is a rate without a stop.
    let period_ns = (NANOS_PER_SECOND / asked.rate_hz.max(1)).max(1);
    let capacity = usize::try_from(asked.passes).unwrap_or(usize::MAX);
    let writing = Writing::of(asked.form, asked.writer);
    thread::scope(|scope| {
        let writer = match writing {
            Writing::Thread(schedule) => {
                let (sources, stop) = (&sources, &stop_writer);
                Some(scope.spawn(move || {
                    write_on_a_thread(sources, asked.form, schedule, period_ns, stop)
                }))
            }
            Writing::Nobody | Writing::Leader(_) => None,
        };
        let readers: Vec<_> = columns
            .iter_mut()
            .map(|column| {
                let (sources, start, end, next) = (&sources, &start, &end, &next);
                scope.spawn(move || read(asked.form, sources, column, start, end, next, capacity))
            })
            .collect();
        let led = lead(asked, writing, &sources, &start, &end, &next, period_ns);
        stop_writer.store(true, Ordering::Relaxed);
        // A writer asleep until its next step sees the stop now, not a whole period later.
        if let Some(w) = &writer {
            w.thread().unpark();
        }
        let readers = readers
            .into_iter()
            .map(|r| r.join().map_err(|_| "a reader stopped".to_owned()))
            .collect::<Result<Vec<_>, _>>()?;
        let (writes, write_span_ns, writer_allocations) = match writer {
            Some(w) => {
                let (writes, span, allocations) =
                    w.join().map_err(|_| "the writer stopped".to_owned())?;
                (writes, span, Some(allocations))
            }
            None => (led.writes, led.span_ns, None),
        };
        Ok(Ran {
            readers,
            writes,
            write_span_ns,
            writer_allocations,
            warmed: led.warmed,
            cut_short: led.cut_short,
        })
    })
}

/// What the leader did: its writes of R1 and their span in ns, the warm-up passes it ran, and
/// whether the limit stopped the kept passes.
struct Led {
    writes: u64,
    span_ns: u64,
    warmed: u64,
    cut_short: bool,
}

/// The leader: starts each pass for every reader at once, waits for all of them, then writes
/// R1 when it is due. The warm-up passes first, until their count or their limit, one at least
/// when any is asked; then the kept passes, until their count or their limit, one at least.
fn lead(
    run: &Run,
    writing: Writing,
    sources: &Sources,
    start: &Barrier,
    end: &Barrier,
    next: &AtomicU8,
    period_ns: u64,
) -> Led {
    let begun = Instant::now();
    let mut writes = 0;
    let mut steps = Steps::new(period_ns);
    let mut pass = |what: u8| {
        next.store(what, Ordering::Release);
        start.wait();
        end.wait();
        // Between two passes, no reader holds R1: the leader writes it in exclusive.
        if let Writing::Leader(schedule) = writing {
            let due = match schedule {
                Schedule::Continuous => true,
                Schedule::Rate => steps.due(whole_nanos(begun.elapsed())),
            };
            if due {
                writes += 1;
                sources.write(run.form, writes);
            }
        }
    };
    let mut warmed = 0;
    while warmed < run.warmup && (warmed == 0 || whole_nanos(begun.elapsed()) < run.warmup_limit_ns)
    {
        pass(WARMUP);
        warmed += 1;
    }
    let kept_since = Instant::now();
    let mut kept = 0;
    let mut cut_short = false;
    while kept < run.passes {
        if kept > 0 && whole_nanos(kept_since.elapsed()) >= run.limit_ns {
            cut_short = true;
            break;
        }
        pass(KEEP);
        kept += 1;
    }
    next.store(STOP, Ordering::Release);
    start.wait();
    Led {
        writes,
        span_ns: whole_nanos(begun.elapsed()),
        warmed,
        cut_short,
    }
}

/// One reader: a pass each time the leader starts one, its duration and its allocations kept
/// once the warm-up is over. The allocations are counted on this thread over the whole pass,
/// the taking of the source included; the duration is the loop's alone.
fn read(
    form: Form,
    sources: &Sources,
    column: &mut Column,
    start: &Barrier,
    end: &Barrier,
    next: &AtomicU8,
    capacity: usize,
) -> Kept {
    let mut kept = Kept {
        ns: Vec::with_capacity(capacity),
        allocations: Vec::with_capacity(capacity),
    };
    loop {
        start.wait();
        let what = next.load(Ordering::Acquire);
        if what == STOP {
            return kept;
        }
        let mut ns = 0;
        let counted = allocation_counter::measure(|| {
            ns = sources.pass(form, &column.x, &mut column.y);
        });
        // The column written is seen as used: no write of the loop is left out.
        black_box(&column.y);
        if what == KEEP {
            kept.ns.push(ns);
            kept.allocations.push(counted.count_total);
        }
        end.wait();
    }
}

/// The writer of R2 to R4, on a thread of its own, until told to stop: once per step at the
/// rate, or without a stop. Its writes, their span in ns, and the allocations of its thread
/// after its first write.
///
/// That first write stores the value already in place and is not counted: it only gives
/// `arc-swap` its slot on this thread (its first use allocates), out of the schedule and out of
/// the count, and out of the span, which begins after it. Asleep until its next step, the writer
/// is woken by the stop (`unpark`), so that the span ends with the run, not up to a period later.
fn write_on_a_thread(
    sources: &Sources,
    form: Form,
    schedule: Schedule,
    period_ns: u64,
    stop: &AtomicBool,
) -> (u64, u64, u64) {
    sources.write(form, 0);
    let begun = Instant::now();
    let mut writes = 0;
    let counted = allocation_counter::measure(|| match schedule {
        Schedule::Continuous => {
            while !stop.load(Ordering::Relaxed) {
                writes += 1;
                sources.write(form, writes);
            }
        }
        Schedule::Rate => {
            let mut steps = Steps::new(period_ns);
            while !stop.load(Ordering::Relaxed) {
                let now_ns = whole_nanos(begun.elapsed());
                if !steps.due(now_ns) {
                    thread::park_timeout(Duration::from_nanos(steps.next_ns - now_ns));
                    continue;
                }
                writes += 1;
                sources.write(form, writes);
            }
        }
    });
    (writes, whole_nanos(begun.elapsed()), counted.count_total)
}

/// The steps of [`Schedule::Rate`], in ns since the run began, one every `period_ns` from the
/// first period on: the one schedule of the leader (R1) and of the writer's thread (R2 to R4).
struct Steps {
    period_ns: u64,
    /// The time of the next step.
    next_ns: u64,
}

impl Steps {
    fn new(period_ns: u64) -> Self {
        Steps {
            period_ns,
            next_ns: period_ns,
        }
    }

    /// Whether a step is due at `now_ns`. When one is, the next is the first step past
    /// `now_ns`, in one division: the steps a long pass or a late wake let go by are not
    /// written twice, and are not walked one by one either.
    fn due(&mut self, now_ns: u64) -> bool {
        if now_ns < self.next_ns {
            return false;
        }
        self.next_ns = (now_ns / self.period_ns)
            .saturating_add(1)
            .saturating_mul(self.period_ns);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::forms::WRITTEN;
    use std::cell::Cell;

    fn columns(readers: usize, length: usize) -> Vec<Column> {
        (0..readers)
            .map(|_| Column {
                x: vec![1.5; length],
                y: vec![0.0; length],
            })
            .collect()
    }

    fn asked(form: Form, writer: Writer, passes: u64) -> Run {
        Run {
            form,
            writer,
            warmup: 2,
            warmup_limit_ns: u64::MAX,
            passes,
            limit_ns: u64::MAX,
            rate_hz: 1000,
        }
    }

    #[test]
    fn every_writer_is_named_once_and_read_back() {
        for writer in Writer::ALL {
            assert_eq!(Writer::from_id(writer.id()), Some(writer));
        }
        assert_eq!(Writer::from_id("sometimes"), None);
    }

    /// Each reader keeps one duration and one count per kept pass; no form allocates in a pass
    /// once warm; R1 is written by the leader, R2 to R4 by a thread of their own.
    #[test]
    fn a_run_keeps_its_passes_and_its_writes() {
        for form in Form::ALL {
            for writer in Writer::ALL {
                let mut cols = columns(2, 64);
                let ran = run_series(&asked(form, writer, 5), &mut cols);
                assert!(ran.is_ok(), "{form:?} {writer:?}");
                let Ok(ran) = ran else { return };
                assert_eq!(ran.readers.len(), 2);
                for kept in &ran.readers {
                    assert_eq!(kept.ns.len(), 5, "{form:?} {writer:?}");
                    assert_eq!(kept.allocations, [0; 5], "{form:?} {writer:?}");
                }
                assert!(!ran.cut_short);
                let writing = Writing::of(form, writer);
                let on_a_thread = matches!(writing, Writing::Thread(_));
                assert_eq!(ran.writer_allocations.is_some(), on_a_thread);
                if writing == Writing::Leader(Schedule::Continuous) {
                    // Between every two passes, warm-up included.
                    assert_eq!(ran.writes, 7);
                }
                if writing == Writing::Nobody {
                    assert_eq!(ran.writes, 0, "{form:?} {writer:?}");
                }
            }
        }
    }

    /// R0 is never written, R1 by the leader, the others by a thread; without a writer, nobody.
    #[test]
    fn who_writes_is_decided_once() {
        assert_eq!(
            Writing::of(Form::Local, Writer::Continuous),
            Writing::Nobody
        );
        assert_eq!(Writing::of(Form::Lock, Writer::None), Writing::Nobody);
        assert_eq!(
            Writing::of(Form::Published, Writer::Rate),
            Writing::Leader(Schedule::Rate)
        );
        assert_eq!(
            Writing::of(Form::Swap, Writer::Continuous),
            Writing::Thread(Schedule::Continuous)
        );
        assert_eq!(Writing::Nobody.words(), "nobody");
    }

    /// Waits until `seen`, or until `ended`: a writer that stopped writes nothing more, and its end,
    /// not the wait, is then read.
    fn wait_for(mut seen: impl FnMut() -> bool, ended: impl Fn() -> bool) {
        while !seen() && !ended() {
            thread::yield_now();
        }
    }

    /// The wait ends with the writer, its value never seen: a writer that fails fails its test,
    /// never hangs it.
    #[test]
    fn the_wait_for_a_write_ends_with_the_writer() {
        let looks = Cell::new(0);
        let never_seen = || {
            looks.set(looks.get() + 1);
            assert!(
                looks.get() <= 2,
                "the wait goes on past the end of the writer"
            );
            false
        };
        wait_for(never_seen, || looks.get() == 2);
        assert_eq!(looks.get(), 2);
    }

    /// A writer of its own writes for real, whatever the time: started without a stop, it is
    /// watched until a reader sees the value of its first counted write, then stopped; it has
    /// counted that write at least. Every form it writes, each the way its readers read it.
    #[test]
    fn a_writer_of_its_own_writes() {
        let on_a_thread = Writing::Thread(Schedule::Continuous);
        for form in Form::ALL
            .into_iter()
            .filter(|&f| Writing::of(f, Writer::Continuous) == on_a_thread)
        {
            let sources = Sources::new();
            let stop = AtomicBool::new(false);
            let written = thread::scope(|scope| {
                let writer = scope
                    .spawn(|| write_on_a_thread(&sources, form, Schedule::Continuous, 1, &stop));
                let (x, mut y) = ([1.0_f32], [0.0_f32]);
                let seen = || {
                    sources.pass(form, &x, &mut y);
                    y[0] == WRITTEN[1]
                };
                wait_for(seen, || writer.is_finished());
                stop.store(true, Ordering::Relaxed);
                writer.join()
            });
            assert!(written.is_ok_and(|(writes, _, _)| writes >= 1), "{form:?}");
        }
    }

    /// A writer at one step per second over a run far shorter: its first, uncounted write gives
    /// it no write to count, and the stop wakes it at once instead of a second later.
    #[test]
    fn a_slow_writer_counts_no_first_write_and_stops_with_the_run() {
        let mut cols = columns(1, 16);
        let mut slow = asked(Form::AtomicRelaxed, Writer::Rate, 3);
        slow.rate_hz = 1;
        let ran = run_series(&slow, &mut cols);
        assert!(ran.is_ok());
        let Ok(ran) = ran else { return };
        assert_eq!(ran.writes, 0);
        assert!(
            ran.write_span_ns < NANOS_PER_SECOND / 2,
            "{}",
            ran.write_span_ns
        );
    }

    /// A step is due once its time is reached; the steps let go by are skipped at once.
    #[test]
    fn a_step_is_due_once_and_the_steps_let_go_by_are_skipped() {
        let mut steps = Steps::new(10);
        assert!(!steps.due(9));
        assert!(steps.due(10));
        assert!(!steps.due(19));
        assert!(steps.due(55));
        assert_eq!(steps.next_ns, 60);
        assert!(!steps.due(59));
    }

    /// Past the limits, the run stops with one warm-up pass and one kept pass at least.
    #[test]
    fn the_limits_cut_a_run_after_one_pass_of_each() {
        let mut cols = columns(1, 16);
        let mut cut = asked(Form::Local, Writer::None, 1000);
        cut.limit_ns = 0;
        cut.warmup_limit_ns = 0;
        let ran = run_series(&cut, &mut cols);
        assert!(ran.as_ref().is_ok_and(|r| r.cut_short && r.warmed == 1));
        assert!(ran.is_ok_and(|r| r.readers[0].ns.len() == 1));
        cut.warmup = 0;
        let unwarmed = run_series(&cut, &mut cols);
        assert!(unwarmed.is_ok_and(|r| r.warmed == 0));
    }
}
