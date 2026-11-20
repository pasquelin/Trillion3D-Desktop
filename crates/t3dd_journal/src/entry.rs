//! What a reader of the history receives: a record, or a gap. Formatting happens here, on
//! the reader's side, never on the writer's.

use core::fmt;

use t3dd_base::{ArgValue, EncodedArgs, Nanos, RawHandle, TickIndex, write_formatted};
use t3dd_collections::InternedNames;

use crate::level::{JournalLevel, LEVEL_COUNT};
use crate::record::{HistoryRecord, without_leading_values};
use crate::site::JournalSite;

/// The values a subject takes at the front of a record: the handle, then the step.
const SUBJECT_VALUES: usize = 2;

/// What stands for the text of a record whose site the reader cannot find. Never expected:
/// the service adds a site to its table before it stores the site's first record.
const UNKNOWN_SITE: &str = "(unknown site)";

/// A record of the journal, as a reader receives it.
#[derive(Clone, Copy, Debug)]
pub struct JournalEntry<'a> {
    sequence: u64,
    instant: Nanos,
    thread: u32,
    level: JournalLevel,
    has_subject: bool,
    site: Option<&'static JournalSite>,
    args: &'a EncodedArgs,
}

impl<'a> JournalEntry<'a> {
    /// A record of the history numbered `sequence`, whose site is `site`.
    pub(crate) fn new(
        sequence: u64,
        record: &'a HistoryRecord,
        site: Option<&'static JournalSite>,
    ) -> Self {
        Self {
            sequence,
            instant: record.instant,
            thread: record.thread,
            level: record
                .marks
                .level()
                .or(site.map(JournalSite::level))
                .unwrap_or(JournalLevel::Error),
            has_subject: record.marks.has_subject(),
            site,
            args: &record.args,
        }
    }

    /// Its number in the history: given when the service stored it, from 1.
    pub fn sequence(&self) -> u64 {
        self.sequence
    }

    /// When it was written, by the engine's monotonic clock.
    pub fn instant(&self) -> Nanos {
        self.instant
    }

    /// The number of the thread that wrote it.
    pub fn thread(&self) -> u32 {
        self.thread
    }

    /// Its level.
    pub fn level(&self) -> JournalLevel {
        self.level
    }

    /// The site that wrote it: its channel, text of format, file and line. `None` only if the
    /// site cannot be found, which the order of the service rules out.
    pub fn site(&self) -> Option<&'static JournalSite> {
        self.site
    }

    /// Its channel, when its site is known.
    pub fn channel(&self) -> Option<&'static str> {
        self.site.map(JournalSite::channel)
    }

    /// The object it is about, when it names one: the first of its values, a handle.
    pub fn subject(&self) -> Option<ArgValue<'a>> {
        if self.has_subject {
            self.args.view().value(0)
        } else {
            None
        }
    }

    /// The step it was written at, when it names a subject.
    pub fn tick(&self) -> Option<TickIndex> {
        match self.has_subject.then(|| self.args.view().value(1)) {
            Some(Some(ArgValue::Tick(tick))) => Some(tick),
            _ => None,
        }
    }

    /// The handle it is about, when its subject is one.
    pub fn subject_handle(&self) -> Option<RawHandle> {
        match self.subject() {
            Some(ArgValue::Handle(handle)) => Some(handle),
            _ => None,
        }
    }

    /// The values of its message, its subject left out.
    pub fn message_args(&self) -> EncodedArgs {
        if self.has_subject {
            without_leading_values(self.args, SUBJECT_VALUES)
        } else {
            *self.args
        }
    }

    /// Writes its message: the text of its site, each `{}` mark taking the next value, names
    /// written by their text.
    pub fn write_message(&self, out: &mut dyn fmt::Write) -> fmt::Result {
        let format = self.site.map_or(UNKNOWN_SITE, JournalSite::format);
        write_formatted(format, &[], self.message_args().view(), &InternedNames, out)
    }

    /// Writes it on one line: instant, level, channel, thread, subject, message, and the
    /// place in the code. The form of the file of the journal.
    pub fn write_line(&self, out: &mut dyn fmt::Write) -> fmt::Result {
        write!(
            out,
            "@{} ns {} {} [thread {}] ",
            self.instant.0,
            self.level,
            self.channel().unwrap_or("?"),
            self.thread
        )?;
        if let Some(subject) = self.subject_handle() {
            write!(out, "<{subject}")?;
            if let Some(tick) = self.tick() {
                write!(out, " at tick {}", tick.0)?;
            }
            out.write_str("> ")?;
        }
        self.write_message(out)?;
        if let Some(site) = self.site {
            write!(out, " ({}:{})", site.file(), site.line())?;
        }
        Ok(())
    }
}

/// The highest level of which `lost`, counted by level, holds a record; `None` when nothing
/// was lost.
pub(crate) fn highest_lost(lost: &[u64; LEVEL_COUNT]) -> Option<JournalLevel> {
    JournalLevel::ALL
        .into_iter()
        .rev()
        .find(|level| lost[level.index()] > 0)
}

/// Records lost by a ring that was full, or written where no ring could hold them, as the
/// service found them. A gap has its number in the history, among the records.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct JournalGap {
    sequence: u64,
    instant: Nanos,
    thread: u32,
    lost: [u64; LEVEL_COUNT],
}

impl JournalGap {
    /// The gap that the record numbered `sequence` of the history holds.
    pub(crate) fn new(sequence: u64, record: &HistoryRecord) -> Self {
        let mut lost = [0; LEVEL_COUNT];
        for (count, value) in lost.iter_mut().zip(record.args.view().values()) {
            if let ArgValue::Unsigned(value) = value {
                *count = value;
            }
        }
        Self {
            sequence,
            instant: record.instant,
            thread: record.thread,
            lost,
        }
    }

    /// Its number in the history.
    pub fn sequence(&self) -> u64 {
        self.sequence
    }

    /// When the service found it.
    pub fn instant(&self) -> Nanos {
        self.instant
    }

    /// The number of the thread whose ring lost the records; zero for records written where
    /// no ring could hold them.
    pub fn thread(&self) -> u32 {
        self.thread
    }

    /// The records of `level` lost.
    pub fn lost(&self, level: JournalLevel) -> u64 {
        self.lost[level.index()]
    }

    /// Every record lost.
    pub fn total(&self) -> u64 {
        self.lost.iter().sum()
    }

    /// The highest level of a record lost.
    pub fn highest_level(&self) -> Option<JournalLevel> {
        highest_lost(&self.lost)
    }

    /// Writes it on one line, in the form of the file of the journal.
    pub fn write_line(&self, out: &mut dyn fmt::Write) -> fmt::Result {
        write!(
            out,
            "@{} ns gap [thread {}] records lost:",
            self.instant.0, self.thread
        )?;
        for level in JournalLevel::ALL {
            let lost = self.lost(level);
            if lost > 0 {
                write!(out, " {lost} {level}")?;
            }
        }
        Ok(())
    }
}
