//! The syntax of the format, without world, reflection nor module: the cutting into blocks,
//! the reading of each block into a tree of TOML values, the syntax tree of a file (header,
//! objects by identity, blocks by type, fields by key, comments), its canonical writer, and
//! the scan of the types a file names. It compiles without the option `engine`: the merge
//! driver of the tool `t3dd` links it on a machine where no game is built
//! (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/007-multijoueur-fusion-et-usages-a-venir.md §3.19).

mod cell;
mod class;
pub(crate) mod copy;
mod cut;
pub(crate) mod events;
pub(crate) mod position;
pub(crate) mod read;
pub(crate) mod scalars;
mod scan;
pub(crate) mod tree;
pub(crate) mod value;
mod write;

pub use cell::{CellBase, CellFingerprint};
pub use class::{DocumentClass, DocumentFormat};
#[cfg(feature = "engine")]
pub(crate) use cut::OBJECT_LINE_TEXT;
pub use cut::{Blocks, SceneText, cut_blocks, cut_scene_text};
#[cfg(feature = "engine")]
pub(crate) use cut::{
    FILE_END_TABLE, comments_below, comments_under_blank, cut_header, file_end_lines,
    first_content, last_block_start, leaves_text_open, opens_object, own_comments_end, stays_apart,
};
pub use events::SyntaxEvent;
#[cfg(feature = "engine")]
pub(crate) use read::SHARDS_KEY;
pub use read::{
    KNOWN_CURVE_EDGES, KNOWN_CURVE_KINDS, RESERVED_HEAD_KEYS, RESERVED_INSTANCE_KEYS, SyntaxReader,
    read_source_tree,
};
pub use scan::{TypesUsed, scan_types};
pub use tree::{Entry, LoadMode, ObjectNode, SourceTree, Table, TableKind, ValueShape};
pub(crate) use write::SHARD_COUNT_REASON;
#[cfg(feature = "engine")]
pub(crate) use write::{SHARD_COUNT_MAX, SHARD_COUNT_MIN, is_shard_count};
pub use write::{TreeWriter, shard_of, write_source_tree};
