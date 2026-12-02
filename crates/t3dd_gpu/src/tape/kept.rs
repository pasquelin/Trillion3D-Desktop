//! The kept tapes (§3.10, "Keep"): a finished tape the render graph takes again, as it is, for
//! a pass that did not change, and its native form, submitted again image after image.
//!
//! **A kept tape** holds the chunks it was written in, and none more: keeping takes nothing
//! from the reservoir. Its pushed data are words of its own chunks, so they depend on no ring
//! of an image. A tape that writes a case of reading back is never kept
//! (`gpu.kept_tape_writes_readback`, §3.13): each submission again would write the case
//! without anyone asking it.
//!
//! **Its native form** (`KeptBatch`) is made by the realization (`SubmitBackend::encode_kept`),
//! off the image. Its end is that of an object: when its tape goes, or when it names an object
//! retired since (`KeptStale::Stale`), the form enters the queue of the forms in retreat,
//! reserved at the opening for `gpu.kept.max_tapes` × `gpu.images_in_flight_capacity` forms.
//! The service point retires each (`ObjectBackend::retire`) and releases it
//! (`ObjectBackend::release`) once the card passed its last submission; a form the card has not
//! passed yet stays in the queue. A form never goes through the queue of the retirements of the
//! objects.

use core::num::NonZeroUsize;
#[cfg(test)]
use std::sync::Arc;

use t3dd_collections::BoundedQueue;

use crate::backend::objects::{NativeSlot, Released};
#[cfg(test)]
use crate::backend::submit::KeptBatch;
use crate::device::GpuDevice;
use crate::model::error::GpuError;
use crate::retire::widen;
use crate::tape::recorder::CommandTape;

/// A tape kept from one image to the next, and its native form once made. Thrown away, it
/// gives its chunks back, and its form enters the queue of the forms in retreat of its device.
#[derive(Debug)]
pub struct KeptTape {
    tape: CommandTape,
    // What makes a form outside the tests is the submission of the layer, which comes with it.
    #[cfg(test)]
    form: Option<KeptForm>,
}

impl KeptTape {
    /// Its tape: what is encoded in the batch of an image while it has no native form to
    /// submit again.
    pub fn tape(&self) -> &CommandTape {
        &self.tape
    }

    /// Its native form, if it has one.
    // Its caller outside the tests is the submission of the layer, which comes with it.
    #[cfg(test)]
    pub(crate) fn form(&self) -> Option<&KeptBatch> {
        self.form.as_ref().map(|form| &form.batch)
    }
}

impl CommandTape {
    /// Keeps the tape, to be submitted again while its pass does not change: nothing is taken
    /// from the reservoir, the tape holds its own chunks.
    ///
    /// # Errors
    ///
    /// `gpu.kept_tape_writes_readback` for a tape that writes a case of reading back; the tape
    /// is thrown away, its chunks given back.
    pub fn keep(self) -> Result<KeptTape, GpuError> {
        if self.writes_readback() {
            return Err(GpuError::KeptTapeWritesReadback);
        }
        Ok(KeptTape {
            tape: self,
            #[cfg(test)]
            form: None,
        })
    }
}

/// A native form and the queue it enters when it ends.
#[cfg(test)]
#[derive(Debug)]
struct KeptForm {
    batch: KeptBatch,
    retreat: Arc<KeptRetreat>,
}

#[cfg(test)]
impl Drop for KeptForm {
    fn drop(&mut self) {
        self.retreat.put(self.batch.slot());
    }
}

/// The queue of the forms in retreat of a device: shared by its kept forms, so that a form
/// that ends enters it from any thread, one push.
#[derive(Debug)]
pub(crate) struct KeptRetreat {
    forms: BoundedQueue<NativeSlot>,
}

impl KeptRetreat {
    /// The queue of a device of `kept_tapes` kept tapes (`gpu.kept.max_tapes`) and
    /// `images_in_flight` images in flight, every place reserved now: one per form the
    /// realization may hold.
    pub(crate) fn new(kept_tapes: u32, images_in_flight: u32) -> Self {
        let places = widen(kept_tapes).saturating_mul(widen(images_in_flight.max(1)));
        Self {
            forms: BoundedQueue::new(NonZeroUsize::new(places).unwrap_or(NonZeroUsize::MIN)),
        }
    }

    /// Puts the form `slot` in retreat.
    fn put(&self, slot: NativeSlot) {
        // A place per form the realization may hold, and a form enters once: none is refused.
        let _ = self.forms.push(slot);
    }
}

impl GpuDevice {
    /// Makes the native form of `kept` on its queue, off the image, when it has none.
    ///
    /// # Errors
    ///
    /// `gpu.wrong_device` for a tape of another device; what the realization refused (a kept
    /// reservoir empty, a realization that carries no kept form): the tape is then encoded at
    /// each image.
    // Its caller outside the tests is the submission of the layer, which comes with it.
    #[cfg(test)]
    pub(crate) fn make_kept_form(&self, kept: &mut KeptTape) -> Result<(), GpuError> {
        if !kept.tape.is_of(self) {
            return Err(GpuError::WrongDevice {
                object: "kept tape",
            });
        }
        if kept.form.is_some() {
            return Ok(());
        }
        let queue = self.objects.queues.native(kept.tape.header().queue);
        let batch = self
            .backend_ref()
            .encode_kept(&kept.tape, &self.handles(), queue)?;
        kept.form = Some(KeptForm {
            batch,
            retreat: Arc::clone(&self.tapes.retreat),
        });
        Ok(())
    }

    /// Puts the native form of `kept` in retreat, its last submission behind it, and asks the
    /// service point that gives it back.
    // Its caller outside the tests is the submission of the layer, which comes with it.
    #[cfg(test)]
    pub(crate) fn retreat_kept_form(&self, kept: &mut KeptTape) {
        if kept.form.take().is_some() {
            self.objects.ask_service();
        }
    }

    /// Gives back the kept forms in retreat, at the service point: each retired, then released
    /// once the card passed its last submission; a form the card has not passed stays in the
    /// queue for a later service point. Nothing is visited while the queue is empty: one load.
    /// No allocation.
    pub(crate) fn serve_kept_forms(&self) {
        let forms = &self.tapes.retreat.forms;
        let backend = self.backend_ref();
        for _ in 0..forms.len() {
            let Some(slot) = forms.pop() else {
                break;
            };
            // Retired at its first service point; at a later one it is retiring already.
            match backend.retire(slot) {
                Ok(()) | Err(GpuError::AlreadyRetiring) => {}
                // Not a live form of the realization: nothing is left to give back.
                Err(_) => continue,
            }
            if !matches!(backend.release(slot), Ok(Released::Gone)) {
                self.tapes.retreat.put(slot);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::DeviceOptions;
    use crate::backend::submit::SubmitBackend;
    use crate::queue::QueueRole;
    use crate::readback::ReadSource;
    use crate::retire::tests::{buffer_desc, device, reference};
    use crate::settings::tape::{CHUNK_BYTES_LOWEST, WORD_BYTES};
    use crate::tape::format::{BufferRange, BufferRef};
    use crate::tape::recorder::{PassHeader, PassRegion};

    /// The header of a pass of these tests, on the main queue, region 0 of the upload ring.
    const HEADER: PassHeader = PassHeader {
        pass: 5,
        queue: QueueRole::Main,
        region: PassRegion::image(0),
    };

    /// The whole of a buffer of `bytes` bytes made on `device`.
    fn whole_buffer(device: &GpuDevice, bytes: u64) -> BufferRange {
        let buffer = device
            .create_buffer(&buffer_desc(bytes), None)
            .unwrap_or_else(|error| panic!("a buffer: {error}"));
        BufferRange {
            buffer: BufferRef::Buffer(buffer),
            offset: 0,
            bytes,
        }
    }

    #[test]
    fn a_kept_tape_holds_only_its_own_chunks() {
        let mut options = DeviceOptions::default();
        options.tapes.tape.chunk_bytes = CHUNK_BYTES_LOWEST;
        let device = device(&options);
        let range = whole_buffer(&device, 64);
        let before = device.tape_chunks().free;
        // Fills over more than one chunk of the smallest size.
        let fills = CHUNK_BYTES_LOWEST / WORD_BYTES;
        let mut recorder = device
            .begin_copy(&HEADER)
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        for value in 0..fills {
            recorder.fill_buffer(range, value);
        }
        let tape = recorder
            .finish()
            .unwrap_or_else(|error| panic!("a tape: {error}"));
        let written = device.tape_chunks().free;
        assert!(written + 1 < before, "the tape spans several chunks");
        let mut kept = tape.keep().unwrap_or_else(|error| panic!("kept: {error}"));
        assert_eq!(device.tape_chunks().free, written, "keeping takes no chunk");
        assert!(device.make_kept_form(&mut kept).is_ok());
        let form = kept.form().unwrap_or_else(|| panic!("a native form"));
        let main = device.objects.queues.native(QueueRole::Main);
        for _ in 0..3 {
            let submitted = reference(&device).resubmit_kept(main, form, &[]);
            assert!(submitted.is_ok(), "{submitted:?}");
            assert_eq!(
                device.tape_chunks().free,
                written,
                "an image that takes it again takes no chunk"
            );
        }
        drop(kept);
        assert_eq!(device.tape_chunks().free, before, "its chunks come back");
    }

    #[test]
    fn kept_tape_writing_readback_is_refused() {
        let device = device(&DeviceOptions::default());
        let range = whole_buffer(&device, 16);
        let ring = device
            .create_readback_ring(2, 16)
            .unwrap_or_else(|error| panic!("a ring: {error}"));
        let mut recorder = device
            .begin_copy(&HEADER)
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        let ticket = recorder.read_back(&ring, ReadSource::Buffer(range));
        assert!(ticket.is_ok(), "{ticket:?}");
        let tape = recorder
            .finish()
            .unwrap_or_else(|error| panic!("a tape: {error}"));
        let before = device.tape_chunks().free;
        assert_eq!(tape.keep().err(), Some(GpuError::KeptTapeWritesReadback));
        assert!(device.tape_chunks().free > before, "its chunks come back");
        // Nor does the realization keep one.
        let mut recorder = device
            .begin_copy(&HEADER)
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        let ticket = recorder.read_back(&ring, ReadSource::Buffer(range));
        assert!(ticket.is_ok(), "{ticket:?}");
        let tape = recorder
            .finish()
            .unwrap_or_else(|error| panic!("a tape: {error}"));
        let main = device.objects.queues.native(QueueRole::Main);
        let made = reference(&device).encode_kept(&tape, &device.handles(), main);
        assert_eq!(made.err(), Some(GpuError::KeptTapeWritesReadback));
    }
}
