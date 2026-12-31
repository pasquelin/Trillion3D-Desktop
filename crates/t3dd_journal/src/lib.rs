//! The engine's log: what the engine says of itself, written without allocation and without
//! contention between threads.
//!
//! Work package P1. Design: `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/005-core-t3dd-journal-le-journal-du-moteu.md` (§3.5, §4, §9).
//!
//! `journal!` writes a record from any thread. A record left out by the level of its channel
//! costs two relaxed loads and a branch, and its values are not even evaluated. A record kept
//! reads the engine's monotonic clock, encodes its values into 104 bytes (no reference: texts
//! are copied) and lands in the ring of the thread that writes it: no lock, no allocation, no
//! cache line shared with another writer, once the thread has its ring (made when the
//! scheduler registers the thread, or at the first record of any other thread). The
//! formatting happens when it is read.
//!
//! The service drains the rings into the history, merged by instant, where each record gets a
//! number; any thread reads after a number without a lock (`read_after`). A ring that was full
//! lost its new records and counted them: the history holds a gap that says how many, of
//! which levels, on which thread. The service drains when the loop finds a ring with records
//! at the end of a cycle that plays (`any_ring_pending`, `drain`), and when the loop is idle the
//! first record written into an empty ring wakes it, once (`arm_idle_wake`). The waker is held by
//! the host that runs, one at a time in the process, and leaves with it (`hold_idle_waker`).
//!
//! The settings (`journal.*`) are declared by the facade, which hands their values over
//! (`apply_journal_settings`, `freeze_channels`, `set_channel_level`, `set_journal_file`);
//! the commands (`journal.read`, `journal.channel.list`, `journal.clear`) are the facade's
//! too, over the functions here. No `unsafe` here.
//!
//! ```
//! use t3dd_base::{RawHandle, TickIndex};
//! # use core::num::NonZeroU32;
//! # let entity = RawHandle::new(4, NonZeroU32::MIN);
//! # let tick = TickIndex(12);
//! t3dd_journal::journal!(info, "doc", "loaded {} files in {} ms", 3_u32, 1.5_f64);
//! t3dd_journal::journal!(warn, "doc", subject = entity, tick = tick, "target lost");
//! t3dd_base::error_code!(LATE = "doc.late");
//! t3dd_journal::journal!(warn, "doc", code = LATE, "{} files came late", 2_u32);
//! ```

mod channels;
mod entry;
mod error;
mod file;
mod level;
mod read;
mod record;
pub mod rules;
mod service;
pub mod settings;
mod site;
// The aids the tests of other crates share, behind two barriers: the option `test-support`,
// which only a `[dev-dependencies]` asks, and the debug assertions, which no shipped build has.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub mod test_support;
mod writer;

pub use channels::{
    ChannelDeclaration, JOURNAL_CHANNEL, JournalChannel, channels, freeze_channels,
    set_channel_level,
};
pub use entry::{JournalEntry, JournalGap};
pub use error::{JournalError, codes};
pub use file::{
    file_has_thread, file_request_applied, serve_file, set_journal_file, wake_file_thread,
};
pub use level::{JournalLevel, LEVEL_COUNT};
pub use read::{
    JournalFilter, JournalSink, ReadReport, SubjectFilter, clear, newest_sequence, read_after,
    read_mark,
};
pub use record::RECORD_BYTES;
pub use service::{
    DrainReport, RecordObserver, any_ring_pending, drain, drain_at_work, make_history,
    set_record_observer, set_record_subscribers,
};
pub use settings::{JournalSettingsValues, apply_journal_settings};
pub use site::JournalSite;
#[doc(hidden)]
pub use site::{SubjectHandle, format_marks};
pub use writer::{
    IdleWakerHold, NO_THREAD, arm_idle_wake, disarm_idle_wake, hold_idle_waker, idle_wake_armed,
    register_current_thread, set_clock, shared_clock, wake_idle_loop,
};
#[doc(hidden)]
pub use writer::{write_record, write_record_about};

/// What `journal!` writes its values through, and joins the text of a record with its code or
/// its name by (`domain.reason: text`, the separator of an error said as text, at compile time).
#[doc(hidden)]
pub use t3dd_base::{
    CODE_SEPARATOR, ENCODED_ARGS_SLOTS, EncodeArg, RawHandle, TickIndex, joined_text,
};

/// What `journal!` counts the values of a record about an object at a step with.
#[doc(hidden)]
pub use entry::SUBJECT_VALUES;

/// Writes a record of the journal, from any thread:
///
/// `journal!(level, channel, "text with {} marks", values…)`, or, about an object at a step,
/// `journal!(level, channel, subject = handle, tick = tick, "text", values…)`, or, under a
/// declared error code (a `t3dd_base::ErrorCode` constant), `journal!(level, channel, code =
/// CODE, "text", values…)`, whose text is `domain.reason: text`, joined at compile time: the same
/// bytes as written whole, nothing done at the run. A name that is no declared code (the name a
/// line starts with, a `&'static str` constant) takes the same join: `journal!(level, channel,
/// line = NAME, "text", values…)`, whose text is `NAME: text`. The forms `code =` and `line =` do
/// not combine with `subject =` and `tick =`: a record about an object at a step writes its code
/// in its text.
///
/// The level is `trace`, `debug`, `info`, `warn` (or `warning`) or `error`; the channel a
/// `&'static str` known at compile time; the text too, written whole or joined from constants
/// (`t3dd_base::joined_text!`, to cite a declared name by its constant). Each `{}` of the text
/// takes the next value, written when the record is read; `{{` and `}}` write a brace, and any
/// other brace does not compile, nor does a count of marks other than the count of values. The values are evaluated only
/// when the level of the channel keeps the record, and each goes through its `EncodeArg`. The
/// subject is a handle (`RawHandle` or a typed handle of `define_handle!`) and the step a
/// `TickIndex`: they take two of the twelve places of the values, and readers filter on them.
///
/// A mark with a name, or a format of its own, does not compile:
///
/// ```compile_fail
/// t3dd_journal::journal!(info, "doc", "loaded {count} files", 3_u32);
/// ```
///
/// ```compile_fail
/// t3dd_journal::journal!(info, "doc", "loaded {:?} files", 3_u32);
/// ```
///
/// Nor a brace alone, nor a count of values other than the count of marks:
///
/// ```compile_fail
/// t3dd_journal::journal!(info, "doc", "a } alone");
/// ```
///
/// ```compile_fail
/// t3dd_journal::journal!(info, "doc", "{} and {}", 3_u32);
/// ```
///
/// Nor a subject that is not a handle:
///
/// ```compile_fail
/// t3dd_journal::journal!(warn, "doc", subject = 7_u32, tick = t3dd_base::TickIndex(1), "lost");
/// ```
///
/// Nor more values than the twelve places of a record hold, the subject and the step counted:
///
/// ```compile_fail
/// t3dd_journal::journal!(
///     info, "doc", "{}{}{}{}{}{}{}{}{}{}{}{}{}",
///     1_u8, 2_u8, 3_u8, 4_u8, 5_u8, 6_u8, 7_u8, 8_u8, 9_u8, 10_u8, 11_u8, 12_u8, 13_u8
/// );
/// ```
///
/// ```compile_fail
/// t3dd_journal::journal!(
///     info, "doc", subject = t3dd_base::RawHandle::from_word(1 << 32).unwrap(),
///     tick = t3dd_base::TickIndex(1), "{}{}{}{}{}{}{}{}{}{}{}",
///     1_u8, 2_u8, 3_u8, 4_u8, 5_u8, 6_u8, 7_u8, 8_u8, 9_u8, 10_u8, 11_u8
/// );
/// ```
#[macro_export]
macro_rules! journal {
    ($level:ident, $channel:expr, code = $code:expr, $format:expr $(, $value:expr)* $(,)?) => {
        $crate::journal!($level, $channel, line = $code.as_str(), $format $(, $value)*)
    };
    ($level:ident, $channel:expr, line = $line:expr, $format:expr $(, $value:expr)* $(,)?) => {
        $crate::journal!(
            $level,
            $channel,
            $crate::joined_text!($line, $crate::CODE_SEPARATOR, $format)
            $(, $value)*
        )
    };
    ($level:ident, $channel:expr, subject = $subject:expr, tick = $tick:expr, $format:expr $(, $value:expr)* $(,)?) => {{
        let site: &'static $crate::JournalSite =
            $crate::journal_site!($level, $channel, leading = $crate::SUBJECT_VALUES, $format $(, $value)*);
        if site.is_enabled() {
            let subject: $crate::RawHandle = {
                use $crate::SubjectHandle as _;
                ($subject).raw()
            };
            let tick: $crate::TickIndex = $tick;
            $crate::write_record_about(
                site,
                subject,
                tick,
                &[$(&$value as &dyn $crate::EncodeArg),*],
            );
        }
    }};
    ($level:ident, $channel:expr, $format:expr $(, $value:expr)* $(,)?) => {{
        let site: &'static $crate::JournalSite =
            $crate::journal_site!($level, $channel, leading = 0, $format $(, $value)*);
        if site.is_enabled() {
            $crate::write_record(site, &[$(&$value as &dyn $crate::EncodeArg),*]);
        }
    }};
}
