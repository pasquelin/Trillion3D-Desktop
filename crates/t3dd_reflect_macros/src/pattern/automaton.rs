//! The deterministic automaton of a program over the bytes of a text: built by sets of
//! states, made minimal by refining a partition, its bytes merged into classes and its states
//! ranked, the dead and the found states first (the form of `pattern_tables.rs`).
//!
//! The meaning is that of the search of a pattern in a text: the pattern may start at every
//! position, so the automaton takes up the start of the program at every byte while nothing is
//! found; `^` passes only at the very start of the text, which makes the starting state one of
//! its own; `$` passes only through the column of the end of the text.

use std::collections::{HashMap, VecDeque};

use super::PatternError;
use super::syntax::{Inst, Program};
use super::tables::{BYTE_VALUES, DEAD_ROW, END_COLUMNS, FOUND_ROW, PATTERN_TABLE_ENTRIES_MOST};
use super::utf8::{CharSet, char_set, sequences};

/// The tables of a pattern, as `TextPattern::from_tables` takes them.
pub(crate) struct Tables {
    /// The class of each value of a byte.
    pub(crate) classes: [u8; BYTE_VALUES],
    /// The next states, a row per state, each state its row times `stride`.
    pub(crate) next: Vec<u16>,
    /// The starting state.
    pub(crate) start: u16,
    /// The width of a row: the classes, then the end of the text.
    pub(crate) stride: u16,
}

/// The next node of a tree of bytes, or the end of the character.
#[derive(Clone, Copy)]
struct Edge {
    low: u8,
    high: u8,
    /// The node the edge leads to; `None` once the character is read whole.
    to: Option<usize>,
}

/// The bytes of the characters of one set, as a tree: from its root, the first byte of each
/// character, and so on.
struct ByteTree {
    nodes: Vec<Vec<Edge>>,
}

/// Fixed (structure): the root of a tree of bytes, its first node: an instruction about to read
/// its character.
const ROOT: usize = 0;

impl ByteTree {
    fn of(set: &[(u32, u32)]) -> Self {
        let mut tree = Self {
            nodes: vec![Vec::new()],
        };
        for sequence in sequences(set) {
            let mut node = ROOT;
            let Some((&last, leading)) = sequence.split_last() else {
                continue;
            };
            for &(low, high) in leading {
                node = tree.child(node, low, high);
            }
            tree.nodes[node].push(Edge {
                low: last.0,
                high: last.1,
                to: None,
            });
        }
        tree
    }

    /// The node `node` leads to through `low..=high`, made if none does yet.
    fn child(&mut self, node: usize, low: u8, high: u8) -> usize {
        let found = self.nodes[node]
            .iter()
            .find(|edge| edge.low == low && edge.high == high)
            .and_then(|edge| edge.to);
        if let Some(to) = found {
            return to;
        }
        let to = self.nodes.len();
        self.nodes.push(Vec::new());
        self.nodes[node].push(Edge {
            low,
            high,
            to: Some(to),
        });
        to
    }
}

/// A state of the automaton being built: the paths still alive, each an instruction that reads
/// a character and how far into its bytes (`ROOT` before the first); the `$` that wait for the
/// end of the text; and whether this is the very start of the text.
#[derive(Clone, PartialEq, Eq, Hash)]
struct Key {
    paths: Vec<(usize, usize)>,
    ends: Vec<usize>,
    at_start: bool,
}

/// What a closure reaches without reading a byte.
#[derive(Default)]
struct Closure {
    paths: Vec<(usize, usize)>,
    ends: Vec<usize>,
    found: bool,
}

/// The program and the trees of its instructions, while the automaton is built.
struct Builder<'p> {
    program: &'p Program,
    /// The tree of bytes of each instruction that reads a character, by its rank in `trees`.
    tree_of: Vec<Option<usize>>,
    trees: Vec<ByteTree>,
    /// The round each instruction was last reached in, so that a closure takes it once.
    seen: Vec<u32>,
    round: u32,
    pending: Vec<usize>,
}

impl<'p> Builder<'p> {
    fn new(program: &'p Program) -> Self {
        let mut trees = Vec::new();
        let mut known: HashMap<CharSet, usize> = HashMap::new();
        let tree_of = program
            .insts
            .iter()
            .map(|&inst| {
                let set = char_set(inst, &program.intervals)?;
                let rank = *known.entry(set).or_insert_with_key(|set| {
                    trees.push(ByteTree::of(set));
                    trees.len() - 1
                });
                Some(rank)
            })
            .collect();
        Self {
            program,
            tree_of,
            trees,
            seen: vec![0; program.insts.len()],
            round: 0,
            pending: Vec::new(),
        }
    }

    /// The classes of the bytes no edge of any tree tells apart, and a byte of each.
    fn byte_classes(&self) -> ([u8; BYTE_VALUES], Vec<u8>) {
        let mut starts = [false; BYTE_VALUES];
        starts[0] = true;
        for edge in self
            .trees
            .iter()
            .flat_map(|tree| tree.nodes.iter().flatten())
        {
            starts[usize::from(edge.low)] = true;
            if let Some(after) = starts.get_mut(usize::from(edge.high) + 1) {
                *after = true;
            }
        }
        let mut classes = [0; BYTE_VALUES];
        let mut representatives = Vec::new();
        for (byte, value) in (0..=u8::MAX).enumerate() {
            if starts[byte] {
                representatives.push(value);
            }
            // At most one class per value of a byte: the count fits a byte.
            classes[byte] = u8::try_from(representatives.len() - 1).unwrap_or(u8::MAX);
        }
        (classes, representatives)
    }

    /// The paths, the `$` waiting and whether the pattern is found, from the instructions
    /// `from`, without reading a byte; `^` passes when `at_start`, `$` when `at_end`.
    fn close(&mut self, from: &[usize], at_start: bool, at_end: bool) -> Closure {
        self.round += 1;
        let round = self.round;
        let mut closure = Closure::default();
        self.pending.clear();
        self.pending.extend_from_slice(from);
        while let Some(pc) = self.pending.pop() {
            let (Some(seen), Some(&inst)) = (self.seen.get_mut(pc), self.program.insts.get(pc))
            else {
                continue;
            };
            if *seen == round {
                continue;
            }
            *seen = round;
            let after = pc + 1;
            match inst {
                Inst::Jump(relative) => self.pending.extend(target(pc, relative)),
                Inst::Split(first, second) => {
                    // The first branch on top.
                    self.pending.extend(target(pc, second));
                    self.pending.extend(target(pc, first));
                }
                Inst::Start if at_start => self.pending.push(after),
                Inst::End if at_end => self.pending.push(after),
                Inst::End => closure.ends.push(pc),
                Inst::Start => {}
                Inst::Match => closure.found = true,
                _ => closure.paths.push((pc, ROOT)),
            }
        }
        closure
    }

    /// The state the paths of `closure` and `partial` (paths inside a character) make, or the
    /// dead or the found state.
    fn state_of(closure: Closure, mut partial: Vec<(usize, usize)>, at_start: bool) -> Next {
        if closure.found {
            return Next::Found;
        }
        partial.extend(closure.paths);
        partial.sort_unstable();
        partial.dedup();
        let mut ends = closure.ends;
        ends.sort_unstable();
        ends.dedup();
        if partial.is_empty() && ends.is_empty() {
            return Next::Dead;
        }
        Next::Key(Key {
            paths: partial,
            ends,
            at_start,
        })
    }

    /// The state after `key` reads `byte`.
    fn step(&mut self, key: &Key, byte: u8) -> Next {
        // The search takes up the start of the program at every byte.
        let mut whole = vec![0];
        let mut partial = Vec::new();
        for &(pc, node) in &key.paths {
            let Some(tree) = self
                .tree_of
                .get(pc)
                .copied()
                .flatten()
                .and_then(|rank| self.trees.get(rank))
            else {
                continue;
            };
            for edge in &tree.nodes[node] {
                if (edge.low..=edge.high).contains(&byte) {
                    match edge.to {
                        Some(to) => partial.push((pc, to)),
                        None => whole.push(pc + 1),
                    }
                }
            }
        }
        let closure = self.close(&whole, false, false);
        Self::state_of(closure, partial, false)
    }

    /// Whether the pattern is found when the text ends in `key`.
    fn found_at_end(&mut self, key: &Key) -> bool {
        self.close(&key.ends, key.at_start, true).found
    }
}

/// The target of a relative jump at `at`.
fn target(at: usize, relative: i16) -> Option<usize> {
    at.checked_add_signed(isize::from(relative))
}

/// A state reached: the dead one, the found one, or one of the program.
enum Next {
    Dead,
    Found,
    Key(Key),
}

/// The automaton as built, before it is made minimal: a row of `stride` states per state.
struct Raw {
    next: Vec<usize>,
    states: usize,
    stride: usize,
    start: usize,
    classes: [u8; BYTE_VALUES],
}

/// Builds the automaton of `program` by sets of states; refused once its table passes
/// `PATTERN_TABLE_ENTRIES_MOST` entries, its row as wide as the bytes it tells apart.
fn build(program: &Program) -> Result<Raw, PatternError> {
    let mut builder = Builder::new(program);
    let (classes, representatives) = builder.byte_classes();
    let stride = representatives.len() + END_COLUMNS;
    let fits = |states: usize| {
        states
            .checked_mul(stride)
            .is_some_and(|entries| entries <= PATTERN_TABLE_ENTRIES_MOST)
    };
    // The states ranked so far, and those whose row is still to write, in the order of their
    // rank.
    let mut known: HashMap<Key, usize> = HashMap::new();
    let mut unwritten: VecDeque<Key> = VecDeque::new();
    let mut rank_of = |next: Next, unwritten: &mut VecDeque<Key>| -> Result<usize, PatternError> {
        let key = match next {
            Next::Dead => return Ok(DEAD_ROW),
            Next::Found => return Ok(FOUND_ROW),
            Next::Key(key) => key,
        };
        if let Some(&rank) = known.get(&key) {
            return Ok(rank);
        }
        // The dead and the found states come first.
        let row = known.len() + FOUND_ROW + 1;
        if !fits(row + 1) {
            return Err(PatternError::Table);
        }
        known.insert(key.clone(), row);
        unwritten.push_back(key);
        Ok(row)
    };
    let starting = builder.close(&[0], true, false);
    let start = rank_of(
        Builder::state_of(starting, Vec::new(), true),
        &mut unwritten,
    )?;
    let mut next = Vec::new();
    for special in [DEAD_ROW, FOUND_ROW] {
        next.extend(std::iter::repeat_n(special, stride));
    }
    while let Some(key) = unwritten.pop_front() {
        for &byte in &representatives {
            let state = builder.step(&key, byte);
            next.push(rank_of(state, &mut unwritten)?);
        }
        next.push(if builder.found_at_end(&key) {
            FOUND_ROW
        } else {
            DEAD_ROW
        });
    }
    Ok(Raw {
        states: next.len() / stride,
        next,
        stride,
        start,
        classes,
    })
}

/// A partition of the states, refined block by block: the states of each block lie together in
/// `states`, the marked ones first.
struct Partition {
    states: Vec<usize>,
    /// Where each state lies in `states`.
    place: Vec<usize>,
    block_of: Vec<usize>,
    first: Vec<usize>,
    end: Vec<usize>,
    /// The end of the marked states of each block.
    marked_end: Vec<usize>,
    touched: Vec<usize>,
}

impl Partition {
    /// The found state alone, and every other state.
    fn of(states: usize) -> Self {
        let order: Vec<usize> = (0..states)
            .filter(|&state| state != FOUND_ROW)
            .chain([FOUND_ROW])
            .collect();
        let mut place = vec![0; states];
        let mut block_of = vec![0; states];
        for (at, &state) in order.iter().enumerate() {
            place[state] = at;
        }
        block_of[FOUND_ROW] = 1;
        let others = states - 1;
        Self {
            states: order,
            place,
            block_of,
            first: vec![0, others],
            end: vec![others, states],
            marked_end: vec![0, others],
            touched: Vec::new(),
        }
    }

    fn mark(&mut self, state: usize) {
        let block = self.block_of[state];
        let at = self.place[state];
        let marked_end = self.marked_end[block];
        if at < marked_end {
            return;
        }
        if marked_end == self.first[block] {
            self.touched.push(block);
        }
        let other = self.states[marked_end];
        self.states.swap(at, marked_end);
        self.place[other] = at;
        self.place[state] = marked_end;
        self.marked_end[block] = marked_end + 1;
    }

    /// Splits each block marked in part: its marked states make a new block. Each split is
    /// given to `split`, the block kept and the new one.
    fn split(&mut self, mut split: impl FnMut(usize, usize, &Self)) {
        while let Some(block) = self.touched.pop() {
            let marked_end = self.marked_end[block];
            self.marked_end[block] = self.first[block];
            if marked_end == self.end[block] {
                continue;
            }
            let new = self.first.len();
            self.first.push(self.first[block]);
            self.end.push(marked_end);
            self.marked_end.push(self.first[block]);
            self.first[block] = marked_end;
            self.marked_end[block] = marked_end;
            for at in self.first[new]..marked_end {
                self.block_of[self.states[at]] = new;
            }
            split(block, new, self);
        }
    }

    fn size(&self, block: usize) -> usize {
        self.end[block] - self.first[block]
    }
}

/// The block of each state once the automaton is minimal: states that find the pattern after
/// the same texts share a block.
fn minimal_blocks(raw: &Raw) -> Vec<usize> {
    let (states, stride) = (raw.states, raw.stride);
    // The states that lead to each state, column by column.
    let mut from_start = vec![0usize; stride * states + 1];
    for (at, &to) in raw.next.iter().enumerate() {
        from_start[(at % stride) * states + to + 1] += 1;
    }
    for at in 1..from_start.len() {
        from_start[at] += from_start[at - 1];
    }
    let mut sources = vec![0; raw.next.len()];
    let mut filled = from_start.clone();
    for (at, &to) in raw.next.iter().enumerate() {
        let slot = &mut filled[(at % stride) * states + to];
        sources[*slot] = at / stride;
        *slot += 1;
    }
    let mut partition = Partition::of(states);
    let mut waiting = vec![true, true];
    let mut work = vec![0, 1];
    let mut splitter = Vec::new();
    while let Some(block) = work.pop() {
        waiting[block] = false;
        splitter.clear();
        splitter.extend_from_slice(&partition.states[partition.first[block]..partition.end[block]]);
        for column in 0..stride {
            for &state in &splitter {
                let at = column * states + state;
                for &source in &sources[from_start[at]..from_start[at + 1]] {
                    partition.mark(source);
                }
            }
            partition.split(|kept, new, partition| {
                waiting.push(false);
                let smaller = if waiting[kept] || partition.size(new) <= partition.size(kept) {
                    new
                } else {
                    kept
                };
                waiting[smaller] = true;
                work.push(smaller);
            });
        }
    }
    partition.block_of
}

/// The tables of `program`: its automaton built, made minimal, its bytes merged into classes
/// and its states ranked, the dead and the found states first.
pub(crate) fn tables(program: &Program) -> Result<Tables, PatternError> {
    let raw = build(program)?;
    let blocks = minimal_blocks(&raw);
    // Each block a state, in the order its first state was made: the dead, then the found.
    let mut state_of_block = vec![None; blocks.len()];
    let mut representatives = Vec::new();
    for (state, &block) in blocks.iter().enumerate() {
        let slot = state_of_block.get_mut(block).ok_or(PatternError::Table)?;
        if slot.is_none() {
            *slot = Some(representatives.len());
            representatives.push(state);
        }
    }
    let state_of = |state: usize| -> Result<usize, PatternError> {
        blocks
            .get(state)
            .and_then(|&block| state_of_block.get(block).copied().flatten())
            .ok_or(PatternError::Table)
    };
    let stride = raw.stride;
    let class_columns = stride - END_COLUMNS;
    // The rows of the minimal automaton, column by column of the first classes.
    let mut rows = Vec::with_capacity(representatives.len() * stride);
    for &state in &representatives {
        for &to in &raw.next[state * stride..(state + 1) * stride] {
            rows.push(state_of(to)?);
        }
    }
    // Classes whose columns are the same in every row are one.
    let mut merged: HashMap<Vec<usize>, usize> = HashMap::new();
    let mut class_of_column = Vec::with_capacity(class_columns);
    let mut kept_columns = Vec::new();
    for column in 0..class_columns {
        let values: Vec<usize> = rows.iter().skip(column).step_by(stride).copied().collect();
        let class = *merged.entry(values).or_insert_with(|| {
            kept_columns.push(column);
            kept_columns.len() - 1
        });
        class_of_column.push(class);
    }
    kept_columns.extend(class_columns..stride);
    let width = kept_columns.len();
    let rank = |state: usize| {
        state
            .checked_mul(width)
            .and_then(|rank| u16::try_from(rank).ok())
            .ok_or(PatternError::Table)
    };
    let mut next = Vec::with_capacity(representatives.len() * width);
    for row in rows.chunks(stride) {
        for &column in &kept_columns {
            next.push(rank(row[column])?);
        }
    }
    let mut classes = [0; BYTE_VALUES];
    for (class, &column) in classes.iter_mut().zip(&raw.classes) {
        *class = class_of_column
            .get(usize::from(column))
            .and_then(|&merged| u8::try_from(merged).ok())
            .ok_or(PatternError::Table)?;
    }
    Ok(Tables {
        classes,
        next,
        start: rank(state_of(raw.start)?)?,
        stride: u16::try_from(width).map_err(|_| PatternError::Table)?,
    })
}
