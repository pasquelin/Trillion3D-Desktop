//! The strict verifier (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md` §3.9, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 6): each list is judged as
//! it leaves on its native queue, against the state of every resource its passes declare, the
//! state reserved at the opening, one writer at a time, never a lock nor an allocation.

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering, fence};

use atomic_refcell::{AtomicRefCell, AtomicRefMut};
use t3dd_base::{ErrorCode, HasErrorCode, RawHandle};
use t3dd_collections::{FastHash, FastMap};
use t3dd_journal::journal;

use crate::backend::submit::{BatchList, DeclaredUse, DeclaredView, DeclaredWait};
use crate::backend::{DeviceBackend, DeviceOptions};
use crate::memory::kinds::DeviceObject;
use crate::model::error::GpuError;
use crate::model::handles::{BufferId, TextureId};
use crate::module::GPU_CHANNEL;
use crate::queue::{QueueMap, QueueRole};
use crate::retire::widen;
use crate::settings::memory::ObjectSizes;
use crate::tape::cut::{AccessMask, Layout, StageMask, SyncCut};
use crate::verify::LastAccess;
use crate::verify::birth::{Births, Facts, Tables, buffer_or_texture};
use crate::verify::entry::{background_entry_places, declared_entry_places};

/// Fixed (format): a free list or a link that names no case.
const NO_CASE: u32 = u32::MAX;
/// Fixed (structure): the size classes of the runs of cases, powers of two up to `u32`.
const CLASSES: usize = 32;

/// A read of a resource on one logical queue since its last write.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Read {
    stages: StageMask,
    accesses: AccessMask,
    value: u64,
}

/// What the verifier holds of a buffer or a texture.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Tracked {
    /// The generation of the handle it was read for; 0 for a slot never seen.
    generation: u32,
    /// The first of its cases of subresources, and their count (none for a buffer, one for a
    /// texture tracked whole).
    first: u32,
    count: u32,
    /// The size class of its run of cases.
    class: u8,
    /// What its creation wrote of it: its levels and layers, its heap and its range.
    facts: Facts,
    /// The moment of its last access, by the clock of the verifier; 0 before any: an object
    /// of a heap accessed after another that overlaps it took its memory last.
    claimed: u64,
    /// Its last write.
    writer: Option<LastAccess>,
    /// Its reads per logical queue since that write.
    readers: [Option<Read>; QueueRole::COUNT],
    /// Whether anything wrote it since its making or a cut `Discard`.
    produced: bool,
}

impl Tracked {
    /// A slot never seen.
    const UNSEEN: Self = Self {
        generation: 0,
        first: NO_CASE,
        count: 0,
        class: 0,
        facts: Facts::NONE,
        claimed: 0,
        writer: None,
        readers: [None; QueueRole::COUNT],
        produced: false,
    };
}

/// A case of a subresource: its layout, or the link of its free run.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct Subresource {
    layout: Layout,
    next: u32,
}

/// What the verifier holds of a node it saw: a buffer or a texture, by its node.
#[derive(Clone, Copy, Debug)]
struct Seen {
    tracked: Tracked,
    /// Its node: what a reset gives back to unseen.
    node: u32,
    /// The one before and the one after it in the list of its heap, by node.
    links: (u32, u32),
}

/// The state of every resource the passes declared, reserved at the opening. A node is the
/// rank of a buffer, or the count of buffers plus the rank of a texture. What the opening writes
/// follows nothing of the capacity (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 15): the places
/// of the nodes are asked of the allocator at zero, and what is held of a node is pushed at its
/// first sight, in room reserved untouched, so that a page is given once a node of it is seen.
#[derive(Debug)]
struct TrackState {
    /// The buffers the device holds: the first node of a texture.
    buffers: u32,
    /// Per node, its place in `seen` plus one; 0 for a node never seen.
    places: Vec<u32>,
    /// What is held of each node seen, in the order of their first sight: room for every node,
    /// never grown.
    seen: Vec<Seen>,
    /// Per heap, by rank, the first node of the objects placed in it the verifier tracks, the
    /// list kept in the order of their offsets.
    heads: Vec<u32>,
    /// The clock of the accesses of placed objects.
    clock: u64,
    cases: Vec<Subresource>,
    free: [u32; CLASSES],
    /// The textures tracked whole, their run not found.
    coarse: u64,
    /// The objects a judgement changed, as they were: their table, their rank, their state.
    undo_objects: Vec<(bool, u32, Tracked)>,
    /// The cases of subresources a judgement changed, as they were.
    undo_cases: Vec<(u32, Subresource)>,
    /// The changes not undone, their log full.
    lost_undo: u64,
}

impl TrackState {
    /// A state that holds nothing: the verifier does not track.
    const EMPTY: Self = Self {
        buffers: 0,
        places: Vec::new(),
        seen: Vec::new(),
        heads: Vec::new(),
        clock: 0,
        cases: Vec::new(),
        free: [NO_CASE; CLASSES],
        coarse: 0,
        undo_objects: Vec::new(),
        undo_cases: Vec::new(),
        lost_undo: 0,
    };

    /// A state of `sizes`, reserved now, every node unseen: off the frame. Nothing written but
    /// the heads of the heaps: the places asked of the allocator at zero, the room of the rest
    /// untouched.
    ///
    /// # Errors
    ///
    /// `gpu.processor_memory_refused` when the allocator refuses a part: nothing kept.
    fn reserved(sizes: &TrackSizes) -> Result<Self, GpuError> {
        let nodes = sizes.buffers.saturating_add(sizes.textures);
        let places = t3dd_alloc::zeroed_u32(nodes)
            .map_err(|refused| memory_refused(STATE, refused.bytes))?
            .into_vec();
        let mut heads = room(STATE, sizes.heaps)?;
        heads.resize(sizes.heaps, NO_CASE);
        Ok(Self {
            buffers: t3dd_base::saturated_u32(sizes.buffers),
            places,
            seen: room(STATE, nodes)?,
            heads,
            cases: room(STATE, sizes.cases)?,
            undo_objects: room(STATE, sizes.undo_objects)?,
            undo_cases: room(STATE, sizes.undo_cases)?,
            ..Self::EMPTY
        })
    }

    /// Every node unseen again, in place, as `reserved` makes it: nothing given back, nothing
    /// reserved, only the places of the nodes seen written. Off the frame: what the lists did
    /// while the verifier did not judge is unknown.
    fn reset(&mut self) {
        let Self { places, seen, .. } = self;
        for seen in seen.drain(..) {
            if let Some(place) = places.get_mut(widen(seen.node)) {
                *place = 0;
            }
        }
        self.heads.fill(NO_CASE);
        self.clock = 0;
        self.cases.clear();
        self.free = [NO_CASE; CLASSES];
        self.coarse = 0;
        self.undo_objects.clear();
        self.undo_cases.clear();
        self.lost_undo = 0;
    }
}

/// What the verifier reserves when it tracks, read once at the opening, whether it tracks then
/// or not: `gpu.validate.tracking` turns it on and off while the device runs.
#[derive(Clone, Copy, Debug)]
struct TrackSizes {
    buffers: usize,
    textures: usize,
    heaps: usize,
    cases: usize,
    /// The changes of objects a list may make: one per access, and one per cut (a `Discard`).
    undo_objects: usize,
    /// The changes of cases a list may make: `undo_cases_per_cut` per cut.
    undo_cases: usize,
    ring: usize,
}

/// The cases of subresources the log keeps per cut of a list, a cut `Layout` changing one case
/// per subresource of its range: the levels of a 2D texture of the longest side `max_side` the
/// device admits (`GpuLimits::max_texture_2d_side`; 32 768 texels, 16 levels). A range of more
/// (an array, a cube) counts the rest in `lost_undo`, never refused; a case is 12 bytes in the
/// log.
fn undo_cases_per_cut(max_side: u32) -> usize {
    widen(
        max_side
            .checked_ilog2()
            .map_or(1, |power| power.saturating_add(1)),
    )
}

/// What a refusal of the memory of the state of the verifier names.
const STATE: &str = "the state of the strict verifier";
/// What a refusal of the memory of the ring of the faults names.
const RING: &str = "the ring of the faults of the strict verifier";

/// The refusal of `bytes` of the processor's memory asked for `what`.
fn memory_refused(what: &'static str, bytes: u64) -> GpuError {
    GpuError::ProcessorMemoryRefused { what, bytes }
}

/// The refusal of room for `len` values of `T`, asked for `what`.
fn room_refused<T>(what: &'static str, len: usize) -> GpuError {
    memory_refused(
        what,
        u64::try_from(len.saturating_mul(size_of::<T>())).unwrap_or(u64::MAX),
    )
}

/// Room for `len` values, reserved of the allocator for `what`, none written.
///
/// # Errors
///
/// `gpu.processor_memory_refused` when the allocator refuses it.
fn room<T>(what: &'static str, len: usize) -> Result<Vec<T>, GpuError> {
    let mut room = Vec::new();
    room.try_reserve_exact(len)
        .map_err(|_| room_refused::<T>(what, len))?;
    Ok(room)
}

#[cfg(test)]
thread_local! {
    /// For the tests: on this thread, the parts of the memory of the verifier reserved before
    /// the next is refused; none, never refused.
    static PARTS_BEFORE_REFUSAL: core::cell::Cell<Option<u32>> =
        const { core::cell::Cell::new(None) };
}

/// For the tests: on this thread, the next reservation of the memory of the verifier, at the
/// opening of a device or at a service point, refused after `parts` of its parts reserved.
#[cfg(test)]
pub(crate) fn refuse_reservation_after(parts: u32) {
    PARTS_BEFORE_REFUSAL.set(Some(parts));
}

/// For the tests: the part `what` refused when `refuse_reservation_after` asks it.
///
/// # Errors
///
/// `gpu.processor_memory_refused`, of no byte, for the part asked.
#[cfg(test)]
fn refused_for_test(what: &'static str) -> Result<(), GpuError> {
    match PARTS_BEFORE_REFUSAL.get() {
        Some(0) => {
            PARTS_BEFORE_REFUSAL.set(None);
            Err(memory_refused(what, 0))
        }
        Some(left) => {
            PARTS_BEFORE_REFUSAL.set(Some(left - 1));
            Ok(())
        }
        None => Ok(()),
    }
}

impl TrackState {
    /// The node of the object at `seat`; `None` for a slot out of its table.
    fn node(&self, seat: Seat) -> Option<u32> {
        let node = if seat.texture {
            self.buffers.checked_add(seat.index)?
        } else if seat.index < self.buffers {
            seat.index
        } else {
            return None;
        };
        (widen(node) < self.places.len()).then_some(node)
    }

    /// The seat of the node `node`: the inverse of `node`.
    fn seat_of_node(&self, node: u32) -> Seat {
        match node.checked_sub(self.buffers) {
            Some(index) => Seat {
                texture: true,
                index,
            },
            None => Seat {
                texture: false,
                index: node,
            },
        }
    }

    /// The place in `seen` of the node `node`; `None` for a node never seen, or none.
    fn place(&self, node: u32) -> Option<usize> {
        let place = self.places.get(widen(node))?.checked_sub(1)?;
        usize::try_from(place).ok()
    }

    /// What is held of the node `node`, seen.
    fn of_node(&self, node: u32) -> Option<&Seen> {
        self.seen.get(self.place(node)?)
    }

    /// What is held of the node `node`, seen, to change.
    fn of_node_mut(&mut self, node: u32) -> Option<&mut Seen> {
        let place = self.place(node)?;
        self.seen.get_mut(place)
    }

    /// What is held of the object at `seat`, seen.
    fn held(&self, seat: Seat) -> Option<&Tracked> {
        Some(&self.of_node(self.node(seat)?)?.tracked)
    }

    /// What is held of the object at `seat`, seen, to change.
    fn held_mut(&mut self, seat: Seat) -> Option<&mut Tracked> {
        let node = self.node(seat)?;
        Some(&mut self.of_node_mut(node)?.tracked)
    }

    /// The node `node` seen for the first time, unseen and out of any list, in the room
    /// reserved: its place. Never an allocation: every node has its room, and is seen once.
    fn first_sight(&mut self, node: u32) -> Option<usize> {
        let place = self.seen.len();
        if place >= self.seen.capacity() {
            return None;
        }
        let slot = self.places.get_mut(widen(node))?;
        *slot = u32::try_from(place.checked_add(1)?).ok()?;
        self.seen.push(Seen {
            tracked: Tracked::UNSEEN,
            node,
            links: (NO_CASE, NO_CASE),
        });
        Some(place)
    }
}

/// A fault the verifier found, kept in its ring.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct VerifyFault {
    /// Its code.
    pub code: ErrorCode,
    /// The pass, by its name.
    pub pass: u32,
    /// The resource.
    pub resource: Option<DeviceObject>,
    /// The logical queue of the last access.
    pub queue: Option<QueueRole>,
    /// How many times it was found.
    pub count: u64,
    /// The rank of its last finding, from the opening.
    pub seen: u64,
}

/// Fixed (structure): the room the table of the ring reserves per place. Twice the places it ever
/// holds, so that a table cleaned of its removed entries is always rehashed where it is, never
/// grown: no allocation once reserved.
const ROOM_PER_PLACE: usize = 2;

/// The fingerprint of a fault: its code, its pass, its resource and the queue of the last access.
type Fingerprint = (ErrorCode, u32, Option<DeviceObject>, Option<QueueRole>);

impl VerifyFault {
    /// Its fingerprint, by which the ring keeps it once.
    fn fingerprint(&self) -> Fingerprint {
        (self.code, self.pass, self.resource, self.queue)
    }
}

/// The ring of the faults, deduplicated by fingerprint: a fault already kept is found by a table
/// of the fingerprints, reserved with the ring, whatever the size of the ring.
#[derive(Debug)]
struct FaultRing {
    faults: Vec<VerifyFault>,
    /// The places of the ring (`gpu.validate.error_ring`), which `faults` may exceed in capacity.
    places: usize,
    /// The rank in `faults` of each fault kept, by its fingerprint.
    index: FastMap<Fingerprint, usize>,
    next: usize,
    found: u64,
    mark: u64,
}

impl FaultRing {
    /// A ring of no place, which keeps no fault; its counts `found` and `mark`.
    fn none((found, mark): (u64, u64)) -> Self {
        Self {
            faults: Vec::new(),
            places: 0,
            index: FastMap::with_hasher(FastHash::default()),
            next: 0,
            found,
            mark,
        }
    }

    /// A ring of `places` faults, reserved now; its counts `found` and `mark`.
    ///
    /// # Errors
    ///
    /// `gpu.processor_memory_refused` when the allocator refuses it.
    fn with_places(places: usize, counts: (u64, u64)) -> Result<Self, GpuError> {
        let rooms = places.saturating_mul(ROOM_PER_PLACE);
        let mut index = FastMap::with_hasher(FastHash::default());
        index
            .try_reserve(rooms)
            .map_err(|_| room_refused::<(Fingerprint, usize)>(RING, rooms))?;
        Ok(Self {
            faults: room(RING, places)?,
            places,
            index,
            ..Self::none(counts)
        })
    }

    /// Keeps `fault`: counted again when its fingerprint is kept, else in a free place or in
    /// place of the oldest. Whether it is new. No allocation: every place reserved.
    fn keep(&mut self, fault: VerifyFault) -> bool {
        self.found += 1;
        let seen = self.found;
        let print = fault.fingerprint();
        if let Some(known) = self
            .index
            .get(&print)
            .and_then(|&rank| self.faults.get_mut(rank))
        {
            known.count += 1;
            known.seen = seen;
            return false;
        }
        if self.places == 0 {
            return true;
        }
        let fault = VerifyFault { seen, ..fault };
        let rank = self.next;
        if self.faults.len() < self.places {
            self.faults.push(fault);
        } else if let Some(place) = self.faults.get_mut(rank) {
            // Its oldest fault leaves the table before its place is taken.
            self.index.remove(&place.fingerprint());
            *place = fault;
        }
        self.index.insert(print, rank);
        self.next = (rank + 1) % self.places;
        true
    }
}

/// What `gpu.validate.status` reads of the verifier.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct VerifyStatus {
    /// Whether the boundary checks the declared accesses (`gpu.validate.declared_accesses`).
    pub declared_accesses: bool,
    /// Whether it judges (`gpu.validate.tracking`).
    pub tracking: bool,
    /// Whether the validation of the API was asked (`gpu.validate.api`).
    pub api: bool,
    /// Whether the validation of the API is in force: asked and absent, the process is to be
    /// launched again with it (`gpu.validate.api_needs_relaunch`).
    pub api_active: bool,
    /// The cases of subresources taken, of those reserved.
    pub cases: u32,
    /// The cases reserved (`gpu.validate.max_subresources`).
    pub capacity: u32,
    /// The textures tracked whole.
    pub coarse: u64,
    /// The faults found since the opening.
    pub found: u64,
    /// The faults found since the last mark (`gpu.validate.clear`).
    pub since_mark: u64,
    /// The changes not undone after a list not sent, their log full.
    pub lost_undo: u64,
    /// Whether the memory of the verifier was refused for what `gpu.validate.tracking` asks:
    /// it stays off, and tries again once the setting is turned off and on again.
    pub refused: bool,
}

/// What `Verifier::turn_on` did.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum TurnOn {
    /// It judges from now.
    On,
    /// A part was held: nothing changed, the next service point tries again.
    Waits,
    /// Its memory was refused, everything given back; `reread`: the queues must be reread, a
    /// judgement refused while the state was held.
    Refused { reread: bool },
}

/// The strict verifier of a device.
#[derive(Debug)]
pub(crate) struct Verifier {
    declared_accesses: bool,
    /// Whether the lists carry a declared entry, fixed at the opening.
    entries: bool,
    /// Whether it judges now: turned on at a service point once its state is reserved, off at
    /// the change of `gpu.validate.tracking`.
    tracking: AtomicBool,
    /// What `gpu.validate.tracking` asks, carried at its change.
    wanted: AtomicBool,
    /// The changes of what `gpu.validate.tracking` asks: the ask a refusal is of.
    asks: AtomicU64,
    /// The ask whose memory was refused, plus one; 0 for none: that ask is not tried again.
    refused_ask: AtomicU64,
    /// Whether its state and the facts of the objects are reserved: written by the service
    /// point alone, and by the opening.
    reserved: AtomicBool,
    /// Whether it said already that it cannot track without declared entries.
    said_no_entries: AtomicBool,
    /// What it reserves when it tracks.
    sizes: TrackSizes,
    api: bool,
    api_active: bool,
    /// The realization does not judge the declared accesses itself: the verifier refuses a cut
    /// missing.
    refuses_missing: bool,
    /// The API has no layouts: the verifier refuses a layout mismatch.
    refuses_layout: bool,
    /// The judgements that found the state taken, in one word: in its low half, those trying
    /// again (`TRYING` each, withdrawn by the thread whose second try succeeds); in its high half,
    /// those refused (`REFUSED` each), whose lists wait behind: whoever gives the state back
    /// rereads the queues and takes the refusals out.
    contended: AtomicU64,
    /// For the tests: the next borrows of the state refused, as many as it says.
    #[cfg(test)]
    refuse_borrows: AtomicU32,
    state: AtomicRefCell<TrackState>,
    /// What `gpu.validate.status` reads of the state, published as each judgement gives it
    /// back: the status never borrows the state, so that it never refuses a judgement.
    published: Published,
    /// The facts of each object, written at its creation.
    births: Births,
    faults: AtomicRefCell<FaultRing>,
    /// The faults found, read without the ring.
    found: AtomicU64,
}

/// Fixed (format): one judgement trying again in `Verifier::contended`, the unit of its low half.
const TRYING: u64 = 1;
/// Fixed (format): one judgement refused in `Verifier::contended`, the unit of its high half.
const REFUSED: u64 = 1 << u32::BITS;

/// The counts of the state `gpu.validate.status` reads, as the last judgement left them.
#[derive(Debug, Default)]
struct Published {
    cases: AtomicU32,
    capacity: AtomicU32,
    coarse: AtomicU64,
    lost_undo: AtomicU64,
}

impl Published {
    /// Publishes the counts of `state`.
    fn publish(&self, state: &TrackState) {
        // Relaxed: counts read for a status, each on its own.
        self.cases.store(
            t3dd_base::saturated_u32(state.cases.len()),
            Ordering::Relaxed,
        );
        self.capacity.store(
            t3dd_base::saturated_u32(state.cases.capacity()),
            Ordering::Relaxed,
        );
        self.coarse.store(state.coarse, Ordering::Relaxed);
        self.lost_undo.store(state.lost_undo, Ordering::Relaxed);
    }
}

impl Verifier {
    /// The verifier of a device opened with `options`, of `sizes`, whose 2D textures have
    /// `max_texture_side` texels at most on a side, on the realization `backend`, which says
    /// whether it judges the declared accesses itself, whether its API has layouts and whether
    /// the validation of its API is in force: nothing reserved when `gpu.validate.tracking` is
    /// off. Its memory refused, the device opens with the verifier off, as a service point
    /// leaves it (`turn_on`).
    ///
    /// # Errors
    ///
    /// `gpu.setting_out_of_range` for a size of the verifier outside its range.
    pub(crate) fn new(
        options: &DeviceOptions,
        sizes: &ObjectSizes,
        max_texture_side: u32,
        backend: &dyn DeviceBackend,
    ) -> Result<Self, GpuError> {
        let validate = &options.validate;
        let api_active = backend.api_validation();
        say_at_opening(validate.declared_accesses, validate.api, api_active);
        let tracking = validate.tracking;
        // The largest entry a list judged carries: that of an image, or of a background
        // submission (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 6).
        let (image, background) = (
            declared_entry_places(options)?,
            background_entry_places(options)?,
        );
        let (uses, cuts) = (
            image.uses.max(background.uses),
            image.cuts.max(background.cuts),
        );
        let track = TrackSizes {
            buffers: widen(sizes.max_buffers),
            textures: widen(sizes.max_textures),
            heaps: widen(sizes.max_heaps),
            cases: widen(validate.max_subresources()?),
            undo_objects: uses.saturating_add(cuts),
            undo_cases: cuts.saturating_mul(undo_cases_per_cut(max_texture_side)),
            ring: widen(validate.error_ring()?),
        };
        let verifier = Self {
            declared_accesses: validate.declared_accesses,
            entries: validate.declares(),
            tracking: AtomicBool::new(false),
            wanted: AtomicBool::new(tracking),
            asks: AtomicU64::new(0),
            refused_ask: AtomicU64::new(0),
            reserved: AtomicBool::new(false),
            said_no_entries: AtomicBool::new(false),
            sizes: track,
            api: validate.api,
            api_active,
            refuses_missing: !backend.judges_declared_accesses(),
            refuses_layout: !backend.has_layouts(),
            contended: AtomicU64::new(0),
            #[cfg(test)]
            refuse_borrows: AtomicU32::new(0),
            published: Published::default(),
            state: AtomicRefCell::new(TrackState::EMPTY),
            births: Births::none(),
            faults: AtomicRefCell::new(FaultRing::none((0, 0))),
            found: AtomicU64::new(0),
        };
        if tracking {
            // Nothing else holds a part yet: on, or off on a refusal said by `turn_on`.
            verifier.turn_on(0);
        }
        Ok(verifier)
    }

    /// Whether the lists carry a declared entry: the check of the boundary or the verifier asked
    /// at the opening, which reserved them.
    pub(crate) fn declares(&self) -> bool {
        self.entries
    }

    /// Whether it judges now.
    pub(crate) fn tracks(&self) -> bool {
        // Acquire: a judgement that reads it on reads the state the service point reserved.
        self.tracking.load(Ordering::Acquire)
    }

    /// Carries a change of `gpu.validate.tracking`: taken at the next service point
    /// (`serve`), off the frame. Turned off, it stops judging now.
    pub(crate) fn want_tracking(&self, wanted: bool) {
        // The same wish carried again (another field of `gpu.validate` changed, or every field
        // told at the installation of the module) is no new ask: a refused reservation is not
        // asked again for it.
        if self.wanted.swap(wanted, Ordering::Relaxed) == wanted {
            return;
        }
        // Release: a service point that reads this ask (acquire) reads the wish above.
        self.asks.fetch_add(1, Ordering::Release);
        if !wanted {
            self.tracking.store(false, Ordering::Release);
        }
    }

    /// At a service point, off the frame: turns the verifier on as `gpu.validate.tracking`
    /// asks, its state and the facts of the objects reserved first, every object unseen (what
    /// it did not see is unknown, never refused); or gives them back once it is off and no
    /// judgement holds them. The ring of the faults is kept either way: `gpu.validate.status`
    /// still says what was found. Three loads when nothing changed.
    ///
    /// Whether the queues must be reread (`GpuDevice::reread_every_queue`): a judgement was
    /// refused while the state it gave back was held, and nobody else would read its mark, the
    /// verifier no longer reserved for `take_contended`.
    #[must_use]
    pub(crate) fn serve(&self) -> bool {
        // Read before the wish: a change carried after it is another ask, never taken for this
        // one when this one is refused.
        let ask = self.asks.load(Ordering::Acquire);
        let wanted = self.wanted.load(Ordering::Relaxed);
        let reserved = self.reserved.load(Ordering::Relaxed);
        let tracking = self.tracking.load(Ordering::Relaxed);
        if wanted == reserved && wanted == tracking {
            return false;
        }
        if !wanted {
            // Off, even when a service point turned it on after the change was carried.
            self.tracking.store(false, Ordering::Release);
            // A judgement in flight keeps the state: given back at a later service point.
            {
                let Ok(mut state) = self.state.try_borrow_mut() else {
                    return false;
                };
                let Some(mut facts) = self.births.hold() else {
                    return false;
                };
                self.give_back(&mut state, &mut facts);
            }
            journal!(
                info,
                GPU_CHANNEL,
                "the strict verifier is off: its state given back"
            );
            // The state given back above, the marks read after: `take_contended` reads them no
            // more, the verifier no longer reserved.
            return self.take_marks();
        }
        if !self.entries {
            if !self.said_no_entries.swap(true, Ordering::Relaxed) {
                journal!(
                    warn,
                    GPU_CHANNEL,
                    "gpu.validate.tracking asked while the lists carry no declared entry (gpu.validate.declared_accesses off at the opening): the verifier judges from the next opening of the device"
                );
            }
            return false;
        }
        // Refused for this ask: tried again once the setting is turned off and on again, never
        // at each service point.
        if self.refused_for(ask) {
            return false;
        }
        match self.turn_on(ask) {
            TurnOn::On => {
                journal!(
                    info,
                    GPU_CHANNEL,
                    "the strict verifier judges from now: an object it did not see made is unknown to it"
                );
                false
            }
            TurnOn::Waits => false,
            TurnOn::Refused { reread } => reread,
        }
    }

    /// Gives back the state and the facts of the objects, both held: the verifier no longer
    /// reserved, its status published empty. Off the frame.
    fn give_back(&self, state: &mut TrackState, facts: &mut Tables) {
        *facts = Tables::default();
        *state = TrackState::EMPTY;
        self.published.publish(state);
        self.reserved.store(false, Ordering::Relaxed);
    }

    /// Whether the memory of the verifier was refused for the ask `ask` of
    /// `gpu.validate.tracking`.
    fn refused_for(&self, ask: u64) -> bool {
        self.refused_ask.load(Ordering::Relaxed) == ask.wrapping_add(1)
    }

    /// Turns the verifier on for the ask `ask` of `gpu.validate.tracking`: its state, the facts of
    /// the objects and its ring reserved, every object unseen (what it did not see is unknown,
    /// never refused). Off the frame, the verifier off. Every part taken first, then the facts
    /// held before given back, then the memory asked, so that no two reservations are held at
    /// once. Whether it is on: `false`, nothing changed, while a part is held (a judgement still
    /// in flight, a status reading the ring, a creation writing facts), and the next service
    /// point tries again; or when its memory is refused: everything it held given back but the
    /// faults its ring kept, said in the journal and by `gpu.validate.status`, and not tried
    /// again before `gpu.validate.tracking` is turned off and on again. A verifier reserved
    /// before gives back its state as the service point that turns it off does: the marks of the
    /// judgements refused while `turn_on` held the state are read then, the borrows released,
    /// since `take_contended` reads them no more.
    fn turn_on(&self, ask: u64) -> TurnOn {
        let reserved = self.reserved.load(Ordering::Relaxed);
        {
            let Ok(mut state) = self.state.try_borrow_mut() else {
                return TurnOn::Waits;
            };
            let Ok(mut ring) = self.faults.try_borrow_mut() else {
                return TurnOn::Waits;
            };
            let Some(mut facts) = self.births.hold() else {
                return TurnOn::Waits;
            };
            // The facts written before are dropped: an object made before it is on is unknown,
            // its layouts changed meanwhile by lists it did not judge.
            *facts = Tables::default();
            match self.reserve_parts(reserved, &ring) {
                Ok((fresh, tables, fresh_ring)) => {
                    *facts = tables;
                    // Turned on again, every object unseen whatever was reserved: the lists that
                    // ran while it did not judge changed what it held.
                    match fresh {
                        Some(fresh) => *state = fresh,
                        None => state.reset(),
                    }
                    if let Some(fresh_ring) = fresh_ring {
                        *ring = fresh_ring;
                    }
                    self.published.publish(&state);
                    self.reserved.store(true, Ordering::Relaxed);
                }
                Err(error) => {
                    self.give_back(&mut state, &mut facts);
                    self.refused_ask
                        .store(ask.wrapping_add(1), Ordering::Relaxed);
                    journal!(
                        warn,
                        GPU_CHANNEL,
                        "the strict verifier stays off, its memory refused ({}): turn gpu.validate.tracking off and on again to try again",
                        error.code().as_str()
                    );
                }
            }
        }
        if !self.reserved.load(Ordering::Relaxed) {
            // Refused, the state given back above and its borrow released: the marks read
            // after, as when it is turned off; none to read for a verifier never reserved.
            return TurnOn::Refused {
                reread: reserved && self.take_marks(),
            };
        }
        // Release: a judgement that reads it on reads the state reserved above.
        self.tracking.store(true, Ordering::Release);
        TurnOn::On
    }

    /// The parts `turn_on` puts in place, reserved, nothing changed yet: the state when none is
    /// reserved (`reserved` false), the facts of the objects, and the ring when `ring` has no
    /// place (the faults kept before, none: the counts go on).
    ///
    /// # Errors
    ///
    /// `gpu.processor_memory_refused` when the allocator refuses a part: what was reserved is
    /// given back.
    fn reserve_parts(
        &self,
        reserved: bool,
        ring: &FaultRing,
    ) -> Result<(Option<TrackState>, Tables, Option<FaultRing>), GpuError> {
        let state = if reserved {
            None
        } else {
            #[cfg(test)]
            refused_for_test(STATE)?;
            Some(TrackState::reserved(&self.sizes)?)
        };
        #[cfg(test)]
        refused_for_test(crate::verify::birth::FACTS)?;
        let tables = Tables::of(self.sizes.buffers, self.sizes.textures)?;
        let ring = if ring.places == 0 {
            #[cfg(test)]
            refused_for_test(RING)?;
            Some(FaultRing::with_places(
                self.sizes.ring,
                (ring.found, ring.mark),
            )?)
        } else {
            None
        };
        Ok((state, tables, ring))
    }

    /// Says that the pass `pass` declares `object`, destroyed already (`gpu.retired_still_declared`).
    pub(crate) fn retired(&self, pass: u32, object: DeviceObject) {
        if self.tracks() {
            self.say(&GpuError::RetiredStillDeclared {
                pass,
                resource: object,
            });
        }
    }

    /// Takes the state and judges `list`, about to leave on a native queue: `None` when there is
    /// nothing to judge. The judgement held is given back by `Judged::sent` once the list is
    /// sent, or undone as it drops.
    ///
    /// # Errors
    ///
    /// `gpu.queue_busy` when another queue holds the state (the list is deposited behind, and
    /// whoever gives the state back rereads the queues); `gpu.cut_missing` where the realization
    /// does not judge it, `gpu.layout_mismatch` where the API has no layouts: the list is not
    /// sent, the state as it was.
    pub(crate) fn judge<'v>(
        &'v self,
        queues: &QueueMap,
        list: &BatchList,
    ) -> Result<Option<Judged<'v>>, GpuError> {
        let view = list.declared();
        if view.is_empty() || !self.tracks() {
            return Ok(None);
        }
        let state = match self.borrow_state() {
            Some(state) => state,
            None => {
                // The mark, then a second try behind a full fence: whoever gives the state
                // back passes its own fence before it reads the mark (`take_contended`), so of
                // the two one sees the other: either the second try finds the state free, or
                // the giver reads the mark and rereads the queues. A store followed by a load
                // of another place needs both fences (a store-load barrier). Only judgements
                // take the state: the status reads what they publish.
                self.contended.fetch_add(TRYING, Ordering::Relaxed);
                fence(Ordering::SeqCst);
                match self.borrow_state() {
                    Some(state) => {
                        // Its own mark withdrawn, never another's: no reread for it.
                        self.contended.fetch_sub(TRYING, Ordering::Relaxed);
                        state
                    }
                    None => {
                        // Its mark turned into a refusal, in one change of the word.
                        self.contended
                            .fetch_add(REFUSED - TRYING, Ordering::Relaxed);
                        return Err(GpuError::QueueBusy);
                    }
                }
            }
        };
        let mut judged = Judged {
            verifier: self,
            state,
            sent: false,
        };
        if let Err(error) = judged.replay(queues, view) {
            // The state given back first, its changes undone: the fault said outside of it.
            drop(judged);
            self.say(&error);
            return Err(error);
        }
        Ok(Some(judged))
    }

    /// Writes the facts of `object`, just made by the calling thread (`create_buffer`,
    /// `create_texture`): what the verifier reads at its first sight of it, without the lock of
    /// the table of the objects (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 3). Nothing when it does
    /// not track, `facts` not read.
    pub(crate) fn born(&self, object: DeviceObject, facts: impl FnOnce() -> Facts) {
        self.births.write(object, facts);
    }

    /// The state, when no other queue holds it.
    fn borrow_state(&self) -> Option<AtomicRefMut<'_, TrackState>> {
        #[cfg(test)]
        if self
            .refuse_borrows
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |left| {
                left.checked_sub(1)
            })
            .is_ok()
        {
            return None;
        }
        self.state.try_borrow_mut().ok()
    }

    /// For the tests: the layout of the first level of `texture`, seen in a list judged.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub(crate) fn layout_of(&self, texture: TextureId) -> Option<Layout> {
        // A judgement of another thread holds it for the time of a send.
        let state = loop {
            if let Ok(state) = self.state.try_borrow() {
                break state;
            }
            std::thread::yield_now();
        };
        let raw = texture.raw();
        let tracked = state.held(Seat {
            texture: true,
            index: raw.index(),
        })?;
        (tracked.generation == raw.generation().get())
            .then(|| state.cases.get(widen(tracked.first)))
            .flatten()
            .map(|case| case.layout)
    }

    /// Whether the queues must be reread: called by whoever gave the state back, after it did.
    /// `true` when a judgement was refused while the state was taken, and also when one that
    /// found it taken is still trying again (it may be refused yet). Only the refusals are taken
    /// out; the marks of the judgements still trying stay, each withdrawn by its own judgement.
    /// `false` when the verifier does not track.
    pub(crate) fn take_contended(&self) -> bool {
        // Not reserved, the service point that gave the state back read the marks (`serve`).
        if !self.reserved.load(Ordering::Relaxed) {
            return false;
        }
        self.take_marks()
    }

    /// Reads the marks of the judgements that found the state taken, after the state was given
    /// back: whether the queues must be reread. The refusals taken out, never a mark of a
    /// judgement still trying: it withdraws its own, and a word cleared whole would let it wrap.
    fn take_marks(&self) -> bool {
        // The other half of the handshake of `judge`: the state given back (a release of the
        // borrow), then a full fence, then the mark read.
        fence(Ordering::SeqCst);
        // A read first: the line shared by every submitting thread is written only when a
        // judgement found the state taken.
        let word = self.contended.load(Ordering::Relaxed);
        if word == 0 {
            return false;
        }
        if word >= REFUSED {
            // The refusals taken out, all served by one reread; the judgements still trying
            // keep their marks.
            self.contended.fetch_and(REFUSED - 1, Ordering::Relaxed);
        }
        // A judgement still trying may be refused yet: reread for it all the same.
        true
    }

    /// For the tests: the next `count` borrows of the state are refused.
    #[cfg(test)]
    pub(crate) fn refuse_borrows(&self, count: u32) {
        self.refuse_borrows.store(count, Ordering::Relaxed);
    }

    /// Keeps the fault `error` in the ring, said once per fingerprint in the journal.
    fn say(&self, error: &GpuError) {
        let (pass, resource, queue) = fingerprint(error);
        let fault = VerifyFault {
            code: error.code(),
            pass,
            resource,
            queue,
            count: 1,
            seen: 0,
        };
        self.found.fetch_add(1, Ordering::Relaxed);
        // Read by a command at this instant: counted and said, not kept.
        let new = self
            .faults
            .try_borrow_mut()
            .map_or(true, |mut ring| ring.keep(fault));
        if !new {
            return;
        }
        journal!(
            warn,
            GPU_CHANNEL,
            "{}: the pass {} breaks the order of its declared accesses",
            fault.code,
            fault.pass
        );
    }

    /// What `gpu.validate.status` says, and the faults of the ring found since the opening
    /// (`from_start`) or since the last mark, given to `each`. The four counts of the state
    /// (cases, capacity, textures tracked whole, changes not noted) are read one by one, as the
    /// judgements published them: two judgements may mix in one status, which is only shown.
    ///
    /// # Errors
    ///
    /// `gpu.queue_busy` when a judgement holds the ring at this instant: the caller asks again.
    pub(crate) fn status(
        &self,
        from_start: bool,
        each: &mut dyn FnMut(&VerifyFault),
    ) -> Result<VerifyStatus, GpuError> {
        let ring = self.faults.try_borrow().map_err(|_| GpuError::QueueBusy)?;
        for fault in ring
            .faults
            .iter()
            .filter(|fault| from_start || fault.seen > ring.mark)
        {
            each(fault);
        }
        let mut status = VerifyStatus {
            declared_accesses: self.declared_accesses,
            tracking: self.tracks(),
            api: self.api,
            api_active: self.api_active,
            found: self.found.load(Ordering::Relaxed),
            since_mark: ring.found.saturating_sub(ring.mark),
            refused: self.refused_for(self.asks.load(Ordering::Relaxed)),
            ..VerifyStatus::default()
        };
        drop(ring);
        // What the last judgement published: the state is never borrowed here.
        let published = &self.published;
        status.cases = published.cases.load(Ordering::Relaxed);
        status.capacity = published.capacity.load(Ordering::Relaxed);
        status.coarse = published.coarse.load(Ordering::Relaxed);
        status.lost_undo = published.lost_undo.load(Ordering::Relaxed);
        Ok(status)
    }

    /// What `gpu.status` says of the check of the declared accesses: `on`, or `off`. Fixed at the
    /// opening.
    pub(crate) fn declared_access_text(&self) -> &'static str {
        if self.declared_accesses { "on" } else { "off" }
    }

    /// What `gpu.status` says of the validation of the API: `off` when not asked, `on` when in
    /// force, `needs_relaunch` when asked and not in force. Fixed at the opening, read without
    /// the ring.
    pub(crate) fn api_validation_text(&self) -> &'static str {
        match (self.api, self.api_active) {
            (false, _) => "off",
            (true, true) => "on",
            (true, false) => "needs_relaunch",
        }
    }

    /// Marks the faults found so far: the count of those under the mark.
    ///
    /// # Errors
    ///
    /// `gpu.queue_busy` as for `status`.
    pub(crate) fn clear(&self) -> Result<u64, GpuError> {
        let mut ring = self
            .faults
            .try_borrow_mut()
            .map_err(|_| GpuError::QueueBusy)?;
        let under = ring.found.saturating_sub(ring.mark);
        ring.mark = ring.found;
        Ok(under)
    }
}

/// What the opening of a device says of its checks, once: the check of the declared accesses
/// turned off (`gpu.validate.declared_accesses_off`), an exception of the project; the validation
/// of the API asked and not in force (`gpu.validate.api_needs_relaunch`), which takes a new
/// launch of the process with it.
fn say_at_opening(declared_accesses: bool, api: bool, api_active: bool) {
    if !declared_accesses {
        journal!(
            warn,
            GPU_CHANNEL,
            "gpu.validate.declared_accesses_off: the check of the declared accesses is off; a missing cut is no longer refused; turn {} on",
            crate::GpuValidateSettings::DECLARED_ACCESSES_NAME
        );
    }
    if api && !api_active {
        journal!(
            warn,
            GPU_CHANNEL,
            "gpu.validate.api_needs_relaunch: {} asks the validation of the API, which is not in force; launch the process again with it (under Metal, MTL_DEBUG_LAYER=1)",
            crate::GpuValidateSettings::API_NAME
        );
    }
}

/// The pass, the resource and the queue a fault names.
fn fingerprint(error: &GpuError) -> (u32, Option<DeviceObject>, Option<QueueRole>) {
    match *error {
        GpuError::CutMissing { pass, last, .. } => (pass, None, Some(last.queue)),
        GpuError::LayoutMismatch { pass, texture } => {
            (pass, Some(DeviceObject::Texture(texture)), None)
        }
        GpuError::AliasStillLive { pass, resource, .. }
        | GpuError::ReadBeforeWritten { pass, resource }
        | GpuError::RetiredStillDeclared { pass, resource } => (pass, Some(resource), None),
        GpuError::HandoffMissing {
            pass,
            resource,
            from,
            ..
        } => (pass, Some(resource), Some(from)),
        _ => (0, None, None),
    }
}

/// A judgement held: the state taken, the changes of the list made with values pending.
#[derive(Debug)]
pub(crate) struct Judged<'v> {
    verifier: &'v Verifier,
    state: AtomicRefMut<'v, TrackState>,
    sent: bool,
}

impl Judged<'_> {
    /// The list was sent and received `value`: its accesses take it, the state is given back.
    pub(crate) fn sent(mut self, value: u64) {
        let state = &mut *self.state;
        for change in 0..state.undo_objects.len() {
            let Some(&(texture, index, _)) = state.undo_objects.get(change) else {
                break;
            };
            if let Some(tracked) = state.held_mut(Seat { texture, index }) {
                if let Some(writer) = tracked.writer.as_mut()
                    && writer.value == LastAccess::PENDING
                {
                    writer.value = value;
                }
                for read in tracked.readers.iter_mut().flatten() {
                    if read.value == LastAccess::PENDING {
                        read.value = value;
                    }
                }
            }
        }
        state.undo_objects.clear();
        state.undo_cases.clear();
        self.sent = true;
    }

    /// Replays the passes of `view`, each access against the state before its pass.
    fn replay(&mut self, queues: &QueueMap, view: DeclaredView<'_>) -> Result<(), GpuError> {
        for (pass, uses, cuts, changes) in view.each_pass() {
            self.change_textures(pass.pass, cuts)?;
            // Its cuts read once for the pass, every access judged against what they join.
            let border = Border::of(queues, view.waits, cuts, (pass.pass, pass.queue));
            for (rank, used) in (0_u32..).zip(uses) {
                self.judge_use(&border, rank, used)?;
            }
            for used in uses {
                self.apply(pass.queue, used);
            }
            // What the pass leaves its textures in, after its accesses: what the next one finds.
            self.change_textures(pass.pass, changes)?;
        }
        Ok(())
    }

    /// Replays the cuts of `cuts`, of the pass `pass`, that change what a texture holds.
    fn change_textures(&mut self, pass: u32, cuts: &[SyncCut]) -> Result<(), GpuError> {
        for cut in cuts {
            match *cut {
                SyncCut::Layout {
                    texture,
                    range,
                    from,
                    to,
                } => self.change_layout(pass, texture, range, (from, to))?,
                SyncCut::Discard { texture } => {
                    if let Some(seat) = self.seat(DeviceObject::Texture(texture)) {
                        self.change(seat, |tracked| tracked.produced = false);
                    }
                }
                SyncCut::Stages { .. } | SyncCut::Alias { .. } | SyncCut::Handoff { .. } => {}
            }
        }
        Ok(())
    }

    /// Judges the access `used`, of rank `rank` in the pass of `border`, against the state
    /// before its pass, its border cuts and the waits of the list: the object read once, in
    /// place.
    fn judge_use(
        &mut self,
        border: &Border<'_>,
        rank: u32,
        used: &DeclaredUse,
    ) -> Result<(), GpuError> {
        let (pass, queue) = (border.pass, border.queue);
        let Some(tracked) = self.seat(used.object).and_then(|seat| self.held(seat)) else {
            return Ok(());
        };
        let verifier = self.verifier;
        if !border.names(|cut| matches!(cut, SyncCut::Alias { after, .. } if *after == used.object))
            && let Some(other) = self.alias_live(used.object, tracked)
        {
            verifier.say(&GpuError::AliasStillLive {
                pass,
                resource: used.object,
                other,
            });
        }
        if !used.writes && !tracked.produced {
            verifier.say(&GpuError::ReadBeforeWritten {
                pass,
                resource: used.object,
            });
        }
        if let Some(writer) = tracked.writer
            && writer.queue != queue
            && !border.names(|cut| {
                matches!(cut, SyncCut::Handoff { object, to, .. }
                    if *object == used.object && *to == queue)
            })
        {
            verifier.say(&GpuError::HandoffMissing {
                pass,
                resource: used.object,
                from: writer.queue,
                to: queue,
            });
        }
        if !verifier.refuses_missing {
            return Ok(());
        }
        if let Some(writer) = tracked.writer
            && !border.orders(used, &writer)
        {
            return Err(GpuError::CutMissing {
                pass,
                access: rank,
                last: writer,
            });
        }
        if used.writes {
            for (role, read) in QueueRole::ALL.into_iter().zip(tracked.readers) {
                let Some(read) = read else {
                    continue;
                };
                let last = LastAccess {
                    queue: role,
                    value: read.value,
                    stages: read.stages,
                    access: read.accesses,
                    write: false,
                };
                if !border.orders(used, &last) {
                    return Err(GpuError::CutMissing {
                        pass,
                        access: rank,
                        last,
                    });
                }
            }
        }
        Ok(())
    }

    /// Writes the access `used` of a pass on `queue` into the state, its value pending.
    fn apply(&mut self, queue: QueueRole, used: &DeclaredUse) {
        let Some(seat) = self.seat(used.object) else {
            return;
        };
        let placed = self
            .held(seat)
            .is_some_and(|tracked| tracked.facts.placed.is_some());
        // The clock is never undone: a moment skipped orders nothing differently.
        let claimed = if placed {
            self.state.clock += 1;
            self.state.clock
        } else {
            0
        };
        self.change(seat, |tracked| {
            tracked.claimed = claimed;
            if used.writes {
                tracked.writer = Some(LastAccess {
                    queue,
                    value: LastAccess::PENDING,
                    stages: used.stages,
                    access: used.accesses,
                    write: true,
                });
                tracked.readers = [None; QueueRole::COUNT];
                tracked.produced = true;
            } else if let Some(read) = tracked.readers.get_mut(queue.rank()) {
                let (stages, accesses) = read.map_or((StageMask::NONE, AccessMask::NONE), |read| {
                    (read.stages, read.accesses)
                });
                *read = Some(Read {
                    stages: stages.with(used.stages),
                    accesses: accesses.with(used.accesses),
                    value: LastAccess::PENDING,
                });
            }
        });
    }

    /// Changes the layout of the subresources of `range` of `texture` from `from` to `to`.
    fn change_layout(
        &mut self,
        pass: u32,
        texture: crate::model::handles::TextureId,
        range: crate::tape::cut::SubresourceRange,
        (from, to): (Layout, Layout),
    ) -> Result<(), GpuError> {
        let Some(seat) = self.seat(DeviceObject::Texture(texture)) else {
            return Ok(());
        };
        let Some(&Tracked {
            first,
            count,
            facts: Facts { mips, layers, .. },
            ..
        }) = self.held(seat)
        else {
            return Ok(());
        };
        if first == NO_CASE {
            return Ok(());
        }
        // A texture tracked whole: its layouts per subresource are not judged.
        let whole = count == 1 && mips.saturating_mul(layers) > 1;
        let mip_range = range.first_mip..range.first_mip.saturating_add(range.mips).min(mips);
        for mip in mip_range {
            let layer_range =
                range.first_layer..range.first_layer.saturating_add(range.layers).min(layers);
            for layer in layer_range {
                let case = if whole {
                    first
                } else {
                    first.saturating_add(mip.saturating_mul(layers).saturating_add(layer))
                };
                let Some(before) = self.state.cases.get(widen(case)).copied() else {
                    continue;
                };
                if !whole && from != Layout::Undefined && before.layout != from {
                    let error = GpuError::LayoutMismatch { pass, texture };
                    if self.verifier.refuses_layout {
                        return Err(error);
                    }
                    self.verifier.say(&error);
                }
                let state = &mut *self.state;
                log(&mut state.undo_cases, &mut state.lost_undo, (case, before));
                if let Some(subresource) = self.state.cases.get_mut(widen(case)) {
                    subresource.layout = to;
                }
            }
        }
        Ok(())
    }

    /// Where the verifier holds `object`: read again from the facts its creation wrote when its
    /// slot holds another generation, its cases taken then. Its generation compared in place;
    /// only its run and its heap copied, when it changes. `None` for neither a buffer nor a
    /// texture, a slot out of the table, or an object gone.
    fn seat(&mut self, object: DeviceObject) -> Option<Seat> {
        let (texture, raw) = buffer_or_texture(object)?;
        let seat = Seat {
            texture,
            index: raw.index(),
        };
        let generation = raw.generation().get();
        let node = self.state.node(seat)?;
        let known = match self
            .state
            .place(node)
            .and_then(|place| Some((place, &self.state.seen.get(place)?.tracked)))
        {
            Some((_, tracked)) if tracked.generation == generation => return Some(seat),
            Some((place, tracked)) => {
                Some((place, tracked.first, tracked.class, tracked.facts.placed))
            }
            None => None,
        };
        // Read once per generation of its slot, from the facts its creation wrote, without a
        // lock (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 3); an object gone is not tracked.
        let facts = self.verifier.births.read(object)?;
        let place = match known {
            Some((place, first, class, placed)) => {
                self.free_run(first, class);
                if let Some((heap, ..)) = placed {
                    self.unlink(heap, node);
                }
                place
            }
            // Never seen: nothing held to give back.
            None => self.state.first_sight(node)?,
        };
        let mut fresh = Tracked {
            generation,
            facts: Facts {
                mips: facts.mips.max(1),
                layers: facts.layers.max(1),
                placed: facts.placed,
            },
            ..Tracked::UNSEEN
        };
        if texture {
            self.take_run(&mut fresh);
        }
        self.state.seen.get_mut(place)?.tracked = fresh;
        if let Some((heap, offset, _)) = facts.placed {
            self.link(heap, node, offset);
        }
        Some(seat)
    }

    /// What the verifier holds at `seat`, read in place.
    fn held(&self, seat: Seat) -> Option<&Tracked> {
        self.state.held(seat)
    }

    /// Changes what the verifier holds at `seat` by `change`, its state before noted for the
    /// undoing.
    fn change(&mut self, seat: Seat, change: impl FnOnce(&mut Tracked)) {
        let Some(before) = self.held(seat).copied() else {
            return;
        };
        let state = &mut *self.state;
        log(
            &mut state.undo_objects,
            &mut state.lost_undo,
            (seat.texture, seat.index, before),
        );
        if let Some(tracked) = self.state.held_mut(seat) {
            change(tracked);
        }
    }

    /// What the verifier holds of the node `node`, read in place, and the object it names.
    fn of_node(&self, node: u32) -> Option<(DeviceObject, &Tracked)> {
        let seat = self.state.seat_of_node(node);
        let tracked = &self.state.of_node(node)?.tracked;
        let raw = RawHandle::new(seat.index, NonZeroU32::new(tracked.generation)?);
        let object = if seat.texture {
            DeviceObject::Texture(TextureId::from_raw(raw))
        } else {
            DeviceObject::Buffer(BufferId::from_raw(raw))
        };
        Some((object, tracked))
    }

    /// The offset in its heap of the object of the node `node`, read in place, no object named;
    /// the end of the heap for none.
    fn offset_of(&self, node: u32) -> u64 {
        self.state
            .of_node(node)
            .and_then(|seen| seen.tracked.facts.placed)
            .map_or(u64::MAX, |(_, offset, _)| offset)
    }

    /// Puts `node`, placed at `offset`, in the list of the heap `heap`, at its place in the
    /// order of the offsets: the list walked once, at the first sight of the object.
    fn link(&mut self, heap: u32, node: u32, offset: u64) {
        let Some(&head) = self.state.heads.get(widen(heap)) else {
            return;
        };
        let (mut before, mut after) = (NO_CASE, head);
        while after != NO_CASE && self.offset_of(after) < offset {
            before = after;
            after = self
                .state
                .of_node(after)
                .map_or(NO_CASE, |seen| seen.links.1);
        }
        let state = &mut *self.state;
        if let Some(seen) = state.of_node_mut(node) {
            seen.links = (before, after);
        }
        if let Some(seen) = state.of_node_mut(after) {
            seen.links.0 = node;
        }
        if let Some(seen) = state.of_node_mut(before) {
            seen.links.1 = node;
        } else if let Some(head) = state.heads.get_mut(widen(heap)) {
            *head = node;
        }
    }

    /// Takes `node` out of the list of the heap `heap`.
    fn unlink(&mut self, heap: u32, node: u32) {
        let state = &mut *self.state;
        let Some((before, after)) = state.of_node(node).map(|seen| seen.links) else {
            return;
        };
        if let Some(seen) = state.of_node_mut(before) {
            seen.links.1 = after;
        } else if let Some(head) = state.heads.get_mut(widen(heap))
            && *head == node
        {
            *head = after;
        }
        if let Some(seen) = state.of_node_mut(after) {
            seen.links.0 = before;
        }
        if let Some(seen) = state.of_node_mut(node) {
            seen.links = (NO_CASE, NO_CASE);
        }
    }

    /// Another object of the heap of `tracked`, `object`, that overlaps its range and took its
    /// memory after its last access (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4). The list of the heap is kept in the
    /// order of the offsets: the walk stops at the first object that begins past the end of the
    /// range. `None` for an object not placed, or alone.
    fn alias_live(&self, object: DeviceObject, tracked: &Tracked) -> Option<DeviceObject> {
        let (heap, offset, bytes) = tracked.facts.placed?;
        let end = offset.saturating_add(bytes);
        let mut node = self.state.heads.get(widen(heap)).copied()?;
        while node != NO_CASE {
            let (other, held) = self.of_node(node)?;
            let (_, other_offset, other_bytes) = held.facts.placed?;
            if other_offset >= end {
                return None;
            }
            if other != object
                && held.claimed > tracked.claimed
                && offset < other_offset.saturating_add(other_bytes)
            {
                return Some(other);
            }
            node = self
                .state
                .of_node(node)
                .map_or(NO_CASE, |seen| seen.links.1);
        }
        None
    }

    /// Takes the run of cases of `tracked`, a texture: one per level and layer, from the free
    /// list of its class or the end of the reserve; else one case, the texture tracked whole;
    /// else none.
    fn take_run(&mut self, tracked: &mut Tracked) {
        let wanted = tracked.facts.mips.saturating_mul(tracked.facts.layers);
        for (count, coarse) in [(wanted, false), (1, true)] {
            let class = count.next_power_of_two();
            let rank = class.trailing_zeros();
            let state = &mut *self.state;
            let Some(head) = state.free.get_mut(widen(rank)) else {
                continue;
            };
            let first = if *head == NO_CASE {
                let first = state.cases.len();
                if first.saturating_add(widen(class)) > state.cases.capacity() {
                    continue;
                }
                for _ in 0..class {
                    state.cases.push(Subresource {
                        layout: Layout::Undefined,
                        next: NO_CASE,
                    });
                }
                u32::try_from(first).unwrap_or(NO_CASE)
            } else {
                let first = *head;
                *head = state
                    .cases
                    .get(widen(first))
                    .map_or(NO_CASE, |case| case.next);
                for case in state.cases.iter_mut().skip(widen(first)).take(widen(class)) {
                    *case = Subresource {
                        layout: Layout::Undefined,
                        next: NO_CASE,
                    };
                }
                first
            };
            tracked.first = first;
            tracked.count = count;
            tracked.class = u8::try_from(rank).unwrap_or(u8::MAX);
            if coarse && wanted > 1 {
                state.coarse += 1;
            }
            return;
        }
    }

    /// Gives the run of cases from `first`, of the size class `class`, back to its free list.
    fn free_run(&mut self, first: u32, class: u8) {
        if first == NO_CASE {
            return;
        }
        let state = &mut *self.state;
        let Some(head) = state.free.get_mut(usize::from(class)) else {
            return;
        };
        if let Some(case) = state.cases.get_mut(widen(first)) {
            case.next = *head;
            *head = first;
        }
    }
}

/// Notes `change` in the undo log `changes`, or counts it in `lost` when the log is full: never
/// an allocation.
fn log<T>(changes: &mut Vec<T>, lost: &mut u64, change: T) {
    if changes.len() < changes.capacity() {
        changes.push(change);
    } else {
        *lost += 1;
    }
}

impl Drop for Judged<'_> {
    fn drop(&mut self) {
        if !self.sent {
            // Not sent: every change undone, the last first.
            let state = &mut *self.state;
            while let Some((texture, index, before)) = state.undo_objects.pop() {
                if let Some(place) = state.held_mut(Seat { texture, index }) {
                    *place = before;
                }
            }
            while let Some((case, before)) = state.undo_cases.pop() {
                if let Some(place) = state.cases.get_mut(widen(case)) {
                    *place = before;
                }
            }
        }
        self.verifier.published.publish(&self.state);
    }
}

/// The border of a pass being judged: its name, its logical queue, its cuts, read once for the
/// pass, and the waits of its list.
struct Border<'a> {
    queues: &'a QueueMap,
    waits: &'a [DeclaredWait],
    cuts: &'a [SyncCut],
    pass: u32,
    queue: QueueRole,
    /// The cuts of stages it holds.
    stage_cuts: u32,
    /// The stages they join, waited for and waiting: exact for one cut, a bound for more.
    joined: (StageMask, StageMask),
    /// Whether it holds a cut that names a resource (`Layout`, `Alias`, `Handoff`).
    named: bool,
}

impl<'a> Border<'a> {
    /// The border of the pass `pass` on `queue`, of `cuts`, in a list of `waits`: its cuts read
    /// once.
    fn of(
        queues: &'a QueueMap,
        waits: &'a [DeclaredWait],
        cuts: &'a [SyncCut],
        (pass, queue): (u32, QueueRole),
    ) -> Self {
        let mut border = Self {
            queues,
            waits,
            cuts,
            pass,
            queue,
            stage_cuts: 0,
            joined: (StageMask::NONE, StageMask::NONE),
            named: false,
        };
        for cut in cuts {
            match *cut {
                SyncCut::Stages { before, after, .. } => {
                    border.stage_cuts += 1;
                    border.joined = (border.joined.0.with(before), border.joined.1.with(after));
                }
                SyncCut::Layout { .. } | SyncCut::Alias { .. } | SyncCut::Handoff { .. } => {
                    border.named = true;
                }
                SyncCut::Discard { .. } => {}
            }
        }
        border
    }

    /// Whether one of its cuts that name a resource is `matches`: no cut read when it holds none.
    fn names(&self, matches: impl Fn(&SyncCut) -> bool) -> bool {
        self.named && self.cuts.iter().any(matches)
    }

    /// Whether one of its cuts of stages orders `before` before `after`: what they join answers
    /// alone for one cut, and refuses alone for more; the cuts are read only when the join
    /// covers and they are several.
    fn staged(&self, before: StageMask, after: StageMask) -> bool {
        let (joined_before, joined_after) = self.joined;
        if self.stage_cuts == 0 || !joined_before.contains(before) || !joined_after.contains(after)
        {
            return false;
        }
        self.stage_cuts == 1
            || self.cuts.iter().any(|cut| {
                matches!(*cut, SyncCut::Stages { before: waited, after: waiting, .. }
                    if waited.contains(before) && waiting.contains(after))
            })
    }

    /// Whether the access `used` of the pass is ordered after `last`: on the same logical
    /// queue, by a cut of its border; on another, by a wait of the list on that queue at its
    /// value or folded on the same native queue, then, folded, by a cut of its border too.
    fn orders(&self, used: &DeclaredUse, last: &LastAccess) -> bool {
        let cut = || {
            self.staged(last.stages, used.stages)
                || self.names(|cut| match *cut {
                    SyncCut::Layout { texture, .. } => {
                        used.object == DeviceObject::Texture(texture)
                    }
                    SyncCut::Alias { after, .. } => after == used.object,
                    SyncCut::Handoff { object, .. } => object == used.object,
                    SyncCut::Stages { .. } | SyncCut::Discard { .. } => false,
                })
        };
        if last.queue == self.queue {
            return cut();
        }
        let folded = self.queues.native(last.queue) == self.queues.native(self.queue);
        let waited = self.waits.iter().any(|wait| {
            wait.on == self.queue
                && wait.of == last.queue
                && (wait.value == DeclaredWait::SAME_QUEUE
                    || (last.value != LastAccess::PENDING && wait.value >= last.value))
        });
        waited && (!folded || cut())
    }
}

/// Where the verifier holds an object: its table and its rank in it.
#[derive(Clone, Copy, Debug)]
struct Seat {
    texture: bool,
    index: u32,
}

#[cfg(test)]
mod tests;
