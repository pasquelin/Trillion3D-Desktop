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

impl<T> Case<T> {
    /// A case of `value`, not written, alone on its line.
    fn aligned(value: T) -> CacheAligned<Self> {
        CacheAligned(Self {
            value: AtomicRefCell::new(value),
            written: AtomicBool::new(false),
        })
    }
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
            Self::NeedsGrowth { .. } => codes::OUTPUT_NEEDS_GROWTH,
            Self::Busy => codes::OUTPUT_BUSY,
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

/// The cases of an output while it grows, out of it: put back in it whatever ends the growth —
/// its end, a room refused, a panic of `make`.
struct Regrowing<'a, T> {
    output: &'a mut Box<[CacheAligned<Case<T>>]>,
    cases: Vec<CacheAligned<Case<T>>>,
}

impl<T> Drop for Regrowing<'_, T> {
    fn drop(&mut self) {
        *self.output = core::mem::take(&mut self.cases).into_boxed_slice();
    }
}

impl<T: Send> BlockOutput<T> {
    /// An output of `cases` cases, each made by `make`: an empty output, then `grow`. Anyone
    /// makes it, off the frame: it allocates. Its room refused (past the address space of the
    /// target, or by the allocator), its capacity is zero and `make` is never called: the
    /// refusal reads at the next round, `begin` giving `NeedsGrowth`.
    pub fn with_capacity(cases: u32, make: impl FnMut() -> T) -> Self {
        let mut output = Self {
            cases: Box::default(),
            round: AtomicU32::new(0),
        };
        output.grow(cases, make);
        output
    }

    /// Its capacity.
    pub fn capacity(&self) -> u32 {
        t3dd_base::noise::saturated_u32(self.cases.len())
    }

    /// The bytes its cases hold, each alone on its line: what its owner counts its memory by.
    pub fn room(&self) -> usize {
        core::mem::size_of_val(&*self.cases)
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
        self.check_room(cases)?;
        // Every case checked before any is marked: a refused round leaves the last one whole.
        let round = self.cases.get(..cases as usize).unwrap_or(&[]);
        if round
            .iter()
            .any(|case| case.value.try_borrow_mut().is_err())
        {
            return Err(OutputError::Busy);
        }
        for case in round {
            case.written.store(false, Ordering::Relaxed);
        }
        self.round.store(cases, Ordering::Release);
        Ok(())
    }

    /// Grows to `cases` cases, the new ones made by `make`: one allocation, out of the steady
    /// state. Its room refused (past the address space of the target, or by the allocator),
    /// nothing changes — its cases, their values and its capacity stay — and `make` is never
    /// called: the refusal reads at the next round, `begin` giving `NeedsGrowth`. A panic of
    /// `make` leaves the cases kept and those made already.
    pub fn grow(&mut self, cases: u32, mut make: impl FnMut() -> T) {
        let have = self.cases.len();
        let wanted = cases as usize;
        if wanted <= have {
            return;
        }
        // The cases kept move with their allocation, grown in place when it can; whatever
        // follows, the guard puts them back.
        let kept = core::mem::take(&mut self.cases).into_vec();
        let mut regrowing = Regrowing {
            output: &mut self.cases,
            cases: kept,
        };
        if regrowing.cases.try_reserve_exact(wanted - have).is_err() {
            return;
        }
        regrowing
            .cases
            .extend((have..wanted).map(|_| Case::aligned(make())));
    }

    /// `NeedsGrowth` when a round of `cases` cases passes the capacity: what both ways of
    /// starting a round check first.
    #[inline]
    fn check_room(&self, cases: u32) -> Result<(), OutputError> {
        let capacity = self.capacity();
        if cases > capacity {
            return Err(OutputError::NeedsGrowth {
                wanted: cases,
                capacity,
            });
        }
        Ok(())
    }

    /// Starts a round of `cases` cases, all marked not written, by whoever holds the output in
    /// `&mut`: no borrow of a case is checked, none can be held. Without allocation.
    ///
    /// # Errors
    ///
    /// `NeedsGrowth` past the capacity.
    pub fn begin_exclusive(&mut self, cases: u32) -> Result<(), OutputError> {
        self.check_room(cases)?;
        for case in self.cases.iter_mut().take(cases as usize) {
            *case.0.written.get_mut() = false;
        }
        *self.round.get_mut() = cases;
        Ok(())
    }

    /// Every case, the round's first, in the order of the blocks, with whether this round wrote
    /// it (meaningful under `cases()` only), by whoever holds the output in `&mut`: no atomic
    /// borrow, nothing marked written. What its owner walks between two rounds, to read the
    /// cases written or to fit the room of each case.
    pub fn cases_mut(&mut self) -> impl Iterator<Item = (bool, &mut T)> {
        self.cases
            .iter_mut()
            .map(|case| (*case.0.written.get_mut(), case.0.value.get_mut()))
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
                block: t3dd_base::noise::saturated_u32(block),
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

    /// A round refused leaves the round before it whole: no case is marked before every case
    /// is known free.
    #[test]
    fn a_round_refused_marks_nothing() {
        let output = BlockOutput::with_capacity(4, || 0_u32);
        assert_eq!(output.begin(4), Ok(()));
        for block in 0..4 {
            assert_eq!(output.write(block, |value| *value = block + 1), Ok(()));
        }
        let mut reading = output.read_in_order();
        let held = reading.nth(3);
        assert!(held.is_some());
        assert_eq!(output.begin(4), Err(OutputError::Busy));
        drop(held);
        drop(reading);
        let read: Vec<(bool, Option<u32>)> = output
            .read_in_order()
            .map(|case| (case.written, case.value().copied()))
            .collect();
        assert_eq!(
            read,
            [
                (true, Some(1)),
                (true, Some(2)),
                (true, Some(3)),
                (true, Some(4))
            ]
        );
    }

    /// Held in `&mut`, a round begins and its cases are walked without a borrow: each case says
    /// whether the round wrote it, and the cases past the round are reached too.
    #[test]
    fn an_output_held_alone_walks_its_cases() {
        let mut output = BlockOutput::with_capacity(4, || 0_u32);
        assert_eq!(output.begin_exclusive(3), Ok(()));
        assert_eq!(output.write(1, |value| *value = 7), Ok(()));
        let walked: Vec<(bool, u32)> = output
            .cases_mut()
            .map(|(written, value)| {
                *value += 1;
                (written, *value)
            })
            .collect();
        assert_eq!(walked, [(false, 1), (true, 8), (false, 1), (false, 1)]);
        assert_eq!(output.cases(), 3);
        assert!(matches!(
            output.begin_exclusive(5),
            Err(OutputError::NeedsGrowth { .. })
        ));
        assert_eq!(output.begin_exclusive(2), Ok(()));
        assert!(output.cases_mut().all(|(written, _)| !written));
    }

    /// Its room follows its cases, each alone on its line, and its growth.
    #[test]
    fn its_room_follows_its_cases() {
        use t3dd_alloc::CacheAligned;
        let line = core::mem::size_of::<CacheAligned<super::Case<u64>>>();
        let mut output = BlockOutput::with_capacity(3, || 0_u64);
        assert_eq!(output.room(), 3 * line);
        output.grow(5, || 0);
        assert_eq!(output.room(), 5 * line);
        assert_eq!(BlockOutput::with_capacity(0, || 0_u64).room(), 0);
    }

    /// An element so large that `u32::MAX` cases of it pass `isize::MAX` bytes on any target,
    /// its size drawn from the width of the addresses.
    const HUGE_BYTES: usize = isize::MAX.unsigned_abs() / (u32::MAX as usize) + 1;

    /// A room the target cannot give is refused without a panic, before `make` is called: the
    /// output stays whole, and the refusal reads at the next round.
    #[test]
    fn an_output_refused_its_room_stays_whole() {
        let never = || -> [u8; HUGE_BYTES] { panic!("`make` called for a room refused") };
        let mut output = BlockOutput::with_capacity(u32::MAX, never);
        assert_eq!(output.capacity(), 0);
        assert_eq!(output.room(), 0);
        output.grow(u32::MAX, never);
        assert_eq!(output.capacity(), 0);
        assert_eq!(output.room(), 0);
        assert_eq!(
            output.begin(1),
            Err(OutputError::NeedsGrowth {
                wanted: 1,
                capacity: 0
            })
        );
    }

    /// A `make` that panics part way leaves the cases kept, with their values, and those made
    /// already.
    #[test]
    fn a_panicking_make_keeps_the_cases_of_an_output() {
        let mut output = BlockOutput::with_capacity(2, || 0_u32);
        assert_eq!(output.begin(2), Ok(()));
        assert_eq!(output.write(0, |value| *value = 7), Ok(()));
        assert_eq!(output.write(1, |value| *value = 9), Ok(()));
        let mut made = 0;
        let grown = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            output.grow(4, || {
                made += 1;
                assert!(made < 2, "the second `make` of the test panics");
                0
            });
        }));
        assert!(grown.is_err(), "the second `make` did not panic");
        assert_eq!(output.capacity(), 3);
        assert_eq!(output.begin(2), Ok(()));
        let read: Vec<Option<u32>> = output
            .read_in_order()
            .map(|case| case.value().copied())
            .collect();
        assert_eq!(read, [Some(7), Some(9)]);
    }

    /// Growth has its own code, apart from a case borrowed.
    #[test]
    fn growth_has_its_own_code() {
        use t3dd_base::HasErrorCode;
        let growth = OutputError::NeedsGrowth {
            wanted: 2,
            capacity: 1,
        };
        assert_eq!(growth.code(), crate::graph::codes::OUTPUT_NEEDS_GROWTH);
        assert_eq!(OutputError::Busy.code(), crate::graph::codes::OUTPUT_BUSY);
    }
}
