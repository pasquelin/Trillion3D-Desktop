//! The bench `editeur-au-repos`: the editor at rest, criterion C-5 of its design
//! (`docs/design/editeur.md` §12). The editor opens in the full screen of the system, nothing
//! touches it, and once it settled, for the time of the rest: the images it composes (none), the
//! turns of its loop woken by its time (at most one after the last image), and the time of the
//! processor it takes (in the noise of a program asleep). README.md of the bench.
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --manifest-path bench/editeur-au-repos/Cargo.toml --target-dir target/bench/editeur-au-repos -- [--trial] [--output <file>]
//! ```

mod editor_run;

use bench_runner::{Bench, Context, Stop, whole_setting};
use editor_run::{BuiltEditor, EDITOR, MILLI, build_editor, facts, launch, losses};
use serde_json::{Value, json};
use std::path::Path;
use std::process::ExitCode;
use std::time::{Duration, Instant};

/// The folder the editor is built into, relative to the root.
const BUILD_FOLDER: &str = "target/bench/editeur-au-repos-editor";

/// The result of a measure.
const OUTPUT: &str = "bench/resultats/P3b/editeur-au-repos.json";

/// Setting default (bench.editeur_au_repos.settle_s): 10 s, the opening done and the first images
/// shown before the rest is measured (the opening takes under a second; the readout's last wake
/// comes a period after the last image). Read from `T3DD_EDITEUR_AU_REPOS_SETTLE_S`.
pub const SETTLE_S_DEFAULT: u64 = 10;

/// Setting default (bench.editeur_au_repos.rest_s): 60 s of rest, the time of C-5. Read from
/// `T3DD_EDITEUR_AU_REPOS_REST_S`.
pub const REST_S_DEFAULT: u64 = 60;

/// Setting bound (bench.editeur_au_repos.rest_s): two seconds at least, one of them read before
/// the end.
pub const REST_S_LEAST: u64 = 2;

/// Setting default (bench.editeur_au_repos.cpu_most_ms): 50 ms of processor in the rest, by
/// reasoning: a program asleep takes none, the reading of `ps` is to the hundredth of a second,
/// and the system wakes a window now and then; to be set by the first measure at rest. Read from
/// `T3DD_EDITEUR_AU_REPOS_CPU_MOST_MS`.
pub const CPU_MOST_MS_DEFAULT: u64 = 50;

/// Fixed (format): the seconds of a minute, and the minutes of an hour, as `ps` writes a time.
const SIXTY: f64 = 60.0;

/// Fixed (format): the hours of a day, as `ps` writes the days of a time.
const HOURS_A_DAY: f64 = 24.0;

/// Fixed (structure): what is read of the processor time near the end of the rest, before the
/// editor closes by itself: a second before.
const READ_BEFORE_END: Duration = Duration::from_secs(1);

/// The settings of a run.
#[derive(Debug, Clone, Copy)]
struct Settings {
    settle_s: u64,
    rest_s: u64,
    cpu_most_ms: u64,
}

#[derive(Default)]
struct AtRest {
    settings: Option<Settings>,
    editor: Option<BuiltEditor>,
}

fn main() -> ExitCode {
    bench_runner::main(&mut AtRest::default())
}

/// The processor time of the process `pid`, in milliseconds, as `ps -o time=` gives it, which
/// POSIX names and every system that runs the editor has ([`ps_time_ms`]).
fn cpu_ms(pid: u32) -> Result<f64, Stop> {
    let text =
        bench_runner::text("ps", &["-o", "time=", "-p", &pid.to_string()]).map_err(Stop::Failed)?;
    ps_time_ms(&text).ok_or_else(|| Stop::Failed(format!("ps read a time of {text:?}")))
}

/// A time `ps` writes, in milliseconds, whatever the system: `[[hh:]mm:]ss[.cc]` (BSD and macOS,
/// to the hundredth) or `[dd-]hh:mm:ss` (POSIX, procps under Linux, to the second).
fn ps_time_ms(text: &str) -> Option<f64> {
    let text = text.trim();
    let (days, clock) = match text.split_once('-') {
        Some((days, clock)) => (days.parse::<f64>().ok()?, clock),
        None => (0.0, text),
    };
    let mut seconds = 0.0;
    for part in clock.split(':') {
        seconds = seconds * SIXTY + part.parse::<f64>().ok()?;
    }
    Some((days * HOURS_A_DAY * SIXTY * SIXTY + seconds) * MILLI)
}

/// What the journal says of the rest, from `from_ms` to `to_ms` since the opening: the images
/// composed, the turns of the loop woken by its time, and the time of the last image before.
fn rest_of(journal: &str, (from_ms, to_ms): (f64, f64)) -> (usize, usize, Option<f64>) {
    let mut images = 0;
    let mut wakes = 0;
    let mut last_image = None;
    for (at, fact) in facts(journal) {
        let image = fact.starts_with("main: image by ");
        if image && at < from_ms {
            last_image = Some(at);
        }
        if !(from_ms..to_ms).contains(&at) {
            continue;
        }
        images += usize::from(image);
        wakes += usize::from(fact == "loop woken by its time");
    }
    (images, wakes, last_image)
}

impl Bench for AtRest {
    fn name(&self) -> &'static str {
        "editeur-au-repos"
    }

    fn default_output(&self) -> &'static str {
        OUTPUT
    }

    fn launch(&self) -> &'static str {
        "cargo run --manifest-path bench/editeur-au-repos/Cargo.toml --target-dir target/bench/editeur-au-repos --"
    }

    fn manifest_dir(&self) -> &'static str {
        env!("CARGO_MANIFEST_DIR")
    }

    fn programs(&self) -> &'static [&'static str] {
        &[EDITOR]
    }

    fn settings(&mut self, _root: &Path, _trial: bool) -> Result<Value, Stop> {
        let settings = Settings {
            settle_s: whole_setting("T3DD_EDITEUR_AU_REPOS_SETTLE_S", SETTLE_S_DEFAULT, 1)?,
            rest_s: whole_setting("T3DD_EDITEUR_AU_REPOS_REST_S", REST_S_DEFAULT, REST_S_LEAST)?,
            cpu_most_ms: whole_setting(
                "T3DD_EDITEUR_AU_REPOS_CPU_MOST_MS",
                CPU_MOST_MS_DEFAULT,
                0,
            )?,
        };
        self.settings = Some(settings);
        Ok(json!({
            "settle_s": settings.settle_s,
            "rest_s": settings.rest_s,
            "cpu_most_ms": settings.cpu_most_ms,
        }))
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        self.editor = Some(build_editor(context, BUILD_FOLDER)?);
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let settings = *bench_runner::read_before(&self.settings)?;
        let editor = bench_runner::read_before(&self.editor)?;
        let (settle, rest) = (
            Duration::from_secs(settings.settle_s),
            Duration::from_secs(settings.rest_s),
        );
        let seconds = settle + rest;
        let args = vec!["--seconds".to_owned(), seconds.as_secs().to_string()];
        let journal = context.raw.join("journal.txt");
        let before = context.machine.conditions();
        // The processor time at the start of the rest and near its end, the editor running.
        let mut cpu = (0.0, 0.0);
        let mut watch = |pid: u32| {
            let started = Instant::now();
            std::thread::sleep(settle);
            cpu.0 = cpu_ms(pid)?;
            std::thread::sleep((seconds - READ_BEFORE_END).saturating_sub(started.elapsed()));
            cpu.1 = cpu_ms(pid)?;
            Ok(())
        };
        let run = launch(editor, &args, &journal, &mut watch)?;
        let after = context.machine.conditions();
        // A journal that lost lines could hide an image of the rest.
        if let Some(lost) = losses(&run.journal) {
            return Err(Stop::Failed(format!(
                "the journal lost what the figures are read from: {lost}"
            )));
        }
        let not_at_rest = context.not_at_rest_around("the launch", &before, &after);
        let from_ms = settle.as_secs_f64() * MILLI;
        let to_ms = (seconds - READ_BEFORE_END).as_secs_f64() * MILLI;
        let (images, wakes, last_image) = rest_of(&run.journal, (from_ms, to_ms));
        let cpu_rest_ms = cpu.1 - cpu.0;
        Ok(json!({
            "build": { "replay": editor.replay, "cpu_level": editor.cpu.level },
            "command": format!("{} --full-screen {} --events-log <raw>/journal.txt", editor.program.display(), args.join(" ")),
            "rest_ms": to_ms - from_ms,
            "images_in_the_rest": images,
            "wakes_by_time_in_the_rest": wakes,
            "last_image_before_the_rest_ms": last_image,
            "cpu_in_the_rest_ms": cpu_rest_ms,
            "end_lines": run.stdout,
            "c5": {
                "no_image": images == 0,
                "at_most_one_wake_after_the_last_image": wakes <= 1,
                "processor_in_the_noise": cpu_rest_ms <= settings.cpu_most_ms as f64,
            },
            "machine_not_at_rest": not_at_rest,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_rest_counts_the_images_and_the_wakes_within_it_alone() {
        let journal = "     100.0 main: image by the opening, 30.0 ms, handed over, 10 bytes sent in the whole image
     150.0 loop woken by its time
    1200.0 loop woken by its time
    5000.0 main: image by an event, 2.0 ms, Some(false)
";
        assert_eq!(rest_of(journal, (1000.0, 4000.0)), (0, 1, Some(100.0)));
        assert_eq!(rest_of(journal, (1000.0, 6000.0)).0, 1);
    }

    /// The fault: the time `ps` writes was read in the form of macOS alone. Both forms are read.
    #[test]
    fn a_time_of_ps_is_read_in_the_form_of_each_system() {
        assert_eq!(ps_time_ms("0:01.50"), Some(1_500.0), "BSD and macOS");
        assert_eq!(ps_time_ms(" 00:00:02\n"), Some(2_000.0), "POSIX, procps");
        assert_eq!(
            ps_time_ms("1-00:00:01"),
            Some(86_401_000.0),
            "a day and more"
        );
        assert_eq!(ps_time_ms("n/a"), None);
    }
}
