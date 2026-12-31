//! The cases of the bench and what their figures say against the thresholds, written before any
//! measure.

use crate::{fields, settings};
use bench_runner::{Gap, MEDIAN, median_iqr, noise_gap, quantile};
use serde_json::{Map, Value, json};
use std::collections::BTreeSet;

/// The case the criterion C-S1 is read on.
pub const LARGEST: &str = "largest";
/// The case of several views.
const SEVERAL_VIEWS: &str = "thousandth_several_views";
/// The case of one view beside it.
const THOUSANDTH: &str = "thousandth";
/// The two cases that say what a test of the meshlets gives.
const WITHOUT_CONE: &str = "largest_without_cone";
const WITHOUT_SIZE_TEST: &str = "largest_without_size_test";
/// The settings of the engine a case changes, under `render.cull`: written in the project of the case,
/// a shipped game taking none of them from its command line.
pub const CONE: &str = "backface_cone";
pub const SIZE_TEST: &str = "small_meshlets";
/// Fixed (math): the nanoseconds of a microsecond.
const NANOS_PER_MICRO: f64 = 1e3;

/// One case: its name and what it changes of the settings of the bench.
#[derive(Clone, Copy, Debug)]
pub struct Case {
    /// Its name, in the result.
    pub name: &'static str,
    /// The largest scene over the instances of this one.
    part: u64,
    /// Whether it has the views of the setting, or one.
    several_views: bool,
    cone: bool,
    size_test: bool,
}

/// Fixed (structure): the cases, in the order of the result.
pub const CASES: [Case; 7] = [
    Case::of(LARGEST, 1),
    Case::of("tenth", 10),
    Case::of("hundredth", 100),
    Case::of(THOUSANDTH, 1_000),
    Case {
        several_views: true,
        ..Case::of(SEVERAL_VIEWS, 1_000)
    },
    Case {
        cone: false,
        ..Case::of(WITHOUT_CONE, 1)
    },
    Case {
        size_test: false,
        ..Case::of(WITHOUT_SIZE_TEST, 1)
    },
];

impl Case {
    const fn of(name: &'static str, part: u64) -> Self {
        Self {
            name,
            part,
            several_views: false,
            cone: true,
            size_test: true,
        }
    }

    /// What its launches are given, from the settings `read` of the bench.
    pub fn params(&self, read: &Value) -> Value {
        let mut params = read.clone();
        let objects = read[fields::OBJECTS].as_u64().unwrap_or_default() / self.part;
        params[fields::OBJECTS] = json!(objects);
        // Never more meshes than instances: the mesh of no instance is not sent.
        let meshes = read[fields::MESHES].as_u64().unwrap_or_default();
        params[fields::MESHES] = json!(meshes.min(objects));
        if !self.several_views {
            params[fields::VIEWS] = json!(1);
        }
        params[CONE] = json!(self.cone);
        params[SIZE_TEST] = json!(self.size_test);
        params
    }
}

/// The figures `read` gives of each launch of `runs`, sorted.
fn figures(runs: &[Value], read: impl Fn(&Value) -> &Value) -> Vec<f64> {
    let mut sorted: Vec<f64> = runs.iter().filter_map(|run| read(run).as_f64()).collect();
    sorted.sort_by(f64::total_cmp);
    sorted
}

/// The median of the figures `sorted`, and the `worst` of them.
fn spread(sorted: &[f64], worst: Option<f64>) -> Value {
    json!({ "median": quantile(sorted, MEDIAN), "worst": worst })
}

/// What the runs of a case give together: the median of its runs and the worst one.
pub fn together(runs: &[Value]) -> Value {
    let (mean, low) = (
        figures(runs, |run| &run[fields::FPS_MEAN]),
        figures(runs, |run| &run[fields::FPS_LOW]),
    );
    let cpu = figures(runs, |run| &run[fields::CPU_NS][fields::MEDIAN]);
    let card = figures(runs, |run| {
        &run[fields::CARD][fields::CARD_NS][fields::MEDIAN]
    });
    // The run that read the fewest images, and why one of them read none.
    let images = figures(runs, |run| &run[fields::CARD][fields::CARD_IMAGES]);
    let why = runs
        .iter()
        .find_map(|run| run[fields::CARD][fields::CARD_WHY].as_str());
    let (least, lowest) = (mean.first().copied(), low.first().copied());
    let (most, card_most) = (cpu.last().copied(), card.last().copied());
    json!({
        fields::FPS_MEAN: spread(&mean, least),
        fields::FPS_LOW: spread(&low, lowest),
        fields::CPU_NS: spread(&cpu, most),
        fields::CARD_NS: spread(&card, card_most),
        fields::CARD_PASSES: passes_together(runs),
        fields::CARD_IMAGES: images.first(),
        fields::CARD_WHY: why,
    })
}

/// The time of the card of each pass over `runs`: the median of their medians, and the worst; none for a
/// pass the card timed apart in no run.
fn passes_together(runs: &[Value]) -> Value {
    let names: BTreeSet<&String> = runs
        .iter()
        .filter_map(|run| run[fields::CARD][fields::CARD_PASSES].as_object())
        .flat_map(Map::keys)
        .collect();
    let together: Map<String, Value> = names
        .into_iter()
        .map(|name| {
            let sorted = figures(runs, |run| {
                &run[fields::CARD][fields::CARD_PASSES][name.as_str()][fields::MEDIAN]
            });
            let worst = sorted.last().copied();
            let figure = worst.map(|_| spread(&sorted, worst));
            (name.clone(), json!(figure))
        })
        .collect();
    json!(together)
}

/// Whether the test of the meshlets the case `without` leaves out makes the images come faster.
fn gain(cases: &Map<String, Value>, without: &str) -> Value {
    let intervals = |case: &str| {
        let runs = cases[case]["runs"]
            .as_array()
            .map_or(&[][..], Vec::as_slice);
        median_iqr(&figures(runs, |run| {
            &run[fields::INTERVAL_NS][fields::MEDIAN]
        }))
    };
    let said = match noise_gap(intervals(LARGEST), intervals(without), None) {
        Gap::FirstLower => "faster_with_it",
        Gap::SecondLower => "slower_with_it",
        Gap::BelowTheClock | Gap::InTheNoise => "in_the_noise",
        Gap::NotMeasured => "not_measured",
    };
    json!(said)
}

/// The thresholds of the lot against the figures `cases`, by the settings `read`: each holds on
/// every run, never on their median alone.
pub fn verdict(cases: &Map<String, Value>, read: &Value) -> Value {
    let threshold = |name: &str| read[name].as_f64().unwrap_or(f64::NAN);
    let views = read[fields::VIEWS].as_f64().unwrap_or(f64::NAN);
    let worst = |case: &str, figure: &str| {
        cases[case]["together"][figure]["worst"]
            .as_f64()
            .unwrap_or(f64::NAN)
    };
    let cpu_us = |case: &str| worst(case, fields::CPU_NS) / NANOS_PER_MICRO;
    let bound = |views: f64| {
        threshold(settings::CPU_MOST_US) + views * threshold(settings::CPU_MOST_US_PER_VIEW)
    };
    let fps = worst(LARGEST, fields::FPS_MEAN);
    json!({
        "largest_holds_the_least": fps >= threshold(settings::FPS_LEAST),
        "largest_reaches_the_target": fps >= threshold(settings::FPS_TARGET),
        "processor_of_one_view_holds": cpu_us(LARGEST) <= bound(1.0),
        "processor_does_not_grow_with_the_scene": cpu_us(THOUSANDTH) <= bound(1.0),
        "processor_of_several_views_holds": cpu_us(SEVERAL_VIEWS) <= bound(views),
        "backface_cone": gain(cases, WITHOUT_CONE),
        "small_meshlets": gain(cases, WITHOUT_SIZE_TEST),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn read() -> Value {
        json!({
            fields::OBJECTS: 1_000_000, fields::MESHES: 10_000, fields::VIEWS: 8,
            settings::FPS_LEAST: 60, settings::FPS_TARGET: 120,
            settings::CPU_MOST_US: 50, settings::CPU_MOST_US_PER_VIEW: 5,
        })
    }

    /// The figures of every case: `fps` and `cpu_us` those of its runs.
    fn cases(fps: &[f64], cpu_us: f64) -> Map<String, Value> {
        let runs: Vec<Value> = fps
            .iter()
            .map(|fps| {
                json!({
                    fields::FPS_MEAN: fps, fields::FPS_LOW: fps,
                    fields::INTERVAL_NS: { fields::MEDIAN: 1e9 / fps },
                    fields::CPU_NS: { fields::MEDIAN: cpu_us * NANOS_PER_MICRO },
                })
            })
            .collect();
        CASES
            .iter()
            .map(|case| {
                let value = json!({ "together": together(&runs), "runs": runs });
                (case.name.to_owned(), value)
            })
            .collect()
    }

    /// Each case changes what its name says and nothing else. Faults: the cone left on in the case
    /// without it; several views in every case; meshes of no instance.
    #[test]
    fn a_case_changes_what_its_name_says() {
        let params: Vec<Value> = CASES.iter().map(|case| case.params(&read())).collect();
        let of = |rank: usize, field: &str| params[rank][field].clone();
        assert_eq!(of(0, fields::OBJECTS), json!(1_000_000));
        assert_eq!(of(3, fields::OBJECTS), json!(1_000));
        assert_eq!(of(3, fields::MESHES), json!(1_000));
        assert_eq!(
            (of(3, fields::VIEWS), of(4, fields::VIEWS)),
            (json!(1), json!(8))
        );
        for (rank, case) in CASES.iter().enumerate() {
            assert_eq!(of(rank, CONE), json!(case.name != WITHOUT_CONE));
            assert_eq!(of(rank, SIZE_TEST), json!(case.name != WITHOUT_SIZE_TEST));
        }
    }

    /// One run under the threshold fails, whatever the median. Fault: the median read alone.
    #[test]
    fn one_run_under_the_threshold_fails() {
        let holds = |fps: &[f64]| {
            verdict(&cases(fps, 40.0), &read())["largest_holds_the_least"] == json!(true)
        };
        assert!(holds(&[61.0, 70.0, 80.0]));
        assert!(!holds(&[59.0, 70.0, 80.0]));
    }

    /// Each pass has its time of the card, read over the runs that timed it; one never timed apart has
    /// none. Faults: the pass of one run alone left out; a zero for a pass without a time.
    #[test]
    fn each_pass_has_its_time_of_the_card() {
        let run = |passes: Value| json!({ fields::CARD: { fields::CARD_NS: { fields::MEDIAN: 30.0 }, fields::CARD_PASSES: passes } });
        let timed = |nanos: f64| json!({ fields::MEDIAN: nanos });
        let runs = [
            run(json!({ "cull": timed(10.0), "draw": null })),
            run(json!({ "cull": timed(14.0), "shade": timed(5.0), "draw": null })),
            json!({ fields::CARD: { fields::CARD_WHY: "none" } }),
        ];
        let read = together(&runs);
        assert_eq!(read[fields::CARD_NS]["worst"], json!(30.0));
        assert_eq!(read[fields::CARD_WHY], json!("none"));
        let passes = &read[fields::CARD_PASSES];
        assert_eq!(passes["cull"]["worst"], json!(14.0));
        assert_eq!(passes["shade"]["median"], json!(5.0));
        assert!(passes["draw"].is_null() && passes.as_object().is_some_and(|held| held.len() == 3));
    }

    /// The bound of the processor grows with the views, never with the scene; without a figure
    /// nothing holds. Faults: the bound of one view asked of eight; a case not measured that passes.
    #[test]
    fn the_processor_is_bounded_by_the_views() {
        let said = verdict(&cases(&[90.0], 70.0), &read());
        assert_eq!(said["processor_of_one_view_holds"], json!(false));
        assert_eq!(said["processor_of_several_views_holds"], json!(true));
        let none = verdict(&cases(&[], 0.0), &read());
        assert_eq!(none["largest_holds_the_least"], json!(false));
        assert_eq!(none["backface_cone"], json!("not_measured"));
    }
}
