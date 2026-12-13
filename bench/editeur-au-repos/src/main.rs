//! The bench `editeur-au-repos`: the editor at rest, criterion C-5 of its design
//! (`docs/design/editeur.md` §12). The editor opens in the full screen of the system, nothing
//! touches it, and once it settled, for the time of the rest: the images it composes (none), the
//! turns of its loop woken by its time (at most one after the last image), and the time of the
//! processor it takes (in the noise of a program asleep). README.md of the bench.
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --locked --manifest-path bench/editeur-au-repos/Cargo.toml --target-dir target/bench/editeur-au-repos -- [--trial] [--output <file>]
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

/// Setting default (bench.editeur_au_repos.rest_runs): the rests measured, 3: their images and
/// wakes held at the worst, their processor time at the median. Read from
/// `T3DD_EDITEUR_AU_REPOS_REST_RUNS`.
pub const REST_RUNS_DEFAULT: u64 = 3;

/// Setting bound (bench.editeur_au_repos.rest_runs): one rest at least.
pub const REST_RUNS_LEAST: u64 = 1;

/// Setting bound (bench.editeur_au_repos.settle_s): one second of opening at least, the first image
/// shown before the rest.
pub const SETTLE_S_LEAST: u64 = 1;

/// Fixed (math): the median of a series.
const MEDIAN: f64 = 0.5;

/// Fixed (format): the seconds of a minute, and the minutes of an hour, as `ps` writes a time.
const SIXTY: f64 = 60.0;

/// Fixed (format): the hours of a day, as `ps` writes the days of a time.
const HOURS_A_DAY: f64 = 24.0;

/// Fixed (format): the base of the decimals `ps` writes the seconds with.
#[cfg(any(test, not(target_os = "linux")))]
const DECIMAL_BASE: f64 = 10.0;

/// Fixed (format): the field of `/proc/<pid>/stat` that holds `utime`, `stime` following it
/// (`proc_pid_stat(5)`, fields counted from 1).
#[cfg(any(test, target_os = "linux"))]
const PROC_UTIME_FIELD: usize = 14;

/// Fixed (structure): what is read of the processor time near the end of the rest, before the
/// editor closes by itself: a second before.
const READ_BEFORE_END: Duration = Duration::from_secs(1);

/// The settings of a run.
#[derive(Debug, Clone, Copy)]
struct Settings {
    settle_s: u64,
    rest_s: u64,
    cpu_most_ms: u64,
    rest_runs: u64,
    /// The step the processor time is read to here, in milliseconds, read once with the settings
    /// and finer than `cpu_most_ms`.
    cpu_step_ms: f64,
}

#[derive(Default)]
struct AtRest {
    settings: Option<Settings>,
    editor: Option<BuiltEditor>,
}

fn main() -> ExitCode {
    bench_runner::main(&mut AtRest::default())
}

/// A reading of the processor time of a process: its milliseconds, and the step it is read to,
/// in milliseconds.
#[derive(Debug, Clone, Copy, PartialEq)]
struct CpuTime {
    ms: f64,
    step_ms: f64,
}

/// The step the processor time is read to here, in milliseconds, under Linux: a tick of
/// `CLK_TCK` (`proc(5)`), read once.
#[cfg(target_os = "linux")]
fn cpu_step_ms() -> Result<f64, Stop> {
    let per_second: f64 = bench_runner::text("getconf", &["CLK_TCK"])
        .map_err(Stop::Failed)?
        .trim()
        .parse()
        .map_err(|_| Stop::Failed("getconf CLK_TCK gave no number".to_owned()))?;
    Ok(MILLI / per_second)
}

/// The step the processor time is read to here, in milliseconds, elsewhere: what `ps` gives of
/// the bench's own process.
#[cfg(not(target_os = "linux"))]
fn cpu_step_ms() -> Result<f64, Stop> {
    Ok(cpu_time(std::process::id(), 0.0)?.step_ms)
}

/// The processor time of the process `pid`, under Linux: `utime + stime` of `/proc/<pid>/stat`,
/// in ticks of `step_ms` milliseconds each ([`cpu_step_ms`]), to the tick.
#[cfg(target_os = "linux")]
fn cpu_time(pid: u32, step_ms: f64) -> Result<CpuTime, Stop> {
    let path = format!("/proc/{pid}/stat");
    // Read in bytes: the name of the program may hold bytes that are not text.
    let stat = std::fs::read(&path).map_err(|error| Stop::Failed(format!("{path}: {error}")))?;
    let ticks = proc_stat_ticks(&stat)
        .ok_or_else(|| Stop::Failed(format!("{path}: {:?}", String::from_utf8_lossy(&stat))))?;
    Ok(CpuTime {
        ms: ticks as f64 * step_ms,
        step_ms,
    })
}

/// The processor time of the process `pid`, elsewhere: as `ps -o time=` gives it ([`ps_time`]),
/// its step as fine as its decimals say (`_step_ms` is the step known on Linux alone).
#[cfg(not(target_os = "linux"))]
fn cpu_time(pid: u32, _step_ms: f64) -> Result<CpuTime, Stop> {
    let text =
        bench_runner::text("ps", &["-o", "time=", "-p", &pid.to_string()]).map_err(Stop::Failed)?;
    ps_time(&text).ok_or_else(|| Stop::Failed(format!("ps read a time of {text:?}")))
}

/// The ticks of processor of a process, `utime + stime`, from its line of `/proc/<pid>/stat`: the
/// fields 14 and 15, read past the name as `bench_runner` reads such a line
/// ([`bench_runner::stat_fields_after_name`]).
#[cfg(any(test, target_os = "linux"))]
fn proc_stat_ticks(stat: &[u8]) -> Option<u64> {
    let (_, fields) = bench_runner::stat_fields_after_name(stat)?;
    let mut fields = fields.skip(PROC_UTIME_FIELD - bench_runner::STAT_FIRST_FIELD_AFTER_NAME);
    let utime: u64 = fields.next()?.parse().ok()?;
    let stime: u64 = fields.next()?.parse().ok()?;
    Some(utime + stime)
}

/// A time `ps` writes, whatever the system: `[[hh:]mm:]ss[.cc]` (BSD and macOS, to the hundredth)
/// or `[dd-]hh:mm:ss` (POSIX, to the second); its step, as fine as its decimals say.
#[cfg(any(test, not(target_os = "linux")))]
fn ps_time(text: &str) -> Option<CpuTime> {
    let text = text.trim();
    let (days, clock) = match text.split_once('-') {
        Some((days, clock)) => (days.parse::<f64>().ok()?, clock),
        None => (0.0, text),
    };
    let mut seconds = 0.0;
    for part in clock.split(':') {
        seconds = seconds * SIXTY + part.parse::<f64>().ok()?;
    }
    let decimals = clock.rsplit_once('.').map_or(0, |(_, digits)| digits.len());
    let step_ms = MILLI / DECIMAL_BASE.powi(i32::try_from(decimals).ok()?);
    Some(CpuTime {
        ms: (days * HOURS_A_DAY * SIXTY * SIXTY + seconds) * MILLI,
        step_ms,
    })
}

/// The step `step_ms` the processor time is read to, refused when it is not finer than `most_ms`,
/// the bound of C-5 it is held to: a reading as coarse as the bound could not tell a program
/// asleep from one that is not.
fn fine_enough(step_ms: f64, most_ms: u64) -> Result<(), Stop> {
    if step_ms >= most_ms as f64 {
        return Err(Stop::Refused(format!(
            "the time of the processor is read to {step_ms} ms here, not finer than the bound of \
             C-5, {most_ms} ms (T3DD_EDITEUR_AU_REPOS_CPU_MOST_MS)"
        )));
    }
    Ok(())
}

/// The processor time of `pid`, in milliseconds, read to the step checked with `settings`; each
/// reading of `ps` checked again, its step that of its own decimals.
fn cpu_ms(pid: u32, settings: &Settings) -> Result<CpuTime, Stop> {
    let read = cpu_time(pid, settings.cpu_step_ms)?;
    fine_enough(read.step_ms, settings.cpu_most_ms)?;
    Ok(read)
}

/// Whether the processor time of the rest, `rest_ms`, read to `step_ms`, holds the bound of C-5,
/// `most_ms`, even at the error of its reading: a time read under the bound by less than a step
/// may be over it.
fn rest_in_the_noise(rest_ms: f64, step_ms: f64, most_ms: u64) -> bool {
    rest_ms + step_ms <= most_ms as f64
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

    fn manifest_dir(&self) -> &'static str {
        env!("CARGO_MANIFEST_DIR")
    }

    fn programs(&self) -> &'static [&'static str] {
        &[EDITOR]
    }

    fn settings(&mut self, _root: &Path, _trial: bool) -> Result<Value, Stop> {
        let settle_s = whole_setting(
            "T3DD_EDITEUR_AU_REPOS_SETTLE_S",
            SETTLE_S_DEFAULT,
            SETTLE_S_LEAST,
        )?;
        let rest_s = whole_setting("T3DD_EDITEUR_AU_REPOS_REST_S", REST_S_DEFAULT, REST_S_LEAST)?;
        let cpu_most_ms =
            whole_setting("T3DD_EDITEUR_AU_REPOS_CPU_MOST_MS", CPU_MOST_MS_DEFAULT, 0)?;
        // The step the processor time is read to, checked before anything is launched.
        let cpu_step_ms = cpu_step_ms()?;
        fine_enough(cpu_step_ms, cpu_most_ms)?;
        let rest_runs = whole_setting(
            "T3DD_EDITEUR_AU_REPOS_REST_RUNS",
            REST_RUNS_DEFAULT,
            REST_RUNS_LEAST,
        )?;
        let settings = Settings {
            settle_s,
            rest_s,
            cpu_most_ms,
            cpu_step_ms,
            rest_runs,
        };
        self.settings = Some(settings);
        Ok(json!({
            "settle_s": settings.settle_s,
            "rest_s": settings.rest_s,
            "cpu_most_ms": settings.cpu_most_ms,
            "cpu_step_ms": settings.cpu_step_ms,
            "rest_runs": settings.rest_runs,
        }))
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        self.editor = Some(build_editor(context, BUILD_FOLDER)?);
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let settings = *bench_runner::read_before(&self.settings, "the settings")?;
        let editor = bench_runner::read_before(&self.editor, "the build of the editor")?;
        let (settle, rest) = (
            Duration::from_secs(settings.settle_s),
            Duration::from_secs(settings.rest_s),
        );
        let seconds = settle + rest;
        let args = vec!["--seconds".to_owned(), seconds.as_secs().to_string()];
        let count = usize::try_from(settings.rest_runs).unwrap_or(0);
        let (mut runs, mut cpu_rests) = (Vec::with_capacity(count), Vec::with_capacity(count));
        let (mut images_most, mut wakes_most, mut step_most) = (0, 0, 0.0_f64);
        // C-5 is held by each rest, never by their median alone: one over the bound fails.
        let mut every_rest_holds = true;
        let from_ms = settle.as_secs_f64() * MILLI;
        let to_ms = (seconds - READ_BEFORE_END).as_secs_f64() * MILLI;
        let unread = CpuTime {
            ms: 0.0,
            step_ms: 0.0,
        };
        for rank in 0..settings.rest_runs {
            let journal = context.raw.join(format!("journal-{rank}.txt"));
            let before = context.machine.conditions();
            // The processor time at the start of the rest and near its end, the editor running.
            let mut cpu = (unread, unread);
            let mut watch = |pid: u32| {
                let started = Instant::now();
                std::thread::sleep(settle);
                cpu.0 = cpu_ms(pid, &settings)?;
                std::thread::sleep((seconds - READ_BEFORE_END).saturating_sub(started.elapsed()));
                cpu.1 = cpu_ms(pid, &settings)?;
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
            let (images, wakes, last_image) = rest_of(&run.journal, (from_ms, to_ms));
            let cpu_rest_ms = cpu.1.ms - cpu.0.ms;
            // The coarser of the two readings: the one the time of the rest is known to.
            let cpu_step = cpu.0.step_ms.max(cpu.1.step_ms);
            images_most = images_most.max(images);
            wakes_most = wakes_most.max(wakes);
            step_most = step_most.max(cpu_step);
            cpu_rests.push(cpu_rest_ms);
            every_rest_holds &= rest_in_the_noise(cpu_rest_ms, cpu_step, settings.cpu_most_ms);
            runs.push(json!({
                "rest_ms": to_ms - from_ms,
                "images_in_the_rest": images,
                "wakes_by_time_in_the_rest": wakes,
                "last_image_before_the_rest_ms": last_image,
                "cpu_in_the_rest_ms": cpu_rest_ms,
                "cpu_step_ms": cpu_step,
                "end_lines": run.stdout,
                "machine_not_at_rest": context.not_at_rest_around("the launch", &before, &after),
            }));
        }
        cpu_rests.sort_by(f64::total_cmp);
        let cpu_median = bench_runner::quantile(&cpu_rests, MEDIAN);
        Ok(json!({
            "build": { "replay": editor.replay, "cpu_level": editor.cpu.level },
            "command": format!("{} --full-screen {} --events-log <raw>/journal-<run>.txt", editor.program.display(), args.join(" ")),
            "runs": runs,
            "images_in_the_rest_most": images_most,
            "wakes_by_time_in_the_rest_most": wakes_most,
            "cpu_in_the_rest_ms": {
                "median": cpu_median,
                "worst": cpu_rests.last(),
                "values": cpu_rests,
            },
            "cpu_step_ms": step_most,
            "c5": {
                "no_image": images_most == 0,
                "at_most_one_wake_after_the_last_image": wakes_most <= 1,
                "processor_in_the_noise_at_every_rest": every_rest_holds,
            },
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
        let read = |text| ps_time(text).map(|time| (time.ms, time.step_ms));
        assert_eq!(read("0:01.50"), Some((1_500.0, 10.0)), "BSD and macOS");
        assert_eq!(
            read(" 00:00:02\n"),
            Some((2_000.0, 1_000.0)),
            "POSIX, procps"
        );
        assert_eq!(
            read("1-00:00:01"),
            Some((86_401_000.0, 1_000.0)),
            "a day and more"
        );
        assert_eq!(read("n/a"), None);
    }

    /// The fault: a time of the rest read under the bound by less than its step was said to hold
    /// it, though the reading could hide a step more. It holds only with its step added.
    /// C-5 is held by each rest: rests under the bound at the median, one of them over it, fail.
    #[test]
    fn one_rest_over_the_bound_fails_whatever_the_median() {
        let rests = [(10.0, 10.0), (12.0, 10.0), (45.0, 10.0)];
        let every = rests
            .iter()
            .all(|(rest, step)| rest_in_the_noise(*rest, *step, 50));
        assert!(!every, "the third rest is over the bound with its step");
        assert!(rest_in_the_noise(12.0, 10.0, 50), "the median holds");
    }

    #[test]
    fn the_rest_holds_c5_only_with_the_step_of_its_reading() {
        assert!(rest_in_the_noise(30.0, 10.0, 50));
        assert!(
            rest_in_the_noise(40.0, 10.0, 50),
            "at the bound with its step"
        );
        assert!(
            !rest_in_the_noise(45.0, 10.0, 50),
            "under the bound, not with its step"
        );
        assert!(!rest_in_the_noise(60.0, 10.0, 50));
    }

    /// The fault: a reading as coarse as the bound of C-5, or coarser, measured nothing and
    /// passed. It is refused before any launch; a finer one is taken.
    #[test]
    fn a_reading_not_finer_than_the_bound_is_refused() {
        assert!(fine_enough(1_000.0, 50).is_err(), "POSIX ps, to the second");
        assert!(fine_enough(50.0, 50).is_err(), "as coarse as the bound");
        assert!(fine_enough(10.0, 50).is_ok());
    }

    /// Under Linux, the time is read to the tick from `/proc/<pid>/stat`, the name of the process
    /// read past its brackets, spaces in it or not.
    #[test]
    fn the_ticks_of_a_process_are_read_from_its_stat() {
        let stat = b"4242 (t3dd editor) S 1 4242 4242 0 -1 4194560 900 0 0 0 125 37 0 0 20 0 9";
        assert_eq!(proc_stat_ticks(stat), Some(162));
        assert_eq!(proc_stat_ticks(b"4242 (t3dd"), None);
        // A name that is not text.
        let odd = b"4242 (t3dd \xFF) S 1 4242 4242 0 -1 4194560 900 0 0 0 125 37 0 0 20 0 9";
        assert_eq!(proc_stat_ticks(odd), Some(162));
    }
}
