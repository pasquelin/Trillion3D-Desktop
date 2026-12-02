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
    }
}
