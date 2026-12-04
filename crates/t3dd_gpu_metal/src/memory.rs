//! The objects of a device of Metal (`docs/design/gpu.md` §3.8, §3.12; F5, F6, F7, F11, F12):
//! heaps, buffers and textures, placed or of their own, views, the upload ring and its regions,
//! their retirement and their release after the counters.

use core::num::NonZeroUsize;
use core::sync::atomic::Ordering;
use std::sync::Arc;

use crossbeam_queue::ArrayQueue;
use t3dd_gpu::{
    BufferDesc, BufferUsage, CreateRequest, Footprint, GpuError, MemoryKind, MemoryReading,
    NativePlacement, NativeQueue, NativeSlot, NativeWait, NotYet, ObjectBackend, RegionOutcome,
    Released, ResourceDesc, TextureDesc, TextureFormat, TextureUsage, UploadBytes, ViewResource,
};
use t3dd_metal_bridge as bridge;

use crate::device::{MetalDevice, refusal};
use crate::table::{Found, Native, widen};

/// Fixed (structure): the reason a path the boundary does not carry yet is refused with.
const LATER_LOT: &str = "not carried by the boundary of Metal yet";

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
    /// Takes the placer of the heap `heap` for `place`, then gives it back.
    fn place<R>(
        &self,
        heap: NativeSlot,
        place: impl FnOnce(&mut bridge::HeapCreator) -> Result<R, bridge::BridgeError>,
    ) -> Result<R, GpuError> {
        let held = self.objects.live(heap, "a heap")?;
        let Some(Native::Heap { creator }) = held.as_deref() else {
            return Err(GpuError::UsageMismatch {
                what: "a placement into an object that is not a heap",
            });
        };
        let mut taken = creator.pop().ok_or(GpuError::UsageMismatch {
            what: "a heap placed into by two threads at once",
        })?;
        let placed = place(&mut taken);
        // The placer came from this queue of one place: it goes back.
        let _ = creator.push(taken);
        placed.map_err(refusal)
    }

    /// Makes the native object of `request`.
    fn make(&self, request: &CreateRequest<'_>) -> Result<Native, GpuError> {
        match *request {
            CreateRequest::Heap(desc) => {
                let made = self
                    .bridge
                    .create_heap(&bridge::HeapDesc {
                        bytes: desc.bytes,
                        kind: kind_of(desc.kind),
                    })
                    .map_err(refusal)?;
                let mut service = self.service.pop().ok_or(GpuError::UsageMismatch {
                    what: "a heap made while the service point is held",
                })?;
                let resident = service.make_resident(&self.bridge, made);
                // The service point came from this queue of one place: it goes back.
                let _ = self.service.push(service);
                let creator = resident.map_err(|(error, _)| refusal(error))?;
                let cell = Box::new(ArrayQueue::new(1));
                let _ = cell.push(creator);
                Ok(Native::Heap { creator: cell })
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
                let regions = NonZeroUsize::new(self.upload_taken.len()).ok_or(
                    GpuError::InvalidDescription {
                        reason: "an upload ring without a region",
                    },
                )?;
                let ring = self
                    .bridge
                    .create_upload_ring(&buffer_of(desc, true), regions)
                    .map_err(refusal)?;
                Ok(Native::Ring {
                    ring: Arc::new(ring),
                })
            }
            CreateRequest::Buffer { desc, at, .. } => {
                let native = buffer_of(desc, false);
                let slot = match at {
                    None => self.bridge.create_buffer(&native).map_err(refusal)?,
                    Some(NativePlacement { heap, offset }) => self.place(heap, |creator| {
                        self.bridge.place_buffer(creator, &native, offset)
                    })?,
                };
                Ok(Native::Buffer { slot })
            }
            CreateRequest::Texture { desc, at } => {
                let native = texture_of(desc)?;
                let slot = match at {
                    None => self.bridge.create_texture(&native).map_err(refusal)?,
                    Some(NativePlacement { heap, offset }) => self.place(heap, |creator| {
                        self.bridge.place_texture(creator, &native, offset)
                    })?,
                };
                Ok(Native::Texture {
                    slot,
                    extent: [desc.width, desc.height],
                    format: desc.format,
                })
            }
            CreateRequest::View {
                desc,
                resource,
                case,
            } => {
                let held = self.objects.live(resource, "the resource of a view")?;
                let named = match (desc.resource, held.as_deref()) {
                    (ViewResource::Buffer(_), Some(Native::Buffer { slot }))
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
                    .map_err(refusal)?;
                Ok(Native::View { slot })
            }
            CreateRequest::Sampler { .. } => Err(GpuError::PathBlocked {
                capability: "sampler",
                reason: LATER_LOT,
            }),
        }
    }

    /// The upload ring the slices come from now.
    fn ring(&self) -> Result<arc_swap::Guard<Option<Arc<bridge::UploadRing>>>, GpuError> {
        let ring = self.upload.load();
        if ring.is_none() {
            return Err(GpuError::UsageMismatch {
                what: "a region of an upload ring not made",
            });
        }
        Ok(ring)
    }
}

impl ObjectBackend for MetalDevice {
    fn create(&self, request: &CreateRequest<'_>) -> Result<NativeSlot, GpuError> {
        let rank = self.objects.reserve()?;
        match self.make(request) {
            Ok(native) => {
                // The first upload ring of the device is the one its slices come from; a later
                // one waits for `switch_upload_ring`.
                if let Native::Ring { ring } = &native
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
        if let Some(native) = held.as_deref().and_then(Native::bridge_slot)
            && let Err(error) = self.bridge.retire(native)
        {
            self.objects.unmark_retiring(slot);
            return Err(refusal(error));
        }
        Ok(())
    }

    fn release(&self, slot: NativeSlot) -> Result<Released, NotYet> {
        let held = match self.objects.find(slot) {
            Found::Live(held) => held,
            Found::OtherDevice | Found::Stale => return Ok(Released::Gone),
        };
        if !self.objects.is_retiring(slot) {
            return Err(NotYet);
        }
        let Some(mut service) = self.service.pop() else {
            return Err(NotYet);
        };
        let outcome = match held.as_deref() {
            Some(Native::Heap { creator }) => match creator.pop() {
                Some(taken) => match service.release_heap(&self.bridge, taken) {
                    Ok(()) => Ok(Released::Gone),
                    Err((_, taken)) => {
                        let _ = creator.push(taken);
                        Err(NotYet)
                    }
                },
                None => Err(NotYet),
            },
            Some(native) => match native.bridge_slot() {
                Some(native) => match service.release(&self.bridge, native) {
                    Ok(()) => Ok(Released::Gone),
                    Err(bridge::ReleaseRefusal::NotYet(bridge::NotYet::StepPoint))
                        if self.objects.two_steps(slot) && self.objects.note_first_step(slot) =>
                    {
                        Ok(Released::Nulled)
                    }
                    Err(bridge::ReleaseRefusal::NotYet(_)) => Err(NotYet),
                    // Never: the slot is of this device, live and retiring.
                    Err(bridge::ReleaseRefusal::Refused(_)) => Ok(Released::Gone),
                },
                None => Ok(Released::Gone),
            },
            None => Ok(Released::Gone),
        };
        // The service point came from this queue of one place: it goes back.
        let _ = self.service.push(service);
        drop(held);
        if outcome == Ok(Released::Gone) {
            self.objects.remove(slot);
        }
        outcome
    }

    fn service(&self) {
        let Some(mut service) = self.service.pop() else {
            return;
        };
        // A second caller of the epochs returns at once: nothing to say here.
        let _ = service.service(&self.bridge);
        self.rings.release_pending(&self.bridge, &mut service);
        // The service point came from this queue of one place: it goes back.
        let _ = self.service.push(service);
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
        let taken = self
            .upload_taken
            .get(widen(region))
            .ok_or(GpuError::OutOfBounds {
                what: "a region of the upload ring",
            })?;
        let ring = self.ring()?;
        let after = after.map(|wait| self.native_wait(wait)).transpose()?;
        let Some(ring) = ring.as_deref() else {
            return Err(GpuError::UsageMismatch {
                what: "a region of an upload ring not made",
            });
        };
        // Read before the opening: the slices of the turn before ended before it, and the
        // service point, which alone opens, is the only one that moves the count back.
        let before = taken.load(Ordering::Acquire);
        let opened = ring
            .begin_region(&self.bridge, widen(region), after)
            .map_err(refusal)?;
        Ok(match opened {
            bridge::RegionOutcome::Opened => {
                if after.is_some() {
                    taken.fetch_sub(before, Ordering::AcqRel);
                }
                RegionOutcome::Opened
            }
            bridge::RegionOutcome::NotYet => RegionOutcome::NotYet,
        })
    }

    fn upload_write(
        &self,
        region: u32,
        bytes: u64,
        write: &mut dyn FnMut(&mut UploadBytes<'_>),
    ) -> Result<u64, GpuError> {
        let taken = self
            .upload_taken
            .get(widen(region))
            .ok_or(GpuError::OutOfBounds {
                what: "a region of the upload ring",
            })?;
        let ring = self.ring()?;
        let Some(ring) = ring.as_deref() else {
            return Err(GpuError::UsageMismatch {
                what: "a region of an upload ring not made",
            });
        };
        let asked = usize::try_from(bytes).map_err(|_| GpuError::UploadFull {
            asked: bytes,
            left: 0,
        })?;
        let mut slice =
            ring.upload_slice(widen(region), asked)
                .map_err(|full| GpuError::UploadFull {
                    asked: bytes,
                    left: u64::try_from(full.remaining).unwrap_or(u64::MAX),
                })?;
        let step = bytes
            .checked_next_multiple_of(u64::from(bridge::upload_slice_alignment()))
            .unwrap_or(bytes);
        taken.fetch_add(step, Ordering::AcqRel);
        write(&mut UploadBytes::mapped(slice.bytes()));
        Ok(slice.offset())
    }

    fn upload_taken(&self, region: u32) -> Result<u64, GpuError> {
        self.upload_taken
            .get(widen(region))
            .map(|taken| taken.load(Ordering::Acquire))
            .ok_or(GpuError::OutOfBounds {
                what: "a region of the upload ring",
            })
    }

    fn switch_upload_ring(&self, ring: NativeSlot) -> Result<RegionOutcome, GpuError> {
        let held = self.objects.live(ring, "an upload ring")?;
        let Some(Native::Ring { ring }) = held.as_deref() else {
            return Err(GpuError::UsageMismatch {
                what: "a buffer without the mark of the upload ring",
            });
        };
        // A slice of the ring before holds it until its end; its memory goes with its object.
        self.upload.store(Some(Arc::clone(ring)));
        for taken in &self.upload_taken {
            taken.store(0, Ordering::Release);
        }
        Ok(RegionOutcome::Opened)
    }
}
