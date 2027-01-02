//! The journal of applied game actions (option `rollback`, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/008-commandes-les-commandes-de-jeu-une-estamp.md §3.16):
//! what a resimulation or a rewind replays. One lane per `input` command, its places
//! reserved with the window, plus a ring of the order; full, its oldest steps go. Nothing of
//! it exists without the option.
//!
//! A track that goes back to a step for good keeps what it leaves, one branch at most
//! (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/006-multijoueur-par-defaut.md A24.1): the
//! actions of the steps after that one (`PlayLog::abandon_after`). `PlayLog::swap_branch` takes
//! them back, and the steps played since become the branch. The places of a branch are reserved
//! with the journal (`PlayLog::keeping_branch`); nothing is allocated after.

use std::collections::VecDeque;

use t3dd_base::TickIndex;
use t3dd_reflect::{Reflect, copy_value};

use crate::context::{PlayCtx, WorldAccess};
use crate::decl::{CommandDecl, CommandId, Entry, PlayKind};
use crate::play::{PlayStamp, PlayerTable, SourceLeft};
use crate::registry::Registry;

/// The marker of the option in the binary: read by the entry of its code.
const MARKER: &str = "t3dd-option:t3dd_command:rollback";

/// One lane: the places of the arguments of one `input` command, and the place of its
/// result at a replay, emptied from `blank` before each action.
struct Lane {
    /// Its declaration, kept: a reload renumbers the commands, never moves a declaration.
    decl: &'static CommandDecl,
    slots: Vec<Box<dyn Reflect>>,
    /// The places no action of the order nor of the branch holds.
    free: Vec<usize>,
    result: Box<dyn Reflect>,
    blank: Box<dyn Reflect>,
    /// The number its command has in the registry of this number, none when it does not hold its
    /// declaration: looked up once for a registry, never at each action replayed.
    held_by: Option<(u64, Option<CommandId>)>,
}

/// One action of the order.
#[derive(Clone, Copy)]
struct Logged {
    tick: TickIndex,
    lane: usize,
    slot: usize,
    stamp: PlayStamp,
}

/// A source that left: its step, how many actions of that step were kept before it, and itself.
type Leaving = (TickIndex, usize, SourceLeft);

/// What a track left when it went back to a step for good.
struct Branch {
    /// The step it went back to, and the last one it had played; none: no branch.
    span: Option<(TickIndex, TickIndex)>,
    order: VecDeque<Logged>,
    left: VecDeque<Leaving>,
    /// The last of its steps that lost something (`PlayLog::lost`): the branch is then never played
    /// again, its world would differ.
    lost: Option<TickIndex>,
    /// The room a swap goes through, empty but then.
    order_spare: VecDeque<Logged>,
    left_spare: VecDeque<Leaving>,
}

/// The journal of the game actions of one track.
pub struct PlayLog {
    lanes: Vec<Lane>,
    /// The actions, in the order of their steps.
    order: VecDeque<Logged>,
    /// The sources that left, in the order they did: each with its step, and how many actions of that
    /// step were kept before it.
    left: VecDeque<Leaving>,
    /// What the track left, when the journal keeps it.
    branch: Option<Branch>,
    capacity: usize,
    /// The last step that lost something: its actions to a full order, or a source that left.
    /// `floor` is past it, and no step from it on is played again the same. Only the last one is
    /// known: gone back before it, the step gone back to takes its place, for the ones before.
    lost: Option<TickIndex>,
}

/// What a replay did.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ReplayReport {
    /// Actions replayed.
    pub replayed: u32,
    /// Actions whose handler failed.
    pub failed: u32,
}

impl PlayLog {
    /// A journal of `capacity` actions (`command.play.log_capacity`), every place reserved
    /// now: each lane holds the total, and the ring of the order too. `capacity` comes
    /// checked, in the range of its setting (the registry of settings judges; checked in a
    /// debug build); 0 keeps nothing.
    pub fn new(registry: &Registry, capacity: u32) -> Self {
        Self::reserved(registry, capacity, false)
    }

    /// The journal of `new`, with the places of a branch: as many again.
    pub fn keeping_branch(registry: &Registry, capacity: u32) -> Self {
        Self::reserved(registry, capacity, true)
    }

    fn reserved(registry: &Registry, capacity: u32, branch: bool) -> Self {
        core::hint::black_box(MARKER);
        debug_assert!(
            (crate::play::PLAY_LOG_CAPACITY_LEAST..=crate::play::PLAY_LOG_CAPACITY_MOST)
                .contains(&capacity),
            "`command.play.log_capacity` out of its range: {capacity}"
        );
        let capacity = usize::try_from(capacity).unwrap_or(0);
        // The order and the branch hold `capacity` actions each.
        let places = if branch {
            capacity.saturating_add(capacity)
        } else {
            capacity
        };
        let lanes = registry
            .commands
            .iter()
            .filter(|command| command.decl.play == PlayKind::Input)
            .filter_map(|command| {
                let make = command.decl.args.default_value?;
                let result = command.decl.result.default_value?;
                Some(Lane {
                    decl: command.decl,
                    slots: (0..places).map(|_| make()).collect(),
                    free: (0..places).rev().collect(),
                    result: result(),
                    blank: result(),
                    held_by: None,
                })
            })
            .collect();
        Self {
            lanes,
            order: VecDeque::with_capacity(capacity),
            left: VecDeque::with_capacity(capacity),
            branch: branch.then(|| Branch {
                span: None,
                order: VecDeque::with_capacity(capacity),
                left: VecDeque::with_capacity(capacity),
                lost: None,
                order_spare: VecDeque::with_capacity(capacity),
                left_spare: VecDeque::with_capacity(capacity),
            }),
            capacity,
            lost: None,
        }
    }

    /// Keeps an applied action of the command `decl` declares; full, the oldest goes. Never
    /// allocates. Its lane is found by the declaration, never by a number, which a reload
    /// may give another command (as the replay does).
    pub fn record(
        &mut self,
        tick: TickIndex,
        decl: &'static CommandDecl,
        stamp: &PlayStamp,
        args: &dyn Reflect,
    ) -> bool {
        if self.capacity == 0 {
            return false;
        }
        let Some(lane_rank) = self
            .lanes
            .iter()
            .position(|lane| core::ptr::eq(lane.decl, decl))
        else {
            return false;
        };
        // Full: every action of the oldest step goes, never a part of it. Its place first, so that
        // one is always free.
        let oldest = (self.order.len() == self.capacity)
            .then(|| self.order.front().map(|logged| logged.tick))
            .flatten();
        if let Some(oldest) = oldest {
            while self
                .order
                .front()
                .is_some_and(|logged| logged.tick == oldest)
            {
                if let Some(gone) = self.order.pop_front() {
                    self.lanes[gone.lane].free.push(gone.slot);
                }
            }
            self.lost = self.lost.max(Some(oldest));
        }
        let lane = &mut self.lanes[lane_rank];
        let Some(slot) = lane.free.pop() else {
            return false;
        };
        if copy_value(lane.slots[slot].as_mut(), args).is_err() {
            lane.free.push(slot);
            return false;
        }
        self.order.push_back(Logged {
            tick,
            lane: lane_rank,
            slot,
            stamp: *stamp,
        });
        true
    }

    /// Keeps that a source left at `tick`, before the next action kept; full, the oldest goes, and the
    /// track never goes back to its step any more (`floor`). Never allocates.
    pub fn record_left(&mut self, tick: TickIndex, left: SourceLeft) {
        if self.capacity == 0 {
            return;
        }
        if self.left.len() == self.capacity
            && let Some((lost, ..)) = self.left.pop_front()
        {
            self.lost = self.lost.max(Some(lost));
        }
        let first = self.order.partition_point(|logged| logged.tick < tick);
        self.left.push_back((tick, self.order.len() - first, left));
    }

    /// The step `tick` had something the journal does not keep: no step from it on is played again the
    /// same (`whole_after`).
    pub fn lose(&mut self, tick: TickIndex) {
        self.lost = self.lost.max(Some(tick));
    }

    /// The oldest step whose actions are all kept: a track never goes back past it.
    pub fn floor(&self) -> Option<TickIndex> {
        let first = self.order.front()?.tick;
        match self.lost {
            Some(lost) if lost >= first => {
                let after = self.order.partition_point(|logged| logged.tick <= lost);
                self.order.get(after).map(|logged| logged.tick)
            }
            _ => Some(first),
        }
    }

    /// Whether every action of the steps after `tick` is kept: what the steps played again from
    /// there need to give the same world.
    pub fn whole_after(&self, tick: TickIndex) -> bool {
        self.lost.is_none_or(|lost| lost <= tick)
    }

    /// The last step that lost something; none while every action is kept.
    pub fn lost_at(&self) -> Option<TickIndex> {
        self.lost
    }

    /// The track, at the end of the step `until`, goes back to the end of the step `tick` for good:
    /// the actions of the steps after it leave the order. They are the branch from now on, in place
    /// of the one before, when the journal keeps one. Never allocates.
    pub fn abandon_after(&mut self, tick: TickIndex, until: TickIndex) {
        self.forget_branch();
        let first = self.order.partition_point(|logged| logged.tick <= tick);
        let left = self.left.partition_point(|(at, ..)| *at <= tick);
        // What a step after it lost goes with the branch.
        let gone = self.lost.filter(|lost| *lost > tick);
        self.lost = self.lost.filter(|lost| *lost <= tick);
        match &mut self.branch {
            Some(branch) => {
                branch.span = Some((tick, until));
                branch.lost = gone;
                branch.order.extend(self.order.drain(first..));
                branch.left.extend(self.left.drain(left..));
            }
            None => {
                for gone in self.order.drain(first..) {
                    self.lanes[gone.lane].free.push(gone.slot);
                }
                self.left.truncate(left);
            }
        }
    }

    /// Takes the branch back: its actions follow those of the step it parted at, and the actions
    /// kept since, up to the step `until`, are the branch. The step both part at, where the track
    /// goes back first, and the last step the branch taken had played. None without a branch whole
    /// (`branch`).
    /// Never allocates.
    pub fn swap_branch(&mut self, until: TickIndex) -> Option<(TickIndex, TickIndex)> {
        let branch = self.branch.as_mut()?;
        let (from, end) = branch.span.filter(|_| branch.lost.is_none())?;
        let first = self.order.partition_point(|logged| logged.tick <= from);
        let left = self.left.partition_point(|(at, ..)| *at <= from);
        branch.order_spare.extend(self.order.drain(first..));
        branch.left_spare.extend(self.left.drain(left..));
        self.order.extend(branch.order.drain(..));
        self.left.extend(branch.left.drain(..));
        core::mem::swap(&mut branch.order, &mut branch.order_spare);
        core::mem::swap(&mut branch.left, &mut branch.left_spare);
        branch.span = Some((from, until));
        branch.lost = self.lost.filter(|lost| *lost > from);
        self.lost = self.lost.filter(|lost| *lost <= from);
        Some((from, end))
    }

    /// The step the branch kept parted at, and the last one it had played; none without one.
    pub fn branch(&self) -> Option<(TickIndex, TickIndex)> {
        let branch = self.branch.as_ref()?;
        branch.span.filter(|_| branch.lost.is_none())
    }

    /// The branch goes: its step left the window. Its places are free.
    pub fn forget_branch(&mut self) {
        let Some(branch) = &mut self.branch else {
            return;
        };
        branch.span = None;
        branch.lost = None;
        for gone in branch.order.drain(..) {
            self.lanes[gone.lane].free.push(gone.slot);
        }
        branch.left.clear();
    }

    /// The actions kept.
    pub fn len(&self) -> usize {
        self.order.len()
    }

    /// Whether nothing is kept.
    pub fn is_empty(&self) -> bool {
        self.order.is_empty()
    }
}

/// Replays the actions kept for `tick`, in their order: no envelope, no topic, no
/// allocation (the result of each action goes to the place of its lane). The step is found
/// by a binary search: the order is sorted by step.
pub fn replay_logged_inputs(
    registry: &Registry,
    log: &mut PlayLog,
    tick: TickIndex,
    world: &mut dyn WorldAccess,
) -> ReplayReport {
    let mut report = ReplayReport::default();
    let first = log.order.partition_point(|logged| logged.tick < tick);
    let PlayLog {
        lanes, order, left, ..
    } = log;
    let mut leaving = left.iter().filter(|(at, ..)| *at == tick).peekable();
    let mut leave = |world: &mut dyn WorldAccess, played: usize| {
        while let Some((_, _, left)) = leaving.next_if(|(_, after, _)| *after <= played) {
            crate::context::with_resource_mut::<PlayerTable, _>(world, |table| {
                table.source_left(*left);
            })
            .ok();
        }
    };
    for (played, logged) in order
        .range(first..)
        .take_while(|logged| logged.tick == tick)
        .enumerate()
    {
        leave(&mut *world, played);
        let lane = &mut lanes[logged.lane];
        // By its declaration, never by its number, which a reload may give another; a
        // command the registry no longer holds is not replayed.
        let Entry::Play(handler) = lane.decl.entry else {
            continue;
        };
        let held = match lane.held_by {
            Some((number, held)) if number == registry.number => held,
            _ => {
                #[cfg(test)]
                crate::probe::count(crate::probe::Probe::DeclLookup);
                let held = registry.find_decl(lane.decl);
                lane.held_by = Some((registry.number, held));
                held
            }
        };
        let Some(command) = held else {
            continue;
        };
        // The world came back without the presses and the releases replayed here: noted again, so
        // that the release of a press replayed passes the quota as it did.
        if let Some(change) = crate::play_sink::button_of(command, lane.slots[logged.slot].as_ref())
        {
            crate::context::with_resource_mut::<PlayerTable, _>(&mut *world, |table| {
                table.note_button(&logged.stamp, change);
            })
            .ok();
        }
        if copy_value(lane.result.as_mut(), lane.blank.as_ref()).is_err() {
            continue;
        }
        let outcome = handler(
            lane.slots[logged.slot].as_ref(),
            lane.result.as_mut(),
            &mut PlayCtx {
                world: &mut *world,
                stamp: &logged.stamp,
            },
        );
        match outcome {
            Ok(_) => report.replayed += 1,
            Err(_) => report.failed += 1,
        }
    }
    leave(world, usize::MAX);
    report
}
