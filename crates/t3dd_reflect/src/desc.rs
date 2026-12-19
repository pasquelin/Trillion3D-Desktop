//! The descriptors: one static description per type, a contract of data. Every consumer
//! (the value reader and writer, the schemas of the commands, the settings, the scene, the
//! network, the inspector) reads these and the trait `Reflect`, never an attribute nor a
//! detail of the derivation. A descriptor written by hand keeps the same contract as a
//! derived one (the name, the version, the shape); the two describe two types.

use core::any::TypeId;

use t3dd_base::{ColorSpace, TimecodeFormat};

use crate::pattern::TextPattern;
use crate::reflect::{Reflect, Reflected, desc_of};
use crate::shape::shape_hash;
use crate::texts::{FieldTexts, TypeTexts, VariantTexts};
use crate::unit::Unit;

/// The shape of a type.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TypeKind {
    /// Named fields.
    Struct,
    /// Variants, each without fields, with named fields or with fields by rank.
    Enum,
    /// Fields by rank, named by their rank (`"0"`, `"1"`…). One field: a wrapper, read and
    /// written as that field.
    Tuple,
    /// A value read and written whole (a number, a text, an identity), or a container of
    /// items (a list, an optional value) whose one field, `fields[0]`, describes the item.
    Opaque,
}

/// Where the format of a time code comes from: a time code alone names no instant.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TimecodeFormatSource {
    /// Not said: the type `Timecode` alone. A field of kind `timecode` always says it.
    Unset,
    /// A fixed format.
    Fixed(TimecodeFormat),
    /// The format is the value of the neighbor field of this name, of kind
    /// `timecode_format`.
    Field(&'static str),
}

/// What a value is, for the readers, the writers and the schemas.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ValueKind {
    /// A boolean.
    Bool,
    /// An integer of `bits` (8, 16, 32 or 64).
    Int {
        /// The width.
        bits: u8,
        /// Whether negative values exist.
        signed: bool,
    },
    /// A float of `bits` (32 or 64).
    Float {
        /// The width.
        bits: u8,
    },
    /// A text.
    Text,
    /// An interned name.
    Name,
    /// A stable identity (`StableId`).
    StableId,
    /// A reference to an entity: a generational handle.
    EntityHandle,
    /// A position in the world, three `f64`, written as a list of three floats.
    WorldPosition,
    /// A structure, a tuple or an enumeration.
    Composite,
    /// A list of items; `fixed`, the count of an array or of a vector of the maths.
    List {
        /// The count every value has, when fixed.
        fixed: Option<u32>,
    },
    /// An optional value; its path takes no step.
    Optional,
    /// A link between two entities: a composite (its payload), declared as a link type.
    Relation,
    /// The identity of an asset (`AssetId`), never a path.
    AssetRef,
    /// A rational rate (`Rate`).
    Rate,
    /// A time code (`Timecode`), and where its format comes from.
    Timecode {
        /// The source of the format.
        format: TimecodeFormatSource,
    },
    /// The format of a time code: a composite of a rate and the drop-frame rule.
    TimecodeFormat,
    /// The key of a cell of a world cut into nested cells (`CellCoords`).
    CellKey,
    /// A key of text that the localisation resolves, never a text shown as is.
    TextKey,
}

impl ValueKind {
    /// Whether the value is read and written whole, as one scalar event.
    pub const fn is_scalar(self) -> bool {
        !matches!(
            self,
            Self::WorldPosition
                | Self::Composite
                | Self::List { .. }
                | Self::Optional
                | Self::Relation
                | Self::TimecodeFormat
        )
    }

    /// The name of the kind, in messages and schemas: `u32`, `f64`, `text`, `rate`…
    pub const fn label(self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::Int { bits, signed } => match (bits, signed) {
                (8, true) => "i8",
                (16, true) => "i16",
                (32, true) => "i32",
                (64, true) => "i64",
                (8, false) => "u8",
                (16, false) => "u16",
                (32, false) => "u32",
                (64, false) => "u64",
                _ => "integer",
            },
            Self::Float { bits } => match bits {
                32 => "f32",
                64 => "f64",
                _ => "float",
            },
            Self::Text => "text",
            Self::Name => "name",
            Self::StableId => "stable_id",
            Self::EntityHandle => "entity_ref",
            Self::WorldPosition => "world_position",
            Self::Composite => "composite",
            Self::List { .. } => "list",
            Self::Optional => "optional",
            Self::Relation => "relation",
            Self::AssetRef => "asset_ref",
            Self::Rate => "rate",
            Self::Timecode { .. } => "timecode",
            Self::TimecodeFormat => "timecode_format",
            Self::CellKey => "cell_key",
            Self::TextKey => "text_key",
        }
    }

    /// The kind of a value of kind `self`, refined by `refinement` when it refines it: a
    /// text into a key of text, a time code into one with the source of its format. Any
    /// other refinement leaves `self` as it is.
    pub const fn refined_by(self, refinement: ValueKind) -> ValueKind {
        match (self, refinement) {
            (Self::Text, Self::TextKey) | (Self::Timecode { .. }, Self::Timecode { .. }) => {
                refinement
            }
            _ => self,
        }
    }
}

/// The bounds of a number, inclusive at both ends.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum NumericRange {
    /// For signed integers.
    Signed {
        /// The least value.
        min: i64,
        /// The greatest value.
        max: i64,
    },
    /// For unsigned integers.
    Unsigned {
        /// The least value.
        min: u64,
        /// The greatest value.
        max: u64,
    },
    /// For floats.
    Float {
        /// The least value.
        min: f64,
        /// The greatest value.
        max: f64,
    },
}

impl NumericRange {
    /// Whether the signed integer `value` is within the bounds.
    pub fn contains_signed(self, value: i64) -> bool {
        match self {
            Self::Signed { min, max } => (min..=max).contains(&value),
            Self::Unsigned { min, max } => {
                u64::try_from(value).is_ok_and(|value| (min..=max).contains(&value))
            }
            Self::Float { min, max } => (min..=max).contains(&nearest_float_of_signed(value)),
        }
    }

    /// Whether the unsigned integer `value` is within the bounds.
    pub fn contains_unsigned(self, value: u64) -> bool {
        match self {
            Self::Signed { min, max } => {
                i64::try_from(value).is_ok_and(|value| (min..=max).contains(&value))
            }
            Self::Unsigned { min, max } => (min..=max).contains(&value),
            Self::Float { min, max } => (min..=max).contains(&nearest_float_of_unsigned(value)),
        }
    }

    /// Whether the float `value` is within the bounds; a NaN never is.
    pub fn contains_float(self, value: f64) -> bool {
        match self {
            Self::Signed { min, max } => {
                (nearest_float_of_signed(min)..=nearest_float_of_signed(max)).contains(&value)
            }
            Self::Unsigned { min, max } => {
                (nearest_float_of_unsigned(min)..=nearest_float_of_unsigned(max)).contains(&value)
            }
            Self::Float { min, max } => (min..=max).contains(&value),
        }
    }

    /// The values within both `self` and `other`. Two ranges of one kind meet in that kind.
    /// A signed and an unsigned range meet exactly, as signed when their common bounds fit,
    /// else as unsigned. A range of floats and one of integers meet as floats, the integer
    /// bounds taken at their nearest float, as `contains_float` compares them. Ranges with no
    /// value in common give a range with `min` above `max`, which holds no value.
    pub fn intersect(self, other: Self) -> Self {
        match (self, other) {
            (
                Self::Signed { min, max },
                Self::Signed {
                    min: low,
                    max: high,
                },
            ) => Self::Signed {
                min: min.max(low),
                max: max.min(high),
            },
            (
                Self::Unsigned { min, max },
                Self::Unsigned {
                    min: low,
                    max: high,
                },
            ) => Self::Unsigned {
                min: min.max(low),
                max: max.min(high),
            },
            (
                Self::Float { min, max },
                Self::Float {
                    min: low,
                    max: high,
                },
            ) => Self::Float {
                min: min.max(low),
                max: max.min(high),
            },
            (
                Self::Signed { min, max },
                Self::Unsigned {
                    min: low,
                    max: high,
                },
            )
            | (
                Self::Unsigned {
                    min: low,
                    max: high,
                },
                Self::Signed { min, max },
            ) => Self::signed_and_unsigned(min, max, low, high),
            (Self::Float { .. }, integers) => self.intersect(integers.as_floats()),
            (integers, Self::Float { .. }) => integers.as_floats().intersect(other),
        }
    }

    /// The meeting of the signed range `min..=max` and the unsigned range `low..=high`.
    fn signed_and_unsigned(min: i64, max: i64, low: u64, high: u64) -> Self {
        // The common values are at least `low` (never below 0) and at most `max` (never past
        // i64::MAX): when `low` fits a signed integer, both bounds do.
        match i64::try_from(low) {
            Ok(low) => Self::Signed {
                min: min.max(low),
                max: max.min(i64::try_from(high).unwrap_or(i64::MAX)),
            },
            // `low` past every signed value: nothing in common.
            Err(_) => Self::Unsigned {
                min: low,
                max: u64::try_from(max).unwrap_or(0).min(high),
            },
        }
    }

    /// The bounds of a range, each at its nearest float.
    fn as_floats(self) -> Self {
        match self {
            Self::Signed { min, max } => Self::Float {
                min: nearest_float_of_signed(min),
                max: nearest_float_of_signed(max),
            },
            Self::Unsigned { min, max } => Self::Float {
                min: nearest_float_of_unsigned(min),
                max: nearest_float_of_unsigned(max),
            },
            floats => floats,
        }
    }

    /// The bounds of a float, each rounded to the nearest 32-bit float: what a value
    /// narrowed to 32 bits is compared to. A finite bound past the 32-bit floats never
    /// admits an infinity: it stays at the greatest of them on the side that admits them all,
    /// and leaves a range without a value (`min` above `max`) on the other. Bounds of integers
    /// stay as they are.
    pub fn narrowed_to_f32(self) -> Self {
        match self {
            Self::Float { min, max } => Self::Float {
                min: narrow_least(min),
                max: -narrow_least(-max),
            },
            integers => integers,
        }
    }

    /// The values an integer of `bits` holds.
    pub const fn of_int(bits: u8, signed: bool) -> Self {
        // A width of 1 to 64 bits; any other is taken as 64.
        let width: u32 = if bits == 0 || bits as u32 > u64::BITS {
            u64::BITS
        } else {
            bits as u32
        };
        let unused = u64::BITS - width;
        if signed {
            let max = i64::MAX >> unused;
            Self::Signed { min: -max - 1, max }
        } else {
            Self::Unsigned {
                min: 0,
                max: u64::MAX >> unused,
            }
        }
    }

    /// Whether this range fits within ±2⁵³, where a JSON number keeps every integer exact.
    pub fn within_exact_json_integers(self) -> bool {
        let limit = EXACT_JSON_INTEGER;
        match self {
            Self::Signed { min, max } => min >= -limit && max <= limit,
            Self::Unsigned { max, .. } => max <= limit.unsigned_abs(),
            Self::Float { min, max } => {
                let limit = nearest_float_of_signed(limit);
                min >= -limit && max <= limit
            }
        }
    }
}

/// Fixed (standard): the greatest integer a double-precision float keeps exactly (IEEE 754),
/// and that a JSON number keeps in most clients: 2⁵³ (the rule of the 64-bit integers of the
/// commands).
pub const EXACT_JSON_INTEGER: i64 = 1 << f64::MANTISSA_DIGITS;

/// The least bound of a range, rounded to the nearest float of 32 bits; a finite one below them
/// all, at the least of them. One above them all rounds to the infinity, above any finite
/// greatest bound. The greatest bound is the least of the opposite values.
fn narrow_least(bound: f64) -> f64 {
    let narrow = f64::from(narrow_to_f32(bound));
    if bound.is_finite() {
        narrow.max(f64::from(f32::MIN))
    } else {
        narrow
    }
}

/// A float of 64 bits rounded to the nearest of 32 bits; past their range, an infinity.
pub(crate) fn narrow_to_f32(value: f64) -> f32 {
    // The conversion rounds to the nearest, which is what a 32-bit field keeps.
    value as f32
}

/// The nearest float of a signed integer, for comparing bounds of different kinds.
pub(crate) fn nearest_float_of_signed(value: i64) -> f64 {
    // Rounded to the nearest float above 2⁵³: bounds compare within that precision.
    value as f64
}

/// The nearest float of an unsigned integer, for comparing bounds of different kinds.
pub(crate) fn nearest_float_of_unsigned(value: u64) -> f64 {
    // Rounded to the nearest float above 2⁵³: bounds compare within that precision.
    value as f64
}

/// The flags a kind of value carries by itself: a reference to an entity, a position in the
/// world.
const fn kind_flags(kind: ValueKind) -> FieldFlags {
    match kind {
        ValueKind::EntityHandle => FieldFlags::ENTITY_REF,
        ValueKind::WorldPosition => FieldFlags::WORLD_POSITION,
        _ => FieldFlags::NONE,
    }
}

/// The bounds of a length, inclusive: the characters of a text, the items of a list.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct LengthRange {
    /// The least length.
    pub min: u32,
    /// The greatest length.
    pub max: u32,
}

t3dd_base::define_flags! {
    /// The flags of a field. Each bit of the representation is a flag, and has its word in
    /// `WORDS`, in the order the catalog writes them: the one place a flag is named.
    #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
    pub struct FieldFlags(u8) {
        /// Written to the scene and to saves.
        SAVED => "saved",
        /// Sent over the network.
        REPLICATED => "replicated",
        /// Never written by path (`resolve_mut`): neither by a command nor by the inspector.
        /// The value reader loads it like any other field, so that a document gives it back.
        READ_ONLY => "read_only",
        /// Refers to an entity: remapped on saving and loading.
        ENTITY_REF => "entity_ref",
        /// A position in the world.
        WORLD_POSITION => "world_position",
        /// A text that comes from a client: never copied into a description shown to an agent.
        UNTRUSTED => "untrusted",
        /// A text written by the engine itself, safe to show.
        TRUSTED => "trusted",
        /// A file path: refused in an argument of a game action.
        PATH => "path",
    }
}

/// The description of a field (of a structure, a tuple, a variant), or of the item of a
/// container.
#[derive(Clone, Copy, Debug)]
pub struct FieldDesc {
    /// The stable name, `snake_case`; the rank, written, for a field by rank.
    pub name: &'static str,
    /// The former names, read only when the name is unknown.
    pub aliases: &'static [&'static str],
    /// The descriptor of the type of the field.
    pub kind: fn() -> &'static TypeDesc,
    /// What the value is: the kind of its type, or a refinement of it (a text that is a
    /// key of text, a time code and its format).
    pub value_kind: ValueKind,
    /// What the item of a list or an optional value is, refined like `value_kind`; for any
    /// other field, `value_kind` again.
    pub item_kind: ValueKind,
    /// The bounds of a number, or of every number of a list.
    pub range: Option<NumericRange>,
    /// The bounds of the length of a text or a list.
    pub length: Option<LengthRange>,
    /// The pattern a text matches, compiled with the crate that writes it.
    pub pattern: Option<&'static TextPattern>,
    /// The unit of the quantity.
    pub unit: Option<Unit>,
    /// The color space a color is written and read in.
    pub color_space: Option<ColorSpace>,
    /// The flags.
    pub flags: FieldFlags,
    /// The name of the setting that quantizes it on the network.
    pub quantize: Option<&'static str>,
    /// The level "texts".
    pub texts: &'static FieldTexts,
}

impl FieldDesc {
    /// The field `name` of type `T`, saved, without bounds; marked `entity_ref` or
    /// `world_position` by its kind, or by that of its item (a list or an optional value of
    /// them).
    pub const fn of<T: Reflected>(name: &'static str) -> Self {
        Self {
            name,
            aliases: &[],
            kind: desc_of::<T>,
            value_kind: T::VALUE_KIND,
            item_kind: T::ITEM_KIND,
            range: None,
            length: None,
            pattern: None,
            unit: None,
            color_space: None,
            flags: FieldFlags::SAVED.with(kind_flags(T::ITEM_KIND)),
            quantize: None,
            texts: &FieldTexts::NONE,
        }
    }

    /// With former names.
    pub const fn with_aliases(self, aliases: &'static [&'static str]) -> Self {
        Self { aliases, ..self }
    }

    /// With a refined kind: a key of text over a text, a time code and its format. On a
    /// list or an optional value, the kind of its item is refined.
    pub const fn with_value_kind(self, value_kind: ValueKind) -> Self {
        match self.value_kind {
            ValueKind::List { .. } | ValueKind::Optional => Self {
                item_kind: value_kind,
                ..self
            },
            _ => Self {
                value_kind,
                item_kind: value_kind,
                ..self
            },
        }
    }

    /// With bounds.
    pub const fn with_range(self, range: NumericRange) -> Self {
        Self {
            range: Some(range),
            ..self
        }
    }

    /// With bounds of length.
    pub const fn with_length(self, min: u32, max: u32) -> Self {
        Self {
            length: Some(LengthRange { min, max }),
            ..self
        }
    }

    /// With a pattern, compiled with the crate that writes it: by `text_pattern!` for a
    /// descriptor written by hand.
    pub const fn with_pattern(self, pattern: &'static TextPattern) -> Self {
        Self {
            pattern: Some(pattern),
            ..self
        }
    }

    /// With a unit. A count whose text is not `count(<noun>)` (`Unit::is_valid`) is refused:
    /// in a constant, at compile time.
    ///
    /// # Panics
    ///
    /// When the unit is a count that would not read back as itself.
    pub const fn with_unit(self, unit: Unit) -> Self {
        assert!(
            unit.is_valid(),
            "a count is written `count(<noun>)`, its noun in `[a-z][a-z0-9_]*`"
        );
        Self {
            unit: Some(unit),
            ..self
        }
    }

    /// With a color space.
    pub const fn with_color_space(self, color_space: ColorSpace) -> Self {
        Self {
            color_space: Some(color_space),
            ..self
        }
    }

    /// With these flags, added to the ones given by `of`.
    pub const fn with_flags(self, flags: FieldFlags) -> Self {
        Self {
            flags: self.flags.with(flags),
            ..self
        }
    }

    /// Without these flags (a field not saved).
    pub const fn without_flags(self, flags: FieldFlags) -> Self {
        Self {
            flags: self.flags.without(flags),
            ..self
        }
    }

    /// With the setting that quantizes it.
    pub const fn with_quantize(self, setting: &'static str) -> Self {
        Self {
            quantize: Some(setting),
            ..self
        }
    }

    /// With its texts.
    pub const fn with_texts(self, texts: &'static FieldTexts) -> Self {
        Self { texts, ..self }
    }

    /// The descriptor of the type of the field.
    pub fn type_desc(&self) -> &'static TypeDesc {
        (self.kind)()
    }
}

/// The description of a variant of an enumeration.
#[derive(Clone, Copy, Debug)]
pub struct VariantDesc {
    /// The stable name, `snake_case`.
    pub name: &'static str,
    /// The former names, read only when the name is unknown.
    pub aliases: &'static [&'static str],
    /// `Struct` for named fields (or none), `Tuple` for fields by rank.
    pub kind: TypeKind,
    /// The fields; none for a variant without data.
    pub fields: &'static [FieldDesc],
    /// The level "texts".
    pub texts: &'static VariantTexts,
}

impl VariantDesc {
    /// A variant without data.
    pub const fn unit(name: &'static str) -> Self {
        Self {
            name,
            aliases: &[],
            kind: TypeKind::Struct,
            fields: &[],
            texts: &VariantTexts::NONE,
        }
    }

    /// A variant with named fields.
    pub const fn with_named(name: &'static str, fields: &'static [FieldDesc]) -> Self {
        Self {
            fields,
            ..Self::unit(name)
        }
    }

    /// A variant with fields by rank.
    pub const fn with_ranked(name: &'static str, fields: &'static [FieldDesc]) -> Self {
        Self {
            kind: TypeKind::Tuple,
            fields,
            ..Self::unit(name)
        }
    }

    /// With former names.
    pub const fn with_aliases(self, aliases: &'static [&'static str]) -> Self {
        Self { aliases, ..self }
    }

    /// With its texts.
    pub const fn with_texts(self, texts: &'static VariantTexts) -> Self {
        Self { texts, ..self }
    }

    /// Whether the variant wraps one field by rank, read and written as that field.
    pub fn is_wrapper(&self) -> bool {
        wraps_one_field(self.kind, self.fields)
    }

    /// The rank of the field `name`, by its name, then by its aliases.
    pub fn field_rank(&self, name: &str) -> Option<usize> {
        field_rank(self.fields, name)
    }
}

impl Named for VariantDesc {
    fn names(&self) -> (&'static str, &'static [&'static str]) {
        (self.name, self.aliases)
    }
}

/// Fixed (format): the version of the provided types, and of a value read whole or a
/// container built by `TypeDesc::opaque` and `TypeDesc::container`: their shape is that of
/// their kind, and has not changed since it was first given.
pub(crate) const PROVIDED_TYPE_VERSION: u32 = 1;

/// The description of a type: static, built at compile time, never registered at start.
#[derive(Clone, Copy, Debug)]
pub struct TypeDesc {
    /// The exact identity of the type described, given by the compiler: what tells two
    /// types apart, whatever the address of their descriptions (the compiler gives a
    /// constant no single address) and whatever their shapes (every list is `std.list`).
    /// Never saved: it holds for one build only; a module reloaded keeps it, its shape
    /// may change, so `same_type` also compares the shape.
    pub identity: TypeId,
    /// The stable name, `module.name` in `snake_case`.
    pub stable_name: &'static str,
    /// The version, set by the author.
    pub version: u32,
    /// The former stable names, consulted only when a name read is unknown.
    pub aliases: &'static [&'static str],
    /// The shape.
    pub kind: TypeKind,
    /// What a value of the type is, standing alone.
    pub value_kind: ValueKind,
    /// The fields of a structure or a tuple, or the item of a container.
    pub fields: &'static [FieldDesc],
    /// The variants of an enumeration.
    pub variants: &'static [VariantDesc],
    /// The fingerprint of the shape: names, aliases, kinds and units of the fields.
    pub shape_hash: u64,
    /// The starting value, for the tools and the loading, never in a frame.
    pub default_value: Option<fn() -> Box<dyn Reflect>>,
    /// The level "texts".
    pub texts: &'static TypeTexts,
    /// Whether the type has fields the reflection skips (`#[reflect(skip)]`), its own or those
    /// of a structure it flattens: a value assigned over another (`Reflect::set_from`) leaves
    /// them as they were, where a value made anew gives them their starting value.
    pub skips_fields: bool,
}

/// Fixed (structure): the depth `TypeDesc::assigns_whole` walks before it answers no: deeper
/// than any type written by hand; a type that holds itself is stopped earlier, met again.
const ASSIGN_WALK_DEPTH: u32 = 32;

impl TypeDesc {
    /// The descriptor of a type made of the parts given, its shape computed, without a
    /// starting value (`with_default`).
    const fn made(
        identity: TypeId,
        stable_name: &'static str,
        version: u32,
        kind: TypeKind,
        value_kind: ValueKind,
        fields: &'static [FieldDesc],
        variants: &'static [VariantDesc],
    ) -> Self {
        Self {
            identity,
            stable_name,
            version,
            aliases: &[],
            kind,
            value_kind,
            fields,
            variants,
            shape_hash: shape_hash(kind, value_kind, fields, variants),
            default_value: None,
            texts: &TypeTexts::NONE,
            skips_fields: false,
        }
    }

    /// A structure of named fields.
    pub const fn structure(
        identity: TypeId,
        stable_name: &'static str,
        version: u32,
        fields: &'static [FieldDesc],
        default_value: Option<fn() -> Box<dyn Reflect>>,
    ) -> Self {
        Self::made(
            identity,
            stable_name,
            version,
            TypeKind::Struct,
            ValueKind::Composite,
            fields,
            &[],
        )
        .with_default(default_value)
    }

    /// A tuple of fields by rank, named `"0"`, `"1"`…
    pub const fn tuple(
        identity: TypeId,
        stable_name: &'static str,
        version: u32,
        fields: &'static [FieldDesc],
        default_value: Option<fn() -> Box<dyn Reflect>>,
    ) -> Self {
        Self::made(
            identity,
            stable_name,
            version,
            TypeKind::Tuple,
            ValueKind::Composite,
            fields,
            &[],
        )
        .with_default(default_value)
    }

    /// An enumeration.
    pub const fn enumeration(
        identity: TypeId,
        stable_name: &'static str,
        version: u32,
        variants: &'static [VariantDesc],
        default_value: Option<fn() -> Box<dyn Reflect>>,
    ) -> Self {
        Self::made(
            identity,
            stable_name,
            version,
            TypeKind::Enum,
            ValueKind::Composite,
            &[],
            variants,
        )
        .with_default(default_value)
    }

    /// A value read and written whole, of `value_kind`.
    pub const fn opaque(
        identity: TypeId,
        stable_name: &'static str,
        value_kind: ValueKind,
        default_value: Option<fn() -> Box<dyn Reflect>>,
    ) -> Self {
        Self::made(
            identity,
            stable_name,
            PROVIDED_TYPE_VERSION,
            TypeKind::Opaque,
            value_kind,
            &[],
            &[],
        )
        .with_default(default_value)
    }

    /// A container (a list or an optional value) of the item described by `item`.
    pub const fn container(
        identity: TypeId,
        stable_name: &'static str,
        value_kind: ValueKind,
        item: &'static [FieldDesc],
        default_value: Option<fn() -> Box<dyn Reflect>>,
    ) -> Self {
        Self::made(
            identity,
            stable_name,
            PROVIDED_TYPE_VERSION,
            TypeKind::Opaque,
            value_kind,
            item,
            &[],
        )
        .with_default(default_value)
    }

    /// With former names.
    pub const fn with_aliases(self, aliases: &'static [&'static str]) -> Self {
        Self { aliases, ..self }
    }

    /// With its starting value.
    const fn with_default(self, default_value: Option<fn() -> Box<dyn Reflect>>) -> Self {
        Self {
            default_value,
            ..self
        }
    }

    /// A composite that is also a link type (`relation`) or the format of a time code.
    pub const fn with_value_kind(self, value_kind: ValueKind) -> Self {
        Self {
            value_kind,
            shape_hash: shape_hash(self.kind, value_kind, self.fields, self.variants),
            ..self
        }
    }

    /// With its texts.
    pub const fn with_texts(self, texts: &'static TypeTexts) -> Self {
        Self { texts, ..self }
    }

    /// Saying whether it has fields the reflection skips (`skips_fields`).
    pub const fn with_skipped_fields(self, skips_fields: bool) -> Self {
        Self {
            skips_fields,
            ..self
        }
    }

    /// Whether a value of the type assigned over another of the type (`Reflect::set_from`)
    /// is written whole, or refused before anything changes, and leaves nothing of the old
    /// one: no field the reflection skips, at any depth, and every item a list or an optional
    /// value may have to make, and every field of a variant, of a type with a starting value
    /// (a value made cannot be refused). A type that holds itself (met again on the walk, by
    /// its identity), or nests deeper than `ASSIGN_WALK_DEPTH`, answers no. Walked once by
    /// whoever keeps the answer (the columns
    /// of the world); never in a frame.
    pub fn assigns_whole(&self) -> bool {
        assigns_whole_at(self, 0, None)
    }

    /// Whether the type wraps one field by rank, read and written as that field.
    pub fn is_wrapper(&self) -> bool {
        wraps_one_field(self.kind, self.fields)
    }

    /// The item of a list or an optional value.
    pub fn item(&self) -> Option<&'static FieldDesc> {
        match self.value_kind {
            ValueKind::List { .. } | ValueKind::Optional => self.fields.first(),
            _ => None,
        }
    }

    /// The rank of the field `name`, by its name, then by its aliases.
    pub fn field_rank(&self, name: &str) -> Option<usize> {
        field_rank(self.fields, name)
    }

    /// The rank of the variant `name`, by its name, then by its aliases.
    pub fn variant_rank(&self, name: &str) -> Option<usize> {
        rank_by_name(self.variants, name)
    }

    /// Whether `other` describes the same type: the same description at the same address,
    /// or else the same identity, shape and version. The address is a shortcut only, taken
    /// first because a description is most often compared to itself; two addresses do not
    /// make two types. The identity is exact within a build; the shape and the version tell a
    /// type reloaded with a new shape from its former self. No name is compared.
    pub fn same_type(&self, other: &TypeDesc) -> bool {
        core::ptr::eq(self, other)
            || self.identity == other.identity
                && self.shape_hash == other.shape_hash
                && self.version == other.version
    }
}

/// The rank of the field `name` among `fields`, by its name, then by its aliases.
pub(crate) fn field_rank(fields: &[FieldDesc], name: &str) -> Option<usize> {
    rank_by_name(fields, name)
}

/// Whether a shape of `kind` with these fields wraps one field by rank.
fn wraps_one_field(kind: TypeKind, fields: &[FieldDesc]) -> bool {
    matches!(kind, TypeKind::Tuple) && fields.len() == 1
}

/// What has a stable name and former names: a field, a variant.
trait Named {
    /// The stable name and the former names.
    fn names(&self) -> (&'static str, &'static [&'static str]);
}

impl Named for FieldDesc {
    fn names(&self) -> (&'static str, &'static [&'static str]) {
        (self.name, self.aliases)
    }
}

/// The rank of `name` among `items`: by the stable names first, then by the former names,
/// so that a name in use always wins over a former one.
fn rank_by_name<T: Named>(items: &[T], name: &str) -> Option<usize> {
    items
        .iter()
        .position(|item| item.names().0 == name)
        .or_else(|| items.iter().position(|item| item.names().1.contains(&name)))
}

/// The types a walk of `TypeDesc::assigns_whole` is inside, the nearest first: a list on the
/// stack of the walk, without an allocation.
struct WalkedFrom<'w> {
    identity: core::any::TypeId,
    up: Option<&'w WalkedFrom<'w>>,
}

impl WalkedFrom<'_> {
    /// Whether the type `identity` is already on the walk.
    fn holds(&self, identity: core::any::TypeId) -> bool {
        let mut at = Some(self);
        while let Some(walked) = at {
            if walked.identity == identity {
                return true;
            }
            at = walked.up;
        }
        false
    }
}

/// Whether a value of the type copied over another of the type is never refused, as its
/// descriptor alone tells at compile time: scalars, at most in lists and optional values, at
/// most in the fields of one composite. `false` when only the values tell. The descriptors of
/// the fields are not entered: a type that holds itself has an answer.
pub(crate) const fn copies_freely(desc: &TypeDesc) -> bool {
    match desc.kind {
        TypeKind::Opaque | TypeKind::Struct | TypeKind::Tuple => every_field(desc.fields, COPIES),
        // A variant may be made anew, a field the reflection skips with it.
        TypeKind::Enum => !desc.skips_fields && every_variant_field(desc.variants, COPIES),
    }
}

/// Whether a value of the type holds no memory beyond its own size, as its descriptor alone
/// tells at compile time: scalars that are no text, alone or in the fields of one composite.
pub(crate) const fn holds_no_heap(desc: &TypeDesc) -> bool {
    match desc.kind {
        TypeKind::Opaque => is_flat(desc.value_kind),
        TypeKind::Struct | TypeKind::Tuple => !desc.skips_fields && every_field(desc.fields, FLAT),
        TypeKind::Enum => !desc.skips_fields && every_variant_field(desc.variants, FLAT),
    }
}

/// What `every_field` asks of each field: that its copy is never refused.
const COPIES: bool = true;
/// What `every_field` asks of each field: that it holds no memory of its own.
const FLAT: bool = false;

/// Whether each of `fields` copies freely (`COPIES`), or holds no memory (`FLAT`).
const fn every_field(fields: &[FieldDesc], asked: bool) -> bool {
    let mut rest = fields;
    while let [field, others @ ..] = rest {
        let kept = if asked {
            is_whole(field.item_kind)
        } else {
            is_flat(field.value_kind)
        };
        if !kept {
            return false;
        }
        rest = others;
    }
    true
}

/// `every_field` of each of `variants`.
const fn every_variant_field(variants: &[VariantDesc], asked: bool) -> bool {
    let mut rest = variants;
    while let [variant, others @ ..] = rest {
        if !every_field(variant.fields, asked) {
            return false;
        }
        rest = others;
    }
    true
}

/// Whether a value of `kind` is copied whole, from itself alone.
const fn is_whole(kind: ValueKind) -> bool {
    kind.is_scalar() || matches!(kind, ValueKind::WorldPosition)
}

/// Whether a value of `kind` is whole and holds no memory of its own: every one but a text.
const fn is_flat(kind: ValueKind) -> bool {
    is_whole(kind) && !matches!(kind, ValueKind::Text | ValueKind::TextKey)
}

/// `TypeDesc::assigns_whole` of `desc`, met `depth` types down, under the types `from`: no for
/// a type already on the walk (a type that holds itself), and past `ASSIGN_WALK_DEPTH`.
fn assigns_whole_at(desc: &TypeDesc, depth: u32, from: Option<&WalkedFrom<'_>>) -> bool {
    if desc.skips_fields
        || depth >= ASSIGN_WALK_DEPTH
        || from.is_some_and(|from| from.holds(desc.identity))
    {
        return false;
    }
    let here = WalkedFrom {
        identity: desc.identity,
        up: from,
    };
    let part = |field: &FieldDesc| assigns_whole_at((field.kind)(), depth + 1, Some(&here));
    let made = |field: &FieldDesc| (field.kind)().default_value.is_some() && part(field);
    match desc.kind {
        TypeKind::Struct | TypeKind::Tuple => desc.fields.iter().all(part),
        TypeKind::Enum => desc
            .variants
            .iter()
            .all(|variant| variant.fields.iter().all(made)),
        TypeKind::Opaque => match desc.item() {
            Some(item) => made(item),
            None => true,
        },
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ranges_compare_across_kinds() {
        let signed = NumericRange::Signed { min: -5, max: 10 };
        assert!(signed.contains_signed(-5) && signed.contains_signed(10));
        assert!(!signed.contains_signed(11));
        assert!(signed.contains_unsigned(3) && !signed.contains_unsigned(u64::MAX));
        assert!(signed.contains_float(9.5) && !signed.contains_float(f64::NAN));
        let unsigned = NumericRange::Unsigned { min: 2, max: 4 };
        assert!(!unsigned.contains_signed(-1) && unsigned.contains_signed(2));
        assert!(unsigned.contains_unsigned(4) && !unsigned.contains_unsigned(5));
        let float = NumericRange::Float { min: 0.0, max: 1.0 };
        assert!(float.contains_float(1.0) && !float.contains_float(1.0001));
        assert!(float.contains_signed(1) && !float.contains_unsigned(2));
        assert_eq!(
            NumericRange::of_int(8, true),
            NumericRange::Signed {
                min: -128,
                max: 127
            }
        );
        assert_eq!(
            NumericRange::of_int(64, false),
            NumericRange::Unsigned {
                min: 0,
                max: u64::MAX
            }
        );
        assert_eq!(
            NumericRange::of_int(64, true),
            NumericRange::Signed {
                min: i64::MIN,
                max: i64::MAX
            }
        );
        assert!(
            NumericRange::Signed {
                min: 0,
                max: 1 << 53
            }
            .within_exact_json_integers()
        );
        assert!(!NumericRange::of_int(64, false).within_exact_json_integers());
        assert!(!NumericRange::of_int(64, true).within_exact_json_integers());
    }

    #[test]
    fn float_ranges_past_the_exact_integers_are_not_within_them() {
        let exact = 9_007_199_254_740_992.0;
        assert!(
            NumericRange::Float {
                min: -1.0,
                max: 1.0
            }
            .within_exact_json_integers()
        );
        assert!(
            NumericRange::Float {
                min: -exact,
                max: exact
            }
            .within_exact_json_integers()
        );
        assert!(
            !NumericRange::Float {
                min: 0.0,
                max: 1e300
            }
            .within_exact_json_integers()
        );
        assert!(
            !NumericRange::Float {
                min: -1e17,
                max: 0.0
            }
            .within_exact_json_integers()
        );
    }

    #[test]
    fn ranges_intersect_and_narrow() {
        let outer = NumericRange::Unsigned { min: 0, max: 10 };
        let inner = NumericRange::Unsigned { min: 5, max: 100 };
        assert_eq!(
            outer.intersect(inner),
            NumericRange::Unsigned { min: 5, max: 10 }
        );
        let float = NumericRange::Float { min: 0.1, max: 0.7 };
        let NumericRange::Float { min, max } = float.narrowed_to_f32() else {
            panic!("a float range stays one");
        };
        assert_eq!((min, max), (f64::from(0.1f32), f64::from(0.7f32)));
        assert_eq!(outer.narrowed_to_f32(), outer);
        // Finite bounds past the 32-bit floats stay finite: no infinity is within them.
        let widest = NumericRange::Float {
            min: f64::MIN,
            max: f64::MAX,
        }
        .narrowed_to_f32();
        assert!(!widest.contains_float(f64::INFINITY));
        assert!(!widest.contains_float(f64::NEG_INFINITY));
        assert!(widest.contains_float(f64::from(f32::MAX)));
        // Past every float of 32 bits, on one side: no value is within, the greatest neither.
        for (min, max) in [(1e300, f64::MAX), (f64::MIN, -1e300)] {
            let none = NumericRange::Float { min, max }.narrowed_to_f32();
            for value in [f32::MAX, f32::MIN, 0.0, f32::INFINITY, f32::NEG_INFINITY] {
                assert!(
                    !none.contains_float(f64::from(value)),
                    "{value} in {none:?}"
                );
            }
        }
        // Infinite bounds stay infinite.
        let open = NumericRange::Float {
            min: f64::NEG_INFINITY,
            max: f64::INFINITY,
        };
        assert_eq!(open.narrowed_to_f32(), open);
    }

    #[test]
    fn ranges_of_two_kinds_keep_both_bounds() {
        let signed = NumericRange::Signed { min: -5, max: 5 };
        let float = NumericRange::Float {
            min: 0.5,
            max: 100.0,
        };
        let unsigned = NumericRange::Unsigned { min: 3, max: 50 };
        for (outer, inner) in [(signed, float), (float, signed)] {
            let both = outer.intersect(inner);
            assert_eq!(both, NumericRange::Float { min: 0.5, max: 5.0 });
            assert!(!both.contains_float(50.0) && !both.contains_float(0.0));
            assert!(both.contains_float(2.0));
        }
        for (outer, inner) in [(signed, unsigned), (unsigned, signed)] {
            assert_eq!(
                outer.intersect(inner),
                NumericRange::Signed { min: 3, max: 5 }
            );
        }
        // Past every signed value: nothing in common, and nothing within.
        let high = NumericRange::Unsigned {
            min: u64::MAX - 1,
            max: u64::MAX,
        };
        let none = signed.intersect(high);
        assert!(!none.contains_unsigned(u64::MAX) && !none.contains_signed(0));
        // Disjoint ranges of one kind: nothing within.
        let apart = signed.intersect(NumericRange::Signed { min: 20, max: 30 });
        assert!(!(-5..=30).any(|value| apart.contains_signed(value)));
    }

    #[test]
    fn kinds_refine_only_their_own() {
        let format = ValueKind::Timecode {
            format: TimecodeFormatSource::Field("format"),
        };
        let bare = ValueKind::Timecode {
            format: TimecodeFormatSource::Unset,
        };
        assert_eq!(
            ValueKind::Text.refined_by(ValueKind::TextKey),
            ValueKind::TextKey
        );
        assert_eq!(bare.refined_by(format), format);
        assert_eq!(
            ValueKind::Bool.refined_by(ValueKind::TextKey),
            ValueKind::Bool
        );
        assert_eq!(ValueKind::Text.refined_by(ValueKind::Text), ValueKind::Text);
    }

    #[test]
    fn flags_combine() {
        let flags = FieldFlags::SAVED.with(FieldFlags::READ_ONLY);
        assert!(flags.contains(FieldFlags::SAVED) && flags.contains(FieldFlags::READ_ONLY));
        assert!(!flags.contains(FieldFlags::REPLICATED));
        assert_eq!(flags.without(FieldFlags::SAVED), FieldFlags::READ_ONLY);
        assert_eq!(FieldFlags::default(), FieldFlags::NONE);
    }

    #[test]
    fn every_flag_is_its_own_bit() {
        let all = FieldFlags::WORDS;
        for (rank, (flag, _)) in all.iter().enumerate() {
            for (other_rank, (other, _)) in all.iter().enumerate() {
                assert_eq!(flag.contains(*other), rank == other_rank);
            }
        }
    }

    #[test]
    fn every_flag_has_its_word() {
        // Every bit the representation holds is named once: a flag added without its word
        // leaves a bit unnamed, or widens the representation past the words.
        assert_eq!(
            core::mem::size_of::<FieldFlags>(),
            core::mem::size_of::<u8>()
        );
        for bit in 0..u8::BITS {
            let flag = FieldFlags(1 << bit);
            let named = FieldFlags::WORDS
                .iter()
                .filter(|(named, _)| *named == flag)
                .count();
            assert_eq!(named, 1, "the bit {bit} has no word, or two");
        }
        for (rank, (_, word)) in FieldFlags::WORDS.iter().enumerate() {
            assert!(t3dd_base::is_name_segment(word), "{word}");
            assert!(
                FieldFlags::WORDS[..rank]
                    .iter()
                    .all(|(_, earlier)| earlier != word),
                "{word} twice"
            );
        }
    }
}
