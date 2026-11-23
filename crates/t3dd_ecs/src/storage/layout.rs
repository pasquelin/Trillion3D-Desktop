//! Where the rows of an archetype are: its chunks (slots shared by every column of the
//! archetype), its groups (one suite of chunks per value of its group key; a single group
//! when it carries none), and the entity of each row. A row is a slot and an offset packed in
//! 32 bits; its rank in the archetype — (group, rank in the group) — never depends on the
//! size of the chunks.
//!
//! Private to the storage.

use crate::entity::EntityHandle;
use crate::registry::error::EcsError;
use crate::storage::{Row, RowMove, RowPlace};

/// The rows of one group: its chunks, in order, and its count of rows. The rows of a group
/// are dense: only its last chunk is partial.
#[derive(Debug)]
struct GroupRows {
    key: u128,
    chunks: Vec<u32>,
    len: u32,
}

/// What a slot holds.
#[derive(Clone, Copy, Debug)]
enum SlotState {
    /// A chunk of the group of this key, at this position among its chunks.
    Used { group: u128, position: u32 },
    /// A free chunk, kept in reserve.
    Free,
}

/// The new slot an allocation took, if any: the columns make or refill its chunk.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum SlotTaken {
    /// The row went into a chunk that existed.
    None,
    /// A chunk was taken from the reserve, or made: its slot.
    Chunk(u32),
}

/// The layout of the rows of one archetype.
#[derive(Debug)]
pub(super) struct ArchetypeLayout {
    shift: u32,
    groups: Vec<GroupRows>,
    slots: Vec<SlotState>,
    free_slots: Vec<u32>,
    entities: Vec<Vec<EntityHandle>>,
    /// The lists of chunks of the groups that emptied, kept with their room: a group that
    /// comes and goes allocates nothing.
    spare_lists: Vec<Vec<u32>>,
    len: u32,
}

impl ArchetypeLayout {
    /// An empty layout of chunks of `1 << shift` rows.
    pub(super) fn new(shift: u32) -> Self {
        Self {
            shift,
            groups: Vec::new(),
            slots: Vec::new(),
            free_slots: Vec::new(),
            entities: Vec::new(),
            spare_lists: Vec::new(),
            len: 0,
        }
    }

    /// The rows of a chunk.
    fn chunk_rows(&self) -> u32 {
        1 << self.shift
    }

    /// The shift of a row into its slot.
    pub(super) fn shift(&self) -> u32 {
        self.shift
    }

    /// The count of rows.
    pub(super) fn len(&self) -> u32 {
        self.len
    }

    /// The count of slots, used or free.
    pub(super) fn slot_count(&self) -> usize {
        self.slots.len()
    }

    /// The free slots, kept in reserve.
    pub(super) fn free_slots(&self) -> &[u32] {
        &self.free_slots
    }

    /// The group of `key`, by its rank among the groups.
    fn group_rank(&self, key: u128) -> Result<usize, usize> {
        self.groups.binary_search_by_key(&key, |group| group.key)
    }

    /// Takes the next row of the group `key` for `entity`.
    pub(super) fn allocate(
        &mut self,
        key: u128,
        entity: EntityHandle,
    ) -> Result<(Row, SlotTaken), EcsError> {
        let chunk_rows = self.chunk_rows();
        let rank = match self.group_rank(key) {
            Ok(rank) => rank,
            Err(rank) => {
                let chunks = self.spare_lists.pop().unwrap_or_default();
                self.groups.insert(
                    rank,
                    GroupRows {
                        key,
                        chunks,
                        len: 0,
                    },
                );
                rank
            }
        };
        let needs_chunk = self
            .groups
            .get(rank)
            .is_some_and(|group| group.len % chunk_rows == 0);
        let mut taken = SlotTaken::None;
        if needs_chunk {
            let slot = match self.free_slots.pop() {
                Some(slot) => slot,
                None => self.new_slot()?,
            };
            let group = self.groups.get_mut(rank).ok_or(EcsError::NoSuchRow)?;
            let position = u32::try_from(group.chunks.len()).map_err(|_| EcsError::Full)?;
            group.chunks.push(slot);
            if let Some(state) = self.slots.get_mut(slot_index(slot)) {
                *state = SlotState::Used {
                    group: key,
                    position,
                };
            }
            taken = SlotTaken::Chunk(slot);
        }
        let group = self.groups.get_mut(rank).ok_or(EcsError::NoSuchRow)?;
        let in_group = group.len;
        let slot = *group
            .chunks
            .get(usize::try_from(in_group / chunk_rows).unwrap_or(usize::MAX))
            .ok_or(EcsError::NoSuchRow)?;
        let offset = in_group % chunk_rows;
        let row = Row::from_place(RowPlace { slot, offset }, self.shift).ok_or(EcsError::Full)?;
        group.len += 1;
        self.len += 1;
        self.entities
            .get_mut(slot_index(slot))
            .ok_or(EcsError::NoSuchRow)?
            .push(entity);
        Ok((row, taken))
    }

    /// A slot never used before.
    fn new_slot(&mut self) -> Result<u32, EcsError> {
        let slot = u32::try_from(self.slots.len()).map_err(|_| EcsError::Full)?;
        if Row::from_place(
            RowPlace {
                slot,
                offset: self.chunk_rows() - 1,
            },
            self.shift,
        )
        .is_none()
        {
            return Err(EcsError::Full);
        }
        self.slots.push(SlotState::Free);
        self.entities.push(Vec::with_capacity(
            usize::try_from(self.chunk_rows()).unwrap_or(0),
        ));
        Ok(slot)
    }

    /// The last row of the group of `row`, which takes its place when it leaves.
    pub(super) fn last_of_group(&self, row: Row) -> Result<Row, EcsError> {
        let group = self.group_of(row)?;
        let last = group.len.checked_sub(1).ok_or(EcsError::NoSuchRow)?;
        let chunk_rows = self.chunk_rows();
        let slot = *group
            .chunks
            .get(usize::try_from(last / chunk_rows).unwrap_or(usize::MAX))
            .ok_or(EcsError::NoSuchRow)?;
        Row::from_place(
            RowPlace {
                slot,
                offset: last % chunk_rows,
            },
            self.shift,
        )
        .ok_or(EcsError::NoSuchRow)
    }

    /// Frees `row`, the last row of its group taking its place: returns that move, if a row
    /// moved. The columns do the same with `last_of_group`, read before.
    pub(super) fn free(&mut self, row: Row) -> Result<Option<RowMove>, EcsError> {
        let last = self.last_of_group(row)?;
        let shift = self.shift;
        let hole = row.place(shift);
        let last_place = last.place(shift);
        let moved_entity = self
            .entities
            .get_mut(slot_index(last_place.slot))
            .and_then(Vec::pop)
            .ok_or(EcsError::NoSuchRow)?;
        let moved = if row == last {
            None
        } else {
            let place = self
                .entities
                .get_mut(slot_index(hole.slot))
                .and_then(|entities| entities.get_mut(offset_index(hole.offset)))
                .ok_or(EcsError::NoSuchRow)?;
            *place = moved_entity;
            Some(RowMove {
                entity: moved_entity,
                from: last,
                to: row,
            })
        };
        let key = self.group_key_of(row)?;
        let rank = self.group_rank(key).map_err(|_| EcsError::NoSuchRow)?;
        let chunk_rows = self.chunk_rows();
        let group = self.groups.get_mut(rank).ok_or(EcsError::NoSuchRow)?;
        group.len -= 1;
        self.len -= 1;
        if group.len % chunk_rows == 0
            && let Some(slot) = group.chunks.pop()
        {
            if let Some(state) = self.slots.get_mut(slot_index(slot)) {
                *state = SlotState::Free;
            }
            self.free_slots.push(slot);
        }
        if group.len == 0 {
            let emptied = self.groups.remove(rank);
            self.spare_lists.push(emptied.chunks);
        }
        Ok(moved)
    }

    /// The key of the group of `row`.
    fn group_key_of(&self, row: Row) -> Result<u128, EcsError> {
        match self.slots.get(slot_index(row.place(self.shift).slot)) {
            Some(SlotState::Used { group, .. }) => Ok(*group),
            _ => Err(EcsError::NoSuchRow),
        }
    }

    /// The group of `row`.
    fn group_of(&self, row: Row) -> Result<&GroupRows, EcsError> {
        let key = self.group_key_of(row)?;
        let rank = self.group_rank(key).map_err(|_| EcsError::NoSuchRow)?;
        self.groups.get(rank).ok_or(EcsError::NoSuchRow)
    }

    /// The entity at `row`.
    pub(super) fn entity_at(&self, row: Row) -> Result<EntityHandle, EcsError> {
        let place = row.place(self.shift);
        self.entities
            .get(slot_index(place.slot))
            .and_then(|entities| entities.get(offset_index(place.offset)))
            .copied()
            .ok_or(EcsError::NoSuchRow)
    }

    /// The rank of `row` in the archetype: the rows of the groups of smaller keys, then its
    /// rank in its group. The same for any size of chunk.
    pub(super) fn rank_of(&self, row: Row) -> Result<u32, EcsError> {
        let place = row.place(self.shift);
        let (key, position) = match self.slots.get(slot_index(place.slot)) {
            Some(SlotState::Used { group, position }) => (*group, *position),
            _ => return Err(EcsError::NoSuchRow),
        };
        let before: u32 = self
            .groups
            .iter()
            .take_while(|group| group.key < key)
            .map(|group| group.len)
            .sum();
        Ok(before + (position << self.shift) + place.offset)
    }

    /// The chunks in the order of the rows (groups by key, then their chunks), with the count
    /// of rows of each.
    pub(super) fn chunks_in_order(&self, f: &mut dyn FnMut(u32, u32)) {
        let chunk_rows = self.chunk_rows();
        for group in &self.groups {
            let mut left = group.len;
            for &slot in &group.chunks {
                let rows = left.min(chunk_rows);
                f(slot, rows);
                left -= rows;
            }
        }
    }

    /// The groups: their key and their count of rows, by key.
    pub(super) fn groups(&self, f: &mut dyn FnMut(u128, u32)) {
        for group in &self.groups {
            f(group.key, group.len);
        }
    }

    /// Takes `count` more free slots, and the room of a group that holds `chunks` chunks, so
    /// that the rows they hold are placed later without any allocation.
    pub(super) fn reserve_slots(&mut self, count: u32, chunks: u32) -> Result<(), EcsError> {
        self.free_slots
            .reserve(usize::try_from(count).map_err(|_| EcsError::Full)?);
        for _ in 0..count {
            let slot = self.new_slot()?;
            self.free_slots.push(slot);
        }
        let chunks = usize::try_from(chunks).map_err(|_| EcsError::Full)?;
        if self.groups.is_empty() {
            self.groups.reserve(1);
            match self.spare_lists.last_mut() {
                Some(list) => list.reserve(chunks),
                None => self.spare_lists.push(Vec::with_capacity(chunks)),
            }
        }
        Ok(())
    }

    /// The bytes of the table of entities of the layout.
    pub(super) fn bytes(&self) -> u64 {
        let entities: usize = self
            .entities
            .iter()
            .map(|entities| {
                entities
                    .capacity()
                    .saturating_mul(size_of::<EntityHandle>())
            })
            .sum();
        u64::try_from(entities).unwrap_or(u64::MAX)
    }
}

/// A slot as an index.
fn slot_index(slot: u32) -> usize {
    usize::try_from(slot).unwrap_or(usize::MAX)
}

/// An offset as an index.
fn offset_index(offset: u32) -> usize {
    usize::try_from(offset).unwrap_or(usize::MAX)
}
