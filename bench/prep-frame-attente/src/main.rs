//! The command of the preparatory bench `prep-frame-attente`: how the frame conductor waits for
//! a deadline on macOS, what its wake by another thread costs, what a sleeping process costs,
//! and the memory throughput of the processor (README.md of the bench).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --locked --manifest-path bench/prep-frame-attente/Cargo.toml --target-dir target/bench/prep-frame-attente -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, pause, wait, conditions, result file) is `bench-runner`'s.
//! This command does what is the bench's own: it reads and checks every setting before
//! anything is built (`settings.rs`, the table in README.md); it refuses an environment that
//! would change the build behind its level and profile; it builds the timed program (`timed/`)
//! once, for the host and at the CPU level of the machine, both read on it
//! (`bench_runner::machine_cpu`), with the release profile restated by `--config`, and checks
//! what it was compiled for against the architecture and the features of that level; it runs
//! the parts in turn (part A once per load, then, under the load of the same class only, its
//! second pass on the way chosen, `second_pass.rs`; part C once per period, watched by `top`), reading
//! the conditions of the machine after each launch; then it reads the figures against the
//! demand's rules (`rules.rs`). With two classes of the waiting threads of part A, measured in
//! the same launches in turn, it reads one against the other; a variant names its result after
//! itself (`Settings::variant_parts`). A long part A runs in pieces over several commands
//! (`pieces.rs`).

// The verdicts of the drift, one file for the measured program and the rules.
#[path = "../timed/src/drift.rs"]
mod drift;
// The fields of a series, one file for the measured program and the rules.
#[path = "../timed/src/fields.rs"]
mod fields;
mod pieces;
mod rules;
mod second_pass;
mod settings;

use bench_runner::{
    Bench, Context, SplitMix64, Stop, TimedBuild, TimedProgram, VariantOutput, output_of,
};
use pieces::{Kept, Launch};
use serde_json::{Value, json};
use settings::Settings;
use std::io::{BufRead, BufReader, Write};
use std::path::{Path, PathBuf};
use std::process::{Child, ChildStdin, ChildStdout, Command, ExitCode, Stdio};
use std::time::Duration;

/// The context switches per second that `top` read, as the result writes them and the rules read them.
pub(crate) const CONTEXT_SWITCHES_PER_SECOND: &str = "context_switches_per_second";

/// The timed program, its folders and the packages its result records.
const TIMED_BUILD: TimedProgram<'static> =
    bench_runner::timed_program!("timed", &RECORDED_PACKAGES);

/// The program the bench runs and measures, as `ps` names it.
const TIMED_PROGRAM: &str = TIMED_BUILD.program;

/// The packages whose version and licence the result writes.
const RECORDED_PACKAGES: [&str; 11] = [
    "spin_sleep",
    "cpu-time",
    "libc",
    "serde_json",
    "serde_core",
    "gdt-cpus",
    "thread-priority",
    "dispatch2",
    "nix",
    "objc2",
    "objc2-foundation",
];

/// The result file: `bench/resultats/P1/prep-frame-attente.json` with the defaults; otherwise
/// named after the variant (`Settings::variant_parts`).
static OUTPUT: VariantOutput = VariantOutput::new(bench_runner::result_file!("P1"));

#[derive(Default)]
struct PrepFrame {
    settings: Option<Settings>,
    built: TimedBuild,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepFrame::default())
}

impl PrepFrame {
    fn read_settings(&self) -> Result<&Settings, Stop> {
        bench_runner::read_before(&self.settings, bench_runner::THE_SETTINGS)
    }

    /// Runs one launch of the timed program; its summary.
    fn run_part(
        &self,
        context: &Context,
        part: &str,
        name: &str,
        params: &Value,
    ) -> Result<Value, Stop> {
        let output = context.raw.join(format!("{name}.json"));
        let raw = context.raw.join(format!("{name}-samples.json"));
        let status = TIMED_BUILD
            .part_command(&context.root, part, params)
            .arg(bench_runner::OUTPUT_OPTION)
            .arg(&output)
            .arg(fields::RAW_OPTION)
            .arg(&raw)
            .status()
            .map_err(bench_runner::not_run(TIMED_PROGRAM))?;
        if !status.success() {
            return Err(Stop::Failed(format!("the part {name} failed ({status})")));
        }
        let read = bench_runner::read_json(&output).map_err(Stop::Failed)?;
        Ok(json!({
            "launch": name,
            "result": read["result"],
            "conditions_after": context.machine.conditions(),
        }))
    }

    /// Runs the launches of a pass of part A, in turn. With `kept`, a launch already kept is read, and
    /// each other one is kept once done, with the conditions of the machine around it; past the time
    /// of the command, the next launch stops it.
    fn run_waits(
        &self,
        context: &Context,
        kept: Option<&Kept>,
        launches: &[Launch],
    ) -> Result<Vec<Value>, Stop> {
        let Some(kept) = kept else {
            return launches
                .iter()
                .map(|l| self.run_part(context, fields::WAITS, &l.name, &l.params))
                .collect();
        };
        let mut done = Vec::with_capacity(launches.len());
        // Read once, then after each piece: the reading after a piece is the one before the next.
        let mut before = context.machine.conditions();
        for (rank, launch) in launches.iter().enumerate() {
            let name = &launch.name;
            let identity = self.identity(context, &launch.params, &before)?;
            if let Some(piece) = kept.read(name, &identity)? {
                eprintln!("{name}: kept from a command before");
                done.push(piece);
                continue;
            }
            kept.stop_when_over(name, launches.len() - rank)?;
            eprintln!("{name}: piece {} of {}", rank + 1, launches.len());
            let mut piece = self.run_part(context, fields::WAITS, name, &launch.params)?;
            piece[pieces::NOT_AT_REST] =
                json!(context.not_at_rest_around(name, &before, &piece["conditions_after"]));
            let after = piece["conditions_after"].clone();
            piece["conditions_before"] = std::mem::replace(&mut before, after);
            piece["raw_folder"] = json!(context.raw.file_name().map(|f| f.to_string_lossy()));
            // Read again: a commit or a power that changed under the launch keeps no piece.
            let identity_after = self.identity(context, &launch.params, &before)?;
            if identity_after != identity {
                return Err(Stop::Failed(format!(
                    "its {} changed while the piece {name} ran: it is not kept",
                    pieces::differing(&identity, &identity_after).join(", ")
                )));
            }
            kept.keep(name, &identity, &piece)?;
            done.push(piece);
        }
        Ok(done)
    }

    /// What a kept piece must share with the measure that reads it: the commit, a trial or not,
    /// what the timed program was compiled for, the noise rule it reads, its settings, and the state
    /// of the machine that moves every delay: the system, and in `conditions`, the source of the
    /// power and the energy mode.
    fn identity(
        &self,
        context: &Context,
        params: &Value,
        conditions: &Value,
    ) -> Result<Value, Stop> {
        Ok(json!({
            "system": bench_runner::machine_facts()["os"],
            // The first line names the source; the next ones, the charge of the battery, which moves.
            "power": conditions["power"][0],
            "energy_mode": conditions["energy_mode"],
            "commit": bench_runner::git(&context.root, &["rev-parse", "HEAD"]).map_err(Stop::Failed)?,
            "trial": context.trial,
            "compiled": self.built.compiled,
            "noise_iqr_permille": bench_runner::noise_iqr_permille().map_err(Stop::Usage)?,
            "params": params,
        }))
    }

    /// The second pass of part A (`second_pass.rs`): under the load of the same class only
    /// (command 2), the one way chosen on the first pass `a` (the least cost among the ways whose
    /// budget of Q-W1 holds, the witnesses left out) runs again with `a_second_pass_waits` waits in
    /// every series, and Q-W1 is read on it. Under another load, or when no such way holds, no
    /// launch, and the result says why.
    fn second_pass(
        &self,
        context: &Context,
        s: &Settings,
        kept: Option<&Kept>,
        a: &[Value],
    ) -> Result<Value, Stop> {
        let first = rules::q_w1_by_class(s, &s.conductor_classes, a);
        let holding = rules::ways_holding_the_budget(&first, &s.conductor_classes);
        let runs = second_pass::runs_under(&s.load_classes);
        let way = rules::chosen_way(&holding).filter(|_| runs);
        let launched = match way {
            Some(way) => {
                if let Some(kept) = kept {
                    kept.pause_before_the_second_pass(way, a)?;
                }
                eprintln!("A, second pass: {} in {}", way.form, way.class);
                let launches = second_pass::launches(&s.a, &s.loads, way, s.a_second_pass_waits);
                self.run_waits(context, kept, &launches)?
            }
            None => Vec::new(),
        };
        let reading = match (runs, way) {
            (false, _) => {
                "not run: the second pass runs only under the load of the same class (every load thread in critical, command 2)"
            }
            (true, None) => {
                "no way but a witness is known to hold the budget on the first pass (missed, or not measured: see budget_by_form): no second pass"
            }
            (true, Some(_)) => "the way chosen on the first pass, read again on the second pass",
        };
        let classes: Vec<&str> = way.iter().map(|w| w.class.as_str()).collect();
        Ok(json!({
            "rule": "spec 380, the choices of the maintainer of 2026-12-21: every way runs the first pass; under the load of the same class only (every load thread in critical, command 2), the one way that becomes the default runs again, once, under every load, with waits_per_series waits in every series, relative deadline and grid alike, only those Q-W1 reads (a deadline or a grid step of 1 to 33 ms); that way is the least cost (the share of a core at the step rate, the highest of the loads the budget reads) among the ways whose budget of Q-W1 holds on the first pass (Q-W1, budget_by_form, holds), the witnesses left out (W2 and W4, that no other thread can wake, and the class unset); two costs in the noise (DEC-130; one value each, no spread published, so in the noise only when equal), the lower worst 99.9th percentile, then the lower worst 99th, then the earlier in the order asked; the series limit is lifted so that no series is cut short, and each deadline and each grid runs in a launch of its own, a grid for the least whole seconds that hold that many steps at its rate; Q-W1 is read again on the second pass alone",
            "waits_per_series": s.a_second_pass_waits,
            "runs_under_load_classes": second_pass::SAME_CLASS_LOAD,
            "ways_holding_the_budget": holding.iter().map(second_pass::Way::published).collect::<Vec<_>>(),
            "way": way.map(second_pass::Way::published),
            "reading": reading,
            "launches": launched,
            "questions": { "Q-W1": rules::q_w1_by_class(s, &classes, &launched) },
        }))
    }
}

/// The folder that holds the raw folder of each run of the bench, where the pieces are kept too.
fn raw_folders(context: &Context) -> Result<PathBuf, Stop> {
    let above = context.raw.parent().map(Path::to_path_buf);
    above.ok_or_else(|| Stop::Failed("the raw folder of the run has no folder above it".into()))
}

/// One line from the sleeper, which must be `word` (or anything when `word` is empty).
fn hear(from: &mut BufReader<ChildStdout>, word: &str) -> Result<String, Stop> {
    let mut line = String::new();
    from.read_line(&mut line)
        .map_err(|e| Stop::Failed(format!("the sleeper: {e}")))?;
    let line = line.trim().to_owned();
    if !word.is_empty() && line != word {
        return Err(Stop::Failed(format!(
            "the sleeper said '{line}', not '{word}'"
        )));
    }
    Ok(line)
}

fn tell(to: &mut ChildStdin, word: &str) -> Result<(), Stop> {
    writeln!(to, "{word}")
        .and_then(|()| to.flush())
        .map_err(|e| Stop::Failed(format!("the sleeper: {e}")))
}

/// Part C for one period: the sleeper started, counted from `start` to `stop`, watched by
/// `top` in between.
fn sleeper(context: &Context, s: &Settings, period_ns: u64) -> Result<Value, Stop> {
    let mut child = TIMED_BUILD
        .part_command(
            &context.root,
            fields::SLEEPER,
            &json!({ fields::PERIOD_NS: period_ns }),
        )
        .stdin(Stdio::piped())
        .stdout(Stdio::piped())
        .spawn()
        .map_err(|e| Stop::Failed(format!("the sleeper: {e}")))?;
    let watched = watch(context, s, period_ns, &mut child);
    // Ended in every case: a sleeper with no deadline never ends by itself.
    let _ = child.kill();
    let _ = child.wait();
    // Read once the sleeper is gone, so that the conditions do not see it as a measured program
    // still running.
    let mut watched = watched?;
    watched["conditions_after"] = context.machine.conditions();
    Ok(watched)
}

fn watch(
    context: &Context,
    s: &Settings,
    period_ns: u64,
    child: &mut Child,
) -> Result<Value, Stop> {
    let (Some(mut input), Some(output)) = (child.stdin.take(), child.stdout.take()) else {
        return Err(Stop::Failed("the sleeper has no pipes".into()));
    };
    let mut output = BufReader::new(output);
    hear(&mut output, fields::READY)?;
    std::thread::sleep(Duration::from_secs(s.c_settle_s));
    tell(&mut input, fields::START)?;
    hear(&mut output, fields::STARTED)?;
    let samples = s.c_seconds / s.c_top_interval_s + 1;
    let top = output_of(
        "top",
        Command::new("top").args([
            "-l",
            &samples.to_string(),
            "-s",
            &s.c_top_interval_s.to_string(),
            "-c",
            "e",
            "-pid",
            &child.id().to_string(),
            "-stats",
            TOP_STATS,
        ]),
    )
    .map_err(Stop::Failed)?;
    tell(&mut input, fields::STOP)?;
    let said = bench_runner::json_of("the sleeper", &hear(&mut output, "")?)?;
    let name = if period_ns == 0 {
        "c-none".to_owned()
    } else {
        format!("c-{period_ns}")
    };
    let top_file = context.raw.join(format!("{name}-top.txt"));
    std::fs::write(&top_file, &top).map_err(bench_runner::failed_on(&top_file))?;
    let seen = read_top(&top, child.id(), s.c_top_interval_s);
    Ok(json!({
        "launch": name,
        fields::PERIOD_NS: period_ns,
        fields::SLEEPER: said,
        "top": seen,
    }))
}

/// The columns asked of `top`; `read_top` reads them by these names.
const TOP_STATS: &str = "pid,cpu,csw,idlew,instrs,cycles";

/// `HH:MM:SS` in seconds of the day.
fn seconds_of_day(time: &str) -> Option<u64> {
    let parts: Vec<u64> = time
        .split(':')
        .map(|p| p.parse().ok())
        .collect::<Option<_>>()?;
    match parts[..] {
        [h, m, s] if h < 24 && m < 60 && s < 61 => {
            Some(h * bench_runner::SECONDS_PER_HOUR + m * bench_runner::SECONDS_PER_MINUTE + s)
        }
        _ => None,
    }
}

/// A count as `top` prints it: a number, perhaps with a unit (K, M, G: thousands, millions,
/// billions) and a `+` or `-` that marks a change since the last sample.
fn top_count(word: &str) -> Option<f64> {
    let word = word.trim_end_matches(['+', '-']);
    let (digits, scale) = match word.chars().last()? {
        'K' => (&word[..word.len() - 1], 1e3),
        'M' => (&word[..word.len() - 1], 1e6),
        'G' => (&word[..word.len() - 1], 1e9),
        _ => (word, 1.0),
    };
    digits.parse::<f64>().ok().map(|v| v * scale)
}

/// What `top` saw of the process `pid`: its samples, and per second, from the first sample to
/// the last, the context switches and the idle wakeups (counts since the process began, in
/// the absolute mode `-c e`).
fn read_top(text: &str, pid: u32, interval_s: u64) -> Value {
    let names: Vec<&str> = bench_runner::list_items(TOP_STATS).collect();
    let pid = pid.to_string();
    // Each sample: the clock line top printed before it (`2026/11/17 15:15:27`), in seconds of
    // the day, and the row of the process.
    let mut clock: Option<u64> = None;
    let mut times: Vec<Option<u64>> = Vec::new();
    let mut rows: Vec<Vec<Option<f64>>> = Vec::new();
    for line in text.lines() {
        let words: Vec<&str> = line.split_whitespace().collect();
        if let [date, time] = words[..]
            && date.len() == 10
            && date.chars().filter(|c| *c == '/').count() == 2
        {
            clock = seconds_of_day(time).or(clock);
        } else if words.first() == Some(&pid.as_str()) {
            times.push(clock);
            rows.push(words.iter().map(|w| top_count(w)).collect());
        }
    }
    let column = |name: &str| -> Vec<Option<f64>> {
        let k = names.iter().position(|n| *n == name).unwrap_or(usize::MAX);
        rows.iter().map(|r| r.get(k).copied().flatten()).collect()
    };
    // From the clock lines when both ends have one (to the second), from the interval asked
    // for otherwise (top's first interval runs longer than the others).
    let (span, span_from) = match (
        times.first().copied().flatten(),
        times.last().copied().flatten(),
    ) {
        (Some(first), Some(last)) if rows.len() > 1 => (
            (last + bench_runner::SECONDS_PER_DAY - first) % bench_runner::SECONDS_PER_DAY,
            "clock lines",
        ),
        _ => (rows.len().saturating_sub(1) as u64 * interval_s, "interval"),
    };
    let span = span as f64;
    let (csw, idlew) = (column("csw"), column("idlew"));
    let per_second = |values: &[Option<f64>]| -> Value {
        match (
            values.first().copied().flatten(),
            values.last().copied().flatten(),
        ) {
            (Some(first), Some(last)) if span > 0.0 => json!((last - first) / span),
            _ => Value::Null,
        }
    };
    json!({
        fields::SAMPLES: rows.len(),
        "span_seconds": span,
        "span_from": span_from,
        CONTEXT_SWITCHES_PER_SECOND: per_second(&csw),
        "idle_wakeups_per_second": per_second(&idlew),
        "cpu_percent": column("cpu"),
        "csw": csw,
        "idlew": idlew,
        "instrs": column("instrs"),
        "cycles": column("cycles"),
    })
}

impl Bench for PrepFrame {
    bench_runner::bench_identity! {
        variant_output: OUTPUT,
        programs: &[TIMED_PROGRAM],
    }

    fn settings(&mut self, _root: &Path, trial: bool) -> Result<Value, Stop> {
        let s = settings::read(trial)?;
        OUTPUT.name(&s.variant_parts());
        let written = TimedBuild::with_build_environment(s.written())?;
        self.settings = Some(s);
        Ok(written)
    }

    fn build(&mut self, context: &Context) -> Result<(), Stop> {
        self.built.build_at_machine_level(&TIMED_BUILD, context)
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let s = self.read_settings()?;
        let (mut a, mut b, mut c, mut d) = (Vec::new(), Value::Null, Vec::new(), Value::Null);
        let mut a_second_pass = Value::Null;
        let mut a_pieces = Value::Null;
        for part in &s.parts {
            match *part {
                "A" => {
                    let kept = match &s.a_resume {
                        Some(resume) => Some(Kept::open(raw_folders(context)?, resume)?),
                        None => None,
                    };
                    let kept = kept.as_ref();
                    let launches = pieces::first_pass(&s.a, &s.loads, kept.is_some());
                    a = self.run_waits(context, kept, &launches)?;
                    a_second_pass = self.second_pass(context, s, kept, &a)?;
                    if let Some(resume) = &s.a_resume {
                        let second = a_second_pass["launches"].as_array();
                        let every: Vec<&Value> =
                            a.iter().chain(second.into_iter().flatten()).collect();
                        a_pieces = pieces::published(resume, &every);
                    }
                }
                "B" => b = self.run_part(context, fields::WAKES, "b", &s.b)?,
                // The periods in an order drawn from the seed: the one with no deadline, which
                // every other is read against, is not always first.
                "C" => {
                    for k in SplitMix64::new(s.seed).order(s.c_periods_ns.len()) {
                        let period = s.c_periods_ns[k];
                        eprintln!("C: period {period} ns (0: no deadline)");
                        c.push(sleeper(context, s, period)?);
                    }
                }
                _ => d = self.run_part(context, fields::MEMORY, "d", &s.d)?,
            }
        }
        let questions = rules::read(s, &a, &b, &c, &d);
        let conductor_class = rules::conductor_class(s, &a);
        self.built.result_with(json!({
            "noise_rule": rules::noise_rule(),
            "questions": questions,
            "conductor_class": conductor_class,
            "a": a,
            "a_second_pass": a_second_pass,
            "a_pieces": a_pieces,
            "b": b,
            "c": c,
            "d": d,
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bench_runner::test_support::pinned_profile_mismatch;
    use bench_runner::{PINNED_RELEASE, machine_cpu};

    #[test]
    fn the_pinned_profile_is_the_one_of_the_timed_program() {
        let manifest = include_str!("../timed/Cargo.toml");
        assert_eq!(
            pinned_profile_mismatch(manifest, "release", &PINNED_RELEASE),
            None
        );
    }

    /// `level_checked_against_default` compares with the compiler's default level, while a level
    /// that never acted would leave the floor of `.cargo/config.toml`, which the build of the
    /// timed program also reads. The two are the same today; this fails the day the floor set
    /// for this host differs from the compiler's default, so that the check is then revised.
    #[test]
    fn the_floor_of_the_repository_is_the_compiler_s_default() {
        let config = include_str!("../../../.cargo/config.toml");
        let timed = Path::new(env!("CARGO_MANIFEST_DIR")).join("timed");
        let read = machine_cpu(&timed);
        assert!(read.is_ok(), "{read:?}");
        let Ok(read) = read else { return };
        let floor = bench_runner::floor_cpu(config, &read.host);
        assert!(floor.is_ok(), "{floor:?}");
        let Ok(Some(floor)) = floor else { return };
        // The two levels as the compiler describes them, whatever the processor that plays the test:
        // a virtual machine may hide features of the floor itself. An unknown level is only a
        // warning of the compiler, then read as its default: it must say nothing.
        let printed = |level: &[&str]| {
            let read_at = Command::new("rustc")
                .current_dir(&timed)
                .args(["--target", &read.host, "--print", "cfg"])
                .args(level)
                .output();
            assert!(
                read_at
                    .as_ref()
                    .is_ok_and(|read_at| read_at.status.success() && read_at.stderr.is_empty()),
                "{level:?}: {read_at:?}"
            );
            read_at.map(|read_at| read_at.stdout).unwrap_or_default()
        };
        let at_floor = format!("target-cpu={floor}");
        assert!(
            printed(&["-C", &at_floor]) == printed(&[]),
            "the floor {floor} of .cargo/config.toml for {} is not the compiler's default",
            read.host
        );
    }

    #[test]
    fn top_counts_are_read_with_their_marks_and_units() {
        assert_eq!(top_count("537"), Some(537.0));
        assert_eq!(top_count("716+"), Some(716.0));
        assert_eq!(top_count("12K"), Some(12_000.0));
        assert_eq!(top_count("3M-"), Some(3_000_000.0));
        assert_eq!(top_count("0.0"), Some(0.0));
        assert_eq!(top_count("abc"), None);
    }

    #[test]
    fn top_is_read_for_its_process_only() {
        let text = "Processes: 1\n2026/11/17 23:59:57\nPID %CPU CSW IDLEW INSTRS CYCLES\n\
                    42 0.0 100 5 10 20\n2026/11/17 23:59:59\nPID %CPU CSW IDLEW INSTRS CYCLES\n\
                    42 0.1 220+ 9+ 11 21\n420 9.9 9999 9999 1 1\n2026/11/18 00:00:01\n\
                    PID %CPU CSW IDLEW INSTRS CYCLES\n42 0.0 340+ 13+ 12 22\n";
        let seen = read_top(text, 42, 1);
        assert_eq!(seen["samples"], json!(3));
        assert_eq!(seen["span_from"], json!("clock lines"));
        assert_eq!(seen["context_switches_per_second"], json!(60.0));
        assert_eq!(seen["idle_wakeups_per_second"], json!(2.0));
        let no_clock = "PID %CPU CSW\n42 0.0 100\n42 0.0 160+\n";
        assert_eq!(
            read_top(no_clock, 42, 2)["context_switches_per_second"],
            json!(30.0)
        );
        assert_eq!(seconds_of_day("01:02:03"), Some(3723));
        assert_eq!(seconds_of_day("25:00:00"), None);
    }
}
