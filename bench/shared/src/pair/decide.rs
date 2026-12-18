//! The issues of a pair, over the paths read and the launches (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/,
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

/// The words of issue 2 of a bench that cites no point of its design, the head slower on
/// `slower`.
fn plain_loss(slower: &[String]) -> String {
    format!(
        "issue {SLOWER}: the head is slower beyond the noise on {}: a loss (DEC-080); the change \
         is not kept as it is: the head is read again, and the bench run again",
        slower.join(", ")
    )
}

/// The words of issue 1 of a bench that cites no point of its design, the head faster on
/// `faster`.
fn plain_not_slower(faster: &[String]) -> String {
    if faster.is_empty() {
        format!(
            "issue {NOT_SLOWER}: the head is neither slower nor faster beyond the noise on any \
             path, at p50 nor at p99: no gain measured on this machine"
        )
    } else {
        format!(
            "issue {NOT_SLOWER}: the head is not slower beyond the noise on any path, at p50 nor \
             at p99, and faster beyond it on {}: a gain measured on this machine",
            faster.join(", ")
        )
    }
}

impl Words {
    /// The words of the issues 1 and 2 of a bench that cites no point of its design, nothing
    /// besides: written once for `bench/gpu-plan` and `bench/gpu-encodage-copies`.
    pub fn plain() -> Words {
        Words {
            loss: Box::new(plain_loss),
            not_slower: Box::new(plain_not_slower),
            extra: Vec::new(),
        }
    }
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
                "issue {UNDECIDED}: both builds hold the same {}, a control « A against \
                 A », which compares nothing; {read}{cite}",
                frame.crates_said()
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
pub(crate) mod tests {
    use super::*;
    use crate::pair::test_support::{MIDDLE, MOST_TAIL, launch, lots, passed, run, tail_share};
    use crate::pair::tests::FRAME;
    use crate::pair::{Build, TickRule, read_path};

    /// Words of the tests, the issue first: the frame says the rest.
    pub(crate) fn words() -> Words {
        Words {
            loss: Box::new(|slower| format!("issue {SLOWER}: slower on {}", slower.join(", "))),
            not_slower: Box::new(|faster| {
                format!("issue {NOT_SLOWER}: faster on {}", faster.join(", "))
            }),
            extra: Vec::new(),
        }
    }

    pub(crate) fn decision(launches: &[Launch], control: &Control) -> Value {
        let paths = vec![read_path(launches, "one-shot", TickRule::DividedByUnits)];
        decide(&FRAME, &paths, launches, control, &words())
    }

    pub(crate) fn decided(launches: &[Launch]) -> u64 {
        decision(launches, &passed())["issue"].as_u64().unwrap_or(0)
    }

    /// The words of a bench that cites no point (`Words::plain`): issue 1 says no gain, or where
    /// the head is faster; issue 2 says the loss and DEC-080.
    #[test]
    fn the_plain_words_say_each_issue() {
        let plain = |launches: &[Launch]| {
            let paths = vec![read_path(launches, "one-shot", TickRule::DividedByUnits)];
            decide(&FRAME, &paths, launches, &passed(), &Words::plain())
        };
        let same = run(
            |e| lots(MIDDLE, tail_share(e, 0)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        let decision = plain(&same);
        assert_eq!(decision["issue"], json!(NOT_SLOWER), "{decision}");
        assert!(
            decision["words"]
                .as_str()
                .is_some_and(|w| w.contains("no gain measured")),
            "{decision}"
        );
        let faster = run(
            |e| lots(MIDDLE, tail_share(e, 0)),
            |e| lots(MIDDLE + 1.0, tail_share(e, 0)),
        );
        let decision = plain(&faster);
        assert_eq!(decision["issue"], json!(NOT_SLOWER), "{decision}");
        assert!(
            decision["words"]
                .as_str()
                .is_some_and(|w| w.contains("faster beyond it on one-shot")),
            "{decision}"
        );
        let slower = run(
            |e| lots(MIDDLE + 1.0, tail_share(e, 0)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        let decision = plain(&slower);
        assert_eq!(decision["issue"], json!(SLOWER), "{decision}");
        assert!(
            decision["words"]
                .as_str()
                .is_some_and(|w| w.contains("DEC-080")),
            "{decision}"
        );
    }

    /// The words of a control name the crate of the frame; the bench's fields stand between
    /// `control` and `head_faster_on`.
    #[test]
    fn the_frame_and_the_bench_say_their_part() {
        let same = run(
            |e| lots(MIDDLE, tail_share(e, 0)),
            |e| lots(MIDDLE, tail_share(e, 0)),
        );
        let control = decision(&same, &Control::ThisRun);
        let crate_named = format!("same {}", FRAME.crates_said());
        assert!(
            control["words"]
                .as_str()
                .is_some_and(|w| w.contains(&crate_named)),
            "{control}"
        );
        let paths = vec![read_path(&same, "one-shot", TickRule::DividedByUnits)];
        let words = Words {
            extra: vec![("part", json!("fire")), ("shape", json!("kept"))],
            ..words()
        };
        let decided = decide(&FRAME, &paths, &same, &passed(), &words);
        let keys: Vec<&String> = decided
            .as_object()
            .map(|o| o.keys().collect())
            .unwrap_or_default();
        assert_eq!(
            keys,
            [
                "issue",
                "words",
                "control",
                "part",
                "shape",
                "head_faster_on"
            ]
        );
        assert_eq!(decided["part"], json!("fire"));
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
        let path = read_path(&launches, "one-shot", TickRule::DividedByUnits);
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
        let path = read_path(&launches, "one-shot", TickRule::DividedByUnits);
        assert_eq!(path["p50"]["head_slower"], json!(false), "{path}");
        assert_eq!(path["p99"]["head_slower"], json!(true), "{path}");
        assert_eq!(decided(&launches), SLOWER);
    }

    /// The same crates on both sides (every crate of the frame) are the control: the same values
    /// pass it, issue 3; the tail of one side lengthened fails it on the path, named, issue 3,
    /// never 2.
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
        let path = read_path(&launches, "one-shot", TickRule::DividedByUnits);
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
        let path = read_path(&launches, "one-shot", TickRule::DividedByUnits);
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
        let path = read_path(&launches, "one-shot", TickRule::DividedByUnits);
        assert_eq!(path["below_the_clock"], json!(true));
    }

    /// A path read no finer than a sweep (`steal`) is judged at its resolution, not at the step
    /// of the clock: a gap that passes the step divided by N stays under the sweep divided by N.
    #[test]
    fn a_path_is_judged_at_its_own_resolution() {
        // 1 ns a unit apart, both ranges zero: read beyond the noise at the step of the clock.
        let at_the_clock = run(|_| vec![31.0; 100], |_| vec![30.0; 100]);
        assert_eq!(
            read_path(&at_the_clock, "one-shot", TickRule::DividedByUnits)["head_slower"],
            json!(true)
        );
        // Read within 1 ms a lot of 1 000 units: 1 000 ns a unit; the same gap is below it.
        let mut swept = at_the_clock;
        for launch in &mut swept {
            launch.output["result"]["paths"][0]["resolution_ns"] = json!(1e6);
        }
        let path = read_path(&swept, "one-shot", TickRule::DividedByUnits);
        assert_eq!(path["below_the_clock"], json!(true), "{path}");
        assert_eq!(path["resolution_ns"], json!(1e6));
    }
}
