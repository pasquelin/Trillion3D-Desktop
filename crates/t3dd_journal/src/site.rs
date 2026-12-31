//! A site of the journal: one place in the code that writes records, made once by `journal!`.

use core::sync::atomic::{AtomicU32, AtomicU64, Ordering};

use t3dd_base::RawHandle;

use crate::channels;
use crate::level::JournalLevel;

/// Fixed (structure): the bit of a site's gate that says its records are kept, the lowest;
/// the bits above it hold the version of the levels the decision was taken under.
const GATE_KEPT: u64 = 1;
/// Fixed (structure): where the version starts in a site's gate, past the one bit of
/// `GATE_KEPT`.
const GATE_VERSION_SHIFT: u32 = 1;

/// The gate of `version` with the decision `kept`.
#[inline]
const fn gate(version: u64, kept: bool) -> u64 {
    (version << GATE_VERSION_SHIFT) | if kept { GATE_KEPT } else { 0 }
}

/// A place in the code that writes records: its level, its channel, its text of format, its
/// file and line. `journal!` makes one, a `static`, at each place it is written.
///
/// It keeps two values of its own. Its **rank** in the table of sites, given by the service
/// when it stores the first record of the site: the history holds that rank, never a
/// reference. Its **gate**, the decision the levels in force gave it: a record left out by
/// its level costs two relaxed loads (the gate, the version of the levels) and a branch, and
/// its values are never evaluated.
#[derive(Debug)]
pub struct JournalSite {
    level: JournalLevel,
    channel: &'static str,
    format: &'static str,
    file: &'static str,
    line: u32,
    /// The rank in the table of sites, from 1; zero until the service stores a record of it.
    rank: AtomicU32,
    /// The rank of its channel among the channels the service met, from 1, given with the
    /// rank of the site: a reader compares it, never the text of the channel.
    channel_rank: AtomicU32,
    /// The decision of the levels: `gate(version, kept)`; zero, which matches no version,
    /// until its first record.
    gate: AtomicU64,
}

impl JournalSite {
    /// A site. Written by `journal!` in the initializer of a `static`.
    pub const fn new(
        level: JournalLevel,
        channel: &'static str,
        format: &'static str,
        file: &'static str,
        line: u32,
    ) -> Self {
        Self {
            level,
            channel,
            format,
            file,
            line,
            rank: AtomicU32::new(0),
            channel_rank: AtomicU32::new(0),
            gate: AtomicU64::new(0),
        }
    }

    /// Whether the level of its channel keeps its records now: two relaxed loads and a
    /// branch; the first record after a change of the levels takes the decision again.
    #[inline]
    pub fn is_enabled(&self) -> bool {
        let gate_now = self.gate.load(Ordering::Relaxed);
        if gate_now >> GATE_VERSION_SHIFT == channels::levels_version() {
            gate_now & GATE_KEPT != 0
        } else {
            self.decide()
        }
    }

    /// Takes the decision of the levels in force, and keeps it with their version. Never
    /// allocates: a lookup in the table of channels.
    #[cold]
    fn decide(&self) -> bool {
        let version = channels::levels_version_for_reading();
        let kept = self.level >= channels::level_of(self.channel);
        self.gate.store(gate(version, kept), Ordering::Relaxed);
        kept
    }

    /// Its level.
    pub fn level(&self) -> JournalLevel {
        self.level
    }

    /// Its channel.
    pub fn channel(&self) -> &'static str {
        self.channel
    }

    /// Its text of format: `{}` marks take the values in order, `{{` and `}}` write a brace.
    pub fn format(&self) -> &'static str {
        self.format
    }

    /// The file of the code it is written in.
    pub fn file(&self) -> &'static str {
        self.file
    }

    /// The line of the code it is written at.
    pub fn line(&self) -> u32 {
        self.line
    }

    /// Its rank in the table of sites; zero until the service stores a record of it.
    pub(crate) fn rank(&self) -> u32 {
        self.rank.load(Ordering::Relaxed)
    }

    /// The rank of its channel; zero until the service stores a record of it.
    pub(crate) fn channel_rank(&self) -> u32 {
        self.channel_rank.load(Ordering::Relaxed)
    }

    /// Gives it its rank and the rank of its channel: the service, sole writer of the tables,
    /// does it once, before the site's first record enters the history.
    pub(crate) fn set_ranks(&self, rank: u32, channel_rank: u32) {
        self.channel_rank.store(channel_rank, Ordering::Relaxed);
        self.rank.store(rank, Ordering::Relaxed);
    }
}

/// What a subject of `journal!` is turned into: `RawHandle` gives itself, and a typed handle
/// of `define_handle!` answers by its own `raw`, which comes first. Any other value does not
/// compile.
#[doc(hidden)]
pub trait SubjectHandle {
    /// The handle of the subject.
    fn raw(self) -> RawHandle;
}

impl SubjectHandle for RawHandle {
    fn raw(self) -> RawHandle {
        self
    }
}

/// The site of one `journal!`, a `static` made where it is written, after the checks at
/// compile time of its text: only empty brace pairs are marks, and there are as many as it
/// is given values; the values, after the `leading` ones the record writes first, fit the
/// places of a record. The values are only counted here, never evaluated.
#[doc(hidden)]
#[macro_export]
macro_rules! journal_site {
    ($level:ident, $channel:expr, leading = $leading:expr, $format:expr $(, $value:expr)*) => {{
        const _: () = {
            ::core::assert!(
                $leading + <[&str]>::len(&[$(::core::stringify!($value)),*])
                    <= $crate::ENCODED_ARGS_SLOTS,
                "a journal record holds at most twelve values, its subject and step counted"
            );
            let marks = $crate::format_marks($format);
            ::core::assert!(
                marks.is_some(),
                "a journal text has empty brace pairs as marks; any other brace is written doubled"
            );
            ::core::assert!(
                ::core::matches!(
                    marks,
                    ::core::option::Option::Some(count)
                        if count == <[&str]>::len(&[$(::core::stringify!($value)),*])
                ),
                "the marks of a journal record and its values are not as many"
            );
        };
        static SITE: $crate::JournalSite = $crate::JournalSite::new(
            $crate::journal_level!($level),
            $channel,
            $format,
            ::core::file!(),
            ::core::line!(),
        );
        &SITE
    }};
}

/// Fixed (format): the bytes of a mark of a text of format, `{}`, and of a brace written
/// twice, `{{` or `}}`.
const MARK_BYTES: usize = "{}".len();

/// Counts the marks of `format`: `{}` takes a value, `{{` and `}}` write a brace. Any other
/// brace, an opening one not followed by its closing one or a closing one alone, makes the
/// text refused: `None`. `journal!` checks it at compile time.
#[doc(hidden)]
pub const fn format_marks(format: &str) -> Option<usize> {
    let bytes = format.as_bytes();
    let mut at = 0;
    let mut marks = 0;
    while at < bytes.len() {
        let next = if at + 1 < bytes.len() {
            Some(bytes[at + 1])
        } else {
            None
        };
        match (bytes[at], next) {
            (b'{', Some(b'}')) => {
                marks += 1;
                at += MARK_BYTES;
            }
            (b'{', Some(b'{')) | (b'}', Some(b'}')) => at += MARK_BYTES,
            (b'{' | b'}', _) => return None,
            _ => at += 1,
        }
    }
    Some(marks)
}

#[cfg(test)]
mod tests {
    use super::{JournalSite, format_marks};
    use crate::level::JournalLevel;

    #[test]
    fn marks_are_counted_and_braces_are_not() {
        assert_eq!(format_marks(""), Some(0));
        assert_eq!(format_marks("plain"), Some(0));
        assert_eq!(format_marks("{} and {}"), Some(2));
        assert_eq!(format_marks("{{}} and {}"), Some(1));
        assert_eq!(format_marks("}} {{"), Some(0));
        assert_eq!(format_marks("{{{}}}"), Some(1));
    }

    #[test]
    fn any_other_brace_is_refused() {
        for refused in ["{name} {}", "{:?}", "{0}", "{", "}", "a } b", "{}}", "x {"] {
            assert_eq!(format_marks(refused), None, "{refused}");
        }
    }

    static SITE: JournalSite = JournalSite::new(
        JournalLevel::Error,
        "test.site.unlisted",
        "a site",
        file!(),
        line!(),
    );

    #[test]
    fn an_error_passes_the_default_level_and_keeps_its_decision() {
        assert!(SITE.is_enabled());
        assert!(SITE.is_enabled());
        assert_eq!(SITE.level(), JournalLevel::Error);
        assert_eq!(SITE.channel(), "test.site.unlisted");
        assert_eq!(SITE.format(), "a site");
        assert!(SITE.file().ends_with("site.rs"));
        assert!(SITE.line() > 0);
    }
}
