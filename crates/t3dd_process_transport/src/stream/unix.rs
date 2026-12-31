//! The reading thread under Unix: at rest, `poll` without a deadline on one end of a pair of
//! sockets of the transport; a call launched, on that pair and the pipe of the call. The thread of
//! the transport speaks to it by three words on the pair.

use std::io;
use std::os::unix::net::UnixStream;
use std::process::ChildStderr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::Sender;
use std::thread::{self, JoinHandle};
use std::time::Instant;

use rustix::event::{PollFd, PollFlags, poll};
use rustix::net::{SendFlags, send};

use t3dd_base::sync::MutexThroughPoison;

use super::{GoneOnExit, LineReader, SharedStream, read_again_on_interrupt};
use crate::transport::Stop;

/// Fixed (structure): the word that says a pipe is in the case, to take.
const STREAM_GIVEN: u8 = b'g';

/// Fixed (structure): the word that asks for the drain of the pipe: what it holds at that instant
/// read, then the pipe closed.
const DRAIN: u8 = b'd';

/// Fixed (structure): the word that stops the reading thread.
const CLOSE: u8 = b'c';

/// Fixed (structure): how a word is sent: without the signal a write on a pair its reader closed
/// raises in a host that does not ignore it (`MSG_NOSIGNAL`), the error `EPIPE` said instead; where
/// the system has no such flag, the pair is made so (`SO_NOSIGPIPE`, `spawn_reader`).
#[cfg(not(any(target_vendor = "apple", target_os = "redox", target_os = "vita")))]
const SEND_FLAGS: SendFlags = SendFlags::NOSIGNAL;

/// Fixed (structure): how a word is sent, the pair made without the signal (`SO_NOSIGPIPE`).
#[cfg(any(target_vendor = "apple", target_os = "redox", target_os = "vita"))]
const SEND_FLAGS: SendFlags = SendFlags::empty();

/// Fixed (structure): the most words read from the pair at once.
const WORDS_AT_ONCE: usize = 16;

/// The end of the pair the thread of the transport speaks on, and the mark the reading thread
/// raises as it leaves its loop.
pub(crate) struct ReaderControl {
    pair: UnixStream,
    /// Raised by the reading thread before it closes its end of the pair: a word said after it is
    /// refused, whoever else still holds that end — a child of another thread of the program
    /// between its fork and its exec holds a copy of every descriptor, and the pair then takes the
    /// word without a reader ever to hear it.
    left: Arc<AtomicBool>,
}

impl ReaderControl {
    /// Says a pipe is in the case.
    pub(crate) fn give(&self) -> io::Result<()> {
        self.say(STREAM_GIVEN)
    }

    /// Asks for the drain of the pipe; the reading thread answers `Stop::Drained`.
    pub(crate) fn drain(&self) -> io::Result<()> {
        self.say(DRAIN)
    }

    /// Stops the reading thread.
    fn close(&self) -> io::Result<()> {
        self.say(CLOSE)
    }

    /// Sends `word` on the pair, never raising a signal: a reading thread that left its loop, or
    /// a pair its reader closed, answers `EPIPE`.
    fn say(&self, word: u8) -> io::Result<()> {
        if self.left.load(Ordering::Acquire) {
            return Err(io::Error::from(io::ErrorKind::BrokenPipe));
        }
        loop {
            match send(&self.pair, &[word], SEND_FLAGS) {
                Ok(1) => return Ok(()),
                Ok(_) => return Err(io::Error::from(io::ErrorKind::WriteZero)),
                Err(rustix::io::Errno::INTR) => {}
                Err(error) => return Err(error.into()),
            }
        }
    }
}

/// Makes the pair and the reading thread numbered `number` of the case `stream`, which tells its
/// ends on `stops`.
///
/// # Errors
///
/// The pair or the thread refused by the system.
pub(crate) fn spawn_reader(
    stream: SharedStream,
    stops: Sender<Stop>,
    number: u64,
) -> io::Result<(ReaderControl, JoinHandle<()>)> {
    let (ours, theirs) = UnixStream::pair()?;
    #[cfg(any(
        target_vendor = "apple",
        target_os = "freebsd",
        target_os = "dragonfly",
        target_os = "netbsd"
    ))]
    rustix::net::sockopt::set_socket_nosigpipe(&ours, true)?;
    let left = Arc::new(AtomicBool::new(false));
    let leaving = Arc::clone(&left);
    let handle = thread::Builder::new()
        .name("provider-read".to_owned())
        .spawn(move || {
            let gone = GoneOnExit(stops, number);
            read_until_closed(theirs, &stream, &gone.0, &leaving);
            #[cfg(test)]
            super::hold_before_gone(&stream);
        })?;
    Ok((ReaderControl { pair: ours, left }, handle))
}

/// What the reading thread holds between two waits.
struct Reading<'a> {
    /// The case shared with the thread of the transport.
    stream: &'a SharedStream,
    /// Where it tells the ends of the pipe and of the drain.
    stops: &'a Sender<Stop>,
    /// The buffer of the lines.
    lines: LineReader,
    /// The pipe of the call, once taken from the case; never left in the set once ended.
    pipe: Option<ChildStderr>,
    /// A test made the thread fall after a drain: its `Drained` is told once its pair is closed,
    /// so that the next call meets the pair closed.
    #[cfg(test)]
    drained_late: bool,
}

/// Raises the mark of a reading thread that leaves when it is dropped: at the end of its loop, or
/// as a panic unwinds it, before its end of the pair, a parameter of the loop, is closed.
struct LeftOnExit<'a>(&'a AtomicBool);

impl Drop for LeftOnExit<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

/// The loop of the reading thread, until the word `CLOSE`, or the end of the pair (the thread of
/// the transport gone); `left` raised as it leaves, by its end or by a panic, before its end of the
/// pair is closed and before anything it tells after.
fn read_until_closed(
    pair: UnixStream,
    stream: &SharedStream,
    stops: &Sender<Stop>,
    left: &AtomicBool,
) {
    // Dropped before `pair`, a parameter, which a panic drops after every local.
    let leaving = LeftOnExit(left);
    let line_bytes = stream.locked().line_bytes;
    let mut reading = Reading {
        stream,
        stops,
        lines: LineReader::new(line_bytes),
        pipe: None,
        #[cfg(test)]
        drained_late: false,
    };
    while let Ok((pair_ready, pipe_ready)) = reading.wait(&pair) {
        if !pipe_ready.is_empty() {
            reading.read_pipe(pipe_ready);
        }
        if !pair_ready.is_empty() && !reading.hear(&pair) {
            break;
        }
    }
    drop(leaving);
    drop(pair);
    #[cfg(test)]
    if reading.drained_late {
        let _told = stops.send(Stop::Drained);
    }
}

impl Reading<'_> {
    /// Waits, without a deadline, on the pair and the pipe of the call when one is held: what
    /// each is ready for.
    fn wait(&self, pair: &UnixStream) -> io::Result<(PollFlags, PollFlags)> {
        let wanted = PollFlags::IN;
        let ready = match &self.pipe {
            Some(pipe) => {
                let mut set = [PollFd::new(pair, wanted), PollFd::new(pipe, wanted)];
                rustix::io::retry_on_intr(|| poll(&mut set, None))?;
                let [pair_set, pipe_set] = &set;
                (pair_set.revents(), pipe_set.revents())
            }
            None => {
                let mut set = [PollFd::new(pair, wanted)];
                rustix::io::retry_on_intr(|| poll(&mut set, None))?;
                let [pair_set] = &set;
                (pair_set.revents(), PollFlags::empty())
            }
        };
        #[cfg(test)]
        if let Some(probe) = &self.stream.locked().probe {
            probe.reader_round();
        }
        Ok(ready)
    }

    /// Reads what the pipe holds once `poll` says it is `ready`: its lines passed; its end, or a
    /// fault, closes it and takes it out of the set.
    fn read_pipe(&mut self, ready: PollFlags) {
        let Some(pipe) = self.pipe.as_mut() else {
            return;
        };
        let read = if ready.intersects(PollFlags::IN | PollFlags::HUP) {
            read_again_on_interrupt(pipe, self.lines.room())
        } else {
            // `POLLERR` or `POLLNVAL` without a byte to read.
            Ok(0)
        };
        match read {
            Ok(0) | Err(_) => self.end_pipe(),
            Ok(read) => self.lines.took(read, self.stream),
        }
    }

    /// The end of the pipe: a line left incomplete kept, the pipe closed and out of the set, the
    /// thread of the transport told.
    fn end_pipe(&mut self) {
        self.lines.finish(self.stream);
        self.pipe = None;
        // The thread of the transport gone, no one is left to tell.
        let _told = self.stops.send(Stop::StreamEnded);
    }

    /// Reads the words on the pair, in their order: whether the thread goes on.
    fn hear(&mut self, pair: &UnixStream) -> bool {
        let mut words = [0; WORDS_AT_ONCE];
        let heard = match read_again_on_interrupt(&mut &*pair, &mut words) {
            Ok(0) | Err(_) => return false,
            Ok(heard) => heard,
        };
        for &word in words.get(..heard).unwrap_or_default() {
            match word {
                STREAM_GIVEN => {
                    #[cfg(test)]
                    if super::falls(self.stream, false) {
                        return false;
                    }
                    let mut case = self.stream.locked();
                    self.lines.fit(case.line_bytes);
                    self.pipe = case.pipe.take();
                }
                DRAIN => {
                    self.drain_quietly();
                    #[cfg(test)]
                    if super::falls(self.stream, true) {
                        self.drained_late = true;
                        return false;
                    }
                    let _told = self.stops.send(Stop::Drained);
                }
                CLOSE => return false,
                _ => {}
            }
        }
        true
    }

    /// The drain: the bytes the pipe holds at this instant read, and not one more, their lines
    /// passed, a line left incomplete kept; the pipe closed; the thread of the transport is told by
    /// the caller. Bounded by what the pipe held at the word, never by its end: a holder outside
    /// the tree that writes without end does not make it last.
    fn drain_quietly(&mut self) {
        if let Some(mut pipe) = self.pipe.take() {
            let mut left = rustix::io::ioctl_fionread(&pipe).unwrap_or(0);
            while left > 0 {
                let room = self.lines.room();
                let want = usize::try_from(left).map_or(room.len(), |left| left.min(room.len()));
                let Some(room) = room.get_mut(..want) else {
                    break;
                };
                match read_again_on_interrupt(&mut pipe, room) {
                    Ok(0) | Err(_) => break,
                    Ok(read) => {
                        self.lines.took(read, self.stream);
                        left = left.saturating_sub(u64::try_from(read).unwrap_or(u64::MAX));
                    }
                }
            }
        }
        self.lines.finish(self.stream);
    }
}

/// Under Unix, a drain bounded by what the pipe holds never leaves a reading thread: a generation
/// gives the next one nothing.
pub(crate) type LeftReader = ();

/// Under Unix, the end of the stream does not end a call whose leader ended: its drain does.
pub(crate) const STREAM_END_ENDS_A_CALL: bool = false;

/// Under Unix, the end of the stream is never awaited after the end of the leader: the drain
/// bounds it.
pub(crate) fn stream_awaited_after(_ended_at: Instant) -> Option<Instant> {
    None
}

/// The keeper of the reading thread across calls and generations: under Unix, no reading thread is
/// ever left, and it keeps nothing; its twin under Windows keeps the reading thread left.
pub(crate) struct ReaderKeeper;

impl ReaderKeeper {
    /// The keeper of a generation, given what the one before left: nothing, here.
    pub(crate) fn new(_inherited: Option<LeftReader>) -> Self {
        Self
    }

    /// Whether a reading thread may be born: always, here.
    pub(crate) fn reader_may_be_born(&mut self) -> bool {
        true
    }

    /// Whether a call may be launched: always, here.
    pub(crate) fn launch_allowed(&mut self) -> Result<(), String> {
        Ok(())
    }

    /// No reading thread is left: nothing to note, here.
    pub(crate) fn freed(&mut self) {}

    /// The end of a stream not seen by its deadline: never here, the drain bounding it.
    pub(crate) fn left_at_deadline(&mut self) {}

    /// Says a reading thread left once: none is, here.
    pub(crate) fn say_left(&mut self) {}

    /// Ends the reading thread of a generation: told to stop, then joined.
    pub(crate) fn end(self, reader: Option<(ReaderControl, JoinHandle<()>)>) -> LeftReader {
        if let Some((control, handle)) = reader {
            let _told = control.close();
            let _joined = handle.join();
        }
    }
}
