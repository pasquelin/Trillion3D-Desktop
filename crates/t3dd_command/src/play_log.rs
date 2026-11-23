//! The journal of applied game actions (option `rollback`, docs/design/commandes.md §3.16):
//! what a resimulation or a rewind replays. One lane per `input` command, its places
//! reserved with the window, plus a ring of the order; full, its oldest steps go. Nothing of
//! it exists without the option.

use std::collections::VecDeque;

use t3dd_base::TickIndex;
use t3dd_reflect::{Reflect, copy_value};

use crate::context::{PlayCtx, WorldAccess};
use crate::decl::{CommandDecl, CommandId, Entry, PlayKind};
use crate::play::PlayStamp;
use crate::registry::Registry;

/// The marker of the option in the binary: read by the entry of its code.
const MARKER: &str = "t3dd-option:t3dd_command:rollback";

/// One lane: the places of the arguments of one `input` command.
struct Lane {
    command: CommandId,
    decl: &'static CommandDecl,
    slots: Vec<Box<dyn Reflect>>,
    next: usize,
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
    order: VecDeque<Logged>,
    capacity: usize,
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
    /// now: each lane holds the total, and the ring of the order too.
    pub fn new(registry: &Registry, capacity: u32) -> Self {
        core::hint::black_box(MARKER);
        let capacity = usize::try_from(capacity).unwrap_or(0);
        let lanes = registry
            .commands
            .iter()
            .enumerate()
            .filter(|(_, command)| command.decl.play == PlayKind::Input)
            .filter_map(|(rank, command)| {
                let make = command.decl.args.default_value?;
                Some(Lane {
                    command: CommandId(u32::try_from(rank).ok()?),
                    decl: command.decl,
                    slots: (0..capacity).map(|_| make()).collect(),
                    next: 0,
                })
            })
            .collect();
        Self {
            lanes,
            order: VecDeque::with_capacity(capacity),
            capacity,
        }
    }

    /// Keeps an applied action; full, the oldest goes. Never allocates.
    pub fn record(
        &mut self,
        tick: TickIndex,
        command: CommandId,
        stamp: &PlayStamp,
        args: &dyn Reflect,
    ) -> bool {
        if self.capacity == 0 {
            return false;
        }
        let Some(lane_rank) = self.lanes.iter().position(|lane| lane.command == command) else {
            return false;
        };
        let lane = &mut self.lanes[lane_rank];
        let slot = lane.next;
        if copy_value(lane.slots[slot].as_mut(), args).is_err() {
            return false;
        }
        lane.next = (slot + 1) % self.capacity;
        if self.order.len() == self.capacity {
            self.order.pop_front();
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
        self.order.front().map(|logged| logged.tick)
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

/// Replays the actions kept for `tick`, in their order: no envelope, no topic.
pub fn replay_logged_inputs(
    registry: &Registry,
    log: &PlayLog,
    tick: TickIndex,
    world: &mut dyn WorldAccess,
) -> ReplayReport {
    let _ = registry;
    let mut report = ReplayReport::default();
    for logged in log.order.iter().filter(|logged| logged.tick == tick) {
        let lane = &log.lanes[logged.lane];
        let Entry::Play(handler) = lane.decl.entry else {
            continue;
        };
        let Some(make) = lane.decl.result.default_value else {
            continue;
        };
        let mut result = make();
        let outcome = handler(
            lane.slots[logged.slot].as_ref(),
            result.as_mut(),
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
