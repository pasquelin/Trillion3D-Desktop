//! A tree of TOML values: ordered tables, lists, decoded scalars, and the comments around
//! them. What a block becomes when it cannot go straight to the reader of values: a block to
//! migrate (`BlockValue`), the keys of an object, its overrides, tracks and metadata, and
//! every block of the syntax tree before its values are put in canonical text.
//!
//! Nodes live in one vector and link to their children by index; texts live in one buffer.
//! Both keep their capacity from one block to the next: a warm tree allocates nothing. Every
//! walk is a loop over an explicit stack, never a recursion: a value nested without end
//! cannot exhaust the stack of a thread.

use crate::format::error::ParseProblem;
use crate::format::syntax::events::{KeyPath, Piece, PieceSink, SyntaxEvent};
use crate::format::syntax::scalars::{
    write_bool, write_date_time, write_f64, write_i64, write_key, write_text,
};

/// No node.
pub(crate) const NONE: u32 = u32::MAX;

/// The root of every tree: the table of the block.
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
    /// Defined: by a header, or as the value of an entry; a header may not define it again.
    pub(crate) const DEFINED: u8 = 1;
    /// Written inline (an inline table, a list value): closed to headers and dotted keys.
    pub(crate) const INLINE: u8 = 1 << 1;
    /// A list of tables made by `[[…]]` headers.
    pub(crate) const TABLE_ARRAY: u8 = 1 << 2;
    /// A table opened by a header line.
    pub(crate) const HEADER: u8 = 1 << 3;
}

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
            value_start: 0,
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
    /// The fields a migration set aside, each with the block it came from: kept as fields
    /// the type does not know.
    pub(crate) set_aside: Vec<(u32, u32)>,
    /// The reader of a value a migration step writes as TOML, and its line, kept.
    #[cfg(feature = "engine")]
    pub(crate) parser: crate::format::syntax::events::Driver,
    #[cfg(feature = "engine")]
    pub(crate) line: String,
    build: Build,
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
    /// The comments on their own lines that wait for the next node.
    pending: Option<(u32, u32)>,
    /// Where the first of those comments starts.
    pending_start: u32,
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
        self.set_aside.clear();
        self.nodes.push(Node::new(NodeKind::Table, (0, 0)));
        if let Some(root) = self.nodes.first_mut() {
            root.flags = flag::DEFINED;
        }
        self.build.current = ROOT;
        self.build.slot = None;
        self.build.stack.clear();
        self.build.entry = NONE;
        self.build.pending = None;
        self.build.pending_start = 0;
        self.build.last_done = NONE;
        self.build.error = None;
    }

    /// The node `id`.
    pub(crate) fn node(&self, id: u32) -> Option<&Node> {
        self.nodes.get(id as usize)
    }

    fn node_mut(&mut self, id: u32) -> Option<&mut Node> {
        self.nodes.get_mut(id as usize)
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

    /// The comments that came after the last node.
    pub(crate) fn tail_comments(&self) -> Option<(u32, u32)> {
        self.build.pending
    }

    /// The text of the comment at `index` of the list.
    pub(crate) fn comment(&self, index: u32) -> &str {
        self.comments
            .get(index as usize)
            .map_or("", |&range| self.range(range))
    }

    /// Stores `text` in the buffer; its range.
    pub(crate) fn store(&mut self, text: &str) -> (u32, u32) {
        let start = to_u32(self.text.len());
        self.text.push_str(text);
        (start, to_u32(self.text.len()))
    }

    /// The children of `parent`, in order.
    pub(crate) fn children(&self, parent: u32) -> Children<'_> {
        Children {
            tree: self,
            next: self.node(parent).map_or(NONE, |node| node.first),
        }
    }

    /// The child of the table `parent` whose key is `key`.
    pub(crate) fn find(&self, parent: u32, key: &str) -> Option<u32> {
        self.children(parent).find(|&child| self.key(child) == key)
    }

    /// Adds a child of `kind` to `parent`, at the end, under `key`.
    pub(crate) fn add(&mut self, parent: u32, key: (u32, u32), kind: NodeKind) -> u32 {
        let id = to_u32(self.nodes.len());
        self.nodes.push(Node::new(kind, key));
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
        if let Some(node) = self.node_mut(id) {
            node.key = key;
        }
    }

    /// Sets the kind of `id`.
    #[cfg(feature = "engine")]
    pub(crate) fn set_kind(&mut self, id: u32, kind: NodeKind) {
        if let Some(node) = self.node_mut(id) {
            node.kind = kind;
        }
    }

    /// Copies the value of `source` into `target`, which takes its kind and a copy of its
    /// children; a loop over a stack of pairs, never a recursion.
    #[cfg(feature = "engine")]
    pub(crate) fn copy_into(&mut self, source: u32, target: u32) {
        let mut pairs = vec![(source, target)];
        while let Some((from, to)) = pairs.pop() {
            let kind = self.kind(from);
            let kind = match kind {
                NodeKind::Text(start, end) => {
                    let text = self.range((start, end)).to_owned();
                    let (start, end) = self.store(&text);
                    NodeKind::Text(start, end)
                }
                NodeKind::DateTime(start, end) => {
                    let text = self.range((start, end)).to_owned();
                    let (start, end) = self.store(&text);
                    NodeKind::DateTime(start, end)
                }
                other => other,
            };
            if let Some(node) = self.node_mut(to) {
                node.kind = kind;
                node.flags = flag::DEFINED;
            }
            let mut child = self.node(from).map_or(NONE, |node| node.first);
            while child != NONE {
                let key = self.node(child).map_or((0, 0), |node| node.key);
                let copy = self.add(to, key, NodeKind::Unset);
                pairs.push((child, copy));
                child = self.node(child).map_or(NONE, |node| node.next);
            }
        }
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
        self.build.pending = None;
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
            None => Some(self.add_keyed(node, key, NodeKind::Table)),
        }
    }

    fn attach_pending(&mut self, id: u32, start: usize) {
        let pending = self.build.pending.take();
        let pending_start = self.build.pending_start;
        if let Some(node) = self.node_mut(id) {
            node.start = to_u32(start);
            if let Some(range) = pending {
                node.leading = range;
                node.start = pending_start;
            }
        }
    }

    fn header(&mut self, path: KeyPath<'_>, array: bool, start: usize, end: usize) {
        self.build.stack.clear();
        self.build.slot = None;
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

    /// The node the next value goes to: a new item inside a list, the slot otherwise.
    fn take_slot(&mut self) -> Option<u32> {
        if let Some(&top) = self.build.stack.last()
            && self.kind(top) == NodeKind::List
        {
            return Some(self.add(top, (0, 0), NodeKind::Unset));
        }
        self.build.slot.take()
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
                if self.find(table, key).is_some() {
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
        let Some(id) = self.take_slot() else {
            return;
        };
        let kind = match event {
            SyntaxEvent::TableStart => NodeKind::Table,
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
            if node.start == 0 {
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

    fn on_comment(&mut self, text: &str, start: usize, own_line: bool) {
        let range = self.store(text);
        let index = to_u32(self.comments.len());
        self.comments.push(range);
        let last_done = self.build.last_done;
        if !own_line
            && let Some(node) = self.node_mut(last_done)
            && node.trailing == NONE
        {
            node.trailing = index;
            return;
        }
        match &mut self.build.pending {
            Some((_, end)) => *end = index + 1,
            None => {
                self.build.pending = Some((index, index + 1));
                self.build.pending_start = to_u32(start);
            }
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
                    out.push_str(" }");
                } else if multi_line {
                    out.push_str(",\n]");
                } else {
                    out.push(']');
                }
                continue;
            }
            frame.next = self.node(child).map_or(NONE, |node| node.next);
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
                out(SyntaxEvent::Key(self.key(child)), child);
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

/// An offset or a count of the tree as 32 bits: the reader refuses a text of 4 GiB or more
/// before building (`scene.file_too_large`), so nothing here reaches it.
pub(crate) fn to_u32(value: usize) -> u32 {
    u32::try_from(value).unwrap_or(u32::MAX)
}
