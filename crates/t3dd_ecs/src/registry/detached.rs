//! The detached column: a typed column of one type of component, outside any archetype, made
//! from the declaration of the type (`ComponentDecl::detached`). A scene document holds the
//! values of its objects in such columns, and a creation batch its sections: one allocation
//! per column, never one per value, and no conversion per value when the rows go into the
//! world.

use core::any::Any;

use t3dd_reflect::{Reflect, Reflected, TypeDesc};

use crate::registry::decl::BundleValue;
use crate::registry::error::EcsError;
use crate::registry::frozen::check_value_bounds;

/// A typed column outside any archetype, behind a trait: pushed through the reflection
/// (conversion and bounds checked), read and written by row through the reflection, emptied
/// by swap, and copied by rows into another column of the same type when the type is `Clone`.
pub trait DetachedColumn: Any + Send + Sync {
    /// The reflection of the type of the column.
    fn desc(&self) -> &'static TypeDesc;
    /// Appends a value made from `value` (of the type, or of the carrier of its kind), its
    /// bounds checked; returns its row. Nothing is appended on a refusal.
    fn push_reflected(&mut self, value: &dyn Reflect) -> Result<u32, EcsError>;
    /// The value of `row`; `None` past the end.
    fn row(&self, row: u32) -> Option<&dyn Reflect>;
    /// The value of `row`, to write; `None` past the end.
    fn row_mut(&mut self, row: u32) -> Option<&mut dyn Reflect>;
    /// Removes `row`, the last row taking its place.
    fn swap_remove(&mut self, row: u32) -> Result<(), EcsError>;
    /// Removes `row` as `swap_remove` does, its value moved to the end of `dest`, a column of the
    /// same type, never dropped: its buffers leave with `dest`, to be freed where `dest` is
    /// (another thread). `WrongType` for a column of another type; nothing moved on a refusal.
    fn swap_remove_into(&mut self, row: u32, dest: &mut dyn DetachedColumn)
    -> Result<(), EcsError>;
    /// Moves every row to the end of `dest`, a column of the same type, in order, none copied nor
    /// dropped: this one is left empty. `WrongType` for a column of another type, `Full` past the
    /// rows a column holds; nothing moved on a refusal.
    fn append_to(&mut self, dest: &mut dyn DetachedColumn) -> Result<(), EcsError>;
    /// Removes every row in one call, keeping the capacity: a column used again is emptied
    /// without a call per row.
    fn clear(&mut self);
    /// Writes `value` into the value of `row`, in place (`assign_in_place`): its bounds
    /// checked first, then each of its fields assigned (`Reflect::set_from`, a `clone_from`
    /// for a text or a list, which keeps the room of the value written into); no value is
    /// made. A text or a list longer than the room of the old one grows it, one allocation, as
    /// `clone_from` does. `Ok(false)`, nothing written, for a value of another type (the
    /// carrier of its kind) or of a type that is not assigned whole
    /// (`TypeDesc::assigns_whole`: a field the reflection skips, an item that could not be
    /// made): the caller makes a new value (`push_reflected`), as before. Nothing is written
    /// on a refusal.
    fn assign_reflected(&mut self, row: u32, value: &dyn Reflect) -> Result<bool, EcsError>;
    /// Whether a value of the type is assigned whole (`TypeDesc::assigns_whole`), the answer
    /// read once, when the column was made: then so is each of its fields.
    fn assigns_whole(&self) -> bool;
    /// Keeps the first `len` rows, the others dropped: what a buffer that keeps its rows from
    /// one use to the next gives back past what it needs. The room of the rows is kept, but for
    /// a room of more than `ROOM_KEPT_FACTOR` times `len` rows, given back down to `len`.
    fn truncate(&mut self, len: u32);
    /// Appends a copy of each of `rows`, in order, to `dest`, a column of the same type.
    /// `NotCopyable` when the type is not `Clone`; nothing is copied on a refusal.
    fn copy_rows_to(&self, rows: &[u32], dest: &mut dyn DetachedColumn) -> Result<(), EcsError>;
    /// The count of rows.
    fn len(&self) -> u32;
    /// The bytes the room of its rows holds: its capacity, not its count of rows.
    fn room_bytes(&self) -> u64;
    /// Whether the column holds no row.
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Fixed (structure): how far past the rows `DetachedColumn::truncate` keeps a column keeps its
/// room before giving it back. Not a choice of behaviour but the hysteresis of the rule: a
/// buffer whose use swings around the rows it keeps (a few more one time, a few fewer the next)
/// must not give back and take again its room at each use; twice is the least factor for which
/// a use that at most doubles keeps its room, as `Vec` itself grows by doubling.
const ROOM_KEPT_FACTOR: usize = 2;

/// The detached column of `T`.
pub(crate) struct DetachedVec<T> {
    rows: Vec<T>,
    /// The copy of a row, when `T` is `Clone`.
    clone_row: Option<fn(&T) -> T>,
    /// Whether a value of `T` is assigned whole (`TypeDesc::assigns_whole`), read once, when
    /// the column is made.
    assigns_whole: bool,
}

impl<T> DetachedVec<T> {
    /// Takes the row `row` out, the last row taking its place: what the world moves into its
    /// storage (a creation batch applied).
    pub(crate) fn take_row(&mut self, row: u32) -> Result<T, EcsError> {
        let at = usize::try_from(row).map_err(|_| EcsError::NoSuchRow)?;
        if at >= self.rows.len() {
            return Err(EcsError::NoSuchRow);
        }
        Ok(self.rows.swap_remove(at))
    }

    /// Pushes `value`, last: what the world moves out of its storage.
    pub(crate) fn push_row(&mut self, value: T) -> Result<(), EcsError> {
        if u32::try_from(self.rows.len()).is_err() {
            return Err(EcsError::Full);
        }
        self.rows.push(value);
        Ok(())
    }
}

impl<T: Reflected> DetachedVec<T> {
    /// The detached column `column` as a column of `T`: `WrongType` for a column of another
    /// type.
    pub(crate) fn of(column: &mut dyn DetachedColumn) -> Result<&mut Self, EcsError> {
        (column as &mut dyn Any)
            .downcast_mut::<Self>()
            .ok_or(EcsError::WrongType)
    }
}

/// The value the `Option<T>` behind `value` holds, taken: `WrongType` for another type, or
/// when it holds none.
pub(crate) fn taken_value<T: 'static>(value: &mut dyn Any) -> Result<T, EcsError> {
    value
        .downcast_mut::<Option<T>>()
        .and_then(Option::take)
        .ok_or(EcsError::WrongType)
}

/// A detached column of `T`, which moves its values but does not copy them.
pub(crate) fn detached_moved_for<T: Reflected>() -> Box<dyn DetachedColumn> {
    Box::new(DetachedVec::<T> {
        rows: Vec::new(),
        clone_row: None,
        assigns_whole: T::TYPE_DESC.assigns_whole(),
    })
}

/// A detached column of `T`, which copies its rows.
pub(crate) fn detached_cloned_for<T: Reflected + Clone>() -> Box<dyn DetachedColumn> {
    Box::new(DetachedVec::<T> {
        rows: Vec::new(),
        clone_row: Some(T::clone),
        assigns_whole: T::TYPE_DESC.assigns_whole(),
    })
}

impl<T: Reflected> DetachedColumn for DetachedVec<T> {
    fn desc(&self) -> &'static TypeDesc {
        T::TYPE_DESC
    }

    fn push_reflected(&mut self, value: &dyn Reflect) -> Result<u32, EcsError> {
        push_ranked(&mut self.rows, made_from_reflected::<T>(value)?)
    }

    fn assign_reflected(&mut self, row: u32, value: &dyn Reflect) -> Result<bool, EcsError> {
        let slot = usize::try_from(row)
            .ok()
            .and_then(|at| self.rows.get_mut(at))
            .ok_or(EcsError::NoSuchRow)?;
        if !self.assigns_whole {
            return Ok(false);
        }
        assign_in_place(slot, value)
    }

    fn assigns_whole(&self) -> bool {
        self.assigns_whole
    }

    fn truncate(&mut self, len: u32) {
        let len = usize::try_from(len).unwrap_or(usize::MAX);
        self.rows.truncate(len);
        // Room well past what is kept goes back too.
        if self.rows.capacity() > len.saturating_mul(ROOM_KEPT_FACTOR) {
            self.rows.shrink_to(len);
        }
    }

    fn row(&self, row: u32) -> Option<&dyn Reflect> {
        self.rows
            .get(usize::try_from(row).ok()?)
            .map(|value| value as &dyn Reflect)
    }

    fn row_mut(&mut self, row: u32) -> Option<&mut dyn Reflect> {
        self.rows
            .get_mut(usize::try_from(row).ok()?)
            .map(|value| value as &mut dyn Reflect)
    }

    fn swap_remove(&mut self, row: u32) -> Result<(), EcsError> {
        let at = usize::try_from(row).map_err(|_| EcsError::NoSuchRow)?;
        if at >= self.rows.len() {
            return Err(EcsError::NoSuchRow);
        }
        drop(self.rows.swap_remove(at));
        Ok(())
    }

    fn swap_remove_into(
        &mut self,
        row: u32,
        dest: &mut dyn DetachedColumn,
    ) -> Result<(), EcsError> {
        let dest = (dest as &mut dyn Any)
            .downcast_mut::<Self>()
            .ok_or(EcsError::WrongType)?;
        if u32::try_from(dest.rows.len()).is_err() {
            return Err(EcsError::Full);
        }
        let value = self.take_row(row)?;
        dest.rows.push(value);
        Ok(())
    }

    fn append_to(&mut self, dest: &mut dyn DetachedColumn) -> Result<(), EcsError> {
        let dest = Self::of(dest)?;
        if u32::try_from(dest.rows.len().saturating_add(self.rows.len())).is_err() {
            return Err(EcsError::Full);
        }
        dest.rows.append(&mut self.rows);
        Ok(())
    }

    fn clear(&mut self) {
        self.rows.clear();
    }

    fn copy_rows_to(&self, rows: &[u32], dest: &mut dyn DetachedColumn) -> Result<(), EcsError> {
        let clone_row = self.clone_row.ok_or(EcsError::NotCopyable)?;
        let dest = (dest as &mut dyn Any)
            .downcast_mut::<Self>()
            .ok_or(EcsError::WrongType)?;
        let count = self.rows.len();
        if rows
            .iter()
            .any(|&row| usize::try_from(row).map_or(true, |at| at >= count))
        {
            return Err(EcsError::NoSuchRow);
        }
        if u32::try_from(dest.rows.len().saturating_add(rows.len())).is_err() {
            return Err(EcsError::Full);
        }
        dest.rows.reserve(rows.len());
        for &row in rows {
            if let Some(value) = usize::try_from(row).ok().and_then(|at| self.rows.get(at)) {
                dest.rows.push(clone_row(value));
            }
        }
        Ok(())
    }

    fn len(&self) -> u32 {
        // Pushes stop at `u32::MAX` rows: the count always fits.
        t3dd_base::saturated_u32(self.rows.len())
    }

    fn room_bytes(&self) -> u64 {
        u64::try_from(crate::held::room_of(&self.rows)).unwrap_or(u64::MAX)
    }
}

/// Writes `value` into `slot`, in place, when it is a value of `T`: its bounds checked first,
/// then each field assigned through the reflection (`Reflect::set_from`: `clone_from` for a
/// text or a list, which reuses the room of `slot`); `Ok(false)`, nothing written, for a value
/// of another type (the carrier of the kind of `T`), which the caller makes into a new value.
/// Only for a type assigned whole (`TypeDesc::assigns_whole`), which its caller knows: then
/// nothing can refuse once the bounds hold, and nothing of the old value stays. The one write
/// in place of a reflected value of the crate: a detached column and the columns of the world
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/011-api-publique.md precision 80).
pub(crate) fn assign_in_place<T: Reflected>(
    slot: &mut T,
    value: &dyn Reflect,
) -> Result<bool, EcsError> {
    if !value.type_desc().same_type(T::TYPE_DESC) {
        return Ok(false);
    }
    check_value_bounds(value)?;
    slot.set_from(value)?;
    Ok(true)
}

/// A value of `T` made from `value`, of `T` or of the carrier of its kind, its bounds checked.
pub(crate) fn made_from_reflected<T: Reflected>(value: &dyn Reflect) -> Result<T, EcsError> {
    let made: T =
        t3dd_reflect::derive_support::made_from_or(value, t3dd_reflect::ReflectError::TypeMismatch)
            .map_err(EcsError::Reflect)?;
    check_value_bounds(&made)?;
    Ok(made)
}

/// The value of `source` as a `T`: taken out of its `Option<T>`, or made through the
/// reflection, its bounds checked.
pub(crate) fn value_from_source<T: Reflected>(source: BundleValue<'_>) -> Result<T, EcsError> {
    match source {
        BundleValue::Moved(any) => taken_value(any),
        BundleValue::Reflected(value) => made_from_reflected::<T>(value),
    }
}

/// Pushes `value` at the end of `rows`; its rank, refused (`EcsError::Full`) past what a rank of
/// 32 bits counts. The one push of every list of rows of the crate whose rank is given back.
pub(crate) fn push_ranked<T>(rows: &mut Vec<T>, value: T) -> Result<u32, EcsError> {
    let rank = u32::try_from(rows.len()).map_err(|_| EcsError::Full)?;
    rows.push(value);
    Ok(rank)
}

/// Stages the value of `source` in `staged`: a value left waiting goes first, so that a refused
/// conversion leaves nothing staged. The one staging of every column that takes a value before
/// it knows its row.
pub(crate) fn stage_from_source<T: Reflected>(
    staged: &mut Option<T>,
    source: BundleValue<'_>,
) -> Result<(), EcsError> {
    *staged = None;
    *staged = Some(value_from_source::<T>(source)?);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A value of one number.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.level")]
    struct Level {
        value: u32,
    }

    /// A label and a bounded number.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.tag")]
    struct Tag {
        label: String,
        #[reflect(range(0..=10))]
        weight: u32,
    }

    /// A value written in place keeps the room of its text, refuses a value out of its bounds
    /// before writing anything, and leaves a value of another type to the caller.
    #[test]
    fn a_value_assigned_in_place_keeps_its_room() -> Result<(), EcsError> {
        let mut column = detached_cloned_for::<Tag>();
        let row = column.push_reflected(&Tag {
            label: "a long first label".into(),
            weight: 1,
        })?;
        let shorter = Tag {
            label: "short".into(),
            weight: 2,
        };
        let mut written = Ok(false);
        let counted = t3dd_base::test_support::allocations_of!(|| {
            written = column.assign_reflected(row, &shorter);
        });
        assert!(written?);
        assert_eq!(counted, 0, "the text fits the room of the old one");
        assert_eq!(
            column.row(row).and_then(t3dd_reflect::value_as::<Tag>),
            Some(&shorter)
        );
        let refused = Tag {
            label: "refused".into(),
            weight: 11,
        };
        assert!(column.assign_reflected(row, &refused).is_err());
        assert_eq!(
            column.row(row).and_then(t3dd_reflect::value_as::<Tag>),
            Some(&shorter)
        );
        assert!(!column.assign_reflected(row, &Level { value: 3 })?);
        assert!(column.assign_reflected(9, &shorter).is_err());
        Ok(())
    }

    /// A value with a field the reflection skips.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.cached")]
    struct Cached {
        value: u32,
        #[reflect(skip)]
        cache: u32,
    }

    /// An item without a starting value.
    #[derive(Clone, Debug, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.bare")]
    struct Bare {
        value: u32,
    }

    /// A list of items without a starting value: an assignment that grows it cannot make them.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.bare_list")]
    struct BareList {
        items: Vec<Bare>,
    }

    /// A type with a skipped field, or whose assignment could be refused midway, is never
    /// written in place: `Ok(false)`, nothing written, and the caller makes a new value, whose
    /// skipped fields take their starting value as before (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/011-api-publique.md precision 80).
    #[test]
    fn a_type_not_assigned_whole_is_never_written_in_place() -> Result<(), EcsError> {
        assert!(!Cached::TYPE_DESC.assigns_whole());
        assert!(!BareList::TYPE_DESC.assigns_whole());
        assert!(Tag::TYPE_DESC.assigns_whole());
        let mut cached = detached_cloned_for::<Cached>();
        let row = cached.push_reflected(&Cached { value: 1, cache: 0 })?;
        if let Some(held) = cached
            .row_mut(row)
            .and_then(|row| (row as &mut dyn core::any::Any).downcast_mut::<Cached>())
        {
            held.cache = 7;
        }
        let next = Cached { value: 2, cache: 9 };
        assert!(!cached.assign_reflected(row, &next)?);
        assert_eq!(
            cached.row(row).and_then(t3dd_reflect::value_as::<Cached>),
            Some(&Cached { value: 1, cache: 7 }),
            "nothing written"
        );
        let mut list = detached_cloned_for::<BareList>();
        let row = list.push_reflected(&BareList { items: Vec::new() })?;
        let longer = BareList {
            items: vec![Bare { value: 3 }],
        };
        assert!(!list.assign_reflected(row, &longer)?);
        Ok(())
    }

    /// A type that holds itself is not assigned whole, whatever its depth: met again on the
    /// walk, by its identity.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.node")]
    struct Node {
        value: u32,
        children: Vec<Node>,
    }

    #[test]
    fn a_type_that_holds_itself_is_not_assigned_whole() {
        assert!(!Node::TYPE_DESC.assigns_whole());
        assert!(Level::TYPE_DESC.assigns_whole());
    }

    /// A column cut well below its room gives the room back; cut a little, it keeps it.
    #[test]
    fn a_column_cut_well_below_its_room_gives_it_back() -> Result<(), EcsError> {
        let mut column = DetachedVec::<Level> {
            rows: Vec::new(),
            clone_row: None,
            assigns_whole: true,
        };
        for value in 0..1_000_u32 {
            column.push_reflected(&Level { value })?;
        }
        column.truncate(900);
        assert!(
            column.rows.capacity() >= 1_000,
            "a small cut keeps the room"
        );
        column.truncate(4);
        assert_eq!(column.len(), 4);
        assert!(column.rows.capacity() < 1_000, "the room given back");
        Ok(())
    }

    #[test]
    fn a_column_cleared_keeps_no_row_and_its_room() -> Result<(), EcsError> {
        let mut column = detached_cloned_for::<Level>();
        for value in 0..100_u32 {
            column.push_reflected(&Level { value })?;
        }
        column.clear();
        assert!(column.is_empty());
        assert!(column.row(0).is_none());
        // Its room kept: filled again, it allocates nothing.
        let counted = t3dd_base::test_support::allocations_of!(|| {
            for value in 0..100_u32 {
                let _ = column.push_reflected(&Level { value });
            }
        });
        assert_eq!(column.len(), 100);
        assert_eq!(counted, 0);
        Ok(())
    }

    /// A value with a buffer of its own.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "test.label")]
    struct Label {
        text: String,
    }

    /// A row removed into another column moves there, its buffer with it: nothing freed, the
    /// last row in its place; a column of another type is refused, nothing moved.
    #[test]
    fn a_row_removed_into_another_column_is_moved_not_freed() -> Result<(), EcsError> {
        let mut column = detached_cloned_for::<Label>();
        let mut dest = detached_cloned_for::<Label>();
        for text in ["a", "b", "c"] {
            column.push_reflected(&Label {
                text: text.repeat(64),
            })?;
        }
        // Room for the row moved, so that the count is of frees alone.
        dest.push_reflected(&Label::default())?;
        dest.clear();
        let info = allocation_counter::measure(|| {
            let _ = column.swap_remove_into(0, &mut *dest);
        });
        assert_eq!(info.count_total, 0);
        assert_eq!(info.count_current, 0);
        assert_eq!(column.len(), 2);
        assert_eq!(dest.len(), 1);
        let moved = dest.row(0).and_then(Label::from_reflected);
        assert_eq!(moved.map(|label| label.text), Some("a".repeat(64)));
        let mut other = detached_cloned_for::<Level>();
        assert_eq!(
            column.swap_remove_into(0, &mut *other).err(),
            Some(EcsError::WrongType)
        );
        assert_eq!(column.len(), 2);
        Ok(())
    }
}
