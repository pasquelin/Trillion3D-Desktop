//! The trait every reflected type implements, in safe Rust: no offset of bytes, no pointer.
//! A field is reached by a `match` on its rank, as a person would write it, and a value is
//! assigned through a conversion to `dyn Any` and to its concrete type, checked.

use core::any::Any;

use t3dd_base::{Timecode, TimecodeFormat};

use crate::desc::{FieldDesc, TimecodeFormatSource, TypeDesc, TypeKind, ValueKind};
use crate::error::ReflectError;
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
/// Its `visit` calls the method of its kind.
pub trait Reflect: Any + Send + Sync {
    /// The description of the type.
    fn type_desc(&self) -> &'static TypeDesc;
    /// The field, item or value at `index`; `None` when there is none.
    fn field(&self, index: usize) -> Option<&dyn Reflect>;
    /// The same, to write.
    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect>;
    /// Assigns the value of `other`, of the same type or of the type that carries the kind;
    /// `TypeMismatch` otherwise. Allocates nothing for a scalar.
    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError>;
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
    /// The count of items of a list, or `0` or `1` for an optional value; `0` for any other
    /// type.
    fn item_count(&self) -> usize {
        0
    }
    /// Sets the count of items of a list, new items at their starting value; `0` or `1`
    /// for an optional value. `TypeMismatch` for any other type, `NoDefault` when an item
    /// to create has no starting value, `TooLong` past the count of an array.
    fn resize_items(&mut self, count: usize) -> Result<(), ReflectError> {
        let _ = count;
        Err(ReflectError::TypeMismatch)
    }
    /// Adds an item at the end of a list, made from `item` (a value of the item's type, or
    /// of the type that carries its kind): how a list of items without a starting value (a
    /// reference to an entity, a name, an identity) grows. `TypeMismatch` for any other type.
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
    /// The descriptor.
    const TYPE_DESC: &'static TypeDesc;

    /// A value made from `value` (of this type, or of the type that carries its kind): what
    /// an optional value or a list creates its item from. By default, the starting value
    /// assigned from `value`; a scalar without a starting value makes itself from its
    /// carrier.
    fn from_reflected(value: &dyn Reflect) -> Option<Self> {
        let mut made = default_of::<Self>()?;
        made.set_from(value).ok()?;
        Some(made)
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

/// The starting value of `T` from its descriptor, unboxed; `None` when it has none.
pub(crate) fn default_of<T: Reflected>() -> Option<T> {
    let boxed: Box<dyn Any> = (T::TYPE_DESC.default_value?)();
    boxed.downcast::<T>().ok().map(|value| *value)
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
/// read and written whole, a container included, goes through its own `set_from`.
pub fn copy_value(target: &mut dyn Reflect, source: &dyn Reflect) -> Result<(), ReflectError> {
    let desc = target.type_desc();
    if !desc.same_type(source.type_desc()) {
        return Err(ReflectError::TypeMismatch);
    }
    match desc.kind {
        TypeKind::Struct | TypeKind::Tuple => copy_fields(target, source, desc.fields.len()),
        TypeKind::Enum => {
            let rank = source.variant_rank().ok_or(ReflectError::TypeMismatch)?;
            target.select_variant(rank)?;
            let count = desc
                .variants
                .get(rank)
                .map_or(0, |variant| variant.fields.len());
            copy_fields(target, source, count)
        }
        TypeKind::Opaque => target.set_from(source),
    }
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

/// Walks a structure, a tuple or an enumeration: what their `visit` calls. A field of kind
/// `text_key` is given as a key of text, and a time code with the format its field names.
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

/// Walks the value of one field, with the refinements its descriptor gives.
fn visit_field_value(
    owner: &dyn Reflect,
    fields: &'static [FieldDesc],
    field: &FieldDesc,
    child: &dyn Reflect,
    visitor: &mut dyn ValueVisitor,
) {
    match field.value_kind {
        ValueKind::TextKey => match value_as::<String>(child) {
            Some(key) => visitor.text_key(key),
            None => child.visit(visitor),
        },
        ValueKind::Timecode { format } => match value_as::<Timecode>(child) {
            Some(timecode) => visitor.timecode(*timecode, timecode_format(owner, fields, format)),
            None => child.visit(visitor),
        },
        _ => child.visit(visitor),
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
        TimecodeFormatSource::Field(name) => crate::desc::field_rank(fields, name)
            .and_then(|rank| owner.field(rank))
            .and_then(value_as::<TimecodeFormat>)
            .copied(),
    }
}
