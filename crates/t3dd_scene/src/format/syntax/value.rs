//! A tree of TOML values: ordered tables, lists, decoded scalars, and the comments around
//! them. What a block becomes when it cannot go straight to the reader of values: a block to
//! migrate (`BlockValue`), the keys of an object, its overrides, tracks and metadata, and
//! every block of the syntax tree before its values are put in canonical text.
//!
//! Nodes live in one vector and link to their children by index; texts live in one buffer.
//! Both keep their capacity from one block to the next: a warm tree allocates nothing. Every
//! walk is a loop over an explicit stack, never a recursion: a value nested without end
//! cannot exhaust the stack of a thread.

use crate::format::error::{ParseProblem, SceneError};
use crate::format::syntax::events::{KeyPath, Piece, PieceSink, SyntaxEvent};
use crate::format::syntax::scalars::{
    write_bool, write_date_time, write_f64, write_i64, write_key, write_text,
};

/// No node.
pub(crate) const NONE: u32 = u32::MAX;

/// Fixed (structure): the root of every tree, its first node: the table of the block.
pub(crate) const ROOT: u32 = 0;

/// What a node holds.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum NodeKind {
    /// Not yet given: the key of an entry whose value has not come.
    Unset,
    /// A table: its children are its entries, in order.
    Table,
    /// A list: its children are its items, in order.
    List,
    /// An integer.
    Int(i64),
    /// A float.
    Float(f64),
    /// A boolean.
    Bool(bool),
    /// A text: its range in the buffer of the tree.
    Text(u32, u32),
    /// A date or a time, as written: its range in the buffer.
    DateTime(u32, u32),
}

/// The marks of a node.
pub(crate) mod flag {
    /// Fixed (structure): defined, the lowest bit of the marks: by a header, or as the value
    /// of an entry; a header may not define it again.
    pub(crate) const DEFINED: u8 = 1;
    /// Written inline (an inline table, a list value): closed to headers and dotted keys.
    pub(crate) const INLINE: u8 = 1 << 1;
    /// A list of tables made by `[[…]]` headers.
    pub(crate) const TABLE_ARRAY: u8 = 1 << 2;
    /// A table opened by a header line.
    pub(crate) const HEADER: u8 = 1 << 3;
    /// A table a dotted key inside an inline table opened: another dotted key opens it again.
    pub(crate) const DOTTED: u8 = 1 << 4;
    /// A field a migration set aside: out of reach of its block, read as a field its type
    /// does not know, where it lies.
    pub(crate) const SET_ASIDE: u8 = 1 << 5;
}

/// What the key of a field set aside starts with, as the reader of values sees it: no name
/// of a field starts so, the field is unknown to its type whatever its name.
#[cfg(feature = "engine")]
pub(crate) const SET_ASIDE_MARK: char = '\u{0}';

/// One node.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Node {
    pub(crate) kind: NodeKind,
    /// The key in its table, as a range of the buffer; empty for an item or the root.
    pub(crate) key: (u32, u32),
    pub(crate) first: u32,
    pub(crate) last: u32,
    pub(crate) next: u32,
    /// Where the entry or the table starts in the text read (its leading comments
    /// included), and where it ends.
    pub(crate) start: u32,
    pub(crate) end: u32,
    /// Where the value alone lies.
    pub(crate) value_start: u32,
    pub(crate) value_end: u32,
    pub(crate) flags: u8,
    /// The comments on the lines before it, as a range of the list of comments.
    pub(crate) leading: (u32, u32),
    /// The comment that ends its line, as an index of the list of comments.
    pub(crate) trailing: u32,
}

impl Node {
    fn new(kind: NodeKind, key: (u32, u32)) -> Self {
        Self {
            kind,
            key,
            first: NONE,
            last: NONE,
            next: NONE,
            start: 0,
            end: 0,
            // A node made, not read, has no place: `NONE` until a value is read into it.
            value_start: NONE,
            value_end: 0,
            flags: 0,
            leading: (0, 0),
            trailing: NONE,
        }
    }

    /// Whether the node holds a table or a list.
    pub(crate) fn is_container(&self) -> bool {
        matches!(self.kind, NodeKind::Table | NodeKind::List)
    }
}

/// One step of a walk: a container, and the next of its children to visit.
#[derive(Clone, Copy, Debug)]
pub(crate) struct WalkFrame {
    node: u32,
    next: u32,
    first: bool,
    multi_line: bool,
}

/// A tree of values, and what its builder needs between two pieces.
#[derive(Debug, Default)]
pub(crate) struct ValueTree {
    pub(crate) nodes: Vec<Node>,
    pub(crate) text: String,
    /// The ranges of the comments, in the buffer.
    pub(crate) comments: Vec<(u32, u32)>,
    /// Where each comment that came inside a value starts in the file: it lies before the end of
    /// that value. `NONE` for any other.
    inner_starts: Vec<u32>,
    /// Whether a step made, or renamed, a field to the name of a field set aside: refused,
    /// the step fails.
    #[cfg(feature = "engine")]
    aside_name_taken: bool,
    /// The reader of a value a migration step writes as TOML, and its line, kept.
    #[cfg(feature = "engine")]
    pub(crate) parser: crate::format::syntax::events::Driver,
    #[cfg(feature = "engine")]
    pub(crate) line: String,
    /// The pairs of nodes a copy of a value walks, kept from one copy to the next.
    #[cfg(feature = "engine")]
    copies: Vec<(u32, u32)>,
    /// What the steps of an object changed, given back when one fails.
    #[cfg(feature = "engine")]
    saved: SavedNodes,
    build: Build,
}

/// The tree before the steps of an object, as what they changed since: an object costs its own
/// nodes, never those of the objects beside it. Its room is kept from one to the next.
#[cfg(feature = "engine")]
#[derive(Debug, Default)]
struct SavedNodes {
    /// Whether the changes are noted.
    noting: bool,
    /// The counts of nodes and of comments before.
    nodes: usize,
    comments: usize,
    /// Each node of before about to change, as it was: the first note of a node is the one of
    /// before.
    changed: Vec<(u32, Node)>,
}

/// The state of the builder.
#[derive(Debug, Default)]
struct Build {
    /// The table the entries go to.
    current: u32,
    /// The node that waits for its value.
    slot: Option<u32>,
    /// The containers of the value being read.
    stack: Vec<u32>,
    /// The entry being read.
    entry: u32,
    /// The comments that wait for the next node, by their index in the list of comments: on
    /// their own lines, or ending a line whose element already has one.
    pending: Vec<u32>,
    /// How many of them, the first ones, came inside the last value or at the end of its line:
    /// they go to the next field, or stay to that of the value when its table has none after.
    pending_held: usize,
    /// Where the first of those comments outside any value starts: where the next node
    /// starts. A comment inside a value never moves it before the end of that value.
    pending_start: Option<u32>,
    /// Whether the last key read inside an inline table names a table a dotted key opened:
    /// the dotted table that comes next opens it again.
    reopen: bool,
    /// The node a comment at the end of its line goes to.
    last_done: u32,
    /// The first error of the grammar: where, and what.
    error: Option<(u32, ParseProblem)>,
}

impl ValueTree {
    /// An empty tree, with its root.
    pub(crate) fn new() -> Self {
        let mut tree = Self::default();
        tree.clear();
        tree
    }

    /// Empties the tree, keeping the capacity, and makes its root.
    pub(crate) fn clear(&mut self) {
        self.nodes.clear();
        self.text.clear();
        self.comments.clear();
        self.inner_starts.clear();
        #[cfg(feature = "engine")]
        {
            self.aside_name_taken = false;
            self.forget_saved();
        }
        self.nodes.push(Node::new(NodeKind::Table, (0, 0)));
        if let Some(root) = self.nodes.first_mut() {
            root.flags = flag::DEFINED;
        }
        self.build.current = ROOT;
        self.build.slot = None;
        self.build.stack.clear();
        self.build.entry = NONE;
        self.build.pending.clear();
        self.build.pending_held = 0;
        self.build.pending_start = None;
        self.build.reopen = false;
        self.build.last_done = NONE;
        self.build.error = None;
    }

    /// The node `id`.
    pub(crate) fn node(&self, id: u32) -> Option<&Node> {
        self.nodes.get(id as usize)
    }

    fn node_mut(&mut self, id: u32) -> Option<&mut Node> {
        let node = self.nodes.get_mut(id as usize)?;
        #[cfg(feature = "engine")]
        if self.saved.noting && (id as usize) < self.saved.nodes {
            self.saved.changed.push((id, *node));
        }
        Some(node)
    }

    /// The kind of `id`; `Unset` for no node.
    pub(crate) fn kind(&self, id: u32) -> NodeKind {
        self.node(id).map_or(NodeKind::Unset, |node| node.kind)
    }

    /// A range of the buffer, as text.
    pub(crate) fn range(&self, (start, end): (u32, u32)) -> &str {
        self.text
            .get(start as usize..end as usize)
            .unwrap_or_default()
    }

    /// The key of `id`.
    pub(crate) fn key(&self, id: u32) -> &str {
        self.node(id).map_or("", |node| self.range(node.key))
    }

    /// The text of a text node, or the raw text of a date; `None` for another kind.
    pub(crate) fn text_of(&self, id: u32) -> Option<&str> {
        match self.kind(id) {
            NodeKind::Text(start, end) | NodeKind::DateTime(start, end) => {
                Some(self.range((start, end)))
            }
            _ => None,
        }
    }

    /// The table the builder adds entries to: the last one a header opened.
    #[cfg(feature = "engine")]
    pub(crate) fn current_table(&self) -> u32 {
        self.build.current
    }

    /// The first error of the grammar met by the builder.
    pub(crate) fn error(&self) -> Option<(u32, ParseProblem)> {
        self.build.error
    }

    /// The comments that came after the last node, by their index in the list of comments.
    pub(crate) fn tail_comments(&self) -> &[u32] {
        &self.build.pending
    }

    /// Gives `visit` the node `id`, then, in the order of the file, each node of the tables a header
    /// line or a dotted key opened under it: those whose comments lie outside any value, and go to
    /// `id` once it is written as one value. `nodes`: the buffer of the walk.
    pub(crate) fn each_opened(&self, id: u32, nodes: &mut Vec<u32>, visit: &mut dyn FnMut(u32)) {
        nodes.clear();
        let mut next = Some(id);
        while let Some(id) = next {
            visit(id);
            // A table a header line or a dotted key opened, a list of `[[…]]` tables.
            let opened = self.node(id).is_some_and(|found| match found.kind {
                NodeKind::Table => {
                    found.flags & flag::INLINE == 0 || found.flags & flag::DOTTED != 0
                }
                NodeKind::List => found.flags & flag::TABLE_ARRAY != 0,
                _ => false,
            });
            if opened {
                // In the order of the table: pushed, then turned.
                let from = nodes.len();
                nodes.extend(self.children(id));
                if let Some(added) = nodes.get_mut(from..) {
                    added.reverse();
                }
            }
            next = nodes.pop();
        }
    }

    /// Where the comment at `index` starts in the file when it came inside a value; `NONE`
    /// otherwise.
    pub(crate) fn inner_start(&self, index: u32) -> u32 {
        self.inner_starts
            .get(index as usize)
            .copied()
            .unwrap_or(NONE)
    }

    /// The text of the comment at `index` of the list.
    pub(crate) fn comment(&self, index: u32) -> &str {
        self.comments
            .get(index as usize)
            .map_or("", |&range| self.range(range))
    }

    /// Stores `text` in the buffer; its range.
    pub(crate) fn store(&mut self, text: &str) -> (u32, u32) {
        stored(&mut self.text, text)
    }

    /// The children of `parent`, in order.
    pub(crate) fn children(&self, parent: u32) -> Children<'_> {
        Children {
            tree: self,
            next: self.node(parent).map_or(NONE, |node| node.first),
        }
    }

    /// The child of the table `parent` whose key is `key`; a field set aside is none.
    pub(crate) fn find(&self, parent: u32, key: &str) -> Option<u32> {
        // One look at each node: this runs for every key read.
        self.children(parent).find(|&child| {
            self.node(child).is_some_and(|node| {
                node.flags & flag::SET_ASIDE == 0 && self.range(node.key) == key
            })
        })
    }

    /// Keeps the nodes as they are, before steps that may change any of them: `restore`
    /// gives them back, `forget_saved` lets the steps stand. The text only grows, so the ranges
    /// they hold stay valid.
    #[cfg(feature = "engine")]
    pub(crate) fn save(&mut self) {
        self.saved.changed.clear();
        self.saved.nodes = self.nodes.len();
        self.saved.comments = self.comments.len();
        self.saved.noting = true;
    }

    /// Lets what changed since `save` stand.
    #[cfg(feature = "engine")]
    pub(crate) fn forget_saved(&mut self) {
        self.saved.changed.clear();
        self.saved.noting = false;
    }

    /// Gives back the nodes `save` kept: what the steps since changed, added or moved is
    /// undone.
    #[cfg(feature = "engine")]
    pub(crate) fn restore(&mut self) {
        self.nodes.truncate(self.saved.nodes);
        // The last change first: the oldest note of a node, the one of before, stays.
        for (id, before) in self.saved.changed.drain(..).rev() {
            if let Some(node) = self.nodes.get_mut(id as usize) {
                *node = before;
            }
        }
        self.saved.noting = false;
        self.comments.truncate(self.saved.comments);
        self.inner_starts.truncate(self.saved.comments);
        self.aside_name_taken = false;
    }

    /// Whether `id` is a field a migration set aside.
    pub(crate) fn is_set_aside(&self, id: u32) -> bool {
        self.node(id)
            .is_some_and(|node| node.flags & flag::SET_ASIDE != 0)
    }

    /// Sets aside the field `id`: it stays where it is, its key copied right after the mark,
    /// so that the reader of values sees the mark and every other reader the name.
    #[cfg(feature = "engine")]
    pub(crate) fn set_field_aside(&mut self, id: u32) {
        let Some((key_start, key_end)) = self.node(id).map(|node| node.key) else {
            return;
        };
        self.text.push(SET_ASIDE_MARK);
        let start = to_u32(self.text.len());
        self.text
            .extend_from_within(key_start as usize..key_end as usize);
        let end = to_u32(self.text.len());
        if let Some(node) = self.node_mut(id) {
            node.key = (start, end);
            node.flags |= flag::SET_ASIDE;
        }
    }

    /// The key the reader of values sees for `id`: for a field set aside, with the mark that
    /// lies just before it.
    #[cfg(feature = "engine")]
    fn read_key(&self, id: u32) -> &str {
        match self.node(id) {
            Some(node) if node.flags & flag::SET_ASIDE != 0 => {
                let mark = to_u32(SET_ASIDE_MARK.len_utf8());
                self.range((node.key.0.saturating_sub(mark), node.key.1))
            }
            Some(node) => self.range(node.key),
            None => "",
        }
    }

    /// Whether the table `parent` holds a field set aside named `key`.
    #[cfg(feature = "engine")]
    pub(crate) fn aside_named(&self, parent: u32, key: &str) -> bool {
        self.children(parent).any(|child| {
            self.node(child).is_some_and(|node| {
                node.flags & flag::SET_ASIDE != 0 && self.range(node.key) == key
            })
        })
    }

    /// Says that a step made or renamed a field to the name of a field set aside.
    #[cfg(feature = "engine")]
    pub(crate) fn refuse_aside_name(&mut self) {
        self.aside_name_taken = true;
    }

    /// Whether a step made or renamed a field to the name of a field set aside, since the
    /// last call; the mark taken.
    #[cfg(feature = "engine")]
    pub(crate) fn take_aside_name_taken(&mut self) -> bool {
        core::mem::take(&mut self.aside_name_taken)
    }

    /// Moves every field set aside under `id`, at any depth, to the end of the table `root`:
    /// a table replaced, removed or renamed never takes with it, nor moves, a field set aside.
    /// `leaving`, a field that leaves under another name (`NONE` for none), frees its name,
    /// as `id` does.
    #[cfg(feature = "engine")]
    pub(crate) fn rescue_aside(&mut self, id: u32, root: u32, leaving: u32) {
        let mut pairs = core::mem::take(&mut self.copies);
        pairs.clear();
        self.push_children_reversed(id, &mut pairs);
        // Depth first, each table's children in their order: the fields moved keep the order
        // they are read in.
        while let Some((parent, node)) = pairs.pop() {
            if self.is_set_aside(node) {
                // A name the block already holds, as a field or set aside: two fields would
                // share it; the step fails, the field still kept.
                let key = self.key(node);
                let taken = self
                    .children(root)
                    .any(|child| child != id && child != leaving && self.key(child) == key);
                if taken {
                    self.refuse_aside_name();
                }
                self.unlink(parent, node);
                self.append(root, node);
                continue;
            }
            self.push_children_reversed(node, &mut pairs);
        }
        self.copies = pairs;
    }

    /// Pushes onto `pairs` each child of `parent` with it, the last first: popped, they come
    /// in their order.
    #[cfg(feature = "engine")]
    fn push_children_reversed(&self, parent: u32, pairs: &mut Vec<(u32, u32)>) {
        let from = pairs.len();
        let mut child = self.node(parent).map_or(NONE, |node| node.first);
        while child != NONE {
            pairs.push((parent, child));
            child = self.node(child).map_or(NONE, |node| node.next);
        }
        if let Some(pushed) = pairs.get_mut(from..) {
            pushed.reverse();
        }
    }

    /// Links the node `id`, out of any table, at the end of `parent`.
    fn append(&mut self, parent: u32, id: u32) {
        let last = self.node(parent).map_or(NONE, |node| node.last);
        if let Some(previous) = self.node_mut(last) {
            previous.next = id;
        }
        if let Some(parent) = self.node_mut(parent) {
            if parent.first == NONE {
                parent.first = id;
            }
            parent.last = id;
        }
    }

    /// Adds a child of `kind` to `parent`, at the end, under `key`.
    pub(crate) fn add(&mut self, parent: u32, key: (u32, u32), kind: NodeKind) -> u32 {
        let id = to_u32(self.nodes.len());
        self.nodes.push(Node::new(kind, key));
        self.append(parent, id);
        id
    }

    /// Adds a child under the text `key`.
    pub(crate) fn add_keyed(&mut self, parent: u32, key: &str, kind: NodeKind) -> u32 {
        let key = self.store(key);
        self.add(parent, key, kind)
    }

    /// Takes `child` out of `parent`; it stays in the vector, unreachable.
    #[cfg(feature = "engine")]
    pub(crate) fn unlink(&mut self, parent: u32, child: u32) {
        let mut previous = NONE;
        let mut at = self.node(parent).map_or(NONE, |node| node.first);
        while at != NONE && at != child {
            previous = at;
            at = self.node(at).map_or(NONE, |node| node.next);
        }
        if at == NONE {
            return;
        }
        let next = self.node(child).map_or(NONE, |node| node.next);
        if let Some(previous) = self.node_mut(previous) {
            previous.next = next;
        }
        if let Some(parent) = self.node_mut(parent) {
            if parent.first == child {
                parent.first = next;
            }
            if parent.last == child {
                parent.last = previous;
            }
        }
        if let Some(child) = self.node_mut(child) {
            child.next = NONE;
        }
    }

    /// Gives `id` the key `key`.
    #[cfg(feature = "engine")]
    pub(crate) fn rename(&mut self, id: u32, key: &str) {
        let key = self.store(key);
        self.set_key(id, key);
    }

    /// Sets the kind of `id`.
    #[cfg(feature = "engine")]
    pub(crate) fn set_kind(&mut self, id: u32, kind: NodeKind) {
        if let Some(node) = self.node_mut(id) {
            node.kind = kind;
        }
    }

    /// Copies the value of `source` into `target`, which takes its kind, the marks of its
    /// form (inline, opened by a header, a list of `[[…]]` tables) and a copy of its children;
    /// a loop over a stack of pairs, never a recursion. A text is shared, not copied: the
    /// buffer only grows until the tree is cleared, so its range stays valid. The copy lies
    /// beside its source, under the same table: the same form holds there.
    #[cfg(feature = "engine")]
    pub(crate) fn copy_into(&mut self, source: u32, target: u32) {
        let mut pairs = core::mem::take(&mut self.copies);
        pairs.clear();
        pairs.push((source, target));
        while let Some((from, to)) = pairs.pop() {
            let kind = self.kind(from);
            let form = self.node(from).map_or(0, |node| node.flags) & !flag::SET_ASIDE;
            if let Some(node) = self.node_mut(to) {
                node.kind = kind;
                node.flags = form | flag::DEFINED;
            }
            let mut child = self.node(from).map_or(NONE, |node| node.first);
            while child != NONE {
                // A field set aside stays with its block: never copied as a field.
                if !self.is_set_aside(child) {
                    let key = self.node(child).map_or((0, 0), |node| node.key);
                    let copy = self.add(to, key, NodeKind::Unset);
                    pairs.push((child, copy));
                }
                child = self.node(child).map_or(NONE, |node| node.next);
            }
        }
        self.copies = pairs;
    }

    /// Stores the key of a block, `<type>@<version>`, in the buffer; its range.
    #[cfg(feature = "engine")]
    pub(crate) fn store_block_key(&mut self, type_name: &str, version: u32) -> (u32, u32) {
        let start = to_u32(self.text.len());
        self.text.push_str(type_name);
        self.text
            .push(crate::format::syntax::read::VERSION_SEPARATOR);
        crate::format::syntax::scalars::write_i64(i64::from(version), &mut self.text);
        (start, to_u32(self.text.len()))
    }

    /// Gives `id` the key stored at `key`.
    #[cfg(feature = "engine")]
    pub(crate) fn set_key(&mut self, id: u32, key: (u32, u32)) {
        if let Some(node) = self.node_mut(id) {
            node.key = key;
        }
    }

    /// Sets a text value.
    #[cfg(feature = "engine")]
    pub(crate) fn set_text(&mut self, id: u32, text: &str) {
        let (start, end) = self.store(text);
        self.set_kind(id, NodeKind::Text(start, end));
    }

    // ---- building, from the pieces of a block ----

    /// Builds into the table `table` from now on: the pieces of a header-less text (the
    /// value of a field added by a migration, a fixture) go to it.
    #[cfg(feature = "engine")]
    pub(crate) fn build_into(&mut self, table: u32) {
        self.build.current = table;
        self.build.slot = None;
        self.build.stack.clear();
        self.build.pending.clear();
        self.build.pending_held = 0;
        self.build.pending_start = None;
        self.build.reopen = false;
        self.build.last_done = table;
        self.build.error = None;
    }

    fn fail(&mut self, at: usize, problem: ParseProblem) {
        if self.build.error.is_none() {
            self.build.error = Some((to_u32(at), problem));
        }
    }

    /// The table under `node` named `key`, made when absent: the step of a dotted key or of
    /// a header. Into a list of tables, its last table.
    fn descend(&mut self, node: u32, key: &str, at: usize) -> Option<u32> {
        match self.find(node, key) {
            Some(child) => {
                let found = *self.node(child)?;
                match found.kind {
                    NodeKind::Table if found.flags & flag::INLINE == 0 => Some(child),
                    NodeKind::List if found.flags & flag::TABLE_ARRAY != 0 => {
                        Some(found.last).filter(|&last| last != NONE)
                    }
                    _ => {
                        self.fail(at, ParseProblem::Duplicate);
                        None
                    }
                }
            }
            None => {
                let table = self.add_keyed(node, key, NodeKind::Table);
                if let Some(found) = self.node_mut(table) {
                    found.start = to_u32(at);
                }
                Some(table)
            }
        }
    }

    /// Gives the comments waiting to `id`, which starts at `start`, or at the first of them
    /// outside a value.
    fn attach_pending(&mut self, id: u32, start: usize) {
        let mut pending = core::mem::take(&mut self.build.pending);
        let leading = self.one_range((0, 0), &pending);
        let start = self.build.pending_start.unwrap_or(to_u32(start));
        pending.clear();
        self.build.pending = pending;
        self.build.pending_held = 0;
        self.build.pending_start = None;
        if let Some(node) = self.node_mut(id) {
            node.start = start;
            node.leading = leading;
        }
    }

    /// The table being read ends, with the text or at a header: the comments inside its last
    /// value stay to the field of that value, on the lines before it.
    pub(crate) fn end_table(&mut self) {
        let held = core::mem::take(&mut self.build.pending_held);
        if held == 0 {
            return;
        }
        let mut pending = core::mem::take(&mut self.build.pending);
        if self.lead_with(
            self.build.last_done,
            pending.get(..held).unwrap_or_default(),
        ) {
            pending.drain(..held);
        }
        self.build.pending = pending;
    }

    /// Adds the comments `added` to those on the lines before `id`; whether there is such a node.
    fn lead_with(&mut self, id: u32, added: &[u32]) -> bool {
        let Some(before) = self.node(id).map(|node| node.leading) else {
            return false;
        };
        let leading = self.one_range(before, added);
        if let Some(node) = self.node_mut(id) {
            node.leading = leading;
        }
        true
    }

    /// The comments of the range `before` then those `added`, as one range of the list: copied
    /// to its end when others lie between them (the texts stay where they are).
    fn one_range(&mut self, before: (u32, u32), added: &[u32]) -> (u32, u32) {
        let (Some(&first), Some(&last)) = (added.first(), added.last()) else {
            return before;
        };
        let alone = before.0 == before.1;
        if to_u32(added.len()) == last - first + 1 && (alone || before.1 == first) {
            return (if alone { first } else { before.0 }, last + 1);
        }
        let start = to_u32(self.comments.len());
        for index in before.0..before.1 {
            self.copy_comment(index);
        }
        for &index in added {
            self.copy_comment(index);
        }
        (start, to_u32(self.comments.len()))
    }

    /// Adds the comment `index` again at the end of the list.
    fn copy_comment(&mut self, index: u32) {
        let range = self.comments.get(index as usize).copied();
        let inner = self.inner_starts.get(index as usize).copied();
        self.comments.push(range.unwrap_or_default());
        self.inner_starts.push(inner.unwrap_or(NONE));
    }

    fn header(&mut self, path: KeyPath<'_>, array: bool, start: usize, end: usize) {
        self.build.stack.clear();
        self.build.slot = None;
        self.end_table();
        let Some(last_index) = path.len().checked_sub(1) else {
            self.fail(start, ParseProblem::Syntax);
            return;
        };
        let mut node = ROOT;
        for index in 0..last_index {
            match self.descend(node, path.get(index), start) {
                Some(next) => node = next,
                None => return,
            }
        }
        let last = path.get(last_index);
        let table = if array {
            let list = match self.find(node, last) {
                Some(child)
                    if self.node(child).is_some_and(|found| {
                        found.kind == NodeKind::List && found.flags & flag::TABLE_ARRAY != 0
                    }) =>
                {
                    child
                }
                Some(_) => {
                    self.fail(start, ParseProblem::Duplicate);
                    return;
                }
                None => {
                    let list = self.add_keyed(node, last, NodeKind::List);
                    if let Some(found) = self.node_mut(list) {
                        found.flags = flag::DEFINED | flag::TABLE_ARRAY;
                    }
                    list
                }
            };
            self.add(list, (0, 0), NodeKind::Table)
        } else {
            match self.find(node, last) {
                Some(child)
                    if self.node(child).is_some_and(|found| {
                        found.kind == NodeKind::Table && found.flags & flag::DEFINED == 0
                    }) =>
                {
                    child
                }
                Some(_) => {
                    self.fail(start, ParseProblem::Duplicate);
                    return;
                }
                None => self.add_keyed(node, last, NodeKind::Table),
            }
        };
        if let Some(found) = self.node_mut(table) {
            found.flags |= flag::DEFINED | flag::HEADER;
            found.value_start = to_u32(start);
            found.value_end = to_u32(end);
            found.end = to_u32(end);
        }
        self.attach_pending(table, start);
        self.build.current = table;
        self.build.last_done = table;
    }

    fn entry(&mut self, path: KeyPath<'_>, start: usize) {
        self.build.stack.clear();
        let Some(last_index) = path.len().checked_sub(1) else {
            self.fail(start, ParseProblem::Syntax);
            return;
        };
        let mut node = self.build.current;
        for index in 0..last_index {
            match self.descend(node, path.get(index), start) {
                Some(next) => node = next,
                None => {
                    self.build.slot = None;
                    return;
                }
            }
        }
        let last = path.get(last_index);
        if self.find(node, last).is_some() {
            self.fail(start, ParseProblem::Duplicate);
            self.build.slot = None;
            return;
        }
        let entry = self.add_keyed(node, last, NodeKind::Unset);
        if let Some(found) = self.node_mut(entry) {
            found.flags = flag::DEFINED;
        }
        self.attach_pending(entry, start);
        self.build.slot = Some(entry);
        self.build.entry = entry;
    }

    /// The node the next value goes to, and whether it is new: a new item inside a list, the
    /// slot of the entry otherwise.
    fn take_slot(&mut self) -> Option<(u32, bool)> {
        if let Some(&top) = self.build.stack.last()
            && self.kind(top) == NodeKind::List
        {
            return Some((self.add(top, (0, 0), NodeKind::Unset), true));
        }
        self.build.slot.take().map(|slot| (slot, false))
    }

    fn value(&mut self, event: SyntaxEvent<'_>, start: usize, end: usize) {
        match event {
            SyntaxEvent::TableEnd | SyntaxEvent::ListEnd => {
                if let Some(id) = self.build.stack.pop()
                    && let Some(node) = self.node_mut(id)
                {
                    node.value_end = to_u32(end);
                }
                return;
            }
            SyntaxEvent::Key(key) => {
                let Some(&table) = self.build.stack.last() else {
                    self.fail(start, ParseProblem::Syntax);
                    return;
                };
                if let Some(found) = self.find(table, key) {
                    // A table a dotted key opened is opened again by the next dotted key.
                    let dotted = self.node(found).is_some_and(|node| {
                        node.kind == NodeKind::Table && node.flags & flag::DOTTED != 0
                    });
                    if dotted {
                        self.build.slot = Some(found);
                        self.build.reopen = true;
                        return;
                    }
                    self.fail(start, ParseProblem::Duplicate);
                    self.build.slot = None;
                    return;
                }
                let entry = self.add_keyed(table, key, NodeKind::Unset);
                if let Some(node) = self.node_mut(entry) {
                    node.start = to_u32(start);
                    node.flags = flag::DEFINED;
                }
                self.build.slot = Some(entry);
                return;
            }
            _ => {}
        }
        if core::mem::take(&mut self.build.reopen) {
            match (event, self.build.slot.take()) {
                (SyntaxEvent::DottedTable, Some(table)) => self.build.stack.push(table),
                _ => self.fail(start, ParseProblem::Duplicate),
            }
            return;
        }
        let Some((id, fresh)) = self.take_slot() else {
            return;
        };
        let kind = match event {
            SyntaxEvent::TableStart | SyntaxEvent::DottedTable => NodeKind::Table,
            SyntaxEvent::ListStart => NodeKind::List,
            SyntaxEvent::Int(value) => NodeKind::Int(value),
            SyntaxEvent::Float(value) => NodeKind::Float(value),
            SyntaxEvent::Bool(value) => NodeKind::Bool(value),
            SyntaxEvent::Text(text) => {
                let (start, end) = self.store(text);
                NodeKind::Text(start, end)
            }
            SyntaxEvent::DateTime(text) => {
                let (start, end) = self.store(text);
                NodeKind::DateTime(start, end)
            }
            SyntaxEvent::Key(_) | SyntaxEvent::TableEnd | SyntaxEvent::ListEnd => NodeKind::Unset,
        };
        if let Some(node) = self.node_mut(id) {
            node.kind = kind;
            node.value_start = to_u32(start);
            node.value_end = to_u32(end);
            node.flags |= flag::DEFINED;
            if matches!(kind, NodeKind::Table | NodeKind::List) {
                node.flags |= flag::INLINE;
            }
            if event == SyntaxEvent::DottedTable {
                node.flags |= flag::DOTTED;
            }
            // An item of a list starts with its value; an entry started with its key.
            if fresh {
                node.start = to_u32(start);
            }
        }
        if matches!(kind, NodeKind::Table | NodeKind::List) {
            self.build.stack.push(id);
        }
    }

    fn entry_end(&mut self, end: usize) {
        let entry = self.build.entry;
        if let Some(node) = self.node_mut(entry) {
            node.end = to_u32(end);
        }
        let current = self.build.current;
        if let Some(table) = self.node_mut(current) {
            table.end = table.end.max(to_u32(end));
        }
        self.build.last_done = entry;
        self.build.slot = None;
    }

    /// A comment: at the end of a line, to the element of that line — inside a value, the
    /// field being read — when it has none yet; the one after a value takes the place of one
    /// inside it, which goes on the lines before the field. On its own line, or the second inside
    /// a value, to the next node, on the lines before it; but one inside the last value of a
    /// table stays to the field of that value (`end_table`).
    fn on_comment(&mut self, text: &str, start: usize, own_line: bool) {
        let range = self.store(text);
        let index = to_u32(self.comments.len());
        self.comments.push(range);
        let in_value = !self.build.stack.is_empty();
        self.inner_starts
            .push(if in_value { to_u32(start) } else { NONE });
        let owner = if in_value {
            self.build.entry
        } else {
            self.build.last_done
        };
        let before = self.node(owner).map(|node| node.trailing);
        if !own_line
            && let Some(before) = before
            && (before == NONE || !in_value && self.inner_start(before) != NONE)
        {
            if before != NONE {
                self.lead_with(owner, &[before]);
            }
            if let Some(node) = self.node_mut(owner) {
                node.trailing = index;
            }
            return;
        }
        self.build.pending.push(index);
        if in_value {
            self.build.pending_held = self.build.pending.len();
        } else if self.build.pending_start.is_none() {
            self.build.pending_start = Some(to_u32(start));
        }
    }

    // ---- canonical text ----

    /// Writes the value of `id` in its canonical text. `top`: the value of a field of a
    /// table section, where a list of composites is written one item per line and a text
    /// with line breaks as a multi-line string; any value inside is written on one line.
    pub(crate) fn write_value(
        &self,
        id: u32,
        top: bool,
        stack: &mut Vec<WalkFrame>,
        out: &mut String,
    ) {
        self.write_value_with(id, top, false, stack, out);
    }

    /// The same, the fields set aside left out with `without_aside`: the value as the steps
    /// left it for its type.
    pub(crate) fn write_value_with(
        &self,
        id: u32,
        top: bool,
        without_aside: bool,
        stack: &mut Vec<WalkFrame>,
        out: &mut String,
    ) {
        stack.clear();
        self.open_value(id, top, stack, out);
        while let Some(frame) = stack.last_mut() {
            let child = frame.next;
            let container = frame.node;
            let first = frame.first;
            let multi_line = frame.multi_line;
            if child == NONE {
                stack.pop();
                if self.kind(container) == NodeKind::Table {
                    // A table whose every field was left out is empty.
                    out.push_str(if first { "{}" } else { " }" });
                } else if multi_line {
                    out.push_str(",\n]");
                } else {
                    out.push(']');
                }
                continue;
            }
            frame.next = self.node(child).map_or(NONE, |node| node.next);
            if without_aside && self.is_set_aside(child) {
                continue;
            }
            frame.first = false;
            if self.kind(container) == NodeKind::Table {
                out.push_str(if first { "{ " } else { ", " });
                write_key(self.key(child), out);
                out.push_str(" = ");
            } else if multi_line {
                out.push_str(if first { "\n  " } else { ",\n  " });
            } else if !first {
                out.push_str(", ");
            }
            self.open_value(child, false, stack, out);
        }
    }

    /// Writes a scalar whole, or the opening of a container and its frame.
    fn open_value(&self, id: u32, top: bool, stack: &mut Vec<WalkFrame>, out: &mut String) {
        let Some(node) = self.node(id) else {
            return;
        };
        match node.kind {
            NodeKind::Table | NodeKind::List if node.first == NONE => {
                out.push_str(if node.kind == NodeKind::Table {
                    "{}"
                } else {
                    "[]"
                });
            }
            NodeKind::Table => stack.push(WalkFrame {
                node: id,
                next: node.first,
                first: true,
                multi_line: false,
            }),
            NodeKind::List => {
                let multi_line = top && self.node(node.first).is_some_and(Node::is_container);
                out.push('[');
                stack.push(WalkFrame {
                    node: id,
                    next: node.first,
                    first: true,
                    multi_line,
                });
            }
            NodeKind::Int(value) => write_i64(value, out),
            NodeKind::Float(value) => {
                write_f64(value, out);
            }
            NodeKind::Bool(value) => write_bool(value, out),
            NodeKind::Text(start, end) => write_text(self.range((start, end)), top, out),
            NodeKind::DateTime(start, end) => write_date_time(self.range((start, end)), out),
            NodeKind::Unset => {}
        }
    }

    /// Gives the events of the value of `id` to `out`, each with the span `(node, node + 1)`:
    /// the node it comes from, so that an error or an unknown field leads back to it.
    #[cfg(feature = "engine")]
    pub(crate) fn walk(
        &self,
        id: u32,
        stack: &mut Vec<WalkFrame>,
        out: &mut dyn FnMut(SyntaxEvent<'_>, u32),
    ) {
        stack.clear();
        self.walk_open(id, stack, out);
        while let Some(frame) = stack.last_mut() {
            let child = frame.next;
            let container = frame.node;
            if child == NONE {
                stack.pop();
                let end = if self.kind(container) == NodeKind::Table {
                    SyntaxEvent::TableEnd
                } else {
                    SyntaxEvent::ListEnd
                };
                out(end, container);
                continue;
            }
            frame.next = self.node(child).map_or(NONE, |node| node.next);
            if self.kind(container) == NodeKind::Table {
                out(SyntaxEvent::Key(self.read_key(child)), child);
            }
            self.walk_open(child, stack, out);
        }
    }

    #[cfg(feature = "engine")]
    fn walk_open(
        &self,
        id: u32,
        stack: &mut Vec<WalkFrame>,
        out: &mut dyn FnMut(SyntaxEvent<'_>, u32),
    ) {
        let Some(node) = self.node(id) else {
            return;
        };
        let event = match node.kind {
            NodeKind::Table | NodeKind::List => {
                let start = if node.kind == NodeKind::Table {
                    SyntaxEvent::TableStart
                } else {
                    SyntaxEvent::ListStart
                };
                out(start, id);
                stack.push(WalkFrame {
                    node: id,
                    next: node.first,
                    first: true,
                    multi_line: false,
                });
                return;
            }
            NodeKind::Int(value) => SyntaxEvent::Int(value),
            NodeKind::Float(value) => SyntaxEvent::Float(value),
            NodeKind::Bool(value) => SyntaxEvent::Bool(value),
            NodeKind::Text(start, end) => SyntaxEvent::Text(self.range((start, end))),
            NodeKind::DateTime(start, end) => SyntaxEvent::DateTime(self.range((start, end))),
            NodeKind::Unset => return,
        };
        out(event, id);
    }
}

impl PieceSink for ValueTree {
    fn piece(&mut self, piece: Piece<'_>) {
        match piece {
            Piece::Header {
                path,
                array,
                start,
                end,
            } => self.header(path, array, start, end),
            Piece::Entry { path, start } => self.entry(path, start),
            Piece::Value { event, start, end } => self.value(event, start, end),
            Piece::EntryEnd { end } => self.entry_end(end),
            Piece::Comment {
                text,
                start,
                own_line,
            } => self.on_comment(text, start, own_line),
        }
    }
}

/// The children of a node, in order.
pub(crate) struct Children<'t> {
    tree: &'t ValueTree,
    next: u32,
}

impl Iterator for Children<'_> {
    type Item = u32;

    fn next(&mut self) -> Option<u32> {
        let id = self.next;
        let node = self.tree.node(id)?;
        self.next = node.next;
        Some(id)
    }
}

/// Appends `text` to the text of a tree, `buffer`: its range there, start and end. The one store
/// of the texts of the trees of the syntax, of values and of sources.
pub(crate) fn stored(buffer: &mut String, text: &str) -> (u32, u32) {
    let start = to_u32(buffer.len());
    buffer.push_str(text);
    (start, to_u32(buffer.len()))
}

/// Refuses a text of `length` bytes when its offsets do not hold on 32 bits: 4 GiB or more
/// (`scene.file_too_large`). Each entry that reads a text calls it first.
pub(crate) fn check_text_length(length: usize) -> Result<(), SceneError> {
    match u32::try_from(length) {
        Ok(_) => Ok(()),
        Err(_) => Err(SceneError::FileTooLarge),
    }
}

/// An offset or a count of the tree as 32 bits: the reader refuses a text of 4 GiB or more
/// before building (`scene.file_too_large`, `check_text_length`), so nothing here reaches it.
pub(crate) fn to_u32(value: usize) -> u32 {
    t3dd_base::saturated_u32(value)
}

/// The items of `range` of `list`: nothing when the range falls outside it.
#[cfg(feature = "engine")]
pub(crate) fn slice<T>(list: &[T], (start, end): (u32, u32)) -> &[T] {
    list.get(start as usize..end as usize).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[cfg(feature = "engine")]
    #[test]
    fn the_steps_undone_cost_what_they_changed() {
        let mut tree = ValueTree::new();
        let mut last = ROOT;
        for rank in 0..1000 {
            last = tree.add_keyed(ROOT, &format!("table{rank}"), NodeKind::Table);
        }
        tree.add_keyed(last, "field", NodeKind::Table);
        let before = format!("{:?}", tree.nodes);
        tree.save();
        tree.add_keyed(last, "added", NodeKind::Table);
        tree.set_key(last, (0, 0));
        let notes = tree.saved.changed.len();
        assert!(notes < 10, "{notes} notes");
        tree.restore();
        assert_eq!(format!("{:?}", tree.nodes), before);
        tree.set_key(ROOT, (0, 0));
        assert!(tree.saved.changed.is_empty(), "nothing noted once undone");
        // The steps stand: nothing is noted any more.
        tree.save();
        tree.set_key(last, (0, 0));
        tree.forget_saved();
        tree.set_key(last, (0, 0));
        assert!(tree.saved.changed.is_empty());
        assert_ne!(format!("{:?}", tree.nodes), before);
    }

    #[cfg(feature = "engine")]
    #[test]
    fn fields_set_aside_and_rescued_keep_their_order() {
        let mut tree = ValueTree::new();
        let table = tree.add_keyed(ROOT, "info", NodeKind::Table);
        for name in ["first", "second", "third"] {
            let field = tree.add_keyed(table, name, NodeKind::Unset);
            tree.set_field_aside(field);
        }
        tree.rescue_aside(table, ROOT, NONE);
        let names: Vec<&str> = tree
            .children(ROOT)
            .filter(|&child| tree.is_set_aside(child))
            .map(|child| tree.key(child))
            .collect();
        assert_eq!(names, ["first", "second", "third"]);
    }

    #[cfg(feature = "engine")]
    #[test]
    fn a_copy_keeps_the_form_of_its_source() {
        let mut tree = ValueTree::new();
        let inline = tree.add_keyed(ROOT, "shape", NodeKind::Table);
        let list = tree.add_keyed(ROOT, "parts", NodeKind::List);
        for (id, form) in [(inline, flag::INLINE), (list, flag::TABLE_ARRAY)] {
            if let Some(node) = tree.node_mut(id) {
                node.flags = flag::DEFINED | form;
            }
            let copy = tree.add_keyed(ROOT, "copy", NodeKind::Unset);
            tree.copy_into(id, copy);
            let flags = tree.node(copy).map_or(0, |node| node.flags);
            assert_eq!(flags, flag::DEFINED | form, "the form of its source");
        }
    }

    #[test]
    fn a_text_whose_offsets_pass_32_bits_is_refused() {
        assert!(check_text_length(u32::MAX as usize).is_ok());
        if let Ok(past) = usize::try_from(u64::from(u32::MAX) + 1) {
            assert!(matches!(
                check_text_length(past),
                Err(SceneError::FileTooLarge)
            ));
        }
    }
}
