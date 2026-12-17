//! The history of the quotas of the families of a track (`docs/design/frame.md` amendment 17
//! point 158): node 1 keeps, for each family, the last quota written, and writes a record of two
//! words only when it changes, so that a replay sets at each step the last value known, the same
//! quota on every machine. The ring is reserved with the ring of the steps, absent without a
//! family.

use core::num::NonZeroUsize;

use t3dd_base::TickIndex;
use t3dd_collections::FixedRecord;

use super::{HistoryPost, HistoryRing};

/// One record of the history of the quotas (`t3dd.frame.quota.v1`, two words): from this step,
/// the family of this rank takes this quota.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct QuotaRecord {
    /// The step.
    pub(crate) tick: u64,
    /// The rank of the family in the graph of the steps.
    pub(crate) family: u16,
    /// Its quota: the units of all its nodes at the step.
    pub(crate) quota: u32,
}

/// Fixed (format): where the quota begins in the second word.
const QUOTA_SHIFT: u32 = 16;

impl FixedRecord for QuotaRecord {
    const WORDS: usize = 2;
    type Words = [u64; Self::WORDS];
    const EMPTY_WORDS: Self::Words = [0; Self::WORDS];

    fn to_words(&self, out: &mut [u64]) {
        let words = [
            self.tick,
            u64::from(self.family) | (u64::from(self.quota) << QUOTA_SHIFT),
        ];
        for (out, word) in out.iter_mut().zip(words) {
            *out = word;
        }
    }

    fn from_words(words: &[u64]) -> Self {
        let word = |at: usize| words.get(at).copied().unwrap_or_default();
        let packed = word(1);
        Self {
            tick: word(0),
            family: (packed & 0xFFFF) as u16,
            quota: (packed >> QUOTA_SHIFT) as u32,
        }
    }
}

/// The records a ring of quotas holds for `steps` steps of `families` families: every family
/// may change at each step, and the value in force at the start of the window stays in it.
pub(crate) fn quotas_for(steps: NonZeroUsize, families: NonZeroUsize) -> NonZeroUsize {
    steps
        .saturating_mul(families)
        .saturating_add(families.get())
}

/// The writer of the history of the quotas of a track, with the last quota written of each
/// family: one comparison per family and step, a record only on a change.
pub(crate) struct QuotaHistory {
    ring: HistoryRing<QuotaRecord>,
    /// The last quota written of each family, by its rank; none before its first.
    written: Vec<Option<u32>>,
}

impl QuotaHistory {
    /// The writer of `families` families, for `steps` steps of the window, handed to the readers
    /// through `post`. Off the steady state: the ring and the list are reserved here.
    pub(crate) fn new(
        steps: NonZeroUsize,
        families: NonZeroUsize,
        post: std::sync::Arc<HistoryPost<QuotaRecord>>,
    ) -> Self {
        Self {
            ring: HistoryRing::new(quotas_for(steps, families), post),
            written: vec![None; families.get()],
        }
    }

    /// Its ring reserved anew for `steps` steps of `families` families, at least those it
    /// followed: each family is written again at its next step, so that the new ring holds the
    /// value in force at the start of its window. Off the steps.
    pub(crate) fn reserve_anew(&mut self, steps: NonZeroUsize, families: usize) {
        let families = families.max(self.written.len());
        let counted = NonZeroUsize::new(families).unwrap_or(NonZeroUsize::MIN);
        drop(
            self.ring
                .take_anew(t3dd_collections::SequencedRing::new(quotas_for(
                    steps, counted,
                ))),
        );
        self.written.clear();
        self.written.resize(families, None);
    }

    /// The box of this track leaves this ring: the next one numbers after it.
    pub(crate) fn retire(&self) {
        self.ring.retire();
    }

    /// At step `tick`, the family of rank `family` takes `quota`: written only when it is not
    /// the last quota written of the family. A family past those it follows is not written.
    #[inline]
    pub(crate) fn note(&mut self, tick: TickIndex, family: usize, quota: u32) {
        let Some(written) = self.written.get_mut(family) else {
            return;
        };
        if *written == Some(quota) {
            return;
        }
        *written = Some(quota);
        self.ring.push(QuotaRecord {
            tick: tick.0,
            family: u16::try_from(family).unwrap_or(u16::MAX),
            quota,
        });
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use super::*;

    #[test]
    fn a_quota_record_reads_back_whole() {
        let record = QuotaRecord {
            tick: u64::MAX - 1,
            family: u16::MAX,
            quota: u32::MAX,
        };
        let mut words = QuotaRecord::EMPTY_WORDS;
        record.to_words(&mut words);
        assert_eq!(QuotaRecord::from_words(&words), record);
    }

    /// A quota is written at its first step and at each change only, and the ring keeps the
    /// value in force at the start of its window.
    #[test]
    fn a_quota_is_written_only_when_it_changes() {
        let post = Arc::new(HistoryPost::<QuotaRecord>::new());
        let two = NonZeroUsize::MIN.saturating_add(1);
        let mut quotas = QuotaHistory::new(two, two, Arc::clone(&post));
        for (tick, (first, second)) in [(83, 7), (83, 7), (84, 7), (84, 7)].into_iter().enumerate()
        {
            let tick = TickIndex(u64::try_from(tick).unwrap_or(u64::MAX));
            quotas.note(tick, 0, first);
            quotas.note(tick, 1, second);
            // A family the writer does not follow: nothing.
            quotas.note(tick, 2, 1);
        }
        let mut seen = Vec::new();
        let _ = post.read(Some(0), 100, |_, record| seen.push(record));
        let said: Vec<(u64, u16, u32)> = seen
            .iter()
            .map(|record| (record.tick, record.family, record.quota))
            .collect();
        assert_eq!(said, [(0, 0, 83), (0, 1, 7), (2, 0, 84)]);
        assert_eq!(quotas_for(two, two).get(), 6);
    }
}
