//! Where the rows of an archetype are: its chunks (slots shared by every column of the
//! archetype), its groups (one series of chunks per value of its group key; a single group
//! when it carries none), and the entity of each row. A row is a slot and an offset packed in
//! 32 bits; its rank in the archetype — (group, rank in the group) — never depends on the
//! size of the chunks.
//!
//! Private to the storage.

use core::sync::atomic::{AtomicU64, Ordering};

use t3dd_alloc::MemoryAccount;

use crate::entity::EntityHandle;
use crate::registry::error::EcsError;
use crate::room_to_free::{Counted, RoomToFree};
use crate::storage::{Row, RowMove, RowPlace, as_index};

/// The list of entities of a slot a trim gave up, counted in its account until freed.
pub(super) type EntityList = Counted<Vec<EntityHandle>>;

/// The rows of one group: its chunks, in order, and its count of rows. The rows of a group
/// are dense: only its last chunk is partial.
#[derive(Debug)]
struct GroupRows {
    key: u128,
    chunks: Vec<u32>,
    len: u32,
}

impl GroupRows {
    /// The chunks of the group from its chunk `skip`, each with its count of rows (chunks of
    /// `chunk_rows` rows, the last one partial), until `f` says to stop; whether `f` never
    /// did. The chunks before `skip` are not read.
    fn chunks_from(&self, skip: u32, chunk_rows: u32, mut f: impl FnMut(u32, u32) -> bool) -> bool {
        let mut left = self.len.saturating_sub(skip.saturating_mul(chunk_rows));
        for &slot in self.chunks.get(as_index(skip)..).unwrap_or(&[]) {
            let rows = left.min(chunk_rows);
            if !f(slot, rows) {
                return false;
            }
            left -= rows;
        }
        true
    }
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

/// The bytes of the columns of the chunks that hold rows, and those of the rows they hold
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 25 points 3 and 31 (i)): the rows left empty in the last
/// chunks are their difference.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Tail {
    /// The bytes of the columns of the chunks that hold rows, without those kept in reserve.
    pub(crate) used: u64,
    /// The bytes of the columns of the rows living in them.
    pub(crate) live: u64,
}

impl Tail {
    /// The bytes of the rows left empty: the room past the rows of the last chunk of each
    /// group, the one chunk of a group that is partial.
    pub(crate) const fn empty(&self) -> u64 {
        self.used.saturating_sub(self.live)
    }
}

/// The layout of the rows of one archetype.
#[derive(Debug)]
pub(super) struct ArchetypeLayout {
    shift: u32,
    /// The bytes of a row in the columns of the archetype: what a row left empty costs.
    row_bytes: u64,
    groups: Vec<GroupRows>,
    /// The counts of rows of the groups, summed by ranges (a tree of partial sums, by the rank
    /// of the group): the rows of the groups before one, in a logarithmic count of reads, kept
    /// up to date by each row taken or freed.
    row_sums: PartialSums,
    /// The counts of chunks of the groups, summed the same way: where the chunk of a rank in
    /// the order of the rows is, kept up to date by each chunk taken or freed.
    chunk_sums: PartialSums,
    /// The chunks that hold rows, kept up to date.
    used_chunks: u32,
    slots: Vec<SlotState>,
    /// The free slots, kept in reserve: the last one is taken first.
    free_slots: Vec<u32>,
    /// The entity of each row, by slot: the room of a whole chunk while the slot holds memory,
    /// none once `trim` gave it back.
    entities: Vec<Vec<EntityHandle>>,
    /// The lists of chunks of the groups that emptied, kept with their room: a group that
    /// comes and goes allocates nothing. Emptied by `trim`.
    spare_lists: Vec<Vec<u32>>,
    /// The lists of chunks reserved for groups not made yet, by their key (`reserve_rows`):
    /// each new group finds its own.
    reserved_lists: Vec<(u128, Vec<u32>)>,
    /// The free slots promised to the reservations not used yet: a second reservation adds
    /// its own slots instead of counting those of the first.
    promised: u32,
    len: u32,
    /// The memory account the lists of entities of the slots are counted in, one block each.
    account: MemoryAccount,
}

impl ArchetypeLayout {
    /// An empty layout of chunks of `1 << shift` rows of `row_bytes` bytes in the columns, its
    /// blocks counted in `account`.
    pub(super) fn new(shift: u32, row_bytes: u64, account: MemoryAccount) -> Self {
        Self {
            shift,
            row_bytes,
            groups: Vec::new(),
            row_sums: PartialSums::default(),
            chunk_sums: PartialSums::default(),
            used_chunks: 0,
            slots: Vec::new(),
            free_slots: Vec::new(),
            entities: Vec::new(),
            spare_lists: Vec::new(),
            reserved_lists: Vec::new(),
            promised: 0,
            len: 0,
            account,
        }
    }

    /// The rows of a chunk.
    fn chunk_rows(&self) -> u32 {
        1 << self.shift
    }

    /// The bytes of the list of entities of a slot that holds memory.
    fn entities_bytes(&self) -> usize {
        as_index(self.chunk_rows()).saturating_mul(size_of::<EntityHandle>())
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

    /// The free slots that hold memory a trim keeps, of a reserve of `keep` per column: at
    /// least the chunks a reservation promised (`reserve_rows`), so that the batch it announced
    /// makes none in the frame (`003-architecture-crates-identites-et-stockage.md` precision 23 point 9). The one rule of both trims.
    pub(super) fn kept_in_reserve(&self, keep: u32) -> usize {
        usize::try_from(keep.max(self.promised)).unwrap_or(usize::MAX)
    }

    /// The free slots that hold memory past the reserve of `keep` (and at least the chunks a
    /// reservation promised, `reserve_rows`), from the end of the list: the slots the next
    /// rows take are kept. What the trim of one store may give back.
    pub(super) fn spare_past(&self, keep: u32) -> impl Iterator<Item = u32> + '_ {
        let keep = self.kept_in_reserve(keep);
        self.free_slots
            .iter()
            .rev()
            .copied()
            .filter(|&slot| self.holds_memory(slot))
            .skip(keep)
    }

    /// Whether a trim keeping a reserve of `keep` has anything to give back: a free slot that
    /// holds memory past the reserve, or room kept for the lists of groups that emptied.
    pub(super) fn has_spare(&self, keep: u32) -> bool {
        self.spare_lists.capacity() > 0 || self.spare_past(keep).next().is_some()
    }

    /// The group of `key`, by its rank among the groups.
    fn group_rank(&self, key: u128) -> Result<usize, usize> {
        self.groups.binary_search_by_key(&key, |group| group.key)
    }

    /// Takes the next row of the group `key` for `entity`. Everything that can fail is done
    /// before anything changes: a refusal leaves the layout as it was (a slot made goes to
    /// the reserve).
    pub(super) fn allocate(
        &mut self,
        key: u128,
        entity: EntityHandle,
        made: &AtomicU64,
    ) -> Result<(Row, SlotTaken), EcsError> {
        let chunk_rows = self.chunk_rows();
        let found = self.group_rank(key);
        // The rows of the group, its count of chunks, and the chunk its next row falls in.
        let (in_group, chunk_count, next_chunk) = match found {
            Ok(rank) => {
                let group = self.groups.get(rank).ok_or(EcsError::NoSuchRow)?;
                let next = group.chunks.get(as_index(group.len / chunk_rows)).copied();
                (group.len, group.chunks.len(), next)
            }
            Err(_) => (0, 0, None),
        };
        let needs_chunk = in_group % chunk_rows == 0;
        let position = u32::try_from(chunk_count).map_err(|_| EcsError::ColumnFull)?;
        if needs_chunk && self.free_slots.is_empty() {
            let slot = self.new_slot(made)?;
            self.free_slots.push(slot);
        }
        let slot = if needs_chunk {
            *self.free_slots.last().ok_or(EcsError::NoSuchRow)?
        } else {
            next_chunk.ok_or(EcsError::NoSuchRow)?
        };
        let offset = in_group % chunk_rows;
        let row =
            Row::from_place(RowPlace { slot, offset }, self.shift).ok_or(EcsError::ColumnFull)?;
        // Nothing fails past this point.
        let mut taken = SlotTaken::None;
        if needs_chunk {
            self.free_slots.pop();
            self.promised = self.promised.saturating_sub(1);
            self.hold_entities(slot);
            taken = SlotTaken::Chunk(slot);
        }
        let rank = match found {
            Ok(rank) => rank,
            Err(rank) => {
                let reserved = self
                    .reserved_lists
                    .iter()
                    .position(|(reserved, _)| *reserved == key);
                let chunks = match reserved {
                    Some(at) => self.reserved_lists.swap_remove(at).1,
                    None => self.spare_lists.pop().unwrap_or_default(),
                };
                self.groups.insert(
                    rank,
                    GroupRows {
                        key,
                        chunks,
                        len: 0,
                    },
                );
                self.rebuild_sums();
                rank
            }
        };
        if let Some(group) = self.groups.get_mut(rank) {
            if needs_chunk {
                group.chunks.push(slot);
                self.chunk_sums.add(rank, true);
                self.used_chunks += 1;
                if let Some(state) = self.slots.get_mut(as_index(slot)) {
                    *state = SlotState::Used {
                        group: key,
                        position,
                    };
                }
            }
            group.len += 1;
        }
        self.len += 1;
        self.row_sums.add(rank, true);
        if let Some(entities) = self.entities.get_mut(as_index(slot)) {
            entities.push(entity);
        }
        Ok((row, taken))
    }

    /// A slot never used before, holding no memory yet, counted in `made` (the chunks made by
    /// every layout of the world) as soon as it exists: every path that opens a chunk passes
    /// here (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 7).
    fn new_slot(&mut self, made: &AtomicU64) -> Result<u32, EcsError> {
        let slot = u32::try_from(self.slots.len()).map_err(|_| EcsError::ColumnFull)?;
        if Row::from_place(
            RowPlace {
                slot,
                offset: self.chunk_rows() - 1,
            },
            self.shift,
        )
        .is_none()
        {
            return Err(EcsError::ColumnFull);
        }
        self.slots.push(SlotState::Free);
        self.entities.push(Vec::new());
        // Grown inside a change of structure, which holds the layouts alone, and read after it:
        // the borrow of the layouts orders it, no more is needed.
        made.fetch_add(1, Ordering::Relaxed);
        Ok(slot)
    }

    /// Gives the list of entities of `slot` the room of a whole chunk, if it holds none.
    fn hold_entities(&mut self, slot: u32) {
        let rows = as_index(self.chunk_rows());
        let bytes = self.entities_bytes();
        if let Some(entities) = self.entities.get_mut(as_index(slot))
            && entities.capacity() == 0
        {
            entities.reserve_exact(rows);
            self.account.block_taken(bytes);
        }
    }

    /// Whether the free `slot` holds memory.
    pub(super) fn holds_memory(&self, slot: u32) -> bool {
        self.entities
            .get(as_index(slot))
            .is_some_and(|entities| entities.capacity() > 0)
    }

    /// Gives up the list of entities of the free `slot`, pushed in `lists`; returns its bytes.
    pub(super) fn release_slot(&mut self, slot: u32, lists: &mut Vec<EntityList>) -> u64 {
        let bytes = self.entities_bytes();
        let Some(entities) = self.entities.get_mut(as_index(slot)) else {
            return 0;
        };
        if entities.capacity() == 0 {
            return 0;
        }
        let list = core::mem::take(entities);
        lists.push(Counted::new(list, self.account, bytes));
        u64::try_from(bytes).unwrap_or(u64::MAX)
    }

    /// Gives back the lists of chunks kept for the groups that emptied; returns the bytes
    /// given up.
    pub(super) fn release_spare_lists(&mut self, gone: &mut RoomToFree) -> u64 {
        let bytes = spare_lists_bytes(&self.spare_lists);
        if bytes > 0 {
            gone.keep(core::mem::take(&mut self.spare_lists));
        }
        bytes
    }

    /// The last row of the group of `row`, which takes its place when it leaves.
    pub(super) fn last_of_group(&self, row: Row) -> Result<Row, EcsError> {
        let group = self.group_of(row)?;
        let last = group.len.checked_sub(1).ok_or(EcsError::NoSuchRow)?;
        let chunk_rows = self.chunk_rows();
        let slot = *group
            .chunks
            .get(as_index(last / chunk_rows))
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

    /// Frees `row`, `last` (its `last_of_group`, read before the columns did the same) taking
    /// its place: returns that move, if a row moved.
    /// Returns too whether a chunk went to the reserve with it.
    pub(super) fn free(
        &mut self,
        row: Row,
        last: Row,
    ) -> Result<(Option<RowMove>, bool), EcsError> {
        let rank = self.group_rank_of(row)?;
        let shift = self.shift;
        let hole = row.place(shift);
        let last_place = last.place(shift);
        let moved_entity = self
            .entities
            .get_mut(as_index(last_place.slot))
            .and_then(Vec::pop)
            .ok_or(EcsError::NoSuchRow)?;
        let moved = if row == last {
            None
        } else {
            let place = self
                .entities
                .get_mut(as_index(hole.slot))
                .and_then(|entities| entities.get_mut(as_index(hole.offset)))
                .ok_or(EcsError::NoSuchRow)?;
            *place = moved_entity;
            Some(RowMove {
                entity: moved_entity,
                from: last,
                to: row,
            })
        };
        let chunk_rows = self.chunk_rows();
        let group = self.groups.get_mut(rank).ok_or(EcsError::NoSuchRow)?;
        group.len -= 1;
        self.len -= 1;
        let mut chunk_freed = false;
        if group.len % chunk_rows == 0
            && let Some(slot) = group.chunks.pop()
        {
            if let Some(state) = self.slots.get_mut(as_index(slot)) {
                *state = SlotState::Free;
            }
            self.free_slots.push(slot);
            self.used_chunks -= 1;
            chunk_freed = true;
        }
        if group.len == 0 {
            let emptied = self.groups.remove(rank);
            self.spare_lists.push(emptied.chunks);
            self.rebuild_sums();
        } else {
            self.row_sums.add(rank, false);
            if chunk_freed {
                self.chunk_sums.add(rank, false);
            }
        }
        Ok((moved, chunk_freed))
    }

    /// Makes the partial sums of rows and of chunks again from the groups, when a group comes
    /// or goes. Their room is kept: no allocation once the groups have come.
    fn rebuild_sums(&mut self) {
        self.row_sums
            .rebuild(self.groups.iter().map(|group| group.len));
        self.chunk_sums.rebuild(
            self.groups
                .iter()
                .map(|group| t3dd_base::saturated_u32(group.chunks.len())),
        );
    }

    /// Empties the layout at once, every row freed without a move (a destruction of the whole
    /// archetype, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/009-operations-en-masse-et-plateformes.md §3.19): its chunks go to the reserve, the last chunk of the
    /// last group first, so that the next rows take the first chunk again; the lists of the
    /// groups are kept with their room.
    pub(super) fn clear(&mut self) {
        for group in self.groups.drain(..).rev() {
            for &slot in group.chunks.iter().rev() {
                if let Some(state) = self.slots.get_mut(as_index(slot)) {
                    *state = SlotState::Free;
                }
                if let Some(entities) = self.entities.get_mut(as_index(slot)) {
                    entities.clear();
                }
                self.free_slots.push(slot);
            }
            let mut chunks = group.chunks;
            chunks.clear();
            self.spare_lists.push(chunks);
        }
        self.used_chunks = 0;
        self.len = 0;
        self.rebuild_sums();
    }

    /// The key of the group of `row`.
    pub(super) fn group_key_of(&self, row: Row) -> Result<u128, EcsError> {
        match self.slots.get(as_index(row.place(self.shift).slot)) {
            Some(SlotState::Used { group, .. }) => Ok(*group),
            _ => Err(EcsError::NoSuchRow),
        }
    }

    /// The rank of the group of `row` among the groups.
    fn group_rank_of(&self, row: Row) -> Result<usize, EcsError> {
        let key = self.group_key_of(row)?;
        self.group_rank(key).map_err(|_| EcsError::NoSuchRow)
    }

    /// The group of `row`.
    fn group_of(&self, row: Row) -> Result<&GroupRows, EcsError> {
        self.groups
            .get(self.group_rank_of(row)?)
            .ok_or(EcsError::NoSuchRow)
    }

    /// The entity at `row`.
    pub(super) fn entity_at(&self, row: Row) -> Result<EntityHandle, EcsError> {
        let place = row.place(self.shift);
        self.entities
            .get(as_index(place.slot))
            .and_then(|entities| entities.get(as_index(place.offset)))
            .copied()
            .ok_or(EcsError::NoSuchRow)
    }

    /// The rank of `row` in the archetype: the rows of the groups of smaller keys, then its
    /// rank in its group. The same for any size of chunk; a logarithmic count of reads in the
    /// count of groups.
    pub(super) fn rank_of(&self, row: Row) -> Result<u32, EcsError> {
        let place = row.place(self.shift);
        let (key, position) = match self.slots.get(as_index(place.slot)) {
            Some(SlotState::Used { group, position }) => (*group, *position),
            _ => return Err(EcsError::NoSuchRow),
        };
        let rank = self.group_rank(key).map_err(|_| EcsError::NoSuchRow)?;
        Ok(self.row_sums.before(rank) + (position << self.shift) + place.offset)
    }

    /// The chunks in the order of the rows (groups by key, then their chunks), with the count
    /// of rows of each.
    pub(super) fn chunks_in_order(&self, f: &mut dyn FnMut(u32, u32)) {
        self.chunks_from(0, &mut |slot, rows| {
            f(slot, rows);
            true
        });
    }

    /// The groups: their key and their count of rows, by key.
    pub(super) fn groups(&self, f: &mut dyn FnMut(u128, u32)) {
        for group in &self.groups {
            f(group.key, group.len);
        }
    }

    /// The chunks that hold rows: the count of chunks of the groups, kept up to date.
    pub(super) fn used_chunks(&self) -> u32 {
        self.used_chunks
    }

    /// The chunk that holds the row of rank `rank` in the order of the rows (groups by key,
    /// then their rows), by its rank in the order of the chunks (`chunks_from`), and the row in
    /// it: the group found in the partial sums of rows, the chunks before it in those of chunks,
    /// so a logarithmic count of reads in the count of groups. The rows of a group are dense:
    /// its chunk of rank `k` holds its rows from `k` chunks of rows. `None` at or past the rows.
    pub(super) fn chunk_at_rank(&self, rank: u32) -> Option<(u32, u32)> {
        if rank >= self.len {
            return None;
        }
        let (group, before) = self.row_sums.find(rank);
        let within = rank - before;
        let chunk = self
            .chunk_sums
            .before(group)
            .saturating_add(within >> self.shift);
        Some((chunk, within & (self.chunk_rows() - 1)))
    }

    /// The bytes of a row in its columns.
    pub(super) fn row_bytes(&self) -> u64 {
        self.row_bytes
    }

    /// The bytes of a chunk in its columns.
    pub(super) fn chunk_bytes(&self) -> u64 {
        self.row_bytes << self.shift
    }

    /// The bytes of its chunks that hold rows and of the rows they hold, from the counts kept
    /// up to date, without a walk: what a reader of each archetype asks for, at its demand.
    pub(super) fn tail(&self) -> Tail {
        Tail {
            used: u64::from(self.used_chunks).saturating_mul(self.chunk_bytes()),
            live: u64::from(self.len).saturating_mul(self.row_bytes),
        }
    }

    /// Exchanges the rows of `self` and `other` (of the same rows per chunk), each keeping the
    /// bytes of its own rows: the rows of one become those of the other, without a move.
    pub(super) fn exchange_rows(&mut self, other: &mut Self) {
        core::mem::swap(self, other);
        core::mem::swap(&mut self.row_bytes, &mut other.row_bytes);
    }

    /// The chunks in the order of the rows from the chunk of rank `first` in that order, with
    /// the count of rows of each, until `f` says to stop: the group of that chunk found in the
    /// partial sums of chunks (a logarithmic count of reads), the groups before it never read.
    pub(super) fn chunks_from(&self, first: u32, f: &mut dyn FnMut(u32, u32) -> bool) {
        let chunk_rows = self.chunk_rows();
        let (rank, before) = self.chunk_sums.find(first);
        let mut skip = first.saturating_sub(before);
        for group in self.groups.get(rank..).unwrap_or(&[]) {
            if !group.chunks_from(skip, chunk_rows, &mut *f) {
                return;
            }
            skip = 0;
        }
    }

    /// The chunks of the group of key `key` from the chunk of rank `first` in the order of the
    /// rows of the archetype, each with its rank in that order and its count of rows, until
    /// `f` says to stop; nothing when the archetype has no such group. The chunks of the group
    /// before `first` are not read.
    pub(super) fn group_chunks(
        &self,
        key: u128,
        first: u32,
        f: &mut dyn FnMut(u32, u32, u32) -> bool,
    ) {
        let Ok(rank) = self.group_rank(key) else {
            return;
        };
        let Some(group) = self.groups.get(rank) else {
            return;
        };
        let chunk_rows = self.chunk_rows();
        let before = self.chunk_sums.before(rank);
        let skip = first.saturating_sub(before);
        let mut at = before.saturating_add(skip);
        group.chunks_from(skip, chunk_rows, |slot, rows| {
            let kept = f(at, slot, rows);
            at = at.saturating_add(1);
            kept
        });
    }

    /// The first group of a key greater than `after` (any key when `None`), and its count of
    /// rows: a search in the groups, sorted by key.
    pub(super) fn next_group(&self, after: Option<u128>) -> Option<(u128, u32)> {
        let at = match after {
            None => 0,
            Some(key) => self.groups.partition_point(|group| group.key <= key),
        };
        self.groups.get(at).map(|group| (group.key, group.len))
    }

    /// The count of rows of the group of key `key`, if the archetype has it.
    pub(super) fn group_len(&self, key: u128) -> Option<u32> {
        let rank = self.group_rank(key).ok()?;
        self.groups.get(rank).map(|group| group.len)
    }

    /// The entities of the rows of the chunk `slot`, in the order of its rows.
    pub(super) fn chunk_entities(&self, slot: u32) -> &[EntityHandle] {
        self.entities.get(as_index(slot)).map_or(&[], Vec::as_slice)
    }

    /// Reserves `chunks` chunks for the group of key `group` (zero: the group of an archetype
    /// without a group key): free slots past those already promised, and the room of the
    /// list of chunks of the group, so that the rows they hold are placed later without any
    /// allocation. Returns the free slots promised, which the columns fill.
    pub(super) fn reserve_chunks(
        &mut self,
        chunks: u32,
        group: u128,
        made: &AtomicU64,
    ) -> Result<&[u32], EcsError> {
        let free = t3dd_base::saturated_u32(self.free_slots.len());
        let unpromised = free.saturating_sub(self.promised);
        self.reserve_slots(chunks.saturating_sub(unpromised), chunks, group, made)?;
        self.promised = self.promised.saturating_add(chunks);
        Ok(self.hold_next_free(self.promised))
    }

    /// Takes `count` more free slots, and the room of `chunks` more chunks in the group of key
    /// `group`.
    fn reserve_slots(
        &mut self,
        count: u32,
        chunks: u32,
        group: u128,
        made: &AtomicU64,
    ) -> Result<(), EcsError> {
        self.free_slots
            .reserve(usize::try_from(count).map_err(|_| EcsError::ColumnFull)?);
        for _ in 0..count {
            let slot = self.new_slot(made)?;
            self.free_slots.push(slot);
        }
        let chunks = usize::try_from(chunks).map_err(|_| EcsError::ColumnFull)?;
        match self.group_rank(group) {
            Ok(rank) => {
                if let Some(group) = self.groups.get_mut(rank) {
                    group.chunks.reserve(chunks);
                }
            }
            Err(_) => {
                match self
                    .reserved_lists
                    .iter_mut()
                    .find(|(reserved, _)| *reserved == group)
                {
                    Some((_, list)) => list.reserve(chunks),
                    None => self
                        .reserved_lists
                        .push((group, Vec::with_capacity(chunks))),
                }
                // Room for every group reserved and not made yet.
                let pending = self.reserved_lists.len();
                self.groups.reserve(pending);
                self.row_sums.reserve(pending);
                self.chunk_sums.reserve(pending);
            }
        }
        Ok(())
    }

    /// The `wanted` free slots the next chunks will take (the last of the reserve), each
    /// holding the room of its list of entities.
    fn hold_next_free(&mut self, wanted: u32) -> &[u32] {
        let start = self.free_slots.len().saturating_sub(as_index(wanted));
        for at in start..self.free_slots.len() {
            if let Some(&slot) = self.free_slots.get(at) {
                self.hold_entities(slot);
            }
        }
        self.free_slots.get(start..).unwrap_or(&[])
    }

    /// The bytes every list of the layout holds, by its room (capacity, not length): the groups
    /// and the list of chunks of each, the two trees of partial sums, the states of the slots
    /// and the free ones, the entities of the rows with their list of lists, the lists kept for
    /// the groups that emptied and those reserved for groups not made yet, each with its list.
    pub(super) fn bytes(&self) -> u64 {
        use crate::held::held_by;
        let groups = self
            .groups
            .iter()
            .map(|group| held_by(&group.chunks))
            .fold(held_by(&self.groups), u64::saturating_add);
        let entities = self
            .entities
            .iter()
            .map(held_by)
            .fold(held_by(&self.entities), u64::saturating_add);
        let reserved = self
            .reserved_lists
            .iter()
            .map(|(_, chunks)| held_by(chunks))
            .fold(held_by(&self.reserved_lists), u64::saturating_add);
        [
            groups,
            held_by(&self.row_sums.0),
            held_by(&self.chunk_sums.0),
            held_by(&self.slots),
            held_by(&self.free_slots),
            entities,
            spare_lists_bytes(&self.spare_lists),
            reserved,
        ]
        .into_iter()
        .fold(0, u64::saturating_add)
    }
}

/// Counts by rank, summed by ranges (a tree of partial sums): the sum of the counts before a
/// rank, and the rank where a running sum passes a value, each in a logarithmic count of
/// reads; one count changed by one in as many writes.
#[derive(Debug, Default)]
struct PartialSums(Vec<u32>);

impl PartialSums {
    /// Makes the sums again from the counts `counts`, by rank. The room is kept.
    fn rebuild(&mut self, counts: impl Iterator<Item = u32>) {
        self.0.clear();
        self.0.extend(counts);
        let count = self.0.len();
        for at in 1..=count {
            let parent = at + at.isolate_lowest_one();
            if parent <= count {
                let child = self.0.get(at - 1).copied().unwrap_or(0);
                if let Some(sum) = self.0.get_mut(parent - 1) {
                    *sum += child;
                }
            }
        }
    }

    /// Room for `more` ranks, so that a rebuild with them allocates nothing.
    fn reserve(&mut self, more: usize) {
        self.0.reserve(more);
    }

    /// Adds one to the count of `rank` (`grow`), or takes one away.
    fn add(&mut self, rank: usize, grow: bool) {
        let mut at = rank.saturating_add(1);
        while let Some(sum) = at.checked_sub(1).and_then(|index| self.0.get_mut(index)) {
            if grow {
                *sum += 1;
            } else {
                *sum -= 1;
            }
            at += at.isolate_lowest_one();
        }
    }

    /// The sum of the counts of the ranks before `rank`.
    fn before(&self, rank: usize) -> u32 {
        let mut at = rank;
        let mut total = 0_u32;
        while at > 0 {
            total += self.0.get(at - 1).copied().unwrap_or(0);
            at -= at.isolate_lowest_one();
        }
        total
    }

    /// The rank whose count holds the unit of rank `target` in the running sum, and the sum
    /// of the counts before it; past the last unit, the count of ranks.
    fn find(&self, target: u32) -> (usize, u32) {
        let count = self.0.len();
        let mut rank = 0_usize;
        let mut before = 0_u32;
        let mut step = match count.checked_ilog2() {
            Some(log) => 1_usize << log,
            None => 0,
        };
        while step > 0 {
            let next = rank + step;
            if next <= count
                && let Some(&sum) = self.0.get(next - 1)
                && before + sum <= target
            {
                rank = next;
                before += sum;
            }
            step >>= 1;
        }
        (rank, before)
    }
}

/// The bytes of the lists kept for the groups that emptied, with the room of their list.
fn spare_lists_bytes(lists: &Vec<Vec<u32>>) -> u64 {
    lists
        .iter()
        .map(crate::held::held_by)
        .fold(crate::held::held_by(lists), u64::saturating_add)
}

impl Drop for ArchetypeLayout {
    /// The lists of entities still held go back to the account with the layout.
    fn drop(&mut self) {
        let bytes = self.entities_bytes();
        for entities in &self.entities {
            if entities.capacity() > 0 {
                self.account.block_given_back(bytes);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The bytes the heap holds for `layout` at the end of `build`, which makes it from nothing:
    /// what the heap gave and did not take back while it ran.
    fn heap_held_by(
        build: impl FnOnce() -> Result<ArchetypeLayout, EcsError>,
    ) -> Result<(ArchetypeLayout, u64), EcsError> {
        let mut built = None;
        let held = allocation_counter::measure(|| built = Some(build())).bytes_current;
        let layout = built.unwrap_or_else(|| panic!("the build runs inside the measure"))?;
        let held = u64::try_from(held).unwrap_or_else(|_| {
            panic!("the build took back {held} bytes more than it was given: it made nothing")
        });
        Ok((layout, held))
    }

    #[test]
    fn the_bytes_of_a_layout_are_what_the_heap_holds_for_it() -> Result<(), EcsError> {
        let account = t3dd_alloc::declare_account("test.ecs.layout_bytes")
            .map_err(|_| EcsError::NoMemoryAccount)?;
        let made = AtomicU64::new(0);
        let (layout, held) = heap_held_by(|| {
            // Chunks of four rows: three groups, the second of two chunks.
            let mut layout = ArchetypeLayout::new(2, 4, account);
            let mut rows = Vec::new();
            for (key, count) in [(1_u128, 3), (5, 6), (9, 1)] {
                for _ in 0..count {
                    rows.push((key, layout.allocate(key, EntityHandle::DANGLING, &made)?.0));
                }
            }
            // The group 9 empties: its list of chunks is kept for the next group.
            for &(key, row) in rows.iter().rev().filter(|(key, _)| *key == 9) {
                let last = layout.last_of_group(row)?;
                layout.free(row, last)?;
                assert_eq!(layout.group_len(key), None);
            }
            drop(rows);
            // A group not made yet has its chunks reserved, and its list of them.
            layout.reserve_chunks(2, 12, &made)?;
            // Room past the length, made sure of rather than left to the growth of a list.
            layout.entities.reserve(1);
            layout.slots.reserve(1);
            Ok(layout)
        })?;
        assert!(!layout.spare_lists.is_empty() && !layout.reserved_lists.is_empty());
        // Lists whose room passes their length: their room is what is counted.
        assert!(layout.entities.capacity() > layout.entities.len());
        assert!(layout.slots.capacity() > layout.slots.len());
        assert_eq!(layout.bytes(), held);
        Ok(())
    }

    #[test]
    fn partial_sums_find_the_rank_of_a_unit() {
        let counts = [2_u32, 1, 3, 1, 1, 2, 4];
        let mut sums = PartialSums::default();
        sums.rebuild(counts.iter().copied());
        // Each unit of the running sum, against a walk of the counts.
        let mut target = 0_u32;
        for (rank, &count) in counts.iter().enumerate() {
            assert_eq!(sums.before(rank), target);
            for _ in 0..count {
                assert_eq!(sums.find(target), (rank, sums.before(rank)));
                target += 1;
            }
        }
        assert_eq!(sums.find(target), (counts.len(), target));
        // One count changed: the sums after it follow.
        sums.add(2, false);
        assert_eq!(sums.before(3), 5);
        assert_eq!(sums.find(5), (3, 5));
        assert_eq!(PartialSums::default().find(0), (0, 0));
    }

    #[test]
    fn the_chunk_of_a_rank_is_the_one_the_walk_of_the_chunks_gives() -> Result<(), EcsError> {
        let account = t3dd_alloc::declare_account("test.ecs.chunk_at_rank")
            .map_err(|_| EcsError::NoMemoryAccount)?;
        let made = AtomicU64::new(0);
        // Chunks of four rows; three groups taken in turn, each with a partial last chunk.
        let mut layout = ArchetypeLayout::new(2, 4, account);
        let sizes = [(1_u128, 3_u32), (5, 13), (9, 6)];
        for row in 0..13 {
            for &(key, size) in &sizes {
                if row < size {
                    layout.allocate(key, EntityHandle::DANGLING, &made)?;
                }
            }
        }
        // Each rank of the archetype, against the chunks in the order of the rows.
        let mut expected = Vec::new();
        let mut chunk = 0_u32;
        layout.chunks_in_order(&mut |_, rows| {
            for row in 0..rows {
                expected.push(Some((chunk, row)));
            }
            chunk += 1;
        });
        let found: Vec<_> = (0..layout.len())
            .map(|rank| layout.chunk_at_rank(rank))
            .collect();
        assert_eq!(found, expected);
        assert_eq!(found.len(), 22);
        assert_eq!(layout.chunk_at_rank(layout.len()), None);
        Ok(())
    }

    /// A group as a test writes it: its key, then the ranks in the archetype, the slots and the
    /// rows of its chunks.
    type GroupWritten = (u128, &'static [u32], &'static [u32], &'static [u32]);

    /// The chunks of the group of `key` from the rank `first`, each with its rank, its slot
    /// and its rows, walked to the end.
    fn group_from(layout: &ArchetypeLayout, key: u128, first: u32) -> Vec<(u32, u32, u32)> {
        let mut seen = Vec::new();
        layout.group_chunks(key, first, &mut |at, slot, rows| {
            seen.push((at, slot, rows));
            true
        });
        seen
    }

    #[test]
    fn the_chunks_of_a_group_start_at_the_rank_asked() -> Result<(), EcsError> {
        let account = t3dd_alloc::declare_account("test.ecs.group_chunks")
            .map_err(|_| EcsError::NoMemoryAccount)?;
        let made = AtomicU64::new(0);
        // Chunks of four rows; three groups whose rows are taken in turn, so that their
        // chunks are not in the order of their slots: a group of one partial chunk, one of
        // four chunks whose last holds one row, one of two full chunks.
        let mut layout = ArchetypeLayout::new(2, 4, account);
        let sizes = [(1_u128, 3_u32), (5, 13), (9, 8)];
        for row in 0..13 {
            for &(key, size) in &sizes {
                if row < size {
                    layout.allocate(key, EntityHandle::DANGLING, &made)?;
                }
            }
        }
        let used = layout.used_chunks();
        assert_eq!(used, 7);
        // The groups by key: their ranks in the archetype, the slots of their chunks (made in
        // the order the rows were taken) and the rows of each chunk.
        let groups: [GroupWritten; 3] = [
            (1, &[0], &[0], &[3]),
            (5, &[1, 2, 3, 4], &[1, 3, 5, 6], &[4, 4, 4, 1]),
            (9, &[5, 6], &[2, 4], &[4, 4]),
        ];
        for (key, ranks, slots, rows) in groups {
            let whole: Vec<_> = ranks
                .iter()
                .zip(slots)
                .zip(rows)
                .map(|((&at, &slot), &count)| (at, slot, count))
                .collect();
            assert_eq!(group_from(&layout, key, 0), whole, "group {key}");
            // From every rank of the archetype, and past its last: the chunks of the group at
            // that rank or after it, the same ranks, slots and rows.
            for first in 0..used + 2 {
                let expected: Vec<_> = whole
                    .iter()
                    .copied()
                    .filter(|&(at, _, _)| at >= first)
                    .collect();
                assert_eq!(
                    group_from(&layout, key, first),
                    expected,
                    "group {key} from {first}"
                );
                // Stopped after each chunk: the chunks before the stop, nothing past it.
                for stop in 1..=expected.len() {
                    let mut kept = Vec::new();
                    layout.group_chunks(key, first, &mut |at, slot, rows| {
                        kept.push((at, slot, rows));
                        kept.len() < stop
                    });
                    assert_eq!(kept, expected.get(..stop).unwrap_or_default());
                }
            }
        }
        // A key the archetype does not have: nothing.
        assert!(group_from(&layout, 2, 0).is_empty());
        Ok(())
    }
}
