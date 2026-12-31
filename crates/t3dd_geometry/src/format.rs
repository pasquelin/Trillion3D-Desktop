//! The format of a built mesh: the limits of a meshlet, the packed words of its header, the
//! records of its vertices, and the set of attributes a mesh carries (docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md §3.7).

use t3dd_math::octahedral::CodeBits;

use crate::shaders::generated::MeshletHeader;

/// Fixed (format): the version of the format of a built mesh (the header of a meshlet, the
/// records of the vertices, the packed triangles), shared with the cooking of P4 and the
/// hierarchy of P10; a change of the layout is a new version.
pub const MESHLET_FORMAT_VERSION: u32 = 1;

/// Fixed (format): the size of the header of a meshlet, in bytes.
pub const MESHLET_HEADER_BYTES: usize = 64;

/// Fixed (structure): the most vertices a meshlet holds, what a local index of 8 bits names.
pub const MAX_MESHLET_VERTICES: u16 = 256;

/// Fixed (structure): the most triangles a meshlet holds, what the field of the meshlet's
/// triangle in the visibility buffer holds (7 bits).
pub const MAX_MESHLET_TRIANGLES: u16 = 128;

/// The corners of a triangle, the least vertices a meshlet holds: the constant of the maths.
pub use t3dd_math::TRIANGLE_CORNERS;

/// Fixed (format): the most sets of texture coordinates a vertex carries, the bits of the mask
/// of the sets stored on the range of their meshlet ([`AttributeSet::ranged_uv_sets`]).
pub const MAX_UV_SETS: usize = u8::BITS as usize;

/// Fixed (format): the bits per coordinate of the octahedral code of a normal or a tangent.
pub(crate) const DIRECTION_CODE_BITS: CodeBits = CodeBits::SIXTEEN;

/// Fixed (format): the bits per coordinate of the octahedral code of the axis of the cone of a
/// meshlet.
pub(crate) const CONE_AXIS_CODE_BITS: CodeBits = CodeBits::EIGHT;

/// Fixed (format): the largest code of the sine bound of the cone of a meshlet; the bound is that
/// code over this one, and this one says the meshlet is never back-facing as a whole.
pub(crate) const CONE_SINE_CODE_TOP: u8 = u8::MAX;

/// Fixed (format): the flag of a meshlet closed by the 16-bit span of its positions, a triangle
/// that would have fit it otherwise refused for that span alone.
pub const MESHLET_FLAG_SPLIT: u8 = 0b1;

/// Fixed (format): where the second coordinate of the axis of the cone starts in
/// `cone_and_flags`.
const CONE_AXIS_V_SHIFT: u32 = u8::BITS;
/// Fixed (format): where the sine bound of the cone starts in `cone_and_flags`.
const CONE_SINE_SHIFT: u32 = u16::BITS;
/// Fixed (format): where the flags start in `cone_and_flags`.
const FLAGS_SHIFT: u32 = u16::BITS + u8::BITS;
/// Fixed (format): where the count of the triangles minus one starts in `counts_and_material`.
const TRIANGLE_COUNT_SHIFT: u32 = u8::BITS;
/// Fixed (format): where the material slot starts in `counts_and_material`.
const MATERIAL_SHIFT: u32 = u16::BITS;

/// Fixed (format): the words of the position of a vertex record: three offsets of 16 bits in the
/// grid of the mesh, then the bits of the vertex (the sign of the tangent).
pub const POSITION_WORDS: u32 = 2;
/// Fixed (format): the words of a colour of a vertex record, four floats of 16 bits.
pub const COLOR_WORDS: u32 = 2;
/// Fixed (format): the bit of the vertex bits set when the bitangent is the negated cross product
/// of the normal and the tangent.
pub const VERTEX_BIT_TANGENT_NEGATIVE: u32 = 0b1;

/// The attributes a built mesh carries per vertex, besides its position, and how its sets of
/// texture coordinates are stored.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct AttributeSet {
    /// A normal per vertex: one word, its octahedral code on 2 × 16 bits.
    pub normals: bool,
    /// A tangent per vertex: one word, its octahedral code on 2 × 16 bits; its sign is a bit of
    /// the position words ([`VERTEX_BIT_TANGENT_NEGATIVE`]).
    pub tangents: bool,
    /// The count of the sets of texture coordinates, one word each.
    pub uv_sets: u8,
    /// The sets stored as two unsigned 16-bit values on the range of their meshlet
    /// ([`crate::UvRange`]), one bit per set; the others are two floats of 16 bits.
    pub ranged_uv_sets: u8,
    /// A linear colour per vertex: two words, four floats of 16 bits (red, green, blue, alpha).
    pub colors: bool,
}

/// Where each attribute sits in a vertex record, in words from its start.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct VertexLayout {
    /// The words of a record.
    pub words: u32,
    /// The word of the normal.
    pub normal: Option<u32>,
    /// The word of the tangent.
    pub tangent: Option<u32>,
    /// The word of the first set of texture coordinates, the others following it.
    pub first_uv: u32,
    /// The first word of the colour.
    pub color: Option<u32>,
}

impl AttributeSet {
    /// Where each attribute sits in a vertex record.
    pub fn layout(&self) -> VertexLayout {
        /// The place of an attribute of `words` words at `next`, if it is present, and the next
        /// place.
        fn take(next: &mut u32, present: bool, words: u32) -> Option<u32> {
            let at = *next;
            if present {
                *next += words;
            }
            present.then_some(at)
        }
        let mut next = POSITION_WORDS;
        let normal = take(&mut next, self.normals, 1);
        let tangent = take(&mut next, self.tangents, 1);
        let first_uv = next;
        next += u32::from(self.uv_sets);
        let color = take(&mut next, self.colors, COLOR_WORDS);
        VertexLayout {
            words: next,
            normal,
            tangent,
            first_uv,
            color,
        }
    }
}

/// The word `cone_and_flags` of a header: the octahedral code of the axis, the code of the sine
/// bound, the flags.
pub(crate) fn cone_and_flags(axis: [u16; t3dd_math::PAIR_PARTS], sine: u8, flags: u8) -> u32 {
    u32::from(axis[0])
        | (u32::from(axis[1]) << CONE_AXIS_V_SHIFT)
        | (u32::from(sine) << CONE_SINE_SHIFT)
        | (u32::from(flags) << FLAGS_SHIFT)
}

/// The word `counts_and_material` of a header; both counts are at least one and fit their 8 bits
/// once one is taken off.
pub(crate) fn counts_and_material(vertices: u32, triangles: u32, material_slot: u16) -> u32 {
    (vertices - 1)
        | ((triangles - 1) << TRIANGLE_COUNT_SHIFT)
        | (u32::from(material_slot) << MATERIAL_SHIFT)
}

/// Two values of 16 bits in one word, the first in the low half.
pub(crate) fn pair(low: u16, high: u16) -> u32 {
    u32::from(low) | (u32::from(high) << u16::BITS)
}

// The header is exactly its declared size, with no padding: what `Pod` also proves.
const _: () = assert!(core::mem::size_of::<MeshletHeader>() == MESHLET_HEADER_BYTES);
