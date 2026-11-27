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
//! amendment 19 points 10 and 34; docs/design/ecs.md, amendment 25 point 10), read here, at
//! compile time, by `t3dd_base::build_setting!`: the derivation and the reflection compile this
//! one file, and so read the same variable under the same name: a pattern the derivation admits
//! is never refused at run time for want of room. A value outside the bounds of its setting, or
//! not a whole number, stops the compilation, its bounds in the message; it is never brought
//! back within them.

use t3dd_base::{BuildSetting, DECIMAL_64_BYTES, build_setting, write_unsigned_decimal};

/// Setting default (reflect.pattern.program_capacity): the instructions a compiled pattern
/// holds, its repetitions unrolled (docs/design/ecs.md, amendment 5 point 6), when the variable
/// of the build `T3DD_REFLECT_PATTERN_PROGRAM_CAPACITY` is not set.
pub const DEFAULT_PATTERN_PROGRAM_CAPACITY: u64 = 256;

/// Setting bound (reflect.pattern.program_capacity): the least room of a compiled pattern
/// (docs/design/ecs.md, amendment 25 point 10).
pub const PATTERN_PROGRAM_CAPACITY_MIN: u64 = 16;

/// Fixed (structure): the most instructions a compiled pattern can name: an instruction is
/// reached by an index of 16 bits. A loop is refused as too complex, whatever the room, when
/// it spans more instructions than a jump reaches: a jump is relative, on 16 signed bits.
pub const PATTERN_INDEX_LIMIT: u64 = 1 << u16::BITS;

/// Fixed (structure): the most instructions a loop of a compiled pattern spans: a jump is
/// relative, on 16 signed bits.
// Widening cast: exact.
pub(crate) const PATTERN_LOOP_MOST: u64 = i16::MAX as u64;

/// Setting bound (reflect.pattern.program_capacity): the most room of a compiled pattern, the
/// most instructions it can name.
pub const PATTERN_PROGRAM_CAPACITY_MAX: u64 = PATTERN_INDEX_LIMIT;

/// Setting default (reflect.pattern.interval_capacity): the intervals the classes of a compiled
/// pattern hold together (docs/design/ecs.md, amendment 5 point 6), when the variable of the
/// build `T3DD_REFLECT_PATTERN_INTERVAL_CAPACITY` is not set.
pub const DEFAULT_PATTERN_INTERVAL_CAPACITY: u64 = 256;

/// Setting bound (reflect.pattern.interval_capacity): the least room for the intervals of a
/// compiled pattern (docs/design/ecs.md, amendment 25 point 10).
pub const PATTERN_INTERVAL_CAPACITY_MIN: u64 = 16;

/// Setting bound (reflect.pattern.interval_capacity): the most room for the intervals of a
/// compiled pattern: the count of the intervals of a class is kept on 16 bits
/// (docs/design/ecs.md, amendment 25 point 16).
// Widening cast: exact.
pub const PATTERN_INTERVAL_CAPACITY_MAX: u64 = u16::MAX as u64;

/// The build setting `reflect.pattern.program_capacity`, read once, at compile time.
pub(crate) const PROGRAM_CAPACITY_SETTING: BuildSetting = build_setting!(
    "reflect.pattern.program_capacity",
    "T3DD_REFLECT_PATTERN_PROGRAM_CAPACITY",
    DEFAULT_PATTERN_PROGRAM_CAPACITY,
    PATTERN_PROGRAM_CAPACITY_MIN,
    PATTERN_PROGRAM_CAPACITY_MAX
);

/// The build setting `reflect.pattern.interval_capacity`, read once, at compile time.
pub(crate) const INTERVAL_CAPACITY_SETTING: BuildSetting = build_setting!(
    "reflect.pattern.interval_capacity",
    "T3DD_REFLECT_PATTERN_INTERVAL_CAPACITY",
    DEFAULT_PATTERN_INTERVAL_CAPACITY,
    PATTERN_INTERVAL_CAPACITY_MIN,
    PATTERN_INTERVAL_CAPACITY_MAX
);

/// The most instructions a compiled pattern holds, its repetitions unrolled: the build setting
/// `reflect.pattern.program_capacity` this build was compiled with, a length, read as a `usize`
/// (its most value, 65 536, fits the `usize` of every target the crate compiles for, 32 bits
/// included). A pattern that needs more is refused as too complex, by the derivation, before
/// any value is read.
pub const PATTERN_PROGRAM_CAPACITY: usize = PROGRAM_CAPACITY_SETTING.value_usize();

/// The most intervals the classes of a compiled pattern hold, together: the build setting
/// `reflect.pattern.interval_capacity` this build was compiled with, a length, read as a
/// `usize` (its most value, 65 535, fits every target).
pub const PATTERN_INTERVAL_CAPACITY: usize = INTERVAL_CAPACITY_SETTING.value_usize();

/// A text written at compile time, where no formatting runs: a refusal, or a sentence of one.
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

    /// The refusal with `number` after it, in decimal: `BYTES` leaves `DECIMAL_64_BYTES` for
    /// each number.
    pub(crate) const fn number(mut self, number: u64) -> Self {
        let (_, rest) = self.bytes.split_at_mut(self.len);
        self.len += write_unsigned_decimal(number, rest);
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
    + DECIMAL_64_BYTES
    + ROOM_PROGRAM.len()
    + PROGRAM_CAPACITY_SETTING.key().len()
    + ROOM_BETWEEN.len()
    + PROGRAM_CAPACITY_SETTING.variable().len()
    + ROOM_INTERVALS_OPENING.len()
    + DECIMAL_64_BYTES
    + ROOM_INTERVALS.len()
    + INTERVAL_CAPACITY_SETTING.key().len()
    + ROOM_BETWEEN.len()
    + INTERVAL_CAPACITY_SETTING.variable().len()
    + ROOM_LOOP.len()
    + DECIMAL_64_BYTES
    + ROOM_CLOSING.len();

/// The room of a compiled pattern, in a sentence, written at compile time.
const ROOM: Refusal<ROOM_BYTES> = Refusal::new()
    .text(ROOM_OPENING)
    .number(PROGRAM_CAPACITY_SETTING.value())
    .text(ROOM_PROGRAM)
    .text(PROGRAM_CAPACITY_SETTING.key())
    .text(ROOM_BETWEEN)
    .text(PROGRAM_CAPACITY_SETTING.variable())
    .text(ROOM_INTERVALS_OPENING)
    .number(INTERVAL_CAPACITY_SETTING.value())
    .text(ROOM_INTERVALS)
    .text(INTERVAL_CAPACITY_SETTING.key())
    .text(ROOM_BETWEEN)
    .text(INTERVAL_CAPACITY_SETTING.variable())
    .text(ROOM_LOOP)
    .number(PATTERN_LOOP_MOST)
    .text(ROOM_CLOSING);

/// What the refusal of a pattern too big says of it, after naming it and before the room of a
/// compiled pattern: the one text of that refusal, by the derivation and by a check.
pub(crate) const PATTERN_TOO_BIG_TEXT: &str =
    "is too big for the checker once its repetitions are unrolled: ";

/// The room of a compiled pattern, in a sentence: the two capacities this build holds, the build
/// settings that raise them, and the loop no room admits. The one text of the refusal of a
/// pattern too big, by the derivation and by a check.
pub(crate) const PATTERN_ROOM_TEXT: &str = ROOM.as_str();

/// `setting` declared again, its variable giving `given`: what the build would read, for the
/// tests of the build settings of the patterns.
#[cfg(test)]
pub(crate) fn declared(
    setting: BuildSetting,
    given: Option<&str>,
) -> Result<BuildSetting, t3dd_base::BuildSettingRefusal> {
    BuildSetting::declare(
        setting.key(),
        setting.variable(),
        given,
        setting.default(),
        setting.bounds(),
    )
}

/// Checks that `setting`, declared again, admits its two bounds and refuses the value just
/// past each, for the tests of the build settings of the patterns.
#[cfg(test)]
pub(crate) fn assert_bounds_hold(setting: BuildSetting) {
    let (least, most) = setting.bounds();
    for admitted in [least, most] {
        let value = declared(setting, Some(&admitted.to_string())).map(|read| read.value());
        assert_eq!(value, Ok(admitted), "{}", setting.key());
    }
    for refused in [least - 1, most + 1] {
        let fault = declared(setting, Some(&refused.to_string())).map_err(|no| no.fault());
        assert_eq!(
            fault,
            Err(t3dd_base::BuildSettingFault::Outside(refused)),
            "{}",
            setting.key()
        );
    }
}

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
    use t3dd_base::BuildSettingFault;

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
    fn build_settings_keep_their_keys_defaults_and_bounds() {
        let program = PROGRAM_CAPACITY_SETTING;
        assert_eq!(
            (program.key(), program.variable()),
            (
                "reflect.pattern.program_capacity",
                "T3DD_REFLECT_PATTERN_PROGRAM_CAPACITY"
            )
        );
        assert_eq!((program.default(), program.bounds()), (256, (16, 65_536)));
        let intervals = INTERVAL_CAPACITY_SETTING;
        assert_eq!(
            (intervals.key(), intervals.variable()),
            (
                "reflect.pattern.interval_capacity",
                "T3DD_REFLECT_PATTERN_INTERVAL_CAPACITY"
            )
        );
        assert_eq!(
            (intervals.default(), intervals.bounds()),
            (256, (16, 65_535))
        );
        // The values this build was compiled with are the values read.
        assert_eq!(u64::try_from(PATTERN_PROGRAM_CAPACITY), Ok(program.value()));
        assert_eq!(
            u64::try_from(PATTERN_INTERVAL_CAPACITY),
            Ok(intervals.value())
        );
    }

    #[test]
    fn build_settings_refuse_a_value_outside_their_bounds() {
        for setting in [PROGRAM_CAPACITY_SETTING, INTERVAL_CAPACITY_SETTING] {
            assert_bounds_hold(setting);
            for text in ["", "+512", " 64", "0x40", "many"] {
                let fault = declared(setting, Some(text)).map_err(|no| no.fault());
                assert_eq!(fault, Err(BuildSettingFault::NotWhole), "{text:?}");
            }
        }
        // The count of the intervals of a class is kept on 16 bits: one more is refused.
        let intervals = INTERVAL_CAPACITY_SETTING;
        assert!(declared(intervals, Some("65535")).is_ok());
        assert!(declared(intervals, Some("65536")).is_err());
    }

    #[test]
    fn a_refused_build_setting_says_its_variable_and_bounds() {
        for (setting, range) in [
            (
                PROGRAM_CAPACITY_SETTING,
                "the build setting `reflect.pattern.program_capacity` \
                 (`T3DD_REFLECT_PATTERN_PROGRAM_CAPACITY`) takes a whole number from 16 to 65536",
            ),
            (
                INTERVAL_CAPACITY_SETTING,
                "the build setting `reflect.pattern.interval_capacity` \
                 (`T3DD_REFLECT_PATTERN_INTERVAL_CAPACITY`) takes a whole number from 16 to 65535",
            ),
        ] {
            let refusal = declared(setting, Some("70000")).map_err(|no| no.message());
            let said = refusal.as_ref().map_err(|message| message.as_str());
            assert!(said.is_err_and(|said| said.starts_with(range)), "{said:?}");
        }
    }
}
