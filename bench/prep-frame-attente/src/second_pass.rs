//! The second pass of part A (spec 380, the choices of the maintainer of 2026-12-21): one way,
//! the one that becomes the default (the least cost among the ways that hold the budget of Q-W1 on
//! the first pass), runs again once, with `T3DD_PREP_FRAME_A_SECOND_PASS_WAITS` waits in every
//! series (10⁵ by default, `002-boucle-d-image` A22.7), and only under the load of the same class
//! (command 2 of the fiche). A way is a form of one class of the waiting thread.

use crate::{fields, rules};
use bench_runner::NANOS_PER_SECOND;
use serde_json::{Value, json};

/// The classes of the load threads under which the second pass runs: every load thread in
/// `critical`, the class of the conductor of the engine (`frame.md` §3.5), which is command 2 of
/// the fiche. Under any other load (commands 1 and 3, the published measure) it runs nothing.
pub const SAME_CLASS_LOAD: [&str; 1] = [fields::CRITICAL];

/// Whether the second pass runs under the load threads of `load_classes`.
pub fn runs_under(load_classes: &[&str]) -> bool {
    load_classes == SAME_CLASS_LOAD
}

/// A way that holds the budget of Q-W1 on the first pass, with what chooses among them: its cost
/// (the share of a core at the step rate, the highest of the loads the budget reads) and its
/// worst delays.
#[derive(Debug, Clone, PartialEq)]
pub struct Way {
    pub class: String,
    pub form: String,
    pub cost: f64,
    pub worst_p99_9_ns: f64,
    pub worst_p99_ns: f64,
}

impl Way {
    /// The way as the result writes it.
    pub fn published(&self) -> Value {
        json!({
            fields::CLASS: self.class,
            fields::FORM: self.form,
            "cpu_share_of_a_core_at_step_rate": self.cost,
            "worst_p99_9_ns": self.worst_p99_9_ns,
            "worst_p99_ns": self.worst_p99_ns,
        })
    }
}

/// One launch of the timed program in the second pass: its name (that of its files in the raw
/// folder) and its settings.
#[derive(Debug)]
pub struct Launch {
    pub name: String,
    pub params: Value,
}

/// The launches of the second pass: for every load, one launch of the relative deadlines and one
/// launch per grid rate, each of the one `way`, with `waits` waits in every series. Only the
/// deadlines and the grid steps Q-W1 reads ([`rules::reads_the_deadline`]) run: a series outside
/// its window would take hours that no rule reads.
///
/// `a` is the settings of part A as the first pass ran them. The series limit of the relative
/// launch is lifted to `waits` times the longest deadline, so that no series is cut short; a grid
/// runs alone in its launch for the least whole seconds that hold `waits` steps at its rate,
/// rather than every grid for the seconds the slowest rate needs.
pub fn launches(a: &Value, loads: &[(String, u64)], way: &Way, waits: u64) -> Vec<Launch> {
    let deadlines: Vec<u64> = numbers(&a[fields::DEADLINES_NS])
        .filter(|&d| rules::reads_the_deadline(d))
        .collect();
    let rates: Vec<u64> = numbers(&a[fields::GRID_HZ])
        .filter(|&hz| {
            NANOS_PER_SECOND
                .checked_div(hz)
                .is_some_and(rules::reads_the_deadline)
        })
        .collect();
    let longest = deadlines.iter().copied().max().unwrap_or(0);
    let mut out = Vec::new();
    for (load, threads) in loads {
        let base = |deadlines_ns: &[u64], grid_hz: &[u64]| {
            let mut params = a.clone();
            params[fields::LOAD] = json!(load);
            params[fields::LOAD_THREADS] = json!(threads);
            params[fields::CONDUCTOR_CLASSES] = json!([way.class]);
            params[fields::FORMS] = json!([way.form]);
            params[fields::WAITS] = json!(waits);
            params[fields::DEADLINES_NS] = json!(deadlines_ns);
            params[fields::GRID_HZ] = json!(grid_hz);
            params
        };
        let named = format!("a2-{load}-{}-{}", way.class, way.form);
        if !deadlines.is_empty() {
            let mut params = base(&deadlines, &[]);
            params[fields::SERIES_LIMIT_NS] = json!(waits.saturating_mul(longest));
            out.push(Launch {
                name: format!("{named}-relative"),
                params,
            });
        }
        for &hz in &rates {
            let mut params = base(&[], &[hz]);
            params[fields::GRID_SECONDS] = json!(waits.div_ceil(hz));
            out.push(Launch {
                name: format!("{named}-grid-{hz}"),
                params,
            });
        }
    }
    out
}

/// The whole numbers of a list of the settings; none when it is not one.
fn numbers(list: &Value) -> impl Iterator<Item = u64> + '_ {
    list.as_array()
        .into_iter()
        .flatten()
        .filter_map(Value::as_u64)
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

    fn way() -> Way {
        Way {
            class: "critical".into(),
            form: "W5".into(),
            cost: 0.001,
            worst_p99_9_ns: 900_000.0,
            worst_p99_ns: 100_000.0,
        }
    }

    /// One launch of the relative deadlines and one per rate, for each load, the class and the
    /// forms cut to the one way chosen.
    #[test]
    fn the_second_pass_runs_the_chosen_way_only() {
        let loads = [("A-repos".to_owned(), 0), ("A-charge".to_owned(), 8)];
        let made = launches(&part_a(), &loads, &way(), 100_000);
        let names: Vec<&str> = made.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "a2-A-repos-critical-W5-relative",
                "a2-A-repos-critical-W5-grid-30",
                "a2-A-repos-critical-W5-grid-240",
                "a2-A-charge-critical-W5-relative",
                "a2-A-charge-critical-W5-grid-30",
                "a2-A-charge-critical-W5-grid-240",
            ]
        );
        for launch in &made {
            assert_eq!(launch.params["conductor_classes"], json!(["critical"]));
            assert_eq!(launch.params["forms"], json!(["W5"]));
            assert_eq!(launch.params["waits"], json!(100_000));
        }
        assert_eq!(made[3].params["load"], json!("A-charge"));
        assert_eq!(made[3].params["load_threads"], json!(8));
    }

    /// The second pass runs under the load of the same class (command 2) and under no other:
    /// neither the load with no class (command 1) nor the mixed one (command 3).
    #[test]
    fn the_second_pass_runs_under_the_load_of_the_same_class_only() {
        assert!(runs_under(&["critical"]));
        assert!(!runs_under(&["unset"]));
        assert!(!runs_under(&["unset", "critical"]));
        assert!(!runs_under(&["fifo"]));
    }

    /// The second pass runs only the deadlines and the grid steps Q-W1 reads: neither 0.5 ms nor
    /// 100 ms, nor a grid whose step falls outside 1 to 33 ms.
    #[test]
    fn the_second_pass_runs_only_what_the_rule_reads() {
        let mut a = part_a();
        a["deadlines_ns"] = json!([500_000, 1_000_000, 33_333_333, 100_000_000]);
        a["grid_hz"] = json!([20, 30, 240, 2_000]);
        let loads = [("A-repos".to_owned(), 0)];
        let made = launches(&a, &loads, &way(), 100_000);
        let names: Vec<&str> = made.iter().map(|l| l.name.as_str()).collect();
        assert_eq!(
            names,
            [
                "a2-A-repos-critical-W5-relative",
                "a2-A-repos-critical-W5-grid-30",
                "a2-A-repos-critical-W5-grid-240",
            ]
        );
        assert_eq!(
            made[0].params["deadlines_ns"],
            json!([1_000_000, 33_333_333])
        );
        assert_eq!(
            made[0].params["series_limit_ns"],
            json!(100_000_u64 * 33_333_333)
        );
    }

    /// No series of the second pass is cut short: the longest relative deadline gets every wait
    /// asked within the series limit, and every grid at least as many steps.
    #[test]
    fn every_series_of_the_second_pass_gets_its_waits() {
        let loads = [("A-repos".to_owned(), 0)];
        let waits = 100_000;
        let made = launches(&part_a(), &loads, &way(), waits);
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
