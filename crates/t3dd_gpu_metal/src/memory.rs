//! The objects of a device of Metal (`docs/design/gpu.md` §3.8, §3.12; F5, F6, F7, F11, F12):
//! heaps, buffers and textures, placed or of their own, views, the upload ring and its regions,
//! their retirement and their release after the counters.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError, TryLockError};

use crossbeam_queue::ArrayQueue;
use t3dd_gpu::{
    BufferDesc, BufferUsage, CreateRequest, Footprint, GpuError, MemoryKind, MemoryReading,
    NativePlacement, NativeQueue, NativeSlot, NativeWait, NotYet, ObjectBackend, RegionOutcome,
    Released, ResourceDesc, TextureDesc, TextureFormat, TextureUsage, UploadBytes, ViewResource,
};
use t3dd_metal_bridge as bridge;

use crate::device::{MetalDevice, refusal};
use crate::table::{BufferShape, Found, Native, widen};

/// Fixed (structure): the reason a path the boundary does not carry yet is refused with.
const LATER_LOT: &str = "not carried by the boundary of Metal yet";

/// Fixed (structure): the refusal of a region asked before the device made its upload ring.
const NO_RING: GpuError = GpuError::UsageMismatch {
    what: "a region of an upload ring not made",
};

/// Fixed (structure): the bits of the word of a region that count the writes in progress, its low
/// half.
const WRITERS_MASK: u64 = u32::MAX as u64;
/// Fixed (structure): where the state of a region starts in its word, above its writers.
const STATE_SHIFT: u32 = u32::BITS;
/// Fixed (structure): a region closed: no slice is taken until it opens.
const CLOSED: u64 = 0;
/// Fixed (structure): a region open for its turn: slices are taken.
const OPEN: u64 = 1;
/// Fixed (structure): the mark of a region held by an opening or by the switch of the ring, over
/// the state it had: no slice is taken, no other opening nor switch holds it.
const HELD: u64 = 2;

/// A region of the upload ring, as the layer sees it: its state and the writes in progress in one
/// word, and the bytes taken in its turn. The boundary keeps the word of its own region, which it
/// does not show: this one says whether the region is open, and when no write is in progress, so
/// that the ring switches and a region opens only without a slice alive.
#[derive(Debug)]
pub(crate) struct UploadRegion {
    /// Its state, shifted by [`STATE_SHIFT`], and its writes in progress.
    word: AtomicU64,
    /// The bytes taken in its turn, padding included.
    taken: AtomicU64,
}

/// A write in progress in a region, counted out of its word at its end.
struct Writing<'r>(&'r AtomicU64);

impl Drop for Writing<'_> {
    /// `Release`: the write of its slice happens before an opening or a switch that holds the
    /// region, whose compare-and-swap reads the count with `Acquire`.
    fn drop(&mut self) {
        self.0.fetch_sub(1, Ordering::Release);
    }
}

impl UploadRegion {
    /// A region closed, nothing taken.
    pub(crate) fn new() -> Self {
        Self {
            word: AtomicU64::new(CLOSED << STATE_SHIFT),
            taken: AtomicU64::new(0),
        }
    }

    /// Whether it is open, held by nobody.
    fn is_open(&self) -> bool {
        self.word.load(Ordering::Acquire) >> STATE_SHIFT == OPEN
    }

    /// Counts a write in progress on the region open: one compare-and-swap (`Acquire`, which sees
    /// the ring and the count its opening published).
    ///
    /// # Errors
    ///
    /// `gpu.usage_mismatch` for a region closed or held; `gpu.out_of_bounds` past the writes a
    /// word counts.
    fn enter(&self) -> Result<Writing<'_>, GpuError> {
        self.word
            .try_update(Ordering::Acquire, Ordering::Relaxed, |word| {
                (word >> STATE_SHIFT == OPEN && word & WRITERS_MASK < WRITERS_MASK)
                    .then_some(word + 1)
            })
            .map_err(|word| {
                if word >> STATE_SHIFT == OPEN {
                    GpuError::OutOfBounds {
                        what: "the writes in progress of a region",
                    }
                } else {
                    GpuError::UsageMismatch {
                        what: "a slice of a region not open",
                    }
                }
            })?;
        Ok(Writing(&self.word))
    }

    /// Holds the region, closed or open, when no write is in progress and nobody holds it:
    /// whether it is held now.
    fn hold(&self) -> bool {
        self.word
            .try_update(Ordering::Acquire, Ordering::Relaxed, |word| {
                let state = word >> STATE_SHIFT;
                (word & WRITERS_MASK == 0 && state & HELD == 0)
                    .then_some((state | HELD) << STATE_SHIFT)
            })
            .is_ok()
    }

    /// Lets the region held go, in the state it had.
    fn give_back(&self) {
        let state = self.word.load(Ordering::Relaxed) >> STATE_SHIFT;
        self.publish(state & !HELD);
    }

    /// Lets the region held go, in `state`, nothing in progress. `Release`: a write that enters
    /// it next sees what the holder changed.
    fn publish(&self, state: u64) {
        self.word.store(state << STATE_SHIFT, Ordering::Release);
    }
}

/// The service point taken from its queue of one place, if it was there, given back to it when
/// this goes, a panic included: a thread that waits for it never waits for ever.
struct ServicePointHeld<'d> {
    /// Its queue of one place.
    home: &'d ArrayQueue<bridge::ServicePoint>,
    /// The service point, if it was taken.
    point: Option<bridge::ServicePoint>,
}

impl Drop for ServicePointHeld<'_> {
    fn drop(&mut self) {
        if let Some(point) = self.point.take() {
            // Taken from this queue of one place: the push never fails.
            let _ = self.home.push(point);
        }
    }
}

/// The kind of memory of the boundary for one of the layer.
fn kind_of(kind: MemoryKind) -> bridge::MemoryKind {
    match kind {
        MemoryKind::Device => bridge::MemoryKind::Device,
        MemoryKind::Upload => bridge::MemoryKind::Upload,
        MemoryKind::Readback => bridge::MemoryKind::Readback,
        MemoryKind::DeviceVisible => bridge::MemoryKind::DeviceVisible,
    }
}

/// The description of a buffer for the boundary. The reading of indirect arguments asks no use
/// of a buffer under Metal.
fn buffer_of(desc: &BufferDesc, upload_ring: bool) -> bridge::BufferDesc {
    let pairs = [
        (BufferUsage::COPY_SOURCE, bridge::BufferUsage::COPY_SOURCE),
        (
            BufferUsage::COPY_DESTINATION,
            bridge::BufferUsage::COPY_DESTINATION,
        ),
        (BufferUsage::SHADER_READ, bridge::BufferUsage::SHADER_READ),
        (BufferUsage::SHADER_WRITE, bridge::BufferUsage::SHADER_WRITE),
    ];
    let usage = pairs
        .into_iter()
        .filter(|(ours, _)| desc.usage.contains(*ours))
        .fold(bridge::BufferUsage::default(), |usage, (_, native)| {
            usage.with(native)
        });
    bridge::BufferDesc {
        bytes: desc.bytes,
        kind: kind_of(desc.kind),
        usage,
        upload_ring,
    }
}

/// The format of the boundary for one of the layer: the same six.
pub(crate) fn format_of(format: TextureFormat) -> bridge::TextureFormat {
    match format {
        TextureFormat::Rgba8Unorm => bridge::TextureFormat::Rgba8Unorm,
        TextureFormat::Bgra8Unorm => bridge::TextureFormat::Bgra8Unorm,
        TextureFormat::Rgba16Float => bridge::TextureFormat::Rgba16Float,
        TextureFormat::Rgba32Float => bridge::TextureFormat::Rgba32Float,
        TextureFormat::R32Float => bridge::TextureFormat::R32Float,
        TextureFormat::Depth32Float => bridge::TextureFormat::Depth32Float,
    }
}

/// The description of a texture for the boundary, which makes 2D textures of one level, one
/// layer and one sample; a transient one is memory of tiles, of a later lot.
fn texture_of(desc: &TextureDesc) -> Result<bridge::TextureDesc, GpuError> {
    if desc.mips != 1 || desc.layers != 1 || desc.samples != 1 {
        return Err(GpuError::PathBlocked {
            capability: "texture_levels_layers_samples",
            reason: LATER_LOT,
        });
    }
    if desc.usage.contains(TextureUsage::TRANSIENT) {
        return Err(GpuError::PathBlocked {
            capability: "tile_memory",
            reason: LATER_LOT,
        });
    }
    let pairs = [
        (TextureUsage::COPY_SOURCE, bridge::TextureUsage::COPY_SOURCE),
        (
            TextureUsage::COPY_DESTINATION,
            bridge::TextureUsage::COPY_DESTINATION,
        ),
        (TextureUsage::SHADER_READ, bridge::TextureUsage::SHADER_READ),
        (
            TextureUsage::SHADER_WRITE,
            bridge::TextureUsage::SHADER_WRITE,
        ),
        (
            TextureUsage::RENDER_TARGET,
            bridge::TextureUsage::RENDER_TARGET,
        ),
    ];
    let usage = pairs
        .into_iter()
        .filter(|(ours, _)| desc.usage.contains(*ours))
        .fold(bridge::TextureUsage::default(), |usage, (_, native)| {
            usage.with(native)
        });
    Ok(bridge::TextureDesc {
        width: desc.width,
        height: desc.height,
        format: format_of(desc.format),
        usage,
        kind: kind_of(desc.kind),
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
        let held = self.objects.live(heap, "a heap")?;
        let Some(Native::Heap { creator }) = held.as_deref() else {
            return Err(GpuError::UsageMismatch {
                what: "a placement into an object that is not a heap",
            });
        };
        let mut placer = creator.lock().unwrap_or_else(PoisonError::into_inner);
        let taken = placer
            .as_mut()
            .ok_or(GpuError::UseAfterDestroy { object: "a heap" })?;
        place(taken).map_err(|error| self.refused(request, error))
    }

    /// The service point, taken from its queue of one place, held for its use alone.
    fn hold_service_point(&self) -> ServicePointHeld<'_> {
        ServicePointHeld {
            home: &self.service,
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
    /// back, which every holder does.
    pub(crate) fn wait_with_service_point<R>(
        &self,
        with: impl FnOnce(&mut bridge::ServicePoint) -> R,
    ) -> R {
        loop {
            let mut held = self.hold_service_point();
            if let Some(point) = held.point.as_mut() {
                return with(point);
            }
            std::thread::yield_now();
        }
    }

    /// The refusal of a full table for the object `request` makes, by the setting that sizes its
    /// kind.
    fn table_full(&self, request: &CreateRequest<'_>) -> GpuError {
        let sizes = &self.sizes;
        let (table, capacity, setting) = match request {
            CreateRequest::Heap(_) => ("heaps", sizes.max_heaps, "gpu.objects.max_heaps"),
            CreateRequest::Buffer { .. } => return self.buffers_full(),
            CreateRequest::Texture { .. } => {
                ("textures", sizes.max_textures, "gpu.objects.max_textures")
            }
            CreateRequest::View { .. } => {
                ("views", sizes.resource_slots, "gpu.table.resource_slots")
            }
            CreateRequest::Sampler { .. } => {
                ("samplers", sizes.sampler_slots, "gpu.table.sampler_slots")
            }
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
            setting: "gpu.objects.max_buffers",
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
                    .bridge
                    .create_heap(&bridge::HeapDesc {
                        bytes: desc.bytes,
                        kind: kind_of(desc.kind),
                    })
                    .map_err(refused)?;
                let creator = self
                    .wait_with_service_point(|service| service.make_resident(&self.bridge, made))
                    .map_err(|(error, _)| refusal(error))?;
                Ok(Native::Heap {
                    creator: Mutex::new(Some(creator)),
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
                let regions = NonZeroUsize::new(self.upload_regions.len()).ok_or(
                    GpuError::InvalidDescription {
                        reason: "an upload ring without a region",
                    },
                )?;
                let ring = self
                    .bridge
                    .create_upload_ring(&buffer_of(desc, true), regions)
                    .map_err(refused)?;
                Ok(Native::Ring {
                    ring: Arc::new(ring),
                    shape: BufferShape {
                        bytes: desc.bytes,
                        usage: desc.usage,
                    },
                })
            }
            CreateRequest::Buffer { desc, at, .. } => {
                let native = buffer_of(desc, false);
                let slot = match at {
                    None => self.bridge.create_buffer(&native).map_err(refused)?,
                    Some(NativePlacement { heap, offset }) => {
                        self.place(request, heap, |creator| {
                            self.bridge.place_buffer(creator, &native, offset)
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
                    None => self.bridge.create_texture(&native).map_err(refused)?,
                    Some(NativePlacement { heap, offset }) => {
                        self.place(request, heap, |creator| {
                            self.bridge.place_texture(creator, &native, offset)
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
                let held = self.objects.live(resource, "the resource of a view")?;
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
                    .bridge
                    .create_view(&bridge::ViewDesc {
                        resource: named,
                        case: case.0,
                        writable: desc.writable,
                    })
                    .map_err(refused)?;
                Ok(Native::View { slot })
            }
            CreateRequest::Sampler { .. } => Err(GpuError::PathBlocked {
                capability: "sampler",
                reason: LATER_LOT,
            }),
        }
    }

    /// The region `region` of the upload ring.
    fn region(&self, region: u32) -> Result<&UploadRegion, GpuError> {
        self.upload_regions
            .get(widen(region))
            .map(|padded| &**padded)
            .ok_or(GpuError::OutOfBounds {
                what: "a region of the upload ring",
            })
    }
}

impl ObjectBackend for MetalDevice {
    fn create(&self, request: &CreateRequest<'_>) -> Result<NativeSlot, GpuError> {
        let rank = self
            .objects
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
                Ok(self.objects.fill(rank, native))
            }
            Err(error) => {
                self.objects.unreserve(rank);
                Err(error)
            }
        }
    }

    fn retire(&self, slot: NativeSlot) -> Result<(), GpuError> {
        let held = self.objects.live(slot, "an object")?;
        self.objects.mark_retiring(slot)?;
        // A heap is given back through its placer: nothing of the boundary to mark.
        let retired = held
            .as_deref()
            .and_then(Native::bridge_slot)
            .map_or(Ok(()), |native| self.bridge.retire(native));
        // Its release is tried only once the boundary took the retirement.
        self.objects.end_marking(slot, retired.is_ok());
        retired.map_err(refusal)
    }

    fn release(&self, slot: NativeSlot) -> Result<Released, NotYet> {
        let held = match self.objects.find(slot) {
            Found::Live(held) => held,
            Found::OtherDevice | Found::Stale => return Ok(Released::Gone),
        };
        if !self.objects.is_retiring(slot) {
            return Err(NotYet);
        }
        // The service point held by another thread: the release comes again.
        let outcome = self.try_with_service_point(|service| match held.as_deref() {
            // Never waited for: a placement in progress makes the release come again.
            Some(Native::Heap { creator }) => match creator.try_lock() {
                Ok(mut placer) => release_heap(&self.bridge, service, &mut placer),
                Err(TryLockError::Poisoned(poisoned)) => {
                    release_heap(&self.bridge, service, &mut poisoned.into_inner())
                }
                Err(TryLockError::WouldBlock) => Err(NotYet),
            },
            Some(native) => match native.bridge_slot() {
                Some(bridge_slot) => match service.release(&self.bridge, bridge_slot) {
                    // Given back now, or already (stale): the cell goes.
                    Ok(())
                    | Err(bridge::ReleaseRefusal::Refused(bridge::BridgeError::StaleHandle)) => {
                        Ok(Released::Gone)
                    }
                    Err(bridge::ReleaseRefusal::NotYet(bridge::NotYet::StepPoint))
                        if native.two_steps() && self.objects.note_first_step(slot) =>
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
        drop(held);
        if outcome == Ok(Released::Gone) {
            self.objects.remove(slot);
        }
        outcome
    }

    fn service(&self) {
        // The service point held by another thread: nothing to do here.
        let _ = self.try_with_service_point(|service| {
            // A second caller of the epochs returns at once: nothing to say here.
            let _ = service.service(&self.bridge);
            self.rings.release_pending(&self.bridge, service);
        });
    }

    fn is_ready(&self, slot: NativeSlot) -> bool {
        match self.objects.find(slot) {
            Found::Live(held) => held
                .as_deref()
                .and_then(Native::bridge_slot)
                .is_none_or(|native| self.bridge.is_ready(native).unwrap_or(false)),
            Found::OtherDevice | Found::Stale => false,
        }
    }

    fn completed(&self, queue: NativeQueue) -> u64 {
        self.native_queue(queue)
            .map_or(0, |native| self.bridge.completed(native))
    }

    fn footprint(&self, resource: ResourceDesc<'_>) -> Result<Footprint, GpuError> {
        let desc = match resource {
            ResourceDesc::Buffer(desc) => bridge::ResourceDesc::Buffer(buffer_of(desc, false)),
            ResourceDesc::Texture(desc) => bridge::ResourceDesc::Texture(texture_of(desc)?),
        };
        let room = self.bridge.resource_footprint(&desc).map_err(refusal)?;
        Ok(Footprint {
            bytes: room.bytes,
            align: room.align,
        })
    }

    fn memory(&self) -> MemoryReading {
        // The use of the memory is read by F25, of a later lot of the boundary.
        MemoryReading {
            budget_bytes: self.budget_bytes,
            used_bytes: None,
        }
    }

    fn open_upload_region(
        &self,
        region: u32,
        after: Option<NativeWait>,
    ) -> Result<RegionOutcome, GpuError> {
        let held = self.region(region)?;
        let after = after
            .map(|wait| {
                self.native_wait(wait).map_err(|_| GpuError::OutOfBounds {
                    what: "a queue the device has not",
                })
            })
            .transpose()?;
        // Never submitted and open already: it stays as it is.
        if after.is_none() && held.is_open() {
            return Ok(RegionOutcome::Opened);
        }
        if !held.hold() {
            return Ok(RegionOutcome::NotYet);
        }
        // Read once the region is held: no switch of the ring runs.
        let ring = self.upload.load();
        let Some(ring) = ring.as_deref() else {
            held.give_back();
            return Err(NO_RING);
        };
        match ring.begin_region(&self.bridge, widen(region), after) {
            Ok(bridge::RegionOutcome::Opened) => {
                // `Relaxed`: published by the store that opens the region.
                held.taken.store(0, Ordering::Relaxed);
                held.publish(OPEN);
                Ok(RegionOutcome::Opened)
            }
            Ok(bridge::RegionOutcome::NotYet) => {
                held.give_back();
                Ok(RegionOutcome::NotYet)
            }
            Err(error) => {
                held.give_back();
                Err(self.wait_refusal(error, after.as_slice()))
            }
        }
    }

    fn upload_write(
        &self,
        region: u32,
        bytes: u64,
        write: &mut dyn FnMut(&mut UploadBytes<'_>),
    ) -> Result<u64, GpuError> {
        let held = self.region(region)?;
        // Counted before the ring is read: the ring does not switch, nor the region open again,
        // under it.
        let _writing = held.enter()?;
        let ring = self.upload.load();
        let Some(ring) = ring.as_deref() else {
            return Err(NO_RING);
        };
        let asked = usize::try_from(bytes).map_err(|_| GpuError::UploadFull {
            asked: bytes,
            left: 0,
        })?;
        // The region is open and held by nobody: a refusal is a region full.
        let mut slice =
            ring.upload_slice(widen(region), asked)
                .map_err(|full| GpuError::UploadFull {
                    asked: bytes,
                    left: u64::try_from(full.remaining).unwrap_or(u64::MAX),
                })?;
        let step = bytes
            .checked_next_multiple_of(u64::from(bridge::upload_slice_alignment()))
            .unwrap_or(bytes);
        held.taken.fetch_add(step, Ordering::AcqRel);
        write(&mut UploadBytes::mapped(slice.bytes()));
        Ok(slice.offset())
    }

    fn upload_taken(&self, region: u32) -> Result<u64, GpuError> {
        self.region(region)
            .map(|held| held.taken.load(Ordering::Acquire))
    }

    fn switch_upload_ring(&self, ring: NativeSlot) -> Result<RegionOutcome, GpuError> {
        let held = self.objects.live(ring, "an upload ring")?;
        let Some(Native::Ring { ring, .. }) = held.as_deref() else {
            return Err(GpuError::UsageMismatch {
                what: "a buffer without the mark of the upload ring",
            });
        };
        // Every region held, or none: a write in progress, an opening, or a switch on another
        // thread leaves everything as it was.
        for (moved, held) in self.upload_regions.iter().enumerate() {
            if !held.hold() {
                for back in self.upload_regions.iter().take(moved) {
                    back.give_back();
                }
                return Ok(RegionOutcome::NotYet);
            }
        }
        // No slice of the ring before is alive; its memory goes with its object.
        self.upload.store(Some(Arc::clone(ring)));
        for held in &self.upload_regions {
            // `Relaxed`: published by the store that lets the region go, closed: every region
            // of the new ring is closed and never submitted.
            held.taken.store(0, Ordering::Relaxed);
            held.publish(CLOSED);
        }
        Ok(RegionOutcome::Opened)
    }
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
