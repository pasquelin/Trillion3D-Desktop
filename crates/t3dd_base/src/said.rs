//! What a program says to whoever launched it: a line on the standard output (`say!`) or on the
//! stream of errors (`say_error!`), written once for every program of the engine (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/004-core-t3dd-base-handles-identifiants-t.md`,
//! §3.3).
//!
//! A line that cannot be written (a pipe whose reader left, a terminal gone) is lost, and the
//! program goes on: `println!` and `eprintln!` panic there.
//!
//! A program that draws holds its stream of errors ([`hold_errors`]): its lines then wait in a
//! queue of [`LINES_WAITING`] places for a thread of its own, which writes them. A reader that is
//! slow, or stopped, never holds an image: past the places the lines are lost and counted. The
//! program makes that thread, so that nothing here starts one. A program that holds nothing writes
//! each line at once.

use std::fmt;
use std::io::Write;
use std::sync::atomic::{AtomicU8, AtomicU64, AtomicUsize, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::sync::{Condvar, Mutex, OnceLock};
use std::time::Duration;

use crate::sync::{CondvarThroughPoison, MutexThroughPoison};

/// Fixed (structure): the lines that wait for the thread that writes them, at most. A program says
/// a few at a time, at its start and at its end: many times that, and a small queue. Not a setting:
/// lines are said before the settings are read.
const LINES_WAITING: usize = 256;

/// Fixed (structure): how long the last lines of a program are waited for at least, whatever its
/// close still has: far longer than a reader that reads needs, even on a machine that is busy; only
/// a reader that is stopped makes a program wait it. Not a setting: a panic has none to read.
const LAST_LINES_WAIT: Duration = Duration::from_secs(1);

/// Fixed (format): a state of the way: the lines are written as they are said, no thread writes
/// them, or it ended.
const DIRECT: u8 = 0;
/// Fixed (format): a state of the way: the lines go to the thread that writes them.
const HELD: u8 = 1;
/// Fixed (format): a state of the way: the thread that writes the lines did not end in time, held
/// by the stream, and the lines are lost.
const STUCK: u8 = 2;

/// The way of the lines said on the stream of errors, once a program held it.
static ERRORS: OnceLock<Route> = OnceLock::new();

/// Says a line on the stream of errors, as `eprintln!` writes it; never a panic, and never a wait
/// while the program holds the stream ([`hold_errors`](crate::hold_errors)).
///
/// ```
/// let path = "a/file";
/// t3dd_base::say_error!("warning: {path}: not read");
/// ```
#[macro_export]
macro_rules! say_error {
    ($($line:tt)+) => {
        $crate::say_error(::core::format_args!($($line)+))
    };
}

/// Says a line on the standard output, as `println!` writes it; never a panic. It is written at
/// once: never during an image.
///
/// ```
/// t3dd_base::say!("{} files", 3);
/// ```
#[macro_export]
macro_rules! say {
    ($($line:tt)+) => {
        $crate::say(::core::format_args!($($line)+))
    };
}

/// Says `line` on the stream of errors: what `say_error!` calls.
pub fn say_error(line: fmt::Arguments<'_>) {
    match ERRORS.get() {
        Some(route) => route.say(line, &mut std::io::stderr()),
        None => write_line(&mut std::io::stderr(), line),
    }
}

/// Waits, `most` at the longest, until no line waits to be written; at once when the stream of
/// errors is not held. For a program about to end without the close of the stream (an exit by
/// force): never during an image.
pub fn settle_errors(most: Duration) {
    if let Some(route) = ERRORS.get() {
        route.settle(most);
    }
}

/// Says `line` on the standard output: what `say!` calls.
pub fn say(line: fmt::Arguments<'_>) {
    write_line(&mut std::io::stdout(), line);
}

/// Writes `line` and its end on `out`.
fn write_line(out: &mut dyn Write, line: fmt::Arguments<'_>) {
    write_whole(out, &whole(line));
}

/// The text of `line`, its end included.
fn whole(line: fmt::Arguments<'_>) -> String {
    format!("{line}\n")
}

/// Writes `line`, its end included, in one write, so that the lines of two threads never mix. A
/// stream that refuses it loses it.
fn write_whole(out: &mut dyn Write, line: &str) {
    let _lost = out.write_all(line.as_bytes()).and_then(|()| out.flush());
}

/// What goes to the thread that writes the lines.
enum Message {
    /// A line said, its end included.
    Line(String),
    /// The program ends.
    End,
}

/// The way of the lines from those who say them to the thread that writes them.
struct Route {
    /// One place more than [`LINES_WAITING`]: that of the end, always free.
    lines: SyncSender<Message>,
    /// The lines handed over and not written yet.
    waiting: AtomicUsize,
    /// The lines lost, not told yet.
    lost: AtomicU64,
    /// [`DIRECT`], [`HELD`] or [`STUCK`].
    state: AtomicU8,
    /// Held by who waits for the lines to be written, at the end of a program only.
    settling: Mutex<()>,
    /// Told when no line waits.
    settled: Condvar,
}

impl Route {
    /// A way held, and what the thread that writes takes the lines from.
    fn held() -> (Self, Receiver<Message>) {
        let (lines, taken) = sync_channel(LINES_WAITING + 1);
        let route = Self {
            lines,
            waiting: AtomicUsize::new(0),
            lost: AtomicU64::new(0),
            state: AtomicU8::new(HELD),
            settling: Mutex::new(()),
            settled: Condvar::new(),
        };
        (route, taken)
    }

    /// Says `line`: handed to the thread that writes, or written on `out` when none does.
    fn say(&self, line: fmt::Arguments<'_>, out: &mut dyn Write) {
        match self.state.load(Ordering::Acquire) {
            HELD => self.hand(line),
            DIRECT => write_line(out, line),
            _ => {}
        }
    }

    /// Hands `line` over without waiting; every place taken, it is lost, counted, and never made
    /// into a text.
    fn hand(&self, line: fmt::Arguments<'_>) {
        // The count goes down once a line is written: a place counted free is free.
        if self.waiting.fetch_add(1, Ordering::AcqRel) < LINES_WAITING
            && self.lines.try_send(Message::Line(whole(line))).is_ok()
        {
            return;
        }
        self.waiting.fetch_sub(1, Ordering::AcqRel);
        self.lost.fetch_add(1, Ordering::Relaxed);
    }

    /// Writes the lines of `taken` on `out` until the end is asked.
    fn write(&self, taken: &Receiver<Message>, out: &mut dyn Write) {
        while let Ok(Message::Line(line)) = taken.recv() {
            write_whole(out, &line);
            // Told once no other line waits: the count of a whole burst in one line, written before
            // this one stops counting.
            if self.waiting.load(Ordering::Acquire) == 1 {
                self.tell_lost(out);
            }
            if self.waiting.fetch_sub(1, Ordering::AcqRel) == 1 {
                self.tell_settled();
            }
        }
    }

    /// Tells how many lines were lost since it was last told, if some were.
    fn tell_lost(&self, out: &mut dyn Write) {
        let lost = self.lost.swap(0, Ordering::Relaxed);
        if lost > 0 {
            write_line(
                out,
                format_args!("{lost} messages lost: the stream of errors was behind"),
            );
        }
    }

    /// The thread that writes ended, or never began: the lines are written as they are said from
    /// now on, those that still wait first.
    fn ended(&self, taken: &Receiver<Message>, out: &mut dyn Write) {
        // Given up on already: the lines stay lost.
        let _given_up =
            self.state
                .compare_exchange(HELD, DIRECT, Ordering::AcqRel, Ordering::Acquire);
        for message in taken.try_iter() {
            if let Message::Line(line) = message {
                write_whole(out, &line);
            }
        }
        self.tell_lost(out);
        self.tell_settled();
    }

    /// Waits until no line handed over is still to write, `most` at the longest.
    fn settle(&self, most: Duration) {
        let _settled = self
            .settled
            .wait_timeout_while_locked(self.settling.locked(), most, |()| {
                self.state.load(Ordering::Acquire) == HELD
                    && self.waiting.load(Ordering::Acquire) > 0
            });
    }

    /// Tells who waits in [`Self::settle`] that no line is still to write. The lock is taken so
    /// that one about to wait does not miss it.
    fn tell_settled(&self) {
        drop(self.settling.locked());
        self.settled.notify_all();
    }

    /// Asks the end, then waits for `ended`, `most` at the longest.
    fn close(&self, ended: &Receiver<()>, most: Duration) {
        let _asked = self.lines.try_send(Message::End);
        if ended.recv_timeout(most) == Err(RecvTimeoutError::Timeout) {
            let _ended_meanwhile =
                self.state
                    .compare_exchange(HELD, STUCK, Ordering::AcqRel, Ordering::Acquire);
        }
    }
}

/// The stream of errors held by the program: its lines go to an [`ErrorsWriter`] until it is
/// closed.
pub struct HeldErrors {
    route: &'static Route,
    ended: Receiver<()>,
}

impl HeldErrors {
    /// Has every line said so far written, waiting `most` at the longest, and a second even when
    /// `most` is less, off the images; a line said later is written at once. A stream that takes
    /// nothing in that time is given up: its lines, those said later too, are lost, and the program
    /// ends all the same.
    pub fn close(self, most: Duration) {
        self.route.close(&self.ended, most.max(LAST_LINES_WAIT));
    }
}

/// What writes the lines of a stream of errors held. Dropped before it ran (its thread not made),
/// it writes those that wait, and the later ones are written as they are said.
pub struct ErrorsWriter {
    route: &'static Route,
    taken: Receiver<Message>,
    /// Let go last: what [`HeldErrors::close`] waits for.
    _ends: SyncSender<()>,
}

impl ErrorsWriter {
    /// Writes each line as it comes until the stream is closed: the whole work of a thread the
    /// program makes for it.
    pub fn run(self) {
        self.route.write(&self.taken, &mut std::io::stderr());
    }
}

impl Drop for ErrorsWriter {
    fn drop(&mut self) {
        self.route.ended(&self.taken, &mut std::io::stderr());
    }
}

/// Holds the stream of errors of the program: from now on a line said waits for nothing. Give
/// [`ErrorsWriter::run`] a thread at once. The message of a panic, which the hook of the program
/// writes, comes after the lines said before it ([`settle_errors`]). `None` when it was held
/// before: once in a program.
pub fn hold_errors() -> Option<(HeldErrors, ErrorsWriter)> {
    let (route, taken) = Route::held();
    ERRORS.set(route).ok()?;
    let route = ERRORS.get()?;
    let before = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |panic| {
        settle_errors(LAST_LINES_WAIT);
        before(panic);
    }));
    let (ends, ended) = sync_channel(0);
    let writer = ErrorsWriter {
        route,
        taken,
        _ends: ends,
    };
    Some((HeldErrors { route, ended }, writer))
}

#[cfg(test)]
mod tests {
    use std::io::{self, Write};
    use std::process::{Command, Stdio};
    use std::sync::atomic::Ordering;
    use std::sync::mpsc::{Receiver, Sender, channel, sync_channel};
    use std::time::Duration;

    use super::{LINES_WAITING, Message, Route, hold_errors, settle_errors};
    use crate::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT};

    /// A stream that takes nothing until its gate opens, and says when it is asked to write.
    struct Gated {
        asked: Sender<()>,
        gate: Receiver<()>,
        written: Vec<u8>,
    }

    impl Write for Gated {
        fn write(&mut self, bytes: &[u8]) -> io::Result<usize> {
            let _ = self.asked.send(());
            // Open for good once its other side is let go.
            let _ = self.gate.recv();
            self.written.extend_from_slice(bytes);
            Ok(bytes.len())
        }

        fn flush(&mut self) -> io::Result<()> {
            Ok(())
        }
    }

    /// A stream that takes nothing holds nobody: the lines past the places are lost, never made
    /// into a text, and told once those that waited are written, in their order. Faults seen
    /// failing: the count of the lines not bounded; the lines lost not told.
    #[test]
    fn a_stream_that_takes_nothing_loses_the_lines_past_the_places() {
        let (way, taken) = Route::held();
        let route = &way;
        let (asked, asks) = channel();
        let (open, gate) = channel::<()>();
        let mut stream = Gated {
            asked,
            gate,
            written: Vec::new(),
        };
        let (lost, written) = std::thread::scope(|threads| {
            let writer = threads.spawn(move || {
                route.write(&taken, &mut stream);
                stream.written
            });
            route.hand(format_args!("line 0"));
            let _writes = asks.recv_timeout(TEST_WAIT_LIMIT);
            // The line under way holds its place until it is written.
            for line in 1..LINES_WAITING + 3 {
                route.hand(format_args!("line {line}"));
            }
            let lost = route.lost.load(Ordering::Relaxed);
            drop(open);
            // Waits for a place, so that a fault never leaves the writer without its end.
            let _ = route.lines.send(Message::End);
            (lost, writer.join().unwrap_or_default())
        });
        assert_eq!(lost, 3);
        let written = String::from_utf8_lossy(&written);
        let mut lines = written.lines();
        for line in 0..LINES_WAITING {
            assert_eq!(lines.next(), Some(format!("line {line}").as_str()));
        }
        assert_eq!(
            lines.next(),
            Some("3 messages lost: the stream of errors was behind")
        );
        assert_eq!(lines.next(), None);
    }

    /// Past the end of the thread that writes, what waited is written, and a line is written as it
    /// is said. Fault seen failing: the state left held.
    #[test]
    fn a_line_said_after_the_end_is_written_at_once() {
        let (route, taken) = Route::held();
        let mut out = Vec::new();
        route.say(format_args!("before"), &mut out);
        assert!(out.is_empty(), "handed over");
        route.ended(&taken, &mut out);
        route.say(format_args!("after"), &mut out);
        assert_eq!(out, b"before\nafter\n");
    }

    /// A thread that does not end within the wait of the close is given up: a line said later is
    /// lost, never written nor kept, even once that thread ends. Fault seen failing: the state left
    /// held, or put back to direct by the end of the thread.
    #[test]
    fn a_stream_given_up_at_the_close_loses_the_later_lines() {
        let (route, taken) = Route::held();
        let (_never_ends, ended) = sync_channel(0);
        let mut out = Vec::new();
        route.close(&ended, Duration::ZERO);
        route.say(format_args!("after the close"), &mut out);
        route.ended(&taken, &mut out);
        route.say(format_args!("after the end"), &mut out);
        assert!(out.is_empty(), "{}", String::from_utf8_lossy(&out));
    }

    /// The lines handed over are waited for while they are written, and no longer than the time
    /// given. Faults seen failing: no wait; a wait without its limit, the test never ends.
    #[test]
    fn the_lines_that_wait_are_waited_for_and_no_longer_than_the_limit() {
        let (way, taken) = Route::held();
        let route = &way;
        route.hand(format_args!("last"));
        route.settle(Duration::ZERO);
        assert_eq!(route.waiting.load(Ordering::Relaxed), 1, "given up");
        let left = std::thread::scope(|threads| {
            threads.spawn(move || {
                std::thread::sleep(TEST_PAUSE);
                route.write(&taken, &mut io::sink());
            });
            route.settle(TEST_WAIT_LIMIT);
            let left = route.waiting.load(Ordering::Relaxed);
            let _ = route.lines.send(Message::End);
            left
        });
        assert_eq!(left, 0);
    }

    /// Fixed (test): what tells this program it is the child of a test, and how it says its lines.
    const CHILD: &str = "T3DD_TEST_SAID";
    /// Fixed (test): the lines a child says: more than the places.
    const CHILD_LINES: usize = 1_000;
    /// Fixed (test): the width of each, so that the lines that wait alone are more bytes than the
    /// pipe of any system holds.
    const CHILD_LINE_WIDTH: usize = 1_024;
    /// Fixed (test): what a child writes on its standard output once it said them all.
    const CHILD_DONE: &str = "all said";
    /// Fixed (test): the lines a child says just before its end: fewer than the places.
    const LAST_LINES: usize = 20;

    /// This program to run again as the child `how`.
    fn child(how: &str) -> io::Result<Command> {
        let mut child = Command::new(std::env::current_exe()?);
        child
            .args([
                "said::tests::a_child_says_its_lines",
                "--exact",
                "--nocapture",
            ])
            .env(CHILD, how)
            .stdin(Stdio::null());
        Ok(child)
    }

    /// A child that says its lines, `held` or not, on `stderr`; what it wrote on its standard
    /// output.
    fn child_says(held: &str, stderr: io::PipeWriter) -> io::Result<String> {
        let output = child(held)?.stderr(stderr).output()?;
        Ok(String::from_utf8_lossy(&output.stdout).into_owned())
    }

    /// What the children of the tests below run; nothing in the run of the tests.
    #[test]
    fn a_child_says_its_lines() {
        let Some(held) = std::env::var_os(CHILD) else {
            return;
        };
        if held != "held" && held != "direct" {
            return ends_after_its_lines(&held);
        }
        let errors = (held == "held")
            .then(hold_errors)
            .flatten()
            .map(|(errors, writer)| {
                let _ = std::thread::spawn(move || writer.run());
                errors
            });
        for line in 0..CHILD_LINES {
            crate::say_error!("line {line:0width$}", width = CHILD_LINE_WIDTH);
        }
        if let Some(errors) = errors {
            errors.close(Duration::ZERO);
            crate::say_error!("after a stream given up");
        }
        crate::say!("{CHILD_DONE}");
    }

    /// The end `how` of a child that holds the stream, its last lines said just before.
    fn ends_after_its_lines(how: &std::ffi::OsStr) {
        let Some((errors, writer)) = hold_errors() else {
            panic!("held once");
        };
        let _ = std::thread::spawn(move || writer.run());
        for line in 0..LAST_LINES {
            crate::say_error!("line {line}");
        }
        match how.to_str() {
            Some("closed") => errors.close(Duration::ZERO),
            Some("settled") => settle_errors(TEST_WAIT_LIMIT),
            Some("panics") => panic!("{CHILD_PANIC}"),
            _ => panic!("no such child"),
        }
        std::process::exit(0);
    }

    /// Fixed (test): what a child that panics says.
    const CHILD_PANIC: &str = "the end of the child";

    /// The lines said just before an end are written, whatever the end: a close with no time left,
    /// an exit by force, a panic, whose message comes after them. Faults seen failing: the close
    /// given no time of its own; no wait before the exit; no wait before the message of a panic.
    #[test]
    fn the_last_lines_of_a_program_are_written() {
        for how in ["closed", "settled", "panics"] {
            let output = child(how).and_then(|mut child| child.stderr(Stdio::piped()).output());
            let said = output.map(|output| String::from_utf8_lossy(&output.stderr).into_owned());
            let said = said.unwrap_or_default();
            let last = said.find(&format!("line {}\n", LAST_LINES - 1));
            assert!(last.is_some(), "{how}: {said}");
            if how == "panics" {
                assert!(said.find(CHILD_PANIC) > last, "{said}");
            }
        }
    }

    /// A stream whose reader left loses the lines and the program goes on, whether it holds the
    /// stream or not. Fault seen failing: `eprintln!`, whose panic ends the child.
    #[test]
    fn a_stream_whose_reader_left_does_not_stop_the_program() {
        for held in ["held", "direct"] {
            let said = io::pipe().and_then(|(reader, writer)| {
                drop(reader);
                child_says(held, writer)
            });
            assert!(said.is_ok_and(|said| said.contains(CHILD_DONE)), "{held}");
        }
    }

    /// A stream full, whose reader reads nothing, holds neither the lines nor the end of a program
    /// that holds it. Faults seen failing: the lines written as they are said; the close without a
    /// limit: the child never ends.
    #[test]
    fn a_stream_full_does_not_hold_the_program() {
        let said = io::pipe().and_then(|(reader, writer)| {
            let said = child_says("held", writer);
            // Open until the child ended, and never read.
            drop(reader);
            said
        });
        assert!(said.is_ok_and(|said| said.contains(CHILD_DONE)));
    }
}
