//! The patterns of texts (`#[reflect(pattern = "…")]`), checked while a value is read.
//!
//! A pattern is written in the syntax of the regular expressions of JSON Schema, which
//! the schemas of the commands carry as is, and has their meaning: it is **searched** in
//! the text, anchored only by `^` and `$`. This crate checks the subset below, the one the
//! fields of the engine need; the derivation refuses any other pattern
//! (`pattern_is_supported`):
//!
//! - characters, `.` (any but a line terminator), classes `[a-z_]`, `[^…]`, the
//!   shorthands `\d`, `\w`, `\s` and their negations, inside or outside a class;
//! - escapes of a punctuation character (`\.`, `\-`…) and `\n`, `\r`, `\t`, `\f`, `\v`;
//! - groups `(…)` and `(?:…)`, alternatives `|`, anchors `^` and `$`;
//! - repetitions `*`, `+`, `?`, `{n}`, `{n,}`, `{n,m}`, greedy or lazy (the same verdict).
//!
//! Left out: back references, look-around, word boundaries, classes of properties,
//! escapes by code. The check simulates every path of the pattern at once, one character
//! at a time: its time grows with the length of the text times the size of the pattern,
//! never exponentially, whatever text a command receives. It allocates nothing.

/// The most instructions a compiled pattern holds, its repetitions unrolled: a structural
/// bound of the checker, which lives on the stack. A pattern that needs more is refused as
/// unsupported, by the derivation, before any value is read.
const PROGRAM_CAPACITY: usize = 256;

/// The characters `.` does not match, and that end a line in the syntax of the pattern:
/// line feed, carriage return, line separator, paragraph separator.
const LINE_TERMINATORS: [char; 4] = ['\n', '\r', '\u{2028}', '\u{2029}'];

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
    /// More instructions than the checker holds, once unrolled.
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
    /// A class, by the bytes of its body in the pattern.
    Class {
        start: u16,
        end: u16,
        negated: bool,
    },
    Split(i16, i16),
    Jump(i16),
    Start,
    End,
    Match,
}

/// A compiled pattern, on the stack.
struct Program {
    insts: [Inst; PROGRAM_CAPACITY],
    len: usize,
}

impl Program {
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
}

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
    program: Program,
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
                let inst = match escape(escaped).ok_or(PatternError::Unsupported)? {
                    Escaped::Char(c) => Inst::Char(c),
                    Escaped::Shorthand(class, negated) => Inst::Shorthand { class, negated },
                };
                self.program.push(inst)?;
            }
            '*' | '+' | '?' | '{' | ')' | '|' => return Err(PatternError::Unsupported),
            other => self.program.push(Inst::Char(other))?,
        }
        Ok(true)
    }

    fn class(&mut self) -> Result<(), PatternError> {
        let negated = self.eat('^');
        let start = self.at;
        let mut escaped = false;
        let end = loop {
            let c = self.next().ok_or(PatternError::Unsupported)?;
            match (escaped, c) {
                (true, _) => escaped = false,
                (false, '\\') => escaped = true,
                (false, ']') => break self.at - 1,
                _ => {}
            }
        };
        let body = &self.pattern[start..end];
        // Read once, to refuse a body outside the subset before any text.
        class_contains(body, '\0').ok_or(PatternError::Unsupported)?;
        let start = u16::try_from(start).map_err(|_| PatternError::TooComplex)?;
        let end = u16::try_from(end).map_err(|_| PatternError::TooComplex)?;
        self.program.push(Inst::Class {
            start,
            end,
            negated,
        })
    }
}

/// What an escape stands for, or one element of the body of a class.
enum Escaped {
    Char(char),
    Shorthand(Shorthand, bool),
}

/// The meaning of `\c`; `None` outside the subset.
fn escape(c: char) -> Option<Escaped> {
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
        punctuation if punctuation.is_ascii_punctuation() => Escaped::Char(punctuation),
        _ => return None,
    })
}

/// Reads the next element of a class body: a character or a shorthand, as an escape
/// stands for.
fn class_atom(chars: &mut core::iter::Peekable<core::str::Chars<'_>>) -> Option<Option<Escaped>> {
    let Some(c) = chars.next() else {
        return Some(None);
    };
    if c != '\\' {
        return Some(Some(Escaped::Char(c)));
    }
    let escaped = chars.next()?;
    escape(escaped).map(Some)
}

/// Whether the class body `body` holds `c`; `None` when the body is outside the subset.
fn class_contains(body: &str, c: char) -> Option<bool> {
    let mut chars = body.chars().peekable();
    let mut found = false;
    while let Some(atom) = class_atom(&mut chars)? {
        match atom {
            Escaped::Shorthand(class, negated) => found |= class.contains(c) != negated,
            Escaped::Char(low) => {
                let mut ahead = chars.clone();
                let is_range = ahead.next() == Some('-') && ahead.peek().is_some();
                if is_range {
                    chars.next();
                    let Escaped::Char(high) = class_atom(&mut chars)?? else {
                        return None;
                    };
                    if high < low {
                        return None;
                    }
                    found |= (low..=high).contains(&c);
                } else {
                    found |= low == c;
                }
            }
        }
    }
    Some(found)
}

/// Compiles `pattern`.
fn compile(pattern: &str) -> Result<Program, PatternError> {
    let mut compiler = Compiler {
        pattern,
        at: 0,
        program: Program {
            insts: [Inst::Match; PROGRAM_CAPACITY],
            len: 0,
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
            seen: [u32::MAX; PROGRAM_CAPACITY],
            matched: false,
            stack: [0; PROGRAM_CAPACITY],
        }
    }

    /// Adds `pc` and every instruction reached from it without reading a character.
    fn add(&mut self, program: &Program, pc: usize, round: u32, at_start: bool, at_end: bool) {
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

/// Whether the instruction `inst` reads `c`.
fn reads(pattern: &str, inst: Inst, c: char) -> bool {
    match inst {
        Inst::Char(expected) => expected == c,
        Inst::Any => !LINE_TERMINATORS.contains(&c),
        Inst::Shorthand { class, negated } => class.contains(c) != negated,
        Inst::Class {
            start,
            end,
            negated,
        } => {
            let body = &pattern[usize::from(start)..usize::from(end)];
            class_contains(body, c).is_some_and(|found| found != negated)
        }
        _ => false,
    }
}

/// Whether `pattern` is found in `text`. A pattern outside the subset is refused.
pub fn pattern_matches(pattern: &str, text: &str) -> Result<bool, PatternError> {
    let program = compile(pattern)?;
    // Found only from the start of the text: once no thread is alive, the rest is not read.
    let anchored = program.insts[0] == Inst::Start;
    let mut current = Threads::new();
    let mut next = Threads::new();
    let mut round = 0u32;
    let mut chars = text.chars();
    let mut at_start = true;
    loop {
        let c = chars.next();
        let at_end = c.is_none();
        // The search may start at every position.
        current.add(&program, 0, round, at_start, at_end);
        if current.matched {
            return Ok(true);
        }
        if anchored && !at_start && current.len == 0 {
            return Ok(false);
        }
        let Some(c) = c else {
            return Ok(false);
        };
        round += 1;
        let following_is_end = chars.as_str().is_empty();
        next.len = 0;
        next.matched = false;
        for &pc in &current.pcs[..current.len] {
            let pc = usize::from(pc);
            if reads(pattern, program.insts[pc], c) {
                next.add(&program, pc + 1, round, false, following_is_end);
            }
        }
        core::mem::swap(&mut current, &mut next);
        at_start = false;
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
        assert!(found("^.$", "é") && !found("^.$", "\n"));
        assert!(found("^a+?$", "aaa"));
        assert!(found("^[a-]$", "-") && found("^[-a]$", "-"));
        assert!(found("^a\\.b$", "a.b") && !found("^a\\.b$", "axb"));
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
            "[z-a]",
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
