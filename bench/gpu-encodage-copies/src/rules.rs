//! The reading of the launches, and the rule that decides on the figures (README.md of the bench,
//! « La règle qui décide »): the frame of two builds of `bench_runner::pair` — at p50 the median
//! of every lot kept, at p99 the median of the 99th percentiles of the launches, each with the
//! interquartile range of the quantity compared, the noise rule of bench/shared (DEC-103), the
//! control « A against A » and the issues 1 to 3. What is this bench's own: the step of a path,
//! the step of the clock times the readings of the clock one value sums (the calls of the parts of
//! an image for an encoding, the calls of `link_update` of a turn and the interval of its
//! acquisition and its present for a turn of the surface, the most one turn made); the words of its
//! issues; the fields a launch writes; the text of its rule; the figures per command of the
//! encoding paths.

use bench_runner::noise_rule_text_with_the_clock;
use bench_runner::pair::reading::SUMMARY;
use bench_runner::pair::{Launch, NOT_SLOWER, SLOWER, TickRule, Words, read_path};
use serde_json::{Value, json};

/// What each launch writes of each of its paths, in this order, the summary of its values where
/// [`SUMMARY`] stands.
pub const LAUNCH_FIELDS: &[&str] = &[
    "units_per_lot",
    "resolution_ns",
    "readings_per_unit",
    "commands_per_unit",
    SUMMARY,
    "refused",
    "table",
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
        "{}; the step given is the resolution of one value: the largest step of the clock the \
         launches wrote, times the readings of the clock that value sums (the calls of the parts \
         of an image for an encoding path; for a turn of the surface, its calls of `link_update` \
         until the update, the sleep between them never timed, and the interval of its \
         acquisition and its present, the most one turn of the launch made); an encoding path \
         is read in ns per image, its figure per command given beside it, never decided on; the \
         head is first, the reference second; at p50, the median of all the values of a build \
         with their interquartile range; at p99, the median of the 99th percentiles of the \
         executions of a build, each from its own lots, with the interquartile range of those \
         percentiles; no relative threshold (DEC-130)",
        noise_rule_text_with_the_clock()
    )
}

/// The figures per command of each encoding path among `paths`: the median of each build, in ns
/// per image, divided by the commands of an image, `commands`; what the design names (« ns par
/// commande », docs/design/gpu.md amendment 34, line 1 (f)). Read again from the launches by the
/// rule of the bench; a path that cannot be read says so. The decision reads the values per
/// image: the division by a count fixed by the settings changes no issue.
pub fn per_command(launches: &[Launch], paths: &[&str], commands: u64) -> Value {
    let figures: Vec<Value> = paths
        .iter()
        .map(|path| {
            let read = read_path(launches, path, RULE);
            let each = |side: &str| {
                read[side]["p50_ns"]
                    .as_f64()
                    .filter(|_| commands > 0)
                    .map(|ns| ns / commands as f64)
            };
            json!({
                "path": path,
                "commands_per_image": commands,
                "head_p50_ns_per_command": each("head"),
                "reference_p50_ns_per_command": each("reference"),
            })
        })
        .collect();
    json!(figures)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::copies::FRAME;
    use bench_runner::pair::{self, Build, Control, UNDECIDED};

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
    /// Fixed (test): the middle of the lots, in ns per image.
    const MIDDLE: f64 = 50_000.0;
    /// Fixed (test): the step between the ten levels of the middle of the lots.
    const LEVEL: f64 = 5.0;
    /// Fixed (test): the path of the tests.
    const PATH: &str = "buffer-encode";
    /// Fixed (test): the commands of an image.
    const COMMANDS: u64 = 512;

    /// A launch of `build` that played `PATH` with `values`, one reading of the clock a value.
    fn launch(rank: u64, build: Build, values: &[f64]) -> Launch {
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
                    "commands_per_unit": COMMANDS,
                    "values": values,
                    "refused": Value::Null,
                    "table": {},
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
            launches.push(launch(2 * e, Build::Reference, &lots(reference, e)));
            launches.push(launch(2 * e + 1, Build::Head, &lots(head, e)));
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
        let paths = vec![read_path(launches, PATH, RULE)];
        decide(&paths, launches, control)
    }

    #[test]
    fn the_same_figures_on_both_sides_are_issue_1() {
        let decision = decided(&run(MIDDLE, MIDDLE), &passed());
        assert_eq!(decision["issue"], json!(NOT_SLOWER), "{decision}");
        assert_eq!(decision["head_faster_on"], json!([]));
    }

    #[test]
    fn a_faster_head_is_issue_1_and_says_where() {
        let decision = decided(&run(MIDDLE - 10_000.0, MIDDLE), &passed());
        assert_eq!(decision["issue"], json!(NOT_SLOWER), "{decision}");
        assert_eq!(decision["head_faster_on"], json!([PATH]));
    }

    #[test]
    fn a_slower_head_is_issue_2() {
        let decision = decided(&run(MIDDLE + 10_000.0, MIDDLE), &passed());
        assert_eq!(decision["issue"], json!(SLOWER));
        assert!(
            decision["words"]
                .as_str()
                .is_some_and(|w| w.contains("DEC-080"))
        );
    }

    /// The same crates on both sides are a control, which decides nothing and names every crate
    /// the frame puts back.
    #[test]
    fn a_control_names_every_crate_put_back() {
        let decision = decided(&run(MIDDLE, MIDDLE), &Control::ThisRun);
        assert_eq!(decision["issue"], json!(UNDECIDED));
        let words = decision["words"].as_str().unwrap_or_default();
        for name in ["t3dd_gpu", "t3dd_gpu_metal", "t3dd_metal_bridge"] {
            assert!(words.contains(name), "{words}");
        }
    }

    /// The figure per command is the median per image divided by the commands of an image.
    #[test]
    fn the_figure_per_command_divides_the_median_per_image() {
        let launches = run(MIDDLE, MIDDLE);
        let figures = per_command(&launches, &[PATH], COMMANDS);
        let read = read_path(&launches, PATH, RULE);
        let median = read["head"]["p50_ns"].as_f64().unwrap_or(f64::NAN);
        let each = figures[0]["head_p50_ns_per_command"]
            .as_f64()
            .unwrap_or(f64::NAN);
        assert!((each - median / COMMANDS as f64).abs() < 1e-9, "{figures}");
        let none = per_command(&launches, &["rows-encode"], COMMANDS);
        assert!(none[0]["head_p50_ns_per_command"].is_null(), "{none}");
    }
}
