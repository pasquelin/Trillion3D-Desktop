//! The columns of one type of component, one per archetype that holds it, made of chunks: a
//! `Vec<T>` of a fixed capacity per chunk, allocated once, never reallocated; a column grows
//! by one chunk, never by moving its rows. Each chunk is a cell of its own, borrowed without
//! waiting (form B): two tasks write two chunks of one column at once.
//!
//! Private to the storage: nothing outside `src/storage` names these types.

use core::any::Any;
use core::mem;

use atomic_refcell::AtomicRefCell;
use t3dd_alloc::MemoryAccount;
use t3dd_reflect::{Reflect, Reflected};

use crate::registry::ArchetypeId;
use crate::registry::decl::BundleValue;
use crate::registry::detached::made_from_reflected;
use crate::registry::error::EcsError;
use crate::storage::{Row, RowPlace};

/// Bits of a word of switches.
const SWITCH_WORD_BITS: u32 = u64::BITS;

/// No column for an archetype, in `DenseStore::column_of_archetype`.
const NO_COLUMN: u32 = u32::MAX;

/// One chunk of a column: its rows, and, for a type with a switch, one bit per row and the
/// count of bits on.
pub(super) struct Chunk<T> {
    rows: Vec<T>,
    switches: Vec<u64>,
    switched_on: u32,
}

impl<T> Chunk<T> {
    /// The rows of the chunk.
    pub(super) fn rows(&self) -> &[T] {
        &self.rows
    }

    /// The rows of the chunk, to write.
    pub(super) fn rows_mut(&mut self) -> &mut [T] {
        &mut self.rows
    }

    /// Whether the switch of `offset` is on.
    fn switch(&self, offset: u32) -> bool {
        let (word, bit) = switch_place(offset);
        self.switches
            .get(word)
            .is_some_and(|bits| bits & (1 << bit) != 0)
    }

    /// Sets the switch of `offset`; returns whether it changed.
    fn set_switch(&mut self, offset: u32, on: bool) -> bool {
        let (word, bit) = switch_place(offset);
        let Some(bits) = self.switches.get_mut(word) else {
            return false;
        };
        let was = *bits & (1 << bit) != 0;
        if was == on {
            return false;
        }
        if on {
            *bits |= 1 << bit;
            self.switched_on += 1;
        } else {
            *bits &= !(1 << bit);
            self.switched_on -= 1;
        }
        true
    }

    /// The bytes the chunk holds: what its memory account counts while it holds them.
    fn held(&self) -> usize {
        let rows = self.rows.capacity().saturating_mul(size_of::<T>());
        let switches = self.switches.capacity().saturating_mul(size_of::<u64>());
        rows.saturating_add(switches)
    }

    /// The same, in the width of the reports.
    fn bytes(&self) -> u64 {
        u64::try_from(self.held()).unwrap_or(u64::MAX)
    }
}

/// The word and the bit of the switch of `offset`.
fn switch_place(offset: u32) -> (usize, u32) {
    let word = usize::try_from(offset / SWITCH_WORD_BITS).unwrap_or(usize::MAX);
    (word, offset % SWITCH_WORD_BITS)
}

/// The column of one archetype.
struct Column<T> {
    shift: u32,
    chunks: Vec<AtomicRefCell<Chunk<T>>>,
}

/// Every column of one type: what the world holds per dense type, behind `ErasedColumns`.
pub(super) struct DenseStore<T> {
    /// The rank of the column of each archetype, `NO_COLUMN` when the archetype does not hold
    /// the type.
    column_of_archetype: Vec<u32>,
    columns: Vec<Column<T>>,
    switched: bool,
    /// The memory account the chunks are counted in, one block each.
    account: MemoryAccount,
}

impl<T: Reflected> DenseStore<T> {
    /// An empty store: no column, no allocation; its chunks counted in `account`.
    pub(super) fn new(switched: bool, account: MemoryAccount) -> Self {
        Self {
            column_of_archetype: Vec::new(),
            columns: Vec::new(),
            switched,
            account,
        }
    }

    /// The rank of the column of `archetype`.
    fn column_index(&self, archetype: ArchetypeId) -> Result<usize, EcsError> {
        match self.column_of_archetype.get(archetype.index()) {
            Some(&at) if at != NO_COLUMN => usize::try_from(at).map_err(|_| EcsError::UnknownType),
            _ => Err(EcsError::NoComponent),
        }
    }

    /// The cell of the chunk `slot` of the column of `archetype`.
    pub(super) fn chunk_cell(
        &self,
        archetype: ArchetypeId,
        slot: u32,
    ) -> Result<&AtomicRefCell<Chunk<T>>, EcsError> {
        let column = self
            .columns
            .get(self.column_index(archetype)?)
            .ok_or(EcsError::NoComponent)?;
        column
            .chunks
            .get(usize::try_from(slot).map_err(|_| EcsError::NoSuchRow)?)
            .ok_or(EcsError::NoSuchRow)
    }

    /// The chunk of `row` of the column of `archetype`, to write: exclusive on the store, so
    /// no atomic operation.
    fn chunk_mut(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
    ) -> Result<(&mut Chunk<T>, u32), EcsError> {
        let at = self.column_index(archetype)?;
        let column = self.columns.get_mut(at).ok_or(EcsError::NoComponent)?;
        let place = row.place(column.shift);
        let chunk = column
            .chunks
            .get_mut(place.slot_index())
            .ok_or(EcsError::NoSuchRow)?
            .get_mut();
        Ok((chunk, place.offset))
    }

    /// The value of `source` as a `T`: taken out of its `Option<T>`, or made through the
    /// reflection, its bounds checked.
    fn value_of(source: BundleValue<'_>) -> Result<T, EcsError> {
        match source {
            BundleValue::Moved(any) => any
                .downcast_mut::<Option<T>>()
                .and_then(Option::take)
                .ok_or(EcsError::WrongType),
            BundleValue::Reflected(value) => made_from_reflected::<T>(value),
        }
    }
}

/// What the gate calls on the columns of one type, without knowing it.
pub(super) trait ErasedColumns: Any + Send + Sync {
    /// Adds the (empty) column of a new archetype.
    fn add_column(&mut self, archetype: ArchetypeId, shift: u32);
    /// Makes sure the chunk `slot` of the column of `archetype` exists and has room for a
    /// whole chunk.
    fn ensure_chunk(&mut self, archetype: ArchetypeId, slot: u32);
    /// Whether `source` holds a value of the type that the store would accept.
    fn accepts(&self, source: &BundleValue<'_>) -> Result<(), EcsError>;
    /// The group value of the value in `source`, through `group_of`.
    fn group_of_source(
        &self,
        source: &BundleValue<'_>,
        group_of: fn(&dyn Any) -> Option<u128>,
    ) -> Result<u128, EcsError>;
    /// The group value of the value at `row`.
    fn group_of_row(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        group_of: fn(&dyn Any) -> Option<u128>,
    ) -> Result<u128, EcsError>;
    /// Pushes the value of `source` at `row`, the next row of its chunk; its switch on.
    fn push(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        source: BundleValue<'_>,
    ) -> Result<(), EcsError>;
    /// Takes the value at `hole` out of the column of `from`, the value at `last` taking its
    /// place; pushes it at `to` when given (the next row of its chunk), drops it otherwise.
    fn take_into(
        &mut self,
        from: ArchetypeId,
        hole: Row,
        last: Row,
        to: Option<(ArchetypeId, Row)>,
    ) -> Result<(), EcsError>;
    /// Replaces the value at `row` by the value of `source`.
    fn assign(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        source: BundleValue<'_>,
    ) -> Result<(), EcsError>;
    /// The value at `row`, to write.
    fn value_mut(&mut self, archetype: ArchetypeId, row: Row) -> Option<&mut dyn Reflect>;
    /// Calls `f` with the value at `row`, its chunk borrowed in shared mode.
    fn read(
        &self,
        archetype: ArchetypeId,
        row: Row,
        f: &mut dyn FnMut(&dyn Reflect),
    ) -> Result<(), EcsError>;
    /// Whether the switch of `row` is on.
    fn switch(&self, archetype: ArchetypeId, row: Row) -> Result<bool, EcsError>;
    /// Sets the switch of `row`; returns whether it changed.
    fn set_switch(&mut self, archetype: ArchetypeId, row: Row, on: bool) -> Result<bool, EcsError>;
    /// Gives back the chunks of the free `slots` of the column of `archetype` past the first
    /// `keep` that still hold memory, while `limit` bytes are left to give back (lowered by
    /// what is given); returns the bytes given back.
    fn release_free(
        &mut self,
        archetype: ArchetypeId,
        slots: &[u32],
        keep: u32,
        limit: &mut u64,
    ) -> u64;
    /// Makes sure the chunks of the free `slots` hold room for a whole chunk.
    fn reserve_free(&mut self, archetype: ArchetypeId, slots: &[u32]);
    /// The bytes the store holds.
    fn bytes(&self) -> u64;
}

impl<T: Reflected> ErasedColumns for DenseStore<T> {
    fn add_column(&mut self, archetype: ArchetypeId, shift: u32) {
        let at = archetype.index();
        if self.column_of_archetype.len() <= at {
            self.column_of_archetype
                .resize(at.saturating_add(1), NO_COLUMN);
        }
        let rank = u32::try_from(self.columns.len()).unwrap_or(NO_COLUMN);
        if let Some(slot) = self.column_of_archetype.get_mut(at) {
            *slot = rank;
        }
        self.columns.push(Column {
            shift,
            chunks: Vec::new(),
        });
    }

    fn ensure_chunk(&mut self, archetype: ArchetypeId, slot: u32) {
        let switched = self.switched;
        let account = self.account;
        let Ok(at) = self.column_index(archetype) else {
            return;
        };
        let Some(column) = self.columns.get_mut(at) else {
            return;
        };
        let rows = 1_usize << column.shift;
        let words = rows.div_ceil(usize::try_from(SWITCH_WORD_BITS).unwrap_or(1));
        let slot = usize::try_from(slot).unwrap_or(usize::MAX);
        while column.chunks.len() <= slot {
            column.chunks.push(AtomicRefCell::new(Chunk {
                rows: Vec::new(),
                switches: Vec::new(),
                switched_on: 0,
            }));
        }
        if let Some(chunk) = column.chunks.get_mut(slot) {
            let chunk = chunk.get_mut();
            let before = chunk.held();
            if chunk.rows.capacity() < rows {
                chunk.rows.reserve_exact(rows - chunk.rows.len());
            }
            if switched && chunk.switches.len() < words {
                // Exactly the words of the chunk: a growing `Vec` would round them up.
                chunk.switches.reserve_exact(words - chunk.switches.len());
                chunk.switches.resize(words, 0);
            }
            // A chunk is counted once, when it takes its memory, and given back once: its
            // room never changes in between.
            if before == 0 && chunk.held() > 0 {
                account.block_taken(chunk.held());
            }
        }
    }

    fn accepts(&self, source: &BundleValue<'_>) -> Result<(), EcsError> {
        match source {
            BundleValue::Moved(any) => match any.downcast_ref::<Option<T>>() {
                Some(Some(_)) => Ok(()),
                _ => Err(EcsError::WrongType),
            },
            BundleValue::Reflected(value) => made_from_reflected::<T>(*value).map(drop),
        }
    }

    fn group_of_source(
        &self,
        source: &BundleValue<'_>,
        group_of: fn(&dyn Any) -> Option<u128>,
    ) -> Result<u128, EcsError> {
        match source {
            BundleValue::Moved(any) => any
                .downcast_ref::<Option<T>>()
                .and_then(Option::as_ref)
                .and_then(|value| group_of(value))
                .ok_or(EcsError::WrongType),
            BundleValue::Reflected(value) => {
                let made = made_from_reflected::<T>(*value)?;
                group_of(&made).ok_or(EcsError::WrongType)
            }
        }
    }

    fn group_of_row(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        group_of: fn(&dyn Any) -> Option<u128>,
    ) -> Result<u128, EcsError> {
        let (chunk, offset) = self.chunk_mut(archetype, row)?;
        chunk
            .rows
            .get(offset_index(offset))
            .and_then(|value| group_of(value))
            .ok_or(EcsError::NoSuchRow)
    }

    fn push(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        source: BundleValue<'_>,
    ) -> Result<(), EcsError> {
        let value = Self::value_of(source)?;
        let switched = self.switched;
        let (chunk, offset) = self.chunk_mut(archetype, row)?;
        if offset_index(offset) != chunk.rows.len() {
            return Err(EcsError::NoSuchRow);
        }
        chunk.rows.push(value);
        if switched {
            chunk.set_switch(offset, true);
        }
        Ok(())
    }

    fn take_into(
        &mut self,
        from: ArchetypeId,
        hole: Row,
        last: Row,
        to: Option<(ArchetypeId, Row)>,
    ) -> Result<(), EcsError> {
        let from_at = self.column_index(from)?;
        let to_at = match to {
            Some((archetype, _)) => Some(self.column_index(archetype)?),
            None => None,
        };
        let switched = self.switched;
        let (taken, taken_switch) = {
            let column = self.columns.get_mut(from_at).ok_or(EcsError::NoComponent)?;
            take_row(column, hole, last, switched)?
        };
        if let (Some(to_at), Some((_, row))) = (to_at, to) {
            let column = self.columns.get_mut(to_at).ok_or(EcsError::NoComponent)?;
            let place = row.place(column.shift);
            let chunk = column
                .chunks
                .get_mut(place.slot_index())
                .ok_or(EcsError::NoSuchRow)?
                .get_mut();
            if offset_index(place.offset) != chunk.rows.len() {
                return Err(EcsError::NoSuchRow);
            }
            chunk.rows.push(taken);
            if switched {
                chunk.set_switch(place.offset, taken_switch);
            }
        }
        Ok(())
    }

    fn assign(
        &mut self,
        archetype: ArchetypeId,
        row: Row,
        source: BundleValue<'_>,
    ) -> Result<(), EcsError> {
        let value = Self::value_of(source)?;
        let (chunk, offset) = self.chunk_mut(archetype, row)?;
        let slot = chunk
            .rows
            .get_mut(offset_index(offset))
            .ok_or(EcsError::NoSuchRow)?;
        *slot = value;
        Ok(())
    }

    fn value_mut(&mut self, archetype: ArchetypeId, row: Row) -> Option<&mut dyn Reflect> {
        let (chunk, offset) = self.chunk_mut(archetype, row).ok()?;
        chunk
            .rows
            .get_mut(offset_index(offset))
            .map(|value| value as &mut dyn Reflect)
    }

    fn read(
        &self,
        archetype: ArchetypeId,
        row: Row,
        f: &mut dyn FnMut(&dyn Reflect),
    ) -> Result<(), EcsError> {
        let column = self
            .columns
            .get(self.column_index(archetype)?)
            .ok_or(EcsError::NoComponent)?;
        let place = row.place(column.shift);
        let chunk = column
            .chunks
            .get(place.slot_index())
            .ok_or(EcsError::NoSuchRow)?
            .try_borrow()
            .map_err(|_| EcsError::Busy)?;
        let value = chunk
            .rows
            .get(offset_index(place.offset))
            .ok_or(EcsError::NoSuchRow)?;
        f(value);
        Ok(())
    }

    fn switch(&self, archetype: ArchetypeId, row: Row) -> Result<bool, EcsError> {
        if !self.switched {
            return Err(EcsError::NotToggle);
        }
        let column = self
            .columns
            .get(self.column_index(archetype)?)
            .ok_or(EcsError::NoComponent)?;
        let place = row.place(column.shift);
        let chunk = column
            .chunks
            .get(place.slot_index())
            .ok_or(EcsError::NoSuchRow)?
            .try_borrow()
            .map_err(|_| EcsError::Busy)?;
        Ok(chunk.switch(place.offset))
    }

    fn set_switch(&mut self, archetype: ArchetypeId, row: Row, on: bool) -> Result<bool, EcsError> {
        if !self.switched {
            return Err(EcsError::NotToggle);
        }
        let (chunk, offset) = self.chunk_mut(archetype, row)?;
        Ok(chunk.set_switch(offset, on))
    }

    fn release_free(
        &mut self,
        archetype: ArchetypeId,
        slots: &[u32],
        keep: u32,
        limit: &mut u64,
    ) -> u64 {
        let account = self.account;
        let Ok(at) = self.column_index(archetype) else {
            return 0;
        };
        let Some(column) = self.columns.get_mut(at) else {
            return 0;
        };
        let mut kept = 0_u32;
        let mut given_back = 0_u64;
        for &slot in slots {
            if *limit == 0 {
                break;
            }
            let Some(chunk) = usize::try_from(slot)
                .ok()
                .and_then(|slot| column.chunks.get_mut(slot))
            else {
                continue;
            };
            let chunk = chunk.get_mut();
            if chunk.held() == 0 {
                continue;
            }
            if kept < keep {
                kept += 1;
                continue;
            }
            account.block_given_back(chunk.held());
            given_back = given_back.saturating_add(chunk.bytes());
            *limit = limit.saturating_sub(chunk.bytes());
            chunk.rows = Vec::new();
            chunk.switches = Vec::new();
            chunk.switched_on = 0;
        }
        given_back
    }

    fn reserve_free(&mut self, archetype: ArchetypeId, slots: &[u32]) {
        for &slot in slots {
            self.ensure_chunk(archetype, slot);
        }
    }

    fn bytes(&self) -> u64 {
        self.columns
            .iter()
            .flat_map(|column| column.chunks.iter())
            .map(|chunk| chunk.try_borrow().map_or(0, |chunk| chunk.bytes()))
            .fold(0, u64::saturating_add)
    }
}

impl<T> Drop for DenseStore<T> {
    /// The chunks still held go back to the account with the store.
    fn drop(&mut self) {
        for chunk in self
            .columns
            .iter_mut()
            .flat_map(|column| column.chunks.iter_mut())
        {
            let held = chunk.get_mut().held();
            if held > 0 {
                self.account.block_given_back(held);
            }
        }
    }
}

/// Takes the value at `hole` out of `column`, the value at `last` (the last row of its
/// group) taking its place; returns it and its switch.
fn take_row<T>(
    column: &mut Column<T>,
    hole: Row,
    last: Row,
    switched: bool,
) -> Result<(T, bool), EcsError> {
    let hole_place = hole.place(column.shift);
    let last_place = last.place(column.shift);
    let last_chunk = column
        .chunks
        .get_mut(last_place.slot_index())
        .ok_or(EcsError::NoSuchRow)?
        .get_mut();
    if offset_index(last_place.offset).saturating_add(1) != last_chunk.rows.len() {
        return Err(EcsError::NoSuchRow);
    }
    let last_switch = switched && last_chunk.switch(last_place.offset);
    if switched {
        last_chunk.set_switch(last_place.offset, false);
    }
    let moved = last_chunk.rows.pop().ok_or(EcsError::NoSuchRow)?;
    if hole == last {
        return Ok((moved, last_switch));
    }
    let hole_chunk = column
        .chunks
        .get_mut(hole_place.slot_index())
        .ok_or(EcsError::NoSuchRow)?
        .get_mut();
    let hole_switch = switched && hole_chunk.switch(hole_place.offset);
    if switched {
        hole_chunk.set_switch(hole_place.offset, last_switch);
    }
    let slot = hole_chunk
        .rows
        .get_mut(offset_index(hole_place.offset))
        .ok_or(EcsError::NoSuchRow)?;
    Ok((mem::replace(slot, moved), hole_switch))
}

/// An offset in a chunk as an index.
fn offset_index(offset: u32) -> usize {
    usize::try_from(offset).unwrap_or(usize::MAX)
}

impl RowPlace {
    /// The slot of the chunk as an index.
    pub(super) fn slot_index(self) -> usize {
        usize::try_from(self.slot).unwrap_or(usize::MAX)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::identity::MachineId;

    /// The bytes of a chunk of 64 rows of `MachineId` with a word of switches.
    const CHUNK_BYTES: u64 = 64 * 4 + 8;

    #[test]
    fn chunks_counted_in_their_account() -> Result<(), EcsError> {
        let account = t3dd_alloc::declare_account("test.ecs.chunks").map_err(|_| EcsError::Full)?;
        let archetype = ArchetypeId(0);
        let mut store = DenseStore::<MachineId>::new(true, account);
        store.add_column(archetype, 6);
        store.ensure_chunk(archetype, 0);
        store.ensure_chunk(archetype, 2);
        store.ensure_chunk(archetype, 0);
        // One block per chunk that holds memory, counted once.
        assert_eq!(account.stats().blocks, 2);
        assert_eq!(account.stats().reserved_bytes, 2 * CHUNK_BYTES);
        let mut all = u64::MAX;
        let given = store.release_free(archetype, &[0, 1, 2], 0, &mut all);
        assert_eq!(given, 2 * CHUNK_BYTES);
        assert_eq!(account.stats().blocks, 0);
        assert_eq!(account.stats().reserved_bytes, 0);
        // A limit stops the release once reached: here after the first chunk.
        store.ensure_chunk(archetype, 0);
        store.ensure_chunk(archetype, 2);
        let mut one_byte = 1_u64;
        let given = store.release_free(archetype, &[0, 1, 2], 0, &mut one_byte);
        assert_eq!(given, CHUNK_BYTES);
        assert_eq!(one_byte, 0);
        assert_eq!(account.stats().blocks, 1);
        // What is left goes back with the store.
        drop(store);
        assert_eq!(account.stats().blocks, 0);
        assert_eq!(account.stats().reserved_bytes, 0);
        Ok(())
    }
}
