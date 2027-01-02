//! What a track that predicts keeps beside its world, and the turn a call leaves in its cell.

use std::sync::Arc;

use t3dd_base::{MonotonicClock, Nanos, Rate, TickIndex};
use t3dd_command::{
    BoundaryHook, ChangeRoute, CommandError, CommandId, HeldCall, InvocationId, PlayArgs, PlayLog,
    PlayStamp, PlayerChange, Registry, SourceLeft, WorldAccess, replay_logged_inputs,
};
use t3dd_ecs::rollback::{RollbackScope, WINDOW_TICKS_MOST};
use t3dd_ecs::{EcsError, StepTime, World};

use crate::clock::{SimClock, SimInstant};
use crate::conductor::TrackLot;

/// What a handler of the going back asks of the conductor once the lot is home. It never stands
/// beside an order of control: each refuses a boundary the other took.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Turn {
    /// The track predicts from now on, or is again what it was.
    Predict(bool),
    /// The world of the track went back.
    Back {
        /// The step the track plays next.
        next: TickIndex,
        /// The instant that step began at when it was first played, if it is kept.
        start: Option<SimInstant>,
    },
    /// The world of the track went back, and the track plays its steps again.
    Again(Again),
}

/// The steps a track plays again.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Again {
    /// The step whose end its world went back to.
    pub(crate) from: TickIndex,
    /// The last step it plays again.
    pub(crate) last: TickIndex,
    /// The step it played next before.
    pub(crate) before: TickIndex,
    /// Whether the steps are those of its branch: it then goes on from their end.
    pub(crate) branch: bool,
    /// The receipt of the call, answered once they are played.
    pub(crate) held: HeldCall,
}

/// How far ahead a game action may be dated, as the last boundary of the track read it.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Lead {
    /// `command.play.max_lead_ms`.
    max_ms: u32,
    /// The rate of the track; none before its first boundary.
    rate: Option<Rate>,
}

impl Lead {
    /// The boundary of a track of `rate` read `max_ms`.
    #[inline]
    pub(crate) fn note(&mut self, max_ms: u32, rate: Rate) {
        *self = Self {
            max_ms,
            rate: Some(rate),
        };
    }

    /// The steps of the track that cover `ms` milliseconds, in the range of a window.
    pub(super) fn steps_of(&self, ms: u32) -> u32 {
        self.rate.map_or(0, |rate| {
            u32::try_from(t3dd_command::steps_within(ms, rate))
                .unwrap_or(u32::MAX)
                .min(WINDOW_TICKS_MOST)
        })
    }

    /// The steps an action may be dated ahead: the rule `auto` of `ecs.rollback.window_ticks`, so
    /// that an action dated in the past by as much still finds its step.
    pub(super) fn steps(&self) -> u32 {
        self.steps_of(self.max_ms)
    }
}

/// How a step was opened, to open it again the same.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Opened {
    pub(crate) clock: SimClock,
    pub(crate) time: StepTime,
    /// The duration its systems integrate by.
    pub(crate) step_ns: u64,
}

/// What the journal of a track holds, as its last boundary found it: where its calls are judged,
/// the journal is lent.
#[derive(Clone, Copy, Debug, Default)]
pub(super) struct JournalFacts {
    /// The last step that lost some: the oldest whose end the steps are played again from the same.
    pub(super) lost: Option<TickIndex>,
    /// The step the branch parted at, and the last one it had played.
    pub(super) branch: Option<(TickIndex, TickIndex)>,
}

impl JournalFacts {
    /// Whether the steps after `tick` may be played again from the journal.
    pub(super) fn whole_after(&self, tick: TickIndex) -> bool {
        self.lost.is_none_or(|lost| lost <= tick)
    }
}

/// What a track that predicts keeps in its cell of control: every place reserved when its window
/// opens.
#[derive(Debug)]
pub(crate) struct Rewind {
    scope: RollbackScope,
    /// The steps it keeps.
    window: u32,
    /// How each of the last steps was opened, at the place of its step.
    steps: Box<[Option<Opened>]>,
    /// Those of the branch; no place without `frame.rollback.keep_abandoned`.
    branch: Box<[Option<Opened>]>,
    pub(super) journal: JournalFacts,
    /// The last step played again, until the graph of the steps plays on.
    played_again: Option<TickIndex>,
    /// The step whose actions were applied before its world went back: they are applied again
    /// where it opens.
    owed: Option<TickIndex>,
    /// What times the steps played again.
    timer: MonotonicClock,
    /// The step played again last in this lot, and when it began.
    began: Option<(TickIndex, Nanos)>,
    /// What a step played again costs, in nanoseconds, learnt from those before; 0 before any.
    cost_ns: u64,
    /// The tracks that predict and the bound of their memory, as the part of this one was computed
    /// last.
    shared: Option<(u32, u64)>,
    /// Whether the last branch left the window.
    expired: bool,
}

impl Rewind {
    /// For a window of `window` steps, with the places of a branch when `keeps_branch`.
    pub(super) fn new(scope: RollbackScope, window: u32, keeps_branch: bool) -> Self {
        let places = usize::try_from(window).unwrap_or(0);
        Self {
            scope,
            window,
            steps: vec![None; places].into(),
            branch: vec![None; if keeps_branch { places } else { 0 }].into(),
            journal: JournalFacts::default(),
            played_again: None,
            owed: None,
            timer: MonotonicClock::start(),
            began: None,
            cost_ns: 0,
            shared: None,
            expired: false,
        }
    }

    /// Whether what a going back abandons is kept.
    pub(super) fn keeps_branch(&self) -> bool {
        !self.branch.is_empty()
    }

    /// The entities its world follows, and the steps it keeps.
    pub(super) fn rules(&self) -> (RollbackScope, u32) {
        (self.scope, self.window)
    }

    /// The entities its world follows.
    pub(crate) fn scope(&self) -> RollbackScope {
        self.scope
    }

    /// The place of the step `tick`.
    fn place(&self, tick: TickIndex) -> Option<usize> {
        usize::try_from(tick.0.checked_rem(u64::from(self.window))?).ok()
    }

    /// Node 1 opened the step `opened`. No allocation.
    #[inline]
    pub(crate) fn note_step(&mut self, opened: Opened) {
        if let Some(place) = self
            .place(opened.clock.tick)
            .and_then(|at| self.steps.get_mut(at))
        {
            *place = Some(opened);
        }
    }

    /// How the step `tick` was opened; none when it is not kept.
    fn opened(&self, tick: TickIndex) -> Option<Opened> {
        (*self.steps.get(self.place(tick)?)?).filter(|opened| opened.clock.tick == tick)
    }

    /// The instant the step `tick` began at, or the one before ended at; none when neither is kept.
    pub(crate) fn start_of(&self, tick: TickIndex) -> Option<SimInstant> {
        let before = || self.opened(TickIndex(tick.0.checked_sub(1)?));
        self.opened(tick)
            .map(|opened| opened.clock.start)
            .or_else(|| before().map(|opened| opened.clock.end))
    }

    /// Node 1 plays the step `tick` again: how it was opened, and what the one before it in this lot
    /// cost, learnt. No allocation.
    pub(super) fn play_again(&mut self, tick: TickIndex) -> Option<Opened> {
        let now = self.timer.now();
        if let Some((before, began)) = self.began
            && before.0 + 1 == tick.0
        {
            let cost = now.0.saturating_sub(began.0).max(1);
            self.cost_ns = if self.cost_ns == 0 {
                cost
            } else {
                self.cost_ns.midpoint(cost)
            };
        }
        self.began = Some((tick, now));
        self.opened(tick)
    }

    /// The steps one lot plays again to take `budget_ns`; at least one, and as many as asked while
    /// what one costs is not known. A lot begins: no step is timed across two lots.
    pub(crate) fn steps_in(&mut self, budget_ns: u64) -> u32 {
        self.began = None;
        budget_ns
            .checked_div(self.cost_ns)
            .map_or(u32::MAX, |steps| t3dd_base::saturated_u32_of(steps).max(1))
    }

    /// The steps were played again up to `last`.
    pub(crate) fn note_played_again(&mut self, last: TickIndex) {
        self.played_again = Some(last);
    }

    /// What the going back left to the node 1 that opens the step `tick`: the last step played again,
    /// whose events the systems do not read twice, and whether the actions of `tick` are owed.
    /// Two tests of an empty field at rest.
    #[inline]
    pub(crate) fn settle(&mut self, tick: TickIndex) -> (Option<TickIndex>, bool) {
        (
            self.played_again.take(),
            self.owed.take().is_some_and(|owed| owed == tick),
        )
    }

    /// The journal `log`, read at the boundary. A branch whose step left the window `floor` begins
    /// is given back.
    #[inline]
    pub(crate) fn follow_journal(&mut self, journal: &mut ActionJournal, floor: TickIndex) {
        let log = &mut journal.log;
        if log.branch().is_some_and(|(parted, _)| parted < floor) {
            log.forget_branch();
            self.expired = true;
        }
        self.journal = JournalFacts {
            lost: log.lost_at(),
            branch: log.branch(),
        };
    }

    /// Whether the last branch left the window.
    pub(super) fn branch_expired(&self) -> bool {
        self.expired
    }

    /// The steps opened so far are those of the branch: the track went back.
    fn part(&mut self) {
        if self.keeps_branch() {
            self.branch.copy_from_slice(&self.steps);
        }
        self.expired = false;
    }

    /// Gives `world`, out of a step, its part of the bound of the memory: the same for each of the
    /// `predicting` tracks that predict. Two reads at rest. No allocation.
    pub(crate) fn follow_share(
        &mut self,
        world: &mut World,
        predicting: u32,
    ) -> Result<(), EcsError> {
        let max_bytes = world.rollback_rules()?.max_bytes;
        let shared = (predicting.max(1), max_bytes);
        if self.shared != Some(shared) {
            world.set_rollback_share(max_bytes / u64::from(shared.0))?;
            self.shared = Some(shared);
        }
        Ok(())
    }
}

/// The journal of the game actions of a track that predicts, which hears them where the hook of a
/// pair would.
pub(crate) struct ActionJournal {
    log: PlayLog,
    registry: Arc<Registry>,
    /// The step of the boundary that plays.
    tick: TickIndex,
}

impl ActionJournal {
    /// At the boundary of `tick`: what hears the actions played there.
    #[inline]
    pub(crate) fn at(&mut self, tick: TickIndex) -> &mut dyn BoundaryHook {
        self.tick = tick;
        self
    }

    /// The actions kept.
    pub(crate) fn log(&self) -> &PlayLog {
        &self.log
    }

    /// Applies again to `world` the actions kept for the step `tick`. No allocation.
    pub(crate) fn play_again(&mut self, world: &mut dyn WorldAccess, tick: TickIndex) {
        // An action that fails again failed then: the world is the same.
        let _report = replay_logged_inputs(&self.registry, &mut self.log, tick, world);
    }

    /// The steps after `tick` were not played again: a lot failed there.
    pub(crate) fn stop_at(&mut self, tick: TickIndex, until: TickIndex) {
        self.log.abandon_after(tick, until);
    }
}

impl BoundaryHook for ActionJournal {
    fn before_input(
        &mut self,
        _stamp: &PlayStamp,
        _command: CommandId,
    ) -> Result<(), CommandError> {
        Ok(())
    }

    fn after_input(&mut self, stamp: &PlayStamp, command: CommandId, args: &dyn PlayArgs) {
        let kept = self
            .registry
            .decl(command)
            .is_some_and(|decl| self.log.record(self.tick, decl, stamp, args.as_reflect()));
        if !kept {
            self.log.lose(self.tick);
        }
    }

    /// The journal keeps no change of players: the steps from this one on are not played again the
    /// same.
    fn player_change(
        &mut self,
        _call: InvocationId,
        _change: &PlayerChange,
    ) -> Result<ChangeRoute, CommandError> {
        self.log.lose(self.tick);
        Ok(ChangeRoute::Here)
    }

    fn source_left(&mut self, left: &SourceLeft, step: TickIndex) {
        self.log.record_left(step, *left);
    }
}

/// The end of a boundary of `lot` where a handler left a turn: what it changes in the lot, before
/// the lot goes home. `acted` says that game actions were applied at this boundary, before the calls:
/// a journal that begins here does not hold them.
#[cold]
pub(crate) fn settle_turn(lot: &mut TrackLot, acted: bool) -> Result<(), EcsError> {
    let tick = lot.plan.first;
    match lot.control.turn() {
        Some(Turn::Predict(true)) => {
            let (window, keeps_branch) = lot
                .control
                .rewind
                .as_deref()
                .map_or((0, false), |rewind| (rewind.window, rewind.keeps_branch()));
            crate::effects::open(&mut lot.world, tick, window)?;
            let limits = lot.boundary.play_limits();
            lot.boundary.journal = lot
                .boundary
                .registry()
                .zip(limits)
                .map(|(registry, limits)| {
                    let capacity = limits.log_capacity_of(window);
                    let mut log = if keeps_branch {
                        PlayLog::keeping_branch(&registry, capacity)
                    } else {
                        PlayLog::new(&registry, capacity)
                    };
                    if acted {
                        log.lose(tick);
                    }
                    Box::new(ActionJournal {
                        log,
                        registry,
                        tick,
                    })
                });
        }
        Some(Turn::Predict(false)) => {
            lot.boundary.journal = None;
            crate::effects::close(&mut lot.world, tick);
        }
        Some(Turn::Back { next, .. }) => {
            let to = TickIndex(next.0.saturating_sub(1));
            crate::effects::forget_after(&mut lot.world, to);
            if let Some(journal) = lot.boundary.journal.as_deref_mut() {
                let until = TickIndex(tick.0.saturating_sub(1));
                journal.log.abandon_after(to, until);
            }
            if let Some(rewind) = lot.control.rewind.as_deref_mut() {
                rewind.part();
            }
        }
        Some(Turn::Again(again)) => {
            let Some(rewind) = lot.control.rewind.as_deref_mut() else {
                return Ok(());
            };
            if again.branch {
                if let Some(journal) = lot.boundary.journal.as_deref_mut() {
                    let swapped = journal.log.swap_branch(TickIndex(tick.0.saturating_sub(1)));
                    // The actions of the boundary the branch was left at were applied, and their step
                    // never played: they come back with it.
                    rewind.owed = swapped.map(|(_, end)| TickIndex(end.0.saturating_add(1)));
                }
                core::mem::swap(&mut rewind.steps, &mut rewind.branch);
            } else if acted {
                // The journal holds the actions applied for this step, at this boundary or at one
                // before it — a pause, another burst — and the world lost them: they come after the
                // steps played again.
                rewind.owed = Some(tick);
            }
            let graph = super::graph::replay_slot(rewind.scope);
            lot.world.replay_begins(graph);
        }
        None => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::allocations_of;
    use t3dd_ecs::rollback::RollbackScope;

    use super::Rewind;

    /// Fixed (test): the steps the track keeps.
    const WINDOW: u32 = 64;

    /// A going back takes how the steps left were opened in the places reserved when the window opened.
    /// Fault caught: a branch copied in a new buffer.
    #[test]
    fn a_branch_takes_the_places_reserved() {
        let mut rewind = Rewind::new(RollbackScope::All, WINDOW, true);
        assert_eq!(allocations_of!(|| rewind.part()), 0);
    }
}
