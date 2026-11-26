//! The syntax of the patterns of texts (`#[reflect(pattern = "…")]`): reading a pattern and
//! compiling it into a program, the subset described in `pattern.rs`. A pattern outside the
//! subset is refused here, or one too big once its repetitions are unrolled.
//!
//! This file stands alone: it names nothing else of the crate. The derivation
//! (`t3dd_reflect_macros`) compiles it too, by `#[path]`, to refuse a pattern at the
//! attribute against the one definition of the subset; the search of a text, which only the
//! reflection needs, stays in `pattern.rs`.
//!
//! The room of a compiled pattern is two build settings (docs/design/reglages.md §3.13,
//! amendment 19 point 10; docs/design/ecs.md, amendment 25 point 10), read here, at compile
//! time, from the variable of the build each names: the derivation and the reflection compile
//! this one file, and so read the same variable under the same name: a pattern the derivation
//! admits is never refused at run time for want of room. A value outside the bounds of its
//! setting, or not a whole number, stops the compilation, its bounds in the message; it is
//! never brought back within them.

/// Setting default (reflect.pattern.program_capacity): the instructions a compiled pattern
/// holds, its repetitions unrolled (docs/design/ecs.md, amendment 5 point 6), when the variable
/// of the build `T3DD_REFLECT_PATTERN_PROGRAM_CAPACITY` is not set.
pub const DEFAULT_PATTERN_PROGRAM_CAPACITY: usize = 256;

/// Setting bound (reflect.pattern.program_capacity): the least room of a compiled pattern
/// (docs/design/ecs.md, amendment 25 point 10).
pub const PATTERN_PROGRAM_CAPACITY_MIN: usize = 16;

/// Fixed (structure): the most instructions a compiled pattern can name: an instruction is
/// reached by an index of 16 bits. A loop longer than [`PATTERN_LOOP_MOST`] instructions is
/// refused as too complex, whatever the room.
pub const PATTERN_INDEX_LIMIT: usize = 1 << u16::BITS;

/// Fixed (structure): the most instructions a loop of a compiled pattern spans: a jump is
/// relative, on 16 signed bits.
pub(crate) const PATTERN_LOOP_MOST: usize = i16::MAX as usize;

/// Setting bound (reflect.pattern.program_capacity): the most room of a compiled pattern, the
/// most instructions it can name.
pub const PATTERN_PROGRAM_CAPACITY_MAX: usize = PATTERN_INDEX_LIMIT;

/// Setting default (reflect.pattern.interval_capacity): the intervals the classes of a compiled
/// pattern hold together (docs/design/ecs.md, amendment 5 point 6), when the variable of the
/// build `T3DD_REFLECT_PATTERN_INTERVAL_CAPACITY` is not set.
pub const DEFAULT_PATTERN_INTERVAL_CAPACITY: usize = 256;

/// Setting bound (reflect.pattern.interval_capacity): the least room for the intervals of a
/// compiled pattern (docs/design/ecs.md, amendment 25 point 10).
pub const PATTERN_INTERVAL_CAPACITY_MIN: usize = 16;

/// Setting bound (reflect.pattern.interval_capacity): the most room for the intervals of a
/// compiled pattern: the count of the intervals of a class is kept on 16 bits
/// (docs/design/ecs.md, amendment 25 point 16).
pub const PATTERN_INTERVAL_CAPACITY_MAX: usize = u16::MAX as usize;

/// A build setting, its key and the name of its variable each written once: the name goes to
/// `option_env!`, which takes only a text written as such, and to the refusal; a check at
/// compile time stops the build when the name is not the one the key gives.
macro_rules! build_setting {
    ($key:literal, $variable:literal, $default:expr, $min:expr, $max:expr) => {{
        let setting = BuildSetting {
            key: $key,
            variable: $variable,
            read: option_env!($variable),
            default: $default,
            min: $min,
            max: $max,
        };
        assert!(
            setting.variable_follows_key(),
            "the variable of a build setting is `T3DD_` and its key in capitals, \
             each dot an underscore"
        );
        setting
    }};
}

/// The build setting `reflect.pattern.program_capacity`.
pub(crate) const PROGRAM_CAPACITY_SETTING: BuildSetting = build_setting!(
    "reflect.pattern.program_capacity",
    "T3DD_REFLECT_PATTERN_PROGRAM_CAPACITY",
    DEFAULT_PATTERN_PROGRAM_CAPACITY,
    PATTERN_PROGRAM_CAPACITY_MIN,
    PATTERN_PROGRAM_CAPACITY_MAX
);

/// The build setting `reflect.pattern.interval_capacity`.
pub(crate) const INTERVAL_CAPACITY_SETTING: BuildSetting = build_setting!(
    "reflect.pattern.interval_capacity",
    "T3DD_REFLECT_PATTERN_INTERVAL_CAPACITY",
    DEFAULT_PATTERN_INTERVAL_CAPACITY,
    PATTERN_INTERVAL_CAPACITY_MIN,
    PATTERN_INTERVAL_CAPACITY_MAX
);

/// The most instructions a compiled pattern holds, its repetitions unrolled: the build setting
/// `reflect.pattern.program_capacity` this build was compiled with. A pattern that needs more
/// is refused as too complex, by the derivation, before any value is read.
pub const PATTERN_PROGRAM_CAPACITY: usize =
    PROGRAM_CAPACITY_SETTING.read::<{ PROGRAM_CAPACITY_SETTING.refusal_bytes() }>();

/// The most intervals the classes of a compiled pattern hold, together: the build setting
/// `reflect.pattern.interval_capacity` this build was compiled with.
pub const PATTERN_INTERVAL_CAPACITY: usize =
    INTERVAL_CAPACITY_SETTING.read::<{ INTERVAL_CAPACITY_SETTING.refusal_bytes() }>();

/// Fixed (format): what the variable of a build setting starts with, before its key in
/// capitals, each dot an underscore: the form of the variables of the build that the
/// configuration of a project writes (docs/design/reglages.md §3.13).
const BUILD_VARIABLE_PREFIX: &str = "T3DD_";

/// Fixed (format): the base of the numbers of a variable of the build, and of the bounds its
/// refusal writes: decimal, as a person writes them.
const DECIMAL_RADIX: u32 = 10;

/// The most digits of a `usize` in decimal.
pub(crate) const USIZE_DIGITS: usize = usize::MAX.ilog(DECIMAL_RADIX as usize) as usize + 1;

/// The texts of the refusal of a value of a build setting, around its key, its variable and its
/// bounds.
const REFUSAL_OPENING: &str = "the build setting ";
const REFUSAL_VARIABLE_OPENING: &str = " (";
const REFUSAL_BOUNDS_OPENING: &str = ") takes a whole number from ";
const REFUSAL_BOUNDS_BETWEEN: &str = " to ";

/// A numeric build setting, read at compile time (docs/design/reglages.md §3.13): its key, its
/// variable and what the build gives it, its default and its bounds, each the public constant
/// that the declaration of the setting names. Made by `build_setting!`.
#[derive(Clone, Copy)]
pub(crate) struct BuildSetting {
    /// The key, `domain.name`.
    pub(crate) key: &'static str,
    /// The name of its variable of the build, the one `option_env!` read.
    pub(crate) variable: &'static str,
    /// What the variable gave when the crate was compiled, `None` when it was not set.
    pub(crate) read: Option<&'static str>,
    /// The value when its variable is not set.
    pub(crate) default: usize,
    /// The least value admitted.
    pub(crate) min: usize,
    /// The most value admitted.
    pub(crate) max: usize,
}

impl BuildSetting {
    /// The value the variable of the build gives, `read`, a whole number in decimal within the
    /// bounds; the default when the variable is not set. `None` for any other text, and for a
    /// value, or a default, outside the bounds.
    pub(crate) const fn value(&self, read: Option<&str>) -> Option<usize> {
        let value = match read {
            None => self.default,
            Some(text) => match usize::from_str_radix(text, DECIMAL_RADIX) {
                Ok(value) => value,
                Err(_) => return None,
            },
        };
        if value < self.min || value > self.max {
            return None;
        }
        Some(value)
    }

    /// The value its variable gave the build (`value`); a text it refuses stops the
    /// compilation, with the key, the variable and the bounds in the message. `BYTES` is
    /// `refusal_bytes`.
    pub(crate) const fn read<const BYTES: usize>(&self) -> usize {
        match self.value(self.read) {
            Some(value) => value,
            None => panic!("{}", self.refusal::<BYTES>().as_str()),
        }
    }

    /// Whether the name of its variable is `T3DD_` and its key in capitals, each dot an
    /// underscore.
    pub(crate) const fn variable_follows_key(&self) -> bool {
        let variable = self.variable.as_bytes();
        let prefix = BUILD_VARIABLE_PREFIX.as_bytes();
        let key = self.key.as_bytes();
        if variable.len() != prefix.len() + key.len() {
            return false;
        }
        let mut at = 0;
        while at < variable.len() {
            let expected = if at < prefix.len() {
                prefix[at]
            } else {
                match key[at - prefix.len()] {
                    b'.' => b'_',
                    other => other.to_ascii_uppercase(),
                }
            };
            if variable[at] != expected {
                return false;
            }
            at += 1;
        }
        true
    }

    /// The bytes the refusal of a value of this setting takes, each bound at its widest.
    pub(crate) const fn refusal_bytes(&self) -> usize {
        REFUSAL_OPENING.len()
            + self.key.len()
            + REFUSAL_VARIABLE_OPENING.len()
            + self.variable.len()
            + REFUSAL_BOUNDS_OPENING.len()
            + USIZE_DIGITS
            + REFUSAL_BOUNDS_BETWEEN.len()
            + USIZE_DIGITS
    }

    /// The refusal of a value of this setting: its key, its variable and its bounds.
    pub(crate) const fn refusal<const BYTES: usize>(&self) -> Refusal<BYTES> {
        Refusal::new()
            .text(REFUSAL_OPENING)
            .text(self.key)
            .text(REFUSAL_VARIABLE_OPENING)
            .text(self.variable)
            .text(REFUSAL_BOUNDS_OPENING)
            .number(self.min)
            .text(REFUSAL_BOUNDS_BETWEEN)
            .number(self.max)
    }
}

/// The text of the refusal of a build setting, written at compile time, where no formatting
/// runs.
pub(crate) struct Refusal<const BYTES: usize> {
    bytes: [u8; BYTES],
    len: usize,
}

impl<const BYTES: usize> Refusal<BYTES> {
    /// An empty refusal.
    pub(crate) const fn new() -> Self {
        Self {
            bytes: [0; BYTES],
            len: 0,
        }
    }

    /// The refusal with `text` after it.
    pub(crate) const fn text(mut self, text: &str) -> Self {
        let text = text.as_bytes();
        let mut at = 0;
        while at < text.len() {
            self.bytes[self.len] = text[at];
            self.len += 1;
            at += 1;
        }
        self
    }

    /// The refusal with `number` after it, in decimal.
    pub(crate) const fn number(mut self, number: usize) -> Self {
        let radix = DECIMAL_RADIX as usize;
        let mut digits = 1;
        let mut rest = number / radix;
        while rest > 0 {
            digits += 1;
            rest /= radix;
        }
        let mut at = self.len + digits;
        let mut rest = number;
        while at > self.len {
            at -= 1;
            // A digit, below the radix: the conversion is exact.
            self.bytes[at] = b'0' + (rest % radix) as u8;
            rest /= radix;
        }
        self.len += digits;
        self
    }

    /// The text written so far.
    pub(crate) const fn as_str(&self) -> &str {
        match core::str::from_utf8(self.bytes.split_at(self.len).0) {
            Ok(text) => text,
            // Only bytes of texts and of digits are written: always a text.
            Err(_) => "",
        }
    }
}

/// The texts of the room of a compiled pattern, in a sentence, around its two capacities, their
/// build settings and the longest loop.
const ROOM_OPENING: &str = "this build holds ";
const ROOM_PROGRAM: &str = " instructions (the build setting ";
const ROOM_BETWEEN: &str = ", ";
const ROOM_INTERVALS_OPENING: &str = ") and ";
const ROOM_INTERVALS: &str = " intervals (";
const ROOM_LOOP: &str = "), which a project may raise; a loop of more than ";
const ROOM_CLOSING: &str = " instructions is refused whatever the room";

/// The bytes of the room of a compiled pattern, in a sentence, each number at its widest.
const ROOM_BYTES: usize = ROOM_OPENING.len()
    + USIZE_DIGITS
    + ROOM_PROGRAM.len()
    + PROGRAM_CAPACITY_SETTING.key.len()
    + ROOM_BETWEEN.len()
    + PROGRAM_CAPACITY_SETTING.variable.len()
    + ROOM_INTERVALS_OPENING.len()
    + USIZE_DIGITS
    + ROOM_INTERVALS.len()
    + INTERVAL_CAPACITY_SETTING.key.len()
    + ROOM_BETWEEN.len()
    + INTERVAL_CAPACITY_SETTING.variable.len()
    + ROOM_LOOP.len()
    + USIZE_DIGITS
    + ROOM_CLOSING.len();

/// The room of a compiled pattern, in a sentence, written at compile time.
const ROOM: Refusal<ROOM_BYTES> = Refusal::new()
    .text(ROOM_OPENING)
    .number(PATTERN_PROGRAM_CAPACITY)
    .text(ROOM_PROGRAM)
    .text(PROGRAM_CAPACITY_SETTING.key)
    .text(ROOM_BETWEEN)
    .text(PROGRAM_CAPACITY_SETTING.variable)
    .text(ROOM_INTERVALS_OPENING)
    .number(PATTERN_INTERVAL_CAPACITY)
    .text(ROOM_INTERVALS)
    .text(INTERVAL_CAPACITY_SETTING.key)
    .text(ROOM_BETWEEN)
    .text(INTERVAL_CAPACITY_SETTING.variable)
    .text(ROOM_LOOP)
    .number(PATTERN_LOOP_MOST)
    .text(ROOM_CLOSING);

/// The room of a compiled pattern, in a sentence: the two capacities this build holds, the build
/// settings that raise them, and the loop no room admits. The one text of the refusal of a
/// pattern too big, by the derivation and by a check.
pub(crate) const PATTERN_ROOM_TEXT: &str = ROOM.as_str();

/// The characters of the syntax, which an escape may give literally anywhere: the strict
/// mode admits no other identity escape.
const SYNTAX_CHARACTERS: &str = "^$\\.*+?()[]{}|/";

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
pub(crate) enum Shorthand {
    Digit,
    Word,
    Space,
}

impl Shorthand {
    /// Its bit in the sets of shorthands of a class.
    pub(crate) fn bit(self) -> u8 {
        match self {
            Self::Digit => 1,
            Self::Word => 1 << 1,
            Self::Space => 1 << 2,
        }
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
    pub(crate) insts: [Inst; PATTERN_PROGRAM_CAPACITY],
    pub(crate) len: usize,
    pub(crate) intervals: [(char, char); PATTERN_INTERVAL_CAPACITY],
    pub(crate) interval_count: usize,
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
        if self.len >= PATTERN_PROGRAM_CAPACITY {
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
}

/// A relative jump from `from` to `to`.
fn offset(from: usize, to: usize) -> Result<i16, PatternError> {
    let from = i32::try_from(from).map_err(|_| PatternError::TooComplex)?;
    let to = i32::try_from(to).map_err(|_| PatternError::TooComplex)?;
    i16::try_from(to - from).map_err(|_| PatternError::TooComplex)
}

/// The compiler: a descent over the syntax.
pub(crate) struct Compiler<'p> {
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
        let mut block = [Inst::Match; PATTERN_PROGRAM_CAPACITY];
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
            insts: [Inst::Match; PATTERN_PROGRAM_CAPACITY],
            len: 0,
            intervals: [('\0', '\0'); PATTERN_INTERVAL_CAPACITY],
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

#[cfg(test)]
mod tests {
    use super::*;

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
    }

    #[test]
    fn a_pattern_fills_the_room_of_its_build_settings() {
        // Each repetition an instruction, and one to end: the room holds one less.
        let fits = format!("a{{{}}}", PATTERN_PROGRAM_CAPACITY - 1);
        let huge = format!("a{{{PATTERN_PROGRAM_CAPACITY}}}");
        assert_eq!(pattern_is_supported(&fits), Ok(()));
        assert_eq!(pattern_is_supported(&huge), Err(PatternError::TooComplex));
        // Each character of a class an interval.
        let fits = format!("[{}]", "a".repeat(PATTERN_INTERVAL_CAPACITY));
        let huge = format!("[{}]", "a".repeat(PATTERN_INTERVAL_CAPACITY + 1));
        assert_eq!(pattern_is_supported(&fits), Ok(()));
        assert_eq!(pattern_is_supported(&huge), Err(PatternError::TooComplex));
    }

    #[test]
    fn build_settings_take_their_default_without_variable() {
        for (setting, built) in [
            (PROGRAM_CAPACITY_SETTING, PATTERN_PROGRAM_CAPACITY),
            (INTERVAL_CAPACITY_SETTING, PATTERN_INTERVAL_CAPACITY),
        ] {
            assert_eq!(
                setting.value(None),
                Some(setting.default),
                "{}",
                setting.key
            );
            assert_eq!(Some(built), setting.value(setting.read), "{}", setting.key);
            if setting.read.is_none() {
                assert_eq!(built, setting.default, "{}", setting.key);
            }
        }
        assert_eq!(PROGRAM_CAPACITY_SETTING.default, 256);
        assert_eq!(INTERVAL_CAPACITY_SETTING.default, 256);
    }

    #[test]
    fn the_variable_of_a_build_setting_follows_its_key() {
        for setting in [PROGRAM_CAPACITY_SETTING, INTERVAL_CAPACITY_SETTING] {
            assert!(setting.variable_follows_key(), "{}", setting.variable);
        }
        for wrong in [
            "T3DD_REFLECT_PATTERN_PROGRAM_CAPACITIES",
            "T3DD_REFLECT_PATTERN_PROGRAM",
            "T3DD_REFLECT_PATTERN_INTERVAL_CAPACITY",
            "T3DD_REFLECT.PATTERN.PROGRAM_CAPACITY",
            "t3dd_reflect_pattern_program_capacity",
            "",
        ] {
            let setting = BuildSetting {
                variable: wrong,
                ..PROGRAM_CAPACITY_SETTING
            };
            assert!(!setting.variable_follows_key(), "{wrong}");
        }
    }

    #[test]
    fn build_settings_refuse_a_value_outside_their_bounds() {
        let setting = PROGRAM_CAPACITY_SETTING;
        assert_eq!(setting.value(Some("16")), Some(16));
        assert_eq!(setting.value(Some("65536")), Some(65_536));
        assert_eq!(setting.value(Some("+512")), Some(512));
        for refused in [
            "15", "65537", "0", "-1", "", " 64", "64 ", "0x40", "1e3", "many",
        ] {
            assert_eq!(setting.value(Some(refused)), None, "{refused:?}");
        }
        let wrong_default = BuildSetting {
            default: setting.max + 1,
            ..setting
        };
        assert_eq!(wrong_default.value(None), None);
        // The count of the intervals of a class is kept on 16 bits: one more is refused.
        let intervals = INTERVAL_CAPACITY_SETTING;
        assert_eq!(intervals.value(Some("65535")), Some(usize::from(u16::MAX)));
        assert_eq!(intervals.value(Some("65536")), None);
    }

    #[test]
    fn a_refused_build_setting_says_its_variable_and_bounds() {
        const BYTES: usize = PROGRAM_CAPACITY_SETTING.refusal_bytes();
        assert_eq!(
            PROGRAM_CAPACITY_SETTING.refusal::<BYTES>().as_str(),
            format!(
                "the build setting reflect.pattern.program_capacity ({}) takes a whole number \
                 from 16 to 65536",
                PROGRAM_CAPACITY_SETTING.variable
            )
        );
        const INTERVAL_BYTES: usize = INTERVAL_CAPACITY_SETTING.refusal_bytes();
        assert_eq!(
            INTERVAL_CAPACITY_SETTING
                .refusal::<INTERVAL_BYTES>()
                .as_str(),
            format!(
                "the build setting reflect.pattern.interval_capacity ({}) takes a whole number \
                 from 16 to 65535",
                INTERVAL_CAPACITY_SETTING.variable
            )
        );
        // The widest bounds fit the room the refusal takes.
        let widest = BuildSetting {
            min: usize::MAX,
            max: usize::MAX,
            ..PROGRAM_CAPACITY_SETTING
        };
        let text = widest.refusal::<BYTES>();
        assert!(text.as_str().ends_with(&format!("{0} to {0}", usize::MAX)));
    }

    #[test]
    #[should_panic(expected = "takes a whole number from 16 to 65536")]
    fn a_refused_build_setting_stops() {
        const BYTES: usize = PROGRAM_CAPACITY_SETTING.refusal_bytes();
        let refused = BuildSetting {
            read: Some("65537"),
            ..PROGRAM_CAPACITY_SETTING
        };
        refused.read::<BYTES>();
    }
}
