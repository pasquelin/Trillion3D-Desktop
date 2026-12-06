//! The opening of a device of the reference backend.

use core::any::Any;
#[cfg(test)]
use core::sync::atomic::{AtomicU64, Ordering};
#[cfg(test)]
use std::sync::{Mutex, PoisonError};

#[cfg(test)]
use std::time::Instant;

#[cfg(test)]
use t3dd_base::NanoDuration;

use crate::backend::objects::ServiceNote;
#[cfg(test)]
use crate::backend::objects::{EpochHold, GrowthRefusal};

use crate::backend::{DeviceBackend, DeviceOptions, RuntimeConstraints};
use crate::model::capability::GpuCapabilities;
use crate::model::error::GpuError;
use crate::model::handles::AdapterId;
use crate::model::identity::GpuAdapterInfo;
use crate::queue::QueueMap;
use crate::reference::execute::ReferenceExecution;
use crate::reference::memory::{ReferenceRing, objects_of};
use crate::reference::readback::ReferenceReadback;
use crate::reference::retire::ReferenceObjects;
use crate::system::find_adapter;

/// A device of the reference backend: the adapter it simulates, the capabilities it was
/// opened with and the options it read. Each holds its own state; nothing is shared between
/// two of them.
#[derive(Debug)]
pub struct ReferenceDevice {
    /// Its native objects, their counters and their cases: given back before its own state.
    pub(super) objects: ReferenceObjects,
    /// Its upload ring.
    pub(super) ring: ReferenceRing,
    /// What executes its batches and wakes its waits.
    pub(super) execution: ReferenceExecution,
    /// Its rings of reading back.
    pub(super) readback: ReferenceReadback,
    adapter: AdapterId,
    capabilities: GpuCapabilities,
    runtime: Option<RuntimeConstraints>,
    /// What a test sets it to do otherwise than a plain device.
    #[cfg(test)]
    pub(super) trial: ReferenceTrial,
}

/// For the tests: how the reference makes its heaps and what its service point says, set as a
/// realization would do it.
#[cfg(test)]
#[derive(Debug, Default)]
pub(crate) struct ReferenceTrial {
    /// The step a heap is rounded up to; 0: none.
    heap_round: AtomicU64,
    /// The bytes a heap is made past its footprint.
    heap_past: AtomicU64,
    /// The refusal the next service point returns.
    growth_refused: Mutex<Option<GrowthRefusal>>,
    /// The hold of the epochs every service point returns, and the instant it was set: its time
    /// held grows from then, as a realization measures it.
    epochs_held: Mutex<Option<(EpochHold, Instant)>>,
}

#[cfg(test)]
impl ReferenceTrial {
    /// The step a heap is rounded up to, at least 1.
    pub(super) fn heap_round(&self) -> u64 {
        self.heap_round.load(Ordering::SeqCst).max(1)
    }

    /// The footprint of a heap of `bytes`: rounded up to its step.
    pub(super) fn heap_footprint(&self, bytes: u64) -> u64 {
        bytes.next_multiple_of(self.heap_round())
    }

    /// The bytes a heap is made past its footprint.
    pub(super) fn heap_made_past(&self) -> u64 {
        self.heap_past.load(Ordering::SeqCst)
    }

    /// What the service point says: the refusal set, once; the hold of the epochs set, its time
    /// held grown since it was set.
    fn service_note(&self) -> ServiceNote {
        let epochs_held = *self
            .epochs_held
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        ServiceNote {
            growth_refused: self
                .growth_refused
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .take(),
            epochs_held: epochs_held.map(|(hold, set)| EpochHold {
                held: NanoDuration(
                    hold.held.0.saturating_add(
                        u64::try_from(set.elapsed().as_nanos()).unwrap_or(u64::MAX),
                    ),
                ),
                ..hold
            }),
            // Its resources are ready at their creation.
            made_ready: false,
        }
    }
}

impl ReferenceDevice {
    /// For the tests: the slots of its table of native objects ever taken once.
    #[cfg(test)]
    pub(crate) fn fresh_taken(&self) -> u32 {
        self.objects.fresh_taken()
    }

    /// The adapter it simulates.
    pub fn adapter(&self) -> AdapterId {
        self.adapter
    }

    /// The capabilities it opened: what the system chose, exactly.
    pub fn capabilities(&self) -> &GpuCapabilities {
        &self.capabilities
    }

    /// What a headset's runtime imposed at its opening.
    pub fn runtime(&self) -> Option<&RuntimeConstraints> {
        self.runtime.as_ref()
    }

    /// What its service point says: nothing, as it grants the parts it is asked.
    #[cfg(not(test))]
    pub(super) fn service_note(&self) -> ServiceNote {
        ServiceNote::default()
    }

    /// What its service point says: the refusal a test set, once.
    #[cfg(test)]
    pub(super) fn service_note(&self) -> ServiceNote {
        self.trial.service_note()
    }

    /// For the tests: a heap is rounded up to `step` bytes, a power of two (its footprint), and
    /// made of `past` bytes more.
    #[cfg(test)]
    pub(crate) fn make_heaps(&self, step: u64, past: u64) {
        self.trial.heap_round.store(step, Ordering::SeqCst);
        self.trial.heap_past.store(past, Ordering::SeqCst);
    }

    /// For the tests: every service point from now on says the epochs held as `hold` says, its
    /// time held growing from now; `None`: they advance.
    #[cfg(test)]
    pub(crate) fn hold_epochs(&self, hold: Option<EpochHold>) {
        *self
            .trial
            .epochs_held
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = hold.map(|hold| (hold, Instant::now()));
    }

    /// For the tests: the next service point returns `refusal`.
    #[cfg(test)]
    pub(crate) fn refuse_growth_once(&self, refusal: GrowthRefusal) {
        *self
            .trial
            .growth_refused
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(refusal);
    }
}

impl DeviceBackend for ReferenceDevice {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn set_watch_slice(&self, _slice_us: u32) {
        // The reference never waits by slices: its waits are woken by the queues they await.
    }
}

/// Opens a device on `adapter`, one of `adapters`, as `capabilities` chose it.
pub(super) fn open(
    adapters: &[GpuAdapterInfo],
    adapter: AdapterId,
    capabilities: &GpuCapabilities,
    options: &DeviceOptions,
) -> Result<Box<dyn DeviceBackend>, GpuError> {
    find_adapter(adapters, adapter)?;
    let max_rings = options.watch.max_rings()?;
    let (objects, ring, sizes) = objects_of(capabilities, &options.objects, max_rings)?;
    // The ranks of the execution are those of the table of native objects, one writing.
    let execution = ReferenceExecution::new(
        QueueMap::of(capabilities).native_count(),
        objects.capacity(),
        sizes.images_in_flight,
        options.tapes.max_per_queue()?,
        options.tapes.background_reserves()?,
        options.tapes.kept_tapes()?,
    );
    Ok(Box::new(ReferenceDevice {
        objects,
        ring,
        execution,
        readback: ReferenceReadback::new(max_rings),
        adapter,
        capabilities: *capabilities,
        runtime: options.runtime.clone(),
        #[cfg(test)]
        trial: ReferenceTrial::default(),
    }))
}
