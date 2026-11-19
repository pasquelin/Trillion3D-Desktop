//! The reading of the figures against the demand's rule, written before the measure
//! (`docs/plan/P1-bancs-preparatoires/reglages.md`, « Seconde passe », and `reglages.md` §12):
//! published without a threshold; the published copy must cost one load only, so a gap beyond
//! the noise between R1 and R0 is said; R2 to R4 are published, the figures T-REG-5 asks for,
//! with the effect of their writer.
//!
//! Every comparison reads the noise rule of bench/shared (`noise_gap`, DEC-103) on the medians of
//! the time of a pass, pooled over the readers and the rounds, with the step of the clock the
//! launch read. No threshold of the bench's own (DEC-130).

use crate::settings::WRITERS;
use bench_runner::{Gap, noise_gap, noise_rule_text_with_the_clock, noise_threshold};
use serde_json::{Value, json};

/// The demand's rule, as the result writes it.
pub const DECISION_RULE: &str = "published without a threshold (reglages.md §12); the published \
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

/// The rivals of the published copy, read against it.
const RIVALS: [&str; 4] = ["R2-relaxed", "R2-acquire", "R3", "R4"];
/// The writers read against no writer.
const WRITING: [&str; 2] = ["rate", "continuous"];

/// The series of `form` under `writer` in a launch.
fn series<'a>(launch: &'a Value, form: &str, writer: &str) -> Option<&'a Value> {
    launch["result"]["series"]
        .as_array()?
        .iter()
        .find(|s| s["form"] == form && s["writer"] == writer)
}

/// The median and interquartile range of the time of a pass of a series, in ns.
fn pass(series: &Value) -> Option<(f64, f64)> {
    Some((
        series["pass_ns"]["p50"].as_f64()?,
        series["pass_ns"]["iqr"].as_f64()?,
    ))
}

/// One comparison of two series by the noise rule, `first_lower` and `second_lower` naming the
/// two verdicts that tell; figures per read too. `None` when a series lacks its figures.
fn compare(
    first: &Value,
    second: &Value,
    step: Option<f64>,
    column_length: f64,
    first_lower: &'static str,
    second_lower: &'static str,
) -> Option<Value> {
    let (a, b) = (pass(first)?, pass(second)?);
    let gap = noise_gap(a, b, step);
    Some(json!({
        "verdict": gap.words(first_lower, second_lower),
        "second_lower_beyond_the_noise": gap == Gap::SecondLower,
        "first_read_ns_p50": a.0 / column_length,
        "second_read_ns_p50": b.0 / column_length,
        "gap_per_read_ns": (a.0 - b.0) / column_length,
        "threshold_per_read_ns": noise_threshold(a.1, b.1) / column_length,
        "ratio_first_to_second": if b.0 > 0.0 { json!(a.0 / b.0) } else { Value::Null },
    }))
}

/// The readings of every launch.
pub fn read(launches: &[Value], column_length: u64) -> Value {
    let length = column_length.max(1) as f64;
    let mut r1_against_r0 = Vec::new();
    let mut rivals = Vec::new();
    let mut writer_effect = Vec::new();
    let mut allocating = Vec::new();
    let mut cut_short = Vec::new();
    let mut r1_dearer = Vec::new();
    for launch in launches {
        let readers = &launch["readers"];
        let step = launch["result"]["clock_step_ns"].as_f64();
        let control = series(launch, "R0", "none");
        for writer in WRITERS {
            let Some(r1) = series(launch, "R1", writer) else {
                continue;
            };
            let reading = control.and_then(|r0| {
                compare(
                    r1,
                    r0,
                    step,
                    length,
                    "R1 lower",
                    "R0 lower: R1 costs more than one load",
                )
            });
            if reading
                .as_ref()
                .is_some_and(|r| r["second_lower_beyond_the_noise"] == true)
            {
                r1_dearer.push(json!({ "readers": readers, "writer": writer }));
            }
            r1_against_r0.push(json!({
                "readers": readers,
                "r1_writer": writer,
                "reading": reading.unwrap_or_else(|| json!("not measured: R0 or its figures absent")),
            }));
            for rival in RIVALS {
                let Some(other) = series(launch, rival, writer) else {
                    continue;
                };
                rivals.push(json!({
                    "readers": readers,
                    "writer": writer,
                    "form": rival,
                    "reading": compare(other, r1, step, length, "the rival lower", "R1 lower"),
                }));
            }
        }
        for form in ["R1"].iter().chain(&RIVALS) {
            let Some(quiet) = series(launch, form, "none") else {
                continue;
            };
            for writer in WRITING {
                let Some(written) = series(launch, form, writer) else {
                    continue;
                };
                writer_effect.push(json!({
                    "readers": readers,
                    "form": form,
                    "writer": writer,
                    "reading": compare(written, quiet, step, length, "lower with the writer", "lower without a writer"),
                }));
            }
        }
        for s in launch["result"]["series"].as_array().into_iter().flatten() {
            let named = json!({ "readers": readers, "form": s["form"], "writer": s["writer"] });
            if s["allocations"]["passes_with_any"].as_u64() != Some(0) {
                allocating.push(json!({ "series": named, "allocations": s["allocations"] }));
            }
            if s["cut_short"] == true {
                cut_short.push(json!({ "series": named, "kept_passes_per_reader": s["kept_passes_per_reader"] }));
            }
        }
    }
    let r1_costs_one_load = if r1_against_r0
        .iter()
        .any(|r| r["reading"]["verdict"].is_string())
    {
        json!(r1_dearer.is_empty())
    } else {
        json!("not measured")
    };
    json!({
        "decision_rule": DECISION_RULE,
        "r1_costs_one_load_only": r1_costs_one_load,
        "r1_dearer_than_r0": r1_dearer,
        "r1_against_r0": r1_against_r0,
        "rivals_against_r1": rivals,
        "writer_effect": writer_effect,
        "series_with_allocations": allocating,
        "series_cut_short": cut_short,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn s(form: &str, writer: &str, p50: f64, iqr: f64) -> Value {
        json!({
            "form": form, "writer": writer, "cut_short": false,
            "kept_passes_per_reader": [10],
            "pass_ns": { "p50": p50, "iqr": iqr },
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
        let read_quiet = read(&[quiet], 1_000);
        assert_eq!(read_quiet["r1_costs_one_load_only"], json!(true));
        assert_eq!(
            read_quiet["r1_against_r0"][0]["reading"]["verdict"],
            json!("in the noise")
        );
        let dear = launch(vec![
            s("R0", "none", 100_000.0, 1_000.0),
            s("R1", "continuous", 110_000.0, 1_000.0),
        ]);
        let read_dear = read(&[dear], 1_000);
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

    #[test]
    fn without_r0_nothing_is_read() {
        let alone = launch(vec![s("R1", "none", 100.0, 1.0)]);
        let reading = read(&[alone], 1);
        assert_eq!(reading["r1_costs_one_load_only"], json!("not measured"));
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
        let reading = read(&[one], 1);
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
        let reading = read(&[launch(vec![allocating])], 1);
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
