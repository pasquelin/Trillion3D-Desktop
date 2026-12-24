//! Part A cut into short pieces that a stopped measure takes up again (spec 380): with
//! `T3DD_PREP_FRAME_A_RESUME=<name>`, each load runs as one launch of the relative deadlines and one
//! launch per grid rate, each finished piece is kept in `bench/resultats/brut/<bench>/resume-<name>/`,
//! and the same command run again reads the pieces kept and runs the others. With
//! `T3DD_PREP_FRAME_A_MINUTES`, a command starts no piece past that time. The result is written once
//! every piece is there. A kept piece serves only the measure that made it ([`Kept::read`]).

use crate::fields;
use crate::second_pass::Way;
use bench_runner::{SECONDS_PER_MINUTE, Stop};
use serde_json::{Value, json};
use std::cell::Cell;
use std::path::PathBuf;
use std::time::{Duration, Instant};

/// The start of the name of the folder that keeps the pieces of a measure.
const FOLDER_HEAD: &str = "resume-";
/// The field of a kept file that says what measure its piece is of.
const IDENTITY: &str = "identity";
/// The field of a kept file that holds the piece.
const PIECE: &str = "piece";
/// The field of a piece that says why the machine was not at rest around it.
pub const NOT_AT_REST: &str = "not_at_rest";

/// The resumption asked: the name of the measure, and the time past which a command starts no
/// piece.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Resume {
    pub name: String,
    /// In minutes; `None`: no limit.
    pub minutes: Option<u64>,
}

/// One launch of the timed program: its name (that of its files) and its settings.
#[derive(Debug)]
pub struct Launch {
    pub name: String,
    pub params: Value,
}

/// The settings `a` of part A under one load.
pub fn under(a: &Value, load: &str, threads: u64) -> Value {
    let mut params = a.clone();
    params[fields::LOAD] = json!(load);
    params[fields::LOAD_THREADS] = json!(threads);
    params
}

/// The first pass of part A: one launch per load, or, `in_pieces`, one launch of the relative
/// deadlines and one per grid rate for each load. A grid launch says how many rates come before its
/// own: the timed program then draws the orders it would have drawn in a whole launch.
pub fn first_pass(a: &Value, loads: &[(String, u64)], in_pieces: bool) -> Vec<Launch> {
    let mut out = Vec::new();
    for (load, threads) in loads {
        let whole = under(a, load, *threads);
        let named = format!("a-{load}");
        if !in_pieces {
            out.push(Launch {
                name: named,
                params: whole,
            });
            continue;
        }
        if whole[fields::DEADLINES_NS]
            .as_array()
            .is_some_and(|deadlines| !deadlines.is_empty())
        {
            let mut params = whole.clone();
            params[fields::GRID_HZ] = json!([]);
            out.push(Launch {
                name: format!("{named}-relative"),
                params,
            });
        }
        for (before, hz) in numbers(&whole[fields::GRID_HZ]).enumerate() {
            let mut params = whole.clone();
            params[fields::DEADLINES_NS] = json!([]);
            params[fields::GRID_HZ] = json!([hz]);
            params[fields::GRID_RATES_BEFORE] = json!(before);
            out.push(Launch {
                name: format!("{named}-grid-{hz}"),
                params,
            });
        }
    }
    out
}

/// The whole numbers of a list of the settings; none when it is not one.
pub fn numbers(list: &Value) -> impl Iterator<Item = u64> + '_ {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
}

/// The pieces a measure keeps, and the time its command has.
pub struct Kept {
    folder: PathBuf,
    limit: Option<Duration>,
    started: Instant,
    /// Whether this command ran a piece itself, and did not only read those kept.
    ran: Cell<bool>,
}

impl Kept {
    /// The pieces of `resume`, kept beside the raw folders of the bench (`raw_folders`), for a
    /// command whose time starts now.
    pub fn open(raw_folders: PathBuf, resume: &Resume) -> Result<Self, Stop> {
        let mut folder = raw_folders;
        folder.push(format!("{FOLDER_HEAD}{}", resume.name));
        std::fs::create_dir_all(&folder).map_err(bench_runner::failed_on(&folder))?;
        Ok(Kept {
            folder,
            limit: resume
                .minutes
                .map(|minutes| Duration::from_secs(minutes.saturating_mul(SECONDS_PER_MINUTE))),
            started: Instant::now(),
            ran: Cell::new(false),
        })
    }

    fn file(&self, name: &str) -> PathBuf {
        self.folder.join(format!("{name}.json"))
    }

    /// The piece `name` when it is kept. One kept for another measure (another commit, another
    /// setting, another build, a trial, another system or power) stops the command: two measures
    /// never mix in a result.
    pub fn read(&self, name: &str, identity: &Value) -> Result<Option<Value>, Stop> {
        let file = self.file(name);
        if !file.exists() {
            return Ok(None);
        }
        let mut kept = bench_runner::read_json(&file).map_err(Stop::Failed)?;
        if kept[IDENTITY] != *identity {
            return Err(Stop::Refused(format!(
                "the piece {name} kept in {} is of another measure (its {} differ): put it back, \
                 give the resumption another name, or remove that folder",
                self.folder.display(),
                differing(&kept[IDENTITY], identity).join(", ")
            )));
        }
        Ok(Some(kept[PIECE].take()))
    }

    /// Keeps the finished piece `name`: written beside, then moved to its name, so that a command
    /// stopped midway leaves no half piece.
    pub fn keep(&self, name: &str, identity: &Value, piece: &Value) -> Result<(), Stop> {
        let (file, beside) = (self.file(name), self.folder.join(format!("{name}.part")));
        bench_runner::write_json(&beside, &json!({ IDENTITY: identity, PIECE: piece }))
            .map_err(Stop::Failed)?;
        std::fs::rename(&beside, &file).map_err(bench_runner::failed_on(&file))?;
        self.ran.set(true);
        Ok(())
    }

    /// Stops the command (3: it does not go on) once between the two passes, when it ran a piece of
    /// the first one, `first`, itself: the second pass takes hours on the one `way` chosen, so its
    /// choice is read before them, with the pieces to run again. The same command run again reads
    /// every piece kept, and goes on.
    pub fn pause_before_the_second_pass(&self, way: &Way, first: &[Value]) -> Result<(), Stop> {
        if !self.ran.get() {
            return Ok(());
        }
        let not_at_rest: Vec<&str> = around_which_not_at_rest(first)
            .filter_map(|launch| launch["launch"].as_str())
            .collect();
        let rest = if not_at_rest.is_empty() {
            "the machine was at rest around every piece of the first pass".to_owned()
        } else {
            format!(
                "the machine was not at rest around {}: remove their files to run them again, the \
                 choice may change",
                not_at_rest.join(", ")
            )
        };
        Err(Stop::Refused(format!(
            "paused before the second pass, no fault: the way chosen is {} in {}; {rest}; the \
             pieces are kept in {}; run the same command again to go on",
            way.form,
            way.class,
            self.folder.display()
        )))
    }

    /// Stops the command (3: it does not go on) when its time is over, before the piece `name`,
    /// with `left` pieces of the pass left to run or to read.
    pub fn stop_when_over(&self, name: &str, left: usize) -> Result<(), Stop> {
        if self
            .limit
            .is_none_or(|limit| self.started.elapsed() < limit)
        {
            return Ok(());
        }
        Err(Stop::Refused(format!(
            "paused before the piece {name}, no fault: the time of this command is over, {left} \
             pieces of this pass are left, those done are kept in {}; run the same command again \
             to go on",
            self.folder.display()
        )))
    }
}

/// The launches of `launches` around which the machine was not at rest.
fn around_which_not_at_rest<'a>(
    launches: impl IntoIterator<Item = &'a Value>,
) -> impl Iterator<Item = &'a Value> {
    launches
        .into_iter()
        .filter(|launch| launch[NOT_AT_REST] != json!([]))
}

/// The fields by which two identities differ.
pub fn differing(kept: &Value, asked: &Value) -> Vec<String> {
    asked
        .as_object()
        .into_iter()
        .flatten()
        .filter(|(key, value)| kept[key.as_str()] != **value)
        .map(|(key, _)| key.clone())
        .collect()
}

/// What the result says of its pieces: the resumption asked, and each launch around which the
/// machine was not at rest (the envelope of the result speaks of the last command only).
pub fn published(resume: &Resume, launches: &[&Value]) -> Value {
    let not_at_rest: Vec<Value> = around_which_not_at_rest(launches.iter().copied())
        .map(|launch| json!({ "launch": launch["launch"], NOT_AT_REST: launch[NOT_AT_REST] }))
        .collect();
    json!({
        "rule": "part A ran in pieces, over one command or more, each piece kept until the last one; machine_at_rest, date_utc and the conditions of the envelope are those of the last command alone: read every_piece_at_rest and the conditions of each launch",
        "resume": resume.name,
        "minutes": resume.minutes,
        "launches": launches.len(),
        "every_piece_at_rest": not_at_rest.is_empty(),
        "pieces_not_at_rest": not_at_rest,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part_a() -> Value {
        json!({
            "forms": ["W1", "W5"],
            "deadlines_ns": [1_000_000, 4_000_000],
            "grid_hz": [30, 120],
            "grid_rates_before": 0,
        })
    }

    fn loads() -> [(String, u64); 2] {
        [("A-repos".to_owned(), 0), ("A-charge".to_owned(), 8)]
    }

    /// The folder of a test, removed when the test ends, whatever its end.
    struct Scratch(PathBuf);

    impl Scratch {
        fn new(test: &str) -> Self {
            Scratch(std::env::temp_dir().join(format!("t3dd-pieces-{test}-{}", std::process::id())))
        }

        fn open(&self, minutes: Option<u64>) -> Kept {
            let resume = Resume {
                name: "night".into(),
                minutes,
            };
            match Kept::open(self.0.clone(), &resume) {
                Ok(kept) => kept,
                Err(stop) => panic!("{}", stop.message()),
            }
        }
    }

    impl Drop for Scratch {
        fn drop(&mut self) {
            let _ = std::fs::remove_dir_all(&self.0);
        }
    }

    /// Without a resumption, one whole launch per load, its settings untouched, as the published
    /// measure ran it.
    #[test]
    fn a_measure_in_one_go_runs_one_launch_per_load() {
        let made = first_pass(&part_a(), &loads(), false);
        let names: Vec<&str> = made.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(names, ["a-A-repos", "a-A-charge"]);
        assert_eq!(made[1].params["load_threads"], json!(8));
        assert_eq!(made[1].params["grid_hz"], json!([30, 120]));
        assert_eq!(
            made[1].params["deadlines_ns"],
            json!([1_000_000, 4_000_000])
        );
    }

    /// In pieces, every deadline and every rate of a whole launch runs once under each load, and a
    /// grid says how many rates come before its own.
    #[test]
    fn the_pieces_run_all_of_a_whole_launch_once() {
        let made = first_pass(&part_a(), &loads(), true);
        let names: Vec<&str> = made.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "a-A-repos-relative",
                "a-A-repos-grid-30",
                "a-A-repos-grid-120",
                "a-A-charge-relative",
                "a-A-charge-grid-30",
                "a-A-charge-grid-120",
            ]
        );
        assert_eq!(
            made[0].params["deadlines_ns"],
            json!([1_000_000, 4_000_000])
        );
        assert_eq!(made[0].params["grid_hz"], json!([]));
        for (piece, (hz, before)) in made[1..3].iter().zip([(30, 0), (120, 1)]) {
            assert_eq!(piece.params["deadlines_ns"], json!([]));
            assert_eq!(piece.params["grid_hz"], json!([hz]));
            assert_eq!(piece.params["grid_rates_before"], json!(before));
        }
        assert_eq!(made[5].params["load"], json!("A-charge"));
    }

    /// A kept piece is read back by the measure that made it, by another command; one of another
    /// commit stops the command, and names what differs.
    #[test]
    fn a_kept_piece_serves_only_its_own_measure() {
        let scratch = Scratch::new("own");
        let identity = json!({ "commit": "a", "trial": false });
        let piece = json!({ "launch": "a-A-repos-grid-30", "result": { "series": [] } });
        let first = scratch.open(None);
        assert!(matches!(first.read("p", &identity), Ok(None)));
        assert!(first.keep("p", &identity, &piece).is_ok());
        let again = scratch.open(None);
        assert!(matches!(again.read("p", &identity), Ok(Some(read)) if read == piece));
        let other = json!({ "commit": "b", "trial": false });
        assert!(matches!(
            again.read("p", &other),
            Err(Stop::Refused(m)) if m.contains("its commit differ")
        ));
    }

    /// A piece whose command was stopped while it was written is not read: it runs again.
    #[test]
    fn a_half_written_piece_is_not_kept() {
        let scratch = Scratch::new("half");
        let kept = scratch.open(None);
        assert!(std::fs::write(kept.folder.join("p.part"), "{ \"identity\"").is_ok());
        assert!(matches!(kept.read("p", &json!({})), Ok(None)));
    }

    /// Past its time a command starts no piece, and says how to go on; without a limit it goes on.
    #[test]
    fn a_command_past_its_time_pauses() {
        let scratch = Scratch::new("time");
        assert!(scratch.open(None).stop_when_over("p", 3).is_ok());
        assert!(scratch.open(Some(60)).stop_when_over("p", 3).is_ok());
        let over = scratch.open(Some(0)).stop_when_over("p", 3);
        assert!(matches!(
            over,
            Err(Stop::Refused(m)) if m.contains("before the piece p") && m.contains("3 pieces")
        ));
    }

    /// The command that ran a piece of the first pass stops before the second, and names the way and
    /// the pieces to run again; the next one, which only reads them, goes on.
    #[test]
    fn the_choice_of_the_second_pass_is_read_before_it_runs() {
        let scratch = Scratch::new("choice");
        let way = Way {
            class: "fifo".into(),
            form: "W5".into(),
            cost: 0.001,
            worst_p99_9_ns: 900_000.0,
            worst_p99_ns: 100_000.0,
        };
        let calm = json!({ "launch": "calm", "not_at_rest": [] });
        let busy = json!({ "launch": "busy", "not_at_rest": ["load"] });
        let first = [calm, busy];
        let ran = scratch.open(None);
        assert!(ran.pause_before_the_second_pass(&way, &first).is_ok());
        assert!(ran.keep("busy", &json!({}), &first[1]).is_ok());
        assert!(matches!(
            ran.pause_before_the_second_pass(&way, &first),
            Err(Stop::Refused(m))
                if m.contains("W5 in fifo") && m.contains("not at rest around busy:")
        ));
        let again = scratch.open(None);
        assert!(again.pause_before_the_second_pass(&way, &first).is_ok());
    }

    /// The result names each launch around which the machine was not at rest.
    #[test]
    fn the_result_names_the_pieces_not_at_rest() {
        let calm = json!({ "launch": "a", "not_at_rest": [] });
        let busy = json!({ "launch": "b", "not_at_rest": ["load"] });
        let resume = Resume {
            name: "night".into(),
            minutes: None,
        };
        let said = published(&resume, &[&calm, &busy]);
        assert_eq!(said["every_piece_at_rest"], json!(false));
        assert_eq!(said["pieces_not_at_rest"][0]["launch"], json!("b"));
        assert_eq!(said["pieces_not_at_rest"][1], Value::Null);
        assert_eq!(
            published(&resume, &[&calm])["every_piece_at_rest"],
            json!(true)
        );
    }
}
