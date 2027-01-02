//! The ledger of the effects sent out
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/006-multijoueur-par-defaut.md` §3.15, A11.48).
//!
//! One table of keys per step of the window, open addressing with a linear walk, never over half
//! full, every place reserved when the ledger is made. A place is live when its mark is not under
//! the one its step began at, so a step leaves the window without its table being emptied. An
//! effect costs one hash and a short walk; the end of a step played again, one walk of its table.

use t3dd_base::TickIndex;
use t3dd_base::mix::mix_into;
use t3dd_ecs::PresentationKey;

/// The marker of the option in the binary: read by the entry of its code.
const MARKER: &str = "t3dd-option:t3dd_frame:rollback";

/// Fixed (structure): the places of the table of a step for each key it may hold: half full at
/// most, its walks stay short (Knuth, *The Art of Computer Programming*, volume 3, §6.4).
const PLACES_PER_KEY: usize = 2;

/// Fixed (structure): the marks a step takes when it is played for the first time: one that says
/// its keys cancelled, one that says them sent.
const MARKS_OF_A_STEP: u32 = 2;

/// Fixed (format): the bytes of a word of a digest.
const WORD_BYTES: usize = size_of::<u64>();

/// What to do with an effect.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum EffectVerdict {
    /// Send it out.
    Emit,
    /// It went out already: nothing.
    Skip,
    /// A correction made it appear, soon enough to be seen with its step: send it out now.
    EmitLate,
    /// Too late, or too many in the step: left, and counted.
    Drop,
}

/// The bounds of a ledger.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct LedgerSpec {
    /// The keys it holds: `frame.effects.ledger_capacity`.
    pub capacity: u32,
    /// The effects of a step at most: `frame.effects.max_per_step`.
    pub max_per_step: u32,
    /// The steps past which a late effect is dropped: `frame.effects.late_max_ms`, in steps.
    pub late_max_ticks: u32,
}

/// What a ledger did, since it was made.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct EffectCounts {
    /// Effects sent out, late ones included.
    pub emitted: u64,
    /// Effects that had gone out already.
    pub skipped: u64,
    /// Effects sent out late.
    pub late: u64,
    /// Effects dropped.
    pub dropped: u64,
    /// Effects cancelled.
    pub cancelled: u64,
}

/// The digest of `key` without its step: the same each time the step is simulated, on every
/// machine.
pub fn effect_key(key: &PresentationKey) -> u64 {
    let mut digest = mix_into(
        u64::from(key.rank),
        t3dd_base::saturated_u64(key.event.len()),
    );
    for chunk in key.event.as_bytes().chunks(WORD_BYTES) {
        let mut word = [0; WORD_BYTES];
        word[..chunk.len()].copy_from_slice(chunk);
        digest = mix_into(digest, u64::from_le_bytes(word));
    }
    key.source.map_or(digest, |source| {
        mix_into(mix_into(digest, source.session_part()), source.rank())
    })
}

/// One step of the window.
#[derive(Clone, Copy, Default)]
struct StepKeys {
    /// The step, none before the first.
    tick: Option<TickIndex>,
    /// The mark that says a key of this step cancelled; a place under it is free.
    since: u32,
    /// The mark of the last time the step was played.
    turn: u32,
    /// The places taken.
    used: u32,
    /// The effects sent the last time the step was played.
    sent: u32,
}

/// The keys of the effects sent out in the window of a track.
pub struct EffectLedger {
    steps: Vec<StepKeys>,
    keys: Vec<u64>,
    marks: Vec<u32>,
    /// The places of the table of a step, a power of two.
    places: usize,
    max_per_step: u32,
    late_max_ticks: u32,
    /// The last mark given.
    mark: u32,
    counts: EffectCounts,
}

impl EffectLedger {
    /// A ledger of the bounds `spec`, every place reserved now: when the track turns predicting,
    /// off the frame. It holds one step at least.
    pub fn new(spec: LedgerSpec) -> Self {
        core::hint::black_box(MARKER);
        let max_per_step = spec.max_per_step.max(1);
        let steps = (spec.capacity / max_per_step).max(1) as usize;
        let places = (max_per_step as usize * PLACES_PER_KEY).next_power_of_two();
        Self {
            steps: vec![StepKeys::default(); steps],
            keys: vec![0; steps * places],
            marks: vec![0; steps * places],
            places,
            max_per_step,
            late_max_ticks: spec.late_max_ticks,
            mark: 0,
            counts: EffectCounts::default(),
        }
    }

    /// The bounds of the effects from now on: those of a step, at most the places reserved, and the
    /// steps past which a late one is dropped.
    pub fn set_bounds(&mut self, max_per_step: u32, late_max_ticks: u32) {
        let reserved = t3dd_base::saturated_u32(self.places / PLACES_PER_KEY);
        self.max_per_step = max_per_step.clamp(1, reserved);
        self.late_max_ticks = late_max_ticks;
    }

    /// An effect just sent had no room in the list of its module: left, and counted so.
    pub(super) fn leave(&mut self) {
        self.counts.emitted = self.counts.emitted.saturating_sub(1);
        self.counts.dropped += 1;
    }

    /// What it did.
    pub fn counts(&self) -> EffectCounts {
        self.counts
    }

    /// The place of the step `tick` in the window.
    fn rank(&self, tick: TickIndex) -> usize {
        usize::try_from(tick.0 % t3dd_base::saturated_u64(self.steps.len())).unwrap_or(0)
    }

    /// The mark after the last one; every table is emptied when they come to their end.
    fn next_marks(&mut self, count: u32) -> u32 {
        if self.mark > u32::MAX - count {
            self.marks.fill(0);
            self.steps.fill(StepKeys::default());
            self.mark = 0;
        }
        self.mark += count;
        self.mark
    }

    /// The step `tick` is about to be played: for the first time, or again when `resimulated`. Each
    /// step is opened so before its effects are judged, and closed by `close_step`.
    pub fn open_step(&mut self, tick: TickIndex, resimulated: bool) {
        let rank = self.rank(tick);
        if resimulated && self.steps[rank].tick == Some(tick) {
            let turn = self.next_marks(1);
            let step = &mut self.steps[rank];
            // The marks came to their end, and the table with them: the step begins anew.
            if step.tick.is_some() {
                step.turn = turn;
                step.sent = 0;
                return;
            }
        }
        let turn = self.next_marks(MARKS_OF_A_STEP);
        self.steps[rank] = StepKeys {
            tick: Some(tick),
            since: turn - 1,
            turn,
            used: 0,
            sent: 0,
        };
    }

    /// What to do with the effect of key `key` (`effect_key`) of the step `tick`, opened, the track
    /// being at the step `now`. An effect of a step that left the window is dropped.
    pub fn admit(
        &mut self,
        key: u64,
        tick: TickIndex,
        resimulated: bool,
        now: TickIndex,
    ) -> EffectVerdict {
        let verdict = self.judge(key, tick, resimulated, now);
        let counts = &mut self.counts;
        match verdict {
            EffectVerdict::Emit => counts.emitted += 1,
            EffectVerdict::EmitLate => {
                counts.emitted += 1;
                counts.late += 1;
            }
            EffectVerdict::Skip => counts.skipped += 1,
            EffectVerdict::Drop => counts.dropped += 1,
        }
        verdict
    }

    fn judge(
        &mut self,
        key: u64,
        tick: TickIndex,
        resimulated: bool,
        now: TickIndex,
    ) -> EffectVerdict {
        let rank = self.rank(tick);
        let base = rank * self.places;
        let step = &mut self.steps[rank];
        if step.tick != Some(tick) {
            return EffectVerdict::Drop;
        }
        let wrap = self.places - 1;
        // The low bits of a digest mixed once more: a key chosen by a game may be a small number.
        let first = t3dd_base::mix::finalize(key) & t3dd_base::saturated_u64(wrap);
        let mut at = usize::try_from(first).unwrap_or(0);
        let known = loop {
            let mark = self.marks[base + at];
            if mark < step.since || mark == 0 {
                break None;
            }
            if self.keys[base + at] == key {
                break Some(mark);
            }
            at = (at + 1) & wrap;
        };
        let gone_out = known.is_some_and(|mark| mark > step.since);
        if gone_out {
            self.marks[base + at] = step.turn;
            return EffectVerdict::Skip;
        }
        // Past the bound of the step: not kept, so never said sent. The table stays half full.
        let full = known.is_none() && step.used as usize * PLACES_PER_KEY >= self.places;
        if step.sent >= self.max_per_step || full {
            return EffectVerdict::Drop;
        }
        let late = resimulated && now.0.saturating_sub(tick.0) > u64::from(self.late_max_ticks);
        if late {
            return EffectVerdict::Drop;
        }
        step.sent += 1;
        step.used += u32::from(known.is_none());
        self.keys[base + at] = key;
        self.marks[base + at] = step.turn;
        if resimulated {
            EffectVerdict::EmitLate
        } else {
            EffectVerdict::Emit
        }
    }

    /// The step `tick` is played. Played again, `cancelled` is called with the key of each effect
    /// that had gone out and that the step no longer sends, once.
    pub fn close_step(
        &mut self,
        tick: TickIndex,
        resimulated: bool,
        mut cancelled: impl FnMut(u64),
    ) {
        let rank = self.rank(tick);
        let step = self.steps[rank];
        if !resimulated || step.tick != Some(tick) {
            return;
        }
        let base = rank * self.places;
        let places = base..base + self.places;
        for (mark, key) in self.marks[places.clone()]
            .iter_mut()
            .zip(&self.keys[places])
        {
            if *mark > step.since && *mark < step.turn {
                *mark = step.since;
                self.counts.cancelled += 1;
                cancelled(*key);
            }
        }
    }

    /// The track went back to the end of the step `tick` for good: what the steps after it sent is
    /// forgotten, and they send their effects as steps never played.
    pub fn forget_after(&mut self, tick: TickIndex) {
        for step in &mut self.steps {
            if step.tick.is_some_and(|held| held > tick) {
                *step = StepKeys::default();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::allocations_of;

    use super::*;

    const SPEC: LedgerSpec = LedgerSpec {
        capacity: 64,
        max_per_step: 16,
        late_max_ticks: 3,
    };

    /// Plays the step `tick` with the effects `keys`: their verdicts, and the keys cancelled.
    fn play(
        ledger: &mut EffectLedger,
        (tick, resimulated, now): (u64, bool, u64),
        keys: &[u64],
    ) -> (Vec<EffectVerdict>, Vec<u64>) {
        let tick = TickIndex(tick);
        ledger.open_step(tick, resimulated);
        let verdicts = keys
            .iter()
            .map(|key| ledger.admit(*key, tick, resimulated, TickIndex(now)))
            .collect();
        let mut gone = Vec::new();
        ledger.close_step(tick, resimulated, |key| gone.push(key));
        gone.sort_unstable();
        (verdicts, gone)
    }

    use EffectVerdict::{Drop, Emit, EmitLate, Skip};

    #[test]
    fn an_effect_goes_out_once_however_often_its_step_is_played() {
        let mut ledger = EffectLedger::new(SPEC);
        assert_eq!(play(&mut ledger, (5, false, 5), &[1, 2, 3]).0, [Emit; 3]);
        assert_eq!(
            play(&mut ledger, (5, true, 7), &[1, 2, 3]),
            (vec![Skip; 3], vec![])
        );
        // 2 vanishes, 9 appears: one cancelled, one sent late; played again, nothing more.
        assert_eq!(
            play(&mut ledger, (5, true, 7), &[1, 9, 3]),
            (vec![Skip, EmitLate, Skip], vec![2])
        );
        assert_eq!(
            play(&mut ledger, (5, true, 7), &[1, 9, 3]),
            (vec![Skip; 3], vec![])
        );
        // What was cancelled and comes back goes out again.
        assert_eq!(play(&mut ledger, (5, true, 8), &[2]).0, [EmitLate]);
        // Too old: dropped, and so each time.
        assert_eq!(play(&mut ledger, (5, true, 9), &[7]).0, [Drop]);
        assert_eq!(play(&mut ledger, (5, true, 9), &[7]).0, [Drop]);
        let counts = ledger.counts();
        assert_eq!((counts.emitted, counts.late, counts.dropped), (5, 2, 2));
    }

    /// A step that left the window keeps nothing, and its place is the next one's.
    #[test]
    fn a_step_leaves_the_window_with_its_keys() {
        let mut ledger = EffectLedger::new(SPEC);
        for tick in 0..12 {
            assert_eq!(play(&mut ledger, (tick, false, tick), &[1, 2]).0, [Emit; 2]);
        }
        assert_eq!(
            ledger.admit(1, TickIndex(7), true, TickIndex(11)),
            Drop,
            "out of the window"
        );
        assert_eq!(play(&mut ledger, (8, true, 11), &[1, 2]).0, [Skip; 2]);
    }

    #[test]
    fn a_step_gone_back_to_for_good_sends_its_effects_anew() {
        let mut ledger = EffectLedger::new(SPEC);
        play(&mut ledger, (4, false, 4), &[1]);
        play(&mut ledger, (5, false, 5), &[1]);
        ledger.forget_after(TickIndex(4));
        // The branch taken back plays it again: what it sent was forgotten.
        assert_eq!(play(&mut ledger, (5, true, 5), &[1]).0, [EmitLate]);
        assert_eq!(play(&mut ledger, (5, false, 5), &[1]).0, [Emit]);
        assert_eq!(play(&mut ledger, (4, true, 5), &[1]).0, [Skip]);
    }

    /// Past the bound of a step, the rest is dropped and counted; played again, none of those that
    /// went out goes out twice. Fault caught: an effect over the bound kept as sent, or one sent
    /// again for lack of a place.
    #[test]
    fn effects_over_step_bound_dropped() {
        let mut ledger = EffectLedger::new(SPEC);
        let keys: Vec<u64> = (0..u64::from(SPEC.max_per_step) + 1).collect();
        let (verdicts, _) = play(&mut ledger, (2, false, 2), &keys);
        assert_eq!(
            verdicts.iter().filter(|verdict| **verdict == Emit).count(),
            16
        );
        assert_eq!(verdicts.last(), Some(&Drop));
        assert_eq!(ledger.counts().dropped, 1);
        let (verdicts, gone) = play(&mut ledger, (2, true, 2), &keys[..16]);
        assert_eq!((verdicts, gone), (vec![Skip; 16], vec![]));
        // At the end of the marks the tables are emptied: the window begins anew.
        ledger.mark = u32::MAX - 1;
        assert_eq!(play(&mut ledger, (3, false, 3), &[1]).0, [Emit]);
        assert_eq!(play(&mut ledger, (3, true, 3), &[1]).0, [Skip]);
    }

    #[test]
    fn effect_ledger_allocates_nothing() {
        const EFFECTS: u32 = 10_000;
        let mut ledger = EffectLedger::new(LedgerSpec {
            capacity: EFFECTS * 4,
            max_per_step: EFFECTS,
            late_max_ticks: 3,
        });
        let mut verdicts = [0u32; 2];
        let allocations = allocations_of!(|| {
            for (round, resimulated) in [false, true].into_iter().enumerate() {
                let tick = TickIndex(1);
                ledger.open_step(tick, resimulated);
                for key in 0..u64::from(EFFECTS) {
                    let verdict = ledger.admit(key, tick, resimulated, tick);
                    let wanted = if resimulated { Skip } else { Emit };
                    verdicts[round] += u32::from(verdict == wanted);
                }
                ledger.close_step(tick, resimulated, |_| {});
            }
        });
        assert_eq!((allocations, verdicts), (0, [EFFECTS; 2]));
    }

    /// Each part of a key changes its digest.
    #[test]
    fn the_digest_of_a_key_reads_each_part() {
        let key = PresentationKey {
            source: None,
            event: "demo.sound",
            step: TickIndex(3),
            rank: 0,
        };
        let digest = effect_key(&key);
        assert_eq!(
            digest,
            effect_key(&PresentationKey {
                step: TickIndex(4),
                ..key
            }),
            "the step is given beside"
        );
        assert_ne!(digest, effect_key(&PresentationKey { rank: 1, ..key }));
        let other = PresentationKey {
            event: "demo.sounds",
            ..key
        };
        assert_ne!(digest, effect_key(&other));
    }
}
