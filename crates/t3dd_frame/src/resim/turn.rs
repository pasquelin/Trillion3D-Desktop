//! What a track that predicts keeps beside its world, and the turn a call leaves in its cell.

use std::sync::Arc;

use t3dd_base::{Rate, TickIndex};
use t3dd_command::{
    BoundaryHook, ChangeRoute, CommandError, CommandId, InvocationId, PlayArgs, PlayLog, PlayStamp,
    PlayerChange, Registry, SourceLeft,
};
use t3dd_ecs::rollback::{RollbackScope, WINDOW_TICKS_MOST};
use t3dd_ecs::{EcsError, World};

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

/// What a track that predicts keeps in its cell of control: every place reserved when its window
/// opens.
#[derive(Debug)]
pub(crate) struct Rewind {
    scope: RollbackScope,
    /// The steps it keeps.
    window: u32,
    /// The clock of each of the last steps, at the place of its step.
    clocks: Box<[Option<SimClock>]>,
    /// The tracks that predict and the bound of their memory, as the part of this one was computed
    /// last.
    shared: Option<(u32, u64)>,
}

impl Rewind {
    /// For a window of `window` steps.
    pub(super) fn new(scope: RollbackScope, window: u32) -> Self {
        Self {
            scope,
            window,
            clocks: vec![None; usize::try_from(window).unwrap_or(0)].into(),
            shared: None,
        }
    }

    /// The entities its world follows, and the steps it keeps.
    pub(super) fn rules(&self) -> (RollbackScope, u32) {
        (self.scope, self.window)
    }

    /// The place of the step `tick`.
    fn place(&self, tick: TickIndex) -> Option<usize> {
        usize::try_from(tick.0.checked_rem(u64::from(self.window))?).ok()
    }

    /// Node 1 opened the step of `clock`. No allocation.
    #[inline]
    pub(crate) fn note_clock(&mut self, clock: SimClock) {
        if let Some(place) = self
            .place(clock.tick)
            .and_then(|at| self.clocks.get_mut(at))
        {
            *place = Some(clock);
        }
    }

    /// The instant the step `tick` began at; none when it is not kept.
    pub(super) fn start_of(&self, tick: TickIndex) -> Option<SimInstant> {
        let clock = (*self.clocks.get(self.place(tick)?)?)?;
        (clock.tick == tick).then_some(clock.start)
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
    pub(crate) fn at(&mut self, tick: TickIndex) -> &mut (dyn BoundaryHook + 'static) {
        self.tick = tick;
        self
    }

    /// The actions kept.
    pub(crate) fn log(&self) -> &PlayLog {
        &self.log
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
/// the lot goes home. `acted` says that game actions were applied at this boundary, which come
/// after the calls: a world that went back loses them again, and their step is not one the
/// journal holds whole.
#[cold]
pub(crate) fn settle_turn(lot: &mut TrackLot, acted: bool) -> Result<(), EcsError> {
    let tick = lot.plan.first;
    match lot.control.turn() {
        Some(Turn::Predict(true)) => {
            let window = lot
                .control
                .rewind
                .as_deref()
                .map_or(0, |rewind| rewind.rules().1);
            let limits = lot.boundary.play_limits();
            lot.boundary.journal = lot
                .boundary
                .registry()
                .zip(limits)
                .map(|(registry, limits)| {
                    let capacity = limits.log_capacity_of(window);
                    let mut log = PlayLog::keeping_branch(&registry, capacity);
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
        Some(Turn::Predict(false)) => lot.boundary.journal = None,
        Some(Turn::Back { next, .. }) => {
            let to = TickIndex(next.0.saturating_sub(1));
            if acted {
                lot.world.rollback_to(to)?;
                lot.world.mark_rollback_jumps()?;
            }
            if let Some(journal) = lot.boundary.journal.as_deref_mut() {
                let until = TickIndex(tick.0.saturating_sub(1));
                journal.log.abandon_after(to, until);
            }
        }
        None => {}
    }
    Ok(())
}
