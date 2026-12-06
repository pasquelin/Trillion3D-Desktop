//! The journal of the events (`--events-log <path>`): one line a fact, the milliseconds since the
//! opening first: each event a window of the editor gets from the system, each row of the bar of
//! menus the system gives back, each turn of the loop and what woke it, each command called and
//! its answer, each image drawn (why, how long), each window over the content opened or closed.
//! It says what a person did and what the editor did of it, when that cannot be seen.
//!
//! The lines go to a thread of their own, which writes and flushes each one: the thread of the
//! window never waits for the disk. The moves of the pointer are told in runs: the first and the
//! last of a run, and their count. Without the option, it is off: each call returns at once, with
//! no line written and nothing allocated.

use std::fmt::{self, Write as _};
use std::fs::File;
use std::io::Write as _;
use std::path::Path;
use std::sync::mpsc::{Sender, channel};
use std::thread::JoinHandle;
use std::time::Instant;

/// The end of the journal, sent to its thread: a fact is never an empty line.
const END: String = String::new();

/// A run of moves of the pointer over one window, not yet written.
#[derive(Debug, Clone, Copy)]
struct Moves {
    window: &'static str,
    first: (f64, f64),
    last: (f64, f64),
    count: u32,
}

/// The journal open: where its lines go, and the clock they read.
#[derive(Debug)]
struct Open {
    started: Instant,
    out: Sender<String>,
    writer: Option<JoinHandle<()>>,
    moves: Option<Moves>,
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
    open: Option<(Instant, Sender<String>)>,
}

/// One line: the milliseconds since `started`, then the fact.
fn line(started: Instant, fact: fmt::Arguments<'_>) -> String {
    let mut text = String::new();
    let _ = writeln!(
        text,
        "{:>10.1} {fact}",
        started.elapsed().as_secs_f64() * crate::readout::MILLI
    );
    text
}

impl MenuTap {
    /// Writes that the system gave back the row `id` of its bar of menus.
    pub(crate) fn row_given(&self, id: &str) {
        if let Some((started, out)) = &self.open {
            let _ = out.send(line(
                *started,
                format_args!("system menu: row {id} given by the system"),
            ));
        }
    }
}

impl EventsLog {
    /// Off: nothing is written.
    pub(crate) fn off() -> Self {
        Self::default()
    }

    /// Opens the journal at `path`, emptied, its clock started at `started`; off without a path.
    pub(crate) fn open(path: Option<&Path>, started: Instant) -> Result<Self, String> {
        let Some(path) = path else {
            return Ok(Self::off());
        };
        let mut file = File::create(path)
            .map_err(|error| format!("the journal of the events {}: {error}", path.display()))?;
        let (out, lines) = channel::<String>();
        let writer = std::thread::Builder::new()
            .name("events-log".to_owned())
            .spawn(move || {
                while let Ok(text) = lines.recv() {
                    if text.is_empty() || file.write_all(text.as_bytes()).is_err() {
                        break;
                    }
                    let _ = file.flush();
                }
            })
            .map_err(|error| format!("the thread of the journal of the events: {error}"))?;
        Ok(Self {
            open: Some(Open {
                started,
                out,
                writer: Some(writer),
                moves: None,
            }),
        })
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
                .map(|open| (open.started, open.out.clone())),
        }
    }

    /// Writes `fact`, after the run of moves it ends, if one.
    pub(crate) fn fact(&mut self, fact: fmt::Arguments<'_>) {
        let Some(open) = self.open.as_mut() else {
            return;
        };
        if let Some(moves) = open.moves.take() {
            send_run(open, moves);
        }
        let _ = open.out.send(line(open.started, fact));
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
                if let Some(moves) = open.moves.take() {
                    send_run(open, moves);
                }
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
    /// have written every line (at the closing, never during an image).
    pub(crate) fn close(&mut self) {
        let Some(mut open) = self.open.take() else {
            return;
        };
        if let Some(moves) = open.moves.take() {
            send_run(&open, moves);
        }
        let _ = open
            .out
            .send(line(open.started, format_args!("journal closed")));
        let _ = open.out.send(END);
        if let Some(writer) = open.writer.take() {
            let _ = writer.join();
        }
    }
}

/// Writes the run of moves `moves` into the journal `open`.
fn send_run(open: &Open, moves: Moves) {
    let _ = open
        .out
        .send(line(open.started, format_args!("{}", RunOf(moves))));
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

    #[test]
    fn off_it_writes_nothing_and_allocates_nothing() {
        let mut log = EventsLog::off();
        let tap = log.tap();
        let counted = allocation_counter::measure(|| {
            for step in 0..100 {
                log.moved("main", (f64::from(step), 2.0));
                log.fact(format_args!("main: button {step} pressed"));
                tap.row_given("0.4");
            }
            log.close();
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
        assert!(!log.on());
    }

    #[test]
    fn each_fact_is_a_line_and_the_moves_are_told_in_runs() -> Result<(), String> {
        let folder = std::env::temp_dir().join(format!("events-log-{}", std::process::id()));
        std::fs::create_dir_all(&folder).map_err(|error| error.to_string())?;
        let path = folder.join("events.txt");
        let mut log = EventsLog::open(Some(&path), Instant::now())?;
        assert!(log.on());
        let tap = log.tap();
        log.moved("main", (1.0, 2.0));
        log.moved("main", (3.0, 4.0));
        log.moved("main", (5.0, 6.0));
        log.moved("menu", (7.0, 8.0));
        log.fact(format_args!("menu: button Left pressed"));
        tap.row_given("0.4");
        log.close();
        let written = std::fs::read_to_string(&path).map_err(|error| error.to_string())?;
        std::fs::remove_dir_all(&folder).map_err(|error| error.to_string())?;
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
}
