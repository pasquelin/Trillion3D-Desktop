//! The model of the scene the processor keeps: the slot, the source and the record of each
//! instance, changed by the values of the steps in their order, and what the card must be told
//! of it (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md`
//! §3.5, R2.1 to R2.6).
//!
//! **In an image** (`begin_step`, `take_head`, `take_rows`, `note_placements`, `end_step`): the
//! cost follows what changed, never the scene; nothing is allocated. **At the point of service**
//! (`serve`): the scene grows by blocks, the waiting instances get their slots.

use t3dd_alloc::{MemoryAccount, RetainedVec};
use t3dd_frame::publish::TransformRecord;

use crate::scene::delta::{DeltaKind, MeshKey, NONE, SourceKind};
use crate::scene::entering::{Entering, Newcomer};
use crate::scene::meshes::MeshTable;
use crate::scene::named::NamedMeshes;
use crate::scene::slots::SlotAllocator;
use crate::scene::table::{EntityTable, Place};
use crate::scene::{at, headroom};
use crate::shaders::generated::{DrawDelta, InstanceRecord, PlacementMove};

/// Fixed (structure): the queues that share what an image admits, the instances with a slot and those
/// that wait for one.
const QUEUES: u32 = 2;

/// The states of a slot, bits of `Owner::state`.
mod state {
    /// An instance holds the slot.
    pub(super) const LIVE: u32 = 1 << 0;
    /// Its record is listed to be sent.
    pub(super) const LISTED: u32 = 1 << 1;
    /// The card was never told of the instance.
    pub(super) const FRESH: u32 = 1 << 2;
    /// The complete publication under way named it.
    pub(super) const SEEN: u32 = 1 << 3;
    /// Its removal was read in the head of the step under way.
    pub(super) const LEAVING: u32 = 1 << 4;
    /// Its mesh found no place in the table of the meshes.
    pub(super) const NO_MESH: u32 = 1 << 5;
    /// The image under way takes its first placement and its record to the card: until then a new
    /// instance is held back, its slot empty there.
    pub(super) const ADMITTED: u32 = 1 << 6;
    /// The image under way carries its record as it is now.
    pub(super) const WRITTEN: u32 = 1 << 7;
    /// It is among those to be admitted.
    pub(super) const ENTERS: u32 = 1 << 8;
    /// Fixed (format): where the kind of its source starts.
    pub(super) const KIND_SHIFT: u32 = 24;
}

/// Who holds a slot.
#[derive(Clone, Copy, Debug)]
struct Owner {
    index: u32,
    generation: u32,
    state: u32,
    /// The place whose placement the slot takes when it reaches the card: a word of the table,
    /// `NONE` for no placement yet.
    placed_from: u32,
}

impl Owner {
    const NOBODY: Self = Self {
        index: NONE,
        generation: 0,
        state: 0,
        placed_from: NONE,
    };

    const fn is(&self, bits: u32) -> bool {
        self.state & bits != 0
    }
}

/// The slots of one block of the scene, in arrays on the processor.
struct SlotBlock {
    /// What the card reads of each instance.
    records: RetainedVec<InstanceRecord>,
    /// The source of the mesh of each instance, as last received (R2.2).
    sources: RetainedVec<[u32; t3dd_math::VEC4_AXES]>,
    owners: RetainedVec<Owner>,
}

/// An instance without a slot: its whole state, until the scene grows.
#[derive(Clone, Copy)]
struct Waiting {
    delta: DrawDelta,
    used: bool,
    seen: bool,
    leaving: bool,
    /// The card was never told of it.
    fresh: bool,
    /// The image under way tells it.
    admitted: bool,
    /// The place whose placement it takes when it reaches the card, `NONE` for none.
    from: u32,
    /// What it waits for, as [`Newcomer`] says it.
    mark: u32,
    image: u64,
}

impl Waiting {
    /// Whether an image is still to tell the card of it.
    fn is_held_back(&self) -> bool {
        self.used && self.fresh && !self.admitted
    }
}

/// What the scene is made with: its settings and its memory accounts.
#[derive(Clone, Copy, Debug)]
pub struct SceneSetup {
    /// `render.scene.block_slots`.
    pub block_slots: u32,
    /// `render.scene.headroom_permille`.
    pub headroom_permille: u32,
    /// `render.scene.waiting_capacity`.
    pub waiting_capacity: u32,
    /// The account of the records and of the owners, `render.scene.records`.
    pub records: MemoryAccount,
    /// The account of the sources, `render.scene.mesh_sources`.
    pub sources: MemoryAccount,
}

/// What the scene knows before an image is planned (§3.17).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SceneFacts {
    /// Raised by an instance added, changed or removed, and by a complete publication; by nothing
    /// else (R2.5).
    pub scene_version: u64,
    /// The last step taken in which an instance moved (R2.4).
    pub last_render_move_step: Option<u64>,
    /// The last step applied.
    pub last_step: Option<u64>,
}

/// What the scene counts, since it was made.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SceneCounts {
    /// Instances added then removed before the card was told: they never entered.
    pub never_entered: u64,
    /// Instances that found neither a slot nor a waiting place, or whose index passes the table:
    /// a complete publication brings them back once the scene has grown.
    pub lost: u64,
    /// Searches avoided: a value whose source is the one kept.
    pub sources_kept: u64,
    /// Growths the budget refused.
    pub growths_refused: u64,
    /// The changes applied: instances added, changed or removed.
    pub changes: u64,
}

/// What a point of service did.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Served {
    /// The slots there are now, when the scene grew.
    pub grown: Option<u32>,
    /// The waiting instances that got a slot.
    pub placed: u32,
    /// Whether instances were lost and the scene now has room: the consumer asks a complete
    /// publication.
    pub republish: bool,
    /// Whether the budget refuses the growth the scene needs, for the first time since it last
    /// grew: said once.
    pub over_budget: bool,
}

/// An instance that holds a slot.
#[derive(Clone, Copy, Debug)]
pub struct HeldInstance {
    /// The index of its entity.
    pub index: u32,
    /// The generation of its entity.
    pub generation: u32,
    /// What the card reads of it.
    pub record: InstanceRecord,
}

/// How much the arrays of the scene hold, on the processor as on the card.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SceneRoom {
    /// The slots, whole blocks.
    pub slots: u32,
    /// The entities the table has a word for.
    pub entities: u32,
    /// The meshes.
    pub meshes: u32,
}

impl SceneRoom {
    /// Whether everything `other` asks fits.
    pub fn holds(&self, other: &Self) -> bool {
        self.slots >= other.slots && self.entities >= other.entities && self.meshes >= other.meshes
    }
}

/// What the card says of a growth the scene asks.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Growth {
    /// The card holds that room already: the scene takes it now.
    Granted,
    /// The arrays are on their way to the card: asked again at a later point of service. The scene
    /// takes the room the card holds until then, which an earlier growth may have made larger.
    Later(SceneRoom),
    /// The memory budget refuses it: the scene takes the room the card holds.
    Refused(SceneRoom),
}

/// The bytes the scene holds, by array.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct SceneMemory {
    /// On the card: the records.
    pub card_records: u64,
    /// On the card: the placements, their two arrays.
    pub card_placements: u64,
    /// On the card: the rank of each slot in the culling.
    pub card_ranks: u64,
    /// On the card: the places of the entities.
    pub card_entities: u64,
    /// On the processor: the records and who holds each slot.
    pub records: u64,
    /// On the processor: the sources of the meshes.
    pub sources: u64,
    /// On the processor: the table of the entities and the lists of the slots.
    pub tables: u64,
}

/// Fixed (format): the bytes of the position of an instance on the card, two parts of three `f32`.
pub const POSITION_BYTES: u64 = 24;
/// Fixed (format): the bytes of the rotation and scale of an instance on the card.
pub const ROTATION_SCALE_BYTES: u64 = 28;
/// Fixed (format): the bytes of a word of the scene: a rank, a place.
pub const WORD_BYTES: u64 = 4;

/// The scene of one device.
pub struct SceneModel {
    setup: SceneSetup,
    slots: SlotAllocator,
    entities: EntityTable,
    blocks: Vec<SlotBlock>,
    /// The slots whose record is to be sent, each once.
    listed: Vec<u32>,
    /// The instances new to the card that have a slot, each once: an image admits as many as it has
    /// room for.
    entering: Entering,
    waiting: Vec<Waiting>,
    cases: SlotAllocator,
    /// The slots, and the waiting places, whose removal the step under way read.
    leaving: Vec<u32>,
    meshes: MeshTable,
    facts: SceneFacts,
    counts: SceneCounts,
    image: u64,
    step: Option<StepUnderWay>,
    /// The instances lost, to bring back once the scene has the slots they ask.
    slots_lost: u32,
    /// The highest index an instance had, and one: there are never more instances.
    indices: u32,
    /// Raised by every change the card is to be told of.
    revision: u64,
    /// Whether the budget refuses the slots the scene needs.
    growth_refused: bool,
    /// The entities the table should hold.
    entities_wanted: u32,
    meshes_refused: bool,
}

/// The step being applied.
#[derive(Clone, Copy)]
struct StepUnderWay {
    number: u64,
    complete: bool,
    changed: bool,
    moved: bool,
}

impl core::fmt::Debug for SceneModel {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SceneModel")
            .field("slots", &self.slots.held())
            .field("facts", &self.facts)
            .finish_non_exhaustive()
    }
}

impl SceneModel {
    /// An empty scene under `setup`, without room: the first point of service gives it.
    pub fn new(setup: SceneSetup) -> Self {
        Self {
            setup,
            slots: SlotAllocator::default(),
            entities: EntityTable::default(),
            blocks: Vec::new(),
            listed: Vec::new(),
            entering: Entering::default(),
            waiting: Vec::new(),
            cases: SlotAllocator::default(),
            leaving: Vec::new(),
            meshes: MeshTable::default(),
            facts: SceneFacts::default(),
            counts: SceneCounts::default(),
            image: 0,
            step: None,
            slots_lost: 0,
            indices: 0,
            revision: 0,
            growth_refused: false,
            entities_wanted: 0,
            meshes_refused: false,
        }
    }

    /// Takes a new value of `render.scene.headroom_permille`.
    pub fn set_headroom(&mut self, permille: u32) {
        self.setup.headroom_permille = permille;
    }

    /// What it knows before an image is planned.
    pub fn facts(&self) -> SceneFacts {
        self.facts
    }

    /// Raised by every change of a record or of a place, at a point of service too: what
    /// the card was told at one value of it is all there is to tell while it stays.
    pub fn revision(&self) -> u64 {
        self.revision.wrapping_add(self.meshes.records_revision())
    }

    /// What it counted.
    pub fn counts(&self) -> SceneCounts {
        self.counts
    }

    /// The last image opened.
    pub fn image(&self) -> u64 {
        self.image
    }

    /// Its meshes.
    pub fn meshes(&self) -> &MeshTable {
        &self.meshes
    }

    /// Its meshes, for the point of service.
    pub fn meshes_mut(&mut self) -> &mut MeshTable {
        &mut self.meshes
    }

    /// The instances that hold a slot.
    pub fn instances(&self) -> u32 {
        self.slots.held()
    }

    /// The slots there are.
    pub fn capacity(&self) -> u32 {
        self.slots.capacity()
    }

    /// The slots a pass over the scene walks.
    pub fn reached(&self) -> u32 {
        self.slots.reached()
    }

    /// The instances that wait for a slot.
    pub fn waiting(&self) -> u32 {
        self.cases.held()
    }

    /// The place of the entity `index`.
    pub fn place(&self, index: u32) -> Place {
        self.entities.place(index)
    }

    /// The record of `slot`, as the card will read it.
    pub fn record(&self, slot: u32) -> Option<&InstanceRecord> {
        let (block, row) = self.split(slot);
        self.blocks.get(block)?.records.get(row)
    }

    /// The instance that holds `slot`: its entity and its record; `None` for a slot nobody holds.
    pub fn instance(&self, slot: u32) -> Option<HeldInstance> {
        let owner = self.owner(slot);
        if !owner.is(state::LIVE) {
            return None;
        }
        Some(HeldInstance {
            index: owner.index,
            generation: owner.generation,
            record: *self.record(slot)?,
        })
    }

    /// The generation of the entity that waits in the place `case` for a slot.
    pub fn waiting_generation(&self, case: u32) -> Option<u32> {
        let held = self.case(case).filter(|held| held.used)?;
        Some(held.delta.entity_generation)
    }

    /// The slots of a block.
    pub fn block_slots(&self) -> u32 {
        self.setup.block_slots.max(1)
    }

    /// The slots past what the scene needs with its margin, whole blocks: what a scene made anew
    /// would not ask.
    pub fn spare_slots(&self) -> u32 {
        let block = u64::from(self.block_slots());
        let least = self.slots_wanted().div_ceil(block) * block;
        self.slots
            .capacity()
            .saturating_sub(t3dd_base::saturated_u32_of(least))
    }

    /// Takes the names registered as they are now, `gone` told the mesh of each it forgets. Whether
    /// every name has its place: the table grows for the others. Off the image.
    pub fn follow_names(&mut self, names: &NamedMeshes, gone: impl FnMut(u32)) -> bool {
        let all = self.meshes.follow_names(names, gone);
        self.meshes_refused |= !all;
        all
    }

    /// The instances whose mesh is not on the card yet: they draw nothing.
    pub fn mesh_pending(&self) -> u32 {
        let pending: u64 = self
            .meshes
            .iter()
            .filter(|(_, entry)| entry.record.meshlet_count == 0)
            .map(|(_, entry)| u64::from(entry.instances()))
            .sum();
        t3dd_base::saturated_u32_of(pending)
    }

    /// The bytes it holds, by array.
    pub fn memory(&self) -> SceneMemory {
        let slots = u64::from(self.slots.capacity());
        let of = |bytes: usize| t3dd_base::saturated_u64(bytes);
        let owners: usize = self
            .blocks
            .iter()
            .map(|block| {
                block.records.capacity() * size_of::<InstanceRecord>()
                    + block.owners.capacity() * size_of::<Owner>()
            })
            .sum();
        let sources: usize = self
            .blocks
            .iter()
            .map(|block| block.sources.capacity() * size_of::<[u32; t3dd_math::VEC4_AXES]>())
            .sum();
        SceneMemory {
            card_records: slots * of(size_of::<InstanceRecord>()),
            card_placements: slots * (POSITION_BYTES + ROTATION_SCALE_BYTES),
            card_ranks: slots * WORD_BYTES,
            card_entities: u64::from(self.entities.capacity()) * WORD_BYTES,
            records: of(owners),
            sources: of(sources),
            tables: of(self.entities.bytes() + self.slots.bytes() + self.entering.bytes()),
        }
    }

    /// Opens the image `image`: what is given back from now on rests until the card is done with
    /// it.
    pub fn begin_image(&mut self, image: u64) {
        self.image = image;
    }

    /// Opens the step `number`, which publishes the whole world when `complete`. Whether it is to
    /// be applied: a step already applied never is again, but a complete publication always is.
    pub fn begin_step(&mut self, number: u64, complete: bool) -> bool {
        if !complete && self.facts.last_step.is_some_and(|last| number <= last) {
            return false;
        }
        self.step = Some(StepUnderWay {
            number,
            complete: false,
            changed: false,
            moved: false,
        });
        true
    }

    /// Takes a head lane of the channel of the changes: the head of the step, then the removals.
    pub fn take_head(&mut self, lane: &[DrawDelta]) {
        for delta in lane {
            match delta.kind() {
                Some(DeltaKind::Header) if delta.is_complete() => self.open_complete(),
                Some(DeltaKind::Remove) => {
                    self.counts.changes = self.counts.changes.saturating_add(1);
                    self.mark_leaving(delta);
                }
                _ => {}
            }
        }
    }

    /// Takes a lane of rows: instances added, or changed.
    pub fn take_rows(&mut self, lane: &[DrawDelta]) {
        for delta in lane {
            if matches!(delta.kind(), Some(DeltaKind::Add | DeltaKind::Changed)) {
                self.counts.changes = self.counts.changes.saturating_add(1);
                self.take_row(delta);
            }
        }
    }

    /// Reads a lane of placements up to the first of an entity that has a place: an instance
    /// moved. A light or a camera that moves raises nothing (R2.4).
    pub fn note_placements(&mut self, lane: &[TransformRecord]) {
        let Some(step) = self.step.as_mut() else {
            return;
        };
        if step.moved {
            return;
        }
        let entities = &self.entities;
        step.moved = lane
            .iter()
            .any(|record| entities.place(record.instance) != Place::None);
    }

    /// Closes the step: the instances it removed leave, those a complete publication did not name
    /// too, and the facts are raised.
    pub fn end_step(&mut self) {
        let Some(step) = self.step else { return };
        while let Some(word) = self.leaving.pop() {
            match Place::of_word(word) {
                Place::Slot(slot) if self.owner(slot).is(state::LEAVING) => self.vacate(slot),
                Place::Waiting(case) if self.case(case).is_some_and(|held| held.leaving) => {
                    self.vacate_case(case);
                }
                _ => {}
            }
        }
        if step.complete {
            self.drop_absent();
        }
        self.step = None;
        if step.changed {
            self.facts.scene_version = self.facts.scene_version.wrapping_add(1);
        }
        if step.moved {
            self.facts.last_render_move_step = Some(step.number);
        }
        self.facts.last_step = Some(step.number);
    }

    /// The records to send, each with its slot: the last state of each, whatever the steps.
    pub fn records_to_send(&self) -> impl ExactSizeIterator<Item = (u32, InstanceRecord)> + '_ {
        self.listed
            .iter()
            .map(|slot| (*slot, self.card_record(*slot)))
    }

    /// The record the card is to have of `slot`: none for an instance held back, whose first
    /// placement is not there.
    pub fn card_record(&self, slot: u32) -> InstanceRecord {
        let owner = self.owner(slot);
        if owner.is(state::FRESH) && !owner.is(state::ADMITTED) {
            return InstanceRecord::EMPTY;
        }
        self.record(slot).copied().unwrap_or(InstanceRecord::EMPTY)
    }

    /// The card has the records of placement before the rank `landed`; the next one a lot takes is
    /// `next`.
    pub fn follow_records(&mut self, landed: u32, next: u32) {
        self.entering.follow(landed, next);
    }

    /// Admits instances new to the card, in their order, `most` at most. `covers` says whether the
    /// image applies every record of the step whose first one has that rank, and those before. One
    /// that came after records the card does not have is admitted only then, with every other one of its
    /// step: the image leaves nothing to apply that speaks of whoever had its index before. In the head
    /// of an image: allocates nothing.
    pub fn admit(&mut self, most: u32, covers: &dyn Fn(u32) -> bool) {
        let whole = self.held_back() <= most;
        // The same for each, so that neither those with a slot nor those without wait for ever.
        let mut cases_left = if whole || self.entering.is_empty() {
            most
        } else {
            most.div_ceil(QUEUES)
        };
        let mut left = most;
        // The records before those of the first waiting place still held back.
        let mut before_cases = u32::MAX;
        let cases = self.cases_read();
        for held in self.waiting.iter_mut().take(cases) {
            if !held.is_held_back() {
                continue;
            }
            let ahead = self.entering.ahead(held.mark);
            if cases_left > 0 && (ahead == 0 || (whole && covers(held.mark))) {
                held.admitted = true;
                cases_left -= 1;
                left -= 1;
            } else {
                before_cases = before_cases.min(ahead);
            }
        }
        let mut step = None;
        while let Some(first) = self.entering.first().copied() {
            let enters = self.owner(first.slot).is(state::FRESH);
            if enters {
                let ahead = self.entering.ahead(first.mark);
                if left == 0 {
                    break;
                }
                if ahead > 0 && step != Some(first.mark) {
                    let whole_step = self.entering.through(first.mark) <= at(left);
                    if ahead >= before_cases || !whole_step || !covers(first.mark) {
                        break;
                    }
                    step = Some(first.mark);
                }
            }
            let _ = self.entering.pop();
            if let Some(owner) = self.owner_mut(first.slot) {
                owner.state &= !state::ENTERS;
                if enters {
                    owner.state |= state::ADMITTED;
                }
            }
            if enters {
                self.entering.note_admitted(first);
                self.list(first.slot);
                left -= 1;
            }
        }
    }

    /// The instances admitted that the card is not known to have are held back again: the image to
    /// come admits its own, those in their order first.
    pub fn hold_back(&mut self) {
        let mut some = false;
        while let Some(newcomer) = self.entering.take_back() {
            let Some(owner) = self.owner_mut(newcomer.slot) else {
                continue;
            };
            if owner.is(state::ADMITTED) {
                owner.state &= !(state::ADMITTED | state::WRITTEN);
                owner.state |= state::ENTERS;
                self.entering.put_back(newcomer);
                some = true;
            }
        }
        if some {
            self.entering.sort();
        }
        let cases = self.cases_read();
        for held in self.waiting.iter_mut().take(cases) {
            held.admitted = false;
        }
    }

    /// The waiting places an image is still to tell the card of.
    fn cases_held_back(&self) -> impl Iterator<Item = &Waiting> {
        let cases = self.waiting.iter().take(self.cases_read());
        cases.filter(|held| held.is_held_back())
    }

    /// The instances an image is still to admit.
    pub fn held_back(&self) -> u32 {
        t3dd_base::saturated_u32(self.entering.len() + self.cases_held_back().count())
    }

    /// The records an image may apply: those before the first one of an instance held back, which
    /// would reach a place without its first placement. An instance that comes later holds none of
    /// them: every record is applied after a number of images known when it came.
    pub fn records_open(&self) -> u32 {
        let first = self.entering.first().map(|held| held.mark);
        let marks = first
            .into_iter()
            .chain(self.cases_held_back().map(|held| held.mark));
        marks
            .map(|mark| self.entering.ahead(mark))
            .min()
            .unwrap_or(u32::MAX)
    }

    /// The first image that brought an instance held back: what rests since may be read by the image
    /// that admits it. `None` when none is held back.
    pub fn held_back_since(&self) -> Option<u64> {
        let first = self.entering.first().map(|held| held.image);
        let images = first
            .into_iter()
            .chain(self.cases_held_back().map(|held| held.image));
        images.min()
    }

    /// The image under way carries the changes as they are now ([`Self::has_changes`]).
    pub fn note_written(&mut self) {
        for rank in 0..self.listed.len() {
            let slot = self.listed.get(rank).copied().unwrap_or(NONE);
            if let Some(owner) = self.owner_mut(slot) {
                owner.state |= state::WRITTEN;
            }
        }
        self.entities.note_written();
        self.meshes.note_written();
    }

    /// The words of the table of the entities to send, each with its index.
    pub fn entities_to_send(&self) -> impl ExactSizeIterator<Item = (u32, u32)> + '_ {
        self.entities.changed()
    }

    /// The placements the instances new to the card take before the steps are applied.
    pub fn moves_to_send(&self) -> impl Iterator<Item = PlacementMove> + '_ {
        let slots = self.listed.iter().filter_map(|slot| {
            let owner = self.owner(*slot);
            owner.is(state::ADMITTED).then_some(PlacementMove {
                from: owner.placed_from,
                to: Place::Slot(*slot).word(),
            })
        });
        let cases = (0_u32..)
            .zip(self.waiting.iter().take(self.cases_read()))
            .filter(|(_, held)| held.used && held.admitted)
            .map(|(case, held)| PlacementMove {
                from: held.from,
                to: Place::Waiting(case).word(),
            });
        slots.chain(cases)
    }

    /// The waiting places an image reads: none while nobody waits.
    fn cases_read(&self) -> usize {
        if self.cases.held() == 0 {
            0
        } else {
            at(self.cases.reached())
        }
    }

    /// The word of the table of the entities for the entity `index`.
    pub fn entity_word(&self, index: u32) -> u32 {
        self.entities.place(index).word()
    }

    /// Whether the card must be told anything besides the placements.
    pub fn has_changes(&self) -> bool {
        !self.listed.is_empty()
            || !self.entering.is_empty()
            || self.entities.changed().len() != 0
            || self.meshes.changed().next().is_some()
    }

    /// The image that carried the changes was given to the card: they are not sent again, but those
    /// made since it was written ([`Self::note_written`]) stay. An image lost never calls it, so the
    /// next one carries them.
    pub fn sent(&mut self) {
        let mut kept = 0;
        for rank in 0..self.listed.len() {
            let slot = self.listed.get(rank).copied().unwrap_or(NONE);
            let Some(owner) = self.owner_mut(slot) else {
                continue;
            };
            if owner.is(state::ADMITTED) {
                // Its first placement is there: told again, it would take the place of a later one.
                owner.state &= !(state::FRESH | state::ADMITTED);
                owner.placed_from = NONE;
            }
            if owner.is(state::WRITTEN) {
                owner.state &= !(state::LISTED | state::WRITTEN);
            } else if let Some(place) = self.listed.get_mut(kept) {
                *place = slot;
                kept += 1;
            }
        }
        self.listed.truncate(kept);
        let cases = self.cases_read();
        for held in self.waiting.iter_mut().take(cases) {
            if core::mem::take(&mut held.admitted) {
                held.fresh = false;
                held.from = NONE;
            }
        }
        self.entering.landed_all();
        self.entities.sent();
        self.meshes.sent();
    }

    /// The point of service, the card done with the images up to `done`: the slots that rested
    /// come back, the scene grows when its margin is short and `may_grow` allows the slots it
    /// asks, and the waiting instances get theirs. Off the image: the only place that allocates.
    pub fn serve(&mut self, done: u64, may_grow: &mut dyn FnMut(&SceneRoom) -> Growth) -> Served {
        self.slots.release_through(done);
        self.cases.release_through(done);
        self.meshes.release_through(done);
        let mut served = Served::default();
        let before = self.room();
        let settled = self.grow(&mut served, may_grow);
        served.placed = self.place_waiting();
        // Refused by the budget or on its way to the card, nothing is asked again until some room is
        // there (R2.14 (c), (e)): all of it, or what an earlier growth left.
        if self.slots_lost > 0 && (settled || self.room() != before) {
            self.slots_lost = 0;
            served.republish = true;
        }
        served
    }

    /// The instances the scene holds: those of a slot, and those that wait for one.
    pub(crate) fn instances_held(&self) -> u64 {
        u64::from(self.slots.held()) + u64::from(self.cases.held())
    }

    /// The instances of the world, those without a slot too.
    fn instances_named(&self) -> u64 {
        // An instance lost is counted each time a row names it: never more than there are indices.
        (self.instances_held() + u64::from(self.slots_lost)).min(u64::from(self.indices))
    }

    /// The least slots the scene should have: those held, resting, waiting and lost, and the
    /// margin.
    fn slots_wanted(&self) -> u64 {
        let live = self.instances_named() + u64::from(self.slots.resting());
        let margin = headroom(live, self.setup.headroom_permille);
        live + margin.max(u64::from(self.setup.block_slots))
    }

    /// The room the scene has.
    pub fn room(&self) -> SceneRoom {
        SceneRoom {
            slots: self.slots.capacity(),
            entities: self.entities.capacity(),
            meshes: self.meshes.capacity(),
        }
    }

    /// The room the scene asks: never less than what it has.
    pub fn room_wanted(&self) -> SceneRoom {
        let has = self.room();
        let block = u64::from(self.setup.block_slots.max(1));
        let slots = t3dd_base::saturated_u32_of(self.slots_wanted().div_ceil(block) * block);
        let slots = slots.max(has.slots);
        let meshes = if self.meshes_refused || has.meshes == 0 {
            has.meshes
                .saturating_add(self.setup.block_slots.max(self.meshes.refused()))
        } else {
            has.meshes
        };
        SceneRoom {
            slots,
            entities: self.entities_wanted.max(slots).max(has.entities),
            meshes,
        }
    }

    /// Takes the room the scene asks when the card has it. Whether the scene has all it asks.
    fn grow(
        &mut self,
        served: &mut Served,
        may_grow: &mut dyn FnMut(&SceneRoom) -> Growth,
    ) -> bool {
        let wanted = self.room_wanted();
        let growth = if self.room().holds(&wanted) {
            Growth::Granted
        } else {
            may_grow(&wanted)
        };
        let refused = matches!(growth, Growth::Refused(_));
        let refused_before = core::mem::replace(&mut self.growth_refused, refused);
        if refused {
            self.counts.growths_refused = self.counts.growths_refused.saturating_add(1);
            served.over_budget = !refused_before;
        }
        let room = match growth {
            Growth::Granted => wanted,
            Growth::Later(held) | Growth::Refused(held) => held,
        };
        if room.slots > self.slots.capacity() {
            self.add_blocks(room.slots);
            served.grown = Some(room.slots);
        }
        if room.entities > self.entities.capacity() {
            self.entities.grow(room.entities);
        }
        if room.meshes > self.meshes.capacity() {
            self.grow_meshes(room.meshes);
        }
        let cases = self.setup.waiting_capacity;
        if cases > self.cases.capacity() {
            self.cases.grow(cases);
            self.waiting
                .reserve_exact(at(cases).saturating_sub(self.waiting.len()));
        }
        let leaving = at(self.slots.capacity()).saturating_add(at(self.cases.capacity()));
        self.leaving
            .reserve_exact(leaving.saturating_sub(self.leaving.len()));
        growth == Growth::Granted
    }

    /// Adds blocks up to `capacity` slots, each empty.
    fn add_blocks(&mut self, capacity: u32) {
        let row_count = at(self.setup.block_slots.max(1));
        while self.blocks.len() * row_count < at(capacity) {
            let mut block = SlotBlock {
                records: RetainedVec::new(self.setup.records, row_count),
                sources: RetainedVec::new(self.setup.sources, row_count),
                owners: RetainedVec::new(self.setup.records, row_count),
            };
            for _ in 0..row_count {
                block.records.push(InstanceRecord::EMPTY);
                block.sources.push([0; t3dd_math::VEC4_AXES]);
                block.owners.push(Owner::NOBODY);
            }
            self.blocks.push(block);
        }
        self.slots.grow(capacity);
        self.listed
            .reserve_exact(at(capacity).saturating_sub(self.listed.len()));
        self.entering.reserve(capacity);
    }

    /// Gives a slot to each waiting instance the scene has one for.
    fn place_waiting(&mut self) -> u32 {
        let mut placed = 0;
        // No later than the first image held back: what rests since then waits for it.
        let since = self
            .held_back_since()
            .map_or(self.image, |since| since.min(self.image));
        for case in 0..self.cases.reached() {
            let Some(held) = self.case(case).filter(|held| held.used).copied() else {
                continue;
            };
            // The image under way brings its first placement: placed once the card has it.
            if held.admitted {
                continue;
            }
            let Some(slot) = self.slots.take() else {
                break;
            };
            // A case the card never read has the placement of the place it comes from, if any.
            let (from, mark, image) = if held.fresh {
                (held.from, held.mark, held.image)
            } else {
                (Place::Waiting(case).word(), self.entering.landed(), since)
            };
            self.occupy(slot, &held.delta, from, (mark, image));
            // The next image is the one that reads its placement.
            self.free_case(case, self.image.saturating_add(1));
            placed += 1;
        }
        if placed > 0 {
            self.entering.sort();
        }
        placed
    }

    /// Makes room for `capacity` meshes, then asks again for those refused.
    fn grow_meshes(&mut self, capacity: u32) {
        self.meshes.grow(capacity);
        if !core::mem::take(&mut self.meshes_refused) {
            return;
        }
        for slot in 0..self.slots.reached() {
            let owner = *self.owner(slot);
            if owner.is(state::LIVE) && owner.is(state::NO_MESH) {
                let Some(key) = self.source(slot, &owner) else {
                    continue;
                };
                let mesh = self.acquire(key);
                self.set_mesh(slot, mesh);
                self.list(slot);
            }
        }
    }

    /// The block of `slot`, and its rank there.
    #[inline]
    fn split(&self, slot: u32) -> (usize, usize) {
        let block = self.setup.block_slots.max(1);
        (at(slot / block), at(slot % block))
    }

    /// Who holds `slot`; nobody past the scene.
    #[inline]
    fn owner(&self, slot: u32) -> &Owner {
        let (block, row) = self.split(slot);
        self.blocks
            .get(block)
            .and_then(|block| block.owners.get(row))
            .unwrap_or(&Owner::NOBODY)
    }

    /// The same, to change it.
    #[inline]
    fn owner_mut(&mut self, slot: u32) -> Option<&mut Owner> {
        let (block, row) = self.split(slot);
        self.blocks.get_mut(block)?.owners.get_mut(row)
    }

    /// The waiting place `case`.
    fn case(&self, case: u32) -> Option<&Waiting> {
        self.waiting.get(at(case))
    }

    /// The source kept for `slot`, whose owner is `owner`.
    fn source(&self, slot: u32, owner: &Owner) -> Option<MeshKey> {
        let (block, row) = self.split(slot);
        let words = *self.blocks.get(block)?.sources.get(row)?;
        let kind = SourceKind::of_word(owner.state >> state::KIND_SHIFT)?;
        Some(MeshKey { kind, words })
    }

    /// Lists the record of `slot` to be sent, once.
    fn list(&mut self, slot: u32) {
        // Listed already or not: its record is another one.
        self.revision = self.revision.wrapping_add(1);
        if let Some(owner) = self.owner_mut(slot) {
            owner.state &= !state::WRITTEN;
            if !owner.is(state::LISTED) {
                owner.state |= state::LISTED;
                self.listed.push(slot);
            }
        }
    }

    /// The place of the mesh of `key`, one more instance naming it.
    fn acquire(&mut self, key: MeshKey) -> u32 {
        let mesh = self.meshes.acquire(key);
        self.meshes_refused |= mesh == NONE;
        mesh
    }

    /// Writes the mesh of `slot`.
    fn set_mesh(&mut self, slot: u32, mesh: u32) {
        let (block, row) = self.split(slot);
        if let Some(block) = self.blocks.get_mut(block) {
            if let Some(record) = block.records.get_mut(row) {
                record.mesh = mesh;
            }
            if let Some(owner) = block.owners.get_mut(row) {
                if mesh == NONE {
                    owner.state |= state::NO_MESH;
                } else {
                    owner.state &= !state::NO_MESH;
                }
            }
        }
    }

    /// Writes the place of the entity `index`.
    fn put(&mut self, index: u32, place: Place) {
        self.entities.set(index, place);
        self.revision = self.revision.wrapping_add(1);
    }

    /// The step under way changed the scene.
    fn touch(&mut self) {
        if let Some(step) = self.step.as_mut() {
            step.changed = true;
        }
    }

    /// The step publishes the whole world: each instance is to be named again, or leaves.
    fn open_complete(&mut self) {
        if let Some(step) = self.step.as_mut() {
            if step.complete {
                return;
            }
            step.complete = true;
            step.changed = true;
        }
        // It names them again: those the scene still has no room for are counted anew.
        self.slots_lost = 0;
        for block in &mut self.blocks {
            for owner in block.owners.iter_mut() {
                owner.state &= !state::SEEN;
            }
        }
        for held in &mut self.waiting {
            held.seen = false;
        }
    }

    /// The instances the complete publication did not name leave.
    fn drop_absent(&mut self) {
        for slot in 0..self.slots.reached() {
            let owner = self.owner(slot);
            if owner.is(state::LIVE) && !owner.is(state::SEEN) {
                self.vacate(slot);
            }
        }
        for case in 0..self.cases.reached() {
            if self.case(case).is_some_and(|held| held.used && !held.seen) {
                self.vacate_case(case);
            }
        }
    }

    /// The removal of an entity: marked, and done at the end of the step, so that a row of the
    /// same entity in the same step finds its placement. One the render does not hold is ignored.
    fn mark_leaving(&mut self, delta: &DrawDelta) {
        let place = self.entities.place(delta.entity_index);
        let marked = match place {
            Place::None => false,
            Place::Slot(slot) => self.owner_mut(slot).is_some_and(|owner| {
                let gone = owner.generation == delta.entity_generation && !owner.is(state::LEAVING);
                if gone {
                    owner.state |= state::LEAVING;
                }
                gone
            }),
            Place::Waiting(case) => self.waiting.get_mut(at(case)).is_some_and(|held| {
                let gone = held.delta.entity_generation == delta.entity_generation && !held.leaving;
                held.leaving |= gone;
                gone
            }),
        };
        if marked {
            self.leaving.push(place.word());
            self.touch();
        }
    }

    /// An instance added or changed.
    fn take_row(&mut self, delta: &DrawDelta) {
        self.touch();
        match self.entities.place(delta.entity_index) {
            Place::None => self.enter(delta, NONE),
            Place::Slot(slot) => {
                let owner = *self.owner(slot);
                if owner.generation != delta.entity_generation {
                    // Another entity took the index: the instance of the former one is gone.
                    self.vacate(slot);
                    self.enter(delta, NONE);
                } else if owner.is(state::LEAVING) && !owner.is(state::FRESH) {
                    // Removed then given its component again in one step: a new slot, which takes
                    // the placement of the old one, the entity having kept its own.
                    self.vacate(slot);
                    self.enter(delta, Place::Slot(slot).word());
                } else {
                    self.change(slot, delta);
                }
            }
            Place::Waiting(case) => {
                if let Some(held) = self.waiting.get_mut(at(case)) {
                    // Another entity has no placement yet.
                    if held.delta.entity_generation != delta.entity_generation {
                        held.fresh = true;
                        held.admitted = false;
                        held.from = NONE;
                        held.mark = self.entering.next();
                        held.image = self.image;
                    }
                    held.delta = *delta;
                    held.seen = true;
                    held.leaving = false;
                }
            }
        }
    }

    /// An instance new to the scene, its placement that of the place `from`.
    fn enter(&mut self, delta: &DrawDelta, from: u32) {
        let index = delta.entity_index;
        self.indices = self.indices.max(index.saturating_add(1));
        if !self.entities.holds(index) {
            self.entities_wanted = self.entities_wanted.max(index.saturating_add(1));
            self.lose();
            return;
        }
        if let Some(slot) = self.slots.take() {
            let since = (self.entering.next(), self.image);
            self.occupy(slot, delta, from, since);
            return;
        }
        let Some(case) = self.cases.take() else {
            self.lose();
            return;
        };
        let held = Waiting {
            delta: *delta,
            used: true,
            seen: true,
            leaving: false,
            fresh: true,
            admitted: false,
            from,
            mark: self.entering.next(),
            image: self.image,
        };
        match self.waiting.get_mut(at(case)) {
            Some(place) => *place = held,
            // The places are taken in order: the next one is the end of the list, whose room was
            // made at the point of service.
            None => self.waiting.push(held),
        }
        self.put(index, Place::Waiting(case));
    }

    /// An instance the scene has no room for: a complete publication brings it back.
    fn lose(&mut self) {
        self.slots_lost = self.slots_lost.saturating_add(1);
        self.counts.lost = self.counts.lost.saturating_add(1);
    }

    /// Puts the instance `delta` describes in `slot`, free, its placement that of `from`: a newcomer
    /// of the mark `mark`, brought by `image`.
    fn occupy(&mut self, slot: u32, delta: &DrawDelta, from: u32, (mark, image): (u32, u64)) {
        let key = delta.mesh_key();
        let mesh = key.map_or(NONE, |key| self.acquire(key));
        let kind = key.map_or(SourceKind::Asset, |key| key.kind) as u32;
        let (block, row) = self.split(slot);
        if let Some(block) = self.blocks.get_mut(block) {
            if let Some(record) = block.records.get_mut(row) {
                *record = delta.record(mesh);
            }
            if let Some(source) = block.sources.get_mut(row) {
                *source = delta.source;
            }
            if let Some(owner) = block.owners.get_mut(row) {
                let listed = owner.state & state::LISTED;
                let no_mesh = if mesh == NONE { state::NO_MESH } else { 0 };
                *owner = Owner {
                    index: delta.entity_index,
                    generation: delta.entity_generation,
                    state: listed
                        | no_mesh
                        | state::LIVE
                        | state::FRESH
                        | state::ENTERS
                        | state::SEEN
                        | (kind << state::KIND_SHIFT),
                    placed_from: from,
                };
            }
        }
        self.put(delta.entity_index, Place::Slot(slot));
        self.revision = self.revision.wrapping_add(1);
        self.entering.push(Newcomer { slot, mark, image });
    }

    /// The whole new state of the instance of `slot`: its mesh is searched only when its source
    /// changed (R2.2).
    fn change(&mut self, slot: u32, delta: &DrawDelta) {
        let owner = *self.owner(slot);
        let before = self.source(slot, &owner);
        let old = self.record(slot).map_or(NONE, |record| record.mesh);
        let key = delta.mesh_key();
        let mesh = if key == before && !owner.is(state::NO_MESH) {
            self.counts.sources_kept = self.counts.sources_kept.saturating_add(1);
            old
        } else {
            // The new one first: a mesh shared by both never loses its last user.
            let mesh = key.map_or(NONE, |key| self.acquire(key));
            self.meshes.release(old);
            mesh
        };
        let kind = key.map_or(SourceKind::Asset, |key| key.kind) as u32;
        let (block, row) = self.split(slot);
        if let Some(block) = self.blocks.get_mut(block) {
            if let Some(source) = block.sources.get_mut(row) {
                *source = delta.source;
            }
            if let Some(owner) = block.owners.get_mut(row) {
                let kept = owner.state
                    & (state::LISTED
                        | state::FRESH
                        | state::ADMITTED
                        | state::WRITTEN
                        | state::ENTERS);
                owner.state = kept | state::LIVE | state::SEEN | (kind << state::KIND_SHIFT);
            }
        }
        let record = delta.record(mesh);
        if self.record(slot) != Some(&record) {
            if let Some(held) = self
                .blocks
                .get_mut(block)
                .and_then(|block| block.records.get_mut(row))
            {
                *held = record;
            }
            self.list(slot);
        }
        if mesh == NONE {
            self.set_mesh(slot, mesh);
        }
    }

    /// The instance of `slot` leaves: its record says « no mesh », its slot rests until the card
    /// is done with this image, and until it is out of those that enter.
    fn vacate(&mut self, slot: u32) {
        let owner = *self.owner(slot);
        if !owner.is(state::LIVE) {
            return;
        }
        let mesh = self.record(slot).map_or(NONE, |record| record.mesh);
        self.meshes.release(mesh);
        let (block, row) = self.split(slot);
        if let Some(block) = self.blocks.get_mut(block) {
            if let Some(record) = block.records.get_mut(row) {
                *record = InstanceRecord::EMPTY;
            }
            if let Some(held) = block.owners.get_mut(row) {
                *held = Owner {
                    state: owner.state & (state::LISTED | state::ENTERS),
                    ..Owner::NOBODY
                };
            }
        }
        if self.entities.place(owner.index) == Place::Slot(slot) {
            self.put(owner.index, Place::None);
        }
        self.list(slot);
        if owner.is(state::FRESH) {
            self.counts.never_entered = self.counts.never_entered.saturating_add(1);
        }
        self.slots.give_back(slot, self.image);
    }

    /// The instance of the waiting place `case` leaves.
    fn vacate_case(&mut self, case: u32) {
        let Some(held) = self.case(case).copied() else {
            return;
        };
        let index = held.delta.entity_index;
        if self.entities.place(index) == Place::Waiting(case) {
            self.put(index, Place::None);
        }
        self.free_case(case, self.image);
    }

    /// Gives the waiting place `case` back: it rests until the card is done with `image`.
    fn free_case(&mut self, case: u32, image: u64) {
        if let Some(held) = self.waiting.get_mut(at(case)) {
            held.used = false;
            held.leaving = false;
            held.admitted = false;
        }
        self.cases.give_back(case, image);
    }
}

#[cfg(test)]
#[path = "model_tests.rs"]
mod tests;
