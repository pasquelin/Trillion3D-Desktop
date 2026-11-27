//! The in-process shortcut of paired tracks (option `paired-tracks`, docs/design/commandes.md
//! §3.16): never a gate. The mirror's node 1 reserves a place before applying an action,
//! then writes its arguments, validated already in this process, and its whole stamp,
//! unchanged; the authority's node 1 reads them in order. A full queue refuses the action
//! before it is applied anywhere; a place reserved and not written is given back. Only the
//! `input` commands have a lane: the table of lanes is the guard.

use core::num::NonZeroUsize;

use t3dd_collections::{SpscConsumer, SpscRing};
use t3dd_reflect::{Reflect, copy_value};

use crate::codes;
use crate::decl::{CommandId, PlayInput, PlayKind};
use crate::error::CommandError;
use crate::play::PlayStamp;
use crate::registry::Registry;

/// The marker of the option in the binary: read by the entry of its code.
const MARKER: &str = "t3dd-option:t3dd_command:paired-tracks";

/// One action handed to the authority.
struct PairEntry {
    lane: usize,
    command: CommandId,
    stamp: PlayStamp,
    args: Box<dyn Reflect>,
}

/// One lane: the free places of one `input` command, on the mirror's side.
struct PairLane {
    command: CommandId,
    free: Vec<Box<dyn Reflect>>,
}

/// A place reserved by the mirror, written by `commit` or given back by `cancel`.
pub struct PairSlot {
    lane: usize,
    value: Box<dyn Reflect>,
}

/// A place given back to its lane: the lane, and the value its place holds.
type Returned = (usize, Box<dyn Reflect>);

/// The mirror's ends: the producer of the actions, the consumer of the returns.
type MirrorEnds = (SpscRing<PairEntry>, SpscConsumer<Returned>);

/// The authority's ends: the consumer of the actions, the producer of the returns.
type AuthorityEnds = (SpscConsumer<PairEntry>, SpscRing<Returned>);

/// The mirror's side: one producer, the mirror's node 1.
pub struct PairQueue {
    lanes: Vec<PairLane>,
    /// The ring of the actions and the returns of their places; none without a place (a
    /// registry of no game action has no lane).
    ends: Option<MirrorEnds>,
}

/// The authority's side: one consumer, the authority's node 1.
pub struct PairConsumer {
    /// The other ends of the two rings, none as on the mirror's side.
    ends: Option<AuthorityEnds>,
    current: Option<PairEntry>,
}

impl PairQueue {
    /// The queue of a pair, `capacity` places per lane (`command.play.pair_queue_capacity`),
    /// every place reserved now. `capacity` comes checked, in the range of its setting (the
    /// registry of settings judges; checked in a debug build). A registry of no game action
    /// has no lane, and its queue no ring: nothing is made for what it never holds.
    pub fn new(registry: &Registry, capacity: u32) -> (PairQueue, PairConsumer) {
        core::hint::black_box(MARKER);
        debug_assert!(
            (crate::play::PLAY_PAIR_QUEUE_CAPACITY_LEAST
                ..=crate::play::PLAY_PAIR_QUEUE_CAPACITY_MOST)
                .contains(&capacity),
            "`command.play.pair_queue_capacity` out of its range: {capacity}"
        );
        let per_lane = usize::try_from(capacity).unwrap_or(0);
        let lanes: Vec<PairLane> = registry
            .commands
            .iter()
            .enumerate()
            .filter(|(_, command)| command.decl.play == PlayKind::Input)
            .filter_map(|(rank, command)| {
                let make = command.decl.args.default_value?;
                Some(PairLane {
                    command: CommandId(u32::try_from(rank).ok()?),
                    free: (0..per_lane).map(|_| make()).collect(),
                })
            })
            .collect();
        let (mirror, authority) = match NonZeroUsize::new(per_lane.saturating_mul(lanes.len())) {
            Some(total) => {
                let (ring, entries) = SpscRing::new(total);
                let (returns_ring, returns) = SpscRing::new(total);
                (Some((ring, returns)), Some((entries, returns_ring)))
            }
            None => (None, None),
        };
        (
            PairQueue {
                lanes,
                ends: mirror,
            },
            PairConsumer {
                ends: authority,
                current: None,
            },
        )
    }

    /// Reserves a place for an action of `command`: `play.not_an_input` without a lane,
    /// `play.pair_queue_full` without a place (the action is then applied nowhere).
    pub fn reserve(&mut self, command: CommandId) -> Result<PairSlot, CommandError> {
        if let Some((_, returns)) = self.ends.as_mut() {
            while let Some((lane, value)) = returns.pop() {
                if let Some(lane) = self.lanes.get_mut(lane) {
                    lane.free.push(value);
                }
            }
        }
        let lane = self
            .lanes
            .iter()
            .position(|lane| lane.command == command)
            .ok_or_else(|| {
                CommandError::new(
                    codes::NOT_AN_INPUT,
                    t3dd_base::message!("only a game action has a lane in the paired queue"),
                )
            })?;
        let value = match &self.ends {
            Some((ring, _)) if !ring.is_full() => self.lanes[lane].free.pop(),
            _ => None,
        };
        let Some(value) = value else {
            return Err(CommandError::new(
                codes::PAIR_QUEUE_FULL,
                t3dd_base::message!("the paired queue is full; the action is applied nowhere"),
            )
            .worth_retrying());
        };
        Ok(PairSlot { lane, value })
    }

    /// Writes an action of type `C` in its place, with its stamp unchanged.
    #[inline]
    pub fn commit<C: PlayInput>(&mut self, slot: PairSlot, stamp: &PlayStamp, args: &C::Args) {
        self.commit_erased(slot, stamp, args);
    }

    /// The erased core of `commit`.
    pub fn commit_erased(&mut self, mut slot: PairSlot, stamp: &PlayStamp, args: &dyn Reflect) {
        let Some(lane) = self.lanes.get(slot.lane) else {
            return;
        };
        if copy_value(slot.value.as_mut(), args).is_err() {
            self.cancel(slot);
            return;
        }
        let entry = PairEntry {
            lane: slot.lane,
            command: lane.command,
            stamp: *stamp,
            args: slot.value,
        };
        let refused = match self.ends.as_mut() {
            Some((ring, _)) => ring.push(entry).err(),
            None => Some(entry),
        };
        if let Some(entry) = refused
            && let Some(lane) = self.lanes.get_mut(entry.lane)
        {
            lane.free.push(entry.args);
        }
    }

    /// Gives a place back: the mirror refused the action after reserving it.
    pub fn cancel(&mut self, slot: PairSlot) {
        if let Some(lane) = self.lanes.get_mut(slot.lane) {
            lane.free.push(slot.value);
        }
    }

    /// The free places of the lane of `command`.
    pub fn free(&self, command: CommandId) -> usize {
        self.lanes
            .iter()
            .find(|lane| lane.command == command)
            .map_or(0, |lane| lane.free.len())
    }
}

impl PairConsumer {
    /// The next action, in order: its command, its stamp, its arguments. The place goes back
    /// to the mirror at the next call.
    pub fn take_next(&mut self) -> Option<(CommandId, PlayStamp, &dyn Reflect)> {
        let (entries, returns) = self.ends.as_mut()?;
        if let Some(done) = self.current.take()
            && let Err((lane, value)) = returns.push((done.lane, done.args))
        {
            drop((lane, value));
        }
        let entry = entries.pop()?;
        let entry = self.current.insert(entry);
        Some((entry.command, entry.stamp, entry.args.as_ref()))
    }
}
