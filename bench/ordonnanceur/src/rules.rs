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
use bench_runner::pair::reading::SUMMARY;
use bench_runner::pair::{self, Build, Launch, Side, TickRule, Words, blocked_on};
use bench_runner::{Gap, noise_gap, noise_threshold};
use serde_json::{Value, json};

pub use bench_runner::pair::{Control, NOT_SLOWER, SLOWER};

use crate::copies::FRAME;
use crate::parts::Part;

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

/// The reading of one path over every launch: a lot's value is one reading divided by its units
/// N, so its step is the resolution of the path divided by N.
pub fn read_path(launches: &[Launch], path: &str) -> Value {
    pair::read_path(launches, path, TickRule::DividedByUnits)
}

/// The rule of point 30 (e) over the paths read and the launches (`bench_runner::pair::decide`),
/// said in the words of the part `part`, which the decision names.
pub fn decide(part: Part, paths: &[Value], launches: &[Launch], control: &Control) -> Value {
    let words = Words {
        loss: &|slower| loss_words(part, slower),
        not_slower: &|faster| not_slower_words(part, faster),
        extra: vec![("part", json!(part.name()))],
    };
    pair::decide(&FRAME, paths, launches, control, &words)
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
                blocked_on(launches, first, &[build], true, TickRule::DividedByUnits),
                blocked_on(launches, second, &[build], false, TickRule::DividedByUnits),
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
                    let at = |x: (f64, f64), y: (f64, f64)| {
                        let gap = noise_gap(x, y, Some(tick));
                        json!({
                            "first_ns": x.0,
                            "first_iqr_ns": x.1,
                            "second_ns": y.0,
                            "second_iqr_ns": y.1,
                            "threshold_ns": noise_threshold(x.1, y.1),
                            "tick_ns": tick,
                            "verdict": gap.words("the first is faster", "the first is slower"),
                            "first_slower": gap == Gap::SecondLower,
                            "first_faster": gap == Gap::FirstLower,
                            "below_the_clock": gap == Gap::BelowTheClock,
                        })
                    };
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
    use crate::settings::{CONTROL, HEAD, REFERENCE};
    use bench_runner::hide_personal;
    use bench_runner::pair::{Measure, Summary, UNDECIDED};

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

    fn decision(launches: &[Launch], control: &Control) -> Value {
        let paths = vec![read_path(launches, "one-shot")];
        decide(Part::Fire, &paths, launches, control)
    }

    fn decided(launches: &[Launch]) -> u64 {
        decision(launches, &passed())["issue"].as_u64().unwrap_or(0)
    }

    /// Both builds drawn from the same rule: the middle of the lots equal, and in each execution
    /// 1 % of the lots lengthened by a share from 0 to 2 %, different from one execution to the
    /// next and between the builds. The tail's noise is read from the tail: issue 1.
    #[test]
    fn a_tail_noise_shared_by_both_builds_is_not_a_loss() {
        let launches = run(
            |e| lots(MIDDLE, tail_share(e, 1)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        let path = read_path(&launches, "one-shot");
        assert_eq!(path["p50"]["verdict"], json!("in the noise"), "{path}");
        assert_eq!(path["p99"]["verdict"], json!("in the noise"), "{path}");
        assert_eq!(
            path["head"]["p99_of_each_execution_ns"]
                .as_array()
                .map(Vec::len),
            Some(10)
        );
        assert_eq!(decided(&launches), NOT_SLOWER);
    }

    /// The middle equal; in each execution of the head, the tail lengthened by far more than the
    /// factor of the noise times the interquartile range of the 99th percentiles: issue 2.
    #[test]
    fn a_head_slower_at_p99_only_is_issue_2() {
        let launches = run(
            |e| lots(MIDDLE, tail_share(e, 0) + MOST_TAIL * 5.0),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        let path = read_path(&launches, "one-shot");
        assert_eq!(path["p50"]["head_slower"], json!(false), "{path}");
        assert_eq!(path["p99"]["head_slower"], json!(true), "{path}");
        assert_eq!(decided(&launches), SLOWER);
    }

    /// The same crate on both sides is the control: the same values pass it, issue 3; the tail
    /// of one side lengthened fails it on the path, named, issue 3, never 2.
    #[test]
    fn a_control_of_the_noise_tells_whether_the_rule_holds() {
        let same = run(
            |e| lots(MIDDLE, tail_share(e, 0)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        let held = decision(&same, &Control::ThisRun);
        assert_eq!(held["issue"], json!(UNDECIDED), "{held}");
        assert_eq!(held["control"]["passed"], json!(true), "{held}");
        let longer = run(
            |e| lots(MIDDLE, tail_share(e, 0) + MOST_TAIL * 5.0),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        let failed = decision(&longer, &Control::ThisRun);
        assert_eq!(failed["issue"], json!(UNDECIDED), "{failed}");
        assert_eq!(failed["control"]["passed"], json!(false), "{failed}");
        assert_eq!(
            failed["control"]["failed_on"],
            json!(["one-shot (the head slower)"])
        );
    }

    /// The settings of a measure by variable, its reference `reference`.
    fn measure(reference: &str) -> Value {
        json!({
            HEAD: "h",
            REFERENCE: reference,
            CONTROL: "control.json",
            "T3DD_ORDONNANCEUR_LOTS": 500,
        })
    }

    /// Fixed (test): the commit of the bench of the measure.
    const BENCH_COMMIT: &str = "b";
    /// Fixed (test): the start of the measure.
    const NOW: &str = "2026-12-03T10:00:00Z";

    /// The settings of the machine side, the same for the measure and its control.
    fn machine() -> Value {
        json!({ "noise_iqr_permille": 2000 })
    }

    /// The machine the measure runs on, as `machine_facts` reads it.
    fn facts() -> Value {
        json!({ "model": "Mac14,6", "chip": "Apple M2 Max", "os": { "version": "27.0" } })
    }

    /// `envelope` of a control judged against the measure of reference `r` run at the commit of
    /// the bench `commit` on `facts`.
    fn judged_at(envelope: &Value, commit: &str, facts: &Value) -> Control {
        let (settings, machine) = (measure("r"), machine());
        let measure = Measure {
            commit,
            settings: &settings,
            machine: &machine,
            machine_facts: facts,
            now: NOW,
        };
        Control::judged(&FRAME, "control.json", envelope, &measure)
    }

    /// `envelope` of a control judged against the measure of reference `r` run on `facts`.
    fn judged_on(envelope: &Value, facts: &Value) -> Control {
        judged_at(envelope, BENCH_COMMIT, facts)
    }

    /// `envelope` of a control judged against the measure of reference `r`, on its machine.
    fn judged(envelope: &Value) -> Control {
        judged_on(envelope, &facts())
    }

    /// Whether the control `envelope` lets the net loss decide: issue 2 when it serves, 3 when
    /// it does not.
    fn issue_after(envelope: &Value) -> Value {
        let control = judged(envelope);
        decision(&loss(), &control)["issue"].clone()
    }

    /// The net loss the measures of these tests read: issue 2 when a control serves.
    fn loss() -> Vec<Launch> {
        run(
            |e| lots(MIDDLE + 1.0, tail_share(e, 0)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        )
    }

    /// The result of a control of the head `head`, passed or not, of the day `date`, at the
    /// commit of the bench of the measure.
    fn control_file(head: &str, passed: bool, date: &str) -> Value {
        json!({
            "bench": "ordonnanceur",
            "commit": BENCH_COMMIT,
            "integrity_problems": [],
            "machine_at_rest": true,
            "date_utc": date,
            "settings": machine(),
            "machine": facts(),
            "bench_settings": { "settings_by_variable": {
                HEAD: head,
                REFERENCE: head,
                CONTROL: Value::Null,
                "T3DD_ORDONNANCEUR_LOTS": 500,
            }},
            "result": {
                "decision": { "control": { "passed": passed }, "words": "" },
                "paths": [{
                    "path": "one-shot",
                    "p50": { "verdict": "in the noise" },
                    "p99": { "verdict": "in the noise" },
                    "head": {},
                }],
            },
        })
    }

    /// A net loss decides nothing without a passed control of the same head and settings, the
    /// reference set aside: issue 3; after one, issue 2.
    #[test]
    fn a_measure_without_a_passed_control_does_not_decide() {
        let loss = loss();
        assert_eq!(
            decision(&loss, &Control::unset(&FRAME))["issue"],
            json!(UNDECIDED)
        );
        let failed = judged(&control_file("h", false, "2026-12-03T08:00:00Z"));
        assert_eq!(decision(&loss, &failed)["issue"], json!(UNDECIDED));
        let other_head = judged(&control_file("g", true, "2026-12-03T08:00:00Z"));
        assert_eq!(decision(&loss, &other_head)["issue"], json!(UNDECIDED));
        let other_day = judged(&control_file("h", true, "2026-12-02T23:00:00Z"));
        assert_eq!(decision(&loss, &other_day)["issue"], json!(UNDECIDED));
        let good = judged(&control_file("h", true, "2026-12-03T08:00:00Z"));
        assert!(matches!(good, Control::Passed { .. }), "{good:?}");
        let decided = decision(&loss, &good);
        assert_eq!(decided["issue"], json!(SLOWER), "{decided}");
    }

    /// Why a control is missing is said once: the variable unset named once in the decision;
    /// a file without settings by variable gives one reason, not one per setting.
    #[test]
    fn a_missing_control_is_said_once() {
        let words = decision(&loss(), &Control::unset(&FRAME))["words"].to_string();
        assert_eq!(
            words.matches("T3DD_ORDONNANCEUR_CONTROL").count(),
            1,
            "{words}"
        );
        let mut bare = control_file("h", true, "2026-12-03T08:00:00Z");
        bare["bench_settings"] = json!({});
        let Control::Missing { why, .. } = judged(&bare) else {
            panic!("a control without settings by variable served");
        };
        assert_eq!(why, ["it writes no settings by variable"]);
    }

    /// A measure's result holds what its control said, not only the name of a file that goes
    /// with the raw folder: the control's date, commit, decision and readings by path.
    #[test]
    fn a_measure_keeps_its_control_whole() {
        let date = "2026-12-03T08:00:00Z";
        let good = judged(&control_file("h", true, date));
        let written = decision(&loss(), &good)["control"].clone();
        assert_eq!(written["accepted"], json!(true), "{written}");
        let kept = &written["control"];
        assert_eq!(kept["date_utc"], json!(date), "{written}");
        assert_eq!(kept["commit"], json!(BENCH_COMMIT));
        assert_eq!(kept["decision"]["control"]["passed"], json!(true));
        assert_eq!(
            kept["paths"],
            json!([{
                "path": "one-shot",
                "p50": { "verdict": "in the noise" },
                "p99": { "verdict": "in the noise" },
            }])
        );
    }

    /// A control that ran at another commit of the bench checked another rule: it does not
    /// serve, issue 3.
    #[test]
    fn a_control_of_another_commit_of_the_bench_does_not_serve() {
        let mut other = control_file("h", true, "2026-12-03T08:00:00Z");
        other["commit"] = json!("a");
        let control = judged(&other);
        assert_eq!(
            decision(&loss(), &control)["issue"],
            json!(UNDECIDED),
            "{control:?}"
        );
    }

    /// A good control with `field` (a path of keys) set to `value`.
    fn control_with(field: &[&str], value: Value) -> Value {
        let mut control = control_file("h", true, "2026-12-03T08:00:00Z");
        let mut at = &mut control;
        for key in field {
            at = &mut at[*key];
        }
        *at = value;
        control
    }

    /// (3) The result of another bench has neither this rule nor these paths: it does not
    /// serve, issue 3.
    #[test]
    fn a_result_of_another_bench_does_not_serve() {
        let other = control_with(&["bench"], json!("prep-ordonnanceur"));
        assert_eq!(issue_after(&other), json!(UNDECIDED));
    }

    /// (7) A control whose run the machine side says was not at rest decides nothing, even
    /// « passed »: issue 3.
    #[test]
    fn a_control_not_at_rest_does_not_serve() {
        let busy = control_with(&["machine_at_rest"], json!(false));
        assert_eq!(issue_after(&busy), json!(UNDECIDED));
    }

    /// (9) A run whose reference is another commit than its head is not a control for a
    /// measure, even with the measure's head: issue 3.
    #[test]
    fn a_control_whose_reference_is_not_its_head_does_not_serve() {
        let other = control_with(
            &["bench_settings", "settings_by_variable", REFERENCE],
            json!("r"),
        );
        assert_eq!(issue_after(&other), json!(UNDECIDED));
    }

    /// (10) A control at another setting than the measure's, the head the same, checked another
    /// rule: issue 3.
    #[test]
    fn a_control_at_another_setting_does_not_serve() {
        let other = control_with(
            &[
                "bench_settings",
                "settings_by_variable",
                "T3DD_ORDONNANCEUR_LOTS",
            ],
            json!(400),
        );
        assert_eq!(issue_after(&other), json!(UNDECIDED));
    }

    /// (11) A control at other settings of the machine side (a wider noise factor) checked
    /// another rule: issue 3.
    #[test]
    fn a_control_at_other_machine_side_settings_does_not_serve() {
        let wider = control_with(&["settings", "noise_iqr_permille"], json!(3000));
        assert_eq!(issue_after(&wider), json!(UNDECIDED));
    }

    /// (13) A control that ran on another machine proves the rule holds there, not here: it
    /// does not serve, issue 3.
    #[test]
    fn a_control_of_another_machine_does_not_serve() {
        let good = control_file("h", true, "2026-12-03T08:00:00Z");
        assert_eq!(issue_after(&good), json!(SLOWER));
        let mut other = good.clone();
        other["machine"]["chip"] = json!("Apple M4 Pro");
        assert_eq!(issue_after(&other), json!(UNDECIDED));
    }

    /// (13) The machine the measure reads in clear is compared under the mask the control's
    /// envelope was written with: a value that holds the home folder serves, masked on one side
    /// and in clear on the other.
    #[test]
    fn the_machine_is_compared_under_the_mask_of_the_result() {
        let Ok(home) = std::env::var("HOME") else {
            panic!("HOME is not set: the mask of the result cannot be tried");
        };
        let mut here = facts();
        here["model"] = json!(format!("{home}/Mac14,6"));
        let mut control = control_file("h", true, "2026-12-03T08:00:00Z");
        control["machine"] = serde_json::from_str(&hide_personal(&here.to_string()))
            .unwrap_or_else(|e| panic!("{e}"));
        assert_ne!(control["machine"], here, "the mask hid nothing");
        let judged = judged_on(&control, &here);
        assert_eq!(
            decision(&loss(), &judged)["issue"],
            json!(SLOWER),
            "{judged:?}"
        );
    }

    /// (3), (4), (12) A user's name made of hexadecimal letters stands in a commit: the envelope
    /// of the control writes that commit masked, the measure reads it in clear; compared under
    /// the same mask, the control of the same commit serves.
    #[test]
    fn a_commit_that_holds_the_user_s_name_is_compared_under_the_mask() {
        let Ok(user) = std::env::var("USER") else {
            panic!("USER is not set: the mask of the result cannot be tried");
        };
        let commit = format!("0a{user}f1");
        let mut control = control_file("h", true, "2026-12-03T08:00:00Z");
        control["commit"] = json!(hide_personal(&commit));
        assert_ne!(control["commit"], json!(commit), "the mask hid nothing");
        let judged = judged_at(&control, &commit, &facts());
        assert_eq!(
            decision(&loss(), &judged)["issue"],
            json!(SLOWER),
            "{judged:?}"
        );
    }

    /// A control the machine side set aside (`failed.json`: the commit or the tree changed
    /// during its run) decides nothing, even passed and at rest: issue 3.
    #[test]
    fn a_control_set_aside_by_the_machine_side_does_not_serve() {
        let mut set_aside = control_file("h", true, "2026-12-03T08:00:00Z");
        set_aside["integrity_problems"] = json!(["the working tree changed during the run"]);
        let control = judged(&set_aside);
        assert_eq!(
            decision(&loss(), &control)["issue"],
            json!(UNDECIDED),
            "{control:?}"
        );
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

    #[test]
    fn a_summary_reads_its_values_sorted() {
        let s = Summary::of(&[5.0, 1.0, 3.0, 2.0, 4.0]);
        assert_eq!((s.p50, s.iqr, s.count), (3.0, 2.0, 5));
        assert_eq!((s.min, s.max), (1.0, 5.0));
        // None: every figure but the count written `null`, never 0.
        let written = Summary::of(&[]).written();
        assert_eq!(written["count"], json!(0));
        for figure in ["p50_ns", "p99_ns", "iqr_ns", "min_ns", "max_ns"] {
            assert_eq!(written[figure], json!(null), "{figure}");
        }
    }

    /// The same values on both sides: in the noise, issue 1.
    #[test]
    fn the_same_figures_on_both_sides_are_issue_1() {
        let launches = run(
            |e| lots(MIDDLE, tail_share(e, 0)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        assert_eq!(decided(&launches), NOT_SLOWER);
    }

    /// The head faster beyond the noise: issue 1 too.
    #[test]
    fn a_faster_head_is_issue_1() {
        let launches = run(
            |e| lots(MIDDLE, tail_share(e, 0)),
            |e| lots(MIDDLE + 1.0, tail_share(e, 0)),
        );
        let path = read_path(&launches, "one-shot");
        assert_eq!(path["p50"]["verdict"], json!("the head is faster"));
        assert_eq!(decided(&launches), NOT_SLOWER);
    }

    /// The head slower beyond the noise in the middle: issue 2.
    #[test]
    fn a_slower_head_is_issue_2() {
        let launches = run(
            |e| lots(MIDDLE + 1.0, tail_share(e, 0)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        assert_eq!(decided(&launches), SLOWER);
        let path = read_path(&launches, "one-shot");
        assert_eq!(path["p50"]["verdict"], json!("the head is slower"));
    }

    /// A lot refused, or a launch not at rest, decides nothing, even beside a loss: issue 3.
    #[test]
    fn a_lot_refused_or_a_launch_not_at_rest_is_issue_3() {
        let mut refused = run(
            |e| lots(MIDDLE + 1.0, tail_share(e, 0)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        refused.push(launch(99, Build::Head, &lots(MIDDLE, 0.0), true));
        assert_eq!(decided(&refused), UNDECIDED);
        let mut busy = run(
            |e| lots(MIDDLE + 1.0, tail_share(e, 0)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        busy[0].not_at_rest.push("the load".to_owned());
        assert_eq!(decided(&busy), UNDECIDED);
        assert_eq!(
            decided(&[launch(0, Build::Head, &lots(MIDDLE, 0.0), false)]),
            UNDECIDED
        );
    }

    /// Both ranges zero and the values under 1.5 steps of N apart: below the clock, issue 3.
    #[test]
    fn a_gap_below_the_clock_is_issue_3() {
        let launches = run(|_| vec![30.05; 100], |_| vec![30.0; 100]);
        // 41.67 ns over 1 000 fires: 0.042 ns a step; 0.05 is under 1.5 steps.
        assert_eq!(decided(&launches), UNDECIDED);
        let path = read_path(&launches, "one-shot");
        assert_eq!(path["below_the_clock"], json!(true));
    }

    /// A path read no finer than a sweep (`steal`) is judged at its resolution, not at the step
    /// of the clock: a gap that passes the step divided by N stays under the sweep divided by N.
    #[test]
    fn a_path_is_judged_at_its_own_resolution() {
        // 1 ns a unit apart, both ranges zero: read beyond the noise at the step of the clock.
        let at_the_clock = run(|_| vec![31.0; 100], |_| vec![30.0; 100]);
        assert_eq!(
            read_path(&at_the_clock, "one-shot")["head_slower"],
            json!(true)
        );
        // Read within 1 ms a lot of 1 000 units: 1 000 ns a unit; the same gap is below it.
        let mut swept = at_the_clock;
        for launch in &mut swept {
            launch.output["result"]["paths"][0]["resolution_ns"] = json!(1e6);
        }
        let path = read_path(&swept, "one-shot");
        assert_eq!(path["below_the_clock"], json!(true), "{path}");
        assert_eq!(path["resolution_ns"], json!(1e6));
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
