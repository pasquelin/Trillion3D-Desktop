//! What a module that plays effects reads in a track that predicts: each effect once, however often
//! its step was played, those a correction made appear, those it took away.
//!
//! The boundary of a step judges the effects of the step before, played or played again, against the
//! ledger of the track, in the order they were ranged. The lists and the ledger are reserved when the
//! track starts to keep its steps. In any other track, the module reads its inbox straight.

use core::any::{Any, TypeId};

use t3dd_base::{Rate, TickIndex};
use t3dd_ecs::{
    EcsError, Event, EventInbox, EventReaderId, PresentationKey, Resource, ResourceDecl, World,
};
use t3dd_reflect::{TypeDesc, ValueKind};

use super::ledger::{EffectCounts, EffectLedger, EffectVerdict, LedgerSpec, effect_key};
use crate::settings::{FrameEffectsSettings, read_copy};

/// Fixed (format): the name of the reader of the book in each ring of effects.
const READER: &str = "frame.effects";

/// Fixed (structure): the low bits of a key that say the list of its type, which a cancelled effect
/// goes back to. The 48 others tell apart the 4 096 effects of a step, one confusion in 30 million
/// steps.
const LANE_BITS: u32 = 16;

/// Fixed (structure): the places of a list for each effect of a step at most: as many cancelled as
/// sent.
const PLACES_PER_EFFECT: usize = 2;

/// What names an effect: the same each time its step is played.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct EffectId {
    /// The step it is of.
    pub step: TickIndex,
    /// Its key in that step, its type included.
    pub key: u64,
}

/// What a module does with an effect.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum EffectTold<'e, E> {
    /// Play it.
    Play {
        /// What names it, for a later `Cancel`.
        id: EffectId,
        /// The effect.
        value: &'e E,
        /// The steps since its own: 0 but for one a correction made appear.
        late_by: u64,
    },
    /// It was played, and a correction took it away.
    Cancel {
        /// What names it.
        id: EffectId,
        /// How long a sound takes to fade out, in milliseconds (`frame.effects.cancel_fade_ms`).
        fade_ms: u32,
    },
}

/// One line of a list.
enum Line<E> {
    Play(EffectId, E, u64),
    Cancel(EffectId, u32),
}

/// What the boundary judges the effects of a step with.
struct Judge<'j> {
    ledger: &'j mut EffectLedger,
    step: TickIndex,
    /// Whether the step was played again.
    again: bool,
    /// The last step of the track.
    now: TickIndex,
    /// Whether the module reads the effects of this step in its inbox.
    straight: bool,
}

/// The list of a type of effects, whatever the type.
trait Lane: Any + Send + Sync {
    /// Reserves the places for `effects` a step, and reads from now on.
    fn open(&mut self, world: &World, rank: u64, effects: usize) -> Result<(), EcsError>;
    /// Forgets what the module read.
    fn clear(&mut self);
    /// Judges the effects ranged since the last time.
    fn judge(&mut self, world: &World, judge: &mut Judge<'_>) -> Result<(), EcsError>;
    /// The effect `id` is cancelled.
    fn cancel(&mut self, id: EffectId, fade_ms: u32);
    fn as_any(&self) -> &dyn Any;
}

struct LaneOf<E> {
    reader: EventReaderId,
    rank: u64,
    lines: Vec<Line<E>>,
}

impl<E: Event + Clone> Lane for LaneOf<E> {
    fn open(&mut self, world: &World, rank: u64, effects: usize) -> Result<(), EcsError> {
        self.rank = rank;
        self.lines = Vec::with_capacity(effects.saturating_mul(PLACES_PER_EFFECT));
        world.event_inbox::<E>(self.reader)?.for_each(|_| {});
        Ok(())
    }

    fn clear(&mut self) {
        self.lines.clear();
    }

    fn judge(&mut self, world: &World, judge: &mut Judge<'_>) -> Result<(), EcsError> {
        let (rank, lines) = (self.rank, &mut self.lines);
        // Half of the places stay for those cancelled.
        let most = lines.capacity() / PLACES_PER_EFFECT;
        world
            .event_inbox::<E>(self.reader)?
            .for_each_keyed(|key, value| {
                let (step, now) = (judge.step, judge.now);
                let id = id_of(&key, rank);
                let verdict = judge.ledger.admit(id.key, step, judge.again, now);
                let sent = matches!(verdict, EffectVerdict::Emit | EffectVerdict::EmitLate);
                if !sent || judge.straight {
                    return;
                }
                if lines.len() >= most {
                    judge.ledger.leave();
                } else {
                    let late_by = if judge.again {
                        now.0.saturating_sub(step.0)
                    } else {
                        0
                    };
                    lines.push(Line::Play(id, value.clone(), late_by));
                }
            })?;
        Ok(())
    }

    fn cancel(&mut self, id: EffectId, fade_ms: u32) {
        if self.lines.len() < self.lines.capacity() {
            self.lines.push(Line::Cancel(id, fade_ms));
        }
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

/// What names the event of `key` in the list `rank`.
fn id_of(key: &PresentationKey, rank: u64) -> EffectId {
    EffectId {
        step: key.step,
        key: ((effect_key(key) >> LANE_BITS) << LANE_BITS) | rank,
    }
}

/// What a track that predicts knows of its effects.
struct Kept {
    ledger: EffectLedger,
    /// The step opened last, whose effects are not judged yet, and whether it was played again.
    pending: Option<(TickIndex, bool)>,
    /// The last step of the track.
    newest: TickIndex,
    /// The effects of this step and before are read straight in the inbox.
    straight_to: TickIndex,
    /// The last step whose effects the lists told.
    judged: Option<TickIndex>,
}

/// The effects of a world: the lists of the types its modules play.
#[derive(Default)]
pub struct EffectBook {
    lanes: Vec<(TypeId, Box<dyn Lane>)>,
    kept: Option<Kept>,
    /// The step the lists are told at; none once it is over.
    told_at: Option<TickIndex>,
    /// The last step judged of a track that keeps its steps no more.
    closed_after: Option<TickIndex>,
}

/// Fixed (format): the description of the book as a resource.
static EFFECT_BOOK_DESC: TypeDesc = TypeDesc::opaque(
    TypeId::of::<EffectBook>(),
    "frame.effect_book",
    ValueKind::Composite,
    None,
);

/// The effects of each world: written by node 1 of a track that predicts, never a write of the game.
impl Resource for EffectBook {
    const DECL: &'static ResourceDecl = &ResourceDecl::opaque::<Self>(&EFFECT_BOOK_DESC)
        .every_step()
        .of_each_world();
}

impl EffectBook {
    /// The module that plays the effects `E` of `world` reads them through its book from now on. Once
    /// per type, out of a step, before the track keeps its steps.
    ///
    /// # Errors
    ///
    /// The world does not know `E`, or the book already has it (`EventReaderNameTaken`).
    pub fn follow<E: Event + Clone>(world: &mut World) -> Result<(), EcsError> {
        let reader = world.add_event_reader::<E>(READER)?;
        if world.resource::<Self>().is_err() {
            world.insert_resource(Self::default())?;
        }
        let lane = LaneOf::<E> {
            reader,
            rank: 0,
            lines: Vec::new(),
        };
        world
            .resource_mut::<Self>()?
            .lanes
            .push((TypeId::of::<E>(), Box::new(lane)));
        Ok(())
    }

    /// Calls `f` with what the module does at the step `now` with the effects `E`, in their order;
    /// `inbox` is its own, and its system runs at each step. Returns how many.
    ///
    /// # Errors
    ///
    /// `E` is not an event of presentation.
    pub fn read<E: Event>(
        &self,
        now: TickIndex,
        inbox: &mut EventInbox<'_, E>,
        mut f: impl FnMut(EffectTold<'_, E>),
    ) -> Result<u32, EcsError> {
        let lane = self
            .lanes
            .iter()
            .position(|(held, _)| *held == TypeId::of::<E>());
        let lines = lane
            .filter(|_| self.told_at == Some(now))
            .and_then(|at| self.lanes[at].1.as_any().downcast_ref::<LaneOf<E>>())
            .map_or(&[][..], |lane| &lane.lines);
        let mut told = t3dd_base::saturated_u32(lines.len());
        for line in lines {
            f(match line {
                Line::Play(id, value, late_by) => EffectTold::Play {
                    id: *id,
                    value,
                    late_by: *late_by,
                },
                Line::Cancel(id, fade_ms) => EffectTold::Cancel {
                    id: *id,
                    fade_ms: *fade_ms,
                },
            });
        }
        let rank = lane.map_or(0, t3dd_base::saturated_u64);
        inbox.for_each_keyed(|key, value| {
            let straight = lane.is_none()
                || match &self.kept {
                    Some(kept) => key.step <= kept.straight_to,
                    None => self.closed_after.is_none_or(|last| key.step > last),
                };
            if straight {
                told += 1;
                f(EffectTold::Play {
                    id: id_of(&key, rank),
                    value,
                    late_by: 0,
                });
            }
        })?;
        Ok(told)
    }

    /// What the ledger of the track did since it keeps its steps.
    pub fn counts(&self) -> EffectCounts {
        self.kept
            .as_ref()
            .map_or_else(EffectCounts::default, |kept| kept.ledger.counts())
    }

    /// The track keeps its last `window` steps from the step `tick` on: every place reserved.
    fn open(&mut self, world: &World, tick: TickIndex, window: u32) -> Result<(), EcsError> {
        let bounds = Bounds::of(world);
        let capacity = bounds
            .capacity
            .unwrap_or_else(|| bounds.max_per_step.saturating_mul(window));
        let effects = usize::try_from(bounds.max_per_step).unwrap_or(usize::MAX);
        for (rank, (_, lane)) in (0..).zip(&mut self.lanes) {
            lane.open(world, rank, effects)?;
        }
        self.kept = Some(Kept {
            ledger: EffectLedger::new(LedgerSpec {
                capacity,
                max_per_step: bounds.max_per_step,
                late_max_ticks: 0,
            }),
            pending: None,
            newest: tick,
            straight_to: tick,
            judged: None,
        });
        self.told_at = None;
        Ok(())
    }

    /// Judges the effects of the step opened last. No allocation.
    fn judge(&mut self, world: &World, rate: Rate) -> Result<(), EcsError> {
        let Some(kept) = &mut self.kept else {
            return Ok(());
        };
        let Some((step, again)) = kept.pending.take() else {
            return Ok(());
        };
        if !again {
            self.told_at = None;
            for (_, lane) in &mut self.lanes {
                lane.clear();
            }
        }
        let bounds = Bounds::of(world);
        let late_max = t3dd_command::steps_within(bounds.late_max_ms, rate);
        kept.ledger.set_bounds(
            bounds.max_per_step,
            u32::try_from(late_max).unwrap_or(u32::MAX),
        );
        kept.ledger.open_step(step, again);
        let mut judge = Judge {
            ledger: &mut kept.ledger,
            step,
            again,
            now: kept.newest,
            straight: !again && step <= kept.straight_to,
        };
        for (_, lane) in &mut self.lanes {
            lane.judge(world, &mut judge)?;
        }
        if !judge.straight {
            kept.judged = kept.judged.max(Some(step));
        }
        let lanes = &mut self.lanes;
        kept.ledger.close_step(step, again, |key| {
            let rank = usize::try_from(key & ((1 << LANE_BITS) - 1)).ok();
            if let Some((_, lane)) = rank.and_then(|rank| lanes.get_mut(rank)) {
                lane.cancel(EffectId { step, key }, bounds.cancel_fade_ms);
            }
        });
        Ok(())
    }
}

/// The settings `frame.effects.*` of a world.
struct Bounds {
    max_per_step: u32,
    capacity: Option<u32>,
    late_max_ms: u32,
    cancel_fade_ms: u32,
}

impl Bounds {
    fn of(world: &World) -> Self {
        let declared = FrameEffectsSettings::default();
        let count = |field| {
            read_copy(world, FrameEffectsSettings::DECL, |copy| {
                u32::try_from(copy.read(field).as_unsigned()?).ok()
            })
        };
        Self {
            max_per_step: count(FrameEffectsSettings::MAX_PER_STEP.field)
                .unwrap_or(declared.max_per_step),
            capacity: count(FrameEffectsSettings::LEDGER_CAPACITY.field)
                .or(declared.ledger_capacity),
            late_max_ms: count(FrameEffectsSettings::LATE_MAX_MS.field)
                .unwrap_or(declared.late_max_ms),
            cancel_fade_ms: count(FrameEffectsSettings::CANCEL_FADE_MS.field)
                .unwrap_or(declared.cancel_fade_ms),
        }
    }
}

/// Takes the book of `world` out, for `f` to read the world with it; nothing in a world whose modules
/// play no effect.
fn with_book(
    world: &mut World,
    f: impl FnOnce(&mut EffectBook, &World) -> Result<(), EcsError>,
) -> Result<(), EcsError> {
    let Ok(mut held) = world.resource_mut::<EffectBook>() else {
        return Ok(());
    };
    let mut book = core::mem::take(&mut *held);
    drop(held);
    let done = f(&mut book, world);
    if let Ok(mut held) = world.resource_mut::<EffectBook>() {
        *held = book;
    }
    done
}

/// The track of `world` keeps its last `window` steps from the step `tick` on.
pub(crate) fn open(world: &mut World, tick: TickIndex, window: u32) -> Result<(), EcsError> {
    with_book(world, |book, world| book.open(world, tick, window))
}

/// The track of `world` keeps its steps no more, from the step `tick` on: its modules read there what
/// was judged last, then their inboxes.
pub(crate) fn close(world: &mut World, tick: TickIndex) {
    if let Ok(mut book) = world.resource_mut::<EffectBook>()
        && let Some(kept) = book.kept.take()
    {
        book.closed_after = kept.judged;
        book.told_at = Some(tick);
    }
}

/// Node 1, before anything else: the effects of the step before are judged, whether it was played or
/// played again.
pub(crate) fn judge(world: &mut World, rate: Rate) -> Result<(), EcsError> {
    with_book(world, |book, world| book.judge(world, rate))
}

/// Node 1 opens the step `tick`, played again or not.
pub(crate) fn opened(world: &mut World, tick: TickIndex, again: bool) {
    if let Ok(mut book) = world.resource_mut::<EffectBook>() {
        if let Some(kept) = &mut book.kept {
            kept.pending = Some((tick, again));
            kept.newest = kept.newest.max(tick);
        }
        if !again && book.kept.is_some() {
            book.told_at = Some(tick);
        }
    }
}

/// The track went back to the end of the step `tick` for good: what it sent since is forgotten.
pub(crate) fn forget_after(world: &mut World, tick: TickIndex) {
    if let Ok(mut book) = world.resource_mut::<EffectBook>()
        && let Some(kept) = &mut book.kept
    {
        kept.ledger.forget_after(tick);
        kept.newest = tick;
    }
}
