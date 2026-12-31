//! What a native batch is for, and the axes of a count of groups it dispatches, said alike by the
//! layer and by its boundaries.

/// What a native batch is for: an image, or a submission outside an image. The layer sets it
/// before it encodes; a background batch opens in a background pool, and a boundary reports a
/// blocked epoch by it: a batch of an image closes within its image, a batch of loading or of
/// background work may stay open long without fault, under its own delay.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum BatchKind {
    /// A batch of the image in progress.
    Image,
    /// A batch submitted outside an image: of loading, of background work, or of a kept form
    /// encoded off the image.
    Background,
}

/// The axes of a group of threads and of a count of groups: the three axes of space, the
/// foundation's (`t3dd_math::AXES`).
pub const GROUP_AXES: usize = t3dd_math::AXES;
