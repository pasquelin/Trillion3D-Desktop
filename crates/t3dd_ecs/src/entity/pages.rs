//! A table indexed by the index of an entity, in pages of one memory page of the machine
//! (`page / 4` entries of 4 bytes), each made at the first entry of its page and given back at
//! `trim` once empty: what the keyed stores and the stores of pairs index their entities with.

use t3dd_alloc::MemoryAccount;

use crate::room_to_free::{Counted, RoomToFree};

/// Fixed (structure): the bytes of an entry, a `u32`; its size fits a `u32`, checked when the
/// crate compiles.
const ENTRY_BYTES: u32 = t3dd_base::exact_u32_of_usize(size_of::<u32>());

/// Fixed (structure): the value of an empty entry, zero, the value a page made on demand
/// holds in every entry.
const EMPTY: u32 = 0;

/// A table of `u32` by entity index, zero meaning empty, in pages made on demand.
#[derive(Debug)]
pub(crate) struct PageTable {
    pages: Vec<Option<Box<[u32]>>>,
    /// The entries in use in each page.
    counts: Vec<u32>,
    entries_per_page: u32,
    /// The memory account the pages are counted in, one block each, and the table of the
    /// pages and of their counts as one block more.
    account: MemoryAccount,
    /// The bytes of the table of the pages and of their counts the account holds now.
    table_counted: usize,
}

impl PageTable {
    /// An empty table of pages of `page_bytes`, counted in `account`.
    pub(crate) fn new(page_bytes: u32, account: MemoryAccount) -> Self {
        Self {
            pages: Vec::new(),
            counts: Vec::new(),
            entries_per_page: (page_bytes / ENTRY_BYTES).max(1),
            account,
            table_counted: 0,
        }
    }

    /// Brings the account up to the bytes of the table of the pages, after its room changed:
    /// one block, given back at its old size and taken at its new one.
    fn recount_table(&mut self) {
        let now = self.table_room();
        crate::held::recount_block(self.account, self.table_counted, now);
        self.table_counted = now;
    }

    /// The page and the place of `index`.
    fn place(&self, index: u32) -> (usize, usize) {
        super::part_and_place(index, self.entries_per_page)
    }

    /// The entry of `index`; zero when empty or never written.
    pub(crate) fn get(&self, index: u32) -> u32 {
        let (page, at) = self.place(index);
        self.pages
            .get(page)
            .and_then(Option::as_ref)
            .and_then(|page| page.get(at))
            .copied()
            .unwrap_or(EMPTY)
    }

    /// Sets the entry of `index`, making its page when needed (zero empties it).
    pub(crate) fn set(&mut self, index: u32, value: u32) {
        let (page, at) = self.place(index);
        if value == EMPTY && self.get(index) == EMPTY {
            return;
        }
        if self.pages.len() <= page {
            self.pages.resize_with(page.saturating_add(1), || None);
            self.counts.resize(page.saturating_add(1), 0);
            self.recount_table();
        }
        let entries = usize::try_from(self.entries_per_page).unwrap_or(1);
        let account = self.account;
        let Some(slot) = self.pages.get_mut(page) else {
            return;
        };
        let table = slot.get_or_insert_with(|| {
            account.block_taken(entries.saturating_mul(size_of::<u32>()));
            vec![EMPTY; entries].into_boxed_slice()
        });
        let Some(entry) = table.get_mut(at) else {
            return;
        };
        let was = *entry;
        *entry = value;
        if let Some(count) = self.counts.get_mut(page) {
            match (was == EMPTY, value == EMPTY) {
                (true, false) => *count += 1,
                (false, true) => *count -= 1,
                _ => {}
            }
        }
    }

    /// The bytes of one page.
    fn page_bytes(&self) -> u64 {
        u64::from(self.entries_per_page) * u64::from(ENTRY_BYTES)
    }

    /// Gives back the pages left empty; returns the bytes given back.
    pub(crate) fn trim(&mut self, gone: &mut RoomToFree) -> u64 {
        let page_bytes = self.page_bytes();
        let mut given_back = 0_u64;
        let mut emptied = Vec::new();
        for (page, count) in self.pages.iter_mut().zip(&self.counts) {
            if *count == 0
                && let Some(taken) = page.take()
            {
                let bytes = taken.len().saturating_mul(size_of::<u32>());
                emptied.push(Counted::new(taken, self.account, bytes));
                given_back = given_back.saturating_add(page_bytes);
            }
        }
        if !emptied.is_empty() {
            gone.keep(emptied);
        }
        // The empty pages at the end of the table leave it; its room goes back only when the
        // cut removed pages.
        let before = self.table_bytes();
        let used = self
            .pages
            .iter()
            .rposition(Option::is_some)
            .map_or(0, |last| last + 1);
        let cut = used < self.pages.len();
        self.pages.truncate(used);
        self.counts.truncate(used);
        if cut {
            gone.shrink(&mut self.pages, 0);
            gone.shrink(&mut self.counts, 0);
            self.recount_table();
        }
        let table = before.saturating_sub(self.table_bytes());
        gone.count_until_freed(self.account, table);
        given_back.saturating_add(table)
    }

    /// The room of the table of the pages and of their counts.
    fn table_room(&self) -> usize {
        crate::held::room_of(&self.pages).saturating_add(crate::held::room_of(&self.counts))
    }

    /// The same, in the width of the reports.
    fn table_bytes(&self) -> u64 {
        u64::try_from(self.table_room()).unwrap_or(u64::MAX)
    }

    /// The bytes the table holds.
    pub(crate) fn bytes(&self) -> u64 {
        let pages = u64::try_from(self.pages.iter().flatten().count()).unwrap_or(u64::MAX);
        self.page_bytes()
            .saturating_mul(pages)
            .saturating_add(self.table_bytes())
    }
}

impl Drop for PageTable {
    /// The pages still held, and the table of the pages, go back to the account with it.
    fn drop(&mut self) {
        if self.table_counted > 0 {
            self.account.block_given_back(self.table_counted);
        }
        for page in self.pages.iter().flatten() {
            self.account
                .block_given_back(page.len().saturating_mul(size_of::<u32>()));
        }
    }
}

/// A rank of a dense array as the value of an entry: the rank plus one.
pub(crate) fn entry_of_rank(rank: usize) -> Option<u32> {
    u32::try_from(rank).ok()?.checked_add(1)
}

/// The rank of a dense array an entry holds.
pub(crate) fn rank_of_entry(entry: u32) -> Option<usize> {
    usize::try_from(entry.checked_sub(1)?).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::registry::error::EcsError;

    #[test]
    fn pages_counted_in_their_account() -> Result<(), EcsError> {
        let account =
            t3dd_alloc::declare_account("test.ecs.pages").map_err(|_| EcsError::NoMemoryAccount)?;
        // Pages of 256 entries: indices 0 and 1000 land on two pages.
        let mut table = PageTable::new(1024, account);
        table.set(0, 7);
        table.set(1000, 9);
        table.set(1, 8);
        // Two pages, and the table of the pages as one block: the account says what
        // `bytes` says.
        assert_eq!(account.stats().blocks, 3);
        assert_eq!(account.stats().reserved_bytes, table.bytes());
        // An emptied page goes back at `trim`, a page still used stays.
        table.set(1000, EMPTY);
        // The page, and the table of pages cut after the last page still used.
        let before = table.bytes();
        let mut gone = RoomToFree::default();
        let given = table.trim(&mut gone);
        assert!(given > 1024);
        assert_eq!(table.bytes(), before - given);
        assert_eq!(table.get(0), 7);
        assert_eq!(table.get(1), 8);
        assert_eq!(table.get(1000), EMPTY);
        // Counted until what the trim gave up is freed.
        assert_eq!(account.stats().reserved_bytes, before);
        drop(gone);
        assert_eq!(account.stats().blocks, 2);
        assert_eq!(account.stats().reserved_bytes, table.bytes());
        // A trim that cuts nothing leaves the room of the table.
        let room = table.bytes();
        assert_eq!(table.trim(&mut RoomToFree::default()), 0);
        assert_eq!(table.bytes(), room);
        drop(table);
        assert_eq!(account.stats().blocks, 0);
        assert_eq!(account.stats().reserved_bytes, 0);
        Ok(())
    }
}
