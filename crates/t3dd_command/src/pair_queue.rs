//! The in-process shortcut of paired tracks (option `paired-tracks`, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/008-commandes-les-commandes-de-jeu-une-estamp.md
//! §3.16): never a gate. The mirror's node 1 reserves a place before applying an action,
//! then writes its arguments, validated already in this process, and its whole stamp,
//! unchanged; the authority's node 1 reads them in order. A full queue refuses the action
//! before it is applied anywhere; a place reserved and not written goes back when its
//! `PairSlot` goes. Only the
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

/// A place reserved by the mirror, one at a time: written by `commit`, or given back when it is
/// dropped without it (the mirror refused the action after reserving it).
#[must_use = "a place dropped is given back, nothing written"]
pub struct PairSlot<'q> {
    queue: &'q mut PairQueue,
    lane: usize,
    /// The arguments of the place, until it is written.
    value: Option<Box<dyn Reflect>>,
}

/// The mirror's side: one producer, the mirror's node 1.
pub struct PairQueue {
    lanes: Vec<PairLane>,
    ring: SpscRing<PairEntry>,
    returns: SpscConsumer<(usize, Box<dyn Reflect>)>,
}

/// The authority's side: one consumer, the authority's node 1.
pub struct PairConsumer {
    entries: SpscConsumer<PairEntry>,
    returns: SpscRing<(usize, Box<dyn Reflect>)>,
    current: Option<PairEntry>,
}

impl PairQueue {
    /// The queue of a pair, `capacity` places per lane (`command.play.pair_queue_capacity`),
    /// every place reserved now. `capacity` comes checked, in the range of its setting (the
    /// registry of settings judges; checked in a debug build). `None` for a registry of no
    /// game action: no lane, so no queue, nothing made for what it never holds; told once,
    /// here, never at an action. A `capacity` of 0, out of that contract, gives `None` too:
    /// no place, no queue.
    pub fn new(registry: &Registry, capacity: u32) -> Option<(PairQueue, PairConsumer)> {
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
        let total = NonZeroUsize::new(per_lane.saturating_mul(lanes.len()))?;
        let (ring, entries) = SpscRing::new(total);
        let (returns_ring, returns) = SpscRing::new(total);
        Some((
            PairQueue {
                lanes,
                ring,
                returns,
            },
            PairConsumer {
                entries,
                returns: returns_ring,
                current: None,
            },
        ))
    }

    /// Reserves a place for an action of `command`: `play.not_an_input` without a lane,
    /// `play.pair_queue_full` without a place (the action is then applied nowhere).
    pub fn reserve(&mut self, command: CommandId) -> Result<PairSlot<'_>, CommandError> {
        while let Some((lane, value)) = self.returns.pop() {
            if let Some(lane) = self.lanes.get_mut(lane) {
                lane.free.push(value);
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
        let Some(value) = self.lanes[lane].free.pop() else {
            return Err(CommandError::new(
                codes::PAIR_QUEUE_FULL,
                t3dd_base::message!("the paired queue is full; the action is applied nowhere"),
            )
            .worth_retrying());
        };
        Ok(PairSlot {
            queue: self,
            lane,
            value: Some(value),
        })
    }

    /// The free places of the lane of `command`.
    pub fn free(&self, command: CommandId) -> usize {
        self.lanes
            .iter()
            .find(|lane| lane.command == command)
            .map_or(0, |lane| lane.free.len())
    }
}

impl PairSlot<'_> {
    /// Writes an action of type `C` in its place, with its stamp unchanged: refused, the place
    /// given back, when `C` is not the command the place was reserved for.
    #[inline]
    pub fn commit<C: PlayInput>(
        self,
        stamp: &PlayStamp,
        args: &C::Args,
    ) -> Result<(), CommandError> {
        self.commit_erased(stamp, args)
    }

    /// The erased core of `commit`.
    pub fn commit_erased(
        mut self,
        stamp: &PlayStamp,
        args: &dyn Reflect,
    ) -> Result<(), CommandError> {
        let written = self
            .value
            .as_mut()
            .is_some_and(|value| copy_value(value.as_mut(), args).is_ok());
        if !written {
            return Err(CommandError::new(
                codes::INVALID_ARGUMENTS,
                t3dd_base::message!(
                    "the arguments are not those of the command the place was reserved for"
                ),
            ));
        }
        let Some(args) = self.value.take() else {
            return Err(crate::gate::internal());
        };
        let entry = PairEntry {
            lane: self.lane,
            command: self.queue.lanes[self.lane].command,
            stamp: *stamp,
            args,
        };
        // A place of the ring per place of the lanes: it never refuses.
        self.queue.ring.push(entry).map_err(|entry| {
            self.value = Some(entry.args);
            crate::gate::internal()
        })
    }
}

impl Drop for PairSlot<'_> {
    fn drop(&mut self) {
        if let Some(value) = self.value.take() {
            self.queue.lanes[self.lane].free.push(value);
        }
    }
}

impl PairConsumer {
    /// The next action, in order: its command, its stamp, its arguments. The place goes back
    /// to the mirror at the next call.
    pub fn take_next(&mut self) -> Option<(CommandId, PlayStamp, &dyn Reflect)> {
        if let Some(done) = self.current.take() {
            let back = self.returns.push((done.lane, done.args));
            debug_assert!(back.is_ok(), "a ring of a place per place of the lanes");
        }
        let entry = self.entries.pop()?;
        let entry = self.current.insert(entry);
        Some((entry.command, entry.stamp, entry.args.as_ref()))
    }
}
