//! The parts of the bench, one played by a run (README.md, « Les parties »): « fire »
//! (`fire`, the round of the timers), « nœuds liés » (`bound`, the wait of the conductor while
//! tasks are posted to its inbox), « grain fin » (`grain`, a batch of a node of fine grain),
//! « vol en rafale » (`steal`, a burst taken from a global shelf) and « poser puis reprendre »
//! (`retake`, a task of fixed payload posted in the own queue then taken back). Each part has its
//! paths, its settings with their defaults, the units N a lot of each path is divided by, the
//! settings that name a variant, and its published result file. Every setting of every part is
//! read and checked at each run, and written by its variable: a control and its measure compare
//! them all.

use bench_runner::{Stop, setting_text, whole_setting, wholes_setting_in};
use serde_json::{Map, Value, json};

/// The part played (bench.ordonnanceur.part).
pub const PART: &str = "T3DD_ORDONNANCEUR_PART";
/// Setting default (bench.ordonnanceur.part): the part « fire », the first the bench had: a run
/// that names no part plays it, as before the other parts were written.
pub const DEFAULT_PART: &str = "fire";

/// The paths of « fire » played (bench.ordonnanceur.fire.paths).
const FIRE_PATHS: &str = "T3DD_ORDONNANCEUR_FIRE_PATHS";
/// K (bench.ordonnanceur.fire.timers).
const FIRE_TIMERS: &str = "T3DD_ORDONNANCEUR_FIRE_TIMERS";
/// R (bench.ordonnanceur.fire.rounds).
const FIRE_ROUNDS: &str = "T3DD_ORDONNANCEUR_FIRE_ROUNDS";
/// The period of a periodic timer (bench.ordonnanceur.fire.period_ns).
const FIRE_PERIOD_NS: &str = "T3DD_ORDONNANCEUR_FIRE_PERIOD_NS";
/// The tolerance given (bench.ordonnanceur.fire.tolerance_ns).
const FIRE_TOLERANCE_NS: &str = "T3DD_ORDONNANCEUR_FIRE_TOLERANCE_NS";
/// The workers of frame of « bound », « grain » and « steal » (bench.ordonnanceur.workers).
const WORKERS: &str = "T3DD_ORDONNANCEUR_WORKERS";
/// The paths of « bound » played (bench.ordonnanceur.bound.paths).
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
/// The paths of « steal » played (bench.ordonnanceur.steal.paths).
const STEAL_PATHS: &str = "T3DD_ORDONNANCEUR_STEAL_PATHS";
/// K, the tasks of a burst (bench.ordonnanceur.steal.tasks).
const STEAL_TASKS: &str = "T3DD_ORDONNANCEUR_STEAL_TASKS";
/// The counts of posters of « retake », one path each (bench.ordonnanceur.retake.posters).
const RETAKE_POSTERS: &str = "T3DD_ORDONNANCEUR_RETAKE_POSTERS";
/// N, the tasks of a chain (bench.ordonnanceur.retake.chain).
const RETAKE_CHAIN: &str = "T3DD_ORDONNANCEUR_RETAKE_CHAIN";
/// The most a wait outside the time of a lot lasts (bench.ordonnanceur.wait_limit_ms).
const WAIT_LIMIT_MS: &str = "T3DD_ORDONNANCEUR_WAIT_LIMIT_MS";

/// The paths of « fire », in the order a launch plays them: the names of the measured program
/// (`timed/src/fire.rs`, `Path::name`).
pub const FIRE: &[&str] = &["periodic-given", "one-shot", "periodic-derived"];
/// The path of « fire » whose lot is one round: a timer of one due fires once.
pub const ONE_SHOT: &str = "one-shot";
/// The paths of « bound » (`timed/src/bound.rs`).
pub const BOUND: &[&str] = &["bound-nodes", "inbox-waiting", "inbox-away"];
/// The path of « bound » whose lot is R runs of the graph.
const BOUND_NODES_PATH: &str = "bound-nodes";
/// The one path of « grain » (`timed/src/grain.rs`).
pub const GRAIN: &[&str] = &["fine-grain"];
/// The paths of « steal » (`timed/src/steal.rs`).
pub const STEAL: &[&str] = &["burst-urgent", "burst-frame"];
/// The name of a path of « retake » before its posters (`timed/src/retake.rs`).
pub const RETAKE_PREFIX: &str = "retake-";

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
/// Setting default (bench.ordonnanceur.workers): the workers of frame, 4: with the conductor and
/// a poster, six busy threads, fewer than the eight fast cores of the measuring machine of the
/// moment, so that no thread of the bench waits for a core nor lands on a core of another level
/// for want of one; the measured program refuses more busy threads than the machine has units
/// (DEC-148: read, never assumed). Another machine is given its own.
pub const DEFAULT_WORKERS: u64 = 4;
/// Setting default (bench.ordonnanceur.bound.nodes): C, the pairs of the graph of `bound-nodes`,
/// 64: each run posts 64 bound nodes in the conductor's inbox, so that the start and the end of
/// a run, which are no bound node, divide by 64.
pub const DEFAULT_BOUND_NODES: u64 = 64;
/// Setting default (bench.ordonnanceur.bound.rounds): R, the runs of a lot of `bound-nodes`, 16:
/// N = 16 × 64 = 1 024 bound nodes, as many as the fires of the path of one due of « fire », whose
/// N puts the step of the clock under a cycle.
pub const DEFAULT_BOUND_ROUNDS: u64 = 16;
/// Setting default (bench.ordonnanceur.bound.posts): K, the posts of a lot of an inbox path,
/// 1 024: the same N as `bound-nodes`; the inbox and the reserve are sized from it.
pub const DEFAULT_BOUND_POSTS: u64 = 1024;
/// Setting default (bench.ordonnanceur.grain.blocks): B, the blocks of the node of fine grain,
/// 256: the default workers times the highest `task.batches_per_participant` (64), the most
/// blocks a run holds with batches of one block; the measured program refuses more.
pub const DEFAULT_GRAIN_BLOCKS: u64 = 256;
/// Setting default (bench.ordonnanceur.grain.rounds): R, the runs of a lot of `fine-grain`, 16:
/// N = 16 × 256 = 4 096 batches.
pub const DEFAULT_GRAIN_ROUNDS: u64 = 16;
/// Setting default (bench.ordonnanceur.steal.tasks): K, the tasks of a burst, 16 384: about four
/// thousand takes per worker at the default workers, so that the opening of the gates and the
/// end of the burst, seen by a sweep of the counters of the order of a microsecond, which are no
/// take, divide by 16 384; the N of a lot of a periodic path of « fire ».
pub const DEFAULT_STEAL_TASKS: u64 = 16_384;
/// Setting default (bench.ordonnanceur.retake.posters): 1, 4 and 8 posters, the counts amendment
/// 43 point 2 (d) names.
pub const DEFAULT_RETAKE_POSTERS: &str = "1,4,8";
/// Setting default (bench.ordonnanceur.retake.chain): N, the tasks of a chain, 16 384: as many as
/// the fires of a lot of a periodic path of « fire », whose N puts the step of the clock far under
/// a cycle (amendment 34 point 10 (2)).
pub const DEFAULT_RETAKE_CHAIN: u64 = 16_384;
/// Setting default (bench.ordonnanceur.wait_limit_ms): the most a wait of the bench outside the
/// time of a lot lasts, 10 000 ms: a gate taken, a drain of the inbox, a run held open that
/// starts; each lasts microseconds on a quiet machine, and the path stops past it, never a
/// launch that hangs.
pub const DEFAULT_WAIT_LIMIT_MS: u64 = 10_000;

/// The parts, and the published result file of each, played with its defaults.
pub const PARTS: &[(&str, &str)] = &[
    ("fire", "bench/resultats/P1/ordonnanceur-tir.json"),
    ("bound", "bench/resultats/P1/ordonnanceur-lies.json"),
    ("grain", "bench/resultats/P1/ordonnanceur-grain.json"),
    ("steal", "bench/resultats/P1/ordonnanceur-vol.json"),
    ("retake", "bench/resultats/P1/ordonnanceur-reprise.json"),
];

/// The pairs of paths a part compares in one build (`rules::contrasts`): « bound » compares the
/// posts while the conductor waits with the posts while it is away; « retake » compares each
/// count of posters with the first.
pub fn contrasts(part: &str, paths: &[String]) -> Vec<(String, String)> {
    match part {
        "bound" => {
            let (waiting, away) = ("inbox-waiting", "inbox-away");
            if paths.iter().any(|p| p == waiting) && paths.iter().any(|p| p == away) {
                vec![(waiting.to_owned(), away.to_owned())]
            } else {
                Vec::new()
            }
        }
        "retake" => match paths.split_first() {
            Some((first, rest)) => rest.iter().map(|p| (p.clone(), first.clone())).collect(),
            None => Vec::new(),
        },
        _ => Vec::new(),
    }
}

/// The settings of the part played, as read.
pub struct PartSettings {
    /// Its name.
    pub part: String,
    /// The paths played, in the order the measured program plays them.
    pub paths: Vec<String>,
    /// N of each path played: the units one lot's time is divided by.
    pub units: Vec<(String, u64)>,
    /// What the measured program is given for the part, but the lots and the changes of the
    /// clock.
    pub params: Value,
    /// The settings of the part that change the figures and differ from their defaults, by a
    /// short name: they name a variant.
    pub differing: Vec<&'static str>,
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

/// N: the fires of a lot of the path `path` of « fire », at `timers` timers and `rounds` rounds.
pub fn fires_per_lot(path: &str, timers: u64, rounds: u64) -> u64 {
    if path == ONE_SHOT {
        timers
    } else {
        timers.saturating_mul(rounds)
    }
}

/// A setting that names a count of posters, each from 1.
fn posters(text: Option<String>) -> Result<Vec<u64>, Stop> {
    let given = move |_: &str| -> Result<Option<String>, Stop> { Ok(text.clone()) };
    wholes_setting_in(&given, RETAKE_POSTERS, DEFAULT_RETAKE_POSTERS, 1)
}

/// Reads every setting of every part, and the settings of the part named by [`PART`].
pub fn read() -> Result<AllParts, Stop> {
    let part = setting_text(PART)?.unwrap_or_else(|| DEFAULT_PART.to_owned());
    if !PARTS.iter().any(|(name, _)| *name == part) {
        let known: Vec<&str> = PARTS.iter().map(|(name, _)| *name).collect();
        return Err(Stop::Usage(format!(
            "{PART}: unknown part '{part}'; known: {}",
            known.join(", ")
        )));
    }
    // « fire ».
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
    let grain_blocks = whole_setting(GRAIN_BLOCKS, DEFAULT_GRAIN_BLOCKS, 1)?;
    let grain_rounds = whole_setting(GRAIN_ROUNDS, DEFAULT_GRAIN_ROUNDS, 1)?;
    let steal_paths = paths(STEAL_PATHS, STEAL, setting_text(STEAL_PATHS)?)?;
    let steal_tasks = whole_setting(STEAL_TASKS, DEFAULT_STEAL_TASKS, 1)?;
    let retake_posters = posters(setting_text(RETAKE_POSTERS)?)?;
    let retake_chain = whole_setting(RETAKE_CHAIN, DEFAULT_RETAKE_CHAIN, 1)?;
    let wait_limit_ms = whole_setting(WAIT_LIMIT_MS, DEFAULT_WAIT_LIMIT_MS, 1)?;

    let mut by_variable = Map::new();
    for (variable, value) in [
        (PART, json!(part)),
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
        (RETAKE_POSTERS, json!(retake_posters)),
        (RETAKE_CHAIN, json!(retake_chain)),
        (WAIT_LIMIT_MS, json!(wait_limit_ms)),
    ] {
        by_variable.insert(variable.to_owned(), value);
    }

    let differ = |pairs: &[(u64, u64, &'static str)]| -> Vec<&'static str> {
        pairs
            .iter()
            .filter(|(value, default, _)| value != default)
            .map(|(_, _, short)| *short)
            .collect()
    };
    let played = match part.as_str() {
        "fire" => PartSettings {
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
            differing: differ(&[
                (timers, DEFAULT_TIMERS, "timers"),
                (rounds, DEFAULT_ROUNDS, "rounds"),
                (period_ns, DEFAULT_PERIOD_NS, "period"),
                (tolerance_ns, DEFAULT_TOLERANCE_NS, "tolerance"),
            ]),
            paths: fire_paths,
            part,
        },
        "bound" => PartSettings {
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
            differing: differ(&[
                (workers, DEFAULT_WORKERS, "workers"),
                (bound_nodes, DEFAULT_BOUND_NODES, "nodes"),
                (bound_rounds, DEFAULT_BOUND_ROUNDS, "rounds"),
                (bound_posts, DEFAULT_BOUND_POSTS, "posts"),
            ]),
            paths: bound_paths,
            part,
        },
        "grain" => {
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
                differing: differ(&[
                    (workers, DEFAULT_WORKERS, "workers"),
                    (grain_blocks, DEFAULT_GRAIN_BLOCKS, "blocks"),
                    (grain_rounds, DEFAULT_GRAIN_ROUNDS, "rounds"),
                ]),
                paths: grain_paths,
                part,
            }
        }
        "steal" => PartSettings {
            units: steal_paths
                .iter()
                .map(|p| (p.clone(), steal_tasks))
                .collect(),
            params: json!({
                "paths": steal_paths,
                "workers": workers,
                "tasks": steal_tasks,
            }),
            differing: differ(&[
                (workers, DEFAULT_WORKERS, "workers"),
                (steal_tasks, DEFAULT_STEAL_TASKS, "tasks"),
            ]),
            paths: steal_paths,
            part,
        },
        _ => {
            let retake_paths: Vec<String> = retake_posters
                .iter()
                .map(|p| format!("{RETAKE_PREFIX}{p}"))
                .collect();
            let mut differing = differ(&[(retake_chain, DEFAULT_RETAKE_CHAIN, "chain")]);
            let default_posters = posters(None)?;
            if retake_posters != default_posters {
                differing.insert(0, "posters");
            }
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
                paths: retake_paths,
                part,
            }
        }
    };
    let defaults = json!({
        "part": DEFAULT_PART,
        "timers": DEFAULT_TIMERS,
        "rounds": DEFAULT_ROUNDS,
        "period_ns": DEFAULT_PERIOD_NS,
        "tolerance_ns": DEFAULT_TOLERANCE_NS,
        "workers": DEFAULT_WORKERS,
        "bound_nodes": DEFAULT_BOUND_NODES,
        "bound_rounds": DEFAULT_BOUND_ROUNDS,
        "bound_posts": DEFAULT_BOUND_POSTS,
        "grain_blocks": DEFAULT_GRAIN_BLOCKS,
        "grain_rounds": DEFAULT_GRAIN_ROUNDS,
        "steal_tasks": DEFAULT_STEAL_TASKS,
        "retake_posters": DEFAULT_RETAKE_POSTERS,
        "retake_chain": DEFAULT_RETAKE_CHAIN,
        "wait_limit_ms": DEFAULT_WAIT_LIMIT_MS,
    });
    let mut played = played;
    played.params["wait_limit_ms"] = json!(wait_limit_ms);
    Ok(AllParts {
        by_variable,
        defaults,
        played,
    })
}

/// Whether the part `part` plays every path it has with the settings given: when not, the
/// variant names its paths.
pub fn all_paths(part: &str, paths: &[String]) -> bool {
    match part {
        "fire" => paths.len() == FIRE.len(),
        "bound" => paths.len() == BOUND.len(),
        "steal" => paths.len() == STEAL.len(),
        // Its one path, or its posters, which a differing setting names.
        _ => true,
    }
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
        assert!(FIRE.contains(&ONE_SHOT));
        assert!(BOUND.contains(&BOUND_NODES_PATH));
    }

    /// Every part is a part of the measured program.
    #[test]
    fn the_parts_are_those_of_the_measured_program() {
        let program = include_str!("../timed/src/main.rs");
        for (part, file) in PARTS {
            assert!(program.contains(&format!("\"{part}\" =>")), "{part}");
            assert!(
                file.starts_with("bench/resultats/P1/ordonnanceur-"),
                "{file}"
            );
        }
        // The first part is the default, and keeps the name its result had before the others.
        assert_eq!(
            PARTS[0],
            (DEFAULT_PART, "bench/resultats/P1/ordonnanceur-tir.json")
        );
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
        assert!(matches!(posters(Some("0,4".into())), Err(Stop::Usage(_))));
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
            contrasts("bound", &named(BOUND)),
            vec![("inbox-waiting".to_owned(), "inbox-away".to_owned())]
        );
        assert!(contrasts("bound", &named(&["inbox-away"])).is_empty());
        assert_eq!(
            contrasts("retake", &named(&["retake-1", "retake-4", "retake-8"])),
            vec![
                ("retake-4".to_owned(), "retake-1".to_owned()),
                ("retake-8".to_owned(), "retake-1".to_owned())
            ]
        );
        assert!(contrasts("fire", &named(FIRE)).is_empty());
    }
}
