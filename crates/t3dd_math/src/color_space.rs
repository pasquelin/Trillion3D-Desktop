//! The matrix from one colour space to another, on linear light.
//!
//! The spaces and what they are made of ([`ColorSpace`], its primaries and its white) belong to the
//! foundation types; this module gives the one writing of the matrix between two of them,
//! [`linear_matrix`]. The values it takes and gives are linear light: a signal goes through its
//! transfer curve first (`TransferMath::decode`), and through the other one after.
//!
//! Two spaces of different whites are bound by the Bradford adaptation, the one ICC profiles and
//! the ACES transforms use: white stays white, and a grey stays grey.
//!
//! Computed in `f64`, rounded once to the `f32` a card reads.

use t3dd_base::{Chromaticity, ColorSpace};

use crate::{Mat3, Vec3};

/// Fixed (math): the parts of a colour, and the lines and columns of a matrix between two spaces.
const PARTS: usize = 3;

/// A matrix of `f64`, line after line.
type Lines = [[f64; PARTS]; PARTS];

/// Fixed (math): the matrix that changes nothing.
const IDENTITY: Lines = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];

/// Fixed (standard): the matrix of Bradford, from CIE XYZ to the responses of the cones in which a
/// white is adapted to another (ICC.1:2022, annex E; Lam, 1985).
const BRADFORD: Lines = [
    [0.8951, 0.2664, -0.1614],
    [-0.7502, 1.7135, 0.0367],
    [0.0389, -0.0685, 1.0296],
];

/// The matrix that takes a linear colour of `from` to the same colour in `to`, both on linear
/// light. `None` when either is a space a project named: only its configuration describes it.
///
/// Off the image: whoever draws keeps the result.
#[must_use]
pub fn linear_matrix(from: ColorSpace, to: ColorSpace) -> Option<Mat3> {
    let (to_xyz, white_from) = xyz_of(from)?;
    let (of_target, white_to) = xyz_of(to)?;
    if to_xyz == of_target {
        // The same primaries and white: the exact identity, not a product close to it.
        return Some(Mat3::IDENTITY);
    }
    let adapted = if white_from == white_to {
        to_xyz
    } else {
        product(&adaptation(white_from, white_to)?, &to_xyz)
    };
    Some(rounded(&product(&inverse(&of_target)?, &adapted)))
}

/// The matrix from the linear values of `space` to CIE XYZ relative to its own white, and that
/// white.
fn xyz_of(space: ColorSpace) -> Option<(Lines, Chromaticity)> {
    let data = space.data()?;
    if space == ColorSpace::CieXyzD65 {
        // Its values are the tristimulus ones already, whatever they give for a white.
        return Some((IDENTITY, data.white));
    }
    let primaries = [data.red, data.green, data.blue].map(coordinates);
    let columns = transposed(&primaries);
    let scale = applied(&inverse(&columns)?, white_xyz(data.white));
    Some((
        columns.map(|line| core::array::from_fn(|column| line[column] * scale[column])),
        data.white,
    ))
}

/// The adaptation of a colour seen under the white `from` to the white `to`, in CIE XYZ.
fn adaptation(from: Chromaticity, to: Chromaticity) -> Option<Lines> {
    let before = applied(&BRADFORD, white_xyz(from));
    let after = applied(&BRADFORD, white_xyz(to));
    let scaled: Lines = core::array::from_fn(|line| {
        BRADFORD[line].map(|term| term * after[line] / before[line])
    });
    Some(product(&inverse(&BRADFORD)?, &scaled))
}

/// The three coordinates of a chromaticity, whose sum is one.
fn coordinates(point: Chromaticity) -> [f64; PARTS] {
    [point.x, point.y, 1.0 - point.x - point.y]
}

/// The tristimulus values of the white `point`, its luminance one.
fn white_xyz(point: Chromaticity) -> [f64; PARTS] {
    coordinates(point).map(|part| part / point.y)
}

fn transposed(m: &Lines) -> Lines {
    core::array::from_fn(|line| core::array::from_fn(|column| m[column][line]))
}

fn dot(a: [f64; PARTS], b: [f64; PARTS]) -> f64 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}

fn cross(a: [f64; PARTS], b: [f64; PARTS]) -> [f64; PARTS] {
    [
        a[1] * b[2] - a[2] * b[1],
        a[2] * b[0] - a[0] * b[2],
        a[0] * b[1] - a[1] * b[0],
    ]
}

/// `m · v`.
fn applied(m: &Lines, v: [f64; PARTS]) -> [f64; PARTS] {
    m.map(|line| dot(line, v))
}

/// `a · b`: `b` applied first.
fn product(a: &Lines, b: &Lines) -> Lines {
    let columns = transposed(b);
    a.map(|line| columns.map(|column| dot(line, column)))
}

/// The inverse of `m`; `None` when its lines lie in one plane.
fn inverse(m: &Lines) -> Option<Lines> {
    let columns = [
        cross(m[1], m[2]),
        cross(m[2], m[0]),
        cross(m[0], m[1]),
    ];
    let determinant = dot(m[0], columns[0]);
    (determinant != 0.0)
        .then(|| transposed(&columns).map(|line| line.map(|term| term / determinant)))
}

/// `m` rounded to the nearest `f32`, by columns.
fn rounded(m: &Lines) -> Mat3 {
    let [x, y, z] = transposed(m).map(|column| column.map(|term| term as f32));
    Mat3::from_cols(
        Vec3::from_array(x),
        Vec3::from_array(y),
        Vec3::from_array(z),
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Fixed (test): how far a term may be from its published value, printed with four decimals.
    const PUBLISHED_STEP: f32 = 0.000_1;

    fn close(found: Mat3, lines: [[f32; PARTS]; PARTS]) {
        let found = found.to_cols_array();
        for (line, terms) in lines.iter().enumerate() {
            for (column, wanted) in terms.iter().enumerate() {
                let term = found[column * PARTS + line];
                assert!(
                    (term - wanted).abs() <= PUBLISHED_STEP,
                    "line {line}, column {column}: {term}, published {wanted}"
                );
            }
        }
    }

    fn matrix(from: ColorSpace, to: ColorSpace) -> Mat3 {
        linear_matrix(from, to).unwrap_or_else(|| panic!("{from} to {to}"))
    }

    /// The matrix of sRGB to XYZ (IEC 61966-2-1). The fault it sees: lines and columns exchanged.
    #[test]
    fn linear_srgb_to_xyz_is_the_published_one() {
        close(
            matrix(ColorSpace::LinearSrgb, ColorSpace::CieXyzD65),
            [
                [0.4124, 0.3576, 0.1805],
                [0.2126, 0.7152, 0.0722],
                [0.0193, 0.1192, 0.9505],
            ],
        );
    }

    /// The matrix of Rec. 2020 to Rec. 709 (ITU-R BT.2087). The fault it sees: the inverse taken of
    /// the wrong space.
    #[test]
    fn rec2020_to_linear_srgb_is_the_published_one() {
        close(
            matrix(ColorSpace::Rec2020Linear, ColorSpace::LinearSrgb),
            [
                [1.6605, -0.5876, -0.0728],
                [-0.1246, 1.1329, -0.0083],
                [-0.0182, -0.1006, 1.1187],
            ],
        );
    }

    /// The matrix of ACEScg to Rec. 709, its white adapted from that of ACES to D65 by Bradford.
    /// The fault it sees: the adaptation left out, or made the wrong way.
    #[test]
    fn acescg_to_linear_srgb_adapts_its_white() {
        close(
            matrix(ColorSpace::AcesCg, ColorSpace::LinearSrgb),
            [
                [1.7051, -0.6218, -0.0833],
                [-0.1303, 1.1408, -0.0105],
                [-0.0240, -0.1290, 1.1530],
            ],
        );
    }

    /// White stays white between every two spaces that have one of their own. The fault it sees:
    /// the scale of the primaries left out.
    #[test]
    fn white_stays_white() {
        let own = |space: &ColorSpace| *space != ColorSpace::CieXyzD65;
        for from in ColorSpace::KNOWN.into_iter().filter(own) {
            for to in ColorSpace::KNOWN.into_iter().filter(own) {
                let white = matrix(from, to).mul_vec3(Vec3::ONE).to_array();
                for part in white {
                    assert!(
                        (part - 1.0).abs() <= PUBLISHED_STEP,
                        "{from} to {to}: {white:?}"
                    );
                }
            }
        }
    }

    /// Two spaces of the same primaries give the exact identity, and a named one no matrix.
    #[test]
    fn same_primaries_change_nothing_and_a_named_space_has_none() {
        assert_eq!(
            matrix(ColorSpace::Srgb, ColorSpace::LinearSrgb),
            Mat3::IDENTITY
        );
        let key = t3dd_base::NameKey::new("studio").unwrap_or_else(|_| panic!("a key"));
        assert!(linear_matrix(ColorSpace::Named(key), ColorSpace::LinearSrgb).is_none());
    }
}
