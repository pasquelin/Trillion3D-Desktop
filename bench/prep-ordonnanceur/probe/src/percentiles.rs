//! The percentiles every summary of the bench writes, in their order, which the probe and the
//! command write the same way (`#[path]`): written once.

use bench_runner::{LOWER_QUARTILE, MEDIAN, P10, P90, P99, P999, UPPER_QUARTILE};
use core::ops::Sub;
use serde_json::{Map, Value};

/// Fixed (format): each percentile of a summary with its key, in the order a result writes them:
/// p10, the first quartile, the median, the third quartile, p90, p99 and p99.9.
const PERCENTILES: [(&str, f64); 7] = [
    ("p10", P10),
    ("q1", LOWER_QUARTILE),
    ("p50", MEDIAN),
    ("q3", UPPER_QUARTILE),
    ("p90", P90),
    ("p99", P99),
    ("p999", P999),
];
/// Fixed (format): the places of the first and the third quartile in [`PERCENTILES`], whose gap
/// is the interquartile range.
const QUARTILE_PLACES: (usize, usize) = (1, 3);

/// Adds to `out`, after what it holds, each percentile that `quantile` reads (`quantile(0.5)`, the
/// median), then `max`, then the interquartile range `iqr`, the gap of the two quartiles read
/// with the others; each value as `quantile` gives it, a whole number from a histogram, a real
/// from sorted values.
pub fn add_percentiles<T>(out: &mut Map<String, Value>, quantile: &dyn Fn(f64) -> T, max: Value)
where
    T: Copy + Sub<Output = T> + Into<Value>,
{
    let values = PERCENTILES.map(|(_, rank)| quantile(rank));
    for ((key, _), value) in PERCENTILES.iter().zip(values) {
        out.insert((*key).into(), value.into());
    }
    out.insert("max".into(), max);
    let (q1, q3) = QUARTILE_PLACES;
    out.insert("iqr".into(), (values[q3] - values[q1]).into());
}
