//! The notices of AppKit about the full screen of a window (`windowDidEnterFullScreen:` and its
//! like), as the library of windows receives them: it writes a trace at the start of each, which
//! this reads. AppKit gives them to no safe call, and no other way says that an animation ended.

use core::fmt;
use std::sync::{Mutex, PoisonError};
use std::time::{Duration, Instant};

use t3dd_base::test_support::{TEST_PAUSE, until_within};
use tracing::field::{Field, Visit};
use tracing::span::{Attributes, Id, Record};
use tracing::{Event, Metadata, Subscriber};

/// Fixed (format): the module of the library of windows whose traces are read, and what its trace
/// writes before the name of a notice it starts to serve.
const DELEGATE: &str = "::window_delegate";
const STARTED: &str = "Triggered `";

/// Fixed (format): the end of the entry, and the end of the exit.
pub(crate) const ENTERED: &str = "windowDidEnterFullScreen:";
pub(crate) const LEFT: &str = "windowDidExitFullScreen:";
/// Fixed (format): the entry or the exit the system gave up.
const FAILED: &str = "windowDidFail";

/// Fixed (test): the longest an animation of the full screen may last.
const ANIMATION_LIMIT: Duration = Duration::from_secs(10);

static SEEN: Mutex<Vec<(String, Instant)>> = Mutex::new(Vec::new());

/// The reader of the traces, for the whole program.
struct Reader;

/// The message of one trace.
#[derive(Default)]
struct Message(String);

impl Visit for Message {
    fn record_debug(&mut self, field: &Field, value: &dyn fmt::Debug) {
        if field.name() == "message" {
            self.0 = format!("{value:?}");
        }
    }
}

impl Subscriber for Reader {
    fn enabled(&self, metadata: &Metadata<'_>) -> bool {
        metadata.target().ends_with(DELEGATE)
    }
    fn new_span(&self, _: &Attributes<'_>) -> Id {
        Id::from_u64(1)
    }
    fn record(&self, _: &Id, _: &Record<'_>) {}
    fn record_follows_from(&self, _: &Id, _: &Id) {}
    fn event(&self, event: &Event<'_>) {
        let mut message = Message::default();
        event.record(&mut message);
        if let Some(name) = message
            .0
            .strip_prefix(STARTED)
            .map(|rest| rest.trim_end_matches('`'))
            && name.contains("FullScreen")
        {
            SEEN.lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push((name.to_owned(), Instant::now()));
        }
    }
    fn enter(&self, _: &Id) {}
    fn exit(&self, _: &Id) {}
}

/// Reads the notices from now on; once per program.
pub(crate) fn read() -> Result<(), String> {
    tracing::subscriber::set_global_default(Reader).map_err(|error| error.to_string())
}

/// When the first notice whose name starts with `name` came.
pub(crate) fn came(name: &str) -> Option<Instant> {
    SEEN.lock()
        .unwrap_or_else(PoisonError::into_inner)
        .iter()
        .find(|(one, _)| one.starts_with(name))
        .map(|(_, at)| *at)
}

/// Waits for the notice `name`, calling `meanwhile` at each look: how long after `since` it came.
/// Red when the system gave the change up, or said nothing within [`ANIMATION_LIMIT`].
pub(crate) fn wait(
    name: &str,
    since: Instant,
    mut meanwhile: impl FnMut() -> Result<(), String>,
) -> Result<Duration, String> {
    let mut fault = Ok(());
    let ended = until_within(ANIMATION_LIMIT, TEST_PAUSE, &mut || {
        fault = meanwhile();
        fault.is_err() || came(name).is_some() || came(FAILED).is_some()
    });
    fault?;
    let seen = SEEN.lock().unwrap_or_else(PoisonError::into_inner).clone();
    let Some(at) = came(name).filter(|_| ended && came(FAILED).is_none()) else {
        return Err(format!("the system never said {name}: {seen:?}"));
    };
    let took = at.saturating_duration_since(since);
    eprintln!("{name} after {took:?}");
    Ok(took)
}
