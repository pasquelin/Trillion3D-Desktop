//! The journal of the events (`--events-log <path>`): one line a fact, the milliseconds since the
//! opening first: each event a window of the editor gets from the system, each row of the bar of
//! menus the system gives back, each turn of the loop and what woke it, each command called and
//! its answer, each image drawn (why, how long, what it sent to the GPU), each window over the
//! content opened or closed, and at the end the times the screen showed the images (the journal of
//! the images). It says what a person did and what the editor did of it, when that cannot be seen.
//!
//! The lines are written into a ring of rooms reserved at its opening (`editor.measure.journal_lines`
//! rooms of `LINE_BYTES` bytes each): a room is taken, the line written into it, and handed to a
//! thread of its own, which writes and flushes it, then gives the room back. Neither the thread of the window
//! nor the thread of the journal allocates for a line, and the thread of the window never waits for
//! the disk: when every room is out (the disk slower than the facts), a line is counted lost, and
//! the next one written says how many were. A line longer than a room is cut. The moves of the
//! pointer are told in runs: the first and the last of a run, and their count. Without the option,
//! it is off: each call returns at once, with no line written and nothing allocated.

use std::fmt::{self, Write as _};
use std::fs::File;
use std::io::Write as _;
use std::path::Path;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, TrySendError, sync_channel};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use t3dd_base::StackText;

use crate::settings::MeasureSettings;

/// The most lines the ring of the journal may hold (`editor.measure.journal_lines`): the places of
/// its ways, reserved when it opens; its rooms, far larger, are as many as the setting says.
const LINES_MOST: usize = *MeasureSettings::JOURNAL_LINES_RANGE.end() as usize;

/// The rooms of the ring until the settings are read, the journal opened before them.
const LINES_FIRST: usize = MeasureSettings::JOURNAL_LINES_DEFAULT as usize;

/// Fixed (structure): the bytes of a room: the longest fact the editor writes (an image, its cause,
/// its time and what it sent; a command and its answer) with room to spare; a longer one is cut.
const LINE_BYTES: usize = 512;

/// The rows of the bar of menus given back and not yet written, at most, beside the lines: as many
/// as the lines by default; past them, one is lost (a person clicks far slower).
const ROWS_WAITING: usize = LINES_FIRST;

/// Fixed (structure): the bytes of the name of a row of the bar of menus, kept: their names are a
/// few numbers apart by points.
const ROW_BYTES: usize = 32;

/// A room of the ring: one line.
type Room = Box<StackText<LINE_BYTES>>;

/// What goes to the thread of the journal.
#[derive(Debug)]
enum Message {
    /// A line written in its room, given back once written.
    Line(Room),
    /// The system gave back a row of its bar of menus, at that many milliseconds since the
    /// opening: written by the thread of the journal, from the callback of the bar.
    Row(f64, StackText<ROW_BYTES>),
    /// The journal ends.
    End,
}

/// A run of moves of the pointer over one window, not yet written.
#[derive(Debug, Clone, Copy)]
struct Moves {
    window: &'static str,
    first: (f64, f64),
    last: (f64, f64),
    count: u32,
}

/// The journal open: where its lines go, the rooms free, and the clock they read.
#[derive(Debug)]
struct Open {
    started: Instant,
    out: SyncSender<Message>,
    free: Receiver<Room>,
    /// Its thread, and what is disconnected once that thread ends.
    writer: Option<(JoinHandle<()>, Receiver<()>)>,
    moves: Option<Moves>,
    /// The lines lost since the last one written, every room out.
    lost: u64,
    /// The rooms at hand: those the settings added ([`EventsLog::follow`]), and one a line could
    /// not be handed in, kept for the next line. Its places are reserved with it.
    spare: Vec<Room>,
    /// The rooms of the ring.
    rooms: usize,
    /// How long the closing rests between two tries to hand a line over, the way full: the
    /// standard channel sends with no limit, or not at all (`editor.measure.journal_rest_ms`).
    rest: Duration,
    /// The rows of the bar of menus lost since the last line written, their way full; counted by
    /// the callback of the bar ([`MenuTap`]).
    rows_lost: Arc<AtomicU64>,
}

/// The journal of the events, open or off.
#[derive(Debug, Default)]
pub(crate) struct EventsLog {
    open: Option<Open>,
}

/// What the bar of menus of the system writes into the journal from its own callback: the clock
/// and where the lines go, or nothing when the journal is off.
#[derive(Debug, Clone, Default)]
pub(crate) struct MenuTap {
    open: Option<(Instant, SyncSender<Message>, Arc<AtomicU64>)>,
}

/// The milliseconds since `started`.
fn since(started: Instant) -> f64 {
    started.elapsed().as_secs_f64() * crate::readout::MILLI
}

impl MenuTap {
    /// Writes that the system gave back the row `id` of its bar of menus. No allocation: the name
    /// of the row goes on the stack, cut past its room.
    pub(crate) fn row_given(&self, id: &str) {
        if let Some((started, out, lost)) = &self.open
            && out
                .try_send(Message::Row(since(*started), StackText::of(&id)))
                .is_err()
        {
            // Said by the next line the journal writes.
            lost.fetch_add(1, Ordering::Relaxed);
        }
    }
}

/// The rest between two tries of the closing, as `settings` say.
fn rest_of(settings: &MeasureSettings) -> Duration {
    Duration::from_millis(settings.journal_rest_ms.into())
}

impl EventsLog {
    /// Off: nothing is written.
    pub(crate) fn off() -> Self {
        Self::default()
    }

    /// Opens the journal at `path`, emptied, its clock started at `started`, its ring of rooms
    /// reserved; off without a path.
    pub(crate) fn open(path: Option<&Path>, started: Instant) -> Result<Self, String> {
        let Some(path) = path else {
            return Ok(Self::off());
        };
        let mut file = File::create(path)
            .map_err(|error| format!("the journal of the events {}: {error}", path.display()))?;
        // Room for every line and for the rows of the menus, the end besides: a line handed over
        // never waits for a place.
        let (out, lines) = sync_channel::<Message>(LINES_MOST + ROWS_WAITING + 1);
        let (given_back, free) = sync_channel::<Room>(LINES_MOST);
        for _ in 0..LINES_FIRST {
            let _ = given_back.try_send(Box::new(StackText::new()));
        }
        let (ends, ended) = sync_channel::<()>(0);
        let writer = std::thread::Builder::new()
            .name("events-log".to_owned())
            .spawn(move || {
                let _ends = ends;
                write_lines(&lines, &given_back, &mut file);
            })
            .map_err(|error| format!("the thread of the journal of the events: {error}"))?;
        Ok(Self {
            open: Some(Open {
                started,
                out,
                free,
                writer: Some((writer, ended)),
                moves: None,
                lost: 0,
                spare: Vec::with_capacity(1),
                rooms: LINES_FIRST,
                rest: rest_of(&MeasureSettings::default()),
                rows_lost: Arc::new(AtomicU64::new(0)),
            }),
        })
    }

    /// Holds as many lines waiting as `settings` say, and rests at the closing as they say. More:
    /// rooms are made; fewer: rooms at hand are let go, as many as are free. Off the images: it
    /// allocates.
    pub(crate) fn follow(&mut self, settings: &MeasureSettings) {
        let Some(open) = self.open.as_mut() else {
            return;
        };
        open.rest = rest_of(settings);
        let wanted = (settings.journal_lines as usize).min(LINES_MOST);
        while open.rooms < wanted {
            open.spare.push(Box::new(StackText::new()));
            open.rooms += 1;
        }
        while open.rooms > wanted
            && open
                .spare
                .pop()
                .or_else(|| open.free.try_recv().ok())
                .is_some()
        {
            open.rooms -= 1;
        }
        // The place of a room a line cannot be handed in, so that it is kept without allocation.
        open.spare.reserve(1);
    }

    /// Whether the journal is open.
    pub(crate) fn on(&self) -> bool {
        self.open.is_some()
    }

    /// What the bar of menus writes from its callback.
    pub(crate) fn tap(&self) -> MenuTap {
        MenuTap {
            open: self
                .open
                .as_ref()
                .map(|open| (open.started, open.out.clone(), Arc::clone(&open.rows_lost))),
        }
    }

    /// Writes `fact`, after the run of moves it ends, if one.
    pub(crate) fn fact(&mut self, fact: fmt::Arguments<'_>) {
        self.fact_with(fact, RoomWait::Never);
    }

    /// Writes `fact` at the closing, waiting for a room if every one is out, until `until` at the
    /// latest: for the journal of the images, written whole at the end, never during an image.
    pub(crate) fn fact_at_closing(&mut self, until: Instant, fact: fmt::Arguments<'_>) {
        self.fact_with(fact, RoomWait::Until(until));
    }

    /// Writes `fact`, after the run of moves it ends, if one, waiting for a room as `wait` says.
    #[inline]
    fn fact_with(&mut self, fact: fmt::Arguments<'_>, wait: RoomWait) {
        let Some(open) = self.open.as_mut() else {
            return;
        };
        end_moves(open, wait);
        send(open, fact, wait);
    }

    /// The pointer moved to `at` over `window`: it joins the run of moves over that window, or
    /// ends the one over another and begins its own.
    pub(crate) fn moved(&mut self, window: &'static str, at: (f64, f64)) {
        let Some(open) = self.open.as_mut() else {
            return;
        };
        match open.moves.as_mut() {
            Some(moves) if moves.window == window => {
                moves.last = at;
                moves.count += 1;
            }
            _ => {
                end_moves(open, RoomWait::Never);
                open.moves = Some(Moves {
                    window,
                    first: at,
                    last: at,
                    count: 1,
                });
            }
        }
    }

    /// Ends the journal: the run of moves not yet written, then the end; waits for its thread to
    /// have written every line (at the closing, never during an image), until `until` at the latest:
    /// a disk that answers no more does not hold the close, its thread left to the end of the
    /// program, and said.
    pub(crate) fn close(&mut self, until: Instant) {
        let Some(mut open) = self.open.take() else {
            return;
        };
        let wait = RoomWait::Until(until);
        end_moves(&mut open, wait);
        send(&mut open, format_args!("journal closed"), wait);
        // At the closing, the end waits for a place if it must: every line is written before it.
        let _ = hand((&open.out, open.rest), Message::End, wait);
        if let Some((writer, ended)) = open.writer.take() {
            let left = until.saturating_duration_since(Instant::now());
            if ended.recv_timeout(left) == Err(RecvTimeoutError::Disconnected) {
                let _ = writer.join();
            } else {
                t3dd_base::say_error!(
                    "t3dd-editor: the journal of the events is not whole: its disk did not answer in time"
                );
            }
        }
    }
}

/// Whether a line waits for a free room when every one is out.
#[derive(Debug, Clone, Copy)]
enum RoomWait {
    /// It does not: the line is counted lost. While the editor runs.
    Never,
    /// It does, until then at the latest: at the closing only.
    Until(Instant),
}

/// Writes the run of moves not yet written, if one, waiting for a room as `wait` says.
#[inline]
fn end_moves(open: &mut Open, wait: RoomWait) {
    if let Some(moves) = open.moves.take() {
        send(open, format_args!("{}", RunOf(moves)), wait);
    }
}

/// Writes `fact` into a free room of the ring of `open`, the milliseconds since the opening first,
/// and hands it to the thread of the journal. Every room out, the line is counted lost, and the
/// next line written says how many were; waiting `Until` a time, it waits for a room instead, and
/// the line is lost with the thread of the journal gone (its disk failed). While the editor runs,
/// the hand-over to the thread never waits ([`write_into`]): a line it cannot take is kept spare;
/// at the closing, it waits for a place, so that the last lines are written.
///
/// Cost: one receive, the line written into its room, one send. No allocation; no wait unless
/// `Until`.
#[inline]
fn send(open: &mut Open, fact: fmt::Arguments<'_>, wait: RoomWait) {
    let room = open.spare.pop().or_else(|| match wait {
        RoomWait::Never => open.free.try_recv().ok(),
        RoomWait::Until(until) => {
            let left = until.saturating_duration_since(Instant::now());
            open.free.recv_timeout(left).ok()
        }
    });
    match room {
        Some(room) => write_into(open, room, fact, wait),
        None => open.lost += 1,
    }
}

/// Writes `fact` into `room`, after the count of the lines lost if some were, and hands it to the
/// thread of the journal; the way of the lines full, it waits for a place as `wait` says (at the
/// closing only).
///
/// Cost: the line written into its room, one send. No allocation; no wait unless `Until`.
fn write_into(open: &mut Open, mut room: Room, fact: fmt::Arguments<'_>, wait: RoomWait) {
    *room = StackText::new();
    let ms = since(open.started);
    if open.lost > 0 {
        // Cut past its room, the line keeps its start: an error only says so.
        let _ = writeln!(
            room,
            "{ms:>10.1} journal: {} lines lost, the disk behind",
            open.lost
        );
    }
    let rows = open.rows_lost.swap(0, Ordering::Relaxed);
    if rows > 0 {
        let _ = writeln!(
            room,
            "{ms:>10.1} journal: {rows} rows of the menu lost, their way full"
        );
    }
    // A fact longer than the room is cut, its end of line kept: room is left for it.
    let left = (LINE_BYTES - 1).saturating_sub(room.as_str().len());
    let _ = write!(Within(&mut room, left), "{ms:>10.1} {fact}");
    let _ = room.write_str("\n");
    if let Err(Message::Line(room)) = hand((&open.out, open.rest), Message::Line(room), wait) {
        // The way of the lines full, or its thread ended (its disk failed): the line is lost, its
        // room kept, and what it said was lost is counted again for the next line.
        open.spare.push(room);
        open.lost += 1;
        open.rows_lost.fetch_add(rows, Ordering::Relaxed);
    } else {
        // Handed over: what it says was lost is told.
        open.lost = 0;
    }
}

/// Hands `message` to the thread of the journal by `out`; the way full, waits for a place as `wait`
/// says, resting `rest` between two tries. Given back when it could not be handed over.
fn hand(
    (out, rest): (&SyncSender<Message>, Duration),
    mut message: Message,
    wait: RoomWait,
) -> Result<(), Message> {
    loop {
        message = match (out.try_send(message), wait) {
            (Ok(()), _) => return Ok(()),
            (Err(TrySendError::Full(message)), RoomWait::Until(until))
                if Instant::now() < until =>
            {
                message
            }
            (Err(TrySendError::Full(message) | TrySendError::Disconnected(message)), _) => {
                return Err(message);
            }
        };
        std::thread::sleep(rest);
    }
}

/// The thread of the journal: writes and flushes each line it is handed, then gives its room back;
/// ends at the end, or when its file fails.
fn write_lines(lines: &Receiver<Message>, given_back: &SyncSender<Room>, file: &mut File) {
    while let Ok(message) = lines.recv() {
        let written = match message {
            Message::Line(room) => {
                let written = file.write_all(room.as_str().as_bytes());
                let _ = given_back.try_send(room);
                written
            }
            Message::Row(ms, id) => {
                let mut line = StackText::<LINE_BYTES>::new();
                let _ = writeln!(
                    line,
                    "{ms:>10.1} system menu: row {} given by the system",
                    id.as_str()
                );
                file.write_all(line.as_str().as_bytes())
            }
            Message::End => break,
        };
        if written.is_err() {
            break;
        }
        let _ = file.flush();
    }
}

/// A room written within `.1` bytes more: past them, the text is cut between two characters.
struct Within<'a>(&'a mut StackText<LINE_BYTES>, usize);

impl fmt::Write for Within<'_> {
    fn write_str(&mut self, text: &str) -> fmt::Result {
        let fits = if text.len() <= self.1 {
            text.len()
        } else {
            (0..=self.1)
                .rev()
                .find(|&at| text.is_char_boundary(at))
                .unwrap_or(0)
        };
        self.1 -= fits;
        self.0.write_str(text.get(..fits).unwrap_or_default())?;
        if fits == text.len() {
            Ok(())
        } else {
            Err(fmt::Error)
        }
    }
}

/// A run of moves, written.
struct RunOf(Moves);

impl fmt::Display for RunOf {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let moves = self.0;
        write!(
            f,
            "{}: pointer moved {} times, from ({:.0}, {:.0}) to ({:.0}, {:.0})",
            moves.window, moves.count, moves.first.0, moves.first.1, moves.last.0, moves.last.1
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A time the disk of a test always has enough of.
    fn later() -> Instant {
        Instant::now() + t3dd_base::test_support::TEST_WAIT_LIMIT
    }

    /// A disk that answers no more holds the close no longer than its limit. The fault: the close
    /// joined the thread of the journal, for ever. The disk is a pipe of the system opened and
    /// never read, its room full (`mkfifo`, a tool of Unix alone).
    #[cfg(unix)]
    #[test]
    fn a_silent_disk_does_not_hold_the_close_of_the_journal() -> Result<(), String> {
        let folder = t3dd_base::test_support::TestFolder::new("events-silent");
        let pipe = folder.path().join("events.txt");
        let made = std::process::Command::new("mkfifo").arg(&pipe).status();
        assert!(made.is_ok_and(|made| made.success()), "the pipe is made");
        let read = pipe.clone();
        let reader = std::thread::spawn(move || File::open(read));
        let mut log = EventsLog::open(Some(&pipe), Instant::now())?;
        let Ok(Ok(unread)) = reader.join() else {
            panic!("the pipe is opened");
        };
        // Every room of the ring, far more than a pipe holds.
        let long = "x".repeat(LINE_BYTES);
        for _ in 0..LINES_FIRST {
            log.fact(format_args!("{}", long.as_str()));
        }
        let (closed, close) = sync_channel(1);
        std::thread::spawn(move || {
            log.close(Instant::now() + std::time::Duration::from_millis(50));
            let _ = closed.send(());
        });
        let done = close.recv_timeout(t3dd_base::test_support::TEST_WAIT_LIMIT);
        // Let go, the pipe refuses the line held: the thread ends, whatever came.
        drop(unread);
        assert!(done.is_ok(), "the close waited for the disk");
        Ok(())
    }

    #[test]
    fn off_it_writes_nothing_and_allocates_nothing() {
        let mut log = EventsLog::off();
        let tap = log.tap();
        let opened = Instant::now();
        let counted = allocation_counter::measure(|| {
            for step in 0..100 {
                log.moved("main", (f64::from(step), 2.0));
                log.fact(format_args!("main: button {step} pressed"));
                tap.row_given("0.4");
            }
            log.close(opened);
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
        assert!(!log.on());
    }

    #[test]
    fn each_fact_is_a_line_and_the_moves_are_told_in_runs() -> Result<(), String> {
        let folder = t3dd_base::test_support::TestFolder::new("events-log");
        let path = folder.path().join("events.txt");
        let mut log = EventsLog::open(Some(&path), Instant::now())?;
        assert!(log.on());
        let tap = log.tap();
        log.moved("main", (1.0, 2.0));
        log.moved("main", (3.0, 4.0));
        log.moved("main", (5.0, 6.0));
        log.moved("menu", (7.0, 8.0));
        log.fact(format_args!("menu: button Left pressed"));
        tap.row_given("0.4");
        log.close(later());
        let written = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
        // Each line: the milliseconds since the opening, then the fact.
        let split: Vec<(&str, &str)> = written
            .lines()
            .filter_map(|line| line.trim_start().split_once(' '))
            .collect();
        assert_eq!(split.len(), written.lines().count());
        for (ms, _) in &split {
            assert!(ms.parse::<f64>().is_ok(), "{ms}");
        }
        let facts: Vec<&str> = split.iter().map(|(_, fact)| *fact).collect();
        assert_eq!(
            facts,
            [
                "main: pointer moved 3 times, from (1, 2) to (5, 6)",
                "menu: pointer moved 1 times, from (7, 8) to (7, 8)",
                "menu: button Left pressed",
                "system menu: row 0.4 given by the system",
                "journal closed",
            ]
        );
        Ok(())
    }
    /// The fault: each line was a text allocated, sent through a channel that allocates. A fact
    /// written into the ring, once its rooms are reserved, allocates nothing, a long one cut.
    #[test]
    fn a_fact_written_into_the_ring_allocates_nothing() -> Result<(), String> {
        let folder = t3dd_base::test_support::TestFolder::new("events-ring");
        let path = folder.path().join("events.txt");
        let mut log = EventsLog::open(Some(&path), Instant::now())?;
        let tap = log.tap();
        let long = "x".repeat(2 * LINE_BYTES);
        let counted = allocation_counter::measure(|| {
            for step in 0..100 {
                log.moved("main", (f64::from(step), 2.0));
                log.fact(format_args!(
                    "main: image by asked, {step} ms, {}",
                    long.as_str()
                ));
                tap.row_given("0.4");
            }
        });
        log.close(later());
        let written = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
        assert_eq!(counted.count_total, 0, "{counted:?}");
        // Each line cut to its room, its end of line kept.
        assert!(
            written.lines().all(|line| line.len() < LINE_BYTES),
            "{written}"
        );
        assert_eq!(
            written
                .lines()
                .filter(|line| line.contains("main: image"))
                .count(),
            100
        );
        Ok(())
    }

    /// The ring holds as many lines waiting as the settings say, more then fewer, and rests at the
    /// closing as they say. Fault to see failing: the ring of the opening, whatever they say.
    #[test]
    fn the_ring_holds_as_many_lines_as_the_settings_say() -> Result<(), String> {
        let folder = t3dd_base::test_support::TestFolder::new("events-follow");
        let path = folder.path().join("events.txt");
        let mut log = EventsLog::open(Some(&path), Instant::now())?;
        for lines in [2 * LINES_FIRST, 64] {
            log.follow(&MeasureSettings {
                journal_lines: t3dd_base::saturated_u32(lines),
                journal_rest_ms: 7,
                ..MeasureSettings::default()
            });
            let Some(open) = log.open.as_mut() else {
                panic!("the journal is open");
            };
            assert_eq!(open.rest, Duration::from_millis(7));
            let free: Vec<Room> = open.free.try_iter().collect();
            assert_eq!(open.spare.len() + free.len(), lines);
            open.spare.extend(free);
        }
        log.fact(format_args!("a fact"));
        log.close(later());
        let written = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
        assert!(written.contains("a fact"), "{written}");
        Ok(())
    }

    /// Every room out, a line is lost, never waited for; the next one written says how many were.
    #[test]
    fn lines_lost_with_every_room_out_are_said_by_the_next() {
        let (out, lines) = sync_channel::<Message>(4);
        let (given_back, free) = sync_channel::<Room>(1);
        let mut open = Open {
            started: Instant::now(),
            out,
            free,
            writer: None,
            moves: None,
            lost: 0,
            spare: Vec::new(),
            rooms: 1,
            rest: rest_of(&MeasureSettings::default()),
            rows_lost: Arc::new(AtomicU64::new(0)),
        };
        send(&mut open, format_args!("lost one"), RoomWait::Never);
        send(&mut open, format_args!("lost two"), RoomWait::Never);
        assert_eq!(open.lost, 2);
        assert!(given_back.try_send(Box::new(StackText::new())).is_ok());
        send(&mut open, format_args!("written"), RoomWait::Never);
        let Ok(Message::Line(room)) = lines.try_recv() else {
            panic!("a line was written");
        };
        let text = room.as_str();
        assert!(
            text.contains("journal: 2 lines lost") && text.contains("written"),
            "{text}"
        );
        assert_eq!(open.lost, 0);
    }

    /// The fault: at the closing, the way of the lines full (the rows of the menu, a slow disk),
    /// the last lines were kept spare and never handed over: the end of the journal was missing.
    /// At the closing, a line waits for a place on the way.
    #[test]
    fn a_line_at_the_closing_waits_for_a_place_on_the_way() {
        let (out, lines) = sync_channel::<Message>(1);
        let (given_back, free) = sync_channel::<Room>(1);
        let mut open = Open {
            started: Instant::now(),
            out,
            free,
            writer: None,
            moves: None,
            lost: 0,
            spare: Vec::new(),
            rooms: 1,
            rest: rest_of(&MeasureSettings::default()),
            rows_lost: Arc::new(AtomicU64::new(0)),
        };
        assert!(given_back.try_send(Box::new(StackText::new())).is_ok());
        // The way full: a row of the menu waits on it.
        assert!(
            open.out
                .try_send(Message::Row(0.0, StackText::of(&"0.1")))
                .is_ok()
        );
        // The thread of the journal takes the row a moment later, then the line.
        let reader = std::thread::spawn(move || {
            std::thread::sleep(t3dd_base::test_support::TEST_PAUSE * 10);
            let row = lines.recv();
            let line = lines.recv();
            (row.is_ok(), line)
        });
        send(
            &mut open,
            format_args!("journal closed"),
            RoomWait::Until(later()),
        );
        assert!(open.spare.is_empty() && open.lost == 0, "{open:?}");
        let Ok((true, Ok(Message::Line(room)))) = reader.join() else {
            panic!("the line at the closing was handed over");
        };
        assert!(
            room.as_str().contains("journal closed"),
            "{}",
            room.as_str()
        );
    }

    /// The fault: a line its thread could not take threw its room away, and the ring shrank. The
    /// room is kept for the next line; the rows of the menu lost are said by the next line.
    #[test]
    fn a_room_a_line_could_not_be_handed_in_is_kept_and_the_rows_lost_are_said() {
        let (out, lines) = sync_channel::<Message>(1);
        let (given_back, free) = sync_channel::<Room>(1);
        let mut open = Open {
            started: Instant::now(),
            out,
            free,
            writer: None,
            moves: None,
            lost: 0,
            spare: Vec::new(),
            rooms: 1,
            rest: rest_of(&MeasureSettings::default()),
            rows_lost: Arc::new(AtomicU64::new(0)),
        };
        let tap = MenuTap {
            open: Some((open.started, open.out.clone(), Arc::clone(&open.rows_lost))),
        };
        assert!(given_back.try_send(Box::new(StackText::new())).is_ok());
        // The way of the lines full: the line is lost, its room kept.
        tap.row_given("1.2");
        send(&mut open, format_args!("refused"), RoomWait::Never);
        assert!(open.spare.len() == 1 && open.lost == 1, "{open:?}");
        // The rows of the menu, their way full, counted.
        tap.row_given("1.3");
        assert_eq!(open.rows_lost.load(Ordering::Relaxed), 1);
        // A line refused again gives back what it said was lost: nothing is forgotten.
        send(&mut open, format_args!("refused again"), RoomWait::Never);
        assert_eq!(open.lost, 2, "the line before and this one");
        assert_eq!(
            open.rows_lost.load(Ordering::Relaxed),
            1,
            "the row said, given back"
        );
        // The way free again: the room kept writes the next line, which says what was lost.
        assert!(matches!(lines.try_recv(), Ok(Message::Row(..))));
        send(&mut open, format_args!("written"), RoomWait::Never);
        let Ok(Message::Line(room)) = lines.try_recv() else {
            panic!("a line was written");
        };
        let text = room.as_str();
        assert!(
            text.contains("journal: 2 lines lost")
                && text.contains("journal: 1 rows of the menu lost")
                && text.contains("written"),
            "{text}"
        );
    }
}
