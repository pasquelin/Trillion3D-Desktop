//! The words of a [`DrawDelta`]: how the extraction packs what a component says, and how the
//! intake reads it back. The layout is that of `shaders/scene.slang`.

use t3dd_base::{Fnv, NameKey, RawHandle, StableId};
use t3dd_math::half::{from_half, to_half};

use crate::component::{DrawFlags, LodChoice, MeshShape, MeshSource, MotionHint, RenderedMesh};
use crate::shaders::generated::{DrawDelta, InstanceRecord};

/// Fixed (format): the flags of an instance, the bits the shaders read.
pub mod flags {
    /// Fixed (format): drawn.
    pub const VISIBLE: u16 = 1 << 0;
    /// Fixed (format): casts a shadow.
    pub const CASTS_SHADOW: u16 = 1 << 1;
    /// Fixed (format): both sides of its faces are drawn.
    pub const TWO_SIDED: u16 = 1 << 2;
    /// Fixed (format): may hide others.
    pub const OCCLUDER: u16 = 1 << 3;
    /// Fixed (format): tested against what may hide it.
    pub const OCCLUDEE: u16 = 1 << 4;
    /// Fixed (format): where the two bits of the hint of motion start.
    pub const MOTION_SHIFT: u32 = 5;
    /// Fixed (format): in the head of a step alone: the step publishes the whole world.
    pub const COMPLETE: u16 = 1 << 15;
}

/// Fixed (format): « no mesh », « no slot », « no mover »: the word no place ever takes.
pub const NONE: u32 = u32::MAX;

/// Fixed (format): the forced level that says « none ».
const NO_FORCED_LEVEL: u8 = u8::MAX;

/// Fixed (format): the bits of the second and of the third field of a packed word of bytes.
const BYTE: u32 = u8::BITS;
/// Fixed (format): the bits of the low half of a word.
const HALF: u32 = u16::BITS;

/// Fixed (format): the largest value of a channel of the tint of an instance, 10 bits.
const TINT_TOP: f32 = 1023.0;
/// Fixed (format): the bits of a channel of the tint of an instance.
const TINT_BITS: u32 = 10;

/// Fixed (format): what a value of the channel says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
#[repr(u8)]
pub enum DeltaKind {
    /// The head of a step.
    Header = 0,
    /// An entity new to the render.
    Add = 1,
    /// An entity whose component changed: its whole new state.
    Changed = 2,
    /// An entity that is gone, or lost its component.
    Remove = 3,
}

/// Fixed (format): the kinds of a source of mesh, as the words say them.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
#[repr(u8)]
pub enum SourceKind {
    /// An asset, by its identity.
    Asset = 0,
    /// A basic shape.
    Shape = 1,
    /// A mesh registered by its name.
    Named = 2,
}

impl SourceKind {
    /// The kind `word` says; `None` for a word no writer writes.
    pub(crate) fn of_word(word: u32) -> Option<Self> {
        [Self::Asset, Self::Shape, Self::Named]
            .into_iter()
            .find(|known| *known as u32 == word)
    }
}

/// The source of a mesh in the words it travels and is kept in: compared bit for bit, never
/// decoded to know whether it changed. 20 bytes with its kind.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct MeshKey {
    /// The kind of the source.
    pub kind: SourceKind,
    /// Its words.
    pub words: [u32; t3dd_math::VEC4_AXES],
}

/// The kinds of a shape, in the low byte of the first word of its source.
mod shape_kind {
    /// Fixed (format): a box.
    pub(super) const BOX: u32 = 0;
    /// Fixed (format): a sphere.
    pub(super) const SPHERE: u32 = 1;
    /// Fixed (format): a plane.
    pub(super) const PLANE: u32 = 2;
    /// Fixed (format): a cylinder.
    pub(super) const CYLINDER: u32 = 3;
    /// Fixed (format): a cone.
    pub(super) const CONE: u32 = 4;
    /// Fixed (format): a capsule.
    pub(super) const CAPSULE: u32 = 5;
    /// Fixed (format): a torus.
    pub(super) const TORUS: u32 = 6;
}

impl MeshKey {
    /// The words of `source`. A name travels by its fingerprint: the registry of the meshes
    /// refuses two names that share one.
    pub fn of(source: &MeshSource) -> Self {
        match *source {
            MeshSource::Asset(asset) => Self {
                kind: SourceKind::Asset,
                words: words_of(asset.0.to_bits()),
            },
            MeshSource::Shape(shape) => Self::of_shape(shape),
            MeshSource::Named(name) => Self::of_name(name),
        }
    }

    /// The words of the mesh registered under `name`.
    pub fn of_name(name: NameKey) -> Self {
        Self {
            kind: SourceKind::Named,
            words: words_of(u128::from(Fnv::start().text(name.as_str()).value())),
        }
    }

    /// The number of a mesh registered under a name, the fingerprint of that name: the same in every
    /// world and at every launch. `None` for another source.
    pub fn number(&self) -> Option<u64> {
        let [low, high, ..] = self.words;
        (self.kind == SourceKind::Named).then_some(u64::from(high) << u32::BITS | u64::from(low))
    }

    /// The words of `shape`.
    fn of_shape(shape: MeshShape) -> Self {
        let (kind, cells, [a, b, c]) = match shape {
            MeshShape::Box { half } => (shape_kind::BOX, 0, half),
            MeshShape::Sphere { radius, segments } => {
                (shape_kind::SPHERE, segments, [radius, 0.0, 0.0])
            }
            MeshShape::Plane {
                half: [x, z],
                cells,
            } => (shape_kind::PLANE, cells, [x, z, 0.0]),
            MeshShape::Cylinder {
                radius,
                half_height,
                segments,
            } => (shape_kind::CYLINDER, segments, [radius, half_height, 0.0]),
            MeshShape::Cone {
                radius,
                height,
                segments,
            } => (shape_kind::CONE, segments, [radius, height, 0.0]),
            MeshShape::Capsule {
                radius,
                half_height,
                segments,
            } => (shape_kind::CAPSULE, segments, [radius, half_height, 0.0]),
            MeshShape::Torus {
                major,
                minor,
                segments,
            } => (shape_kind::TORUS, segments, [major, minor, 0.0]),
        };
        Self {
            kind: SourceKind::Shape,
            words: [
                kind | (u32::from(cells) << BYTE),
                a.to_bits(),
                b.to_bits(),
                c.to_bits(),
            ],
        }
    }

    /// The shape these words say; `None` for another source, or for words no shape writes.
    pub fn shape(&self) -> Option<MeshShape> {
        if self.kind != SourceKind::Shape {
            return None;
        }
        let [head, a, b, c] = self.words;
        let [a, b, c] = [a, b, c].map(f32::from_bits);
        let segments = low_half(head >> BYTE);
        match head & u32::from(u8::MAX) {
            shape_kind::BOX => Some(MeshShape::Box { half: [a, b, c] }),
            shape_kind::SPHERE => Some(MeshShape::Sphere {
                radius: a,
                segments,
            }),
            shape_kind::PLANE => Some(MeshShape::Plane {
                half: [a, b],
                cells: segments,
            }),
            shape_kind::CYLINDER => Some(MeshShape::Cylinder {
                radius: a,
                half_height: b,
                segments,
            }),
            shape_kind::CONE => Some(MeshShape::Cone {
                radius: a,
                height: b,
                segments,
            }),
            shape_kind::CAPSULE => Some(MeshShape::Capsule {
                radius: a,
                half_height: b,
                segments,
            }),
            shape_kind::TORUS => Some(MeshShape::Torus {
                major: a,
                minor: b,
                segments,
            }),
            _ => None,
        }
    }
}

/// The four words of `bits`, least significant first.
fn words_of(bits: u128) -> [u32; t3dd_math::VEC4_AXES] {
    let bytes = bits.to_le_bytes();
    bytemuck::pod_read_unaligned(&bytes)
}

/// The low half of `word`.
fn low_half(word: u32) -> u16 {
    let [low, high, _, _] = word.to_le_bytes();
    u16::from_le_bytes([low, high])
}

/// The high half of `word`.
fn high_half(word: u32) -> u16 {
    low_half(word >> HALF)
}

/// Two halves in one word, `low` first.
fn pair(low: u16, high: u16) -> u32 {
    u32::from(low) | (u32::from(high) << HALF)
}

/// Fixed (format): the word of an instance said to move, after those of one observed and one still.
const MOVING: u16 = 2;

/// The bits of `flags` and of `motion`.
fn flag_bits(flags: DrawFlags, motion: MotionHint) -> u16 {
    let bit = |said: bool, bit: u16| if said { bit } else { 0 };
    let motion: u16 = match motion {
        MotionHint::Observe => 0,
        MotionHint::Still => 1,
        MotionHint::Moving => MOVING,
    };
    bit(flags.visible, flags::VISIBLE)
        | bit(flags.casts_shadow, flags::CASTS_SHADOW)
        | bit(flags.two_sided, flags::TWO_SIDED)
        | bit(flags.occluder, flags::OCCLUDER)
        | bit(flags.occludee, flags::OCCLUDEE)
        | (motion << flags::MOTION_SHIFT)
}

/// The word of `lod`: the bias, then the forced level.
fn lod_word(lod: LodChoice) -> u32 {
    let [bias] = lod.bias_eighths.to_le_bytes();
    let forced = lod.forced.unwrap_or(NO_FORCED_LEVEL);
    u32::from(bias) | (u32::from(forced) << BYTE)
}

/// The stable number of the object `identity`, for the passes of identifiers and the selection:
/// 32 bits of the hash of its identity, never zero, which says « no object ».
fn object_number(identity: Option<StableId>) -> u32 {
    let Some(identity) = identity else {
        return 0;
    };
    let hash = Fnv::start()
        .bytes(&identity.to_bits().to_le_bytes())
        .value();
    let [a, b, c, d, e, f, g, h] = hash.to_le_bytes();
    let folded = u32::from_le_bytes([a, b, c, d]) ^ u32::from_le_bytes([e, f, g, h]);
    folded.max(1)
}

/// The word that says `kind`, `source` and `flags`.
fn head_word(kind: DeltaKind, source: SourceKind, flags: u16) -> u32 {
    (kind as u32) | ((source as u32) << BYTE) | (u32::from(flags) << HALF)
}

impl DrawDelta {
    /// The head of a step: `complete` when it publishes the whole world.
    pub fn header(complete: bool) -> Self {
        let flags = if complete { flags::COMPLETE } else { 0 };
        Self {
            kind_and_flags: head_word(DeltaKind::Header, SourceKind::Asset, flags),
            ..Self::default()
        }
    }

    /// The removal of `entity`.
    pub fn removed(entity: RawHandle) -> Self {
        Self {
            entity_index: entity.index(),
            entity_generation: entity.generation().get(),
            kind_and_flags: head_word(DeltaKind::Remove, SourceKind::Asset, 0),
            ..Self::default()
        }
    }

    /// The whole state of `entity`, which `mesh` describes, as a value of `kind` (`Add` or
    /// `Changed`); `identity`, that of its object.
    pub fn of_row(
        kind: DeltaKind,
        entity: RawHandle,
        mesh: &RenderedMesh,
        identity: Option<StableId>,
    ) -> Self {
        let key = MeshKey::of(&mesh.mesh);
        let [r, g, b] = mesh.tint.map(to_half);
        Self {
            entity_index: entity.index(),
            entity_generation: entity.generation().get(),
            kind_and_flags: head_word(kind, key.kind, flag_bits(mesh.flags, mesh.motion)),
            source: key.words,
            // No session holds a set of materials before the lighting: zero, « none ».
            materials: [0; t3dd_math::PAIR_PARTS],
            layers: mesh.layers,
            lod: lod_word(mesh.lod),
            distance: pair(
                to_half(mesh.draw_distance.min_m),
                to_half(mesh.draw_distance.max_m),
            ),
            tint: [pair(r, g), pair(b, 0)],
            object_id: object_number(identity),
            reserved: 0,
        }
    }

    /// What the value says; `None` for a word no writer writes.
    pub fn kind(&self) -> Option<DeltaKind> {
        let [kind, _, _, _] = self.kind_and_flags.to_le_bytes();
        [
            DeltaKind::Header,
            DeltaKind::Add,
            DeltaKind::Changed,
            DeltaKind::Remove,
        ]
        .into_iter()
        .find(|known| *known as u8 == kind)
    }

    /// Its flags.
    pub fn flags(&self) -> u16 {
        high_half(self.kind_and_flags)
    }

    /// Whether it is the head of a step that publishes the whole world.
    pub fn is_complete(&self) -> bool {
        self.kind() == Some(DeltaKind::Header) && self.flags() & flags::COMPLETE != 0
    }

    /// The source of its mesh.
    pub fn mesh_key(&self) -> Option<MeshKey> {
        let [_, kind, _, _] = self.kind_and_flags.to_le_bytes();
        Some(MeshKey {
            kind: SourceKind::of_word(kind.into())?,
            words: self.source,
        })
    }

    /// The record of the card of the instance this value describes, its mesh at `mesh`.
    pub fn record(&self, mesh: u32) -> InstanceRecord {
        let [first, second] = self.tint;
        let tint = [low_half(first), high_half(first), low_half(second)]
            .map(from_half)
            .into_iter()
            .rev()
            .fold(0_u32, |word, channel| {
                // A value that is not a number gives zero, the narrowing of a float in Rust.
                (word << TINT_BITS) | (channel.clamp(0.0, 1.0) * TINT_TOP).round() as u32
            });
        InstanceRecord {
            mesh,
            materials: self.materials[0],
            layers: self.layers,
            flags_and_lod: u32::from(self.flags()) | (u32::from(low_half(self.lod)) << HALF),
            distance: self.distance,
            tint,
            object_id: self.object_id,
            mover: NONE,
        }
    }
}

impl InstanceRecord {
    /// Its flags.
    pub fn flags(&self) -> u16 {
        low_half(self.flags_and_lod)
    }

    /// The record of a slot no instance holds, or whose record is not there yet: no mesh, so
    /// never drawn, never read half written.
    pub const EMPTY: Self = Self {
        mesh: NONE,
        materials: 0,
        layers: 0,
        flags_and_lod: 0,
        distance: 0,
        tint: 0,
        object_id: 0,
        mover: NONE,
    };
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroU32;

    use super::*;
    use crate::component::DistanceRange;

    fn entity(index: u32) -> RawHandle {
        RawHandle::new(index, NonZeroU32::MIN)
    }

    /// Every shape comes back from its words, bit for bit. Fault to see failing: the subdivisions
    /// shifted over the kind.
    #[test]
    fn a_shape_comes_back_from_its_words() {
        let shapes = [
            MeshShape::Box {
                half: [1.0, 2.0, 3.0],
            },
            MeshShape::sphere(0.25),
            MeshShape::Plane {
                half: [10.0, 20.0],
                cells: u16::MAX,
            },
            MeshShape::Cylinder {
                radius: 1.0,
                half_height: 2.0,
                segments: 3,
            },
            MeshShape::Cone {
                radius: 1.0,
                height: 2.0,
                segments: 5,
            },
            MeshShape::Capsule {
                radius: 0.5,
                half_height: 1.0,
                segments: 7,
            },
            MeshShape::Torus {
                major: 2.0,
                minor: 0.5,
                segments: 9,
            },
        ];
        for shape in shapes {
            let key = MeshKey::of(&MeshSource::Shape(shape));
            assert_eq!(key.shape(), Some(shape));
        }
    }

    /// A value carries the whole component: what the card reads of it is what was authored.
    /// Fault to see failing: the forced level written over the bias; the red channel written high.
    #[test]
    fn a_value_carries_the_whole_component() {
        let mesh = RenderedMesh {
            tint: [1.0, 0.5, 0.0],
            layers: 0b1010,
            flags: DrawFlags {
                casts_shadow: false,
                two_sided: true,
                ..DrawFlags::default()
            },
            motion: MotionHint::Moving,
            lod: LodChoice {
                bias_eighths: -8,
                forced: Some(2),
            },
            draw_distance: DistanceRange {
                min_m: 1.0,
                max_m: 512.0,
            },
            ..RenderedMesh::default()
        };
        let delta = DrawDelta::of_row(DeltaKind::Add, entity(7), &mesh, None);
        assert_eq!(delta.kind(), Some(DeltaKind::Add));
        assert_eq!(delta.mesh_key(), Some(MeshKey::of(&mesh.mesh)));
        let record = delta.record(4);
        assert_eq!(record.mesh, 4);
        assert_eq!(record.layers, 0b1010);
        let expected = flags::VISIBLE
            | flags::TWO_SIDED
            | flags::OCCLUDER
            | flags::OCCLUDEE
            | (2 << flags::MOTION_SHIFT);
        assert_eq!(low_half(record.flags_and_lod), expected);
        assert_eq!(record.flags_and_lod.to_le_bytes()[2], 0xF8);
        assert_eq!(record.flags_and_lod.to_le_bytes()[3], 2);
        assert_eq!(record.tint & 0x3FF, 1023);
        assert_eq!((record.tint >> 10) & 0x3FF, 512);
        assert_eq!(record.tint >> 20, 0);
        assert_eq!(from_half(low_half(record.distance)), 1.0);
        assert_eq!(from_half(high_half(record.distance)), 512.0);
    }

    /// Only the head of a step says « complete », whatever the flags of a row. Fault to see
    /// failing: the bit read without the kind.
    #[test]
    fn only_a_head_is_complete() {
        assert!(DrawDelta::header(true).is_complete());
        assert!(!DrawDelta::header(false).is_complete());
        let mut row = DrawDelta::of_row(DeltaKind::Add, entity(0), &RenderedMesh::default(), None);
        row.kind_and_flags |= u32::from(flags::COMPLETE) << HALF;
        assert!(!row.is_complete());
    }

    /// The number of an object is the same for the same identity, and zero for none.
    /// Fault to see failing: the hash of the session part alone.
    #[test]
    fn an_object_number_follows_its_identity() {
        let one = StableId::from_parts(1, 2);
        assert_eq!(object_number(Some(one)), object_number(Some(one)));
        assert_ne!(
            object_number(Some(one)),
            object_number(Some(StableId::from_parts(1, 3)))
        );
        assert_eq!(object_number(None), 0);
    }
}
