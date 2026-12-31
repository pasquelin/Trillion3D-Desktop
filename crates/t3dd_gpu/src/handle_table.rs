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

use crate::backend::objects::NativeSlot;
use crate::device::GpuDevice;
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

/// Where the pushed data of a tape are taken from.
#[derive(Clone, Copy)]
enum PushedFrom {
    /// The region its header names.
    Header,
    /// The region of the upload ring of the image being encoded, for a tape of an image; the one
    /// its header names for any other.
    Image(u32),
    /// The native form itself: it is submitted again long after any region it would name opens again
    /// for another image.
    NativeForm,
}

/// Where a realization puts the data a tape pushes, as it encodes it (`HandleTable::pushed_home`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PushedHome {
    /// A slice of the region of the upload ring of the image that encodes the tape, written at each
    /// encoding (`HandleTable::take_pushed_slice`).
    UploadRegion,
    /// The native form being made: a room of its own beside its commands, written once here, read by
    /// each submission of the form, given back with it (`ObjectBackend::release`). Never the upload
    /// ring. Commands that hold the data in themselves (constants pushed in a command buffer) are
    /// that room.
    NativeForm,
}

/// The handles of one device, as its encoders read them.
#[derive(Clone, Copy)]
pub struct HandleTable<'d> {
    objects: &'d DeviceObjects,
    /// The pipelines: a pipeline resolves once it is ready.
    pipelines: &'d PipelineTable,
    /// Where the pushed data are taken from.
    pushed: PushedFrom,
}

impl core::fmt::Debug for HandleTable<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("HandleTable").finish_non_exhaustive()
    }
}

impl HandleTable<'_> {
    /// The same table, for the encoding of the image that holds the region `region`.
    pub(crate) fn of_image(self, region: u32) -> Self {
        Self {
            pushed: PushedFrom::Image(region),
            ..self
        }
    }

    /// The same table, for the making of the native form of a kept tape.
    pub(crate) fn of_native_form(self) -> Self {
        Self {
            pushed: PushedFrom::NativeForm,
            ..self
        }
    }

    /// Where the data a tape recorded with `region` pushes go: the one question a realization asks at
    /// each `PushData`. A form keeps its data, so an image that submits it takes nothing from the ring
    /// and copies nothing.
    ///
    /// # Errors
    ///
    /// `gpu.usage_mismatch` for a native form of a pass without a region: its encoding at an image
    /// would refuse them too, and a form is faithful to its tape.
    pub fn pushed_home(&self, region: PassRegion) -> Result<PushedHome, GpuError> {
        match self.pushed {
            PushedFrom::NativeForm if region.is_none() => Err(GpuError::UsageMismatch {
                what: "pushed data of a pass without a region of the upload ring",
            }),
            PushedFrom::NativeForm => Ok(PushedHome::NativeForm),
            PushedFrom::Header | PushedFrom::Image(_) => Ok(PushedHome::UploadRegion),
        }
    }

    /// The region the pushed data of a tape recorded with `region` are taken from: a tape of an
    /// image takes from the region of the image that encodes it. A kept tape is encoded again by
    /// images after the one that recorded it, whose region the card may still read, or another
    /// image hold.
    ///
    /// # Errors
    ///
    /// `gpu.usage_mismatch` for a native form, whatever the region: its data are its own
    /// ([`Self::pushed_home`]).
    fn pushed_region(&self, region: PassRegion) -> Result<PassRegion, GpuError> {
        match self.pushed {
            PushedFrom::Image(held) if region.is_image() => Ok(PassRegion::image(held)),
            PushedFrom::NativeForm => Err(GpuError::UsageMismatch {
                what: "a slice of the upload ring for the native form of a kept tape",
            }),
            _ => Ok(region),
        }
    }

    /// Takes the slice of `bytes` of pushed data from the region of the upload ring `region`
    /// names, or from that of the image being encoded for a tape of an image, by `take`, and returns
    /// its offset: the path of an upload of the recording, its region checked in the state its pass
    /// expects and a refusal for want of room counted (spec
    /// `331-carte-graphique-metal-dessin-et-calcul` point 9). `take` writes the slice as
    /// `ObjectBackend::upload_write` does, given the region and the bytes: the realization keeps
    /// the ring it found there, read once with the slice.
    ///
    /// # Errors
    ///
    /// Those of `take`; `gpu.usage_mismatch` for a pass without a region, a region not open, a
    /// lease spent, or the native form of a kept tape, which keeps its data itself
    /// ([`Self::pushed_home`]): a realization that does not has no form rather than a wrong one.
    pub fn take_pushed_slice(
        &self,
        region: PassRegion,
        bytes: u64,
        take: &mut dyn FnMut(u32, u64) -> Result<u64, GpuError>,
    ) -> Result<u64, GpuError> {
        let region = self.pushed_region(region)?;
        self.objects
            .upload
            .take_slice((region.index(), region.expected()), (bytes, bytes), take)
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
            pushed: PushedFrom::Header,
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

    /// The data a tape pushes go in the ring at an image, and in the native form at its making, whose
    /// door to the ring stays closed: a slice there would be written over by a later image. Fault seen
    /// failing: the form given a slice of the region its header names.
    #[test]
    fn a_native_form_keeps_its_pushed_data_and_never_takes_from_the_ring() {
        let device = device(&DeviceOptions::default());
        assert!(device.begin_upload_region(0).is_ok());
        let region = PassRegion::image(0);
        let without = PassRegion::without();
        let (image, form) = (device.handles(), device.handles().of_native_form());
        assert_eq!(image.pushed_home(region), Ok(PushedHome::UploadRegion));
        assert_eq!(form.pushed_home(region), Ok(PushedHome::NativeForm));
        assert!(form.pushed_home(without).is_err());
        let mut asked = 0;
        let mut take = |_, _| {
            asked += 1;
            Ok(0)
        };
        assert!(form.take_pushed_slice(region, 16, &mut take).is_err());
        assert!(image.take_pushed_slice(region, 16, &mut take).is_ok());
        assert_eq!(asked, 1, "the ring asked for the image alone");
    }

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
