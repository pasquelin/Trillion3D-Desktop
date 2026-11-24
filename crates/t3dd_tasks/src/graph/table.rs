//! The table of the graphs and of the ports of end (§3.7, §3.8): it grows off the run, by
//! segments of double size that never move, up to `task.graphs.limit`; a slot holds a version
//! on its own line and the body installed, under a borrow that only the installation takes
//! exclusively. Each participant keeps the bodies it runs in a cache of its own: one read per
//! task in steady state, a clone of the shared ownership once per participant and per
//! installation. A body replaced is kept in a list of retired ones, freed by a task of service
//! once every participant has said, at its rest, that its cache no longer holds it: the last
//! reference is never a participant's.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use atomic_refcell::AtomicRefCell;
use t3dd_alloc::CacheAligned;
use t3dd_base::ErrorCode;
use t3dd_collections::BoundedQueue;

use super::body::GraphBody;
use super::config::{GraphConfig, GraphTunables, MOST_GRAPHS};
use super::error::GraphError;
use super::run::{CompletionPort, RunOutcome};
use super::spec::RunInput;
use crate::participant::{Occupant, Shared, lock};
use crate::queue::Band;

/// The segments the table may ever have (§9, constant of structure): 32 segments doubled from
/// two slots already pass what a reference of a task holds.
const SEGMENTS: usize = 32;

/// A port that is none.
pub(crate) const NO_PORT: u32 = u32::MAX;

/// A slot of graph, reserved off the frame.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GraphSlot {
    pub(crate) index: u32,
    pub(crate) generation: u64,
}

impl GraphSlot {
    /// Its place in the table.
    pub fn index(self) -> u32 {
        self.index
    }
}

/// A port of end, registered once.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PortId(pub(crate) u16);

/// The state of a run in flight in a slot: on its own line.
pub(crate) struct RunState {
    /// A run of the slot is in flight (or armed after another).
    pub(crate) busy: AtomicBool,
    /// Moved by each run that ends: the ticket of the next run.
    pub(crate) generation: AtomicU64,
    /// The runs closed: moved once a run that ended has made its slot free again, so that
    /// whoever reads it done may start the next one at once. A ticket is done once this is
    /// past it.
    pub(crate) closed: AtomicU64,
    /// The nodes not ended in this step.
    pub(crate) remaining: AtomicU32,
    /// The steps played by `RepeatStep`.
    pub(crate) steps: AtomicU32,
    /// The base of versions of the step.
    pub(crate) version_base: AtomicU64,
    /// The band of the run, by its place.
    pub(crate) band: AtomicU8,
    /// The port of end, `NO_PORT` for none.
    pub(crate) port: AtomicU32,
    /// The first fault: the node plus one in the high half, the place of its code in the
    /// list of the run's codes in the low; 0: none.
    pub(crate) failure: AtomicU64,
    /// The node that ended the run by `EndRun`, plus one; 0: none.
    pub(crate) ended_by: AtomicU32,
    /// The participant that waits for the run, plus one; 0: none.
    pub(crate) waiter: AtomicU64,
    /// A run armed to start at the end of this one: its slot plus one in the high half, its
    /// band in the low; 0: none.
    pub(crate) after: AtomicU64,
    /// The nodes run and skipped in this run.
    pub(crate) nodes_run: AtomicU32,
    pub(crate) nodes_skipped: AtomicU32,
}

/// A slot of the table.
pub(crate) struct SlotState {
    /// The version of the body installed: read once per task by each participant.
    pub(crate) version: CacheAligned<AtomicU64>,
    /// The body installed: borrowed exclusively only by the installation, when no run is in
    /// flight; shared once per participant and per installation.
    pub(crate) body: AtomicRefCell<Option<Arc<GraphBody>>>,
    /// The run in flight.
    pub(crate) run: CacheAligned<RunState>,
    /// The input of the run in flight, in a queue of one place: an exclusive node takes it
    /// out and puts it back — one take and one return, atomic, never a wait; found empty, it
    /// is taken (`task.input_busy`). A box moves between threads, never shared: a queue gives
    /// that without a lock.
    pub(crate) input: BoundedQueue<Box<dyn RunInput>>,
    /// The generation of the reservation: moved when the slot is released.
    pub(crate) reservation: AtomicU64,
    /// The code of the first fault of the run, in a queue of one place: the first that
    /// records the fault writes it, without a lock.
    pub(crate) fault: BoundedQueue<ErrorCode>,
    /// How the last run of the slot ended, with its generation: what `wait` and `is_done`
    /// give (amendment 14 point 9), until the next run of the slot ends.
    pub(crate) outcome: AtomicRefCell<(u64, RunOutcome)>,
}

impl SlotState {
    fn new() -> Self {
        Self {
            version: CacheAligned(AtomicU64::new(0)),
            body: AtomicRefCell::new(None),
            run: CacheAligned(RunState {
                busy: AtomicBool::new(false),
                generation: AtomicU64::new(0),
                closed: AtomicU64::new(0),
                remaining: AtomicU32::new(0),
                steps: AtomicU32::new(0),
                version_base: AtomicU64::new(0),
                band: AtomicU8::new(0),
                port: AtomicU32::new(NO_PORT),
                failure: AtomicU64::new(0),
                ended_by: AtomicU32::new(0),
                waiter: AtomicU64::new(0),
                after: AtomicU64::new(0),
                nodes_run: AtomicU32::new(0),
                nodes_skipped: AtomicU32::new(0),
            }),
            input: BoundedQueue::new(NonZeroUsize::MIN),
            reservation: AtomicU64::new(0),
            fault: BoundedQueue::new(NonZeroUsize::MIN),
            outcome: AtomicRefCell::new((u64::MAX, RunOutcome::Done)),
        }
    }

    /// Keeps how the run of generation `generation` ended. Readers hold the cell for one copy:
    /// the write waits out at most that copy.
    pub(crate) fn keep_outcome(&self, generation: u64, outcome: RunOutcome) {
        loop {
            if let Ok(mut cell) = self.outcome.try_borrow_mut() {
                *cell = (generation, outcome);
                return;
            }
            core::hint::spin_loop();
        }
    }

    /// How the run of generation `generation` ended, once it did: `Done` when a later run of
    /// the slot ended since and its outcome is no longer kept.
    pub(crate) fn outcome_of(&self, generation: u64) -> Option<RunOutcome> {
        if self.run.closed.load(Ordering::SeqCst) <= generation {
            return None;
        }
        // The writer holds the cell for one store: the read waits out at most that.
        loop {
            if let Ok(kept) = self.outcome.try_borrow() {
                return Some(if kept.0 == generation {
                    kept.1
                } else {
                    RunOutcome::Done
                });
            }
            core::hint::spin_loop();
        }
    }
}

/// A body replaced, with the installation it was replaced at.
struct Retired {
    epoch: u64,
    body: Arc<GraphBody>,
}

/// The place of a port of end: borrowed shared for the one call of an end of run, taken
/// exclusively only to register or unregister, off the frame.
type PortCell = AtomicRefCell<Option<Arc<dyn CompletionPort>>>;

/// The slots handed out and given back: off the frame, under an ordinary lock.
struct SlotBook {
    /// The slots made.
    made: u32,
    /// The slots handed out now.
    living: u32,
    /// The slots given back, for reuse.
    free: Vec<u32>,
}

/// The graphs and the ports of the scheduler: a field of `Shared` (amendment 12 point 1).
pub(crate) struct GraphRuntime {
    segments: [OnceLock<Box<[SlotState]>>; SEGMENTS],
    /// The slots of the first segment; each next one is twice the size of the one before.
    initial: u32,
    book: Mutex<SlotBook>,
    ports: Box<[PortCell]>,
    /// Moved by each installation.
    install_epoch: CacheAligned<AtomicU64>,
    /// Per place of participant: the installation its cache was clean of, at its last rest.
    announced: Box<[CacheAligned<AtomicU64>]>,
    retired: BoundedQueue<Retired>,
    /// A task of retirement is posted and has not run yet.
    retire_posted: AtomicBool,
    /// Per place of participant and band: the places of its inbox kept for bound nodes.
    kept_inbox: Box<[AtomicU32]>,
    /// The values that change at once.
    pub(crate) tunables: GraphTunables,
    /// `task.graph_cache_entries`: the entries of the cache of a participant; `None`: as many
    /// as graphs live (amendment 14 point 8).
    cache_entries: Option<u32>,
    /// The slots handed out now: what the cache of a participant follows, read at its rest.
    living: AtomicU32,
    /// The cache of a participant missed a graph: a reading for the tests and `task.status`.
    pub(crate) cache_misses: AtomicU64,
    /// The participants woken to clean their cache after a replacement.
    pub(crate) retire_wakes: AtomicU64,
}

/// The segment and the place within it of slot `index`, for a first segment of `initial`.
#[inline]
fn locate(index: u32, initial: u32) -> (usize, usize) {
    let initial = u64::from(initial.max(1));
    let step = u64::from(index) / initial + 1;
    let segment = 63 - step.leading_zeros();
    let first = initial * ((1_u64 << segment) - 1);
    (
        segment as usize,
        usize::try_from(u64::from(index) - first).unwrap_or(usize::MAX),
    )
}

/// The slots of segment `segment`.
#[inline]
fn segment_size(segment: usize, initial: u32) -> usize {
    (initial.max(1) as usize) << segment
}

impl GraphRuntime {
    /// The table of `config`, for `places` places of participant; its first segment made now.
    pub(crate) fn new(config: &GraphConfig, places: usize) -> Self {
        let initial = config.graphs_initial.clamp(2, MOST_GRAPHS);
        let retired = NonZeroUsize::new(config.graphs_limit.clamp(2, MOST_GRAPHS) as usize)
            .unwrap_or(NonZeroUsize::MIN);
        let runtime = Self {
            segments: core::array::from_fn(|_| OnceLock::new()),
            initial,
            book: Mutex::new(SlotBook {
                made: 0,
                living: 0,
                free: Vec::new(),
            }),
            ports: (0..config.ports_max.max(1))
                .map(|_| AtomicRefCell::new(None))
                .collect(),
            install_epoch: CacheAligned(AtomicU64::new(0)),
            announced: (0..places)
                .map(|_| CacheAligned(AtomicU64::new(0)))
                .collect(),
            retired: BoundedQueue::new(retired),
            retire_posted: AtomicBool::new(false),
            kept_inbox: (0..places * Band::COUNT)
                .map(|_| AtomicU32::new(0))
                .collect(),
            tunables: GraphTunables::new(config),
            cache_entries: config.cache_entries.map(|entries| entries.max(1)),
            living: AtomicU32::new(0),
            cache_misses: AtomicU64::new(0),
            retire_wakes: AtomicU64::new(0),
        };
        let _ = runtime.segments[0].set(Self::make_segment(0, initial));
        runtime
    }

    fn make_segment(segment: usize, initial: u32) -> Box<[SlotState]> {
        (0..segment_size(segment, initial))
            .map(|_| SlotState::new())
            .collect()
    }

    /// The slot of `index`, when its segment exists.
    #[inline]
    pub(crate) fn slot(&self, index: u32) -> Option<&SlotState> {
        let (segment, at) = locate(index, self.initial);
        self.segments.get(segment)?.get()?.get(at)
    }

    /// The slot of `slot`, when it is still the one reserved.
    pub(crate) fn reserved(&self, slot: GraphSlot) -> Result<&SlotState, GraphError> {
        let state = self.slot(slot.index).ok_or(GraphError::UnknownGraph)?;
        if state.reservation.load(Ordering::Acquire) != slot.generation {
            return Err(GraphError::UnknownGraph);
        }
        Ok(state)
    }

    /// Reserves a slot (§3.7): reuses one given back, or takes the next, growing the table by
    /// a segment when it must. Off the frame.
    pub(crate) fn reserve(&self) -> Result<GraphSlot, GraphError> {
        let limit = self.tunables.graphs_limit.load(Ordering::Relaxed);
        let mut book = lock(&self.book);
        if book.living >= limit {
            return Err(GraphError::TooManyGraphs);
        }
        let index = match book.free.pop() {
            Some(index) => index,
            None => {
                if book.made >= MOST_GRAPHS {
                    return Err(GraphError::TooManyGraphs);
                }
                let index = book.made;
                let (segment, _) = locate(index, self.initial);
                let cell = self
                    .segments
                    .get(segment)
                    .ok_or(GraphError::TooManyGraphs)?;
                let _ = cell.get_or_init(|| Self::make_segment(segment, self.initial));
                book.made += 1;
                index
            }
        };
        book.living += 1;
        self.living.store(book.living, Ordering::Release);
        let state = self.slot(index).ok_or(GraphError::TooManyGraphs)?;
        let generation = state.reservation.load(Ordering::Acquire);
        Ok(GraphSlot { index, generation })
    }

    /// Gives a slot back (a track removed): no run may be in flight; its body is retired, its
    /// generation moves so that old tickets and handles read it gone. Off the frame.
    pub(crate) fn release(&self, shared: &Shared, slot: GraphSlot) -> Result<(), GraphError> {
        let state = self.reserved(slot)?;
        if state
            .run
            .busy
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Err(GraphError::Busy);
        }
        // A reader that holds the cell (a reading of the nodes): nothing is given back by half.
        let Ok(mut cell) = state.body.try_borrow_mut() else {
            state.run.busy.store(false, Ordering::Release);
            return Err(GraphError::Busy);
        };
        let old = cell.take();
        drop(cell);
        state.version.fetch_add(1, Ordering::AcqRel);
        state.reservation.fetch_add(1, Ordering::AcqRel);
        state.run.busy.store(false, Ordering::Release);
        if let Some(old) = old {
            self.unkeep_inbox(&old);
            self.retire(shared, old);
        }
        let mut book = lock(&self.book);
        book.living = book.living.saturating_sub(1);
        self.living.store(book.living, Ordering::Release);
        book.free.push(slot.index);
        Ok(())
    }

    /// Time 3 (§3.7): installs `body` in `slot`, no run of it in flight. An exclusive take of
    /// the cell and a swap of pointer, no allocation; the version moves; the old body goes to
    /// the retired ones. Refused, the body comes back.
    pub(crate) fn install(
        &self,
        shared: &Shared,
        slot: GraphSlot,
        body: Arc<GraphBody>,
    ) -> Result<(), (GraphError, Arc<GraphBody>)> {
        let state = match self.reserved(slot) {
            Ok(state) => state,
            Err(error) => return Err((error, body)),
        };
        if state.run.busy.load(Ordering::Acquire) {
            return Err((GraphError::Busy, body));
        }
        let Ok(mut cell) = state.body.try_borrow_mut() else {
            return Err((GraphError::Busy, body));
        };
        if !self.keep_inbox(shared, &body, cell.as_deref()) {
            return Err((GraphError::InboxTooSmall, body));
        }
        let old = cell.replace(body);
        drop(cell);
        state.version.fetch_add(1, Ordering::AcqRel);
        if let Some(old) = old {
            self.unkeep_inbox(&old);
            self.retire(shared, old);
        }
        Ok(())
    }

    /// Keeps the places of the inboxes the bound nodes of `new` need, net of `old`: refused
    /// when an inbox is too small or missing (`task.inbox_too_small`).
    fn keep_inbox(&self, shared: &Shared, new: &GraphBody, old: Option<&GraphBody>) -> bool {
        let held = |place: usize, band: Band| {
            old.and_then(|old| {
                old.bound
                    .iter()
                    .find(|(at, kept, _)| *at == place && *kept == band)
                    .map(|entry| entry.2)
            })
            .unwrap_or(0)
        };
        for &(place, band, count) in new.bound.iter() {
            let capacity = shared
                .slots
                .get(place)
                .and_then(|slot| slot.inbox.try_borrow().ok())
                .and_then(|inbox| {
                    inbox
                        .as_ref()
                        .and_then(|queues| queues.get(band.index()).map(BoundedQueue::capacity))
                });
            let Some(capacity) = capacity else {
                return false;
            };
            let kept = self
                .kept_inbox
                .get(place * Band::COUNT + band.index())
                .map_or(0, |kept| kept.load(Ordering::Acquire));
            let wanted = kept.saturating_sub(held(place, band)).saturating_add(count);
            if wanted as usize > capacity {
                return false;
            }
        }
        for &(place, band, count) in new.bound.iter() {
            if let Some(kept) = self.kept_inbox.get(place * Band::COUNT + band.index()) {
                kept.fetch_add(count, Ordering::AcqRel);
            }
        }
        true
    }

    /// Gives back the places the bound nodes of `old` kept.
    fn unkeep_inbox(&self, old: &GraphBody) {
        for &(place, band, count) in old.bound.iter() {
            if let Some(kept) = self.kept_inbox.get(place * Band::COUNT + band.index()) {
                let _ = kept.try_update(Ordering::AcqRel, Ordering::Acquire, |held| {
                    Some(held.saturating_sub(count))
                });
            }
        }
    }

    /// Retires `old`: kept until every participant's cache is clean of it. Full — more
    /// replacements in flight than `task.graphs.limit` — it is dropped here, off the run of
    /// any participant that holds it, since the installer is never one that runs it.
    fn retire(&self, shared: &Shared, old: Arc<GraphBody>) {
        let epoch = self.install_epoch.fetch_add(1, Ordering::AcqRel) + 1;
        if let Err(back) = self.retired.push(Retired { epoch, body: old }) {
            drop(back);
        }
        self.post_retirement(shared, None);
    }

    /// Posts the task of service that frees the retired bodies, if none is posted.
    fn post_retirement(&self, shared: &Shared, place: Option<usize>) {
        if self.retired.is_empty() || self.retire_posted.swap(true, Ordering::AcqRel) {
            return;
        }
        let poster = match place {
            Some(place) => crate::participant::Poster::Participant(place),
            None => crate::participant::Poster::Outside,
        };
        let posted = crate::participant::post(
            shared,
            crate::fixed::PooledTask::Fixed {
                kind: &RETIRE,
                payload: crate::fixed::TaskPayload::default(),
            },
            Band::Service,
            crate::fixed::TaskTraits::default(),
            poster,
        );
        if posted.is_err() {
            self.retire_posted.store(false, Ordering::Release);
        }
    }

    /// The entries the cache of a participant holds now: the setting, or the graphs living.
    fn cache_size(&self) -> usize {
        self.cache_entries
            .unwrap_or_else(|| self.living.load(Ordering::Acquire))
            .max(1) as usize
    }

    /// A cache for a participant made now: its entries reserved at once, never during an
    /// image (amendment 14 point 8).
    pub(crate) fn new_cache(&self) -> GraphCache {
        GraphCache {
            entries: Vec::with_capacity(self.cache_size()),
            spill: Vec::new(),
            sampler: 0,
        }
    }

    /// At the rest of participant `place`: drops from its cache the bodies no longer
    /// installed, makes room for as many graphs as live, says its cache is clean up to now,
    /// and posts the retirement when bodies wait for it. `all`: it leaves, its cache is
    /// emptied.
    pub(crate) fn at_rest(&self, shared: &Shared, place: usize, cache: &mut GraphCache, all: bool) {
        let epoch = self.install_epoch.load(Ordering::Acquire);
        if all {
            cache.entries.clear();
        } else {
            cache.entries.retain(|entry| {
                self.slot(entry.slot)
                    .is_some_and(|slot| slot.version.load(Ordering::Acquire) == entry.version)
            });
            let wanted = self.cache_size();
            if cache.entries.capacity() < wanted {
                cache.entries.reserve_exact(wanted - cache.entries.len());
            }
        }
        // Written only when it moves: a rest without a new installation writes nothing, and
        // posts nothing — a participant behind never makes the others turn.
        let now = if all { u64::MAX } else { epoch };
        let moved = self.announced.get(place).is_some_and(|announced| {
            announced.load(Ordering::Relaxed) != now && {
                announced.store(now, Ordering::Release);
                true
            }
        });
        if moved && !self.retired.is_empty() {
            self.post_retirement(shared, Some(place));
        }
    }

    /// The task of retirement: frees the bodies every occupied participant has said its cache
    /// is clean of; the others wait for the next rest.
    fn retire_now(&self, shared: &Shared) {
        self.retire_posted.store(false, Ordering::Release);
        let clean = shared
            .slots
            .iter()
            .zip(self.announced.iter())
            .filter(|(slot, _)| slot.occupant() != Occupant::Free)
            .map(|(_, announced)| announced.load(Ordering::Acquire))
            .min()
            .unwrap_or(u64::MAX);
        for _ in 0..self.retired.len() {
            let Some(retired) = self.retired.pop() else {
                break;
            };
            if retired.epoch <= clean {
                // Every cache is clean of it: this is the last reference, here, in a task of
                // service.
                drop(retired.body);
            } else if let Err(back) = self.retired.push(retired) {
                drop(back);
            }
        }
        if self.retired.is_empty() {
            return;
        }
        // A participant asleep since before the replacement may still hold a body in its
        // cache, and would keep it until it next works: it is woken once, rests at once, and
        // says its cache is clean — a wake per participant behind, only after a replacement,
        // never in steady state.
        let newest = self.install_epoch.load(Ordering::Acquire);
        for (place, (slot, announced)) in shared.slots.iter().zip(self.announced.iter()).enumerate()
        {
            if slot.occupant() != Occupant::Free && announced.load(Ordering::Acquire) < newest {
                self.retire_wakes.fetch_add(1, Ordering::Relaxed);
                crate::participant::unpark_participant(shared, place);
            }
        }
    }

    /// The body of slot `index` for participant cache `cache`: one read when it holds it at
    /// the version installed, the entry brought to the front; otherwise a clone, once per
    /// participant and per installation, in its room reserved at rest — never a growth here.
    #[inline]
    pub(crate) fn body<'c>(
        &self,
        cache: &'c mut Vec<CacheEntry>,
        index: u32,
    ) -> Option<&'c Arc<GraphBody>> {
        let state = self.slot(index)?;
        let version = state.version.load(Ordering::Acquire);
        let found = cache
            .iter()
            .position(|entry| entry.slot == index && entry.version == version);
        match found {
            Some(at) => {
                // The entry that serves comes first: the oldest is the last.
                if let Some(used) = cache.get_mut(..=at) {
                    used.rotate_right(1);
                }
            }
            None => {
                self.cache_misses.fetch_add(1, Ordering::Relaxed);
                let entry = CacheEntry {
                    slot: index,
                    version,
                    body: Arc::clone(state.body.try_borrow().ok()?.as_ref()?),
                };
                // A full cache gives its oldest entry up: still installed elsewhere or
                // retired, it is never the last reference.
                if cache.len() == cache.capacity() && !cache.is_empty() {
                    cache.pop();
                }
                if cache.len() < cache.capacity() {
                    cache.insert(0, entry);
                } else {
                    return None;
                }
            }
        }
        cache.first().map(|entry| &entry.body)
    }

    /// Records the code of the first fault of the run of slot `index`.
    pub(crate) fn set_failure_code(&self, index: u32, code: ErrorCode) {
        if let Some(state) = self.slot(index) {
            let _ = state.fault.push(code);
        }
    }

    /// Takes the code of the fault of the run of slot `index`.
    pub(crate) fn take_failure_code(&self, index: u32) -> Option<ErrorCode> {
        self.slot(index)?.fault.pop()
    }

    /// Registers `port` (§3.8): once, off the frame.
    pub(crate) fn register_port(
        &self,
        port: Arc<dyn CompletionPort>,
    ) -> Result<PortId, GraphError> {
        for (at, cell) in self.ports.iter().enumerate() {
            if let Ok(mut place) = cell.try_borrow_mut()
                && place.is_none()
            {
                *place = Some(port);
                return Ok(PortId(u16::try_from(at).unwrap_or(u16::MAX)));
            }
        }
        Err(GraphError::PortTableFull)
    }

    /// Unregisters `port`: no run in flight may use it. Off the frame.
    pub(crate) fn unregister_port(&self, port: PortId) -> Result<(), GraphError> {
        let cell = self
            .ports
            .get(usize::from(port.0))
            .ok_or(GraphError::UnknownPort)?;
        let mut place = cell.try_borrow_mut().map_err(|_| GraphError::Busy)?;
        place.take().map(drop).ok_or(GraphError::UnknownPort)
    }

    /// Whether `port` is registered.
    pub(crate) fn has_port(&self, port: PortId) -> bool {
        self.ports
            .get(usize::from(port.0))
            .and_then(|cell| cell.try_borrow().ok())
            .is_some_and(|place| place.is_some())
    }

    /// The port of place `at`, lent for one call.
    pub(crate) fn port(
        &self,
        at: u32,
    ) -> Option<atomic_refcell::AtomicRef<'_, Option<Arc<dyn CompletionPort>>>> {
        self.ports.get(at as usize)?.try_borrow().ok()
    }

    /// Every slot handed out, for a reading off the frame.
    pub(crate) fn each_slot(&self, mut visit: impl FnMut(u32, &SlotState)) {
        let made = lock(&self.book).made;
        for index in 0..made {
            if let Some(state) = self.slot(index) {
                visit(index, state);
            }
        }
    }
}

/// An entry of the cache of a participant.
pub(crate) struct CacheEntry {
    slot: u32,
    version: u64,
    body: Arc<GraphBody>,
}

/// What a participant keeps for the graphs it runs: its cache of bodies, reserved when the
/// participant is made and grown only at its rest; the tasks every queue refused while it
/// ran, played by its loop rather than by a nested call (amendment 14 point 10); and its count
/// of batches between two timed ones.
pub(crate) struct GraphCache {
    pub(crate) entries: Vec<CacheEntry>,
    pub(crate) spill: Vec<crate::graph::GraphTask>,
    pub(crate) sampler: u32,
}

/// The task of service that frees the retired bodies.
static RETIRE: crate::fixed::TaskKind = crate::fixed::TaskKind {
    name: "task.graph.retire",
    run: retire,
};

fn retire(ctx: &crate::participant::TaskContext<'_>, _: crate::fixed::TaskPayload) {
    ctx.shared.graphs.retire_now(ctx.shared);
}

#[cfg(test)]
mod tests {
    use super::{locate, segment_size};

    #[test]
    fn the_segments_double_and_never_overlap() {
        let initial = 32;
        let mut next = 0_u32;
        for segment in 0..10 {
            for at in 0..segment_size(segment, initial) {
                assert_eq!(locate(next, initial), (segment, at));
                next += 1;
            }
        }
    }
}
