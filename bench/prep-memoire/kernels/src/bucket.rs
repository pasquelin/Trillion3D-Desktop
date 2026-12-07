//! How a bucket of a histogram of the loads is read: written once, for the loads
//! (`harness.rs`) and for the command, which includes this file to read their output
//! (`src/main.rs`).

/// The value a bucket of a histogram stands for, from `lower` to `upper` (excluded): an exact
/// bucket (one ns wide) is its own value; a wider one, its middle.
pub fn bucket_value(lower: u64, upper: u64) -> f64 {
    if upper.saturating_sub(lower) == 1 {
        lower as f64
    } else {
        (lower + upper) as f64 / 2.0
    }
}
