//! The table of handles an encoder reads (§3.10, §3.12): a concrete type, no virtual call per
//! handle. A handle word of a tape resolves to the native slot of its object by the reading of
//! the table of its kind, four loads and no fence (the word, the native slot, the device, the
//! word again; the proof is at `ObjectSlots::live`). A handle whose object is gone, or of a
//! kind no table holds yet, is `Stale`; one whose object retires is `Retiring`: the encoder
//! skips the command, counts it and says it (`gpu.stale_handle`, `gpu.use_after_destroy`),
//! never an invalid access. This is the check for the diagnosis; the realization keeps the
//! proof.

use core::num::NonZeroU32;
use t3dd_base::RawHandle;

use crate::backend::objects::{NativeSlot, ObjectBackend};
use crate::device::GpuDevice;
use crate::memory::upload_bytes::UploadBytes;
use crate::model::error::GpuError;
use crate::pipeline::state::PipelineTable;
use crate::retire::DeviceObjects;
use crate::tape::format::{HandleKind, HandleWord};
use crate::tape::recorder::PassRegion;

/// What a handle word resolves to.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Resolved {
    /// The object lives: its native slot.
    Live(NativeSlot),
    /// The object is gone, its slot taken again, or no table of this device holds its kind.
    Stale,
    /// The object retires: named after its destruction.
    Retiring,
}

impl Resolved {
    /// The refusal of a command that names a handle not live, for `object`; `None` for a
    /// live one.
    pub fn refusal(self, object: &'static str) -> Option<GpuError> {
        match self {
            Self::Live(_) => None,
            Self::Stale => Some(GpuError::StaleHandle { object }),
            Self::Retiring => Some(GpuError::UseAfterDestroy { object }),
        }
    }
}

/// The handles of one device, as its encoders read them.
#[derive(Clone, Copy)]
pub struct HandleTable<'d> {
    objects: &'d DeviceObjects,
    /// The pipelines: a pipeline resolves once it is ready.
    pipelines: &'d PipelineTable,
}

impl core::fmt::Debug for HandleTable<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("HandleTable").finish_non_exhaustive()
    }
}

impl HandleTable<'_> {
    /// Takes the slice of `bytes` of pushed data from the region of the upload ring `region`
    /// names, by the `upload_write` of `backend`, and returns its offset: the path of an upload
    /// of the recording, its region checked in the state its pass expects and a refusal for
    /// want of room counted (spec `331-carte-graphique-metal-dessin-et-calcul` point 9).
    ///
    /// # Errors
    ///
    /// Those of `ObjectBackend::upload_write`; `gpu.usage_mismatch` for a pass without a region,
    /// a region not open, or a lease spent.
    pub fn take_pushed_slice(
        &self,
        backend: &dyn ObjectBackend,
        region: PassRegion,
        bytes: u64,
        write: &mut dyn FnMut(&mut UploadBytes<'_>),
    ) -> Result<u64, GpuError> {
        self.objects.upload.take_slice(
            backend,
            region.index(),
            region.expected(),
            bytes,
            bytes,
            write,
        )
    }

    /// What `word` names now.
    #[inline]
    pub fn resolve(&self, word: HandleWord) -> Resolved {
        let Some(generation) = NonZeroU32::new(word.generation) else {
            return match word.kind {
                // The current buffer of the ring: one load of its word, which a change of the
                // ring at the service point stores.
                HandleKind::Upload => Resolved::Live(self.objects.upload.native()),
                _ => Resolved::Stale,
            };
        };
        let raw = RawHandle::new(word.index, generation);
        let read = match word.kind {
            HandleKind::Buffer => self.objects.buffers.live(raw, "buffer"),
            HandleKind::Texture => self.objects.textures.live(raw, "texture"),
            // A pipeline lives once ready; one pending or failed is never recorded, so that only
            // a kept tape replayed may name one, skipped.
            HandleKind::Pipeline => {
                return self
                    .pipelines
                    .live(raw)
                    .map_or(Resolved::Stale, Resolved::Live);
            }
            // No table of acceleration structures before their lot, and the upload ring is named
            // by generation 0 alone.
            HandleKind::Accel | HandleKind::Upload => {
                return Resolved::Stale;
            }
        };
        match read {
            Ok((_, native)) => Resolved::Live(native),
            Err(GpuError::UseAfterDestroy { .. }) => Resolved::Retiring,
            Err(_) => Resolved::Stale,
        }
    }
}

impl GpuDevice {
    /// The table of its handles, for its encoders.
    pub fn handles(&self) -> HandleTable<'_> {
        HandleTable {
            objects: &self.objects,
            pipelines: &self.pipelines.shared.table,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::DeviceOptions;
    use crate::memory::kinds::DeviceObject;
    use crate::model::handles::BufferId;
    use crate::retire::tests::{buffer_desc, device};

    #[test]
    fn a_handle_resolves_live_then_retiring_then_stale() {
        let device = device(&DeviceOptions::default());
        let buffer = device
            .create_buffer(&buffer_desc(256), None)
            .unwrap_or_else(|error| panic!("a buffer: {error}"));
        let word = HandleWord::of(HandleKind::Buffer, buffer.raw());
        let table = device.handles();
        assert!(matches!(table.resolve(word), Resolved::Live(_)));
        assert!(matches!(
            table.resolve(HandleWord::UPLOAD),
            Resolved::Live(slot) if slot == device.objects.upload.native()
        ));
        assert!(device.destroy(DeviceObject::Buffer(buffer)).is_ok());
        assert_eq!(table.resolve(word), Resolved::Retiring);
        assert_eq!(
            Resolved::Retiring.refusal("buffer"),
            Some(GpuError::UseAfterDestroy { object: "buffer" })
        );
        // Released at the service point: gone, its generation old.
        device.serve_objects();
        assert_eq!(table.resolve(word), Resolved::Stale);
        // A texture word on the slot of a buffer, a pipeline, generation 0: stale.
        let texture = HandleWord {
            kind: HandleKind::Texture,
            ..word
        };
        assert_eq!(table.resolve(texture), Resolved::Stale);
        let unknown = BufferId::from_raw(t3dd_base::test_support::handle_at(word.index));
        let pipeline = HandleWord {
            kind: HandleKind::Pipeline,
            ..HandleWord::of(HandleKind::Buffer, unknown.raw())
        };
        assert_eq!(table.resolve(pipeline), Resolved::Stale);
    }
}
