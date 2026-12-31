//! The settings of the tooling, `dev.*` (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md §15.4, « Réglages de
//! l'outillage au registre », and the table of §15.12): declared with the derivation of the
//! settings registry, scope `global`, resolved by `t3dd_settings` with the repository of the
//! engine as the project.
//!
//! Three sources, in their order: the declared default; the project, the file
//! `settings/project.toml` at the root of the repository, versioned and reviewed; the session,
//! the arguments of the command that reads them. A setting takes effect at the next call of the
//! command that reads it: every call resolves its settings again, none changes a call that runs.
//! The steps of `tools/check.sh` and the continuous integration read the values of the project,
//! but for the two arguments they pass: `report_dir`, to `dev.settings_coverage.check`, and
//! `trials`, to the measures of `build-time-tool`. A setting no argument of a call carries takes
//! no value of the session: its sources say so.

use std::fs;
use std::num::{NonZeroU32, NonZeroU64, NonZeroUsize};
use std::path::Path;
use std::time::Duration;

use t3dd_base::{HostKind, HostProfile, ModuleName, exact_u32_of_u64, exact_u32_of_usize};
use t3dd_collections::ContentHash;
use t3dd_command::{CommandError, codes, command_args};
use t3dd_reflect::{Reflect, Reflected, value_as};
use t3dd_settings::fact_names::CPU_LEVELS;
use t3dd_settings::file::{FileLimits, parse_settings_file};
use t3dd_settings::{
    Address, CommandLineSetting, EntryValue, FactView, FileError, FileLayer, FileOrigin, Lookup,
    PROJECT_FILE, Position, RegistrySettings, SettingList, SettingRef, SettingSetDecl,
    SettingSetValue, SettingType, SettingValue, Settings, SettingsBuilder, SettingsRegistry,
};

use crate::commands::build_time::ColorChoice;

/// The module that declares the settings of the tooling, by its domain.
const MODULE: ModuleName = ModuleName("dev");

/// Fixed (standard): the most bytes of a path a setting of the tool takes, the `PATH_MAX` of
/// Linux. POSIX itself only promises 256; macOS takes 1 024 and Windows 260, or 32 767 with its
/// long paths: a path within this limit fits Linux, and a longer one is refused by its length
/// before a system refuses it.
pub const PATH_MOST_BYTES: u32 = 4096;

/// Fixed (format): the greatest whole number a JSON number holds exactly, 2^53 - 1: the bound
/// of a literal admitted, which a JSON argument gives.
pub const JSON_EXACT_MOST: i64 = 9_007_199_254_740_991;

/// Fixed (format): the least whole number a JSON number holds exactly, the opposite of
/// [`JSON_EXACT_MOST`].
pub const JSON_EXACT_LEAST: i64 = -JSON_EXACT_MOST;

t3dd_base::error_code!(
    /// The project file of the repository, `settings/project.toml`, does not read, or one of
    /// its entries is refused: the message names its line.
    pub PROJECT_FILE_INVALID = "dev.settings.project_file_invalid"
);

/// What a setting holding the date of a folder writes in the place of the date: the folder of
/// a new date for each call.
pub const DATE_PLACE: &str = "<date>";

/// The settings of `dev.hardcoded.check`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "dev.hardcoded_settings", version = 1, default)]
#[settings(domain = "dev.hardcoded", group = none)]
pub struct HardcodedSettings {
    /// The numeric literals the check admits anywhere in the code of the engine: a count that
    /// starts, a step of an index; never a value of behaviour. Each one added is discussed and
    /// traced, through the project file.
    #[reflect(range(JSON_EXACT_LEAST..=JSON_EXACT_MOST), length(0..=16), unit = "none")]
    #[setting(default = SettingList::of(&[0_i64, 1]), machine = none,
              origin = "reasoning: the two literals that carry no choice, an empty count, one item, the first index (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md §3.15)",
              sources = "project, session", writer = author)]
    pub allowed_literals: SettingList<i64>,

    /// The paths of the code the check reads, relative to the root of the repository, `*`
    /// standing for any text within one part: by default the code of the crates of the engine,
    /// of the tooling (`xtask`, every program of `tools/`), of the examples, which the authors
    /// copy, and of the benches, their machine side `bench/shared` with them, each program of
    /// a bench and of its own folders read with no change; the tests have their own data.
    #[reflect(length(1..=256), path)]
    #[setting(default = SettingList::of(&[
                  String::from("crates/*/src"),
                  String::from("xtask/src"),
                  String::from("tools/*/src"),
                  String::from("examples/*/src"),
                  String::from("bench/*/src"),
                  String::from("bench/*/*/src"),
              ]), machine = none,
              origin = "reasoning: rule n°4 holds for the engine, the tooling, the examples, which are models, and every bench written from 2026-11-29, a program added under tools/, examples/ or bench/ read with no change; the tests have their own data (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md §9, docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md §15.4, docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/023-retouches-de-levee-tooling-nombres-en-dur.md and docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/025-nombres-en-dur-des-bancs-reponse-du-mainteneur.md)",
              sources = "project, session", writer = author)]
    pub paths: SettingList<String>,

    /// The folders or files the check leaves out of its paths, relative to the root of the
    /// repository, each named whole, never with `*`, never the root itself: by default the
    /// fourteen preparatory benches present in `bench/` on 2026-11-29, which stay as they were
    /// measured. A folder or file named that no longer exists is refused, so that the list keeps
    /// nothing dead; a test of the tool keeps it closed.
    #[reflect(length(0..=256), path)]
    #[setting(default = SettingList::of(&[
                  String::from("bench/prep-commandes-common"),
                  String::from("bench/prep-commandes-compilation"),
                  String::from("bench/prep-commandes-mcp-liste"),
                  String::from("bench/prep-commandes-recherche"),
                  String::from("bench/prep-commandes-reveil"),
                  String::from("bench/prep-commandes-socket"),
                  String::from("bench/prep-frame-attente"),
                  String::from("bench/prep-maths"),
                  String::from("bench/prep-memoire"),
                  String::from("bench/prep-pistes"),
                  String::from("bench/prep-reglages-formats"),
                  String::from("bench/prep-reglages-lecture"),
                  String::from("bench/prep-scene-formats"),
                  String::from("bench/prep-temps-rationnel"),
              ]), machine = none,
              origin = "reasoning: the decision of the maintainer, the fourteen preparatory benches present in bench/ on 2026-11-29 stay as they are, every newer bench is read (DEC-254, docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/025-nombres-en-dur-des-bancs-reponse-du-mainteneur.md)",
              sources = "project, session", writer = author)]
    pub excluded_paths: SettingList<String>,

    /// How many threads read the files: one per core the machine has when 0; 1 while a bench
    /// holds the machine. Never more threads than the cores read, nor than files.
    #[reflect(range(0..=u32::MAX), unit = "count(threads)")]
    #[setting(default = 0, machine = none,
              origin = "reasoning: 0 is the rule, one thread per core read on the machine, as for the conformity check (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/018-conformite-finale-de-lt5.md, point 1)",
              sources = "project, session", writer = author)]
    pub threads: u32,
}

/// The settings of `dev.settings_coverage.check`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "dev.settings_coverage_settings", version = 1, default)]
#[settings(domain = "dev.settings_coverage", group = none)]
pub struct SettingsCoverageSettings {
    /// The folder of the dated report of the coverage, relative to the root of the
    /// repository, outside what git sees; `<date>` stands for the date of the call.
    #[reflect(length(1..=PATH_MOST_BYTES), path)]
    #[setting(default = String::from("bench/resultats/brut/settings-coverage/<date>/"),
              machine = none,
              origin = "reasoning: ignored by git; the report of the work package copies it (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md §15.4)",
              sources = "project, session", writer = author)]
    pub report_dir: String,

    /// Whether the call writes its dated report: a check that writes none leaves nothing on
    /// the disk, its result holding what the report holds.
    #[setting(default = true, machine = none,
              origin = "reasoning: a call by hand keeps its report for the report of the work package; the steps of the checks write none (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/018-conformite-finale-de-lt5.md, point 2)",
              sources = "project, session", writer = author)]
    pub write_report: bool,

    /// The longest wait, in milliseconds, for a game the check launched to answer the tool
    /// `t3dd`: past it, the point of the games fails, the game stopped and its folders removed.
    /// Never 0, which would give a game up before it starts.
    #[reflect(range(GAME_WAIT_LEAST..=u32::MAX), unit = "ms")]
    #[setting(default = 60_000, machine = none,
              origin = "reasoning: a game built for development announces itself within a second on the machine of measure; a minute outlasts a machine loaded by the other steps of the checks, and is only reached by a game that will never answer",
              sources = "project, session", writer = author)]
    pub game_wait_ms: u32,

    /// The pause, in milliseconds, between two calls of the tool to a game the check launched
    /// that does not answer yet: how late its first answer is read. Never 0, which would call
    /// without a pause.
    #[reflect(range(GAME_LOOK_LEAST..=u32::MAX), unit = "ms")]
    #[setting(default = 100, machine = none,
              origin = "reasoning: a call of the tool to a game not announced yet costs a start of the tool, a fraction of a second; a tenth of a second between two calls keeps the machine for the start of the game",
              sources = "project, session", writer = author)]
    pub game_look_ms: u32,
}

/// Setting bound (dev.settings_coverage.game_wait_ms): the shortest wait for a game launched by
/// the check, a millisecond: a wait of nothing would give the game up before it starts.
pub const GAME_WAIT_LEAST: u32 = 1;

/// Setting bound (dev.settings_coverage.game_look_ms): the shortest pause between two calls to a
/// game that does not answer yet, a millisecond: a pause of nothing would call without a pause.
pub const GAME_LOOK_LEAST: u32 = 1;

impl SettingsCoverageSettings {
    /// The longest wait for a game launched by the check to answer the tool.
    pub fn game_wait(&self) -> Duration {
        Duration::from_millis(u64::from(self.game_wait_ms))
    }

    /// The pause between two calls to a game that does not answer yet.
    pub fn game_look(&self) -> Duration {
        Duration::from_millis(u64::from(self.game_look_ms))
    }
}

/// The settings of `dev.shipped_build.check`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "dev.shipped_build_settings", version = 1, default)]
#[settings(domain = "dev.shipped_build", group = none)]
pub struct ShippedBuildSettings {
    /// The build directory of the analysis of the shipped programs, relative to the target
    /// directory of the workspace and under it: apart from the build of the step `release`,
    /// which it never touches. Folder names only, never `..`, never absolute: a file a build
    /// script made there is told by the target directory.
    #[reflect(length(1..=PATH_MOST_BYTES), path)]
    #[setting(default = String::from("shipped-check"), machine = none,
              origin = "reasoning: a folder of its own under the target directory, which `cargo clean` empties and the build of the step `release` never shares (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/045-preuve-que-test-support-n-entre-jamais-dans-le-livre.md, points 5 and 12)",
              sources = "project", writer = author)]
    pub target_dir: String,
}

/// The settings of `dev.test_shaders.generate` (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md, `048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle.md`, point 2).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "dev.test_shaders_settings", version = 1, default)]
#[settings(domain = "dev.test_shaders", group = none)]
pub struct TestShadersSettings {
    /// The sources of the test shaders, relative to the root of the repository: each a folder,
    /// whose `.slang` files are read, or one `.slang` file. A path where nothing lies yet gives
    /// no source.
    #[reflect(length(1..=16), path)]
    #[setting(default = SettingList::of(&[String::from("crates/t3dd_metal_bridge/tests/shaders"),
                                          String::from("crates/t3dd_gpu_kernels/tests/shaders"),
                                          String::from("crates/t3dd_screen_pass/tests/shaders"),
                                          String::from("crates/t3dd_renderer/tests/shaders")]),
              machine = none,
              origin = "reasoning: the one writing of the test shaders, those of the boundary of Metal, which its realization reads too (docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md; docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle.md, point 2); and the shared kernels, whose sealed tests run them on the card (spec 333-carte-graphique-noyaux-somme-prefixe-et-tri), and the passes of the scene, for theirs (docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene)",
              sources = "project, session", writer = author)]
    pub sources: SettingList<String>,

    /// The folder of the sealed package, relative to the target directory Cargo gives and under
    /// it: folder names only, never `..`, never absolute. `cargo clean` removes it with the
    /// builds.
    #[reflect(length(1..=PATH_MOST_BYTES), path)]
    #[setting(default = String::from("t3dd-test-shaders"), machine = none,
              origin = "reasoning: a folder of its own under the target directory, which follows CARGO_TARGET_DIR, --target-dir and build.target-dir and goes with cargo clean (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle.md, point 2)",
              sources = "project, session", writer = author)]
    pub target_dir: String,

    /// The compiler of the shaders, `slangc`, by its path; empty: the variable `T3DD_SLANGC`;
    /// either read from the root of the repository when it is relative; neither: the first
    /// `slangc` of the `PATH`. A path named that is not a file fails the seal.
    #[reflect(length(0..=PATH_MOST_BYTES), path)]
    #[setting(default = String::new(), machine = none,
              origin = "reasoning: each machine installs slangc where it likes; the variable, then the PATH, find it without a value (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle.md, point 2)",
              sources = "project, session", writer = author)]
    pub slangc: String,
}

/// The settings of `dev.crate_graph.check`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "dev.crate_graph_settings", version = 1, default)]
#[settings(domain = "dev.crate_graph", group = none)]
pub struct CrateGraphSettings {
    /// The games of the workspace whose resolved graph is checked, relative to its root. A
    /// merge never takes a value typed for one call: the project alone gives one.
    #[reflect(length(0..=64), path)]
    #[setting(default = SettingList::of(&[String::from(crate::settings_coverage::DEFAULT_GAME)]),
              machine = none,
              origin = "reasoning: the one game of the workspace in P1 (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md §15.12)",
              sources = "project", writer = author)]
    pub game_workspaces: SettingList<String>,
}

impl BuildTimeSettings {
    /// The timed builds of a measure, as the measure counts them.
    pub fn timed_builds(&self) -> crate::error::Result<NonZeroUsize> {
        usize::try_from(self.trials)
            .ok()
            .and_then(NonZeroUsize::new)
            .ok_or_else(|| out_of_bounds(Self::TRIALS))
    }

    /// The lines of its log the error of a failed build shows, as a count.
    pub fn shown_log_lines(&self) -> usize {
        count_of(self.failed_log_lines)
    }

    /// How many times the stop of a timed build tries each reading of the processes, never none.
    pub fn stop_tries(&self) -> crate::error::Result<NonZeroU32> {
        NonZeroU32::new(self.stop_reads).ok_or_else(|| out_of_bounds(Self::STOP_READS))
    }

    /// How many rounds the stop of a timed build makes at most on Windows, never none.
    pub fn stop_round_count(&self) -> crate::error::Result<NonZeroU32> {
        NonZeroU32::new(self.stop_rounds).ok_or_else(|| out_of_bounds(Self::STOP_ROUNDS))
    }

    /// The pause between two looks at a timed build answered for as frozen, never none; read
    /// under Unix, where the tool waits so.
    #[cfg(any(unix, test))]
    pub fn frozen_poll(&self) -> crate::error::Result<Duration> {
        NonZeroU32::new(self.frozen_poll_ms)
            .map(|ms| Duration::from_millis(u64::from(ms.get())))
            .ok_or_else(|| out_of_bounds(Self::FROZEN_POLL_MS))
    }

    /// The pause between two tries of a reading of the processes by the stop of a timed build.
    pub fn stop_read_pause(&self) -> Duration {
        Duration::from_millis(u64::from(self.stop_read_pause_ms))
    }

    /// The pieces in which the end of a log is read, never empty.
    pub fn log_chunk(&self) -> crate::error::Result<NonZeroU64> {
        NonZeroU64::new(u64::from(self.log_read_chunk_bytes))
            .ok_or_else(|| out_of_bounds(Self::LOG_READ_CHUNK_BYTES))
    }

    /// The options of the measure `measure` these settings give: its timed builds, their color
    /// and their longest time, the reading of a log and the stop of a build, each from its
    /// setting; nothing a call asks (the default profile, no crate named, no dependent allowed,
    /// the default build directory, deleted at the end, no seed, no more argument of Cargo).
    pub fn measure_options(
        &self,
        measure: crate::build_time::Measure,
    ) -> crate::error::Result<crate::build_time::Options> {
        Ok(crate::build_time::Options {
            measure,
            trials: self.timed_builds()?,
            profile: crate::build_time::DEFAULT_PROFILE.to_owned(),
            modified_crate: None,
            allow_dependents: false,
            build_directory: None,
            keep_build_directory: false,
            cargo_color: self.cargo_color.color(),
            trial_timeout: NonZeroU64::new(u64::from(self.trial_timeout_seconds)),
            seed: crate::build_time::Seed::None,
            cargo_arguments: Vec::new(),
            failed_log_lines: self.shown_log_lines(),
            log_read_chunk_bytes: self.log_chunk()?,
            stop_reads: self.stop_tries()?,
            stop_read_pause: self.stop_read_pause(),
            stop_rounds: self.stop_round_count()?,
            #[cfg(unix)]
            frozen_poll: self.frozen_poll()?,
        })
    }
}

/// The error of a value the bounds of its setting `setting` refuse, which reached the code all
/// the same: a defect of the tool, its declaration and its reader no longer agreeing.
fn out_of_bounds(setting: SettingRef) -> crate::error::Error {
    crate::error::Error::Failed {
        message: format!(
            "the value of the setting {} lies outside what its bounds admit: a defect of the \
             tool",
            setting.decl().map_or("of the tooling", |decl| decl.name)
        ),
    }
}

/// The settings of `dev.build_time.measure` and `dev.build_time.run_series`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "dev.build_time_settings", version = 1, default)]
#[settings(domain = "dev.build_time", group = none)]
pub struct BuildTimeSettings {
    /// The color of the timed builds: `never`, what a build without a terminal sees.
    #[setting(default = ColorChoice::Never, machine = none,
              origin = "reasoning: a measured build writes for no terminal (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md §15.5)",
              sources = "project, session", writer = author)]
    pub cargo_color: ColorChoice,

    /// The folder of the files of a series, relative to the root of the repository, outside
    /// what git sees; `<date>` stands for the date of the series.
    #[reflect(length(1..=PATH_MOST_BYTES), path)]
    #[setting(default = String::from("bench/resultats/brut/temps-de-build/<date>/"),
              machine = none,
              origin = "reasoning: ignored by git, so that no measure copies them (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md §15.5)",
              sources = "project, session", writer = author)]
    pub results_dir: String,

    /// The longest time of a timed build, 0 for none.
    #[reflect(range(0..=u32::MAX), unit = "s")]
    #[setting(default = 0, machine = none,
              origin = "reasoning: a measure is never cut short unless asked (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md §15.5)",
              sources = "project, session", writer = author)]
    pub trial_timeout_seconds: u32,

    /// The timed builds of a measure, at least 1.
    #[reflect(range(1..=u32::MAX), unit = "count(trials)")]
    #[setting(default = 5, machine = none,
              origin = "reasoning: five trials give a median and its spread for the price of five builds (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md §3.4)",
              sources = "project, session", writer = author)]
    pub trials: u32,

    /// The lines of its log that the error of a failed build shows; the whole log stays on
    /// disk, and the error names it.
    #[reflect(range(0..=u32::MAX), unit = "count(lines)")]
    #[setting(default = 20, machine = none,
              origin = "reasoning: the end of a failed build, where the compiler says why, within one screen",
              sources = "project", writer = author)]
    pub failed_log_lines: u32,

    /// The size of the pieces in which the end of a log is read, from its end, until it holds
    /// enough lines: a cost, never a result.
    #[reflect(range(1..=u32::MAX), unit = "bytes")]
    #[setting(default = 8_192, machine = none,
              origin = "reasoning: a few pages of memory read once for the lines a failed build shows",
              sources = "project", writer = author)]
    pub log_read_chunk_bytes: u32,

    /// How many times the stop of a timed build past its longest time
    /// (`dev.build_time.trial_timeout_seconds`) tries each reading of the list of the processes
    /// before it gives that reading up, a pause of `dev.build_time.stop_read_pause_ms` between two
    /// tries: a reading that fails is tried again; when every try fails, the processes the freeze
    /// reached are ended as they are, their numbers held. On Windows, it also bounds the launches
    /// of `taskkill` that could not be made, with the same pause. Never 0, which would read
    /// nothing. Read by the tool alone, never by a bench nor a series.
    #[reflect(range(STOP_READS_LEAST..=u32::MAX), unit = "count(readings)")]
    #[setting(default = 3, machine = none,
              origin = "reasoning: a reading of the processes fails when the system refuses for a moment to start a program or to make a file (EAGAIN, a table of processes or of files full); bash tries a fork refused so again, after a pause; three tries, two pauses, outlast such a moment without holding a stop long",
              sources = "project", writer = author)]
    pub stop_reads: u32,

    /// The pause, in milliseconds, between two tries of a reading of the processes by the stop of
    /// a timed build (`dev.build_time.stop_reads`): the time for a refusal of the system to pass.
    /// 0: tried again at once. Read by the tool alone, never by a bench nor a series.
    #[reflect(range(0..=u32::MAX), unit = "ms")]
    #[setting(default = 1_000, machine = none,
              origin = "reasoning: bash pauses a second before it tries again a fork the system refused for a moment (EAGAIN), the time for programs to end and give back their places; a stop that already passed its limit waits that once more at most twice",
              sources = "project", writer = author)]
    pub stop_read_pause_ms: u32,

    /// How many rounds the stop of a timed build makes at most on Windows, which cannot freeze a
    /// process: each round reads the processes and ends what descends from the build that was
    /// not ended yet, until a reading shows nothing new. Never 0, which would end nothing. Read
    /// by the tool alone, never by a bench nor a series.
    #[reflect(range(STOP_ROUNDS_LEAST..=u32::MAX), unit = "count(rounds)")]
    #[setting(default = 5, machine = none,
              origin = "reasoning: a build starts at most four generations of processes below Cargo (a build script or the compiler, the driver of the linker, the linker); a round ends at least the generation started since the reading before, so four rounds end the deepest tree, and a fifth sees nothing new",
              sources = "project", writer = author)]
    pub stop_rounds: u32,

    /// The pause, in milliseconds, between two looks at a timed build the system answers for as
    /// frozen rather than ended, while the tool waits for its end without taking it back (macOS
    /// answers so for a build the stop of a build past its limit froze): how late the end of that
    /// build is seen. Never 0, which would look without a pause. Read by the tool alone, never by
    /// a bench nor a series.
    #[reflect(range(FROZEN_POLL_LEAST..=u32::MAX), unit = "ms")]
    #[setting(default = 50, machine = none,
              origin = "reasoning: the wait of CPython for a child with a time limit (subprocess, Popen._wait) looks at it with a pause that doubles from half a millisecond up to 50 ms; 50 ms is a look that costs nothing, and a delay nobody sees beside a stop that already passed its limit",
              sources = "project", writer = author)]
    pub frozen_poll_ms: u32,
}

/// The rule of the load the other programs may take while a bench or a series runs: one core
/// for each logical core of every level but the fastest, read in the fact `cpu.levels`; one
/// core on a machine of one level, or whose levels are not read (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/005-workspace-lot-outillage-p1.md
/// §15.12, §15.19). The rule of `bench_runner`, written once there.
fn bench_load_limit_rule(view: &FactView<'_>) -> SettingValue {
    let cores: Vec<u64> = view
        .levels(t3dd_settings::fact_names::CPU_LEVELS)
        .iter()
        .map(|level| u64::from(level.max))
        .collect();
    SettingValue::Unsigned(bench_runner::load_limit_rule(&cores))
}

/// The whole number the machine side of the benches writes as the default of `setting`, in 32
/// bits, read at compile time by `bench_runner::whole_default`: a default that is no whole
/// number stops the compilation, never a 0 in silence.
const fn machine_number(setting: &bench_runner::SettingName) -> u32 {
    exact_u32_of_u64(bench_runner::whole_default(*setting))
}

/// The text the machine side of the benches writes as the default of `setting`, read at compile
/// time by `bench_runner::text_default`: a default that is no text stops the compilation.
const fn machine_text(setting: &bench_runner::SettingName) -> &'static str {
    bench_runner::text_default(*setting)
}

/// The default of `dev.bench.wait_limit_seconds`, that of the machine side.
const WAIT_LIMIT_DEFAULT: u32 = machine_number(&bench_runner::WAIT_LIMIT);

/// The default of `dev.bench.poll_seconds`, that of the machine side.
const POLL_DEFAULT: u32 = machine_number(&bench_runner::POLL);

/// The default of `dev.bench.cooldown_seconds`, that of the machine side.
const COOLDOWN_DEFAULT: u32 = machine_number(&bench_runner::COOLDOWN);

/// The default of `dev.bench.listed_processes`, that of the machine side.
const LISTED_DEFAULT: u32 = machine_number(&bench_runner::LISTED);

/// The default of `dev.bench.thermal_pressure_limit`, that of the machine side.
const THERMAL_LIMIT_DEFAULT: u32 = machine_number(&bench_runner::THERMAL_LIMIT);

/// The default of `dev.bench.same_level_percent`, that of the machine side.
const SAME_LEVEL_DEFAULT: u32 = machine_number(&bench_runner::SAME_LEVEL);

/// The default of `dev.bench.clock_step_changes`, that of the machine side.
const CLOCK_STEP_CHANGES_DEFAULT: u32 = machine_number(&bench_runner::CLOCK_STEP_CHANGES);

/// The default of `dev.bench.noise_iqr_permille`, that of the machine side.
const NOISE_IQR_DEFAULT: u32 = machine_number(&bench_runner::NOISE_IQR);

// The bounds of the machine side of the benches and the counts of the conformity check below are
// narrowed to the 32 bits of their settings exactly, checked at compile time.

/// The least of `dev.bench.load_limit_percent` given as a number, that of the machine side.
const LOAD_LIMIT_LEAST: u32 = exact_u32_of_u64(bench_runner::LEAST_LOAD_LIMIT_PERCENT);

/// The least of `dev.bench.poll_seconds`, that of the machine side.
const POLL_LEAST: u32 = exact_u32_of_u64(bench_runner::LEAST_POLL_SECONDS);

/// The most of `dev.bench.thermal_pressure_limit`, that of the machine side.
const THERMAL_LIMIT_MOST: u32 = exact_u32_of_u64(bench_runner::MOST_THERMAL_PRESSURE_LIMIT);

/// The most of `dev.bench.same_level_percent`, that of the machine side.
const SAME_LEVEL_MOST: u32 = exact_u32_of_u64(bench_runner::MOST_SAME_LEVEL_PERCENT);

/// The least of `dev.bench.clock_step_changes`, that of the machine side.
const CLOCK_STEP_CHANGES_LEAST: u32 = exact_u32_of_u64(bench_runner::LEAST_CLOCK_STEP_CHANGES);

/// The least of `dev.bench.noise_iqr_permille`, that of the machine side.
const NOISE_IQR_LEAST: u32 = exact_u32_of_u64(bench_runner::LEAST_NOISE_IQR_PERMILLE);

/// The most of `dev.bench.noise_iqr_permille`, that of the machine side.
const NOISE_IQR_MOST: u32 = exact_u32_of_u64(bench_runner::MOST_NOISE_IQR_PERMILLE);

/// The most of `dev.bench.clock_step_changes`, that of the machine side.
const CLOCK_STEP_CHANGES_MOST: u32 = exact_u32_of_u64(bench_runner::MOST_CLOCK_STEP_CHANGES);

/// The least of `dev.bench.listed_processes`, that of the machine side.
const LISTED_LEAST: u32 = exact_u32_of_u64(bench_runner::LEAST_LISTED_PROCESSES);

/// The default of `dev.conformity.threads`, that of the conformity check.
const CONFORMITY_THREADS_DEFAULT: u32 = exact_u32_of_usize(conformity_check::DEFAULT_THREADS);

/// The default of `dev.conformity.files_per_batch`, that of the conformity check.
const FILES_PER_BATCH_DEFAULT: u32 =
    exact_u32_of_usize(conformity_check::DEFAULT_FILES_PER_BATCH.get());

/// The least of `dev.conformity.files_per_batch`, that of the conformity check.
const FILES_PER_BATCH_LEAST: u32 = exact_u32_of_usize(conformity_check::LEAST_FILES_PER_BATCH);

/// The default of `dev.conformity.header_stem_chars`, that of the conformity check.
const HEADER_STEM_CHARS_DEFAULT: u32 =
    exact_u32_of_usize(conformity_check::DEFAULT_HEADER_STEM_CHARS);

/// The value of the setting `setting` of the machine side as its variable holds it, from the
/// settings `bench` resolved in `resolved`: the load limit as the rule `auto` when the rule
/// gives it. A setting the tool does not hold is an error said, never another one's value.
pub fn machine_value(
    resolved: &Resolved,
    bench: &BenchSettings,
    setting: &bench_runner::SettingName,
) -> crate::error::Result<String> {
    let list = |names: &SettingList<String>| texts(names).join(bench_runner::LIST_SEPARATOR);
    let value = if *setting == bench_runner::LOAD_LIMIT {
        if resolved.is_rule(BenchSettings::LOAD_LIMIT_PERCENT) {
            bench_runner::DERIVED.to_owned()
        } else {
            bench.load_limit_percent.to_string()
        }
    } else if *setting == bench_runner::WAIT_LIMIT {
        bench.wait_limit_seconds.to_string()
    } else if *setting == bench_runner::POLL {
        bench.poll_seconds.to_string()
    } else if *setting == bench_runner::COOLDOWN {
        bench.cooldown_seconds.to_string()
    } else if *setting == bench_runner::ALLOW_COMPILERS {
        if bench.allow_compilers {
            bench_runner::ALLOWED
        } else {
            bench_runner::NOT_ALLOWED
        }
        .to_owned()
    } else if *setting == bench_runner::COMPILERS {
        list(&bench.compilers)
    } else if *setting == bench_runner::TOOLS {
        list(&bench.tools)
    } else if *setting == bench_runner::LISTED {
        bench.listed_processes.to_string()
    } else if *setting == bench_runner::THERMAL_LIMIT {
        bench.thermal_pressure_limit.to_string()
    } else if *setting == bench_runner::SAME_LEVEL {
        bench.same_level_percent.to_string()
    } else if *setting == bench_runner::CLOCK_STEP_CHANGES {
        bench.clock_step_changes.to_string()
    } else if *setting == bench_runner::NOISE_IQR {
        bench.noise_iqr_permille.to_string()
    } else {
        return Err(crate::error::Error::Failed {
            message: format!(
                "the machine side of the benches reads `{}`, which no setting dev.bench.* of the \
                 tool holds",
                setting.variable
            ),
        });
    };
    Ok(value)
}

/// The settings `settings` of the machine side as their variables would hold them, by the
/// variable of each, from the settings resolved in `resolved` ([`machine_value`]).
pub fn machine_values<'s>(
    resolved: &Resolved,
    settings: impl IntoIterator<Item = &'s bench_runner::SettingName>,
) -> crate::error::Result<Vec<(&'static str, String)>> {
    let bench: BenchSettings = resolved.set();
    settings
        .into_iter()
        .map(|setting| {
            machine_value(resolved, &bench, setting).map(|value| (setting.variable, value))
        })
        .collect()
}

/// Refuses (2) a variable of the machine side among `settings` set in the environment
/// (`is_set` says whether one is): the command `command` gives the settings of the machine from
/// its arguments and the project file, and the variable would be taken for one, or have no
/// effect, said by no one. The message names the argument that replaces each.
pub fn refuse_machine_variables<'s>(
    settings: impl IntoIterator<Item = &'s bench_runner::SettingName>,
    command: &str,
    is_set: &dyn Fn(&str) -> bool,
) -> crate::error::Result<()> {
    let set: Vec<String> = settings
        .into_iter()
        .filter(|setting| is_set(setting.variable))
        .map(|setting| format!("{} (give the argument {})", setting.variable, setting.key))
        .collect();
    if set.is_empty() {
        return Ok(());
    }
    Err(crate::error::Error::Usage(format!(
        "{command} reads the settings of the machine from its arguments and the project file, \
         not from the environment; unset {}",
        set.join(", ")
    )))
}

/// Whether the variable `name` is set in the environment of the process: what a command and its
/// dry run refuse alike ([`refuse_machine_variables`]).
pub fn set_in_environment(name: &str) -> bool {
    std::env::var_os(name).is_some()
}

/// The names the machine side of the benches writes as the default of `setting`.
fn machine_names(setting: &bench_runner::SettingName) -> SettingList<String> {
    SettingList::of(&listed_names(machine_text(setting)))
}

/// The names of the list `text`, as the machine side writes one: an empty text, or an empty
/// place between two separators, gives no name.
fn listed_names(text: &str) -> Vec<String> {
    text.split(bench_runner::LIST_SEPARATOR)
        .map(str::trim)
        .filter(|name| !name.is_empty())
        .map(str::to_owned)
        .collect()
}

/// The settings of the machine side of the benches and of a series: the defaults of
/// `bench_runner`, written once there (`bench_runner::SETTINGS`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "dev.bench_settings", version = 1, default)]
#[settings(domain = "dev.bench", group = none)]
pub struct BenchSettings {
    /// The load the other programs may take, in percent of one core: by default the rule on
    /// the levels of cores read on the machine, 100 % for each logical core of every level but
    /// the fastest; `auto` asks for the rule.
    #[reflect(range(LOAD_LIMIT_LEAST..=u32::MAX), unit = "percent")]
    #[setting(default = derived(bench_load_limit_rule, reads = [CPU_LEVELS]),
              origin = "fact: cpu.levels",
              sources = "project, session", writer = author)]
    pub load_limit_percent: u32,

    /// The longest wait for a quiet machine.
    #[reflect(range(0..=u32::MAX), unit = "s")]
    #[setting(default = WAIT_LIMIT_DEFAULT, machine = none,
              origin = "reasoning: a night of measures is not held up by one program that never stops (bench/shared/README.md)",
              sources = "project, session", writer = author)]
    pub wait_limit_seconds: u32,

    /// The pause between two looks at the load while waiting.
    #[reflect(range(POLL_LEAST..=u32::MAX), unit = "s")]
    #[setting(default = POLL_DEFAULT, machine = none,
              origin = "reasoning: a look at the load every ten seconds sees a quiet machine soon enough for a wait of minutes, and the looks take nothing from it (bench/shared/README.md)",
              sources = "project, session", writer = author)]
    pub poll_seconds: u32,

    /// The pause for the chip to cool after the builds of a bench, before the wait. A bench
    /// run by `dev.bench.run` is given it by its variable of the machine side,
    /// `T3DD_BENCH_COOLDOWN_SECONDS`; a bench run by hand reads only that variable. Never read
    /// by a series, which builds nothing before its wait.
    #[reflect(range(0..=u32::MAX), unit = "s")]
    #[setting(default = COOLDOWN_DEFAULT, machine = none,
              origin = "reasoning: the pause of the benches of bench-runner (bench/shared/README.md, « Réglages »)",
              sources = "project, session", writer = author)]
    pub cooldown_seconds: u32,

    /// Whether a compiler running is allowed beside a measure; the result says so (DEC-103).
    #[setting(default = t3dd_base::same_text(machine_text(&bench_runner::ALLOW_COMPILERS).as_bytes(),
                                                bench_runner::ALLOWED.as_bytes()),
              machine = none,
              origin = "reasoning: a compiler that runs beside a measure takes its cores (DEC-103)",
              sources = "project, session", writer = author)]
    pub allow_compilers: bool,

    /// The programs that compile when one builds: the compiler, Cargo that drives it, and the
    /// driver of clippy, which compiles too.
    #[reflect(length(1..=32))]
    #[setting(default = machine_names(&bench_runner::COMPILERS), machine = none,
              origin = "reasoning: the three programs that compile when one builds (bench/shared/README.md)",
              sources = "project, session", writer = author)]
    pub compilers: SettingList<String>,

    /// The programs that are another bench: by default the build-time tool run by hand, which
    /// takes no lock of the benches.
    #[reflect(length(0..=32))]
    #[setting(default = machine_names(&bench_runner::TOOLS), machine = none,
              origin = "reasoning: the build-time tool run by hand takes no lock of the benches (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md §15.12)",
              sources = "project, session", writer = author)]
    pub tools: SettingList<String>,

    /// The busiest programs written in the conditions of a result.
    #[reflect(range(LISTED_LEAST..=u32::MAX), unit = "count(programs)")]
    #[setting(default = LISTED_DEFAULT, machine = none,
              origin = "reasoning: enough to name what kept the machine busy (bench/shared/README.md)",
              sources = "project, session", writer = author)]
    pub listed_processes: u32,

    /// The highest thermal pressure of a machine at rest, before and after a run: 0, nominal,
    /// by default. On macOS, the level the system publishes, 0 to 4; on Linux and Android, 1
    /// when a thermal zone with a cooling device bound to one of its passive trip points
    /// reaches the lowest of them, 0 otherwise; on Windows and every other system, the
    /// pressure is not read and holds no run back.
    #[reflect(range(0..=THERMAL_LIMIT_MOST), unit = "none")]
    #[setting(default = THERMAL_LIMIT_DEFAULT, machine = none,
              origin = "standard: the levels of the thermal pressure the systems give, com.apple.system.thermalpressurelevel on macOS, the passive trip points of the thermal zones on Linux and Android (bench/shared/src/thermal.rs)",
              sources = "project, session", writer = author)]
    pub thermal_pressure_limit: u32,

    /// How close, in percent, a value read for a core (its capacity, its highest frequency)
    /// must be to the greatest of a level to be of that level, where the system gives a value
    /// for each core rather than its level (Linux, Android): the levels the rule of the load
    /// limit reads.
    #[reflect(range(0..=SAME_LEVEL_MOST), unit = "percent")]
    #[setting(default = SAME_LEVEL_DEFAULT, machine = none,
              origin = "reasoning: the favoured cores of a chip boost a few percent higher than their level, the levels of a hybrid chip differ by a fifth and over (bench/shared/src/load_limit.rs)",
              sources = "project, session", writer = author)]
    pub same_level_percent: u32,

    /// The changes of the clock a bench reads for the step of its clock, in every process of a
    /// run: read by the measured programs of `prep-memoire`, `prep-pistes` and
    /// `prep-temps-rationnel`, by the probe of the benches of the commands, and as the default of
    /// their own count by `prep-frame-attente` and `prep-reglages-lecture`. A bench
    /// run by `dev.bench.run` is given it by its variable of the machine side, `T3DD_BENCH_CLOCK_STEP_CHANGES`; a bench run by hand reads
    /// only that variable. Never read by a series, which reads no step.
    #[reflect(range(CLOCK_STEP_CHANGES_LEAST..=CLOCK_STEP_CHANGES_MOST), unit = "count(changes)")]
    #[setting(default = CLOCK_STEP_CHANGES_DEFAULT, machine = none,
              origin = "reasoning: enough changes to see both readings of a step that is not a whole number of nanoseconds many times over, read once, out of what is measured (bench/shared/src/clock.rs)",
              sources = "project, session", writer = author)]
    pub clock_step_changes: u32,

    /// The factor of the noise rule of every verdict a bench gives, in thousandths of the
    /// larger interquartile range of the two values: a gap is read only past it. Read once by
    /// each process of a bench, and written in the rule of each result. A bench run by
    /// `dev.bench.run` is given it by its variable of the machine side,
    /// `T3DD_BENCH_NOISE_IQR_PERMILLE`; a bench run by hand reads only that variable. Never read
    /// by a series, which gives no verdict of the rule.
    #[reflect(range(NOISE_IQR_LEAST..=NOISE_IQR_MOST), unit = "count(thousandths)")]
    #[setting(default = NOISE_IQR_DEFAULT, machine = none,
              origin = "reasoning: the common rule of the reports, two interquartile ranges, so that every report reads verdicts of one rule (DEC-103)",
              sources = "project, session", writer = author)]
    pub noise_iqr_permille: u32,

    /// How long `dev.bench.run` still reads the error stream of a bench once everything the
    /// bench wrote before its end was read, whatever this grace: what a program the bench left
    /// running writes then, until it lets the stream go; such a program never holds the run
    /// longer. 0: the run answers as soon as what the bench wrote is read. Read by the tool
    /// alone, never by a bench nor a series.
    #[reflect(range(0..=u32::MAX), unit = "ms")]
    #[setting(default = 1_000, machine = none,
              origin = "reasoning: what a bench writes before its end is always read, up to the mark the tool writes once it saw it ended; what comes later is a program it left running, which a second is enough to hear out and which the run does not wait for longer",
              sources = "project", writer = author)]
    pub read_after_end_ms: u32,

    /// How often `dev.bench.run` looks whether the bench ended while its error stream says
    /// nothing: how late the end of a bench whose stream a program it left running still holds
    /// is seen, before the grace of `dev.bench.read_after_end_ms`. Never 0, which would look
    /// without a pause. Read by the tool alone, never by a bench nor a series.
    #[reflect(range(END_LOOK_LEAST..=u32::MAX), unit = "ms")]
    #[setting(default = 100, machine = none,
              origin = "reasoning: a look is one call to the system, nothing beside a bench that runs for minutes, and a tenth of a second is soon enough for a person waiting for the answer",
              sources = "project", writer = author)]
    pub end_look_ms: u32,

    /// The longest `dev.bench.run` waits, once the bench was seen ended, for the mark it then
    /// writes on the error stream of the bench, behind everything the bench wrote: only the
    /// bound of a defect, a system that did not keep the mark whole among the writes of a
    /// program the bench left running. Past it, the run goes on to the grace of
    /// `dev.bench.read_after_end_ms` and warns that the last lines of the bench may be missing.
    /// Never 0, which would give up the mark before the thread that reads the stream can read
    /// it. Read by the tool alone, never by a bench nor a series.
    #[reflect(range(END_MARK_WAIT_LEAST..=u32::MAX), unit = "ms")]
    #[setting(default = 60_000, machine = none,
              origin = "reasoning: the mark comes as soon as the thread that reads the stream reads what is before it, a fraction of a second even on a loaded machine; a minute is only reached by a mark a system cut, and a run that waits a minute for it is still short beside a bench",
              sources = "project", writer = author)]
    pub end_mark_wait_ms: u32,
}

/// Setting bound (dev.bench.end_look_ms): the least step between two looks at a bench, a
/// millisecond: a step of nothing would look without a pause.
pub const END_LOOK_LEAST: u32 = 1;

/// Setting bound (dev.bench.end_mark_wait_ms): the least wait for the mark of the end of a
/// bench, a millisecond: a wait of nothing would give the mark up before it is read.
pub const END_MARK_WAIT_LEAST: u32 = 1;

/// Setting bound (dev.build_time.frozen_poll_ms): the shortest pause between two looks at a
/// frozen build, a millisecond: a pause of nothing would look without a pause.
pub const FROZEN_POLL_LEAST: u32 = 1;

/// Setting bound (dev.build_time.stop_rounds): the fewest rounds of the stop of a timed build on
/// Windows, one: no round would end nothing, the build included.
pub const STOP_ROUNDS_LEAST: u32 = 1;

/// Setting bound (dev.build_time.stop_reads): the fewest tries of a reading of the processes by the
/// stop of a timed build, one: no try would read nothing.
pub const STOP_READS_LEAST: u32 = 1;

impl HardcodedSettings {
    /// How many threads read the files, one per core of the machine when 0: the setting, as a
    /// count of threads, a value past `usize` taken as the most.
    pub fn thread_count(&self) -> usize {
        count_of(self.threads)
    }
}

/// The count a setting of `u32` gives, a value past `usize` taken as the most: the one
/// conversion of a count of the settings of the tooling.
pub(crate) fn count_of(value: u32) -> usize {
    usize::try_from(value).unwrap_or(usize::MAX)
}

/// The settings of `dev.conformity.check`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "dev.conformity_settings", version = 1, default)]
#[settings(domain = "dev.conformity", group = none)]
pub struct ConformitySettings {
    /// How many threads read the files: one per core the machine has when 0; 1 while a bench
    /// holds the machine. Never more threads than the cores read, nor than batches of files.
    #[reflect(range(0..=u32::MAX), unit = "count(threads)")]
    #[setting(default = CONFORMITY_THREADS_DEFAULT, machine = none,
              origin = "reasoning: 0 is the rule, one thread per core read on the machine (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/014-ce-que-le-code-de-lt4-conformite-en-rust-precise.md, point 11)",
              sources = "project, session", writer = author)]
    pub threads: u32,

    /// How many files a thread takes from the list at a time: it changes how the work is
    /// shared, never what the check finds.
    #[reflect(range(FILES_PER_BATCH_LEAST..=u32::MAX), unit = "count(files)")]
    #[setting(default = FILES_PER_BATCH_DEFAULT, machine = none,
              origin = "reasoning: few enough that the threads end together, whatever the sizes of the files, enough that taking them costs nothing (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md §15.7)",
              sources = "project, session", writer = author)]
    pub files_per_batch: u32,

    /// How many letters, digits or `_` a name needs before `.h` for the documentation to read
    /// it as the name of a C header. It changes what the check finds, so no project file gives
    /// it: the step `conformity` of `tools/check.sh`, which reads no file of settings, and the
    /// command give one verdict at its default; another value is given by the argument of the
    /// command, for a check by hand, and is seen in the command typed.
    #[reflect(range(0..=u32::MAX), unit = "count(characters)")]
    #[setting(default = HEADER_STEM_CHARS_DEFAULT, machine = none,
              origin = "reasoning: a shorter name (`x.h`) is more often a variable or an abbreviation of a text than a header (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md §15.7)",
              sources = "session", writer = author)]
    pub header_stem_chars: u32,
}

impl ConformitySettings {
    /// The settings of the conformity check these values give.
    pub fn check_settings(&self) -> crate::error::Result<conformity_check::Settings> {
        Ok(conformity_check::Settings {
            threads: count_of(self.threads),
            // The range of the setting refuses 0 when it is resolved; the type of the check
            // holds the same bound, and a value of none that came by another way is said here.
            files_per_batch: std::num::NonZeroUsize::new(count_of(self.files_per_batch))
                .ok_or_else(|| out_of_bounds(Self::FILES_PER_BATCH))?,
            header_stem_chars: count_of(self.header_stem_chars),
        })
    }
}

/// The settings of `dev.check.run`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "dev.check_settings", version = 1, default)]
#[settings(domain = "dev.check", group = none)]
pub struct CheckSettings {
    /// The bash that runs `tools/check.sh`: `auto`, the first `bash` of the `PATH`, found by
    /// the tool and run by its whole path; a name without a folder, looked for the same way; or
    /// the path of a program. Never the launcher of the Linux subsystem of Windows.
    #[reflect(length(1..=PATH_MOST_BYTES))]
    #[setting(default = String::from(crate::commands::check::SHELL_AUTO), machine = none,
              origin = "reasoning: the bash the system gives, as the continuous integration runs it (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/013-ce-que-le-code-de-lt3-commandes-dev-precise.md, points 10 and 11)",
              sources = "project, session", writer = author)]
    pub shell: String,

    /// The last lines of each step that `dev.check.run` keeps in its entry.
    #[reflect(range(0..=u32::MAX), unit = "count(lines)")]
    #[setting(default = 20, machine = none,
              origin = "reasoning: the end of a step, where it says why it failed, within one screen (docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/013-ce-que-le-code-de-lt3-commandes-dev-precise.md, point 3)",
              sources = "project, session", writer = author)]
    pub tail_lines: u32,
}

/// The settings of `dev.changed_crates.list`, which `tools/check.sh --lot` reads.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "dev.changed_crates_settings", version = 1, default)]
#[settings(domain = "dev.changed_crates", group = none)]
pub struct ChangedCratesSettings {
    /// The branch a change is read from when the call names no base: the change is what differs
    /// between the last commit this branch and `HEAD` share and the working tree.
    #[reflect(length(1..=PATH_MOST_BYTES))]
    #[setting(default = String::from("develop"), machine = none,
              origin = "reasoning: a lot branches from develop and merges into it (DEC-062): what it changed is what differs from the commit it left",
              sources = "project, session", writer = author)]
    pub base_branch: String,

    /// The paths common to every crate, relative to the root of the repository, each a file or a
    /// folder named whole: a change to one of them needs the full check before develop, which the
    /// check of a lot says. A path absent today stays, so that the file a lot adds is common at
    /// once.
    #[reflect(length(1..=256), path)]
    #[setting(default = SettingList::of(&[
                  String::from("Cargo.toml"),
                  String::from("Cargo.lock"),
                  String::from("deny.toml"),
                  String::from(".cargo"),
                  String::from(".config"),
                  String::from(".gitattributes"),
                  String::from(".github"),
                  String::from(".gitignore"),
                  String::from("tools"),
                  String::from("xtask"),
                  String::from("rust-toolchain"),
                  String::from("rust-toolchain.toml"),
                  String::from("rustfmt.toml"),
                  String::from(".rustfmt.toml"),
                  String::from("clippy.toml"),
                  String::from(".clippy.toml"),
              ]), machine = none,
              origin = "reasoning: the decision of the maintainer of 2026-12-21 (AGENTS.md, « Contrôle à trois niveaux »): the root manifest, the lock, deny.toml, .cargo/, tools/, xtask/, the toolchain; with them what every crate reads the same way, the configuration of the test runner (.config/) and of the formatter and of the lints, the workflow of the CI (.github/), which names the steps and the versions of their tools and which the tests of the tooling read, and the rules of git on the files (.gitignore, .gitattributes), which the tests of the conformity read",
              sources = "project, session", writer = author)]
    pub common_paths: SettingList<String>,

    /// The files outside a crate that the tests of a crate read at run time, each entry
    /// `<path> <member>`: a change under the path, or matching it when it holds a `*` (`*` within
    /// a part, `**` for any number of parts), touches that member too, and no crate that depends on
    /// it. A file the tests of a crate read through another crate, which embeds it, is listed too.
    /// What a crate compiles or embeds from elsewhere by a literal path is read in its code, never
    /// listed here. A member that no longer exists is refused, so that the list keeps nothing
    /// dead.
    #[reflect(length(0..=256))]
    #[setting(default = SettingList::of(&[
                  String::from("docs/help/en/settings/settings.md t3dd_settings"),
                  String::from("**/settings/**/*.toml t3dd_settings"),
                  String::from("**/settings/**/*.json t3dd_settings"),
                  String::from("crates/t3dd_engine/src t3dd_frame"),
                  String::from("examples/p1-simulation/src t3dd_frame"),
                  String::from("tools/crates.tsv conformity-check"),
                  String::from("docs/regles/16-decoupage-en-crates.md conformity-check"),
                  String::from("tools xtask"),
                  String::from("docs/help/en/tools/workspace-tools.md xtask"),
                  String::from("crates/t3dd_command/data xtask"),
                  String::from("crates/t3dd_command/data/synonyms_of_the_editor.tsv t3dd_editor"),
              ]), machine = none,
              origin = "reasoning: read in the code on 2026-12-21: the tests of t3dd_settings read their page of the manual and every file of settings of the repository (git ls-files of **/settings/**/*.toml and *.json); those of t3dd_frame look for the readers of its settings in the facade and in the example of P1; those of conformity-check compare the map of the crates with tools/crates.tsv; those of xtask read the script of the checks and the tables of tools/. Read on 2026-12-27: those of xtask compare their page of the manual with the declarations. Read on 2026-12-25: those of xtask search each synonym of t3dd_command/data in the catalogue of the tool, those of t3dd_editor each synonym that catalogue lacks, through t3dd_command, which embeds them. Left to the full check, by the rule of the maintainer (AGENTS.md, « Contrôle à trois niveaux »): the tests that read the whole repository (the rest of xtask, the longest pattern of t3dd_reflect_macros), which any change would run, and those that read the sources of a crate they depend on (t3dd_editor, t3dd_engine), which the check of a lot compiles only",
              sources = "project, session", writer = author)]
    pub read_by: SettingList<String>,

    /// The paths of the documents, relative to the root of the repository, each a file or a folder
    /// named whole: a change whose every file lies under them, none embedded nor read by a crate,
    /// compiles nothing, and the check of a lot runs the conformity alone.
    #[reflect(length(0..=256), path)]
    #[setting(default = SettingList::of(&[
                  String::from("docs"),
                  String::from(".claude/agents"),
                  String::from(".claude/commands"),
                  String::from("AGENTS.md"),
                  String::from("CLAUDE.md"),
                  String::from("README.md"),
              ]), machine = none,
              origin = "reasoning: no crate holds a file of docs/, nor the rules of the agents, nor the page of the repository; the few pages a crate embeds or its tests read touch that crate all the same (read_by, and what the code borrows)",
              sources = "project, session", writer = author)]
    pub document_paths: SettingList<String>,
}

/// Every set of the settings of the tooling.
pub static SETS: &[&SettingSetDecl] = &[
    HardcodedSettings::DECL,
    SettingsCoverageSettings::DECL,
    ShippedBuildSettings::DECL,
    TestShadersSettings::DECL,
    CrateGraphSettings::DECL,
    BuildTimeSettings::DECL,
    BenchSettings::DECL,
    ConformitySettings::DECL,
    CheckSettings::DECL,
    ChangedCratesSettings::DECL,
];

/// The values a command gives its settings: the session, in the order given.
#[derive(Debug, Default)]
pub struct Session {
    values: Vec<CommandLineSetting>,
}

impl Session {
    /// No value given.
    pub fn new() -> Self {
        Self::default()
    }

    /// Gives `value` to `setting`, when the call gives one.
    pub fn give<T: SettingType>(&mut self, setting: SettingRef, value: Option<T>) {
        if let Some(value) = value {
            self.entry(setting, EntryValue::Value(value.into_value()));
        }
    }

    /// Asks the rule of the derived default of `setting`, at the place of the session.
    pub fn rule(&mut self, setting: SettingRef) {
        self.entry(setting, EntryValue::Auto);
    }

    fn entry(&mut self, setting: SettingRef, value: EntryValue) {
        if let Some(decl) = setting.decl() {
            self.values.push(CommandLineSetting {
                target: Box::from(decl.name),
                value,
                argument: t3dd_base::saturated_u32(self.values.len()),
            });
        }
    }
}

/// The arguments of the wait for a quiet machine, the settings `dev.bench.*` of the machine side
/// a bench run and a series both read, each named by the key of its setting
/// (`bench_runner::SETTINGS`); `None` where the call gives none. Flattened into the arguments of
/// `dev.bench.run` and of `dev.build_time.run_series`: the one writing of these arguments and of
/// their reading.
#[command_args]
#[reflect(name = "dev.bench_wait_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MachineWaitArgs {
    /// The load the other programs may take, in percent of one core, or `auto`, the rule on
    /// the levels of cores read on the machine (`dev.bench.load_limit_percent`: 100 % for each
    /// logical core of every level but the fastest, 100 % on a machine of one level).
    pub load_limit_percent: Option<String>,
    /// The longest wait for a quiet machine (`dev.bench.wait_limit_seconds`).
    #[reflect(unit = "s")]
    pub wait_limit_seconds: Option<u32>,
    /// The pause between two looks at the load (`dev.bench.poll_seconds`).
    #[reflect(unit = "s")]
    pub poll_seconds: Option<u32>,
}

impl MachineWaitArgs {
    /// Gives `session` the values of these arguments; refused (2) a load limit that is neither
    /// `auto` nor a whole number.
    pub fn give(&self, session: &mut Session) -> crate::error::Result<()> {
        match self.load_limit_percent.as_deref() {
            None => {}
            Some(bench_runner::DERIVED) => session.rule(BenchSettings::LOAD_LIMIT_PERCENT),
            Some(text) => session.give(
                BenchSettings::LOAD_LIMIT_PERCENT,
                Some(text.parse::<u32>().map_err(|_| {
                    crate::error::Error::Usage(format!(
                        "`{}` is `{}` or a whole number of percent that holds in 32 bits: `{text}` \
                         is not (the setting {} then holds a number to its bounds)",
                        bench_runner::LOAD_LIMIT.key,
                        bench_runner::DERIVED,
                        BenchSettings::LOAD_LIMIT_PERCENT
                            .decl()
                            .map_or(bench_runner::LOAD_LIMIT.key, |decl| decl.name)
                    ))
                })?),
            ),
        }
        session.give(BenchSettings::WAIT_LIMIT_SECONDS, self.wait_limit_seconds);
        session.give(BenchSettings::POLL_SECONDS, self.poll_seconds);
        Ok(())
    }
}

/// The arguments of what the machine side watches beside a measure, the settings `dev.bench.*`
/// a bench run and a series both read, each named by the key of its setting; `None` where the
/// call gives none. Flattened into the arguments of `dev.bench.run` and of
/// `dev.build_time.run_series`.
#[command_args]
#[reflect(name = "dev.bench_watch_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MachineWatchArgs {
    /// Whether a compiler may run beside the measure (`dev.bench.allow_compilers`).
    pub allow_compilers: Option<bool>,
    /// The programs that compile (`dev.bench.compilers`).
    pub compilers: Option<Vec<String>>,
    /// The programs that are another bench (`dev.bench.tools`).
    pub tools: Option<Vec<String>>,
    /// The busiest programs written in the conditions (`dev.bench.listed_processes`).
    pub listed_processes: Option<u32>,
    /// The highest thermal pressure of a machine at rest (`dev.bench.thermal_pressure_limit`).
    pub thermal_pressure_limit: Option<u32>,
    /// How close, in percent, a value read for a core must be to the greatest of a level to be
    /// of it (`dev.bench.same_level_percent`).
    #[reflect(unit = "percent")]
    pub same_level_percent: Option<u32>,
}

impl MachineWatchArgs {
    /// Gives `session` the values of these arguments.
    pub fn give(&self, session: &mut Session) {
        session.give(BenchSettings::ALLOW_COMPILERS, self.allow_compilers);
        session.give(
            BenchSettings::COMPILERS,
            self.compilers.as_deref().map(SettingList::of),
        );
        session.give(
            BenchSettings::TOOLS,
            self.tools.as_deref().map(SettingList::of),
        );
        session.give(BenchSettings::LISTED_PROCESSES, self.listed_processes);
        session.give(
            BenchSettings::THERMAL_PRESSURE_LIMIT,
            self.thermal_pressure_limit,
        );
        session.give(BenchSettings::SAME_LEVEL_PERCENT, self.same_level_percent);
    }
}

/// The arguments of every setting of the machine side, `dev.bench.*`, that a bench run reads,
/// each named by the key of its setting; `None` where the call gives none: the wait and the watch
/// a series reads too, and the three only a bench reads, each in its place among them.
#[command_args]
#[reflect(name = "dev.bench_machine_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct MachineArgs {
    /// The wait for a quiet machine.
    #[reflect(flatten)]
    pub wait: MachineWaitArgs,
    /// The pause for the chip to cool after the builds of the bench
    /// (`dev.bench.cooldown_seconds`).
    #[reflect(unit = "s")]
    pub cooldown_seconds: Option<u32>,
    /// What the machine side watches beside the measure.
    #[reflect(flatten)]
    pub watch: MachineWatchArgs,
    /// The changes of the clock the bench reads for its step (`dev.bench.clock_step_changes`).
    #[reflect(unit = "count(changes)")]
    pub clock_step_changes: Option<u32>,
    /// The factor of the noise rule, in thousandths of the larger interquartile range
    /// (`dev.bench.noise_iqr_permille`).
    #[reflect(unit = "count(thousandths)")]
    pub noise_iqr_permille: Option<u32>,
}

impl MachineArgs {
    /// Gives `session` the values of these arguments, in their order; refused (2) a load limit
    /// that is neither `auto` nor a whole number.
    pub fn give(&self, session: &mut Session) -> crate::error::Result<()> {
        self.wait.give(session)?;
        session.give(BenchSettings::COOLDOWN_SECONDS, self.cooldown_seconds);
        self.watch.give(session);
        session.give(BenchSettings::CLOCK_STEP_CHANGES, self.clock_step_changes);
        session.give(BenchSettings::NOISE_IQR_PERMILLE, self.noise_iqr_permille);
        Ok(())
    }
}

/// The settings of the tooling, resolved for one call.
pub struct Resolved {
    registry: SettingsRegistry,
}

impl Resolved {
    /// The running values of the set `S`.
    pub fn set<S: SettingSetValue + Reflected + Clone + Default>(&self) -> S {
        self.registry
            .current(declaration_of::<S>(), None)
            .and_then(|set| value_as::<S>(set).cloned())
            .unwrap_or_default()
    }

    /// Whether the value of `setting` is the rule of its derived default: no source gives it a
    /// value, or the one that gives it writes `auto`.
    pub fn is_rule(&self, setting: SettingRef) -> bool {
        matches!(
            self.position(setting),
            Some(Position::Default { derived: true } | Position::Direct { auto: true, .. })
        )
    }

    /// Whether the value of `setting` is its declared default: no source gives it one.
    pub fn is_default(&self, setting: SettingRef) -> bool {
        matches!(
            self.position(setting),
            Some(Position::Default { .. }) | None
        )
    }

    /// The position that gives the value of `setting`; `None` for a setting the registry does
    /// not hold.
    fn position(&self, setting: SettingRef) -> Option<Position> {
        let name = setting.decl()?.name;
        match self.registry.decl_index().lookup(name) {
            Lookup::Found { key, .. } => self.registry.position(key, Address::Common),
            _ => None,
        }
    }

    /// The registry: what the commands `dev.setting.*` answer from, by the functions of the host.
    pub fn registry(&self) -> &SettingsRegistry {
        &self.registry
    }

    /// The registry, lent to judge values for a file of the author (`author_values_to_set`),
    /// which gives it back as it was.
    pub fn registry_mut(&mut self) -> &mut SettingsRegistry {
        &mut self.registry
    }
}

/// The declaration of the set `S`, by its reflection.
fn declaration_of<S: SettingSetValue + Reflected + Default>() -> &'static SettingSetDecl {
    S::default().decl()
}

/// The settings of the tooling for the repository at `root` and the values `session` gives:
/// the defaults, then the project file of the repository when it exists, then the session. A
/// value of the session the setting refuses answers `invalid_arguments`; a project file that
/// does not read, or an entry of it refused, [`PROJECT_FILE_INVALID`].
pub fn resolve(root: &Path, session: &Session) -> Result<Resolved, CommandError> {
    let (resolved, refused) = resolve_with(root, session, false)?;
    if let Some((path, _, error)) = refused.errors.first() {
        return Err(project_error(format!(
            "{path}, line {}: {} ({})",
            error.at.line, error.message, error.code
        )));
    }
    Ok(resolved)
}

/// What the project file holds that the settings refuse, when it is read back whole
/// ([`read_back`]): each fault with its file and its layer, those of its reading first.
#[derive(Default)]
pub struct Refused {
    /// How many of `errors`, at their start, are faults of the reading of the file.
    pub read: usize,
    /// The faults: those of the reading, then the entries the registry refused.
    pub errors: Vec<(Box<str>, FileLayer, FileError)>,
}

/// The settings of the tooling for the repository at `root`, without a session, read back after
/// a write: an entry refused does not refuse the file, it is said in [`Refused`], as the host
/// says the entries of a file it reads back. A file that cannot be read at all, or that is not
/// text, still answers [`PROJECT_FILE_INVALID`].
pub fn read_back(root: &Path) -> Result<(Resolved, Refused), CommandError> {
    resolve_with(root, &Session::new(), true)
}

/// The settings of the tooling for `root` and `session`, and what the project file holds that
/// they refuse; a fault of the reading of the file refuses it unless `admitted`.
fn resolve_with(
    root: &Path,
    session: &Session,
    admitted: bool,
) -> Result<(Resolved, Refused), CommandError> {
    let mut builder = tooling_builder()
        .map_err(|error| internal(&format!("the settings of the tooling: {error}")))?;
    if let Some(parsed) = project_file(root, &builder, admitted)? {
        builder.add_source_file(parsed);
    }
    builder.add_command_line(&session.values);
    let (registry, report) = builder.freeze().map_err(|error| {
        let named = match &error {
            t3dd_settings::SettingsError::CommandLine { argument, .. } => session
                .values
                .get(count_of(*argument))
                .map(|value| format!("`{}`: ", value.target)),
            _ => None,
        };
        CommandError::built(
            codes::INVALID_ARGUMENTS,
            &crate::commands::BUILT,
            format!("{}{error}", named.unwrap_or_default()),
            Vec::new(),
        )
    })?;
    // The faults of the reading of the project file, the only file, counted by the freeze as a
    // swap of the host counts them: its errors come first.
    let read = report
        .read_errors
        .iter()
        .find(|(path, _)| &**path == PROJECT_FILE)
        .map_or(0, |(_, read)| *read);
    Ok((
        Resolved { registry },
        Refused {
            read,
            errors: report.file_errors,
        },
    ))
}

/// The settings of the tooling at their declared defaults, without the project file nor a
/// session: what the schema of the settings is made from, which no value given changes, so that
/// a file that does not read never stops the writing of the schema that helps to correct it.
pub fn declared() -> Result<Resolved, CommandError> {
    let (registry, _) = tooling_builder()
        .and_then(SettingsBuilder::freeze)
        .map_err(|error| internal(&format!("the settings of the tooling: {error}")))?;
    Ok(Resolved { registry })
}

/// The builder of the settings of the tooling: every set declared, nothing else given yet.
fn tooling_builder() -> Result<SettingsBuilder, t3dd_settings::SettingsError> {
    let mut builder = SettingsBuilder::new(&[], HostKind::Tool, HostProfile::Development);
    for set in SETS {
        builder.add_set(MODULE, set)?;
    }
    Ok(builder)
}

/// The project file of the repository at `root`, read for `builder`; `None` when there is none.
/// A fault of its reading refuses it, unless `admitted`: it is then kept with the file.
fn project_file(
    root: &Path,
    builder: &SettingsBuilder,
    admitted: bool,
) -> Result<Option<t3dd_settings::ParsedSettingsFile>, CommandError> {
    let path = root.join(PROJECT_FILE);
    let text = match fs::read(&path) {
        Ok(bytes) => bytes,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(None),
        Err(error) => return Err(project_error(format!("{PROJECT_FILE}: {error}"))),
    };
    let limits = FileLimits::default();
    if text.len() > limits.max_bytes {
        return Err(project_error(format!(
            "{PROJECT_FILE}: {} bytes, past the size of a file of settings, {} bytes",
            text.len(),
            limits.max_bytes
        )));
    }
    let content = ContentHash::of(&text);
    let text = String::from_utf8(text)
        .map_err(|_| project_error(format!("{PROJECT_FILE} is not UTF-8 text")))?;
    let origin = FileOrigin {
        layer: FileLayer::Project,
        path: Box::from(PROJECT_FILE),
        content,
    };
    let parsed = parse_settings_file(
        &text,
        origin,
        builder.decl_index(),
        &RegistrySettings::default(),
    );
    if let Some(error) = parsed.errors.first().filter(|_| !admitted) {
        return Err(project_error(format!(
            "{PROJECT_FILE}, line {}: {} ({})",
            error.at.line, error.message, error.code
        )));
    }
    Ok(Some(parsed))
}

/// The error of a project file that does not read.
pub fn project_error(text: String) -> CommandError {
    CommandError::built(
        PROJECT_FILE_INVALID,
        &crate::commands::BUILT,
        text,
        Vec::new(),
    )
}

/// A defect of the tool.
fn internal(text: &str) -> CommandError {
    CommandError::built(
        codes::INTERNAL,
        &crate::commands::BUILT,
        text.to_owned(),
        Vec::new(),
    )
}

/// The folder a setting of a dated folder names, `<date>` replaced by `stamp`.
pub fn dated(folder: &str, stamp: &str) -> String {
    folder.replace(DATE_PLACE, stamp)
}

/// The list of texts `list` as strings.
pub fn texts(list: &SettingList<String>) -> Vec<String> {
    list.iter().collect()
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use t3dd_settings::commands::declaration_lacks;
    use t3dd_settings::{SettingKey, synthetic_machines};

    use super::{
        BenchSettings, CheckSettings, CrateGraphSettings, HardcodedSettings, PROJECT_FILE, SETS,
        Session, resolve,
    };
    use crate::error::Error;
    use crate::test_support::TemporaryDirectory;

    /// The root of a repository with no project file.
    fn bare() -> TemporaryDirectory {
        TemporaryDirectory::create("settings")
    }

    /// A count of a measure the bounds of its setting refuse, reached all the same, is a defect
    /// said, never a measure of no build or a log read in pieces of nothing.
    #[test]
    fn a_count_of_a_measure_out_of_its_bounds_is_a_defect_said() {
        let settings = super::BuildTimeSettings {
            trials: 0,
            log_read_chunk_bytes: 0,
            stop_reads: 0,
            stop_rounds: 0,
            frozen_poll_ms: 0,
            ..super::BuildTimeSettings::default()
        };
        for refused in [
            settings.timed_builds().err().map(|error| error.to_string()),
            settings.log_chunk().err().map(|error| error.to_string()),
            settings.stop_tries().err().map(|error| error.to_string()),
            settings
                .stop_round_count()
                .err()
                .map(|error| error.to_string()),
            settings.frozen_poll().err().map(|error| error.to_string()),
        ] {
            assert!(
                refused
                    .as_ref()
                    .is_some_and(|text| text.contains("a defect of the tool")),
                "{refused:?}"
            );
        }
        let defaults = super::BuildTimeSettings::default();
        assert!(
            defaults.timed_builds().is_ok()
                && defaults.log_chunk().is_ok()
                && defaults.stop_tries().is_ok()
                && defaults.stop_round_count().is_ok()
                && defaults.frozen_poll().is_ok()
        );
    }

    /// An empty list of the machine side gives no name, never one empty name.
    #[test]
    fn the_names_of_the_machine_side_leave_the_empty_ones_out() {
        assert!(super::listed_names("").is_empty());
        let separated = ["rustc", "", " cargo "].join(bench_runner::LIST_SEPARATOR);
        assert_eq!(super::listed_names(&separated), ["rustc", "cargo"]);
    }

    #[test]
    fn the_defaults_are_the_declared_ones() -> crate::error::Result<()> {
        let root = bare();
        let resolved = resolve(root.path(), &Session::new()).map_err(failed)?;
        let hardcoded: HardcodedSettings = resolved.set();
        assert_eq!(
            hardcoded.allowed_literals.iter().collect::<Vec<_>>(),
            [0, 1]
        );
        assert_eq!(
            super::texts(&hardcoded.paths),
            [
                "crates/*/src",
                "xtask/src",
                "tools/*/src",
                "examples/*/src",
                "bench/*/src",
                "bench/*/*/src"
            ]
        );
        let check: CheckSettings = resolved.set();
        assert_eq!(check.shell, crate::commands::check::SHELL_AUTO);
        // The machine side takes the defaults of `bench_runner`, written once there: each of
        // its settings, a setting added later with them; one the tool does not hold is refused.
        let bench: BenchSettings = resolved.set();
        for setting in bench_runner::SETTINGS {
            assert_eq!(
                super::machine_value(&resolved, &bench, setting)?,
                setting.default.written(),
                "{}",
                setting.variable
            );
        }
        let unknown = bench_runner::SettingName {
            variable: "T3DD_BENCH_UNKNOWN",
            key: "unknown",
            default: bench_runner::MachineDefault::Whole(1),
        };
        assert!(super::machine_value(&resolved, &bench, &unknown).is_err());
        assert!(resolved.is_rule(BenchSettings::LOAD_LIMIT_PERCENT));
        assert!(resolved.is_default(CheckSettings::SHELL));
        // The defaults of the settings of the tooling, read from their declarations
        // (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md,
        // `194-reglages-decision-019-2-reglages-amendement-19-suite-2.md` point 2).
        assert_eq!(check.tail_lines, 20);
        let build_time: super::BuildTimeSettings = resolved.set();
        assert_eq!(
            (
                build_time.trials,
                build_time.failed_log_lines,
                build_time.log_read_chunk_bytes,
                build_time.trial_timeout_seconds,
                build_time.stop_reads,
                build_time.stop_read_pause_ms,
                build_time.stop_rounds,
                build_time.frozen_poll_ms
            ),
            (5, 20, 8_192, 0, 3, 1_000, 5, 50)
        );
        let graph: CrateGraphSettings = resolved.set();
        assert_eq!(
            super::texts(&graph.game_workspaces),
            [crate::settings_coverage::DEFAULT_GAME]
        );
        // The settings of the conformity check: the defaults of the check, written once there.
        let conformity: super::ConformitySettings = resolved.set();
        assert_eq!(
            conformity.check_settings()?,
            conformity_check::Settings::default()
        );
        Ok(())
    }

    #[test]
    fn the_project_then_the_session_give_their_values() -> crate::error::Result<()> {
        let root = bare();
        root.write(
            PROJECT_FILE,
            "format = \"t3dd.settings.v1\"\n\n[values]\n\"dev.hardcoded.allowed_literals\" = [0, 1, 2]\n\"dev.check.shell\" = \"bash\"\n\"dev.bench.load_limit_percent\" = 300\n",
        );
        let resolved = resolve(root.path(), &Session::new()).map_err(failed)?;
        let hardcoded: HardcodedSettings = resolved.set();
        assert_eq!(
            hardcoded.allowed_literals.iter().collect::<Vec<_>>(),
            [0, 1, 2]
        );
        assert!(!resolved.is_default(CheckSettings::SHELL));
        assert!(!resolved.is_rule(BenchSettings::LOAD_LIMIT_PERCENT));
        // The session goes over the project; `auto` asks for the rule there.
        let mut session = Session::new();
        session.give(CheckSettings::SHELL, Some(String::from("/bin/bash")));
        session.rule(BenchSettings::LOAD_LIMIT_PERCENT);
        let resolved = resolve(root.path(), &session).map_err(failed)?;
        let check: CheckSettings = resolved.set();
        assert_eq!(check.shell, "/bin/bash");
        assert!(resolved.is_rule(BenchSettings::LOAD_LIMIT_PERCENT));
        Ok(())
    }

    #[test]
    fn a_refused_value_is_said() -> crate::error::Result<()> {
        let root = bare();
        // Out of its bounds, from the session: invalid arguments, the setting named.
        let mut session = Session::new();
        session.give(BenchSettings::THERMAL_PRESSURE_LIMIT, Some(9_u32));
        let refused = resolve(root.path(), &session).err();
        assert!(
            refused
                .as_ref()
                .is_some_and(|error| { error.code() == t3dd_command::codes::INVALID_ARGUMENTS })
        );
        // A setting that takes no session value, from the session: refused too.
        let mut session = Session::new();
        session.give(
            CrateGraphSettings::GAME_WORKSPACES,
            Some(t3dd_settings::SettingList::of(&[String::from("x")])),
        );
        assert!(resolve(root.path(), &session).is_err());
        // A project file with an unknown setting, with a setting that takes no project value
        // (the gate and the command would give two verdicts), or that does not read.
        for text in [
            "format = \"t3dd.settings.v1\"\n\n[values]\n\"dev.absent.setting\" = 1\n",
            "format = \"t3dd.settings.v1\"\n\n[values]\n\"dev.conformity.header_stem_chars\" = 4\n",
            "this is not toml",
        ] {
            root.write(PROJECT_FILE, text);
            let refused = resolve(root.path(), &Session::new()).err();
            assert!(
                refused
                    .as_ref()
                    .is_some_and(|error| error.code() == super::PROJECT_FILE_INVALID),
                "{text}"
            );
        }
        Ok(())
    }

    /// The heading of the table of the settings `dev.*` in the manual of the tooling, where a
    /// person reads their defaults, bounds and sources.
    const TABLE_HEADING: &str = "| Setting | What it says | Default | Bounds | Sources |";

    /// The bounds of a setting as the table of the manual writes them, from its schema.
    fn bounds_text(schema: &bench_runner::serde_json::Value) -> String {
        let pair = |least: &str, most: &str| {
            schema
                .get(least)
                .zip(schema.get(most))
                .map(|(least, most)| format!("`{least}` to `{most}`"))
        };
        let numbers = pair("minimum", "maximum");
        let text = pair("minLength", "maxLength").map(|length| format!("{length} characters"));
        let list =
            pair("minItems", "maxItems").map(|length| match schema.get("items").map(bounds_text) {
                Some(each) if each != "—" => format!("{length} items, each {each}"),
                _ => format!("{length} items"),
            });
        numbers.or(text).or(list).unwrap_or_else(|| "—".to_owned())
    }

    /// The table of the settings of the tooling in the manual says the defaults, the bounds and
    /// the sources the declarations give: the manual cannot lie about them.
    #[test]
    fn the_table_of_the_manual_says_what_the_declarations_give() -> crate::error::Result<()> {
        use bench_runner::serde_json::{self, Value};
        let root = bare();
        let resolved = resolve(root.path(), &Session::new()).map_err(failed)?;
        let catalog = t3dd_settings::commands::SettingsCatalog::freeze(resolved.registry());
        let schema: Value =
            serde_json::from_slice(&catalog.schema().full).map_err(|source| Error::Json {
                origin: "the schema of the settings".to_owned(),
                source,
            })?;
        let rows = crate::test_support::manual_table(TABLE_HEADING)?;
        let entry_of = |name: &str| {
            schema
                .get("$defs")
                .and_then(|defs| defs.get(name))
                .unwrap_or_else(|| panic!("the manual names `{name}`, which no setting is"))
        };
        let sources_of = |entry: &Value| -> Vec<String> {
            entry
                .get("x-t3dd-sources")
                .and_then(Value::as_array)
                .map(|sources| {
                    sources
                        .iter()
                        .filter_map(Value::as_str)
                        .map(str::to_owned)
                        .collect()
                })
                .unwrap_or_default()
        };
        let mut named: BTreeSet<&str> = BTreeSet::new();
        let mut grouped: Vec<(&str, Vec<String>)> = Vec::new();
        for row in &rows {
            let [setting, _, default, bounds, sources] = row.as_slice() else {
                panic!("a row of the table has five cells: {row:?}");
            };
            let name = setting.trim_matches('`');
            let written_sources: Vec<String> = sources.split(", ").map(str::to_owned).collect();
            // The other settings of the machine side are those of the benches, said there: only
            // their sources are written in the row.
            if let Some(prefix) = name.strip_suffix('*') {
                grouped.push((prefix, written_sources));
                continue;
            }
            assert!(named.insert(name), "the manual names `{name}` twice");
            let entry = entry_of(name);
            let plain = entry
                .get("anyOf")
                .and_then(|choices| choices.get(0))
                .unwrap_or(entry);
            let declared = entry.get("x-t3dd-default").cloned().unwrap_or(Value::Null);
            let written = default.trim_matches('`');
            let written =
                serde_json::from_str(written).unwrap_or_else(|_| Value::String(written.to_owned()));
            assert_eq!(written, declared, "the default of `{name}`");
            assert_eq!(*bounds, bounds_text(plain), "the bounds of `{name}`");
            assert_eq!(
                written_sources,
                sources_of(entry),
                "the sources of `{name}`"
            );
        }
        // Every setting of the tooling is in the table: named by a row, or in a group whose
        // sources are its own. A group covers only the settings of the machine side that are an
        // argument of a series, said in the table of the series; any other has a row of its own,
        // and a row taken away fails here.
        let series_keys: BTreeSet<&str> = crate::build_time::series::series_machine_settings()
            .map(|setting| setting.key)
            .collect();
        let ours: BTreeSet<&str> = (0..resolved.registry().decl_index().len())
            .filter_map(|at| u32::try_from(at).ok().map(SettingKey))
            .map(|key| resolved.registry().decl_index().name(key))
            .filter(|name| name.starts_with("dev."))
            .collect();
        let mut in_table: BTreeSet<&str> = named.clone();
        for name in ours.iter().copied().filter(|name| !named.contains(name)) {
            let Some((_, sources)) = grouped.iter().find(|(prefix, _)| {
                name.strip_prefix(prefix)
                    .is_some_and(|key| series_keys.contains(key))
            }) else {
                continue;
            };
            assert_eq!(
                *sources,
                sources_of(entry_of(name)),
                "the sources of `{name}`"
            );
            in_table.insert(name);
        }
        assert_eq!(
            in_table, ours,
            "the table names every setting of the tooling"
        );
        Ok(())
    }

    /// The bounds of a count of the machine side the tool takes are those the benches take,
    /// read there: each bound accepted on both sides, the value past it refused on both, up to
    /// the greatest value of the tool.
    #[test]
    fn the_bounds_of_the_counts_of_the_machine_side_are_those_of_the_benches()
    -> crate::error::Result<()> {
        let root = bare();
        let greatest = u64::from(u32::MAX);
        for (setting, key, least, most) in [
            (
                bench_runner::LOAD_LIMIT,
                BenchSettings::LOAD_LIMIT_PERCENT,
                bench_runner::LEAST_LOAD_LIMIT_PERCENT,
                greatest,
            ),
            (
                bench_runner::POLL,
                BenchSettings::POLL_SECONDS,
                bench_runner::LEAST_POLL_SECONDS,
                greatest,
            ),
            (
                bench_runner::LISTED,
                BenchSettings::LISTED_PROCESSES,
                bench_runner::LEAST_LISTED_PROCESSES,
                greatest,
            ),
            (
                bench_runner::THERMAL_LIMIT,
                BenchSettings::THERMAL_PRESSURE_LIMIT,
                0,
                bench_runner::MOST_THERMAL_PRESSURE_LIMIT,
            ),
            (
                bench_runner::SAME_LEVEL,
                BenchSettings::SAME_LEVEL_PERCENT,
                0,
                bench_runner::MOST_SAME_LEVEL_PERCENT,
            ),
            (
                bench_runner::CLOCK_STEP_CHANGES,
                BenchSettings::CLOCK_STEP_CHANGES,
                bench_runner::LEAST_CLOCK_STEP_CHANGES,
                bench_runner::MOST_CLOCK_STEP_CHANGES,
            ),
            (
                bench_runner::NOISE_IQR,
                BenchSettings::NOISE_IQR_PERMILLE,
                bench_runner::LEAST_NOISE_IQR_PERMILLE,
                bench_runner::MOST_NOISE_IQR_PERMILLE,
            ),
        ] {
            for value in [
                Some(least),
                least.checked_sub(1),
                Some(most),
                most.checked_add(1).filter(|above| *above <= greatest),
            ]
            .into_iter()
            .flatten()
            {
                let text = value.to_string();
                let lookup = |name: &str| Ok((name == setting.variable).then(|| text.clone()));
                let bench_takes = bench_runner::MachineSettings::read(&lookup).is_ok();
                // Given by the project file, the one source every setting of the machine side
                // declares.
                let name = key.decl().map_or("", |decl| decl.name);
                root.write(
                    PROJECT_FILE,
                    &format!("format = \"t3dd.settings.v1\"\n\n[values]\n\"{name}\" = {value}\n"),
                );
                let tool_takes = resolve(root.path(), &Session::new()).is_ok();
                assert_eq!(tool_takes, bench_takes, "{} = {value}", setting.variable);
                assert_eq!(
                    bench_takes,
                    (least..=most).contains(&value),
                    "{} = {value}",
                    setting.variable
                );
            }
        }
        Ok(())
    }

    /// C-9 for the settings of the tooling: each declaration complete, by the one rule of the
    /// registry (`setting.coverage.check`), and each default within its bounds on every
    /// synthetic machine.
    #[test]
    fn every_setting_of_the_tooling_is_covered() -> crate::error::Result<()> {
        let root = bare();
        let resolved = resolve(root.path(), &Session::new()).map_err(failed)?;
        let registry = resolved.registry();
        let index = registry.decl_index();
        let mut ours = 0;
        for key in (0..index.len()).filter_map(|at| u32::try_from(at).ok().map(SettingKey)) {
            let name = index.name(key);
            if !name.starts_with("dev.") {
                continue;
            }
            ours += 1;
            let lacks = declaration_lacks(registry, key);
            assert!(lacks.is_empty(), "{name} lacks {lacks:?}");
        }
        let declared: usize = SETS.iter().map(|set| set.settings.len()).sum();
        assert_eq!(ours, declared);
        for machine in synthetic_machines() {
            let mut builder =
                super::tooling_builder().map_err(|error| crate::error::Error::Failed {
                    message: error.to_string(),
                })?;
            builder.add_facts(machine.facts);
            let (_, report) = builder
                .freeze()
                .map_err(|error| crate::error::Error::Failed {
                    message: error.to_string(),
                })?;
            let out = report
                .notes
                .iter()
                .find(|note| note.code == t3dd_settings::codes::warnings::DERIVED_OUT_OF_BOUNDS);
            assert!(out.is_none(), "{}: {out:?}", machine.name);
        }
        Ok(())
    }

    fn failed(error: t3dd_command::CommandError) -> crate::error::Error {
        crate::error::Error::Failed {
            message: format!("{error:?}"),
        }
    }
}
