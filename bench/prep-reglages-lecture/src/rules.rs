//! The reading of the figures against the demand's rule, written before the measure
//! (`docs/specs/P1-coeur-du-moteur/000-presentation-du-chantier/004-bancs-preparatoires-du-2026-11-18.md`, « Seconde passe », and `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md` §12):
//! published without a threshold; the published copy must cost one load only, so a gap beyond
//! the noise between R1 and R0 is said, either way (R1 cheaper means the control is off); R2 to
//! R4 are published, the figures T-REG-5 asks for, with the effect of their writer.
//!
//! Every comparison reads the noise rule of bench/shared (`noise_gap`, DEC-103) on the medians of
//! the time of a pass, pooled over the readers and the rounds, with the step of the clock the
//! launch read. No threshold of the bench's own (DEC-130).

use crate::fields;
use crate::settings::{FORMS, WRITERS};
use bench_runner::{Gap, noise_gap, noise_rule_text_with_the_clock, noise_threshold};
use serde_json::{Value, json};

/// Whether the second series of a comparison is lower beyond the noise.
const SECOND_LOWER: &str = "second_lower_beyond_the_noise";

/// Whether the first series of a comparison is lower beyond the noise.
const FIRST_LOWER: &str = "first_lower_beyond_the_noise";

/// What a reading says when one of its two series, or one of its figures, is absent.
const NOT_MEASURED_SERIES_ABSENT: &str = "not measured: a series or its figures absent";

/// What `r1_costs_one_load_only` says when R1 is cheaper than R0 beyond the noise somewhere: the
/// control is off, and nothing is read against it.
const CONTROL_SUSPECT: &str = "not readable: the control R0 is suspect";

/// The demand's rule, as the result writes it.
pub const DECISION_RULE: &str = "published without a threshold (172-reglages-plan-de-tests-et-de-mesures.md §12); the published \
     copy must cost one load only: a gap beyond the noise between R1 and R0 is said, and its cause \
     sought and corrected by the architect before the gate; R2 to R4 are published, the figures \
     T-REG-5 asks for, with the effect of their writer";

/// The noise rule, as the result writes it: the common words, then what is this bench's own.
pub fn noise_rule() -> String {
    format!(
        "{}; read on the medians of the time of a pass, pooled over the readers and the rounds, \
         the step of the clock in ns (clock_step_ns of each launch)",
        noise_rule_text_with_the_clock()
    )
}

/// The control, R0: the first of the forms.
const CONTROL: &str = FORMS[0];
/// The published copy, R1: the second.
const PUBLISHED: &str = FORMS[1];
/// No writer: the first of the writers.
const NO_WRITER: &str = WRITERS[0];

/// The rivals of the published copy, read against it: every form after it.
fn rivals() -> &'static [&'static str] {
    &FORMS[2..]
}

/// The writers read against no writer: every writer after it.
fn writing() -> &'static [&'static str] {
    &WRITERS[1..]
}

/// The series of `form` under `writer` in a launch.
fn series<'a>(launch: &'a Value, form: &str, writer: &str) -> Option<&'a Value> {
    launch["result"][fields::SERIES]
        .as_array()?
        .iter()
        .find(|s| s[fields::FORM] == form && s[fields::WRITER] == writer)
}

/// The median and interquartile range of `figure` of a series (`pass_ns`, `read_ns`).
fn median_and_range(series: &Value, figure: &str) -> Option<(f64, f64)> {
    Some((
        series[figure][fields::P50].as_f64()?,
        series[figure][fields::IQR].as_f64()?,
    ))
}

/// One comparison of two series by the noise rule, `first_lower` and `second_lower` naming the
/// two verdicts that tell: the verdict on the medians of the time of a pass, with the step of
/// the clock in their unit; the figures per read as the timed program wrote them (`read_ns`,
/// the time of a pass over the length of the column: the same verdict on them). The words of
/// [`NOT_MEASURED_SERIES_ABSENT`] when a series lacks its figures.
fn compare(
    first: &Value,
    second: &Value,
    step: Option<f64>,
    first_lower: &'static str,
    second_lower: &'static str,
) -> Value {
    let figures = || {
        Some((
            median_and_range(first, fields::PASS_NS)?,
            median_and_range(second, fields::PASS_NS)?,
            median_and_range(first, fields::READ_NS)?,
            median_and_range(second, fields::READ_NS)?,
        ))
    };
    let Some((a, b, read_a, read_b)) = figures() else {
        return json!(NOT_MEASURED_SERIES_ABSENT);
    };
    let gap = noise_gap(a, b, step);
    json!({
        "verdict": gap.words(first_lower, second_lower),
        FIRST_LOWER: gap == Gap::FirstLower,
        SECOND_LOWER: gap == Gap::SecondLower,
        "first_read_ns_p50": read_a.0,
        "second_read_ns_p50": read_b.0,
        "gap_per_read_ns": read_a.0 - read_b.0,
        "threshold_per_read_ns": noise_threshold(read_a.1, read_b.1),
        "ratio_first_to_second": if b.0 > 0.0 { json!(a.0 / b.0) } else { Value::Null },
    })
}

/// The readings of every launch.
pub fn read(launches: &[Value]) -> Value {
    let mut r1_against_r0 = Vec::new();
    let mut against_r1 = Vec::new();
    let mut writer_effect = Vec::new();
    let mut allocating = Vec::new();
    let mut cut_short = Vec::new();
    let mut r1_dearer = Vec::new();
    let mut r1_cheaper = Vec::new();
    for launch in launches {
        let readers = &launch[fields::READERS];
        let step = launch["result"][fields::CLOCK_STEP_NS].as_f64();
        let control = series(launch, CONTROL, NO_WRITER);
        for writer in WRITERS {
            let Some(r1) = series(launch, PUBLISHED, writer) else {
                continue;
            };
            let reading = control.map_or_else(
                || json!(NOT_MEASURED_SERIES_ABSENT),
                |r0| {
                    compare(
                        r1,
                        r0,
                        step,
                        "R1 lower: the control R0 is suspect",
                        "R0 lower: R1 costs more than one load",
                    )
                },
            );
            // A gap beyond the noise either way is said: R1 dearer than R0 costs more than one
            // load; R1 cheaper than R0 means the control itself is off (it cannot cost less than
            // a value in a register), and nothing is read against it until it is explained.
            let named = json!({ fields::READERS: readers, fields::WRITER: writer });
            if reading[SECOND_LOWER] == true {
                r1_dearer.push(named);
            } else if reading[FIRST_LOWER] == true {
                r1_cheaper.push(named);
            }
            r1_against_r0.push(json!({
                fields::READERS: readers,
                "r1_writer": writer,
                "reading": reading,
            }));
            for &rival in rivals() {
                let Some(other) = series(launch, rival, writer) else {
                    continue;
                };
                against_r1.push(json!({
                    fields::READERS: readers,
                    fields::WRITER: writer,
                    fields::FORM: rival,
                    "reading": compare(other, r1, step, "the rival lower", "R1 lower"),
                }));
            }
        }
        // Every form that has a writer: the published copy and its rivals.
        for &form in &FORMS[1..] {
            let Some(quiet) = series(launch, form, NO_WRITER) else {
                continue;
            };
            for &writer in writing() {
                let Some(written) = series(launch, form, writer) else {
                    continue;
                };
                writer_effect.push(json!({
                    fields::READERS: readers,
                    fields::FORM: form,
                    fields::WRITER: writer,
                    "reading": compare(written, quiet, step, "lower with the writer", "lower without a writer"),
                }));
            }
        }
        for s in launch["result"][fields::SERIES]
            .as_array()
            .into_iter()
            .flatten()
        {
            let named = json!({ fields::READERS: readers, fields::FORM: s[fields::FORM], fields::WRITER: s[fields::WRITER] });
            if s[fields::ALLOCATIONS][fields::PASSES_WITH_ANY].as_u64() != Some(0) {
                allocating.push(
                    json!({ fields::SERIES: named, fields::ALLOCATIONS: s[fields::ALLOCATIONS] }),
                );
            }
            if s[fields::CUT_SHORT] == true {
                cut_short.push(json!({ fields::SERIES: named, fields::KEPT_PASSES_PER_READER: s[fields::KEPT_PASSES_PER_READER] }));
            }
        }
    }
    let read_once = r1_against_r0
        .iter()
        .any(|r| r["reading"]["verdict"].is_string());
    // R1 against a control found off says nothing: the answer waits for the control.
    let (r1_costs_one_load, control_holds) = if !read_once {
        (
            json!(bench_runner::NOT_MEASURED),
            json!(bench_runner::NOT_MEASURED),
        )
    } else if !r1_cheaper.is_empty() {
        (json!(CONTROL_SUSPECT), json!(false))
    } else {
        (json!(r1_dearer.is_empty()), json!(true))
    };
    json!({
        "decision_rule": DECISION_RULE,
        "r1_costs_one_load_only": r1_costs_one_load,
        "control_holds": control_holds,
        "r1_dearer_than_r0": r1_dearer,
        "r1_cheaper_than_r0": r1_cheaper,
        "r1_against_r0": r1_against_r0,
        "rivals_against_r1": against_r1,
        "writer_effect": writer_effect,
        "series_with_allocations": allocating,
        "series_cut_short": cut_short,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The length of the column of the series of these tests.
    const LENGTH: f64 = 1_000.0;

    /// A series of a pass of `p50` ns and range `iqr`, its figures per read written as the timed
    /// program writes them.
    fn s(form: &str, writer: &str, p50: f64, iqr: f64) -> Value {
        json!({
            "form": form, "writer": writer, "cut_short": false,
            "kept_passes_per_reader": [10],
            "pass_ns": { "p50": p50, "iqr": iqr },
            "read_ns": { "p50": p50 / LENGTH, "iqr": iqr / LENGTH },
            "allocations": { "passes_with_any": 0 },
        })
    }

    fn launch(series: Vec<Value>) -> Value {
        json!({ "readers": 1, "result": { "clock_step_ns": 41.67, "series": series } })
    }

    /// R1 in the noise of R0: one load only. R1 dearer beyond the noise: said, with its writer.
    #[test]
    fn r1_is_read_against_r0() {
        let quiet = launch(vec![
            s("R0", "none", 100_000.0, 2_000.0),
            s("R1", "none", 101_000.0, 2_000.0),
        ]);
        let read_quiet = read(&[quiet]);
        assert_eq!(read_quiet["r1_costs_one_load_only"], json!(true));
        assert_eq!(read_quiet["control_holds"], json!(true));
        assert_eq!(
            read_quiet["r1_against_r0"][0]["reading"]["verdict"],
            json!("in the noise")
        );
        let dear = launch(vec![
            s("R0", "none", 100_000.0, 1_000.0),
            s("R1", "continuous", 110_000.0, 1_000.0),
        ]);
        let read_dear = read(&[dear]);
        assert_eq!(read_dear["r1_costs_one_load_only"], json!(false));
        assert_eq!(
            read_dear["r1_dearer_than_r0"],
            json!([{ "readers": 1, "writer": "continuous" }])
        );
        assert_eq!(
            read_dear["r1_against_r0"][0]["reading"]["gap_per_read_ns"],
            json!(10.0)
        );
    }

    /// R1 cheaper than R0 beyond the noise: the control is suspect, and the synthesis says so.
    #[test]
    fn r1_cheaper_than_r0_puts_the_control_in_doubt() {
        let odd = launch(vec![
            s("R0", "none", 110_000.0, 1_000.0),
            s("R1", "rate", 100_000.0, 1_000.0),
        ]);
        let reading = read(&[odd]);
        assert_eq!(reading["control_holds"], json!(false));
        assert_eq!(
            reading["r1_costs_one_load_only"],
            json!("not readable: the control R0 is suspect")
        );
        assert_eq!(
            reading["r1_cheaper_than_r0"],
            json!([{ "readers": 1, "writer": "rate" }])
        );
        assert_eq!(reading["r1_dearer_than_r0"], json!([]));
        assert_eq!(
            reading["r1_against_r0"][0]["reading"]["verdict"],
            json!("R1 lower: the control R0 is suspect")
        );
    }

    #[test]
    fn without_r0_nothing_is_read() {
        let alone = launch(vec![s("R1", "none", 100.0, 1.0)]);
        let reading = read(&[alone]);
        assert_eq!(
            reading["r1_costs_one_load_only"],
            json!(bench_runner::NOT_MEASURED)
        );
        assert_eq!(reading["control_holds"], json!(bench_runner::NOT_MEASURED));
        assert_eq!(
            reading["r1_against_r0"][0]["reading"],
            json!(NOT_MEASURED_SERIES_ABSENT)
        );
    }

    /// A series without its figures: the same words in every reading.
    #[test]
    fn a_series_without_its_figures_is_said_not_measured_everywhere() {
        let mut bare = s("R3", "none", 900.0, 10.0);
        bare["read_ns"] = Value::Null;
        let mut bare_written = s("R3", "rate", 900.0, 10.0);
        bare_written["pass_ns"] = Value::Null;
        let reading = read(&[launch(vec![
            s("R0", "none", 100.0, 1.0),
            s("R1", "none", 100.0, 1.0),
            bare,
            bare_written,
        ])]);
        assert_eq!(
            reading["rivals_against_r1"][0]["reading"],
            json!(NOT_MEASURED_SERIES_ABSENT)
        );
        assert_eq!(
            reading["writer_effect"][0]["reading"],
            json!(NOT_MEASURED_SERIES_ABSENT)
        );
    }

    /// The places the rules read the forms and the writers by.
    #[test]
    fn the_rules_read_the_names_of_the_settings() {
        assert_eq!((CONTROL, PUBLISHED, NO_WRITER), ("R0", "R1", "none"));
        assert_eq!(rivals(), ["R2-relaxed", "R2-acquire", "R3", "R4"]);
        assert_eq!(writing(), ["rate", "continuous"]);
    }

    /// The rivals are read against R1 under the same writer, and each form with a writer
    /// against itself without.
    #[test]
    fn the_rivals_and_their_writers_are_read() {
        let one = launch(vec![
            s("R1", "none", 100.0, 1.0),
            s("R3", "none", 900.0, 10.0),
            s("R3", "continuous", 5_000.0, 100.0),
        ]);
        let reading = read(&[one]);
        assert_eq!(
            reading["rivals_against_r1"][0]["reading"]["verdict"],
            json!("R1 lower")
        );
        assert_eq!(
            reading["rivals_against_r1"][0]["reading"]["ratio_first_to_second"],
            json!(9.0)
        );
        let effects = reading["writer_effect"]
            .as_array()
            .cloned()
            .unwrap_or_default();
        assert_eq!(effects.len(), 1);
        assert_eq!(
            effects[0]["reading"]["verdict"],
            json!("lower without a writer")
        );
    }

    #[test]
    fn allocations_and_cut_series_are_listed() {
        let mut allocating = s("R4", "rate", 1.0, 0.0);
        allocating["allocations"]["passes_with_any"] = json!(2);
        allocating["cut_short"] = json!(true);
        let reading = read(&[launch(vec![allocating])]);
        assert_eq!(
            reading["series_with_allocations"].as_array().map(Vec::len),
            Some(1)
        );
        assert_eq!(
            reading["series_cut_short"].as_array().map(Vec::len),
            Some(1)
        );
    }

    #[test]
    fn the_rule_is_the_common_one_then_the_bench_s() {
        let rule = noise_rule();
        assert!(rule.starts_with(&noise_rule_text_with_the_clock()));
        assert!(rule.ends_with("(clock_step_ns of each launch)"));
    }
}
