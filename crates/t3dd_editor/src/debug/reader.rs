//! The reading of the engine by the debugging: its observing commands, sent on a source of calls of
//! its own beside the editor's (their answers wake the loop as every other), at most once a period,
//! only while its pill or its panel shows, and never while answers of the last reading are awaited.
//!
//! It keeps no image going: once the images stop, it reads one last time, then sleeps until an image
//! it did not ask itself is drawn ([`Reader::image`]). A still view is thus never drawn again for
//! it, but the once that shows its last measures.

use std::sync::Arc;
use std::time::{Duration, Instant};

use t3dd_command::{CallRequest, CallTicket, Envelope, InvocationId, LocalSource, Registry};

use super::{Debug, rows};

/// Fixed (format): the arguments of a command that takes none.
const NO_ARGS: &str = "{}";

/// Fixed (structure): the commands of a reading, whose answers it awaits together.
const READING: usize = 9;

/// Fixed (structure): a click at a time is answered: the calls of a person awaited at most, those
/// past it said in the log without their answer.
const ASKED_MOST: usize = 8;

/// What an answer is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum For {
    /// The lines of the panel.
    Reading,
    /// A person, who clicked on a line: said in the log.
    Person,
}

/// A call sent, not answered yet.
#[derive(Clone, Copy, Debug)]
struct Awaited {
    call: InvocationId,
    command: &'static str,
    what: For,
}

/// The answer of a command a person asked, for the log.
#[derive(Debug, PartialEq)]
pub(crate) struct Said {
    pub(crate) command: &'static str,
    /// Its result in JSON, or its refusal.
    pub(crate) answer: String,
    pub(crate) refused: bool,
}

/// The reading of the engine by the debugging.
pub(crate) struct Reader {
    commands: Arc<Registry>,
    /// Taken as this goes, to be closed.
    source: Option<LocalSource>,
    awaited: Vec<Awaited>,
    /// When the next reading is due; none: it sleeps.
    pub(crate) due: Option<Instant>,
    /// Whether an image it did not ask was drawn since the last reading.
    moved: bool,
    /// Whether the next image is asked by what it read alone.
    own_image: bool,
    /// The time its last reading took on the loop, its commands sent and its answers read.
    spent: Duration,
    /// Whether the time of the last reading was not given yet.
    untold: bool,
}

impl Reader {
    /// A reader on `commands` by `source`, its first reading due at once.
    pub(crate) fn new((commands, source): (Arc<Registry>, LocalSource)) -> Self {
        Self {
            commands,
            source: Some(source),
            awaited: Vec::with_capacity(READING + ASKED_MOST),
            due: Some(Instant::now()),
            moved: true,
            own_image: false,
            spent: Duration::ZERO,
            untold: false,
        }
    }

    /// An image was drawn: unless it was asked by what was read alone, a reading is due within
    /// `period`.
    pub(crate) fn image(&mut self, now: Instant, period: Duration) {
        if !std::mem::take(&mut self.own_image) {
            self.moved = true;
            self.due = self.due.or(Some(now + period));
        }
    }

    /// The image asked next shows what was read: it wakes no reading.
    pub(crate) fn asks_image(&mut self) {
        self.own_image = true;
    }

    /// Sends a reading when it is due, `debug` saying what to ask, its steps those of the last
    /// `images` images: after images, one more a `period` later, then none. What the engine answers
    /// at once is taken at once.
    pub(crate) fn read(
        &mut self,
        debug: &mut Debug,
        now: Instant,
        (period, images): (Duration, u32),
    ) {
        if self.due.is_none_or(|due| due > now) {
            return;
        }
        // Answers of the last reading still to come: the engine is late, never asked more.
        if self.awaited.iter().any(|one| one.what == For::Reading) {
            self.due = Some(now + period);
            return;
        }
        // One reading past the last image, for the figures of its end.
        self.due = std::mem::take(&mut self.moved).then_some(now + period);
        let began = Instant::now();
        let history = match debug.history_at() {
            Some(after) => format!(r#"{{"kind":"image","after":{after}}}"#),
            None => String::from(r#"{"kind":"image"}"#),
        };
        let steps = format!(r#"{{"images":{images}}}"#);
        let asked = [
            (rows::MEASURES, NO_ARGS),
            (rows::HISTORY, history.as_str()),
            (rows::TIMING, steps.as_str()),
            (rows::PRESENT, NO_ARGS),
            (rows::CARD_MEMORY, NO_ARGS),
            (rows::RENDER, NO_ARGS),
            (rows::MESHES, NO_ARGS),
            (rows::GRAPH, NO_ARGS),
            (rows::TASKS, NO_ARGS),
        ];
        let device = (!debug.device_known()).then_some((rows::ADAPTERS, NO_ARGS));
        for (command, args) in asked.into_iter().chain(device) {
            if let Some(envelope) = self.send(command, args, For::Reading) {
                self.take(debug, command, &envelope);
            }
        }
        self.spent = began.elapsed();
        self.untold = true;
    }

    /// Plays `command` for a person: its answer comes by [`Self::answers`]; at once when it is
    /// refused at once.
    pub(crate) fn ask(&mut self, command: &'static str) -> Option<Said> {
        if self.awaited.len() >= READING + ASKED_MOST {
            return None;
        }
        let envelope = self.send(command, NO_ARGS, For::Person)?;
        Some(said(command, &envelope, &self.commands))
    }

    /// Sends `command`; its answer when it is ready at once.
    fn send(&mut self, command: &'static str, args: &str, what: For) -> Option<Box<Envelope>> {
        let source = self.source.as_mut()?;
        match source.call(&self.commands, CallRequest::json(command, args)) {
            CallTicket::Queued(call) => {
                self.awaited.push(Awaited {
                    call,
                    command,
                    what,
                });
                None
            }
            CallTicket::Ready(envelope) => Some(envelope),
        }
    }

    /// Reads the answers that came into `debug`; those a person asked are given to `say`.
    pub(crate) fn answers(&mut self, debug: &mut Debug, mut say: impl FnMut(Said)) {
        let began = Instant::now();
        let mut read = false;
        while let Some(envelope) = self
            .source
            .as_mut()
            .and_then(|source| source.next_answer(&self.commands))
        {
            let place = self
                .awaited
                .iter()
                .position(|one| one.call == envelope.invocation);
            let Some(one) = place.map(|place| self.awaited.swap_remove(place)) else {
                continue;
            };
            match one.what {
                For::Person => say(said(one.command, &envelope, &self.commands)),
                For::Reading => {
                    self.take(debug, one.command, &envelope);
                    read = true;
                }
            }
        }
        if read {
            self.spent += began.elapsed();
        }
    }

    /// Gives `debug` what `envelope` answers of `command`; refused, its lines stay as they are.
    fn take(&self, debug: &mut Debug, command: &'static str, envelope: &Envelope) {
        if envelope.error.is_none() {
            debug.take(command, &envelope.json_value(&self.commands)["result"]);
        }
    }

    /// Whether every answer of the last reading came.
    pub(crate) fn settled(&self) -> bool {
        !self.awaited.iter().any(|one| one.what == For::Reading)
    }

    /// The time the last reading took on the loop, given once, when all its answers came: a line
    /// written again at each image it shows would ask the next.
    pub(crate) fn ended(&mut self) -> Option<Duration> {
        (self.settled() && std::mem::take(&mut self.untold)).then_some(self.spent)
    }
}

/// What `envelope` says of `command`.
fn said(command: &'static str, envelope: &Envelope, commands: &Registry) -> Said {
    let answer = envelope.json_value(commands);
    Said {
        command,
        answer: match &envelope.error {
            Some(error) => error.to_string(),
            None => answer["result"].to_string(),
        },
        refused: envelope.error.is_some(),
    }
}

impl std::fmt::Debug for Reader {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.debug_struct("Reader")
            .field("awaited", &self.awaited.len())
            .field("due", &self.due)
            .finish_non_exhaustive()
    }
}

impl Drop for Reader {
    /// Its source closed.
    fn drop(&mut self) {
        if let Some(source) = self.source.take() {
            let _closed = source.close(&self.commands);
        }
    }
}
