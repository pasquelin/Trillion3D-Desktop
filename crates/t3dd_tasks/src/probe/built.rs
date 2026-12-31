//! The probe itself, built only with the option `allocation-probe`: the measure around the
//! tasks, which the program gave, and the tasks seen allocating. A file of its own, named in
//! `tools/hors-livre.tsv`, so that the check of the shipped builds tells it.

use core::cell::Cell;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::{Mutex, OnceLock};

use t3dd_base::sync::MutexThroughPoison;

use super::ProbedTask;

/// Runs the work it is given, once, and answers the bytes the calling thread, and it alone,
/// asked of the heap meanwhile. A measure may run inside another, whose answer then holds its
/// bytes too.
pub type ThreadMeasure = fn(&mut dyn FnMut()) -> u64;

thread_local! {
    /// The bytes measured apart on this thread, inside the task it runs: those of the tasks run
    /// inside it, their notes with them, and those of the scheduler (`outside`).
    static APART: Cell<u64> = const { Cell::new(0) };
}

/// The measure of the program, given once.
static MEASURE: OnceLock<ThreadMeasure> = OnceLock::new();

/// Fixed (structure): the names of tasks the probe keeps: several times those of the engine. A
/// table of this size, made when the program is built, asks nothing of the heap while a frame
/// runs; one name more is counted, never lost in silence (`ProbeStatus::full`).
const NAMES_MOST: usize = 256;

/// The tasks seen allocating: written only when a task allocated, on that path of
/// diagnosis; read by the command.
static SEEN: Mutex<SeenTable> = Mutex::new(SeenTable::new());

/// What the probe keeps of one task: `ProbedTask`, its name not copied.
#[derive(Clone, Copy)]
struct Noted {
    task: &'static str,
    runs: u64,
    bytes: u64,
}

/// The table of the tasks seen allocating, of a fixed size: its places filled first to last.
struct SeenTable {
    places: [Option<Noted>; NAMES_MOST],
    /// The runs that allocated of tasks that found no place.
    left_out: u64,
}

impl SeenTable {
    const fn new() -> Self {
        Self {
            places: [None; NAMES_MOST],
            left_out: 0,
        }
    }

    /// Notes that `name` allocated `bytes`, in its place or the first free one. Without
    /// allocation.
    fn note(&mut self, name: &'static str, bytes: u64) {
        let place = self
            .places
            .iter_mut()
            .find(|place| place.is_none_or(|noted| noted.task == name));
        let Some(place) = place else {
            self.left_out = self.left_out.saturating_add(1);
            return;
        };
        let noted = place.get_or_insert(Noted {
            task: name,
            runs: 0,
            bytes: 0,
        });
        noted.runs = noted.runs.saturating_add(1);
        noted.bytes = noted.bytes.saturating_add(bytes);
    }
}

/// Gives the probe the measure of the program: `allocation_counter::measure`, whose
/// `bytes_total` it answers. Whether it was the first: a second is refused, the first stays.
///
/// The measure must run the work it is given: a task it does not run panics. That of
/// `allocation-counter` nests less than 64 deep on a thread: a task run inside another adds one.
pub fn install_allocation_probe(measure: ThreadMeasure) -> bool {
    MEASURE.set(measure).is_ok()
}

/// Runs `body`, the task `name`, inside the measure of this thread, when the probe counts: a
/// task that asked for more than what was measured apart inside it is named, with its own
/// bytes. A panic of `body` goes on once the task is counted.
#[inline]
pub(crate) fn probed<T>(name: &'static str, body: impl FnOnce() -> T) -> T {
    let Some(measure) = MEASURE.get().copied() else {
        return body();
    };
    let apart_before = APART.replace(0);
    let (asked, made) = measured(measure, body);
    let own = asked.saturating_sub(APART.get());
    let noted = if own > 0 {
        measured(measure, || record(name, own)).0
    } else {
        0
    };
    // All this task asked for, its note with it, is not the own of a task around it.
    APART.set(apart_before.saturating_add(asked).saturating_add(noted));
    made.unwrap_or_else(|panic| resume_unwind(panic))
}

/// Runs `body`, whose allocations are the scheduler's and no task's (a zone of the
/// profiler): taken off the task this thread runs.
#[inline]
pub(crate) fn outside<T>(body: impl FnOnce() -> T) -> T {
    let Some(measure) = MEASURE.get().copied() else {
        return body();
    };
    let (asked, made) = measured(measure, body);
    APART.set(APART.get().saturating_add(asked));
    made.unwrap_or_else(|panic| resume_unwind(panic))
}

/// The bytes `measure` saw this thread ask for while `body` ran, and what `body` made. Its
/// panic is caught inside the measure, which always ends.
fn measured<T>(measure: ThreadMeasure, body: impl FnOnce() -> T) -> (u64, std::thread::Result<T>) {
    let mut body = Some(body);
    let mut made = None;
    let asked = measure(&mut || {
        if let Some(body) = body.take() {
            made = Some(catch_unwind(AssertUnwindSafe(body)));
        }
    });
    let Some(made) = made else {
        panic!("the measure given to the probe of allocation did not run the task");
    };
    (asked, made)
}

/// Notes that `name` allocated `bytes`.
fn record(name: &'static str, bytes: u64) {
    SEEN.locked().note(name, bytes);
}

/// What the probe saw.
pub(crate) struct Seen {
    /// Whether the probe counts.
    pub counting: bool,
    /// The tasks seen, in the order they were.
    pub tasks: Vec<ProbedTask>,
    /// Whether every place of the table is taken.
    pub full: bool,
    /// The runs that allocated of tasks that found no place.
    pub left_out: u64,
}

/// Whether the probe counts, and the tasks seen. The table is copied under its lock, its names
/// written out after it: a task that ends meanwhile waits for no allocation.
pub(crate) fn seen() -> Seen {
    let (places, left_out) = {
        let seen = SEEN.locked();
        (seen.places, seen.left_out)
    };
    let tasks = places
        .iter()
        .flatten()
        .map(|noted| ProbedTask {
            task: noted.task.to_owned(),
            runs: noted.runs,
            bytes: noted.bytes,
        })
        .collect();
    Seen {
        counting: MEASURE.get().is_some(),
        tasks,
        full: places.iter().all(Option::is_some),
        left_out,
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::NanoDuration;

    use super::*;
    use crate::fixed::{TaskKind, TaskPayload};
    use crate::participant::{AttachedRole, SchedulerConfig, TaskContext, TaskError};
    use crate::queue::Band;
    use crate::test_support::threadless_on_one_core;
    use crate::threads::CoreOccupancy;

    thread_local! {
        /// The measures open on this thread.
        static OPEN: Cell<u32> = const { Cell::new(0) };
    }

    /// A measure that must end, as that of `allocation-counter` must: a panic that crossed it
    /// would leave it open on the thread. It answers the bytes of one allocation.
    fn counted(work: &mut dyn FnMut()) -> u64 {
        OPEN.set(OPEN.get() + 1);
        work();
        OPEN.set(OPEN.get() - 1);
        1
    }

    fn panics(_: &TaskContext<'_>, _: TaskPayload) {
        panic!("the task of the test panics")
    }

    static PANICS: TaskKind = TaskKind {
        name: "test.posted_panics",
        run: panics,
    };

    /// A task posted out of a graph lets its panic through to the thread that runs it: the measure
    /// ends all the same, and the task is named with its bytes.
    #[test]
    fn a_panic_never_crosses_the_measure() -> Result<(), TaskError> {
        assert!(install_allocation_probe(counted));
        let scheduler = threadless_on_one_core(&SchedulerConfig::for_tests(0, 0));
        let role = AttachedRole::Participant("test");
        let mut me = scheduler.attach_current_thread(role, CoreOccupancy::Sleeping)?;
        scheduler.spawn_fixed(&PANICS, TaskPayload::default(), Band::Frame)?;
        let pumped = catch_unwind(AssertUnwindSafe(|| me.pump(NanoDuration(u64::MAX))));
        assert!(pumped.is_err(), "the panic of the task is lost");
        assert_eq!(OPEN.get(), 0, "the panic left a measure open");
        let named = seen()
            .tasks
            .into_iter()
            .find(|task| task.task == PANICS.name);
        assert!(named.is_some_and(|task| (task.runs, task.bytes) == (1, 1)));
        Ok(())
    }

    /// The table keeps its size: once every place is taken, a new name is counted as left out, a
    /// name it has goes on, and no note asks anything of the heap. Fault seen failing: a list
    /// that grows with the names.
    #[test]
    fn the_table_of_the_tasks_keeps_its_size() {
        // As many names as places and one more: a text of one letter more each.
        static LETTERS: [u8; NAMES_MOST + 1] = [b'a'; NAMES_MOST + 1];
        let letters = core::str::from_utf8(&LETTERS).unwrap_or_default();
        let mut table = SeenTable::new();
        let asked = t3dd_base::test_support::allocations_of!(|| {
            for length in 1..=NAMES_MOST {
                table.note(letters.get(..length).unwrap_or_default(), 8);
            }
            table.note(letters, 8);
            table.note("a", 8);
        });
        assert_eq!(asked, 0);
        assert!(table.places.iter().all(Option::is_some));
        assert_eq!(table.left_out, 1);
        let first = table.places.first().copied().flatten();
        assert!(first.is_some_and(|noted| (noted.runs, noted.bytes) == (2, 16)));
    }
}
