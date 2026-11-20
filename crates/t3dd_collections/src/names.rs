//! Interned names: a text kept once for the whole process, compared by a 32-bit number.
//!
//! The text of a name is read without a lock: the texts live in an append-only array, and
//! a name never leaves it while the process lives. Interning (text to number) goes through
//! a table split into shards, each under a reader-writer lock: it happens at load and while
//! a command is handled, never in a frame. Names are case-sensitive and kept once: a
//! surface that wants case-insensitivity (the terminal) normalises the text before
//! interning it. Looking a text up (`find_name`) never interns it.

use core::fmt;
use core::hash::BuildHasher;
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering};
use std::sync::{OnceLock, PoisonError, RwLock};

use hashbrown::HashTable;
use t3dd_alloc::CacheAligned;
use t3dd_base::{ArgWriter, EncodeArg, ErrorCode, HasErrorCode, NameLookup};

use crate::codes;
use crate::hash::SeededHash;
use crate::rules;
use crate::settings::{
    DEFAULT_NAME_MAX_BYTES, NAME_MAX_BYTES_HIGHEST, NAME_MAX_BYTES_LOWEST, NameSettingsValues,
};

/// An interned name: equal numbers, equal texts. Its number is its rank in the table of
/// the process, given at the first interning of its text; it never changes and is never
/// given to another text while the process lives. Its order (`Ord`) is the order in which
/// the texts were first interned, which changes from one launch to the next: for an output
/// that stays the same, sort by text.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct NameId(u32);

impl NameId {
    /// The number of the name, as encoded arguments carry it.
    pub const fn raw(self) -> u32 {
        self.0
    }

    /// The name numbered `raw`, if a text was interned under that number.
    pub fn from_raw(raw: u32) -> Option<Self> {
        stored_text(raw).map(|_| Self(raw))
    }

    /// The text of the name, read without a lock.
    pub fn text(self) -> &'static str {
        name_text(self)
    }
}

impl fmt::Display for NameId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.text())
    }
}

impl fmt::Debug for NameId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "NameId({}: {:?})", self.0, self.text())
    }
}

impl EncodeArg for NameId {
    fn encode(&self, out: &mut ArgWriter<'_>) {
        out.name(self.0);
    }
}

/// The names of the process, as a name lookup: what a reader of encoded arguments is given
/// to write each name by its text.
#[derive(Clone, Copy, Debug, Default)]
pub struct InternedNames;

impl NameLookup for InternedNames {
    fn name_text(&self, raw: u32) -> Option<&str> {
        stored_text(raw)
    }
}

/// Why a text was not interned.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NameError {
    /// `name.too_long`: the text is longer than `name.max_bytes`.
    TooLong {
        /// The length of the text, in bytes.
        bytes: usize,
        /// The longest name the setting allows, in bytes.
        max_bytes: u32,
    },
    /// `name.table_full`: every number of 32 bits names a text already.
    TableFull,
}

impl HasErrorCode for NameError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::TooLong { .. } => codes::NAME_TOO_LONG,
            Self::TableFull => codes::NAME_TABLE_FULL,
        }
    }
}

impl fmt::Display for NameError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::TooLong { bytes, max_bytes } => write!(
                f,
                "a name is at most {max_bytes} bytes (`name.max_bytes`); this one has {bytes}"
            ),
            Self::TableFull => f.write_str("every 32-bit name number is taken"),
        }
    }
}

impl std::error::Error for NameError {}

/// What the table of names holds: `name.status`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NameStatus {
    /// Names interned.
    pub names: u64,
    /// Bytes of their texts.
    pub text_bytes: u64,
    /// Shards of the interning table: those in force once the table exists, those it will
    /// take otherwise.
    pub shards: u32,
}

/// The texts of the names, by number: append-only, read without a lock. Its counters
/// (`inflight`, `count`) are written at each new name, so it lives alone on its cache line,
/// away from `TABLE` and `MAX_BYTES`, which every interning reads. Inside it, `inflight`
/// shares its line with the first pointers of its buckets, which every reading of a text
/// follows: that costs only while names are added, at load, never in a frame.
static TEXTS: CacheAligned<boxcar::Vec<Box<str>>> = CacheAligned(boxcar::Vec::new());

/// The table from a text to its number, created at the first interning.
static TABLE: OnceLock<InternTable> = OnceLock::new();

/// `name.max_bytes`, read at each interning. The two statics written at each new name,
/// `TEXTS` and `WRITTEN`, are each alone on their line: the neighbours of this one are
/// only read, and a new name never evicts it from the other threads.
static MAX_BYTES: AtomicU32 = AtomicU32::new(DEFAULT_NAME_MAX_BYTES);

/// `name.intern_shards`, read once, when the table is created; zero until a value is
/// applied, which takes the rule on the processing units the process may use.
static SHARDS_ASKED: AtomicU32 = AtomicU32::new(0);

/// The counters written at each new name, together and alone on their line, away from the
/// values every interning reads.
static WRITTEN: CacheAligned<NameCounters> = CacheAligned(NameCounters {
    numbers: AtomicU64::new(0),
    text_bytes: AtomicU64::new(0),
});

/// What a new name writes.
struct NameCounters {
    /// Numbers given: a number is reserved here before its text enters `TEXTS`, so that a
    /// text never enters past the last 32-bit number.
    numbers: AtomicU64,
    /// Bytes of the texts interned.
    text_bytes: AtomicU64,
}

/// How many names the numbers of 32 bits can tell apart.
const NAME_NUMBERS: u64 = 1 << u32::BITS;

/// Reserves one number among `limit` in `numbers`; `false`, and nothing reserved, once all
/// are given.
fn reserve_number(numbers: &AtomicU64, limit: u64) -> bool {
    numbers
        .try_update(Ordering::Relaxed, Ordering::Relaxed, |given| {
            (given < limit).then_some(given + 1)
        })
        .is_ok()
}

/// The 32 bits of a hash that pick its shard: those from `SHARD_HASH_SHIFT` up.
#[inline]
fn shard_bits(hash: u64) -> u64 {
    (hash >> SHARD_HASH_SHIFT) & u64::from(u32::MAX)
}

/// The bits of a hash that pick its shard start this many bits up. The table inside a
/// shard takes its bucket from the low bits and its tag from the top seven: the shard reads
/// the bits between, so that the names of one shard do not all share a bucket or a tag. An
/// invariant of the layout.
const SHARD_HASH_SHIFT: u32 = 20;

/// The table from a text to its number.
struct InternTable {
    /// One table per shard; each holds the numbers of its names, alone on its cache line,
    /// so that two loaders on two shards never write the same line.
    shards: Box<[CacheAligned<RwLock<HashTable<u32>>>]>,
    /// The seeded hash: the texts come from outside the process.
    hash: SeededHash,
}

impl InternTable {
    fn new(shards: u32) -> Self {
        let shards = (0..shards.max(rules::INTERN_SHARDS_MIN))
            .map(|_| CacheAligned(RwLock::new(HashTable::new())))
            .collect();
        Self {
            shards,
            hash: SeededHash::new(),
        }
    }

    /// The shard of a hash: a multiply-shift of 32 of its middle bits onto the count, which
    /// needs no power of two.
    fn shard_of(&self, hash: u64) -> &RwLock<HashTable<u32>> {
        let count = self.shards.len() as u64;
        // Under the count: a product of two numbers under 2^32, shifted by 32.
        let at = (shard_bits(hash) * count) >> u32::BITS;
        &self.shards[usize::try_from(at).unwrap_or(0)]
    }

    fn shard_count(&self) -> u32 {
        u32::try_from(self.shards.len()).unwrap_or(u32::MAX)
    }
}

/// The table, created at the first use with the shards asked or given by the rule.
fn table() -> &'static InternTable {
    TABLE.get_or_init(|| InternTable::new(shards_for_a_new_table()))
}

/// `name.intern_shards` as a table created now would take it.
fn shards_for_a_new_table() -> u32 {
    match SHARDS_ASKED.load(Ordering::Relaxed) {
        0 => rules::intern_shards_rule(available_processing_units()),
        asked => asked,
    }
}

/// The processing units the process may use, as the standard library reads them; one where
/// it cannot tell. Read only before the facade applies the settings: a test, a tool.
fn available_processing_units() -> u32 {
    std::thread::available_parallelism()
        .map_or(1, |units| u32::try_from(units.get()).unwrap_or(u32::MAX))
}

/// The index in `TEXTS` of a name number.
fn raw_index(raw: u32) -> usize {
    // A 32-bit number always fits in the index of a target of 32 bits or more.
    usize::try_from(raw).unwrap_or(usize::MAX)
}

/// The text stored under a name number, if one is.
fn stored_text(raw: u32) -> Option<&'static str> {
    TEXTS.get(raw_index(raw)).map(|text| &**text)
}

/// The text of a number taken from the table: always interned.
fn text_of(raw: u32) -> &'static str {
    stored_text(raw).unwrap_or("")
}

/// Interns `text`: the number of its name, given once and kept for the process. Takes the
/// lock of one shard; allocates the first time a text is seen. Never in a frame.
pub fn intern(text: &str) -> Result<NameId, NameError> {
    let max_bytes = MAX_BYTES.load(Ordering::Relaxed);
    if text.len() > raw_index(max_bytes) {
        return Err(NameError::TooLong {
            bytes: text.len(),
            max_bytes,
        });
    }
    let table = table();
    let hash = table.hash.hash_one(text);
    let shard = table.shard_of(hash);
    if let Some(&raw) = shard
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .find(hash, |&raw| text_of(raw) == text)
    {
        return Ok(NameId(raw));
    }
    // The copy is made before the writer lock, so that the lock is held the shortest time;
    // it is thrown away in the rare case another thread interned the text meanwhile.
    let owned: Box<str> = Box::from(text);
    let mut names = shard.write().unwrap_or_else(PoisonError::into_inner);
    if let Some(&raw) = names.find(hash, |&raw| text_of(raw) == text) {
        return Ok(NameId(raw));
    }
    // Refused before the text enters: no text is ever kept without its name.
    if !reserve_number(&WRITTEN.numbers, NAME_NUMBERS) {
        return Err(NameError::TableFull);
    }
    // The reservation keeps every index under 2^32: the conversion never fails.
    let raw = u32::try_from(TEXTS.push(owned)).map_err(|_| NameError::TableFull)?;
    names.insert_unique(hash, raw, |&other| table.hash.hash_one(text_of(other)));
    WRITTEN
        .text_bytes
        .fetch_add(text.len() as u64, Ordering::Relaxed);
    Ok(NameId(raw))
}

/// The text of a name, read without a lock.
pub fn name_text(id: NameId) -> &'static str {
    text_of(id.0)
}

/// The name of `text` if it was interned: a lookup under the reader lock of one shard,
/// which never interns (`name.get`).
pub fn find_name(text: &str) -> Option<NameId> {
    let table = TABLE.get()?;
    let hash = table.hash.hash_one(text);
    table
        .shard_of(hash)
        .read()
        .unwrap_or_else(PoisonError::into_inner)
        .find(hash, |&raw| text_of(raw) == text)
        .map(|&raw| NameId(raw))
}

/// What the table of names holds (`name.status`).
pub fn name_status() -> NameStatus {
    NameStatus {
        names: TEXTS.count() as u64,
        text_bytes: WRITTEN.text_bytes.load(Ordering::Relaxed),
        shards: TABLE
            .get()
            .map_or_else(shards_for_a_new_table, InternTable::shard_count),
    }
}

/// Applies the values of the name settings, as the facade hands them over at the start of
/// the host, before any module declares anything; each value is first brought within the
/// bounds of its setting (`NAME_MAX_BYTES_*`, `rules::INTERN_SHARDS_*`). `name.max_bytes`
/// holds for every later interning; `name.intern_shards` is taken when the table is
/// created, so it takes effect at the next start of the host if a name was interned
/// already. Returns the shards in force.
pub fn apply_name_settings(values: &NameSettingsValues) -> u32 {
    let max_bytes = values
        .max_bytes
        .clamp(NAME_MAX_BYTES_LOWEST, NAME_MAX_BYTES_HIGHEST);
    let shards = values
        .intern_shards
        .clamp(rules::INTERN_SHARDS_MIN, rules::INTERN_SHARDS_MAX);
    MAX_BYTES.store(max_bytes, Ordering::Relaxed);
    SHARDS_ASKED.store(shards, Ordering::Relaxed);
    name_status().shards
}

#[cfg(test)]
mod tests {
    use t3dd_base::{EncodedArgs, NameLookup, NoNames, write_formatted};

    use super::{InternedNames, NameError, NameId, find_name, intern, name_status, name_text};
    use crate::settings::DEFAULT_NAME_MAX_BYTES;

    #[test]
    fn a_text_is_interned_once() -> Result<(), NameError> {
        let first = intern("test.names.once")?;
        let again = intern("test.names.once")?;
        let other = intern("test.names.other")?;
        assert_eq!(first, again);
        assert_ne!(first, other);
        assert_eq!(name_text(first), "test.names.once");
        assert_eq!(first.to_string(), "test.names.once");
        assert_eq!(NameId::from_raw(first.raw()), Some(first));
        Ok(())
    }

    #[test]
    fn names_are_case_sensitive() -> Result<(), NameError> {
        assert_ne!(intern("test.names.Case")?, intern("test.names.case")?);
        Ok(())
    }

    #[test]
    fn the_length_is_bounded() -> Result<(), NameError> {
        let longest = "n".repeat(DEFAULT_NAME_MAX_BYTES as usize);
        assert_eq!(name_text(intern(&longest)?), longest);
        let too_long = format!("{longest}n");
        let refused = intern(&too_long);
        assert_eq!(
            refused,
            Err(NameError::TooLong {
                bytes: too_long.len(),
                max_bytes: DEFAULT_NAME_MAX_BYTES,
            })
        );
        assert_eq!(
            refused.map_err(|error| t3dd_base::HasErrorCode::code(&error).as_str()),
            Err("name.too_long")
        );
        assert_eq!(find_name(&too_long), None);
        Ok(())
    }

    #[test]
    fn a_lookup_never_interns() -> Result<(), NameError> {
        assert_eq!(find_name("test.names.never_interned"), None);
        assert_eq!(find_name("test.names.never_interned"), None);
        let interned = intern("test.names.found")?;
        assert_eq!(find_name("test.names.found"), Some(interned));
        assert_eq!(find_name("test.names.never_interned"), None);
        Ok(())
    }

    #[test]
    fn threads_interning_the_same_texts_agree() {
        const TEXTS: u32 = 1000;
        const THREADS: usize = 8;
        let seen: Vec<Vec<Option<NameId>>> = std::thread::scope(|scope| {
            let workers: Vec<_> = (0..THREADS)
                .map(|thread| {
                    scope.spawn(move || {
                        // Each thread walks the texts from its own start, so that threads
                        // meet on the same text at the same time.
                        let mut ids = vec![None; TEXTS as usize];
                        for step in 0..TEXTS {
                            let at = (step + thread as u32 * 97) % TEXTS;
                            ids[at as usize] = intern(&format!("test.names.shared.{at}")).ok();
                        }
                        ids
                    })
                })
                .collect();
            workers
                .into_iter()
                .map(|worker| {
                    let Ok(ids) = worker.join() else {
                        panic!("an interning thread panicked");
                    };
                    ids
                })
                .collect()
        });
        assert_eq!(seen.len(), THREADS);
        for ids in &seen {
            assert_eq!(ids, &seen[0]);
        }
        for (at, id) in seen[0].iter().enumerate() {
            let id = id.unwrap_or(NameId(u32::MAX));
            assert_eq!(name_text(id), format!("test.names.shared.{at}"));
        }
    }

    #[test]
    fn names_are_read_back_in_arguments() -> Result<(), NameError> {
        let id = intern("player.speed")?;
        assert_eq!(InternedNames.name_text(id.raw()), Some("player.speed"));
        assert_eq!(InternedNames.name_text(u32::MAX), None);
        let mut args = EncodedArgs::EMPTY;
        args.writer().write_all(&[&id]);
        let mut by_text = String::new();
        let mut by_number = String::new();
        write_formatted("set {}", &[], args.view(), &InternedNames, &mut by_text)
            .map_err(|_| NameError::TableFull)?;
        write_formatted("set {}", &[], args.view(), &NoNames, &mut by_number)
            .map_err(|_| NameError::TableFull)?;
        assert_eq!(by_text, "set player.speed");
        assert_eq!(by_number, format!("set name#{}", id.raw()));
        Ok(())
    }

    #[test]
    fn each_shard_is_alone_on_its_line() {
        // The spacing of neighbouring `CacheAligned` values is `t3dd_alloc`'s to prove; here,
        // only that the shards are wrapped in it.
        let table = super::InternTable::new(2);
        let line = t3dd_alloc::CACHE_ALIGNMENT_BYTES as usize;
        assert_eq!(align_of_val(&table.shards[0]), line);
    }

    #[test]
    fn numbers_past_the_last_are_refused_before_anything_is_kept() {
        let numbers = std::sync::atomic::AtomicU64::new(0);
        assert!(super::reserve_number(&numbers, 2));
        assert!(super::reserve_number(&numbers, 2));
        assert!(!super::reserve_number(&numbers, 2));
        assert!(!super::reserve_number(&numbers, 2));
        assert_eq!(numbers.load(std::sync::atomic::Ordering::Relaxed), 2);
    }

    #[test]
    fn the_shard_reads_the_32_bits_above_the_shift() {
        let hash = (0xabcd_u64 << 52) | (0x1234_5678_u64 << super::SHARD_HASH_SHIFT) | 0xf_ffff;
        assert_eq!(
            super::shard_bits(hash),
            0x1234_5678 | ((0xabcd_u64 << 52 >> super::SHARD_HASH_SHIFT) & 0xffff_ffff)
        );
        assert_eq!(super::shard_bits(u64::MAX), u64::from(u32::MAX));
    }

    #[test]
    fn the_status_counts_names_and_bytes() -> Result<(), NameError> {
        let before = name_status();
        intern("test.names.status.counted")?;
        let after = name_status();
        assert!(after.names > before.names);
        assert!(after.text_bytes >= before.text_bytes + "test.names.status.counted".len() as u64);
        assert!(after.shards >= 1);
        Ok(())
    }
}
