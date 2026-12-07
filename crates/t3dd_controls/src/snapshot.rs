//! The snapshot: the last image composed, written once at the end as an uncompressed BMP of 32
//! bits per pixel, rows from the top (a negative height). Written by hand: no dependency.

use std::fs::File;
use std::io::{BufWriter, Write};
use std::path::Path;

use crate::canvas::Canvas;

/// Fixed (format): the bytes of the file header of a BMP.
const FILE_HEADER_BYTES: u32 = 14;

/// Fixed (format): the bytes of the information header of a BMP (its classic form).
const INFO_HEADER_BYTES: u32 = 40;

/// Fixed (format): the bits of a pixel, blue, green, red and a fourth byte.
const BITS_PER_PIXEL: u16 = 32;

/// Fixed (format): the planes of a BMP, always one.
const PLANES: u16 = 1;

/// Fixed (format): no compression.
const UNCOMPRESSED: u32 = 0;

/// Fixed (format): the resolution written, in pixels per meter (72 per inch); readers ignore it.
const PIXELS_PER_METER: i32 = 2835;

/// Writes `canvas` to `path`.
pub fn write(canvas: &Canvas, path: &Path) -> Result<(), String> {
    let failed = |error: std::io::Error| format!("the snapshot {}: {error}", path.display());
    let file = File::create(path).map_err(failed)?;
    let mut out = BufWriter::new(file);
    out.write_all(&header(canvas)?).map_err(failed)?;
    out.write_all(canvas.bytes()).map_err(failed)?;
    out.flush().map_err(failed)
}

/// The two headers of the file of `canvas`.
fn header(canvas: &Canvas) -> Result<Vec<u8>, String> {
    let too_large = || "the snapshot is too large for a BMP".to_owned();
    let image_bytes = u32::try_from(canvas.bytes().len()).map_err(|_| too_large())?;
    let offset = FILE_HEADER_BYTES + INFO_HEADER_BYTES;
    let file_bytes = offset.checked_add(image_bytes).ok_or_else(too_large)?;
    let width = i32::try_from(canvas.width()).map_err(|_| too_large())?;
    let height = i32::try_from(canvas.height()).map_err(|_| too_large())?;
    let mut bytes = Vec::with_capacity(offset as usize);
    bytes.extend_from_slice(b"BM");
    bytes.extend_from_slice(&file_bytes.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&offset.to_le_bytes());
    bytes.extend_from_slice(&INFO_HEADER_BYTES.to_le_bytes());
    bytes.extend_from_slice(&width.to_le_bytes());
    // Negative: the rows go from the top, as the canvas holds them.
    bytes.extend_from_slice(&(-height).to_le_bytes());
    bytes.extend_from_slice(&PLANES.to_le_bytes());
    bytes.extend_from_slice(&BITS_PER_PIXEL.to_le_bytes());
    bytes.extend_from_slice(&UNCOMPRESSED.to_le_bytes());
    bytes.extend_from_slice(&image_bytes.to_le_bytes());
    bytes.extend_from_slice(&PIXELS_PER_METER.to_le_bytes());
    bytes.extend_from_slice(&PIXELS_PER_METER.to_le_bytes());
    // No palette, and every color counts.
    bytes.extend_from_slice(&0u32.to_le_bytes());
    bytes.extend_from_slice(&0u32.to_le_bytes());
    Ok(bytes)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::widgets::test_kit::canvas as sized_canvas;

    #[test]
    fn the_header_says_the_size_and_the_order() {
        let canvas = sized_canvas(3, 2);
        let Ok(bytes) = header(&canvas) else {
            panic!("a small image has a header");
        };
        assert_eq!(bytes.len(), 54);
        assert_eq!(&bytes[0..2], b"BM");
        assert_eq!(bytes[2..6], (54u32 + 24).to_le_bytes());
        assert_eq!(bytes[18..22], 3i32.to_le_bytes());
        assert_eq!(bytes[22..26], (-2i32).to_le_bytes());
    }
}
