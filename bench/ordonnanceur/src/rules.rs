//! The reading of the launches, and the rule that decides on the figures
//! (docs/design/ordonnanceur.md, amendment 34, point 30 (e)): the frame of two builds of
//! `bench_runner::pair` — at p50 the median of every lot kept, at p99 the median of the 99th
//! percentiles of the launches, each with the interquartile range of the quantity compared, the
//! noise rule of bench/shared (DEC-103) at the resolution of the path (`resolution_ns`, the finest
//! a lot's time is read to: the step of the clock, or the sweep of `steal` when coarser) divided by
//! N, the control « A against A » and the issues 1 to 3. What is this bench's own: the words of its
//! issues, which name the change a part measures and the paths that prove it; the settings of the
//! scheduler of each build; the contrasts of two paths of one build; the text of its rule.

use bench_runner::noise_rule_text_with_the_clock;
use bench_runner::pair::{
    Build, Launch, NOT_SLOWER, SLOWER, SUMMARY, Side, Sides, TickRule, Words, blocked_on, gap_at,
};
use serde_json::{Value, json};

use crate::parts::Part;

/// The first path of a contrast against the second.
const FIRST_AGAINST_SECOND: Sides = Sides {
    first: "first",
    second: "second",
    faster: "the first is faster",
    slower: "the first is slower",
};

/// What each launch writes of each of its paths, in this order, the summary of its values where
/// [`SUMMARY`] stands.
pub const LAUNCH_FIELDS: &[&str] = &[
    "units_per_lot",
    "resolution_ns",
    SUMMARY,
    "refused",
    "table",
    "scheduler_config",
];

/// The settings in force of the scheduler of each build, as its launches wrote them for every
/// path (`scheduler_config`, every setting, those the bench changes and those left at the
/// default of the crate built): the distinct ones of each build, and whether the two builds ran
/// with the same, which the bench, where only the crate changes, expects.
pub fn scheduler_configs(launches: &[Launch]) -> Value {
    let of = |build: Build| -> Vec<Value> {
        let mut seen: Vec<Value> = Vec::new();
        let written = launches
            .iter()
            .filter(|l| l.build == build)
            .filter_map(|l| l.output["result"]["paths"].as_array())
            .flatten()
            .map(|p| p["scheduler_config"].clone());
        for config in written {
            if !seen.contains(&config) {
                seen.push(config);
            }
        }
        seen
    };
    let (head, reference) = (of(Build::Head), of(Build::Reference));
    json!({
        "same_in_both_builds": head == reference,
        "head": head,
        "reference": reference,
    })
}

/// How the step of a path is read: a lot's value is one reading divided by its units N, so its
/// step is the resolution of the path divided by N.
pub const RULE: TickRule = TickRule::DividedByUnits;

/// The words of the issues of the part `part`, which the decision names (point 30 (e)).
pub fn words(part: Part) -> Words {
    Words {
        loss: Box::new(move |slower| loss_words(part, slower)),
        not_slower: Box::new(move |faster| not_slower_words(part, faster)),
        extra: vec![("part", json!(part.name()))],
    }
}

/// The words of issue 2 for the part `part`, the head slower on `slower`.
fn loss_words(part: Part, slower: &[String]) -> String {
    match part.change() {
        None => format!(
            "issue {SLOWER}: the head is slower beyond the noise on {}: a loss; the lot does not \
             merge, its fire is restructured, its machine code read again, and the bench run \
             again (point 30 (e))",
            slower.join(", ")
        ),
        Some(change) => format!(
            "issue {SLOWER}: the head is slower beyond the noise on {}: {change} is a loss there \
             (DEC-080); it is not kept as it is: the head is read again, and the bench run again",
            slower.join(", ")
        ),
    }
}

/// The words of issue 1 for the part `part`, the head faster on `faster`: its change pays only
/// when one of the paths that prove it (`Part::proves`) is among them.
fn not_slower_words(part: Part, faster: &[String]) -> String {
    let proving: Vec<&String> = faster.iter().filter(|p| part.proves(p)).collect();
    match part.change() {
        None => format!(
            "issue {NOT_SLOWER}: the head is not slower beyond the noise on any path, at p50 nor \
             at p99 (in the noise, or faster): for the fire of a timer, « the same instructions \
             on return » reads « not slower, measured » (point 30 (e))"
        ),
        Some(change) if !proving.is_empty() => format!(
            "issue {NOT_SLOWER}: the head is not slower beyond the noise on any path, at p50 nor \
             at p99, and faster beyond it on {}: {change} pays, measured on this machine",
            faster.join(", ")
        ),
        Some(change) if !faster.is_empty() => format!(
            "issue {NOT_SLOWER}: the head is not slower beyond the noise on any path, at p50 nor \
             at p99, and faster on {}, which does not tell whether {change} pays: no path that \
             proves it is faster ({})",
            faster.join(", "),
            part.proving_paths()
        ),
        Some(change) => format!(
            "issue {NOT_SLOWER}: the head is neither slower nor faster beyond the noise on any \
             path, at p50 nor at p99: {change} gains nothing measured on this machine; {}",
            part.no_gain()
        ),
    }
}

/// The reading of two paths of the same build, `first` against `second` (`Part::contrasts`):
/// for each build, at p50 and p99, by the same rule as the head against the reference, the
/// coarser resolution of one unit of the two (resolution divided by N), the more prudent;
/// `first` is read slower when its value passes the second's beyond the noise. Not read, with
/// why, when either path is not read on that build (a launch not at rest, said once for the
/// pair; a lot refused, a path not played, no lot kept, units that differ, a resolution not
/// written). A contrast never changes the issue: it
/// bounds, on the code of a build, what a change not yet written may gain.
pub fn contrasts(pairs: &[(String, String)], launches: &[Launch]) -> Vec<Value> {
    let mut read = Vec::new();
    for (first, second) in pairs {
        for &build in Build::BOTH {
            let (a, b) = (
                Side::of(launches, first, build),
                Side::of(launches, second, build),
            );
            // A launch not at rest is said once for the pair, with the first path.
            let (one, other) = (
                blocked_on(launches, first, &[build], true, RULE),
                blocked_on(launches, second, &[build], false, RULE),
            );
            let ticks = (one.tick(), other.tick());
            let mut blocked = one.blocked;
            blocked.extend(other.blocked);
            let mut written = json!({
                "first": first,
                "second": second,
                "build": build.name(),
                "first_side": a.written(),
                "second_side": b.written(),
            });
            match ticks {
                (Some(ta), Some(tb)) if blocked.is_empty() => {
                    let tick = ta.max(tb);
                    let at =
                        |x: (f64, f64), y: (f64, f64)| gap_at(x, y, tick, &FIRST_AGAINST_SECOND).1;
                    written["p50"] = at((a.all.p50, a.all.iqr), (b.all.p50, b.all.iqr));
                    written["p99"] = at((a.tail.p50, a.tail.iqr), (b.tail.p50, b.tail.iqr));
                }
                _ => {
                    written["not_read_because"] = json!(blocked);
                }
            }
            read.push(written);
        }
    }
    read
}

/// The rule as the result writes it: the common text, then what is this bench's own.
pub fn noise_rule() -> String {
    format!(
        "{}; the step given is the largest resolution the launches wrote for the path (the step of the \
         clock, or the sweep of `steal` when coarser), divided by the units N of a lot (its fires, its bound nodes, its batches, its tasks; per \
         poster for `retake`); the head is first, the reference second; at p50, the \
         median of all the values of a build with their interquartile range; at p99, the median \
         of the 99th percentiles of the executions of a build, each from its own lots, with the \
         interquartile range of those percentiles; no relative threshold (DEC-130)",
        noise_rule_text_with_the_clock()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::copies::FRAME;
    use bench_runner::pair::{self, Control, UNDECIDED};

    /// The reading of one path over every launch, by the rule of this bench.
    fn read_path(launches: &[Launch], path: &str) -> Value {
        pair::read_path(launches, path, RULE)
    }

    /// The decision over the paths read and the launches, in the words of `part`.
    fn decide(part: Part, paths: &[Value], launches: &[Launch], control: &Control) -> Value {
        pair::decide(&FRAME, paths, launches, control, &words(part))
    }

    /// Fixed (test): the step of the clock of the machine of the moment, 24 MHz.
    const STEP: f64 = 41.67;
    /// Fixed (test): N, the fires of a lot.
    const FIRES: u64 = 1000;
    /// Fixed (test): the launches of each build.
    const EXECUTIONS: u64 = 10;
    /// Fixed (test): the middle of the lots, in ns per fire.
    const MIDDLE: f64 = 30.0;
    /// Fixed (test): the step between the ten levels of the middle of the lots: an
    /// interquartile range of all the lots of five of them.
    const LEVEL: f64 = 1e-5;
    /// Fixed (test): the most a lot of the tail is lengthened by, a share of the middle: 2 %.
    const MOST_TAIL: f64 = 0.02;

    /// A launch of `build` that played `one-shot` with `values`, refused or not.
    fn launch(rank: u64, build: Build, values: &[f64], refused: bool) -> Launch {
        Launch {
            rank,
            build,
            output: json!({ "result": {
                "clock_step_ns": STEP,
                "paths": [{
                    "path": "one-shot",
                    "units_per_lot": FIRES,
                    "resolution_ns": STEP,
                    "values": values,
                    "refused": if refused { json!({ "lot": 0, "expected": FIRES, "counted": FIRES - 1 }) } else { Value::Null },
                    "table": {},
                    "scheduler_config": format!("{} build", build.name()),
                }],
            }}),
            not_at_rest: Vec::new(),
        }
    }

    /// The 100 lots of one launch: the middle at `around`, on ten levels; the last lot, 1 % of
    /// them, lengthened by the share `tail` of the middle (none at 0).
    fn lots(around: f64, tail: f64) -> Vec<f64> {
        (0..100)
            .map(|i| {
                if i == 99 {
                    around * (1.0 + tail)
                } else {
                    around + f64::from(i % 10) * LEVEL
                }
            })
            .collect()
    }

    /// The launches of a run, the two builds in turn: launch `e` of the head plays
    /// `head(e)`, launch `e` of the reference `reference(e)`.
    fn run(head: impl Fn(u64) -> Vec<f64>, reference: impl Fn(u64) -> Vec<f64>) -> Vec<Launch> {
        (0..EXECUTIONS)
            .flat_map(|e| {
                [
                    launch(2 * e, Build::Reference, &reference(e), false),
                    launch(2 * e + 1, Build::Head, &head(e), false),
                ]
            })
            .collect()
    }

    /// The share execution `e` lengthens its tail by, from 0 to `MOST_TAIL`, `shift` tenths of
    /// the range further: the same deterministic rule, a different share in each execution.
    fn tail_share(e: u64, shift: u64) -> f64 {
        MOST_TAIL * (e + shift) as f64 / EXECUTIONS as f64
    }

    fn passed() -> Control {
        Control::Passed {
            file: "control.json".to_owned(),
            kept: Value::Null,
        }
    }

    /// The net loss the measures of these tests read: issue 2 when a control serves.
    fn loss() -> Vec<Launch> {
        run(
            |e| lots(MIDDLE + 1.0, tail_share(e, 0)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        )
    }

    /// The settings in force of the scheduler of each build are written, once each, and whether
    /// the builds ran with the same; each launch writes its own.
    #[test]
    fn the_settings_of_each_build_s_scheduler_are_written() {
        let launches = loss();
        let configs = scheduler_configs(&launches);
        assert_eq!(configs["head"], json!(["head build"]), "{configs}");
        assert_eq!(configs["reference"], json!(["reference build"]));
        assert_eq!(configs["same_in_both_builds"], json!(false));
        let written = launches[0].written(&["one-shot".to_owned()], LAUNCH_FIELDS);
        assert_eq!(
            written["paths"][0]["scheduler_config"],
            json!("reference build")
        );
    }

    /// A launch of `build` that played two paths, `slow` and `fast`, with their values.
    fn two_paths(rank: u64, build: Build, slow: &[f64], fast: &[f64]) -> Launch {
        let path = |name: &str, values: &[f64]| {
            json!({
                "path": name,
                "units_per_lot": FIRES,
                "resolution_ns": STEP,
                "values": values,
                "refused": Value::Null,
                "table": {},
                "scheduler_config": "",
            })
        };
        Launch {
            rank,
            build,
            output: json!({ "result": {
                "clock_step_ns": STEP,
                "paths": [path("inbox-waiting", slow), path("inbox-away", fast)],
            }}),
            not_at_rest: Vec::new(),
        }
    }

    /// Two paths of the same build compared: the first slower beyond the noise is read so on each
    /// build; a path without values is not read.
    #[test]
    fn a_contrast_reads_two_paths_of_one_build() {
        let launches: Vec<Launch> = (0..EXECUTIONS)
            .flat_map(|e| {
                [
                    two_paths(
                        2 * e,
                        Build::Reference,
                        &lots(MIDDLE + 5.0, 0.0),
                        &lots(MIDDLE, 0.0),
                    ),
                    two_paths(
                        2 * e + 1,
                        Build::Head,
                        &lots(MIDDLE + 5.0, 0.0),
                        &lots(MIDDLE, 0.0),
                    ),
                ]
            })
            .collect();
        let pairs = vec![("inbox-waiting".to_owned(), "inbox-away".to_owned())];
        let read = contrasts(&pairs, &launches);
        assert_eq!(read.len(), 2);
        for one in &read {
            assert_eq!(one["p50"]["first_slower"], json!(true), "{one}");
            assert_eq!(one["p99"]["first_slower"], json!(true), "{one}");
        }
        let missing = vec![("inbox-waiting".to_owned(), "bound-nodes".to_owned())];
        let read = contrasts(&missing, &launches);
        assert!(read.iter().all(|one| one["not_read_because"].is_array()));
        // A resolution not written: not read.
        let mut unread = launches;
        unread[0].output["result"]["paths"][0]["resolution_ns"] = Value::Null;
        let read = contrasts(&pairs, &unread);
        assert!(read[0]["not_read_because"].is_array(), "{}", read[0]);
        // The other build still reads: only the launch without it is blocked.
        assert!(read[1]["not_read_because"].is_null(), "{}", read[1]);
        assert_eq!(read[1]["p50"]["first_slower"], json!(true), "{}", read[1]);
    }

    /// A part other than `fire` says whether its change pays: faster beyond the noise, or in
    /// the noise, which leaves it written and not coded; a loss names its paths.
    #[test]
    fn a_part_says_whether_its_change_pays() {
        let faster = run(
            |e| lots(MIDDLE - 1.0, tail_share(e, 1)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        // Faster on a path that does not prove the change: it does not tell.
        let paths = vec![read_path(&faster, "one-shot")];
        let decision = decide(Part::Grain, &paths, &faster, &passed());
        assert_eq!(decision["issue"], json!(NOT_SLOWER));
        assert_eq!(decision["head_faster_on"], json!(["one-shot"]));
        assert!(
            decision["words"]
                .as_str()
                .is_some_and(|w| w.contains("does not tell"))
        );
        // Faster on the path that proves it: it pays.
        let proving = renamed(faster, "fine-grain");
        let paths = vec![read_path(&proving, "fine-grain")];
        let decision = decide(Part::Grain, &paths, &proving, &passed());
        assert!(
            decision["words"]
                .as_str()
                .is_some_and(|w| w.contains("pays, measured"))
        );
        let same = run(
            |e| lots(MIDDLE, tail_share(e, 1)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        let paths = vec![read_path(&same, "one-shot")];
        let decision = decide(Part::Steal, &paths, &same, &passed());
        assert_eq!(decision["issue"], json!(NOT_SLOWER));
        assert!(
            decision["words"]
                .as_str()
                .is_some_and(|w| w.contains("stays off develop"))
        );
        let slower = run(
            |e| lots(MIDDLE + 1.0, tail_share(e, 1)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        let paths = vec![read_path(&slower, "one-shot")];
        let decision = decide(Part::Retake, &paths, &slower, &passed());
        assert_eq!(decision["issue"], json!(SLOWER));
        assert!(
            decision["words"]
                .as_str()
                .is_some_and(|w| w.contains("one-shot") && w.contains("C3"))
        );
        // Faster is written at issue 1 only.
        let mut busy = run(
            |e| lots(MIDDLE - 1.0, tail_share(e, 1)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        busy[0].not_at_rest.push("the load".to_owned());
        let paths = vec![read_path(&busy, "one-shot")];
        let decision = decide(Part::Grain, &paths, &busy, &passed());
        assert_eq!(decision["issue"], json!(UNDECIDED));
        assert_eq!(decision["head_faster_on"], json!([]));
    }

    /// The launches `launches`, their one path named `to`.
    fn renamed(mut launches: Vec<Launch>, to: &str) -> Vec<Launch> {
        for launch in &mut launches {
            launch.output["result"]["paths"][0]["path"] = json!(to);
        }
        launches
    }

    /// A contrast is not read on a build with a lot refused or a launch not at rest.
    #[test]
    fn a_contrast_is_not_read_past_a_refusal_or_a_busy_launch() {
        let mut launches: Vec<Launch> = (0..EXECUTIONS)
            .flat_map(|e| {
                [
                    two_paths(
                        2 * e,
                        Build::Reference,
                        &lots(MIDDLE, 0.0),
                        &lots(MIDDLE, 0.0),
                    ),
                    two_paths(
                        2 * e + 1,
                        Build::Head,
                        &lots(MIDDLE, 0.0),
                        &lots(MIDDLE, 0.0),
                    ),
                ]
            })
            .collect();
        launches[0].not_at_rest.push("the load".to_owned());
        launches[1].output["result"]["paths"][1]["refused"] = json!({ "lot": 0 });
        let pairs = vec![("inbox-waiting".to_owned(), "inbox-away".to_owned())];
        let read = contrasts(&pairs, &launches);
        for one in &read {
            assert!(one["not_read_because"].is_array(), "{one}");
            assert!(one["p50"].is_null(), "{one}");
        }
        // The launch not at rest is said once for the pair, not once for each path.
        let busy = read
            .iter()
            .find(|one| one["build"] == json!(launches[0].build.name()))
            .and_then(|one| one["not_read_because"].as_array())
            .map_or(0, |why| {
                why.iter()
                    .filter(|w| w.as_str().is_some_and(|w| w.contains("not at rest")))
                    .count()
            });
        assert_eq!(busy, 1);
    }
}
