//! One face of the text: a font file of the system, read once, and the coordinates of the axes that
//! give each weight of the chart when the font is variable.
//!
//! A weight is taken from the font's own named instances (`Regular`, `Medium`, `Semibold`), read in
//! its `fvar` and `name` tables: their coordinates are those the font's makers chose for that
//! weight, on every axis (a weight is not always the number of its name on the `wght` axis, and
//! some fonts move a second axis with it). A variable font without the named instance gets the
//! number of the weight on its `wght` axis; a static font draws every weight with its one design
//! (no false bold) and says so.

use std::path::Path;

use ab_glyph::{Font, FontVec, VariableFont};

use super::{TextError, Weight};

/// Fixed (format): the tag of the axis of weight.
const WEIGHT_AXIS: [u8; 4] = *b"wght";

/// Fixed (format): the tag of the axis of optical size.
const OPTICAL_SIZE_AXIS: [u8; 4] = *b"opsz";

/// Fixed (format): the tag that opens a collection of fonts in one file.
const COLLECTION_TAG: [u8; 4] = *b"ttcf";

/// Fixed (format): the tag of the table of the axes and named instances of a variable font.
const FVAR_TAG: [u8; 4] = *b"fvar";

/// Fixed (format): the tag of the table of names.
const NAME_TAG: [u8; 4] = *b"name";

/// Fixed (format): a name in Unicode, as a font for Windows writes it (platform 3, encoding 1,
/// American English), the record every font of the system carries.
const NAME_PLATFORM: u16 = 3;
/// Fixed (format): see [`NAME_PLATFORM`].
const NAME_ENCODING: u16 = 1;
/// Fixed (format): see [`NAME_PLATFORM`].
const NAME_LANGUAGE: u16 = 0x0409;

/// Fixed (format): a coordinate of `fvar` is a fixed-point number of 16 fractional bits.
const FIXED_ONE: f32 = 65_536.0;

/// The coordinates of one weight: each axis tag with its value.
type Coordinates = Vec<([u8; 4], f32)>;

/// A face read from a file.
pub(super) struct Face {
    /// The font, its axes set to the weight and the optical size last drawn.
    font: FontVec,
    /// The coordinates of each weight, in the order of [`Weight::ALL`]; empty for a static font.
    weights: [Coordinates; Weight::COUNT],
    /// Whether each weight is drawn in its own design (false for a static font).
    exact_weights: bool,
    /// The range of the axis of optical size, if the font has one.
    optical_sizes: Option<(f32, f32)>,
    /// The weight and the optical size the axes are set to.
    applied: Option<(Weight, u32)>,
    /// The units of the font per em.
    units_per_em: f32,
}

impl Face {
    /// Reads the face at `path`, the font `index` of the file.
    pub(super) fn load(path: &Path, index: u32) -> Result<Self, TextError> {
        let failed = |reason: String| TextError {
            path: path.to_owned(),
            reason,
        };
        let data = std::fs::read(path).map_err(|error| failed(error.to_string()))?;
        let instances = named_instances(&data, index);
        let font = FontVec::try_from_vec_and_index(data, index)
            .map_err(|error| failed(error.to_string()))?;
        let units_per_em = font
            .units_per_em()
            .ok_or_else(|| failed("no units per em".to_owned()))?;
        let axes = font.variations();
        let has_axis = |tag: [u8; 4]| axes.iter().any(|axis| axis.tag == tag);
        let optical_sizes = axes
            .iter()
            .find(|axis| axis.tag == OPTICAL_SIZE_AXIS)
            .map(|axis| (axis.min_value, axis.max_value));
        let weights = Weight::ALL.map(|weight| {
            instances
                .iter()
                .find(|(name, _)| name == weight.instance_name())
                .map(|(_, coordinates)| coordinates.clone())
                .or_else(|| has_axis(WEIGHT_AXIS).then(|| vec![(WEIGHT_AXIS, weight.css_number())]))
                .unwrap_or_default()
        });
        let exact_weights = weights.iter().all(|coordinates| !coordinates.is_empty());
        Ok(Self {
            font,
            weights,
            exact_weights,
            optical_sizes,
            applied: None,
            units_per_em,
        })
    }

    /// Whether each weight of the chart is drawn in its own design.
    pub(super) fn exact_weights(&self) -> bool {
        self.exact_weights
    }

    /// The units of the font per em.
    pub(super) fn units_per_em(&self) -> f32 {
        self.units_per_em
    }

    /// The font, its axes set to `weight` and to the optical size of a text of `css_pixels`
    /// (the size of the chart times the scale of the text: optical sizes are counted in points of
    /// the layout, not in pixels of the screen). Off the image: called on a glyph not yet cached.
    pub(super) fn font_at(&mut self, weight: Weight, css_pixels: f32) -> &FontVec {
        let optical = self
            .optical_sizes
            .map(|(min, max)| css_pixels.clamp(min, max));
        let wanted = (weight, optical.unwrap_or_default().to_bits());
        if self.applied != Some(wanted) {
            for (tag, value) in &self.weights[weight as usize] {
                self.font.set_variation(tag, *value);
            }
            if let Some(optical) = optical {
                self.font.set_variation(&OPTICAL_SIZE_AXIS, optical);
            }
            self.applied = Some(wanted);
        }
        &self.font
    }

    /// The font, its axes as they are: for what does not change with a weight (the heights of
    /// a line, the glyph of a character).
    pub(super) fn font(&self) -> &FontVec {
        &self.font
    }
}

/// The named instances of the font `index` of `data`: each name with its coordinates. Empty when
/// the font is not variable or its tables do not read.
fn named_instances(data: &[u8], index: u32) -> Vec<(String, Coordinates)> {
    read_named_instances(data, index).unwrap_or_default()
}

/// See [`named_instances`]; `None` at the first byte that does not read.
fn read_named_instances(data: &[u8], index: u32) -> Option<Vec<(String, Coordinates)>> {
    let font = font_offset(data, index)?;
    let fvar = table(data, font, FVAR_TAG)?;
    let name = table(data, font, NAME_TAG)?;
    let axes_offset = usize::from(u16_at(fvar, 4)?);
    let axis_count = usize::from(u16_at(fvar, 8)?);
    let axis_size = usize::from(u16_at(fvar, 10)?);
    let instance_count = usize::from(u16_at(fvar, 12)?);
    let instance_size = usize::from(u16_at(fvar, 14)?);
    let tags: Vec<[u8; 4]> = (0..axis_count)
        .map(|axis| tag_at(fvar, axes_offset + axis * axis_size))
        .collect::<Option<_>>()?;
    let instances_offset = axes_offset + axis_count * axis_size;
    (0..instance_count)
        .filter_map(|instance| {
            let start = instances_offset + instance * instance_size;
            let name_id = u16_at(fvar, start)?;
            let coordinates = tags
                .iter()
                .enumerate()
                .map(|(axis, tag)| {
                    // A 16.16 fixed-point number: a float holds it to the precision an axis needs.
                    let raw = i32_at(fvar, start + 4 + axis * 4)?;
                    Some((*tag, raw as f32 / FIXED_ONE))
                })
                .collect::<Option<Coordinates>>()?;
            Some((name_string(name, name_id)?, coordinates))
        })
        .collect::<Vec<_>>()
        .into()
}

/// The offset of the font `index` in `data`: 0 for a single font, its entry in a collection.
fn font_offset(data: &[u8], index: u32) -> Option<usize> {
    if tag_at(data, 0)? == COLLECTION_TAG {
        let count = u32_at(data, 8)?;
        (index < count).then_some(())?;
        usize::try_from(u32_at(data, 12 + 4 * usize::try_from(index).ok()?)?).ok()
    } else {
        (index == 0).then_some(0)
    }
}

/// The bytes of the table `tag` of the font at `font` in `data`.
fn table(data: &[u8], font: usize, tag: [u8; 4]) -> Option<&[u8]> {
    let count = usize::from(u16_at(data, font + 4)?);
    (0..count).find_map(|record| {
        let start = font + 12 + record * 16;
        (tag_at(data, start)? == tag).then_some(())?;
        let offset = usize::try_from(u32_at(data, start + 8)?).ok()?;
        let length = usize::try_from(u32_at(data, start + 12)?).ok()?;
        data.get(offset..offset.checked_add(length)?)
    })
}

/// The name `name_id` of the table of names `name`, in American English.
fn name_string(name: &[u8], name_id: u16) -> Option<String> {
    let count = usize::from(u16_at(name, 2)?);
    let strings = usize::from(u16_at(name, 4)?);
    (0..count).find_map(|record| {
        let start = 6 + record * 12;
        let wanted = u16_at(name, start)? == NAME_PLATFORM
            && u16_at(name, start + 2)? == NAME_ENCODING
            && u16_at(name, start + 4)? == NAME_LANGUAGE
            && u16_at(name, start + 6)? == name_id;
        wanted.then_some(())?;
        let length = usize::from(u16_at(name, start + 8)?);
        let offset = strings + usize::from(u16_at(name, start + 10)?);
        let bytes = name.get(offset..offset + length)?;
        let units = bytes
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_be_bytes(*pair));
        char::decode_utf16(units)
            .collect::<Result<String, _>>()
            .ok()
    })
}

/// The big-endian 16 bits at `at` in `bytes`.
fn u16_at(bytes: &[u8], at: usize) -> Option<u16> {
    Some(u16::from_be_bytes(*bytes.get(at..)?.first_chunk()?))
}

/// The big-endian 32 bits at `at` in `bytes`.
fn u32_at(bytes: &[u8], at: usize) -> Option<u32> {
    Some(u32::from_be_bytes(*bytes.get(at..)?.first_chunk()?))
}

/// The big-endian signed 32 bits at `at` in `bytes`.
fn i32_at(bytes: &[u8], at: usize) -> Option<i32> {
    Some(i32::from_be_bytes(*bytes.get(at..)?.first_chunk()?))
}

/// The four bytes of a tag at `at` in `bytes`.
fn tag_at(bytes: &[u8], at: usize) -> Option<[u8; 4]> {
    bytes.get(at..)?.first_chunk().copied()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_too_short_has_no_instances() {
        assert!(named_instances(&[], 0).is_empty());
        assert!(named_instances(b"ttcf\0\0\0\0", 3).is_empty());
        assert!(named_instances(&[0, 1, 0, 0, 0, 9], 0).is_empty());
    }
}
