//! Reading a pattern and compiling it into a program of instructions, the subset described in
//! the documentation of `t3dd_reflect::TextPattern`. A pattern outside the subset is refused
//! here, or one too big once its repetitions are unrolled.

use std::num::IntErrorKind;

use super::PatternError;
use super::tables::PATTERN_PROGRAM_CAPACITY_MAX;

// A jump goes from one instruction of a program to another, so it spans at most the room of a
// program: the most the build setting admits stays within a relative jump of 16 signed bits,
// and raising it past that stops the compilation here rather than opening a refusal.
// Widening cast: exact.
const _: () = assert!(
    PATTERN_PROGRAM_CAPACITY_MAX <= i16::MAX as u64,
    "the most instructions of a program pass what a relative jump of 16 bits reaches"
);

/// Fixed (structure): the most intervals the classes of a pattern hold together: an interval
/// is reached by an index of 16 bits.
// Widening cast: exact.
pub(crate) const PATTERN_INTERVALS_MOST: usize = u16::MAX as usize;

/// The characters of the syntax, which an escape may give literally anywhere: the strict
/// mode admits no other identity escape.
const SYNTAX_CHARACTERS: &str = "^$\\.*+?()[]{}|/";

/// The classes of a shorthand.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Shorthand {
    Digit,
    Word,
    Space,
}

t3dd_base::define_choice_table!(pub(crate) Shorthand { Digit, Word, Space });

// Every shorthand is a bit of the byte of a set.
const _: () = assert!(Shorthand::ALL.len() <= u8::BITS as usize);

impl Shorthand {
    /// Its bit in the sets of shorthands of a class: the bit of its rank.
    pub(crate) fn bit(self) -> u8 {
        1 << self.rank()
    }
}

/// One instruction; jumps are relative, so that a block copied elsewhere stays right.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Inst {
    Char(char),
    Any,
    Shorthand {
        class: Shorthand,
        negated: bool,
    },
    /// A class: its intervals, `count` of them from `first` in the intervals of the program,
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

/// A compiled pattern: its instructions and the intervals of its classes.
pub(crate) struct Program {
    pub(crate) insts: Vec<Inst>,
    pub(crate) intervals: Vec<(char, char)>,
    /// The most instructions it may hold.
    capacity: usize,
    /// The most instructions it held at once while it was compiled: what the capacity must
    /// hold, more than what is left when a repetition of none takes its block away.
    pub(crate) peak: usize,
}

impl Program {
    fn push(&mut self, inst: Inst) -> Result<(), PatternError> {
        if self.insts.len() >= self.capacity {
            return Err(PatternError::Program);
        }
        self.insts.push(inst);
        self.peak = self.peak.max(self.insts.len());
        Ok(())
    }

    /// Inserts `inst` at `at`, shifting what follows; relative jumps stay right because
    /// every block shifted moves whole.
    fn insert(&mut self, at: usize, inst: Inst) -> Result<(), PatternError> {
        if self.insts.len() >= self.capacity {
            return Err(PatternError::Program);
        }
        self.insts.insert(at, inst);
        self.peak = self.peak.max(self.insts.len());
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
        if self.intervals.len() >= PATTERN_INTERVALS_MOST {
            return Err(PatternError::Intervals);
        }
        self.intervals.push((low, high));
        Ok(())
    }
}

/// A relative jump from `from` to `to`, two instructions of one program: it spans no more than
/// the room of the program, which the assertion above keeps within 16 signed bits. Refused as a
/// program too big should it ever not fit, never a panic.
fn offset(from: usize, to: usize) -> Result<i16, PatternError> {
    let from = i32::try_from(from).map_err(|_| PatternError::Program)?;
    let to = i32::try_from(to).map_err(|_| PatternError::Program)?;
    i16::try_from(to - from).map_err(|_| PatternError::Program)
}

/// A group open while the pattern is read, or the pattern itself: where its alternatives start
/// in the program, and the branch being read after a `|`, if any: the jump that ends the
/// branches before it, and where it starts.
struct Open {
    start: usize,
    branch: Option<(usize, usize)>,
}

/// A count of a repetition, as written: digits, however many.
#[derive(Clone, Copy)]
struct Count<'p> {
    digits: &'p str,
}

impl Count<'_> {
    /// Its value, held at `usize::MAX` past it: a count that large meets the refusal of any
    /// count too large, the room of the program, and an empty block repeated stays empty.
    fn value(self) -> Result<usize, PatternError> {
        match self.digits.parse() {
            Ok(value) => Ok(value),
            Err(error) if *error.kind() == IntErrorKind::PosOverflow => Ok(usize::MAX),
            Err(_) => Err(PatternError::Unsupported),
        }
    }

    /// Whether it is less than `other`, however long their digits.
    fn is_less_than(self, other: Self) -> bool {
        let (this, other) = (
            self.digits.trim_start_matches('0'),
            other.digits.trim_start_matches('0'),
        );
        (this.len(), this) < (other.len(), other)
    }
}

/// The compiler: the syntax read in one pass, without recursion.
struct Compiler<'p> {
    pattern: &'p str,
    at: usize,
    program: Program,
}

impl<'p> Compiler<'p> {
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

    /// Reads the whole pattern, one element at a time and without recursion: the groups open
    /// are kept in a list, so that a pattern nested however deep is compiled or refused like
    /// any other.
    fn read(&mut self) -> Result<(), PatternError> {
        let mut enclosing: Vec<Open> = Vec::new();
        let mut current = Open {
            start: 0,
            branch: None,
        };
        loop {
            match self.peek() {
                None => {
                    self.end_branch(&current)?;
                    // A group never closed.
                    return if enclosing.is_empty() {
                        Ok(())
                    } else {
                        Err(PatternError::Unsupported)
                    };
                }
                Some('|') => {
                    self.end_branch(&current)?;
                    self.next();
                    current.branch = Some(self.begin_branch(current.start)?);
                }
                Some(')') => {
                    self.end_branch(&current)?;
                    // A `)` that closes no group.
                    let Some(outer) = enclosing.pop() else {
                        return Err(PatternError::Unsupported);
                    };
                    self.next();
                    let group = std::mem::replace(&mut current, outer);
                    self.repetition(group.start, true)?;
                }
                Some(c) => {
                    let start = self.program.insts.len();
                    self.next();
                    if c == '(' {
                        if self.eat('?') && !self.eat(':') {
                            return Err(PatternError::Unsupported);
                        }
                        let group = Open {
                            start,
                            branch: None,
                        };
                        enclosing.push(std::mem::replace(&mut current, group));
                    } else {
                        let repeatable = self.atom(c)?;
                        self.repetition(start, repeatable)?;
                    }
                }
            }
        }
    }

    /// Begins the branch after a `|` of the alternatives that start at `start`: a split before
    /// everything so far, the first branch or this one. Where the jump that ends the branches
    /// before lies, and where this one starts.
    fn begin_branch(&mut self, start: usize) -> Result<(usize, usize), PatternError> {
        self.program.insert(start, Inst::Split(1, 0))?;
        let jump = self.program.insts.len();
        self.program.push(Inst::Jump(0))?;
        Ok((jump, self.program.insts.len()))
    }

    /// Ends the branch of `open` being read, if it follows a `|`: its split and the jump
    /// before it take their targets.
    fn end_branch(&mut self, open: &Open) -> Result<(), PatternError> {
        if let Some((jump, second)) = open.branch {
            let end = self.program.insts.len();
            self.program.insts[open.start] = Inst::Split(1, offset(open.start, second)?);
            self.program.insts[jump] = Inst::Jump(offset(jump, end)?);
        }
        Ok(())
    }

    /// The repetition that may follow the element compiled from `start`, `repeatable` or not.
    fn repetition(&mut self, start: usize, repeatable: bool) -> Result<(), PatternError> {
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
        let least = self.count()?;
        let most = if self.eat(',') {
            if self.peek() == Some('}') {
                None
            } else {
                Some(self.count()?)
            }
        } else {
            Some(least)
        };
        if !self.eat('}') || most.is_some_and(|most| most.is_less_than(least)) {
            return Err(PatternError::Unsupported);
        }
        Ok((least.value()?, most.map(Count::value).transpose()?))
    }

    /// The digits of a count, at least one.
    fn count(&mut self) -> Result<Count<'p>, PatternError> {
        let start = self.at;
        while self.peek().is_some_and(|c| c.is_ascii_digit()) {
            self.at += 1;
        }
        let digits = &self.pattern[start..self.at];
        if digits.is_empty() {
            return Err(PatternError::Unsupported);
        }
        Ok(Count { digits })
    }

    /// Repeats the block from `start` to the end, `least` to `most` times.
    fn repeat(
        &mut self,
        start: usize,
        least: usize,
        most: Option<usize>,
    ) -> Result<(), PatternError> {
        let block = self.program.insts.split_off(start);
        // An empty block repeated is still empty, whatever the count.
        if block.is_empty() {
            return Ok(());
        }
        for _ in 0..least {
            self.program.append(&block)?;
        }
        match most {
            None => {
                // Split(in, out), the block, Jump back to the split.
                let split = self.program.insts.len();
                self.program.push(Inst::Split(1, 0))?;
                self.program.append(&block)?;
                let jump = self.program.insts.len();
                self.program.push(Inst::Jump(offset(jump, split)?))?;
                self.program.insts[split] =
                    Inst::Split(1, offset(split, self.program.insts.len())?);
            }
            Some(most) => {
                for _ in least..most {
                    let split = self.program.insts.len();
                    self.program.push(Inst::Split(1, 0))?;
                    self.program.append(&block)?;
                    self.program.insts[split] =
                        Inst::Split(1, offset(split, self.program.insts.len())?);
                }
            }
        }
        Ok(())
    }

    /// Compiles the atom `c`, read, which neither opens a group nor ends one or a branch;
    /// whether a repetition may follow it.
    fn atom(&mut self, c: char) -> Result<bool, PatternError> {
        match c {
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
            '*' | '+' | '?' | '{' | '}' | ']' => {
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

    /// Compiles a class, its `[` read: its intervals into those of the program.
    fn class(&mut self) -> Result<(), PatternError> {
        let negated = self.eat('^');
        let first = self.program.intervals.len();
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
        let count = self.program.intervals.len() - first;
        self.program.push(Inst::Class {
            first: u16::try_from(first).map_err(|_| PatternError::Intervals)?,
            count: u16::try_from(count).map_err(|_| PatternError::Intervals)?,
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

/// Compiles `pattern` into a program of at most `capacity` instructions.
pub(crate) fn compile(pattern: &str, capacity: usize) -> Result<Program, PatternError> {
    let mut compiler = Compiler {
        pattern,
        at: 0,
        program: Program {
            insts: Vec::new(),
            intervals: Vec::new(),
            capacity,
            peak: 0,
        },
    };
    compiler.read()?;
    compiler.program.push(Inst::Match)?;
    Ok(compiler.program)
}
