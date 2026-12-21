//! The hash tables of the engine.
//!
//! Two hashes, each where it is the better one. Where the engine chooses its keys (handles,
//! names, identifiers), `FastHash`, the fastest measured on lookups, without a seed. Where
//! another chooses them (the texts of a request, the names read from a project or a scene
//! file, the table of interned names), `SeededHash`, whose seed is drawn once by the facade at
//! start (`drawn_bits`): from the system's entropy where the standard library has a source of
//! it, so that keys chosen to collide cannot then be prepared in advance; on a target where it
//! has none (the web), the seed is the same from run to run of a build, and that protection
//! does not hold until the host of the web export gives the engine the entropy of the
//! browser (work package P8b). A table facing an attacker who can try and time requests over the
//! network takes the standard library's `RandomState`, which resists that too, at a higher
//! cost; those tables live off the frame.
//!
//! Both tables are the same open-addressing table, with the values inside it: their indices
//! are not stable (a growth moves every entry). Where stable indices matter, a pool and its
//! handles serve. A table accepts an arena as well: the allocator is the last parameter of
//! `hashbrown::HashMap`, built with `with_hasher_in`.

use core::fmt;
use core::hash::{BuildHasher, Hasher};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};

use foldhash::SharedSeed;
use foldhash::fast::{FoldHasher, SeedableRandomState};

/// The hash of the tables whose keys the engine chooses: fast, without a seed.
pub type FastHash = rustc_hash::FxBuildHasher;

/// A table whose keys the engine chooses: handles, interned names, identifiers.
pub type FastMap<K, V> = hashbrown::HashMap<K, V, FastHash>;

/// A set whose keys the engine chooses.
pub type FastSet<K> = hashbrown::HashSet<K, FastHash>;

/// A table whose keys come from outside the process: texts of a request from a local tool,
/// names read from a file.
pub type SeededMap<K, V> = hashbrown::HashMap<K, V, SeededHash>;

/// A set whose keys come from outside the process.
pub type SeededSet<K> = hashbrown::HashSet<K, SeededHash>;

/// Fixed (format): the control bytes a table reads at once, one per case, as the table of the
/// collections groups them on this target: its block ends with one group more, and its cases
/// are aligned on a group.
const GROUP_BYTES: usize = group_bytes(TableTarget {
    arch: if cfg!(target_arch = "x86") {
        TableArch::X86
    } else if cfg!(target_arch = "x86_64") {
        TableArch::X86_64
    } else if cfg!(target_arch = "aarch64") {
        TableArch::Aarch64
    } else if cfg!(target_arch = "wasm32") {
        TableArch::Wasm32
    } else {
        TableArch::Other
    },
    sse2: cfg!(target_feature = "sse2"),
    word_64: cfg!(target_pointer_width = "64"),
    miri: cfg!(miri),
});

/// Fixed (format): the web target is held at compile time, on the group of a word of 8 bytes; a
/// change of the rule that moves its group fails here.
#[cfg(target_arch = "wasm32")]
const _: () = assert!(GROUP_BYTES == WORD_GROUP_BYTES);

/// Fixed (format): the group of the table of the collections with SSE2 on x86, in bytes.
const SSE2_GROUP_BYTES: usize = 16;
/// Fixed (format): the group of the table of the collections that holds one word of 8 bytes,
/// in bytes.
const WORD_GROUP_BYTES: usize = 8;
/// Fixed (format): the group of the table of the collections on a 32-bit word, in bytes.
const NARROW_GROUP_BYTES: usize = 4;

/// The architectures on which the table of the collections chooses its group otherwise.
#[derive(Clone, Copy)]
enum TableArch {
    X86,
    X86_64,
    Aarch64,
    Wasm32,
    Other,
}

/// The traits of a target that set the group of the table of the collections.
#[derive(Clone, Copy)]
struct TableTarget {
    arch: TableArch,
    sse2: bool,
    word_64: bool,
    /// Under the interpreter that checks the code, which takes no vector instruction.
    miri: bool,
}

/// The group of the table of the collections on `target`, by the rule of the
/// version of the table in use (`Cargo.toml` asks 0.17.1 or a later 0.17, `Cargo.lock` fixes
/// 0.17.1): 16 bytes with SSE2 on x86 outside the interpreter; otherwise 8 bytes on a
/// 64-bit target, on aarch64, on x86-64 and on wasm32, 4 bytes elsewhere. On aarch64 the group
/// of NEON, taken on a little-endian target outside the interpreter, and the word both hold 8
/// bytes. The vector group of loongarch64 needs an option of the table the workspace does not
/// turn on.
const fn group_bytes(target: TableTarget) -> usize {
    let x86 = matches!(target.arch, TableArch::X86 | TableArch::X86_64);
    if !target.miri && x86 && target.sse2 {
        SSE2_GROUP_BYTES
    } else if target.word_64
        || matches!(
            target.arch,
            TableArch::Aarch64 | TableArch::X86_64 | TableArch::Wasm32
        )
    {
        WORD_GROUP_BYTES
    } else {
        NARROW_GROUP_BYTES
    }
}

/// Fixed (format): the share of the cases a large table fills at most, `FILLED_CASES` of
/// every `CASE_SHARE`.
const FILLED_CASES: usize = 7;
/// Fixed (format): see `FILLED_CASES`.
const CASE_SHARE: usize = 8;
/// Fixed (format): the fewest and the most cases of a small table, which keeps one case free;
/// a small table of small entries takes enough cases for their bytes, one at least each, to fill
/// a group.
const SMALL_LEAST_CASES: usize = 4;
/// Fixed (format): see `SMALL_LEAST_CASES`.
const SMALL_MOST_CASES: usize = 16;

/// The bytes of the block a table of the collections (`FastMap`, `FastSet`, `SeededMap`,
/// `SeededSet`) takes when it is made for `count` entries of `entry_size` bytes aligned on
/// `entry_align`: the cases, a power of two, then one control byte per case and one group more.
/// Zero for no entry: such a table holds no block. Known without making the table, to decide
/// whether a table is worth making again smaller.
pub fn table_bytes(count: usize, entry_size: usize, entry_align: usize) -> usize {
    if count == 0 {
        return 0;
    }
    let cases = if count < SMALL_MOST_CASES - 1 {
        let mut cases = count
            .saturating_add(1)
            .max(SMALL_LEAST_CASES)
            .next_power_of_two();
        while cases < SMALL_MOST_CASES && cases.saturating_mul(entry_size.max(1)) < GROUP_BYTES {
            cases = cases.saturating_add(1).next_power_of_two();
        }
        cases
    } else {
        (count.saturating_mul(CASE_SHARE) / FILLED_CASES).next_power_of_two()
    };
    let align = entry_align.max(GROUP_BYTES);
    let control = entry_size.saturating_mul(cases).saturating_add(align - 1) & !(align - 1);
    control.saturating_add(cases).saturating_add(GROUP_BYTES)
}

/// The seed installed by the facade, shared by every seeded table created afterwards.
static INSTALLED_SEED: OnceLock<InstalledSeed> = OnceLock::new();

/// Counts the seeded tables created after the seed was installed, so that each gets its own
/// per-table seed.
static SEEDED_TABLES: AtomicU64 = AtomicU64::new(0);

/// Counts the seeded tables created while no seed was installed: each took the hash's own
/// seed, less protected, which the facade says once (`unseeded_tables`).
static UNSEEDED_TABLES: AtomicU64 = AtomicU64::new(0);

/// Fixed (math): the step between the per-table seeds of two tables created one after the
/// other: the odd constant of the golden ratio of the foundation, the increment of SplitMix64,
/// so that the steps never repeat before 2^64 tables. An invariant of the derivation, not a
/// behaviour.
const TABLE_SEED_STEP: u64 = t3dd_base::mix::GAMMA;

/// The seed drawn by the facade, in the two forms the hash takes.
struct InstalledSeed {
    /// The secret shared by every table.
    shared: SharedSeed,
    /// The first per-table seed.
    first_table: u64,
}

/// Installs the seed of the seeded tables: once, by the facade, at the first step of the
/// start, from `drawn_bits` (the system's entropy where the standard library has a source of
/// it; on the web, a seed the same from run to run of a build until the host of the web
/// export gives the entropy of the browser, P8b), before any module declares
/// anything. The first call wins and gets `true`; a later one changes nothing and gets
/// `false`, so that two tables of the process never disagree on their secret, and only the
/// host whose call put the seed reads `unseeded_tables`. A seeded table created before it (a
/// test, a tool without the facade) takes the hash's own seed, drawn from the addresses of
/// the process, and is counted.
pub fn install_hash_seed(seed: u64) -> bool {
    INSTALLED_SEED
        .set(InstalledSeed {
            shared: SharedSeed::from_u64(seed),
            first_table: seed.rotate_left(TABLE_SEED_ROTATION),
        })
        .is_ok()
}

/// Fixed (structure): rotation of the installed seed into the first per-table seed, half
/// the width of the word, so that the per-table and the shared parts are not the same word.
/// Any rotation but zero would do: an invariant of the derivation, not a behaviour.
const TABLE_SEED_ROTATION: u32 = u64::BITS / 2;

/// Whether `install_hash_seed` was called.
pub fn hash_seed_installed() -> bool {
    INSTALLED_SEED.get().is_some()
}

/// How many seeded tables were created while no seed was installed: each took the hash's own
/// seed, less protected against keys chosen to collide.
pub fn unseeded_tables() -> u64 {
    // Relaxed: a count read once, at the start, after the tables it counts were made.
    UNSEEDED_TABLES.load(Ordering::Relaxed)
}

/// The hash of the tables whose keys come from outside the process: `foldhash` with the
/// seed the facade installed (`install_hash_seed`), and a seed of its own per table. Its
/// debug form never shows the seed.
#[derive(Clone)]
pub struct SeededHash {
    state: SeedableRandomState,
}

impl SeededHash {
    /// The hash of a new table: the installed seed if there is one, the hash's own random
    /// seed otherwise.
    pub fn new() -> Self {
        let state = match INSTALLED_SEED.get() {
            Some(installed) => {
                let rank = SEEDED_TABLES.fetch_add(1, Ordering::Relaxed);
                let per_table = installed
                    .first_table
                    .wrapping_add(rank.wrapping_mul(TABLE_SEED_STEP));
                SeedableRandomState::with_seed(per_table, &installed.shared)
            }
            None => {
                // Relaxed: a count, read alone.
                UNSEEDED_TABLES.fetch_add(1, Ordering::Relaxed);
                SeedableRandomState::random()
            }
        };
        Self { state }
    }
}

impl fmt::Debug for SeededHash {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("SeededHash").finish_non_exhaustive()
    }
}

impl Default for SeededHash {
    fn default() -> Self {
        Self::new()
    }
}

impl BuildHasher for SeededHash {
    type Hasher = SeededHasher;

    #[inline]
    fn build_hasher(&self) -> SeededHasher {
        SeededHasher(self.state.build_hasher())
    }
}

/// The hasher of a seeded table: the library's, under our name.
#[derive(Clone)]
pub struct SeededHasher(FoldHasher<'static>);

impl Hasher for SeededHasher {
    #[inline]
    fn finish(&self) -> u64 {
        self.0.finish()
    }

    #[inline]
    fn write(&mut self, bytes: &[u8]) {
        self.0.write(bytes);
    }

    #[inline]
    fn write_u8(&mut self, value: u8) {
        self.0.write_u8(value);
    }

    #[inline]
    fn write_u16(&mut self, value: u16) {
        self.0.write_u16(value);
    }

    #[inline]
    fn write_u32(&mut self, value: u32) {
        self.0.write_u32(value);
    }

    #[inline]
    fn write_u64(&mut self, value: u64) {
        self.0.write_u64(value);
    }

    #[inline]
    fn write_u128(&mut self, value: u128) {
        self.0.write_u128(value);
    }

    #[inline]
    fn write_usize(&mut self, value: usize) {
        self.0.write_usize(value);
    }
}

#[cfg(test)]
mod tests {
    use core::hash::BuildHasher;

    use super::{
        FastMap, FastSet, SeededHash, SeededMap, SeededSet, TableArch, TableTarget, group_bytes,
    };

    /// The group of the table on each target, the web and the interpreter among them, by the
    /// rule of the pinned version: a target that never runs the tests is checked here.
    #[test]
    fn the_group_of_a_table_follows_its_target() {
        fn target(arch: TableArch, word_64: bool) -> TableTarget {
            TableTarget {
                arch,
                sse2: false,
                word_64,
                miri: false,
            }
        }
        let x86_64 = TableTarget {
            sse2: true,
            ..target(TableArch::X86_64, true)
        };
        let x86 = TableTarget {
            sse2: true,
            ..target(TableArch::X86, false)
        };
        let aarch64 = target(TableArch::Aarch64, true);
        let wasm32 = target(TableArch::Wasm32, false);
        let cases = [
            ("x86-64 with SSE2", x86_64, 16),
            (
                "x86-64 under the interpreter",
                TableTarget {
                    miri: true,
                    ..x86_64
                },
                8,
            ),
            ("x86 with SSE2", x86, 16),
            (
                "x86 under the interpreter",
                TableTarget { miri: true, ..x86 },
                4,
            ),
            ("x86 without SSE2", TableTarget { sse2: false, ..x86 }, 4),
            ("aarch64", aarch64, 8),
            (
                "aarch64 under the interpreter",
                TableTarget {
                    miri: true,
                    ..aarch64
                },
                8,
            ),
            ("wasm32", wasm32, 8),
            (
                "wasm32 under the interpreter",
                TableTarget {
                    miri: true,
                    ..wasm32
                },
                8,
            ),
            ("another 64-bit target", target(TableArch::Other, true), 8),
            ("another 32-bit target", target(TableArch::Other, false), 4),
        ];
        for (label, target, bytes) in cases {
            assert_eq!(group_bytes(target), bytes, "{label}");
        }
    }

    /// The bytes said for a table are those of the block it takes, for every count and size.
    #[test]
    fn the_bytes_of_a_table_are_known_before_it_is_made() {
        fn check<T: Eq + core::hash::Hash>() {
            for count in 0..3000 {
                let table = FastSet::<T>::with_capacity_and_hasher(count, Default::default());
                let said = super::table_bytes(count, size_of::<T>(), align_of::<T>());
                assert_eq!(
                    said,
                    table.allocation_size(),
                    "{count} of {}",
                    size_of::<T>()
                );
            }
        }
        check::<()>();
        check::<u8>();
        check::<u16>();
        check::<u32>();
        check::<(u64, u64)>();
        check::<[u64; 3]>();
        check::<u128>();
    }

    #[test]
    fn tables_store_and_find() {
        let mut fast: FastMap<u64, &str> = FastMap::default();
        let mut seeded: SeededMap<String, u32> = SeededMap::default();
        for at in 0..1000_u32 {
            fast.insert(u64::from(at), "value");
            seeded.insert(format!("key{at}"), at);
        }
        assert_eq!(fast.len(), 1000);
        assert_eq!(seeded.get("key999"), Some(&999));
        assert_eq!(seeded.get("key1000"), None);
        let fast_set: FastSet<u32> = (0..10).collect();
        let seeded_set: SeededSet<u32> = (0..10).collect();
        assert!(fast_set.contains(&9) && seeded_set.contains(&9));
    }

    #[test]
    fn one_seeded_hash_is_stable_and_two_tables_differ() {
        let first = SeededHash::new();
        let second = SeededHash::new();
        let key = "player.speed";
        assert_eq!(first.hash_one(key), first.clone().hash_one(key));
        // Two tables have two per-table seeds: the same key lands apart with near
        // certainty (one chance in 2^64 of a tie).
        assert_ne!(first.hash_one(key), second.hash_one(key));
    }

    #[test]
    fn a_table_lives_in_an_arena() {
        let arena = bumpalo::Bump::new();
        let mut table: hashbrown::HashMap<u32, u32, super::FastHash, &bumpalo::Bump> =
            hashbrown::HashMap::with_hasher_in(super::FastHash::default(), &arena);
        for at in 0..100 {
            table.insert(at, at * 2);
        }
        assert_eq!(table.get(&50), Some(&100));
        assert!(arena.allocated_bytes() > 0);
    }
}
