//! The interpolation on the processor (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.9, §3.16): the
//! entities of the set `CpuInterpolated` only — the camera, the listener and the sources of
//! the sound, the anchors of the interface, what the cursor may point at, the stage of trial
//! —, in columns, with a table from the instance to its place.
//!
//! The steps of the slots an image took are queued, with only the records of that set; each
//! is applied when the instant shown reaches its start, never before: then every instant from
//! the start of the step last applied to the end of the newest queued has its two neighbouring
//! states. Per image: the records of the steps passed, then one write per entity followed, a
//! copy of its last state wherever no slide is due. Nothing is allocated past the highest
//! marks of the set and of the queue, and all of it is counted under its account.

use std::collections::VecDeque;

use t3dd_alloc::{FrameBuffer, MemoryAccount, RetainedVec};
use t3dd_base::{TickIndex, TrackId};
use t3dd_collections::{FastHash, FastMap};
use t3dd_math::{Quat, Vec3, WorldPosition};
use t3dd_settings::SettingSetValue;

use super::errors;
use super::mode::{DisplayInstant, InterpolationMode};
use crate::cadence::LEAST_STEP_NS;
use crate::clock::{SimClock, SimInstant};
use crate::publish::{TransformRecord, flags};
use crate::ring::FrameSlot;
use crate::settings::FrameInterpolationSettings;
use crate::track::FrameError;

/// An entity followed, placed at the instant asked.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct InterpolatedTransform {
    /// Its instance: the index of the entity.
    pub instance: u32,
    /// Its position.
    pub position: WorldPosition,
    /// Its rotation.
    pub rotation: Quat,
    /// Its scale.
    pub scale: Vec3,
}

/// A state of an entity: what a record gives.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Pose {
    position: WorldPosition,
    rotation: Quat,
    scale: Vec3,
}

impl Pose {
    /// The state a record carries.
    #[inline]
    fn of(record: &TransformRecord) -> Self {
        Self {
            position: record.position(),
            rotation: record.rotation(),
            scale: record.scale(),
        }
    }

    /// The state at `alpha` from `self` (at 0) to `end` (at 1): the position in `f64`, the
    /// rotation by the normalised straight interpolation along the shorter arc, the scale
    /// straight.
    #[inline]
    fn towards(&self, end: &Self, alpha: f64) -> Self {
        // The fraction of a step, at most a few steps ahead: an `f32` keeps it.
        let fraction = alpha as f32;
        Self {
            position: self.position.lerp(end.position, alpha),
            rotation: self.rotation.nlerp(end.rotation, fraction),
            scale: self.scale.lerp(end.scale, fraction),
        }
    }
}

/// A step queued: its clock, the records of the display sets it published, and whether it is
/// a complete publication, which replaces the state.
#[derive(Clone, Copy, Debug)]
struct Queued {
    clock: SimClock,
    records: usize,
    complete: bool,
    /// Steps before it were left out: its entities enter it without sliding.
    after_gap: bool,
}

/// The interpolation on the processor of the entities of one track that carry
/// `CpuInterpolated`: for each, its previous and last states and the step of its last; the
/// steps published and not yet reached by the instant shown.
pub struct CpuInterpolation {
    track: TrackId,
    ranks: FastMap<u32, u32>,
    instances: RetainedVec<u32>,
    alive: RetainedVec<bool>,
    previous: RetainedVec<Pose>,
    last: RetainedVec<Pose>,
    moved: RetainedVec<TickIndex>,
    free: Vec<u32>,
    queued: VecDeque<Queued>,
    records: VecDeque<TransformRecord>,
    /// The records queued that may leave their entity in the set once applied, by instance: a
    /// record of an entity not held when it was queued (it may enter), one that makes a held
    /// entity leave (it may enter again after), any record of an entity already counted here.
    /// Behind a complete step queued (which forgets every entity), no entity counts as held. A
    /// record that makes leave an entity neither held nor counted here is never copied. Empty
    /// while the set followed only moves: no search in it then. A record counted here is queued
    /// marked (`TransformRecord::marked`), so that its application takes back its count.
    pending: FastMap<u32, u32>,
    /// The complete steps queued and not yet applied.
    complete_queued: usize,
    /// The account of its memory, and the bytes of the table, the free places and the queue
    /// counted under it: the columns count their own.
    account: MemoryAccount,
    counted: usize,
    last_queued: Option<(u64, SimInstant)>,
    /// The steps queued since the last image was sampled.
    unsampled: u32,
    shown: Option<SimClock>,
    extrapolate_max_ticks: u32,
    snap_distance_m: f64,
    starved: u64,
}

impl core::fmt::Debug for CpuInterpolation {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("CpuInterpolation")
            .field("track", &self.track)
            .field("members", &self.ranks.len())
            .field("queued", &self.queued.len())
            .field("shown", &self.shown)
            .finish_non_exhaustive()
    }
}

impl CpuInterpolation {
    /// The interpolation of the entities of `track`, its memory counted under `account`,
    /// reserved for `members` entities and `steps` steps queued, the `max_pending_ticks` in force
    /// for the track (the slots say it again as it changes, `apply`); the steps extrapolated and
    /// the distance that cuts are the defaults of their settings until the settings say otherwise.
    pub fn new(track: TrackId, account: MemoryAccount, members: usize, steps: usize) -> Self {
        Self::with_records(
            track,
            account,
            (members, steps),
            members.saturating_mul(steps),
        )
    }

    /// `new` for `members` entities and `steps` steps queued, the records of the steps queued
    /// reserved for `records` only: a bound below `members × steps` keeps the reserve of a large
    /// set within what its owner chose; a deeper queue grows it when it comes.
    pub fn with_records(
        track: TrackId,
        account: MemoryAccount,
        (members, steps): (usize, usize),
        records: usize,
    ) -> Self {
        let mut interpolation = Self {
            track,
            ranks: FastMap::with_capacity_and_hasher(members, FastHash::default()),
            instances: FrameBuffer::new(account, members),
            alive: FrameBuffer::new(account, members),
            previous: FrameBuffer::new(account, members),
            last: FrameBuffer::new(account, members),
            moved: FrameBuffer::new(account, members),
            free: Vec::with_capacity(members),
            queued: VecDeque::with_capacity(steps),
            records: VecDeque::with_capacity(records),
            pending: FastMap::with_capacity_and_hasher(members, FastHash::default()),
            complete_queued: 0,
            account,
            counted: 0,
            last_queued: None,
            unsampled: 0,
            shown: None,
            extrapolate_max_ticks: FrameInterpolationSettings::EXTRAPOLATE_MAX_TICKS_DEFAULT,
            snap_distance_m: FrameInterpolationSettings::SNAP_DISTANCE_M_DEFAULT,
            starved: 0,
        };
        interpolation.counted = interpolation.held();
        account.block_taken(interpolation.counted);
        interpolation
    }

    /// The bytes of the table, the free places and the queue: what the columns do not count.
    /// The table by its entries, without the bytes of control of its hashing.
    fn held(&self) -> usize {
        let table = self.ranks.capacity() * size_of::<(u32, u32)>();
        let free = self.free.capacity() * size_of::<u32>();
        let steps = self.queued.capacity() * size_of::<Queued>();
        let records = self.records.capacity() * size_of::<TransformRecord>();
        let pending = self.pending.capacity() * size_of::<(u32, u32)>();
        table + free + steps + records + pending
    }

    /// Counts again what `held` gives, when it grew: a few capacities read, the block of the
    /// account resized only after a growth.
    #[inline]
    fn recount(&mut self) {
        let held = self.held();
        self.account.block_resized(self.counted, held);
        self.counted = held;
    }

    /// The steps at most an extrapolation goes past the last state published: those of
    /// `frame.interpolation.extrapolate_max_ticks`, or, under an `OutputCadence`, what it gives for
    /// each image (`drawn_ahead_ticks`).
    pub fn set_extrapolate_max_ticks(&mut self, ticks: u32) {
        self.extrapolate_max_ticks = ticks;
    }

    /// The distance past which a move is taken for a jump (`frame.interpolation.snap_distance_m`):
    /// 0 cuts only on a jump marked.
    pub fn set_snap_distance(&mut self, metres: f64) {
        self.snap_distance_m = metres;
    }

    /// Reads the distance that cuts from `copy`, the copy of `frame.interpolation.*` of the
    /// track it follows: a setting of the scope of a track, never read from the copies of a
    /// stage. A copy of another set gives nothing.
    pub fn read_track_copy(&mut self, copy: &dyn SettingSetValue) {
        if !core::ptr::eq(copy.decl(), FrameInterpolationSettings::DECL) {
            return;
        }
        let field = FrameInterpolationSettings::SNAP_DISTANCE_M.field;
        if let Some(metres) = copy.read(field).as_float() {
            self.snap_distance_m = metres;
        }
    }

    /// Takes on the state of `before`, an interpolation of the same track it replaces: the
    /// entities followed, their states, the steps queued and their records, what is shown, the
    /// settings it follows. The steps queued, their records and the entities counted on the
    /// way are exchanged, never copied: `before` leaves with the containers of this one. The
    /// records are copied only when this one reserves more of them, the bound raised. The table
    /// of the entities and the columns are copied, the columns in blocks. Reserved for
    /// `before.held_slots()` at least, it allocates nothing.
    pub fn carry_on_from(&mut self, before: &mut Self) {
        self.ranks.clear();
        self.ranks.extend(&before.ranks);
        self.instances.recycle();
        self.instances.extend_from_slice(&before.instances);
        self.alive.recycle();
        self.alive.extend_from_slice(&before.alive);
        self.previous.recycle();
        self.previous.extend_from_slice(&before.previous);
        self.last.recycle();
        self.last.extend_from_slice(&before.last);
        self.moved.recycle();
        self.moved.extend_from_slice(&before.moved);
        self.free.clear();
        self.free.extend_from_slice(&before.free);
        core::mem::swap(&mut self.queued, &mut before.queued);
        core::mem::swap(&mut self.pending, &mut before.pending);
        if self.records.capacity() > before.records.capacity() {
            self.records.clear();
            self.records.extend(&before.records);
        } else {
            core::mem::swap(&mut self.records, &mut before.records);
        }
        self.complete_queued = before.complete_queued;
        self.last_queued = before.last_queued;
        self.unsampled = before.unsampled;
        self.shown = before.shown;
        self.extrapolate_max_ticks = before.extrapolate_max_ticks;
        self.snap_distance_m = before.snap_distance_m;
        self.starved = before.starved;
        self.recount();
        before.recount();
    }

    /// The places of its columns in use, those of the entities followed and those left free: what
    /// an interpolation that carries on from it must hold to allocate nothing.
    pub fn held_slots(&self) -> usize {
        self.instances.len().max(self.ranks.len())
    }

    /// The entities followed.
    pub fn members(&self) -> usize {
        self.ranks.len()
    }

    /// The images that came before the publication they needed, counted.
    pub fn starved(&self) -> u64 {
        self.starved
    }

    /// The step last applied, if any.
    pub fn shown(&self) -> Option<SimClock> {
        self.shown
    }

    /// The instants whose two neighbouring states are kept: from the start of the step last
    /// applied (or of the oldest queued, before any) to the end of the newest queued (or of
    /// the step last applied). `None` before any step.
    pub fn kept(&self) -> Option<(SimInstant, SimInstant)> {
        let first = self
            .shown
            .or_else(|| self.queued.front().map(|queued| queued.clock))?;
        let last = self.queued.back().map_or(first, |queued| queued.clock);
        Some((first.start, last.end))
    }

    /// Queues the steps of `slot` the interpolation has not seen, with the records of its
    /// display sets that concern the set it follows: a slot of another track is not read. The
    /// steps are applied when the instant shown reaches them; a complete step replaces the
    /// whole state when it applies. The records kept are copied, the slot goes back to its
    /// ring; those of the set presented late alone are never copied, nor those that make leave
    /// an entity neither held nor counted as queued (`pending`): the disappearances of a world
    /// unloaded cost one search each in the entities held, so that the cost follows the set,
    /// never the world. A record of a held entity that stays in the set costs that one search
    /// and no more; the table of the records queued is searched only when it holds one.
    ///
    /// The queue stays bounded without a sample (a stage hidden, an owner that draws nothing): the
    /// steps queued since the last sample are at most `frame.pipeline.max_pending_ticks` as in
    /// force for the track, the most steps published an image finds not yet taken; past it, the
    /// oldest are applied. The slot says that value, its index reserved for it: a change in play,
    /// or the raise of a lockstep, comes with the first slot of the ring reserved again.
    pub fn apply(&mut self, slot: &FrameSlot) {
        if slot.track() != self.track {
            return;
        }
        let most = t3dd_base::saturated_u32(slot.capacity());
        for step in slot.steps() {
            if let Some((seen, start)) = self.last_queued {
                if step.place <= seen {
                    continue;
                }
                // The track went back: an image of the steps it plays from there never reaches the
                // start of those it left, which are applied now.
                if step.clock.start <= start {
                    self.advance(None);
                }
            }
            let before = self.records.len();
            if step.complete {
                self.complete_queued += 1;
            }
            for record in step.sets.iter().flat_map(|lane| lane.iter()) {
                if !concerns_cpu(record) {
                    continue;
                }
                let instance = record.instance;
                let leaving = leaves(record);
                // One search of `pending`, none while it is empty.
                let counted = if let Some(count) = self.pending.get_mut(&instance) {
                    *count += 1;
                    true
                } else {
                    // Behind a complete step, every entity is forgotten before this record
                    // applies: none is held then but by a record counted in `pending`.
                    let held = self.complete_queued == 0 && self.ranks.contains_key(&instance);
                    if leaving && !held {
                        continue;
                    }
                    if leaving || !held {
                        self.pending.insert(instance, 1);
                        true
                    } else {
                        false
                    }
                };
                // The mark rides in the word the format reserves: the copy is 64 bytes still.
                self.records
                    .push_back(if counted { record.marked() } else { *record });
            }
            self.queued.push_back(Queued {
                clock: step.clock,
                records: self.records.len() - before,
                complete: step.complete,
                after_gap: step.after_gap,
            });
            self.last_queued = Some((step.place, step.clock.start));
            self.unsampled += 1;
            while self.unsampled > most {
                self.apply_oldest();
                self.unsampled -= 1;
            }
        }
        self.recount();
    }

    /// The entities followed at the instant of an image, in `out`, emptied first: `mode`
    /// says how (`auto` is the case the cadence chose, and reads as `interpolate` here).
    /// `latest` and `follow_sim` show the last state published; `interpolate`, the states
    /// around the instant; `extrapolate` goes past the last state published along its last
    /// step, at most the steps given (`set_extrapolate_max_ticks`). An image whose instant passes
    /// every step published is counted (`starved`) and shows the last state, or extrapolates.
    pub fn sample(
        &mut self,
        at: DisplayInstant,
        mode: InterpolationMode,
        out: &mut FrameBuffer<InterpolatedTransform>,
    ) {
        out.recycle();
        match mode {
            InterpolationMode::Latest | InterpolationMode::FollowSim => {
                self.advance(None);
                self.write(None, 0, out);
            }
            InterpolationMode::Auto
            | InterpolationMode::Interpolate
            | InterpolationMode::Extrapolate => {
                self.advance(Some(at.tau));
                let past =
                    self.queued.is_empty() && self.shown.is_none_or(|shown| at.tau > shown.end);
                if past {
                    self.starved += 1;
                }
                let ahead = if mode == InterpolationMode::Extrapolate {
                    self.extrapolate_max_ticks
                } else {
                    0
                };
                self.write(Some(at.tau), ahead, out);
            }
        }
    }

    /// The entities followed at the exact instant `at`, in `out`, emptied first.
    ///
    /// # Errors
    ///
    /// `frame.instant_not_kept` when `at` falls outside the states kept (`kept`): before the
    /// step last applied, or past the newest published. Nothing is changed then.
    pub fn sample_at(
        &mut self,
        at: SimInstant,
        out: &mut FrameBuffer<InterpolatedTransform>,
    ) -> Result<(), FrameError> {
        self.check_kept(at, at)?;
        out.recycle();
        self.advance(Some(at));
        self.write(Some(at), 0, out);
        Ok(())
    }

    /// The entities followed at each instant of `at`, in increasing order, one after the
    /// other in `out`, emptied first: the instants of a shutter, of a depth of field by
    /// accumulation. In lockstep, the steps of an image are all kept, so every instant of the
    /// image has its two states.
    ///
    /// # Errors
    ///
    /// `frame.instant_not_kept` when the instants are not in increasing order, or one falls
    /// outside the states kept. Nothing is changed then.
    pub fn sample_many(
        &mut self,
        at: &[SimInstant],
        out: &mut FrameBuffer<InterpolatedTransform>,
    ) -> Result<(), FrameError> {
        let (Some(&first), Some(&last)) = (at.first(), at.last()) else {
            out.recycle();
            return Ok(());
        };
        for pair in at.windows(PAIR) {
            if let [before, after] = *pair
                && after < before
            {
                return Err(errors::instants_out_of_order(before, after));
            }
        }
        self.check_kept(first, last)?;
        out.recycle();
        for &instant in at {
            self.advance(Some(instant));
            self.write(Some(instant), 0, out);
        }
        Ok(())
    }

    /// Refuses `first ..= last` unless the states around both are kept.
    fn check_kept(&self, first: SimInstant, last: SimInstant) -> Result<(), FrameError> {
        let Some((from, to)) = self.kept() else {
            return Err(errors::nothing_kept(first));
        };
        if first < from {
            return Err(errors::instant_not_kept(first, from, to));
        }
        if last > to {
            return Err(errors::instant_not_kept(last, from, to));
        }
        Ok(())
    }

    /// Applies the steps queued whose start the instant `until` has reached; every step when
    /// `until` is `None`.
    fn advance(&mut self, until: Option<SimInstant>) {
        self.unsampled = 0;
        let mut applied = false;
        while let Some(step) = self.queued.front() {
            if until.is_some_and(|until| step.clock.start > until) {
                break;
            }
            self.apply_oldest();
            applied = true;
        }
        // Only a record taken grows the table or the free places: an image that applies no
        // step reads no capacity.
        if applied {
            self.recount();
        }
    }

    /// Applies the oldest step queued, if any: its records taken, the step shown.
    fn apply_oldest(&mut self) {
        let Some(step) = self.queued.pop_front() else {
            return;
        };
        if step.complete {
            self.complete_queued -= 1;
            self.forget_all();
        }
        for _ in 0..step.records {
            if let Some(record) = self.records.pop_front() {
                if record.is_marked() {
                    self.unqueue(record.instance);
                }
                self.take(&record, step.clock.tick, step.after_gap);
            }
        }
        self.shown = Some(step.clock);
    }

    /// Forgets every entity followed, the columns and the table kept with their capacity: a
    /// complete publication gives the whole state, each entity entering without sliding from
    /// an older state.
    fn forget_all(&mut self) {
        self.ranks.clear();
        self.instances.recycle();
        self.alive.recycle();
        self.previous.recycle();
        self.last.recycle();
        self.moved.recycle();
        self.free.clear();
    }

    /// A record of `instance` counted in `pending` is no longer queued.
    #[inline]
    fn unqueue(&mut self, instance: u32) {
        if let Some(count) = self.pending.get_mut(&instance) {
            *count -= 1;
            if *count == 0 {
                self.pending.remove(&instance);
            }
        }
    }

    /// One record of the step `tick`: the entity enters, moves, jumps or leaves; after steps left
    /// out (`after_gap`), what it was at the step before is not known, and it slides from nowhere.
    fn take(&mut self, record: &TransformRecord, tick: TickIndex, after_gap: bool) {
        if leaves(record) {
            if let Some(rank) = self.ranks.remove(&record.instance) {
                let at = rank as usize;
                if let Some(alive) = self.alive.get_mut(at) {
                    *alive = false;
                }
                self.free.push(rank);
            }
            return;
        }
        let pose = Pose::of(record);
        if let Some(&rank) = self.ranks.get(&record.instance) {
            let at = rank as usize;
            let (Some(previous), Some(last), Some(moved)) = (
                self.previous.get_mut(at),
                self.last.get_mut(at),
                self.moved.get_mut(at),
            ) else {
                return;
            };
            let snap = self.snap_distance_m;
            let snaps = snap > 0.0 && last.position.distance_squared(pose.position) > snap * snap;
            *previous = if record.has(flags::TELEPORT) || after_gap || snaps {
                pose
            } else {
                *last
            };
            *last = pose;
            *moved = tick;
            return;
        }
        // An entity that enters is not slid from anywhere.
        let rank = match self.free.pop() {
            Some(rank) => {
                let at = rank as usize;
                if let (Some(instance), Some(alive), Some(previous), Some(last), Some(moved)) = (
                    self.instances.get_mut(at),
                    self.alive.get_mut(at),
                    self.previous.get_mut(at),
                    self.last.get_mut(at),
                    self.moved.get_mut(at),
                ) {
                    *instance = record.instance;
                    *alive = true;
                    *previous = pose;
                    *last = pose;
                    *moved = tick;
                }
                rank
            }
            None => {
                let rank = t3dd_base::saturated_u32(self.instances.len());
                self.instances.push(record.instance);
                self.alive.push(true);
                self.previous.push(pose);
                self.last.push(pose);
                self.moved.push(tick);
                rank
            }
        };
        self.ranks.insert(record.instance, rank);
    }

    /// Appends each entity followed to `out`, at `tau` in the step last applied (going past
    /// its end by at most `ahead` steps), or at its last state for `None`. An entity whose last
    /// state is shown is copied as it is, never computed again.
    fn write(
        &self,
        tau: Option<SimInstant>,
        ahead: u32,
        out: &mut FrameBuffer<InterpolatedTransform>,
    ) {
        let slide = match (self.shown, tau) {
            (Some(shown), Some(tau)) => {
                fraction_of(shown, tau, ahead).map(|alpha| (shown.tick, alpha))
            }
            _ => None,
        };
        let columns = self
            .instances
            .iter()
            .zip(self.alive.iter())
            .zip(self.previous.iter().zip(self.last.iter()))
            .zip(self.moved.iter());
        for (((&instance, &alive), (previous, last)), &moved) in columns {
            if !alive {
                continue;
            }
            let pose = match slide {
                Some((step, alpha)) if step == moved => previous.towards(last, alpha),
                _ => *last,
            };
            out.push(InterpolatedTransform {
                instance,
                position: pose.position,
                rotation: pose.rotation,
                scale: pose.scale,
            });
        }
    }
}

/// Fixed (structure): two instants side by side, what the order of the instants is checked on.
const PAIR: usize = 2;

/// Where `tau` falls in `step`, from 0 at its start towards 1 at its end, and at most `ahead`
/// steps past it; none at or past its end when nothing goes past it: the last state itself.
#[inline]
fn fraction_of(step: SimClock, tau: SimInstant, ahead: u32) -> Option<f64> {
    let span = step.end.0.saturating_sub(step.start.0).max(LEAST_STEP_NS);
    let since = tau.0.saturating_sub(step.start.0);
    if ahead == 0 && since >= span {
        return None;
    }
    // The time since the start of the step and the step itself, a few steps at most in
    // nanoseconds: exact in an `f64`.
    let fraction = since as f64 / span as f64;
    Some(fraction.min(1.0 + f64::from(ahead)))
}

/// Fixed (format): the flags of a record that concern the set the processor interpolates: a
/// member, one that left it, or one gone.
const CPU_FLAGS: u32 = flags::CPU_MEMBER | flags::CPU_OUT | flags::VANISHED;

/// Whether `record` makes its entity leave the set the processor interpolates: out of the set
/// after its step (`CPU_OUT` with it), or gone.
#[inline]
fn leaves(record: &TransformRecord) -> bool {
    record.has(flags::VANISHED) || !record.has(flags::CPU_MEMBER)
}

/// Whether `record` concerns the set the processor interpolates: a record of the set presented
/// late alone does not.
#[inline]
fn concerns_cpu(record: &TransformRecord) -> bool {
    record.flags & CPU_FLAGS != 0
}

impl Drop for CpuInterpolation {
    fn drop(&mut self) {
        self.account.block_given_back(self.counted);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_base::TrackId;
    use t3dd_base::test_support::Outcome;

    /// The length of a step of the tests, in nanoseconds.
    const STEP_NS: u64 = 1_000;

    /// The entities a world unloads in the test of the disappearances.
    const UNLOADED: u32 = 100_000;

    /// The entities the consumer follows among them.
    const FOLLOWED: u32 = 4;

    /// The steps the set followed moves for in the test of the cost.
    const MOVES: u32 = 64;

    /// The `max_pending_ticks` of the track of the tests: more than a consumer reserves here.
    const PENDING: usize = 8;

    /// The instant of the first step, shown at its last state.
    const LATEST: DisplayInstant = DisplayInstant {
        tau: SimInstant(0),
        fraction: 0.0,
    };

    /// A slot of one step `tick` whose lane of the sets holds `records`.
    fn slot_of(tick: u64, records: impl Iterator<Item = TransformRecord>) -> Outcome<FrameSlot> {
        let account = t3dd_alloc::declare_account("test.frame.interp.slot")?;
        let mut lane = FrameBuffer::new(account, 0);
        for record in records {
            lane.push(record);
        }
        let mut slot = FrameSlot::new(TrackId::MAIN, PENDING);
        slot.restart(TickIndex(tick));
        slot.publication_mut().sets_mut().exchange(&mut lane);
        let clock = SimClock {
            tick: TickIndex(tick),
            start: SimInstant(tick * STEP_NS),
            end: SimInstant((tick + 1) * STEP_NS),
        };
        slot.close_tick(clock)
            .map_err(|_| "the index of the slot")?;
        Ok(slot)
    }

    /// A record of `instance` in the set at `x` on the first axis, entering it or not by
    /// `flags`.
    fn member_at(instance: u32, flags: u32, x: f64) -> TransformRecord {
        TransformRecord::new(
            instance,
            flags::CPU_MEMBER | flags,
            WorldPosition::from_array([x, 0.0, 0.0]),
            Quat::IDENTITY,
            Vec3::ONE,
        )
    }

    /// A record of `instance` in the set at the origin, entering it or not by `flags`.
    fn member(instance: u32, flags: u32) -> TransformRecord {
        member_at(instance, flags, 0.0)
    }

    /// A consumer of the track of the tests, and the buffer it writes.
    fn consumer(
        name: &'static str,
    ) -> Outcome<(CpuInterpolation, FrameBuffer<InterpolatedTransform>)> {
        let account = t3dd_alloc::declare_account(name)?;
        Ok((
            CpuInterpolation::new(TrackId::MAIN, account, 8, 4),
            FrameBuffer::new(account, 8),
        ))
    }

    /// Fixed (test): the distance that cuts the tests write, in metres: not its default.
    const SNAP_M: f64 = 10.0;

    /// `frame.interpolation.snap_distance_m`, of the scope of a track, written in the file of the
    /// project, is taken from the copy of the track the consumer follows: the cut reads it; a
    /// copy of another set changes nothing.
    #[test]
    fn the_distance_that_cuts_is_taken_from_the_copy_of_its_track() -> Outcome {
        use crate::step::FRAME_MODULE;
        use crate::step::tests::{commands, facts};
        use t3dd_settings::{
            PublishTarget, SettingValue, SettingsBatch, SettingsPublisher, VersionOut,
        };

        let mut registry = facts::registry_of(&[
            (FRAME_MODULE.0, FrameInterpolationSettings::DECL),
            (FRAME_MODULE.0, crate::settings::FrameCadenceSettings::DECL),
        ]);
        let mut copies = registry.track_born(TrackId::MAIN, None, None);
        let mut batch = SettingsBatch::new();
        batch.push(
            1,
            commands::project_write(
                registry.decl_index(),
                FrameInterpolationSettings::SNAP_DISTANCE_M_NAME,
                SettingValue::Float(SNAP_M),
                1,
            ),
        );
        let mut version = registry
            .apply_batch(&mut batch, &mut VersionOut::new())
            .ok_or("a version")?;
        let mut delta = version
            .take_delta(PublishTarget::Track(TrackId::MAIN))
            .ok_or("a buffer for the track")?;
        copies.apply_delta(&mut delta);
        let (mut consumer, _) = consumer("test.frame.interp.snap")?;
        assert_ne!(consumer.snap_distance_m, SNAP_M, "the default differs");
        let other = copies
            .get(crate::settings::FrameCadenceSettings::DECL)
            .ok_or("the copy of the cadence")?;
        consumer.read_track_copy(other);
        assert_eq!(
            consumer.snap_distance_m,
            FrameInterpolationSettings::SNAP_DISTANCE_M_DEFAULT
        );
        let copy = copies
            .get(FrameInterpolationSettings::DECL)
            .ok_or("the copy of the interpolation")?;
        consumer.read_track_copy(copy);
        assert_eq!(consumer.snap_distance_m, SNAP_M);
        Ok(())
    }

    #[test]
    fn a_world_unloaded_copies_only_the_disappearances_of_the_followed() -> Outcome {
        let (mut consumer, mut out) = consumer("test.frame.interp.unloaded")?;
        consumer.apply(&slot_of(0, (0..FOLLOWED).map(|at| member(at, 0)))?);
        consumer.sample(LATEST, InterpolationMode::Latest, &mut out);
        assert_eq!(consumer.members(), usize::try_from(FOLLOWED)?);
        // A world unloaded: every entity said gone, four of them followed.
        let gone = (0..UNLOADED).map(|instance| TransformRecord::notice(instance, flags::VANISHED));
        let unloaded = slot_of(1, gone)?;
        let alloc = t3dd_base::test_support::allocations_of!(|| consumer.apply(&unloaded));
        assert_eq!(alloc, 0);
        assert_eq!(
            consumer.records.len(),
            usize::try_from(FOLLOWED)?,
            "one search each, no copy"
        );
        consumer.sample(LATEST, InterpolationMode::Latest, &mut out);
        assert_eq!(consumer.members(), 0);
        assert!(out.is_empty());
        Ok(())
    }

    /// Fixed (test): the steps and the entities the carried interpolation queues: more than
    /// the reserve of `consumer` (8 entities, 4 steps), so that it grew past it.
    const CARRIED_STEPS: u64 = 6;
    const CARRIED_MEMBERS: u32 = 12;

    /// An interpolation of `consumer` that queued `CARRIED_STEPS` steps of `CARRIED_MEMBERS`
    /// entities, none shown yet: grown past its reserve.
    fn grown(
        name: &'static str,
    ) -> Outcome<(CpuInterpolation, FrameBuffer<InterpolatedTransform>)> {
        let (mut interpolation, out) = consumer(name)?;
        for tick in 0..CARRIED_STEPS {
            let moved = (0..CARRIED_MEMBERS).map(|instance| {
                let flags = if tick == 0 { flags::CPU_IN } else { 0 };
                member_at(instance, flags, f64::from(instance) + tick as f64)
            });
            interpolation.apply(&slot_of(tick, moved)?);
        }
        Ok((interpolation, out))
    }

    /// A larger interpolation, reserved for what an interpolation grown past its reserve holds,
    /// carries on from it without an allocation and shows the same images as it would.
    #[test]
    fn a_larger_interpolation_carries_on_the_same_images() -> Outcome {
        let (mut reference, mut out_reference) = grown("test.frame.interp.reference")?;
        let (mut before, _) = grown("test.frame.interp.carried")?;
        assert!(before.records.len() > 8 * 4 && before.queued.len() > 4);
        let account = t3dd_alloc::declare_account("test.frame.interp.carried")?;
        let mut larger = CpuInterpolation::new(TrackId::MAIN, account, before.held_slots(), 4);
        let mut out_larger = FrameBuffer::new(account, before.held_slots());
        let mut carried = 0;
        let counted = t3dd_base::test_support::allocations_of!(|| {
            larger.carry_on_from(&mut before);
            carried = larger.members();
        });
        assert_eq!(counted, 0, "the carry allocates nothing");
        assert_eq!(carried, reference.members());
        for step in 0..CARRIED_STEPS {
            let at = DisplayInstant {
                tau: SimInstant(step * STEP_NS + STEP_NS / 2),
                fraction: 0.5,
            };
            reference.sample(at, InterpolationMode::Interpolate, &mut out_reference);
            larger.sample(at, InterpolationMode::Interpolate, &mut out_larger);
            assert_eq!(&*out_larger, &*out_reference, "step {step}");
        }
        Ok(())
    }

    #[test]
    fn a_disappearance_of_an_entity_queued_to_enter_is_kept() -> Outcome {
        let (mut consumer, mut out) = consumer("test.frame.interp.queued")?;
        // It enters at a step not yet shown, and goes at the next: both queued, never held.
        consumer.apply(&slot_of(0, core::iter::once(member(7, flags::CPU_IN)))?);
        let gone = TransformRecord::notice(7, flags::VANISHED);
        consumer.apply(&slot_of(1, core::iter::once(gone))?);
        assert_eq!(consumer.records.len(), 2);
        consumer.sample(LATEST, InterpolationMode::Latest, &mut out);
        assert_eq!(consumer.members(), 0);
        assert!(consumer.pending.is_empty());
        Ok(())
    }

    #[test]
    fn a_held_entity_that_leaves_enters_again_and_leaves_is_gone() -> Outcome {
        let (mut consumer, mut out) = consumer("test.frame.interp.again")?;
        consumer.apply(&slot_of(0, core::iter::once(member(7, 0)))?);
        consumer.sample(LATEST, InterpolationMode::Latest, &mut out);
        assert_eq!(consumer.members(), 1);
        // It leaves at step 1, enters again at step 2, both queued while it is held.
        let out_of_set = TransformRecord::notice(7, flags::CPU_OUT);
        consumer.apply(&slot_of(1, core::iter::once(out_of_set))?);
        consumer.apply(&slot_of(2, core::iter::once(member(7, flags::CPU_IN)))?);
        // Step 1 alone shown: not held any more, its entry still queued.
        let first = DisplayInstant {
            tau: SimInstant(STEP_NS + STEP_NS / 2),
            fraction: 0.5,
        };
        consumer.sample(first, InterpolationMode::Interpolate, &mut out);
        assert_eq!(consumer.members(), 0);
        // It goes at step 3: kept, for the entry queued before it.
        let gone = TransformRecord::notice(7, flags::VANISHED);
        consumer.apply(&slot_of(3, core::iter::once(gone))?);
        consumer.sample(LATEST, InterpolationMode::Latest, &mut out);
        assert_eq!(consumer.members(), 0);
        assert!(out.is_empty());
        assert!(consumer.pending.is_empty());
        Ok(())
    }

    #[test]
    fn a_moving_set_searches_no_queue_and_allocates_nothing() -> Outcome {
        let (mut consumer, mut out) = consumer("test.frame.interp.moving")?;
        let mut slots = Vec::new();
        for tick in 0..MOVES {
            let moved = (0..FOLLOWED).map(|at| member_at(at, 0, f64::from(at + tick)));
            slots.push(slot_of(u64::from(tick), moved)?);
        }
        let mut slots = slots.iter();
        for slot in slots.by_ref().take(2) {
            consumer.apply(slot);
            consumer.sample(LATEST, InterpolationMode::Latest, &mut out);
        }
        assert_eq!(consumer.members(), usize::try_from(FOLLOWED)?);
        // The set held moves at each step: the table of the records queued stays empty, never
        // searched, and nothing is allocated.
        let alloc = t3dd_base::test_support::allocations_of!(|| {
            for slot in slots {
                consumer.apply(slot);
                assert!(consumer.pending.is_empty());
                consumer.sample(LATEST, InterpolationMode::Latest, &mut out);
            }
        });
        assert_eq!(alloc, 0);
        assert_eq!(out.len(), usize::try_from(FOLLOWED)?);
        Ok(())
    }
}
