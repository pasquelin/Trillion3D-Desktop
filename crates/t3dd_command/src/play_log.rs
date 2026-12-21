//! The journal of applied game actions (option `rollback`, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/008-commandes-les-commandes-de-jeu-une-estamp.md §3.16):
//! what a resimulation or a rewind replays. One lane per `input` command, its places
//! reserved with the window, plus a ring of the order; full, its oldest steps go. Nothing of
//! it exists without the option.

use std::collections::VecDeque;

use t3dd_base::TickIndex;
use t3dd_reflect::{Reflect, copy_value};

use crate::context::{PlayCtx, WorldAccess};
use crate::decl::{CommandDecl, Entry, PlayKind};
use crate::play::PlayStamp;
use crate::registry::Registry;

/// The marker of the option in the binary: read by the entry of its code.
const MARKER: &str = "t3dd-option:t3dd_command:rollback";

/// One lane: the places of the arguments of one `input` command, and the place of its
/// result at a replay, emptied from `blank` before each action.
struct Lane {
    /// Its declaration, kept: a reload renumbers the commands, never moves a declaration.
    decl: &'static CommandDecl,
    slots: Vec<Box<dyn Reflect>>,
    next: usize,
    result: Box<dyn Reflect>,
    blank: Box<dyn Reflect>,
    /// Whether the registry of this number holds its declaration: looked up once for a
    /// registry, never at each action replayed.
    held_by: Option<(u64, bool)>,
}

/// One action of the order.
#[derive(Clone, Copy)]
struct Logged {
    tick: TickIndex,
    lane: usize,
    slot: usize,
    stamp: PlayStamp,
}

/// The journal of the game actions of one track.
pub struct PlayLog {
    lanes: Vec<Lane>,
    /// The actions, in the order of their steps.
    order: VecDeque<Logged>,
    capacity: usize,
    /// The step that lost some of its actions to a full order (it held more than the
    /// capacity alone): never shown by `floor`.
    broken: Option<TickIndex>,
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
        core::hint::black_box(MARKER);
        debug_assert!(
            (crate::play::PLAY_LOG_CAPACITY_LEAST..=crate::play::PLAY_LOG_CAPACITY_MOST)
                .contains(&capacity),
            "`command.play.log_capacity` out of its range: {capacity}"
        );
        let capacity = usize::try_from(capacity).unwrap_or(0);
        let lanes = registry
            .commands
            .iter()
            .filter(|command| command.decl.play == PlayKind::Input)
            .filter_map(|command| {
                let make = command.decl.args.default_value?;
                let result = command.decl.result.default_value?;
                Some(Lane {
                    decl: command.decl,
                    slots: (0..capacity).map(|_| make()).collect(),
                    next: 0,
                    result: result(),
                    blank: result(),
                    held_by: None,
                })
            })
            .collect();
        Self {
            lanes,
            order: VecDeque::with_capacity(capacity),
            capacity,
            broken: None,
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
        let lane = &mut self.lanes[lane_rank];
        let slot = lane.next;
        if copy_value(lane.slots[slot].as_mut(), args).is_err() {
            return false;
        }
        lane.next = (slot + 1) % self.capacity;
        if self.order.len() == self.capacity {
            // Full: every action of the oldest step goes, never a part of it.
            let oldest = self.order.front().map(|logged| logged.tick);
            while self.order.front().map(|logged| logged.tick) == oldest {
                self.order.pop_front();
            }
            if oldest == Some(tick) {
                self.broken = Some(tick);
            }
        }
        self.order.push_back(Logged {
            tick,
            lane: lane_rank,
            slot,
            stamp: *stamp,
        });
        true
    }

    /// The oldest step whose actions are all kept: a track never goes back past it.
    pub fn floor(&self) -> Option<TickIndex> {
        let first = self.order.front()?.tick;
        match self.broken {
            Some(broken) if broken >= first => {
                let after = self.order.partition_point(|logged| logged.tick <= broken);
                self.order.get(after).map(|logged| logged.tick)
            }
            _ => Some(first),
        }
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
    let PlayLog { lanes, order, .. } = log;
    for logged in order
        .range(first..)
        .take_while(|logged| logged.tick == tick)
    {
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
                let held = registry.find_decl(lane.decl).is_some();
                lane.held_by = Some((registry.number, held));
                held
            }
        };
        if !held {
            continue;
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
    report
}
