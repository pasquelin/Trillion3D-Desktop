//! The times of whole commits (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/015-gpu-temps-gpu-marqueurs-diagnostic-en.md`
//! §3.21; F16k of the annex of §10): the start and the end the card gives of each commit, the
//! fallback of a card that gives no time between two passes.
//!
//! - **Metal 4**: the commit feedback states both; its block notes them before it returns its mark,
//!   so a value the queue reached has the times of its last commit noted.
//! - **Metal 3**: the command buffer states both once it is completed, a moment after its value is
//!   reached: it is held until then, and read by the reader of the times.
//!
//! Both are the host time, in seconds, brought to the ticks of the clock of the card by the
//! difference of the two clocks at their last common reading
//! ([`BridgeDevice::sample_timestamp_clock`]). Nothing is noted but for the submissions whose times
//! are asked (`NativeBatch::ask_times`): another pays one test, and its block two reads. An asked
//! one pays one push per commit, of a queue reserved once, and allocates nothing.
//!
//! A submission has its times whole or not at all. One that presents makes several commits, and
//! nothing written orders their feedbacks: the last may come first, and it alone has the queue
//! reach the value. So each commit says how many its submission makes; the reader waits for the
//! feedback of them all, sorts them, and gives none when one is missing: a queue full, a commit
//! that failed.

use std::sync::OnceLock;

use crossbeam_queue::ArrayQueue;
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{MTL4CommitFeedback, MTLCommandBuffer, MTLCommandBufferStatus};

use crate::BridgeError;
use crate::device::BridgeDevice;
use crate::queue::NativeQueue;

/// A command buffer of Metal 3 committed, held to read its times.
#[derive(Debug)]
struct Committed(Retained<ProtocolObject<dyn MTLCommandBuffer>>);

// SAFETY: P225 — a committed command buffer is encoded in no more: the batch that made it only lets
// go of it, by an atomic count; the reader alone sends it messages, two readings of its state, one
// thread at a time, since the queue that holds it gives it by possession (the rule of P173).
unsafe impl Send for Committed {}

/// What states the times of a commit.
#[derive(Debug)]
enum Source {
    /// Stated already: the start and the end, in seconds of the host.
    Stated { start: f64, end: f64 },
    /// Stated by the command buffer once it is completed.
    Buffer(Committed),
}

/// One commit whose times the card gives, or will give.
#[derive(Debug)]
struct TimedCommit {
    /// The value its submission signals on its queue.
    value: u64,
    /// How many commits that submission makes.
    commits: u32,
    source: Source,
}

/// What the card says of the times of a submission.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CommitTimes {
    /// A commit has no feedback yet, or is not completed: asked again later.
    NotYet,
    /// The card did not give those of each of its commits.
    Lost,
    /// The reader holds them all.
    Ready,
}

/// The reader of the times of the commits of one queue: what it took and has not used yet. Empty,
/// it holds no memory; reserved once, at its first use.
#[derive(Debug, Default)]
pub struct CommitReader {
    /// The commits taken, of the submission asked or after it.
    taken: Vec<TimedCommit>,
    /// The start and the end of the commits of the submission read, in the ticks of the clock of
    /// the card, the last to start first.
    ready: Vec<(u64, u64)>,
}

impl CommitReader {
    /// The start and the end, in the ticks of the clock of the card, of the next commit of the
    /// submission read, in the order the card began them.
    pub fn next_commit(&mut self) -> Option<(u64, u64)> {
        self.ready.pop()
    }

    /// Takes from `log` the commits of the submission of `value` and after it, those before let go.
    fn take(&mut self, log: &ArrayQueue<TimedCommit>, value: u64) {
        if self.taken.capacity() == 0 {
            self.taken.reserve_exact(log.capacity());
            self.ready.reserve_exact(log.capacity());
        }
        self.taken.retain(|commit| commit.value >= value);
        while self.taken.len() < log.capacity()
            && let Some(commit) = log.pop()
        {
            if commit.value >= value {
                self.taken.push(commit);
            }
        }
    }

    /// Reads the submission of `value`, each commit by `times`: whole, or none of it.
    fn read(
        &mut self,
        value: u64,
        times: impl Fn(&TimedCommit) -> Result<(u64, u64), CommitTimes>,
    ) -> CommitTimes {
        self.ready.clear();
        let mut lost = false;
        let mut missing = None;
        for commit in self.taken.iter().filter(|commit| commit.value == value) {
            missing = Some(missing.unwrap_or(commit.commits).saturating_sub(1));
            match times(commit) {
                Ok(times) => self.ready.push(times),
                Err(CommitTimes::NotYet) => {
                    self.ready.clear();
                    return CommitTimes::NotYet;
                }
                Err(_) => lost = true,
            }
        }
        self.taken.retain(|commit| commit.value != value);
        if lost || missing != Some(0) {
            self.ready.clear();
            return CommitTimes::Lost;
        }
        self.ready
            .sort_unstable_by_key(|&times| core::cmp::Reverse(times));
        CommitTimes::Ready
    }
}

/// The commits of a queue whose times wait for their reader; empty until they are asked.
#[derive(Debug, Default)]
pub(crate) struct CommitLog(OnceLock<ArrayQueue<TimedCommit>>);

impl CommitLog {
    /// Notes the commits from now on, `places` at most not read. Once: a second call does nothing.
    fn open(&self, places: usize) {
        let _ = self.0.get_or_init(|| ArrayQueue::new(places));
    }

    /// Notes the times `feedback` states of a commit of the submission of `value`, which makes
    /// `commits`.
    pub(crate) fn note_feedback(
        &self,
        (value, commits): (u64, u32),
        feedback: &ProtocolObject<dyn MTL4CommitFeedback>,
    ) {
        if let Some(log) = self.0.get() {
            let source = Source::Stated {
                start: feedback.GPUStartTime(),
                end: feedback.GPUEndTime(),
            };
            // Full: the reader finds a commit missing, and gives no time for this value.
            let _ = log.push(TimedCommit {
                value,
                commits,
                source,
            });
        }
    }

    /// Holds `buffer`, about to be committed for `value` with the others of the `commits` of its
    /// submission, to read its times.
    pub(crate) fn note_buffer(
        &self,
        (value, commits): (u64, u32),
        buffer: &Retained<ProtocolObject<dyn MTLCommandBuffer>>,
    ) {
        if let Some(log) = self.0.get() {
            let source = Source::Buffer(Committed(Retained::clone(buffer)));
            // Full: as above.
            let _ = log.push(TimedCommit {
                value,
                commits,
                source,
            });
        }
    }
}

/// Fixed (structure): the nanoseconds of a second, as a float.
const NANOS_PER_SECOND: f64 = 1e9;

/// `seconds` of the host in whole nanoseconds; `None` when the card stated none.
#[expect(
    clippy::cast_possible_truncation,
    clippy::cast_sign_loss,
    reason = "positive, and years of nanoseconds lie far below 2^63"
)]
fn nanos_of(seconds: f64) -> Option<u64> {
    (seconds.is_finite() && seconds > 0.0).then_some((seconds * NANOS_PER_SECOND) as u64)
}

impl BridgeDevice {
    /// Makes room for the times of the commits asked from now on (`NativeBatch::ask_times`),
    /// `places` per queue at most not read yet, the fallback of a card that gives no time between two passes. Makes the clock of
    /// the card readable when no place of timestamps was reserved. Off the image: it allocates,
    /// once; a second call does nothing.
    ///
    /// Refused for no place (`gpu.invalid_description`).
    pub fn time_commits(&self, places: u32) -> Result<(), BridgeError> {
        if places == 0 {
            return Err(BridgeError::InvalidDescription);
        }
        self.counters().clock_alone();
        self.sample_timestamp_clock()?;
        self.timelines()
            .commit_logs()
            .for_each(|log| log.open(places as usize));
        Ok(())
    }

    /// Reads into `reader`, that of `queue`, the times of the commits of the submission of `value`,
    /// which `queue` reached: all of them, or none. No wait; the reader allocates once, at its first
    /// use.
    pub fn read_commits(
        &self,
        queue: NativeQueue,
        value: u64,
        reader: &mut CommitReader,
    ) -> CommitTimes {
        let timelines = self.timelines();
        let Some(log) = timelines.commit_log(queue).and_then(|log| log.0.get()) else {
            return CommitTimes::Lost;
        };
        // Before the log is read: what each block noted, it noted before it returned its mark.
        if !timelines.feedback_up_to(queue, value) {
            return CommitTimes::NotYet;
        }
        reader.take(log, value);
        reader.read(value, |commit| self.times_of(commit))
    }

    /// The times of `commit`, in the ticks of the clock of the card.
    fn times_of(&self, commit: &TimedCommit) -> Result<(u64, u64), CommitTimes> {
        let (start, end) = match &commit.source {
            Source::Stated { start, end } => (*start, *end),
            Source::Buffer(Committed(buffer)) => match buffer.status() {
                MTLCommandBufferStatus::Completed => (buffer.GPUStartTime(), buffer.GPUEndTime()),
                MTLCommandBufferStatus::Error => return Err(CommitTimes::Lost),
                _ => return Err(CommitTimes::NotYet),
            },
        };
        let ticks = |seconds| nanos_of(seconds).and_then(|nanos| self.ticks_of_host(nanos));
        match (ticks(start), ticks(end)) {
            (Some(start), Some(end)) if start <= end => Ok((start, end)),
            _ => Err(CommitTimes::Lost),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::common::paths;
    use crate::device::tests::{send, wait_done};
    use crate::encode::BufferFill;
    use crate::encode::tests::Stage;
    use crate::test_support::Must;

    /// Fixed (test): the bytes the timed batch fills.
    const FILLED: u64 = 4096;

    #[test]
    fn a_time_the_card_did_not_state_is_none() {
        assert_eq!(nanos_of(1.5), Some(1_500_000_000));
        for absent in [0.0, -1.0, f64::NAN, f64::INFINITY] {
            assert_eq!(nanos_of(absent), None);
        }
    }

    /// A commit of the submission of `value`, which makes `commits`, that states `start` and `end`.
    fn stated(value: u64, commits: u32, [start, end]: [f64; 2]) -> TimedCommit {
        let source = Source::Stated { start, end };
        TimedCommit {
            value,
            commits,
            source,
        }
    }

    /// A submission that presents makes two commits, whose feedbacks come in any order, those of
    /// another between them: its times are both, in the order of the card, or none. Faults seen
    /// failing: the commit that comes late dropped, and the time of the image cut short; two given
    /// in the order they came, the first then cut to nothing.
    #[test]
    fn a_submission_has_the_times_of_all_its_commits_or_none() {
        for (_, api) in paths() {
            let mut stage = Stage::new(api);
            stage.ready();
            let device = stage.device();
            let queue = device.queue(0).must();
            device.time_commits(4).must();
            let log = || {
                let timelines = device.timelines();
                timelines.commit_log(queue).and_then(|log| log.0.get())
            };
            let mut reader = CommitReader::default();
            let mut read = |value, noted: &[(u64, u32, [f64; 2])]| {
                for &(value, commits, times) in noted {
                    log().must().push(stated(value, commits, times)).must();
                }
                let times = device.read_commits(queue, value, &mut reader);
                let given: Vec<_> = core::iter::from_fn(|| reader.next_commit()).collect();
                (times, given)
            };
            // The last commit, then one of the next submission, then the first commit.
            let (times, given) = read(
                1,
                &[(1, 2, [7.0, 8.0]), (2, 1, [9.0, 9.5]), (1, 2, [1.0, 5.0])],
            );
            assert_eq!(times, CommitTimes::Ready, "{api:?}");
            assert_eq!(given.len(), 2, "{api:?}: {given:?}");
            assert!(given[0].1 < given[1].0, "{api:?}: {given:?}");
            let (times, given) = read(2, &[]);
            assert_eq!((times, given.len()), (CommitTimes::Ready, 1), "kept");
            // One noted by no one, one the card gave no time of: no time, and nothing left over.
            let (times, given) = read(3, &[(3, 2, [1.0, 2.0])]);
            assert_eq!((times, given.len()), (CommitTimes::Lost, 0));
            let (times, given) = read(4, &[(4, 2, [1.0, 2.0]), (4, 2, [0.0, 0.0])]);
            assert_eq!((times, given.len()), (CommitTimes::Lost, 0));
            let (times, given) = read(5, &[(5, 2, [1.0, 2.0]), (5, 2, [3.0, 4.0])]);
            assert_eq!(times, CommitTimes::Ready, "{api:?}");
            assert!(given[0].1 < given[1].0, "{api:?}: {given:?}");
            // The first commit late: its submission waits, its value reached.
            let marks = device.timelines().marks(queue).must();
            let Some(mark) = marks.first() else {
                assert_eq!(api, crate::ApiPath::Metal3, "no feedback to wait for");
                continue;
            };
            mark.arm(6, false);
            assert_eq!(read(6, &[(6, 2, [3.0, 4.0])]).0, CommitTimes::NotYet);
            crate::queue::feedback_block_work(&marks, 0);
            let (times, given) = read(6, &[(6, 2, [1.0, 2.0])]);
            assert_eq!((times, given.len()), (CommitTimes::Ready, 2));
        }
    }

    /// Each commit whose times are asked gives its start and its end, between the clock of the card
    /// read before the submission and after its end, under both paths, one that holds no command
    /// too; one whose times are not asked is not noted. Fault seen failing: no time noted, the
    /// commit never found; every commit noted, asked or not.
    #[test]
    fn a_commit_gives_its_start_and_its_end() {
        for (_, api) in paths() {
            let mut stage = Stage::new(api);
            let buffer = stage.buffer(FILLED);
            stage.ready();
            let queue = stage.device().queue(0).must();
            stage.device().time_commits(4).must();
            let mut reader = CommitReader::default();
            let mut last = 0;
            for (asked, filled) in [(true, true), (false, true), (true, false), (true, true)] {
                let before = stage.device().sample_timestamp_clock().must();
                let mut batch = stage.batch();
                let device = stage.device();
                let fill = BufferFill {
                    buffer,
                    offset: 0,
                    bytes: FILLED,
                    byte: 1,
                };
                if filled {
                    batch.fill_buffer(device, &fill).must();
                }
                if asked {
                    batch.ask_times();
                }
                let sent = send(device, batch, &[]);
                wait_done(&stage.opened, queue, sent.value);
                let start = std::time::Instant::now();
                let times = loop {
                    match device.read_commits(queue, sent.value, &mut reader) {
                        CommitTimes::NotYet => assert!(
                            start.elapsed() < crate::common::FAULT_DELAY,
                            "{api:?}: never completed"
                        ),
                        times => break times,
                    }
                    std::thread::yield_now();
                };
                if !asked {
                    assert_eq!(times, CommitTimes::Lost, "{api:?}: noted unasked");
                    stage.pool.recycle(sent.spent).must();
                    continue;
                }
                assert_eq!(times, CommitTimes::Ready, "{api:?} {filled}");
                let (began, ended) = reader.next_commit().must();
                let after = device.sample_timestamp_clock().must();
                assert!(
                    before.ticks <= began && began <= ended && ended <= after.ticks,
                    "{api:?}: {before:?} {began} {ended} {after:?}"
                );
                assert!(last <= began);
                last = ended;
                assert_eq!(reader.next_commit(), None);
                stage.pool.recycle(sent.spent).must();
            }
        }
    }
}
