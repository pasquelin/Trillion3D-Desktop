//! The journal of a host without a track: its drain is a task of the service, posted by a lot or
//! by the loop on its way to sleep, and the loop asleep is woken by the first record written,
//! which runs no lot; a drain the scheduler refuses there is posted again at a due of its own,
//! still without a lot. One host at a time in this process: the journal wakes the loop of the
//! host that runs. The host runs on a project of its own, its three folders of the user given as
//! facts (`common::Project`): nothing of the person running the test is read or written.

mod common;

use core::num::NonZeroU32;
use std::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering, fence};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use t3dd_base::{RawHandle, TickIndex};
use t3dd_engine::settings::foundation::JournalSettings;
use t3dd_engine::{HostState, LoopWaker, RunningHost};
use t3dd_journal::{
    JournalEntry, JournalFilter, JournalGap, JournalLevel, JournalSettingsValues, JournalSink,
    SubjectFilter,
};
use t3dd_reflect::value_as;
use t3dd_tasks::{Band, TaskContext, TaskError, TaskKind, TaskPayload};

use self::common::{LOOKS, Project, text, wait_for, wait_for_line, wait_for_value};

/// The hosts share the globals of the foundation: one test at a time.
static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// The guard of the test that runs.
fn alone() -> MutexGuard<'static, ()> {
    ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The loop of a host served on a thread of its own, until it ends: stopped and joined when
/// dropped, a test that fails included, so that the host and its hold of the waker of the
/// journal are let go.
struct Served {
    state: Arc<HostState>,
    waker: Arc<LoopWaker>,
    done: Arc<AtomicBool>,
    serving: Option<std::thread::JoinHandle<RunningHost>>,
}

impl Served {
    /// Runs the loop of `host` on a thread of its own.
    fn start(mut host: RunningHost) -> Self {
        let state = Arc::clone(host.state());
        let waker = Arc::clone(host.service_loop_waker());
        let done = Arc::new(AtomicBool::new(false));
        let stop = Arc::clone(&done);
        let serving = std::thread::spawn(move || {
            host.service_loop()
                .run_until(&|_| stop.load(Ordering::Acquire));
            host
        });
        Self {
            state,
            waker,
            done,
            serving: Some(serving),
        }
    }
}

impl Drop for Served {
    fn drop(&mut self) {
        self.done.store(true, Ordering::Release);
        self.waker.wake();
        if let Some(serving) = self.serving.take() {
            let _ended = serving.join();
        }
    }
}

/// The counts of a loop at rest.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RestCounts {
    lots: u64,
    sleeps: u64,
    journal_wakes: u64,
    drains_posted: u64,
}

/// What one look at a loop and at the journal reads: the four facts of a rest, and the counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct RestLook {
    /// The loop is parked, or about to be, nothing to do.
    asleep: bool,
    /// The wake of the journal is armed: no wake of this rest is on its way.
    armed: bool,
    /// A drain of the journal is posted and not ended.
    drain_on_its_way: bool,
    /// A ring of the journal is marked as holding records.
    ring_marked: bool,
    counts: RestCounts,
}

impl RestLook {
    /// Looks at the loop of `state` and at the journal.
    fn of(state: &HostState) -> Self {
        let armed = t3dd_journal::idle_wake_armed();
        // The arming read, then the rest: an arming of the loop seen here comes with what the
        // loop did before it.
        fence(Ordering::Acquire);
        Self {
            armed,
            asleep: state.asleep(),
            drain_on_its_way: t3dd_engine::journal_drain_on_its_way(),
            ring_marked: t3dd_journal::any_ring_pending(),
            counts: RestCounts {
                lots: state.lots(),
                sleeps: state.sleeps(),
                journal_wakes: state.journal_wakes(),
                drains_posted: state.drains_posted(),
            },
        }
    }

    /// Whether the loop rests: asleep and armed, so that no wake of this rest is on its way,
    /// no drain on its way, no ring marked.
    fn at_rest(&self) -> bool {
        self.asleep && self.armed && !self.drain_on_its_way && !self.ring_marked
    }
}

/// Waits for the loop of `state` at rest, and reads its counts there: two looks in a row that
/// find it at rest and read the same facts and the same counts.
fn counts_at_rest(state: &HostState, what: &str) -> RestCounts {
    wait_for_value(what, || {
        let first = RestLook::of(state);
        (first.at_rest() && RestLook::of(state) == first).then_some(first.counts)
    })
}

/// The channel of the records the tests write at rest.
const AT_REST: &str = "test.journal";

/// The text of the records the tests write at rest, as the file of the journal holds it.
const RECORD_AT_REST: &str = "a record written while the loop rests";

/// The records written at rest by the tests of the process, each at a step of its own, which
/// names it in the history.
static RECORDS_AT_REST: AtomicU64 = AtomicU64::new(0);

/// A record written at rest, and where to find it in the history.
#[derive(Clone, Copy, Debug)]
struct RecordAtRest {
    /// The newest number of the history before it was written.
    after: u64,
    /// Its step, its own.
    tick: TickIndex,
}

/// Counts what a read of the history gives.
struct Found(usize);

impl JournalSink for Found {
    fn record(&mut self, _entry: &JournalEntry<'_>) {
        self.0 += 1;
    }
    fn gap(&mut self, _gap: &JournalGap) {}
}

impl RecordAtRest {
    /// Writes a record at the level of the errors, kept whatever the level of the channels, at
    /// a step of its own.
    fn write() -> Self {
        let after = t3dd_journal::newest_sequence();
        let tick = TickIndex(RECORDS_AT_REST.fetch_add(1, Ordering::Relaxed));
        let subject = RawHandle::new(0, NonZeroU32::MIN);
        t3dd_journal::journal!(
            error,
            "test.journal",
            subject = subject,
            tick = tick,
            "a record written while the loop rests"
        );
        Self { after, tick }
    }

    /// Whether the record reached the history.
    fn in_history(self) -> bool {
        let filter = JournalFilter {
            channel: Some(AT_REST),
            subject: Some(SubjectFilter::Tick(self.tick)),
            ..JournalFilter::ALL
        };
        let mut found = Found(0);
        t3dd_journal::read_after(self.after, &filter, &mut found);
        found.0 > 0
    }

    /// Waits for the record in the history, failing as a loss, with what `state` shows, when
    /// it does not come.
    fn wait_in_history(self, state: &HostState, what: &str) {
        if (0..LOOKS).any(|_| {
            let found = self.in_history();
            if !found {
                std::thread::yield_now();
            }
            found
        }) {
            return;
        }
        panic!(
            "{what}: a loss, the record is not in the history; then {:?}",
            RestLook::of(state)
        );
    }
}

/// Writes a record while the loop of `state` rests, and waits for the wake of the journal it
/// gives. Fails when the wake does not come, saying whether the rest was taken wrongly (the
/// record is in the history: a drain on its way took it, and no wake was due) or the record is
/// lost (not in the history), with what the loop and the journal show then.
fn a_record_wakes_the_loop_at_rest(state: &HostState, what: &str) -> (RestCounts, RecordAtRest) {
    let before = counts_at_rest(state, what);
    let record = RecordAtRest::write();
    for _ in 0..LOOKS {
        if state.journal_wakes() > before.journal_wakes {
            return (before, record);
        }
        std::thread::yield_now();
    }
    let look = RestLook::of(state);
    let case = if record.in_history() {
        "a rest taken wrongly: the record is in the history, drained without a wake"
    } else {
        "a loss: the record is not in the history"
    };
    panic!(
        "{what}: the wake of the journal does not come; {case}; then {look:?}, before {before:?}"
    );
}

#[test]
fn a_record_wakes_the_loop_asleep_and_is_drained_off_its_lots() {
    let _alone = alone();
    let project = Project::new(None);
    let file = project.root.join("journal.log");
    let journal = format!("journal.file={}", text(&file));
    let host = project.launch(
        &[
            "--set",
            &journal,
            "--set",
            "memory.pressure.poll_interval_ms=0",
        ],
        &[],
    );
    let served = Served::start(host);
    // Asleep, the records of its start drained: nothing is due, no wake waits.
    let (before, record) = a_record_wakes_the_loop_at_rest(&served.state, "the sleep of the loop");
    record.wait_in_history(&served.state, "the record drained");
    wait_for_line(&file, RECORD_AT_REST, || {});
    // Drained off the lots: the loop posted the drain on its way back to sleep.
    let after = counts_at_rest(&served.state, "the rest after the record");
    assert_eq!(after.lots, before.lots, "a wake of the journal runs no lot");
}

/// Every task that holds a place of the reserve may end.
static HOLDS_RELEASED: AtomicBool = AtomicBool::new(false);

/// The tasks that held a place of the reserve and ended.
static HOLDS_ENDED: AtomicUsize = AtomicUsize::new(0);

/// Holds its place in the reserve of tasks of fixed payload until the test lets every place go.
fn hold_a_place(_: &TaskContext<'_>, _: TaskPayload) {
    while !HOLDS_RELEASED.load(Ordering::Acquire) {
        std::thread::yield_now();
    }
    HOLDS_ENDED.fetch_add(1, Ordering::AcqRel);
}

/// The task that holds a place of the reserve.
static HOLD_A_PLACE: TaskKind = TaskKind {
    name: "test.hold_a_place",
    run: hold_a_place,
};

/// Lets every place of the reserve go when dropped, a test that fails included.
struct ReleaseHolds;

impl Drop for ReleaseHolds {
    fn drop(&mut self) {
        HOLDS_RELEASED.store(true, Ordering::Release);
    }
}

/// Keeps the channels the journal lists no level for, those of the scheduler and of the facade
/// among them, under the level of the errors, which they do not write: their records wake no
/// loop while it lives. The values of the journal given back when dropped, a test that fails
/// included.
struct QuietChannels(JournalSettingsValues);

impl QuietChannels {
    /// The channels kept quiet, `values` the values of the journal in force.
    fn new(values: JournalSettingsValues) -> Self {
        t3dd_journal::apply_journal_settings(&JournalSettingsValues {
            unlisted_level: JournalLevel::Error,
            ..values
        });
        Self(values)
    }
}

impl Drop for QuietChannels {
    fn drop(&mut self) {
        t3dd_journal::apply_journal_settings(&self.0);
    }
}

#[test]
fn a_drain_refused_at_rest_is_posted_again() {
    let _alone = alone();
    // The reserve of tasks of fixed payload at its fewest places, which the test fills.
    let project = Project::new(Some(
        "format = \"t3dd.settings.v1\"\n[values]\n\"task.fixed_task_slots.per_participant\" = 1\n\"task.fixed_task_slots.least\" = 64\n",
    ));
    let file = project.root.join("journal.log");
    let journal = format!("journal.file={}", text(&file));
    let host = project.launch(
        &[
            "--set",
            &journal,
            "--set",
            "memory.pressure.poll_interval_ms=0",
        ],
        &[],
    );
    let values = match host
        .settings()
        .current(JournalSettings::DECL, None)
        .and_then(|values| value_as::<JournalSettings>(values))
    {
        Some(settings) => settings.values(),
        None => panic!("the settings of the journal are inscribed"),
    };
    let scheduler = Arc::clone(host.scheduler());
    let served = Served::start(host);
    let before = counts_at_rest(&served.state, "the rest of the loop");
    // No drain on its way: one would drain, of itself, what is written while it runs, and no
    // post would be refused. A drain holds its place of the reserve until it ends.
    wait_for("no task in the reserve", || {
        scheduler.status().pool_in_use == 0
    });
    HOLDS_RELEASED.store(false, Ordering::Release);
    HOLDS_ENDED.store(0, Ordering::Release);
    let release = ReleaseHolds;
    let capacity = scheduler.status().pool_capacity;
    let mut held = 0;
    let refused = (0..=capacity).find_map(|_| {
        let posted = scheduler.spawn_fixed(&HOLD_A_PLACE, TaskPayload::default(), Band::Deferred);
        held += usize::from(posted.is_ok());
        posted.err()
    });
    assert_eq!(refused, Some(TaskError::PoolFull), "the reserve is full");
    // From the refusal to the line in the file, no other ring writes: what posts the drain
    // again is the due alone.
    let quiet = QuietChannels::new(values);
    // A record at rest: the journal wakes the loop, whose post of the drain is refused; the loop
    // rests again, armed, the record in its ring, no drain on its way.
    let record = RecordAtRest::write();
    let at_refusal = wait_for_value("the post of the drain refused", || {
        let first = RestLook::of(&served.state);
        let refused_at_rest = first.asleep
            && first.armed
            && first.ring_marked
            && !first.drain_on_its_way
            && first.counts.journal_wakes > before.journal_wakes
            && first.counts.drains_posted == before.drains_posted;
        (refused_at_rest && RestLook::of(&served.state) == first).then_some(first.counts)
    });
    // The reserve free again: at its retry due, the loop posts the drain, which takes the
    // record.
    drop(release);
    wait_for("every place of the reserve let go", || {
        HOLDS_ENDED.load(Ordering::Acquire) == held
    });
    record.wait_in_history(&served.state, "the drain posted again");
    wait_for_line(&file, RECORD_AT_REST, || {});
    assert_eq!(
        served.state.journal_wakes(),
        at_refusal.journal_wakes,
        "nothing woke the loop between the refusal and the line in the file: the due posted the drain"
    );
    drop(quiet);
    let after = counts_at_rest(&served.state, "the rest after the drain");
    assert_eq!(
        (after.lots, after.sleeps),
        (before.lots, before.sleeps),
        "the journal runs no lot and counts no sleep: {before:?} then {after:?}"
    );
    assert_eq!(
        after.drains_posted,
        before.drains_posted + 1,
        "one drain posted, again: {before:?} then {after:?}"
    );
}
