//! The two containers a set of settings may hold (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/165-reglages-architecture.md` §3.3,
//! `001-socle-du-moteur-et-reglages/178-reglages-decision-003-validation.md`): a list held in the very form the registry publishes, so that step 1c moves
//! it without conversion nor allocation; and a setting per key of a set known at the freeze.

use core::marker::PhantomData;

use t3dd_reflect::{
    FieldDesc, Reflect, ReflectError, Reflected, TypeDesc, ValueKind, ValueVisitor, boxed_default,
    heap_bytes_of, value_as,
};

use crate::value::{KindMismatch, SettingType, SettingValue};

/// A list of settings of type `T`, bounded by the caps of the registry and by its
/// `length`. Its items are held as values, the form of a version, in a `Vec` whose room is
/// exactly its length outside a reading: applying a changed list to a world swaps the box of
/// the version with that `Vec`, without conversion, allocation nor free. Only a list being
/// read grows by `push_item`, doubling its room, so that reading a list is linear; it leaves
/// the reading by `to_value`, an exact copy.
pub struct SettingList<T> {
    items: Vec<SettingValue>,
    item: PhantomData<fn() -> T>,
}

impl<T> SettingList<T> {
    /// An empty list.
    pub fn new() -> Self {
        Self {
            items: Vec::new(),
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

impl SettingList<String> {
    /// The texts of the list, in their order.
    pub fn texts(&self) -> Vec<&str> {
        self.items
            .iter()
            .filter_map(|value| match value {
                SettingValue::Text(text) => Some(&**text),
                _ => None,
            })
            .collect()
    }
}

impl<T: SettingType> SettingList<T> {
    /// The list of `items`, its room exactly their count.
    pub fn of(items: &[T]) -> Self {
        let mut values = Vec::with_capacity(items.len());
        values.extend(items.iter().map(SettingType::to_value));
        Self {
            items: values,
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
    /// An exact copy: its room is its length, whatever the room of the list copied.
    fn clone(&self) -> Self {
        Self {
            items: self.items.as_slice().to_vec(),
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
    /// An exact copy of the items, once: how a list being read leaves the reading.
    fn to_value(&self) -> SettingValue {
        SettingValue::List(self.items.as_slice().into())
    }

    /// The list of `value`, its room exactly its length.
    fn from_value(value: &SettingValue) -> Result<Self, KindMismatch> {
        let SettingValue::List(items) = value else {
            return Err(KindMismatch);
        };
        // Each item in the canonical form of `T` (`120` for a rate is `120/1`).
        let mut values = Vec::with_capacity(items.len());
        for item in items {
            values.push(T::from_value(item)?.to_value());
        }
        Ok(Self {
            items: values,
            item: PhantomData,
        })
    }

    fn fits(value: &SettingValue) -> bool {
        matches!(value, SettingValue::List(items) if items.iter().all(T::fits))
    }

    /// Takes the box of the list, which becomes the exact `Vec` of the field: nothing is
    /// converted, copied nor freed.
    fn take_value(value: &mut SettingValue) -> Result<Self, KindMismatch> {
        if !Self::fits(value) {
            return Err(KindMismatch);
        }
        let SettingValue::List(items) = value else {
            return Err(KindMismatch);
        };
        Ok(Self {
            items: core::mem::take(items).into_vec(),
            item: PhantomData,
        })
    }

    fn into_value(self) -> SettingValue {
        SettingValue::List(self.items.into_boxed_slice())
    }

    /// The box of the version becomes the `Vec` of the field, and the former `Vec`, exact,
    /// becomes a box: no conversion, no allocation, no free, whatever the length.
    fn swap_value(&mut self, value: &mut SettingValue) -> Result<(), KindMismatch> {
        if !Self::fits(value) {
            return Err(KindMismatch);
        }
        let SettingValue::List(items) = value else {
            return Err(KindMismatch);
        };
        let fresh = core::mem::take(items).into_vec();
        *items = core::mem::replace(&mut self.items, fresh).into_boxed_slice();
        Ok(())
    }
}

impl<T: SettingType + Reflected> Reflected for SettingList<T> {
    const VALUE_KIND: ValueKind = ValueKind::List { fixed: None };
    const ITEM_KIND: ValueKind = T::ITEM_KIND;
    const TYPE_DESC: &'static TypeDesc = &TypeDesc::container(
        core::any::TypeId::of::<Self>(),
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

    /// An exact copy of `other`: never the room the field held before, nor that of `other`.
    /// Into the room the field holds when it is enough, then brought to the length (no
    /// allocation when the room is exactly that); into one room of the length otherwise.
    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        let other = value_as::<Self>(other).ok_or(ReflectError::TypeMismatch)?;
        if self.items.capacity() < other.items.len() {
            self.items = other.items.as_slice().to_vec();
        } else {
            self.items.clone_from(&other.items);
            self.items.shrink_to_fit();
        }
        Ok(())
    }

    /// The room of the items, and their texts and lists.
    fn heap_bytes(&self) -> usize {
        self.items.capacity() * size_of::<SettingValue>()
            + self
                .items
                .iter()
                .map(SettingValue::heap_bytes)
                .sum::<usize>()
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

    /// Only shortens: an item is made from a value read, never from nothing. The room stays,
    /// for the items a reading adds next.
    fn resize_items(&mut self, count: usize) -> Result<(), ReflectError> {
        if count > self.items.len() {
            return Err(ReflectError::NoDefault);
        }
        self.items.truncate(count);
        Ok(())
    }

    /// Adds the item, the room doubling when full: reading a list costs at most twice its
    /// items in moves, and of the order of log₂ n allocations. Off the frame: a reading,
    /// never step 1c.
    fn push_item(&mut self, item: &dyn Reflect) -> Result<(), ReflectError> {
        let typed: T =
            t3dd_reflect::derive_support::made_from_or(item, ReflectError::TypeMismatch)?;
        self.items.push(typed.to_value());
        Ok(())
    }
}

/// The two parts of the name template of a setting per key around its `*`
/// (`"module.*.initial_state"` gives `("module.", ".initial_state")`): the name of the setting
/// of one key is the first part, the key, then the second. Constant, so that a caller builds the
/// name of a key from the `<FIELD>_NAME` of the declaration, never from a copy of its text
/// (`001-socle-du-moteur-et-reglages/241-reglages-decision-061-zero-doublon-tout-verifier-sans-exception.md`).
///
/// # Panics
///
/// When `template` holds no `*`: at compile time for a constant template.
pub const fn key_template_parts(template: &str) -> (&str, &str) {
    let bytes = template.as_bytes();
    let mut at = 0;
    while at < bytes.len() {
        if bytes[at] == b'*' {
            let (head, star_and_tail) = template.split_at(at);
            let (_, tail) = star_and_tail.split_at(1);
            return (head, tail);
        }
        at += 1;
    }
    panic!("the name template of a setting per key holds its `*`")
}

/// A setting per key of a set known at the freeze (`journal.level.<channel>`): one value per
/// key, indexed by the rank of the key, read as a slice. A key that has no value yet reads
/// the default of the declaration. The freeze writes every key, which sizes the slice once;
/// after it, a write of a key is in place and allocates nothing. A reading adds values by
/// `push_item`, the room doubling when full: linear.
#[derive(Clone, PartialEq, Debug)]
pub struct KeyedSetting<T> {
    default: T,
    values: Vec<T>,
}

impl<T: Clone> KeyedSetting<T> {
    /// A setting whose every key starts at `default`.
    pub fn new(default: T) -> Self {
        Self {
            default,
            values: Vec::new(),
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
            self.values.resize(key + 1, self.default.clone());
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
        core::any::TypeId::of::<Self>(),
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
        self.values.field(index)
    }

    fn field_mut(&mut self, index: usize) -> Option<&mut dyn Reflect> {
        self.values.field_mut(index)
    }

    /// An exact copy of `other`, field by field into the room the setting holds: no
    /// allocation while the keys of `other` fit in it. The room already held is kept, unlike
    /// `SettingList::set_from`, which never keeps it. A setting per key is never swapped with
    /// the box of a version (it is written key by key), and its keys are fixed at the freeze:
    /// keeping its room never leaves room to spare.
    fn set_from(&mut self, other: &dyn Reflect) -> Result<(), ReflectError> {
        let other = value_as::<Self>(other).ok_or(ReflectError::TypeMismatch)?;
        self.default.clone_from(&other.default);
        self.values.clone_from(&other.values);
        Ok(())
    }

    /// Those of the values, and of the default.
    fn heap_bytes(&self) -> usize {
        self.values.heap_bytes() + heap_bytes_of(&self.default)
    }

    fn visit(&self, visitor: &mut dyn ValueVisitor) {
        self.values.visit(visitor);
    }

    fn item_count(&self) -> usize {
        self.values.len()
    }

    fn resize_items(&mut self, count: usize) -> Result<(), ReflectError> {
        self.values.resize(count, self.default.clone());
        Ok(())
    }

    /// Adds the value, the room doubling when full: reading the values costs at most twice
    /// their count in moves.
    fn push_item(&mut self, item: &dyn Reflect) -> Result<(), ReflectError> {
        self.values.push_item(item)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The parts around the `*` of a template, its key in the middle or last; the name of a key
    /// is the parts joined around it.
    #[test]
    fn a_template_parts_around_its_key() {
        const MIDDLE: (&str, &str) = key_template_parts("module.*.initial_state");
        assert_eq!(MIDDLE, ("module.", ".initial_state"));
        assert_eq!(
            key_template_parts("journal.level.*"),
            ("journal.level.", "")
        );
    }

    #[test]
    fn a_container_counts_the_memory_it_holds() {
        let item = size_of::<SettingValue>();
        let texts = SettingList::of(&[String::from("abc"), String::from("de")]);
        assert_eq!(heap_bytes_of(&texts), 2 * item + 5);
        assert_eq!(heap_bytes_of(&SettingList::<u32>::new()), 0);
        let mut keyed = KeyedSetting::new(SettingList::of(&[7_u32]));
        assert_eq!(heap_bytes_of(&keyed), item);
        assert_eq!(keyed.resize_items(1), Ok(()));
        // The list of the key, its header in the room of the values, and that of the default.
        assert_eq!(
            heap_bytes_of(&keyed),
            2 * item + keyed.values.capacity() * size_of::<SettingList<u32>>()
        );
    }

    #[test]
    #[should_panic(expected = "holds its `*`")]
    fn a_template_without_its_key_is_refused() {
        let _ = key_template_parts("journal.level");
    }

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
        let frees = crate::test_support::frees_counted(counted.count_total, counted.count_current);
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
        let named =
            |text: &str| t3dd_base::ColorSpace::Named(t3dd_base::test_support::name_key(text));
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
    fn allocations_of_push(push: impl FnOnce() -> Result<(), ReflectError>) -> u64 {
        let mut pushed = Ok(());
        let counted = t3dd_base::test_support::allocations_of!(|| pushed = push());
        assert_eq!(pushed, Ok(()));
        counted
    }

    /// The items a long reading adds: no heap of their own, so that only the room of the list
    /// is counted.
    const LONG_READING: u32 = 65_536;

    /// The allocations that adding `LONG_READING` items may make: the room doubling, from
    /// nothing, with one more for its first room.
    fn linear_allocations() -> u64 {
        u64::from(LONG_READING.ilog2() + 2)
    }

    #[test]
    fn a_long_setting_list_is_read_in_linear_work() {
        let mut list = SettingList::<u32>::new();
        let allocations =
            allocations_of_push(|| (0..LONG_READING).try_for_each(|item| list.push_item(&item)));
        assert!(
            allocations <= linear_allocations(),
            "{allocations} allocations for {LONG_READING} items"
        );
        assert_eq!(list.len(), LONG_READING as usize);
        assert_eq!(list.get(LONG_READING as usize - 1), Some(LONG_READING - 1));
    }

    #[test]
    fn a_keyed_setting_grows_in_linear_work() {
        let mut keyed = KeyedSetting::new(0_u32);
        assert_eq!(keyed.write(2, &SettingValue::Unsigned(9)), Ok(()));
        let allocations =
            allocations_of_push(|| (0..LONG_READING).try_for_each(|item| keyed.push_item(&item)));
        assert!(
            allocations <= linear_allocations(),
            "{allocations} allocations for {LONG_READING} values"
        );
        assert_eq!(keyed.as_slice()[..4], [0, 0, 9, 0]);
        assert_eq!(keyed.as_slice().len(), LONG_READING as usize + 3);
    }

    /// A set of one list, to make a field through `SettingSetValue::write`, as the copy a world
    /// receives is made.
    #[derive(Clone, PartialEq, Debug, crate::Settings, Reflect)]
    #[reflect(name = "test.containers", version = 1, default)]
    #[settings(domain = "test", group = none)]
    struct OneList {
        /// The list.
        #[reflect(range(0..=9), unit = "count(items)")]
        #[setting(default = SettingList::new(), machine = none, origin = "reasoning: a test",
                  sources = "project", writer = author)]
        items: SettingList<u32>,
    }

    /// The version of `items`, as a world receives it.
    fn version(items: &[u32]) -> SettingValue {
        SettingList::of(items).to_value()
    }

    #[test]
    fn a_setting_list_swaps_without_allocation_whatever_made_it() {
        use crate::decl::{FieldIndex, SettingSetValue as _};

        let three = version(&[4, 5, 6]);
        // Made by `of`.
        swaps_without_allocation(SettingList::<u32>::of(&[1, 2, 3]), three.clone());
        // Made by `take_value` of a version.
        let mut taken = version(&[1, 2]);
        let Ok(field) = SettingList::<u32>::take_value(&mut taken) else {
            panic!("a list of numbers takes a version of numbers");
        };
        swaps_without_allocation(field, three.clone());
        // Made by `from_value`, through the write of a set.
        let mut set = OneList {
            items: SettingList::new(),
        };
        assert_eq!(set.write(FieldIndex(0), &version(&[7, 8, 9])), Ok(()));
        swaps_without_allocation(set.items, three.clone());
        // A list grown by `push_item`, as a reading grows it: more room than items.
        let mut grown = SettingList::<u32>::new();
        for item in [1_u32, 2, 3] {
            assert_eq!(grown.push_item(&item), Ok(()));
        }
        // Made by `clone` of it.
        swaps_without_allocation(grown.clone(), three.clone());
        // Made by `set_from` of it, into a field that held more items than it.
        let mut wide = SettingList::<u32>::of(&[0; 8]);
        assert_eq!(wide.set_from(&grown), Ok(()));
        swaps_without_allocation(wide, three.clone());
        // Made by `set_from` of it, into a field that held fewer items than it.
        let mut narrow = SettingList::<u32>::of(&[0]);
        assert_eq!(narrow.set_from(&grown), Ok(()));
        swaps_without_allocation(narrow, three);
    }

    #[test]
    fn a_setting_list_copied_into_its_exact_room_allocates_nothing() {
        let grown = {
            let mut grown = SettingList::<u32>::new();
            for item in [1_u32, 2, 3] {
                assert_eq!(grown.push_item(&item), Ok(()));
            }
            grown
        };
        let mut field = SettingList::<u32>::of(&[0; 3]);
        copies_without_allocation(&mut field, &grown);
        assert_eq!(field, SettingList::of(&[1, 2, 3]));
    }

    /// `into` takes a copy of `from` (`set_from`), and neither allocates nor frees, counted.
    fn copies_without_allocation(into: &mut dyn Reflect, from: &dyn Reflect) {
        let mut copied = Ok(());
        let counted = allocation_counter::measure(|| copied = into.set_from(from));
        let frees = crate::test_support::frees_counted(counted.count_total, counted.count_current);
        assert_eq!(copied, Ok(()));
        assert_eq!((counted.count_total, frees), (0, 0), "allocations, frees");
    }

    #[test]
    fn a_keyed_setting_copied_again_keeps_its_room() {
        let mut source = KeyedSetting::new(1_u32);
        assert_eq!(source.write(3, &SettingValue::Unsigned(7)), Ok(()));
        let mut copy = KeyedSetting::new(0_u32);
        assert_eq!(copy.set_from(&source), Ok(()));
        assert_eq!(copy, source);
        // A version anew, the keys as many: the copy goes into the room of the first.
        assert_eq!(source.write(1, &SettingValue::Unsigned(5)), Ok(()));
        copies_without_allocation(&mut copy, &source);
        assert_eq!(copy, source);
        assert_eq!(copy.as_slice(), [1, 5, 1, 7]);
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
