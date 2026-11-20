//! The patterns of texts (`#[reflect(pattern = "…")]`), checked while a value is read.
//!
//! A pattern is written in the syntax of the regular expressions of JSON Schema, in their
//! strict (unicode) mode, which the schemas of the commands carry as is, and has their
//! meaning: it is **searched** in the text, anchored only by `^` and `$`. This crate
//! checks the subset below, the one the fields of the engine need; the derivation refuses
//! any other pattern (`pattern_is_supported`), and a descriptor written by hand with one
//! has every text refused with `ecs.reflect_pattern_unsupported`:
//!
//! - characters, `.` (any but a line terminator), classes `[a-z_]`, `[^…]`, the
//!   shorthands `\d`, `\w`, `\s` and their negations, inside or outside a class;
//! - escapes of a character of the syntax (`\.`, `\(`, `\/`…; `\-` too, in a class only)
//!   and `\n`, `\r`, `\t`, `\f`, `\v`;
//! - groups `(…)` and `(?:…)`, alternatives `|`, anchors `^` and `$`;
//! - repetitions `*`, `+`, `?`, `{n}`, `{n,}`, `{n,m}`, greedy or lazy (the same verdict).
//!
//! Left out: back references, look-around, word boundaries, classes of properties,
//! escapes by code. As in the strict mode, a `]` or a `}` alone is refused, as is the
//! escape of a letter or a sign that has no meaning.
//!
//! A pattern is compiled once (`CompiledPattern`), each class to a table of intervals; the
//! check simulates every path of the pattern at once, one character at a time: its time
//! grows with the length of the text times the size of the pattern, never exponentially,
//! whatever text a command receives. Neither the compilation nor the check allocates.

/// The most instructions a compiled pattern holds, its repetitions unrolled: a structural
/// bound of the checker. A pattern that needs more is refused as too complex, by the
/// derivation, before any value is read.
const PROGRAM_CAPACITY: usize = 256;

/// The most intervals the classes of a compiled pattern hold, together.
const INTERVAL_CAPACITY: usize = 256;

/// The characters `.` does not match, and that end a line in the syntax of the pattern:
/// line feed, carriage return, line separator, paragraph separator.
const LINE_TERMINATORS: [char; 4] = ['\n', '\r', '\u{2028}', '\u{2029}'];

/// The characters of the syntax, which an escape may give literally anywhere: the strict
/// mode admits no other identity escape.
const SYNTAX_CHARACTERS: &str = "^$\\.*+?()[]{}|/";

/// The white space of `\s`, as the syntax of the pattern defines it: tab, line feed, line
/// tabulation, form feed, carriage return, space, no-break space, ogham space, the spaces
/// U+2000 to U+200A, line and paragraph separators, narrow no-break space, medium
/// mathematical space, ideographic space and the byte order mark.
fn is_pattern_space(c: char) -> bool {
    matches!(
        c,
        '\t' | '\n' | '\u{0B}' | '\u{0C}' | '\r' | ' ' | '\u{A0}' | '\u{1680}' | '\u{2000}'
            ..='\u{200A}'
                | '\u{2028}'
                | '\u{2029}'
                | '\u{202F}'
                | '\u{205F}'
                | '\u{3000}'
                | '\u{FEFF}'
    )
}

/// Why a pattern is refused.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum PatternError {
    /// Outside the subset this crate checks, or not a pattern at all.
    Unsupported,
    /// More instructions or intervals than the checker holds, once unrolled.
    TooComplex,
}

/// The classes of a shorthand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Shorthand {
    Digit,
    Word,
    Space,
}

impl Shorthand {
    fn contains(self, c: char) -> bool {
        match self {
            Self::Digit => c.is_ascii_digit(),
            Self::Word => c.is_ascii_alphanumeric() || c == '_',
            Self::Space => is_pattern_space(c),
        }
    }

    /// Its bit in the sets of shorthands of a class.
    fn bit(self) -> u8 {
        match self {
            Self::Digit => 1,
            Self::Word => 1 << 1,
            Self::Space => 1 << 2,
        }
    }

    const ALL: [Shorthand; 3] = [Self::Digit, Self::Word, Self::Space];
}

/// One instruction; jumps are relative, so that a block copied elsewhere stays right.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Inst {
    Char(char),
    Any,
    Shorthand {
        class: Shorthand,
        negated: bool,
    },
    /// A class: its intervals, `count` of them from `first` in the table of the program,
    /// and the shorthands it holds (`\d`… in `shorthands`, `\D`… in `negated_shorthands`).
    Class {
        first: u16,
        count: u16,
        shorthands: u8,
        negated_shorthands: u8,
        negated: bool,
    },
    Split(i16, i16),
    Jump(i16),
    Start,
    End,
    Match,
}

/// A compiled pattern: its instructions and the intervals of its classes. Compiled once,
/// checked against as many texts as needed.
pub(crate) struct CompiledPattern {
    insts: [Inst; PROGRAM_CAPACITY],
    len: usize,
    intervals: [(char, char); INTERVAL_CAPACITY],
    interval_count: usize,
}

impl CompiledPattern {
    fn push(&mut self, inst: Inst) -> Result<(), PatternError> {
        let slot = self
            .insts
            .get_mut(self.len)
            .ok_or(PatternError::TooComplex)?;
        *slot = inst;
        self.len += 1;
        Ok(())
    }

    /// Inserts `inst` at `at`, shifting what follows; relative jumps stay right because
    /// every block shifted moves whole.
    fn insert(&mut self, at: usize, inst: Inst) -> Result<(), PatternError> {
        if self.len >= PROGRAM_CAPACITY {
            return Err(PatternError::TooComplex);
        }
        self.insts.copy_within(at..self.len, at + 1);
        self.insts[at] = inst;
        self.len += 1;
        Ok(())
    }

    /// Appends a copy of `block`.
    fn append(&mut self, block: &[Inst]) -> Result<(), PatternError> {
        for inst in block {
            self.push(*inst)?;
        }
        Ok(())
    }

    /// Adds an interval of a class.
    fn interval(&mut self, low: char, high: char) -> Result<(), PatternError> {
        let slot = self
            .intervals
            .get_mut(self.interval_count)
            .ok_or(PatternError::TooComplex)?;
        *slot = (low, high);
        self.interval_count += 1;
        Ok(())
    }

    /// Whether the instruction `inst` reads `c`.
    fn reads(&self, inst: Inst, c: char) -> bool {
        match inst {
            Inst::Char(expected) => expected == c,
            Inst::Any => !LINE_TERMINATORS.contains(&c),
            Inst::Shorthand { class, negated } => class.contains(c) != negated,
            Inst::Class {
                first,
                count,
                shorthands,
                negated_shorthands,
                negated,
            } => {
                let first = usize::from(first);
                let intervals = self
                    .intervals
                    .get(first..first + usize::from(count))
                    .unwrap_or_default();
                // The shorthands are tried only when the class holds some.
                let in_shorthands = || {
                    (shorthands | negated_shorthands) != 0
                        && Shorthand::ALL.iter().any(|class| {
                            (shorthands & class.bit() != 0 && class.contains(c))
                                || (negated_shorthands & class.bit() != 0 && !class.contains(c))
                        })
                };
                let found = intervals
                    .iter()
                    .any(|&(low, high)| (low..=high).contains(&c))
                    || in_shorthands();
                found != negated
            }
            _ => false,
        }
    }

    /// Whether the pattern is found in `text`.
    pub(crate) fn matches(&self, text: &str) -> bool {
        self.search(text, &mut Search::new())
    }

    /// Whether the pattern is found in `text`, with the threads of `search`, kept from one
    /// text and one pattern to the next instead of set up each time: a mark is only compared
    /// with the current round, which never comes back before every mark is cleared.
    fn search(&self, text: &str, search: &mut Search) -> bool {
        // Found only from the start of the text: once no thread is alive, the rest is not
        // read.
        let anchored = self.insts[0] == Inst::Start;
        let Search {
            current,
            next,
            round,
        } = search;
        let mut chars = text.chars();
        let mut at_start = true;
        current.len = 0;
        current.matched = false;
        new_round(round, current, next);
        loop {
            let c = chars.next();
            let at_end = c.is_none();
            // The search may start at every position.
            current.add(self, 0, *round, at_start, at_end);
            if current.matched {
                return true;
            }
            if anchored && !at_start && current.len == 0 {
                return false;
            }
            let Some(c) = c else {
                return false;
            };
            new_round(round, current, next);
            let following_is_end = chars.as_str().is_empty();
            next.len = 0;
            next.matched = false;
            for &pc in &current.pcs[..current.len] {
                let pc = usize::from(pc);
                if self.reads(self.insts[pc], c) {
                    next.add(self, pc + 1, *round, false, following_is_end);
                }
            }
            core::mem::swap(current, next);
            at_start = false;
        }
    }
}

/// The threads of a search and the round it is at: set up once, reused for every text and
/// every pattern.
pub(crate) struct Search {
    current: Threads,
    next: Threads,
    round: u32,
}

impl Search {
    pub(crate) fn new() -> Self {
        Self {
            current: Threads::new(),
            next: Threads::new(),
            round: 0,
        }
    }
}

/// The next round of a search: a mark no instruction holds yet. Past the last one, the marks
/// start again from zero, every instruction unmarked.
fn new_round(round: &mut u32, current: &mut Threads, next: &mut Threads) {
    *round = match round.checked_add(1) {
        Some(following) if following < UNMARKED => following,
        _ => {
            current.seen = [UNMARKED; PROGRAM_CAPACITY];
            next.seen = [UNMARKED; PROGRAM_CAPACITY];
            0
        }
    };
}

/// The mark of an instruction no round has added.
const UNMARKED: u32 = u32::MAX;

/// A relative jump from `from` to `to`.
fn offset(from: usize, to: usize) -> Result<i16, PatternError> {
    let from = i32::try_from(from).map_err(|_| PatternError::TooComplex)?;
    let to = i32::try_from(to).map_err(|_| PatternError::TooComplex)?;
    i16::try_from(to - from).map_err(|_| PatternError::TooComplex)
}

/// The target of a relative jump at `at`.
fn target(at: usize, relative: i16) -> Option<usize> {
    at.checked_add_signed(isize::from(relative))
}

/// The compiler: a descent over the syntax.
struct Compiler<'p> {
    pattern: &'p str,
    at: usize,
    program: CompiledPattern,
}

impl Compiler<'_> {
    fn peek(&self) -> Option<char> {
        self.pattern[self.at..].chars().next()
    }

    fn next(&mut self) -> Option<char> {
        let c = self.peek()?;
        self.at += c.len_utf8();
        Some(c)
    }

    fn eat(&mut self, expected: char) -> bool {
        let found = self.peek() == Some(expected);
        if found {
            self.at += expected.len_utf8();
        }
        found
    }

    fn alternatives(&mut self) -> Result<(), PatternError> {
        let start = self.program.len;
        self.sequence()?;
        while self.eat('|') {
            // Split before everything so far: the first branch or this one.
            self.program.insert(start, Inst::Split(1, 0))?;
            let jump = self.program.len;
            self.program.push(Inst::Jump(0))?;
            let second = self.program.len;
            self.sequence()?;
            let end = self.program.len;
            self.program.insts[start] = Inst::Split(1, offset(start, second)?);
            self.program.insts[jump] = Inst::Jump(offset(jump, end)?);
        }
        Ok(())
    }

    fn sequence(&mut self) -> Result<(), PatternError> {
        while !matches!(self.peek(), None | Some('|' | ')')) {
            self.repetition()?;
        }
        Ok(())
    }

    fn repetition(&mut self) -> Result<(), PatternError> {
        let start = self.program.len;
        let repeatable = self.atom()?;
        let (least, most) = match self.peek() {
            Some('*') => {
                self.next();
                (0, None)
            }
            Some('+') => {
                self.next();
                (1, None)
            }
            Some('?') => {
                self.next();
                (0, Some(1))
            }
            Some('{') => self.counted()?,
            _ => return Ok(()),
        };
        if !repeatable {
            return Err(PatternError::Unsupported);
        }
        // A lazy repetition gives the same verdict.
        self.eat('?');
        self.repeat(start, least, most)
    }

    /// Reads `{n}`, `{n,}` or `{n,m}`.
    fn counted(&mut self) -> Result<(usize, Option<usize>), PatternError> {
        self.next();
        let least = self.number()?;
        let most = if self.eat(',') {
            if self.peek() == Some('}') {
                None
            } else {
                Some(self.number()?)
            }
        } else {
            Some(least)
        };
        if !self.eat('}') || most.is_some_and(|most| most < least) {
            return Err(PatternError::Unsupported);
        }
        Ok((least, most))
    }

    fn number(&mut self) -> Result<usize, PatternError> {
        let start = self.at;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.at += 1;
        }
        self.pattern[start..self.at]
            .parse()
            .map_err(|_| PatternError::Unsupported)
    }

    /// Repeats the block from `start` to the end, `least` to `most` times.
    fn repeat(
        &mut self,
        start: usize,
        least: usize,
        most: Option<usize>,
    ) -> Result<(), PatternError> {
        let size = self.program.len - start;
        // An empty block repeated is still empty, whatever the count.
        if size == 0 {
            return Ok(());
        }
        let mut block = [Inst::Match; PROGRAM_CAPACITY];
        block[..size].copy_from_slice(&self.program.insts[start..self.program.len]);
        let block = &block[..size];
        self.program.len = start;
        for _ in 0..least {
            self.program.append(block)?;
        }
        match most {
            None => {
                // Split(in, out), the block, Jump back to the split.
                let split = self.program.len;
                self.program.push(Inst::Split(1, 0))?;
                self.program.append(block)?;
                let jump = self.program.len;
                self.program.push(Inst::Jump(offset(jump, split)?))?;
                self.program.insts[split] = Inst::Split(1, offset(split, self.program.len)?);
            }
            Some(most) => {
                for _ in least..most {
                    let split = self.program.len;
                    self.program.push(Inst::Split(1, 0))?;
                    self.program.append(block)?;
                    self.program.insts[split] = Inst::Split(1, offset(split, self.program.len)?);
                }
            }
        }
        Ok(())
    }

    /// Compiles one atom; whether a repetition may follow it.
    fn atom(&mut self) -> Result<bool, PatternError> {
        let Some(c) = self.next() else {
            return Err(PatternError::Unsupported);
        };
        match c {
            '(' => {
                if self.eat('?') && !self.eat(':') {
                    return Err(PatternError::Unsupported);
                }
                self.alternatives()?;
                if !self.eat(')') {
                    return Err(PatternError::Unsupported);
                }
            }
            '[' => self.class()?,
            '.' => self.program.push(Inst::Any)?,
            '^' => {
                self.program.push(Inst::Start)?;
                return Ok(false);
            }
            '$' => {
                self.program.push(Inst::End)?;
                return Ok(false);
            }
            '\\' => {
                let escaped = self.next().ok_or(PatternError::Unsupported)?;
                let inst = match escape(escaped, false).ok_or(PatternError::Unsupported)? {
                    Escaped::Char(c) => Inst::Char(c),
                    Escaped::Shorthand(class, negated) => Inst::Shorthand { class, negated },
                };
                self.program.push(inst)?;
            }
            // Out of place, or alone where the strict mode refuses them.
            '*' | '+' | '?' | '{' | '}' | ']' | ')' | '|' => {
                return Err(PatternError::Unsupported);
            }
            other => self.program.push(Inst::Char(other))?,
        }
        Ok(true)
    }

    /// The next element of the body of a class, up to its `]`: `None` at the `]`.
    fn class_atom(&mut self) -> Result<Option<Escaped>, PatternError> {
        match self.next().ok_or(PatternError::Unsupported)? {
            ']' => Ok(None),
            '\\' => {
                let escaped = self.next().ok_or(PatternError::Unsupported)?;
                escape(escaped, true)
                    .map(Some)
                    .ok_or(PatternError::Unsupported)
            }
            c => Ok(Some(Escaped::Char(c))),
        }
    }

    /// Compiles a class, its `[` read: its intervals into the table of the program.
    fn class(&mut self) -> Result<(), PatternError> {
        let negated = self.eat('^');
        let first = self.program.interval_count;
        let mut shorthands = 0u8;
        let mut negated_shorthands = 0u8;
        while let Some(atom) = self.class_atom()? {
            // A range: `-` between two elements, not at the end of the body.
            let is_range = self.peek() == Some('-')
                && self.pattern[self.at + 1..]
                    .chars()
                    .next()
                    .is_some_and(|c| c != ']');
            match atom {
                Escaped::Shorthand(class, negated) => {
                    if is_range {
                        // A shorthand cannot bound a range.
                        return Err(PatternError::Unsupported);
                    }
                    if negated {
                        negated_shorthands |= class.bit();
                    } else {
                        shorthands |= class.bit();
                    }
                }
                Escaped::Char(low) if is_range => {
                    self.next();
                    let Some(Escaped::Char(high)) = self.class_atom()? else {
                        return Err(PatternError::Unsupported);
                    };
                    if high < low {
                        return Err(PatternError::Unsupported);
                    }
                    self.program.interval(low, high)?;
                }
                Escaped::Char(c) => self.program.interval(c, c)?,
            }
        }
        let count = self.program.interval_count - first;
        self.program.push(Inst::Class {
            first: u16::try_from(first).map_err(|_| PatternError::TooComplex)?,
            count: u16::try_from(count).map_err(|_| PatternError::TooComplex)?,
            shorthands,
            negated_shorthands,
            negated,
        })
    }
}

/// What an escape stands for, or one element of the body of a class.
enum Escaped {
    Char(char),
    Shorthand(Shorthand, bool),
}

/// The meaning of `\c`, in a class or not; `None` outside the subset.
fn escape(c: char, in_class: bool) -> Option<Escaped> {
    Some(match c {
        'd' => Escaped::Shorthand(Shorthand::Digit, false),
        'D' => Escaped::Shorthand(Shorthand::Digit, true),
        'w' => Escaped::Shorthand(Shorthand::Word, false),
        'W' => Escaped::Shorthand(Shorthand::Word, true),
        's' => Escaped::Shorthand(Shorthand::Space, false),
        'S' => Escaped::Shorthand(Shorthand::Space, true),
        'n' => Escaped::Char('\n'),
        'r' => Escaped::Char('\r'),
        't' => Escaped::Char('\t'),
        'f' => Escaped::Char('\u{0C}'),
        'v' => Escaped::Char('\u{0B}'),
        '-' if in_class => Escaped::Char('-'),
        syntax if SYNTAX_CHARACTERS.contains(syntax) => Escaped::Char(syntax),
        _ => return None,
    })
}

/// Compiles `pattern`, once for as many texts as needed.
pub(crate) fn compile(pattern: &str) -> Result<CompiledPattern, PatternError> {
    let mut compiler = Compiler {
        pattern,
        at: 0,
        program: CompiledPattern {
            insts: [Inst::Match; PROGRAM_CAPACITY],
            len: 0,
            intervals: [('\0', '\0'); INTERVAL_CAPACITY],
            interval_count: 0,
        },
    };
    compiler.alternatives()?;
    if compiler.at != pattern.len() {
        return Err(PatternError::Unsupported);
    }
    compiler.program.push(Inst::Match)?;
    Ok(compiler.program)
}

/// Whether `pattern` is within the subset this crate checks.
pub fn pattern_is_supported(pattern: &str) -> Result<(), PatternError> {
    compile(pattern).map(|_| ())
}

/// Whether `pattern` is found in `text`. A pattern outside the subset is refused. To check
/// many texts against one pattern, the reader compiles it once.
pub fn pattern_matches(pattern: &str, text: &str) -> Result<bool, PatternError> {
    Ok(compile(pattern)?.matches(text))
}

/// What compiles the patterns of a check, each once, and checks texts against them.
pub(crate) trait PatternCache {
    /// Whether `pattern` is found in `text`.
    fn matches(&mut self, pattern: &'static str, text: &str) -> Result<bool, PatternError>;
}

/// A pattern compiled once, or why it could not be.
type Kept = (&'static str, Result<CompiledPattern, PatternError>);

/// The verdict of a compiled pattern, searched with the threads of `search`, or why it could
/// not be compiled.
fn verdict(
    compiled: &Result<CompiledPattern, PatternError>,
    text: &str,
    search: &mut Search,
) -> Result<bool, PatternError> {
    match compiled {
        Ok(compiled) => Ok(compiled.search(text, search)),
        Err(error) => Err(*error),
    }
}

/// The most patterns a walk on the stack keeps compiled at once.
const KEPT_PATTERNS: usize = 4;

/// A few patterns compiled on the stack, for a walk that allocates nothing: a pattern met
/// again is not compiled again while it is kept; past `KEPT_PATTERNS`, the oldest goes. One
/// set of threads serves them all, set up once for the walk.
pub(crate) struct KeptPatterns {
    kept: [Option<Kept>; KEPT_PATTERNS],
    /// The place the next pattern takes.
    next: usize,
    search: Search,
}

impl Default for KeptPatterns {
    fn default() -> Self {
        Self {
            kept: [const { None }; KEPT_PATTERNS],
            next: 0,
            search: Search::new(),
        }
    }
}

impl PatternCache for KeptPatterns {
    fn matches(&mut self, pattern: &'static str, text: &str) -> Result<bool, PatternError> {
        if let Some((_, compiled)) = self
            .kept
            .iter()
            .flatten()
            .find(|(kept, _)| core::ptr::eq(*kept, pattern))
        {
            return verdict(compiled, text, &mut self.search);
        }
        let at = self.next;
        self.next = (at + 1) % KEPT_PATTERNS;
        let (_, compiled) = self.kept[at].insert((pattern, compile(pattern)));
        verdict(compiled, text, &mut self.search)
    }
}

/// The patterns a reader has compiled, each once, and one set of threads for all their
/// searches: a document checks many texts against the few patterns of its type. Grows with
/// the patterns met, never with the texts.
pub(crate) struct PatternTable {
    compiled: Vec<Kept>,
    search: Search,
}

impl Default for PatternTable {
    fn default() -> Self {
        Self {
            compiled: Vec::new(),
            search: Search::new(),
        }
    }
}

impl PatternCache for PatternTable {
    fn matches(&mut self, pattern: &'static str, text: &str) -> Result<bool, PatternError> {
        let at = match self
            .compiled
            .iter()
            .position(|(kept, _)| core::ptr::eq(*kept, pattern))
        {
            Some(at) => at,
            None => {
                self.compiled.push((pattern, compile(pattern)));
                self.compiled.len() - 1
            }
        };
        verdict(&self.compiled[at].1, text, &mut self.search)
    }
}

/// The set of instructions alive at one position of the text, each once.
struct Threads {
    pcs: [u16; PROGRAM_CAPACITY],
    len: usize,
    /// The round at which each instruction was last added, so that none is added twice.
    seen: [u32; PROGRAM_CAPACITY],
    matched: bool,
    /// The second branches of the splits still to follow while adding: set up once, not
    /// at every addition.
    stack: [u16; PROGRAM_CAPACITY],
}

impl Threads {
    fn new() -> Self {
        Self {
            pcs: [0; PROGRAM_CAPACITY],
            len: 0,
            seen: [UNMARKED; PROGRAM_CAPACITY],
            matched: false,
            stack: [0; PROGRAM_CAPACITY],
        }
    }

    /// Adds `pc` and every instruction reached from it without reading a character.
    fn add(
        &mut self,
        program: &CompiledPattern,
        pc: usize,
        round: u32,
        at_start: bool,
        at_end: bool,
    ) {
        let mut depth = 0;
        let mut pending = Some(pc);
        loop {
            let pc = match pending.take() {
                Some(pc) => pc,
                None if depth > 0 => {
                    depth -= 1;
                    usize::from(self.stack[depth])
                }
                None => return,
            };
            let Some(seen) = self.seen.get_mut(pc) else {
                continue;
            };
            if *seen == round {
                continue;
            }
            *seen = round;
            match program.insts[pc] {
                Inst::Jump(relative) => pending = target(pc, relative),
                Inst::Split(first, second) => {
                    if let (Some(slot), Some(second)) =
                        (self.stack.get_mut(depth), target(pc, second))
                    {
                        *slot = u16::try_from(second).unwrap_or(u16::MAX);
                        depth += 1;
                    }
                    pending = target(pc, first);
                }
                Inst::Start => pending = at_start.then_some(pc + 1),
                Inst::End => pending = at_end.then_some(pc + 1),
                Inst::Match => self.matched = true,
                _ => {
                    // Below the capacity: the conversion is exact.
                    self.pcs[self.len] = u16::try_from(pc).unwrap_or(u16::MAX);
                    self.len += 1;
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn found(pattern: &str, text: &str) -> bool {
        pattern_matches(pattern, text) == Ok(true)
    }

    #[test]
    fn patterns_search_like_json_schema() {
        assert!(found("a", "cat"));
        assert!(!found("^a", "cat"));
        assert!(found("^c", "cat"));
        assert!(found("t$", "cat"));
        assert!(!found("^ca$", "cat"));
        assert!(found("", "anything"));
        assert!(found("^$", ""));
        assert!(!found("^$", "x"));
    }

    #[test]
    fn classes_and_repetitions() {
        let name = "^[a-z][a-z0-9_]*(\\.[a-z][a-z0-9_]*)*$";
        for good in ["menu", "menu.start", "a1.b_2.c"] {
            assert!(found(name, good), "{good}");
        }
        for bad in ["", "Menu", "menu.", ".menu", "menu..a", "a-b"] {
            assert!(!found(name, bad), "{bad}");
        }
        let decimal = "^-?[0-9]{1,20}$";
        assert!(found(decimal, "-12345"));
        assert!(!found(decimal, "123456789012345678901"));
        assert!(found("^\\d{2,}$", "42") && !found("^\\d{2,}$", "4"));
        assert!(found("^a{3}$", "aaa") && !found("^a{3}$", "aa"));
        assert!(found("^(ab|cd)+$", "abcdab") && !found("^(ab|cd)+$", "abc"));
        assert!(found("^(?:x|y)?z$", "z") && found("^(?:x|y)?z$", "yz"));
        assert!(found("^[^0-9]+$", "abc") && !found("^[^0-9]+$", "a1"));
        assert!(found("^\\w+\\s\\w+$", "hello world"));
        assert!(found("^[\\w-]+$", "a-b_c") && !found("^[\\w-]+$", "a b"));
        assert!(found("^[\\D]+$", "ab") && !found("^[\\D]+$", "a1"));
        assert!(found("^.$", "é") && !found("^.$", "\n"));
        assert!(found("^a+?$", "aaa"));
        assert!(found("^[a-]$", "-") && found("^[-a]$", "-"));
        assert!(found("^[a\\-z]$", "-") && !found("^[a\\-z]$", "b"));
        assert!(found("^a\\.b$", "a.b") && !found("^a\\.b$", "axb"));
        assert!(found("^\\/\\{\\}\\]$", "/{}]"));
        assert!(found("^[}{[]+$", "}{["));
    }

    #[test]
    fn a_compiled_pattern_checks_many_texts() {
        let compiled = compile("^[a-c]{2}\\d$");
        let Ok(compiled) = compiled else {
            panic!("the pattern is supported");
        };
        assert!(compiled.matches("ab1") && compiled.matches("cc9"));
        assert!(!compiled.matches("ad1") && !compiled.matches("ab"));
        let mut last = KeptPatterns::default();
        let mut table = PatternTable::default();
        for text in ["ab1", "zz", "ca0"] {
            assert_eq!(
                last.matches("^[a-c]{2}\\d$", text),
                Ok(compiled.matches(text))
            );
            assert_eq!(
                table.matches("^[a-c]{2}\\d$", text),
                Ok(compiled.matches(text))
            );
        }
        assert_eq!(table.matches("\\q", "q"), Err(PatternError::Unsupported));
    }

    #[test]
    fn no_exponential_search() {
        // A pattern that makes a search by trial and error take exponential time.
        let text = "a".repeat(10_000);
        assert_eq!(pattern_matches("^(a*)*b$", &text), Ok(false));
        assert_eq!(pattern_matches("^(a|aa)+$", &text), Ok(true));
    }

    #[test]
    fn unsupported_patterns_are_refused() {
        for refused in [
            "(", ")", "a)", "[a", "*a", "a**", "\\b", "\\p{L}", "(?=a)", "a{2,1}", "a{", "\\1",
            "[z-a]", // The strict mode: a `]` or a `}` alone, the escape of a letter, of `_`,
            // of `@`, of `-` outside a class; a shorthand that bounds a range.
            "a]", "a}", "\\_", "\\@", "\\q", "\\-", "[\\w-z]", "[\\_]",
        ] {
            assert_eq!(
                pattern_is_supported(refused),
                Err(PatternError::Unsupported),
                "{refused}"
            );
        }
        let huge = "a{300}";
        assert_eq!(pattern_is_supported(huge), Err(PatternError::TooComplex));
    }
}
