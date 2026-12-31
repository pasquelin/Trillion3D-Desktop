//! The history of the quotas of the families of a track
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` `002-architecture-conducteur-et-lots.md` A17.158):
//! node 1 keeps, for each family, the last quota written, and writes a record of two
//! words only when it changes, so that a replay sets at each step the last value known, the same
//! quota on every machine. The ring is reserved with the ring of the steps, absent without a
//! family.

use core::num::NonZeroUsize;
use std::sync::Arc;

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
    /// Fixed (format): the words of a record of `t3dd.frame.quota.v1`: the step, then the
    /// family and its quota packed.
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

/// Fixed (format): the families a ring of quotas follows at most: a record names its family by
/// a rank of 16 bits, `u16::MAX` never one. A family past them is not written, said in the
/// journal when the ring is reserved.
const FAMILIES_MOST: usize = u16::MAX as usize;

/// The records a ring of quotas holds for `steps` steps of `families` families: every family
/// may change at each step, and each is written again at least once every `steps` steps, so
/// that the value in force at the start of the window stays in it. One record without a family:
/// an empty ring, posted so that a track born at a number never shows the quotas of the track
/// that left it.
fn quotas_for(steps: NonZeroUsize, families: usize) -> NonZeroUsize {
    match NonZeroUsize::new(families) {
        Some(families) => steps
            .saturating_mul(families)
            .saturating_add(families.get()),
        None => NonZeroUsize::MIN,
    }
}

/// The writer of the history of the quotas of a track, with the last quota written of each
/// family: one comparison per family and step, a record only on a change, and every family
/// written again once every `steps` steps.
pub(crate) struct QuotaHistory {
    ring: HistoryRing<QuotaRecord>,
    /// The last quota written of each family, by its rank; none before its first, and none
    /// again once every `steps` steps.
    written: Vec<Option<u32>>,
    /// The steps of the window the ring holds.
    steps: NonZeroUsize,
    /// The families the ring is reserved for: `written` never holds more.
    room: usize,
    /// The step from which every family is written again: one window after the last time.
    again_at: Option<u64>,
}

impl QuotaHistory {
    /// The writer of `families` families, for `steps` steps of the window, handed to the readers
    /// through `post`: an empty ring without a family, posted all the same. Off the steady
    /// state: the ring and the list are reserved here.
    pub(crate) fn new(
        steps: NonZeroUsize,
        families: usize,
        post: Arc<HistoryPost<QuotaRecord>>,
    ) -> Self {
        let families = followed(families);
        Self {
            ring: HistoryRing::new(quotas_for(steps, families), post),
            written: vec![None; families],
            steps,
            room: families,
            again_at: None,
        }
    }

    /// Its ring reserved anew for `steps` steps of the families it follows: each family is
    /// written again at its next step, so that the new ring holds the value in force at the
    /// start of its window. Off the steps.
    pub(crate) fn reserve_anew(&mut self, steps: NonZeroUsize) {
        self.steps = steps;
        self.ring.reserve_anew(quotas_for(steps, self.room));
        self.again_at = None;
    }

    /// The graph of the steps bound with `families` families, its ranks perhaps others than
    /// before: each family is written again at its next step, and the ring grows when they are
    /// more than it was reserved for. Node S6, off the steps.
    pub(crate) fn follow_families(&mut self, families: usize) {
        let families = followed(families);
        if families > self.room {
            self.room = families;
            self.ring.reserve_anew(quotas_for(self.steps, families));
        }
        self.written.clear();
        self.written.resize(families, None);
        self.again_at = None;
    }

    /// The box of this track leaves this ring: the next one numbers after it.
    pub(crate) fn retire(&self) {
        self.ring.retire();
    }

    /// The step `tick` opens: once every `steps` steps, every family is written again, so that
    /// a family whose quota never changes stays in the window. One comparison per step.
    #[inline]
    pub(crate) fn open(&mut self, tick: TickIndex) {
        // Within the window, `at - steps <= tick < at`, in one comparison: nothing. Past it,
        // or before its start (a track that went back, a replay), every family is written again.
        let steps = u64::try_from(self.steps.get()).unwrap_or(u64::MAX);
        if self
            .again_at
            .is_some_and(|at| at.wrapping_sub(tick.0).wrapping_sub(1) < steps)
        {
            return;
        }
        self.written.fill(None);
        self.again_at = Some(tick.0.saturating_add(steps));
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

/// The families of `families` a ring follows: at most `FAMILIES_MOST`, the rest said in the
/// journal. Off the steady state.
fn followed(families: usize) -> usize {
    if families > FAMILIES_MOST {
        t3dd_journal::journal!(
            warn,
            crate::CHANNEL,
            "the history of the quotas follows {} families of {}: a record names a family in 16 bits",
            FAMILIES_MOST,
            families
        );
    }
    families.min(FAMILIES_MOST)
}

#[cfg(test)]
mod tests {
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
        let mut quotas = QuotaHistory::new(two, 2, Arc::clone(&post));
        for (tick, (first, second)) in [(83, 7), (83, 7), (84, 7), (84, 7)].into_iter().enumerate()
        {
            let tick = TickIndex(u64::try_from(tick).unwrap_or(u64::MAX));
            quotas.open(tick);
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
        // Written again at step 2, one window after the first: the family that kept 7 too.
        assert_eq!(said, [(0, 0, 83), (0, 1, 7), (2, 0, 84), (2, 1, 7)]);
        assert_eq!(quotas_for(two, 2).get(), 6);
        assert_eq!(
            quotas_for(two, 0).get(),
            1,
            "an empty ring without a family"
        );
    }

    /// What `post` holds, read from the start: the family and the quota of each record.
    fn held(post: &HistoryPost<QuotaRecord>) -> Vec<(u16, u32)> {
        let mut seen = Vec::new();
        let _ = post.read(None, usize::MAX, |_, record| {
            seen.push((record.family, record.quota));
        });
        seen
    }

    /// A family whose quota never changes stays in the window, however many steps the others
    /// change at: written again once every window.
    #[test]
    fn a_quiet_family_stays_in_the_window() {
        let post = Arc::new(HistoryPost::<QuotaRecord>::new());
        let steps = NonZeroUsize::MIN.saturating_add(3);
        let mut quotas = QuotaHistory::new(steps, 2, Arc::clone(&post));
        for tick in 0..100_u32 {
            let at = TickIndex(u64::from(tick));
            quotas.open(at);
            quotas.note(at, 0, tick);
            quotas.note(at, 1, 7);
        }
        assert!(
            held(&post).contains(&(1, 7)),
            "the quiet family is in the window: {:?}",
            held(&post)
        );
    }

    /// A graph bound with more families than the ring was reserved for grows it, and each
    /// family, the first ones included, is written again.
    #[test]
    fn families_bound_later_are_followed() {
        let post = Arc::new(HistoryPost::<QuotaRecord>::new());
        let steps = NonZeroUsize::MIN.saturating_add(3);
        let mut quotas = QuotaHistory::new(steps, 0, Arc::clone(&post));
        quotas.open(TickIndex(0));
        quotas.note(TickIndex(0), 0, 5);
        assert!(held(&post).is_empty(), "no family followed yet");
        quotas.follow_families(2);
        quotas.open(TickIndex(1));
        quotas.note(TickIndex(1), 0, 5);
        quotas.note(TickIndex(1), 1, 6);
        assert_eq!(held(&post), [(0, 5), (1, 6)]);
    }

    /// No more families are followed than a record can name.
    #[test]
    fn families_past_a_rank_of_16_bits_are_not_followed() {
        assert_eq!(followed(FAMILIES_MOST + 1), FAMILIES_MOST);
        assert_eq!(followed(3), 3);
    }

    /// A step before the window (a track that went back, a replay) writes every family again:
    /// the window it starts holds the value of each.
    #[test]
    fn a_step_before_the_window_writes_every_family_again() {
        let post = Arc::new(HistoryPost::<QuotaRecord>::new());
        let steps = NonZeroUsize::MIN.saturating_add(3);
        let mut quotas = QuotaHistory::new(steps, 1, Arc::clone(&post));
        quotas.open(TickIndex(100));
        quotas.note(TickIndex(100), 0, 5);
        quotas.open(TickIndex(10));
        quotas.note(TickIndex(10), 0, 5);
        let mut ticks = Vec::new();
        let _ = post.read(None, usize::MAX, |_, record| ticks.push(record.tick));
        assert_eq!(
            ticks,
            [100, 10],
            "written again at the step before the window"
        );
    }
}
