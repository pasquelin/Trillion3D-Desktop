//! Part F: a sum of `f32` whose result does not depend on the size of the chunks. A column cut
//! into chunks of a power of two of rows; three sums:
//!
//! - (a) in sequence: row after row in each chunk, then the chunks in order;
//! - (b) by pairs aligned on the row's rank: row 2i with row 2i+1, then the pairs two by two;
//!   each chunk computes the node of the tree that covers it, then the chunks' nodes are
//!   combined by the same tree. A row absent at the end lets the other branch pass, without an
//!   addition. Written first simply (recursive halves), then level by level so that the
//!   compiler may vectorise the addition of neighbours;
//! - (c) in sequence in `f64`.
//!
//! The reference of precision is the exact sum, rounded once to `f64` (an accumulator of whole
//! numbers, untimed). On one thread, or on the persistent workers (each a contiguous range of
//! chunks, each chunk's result in its own slot, the slots read in order).

use crate::data::mixed_floats;
use crate::kernel::{Case, Kernel, Metric};
use crate::pool::{CacheLine, Pool, Task};
use atomic_refcell::AtomicRefCell;
use serde_json::{Value, json};
use std::hint::black_box;
use std::sync::Arc;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};

/// The three sums, (b) in two writings.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Sum {
    Sequential,
    PairwiseSimple,
    PairwiseLevels,
    SequentialF64,
}

impl Sum {
    pub const ALL: [Sum; 4] = [
        Sum::Sequential,
        Sum::PairwiseSimple,
        Sum::PairwiseLevels,
        Sum::SequentialF64,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Sum::Sequential => "a-sequential",
            Sum::PairwiseSimple => "b-pairwise-simple",
            Sum::PairwiseLevels => "b-pairwise-levels",
            Sum::SequentialF64 => "c-sequential-f64",
        }
    }
}

/// The node of the tree over `values`, a run of at most `size` rows starting at a multiple of
/// `size` (a power of two): recursive halves, an absent half passing the other.
pub fn pairwise_simple(values: &[f32], size: usize) -> f32 {
    if size <= 1 || values.len() <= 1 {
        return values.first().copied().unwrap_or(0.0);
    }
    let half = size / 2;
    if values.len() <= half {
        return pairwise_simple(values, half);
    }
    let (left, right) = values.split_at(half);
    pairwise_simple(left, half) + pairwise_simple(right, half)
}

/// One level of the tree: each pair of neighbours added, an odd last row passed up.
#[inline(never)]
pub fn pair_level(source: &[f32], target: &mut Vec<f32>) {
    target.clear();
    let (pairs, rest) = source.as_chunks::<2>();
    target.extend(pairs.iter().map(|[a, b]| a + b));
    target.extend_from_slice(rest);
}

/// The same node, level by level, in two buffers kept by the caller.
pub fn pairwise_levels(values: &[f32], a: &mut Vec<f32>, b: &mut Vec<f32>) -> f32 {
    if values.len() <= 1 {
        return values.first().copied().unwrap_or(0.0);
    }
    pair_level(values, a);
    while a.len() > 1 {
        pair_level(a, b);
        std::mem::swap(a, b);
    }
    a.first().copied().unwrap_or(0.0)
}

#[inline(never)]
fn sequential(values: &[f32]) -> f32 {
    values.iter().fold(0.0f32, |s, &x| s + x)
}

#[inline(never)]
fn sequential_f64(values: &[f32]) -> f64 {
    values.iter().fold(0.0f64, |s, &x| s + f64::from(x))
}

/// The exact sum of `values`, rounded once to `f64`: every value as a whole number of the
/// smallest unit among them, added in 128 bits. `None` if their range of magnitudes does not
/// fit (it does for the data of the bench: the command bounds the decimal exponents of F).
pub fn exact_sum(values: &[f32]) -> Option<f64> {
    let parts = |x: f32| -> (i64, i32) {
        let bits = x.to_bits();
        let exponent = ((bits >> 23) & 0xff) as i32;
        let fraction = i64::from(bits & 0x7f_ffff);
        let (mantissa, power) = if exponent == 0 {
            (fraction, -149)
        } else {
            (fraction | 0x80_0000, exponent - 150)
        };
        (if bits >> 31 == 1 { -mantissa } else { mantissa }, power)
    };
    // The least and the most power among the values that are not zero, in one pass.
    let Some((least, most)) = values
        .iter()
        .filter(|x| **x != 0.0)
        .map(|&x| parts(x).1)
        .fold(None, |range: Option<(i32, i32)>, p| {
            Some(range.map_or((p, p), |(low, high)| (low.min(p), high.max(p))))
        })
    else {
        // No value but zeros (or none at all): the sum is zero, exactly.
        return Some(0.0);
    };
    // 24 bits of mantissa, the spread of powers, and room for the count of values.
    if (most - least) + 24 + 64 - (values.len() as u64).leading_zeros() as i32 >= 126 {
        return None;
    }
    let mut total: i128 = 0;
    for &x in values {
        if x != 0.0 {
            let (m, p) = parts(x);
            total += i128::from(m) << (p - least);
        }
    }
    // One rounding to f64, then a power of two: exact.
    Some(total as f64 * 2f64.powi(least))
}

/// The two buffers of the sum by levels, one pair per worker, each pair on its own line of
/// cache (each level rewrites the lengths of its buffers).
type Scratch = CacheLine<AtomicRefCell<(Vec<f32>, Vec<f32>)>>;

/// What a sum's work is: the column, its chunks (shared by every sum and number of threads at
/// one chunk size), the slots of the chunks' results.
struct Column {
    chunks: Arc<Vec<Vec<f32>>>,
    rows_per_chunk: usize,
    slots: Vec<AtomicU64>,
    scratch: Vec<Scratch>,
    sum: Sum,
}

impl Column {
    /// The result of chunk `c`, as the bits of an `f64` (an `f32` widened exactly).
    fn chunk(&self, c: usize, scratch: &mut (Vec<f32>, Vec<f32>)) -> u64 {
        let values = self.chunks.get(c).map_or(&[][..], Vec::as_slice);
        match self.sum {
            Sum::Sequential => f64::from(sequential(values)).to_bits(),
            Sum::PairwiseSimple => {
                f64::from(pairwise_simple(values, self.rows_per_chunk)).to_bits()
            }
            Sum::PairwiseLevels => {
                f64::from(pairwise_levels(values, &mut scratch.0, &mut scratch.1)).to_bits()
            }
            Sum::SequentialF64 => sequential_f64(values).to_bits(),
        }
    }

    /// The chunks' results combined in order.
    fn combine(&self, nodes: &mut Vec<f32>, scratch: &mut (Vec<f32>, Vec<f32>)) -> f64 {
        let load = |s: &AtomicU64| f64::from_bits(s.load(Ordering::Relaxed));
        match self.sum {
            Sum::SequentialF64 => self.slots.iter().fold(0.0f64, |t, s| t + load(s)),
            _ => {
                nodes.clear();
                // Narrowed back: each slot holds an f32 widened exactly.
                nodes.extend(self.slots.iter().map(|s| load(s) as f32));
                f64::from(match self.sum {
                    Sum::Sequential => sequential(nodes),
                    Sum::PairwiseSimple => pairwise_simple(nodes, nodes.len().next_power_of_two()),
                    _ => pairwise_levels(nodes, &mut scratch.0, &mut scratch.1),
                })
            }
        }
    }
}

struct Workers {
    column: Arc<Column>,
}

impl Task for Workers {
    fn run(&self, worker: usize, workers: usize) {
        let c = &self.column;
        let count = c.chunks.len();
        let Some(cell) = c.scratch.get(worker) else {
            return;
        };
        let Ok(mut scratch) = cell.try_borrow_mut() else {
            return;
        };
        for i in worker * count / workers..(worker + 1) * count / workers {
            if let Some(slot) = c.slots.get(i) {
                slot.store(c.chunk(i, &mut scratch), Ordering::Relaxed);
            }
        }
    }
}

struct SumKernel {
    column: Arc<Column>,
    /// The workers and the task they share, made once.
    pool: Option<(Pool, Arc<dyn Task>)>,
    nodes: Vec<f32>,
    scratch: (Vec<f32>, Vec<f32>),
    n: usize,
    expected: f64,
    /// The exact sum, read outside the timed region (the facts).
    exact: f64,
    last: Option<f64>,
}

impl SumKernel {
    fn pass(&mut self) -> f64 {
        match &self.pool {
            Some((pool, task)) => {
                let _ = pool.run(task);
            }
            None => {
                for i in 0..self.column.chunks.len() {
                    let r = self.column.chunk(i, &mut self.scratch);
                    if let Some(slot) = self.column.slots.get(i) {
                        slot.store(r, Ordering::Relaxed);
                    }
                }
            }
        }
        self.column.combine(&mut self.nodes, &mut self.scratch)
    }
}

impl Kernel for SumKernel {
    fn metrics(&self) -> Vec<Metric> {
        vec![Metric::new("pass", "row", self.n)]
    }

    fn run(&mut self, passes: u64, times: &mut [Duration]) {
        let start = Instant::now();
        for _ in 0..passes {
            let r = self.pass();
            self.last = Some(black_box(r));
        }
        if let Some(t) = times.first_mut() {
            *t += start.elapsed();
        }
    }

    fn check(&mut self) -> Result<(), String> {
        match self.last {
            Some(r) if r.to_bits() == self.expected.to_bits() => Ok(()),
            got => Err(format!("sum {got:?}, expected {}", self.expected)),
        }
    }

    fn facts(&mut self) -> Value {
        let r = self.last.unwrap_or(f64::NAN);
        json!({
            "result": r,
            "result_bits": format!("{:016x}", r.to_bits()),
            "exact": self.exact,
            "relative_error": ((r - self.exact) / self.exact).abs(),
        })
    }
}

/// The expected result of `sum` over `values` cut in chunks of `rows`, computed directly: for
/// (b), the tree over the whole column, which does not know the chunks.
fn expected(values: &[f32], rows: usize, sum: Sum) -> f64 {
    match sum {
        Sum::Sequential => f64::from(sequential(
            &values.chunks(rows).map(sequential).collect::<Vec<_>>(),
        )),
        Sum::PairwiseSimple | Sum::PairwiseLevels => {
            f64::from(pairwise_simple(values, values.len().next_power_of_two()))
        }
        Sum::SequentialF64 => values
            .chunks(rows)
            .map(sequential_f64)
            .fold(0.0, |t, x| t + x),
    }
}

/// The cases of F for `n` rows at one chunk size (`rows` per chunk), at each number of threads
/// of `threads` (1: no workers); the column drawn and cut once, shared by every case.
pub fn cases(
    n: usize,
    seed: u64,
    exponent: f64,
    rows: usize,
    label: &str,
    threads: &[usize],
) -> Result<Vec<Case>, String> {
    let values = mixed_floats(n, seed, exponent);
    let exact = exact_sum(&values).ok_or(
        "F: the magnitudes of the column span more than the exact sum holds; lower the exponent",
    )?;
    let rows = rows.max(1);
    let chunks: Arc<Vec<Vec<f32>>> = Arc::new(values.chunks(rows).map(<[f32]>::to_vec).collect());
    let mut cases = Vec::new();
    for &threads in threads {
        for sum in Sum::ALL {
            let column = Arc::new(Column {
                chunks: Arc::clone(&chunks),
                rows_per_chunk: rows,
                slots: (0..chunks.len()).map(|_| AtomicU64::new(0)).collect(),
                scratch: (0..threads)
                    .map(|_| {
                        CacheLine(AtomicRefCell::new((
                            Vec::with_capacity(rows),
                            Vec::with_capacity(rows),
                        )))
                    })
                    .collect(),
                sum,
            });
            let pool = if threads > 1 {
                let task: Arc<dyn Task> = Arc::new(Workers {
                    column: Arc::clone(&column),
                });
                Some((Pool::new(threads, None)?, task))
            } else {
                None
            };
            cases.push(Case {
                part: "F",
                op: "F",
                n,
                candidate: "safe-rust",
                form: format!("{}@{threads}-threads@{label}", sum.name()),
                how: "reference loop: the chunks of a column of f32, each chunk's result in its slot, the slots combined in order",
                config: json!({ "sum": sum.name(), "threads": threads, "rows_per_chunk": rows, "chunk": label }),
                kernel: Box::new(SumKernel {
                    column,
                    pool,
                    nodes: Vec::with_capacity(n.div_ceil(rows)),
                    scratch: (Vec::with_capacity(rows), Vec::with_capacity(rows)),
                    n,
                    expected: expected(&values, rows, sum),
                    exact,
                    last: None,
                }),
                classes: None,
            });
        }
    }
    Ok(cases)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_pairwise_sum_does_not_depend_on_the_chunks_or_the_threads() {
        let values = mixed_floats(10_000, 9, 6.0);
        let whole = pairwise_simple(&values, values.len().next_power_of_two());
        let (mut a, mut b) = (Vec::new(), Vec::new());
        assert_eq!(
            pairwise_levels(&values, &mut a, &mut b).to_bits(),
            whole.to_bits()
        );
        for rows in [64, 1024, 4096] {
            for threads in [1, 3] {
                for sum in [Sum::PairwiseSimple, Sum::PairwiseLevels] {
                    let mut cases =
                        cases(10_000, 9, 6.0, rows, "t", &[threads]).unwrap_or_default();
                    let case = cases.iter_mut().find(|c| c.form.starts_with(sum.name()));
                    assert!(case.is_some());
                    let Some(case) = case else { return };
                    let mut times = [Duration::ZERO];
                    case.kernel.run(2, &mut times);
                    assert!(case.kernel.check().is_ok(), "{}", case.id());
                    assert_eq!(case.kernel.facts()["result"], json!(f64::from(whole)));
                }
            }
        }
    }

    #[test]
    fn the_exact_sum_is_exact() {
        assert_eq!(
            exact_sum(&[1.0e6, 1.0e-6, -1.0e6]),
            Some(f64::from(1.0e-6f32))
        );
        assert_eq!(
            exact_sum(&[0.1, 0.2]),
            Some(f64::from(0.1f32) + f64::from(0.2f32))
        );
        assert_eq!(exact_sum(&[f32::MAX, f32::MIN_POSITIVE]), None);
        assert_eq!(exact_sum(&[0.0, -0.0]), Some(0.0));
        assert_eq!(exact_sum(&[]), Some(0.0));
    }

    #[test]
    fn every_sum_checks() {
        let cases = cases(5000, 1, 6.0, 256, "t", &[1, 4]).unwrap_or_default();
        assert_eq!(cases.len(), 2 * Sum::ALL.len());
        for mut case in cases {
            let mut times = [Duration::ZERO];
            case.kernel.run(2, &mut times);
            assert!(case.kernel.check().is_ok(), "{}", case.id());
        }
    }

    #[test]
    fn the_cases_of_too_wide_a_column_are_refused() {
        assert!(cases(5000, 1, 30.0, 256, "t", &[1]).is_err());
    }
}
