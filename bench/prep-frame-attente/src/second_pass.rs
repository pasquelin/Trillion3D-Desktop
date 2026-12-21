//! The second pass of part A (spec 380, the choice of the maintainer of 2026-12-21): the ways
//! that hold the budget of Q-W1 on the first pass, and only those, run again with
//! `T3DD_PREP_FRAME_A_SECOND_PASS_WAITS` waits in every series (10⁵ by default, `002-boucle-d-image`
//! A22.7). A way is a form of one class of the waiting thread.

use crate::fields;
use serde_json::{Value, json};

/// The forms of one class of the waiting thread that the second pass runs.
#[derive(Debug, PartialEq, Eq)]
pub struct Ways {
    pub class: String,
    pub forms: Vec<String>,
}

/// One launch of the timed program in the second pass: its name (that of its files in the raw
/// folder) and its settings.
#[derive(Debug)]
pub struct Launch {
    pub name: String,
    pub params: Value,
}

/// The launches of the second pass: for every load, every class with ways, one launch of the
/// relative deadlines and one launch per grid rate, each with `waits` waits in every series.
///
/// `a` is the settings of part A as the first pass ran them. The series limit of the relative
/// launch is lifted to `waits` times the longest deadline, so that no series is cut short; a grid
/// runs alone in its launch for the least whole seconds that hold `waits` steps at its rate,
/// rather than every grid for the seconds the slowest rate needs.
pub fn launches(a: &Value, loads: &[(String, u64)], ways: &[Ways], waits: u64) -> Vec<Launch> {
    let deadlines: Vec<u64> = numbers(&a[fields::DEADLINES_NS]);
    let rates: Vec<u64> = numbers(&a[fields::GRID_HZ]);
    let longest = deadlines.iter().copied().max().unwrap_or(0);
    let mut out = Vec::new();
    for (load, threads) in loads {
        for way in ways {
            let base = |deadlines_ns: &[u64], grid_hz: &[u64]| {
                let mut params = a.clone();
                params[fields::LOAD] = json!(load);
                params[fields::LOAD_THREADS] = json!(threads);
                params[fields::CONDUCTOR_CLASSES] = json!([way.class]);
                params[fields::FORMS] = json!(way.forms);
                params[fields::WAITS] = json!(waits);
                params[fields::DEADLINES_NS] = json!(deadlines_ns);
                params[fields::GRID_HZ] = json!(grid_hz);
                params
            };
            if !deadlines.is_empty() {
                let mut params = base(&deadlines, &[]);
                params[fields::SERIES_LIMIT_NS] = json!(waits.saturating_mul(longest));
                out.push(Launch {
                    name: format!("a2-{load}-{}-relative", way.class),
                    params,
                });
            }
            for &hz in &rates {
                let mut params = base(&[], &[hz]);
                params[fields::GRID_SECONDS] = json!(waits.div_ceil(hz));
                out.push(Launch {
                    name: format!("a2-{load}-{}-grid-{hz}", way.class),
                    params,
                });
            }
        }
    }
    out
}

/// A list of whole numbers of the settings; empty when it is not one.
fn numbers(list: &Value) -> Vec<u64> {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn part_a() -> Value {
        json!({
            "forms": ["W1", "W3-25", "W5"],
            "conductor_classes": ["unset", "critical"],
            "deadlines_ns": [1_000_000, 33_333_333],
            "waits": 1000,
            "series_limit_ns": 40_000_000_000_u64,
            "grid_hz": [30, 240],
            "grid_seconds": 34,
        })
    }

    fn ways() -> Vec<Ways> {
        vec![Ways {
            class: "critical".into(),
            forms: vec!["W1".into(), "W5".into()],
        }]
    }

    /// One launch of the relative deadlines and one per rate, for each load and class with
    /// ways, the class and the forms cut to the ways.
    #[test]
    fn the_second_pass_runs_only_the_ways_that_hold() {
        let loads = [("A-repos".to_owned(), 0), ("A-charge".to_owned(), 8)];
        let made = launches(&part_a(), &loads, &ways(), 100_000);
        let names: Vec<&str> = made.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "a2-A-repos-critical-relative",
                "a2-A-repos-critical-grid-30",
                "a2-A-repos-critical-grid-240",
                "a2-A-charge-critical-relative",
                "a2-A-charge-critical-grid-30",
                "a2-A-charge-critical-grid-240",
            ]
        );
        for launch in &made {
            assert_eq!(launch.params["conductor_classes"], json!(["critical"]));
            assert_eq!(launch.params["forms"], json!(["W1", "W5"]));
            assert_eq!(launch.params["waits"], json!(100_000));
        }
        assert_eq!(made[3].params["load"], json!("A-charge"));
        assert_eq!(made[3].params["load_threads"], json!(8));
        assert!(launches(&part_a(), &loads, &[], 100_000).is_empty());
    }

    /// No series of the second pass is cut short: the longest relative deadline gets every wait
    /// asked within the series limit, and every grid at least as many steps.
    #[test]
    fn every_series_of_the_second_pass_gets_its_waits() {
        let loads = [("A-repos".to_owned(), 0)];
        let waits = 100_000;
        let made = launches(&part_a(), &loads, &ways(), waits);
        let relative = &made[0].params;
        assert_eq!(relative["grid_hz"], json!([]));
        assert_eq!(relative["deadlines_ns"], json!([1_000_000, 33_333_333]));
        let limit = relative["series_limit_ns"].as_u64().unwrap_or(0);
        assert!(limit / 33_333_333 >= waits, "{limit}");
        for (launch, hz) in made[1..].iter().zip([30, 240]) {
            assert_eq!(launch.params["deadlines_ns"], json!([]));
            assert_eq!(launch.params["grid_hz"], json!([hz]));
            let seconds = launch.params["grid_seconds"].as_u64().unwrap_or(0);
            assert!(seconds * hz >= waits, "{hz} Hz: {seconds} s");
            assert!(
                (seconds - 1) * hz < waits,
                "{hz} Hz: {seconds} s, more than needed"
            );
        }
    }
}
