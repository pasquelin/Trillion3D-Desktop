//! Optional values, lists and arrays of any reflected item. Their item is described by the
//! one field of their descriptor; their starting items come from the item type itself
//! (`Reflected::starting`), unboxed.

use super::resize_fixed;
use crate::derive_support::made_from_or;
use crate::desc::{FieldDesc, TypeDesc, ValueKind, copies_freely, holds_no_heap};
use crate::error::ReflectError;
use crate::reflect::{Reflect, Reflected, boxed_default, check_copy, heap_bytes_of, value_as};
use crate::visit::ValueVisitor;

/// Checks the copy of each of `theirs` onto the item of `mine` at its place, or its making past
/// the end of `mine`. Costs nothing for items whose copy is never refused. An item of a type
/// without a starting value is made to know it: only its type says what it is made from
/// (`Reflected::from_reflected`).
fn check_items<T: Reflected>(theirs: &[T], mine: &[T]) -> Result<(), ReflectError> {
    for (at, item) in theirs.iter().enumerate() {
        match mine.get(at) {
            Some(_) if const { copies_freely(T::TYPE_DESC) } => {}
            None if T::TYPE_DESC.default_value.is_none() => {
                T::from_reflected(item).ok_or(ReflectError::NoDefault)?;
            }
            target => check_copy(item, target.map(|target| target as &dyn Reflect))?,
        }
    }
    Ok(())
}

/// The bytes the items of a list hold beyond their own size.
fn items_heap_bytes<T: Reflected>(items: &[T]) -> usize {
    if const { holds_no_heap(T::TYPE_DESC) } {
        return 0;
    }
    items.iter().map(|item| heap_bytes_of(item)).sum()
}

impl<T: Reflected> Reflected for Option<T> {
    const VALUE_KIND: ValueKind = ValueKind::Optional;
    const ITEM_KIND: ValueKind = T::ITEM_KIND;
    const NUMBER_KIND: ValueKind = T::NUMBER_KIND;
    const HELD_KIND: ValueKind = T::HELD_KIND;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::container(
        core::any::TypeId::of::<Self>(),
        "std.option",
        ValueKind::Optional,
        &[FieldDesc::of::<T>("value")],
        Some(boxed_default::<Option<T>>),
    );

    fn starting() -> Option<Self> {
        Some(None)
    }
}

impl<T: Reflected> Reflect for Option<T> {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        match (index, self) {
            (0, Some(value)) => Some(value),
            _ => None,
        }
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        match (index, self) {
            (0, Some(value)) => Some(value),
            _ => None,
        }
    }

    /// From an optional value of the same type, or from a value for the inside (of its
    /// type, or of the type that carries its kind), which fills an empty one. Refused, it is
    /// left as it was: a value copied in place is checked whole first.
    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        let (inside, missing) = match value_as::<Self>(other) {
            Some(None) => {
                *self = None;
                return Ok(());
            }
            Some(Some(inside)) => (inside as &dyn Reflect, ReflectError::NoDefault),
            None => (other, ReflectError::TypeMismatch),
        };
        match self {
            Some(value) => {
                if !const { copies_freely(T::TYPE_DESC) }
                    && let Some(theirs) = value_as::<T>(inside)
                {
                    check_copy(theirs, Some(&*value))?;
                }
                value.set_from(inside)
            }
            None => {
                *self = Some(made_from_or(inside, missing)?);
                Ok(())
            }
        }
    }

    fn check_copy(&self, onto: Option<&dyn Reflect>) -> Result<(), ReflectError> {
        let mine = onto.and_then(value_as::<Self>);
        check_items(self.as_slice(), mine.map_or(&[], |mine| mine.as_slice()))
    }

    fn heap_bytes(&self) -> usize {
        items_heap_bytes(self.as_slice())
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        match self {
            Some(value) => value.visit(visitor),
            None => visitor.none(),
        }
    }

    fn item_count(&self) -> usize {
        usize::from(self.is_some())
    }

    fn resize_items(&mut self, count: usize) -> Result<(), ReflectError> {
        match (count, self.is_some()) {
            (0, _) => *self = None,
            (1, true) => {}
            (1, false) => *self = Some(T::starting().ok_or(ReflectError::NoDefault)?),
            _ => return Err(ReflectError::TooLong),
        }
        Ok(())
    }
}

impl<T: Reflected> Reflected for Vec<T> {
    const VALUE_KIND: ValueKind = ValueKind::List { fixed: None };
    const ITEM_KIND: ValueKind = T::ITEM_KIND;
    const NUMBER_KIND: ValueKind = T::NUMBER_KIND;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::container(
        core::any::TypeId::of::<Self>(),
        "std.list",
        ValueKind::List { fixed: None },
        &[FieldDesc::of::<T>("item")],
        Some(boxed_default::<Vec<T>>),
    );

    fn starting() -> Option<Self> {
        Some(Vec::new())
    }
}

impl<T: Reflected> Reflect for Vec<T> {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        self.get(index).map(|item| item as &dyn Reflect)
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        self.get_mut(index).map(|item| item as &mut dyn Reflect)
    }

    /// From a list of the same type, all or nothing: the copy of each item both have is
    /// checked first, then the items past the length of this one are made, at its end, cut off
    /// again when one cannot be; then the list is cut to the length of `other`, and the items
    /// both have are assigned in place, their buffers kept. A list of items without a starting
    /// value copies as long as it does not grow.
    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        let other = value_as::<Self>(other).ok_or(ReflectError::TypeMismatch)?;
        let kept = self.len().min(other.len());
        if !const { copies_freely(T::TYPE_DESC) } {
            check_items(&other[..kept], self)?;
        }
        if let Some(added) = other.get(self.len()..) {
            self.reserve(added.len());
            for theirs in added {
                let Some(made) = T::from_reflected(theirs) else {
                    self.truncate(kept);
                    return Err(ReflectError::NoDefault);
                };
                self.push(made);
            }
        }
        self.truncate(other.len());
        for (mine, theirs) in self.iter_mut().zip(other).take(kept) {
            mine.set_from(theirs)?;
        }
        Ok(())
    }

    fn check_copy(&self, onto: Option<&dyn Reflect>) -> Result<(), ReflectError> {
        let mine = onto.and_then(value_as::<Self>);
        check_items(self.as_slice(), mine.map_or(&[], |mine| mine.as_slice()))
    }

    fn heap_bytes(&self) -> usize {
        self.capacity() * size_of::<T>() + items_heap_bytes(self)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visitor.begin_list(self.len());
        for item in self {
            item.visit(visitor);
        }
        visitor.end_list();
    }

    fn item_count(&self) -> usize {
        self.len()
    }

    fn resize_items(&mut self, count: usize) -> Result<(), ReflectError> {
        if count <= self.len() {
            self.truncate(count);
            return Ok(());
        }
        self.reserve(count - self.len());
        while self.len() < count {
            self.push(T::starting().ok_or(ReflectError::NoDefault)?);
        }
        Ok(())
    }

    fn push_item(&mut self, item: &dyn Reflect) -> Result<(), ReflectError> {
        self.push(made_from_or(item, ReflectError::TypeMismatch)?);
        Ok(())
    }
}

/// The starting value of an array: each item at its own.
fn array_default<T: Reflected + Default, const N: usize>() -> Box<dyn Reflect> {
    Box::new(core::array::from_fn::<T, N, _>(|_| T::default()))
}

impl<T: Reflected + Default, const N: usize> Reflected for [T; N] {
    const VALUE_KIND: ValueKind = ValueKind::List {
        // The count of an array, saturated at `u32::MAX`, a count no array of the engine reaches.
        fixed: Some(t3dd_base::saturated_u32(N)),
    };
    const ITEM_KIND: ValueKind = T::ITEM_KIND;
    const NUMBER_KIND: ValueKind = T::NUMBER_KIND;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::container(
        core::any::TypeId::of::<Self>(),
        "std.array",
        Self::VALUE_KIND,
        &[FieldDesc::of::<T>("item")],
        Some(array_default::<T, N>),
    );

    fn starting() -> Option<Self> {
        Some(core::array::from_fn(|_| T::default()))
    }
}

impl<T: Reflected + Default, const N: usize> Reflect for [T; N] {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        self.get(index).map(|item| item as &dyn Reflect)
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        self.get_mut(index).map(|item| item as &mut dyn Reflect)
    }

    /// From an array of the same type, all or nothing: the copy of every item is checked
    /// first, then each is assigned in place, its buffers kept.
    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        let other = value_as::<Self>(other).ok_or(ReflectError::TypeMismatch)?;
        check_items(other, self)?;
        for (mine, theirs) in self.iter_mut().zip(other) {
            mine.set_from(theirs)?;
        }
        Ok(())
    }

    fn check_copy(&self, onto: Option<&dyn Reflect>) -> Result<(), ReflectError> {
        let mine = onto.and_then(value_as::<Self>);
        check_items(self.as_slice(), mine.map_or(&[], |mine| mine.as_slice()))
    }

    fn heap_bytes(&self) -> usize {
        items_heap_bytes(self)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visitor.begin_list(N);
        for item in self {
            item.visit(visitor);
        }
        visitor.end_list();
    }

    fn item_count(&self) -> usize {
        N
    }

    fn resize_items(&mut self, count: usize) -> Result<(), ReflectError> {
        resize_fixed(count, N)
    }
}
