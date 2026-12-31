//! The opening of a device of the reference backend.

use core::any::Any;
use core::num::NonZeroUsize;
#[cfg(test)]
use core::sync::atomic::AtomicU64;
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
use core::sync::atomic::Ordering;
#[cfg(test)]
use std::sync::Mutex;
#[cfg(test)]
use t3dd_base::sync::MutexThroughPoison;

#[cfg(test)]
use std::time::Instant;

#[cfg(test)]
use t3dd_base::NanoDuration;

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
use core::sync::atomic::{AtomicBool, AtomicU32};
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
use std::sync::{Arc, OnceLock, Weak};

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
use crate::device::GpuDevice;
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
use crate::retire::ServiceReport;

use crate::backend::objects::ServiceNote;
#[cfg(test)]
use crate::backend::objects::{EpochHold, GrowthRefusal};

use crate::backend::objects::NativeSlot;
use crate::backend::{DeviceBackend, DeviceOptions, RuntimeConstraints};
use crate::model::capability::GpuCapabilities;
use crate::model::error::GpuError;
use crate::model::handles::AdapterId;
use crate::model::identity::DriverIdentity;
use crate::model::identity::GpuAdapterInfo;
use crate::pipeline::cache::CacheLoad;
use crate::pipeline::desc::{PipelineDesc, SIGNATURE_BYTES, SealedArtifact, VerifiedPackage};
use crate::queue::QueueMap;
use crate::reference::execute::ReferenceExecution;
use crate::reference::memory::{ReferenceRing, objects_of};
use crate::reference::pipeline::ReferencePipelines;
use crate::reference::readback::ReferenceReadback;
use crate::reference::retire::ReferenceObjects;
use crate::reference::timing::ReferenceTiming;
use crate::retire::widen;
use crate::settings::pipeline::GpuPipelineCacheSettings;
use crate::system::find_adapter;
use crate::timing::{ClockSample, GpuTimestamp};
use t3dd_base::MonotonicClock;

/// A device of the reference backend: the adapter it simulates, the capabilities it was
/// opened with and the options it read. Each holds its own state; nothing is shared between
/// two of them.
#[derive(Debug)]
pub struct ReferenceDevice {
    /// Its pipelines and the cache of its driver.
    pub(crate) pipelines: ReferencePipelines,
    /// Its native objects, their counters and their cases: given back before its own state.
    pub(super) objects: ReferenceObjects,
    /// Its upload ring.
    pub(super) ring: ReferenceRing,
    /// What executes its batches and wakes its waits.
    pub(super) execution: ReferenceExecution,
    /// Its rings of reading back.
    pub(super) readback: ReferenceReadback,
    /// Its invented clock of the card and the timestamps its execution writes.
    pub(super) timing: ReferenceTiming,
    adapter: AdapterId,
    capabilities: GpuCapabilities,
    runtime: Option<RuntimeConstraints>,
    /// What a test sets it to do otherwise than a plain device.
    #[cfg(test)]
    pub(super) trial: ReferenceTrial,
    /// What a test of another program of the crate sets it to do otherwise than a plain device.
    #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
    pub(super) levers: ReferenceLevers,
}

/// For the tests of the programs of the crate: two paths no realization takes on purpose, a
/// `retire` refused and a service point asked from inside the service of the realization, set from
/// the outside as `ReferenceTrial` sets the others. Under the two barriers of the rule of the test
/// aids (docs/regles/07-conventions-rust.md): a shipped build, without debug assertions, has
/// neither the fields nor their reads.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
#[derive(Debug, Default)]
pub(super) struct ReferenceLevers {
    /// Whether the next `retire` is refused.
    refuse_retire: AtomicBool,
    /// The device each service point serves from inside, once set.
    serve_inside: OnceLock<Weak<GpuDevice>>,
    /// The service points asked from inside that found the first one running.
    found_running: AtomicU32,
    /// Whether its surfaces announce a chain without 8-bit BGRA, from their next making or read
    /// of their capabilities.
    pub(super) rgba_only: Arc<AtomicBool>,
    /// The display of its surfaces, whose updates a test says.
    pub(super) display: Arc<crate::reference::surface::ReferenceDisplay>,
}

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
impl ReferenceLevers {
    /// Whether this `retire` is refused, the lever then put down: one load, the exchange made
    /// only when it says so.
    pub(super) fn retire_refused(&self) -> bool {
        // Relaxed: a lever set by the thread of the test before the call it refuses.
        self.refuse_retire.load(Ordering::Relaxed)
            && self.refuse_retire.swap(false, Ordering::Relaxed)
    }

    /// Asks a service point of the device set, from inside this one, and counts it when it found
    /// this one running: everything it says is what a service point says then, the requests
    /// waiting aside. Nothing when no device is set, or when it is gone. The count holds because
    /// this runs inside the service of the realization, which `serve_objects` calls under its
    /// lock: the nested call can only find that lock taken.
    pub(super) fn serve_inside(&self) {
        let Some(device) = self.serve_inside.get().and_then(Weak::upgrade) else {
            return;
        };
        let nested = device.serve_objects();
        if nested
            == (ServiceReport {
                waiting: nested.waiting,
                ..ServiceReport::default()
            })
        {
            // Relaxed: a count the test reads once the service points are done.
            self.found_running.fetch_add(1, Ordering::Relaxed);
        }
    }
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
        let epochs_held = *self.epochs_held.locked();
        ServiceNote {
            growth_refused: self.growth_refused.locked().take(),
            epochs_held: epochs_held.map(|(hold, set)| EpochHold {
                held: NanoDuration(
                    hold.held
                        .0
                        .saturating_add(NanoDuration::from_duration(set.elapsed()).0),
                ),
                ..hold
            }),
            // Its resources are ready at their creation.
            made_ready: false,
        }
    }
}

impl ReferenceDevice {
    /// For the tests: widens each sample of its two clocks by `nanos`, as a reading of the clock
    /// of a card through the kernel would.
    #[cfg(test)]
    pub(crate) fn widen_clock_samples(&self, nanos: u64) {
        self.timing.widen_samples(nanos);
    }

    /// For the tests: the samples of its two clocks taken since the opening.
    #[cfg(test)]
    pub(crate) fn clock_samples(&self) -> u64 {
        self.timing.samples()
    }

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
        *self.trial.epochs_held.locked() = hold.map(|hold| (hold, Instant::now()));
    }

    /// For the tests: the next service point returns `refusal`.
    #[cfg(test)]
    pub(crate) fn refuse_growth_once(&self, refusal: GrowthRefusal) {
        *self.trial.growth_refused.locked() = Some(refusal);
    }
}

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
impl ReferenceDevice {
    /// For the tests: the next `retire` returns `gpu.native_refused` (`a retirement`), once.
    pub fn refuse_next_retire(&self) {
        // Relaxed: read by the next `retire`, which the thread of the test calls after it.
        self.levers.refuse_retire.store(true, Ordering::Relaxed);
    }

    /// For the tests: each service point of this realization first asks one of `device` (the
    /// device opened on it), which finds it running; set once, a second device is not taken.
    /// The realization counts those calls; the test asserts on the count
    /// (`services_found_running`). Whether `device` was taken: `false` once one is set.
    pub fn serve_from_inside_service(&self, device: Weak<GpuDevice>) -> bool {
        // Set once: a second device would not be the one opened on this realization.
        self.levers.serve_inside.set(device).is_ok()
    }

    /// For the tests: its surfaces announce, from their next making or read of their
    /// capabilities (`GpuSurface::reread_capabilities`), a chain without 8-bit BGRA, as some
    /// systems give (`on`), or every format of the reference again: a system that changes what
    /// a surface carries (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (h)).
    pub fn announce_rgba_only(&self, on: bool) {
        // Relaxed: read by the next making or read, which the thread of the test orders after it.
        self.levers.rgba_only.store(on, Ordering::Relaxed);
    }

    /// For the tests: its surfaces can have a display link (`on`) from their next one, whose updates
    /// the test says (`display_update`).
    pub fn link_display(&self, on: bool) {
        self.levers.display.linked.store(on, Ordering::SeqCst);
    }

    /// For the tests: an update of the display to show at `target`, given to every link not paused.
    /// How many took it.
    pub fn display_update(&self, target: t3dd_base::Nanos) -> usize {
        self.levers.display.update(target)
    }

    /// For the tests: its display plugged again, as one that wakes: no update reaches a link made
    /// before, until it is made anew.
    pub fn plug_display_again(&self) {
        self.levers.display.plug_again();
    }

    /// For the tests: the display links that live, whether each is paused and its latency.
    pub fn display_links(&self) -> Vec<(bool, u8)> {
        self.levers.display.links()
    }

    /// For the tests: the service points asked from inside a service of this realization that
    /// found it running.
    pub fn services_found_running(&self) -> u32 {
        // Relaxed: read once the service points are done, on the thread that ran them.
        self.levers.found_running.load(Ordering::Relaxed)
    }
}

impl DeviceBackend for ReferenceDevice {
    fn as_any(&self) -> &dyn Any {
        self
    }

    fn set_watch_slice(&self, _slice_us: u32) {
        // The reference never waits by slices: its waits are woken by the queues they await.
    }

    fn has_layouts(&self) -> bool {
        // The reference holds no layout: an image is read as written.
        false
    }

    fn verify_package(
        &self,
        table: &[u8],
        signature: &[u8; SIGNATURE_BYTES],
    ) -> Result<VerifiedPackage, GpuError> {
        crate::reference::seal::verify_package(table, signature)
    }

    fn create_pipeline(&self, desc: &PipelineDesc<'_>) -> Result<NativeSlot, GpuError> {
        let slot = self
            .pipelines
            .create(desc, &self.capabilities, &self.objects)?;
        let compute = matches!(desc.kind, crate::PipelineKind::Compute { .. });
        self.execution.note_pipeline(slot, compute);
        Ok(slot)
    }

    fn pipeline_bytes(&self, native: NativeSlot) -> Option<u64> {
        self.objects.pipeline_bytes(native)
    }

    fn load_sealed_archive(&self, archive: &SealedArtifact<'_>) -> Result<(), GpuError> {
        self.pipelines.load_archive(archive, &self.capabilities)
    }

    fn makes_stencil_and_samples(&self) -> bool {
        // As the realization of each column does today: Metal's makes neither until its lot
        // (`metal-gabarit-echantillons`,
        // `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
        // §14, lot `metal-gabarit-echantillons`).
        self.capabilities.profile().column != crate::model::identity::ApiFamily::Metal
    }

    fn load_pipeline_cache(
        &self,
        identity: &DriverIdentity,
        settings: &GpuPipelineCacheSettings,
    ) -> CacheLoad {
        self.pipelines.load_cache(identity, settings)
    }

    fn store_pipeline_cache(
        &self,
        identity: &DriverIdentity,
        settings: &GpuPipelineCacheSettings,
    ) -> Result<u64, GpuError> {
        self.pipelines.store_cache(identity, settings)
    }

    fn calibrate_clocks(&self, clock: &MonotonicClock) -> Result<ClockSample, GpuError> {
        let (before, gpu_ticks, after) = self.timing.sample(clock);
        Ok(ClockSample {
            gpu_ticks,
            before,
            after,
            period: ReferenceTiming::period().ok_or(GpuError::PathBlocked {
                capability: "timing",
                reason: "the invented clock states no period",
            })?,
        })
    }

    fn take_timestamps(&self, out: &mut [GpuTimestamp]) -> usize {
        self.timing.take(&self.objects, out)
    }

    fn timestamps_lost(&self) -> u64 {
        self.timing.lost()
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
    let natives = QueueMap::of(capabilities).native_count();
    // The timestamps of the images in flight, `gpu.readback.slots` each, per native queue.
    let timestamps =
        widen(options.watch.readback_slots()?.get()).saturating_mul(widen(sizes.images_in_flight));
    // The ranks of the execution are those of the table of native objects, one writing.
    let execution = ReferenceExecution::new(
        natives,
        objects.capacity(),
        sizes.images_in_flight,
        options.tapes.max_per_queue()?,
        options.image_case_bound()?,
        options.tapes.background_reserves()?,
        options.tapes.kept_tapes()?,
    )?
    .checking_declared(
        options
            .validate
            .declared_accesses
            .then(|| crate::verify::entry::declared_entry_places(options))
            .transpose()?
            .map(|places| t3dd_base::saturated_u32(places.uses)),
    );
    Ok(Box::new(ReferenceDevice {
        pipelines: ReferencePipelines::new(options.pipelines.cache_folder.clone()),
        objects,
        ring,
        execution,
        readback: ReferenceReadback::new(max_rings),
        timing: ReferenceTiming::new(
            natives,
            NonZeroUsize::new(timestamps).unwrap_or(NonZeroUsize::MIN),
        ),
        adapter,
        capabilities: *capabilities,
        runtime: options.runtime.clone(),
        #[cfg(test)]
        trial: ReferenceTrial::default(),
        #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
        levers: ReferenceLevers::default(),
    }))
}
