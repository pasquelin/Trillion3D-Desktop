//! Types reflected by hand: their descriptors and their `Reflect` written as any crate may
//! write them, without the derivation. They cover every shape and every kind.

use t3dd_base::{
    AssetId, ColorSpace, NameKey, NanoDuration, Nanos, PhotometricUnit, Rate, RawHandle, StableId,
    TickIndex, Timecode, TimecodeFormat,
};
use t3dd_collections::NameId;
use t3dd_math::{Vec3, WorldPosition};
use t3dd_reflect::{
    CellCoords, EXACT_JSON_INTEGER, FieldDesc, FieldFlags, FieldTexts, NumericRange, Reflect,
    ReflectError, Reflected, TimecodeFormatSource, TypeDesc, TypeTexts, Unit, ValueKind,
    ValueVisitor, VariantDesc, boxed_default, copy_value, text_pattern, value_as, visit_composite,
};

/// The `set_from` of a type of the tests written by hand that is `Clone`: `other`, of the same
/// type, cloned into `target`; a refusal otherwise.
pub fn set_by_clone<T: Reflect + Clone>(
    target: &mut T,
    other: &dyn Reflect,
) -> Result<(), ReflectError> {
    target.clone_from(value_as::<T>(other).ok_or(ReflectError::TypeMismatch)?);
    Ok(())
}

/// Implements `Reflected` and `Reflect` for a structure or a tuple: each rank reaches its
/// field by a `match`, as the derivation would write it.
macro_rules! reflect_composite {
    ($ty:ty, $kind:expr, $desc:expr, [$($rank:literal => $field:tt),* $(,)?]) => {
        impl Reflected for $ty {
            const VALUE_KIND: ValueKind = $kind;
            const TYPE_DESC: &'static TypeDesc = &$desc;
        }

        impl Reflect for $ty {
            fn type_desc(&self) -> &'static TypeDesc {
                Self::TYPE_DESC
            }

            fn field(&self, index: usize) -> Option<&dyn Reflect> {
                match index {
                    $($rank => Some(&self.$field),)*
                    _ => None,
                }
            }

            fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
                match index {
                    $($rank => Some(&mut self.$field),)*
                    _ => None,
                }
            }

            fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
                copy_value(self, other)
            }

            fn visit(&self, visitor: &mut dyn ValueVisitor) {
                visit_composite(self, visitor);
            }
        }
    };
}

/// A wrapper: read and written as its one field.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Meters(pub f32);

const METERS_FIELDS: &[FieldDesc] = &[FieldDesc::of::<f32>("0")
    .with_range(NumericRange::Float {
        min: 0.0,
        max: 1000.0,
    })
    .with_unit(Unit::Meter)];

reflect_composite!(
    Meters,
    ValueKind::Composite,
    TypeDesc::tuple(
        core::any::TypeId::of::<Self>(),
        "test.meters",
        1,
        METERS_FIELDS,
        Some(boxed_default::<Meters>),
    ),
    [0 => 0]
);

/// A wrapper of a wrapper: the inner one meets the edge of a path a step after the outer.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Tall(pub Meters);

const TALL_FIELDS: &[FieldDesc] = &[FieldDesc::of::<Meters>("0")];

reflect_composite!(
    Tall,
    ValueKind::Composite,
    TypeDesc::tuple(
        core::any::TypeId::of::<Self>(),
        "test.tall",
        1,
        TALL_FIELDS,
        Some(boxed_default::<Tall>),
    ),
    [0 => 0]
);

/// An item of a list.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Item {
    pub count: u16,
}

const ITEM_FIELDS: &[FieldDesc] = &[FieldDesc::of::<u16>("count")];

reflect_composite!(
    Item,
    ValueKind::Composite,
    TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
        "test.item",
        1,
        ITEM_FIELDS,
        Some(boxed_default::<Item>),
    ),
    [0 => count]
);

/// An enumeration of every shape of variant.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Shape {
    #[default]
    Empty,
    Sphere {
        radius: f32,
    },
    Circle(f32),
    Segment(f32, f32),
}

const SPHERE_FIELDS: &[FieldDesc] = &[FieldDesc::of::<f32>("radius")
    .with_range(NumericRange::Float {
        min: 0.0,
        max: 100.0,
    })
    .with_unit(Unit::Meter)];
const CIRCLE_FIELDS: &[FieldDesc] = &[FieldDesc::of::<f32>("0")];
const SEGMENT_FIELDS: &[FieldDesc] = &[FieldDesc::of::<f32>("0"), FieldDesc::of::<f32>("1")];
const SHAPE_VARIANTS: &[VariantDesc] = &[
    VariantDesc::unit("empty").with_aliases(&["nothing"]),
    VariantDesc::with_named("sphere", SPHERE_FIELDS).with_aliases(&["ball"]),
    VariantDesc::with_ranked("circle", CIRCLE_FIELDS),
    VariantDesc::with_ranked("segment", SEGMENT_FIELDS),
];

impl Reflected for Shape {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::enumeration(
        core::any::TypeId::of::<Self>(),
        "test.shape",
        1,
        SHAPE_VARIANTS,
        Some(boxed_default::<Shape>),
    );

    // From `Default`, unboxed, as the derivation writes it.
    fn starting() -> Option<Self> {
        Some(Self::default())
    }
}

impl Reflect for Shape {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        match (self, index) {
            (Self::Sphere { radius }, 0) | (Self::Circle(radius), 0) => Some(radius),
            (Self::Segment(start, _), 0) => Some(start),
            (Self::Segment(_, end), 1) => Some(end),
            _ => None,
        }
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        match (self, index) {
            (Self::Sphere { radius }, 0) | (Self::Circle(radius), 0) => Some(radius),
            (Self::Segment(start, _), 0) => Some(start),
            (Self::Segment(_, end), 1) => Some(end),
            _ => None,
        }
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        set_by_clone(self, other)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }

    fn variant_rank(&self) -> Option<usize> {
        Some(match self {
            Self::Empty => 0,
            Self::Sphere { .. } => 1,
            Self::Circle(_) => 2,
            Self::Segment(..) => 3,
        })
    }

    fn select_variant(&mut self, rank: usize) -> Result<(), ReflectError> {
        if self.variant_rank() == Some(rank) {
            return Ok(());
        }
        *self = match rank {
            0 => Self::Empty,
            1 => Self::Sphere { radius: 0.0 },
            2 => Self::Circle(0.0),
            3 => Self::Segment(0.0, 0.0),
            _ => return Err(ReflectError::NoSuchField),
        };
        Ok(())
    }
}

/// A structure of every shape of field.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Spawn {
    pub count: u32,
    pub label: String,
    pub speed: f32,
    pub enabled: bool,
    pub tags: Vec<String>,
    pub lift: Option<f64>,
    pub shape: Shape,
    pub scale: Vec3,
    pub origin: WorldPosition,
    pub height: Meters,
    pub corners: [u8; 2],
    pub items: Vec<Item>,
    pub locked: u32,
}

pub const SPAWN_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<u32>("count")
        .with_aliases(&["amount"])
        .with_range(NumericRange::Unsigned { min: 1, max: 100 })
        .with_texts(&FieldTexts::documented("How many to spawn.")),
    FieldDesc::of::<String>("label")
        .with_length(1, 8)
        .with_pattern(text_pattern!("^[a-z]+$")),
    FieldDesc::of::<f32>("speed")
        .with_range(NumericRange::Float {
            min: 0.0,
            max: 10.0,
        })
        .with_unit(Unit::MeterPerSecond),
    FieldDesc::of::<bool>("enabled"),
    FieldDesc::of::<Vec<String>>("tags")
        .with_length(0, 3)
        .with_pattern(text_pattern!("^[a-z]+$")),
    FieldDesc::of::<Option<f64>>("lift").with_range(NumericRange::Float {
        min: -10.0,
        max: 10.0,
    }),
    FieldDesc::of::<Shape>("shape"),
    FieldDesc::of::<Vec3>("scale"),
    FieldDesc::of::<WorldPosition>("origin"),
    FieldDesc::of::<Meters>("height"),
    FieldDesc::of::<[u8; 2]>("corners"),
    FieldDesc::of::<Vec<Item>>("items"),
    FieldDesc::of::<u32>("locked").with_flags(FieldFlags::SAVED.with(FieldFlags::READ_ONLY)),
];

reflect_composite!(
    Spawn,
    ValueKind::Composite,
    TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
        "test.spawn",
        2,
        SPAWN_FIELDS,
        Some(boxed_default::<Spawn>),
    )
    .with_aliases(&["test.old_spawn"])
    .with_texts(&TypeTexts::documented("A spawner.")),
    [
        0 => count, 1 => label, 2 => speed, 3 => enabled, 4 => tags, 5 => lift, 6 => shape,
        7 => scale, 8 => origin, 9 => height, 10 => corners, 11 => items, 12 => locked,
    ]
);

/// A link type: a composite of kind `relation`, its payload.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Link {
    pub strength: f32,
}

const LINK_FIELDS: &[FieldDesc] = &[FieldDesc::of::<f32>("strength")];

reflect_composite!(
    Link,
    ValueKind::Relation,
    TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
        "test.link",
        1,
        LINK_FIELDS,
        Some(boxed_default::<Link>),
    )
    .with_value_kind(ValueKind::Relation),
    [0 => strength]
);

/// The format of a film: 24 images per second, no dropped numbers.
pub const FILM: TimecodeFormat = TimecodeFormat {
    rate: Rate::whole(24),
    drop_frame: false,
};

/// Every kind the second and third passes add, and the identities.
#[derive(Clone, Debug, PartialEq)]
pub struct Kinds {
    pub target: RawHandle,
    pub mesh: AssetId,
    pub rate: Rate,
    pub at: Timecode,
    pub source_format: TimecodeFormat,
    pub mark: Timecode,
    pub cell: CellCoords,
    pub title: String,
    pub name: Option<NameId>,
    pub link: Link,
    pub big: u64,
    pub exact: i64,
    pub stable: StableId,
    pub elapsed: Nanos,
    pub color: [f32; 4],
}

/// Midnight, in every format.
pub const MIDNIGHT: Timecode = Timecode {
    hours: 0,
    minutes: 0,
    seconds: 0,
    frames: 0,
};

impl Default for Kinds {
    fn default() -> Self {
        Self {
            target: t3dd_base::test_support::handle_at(0),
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

const KINDS_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<RawHandle>("target"),
    FieldDesc::of::<AssetId>("mesh"),
    FieldDesc::of::<Rate>("rate"),
    FieldDesc::of::<Timecode>("at").with_value_kind(ValueKind::Timecode {
        format: TimecodeFormatSource::Fixed(FILM),
    }),
    FieldDesc::of::<TimecodeFormat>("source_format"),
    FieldDesc::of::<Timecode>("mark").with_value_kind(ValueKind::Timecode {
        format: TimecodeFormatSource::Field("source_format"),
    }),
    FieldDesc::of::<CellCoords>("cell"),
    FieldDesc::of::<String>("title").with_value_kind(ValueKind::TextKey),
    FieldDesc::of::<Option<NameId>>("name"),
    FieldDesc::of::<Link>("link"),
    FieldDesc::of::<u64>("big"),
    FieldDesc::of::<i64>("exact").with_range(NumericRange::Signed {
        min: -EXACT_JSON_INTEGER,
        max: EXACT_JSON_INTEGER,
    }),
    FieldDesc::of::<StableId>("stable"),
    FieldDesc::of::<Nanos>("elapsed"),
    FieldDesc::of::<[f32; 4]>("color").with_color_space(ColorSpace::LinearSrgb),
];

reflect_composite!(
    Kinds,
    ValueKind::Composite,
    TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
        "test.kinds",
        1,
        KINDS_FIELDS,
        Some(boxed_default::<Kinds>),
    ),
    [
        0 => target, 1 => mesh, 2 => rate, 3 => at, 4 => source_format, 5 => mark, 6 => cell,
        7 => title, 8 => name, 9 => link, 10 => big, 11 => exact, 12 => stable, 13 => elapsed,
        14 => color,
    ]
);

/// A recursive type: a node and its children.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Node {
    pub value: u32,
    pub children: Vec<Node>,
}

const NODE_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<u32>("value"),
    FieldDesc::of::<Vec<Node>>("children"),
];

reflect_composite!(
    Node,
    ValueKind::Composite,
    TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
        "test.node",
        1,
        NODE_FIELDS,
        Some(boxed_default::<Node>),
    ),
    [0 => value, 1 => children]
);

/// A recursive type whose fields bear bounds: a value at every depth, up to past the reach of
/// a path, for the comparison of a value read and a value given typed. The wrapper comes after
/// the enumeration and the optional value, so that they meet the edge first.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Branch {
    pub level: u8,
    pub shape: Shape,
    pub cues: Option<Vec<Timecode>>,
    pub height: Tall,
    pub children: Vec<Branch>,
}

const BRANCH_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<u8>("level").with_range(NumericRange::Unsigned { min: 0, max: 10 }),
    FieldDesc::of::<Shape>("shape"),
    FieldDesc::of::<Option<Vec<Timecode>>>("cues"),
    FieldDesc::of::<Tall>("height"),
    FieldDesc::of::<Vec<Branch>>("children"),
];

reflect_composite!(
    Branch,
    ValueKind::Composite,
    TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
        "test.branch",
        1,
        BRANCH_FIELDS,
        Some(boxed_default::<Branch>),
    ),
    [0 => level, 1 => shape, 2 => cues, 3 => height, 4 => children]
);

/// A list of references to entities, which have no starting value.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Handles {
    pub targets: Vec<RawHandle>,
}

const HANDLES_FIELDS: &[FieldDesc] = &[FieldDesc::of::<Vec<RawHandle>>("targets")];

reflect_composite!(
    Handles,
    ValueKind::Composite,
    TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
        "test.handles",
        1,
        HANDLES_FIELDS,
        Some(boxed_default::<Handles>),
    ),
    [0 => targets]
);

/// Six lists in one another: one byte for the field, five for each index, 31 in all.
pub type SixLists = Vec<Vec<Vec<Vec<Vec<Vec<u8>>>>>>;

/// A type whose longest path fills a field path exactly.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct FitsExactly {
    pub lists: SixLists,
}

const FITS_FIELDS: &[FieldDesc] = &[FieldDesc::of::<SixLists>("lists")];

reflect_composite!(
    FitsExactly,
    ValueKind::Composite,
    TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
        "test.fits_exactly",
        1,
        FITS_FIELDS,
        Some(boxed_default::<FitsExactly>),
    ),
    [0 => lists]
);

/// A type whose longest path does not fit: one list more.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct TooDeep {
    pub lists: Vec<SixLists>,
}

const TOO_DEEP_FIELDS: &[FieldDesc] = &[FieldDesc::of::<Vec<SixLists>>("lists")];

reflect_composite!(
    TooDeep,
    ValueKind::Composite,
    TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
        "test.too_deep",
        1,
        TOO_DEEP_FIELDS,
        Some(boxed_default::<TooDeep>),
    ),
    [0 => lists]
);

/// Where something aims: nowhere, or at an entity, which has no starting value.
#[derive(Clone, Debug, PartialEq, Default)]
pub enum Aim {
    #[default]
    Nowhere,
    At(RawHandle),
}

const AIM_AT_FIELDS: &[FieldDesc] = &[FieldDesc::of::<RawHandle>("0")];
const AIM_VARIANTS: &[VariantDesc] = &[
    VariantDesc::unit("nowhere"),
    VariantDesc::with_ranked("at", AIM_AT_FIELDS),
];

impl Reflected for Aim {
    const VALUE_KIND: ValueKind = ValueKind::Composite;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::enumeration(
        core::any::TypeId::of::<Self>(),
        "test.aim",
        1,
        AIM_VARIANTS,
        Some(boxed_default::<Aim>),
    );
}

impl Reflect for Aim {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        match (self, index) {
            (Self::At(handle), 0) => Some(handle),
            _ => None,
        }
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        match (self, index) {
            (Self::At(handle), 0) => Some(handle),
            _ => None,
        }
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        set_by_clone(self, other)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visit_composite(self, visitor);
    }

    fn variant_rank(&self) -> Option<usize> {
        Some(match self {
            Self::Nowhere => 0,
            Self::At(_) => 1,
        })
    }

    /// `at` has no starting value: only when it already is the variant.
    fn select_variant(&mut self, rank: usize) -> Result<(), ReflectError> {
        match (rank, &*self) {
            (0, _) => *self = Self::Nowhere,
            (1, Self::At(_)) => {}
            (1, _) => return Err(ReflectError::NoDefault),
            _ => return Err(ReflectError::NoSuchField),
        }
        Ok(())
    }

    fn select_variant_with(
        &mut self,
        rank: usize,
        value: &dyn Reflect,
    ) -> Result<(), ReflectError> {
        if rank != 1 {
            return Err(ReflectError::TypeMismatch);
        }
        *self = Self::At(RawHandle::from_reflected(value).ok_or(ReflectError::TypeMismatch)?);
        Ok(())
    }
}

/// A composite without a starting value: a list of them cannot make an item.
#[derive(Clone, Debug, PartialEq)]
pub struct Pinned {
    pub target: RawHandle,
}

const PINNED_FIELDS: &[FieldDesc] = &[FieldDesc::of::<RawHandle>("target")];

reflect_composite!(
    Pinned,
    ValueKind::Composite,
    TypeDesc::structure(core::any::TypeId::of::<Self>(), "test.pinned", 1, PINNED_FIELDS, None),
    [0 => target]
);

/// A wrapper of an optional value.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Limit(pub Option<u32>);

const LIMIT_FIELDS: &[FieldDesc] = &[FieldDesc::of::<Option<u32>>("0")];

reflect_composite!(
    Limit,
    ValueKind::Composite,
    TypeDesc::tuple(
        core::any::TypeId::of::<Self>(),
        "test.limit",
        1,
        LIMIT_FIELDS,
        Some(boxed_default::<Limit>),
    ),
    [0 => 0]
);

/// A wrapper of a 64-bit integer, without a range of its own.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Ticks(pub u64);

const TICKS_FIELDS: &[FieldDesc] = &[FieldDesc::of::<u64>("0")];

reflect_composite!(
    Ticks,
    ValueKind::Composite,
    TypeDesc::tuple(
        core::any::TypeId::of::<Self>(),
        "test.ticks",
        1,
        TICKS_FIELDS,
        Some(boxed_default::<Ticks>),
    ),
    [0 => 0]
);

/// A time code and its format, side by side in a tuple.
#[derive(Clone, Debug, PartialEq)]
pub struct Cue(pub Timecode, pub TimecodeFormat);

impl Default for Cue {
    fn default() -> Self {
        Self(MIDNIGHT, FILM)
    }
}

const CUE_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<Timecode>("0").with_value_kind(ValueKind::Timecode {
        format: TimecodeFormatSource::Field("1"),
    }),
    FieldDesc::of::<TimecodeFormat>("1"),
];

reflect_composite!(
    Cue,
    ValueKind::Composite,
    TypeDesc::tuple(
        core::any::TypeId::of::<Self>(),
        "test.cue",
        1,
        CUE_FIELDS,
        Some(boxed_default::<Cue>),
    ),
    [0 => 0, 1 => 1]
);

/// Two time codes, a list of a fixed count written by hand: `[Timecode; 2]` cannot be
/// reflected, since a time code has no `Default` (an array needs one of its item).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TimecodePair(pub [Timecode; 2]);

impl Default for TimecodePair {
    fn default() -> Self {
        Self([MIDNIGHT; 2])
    }
}

const TIMECODE_ITEM: &[FieldDesc] = &[FieldDesc::of::<Timecode>("item")];

impl Reflected for TimecodePair {
    const VALUE_KIND: ValueKind = ValueKind::List { fixed: Some(2) };
    const ITEM_KIND: ValueKind = Timecode::VALUE_KIND;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::container(
        core::any::TypeId::of::<Self>(),
        "test.timecode_pair",
        Self::VALUE_KIND,
        TIMECODE_ITEM,
        Some(boxed_default::<TimecodePair>),
    );
}

impl Reflect for TimecodePair {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        self.0.get(index).map(|item| item as &dyn Reflect)
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        self.0.get_mut(index).map(|item| item as &mut dyn Reflect)
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        *self = *value_as::<Self>(other).ok_or(ReflectError::TypeMismatch)?;
        Ok(())
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visitor.begin_list(2);
        for item in &self.0 {
            item.visit(visitor);
        }
        visitor.end_list();
    }

    fn item_count(&self) -> usize {
        2
    }

    fn resize_items(&mut self, count: usize) -> Result<(), ReflectError> {
        match count {
            2 => Ok(()),
            0 | 1 => Err(ReflectError::TooShort),
            _ => Err(ReflectError::TooLong),
        }
    }
}

/// A list that gives its items to a walk alone, never by rank (as `SettingList` of the
/// settings does): its items are checked by the one walk of the list.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct WalkedList(pub Vec<u16>);

const WALKED_ITEM: &[FieldDesc] = &[FieldDesc::of::<u16>("item")];

impl Reflected for WalkedList {
    const VALUE_KIND: ValueKind = ValueKind::List { fixed: None };
    const ITEM_KIND: ValueKind = u16::VALUE_KIND;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::container(
        core::any::TypeId::of::<Self>(),
        "test.walked_list",
        Self::VALUE_KIND,
        WALKED_ITEM,
        Some(boxed_default::<WalkedList>),
    );
}

impl Reflect for WalkedList {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, _index: usize) -> Option<&dyn Reflect> {
        None
    }

    fn field_mut(&mut self, _index: usize) -> Option<&mut dyn Reflect> {
        None
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        set_by_clone(self, other)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        self.0.visit(visitor);
    }

    fn item_count(&self) -> usize {
        self.0.len()
    }

    fn resize_items(&mut self, count: usize) -> Result<(), ReflectError> {
        self.0.resize(count, 0);
        Ok(())
    }
}

/// A list given to a walk alone, its items bounded by its field.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Walked {
    pub list: WalkedList,
}

pub const WALKED_FIELDS: &[FieldDesc] =
    &[FieldDesc::of::<WalkedList>("list").with_range(NumericRange::Unsigned { min: 0, max: 10 })];

reflect_composite!(
    Walked,
    ValueKind::Composite,
    TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
        "test.walked",
        1,
        WALKED_FIELDS,
        Some(boxed_default::<Walked>),
    ),
    [0 => list]
);

/// A composite with a name, which a reading interns only at its end.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct Labelled {
    pub count: u32,
    pub name: Option<NameId>,
}

const LABELLED_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<u32>("count"),
    FieldDesc::of::<Option<NameId>>("name"),
];

reflect_composite!(
    Labelled,
    ValueKind::Composite,
    TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
        "test.labelled",
        1,
        LABELLED_FIELDS,
        Some(boxed_default::<Labelled>),
    ),
    [0 => count, 1 => name]
);

/// Fields whose refusals must leave them as they were, and bounds through wrappers,
/// optional values and lists.
#[derive(Clone, Debug, PartialEq)]
pub struct Track {
    pub points: Vec<Vec3>,
    pub label: Option<String>,
    pub format: TimecodeFormat,
    pub cue: Option<Timecode>,
    pub height: Meters,
    pub targets: Vec<RawHandle>,
    pub focus: Option<RawHandle>,
    pub gain: f32,
    pub origin: WorldPosition,
    pub ticks: Ticks,
    pub aim: Aim,
    pub item: Option<Item>,
    pub items: Vec<Item>,
    pub span: Cue,
    pub word: String,
    pub places: Vec<WorldPosition>,
    pub spot: Option<WorldPosition>,
    pub marks: Vec<Timecode>,
    pub pins: Vec<Pinned>,
    pub badge: Option<Labelled>,
    pub stamps: TimecodePair,
}

impl Default for Track {
    fn default() -> Self {
        Self {
            points: Vec::new(),
            label: None,
            format: FILM,
            cue: None,
            height: Meters::default(),
            targets: Vec::new(),
            focus: None,
            gain: 0.0,
            origin: WorldPosition::default(),
            ticks: Ticks::default(),
            aim: Aim::Nowhere,
            item: None,
            items: Vec::new(),
            span: Cue::default(),
            word: String::new(),
            places: Vec::new(),
            spot: None,
            marks: Vec::new(),
            pins: Vec::new(),
            badge: None,
            stamps: TimecodePair::default(),
        }
    }
}

pub const TRACK_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<Vec<Vec3>>("points").with_length(4, 64),
    FieldDesc::of::<Option<String>>("label").with_value_kind(ValueKind::TextKey),
    FieldDesc::of::<TimecodeFormat>("format"),
    FieldDesc::of::<Option<Timecode>>("cue").with_value_kind(ValueKind::Timecode {
        format: TimecodeFormatSource::Field("format"),
    }),
    FieldDesc::of::<Meters>("height").with_range(NumericRange::Float {
        min: 0.0,
        max: 10.0,
    }),
    FieldDesc::of::<Vec<RawHandle>>("targets"),
    FieldDesc::of::<Option<RawHandle>>("focus").with_flags(FieldFlags::REPLICATED),
    FieldDesc::of::<f32>("gain").with_range(NumericRange::Float { min: 0.0, max: 0.1 }),
    FieldDesc::of::<WorldPosition>("origin").with_range(NumericRange::Float {
        min: -100.0,
        max: 100.0,
    }),
    FieldDesc::of::<Ticks>("ticks").with_range(NumericRange::Unsigned {
        min: 0,
        max: 1 << 53,
    }),
    FieldDesc::of::<Aim>("aim"),
    FieldDesc::of::<Option<Item>>("item"),
    FieldDesc::of::<Vec<Item>>("items"),
    FieldDesc::of::<Cue>("span"),
    // A pattern written by hand, compiled with the crate as a derived one is.
    FieldDesc::of::<String>("word").with_pattern(text_pattern!("^[a-z]+$")),
    FieldDesc::of::<Vec<WorldPosition>>("places"),
    FieldDesc::of::<Option<WorldPosition>>("spot"),
    FieldDesc::of::<Vec<Timecode>>("marks").with_value_kind(ValueKind::Timecode {
        format: TimecodeFormatSource::Field("format"),
    }),
    FieldDesc::of::<Vec<Pinned>>("pins"),
    FieldDesc::of::<Option<Labelled>>("badge"),
    FieldDesc::of::<TimecodePair>("stamps").with_value_kind(ValueKind::Timecode {
        format: TimecodeFormatSource::Field("format"),
    }),
];

reflect_composite!(
    Track,
    ValueKind::Composite,
    TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
        "test.track",
        1,
        TRACK_FIELDS,
        Some(boxed_default::<Track>),
    ),
    [
        0 => points, 1 => label, 2 => format, 3 => cue, 4 => height, 5 => targets, 6 => focus,
        7 => gain, 8 => origin, 9 => ticks, 10 => aim, 11 => item, 12 => items, 13 => span,
        14 => word, 15 => places, 16 => spot, 17 => marks, 18 => pins, 19 => badge,
        20 => stamps,
    ]
);

/// The types of the foundation the crate adds.
#[derive(Clone, Debug, PartialEq)]
pub struct Foundation {
    pub space: ColorSpace,
    pub spaces: Option<ColorSpace>,
    pub light: PhotometricUnit,
    pub tick: TickIndex,
    pub wait: NanoDuration,
    pub key: NameKey,
}

const FOUNDATION_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<ColorSpace>("space"),
    FieldDesc::of::<Option<ColorSpace>>("spaces"),
    FieldDesc::of::<PhotometricUnit>("light"),
    FieldDesc::of::<TickIndex>("tick"),
    FieldDesc::of::<NanoDuration>("wait"),
    FieldDesc::of::<NameKey>("key"),
];

reflect_composite!(
    Foundation,
    ValueKind::Composite,
    TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
        "test.foundation",
        1,
        FOUNDATION_FIELDS,
        None,
    ),
    [0 => space, 1 => spaces, 2 => light, 3 => tick, 4 => wait, 5 => key]
);

/// Every type of these tests, and every provided type: what a module would declare.
pub fn declared() -> Vec<&'static TypeDesc> {
    vec![
        Spawn::TYPE_DESC,
        Shape::TYPE_DESC,
        Meters::TYPE_DESC,
        Item::TYPE_DESC,
        Kinds::TYPE_DESC,
        Link::TYPE_DESC,
        Node::TYPE_DESC,
        Branch::TYPE_DESC,
        Tall::TYPE_DESC,
        WalkedList::TYPE_DESC,
        Walked::TYPE_DESC,
        Handles::TYPE_DESC,
        FitsExactly::TYPE_DESC,
        Aim::TYPE_DESC,
        Pinned::TYPE_DESC,
        Limit::TYPE_DESC,
        Ticks::TYPE_DESC,
        Cue::TYPE_DESC,
        Track::TYPE_DESC,
        Labelled::TYPE_DESC,
        TimecodePair::TYPE_DESC,
        Clip::TYPE_DESC,
        Foundation::TYPE_DESC,
        <bool>::TYPE_DESC,
        <i8>::TYPE_DESC,
        <i16>::TYPE_DESC,
        <i32>::TYPE_DESC,
        <i64>::TYPE_DESC,
        <u8>::TYPE_DESC,
        <u16>::TYPE_DESC,
        <u32>::TYPE_DESC,
        <u64>::TYPE_DESC,
        <f32>::TYPE_DESC,
        <f64>::TYPE_DESC,
        String::TYPE_DESC,
        <Option<u32>>::TYPE_DESC,
        <Vec<u32>>::TYPE_DESC,
        <[u32; 3]>::TYPE_DESC,
        NameId::TYPE_DESC,
        StableId::TYPE_DESC,
        Nanos::TYPE_DESC,
        NanoDuration::TYPE_DESC,
        TickIndex::TYPE_DESC,
        NameKey::TYPE_DESC,
        ColorSpace::TYPE_DESC,
        PhotometricUnit::TYPE_DESC,
        RawHandle::TYPE_DESC,
        AssetId::TYPE_DESC,
        Rate::TYPE_DESC,
        Timecode::TYPE_DESC,
        TimecodeFormat::TYPE_DESC,
        CellCoords::TYPE_DESC,
        Vec3::TYPE_DESC,
        <t3dd_math::Vec4>::TYPE_DESC,
        <t3dd_math::Quat>::TYPE_DESC,
        <t3dd_math::Mat3>::TYPE_DESC,
        <t3dd_math::Mat4>::TYPE_DESC,
        WorldPosition::TYPE_DESC,
    ]
}

/// A list of time codes whose format is a neighbor field, and whose length has a minimum:
/// its items wait for their format, its minimum for its items.
#[derive(Clone, Debug, PartialEq)]
pub struct Clip {
    pub format: TimecodeFormat,
    pub marks: Vec<Timecode>,
    pub cues: Option<Vec<Timecode>>,
    pub pair: Option<TimecodePair>,
}

impl Default for Clip {
    fn default() -> Self {
        Self {
            format: FILM,
            marks: Vec::new(),
            cues: None,
            pair: None,
        }
    }
}

const CLIP_FIELDS: &[FieldDesc] = &[
    FieldDesc::of::<TimecodeFormat>("format"),
    FieldDesc::of::<Vec<Timecode>>("marks")
        .with_value_kind(ValueKind::Timecode {
            format: TimecodeFormatSource::Field("format"),
        })
        .with_length(2, 8),
    FieldDesc::of::<Option<Vec<Timecode>>>("cues")
        .with_value_kind(ValueKind::Timecode {
            format: TimecodeFormatSource::Field("format"),
        })
        .with_length(2, 8),
    FieldDesc::of::<Option<TimecodePair>>("pair").with_value_kind(ValueKind::Timecode {
        format: TimecodeFormatSource::Field("format"),
    }),
];

reflect_composite!(
    Clip,
    ValueKind::Composite,
    TypeDesc::structure(
        core::any::TypeId::of::<Self>(),
        "test.clip",
        1,
        CLIP_FIELDS,
        Some(boxed_default::<Clip>),
    ),
    [0 => format, 1 => marks, 2 => cues, 3 => pair]
);
