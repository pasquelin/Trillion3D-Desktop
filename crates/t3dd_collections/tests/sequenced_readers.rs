//! Readers on several threads while the one writer goes around the ring many times, on the
//! machine's own memory ordering: no reader ever takes a record that is not whole, nor a
//! record under another's number, and the numbers a reader sees only grow.

use core::num::NonZeroUsize;
use std::sync::atomic::{AtomicBool, Ordering};

use t3dd_collections::{FixedRecord, RingRead, SequencedRing};

/// Words of the record: enough that a torn copy has room to happen.
const WORDS: usize = 12;

/// A record whose every word is derived from its number: a copy taken half from one write
/// and half from another is seen.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Stamped([u64; WORDS]);

impl Stamped {
    fn of(sequence: u64) -> Self {
        let mut words = [0; WORDS];
        for (at, word) in words.iter_mut().enumerate() {
            *word = sequence.rotate_left(at as u32 * 5) ^ at as u64;
        }
        Self(words)
    }
}

impl FixedRecord for Stamped {
    const WORDS: usize = WORDS;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        out.copy_from_slice(&self.0);
    }

    fn from_words(words: &[u64]) -> Self {
        let mut record = [0; WORDS];
        record.copy_from_slice(words);
        Self(record)
    }
}

/// Tells the readers to stop when dropped.
struct StopReaders<'a>(&'a AtomicBool);

impl Drop for StopReaders<'_> {
    fn drop(&mut self) {
        self.0.store(true, Ordering::Release);
    }
}

/// Records the writer writes.
const RECORDS: u64 = 2_000_000;
/// Readers at once.
const READERS: usize = 4;

#[test]
fn concurrent_readers_never_take_a_torn_record() {
    let slots = NonZeroUsize::new(64).unwrap_or(NonZeroUsize::MIN);
    let mut ring = SequencedRing::<Stamped>::new(slots);
    let done = AtomicBool::new(false);
    let results: Vec<(u64, u64)> = std::thread::scope(|scope| {
        // Made before the first reader starts, and dropped at the end of the writing or by
        // any panic of this thread, a failed start of a reader thread included: either way
        // the readers already started are told to stop, and the test fails instead of
        // hanging.
        let stop = StopReaders(&done);
        let readers: Vec<_> = (0..READERS)
            .map(|reader_rank| {
                let reader = ring.reader();
                let done = &done;
                scope.spawn(move || {
                    let mut last = 0;
                    let mut whole = 0_u64;
                    let mut torn = 0_u64;
                    // One last read once the writer is done: every reader reads something.
                    loop {
                        let finished = done.load(Ordering::Acquire);
                        if reader_rank % 2 == 0 {
                            let read = reader.read_after(last, |sequence, record| {
                                if record != Stamped::of(sequence) {
                                    torn += 1;
                                }
                                whole += 1;
                            });
                            assert!(read.last >= last, "the numbers went back");
                            last = read.last;
                        } else {
                            let newest = reader.newest();
                            assert!(newest >= last, "the newest number went back");
                            last = newest;
                            if let RingRead::Record(record) = reader.get(newest) {
                                if record != Stamped::of(newest) {
                                    torn += 1;
                                }
                                whole += 1;
                            }
                        }
                        if finished {
                            break;
                        }
                    }
                    (whole, torn)
                })
            })
            .collect();
        for sequence in 1..=RECORDS {
            assert_eq!(ring.push(Stamped::of(sequence)), sequence);
        }
        drop(stop);
        readers
            .into_iter()
            .map(|reader| reader.join().unwrap_or((0, u64::MAX)))
            .collect()
    });
    for (whole, torn) in &results {
        assert_eq!(*torn, 0);
        assert!(*whole > 0, "a reader read nothing");
    }
}
