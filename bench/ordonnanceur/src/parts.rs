//! The parts of the bench, one played by a run (README.md, « Les parties »): `fire` (the round
//! of the timers), `bound` (the wait of the conductor while tasks are posted to its inbox),
//! `grain` (a batch of a node of fine grain), `steal` (a burst taken from a global shelf),
//! `retake` (a task of fixed payload posted in the own queue then taken back, by one poster or
//! several) and `task-end` (the same, by one participant alone, for the end of a task of the
//! reserve, amendment 34 point 34). Each part has its
//! paths, its settings with their defaults, the units N a lot of each path is divided by, the
//! settings that name a variant, its published result file, the change it measures and the paths
//! that prove that change. Every setting of every part is read and checked at each run, before
//! any build, and written by its variable: a control and its measure compare them all.

use bench_runner::{Stop, at_most, setting_text, whole_setting, wholes_setting_in};
use serde_json::{Map, Value, json};

/// The part played (bench.ordonnanceur.part).
pub const PART: &str = "T3DD_ORDONNANCEUR_PART";
/// The key of the parameters of the measured program that names the part it plays
/// (`timed/src/main.rs`), apart from `part`, the bench's name of the part.
pub const PROGRAM_PART: &str = "program_part";

/// The paths of `fire` played (bench.ordonnanceur.fire.paths).
const FIRE_PATHS: &str = "T3DD_ORDONNANCEUR_FIRE_PATHS";
/// K (bench.ordonnanceur.fire.timers).
const FIRE_TIMERS: &str = "T3DD_ORDONNANCEUR_FIRE_TIMERS";
/// R (bench.ordonnanceur.fire.rounds).
const FIRE_ROUNDS: &str = "T3DD_ORDONNANCEUR_FIRE_ROUNDS";
/// The period of a periodic timer (bench.ordonnanceur.fire.period_ns).
const FIRE_PERIOD_NS: &str = "T3DD_ORDONNANCEUR_FIRE_PERIOD_NS";
/// The tolerance given (bench.ordonnanceur.fire.tolerance_ns).
const FIRE_TOLERANCE_NS: &str = "T3DD_ORDONNANCEUR_FIRE_TOLERANCE_NS";
/// The workers of frame of `bound`, `grain` and `steal` (bench.ordonnanceur.workers).
const WORKERS: &str = "T3DD_ORDONNANCEUR_WORKERS";
/// The paths of `bound` played (bench.ordonnanceur.bound.paths).
const BOUND_PATHS: &str = "T3DD_ORDONNANCEUR_BOUND_PATHS";
/// C, the pairs of the graph of `bound-nodes` (bench.ordonnanceur.bound.nodes).
const BOUND_NODES: &str = "T3DD_ORDONNANCEUR_BOUND_NODES";
/// R, the runs of a lot of `bound-nodes` (bench.ordonnanceur.bound.rounds).
const BOUND_ROUNDS: &str = "T3DD_ORDONNANCEUR_BOUND_ROUNDS";
/// K, the posts of a lot of an inbox path (bench.ordonnanceur.bound.posts).
const BOUND_POSTS: &str = "T3DD_ORDONNANCEUR_BOUND_POSTS";
/// B, the blocks of the node of fine grain (bench.ordonnanceur.grain.blocks).
const GRAIN_BLOCKS: &str = "T3DD_ORDONNANCEUR_GRAIN_BLOCKS";
/// R, the runs of a lot of `fine-grain` (bench.ordonnanceur.grain.rounds).
const GRAIN_ROUNDS: &str = "T3DD_ORDONNANCEUR_GRAIN_ROUNDS";
/// The paths of `steal` played (bench.ordonnanceur.steal.paths).
const STEAL_PATHS: &str = "T3DD_ORDONNANCEUR_STEAL_PATHS";
/// K, the tasks of a burst (bench.ordonnanceur.steal.tasks).
const STEAL_TASKS: &str = "T3DD_ORDONNANCEUR_STEAL_TASKS";
/// The time between two sweeps of the counters while a burst runs
/// (bench.ordonnanceur.steal.sweep_ns).
const STEAL_SWEEP_NS: &str = "T3DD_ORDONNANCEUR_STEAL_SWEEP_NS";
/// The counts of posters of `retake`, one path each (bench.ordonnanceur.retake.posters).
const RETAKE_POSTERS: &str = "T3DD_ORDONNANCEUR_RETAKE_POSTERS";
/// N, the tasks of a chain (bench.ordonnanceur.retake.chain).
const RETAKE_CHAIN: &str = "T3DD_ORDONNANCEUR_RETAKE_CHAIN";
/// The most a wait outside the time of a lot lasts (bench.ordonnanceur.wait_limit_ms).
const WAIT_LIMIT_MS: &str = "T3DD_ORDONNANCEUR_WAIT_LIMIT_MS";

/// The paths of `fire`, in the order a launch plays them: the names of the measured program
/// (`timed/src/fire.rs`, `Path::name`).
pub const FIRE: &[&str] = &["periodic-given", "one-shot", "periodic-derived"];
/// The path of `fire` whose lot is one round: a timer of one due fires once.
pub const ONE_SHOT: &str = "one-shot";
/// The paths of `bound` (`timed/src/bound.rs`).
pub const BOUND: &[&str] = &["bound-nodes", "inbox-waiting", "inbox-away"];
/// The path of `bound` whose lot is R runs of the graph.
const BOUND_NODES_PATH: &str = "bound-nodes";
/// The path of `bound` whose posts reach a conductor that waits.
const INBOX_WAITING: &str = "inbox-waiting";
/// The path of `bound` whose posts reach a conductor away.
const INBOX_AWAY: &str = "inbox-away";
/// The one path of `grain` (`timed/src/grain.rs`).
pub const GRAIN: &[&str] = &["fine-grain"];
/// The paths of `steal` (`timed/src/steal.rs`).
pub const STEAL: &[&str] = &["burst-urgent", "burst-frame", "burst-stolen"];
/// The path of `steal` that holds the empty case, whose gain C1 is for.
const BURST_FRAME: &str = "burst-frame";
/// The path of `steal` whose burst is stolen from the own queue of a worker, every shelf empty:
/// the main case of C1.
const BURST_STOLEN: &str = "burst-stolen";
/// The name of a path of `retake` before its posters (`timed/src/retake.rs`).
pub const RETAKE_PREFIX: &str = "retake-";
/// Fixed (structure): the one path of `task-end`, a chain of one participant alone (amendment
/// 34 point 10 (2): posted « in the own queue of a participant alone »), the path of `retake`
/// of one poster.
pub const TASK_END_PATH: &str = "retake-1";

/// Setting default (bench.ordonnanceur.fire.timers): K, the timers due at each round, 1 024: the
/// bound of `task.max_timers`, the most a round can hold. It divides by the most what a call of
/// `pump` costs around its round, and makes N largest on the path of one due, where N = K.
pub const DEFAULT_TIMERS: u64 = 1024;
/// Setting bound (bench.ordonnanceur.fire.timers): the bound of `task.max_timers`, the cases of
/// the table being K.
pub const MOST_TIMERS: u64 = 1024;
/// Setting default (bench.ordonnanceur.fire.rounds): R, the rounds of a lot of a periodic path,
/// 16: a lot of 16 × 1 024 fires lasts about half a millisecond, long enough for N to put the
/// step of the clock far under a cycle, short enough that few lots are cut by the system.
pub const DEFAULT_ROUNDS: u64 = 16;
/// Setting default (bench.ordonnanceur.fire.period_ns): the period of a periodic timer, 1 ns: the
/// least step that makes every timer due at the next round as soon as the clock moved by one
/// step since the round before (point 30 (a)).
pub const DEFAULT_PERIOD_NS: u64 = 1;
/// Setting default (bench.ordonnanceur.fire.tolerance_ns): the tolerance of the path that gives
/// one, 0 ns: the table sets the keeper's deadline at the due plus the tolerance; a tolerance
/// longer than a round would leave calls of `pump` without a round (point 30 (a)).
pub const DEFAULT_TOLERANCE_NS: u64 = 0;
/// Setting default (bench.ordonnanceur.workers): the workers of frame, 4. A default of the bench,
/// no trait of a machine (DEC-148): few enough that the busy threads of a path — these workers,
/// the conductor, a poster — stay few. The measured program reads the units of the machine at
/// each launch and refuses more busy threads than it has; a run sets its own count.
pub const DEFAULT_WORKERS: u64 = 4;
/// Setting default (bench.ordonnanceur.bound.nodes): C, the pairs of the graph of `bound-nodes`,
/// 64: each run posts 64 bound nodes in the conductor's inbox, so that the start and the end of
/// a run, which are no bound node, divide by 64.
pub const DEFAULT_BOUND_NODES: u64 = 64;
/// Setting default (bench.ordonnanceur.bound.rounds): R, the runs of a lot of `bound-nodes`, 16:
/// N = 16 × 64 = 1 024 bound nodes, as many as the fires of the path of one due of `fire`, whose
/// N puts the step of the clock under a cycle.
pub const DEFAULT_BOUND_ROUNDS: u64 = 16;
/// Setting default (bench.ordonnanceur.bound.posts): K, the posts of a lot of an inbox path,
/// 1 024: the same N as `bound-nodes`; the inbox and the reserve are sized from it.
pub const DEFAULT_BOUND_POSTS: u64 = 1024;
/// Setting bound (bench.ordonnanceur.grain.blocks): the high bound of
/// `task.batches_per_participant` (`crates/t3dd_tasks/src/commands/settings.rs`), 64: a run of
/// the node holds batches of one block only up to the workers times it. The measured program
/// checks it again against the crate it is built with.
pub const MOST_BATCHES_PER_PARTICIPANT: u64 = 64;
/// Setting default (bench.ordonnanceur.grain.rounds): R, the runs of a lot of `fine-grain`, 16:
/// N = 16 × B batches (4 096 at the default workers).
pub const DEFAULT_GRAIN_ROUNDS: u64 = 16;
/// Setting default (bench.ordonnanceur.steal.tasks): K, the tasks of a burst, 16 384: about four
/// thousand takes per worker at the default workers, so that the opening of the gates and the
/// end of the burst, which are no take, divide by 16 384; the N of a lot of a periodic path of
/// `fire`.
pub const DEFAULT_STEAL_TASKS: u64 = 16_384;
/// Setting bound (bench.ordonnanceur.steal.tasks): the high bound of `task.global_queue_slots`
/// (`GLOBAL_QUEUE_SLOTS_MOST`, 1 048 576): the shelf holds the burst and the gates.
pub const MOST_SHELF_PLACES: u64 = 1_048_576;
/// Setting bound (bench.ordonnanceur.steal.tasks): the high bound of `task.local_queue_slots`,
/// 65 536: the own queue of the worker that fills `burst-stolen` holds the burst.
pub const MOST_OWN_QUEUE_PLACES: u64 = 65_536;
/// Setting default (bench.ordonnanceur.steal.sweep_ns): the time between two sweeps of the
/// counters while a burst runs, 1 000 ns: a line of a worker is read at most once a microsecond
/// — once every few tens of its takes — and the end of a burst of 16 384 takes is seen within a
/// microsecond, some 0.06 ns per take.
pub const DEFAULT_STEAL_SWEEP_NS: u64 = 1000;
/// Setting bound (bench.ordonnanceur.steal.sweep_ns): the wait limit holds at least 1 000 sweeps,
/// so that a sweep stays far shorter than the most a burst may last; a longer sweep is refused
/// before any build.
pub const LEAST_SWEEPS_IN_A_WAIT: u64 = 1000;
/// Fixed (math): the nanoseconds of a millisecond, to compare a sweep with the wait limit.
const NS_PER_MS: u64 = 1_000_000;
/// Setting default (bench.ordonnanceur.retake.posters): 1, 4 and 8 posters, the counts amendment
/// 43 point 2 (d) names.
pub const DEFAULT_RETAKE_POSTERS: &str = "1,4,8";
/// Setting bound (bench.ordonnanceur.retake.posters): the high bound of
/// `task.attached_participants_max` (`crates/t3dd_tasks/src/commands/settings.rs`), 64, each
/// poster an attached thread. The measured program checks it again against the crate it is built
/// with, and the units of the machine at each launch.
pub const MOST_POSTERS: u64 = 64;
/// Setting default (bench.ordonnanceur.retake.chain): N, the tasks of a chain, 16 384: as many as
/// the fires of a lot of a periodic path of `fire`, whose N puts the step of the clock far under
/// a cycle (amendment 34 point 10 (2)).
pub const DEFAULT_RETAKE_CHAIN: u64 = 16_384;
/// Setting default (bench.ordonnanceur.wait_limit_ms): the most a wait of the bench outside the
/// time of a lot lasts, 10 000 ms: a gate taken, a drain of the inbox, a run held open that
/// starts; each lasts microseconds on a quiet machine, and the path stops past it, never a
/// launch that hangs.
pub const DEFAULT_WAIT_LIMIT_MS: u64 = 10_000;

/// What is said of a change that exists only on a branch of a lot, neither slower nor faster.
const OFF_DEVELOP: &str = "it stays off develop (its code is on lot/P1-audit-ordonnanceur-mesure)";
/// What is said of a change not coded, neither slower nor faster.
const NOT_CODED: &str = "it stays written, not coded (amendment 43 point 3)";

/// How the issues of a part read its figures (`Part::reading`).
pub enum Reading {
    /// `fire`: « the same instructions on return » of point 19, read « not slower, measured »;
    /// its words are its own (point 30 (e)).
    Fire,
    /// A change whose gain is measured.
    Gain(Gain),
    /// A change merged for another reason, whose cost is checked: faster proves nothing.
    Cost(Cost),
}

/// The words of a part that measures a gain.
pub struct Gain {
    /// The change, as the words of the rule name it.
    pub change: &'static str,
    /// What is said when the head is neither slower nor faster.
    pub no_gain: &'static str,
    /// Whether the head faster on a path proves its change pays.
    pub proves: fn(&str) -> bool,
    /// The paths that prove it, as the words name them.
    pub proving_paths: fn() -> String,
}

/// The words of a part that checks a cost.
pub struct Cost {
    /// The change, as the words of the rule name it.
    pub change: &'static str,
    /// What issue 1 says: the change costs nothing beyond the noise.
    pub not_slower: &'static str,
    /// What follows « a loss (DEC-080) » at issue 2.
    pub after_a_loss: &'static str,
}

/// A part of the bench: its name is written once, here.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Part {
    /// `fire`: the round of the timers.
    Fire,
    /// `bound`: the wait of the conductor while tasks are posted to its inbox.
    Bound,
    /// `grain`: a batch of a node of fine grain.
    Grain,
    /// `steal`: a burst taken from a global shelf.
    Steal,
    /// `retake`: a task of fixed payload posted then taken back, by one poster or several.
    Retake,
    /// `task-end`: the same chain, by one participant alone, for the end of a task of the
    /// reserve kept as a guard (amendment 34 point 34).
    TaskEnd,
}

impl Part {
    /// Fixed (structure): every part, one place per variant of [`Part`]; the first is the
    /// default, which keeps the name its result had before the others were written.
    pub const ALL: [Part; 6] = [
        Part::Fire,
        Part::Bound,
        Part::Grain,
        Part::Steal,
        Part::Retake,
        Part::TaskEnd,
    ];

    /// Setting default (bench.ordonnanceur.part): `fire`, the first part the bench had: a run
    /// that names no part plays it, as before the other parts were written.
    pub const DEFAULT: Part = Part::Fire;

    /// Its name, in the settings and the result.
    pub fn name(self) -> &'static str {
        match self {
            Part::Fire => "fire",
            Part::Bound => "bound",
            Part::Grain => "grain",
            Part::Steal => "steal",
            Part::Retake => "retake",
            Part::TaskEnd => "task-end",
        }
    }

    /// The part of the measured program that plays it (`timed/src/main.rs`): its own name, but
    /// for `task-end`, which plays the chain of `retake` with one poster.
    pub fn timed(self) -> &'static str {
        match self {
            Part::TaskEnd => Part::Retake.name(),
            Part::Fire | Part::Bound | Part::Grain | Part::Steal | Part::Retake => self.name(),
        }
    }

    /// The part named `name`.
    pub fn named(name: &str) -> Option<Part> {
        Part::ALL.into_iter().find(|part| part.name() == name)
    }

    /// Its published result file, played with its defaults.
    pub const fn published(self) -> &'static str {
        match self {
            Part::Fire => "bench/resultats/P1/ordonnanceur-tir.json",
            Part::Bound => "bench/resultats/P1/ordonnanceur-lies.json",
            Part::Grain => "bench/resultats/P1/ordonnanceur-grain.json",
            Part::Steal => "bench/resultats/P1/ordonnanceur-vol.json",
            Part::Retake => "bench/resultats/P1/ordonnanceur-reprise-poseurs.json",
            Part::TaskEnd => "bench/resultats/P1/ordonnanceur-reprise.json",
        }
    }

    /// How the issues of the part read its figures: the one place where a part's words are
    /// chosen (`rules::words`).
    pub fn reading(self) -> Reading {
        match self {
            Part::Fire => Reading::Fire,
            Part::Bound => Reading::Gain(Gain {
                change: "the inbox read without its borrow by its owner \
                         (docs/design/ordonnanceur.md, amendment 40 point 5)",
                no_gain: NOT_CODED,
                proves: |path| path == BOUND_NODES_PATH || path == INBOX_WAITING,
                proving_paths: || format!("{BOUND_NODES_PATH}, {INBOX_WAITING}"),
            }),
            Part::Grain => Reading::Gain(Gain {
                change: "one read-modify-write per batch on the line of a node, with the rule of \
                         the last batches off (amendment 40 point 6)",
                no_gain: OFF_DEVELOP,
                proves: |path| GRAIN.contains(&path),
                proving_paths: || GRAIN.join(", "),
            }),
            // The empty case, whose gain C1 is for: faster on the full case alone does not prove
            // it.
            Part::Steal => Reading::Gain(Gain {
                change: "the look before a take from a global shelf (audit C1, amendment 43 \
                         point 3)",
                no_gain: OFF_DEVELOP,
                proves: |path| path == BURST_FRAME || path == BURST_STOLEN,
                proving_paths: || format!("{BURST_FRAME}, {BURST_STOLEN}"),
            }),
            Part::Retake => Reading::Gain(Gain {
                change: "the free places of the reserve of tasks of fixed payload (audit C3, \
                         amendment 43 points 1 and 2)",
                no_gain: NOT_CODED,
                proves: |path| path.starts_with(RETAKE_PREFIX),
                proving_paths: || format!("{RETAKE_PREFIX}<posters>"),
            }),
            Part::TaskEnd => Reading::Cost(Cost {
                change: "the end of a task of the reserve kept as a guard, one jump more on the \
                         return of `run_pooled` (docs/design/ordonnanceur.md, amendment 34 point \
                         34)",
                not_slower: "the jump more on the return of `run_pooled` costs nothing beyond \
                             the noise; the gap tracked since the merge of tasks-fin-sans-blocage \
                             closes, and the report of P1 gives both medians, both p99 and their \
                             interquartile ranges (amendment 34 point 34 (c))",
                after_a_loss: "`run_pooled` is reopened before the gate of P1: a lot of \
                               correction restructures it (a form that lengthens no other path), \
                               reads its machine code again and plays this measure again; a loss \
                               that stays goes to the maintainer, and the gate of P1 is not \
                               passed on a loss not settled (amendment 34 point 34 (c))",
            }),
        }
    }

    /// What this run cannot measure of the part, as `designed_not_measured_here` writes it: for
    /// `grain`, the rule of the last batches on, which needs a worker of service helping the
    /// frame on a machine of two levels.
    pub fn not_measured(self) -> Option<&'static str> {
        match self {
            Part::Grain => Some(
                "the rule of the last batches on (a worker of service helping the frame, two \
                 levels of cores), where point 6 takes one read-modify-write off a batch, not two: \
                 the verdict of grain holds with the rule off",
            ),
            Part::Fire | Part::Bound | Part::Steal | Part::Retake | Part::TaskEnd => None,
        }
    }

    /// The pairs of paths it compares in one build (`rules::contrasts`): `bound` compares the
    /// posts while the conductor waits with the posts while it is away; `retake` compares each
    /// count of posters with the smallest, the first of its paths.
    pub fn contrasts(self, paths: &[String]) -> Vec<(String, String)> {
        match self {
            Part::Bound => {
                if paths.iter().any(|p| p == INBOX_WAITING) && paths.iter().any(|p| p == INBOX_AWAY)
                {
                    vec![(INBOX_WAITING.to_owned(), INBOX_AWAY.to_owned())]
                } else {
                    Vec::new()
                }
            }
            Part::Retake => match paths.split_first() {
                Some((first, rest)) => rest.iter().map(|p| (p.clone(), first.clone())).collect(),
                None => Vec::new(),
            },
            Part::Fire | Part::Grain | Part::Steal | Part::TaskEnd => Vec::new(),
        }
    }
}

/// The settings of the part played, as read.
pub struct PartSettings {
    /// The part.
    pub part: Part,
    /// The paths played, in the order the measured program plays them.
    pub paths: Vec<String>,
    /// Whether every path of the part is played: when not, the variant names its paths.
    pub all_paths: bool,
    /// N of each path played: the units one lot's time is divided by.
    pub units: Vec<(String, u64)>,
    /// What the measured program is given for the part, but the lots and the changes of the
    /// clock.
    pub params: Value,
    /// The settings of the part that change the figures and differ from their defaults, by a
    /// short name: they name a variant.
    pub differing: Vec<String>,
    /// The finest a lot's time is read to besides the step of the clock, in ns: the sweep of
    /// `steal`, 0 elsewhere. The check of N at the start reads it; the rule reads what the
    /// measured program writes (`resolution_ns`).
    pub read_within_ns: u64,
}

/// Every setting of every part, read: by variable, in force (a default written as its value).
pub struct AllParts {
    /// The variables and their values.
    pub by_variable: Map<String, Value>,
    /// The defaults, by short name.
    pub defaults: Value,
    /// The part played.
    pub played: PartSettings,
}

/// The names of `known` a list setting `name` gives, none twice, in the order of `known`; all
/// when unset.
pub fn paths(name: &str, known: &[&str], text: Option<String>) -> Result<Vec<String>, Stop> {
    let Some(text) = text else {
        return Ok(known.iter().map(|p| (*p).to_owned()).collect());
    };
    let mut named = Vec::new();
    for item in text.split(',').map(str::trim) {
        if !known.contains(&item) {
            return Err(Stop::Usage(format!(
                "{name}: unknown '{item}'; known: {}",
                known.join(", ")
            )));
        }
        if !named.iter().any(|n| n == item) {
            named.push(item.to_owned());
        }
    }
    named.sort_by_key(|n| known.iter().position(|p| p == n));
    Ok(named)
}

/// N: the fires of a lot of the path `path` of `fire`, at `timers` timers and `rounds` rounds.
pub fn fires_per_lot(path: &str, timers: u64, rounds: u64) -> u64 {
    if path == ONE_SHOT {
        timers
    } else {
        timers.saturating_mul(rounds)
    }
}

/// A setting that names counts of posters, each from 1 to [`MOST_POSTERS`], none twice, from the
/// smallest: the first is the count the others are compared with.
fn posters(text: Option<String>) -> Result<Vec<u64>, Stop> {
    let given = move |_: &str| -> Result<Option<String>, Stop> { Ok(text.clone()) };
    let mut counts = wholes_setting_in(&given, RETAKE_POSTERS, DEFAULT_RETAKE_POSTERS, 1)?;
    if let Some(past) = counts.iter().find(|p| **p > MOST_POSTERS) {
        return Err(Stop::Usage(format!(
            "{RETAKE_POSTERS}: {past} posters, past {MOST_POSTERS} (task.attached_participants_max)"
        )));
    }
    counts.sort_unstable();
    Ok(counts)
}

/// Refuses a sweep of `sweep_ns` that the wait limit of `wait_limit_ms` does not hold
/// [`LEAST_SWEEPS_IN_A_WAIT`] times.
fn sweep_within_the_wait(sweep_ns: u64, wait_limit_ms: u64) -> Result<(), Stop> {
    let wait_ns = wait_limit_ms.saturating_mul(NS_PER_MS);
    if sweep_ns.saturating_mul(LEAST_SWEEPS_IN_A_WAIT) > wait_ns {
        return Err(Stop::Usage(format!(
            "{STEAL_SWEEP_NS} must be at most the wait limit ({wait_ns} ns, {WAIT_LIMIT_MS}) \
             divided by {LEAST_SWEEPS_IN_A_WAIT}, {} ns; not {sweep_ns}",
            wait_ns / LEAST_SWEEPS_IN_A_WAIT
        )));
    }
    Ok(())
}

/// Refuses a value of `name` past 32 bits: the measured program reads it so
/// (`bench_runner::at_most`).
fn within_32_bits(name: &str, value: u64) -> Result<(), Stop> {
    at_most(name, value, u64::from(u32::MAX)).map(drop)
}

/// Reads every setting of every part, and the settings of the part named by [`PART`]: every
/// bound that does not depend on the machine is checked here, before any build; what depends on
/// it (the units of the machine, the crate built) is checked by the measured program at each
/// launch.
pub fn read() -> Result<AllParts, Stop> {
    let named = setting_text(PART)?;
    let part = match named.as_deref() {
        None => Part::DEFAULT,
        Some(name) => Part::named(name).ok_or_else(|| {
            let known: Vec<&str> = Part::ALL.iter().map(|p| p.name()).collect();
            Stop::Usage(format!(
                "{PART}: unknown part '{name}'; known: {}",
                known.join(", ")
            ))
        })?,
    };
    // `fire`.
    let fire_paths = paths(FIRE_PATHS, FIRE, setting_text(FIRE_PATHS)?)?;
    let timers = whole_setting(FIRE_TIMERS, DEFAULT_TIMERS, 1)?;
    if timers > MOST_TIMERS {
        return Err(Stop::Usage(format!(
            "{FIRE_TIMERS} must be at most {MOST_TIMERS} (task.max_timers), not {timers}"
        )));
    }
    let rounds = whole_setting(FIRE_ROUNDS, DEFAULT_ROUNDS, 1)?;
    let period_ns = whole_setting(FIRE_PERIOD_NS, DEFAULT_PERIOD_NS, 1)?;
    let tolerance_ns = whole_setting(FIRE_TOLERANCE_NS, DEFAULT_TOLERANCE_NS, 0)?;
    // The others.
    let workers = whole_setting(WORKERS, DEFAULT_WORKERS, 1)?;
    let bound_paths = paths(BOUND_PATHS, BOUND, setting_text(BOUND_PATHS)?)?;
    let bound_nodes = whole_setting(BOUND_NODES, DEFAULT_BOUND_NODES, 1)?;
    let bound_rounds = whole_setting(BOUND_ROUNDS, DEFAULT_BOUND_ROUNDS, 1)?;
    let bound_posts = whole_setting(BOUND_POSTS, DEFAULT_BOUND_POSTS, 1)?;
    // B, by default the most a run holds in batches of one block at the workers given.
    let most_blocks = workers.saturating_mul(MOST_BATCHES_PER_PARTICIPANT);
    let grain_blocks = whole_setting(GRAIN_BLOCKS, most_blocks, 1)?;
    if grain_blocks > most_blocks {
        return Err(Stop::Usage(format!(
            "{GRAIN_BLOCKS} must be at most {most_blocks} ({WORKERS} {workers} times \
             {MOST_BATCHES_PER_PARTICIPANT}, the highest task.batches_per_participant): past it, \
             a batch holds more than one block; not {grain_blocks}"
        )));
    }
    let grain_rounds = whole_setting(GRAIN_ROUNDS, DEFAULT_GRAIN_ROUNDS, 1)?;
    let steal_paths = paths(STEAL_PATHS, STEAL, setting_text(STEAL_PATHS)?)?;
    let steal_tasks = whole_setting(STEAL_TASKS, DEFAULT_STEAL_TASKS, 1)?;
    let stolen = part == Part::Steal && steal_paths.iter().any(|p| p == BURST_STOLEN);
    if stolen && steal_tasks > MOST_OWN_QUEUE_PLACES {
        return Err(Stop::Usage(format!(
            "{STEAL_TASKS} must be at most {MOST_OWN_QUEUE_PLACES} (the own queue of a \
             participant) for {BURST_STOLEN}, not {steal_tasks}"
        )));
    }
    // One worker fills its queue, another at least steals it.
    if stolen && workers <= 1 {
        return Err(Stop::Usage(format!(
            "{BURST_STOLEN} needs two workers at least ({WORKERS} {workers}): one fills its queue, \
             the others steal it"
        )));
    }
    if steal_tasks.saturating_add(workers) > MOST_SHELF_PLACES {
        return Err(Stop::Usage(format!(
            "{STEAL_TASKS} and {WORKERS} together must be at most {MOST_SHELF_PLACES} (the \
             places of a global shelf), not {steal_tasks} and {workers}"
        )));
    }
    let steal_sweep_ns = whole_setting(STEAL_SWEEP_NS, DEFAULT_STEAL_SWEEP_NS, 1)?;
    // One participant alone for `task-end`: the counts of posters are not read there.
    let retake_posters = if part == Part::TaskEnd {
        None
    } else {
        Some(posters(setting_text(RETAKE_POSTERS)?)?)
    };
    let retake_chain = whole_setting(RETAKE_CHAIN, DEFAULT_RETAKE_CHAIN, 1)?;
    let wait_limit_ms = whole_setting(WAIT_LIMIT_MS, DEFAULT_WAIT_LIMIT_MS, 1)?;
    sweep_within_the_wait(steal_sweep_ns, wait_limit_ms)?;
    for (name, value) in [
        (WORKERS, workers),
        (BOUND_NODES, bound_nodes),
        (BOUND_POSTS, bound_posts),
        (GRAIN_BLOCKS, grain_blocks),
        (STEAL_TASKS, steal_tasks),
    ] {
        within_32_bits(name, value)?;
    }

    let mut by_variable = Map::new();
    for (variable, value) in [
        (PART, json!(part.name())),
        (FIRE_PATHS, json!(fire_paths)),
        (FIRE_TIMERS, json!(timers)),
        (FIRE_ROUNDS, json!(rounds)),
        (FIRE_PERIOD_NS, json!(period_ns)),
        (FIRE_TOLERANCE_NS, json!(tolerance_ns)),
        (WORKERS, json!(workers)),
        (BOUND_PATHS, json!(bound_paths)),
        (BOUND_NODES, json!(bound_nodes)),
        (BOUND_ROUNDS, json!(bound_rounds)),
        (BOUND_POSTS, json!(bound_posts)),
        (GRAIN_BLOCKS, json!(grain_blocks)),
        (GRAIN_ROUNDS, json!(grain_rounds)),
        (STEAL_PATHS, json!(steal_paths)),
        (STEAL_TASKS, json!(steal_tasks)),
        (STEAL_SWEEP_NS, json!(steal_sweep_ns)),
        (RETAKE_CHAIN, json!(retake_chain)),
        (WAIT_LIMIT_MS, json!(wait_limit_ms)),
    ] {
        by_variable.insert(variable.to_owned(), value);
    }
    if let Some(counts) = &retake_posters {
        by_variable.insert(RETAKE_POSTERS.to_owned(), json!(counts));
    }

    let mut played = match part {
        Part::Fire => PartSettings {
            units: fire_paths
                .iter()
                .map(|p| (p.clone(), fires_per_lot(p, timers, rounds)))
                .collect(),
            params: json!({
                "paths": fire_paths,
                "timers": timers,
                "rounds": rounds,
                "period_ns": period_ns,
                "tolerance_ns": tolerance_ns,
            }),
            differing: bench_runner::pair::differing(&[
                ("timers", timers, DEFAULT_TIMERS),
                ("rounds", rounds, DEFAULT_ROUNDS),
                ("period", period_ns, DEFAULT_PERIOD_NS),
                ("tolerance", tolerance_ns, DEFAULT_TOLERANCE_NS),
            ]),
            all_paths: fire_paths.len() == FIRE.len(),
            paths: fire_paths,
            read_within_ns: 0,
            part,
        },
        Part::Bound => PartSettings {
            units: bound_paths
                .iter()
                .map(|p| {
                    let n = if p == BOUND_NODES_PATH {
                        bound_rounds.saturating_mul(bound_nodes)
                    } else {
                        bound_posts
                    };
                    (p.clone(), n)
                })
                .collect(),
            params: json!({
                "paths": bound_paths,
                "workers": workers,
                "nodes": bound_nodes,
                "rounds": bound_rounds,
                "posts": bound_posts,
            }),
            differing: bench_runner::pair::differing(&[
                ("workers", workers, DEFAULT_WORKERS),
                ("nodes", bound_nodes, DEFAULT_BOUND_NODES),
                ("rounds", bound_rounds, DEFAULT_BOUND_ROUNDS),
                ("posts", bound_posts, DEFAULT_BOUND_POSTS),
            ]),
            all_paths: bound_paths.len() == BOUND.len(),
            paths: bound_paths,
            read_within_ns: 0,
            part,
        },
        Part::Grain => {
            let grain_paths: Vec<String> = GRAIN.iter().map(|p| (*p).to_owned()).collect();
            PartSettings {
                units: grain_paths
                    .iter()
                    .map(|p| (p.clone(), grain_rounds.saturating_mul(grain_blocks)))
                    .collect(),
                params: json!({
                    "paths": grain_paths,
                    "workers": workers,
                    "blocks": grain_blocks,
                    "rounds": grain_rounds,
                }),
                // B is named only when given otherwise than its default at these workers.
                differing: bench_runner::pair::differing(&[
                    ("workers", workers, DEFAULT_WORKERS),
                    ("blocks", grain_blocks, most_blocks),
                    ("rounds", grain_rounds, DEFAULT_GRAIN_ROUNDS),
                ]),
                // Its one path.
                all_paths: true,
                paths: grain_paths,
                read_within_ns: 0,
                part,
            }
        }
        Part::Steal => PartSettings {
            units: steal_paths
                .iter()
                .map(|p| (p.clone(), steal_tasks))
                .collect(),
            params: json!({
                "paths": steal_paths,
                "workers": workers,
                "tasks": steal_tasks,
                "sweep_ns": steal_sweep_ns,
            }),
            differing: bench_runner::pair::differing(&[
                ("workers", workers, DEFAULT_WORKERS),
                ("tasks", steal_tasks, DEFAULT_STEAL_TASKS),
                ("sweep", steal_sweep_ns, DEFAULT_STEAL_SWEEP_NS),
            ]),
            all_paths: steal_paths.len() == STEAL.len(),
            paths: steal_paths,
            read_within_ns: steal_sweep_ns,
            part,
        },
        Part::Retake => {
            // Read above for every part but `task-end`.
            let retake_posters = retake_posters.ok_or_else(|| {
                Stop::Failed("the counts of posters of retake were not read".into())
            })?;
            let retake_paths: Vec<String> = retake_posters
                .iter()
                .map(|p| format!("{RETAKE_PREFIX}{p}"))
                .collect();
            let mut differing = Vec::new();
            if retake_posters != posters(None)? {
                let counts: Vec<String> = retake_posters.iter().map(u64::to_string).collect();
                differing.push(format!("posters-{}", counts.join("-")));
            }
            differing.extend(bench_runner::pair::differing(&[(
                "chain",
                retake_chain,
                DEFAULT_RETAKE_CHAIN,
            )]));
            PartSettings {
                units: retake_paths
                    .iter()
                    .map(|p| (p.clone(), retake_chain))
                    .collect(),
                params: json!({
                    "paths": retake_paths,
                    "chain": retake_chain,
                }),
                differing,
                // Its posters, which a differing setting names.
                all_paths: true,
                paths: retake_paths,
                read_within_ns: 0,
                part,
            }
        }
        // One participant alone: the posters of `retake` are not read here.
        Part::TaskEnd => PartSettings {
            units: vec![(TASK_END_PATH.to_owned(), retake_chain)],
            params: json!({
                "paths": [TASK_END_PATH],
                "chain": retake_chain,
            }),
            differing: bench_runner::pair::differing(&[(
                "chain",
                retake_chain,
                DEFAULT_RETAKE_CHAIN,
            )]),
            // Its one path.
            all_paths: true,
            paths: vec![TASK_END_PATH.to_owned()],
            read_within_ns: 0,
            part,
        },
    };
    let defaults = json!({
        "part": Part::DEFAULT.name(),
        "timers": DEFAULT_TIMERS,
        "rounds": DEFAULT_ROUNDS,
        "period_ns": DEFAULT_PERIOD_NS,
        "tolerance_ns": DEFAULT_TOLERANCE_NS,
        "workers": DEFAULT_WORKERS,
        "bound_nodes": DEFAULT_BOUND_NODES,
        "bound_rounds": DEFAULT_BOUND_ROUNDS,
        "bound_posts": DEFAULT_BOUND_POSTS,
        "grain_blocks": format!("{WORKERS} times {MOST_BATCHES_PER_PARTICIPANT}"),
        "grain_rounds": DEFAULT_GRAIN_ROUNDS,
        "steal_tasks": DEFAULT_STEAL_TASKS,
        "steal_sweep_ns": DEFAULT_STEAL_SWEEP_NS,
        "retake_posters": DEFAULT_RETAKE_POSTERS,
        "retake_chain": DEFAULT_RETAKE_CHAIN,
        "wait_limit_ms": DEFAULT_WAIT_LIMIT_MS,
    });
    played.params["wait_limit_ms"] = json!(wait_limit_ms);
    Ok(AllParts {
        by_variable,
        defaults,
        played,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The names of the paths are those of the measured program.
    #[test]
    fn the_paths_are_those_of_the_measured_program() {
        for (file, names) in [
            (include_str!("../timed/src/fire.rs"), FIRE),
            (include_str!("../timed/src/bound.rs"), BOUND),
            (include_str!("../timed/src/steal.rs"), STEAL),
        ] {
            for path in names {
                assert!(file.contains(&format!("=> \"{path}\"")), "{path}");
            }
        }
        assert!(include_str!("../timed/src/grain.rs").contains("\"fine-grain\""));
        assert!(include_str!("../timed/src/retake.rs").contains(&format!("\"{RETAKE_PREFIX}\"")));
        assert_eq!(TASK_END_PATH, format!("{RETAKE_PREFIX}1"));
        assert!(FIRE.contains(&ONE_SHOT));
        assert!(BOUND.contains(&BOUND_NODES_PATH));
    }

    /// Every part is a part of the measured program.
    #[test]
    fn the_parts_are_those_of_the_measured_program() {
        let program = include_str!("../timed/src/main.rs");
        assert!(program.contains(&format!("reader.text(\"{PROGRAM_PART}\")")));
        for part in Part::ALL {
            assert!(
                program.contains(&format!("\"{}\" =>", part.timed())),
                "{part:?}"
            );
            assert!(
                part.published()
                    .starts_with("bench/resultats/P1/ordonnanceur-"),
                "{part:?}"
            );
            assert_eq!(Part::named(part.name()), Some(part));
            assert_eq!(matches!(part.reading(), Reading::Fire), part == Part::Fire);
        }
        // Each part has its own result file.
        for (rank, part) in Part::ALL.iter().enumerate() {
            for other in &Part::ALL[rank + 1..] {
                assert_ne!(part.published(), other.published(), "{part:?} {other:?}");
            }
        }
        // `task-end` plays the chain of `retake`, under its own name.
        assert_eq!(Part::TaskEnd.timed(), "retake");
        assert_eq!(Part::named("task-end"), Some(Part::TaskEnd));
        assert_eq!(Part::named("tir"), None);
        // The first part is the default, and keeps the name its result had before the others.
        assert_eq!(Part::ALL[0], Part::DEFAULT);
        assert_eq!(
            Part::DEFAULT.published(),
            "bench/resultats/P1/ordonnanceur-tir.json"
        );
    }

    /// A sweep the wait limit does not hold a thousand times is refused.
    #[test]
    fn a_sweep_stays_far_under_the_wait_limit() {
        assert!(sweep_within_the_wait(DEFAULT_STEAL_SWEEP_NS, DEFAULT_WAIT_LIMIT_MS).is_ok());
        // 10 s hold 1 000 sweeps of 10 ms, not of 10 ms and 1 ns.
        assert!(sweep_within_the_wait(10_000_000, 10_000).is_ok());
        assert!(matches!(
            sweep_within_the_wait(10_000_001, 10_000),
            Err(Stop::Usage(_))
        ));
    }

    /// The bounds the bench writes for the engine's settings are those the crate declares: read
    /// in its source, as the bench's command cannot depend on it.
    #[test]
    fn the_bounds_are_those_of_the_engine() {
        let declared = include_str!("../../../crates/t3dd_tasks/src/commands/settings.rs");
        let range_of = |field: &str| -> Option<&str> {
            let at = declared.find(&format!("pub {field}: u32,"))?;
            let before = &declared[..at];
            let range = before.rfind("#[reflect(range(")?;
            before[range..].split(')').next()
        };
        assert_eq!(
            range_of("batches_per_participant"),
            Some(format!("#[reflect(range(1..={MOST_BATCHES_PER_PARTICIPANT}").as_str())
        );
        assert_eq!(
            range_of("attached_participants_max"),
            Some(format!("#[reflect(range(0..={MOST_POSTERS}").as_str())
        );
        assert_eq!(
            range_of("local_queue_slots"),
            Some(format!("#[reflect(range(64..={MOST_OWN_QUEUE_PLACES}").as_str())
        );
        let shelves = format!("pub const GLOBAL_QUEUE_SLOTS_MOST: u32 = {};", {
            // Written with a separator of thousands in the crate.
            let digits = MOST_SHELF_PLACES.to_string();
            let mut grouped = String::new();
            for (i, c) in digits.chars().enumerate() {
                if i > 0 && (digits.len() - i).is_multiple_of(3) {
                    grouped.push('_');
                }
                grouped.push(c);
            }
            grouped
        });
        assert!(declared.contains(&shelves), "{shelves}");
    }

    /// Only the paths that prove a change make it pay; a cost checked has none.
    #[test]
    fn a_change_is_proved_by_its_own_paths() {
        let proves = |part: Part, path: &str| match part.reading() {
            Reading::Gain(gain) => (gain.proves)(path),
            Reading::Fire | Reading::Cost(_) => false,
        };
        assert!(proves(Part::Bound, "inbox-waiting") && proves(Part::Bound, "bound-nodes"));
        assert!(!proves(Part::Bound, "inbox-away"));
        assert!(proves(Part::Steal, "burst-frame") && !proves(Part::Steal, "burst-urgent"));
        assert!(proves(Part::Grain, "fine-grain"));
        assert!(proves(Part::Retake, "retake-8"));
        assert!(matches!(Part::TaskEnd.reading(), Reading::Cost(_)));
    }

    #[test]
    fn the_paths_are_read_in_their_order_none_twice() {
        let all: Vec<String> = FIRE.iter().map(|p| (*p).to_owned()).collect();
        assert_eq!(paths(FIRE_PATHS, FIRE, None).ok(), Some(all));
        assert_eq!(
            paths(
                FIRE_PATHS,
                FIRE,
                Some("periodic-derived, one-shot,one-shot".into())
            )
            .ok(),
            Some(vec!["one-shot".to_owned(), "periodic-derived".to_owned()])
        );
        assert!(matches!(
            paths(FIRE_PATHS, FIRE, Some("periodic".into())),
            Err(Stop::Usage(_))
        ));
        assert!(matches!(
            paths(BOUND_PATHS, BOUND, Some("one-shot".into())),
            Err(Stop::Usage(_))
        ));
    }

    #[test]
    fn the_posters_are_read_from_one() {
        assert_eq!(posters(None).ok(), Some(vec![1, 4, 8]));
        assert_eq!(posters(Some("2, 2,6".into())).ok(), Some(vec![2, 6]));
        // From the smallest, which the others are compared with.
        assert_eq!(posters(Some("8,1,4".into())).ok(), Some(vec![1, 4, 8]));
        assert!(matches!(posters(Some("0,4".into())), Err(Stop::Usage(_))));
        assert!(matches!(posters(Some("65".into())), Err(Stop::Usage(_))));
        assert!(posters(Some("64".into())).is_ok());
        assert!(within_32_bits("X", u64::from(u32::MAX)).is_ok());
        assert!(within_32_bits("X", u64::from(u32::MAX) + 1).is_err());
    }

    /// N is K on the path of one due, R × K on a periodic path.
    #[test]
    fn the_fires_of_a_lot_follow_the_path() {
        assert_eq!(fires_per_lot(ONE_SHOT, 1024, 16), 1024);
        assert_eq!(fires_per_lot("periodic-given", 1024, 16), 16_384);
    }

    #[test]
    fn a_part_compares_the_paths_it_names() {
        let named = |names: &[&str]| names.iter().map(|n| (*n).to_owned()).collect::<Vec<_>>();
        assert_eq!(
            Part::Bound.contrasts(&named(BOUND)),
            vec![("inbox-waiting".to_owned(), "inbox-away".to_owned())]
        );
        assert!(Part::Bound.contrasts(&named(&["inbox-away"])).is_empty());
        assert_eq!(
            Part::Retake.contrasts(&named(&["retake-1", "retake-4", "retake-8"])),
            vec![
                ("retake-4".to_owned(), "retake-1".to_owned()),
                ("retake-8".to_owned(), "retake-1".to_owned())
            ]
        );
        assert!(Part::Fire.contrasts(&named(FIRE)).is_empty());
        assert!(Part::TaskEnd.contrasts(&named(&[TASK_END_PATH])).is_empty());
    }
}
