//! The engine's containers: hash tables, interned names, queues and rings between threads,
//! small containers, sets of bits (some shared between threads), content hashes, and the stable
//! order of a graph of indices.
//!
//! Work package P1. Design: `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`.
//!
//! The tables hash fast where the engine chooses the keys (`FastMap`) and with a seed drawn
//! at start where another chooses them (`SeededMap`). A name is interned once and compared
//! as a number (`NameId`); its text is read without a lock. Threads exchange values through
//! three forms, each of a capacity fixed at creation and without a node per message: the
//! bounded queue of several producers (`BoundedQueue`), the wait-free ring of one producer
//! and one consumer (`SpscRing`), and the ring of one writer whose records any thread reads
//! by number, without a lock (`SequencedRing`). None allocates once created. No `unsafe`
//! here: the libraries underneath write it, and the ring of numbered reads is made of
//! atomic words.

mod atomic_bits;
mod atomics;
mod bit_set;
pub mod codes;
mod content_hash;
mod entropy;
mod hash;
mod inline_vec;
mod names;
mod new_names;
mod order;
mod queue;
mod rank_stock;
pub mod rules;
mod segments;
mod sequenced;
pub mod settings;
mod spsc;

pub use atomic_bits::{AtomicBitSet, AtomicBits};
pub use bit_set::{BitSet, Ones, WORD_BITS, WordOnes, bit_place};
pub use content_hash::{
    CONTENT_HASH_BYTES, CONTENT_HASH_TEXT_BYTES, ContentHash, ContentHasher, ContentPart,
    content_is_parted, content_part_bytes, content_parts, name_head,
};
pub use entropy::{NoEntropy, drawn_bits, fill_system_bytes};
pub use hash::{
    FastHash, FastMap, FastSet, SeededHash, SeededHasher, SeededMap, SeededSet,
    hash_seed_installed, install_hash_seed, table_bytes, unseeded_tables,
};
pub use inline_vec::InlineVec;
pub use names::{
    InternedNames, NameError, NameId, NameStatus, apply_name_settings, find_name, intern,
    name_max_bytes, name_status, name_text,
};
pub use new_names::{NewNameError, NewNames};
pub use order::{OnCycle, reversed, stable_order};
pub use queue::BoundedQueue;
pub use rank_stock::RankStock;
pub use segments::doubling_segment;
pub use sequenced::{FixedRecord, ReadAfter, RingRead, RingReader, SequencedRing};
pub use settings::{DEFAULT_NAME_MAX_BYTES, NameSettingsValues};
pub use spsc::{SpscConsumer, SpscRing};
