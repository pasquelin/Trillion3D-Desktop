//! The in-process shortcut of paired tracks (option `paired-tracks`, docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/008-commandes-les-commandes-de-jeu-une-estamp.md
//! §3.16): never a gate. The mirror's node 1 reserves a place before applying an action,
//! then writes its arguments, validated already in this process, its whole stamp and the step it
//! applied at; the authority's node 1 plays them at that same step, in the same order, with the
//! checks of node 1 (`PairConsumer::play_step`). A full queue refuses the action before it is
//! applied anywhere; a place reserved and not written goes back (`PairQueue::give_back`, or the
//! drop of a `PairSlot`). Only the `input` commands have a lane: the table of lanes is the guard.
//! The sources that leave the mirror follow the same way, so that both tables of players let go
//! the same windows.

use core::num::NonZeroUsize;

use t3dd_base::TickIndex;
use t3dd_collections::{SpscConsumer, SpscRing};
use t3dd_reflect::{Reflect, copy_value};

use crate::codes;
use crate::context::PlayCtx;
use crate::decl::{CommandDecl, CommandId, Entry, PlayInput, PlayKind};
use crate::error::CommandError;
use crate::ids::CallOrigin;
use crate::play::{Admission, LatePolicy, PlayStamp, PlayerTable, SourceLeft, StepInputs};
use crate::registry::Registry;

/// The marker of the option in the binary: read by the entry of its code.
const MARKER: &str = "t3dd-option:t3dd_command:paired-tracks";

/// One thing the mirror hands to the authority, at the step it happened.
enum PairEntry {
    /// An action applied.
    Input {
        lane: usize,
        at: TickIndex,
        stamp: PlayStamp,
        args: Box<dyn Reflect>,
    },
    /// A source that left.
    Left { at: TickIndex, left: SourceLeft },
}

impl PairEntry {
    /// The step it happened at in the mirror.
    fn at(&self) -> TickIndex {
        match self {
            Self::Input { at, .. } | Self::Left { at, .. } => *at,
        }
    }
}

/// What the authority gives back: the place of an action, or that of a source that left.
enum PairReturn {
    Place(PairPlace),
    Left,
}

/// The number of the command of a lane in the registry of number `registry`, none when that
/// registry does not hold its declaration: looked up once for a registry, never at each action.
#[derive(Clone, Copy)]
struct HeldBy {
    registry: u64,
    command: Option<CommandId>,
}

impl HeldBy {
    /// The number `decl` has in `registry`.
    fn of(registry: &Registry, decl: &'static CommandDecl) -> Self {
        Self {
            registry: registry.number,
            command: registry.find_decl(decl),
        }
    }
}

/// One lane: the free places of one `input` command, on the mirror's side.
struct PairLane {
    /// Its declaration, kept: a reload renumbers the commands, never moves a declaration.
    decl: &'static CommandDecl,
    command: Option<CommandId>,
    free: Vec<Box<dyn Reflect>>,
}

/// One lane on the authority's side: where the result of its action goes, emptied from `blank`
/// before each.
struct PlayedLane {
    decl: &'static CommandDecl,
    held: HeldBy,
    result: Box<dyn Reflect>,
    blank: Box<dyn Reflect>,
}

/// A place of the queue reserved for an action, owned by who reserved it between the two calls
/// of the hook of a boundary: written by `PairQueue::write`, or given back by
/// `PairQueue::give_back`. Dropped alone, it is lost to its lane.
#[must_use = "a place neither written nor given back is lost to its lane"]
pub struct PairPlace {
    lane: usize,
    value: Box<dyn Reflect>,
}

/// A place reserved by the mirror, one at a time: written by `commit`, or given back when it is
/// dropped without it (the mirror refused the action after reserving it).
#[must_use = "a place dropped is given back, nothing written"]
pub struct PairSlot<'q> {
    queue: &'q mut PairQueue,
    /// The place, until it is written.
    place: Option<PairPlace>,
}

/// The mirror's side: one producer, the mirror's node 1.
pub struct PairQueue {
    lanes: Vec<PairLane>,
    /// The registry the lanes are numbered by.
    registry: u64,
    /// The places left for the sources that leave.
    left_free: usize,
    ring: SpscRing<PairEntry>,
    returns: SpscConsumer<PairReturn>,
}

/// The authority's side: one consumer, the authority's node 1.
pub struct PairConsumer {
    lanes: Vec<PlayedLane>,
    entries: SpscConsumer<PairEntry>,
    returns: SpscRing<PairReturn>,
}

/// What a step of the authority played of the actions copied.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct PairReport {
    /// Actions applied.
    pub played: u32,
    /// Actions the authority refused, or whose handler failed, where the mirror applied them: the
    /// two worlds differ.
    pub differing: u32,
    /// Actions and sources copied at a step the authority had passed: applied late, 0 in a pair
    /// whose march is bound.
    pub late: u32,
}

impl PairQueue {
    /// The queue of a pair, `capacity` places per lane (`command.play.pair_queue_capacity`),
    /// every place reserved now, and as many for the sources that leave. `capacity` comes checked,
    /// in the range of its setting (the registry of settings judges; checked in a debug build).
    /// `None` for a registry of no game action: no lane, so no queue, nothing made for what it
    /// never holds; told once, here, never at an action. A `capacity` of 0, out of that contract,
    /// gives `None` too: no place, no queue.
    pub fn new(registry: &Registry, capacity: u32) -> Option<(PairQueue, PairConsumer)> {
        core::hint::black_box(MARKER);
        debug_assert!(
            (crate::play::PLAY_PAIR_QUEUE_CAPACITY_LEAST
                ..=crate::play::PLAY_PAIR_QUEUE_CAPACITY_MOST)
                .contains(&capacity),
            "`command.play.pair_queue_capacity` out of its range: {capacity}"
        );
        let per_lane = usize::try_from(capacity).unwrap_or(0);
        let mut lanes = Vec::new();
        let mut played = Vec::new();
        for command in &registry.commands {
            let decl = command.decl;
            let (PlayKind::Input, Some(make), Some(result)) = (
                decl.play,
                decl.args.default_value,
                decl.result.default_value,
            ) else {
                continue;
            };
            let held = HeldBy::of(registry, decl);
            lanes.push(PairLane {
                decl,
                command: held.command,
                free: (0..per_lane).map(|_| make()).collect(),
            });
            played.push(PlayedLane {
                decl,
                held,
                result: result(),
                blank: result(),
            });
        }
        if lanes.is_empty() {
            return None;
        }
        // A place of the ring per place of the lanes, and per source that leaves.
        let total = NonZeroUsize::new(per_lane.saturating_mul(lanes.len() + 1))?;
        let (ring, entries) = SpscRing::new(total);
        let (returns_ring, returns) = SpscRing::new(total);
        Some((
            PairQueue {
                lanes,
                registry: registry.number,
                left_free: per_lane,
                ring,
                returns,
            },
            PairConsumer {
                lanes: played,
                entries,
                returns: returns_ring,
            },
        ))
    }

    /// Numbers the lanes by `registry`, when it is another than the last one: a comparison
    /// otherwise.
    pub fn follow(&mut self, registry: &Registry) {
        if self.registry == registry.number {
            return;
        }
        self.registry = registry.number;
        for lane in &mut self.lanes {
            lane.command = HeldBy::of(registry, lane.decl).command;
        }
    }

    /// Takes back the places the authority gave back.
    fn take_returns(&mut self) {
        while let Some(back) = self.returns.pop() {
            match back {
                PairReturn::Place(place) => self.give_back(place),
                PairReturn::Left => self.left_free += 1,
            }
        }
    }

    /// Reserves a place for an action of `command`, kept by the caller until it writes it or
    /// gives it back: `play.not_an_input` without a lane, `play.pair_queue_full` without a place
    /// (the action is then applied nowhere).
    pub fn reserve_place(&mut self, command: CommandId) -> Result<PairPlace, CommandError> {
        self.take_returns();
        let lane = self
            .lanes
            .iter()
            .position(|lane| lane.command == Some(command))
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
        Ok(PairPlace { lane, value })
    }

    /// Reserves a place as `reserve_place` does, given back when it is dropped.
    pub fn reserve(&mut self, command: CommandId) -> Result<PairSlot<'_>, CommandError> {
        let place = self.reserve_place(command)?;
        Ok(PairSlot {
            queue: self,
            place: Some(place),
        })
    }

    /// The place `place` is free again, nothing written in it.
    pub fn give_back(&mut self, place: PairPlace) {
        if let Some(lane) = self.lanes.get_mut(place.lane) {
            lane.free.push(place.value);
        }
    }

    /// Writes in `place` the arguments `args` of an action applied at the step `at`, with its
    /// stamp unchanged: refused, the place given back, when they are not those of the command the
    /// place was reserved for.
    pub fn write(
        &mut self,
        mut place: PairPlace,
        at: TickIndex,
        stamp: &PlayStamp,
        args: &dyn Reflect,
    ) -> Result<(), CommandError> {
        if copy_value(place.value.as_mut(), args).is_err() {
            self.give_back(place);
            return Err(CommandError::new(
                codes::INVALID_ARGUMENTS,
                t3dd_base::message!(
                    "the arguments are not those of the command the place was reserved for"
                ),
            ));
        }
        let entry = PairEntry::Input {
            lane: place.lane,
            at,
            stamp: *stamp,
            args: place.value,
        };
        // A place of the ring per place of the lanes: it never refuses.
        self.ring.push(entry).map_err(|_| crate::gate::internal())
    }

    /// Hands the authority the source `left` that left at the step `at`. Whether there was a
    /// place for it: without one, the authority keeps the windows of that source.
    pub fn write_left(&mut self, at: TickIndex, left: SourceLeft) -> bool {
        self.take_returns();
        let Some(free) = self.left_free.checked_sub(1) else {
            return false;
        };
        self.left_free = free;
        self.ring.push(PairEntry::Left { at, left }).is_ok()
    }

    /// The free places of the lane of `command`.
    pub fn free(&self, command: CommandId) -> usize {
        self.lanes
            .iter()
            .find(|lane| lane.command == Some(command))
            .map_or(0, |lane| lane.free.len())
    }
}

impl PairSlot<'_> {
    /// Writes an action of type `C` applied at the step `at` in its place, with its stamp
    /// unchanged: refused, the place given back, when `C` is not the command the place was
    /// reserved for.
    #[inline]
    pub fn commit<C: PlayInput>(
        self,
        at: TickIndex,
        stamp: &PlayStamp,
        args: &C::Args,
    ) -> Result<(), CommandError> {
        self.commit_erased(at, stamp, args)
    }

    /// The erased core of `commit`.
    pub fn commit_erased(
        mut self,
        at: TickIndex,
        stamp: &PlayStamp,
        args: &dyn Reflect,
    ) -> Result<(), CommandError> {
        match self.place.take() {
            Some(place) => self.queue.write(place, at, stamp, args),
            None => Err(crate::gate::internal()),
        }
    }
}

impl Drop for PairSlot<'_> {
    fn drop(&mut self) {
        if let Some(place) = self.place.take() {
            self.queue.give_back(place);
        }
    }
}

impl PairConsumer {
    /// Plays, at the boundary of the step `step.tick` of the authority, what the mirror did at
    /// that step, in its order: each action with the checks of node 1 (player known, duplicate,
    /// quota), its stamp unchanged but its origin, `pair_copy`; each source that left. Places go
    /// back to the mirror as they are read. No envelope, no allocation. What the mirror did at a
    /// later step waits for that step.
    pub fn play_step(&mut self, step: &mut StepInputs<'_>) -> PairReport {
        let mut report = PairReport::default();
        while self
            .entries
            .peek()
            .is_some_and(|entry| entry.at() <= step.tick)
        {
            let Some(entry) = self.entries.pop() else {
                break;
            };
            report.late += u32::from(entry.at() < step.tick);
            let back = match entry {
                PairEntry::Left { left, .. } => {
                    crate::context::with_resource_mut::<PlayerTable, _>(
                        &mut *step.world,
                        |table| table.source_left(left),
                    )
                    .ok();
                    PairReturn::Left
                }
                PairEntry::Input {
                    lane, stamp, args, ..
                } => {
                    if self.play(lane, &stamp, args.as_ref(), step) {
                        report.played += 1;
                    } else {
                        report.differing += 1;
                    }
                    PairReturn::Place(PairPlace { lane, value: args })
                }
            };
            let back = self.returns.push(back);
            debug_assert!(back.is_ok(), "a ring of a place per entry of the queue");
        }
        report
    }

    /// Plays the action of `lane`; whether it applied.
    fn play(
        &mut self,
        lane: usize,
        stamp: &PlayStamp,
        args: &dyn Reflect,
        step: &mut StepInputs<'_>,
    ) -> bool {
        let Some(lane) = self.lanes.get_mut(lane) else {
            return false;
        };
        if lane.held.registry != step.registry.number {
            lane.held = HeldBy::of(step.registry, lane.decl);
        }
        let (Some(command), Entry::Play(handler)) = (lane.held.command, lane.decl.entry) else {
            return false;
        };
        let button = crate::play_sink::button_of(command, args);
        let quota = step.quota_of(lane.decl.play_rate);
        // Late at the mirror, it was applied there: late here as there, never refused for it.
        let late = step.is_late(&stamp.target).then_some(LatePolicy::ApplyNow);
        let admitted =
            crate::context::with_resource_mut::<PlayerTable, _>(&mut *step.world, |table| {
                table.admit(stamp, button, step.tick, quota, late)
            });
        if !matches!(admitted, Ok(Admission::Apply))
            || copy_value(lane.result.as_mut(), lane.blank.as_ref()).is_err()
        {
            return false;
        }
        let stamp = PlayStamp {
            origin: CallOrigin::PairCopy,
            ..*stamp
        };
        handler(
            args,
            lane.result.as_mut(),
            &mut PlayCtx {
                world: &mut *step.world,
                stamp: &stamp,
            },
        )
        .is_ok()
    }
}
