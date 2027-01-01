//! The laps of the members of the families at each step of a window, which a track that predicts
//! goes back to (`docs/specs/P1-coeur-du-moteur/094-boucle-d-image-retour-en-arriere/001-boucle-d-image-retour-en-arriere.md`):
//! a ring of a place per step, every place reserved when the window opens. Without a window, one
//! test a step.

use t3dd_base::TickIndex;

/// The cursor of a lap, and the versions it and the one before began at.
type Lap = (u32, u64, u64);

/// The lap of one member at a step.
#[derive(Clone, Copy, Default, Debug)]
pub(super) struct LapAt(Lap);

impl LapAt {
    /// The cursor, and the versions of the lap and of the one before.
    pub(super) fn values(self) -> Lap {
        self.0
    }
}

/// The laps of each member, by step.
#[derive(Default, Debug)]
pub(super) struct KeptLaps {
    /// The step each place holds.
    steps: Box<[Option<TickIndex>]>,
    /// The laps, `members` a step.
    laps: Box<[LapAt]>,
    members: usize,
}

impl KeptLaps {
    /// The places of `steps` steps of `members` members.
    pub(super) fn new(steps: usize, members: usize) -> Self {
        Self {
            steps: vec![None; steps].into(),
            laps: vec![LapAt::default(); steps.saturating_mul(members)].into(),
            members,
        }
    }

    /// The steps it keeps.
    pub(super) fn steps(&self) -> usize {
        self.steps.len()
    }

    /// The place of `tick`.
    fn place(&self, tick: TickIndex) -> Option<usize> {
        let steps = u64::try_from(self.steps.len()).ok()?;
        usize::try_from(tick.0.checked_rem(steps)?).ok()
    }

    /// Keeps the laps of the step `tick`, in place of those of the oldest. No allocation.
    pub(super) fn note(&mut self, tick: TickIndex, laps: impl Iterator<Item = Lap>) {
        let Some(place) = self.place(tick) else {
            return;
        };
        if let Some(step) = self.steps.get_mut(place) {
            *step = Some(tick);
        }
        let first = place * self.members;
        for (kept, lap) in self.laps.iter_mut().skip(first).zip(laps) {
            kept.0 = lap;
        }
    }

    /// The laps of the step `tick`, in the order they were noted; none when it is not kept.
    pub(super) fn at(&self, tick: TickIndex) -> &[LapAt] {
        self.place(tick)
            .filter(|&place| self.steps.get(place) == Some(&Some(tick)))
            .and_then(|place| {
                let first = place * self.members;
                self.laps.get(first..first + self.members)
            })
            .unwrap_or_default()
    }
}
