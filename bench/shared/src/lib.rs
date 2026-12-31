//! The machine side of a bench: everything a run does that does not depend on what the bench
//! measures.
//!
//! A bench implements [`Bench`] and calls [`main`] from its own binary. [`main`] then:
//!
//! 1. reads the command line (`[--trial] [--output <file>]`) and the settings, its own and the
//!    bench's ([`Bench::settings`]): a setting not understood stops the run before anything
//!    is built;
//! 2. finds the root of the repository from the bench's manifest, not from the current folder;
//! 3. takes the lock of the machine, one bench at a time, or refuses;
//! 4. refuses when the build-time tool runs, when one of the programs the bench measures runs
//!    already ([`Bench::programs`], left by an interrupted run), when a compiler or Cargo runs
//!    (unless `T3DD_BENCH_ALLOW_COMPILERS=1`; its own launchers excepted), or when the working
//!    tree has changes (a measure is taken on a commit, read here);
//! 5. builds the bench ([`Bench::build`]), pauses to let the chip cool, waits for a quiet
//!    machine (the total load of the other programs under a limit, or the longest wait spent),
//!    then checks the refusals of step 4 again;
//! 6. reads the conditions of the machine, runs the bench ([`Bench::run`], which may read them
//!    again between its parts through [`Machine::conditions`]), reads them again;
//! 7. reads the commit and the tree again, and the programs of step 4: the commit changed, the
//!    tree changed (out of a trial), or another bench or a measured program ran by the end, the
//!    result is set aside as a failure;
//! 8. writes one JSON, never over an existing file: machine, OS, commit, command, date,
//!    settings, whether the machine was at rest and why not, conditions before and after, and
//!    the bench's result, with the home directory and the user's name hidden.
//!
//! The same steps, but the build, the pause and the bench, are pieces of their own
//! ([`Session`], [`MachineSettings`]): the series of the build-time tool
//! (`dev.build_time.run_series`) takes them, and times its builds itself.
//!
//! A trial (`--trial`) proves that a bench runs; it is not a measure. It does not pause nor
//! wait, accepts a working tree with changes and a compiler running (its result lists them),
//! says `"trial": true`, and refuses to write under `bench/resultats/` but in
//! `bench/resultats/brut/`; without `--output`, it writes `trial.json` in the raw folder of
//! its run.
//!
//! Settings, each an environment variable, the same settings as `dev.bench.*` of the
//! build-time tool, with the same defaults ([`SETTINGS`]); unset, it takes its default; set but
//! not understood, the run stops (exit status 2):
//!
//! | Variable | Default | Meaning |
//! |----------|---------|---------|
//! | `T3DD_BENCH_LOAD_LIMIT_PERCENT` | `auto` | total load of the other programs under which the run starts, in percent of one core; `auto`: the rule on the levels of cores of the machine ([`load_limit_rule`]) |
//! | `T3DD_BENCH_WAIT_LIMIT_SECONDS` | 600 | longest wait for that |
//! | `T3DD_BENCH_POLL_SECONDS` | 10 | pause between two looks at the load (at least 1) |
//! | `T3DD_BENCH_COOLDOWN_SECONDS` | 60 | pause after the build, before the wait |
//! | `T3DD_BENCH_ALLOW_COMPILERS` | 0 | 1: a compiler or Cargo running does not stop a measure (DEC-103); written in the result |
//! | `T3DD_BENCH_COMPILERS` | `rustc,cargo,clippy-driver` | programs that stop a measure unless allowed |
//! | `T3DD_BENCH_TOOLS` | `xtask` | programs that always stop a run: another bench |
//! | `T3DD_BENCH_LISTED_PROCESSES` | 7 | busiest programs written in the conditions |
//! | `T3DD_BENCH_SAME_LEVEL_PERCENT` | 10 | how close, in percent, a value read for a core must be to the greatest of a level to be of it, at most [`MOST_SAME_LEVEL_PERCENT`], where the system gives a value for each core (Linux, Android): the levels the rule of the load limit reads |
//! | `T3DD_BENCH_CLOCK_STEP_CHANGES` | 1000 | changes of the clock read for its step ([`clock_step_ns`], [`clock_step_changes`]), [`LEAST_CLOCK_STEP_CHANGES`] to [`MOST_CLOCK_STEP_CHANGES`]; the benches that read it: [`CLOCK_STEP_CHANGES`]; never by a series |
//! | `T3DD_BENCH_NOISE_IQR_PERMILLE` | 2000 | the factor of the noise rule, in thousandths of the larger interquartile range ([`noise_iqrs`]), [`LEAST_NOISE_IQR_PERMILLE`] to [`MOST_NOISE_IQR_PERMILLE`]; read once by each process of a bench, never by a series |
//! | `T3DD_BENCH_THERMAL_PRESSURE_LIMIT` | 0 | highest thermal pressure level (0 nominal; on macOS `com.apple.system.thermalpressurelevel`, 0 to 4; on Linux and Android 1 when a thermal zone with a cooling device bound to one of its passive trip points reaches the lowest of them) a machine at rest may show before and after the run; a reading that failed (macOS, or Linux and Android when no temperature of such a zone reads) is not at rest; a pressure the system does not give (Windows and every other system, Linux or Android without such a zone) is said not read, and does not stop the run |
//!
//! Exit status, the one set of the tooling: 0 measured; 1 the bench failed, or its result was
//! set aside; 2 a command line or a setting not understood; 3 refused, the reason named in the
//! message ([`Reason`]), a load that cannot be read among them.

pub mod arguments;
mod busy_round;
mod cache_line;
mod cargo_configuration;
mod checked_build;
mod clock;
mod cpu;
mod date;
mod fnv;
mod launch;
mod load_limit;
mod mention;
mod noise;
mod params_reader;
// The frame of a bench that measures one crate on a head against its reference: two copies, two
// builds, the launches in turn, the control « A against A », the noise rule and the issues.
pub mod pair;
mod profile;
mod split_mix;
// The aids the tests of the benches share, behind two barriers: the option `test-support`, which
// only a `[dev-dependencies]` asks, and the debug assertions, which no build of a measure has.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub mod test_support;
mod thermal;
mod thread_class;
pub mod timing;
pub mod toml_document;
mod variables;
mod variant;

pub use busy_round::{MMIX_INCREMENT, MMIX_MULTIPLIER, ROUNDS_PER_LOOK, busy_rounds};
pub use cache_line::{
    CACHE_LINE_ELSEWHERE, CACHE_LINE_ON_MACOS, PAGE_READ_WITH, bytes_from, cache_line_by_sysctl,
    page_by_getconf,
};
pub use cargo_configuration::{
    CARGO_CONFIGURATION_DIRECTORY, CARGO_HOME_VARIABLE, CargoConfigurationFile,
    CargoConfigurationPlace, cargo_home, configuration_files, default_cargo_home,
};
pub use checked_build::{Built, CheckedBuild, Replays, printed_json};
pub use clock::{
    DEFAULT_CLOCK_STEP_CHANGES, LEAST_CLOCK_STEP_CHANGES, MOST_CLOCK_STEP_CHANGES, ONE_STEP_FACTOR,
    clock_step_ns, clock_step_or_refusal,
};
pub use cpu::{
    CpuLevel, PREPARATORY_CPU_LEVEL, check_no_debug_assertions, machine_cpu, named_level,
};
pub use date::{
    SECONDS_PER_DAY, SECONDS_PER_HOUR, SECONDS_PER_MINUTE, rfc3339_utc, utc_now, utc_stamp,
};
pub use fnv::{FNV_OFFSET_BASIS, fnv1a};
pub use launch::{
    DESCRIBE_OPTION, PART_OPTION, TimedLaunch, checked_program_exit, printed_launch, program_exit,
    program_exit_with,
};
pub use load_limit::{
    CoreLevels, DEFAULT_SAME_LEVEL_PERCENT, DERIVED, LEAST_LOAD_LIMIT_PERCENT, LoadLimit,
    MOST_SAME_LEVEL_PERCENT, ONE_CORE_PERCENT, WHOLE_PERCENT, load_limit_rule, machine_core_levels,
};
pub use mention::{is_separator, mention_length, plain_path};
pub use noise::{
    BELOW_THE_CLOCK, DEFAULT_NOISE_IQR_PERMILLE, DESIGNED_NOT_MEASURED_HERE, Gap, IN_THE_NOISE,
    LEAST_NOISE_IQR_PERMILLE, MOST_NOISE_IQR_PERMILLE, NOT_MEASURED, case_not_measured,
    machine_blocked_here, noise_gap, noise_gap_of_means, noise_iqrs, noise_rule_text,
    noise_rule_text_with_the_clock, noise_threshold,
};
pub use params_reader::{
    MILLIS_PER_SECOND, NANOS_PER_MICRO, NANOS_PER_MILLI, NANOS_PER_SECOND, PARAMS, ParamsReader,
    millis_to_nanos,
};
pub use profile::{
    GAME_RELEASE, PINNED_DEV, PINNED_GAME_RELEASE, PINNED_RELEASE, PINNED_RELEASE_STRIP,
    REPOSITORY_CARGO_CONFIG, back_to_root, cargo_line, config_args, floor_cpu,
    pinned_release_stripped, release_build_args, release_build_args_with, released_program,
    replay_in,
};
/// The JSON library of the results, for a caller that hands a result to [`Session::finish`].
pub use serde_json;
pub use split_mix::{SPLIT_MIX_STEP, SplitMix64, order_by, shuffle_by};
pub use thermal::notified_thermal_level;
pub use thread_class::{CLASS_NAMES, CLASS_NOT_READ, thread_class};
#[cfg(target_os = "macos")]
pub use thread_class::{class_name, thread_class_raw};
pub use variables::{
    BUILD_CHANGING_VARIABLES, BUILD_LOG_VARIABLES, BUILD_PLACING_VARIABLES,
    BUILD_SITUATING_VARIABLES, BUILD_VARIABLE_GROUPS, BUILD_VARIABLE_PREFIXES, C_BUILD_VARIABLES,
    GIT_REDIRECTING_VARIABLES, JOB_SHARING_VARIABLES, LEFT_OUT_BY_RUST_ONLY_BENCHES,
    SHELL_PLAIN_PUNCTUATION, VariableTest, changes_a_build, is_build_variable, situates_a_build,
    sort_environment,
};
pub use variant::{VariantOutput, chosen_part, list_text, short_lists, variant_name};

use mention::{last_escaped, next_mention};
use serde_json::{Map, Value, json};
use std::borrow::Cow;
use std::collections::{BTreeSet, HashMap, HashSet, VecDeque};
use std::fs::{self, File, OpenOptions, TryLockError};
use std::io::{Read as _, Seek as _, SeekFrom, Write as _};
use std::path::{Component, Path, PathBuf};
use std::process::{Child, Command, ExitCode, ExitStatus, Stdio};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};
use std::{env, thread};

/// What a run gives the bench.
pub struct Context {
    /// Root of the repository, found from the bench's manifest.
    pub root: PathBuf,
    /// Folder of the raw outputs of this run, under `bench/resultats/brut/`, ignored by git.
    pub raw: PathBuf,
    /// Whether this run is a trial, not a measure.
    pub trial: bool,
    /// The machine, to read its conditions between the parts of a run.
    pub machine: Machine,
    /// The settings of the machine side in force: a bench that judges a part of its run at
    /// rest judges it by them, never by a copy.
    pub settings: MachineSettings,
}

/// The part of a run that most benches judge at rest ([`Context::not_at_rest_around`]): one
/// launch of a measured program.
pub const THE_LAUNCH: &str = "the launch";

impl Context {
    /// Why the machine was not at rest around a part `what` of the run ([`THE_LAUNCH`]), from
    /// its conditions `before` and `after` it ([`Machine::conditions`]): the rule a run is
    /// judged by, with the limits in force for this run; empty when at rest. A thermal pressure
    /// the system does not give is not held against the machine.
    pub fn not_at_rest_around(&self, what: &str, before: &Value, after: &Value) -> Vec<String> {
        conditions_not_at_rest(
            self.trial,
            self.settings.load_limit_percent(),
            self.settings.thermal_pressure_limit(),
            what,
            &[("before", before), ("after", after)],
        )
    }
}

/// One bench: what it measures is its own; the machine side is [`main`]'s.
pub trait Bench {
    /// Name of the bench, its folder under `bench/`.
    fn name(&self) -> &'static str;
    /// Result file of a measure, relative to the root of the repository.
    fn default_output(&self) -> &'static str;
    /// Result file of the whole measure, with the defaults: [`Bench::default_output`] unless the
    /// settings choose the file. A measure of a part is refused under this name
    /// (`check_full_name`).
    fn full_output(&self) -> &'static str {
        self.default_output()
    }
    /// The command that launches the bench from the root of the repository, before its
    /// arguments: written in the result, to be replayed. The line of the tool, [`launch_line`]:
    /// a bench gives its own only to put words before it (variables, a command that bridles it),
    /// its line still built on [`launch_line`], which `dev.bench.check` holds it to.
    fn launch(&self) -> String {
        launch_line(self.name())
    }
    /// The folder of the bench's manifest (`env!("CARGO_MANIFEST_DIR")`): the root of the
    /// repository is the one that holds it.
    fn manifest_dir(&self) -> &'static str;
    /// The names of the programs the bench runs and measures, as `ps` shows them: one of them
    /// running before the run (left by an interrupted run) makes it refuse, and one running
    /// after it sets its result aside.
    fn programs(&self) -> &'static [&'static str];
    /// Reads and checks the bench's own settings, before the lock and the build; returns them
    /// as the result writes them.
    fn settings(&mut self, root: &Path, trial: bool) -> Result<Value, Stop>;
    /// Builds what the bench runs. A compiler may run here: the machine is not measured yet.
    fn build(&mut self, context: &Context) -> Result<(), Stop>;
    /// Runs the measure, and returns its result.
    fn run(&mut self, context: &Context) -> Result<Value, Stop>;
}

/// The methods of an `impl Bench` that only name the bench, written once: [`Bench::name`], the
/// name of the package of the crate that writes the macro (`env!("CARGO_PKG_NAME")`, which
/// `bench_runner::main` holds to the name of its program and `dev.bench.check` to its folder),
/// [`Bench::programs`] (`programs`), [`Bench::manifest_dir`], the folder of that manifest
/// (`env!("CARGO_MANIFEST_DIR")`), both read where the macro is expanded, which a function of this
/// crate could not read, and [`Bench::default_output`] when its file does not depend on the
/// settings read (`default_output`, optional: a bench whose file the settings choose writes that
/// method itself, or gives its [`VariantOutput`] as `variant_output`, which names
/// [`Bench::full_output`] too).
#[macro_export]
macro_rules! bench_identity {
    (variant_output: $output:expr, programs: $programs:expr $(,)?) => {
        $crate::bench_identity! {
            default_output: $output.get(),
            programs: $programs,
        }

        fn full_output(&self) -> &'static str {
            $output.published()
        }
    };
    ($(default_output: $output:expr,)? programs: $programs:expr $(,)?) => {
        fn name(&self) -> &'static str {
            env!("CARGO_PKG_NAME")
        }

        $(
            fn default_output(&self) -> &'static str {
                $output
            }
        )?

        fn manifest_dir(&self) -> &'static str {
            env!("CARGO_MANIFEST_DIR")
        }

        fn programs(&self) -> &'static [&'static str] {
            $programs
        }
    };
}

/// The words that follow Cargo when `dev.bench.run` launches the bench `name` from the root of
/// the repository, before the words of the bench: its project (`bench/<name>`), the versions of
/// its lock file and never others (`--locked`), into its own build folder
/// ([`BENCH_TARGET`]`/<name>`). The one writing of that launch: the tool runs these words, and
/// [`launch_line`] writes them for the bench's result.
pub fn launch_words(name: &str) -> Vec<String> {
    vec![
        "run".to_owned(),
        "--locked".to_owned(),
        "--manifest-path".to_owned(),
        format!("{BENCH_FOLDER}/{name}/Cargo.toml"),
        "--target-dir".to_owned(),
        format!("{BENCH_TARGET}/{name}"),
        "--".to_owned(),
    ]
}

/// The launch of the bench `name` as a line ([`launch_words`] after Cargo), as its result writes
/// it ([`Bench::launch`]).
pub fn launch_line(name: &str) -> String {
    format!("{CARGO} {}", launch_words(name).join(" "))
}

/// Fixed (format): the bytes of the word of four bytes the benches of `t3dd_gpu` fill and copy: a
/// band fills one, and a copy of buffer holds whole ones (`FILL_ALIGN` of `t3dd_gpu`, which a test of
/// `bench/timed-gpu` holds equal to this one, against the crate of the current tree); the
/// command, which never links the crate, checks its settings with it.
pub const WORD_BYTES: u64 = 4;

/// Fixed (structure): the folder of the benches, under the root of the repository: the one of
/// the tooling.
pub const BENCH_FOLDER: &str = "bench";

/// Fixed (structure): the folder where each bench builds, under the root of the repository
/// (`target/bench/<name>`).
pub const BENCH_TARGET: &str = "target/bench";

/// Fixed (structure): the program that builds and runs a bench, and every build of the benches.
pub const CARGO: &str = "cargo";

/// Why a run stopped, and its exit status.
#[derive(Debug)]
pub enum Stop {
    /// 2: a command line or a setting not understood.
    Usage(String),
    /// 3: the run refuses to start or to go on; the message names its [`Reason`].
    Refused(String),
    /// 3: refused, the load of the machine cannot be read ([`Reason::LoadUnreadable`]).
    Load(String),
    /// 1: the bench failed.
    Failed(String),
}

/// Fixed (format): the exit status of a run that failed, or whose result was set aside, the
/// one set of the tooling (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/ §3.12.1).
pub const EXIT_FAILED: u8 = 1;
/// Fixed (format): the exit status of a command line or a setting not understood.
pub const EXIT_USAGE: u8 = 2;
/// Fixed (format): the exit status of a run refused.
pub const EXIT_REFUSED: u8 = 3;

impl Stop {
    /// The exit status of the process for this stop.
    pub fn code(&self) -> u8 {
        match self {
            Stop::Failed(_) => EXIT_FAILED,
            Stop::Usage(_) => EXIT_USAGE,
            Stop::Refused(_) | Stop::Load(_) => EXIT_REFUSED,
        }
    }

    /// What stopped the run.
    pub fn message(&self) -> &str {
        match self {
            Stop::Usage(m) | Stop::Refused(m) | Stop::Load(m) | Stop::Failed(m) => m,
        }
    }

    /// The same stop, its message told `note` too (after `; `), before the [`Reason`] that ends
    /// a refusal: the reason stays at the end, where a caller reads it.
    pub fn told(self, note: &str) -> Stop {
        let add = |mut message: String| {
            let at = message
                .strip_suffix(')')
                .and_then(|head| head.rsplit_once(" ("))
                .filter(|(_, named)| Reason::ALL.iter().any(|reason| reason.name() == *named))
                .map_or(message.len(), |(before, _)| before.len());
            message.insert_str(at, &format!("; {note}"));
            message
        };
        match self {
            Stop::Usage(m) => Stop::Usage(add(m)),
            Stop::Refused(m) => Stop::Refused(add(m)),
            Stop::Load(m) => Stop::Load(add(m)),
            Stop::Failed(m) => Stop::Failed(add(m)),
        }
    }
}

/// Writes [`Reason`] and its list [`Reason::ALL`] from one list of variants: a reason added
/// is in the list, by construction.
macro_rules! reasons {
    ($($(#[$doc:meta])* $variant:ident => $name:literal,)*) => {
        /// The reasons of a refusal (exit status 3), named at the end of its message, as the
        /// codes of the tooling name them (`details.reason`).
        #[derive(Debug, Clone, Copy, PartialEq, Eq)]
        pub enum Reason {
            $($(#[$doc])* $variant,)*
        }

        impl Reason {
            /// Every reason.
            pub const ALL: &'static [Reason] = &[$(Reason::$variant,)*];

            /// The name of the reason, at the end of the message of a refusal.
            pub fn name(self) -> &'static str {
                match self {
                    $(Reason::$variant => $name,)*
                }
            }
        }
    };
}

reasons! {
    /// Another bench holds the lock of the machine, or runs.
    MachineLocked => "machine_locked",
    /// A compiler or Cargo runs, and a measure is not allowed beside it.
    CompilerRunning => "compiler_running",
    /// The working tree has changes, and a measure is taken on a commit.
    TreeChanged => "tree_changed",
    /// The result file exists already: nothing is written over it.
    ResultExists => "result_exists",
    /// A trial would be written among the results of the measures, where it would be taken
    /// for one.
    TrialInResults => "trial_in_results",
    /// The folder of the results is one git sees: a result there would be copied into the
    /// next measure of the build time.
    ResultsDirSeenByGit => "results_dir_seen_by_git",
    /// The load of the machine cannot be read: a wait that cannot read it would let any
    /// load pass.
    LoadUnreadable => "load_unreadable",
    /// Another measure of the build time holds the same build directory.
    BuildDirectoryInUse => "build_directory_in_use",
}

/// A refusal for `reason`, its message ending with it.
pub fn refused(reason: Reason, mut message: String) -> Stop {
    message.push_str(" (");
    message.push_str(reason.name());
    message.push(')');
    Stop::Refused(message)
}

/// The name of the lock of the machine, in the system's temporary folder ([`machine_lock`]).
const MACHINE_LOCK_NAME: &str = "t3dd-bench.flock";

/// The lock of the machine, shared by every bench of this library and by the series of the
/// build-time tool: a file locked by the system (`File::try_lock`), released when the process
/// ends, however it ends, named `t3dd-bench.flock` in the temporary folder the system
/// gives (`std::env::temp_dir()`: `TMPDIR` on Unix, and on macOS, when it is unset, the
/// folder the system then gives the user, the one a session has in `TMPDIR`; the user's temporary
/// folder on Windows), on every system alike. Its name is fixed, not a setting: two benches given different
/// paths would not exclude each other. Two runs share it when they see the same temporary
/// folder: those of one user, `TMPDIR` left as the system sets it.
pub fn machine_lock() -> PathBuf {
    env::temp_dir().join(MACHINE_LOCK_NAME)
}

/// Identifier and version of the result a run writes ([`Session::finish`]). A program that
/// reads a result checks it.
pub const RESULT_FORMAT: &str = "t3dd.bench-run.v1";

/// The results of the benches, relative to the root of the repository.
pub const RESULTS: &str = "bench/resultats";
/// Their raw outputs, under [`RESULTS`], ignored by git: the raw folder of a run is
/// `<RESULTS>/<RAW>/<name of the bench>/<date of the run>`.
pub const RAW: &str = "brut";
/// The result of a trial given no `--output`, in the raw folder of its run.
pub const TRIAL_OUTPUT: &str = "trial.json";
/// Where a result set aside goes, in the raw folder of its run.
const FAILED_OUTPUT: &str = "failed.json";
/// Where a result that could not be written is kept, in the raw folder of its run.
const UNWRITTEN_OUTPUT: &str = "unwritten.json";
/// Setting bound (dev.bench.poll_seconds): the shortest pause between two looks at the load,
/// [`POLL`]: a pause of none would spin. The build-time tool reads it as the least of the same
/// setting.
pub const LEAST_POLL_SECONDS: u64 = 1;
/// Setting bound (dev.bench.listed_processes): the fewest busiest programs written in the
/// conditions, [`LISTED`]: none, a result that lists no program. The build-time tool reads it
/// as the least of the same setting.
pub const LEAST_LISTED_PROCESSES: u64 = 0;
/// Setting bound (dev.bench.thermal_pressure_limit): the highest limit of the thermal pressure,
/// [`THERMAL_LIMIT`]: the highest level a system the benches read gives, 4 on macOS (critical;
/// Linux and Android give 1 at most), so that a higher limit would admit nothing more. The
/// build-time tool reads it as the most of the same setting.
pub const MOST_THERMAL_PRESSURE_LIMIT: u64 = 4;

/// A setting of the machine side: the variable a bench sets it by, its key among the settings
/// of the build-time tool (`dev.bench.<key>`), the same setting, and its default, written once
/// here for both.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct SettingName {
    /// The environment variable a bench reads.
    pub variable: &'static str,
    /// The key of the setting of the tool, under `dev.bench`.
    pub key: &'static str,
    /// The default.
    pub default: MachineDefault,
}

/// The default of a setting of the machine side: a whole number, read from its constant, or a
/// text, as its variable holds it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum MachineDefault {
    /// A whole number, which its variable holds in decimal.
    Whole(u64),
    /// A text, as its variable holds it.
    Text(&'static str),
}

impl MachineDefault {
    /// The default as its variable would hold it.
    pub fn written(self) -> String {
        match self {
            Self::Whole(value) => value.to_string(),
            Self::Text(text) => text.to_owned(),
        }
    }
}

/// Setting default (dev.bench.wait_limit_seconds): the longest wait for a quiet machine, ten
/// minutes. A night of measures is not held up by one program that never stops; the result says
/// how busy the machine was.
pub const DEFAULT_WAIT_LIMIT_SECONDS: u64 = 600;
/// Setting default (dev.bench.poll_seconds): the pause between two looks at the load while
/// waiting: a look every ten seconds sees a quiet machine soon enough for a wait of minutes, and
/// the looks take nothing from it.
pub const DEFAULT_POLL_SECONDS: u64 = 10;
/// Setting default (dev.bench.cooldown_seconds): the pause for the chip to cool after the builds
/// of a bench, before the wait, one minute.
pub const DEFAULT_COOLDOWN_SECONDS: u64 = 60;
/// Setting default (dev.bench.listed_processes): the busiest programs written in the
/// conditions, enough to name what kept the machine busy.
pub const DEFAULT_LISTED_PROCESSES: u64 = 7;
/// Setting default (dev.bench.thermal_pressure_limit): the highest thermal pressure level of a
/// machine at rest, nominal, a machine not held back by its heat.
pub const DEFAULT_THERMAL_PRESSURE_LIMIT: u64 = 0;

/// The load limit ([`LoadLimit`]): by default the rule on the levels of cores of the machine.
pub const LOAD_LIMIT: SettingName = SettingName {
    variable: "T3DD_BENCH_LOAD_LIMIT_PERCENT",
    key: "load_limit_percent",
    default: MachineDefault::Text(DERIVED),
};
/// The longest wait for a quiet machine ([`DEFAULT_WAIT_LIMIT_SECONDS`] by default).
pub const WAIT_LIMIT: SettingName = SettingName {
    variable: "T3DD_BENCH_WAIT_LIMIT_SECONDS",
    key: "wait_limit_seconds",
    default: MachineDefault::Whole(DEFAULT_WAIT_LIMIT_SECONDS),
};
/// The pause between two looks at the load while waiting.
pub const POLL: SettingName = SettingName {
    variable: "T3DD_BENCH_POLL_SECONDS",
    key: "poll_seconds",
    default: MachineDefault::Whole(DEFAULT_POLL_SECONDS),
};
/// The pause for the chip to cool after the builds of a bench, before the wait.
pub const COOLDOWN: SettingName = SettingName {
    variable: "T3DD_BENCH_COOLDOWN_SECONDS",
    key: "cooldown_seconds",
    default: MachineDefault::Whole(DEFAULT_COOLDOWN_SECONDS),
};
/// Whether a compiler running is allowed beside a measure: [`ALLOWED`] or not, by default.
pub const ALLOW_COMPILERS: SettingName = SettingName {
    variable: "T3DD_BENCH_ALLOW_COMPILERS",
    key: "allow_compilers",
    default: MachineDefault::Text(NOT_ALLOWED),
};
/// The programs that compile when one builds: the compiler, Cargo that drives it, and the
/// driver of clippy, which compiles too.
pub const COMPILERS: SettingName = SettingName {
    variable: "T3DD_BENCH_COMPILERS",
    key: "compilers",
    default: MachineDefault::Text("rustc,cargo,clippy-driver"),
};
/// The programs that are another bench: by default the build-time tool run by hand, which
/// takes no lock of this library.
pub const TOOLS: SettingName = SettingName {
    variable: "T3DD_BENCH_TOOLS",
    key: "tools",
    default: MachineDefault::Text("xtask"),
};
/// The busiest programs written in the conditions.
pub const LISTED: SettingName = SettingName {
    variable: "T3DD_BENCH_LISTED_PROCESSES",
    key: "listed_processes",
    default: MachineDefault::Whole(DEFAULT_LISTED_PROCESSES),
};
/// The highest thermal pressure level of a machine at rest, nominal by default
/// ([`DEFAULT_THERMAL_PRESSURE_LIMIT`]; on macOS `com.apple.system.thermalpressurelevel`, 0 to
/// 4; on Linux and Android 1 when a thermal zone with a cooling device bound to one of its passive
/// trip points reaches the lowest of them). A level above the setting is not at rest, and so
/// is a reading that failed (on macOS, or on Linux and Android when no temperature of such a
/// zone reads); a pressure the system does not give (Windows and every other system, Linux or
/// Android without such a zone) is said not read, and does not count.
pub const THERMAL_LIMIT: SettingName = SettingName {
    variable: "T3DD_BENCH_THERMAL_PRESSURE_LIMIT",
    key: "thermal_pressure_limit",
    default: MachineDefault::Whole(DEFAULT_THERMAL_PRESSURE_LIMIT),
};

/// How close, in percent, a value read for a core must be to the greatest of a level to be of
/// that level, where the system gives a value for each core rather than its level
/// ([`DEFAULT_SAME_LEVEL_PERCENT`] by default): the levels the load limit is derived from.
pub const SAME_LEVEL: SettingName = SettingName {
    variable: "T3DD_BENCH_SAME_LEVEL_PERCENT",
    key: "same_level_percent",
    default: MachineDefault::Whole(DEFAULT_SAME_LEVEL_PERCENT),
};
/// The changes of the clock a bench reads for the step of its clock ([`clock_step_ns`],
/// [`DEFAULT_CLOCK_STEP_CHANGES`] by default), in every process of a run: read by
/// the measured programs of `prep-memoire`, `prep-pistes` and `prep-temps-rationnel`, by the
/// probe of the benches of the commands, and as the default of their own count, within the same
/// bounds, by `prep-frame-attente` and `prep-reglages-lecture` ([`own_clock_step_changes`]).
/// Never read by a series, which reads no step.
pub const CLOCK_STEP_CHANGES: SettingName = SettingName {
    variable: "T3DD_BENCH_CLOCK_STEP_CHANGES",
    key: "clock_step_changes",
    default: MachineDefault::Whole(DEFAULT_CLOCK_STEP_CHANGES),
};
/// The factor of the noise rule, in thousandths of the larger interquartile range
/// ([`noise_iqrs`], [`DEFAULT_NOISE_IQR_PERMILLE`] by default): read once by each process of a
/// bench, never by a series, which gives no verdict of the rule.
pub const NOISE_IQR: SettingName = SettingName {
    variable: "T3DD_BENCH_NOISE_IQR_PERMILLE",
    key: "noise_iqr_permille",
    default: MachineDefault::Whole(DEFAULT_NOISE_IQR_PERMILLE),
};

/// The default of the whole-number setting `setting`, read in a constant: a setting whose
/// default is a text does not compile where it is read as a whole number. The one reading of a
/// whole default, for the benches and for the build-time tool.
pub const fn whole_default(setting: SettingName) -> u64 {
    match setting.default {
        MachineDefault::Whole(value) => value,
        MachineDefault::Text(_) => {
            panic!("a whole-number setting of the machine side has a whole number for default")
        }
    }
}

/// The default of the setting `setting` written as a text, read in a constant: a setting whose
/// default is a whole number does not compile where it is read as a text. The one reading of a
/// text default, for the build-time tool.
pub const fn text_default(setting: SettingName) -> &'static str {
    match setting.default {
        MachineDefault::Text(text) => text,
        MachineDefault::Whole(_) => {
            panic!("a setting of the machine side written as a text has a text for default")
        }
    }
}

/// Every setting of the machine side.
pub const SETTINGS: &[SettingName] = &[
    LOAD_LIMIT,
    WAIT_LIMIT,
    POLL,
    COOLDOWN,
    ALLOW_COMPILERS,
    COMPILERS,
    TOOLS,
    LISTED,
    THERMAL_LIMIT,
    SAME_LEVEL,
    CLOCK_STEP_CHANGES,
    NOISE_IQR,
];

/// The changes of the clock a bench reads for its step: the setting [`CLOCK_STEP_CHANGES`], from
/// the variable the process inherits from its run, or its default. For a process a bench runs,
/// which has no [`Context`]; a value its variable holds wrongly is said, never replaced.
pub fn clock_step_changes() -> Result<u64, String> {
    clock_step_changes_in(&setting_text).map_err(|stop| stop.message().to_owned())
}

/// The setting [`CLOCK_STEP_CHANGES`] that `lookup` gives, or its default, within its bounds:
/// the one reading of the run ([`MachineSettings`]) and of its processes.
fn clock_step_changes_in(lookup: Lookup) -> Result<u64, Stop> {
    clock_changes_named(
        lookup,
        CLOCK_STEP_CHANGES.variable,
        DEFAULT_CLOCK_STEP_CHANGES,
    )
}

/// The changes of the clock a bench that keeps its own count reads for its step: the variable
/// `variable` that `lookup` gives, or by default the setting [`CLOCK_STEP_CHANGES`], within the
/// bounds of that setting ([`LEAST_CLOCK_STEP_CHANGES`] to [`MOST_CLOCK_STEP_CHANGES`]). A value
/// out of them is refused by the name `variable`, as a usage error, when the bench reads its
/// settings.
pub fn own_clock_step_changes(variable: &str, lookup: Lookup) -> Result<u64, Stop> {
    clock_changes_named(lookup, variable, clock_step_changes_in(lookup)?)
}

/// The changes of the clock the variable `name` gives, or `default`, within the bounds of
/// [`CLOCK_STEP_CHANGES`]: the one place they are applied.
fn clock_changes_named(lookup: Lookup, name: &str, default: u64) -> Result<u64, Stop> {
    bounded_whole_in(
        lookup,
        name,
        default,
        LEAST_CLOCK_STEP_CHANGES,
        MOST_CLOCK_STEP_CHANGES,
    )
}

/// The factor of the noise rule in thousandths: the setting [`NOISE_IQR`], from the variable
/// the process holds, or its default, read once by the process, so that every verdict it gives
/// reads one value; a value its variable holds wrongly is said, never replaced.
pub fn noise_iqr_permille() -> Result<u64, String> {
    static READ: OnceLock<Result<u64, String>> = OnceLock::new();
    READ.get_or_init(|| {
        noise_iqr_permille_in(&setting_text).map_err(|stop| stop.message().to_owned())
    })
    .clone()
}

/// The setting [`NOISE_IQR`] that `lookup` gives, or its default, within its bounds: the one
/// reading of the run ([`MachineSettings`]) and of its processes.
fn noise_iqr_permille_in(lookup: Lookup) -> Result<u64, Stop> {
    bounded_whole_in(
        lookup,
        NOISE_IQR.variable,
        DEFAULT_NOISE_IQR_PERMILLE,
        LEAST_NOISE_IQR_PERMILLE,
        MOST_NOISE_IQR_PERMILLE,
    )
}

/// The value of [`ALLOW_COMPILERS`] that allows them.
pub const ALLOWED: &str = "1";
/// The value of [`ALLOW_COMPILERS`] that does not allow them, its default.
pub const NOT_ALLOWED: &str = "0";

/// What follows the name of a bench at the head of the line [`main`] says of it,
/// `<name>: <message>`: how a tool that runs the bench finds that line among the others.
pub const AFTER_THE_NAME: &str = ": ";

/// Writes a line of progress on the error output, `<package>: <text>` ([`AFTER_THE_NAME`]), the
/// package whose crate writes the macro naming itself (`env!("CARGO_PKG_NAME")`) and `text`
/// written as `format!` writes it: the one writing of the head of such a line, for a bench and
/// for the programs it measures.
#[macro_export]
macro_rules! say {
    ($($text:tt)+) => {
        eprintln!(
            "{}{}{}",
            env!("CARGO_PKG_NAME"),
            $crate::AFTER_THE_NAME,
            format_args!($($text)+)
        )
    };
}

/// The option of a bench that makes its run a trial.
pub const TRIAL_OPTION: &str = "--trial";

/// The option of a bench that names the file of its result, and the word of the launch of a
/// measured program that names the file of its own.
pub const OUTPUT_OPTION: &str = "--output";

/// Runs `bench` with the machine side around it; the exit status of the process.
pub fn main(bench: &mut dyn Bench) -> ExitCode {
    let named = env::current_exe()
        .map_err(|e| Stop::Failed(format!("the program of the bench is not found: {e}")))
        .and_then(|program| named_as_its_program(bench.name(), &program));
    match named.and_then(|()| drive(bench)) {
        Ok(last_line) => {
            // The last line, for a tool that runs the bench and gives where it wrote.
            eprintln!("{last_line}");
            ExitCode::SUCCESS
        }
        Err(stop) => launch::ended(bench.name(), &hide_personal(stop.message()), stop.code()),
    }
}

/// What follows the name of a bench ([`AFTER_THE_NAME`]) at the head of the last line [`main`]
/// says of a run that ended well: `<name>: result <file>`, the file of its result as a shell
/// word, written as a replayed command writes it ([`output_word`]): from the root of the
/// repository when it lies under it, from `"$HOME"` under the home directory, from the
/// temporary folder through its variable; an absolute path out of them, with its personal paths
/// hidden ([`hide_personal`]), then quoted.
pub const RESULT_HEAD: &str = "result ";

/// The last line of a run of the bench `name` that wrote `written`, in the repository whose root
/// is `root`, the home directory being `home` ([`RESULT_HEAD`]).
fn result_line(name: &str, written: &Path, root: &Path, home: Option<&Path>) -> String {
    let word = place_word(written, root, home, |absolute| {
        quote(&hide_personal(absolute))
    });
    format!("{name}{AFTER_THE_NAME}{RESULT_HEAD}{word}")
}

/// Refuses (2) a bench whose name `name` is not that of its program `program` (its file name,
/// without its extension): the name of its package, which the check of the benches holds to be
/// that of its folder. A tool that runs a bench finds the lines it says of itself
/// (`<name>: …`, [`AFTER_THE_NAME`]) and its folder of build by the name of its folder.
fn named_as_its_program(name: &str, program: &Path) -> Result<(), Stop> {
    let stem = program.file_stem().map(|stem| stem.to_string_lossy());
    if stem.as_deref() == Some(name) {
        return Ok(());
    }
    Err(Stop::Usage(format!(
        "the bench calls itself `{name}`, its program is `{}`: give it the name of its package, \
         which is that of its folder",
        program.display()
    )))
}

/// The settings of the machine side, as read.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct MachineSettings {
    load_limit: LoadLimit,
    /// The levels of cores read when the limit is the rule; none read otherwise.
    levels: CoreLevels,
    wait_limit: u64,
    poll: u64,
    cooldown: u64,
    allow_compilers: bool,
    compilers: Vec<String>,
    tools: Vec<String>,
    listed: usize,
    thermal_limit: u64,
    same_level: u64,
    clock_step_changes: u64,
    noise_iqr_permille: u64,
}

/// The environment of this process as a bench stops on it (`environment_or_stop`): what
/// its builds would see.
pub fn build_environment_or_stop(
    refuses: VariableTest,
    records: VariableTest,
    what: &str,
) -> Result<Map<String, Value>, Stop> {
    environment_or_stop(variables::process_environment(), refuses, records, what)
}

/// What a bench that builds one timed program keeps between its steps: the versions and the
/// toolchain it was built with, the CPU level of the machine (read in its build) and what the
/// program says it was compiled for.
#[derive(Default)]
pub struct TimedBuild {
    /// The versions of what the program is built with.
    pub versions: Value,
    /// The toolchain of the build.
    pub toolchain: Value,
    /// The CPU level of the machine, read in the build.
    pub cpu: Option<CpuLevel>,
    /// What the program says it was compiled for.
    pub compiled: Value,
    /// The build, as a line that runs again from the root (`Built::replay`).
    pub replay: String,
}

/// The timed program `part` (a text written in the source) of the bench whose crate writes the
/// macro, named by its package (`env!("CARGO_PKG_NAME")`, the bench's name): its project in
/// `bench/<bench>/<part>` ([`BENCH_FOLDER`]), built into `target/bench/<bench>-<part>`
/// ([`BENCH_TARGET`]), the program `<bench>-<part>`, and the packages whose version its result
/// records (`recorded`). The one writing of the names of a timed program from its bench's name, in
/// a constant (`concat!`, which only texts written in the source take: a test holds the two
/// folders to [`BENCH_FOLDER`] and [`BENCH_TARGET`]).
#[macro_export]
macro_rules! timed_program {
    ($part:literal, $recorded:expr $(,)?) => {
        $crate::TimedProgram {
            bench: env!("CARGO_PKG_NAME"),
            folder: $crate::timed_folder!($part),
            build_folder: $crate::timed_build_folder!($part),
            recorded_packages: $recorded,
            program: $crate::timed_program_name!($part),
        }
    };
}

/// The result file of the bench whose crate writes the macro, relative to the root of the
/// repository: `bench/resultats/<site>/<bench><end>.json` ([`RESULTS`]), `site` the folder of its
/// building site (`"P1"`), `end` what names one of its results apart (`"-tour2"`; none by
/// default), the bench named by its package (`env!("CARGO_PKG_NAME")`). The one writing of it, in
/// a constant (`concat!`).
#[macro_export]
macro_rules! result_file {
    ($site:literal) => {
        $crate::result_file!($site, "")
    };
    ($site:literal, $end:literal) => {
        concat!(
            "bench/resultats/",
            $site,
            "/",
            env!("CARGO_PKG_NAME"),
            $end,
            ".json"
        )
    };
}

/// The folder of the timed program `part` (a text written in the source) of the bench whose crate
/// writes the macro, or any other folder or file of the bench (a witness, its data), relative to
/// the root of the repository: `bench/<bench>/<part>` ([`BENCH_FOLDER`]), the bench named by its
/// package (`env!("CARGO_PKG_NAME")`). The one writing of it, in a constant (`concat!`), for
/// [`timed_program!`], the frame of a bench of two builds (`pair::Frame`) and the benches.
#[macro_export]
macro_rules! timed_folder {
    ($part:literal) => {
        concat!("bench/", env!("CARGO_PKG_NAME"), "/", $part)
    };
}

/// The build folder of the timed program `part` (a text written in the source) of the bench whose
/// crate writes the macro, relative to the root of the repository: `target/bench/<bench>-<part>`
/// ([`BENCH_TARGET`]), named after its program ([`timed_program_name!`]). The one writing of it, in
/// a constant (`concat!`); a build of the same program in another form adds its own end to it.
#[macro_export]
macro_rules! timed_build_folder {
    ($part:literal) => {
        concat!("target/bench/", $crate::timed_program_name!($part))
    };
}

/// The program of the timed program `part` (a text written in the source) of the bench whose crate
/// writes the macro, as Cargo builds it and `ps` names it: `<bench>-<part>`, the bench named by its
/// package. The one writing of it, in a constant (`concat!`), for [`timed_program!`] and the frame
/// of a bench of two builds (`pair::Frame`).
#[macro_export]
macro_rules! timed_program_name {
    ($part:literal) => {
        concat!(env!("CARGO_PKG_NAME"), "-", $part)
    };
}

/// The timed program of a bench, as [`TimedBuild::build_at_machine_level`] builds it: built for
/// the host and at a CPU level, in its own folder, into its build folder.
pub struct TimedProgram<'a> {
    /// The name of the bench, at the head of what the build says.
    pub bench: &'a str,
    /// The folder of the timed program's project, relative to the root of the repository.
    pub folder: &'a str,
    /// The folder of its build, relative to the root of the repository.
    pub build_folder: &'a str,
    /// The packages whose version, and licence, the result records.
    pub recorded_packages: &'a [&'a str],
    /// The name of the program built.
    pub program: &'a str,
}

impl TimedProgram<'_> {
    /// The arguments of `cargo`, run in the folder of the program, that build it for the host
    /// and at the level of `cpu`.
    pub fn build_args(&self, cpu: &CpuLevel) -> Vec<String> {
        release_build_args(cpu, &back_to_root(self.folder, self.build_folder))
    }

    /// The program built, under the root `root`.
    pub fn program_path(&self, root: &Path) -> PathBuf {
        released_program(&root.join(self.build_folder), self.program)
    }

    /// The command that launches the program built under `root` on its part `part`, given
    /// `params` ([`add_part`]); the caller adds what else it gives.
    pub fn part_command(&self, root: &Path, part: &str, params: &Value) -> Command {
        let mut command = Command::new(self.program_path(root));
        add_part(&mut command, part, &params.to_string());
        command
    }

    /// The arguments of `cargo`, run in the folder of the program, that build its variant
    /// `variant` for the host and at the level of `cpu`, into a folder of its own under the build
    /// folder, with the pinned profile `pinned` and the features `features` (none when empty).
    /// The one writing of the build of a variant of a timed program.
    pub fn variant_build_args(
        &self,
        cpu: &CpuLevel,
        variant: &str,
        pinned: &[&str],
        features: &str,
    ) -> Vec<String> {
        release_build_args_with(
            &back_to_root(self.folder, &format!("{}/{variant}", self.build_folder)),
            cpu.rustflags_config(),
            pinned,
            features,
        )
    }

    /// The variant `variant` of the program built ([`variant_build_args`](Self::variant_build_args)),
    /// under the root `root`.
    pub fn variant_path(&self, root: &Path, variant: &str) -> PathBuf {
        released_program(&root.join(self.build_folder).join(variant), self.program)
    }
}

/// Where the CPU level of the build of a timed program is read, written in the result with it
/// ([`TimedBuild::result_with`]).
const TIMED_CPU_READ_IN: &str = "the folder of the timed program (its toolchain)";

impl TimedBuild {
    /// `written`, the settings of the bench as its result writes them, with the environment its
    /// build will see (`build_environment`): refused when a variable would change the build
    /// ([`rust_build_environment_or_stop`]).
    pub fn with_build_environment(mut written: Value) -> Result<Value, Stop> {
        written["build_environment"] = json!(rust_build_environment_or_stop()?);
        Ok(written)
    }

    /// The CPU level of the build, read by [`build_at_machine_level`](Self::build_at_machine_level).
    pub fn cpu_level(&self) -> Result<&CpuLevel, Stop> {
        read_before(&self.cpu, THE_CPU_LEVEL)
    }

    /// The result of a bench of one timed program: what its build was (`toolchain`,
    /// `resolved_versions`, `cpu_level`, `build`, `compiled`), then the fields of `rest`, an
    /// object, in their order.
    pub fn result_with(&self, rest: Value) -> Result<Value, Stop> {
        let cpu = self.cpu_level()?;
        let mut result = Map::new();
        result.insert("toolchain".into(), self.toolchain.clone());
        result.insert("resolved_versions".into(), self.versions.clone());
        result.insert(
            "cpu_level".into(),
            cpu.written_with_default_check(&self.compiled, TIMED_CPU_READ_IN),
        );
        result.insert("build".into(), json!(self.replay));
        result.insert("compiled".into(), self.compiled.clone());
        let Value::Object(rest) = rest else {
            return Err(Stop::Failed(format!(
                "the result of a timed program is an object, not {rest}"
            )));
        };
        result.extend(rest);
        Ok(Value::Object(result))
    }

    /// Builds `timed` at the CPU level of the machine, the log of the build in `raw`: keeps the
    /// versions of the recorded packages, the toolchain, the CPU level and what the program says
    /// it was compiled for, refused when it is not the build asked for.
    pub fn build_at_machine_level(
        &mut self,
        timed: &TimedProgram<'_>,
        context: &Context,
    ) -> Result<(), Stop> {
        let folder = &context.root.join(timed.folder);
        self.versions = json!(recorded_versions(folder, timed.recorded_packages)?);
        let cpu = machine_cpu(folder).map_err(Stop::Failed)?;
        self.toolchain = cpu.toolchain()?;
        eprintln!(
            "{}: building the timed program for {} at the CPU level of the machine, {}",
            timed.bench, cpu.host, cpu.level
        );
        let built = CheckedBuild {
            folder,
            from_root: Some(timed.folder),
            args: &timed.build_args(&cpu),
            log: &context.raw.join("build.log"),
            what: &cpu.build_named("the build"),
            program: &timed.program_path(&context.root),
            describe: &[DESCRIBE_OPTION],
        }
        .run(&|compiled| cpu.check_release_described(compiled))?;
        let compiled = built.compiled;
        // Said, not refused: on a machine whose level is the default, the build is right.
        if cpu.described_differing_from_default(&compiled).is_empty() {
            eprintln!(
                "{}: the check cannot tell native (the level {} plus its gap) from the default: \
                 no reported feature differs",
                timed.bench, cpu.level
            );
        }
        self.compiled = compiled;
        self.replay = built.replay;
        self.cpu = Some(cpu);
        Ok(())
    }
}

/// [`build_environment_or_stop`] for a bench whose builds are Rust's only: refused when a
/// variable changes a Rust build ([`changes_a_build`]), recorded when it situates one
/// ([`situates_a_build`]); the refusal says the variables would change the build of the bench,
/// at its level and with its profile, however many builds it makes.
pub fn rust_build_environment_or_stop() -> Result<Map<String, Value>, Stop> {
    build_environment_or_stop(
        changes_a_build,
        situates_a_build,
        "the build of the bench, its level and its profile",
    )
}

/// [`sort_environment`] on `variables` as a bench stops on it: the variables `refuses` names
/// stop the run, by name, as a usage error that says they would change `what` (the builds of
/// the bench, in its words); those `records` names are recorded, sorted by name.
fn environment_or_stop(
    variables: Vec<(String, String)>,
    refuses: VariableTest,
    records: VariableTest,
    what: &str,
) -> Result<Map<String, Value>, Stop> {
    sort_environment(variables, refuses, records).map_err(|changing| {
        Stop::Usage(format!(
            "these variables would change {what}; unset them: {}",
            changing.join(", ")
        ))
    })
}

/// Where the settings are read: the text of a variable, `None` when it is unset. The
/// environment for a run, the arguments of the build-time tool for its series, a table for a
/// test.
pub type Lookup<'a> = &'a dyn Fn(&str) -> Result<Option<String>, Stop>;

/// The text of the setting `name`, `None` when it is unset.
pub fn setting_text(name: &str) -> Result<Option<String>, Stop> {
    match env::var(name) {
        Err(env::VarError::NotPresent) => Ok(None),
        Ok(value) => Ok(Some(value)),
        Err(env::VarError::NotUnicode(_)) => Err(Stop::Usage(format!("{name} is not text"))),
    }
}

/// A whole-number setting, at least `least`.
pub fn whole_setting(name: &str, default: u64, least: u64) -> Result<u64, Stop> {
    whole_setting_in(&setting_text, name, default, least)
}

/// The text `text` given to the setting `name`, trimmed; an empty text refused: the one refusal
/// of an empty text setting.
pub fn filled_text<'t>(name: &str, text: &'t str) -> Result<&'t str, Stop> {
    let text = text.trim();
    if text.is_empty() {
        Err(Stop::Usage(format!("{name} is empty")))
    } else {
        Ok(text)
    }
}

/// A text setting, `default` when unset; an empty text refused ([`filled_text`]).
pub fn text_setting(name: &str, default: &str) -> Result<String, Stop> {
    match setting_text(name)? {
        None => Ok(default.to_owned()),
        Some(text) => filled_text(name, &text).map(str::to_owned),
    }
}

/// A whole-number setting whose default depends on the mode: `measure` for a measure,
/// `in_trial` for a trial (`--trial`); at least `least`.
pub fn mode_setting(
    name: &str,
    trial: bool,
    measure: u64,
    in_trial: u64,
    least: u64,
) -> Result<u64, Stop> {
    whole_setting(name, if trial { in_trial } else { measure }, least)
}

/// The whole numbers of the list setting `name` read from `lookup` (`default` when unset),
/// comma-separated, each at least `least`, none twice, in the order given (`wholes_from`).
pub fn wholes_setting_in(
    lookup: Lookup,
    name: &str,
    default: &str,
    least: u64,
) -> Result<Vec<u64>, Stop> {
    let text = list_text(name, lookup(name)?, default);
    wholes_from(name, &text, least)
}

/// [`wholes_setting_in`], read from the environment, sorted: a list whose order means nothing.
pub fn sorted_wholes_setting(name: &str, default: &str, least: u64) -> Result<Vec<u64>, Stop> {
    let text = list_text(name, setting_text(name)?, default);
    sorted_wholes_from(name, &text, least)
}

/// `wholes_from`, sorted: the reading of a list of whole numbers whose order means nothing, for
/// a bench that reads its text elsewhere than in the environment.
pub fn sorted_wholes_from(name: &str, text: &str, least: u64) -> Result<Vec<u64>, Stop> {
    let mut values = wholes_from(name, text, least)?;
    values.sort_unstable();
    Ok(values)
}

/// The whole numbers of `text`, the list setting `name`, comma-separated, each at least `least`,
/// none twice, in the order given: the one reading of a list of whole numbers of the benches,
/// to which a bench adds its own rule (an empty list allowed, an order) before or after it.
pub fn wholes_from(name: &str, text: &str, least: u64) -> Result<Vec<u64>, Stop> {
    let mut out: Vec<u64> = Vec::new();
    for value in listed_wholes_from(name, text, least)? {
        if !out.contains(&value) {
            out.push(value);
        }
    }
    Ok(out)
}

/// The whole numbers of `text`, the list setting `name`, comma-separated, each at least `least`,
/// in the order given, a number given twice kept twice: for a list whose items are cases in
/// turn, not a set (`wholes_from` for a set).
pub fn listed_wholes_from(name: &str, text: &str, least: u64) -> Result<Vec<u64>, Stop> {
    items_from::<u64>(name, text)
        .map(|value| {
            let value = value?;
            if value < least {
                return Err(Stop::Usage(format!("{name}: {value} is below {least}")));
            }
            Ok(value)
        })
        .collect()
}

/// The numbers of the list setting `name` read from the environment (`default` when unset),
/// comma-separated, whole or not, in the order given.
pub(crate) fn reals_setting(name: &str, default: &str) -> Result<Vec<f64>, Stop> {
    let text = list_text(name, setting_text(name)?, default);
    items_from(name, &text).collect()
}

/// `reals_setting`, each value from `lowest` to `highest`: the one reading of a list of numbers
/// bounded on both sides, for every bench.
pub fn bounded_reals_setting(
    name: &str,
    default: &str,
    lowest: f64,
    highest: f64,
) -> Result<Vec<f64>, Stop> {
    let list = reals_setting(name, default)?;
    if let Some(past) = list.iter().find(|x| !(lowest..=highest).contains(*x)) {
        return Err(Stop::Usage(format!(
            "{name} must hold numbers between {lowest} and {highest}, not {past}"
        )));
    }
    Ok(list)
}

/// A setting of one number, whole or not, its default when unset, from `lowest` to `highest`
/// (a number past them, or none, refused): the one reading of such a setting, for every bench.
pub fn bounded_real_setting(
    name: &str,
    default: f64,
    lowest: f64,
    highest: f64,
) -> Result<f64, Stop> {
    let value = match setting_text(name)? {
        None => default,
        Some(text) => text
            .trim()
            .parse::<f64>()
            .map_err(|_| Stop::Usage(format!("{name} must be a number, not '{text}'")))?,
    };
    if !(lowest..=highest).contains(&value) {
        return Err(Stop::Usage(format!(
            "{name} must be between {lowest} and {highest}, not {value}"
        )));
    }
    Ok(value)
}

/// The items of `text`, the list setting `name`, [`LIST_SEPARATOR`]-separated, each read as a `T`,
/// in turn.
fn items_from<'a, T: std::str::FromStr>(
    name: &'a str,
    text: &'a str,
) -> impl Iterator<Item = Result<T, Stop>> + 'a {
    list_items(text).map(move |item| {
        item.parse()
            .map_err(|_| Stop::Usage(format!("{name}: cannot read '{item}' in '{text}'")))
    })
}

/// The names of the list setting `name` read from `lookup` (every name of `known` when unset),
/// comma-separated, each one of `known`: kept in the order of `known`, none twice.
pub fn known_names_in<'a>(
    lookup: Lookup,
    name: &str,
    known: &[&'a str],
) -> Result<Vec<&'a str>, Stop> {
    let given = names_given_in(lookup, name, known, known)?;
    Ok(known
        .iter()
        .copied()
        .filter(|k| given.contains(k))
        .collect())
}

/// The names of the list setting `name` read from `lookup` (those of `default` when unset),
/// comma-separated, each one of `known` (an unknown name refused, the known ones said): kept in
/// the order given, none twice, each the one of `known`. The one check of a list of names of the
/// benches, for a bench whose order is the one given ([`known_names_in`] for the order of
/// `known`).
pub fn names_given_in<'a>(
    lookup: Lookup,
    name: &str,
    default: &[&str],
    known: &[&'a str],
) -> Result<Vec<&'a str>, Stop> {
    let text = lookup(name)?.unwrap_or_else(|| default.join(LIST_SEPARATOR));
    let mut given: Vec<&'a str> = Vec::new();
    for item in list_items(&text) {
        let Some(&found) = known.iter().find(|k| **k == item) else {
            return Err(Stop::Usage(format!(
                "{name}: unknown '{item}'; known: {}",
                known.join(", ")
            )));
        };
        if !given.contains(&found) {
            given.push(found);
        }
    }
    Ok(given)
}

/// [`whole_setting`], read from `lookup`.
pub fn whole_setting_in(lookup: Lookup, name: &str, default: u64, least: u64) -> Result<u64, Stop> {
    let value = match lookup(name)? {
        None => default,
        Some(text) => whole(name, &text)?,
    };
    if value < least {
        return Err(Stop::Usage(format!(
            "{name} must be at least {least}, not {value}"
        )));
    }
    Ok(value)
}

/// [`whole_setting_in`], at most `most` too.
fn bounded_whole_in(
    lookup: Lookup,
    name: &str,
    default: u64,
    least: u64,
    most: u64,
) -> Result<u64, Stop> {
    at_most(name, whole_setting_in(lookup, name, default, least)?, most)
}

/// A whole-number setting of a bench, its default when unset, from `least` to `most`: the one
/// reading of a setting bounded on both sides, for every bench.
pub fn bounded_whole_setting(name: &str, default: u64, least: u64, most: u64) -> Result<u64, Stop> {
    bounded_whole_in(&setting_text, name, default, least, most)
}

/// The value `value` of the setting `name`, at most `most`: the one refusal of a setting past its
/// bound, for every bench.
pub fn at_most(name: &str, value: u64, most: u64) -> Result<u64, Stop> {
    if value > most {
        return Err(Stop::Usage(format!(
            "{name} must be at most {most}, not {value}"
        )));
    }
    Ok(value)
}

/// The whole number `text` of the setting `name`.
fn whole(name: &str, text: &str) -> Result<u64, Stop> {
    text.parse()
        .map_err(|_| Stop::Usage(format!("{name} must be a whole number, not '{text}'")))
}

/// The text of the machine setting `setting` that `lookup` gives, or its default.
fn text_of(lookup: Lookup, setting: SettingName) -> Result<String, Stop> {
    Ok(lookup(setting.variable)?.unwrap_or_else(|| setting.default.written()))
}

/// What separates the names of a setting that lists them: the series of the build-time tool
/// writes and reads its lists with it too.
pub const LIST_SEPARATOR: &str = ",";

/// The items of a list written `text`, separated by [`LIST_SEPARATOR`], each trimmed: the one
/// cutting of a list of the benches, a setting's or a word's of a command line: the empty text
/// is one empty item, which its reader refuses (`arguments::word_list` for a command line, which
/// admits an empty list).
pub fn list_items(text: &str) -> impl Iterator<Item = &str> {
    text.split(LIST_SEPARATOR).map(str::trim)
}

/// A list setting: names separated by commas, none empty.
fn list_setting(lookup: Lookup, setting: SettingName) -> Result<Vec<String>, Stop> {
    let text = text_of(lookup, setting)?;
    let names: Vec<String> = list_items(&text).map(str::to_owned).collect();
    if names.iter().any(String::is_empty) {
        return Err(Stop::Usage(format!(
            "{} must be names separated by commas, not '{text}'",
            setting.variable
        )));
    }
    Ok(names)
}

impl MachineSettings {
    /// The settings set in the environment, the defaults for the others.
    pub fn from_environment() -> Result<Self, Stop> {
        Self::read(&setting_text)
    }

    /// The settings `lookup` gives, by their variables ([`SETTINGS`]); the levels of cores of
    /// the machine read when the load limit is the rule.
    pub fn read(lookup: Lookup) -> Result<Self, Stop> {
        Self::read_on(lookup, &machine_core_levels)
    }

    /// [`MachineSettings::read`], the levels of cores read by `levels` when they are needed.
    fn read_on(lookup: Lookup, levels: &dyn Fn(u64) -> CoreLevels) -> Result<Self, Stop> {
        // Each default read in a constant: a setting whose default is a text does not compile
        // here.
        macro_rules! whole_of {
            ($setting:expr, $least:expr) => {
                whole_setting_in(
                    lookup,
                    $setting.variable,
                    const { whole_default($setting) },
                    $least,
                )
            };
        }
        let load_text = text_of(lookup, LOAD_LIMIT)?;
        let load_limit = LoadLimit::parse(&load_text).ok_or_else(|| {
            Stop::Usage(format!(
                "{} must be {DERIVED} or a whole number, at least {LEAST_LOAD_LIMIT_PERCENT}, not \
                 '{load_text}'",
                LOAD_LIMIT.variable
            ))
        })?;
        let allow_compilers = match text_of(lookup, ALLOW_COMPILERS)?.as_str() {
            NOT_ALLOWED => false,
            ALLOWED => true,
            other => {
                return Err(Stop::Usage(format!(
                    "{} must be {NOT_ALLOWED} or {ALLOWED}, not '{other}'",
                    ALLOW_COMPILERS.variable
                )));
            }
        };
        let same_level = at_most(
            SAME_LEVEL.variable,
            whole_of!(SAME_LEVEL, 0)?,
            MOST_SAME_LEVEL_PERCENT,
        )?;
        Ok(MachineSettings {
            levels: match load_limit {
                LoadLimit::Derived => levels(same_level),
                LoadLimit::Given(_) => CoreLevels::default(),
            },
            same_level,
            clock_step_changes: clock_step_changes_in(lookup)?,
            noise_iqr_permille: noise_iqr_permille_in(lookup)?,
            load_limit,
            wait_limit: whole_of!(WAIT_LIMIT, 0)?,
            poll: whole_of!(POLL, LEAST_POLL_SECONDS)?,
            cooldown: whole_of!(COOLDOWN, 0)?,
            allow_compilers,
            compilers: list_setting(lookup, COMPILERS)?,
            tools: list_setting(lookup, TOOLS)?,
            listed: usize::try_from(whole_of!(LISTED, LEAST_LISTED_PROCESSES)?)
                .map_err(|_| Stop::Usage(format!("{} is too large", LISTED.variable)))?,
            thermal_limit: at_most(
                THERMAL_LIMIT.variable,
                whole_of!(THERMAL_LIMIT, 0)?,
                MOST_THERMAL_PRESSURE_LIMIT,
            )?,
        })
    }

    /// Every setting, as its variable would hold it to be read back the same, in the order of
    /// [`SETTINGS`]: the setting of the load limit as given (`auto` stays the rule, read again
    /// on the machine that reads it), defaults included.
    pub fn written(&self) -> Vec<(SettingName, String)> {
        let written = |setting: SettingName| -> String {
            match setting {
                LOAD_LIMIT => match self.load_limit {
                    LoadLimit::Derived => DERIVED.to_owned(),
                    LoadLimit::Given(percent) => percent.to_string(),
                },
                WAIT_LIMIT => self.wait_limit.to_string(),
                POLL => self.poll.to_string(),
                COOLDOWN => self.cooldown.to_string(),
                ALLOW_COMPILERS => if self.allow_compilers {
                    ALLOWED
                } else {
                    NOT_ALLOWED
                }
                .to_owned(),
                COMPILERS => self.compilers.join(LIST_SEPARATOR),
                TOOLS => self.tools.join(LIST_SEPARATOR),
                LISTED => self.listed.to_string(),
                THERMAL_LIMIT => self.thermal_limit.to_string(),
                SAME_LEVEL => self.same_level.to_string(),
                CLOCK_STEP_CHANGES => self.clock_step_changes.to_string(),
                NOISE_IQR => self.noise_iqr_permille.to_string(),
                // Every setting is named above; a test reads each one back.
                other => other.default.written(),
            }
        };
        SETTINGS
            .iter()
            .map(|&setting| (setting, written(setting)))
            .collect()
    }

    /// The load limit in force, in percent of one core.
    pub fn load_limit_percent(&self) -> u64 {
        self.load_limit.percent(&self.levels)
    }

    /// The highest thermal pressure level of a machine at rest.
    pub fn thermal_pressure_limit(&self) -> u64 {
        self.thermal_limit
    }

    /// The pause after the builds of a bench, in seconds.
    pub fn cooldown_seconds(&self) -> u64 {
        self.cooldown
    }

    /// The changes of the clock a bench reads for its step ([`clock_step_ns`]).
    pub fn clock_step_changes(&self) -> u64 {
        self.clock_step_changes
    }

    /// The settings as a result writes them: the load limit in force, and how it came.
    pub fn to_json(&self) -> Value {
        json!({
            "load_limit_percent": self.load_limit_percent(),
            "load_limit_setting": self.load_limit.written(),
            "core_levels": match self.load_limit {
                LoadLimit::Derived => self.levels.to_json(),
                LoadLimit::Given(_) => Value::Null,
            },
            "wait_limit_seconds": self.wait_limit,
            "poll_seconds": self.poll,
            "cooldown_seconds": self.cooldown,
            "allow_compilers": self.allow_compilers,
            "compilers": self.compilers,
            "tools": self.tools,
            "listed_processes": self.listed,
            "thermal_pressure_limit": self.thermal_limit,
            "same_level_percent": self.same_level,
            "clock_step_changes": self.clock_step_changes,
            "noise_iqr_permille": self.noise_iqr_permille,
        })
    }
}

/// The command line: `--trial`, `--output <file>`.
fn arguments(args: &[String]) -> Result<(bool, Option<String>), Stop> {
    let usage = format!("usage: [{TRIAL_OPTION}] [{OUTPUT_OPTION} <file>]");
    let (mut trial, mut output) = (false, None);
    let mut words = args.iter();
    while let Some(word) = words.next() {
        match word.as_str() {
            TRIAL_OPTION => trial = true,
            OUTPUT_OPTION => match words.next() {
                Some(file) if !file.is_empty() && !file.starts_with("--") => {
                    output = Some(file.clone());
                }
                _ => {
                    return Err(Stop::Usage(format!(
                        "{OUTPUT_OPTION} needs a file; {usage}"
                    )));
                }
            },
            other => {
                return Err(Stop::Usage(format!(
                    "{}; {usage}",
                    unknown("argument", other)
                )));
            }
        }
    }
    Ok((trial, output))
}

/// Runs `bench`; the last line of its run, which names the file of its result ([`result_line`]).
fn drive(bench: &mut dyn Bench) -> Result<String, Stop> {
    let args: Vec<String> = env::args().skip(1).collect();
    let (trial, given_output) = arguments(&args)?;
    check_maskable()?;
    let settings = MachineSettings::from_environment()?;
    let root = PathBuf::from(
        git(
            Path::new(bench.manifest_dir()),
            &["rev-parse", "--show-toplevel"],
        )
        .map_err(|e| Stop::Usage(format!("cannot find the repository of the bench: {e}")))?,
    );
    let bench_settings = bench.settings(&root, trial)?;
    let stamp = utc_stamp()?;
    let raw = root.join(RESULTS).join(RAW).join(bench.name()).join(&stamp);
    let output = match &given_output {
        Some(given) => normalized(
            &env::current_dir()
                .map_err(|e| Stop::Usage(e.to_string()))?
                .join(given),
        ),
        None if trial => raw.join(TRIAL_OUTPUT),
        None => root.join(bench.default_output()),
    };
    check_output(&root, &output, trial)?;
    check_full_name(
        &root,
        &output,
        bench.default_output(),
        bench.full_output(),
        &short_lists(),
    )?;

    let cooldown = settings.cooldown_seconds();
    let kept = settings.clone();
    let session = Session::open(&root, trial, settings, bench.programs(), &machine_lock())?;
    // Dropped at the end of the run, whatever its end: a refusal or a build that fails leaves no
    // empty folder.
    let _raw = RawFolder::make(&raw)?;
    let context = Context {
        root: root.clone(),
        raw,
        trial,
        machine: session.machine().clone(),
        settings: kept,
    };
    bench.build(&context)?;
    if !trial {
        thread::sleep(Duration::from_secs(cooldown));
    }
    let settled = session.settle()?;
    let measured = Instant::now();
    let result = bench.run(&context);
    let run_seconds = measured.elapsed().as_secs_f64();
    let home = env::var_os("HOME").map(PathBuf::from);
    let replay_output = given_output.is_some().then_some(output.as_path());
    let about = About {
        bench: bench.name(),
        command: replay_command(
            &bench.launch(),
            trial,
            replay_output,
            &root,
            home.as_deref(),
        ),
        measured_programs: bench.programs(),
        bench_settings,
    };
    session
        .finish(settled, run_seconds, result, about)
        .write(&Written {
            output: &output,
            failed: &context.raw.join(FAILED_OUTPUT),
            unwritten: &context.raw.join(UNWRITTEN_OUTPUT),
            who: bench.name(),
        })
        .map(|written| result_line(bench.name(), &written, &root, home.as_deref()))
}

/// The raw folder of a run, made with the folders above it that were missing; when it is dropped,
/// the ones it made are removed while they are empty ([`Resolved::remove_made`]): a run refused or
/// stopped before it wrote anything leaves nothing behind.
struct RawFolder(Resolved);

impl RawFolder {
    /// Makes the folder `raw`.
    fn make(raw: &Path) -> Result<Self, Stop> {
        // Read before the folder is made; held before, so that a making that fails midway is
        // undone too.
        let made = Self(resolved(raw).map_err(Stop::Failed)?);
        fs::create_dir_all(raw).map_err(failed_on(raw))?;
        Ok(made)
    }
}

impl Drop for RawFolder {
    fn drop(&mut self) {
        self.0.remove_made();
    }
}

/// Where the head of a repository is: its commit, and the last entry of its journal (`HEAD@{…}`).
/// The journal tells a head that left its commit and came back to it, which the commit alone does
/// not: what was built in between is then of another commit.
#[derive(Debug, Clone, PartialEq, Eq)]
struct Head {
    commit: String,
    /// The last entry of the journal of the head that changed its commit ([`last_move`]): the
    /// commit it took, when, and how; empty in a repository that keeps none
    /// (`core.logAllRefUpdates` off).
    last_move: String,
}

impl Head {
    /// The head of the repository at `root`, now.
    fn read(root: &Path) -> Result<Self, String> {
        Ok(Self {
            commit: git(root, &["rev-parse", "HEAD"])?,
            // A repository without a journal has no such entry: its commit alone is compared.
            last_move: git(
                root,
                &[
                    "log",
                    "--walk-reflogs",
                    "--format=%H %gd %gs",
                    "--date=unix",
                    "HEAD",
                ],
            )
            .map(|journal| last_move(&journal).to_owned())
            .unwrap_or_default(),
        })
    }

    /// What became of this head, `now` as read later; `None` when it did not move.
    fn moved(&self, now: &Result<Self, String>) -> Option<String> {
        match now {
            Ok(now) if now == self => None,
            Ok(now) if now.commit == self.commit => Some(format!(
                "{} was left and taken again ({})",
                self.commit, now.last_move
            )),
            Ok(now) => Some(format!("{} then {}", self.commit, now.commit)),
            Err(error) => Some(format!("{} then unreadable: {error}", self.commit)),
        }
    }
}

/// The last entry of `journal` that changed the commit of the head: the entries of its journal, the
/// newest first, each starting with the commit it took. An entry that took the commit the head
/// already had (`git reset --hard HEAD`, `git checkout -b`) moved nothing. The oldest entry, with
/// none before it to compare, is a move; empty without an entry.
fn last_move(journal: &str) -> &str {
    fn taken(entry: &str) -> &str {
        entry.split_once(' ').map_or(entry, |(commit, _)| commit)
    }
    let mut entries = journal.lines().peekable();
    while let Some(entry) = entries.next() {
        if entries
            .peek()
            .is_none_or(|older| taken(older) != taken(entry))
        {
            return entry;
        }
    }
    ""
}

/// The machine side of one run, from the lock to the result: taken by [`main`] around a bench,
/// and by the series of the build-time tool around its own builds. The lock of the machine is
/// held while it lives.
pub struct Session {
    root: PathBuf,
    trial: bool,
    settings: MachineSettings,
    _lock: MachineLock,
    machine: Machine,
    tree_start: Vec<String>,
    /// What the configuration files of Cargo outside the repository change in a build.
    outside: Vec<String>,
    head: Head,
    started: Instant,
}

/// What [`Session::settle`] saw: the wait, the conditions before the run, and the date.
pub struct Settled {
    wait: Wait,
    before: Value,
    running_before: Running,
    date: String,
    /// When the run could start: the end of the wait and of the refusals.
    at: Instant,
}

/// What a result says of its run, besides the machine: who ran, the command that runs it
/// again, the programs it measures, and its own settings.
pub struct About<'a> {
    /// The name of the bench: its folder under `bench/`.
    pub bench: &'a str,
    /// The command that runs it again from the root of the repository.
    pub command: String,
    /// The programs it runs and measures, as `ps` names them.
    pub measured_programs: &'a [&'a str],
    /// Its own settings, as it read them.
    pub bench_settings: Value,
}

impl Session {
    /// Takes the lock of the machine at `lock` (the machine's is [`machine_lock`]; another only
    /// for a test, which must never hold the machine), then refuses when another bench, one of
    /// `programs`, a compiler (unless allowed) runs, or when the tree at `root` has changes (out
    /// of a trial); reads the commit.
    pub fn open(
        root: &Path,
        trial: bool,
        settings: MachineSettings,
        programs: &[&str],
        lock: &Path,
    ) -> Result<Self, Stop> {
        let lock = MachineLock::take(lock)?;
        let listing = processes().map_err(|e| processes_unread(&e))?;
        let mut tools = settings.tools.clone();
        tools.extend(programs.iter().map(|p| (*p).to_owned()));
        let machine = Machine {
            ancestors: ancestors(&listing),
            compilers: settings.compilers.clone(),
            tools,
            listed: settings.listed,
        };
        let tree_start = tree_changes(root);
        refuse_unless_alone(
            trial,
            settings.allow_compilers,
            &machine.running(&listing),
            &tree_start,
        )?;
        let head = Head::read(root).map_err(Stop::Failed)?;
        let outside = cargo_configuration::outside_configurations(root, cargo_home().as_deref());
        for file in &outside {
            say!("a configuration of Cargo outside the repository applies to the builds: {file}");
        }
        Ok(Session {
            root: root.to_path_buf(),
            trial,
            settings,
            _lock: lock,
            machine,
            tree_start,
            outside,
            head,
            started: Instant::now(),
        })
    }

    /// The machine the run measures on.
    pub fn machine(&self) -> &Machine {
        &self.machine
    }

    /// Waits for a quiet machine (not in a trial), refuses again what [`Session::open`]
    /// refuses, and a measure whose commit changed since, even when it came back; reads the
    /// conditions before the run.
    pub fn settle(&self) -> Result<Settled, Stop> {
        self.settle_watched(&mut |_| {})
    }

    /// [`Session::settle`], each look at the load that makes the run wait given to `watch`
    /// before the pause that follows it: what the caller shows of the wait.
    pub fn settle_watched(&self, watch: &mut dyn FnMut(WaitLook)) -> Result<Settled, Stop> {
        let wait = wait_for_quiet(&self.settings, self.trial, watch)?;
        let (before, running_before) = self.machine.read();
        refuse_unless_alone(
            self.trial,
            self.settings.allow_compilers,
            &running_before,
            &tree_changes(&self.root),
        )?;
        // The end of a trial says it: a trial goes on.
        if !self.trial
            && let Some(moved) = self.head.moved(&Head::read(&self.root))
        {
            return Err(refused(
                Reason::TreeChanged,
                format!("the commit changed since the run started: {moved}"),
            ));
        }
        let date = utc_now()?;
        Ok(Settled {
            wait,
            before,
            running_before,
            date,
            at: Instant::now(),
        })
    }

    /// Reads the conditions after the run, the commit and the tree again, and gives the result
    /// to write: `result`, what the run gave, in an envelope that says everything of the
    /// machine and of the run (`about`). `run_seconds` is how long the run took.
    pub fn finish(
        &self,
        settled: Settled,
        run_seconds: f64,
        result: Result<Value, Stop>,
        about: About,
    ) -> Finished {
        let before_run = settled.at.duration_since(self.started).as_secs_f64();
        let (after, running_after) = self.machine.read();
        // The commit and the tree, read again: a measure is of the commit read at the start.
        let head_moved = self.head.moved(&Head::read(&self.root));
        let tree_end = tree_changes(&self.root);
        let load_limit = self.settings.load_limit_percent();
        let (not_at_rest, integrity, not_read) = verdicts(&Observed {
            trial: self.trial,
            load_limit,
            thermal_limit: self.settings.thermal_limit,
            wait: &settled.wait,
            before: &settled.before,
            after: &after,
            running_before: &settled.running_before,
            running_after: &running_after,
            head_moved: head_moved.as_deref(),
            tree_end: &tree_end,
        });
        let t3dd = variables_named(env::vars_os(), OWN_VARIABLE_PREFIX);
        let (result, error) = match result {
            Ok(value) => (value, None),
            Err(stop) => (json!({ "error": stop.message() }), Some(stop)),
        };
        let envelope = json!({
            "format": RESULT_FORMAT,
            "bench": about.bench,
            "trial": self.trial,
            "machine_at_rest": not_at_rest.is_empty(),
            "not_at_rest_because": not_at_rest,
            "not_read": not_read,
            "date_utc": settled.date,
            "commit": self.head.commit,
            "tree_changes": { "start": self.tree_start, "end": tree_end },
            "integrity_problems": integrity,
            "command": about.command,
            "environment": t3dd,
            "cargo_configuration_outside": self.outside,
            "machine": machine_facts(),
            "settings": self.settings.to_json(),
            "measured_programs": about.measured_programs,
            "bench_settings": about.bench_settings,
            "wait": settled.wait.to_json(),
            "conditions": { "before": settled.before, "after": after },
            "compiler_or_cargo_running": {
                "before": settled.running_before.compilers,
                "after": running_after.compilers,
            },
            "seconds": {
                "build_cooldown_and_wait": before_run,
                "run": run_seconds,
            },
            "result": result,
        });
        Finished {
            envelope,
            not_at_rest,
            not_read,
            integrity,
            error,
        }
    }
}

/// Where a finished run writes its result.
pub struct Written<'a> {
    /// The result, when the run is sound.
    pub output: &'a Path,
    /// The result set aside, when the run failed or is unsound.
    pub failed: &'a Path,
    /// Where the result is kept when it cannot be written where it goes.
    pub unwritten: &'a Path,
    /// Who writes, at the head of each message.
    pub who: &'a str,
}

/// A run read to its end, its result to write ([`Finished::write`]).
pub struct Finished {
    envelope: Value,
    not_at_rest: Vec<String>,
    /// What the system does not give: said, never held against the machine.
    not_read: Vec<String>,
    integrity: Vec<String>,
    error: Option<Stop>,
}

impl Finished {
    /// Writes the result, never over an existing file, with the personal paths hidden: to
    /// `places.output` when the run is sound, to `places.failed` otherwise, and to
    /// `places.unwritten` when it cannot be written there. Gives the file written; the error of
    /// the run, or a failure naming what makes it unsound, when there is one.
    pub fn write(self, places: &Written) -> Result<PathBuf, Stop> {
        let written = hidden_json(&self.envelope).map_err(Stop::Failed)?;
        let set_aside = self.error.is_some() || !self.integrity.is_empty();
        let target = if set_aside {
            places.failed
        } else {
            places.output
        };
        if let Err(problem) = write_new(target, &written) {
            let kept = places.unwritten;
            let fate = match write_new(kept, &written) {
                Ok(()) => format!("the result is kept in {}", kept.display()),
                Err(also) => format!("the result is lost: it could not be kept either ({also})"),
            };
            return Err(Stop::Failed(format!("{problem}; {fate}")));
        }
        let shown = hide_personal(&target.display().to_string());
        eprintln!("{}: wrote {shown}", places.who);
        if !self.not_at_rest.is_empty() {
            eprintln!(
                "{}: warning: the machine was not at rest: {}",
                places.who,
                self.not_at_rest.join("; ")
            );
        }
        if !self.not_read.is_empty() {
            eprintln!("{}: not read: {}", places.who, self.not_read.join("; "));
        }
        match (self.error, self.integrity.is_empty()) {
            (Some(stop), _) => Err(stop),
            (None, false) => Err(Stop::Failed(format!(
                "{} (what was read: {shown})",
                self.integrity.join("; ")
            ))),
            (None, true) => Ok(target.to_path_buf()),
        }
    }
}

/// What a run saw, for its verdicts.
struct Observed<'a> {
    trial: bool,
    load_limit: u64,
    thermal_limit: u64,
    wait: &'a Wait,
    /// The conditions before and after the run ([`Machine::read`]).
    before: &'a Value,
    after: &'a Value,
    running_before: &'a Running,
    running_after: &'a Running,
    /// What became of the commit by the end ([`Head::moved`]).
    head_moved: Option<&'a str>,
    tree_end: &'a [String],
}

/// Why the machine was not at rest, what makes the result unsound (it is then set aside), and
/// what the system does not give: the verdicts of a run, from what it saw. A thermal pressure
/// the system does not give (`thermal.rs`) is said not read, never held against the machine;
/// one whose reading failed is.
fn verdicts(seen: &Observed) -> (Vec<String>, Vec<String>, Vec<String>) {
    let mut integrity = Vec::new();
    if let Some(moved) = seen.head_moved {
        integrity.push(format!("the commit changed during the run: {moved}"));
    }
    if !seen.trial && !seen.tree_end.is_empty() {
        integrity.push("the working tree changed during the run".to_owned());
    }
    if let Some(error) = &seen.running_after.unread {
        integrity.push(format!(
            "the processes could not be read at the end of the run, so another bench or a \
             measured program may have run: {error}"
        ));
    }
    if !seen.running_after.tools.is_empty() {
        integrity.push(format!(
            "another bench or a measured program ran by the end of the run: {}",
            seen.running_after.tools.join(", ")
        ));
    }

    let mut not_at_rest = Vec::new();
    if seen.trial {
        not_at_rest.push(TRIAL_NOT_AT_REST.to_owned());
    }
    if !seen.wait.quiet {
        not_at_rest.push(format!(
            "the load was {} % when the run started, over the limit of {} %",
            seen.wait.load_at_start, seen.load_limit
        ));
    }
    if !seen.running_before.compilers.is_empty() || !seen.running_after.compilers.is_empty() {
        not_at_rest.push("a compiler or Cargo ran before or after the run".to_owned());
    }
    if seen.after[LOAD_PERCENT]
        .as_u64()
        .is_none_or(|load| load >= seen.load_limit)
    {
        not_at_rest.push(format!(
            "the load after the run was {}, the limit {} %",
            seen.after[LOAD_PERCENT], seen.load_limit
        ));
    }
    let mut not_read = Vec::new();
    for (when, conditions) in [("before", seen.before), ("after", seen.after)] {
        let thermal = thermal_at_rest(conditions, seen.thermal_limit);
        if let Thermal::NotGiven(why) = thermal {
            not_read.push(format!("the thermal pressure {when} the run: {why}"));
        }
        not_at_rest.extend(thermal.why(when, "the run", seen.thermal_limit));
    }
    (not_at_rest, integrity, not_read)
}

/// Why a trial is never read at rest: it does not wait.
const TRIAL_NOT_AT_REST: &str = "a trial does not wait for a quiet machine";
/// The total load of the other programs in the conditions, in percent of one core; `null`
/// when not read.
const LOAD_PERCENT: &str = "load_percent";
/// The compilers and Cargo running, in the conditions.
const COMPILERS_RUNNING: &str = "compilers_running";
/// The other benches and measured programs running, in the conditions.
const TOOLS_RUNNING: &str = "benches_or_measured_programs_running";
/// The level of thermal pressure in the conditions: 0 nominal; `null` when not read
/// (`thermal_pressure_unread` says why) or when the reading failed.
const THERMAL_LEVEL: &str = "thermal_pressure_level";
/// Why the thermal pressure is not read on this system, in the conditions; `null` when the
/// system gives it.
const THERMAL_UNREAD: &str = "thermal_pressure_unread";

/// What the thermal pressure of one reading of the conditions says of a machine at rest: the one
/// writing of that rule, for a run ([`verdicts`]) and for a part of a run
/// ([`Context::not_at_rest_around`]).
enum Thermal<'a> {
    /// At most the limit.
    AtRest,
    /// Not given by the system (`thermal.rs`), and why: not held against the machine.
    NotGiven(&'a str),
    /// Its reading failed: not at rest.
    Unread,
    /// Over the limit: not at rest.
    Over(u64),
}

impl Thermal<'_> {
    /// Why the machine was not at rest, for a reading `when` (« before », « after ») the part
    /// `what`, `limit` the limit in force; none when the reading is not held against it.
    fn why(&self, when: &str, what: &str, limit: u64) -> Option<String> {
        match self {
            Thermal::AtRest | Thermal::NotGiven(_) => None,
            Thermal::Unread => Some(format!(
                "the thermal pressure {when} {what} could not be read"
            )),
            Thermal::Over(level) => Some(format!(
                "the thermal pressure {when} {what} was {level}, over the limit of {limit}"
            )),
        }
    }
}

/// The thermal pressure of `conditions` against `limit`.
fn thermal_at_rest(conditions: &Value, limit: u64) -> Thermal<'_> {
    match (
        conditions[THERMAL_LEVEL].as_u64(),
        conditions[THERMAL_UNREAD].as_str(),
    ) {
        (Some(level), _) if level <= limit => Thermal::AtRest,
        (None, Some(why)) => Thermal::NotGiven(why),
        (None, None) => Thermal::Unread,
        (Some(level), _) => Thermal::Over(level),
    }
}

/// Why the machine was not at rest around a part `what` of a run (« the launch », « the calm
/// starts »), from `readings` of its conditions ([`Machine::conditions`]), each named by when it
/// was taken: by the limits a run is judged by, `load_limit` % and `thermal_limit`, the same
/// rule as [`verdicts`]. A trial never is; in each reading, a load not read or at the limit or
/// over, a thermal pressure over the limit or whose reading failed, a compiler, Cargo or another
/// bench running. A thermal pressure the system does not give is not held against the machine.
/// Empty when at rest.
fn conditions_not_at_rest(
    trial: bool,
    load_limit: u64,
    thermal_limit: u64,
    what: &str,
    readings: &[(&str, &Value)],
) -> Vec<String> {
    let mut because = Vec::new();
    if trial {
        because.push(TRIAL_NOT_AT_REST.to_owned());
    }
    for &(when, conditions) in readings {
        match conditions[LOAD_PERCENT].as_u64() {
            None => because.push(format!("the load {when} {what} was not read")),
            Some(load) if load >= load_limit => because.push(format!(
                "the load {when} {what} was {load} %, the limit {load_limit} %"
            )),
            Some(_) => {}
        }
        because.extend(thermal_at_rest(conditions, thermal_limit).why(when, what, thermal_limit));
        for key in [COMPILERS_RUNNING, TOOLS_RUNNING] {
            let running = &conditions[key];
            if running.as_array().is_none_or(|r| !r.is_empty()) {
                because.push(format!("{key} {when} {what}: {running}"));
            }
        }
    }
    because
}

/// The command that runs the bench again from the root of the repository: the launch, then the
/// arguments as read. The result file is written relative to the root when it is under it,
/// from `"$HOME"` when it is under the home directory (the home is hidden in the result, the
/// line still runs), from `"${TMPDIR:-…}"` ([`TEMP_IN_A_SHELL`]) when it is under the system's
/// temporary folder (hidden as well), absolute otherwise.
fn replay_command(
    launch: &str,
    trial: bool,
    output: Option<&Path>,
    root: &Path,
    home: Option<&Path>,
) -> String {
    let mut line = launch.to_owned();
    if trial {
        line.push(' ');
        line.push_str(TRIAL_OPTION);
    }
    if let Some(path) = output {
        line.push(' ');
        line.push_str(OUTPUT_OPTION);
        line.push(' ');
        line.push_str(&output_word(path, root, home));
    }
    line
}

/// The file of a result `path` as a replayed command writes it, a shell word that runs where it
/// is replayed: relative to the root `root` when it is under it, from `"$HOME"` when it is under
/// the home directory `home`, from `"${TMPDIR:-…}"` (`TEMP_IN_A_SHELL`) when it is under the
/// system's temporary folder, absolute otherwise, quoted whole when it holds the home directory
/// or the user's name, so that a result that hides them later never makes a redirection of it.
/// The one writing of it, for a bench and for a tool that runs one.
pub fn output_word(path: &Path, root: &Path, home: Option<&Path>) -> String {
    place_word(path, root, home, quote_personal)
}

/// The word of the file `path`, as [`output_word`] writes it, an absolute path out of the home
/// directory and of the temporary folder given to `absolute`.
fn place_word(
    path: &Path,
    root: &Path,
    home: Option<&Path>,
    absolute: impl FnOnce(&str) -> String,
) -> String {
    if let Ok(inside) = path.strip_prefix(root) {
        quote(&inside.to_string_lossy())
    } else if let Some(home) = home.filter(|h| h.parent().is_some())
        && let Ok(inside) = path.strip_prefix(home)
    {
        format!("\"$HOME\"/{}", quote(&inside.to_string_lossy()))
    } else if let Some(inside) = temp_names()
        .iter()
        .find_map(|temp| path.strip_prefix(temp).ok())
    {
        // Under the temporary folder: written through its variable, so that the line replays
        // where `hide_personal` would write `<temp>`, which a shell reads as a redirection.
        format!("\"{TEMP_IN_A_SHELL}\"/{}", quote(&inside.to_string_lossy()))
    } else {
        absolute(&path.to_string_lossy())
    }
}

/// The system's temporary folder as a shell writes it in a replayed command: `TMPDIR`, or,
/// when it is not set, the folder the system takes then. On macOS that is still the user's own
/// folder (`/var/folders/…/T/`, which `getconf DARWIN_USER_TEMP_DIR` gives), not `/tmp`.
#[cfg(target_os = "macos")]
const TEMP_IN_A_SHELL: &str = "${TMPDIR:-$(getconf DARWIN_USER_TEMP_DIR)}";
/// The system's temporary folder as a shell writes it in a replayed command: `TMPDIR`, or `/tmp`
/// when it is not set.
#[cfg(not(target_os = "macos"))]
const TEMP_IN_A_SHELL: &str = "${TMPDIR:-/tmp}";

/// The prefix of the variables of the engine and its tools, which a result records.
pub const OWN_VARIABLE_PREFIX: &str = "T3DD_";

/// The variables of `variables` whose name starts with `prefix`, sorted by name: a result
/// writes them in one order, whatever the order the shell gave them in.
fn variables_named(
    variables: impl IntoIterator<Item = (std::ffi::OsString, std::ffi::OsString)>,
    prefix: &str,
) -> Map<String, Value> {
    let mut named: Map<String, Value> = variables
        .into_iter()
        .filter_map(|(name, value)| {
            let name = name.into_string().ok()?;
            name.starts_with(prefix)
                .then(|| (name, Value::String(value.to_string_lossy().into_owned())))
        })
        .collect();
    named.sort_keys();
    named
}

/// `text` into a file that does not exist yet: never over a file that appeared meanwhile.
pub fn write_new(target: &Path, text: &str) -> Result<(), String> {
    if let Some(folder) = target.parent() {
        fs::create_dir_all(folder).map_err(io_failed_on(folder))?;
    }
    let mut file = OpenOptions::new()
        .write(true)
        .create_new(true)
        .open(target)
        .map_err(io_failed_on(target))?;
    file.write_all(text.as_bytes())
        .map_err(io_failed_on(target))
}

/// Writes `value` to `path`, one field per line, ending with a line break, in place of what was
/// there: the output of a timed program, a raw result. Streamed through a buffer, never built
/// whole as a text first (a raw result is large).
pub fn write_json(path: &Path, value: &Value) -> Result<(), String> {
    File::create(path)
        .and_then(|mut file| stream_json(&mut file, value, true))
        .map_err(io_failed_on(path))
}

/// The JSON of `file`, or why it is not read, the file named: the one reading of a JSON file of
/// the benches (`TimedLaunch::params_file`, the control of `pair`, the output a measured program
/// writes, a result read back).
pub fn read_json(file: &Path) -> Result<Value, String> {
    std::fs::read_to_string(file)
        .map_err(|e| e.to_string())
        .and_then(|text| serde_json::from_str::<Value>(&text).map_err(|e| e.to_string()))
        .map_err(|e| said_on(file, &e))
}

/// Writes `value` to `out`, one field per line when `pretty`, ending with a line break: streamed
/// through a buffer, never built whole as a text first (a raw result is large), the buffer
/// emptied and its error returned. The one streamed writing of a JSON of the benches.
pub(crate) fn stream_json(
    out: &mut dyn std::io::Write,
    value: &Value,
    pretty: bool,
) -> std::io::Result<()> {
    let mut out = std::io::BufWriter::new(out);
    if pretty {
        serde_json::to_writer_pretty(&mut out, value)?;
    } else {
        serde_json::to_writer(&mut out, value)?;
    }
    writeln!(out)?;
    out.flush()
}

/// `path` without its `.` and `..`, read as written (an absolute path).
fn normalized(path: &Path) -> PathBuf {
    let mut out = PathBuf::new();
    for component in path.components() {
        match component {
            Component::CurDir => {}
            Component::ParentDir => {
                out.pop();
            }
            other => out.push(other),
        }
    }
    out
}

/// A measure goes anywhere but over an existing file; a trial nowhere under `bench/resultats/`
/// but in `brut/`, so that no trial is ever taken for a measure.
fn check_output(root: &Path, output: &Path, trial: bool) -> Result<(), Stop> {
    if output.exists() {
        return Err(refused(
            Reason::ResultExists,
            format!("the result exists already: {}", output.display()),
        ));
    }
    let results = root.join(RESULTS);
    let under = |folder: &Path| -> Result<bool, Stop> {
        // As the system resolves both: another case, a link or a second name of a folder is the
        // same folder.
        let folder = resolved(folder).map_err(Stop::Usage)?.folder;
        let output = resolved(output).map_err(Stop::Usage)?.folder;
        Ok(in_repository(&folder, &output))
    };
    if trial && under(&results)? && !under(&results.join(RAW))? {
        return Err(refused(
            Reason::TrialInResults,
            format!(
                "a trial is not a measure: write it outside {RESULTS}/ or in {RESULTS}/{RAW}/, \
                 not {}",
                output.display()
            ),
        ));
    }
    Ok(())
}

/// A measure whose settings choose the file `own` (a part, a variant) never takes the name of the
/// whole one, `full`, both relative to the root: a later reader would take it for the whole. Nor
/// does a measure whose lists `short` leave out a value of their default ([`list_text`]).
fn check_full_name(
    root: &Path,
    output: &Path,
    own: &str,
    full: &str,
    short: &[String],
) -> Result<(), Stop> {
    // The case of the name apart: on a disk that reads both as one file, it is the same name.
    let file = |path: &Path| {
        resolved(path)
            .map(|r| r.folder.as_os_str().to_ascii_lowercase())
            .map_err(Stop::Usage)
    };
    if (own == full && short.is_empty()) || file(output)? != file(&root.join(full))? {
        return Ok(());
    }
    if own == full {
        return Err(Stop::Usage(format!(
            "{full} is the name of the whole measure, and these settings leave out values of their \
             defaults: {}; give the result another name with {OUTPUT_OPTION}",
            short.join(", ")
        )));
    }
    Err(Stop::Usage(format!(
        "{full} is the name of the whole measure, and these settings measure a part or a variant: \
         without --output, the result goes to {own}"
    )))
}

/// The lock of the machine, held while this value lives: a file locked by the system, released
/// when the process ends, however it ends (Ctrl-C or a forced stop included): no lock is left
/// by a run that died.
///
/// The process that holds it is written beside it, in a file of its own (`holder_file`): on
/// some systems (Windows), a file locked cannot be read by another handle, so the lock file
/// itself could not tell a refused run who holds it. That file is removed at a normal end; a
/// run stopped by Ctrl-C or killed leaves it until the next run, which writes it again as soon
/// as it takes the lock. A run refused in the instant between the two may still read the old
/// number.
///
/// At a normal end the lock is released explicitly, before its file is closed. Closing alone would
/// not be enough: a process that another thread starts at that moment shares the open file until
/// it runs its program, and the lock would stay held for that instant, refusing the next run.
#[derive(Debug)]
pub struct MachineLock {
    file: File,
    holder: PathBuf,
}

impl MachineLock {
    /// The lock at `file`, or a refusal when another run holds it; the refusal names the
    /// process that holds it, read in its `holder_file`.
    pub fn take(file: &Path) -> Result<MachineLock, Stop> {
        // Built first: a holder that cannot be written drops it, which releases the lock.
        let lock = MachineLock {
            file: locked_or_refused(file)?,
            holder: holder_file(file),
        };
        // Written while the lock is held: no other run writes it meanwhile.
        fs::write(&lock.holder, std::process::id().to_string()).map_err(failed_on(&lock.holder))?;
        Ok(lock)
    }
}

/// Whether the machine is free: refused, as `MachineLock` refuses, when another run holds the
/// lock at `lock`, the process that holds it named; when it is free, the lock is released at
/// once, and the process that names its holder left as it is. For a tool that must not build
/// beside a measure, before it starts a bench that takes the lock itself: the bench refuses
/// then if another run took it meanwhile.
pub fn machine_free(lock: &Path) -> Result<(), Stop> {
    let handle = locked_or_refused(lock)?;
    // Released before the file is closed, as a [`MachineLock`] is.
    handle.unlock().map_err(failed_on(lock))
}

/// The file `file`, opened and locked; refused when another run holds the lock, with the process
/// that holds it, read in its `holder_file`: the one taking of the lock of the machine.
fn locked_or_refused(file: &Path) -> Result<File, Stop> {
    let handle = OpenOptions::new()
        .read(true)
        .write(true)
        .create(true)
        .truncate(false)
        .open(file)
        .map_err(failed_on(file))?;
    match handle.try_lock() {
        Ok(()) => Ok(handle),
        Err(TryLockError::WouldBlock) => {
            let process = fs::read_to_string(holder_file(file)).unwrap_or_default();
            let process = match process.trim() {
                "" => "not written yet".to_owned(),
                number => format!("process {number}"),
            };
            Err(refused(
                Reason::MachineLocked,
                format!(
                    "another bench holds the lock of the machine ({}), {process}",
                    file.display()
                ),
            ))
        }
        Err(TryLockError::Error(e)) => Err(failed_on(file)(e)),
    }
}

impl Drop for MachineLock {
    /// Removes the file that names the holder while the lock is still held, never the file of
    /// the next holder; then releases the lock.
    fn drop(&mut self) {
        let _gone = fs::remove_file(&self.holder);
        // A lock that cannot be released here is released by the system when the file is
        // closed, or at the latest when the process ends.
        let _released = self.file.unlock();
    }
}

/// The file that names the process holding the lock `lock`: beside it, its name and `.pid`.
fn holder_file(lock: &Path) -> PathBuf {
    let mut name = lock.as_os_str().to_owned();
    name.push(HOLDER_EXTENSION);
    PathBuf::from(name)
}

/// What [`holder_file`] adds to the name of the lock.
const HOLDER_EXTENSION: &str = ".pid";

/// One process as `ps` lists it.
struct Process {
    pid: u32,
    ppid: u32,
    /// Its `%cpu`: a decaying average over up to a minute, in percent of one core.
    cpu: f64,
    program: String,
}

/// Numbers the files [`OutputFile`] takes in the temporary folder, so that two threads of one
/// process never share one.
static NEXT_OUTPUT_FILE: AtomicUsize = AtomicUsize::new(0);

/// The start of the name of a file [`OutputFile`] takes in the temporary folder.
const OUTPUT_FILE_PREFIX: &str = "bench-runner-output";

/// Fixed (structure): how many names [`OutputFile::create`] tries before it gives up, each with
/// the next number. A name already taken is one an earlier process of the same number left
/// behind, so the next one is all but always free; past them, the reading goes through pipes.
/// Any finite bound does: it only keeps a folder full of such names from being tried without
/// end, and its value changes no result, the reading being the same through files or pipes; 8
/// is far above the one or two names a leftover file ever costs.
const OUTPUT_FILE_ATTEMPTS: usize = 8;

/// A new file of the temporary folder that receives a stream of a program. It is removed as
/// soon as it is open where the system allows it (Unix; Windows too, whose files the standard
/// library opens with the sharing that allows it), so that nothing is left even when this
/// process is stopped; a file that could not be removed then is removed when this is dropped.
struct OutputFile {
    file: File,
    left: Option<PathBuf>,
}

impl OutputFile {
    /// A new file of `folder` whose name ends with `stream`, never one that exists: a name taken
    /// makes it try the next number, at most [`OUTPUT_FILE_ATTEMPTS`] times; the first other
    /// error is given.
    fn create(folder: &Path, stream: &str) -> std::io::Result<Self> {
        let mut taken = std::io::Error::from(std::io::ErrorKind::AlreadyExists);
        for _ in 0..OUTPUT_FILE_ATTEMPTS {
            let number = NEXT_OUTPUT_FILE.fetch_add(1, Ordering::Relaxed);
            let path = folder.join(format!(
                "{OUTPUT_FILE_PREFIX}-{}-{number}-{stream}",
                std::process::id()
            ));
            match OpenOptions::new()
                .read(true)
                .write(true)
                .create_new(true)
                .open(&path)
            {
                Ok(file) => {
                    let left = fs::remove_file(&path).is_err().then_some(path);
                    return Ok(Self { file, left });
                }
                Err(error) if error.kind() == std::io::ErrorKind::AlreadyExists => taken = error,
                Err(error) => return Err(error),
            }
        }
        Err(taken)
    }

    /// A second handle on the file, given to the program.
    fn given(&self, program: &str) -> Result<File, String> {
        self.file.try_clone().map_err(|e| format!("{program}: {e}"))
    }

    /// What the file holds, from its start, trimmed, a byte that is not text read as a
    /// replacement character, as [`collect`] reads a stream.
    fn text(&mut self, program: &str) -> Result<String, String> {
        let mut bytes = Vec::new();
        self.file
            .seek(SeekFrom::Start(0))
            .and_then(|_| self.file.read_to_end(&mut bytes))
            .map_err(|e| format!("{program}: {e}"))?;
        Ok(String::from_utf8_lossy(&bytes).trim().to_owned())
    }
}

impl Drop for OutputFile {
    fn drop(&mut self) {
        if let Some(path) = &self.left {
            // A file that cannot be removed is left to the system's own cleaning of its
            // temporary folder: what was read does not depend on it.
            let _ = fs::remove_file(path);
        }
    }
}

/// What `command` printed, trimmed, read once it ended; its error, when it cannot run or fails,
/// with what it wrote on its error stream, as [`output_of`] says it.
///
/// The output and the error stream go through two files of the temporary folder
/// (`OutputFile`), never through pipes: the reading then waits for the end of `command` only.
/// A pipe is read to its end, which comes when every process that holds its writing side closed
/// it; on a system without an atomic close-on-exec pipe (macOS), a program another thread starts
/// in the same instant inherits that side and keeps the reading waiting for as long as it runs
/// (rust-lang/rust#95584). When the temporary folder takes no file (missing, read-only, full),
/// the reading goes through pipes ([`output_of`]): it never depends on that folder.
pub fn output_through_file(program: &str, command: &mut Command) -> Result<String, String> {
    output_through_file_in(&env::temp_dir(), program, command)
}

/// [`output_through_file`], its files in `folder`: a test gives a folder that takes no file.
fn output_through_file_in(
    folder: &Path,
    program: &str,
    command: &mut Command,
) -> Result<String, String> {
    let (Ok(mut output), Ok(mut errors)) = (
        OutputFile::create(folder, "out"),
        OutputFile::create(folder, "err"),
    ) else {
        return output_of(program, command);
    };
    let status = command
        .stdin(Stdio::null())
        .stdout(output.given(program)?)
        .stderr(errors.given(program)?)
        .status()
        .map_err(|e| format!("{program}: {e}"))?;
    if !status.success() {
        return Err(failed(program, status, &errors.text(program)?));
    }
    output.text(program)
}

/// The error of `program` that ended with `status`, having written `errors` on its error stream:
/// the one form of [`collect`] and [`output_through_file`].
fn failed(program: &str, status: ExitStatus, errors: &str) -> String {
    format!("{program}: {status}: {errors}")
}

/// Fixed (format): the columns of the listing of the load ([`processes`]): number, parent,
/// `%cpu`, and the program last, which may hold spaces. No start: a `ps` that would write it
/// another way never makes the load unreadable.
#[cfg(not(windows))]
const LOAD_COLUMNS: &str = "pid=,ppid=,%cpu=,comm=";

/// Fixed (format): the columns of the listing of the stop of a tree on a Unix other than Linux
/// (`ProcessList::read`): number, parent, group of processes, and the start last (`lstart`), read
/// whole, however many words `ps` writes it in.
#[cfg(not(any(windows, target_os = "linux")))]
const LINEAGE_COLUMNS: &str = "pid=,ppid=,pgid=,lstart=";

/// Fixed (standard): the time zone of a listing, UTC written as a POSIX `TZ` value: two readings
/// write a start the same way, even when the time zone of the machine changes between them.
#[cfg(not(windows))]
const LISTING_TIME_ZONE: &str = "UTC0";

/// Every process, from one `ps` ([`listing`]): a stop that reads the processes of a build is
/// never held by a program that inherited its reading.
#[cfg(not(windows))]
fn processes() -> Result<Vec<Process>, String> {
    parsed(&listing(LOAD_COLUMNS)?)
}

/// Every process, from the processes the management interface of Windows lists, read twice by
/// PowerShell ([`WINDOWS_LOAD_LISTING`]).
#[cfg(windows)]
fn processes() -> Result<Vec<Process>, String> {
    parsed(&powershell(WINDOWS_LOAD_LISTING)?)
}

/// What PowerShell writes of `script`, through a file ([`output_through_file`]).
#[cfg(windows)]
fn powershell(script: &str) -> Result<String, String> {
    output_through_file(
        "powershell",
        Command::new("powershell").args(["-NoProfile", "-NonInteractive", "-Command", script]),
    )
}

/// The text of one `ps` that lists every process with `columns`, read in the C locale and in UTC,
/// through a file ([`output_through_file`]).
#[cfg(not(windows))]
fn listing(columns: &str) -> Result<String, String> {
    output_through_file(
        "ps",
        Command::new("ps")
            .args(["-Ao", columns])
            .env("LC_ALL", "C")
            .env("TZ", LISTING_TIME_ZONE),
    )
}

/// The processes of `listing`, the text of [`processes`] ([`LOAD_COLUMNS`]).
fn parsed(listing: &str) -> Result<Vec<Process>, String> {
    filled_lines(listing)
        .map(|line| {
            let (pid, ppid, mut rest) = numbered(line)?;
            let Some(Ok(cpu)) = rest.next().map(str::parse::<f64>) else {
                return Err(unread_line(line));
            };
            Ok(Process {
                pid,
                ppid,
                cpu,
                program: rest.collect::<Vec<_>>().join(" "),
            })
        })
        .collect()
}

/// The lines of `listing` that hold something. PowerShell may open its output with a mark of the
/// order of the bytes, left out.
fn filled_lines(listing: &str) -> impl Iterator<Item = &str> {
    let listing = listing.strip_prefix(BYTE_ORDER_MARK).unwrap_or(listing);
    listing.lines().filter(|line| !line.trim().is_empty())
}

/// The number and the parent of a line of a listing of `ps` (its first two columns, in every
/// listing of this crate), and the words that follow them.
fn numbered(line: &str) -> Result<(u32, u32, std::str::SplitWhitespace<'_>), String> {
    let mut fields = line.split_whitespace();
    match (
        fields.next().map(str::parse::<u32>),
        fields.next().map(str::parse::<u32>),
    ) {
        (Some(Ok(pid)), Some(Ok(ppid))) => Ok((pid, ppid, fields)),
        _ => Err(unread_line(line)),
    }
}

/// The error of a line of a listing of the processes that does not read.
fn unread_line(line: &str) -> String {
    format!("cannot read the processes (read '{line}')")
}

/// A process as the stop of a tree reads it: its number and when it started, and the number of
/// its parent, as the reading checked it (`ppid`) and as the system wrote it (`raw_ppid`).
struct Lineage {
    start: ProcessStart,
    /// The parent, or the process's own number when the reading took the link for a stale one
    /// (Windows: a listed parent created after its child).
    ppid: u32,
    /// The parent the system wrote, never unlinked: the parent a link to a process no longer
    /// listed, or listed under another start, is judged by.
    raw_ppid: u32,
    /// The number of its group of processes, which a process keeps when its parent ends; none on
    /// Windows, which has none: a job object holds the tree there.
    group: Option<u32>,
    /// Its time of creation as a number, when the listing gives one (Windows): read once, never
    /// written as text and read again.
    created: Option<u64>,
}

impl Lineage {
    /// Whether this process is the child of one of `parents`. No parent is written as the
    /// process's own number, a link never followed.
    fn child_of(&self, parents: &BTreeSet<u32>) -> bool {
        self.start.pid != self.ppid && parents.contains(&self.ppid)
    }
}

/// A process seen at one reading: its number, and when it started. Two processes given the same
/// number one after the other are two values: the second started later.
#[derive(Clone, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ProcessStart {
    /// The number of the process.
    pub pid: u32,
    started: String,
}

/// A process the stop of a tree ended: its number and start, and an instant at or after its end,
/// in the units of the starts of the listing of Windows (100 ns since 1601, in UTC).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct EndedProcess {
    /// The process, as the reading that showed it gave it.
    pub start: ProcessStart,
    /// An instant at or after its end, on the clock of the listing: the time of the first
    /// reading made once its end was sent ([`ProcessList::read_at`]).
    pub ended_by: u64,
}

/// The processes of the machine at one reading, each with its parent and its start: what the
/// stop of a command and of what it started reads (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/`, `042-arret-d-un-essai-l-heure-de-depart-du-programme.md`). A
/// signal goes only to a process listed by a reading made just before it with the start it had
/// when it was first read ([`ProcessList::still_as_seen`]): a number the system gave again to
/// another process in between is never signalled.
pub struct ProcessList {
    members: Vec<Lineage>,
    /// The time of the reading, on the clock of its starts, when the listing gives it (Windows).
    read_at: Option<u64>,
}

impl ProcessList {
    /// The processes now, refused as unreadable when they do not hold this process: on Linux,
    /// from the files of the system (`/proc/<pid>/stat`, `proc_lineage`); on Windows, from
    /// the processes its management interface lists, read by PowerShell (`WINDOWS_LISTING`); on
    /// another Unix, from one `ps` (`LINEAGE_COLUMNS`). `ps` and PowerShell through files
    /// ([`output_through_file`]).
    pub fn read() -> Result<Self, String> {
        Self::read_here()?.holding(std::process::id())
    }

    /// The processes now, as this system lists them.
    #[cfg(target_os = "linux")]
    fn read_here() -> Result<Self, String> {
        proc_lineage(Path::new(PROC_FOLDER)).map(|members| Self {
            members,
            read_at: None,
        })
    }

    /// The processes now, as this system lists them.
    #[cfg(windows)]
    fn read_here() -> Result<Self, String> {
        windows_list(&powershell(WINDOWS_LISTING)?)
    }

    /// The processes now, as this system lists them.
    #[cfg(not(any(windows, target_os = "linux")))]
    fn read_here() -> Result<Self, String> {
        Self::from_listing(&listing(LINEAGE_COLUMNS)?)
    }

    /// This list, when it holds the process `own`, the one that reads it: a list that does not
    /// (empty, or cut short) is not one of the machine, and is refused as unreadable.
    fn holding(self, own: u32) -> Result<Self, String> {
        if self.members.iter().any(|p| p.start.pid == own) {
            Ok(self)
        } else {
            Err(format!(
                "cannot read the processes: the list does not hold this process ({own})"
            ))
        }
    }

    /// The processes `listing` holds, written as the listing of `ps` with `LINEAGE_COLUMNS`: on
    /// each line the number, the parent, the group, and the start, all the rest of the line, its
    /// words joined by one space: what [`ProcessList::read`] reads of the machine on a Unix other
    /// than Linux, or a test of a stop instead (`test_support::process_list`, behind the barriers
    /// of the aids of the tests).
    #[cfg(any(
        test,
        not(any(windows, target_os = "linux")),
        all(feature = "test-support", debug_assertions)
    ))]
    fn from_listing(listing: &str) -> Result<Self, String> {
        filled_lines(listing)
            .map(|line| {
                let (pid, ppid, mut rest) = numbered(line)?;
                let Some(Ok(group)) = rest.next().map(str::parse::<u32>) else {
                    return Err(unread_line(line));
                };
                let started = rest.collect::<Vec<_>>().join(" ");
                if started.is_empty() {
                    return Err(unread_line(line));
                }
                Ok(Lineage {
                    start: ProcessStart { pid, started },
                    ppid,
                    raw_ppid: ppid,
                    group: Some(group),
                    created: None,
                })
            })
            .collect::<Result<_, _>>()
            .map(|members| Self {
                members,
                read_at: None,
            })
    }

    /// The process `root`, every process of the group it leads, and every process they started, at
    /// any depth, each with its start: what to stop to stop a command with what it started. A
    /// process whose parent ended, given by the system to its first process, is no descendant of
    /// `root` any more; launched in a group of its own (`t3dd_process_transport::TreeHeld`),
    /// `root` still counts it by that group. Empty when `root` is not listed.
    pub fn tree_below(&self, root: u32) -> BTreeSet<ProcessStart> {
        let tree = tree_below(&self.members, root);
        self.members
            .iter()
            .filter(|p| tree.contains(&p.start.pid))
            .map(|p| p.start.clone())
            .collect()
    }

    /// The time of this reading, on the clock of its starts, when the listing gives it (Windows).
    pub fn read_at(&self) -> Option<u64> {
        self.read_at
    }

    /// The process this reading lists under the number `pid`, with its start.
    pub fn start_of(&self, pid: u32) -> Option<ProcessStart> {
        self.members
            .iter()
            .find(|p| p.start.pid == pid)
            .map(|p| p.start.clone())
    }

    /// The processes descending, at any depth, from the process `held` or from one of `ended`,
    /// each with its start, `held` and `ended` left out: what is left of a tree once its
    /// processes `ended` were ended, on Windows, whose starts are times of creation, numbers. A
    /// start that is not a number links nothing.
    ///
    /// - A child of `held`, a process whose number no other process can take (one the caller
    ///   holds open), is of the tree when created after `held_start`, when given.
    /// - A child of a process of `ended`, by the parent the system wrote, is of the tree when
    ///   created after it and, unless this reading still lists it with its start, no later than
    ///   its `ended_by`; and, when this reading lists its number with another start, before that
    ///   start: a process given the number of a parent once that parent ended was created after
    ///   it ended, and so were its children.
    /// - A child of a descendant found in this reading is of the tree when the reading kept the
    ///   link (`ppid`) and it was created after it.
    ///
    /// One pass over the reading builds a table of the children of each parent, and the tree is
    /// walked breadth first from `held` and `ended`: each process is looked at once.
    pub fn descendants_of(
        &self,
        held: u32,
        held_start: Option<&ProcessStart>,
        ended: &[EndedProcess],
    ) -> BTreeSet<ProcessStart> {
        /// What a parent of the walk is, and what its children must meet.
        enum Parent {
            Held {
                created: Option<u64>,
            },
            Ended {
                created: u64,
                ended_by: u64,
                listed: Option<u64>,
                still: bool,
            },
            Found {
                index: usize,
                created: u64,
            },
        }
        let mut children: HashMap<u32, Vec<usize>> = HashMap::new();
        let mut listed: HashMap<u32, usize> = HashMap::new();
        for (index, process) in self.members.iter().enumerate() {
            listed.insert(process.start.pid, index);
            if process.raw_ppid != process.start.pid {
                children.entry(process.raw_ppid).or_default().push(index);
            }
        }
        let ended_starts: HashSet<&ProcessStart> = ended.iter().map(|gone| &gone.start).collect();
        let parse = |start: &ProcessStart| start.started.parse::<u64>().ok();
        let mut walk: VecDeque<(u32, Parent)> = VecDeque::new();
        walk.push_back((
            held,
            Parent::Held {
                created: held_start.and_then(parse),
            },
        ));
        for gone in ended {
            let Some(parent_at) = parse(&gone.start) else {
                continue;
            };
            let now = listed
                .get(&gone.start.pid)
                .map(|&index| &self.members[index]);
            walk.push_back((
                gone.start.pid,
                Parent::Ended {
                    created: parent_at,
                    ended_by: gone.ended_by,
                    still: now.is_some_and(|p| p.start == gone.start),
                    listed: now
                        .filter(|p| p.start != gone.start)
                        .and_then(|p| parse(&p.start)),
                },
            ));
        }
        let mut found = vec![false; self.members.len()];
        while let Some((pid, parent)) = walk.pop_front() {
            for &index in children.get(&pid).map(Vec::as_slice).unwrap_or_default() {
                let process = &self.members[index];
                if found[index]
                    || process.start.pid == held
                    || ended_starts.contains(&process.start)
                {
                    continue;
                }
                let Some(child_at) = process.created else {
                    continue;
                };
                let of_the_tree = match parent {
                    Parent::Held { created } => created.is_none_or(|at| at < child_at),
                    Parent::Ended {
                        created,
                        ended_by,
                        listed,
                        still,
                    } => {
                        created < child_at
                            && (still || child_at <= ended_by)
                            && listed.is_none_or(|other| child_at < other)
                    }
                    Parent::Found { index: at, created } => {
                        self.members[at].start.pid == process.ppid && created < child_at
                    }
                };
                if of_the_tree {
                    found[index] = true;
                    walk.push_back((
                        process.start.pid,
                        Parent::Found {
                            index,
                            created: child_at,
                        },
                    ));
                }
            }
        }
        self.members
            .iter()
            .zip(found)
            .filter(|(_, found)| *found)
            .map(|(p, _)| p.start.clone())
            .collect()
    }

    /// The processes this reading lists as children of one of `parents`, each with its start.
    pub fn born_of(&self, parents: &BTreeSet<u32>) -> BTreeSet<ProcessStart> {
        self.members
            .iter()
            .filter(|p| p.child_of(parents))
            .map(|p| p.start.clone())
            .collect()
    }

    /// The processes of `seen` this reading lists under the same number with the same start: the
    /// ones still running. A process missing here has ended; a number listed with another start
    /// was given again, to another process, and is left out.
    pub fn still_as_seen(&self, seen: &BTreeSet<ProcessStart>) -> BTreeSet<ProcessStart> {
        self.members
            .iter()
            .filter(|now| seen.contains(&now.start))
            .map(|now| now.start.clone())
            .collect()
    }
}

/// Fixed (standard): the folder where Linux shows each process, one folder by number.
#[cfg(target_os = "linux")]
const PROC_FOLDER: &str = "/proc";

/// Fixed (format): the states of `/proc/<pid>/stat` that name a dead process: `X`, and `x` on
/// Linux 2.6.33 to 3.13 (`proc_pid_stat(5)`).
#[cfg(any(target_os = "linux", test))]
const DEAD_STATES: [&str; 2] = ["X", "x"];

/// Fixed (format): the group Linux writes in `/proc/<pid>/stat` for a process it has already
/// taken out of its groups, whatever the state it read just before.
#[cfg(any(target_os = "linux", test))]
const NO_GROUP: &str = "-1";

/// Fixed (format): the field of `/proc/<pid>/stat` that holds the number of the group of
/// processes, `pgrp`.
#[cfg(any(target_os = "linux", test))]
const GROUP_FIELD: usize = 5;

/// Fixed (format): the field of `/proc/<pid>/stat` that holds the start of the process,
/// `starttime`, in ticks of the clock since the start of the system: exact, and the same at each
/// reading.
#[cfg(any(target_os = "linux", test))]
const START_FIELD: usize = 22;

/// Fixed (format): the first field of `/proc/<pid>/stat` after the name of the program (field 2,
/// between parentheses), the state of the process: the first [`stat_fields_after_name`] gives.
/// Fields are counted from 1, as `proc_pid_stat(5)` counts them.
pub const STAT_FIRST_FIELD_AFTER_NAME: usize = 3;

/// The number of the process (field 1) of a line of `/proc/<pid>/stat`, read as the system wrote
/// it, in bytes, and its fields after the name of the program, the first of them field
/// [`STAT_FIRST_FIELD_AFTER_NAME`]. The name, field 2, is between parentheses and may hold any
/// byte, spaces, parentheses and bytes that are not text included: the line is cut at its last
/// `)`, and only the number, before the first `(`, and what follows the name are read as text.
/// None for a line without a number before a name between parentheses. The one reading of such a
/// line, for the stop of a tree and for a bench that reads the time of a process.
pub fn stat_fields_after_name(line: &[u8]) -> Option<(u32, std::str::SplitWhitespace<'_>)> {
    let name_start = line.iter().position(|&byte| byte == b'(')?;
    let name_end = line.iter().rposition(|&byte| byte == b')')?;
    let pid = std::str::from_utf8(line.get(..name_start)?)
        .ok()?
        .trim()
        .parse::<u32>()
        .ok()?;
    let after_name = std::str::from_utf8(line.get(name_end.checked_add(1)?..)?).ok()?;
    (name_start < name_end).then(|| (pid, after_name.split_whitespace()))
}

/// The processes `folder` shows, a folder by number each holding its `stat` file, as Linux shows
/// them under `/proc`: each read in one reading of its own file, in bytes, with its parent and
/// its start together. A process that ends between the listing of the folder and the end of the
/// reading of its file is not listed: its file no longer reads, or says it dead.
#[cfg(any(target_os = "linux", test))]
fn proc_lineage(folder: &Path) -> Result<Vec<Lineage>, String> {
    let entries = fs::read_dir(folder).map_err(io_failed_on(folder))?;
    let mut members = Vec::new();
    // One path and one buffer, reused for every process.
    let mut path = folder.to_path_buf();
    let mut bytes = Vec::new();
    for entry in entries {
        let entry = entry.map_err(io_failed_on(folder))?;
        let name = entry.file_name();
        if name.to_str().and_then(|n| n.parse::<u32>().ok()).is_none() {
            continue;
        }
        path.push(&name);
        path.push("stat");
        bytes.clear();
        // A file that no longer reads is a process that ended since the folder was listed.
        let read = File::open(&path).and_then(|mut file| file.read_to_end(&mut bytes));
        path.pop();
        path.pop();
        if read.is_ok() {
            members.extend(stat_lineage(&bytes)?);
        }
    }
    Ok(members)
}

/// The process `/proc/<pid>/stat` describes in `line` ([`stat_fields_after_name`]); `None` for one
/// that has ended ([`DEAD_STATES`], [`NO_GROUP`]).
#[cfg(any(target_os = "linux", test))]
fn stat_lineage(line: &[u8]) -> Result<Option<Lineage>, String> {
    let unread = || unread_line(String::from_utf8_lossy(line).trim());
    // The fields are walked once, in order: the state, the parent, the group, then the start.
    let (pid, mut fields) = stat_fields_after_name(line).ok_or_else(unread)?;
    let state = fields.next().ok_or_else(unread)?;
    let ppid = fields
        .next()
        .and_then(|f| f.parse::<u32>().ok())
        .ok_or_else(unread)?;
    let group = fields
        .next()
        .map(|f| (f != NO_GROUP).then(|| f.parse::<u32>()).transpose())
        .and_then(Result::ok)
        .ok_or_else(unread)?;
    let started = fields
        .nth(START_FIELD - GROUP_FIELD - 1)
        .filter(|f| f.parse::<u64>().is_ok())
        .ok_or_else(unread)?;
    if group.is_none() || DEAD_STATES.contains(&state) {
        return Ok(None);
    }
    Ok(Some(Lineage {
        start: ProcessStart {
            pid,
            started: started.to_owned(),
        },
        ppid,
        raw_ppid: ppid,
        group,
        created: None,
    }))
}

/// `root`, the processes of the group `root` leads, and their descendants in `listing`, by number,
/// when `root` is in it. A group bears the number of its leader: the members of the group `root`
/// was born in, another's, are not taken.
fn tree_below(listing: &[Lineage], root: u32) -> BTreeSet<u32> {
    if !listing.iter().any(|p| p.start.pid == root) {
        return BTreeSet::new();
    }
    let led = listing.iter().filter(|p| p.group == Some(root));
    descendants(listing, led.map(|p| p.start.pid).chain([root]).collect())
}

/// `parents` and their descendants in `listing`, by number, `parents` listed or not.
fn descendants(listing: &[Lineage], parents: BTreeSet<u32>) -> BTreeSet<u32> {
    let mut tree = parents;
    // A process whose parent is in the tree is in it; read again until nothing is added, the
    // listing being in no order of parents.
    loop {
        let before = tree.len();
        for p in listing {
            if p.child_of(&tree) {
                tree.insert(p.start.pid);
            }
        }
        if tree.len() == before {
            return tree;
        }
    }
}

/// Fixed (format): what PowerShell runs to list the processes on Windows: first the time of the
/// reading, then on each line the number, the number of the parent, and the time of creation,
/// all in units of 100 ns since 1601, in UTC (`ToFileTimeUtc`), on the one clock of the system,
/// written the same way by two readings (a time of creation comes from a `CIM_DATETIME`, to the
/// microsecond at best); 0 for a process the system gives no creation
/// time (the idle process). The time of the reading is taken before the list: it is at or after
/// the end of every process ended before the reading began.
#[cfg(windows)]
const WINDOWS_LISTING: &str = "[DateTime]::UtcNow.ToFileTimeUtc(); \
     Get-CimInstance Win32_Process | ForEach-Object { '{0} {1} {2}' -f \
     $_.ProcessId, $_.ParentProcessId, $(if ($_.CreationDate) { \
     $_.CreationDate.ToFileTimeUtc() } else { 0 }) }";

/// Fixed (format): the listing of the load on Windows, in the form of `LOAD_COLUMNS`: number,
/// parent, share of one core, and the program last. Windows gives no such share: the time each
/// process spent on the processor (kernel and user, in units of 100 ns) is read twice, one second
/// apart, and divided by the time between the ends of the two readings on the same clock. A parent
/// created after its child is a stranger given its number ([`windows_list`]): it is written 0. The
/// formatted
/// counters of the system are not read: they stop at 100 % for a program on several cores. The
/// ending `.exe` is left out, as the names of the settings are. Not a setting: `ps` averages over
/// a time of its own too, and the limit of the load is the setting.
#[cfg(windows)]
const WINDOWS_LOAD_LISTING: &str = "$spent = @{}; $born = @{}; \
     $first = @(Get-CimInstance Win32_Process); $from = [DateTime]::UtcNow; \
     $first | ForEach-Object { $spent[$_.ProcessId] = $_.KernelModeTime + $_.UserModeTime }; \
     Start-Sleep -Seconds 1; \
     $second = @(Get-CimInstance Win32_Process); $to = [DateTime]::UtcNow; \
     $second | ForEach-Object { $born[$_.ProcessId] = $_.CreationDate }; \
     $second | Where-Object { $_.ProcessId -ne 0 } | ForEach-Object { \
     $parent = $_.ParentProcessId; \
     if ($_.CreationDate -and $born[$parent] -gt $_.CreationDate) { $parent = 0 }; \
     $more = $_.KernelModeTime + $_.UserModeTime - $spent[$_.ProcessId]; \
     [string]::Format([Globalization.CultureInfo]::InvariantCulture, '{0} {1} {2:F1} {3}', \
     $_.ProcessId, $parent, 100.0 * [Math]::Max(0, $more) / ($to - $from).Ticks, \
     ($_.Name -replace '\\.exe$', '')) }";

/// Fixed (standard): the mark of the order of the bytes that may open a text of Unicode, which
/// Windows PowerShell writes at the head of an output in UTF-8: the one of the tooling.
pub const BYTE_ORDER_MARK: char = '\u{feff}';

/// The processes of `listing`, the text of `WINDOWS_LISTING`, and the time of the reading, its
/// first line. Windows gives no other parent to
/// a process whose parent ended: the number of the parent stays, and may name a later process
/// given that number. A parent created after its child is such a stranger, and the child is then
/// read as having no parent (the rule the documentation of `Win32_Process` gives for
/// `ParentProcessId`): the rule that confirms a link on Windows, applied only when both times are
/// known (0 is a time the system did not give).
#[cfg(any(windows, test, all(feature = "test-support", debug_assertions)))]
fn windows_list(listing: &str) -> Result<ProcessList, String> {
    let mut lines = filled_lines(listing);
    let read_at = lines
        .next()
        .map(|line| line.trim().parse::<u64>().map_err(|_| unread_line(line)))
        .transpose()?;
    let read: Vec<(u32, u32, u64)> = lines
        .map(|line| {
            let (pid, ppid, mut rest) = numbered(line)?;
            match (rest.next().map(str::parse::<u64>), rest.next()) {
                (Some(Ok(created)), None) => Ok((pid, ppid, created)),
                _ => Err(unread_line(line)),
            }
        })
        .collect::<Result<_, _>>()?;
    let created: HashMap<u32, u64> = read.iter().map(|&(pid, _, at)| (pid, at)).collect();
    let members = read
        .iter()
        .map(|&(pid, ppid, at)| Lineage {
            start: ProcessStart {
                pid,
                started: at.to_string(),
            },
            // No parent is written as the process's own number, a link `Lineage::child_of` never
            // follows.
            ppid: match created.get(&ppid) {
                Some(&parent_at) if at != 0 && parent_at != 0 && parent_at > at => pid,
                _ => ppid,
            },
            raw_ppid: ppid,
            group: None,
            created: Some(at),
        })
        .collect();
    Ok(ProcessList { members, read_at })
}

/// This process and the ones that launched it: a launcher that waits for the bench (a shell, a
/// `cargo` that did not replace itself) is not a build that would disturb it.
fn ancestors(listing: &[Process]) -> HashSet<u32> {
    let parents: HashMap<u32, u32> = listing.iter().map(|p| (p.pid, p.ppid)).collect();
    let mut chain = HashSet::new();
    let mut pid = std::process::id();
    while pid > 1 && chain.insert(pid) {
        pid = parents.get(&pid).copied().unwrap_or(0);
    }
    chain
}

/// The programs of `listing` named in `names`, launchers of this run excepted, each by its
/// number and the name it is recognised by: the last part of the path of its executable, never
/// the path (`clang`, not the `Xcode.app` that holds it).
fn running(listing: &[Process], ancestors: &HashSet<u32>, names: &[String]) -> Vec<String> {
    listing
        .iter()
        .filter_map(|p| {
            let name = p.program.rsplit('/').next().unwrap_or(&p.program);
            (!ancestors.contains(&p.pid) && names.iter().any(|n| n == name))
                .then(|| format!("{} {name}", p.pid))
        })
        .collect()
}

/// The suffix of an application package of macOS, a folder that holds a program.
const APP_PACKAGE: &str = ".app";

/// What the list of the busiest programs keeps of a program `ps` lists by the path of its
/// executable: its name, never its path, since no path of the machine goes into a file of the
/// repository (`/Applications/…`, `/opt/homebrew/Cellar/<version>/…`, a home folder); DEC-103
/// asks only that the busy processes be read. The name of the innermost application package
/// that holds it (`Safari.app`; the package says what the program is, its executable may be a
/// generic one, `Electron`), otherwise the last part of the path. A name without a path is kept
/// as it is.
fn program_name(program: &str) -> &str {
    let mut parts = program.rsplit('/');
    let last = parts.next().unwrap_or(program);
    parts
        .find(|part| part.len() > APP_PACKAGE.len() && part.ends_with(APP_PACKAGE))
        .unwrap_or(last)
}

/// The files of the working tree with changes, as `git status --porcelain` lists them.
fn tree_changes(root: &Path) -> Vec<String> {
    match git(root, &["status", "--porcelain"]) {
        Ok(text) => text.lines().map(str::to_owned).collect(),
        Err(error) => vec![format!("unreadable: {error}")],
    }
}

/// Any run refuses when the processes cannot be read, or when another bench or a measured program
/// runs; then a trial goes on and its result lists what ran; a measure refuses when a compiler runs
/// and is not allowed, or when the tree has changes.
fn refuse_unless_alone(
    trial: bool,
    allow_compilers: bool,
    running: &Running,
    changes: &[String],
) -> Result<(), Stop> {
    if let Some(error) = &running.unread {
        return Err(processes_unread(error));
    }
    if !running.tools.is_empty() {
        return Err(refused(
            Reason::MachineLocked,
            format!(
                "the build-time tool, another bench or a measured program is running; one bench \
                 at a time: {}",
                running.tools.join(", ")
            ),
        ));
    }
    if trial {
        return Ok(());
    }
    if !running.compilers.is_empty() && !allow_compilers {
        return Err(refused(
            Reason::CompilerRunning,
            format!(
                "a compiler or Cargo is running: {}; to measure all the same (DEC-103), allow it \
                 ({}={ALLOWED}, or the setting {} of the build-time tool)",
                running.compilers.join(", "),
                ALLOW_COMPILERS.variable,
                ALLOW_COMPILERS.key
            ),
        ));
    }
    if !changes.is_empty() {
        return Err(refused(
            Reason::TreeChanged,
            format!(
                "the working tree has changes; a measure is taken on a commit:\n{}",
                changes.join("\n")
            ),
        ));
    }
    Ok(())
}

/// The total load of the other programs in `listing`, in percent of one core: the sum of their
/// `%cpu`, as `ps` gives it on macOS (a decaying average over up to a minute, behind the
/// machine).
fn load(listing: &[Process]) -> u64 {
    let me = std::process::id();
    let sum: f64 = listing.iter().filter(|p| p.pid != me).map(|p| p.cpu).sum();
    // A sum of non-negative shares, truncated to a whole percent as the limit is written.
    sum as u64
}

/// What the wait for a quiet machine saw.
pub struct Wait {
    waited_seconds: u64,
    load_at_start: u64,
    quiet: bool,
}

impl Wait {
    fn to_json(&self) -> Value {
        json!({
            "waited_seconds": self.waited_seconds,
            "load_percent_at_start": self.load_at_start,
            "quiet": self.quiet,
        })
    }
}

/// One look at the load that makes a run wait for a quiet machine: how long it waited so far,
/// the load read, and the limit it waits under, in percent of one core.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct WaitLook {
    /// The seconds waited before this look.
    pub waited_seconds: u64,
    /// The load the other programs take, in percent of one core.
    pub load_percent: u64,
    /// The load limit, in percent of one core.
    pub limit_percent: u64,
}

/// Waits for the load under its limit, at most the longest wait; a trial does not wait. Each
/// look at a load that makes it wait goes to `watch`, before the pause.
fn wait_for_quiet(
    settings: &MachineSettings,
    trial: bool,
    watch: &mut dyn FnMut(WaitLook),
) -> Result<Wait, Stop> {
    let read = || {
        processes().map(|listing| load(&listing)).map_err(|e| {
            Stop::Load(format!(
                "cannot read the load of the machine: {e} ({})",
                Reason::LoadUnreadable.name()
            ))
        })
    };
    let limit = settings.load_limit_percent();
    let mut waited = 0;
    let mut load = read()?;
    while !trial && load >= limit && waited < settings.wait_limit {
        watch(WaitLook {
            waited_seconds: waited,
            load_percent: load,
            limit_percent: limit,
        });
        thread::sleep(Duration::from_secs(settings.poll));
        waited += settings.poll;
        load = read()?;
    }
    Ok(Wait {
        waited_seconds: waited,
        load_at_start: load,
        quiet: load < limit,
    })
}

/// The programs running that make a run refuse, launchers of this run excepted.
struct Running {
    /// Compilers and Cargo: they stop a measure unless allowed.
    compilers: Vec<String>,
    /// The build-time tool, another bench, or a program the bench measures: they always stop
    /// a run.
    tools: Vec<String>,
    /// Why the processes could not be read: the programs running are then not known to be none.
    unread: Option<String>,
}

/// The refusal of a run whose machine does not give its processes, for `error`.
fn processes_unread(error: &str) -> Stop {
    Stop::Load(format!(
        "cannot read the processes of the machine: {error} ({})",
        Reason::LoadUnreadable.name()
    ))
}

/// The machine a run measures on, and what it watches there.
#[derive(Clone)]
pub struct Machine {
    ancestors: HashSet<u32>,
    compilers: Vec<String>,
    tools: Vec<String>,
    listed: usize,
}

impl Machine {
    /// The conditions of the machine now: load (by `ps`, and the averages of `vm.loadavg`),
    /// thermal pressure (as the system gives it, or said not read: `thermal.rs`), power,
    /// energy mode, busiest programs, compilers running, and the other benches or measured
    /// programs running.
    pub fn conditions(&self) -> Value {
        self.read().0
    }

    /// The programs of `listing` that make a run refuse.
    fn running(&self, listing: &[Process]) -> Running {
        Running {
            compilers: running(listing, &self.ancestors, &self.compilers),
            tools: running(listing, &self.ancestors, &self.tools),
            unread: None,
        }
    }

    /// The conditions, and the programs running that make a run refuse.
    fn read(&self) -> (Value, Running) {
        let pmset = |args: &[&str]| start("pmset", Command::new("pmset").args(args));
        let (energy, power, thermal) = (
            pmset(&["-g"]),
            pmset(&["-g", "batt"]),
            pmset(&["-g", "therm"]),
        );
        let averages = start("sysctl", Command::new("sysctl").args(["-n", "vm.loadavg"]));
        let pressure = thermal::start();
        let listing = processes();
        let lines = |result: Result<String, String>| -> Value {
            match result {
                Ok(out) => out.lines().map(str::to_owned).collect(),
                Err(error) => json!({ "error": error }),
            }
        };
        let energy = collect("pmset", energy).map(|all| {
            all.lines()
                .filter(|line| line.to_lowercase().contains("powermode"))
                .collect::<Vec<_>>()
                .join("\n")
        });
        let (load_percent, busiest, running) = match &listing {
            Ok(all) => (
                json!(load(all)),
                json!(busiest(all, self.listed)),
                self.running(all),
            ),
            Err(error) => (
                Value::Null,
                json!({ "error": error }),
                Running {
                    compilers: Vec::new(),
                    tools: Vec::new(),
                    unread: Some(error.clone()),
                },
            ),
        };
        // Unread, the programs running are not known to be none: the conditions say it.
        let written = |programs: &[String]| match &running.unread {
            Some(error) => json!([format!("unknown: {error}")]),
            None => json!(programs),
        };
        let pressure = pressure.finish();
        let conditions = json!({
            LOAD_PERCENT: load_percent,
            "load_averages_1_5_15_minutes": collect("sysctl", averages).map(|t| load_averages(&t)).unwrap_or(Value::Null),
            THERMAL_LEVEL: pressure.level,
            THERMAL_UNREAD: pressure.unread,
            "thermal_pressure_read_with": pressure.read_with,
            "thermal_zones": pressure.zones,
            "power": lines(collect("pmset", power)),
            "energy_mode": lines(energy),
            "thermal": lines(collect("pmset", thermal)),
            "busiest_processes": busiest,
            COMPILERS_RUNNING: written(&running.compilers),
            TOOLS_RUNNING: written(&running.tools),
        });
        (conditions, running)
    }
}

/// The `count` busiest programs of `listing`, the busiest first, each with its `%cpu` and its
/// name ([`program_name`]).
fn busiest(listing: &[Process], count: usize) -> Vec<String> {
    // Only the busiest few are sorted: the listing holds every process.
    let busiest_first = |a: &&Process, b: &&Process| b.cpu.total_cmp(&a.cpu);
    let mut busiest: Vec<&Process> = listing.iter().collect();
    if count < busiest.len() {
        busiest.select_nth_unstable_by(count, busiest_first);
        busiest.truncate(count);
    }
    busiest.sort_by(busiest_first);
    busiest
        .iter()
        .map(|p| format!("{:.1} {}", p.cpu, program_name(&p.program)))
        .collect()
}

/// The three numbers of `vm.loadavg` (`{ 1.23 4.56 7.89 }`).
fn load_averages(text: &str) -> Value {
    text.split_whitespace()
        .filter_map(|word| word.parse::<f64>().ok())
        .collect()
}

/// The machine as a result writes it (`machine` of the envelope): its model, its chip, its cores
/// of performance and of efficiency, its memory, its system and the version and build of it.
/// The one reading of it, for the envelope and for a bench that compares a result with this
/// machine (`ordonnanceur`, its control).
pub fn machine_facts() -> Value {
    let sysctl = |key: &str| text("sysctl", &["-n", key]).unwrap_or_else(|e| e);
    let sw = |flag: &str| text("sw_vers", &[flag]).unwrap_or_else(|e| e);
    json!({
        "model": sysctl("hw.model"),
        "chip": sysctl("machdep.cpu.brand_string"),
        "performance_cores": sysctl(PERFORMANCE_CORES_KEY),
        "efficiency_cores": sysctl("hw.perflevel1.physicalcpu"),
        "memory_bytes": sysctl(MEMORY_BYTES_KEY),
        "os": { "name": sw("-productName"), "version": sw("-productVersion"), "build": sw("-buildVersion") },
    })
}

/// What git prints in `folder`, run as [`git_command`] makes it; its error, when it fails.
pub fn git(folder: &Path, args: &[&str]) -> Result<String, String> {
    output_of("git", git_command(folder).args(args))
}

/// A git command that acts on the repository of `folder` (given as `-C`, so that an error of
/// git names it), with no optional lock (it never takes `index.lock`, never rewrites the index:
/// another session's `git add` or `git commit` there is not disturbed), and none of the
/// variables that would point it elsewhere: the one way the benches and the build-time tool run
/// git, for [`git`] and for a bench that reads git's output as a stream.
pub fn git_command(folder: &Path) -> Command {
    let mut command = Command::new("git");
    for variable in GIT_REDIRECTING_VARIABLES {
        command.env_remove(variable);
    }
    command.arg("--no-optional-locks").arg("-C").arg(folder);
    command
}

/// What `program` prints, trimmed; its error, when it cannot run or fails.
pub fn text(program: &str, args: &[&str]) -> Result<String, String> {
    output_of(program, Command::new(program).args(args))
}

/// The cases of `next`, a later run of the same `of` (a build, a variant), each with the case of
/// `base` of the same rank, both runs holding `cases`: refused when one has none, when their
/// counts differ, or when two cases of the same rank do not have the same `id`. A missing case is
/// a failure, never a skip. The one pairing of the runs of the benches that merge them.
pub fn paired_cases<'a>(
    base: &'a mut Value,
    next: &'a Value,
    of: &str,
) -> Result<Vec<(&'a mut Value, &'a Value)>, String> {
    let (Some(cases), Some(others)) = (base["cases"].as_array_mut(), next["cases"].as_array())
    else {
        return Err("a run has no cases".into());
    };
    if cases.len() != others.len() {
        return Err(format!("two runs of a {of} have different cases"));
    }
    cases
        .iter_mut()
        .zip(others)
        .map(|(case, other)| {
            if case["id"] == other["id"] {
                Ok((case, other))
            } else {
                Err(format!(
                    "two runs differ: {} and {}",
                    case["id"], other["id"]
                ))
            }
        })
        .collect()
}

/// Adds the samples of `other`, a later run of the same timing, to `timing`: its samples under
/// `samples_key`, its passes per sample, and how many samples that run gave (`samples_per_run`),
/// the lists of a timing merged over its runs.
pub fn merge_samples(timing: &mut Value, other: &Value, samples_key: &str) -> Result<(), String> {
    let samples = other[samples_key]
        .as_array()
        .ok_or_else(|| format!("a run has no {samples_key}"))?;
    let count = samples.len();
    for (key, values) in [
        (samples_key, samples.clone()),
        (
            "passes_per_sample",
            vec![other["passes_per_sample"].clone()],
        ),
        ("samples_per_run", vec![json!(count)]),
    ] {
        timing[key]
            .as_array_mut()
            .ok_or_else(|| format!("a merged timing has no list {key}"))?
            .extend(values);
    }
    Ok(())
}

/// Several checks, each `Some(held)` when measured, `None` when not: false as soon as one measured
/// does not hold, otherwise unknown as soon as one is missing, otherwise true.
pub fn all_of(checks: &[Option<bool>]) -> Option<bool> {
    if checks.contains(&Some(false)) {
        Some(false)
    } else if checks.contains(&None) {
        None
    } else {
        Some(true)
    }
}

/// `values` written in turn, `separator` between two: a list of numbers as one argument of a
/// measured program, a part of the name of a result, a text.
pub fn joined(values: &[u64], separator: &str) -> String {
    values
        .iter()
        .map(u64::to_string)
        .collect::<Vec<_>>()
        .join(separator)
}

/// The key of `sysctl` that gives the physical cores of the fastest level, on the systems of
/// Apple.
pub const PERFORMANCE_CORES_KEY: &str = "hw.perflevel0.physicalcpu";
/// The key of `sysctl` that gives the logical cores of the fastest level, on the systems of Apple.
pub const PERFORMANCE_LOGICAL_CORES_KEY: &str = "hw.perflevel0.logicalcpu";
/// The key of `sysctl` that gives the count of levels of cores, on the systems of Apple.
pub const CORE_LEVELS_KEY: &str = "hw.nperflevels";
/// The key of `sysctl` that gives the cache line, in bytes (macOS and the BSDs).
pub const CACHE_LINE_KEY: &str = "hw.cachelinesize";
/// The key of `sysctl` that gives the memory of the machine, in bytes, on the systems of Apple.
pub const MEMORY_BYTES_KEY: &str = "hw.memsize";

/// The whole number the system gives for `key` (`sysctl -n`, on macOS and the BSDs); `None` when
/// it is not read or not a number.
pub fn sysctl_number(key: &str) -> Option<u64> {
    text("sysctl", &["-n", key]).ok()?.parse().ok()
}

/// [`text`], run in `folder`.
pub fn text_in(folder: &Path, program: &str, args: &[&str]) -> Result<String, String> {
    output_of(program, &mut command_in(folder, program, args))
}

/// `program` with `args`, to run in `folder`: the one way this library builds such a command,
/// for [`text_in`] and for the reads of the compiler of `cpu.rs` that run together.
fn command_in(folder: &Path, program: &str, args: &[&str]) -> Command {
    let mut command = Command::new(program);
    command.args(args).current_dir(folder);
    command
}

/// What `command` prints, trimmed; its error, when it cannot run or fails.
pub fn output_of(program: &str, command: &mut Command) -> Result<String, String> {
    collect(program, start(program, command))
}

/// `command` started with its output captured, for [`collect`]: several can run together.
fn start(program: &str, command: &mut Command) -> Result<Child, String> {
    command
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped())
        .spawn()
        .map_err(|e| format!("{program}: {e}"))
}

/// What `command` prints, then what it writes on its error output though it succeeds, both
/// trimmed; its error, when it cannot run or fails: [`output_of`] when the error output counts.
pub fn outputs_of(program: &str, command: &mut Command) -> Result<(String, String), String> {
    collect_with_errors(program, start(program, command))
}

/// What a started `program` prints, trimmed; its error, when it cannot run or fails.
fn collect(program: &str, child: Result<Child, String>) -> Result<String, String> {
    collect_with_errors(program, child).map(|(printed, _)| printed)
}

/// What a started `program` prints, then what it writes on its error output though it succeeds
/// (a warning), both trimmed; its error, when it cannot run or fails.
fn collect_with_errors(
    program: &str,
    child: Result<Child, String>,
) -> Result<(String, String), String> {
    let output = child?
        .wait_with_output()
        .map_err(|e| format!("{program}: {e}"))?;
    let errors = String::from_utf8_lossy(&output.stderr).trim().to_owned();
    if !output.status.success() {
        return Err(failed(program, output.status, &errors));
    }
    Ok((
        String::from_utf8_lossy(&output.stdout).trim().to_owned(),
        errors,
    ))
}

/// What a step of a bench reads that an earlier step wrote (`what`: the settings, the CPU level,
/// a build): refused, `what` named, when that step did not run, which only a fault of the bench's
/// order does (`not_read_before`).
pub fn read_before<'a, T>(slot: &'a Option<T>, what: &str) -> Result<&'a T, Stop> {
    slot.as_ref().ok_or_else(|| not_read_before(what))
}

/// Adds to `command` its part `part` and the settings `params` it is given ([`PART_OPTION`],
/// [`PARAMS`]): the one writing of a launch of a part of a measured program, whatever launches
/// it; the caller adds what else it gives.
pub fn add_part<'c>(command: &'c mut Command, part: &str, params: &str) -> &'c mut Command {
    command.args([PART_OPTION, part, PARAMS, params])
}

/// What names the settings of a bench, which [`Bench::settings`] read, in the refusal of
/// [`read_before`]: the one name of them for every bench.
pub const THE_SETTINGS: &str = "the settings";
/// What names the CPU level of a build in the refusal of [`read_before`]: the one name of it for
/// every bench.
pub const THE_CPU_LEVEL: &str = "the CPU level";

/// The refusal of a name of the kind `kind` (a part, a mode, a shape…) that is none of those
/// known: `unknown <kind> '<name>'`, the one writing of it for the benches and their measured
/// programs.
pub fn unknown(kind: &str, name: &str) -> String {
    format!("unknown {kind} '{name}'")
}

/// [`unknown`] in a measured program, which lists the words it knows at the head of its source:
/// `unknown <kind> '<name>'; see the head of src/main.rs`.
pub fn unknown_in_program(kind: &str, name: &str) -> String {
    format!("{}; see the head of src/main.rs", unknown(kind, name))
}

/// [`unknown`], then the names known (`known`, as the caller lists them): `unknown <kind>
/// '<name>'; known: <known>`.
pub fn unknown_among(kind: &str, name: &str, known: &str) -> String {
    format!("{}; known: {known}", unknown(kind, name))
}

/// The refusal of a step that reads `what` (the settings, the CPU level, a build) before the
/// step that writes it ran: only a fault of the bench's order; `what` named, so that the fault
/// is found.
pub(crate) fn not_read_before(what: &str) -> Stop {
    Stop::Failed(format!("{what}: read before the step that writes it ran"))
}

/// The JSON a program printed, read; refused with `what` it is when it is no JSON.
pub fn json_of(what: &str, printed: &str) -> Result<serde_json::Value, Stop> {
    serde_json::from_str(printed).map_err(|e| Stop::Failed(format!("{what}: {e}")))
}

/// The name, version and licence of each of `packages` that `cargo metadata` resolves in the
/// project at `folder`, in a set order: what a result records of what its program is built with.
pub fn recorded_versions(folder: &Path, packages: &[&str]) -> Result<Vec<Value>, Stop> {
    recorded_versions_with(folder, &[], packages)
}

/// The same, `cargo metadata` given `more` (a manifest, features) after its own words.
pub fn recorded_versions_with(
    folder: &Path,
    more: &[&str],
    packages: &[&str],
) -> Result<Vec<Value>, Stop> {
    let mut args = vec!["metadata", "--format-version", "1", "--locked"];
    args.extend_from_slice(more);
    let metadata = text_in(folder, CARGO, &args).map_err(Stop::Failed)?;
    let metadata = json_of("cargo metadata", &metadata)?;
    let mut versions: Vec<Value> = metadata["packages"]
        .as_array()
        .into_iter()
        .flatten()
        .filter(|p| p["name"].as_str().is_some_and(|n| packages.contains(&n)))
        .map(|p| json!({ "name": p["name"], "version": p["version"], "license": p["license"] }))
        .collect();
    versions.sort_by_key(Value::to_string);
    Ok(versions)
}

/// Fixed (format): what starts a progress line of Cargo for a crate it compiles.
const COMPILING: &str = "Compiling ";

/// The crates a build of Cargo compiled, from the progress lines of its log `log`, in their order:
/// the one reading of those lines of the benches.
pub fn compiled_crates(log: &str) -> impl Iterator<Item = &str> {
    log.lines()
        .filter_map(|line| line.trim_start().strip_prefix(COMPILING))
        .filter_map(|line| line.split_whitespace().next())
}

/// Runs `cargo`, `command` as its caller set it up, to its end: its seconds, wall clock, and what
/// it said; refused when it does not start. The one timing of a build of Cargo of the benches.
pub fn timed_cargo(command: &mut Command) -> Result<(f64, std::process::Output), Stop> {
    let started = Instant::now();
    let output = command.output().map_err(not_run(CARGO))?;
    Ok((started.elapsed().as_secs_f64(), output))
}

/// Runs `cargo` with `args` in `folder` to its end, its standard input closed, and keeps what it
/// said, output then errors, in `log`: its seconds, wall clock. A build that fails is refused,
/// `what` failed, its log named.
pub fn logged_cargo(folder: &Path, args: &[String], log: &Path, what: &str) -> Result<f64, Stop> {
    let (seconds, output) = timed_cargo(
        Command::new(CARGO)
            .args(args)
            .current_dir(folder)
            .stdin(Stdio::null()),
    )?;
    let mut text = output.stdout;
    text.extend(output.stderr);
    fs::write(log, &text).map_err(failed_on(log))?;
    if !output.status.success() {
        return Err(Stop::Failed(format!(
            "{what} failed; its log: {}",
            log.display()
        )));
    }
    Ok(seconds)
}

/// The refusal of the program `program` that could not be run, which names it.
pub fn not_run(program: &str) -> impl FnOnce(std::io::Error) -> Stop + '_ {
    move |e| Stop::Failed(format!("{program}: {e}"))
}

/// The words of the failure `e` on the file `path`, which name it: `<path>: <e>`, the one writing
/// of them ([`failed_on`], [`io_failed_on`]).
fn said_on(path: &Path, e: &dyn std::fmt::Display) -> String {
    format!("{}: {e}", path.display())
}

/// The refusal of a failure on the file `path`, which names it.
pub fn failed_on<E: std::fmt::Display>(path: &Path) -> impl FnOnce(E) -> Stop + '_ {
    move |e| Stop::Failed(said_on(path, &e))
}

/// The words of a failure of the system on the file `path`, which name it, for what answers with
/// words rather than a [`Stop`] (a measured program, a step that reads its own folder).
pub fn io_failed_on(path: &Path) -> impl FnOnce(std::io::Error) -> String + '_ {
    move |e| said_on(path, &e)
}

/// The order of `count` variants in run `run`: A, B, C, then B, C, A… so that no variant
/// always follows the same one.
pub fn variant_order(count: usize, run: usize) -> impl Iterator<Item = usize> {
    (0..count).map(move |k| (k + run) % count)
}

/// `duration` in whole nanoseconds: `u64::MAX` past 584 years, never reached.
#[inline]
pub fn whole_nanos(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
}

/// The part `run` of `total` split over `runs`: the first runs take one more when it does not
/// divide; `runs` of zero counts as one.
pub fn share_of_run(total: u64, runs: u64, run: u64) -> u64 {
    let runs = runs.max(1);
    total / runs + u64::from(run < total % runs)
}

/// The words of a command line, each quoted for a POSIX shell when it needs it: the line runs
/// again as it is written.
pub fn command_line(words: &[String]) -> String {
    words.iter().map(|w| quote(w)).collect::<Vec<_>>().join(" ")
}

/// One word, quoted for a POSIX shell when it needs it: the one quoting of the repository,
/// which the build-time tool takes too.
pub fn quote(word: &str) -> String {
    let plain = !word.is_empty()
        && word
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || SHELL_PLAIN_PUNCTUATION.contains(c));
    if plain {
        return word.to_owned();
    }
    quoted(word)
}

/// `word` between single quotes for a POSIX shell, whatever it holds.
fn quoted(word: &str) -> String {
    format!("'{}'", word.replace('\'', "'\\''"))
}

/// Whether `c` is a character a program writes escaped in what it says (a JSON text, a quoted
/// path): a path that holds one is not found, as it is, in the log a result keeps, and cannot be
/// hidden there. The `\` of Windows separates the folders of every path: its masks find it doubled.
pub fn unmaskable(c: char) -> bool {
    unmaskable_on(c, cfg!(windows))
}

/// [`unmaskable`], under Windows when `windows` says so.
fn unmaskable_on(c: char, windows: bool) -> bool {
    c.is_control() || c == '"' || (c == '\\' && !windows)
}

/// Fixed (format): the variables that hold the user's name, that of Unix, then that of Windows.
const USER_VARIABLES: [&str; 2] = ["USER", "USERNAME"];

/// The names of the user a result hides, those of [`USER_VARIABLES`] that `variable` reads and that
/// are not empty: each once, since the two variables may hold two names, and the longest first,
/// since one may hold the other (`ann` in `ann-mac`).
fn user_names(variable: impl Fn(&str) -> Result<String, env::VarError>) -> Vec<String> {
    let mut names: Vec<String> = USER_VARIABLES
        .into_iter()
        .filter_map(|name| variable(name).ok())
        .filter(|user| !user.is_empty())
        .collect();
    names.sort_by_key(|user| std::cmp::Reverse(user.len()));
    names.dedup();
    names
}

/// The home directories a result hides: the one the system gives, and the one a shell gives, which
/// may be another under Windows.
fn home_directories() -> Vec<PathBuf> {
    let mut homes: Vec<PathBuf> = env::home_dir()
        .into_iter()
        .chain(env::var_os("HOME").map(PathBuf::from))
        .collect();
    homes.dedup();
    homes
}

/// Refuses (2) a home directory or a user's name that cannot be hidden in a result: not text,
/// or holding a character [`unmaskable`] names. A result would then show it.
pub fn check_maskable() -> Result<(), Stop> {
    maskable_in(&home_directories(), |name| env::var(name), cfg!(windows))
}

/// [`check_maskable`], the home directories `homes`, the variables read by `variable`, under Windows
/// when `windows` says so.
fn maskable_in(
    homes: &[PathBuf],
    variable: impl Fn(&str) -> Result<String, env::VarError>,
    windows: bool,
) -> Result<(), Stop> {
    let homes = homes
        .iter()
        .map(|home| ("the home directory", home.to_str().map(str::to_owned)));
    let users = USER_VARIABLES
        .into_iter()
        .filter_map(|name| match variable(name) {
            Ok(value) => Some((name, Some(value))),
            Err(env::VarError::NotUnicode(_)) => Some((name, None)),
            Err(env::VarError::NotPresent) => None,
        });
    for (what, value) in homes.chain(users) {
        let Some(value) = value else {
            return Err(Stop::Usage(format!(
                "{what} is not text: it cannot be hidden in a result"
            )));
        };
        if value.contains(|c| unmaskable_on(c, windows)) {
            let held = if windows {
                "a line break or a quote"
            } else {
                "a line break, a quote or a backslash"
            };
            return Err(Stop::Usage(format!(
                "{what} holds {held}: it cannot be hidden in a result"
            )));
        }
    }
    Ok(())
}

/// `value` as a result writes it: one field per line, the personal paths hidden
/// ([`hide_personal`]), ending with a line break. The one writing of a JSON the benches keep.
pub(crate) fn hidden_json(value: &Value) -> Result<String, String> {
    serde_json::to_string_pretty(&hidden_value(value))
        .map(|text| text + "\n")
        .map_err(|e| e.to_string())
}

/// `value` with the personal paths of each of its texts hidden ([`hide_personal`]), read before
/// JSON escapes them: a `\` doubled or a colour escaped would hide a folder from the mask. The
/// name of a field keeps the user's name, which a fixed name of the format may hold.
pub(crate) fn hidden_value(value: &Value) -> Value {
    match value {
        Value::String(text) => Value::String(hide_personal(text)),
        Value::Array(values) => values.iter().map(hidden_value).collect(),
        Value::Object(fields) => Value::Object(
            fields
                .iter()
                .map(|(name, value)| (hide_folders(name), hidden_value(value)))
                .collect(),
        ),
        other => other.clone(),
    }
}

/// Writes `value` to `path` as a result writes it (`hidden_json`), in place of what was there.
pub fn write_hidden_json(path: &Path, value: &Value) -> Result<(), String> {
    hidden_json(value).and_then(|text| std::fs::write(path, text).map_err(io_failed_on(path)))
}

/// `text` with the system's temporary folder written `<temp>` (under both of its names: as the
/// system gives it and in its canonical form, `/var/folders/…` and `/private/var/folders/…` on
/// macOS), the home directory `<home>` and each name of the user (`user_names`), where it stands as
/// a whole word, `<user>`. Each is found in every form that names it on this system
/// ([`mention_length`]).
pub fn hide_personal(text: &str) -> String {
    let mut users = user_names(|name| env::var(name));
    if cfg!(windows) {
        // Windows may give the folder of the user another name than the user's.
        users.extend(home_directories().iter().filter_map(|home| {
            let name = home.file_name()?.to_str()?;
            Some(name.to_owned())
        }));
    }
    hide_users(hide_folders(text), &users, cfg!(windows))
}

/// `text` with each of `users` written `<user>` where it stands as a whole word, the word of a mask
/// already written left as it is (a user named `user`); under Windows when `windows` says so.
fn hide_users(text: String, users: &[String], windows: bool) -> String {
    let whole = |text: &str, at, end| whole_word(text, at, end) && !in_a_mask(text, at, end);
    let mut hidden = text;
    for user in users {
        if let Cow::Owned(masked) = mask_where(&hidden, user, "<user>", whole, windows) {
            hidden = masked;
        }
    }
    hidden
}

/// `text` with the system's temporary folder and the home directory hidden, as [`hide_personal`]
/// writes them.
fn hide_folders(text: &str) -> String {
    let homes: Vec<String> = home_directories()
        .iter()
        .filter_map(|home| named_folder(home))
        .collect();
    hide_folders_in(text, temp_names(), &homes, cfg!(windows))
}

/// `text` with the temporary folders `temps` and the home directories `homes` hidden, under Windows
/// when `windows` says so.
fn hide_folders_in(text: &str, temps: &[String], homes: &[String], windows: bool) -> String {
    let mut hidden = text.to_owned();
    for temp in temps {
        if let Cow::Owned(masked) = mask_folder(&hidden, temp, "<temp>", windows) {
            hidden = masked;
        }
    }
    for home in homes {
        // Wherever it stands: no result shows it, even in a longer name.
        if let Cow::Owned(masked) = mask_where(&hidden, home, "<home>", |_, _, _| true, windows) {
            hidden = masked;
        }
    }
    hidden
}

/// `text` with the folder `name` written `mask` where it stands as a whole folder: not inside a
/// longer name (`…/target/tmp/…` holds `/tmp` without being it, nor is `/tmp` in `/tmpfiles` or
/// `/tmp.d`), so not after a character of a path, and not before a character of a name. A JSON
/// escape before it (`\n`, `\t`, `\r`) is not a character of a path.
/// A text without the name is given back as it is, not copied.
fn mask_folder<'a>(text: &'a str, name: &str, mask: &str, windows: bool) -> Cow<'a, str> {
    let whole = |text: &str, at, end| whole_folder(text, at, end, windows);
    mask_where(text, name, mask, whole, windows)
}

/// `text` with each mention of `name` ([`mention_length`]) written `mask` where `whole(text, at,
/// end)` says it stands whole. A text without one is given back as it is, not copied.
fn mask_where<'a>(
    text: &'a str,
    name: &str,
    mask: &str,
    whole: impl Fn(&str, usize, usize) -> bool,
    windows: bool,
) -> Cow<'a, str> {
    let mut out = String::new();
    let (mut from, mut copied) = (0, 0);
    while let Some((at, end)) = next_mention(text, from, name, windows) {
        if whole(text, at, end) {
            out.push_str(&text[copied..at]);
            out.push_str(mask);
            (copied, from) = (end, end);
        } else {
            // One that is not whole may hide the start of one that is (`ann-ann` in `xann-ann-ann`).
            from = at + text[at..].chars().next().map_or(1, char::len_utf8);
        }
    }
    if copied == 0 {
        return Cow::Borrowed(text);
    }
    out.push_str(&text[copied..]);
    Cow::Owned(out)
}

/// Whether `text[at..end]` stands as a whole folder in `text`, as [`mask_folder`] reads one.
/// The character before it is read in the whole text: right after a folder, the same name may
/// go on a path (`/tmp/tmp`).
fn whole_folder(text: &str, at: usize, end: usize, windows: bool) -> bool {
    let part_of_a_name = |c: char| c.is_alphanumeric() || "_-.~".contains(c);
    let part_of_a_path = |c: char| part_of_a_name(c) || is_separator(c, windows);
    starts_after(&text[..at], part_of_a_path)
        && !text[end..].chars().next().is_some_and(part_of_a_name)
}

/// Whether `text[at..end]` stands as a whole word in `text`: not inside a longer one (`ann` in
/// `channel`, in a commit or in a number of sixteen digits is not the user's name).
fn whole_word(text: &str, at: usize, end: usize) -> bool {
    let part_of_a_word = |c: char| c.is_alphanumeric() || c == '_';
    starts_after(&text[..at], part_of_a_word)
        && !text[end..].chars().next().is_some_and(part_of_a_word)
}

/// Whether `text[at..end]` is the word of a mask [`hide_personal`] writes, between its `<` and `>`.
fn in_a_mask(text: &str, at: usize, end: usize) -> bool {
    matches!(&text[at..end], "temp" | "home" | "user")
        && text[..at].ends_with('<')
        && text[end..].starts_with('>')
}

/// Whether a name starts right after `before`: after nothing, a character that is not `part` of
/// such a name, read where it is written by its bytes or its number (`%20`, `\u0022`), a JSON escape
/// (`\n`, `\t`, `\r`), or a colour of a terminal, whose last letter is
/// not one of the name.
fn starts_after(before: &str, part: impl Fn(char) -> bool) -> bool {
    if let Some(escaped) = last_escaped(before) {
        return !part(escaped);
    }
    let mut last = before.chars().rev();
    match (last.next(), last.next()) {
        (None, _) => true,
        (Some(c), Some('\\')) if "nrt".contains(c) => true,
        (Some(c), _) => !part(c) || ends_with_a_colour(before),
    }
}

/// Whether `text` ends with a colour of a terminal: the escape character, `[`, numbers parted by
/// `;`, and the letter that ends them (ECMA-48, « control sequence »).
fn ends_with_a_colour(text: &str) -> bool {
    text.strip_suffix(|c: char| c.is_ascii_alphabetic())
        .map(|text| text.trim_end_matches(|c: char| c.is_ascii_digit() || c == ';'))
        .is_some_and(|text| text.ends_with("\u{1b}["))
}

/// `word` written for a shell that reads it back as it is, so that the masks
/// [`hide_personal`] writes in a command never stand bare there, where a shell would read them
/// as redirections: the system's temporary folder, where it stands as a whole folder in the
/// word, written through its variable (`"${TMPDIR:-…}"`, which replays here); what is left
/// quoted where a shell needs it, and quoted whole when it holds the home directory or the
/// user's name.
pub fn shell_word(word: &str) -> String {
    let at_temp = temp_names().iter().find_map(|temp| {
        let mention = |from| next_mention(word, from, temp, cfg!(windows));
        std::iter::successors(mention(0), |&(_, end)| mention(end))
            .find(|&(at, end)| whole_folder(word, at, end, cfg!(windows)))
    });
    let Some((at, end)) = at_temp else {
        return quote_personal(word);
    };
    // An empty piece stays empty: `quote` would write it `''`.
    let around = |piece: &str| {
        if piece.is_empty() {
            String::new()
        } else {
            quote_personal(piece)
        }
    };
    format!(
        "{}\"{TEMP_IN_A_SHELL}\"{}",
        around(&word[..at]),
        around(&word[end..])
    )
}

/// `piece` quoted for a shell where it needs it, and always when it holds the home directory
/// or the user's name, which [`hide_personal`] masks with `<` and `>`.
fn quote_personal(piece: &str) -> String {
    if hide_personal(piece) != piece {
        quoted(piece)
    } else {
        quote(piece)
    }
}

/// The folder `path` as a text, without a final separator; `None` for the root of a system or of a
/// drive (`/`, `C:\`), which names no folder: hidden, it would hide the start of every path.
fn named_folder(path: &Path) -> Option<String> {
    path.components()
        .any(|part| matches!(part, Component::Normal(_)))
        .then(|| plain_path(&path.display().to_string()))
}

/// The names of the system's temporary folder, without a final separator (`/`, or `\` on
/// Windows), the longest first (one may hold the other: the canonical form `/private/var/…`
/// holds `/var/…`); none that is the root.
/// Computed once: every result and every message masks with the same list.
fn temp_names() -> &'static [String] {
    static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| {
        let given = env::temp_dir();
        let mut names: Vec<String> = [given.canonicalize().ok(), Some(given)]
            .into_iter()
            .flatten()
            .filter_map(|path| named_folder(&path))
            .collect();
        names.sort_by_key(|name| std::cmp::Reverse(name.len()));
        names.dedup();
        names
    })
}

/// A folder given by a setting, as [`resolved`] gives it: the folder, and the first of its
/// folders that did not exist then, which making it will make (`None` when it existed).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Resolved {
    /// The folder, as the system will resolve it.
    pub folder: PathBuf,
    /// The first of its folders not made yet: it and the folders under it, down to `folder`, are
    /// the ones making it makes.
    pub first_missing: Option<PathBuf>,
}

impl Resolved {
    /// Removes, from the deepest to [`Resolved::first_missing`], the folders of `folder` that did
    /// not exist when it was resolved, while they are empty: never a folder that existed before,
    /// never one that holds something (`fs::remove_dir` removes an empty folder only). A folder
    /// already gone is passed over. Gives the count of folders removed.
    pub fn remove_made(&self) -> usize {
        let mut removed = 0;
        let Some(first) = &self.first_missing else {
            return removed;
        };
        for folder in self.folder.ancestors() {
            if !folder.starts_with(first) {
                break;
            }
            match fs::remove_dir(folder) {
                Ok(()) => removed += 1,
                Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
                Err(_) => break,
            }
        }
        removed
    }
}

/// The folder the setting `setting` gives for a bench's files: its text, or the system's
/// temporary folder when it is not set, made absolute against the current folder.
fn given_folder(setting: &str) -> Result<PathBuf, Stop> {
    let given = match setting_text(setting)? {
        Some(path) => PathBuf::from(path),
        None => env::temp_dir(),
    };
    if given.is_absolute() {
        return Ok(given);
    }
    Ok(env::current_dir()
        .map_err(|e| Stop::Failed(e.to_string()))?
        .join(given))
}

/// Fixed (structure): where Linux mounts its folder of devices, read for the levels of the cores
/// (`load_limit`) and the thermal zones (`thermal`).
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) const DEVICES_ROOT: &str = "/sys";

/// Fixed (structure): what starts the name of a bench's own folder outside the repository, the
/// name of the bench following ([`own_folder_name`]).
const OWN_FOLDER_PREFIX: &str = "t3dd-";

/// The name of the own folder of the bench `bench` outside the repository: `t3dd-<bench>`, the
/// one writing of it.
pub fn own_folder_name(bench: &str) -> String {
    format!("{OWN_FOLDER_PREFIX}{bench}")
}

/// The own folder of the bench `bench` ([`own_folder_name`]) in the folder the setting `setting`
/// gives (`given_folder`: the system's temporary folder by default), resolved and refused
/// inside the repository at `root` (`bench_folder_in`).
pub fn bench_folder(root: &Path, setting: &str, bench: &str) -> Result<Resolved, Stop> {
    bench_folder_in(
        root,
        setting,
        &given_folder(setting)?,
        &own_folder_name(bench),
    )
}

/// The bench's own folder `name` in the folder `given` (absolute) that the setting `setting`
/// gives, as the system will resolve it ([`resolved`]): refused with a `..` after a folder not
/// made yet, or inside the repository at `root`. The bench's folder is the one compared, the one
/// the bench makes and works in: a link of that name in `given` could lead into the repository.
fn bench_folder_in(root: &Path, setting: &str, given: &Path, name: &str) -> Result<Resolved, Stop> {
    let own = resolved(&given.join(name)).map_err(|e| Stop::Usage(format!("{setting}: {e}")))?;
    if in_repository(root, &own.folder) {
        return Err(Stop::Usage(format!(
            "{setting} must be outside the repository, not {}",
            own.folder.display()
        )));
    }
    Ok(own)
}

/// Fixed (structure): the name of a run folder in a bench's own folder ([`RunFolder::make_marked`]):
/// this, then the number of the process.
const RUN_PREFIX: &str = "run-";
/// Fixed (structure): what ends the name of the mark of a run folder, after a dot and the name of
/// the bench ([`RunFolder::make_marked`]).
const RUN_MARK_SUFFIX: &str = "-run";

/// A run folder in a bench's own folder, removed when dropped, whatever the end of the run;
/// then the folders that making the bench's folder made, the bench's folder among them, while
/// they are empty ([`Resolved::remove_made`]): never a bench's folder that was there before.
pub struct RunFolder {
    run: PathBuf,
    /// Whether the run folder was made: a folder never made is not one to remove.
    run_made: bool,
    bench: Resolved,
    who: &'static str,
}

impl RunFolder {
    /// Makes the bench's folder, removes there the run folders an interrupted run left, then
    /// makes the run folder of this process and marks it, the same step: the run folder is
    /// `RUN_PREFIX` then the number of the process, and its mark the empty file `.<who>-run` in
    /// it, `who` the bench, which a message names too. A left run folder is one whose name starts
    /// with `RUN_PREFIX` and that holds the mark: never a folder of another name, nor one
    /// without the mark. The bench holds the machine's lock ([`main`]), so no other run of it is
    /// going on. Gives the folder and the names removed.
    pub fn make_marked(
        bench: &Resolved,
        who: &'static str,
    ) -> Result<(RunFolder, Vec<String>), Stop> {
        let run_name = format!("{RUN_PREFIX}{}", std::process::id());
        let marker = format!(".{who}{RUN_MARK_SUFFIX}");
        let left = |own: &Path| remove_marked_runs(own, RUN_PREFIX, &marker);
        let (folder, removed) = RunFolder::make_with(bench, &run_name, who, left)?;
        let mark = folder.run.join(&marker);
        // Dropped on a failure: the run folder is removed with it.
        fs::write(&mark, "").map_err(failed_on(&mark))?;
        Ok((folder, removed))
    }

    /// Makes the bench's folder, removes there what `left_runs` names, then makes the run
    /// folder `run_name` in it; `who` names the bench in a message. Held from the start: whatever
    /// step fails, what was made is removed when it is dropped. Gives the folder and the names
    /// `left_runs` removed.
    fn make_with(
        bench: &Resolved,
        run_name: &str,
        who: &'static str,
        left_runs: impl FnOnce(&Path) -> Result<Vec<String>, Stop>,
    ) -> Result<(RunFolder, Vec<String>), Stop> {
        let own = &bench.folder;
        let mut folder = RunFolder {
            run: own.join(run_name),
            run_made: false,
            bench: bench.clone(),
            who,
        };
        fs::create_dir_all(own).map_err(failed_on(own))?;
        let left = left_runs(own)?;
        fs::create_dir(&folder.run).map_err(failed_on(&folder.run))?;
        folder.run_made = true;
        Ok((folder, left))
    }

    /// Removes the run folder if it was made, then the folders that making the bench's folder
    /// made; gives what to say when the run folder could not be removed.
    fn remove(&self) -> Option<String> {
        let failed = if self.run_made {
            fs::remove_dir_all(&self.run).err().map(|e| {
                format!(
                    "{}: could not remove {}: {e}",
                    self.who,
                    hide_personal(&self.run.display().to_string())
                )
            })
        } else {
            None
        };
        // The bench's folder with the folders made above it, only if the run made it: a folder
        // that was there (a link of that name to a folder, say) stays.
        self.bench.remove_made();
        failed
    }

    /// The run folder.
    pub fn path(&self) -> &Path {
        &self.run
    }
}

/// Removes, in the bench's folder `own`, each folder whose name starts with `prefix` and that
/// holds the file `marker`: the names removed. A folder `own` that cannot be listed holds none.
pub fn remove_marked_runs(own: &Path, prefix: &str, marker: &str) -> Result<Vec<String>, Stop> {
    let mut removed = Vec::new();
    let Ok(entries) = fs::read_dir(own) else {
        return Ok(removed);
    };
    for entry in entries.flatten() {
        let name = entry.file_name().to_string_lossy().into_owned();
        let path = entry.path();
        if name.starts_with(prefix) && path.join(marker).is_file() {
            fs::remove_dir_all(&path).map_err(failed_on(&path))?;
            removed.push(name);
        }
    }
    Ok(removed)
}

impl Drop for RunFolder {
    fn drop(&mut self) {
        if let Some(message) = self.remove() {
            eprintln!("{message}");
        }
    }
}

/// The folder `path`, an absolute path, names once its missing folders are made, as the system
/// will resolve it: component by component from the root, an existing folder in its canonical
/// form (its links followed), a missing one appended as it is, `..` the parent of what is
/// resolved so far, `.` nothing. Refused: a `..` after a missing folder, since making the path
/// would make that folder on the way and leave it behind (`<a>/new/../b` makes `<a>/new`); so
/// the folders made are always the last components of what this gives, from
/// [`Resolved::first_missing`] down.
pub fn resolved(path: &Path) -> Result<Resolved, String> {
    let mut out = PathBuf::new();
    let mut first_missing: Option<PathBuf> = None;
    for component in path.components() {
        match component {
            Component::Prefix(_) | Component::RootDir => out.push(component),
            Component::CurDir => {}
            Component::ParentDir if first_missing.is_some() => {
                return Err(format!(
                    "{}: `..` after a folder not made yet, {}",
                    path.display(),
                    out.display()
                ));
            }
            // What is resolved so far is canonical: its parent is the system's.
            Component::ParentDir => {
                out.pop();
            }
            Component::Normal(name) => {
                out.push(name);
                if first_missing.is_some() {
                    continue;
                }
                let e = match out.canonicalize() {
                    Ok(canonical) => {
                        out = canonical;
                        continue;
                    }
                    Err(e) => e,
                };
                let there = fs::symlink_metadata(&out);
                // Nothing there at all: a folder not made yet.
                if e.kind() == std::io::ErrorKind::NotFound && there.is_err() {
                    first_missing = Some(out.clone());
                    continue;
                }
                // Something there that does not resolve (a link to nothing, a file gone through,
                // a folder that cannot be read): its own error, not a folder to make.
                let what = if there.is_ok_and(|m| m.is_symlink()) {
                    " (a link that leads nowhere)"
                } else {
                    ""
                };
                return Err(format!(
                    "{}: {} cannot be resolved{what}: {e}",
                    path.display(),
                    out.display()
                ));
            }
        }
    }
    Ok(Resolved {
        folder: out,
        first_missing,
    })
}

/// Whether `a` and `b`, two folders that exist as [`resolved`] gives them, are the same folder,
/// whatever the names that lead there: each is in the other ([`in_repository`]).
pub fn same_folder(a: &Path, b: &Path) -> bool {
    in_repository(a, b) && in_repository(b, a)
}

/// Whether `resolved`, given by [`resolved`], is in the repository at `root` or will be once its
/// missing folders are made: its canonical form starts with the root's, or one of the existing
/// folders it goes through is the root's own folder, compared by identity (device and inode), so
/// that two names of one folder count as one (on macOS, `/System/Volumes/Data/Users` is the
/// folder `/Users`, and a canonical form keeps either name).
pub fn in_repository(root: &Path, resolved: &Path) -> bool {
    let canonical_root = root.canonicalize().unwrap_or_else(|_| root.to_path_buf());
    if resolved.starts_with(&canonical_root) {
        return true;
    }
    let Some(of_root) = identity(root) else {
        return false;
    };
    // The folders made are the last components (`resolved` refuses `..` after a missing one):
    // every existing ancestor is a folder the path goes through.
    resolved
        .ancestors()
        .filter_map(identity)
        .any(|of| of == of_root)
}

/// The device and inode of an existing folder.
#[cfg(unix)]
fn identity(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::fs::MetadataExt as _;
    fs::metadata(path).ok().map(|m| (m.dev(), m.ino()))
}

/// No identity outside Unix: the canonical form alone is compared.
#[cfg(not(unix))]
fn identity(_path: &Path) -> Option<(u64, u64)> {
    None
}

/// The whole number `name` as a Rust source declares it (`const NAME: usize = 12;`), `None`
/// when it is not found so.
pub fn whole_in_source(source: &str, name: &str) -> Option<u64> {
    declared(source, name)?.parse().ok()
}

/// What follows `const NAME: <type> =` up to the `;` that ends it, trimmed.
fn declared<'a>(source: &'a str, name: &str) -> Option<&'a str> {
    let from = &source[source.find(&format!("const {name}:"))?..];
    let value = &from[from.find('=')? + 1..];
    Some(value[..value.find(';')?].trim())
}

/// The `q` quantile of `sorted` values (`q` in [0, 1]), interpolated between the two nearest
/// ranks. Not a number when there is none: an empty series has no quantile, and a figure of 0
/// would read as one; a result writes it `null` (`serde_json` writes no number for it), beside
/// the count of the series. A `q` outside [0, 1] reads the nearest end.
pub fn quantile(sorted: &[f64], q: f64) -> f64 {
    if sorted.is_empty() {
        return f64::NAN;
    }
    let at = q.clamp(0.0, 1.0) * (sorted.len() - 1) as f64;
    // Whole numbers already, between 0 and the last rank (`q` held in [0, 1]): the conversions
    // drop nothing.
    let (low, high) = (at.floor() as usize, at.ceil() as usize);
    sorted[low] + (sorted[high] - sorted[low]) * (at - at.floor())
}

/// Fixed (structure): the least samples of a measure: a median and an interquartile range are read on
/// ten at least (the demands of the preparatory benches of P1), the noise rule reading quartiles.
const LEAST_SAMPLES: u64 = 10;
/// Fixed (structure): the least of a count in a trial, which proves that the bench runs and
/// measures nothing: one.
const LEAST_IN_A_TRIAL: u64 = 1;
/// Fixed (structure): the least values a 99th percentile is read on in a measure, 100: one value
/// at least lies past it.
pub const LEAST_P99_SAMPLES: u64 = 100;

/// The least of a count of a run: one in a trial, `measure` in a measure; the one choice between
/// the two for every bench.
pub fn least_in(trial: bool, measure: u64) -> u64 {
    if trial { LEAST_IN_A_TRIAL } else { measure }
}

/// The least samples of a run ([`least_in`]): ten in a measure.
pub fn least_samples(trial: bool) -> u64 {
    least_in(trial, LEAST_SAMPLES)
}

/// The count of the setting `name`, a whole number of one at least, or `None` when it is unset or
/// [`DERIVED`], the count then read on the machine by the bench: the one reading of such a
/// setting.
pub fn derived_or_whole(name: &str) -> Result<Option<u64>, Stop> {
    match setting_text(name)?.as_deref() {
        None | Some(DERIVED) => Ok(None),
        Some(text) => match text.parse::<u64>() {
            Ok(n) if n >= 1 => Ok(Some(n)),
            _ => Err(Stop::Usage(format!(
                "{name} must be '{DERIVED}' or a whole number of one at least, not '{text}'"
            ))),
        },
    }
}

/// Fixed (math): the quantile of the 10th percentile ([`quantile`]).
pub const P10: f64 = 0.1;
/// Fixed (math): the quantile of the median, the 50th percentile ([`quantile`]).
pub const MEDIAN: f64 = 0.5;
/// Fixed (math): the quantile of the lower quartile.
pub const LOWER_QUARTILE: f64 = 0.25;
/// Fixed (math): the quantile of the upper quartile.
pub const UPPER_QUARTILE: f64 = 0.75;
/// Fixed (math): the quantile of the 90th percentile.
pub const P90: f64 = 0.9;
/// Fixed (math): the quantile of the 95th percentile.
pub const P95: f64 = 0.95;
/// Fixed (math): the quantile of the 99th percentile.
pub const P99: f64 = 0.99;
/// Fixed (math): the quantile of the 99.9th percentile.
pub const P999: f64 = 0.999;

/// The first quartile, the median and the third quartile of `sorted` values ([`quantile`]), in
/// that order: the one reading of the three for every summary of the benches.
pub fn quartiles(sorted: &[f64]) -> (f64, f64, f64) {
    (
        quantile(sorted, LOWER_QUARTILE),
        quantile(sorted, MEDIAN),
        quantile(sorted, UPPER_QUARTILE),
    )
}

/// The median and the interquartile range of `sorted` values ([`quartiles`]): the two numbers the
/// noise rule reads.
pub fn median_iqr(sorted: &[f64]) -> (f64, f64) {
    let (q1, median, q3) = quartiles(sorted);
    (median, q3 - q1)
}

/// The median and the interquartile range a summary writes (its fields `median` and `iqr`, as
/// [`spread`] writes them), when it holds both as numbers: the one reading of them.
pub fn written_median_iqr(summary: &Value) -> Option<(f64, f64)> {
    written_with_iqr(summary, "median")
}

/// The median and the interquartile range a summary writes under the keys `p50` and `iqr`, when
/// it holds both as numbers: the one reading of them.
pub fn written_p50_iqr(summary: &Value) -> Option<(f64, f64)> {
    written_with_iqr(summary, "p50")
}

/// The numbers of the list `list` a result writes, in its order, what is not a number left out;
/// none when it is not a list: the one reading of such a list.
pub fn written_numbers(list: &Value) -> Vec<f64> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_f64)
        .collect()
}

/// The figure under `key` and the interquartile range `iqr` of `summary`, both numbers.
fn written_with_iqr(summary: &Value, key: &str) -> Option<(f64, f64)> {
    Some((summary[key].as_f64()?, summary["iqr"].as_f64()?))
}

/// The spread of `samples`: median, quartiles, interquartile range, 95th percentile, extremes and
/// count ([`quantile`]); `null` when there is none.
pub fn spread(samples: &[f64]) -> Value {
    if samples.is_empty() {
        return Value::Null;
    }
    let mut sorted = samples.to_vec();
    sorted.sort_by(f64::total_cmp);
    let (q1, median, q3) = quartiles(&sorted);
    json!({
        "median": median,
        "q1": q1,
        "q3": q3,
        "iqr": q3 - q1,
        "p95": quantile(&sorted, P95),
        "min": sorted[0],
        "max": sorted[sorted.len() - 1],
        "count": sorted.len(),
    })
}

/// The mean of `values`. Not a number when there is none, as [`quantile`]: a result writes it
/// `null`, never a figure of 0.
pub fn mean(values: &[f64]) -> f64 {
    if values.is_empty() {
        return f64::NAN;
    }
    values.iter().sum::<f64>() / values.len() as f64
}

/// What the measured program of a bench was compiled for, as it describes itself
/// (`--describe`): its debug assertions, its panic strategy, its architecture, and a few
/// extensions of each architecture the engine targets, which [`CpuLevel::check_described`]
/// checks against the level read. Called in the measured program, it describes that build:
/// Cargo compiles every crate of a build with the same profile and the same target flags.
pub fn build_description() -> Value {
    json!({
        "debug_assertions": cfg!(debug_assertions),
        "panic": if cfg!(panic = "unwind") { "unwind" } else { "abort" },
        "target_arch": std::env::consts::ARCH,
        "target_features": {
            "neon": cfg!(target_feature = "neon"),
            "bf16": cfg!(target_feature = "bf16"),
            "i8mm": cfg!(target_feature = "i8mm"),
            "sse2": cfg!(target_feature = "sse2"),
            "sse4.2": cfg!(target_feature = "sse4.2"),
            "avx2": cfg!(target_feature = "avx2"),
            "fma": cfg!(target_feature = "fma"),
            "avx512f": cfg!(target_feature = "avx512f"),
        },
    })
}

/// Whether `described`, what a measured program says of its build (`--describe`), holds every
/// field of `expected`, at any depth: each field there, whatever `expected` gives it (an
/// expected `null` or `{}` does not pass for a field missing); a field of `expected` that is an
/// object held when each of its own fields is; any other, when `described` has the same value
/// there. The check of a
/// build as its bench asked it, each bench giving its own fields as data (its options, the
/// extensions of its level, no debug assertions).
pub(crate) fn describes(described: &Value, expected: &Value) -> bool {
    match expected.as_object() {
        Some(fields) => fields
            .iter()
            .all(|(key, value)| described.get(key).is_some_and(|d| describes(d, value))),
        None => described == expected,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_support::TestFolder;

    /// A text setting is kept trimmed; an empty or blank text is refused, its variable named.
    #[test]
    fn an_empty_text_setting_is_refused() {
        assert_eq!(filled_text("X", " slangc ").ok(), Some("slangc"));
        for empty in ["", "  "] {
            assert!(matches!(filled_text("X", empty), Err(Stop::Usage(m)) if m == "X is empty"));
        }
    }

    /// Both outputs of a program are read, the error output of a success kept apart.
    #[cfg(unix)]
    #[test]
    fn both_outputs_of_a_success_are_read() {
        let mut command = Command::new("sh");
        command.args(["-c", "echo printed; echo said >&2"]);
        let outputs = outputs_of("sh", &mut command);
        assert_eq!(
            outputs.ok(),
            Some(("printed".to_owned(), "said".to_owned()))
        );
    }

    /// Each reader of a list of numbers keeps from the name of the whole result a list shorter than
    /// its default. The variables read from the environment are those Cargo sets for every test: the
    /// parts, 0, of the version of the package.
    #[test]
    fn every_reader_of_numbers_keeps_a_shorter_list_from_the_whole_name() {
        let (major, minor, given) = (
            "CARGO_PKG_VERSION_MAJOR",
            "CARGO_PKG_VERSION_MINOR",
            "T3DD_OF_THE_TEST",
        );
        let lookup = |_: &str| Ok(Some("4".to_owned()));
        assert!(wholes_setting_in(&lookup, given, "4,8", 1).is_ok_and(|v| v == [4]));
        assert!(sorted_wholes_setting(major, "0,1", 0).is_ok_and(|v| v == [0]));
        assert!(reals_setting(minor, "0,0.5").is_ok_and(|v| v == [0.0]));
        let kept = short_lists();
        for name in [major, minor, given] {
            assert!(kept.iter().any(|k| k == name), "{name}");
        }
    }

    /// A list of whole numbers is read in the order given: as a set (each once), or as cases in
    /// turn (each as often as given); a number under the least, or not a number, refused.
    #[test]
    fn a_list_of_whole_numbers_is_read_as_a_set_or_in_turn() {
        assert_eq!(wholes_from("X", "4, 1,4", 1).ok(), Some(vec![4, 1]));
        assert_eq!(
            listed_wholes_from("X", "4, 1,4", 1).ok(),
            Some(vec![4, 1, 4])
        );
        assert!(
            matches!(listed_wholes_from("X", "4,0", 1), Err(Stop::Usage(m)) if m.contains("below"))
        );
        assert!(listed_wholes_from("X", "4,a", 1).is_err());
    }
    use crate::test_support::owned;

    #[test]
    fn known_names_are_kept_in_their_order_or_refused() {
        let known = ["R0", "R1", "R4"];
        let given = |text: &'static str| move |_: &str| Ok(Some(text.to_owned()));
        assert!(
            matches!(known_names_in(&given("R4,R0,R4"), "X", &known), Ok(n) if n == ["R0", "R4"])
        );
        assert!(matches!(
            known_names_in(&given("R5"), "X", &known),
            Err(Stop::Usage(_))
        ));
        assert!(matches!(known_names_in(&|_| Ok(None), "X", &known), Ok(n) if n == known));
        // In the order given, the default when unset.
        assert!(matches!(
            names_given_in(&given("R4,R0,R4"), "X", &known, &known),
            Ok(n) if n == ["R4", "R0"]
        ));
        assert!(matches!(
            names_given_in(&|_| Ok(None), "X", &["R1"], &known),
            Ok(n) if n == ["R1"]
        ));
    }

    #[test]
    fn the_shares_of_the_runs_add_up_to_the_total() {
        let shares = |total, runs| (0..runs).map(move |r| share_of_run(total, runs, r));
        assert_eq!(shares(10, 3).collect::<Vec<_>>(), [4, 3, 3]);
        // The first runs take one more when the runs do not divide the total.
        assert_eq!(shares(15, 2).collect::<Vec<_>>(), [8, 7]);
        assert_eq!(shares(21, 4).collect::<Vec<_>>(), [6, 5, 5, 5]);
        assert_eq!(shares(30, 4).collect::<Vec<_>>(), [8, 8, 7, 7]);
        for (total, runs) in [(15, 3), (21, 3), (21, 4), (30, 3), (1000, 3)] {
            assert_eq!(
                shares(total, runs).sum::<u64>(),
                total,
                "{total} over {runs}"
            );
        }
        // No run counts as one: the whole total.
        assert_eq!(share_of_run(7, 0, 0), 7);
    }

    /// The variants take turns: each run starts one further, so that no variant always follows
    /// the same one; one variant alone is always first.
    #[test]
    fn the_variants_take_turns() {
        let order = |count, run| variant_order(count, run).collect::<Vec<_>>();
        assert_eq!(order(2, 0), [0, 1]);
        assert_eq!(order(2, 1), [1, 0]);
        assert_eq!(order(3, 0), [0, 1, 2]);
        assert_eq!(order(3, 1), [1, 2, 0]);
        assert_eq!(order(3, 2), [2, 0, 1]);
        assert_eq!(order(3, 3), [0, 1, 2]);
        assert_eq!(order(1, 5), [0]);
    }

    /// The list kept is the one the git of the machine names: a git that adds a variable local
    /// to a repository fails this test until the list follows.
    #[test]
    fn the_git_list_holds_every_variable_git_names() {
        let named = text("git", &["rev-parse", "--local-env-vars"]).unwrap_or_else(|error| {
            panic!("git names its variables local to a repository: {error}")
        });
        for variable in named.lines().map(str::trim).filter(|name| !name.is_empty()) {
            assert!(
                GIT_REDIRECTING_VARIABLES.contains(&variable),
                "{variable} missing from GIT_REDIRECTING_VARIABLES"
            );
        }
    }

    #[test]
    fn git_acts_on_the_folder_it_is_given_with_no_optional_lock() {
        use std::ffi::OsStr;
        let command = git_command(Path::new("/w"));
        let removed: Vec<&OsStr> = command
            .get_envs()
            .filter(|(_, value)| value.is_none())
            .map(|(name, _)| name)
            .collect();
        assert_eq!(removed.len(), GIT_REDIRECTING_VARIABLES.len());
        for variable in GIT_REDIRECTING_VARIABLES {
            assert!(removed.contains(&OsStr::new(variable)), "{variable}");
        }
        // The folder is in the command, as `-C`: an error of git names it.
        let arguments: Vec<&OsStr> = command.get_args().collect();
        assert_eq!(arguments, ["--no-optional-locks", "-C", "/w"]);
        assert_eq!(command.get_current_dir(), None);
    }

    #[test]
    fn a_mode_setting_takes_the_default_of_its_mode() {
        // A name no run sets: each mode's default, then refused under its least.
        let unset = "T3DD_BENCH_RUNNER_TEST_NEVER_SET";
        assert!(matches!(mode_setting(unset, false, 30, 3, 1), Ok(30)));
        assert!(matches!(mode_setting(unset, true, 30, 3, 1), Ok(3)));
        assert!(matches!(
            mode_setting(unset, true, 30, 3, 5),
            Err(Stop::Usage(m)) if m == format!("{unset} must be at least 5, not 3")
        ));
    }

    #[test]
    fn a_variable_that_would_change_a_build_stops_the_run_by_name() {
        // A table of its own: the names of the machine's environment differ by system.
        let what = "the build behind the bench's level and profile";
        let table = || {
            [
                ("RUSTFLAGS", "-Ctarget-cpu=native"),
                ("HOME", "/h"),
                ("CARGO_HOME", "/c"),
            ]
            .map(|(name, value)| (name.to_owned(), value.to_owned()))
            .to_vec()
        };
        let refuses: VariableTest = |name| name == "RUSTFLAGS" || name == "CARGO_HOME";
        assert_eq!(
            environment_or_stop(table(), |_| false, |name| name == "HOME", what).ok(),
            json!({ "HOME": "/h" }).as_object().cloned()
        );
        match environment_or_stop(table(), refuses, |_| true, what) {
            Err(Stop::Usage(message)) => assert_eq!(
                message,
                format!("these variables would change {what}; unset them: CARGO_HOME, RUSTFLAGS")
            ),
            Err(stop) => panic!("not a usage error: {}", stop.message()),
            Ok(recorded) => panic!("RUSTFLAGS and CARGO_HOME not refused: {recorded:?}"),
        }
    }

    #[test]
    fn quantiles_are_interpolated_between_ranks() {
        let sorted = [1.0, 2.0, 3.0, 4.0, 5.0];
        assert_eq!(quantile(&sorted, 0.5), 3.0);
        assert_eq!(quantile(&sorted, 0.25), 2.0);
        assert!((quantile(&sorted, 0.99) - 4.96).abs() < 1e-9);
        assert_eq!(quantile(&[1.0, 2.0], 0.5), 1.5);
        assert_eq!(quantile(&[7.0], 0.99), 7.0);
        let thousand: Vec<f64> = (0..1000).map(f64::from).collect();
        assert!((quantile(&thousand, 0.999) - 998.001).abs() < 1e-9);
    }

    /// A `q` outside [0, 1] (a percentile given by hand, over 100) reads the nearest end, never
    /// past the values.
    #[test]
    fn a_quantile_outside_zero_and_one_reads_the_nearest_end() {
        let sorted = [1.0, 2.0, 3.0];
        assert_eq!(quantile(&sorted, 1.5), 3.0);
        assert_eq!(quantile(&sorted, -0.5), 1.0);
    }

    /// An empty series has no quantile and no mean: not a number, which a result writes
    /// `null`, never a figure of 0.
    #[test]
    fn an_empty_series_has_no_quantile_and_no_mean() {
        for q in [0.0, 0.25, 0.5, 0.99, 1.0] {
            assert!(quantile(&[], q).is_nan(), "{q}");
        }
        assert!(mean(&[]).is_nan());
        assert_eq!(mean(&[1.0, 2.0, 6.0]), 3.0);
        assert_eq!(
            json!({ "p50": quantile(&[], 0.5), "mean": mean(&[]) }),
            json!({ "p50": null, "mean": null })
        );
    }

    /// A build is as asked when its description holds every field asked, at any depth.
    #[test]
    fn a_description_holds_the_fields_asked() {
        let described = json!({
            "target_features": { "bf16": true, "i8mm": false },
            "simd": true,
            "debug_assertions": false,
        });
        let asked = |expected: Value| describes(&described, &expected);
        assert!(asked(json!({})));
        assert!(asked(
            json!({ "target_features": { "bf16": true }, "debug_assertions": false })
        ));
        assert!(!asked(json!({ "target_features": { "i8mm": true } })));
        assert!(!asked(json!({ "simd": false })));
        assert!(!asked(json!({ "glam": false })));
        assert!(!describes(
            &json!({}),
            &json!({ "target_features": { "bf16": true } })
        ));
        // A field missing is never held, even where null or an empty object is expected.
        assert!(!asked(json!({ "glam": null })));
        assert!(!asked(json!({ "options": {} })));
        assert!(asked(json!({ "target_features": {} })));
        assert!(describes(
            &json!({ "glam": null }),
            &json!({ "glam": null })
        ));
    }

    /// The description names the build this test is: its debug assertions, its architecture,
    /// and the extensions the common check reads.
    #[test]
    fn a_build_describes_what_it_was_compiled_for() {
        let described = build_description();
        assert_eq!(described["debug_assertions"], json!(cfg!(debug_assertions)));
        assert_eq!(described["target_arch"], json!(std::env::consts::ARCH));
        assert!(described["panic"].is_string());
        let features = described["target_features"].as_object();
        assert!(features.is_some_and(|f| f.contains_key("neon") && f.contains_key("avx2")));
    }

    fn conditions(load: Value, thermal: Value, unread: Value) -> Value {
        json!({
            LOAD_PERCENT: load,
            THERMAL_LEVEL: thermal,
            THERMAL_UNREAD: unread,
            COMPILERS_RUNNING: [],
            TOOLS_RUNNING: [],
        })
    }

    /// Around a part of a run, the machine is at rest by the rule of a run: a thermal pressure
    /// the system does not give is not held against it, one whose reading failed is; a load not
    /// read or at the limit, a compiler running, or a trial are, each one reason.
    #[test]
    fn a_part_of_a_run_is_at_rest_by_the_rule_of_a_run() {
        let at = |trial, before: &Value, after: &Value| {
            conditions_not_at_rest(
                trial,
                400,
                0,
                "the launch",
                &[("before", before), ("after", after)],
            )
        };
        let calm = conditions(json!(50), json!(0), Value::Null);
        assert!(at(false, &calm, &calm).is_empty());
        assert_eq!(at(true, &calm, &calm).len(), 1);
        let not_given = conditions(json!(50), Value::Null, json!("not given on this system"));
        assert!(at(false, &not_given, &calm).is_empty());
        let failed = conditions(json!(50), Value::Null, Value::Null);
        assert_eq!(
            at(false, &calm, &failed),
            ["the thermal pressure after the launch could not be read"]
        );
        let hot = conditions(json!(50), json!(1), Value::Null);
        assert_eq!(
            at(false, &hot, &calm),
            ["the thermal pressure before the launch was 1, over the limit of 0"]
        );
        let loaded = conditions(json!(400), json!(0), Value::Null);
        assert_eq!(
            at(false, &calm, &loaded),
            ["the load after the launch was 400 %, the limit 400 %"]
        );
        let unread_load = conditions(Value::Null, json!(0), Value::Null);
        assert_eq!(
            at(false, &unread_load, &calm),
            ["the load before the launch was not read"]
        );
        let mut compiling = calm.clone();
        compiling[COMPILERS_RUNNING] = json!(["1 rustc"]);
        assert_eq!(at(false, &calm, &compiling).len(), 1);
        let mut listing_unread = calm.clone();
        listing_unread[TOOLS_RUNNING] = Value::Null;
        assert_eq!(at(false, &listing_unread, &calm).len(), 1);
    }

    /// The names of a timed program and of a result file are those of their bench, under the
    /// folders of the tooling.
    #[test]
    fn a_timed_program_is_named_after_its_bench() {
        let timed: TimedProgram<'static> = crate::timed_program!("timed", &[]);
        let bench = env!("CARGO_PKG_NAME");
        assert_eq!(timed.folder, format!("{BENCH_FOLDER}/{bench}/timed"));
        assert_eq!(timed.build_folder, format!("{BENCH_TARGET}/{bench}-timed"));
        assert_eq!(timed.program, format!("{bench}-timed"));
        assert_eq!(timed.bench, bench);
        assert_eq!(
            crate::result_file!("P1"),
            format!("{RESULTS}/P1/{bench}.json")
        );
        assert_eq!(
            crate::result_file!("P1", "-x"),
            format!("{RESULTS}/P1/{bench}-x.json")
        );
    }

    /// A run folder made marked removes the marked run folders of the bench left behind, and
    /// only them, and holds its own mark.
    #[test]
    fn a_marked_run_folder_removes_only_the_marked_runs_left() {
        let base = TestFolder::new("test-marked");
        let own = base.join("own");
        let made = ["run-7", "run-8", "other-9"]
            .iter()
            .try_for_each(|name| fs::create_dir_all(own.join(name)))
            .and_then(|()| fs::write(own.join("run-7").join(".test-run"), ""))
            .and_then(|()| fs::write(own.join("other-9").join(".test-run"), ""));
        let run = resolved(&own)
            .map_err(Stop::Failed)
            .and_then(|b| RunFolder::make_marked(&b, "test"));
        let removed = run.as_ref().ok().map(|(_, removed)| removed.clone());
        let marked = run
            .as_ref()
            .is_ok_and(|(r, _)| r.path().join(".test-run").is_file());
        let named = run.as_ref().is_ok_and(|(r, _)| {
            r.path().file_name() == Some(format!("run-{}", std::process::id()).as_ref())
        });
        drop(run);
        let kept = (own.join("run-8").is_dir(), own.join("other-9").is_dir());
        let gone = !own.join("run-7").exists();
        assert!(made.is_ok(), "{made:?}");
        assert_eq!(removed, Some(vec!["run-7".to_owned()]));
        assert!(marked && named && gone);
        assert_eq!(kept, (true, true));
    }

    /// Where a scratch setting `path` lands against the repository at `repo`: `None` refused,
    /// `Some(true)` inside, `Some(false)` outside.
    #[cfg(unix)]
    fn placed(repo: &Path, path: &Path) -> Option<bool> {
        resolved(path).ok().map(|r| in_repository(repo, &r.folder))
    }

    #[test]
    #[cfg(unix)]
    fn a_scratch_folder_is_compared_with_the_repository_as_the_system_resolves_it() {
        let base = TestFolder::new("test-resolve");
        let (repo, outside) = (base.join("repo"), base.join("outside"));
        let link = base.join("link");
        let made = fs::create_dir_all(&repo)
            .and_then(|()| fs::create_dir_all(&outside))
            .and_then(|()| std::os::unix::fs::symlink(&repo, &link));
        let cases: Vec<(PathBuf, Option<bool>)> = vec![
            // `..` after a folder not made yet: refused, whether it would land in the
            // repository, outside it, or leave a folder made on the way in it.
            (outside.join("missing/../../repo/x"), None),
            (outside.join("missing/more/../../../repo"), None),
            (outside.join("missing/../x"), None),
            (repo.join("new/../../outside"), None),
            (link.join("missing/../../outside"), None),
            // `..` after existing folders only.
            (repo.join("../outside/x"), Some(false)),
            (repo.join("./a/b"), Some(true)),
            (outside.join("../repo/x"), Some(true)),
            (repo.clone(), Some(true)),
            (outside.join("x/y"), Some(false)),
            // A link is followed before its `..`, as the system does.
            (link.join("x"), Some(true)),
            (link.join("../outside/x"), Some(false)),
        ];
        let found: Vec<(PathBuf, Option<bool>)> = cases
            .iter()
            .map(|(path, _)| (path.clone(), placed(&repo, path)))
            .collect();
        let back = resolved(&base.join("./repo/.."));
        let canonical_base = base.canonicalize();
        // Folders not made yet are appended, as they are, to the canonical form.
        let deep = resolved(&outside.join("not-made/yet"));
        let canonical_outside = outside.canonicalize();
        assert!(made.is_ok(), "{made:?}");
        assert_eq!(found, cases);
        assert_eq!(back.map(|r| r.folder).ok(), canonical_base.ok());
        assert_eq!(
            deep.ok(),
            canonical_outside.ok().map(|o| Resolved {
                folder: o.join("not-made/yet"),
                first_missing: Some(o.join("not-made")),
            })
        );
    }

    #[test]
    #[cfg(unix)]
    fn what_is_there_but_does_not_resolve_is_refused_with_its_own_error() {
        let base = TestFolder::new("test-broken");
        let made = fs::create_dir_all(&base)
            .and_then(|()| std::os::unix::fs::symlink(base.join("nowhere"), base.join("dangling")))
            .and_then(|()| fs::write(base.join("file"), ""));
        let dangling = resolved(&base.join("dangling/x"));
        let through_a_file = resolved(&base.join("file/x"));
        let missing = resolved(&base.join("nowhere/x"));
        assert!(made.is_ok(), "{made:?}");
        assert!(
            dangling
                .as_ref()
                .is_err_and(|e| e.contains("dangling") && e.contains("a link that leads nowhere")),
            "{dangling:?}"
        );
        assert!(
            through_a_file
                .as_ref()
                .is_err_and(|e| e.contains("cannot be resolved")
                    && !e.contains("a link that leads nowhere")),
            "{through_a_file:?}"
        );
        // A folder that is not there at all is one to make.
        assert!(missing.is_ok_and(|r| r.first_missing.is_some_and(|f| f.ends_with("nowhere"))),);
    }

    #[test]
    fn the_folders_made_are_removed_when_empty_and_never_one_that_existed() {
        let base = TestFolder::new("test-made");
        let made = fs::create_dir_all(base.join("kept"));
        let given = resolved(&base.join("kept/new/deeper/bench"));
        let folder = given.as_ref().map(|r| r.folder.clone()).unwrap_or_default();
        let made_too = fs::create_dir_all(&folder);
        let first = given.as_ref().ok().and_then(|r| r.first_missing.clone());
        let removed = given
            .as_ref()
            .map(Resolved::remove_made)
            .unwrap_or_default();
        let kept_stays = base.join("kept").is_dir();
        let new_gone = !base.join("kept/new").exists();
        // A folder made that holds something stays, and the folders above it.
        let again = resolved(&base.join("kept/new/deeper/bench"));
        let again_folder = again.as_ref().map(|r| r.folder.clone()).unwrap_or_default();
        let held = fs::create_dir_all(&again_folder)
            .and_then(|()| fs::write(again_folder.join("left"), ""));
        let none = again
            .as_ref()
            .map(Resolved::remove_made)
            .unwrap_or_default();
        let holding_stays = again_folder.join("left").is_file();
        // A folder that existed: nothing is made, nothing removed.
        let existing =
            resolved(&base.join("kept")).map(|r| (r.first_missing.is_none(), r.remove_made()));
        assert!(
            made.is_ok() && made_too.is_ok() && held.is_ok(),
            "{made:?} {made_too:?} {held:?}"
        );
        assert!(first.is_some_and(|f| f.ends_with("kept/new")));
        assert_eq!(removed, 3);
        assert!(kept_stays && new_gone);
        assert!(none == 0 && holding_stays);
        assert_eq!(existing, Ok((true, 0)));
    }

    /// No run folder left by an interrupted run.
    fn none_left(_own: &Path) -> Result<Vec<String>, Stop> {
        Ok(Vec::new())
    }

    #[test]
    #[cfg(unix)]
    fn the_folder_of_the_bench_is_the_one_compared_with_the_repository() {
        let base = TestFolder::new("test-own");
        let (repo, given) = (base.join("repo"), base.join("given"));
        let made = fs::create_dir_all(&repo)
            .and_then(|()| fs::create_dir_all(&given))
            .and_then(|()| std::os::unix::fs::symlink(&repo, given.join("own")));
        // The folder given is outside, the bench's folder in it a link into the repository.
        let through_a_link = match bench_folder_in(&repo, "SETTING", &given, "own") {
            Err(Stop::Usage(message)) => Some(message),
            _ => None,
        };
        let canonical_repo = repo.canonicalize();
        let elsewhere = bench_folder_in(&repo, "SETTING", &base.join("other"), "own");
        let canonical_base = base.canonicalize();
        assert!(made.is_ok(), "{made:?}");
        // The message says why, and names the folder compared, where the link leads, not the
        // folder given.
        assert!(
            through_a_link
                .as_ref()
                .is_some_and(|m| m.contains("must be outside the repository")
                    && canonical_repo
                        .as_ref()
                        .is_ok_and(|r| m.ends_with(&r.display().to_string()))),
            "{through_a_link:?}"
        );
        assert_eq!(
            elsewhere.ok().map(|r| r.folder),
            canonical_base.ok().map(|b| b.join("other").join("own"))
        );
    }

    #[test]
    fn a_run_folder_leaves_nothing_it_made() {
        let base = TestFolder::new("test-run");
        let made = fs::create_dir_all(&base);
        let bench = resolved(&base.join("new/own"));
        let run = bench
            .as_ref()
            .map_err(|e| Stop::Failed(e.clone()))
            .and_then(|b| RunFolder::make_with(b, "run-1", "test", none_left));
        let inside = run.as_ref().is_ok_and(|(r, _)| r.path().is_dir());
        drop(run);
        let gone = !base.join("new").exists();
        // A step that fails after the bench's folder is made: nothing made is left either.
        let failing = |_: &Path| Err(Stop::Failed("left runs".into()));
        let failed = bench
            .as_ref()
            .map_err(|e| Stop::Failed(e.clone()))
            .and_then(|b| RunFolder::make_with(b, "run-1", "test", failing))
            .is_err();
        let gone_again = !base.join("new").exists();
        assert!(made.is_ok(), "{made:?}");
        assert!(inside && gone);
        assert!(failed && gone_again);
    }

    #[test]
    #[cfg(unix)]
    fn a_bench_folder_that_was_there_stays() {
        let base = TestFolder::new("test-there");
        let (plain, target, link) = (base.join("plain"), base.join("target"), base.join("link"));
        let made = fs::create_dir_all(&plain)
            .and_then(|()| fs::create_dir_all(&target))
            .and_then(|()| std::os::unix::fs::symlink(&target, &link));
        let mut stayed = Vec::new();
        for (given, kept) in [(&plain, &plain), (&link, &target)] {
            let run = resolved(given)
                .map_err(Stop::Failed)
                .and_then(|b| RunFolder::make_with(&b, "run-1", "test", none_left));
            let ran = run.is_ok();
            drop(run);
            stayed.push(ran && kept.is_dir() && !kept.join("run-1").exists());
        }
        // The link still leads to its folder, which a later run resolves.
        let resolves = resolved(&link).is_ok();
        assert!(made.is_ok(), "{made:?}");
        assert_eq!(stayed, [true, true]);
        assert!(resolves);
    }

    #[test]
    fn a_run_folder_never_made_is_not_reported() {
        let base = TestFolder::new("test-file");
        let made = fs::create_dir_all(&base).and_then(|()| fs::write(base.join("own"), ""));
        // The bench's folder is a file: the run folder in it is never made.
        let bench = resolved(&base.join("own"));
        let failed = bench
            .as_ref()
            .map_err(|e| Stop::Failed(e.clone()))
            .and_then(|b| RunFolder::make_with(b, "run-1", "test", none_left))
            .is_err();
        let folder = |run_made| RunFolder {
            run: base.join("own/run-1"),
            run_made,
            bench: Resolved {
                folder: base.join("own"),
                first_missing: None,
            },
            who: "test",
        };
        let never_made = folder(false);
        let silent = never_made.remove();
        let mut made_once = folder(true);
        let said = made_once.remove();
        // Said once: not again when it is dropped.
        made_once.run_made = false;
        let file_stays = base.join("own").is_file();
        assert!(made.is_ok(), "{made:?}");
        assert!(failed && file_stays);
        assert_eq!(silent, None);
        assert!(said.is_some_and(|m| m.contains("could not remove")));
    }

    #[test]
    fn a_second_name_of_the_repository_is_the_repository() {
        // On macOS, `/System/Volumes/Data` holds the folders of the data volume under a second
        // name, which a canonical form keeps; read on this machine, never written here.
        // When the case does not arise on this machine, the test says so and checks nothing.
        let not_here = |why: &str| eprintln!("a_second_name_of_the_repository: not checked: {why}");
        let Ok(root) = crate::test_support::repository_root().canonicalize() else {
            return not_here("the root of the repository does not resolve");
        };
        let data = Path::new("/System/Volumes/Data");
        let Ok(relative) = root.strip_prefix("/") else {
            return not_here("the root is not an absolute path");
        };
        let second = data.join(relative);
        let of_second = identity(&second);
        if of_second.is_none() || of_second != identity(&root) {
            return not_here("no second name of the repository under /System/Volumes/Data");
        }
        let inside = resolved(&second.join("not-made-yet"));
        if inside.as_ref().is_ok_and(|r| r.folder.starts_with(&root)) {
            return not_here("this macOS gives the canonical form the first name");
        }
        assert!(inside.is_ok_and(|r| in_repository(&root, &r.folder)));
        assert!(
            resolved(&data.join("not-made-yet")).is_ok_and(|r| !in_repository(&root, &r.folder))
        );
    }

    #[test]
    fn a_folder_is_masked_only_where_it_is_a_whole_folder() {
        fn mask(text: &str) -> Cow<'_, str> {
            mask_folder(text, "/tmp", "<temp>", false)
        }
        // Without the name: the text itself, not a copy.
        assert!(matches!(mask("/var/x"), Cow::Borrowed("/var/x")));
        assert_eq!(mask("/tmp/x"), "<temp>/x");
        assert_eq!(mask("/tmp"), "<temp>");
        assert_eq!(mask("\"/tmp\""), "\"<temp>\"");
        assert_eq!(
            mask("--output /tmp/r.json and /tmp"),
            "--output <temp>/r.json and <temp>"
        );
        // Inside a longer name: not the folder.
        assert_eq!(mask("/r/target/tmp/x"), "/r/target/tmp/x");
        assert_eq!(mask("/tmpfiles/x"), "/tmpfiles/x");
        assert_eq!(mask("/tmp.d/x"), "/tmp.d/x");
        assert_eq!(
            mask("/r/target/tmp/x and /tmp/y"),
            "/r/target/tmp/x and <temp>/y"
        );
        assert_eq!(mask_folder("/tmp/x", "", "<temp>", false), "/tmp/x");
        // Right after a match, the next one is read against the whole text.
        assert_eq!(mask("/tmp/tmp/x"), "<temp>/tmp/x");
        // Before any character that is not of a name, as a plain replace did.
        assert_eq!(mask("/tmp: denied"), "<temp>: denied");
        assert_eq!(mask("(/tmp), /tmp; /tmp"), "(<temp>), <temp>; <temp>");
        // In the text of a JSON file, escapes on either side.
        assert_eq!(
            mask(r#"{"error": "\"/tmp\" is full\n/tmp/x: denied"}"#),
            r#"{"error": "\"<temp>\" is full\n<temp>/x: denied"}"#
        );
        assert_eq!(mask(r#"["/tmp\n"]"#), r#"["<temp>\n"]"#);
        assert_eq!(mask("/r/target/tmp/tmp/x"), "/r/target/tmp/tmp/x");
        // The fallback of a replayed line stays as it is: `/tmp` inside it is not masked, and
        // the line as this system writes it goes through the mask of its real temp names.
        let replay = "--output \"${TMPDIR:-/tmp}\"/r.json";
        assert_eq!(mask(replay), replay);
        let replay = format!("--output \"{TEMP_IN_A_SHELL}\"/r.json");
        assert_eq!(hide_personal(&replay), replay);
    }

    #[test]
    #[cfg(target_os = "macos")]
    fn the_replayed_temporary_folder_is_the_one_the_system_takes() {
        let expand = |tmpdir: Option<&str>| {
            let mut shell = Command::new("sh");
            shell.args(["-c", &format!("printf %s \"{TEMP_IN_A_SHELL}\"")]);
            match tmpdir {
                Some(value) => shell.env("TMPDIR", value),
                None => shell.env_remove("TMPDIR"),
            };
            shell
                .output()
                .ok()
                .and_then(|o| String::from_utf8(o.stdout).ok())
                .map(PathBuf::from)
                .and_then(|p| p.canonicalize().ok())
        };
        // Set, the variable wins.
        let given = env::temp_dir();
        assert_eq!(
            expand(Some(&given.display().to_string())),
            given.canonicalize().ok()
        );
        // Unset, the folder the system then takes: the per-user one, which this process has as
        // its temporary folder unless TMPDIR names another one.
        let unset = expand(None);
        assert!(unset.is_some());
        if env::var_os("TMPDIR").is_some() && unset != given.canonicalize().ok() {
            eprintln!(
                "the_replayed_temporary_folder: not checked unset: TMPDIR names another folder"
            );
            return;
        }
        assert_eq!(unset, given.canonicalize().ok());
    }

    /// A word of a replayed command reaches the temporary folder through its variable, and a
    /// mask never stands bare in it once the command is hidden.
    #[test]
    fn a_word_replays_without_a_bare_mask() {
        for temp in temp_names() {
            let inside = Path::new(temp).join("r").display().to_string();
            let tail = inside.strip_prefix(temp.as_str()).unwrap_or_default();
            let word = format!("--results-dir={inside}");
            assert_eq!(
                shell_word(&word),
                format!("--results-dir=\"{TEMP_IN_A_SHELL}\"{}", quote(tail)),
                "{temp}"
            );
            // Hidden, nothing of the mask stands outside quotes.
            assert!(!hide_personal(&shell_word(&word)).contains("<temp>"));
        }
        assert_eq!(shell_word("--profile=dev"), "--profile=dev");
        assert_eq!(shell_word("two words"), "'two words'");
        assert_eq!(shell_word("target/x/tmpfiles"), "target/x/tmpfiles");
        if let Ok(home) = env::var("HOME")
            && !home.is_empty()
            && !home.contains(unmaskable)
            && !home.contains('\'')
            && !temp_names().iter().any(|temp| home.contains(temp.as_str()))
        {
            let word = format!("--build-dir={home}/b");
            // Quoted whole: the mask of the home stays inside the quotes.
            assert_eq!(shell_word(&word), format!("'{word}'"));
        }
    }

    #[test]
    fn the_temporary_folder_is_masked_under_both_its_names() {
        let given = env::temp_dir();
        // The mask keeps the separator of the system (`\` on Windows).
        let masked = Path::new("<temp>").join("x").display().to_string();
        // As the system gives it (with its final separator) and in its canonical form (on
        // Windows, the form `\\?\C:\…`).
        let raw = given.join("x").display().to_string();
        assert_eq!(hide_personal(&raw), masked);
        if let Ok(canonical) = given.canonicalize() {
            assert_eq!(
                hide_personal(&canonical.join("x").display().to_string()),
                masked
            );
        }
        assert_eq!(hide_personal("12.5 ms"), "12.5 ms");
    }

    /// The root of a system names no folder: hidden, it would hide the start of every path.
    #[test]
    fn a_root_is_no_folder_to_hide() {
        assert_eq!(named_folder(Path::new("/")), None);
        assert_eq!(named_folder(Path::new("")), None);
        #[cfg(windows)]
        assert_eq!(named_folder(Path::new("C:\\")), None);
        assert_eq!(named_folder(Path::new("/tmp/")).as_deref(), Some("/tmp"));
    }

    /// The user's name is hidden where it is a word, never inside another one: a commit or a
    /// word that holds its letters stays as it is.
    #[test]
    fn the_user_is_hidden_only_as_a_whole_word() {
        let mask = |text: &str| mask_where(text, "ann", "<user>", whole_word, false).into_owned();
        assert_eq!(mask("ann"), "<user>");
        assert_eq!(
            mask("ann@host, /x/ann/y ann-mac"),
            "<user>@host, /x/<user>/y <user>-mac"
        );
        assert_eq!(
            mask("channel 0annf1 anna my_ann"),
            "channel 0annf1 anna my_ann"
        );
        assert_eq!(
            mask("\u{1b}[1;32mann\u{1b}[0m"),
            "\u{1b}[1;32m<user>\u{1b}[0m"
        );
        // A name that is also the word of a field keeps the format readable.
        for user in user_names(|name| env::var(name)) {
            let hidden = hidden_value(&json!({ user.as_str(): [user.as_str()] }));
            assert_eq!(hidden, json!({ user.as_str(): ["<user>"] }));
        }
    }

    /// The variables of an environment that holds only `given`, as `env::var` reads them.
    fn only(
        given: &'static [(&'static str, &'static str)],
    ) -> impl Fn(&str) -> Result<String, env::VarError> {
        move |name| {
            given
                .iter()
                .find(|(known, _)| *known == name)
                .map(|(_, value)| (*value).to_owned())
                .ok_or(env::VarError::NotPresent)
        }
    }

    /// The user's name is read from both variables, an absent or empty one left out: two names are
    /// both hidden, and a name no result can hide is refused from either variable.
    #[test]
    fn the_user_is_read_hidden_and_checked_under_both_its_variables() {
        assert!(user_names(only(&[])).is_empty());
        let named: [(&'static [(&'static str, &'static str)], &str); 6] = [
            (&[("USER", "ann")], "<user> bob ann_mac"),
            (&[("USERNAME", "ann")], "<user> bob ann_mac"),
            (&[("USER", ""), ("USERNAME", "ann")], "<user> bob ann_mac"),
            (
                &[("USER", "ann"), ("USERNAME", "ann")],
                "<user> bob ann_mac",
            ),
            (
                &[("USER", "ann"), ("USERNAME", "bob")],
                "<user> <user> ann_mac",
            ),
            (
                &[("USER", "ann"), ("USERNAME", "ann bob")],
                "<user> ann_mac",
            ),
        ];
        for (given, expected) in named {
            let hidden = hide_users(
                "ann bob ann_mac".to_owned(),
                &user_names(only(given)),
                false,
            );
            assert_eq!(hidden, expected, "{given:?}");
            assert!(maskable_in(&[], only(given), false).is_ok(), "{given:?}");
        }
        // The second name is the word of the mask the first one left.
        let both = user_names(only(&[("USER", "jsmith"), ("USERNAME", "user")]));
        assert_eq!(
            hide_users("/x/jsmith/y user <jsmith>".to_owned(), &both, false),
            "/x/<user>/y <user> <<user>>"
        );
        let refused: [&'static [(&'static str, &'static str)]; 2] =
            [&[("USER", "a\"b")], &[("USERNAME", "a\"b")]];
        for given in refused {
            assert!(
                matches!(maskable_in(&[], only(given), true), Err(Stop::Usage(_))),
                "{given:?}"
            );
        }
    }

    /// Under Windows, a home directory holds `\` and can be hidden: it is accepted, whatever its case
    /// or its separators where a program names it. Faults: `\` refused (request 207); the case of the
    /// user's name compared, which leaves it in a published result (request 213).
    #[test]
    fn under_windows_the_home_and_the_user_are_hidden_in_every_form() {
        let homes = [
            PathBuf::from("C:\\Home\\annabelle"),
            PathBuf::from("C:\\Home\\ann\""),
        ];
        let maskable = |homes, windows| maskable_in(homes, only(&[("USERNAME", "Ann")]), windows);
        assert!(maskable(&homes[..1], true).is_ok());
        assert!(matches!(maskable(&homes[..1], false), Err(Stop::Usage(_))));
        assert!(matches!(maskable(&homes, true), Err(Stop::Usage(_))));

        let temps = ["C:\\Home\\annabelle\\Temp".to_owned()];
        let home = ["C:\\Home\\annabelle".to_owned()];
        let users = ["Annabelle".to_owned()];
        let hide =
            |text: &str| hide_users(hide_folders_in(text, &temps, &home, true), &users, true);
        for (text, hidden) in [
            ("C:\\Home\\annabelle\\x", "<home>\\x"),
            ("c:/HOME/Annabelle/x", "<home>/x"),
            ("\"C:\\\\Home\\\\ANNABELLE\\\\x\"", "\"<home>\\\\x\""),
            ("C:\\HOME\\ANNABE~1\\TEMP\\x", "<temp>\\x"),
            (
                "\"c:\\\\home\\\\annabelle\\\\temp\\\\x\"",
                "\"<temp>\\\\x\"",
            ),
            ("D:\\Copies\\ANNABELLE\\x", "D:\\Copies\\<user>\\x"),
            ("D:\\Copies\\ANNABE~1\\x", "D:\\Copies\\<user>\\x"),
            ("file:///d:/my%20annabelle/x", "file:///d:/my%20<user>/x"),
            ("{\\u0022annabelle\\u0022}", "{\\u0022<user>\\u0022}"),
            ("annabelles 0annabelle1", "annabelles 0annabelle1"),
        ] {
            assert_eq!(hide(text), hidden, "{text}");
        }
        // A short name of a user is hidden alone, never in a word, its letters numbers or not.
        let short = |text: &str| hide_users(text.to_owned(), &["al".to_owned()], true);
        for (text, hidden) in [
            ("al, D:\\AL\\x", "<user>, D:\\<user>\\x"),
            ("final algo ALU signal", "final algo ALU signal"),
            (
                "r\\u00e9al r%C3%A9al r\u{e9}al",
                "r\\u00e9al r%C3%A9al r\u{e9}al",
            ),
        ] {
            assert_eq!(short(text), hidden, "{text}");
        }
        assert_eq!(
            hide_users("xann-ann-ann".to_owned(), &["ann-ann".to_owned()], false),
            "xann-<user>"
        );
        // Elsewhere, another case is another name.
        assert_eq!(
            hide_users("ANN ann".to_owned(), &["ann".to_owned()], false),
            "ANN <user>"
        );
    }

    /// The home and the user of this machine are hidden as a program of this machine writes them:
    /// between quotes, and under Windows in another case.
    #[test]
    fn the_home_of_this_machine_is_hidden_as_programs_write_it() {
        let Some(home) = env::home_dir().and_then(|home| named_folder(&home)) else {
            panic!("no home directory: the mask of the result cannot be tried");
        };
        assert!(check_maskable().is_ok());
        let mut written = vec![home.clone(), format!("{home:?}")];
        if cfg!(windows) {
            written.extend([
                home.to_uppercase(),
                home.to_lowercase(),
                home.replace('\\', "/"),
            ]);
        }
        for text in written {
            assert_eq!(hide_personal(&text).trim_matches('"'), "<home>");
        }
    }

    /// A folder is hidden in the texts of a result before JSON escapes them: after the colour of
    /// a log, its escape character written `\u001b`, and with the separators of Windows, doubled.
    #[test]
    fn a_folder_is_hidden_in_a_text_json_escapes() {
        let file = env::temp_dir().join("x").display().to_string();
        let hidden = Path::new("<temp>").join("x").display().to_string();
        let log = json!({ "log": format!("\u{1b}[32m{file}\u{1b}[0m") });
        let Ok(written) = hidden_json(&log) else {
            panic!("a log is written");
        };
        let read: Result<Value, _> = serde_json::from_str(&written);
        assert_eq!(
            read.ok(),
            Some(json!({ "log": format!("\u{1b}[32m{hidden}\u{1b}[0m") }))
        );
    }

    #[test]
    fn wholes_are_read_from_a_source() {
        let source = "const ONE: &str = \"a=b,c\";\n";
        assert_eq!(whole_in_source(source, "MISSING"), None);
        assert_eq!(whole_in_source("pub const N: usize = 12;\n", "N"), Some(12));
        assert_eq!(whole_in_source(source, "ONE"), None);
    }

    #[test]
    fn output_needs_a_value() {
        assert!(arguments(&owned(&["--output"])).is_err());
        assert!(arguments(&owned(&["--output", "--trial"])).is_err());
        assert!(arguments(&owned(&["--output", ""])).is_err());
        assert!(matches!(
            arguments(&owned(&["--trial", "--output", "x.json"])),
            Ok((true, Some(_)))
        ));
        assert!(arguments(&owned(&["--other"])).is_err());
    }

    #[test]
    fn a_trial_cannot_slip_into_the_results_by_dots() {
        let root = Path::new("/r");
        let sneaky = normalized(Path::new("/r/bench/resultats/brut/../P1/x.json"));
        assert_eq!(sneaky, Path::new("/r/bench/resultats/P1/x.json"));
        assert!(matches!(
            check_output(root, &sneaky, true),
            Err(Stop::Refused(m)) if m.ends_with("(trial_in_results)")
        ));
        // A result that exists is refused for its own reason.
        let folder = TestFolder::new("output");
        let existing = folder.join("x.json");
        assert!(fs::write(&existing, "").is_ok());
        let exists = check_output(root, &existing, false);
        assert!(
            matches!(&exists, Err(Stop::Refused(m)) if m.ends_with("(result_exists)")),
            "{:?}",
            exists.err().map(|stop| stop.message().to_owned())
        );
        assert!(
            check_output(
                root,
                &normalized(Path::new("/r/bench/resultats/brut/./x.json")),
                true
            )
            .is_ok()
        );
        assert!(check_output(root, Path::new("/elsewhere/x.json"), true).is_ok());
    }

    /// The folder a trial writes in is judged as the system resolves it: a link in the raw folder,
    /// or the results named with another case where the system reads both the same, leads to the
    /// results all the same.
    #[cfg(unix)]
    #[test]
    fn a_trial_cannot_slip_into_the_results_by_a_link_or_a_case() {
        let root = TestFolder::new("trial-output");
        let results = root.join(RESULTS);
        let raw = results.join(RAW);
        assert!(fs::create_dir_all(results.join("P1")).is_ok());
        assert!(fs::create_dir_all(&raw).is_ok());
        assert!(std::os::unix::fs::symlink(results.join("P1"), raw.join("link")).is_ok());
        let refused = |output: &Path| {
            matches!(
                check_output(&root, output, true),
                Err(Stop::Refused(m)) if m.ends_with("(trial_in_results)")
            )
        };
        assert!(refused(&raw.join("link/x.json")));
        assert!(refused(&results.join("P1/x.json")));
        assert!(!refused(&raw.join("x.json")));
        assert!(!refused(&raw.join("new/x.json")));
        let other_case = root.join(RESULTS.to_uppercase());
        // Only where the system reads both names as one folder.
        if other_case.is_dir() {
            assert!(refused(&other_case.join("P1/x.json")));
        }
    }

    /// The name of the whole measure is refused to a part, by whatever path it is given.
    #[test]
    fn a_part_never_takes_the_name_of_the_whole() {
        let folder = test_support::TestFolder::new("full-name");
        let root: &Path = &folder;
        let results = root.join(RESULTS).join("P1");
        assert!(fs::create_dir_all(&results).is_ok());
        let full = format!("{RESULTS}/P1/b.json");
        let part = format!("{RESULTS}/P1/b-part.json");
        let check = |output: &Path, own: &str| check_full_name(root, output, own, &full, &[]);
        assert!(matches!(
            check(&root.join(&full), &part),
            Err(Stop::Usage(m)) if m.contains("name of the whole measure")
        ));
        assert!(check(&results.join("B.json"), &part).is_err());
        assert!(check(&root.join(&part), &part).is_ok());
        assert!(check(&root.join(&full), &full).is_ok());
        // Shorter lists are a part too: refused under the whole name, admitted under another.
        let short = ["T3DD_X_SIZES".to_owned()];
        assert!(matches!(
            check_full_name(root, &root.join(&full), &full, &full, &short),
            Err(Stop::Usage(m)) if m.contains("T3DD_X_SIZES") && m.contains(OUTPUT_OPTION)
        ));
        assert!(check_full_name(root, &root.join(&part), &full, &full, &short).is_ok());
        // Two names of one folder are one folder; a folder in another is not the other.
        #[cfg(unix)]
        {
            let link = root.join("link");
            assert!(std::os::unix::fs::symlink(&results, &link).is_ok());
            assert!(check(&link.join("b.json"), &part).is_err());
            let [direct, linked] = [&results, &link].map(|path| resolved(path).map(|r| r.folder));
            assert!(
                direct.is_ok_and(|a: PathBuf| linked.is_ok_and(|b: PathBuf| same_folder(&a, &b)))
            );
        }
        assert!(!same_folder(root, &results) && !same_folder(&results, root));
    }

    /// A run stopped before it wrote anything leaves no raw folder, nor the ones made above it; a
    /// folder that was there, or that holds something, stays.
    #[test]
    fn an_empty_raw_folder_is_not_left_behind() {
        let root = TestFolder::new("raw-folder");
        let kept = root.join("brut");
        assert!(fs::create_dir(&kept).is_ok());
        let raw = kept.join("bench/date");
        let made = RawFolder::make(&raw);
        assert!(made.is_ok() && raw.is_dir());
        drop(made);
        assert!(kept.is_dir() && !kept.join("bench").exists());
        let made = RawFolder::make(&raw);
        assert!(fs::write(raw.join("failed.json"), "{}").is_ok());
        drop(made);
        assert!(raw.join("failed.json").is_file());
    }

    /// A head that left its commit moved, even when it came back to it: what was built in between
    /// is of another commit.
    #[test]
    fn a_head_that_came_back_to_its_commit_moved() {
        let root = TestFolder::new("head");
        let git = |args: &[&str]| {
            let done = crate::test_support::isolated_git(&root)
                .args([
                    "-c",
                    "user.name=t",
                    "-c",
                    "user.email=t@t",
                    "-c",
                    "commit.gpgsign=false",
                ])
                .args(args)
                .output();
            assert!(done.as_ref().is_ok_and(|o| o.status.success()), "{done:?}");
        };
        git(&["init", "--quiet"]);
        git(&["commit", "--quiet", "--allow-empty", "-m", "one"]);
        git(&["commit", "--quiet", "--allow-empty", "-m", "two"]);
        let start = Head::read(&root);
        let Ok(head) = &start else {
            panic!("{start:?}");
        };
        assert_eq!(head.moved(&start), None);
        // Entries of the journal that keep the commit are no move.
        git(&["reset", "--quiet", "--hard", "HEAD"]);
        git(&["checkout", "--quiet", "-b", "other"]);
        assert_eq!(head.moved(&Head::read(&root)), None);
        git(&["checkout", "--quiet", "--detach", "HEAD~1"]);
        let away = head.moved(&Head::read(&root));
        assert!(away.is_some_and(|said| said.contains(" then ")));
        git(&["checkout", "--quiet", &head.commit]);
        let back = head.moved(&Head::read(&root));
        assert!(
            back.as_ref()
                .is_some_and(|said| said.contains("taken again")),
            "{back:?}"
        );
        // Nor do they hide the move made before them.
        git(&["reset", "--quiet", "--hard", "HEAD"]);
        assert_eq!(head.moved(&Head::read(&root)), back);
        assert!(head.moved(&Err("gone".to_owned())).is_some());
    }

    /// The last move is the last entry whose commit is not the one before it; the oldest entry is
    /// one, and a journal without an entry has none.
    #[test]
    fn the_last_move_of_a_journal_changed_the_commit() {
        assert_eq!(
            last_move("b 4 reset\nb 3 checkout\na 2 c\nb 1 c"),
            "b 3 checkout"
        );
        assert_eq!(last_move("a 2 reset\na 1 clone"), "a 1 clone");
        assert_eq!(last_move(""), "");
    }

    #[test]
    fn quoted_words_run_again() {
        assert_eq!(quote("target/x"), "target/x");
        assert_eq!(quote("--profile=dev"), "--profile=dev");
        assert_eq!(quote("two words"), "'two words'");
        assert_eq!(quote("a\"b"), "'a\"b'");
        // Letters beyond ASCII are quoted: a shell's reading of them depends on its locale.
        assert_eq!(quote("mesures/été"), "'mesures/été'");
        assert_eq!(
            quote(r#"target.aarch64-apple-darwin.rustflags=["-C","target-cpu=apple-m2"]"#),
            r#"'target.aarch64-apple-darwin.rustflags=["-C","target-cpu=apple-m2"]'"#
        );
        assert_eq!(quote("it's"), r"'it'\''s'");
        assert_eq!(quote(""), "''");
    }

    #[test]
    fn load_averages_are_read() {
        assert_eq!(
            load_averages("{ 6.47 11.14 22.88 }"),
            json!([6.47, 11.14, 22.88])
        );
    }

    fn process(pid: u32, cpu: f64, program: &str) -> Process {
        Process {
            pid,
            ppid: 1,
            cpu,
            program: program.to_owned(),
        }
    }

    fn running_of(compilers: &[&str], tools: &[&str]) -> Running {
        Running {
            compilers: owned(compilers),
            tools: owned(tools),
            unread: None,
        }
    }

    #[test]
    fn alone_or_refused() {
        let quiet = running_of(&[], &[]);
        let compiler = running_of(&["12 rustc"], &[]);
        let bench = running_of(&[], &["13 xtask"]);
        let changes = owned(&[" M a.rs"]);
        let refused = |r: Result<(), Stop>| matches!(r, Err(Stop::Refused(_)));
        assert!(refuse_unless_alone(false, false, &quiet, &[]).is_ok());
        // Another bench or a measured program stops a trial too.
        assert!(refused(refuse_unless_alone(true, true, &bench, &[])));
        assert!(refused(refuse_unless_alone(false, true, &bench, &[])));
        // Processes not read are no other bench: the load that cannot be read, for a trial too.
        let unread = Running {
            unread: Some("ps: killed".to_owned()),
            ..running_of(&[], &[])
        };
        for trial in [false, true] {
            let stopped = refuse_unless_alone(trial, true, &unread, &[]);
            assert!(
                matches!(&stopped, Err(Stop::Load(m)) if m.ends_with("(load_unreadable)")),
                "{stopped:?}"
            );
        }
        // A trial goes on with a compiler and changes; a measure does not, unless allowed.
        assert!(refuse_unless_alone(true, false, &compiler, &changes).is_ok());
        assert!(refused(refuse_unless_alone(false, false, &compiler, &[])));
        assert!(refuse_unless_alone(false, true, &compiler, &[]).is_ok());
        assert!(refused(refuse_unless_alone(false, true, &quiet, &changes)));
        // The reason ends the message, after the last change, with no line break before it.
        let tree = refuse_unless_alone(false, true, &quiet, &changes);
        assert!(
            matches!(&tree, Err(Stop::Refused(m)) if m.ends_with(":\n M a.rs (tree_changed)")),
            "{:?}",
            tree.err().map(|stop| stop.message().to_owned())
        );
    }

    #[test]
    fn verdicts_of_a_run() {
        let rest = json!({ "load_percent": 10, "thermal_pressure_level": 0 });
        let quiet = Wait {
            waited_seconds: 0,
            load_at_start: 10,
            quiet: true,
        };
        let none = running_of(&[], &[]);
        let base = Observed {
            trial: false,
            load_limit: 400,
            thermal_limit: 0,
            wait: &quiet,
            before: &rest,
            after: &rest,
            running_before: &none,
            running_after: &none,
            head_moved: None,
            tree_end: &[],
        };
        assert_eq!(verdicts(&base), (vec![], vec![], vec![]));

        // Not at rest: a trial, a load over the limit, a compiler, the heat, a load unread.
        assert_eq!(
            verdicts(&Observed {
                trial: true,
                ..base
            })
            .0
            .len(),
            1
        );
        let busy = Wait {
            quiet: false,
            load_at_start: 900,
            ..quiet
        };
        assert_eq!(
            verdicts(&Observed {
                wait: &busy,
                ..base
            })
            .0
            .len(),
            1
        );
        let compiler = running_of(&["7 rustc"], &[]);
        let (not_at_rest, integrity, _) = verdicts(&Observed {
            running_after: &compiler,
            ..base
        });
        assert_eq!((not_at_rest.len(), integrity.len()), (1, 0));
        let hot = json!({ "load_percent": 10, "thermal_pressure_level": 1 });
        let unread = json!({ "load_percent": null, "thermal_pressure_level": null });
        assert_eq!(
            verdicts(&Observed {
                before: &hot,
                ..base
            })
            .0
            .len(),
            1
        );
        // The setting raises the limit; an unread level stays over any limit.
        let tolerant = Observed {
            thermal_limit: 1,
            ..base
        };
        assert!(
            verdicts(&Observed {
                before: &hot,
                ..tolerant
            })
            .0
            .is_empty()
        );
        // A reading that failed: said so, never as a level over the limit.
        let unread_heat = json!({ "load_percent": 10, "thermal_pressure_level": null });
        assert_eq!(
            verdicts(&Observed {
                before: &unread_heat,
                ..tolerant
            })
            .0,
            ["the thermal pressure before the run could not be read"]
        );
        // After: the load and the thermal pressure, both unread.
        assert_eq!(
            verdicts(&Observed {
                after: &unread,
                ..base
            })
            .0
            .len(),
            2
        );
        // A thermal pressure the system does not give is said, not held against the
        // machine: at rest, and the result says it was not read, and on which system.
        let not_given = json!({
            "load_percent": 10,
            "thermal_pressure_level": null,
            "thermal_pressure_unread": "not read on windows: no reading here",
        });
        let (not_at_rest, integrity, not_read) = verdicts(&Observed {
            before: &not_given,
            after: &not_given,
            ..base
        });
        assert!(not_at_rest.is_empty() && integrity.is_empty());
        assert_eq!(
            not_read,
            [
                "the thermal pressure before the run: not read on windows: no reading here",
                "the thermal pressure after the run: not read on windows: no reading here",
            ]
        );
        // A level read stays judged by the limit, whatever else the conditions hold.
        let hot_and_said = json!({
            "load_percent": 10,
            "thermal_pressure_level": 1,
            "thermal_pressure_unread": "not read on windows: no reading here",
        });
        let judged = verdicts(&Observed {
            before: &hot_and_said,
            ..base
        });
        assert_eq!((judged.0.len(), judged.2.len()), (1, 0));

        // Unsound, set aside: the commit, the tree out of a trial, a bench running after.
        assert_eq!(
            verdicts(&Observed {
                head_moved: Some("a then b"),
                ..base
            })
            .1
            .len(),
            1
        );
        let tree = owned(&[" M a.rs"]);
        assert_eq!(
            verdicts(&Observed {
                tree_end: &tree,
                ..base
            })
            .1
            .len(),
            1
        );
        let trial_tree = verdicts(&Observed {
            trial: true,
            tree_end: &tree,
            ..base
        });
        assert!(trial_tree.1.is_empty());
        // Processes not read at the end are said for what they are, not as a bench that ran.
        let unread = Running {
            unread: Some("ps: killed".to_owned()),
            ..running_of(&[], &[])
        };
        let (_, integrity, _) = verdicts(&Observed {
            running_after: &unread,
            ..base
        });
        assert!(
            matches!(&integrity[..], [said] if said.starts_with("the processes could not be read")),
            "{integrity:?}"
        );
        let bench = running_of(&[], &["9 prep-maths-kernels"]);
        let (_, integrity, _) = verdicts(&Observed {
            running_after: &bench,
            ..base
        });
        assert_eq!(integrity.len(), 1);
        assert!(integrity[0].contains("prep-maths-kernels"));
    }

    #[test]
    fn the_variables_recorded_are_sorted_by_name() {
        let given = [
            ("T3DD_B", "2"),
            ("PATH", "/b"),
            ("T3DD_A", "1"),
            ("T3DD_C", "3"),
        ]
        .map(|(name, value)| (name.into(), value.into()));
        let recorded = variables_named(given, OWN_VARIABLE_PREFIX);
        let names: Vec<&str> = recorded.keys().map(String::as_str).collect();
        assert_eq!(names, ["T3DD_A", "T3DD_B", "T3DD_C"]);
        assert_eq!(
            serde_json::to_string(&recorded).ok().as_deref(),
            Some(r#"{"T3DD_A":"1","T3DD_B":"2","T3DD_C":"3"}"#)
        );
    }

    #[test]
    fn a_result_never_replaces_a_file() {
        let folder = TestFolder::new("write-new");
        let file = folder.join("deeper/result.json");
        assert!(write_new(&file, "one").is_ok());
        assert!(write_new(&file, "two").is_err());
        assert_eq!(fs::read_to_string(&file).ok().as_deref(), Some("one"));
    }

    #[test]
    fn the_lock_is_taken_once_and_released() {
        let folder = TestFolder::new("lock");
        let file = folder.join("bench.flock");
        let me = std::process::id().to_string();
        let holder = folder.join("bench.flock.pid");
        {
            let first = MachineLock::take(&file);
            assert!(first.is_ok());
            // Read beside the lock, by another handle: the lock file itself may not be
            // readable while it is held.
            assert_eq!(fs::read_to_string(&holder).ok(), Some(me.clone()));
            // The lock is held: a second take is refused, says why, and names the holder.
            match MachineLock::take(&file) {
                Err(Stop::Refused(message)) => {
                    assert!(message.ends_with("(machine_locked)"), "{message}");
                    assert!(message.contains(&format!("process {me}")), "{message}");
                }
                _ => panic!("a second take of the lock is refused"),
            }
        }
        // Dropped: released, the holder no longer named, and taken again.
        assert!(!holder.exists());
        assert!(MachineLock::take(&file).is_ok());
        assert!(!holder.exists());
        // A holder that cannot be written (a folder has its name) leaves the lock released.
        assert!(fs::create_dir(&holder).is_ok());
        assert!(matches!(MachineLock::take(&file), Err(Stop::Failed(_))));
        assert!(machine_free(&file).is_ok());
    }

    /// The last line of a run that ended well names the bench, then the file of its result.
    #[test]
    fn the_last_line_of_a_run_names_its_result() {
        let root = Path::new("/repository");
        let home = Path::new("/somewhere/ann");
        let head = format!("prep-memoire{AFTER_THE_NAME}{RESULT_HEAD}");
        let line = |written: &Path| result_line("prep-memoire", written, root, Some(home));
        // Under the root: from it, one word of a shell, which reads `\` bare as an escape.
        let relative = Path::new("bench")
            .join("resultats")
            .join("P1")
            .join("prep-memoire.json");
        let word = if cfg!(windows) {
            r"'bench\resultats\P1\prep-memoire.json'"
        } else {
            "bench/resultats/P1/prep-memoire.json"
        };
        assert_eq!(line(&root.join(relative)), format!("{head}{word}"));
        // Under the home directory: from `"$HOME"`, never the home itself.
        let mine = line(&home.join("results").join("x.json"));
        assert!(mine.starts_with(&format!("{head}\"$HOME\"/")), "{mine}");
        assert!(!mine.contains("/somewhere/ann"), "{mine}");
        // Absolute, out of them: its personal paths hidden, quoted as one word.
        if let Ok(real) = env::var("HOME")
            && Path::new(&real).parent().is_some()
        {
            let elsewhere = line(&Path::new(&real).join("elsewhere.json"));
            assert!(!elsewhere.contains(&real), "{elsewhere}");
            let hidden = Path::new("<home>").join("elsewhere.json");
            assert!(
                elsewhere.ends_with(&format!("'{}'", hidden.display())),
                "{elsewhere}"
            );
        }
    }

    /// A bench named as its program runs; one named otherwise is refused (2), by both names.
    #[test]
    fn a_bench_is_named_as_its_program() {
        let program = Path::new("target").join("debug").join("prep-memoire");
        assert!(named_as_its_program("prep-memoire", &program).is_ok());
        assert!(named_as_its_program("prep-memoire", &program.with_extension("exe")).is_ok());
        match named_as_its_program("prep-memoire-2", &program) {
            Err(Stop::Usage(message)) => {
                assert!(message.contains("`prep-memoire-2`"), "{message}");
            }
            _ => panic!("a bench named otherwise than its program is refused (2)"),
        }
    }

    /// The machine seen free is left free, and its holder file untouched; held, it is refused as
    /// a second take is, the holder named.
    #[test]
    fn the_machine_is_seen_free_or_held() {
        let folder = TestFolder::new("lock-free");
        let file = folder.join("bench.flock");
        let holder = folder.join("bench.flock.pid");
        assert!(machine_free(&file).is_ok());
        assert!(!holder.exists());
        assert!(
            machine_free(&file).is_ok(),
            "the lock seen free is not kept"
        );
        {
            let held = MachineLock::take(&file);
            assert!(held.is_ok());
            match machine_free(&file) {
                Err(Stop::Refused(message)) => {
                    assert!(message.ends_with("(machine_locked)"), "{message}");
                    let me = std::process::id();
                    assert!(message.contains(&format!("process {me}")), "{message}");
                }
                _ => panic!("a held machine is refused"),
            }
        }
        assert!(machine_free(&file).is_ok());
    }

    /// A lock dropped is released, even while another process shares its open file: what a
    /// process started by another thread at that moment does, until it runs its program.
    #[cfg(unix)]
    #[test]
    fn a_lock_dropped_is_released_while_another_process_shares_its_file() {
        use std::process::Stdio;

        let folder = TestFolder::new("lock-shared");
        let file = folder.join("bench.flock");
        let Ok(held) = MachineLock::take(&file) else {
            panic!("the lock is taken");
        };
        // A process whose output is the open file of the lock, and which runs until its input
        // is closed: it shares the file for as long as the test needs.
        let sharer = held.file.try_clone().and_then(|shared| {
            Command::new("cat")
                .stdin(Stdio::piped())
                .stdout(shared)
                .spawn()
        });
        let Ok(mut sharer) = sharer else {
            panic!("the process that shares the file of the lock starts");
        };
        drop(held);
        let again = MachineLock::take(&file);
        // Its input closed, the process ends; it is waited for before the test does.
        drop(sharer.stdin.take());
        assert!(sharer.wait().is_ok());
        assert!(again.is_ok(), "the lock dropped is taken again");
        drop(again);
    }

    /// The lock of the machine is in the temporary folder the system gives, whatever the
    /// system: never a path written for one. The machine's own is never taken by a test (how
    /// a lock is taken and released: `the_lock_is_taken_once_and_released`).
    #[test]
    fn the_lock_of_the_machine_is_in_the_system_s_temporary_folder() {
        let lock = machine_lock();
        assert!(lock.is_absolute(), "{}", lock.display());
        assert_eq!(lock.parent(), Some(env::temp_dir().as_path()));
        assert_eq!(
            lock.file_name().and_then(|name| name.to_str()),
            Some(MACHINE_LOCK_NAME)
        );
    }

    /// A table of settings, for a test.
    fn table<'a>(
        pairs: &'a [(&'a str, &'a str)],
    ) -> impl Fn(&str) -> Result<Option<String>, Stop> + 'a {
        move |name: &str| {
            Ok(pairs
                .iter()
                .find(|(n, _)| *n == name)
                .map(|(_, v)| (*v).to_owned()))
        }
    }

    /// The levels of the measuring machine of the moment, for a test.
    fn eight_and_four(_same_level_percent: u64) -> CoreLevels {
        CoreLevels {
            logical_cores: vec![8, 4],
            read_with: "synthetic",
        }
    }

    #[test]
    fn settings_are_read_or_refused() {
        let read = |lookup: Lookup| MachineSettings::read_on(lookup, &eight_and_four);
        let unset = table(&[]);
        let defaults = read(&unset);
        assert!(defaults.is_ok_and(|s| s.load_limit == LoadLimit::Derived
            && s.load_limit_percent() == 400
            && s.to_json()["load_limit_setting"] == json!("auto")
            && s.to_json()["core_levels"]["logical_cores"] == json!([8, 4])
            && !s.allow_compilers
            && s.compilers == owned(&["rustc", "cargo", "clippy-driver"])
            && s.tools == owned(&["xtask"])));
        let set = table(&[
            ("T3DD_BENCH_ALLOW_COMPILERS", "1"),
            ("T3DD_BENCH_POLL_SECONDS", "007"),
            ("T3DD_BENCH_TOOLS", " a , b "),
            ("T3DD_BENCH_THERMAL_PRESSURE_LIMIT", "2"),
            ("T3DD_BENCH_LOAD_LIMIT_PERCENT", "250"),
        ]);
        assert!(read(&set).is_ok_and(|s| s.allow_compilers
            && s.poll == 7
            && s.tools == owned(&["a", "b"])
            && s.thermal_limit == 2
            && s.load_limit_percent() == 250
            && s.to_json()["core_levels"].is_null()
            && s.to_json()["thermal_pressure_limit"] == json!(2)));
        assert!(read(&unset).is_ok_and(|s| s.thermal_limit == 0));
        let usage = |r: Result<MachineSettings, Stop>| matches!(r, Err(Stop::Usage(_)));
        for (name, value) in [
            ("T3DD_BENCH_ALLOW_COMPILERS", "yes"),
            ("T3DD_BENCH_POLL_SECONDS", "0"),
            ("T3DD_BENCH_SAME_LEVEL_PERCENT", "101"),
            ("T3DD_BENCH_CLOCK_STEP_CHANGES", "0"),
            ("T3DD_BENCH_NOISE_IQR_PERMILLE", "0"),
            ("T3DD_BENCH_NOISE_IQR_PERMILLE", "2.5"),
            ("T3DD_BENCH_LOAD_LIMIT_PERCENT", "-1"),
            ("T3DD_BENCH_LOAD_LIMIT_PERCENT", "0"),
            ("T3DD_BENCH_LOAD_LIMIT_PERCENT", "Auto"),
            ("T3DD_BENCH_COMPILERS", "rustc,,cargo"),
            ("T3DD_BENCH_TOOLS", ""),
        ] {
            assert!(usage(read(&table(&[(name, value)]))), "{name}={value}");
        }
        assert!(matches!(
            whole_setting_in(&table(&[("X", " 3")]), "X", 1, 0),
            Err(Stop::Usage(_))
        ));
        assert!(matches!(whole_setting_in(&unset, "X", 5, 5), Ok(5)));
        assert!(matches!(
            whole_setting_in(&unset, "X", 4, 5),
            Err(Stop::Usage(_))
        ));
    }

    /// A bench's own count of the changes of the clock takes the setting every bench takes for
    /// its default, and its bounds; a value out of them is refused by the bench's own name.
    #[test]
    fn a_count_of_its_own_has_the_default_and_the_bounds_of_the_shared_setting() {
        const OWN: &str = "T3DD_OWN_CLOCK_CHANGES";
        // The count read, or the status and the message of its refusal.
        let read = |pairs: &[(&str, &str)]| {
            own_clock_step_changes(OWN, &table(pairs))
                .map_err(|stop| (stop.code(), stop.message().to_owned()))
        };
        assert_eq!(read(&[]), Ok(DEFAULT_CLOCK_STEP_CHANGES));
        assert_eq!(read(&[(CLOCK_STEP_CHANGES.variable, "50")]), Ok(50));
        let least = LEAST_CLOCK_STEP_CHANGES.to_string();
        let most = MOST_CLOCK_STEP_CHANGES.to_string();
        assert_eq!(read(&[(OWN, &least)]), Ok(LEAST_CLOCK_STEP_CHANGES));
        assert_eq!(read(&[(OWN, &most)]), Ok(MOST_CLOCK_STEP_CHANGES));
        let below = (LEAST_CLOCK_STEP_CHANGES - 1).to_string();
        let past = (MOST_CLOCK_STEP_CHANGES + 1).to_string();
        for value in [&below, &past] {
            let refused = read(&[(OWN, value)]);
            assert!(
                matches!(&refused, Err((EXIT_USAGE, m)) if m.starts_with(OWN)),
                "{value}: {refused:?}"
            );
        }
        // The shared setting out of its bounds is refused by its name, though the bench's own
        // variable is set.
        let refused = read(&[(CLOCK_STEP_CHANGES.variable, &past), (OWN, &most)]);
        assert!(
            matches!(&refused, Err((EXIT_USAGE, m)) if m.starts_with(CLOCK_STEP_CHANGES.variable)),
            "{refused:?}"
        );
    }

    /// The levels of cores the rule of the load limit reads are read at the closeness of a level
    /// the setting gives, its default when unset.
    #[test]
    fn the_levels_are_read_at_the_closeness_the_setting_gives() {
        for (pairs, expected) in [
            (&[(SAME_LEVEL.variable, "20")][..], 20),
            (&[][..], DEFAULT_SAME_LEVEL_PERCENT),
        ] {
            let given = std::cell::Cell::new(None);
            let levels = |percent: u64| {
                given.set(Some(percent));
                eight_and_four(percent)
            };
            assert!(MachineSettings::read_on(&table(pairs), &levels).is_ok());
            assert_eq!(given.get(), Some(expected));
        }
    }

    /// Each setting written reads back the same: defaults and values given alike.
    #[test]
    fn the_settings_written_read_back_the_same() {
        let read = |lookup: Lookup| MachineSettings::read_on(lookup, &eight_and_four);
        // Every setting given a value other than its default: a setting the writing forgot
        // would come back as its default, and differ.
        let given = [
            (LOAD_LIMIT, "250"),
            (WAIT_LIMIT, "33"),
            (POLL, "7"),
            (COOLDOWN, "5"),
            (ALLOW_COMPILERS, "1"),
            (COMPILERS, "rustc,cc"),
            (TOOLS, " a , b "),
            (LISTED, "3"),
            (THERMAL_LIMIT, "2"),
            (SAME_LEVEL, "20"),
            (CLOCK_STEP_CHANGES, "50"),
            (NOISE_IQR, "2500"),
        ];
        let given_names: HashSet<&str> = given.iter().map(|(s, _)| s.variable).collect();
        assert_eq!(
            given_names.len(),
            SETTINGS.len(),
            "every setting given once"
        );
        for (setting, value) in &given {
            assert!(SETTINGS.contains(setting));
            assert_ne!(*value, setting.default.written(), "{}", setting.variable);
        }
        let given_pairs: Vec<(&str, &str)> = given.iter().map(|(s, v)| (s.variable, *v)).collect();
        let set = table(&given_pairs);
        for lookup in [&table(&[]) as Lookup, &set] {
            let Ok(first) = read(lookup) else {
                panic!("the settings are read");
            };
            let written = first.written();
            assert_eq!(written.len(), SETTINGS.len());
            let pairs: Vec<(&str, &str)> = written
                .iter()
                .map(|(setting, value)| (setting.variable, value.as_str()))
                .collect();
            let again = read(&table(&pairs));
            assert!(again.is_ok_and(|again| again == first), "{pairs:?}");
        }
        let defaults = read(&table(&[])).map(|s| s.written());
        assert!(defaults.is_ok_and(|written| {
            written
                .iter()
                .all(|(setting, value)| *value == setting.default.written())
        }));
    }

    /// Every setting has its variable and its key once, and each key names the variable.
    #[test]
    fn each_setting_has_one_variable_and_one_key() {
        let variables: HashSet<&str> = SETTINGS.iter().map(|s| s.variable).collect();
        let keys: HashSet<&str> = SETTINGS.iter().map(|s| s.key).collect();
        assert_eq!(
            (variables.len(), keys.len()),
            (SETTINGS.len(), SETTINGS.len())
        );
        for setting in SETTINGS {
            assert_eq!(
                setting.variable,
                format!("T3DD_BENCH_{}", setting.key.to_uppercase())
            );
        }
    }

    #[test]
    fn a_stop_has_one_status_of_the_tooling() {
        let codes = [
            Stop::Failed(String::new()).code(),
            Stop::Usage(String::new()).code(),
            Stop::Refused(String::new()).code(),
            Stop::Load(String::new()).code(),
        ];
        assert_eq!(codes, [1, 2, 3, 3]);
        // What a JSON text escapes cannot be hidden in a result: a path that holds it is
        // refused before anything runs.
        for c in ['\n', '\t', '"'] {
            assert!(unmaskable(c), "{c:?}");
        }
        // Under Windows, the masks find the separator of every path, doubled or not.
        assert!(unmaskable_on('\\', false) && !unmaskable_on('\\', true));
        for c in ['/', ' ', 'é', '<'] {
            assert!(!unmaskable(c), "{c:?}");
        }
        assert_eq!(
            refused(Reason::ResultExists, "the result exists".to_owned()).message(),
            "the result exists (result_exists)"
        );
        // A note told after the stop goes before the reason, which stays at the end.
        assert_eq!(
            refused(Reason::TreeChanged, "changes".to_owned())
                .told("kept in x")
                .message(),
            "changes; kept in x (tree_changed)"
        );
        let load = Stop::Load(format!("unread ({})", Reason::LoadUnreadable.name())).told("kept");
        assert_eq!(load.message(), "unread; kept (load_unreadable)");
        assert_eq!(load.code(), 3);
        let failed = Stop::Failed("broke (on purpose)".to_owned()).told("kept");
        assert_eq!(failed.message(), "broke (on purpose); kept");
        assert_eq!(failed.code(), 1);
        assert_eq!(
            Stop::Usage("bad".to_owned()).told("kept").message(),
            "bad; kept"
        );
        let unique: HashSet<&str> = Reason::ALL.iter().map(|reason| reason.name()).collect();
        assert_eq!(unique.len(), Reason::ALL.len());
    }

    #[test]
    fn programs_are_matched_by_name_launchers_excepted() {
        let listing = [
            process(10, 0.0, "/usr/bin/cargo"),
            process(11, 0.0, "rustc"),
            process(12, 0.0, "/opt/x/rustc-wrapper"),
            process(13, 0.0, "/a b/prep-maths-kernels"),
        ];
        let launchers = HashSet::from([10]);
        assert_eq!(
            running(&listing, &launchers, &owned(&["cargo", "rustc"])),
            owned(&["11 rustc"])
        );
        assert_eq!(
            running(&listing, &HashSet::new(), &owned(&["prep-maths-kernels"])),
            owned(&["13 prep-maths-kernels"])
        );
    }

    /// A reading of the load keeps the name of a program, never the path of its executable.
    #[test]
    fn a_program_is_named_without_its_path() {
        assert_eq!(program_name("/opt/homebrew/Cellar/x/1.2/bin/rg"), "rg");
        assert_eq!(
            program_name("/a b/prep-maths-kernels"),
            "prep-maths-kernels"
        );
        assert_eq!(program_name("kernel_task"), "kernel_task");
        assert_eq!(
            program_name("/Applications/Visual Studio Code.app/Contents/MacOS/Electron"),
            "Visual Studio Code.app"
        );
        // The package that holds the program, the innermost.
        assert_eq!(
            program_name(
                "/Applications/Visual Studio Code.app/Contents/Frameworks/\
                 Code Helper (Renderer).app/Contents/MacOS/Code Helper (Renderer)"
            ),
            "Code Helper (Renderer).app"
        );
        // A folder named `.app` alone is not a package.
        assert_eq!(program_name("/x/.app/bin/tool"), "tool");
        // In the conditions too: the busiest by their package, with their load; a program
        // running that makes a run refuse by the name it is recognised by, never its package.
        let listing = [
            process(1, 9.5, "/Applications/Safari.app/Contents/MacOS/Safari"),
            // A home put together at run time: no file of the repository writes a local path
            // (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/, §15.7).
            process(2, 4.0, &format!("/{}/someone/.cargo/bin/rustc", "Users")),
            process(
                3,
                1.0,
                "/Applications/Xcode.app/Contents/Developer/Toolchains/x/usr/bin/clang",
            ),
        ];
        assert_eq!(
            busiest(&listing, 3),
            owned(&["9.5 Safari.app", "4.0 rustc", "1.0 Xcode.app"])
        );
        assert_eq!(
            running(&listing, &HashSet::new(), &owned(&["rustc", "clang"])),
            owned(&["2 rustc", "3 clang"])
        );
    }

    #[test]
    fn a_command_runs_in_its_folder_with_its_arguments() {
        let folder = Path::new("/some/folder");
        let command = command_in(folder, "rustc", &["--print", "cfg"]);
        assert_eq!(command.get_program(), "rustc");
        assert_eq!(command.get_args().collect::<Vec<_>>(), ["--print", "cfg"]);
        assert_eq!(command.get_current_dir(), Some(folder));
    }

    #[test]
    fn the_tree_of_a_process_is_it_and_all_it_started() {
        let with_parent = |pid, ppid| Lineage {
            start: ProcessStart {
                pid,
                started: String::new(),
            },
            ppid,
            raw_ppid: ppid,
            group: None,
            created: None,
        };
        // Listed in no order of parents: a grandchild before its parent.
        let listing = [
            with_parent(1, 0),
            with_parent(40, 30),
            with_parent(10, 1),
            with_parent(30, 10),
            with_parent(20, 10),
            with_parent(50, 1),
            with_parent(60, 60),
        ];
        assert_eq!(tree_below(&listing, 10), BTreeSet::from([10, 20, 30, 40]));
        assert_eq!(tree_below(&listing, 40), BTreeSet::from([40]));
        assert_eq!(tree_below(&listing, 60), BTreeSet::from([60]));
        // Ended: nothing to stop.
        assert!(tree_below(&listing, 99).is_empty());
    }

    /// A start as `ps` writes it in the C locale and in UTC: a day of one digit is padded with a
    /// space.
    const LISTED_START: &str = "Sat Dec  5 13:40:01 2026";

    #[test]
    fn a_line_of_the_load_gives_a_program_with_spaces() {
        let read = parsed("  42     1   0.5 /Applications/My Tool.app/tool --flag\n\n7 0 0.0 sh\n");
        assert!(read.is_ok(), "{:?}", read.as_ref().err());
        let fields: Vec<_> = read
            .unwrap_or_default()
            .iter()
            .map(|p| (p.pid, p.ppid, p.program.clone()))
            .collect();
        assert_eq!(
            fields,
            [
                (42, 1, "/Applications/My Tool.app/tool --flag".to_owned()),
                (7, 0, "sh".to_owned()),
            ]
        );
        let marked = parsed("\u{feff}4 0 0.0 System\n");
        assert!(marked.is_ok_and(|read| read.iter().map(|p| p.pid).eq([4])));
        assert!(parsed("42 1 x sh").is_err());
        assert!(parsed("x 1 0.5 sh").is_err());
    }

    /// A process whose parent ended, given by the system to its first process (number 1), stays in
    /// the tree by the group the root leads, with what it started, though that left the group;
    /// another process of the first one, and the members of the group the root was born in, stay
    /// out. Fault seen failing: the tree read by the parents alone, the orphan 42 lost.
    #[test]
    fn a_process_whose_parent_ended_stays_in_the_tree_of_its_group() {
        let read = ProcessList::from_listing(&format!(
            "10 5 10 {LISTED_START}\n\
             42 1 10 {LISTED_START}\n\
             43 42 43 {LISTED_START}\n\
             50 1 50 {LISTED_START}\n\
             51 5 5 {LISTED_START}\n"
        ));
        assert!(read.is_ok(), "{:?}", read.as_ref().err());
        let numbers = |root| -> Vec<u32> {
            read.as_ref()
                .map(|list| list.tree_below(root))
                .unwrap_or_default()
                .iter()
                .map(|p| p.pid)
                .collect()
        };
        assert_eq!(numbers(10), [10, 42, 43]);
        // A member that leads no group takes none of the group it is in.
        assert_eq!(numbers(51), [51]);
        assert_eq!(numbers(42), [42, 43]);
    }

    #[test]
    fn a_line_of_the_lineage_gives_its_whole_start() {
        let read = ProcessList::from_listing(&format!(
            "  42     1    42 {LISTED_START}  \n\n7 0 7 Sat Dec 12 01:02:03 2026\n"
        ));
        assert!(read.is_ok(), "{:?}", read.as_ref().err());
        let starts: Vec<_> = read
            .map(|list| list.members)
            .unwrap_or_default()
            .into_iter()
            .map(|p| (p.start.pid, p.ppid, p.start.started))
            .collect();
        assert_eq!(
            starts,
            [
                (42, 1, "Sat Dec 5 13:40:01 2026".to_owned()),
                (7, 0, "Sat Dec 12 01:02:03 2026".to_owned()),
            ]
        );
        // A line without its start, or whose number is not one, does not read.
        assert!(ProcessList::from_listing("42 1 42").is_err());
        assert!(ProcessList::from_listing("x 1 42 Sat Dec 5 13:40:01 2026").is_err());
        // Nor one without its group.
        assert!(ProcessList::from_listing("42 1 Sat Dec 5 13:40:01 2026").is_err());
    }

    #[test]
    fn a_number_listed_again_with_another_start_is_not_as_seen() {
        let first = ProcessList::from_listing(&format!(
            "10 1 10 {LISTED_START}\n\
             42 10 10 {LISTED_START}\n\
             43 10 10 {LISTED_START}\n"
        ));
        assert!(first.is_ok(), "{:?}", first.as_ref().err());
        let seen = first.map(|list| list.tree_below(10)).unwrap_or_default();
        assert_eq!(seen.iter().map(|p| p.pid).collect::<Vec<_>>(), [10, 42, 43]);
        // 42 ended and its number went to another program, started later, whose parent is not in
        // the tree; 43 ended.
        let again = ProcessList::from_listing(&format!(
            "10 1 10 {LISTED_START}\n\
             42 1 42 Sat Dec  5 13:40:02 2026\n"
        ));
        assert!(again.is_ok(), "{:?}", again.as_ref().err());
        let kept = again
            .map(|list| list.still_as_seen(&seen))
            .unwrap_or_default();
        assert_eq!(kept.iter().map(|p| p.pid).collect::<Vec<_>>(), [10]);
    }

    /// The members of the Windows listing `listing` ([`windows_list`]), none when it does not
    /// read, its reading said by the test.
    fn windows_members(listing: &str) -> Vec<Lineage> {
        let read = windows_list(listing);
        assert!(read.is_ok(), "{:?}", read.as_ref().err());
        read.map(|list| list.members).unwrap_or_default()
    }

    #[test]
    fn a_parent_created_after_its_child_is_not_its_parent_on_windows() {
        // 20 ended, and its number went to a later process: its child 30 keeps the number 20 as
        // its parent, which the system still writes. 40 is a true child of 10.
        let read = windows_members("900\r\n10 4 100\r\n20 4 300\r\n30 20 200\r\n40 10 150\r\n");
        assert_eq!(tree_below(&read, 20), BTreeSet::from([20]));
        assert_eq!(tree_below(&read, 10), BTreeSet::from([10, 40]));
        assert_eq!(
            read.iter()
                .map(|p| (p.start.started.as_str(), p.raw_ppid))
                .collect::<Vec<_>>(),
            [("100", 4), ("300", 4), ("200", 20), ("150", 10)]
        );
        assert!(windows_list("900\n10 4").is_err());
        assert!(windows_list("900\n10 4 100 extra").is_err());
        assert!(windows_list("not a time\n10 4 100").is_err());
        assert_eq!(
            windows_list("900\n10 4 100").map(|list| list.read_at),
            Ok(Some(900))
        );
    }

    #[test]
    fn a_mark_of_the_order_of_the_bytes_does_not_hide_the_time_of_the_reading_on_windows() {
        let read = windows_list("\u{feff}900\r\n10 4 100\r\n40 10 150\r\n");
        assert!(read.is_ok(), "{:?}", read.as_ref().err());
        let read = read.ok();
        assert_eq!(read.as_ref().and_then(ProcessList::read_at), Some(900));
        assert_eq!(
            tree_below(&read.map(|list| list.members).unwrap_or_default(), 10),
            BTreeSet::from([10, 40])
        );
    }

    #[test]
    fn a_time_of_creation_not_given_never_unlinks_a_parent_on_windows() {
        // 4 has no time (0): its child 10 keeps it. 20 has no time: its parent 10 keeps it, even
        // created later than the 0 it reads.
        let read = windows_members("900\n4 0 0\n10 4 100\n20 10 0\n");
        assert_eq!(tree_below(&read, 4), BTreeSet::from([4, 10, 20]));
    }

    /// Fixed (test): how many fields Linux writes on a line of `/proc/<pid>/stat`
    /// (`proc_pid_stat(5)`, up to `exit_code`, field 52).
    const STAT_FIELDS: usize = 52;

    /// The `stat` file of the process `pid`, child of `ppid`, started at the tick `start`, its
    /// program named `name`, in the group of its parent, as Linux writes it: [`STAT_FIELDS`]
    /// fields, the group the 5th, the start the 22nd.
    fn stat_text(pid: u32, name: &str, ppid: u32, start: u64) -> String {
        let mut fields = vec![pid.to_string(), format!("({name})"), "S".to_owned()];
        fields.push(ppid.to_string());
        fields.push(ppid.to_string());
        while fields.len() < START_FIELD - 1 {
            fields.push("0".to_owned());
        }
        fields.push(start.to_string());
        while fields.len() < STAT_FIELDS {
            fields.push("0".to_owned());
        }
        fields.join(" ") + "\n"
    }

    #[test]
    fn a_stat_file_is_read_from_the_last_parenthesis_of_its_name() {
        let read = stat_lineage(stat_text(42, "my ) (odd) S 9 9 prog", 7, 123_456).as_bytes());
        assert!(read.is_ok(), "{:?}", read.as_ref().err());
        let read = read.map(|p| p.map(|p| (p.start.pid, p.ppid, p.group, p.start.started)));
        assert_eq!(read, Ok(Some((42, 7, Some(7), "123456".to_owned()))));
        assert!(stat_lineage(b"42 (cut) S 7").is_err());
        assert!(stat_lineage(b"42 (cut) S 7 7").is_err());
        assert!(stat_lineage(b"no name at all").is_err());
        assert!(stat_lineage(b"42 ) S (").is_err());
    }

    /// The `stat` line of [`stat_text`], the program named by bytes that are not text.
    fn stat_bytes_not_text(pid: u32, ppid: u32, start: u64) -> Vec<u8> {
        stat_text(pid, "a\u{1}b", ppid, start)
            .into_bytes()
            .into_iter()
            .map(|byte| if byte == 1 { NOT_TEXT_BYTE } else { byte })
            .collect()
    }

    /// Fixed (test): a byte that never opens nor continues a character of UTF-8.
    const NOT_TEXT_BYTE: u8 = 0xFF;

    #[test]
    fn a_stat_line_whose_name_is_not_text_is_read() {
        let line = stat_bytes_not_text(42, 7, 99);
        assert!(std::str::from_utf8(&line).is_err());
        let read = stat_lineage(&line).map(|p| p.map(|p| (p.start.pid, p.ppid, p.start.started)));
        assert_eq!(read, Ok(Some((42, 7, "99".to_owned()))));
    }

    /// The line of [`stat_text`] of a process of the group 7, its state and its group written
    /// `state` and `group`.
    fn stat_of(pid: u32, state: &str, group: &str) -> String {
        stat_text(pid, "ends", 7, 500).replacen(" S 7 7 ", &format!(" {state} 7 {group} "), 1)
    }

    /// A process that ends while its file is read is left out, never a refusal of the whole list:
    /// said dead, or already out of its group whatever its state. Any other group that is no
    /// number stays refused, and so does a dead line cut short.
    #[test]
    fn a_process_that_ends_while_it_is_read_is_not_listed() {
        let folder = TestFolder::with(
            "proc-ended",
            &[
                ("42/stat", &stat_of(42, "S", "7")),
                ("43/stat", &stat_of(43, "X", "-1")),
                ("44/stat", &stat_of(44, "Z", "-1")),
                ("45/stat", &stat_of(45, "X", "7")),
                ("46/stat", &stat_of(46, "x", "-1")),
                ("47/stat", &stat_of(47, "Z", "7")),
            ],
        );
        let read = proc_lineage(&folder)
            .map(|members| members.iter().map(|p| p.start.pid).collect::<BTreeSet<_>>());
        assert_eq!(read, Ok(BTreeSet::from([42, 47])));
        assert!(stat_lineage(stat_of(48, "S", "-2").as_bytes()).is_err());
        assert!(stat_lineage(b"49 (cut) X 0 -1").is_err());
    }

    #[test]
    fn the_processes_of_a_proc_folder_are_read_from_their_stat_files() {
        let folder = TestFolder::with(
            "proc-lineage",
            &[
                ("1/stat", &stat_text(1, "init", 0, 1)),
                ("42/stat", &stat_text(42, "cargo", 1, 500)),
                ("43/stat", &stat_text(43, "rust c", 42, 501)),
                ("self/stat", &stat_text(43, "rust c", 42, 501)),
                ("meminfo", "not a process"),
            ],
        );
        // A folder of a process that ended before its file was read.
        let ended = fs::create_dir_all(folder.join("44"));
        assert!(ended.is_ok(), "{ended:?}");
        // A program named by bytes that are not text.
        let odd = fs::create_dir_all(folder.join("45"))
            .and_then(|()| fs::write(folder.join("45/stat"), stat_bytes_not_text(45, 43, 502)));
        assert!(odd.is_ok(), "{odd:?}");
        let read = proc_lineage(&folder);
        assert!(read.is_ok(), "{:?}", read.as_ref().err());
        let read = read.unwrap_or_default();
        assert_eq!(tree_below(&read, 42), BTreeSet::from([42, 43, 45]));
        let mut starts: Vec<_> = read.iter().map(|p| p.start.started.clone()).collect();
        starts.sort();
        assert_eq!(starts, ["1", "500", "501", "502"]);
    }

    #[test]
    fn a_list_that_does_not_hold_this_process_is_unreadable() {
        let empty = ProcessList::from_listing("").and_then(|list| list.holding(7));
        assert!(empty.is_err());
        let without = ProcessList::from_listing(&format!("10 1 10 {LISTED_START}\n"))
            .and_then(|list| list.holding(7));
        assert!(without.is_err());
        let with =
            ProcessList::from_listing(&format!("10 1 10 {LISTED_START}\n7 1 7 {LISTED_START}\n"))
                .and_then(|list| list.holding(7));
        assert!(with.is_ok());
    }

    #[test]
    fn the_children_of_given_parents_are_born_of_them() {
        let read = ProcessList::from_listing(&format!(
            "10 1 10 {LISTED_START}\n42 10 10 {LISTED_START}\n43 42 10 {LISTED_START}\n\
             50 1 50 {LISTED_START}\n"
        ));
        assert!(read.is_ok(), "{:?}", read.as_ref().err());
        let born = read
            .map(|list| list.born_of(&BTreeSet::from([10, 50])))
            .unwrap_or_default();
        assert_eq!(born.iter().map(|p| p.pid).collect::<Vec<_>>(), [42]);
    }

    #[test]
    #[cfg(unix)]
    fn two_readings_give_a_running_process_the_same_start() {
        let first = ProcessList::read();
        assert!(first.is_ok(), "{:?}", first.as_ref().err());
        let seen = first
            .map(|list| list.tree_below(std::process::id()))
            .unwrap_or_default();
        assert!(seen.iter().any(|p| p.pid == std::process::id()));
        let again = ProcessList::read();
        assert!(again.is_ok(), "{:?}", again.as_ref().err());
        let kept = again
            .map(|list| list.still_as_seen(&seen))
            .unwrap_or_default();
        assert!(kept.iter().any(|p| p.pid == std::process::id()));
    }

    /// Fixed (test): how long the program a test leaves holding an output sleeps, in seconds: far
    /// past any reading that does not wait for it, so that still running it proves the reading
    /// did not wait. Stopped by the test once it looked. Written here, not taken from the
    /// `LEFT_RUNNING_SECONDS` of the tests of `xtask`: `xtask` depends on this crate, never the
    /// other way, so this crate cannot reach it.
    #[cfg(unix)]
    const HOLDER_SLEEP_SECONDS: u64 = 120;

    /// Fixed (test): the longest the test waits for the reading: only the bound of a defect, far
    /// above a reading that does not wait for the holder and far below its sleep, so that a
    /// reading that waits for it fails at once, not when the holder ends.
    #[cfg(unix)]
    const READING_DEFECT_WAIT: Duration = Duration::from_secs(30);

    /// The output of a program is read once the program ended, even while a program it left
    /// running holds that output, as a program started by another thread holds a pipe it
    /// inherited: proved by a condition, the holder still running when the reading answers, not
    /// by a duration; a reading that waits for the holder fails at the bound of a defect.
    #[cfg(unix)]
    #[test]
    fn a_program_holding_the_output_does_not_hold_its_reading() {
        let folder = TestFolder::new("holder");
        let number = folder.join("holder");
        let (done, ended) = std::sync::mpsc::channel();
        let given = number.clone();
        let reading = thread::spawn(move || {
            let _sent = done.send(output_through_file(
                "sh",
                Command::new("sh")
                    .arg("-c")
                    .arg(format!(
                        "echo listed; sleep {HOLDER_SLEEP_SECONDS} & echo $! > \"$1\""
                    ))
                    .arg("sh")
                    .arg(&given),
            ));
        });
        let read = ended.recv_timeout(READING_DEFECT_WAIT);
        let holder = fs::read_to_string(&number).unwrap_or_default();
        let holder = holder.trim();
        let signalled = |signal: &str| {
            !holder.is_empty()
                && Command::new("kill")
                    .args([signal, "--", holder])
                    .stdout(Stdio::null())
                    .stderr(Stdio::null())
                    .status()
                    .is_ok_and(|status| status.success())
        };
        let still_running = signalled("-0");
        let _stopped = signalled("-KILL");
        // The holder stopped, a reading that waited for it ends: the thread is not left behind.
        let _joined = reading.join();
        assert!(
            !holder.is_empty(),
            "the program wrote no number of its holder"
        );
        assert_eq!(
            read.ok(),
            Some(Ok("listed".to_owned())),
            "the reading did not answer within {READING_DEFECT_WAIT:?}"
        );
        assert!(
            still_running,
            "the reading waited for the program that held the output"
        );
    }

    /// A program that fails through files is said with its status and its error stream, in the
    /// form of a reading through pipes.
    #[cfg(unix)]
    #[test]
    fn a_failure_read_through_files_says_the_error_stream() {
        let failing = output_through_file(
            "sh",
            Command::new("sh").args(["-c", "echo refused >&2; exit 3"]),
        );
        assert!(
            failing.as_ref().is_err_and(|e| e.ends_with(": refused")),
            "{failing:?}"
        );
    }

    /// A temporary folder that takes no file sends the reading back to pipes: the output and
    /// the error stream of the program are read all the same.
    #[cfg(unix)]
    #[test]
    fn a_folder_that_takes_no_file_reads_through_pipes() {
        let folder = TestFolder::new("no-file");
        let missing = folder.join("missing");
        let printed = output_through_file_in(
            &missing,
            "sh",
            Command::new("sh").args(["-c", "echo listed"]),
        );
        let failing = output_through_file_in(
            &missing,
            "sh",
            Command::new("sh").args(["-c", "echo refused >&2; exit 3"]),
        );
        assert_eq!(printed, Ok("listed".to_owned()));
        assert!(
            failing.as_ref().is_err_and(|e| e.ends_with(": refused")),
            "{failing:?}"
        );
    }

    #[test]
    fn the_busiest_come_first() {
        let listing = [
            process(1, 2.0, "b"),
            process(2, 9.5, "a"),
            process(3, 0.0, "d"),
            process(4, 4.0, "c"),
        ];
        assert_eq!(busiest(&listing, 2), owned(&["9.5 a", "4.0 c"]));
        assert_eq!(busiest(&listing, 9).len(), 4);
        assert!(busiest(&listing, 0).is_empty());
    }

    #[test]
    fn the_command_runs_again_from_the_root() {
        let launch = "cargo run --";
        let (root, home) = (Path::new("/r/repo"), Some(Path::new("/r")));
        let replay =
            |output: &str| replay_command(launch, true, Some(Path::new(output)), root, home);
        assert_eq!(
            replay("/r/repo/bench/resultats/brut/x.json"),
            "cargo run -- --trial --output bench/resultats/brut/x.json"
        );
        assert_eq!(
            replay("/r/my results/x.json"),
            "cargo run -- --trial --output \"$HOME\"/'my results/x.json'"
        );
        assert_eq!(
            replay("/elsewhere/x.json"),
            "cargo run -- --trial --output /elsewhere/x.json"
        );
        for temp in temp_names() {
            // Joined by the system: in the canonical form of Windows (`\\?\…`), `/` is not a
            // separator.
            assert_eq!(
                replay(&Path::new(temp).join("r.json").display().to_string()),
                format!("cargo run -- --trial --output \"{TEMP_IN_A_SHELL}\"/r.json"),
                "{temp}"
            );
        }
        assert_eq!(replay_command(launch, false, None, root, home), launch);
    }
}
