//! The objects of a device of Metal (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/004-gpu-memoire-gpu-genres-tas-sous-allo.md` §3.8, §3.12; F5, F6, F7, F11, F12):
//! heaps, buffers and textures, placed or of their own, views, the upload ring and its regions,
//! their retirement and their release after the counters.

use core::sync::atomic::{AtomicU32, Ordering};
use core::time::Duration;
use std::sync::{Arc, Condvar, Mutex};

use t3dd_base::NanoDuration;
use t3dd_base::sync::{CondvarThroughPoison, MutexThroughPoison};
use t3dd_gpu::{
    BufferDesc, CreateRequest, EpochHold, Footprint, GpuError, GpuHandleSettings, GpuTableSettings,
    MemoryReading, NativePlacement, NativeQueue, NativeSlot, NativeTableReading, NativeWait,
    NotYet, ObjectBackend, RegionOutcome, Released, ResourceDesc, ServiceNote, TextureDesc,
    TextureUsage, UploadBytes, ViewResource,
};
use t3dd_metal_bridge as bridge;

use crate::device::{MetalDevice, blocked, refusal};
use crate::table::{BufferShape, Found, HeldUpload, Native, widen};

/// Fixed (structure): the refusal of a region asked before the device made its upload ring.
pub(crate) const NO_RING: GpuError = GpuError::UsageMismatch {
    what: "a region of an upload ring not made",
};

/// The service point taken from its queue of one place, if it was there, given back to it when
/// this goes, a panic included: a thread that waits for it never waits for ever.
pub(crate) struct ServicePointHeld<'d> {
    /// Its device: its queue of one place, and the sleep of the threads that wait for it.
    device: &'d MetalDevice,
    /// The service point, if it was taken.
    pub(crate) point: Option<bridge::ServicePoint>,
}

impl Drop for ServicePointHeld<'_> {
    /// Back to its queue, then a wake of the threads that sleep for it, only if one does: one
    /// atomic read when nobody waits, and never a lock (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 7).
    fn drop(&mut self) {
        if let Some(point) = self.point.take() {
            // Taken from this queue of one place: the push never fails.
            let _ = self.device.service.push(point);
            if self.device.service_sleep.waiters.load(Ordering::Acquire) != 0 {
                self.device.service_sleep.wake.notify_all();
            }
        }
    }
}

/// The sleep of the threads that wait for the service point: a creation of a heap, off the
/// image. Made at the opening.
#[derive(Debug, Default)]
pub(crate) struct ServiceSleep {
    /// The threads that sleep or are about to.
    waiters: AtomicU32,
    /// The lock of the sleep, taken by the waiter alone, never by the giver nor by the service
    /// point.
    lock: Mutex<()>,
    /// The wake of the waiters.
    wake: Condvar,
}

/// A heap made and not made resident yet, given back at once by its device when this goes with
/// it still here (a refusal of its residency, a panic included): its anchor and its count never
/// lost (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1).
struct NewHeapHeld<'a> {
    device: &'a bridge::BridgeDevice,
    heap: Option<bridge::NewHeap>,
}

impl Drop for NewHeapHeld<'_> {
    /// A refusal of the giving back, a heap of another device, never comes: the heap is of this
    /// one; it would let the heap go, its anchor counted in the slots of the table.
    fn drop(&mut self) {
        if let Some(heap) = self.heap.take() {
            let _ = self.device.give_back_new_heap(heap);
        }
    }
}

#[cfg(test)]
std::thread_local! {
    /// Set by a test: the next creation of a heap on this thread panics between its making and
    /// its residency.
    pub(crate) static PANIC_BEFORE_RESIDENCY: core::cell::Cell<bool> =
        const { core::cell::Cell::new(false) };
    /// The turns of the waits for the service point on this thread.
    pub(crate) static SERVICE_WAIT_TURNS: core::cell::Cell<u32> =
        const { core::cell::Cell::new(0) };
}

/// The description of a buffer for the boundary: its uses and its kind as the layer says them,
/// the words both share.
fn buffer_of(desc: &BufferDesc, upload_ring: bool) -> bridge::BufferDesc {
    bridge::BufferDesc {
        bytes: desc.bytes,
        kind: desc.kind,
        usage: desc.usage,
        upload_ring,
    }
}

/// The description of a texture for the boundary, which makes 2D textures of one level, one
/// layer and one sample; a transient one is memory of tiles, of a later lot.
fn texture_of(desc: &TextureDesc) -> Result<bridge::TextureDesc, GpuError> {
    if desc.mips != 1 || desc.layers != 1 || desc.samples != 1 {
        return Err(blocked("texture_levels_layers_samples"));
    }
    if desc.usage.contains(TextureUsage::TRANSIENT) {
        return Err(blocked("tile_memory"));
    }
    Ok(bridge::TextureDesc {
        width: desc.width,
        height: desc.height,
        format: desc.format,
        usage: desc.usage,
        kind: desc.kind,
    })
}

impl MetalDevice {
    /// Places the object of `request` into the heap `heap` by `place`, with its placer: a
    /// placement into the same heap on another thread waits for this one. A creation, off the
    /// image: the lock is never taken on the path of an image.
    fn place<R>(
        &self,
        request: &CreateRequest<'_>,
        heap: NativeSlot,
        place: impl FnOnce(&mut bridge::HeapCreator) -> Result<R, bridge::BridgeError>,
    ) -> Result<R, GpuError> {
        let held = self.objects().live(heap, "a heap")?;
        let Some(Native::Heap { creator, .. }) = held.as_deref() else {
            return Err(GpuError::UsageMismatch {
                what: "a placement into an object that is not a heap",
            });
        };
        let mut placer = creator.locked();
        let taken = placer
            .as_mut()
            .ok_or(GpuError::UseAfterDestroy { object: "a heap" })?;
        place(taken).map_err(|error| self.refused(request, error))
    }

    /// The service point, taken from its queue of one place, held for its use alone.
    pub(crate) fn hold_service_point(&self) -> ServicePointHeld<'_> {
        ServicePointHeld {
            device: self,
            point: self.service.pop(),
        }
    }

    /// Runs `with` on the service point if no other thread holds it, and gives it back after,
    /// a panic included: what `with` returned, or `None`.
    fn try_with_service_point<R>(
        &self,
        with: impl FnOnce(&mut bridge::ServicePoint) -> R,
    ) -> Option<R> {
        self.hold_service_point().point.as_mut().map(with)
    }

    /// Runs `with` on the service point, and gives it back after, a panic included: a creation
    /// of a heap waits, off the image, for the service in progress on another thread to give it
    /// back, which every holder does. The waiter counts itself, reads the point again, and, held,
    /// sleeps on the wake of the device, at most a slice of `gpu.watch.metal_slice_us`: a wake lost
    /// in the race between the read and the sleep costs at most a slice, off the image
    /// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 7).
    pub(crate) fn wait_with_service_point<R>(
        &self,
        with: impl FnOnce(&mut bridge::ServicePoint) -> R,
    ) -> R {
        let sleep = &self.service_sleep;
        loop {
            #[cfg(test)]
            SERVICE_WAIT_TURNS.with(|turns| turns.set(turns.get().saturating_add(1)));
            let mut held = self.hold_service_point();
            if let Some(point) = held.point.as_mut() {
                return with(point);
            }
            drop(held);
            sleep.waiters.fetch_add(1, Ordering::AcqRel);
            let mut held = self.hold_service_point();
            if let Some(point) = held.point.as_mut() {
                sleep.waiters.fetch_sub(1, Ordering::AcqRel);
                return with(point);
            }
            drop(held);
            let slice = Duration::from_micros(self.watch.slice_us());
            let locked = sleep.lock.locked();
            // Woken, timed out or poisoned alike: the loop reads the point again.
            drop(sleep.wake.wait_timeout_locked(locked, slice));
            sleep.waiters.fetch_sub(1, Ordering::AcqRel);
        }
    }

    /// The refusal of a full table for the object `request` makes, by the setting that sizes its
    /// kind.
    fn table_full(&self, request: &CreateRequest<'_>) -> GpuError {
        let sizes = &self.sizes;
        let (table, capacity, setting) = match request {
            CreateRequest::Heap(_) => ("heaps", sizes.max_heaps, GpuHandleSettings::MAX_HEAPS_NAME),
            CreateRequest::Buffer { .. } => return self.buffers_full(),
            CreateRequest::Texture { .. } => (
                "textures",
                sizes.max_textures,
                GpuHandleSettings::MAX_TEXTURES_NAME,
            ),
            CreateRequest::View { .. } | CreateRequest::UploadView { .. } => (
                "views",
                sizes.resource_slots,
                GpuTableSettings::RESOURCE_SLOTS_NAME,
            ),
            CreateRequest::Sampler { .. } => (
                "samplers",
                sizes.sampler_slots,
                GpuTableSettings::SAMPLER_SLOTS_NAME,
            ),
        };
        GpuError::TableFull {
            table,
            capacity,
            setting,
        }
    }

    /// The refusal of a full table of buffers: a buffer made, or the buffer of a ring of
    /// readback slots.
    pub(crate) fn buffers_full(&self) -> GpuError {
        GpuError::TableFull {
            table: "buffers",
            capacity: self.sizes.max_buffers,
            setting: GpuHandleSettings::MAX_BUFFERS_NAME,
        }
    }

    /// The refusal of the layer for a creation of `request` the boundary refused.
    fn refused(&self, request: &CreateRequest<'_>, error: bridge::BridgeError) -> GpuError {
        match error {
            bridge::BridgeError::TableFull => self.table_full(request),
            other => refusal(other),
        }
    }

    /// Makes the native object of `request`.
    fn make(&self, request: &CreateRequest<'_>) -> Result<Native, GpuError> {
        let refused = |error| self.refused(request, error);
        match *request {
            CreateRequest::Heap(desc) => {
                // The heap made first, the service point held for its residency alone: the
                // service of an image runs meanwhile. The wait for the service point never
                // fails, and its one refusal, a service point of another device or ended, never
                // comes with the device's own, live while the device is: the boundary has no
                // call that takes back a heap made and not made resident.
                let made = self
                    .bridge()
                    .create_heap(&bridge::HeapDesc {
                        bytes: desc.bytes,
                        kind: desc.kind,
                    })
                    .map_err(refused)?;
                let bytes = made.bytes();
                let mut held = NewHeapHeld {
                    device: self.bridge(),
                    heap: Some(made),
                };
                #[cfg(test)]
                if PANIC_BEFORE_RESIDENCY.with(|posed| posed.replace(false)) {
                    panic!("a panic posed between the making of a heap and its residency");
                }
                let creator = self.wait_with_service_point(|service| {
                    let heap = held.heap.take().ok_or(bridge::BridgeError::NotLive)?;
                    service
                        .make_resident(self.bridge(), heap)
                        .map_err(|(error, heap)| {
                            // Back to the guard, which gives it back to its device.
                            held.heap = Some(heap);
                            error
                        })
                });
                let creator = creator.map_err(refusal)?;
                Ok(Native::Heap {
                    creator: Mutex::new(Some(creator)),
                    bytes,
                })
            }
            CreateRequest::Buffer {
                desc,
                at,
                upload_ring: true,
            } => {
                if at.is_some() {
                    return Err(GpuError::UsageMismatch {
                        what: "an upload ring placed in a heap",
                    });
                }
                let ring = self
                    .bridge()
                    .create_upload_ring(&buffer_of(desc, true), self.upload_regions)
                    .map_err(refused)?;
                Ok(Native::Ring {
                    ring: Arc::new(HeldUpload::new(ring)),
                    shape: BufferShape {
                        bytes: desc.bytes,
                        usage: desc.usage,
                    },
                })
            }
            CreateRequest::Buffer { desc, at, .. } => {
                let native = buffer_of(desc, false);
                let slot = match at {
                    None => self.bridge().create_buffer(&native).map_err(refused)?,
                    Some(NativePlacement { heap, offset }) => {
                        self.place(request, heap, |creator| {
                            self.bridge().place_buffer(creator, &native, offset)
                        })?
                    }
                };
                Ok(Native::Buffer {
                    slot,
                    shape: BufferShape {
                        bytes: desc.bytes,
                        usage: desc.usage,
                    },
                })
            }
            CreateRequest::Texture { desc, at } => {
                let native = texture_of(desc)?;
                let slot = match at {
                    None => self.bridge().create_texture(&native).map_err(refused)?,
                    Some(NativePlacement { heap, offset }) => {
                        self.place(request, heap, |creator| {
                            self.bridge().place_texture(creator, &native, offset)
                        })?
                    }
                };
                Ok(Native::Texture {
                    slot,
                    extent: [desc.width, desc.height],
                    format: desc.format,
                    usage: desc.usage,
                    kind: desc.kind,
                })
            }
            CreateRequest::View {
                desc,
                resource,
                case,
            } => {
                let held = self.objects().live(resource, "the resource of a view")?;
                let named = match (desc.resource, held.as_deref()) {
                    (ViewResource::Buffer(_), Some(Native::Buffer { slot, .. }))
                    | (ViewResource::Texture(_), Some(Native::Texture { slot, .. })) => *slot,
                    _ => {
                        return Err(GpuError::UsageMismatch {
                            what: "a view of another sort than its resource",
                        });
                    }
                };
                let slot = self
                    .bridge()
                    .create_view(&bridge::ViewDesc {
                        resource: named,
                        case: case.0,
                        writable: desc.writable,
                    })
                    .map_err(refused)?;
                Ok(Native::View { slot })
            }
            CreateRequest::UploadView {
                ring,
                offset,
                bytes,
                case,
            } => {
                let held = self.objects().live(ring, "the ring of a view")?;
                let Some(Native::Ring { ring, .. }) = held.as_deref() else {
                    return Err(GpuError::UsageMismatch {
                        what: "a view of a region of a buffer that is not an upload ring",
                    });
                };
                // The memory of the ring is the processor's: a view of it is read alone.
                let slot = self
                    .bridge()
                    .create_view_of_part(
                        &bridge::ViewDesc {
                            resource: ring.ring.slot(),
                            case: case.0,
                            writable: false,
                        },
                        bridge::ViewPart { offset, bytes },
                    )
                    .map_err(refused)?;
                Ok(Native::View { slot })
            }
            CreateRequest::Sampler { desc, case } => {
                let slot = self
                    .bridge()
                    .create_sampler(desc, case.0)
                    .map_err(refused)?;
                Ok(Native::Sampler { slot })
            }
        }
    }

    /// `region`, checked against the regions of the upload ring, as a rank of the boundary.
    fn region(&self, region: u32) -> Result<usize, GpuError> {
        let rank = widen(region);
        if rank < self.upload_regions.get() {
            Ok(rank)
        } else {
            Err(GpuError::OutOfBounds {
                what: "a region of the upload ring",
            })
        }
    }

    /// `ObjectBackend::upload_write`, and the slot of the boundary of the ring the slice was taken
    /// from, read once with it: what the pushed data of a tape names
    /// (`MetalDevice::push_data`).
    ///
    /// # Errors
    ///
    /// Those of `ObjectBackend::upload_write`.
    pub(crate) fn write_upload(
        &self,
        region: u32,
        bytes: u64,
        write: &mut dyn FnMut(&mut UploadBytes<'_>),
    ) -> Result<(bridge::NativeSlot, u64), GpuError> {
        let region = self.region(region)?;
        let ring = self.upload.load();
        let Some(ring) = ring.as_deref() else {
            return Err(NO_RING);
        };
        let asked = usize::try_from(bytes).map_err(|_| GpuError::UploadFull {
            asked: bytes,
            left: 0,
        })?;
        // The one count of a slice is the boundary's: its word counts it live, and its position
        // the bytes taken (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 3).
        let mut slice = ring
            .ring
            .upload_slice(region, asked)
            .map_err(|refused| match refused {
                bridge::SliceRefused::Full(full) => GpuError::UploadFull {
                    asked: bytes,
                    left: u64::try_from(full.remaining).unwrap_or(u64::MAX),
                },
                bridge::SliceRefused::NotOpen => GpuError::UsageMismatch {
                    what: "a slice of a region not open",
                },
                bridge::SliceRefused::OutOfBounds => GpuError::OutOfBounds {
                    what: "the live slices of a region",
                },
            })?;
        write(&mut UploadBytes::mapped(slice.bytes()));
        Ok((ring.ring.slot(), slice.offset()))
    }
}

impl ObjectBackend for MetalDevice {
    fn create(&self, request: &CreateRequest<'_>) -> Result<NativeSlot, GpuError> {
        let rank = self
            .objects()
            .reserve()
            .ok_or_else(|| self.table_full(request))?;
        match self.make(request) {
            Ok(native) => {
                // The first upload ring of the device is the one its slices come from; a later
                // one waits for `switch_upload_ring`.
                if let Native::Ring { ring, .. } = &native
                    && self.upload.load().is_none()
                {
                    self.upload.store(Some(Arc::clone(ring)));
                }
                // A buffer or a texture a pass of an image may name, not ready at its creation:
                // the next service point makes it ready and says so. Counted after the boundary
                // put it in the set the service point commits.
                let awaits = matches!(native, Native::Buffer { .. } | Native::Texture { .. })
                    && native
                        .bridge_slot()
                        .is_some_and(|slot| !self.bridge().is_ready(slot).unwrap_or(true));
                if awaits {
                    self.awaiting_ready.fetch_add(1, Ordering::SeqCst);
                }
                Ok(self.objects().fill(rank, native))
            }
            Err(error) => {
                self.objects().unreserve(rank);
                Err(error)
            }
        }
    }

    fn retire(&self, slot: NativeSlot) -> Result<(), GpuError> {
        let held = self.objects().live(slot, "an object")?;
        self.objects().mark_retiring(slot)?;
        // A heap is given back through its placer: nothing of the boundary to mark.
        let retired = held
            .as_deref()
            .and_then(Native::bridge_slot)
            .map_or(Ok(()), |native| self.bridge().retire(native));
        // Its release is tried only once the boundary took the retirement.
        self.objects().end_marking(slot, retired.is_ok());
        retired.map_err(refusal)
    }

    fn release(&self, slot: NativeSlot) -> Result<Released, NotYet> {
        let held = match self.objects().find(slot) {
            Found::Live(held) => held,
            Found::OtherDevice | Found::Stale => return Ok(Released::Gone),
        };
        if !self.objects().is_retiring(slot) {
            return Err(NotYet);
        }
        // The service point held by another thread: the release comes again.
        let outcome = self.try_with_service_point(|service| match held.as_deref() {
            // Never waited for: a placement in progress makes the release come again.
            Some(Native::Heap { creator, .. }) => match creator.try_locked() {
                Some(mut placer) => release_heap(self.bridge(), service, &mut placer),
                None => Err(NotYet),
            },
            Some(native) => match native.bridge_slot() {
                Some(bridge_slot) => match service.release(self.bridge(), bridge_slot) {
                    // Given back now, or already (stale): the cell goes.
                    Ok(())
                    | Err(bridge::ReleaseRefusal::Refused(bridge::BridgeError::StaleHandle)) => {
                        Ok(Released::Gone)
                    }
                    Err(bridge::ReleaseRefusal::NotYet(bridge::NotYet::StepPoint))
                        if native.two_steps() && self.objects().note_first_step(slot) =>
                    {
                        Ok(Released::Nulled)
                    }
                    // Any other refusal leaves the object to the boundary: the cell stays, never
                    // given back before the boundary gave its object back.
                    Err(bridge::ReleaseRefusal::NotYet(_) | bridge::ReleaseRefusal::Refused(_)) => {
                        Err(NotYet)
                    }
                },
                None => Ok(Released::Gone),
            },
            None => Ok(Released::Gone),
        });
        let outcome = outcome.unwrap_or(Err(NotYet));
        let pipeline = matches!(held.as_deref(), Some(Native::Pipeline { .. }));
        drop(held);
        if outcome == Ok(Released::Gone) {
            if pipeline {
                self.pipelines_alive.give();
            }
            self.objects().remove(slot);
            self.image_cases.note_destroyed();
        }
        outcome
    }

    fn service(&self) -> ServiceNote {
        // The service point held by another thread: nothing to do nor to say here.
        self.try_with_service_point(|service| {
            // The resources made before this service point, which it makes ready; those made
            // after the read wait for the next one.
            let taken = self.awaiting_ready.swap(0, Ordering::SeqCst);
            // A second caller of the epochs returns at once: nothing to say here.
            let report = service.service(self.bridge()).ok();
            let made_ready = made_ready_by(&self.awaiting_ready, taken, report.is_some());
            self.rings.release_pending(self.bridge(), service);
            // The reserves of image a growth of the workers asked, off the image (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md
            // ` `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1, `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4): refused, the parts made are
            // kept, the image takes those, encoded more in series, and the layer says it.
            ServiceNote {
                growth_refused: self.image_cases.grow(
                    self.bridge(),
                    &self.queues,
                    self.pools_per_queue.get(),
                ),
                epochs_held: report.and_then(epochs_held_of),
                made_ready,
            }
        })
        .unwrap_or_default()
    }

    fn is_ready(&self, slot: NativeSlot) -> bool {
        match self.objects().find(slot) {
            Found::Live(held) => held
                .as_deref()
                .and_then(Native::bridge_slot)
                .is_none_or(|native| self.bridge().is_ready(native).unwrap_or(false)),
            Found::OtherDevice | Found::Stale => false,
        }
    }

    fn completed(&self, queue: NativeQueue) -> u64 {
        self.native_queue(queue)
            .map_or(0, |native| self.bridge().completed(native))
    }

    fn footprint(&self, resource: ResourceDesc<'_>) -> Result<Footprint, GpuError> {
        let desc = match resource {
            ResourceDesc::Buffer(desc) => bridge::ResourceDesc::Buffer(buffer_of(desc, false)),
            ResourceDesc::Texture(desc) => bridge::ResourceDesc::Texture(texture_of(desc)?),
            ResourceDesc::Heap(desc) => {
                // The rule Metal is known to round a heap by: to the page of the system read at
                // the opening; the layer compares it with the bytes made (`heap_bytes`).
                let step = self.bridge().heap_round_bytes().max(1);
                let bytes = desc.bytes.checked_next_multiple_of(step).ok_or(
                    GpuError::InvalidDescription {
                        reason: "a heap past the largest size",
                    },
                )?;
                return Ok(Footprint { bytes, align: step });
            }
        };
        self.bridge().resource_footprint(&desc).map_err(refusal)
    }

    fn heap_bytes(&self, heap: NativeSlot) -> Result<u64, GpuError> {
        match self.objects().find(heap) {
            Found::Live(held) => match held.as_deref() {
                Some(Native::Heap { bytes, .. }) => Ok(*bytes),
                _ => Err(GpuError::UsageMismatch {
                    what: "the bytes of an object that is not a heap",
                }),
            },
            Found::OtherDevice => Err(GpuError::WrongDevice { object: "a heap" }),
            Found::Stale => Err(GpuError::StaleHandle { object: "a heap" }),
        }
    }

    fn memory(&self) -> MemoryReading {
        // F25: the budget and what the device holds, two messages, at the service point.
        let read = self.bridge().memory_budget();
        MemoryReading {
            budget_bytes: read.budget_bytes,
            used_bytes: Some(read.used_bytes),
        }
    }

    fn open_upload_region(
        &self,
        region: u32,
        after: Option<NativeWait>,
    ) -> Result<RegionOutcome, GpuError> {
        let region = self.region(region)?;
        let after = after
            .map(|wait| {
                self.native_wait(wait).map_err(|_| GpuError::OutOfBounds {
                    what: "a queue the device has not",
                })
            })
            .transpose()?;
        let ring = self.upload.load();
        let Some(ring) = ring.as_deref() else {
            return Err(NO_RING);
        };
        // The word of the region is the boundary's: a live slice, or a switch of the ring in
        // progress, makes it say not yet.
        ring.ring
            .begin_region(self.bridge(), region, after)
            .map_err(|error| self.wait_refusal(error, after.as_slice()))
    }

    fn upload_write(
        &self,
        region: u32,
        bytes: u64,
        write: &mut dyn FnMut(&mut UploadBytes<'_>),
    ) -> Result<u64, GpuError> {
        self.write_upload(region, bytes, write)
            .map(|(_, offset)| offset)
    }

    fn upload_taken(&self, region: u32) -> Result<u64, GpuError> {
        let region = self.region(region)?;
        // No ring made: nothing taken.
        self.upload.load().as_deref().map_or(Ok(0), |ring| {
            ring.ring
                .taken(region)
                .map(|taken| u64::try_from(taken).unwrap_or(u64::MAX))
                .map_err(refusal)
        })
    }

    fn upload_idle(&self) -> bool {
        // No ring made: a switch opens at once.
        self.upload
            .load()
            .as_deref()
            .is_none_or(|ring| ring.ring.idle())
    }

    fn switch_upload_ring(&self, ring: NativeSlot) -> Result<RegionOutcome, GpuError> {
        let held = self.objects().live(ring, "an upload ring")?;
        let Some(Native::Ring { ring, .. }) = held.as_deref() else {
            return Err(GpuError::UsageMismatch {
                what: "a buffer without the mark of the upload ring",
            });
        };
        // A ring retired never opens again: one switched out before is never switched back to,
        // refused before the ring in use is retired, as the reference refuses it.
        if ring.retired.load(Ordering::Acquire) {
            return Err(GpuError::UsageMismatch {
                what: "a switch to an upload ring retired",
            });
        }
        let current = self.upload.load();
        if let Some(current) = current.as_deref() {
            // Nor is the one in use.
            if core::ptr::eq(current, &**ring) {
                return Err(GpuError::UsageMismatch {
                    what: "a switch to the upload ring in use",
                });
            }
            // Retired once no slice of it lives: a slice alive leaves everything as it was.
            match current.ring.retire(self.bridge()).map_err(refusal)? {
                bridge::RetireOutcome::Retired => current.retired.store(true, Ordering::Release),
                bridge::RetireOutcome::NotYet => return Ok(RegionOutcome::NotYet),
            }
        }
        // Every region of the new ring is closed and never submitted; the ring before keeps its
        // memory until its native object is released.
        self.upload.store(Some(Arc::clone(ring)));
        Ok(RegionOutcome::Opened)
    }

    fn native_table(&self) -> NativeTableReading {
        // F1: two reads of the boundary, without a message to Metal.
        let (slots, spent_slots) = self.bridge().object_slots();
        NativeTableReading {
            // A count of places never past `u64`: the conversion saturates, it never fails.
            slots: u64::try_from(slots).unwrap_or(u64::MAX),
            spent_slots,
            reached_epoch: Some(self.bridge().reached_epoch()),
        }
    }

    fn boundary_word(&self, slot: NativeSlot) -> u64 {
        // Read only when the boundary judges the declared accesses: its word is read nowhere else.
        if !self.access_check {
            return 0;
        }
        match self.objects().find(slot) {
            Found::Live(held) => held
                .as_deref()
                .and_then(Native::bridge_slot)
                .map_or(0, bridge::NativeSlot::packed),
            Found::OtherDevice | Found::Stale => 0,
        }
    }
}

/// Whether a service point made ready resources made before it, `taken` of them read off the
/// count `awaiting` before it ran: only when it `served`. A service point refused made nothing
/// ready: `taken` goes back to the count, said by the next one that serves.
pub(crate) fn made_ready_by(awaiting: &AtomicU32, taken: u32, served: bool) -> bool {
    if !served {
        awaiting.fetch_add(taken, Ordering::SeqCst);
        return false;
    }
    taken > 0
}

/// Gives the heap of `placer` back by `service`, its placer kept on a refusal.
fn release_heap(
    device: &bridge::BridgeDevice,
    service: &mut bridge::ServicePoint,
    placer: &mut Option<bridge::HeapCreator>,
) -> Result<Released, NotYet> {
    let Some(taken) = placer.take() else {
        // Given back already.
        return Ok(Released::Gone);
    };
    match service.release_heap(device, taken) {
        Ok(()) => Ok(Released::Gone),
        Err((_, taken)) => {
            *placer = Some(taken);
            Err(NotYet)
        }
    }
}

/// The hold of the epochs a service point of the boundary read (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` amendment
/// 26 line 2 (c)): held by batches open since the instant the boundary saw them stop; `None`
/// when they advanced, and when the ring of the snapshots is full without a batch held, which is
/// the card late, said by `gpu.device.hung` past `gpu.watch.hang_ms`.
pub(crate) fn epochs_held_of(report: bridge::ServiceReport) -> Option<EpochHold> {
    if report.open_batches == 0 || report.snapshots_full {
        return None;
    }
    let since = report.blocked_since?;
    Some(EpochHold {
        epoch: report.epoch,
        held: NanoDuration::from_duration(since.elapsed()),
        open_batches: report.open_batches,
        open_background: report.open_background,
    })
}
