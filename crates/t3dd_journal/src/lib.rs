//! The engine's log: what the engine says of itself, written without allocation and without
//! contention between threads.
//!
//! Work package P1. Design: `docs/design/core.md` (§3.5, §4, §9; amendments 2 and 3, §15).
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
//! at a service point (`any_ring_pending`, `drain`), and when the loop is idle the first
//! record written into an empty ring wakes it, once (`arm_idle_wake`).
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
//! ```

mod channels;
mod entry;
mod error;
mod level;
mod read;
mod record;
pub mod rules;
mod service;
pub mod settings;
mod site;
mod writer;

pub use channels::{
    ChannelDeclaration, JOURNAL_CHANNEL, JournalChannel, channels, freeze_channels,
    set_channel_level,
};
pub use entry::{JournalEntry, JournalGap};
pub use error::{JournalError, codes};
pub use level::{JournalLevel, LEVEL_COUNT};
pub use read::{
    JournalFilter, JournalSink, ReadReport, SubjectFilter, clear, newest_sequence, read_after,
    read_mark,
};
pub use record::RECORD_BYTES;
pub use service::{
    DrainReport, RecordObserver, any_ring_pending, drain, set_journal_file, set_record_observer,
    set_record_subscribers,
};
pub use settings::{JournalSettingsValues, apply_journal_settings};
pub use site::JournalSite;
#[doc(hidden)]
pub use site::format_marks;
pub use writer::{
    arm_idle_wake, disarm_idle_wake, register_current_thread, set_clock, set_idle_waker,
};
#[doc(hidden)]
pub use writer::{write_record, write_record_about};

/// What `journal!` writes its values through.
#[doc(hidden)]
pub use t3dd_base::{EncodeArg, TickIndex};

/// Writes a record of the journal, from any thread:
///
/// `journal!(level, channel, "text with {} marks", values…)`, or, about an object at a step,
/// `journal!(level, channel, subject = handle, tick = tick, "text", values…)`.
///
/// The level is `trace`, `debug`, `info`, `warn` (or `warning`) or `error`; the channel a
/// `&'static str` known at compile time. Each `{}` of the text takes the next value, written
/// when the record is read; the count of marks and of values is checked at compile time.
/// The values are evaluated only when the level of the channel keeps the record, and each
/// goes through its `EncodeArg`. A subject is a value written as a handle, and the step a
/// `TickIndex`: they take two of the twelve places of the values, and readers filter on them.
#[macro_export]
macro_rules! journal {
    ($level:ident, $channel:expr, subject = $subject:expr, tick = $tick:expr, $format:literal $(, $value:expr)* $(,)?) => {{
        const _: () = ::core::assert!(
            $crate::format_marks($format) == <[&str]>::len(&[$(::core::stringify!($value)),*]),
            "the marks of a journal record and its values are not as many"
        );
        static SITE: $crate::JournalSite = $crate::JournalSite::new(
            $crate::journal_level!($level),
            $channel,
            $format,
            ::core::file!(),
            ::core::line!(),
        );
        if SITE.is_enabled() {
            let tick: $crate::TickIndex = $tick;
            $crate::write_record_about(
                &SITE,
                &$subject,
                tick,
                &[$(&$value as &dyn $crate::EncodeArg),*],
            );
        }
    }};
    ($level:ident, $channel:expr, $format:literal $(, $value:expr)* $(,)?) => {{
        const _: () = ::core::assert!(
            $crate::format_marks($format) == <[&str]>::len(&[$(::core::stringify!($value)),*]),
            "the marks of a journal record and its values are not as many"
        );
        static SITE: $crate::JournalSite = $crate::JournalSite::new(
            $crate::journal_level!($level),
            $channel,
            $format,
            ::core::file!(),
            ::core::line!(),
        );
        if SITE.is_enabled() {
            $crate::write_record(&SITE, &[$(&$value as &dyn $crate::EncodeArg),*]);
        }
    }};
}
