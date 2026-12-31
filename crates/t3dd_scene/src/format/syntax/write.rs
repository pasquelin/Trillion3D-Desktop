//! The canonical writer of a syntax tree (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/003-architecture-format-et-migration.md §3.4): the same tree gives the
//! same bytes, whatever the order of the edits, the machine or the count of workers, and the
//! text is TOML 1.0 that any TOML tool opens.
//!
//! The header first (the schema directive, the keys, the settings, the inclusions, the
//! variants), then the objects **in the order of the hierarchy** — a parent before its
//! children, siblings by their order key, then by identity; an object whose parent is not in
//! the document is a root — then the tables that end the file. A blank line before each table,
//! the comments of an element on the lines before it, the comment of a line after its value.
//! The values are copied: the tree holds them in canonical text.

use t3dd_base::{DECIMAL_64_BYTES, StableId, write_unsigned_decimal};

use crate::format::error::{SceneError, Unwritable};
use crate::format::syntax::scalars::write_key;
use crate::format::syntax::tree::{ObjectNode, SourceTree, Table, TableKind};
use crate::format::syntax::value::{NONE, to_u32};

/// Fixed (format): the turn that folds the session part of an identity onto its rank before
/// the mixing, half the bits of a part.
const SHARD_FOLD_TURN: u32 = u64::BITS / 2;

/// Fixed (format): the fewest shards of a document laid out in shards, which the reading of
/// the key `shards` and the writing both admit; the declaration of
/// `scene.file.default_shard_count` (lot scene-L6) reads it as its lower bound
/// (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/009-surface-de-commande.md §9, `004-identites-compositions-et-documents.md` A19.2 and 8).
pub(crate) const SHARD_COUNT_MIN: u32 = 2;

/// Fixed (format): the most shards of a document laid out in shards, read and written; the
/// upper bound of the same setting.
pub(crate) const SHARD_COUNT_MAX: u32 = 65_536;

/// What joins the two bounds in the text of a count of shards.
const SHARD_COUNT_THROUGH: &str = " to ";

/// What the refusal of a count of shards says before its bounds.
const SHARD_COUNT_REASON_HEAD: &str = "a count of shards is a power of two from ";

/// What the reading of the key `shards` expects, before its bounds.
const SHARD_COUNT_EXPECTED_HEAD: &str = "`shards` as a power of two from ";

/// The bytes of the text of the bounds of a count of shards after `head`: its words and two
/// numbers of 64 bits at their widest.
const fn shard_text_bytes(head: &str) -> usize {
    head.len() + SHARD_COUNT_THROUGH.len() + DECIMAL_64_BYTES + DECIMAL_64_BYTES
}

/// The text `head`, then the bounds of a count of shards, written at compile time into `N`
/// bytes: the bytes and their length.
const fn shard_text<const N: usize>(head: &str) -> ([u8; N], usize) {
    let mut bytes = [0_u8; N];
    let mut len = t3dd_base::put_text(&mut bytes, 0, head);
    len = put_number(&mut bytes, len, SHARD_COUNT_MIN);
    len = t3dd_base::put_text(&mut bytes, len, SHARD_COUNT_THROUGH);
    len = put_number(&mut bytes, len, SHARD_COUNT_MAX);
    (bytes, len)
}

/// Writes `value` in decimal into `bytes` from `at`; the length then.
const fn put_number(bytes: &mut [u8], at: usize, value: u32) -> usize {
    let (_, rest) = bytes.split_at_mut(at);
    // A widening cast: exact.
    at + write_unsigned_decimal(value as u64, rest)
}

/// The text of the first `len` bytes of `bytes`, all of them words and digits.
const fn shard_text_str(bytes: &'static [u8], len: usize) -> &'static str {
    let (text, _) = bytes.split_at(len);
    match core::str::from_utf8(text) {
        Ok(text) => text,
        Err(_) => panic!("the text of a count of shards is made of words and digits"),
    }
}

/// The refusal of a count of shards, its bounds written from the constants.
const SHARD_COUNT_REASON_TEXT: ([u8; shard_text_bytes(SHARD_COUNT_REASON_HEAD)], usize) =
    shard_text(SHARD_COUNT_REASON_HEAD);

/// What the reading of `shards` expects, its bounds written from the constants.
const SHARD_COUNT_EXPECTED_TEXT: ([u8; shard_text_bytes(SHARD_COUNT_EXPECTED_HEAD)], usize) =
    shard_text(SHARD_COUNT_EXPECTED_HEAD);

/// Why the writer refuses a count of shards: a power of two from `SHARD_COUNT_MIN` to
/// `SHARD_COUNT_MAX`.
pub(crate) const SHARD_COUNT_REASON: &str =
    shard_text_str(&SHARD_COUNT_REASON_TEXT.0, SHARD_COUNT_REASON_TEXT.1);

/// What the reading of the key `shards` expects: a power of two from `SHARD_COUNT_MIN` to
/// `SHARD_COUNT_MAX`.
pub(crate) const SHARD_COUNT_EXPECTED: &str =
    shard_text_str(&SHARD_COUNT_EXPECTED_TEXT.0, SHARD_COUNT_EXPECTED_TEXT.1);

/// Whether `count` is a count of shards: a power of two within the bounds.
pub(crate) fn is_shard_count(count: u32) -> bool {
    count.is_power_of_two() && (SHARD_COUNT_MIN..=SHARD_COUNT_MAX).contains(&count)
}

/// The shard of the object `id` among `shard_count` (a power of two, which the reading of the
/// key `shards` checks), in a document laid out in shards (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/003-architecture-format-et-migration.md §3.4): a fixed
/// mixing of its 128 bits, so that renaming or moving an object never changes its file.
/// Always below `shard_count`, whatever it is; a count of zero or one gives the first shard.
pub fn shard_of(id: StableId, shard_count: u32) -> u32 {
    // The two halves of the 128 bits, folded, then mixed by the finaliser of the one mixer of
    // the foundation: the bits the format fixed (`shards_keep_the_bits_of_the_format`).
    let x = t3dd_base::mix::finalize(id.rank() ^ id.session_part().rotate_left(SHARD_FOLD_TURN));
    let count = u64::from(shard_count.max(1));
    // A power of two takes the low bits; any other count, the remainder, which is the same
    // for a power of two.
    let shard = if count.is_power_of_two() {
        x & (count - 1)
    } else {
        x % count
    };
    u32::try_from(shard).unwrap_or_default()
}

/// The buffers of a writing, kept from one file to the next: a warm writer allocates nothing
/// but the growth of the text it writes.
#[derive(Default)]
pub struct TreeWriter {
    /// The objects sorted by (parent, order key, identity, rank).
    sorted: Vec<u32>,
    /// The parent of each object, as its rank; `NONE` for a root.
    parents: Vec<u32>,
    /// Whether each object is written.
    visited: Vec<bool>,
    /// The walk of the hierarchy: ranges of `sorted` still to visit.
    stack: Vec<(u32, u32)>,
    /// The objects in the order of the hierarchy.
    order: Vec<u32>,
    /// A key being composed.
    key: String,
}

/// Writes the whole of `tree` into `out`.
pub fn write_source_tree(tree: &SourceTree, out: &mut String) {
    TreeWriter::new().write(tree, out);
}

impl TreeWriter {
    /// A writer with empty buffers.
    pub fn new() -> Self {
        Self::default()
    }

    /// Writes the whole of `tree` into `out`.
    pub fn write(&mut self, tree: &SourceTree, out: &mut String) {
        self.write_head(tree, out);
        self.write_objects(tree, out);
        self.write_end(tree, out);
    }

    /// Writes the header of `tree`: the schema directive, the keys, the tables of the header.
    pub fn write_head(&mut self, tree: &SourceTree, out: &mut String) {
        if let Some(schema) = tree.schema() {
            out.push_str(crate::format::syntax::cut::SCHEMA_PREFIX);
            out.push_str(schema);
            out.push('\n');
        }
        for table in tree.head_tables() {
            self.write_table(tree, table, out);
        }
    }

    /// Writes the objects of `tree` in the order of the hierarchy.
    pub fn write_objects(&mut self, tree: &SourceTree, out: &mut String) {
        self.order_objects(tree);
        for index in 0..self.order.len() {
            if let Some(object) = self
                .order
                .get(index)
                .and_then(|&at| tree.objects().get(at as usize))
            {
                for table in tree.tables(object) {
                    self.write_table(tree, table, out);
                }
            }
        }
    }

    /// Writes the objects of `tree` laid out in `outs.len()` shards, each into its own text:
    /// the order of the hierarchy computed once, each object put in its shard in one pass,
    /// every shard in that order. A count of shards that is not a power of two from
    /// `SHARD_COUNT_MIN` to `SHARD_COUNT_MAX` is refused, nothing written.
    pub fn write_shards(
        &mut self,
        tree: &SourceTree,
        outs: &mut [String],
    ) -> Result<(), SceneError> {
        self.order_objects(tree);
        self.write_ordered_shards(tree, outs)
    }

    /// `write_shards` for a `tree` that holds a part of the objects of its document, in the order
    /// of the whole: the text of a shard never depends on the others written with it. The
    /// objects and all that is above them: the `parents` of each, by its rank among them, their
    /// order as siblings, and the rank in `tree` of those it holds.
    #[cfg(feature = "engine")]
    pub(crate) fn write_shards_of_part(
        &mut self,
        tree: &SourceTree,
        (parents, siblings, rank_in_tree): (
            impl Iterator<Item = u32>,
            impl Fn(u32, u32) -> core::cmp::Ordering,
            impl Fn(u32) -> Option<u32>,
        ),
        outs: &mut [String],
    ) -> Result<(), SceneError> {
        self.parents.clear();
        self.parents.extend(parents);
        self.order_by(siblings);
        self.order.retain_mut(|rank| {
            let held = rank_in_tree(*rank);
            *rank = held.unwrap_or(NONE);
            held.is_some()
        });
        self.write_ordered_shards(tree, outs)
    }

    /// Writes each object of `self.order` into the text of its shard.
    fn write_ordered_shards(
        &mut self,
        tree: &SourceTree,
        outs: &mut [String],
    ) -> Result<(), SceneError> {
        let count = u32::try_from(outs.len())
            .ok()
            .filter(|&count| is_shard_count(count))
            .ok_or(SceneError::ValueUnwritable(Unwritable::ShardCount))?;
        for index in 0..self.order.len() {
            let Some(object) = self
                .order
                .get(index)
                .and_then(|&at| tree.objects().get(at as usize))
            else {
                continue;
            };
            if let Some(out) = outs.get_mut(shard_of(object.id(), count) as usize) {
                for table in tree.tables(object) {
                    self.write_table(tree, table, out);
                }
            }
        }
        Ok(())
    }

    /// Writes the tables that end the file, then the comments after them.
    pub fn write_end(&mut self, tree: &SourceTree, out: &mut String) {
        for table in tree.trailer_tables() {
            self.write_table(tree, table, out);
        }
        let mut tail = tree.tail_comments().peekable();
        if tail.peek().is_some() && !out.is_empty() {
            out.push('\n');
        }
        for comment in tail {
            out.push_str(comment);
            out.push('\n');
        }
    }

    /// Writes one table: a blank line, its comments, its header line, its entries.
    pub fn write_table(&mut self, tree: &SourceTree, table: &Table, out: &mut String) {
        let head_keys = table.kind == TableKind::Head;
        if head_keys && tree.entries(table).is_empty() && table.leading.0 == table.leading.1 {
            return;
        }
        if !out.is_empty() && !head_keys {
            out.push('\n');
        }
        if table.kind == TableKind::Kept {
            out.push_str(tree.name(table).trim_end_matches(['\n', '\r']));
            out.push('\n');
            return;
        }
        for comment in tree.comment_range(table.leading) {
            out.push_str(comment);
            out.push('\n');
        }
        if !head_keys {
            self.write_header(tree, table, out);
            if let Some(comment) = tree.comment(table.trailing) {
                out.push(' ');
                out.push_str(comment);
            }
            out.push('\n');
        }
        for entry in tree.entries(table) {
            for comment in tree.leading_comments(entry) {
                out.push_str(comment);
                out.push('\n');
            }
            write_key(tree.key(entry), out);
            out.push_str(" = ");
            out.push_str(tree.value(entry));
            if let Some(comment) = tree.trailing_comment(entry) {
                out.push(' ');
                out.push_str(comment);
            }
            out.push('\n');
        }
    }

    /// Writes the header line of a table.
    fn write_header(&mut self, tree: &SourceTree, table: &Table, out: &mut String) {
        let line = match table.kind {
            TableKind::Head | TableKind::Kept => "",
            TableKind::Include => "[[include]]",
            TableKind::Variant => "[[variant]]",
            TableKind::VariantOverride => "[[variant.override]]",
            TableKind::Override => "[[override]]",
            TableKind::Removed => "[[removed]]",
            TableKind::ObjectKeys => "[[object]]",
            TableKind::ObjectOverride => "[[object.override]]",
            TableKind::Track => "[[object.track]]",
            TableKind::Curve => "[object.track.curve]",
            TableKind::Meta => "[object.meta]",
            TableKind::Settings => {
                out.push_str("[settings.");
                write_key(tree.name(table), out);
                out.push(']');
                return;
            }
            TableKind::Component => {
                self.key.clear();
                self.key.push_str(tree.name(table));
                self.key
                    .push(crate::format::syntax::read::VERSION_SEPARATOR);
                crate::format::syntax::scalars::write_i64(i64::from(table.version), &mut self.key);
                out.push_str("[object.");
                write_key(&self.key, out);
                out.push(']');
                return;
            }
            TableKind::Other { array } => {
                out.push_str(if array { "[[" } else { "[" });
                out.push_str(tree.name(table));
                out.push_str(if array { "]]" } else { "]" });
                return;
            }
        };
        out.push_str(line);
    }

    /// Puts the objects of `tree` in the order of the hierarchy, into `self.order`.
    fn order_objects(&mut self, tree: &SourceTree) {
        let objects = tree.objects();
        self.parents.clear();
        self.parents
            .extend(objects.iter().enumerate().map(|(rank, object)| {
                object
                    .parent()
                    .and_then(|parent| tree.index.get(&parent).copied())
                    .filter(|&parent| parent as usize != rank)
                    .unwrap_or(NONE)
            }));
        self.order_by(|a, b| sibling_order(tree, objects, a, b));
    }

    /// Puts the objects whose parents are in `self.parents` in the order of the hierarchy, those
    /// of one parent as `siblings` compares them, into `self.order`.
    fn order_by(&mut self, siblings: impl Fn(u32, u32) -> core::cmp::Ordering) {
        self.sorted.clear();
        self.sorted.extend(0..to_u32(self.parents.len()));
        let parents = &self.parents;
        self.sorted.sort_unstable_by(|&a, &b| {
            let parent = |rank: u32| parents.get(rank as usize).copied().unwrap_or(NONE);
            parent(a).cmp(&parent(b)).then_with(|| siblings(a, b))
        });
        self.visited.clear();
        self.visited.resize(self.parents.len(), false);
        self.order.clear();
        let roots = self.children_of(NONE);
        self.walk_from(roots);
        // Objects caught in a cycle of parents: each in sorted order, with its subtree.
        for index in 0..self.sorted.len() {
            let rank = self.sorted.get(index).copied().unwrap_or(NONE);
            if self.visited.get(rank as usize) == Some(&false) {
                self.walk_from((to_u32(index), to_u32(index + 1)));
            }
        }
    }

    /// The range of `sorted` that holds the children of `parent`.
    fn children_of(&self, parent: u32) -> (u32, u32) {
        let parent_of = |rank: &u32| self.parents.get(*rank as usize).copied().unwrap_or(NONE);
        let start = self.sorted.partition_point(|rank| parent_of(rank) < parent);
        let end = self
            .sorted
            .partition_point(|rank| parent_of(rank) <= parent);
        (to_u32(start), to_u32(end))
    }

    /// Visits the objects of the range of `sorted` and their subtrees, depth first.
    fn walk_from(&mut self, range: (u32, u32)) {
        self.stack.clear();
        self.stack.push(range);
        while let Some(top) = self.stack.last_mut() {
            if top.0 >= top.1 {
                self.stack.pop();
                continue;
            }
            let rank = self.sorted.get(top.0 as usize).copied().unwrap_or(NONE);
            top.0 += 1;
            match self.visited.get_mut(rank as usize) {
                Some(seen) if !*seen => *seen = true,
                _ => continue,
            }
            self.order.push(rank);
            let children = self.children_of(rank);
            self.stack.push(children);
        }
    }
}

/// The order of two siblings: by order key, then by identity, then by rank.
fn sibling_order(tree: &SourceTree, objects: &[ObjectNode], a: u32, b: u32) -> core::cmp::Ordering {
    match (objects.get(a as usize), objects.get(b as usize)) {
        (Some(first), Some(second)) => tree
            .object_order(first)
            .cmp(tree.object_order(second))
            .then(first.id().cmp(&second.id()))
            .then(a.cmp(&b)),
        _ => a.cmp(&b),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_count_of_shards_not_a_power_of_two_gives_a_shard_in_range() {
        for rank in 0..64 {
            let id = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, rank);
            assert!(shard_of(id, 3) < 3);
            assert_eq!(shard_of(id, 0), 0);
        }
    }

    #[test]
    fn shards_depend_on_the_identity_alone() {
        let id = StableId::from_parts(0x1f2c_4a1b_7e3d_5f60, 0x2a);
        let shard = shard_of(id, 256);
        assert!(shard < 256);
        assert_eq!(shard_of(id, 256), shard);
        let spread: std::collections::BTreeSet<u32> = (0..4096)
            .map(|rank| shard_of(StableId::from_parts(7, rank), 16))
            .collect();
        assert_eq!(spread.len(), 16);
    }

    /// The shard of an identity is fixed by the format: these bits, the same from one version of
    /// the engine to the next, whatever mixer computes them. Fault seen failing: a change of the
    /// mixing that moves every object of every document laid out in shards to another file.
    #[test]
    fn shards_keep_the_bits_of_the_format() {
        // Fixed (test): the widest count a mask of 31 bits takes, every bit of the mixing seen.
        const WIDE: u32 = 1 << 31;
        for (session, rank, shard) in [
            (0x1f2c_4a1b_7e3d_5f60, 0x2a, 0x4ce3_cb51),
            (7, 0, 0x7be1_b32b),
            (7, 1, 0x2fae_ea3a),
            (0, 0, 0),
            (u64::MAX, 0x1234_5678_9abc_def0, 0x225a_beab),
        ] {
            assert_eq!(
                shard_of(StableId::from_parts(session, rank), WIDE),
                shard,
                "{session:x} {rank:x}"
            );
        }
    }
}
