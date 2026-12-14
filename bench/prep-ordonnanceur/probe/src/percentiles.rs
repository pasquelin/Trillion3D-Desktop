//! The percentiles every summary of the bench writes, in their order, which the probe and the
//! command write the same way (`#[path]`): written once.

use core::ops::Sub;
use serde_json::{Map, Value};

/// Fixed (format): each percentile of a summary with its key, in the order a result writes them:
/// p10, the first quartile, the median, the third quartile, p90, p99 and p99.9.
const PERCENTILES: [(&str, f64); 7] = [
    ("p10", 0.10),
    ("q1", 0.25),
    ("p50", 0.50),
    ("q3", 0.75),
    ("p90", 0.90),
    ("p99", 0.99),
    ("p999", 0.999),
];
/// Fixed (math): the quantiles of the first and the third quartile, whose gap is the
/// interquartile range.
const QUARTILES: (f64, f64) = (0.25, 0.75);

/// Adds to `out`, after what it holds, each percentile that `quantile` reads (`quantile(0.5)`, the
/// median), then `max`, then the interquartile range `iqr`; each value as `quantile` gives it, a
/// whole number from a histogram, a real from sorted values.
pub fn add_percentiles<T>(out: &mut Map<String, Value>, quantile: &dyn Fn(f64) -> T, max: Value)
where
    T: Copy + Sub<Output = T> + Into<Value>,
{
    for (key, rank) in PERCENTILES {
        out.insert(key.into(), quantile(rank).into());
    }
    out.insert("max".into(), max);
    out.insert(
        "iqr".into(),
        (quantile(QUARTILES.1) - quantile(QUARTILES.0)).into(),
    );
}
