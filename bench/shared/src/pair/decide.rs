//! The issues of a pair, over the paths read and the launches (docs/design/ordonnanceur.md,
//! amendment 34, point 30 (e), the rule every bench of two builds takes): issue 3 when a launch
//! was not at rest or a path could not be read (a lot refused among them), whatever else; then,
//! for the control itself, issue 3, « control passed » when no path reads a gap beyond the noise,
//! at p50 nor at p99, slower nor faster, or the paths where it fails; then, for a measure, issue 3
//! without a passed control; then issue 2 when the head is slower beyond the noise on a path at
//! least, at p50 or p99; then issue 3 when a gap is below the clock's resolution; issue 1
//! otherwise. The words of issues 1 and 2 are the bench's own ([`Words`]).

use serde_json::{Value, json};

use super::{Control, Frame, Launch};

/// Fixed (format): the issue where the head is not slower beyond the noise on any path.
pub const NOT_SLOWER: u64 = 1;
/// Fixed (format): the issue where the head is slower beyond the noise on a path at least.
pub const SLOWER: u64 = 2;
/// Fixed (format): the issue where the bench does not decide.
pub const UNDECIDED: u64 = 3;

/// The words of an issue, said of the paths given.
pub type Said = Box<dyn Fn(&[String]) -> String>;

/// What a bench says of its own in a decision.
pub struct Words {
    /// The words of issue 2, the head slower on the paths given.
    pub loss: Said,
    /// The words of issue 1, the head faster on the paths given (none: in the noise).
    pub not_slower: Said,
    /// What the decision writes besides, between its control and the paths where the head is
    /// faster.
    pub extra: Vec<(&'static str, Value)>,
}

/// The decision of `frame` over the paths read `paths` and the `launches`, `control` what is
/// known of the control of the session, said in the bench's `words`.
pub fn decide(
    frame: &Frame,
    paths: &[Value],
    launches: &[Launch],
    control: &Control,
    words: &Words,
) -> Value {
    let cite = frame.cite;
    let mut undecided: Vec<String> = launches
        .iter()
        .filter(|l| !l.not_at_rest.is_empty())
        .map(|l| {
            format!(
                "launch {} ({}) not at rest: {}",
                l.rank,
                l.build.name(),
                l.not_at_rest.join("; ")
            )
        })
        .collect();
    let named = |p: &Value| p["path"].as_str().unwrap_or_default().to_owned();
    for path in paths {
        if let Some(why) = path["not_read_because"].as_array() {
            undecided.extend(
                why.iter()
                    .map(|w| format!("{}: {}", named(path), w.as_str().unwrap_or_default())),
            );
        }
    }
    if paths.is_empty() {
        undecided.push("no path was played".to_owned());
    }
    let where_read = |key: &str| -> Vec<String> {
        paths
            .iter()
            .filter(|p| p[key] == json!(true))
            .map(named)
            .collect()
    };
    let (slower, faster, clock) = (
        where_read("head_slower"),
        where_read("head_faster"),
        where_read("below_the_clock"),
    );
    let mut written_control = control.written();
    let (issue, said) = if !undecided.is_empty() {
        if *control == Control::ThisRun {
            written_control["passed"] = json!(false);
        }
        (
            UNDECIDED,
            format!(
                "issue {UNDECIDED}: the bench does not decide ({}); run it again{cite}",
                undecided.join("; ")
            ),
        )
    } else if *control == Control::ThisRun {
        let failed: Vec<String> = slower
            .iter()
            .map(|p| format!("{p} (the head slower)"))
            .chain(faster.iter().map(|p| format!("{p} (the head faster)")))
            .collect();
        written_control["passed"] = json!(failed.is_empty());
        written_control["failed_on"] = json!(failed);
        written_control["below_the_clock_on"] = json!(clock);
        let read = if failed.is_empty() {
            format!(
                "control passed: no path reads a gap beyond the noise; the measure of the session \
                 may follow, its file named by {}",
                frame.control
            )
        } else {
            format!(
                "the control fails on {}: the rule does not hold on this machine today; the \
                 measure is not played (machine at rest again, or {})",
                failed.join(", "),
                frame.steady
            )
        };
        (
            UNDECIDED,
            format!(
                "issue {UNDECIDED}: both builds hold the same crate {}, a control « A against \
                 A », which compares nothing; {read}{cite}",
                frame.crate_name()
            ),
        )
    } else if let Some(because) = control.missing_because() {
        (
            UNDECIDED,
            format!(
                "issue {UNDECIDED}: no passed control « A against A » of this session \
                 ({because}); the measure decides only after one{cite}"
            ),
        )
    } else if !slower.is_empty() {
        (SLOWER, (words.loss)(&slower))
    } else if !clock.is_empty() {
        (
            UNDECIDED,
            format!(
                "issue {UNDECIDED}: below the clock's resolution on {}: the bench does not \
                 decide; run it again with {}{cite}",
                clock.join(", "),
                frame.raise
            ),
        )
    } else {
        (NOT_SLOWER, (words.not_slower)(&faster))
    };
    // Faster beyond the noise is read only at issue 1: elsewhere the paths faster say nothing a
    // reader may act on.
    let faster_written: &[String] = if issue == NOT_SLOWER { &faster } else { &[] };
    let mut decision = json!({
        "issue": issue,
        "words": said,
        "control": written_control,
    });
    for (key, value) in &words.extra {
        decision[*key] = value.clone();
    }
    decision["head_faster_on"] = json!(faster_written);
    decision
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::pair::tests::FRAME;
    use crate::pair::{Build, TickRule, read_path};

    /// Fixed (test): the launches of each build.
    const EXECUTIONS: u64 = 10;

    /// The launches of both builds, `head` and `reference` the middle of their lots, which
    /// spread over ten levels and move from one launch to the next.
    fn run(head: f64, reference: f64) -> Vec<Launch> {
        let lots = |around: f64, e: u64| -> Vec<f64> {
            (0..100)
                .map(|i| around + f64::from(i % 10) + e as f64)
                .collect()
        };
        let launch = |rank, build, values: Vec<f64>| Launch {
            rank,
            build,
            output: json!({ "result": { "paths": [{
                "path": "p", "units_per_lot": 1, "resolution_ns": 1.0, "values": values,
                "refused": null,
            }]}}),
            not_at_rest: Vec::new(),
        };
        (0..EXECUTIONS)
            .flat_map(|e| {
                [
                    launch(2 * e, Build::Reference, lots(reference, e)),
                    launch(2 * e + 1, Build::Head, lots(head, e)),
                ]
            })
            .collect()
    }

    fn issue(launches: &[Launch], control: &Control) -> Value {
        let paths = [read_path(launches, "p", TickRule::DividedByUnits)];
        let words = Words {
            loss: Box::new(|_| "loss".to_owned()),
            not_slower: Box::new(|_| "kept".to_owned()),
            extra: vec![("part", json!("x"))],
        };
        decide(&FRAME, &paths, launches, control, &words)
    }

    fn passed() -> Control {
        Control::Passed {
            file: "f".to_owned(),
            kept: Value::Null,
        }
    }

    /// Issue 1 in the noise or faster, 2 slower, 3 without a control or for the control itself;
    /// the bench's words and fields where they stand.
    #[test]
    fn the_issues_follow_the_rule() {
        let same = issue(&run(100.0, 100.0), &passed());
        assert_eq!(same["issue"], json!(NOT_SLOWER), "{same}");
        assert_eq!(same["words"], json!("kept"));
        let keys: Vec<&String> = same
            .as_object()
            .map(|o| o.keys().collect())
            .unwrap_or_default();
        assert_eq!(
            keys,
            ["issue", "words", "control", "part", "head_faster_on"]
        );
        let faster = issue(&run(50.0, 100.0), &passed());
        assert_eq!(faster["head_faster_on"], json!(["p"]));
        let slower = issue(&run(150.0, 100.0), &passed());
        assert_eq!(slower["issue"], json!(SLOWER));
        let unset = issue(&run(150.0, 100.0), &Control::unset(&FRAME));
        assert_eq!(unset["issue"], json!(UNDECIDED));
        let control = issue(&run(100.0, 100.0), &Control::ThisRun);
        assert_eq!(control["issue"], json!(UNDECIDED));
        assert_eq!(control["control"]["passed"], json!(true));
        assert!(
            control["words"]
                .as_str()
                .is_some_and(|w| w.contains("same crate t3dd_tasks"))
        );
    }
}
