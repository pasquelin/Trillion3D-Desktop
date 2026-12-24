//! The command of the preparatory bench `prep-shaders-metal` (B-GPU-8 of the spec of the shaders
//! and pipelines): the chains to Metal whose tools are admitted, compared on the same Slang
//! sources (README.md of the bench).
//!
//! From the root of the repository:
//!
//! ```text
//! cargo run --locked --manifest-path bench/prep-shaders-metal/Cargo.toml --target-dir target/bench/prep-shaders-metal -- [--trial] [--output <file>]
//! ```
//!
//! The machine side (lock, refusals, pause, wait, conditions, result file) is `bench-runner`'s.
//! This command does what is the bench's own: it reads its settings (`settings.rs`, the table in
//! README.md); it finds the programs of the chains and reads their versions (`tools.rs`); then,
//! round after round, it compiles every case (a chain, a version of the Metal language, a level
//! of optimization, a probe) once, in an order drawn from the seed, each step a program launched
//! and timed alone
//! (`chains.rs`); it reads the AIR of each library once (`air.rs`) and the hash of its bytes at
//! every round. It links no crate of the engine and runs nothing on the GPU. Nothing is written
//! but the result: the folder of the compilations is removed at the end.
//!
//! The result keeps apart what is counted and what is timed: `exact` (functions refused, bytes,
//! instructions, layout) depends on the versions of the tools alone and holds on any machine;
//! `durations` holds on the machine of measure alone.

mod air;
mod chains;
mod probes;
mod settings;
mod tools;

use bench_runner::{Bench, Context, SplitMix64, Stop, fnv1a, noise_gap, spread};
use chains::{Chain, Optimization, Tool, Version};
use probes::{Probe, Reading};
use serde_json::{Map, Value, json};
use settings::Settings;
use std::collections::{BTreeMap, BTreeSet};
use std::fs;
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode};
use std::time::Instant;

/// The result file of a measure.
const OUTPUT: &str = bench_runner::result_file!("P3");

/// Fixed (structure): the programs this bench launches, as `ps` names them: one of them
/// already running stops a measure.
const PROGRAMS: [&str; 4] = ["slangc", "spirv-cross", "metal", "metallib"];

/// The folder of the sources of the probes, in the bench.
const SHADERS_FOLDER: &str = "shaders";

/// The folder of the compilations, under the raw folder of the run, removed at its end.
const WORK_FOLDER: &str = "work";

/// What the result says of the choice of the chain: none here (the maintainer's choice of
/// 2026-12-21, spec 324).
const NO_CHOICE: &str = "none: this bench compares the chains without the GPU and declares no \
     winner; line 235 (spec 332) measures their speed on the GPU, then chooses the chain \
     (the maintainer's choice of 2026-12-21)";

/// Fixed (math): the nanoseconds of a millisecond, as a float.
const NANOS_PER_MILLI: f64 = 1_000_000.0;

#[derive(Default)]
struct PrepShadersMetal {
    settings: Option<Settings>,
    tools: tools::Tools,
}

fn main() -> ExitCode {
    bench_runner::main(&mut PrepShadersMetal::default())
}

/// One case: a chain, a version, a level of optimization, a probe.
#[derive(Clone, Copy)]
struct Case {
    chain: &'static Chain,
    version: &'static Version,
    optimization: &'static Optimization,
    probe: &'static Probe,
}

impl Case {
    fn name(&self) -> String {
        format!(
            "{}-{}-{}-{}",
            self.chain.name, self.version.name, self.optimization.name, self.probe.name
        )
    }

    /// The steps that compile the case from `source` in `work`.
    fn steps(&self, tools: &tools::Tools, source: &Path, work: &Path) -> Vec<chains::Step> {
        chains::steps(
            tools,
            self.chain,
            self.version,
            self.optimization,
            self.probe,
            source,
            work,
        )
    }

    /// Whether `other` compiles the same probe for the same version at the same level: the two
    /// differ by their chains only.
    fn same_but_the_chain(&self, other: &Case) -> bool {
        self.version.name == other.version.name
            && self.optimization.name == other.optimization.name
            && self.probe.name == other.probe.name
    }
}

/// What the run keeps of one case.
#[derive(Default)]
struct Record {
    /// The time of the whole compilation at each round kept, in milliseconds.
    times: Vec<f64>,
    /// The time of each tool at each round kept (its steps summed), in milliseconds.
    tool_times: BTreeMap<Tool, Vec<f64>>,
    /// The hash of the bytes of the library at every round, warm-up included.
    library_hashes: BTreeSet<u64>,
    /// The compilations that gave a library, warm-up included.
    compilations: u64,
    /// The bytes of the library, at its first compilation.
    library_bytes: Option<u64>,
    /// The AIR read, at its first compilation.
    air: Option<Value>,
    /// The hash of the code of the AIR.
    code_hash: Option<u64>,
    /// The instructions of the entry points, summed; none when the library lacks one of them.
    entry_instructions: Option<u64>,
    /// The steps of a compilation, as lines.
    lines: Vec<String>,
    /// Why the case does not compile; no round after it.
    failure: Option<String>,
}

impl Record {
    /// Whether every compilation gave the same bytes; none when fewer than two compilations can
    /// tell, or when the case does not compile.
    fn same_bytes(&self) -> Option<bool> {
        (self.failure.is_none() && self.compilations > 1).then_some(self.library_hashes.len() == 1)
    }

    /// The case does not compile, for the reason `why`: what the rounds before kept of it is
    /// dropped, so that no count and no time of it is written.
    fn fail(&mut self, why: String) {
        *self = Self {
            lines: std::mem::take(&mut self.lines),
            failure: Some(why),
            ..Self::default()
        };
    }

    /// The bytes of the library when it holds every entry point: a library that lacks one is not
    /// compared by its bytes.
    fn whole_library_bytes(&self) -> Option<u64> {
        self.entry_instructions.and(self.library_bytes)
    }

    /// The entry points of `probe` the chain refused: those the library does not hold.
    fn refused(&self, probe: &Probe) -> Vec<&'static str> {
        probe
            .entries
            .iter()
            .map(|entry| entry.name)
            .filter(|name| {
                self.failure.is_some()
                    || self
                        .air
                        .as_ref()
                        .is_none_or(|air| air["entry_instructions"][name].is_null())
            })
            .collect()
    }
}

/// The time of the steps of one compilation, in milliseconds: the whole and each tool.
type Timed = (f64, BTreeMap<Tool, f64>);

/// The folders the result names by their short names, never by a path of the machine: the
/// sources of the probes ([`SHADERS_FOLDER`]) and the folder of the compilations
/// ([`WORK_FOLDER`]).
struct Shown {
    /// The folder of the sources, as a path of the machine writes it.
    shaders: String,
    /// The folder of the compilations, as a path of the machine writes it.
    work_root: String,
}

impl Shown {
    fn new(shaders: &Path, work_root: &Path) -> Self {
        Self {
            shaders: shaders.display().to_string(),
            work_root: work_root.display().to_string(),
        }
    }

    /// `text` with each folder named by its short name.
    fn text(&self, text: &str) -> String {
        text.replace(&self.shaders, SHADERS_FOLDER)
            .replace(&self.work_root, WORK_FOLDER)
    }

    /// The line of each of `steps`, run in `work`, each folder named by its short name.
    fn lines(&self, steps: &[chains::Step], work: &Path) -> Vec<String> {
        steps
            .iter()
            .map(|step| self.text(&chains::step_line(step, work)))
            .collect()
    }
}

/// Compiles `case` in `work`, emptied first: each step launched and timed alone. A failure names
/// the step by its line in `lines` ([`Shown::lines`]) and what it wrote on its error output, the
/// folders by their short names (`shown`).
fn compile(
    tools: &tools::Tools,
    case: &Case,
    source: &Path,
    work: &Path,
    shown: &Shown,
    lines: &[String],
) -> Result<Timed, String> {
    if work.exists() {
        fs::remove_dir_all(work).map_err(|e| shown.text(&format!("{}: {e}", work.display())))?;
    }
    fs::create_dir_all(work).map_err(|e| shown.text(&format!("{}: {e}", work.display())))?;
    let mut total = 0.0;
    let mut by_tool: BTreeMap<Tool, f64> = BTreeMap::new();
    for (step, line) in case.steps(tools, source, work).iter().zip(lines) {
        let mut command = Command::new(&step.program);
        command.args(&step.args).current_dir(work);
        let start = Instant::now();
        let run = bench_runner::output_of(line, &mut command);
        let elapsed = start.elapsed().as_nanos() as f64 / NANOS_PER_MILLI;
        run.map_err(|why| shown.text(&why))?;
        total += elapsed;
        *by_tool.entry(step.tool).or_default() += elapsed;
    }
    Ok((total, by_tool))
}

/// What the AIR of the library of `case` says, read by `metal-objdump -d`.
fn read_air(
    tools: &tools::Tools,
    case: &Case,
    library: &Path,
) -> Result<(Value, u64, Option<u64>), String> {
    let library_text = library.to_string_lossy();
    let printed = bench_runner::output_of(
        &tools.objdump.display().to_string(),
        &mut tools::command(&tools.objdump, &["-d", &library_text]),
    )?;
    let air = air::read(&printed);
    let mut entries = Map::new();
    let mut entry_total = Some(0);
    for entry in case.probe.entries {
        let count = air.functions.get(entry.name).copied();
        entry_total = entry_total.zip(count).map(|(total, count)| total + count);
        entries.insert(entry.name.to_owned(), json!(count));
    }
    let mut read = json!({
        "entry_instructions": entries,
        "all_instructions": air.functions.values().sum::<u64>(),
        "functions": air.functions.len(),
        "code_hash": format!("{:016x}", air.code_hash),
    });
    for reading in case.probe.readings {
        match reading {
            Reading::FunctionConstants => {
                read["function_constants"] = json!(air.function_constants);
            }
            Reading::TileRead => {
                read["tile_read"] = json!(air.tile_read);
            }
            Reading::TileFunction => {
                read["tile_function"] = json!(air.tile_function);
            }
            Reading::Layout => {
                let pointed = |space| -> Option<Vec<u64>> {
                    let entries = case.probe.entries.iter();
                    let bytes: Option<Vec<Vec<u64>>> = entries
                        .map(|entry| air.pointee_bytes(entry.name, space))
                        .collect();
                    bytes.map(|bytes| bytes.concat())
                };
                let (device, constant) = (pointed(air::DEVICE_SPACE), pointed(air::CONSTANT_SPACE));
                // Null when an argument is not read: nothing is said of a layout not seen.
                let scalar = |bytes: &Option<Vec<u64>>| {
                    bytes
                        .as_ref()
                        .map(|bytes| bytes.iter().all(|b| *b == probes::SCALAR_SHARED_BYTES))
                };
                read["layout"] = json!({
                    "scalar_bytes": probes::SCALAR_SHARED_BYTES,
                    "buffer_element_bytes": device,
                    "push_block_bytes": constant,
                    "buffer_scalar": scalar(&device),
                    "push_block_scalar": scalar(&constant),
                });
            }
        }
    }
    Ok((read, air.code_hash, entry_total))
}

/// The cases of the run, in the order of the settings.
fn cases(s: &Settings) -> Result<Vec<Case>, Stop> {
    let mut cases = Vec::new();
    for chain_name in &s.chains {
        let chain = chains::chain(chain_name)
            .ok_or_else(|| Stop::Failed(bench_runner::unknown("chain", chain_name)))?;
        for version_name in &s.versions {
            let version = chains::version(version_name)
                .ok_or_else(|| Stop::Failed(bench_runner::unknown("version", version_name)))?;
            for optimization_name in &s.optimizations {
                let optimization = chains::optimization(optimization_name).ok_or_else(|| {
                    Stop::Failed(bench_runner::unknown("optimization", optimization_name))
                })?;
                for probe_name in &s.probes {
                    let probe = probes::probe(probe_name)
                        .ok_or_else(|| Stop::Failed(bench_runner::unknown("probe", probe_name)))?;
                    cases.push(Case {
                        chain,
                        version,
                        optimization,
                        probe,
                    });
                }
            }
        }
    }
    Ok(cases)
}

/// `more` written after what names `case`.
fn named_case(case: &Case, more: Value) -> Value {
    let mut written = json!({
        "chain": case.chain.name,
        "version": case.version.name,
        "optimization": case.optimization.name,
        "probe": case.probe.name,
    });
    add(&mut written, more);
    written
}

/// The fields of the object `more` added to the object `written`.
fn add(written: &mut Value, more: Value) {
    if let (Value::Object(written), Value::Object(more)) = (written, more) {
        written.extend(more);
    }
}

/// What the run counts of one case.
fn exact_case(case: &Case, record: &Record) -> Value {
    named_case(
        case,
        json!({
            "compiles": record.failure.is_none(),
            "failure": record.failure,
            "refused_functions": record.refused(case.probe),
            "steps": record.lines,
            "library_bytes": record.library_bytes,
            "compilations": record.compilations,
            "library_bytes_same_every_round": record.same_bytes(),
            "distinct_libraries": record.library_hashes.len(),
            "air": record.air,
        }),
    )
}

/// What the run times of one case.
fn timed_case(case: &Case, record: &Record) -> Value {
    let tools: Map<String, Value> = record
        .tool_times
        .iter()
        .map(|(tool, times)| (tool.name().to_owned(), spread(times)))
        .collect();
    named_case(
        case,
        json!({ "compile_ms": spread(&record.times), "tool_ms": tools }),
    )
}

/// Every two chains on the same version, level and probe, by their places in `cases`.
fn pairs(cases: &[Case]) -> Vec<(usize, usize)> {
    let mut pairs = Vec::new();
    for (i, a) in cases.iter().enumerate() {
        for (j, b) in cases.iter().enumerate().skip(i + 1) {
            if a.same_but_the_chain(b) {
                pairs.push((i, j));
            }
        }
    }
    pairs
}

/// `more` written after what names the pair of `first` and `second`.
fn named_pair(first: &Case, second: &Case, more: Value) -> Value {
    let mut written = json!({
        "version": first.version.name,
        "optimization": first.optimization.name,
        "probe": first.probe.name,
        "first": first.chain.name,
        "second": second.chain.name,
    });
    add(&mut written, more);
    written
}

/// The counts of every two chains: whether the code of the AIR is the same, the instructions of
/// the entry points, the bytes of the library.
fn exact_comparisons(cases: &[Case], records: &[Record]) -> Vec<Value> {
    pairs(cases)
        .into_iter()
        .map(|(i, j)| {
            let (a, b) = (&records[i], &records[j]);
            named_pair(
                &cases[i],
                &cases[j],
                json!({
                    "same_air_code": a.code_hash.zip(b.code_hash).map(|(x, y)| x == y),
                    "entry_instructions": [a.entry_instructions, b.entry_instructions],
                    "library_bytes": [a.whole_library_bytes(), b.whole_library_bytes()],
                }),
            )
        })
        .collect()
}

/// The times of every two chains, by the noise rule. `spreads` holds the median and
/// interquartile range of each record.
fn timed_comparisons(cases: &[Case], spreads: &[(f64, f64)]) -> Vec<Value> {
    pairs(cases)
        .into_iter()
        .map(|(i, j)| {
            let gap = noise_gap(spreads[i], spreads[j], None);
            named_pair(
                &cases[i],
                &cases[j],
                json!({ "compile_time": gap.words("first faster", "second faster") }),
            )
        })
        .collect()
}

/// The places of the cases of each chain, version and level, every probe together, each group
/// written by `write` after what names it.
fn by_chain(cases: &[Case], write: impl Fn(&Chain, &[usize]) -> Value) -> Vec<Value> {
    // The number of a chain is its place in `CHAINS`, which the spec numbers in order.
    let mut by_key: BTreeMap<(u32, &str, &str), Vec<usize>> = BTreeMap::new();
    for (at, case) in cases.iter().enumerate() {
        by_key
            .entry((case.chain.number, case.version.name, case.optimization.name))
            .or_default()
            .push(at);
    }
    by_key
        .into_iter()
        .map(|((number, version, optimization), ats)| {
            let chain = cases[ats[0]].chain;
            let mut written = json!({
                "chain": chain.name,
                "number": number,
                "version": version,
                "optimization": optimization,
            });
            add(&mut written, write(chain, &ats));
            written
        })
        .collect()
}

/// What the run counts of each chain, every probe of each version and level taken together.
fn exact_chains(cases: &[Case], records: &[Record]) -> Vec<Value> {
    by_chain(cases, |chain, ats| {
        let reading = |key: &str| -> Value {
            ats.iter()
                .filter_map(|at| records[*at].air.as_ref().map(|air| &air[key]))
                .find(|v| !v.is_null())
                .cloned()
                .unwrap_or(Value::Null)
        };
        let sum = |of: &dyn Fn(&Record) -> Option<u64>| {
            ats.iter().map(|at| of(&records[*at])).sum::<Option<u64>>()
        };
        let refused: Vec<&str> = ats
            .iter()
            .flat_map(|at| records[*at].refused(cases[*at].probe))
            .collect();
        let same_bytes: Option<Vec<bool>> =
            ats.iter().map(|at| records[*at].same_bytes()).collect();
        let tile_function = reading("tile_function");
        json!({
            "said": chain.said,
            "compiles_every_probe": ats.iter().all(|at| records[*at].failure.is_none()),
            "refused_functions": refused,
            "library_bytes": sum(&Record::whole_library_bytes),
            "library_bytes_same_every_round": same_bytes.map(|same| same.iter().all(|s| *s)),
            "entry_instructions": sum(&|r| r.entry_instructions),
            "function_constants": reading("function_constants"),
            "layout": reading("layout"),
            "tile_read": reading("tile_read"),
            "tile_function": tile_function,
            "tile_function_why_not": (tile_function == Value::Bool(false))
                .then_some(chain.no_tile_function),
        })
    })
}

/// What the run times of each chain, every probe of each version and level taken together.
/// `spreads` holds the median and interquartile range of each record.
fn timed_chains(cases: &[Case], spreads: &[(f64, f64)]) -> Vec<Value> {
    by_chain(cases, |_, ats| {
        let medians: Option<f64> = ats
            .iter()
            .map(|at| {
                let (median, _) = spreads[*at];
                median.is_finite().then_some(median)
            })
            .sum();
        json!({ "sum_of_median_compile_ms": medians })
    })
}

/// What the run counts: no time in it.
fn exact(cases: &[Case], records: &[Record]) -> Value {
    let written: Vec<Value> = cases
        .iter()
        .zip(records)
        .map(|(case, record)| exact_case(case, record))
        .collect();
    json!({
        "holds_on": "any machine with the versions of `tools`: counts, never a time",
        "chains": exact_chains(cases, records),
        "comparisons": exact_comparisons(cases, records),
        "cases": written,
    })
}

/// What the run times.
fn durations(cases: &[Case], records: &[Record]) -> Value {
    let written: Vec<Value> = cases
        .iter()
        .zip(records)
        .map(|(case, record)| timed_case(case, record))
        .collect();
    // The median and interquartile range of each case, read from the spread it writes: the
    // times sorted once.
    let spreads: Vec<(f64, f64)> = written
        .iter()
        .map(|case| {
            bench_runner::written_median_iqr(&case["compile_ms"]).unwrap_or((f64::NAN, f64::NAN))
        })
        .collect();
    json!({
        "holds_on": "the machine of this result alone",
        "unit": "milliseconds of wall time per compilation, one program launched per step",
        "noise_rule": bench_runner::noise_rule_text(),
        "chains": timed_chains(cases, &spreads),
        "comparisons": timed_comparisons(cases, &spreads),
        "cases": written,
    })
}

/// What the spec names that this run does not measure, and why (DEC-142).
fn not_measured_here() -> Vec<Value> {
    vec![
        bench_runner::case_not_measured(
            "chain (4): Slang to DXIL by DXC, then the converter of Apple to a library of Metal",
            "waits for the question 7 of the spec of the shaders (DXC, its licence out of the \
             allowed list) and for the reading of the licence of the converter; declared not \
             measured, nothing concluded against it; a new run of this bench measures it once \
             admitted",
        ),
        bench_runner::case_not_measured(
            "speed on the GPU of each library",
            "measured at line 235 (spec 332), the maintainer's choice of 2026-12-21: once the \
             engine makes a pipeline, that line measures the speed of each admitted chain on the \
             GPU and chooses the chain; this bench compares the chains without the GPU and \
             declares none the winner",
        ),
        bench_runner::case_not_measured(
            "coverage of rust-gpu 0.11.0 (second part of B-GPU-8)",
            "waits for the question 5 of the spec of the shaders (a nightly toolchain)",
        ),
        bench_runner::case_not_measured(
            "time of the creation of a pipeline by the driver",
            "B-GPU-7 of the spec of the shaders measures it (bench/prep-gpu-pipelines); this \
             bench runs nothing on the GPU",
        ),
        bench_runner::machine_blocked_here(
            "hosts that are not macOS (the compiler of Metal for Windows)",
            "no such host here; the times of compilation are those of this machine only",
        ),
    ]
}

/// Compiles every case once per round, in an order drawn from the seed, under `work_root`. A case
/// whose chain fails is recorded so and leaves the rounds after it: the others go on. A library
/// written and not read stops the run: the fault may be of the reader, not of the chain.
fn compile_rounds(
    s: &Settings,
    tools: &tools::Tools,
    cases: &[Case],
    shaders: &Path,
    work_root: &Path,
) -> Result<Vec<Record>, Stop> {
    let shown = Shown::new(shaders, work_root);
    let mut records: Vec<Record> = cases.iter().map(|_| Record::default()).collect();
    let mut order: Vec<usize> = (0..cases.len()).collect();
    let mut draw = SplitMix64::labelled(s.seed, "order of the cases");
    for round in 0..s.rounds() {
        let kept = round >= s.warmup;
        draw.shuffle(&mut order);
        bench_runner::say!("round {} of {}", round + 1, s.rounds());
        for &at in &order {
            let case = &cases[at];
            let record = &mut records[at];
            if record.failure.is_some() {
                continue;
            }
            let source = shaders.join(case.probe.source_file());
            let work = work_root.join(case.name());
            if record.lines.is_empty() {
                record.lines = shown.lines(&case.steps(tools, &source, &work), &work);
            }
            let failure = compile_once(tools, case, &source, &work, &shown, record, kept)?;
            if let Some(why) = failure {
                record.fail(why);
            }
        }
    }
    Ok(records)
}

/// One compilation of `case`, kept in `record`: its library at every round, its AIR at the
/// first, its times when `kept`. Gives why the chain fails, if it does: a tool that fails, or
/// tools that end well and write no library.
fn compile_once(
    tools: &tools::Tools,
    case: &Case,
    source: &Path,
    work: &Path,
    shown: &Shown,
    record: &mut Record,
    kept: bool,
) -> Result<Option<String>, Stop> {
    let (total, by_tool) = match compile(tools, case, source, work, shown, &record.lines) {
        Ok(timed) => timed,
        Err(why) => return Ok(Some(why)),
    };
    let library = work.join(chains::LIBRARY_FILE);
    let bytes = match fs::read(&library) {
        Ok(bytes) => bytes,
        Err(e) => {
            let why = shown.text(&format!("{}: {e}", library.display()));
            return if e.kind() == ErrorKind::NotFound {
                Ok(Some(why))
            } else {
                Err(Stop::Failed(why))
            };
        }
    };
    record.compilations += 1;
    record
        .library_hashes
        .insert(fnv1a(bench_runner::FNV_OFFSET_BASIS, &bytes));
    if record.air.is_none() {
        record.library_bytes = Some(bytes.len() as u64);
        let (air, hash, entries) =
            read_air(tools, case, &library).map_err(|why| Stop::Failed(shown.text(&why)))?;
        record.air = Some(air);
        record.code_hash = Some(hash);
        record.entry_instructions = entries;
    }
    if kept {
        record.times.push(total);
        for (tool, ms) in by_tool {
            record.tool_times.entry(tool).or_default().push(ms);
        }
    }
    Ok(None)
}

impl PrepShadersMetal {
    fn read_settings(&self) -> Result<&Settings, Stop> {
        bench_runner::read_before(&self.settings, bench_runner::THE_SETTINGS)
    }
}

impl Bench for PrepShadersMetal {
    bench_runner::bench_identity! {
        default_output: OUTPUT,
        programs: &PROGRAMS,
    }

    fn settings(&mut self, _root: &Path, trial: bool) -> Result<Value, Stop> {
        let s = settings::read(trial)?;
        let written = s.written();
        self.settings = Some(s);
        Ok(written)
    }

    fn build(&mut self, _context: &Context) -> Result<(), Stop> {
        let s = self.read_settings()?;
        let spirv_cross = s
            .chains
            .iter()
            .any(|name| chains::chain(name).is_some_and(|c| c.route == chains::Route::SpirvCross));
        self.tools = tools::find(s, spirv_cross)?;
        Ok(())
    }

    fn run(&mut self, context: &Context) -> Result<Value, Stop> {
        let s = self.read_settings()?;
        let tools = &self.tools;
        let cases = cases(s)?;
        let shaders: PathBuf = Path::new(env!("CARGO_MANIFEST_DIR")).join(SHADERS_FOLDER);
        let work_root = context.raw.join(WORK_FOLDER);
        let records = compile_rounds(s, tools, &cases, &shaders, &work_root);
        if work_root.exists() {
            fs::remove_dir_all(&work_root)
                .map_err(|e| Stop::Failed(format!("{}: {e}", work_root.display())))?;
        }
        let records = records?;
        Ok(json!({
            "tools": tools.versions,
            "chain_chosen": NO_CHOICE,
            "exact": exact(&cases, &records),
            "durations": durations(&cases, &records),
            bench_runner::DESIGNED_NOT_MEASURED_HERE: not_measured_here(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use bench_runner::test_support::TestFolder;

    /// Every tool a step runs is a program that stops a measure when it already runs.
    #[test]
    fn every_tool_stops_a_measure_when_it_runs() {
        for tool in [Tool::Slangc, Tool::SpirvCross, Tool::Metal, Tool::Metallib] {
            assert!(PROGRAMS.contains(&tool.name()), "{}", tool.name());
        }
    }

    /// Two chains on the probe `material`, whose two entry points are compiled: the first holds
    /// both, the second lacks the fragment. One compilation of the first, two of the second.
    fn two_records() -> (Vec<Case>, Vec<Record>) {
        let cases = probes::probe("material")
            .into_iter()
            .flat_map(|probe| {
                chains::CHAINS.iter().take(2).map(move |chain| Case {
                    chain,
                    version: &chains::VERSIONS[0],
                    optimization: &chains::OPTIMIZATIONS[0],
                    probe,
                })
            })
            .collect();
        let record = |fragment: Option<u64>, compilations: u64| Record {
            times: vec![2.0; 3],
            tool_times: BTreeMap::from([(Tool::Slangc, vec![2.0; 3])]),
            library_hashes: BTreeSet::from([1]),
            compilations,
            library_bytes: Some(10),
            air: Some(json!({
                "entry_instructions": { "material_vertex": 4, "material_fragment": fragment },
            })),
            entry_instructions: fragment.map(|count| count + 4),
            ..Record::default()
        };
        (cases, vec![record(Some(5), 1), record(None, 2)])
    }

    /// An entry point the library lacks is named as refused, and no sum of instructions counts
    /// it as zero.
    #[test]
    fn a_function_the_library_lacks_is_refused() {
        let (cases, records) = two_records();
        let exact = exact(&cases, &records);
        assert_eq!(exact["chains"][0]["refused_functions"], json!([]));
        assert_eq!(exact["chains"][0]["entry_instructions"], json!(9));
        assert_eq!(
            exact["chains"][1]["refused_functions"],
            json!(["material_fragment"])
        );
        assert_eq!(exact["chains"][1]["entry_instructions"], Value::Null);
        assert_eq!(exact["chains"][0]["library_bytes"], json!(10));
        assert_eq!(exact["chains"][1]["library_bytes"], Value::Null);
        assert_eq!(
            exact["comparisons"][0]["library_bytes"],
            json!([10, Value::Null])
        );
    }

    /// A case that fails at a later round keeps nothing of the rounds before: no count, no time.
    #[test]
    fn a_late_failure_keeps_no_count_and_no_time() {
        let (cases, mut records) = two_records();
        records[0].fail("the tool stopped".to_owned());
        let exact = exact(&cases, &records);
        assert_eq!(exact["chains"][0]["library_bytes"], Value::Null);
        assert_eq!(exact["chains"][0]["entry_instructions"], Value::Null);
        assert_eq!(exact["cases"][0]["failure"], json!("the tool stopped"));
        let durations = durations(&cases, &records);
        assert_eq!(
            durations["chains"][0]["sum_of_median_compile_ms"],
            Value::Null
        );
        assert_eq!(
            durations["chains"][1]["sum_of_median_compile_ms"],
            json!(2.0)
        );
    }

    /// Tools that end well and write no library fail their case alone: the rounds end, and the
    /// failure names the file by its short name.
    #[cfg(unix)]
    #[test]
    fn a_library_not_written_fails_its_case_alone() {
        let folder = TestFolder::new("prep-shaders-metal-no-library");
        let done = PathBuf::from("/usr/bin/true");
        let tools = tools::Tools {
            slangc: done.clone(),
            metal: done.clone(),
            metallib: done,
            ..tools::Tools::default()
        };
        let records = rounds(&folder, &tools).unwrap_or_default();
        assert_eq!(records.len(), 2);
        for record in &records {
            let failure = record.failure.as_deref().unwrap_or_default();
            assert!(failure.starts_with("work/"), "{failure}");
            assert!(failure.contains(chains::LIBRARY_FILE), "{failure}");
        }
    }

    /// The rounds of a trial on the cases of [`two_records`], run by `tools` in `folder`, their
    /// sources in an empty folder of it.
    #[cfg(unix)]
    fn rounds(folder: &Path, tools: &tools::Tools) -> Result<Vec<Record>, Stop> {
        let shaders = folder.join(SHADERS_FOLDER);
        fs::create_dir_all(&shaders).map_err(|e| Stop::Failed(e.to_string()))?;
        let (cases, _) = two_records();
        let settings = settings::read(true)?;
        compile_rounds(
            &settings,
            tools,
            &cases,
            &shaders,
            &folder.join(WORK_FOLDER),
        )
    }

    /// A reader of the libraries that fails stops the run: no chain is said to refuse a function
    /// for it.
    #[cfg(unix)]
    #[test]
    fn a_reader_that_fails_stops_the_run() {
        let folder = TestFolder::new("prep-shaders-metal-reader");
        let tools = tools::Tools {
            // The chain of one step writes its library: `touch` makes a file of each argument.
            slangc: PathBuf::from("/usr/bin/touch"),
            objdump: PathBuf::from("/usr/bin/false"),
            ..tools::Tools::default()
        };
        let stopped = rounds(&folder, &tools);
        assert!(matches!(stopped, Err(Stop::Failed(_))));
    }

    /// One compilation says nothing of the bytes from one compilation to the next.
    #[test]
    fn one_compilation_says_nothing_of_the_same_bytes() {
        let (cases, records) = two_records();
        let exact = exact(&cases, &records);
        let same = |at: usize| exact["chains"][at]["library_bytes_same_every_round"].clone();
        assert_eq!(same(0), Value::Null);
        assert_eq!(same(1), json!(true));
    }

    /// The exact part holds no time: it is published from a machine whose times are no measure.
    #[test]
    fn the_exact_part_holds_no_time() {
        let (cases, records) = two_records();
        let exact = exact(&cases, &records).to_string();
        assert!(!exact.contains("_ms\""), "{exact}");
        assert!(!exact.contains("compile_time"), "{exact}");
        let durations = durations(&cases, &records).to_string();
        assert!(durations.contains("compile_ms\""), "{durations}");
    }

    /// A step that fails names the sources and the folder of the compilations by their short
    /// names, as the steps of the result do: never a path of the machine.
    #[cfg(unix)]
    #[test]
    fn a_failure_names_no_path_of_the_machine() {
        let folder = TestFolder::new("prep-shaders-metal-failure");
        let failing = PathBuf::from("/usr/bin/false");
        let tools = tools::Tools {
            slangc: failing.clone(),
            metal: failing.clone(),
            metallib: failing,
            ..tools::Tools::default()
        };
        let shaders = Path::new(env!("CARGO_MANIFEST_DIR")).join(SHADERS_FOLDER);
        let work_root = folder.join(WORK_FOLDER);
        let shown = Shown::new(&shaders, &work_root);
        let case = Case {
            chain: &chains::CHAINS[1],
            version: &chains::VERSIONS[0],
            optimization: &chains::OPTIMIZATIONS[0],
            probe: &probes::PROBES[0],
        };
        let source = shaders.join(case.probe.source_file());
        let work = work_root.join(case.name());
        let lines = shown.lines(&case.steps(&tools, &source, &work), &work);
        let failure = compile(&tools, &case, &source, &work, &shown, &lines).err();
        let failure = failure.unwrap_or_default();
        assert!(failure.contains("shaders/alu.slang"), "{failure}");
        assert!(!failure.contains(&shown.shaders), "{failure}");
        assert!(!failure.contains(&shown.work_root), "{failure}");
    }
}
