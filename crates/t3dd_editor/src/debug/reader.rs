//! The reading of the engine by the debugging: its observing commands, sent on a source of calls of
//! its own beside the editor's (their answers wake the loop as every other), at most once a period,
//! only while its pill or its panel shows, and never while answers of the last reading are awaited.
//!
//! It keeps no image going: only an image of a movement asks a reading ([`Reader::image`], told by
//! [`crate::movement`]), never one of the editor for itself, whatever asked it. Once the movement
//! stops, it reads one last time, then only the times of the graphics card, which come a few images
//! late, until that of the last image (`editor.debug.card_readings` times at most), then sleeps. A still
//! view is thus never drawn again for it, but to show its last measures.

use std::sync::Arc;
use std::time::{Duration, Instant};

use t3dd_command::{CallRequest, CallTicket, Envelope, InvocationId, LocalSource, Registry};
use t3dd_platform::WindowId;

use super::{Debug, rows};
use crate::labels::{Label, Language};

/// Fixed (format): the arguments of a command that takes none.
const NO_ARGS: &str = "{}";

/// Fixed (structure): the commands of a reading, whose answers it awaits together.
const READING: usize = 10;

/// Fixed (structure): the pages of the history read on in one turn of the loop: a long history never
/// holds it.
const PAGES_A_TURN: usize = 3;

/// Fixed (structure): the calls of a person awaited at most: past it, the engine is not answering
/// and a click asks nothing more.
const ASKED_MOST: usize = 8;

/// Fixed (format): the command that shows or hides the measures of the engine.
const MEASURING: &str = "debug_panel.visibility.set";

/// Fixed (format): the most ranges asked of the timing: all those the engine gives in one answer,
/// which its own `command.list_limit_max` bounds.
const RANGES: u32 = u32::MAX;

/// How the reading goes, as the settings say it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Pace {
    /// The time between two readings.
    pub(crate) period: Duration,
    /// The time the engine takes to say its figures after an image: the last reading waits for it.
    pub(crate) figures: Duration,
    /// The last images whose steps are asked.
    pub(crate) steps: u32,
    /// The most readings of the graphics card alone once the view stopped.
    pub(crate) card: u32,
    /// Whether an image is wanted that did not leave yet: a view that waits for it is not still.
    pub(crate) waits: bool,
}

/// What an answer is for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum For {
    /// The lines of the panel.
    Reading,
    /// A person, who clicked on a line: said in the log.
    Person,
    /// Nobody: it says nothing.
    Nothing,
    /// The windows, one of which a person asked the image of.
    Capture,
}

/// A call sent, not answered yet.
#[derive(Debug)]
struct Awaited {
    call: InvocationId,
    command: &'static str,
    /// Its arguments, kept for the log alone.
    args: String,
    what: For,
}

/// The answer of a command a person asked, for the log.
#[derive(Debug, PartialEq)]
pub(crate) struct Said {
    pub(crate) command: &'static str,
    /// Its arguments, in JSON.
    pub(crate) args: String,
    /// Its result in JSON, or its refusal.
    pub(crate) answer: String,
    pub(crate) refused: bool,
}

impl Said {
    /// What a click is answered when the editor runs without its engine.
    pub(crate) fn no_engine(language: Language) -> Self {
        Self {
            command: "editor.debug",
            args: String::from(NO_ARGS),
            answer: Label::EngineStopped.text(language).to_owned(),
            refused: true,
        }
    }
}

/// A reading that ended.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Ended {
    /// Every command, and the time it took on the loop.
    Whole(Duration),
    /// The times of the graphics card alone: its cost is not said, as a line written again would draw
    /// a view at rest again.
    Card,
}

/// The reading of the engine by the debugging.
pub(crate) struct Reader {
    commands: Arc<Registry>,
    /// Taken as this goes, to be closed.
    source: Option<LocalSource>,
    awaited: Vec<Awaited>,
    /// When the next reading is due; none: it sleeps.
    pub(crate) due: Option<Instant>,
    /// Whether an image of a movement was drawn since the last reading.
    moved: bool,
    /// The readings of the graphics card alone still allowed since the view stopped; none while it
    /// moves.
    card_left: Option<u32>,
    /// The time its last reading took on the loop, its commands sent and its answers read.
    spent: Duration,
    /// Whether the time of the last reading was not given yet.
    untold: bool,
    /// Whether the last reading is of the graphics card alone.
    card_alone: bool,
    /// Whether it asked the engine to measure, its measures being hidden.
    measuring: bool,
    /// Whether that was asked since its measures were last seen shown.
    asked: bool,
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
            card_left: None,
            spent: Duration::ZERO,
            untold: false,
            card_alone: false,
            measuring: false,
            asked: false,
        }
    }

    /// Asks the engine to measure when its measures are hidden, once until they are seen shown
    /// ([`Self::measured`]): the panel opened without the pill has figures all the same. Read again a
    /// `period` later.
    pub(crate) fn measure(&mut self, now: Instant, period: Duration) {
        if !std::mem::replace(&mut self.asked, true) {
            self.measuring = true;
            let _queued = self.send(MEASURING, r#"{"visible":true}"#, For::Nothing);
            self.moved = true;
            self.due = Some(now + period);
        }
    }

    /// The measures of the engine are shown: hidden again, they are asked again.
    pub(crate) fn measured(&mut self) {
        self.asked = false;
    }

    /// Lets go what it asked to measure, before it is closed.
    pub(crate) fn rest(&mut self) {
        if std::mem::take(&mut self.measuring) {
            let _queued = self.send(MEASURING, r#"{"visible":false}"#, For::Nothing);
        }
    }

    /// An image of a movement was drawn, or a command played: a reading is due within `period`.
    pub(crate) fn image(&mut self, now: Instant, period: Duration) {
        self.moved = true;
        let next = now + period;
        self.due = Some(self.due.map_or(next, |due| due.min(next)));
    }

    /// `debug` reads the measures of `window` from now; of another than before, a reading is due within
    /// `period`, whatever the view does: nothing else asks one of a view at rest.
    pub(crate) fn follow(
        &mut self,
        debug: &mut Debug,
        window: Option<WindowId>,
        (now, period): (Instant, Duration),
    ) {
        debug.watch(window);
        if debug.take_left() {
            self.image(now, period);
        }
    }

    /// Sends a reading when it is due, `debug` saying what to ask: after images, one more once the
    /// engine said the figures of their end, then none. What the engine answers at once is taken at
    /// once.
    pub(crate) fn read(&mut self, debug: &mut Debug, now: Instant, pace: Pace) {
        if self.due.is_none_or(|due| due > now) {
            return;
        }
        // Answers of the last reading still to come: the engine is late, never asked more.
        if self.awaited.iter().any(|one| one.what == For::Reading) {
            self.due = Some(now + pace.period);
            return;
        }
        // One reading past the last image, for the figures of its end.
        let moved = std::mem::take(&mut self.moved) || pace.waits;
        self.due = moved.then(|| now + pace.period.max(pace.figures));
        debug.begin(!moved);
        let steps = steps_args(pace.steps, debug.output());
        if let Some(left) = self.card_left.filter(|_| !moved) {
            // Read whole since the view stopped: only the times of the card are still to come.
            self.card_left = Some(left.saturating_sub(1));
            if let Some(envelope) = self.send(rows::TIMING, &steps, For::Reading) {
                self.take(debug, rows::TIMING, &envelope);
            }
            (self.untold, self.card_alone) = (true, true);
            return;
        }
        let began = Instant::now();
        self.card_left = (!moved).then_some(pace.card);
        let history = history_args(debug);
        // The display first: it says which images and which times of the card are of the window
        // watched.
        let asked = [
            (rows::MEASURES, NO_ARGS),
            (rows::PRESENT, NO_ARGS),
            (rows::HISTORY, history.as_str()),
            (rows::TIMING, steps.as_str()),
            (rows::CARD_MEMORY, NO_ARGS),
            (rows::RENDER, NO_ARGS),
            (rows::GRAPH, NO_ARGS),
            (rows::TASKS, NO_ARGS),
        ];
        let device = (!debug.device_known()).then_some((rows::ADAPTERS, NO_ARGS));
        // As long as the scene has shapes: read when its counts changed, and as the view stops.
        let shapes = (debug.triangles_due || !moved).then_some((rows::MESHES, NO_ARGS));
        for (command, args) in asked.into_iter().chain(device).chain(shapes) {
            if let Some(envelope) = self.send(command, args, For::Reading) {
                self.take(debug, command, &envelope);
                if command == rows::HISTORY {
                    self.read_on(debug);
                }
            }
        }
        self.spent = began.elapsed();
        (self.untold, self.card_alone) = (true, false);
    }

    /// Plays `command` with `args` for a person: its answer comes by [`Self::answers`]; at once when
    /// it is refused at once.
    pub(crate) fn ask(&mut self, command: &'static str, args: &str) -> Option<Said> {
        if self.awaited.len() >= READING + ASKED_MOST {
            return None;
        }
        let envelope = self.send(command, args, For::Person)?;
        Some(said((command, args), &envelope, &self.commands))
    }

    /// Asks the last image of the window `debug` measures, written in a file: what was written is
    /// said as the answer of a command a person asked.
    pub(crate) fn capture(&mut self, debug: &Debug) -> Option<Said> {
        if self.awaited.len() >= READING + ASKED_MOST {
            return None;
        }
        let windows = self.send(rows::SURFACES, NO_ARGS, For::Capture)?;
        self.export(debug, &windows)
    }

    /// Asks the image of the window of `debug` among `windows`; what is said at once of it.
    fn export(&mut self, debug: &Debug, windows: &Envelope) -> Option<Said> {
        if windows.error.is_some() {
            return Some(said((rows::SURFACES, NO_ARGS), windows, &self.commands));
        }
        let answer = windows.json_value(&self.commands);
        match debug.capture_args(&answer["result"]) {
            Some(args) => {
                let envelope = self.send(rows::CAPTURE, &args, For::Person)?;
                Some(said((rows::CAPTURE, &args), &envelope, &self.commands))
            }
            None => Some(Said {
                command: rows::CAPTURE,
                args: String::from(NO_ARGS),
                answer: Label::DebugCaptureNone.text(debug.language()).to_owned(),
                refused: true,
            }),
        }
    }

    /// Sends `command`; its answer when it is ready at once.
    fn send(&mut self, command: &'static str, args: &str, what: For) -> Option<Box<Envelope>> {
        let source = self.source.as_mut()?;
        match source.call(&self.commands, CallRequest::json(command, args)) {
            CallTicket::Queued(call) => {
                let args = match what {
                    For::Person => args.to_owned(),
                    For::Reading | For::Capture | For::Nothing => String::new(),
                };
                self.awaited.push(Awaited {
                    call,
                    command,
                    args,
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
                For::Person => say(said((one.command, &one.args), &envelope, &self.commands)),
                For::Capture => {
                    if let Some(said) = self.export(debug, &envelope) {
                        say(said);
                    }
                }
                For::Nothing => {}
                For::Reading => {
                    self.take(debug, one.command, &envelope);
                    if one.command == rows::HISTORY {
                        self.read_on(debug);
                    }
                    read = true;
                }
            }
        }
        if read {
            self.spent += began.elapsed();
        }
    }

    /// Gives `debug` what `envelope` answers of `command`; refused, its lines have no value.
    /// Another window measured than before is read whole at once.
    fn take(&mut self, debug: &mut Debug, command: &'static str, envelope: &Envelope) {
        if envelope.error.is_none() {
            debug.take(command, &envelope.json_value(&self.commands)["result"]);
        } else {
            debug.refused(command);
        }
        if debug.take_left() {
            self.moved = true;
            self.due = Some(Instant::now());
        }
    }

    /// Reads on the history cut at a page, a few pages in a turn; what is left is of a reading due
    /// at once.
    fn read_on(&mut self, debug: &mut Debug) {
        for _ in 0..PAGES_A_TURN {
            if !debug.behind {
                return;
            }
            let args = history_args(debug);
            let Some(next) = self.send(rows::HISTORY, &args, For::Reading) else {
                return;
            };
            self.take(debug, rows::HISTORY, &next);
        }
        if debug.behind {
            self.moved = true;
            self.due = Some(Instant::now());
        }
    }

    /// Whether every answer of the last reading came.
    pub(crate) fn settled(&self) -> bool {
        !self.awaited.iter().any(|one| one.what == For::Reading)
    }

    /// Reads the card again `wait` after `now` while the time of the last image of a view that stopped is
    /// still to come in `debug`, a bounded number of times; it asks for no image.
    pub(crate) fn follow_card(&mut self, debug: &Debug, now: Instant, wait: Duration) {
        if self.due.is_none() && self.card_left.is_some_and(|left| left > 0) && debug.awaits_card()
        {
            self.due = Some(now + wait);
        }
    }

    /// The last reading, given once, when all its answers came: a line written again at each image it
    /// shows would ask the next.
    pub(crate) fn ended(&mut self) -> Option<Ended> {
        (self.settled() && std::mem::take(&mut self.untold)).then_some(if self.card_alone {
            Ended::Card
        } else {
            Ended::Whole(self.spent)
        })
    }
}

/// The arguments that read the history past the last image `debug` holds.
fn history_args(debug: &Debug) -> String {
    rows::history_args(debug.history_at(), debug.output())
}

/// The arguments that read the steps of the last `images` images of the stage `output`, all their
/// ranges.
fn steps_args(images: u32, output: Option<u64>) -> String {
    let mut args = rows::timing_args(images, output);
    args["limit"] = RANGES.into();
    args.to_string()
}

/// What `envelope` says of `command` called with `args`.
fn said((command, args): (&'static str, &str), envelope: &Envelope, commands: &Registry) -> Said {
    let answer = envelope.json_value(commands);
    Said {
        command,
        args: args.to_owned(),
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
