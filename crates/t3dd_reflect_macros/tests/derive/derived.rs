//! The twins of the types written by hand in the tests of `t3dd_reflect`
//! (`crates/t3dd_reflect/tests/reflection/types.rs`), derived: same names, same fields, same
//! attributes, said by `#[reflect(…)]` instead of the constructors. `Track` has no twin: its
//! field `word` holds a pattern outside the subset, which the derivation refuses; and
//! `TimecodePair`, a list written by hand, has no derived form.

use core::num::NonZeroU32;

use t3dd_base::{
    AssetId, ColorSpace, NameKey, NanoDuration, Nanos, PhotometricUnit, Rate, RawHandle, StableId,
    TickIndex, Timecode, TimecodeFormat,
};
use t3dd_collections::NameId;
use t3dd_math::{Vec3, WorldPosition};
use t3dd_reflect::CellCoords;
use t3dd_reflect_macros::Reflect;

use crate::handwritten::{FILM, MIDNIGHT, SixLists};

// A wrapper: read and written as its one field.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "test.meters")]
pub struct Meters(#[reflect(range(0.0..=1000.0), unit = "m")] pub f32);

// An item of a list.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "test.item", version = 1)]
pub struct Item {
    pub count: u16,
}

// An enumeration of every shape of variant.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "test.shape")]
pub enum Shape {
    #[default]
    #[reflect(alias("nothing"))]
    Empty,
    #[reflect(alias("ball"))]
    Sphere {
        #[reflect(range(0.0..=100.0), unit = "m")]
        radius: f32,
    },
    Circle(f32),
    Segment(f32, f32),
}

/// A spawner.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "test.spawn", version = 2, alias("test.old_spawn"))]
pub struct Spawn {
    /// How many to spawn.
    #[reflect(alias("amount"), range(1..=100))]
    pub count: u32,
    #[reflect(length(1..=8), pattern = "^[a-z]+$")]
    pub label: String,
    #[reflect(range(0.0..=10.0), unit = "m/s")]
    pub speed: f32,
    pub enabled: bool,
    #[reflect(length(0..=3), pattern = "^[a-z]+$")]
    pub tags: Vec<String>,
    #[reflect(range(-10.0..=10.0))]
    pub lift: Option<f64>,
    pub shape: Shape,
    pub scale: Vec3,
    pub origin: WorldPosition,
    pub height: Meters,
    pub corners: [u8; 2],
    pub items: Vec<Item>,
    #[reflect(read_only)]
    pub locked: u32,
}

// A link type: a composite of kind `relation`, its payload.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "test.link", relation)]
pub struct Link {
    pub strength: f32,
}

// Every kind the second and third passes add, and the identities.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(name = "test.kinds")]
pub struct Kinds {
    pub target: RawHandle,
    pub mesh: AssetId,
    pub rate: Rate,
    #[reflect(timecode(format = "24", drop_frame = false))]
    pub at: Timecode,
    pub source_format: TimecodeFormat,
    #[reflect(timecode(format_field = "source_format"))]
    pub mark: Timecode,
    pub cell: CellCoords,
    #[reflect(text_key)]
    pub title: String,
    pub name: Option<NameId>,
    pub link: Link,
    pub big: u64,
    #[reflect(range(-9_007_199_254_740_992..=9_007_199_254_740_992))]
    pub exact: i64,
    pub stable: StableId,
    pub elapsed: Nanos,
    #[reflect(color_space = "linear_srgb")]
    pub color: [f32; 4],
}

impl Default for Kinds {
    fn default() -> Self {
        Self {
            target: RawHandle::new(0, NonZeroU32::MIN),
            mesh: AssetId::from_bits(0),
            rate: Rate::whole(1),
            at: MIDNIGHT,
            source_format: FILM,
            mark: MIDNIGHT,
            cell: CellCoords::default(),
            title: String::from("menu.start"),
            name: None,
            link: Link::default(),
            big: 0,
            exact: 0,
            stable: StableId::from_bits(0),
            elapsed: Nanos(0),
            color: [0.0; 4],
        }
    }
}

// A recursive type: a node and its children.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "test.node")]
pub struct Node {
    pub value: u32,
    pub children: Vec<Node>,
}

// A list of references to entities, which have no starting value.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "test.handles")]
pub struct Handles {
    pub targets: Vec<RawHandle>,
}

// A type whose longest path fills a field path exactly.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "test.fits_exactly")]
pub struct FitsExactly {
    pub lists: SixLists,
}

// A type whose longest path does not fit: one list more.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "test.too_deep")]
pub struct TooDeep {
    pub lists: Vec<SixLists>,
}

// Where something aims: nowhere, or at an entity, which has no starting value.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "test.aim")]
pub enum Aim {
    #[default]
    Nowhere,
    At(RawHandle),
}

// A composite without a starting value.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(name = "test.pinned")]
pub struct Pinned {
    pub target: RawHandle,
}

// A wrapper of an optional value.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "test.limit")]
pub struct Limit(pub Option<u32>);

// A wrapper of a 64-bit integer, without a range of its own.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "test.ticks")]
pub struct Ticks(pub u64);

// A time code and its format, side by side in a tuple.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(name = "test.cue")]
pub struct Cue(
    #[reflect(timecode(format_field = "1"))] pub Timecode,
    pub TimecodeFormat,
);

impl Default for Cue {
    fn default() -> Self {
        Self(MIDNIGHT, FILM)
    }
}

// A composite with a name.
#[derive(Clone, Debug, PartialEq, Default, Reflect)]
#[reflect(name = "test.labelled")]
pub struct Labelled {
    pub count: u32,
    pub name: Option<NameId>,
}

// The types of the foundation the reflection adds.
#[derive(Clone, Debug, PartialEq, Reflect)]
#[reflect(name = "test.foundation")]
pub struct Foundation {
    pub space: ColorSpace,
    pub spaces: Option<ColorSpace>,
    pub light: PhotometricUnit,
    pub tick: TickIndex,
    pub wait: NanoDuration,
    pub key: NameKey,
}
