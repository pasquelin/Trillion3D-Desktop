//! The two containers a set of settings may hold (`docs/design/reglages.md` §3.3,
//! amendment 3): a list held in the very form the registry publishes, so that step 1c moves
//! it without conversion nor allocation; and a setting per key of a set known at the freeze.

use core::marker::PhantomData;

use t3dd_reflect::{
    FieldDesc, Reflect, ReflectError, Reflected, TypeDesc, ValueKind, ValueVisitor, boxed_default,
    value_as,
};

use crate::value::{KindMismatch, SettingType, SettingValue};

/// A list of settings of type `T`, bounded by the caps of the registry and by its
/// `length`. Its items are held as values, the form of a version: applying a changed list
/// to a world swaps two boxes.
pub struct SettingList<T> {
    items: Box<[SettingValue]>,
    item: PhantomData<fn() -> T>,
}

impl<T> SettingList<T> {
    /// An empty list.
    pub fn new() -> Self {
        Self {
            items: Box::default(),
            item: PhantomData,
        }
    }

    /// The count of items.
    pub fn len(&self) -> usize {
        self.items.len()
    }

    /// Whether the list holds no item.
    pub fn is_empty(&self) -> bool {
        self.items.is_empty()
    }

    /// The items, as values.
    pub fn values(&self) -> &[SettingValue] {
        &self.items
    }
}

impl<T: SettingType> SettingList<T> {
    /// The list of `items`.
    pub fn of(items: &[T]) -> Self {
        Self {
            items: items.iter().map(SettingType::to_value).collect(),
            item: PhantomData,
        }
    }

    /// The item at `at`, typed: a copy for a scalar.
    pub fn get(&self, at: usize) -> Option<T> {
        self.items.get(at).and_then(|item| T::from_value(item).ok())
    }

    /// The items, typed.
    pub fn iter(&self) -> impl Iterator<Item = T> + '_ {
        self.items
            .iter()
            .filter_map(|item| T::from_value(item).ok())
    }
}

impl<T> Default for SettingList<T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<T> Clone for SettingList<T> {
    fn clone(&self) -> Self {
        Self {
            items: self.items.clone(),
            item: PhantomData,
        }
    }
}

impl<T> PartialEq for SettingList<T> {
    fn eq(&self, other: &Self) -> bool {
        self.items == other.items
    }
}

impl<T> core::fmt::Debug for SettingList<T> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_list().entries(self.items.iter()).finish()
    }
}

impl<T: SettingType> SettingType for SettingList<T> {
    fn to_value(&self) -> SettingValue {
        SettingValue::List(self.items.clone())
    }

    fn from_value(value: &SettingValue) -> Result<Self, KindMismatch> {
        let SettingValue::List(items) = value else {
            return Err(KindMismatch);
        };
        // Each item in the canonical form of `T` (`120` for a rate is `120/1`).
        let items = items
            .iter()
            .map(|item| T::from_value(item).map(|typed| typed.to_value()))
            .collect::<Result<_, _>>()?;
        Ok(Self {
            items,
            item: PhantomData,
        })
    }

    fn fits(value: &SettingValue) -> bool {
        matches!(value, SettingValue::List(items) if items.iter().all(T::fits))
    }

    /// Takes the box of the list: nothing is converted, copied nor freed.
    fn take_value(value: &mut SettingValue) -> Result<Self, KindMismatch> {
        if !Self::fits(value) {
            return Err(KindMismatch);
        }
        let SettingValue::List(items) = value else {
            return Err(KindMismatch);
        };
        Ok(Self {
            items: core::mem::take(items),
            item: PhantomData,
        })
    }

    fn into_value(self) -> SettingValue {
        SettingValue::List(self.items)
    }

    /// Swaps the two boxes: no conversion, no allocation, whatever the length.
    fn swap_value(&mut self, value: &mut SettingValue) -> Result<(), KindMismatch> {
        if !Self::fits(value) {
            return Err(KindMismatch);
        }
        let SettingValue::List(items) = value else {
            return Err(KindMismatch);
        };
        core::mem::swap(&mut self.items, items);
        Ok(())
    }
}

impl<T: SettingType + Reflected> Reflected for SettingList<T> {
    const VALUE_KIND: ValueKind = ValueKind::List { fixed: None };
    const ITEM_KIND: ValueKind = T::ITEM_KIND;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::container(
        "setting.list",
        ValueKind::List { fixed: None },
        &[FieldDesc::of::<T>("item")],
        Some(boxed_default::<SettingList<T>>),
    );

    fn starting() -> Option<Self> {
        Some(Self::new())
    }
}

impl<T: SettingType + Reflected> Reflect for SettingList<T> {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    /// The items are held as values, not as `T`: none is reached by reference. The walk
    /// gives them (`visit`), and the reader adds them (`push_item`).
    fn field(&self, _index: usize) -> Option<&dyn Reflect> {
        None
    }

    fn field_mut(&mut self, _index: usize) -> Option<&mut dyn Reflect> {
        None
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        let other = value_as::<Self>(other).ok_or(ReflectError::TypeMismatch)?;
        self.items.clone_from(&other.items);
        Ok(())
    }

    /// Walks each item as its type: off the frame (a check, a file), never at step 1c.
    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visitor.begin_list(self.items.len());
        for typed in self.iter() {
            typed.visit(visitor);
        }
        visitor.end_list();
    }

    fn item_count(&self) -> usize {
        self.items.len()
    }

    /// Only shortens: an item is made from a value read, never from nothing.
    fn resize_items(&mut self, count: usize) -> Result<(), ReflectError> {
        if count > self.items.len() {
            return Err(ReflectError::NoDefault);
        }
        let mut items = core::mem::take(&mut self.items).into_vec();
        items.truncate(count);
        self.items = items.into_boxed_slice();
        Ok(())
    }

    /// Grows the box by the one place the item takes: one reallocation, never a second to
    /// shrink it back. Off the frame: a reading, never step 1c.
    fn push_item(&mut self, item: &dyn Reflect) -> Result<(), ReflectError> {
        let typed = T::from_reflected(item).ok_or(ReflectError::TypeMismatch)?;
        let mut items = core::mem::take(&mut self.items).into_vec();
        items.reserve_exact(1);
        items.push(typed.to_value());
        self.items = items.into_boxed_slice();
        Ok(())
    }
}

/// A setting per key of a set known at the freeze (`journal.level.<channel>`): one value per
/// key, indexed by the rank of the key, read as a slice. A key that has no value yet reads
/// the default of the declaration. The freeze writes every key, which sizes the slice once;
/// after it, a write of a key is in place and allocates nothing.
#[derive(Clone, PartialEq, Debug)]
pub struct KeyedSetting<T> {
    default: T,
    values: Box<[T]>,
}

impl<T: Clone> KeyedSetting<T> {
    /// A setting whose every key starts at `default`.
    pub fn new(default: T) -> Self {
        Self {
            default,
            values: Box::default(),
        }
    }

    /// The value of the key of rank `key`; the default for a key never written.
    pub fn get(&self, key: usize) -> &T {
        self.values.get(key).unwrap_or(&self.default)
    }

    /// The values, by rank of key.
    pub fn as_slice(&self) -> &[T] {
        &self.values
    }

    /// The default of the declaration: that of every key whose module gives it none. A key
    /// may get its own at the freeze (`SettingsBuilder::declare_keys`); read a key by `get`.
    pub fn default_value(&self) -> &T {
        &self.default
    }
}

impl<T: Clone + SettingType> KeyedSetting<T> {
    /// The value of the key of rank `key`, as a value.
    pub fn read(&self, key: usize) -> SettingValue {
        self.get(key).to_value()
    }

    /// Writes the key of rank `key`; the keys before it, never written, take the default.
    /// Past the slice (only before the freeze sized it), the slice grows to the key.
    pub fn write(&mut self, key: usize, value: &SettingValue) -> Result<(), KindMismatch> {
        let fresh = T::from_value(value)?;
        if key >= self.values.len() {
            let mut values = core::mem::take(&mut self.values).into_vec();
            values.resize(key + 1, self.default.clone());
            self.values = values.into_boxed_slice();
        }
        if let Some(held) = self.values.get_mut(key) {
            *held = fresh;
        }
        Ok(())
    }
}

impl<T: Reflected + Clone> Reflected for KeyedSetting<T> {
    const VALUE_KIND: ValueKind = ValueKind::List { fixed: None };
    const ITEM_KIND: ValueKind = T::ITEM_KIND;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::container(
        "setting.keyed",
        ValueKind::List { fixed: None },
        &[FieldDesc::of::<T>("item")],
        None,
    );
}

impl<T: Reflected + Clone> Reflect for KeyedSetting<T> {
    fn type_desc(&self) -> &'static TypeDesc {
        Self::TYPE_DESC
    }

    fn field(&self, index: usize) -> Option<&dyn Reflect> {
        self.values.get(index).map(|value| value as &dyn Reflect)
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        self.values
            .get_mut(index)
            .map(|value| value as &mut dyn Reflect)
    }

    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        let other = value_as::<Self>(other).ok_or(ReflectError::TypeMismatch)?;
        self.clone_from(other);
        Ok(())
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        visitor.begin_list(self.values.len());
        for value in &self.values {
            value.visit(visitor);
        }
        visitor.end_list();
    }

    fn item_count(&self) -> usize {
        self.values.len()
    }

    fn resize_items(&mut self, count: usize) -> Result<(), ReflectError> {
        let mut values = core::mem::take(&mut self.values).into_vec();
        values.resize(count, self.default.clone());
        self.values = values.into_boxed_slice();
        Ok(())
    }

    /// Grows the box by the one place the value takes: one reallocation, never a second to
    /// shrink it back.
    fn push_item(&mut self, item: &dyn Reflect) -> Result<(), ReflectError> {
        let made = T::from_reflected(item).ok_or(ReflectError::TypeMismatch)?;
        let mut values = core::mem::take(&mut self.values).into_vec();
        values.reserve_exact(1);
        values.push(made);
        self.values = values.into_boxed_slice();
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_swaps_its_box() {
        let mut list = SettingList::<u32>::of(&[1, 2]);
        let mut value = SettingValue::List(Box::new([SettingValue::Unsigned(7)]));
        assert_eq!(list.swap_value(&mut value), Ok(()));
        assert_eq!(list.iter().collect::<Vec<_>>(), [7]);
        assert_eq!(
            value,
            SettingValue::List(Box::new([
                SettingValue::Unsigned(1),
                SettingValue::Unsigned(2)
            ]))
        );
        let mut wrong = SettingValue::List(Box::new([SettingValue::Text("x".into())]));
        assert_eq!(list.swap_value(&mut wrong), Err(KindMismatch));
        assert_eq!(list.get(0), Some(7));
        assert_eq!(
            list.to_value(),
            SettingValue::List(Box::new([SettingValue::Unsigned(7)]))
        );
    }

    /// Step 1c moves `value` into `field`, and neither allocates nor frees, counted.
    fn swaps_without_allocation<T: SettingType>(mut field: T, mut value: SettingValue) {
        let mut moved = Ok(());
        let counted = allocation_counter::measure(|| {
            moved = field.swap_value(&mut value);
        });
        let frees = i64::try_from(counted.count_total).unwrap_or(i64::MAX) - counted.count_current;
        let count = (counted.count_total, frees);
        assert_eq!(moved, Ok(()));
        assert_eq!(count, (0, 0), "allocations, frees");
    }

    #[test]
    fn optional_and_named_values_swap_without_allocation() {
        swaps_without_allocation(Some(String::from("old")), SettingValue::Text("new".into()));
        // From empty to present, and back.
        swaps_without_allocation(None::<String>, SettingValue::Text("new".into()));
        swaps_without_allocation(Some(String::from("old")), SettingValue::Empty);
        swaps_without_allocation(
            None::<SettingList<u32>>,
            SettingValue::List(Box::new([SettingValue::Unsigned(3)])),
        );
        swaps_without_allocation(
            Some(SettingList::<u32>::of(&[1, 2])),
            SettingValue::List(Box::new([SettingValue::Unsigned(3)])),
        );
        let named = |text: &str| match t3dd_base::NameKey::new(text) {
            Ok(key) => t3dd_base::ColorSpace::Named(key),
            Err(error) => panic!("{text} is a key: {error:?}"),
        };
        // A color space a project names is a key kept in place: alone, optional (present to
        // empty, empty to present, present to present) or in a list, it swaps without heap.
        let stage = || named("stage").to_value();
        swaps_without_allocation(named("studio"), stage());
        swaps_without_allocation(None::<t3dd_base::ColorSpace>, stage());
        swaps_without_allocation(Some(named("studio")), stage());
        swaps_without_allocation(Some(named("studio")), SettingValue::Empty);
        let spaces = SettingList::of(&[named("studio"), t3dd_base::ColorSpace::KNOWN[0]]);
        swaps_without_allocation(spaces, SettingValue::List(Box::new([stage()])));
        // Swapped twice, a field comes back: what a check of a value relies on.
        let mut optional = None::<t3dd_base::ColorSpace>;
        let mut value = stage();
        assert_eq!(optional.swap_value(&mut value), Ok(()));
        assert_eq!(
            (optional, &value),
            (Some(named("stage")), &SettingValue::Empty)
        );
        assert_eq!(optional.swap_value(&mut value), Ok(()));
        assert_eq!((optional, &value), (None, &stage()));
        // A text is no color space.
        let mut space = named("studio");
        assert_eq!(
            space.swap_value(&mut SettingValue::Text("stage".into())),
            Err(KindMismatch)
        );
    }

    /// The allocations `push` makes, counted: a reallocation counts as one.
    fn allocations_of(push: impl FnOnce() -> Result<(), ReflectError>) -> u64 {
        let mut pushed = Ok(());
        let counted = allocation_counter::measure(|| pushed = push());
        assert_eq!(pushed, Ok(()));
        counted.count_total
    }

    #[test]
    fn a_list_read_grows_by_one_allocation_per_item() {
        // The box grows by the one place of the item; it is never shrunk back.
        let mut list = SettingList::<u32>::of(&[1, 2, 3]);
        assert_eq!(allocations_of(|| list.push_item(&7_u32)), 1);
        assert_eq!(list.iter().collect::<Vec<_>>(), [1, 2, 3, 7]);
        let mut empty = SettingList::<u32>::new();
        assert_eq!(allocations_of(|| empty.push_item(&7_u32)), 1);
        let mut keyed = KeyedSetting::new(0_u32);
        assert_eq!(keyed.write(2, &SettingValue::Unsigned(9)), Ok(()));
        assert_eq!(allocations_of(|| keyed.push_item(&5_u32)), 1);
        assert_eq!(keyed.as_slice(), [0, 0, 9, 5]);
    }

    #[test]
    fn a_keyed_setting_reads_its_default_until_written() {
        let mut keyed = KeyedSetting::new(3_u8);
        assert_eq!(keyed.read(4), SettingValue::Unsigned(3));
        assert_eq!(keyed.write(2, &SettingValue::Unsigned(9)), Ok(()));
        assert_eq!(keyed.as_slice(), [3, 3, 9]);
        assert_eq!(keyed.write(0, &SettingValue::Float(1.0)), Err(KindMismatch));
        assert_eq!(*keyed.get(2), 9);
    }
}
