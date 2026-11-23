//! An output ranged by block (§3.18): one case per block of the plan, written by the batch that
//! treats that block, read back in the order of the blocks. The blocks do not depend on the
//! number of participants — only their grouping in batches does, which never changes the
//! order of reading — so what is read is the same at 1, 2 or 256 workers: a sum of floats, an
//! ordered list, the first found. Not tied to the scheduler nor to a run: whoever holds it owns
//! it; `begin` at a barrier starts a round, without allocation under the capacity.

use core::fmt;
use core::sync::atomic::{AtomicBool, AtomicU32, Ordering};

use atomic_refcell::{AtomicRef, AtomicRefCell};
use t3dd_alloc::CacheAligned;
use t3dd_base::{ErrorCode, HasErrorCode};

use crate::graph::codes;

/// One case: its value, kept with its capacity from round to round, and whether this round
/// wrote it.
struct Case<T> {
    value: AtomicRefCell<T>,
    written: AtomicBool,
}

/// An output ranged by block (§3.18).
pub struct BlockOutput<T> {
    /// Each case alone on its line: two batches never share one.
    cases: Box<[CacheAligned<Case<T>>]>,
    /// The cases of this round.
    round: AtomicU32,
}

/// What an output ranged by block refuses.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum OutputError {
    /// More cases than its capacity: whoever has `&mut` makes it grow (`grow`), out of the
    /// steady state.
    NeedsGrowth {
        /// The cases asked.
        wanted: u32,
        /// The capacity.
        capacity: u32,
    },
    /// A case is still borrowed (`task.output_busy`): a fault of construction, never a wait.
    Busy,
    /// A block past the cases of this round (`task.output_out_of_range`).
    OutOfRange {
        /// The block.
        block: u32,
        /// The cases of the round.
        cases: u32,
    },
}

impl HasErrorCode for OutputError {
    fn code(&self) -> ErrorCode {
        match self {
            // Growing is no fault of the code that asks: the closest code is the busy one,
            // the output cannot take the round as it is.
            Self::NeedsGrowth { .. } | Self::Busy => codes::OUTPUT_BUSY,
            Self::OutOfRange { .. } => codes::OUTPUT_OUT_OF_RANGE,
        }
    }
}

impl fmt::Display for OutputError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::NeedsGrowth { wanted, capacity } => write!(
                f,
                "{wanted} cases asked of an output of {capacity}: whoever holds it in `&mut` makes it grow"
            ),
            Self::Busy => f.write_str("a case of the output is still borrowed"),
            Self::OutOfRange { block, cases } => {
                write!(f, "block {block} past the {cases} cases of this round")
            }
        }
    }
}

impl std::error::Error for OutputError {}

/// A case read back, in the order of the blocks.
pub struct BlockCase<'a, T> {
    /// Its block.
    pub block: u32,
    /// Whether this round wrote it (otherwise it holds what an earlier round left).
    pub written: bool,
    value: Option<AtomicRef<'a, T>>,
}

impl<T> BlockCase<'_, T> {
    /// Its value; `None` when a batch still holds it (a fault of construction: the reader
    /// reads after a barrier).
    pub fn value(&self) -> Option<&T> {
        self.value.as_deref()
    }
}

impl<T: Send> BlockOutput<T> {
    /// An output of `cases` cases, each made by `make`. Anyone makes it, off the frame: it
    /// allocates.
    pub fn with_capacity(cases: u32, mut make: impl FnMut() -> T) -> Self {
        Self {
            cases: (0..cases)
                .map(|_| {
                    CacheAligned(Case {
                        value: AtomicRefCell::new(make()),
                        written: AtomicBool::new(false),
                    })
                })
                .collect(),
            round: AtomicU32::new(0),
        }
    }

    /// Its capacity.
    pub fn capacity(&self) -> u32 {
        u32::try_from(self.cases.len()).unwrap_or(u32::MAX)
    }

    /// The cases of this round.
    pub fn cases(&self) -> u32 {
        self.round.load(Ordering::Acquire)
    }

    /// Starts a round of `cases` cases, all marked not written, without allocation: at a
    /// barrier (an exclusive node before the writers), or in the plan of the writer.
    ///
    /// # Errors
    ///
    /// `NeedsGrowth` past the capacity; `Busy` when a case is still borrowed.
    pub fn begin(&self, cases: u32) -> Result<(), OutputError> {
        let capacity = self.capacity();
        if cases > capacity {
            return Err(OutputError::NeedsGrowth {
                wanted: cases,
                capacity,
            });
        }
        for case in self.cases.iter().take(cases as usize) {
            if case.value.try_borrow_mut().is_err() {
                return Err(OutputError::Busy);
            }
            case.written.store(false, Ordering::Relaxed);
        }
        self.round.store(cases, Ordering::Release);
        Ok(())
    }

    /// Grows to `cases` cases, the new ones made by `make`: one allocation, out of the steady
    /// state (counted as such, like a new archetype).
    pub fn grow(&mut self, cases: u32, mut make: impl FnMut() -> T) {
        let have = self.cases.len();
        let wanted = cases as usize;
        if wanted <= have {
            return;
        }
        let mut grown = Vec::with_capacity(wanted);
        grown.extend(core::mem::take(&mut self.cases).into_vec());
        grown.extend((have..wanted).map(|_| {
            CacheAligned(Case {
                value: AtomicRefCell::new(make()),
                written: AtomicBool::new(false),
            })
        }));
        self.cases = grown.into_boxed_slice();
    }

    /// Writes the case of `block`, by the batch that treats it, alone to touch it.
    ///
    /// # Errors
    ///
    /// `OutOfRange` past the cases of the round; `Busy` when the case is borrowed.
    pub fn write<R>(&self, block: u32, f: impl FnOnce(&mut T) -> R) -> Result<R, OutputError> {
        let cases = self.round.load(Ordering::Acquire);
        let case = self
            .cases
            .get(block as usize)
            .filter(|_| block < cases)
            .ok_or(OutputError::OutOfRange { block, cases })?;
        let mut value = case.value.try_borrow_mut().map_err(|_| OutputError::Busy)?;
        let result = f(&mut value);
        case.written.store(true, Ordering::Relaxed);
        Ok(result)
    }

    /// The cases of the round, in the order of the blocks: by a node after the writers.
    pub fn read_in_order(&self) -> impl Iterator<Item = BlockCase<'_, T>> {
        let cases = self.round.load(Ordering::Acquire) as usize;
        self.cases
            .iter()
            .take(cases)
            .enumerate()
            .map(|(block, case)| BlockCase {
                block: u32::try_from(block).unwrap_or(u32::MAX),
                written: case.written.load(Ordering::Relaxed),
                value: case.value.try_borrow().ok(),
            })
    }
}

#[cfg(test)]
mod tests {
    use super::{BlockOutput, OutputError};

    #[test]
    fn a_round_reads_back_in_the_order_of_the_blocks() {
        let mut output = BlockOutput::with_capacity(4, || 0.0_f64);
        assert_eq!(output.begin(3), Ok(()));
        for block in [2, 0, 1] {
            assert_eq!(
                output.write(block, |value| *value = f64::from(block) + 0.5),
                Ok(())
            );
        }
        assert_eq!(
            output.write(3, |_| ()),
            Err(OutputError::OutOfRange { block: 3, cases: 3 })
        );
        let read: Vec<f64> = output
            .read_in_order()
            .filter_map(|case| case.value().copied())
            .collect();
        assert_eq!(read, [0.5, 1.5, 2.5]);
        assert_eq!(
            output.begin(6),
            Err(OutputError::NeedsGrowth {
                wanted: 6,
                capacity: 4
            })
        );
        output.grow(6, || 0.0);
        assert_eq!(output.begin(6), Ok(()));
        assert!(output.read_in_order().all(|case| !case.written));
    }

    #[test]
    fn a_case_borrowed_refuses_the_round() {
        let output = BlockOutput::with_capacity(2, || 0_u32);
        assert_eq!(output.begin(2), Ok(()));
        let held = output.read_in_order().next();
        assert!(held.is_some());
        // A reader still holds a case: a new round would mark it under its eyes.
        assert_eq!(output.begin(2), Err(OutputError::Busy));
        drop(held);
        assert_eq!(output.begin(2), Ok(()));
    }
}
