//! The reading of the launches, and the rule that decides on the figures (README.md of the bench,
//! « La règle qui décide »): the frame of two builds of `bench_runner::pair` — at p50 the median
//! of every lot kept, at p99 the median of the 99th percentiles of the launches, each with the
//! interquartile range of the quantity compared, the noise rule of bench/shared (DEC-103), the
//! control « A against A » and the issues 1 to 3. What is this bench's own: the step of a path,
//! the step of the clock times the readings of the clock one image's value sums (one for a plan,
//! the calls of the parts for the parts), since each reading is read to one step; the words of its
//! issues; the fields a launch writes; the text of its rule.

use bench_runner::noise_rule_text_with_the_clock;
use bench_runner::pair::reading::SUMMARY;
use bench_runner::pair::{NOT_SLOWER, SLOWER, TickRule, Words};

/// What each launch writes of each of its paths, in this order, the summary of its values where
/// [`SUMMARY`] stands.
pub const LAUNCH_FIELDS: &[&str] = &[
    "units_per_lot",
    "resolution_ns",
    "readings_per_unit",
    "participants_seen",
    SUMMARY,
    "refused",
    "table",
    "scheduler_config",
];

/// How the step of a path is read: a value sums `readings_per_unit` readings of the clock, so
/// its step is the resolution of the path times them.
pub const RULE: TickRule = TickRule::TimesReadings;

/// The words of issue 2, the head slower on `slower`.
fn loss_words(slower: &[String]) -> String {
    format!(
        "issue {SLOWER}: the head is slower beyond the noise on {}: a loss (DEC-080); the change \
         is not kept as it is: the head is read again, and the bench run again",
        slower.join(", ")
    )
}

/// The words of issue 1, the head faster on `faster`.
fn not_slower_words(faster: &[String]) -> String {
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

/// The words of this bench's issues.
pub fn words() -> Words {
    Words {
        loss: Box::new(loss_words),
        not_slower: Box::new(not_slower_words),
        extra: Vec::new(),
    }
}

/// The rule as the result writes it: the common text, then what is this bench's own.
pub fn noise_rule() -> String {
    format!(
        "{}; the step given is the resolution of the value of one image: the largest step of \
         the clock the launches wrote, times the readings of the clock that value sums (one for \
         a plan, the calls of the parts of an image for the parts); the head is first, the \
         reference second; at p50, the median of all the values of a build with their \
         interquartile range; at p99, the median of the 99th percentiles of the executions of a \
         build, each from its own lots, with the interquartile range of those percentiles; no \
         relative threshold (DEC-130)",
        noise_rule_text_with_the_clock()
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::copies::FRAME;
    use crate::settings::{HEAD, REFERENCE};
    use bench_runner::pair::{self, Build, Control, Launch, Measure, UNDECIDED};
    use serde_json::{Value, json};

    /// The reading of one path over every launch, by the rule of this bench.
    fn read_path(launches: &[Launch], path: &str) -> Value {
        pair::read_path(launches, path, RULE)
    }

    /// The decision over the paths read and the launches, in this bench's words.
    fn decide(paths: &[Value], launches: &[Launch], control: &Control) -> Value {
        pair::decide(&FRAME, paths, launches, control, &words())
    }

    /// Fixed (test): the step of the clock of the machine of the moment, 24 MHz.
    const STEP: f64 = 41.67;
    /// Fixed (test): the images of a lot.
    const IMAGES: u64 = 16;
    /// Fixed (test): the launches of each build.
    const EXECUTIONS: u64 = 10;
    /// Fixed (test): the middle of the lots, in ns per plan.
    const MIDDLE: f64 = 1000.0;
    /// Fixed (test): the step between the ten levels of the middle of the lots.
    const LEVEL: f64 = 0.5;
    /// Fixed (test): the path of the tests.
    const PATH: &str = "kept-plan";

    /// A launch of `build` that played `PATH` with `values`, refused or not.
    fn launch(rank: u64, build: Build, values: &[f64], refused: bool) -> Launch {
        Launch {
            rank,
            build,
            output: json!({ "result": {
                "clock_step_ns": STEP,
                "paths": [{
                    "path": PATH,
                    "units_per_lot": IMAGES,
                    "resolution_ns": STEP,
                    "readings_per_unit": 1,
                    "values": values,
                    "refused": if refused { json!({ "lot": 0, "image": 0, "why": "test" }) } else { Value::Null },
                    "table": {},
                    "scheduler_config": "test",
                }],
            }}),
            not_at_rest: Vec::new(),
        }
    }

    /// The 100 lots of the launch `e` of a build: the middle at `around`, on ten levels, moved
    /// by `e` levels, so that the 99th percentiles of the launches spread too.
    fn lots(around: f64, e: u64) -> Vec<f64> {
        (0..100)
            .map(|i| around + LEVEL * (f64::from(i % 10) + e as f64))
            .collect()
    }

    /// The launches of both builds in turn, `EXECUTIONS` of each.
    fn run(head: f64, reference: f64) -> Vec<Launch> {
        let mut launches = Vec::new();
        for e in 0..EXECUTIONS {
            launches.push(launch(2 * e, Build::Reference, &lots(reference, e), false));
            launches.push(launch(2 * e + 1, Build::Head, &lots(head, e), false));
        }
        launches
    }

    fn passed() -> Control {
        Control::Passed {
            file: "control.json".to_owned(),
            kept: json!({}),
        }
    }

    fn decided(launches: &[Launch], control: &Control) -> Value {
        let paths = vec![read_path(launches, PATH)];
        decide(&paths, launches, control)
    }

    #[test]
    fn the_same_figures_on_both_sides_are_issue_1() {
        let launches = run(MIDDLE, MIDDLE);
        let decision = decided(&launches, &passed());
        assert_eq!(decision["issue"], json!(NOT_SLOWER), "{decision}");
        assert_eq!(decision["head_faster_on"], json!([]));
        assert!(
            decision["words"]
                .as_str()
                .is_some_and(|w| w.contains("no gain measured"))
        );
    }

    #[test]
    fn a_faster_head_is_issue_1_and_says_where() {
        let launches = run(MIDDLE - 100.0, MIDDLE);
        let decision = decided(&launches, &passed());
        assert_eq!(decision["issue"], json!(NOT_SLOWER), "{decision}");
        assert_eq!(decision["head_faster_on"], json!([PATH]));
    }

    #[test]
    fn a_slower_head_is_issue_2() {
        let launches = run(MIDDLE + 100.0, MIDDLE);
        let decision = decided(&launches, &passed());
        assert_eq!(decision["issue"], json!(SLOWER));
        assert!(
            decision["words"]
                .as_str()
                .is_some_and(|w| w.contains("DEC-080"))
        );
    }

    #[test]
    fn a_measure_without_a_passed_control_does_not_decide() {
        let launches = run(MIDDLE + 100.0, MIDDLE);
        let decision = decided(&launches, &Control::unset(&FRAME));
        assert_eq!(decision["issue"], json!(UNDECIDED));
        assert!(
            decision["words"]
                .as_str()
                .is_some_and(|w| w.contains("T3DD_GPU_PLAN_CONTROL"))
        );
    }

    #[test]
    fn a_control_of_the_noise_tells_whether_the_rule_holds() {
        let same = run(MIDDLE, MIDDLE);
        let decision = decided(&same, &Control::ThisRun);
        assert_eq!(decision["issue"], json!(UNDECIDED));
        assert_eq!(decision["control"]["passed"], json!(true), "{decision}");
        assert!(
            decision["words"]
                .as_str()
                .is_some_and(|w| w.contains("same crate t3dd_gpu"))
        );
        let apart = run(MIDDLE - 100.0, MIDDLE);
        let decision = decided(&apart, &Control::ThisRun);
        assert_eq!(decision["control"]["passed"], json!(false));
        assert_eq!(
            decision["control"]["failed_on"],
            json!([format!("{PATH} (the head faster)")])
        );
    }

    #[test]
    fn a_lot_refused_or_a_launch_not_at_rest_is_issue_3() {
        let mut refused = run(MIDDLE - 100.0, MIDDLE);
        refused.push(launch(99, Build::Head, &lots(MIDDLE, 0), true));
        assert_eq!(decided(&refused, &passed())["issue"], json!(UNDECIDED));
        let mut busy = run(MIDDLE - 100.0, MIDDLE);
        if let Some(first) = busy.first_mut() {
            first.not_at_rest = vec!["load".to_owned()];
        }
        assert_eq!(decided(&busy, &passed())["issue"], json!(UNDECIDED));
    }

    /// Both interquartile ranges nil and the medians within 1.5 steps of one image's value: below
    /// the clock, issue 3; the step is that of the clock times the readings one value sums.
    #[test]
    fn a_gap_below_the_clock_is_issue_3() {
        let flat = |rank, build, value| launch(rank, build, &[value; 100], false);
        let mut launches = Vec::new();
        for e in 0..EXECUTIONS {
            launches.push(flat(2 * e, Build::Reference, MIDDLE));
            launches.push(flat(2 * e + 1, Build::Head, MIDDLE - STEP));
        }
        assert_eq!(decided(&launches, &passed())["issue"], json!(UNDECIDED));
        let read = read_path(&launches, PATH);
        assert_eq!(read["p50"]["tick_ns"], json!(STEP));
        // Eight readings a value: eight steps.
        for launch in &mut launches {
            launch.output["result"]["paths"][0]["readings_per_unit"] = json!(8);
        }
        let read = read_path(&launches, PATH);
        assert_eq!(read["p50"]["tick_ns"], json!(STEP * 8.0));
    }

    #[test]
    fn a_path_without_its_readings_is_not_read() {
        let mut launches = run(MIDDLE, MIDDLE);
        if let Some(first) = launches.first_mut() {
            first.output["result"]["paths"][0]["readings_per_unit"] = Value::Null;
        }
        let read = read_path(&launches, PATH);
        assert!(read["not_read_because"].is_array(), "{read}");
    }

    fn envelope(head: &str, reference: &str, passed: bool, date: &str) -> Value {
        json!({
            "bench": "gpu-plan",
            "commit": "c",
            "date_utc": date,
            "machine_at_rest": true,
            "integrity_problems": [],
            "settings": { "machine": 1 },
            "machine": { "chip": "x" },
            "bench_settings": {
                "head": { "commit": head },
                "settings_by_variable": { HEAD: head, REFERENCE: reference, "OTHER": 1 },
            },
            "result": { "decision": { "control": { "passed": passed }, "words": "w" }, "paths": [] },
        })
    }

    fn judged(envelope: &Value, settings: &Value) -> Control {
        let measure = Measure {
            commit: "c",
            settings,
            machine: &json!({ "machine": 1 }),
            machine_facts: &json!({ "chip": "x" }),
            now: "2026-12-08T10:00:00Z",
        };
        Control::judged(&FRAME, "control.json", envelope, &measure)
    }

    /// A control serves only a measure of this bench, of its head and settings, of its day.
    #[test]
    fn a_control_serves_only_its_measure() {
        let settings = json!({ HEAD: "h", REFERENCE: "r", "OTHER": 1 });
        let good = envelope("h", "h", true, "2026-12-08T09:00:00Z");
        assert!(matches!(judged(&good, &settings), Control::Passed { .. }));
        let not_a_control = envelope("h", "r", true, "2026-12-08T09:00:00Z");
        assert!(
            judged(&not_a_control, &settings)
                .missing_because()
                .is_some()
        );
        let old = envelope("h", "h", true, "2026-12-07T09:00:00Z");
        assert!(judged(&old, &settings).missing_because().is_some());
        let other = json!({ HEAD: "g", REFERENCE: "r", "OTHER": 1 });
        assert!(judged(&good, &other).missing_because().is_some());
        let mut elsewhere = good.clone();
        elsewhere["bench"] = json!("ordonnanceur");
        assert!(judged(&elsewhere, &settings).missing_because().is_some());
    }
}
