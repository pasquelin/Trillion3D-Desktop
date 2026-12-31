//! The reading thread under Windows: a blocking read on its own thread. The standard library makes
//! the write end of the pipe inheritable only while it launches the child, under a lock of the
//! whole process: every holder of it is in the job, which the last signal empties, so the end of
//! the pipe follows the last signal. No safe way unblocks a synchronous read: the thread of the
//! transport waits for that end until the later of the deadline of the call and `STREAM_END_WAIT`
//! after the end of its leader, and leaves this thread otherwise.

use std::io;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use t3dd_base::sync::MutexThroughPoison;

use super::{GoneOnExit, LineReader, SharedStream, read_again_on_interrupt};
use crate::transport::Stop;

/// The way the thread of the transport says a pipe is in the case.
pub(crate) struct ReaderControl {
    given: Sender<()>,
}

impl ReaderControl {
    /// Says a pipe is in the case.
    pub(crate) fn give(&self) -> io::Result<()> {
        self.given
            .send(())
            .map_err(|_| io::Error::other("the reading thread is gone"))
    }

    /// Asks for no drain: the end of the pipe follows the job, and ends the call
    /// (`STREAM_END_ENDS_A_CALL`).
    pub(crate) fn drain(&self) -> io::Result<()> {
        Ok(())
    }
}

/// Makes the reading thread numbered `number` of the case `stream`, which tells its ends on
/// `stops`. It stops once its control is let go and no pipe is in hand.
///
/// # Errors
///
/// The thread refused by the system.
pub(crate) fn spawn_reader(
    stream: SharedStream,
    stops: Sender<Stop>,
    number: u64,
) -> io::Result<(ReaderControl, JoinHandle<()>)> {
    let (given, hearing) = channel();
    let handle = thread::Builder::new()
        .name("provider-read".to_owned())
        .spawn(move || {
            let gone = GoneOnExit(stops, number);
            read_until_closed(hearing, &stream, &gone.0);
            #[cfg(test)]
            super::hold_before_gone(&stream);
        })?;
    Ok((ReaderControl { given }, handle))
}

/// The loop of the reading thread: a pipe taken from the case at each word, read to its end.
fn read_until_closed(hearing: Receiver<()>, stream: &SharedStream, stops: &Sender<Stop>) {
    let line_bytes = stream.locked().line_bytes;
    let mut lines = LineReader::new(line_bytes);
    while hearing.recv().is_ok() {
        #[cfg(test)]
        if super::falls(stream, false) {
            return;
        }
        let pipe = {
            let mut case = stream.locked();
            lines.fit(case.line_bytes);
            case.pipe.take()
        };
        if let Some(mut pipe) = pipe {
            loop {
                let read = read_again_on_interrupt(&mut pipe, lines.room());
                #[cfg(test)]
                if let Some(probe) = &stream.locked().probe {
                    probe.reader_round();
                }
                match read {
                    Ok(0) | Err(_) => break,
                    Ok(read) => lines.took(read, stream),
                }
            }
        }
        lines.finish(stream);
        // The thread of the transport gone, no one is left to tell.
        let _told = stops.send(Stop::StreamEnded);
        #[cfg(test)]
        if super::falls(stream, true) {
            return;
        }
    }
}

/// Fixed (structure): the reason a call is refused while a reading thread is left.
pub(crate) const LEFT_REASON: &str =
    "the error stream of an earlier call is still held outside its job";

/// A reading thread left to end alone: what a generation gives the next one.
pub(crate) type LeftReader = Option<JoinHandle<()>>;

/// Under Windows, the end of the stream ends a call whose leader ended: the end of the pipe
/// follows the job.
pub(crate) const STREAM_END_ENDS_A_CALL: bool = true;

/// Until when, at least, the end of the stream of a call whose leader ended at `ended_at` is
/// awaited: `STREAM_END_WAIT` after it, the stop of a job being asynchronous.
pub(crate) fn stream_awaited_after(ended_at: Instant) -> Option<Instant> {
    Some(ended_at + crate::bounds::STREAM_END_WAIT)
}

/// The keeper of the reading thread across calls and generations: the reading thread left with
/// the stream of an earlier call held outside its job, or that of an earlier generation, not ended
/// yet; while one is, calls are refused, the reason said once.
pub(crate) struct ReaderKeeper {
    /// A reading thread is left: calls are refused until it ends.
    left: bool,
    /// The journal said the reading thread is left.
    left_said: bool,
    /// The reading thread of an earlier generation, left, not ended yet.
    inherited: Option<JoinHandle<()>>,
}

impl ReaderKeeper {
    /// The keeper of a generation, given what the one before left.
    pub(crate) fn new(inherited: Option<LeftReader>) -> Self {
        let inherited = inherited.flatten();
        Self {
            left: inherited.is_some(),
            left_said: false,
            inherited,
        }
    }

    /// Whether a reading thread may be born: an inherited one ended is joined first; never two at
    /// once.
    pub(crate) fn reader_may_be_born(&mut self) -> bool {
        if let Some(inherited) = self.inherited.take_if(|left| left.is_finished()) {
            let _ended = inherited.join();
            self.freed();
        }
        self.inherited.is_none()
    }

    /// Whether a call may be launched: refused, with the reason, while a reading thread is left.
    pub(crate) fn launch_allowed(&mut self) -> Result<(), String> {
        let _may_be_born = self.reader_may_be_born();
        if self.left {
            return Err(LEFT_REASON.to_owned());
        }
        Ok(())
    }

    /// No reading thread is left any more, and the next one left will be said.
    pub(crate) fn freed(&mut self) {
        self.left = false;
        self.left_said = false;
    }

    /// The end of the stream of a call not seen by its deadline: its reading thread is left.
    pub(crate) fn left_at_deadline(&mut self) {
        self.left = true;
    }

    /// Says, once, that a reading thread is left.
    pub(crate) fn say_left(&mut self) {
        if self.left && !self.left_said {
            self.left_said = true;
            t3dd_journal::journal!(
                warn,
                t3dd_command::codes::CHANNEL,
                "{}: the next calls of the provider are refused until it ends",
                LEFT_REASON
            );
        }
    }

    /// Ends the reading thread of a generation: let go, joined unless it is left; a reading thread
    /// left, or one inherited and not ended yet, is given to the next generation.
    pub(crate) fn end(self, reader: Option<(ReaderControl, JoinHandle<()>)>) -> LeftReader {
        if let Some((control, handle)) = reader {
            drop(control);
            if self.left {
                return Some(handle);
            }
            let _joined = handle.join();
        }
        self.inherited
    }
}
