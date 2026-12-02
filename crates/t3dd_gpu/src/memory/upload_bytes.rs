//! The writer of a slice of the upload ring: what the callback of an upload receives. It
//! writes only initialized bytes, so that memory a realization lends (mapped, never
//! initialized) and memory the reference backend lends (initialized at the opening of its
//! ring) are written the same way, and the reference backend reads its ring back as bytes.

use core::mem::MaybeUninit;

use crate::model::error::GpuError;

/// The memory a slice lends: mapped memory of a realization, or, under the option of the
/// reference backend only, its initialized memory.
enum Lent<'a> {
    /// Mapped memory of a realization, never read through this writer.
    Mapped(&'a mut [MaybeUninit<u8>]),
    /// The ring of the reference backend, initialized at its opening.
    #[cfg(any(test, feature = "reference-backend"))]
    Held(&'a mut [u8]),
}

/// A slice of the upload ring lent to a writer for the time of a callback: it writes only
/// initialized bytes, within the slice; past its end, nothing is written.
pub struct UploadBytes<'a> {
    lent: Lent<'a>,
}

impl core::fmt::Debug for UploadBytes<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("UploadBytes")
            .field("len", &self.len())
            .finish_non_exhaustive()
    }
}

/// The span `at .. at + count` of a slice of `len` bytes, or `gpu.out_of_bounds`.
fn span(at: usize, count: usize, len: usize) -> Result<core::ops::Range<usize>, GpuError> {
    at.checked_add(count)
        .filter(|&end| end <= len)
        .map(|end| at..end)
        .ok_or(GpuError::OutOfBounds {
            what: "a write past the end of an upload slice",
        })
}

impl<'a> UploadBytes<'a> {
    /// The writer of mapped memory a realization lends: what each realization wraps the slice
    /// of its boundary in.
    pub fn mapped(bytes: &'a mut [MaybeUninit<u8>]) -> UploadBytes<'a> {
        UploadBytes {
            lent: Lent::Mapped(bytes),
        }
    }

    /// The writer of the initialized ring of the reference backend.
    #[cfg(any(test, feature = "reference-backend"))]
    pub(crate) fn held(bytes: &'a mut [u8]) -> UploadBytes<'a> {
        UploadBytes {
            lent: Lent::Held(bytes),
        }
    }

    /// The bytes of the slice.
    pub fn len(&self) -> usize {
        match &self.lent {
            Lent::Mapped(bytes) => bytes.len(),
            #[cfg(any(test, feature = "reference-backend"))]
            Lent::Held(bytes) => bytes.len(),
        }
    }

    /// Whether the slice has no byte.
    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// Writes `bytes` from `at`: one check of the bounds and one copy.
    ///
    /// # Errors
    ///
    /// `gpu.out_of_bounds` past the end of the slice: no byte is written.
    pub fn write(&mut self, at: usize, bytes: &[u8]) -> Result<(), GpuError> {
        let span = span(at, bytes.len(), self.len())?;
        match &mut self.lent {
            Lent::Mapped(lent) => {
                if let Some(into) = lent.get_mut(span) {
                    into.write_copy_of_slice(bytes);
                }
            }
            #[cfg(any(test, feature = "reference-backend"))]
            Lent::Held(lent) => {
                if let Some(into) = lent.get_mut(span) {
                    into.copy_from_slice(bytes);
                }
            }
        }
        Ok(())
    }

    /// Writes `count` times `byte` from `at`.
    ///
    /// # Errors
    ///
    /// `gpu.out_of_bounds` past the end of the slice: no byte is written.
    pub fn fill(&mut self, at: usize, count: usize, byte: u8) -> Result<(), GpuError> {
        let span = span(at, count, self.len())?;
        match &mut self.lent {
            Lent::Mapped(lent) => {
                if let Some(into) = lent.get_mut(span) {
                    into.fill(MaybeUninit::new(byte));
                }
            }
            #[cfg(any(test, feature = "reference-backend"))]
            Lent::Held(lent) => {
                if let Some(into) = lent.get_mut(span) {
                    into.fill(byte);
                }
            }
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed (test): how long a switch under a live slice has to answer before the test lets
    /// the slice end; a switch that answers at once never waits for it.
    const SWITCH_PATIENCE: std::time::Duration = std::time::Duration::from_millis(200);

    #[test]
    fn upload_bytes_refuse_past_their_end() {
        // The memory of the reference backend: set to zero, read back as bytes.
        let mut held = [0_u8; 8];
        {
            let mut bytes = UploadBytes::held(&mut held);
            assert_eq!(
                bytes.write(4, &[1; 5]),
                Err(GpuError::OutOfBounds {
                    what: "a write past the end of an upload slice",
                })
            );
            assert!(matches!(
                bytes.fill(7, 2, 1),
                Err(GpuError::OutOfBounds { .. })
            ));
            assert!(matches!(
                bytes.write(usize::MAX, &[1]),
                Err(GpuError::OutOfBounds { .. })
            ));
        }
        // Refused, no byte changed.
        assert_eq!(held, [0; 8]);
        {
            let mut bytes = UploadBytes::held(&mut held);
            assert_eq!(bytes.write(4, &[1, 2, 3, 4]), Ok(()));
            assert_eq!(bytes.fill(0, 2, 9), Ok(()));
        }
        assert_eq!(held, [9, 9, 0, 0, 1, 2, 3, 4]);
        // Mapped memory refuses the same way.
        let mut mapped = [MaybeUninit::new(0_u8); 4];
        let mut bytes = UploadBytes::mapped(&mut mapped);
        assert_eq!(bytes.len(), 4);
        assert!(bytes.write(1, &[1; 4]).is_err());
        assert!(bytes.fill(4, 1, 1).is_err());
        assert_eq!(bytes.write(0, &[1; 4]), Ok(()));
        // A slice of the ring of the reference: refused past its end, the ring read again
        // holds no byte of it.
        let device = crate::retire::tests::device(&crate::backend::DeviceOptions::default());
        assert!(device.begin_upload_region(0).is_ok());
        let reference = crate::retire::tests::reference(&device);
        let mut refusals = Vec::new();
        let chunk = device.take_upload_chunk(0, 8, &mut |bytes| {
            refusals.push(bytes.write(5, &[3; 4]));
            refusals.push(bytes.fill(6, 4, 3));
        });
        let offset = chunk.map_or_else(|error| panic!("a slice: {error}"), |chunk| chunk.offset);
        assert!(
            refusals
                .iter()
                .all(|refusal| matches!(refusal, Err(GpuError::OutOfBounds { .. })))
        );
        let mut ring = Vec::new();
        let read = reference.read_upload_ring(offset, 8, &mut |bytes| ring = bytes.to_vec());
        assert_eq!(read, Ok(()));
        assert_eq!(ring, [0; 8]);
    }

    #[test]
    fn a_ring_switch_waits_for_its_live_slices() {
        use std::sync::Barrier;

        use crate::backend::DeviceOptions;
        use crate::backend::objects::{CreateRequest, RegionOutcome};
        use crate::memory::kinds::{BufferDesc, BufferUsage, MemoryKind};
        use crate::retire::tests::{buffer_desc, device};

        let device = device(&DeviceOptions::default());
        let backend = device.backend_ref();
        let ring = device.upload_ring();
        let grown = ring.region_bytes() * 2;
        // As the ring of the opening: memory the processor writes, a source of copies.
        let desc = BufferDesc {
            kind: MemoryKind::Upload,
            usage: BufferUsage::COPY_SOURCE.with(BufferUsage::SHADER_READ),
            ..buffer_desc(grown * u64::from(ring.regions() + ring.background_regions()))
        };
        let made = backend.create(&CreateRequest::Buffer {
            desc: &desc,
            at: None,
            upload_ring: true,
        });
        let new_ring = made.unwrap_or_else(|error| panic!("a buffer of the ring: {error}"));
        assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
        let alive = Barrier::new(2);
        let done = Barrier::new(2);
        let under_the_slice = std::thread::scope(|scope| {
            let writer = scope.spawn(|| {
                device.take_upload_chunk(0, 16, &mut |_| {
                    alive.wait();
                    done.wait();
                })
            });
            // A slice of the current ring is alive. The switch runs on its own thread: one
            // that waited for the bytes under the slice would block the test, so the slice
            // ends after a while, and the answer is checked only then.
            alive.wait();
            let (sent, received) = std::sync::mpsc::channel();
            let switcher = scope.spawn(move || {
                let _ = sent.send(backend.switch_upload_ring(new_ring));
            });
            let early = received.recv_timeout(SWITCH_PATIENCE);
            done.wait();
            assert!(writer.join().is_ok_and(|taken| taken.is_ok()));
            let switched = early.or_else(|_| received.recv());
            assert!(switcher.join().is_ok());
            switched.unwrap_or_else(|error| panic!("the switch answers: {error}"))
        });
        // Nothing changed under the live slice.
        assert_eq!(under_the_slice, Ok(RegionOutcome::NotYet));
        assert_eq!(backend.upload_taken(0), Ok(16));
        // The slice finished: the ring changes, its regions closed and never submitted.
        assert_eq!(
            backend.switch_upload_ring(new_ring),
            Ok(RegionOutcome::Opened)
        );
        assert_eq!(backend.upload_taken(0), Ok(0));
        assert!(matches!(
            backend.upload_write(0, 1, &mut |_| {}),
            Err(GpuError::UsageMismatch { .. })
        ));
        assert_eq!(
            backend.open_upload_region(0, None),
            Ok(RegionOutcome::Opened)
        );
        // A region of the new ring holds what the old one could not.
        assert!(backend.upload_write(0, grown, &mut |_| {}).is_ok());
        // Only a buffer with the mark of the ring is taken.
        let plain = backend
            .create(&CreateRequest::Buffer {
                desc: &desc,
                at: None,
                upload_ring: false,
            })
            .unwrap_or_else(|error| panic!("a buffer: {error}"));
        assert!(matches!(
            backend.switch_upload_ring(plain),
            Err(GpuError::UsageMismatch { .. })
        ));
    }

    #[test]
    fn the_ring_says_its_highest_level() {
        use crate::backend::DeviceOptions;
        use crate::backend::objects::RegionOutcome;
        use crate::commands::memory::memory_status_of;
        use crate::queue::QueueRole;
        use crate::queue::timeline::TimelinePoint;
        use crate::retire::tests::{device, reference};

        let device = device(&DeviceOptions::default());
        let ring = device.upload_ring();
        let main = device.queues().native(QueueRole::Main);
        let align = u64::from(device.capabilities().profile().limits.upload_align_bytes);
        // One image takes three steps of the region, the next one only one.
        let turn = |bytes: u64| {
            assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
            device
                .take_upload_chunk(0, bytes, &mut |_| {})
                .unwrap_or_else(|error| panic!("a slice: {error}"));
            let value = reference(&device).simulate_submission(main);
            ring.seal(
                0,
                TimelinePoint {
                    role: QueueRole::Main,
                    value,
                },
            )
            .unwrap_or_else(|error| panic!("sealed: {error}"));
            reference(&device).simulate_progress(main, value);
        };
        turn(3 * align);
        turn(align);
        // The service point that opens the region again reads what its last turn took.
        assert_eq!(device.begin_upload_region(0), Ok(RegionOutcome::Opened));
        assert_eq!(ring.high_bytes(), 3 * align, "the highest, not the last");
        assert_eq!(memory_status_of(&device, None).upload.high_bytes, 3 * align);
    }
}
