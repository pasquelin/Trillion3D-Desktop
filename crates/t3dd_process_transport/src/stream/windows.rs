//! The reading thread under Windows: a blocking read on its own thread. The standard library makes
//! the write end of the pipe inheritable only while it launches the child, under a lock of the
//! whole process: every holder of it is in the job, which the last signal empties, so the end of
//! the pipe follows the last signal. No safe way unblocks a synchronous read: the thread of the
//! transport waits for that end until the later of the deadline of the call and `STREAM_END_WAIT`
//! after the end of its leader, and leaves this thread otherwise.

use std::io;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::thread::{self, JoinHandle};

use super::{GoneOnExit, LineReader, SharedStream, read_again_on_interrupt};
use crate::locked;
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
    let line_bytes = locked(stream).line_bytes;
    let mut lines = LineReader::new(line_bytes);
    while hearing.recv().is_ok() {
        #[cfg(test)]
        if super::falls(stream, false) {
            return;
        }
        let pipe = {
            let mut case = locked(stream);
            lines.fit(case.line_bytes);
            case.pipe.take()
        };
        if let Some(mut pipe) = pipe {
            loop {
                let read = read_again_on_interrupt(&mut pipe, lines.room());
                #[cfg(test)]
                if let Some(probe) = &locked(stream).probe {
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
