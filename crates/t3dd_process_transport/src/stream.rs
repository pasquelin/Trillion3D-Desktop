//! The error stream of a call (`001-socle-du-moteur-et-reglages/amendements/072-le-transport-d-un-fournisseur-de-commandes-par-processus.md`, points 6 and 8): a pipe read
//! by a thread of its own (`provider-read`), as the call runs, without polling; its lines cut in
//! the buffer of the reading, the event lines of the provider passed to `ProviderReply::event`
//! borrowed from it, every line kept in the bounded end of the stream (`Tail`). The end of a call
//! never waits for the end of the stream: under Unix, a drain bounded by what the pipe held at the
//! word; under Windows, the end of the pipe follows the job, awaited until the later of the
//! deadline of the call and `STREAM_END_WAIT` after the end of its leader, at most.

#[cfg(unix)]
mod unix;
#[cfg(windows)]
mod windows;

#[cfg(unix)]
pub(crate) use unix::{
    LeftReader, ReaderControl, ReaderKeeper, STREAM_END_ENDS_A_CALL, spawn_reader,
    stream_awaited_after,
};
#[cfg(all(windows, test))]
pub(crate) use windows::LEFT_REASON;
#[cfg(windows)]
pub(crate) use windows::{
    LeftReader, ReaderControl, ReaderKeeper, STREAM_END_ENDS_A_CALL, spawn_reader,
    stream_awaited_after,
};

use std::io::{self, Read};
use std::process::ChildStderr;
use std::sync::mpsc::Sender;
use std::sync::{Arc, Mutex};

use t3dd_command::ProviderReply;

use t3dd_base::sync::MutexThroughPoison;

use crate::transport::Stop;

/// The case the stream and the answer share, made once per transport: the reply of the call in
/// flight, the pipe handed to the reading thread, the end kept and the count of the lines cut.
/// The reading thread takes it the time to pass a line or to write it in the end kept; the thread
/// of the transport the time to put or take what is its own. No frame waits for this lock.
pub(crate) struct CallStream {
    /// The reply of the call in flight; `None` between two calls, or once left.
    pub(crate) reply: Option<ProviderReply>,
    /// The read end of the pipe of the call launched, handed to the reading thread.
    pub(crate) pipe: Option<ChildStderr>,
    /// The end of the error stream kept, `error_tail_bytes` long.
    pub(crate) tail: Tail,
    /// The lines of this call longer than the longest event line.
    pub(crate) cut_lines: u32,
    /// The longest event line passed, from the last description.
    pub(crate) line_bytes: usize,
    /// The domains of the provider: a line whose first word starts with one, then a dot, is one
    /// of its events.
    domains: &'static [&'static str],
    /// What the reading thread did, for the tests.
    #[cfg(test)]
    pub(crate) probe: Option<Arc<crate::tests::probe::Probe>>,
}

/// The case shared by the thread of the transport and the reading thread.
pub(crate) type SharedStream = Arc<Mutex<CallStream>>;

impl CallStream {
    /// The case of a transport of the provider of `domains`; its longest line and its end kept
    /// are set by the description and at each call.
    pub(crate) fn shared(domains: &'static [&'static str]) -> SharedStream {
        Arc::new(Mutex::new(Self {
            reply: None,
            pipe: None,
            tail: Tail::with_capacity(0),
            cut_lines: 0,
            line_bytes: 0,
            domains,
            #[cfg(test)]
            probe: None,
        }))
    }

    /// Passes one complete line, its end of line (`\n` or `\r\n`) already taken off: kept in the
    /// end of the stream, and, when it is text and an event of the provider, given to the reply of
    /// the call.
    fn pass_line(&mut self, line: &[u8]) {
        self.tail.push(line);
        self.tail.push(LINE_END);
        if let (Ok(text), Some(reply)) = (core::str::from_utf8(line), &self.reply)
            && is_event(text, self.domains)
        {
            reply.event(text);
        }
        #[cfg(test)]
        if let Some(probe) = &self.probe {
            probe.line_passed();
        }
    }

    /// Keeps the start of a line longer than the longest event line, not passed; the journal says
    /// it once per call.
    fn cut_line(&mut self, start: &[u8], line_bytes: usize) {
        self.tail.push(start);
        self.cut_lines = self.cut_lines.saturating_add(1);
        if self.cut_lines == 1 {
            t3dd_journal::journal!(
                warn,
                t3dd_command::codes::CHANNEL,
                "a line of the error stream of a provider was longer than {} bytes: it is not passed as an event, its start is kept in the end of its errors",
                line_bytes
            );
        }
    }

    /// Ends the line cut whose rest was skipped.
    fn end_cut_line(&mut self) {
        self.tail.push(LINE_END);
    }
}

/// Tells the thread of the transport, when the reading thread ends, whatever stopped it (a word
/// `CLOSE`, a fault of the system, a panic), that it is gone: a drain asked is never awaited from
/// a thread that will not answer.
/// It carries the number of the reading thread, so that the end of one replaced already is never
/// taken for the end of the one that replaced it.
pub(crate) struct GoneOnExit(pub(crate) Sender<Stop>, pub(crate) u64);

impl Drop for GoneOnExit {
    fn drop(&mut self) {
        // The thread of the transport gone too: no one is left to tell.
        let _told = self.0.send(Stop::ReaderGone(self.1));
    }
}

/// Whether the reading thread falls now, as a test asks: at the pipe it is given, or, with
/// `after_call`, once the stream of a call is done.
#[cfg(test)]
pub(crate) fn falls(stream: &Mutex<CallStream>, after_call: bool) -> bool {
    stream.locked().probe.as_ref().is_some_and(|probe| {
        let lever = if after_call {
            &probe.reader_falls_after_call
        } else {
            &probe.reader_falls
        };
        lever.swap(false, core::sync::atomic::Ordering::SeqCst)
    })
}

/// Holds a reading thread fallen, its pair or its lane closed already, before it says it is gone,
/// until the thread of the transport lets it go, when a test asks: what forces the end of a
/// reading thread to be heard after the call that meets it dead.
#[cfg(test)]
pub(crate) fn hold_before_gone(stream: &Mutex<CallStream>) {
    let probe = stream.locked().probe.clone();
    if let Some(probe) = probe {
        probe.hold_until_released();
    }
}

/// Reads into `into`, made again when the system interrupts the read.
fn read_again_on_interrupt(from: &mut impl Read, into: &mut [u8]) -> io::Result<usize> {
    loop {
        match from.read(into) {
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            read => return read,
        }
    }
}

/// Fixed (structure): the end of a line.
const LINE_END: &[u8] = b"\n";

/// Fixed (structure): the end of a line, as a byte.
const LINE_END_BYTE: u8 = b'\n';

/// Whether `line` is an event of a provider of `domains`: its first word starts with one of them,
/// then a dot.
fn is_event(line: &str, domains: &[&str]) -> bool {
    line.split_ascii_whitespace()
        .next()
        .and_then(|word| word.split_once('.'))
        .is_some_and(|(domain, _)| domains.contains(&domain))
}

/// The end of the error stream kept: a ring of bytes, its capacity made at its birth and again
/// only when the setting changes, never per line.
pub(crate) struct Tail {
    /// The bytes, `capacity` long once full.
    bytes: Vec<u8>,
    /// Its length, once full.
    capacity: usize,
    /// Where the oldest byte is, once the ring is full.
    start: usize,
}

impl Tail {
    /// An empty end, `capacity` bytes long at most.
    fn with_capacity(capacity: usize) -> Self {
        Self {
            bytes: Vec::with_capacity(capacity),
            capacity,
            start: 0,
        }
    }

    /// Empties it for a call, made again only when `capacity` changed.
    pub(crate) fn reset(&mut self, capacity: usize) {
        if self.capacity == capacity {
            self.bytes.clear();
            self.start = 0;
        } else {
            *self = Self::with_capacity(capacity);
        }
    }

    /// Keeps `more` after what it holds, the oldest bytes let go past its capacity.
    fn push(&mut self, more: &[u8]) {
        let capacity = self.capacity;
        if capacity == 0 {
            return;
        }
        let more = more
            .len()
            .checked_sub(capacity)
            .and_then(|skipped| more.get(skipped..))
            .unwrap_or(more);
        let room = capacity.saturating_sub(self.bytes.len());
        let (into_room, mut over) = more.split_at(room.min(more.len()));
        self.bytes.extend_from_slice(into_room);
        // Past the room, the oldest bytes are written over, in at most two runs.
        while !over.is_empty() {
            let run = capacity.saturating_sub(self.start).min(over.len());
            let (now, later) = over.split_at(run);
            if let Some(oldest) = self.bytes.get_mut(self.start..self.start + run) {
                oldest.copy_from_slice(now);
            }
            self.start = (self.start + run) % capacity;
            over = later;
        }
    }

    /// What it holds, oldest first, as text: the bytes that are not text replaced, copied once
    /// when they all are.
    pub(crate) fn text(&self) -> String {
        let (newest, oldest) = self.bytes.split_at(self.start);
        let mut ordered = Vec::with_capacity(self.bytes.len());
        ordered.extend_from_slice(oldest);
        ordered.extend_from_slice(newest);
        String::from_utf8(ordered)
            .unwrap_or_else(|error| String::from_utf8_lossy(error.as_bytes()).into_owned())
    }
}

/// Fixed (structure): the room of the end of a line in the buffer, `\r\n` at most.
const LINE_END_ROOM: usize = 2;

/// The buffer of the reading: one line long at most, and its end, made at the birth of the
/// reading thread and again only when the description changes the longest event line.
pub(crate) struct LineReader {
    /// The longest line passed, its end of line taken off.
    line_bytes: usize,
    /// The bytes read and not passed yet: a line incomplete at its start.
    buffer: Vec<u8>,
    /// How many bytes of `buffer` are read.
    filled: usize,
    /// The rest of a line too long is skipped up to its end.
    skipping: bool,
}

impl LineReader {
    /// A buffer for lines of `line_bytes` at most, and their end.
    pub(crate) fn new(line_bytes: usize) -> Self {
        Self {
            line_bytes,
            buffer: vec![0; line_bytes.saturating_add(LINE_END_ROOM)],
            filled: 0,
            skipping: false,
        }
    }

    /// Makes the buffer again when the longest line changed; between two calls only.
    pub(crate) fn fit(&mut self, line_bytes: usize) {
        if self.line_bytes != line_bytes {
            *self = Self::new(line_bytes);
        }
    }

    /// The room where the next bytes are read: never empty.
    pub(crate) fn room(&mut self) -> &mut [u8] {
        self.buffer.get_mut(self.filled..).unwrap_or_default()
    }

    /// Takes the `read` bytes just read in [`Self::room`]: each complete line passed, a line
    /// longer than the buffer cut, what stays incomplete kept at the start of the buffer.
    pub(crate) fn took(&mut self, read: usize, stream: &Mutex<CallStream>) {
        let line_bytes = self.line_bytes;
        let from = self.filled;
        self.filled = self.filled.saturating_add(read).min(self.buffer.len());
        let mut case = stream.locked();
        let mut line_start = 0;
        let mut search = from;
        while let Some(end) = self
            .buffer
            .get(search..self.filled)
            .and_then(|new| new.iter().position(|&byte| byte == LINE_END_BYTE))
            .map(|at| search + at)
        {
            if self.skipping {
                self.skipping = false;
                case.end_cut_line();
            } else if let Some(line) = self.buffer.get(line_start..end) {
                // Its length counted without its end of line, `\n` or `\r\n`.
                let text = line.strip_suffix(b"\r").unwrap_or(line);
                if text.len() > line_bytes {
                    case.cut_line(text, line_bytes);
                    case.end_cut_line();
                } else {
                    case.pass_line(text);
                }
            }
            line_start = end + 1;
            search = line_start;
        }
        if self.skipping {
            // The rest of a line too long, up to its end: never kept.
            self.filled = 0;
            return;
        }
        if line_start > 0 {
            self.buffer.copy_within(line_start..self.filled, 0);
            self.filled -= line_start;
        }
        if self.filled == self.buffer.len() {
            if let Some(start) = self.buffer.get(..self.filled) {
                case.cut_line(start, line_bytes);
            }
            self.skipping = true;
            self.filled = 0;
        }
    }

    /// Ends the stream: a line left incomplete goes to the end kept, not passed.
    pub(crate) fn finish(&mut self, stream: &Mutex<CallStream>) {
        let mut case = stream.locked();
        if let Some(rest) = self.buffer.get(..self.filled)
            && !rest.is_empty()
            && !self.skipping
        {
            case.tail.push(rest);
            case.tail.push(LINE_END);
        }
        self.filled = 0;
        self.skipping = false;
    }
}
