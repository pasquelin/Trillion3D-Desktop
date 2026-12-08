//! The reading of the launches, and the rule that decides on the figures (README.md of the bench,
//! « La règle qui décide »): the frame of two builds of `bench_runner::pair` — at p50 the median
//! of every lot kept, at p99 the median of the 99th percentiles of the launches, each with the
//! interquartile range of the quantity compared, the noise rule of bench/shared (DEC-103), the
//! control « A against A » and the issues 1 to 3. What is this bench's own: the step of a path,
//! the step of the clock times the readings of the clock one image's value sums (one for a plan or
//! a submission, the calls of the parts for the parts), since each reading is read to one step;
//! the words of its issues; the fields a launch writes; the text of its rule. The paths `*-submit`
//! hold the execution of the reference backend, and the kept paths an upper bound of the gain of
//! line 8 (README.md).

use bench_runner::noise_rule_text_with_the_clock;
use bench_runner::pair::reading::SUMMARY;
use bench_runner::pair::{TickRule, Words};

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

/// The words of this bench's issues: those of a bench that cites no point of its design
/// (`Words::plain`).
pub fn words() -> Words {
    Words::plain()
}

/// The rule as the result writes it: the common text, then what is this bench's own.
pub fn noise_rule() -> String {
    format!(
        "{}; the step given is the resolution of the value of one image: the largest step of \
         the clock the launches wrote, times the readings of the clock that value sums (one for \
         a plan or a submission, the calls of the parts of an image for the parts); a path \
         `*-submit` holds the execution of the reference backend, and the kept paths read an \
         upper bound of the gain of line 8, a band kept never chosen; the head is first, the \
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
    use bench_runner::pair::test_support::{
        EXECUTIONS, PathShape, STEP, launch_of, passed, run_of, spread_lots,
    };
    use bench_runner::pair::{self, Build, Launch, NOT_SLOWER, SLOWER, UNDECIDED};
    use serde_json::{Value, json};

    /// The reading of one path over every launch, by the rule of this bench.
    fn read_path(launches: &[Launch], path: &str) -> Value {
        pair::read_path(launches, path, RULE)
    }

    /// Fixed (test): the middle of the lots, in ns per plan.
    const MIDDLE: f64 = 1000.0;
    /// Fixed (test): the step between the ten levels of the middle of the lots.
    const LEVEL: f64 = 0.5;
    /// Fixed (test): the path of the tests, 16 images a lot, one reading of the clock a value.
    fn path() -> PathShape {
        PathShape {
            path: "kept-plan",
            units: 16,
            readings: json!(1),
            commands: Value::Null,
        }
    }

    /// Both interquartile ranges nil and the medians within 1.5 steps of one image's value: below
    /// the clock, issue 3; the step is that of the clock times the readings one value sums.
    #[test]
    fn a_gap_below_the_clock_is_issue_3() {
        let shape = path();
        let flat = |rank, build, value| launch_of(rank, build, &shape, &[value; 100]);
        let mut launches = Vec::new();
        for e in 0..EXECUTIONS {
            launches.push(flat(2 * e, Build::Reference, MIDDLE));
            launches.push(flat(2 * e + 1, Build::Head, MIDDLE - STEP));
        }
        let paths = vec![read_path(&launches, shape.path)];
        let decided = pair::decide(
            &crate::copies::FRAME,
            &paths,
            &launches,
            &bench_runner::pair::test_support::passed(),
            &words(),
        );
        assert_eq!(decided["issue"], json!(UNDECIDED));
        let read = read_path(&launches, shape.path);
        assert_eq!(read["p50"]["tick_ns"], json!(STEP));
        // Eight readings a value: eight steps.
        for launch in &mut launches {
            launch.output["result"]["paths"][0]["readings_per_unit"] = json!(8);
        }
        let read = read_path(&launches, shape.path);
        assert_eq!(read["p50"]["tick_ns"], json!(STEP * 8.0));
    }

    #[test]
    fn a_path_without_its_readings_is_not_read() {
        let shape = path();
        let lots = |e| spread_lots(MIDDLE, LEVEL, e);
        let mut launches = run_of(&shape, lots, lots);
        if let Some(first) = launches.first_mut() {
            first.output["result"]["paths"][0]["readings_per_unit"] = Value::Null;
        }
        let read = read_path(&launches, shape.path);
        assert!(read["not_read_because"].is_array(), "{read}");
    }

    /// By the rule of this bench (`TimesReadings`), a head faster beyond the noise is issue 1 and
    /// names the path; a head slower, issue 2.
    #[test]
    fn the_rule_of_the_bench_reads_a_gain_and_a_loss() {
        let shape = path();
        let decided = |head: f64| {
            let launches = run_of(
                &shape,
                |e| spread_lots(head, LEVEL, e),
                |e| spread_lots(MIDDLE, LEVEL, e),
            );
            let paths = vec![read_path(&launches, shape.path)];
            pair::decide(
                &crate::copies::FRAME,
                &paths,
                &launches,
                &passed(),
                &words(),
            )
        };
        let faster = decided(MIDDLE - 100.0);
        assert_eq!(faster["issue"], json!(NOT_SLOWER), "{faster}");
        assert_eq!(faster["head_faster_on"], json!([shape.path]));
        let slower = decided(MIDDLE + 100.0);
        assert_eq!(slower["issue"], json!(SLOWER), "{slower}");
    }
}
