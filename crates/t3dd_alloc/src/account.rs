//! Memory tags: counters per tag, kept in every build, the shipped one included, and
//! moved only on block events.
//!
//! A tag (`MemoryAccount`) is declared by a module before anything runs. Its counters move
//! when an arena takes or gives back a chunk, when a pool grows or gives back a block, when
//! a frame buffer changes capacity, when a direct buffer is taken or given back: never on
//! an allocation in an arena, an insertion into a pool that has room, or a push under the
//! high-water mark. The hot path therefore does no counting at all.

use core::fmt;
use std::collections::HashMap;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{Mutex, OnceLock};

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{ErrorCode, HasErrorCode};

use crate::cache::CacheAligned;
use crate::codes;

/// Fixed (structure): slots of one page of the tag table, the table being made of pages
/// created on demand, so that 65536 possible tags cost nothing until they are declared. An
/// internal layout of the 16 bits of a tag, not a limit.
const TAGS_PER_PAGE: usize = 256;

/// Pages of the tag table: the 16 bits of a tag, split into a page and a slot.
const TAG_PAGES: usize = (u16::MAX as usize + 1) / TAGS_PER_PAGE;

/// A declared memory tag: the 16-bit number under which the blocks of an owner are
/// counted (`ecs.tables`, `render.frame`, `memory.arenas`). 65536 tags: a format, well
/// beyond one per module.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct MemoryAccount(u16);

impl MemoryAccount {
    /// The number of the tag.
    pub const fn raw(self) -> u16 {
        self.0
    }

    /// The tag of the number `raw`, which `MemoryAccount::raw` gave.
    pub(crate) const fn from_raw(raw: u16) -> Self {
        Self(raw)
    }

    /// The page and the slot of the tag in the table.
    const fn place(self) -> (usize, usize) {
        let index = self.0 as usize;
        (index / TAGS_PER_PAGE, index % TAGS_PER_PAGE)
    }

    /// The counters of the tag; `None` only for a number never declared, which no
    /// `MemoryAccount` holds.
    fn counters(self) -> Option<&'static TagCounters> {
        let (page, slot) = self.place();
        TABLE
            .get(page)
            .and_then(OnceLock::get)
            .and_then(|page| page.get(slot))
            .map(|aligned| &aligned.0)
    }

    /// Counts a block of `bytes` taken under this tag: one relaxed addition per counter,
    /// on a block event only. Public for the owners of blocks outside this crate (the chunks
    /// of the world): one call per block, never per value, and each block given back once by
    /// `block_given_back` with the same size.
    pub fn block_taken(self, bytes: usize) {
        if let Some(counters) = self.counters() {
            counters.grow(widen(bytes));
            counters.blocks.fetch_add(1, Ordering::Relaxed);
            counters.events.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Counts a block of `bytes` given back under this tag: the size it was taken with.
    pub fn block_given_back(self, bytes: usize) {
        if let Some(counters) = self.counters() {
            counters.shrink(widen(bytes));
            take_off(&counters.blocks, 1);
            counters.events.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// Counts a block that changed size, from `before` to `after` bytes: a frame buffer that
    /// grew or was trimmed, an arena whose chunks changed, a list of an owner outside this
    /// crate. Nothing when the size is the same. Never touches the count of blocks: a block
    /// counts once, from the creation of its owner to its destruction (`block_taken`,
    /// `block_given_back`), zero bytes included.
    pub fn block_resized(self, before: usize, after: usize) {
        if before == after {
            return;
        }
        if let Some(counters) = self.counters() {
            if after > before {
                counters.grow(widen(after - before));
            } else {
                counters.shrink(widen(before - after));
            }
            counters.events.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// What this tag counts now.
    pub fn stats(self) -> AccountStats {
        let counters = self.counters();
        let read = |counter: fn(&TagCounters) -> &AtomicU64| {
            counters.map_or(0, |counters| counter(counters).load(Ordering::Relaxed))
        };
        AccountStats {
            account: self,
            name: counters.and_then(TagCounters::name).unwrap_or(""),
            reserved_bytes: read(|c| &c.reserved_bytes),
            high_water_bytes: read(|c| &c.high_water_bytes),
            blocks: read(|c| &c.blocks),
            events: read(|c| &c.events),
        }
    }
}

/// A byte count as the 64 bits of the counters; a `usize` never holds more.
fn widen(bytes: usize) -> u64 {
    u64::try_from(bytes).unwrap_or(u64::MAX)
}

/// Takes `amount` off `counter`, held at zero: an owner that gives back more than it took
/// leaves its tag at zero, never wrapped to a count near 2⁶⁴ that every reader of the memory
/// would take for real. One exchange per block event, never per value.
fn take_off(counter: &AtomicU64, amount: u64) {
    let _before = counter.try_update(Ordering::Relaxed, Ordering::Relaxed, |count| {
        Some(count.saturating_sub(amount))
    });
}

/// The counters of one tag, alone on their cache line.
#[derive(Default)]
struct TagCounters {
    name: OnceLock<&'static str>,
    reserved_bytes: AtomicU64,
    high_water_bytes: AtomicU64,
    blocks: AtomicU64,
    events: AtomicU64,
}

impl TagCounters {
    /// Adds `bytes` to the reserved bytes and raises the high-water mark to the new total.
    fn grow(&self, bytes: u64) {
        let reserved = self
            .reserved_bytes
            .fetch_add(bytes, Ordering::Relaxed)
            .saturating_add(bytes);
        self.high_water_bytes.fetch_max(reserved, Ordering::Relaxed);
    }

    /// Takes `bytes` off the reserved bytes; the high-water mark stays.
    fn shrink(&self, bytes: u64) {
        take_off(&self.reserved_bytes, bytes);
    }

    /// Its name, once declared.
    fn name(&self) -> Option<&'static str> {
        #[cfg(test)]
        tests::NAMES_READ.with(|read| read.set(read.get() + 1));
        self.name.get().copied()
    }
}

/// One page of the table: its tags, each on its own line.
type TagPage = Box<[CacheAligned<TagCounters>]>;

/// The table of tags: pages made on the first declaration that falls in them, read
/// without a lock (one acquire load per page).
static TABLE: [OnceLock<TagPage>; TAG_PAGES] = [const { OnceLock::new() }; TAG_PAGES];

/// The next number to hand out.
static NEXT_TAG: AtomicU32 = AtomicU32::new(0);

/// Declarations are rare and never in a frame: one at a time, so that a name is declared
/// once. The lock holds the index of the declared names, made at the first declaration: a
/// name is found in one lookup, never by walking the tags. The hash table of the standard
/// library serves: the tables of the collections build on this crate, and the index lives off
/// the frame, its growth included.
static DECLARING: Mutex<Option<HashMap<&'static str, MemoryAccount>>> = Mutex::new(None);

/// Declares the memory tag `name`, or gives back the tag already declared under that name.
/// At a module's `declare` step, never in a frame.
pub fn declare_account(name: &'static str) -> Result<MemoryAccount, AccountsFull> {
    let mut index = DECLARING.locked();
    let index = index.get_or_insert_with(HashMap::new);
    if let Some(&existing) = index.get(name) {
        return Ok(existing);
    }
    let declared = NEXT_TAG.load(Ordering::Acquire);
    let raw = u16::try_from(declared).map_err(|_| AccountsFull)?;
    let account = MemoryAccount(raw);
    let (page, slot) = account.place();
    let page = TABLE.get(page).ok_or(AccountsFull)?.get_or_init(|| {
        (0..TAGS_PER_PAGE)
            .map(|_| CacheAligned(TagCounters::default()))
            .collect()
    });
    let named = page
        .get(slot)
        .is_some_and(|slot| slot.0.name.set(name).is_ok());
    if !named {
        return Err(AccountsFull);
    }
    index.insert(name, account);
    NEXT_TAG.store(declared + 1, Ordering::Release);
    Ok(account)
}

/// Every declared tag, in declaration order.
fn declared_accounts() -> impl Iterator<Item = MemoryAccount> {
    (0..NEXT_TAG.load(Ordering::Acquire))
        .filter_map(|raw| u16::try_from(raw).ok().map(MemoryAccount))
}

/// Every declared tag and what it counts, in declaration order.
pub fn accounts() -> impl Iterator<Item = AccountStats> {
    declared_accounts().map(MemoryAccount::stats)
}

/// The sum of one counter over every declared tag.
fn sum_over_tags(counter: fn(&TagCounters) -> &AtomicU64) -> u64 {
    declared_accounts()
        .filter_map(MemoryAccount::counters)
        .map(|counters| counter(counters).load(Ordering::Relaxed))
        .fold(0, u64::saturating_add)
}

/// The bytes held under every tag: the part of the resident memory the tags explain.
pub fn tagged_bytes() -> u64 {
    sum_over_tags(|counters| &counters.reserved_bytes)
}

/// The block events counted under every tag since the start: the test of zero cost reads
/// it before and after a hot frame.
pub fn account_events() -> u64 {
    sum_over_tags(|counters| &counters.events)
}

/// What one tag counts.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccountStats {
    /// The tag.
    pub account: MemoryAccount,
    /// Its name, as declared.
    pub name: &'static str,
    /// The bytes its blocks hold now.
    pub reserved_bytes: u64,
    /// The most its blocks ever held at once.
    pub high_water_bytes: u64,
    /// Its blocks now.
    pub blocks: u64,
    /// The block events counted under it.
    pub events: u64,
}

/// `memory.accounts_full`: the 65536 tags are declared already.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct AccountsFull;

impl HasErrorCode for AccountsFull {
    fn code(&self) -> ErrorCode {
        codes::ACCOUNTS_FULL
    }
}

impl fmt::Display for AccountsFull {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "every one of the {} memory tags is declared already",
            u32::from(u16::MAX) + 1
        )
    }
}

impl std::error::Error for AccountsFull {}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::{AccountsFull, MemoryAccount, declare_account};

    #[test]
    fn a_name_is_declared_once_and_counts_its_blocks() -> Result<(), AccountsFull> {
        let account = declare_account("test.account.blocks")?;
        assert_eq!(declare_account("test.account.blocks")?, account);
        account.block_taken(4096);
        account.block_resized(4096, 8192);
        account.block_resized(8192, 6144);
        let stats = account.stats();
        assert_eq!(stats.name, "test.account.blocks");
        assert_eq!(stats.reserved_bytes, 6144);
        assert_eq!(stats.high_water_bytes, 8192);
        assert_eq!(stats.blocks, 1);
        assert_eq!(stats.events, 3);
        account.block_given_back(6144);
        let stats = account.stats();
        assert_eq!(
            (stats.reserved_bytes, stats.blocks, stats.events),
            (0, 0, 4)
        );
        Ok(())
    }

    #[test]
    fn an_owner_that_gives_back_too_much_leaves_its_tag_at_zero() -> Result<(), AccountsFull> {
        let account = declare_account("test.account.too_much_back")?;
        account.block_taken(1024);
        account.block_given_back(4096);
        account.block_given_back(0);
        let stats = account.stats();
        assert_eq!((stats.reserved_bytes, stats.blocks), (0, 0));
        account.block_taken(8);
        account.block_resized(8, 0);
        account.block_resized(16, 0);
        assert_eq!(account.stats().reserved_bytes, 0);
        Ok(())
    }

    #[test]
    fn a_resize_through_zero_keeps_the_block() -> Result<(), AccountsFull> {
        let account = declare_account("test.account.through_zero")?;
        account.block_taken(0);
        account.block_resized(0, 4096);
        account.block_resized(4096, 0);
        account.block_resized(0, 1024);
        let stats = account.stats();
        assert_eq!((stats.reserved_bytes, stats.blocks), (1024, 1));
        account.block_given_back(1024);
        let stats = account.stats();
        assert_eq!((stats.reserved_bytes, stats.blocks), (0, 0));
        Ok(())
    }

    #[test]
    fn a_resize_to_the_same_size_counts_nothing() -> Result<(), AccountsFull> {
        let account = declare_account("test.account.same_size")?;
        account.block_resized(512, 512);
        assert_eq!(account.stats().events, 0);
        Ok(())
    }

    /// The names several threads declare at once, each one by every thread.
    const RACED_NAMES: usize = 64;

    /// The text the raced names are cut from, one character after the dot a name: name `at`
    /// is its prefix that ends on the `at`-th of them.
    const RACED_TEXT: &str =
        "test.account.raced.0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ-_";

    /// The raced names: prefixes of `RACED_TEXT`, which lives as long as the process, as a
    /// declared name must; nothing is leaked.
    fn raced_names() -> Vec<&'static str> {
        let common = RACED_TEXT.len() - RACED_NAMES;
        (1..=RACED_NAMES)
            .filter_map(|at| RACED_TEXT.get(..common + at))
            .collect()
    }

    /// The threads of a race: one a core, two at least, so that there is a race.
    fn racing_threads() -> usize {
        std::thread::available_parallelism().map_or(2, |n| n.get().max(2))
    }

    #[test]
    fn threads_that_declare_at_once_share_one_tag_per_name() -> Result<(), AccountsFull> {
        let names = raced_names();
        assert_eq!(names.len(), RACED_NAMES);
        let threads = racing_threads();
        let barrier = std::sync::Barrier::new(threads);
        let seen: Vec<Vec<super::MemoryAccount>> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..threads)
                .map(|_| {
                    scope.spawn(|| {
                        barrier.wait();
                        names
                            .iter()
                            .map(|name| declare_account(name))
                            .collect::<Result<Vec<_>, _>>()
                    })
                })
                .collect();
            workers
                .into_iter()
                .map(|worker| {
                    worker
                        .join()
                        .unwrap_or_else(|panic| std::panic::resume_unwind(panic))
                })
                .collect::<Result<_, _>>()
        })?;
        for accounts in &seen {
            assert_eq!(accounts, &seen[0]);
        }
        for (account, name) in seen[0].iter().zip(&names) {
            assert_eq!(account.stats().name, *name);
        }
        let mut distinct = seen[0].clone();
        distinct.sort_unstable();
        distinct.dedup();
        assert_eq!(distinct.len(), names.len());
        Ok(())
    }

    #[test]
    fn the_high_water_mark_is_the_peak_under_threads() -> Result<(), AccountsFull> {
        let account = declare_account("test.account.peak_threads")?;
        let threads = racing_threads();
        let blocks_per_thread = 10_000_u64;
        let barrier = std::sync::Barrier::new(threads);
        std::thread::scope(|scope| {
            for _ in 0..threads {
                scope.spawn(|| {
                    barrier.wait();
                    for _ in 0..blocks_per_thread {
                        account.block_taken(1);
                    }
                });
            }
        });
        let taken = u64::try_from(threads).unwrap_or(u64::MAX) * blocks_per_thread;
        let stats = account.stats();
        // Only growth: the peak is the total, whatever the order of the threads.
        assert_eq!(
            (stats.reserved_bytes, stats.high_water_bytes),
            (taken, taken)
        );
        assert_eq!(stats.blocks, taken);
        // Everything given back, then a small block taken: the peak stays.
        for _ in 0..taken {
            account.block_given_back(1);
        }
        account.block_taken(1);
        let stats = account.stats();
        assert_eq!((stats.reserved_bytes, stats.high_water_bytes), (1, taken));
        account.block_given_back(1);
        Ok(())
    }

    #[test]
    fn an_empty_name_is_a_name_like_any_other() -> Result<(), AccountsFull> {
        let account = declare_account("")?;
        assert_eq!(declare_account("")?, account);
        account.block_taken(64);
        let stats = account.stats();
        assert_eq!(
            (stats.name, stats.reserved_bytes, stats.blocks),
            ("", 64, 1)
        );
        account.block_given_back(64);
        Ok(())
    }

    std::thread_local! {
        /// The names of tags read on this thread: what a declaration that walks the tags reads,
        /// one per declared tag.
        pub(super) static NAMES_READ: Cell<u64> = const { Cell::new(0) };
    }

    /// Tags declared before the declarations that are watched: a walk over them reads as many
    /// names, a lookup in the index none.
    const DECLARED_BEFORE: usize = 64;

    /// The names of tags a declaration of `name` reads.
    fn names_read_declaring(name: &'static str) -> (Result<MemoryAccount, AccountsFull>, u64) {
        let before = NAMES_READ.get();
        let declared = declare_account(name);
        (declared, NAMES_READ.get() - before)
    }

    /// The text the declared names of the lookup test are cut from, as `RACED_TEXT` is, past
    /// the dot after `test.index`; a prefix of it is never `FRESH_NAME`.
    const INDEX_TEXT: &str =
        "test.index.0123456789abcdefghijklmnopqrstuvwxyzABCDEFGHIJKLMNOPQRSTUVWXYZ-_";

    /// A name that no prefix of `INDEX_TEXT` equals.
    const FRESH_NAME: &str = "test.index.fresh";

    #[test]
    fn a_declaration_reads_no_name_of_the_declared_tags() {
        let common = INDEX_TEXT.len() - DECLARED_BEFORE;
        let names: Vec<&'static str> = (1..=DECLARED_BEFORE)
            .filter_map(|at| INDEX_TEXT.get(..common + at))
            .collect();
        assert_eq!(names.len(), DECLARED_BEFORE);
        for name in &names {
            assert!(declare_account(name).is_ok());
        }
        let (fresh, read) = names_read_declaring(FRESH_NAME);
        assert!(fresh.is_ok(), "{fresh:?}");
        assert_eq!(read, 0, "a new name is looked up by walking the tags");
        let first = names[0];
        let (again, read) = names_read_declaring(first);
        assert_eq!(read, 0, "a declared name is looked up by walking the tags");
        let (same, _) = names_read_declaring(FRESH_NAME);
        assert_eq!(same, fresh);
        assert!(again.is_ok_and(|again| again.stats().name == first));
    }
}
