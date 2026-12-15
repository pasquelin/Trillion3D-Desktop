//! Records written, drained and read back: their values, their levels and channels, their
//! subject, the rank of their site, the mark of reading and the file of the journal.
//!
//! The tests of this file run together in one process and share its journal: each writes on
//! its own channel and reads that channel back.

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};
use std::time::Duration;

use t3dd_base::test_support::{Lift, TEST_WAIT_LIMIT};
use t3dd_base::{ArgValue, HasErrorCode, ModuleName, RawHandle, TickIndex};
use t3dd_journal::test_support::settle;
use t3dd_journal::{
    ChannelDeclaration, JOURNAL_CHANNEL, JournalEntry, JournalError, JournalFilter, JournalGap,
    JournalLevel, JournalSink, JournalSite, RECORD_BYTES, SubjectFilter, channels, clear, drain,
    freeze_channels, journal, read_after, read_mark, set_channel_level, set_journal_file,
};

/// What a test keeps of a record it read.
#[derive(Clone, Debug, PartialEq)]
struct Seen {
    sequence: u64,
    level: JournalLevel,
    channel: Option<&'static str>,
    thread: u32,
    message: String,
    subject: Option<RawHandle>,
    tick: Option<TickIndex>,
    line: u32,
    first_value: Option<u64>,
}

/// A sink that keeps what it reads.
#[derive(Default)]
struct Collected {
    records: Vec<Seen>,
    gaps: Vec<JournalGap>,
}

impl JournalSink for Collected {
    fn record(&mut self, entry: &JournalEntry<'_>) {
        let mut message = String::new();
        assert!(entry.write_message(&mut message).is_ok());
        let first_value = match entry.message_args().view().value(0) {
            Some(ArgValue::Unsigned(value)) => Some(value),
            _ => None,
        };
        self.records.push(Seen {
            sequence: entry.sequence(),
            level: entry.level(),
            channel: entry.channel(),
            thread: entry.thread(),
            message,
            subject: entry.subject(),
            tick: entry.tick(),
            line: entry.site().map_or(0, JournalSite::line),
            first_value,
        });
    }

    fn gap(&mut self, gap: &JournalGap) {
        self.gaps.push(*gap);
    }
}

/// Every record of `channel` the history holds.
fn read_channel(channel: &str) -> Collected {
    let mut seen = Collected::default();
    let filter = JournalFilter {
        channel: Some(channel),
        ..JournalFilter::ALL
    };
    read_after(0, &filter, &mut seen);
    seen
}

fn handle(index: u32) -> RawHandle {
    RawHandle::new(index, NonZeroU32::MIN)
}

#[test]
fn records_are_read_back_in_order_with_their_values() {
    for round in 0..3_u32 {
        journal!(
            info,
            "test.records.order",
            "round {} of {}: {}",
            round,
            3_u32,
            "text"
        );
    }
    journal!(error, "test.records.order", "braces {{}} stay");
    settle();
    let seen = read_channel("test.records.order");
    let messages: Vec<&str> = seen
        .records
        .iter()
        .map(|seen| seen.message.as_str())
        .collect();
    assert_eq!(
        messages,
        [
            "round 0 of 3: text",
            "round 1 of 3: text",
            "round 2 of 3: text",
            "braces {} stay"
        ]
    );
    assert!(
        seen.records
            .windows(2)
            .all(|pair| pair[0].sequence < pair[1].sequence)
    );
    assert!(seen.records.iter().all(|seen| seen.thread != 0));
    assert_eq!(seen.records[3].level, JournalLevel::Error);
    assert_eq!(seen.records[0].channel, Some("test.records.order"));
}

t3dd_base::error_code!(
    /// The code the test of the form with a code writes under.
    CAME_LATE = "test.came_late"
);

#[test]
fn a_record_under_a_code_reads_as_its_text_written_whole() {
    journal!(
        warn,
        "test.records.coded",
        code = CAME_LATE,
        "{} files late",
        2_u32
    );
    journal!(
        warn,
        "test.records.coded",
        "test.came_late: {} files late",
        2_u32
    );
    settle();
    let seen = read_channel("test.records.coded");
    let messages: Vec<&str> = seen
        .records
        .iter()
        .map(|seen| seen.message.as_str())
        .collect();
    assert_eq!(messages, ["test.came_late: 2 files late"; 2]);
}

/// The name the test of the form with a line name writes its line under: no declared code.
const LINE_NAME: &str = "test.came_early";

#[test]
fn a_record_under_a_line_name_reads_as_its_text_written_whole() {
    journal!(
        warn,
        "test.records.lined",
        line = LINE_NAME,
        "{} files early",
        3_u32
    );
    journal!(
        warn,
        "test.records.lined",
        "test.came_early: {} files early",
        3_u32
    );
    settle();
    let seen = read_channel("test.records.lined");
    let messages: Vec<&str> = seen
        .records
        .iter()
        .map(|seen| seen.message.as_str())
        .collect();
    assert_eq!(messages, ["test.came_early: 3 files early"; 2]);
}

#[test]
fn values_are_not_evaluated_when_left_out() {
    static EVALUATED: AtomicU32 = AtomicU32::new(0);
    fn counted() -> u32 {
        EVALUATED.fetch_add(1, Ordering::Relaxed) + 1
    }
    // The level of a channel never declared is `info`: `trace` and `debug` are left out.
    journal!(trace, "test.records.left_out", "{}", counted());
    journal!(debug, "test.records.left_out", "{}", counted());
    assert_eq!(EVALUATED.load(Ordering::Relaxed), 0);
    journal!(info, "test.records.left_out", "{}", counted());
    assert_eq!(EVALUATED.load(Ordering::Relaxed), 1);
    settle();
    let seen = read_channel("test.records.left_out");
    assert_eq!(seen.records.len(), 1);
    assert_eq!(seen.records[0].message, "1");
}

#[test]
fn channel_levels_follow_the_freeze_and_their_changes() -> Result<(), JournalError> {
    // The only test of this process that freezes the channels.
    freeze_channels(&[ChannelDeclaration {
        name: "test.records.levels",
        module: ModuleName("test"),
        level: JournalLevel::Warning,
        origin: Some("TEST_LEVEL"),
    }])?;
    assert_eq!(
        freeze_channels(&[]).map_err(|error| error.code().as_str()),
        Err("journal.channels_already_frozen")
    );
    let listed: Vec<_> = channels()
        .iter()
        .map(|channel| (channel.name(), channel.module(), channel.level()))
        .collect();
    assert_eq!(
        listed,
        [(
            "test.records.levels",
            ModuleName("test"),
            JournalLevel::Warning
        )]
    );
    journal!(info, "test.records.levels", "info under warning");
    journal!(warn, "test.records.levels", "warning kept");
    set_channel_level("test.records.levels", JournalLevel::Info)?;
    journal!(info, "test.records.levels", "info kept");
    assert_eq!(channels()[0].level(), JournalLevel::Info);
    // The level it was declared at, and its constant, are kept for a second host.
    assert_eq!(
        channels()[0].declaration(),
        ChannelDeclaration {
            name: "test.records.levels",
            module: ModuleName("test"),
            level: JournalLevel::Warning,
            origin: Some("TEST_LEVEL"),
        }
    );
    assert_eq!(
        set_channel_level("test.records.absent", JournalLevel::Info),
        Err(JournalError::ChannelUnknown)
    );
    settle();
    let seen = read_channel("test.records.levels");
    let messages: Vec<&str> = seen
        .records
        .iter()
        .map(|seen| seen.message.as_str())
        .collect();
    assert_eq!(messages, ["warning kept", "info kept"]);
    Ok(())
}

t3dd_base::define_handle! {
    /// A typed handle, as a crate of the engine declares one.
    struct Probe;
}

#[test]
fn journal_subject_roundtrip() {
    assert_eq!(RECORD_BYTES, 128);
    let entity = handle(41);
    let other = handle(42);
    // The ring of this thread exists before the counted part.
    journal!(info, "test.records.subject", "first");
    let allocations = allocation_counter::measure(|| {
        journal!(
            warn,
            "test.records.subject",
            subject = entity,
            tick = TickIndex(7),
            "target lost at {} m",
            12_u32
        );
        // A typed handle, turned into its handle by the macro.
        journal!(
            warn,
            "test.records.subject",
            subject = Probe::from_raw(other),
            tick = TickIndex(8),
            "{} {{braces}}",
            "no target"
        );
        journal!(warn, "test.records.subject", "no subject {}", 3_u32);
    })
    .count_total;
    assert_eq!(allocations, 0, "a record with a subject allocates nothing");
    settle();

    let all = read_channel("test.records.subject");
    let summary: Vec<_> = all
        .records
        .iter()
        .map(|seen| (seen.message.as_str(), seen.subject, seen.tick))
        .collect();
    assert_eq!(
        summary,
        [
            ("first", None, None),
            ("target lost at 12 m", Some(entity), Some(TickIndex(7))),
            ("no target {braces}", Some(other), Some(TickIndex(8))),
            ("no subject 3", None, None),
        ]
    );

    let by_handle = |subject| {
        let mut seen = Collected::default();
        let filter = JournalFilter {
            channel: Some("test.records.subject"),
            subject: Some(subject),
            ..JournalFilter::ALL
        };
        read_after(0, &filter, &mut seen);
        seen.records
            .into_iter()
            .map(|seen| seen.message)
            .collect::<Vec<_>>()
    };
    assert_eq!(
        by_handle(SubjectFilter::Handle(entity)),
        ["target lost at 12 m"]
    );
    assert_eq!(
        by_handle(SubjectFilter::Tick(TickIndex(8))),
        ["no target {braces}"]
    );
    assert!(by_handle(SubjectFilter::Handle(handle(43))).is_empty());
}

/// Distinct sites, each told apart by its line, which is its index.
const SITE_COUNT: usize = 64;

const fn test_sites() -> [JournalSite; SITE_COUNT] {
    let mut sites = [const {
        JournalSite::new(
            JournalLevel::Info,
            "test.records.ranks",
            "site {}",
            file!(),
            0,
        )
    }; SITE_COUNT];
    let mut at = 0;
    let mut line = 0_u32;
    while at < SITE_COUNT {
        sites[at] = JournalSite::new(
            JournalLevel::Info,
            "test.records.ranks",
            "site {}",
            file!(),
            line,
        );
        at += 1;
        line += 1;
    }
    sites
}

static RANKED_SITES: [JournalSite; SITE_COUNT] = test_sites();

#[test]
fn journal_history_resolves_site_by_rank() {
    const ROUNDS: usize = 20;
    const READERS: usize = 3;
    let writing = AtomicBool::new(false);
    std::thread::scope(|scope| {
        // Lowered as it falls, a failure included: the threads that loop on it end before the
        // scope waits for them.
        let writing_on = Lift::holding(&writing);
        // Readers read the history while the service meets the sites for the first time.
        for _ in 0..READERS {
            scope.spawn(|| {
                let mut after = 0;
                while writing.load(Ordering::Acquire) {
                    let mut seen = Collected::default();
                    let filter = JournalFilter {
                        channel: Some("test.records.ranks"),
                        ..JournalFilter::ALL
                    };
                    after = read_after(after, &filter, &mut seen).last;
                    for seen in seen.records {
                        assert_eq!(seen.first_value, Some(u64::from(seen.line)));
                        assert_eq!(seen.message, format!("site {}", seen.line));
                    }
                }
            });
        }
        scope.spawn(|| {
            while writing.load(Ordering::Acquire) {
                drain();
            }
        });
        for _ in 0..ROUNDS {
            for site in &RANKED_SITES {
                if site.is_enabled() {
                    t3dd_journal::write_record(site, &[&site.line()]);
                }
            }
            // A round fits in the ring of this thread; the next waits for the drain.
            settle();
        }
        drop(writing_on);
    });
    // Read again, every record by the rank of its site: none unknown.
    let mut all = Collected::default();
    read_after(0, &JournalFilter::ALL, &mut all);
    assert!(all.records.iter().all(|seen| seen.channel.is_some()));
    // Each round fitted in its ring: nothing was lost.
    assert!(all.gaps.is_empty(), "{:?}", all.gaps);
    let mut per_site = [0_usize; SITE_COUNT];
    for seen in read_channel("test.records.ranks").records {
        assert_eq!(seen.first_value, Some(u64::from(seen.line)));
        per_site[usize::try_from(seen.line).unwrap_or(usize::MAX)] += 1;
    }
    assert!(
        per_site.iter().all(|&count| count == ROUNDS),
        "{per_site:?}"
    );
}

#[test]
fn clear_moves_the_mark_of_reading_and_erases_nothing() {
    journal!(info, "test.records.clear", "before the mark");
    settle();
    let mark = clear();
    assert!(mark >= 1);
    assert!(read_mark() >= mark);
    journal!(info, "test.records.clear", "after the mark");
    settle();
    let mut after_mark = Collected::default();
    let filter = JournalFilter {
        channel: Some("test.records.clear"),
        ..JournalFilter::ALL
    };
    read_after(mark, &filter, &mut after_mark);
    let messages: Vec<&str> = after_mark
        .records
        .iter()
        .map(|seen| seen.message.as_str())
        .collect();
    assert_eq!(messages, ["after the mark"]);
    assert_eq!(read_channel("test.records.clear").records.len(), 2);
}

#[test]
fn a_limit_stops_the_read_where_it_says() {
    for value in 0..5_u32 {
        journal!(info, "test.records.limit", "{}", value);
    }
    settle();
    let filter = JournalFilter {
        channel: Some("test.records.limit"),
        limit: 2,
        ..JournalFilter::ALL
    };
    let mut first = Collected::default();
    let report = read_after(0, &filter, &mut first);
    assert_eq!(report.delivered, 2);
    let mut rest = Collected::default();
    read_after(
        report.last,
        &JournalFilter {
            limit: usize::MAX,
            ..filter
        },
        &mut rest,
    );
    let values: Vec<String> = first
        .records
        .iter()
        .chain(&rest.records)
        .map(|seen| seen.message.clone())
        .collect();
    assert_eq!(values, ["0", "1", "2", "3", "4"]);
}

/// The file of the journal is one for the process: the tests that ask for it take turns.
static FILE_TURN: Mutex<()> = Mutex::new(());

/// The file receives each record a drain moves while it is open. The other tests of this
/// process drain too, at any moment: a drain of theirs that took its request for the file
/// before the file was asked, and its cut after the record, would move the record while no
/// file is open. So the record is written only once a drain of this thread has opened the
/// file, and the file is closed only once the record is in the history: whichever drain
/// moved it had the file open. Nothing waits for a guessed delay.
#[test]
fn the_file_of_the_journal_receives_each_record() -> std::io::Result<()> {
    let _turn = FILE_TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let folder = t3dd_base::test_support::TestFolder::new("t3dd-journal-test");
    let path = folder.path().join("journal.log");
    set_journal_file(Some(&path));
    t3dd_journal::test_support::drain_until_idle();
    journal!(warn, "test.records.file", "into the file {}", 5_u32);
    // The bound of a wait of a test only ends a test that would otherwise wait forever: a test
    // that passes waits for the record, never for this bound.
    let reached =
        t3dd_base::test_support::until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            t3dd_journal::test_support::drain_until_idle();
            !read_channel("test.records.file").records.is_empty()
        });
    assert!(
        reached,
        "the record written for the file did not reach the history in {TEST_WAIT_LIMIT:?}"
    );
    // Closes the file: this drain runs after the one that moved the record, which flushed it.
    set_journal_file(None);
    t3dd_journal::test_support::drain_until_idle();
    let text = std::fs::read_to_string(&path)?;
    let line = text
        .lines()
        .find(|line| line.contains("test.records.file"))
        .unwrap_or_default();
    assert!(line.contains("warning test.records.file"), "{line}");
    assert!(line.contains("into the file 5"), "{line}");
    assert!(line.contains("journal_records.rs:"), "{line}");
    Ok(())
}

/// A file that cannot be opened is said in the journal, and nothing is made: the way a file
/// asked for in the browser, which has no file system, is refused too.
#[test]
fn a_file_that_cannot_be_opened_is_said_in_the_journal() {
    let _turn = FILE_TURN.lock().unwrap_or_else(PoisonError::into_inner);
    let folder = t3dd_base::test_support::TestFolder::new("t3dd-journal-test-missing");
    let missing = folder.path().join("missing");
    let path = missing.join("journal.log");
    set_journal_file(Some(&path));
    settle();
    set_journal_file(None);
    settle();
    assert!(!missing.exists());
    let path_text = path.display().to_string();
    // The path is a text value, cut to the room of a record: the record names its beginning.
    let records = read_channel(JOURNAL_CHANNEL).records;
    let said = records.iter().find(|seen| {
        seen.message
            .strip_prefix("the file of the journal ")
            .and_then(|rest| rest.split_once(" cannot be written: "))
            .is_some_and(|(named, _)| {
                let named = named.trim_end_matches('…');
                !named.is_empty() && path_text.starts_with(named)
            })
    });
    let Some(said) = said else {
        panic!("no record says that {path_text} cannot be written: {records:?}");
    };
    assert_eq!(said.level, JournalLevel::Error);
}
