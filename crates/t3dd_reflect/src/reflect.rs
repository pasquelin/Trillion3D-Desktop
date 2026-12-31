//! The trait every reflected type implements, in safe Rust: no offset of bytes, no pointer.
//! A field is reached by a `match` on its rank, as a person would write it, and a value is
//! assigned through a conversion to `dyn Any` and to its concrete type, checked.

use core::any::Any;

use t3dd_base::{Timecode, TimecodeFormat};

use crate::desc::{
    FieldDesc, TimecodeFormatSource, TypeDesc, TypeKind, ValueKind, VariantDesc, field_rank,
};
use crate::error::ReflectError;
use crate::provided::ChosenVariant;
use crate::visit::ValueVisitor;

/// A value described by a static `TypeDesc`, whose fields are read and written by rank.
///
/// What the ranks mean, for every type: in a structure or a tuple, the rank of the field;
/// in a list, the index of the item; in an optional value, `0` names the value when there
/// is one; in an enumeration, the rank of a field **of the current variant**
/// (`variant_rank`).
///
/// A value of a scalar kind (`ValueKind::is_scalar`) accepts in `set_from` a value of its
/// own type, and a value of the type that carries its kind: `bool`, the integer and float
/// types of its width, `String` for a text and a key of text, `NameId`, `StableId`,
/// `RawHandle` for a reference to an entity, `AssetId`, `Rate`, `Timecode`, `CellCoords`.
/// Its `visit` calls the method of its kind. An enumeration has a carrier too, only to be
/// made from (`Reflected::from_reflected`): `ChosenVariant`, a variant without fields chosen
/// by its name.
pub trait Reflect: Any + Send + Sync {
    /// The description of the type.
    fn type_desc(&self) -> &'static TypeDesc;
    /// The field, item or value at `index`; `None` when there is none.
    fn field(&self, index: usize) -> Option<&dyn Reflect>;
    /// The same, to write.
    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect>;
    /// Assigns the value of `other`, of the same type or of the type that carries the kind;
    /// `TypeMismatch` otherwise. Allocates nothing for a scalar. A scalar, a list, an array or
    /// an optional value refused is left as it was, at every depth: a container checks the
    /// whole of `other` before it writes (`check_copy`).
    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError>;
    /// Whether this value, read and written whole, would be accepted by the `set_from` of
    /// `onto`, of the same type, or, without `onto`, by a value made from it: the error it
    /// would meet, nothing written. A structure and an enumeration are checked field by field,
    /// as `copy_value` copies them, without this method; but an enumeration is asked, without
    /// `onto`, whether the fields of its current variant the reflection skips can be made. By
    /// default accepted: the `set_from` of a type read whole refuses before it writes, never
    /// its own type. A container whose items are copied one by one answers for them.
    fn check_copy(&self, onto: Option<&dyn Reflect>) -> Result<(), ReflectError> {
        let _ = onto;
        Ok(())
    }
    /// The bytes of memory this value, read and written whole, holds beyond its own size: `0`
    /// by default. Asked of a type of the kind `Opaque` alone (`heap_bytes_of` adds those of
    /// the fields of a composite); a type that owns memory answers for it.
    fn heap_bytes(&self) -> usize {
        0
    }
    /// Walks the value (`ValueVisitor`).
    fn visit(&self, visitor: &mut dyn ValueVisitor);
    /// The rank of the current variant of an enumeration; `None` for any other type.
    fn variant_rank(&self) -> Option<usize> {
        None
    }
    /// Makes `rank` the current variant of an enumeration, its fields at their starting
    /// values; nothing when it already is. `TypeMismatch` for any other type.
    fn select_variant(&mut self, rank: usize) -> Result<(), ReflectError> {
        let _ = rank;
        Err(ReflectError::TypeMismatch)
    }
    /// Makes `rank` the current variant of an enumeration, its one field made from `value`
    /// (of the field's type, or of the type that carries its kind): how a variant whose
    /// field has no starting value (a reference to an entity, a name) is read. By default,
    /// `select_variant` then the `set_from` of the field; a type whose variant field has no
    /// starting value builds the variant from `value` (`Reflected::from_reflected`).
    fn select_variant_with(
        &mut self,
        rank: usize,
        value: &dyn Reflect,
    ) -> Result<(), ReflectError> {
        self.select_variant(rank)?;
        self.field_mut(0)
            .ok_or(ReflectError::NoSuchField)?
            .set_from(value)
    }
    /// Makes the current variant of `source` (of the same type) the current one, its
    /// fields made from those of `source`. By default, `select_variant_with` for a variant
    /// of one field, `select_variant` then a copy of the fields for the others; a type whose
    /// variant of several fields holds one without a starting value builds it from
    /// `source`.
    fn adopt_variant(&mut self, source: &dyn Reflect) -> Result<(), ReflectError> {
        let rank = source.variant_rank().ok_or(ReflectError::TypeMismatch)?;
        let count = self
            .type_desc()
            .variants
            .get(rank)
            .map_or(0, |variant| variant.fields.len());
        if count == 1 {
            let first = source.field(0).ok_or(ReflectError::NoSuchField)?;
            return self.select_variant_with(rank, first);
        }
        self.select_variant(rank)?;
        for field in 0..count {
            let from = source.field(field).ok_or(ReflectError::NoSuchField)?;
            let to = self.field_mut(field).ok_or(ReflectError::NoSuchField)?;
            copy_value(to, from)?;
        }
        Ok(())
    }
    /// The count of items of a list, or `0` or `1` for an optional value; `0` for any other
    /// type.
    fn item_count(&self) -> usize {
        0
    }
    /// Sets the count of items of a list, new items at their starting value; `0` or `1`
    /// for an optional value. `TypeMismatch` for any other type, `NoDefault` when an item
    /// to create has no starting value, `TooLong` past the count of an array. A list that
    /// lends no item (`field_mut` gives `None`) may only shorten here: it grows by
    /// `push_item` alone.
    fn resize_items(&mut self, count: usize) -> Result<(), ReflectError> {
        let _ = count;
        Err(ReflectError::TypeMismatch)
    }
    /// Adds an item at the end of a list, made from `item` (a value of the item's type, of
    /// the type that carries its kind, or a `ChosenVariant` for an enumeration): how a list
    /// of items without a starting value (a reference to an entity, a name, an identity, a
    /// variant without fields named by a text) grows, and the one way a list that lends no
    /// item grows. `TypeMismatch` for any other type, or an item that cannot be made.
    fn push_item(&mut self, item: &dyn Reflect) -> Result<(), ReflectError> {
        let _ = item;
        Err(ReflectError::TypeMismatch)
    }
}

/// A reflected type that names its descriptor at compile time: what the derivation
/// implements, and what a container needs of its item.
pub trait Reflected: Reflect + Sized {
    /// What a value of the type is. Separate from `TYPE_DESC`, so that a type that holds a
    /// list of itself has a descriptor without a cycle.
    const VALUE_KIND: ValueKind;
    /// What the item of a list or an optional value is; the type's own kind otherwise.
    const ITEM_KIND: ValueKind = Self::VALUE_KIND;
    /// The descriptor.
    const TYPE_DESC: &'static TypeDesc;
    /// The kind of the numbers a value holds, through its lists and optional values: its
    /// own, or that of the number it wraps (`derive_support::number_kind`). What the bounds
    /// `range(min..=max)` of a field of this type are checked against.
    const NUMBER_KIND: ValueKind =
        crate::derive_support::number_kind(Self::ITEM_KIND, Self::TYPE_DESC);
    /// The kind of the value held past every optional value: the type's own kind otherwise.
    /// A field takes `length(min..=max)` when it is a text or a list.
    const HELD_KIND: ValueKind = Self::VALUE_KIND;

    /// The starting value, unboxed: what a list or an optional value creates its item
    /// with. By default, the boxed `TypeDesc::default_value`; a derived type gives its
    /// `Default` directly. A value whenever the descriptor shows a starting value: a type that
    /// overrides it keeps to that.
    fn starting() -> Option<Self> {
        let boxed: Box<dyn Any> = (Self::TYPE_DESC.default_value?)();
        boxed.downcast::<Self>().ok().map(|value| *value)
    }

    /// A value made from `value` (of this type, of the type that carries its kind, or a
    /// `ChosenVariant` for an enumeration): what an optional value or a list creates its
    /// item from. By default, the starting value assigned from `value`; a scalar without a
    /// starting value makes itself from its carrier. A `ChosenVariant` gives `None` when its
    /// rank names no variant of `TYPE_DESC`, or one with fields; otherwise the starting
    /// value, then `select_variant`. A derived enumeration, and the enumerations of the
    /// foundation, make the variant without a starting value.
    fn from_reflected(value: &dyn Reflect) -> Option<Self> {
        if let Some(chosen) = value_as::<ChosenVariant>(value) {
            let without_fields = Self::TYPE_DESC
                .variants
                .get(chosen.rank)
                .is_some_and(|variant| variant.fields.is_empty());
            if !without_fields {
                return None;
            }
            let mut made = Self::starting()?;
            made.select_variant(chosen.rank).ok()?;
            return Some(made);
        }
        let mut made = Self::starting()?;
        made.set_from(value).ok()?;
        Some(made)
    }

    /// Why `value` makes no value of this type, once `from_reflected` gave `None`: the code a
    /// field of this type would answer. By default, the refusal of the `set_from` of the
    /// starting value; `None` without a starting value. A type without a starting value whose
    /// `set_from` answers a precise code (a word out of range, a text that is not a key) gives
    /// it here, so that a list or an optional value answers it too (`derive_support::made_from_or`).
    fn refusal_of(value: &dyn Reflect) -> Option<ReflectError> {
        Self::starting().and_then(|mut made| made.set_from(value).err())
    }
}

/// The descriptor of `T`, as a function: what `FieldDesc::kind` points to.
pub fn desc_of<T: Reflected>() -> &'static TypeDesc {
    T::TYPE_DESC
}

/// The starting value of `T` boxed, for `TypeDesc::default_value`.
pub fn boxed_default<T: Reflect + Default>() -> Box<dyn Reflect> {
    Box::new(T::default())
}

/// `value` as `T`, when it is one.
pub fn value_as<T: Reflect>(value: &dyn Reflect) -> Option<&T> {
    (value as &dyn Any).downcast_ref::<T>()
}

/// `value` as `T`, to write, when it is one.
pub fn value_as_mut<T: Reflect>(value: &mut dyn Reflect) -> Option<&mut T> {
    (value as &mut dyn Any).downcast_mut::<T>()
}

/// Assigns `source` to `target`, field by field, through the reflection: the `set_from` of a
/// composite that is not `Clone`. Both are of the same type (`TypeDesc::same_type`); a value
/// read and written whole, a container included, goes through its own `set_from`. An
/// enumeration takes the variant of `source` from `source` (`adopt_variant`).
pub fn copy_value(target: &mut dyn Reflect, source: &dyn Reflect) -> Result<(), ReflectError> {
    let desc = target.type_desc();
    if !desc.same_type(source.type_desc()) {
        return Err(ReflectError::TypeMismatch);
    }
    match desc.kind {
        TypeKind::Struct | TypeKind::Tuple => copy_fields(target, source, desc.fields.len()),
        TypeKind::Enum => {
            let rank = source.variant_rank().ok_or(ReflectError::TypeMismatch)?;
            if target.variant_rank() != Some(rank) {
                return target.adopt_variant(source);
            }
            let count = desc
                .variants
                .get(rank)
                .map_or(0, |variant| variant.fields.len());
            copy_fields(target, source, count)
        }
        TypeKind::Opaque => target.set_from(source),
    }
}

/// Whether the copy of `source` onto `onto`, of the same type, would be accepted
/// (`copy_value`), or, without `onto`, the making of a value from it
/// (`Reflected::from_reflected`): the error it would meet, nothing written. Allocates nothing,
/// but for a value whose fields cannot all be made anew: whether its starting value takes them
/// is then known by trying on one.
pub(crate) fn check_copy(
    source: &dyn Reflect,
    onto: Option<&dyn Reflect>,
) -> Result<(), ReflectError> {
    let desc = source.type_desc();
    let count = match desc.kind {
        TypeKind::Opaque => return source.check_copy(onto),
        TypeKind::Struct | TypeKind::Tuple => desc.fields.len(),
        TypeKind::Enum => current_variant(source)
            .ok_or(ReflectError::TypeMismatch)?
            .fields
            .len(),
    };
    // In place: field by field. The rank is none for a structure, on both sides.
    if let Some(target) = onto
        && target.variant_rank() == source.variant_rank()
    {
        return check_fields(source, Some(target), count);
    }
    // Made anew, or a variant that takes the place of another.
    if onto.is_none() && desc.default_value.is_none() {
        return Err(ReflectError::NoDefault);
    }
    if matches!(desc.kind, TypeKind::Enum) {
        source.check_copy(None)?;
    }
    // A field that can be made can be assigned over any other: nothing to try.
    match (check_fields(source, None, count), desc.default_value) {
        (Err(_), Some(make)) if onto.is_some() => make().adopt_variant(source),
        (Err(_), Some(make)) => copy_value(&mut *make(), source),
        (checked, _) => checked,
    }
}

/// Checks the copy of the first `count` fields of `source`, onto those of `onto` or made anew.
fn check_fields(
    source: &dyn Reflect,
    onto: Option<&dyn Reflect>,
    count: usize,
) -> Result<(), ReflectError> {
    for rank in 0..count {
        let from = source.field(rank).ok_or(ReflectError::NoSuchField)?;
        let to = match onto {
            Some(target) => Some(target.field(rank).ok_or(ReflectError::NoSuchField)?),
            None => None,
        };
        check_copy(from, to)?;
    }
    Ok(())
}

/// The bytes of memory `value` holds beyond its own size: the room of its texts and of its
/// lists, at every depth. The fields the reflection skips are not seen.
pub fn heap_bytes_of(value: &dyn Reflect) -> usize {
    let desc = value.type_desc();
    let count = match desc.kind {
        TypeKind::Opaque => {
            return value_as::<String>(value).map_or_else(|| value.heap_bytes(), String::capacity);
        }
        TypeKind::Struct | TypeKind::Tuple => desc.fields.len(),
        TypeKind::Enum => current_variant(value).map_or(0, |variant| variant.fields.len()),
    };
    (0..count)
        .filter_map(|rank| value.field(rank))
        .map(heap_bytes_of)
        .sum()
}

/// Copies the first `count` fields of `source` into `target`.
fn copy_fields(
    target: &mut dyn Reflect,
    source: &dyn Reflect,
    count: usize,
) -> Result<(), ReflectError> {
    for rank in 0..count {
        let from = source.field(rank).ok_or(ReflectError::NoSuchField)?;
        let to = target.field_mut(rank).ok_or(ReflectError::NoSuchField)?;
        copy_value(to, from)?;
    }
    Ok(())
}

/// The current variant of `value`, an enumeration: its descriptor, by `variant_rank`; none for
/// a value of another kind, or whose rank names no variant. The one reading of that variant
/// for a caller that does not need the rank as well (the fields of a value, the writing of
/// serde); the walk, `visit_composite`, reads the rank and the variant together.
pub fn current_variant(value: &dyn Reflect) -> Option<&'static VariantDesc> {
    value
        .variant_rank()
        .and_then(|rank| value.type_desc().variants.get(rank))
}

/// The fields of `value`: those of a structure or a tuple, those of the current variant of an
/// enumeration (`current_variant`); none for an opaque value.
pub fn fields_of(value: &dyn Reflect) -> &'static [FieldDesc] {
    let desc = value.type_desc();
    match desc.kind {
        TypeKind::Struct | TypeKind::Tuple => desc.fields,
        TypeKind::Enum => current_variant(value).map_or(&[][..], |variant| variant.fields),
        TypeKind::Opaque => &[],
    }
}

/// Walks a structure, a tuple or an enumeration: what their `visit` calls. A field of kind
/// `text_key` is given as a key of text, and a time code with the format its field names,
/// the items of a list or an optional value of them included.
pub fn visit_composite(value: &dyn Reflect, visitor: &mut dyn ValueVisitor) {
    let desc = value.type_desc();
    visitor.begin_composite(desc);
    let fields = match desc.kind {
        TypeKind::Enum => match value
            .variant_rank()
            .and_then(|rank| desc.variants.get(rank).map(|variant| (rank, variant)))
        {
            Some((rank, variant)) => {
                visitor.variant(variant, rank);
                variant.fields
            }
            None => &[],
        },
        _ => desc.fields,
    };
    for (rank, field) in fields.iter().enumerate() {
        if let Some(child) = value.field(rank) {
            visitor.field(field, rank);
            visit_field_value(value, fields, field, child, visitor);
        }
    }
    visitor.end_composite();
}

/// Whether a kind is a refinement the walk applies itself.
fn is_refinement(kind: ValueKind) -> bool {
    matches!(kind, ValueKind::TextKey | ValueKind::Timecode { .. })
}

/// Walks the value of one field, with the refinements its descriptor gives.
fn visit_field_value(
    owner: &dyn Reflect,
    fields: &'static [FieldDesc],
    field: &FieldDesc,
    child: &dyn Reflect,
    visitor: &mut dyn ValueVisitor,
) {
    let refinement = field.item_kind;
    if !is_refinement(refinement) {
        return child.visit(visitor);
    }
    let format = match refinement {
        ValueKind::Timecode { format } => timecode_format(owner, fields, format),
        _ => None,
    };
    visit_refined(refinement, format, child, visitor);
}

/// Walks a value under the refinement `kind`: through the lists and optional values that
/// hold it, down to its scalars.
fn visit_refined(
    kind: ValueKind,
    format: Option<TimecodeFormat>,
    value: &dyn Reflect,
    visitor: &mut dyn ValueVisitor,
) {
    match value.type_desc().value_kind {
        ValueKind::Optional => match value.field(0) {
            Some(inside) => visit_refined(kind, format, inside, visitor),
            None => visitor.none(),
        },
        ValueKind::List { .. } => {
            let count = value.item_count();
            visitor.begin_list(count);
            for index in 0..count {
                if let Some(item) = value.field(index) {
                    visit_refined(kind, format, item, visitor);
                }
            }
            visitor.end_list();
        }
        _ => visit_scalar_refined(kind, format, value, visitor),
    }
}

/// Walks a scalar under the refinement `kind`.
fn visit_scalar_refined(
    kind: ValueKind,
    format: Option<TimecodeFormat>,
    value: &dyn Reflect,
    visitor: &mut dyn ValueVisitor,
) {
    match kind {
        ValueKind::TextKey => match value_as::<String>(value) {
            Some(key) => visitor.text_key(key),
            None => value.visit(visitor),
        },
        ValueKind::Timecode { .. } => match value_as::<Timecode>(value) {
            Some(timecode) => visitor.timecode(*timecode, format),
            None => value.visit(visitor),
        },
        _ => value.visit(visitor),
    }
}

/// The format of a time code field of `owner`, from its source.
pub(crate) fn timecode_format(
    owner: &dyn Reflect,
    fields: &[FieldDesc],
    source: TimecodeFormatSource,
) -> Option<TimecodeFormat> {
    match source {
        TimecodeFormatSource::Unset => None,
        TimecodeFormatSource::Fixed(format) => Some(format),
        TimecodeFormatSource::Field(name) => field_rank(fields, name)
            .and_then(|rank| owner.field(rank))
            .and_then(value_as::<TimecodeFormat>)
            .copied(),
    }
}

/// Implements the reflection of a wrapper written by hand: a tuple structure of one field,
/// `Copy`, described as a tuple of its one field `"0"`, read and written as that field. For a
/// type the derivation does not reach (a type of the foundation, which does not see this
/// crate) or that is made from its field as well (an identity of the world): the one writing
/// of such a wrapper, for this crate and for the others.
///
/// - `name` and `version`: those of its descriptor;
/// - `starting`: `default`, its `Default`, shown by its descriptor and given unboxed by
///   `Reflected::starting`; or `none`, no starting value;
/// - `reads`: `itself`, made only from a value of its type; or `itself_or_field`, from a value
///   of its type or of the type of its field, which `set_from` takes as well.
///
/// The arms that start with `@` are the macro's own: the pieces a hand-written implementation
/// of this crate shares with it.
///
/// ```
/// #[derive(Clone, Copy, Debug, Default, PartialEq)]
/// struct Tally(u32);
///
/// t3dd_reflect::reflect_wrapper!(
///     Tally(u32),
///     name = "example.tally",
///     version = 1,
///     starting = default,
///     reads = itself_or_field,
/// );
///
/// use t3dd_reflect::{Reflect as _, Reflected as _};
/// let mut tally = Tally::starting().unwrap_or_default();
/// tally.set_from(&7_u32).ok();
/// assert_eq!(tally, Tally(7));
/// assert_eq!(Tally::TYPE_DESC.fields[0].name, "0");
/// ```
#[macro_export]
macro_rules! reflect_wrapper {
    (
        $ty:ident($inner:ty),
        name = $name:literal,
        version = $version:expr,
        starting = $starting:ident,
        reads = $reads:ident $(,)?
    ) => {
        impl $crate::Reflected for $ty {
            const VALUE_KIND: $crate::ValueKind = $crate::ValueKind::Composite;
            const TYPE_DESC: &'static $crate::TypeDesc = &$crate::TypeDesc::tuple(
                ::core::any::TypeId::of::<Self>(),
                $name,
                $version,
                &[$crate::FieldDesc::of::<$inner>("0")],
                $crate::reflect_wrapper!(@boxed $starting $ty),
            );

            $crate::reflect_wrapper!(@starting $starting);

            $crate::reflect_wrapper!(@reads $reads $inner);
        }

        impl $crate::Reflect for $ty {
            fn type_desc(&self) -> &'static $crate::TypeDesc {
                <Self as $crate::Reflected>::TYPE_DESC
            }

            fn field(&self, index: usize) -> ::core::option::Option<&dyn $crate::Reflect> {
                match index {
                    0 => ::core::option::Option::Some(&self.0),
                    _ => ::core::option::Option::None,
                }
            }

            fn field_mut(
                &mut self,
                index: usize,
            ) -> ::core::option::Option<&mut dyn $crate::Reflect> {
                match index {
                    0 => ::core::option::Option::Some(&mut self.0),
                    _ => ::core::option::Option::None,
                }
            }

            fn set_from(
                &mut self,
                other: &dyn $crate::Reflect,
            ) -> ::core::result::Result<(), $crate::ReflectError> {
                *self = <Self as $crate::Reflected>::from_reflected(other)
                    .ok_or($crate::ReflectError::TypeMismatch)?;
                ::core::result::Result::Ok(())
            }

            fn visit(&self, visitor: &mut dyn $crate::ValueVisitor) {
                $crate::visit_composite(self, visitor);
            }
        }
    };
    // The starting value the descriptor shows.
    (@boxed default $ty:ty) => {
        ::core::option::Option::Some($crate::boxed_default::<$ty>)
    };
    (@boxed none $ty:ty) => {
        ::core::option::Option::None
    };
    // The starting value unboxed: the `Default` of the type, without the box of the descriptor.
    (@starting default) => {
        fn starting() -> ::core::option::Option<Self> {
            ::core::option::Option::Some(<Self as ::core::default::Default>::default())
        }
    };
    (@starting none) => {};
    // A value made from another: of the type alone, or of the type of its field too.
    (@reads itself $($inner:ty)?) => {
        fn from_reflected(value: &dyn $crate::Reflect) -> ::core::option::Option<Self> {
            $crate::value_as::<Self>(value).copied()
        }
    };
    (@reads itself_or_field $inner:ty) => {
        fn from_reflected(value: &dyn $crate::Reflect) -> ::core::option::Option<Self> {
            $crate::value_as::<Self>(value)
                .copied()
                .or_else(|| $crate::value_as::<$inner>(value).copied().map(Self))
        }
    };
}
