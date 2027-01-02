//! The photo of a step and going back, under the option `rollback` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.17.2,
//! `020-decoupage-en-lots.md` precision 75; lot `ecs-L10a`).
//!
//! It works only in a world whose window (`ecs.rollback.window_ticks`) is not zero — a world
//! that predicts. The world of authority, solo or server, has a window of zero and pays nothing.
//!
//! - **The photo** (`photo`): for each type `predicted`, a shadow of its rows by entity and the
//!   segments of the old values of the rows each step changed, walked by the marks of the rows
//!   (§3.6): one node per store (`capture_nodes`), in parallel, then one exclusive node that
//!   closes the step (the resources `predicted`, the switches of the scope `marked`, the
//!   records of the structure, the floor).
//! - **The structure** (`observer`): an observer of the structure keeps the records of the
//!   entities followed, step by step, and the origin of each batch: a batch of a service raises
//!   the floor, a batch `World` or `Cell` does not.
//! - **The graveyard** (`grave`): a sink of removed rows on every store keeps each value an
//!   entity followed leaves the world with, whatever the path, and holds the index of an entity
//!   destroyed until its step passes under the floor.
//! - **The links** (`links`): each store of pairs notes the pairs it makes and undoes, kept for
//!   a type `predicted` when an end is followed, and for every type when an end followed died.
//! - **Going back** (`restore`): `World::rollback_to(N)` undoes, from the newest step down to
//!   N + 1, the structure in reverse, then the values, the switches and the resources; a row
//!   given back is a write, marked at the version of the node that gives it back.
//! - **The floor**: the oldest step still reachable, raised by the window, by the part of the
//!   bound of the memory of this world (`World::set_rollback_share`), by a batch of a service,
//!   and by what leaves the world whole (an entity moved into another world): never a wrong
//!   going back, nor a partial one.

mod born;
mod capture;
mod cells;
mod check;
pub mod commands;
mod forms;
pub(crate) mod grave;
pub(crate) mod links;
mod observer;
pub(crate) mod photo;
mod resources;
mod restore;
mod settings;

use core::mem;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::collections::VecDeque;

use atomic_refcell::AtomicRefCell;
use t3dd_base::{ModuleName, TickIndex};
use t3dd_collections::BitSet;

pub use crate::registry::error::RollbackScopeRefusal;
pub(crate) use born::BornPredicted;
pub use capture::{CaptureNodes, capture_nodes};
pub use cells::CellContent;
pub use check::check_rollback_all_scope;
pub use forms::{PhotoCosts, calibrate_photo};
pub use settings::{
    EcsRollbackSettings, ROLLBACK_BYTES_LEAST, ROLLBACK_BYTES_MOST, WINDOW_TICKS_MOST,
};

use crate::entity::EntityHandle;
use crate::entity::observer::StructureRecord;
use crate::entity::world::{World, WorldCells, index_of};
use crate::registry::error::{BorrowNow, EcsError};
use crate::registry::frozen::FrozenTypes;
use crate::registry::{ArchetypeId, ComponentKey};
use crate::stage::GraphSlot;
use crate::storage::{Change, Row};
use grave::GraveRows;
use photo::PhotoColumn;
use resources::ResourcePhoto;

/// Fixed (format): the marker of the option `rollback` in the bytes of a build, read by the
/// nodes of photo (`capture_nodes`) so that a build with the option holds it and a solo build
/// without it does not (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/011-plan-de-tests-et-mesures.md §12, « binaire »).
pub const OPTION_MARKER: &str = "t3dd-option:t3dd_ecs:rollback";

/// Fixed (format): the reader of the structure log the going back asks a window of.
const LOG_READER: crate::change::log::LogReaderId = crate::change::log::LogReaderId("ecs.rollback");

/// Which entities a world that predicts follows (§3.17.2), set by `World::set_rollback_scope`,
/// which `frame.resim.enable` calls.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum RollbackScope {
    /// Every entity that carries a type `predicted`, those born later included: the scope of a
    /// world whose authority is local (going back in a game, DEC-132).
    #[default]
    All,
    /// Only the entities whose switch `Predicted` is on: the scope of a client.
    Marked,
}

/// Fixed (format): the byte of the scope `all`, in the cells a share reads.
const SCOPE_ALL: u8 = 0;
/// Fixed (format): the byte of the scope `marked`.
const SCOPE_MARKED: u8 = 1;

impl RollbackScope {
    /// Its byte, in the cells a share reads.
    const fn byte(self) -> u8 {
        match self {
            Self::All => SCOPE_ALL,
            Self::Marked => SCOPE_MARKED,
        }
    }

    /// The scope of its byte.
    const fn of_byte(byte: u8) -> Self {
        if byte == SCOPE_MARKED {
            Self::Marked
        } else {
            Self::All
        }
    }

    /// The name of the scope, as `world.rollback.status` says it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::All => "all",
            Self::Marked => "marked",
        }
    }
}

/// Why the floor is where it is (`world.rollback.status`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum FloorReason {
    /// The step the window opened at: nothing older was ever kept.
    #[default]
    Start,
    /// The window: the steps older than it were given back.
    Window,
    /// The part of the bound of the memory of this world (`ecs.rollback.max_bytes`): its
    /// oldest segments were given back.
    Memory,
    /// A batch of a service applied at that step (a load of the scene): the world never goes
    /// back past it (`ecs.rollback_before_load`).
    ServiceBatch {
        /// The service.
        owner: ModuleName,
    },
    /// What left the world whole at that step, which no going back can bring back: an entity
    /// followed moved into another world, or one tied to another by a link that destroys its
    /// source with its target and is not predicted (`ecs.rollback_before_load`, the world named
    /// as the owner).
    LeftWhole,
}

/// Fixed (format): the byte of `FloorReason::Start` in the cells a share reads.
const FLOOR_START: u8 = 0;
/// Fixed (format): the byte of `FloorReason::Window`.
const FLOOR_WINDOW: u8 = 1;
/// Fixed (format): the byte of `FloorReason::Memory`.
const FLOOR_MEMORY: u8 = 2;
/// Fixed (format): the byte of `FloorReason::ServiceBatch`.
const FLOOR_SERVICE_BATCH: u8 = 3;
/// Fixed (format): the byte of `FloorReason::LeftWhole`.
const FLOOR_LEFT_WHOLE: u8 = 4;

impl FloorReason {
    /// Its byte, in the cells a share reads.
    const fn byte(self) -> u8 {
        match self {
            Self::Start => FLOOR_START,
            Self::Window => FLOOR_WINDOW,
            Self::Memory => FLOOR_MEMORY,
            Self::ServiceBatch { .. } => FLOOR_SERVICE_BATCH,
            Self::LeftWhole => FLOOR_LEFT_WHOLE,
        }
    }

    /// The reason of the byte `byte`, as a share reads it: the owner of a batch of a service is
    /// kept by the world alone.
    const fn of_byte(byte: u8) -> Self {
        match byte {
            FLOOR_WINDOW => Self::Window,
            FLOOR_MEMORY => Self::Memory,
            FLOOR_SERVICE_BATCH => Self::ServiceBatch {
                owner: ModuleName(""),
            },
            FLOOR_LEFT_WHOLE => Self::LeftWhole,
            _ => Self::Start,
        }
    }

    /// The name of the reason, as `world.rollback.status` says it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Start => "start",
            Self::Window => "window",
            Self::Memory => "memory",
            Self::ServiceBatch { .. } => "service_batch",
            Self::LeftWhole => "left_whole",
        }
    }
}

/// What the going back keeps of a world, read by `World::rollback_status` and
/// `world.rollback.status`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RollbackStatus {
    /// The steps the world keeps; 0 when it captures nothing.
    pub window: u32,
    /// The entities it follows.
    pub scope: RollbackScope,
    /// The oldest step it can still go back to.
    pub floor: TickIndex,
    /// Why the floor is there.
    pub floor_reason: FloorReason,
    /// The newest step photographed.
    pub newest: TickIndex,
    /// The bytes of the shadows and of the segments, by their room.
    pub bytes: u64,
    /// The part of `ecs.rollback.max_bytes` of this world.
    pub share_bytes: u64,
    /// The goings back made.
    pub restores: u64,
    /// The steps the last going back undid.
    pub last_depth: u64,
    /// How long the last going back took, in nanoseconds.
    pub last_nanos: u64,
    /// The steps the bound of the memory gave back.
    pub given_back: u64,
    /// The entities whose switch a going back older than the step it was turned on at took off
    /// (§3.17.2): their state before was not followed.
    pub unmarked_before_floor: u64,
}

/// What a going back did (`World::rollback_to`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RollbackReport {
    /// The newest step before the going back.
    pub from: TickIndex,
    /// The step the world is at now.
    pub to: TickIndex,
    /// The rows given back their old value.
    pub rows: u32,
    /// The births undone.
    pub births_undone: u32,
    /// The entities brought back from the graveyard.
    pub deaths_undone: u32,
    /// The components added in the steps undone, taken off.
    pub additions_undone: u32,
    /// The components removed in the steps undone, given back.
    pub removals_undone: u32,
    /// The resources given back.
    pub resources: u32,
    /// The switches `Predicted` set back.
    pub switches: u32,
    /// The links undone or given back, and their payloads.
    pub links: u32,
}

impl RollbackReport {
    /// The changes it made, in all: what `world.rolled_back` says.
    pub fn changes(&self) -> u64 {
        [
            self.rows,
            self.births_undone,
            self.deaths_undone,
            self.additions_undone,
            self.removals_undone,
            self.resources,
            self.switches,
            self.links,
        ]
        .iter()
        .map(|count| u64::from(*count))
        .sum()
    }
}

/// The photo of one type, borrowed without waiting by its node and by the exclusive code. A
/// photo changed through `exclusive` or `try_mut` adds what its bytes moved to the counters of
/// the world (`PhotoBytes`) when the borrow ends: the bytes are never summed again.
pub(crate) struct PhotoCell(AtomicRefCell<Box<dyn PhotoColumn>>);

/// The bytes the photos of a world hold, kept up to date as they change: their segments, by
/// their count of values, and their room.
#[derive(Default)]
pub(crate) struct PhotoBytes {
    pub(crate) kept: AtomicU64,
    pub(crate) room: AtomicU64,
}

/// A photo borrowed to change, its bytes before the change kept: at its end, the counters take
/// the difference.
pub(crate) struct PhotoMut<'a> {
    photo: atomic_refcell::AtomicRefMut<'a, Box<dyn PhotoColumn>>,
    bytes: &'a PhotoBytes,
    before: (u64, u64),
}

impl PhotoCell {
    /// The photo, to change; `Busy` when borrowed elsewhere.
    pub(crate) fn exclusive<'a>(&'a self, bytes: &'a PhotoBytes) -> Result<PhotoMut<'a>, EcsError> {
        self.try_mut(bytes).ok_or(EcsError::Busy)
    }

    /// The photo, to change, when it is free.
    pub(crate) fn try_mut<'a>(&'a self, bytes: &'a PhotoBytes) -> Option<PhotoMut<'a>> {
        let photo = self.0.try_borrow_mut().ok()?;
        let before = (photo.segment_bytes(), photo.room_bytes());
        Some(PhotoMut {
            photo,
            bytes,
            before,
        })
    }

    /// The photo, to read.
    pub(crate) fn try_borrow(
        &self,
    ) -> Result<atomic_refcell::AtomicRef<'_, Box<dyn PhotoColumn>>, atomic_refcell::BorrowError>
    {
        self.0.try_borrow()
    }
}

impl core::ops::Deref for PhotoMut<'_> {
    type Target = dyn PhotoColumn;

    fn deref(&self) -> &Self::Target {
        &**self.photo
    }
}

impl core::ops::DerefMut for PhotoMut<'_> {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut **self.photo
    }
}

impl Drop for PhotoMut<'_> {
    fn drop(&mut self) {
        let (kept, room) = (self.photo.segment_bytes(), self.photo.room_bytes());
        // Wrapping: the counters hold the sum of the photos, which never goes under zero.
        // Plain counters, read by the exclusive code once the nodes are over: no order needed.
        if kept != self.before.0 {
            self.bytes
                .kept
                .fetch_add(kept.wrapping_sub(self.before.0), Ordering::Relaxed);
        }
        if room != self.before.1 {
            self.bytes
                .room
                .fetch_add(room.wrapping_sub(self.before.1), Ordering::Relaxed);
        }
    }
}

/// What the going back keeps that the nodes of photo reach by their share of the storage, and
/// what `world.rollback.status` reads on a share (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md precision 82, draft).
pub(crate) struct RollbackCells {
    /// The photo of each type `predicted` that has a column, by key.
    pub(crate) photos: Box<[Option<PhotoCell>]>,
    /// In the scope `marked`, the entities followed besides those whose switch is on (on at
    /// the last photo, or turned off in the window), by index: written by the exclusive node
    /// that closes a step, read by the nodes of photo.
    pub(crate) followed: AtomicRefCell<BitSet>,
    /// What a share reads of the state.
    pub(crate) words: StatusWords,
    /// The bytes the photos hold.
    pub(crate) bytes: PhotoBytes,
}

/// The state of the going back as numbers a share reads, each written by the exclusive code.
#[derive(Default)]
pub(crate) struct StatusWords {
    pub(crate) active: AtomicBool,
    pub(crate) scope: AtomicU8,
    pub(crate) window: AtomicU32,
    pub(crate) floor: AtomicU64,
    pub(crate) floor_reason: AtomicU8,
    pub(crate) newest: AtomicU64,
    pub(crate) bytes: AtomicU64,
    pub(crate) share_bytes: AtomicU64,
    pub(crate) restores: AtomicU64,
    pub(crate) last_depth: AtomicU64,
    pub(crate) last_nanos: AtomicU64,
    pub(crate) given_back: AtomicU64,
    pub(crate) unmarked_before_floor: AtomicU64,
    /// The share past which the photo keeps a block whole (`PhotoCosts::block_share`), as the
    /// bits of an `f64`; 0 without costs, which keeps the rows alone.
    pub(crate) block_share: AtomicU64,
}

impl RollbackCells {
    /// The empty cells of the types `types`: a photo for each type `predicted` with a column,
    /// made empty (no allocation until the window opens).
    pub(crate) fn new(types: &FrozenTypes) -> Result<Self, EcsError> {
        let mut photos = Vec::with_capacity(types.len());
        for key in types.keys() {
            let decl = types.decl(key)?;
            let photo = match decl.ops().photo {
                Some(make) if decl.predicted && decl.has_column() => {
                    Some(PhotoCell(AtomicRefCell::new(make())))
                }
                _ => None,
            };
            photos.push(photo);
        }
        Ok(Self {
            photos: photos.into_boxed_slice(),
            followed: AtomicRefCell::new(BitSet::new()),
            words: StatusWords::default(),
            bytes: PhotoBytes::default(),
        })
    }

    /// The share past which the photo of the type `decl` declares keeps a block whole: none
    /// without costs, and for a type that records its replacements.
    pub(crate) fn block_share(&self, decl: &crate::registry::decl::ComponentDecl) -> Option<f64> {
        let bits = self.words.block_share.load(Ordering::Acquire);
        (bits != 0 && !decl.replace_recorded).then(|| f64::from_bits(bits))
    }

    /// The state a share reads.
    pub(crate) fn status(&self) -> RollbackStatus {
        let words = &self.words;
        let reason = words.floor_reason.load(Ordering::Acquire);
        RollbackStatus {
            window: words.window.load(Ordering::Acquire),
            scope: RollbackScope::of_byte(words.scope.load(Ordering::Acquire)),
            floor: TickIndex(words.floor.load(Ordering::Acquire)),
            floor_reason: FloorReason::of_byte(reason),
            newest: TickIndex(words.newest.load(Ordering::Acquire)),
            bytes: words.bytes.load(Ordering::Acquire),
            share_bytes: words.share_bytes.load(Ordering::Acquire),
            restores: words.restores.load(Ordering::Acquire),
            last_depth: words.last_depth.load(Ordering::Acquire),
            last_nanos: words.last_nanos.load(Ordering::Acquire),
            given_back: words.given_back.load(Ordering::Acquire),
            unmarked_before_floor: words.unmarked_before_floor.load(Ordering::Acquire),
        }
    }
}

/// A record of the structure of an entity followed, with the label of its step (`grave::OPEN`
/// until the photo of its step closes it).
#[derive(Clone, Copy, Debug)]
pub(crate) struct Labelled<T> {
    pub(crate) label: u64,
    pub(crate) item: T,
}

/// Closes under `label` the records of `list` that no photo closed yet (`grave::OPEN`), the
/// newest at its end.
pub(crate) fn close_open<T>(list: &mut VecDeque<Labelled<T>>, label: u64) {
    for kept in list.iter_mut().rev() {
        if kept.label != grave::OPEN {
            break;
        }
        kept.label = label;
    }
}

/// An entity followed destroyed: its handle and the archetype it left.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Death {
    pub(crate) entity: EntityHandle,
    pub(crate) archetype: ArchetypeId,
}

/// A switch `Predicted` turned on or off, in the scope `marked`.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Toggle {
    pub(crate) entity: EntityHandle,
    pub(crate) on: bool,
}

/// The state of the going back that only the world reaches (`020-decoupage-en-lots.md` precision 75 point 12): empty while
/// the window is zero.
#[derive(Default)]
pub(crate) struct RollbackState {
    /// Whether the window is open.
    pub(crate) active: bool,
    /// The steps kept.
    pub(crate) window: u32,
    pub(crate) scope: RollbackScope,
    /// The graphs prepared that break the rule of the scope `all`, and how: kept while the
    /// window is closed too, one place per graph at most.
    pub(crate) broken_graphs: Vec<(GraphSlot, RollbackScopeRefusal)>,
    /// The costs of the two forms of the photo, when the track gave them.
    pub(crate) photo_costs: Option<PhotoCosts>,
    /// The part of `ecs.rollback.max_bytes` of this world, when the track gave one.
    pub(crate) share: Option<u64>,
    pub(crate) floor: u64,
    pub(crate) floor_reason: FloorReason,
    /// The newest step photographed.
    pub(crate) newest: u64,
    /// The steps photographed since the floor, oldest first.
    pub(crate) captures: VecDeque<u64>,
    /// The records of the structure of the entities followed, oldest first.
    pub(crate) structure: VecDeque<Labelled<StructureRecord>>,
    /// The entities followed destroyed, oldest first.
    pub(crate) deaths: VecDeque<Labelled<Death>>,
    /// The switches turned, oldest first (scope `marked`).
    pub(crate) toggles: VecDeque<Labelled<Toggle>>,
    /// The graveyard of each store, by key.
    pub(crate) graves: Graves,
    /// The content of the cells that entered, oldest first.
    pub(crate) cells: VecDeque<Labelled<cells::CellEntry>>,
    /// What says whether that content can be given again, when the host gave it.
    pub(crate) cell_content: Option<Box<dyn CellContent>>,
    /// The types of links, whose stores of pairs note their changes while the window is open.
    pub(crate) link_keys: Vec<ComponentKey>,
    /// The ends of the links of the change followed in it, by index, and their list, to clear
    /// them one by one: empty between two changes.
    pub(crate) link_ends: BitSet,
    pub(crate) link_ends_noted: Vec<usize>,
    /// The photo of each resource `predicted`.
    pub(crate) resources: Vec<ResourcePhoto>,
    /// The service of a batch applied since the last photo: the floor rises to its step.
    pub(crate) service_pending: Option<ModuleName>,
    /// Something left the world whole since the last photo: the floor rises to its step.
    pub(crate) left_whole_pending: bool,
    /// The switches on at the last photo, by index (scope `marked`).
    pub(crate) on: BitSet,
    /// The version under the last walk of the switches; `None` walks them all.
    pub(crate) switches_since: Option<u64>,
    /// The keys of the types `predicted`, by key: what says an archetype followed in the scope
    /// `all`.
    pub(crate) predicted_keys: BitSet,
    /// Whether the observer is registered.
    pub(crate) observing: bool,
    /// Whether a going back is being made: what it changes is not followed again.
    pub(crate) restoring: bool,
    /// The deaths of one application, taken from the hooks, their room kept.
    pub(crate) deaths_seen: Vec<(EntityHandle, ArchetypeId)>,
    /// The indexes of the entities a change does not follow (its application and what its
    /// observers changed), whose values taken in it leave the graveyard at its judgement
    /// (`World::judge_graves`); empty between two changes.
    pub(crate) drop_here: BitSet,
    /// The indexes of the entities that lost a type rebuilt by its keeper in the change: its
    /// value leaves that graveyard (never given back), whether they are followed or not.
    pub(crate) drop_rebuilt: BitSet,
    /// The indexes set in `drop_here` and `drop_rebuilt`, to clear them one by one.
    pub(crate) dropped: Vec<usize>,
    /// The graveyards that took values in the change, judged at its end, and their marks by
    /// key.
    pub(crate) to_judge: Vec<ComponentKey>,
    pub(crate) judging: BitSet,
    /// The switches of the rows of an entity brought back, by type, their room kept.
    pub(crate) revived_switches: Vec<(ComponentKey, bool)>,
    /// The values each type is to give back for a step undone, by key, their room kept
    /// (`check_deaths`).
    pub(crate) needed: Vec<u32>,
    /// The values of each graveyard a check of the deaths walked, by key, their room kept.
    pub(crate) passed: Vec<usize>,
    /// The types whose count `needed` raised for the step checked, their room kept.
    pub(crate) touched: Vec<ComponentKey>,
    /// The indexes of the entities followed whose death no photo closed yet: what a record of
    /// the same application reads to follow an entity no longer in the world, one read each.
    pub(crate) dead_open: BitSet,
    /// The entities one application follows, by index, its room kept.
    pub(crate) followed_here: BitSet,
    /// The records a going back gives the observers, their room kept.
    pub(crate) records: Vec<StructureRecord>,
    /// The entities whose place the last going back gave back, by index
    /// (`World::mark_rollback_jumps`). Its room is that of the table of the entities, made as the
    /// window opens and as a step closes: a going back takes none, however far it goes.
    pub(crate) moved: BitSet,
    /// The goings back made, and what the last did.
    pub(crate) restores: u64,
    pub(crate) last_depth: u64,
    pub(crate) last_nanos: u64,
    pub(crate) given_back: u64,
    pub(crate) unmarked_before_floor: u64,
    /// The goings back already said by `world.rolled_back`.
    pub(crate) told: u64,
    /// The last going back made, for `world.rolled_back`.
    pub(crate) last: RollbackReport,
}

/// Where a going back finds the values an entity comes back with (`World::revive`): the
/// graveyard of each store, the values of the step being undone; each reads the cells of the
/// world it comes back into.
pub(crate) trait ReviveSource {
    /// Whether a value of the type of `key` is kept for the entity.
    fn holds(&self, cells: &WorldCells, key: ComponentKey) -> bool;
    /// The group value of the value of the group key `key`.
    fn group(
        &self,
        cells: &WorldCells,
        key: ComponentKey,
        group_of: crate::registry::decl::GroupOf,
    ) -> Option<u128>;
    /// Moves the value of `key` into the row `row` of `archetype`.
    fn push(
        &mut self,
        cells: &WorldCells,
        change: &mut Change<'_>,
        key: ComponentKey,
        archetype: ArchetypeId,
        row: Row,
    ) -> Result<(), EcsError>;
    /// Moves the value of the keyed type `key`, if one is kept, into `store`; whether it did.
    fn give_keyed(
        &mut self,
        cells: &WorldCells,
        key: ComponentKey,
        entity: EntityHandle,
        store: &mut dyn crate::entity::keyed::KeyedColumn,
    ) -> Result<bool, EcsError>;
}

/// The stores that have a graveyard while the window is open, and the bytes their graveyards
/// hold, kept up to date as they change (`GraveRows::account`) rather than summed again. Each
/// graveyard is owned by the slot of the sink of its store (`WorldCells::grave`).
#[derive(Default)]
pub(crate) struct Graves {
    /// The keys of the stores with a graveyard.
    keys: Vec<ComponentKey>,
    /// The same keys, by index: whether a store has one.
    has: BitSet,
    /// Those of them that are keyed stores, out of the archetypes.
    keyed: Vec<ComponentKey>,
    /// The bytes the values kept hold, by their count.
    pub(crate) kept: u64,
    /// The bytes their room holds.
    pub(crate) room: u64,
}

impl Graves {
    /// The keys of the stores with a graveyard.
    pub(crate) fn keys(&self) -> &[ComponentKey] {
        &self.keys
    }

    /// The keys of the keyed stores with a graveyard.
    pub(crate) fn keyed(&self) -> &[ComponentKey] {
        &self.keyed
    }

    /// Whether the store of `key` has a graveyard.
    pub(crate) fn has(&self, key: ComponentKey) -> bool {
        self.has.contains(key.index())
    }

    /// Adds what `grave` changed since it last said it.
    pub(crate) fn account(&mut self, grave: &mut dyn GraveRows) {
        let (kept, room) = grave.account();
        self.kept = self.kept.wrapping_add(kept);
        self.room = self.room.wrapping_add(room);
    }
}

/// The values of one entity in the graveyard under one label, each read in the graveyard of
/// its store where it is (`WorldCells::grave`); the switches of the rows given back, noted as
/// they go.
struct GraveValues<'g> {
    entity: EntityHandle,
    label: u64,
    switches: &'g mut Vec<(ComponentKey, bool)>,
}

impl GraveValues<'_> {
    /// The place of the value of the entity in the graveyard of `key`.
    fn find(&self, cells: &WorldCells, key: ComponentKey) -> Option<usize> {
        cells.grave(key)?.find(self.entity, self.label)
    }
}

impl ReviveSource for GraveValues<'_> {
    fn holds(&self, cells: &WorldCells, key: ComponentKey) -> bool {
        self.find(cells, key).is_some()
    }

    fn group(
        &self,
        cells: &WorldCells,
        key: ComponentKey,
        group_of: crate::registry::decl::GroupOf,
    ) -> Option<u128> {
        let grave = cells.grave(key)?;
        let at = grave.find(self.entity, self.label)?;
        grave.group(at, group_of)
    }

    fn push(
        &mut self,
        cells: &WorldCells,
        change: &mut Change<'_>,
        key: ComponentKey,
        archetype: ArchetypeId,
        row: Row,
    ) -> Result<(), EcsError> {
        let mut grave = cells.grave_mut(key)?.ok_or(EcsError::NoComponent)?;
        let at = grave
            .find(self.entity, self.label)
            .ok_or(EcsError::NoComponent)?;
        let switch = grave.switch_at(at);
        grave.push_into(at, change, key, archetype, row)?;
        if let Some(on) = switch {
            self.switches.push((key, on));
        }
        Ok(())
    }

    fn give_keyed(
        &mut self,
        cells: &WorldCells,
        key: ComponentKey,
        entity: EntityHandle,
        store: &mut dyn crate::entity::keyed::KeyedColumn,
    ) -> Result<bool, EcsError> {
        // Borrowed only when the store has a graveyard and a value for the entity.
        let Some(mut grave) = cells.grave_mut(key)? else {
            return Ok(false);
        };
        let Some(at) = grave.find(entity, self.label) else {
            return Ok(false);
        };
        grave.give_keyed(at, entity, store)?;
        Ok(true)
    }
}

impl World {
    /// The steps this world keeps to go back in; 0 when it captures nothing.
    pub fn rollback_window(&self) -> u32 {
        self.rollback.window
    }

    /// Sets which entities the world follows, and opens its window from the setting
    /// `ecs.rollback.window_ticks` of its copy (`frame.resim.enable` calls it, at the batch of
    /// service of its track): the photo starts from the state of the world now, which becomes
    /// the floor. A window of zero closes it: the graveyard gives back every index it holds, and
    /// nothing is kept. Out of a step (`StepOpen`). The scope `all` is refused while a graph the
    /// world is prepared for breaks its rule (`RollbackScopeRefused`, `check_rollback_all_scope`):
    /// the window then stays as it was.
    pub fn set_rollback_scope(&mut self, scope: RollbackScope) -> Result<(), EcsError> {
        let window = self.rollback_rules()?.window_ticks.unwrap_or(0);
        self.set_rollback_window(scope, window)
    }

    /// `set_rollback_scope`, for a window of `window` steps its track chose: what
    /// `ecs.rollback.window_ticks` says when it is written, what the track derives otherwise (the
    /// rule `auto`). At most `settings::WINDOW_TICKS_MOST` steps.
    pub fn set_rollback_window(
        &mut self,
        scope: RollbackScope,
        window: u32,
    ) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        let window = window.min(settings::WINDOW_TICKS_MOST);
        if window > 0 && scope == RollbackScope::All {
            self.refuse_broken_graphs()?;
        }
        self.close_rollback()?;
        self.rollback.scope = scope;
        self.rollback.window = window;
        let opened = if window > 0 {
            self.open_rollback()
        } else {
            Ok(())
        };
        if opened.is_err() {
            // Refused: the window stays closed.
            self.rollback.window = 0;
        }
        // The births known stay from one window to the next in the scope `all`; any other state
        // forgets them.
        let keeps = self.rollback.active && scope == RollbackScope::All;
        self.hooks.born.keep(keeps);
        self.publish_rollback();
        opened
    }

    /// The part of `ecs.rollback.max_bytes` of this world (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md precision 75 point
    /// 9), given by its track, which alone knows the worlds that predict; without a call, the
    /// whole bound. A part that falls gives the oldest segments back at the next photo. Out of
    /// a step (`StepOpen`).
    pub fn set_rollback_share(&mut self, bytes: u64) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        self.rollback.share = Some(bytes);
        self.publish_rollback();
        Ok(())
    }

    /// What the going back keeps of the world: the window, the floor and its reason, the
    /// newest step, the bytes, the goings back made.
    pub fn rollback_status(&self) -> RollbackStatus {
        let mut status = self.cells.rollback.status();
        status.floor_reason = self.rollback.floor_reason;
        status
    }

    /// The part of the bound of the memory this world holds to: the part its track gave, or
    /// the whole bound of its settings.
    pub(crate) fn rollback_share(&self) -> Result<u64, EcsError> {
        match self.rollback.share {
            Some(bytes) => Ok(bytes),
            None => Ok(self.rollback_rules()?.max_bytes),
        }
    }

    /// Opens the window: the shadows taken from the world now, the graveyard plugged on every
    /// store, the window of the structure log asked, the observer registered once.
    fn open_rollback(&mut self) -> Result<(), EcsError> {
        // A sink of a host plugged on a store: the graveyard would take its place, and give
        // it back to none when the window closes (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md precision 82, draft).
        if self.hooks.any_sink {
            return Err(EcsError::RollbackSinkTaken);
        }
        let types = self.cells.types.clone();
        let mut predicted = BitSet::with_capacity(types.len());
        let mut graves = mem::take(&mut self.rollback.graves.keys);
        graves.clear();
        let mut keyed = mem::take(&mut self.rollback.graves.keyed);
        keyed.clear();
        for key in types.keys() {
            let decl = types.decl(key)?;
            if decl.predicted {
                predicted.insert(key.index());
            }
            let holds_rows = decl.relation.is_none()
                && (self.cells.stores.has_store(key)
                    || matches!(decl.storage, crate::Storage::Keyed));
            if holds_rows {
                graves.push(key);
                if matches!(decl.storage, crate::Storage::Keyed) {
                    keyed.push(key);
                }
            }
        }
        self.require_log_window(LOG_READER, self.rollback.window)?;
        let tick = self.cells.run_versions.tick().0;
        let state = &mut self.rollback;
        state.predicted_keys = predicted;
        let mut has = mem::take(&mut state.graves.has);
        has.clear();
        for key in &graves {
            has.insert(key.index());
        }
        state.graves = Graves {
            keys: graves,
            has,
            keyed,
            kept: 0,
            room: 0,
        };
        state.active = true;
        state.floor = tick;
        state.floor_reason = FloorReason::Start;
        state.newest = tick;
        state.captures.clear();
        state.captures.push_back(tick);
        if !state.observing {
            state.observing = true;
            self.add_structure_observer(Box::new(observer::RollbackObserver));
        }
        // The sinks plugged last: a refusal before or while they are plugged closes the window
        // again, every sink unplugged, so that no destruction holds an index for nothing.
        let opened = self
            .fill_photos()
            .and_then(|()| self.open_resource_photos())
            .and_then(|()| self.open_links())
            .and_then(|()| self.reserve_moved())
            .and_then(|()| {
                self.hooks.keep_deaths = true;
                self.plug_graves()
            });
        if let Err(error) = opened {
            // The first refusal is the one said; the closing only gives back what was taken.
            let _closed = self.close_rollback();
            return Err(error);
        }
        Ok(())
    }

    /// Plugs a new graveyard, as the sink, on every store of `RollbackState::graves`.
    fn plug_graves(&mut self) -> Result<(), EcsError> {
        let keys = mem::take(&mut self.rollback.graves.keys);
        let mut plugged = Ok(());
        for &key in &keys {
            plugged = self.cells.types.decl(key).and_then(|decl| {
                self.plug_sink(
                    key,
                    Some(crate::storage::SlotSink::Grave((decl.ops().grave)())),
                )
            });
            if plugged.is_err() {
                break;
            }
        }
        self.rollback.graves.keys = keys;
        plugged
    }

    /// Closes the window: the graveyard unplugged and every index it holds given back, the
    /// photos and the records dropped, the window of the structure log withdrawn.
    fn close_rollback(&mut self) -> Result<(), EcsError> {
        if !self.rollback.active {
            return Ok(());
        }
        let mut keys = mem::take(&mut self.rollback.graves.keys);
        for &key in &keys {
            self.plug_sink(key, None)?;
        }
        keys.clear();
        let mut keyed = mem::take(&mut self.rollback.graves.keyed);
        keyed.clear();
        let mut has = mem::take(&mut self.rollback.graves.has);
        has.clear();
        // The room of the list kept for the next opening; the graveyards gone with their slots.
        self.rollback.graves = Graves {
            keys,
            has,
            keyed,
            kept: 0,
            room: 0,
        };
        self.close_links()?;
        self.hooks.keep_deaths = false;
        self.hooks.deaths.clear();
        let deaths = core::mem::take(&mut self.rollback.deaths);
        for death in &deaths {
            // An index given back already (a birth undone since) is not held any more.
            let _given = self.release_index(death.item.entity.raw().index());
        }
        self.require_log_window(LOG_READER, 0)?;
        for photo in self.cells.rollback.photos.iter().flatten() {
            photo.exclusive(&self.cells.rollback.bytes)?.clear();
        }
        self.cells.rollback.followed.exclusive()?.clear();
        let state = &mut self.rollback;
        state.active = false;
        // Their room given back: a world that keeps no step any more holds none for them.
        state.structure = VecDeque::new();
        state.records = Vec::new();
        state.moved = BitSet::new();
        state.toggles = VecDeque::new();
        state.cells = VecDeque::new();
        state.dead_open.clear();
        state.captures.clear();
        state.resources.clear();
        state.on.clear();
        state.service_pending = None;
        state.left_whole_pending = false;
        Ok(())
    }

    /// The photo of every type `predicted` taken whole from the world now.
    fn fill_photos(&mut self) -> Result<(), EcsError> {
        self.photos_take_world(true)?;
        if self.rollback.scope == RollbackScope::Marked {
            self.walk_switches(true)?;
        }
        Ok(())
    }

    /// Makes room in `RollbackState::moved` for every entity of the world: one test while the table
    /// of the entities makes no block.
    pub(crate) fn reserve_moved(&mut self) -> Result<(), EcsError> {
        let room = self.cells.entities()?.room();
        self.rollback.moved.reserve(room);
        Ok(())
    }

    /// Each photo of a type `predicted` takes the rows of the world: every row, its segments
    /// emptied (`whole`, the photo the window starts from), or the rows written since its last
    /// photo, without a segment (after a going back).
    pub(crate) fn photos_take_world(&self, whole: bool) -> Result<(), EcsError> {
        let cells = &self.cells;
        let layouts = cells.stores.read_layouts()?;
        let archetypes = cells.archetypes()?;
        let marked = match self.rollback.scope {
            RollbackScope::All => None,
            RollbackScope::Marked => cells.predicted_key,
        };
        let followed = cells.rollback.followed.shared()?;
        for key in cells.types.keys() {
            let Some(Some(photo)) = cells.rollback.photos.get(key.index()) else {
                continue;
            };
            let cx = photo::PhotoCx {
                stores: &cells.stores,
                layouts: &layouts,
                archetypes: &archetypes,
                key,
                marked,
                followed: marked.map(|_| &*followed),
                version: self.version,
                block_share: None,
            };
            let mut photo = photo.exclusive(&cells.rollback.bytes)?;
            if whole {
                photo.fill(&cx)?;
            } else {
                photo.rebase(&cx)?;
            }
        }
        Ok(())
    }

    /// Writes what a share reads of the state.
    pub(crate) fn publish_rollback(&self) {
        let state = &self.rollback;
        let words = &self.cells.rollback.words;
        let share = self.rollback_share().unwrap_or(0);
        words.active.store(state.active, Ordering::Release);
        words.scope.store(state.scope.byte(), Ordering::Release);
        words.window.store(
            if state.active { state.window } else { 0 },
            Ordering::Release,
        );
        words.floor.store(state.floor, Ordering::Release);
        words
            .floor_reason
            .store(state.floor_reason.byte(), Ordering::Release);
        words.newest.store(state.newest, Ordering::Release);
        words.bytes.store(self.rollback_bytes(), Ordering::Release);
        words.share_bytes.store(share, Ordering::Release);
        words.block_share.store(
            state
                .photo_costs
                .and_then(|costs| {
                    let margin = self.rollback_rules().ok()?.block_copy_margin;
                    Some(costs.block_share(margin).to_bits())
                })
                .unwrap_or(0),
            Ordering::Release,
        );
        words.restores.store(state.restores, Ordering::Release);
        words.last_depth.store(state.last_depth, Ordering::Release);
        words.last_nanos.store(state.last_nanos, Ordering::Release);
        words.given_back.store(state.given_back, Ordering::Release);
        words
            .unmarked_before_floor
            .store(state.unmarked_before_floor, Ordering::Release);
    }

    /// The bytes the photos, the graveyard and the records hold, by their room.
    pub(crate) fn rollback_bytes(&self) -> u64 {
        let photos = self.cells.rollback.bytes.room.load(Ordering::Relaxed);
        let graves = self.rollback.graves.room;
        let resources: u64 = self
            .rollback
            .resources
            .iter()
            .map(ResourcePhoto::room_bytes)
            .sum();
        let records = self
            .rollback
            .structure
            .capacity()
            .saturating_mul(size_of::<Labelled<StructureRecord>>())
            .saturating_add(
                self.rollback
                    .records
                    .capacity()
                    .saturating_mul(size_of::<StructureRecord>()),
            )
            .saturating_add(
                self.rollback
                    .deaths
                    .capacity()
                    .saturating_mul(size_of::<Labelled<Death>>()),
            )
            .saturating_add(
                self.rollback
                    .toggles
                    .capacity()
                    .saturating_mul(size_of::<Labelled<Toggle>>()),
            )
            .saturating_add(self.rollback.moved.capacity() / 8);
        photos
            .saturating_add(graves)
            .saturating_add(resources)
            .saturating_add(self.hooks.born.room_bytes())
            .saturating_add(self.link_bytes().1)
            .saturating_add(u64::try_from(records).unwrap_or(u64::MAX))
    }

    /// The bytes the segments, the graveyard and the records hold by their count: what the part
    /// of the bound of the memory is compared with.
    pub(crate) fn rollback_kept_bytes(&self) -> u64 {
        let photos = self.cells.rollback.bytes.kept.load(Ordering::Relaxed);
        let graves = self.rollback.graves.kept;
        let resources: u64 = self
            .rollback
            .resources
            .iter()
            .map(ResourcePhoto::kept_bytes)
            .sum();
        let records = self
            .rollback
            .structure
            .len()
            .saturating_mul(size_of::<Labelled<StructureRecord>>())
            .saturating_add(
                self.rollback
                    .deaths
                    .len()
                    .saturating_mul(size_of::<Labelled<Death>>()),
            )
            .saturating_add(
                self.rollback
                    .toggles
                    .len()
                    .saturating_mul(size_of::<Labelled<Toggle>>()),
            );
        photos
            .saturating_add(graves)
            .saturating_add(resources)
            .saturating_add(self.link_bytes().0)
            .saturating_add(u64::try_from(records).unwrap_or(u64::MAX))
    }

    /// Whether the live entity `entity` is followed now: in the scope `all`, when its archetype
    /// carries a type `predicted` or a system `predicted` made it (`BornPredicted`); in the scope
    /// `marked`, when its switch `Predicted` is on, or it was on at the last photo, or turned off
    /// in the window.
    pub(crate) fn followed_now(&self, entity: EntityHandle) -> bool {
        let cells = &self.cells;
        let Ok(location) = cells
            .entities()
            .and_then(|entities| entities.locate(entity))
        else {
            return false;
        };
        match self.rollback.scope {
            RollbackScope::All => {
                self.predicted_archetype(location.archetype) || self.hooks.born.has(entity)
            }
            RollbackScope::Marked => {
                let switch_on = cells.predicted_key.is_some_and(|key| {
                    cells
                        .stores
                        .switch(key, location.archetype, location.row)
                        .unwrap_or(false)
                });
                switch_on || self.marked_followed(index_of(entity))
            }
        }
    }

    /// Whether the index `index` is among the entities the scope `marked` follows besides those
    /// whose switch is on (`RollbackCells::followed`).
    pub(crate) fn marked_followed(&self, index: usize) -> bool {
        self.cells
            .rollback
            .followed
            .try_borrow()
            .is_ok_and(|followed| followed.contains(index))
    }

    /// Whether an archetype carries a type `predicted`: an entity of it is followed in the
    /// scope `all`.
    pub(crate) fn predicted_archetype(&self, archetype: ArchetypeId) -> bool {
        self.cells.archetypes().is_ok_and(|graph| {
            graph.get(archetype).is_ok_and(|archetype| {
                archetype
                    .by_name()
                    .iter()
                    .any(|key| self.rollback.predicted_keys.contains(key.index()))
            })
        })
    }
}
