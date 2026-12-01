//! The deterministic automaton of a program over the bytes of a text: built by sets of
//! states, made minimal by refining a partition, its bytes merged into classes and its states
//! ranked, the dead and the found states first (the form of `pattern_tables.rs`).
//!
//! The meaning is that of the search of a pattern in a text: the pattern may start at every
//! position, so the automaton takes up the start of the program at every byte while nothing is
//! found; `^` passes only at the very start of the text, which makes the starting state one of
//! its own; `$` passes only through the column of the end of the text.
//!
//! Building allocates nothing per step: a step works in lists taken once, emptied and used
//! again, and only a state found for the first time takes lists of its own, at their exact
//! length, its paths on two ranks of 32 bits.

use std::collections::{HashMap, hash_map::Entry};
use std::hash::{BuildHasher, BuildHasherDefault, DefaultHasher};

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

/// A rank of 32 bits as an index. It cannot fail on a host of the derivation; should it, the
/// rank would be that of a node of a tree of bytes, whose nodes follow the intervals of the
/// classes (the rank of an instruction, at most the room of a program, fits any `usize`): it is
/// refused as classes too big, the very refusal of a node whose rank passes 32 bits.
fn index(rank: u32) -> Result<usize, PatternError> {
    usize::try_from(rank).map_err(|_| PatternError::Intervals)
}

/// The next node of a tree of bytes, or the end of the character.
#[derive(Clone, Copy)]
struct Edge {
    low: u8,
    high: u8,
    /// The node the edge leads to; `None` once the character is read whole.
    to: Option<u32>,
}

/// The bytes of the characters of one set, as a tree: from its root, the first byte of each
/// character, and so on.
struct ByteTree {
    nodes: Vec<Vec<Edge>>,
}

/// Fixed (structure): the root of a tree of bytes, its first node: an instruction about to read
/// its character.
const ROOT: u32 = 0;

/// Fixed (structure): the first instruction of a program, where the search of a pattern starts,
/// and starts again at every byte.
const FIRST_INSTRUCTION: u32 = 0;

impl ByteTree {
    /// The tree of `set`. A tree holds a few nodes per interval of its set: the rank of a node
    /// fits 32 bits, or the set holds too many intervals.
    fn of(set: &[(u32, u32)]) -> Result<Self, PatternError> {
        let mut tree = Self {
            nodes: vec![Vec::new()],
        };
        for sequence in sequences(set) {
            let mut node = ROOT;
            let Some((&last, leading)) = sequence.split_last() else {
                continue;
            };
            for &(low, high) in leading {
                node = tree.child(node, low, high)?;
            }
            tree.nodes[index(node)?].push(Edge {
                low: last.0,
                high: last.1,
                to: None,
            });
        }
        Ok(tree)
    }

    /// The node `node` leads to through `low..=high`, made if none does yet.
    fn child(&mut self, node: u32, low: u8, high: u8) -> Result<u32, PatternError> {
        let node = index(node)?;
        let found = self.nodes[node]
            .iter()
            .find(|edge| edge.low == low && edge.high == high)
            .and_then(|edge| edge.to);
        if let Some(to) = found {
            return Ok(to);
        }
        let to = u32::try_from(self.nodes.len()).map_err(|_| PatternError::Intervals)?;
        self.nodes.push(Vec::new());
        self.nodes[node].push(Edge {
            low,
            high,
            to: Some(to),
        });
        Ok(to)
    }
}

/// A path alive in a state of the automaton being built: an instruction that reads a character,
/// and the node of its tree of bytes it has reached (`ROOT` before the first byte). Two ranks
/// of 32 bits: eight bytes, the least a pair takes once aligned, and the rank of an instruction
/// does not hang on the most the build setting admits.
type Path = (u32, u32);

/// A state of the automaton being built, held once: the paths still alive, the `$` that wait
/// for the end of the text, whether it is the very start of the text, each list at its exact
/// length; and the state found before it with the same hash.
struct State {
    paths: Box<[Path]>,
    ends: Box<[u32]>,
    at_start: bool,
    same_hash_before: Option<usize>,
}

/// The states found so far, in the order of their rows, found again by a hash of what they
/// hold: a new state takes its own lists, a step none.
#[derive(Default)]
struct States {
    states: Vec<State>,
    /// The last state found of each hash.
    last_of_hash: HashMap<u64, usize>,
    hasher: BuildHasherDefault<DefaultHasher>,
}

impl States {
    fn len(&self) -> usize {
        self.states.len()
    }

    /// The paths, the `$` waiting and whether it is the start, of the state `state`.
    fn get(&self, state: usize) -> (&[Path], &[u32], bool) {
        let state = &self.states[state];
        (&state.paths, &state.ends, state.at_start)
    }

    /// The state that holds `paths`, `ends` and `at_start`, of hash `hash`, if one does.
    fn find(&self, hash: u64, paths: &[Path], ends: &[u32], at_start: bool) -> Option<usize> {
        let mut candidate = self.last_of_hash.get(&hash).copied();
        while let Some(state) = candidate {
            if self.get(state) == (paths, ends, at_start) {
                return Some(state);
            }
            candidate = self.states[state].same_hash_before;
        }
        None
    }

    /// Adds the state that holds `paths`, `ends` and `at_start`, of hash `hash`, last.
    fn add(&mut self, hash: u64, paths: &[Path], ends: &[u32], at_start: bool) {
        let state = self.states.len();
        let same_hash_before = self.last_of_hash.insert(hash, state);
        self.states.push(State {
            paths: paths.into(),
            ends: ends.into(),
            at_start,
            same_hash_before,
        });
    }
}

/// The program and the trees of its instructions, while the automaton is built, and the lists
/// each step works in: taken once, emptied and used again at every step.
struct Builder<'p> {
    program: &'p Program,
    /// The tree of bytes of each instruction that reads a character, by its rank in `trees`.
    tree_of: Vec<Option<usize>>,
    trees: Vec<ByteTree>,
    /// The round each instruction was last reached in, so that a closure takes it once.
    seen: Vec<u32>,
    round: u32,
    /// The instructions a closure has still to follow.
    pending: Vec<u32>,
    /// What the last step reached: the paths, the `$` waiting, and whether the pattern is found.
    paths: Vec<Path>,
    ends: Vec<u32>,
    found: bool,
}

impl<'p> Builder<'p> {
    fn new(program: &'p Program) -> Result<Self, PatternError> {
        let mut trees = Vec::new();
        let mut known: HashMap<CharSet, usize> = HashMap::new();
        let mut tree_of = Vec::with_capacity(program.insts.len());
        for &inst in &program.insts {
            let Some(set) = char_set(inst, &program.intervals)? else {
                tree_of.push(None);
                continue;
            };
            let rank = match known.entry(set) {
                Entry::Occupied(found) => *found.get(),
                Entry::Vacant(new) => {
                    trees.push(ByteTree::of(new.key())?);
                    *new.insert(trees.len() - 1)
                }
            };
            tree_of.push(Some(rank));
        }
        Ok(Self {
            program,
            tree_of,
            trees,
            seen: vec![0; program.insts.len()],
            round: 0,
            pending: Vec::new(),
            paths: Vec::new(),
            ends: Vec::new(),
            found: false,
        })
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

    /// Empties what a step reached, and starts it from `from`.
    fn begin(&mut self, from: &[u32]) {
        self.paths.clear();
        self.ends.clear();
        self.pending.clear();
        self.pending.extend_from_slice(from);
    }

    /// Adds to what the step reached the paths, the `$` waiting and whether the pattern is
    /// found, from the instructions pending, without reading a byte; `^` passes when
    /// `at_start`, `$` when `at_end`.
    fn close(&mut self, at_start: bool, at_end: bool) -> Result<(), PatternError> {
        self.round += 1;
        let round = self.round;
        self.found = false;
        while let Some(pc) = self.pending.pop() {
            let at = index(pc)?;
            let (Some(seen), Some(&inst)) = (self.seen.get_mut(at), self.program.insts.get(at))
            else {
                continue;
            };
            if *seen == round {
                continue;
            }
            *seen = round;
            let after = pc.checked_add(1);
            match inst {
                Inst::Jump(relative) => self.pending.extend(target(pc, relative)),
                Inst::Split(first, second) => {
                    // The first branch on top.
                    self.pending.extend(target(pc, second));
                    self.pending.extend(target(pc, first));
                }
                Inst::Start if at_start => self.pending.extend(after),
                Inst::End if at_end => self.pending.extend(after),
                Inst::End => self.ends.push(pc),
                Inst::Start => {}
                Inst::Match => self.found = true,
                _ => self.paths.push((pc, ROOT)),
            }
        }
        Ok(())
    }

    /// The row of the state the step reached, `at_start` or not: the dead or the found one, one
    /// found before, or a new one, refused once the table of rows of `stride` would pass
    /// `PATTERN_TABLE_ENTRIES_MOST` entries.
    fn reached(
        &mut self,
        states: &mut States,
        at_start: bool,
        stride: usize,
    ) -> Result<usize, PatternError> {
        if self.found {
            return Ok(FOUND_ROW);
        }
        self.paths.sort_unstable();
        self.paths.dedup();
        self.ends.sort_unstable();
        self.ends.dedup();
        if self.paths.is_empty() && self.ends.is_empty() {
            return Ok(DEAD_ROW);
        }
        // The dead and the found states come first.
        let first = FOUND_ROW + 1;
        let hash = states.hasher.hash_one((&self.paths, &self.ends, at_start));
        if let Some(state) = states.find(hash, &self.paths, &self.ends, at_start) {
            return Ok(state + first);
        }
        let row = states.len() + first;
        let fits = (row + 1)
            .checked_mul(stride)
            .is_some_and(|entries| entries <= PATTERN_TABLE_ENTRIES_MOST);
        if !fits {
            return Err(PatternError::Table);
        }
        states.add(hash, &self.paths, &self.ends, at_start);
        Ok(row)
    }

    /// Steps from the state `state` of `states` through `byte`.
    fn step(&mut self, states: &States, state: usize, byte: u8) -> Result<(), PatternError> {
        // The search takes up the start of the program at every byte.
        self.begin(&[FIRST_INSTRUCTION]);
        let (paths, _, _) = states.get(state);
        for &(pc, node) in paths {
            let Some(tree) = self
                .tree_of
                .get(index(pc)?)
                .copied()
                .flatten()
                .and_then(|rank| self.trees.get(rank))
            else {
                continue;
            };
            for edge in &tree.nodes[index(node)?] {
                if (edge.low..=edge.high).contains(&byte) {
                    match edge.to {
                        Some(to) => self.paths.push((pc, to)),
                        None => self.pending.extend(pc.checked_add(1)),
                    }
                }
            }
        }
        self.close(false, false)
    }

    /// Whether the pattern is found when the text ends in the state `state` of `states`.
    fn found_at_end(&mut self, states: &States, state: usize) -> Result<bool, PatternError> {
        let (_, ends, at_start) = states.get(state);
        self.begin(ends);
        self.close(at_start, true)?;
        Ok(self.found)
    }
}

/// The target of a relative jump at `at`.
fn target(at: u32, relative: i16) -> Option<u32> {
    at.checked_add_signed(i32::from(relative))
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
    let mut builder = Builder::new(program)?;
    let (classes, representatives) = builder.byte_classes();
    let stride = representatives.len() + END_COLUMNS;
    let mut states = States::default();
    builder.begin(&[FIRST_INSTRUCTION]);
    builder.close(true, false)?;
    let start = builder.reached(&mut states, true, stride)?;
    let mut next = Vec::new();
    for special in [DEAD_ROW, FOUND_ROW] {
        next.extend(std::iter::repeat_n(special, stride));
    }
    // Each state writes its row, in the order the states are found; a row may find more.
    let mut state = 0;
    while state < states.len() {
        for &byte in &representatives {
            builder.step(&states, state, byte)?;
            next.push(builder.reached(&mut states, false, stride)?);
        }
        next.push(if builder.found_at_end(&states, state)? {
            FOUND_ROW
        } else {
            DEAD_ROW
        });
        state += 1;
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
    // Every block the partition starts with waits to split the others.
    let mut work: Vec<usize> = (0..partition.first.len()).collect();
    let mut waiting = vec![true; work.len()];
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
