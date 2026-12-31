//! The picture of the panel: its lines written in light letters on a dark ground, opaque, so that it
//! reads the same over any image.

use t3dd_base::{ColorSpace, TransferCurve};
use t3dd_gpu::{EXTENT_AXES, TextureFormat};
use t3dd_math::color::TransferMath as _;
use t3dd_math::color_space::linear_matrix;
use t3dd_math::half::to_half;
use t3dd_math::{Mat3, Vec3};
use t3dd_present::{FinalProfile, OutputLight};
use t3dd_settings::SettingList;

use crate::drawer::Place;
use crate::font::{LETTER_DOTS, is_drawn, rows_of};
use crate::lines::{NAME_COLUMNS, ROWS};
use crate::settings::DebugPanelSettings;

/// Fixed (format): the red, the green and the blue of a colour.
const CHANNELS: usize = 3;

/// The three inks of the panel.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Inks<Ink> {
    ground: Ink,
    figure: Ink,
    /// Of the names of the lines and of the note.
    name: Ink,
}

/// The colours of the panel, in bytes of a screen of the standard range.
pub(crate) type Colours = Inks<[u8; CHANNELS]>;

impl Colours {
    /// Those of `settings`.
    pub(crate) fn of(settings: &DebugPanelSettings) -> Self {
        let bytes = |list: &SettingList<f64>| {
            let mut bytes = [0; CHANNELS];
            for (byte, part) in bytes.iter_mut().zip(list.iter()) {
                *byte = (part * f64::from(u8::MAX)).round() as u8;
            }
            bytes
        };
        Self {
            ground: bytes(&settings.ground_color),
            figure: bytes(&settings.figure_color),
            name: bytes(&settings.name_color),
        }
    }
}

/// Fixed (structure): the dots between two letters, on the grid of the font.
const LETTER_GAP: u32 = 1;
/// Fixed (structure): the dots between two lines, on the grid of the font.
const LINE_GAP: u32 = 3;
/// Fixed (structure): the dots around the lines, on the grid of the font.
const BORDER: u32 = 4;
/// Fixed (structure): the borders along an axis, one on each side.
const SIDES: u32 = 2;

/// Fixed (format): the bytes of the widest texel of a window, four half floats.
const TEXEL_MOST: usize = 8;
/// Fixed (standard): the light of the signal 1 of the perceptual quantiser, in cd/m² (SMPTE ST 2084).
const PQ_PEAK: f32 = 10_000.0;

/// The dots of a panel of `columns` letters a line, across and down.
const fn dots_of(columns: u32) -> [u32; EXTENT_AXES] {
    [
        SIDES * BORDER + columns * (LETTER_DOTS[0] + LETTER_GAP) - LETTER_GAP,
        SIDES * BORDER + ROWS * (LETTER_DOTS[1] + LINE_GAP) - LINE_GAP,
    ]
}

/// The size in pixels of the panel at `place`.
pub(crate) fn extent_of(place: Place) -> [u32; EXTENT_AXES] {
    dots_of(place.columns).map(|dots| dots.saturating_mul(place.dot))
}

/// Whether a panel is drawn in `format`: the formats of a window, of the standard range and of a
/// high one.
pub(crate) const fn draws_in(format: TextureFormat) -> bool {
    matches!(
        format,
        TextureFormat::Bgra8Unorm | TextureFormat::Rgba8Unorm | TextureFormat::Rgba16Float
    )
}

/// The signal of `colour`, in bytes of a screen of the standard range, on an output of `light`: its
/// white is the white of a page there, on the primaries and the curve of the output.
fn signal_of(colour: [u8; CHANNELS], light: OutputLight) -> [f32; CHANNELS] {
    let screen = colour.map(|part| f32::from(part) / f32::from(u8::MAX));
    if light.profile == FinalProfile::Sdr {
        return screen;
    }
    let linear = screen.map(|part| TransferCurve::Srgb.decode(part) * light.paper_white);
    let wide = || {
        // Two spaces the engine describes: there is always a matrix.
        linear_matrix(ColorSpace::LinearSrgb, ColorSpace::Rec2020Linear)
            .unwrap_or(Mat3::IDENTITY)
            .mul_vec3(Vec3::from_array(linear))
            .to_array()
    };
    match light.profile {
        FinalProfile::Sdr | FinalProfile::ExtendedLinear => linear,
        FinalProfile::Hdr10Pq => wide().map(|part| TransferCurve::Pq.encode(part / PQ_PEAK)),
        FinalProfile::Hlg => wide().map(|part| TransferCurve::Hlg.encode(part)),
    }
}

/// The bytes of an opaque texel of `colour` in `format`, on an output of `light`, and how many they
/// are.
fn texel_of(
    colour: [u8; CHANNELS],
    format: TextureFormat,
    light: OutputLight,
) -> ([u8; TEXEL_MOST], usize) {
    let signal = signal_of(colour, light);
    let [red, green, blue] = signal;
    let mut texel = [0; TEXEL_MOST];
    let mut len = 0;
    let mut put = |bytes: &[u8]| {
        for (to, from) in texel.iter_mut().skip(len).zip(bytes) {
            *to = *from;
        }
        len += bytes.len();
    };
    if matches!(format, TextureFormat::Rgba16Float) {
        for part in [red, green, blue, 1.0] {
            put(&to_half(part).to_le_bytes());
        }
    } else {
        let byte = |part: f32| (part * f32::from(u8::MAX)).round() as u8;
        let [red, green, blue] = signal.map(byte);
        put(&if matches!(format, TextureFormat::Bgra8Unorm) {
            [blue, green, red, u8::MAX]
        } else {
            [red, green, blue, u8::MAX]
        });
    }
    (texel, len)
}

/// What the dot `[x, y]` of the panel that shows `lines`, of `columns` letters at most, is drawn in,
/// among the three `inks`.
fn ink_at<'a, Ink>(
    lines: &[String],
    columns: u32,
    inks: &'a Inks<Ink>,
    [x, y]: [u32; EXTENT_AXES],
) -> &'a Ink {
    let drawn = || {
        let (x, y) = (x.checked_sub(BORDER)?, y.checked_sub(BORDER)?);
        let [wide, high] = [LETTER_DOTS[0] + LETTER_GAP, LETTER_DOTS[1] + LINE_GAP];
        let (row, column) = (y / high, x / wide);
        // Every letter the panel writes takes one byte.
        let line = lines.get(usize::try_from(row).ok()?)?;
        let letter = *line.as_bytes().get(usize::try_from(column).ok()?)?;
        let bits = *rows_of(char::from(letter)).get(usize::try_from(y % high).ok()?)?;
        let name = usize::try_from(column).ok()? < NAME_COLUMNS || row + 1 == ROWS;
        (column < columns && is_drawn(bits, x % wide)).then_some(if name {
            &inks.name
        } else {
            &inks.figure
        })
    };
    drawn().unwrap_or(&inks.ground)
}

/// The texels of the panel that shows `lines`, in `format` for an output of `light`, as large as
/// `place` says, each row taking `row_bytes`. Off the image.
pub(crate) fn texels_of(
    lines: &[String],
    colours: &Colours,
    (format, light): (TextureFormat, OutputLight),
    place: Place,
    row_bytes: u32,
) -> Vec<u8> {
    let inks = Inks {
        ground: texel_of(colours.ground, format, light),
        figure: texel_of(colours.figure, format, light),
        name: texel_of(colours.name, format, light),
    };
    let [across, down] = dots_of(place.columns);
    let row_bytes = usize::try_from(row_bytes).unwrap_or(0);
    let dot = usize::try_from(place.dot).unwrap_or(1);
    let rows = usize::try_from(down).unwrap_or(0).saturating_mul(dot);
    let mut texels = Vec::with_capacity(row_bytes.saturating_mul(rows));
    let mut row = Vec::new();
    for y in 0..down {
        row.clear();
        for x in 0..across {
            let (texel, len) = ink_at(lines, place.columns, &inks, [x, y]);
            for _ in 0..dot {
                row.extend(texel.iter().take(*len));
            }
        }
        // The end of a row is never read; a row is never cut.
        row.resize(row.len().max(row_bytes), 0);
        for _ in 0..dot {
            texels.extend_from_slice(&row);
        }
    }
    texels
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed (test): the bytes of a texel of the standard range.
    const TEXEL: usize = 4;
    const STANDARD: OutputLight = OutputLight {
        profile: FinalProfile::Sdr,
        paper_white: 1.0,
    };

    /// The place of a panel of dots of `dot` pixels.
    fn of_dot(dot: u32) -> Place {
        Place {
            dot,
            ..Place::LEAST
        }
    }

    /// The colour of the texel `[x, y]` of `texels`, of a panel of dots of `dot` pixels.
    fn texel(texels: &[u8], [x, y]: [u32; 2], dot: u32) -> [u8; TEXEL] {
        let at = usize::try_from(y * extent_of(of_dot(dot))[0] + x).unwrap_or(0) * TEXEL;
        core::array::from_fn(|part| texels[at + part])
    }

    /// The letter `L` of the first line: its left stroke drawn, its right side not; the same
    /// picture at each size of dot, and the red and the blue in their place.
    #[test]
    fn a_letter_is_drawn_at_its_place() {
        let lines = [String::from("L")];
        let colours = Colours::of(&DebugPanelSettings::default());
        let (name, ground) = (colours.name, colours.ground);
        for dot in [1, 3] {
            for (format, red) in [
                (TextureFormat::Rgba8Unorm, 0),
                (TextureFormat::Bgra8Unorm, 2),
            ] {
                let texels = texels_of(&lines, &colours, (format, STANDARD), of_dot(dot), 0);
                let [width, height] = extent_of(of_dot(dot));
                assert_eq!(texels.len(), (width * height) as usize * TEXEL);
                let at = |x: u32, y: u32| texel(&texels, [x * dot, y * dot], dot);
                let stroke = at(BORDER, BORDER);
                assert_eq!((stroke[red], stroke[2 - red]), (name[0], name[2]));
                assert_eq!(at(BORDER + 1, BORDER)[red], ground[0]);
                assert_eq!(at(BORDER + 4, BORDER + 6)[red], name[0], "its foot");
                assert_eq!(at(0, 0)[3], u8::MAX, "opaque");
            }
        }
    }

    /// The panel is as wide as the letters asked, and a letter past them is cut. Fault to see failing:
    /// the width of the default whatever the setting says.
    #[test]
    fn a_narrower_panel_cuts_its_lines() {
        let narrow = Place {
            columns: 20,
            ..Place::LEAST
        };
        let [width, height] = extent_of(narrow);
        assert_eq!(
            width,
            2 * BORDER + 20 * (LETTER_DOTS[0] + LETTER_GAP) - LETTER_GAP
        );
        assert_eq!(height, extent_of(Place::LEAST)[1]);
        let colours = Colours::of(&DebugPanelSettings::default());
        let format = (TextureFormat::Rgba8Unorm, STANDARD);
        let shown = texels_of(&["L".repeat(20)], &colours, format, narrow, 0);
        let longer = texels_of(&["L".repeat(34)], &colours, format, narrow, 0);
        assert!(shown == longer, "the letters past the twentieth are cut");
        assert_eq!(shown.len(), (width * height) as usize * TEXEL);
    }

    /// A window of a high range shows the white of the panel at the white of a page, in the signal
    /// its profile encodes: 1 for a linear one, the published signals of 203 cd/m² for the other two
    /// (ITU-R BT.2408: 58 % and 75 %). Fault to see failing: the bytes of the standard range written
    /// as they are (a white of 1 is then 10 000 cd/m²).
    #[test]
    fn the_white_of_the_panel_is_the_white_of_a_page_in_every_profile() {
        /// Fixed (standard): the white of a page, in cd/m², and its light in hybrid log-gamma
        /// (ITU-R BT.2408).
        const PAGE: [f32; 2] = [203.0, 0.265];
        for (profile, paper_white, expected) in [
            (FinalProfile::Sdr, 1.0, 1.0),
            (FinalProfile::ExtendedLinear, 1.0, 1.0),
            (FinalProfile::Hdr10Pq, PAGE[0], 0.58),
            (FinalProfile::Hlg, PAGE[1], 0.75),
        ] {
            let light = OutputLight {
                profile,
                paper_white,
            };
            let format = TextureFormat::Rgba16Float;
            let (texel, len) = texel_of([u8::MAX; CHANNELS], format, light);
            assert_eq!(len, format.texel_bytes() as usize);
            let parts: [f32; 4] = core::array::from_fn(|part| {
                t3dd_math::half::from_half(u16::from_le_bytes([
                    texel[2 * part],
                    texel[2 * part + 1],
                ]))
            });
            for part in &parts[..CHANNELS] {
                assert!((part - expected).abs() < 0.005, "{profile:?}: {parts:?}");
            }
            assert_eq!(parts[3], 1.0, "opaque");
        }
    }

    /// The panel of a window of a high range has the rows and the letters of the others, and a colour
    /// keeps its hue: a pure red on the wide primaries has a part of green. Every format a window can
    /// take has a panel.
    #[test]
    fn a_panel_is_drawn_in_every_format_of_a_window() {
        let lines = [String::from("L")];
        let colours = Colours::of(&DebugPanelSettings::default());
        for format in t3dd_present::SDR_FORMATS
            .into_iter()
            .chain([TextureFormat::Rgba16Float])
        {
            assert!(draws_in(format));
            let texels = texels_of(&lines, &colours, (format, STANDARD), Place::LEAST, 0);
            let [width, height] = extent_of(Place::LEAST);
            let texel = format.texel_bytes() as usize;
            assert_eq!(texels.len(), (width * height) as usize * texel);
            let at = |x: u32, y: u32| {
                let at = (y * width + x) as usize * texel;
                &texels[at..at + texel]
            };
            let (name, len) = texel_of(colours.name, format, STANDARD);
            assert_eq!(at(BORDER, BORDER), &name[..len], "a stroke");
            assert_ne!(at(BORDER + 1, BORDER), &name[..len], "the ground");
        }
        let wide = OutputLight {
            profile: FinalProfile::Hdr10Pq,
            paper_white: 203.0,
        };
        let [red, green, _] = signal_of([u8::MAX, 0, 0], wide);
        assert!(green > 0.0 && red > green, "{red} {green}");
    }

    /// The letters stand out of the ground by the ratio of contrast of a text of WCAG 2.2 (4.5).
    #[test]
    fn the_letters_contrast_with_the_ground() {
        let colours = Colours::of(&DebugPanelSettings::default());
        let light = |colour: [u8; CHANNELS]| {
            let [red, green, blue] = colour.map(|part| {
                let part = f64::from(part) / 255.0;
                if part <= 0.040_45 {
                    part / 12.92
                } else {
                    ((part + 0.055) / 1.055).powf(2.4)
                }
            });
            0.2126 * red + 0.7152 * green + 0.0722 * blue
        };
        for colour in [colours.name, colours.figure] {
            let ratio = (light(colour) + 0.05) / (light(colours.ground) + 0.05);
            assert!(ratio >= 4.5, "{ratio}");
        }
    }
}
