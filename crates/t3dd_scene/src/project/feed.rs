//! The handles of a projection given to its filling while the node still reserves the next ones
//! (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md
//! §3.11, step 3): the filling is one slice behind the reservation, never after all of it. The
//! node writes each slice, then the count of the handles written, which the filling reads: no
//! lock on either side. A filling that needs a handle not reserved yet ends its job and leaves
//! its work here; the node starts it again with the slice it waits for. Nothing polls.

use core::num::{NonZeroU32, NonZeroUsize};
use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering, fence};

use t3dd_base::RawHandle;
use t3dd_collections::BoundedQueue;
use t3dd_ecs::{CreationBatch, EntityHandle};

use crate::project::ProjectionError;
use crate::project::plan::{BatchFill, FillInputs, FillReach};
use crate::project::resource::{FilledProjection, PreparedProjection, TrackWork};

/// Fixed (structure): the bits of the index of a handle, under its generation in one word.
const INDEX_BITS: u32 = u32::BITS;

/// The handles of a projection, one per object of its plan: written by the node, read by the
/// filling.
pub(crate) struct HandleFeed {
    /// Each handle, its generation above its index; 0 until it is written.
    slots: Box<[AtomicU64]>,
    /// The handles written.
    ready: AtomicUsize,
    /// Whether the projection stopped: the filling ends.
    closed: AtomicBool,
    /// The filling that waits for more handles.
    parked: BoundedQueue<FillOrder>,
}

impl Default for HandleFeed {
    /// The feed of a plan of no object.
    fn default() -> Self {
        Self::new(0)
    }
}

impl HandleFeed {
    /// The feed of `count` handles, none written: made with the plan, off the frame.
    pub(crate) fn new(count: usize) -> Self {
        Self {
            slots: (0..count).map(|_| AtomicU64::new(0)).collect(),
            ready: AtomicUsize::new(0),
            closed: AtomicBool::new(false),
            parked: BoundedQueue::new(NonZeroUsize::MIN),
        }
    }

    /// The count of handles written.
    fn len(&self) -> usize {
        // Acquire: the handles under the count are seen.
        self.ready.load(Ordering::Acquire)
    }

    fn is_closed(&self) -> bool {
        self.closed.load(Ordering::Acquire)
    }

    /// Writes the handles that `reserved`, all those of the projection reserved so far, has past
    /// the ones written; the filling that waited for one of them, to start again.
    pub(crate) fn publish(&self, reserved: &[EntityHandle]) -> Option<FillOrder> {
        let from = self.ready.load(Ordering::Relaxed);
        for (slot, handle) in self.slots.iter().zip(reserved).skip(from) {
            let raw = handle.raw();
            let word = u64::from(raw.generation().get()) << INDEX_BITS | u64::from(raw.index());
            slot.store(word, Ordering::Relaxed);
        }
        self.ready
            .store(reserved.len().min(self.slots.len()), Ordering::Release);
        // With the one of `park`: either the filling sees the count, or the node sees it parked.
        fence(Ordering::SeqCst);
        let order = self.parked.pop()?;
        if order.0.waits_for < self.len() {
            return Some(order);
        }
        // It waits for a slice further on: it stays; the node alone moves the count.
        self.parked.push(order).err()
    }

    /// Stops the filling. Whether it was parked: dropped here, it says no end; otherwise its job
    /// says it, soon.
    pub(crate) fn close(&self) -> bool {
        self.closed.store(true, Ordering::Release);
        fence(Ordering::SeqCst);
        self.parked.pop().is_some()
    }

    /// Adds to `handles` those written since.
    fn pull(&self, handles: &mut Vec<EntityHandle>) {
        let written = self.slots.get(..self.len()).unwrap_or_default();
        handles.extend(written.iter().skip(handles.len()).map(|slot| {
            let word = slot.load(Ordering::Relaxed);
            let index = t3dd_base::saturated_u32_of(word & u64::from(u32::MAX));
            NonZeroU32::new(t3dd_base::saturated_u32_of(word >> INDEX_BITS))
                .map_or(EntityHandle::DANGLING, |generation| {
                    EntityHandle::from_raw(RawHandle::new(index, generation))
                })
        }));
    }

    /// Leaves `order` to the node until the handle it waits for is written; given back when it is
    /// written meanwhile, or the projection stopped.
    fn park(&self, order: FillOrder) -> Option<FillOrder> {
        let waits_for = order.0.waits_for;
        if let Err(order) = self.parked.push(order) {
            return Some(order);
        }
        fence(Ordering::SeqCst);
        if waits_for < self.len() || self.is_closed() {
            // `None`: the node took it.
            return self.parked.pop();
        }
        None
    }
}

/// A projection to fill: what the host of the scene gives to a job (`FillJob`), from the moment
/// its first handles are reserved.
pub struct FillOrder(Box<FillState>);

struct FillState {
    prepared: Box<PreparedProjection>,
    /// The handles read so far, one per object of the plan, in its order.
    handles: Vec<EntityHandle>,
    fill: BatchFill,
    batch: Option<CreationBatch>,
    /// The object of the plan whose handle it waits for.
    waits_for: usize,
}

/// Where a filling stands after `FillOrder::advance`.
pub enum FillStep {
    /// It ended: what its track receives.
    Ended(TrackWork),
    /// It gave way: it goes on at the next call.
    Yielded(FillOrder),
    /// It waits for handles: the node starts it again (`SceneService::fill`); nothing to do.
    Parked,
}

impl FillOrder {
    /// The filling of `prepared`, not begun.
    pub(crate) fn new(prepared: Box<PreparedProjection>) -> Self {
        Self(Box::new(FillState {
            prepared,
            handles: Vec::new(),
            fill: BatchFill::new(),
            batch: None,
            waits_for: 0,
        }))
    }

    /// Fills the objects whose handles are reserved, one at a time, until `yields`.
    #[must_use]
    pub fn advance(mut self, yields: &mut dyn FnMut() -> bool) -> FillStep {
        loop {
            let feed = std::sync::Arc::clone(self.0.prepared.plan.feed());
            if feed.is_closed() {
                return FillStep::Ended(self.refused());
            }
            feed.pull(&mut self.0.handles);
            match self.0.fill(yields) {
                Ok(FillReach::Done) => return FillStep::Ended(self.filled()),
                Ok(FillReach::Yielded) => return FillStep::Yielded(self),
                Ok(FillReach::Waits(object)) => {
                    self.0.waits_for = object;
                    match feed.park(self) {
                        Some(order) => self = order,
                        None => return FillStep::Parked,
                    }
                }
                Err(error) => {
                    t3dd_journal::journal!(
                        error,
                        crate::CHANNEL,
                        "{}: the filling of a projection failed",
                        t3dd_base::HasErrorCode::code(&error)
                    );
                    return FillStep::Ended(self.refused());
                }
            }
        }
    }

    /// The end of a filling that does not go on: what its track receives. What it held goes
    /// before the word: the node then holds its versions alone, and changes them in place.
    #[must_use]
    pub fn refused(self) -> TrackWork {
        TrackWork::FillFailed {
            document: self.0.prepared.document,
        }
    }

    /// The projection filled.
    fn filled(self) -> TrackWork {
        let FillState {
            prepared,
            handles,
            fill,
            batch,
            ..
        } = *self.0;
        let Some(batch) = batch else {
            return TrackWork::FillFailed {
                document: prepared.document,
            };
        };
        TrackWork::Filled(Box::new(FilledProjection {
            // The entity of each object, known from the handles reserved in advance: made here,
            // off the frame.
            made: prepared.plan.map_of(&handles),
            dangling: fill.dangling(),
            prepared,
            handles,
            batch,
        }))
    }
}

impl FillState {
    /// Fills the next objects into the batch, begun at the first call.
    fn fill(&mut self, yields: &mut dyn FnMut() -> bool) -> Result<FillReach, ProjectionError> {
        let prepared = &self.prepared;
        let batch = match &mut self.batch {
            Some(batch) => batch,
            empty @ None => empty.insert(self.fill.begin(&prepared.plan, &prepared.types)?),
        };
        let inputs = FillInputs {
            plan: &prepared.plan,
            handles: &self.handles,
            resolution: &prepared.resolution,
            sources: &*prepared.sources,
            projected: prepared.projected.as_deref(),
        };
        self.fill.fill(&inputs, batch, yields)
    }
}
