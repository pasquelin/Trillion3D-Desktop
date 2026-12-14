//! The record a step publishes for each entity it changed (`docs/design/frame.md` §3.9): 64
//! bytes, aligned on 16, the layout the graphics card reads. The position travels in two
//! `f32`, its high part and what is left of it, so that a consumer without `f64` (Metal)
//! rebuilds a position relative to its camera exact to the millimetre far from the origin, by
//! taking the high parts away first.

use t3dd_math::{AXES, QUAT_PARTS, Quat, Vec3, WorldPosition};

/// The flags of a record: what the consumer does differently with it. Each is a bit of the
/// format the graphics card reads (in the preparation of the render) and the processor too: a
/// place fixed by the format, never a choice.
pub mod flags {
    /// Fixed (format): the entity jumped (a respawn, a load): the consumer does not slide it from its former
    /// place.
    pub const TELEPORT: u32 = 1 << 0;
    /// Fixed (format): its placement is sheared: the record holds the nearest decomposition, counted.
    pub const SHEARED: u32 = 1 << 1;
    /// Fixed (format): reserved; the publication never sets it: a record of an instance the
    /// consumer does not hold is an entry.
    pub const APPEARED: u32 = 1 << 2;
    /// Fixed (format): the entity is gone, or lost its placement: the consumer forgets it.
    pub const VANISHED: u32 = 1 << 3;
    /// Fixed (format): the entity entered the set the output presents late (`LatePresented`).
    pub const LATE_IN: u32 = 1 << 4;
    /// Fixed (format): the entity left the set the output presents late.
    pub const LATE_OUT: u32 = 1 << 5;
    /// Fixed (format): the entity entered the set the processor interpolates (`CpuInterpolated`).
    pub const CPU_IN: u32 = 1 << 6;
    /// Fixed (format): the entity left the set the processor interpolates.
    pub const CPU_OUT: u32 = 1 << 7;
    /// Fixed (format): the entity is in the set the output presents late, after this step.
    pub const LATE_MEMBER: u32 = 1 << 8;
    /// Fixed (format): the entity is in the set the processor interpolates, after this step.
    pub const CPU_MEMBER: u32 = 1 << 9;
}

/// Fixed (format): the bytes of a record, read by the graphics card (§9, constants kept).
pub const TRANSFORM_RECORD_BYTES: usize = 64;

/// Fixed (format): the alignment of a record, that of a vector of four `f32` on the graphics
/// card.
pub const TRANSFORM_RECORD_ALIGN: usize = 16;

/// What a step publishes for one entity it changed: its instance, its flags, its position in
/// two parts, its rotation and its scale.
#[repr(C, align(16))]
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct TransformRecord {
    /// The index of the entity in its world, without its generation; each consumer maps it to
    /// its own places.
    pub instance: u32,
    /// The flags (`flags`).
    pub flags: u32,
    /// The position in `f32`.
    pub position_high: [f32; AXES],
    /// What the `f32` of the position leaves: the position less its high part.
    pub position_low: [f32; AXES],
    /// The rotation, a unit quaternion `x, y, z, w`.
    pub rotation: [f32; QUAT_PARTS],
    /// The scale on each axis.
    pub scale: [f32; AXES],
    /// The word the format reserves: zero in every record a step publishes, never read by the
    /// card; a consumer of the processor marks its own copies in it (`marked`).
    _reserved: u32,
}

/// Fixed (format): the value of the reserved word of a copy its consumer marked.
const CONSUMER_MARK: u32 = 1;

const _: () = assert!(size_of::<TransformRecord>() == TRANSFORM_RECORD_BYTES);
const _: () = assert!(align_of::<TransformRecord>() == TRANSFORM_RECORD_ALIGN);

impl TransformRecord {
    /// The record of `instance` with `flags`, at `position`, turned by `rotation` and scaled
    /// by `scale`: the position cut into its high and low parts.
    #[inline]
    pub fn new(
        instance: u32,
        flags: u32,
        position: WorldPosition,
        rotation: Quat,
        scale: Vec3,
    ) -> Self {
        let (position_high, position_low) = split_position(position);
        Self {
            instance,
            flags,
            position_high,
            position_low,
            rotation: rotation.to_array(),
            scale: scale.to_array(),
            _reserved: 0,
        }
    }

    /// The same record, marked by its consumer in the word the format reserves: a copy kept by
    /// the processor only, never handed to the card.
    #[inline]
    pub(crate) const fn marked(self) -> Self {
        Self {
            _reserved: CONSUMER_MARK,
            ..self
        }
    }

    /// Whether its consumer marked this copy (`marked`).
    #[inline]
    pub(crate) const fn is_marked(&self) -> bool {
        self._reserved == CONSUMER_MARK
    }

    /// The record of what `instance` lost, said by `flags` alone (`VANISHED`, `LATE_OUT`,
    /// `CPU_OUT`): the rest at zero, never read.
    #[inline]
    pub(crate) fn notice(instance: u32, flags: u32) -> Self {
        Self {
            instance,
            flags,
            ..Self::default()
        }
    }

    /// Whether `other` holds the same bits, word for word, as the card reads them: a `NaN` equals
    /// itself, `-0.0` differs from `0.0`.
    #[inline]
    pub(crate) fn same_bits(&self, other: &Self) -> bool {
        let bits = |record: &Self| {
            let mut words = [0_u32; TRANSFORM_RECORD_BYTES / size_of::<u32>()];
            let floats = record
                .position_high
                .iter()
                .chain(&record.position_low)
                .chain(&record.rotation)
                .chain(&record.scale);
            let [instance, flags, rest @ ..] = &mut words;
            *instance = record.instance;
            *flags = record.flags;
            for (word, float) in rest.iter_mut().zip(floats) {
                *word = float.to_bits();
            }
            if let Some(last) = words.last_mut() {
                *last = record._reserved;
            }
            words
        };
        bits(self) == bits(other)
    }

    /// Whether the record carries every flag of `mask`.
    #[inline]
    pub const fn has(&self, mask: u32) -> bool {
        self.flags & mask == mask
    }

    /// The position, rebuilt in `f64` from its two parts.
    #[inline]
    pub fn position(&self) -> WorldPosition {
        let [hx, hy, hz] = self.position_high.map(f64::from);
        let [lx, ly, lz] = self.position_low.map(f64::from);
        WorldPosition::from_array([hx + lx, hy + ly, hz + lz])
    }

    /// The rotation.
    #[inline]
    pub fn rotation(&self) -> Quat {
        Quat::from_array(self.rotation)
    }

    /// The scale.
    #[inline]
    pub fn scale(&self) -> Vec3 {
        Vec3::from_array(self.scale)
    }
}

/// The high part of each coordinate, in `f32`, and what is left of it, in `f32`: their sum in
/// `f64` gives the coordinate back to within the precision of the low part, a millimetre at
/// 10⁷ m and far better nearer.
#[inline]
pub fn split_position(position: WorldPosition) -> ([f32; AXES], [f32; AXES]) {
    let coordinates = position.to_array();
    // The narrowing is the point: the high part is the `f32` nearest the coordinate, and the
    // low part the `f32` nearest what it leaves.
    let high = coordinates.map(|coordinate| coordinate as f32);
    let mut low = [0.0_f32; AXES];
    for ((low, coordinate), high) in low.iter_mut().zip(coordinates).zip(high) {
        *low = (coordinate - f64::from(high)) as f32;
    }
    (high, low)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_record_is_64_bytes_its_fields_where_the_card_reads_them() {
        use core::mem::offset_of;
        assert_eq!(offset_of!(TransformRecord, instance), 0);
        assert_eq!(offset_of!(TransformRecord, flags), 4);
        assert_eq!(offset_of!(TransformRecord, position_high), 8);
        assert_eq!(offset_of!(TransformRecord, position_low), 20);
        assert_eq!(offset_of!(TransformRecord, rotation), 32);
        assert_eq!(offset_of!(TransformRecord, scale), 48);
        assert_eq!(offset_of!(TransformRecord, _reserved), 60);
    }

    #[test]
    fn far_positions_come_back_within_a_millimetre() {
        for far in [0.0, 1.5, -3.25e3, 1.0e7, -1.0e7 + 0.123_456, 9.999_999e6] {
            let position = WorldPosition::from_array([far, -far * 0.5, far + 0.001]);
            let record =
                TransformRecord::new(7, flags::TELEPORT, position, Quat::IDENTITY, Vec3::ONE);
            let back = record.position().to_array();
            for (back, given) in back.into_iter().zip(position.to_array()) {
                assert!((back - given).abs() <= 1.0e-3, "{back} against {given}");
            }
            assert!(record.has(flags::TELEPORT));
            assert!(!record.has(flags::TELEPORT | flags::SHEARED));
        }
    }
}
