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
//!
//! The reading and compilation of a pattern live in `pattern_syntax.rs`, which the
//! derivation compiles too; this file holds the search.

pub(crate) use crate::pattern_syntax::compile;
use t3dd_base::{BuildSetting, DECIMAL_64_BYTES, KIB, build_setting};

use crate::pattern_syntax::{
    CompiledPattern, Compiler, INTERVAL_CAPACITY_SETTING, Inst, PROGRAM_CAPACITY_SETTING, Refusal,
    Shorthand,
};
pub use crate::pattern_syntax::{
    DEFAULT_PATTERN_INTERVAL_CAPACITY, DEFAULT_PATTERN_PROGRAM_CAPACITY, PATTERN_INDEX_LIMIT,
    PATTERN_INTERVAL_CAPACITY, PATTERN_INTERVAL_CAPACITY_MAX, PATTERN_INTERVAL_CAPACITY_MIN,
    PATTERN_PROGRAM_CAPACITY, PATTERN_PROGRAM_CAPACITY_MAX, PATTERN_PROGRAM_CAPACITY_MIN,
    PatternError, pattern_is_supported,
};

/// Fixed (standard): the characters `.` does not match, and that end a line in the syntax of
/// the pattern (ECMAScript, which JSON Schema takes): line feed, carriage return, line
/// separator, paragraph separator.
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

impl Shorthand {
    fn contains(self, c: char) -> bool {
        match self {
            Self::Digit => c.is_ascii_digit(),
            Self::Word => c.is_ascii_alphanumeric() || c == '_',
            Self::Space => is_pattern_space(c),
        }
    }

    /// Fixed (structure): every shorthand, one per variant.
    const ALL: [Shorthand; 3] = [Self::Digit, Self::Word, Self::Space];
}

impl CompiledPattern {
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
            current.seen = [UNMARKED; PATTERN_PROGRAM_CAPACITY];
            next.seen = [UNMARKED; PATTERN_PROGRAM_CAPACITY];
            0
        }
    };
}

/// The mark of an instruction no round has added.
const UNMARKED: u32 = u32::MAX;

/// The target of a relative jump at `at`.
fn target(at: usize, relative: i16) -> Option<usize> {
    at.checked_add_signed(isize::from(relative))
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

/// Setting default (reflect.pattern.kept_on_stack): the patterns a walk on the stack keeps
/// compiled at once (docs/design/ecs.md, amendment 5 point 6), when the variable of the build
/// `T3DD_REFLECT_PATTERN_KEPT_ON_STACK` is not set.
pub const DEFAULT_PATTERN_KEPT_ON_STACK: u64 = 4;

/// Setting bound (reflect.pattern.kept_on_stack): the least, one pattern kept
/// (docs/design/ecs.md, amendment 25 point 10).
pub const PATTERN_KEPT_ON_STACK_MIN: u64 = 1;

/// Setting bound (reflect.pattern.kept_on_stack): the most patterns kept on the stack of a walk,
/// each a whole compiled program (docs/design/ecs.md, amendment 25 point 10).
pub const PATTERN_KEPT_ON_STACK_MAX: u64 = 64;

/// The build setting `reflect.pattern.kept_on_stack`, read once, at compile time.
const KEPT_ON_STACK_SETTING: BuildSetting = build_setting!(
    "reflect.pattern.kept_on_stack",
    "T3DD_REFLECT_PATTERN_KEPT_ON_STACK",
    DEFAULT_PATTERN_KEPT_ON_STACK,
    PATTERN_KEPT_ON_STACK_MIN,
    PATTERN_KEPT_ON_STACK_MAX
);

/// The most patterns a walk on the stack keeps compiled at once: the build setting
/// `reflect.pattern.kept_on_stack` this build was compiled with (docs/design/reglages.md
/// §3.13), a count, read as a `usize` (its most value, 64, fits every target). A value outside
/// its bounds stops the compilation. It changes only the cost of a walk: a pattern no longer
/// kept is compiled again, with the same verdict.
pub const PATTERN_KEPT_ON_STACK: usize = KEPT_ON_STACK_SETTING.value_usize();

/// Setting default (reflect.pattern.stack_room_bytes): the bytes of stack a thread leaves to a
/// check of patterns, 64 KiB (docs/design/ecs.md, amendment 25 point 14), room for what the
/// defaults of the three capacities hold ([`PATTERN_STACK_BYTES`]), when the variable of the
/// build `T3DD_REFLECT_PATTERN_STACK_ROOM_BYTES` is not set.
pub const DEFAULT_PATTERN_STACK_ROOM_BYTES: u64 = 64 * KIB;

/// Setting bound (reflect.pattern.stack_room_bytes): the least room, 16 KiB
/// (docs/design/ecs.md, amendment 25 point 14).
pub const PATTERN_STACK_ROOM_BYTES_MIN: u64 = 16 * KIB;

/// Setting bound (reflect.pattern.stack_room_bytes): the most room, 512 KiB, under the smallest
/// stack the engine does not set itself, 1 MiB (docs/design/ecs.md, amendment 25 point 14).
pub const PATTERN_STACK_ROOM_BYTES_MAX: u64 = 512 * KIB;

/// The build setting `reflect.pattern.stack_room_bytes`, read once, at compile time.
const STACK_ROOM_SETTING: BuildSetting = build_setting!(
    "reflect.pattern.stack_room_bytes",
    "T3DD_REFLECT_PATTERN_STACK_ROOM_BYTES",
    DEFAULT_PATTERN_STACK_ROOM_BYTES,
    PATTERN_STACK_ROOM_BYTES_MIN,
    PATTERN_STACK_ROOM_BYTES_MAX
);

/// The bytes of stack a thread leaves to a check of patterns: the build setting
/// `reflect.pattern.stack_room_bytes` this build was compiled with, a size, read as a `usize`
/// (its most value, 512 KiB, fits every target). When the patterns hold more
/// ([`PATTERN_STACK_BYTES`]), the compilation stops.
pub const PATTERN_STACK_ROOM_BYTES: usize = STACK_ROOM_SETTING.value_usize();

/// The most bytes a check of bounds holds on the stack for its patterns, as the compiler lays
/// out the types: the kept patterns and the threads of their search, and one compilation (the
/// compiler with the program it builds, the copy of a block a repetition makes, the compiled
/// pattern it gives back); and, for the copies a build may make on the way, one more set of kept
/// patterns and one more compiled pattern. This holds for the profiles the workspace builds
/// with, its dev profile (optimization level 1) and release, as the test of a check at its
/// worst on a stack of exactly this room shows; a build without any optimization (level 0)
/// copies far more, and is not covered. Not counted: the frames of the descent of the compiler of patterns, as deep as the
/// groups nested in a pattern written in the source code. The other walks hold less: the reader
/// keeps its patterns in a box, and `pattern_matches` holds one compiled pattern and one search,
/// which the kept patterns already hold.
pub const PATTERN_STACK_BYTES: usize = size_of::<LazyKeptPatterns>()
    + size_of::<Compiler<'static>>()
    + size_of::<[Inst; PATTERN_PROGRAM_CAPACITY]>()
    + size_of::<Result<CompiledPattern, PatternError>>()
    + size_of::<KeptPatterns>()
    + size_of::<CompiledPattern>();

// The patterns this build was compiled for fit the room a thread leaves them. Widening cast:
// exact, a `usize` is at most 64 bits.
const _: () =
    check_stack_room::<STACK_REFUSAL_BYTES>(PATTERN_STACK_BYTES as u64, STACK_ROOM_SETTING.value());

/// The texts of the refusal of patterns that hold more stack than their room, around the bytes,
/// the three capacities and the room.
const STACK_REFUSAL_OPENING: &str = "the check of a pattern holds ";
const STACK_REFUSAL_CAPACITIES: &str = " bytes of stack with ";
const STACK_REFUSAL_VALUE: &str = " ";
const STACK_REFUSAL_BETWEEN: &str = ", ";
const STACK_REFUSAL_LAST: &str = " and ";
const STACK_REFUSAL_ROOM: &str = ": more than ";

/// The bytes the refusal of patterns that hold more stack than their room takes, each number at
/// its widest.
const STACK_REFUSAL_BYTES: usize = STACK_REFUSAL_OPENING.len()
    + DECIMAL_64_BYTES
    + STACK_REFUSAL_CAPACITIES.len()
    + PROGRAM_CAPACITY_SETTING.key().len()
    + STACK_REFUSAL_VALUE.len()
    + DECIMAL_64_BYTES
    + STACK_REFUSAL_BETWEEN.len()
    + INTERVAL_CAPACITY_SETTING.key().len()
    + STACK_REFUSAL_VALUE.len()
    + DECIMAL_64_BYTES
    + STACK_REFUSAL_LAST.len()
    + KEPT_ON_STACK_SETTING.key().len()
    + STACK_REFUSAL_VALUE.len()
    + DECIMAL_64_BYTES
    + STACK_REFUSAL_ROOM.len()
    + STACK_ROOM_SETTING.key().len()
    + STACK_REFUSAL_VALUE.len()
    + DECIMAL_64_BYTES;

/// The refusal of patterns that hold `bytes` of stack, more than the room `room`: the bytes, the
/// three capacities this build was compiled with and the room.
const fn stack_refusal<const BYTES: usize>(bytes: u64, room: u64) -> Refusal<BYTES> {
    Refusal::new()
        .text(STACK_REFUSAL_OPENING)
        .number(bytes)
        .text(STACK_REFUSAL_CAPACITIES)
        .text(PROGRAM_CAPACITY_SETTING.key())
        .text(STACK_REFUSAL_VALUE)
        .number(PROGRAM_CAPACITY_SETTING.value())
        .text(STACK_REFUSAL_BETWEEN)
        .text(INTERVAL_CAPACITY_SETTING.key())
        .text(STACK_REFUSAL_VALUE)
        .number(INTERVAL_CAPACITY_SETTING.value())
        .text(STACK_REFUSAL_LAST)
        .text(KEPT_ON_STACK_SETTING.key())
        .text(STACK_REFUSAL_VALUE)
        .number(KEPT_ON_STACK_SETTING.value())
        .text(STACK_REFUSAL_ROOM)
        .text(STACK_ROOM_SETTING.key())
        .text(STACK_REFUSAL_VALUE)
        .number(room)
}

/// Stops the compilation when patterns that hold `bytes` of stack do not fit the room `room`.
/// `BYTES` is `STACK_REFUSAL_BYTES`.
const fn check_stack_room<const BYTES: usize>(bytes: u64, room: u64) {
    if bytes > room {
        panic!("{}", stack_refusal::<BYTES>(bytes, room).as_str());
    }
}

/// A few patterns compiled on the stack, for a walk that allocates nothing: a pattern met
/// again is not compiled again while it is kept; past `PATTERN_KEPT_ON_STACK`, the oldest goes. One
/// set of threads serves them all, set up once for the walk.
pub(crate) struct KeptPatterns {
    kept: [Option<Kept>; PATTERN_KEPT_ON_STACK],
    /// The place the next pattern takes.
    next: usize,
    search: Search,
}

impl Default for KeptPatterns {
    fn default() -> Self {
        Self {
            // Each slot by itself: only its tag is written, and the whole is built in place
            // where it is kept (an array of one constant is copied whole, from a template).
            kept: core::array::from_fn(|_| None),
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
        self.next = (at + 1) % PATTERN_KEPT_ON_STACK;
        let (_, compiled) = self.kept[at].insert((pattern, compile(pattern)));
        verdict(compiled, text, &mut self.search)
    }
}

/// The patterns of a walk on the stack, kept from the first pattern met: a walk over values
/// without pattern prepares nothing (the threads of a search are some kilobytes to set up).
pub(crate) struct LazyKeptPatterns(Option<KeptPatterns>);

impl LazyKeptPatterns {
    /// Nothing prepared yet.
    pub(crate) const fn new() -> Self {
        Self(None)
    }

    /// Whether the patterns are prepared: a pattern was met.
    #[cfg(test)]
    pub(crate) fn is_prepared(&self) -> bool {
        self.0.is_some()
    }

    /// The patterns kept compiled, none when nothing is prepared.
    #[cfg(test)]
    pub(crate) fn kept_count(&self) -> usize {
        self.0
            .as_ref()
            .map_or(0, |kept| kept.kept.iter().flatten().count())
    }
}

impl PatternCache for LazyKeptPatterns {
    fn matches(&mut self, pattern: &'static str, text: &str) -> Result<bool, PatternError> {
        self.0
            .get_or_insert_with(KeptPatterns::default)
            .matches(pattern, text)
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
    pcs: [u16; PATTERN_PROGRAM_CAPACITY],
    len: usize,
    /// The round at which each instruction was last added, so that none is added twice.
    seen: [u32; PATTERN_PROGRAM_CAPACITY],
    matched: bool,
    /// The second branches of the splits still to follow while adding: set up once, not
    /// at every addition.
    stack: [u16; PATTERN_PROGRAM_CAPACITY],
}

impl Threads {
    fn new() -> Self {
        Self {
            pcs: [0; PATTERN_PROGRAM_CAPACITY],
            len: 0,
            seen: [UNMARKED; PATTERN_PROGRAM_CAPACITY],
            matched: false,
            stack: [0; PATTERN_PROGRAM_CAPACITY],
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
    use t3dd_base::BuildSettingFault;

    use super::*;
    use crate::pattern_syntax::declared;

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
        // Short enough for the least program capacity the build settings admit.
        let decimal = "^-?[0-9]{1,3}$";
        assert!(found(decimal, "-123"));
        assert!(!found(decimal, "1234"));
        assert!(found("^\\d{2,}$", "42") && !found("^\\d{2,}$", "4"));
        assert!(found("^a{3}$", "aaa") && !found("^a{3}$", "aa"));
        assert!(found("^(a|cd)+$", "acda") && !found("^(a|cd)+$", "acdc"));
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
    fn kept_patterns_and_the_stack_room_keep_their_keys_defaults_and_bounds() {
        let kept = KEPT_ON_STACK_SETTING;
        assert_eq!(
            (kept.key(), kept.variable(), kept.default(), kept.bounds()),
            (
                "reflect.pattern.kept_on_stack",
                "T3DD_REFLECT_PATTERN_KEPT_ON_STACK",
                4,
                (1, 64)
            )
        );
        let room = STACK_ROOM_SETTING;
        assert_eq!(
            (room.key(), room.variable(), room.default(), room.bounds()),
            (
                "reflect.pattern.stack_room_bytes",
                "T3DD_REFLECT_PATTERN_STACK_ROOM_BYTES",
                65_536,
                (16_384, 524_288)
            )
        );
        // The values this build was compiled with are the values read.
        assert_eq!(u64::try_from(PATTERN_KEPT_ON_STACK), Ok(kept.value()));
        assert_eq!(u64::try_from(PATTERN_STACK_ROOM_BYTES), Ok(room.value()));
        for setting in [kept, room] {
            let (least, most) = setting.bounds();
            for admitted in [least, most] {
                let value = declared(setting, Some(&admitted.to_string())).map(|read| read.value());
                assert_eq!(value, Ok(admitted), "{}", setting.key());
            }
            for refused in [least - 1, most + 1] {
                let fault = declared(setting, Some(&refused.to_string())).map_err(|no| no.fault());
                assert_eq!(
                    fault,
                    Err(BuildSettingFault::Outside(refused)),
                    "{}",
                    setting.key()
                );
            }
        }
    }

    #[test]
    fn stack_bytes_are_those_of_the_types() {
        let compiled = size_of::<CompiledPattern>();
        // The program and the intervals of a compiled pattern, laid out by the compiler.
        assert!(
            compiled
                >= PATTERN_PROGRAM_CAPACITY * size_of::<Inst>()
                    + PATTERN_INTERVAL_CAPACITY * size_of::<(char, char)>()
        );
        // The kept patterns hold each a compiled pattern, beside the threads of their search.
        assert!(
            size_of::<LazyKeptPatterns>() >= PATTERN_KEPT_ON_STACK * compiled + size_of::<Search>()
        );
        // The kept patterns, and their copy before they are put in place; a compilation holds
        // the program it builds and the one it gives back, and the slot takes a copy of it.
        assert!(PATTERN_STACK_BYTES >= 2 * size_of::<KeptPatterns>() + 3 * compiled);
        // `pattern_matches`, the other walk on the stack, holds less.
        assert!(size_of::<CompiledPattern>() + size_of::<Search>() <= size_of::<KeptPatterns>());
    }

    /// A room too small for the patterns, in a test.
    const SMALL_ROOM: u64 = 1000;

    /// `PATTERN_STACK_BYTES`, as the refusal writes it.
    fn stack_bytes() -> u64 {
        u64::try_from(PATTERN_STACK_BYTES).unwrap_or(u64::MAX)
    }

    #[test]
    fn patterns_that_outgrow_their_room_are_refused() {
        check_stack_room::<STACK_REFUSAL_BYTES>(stack_bytes(), stack_bytes());
        assert_eq!(
            stack_refusal::<STACK_REFUSAL_BYTES>(stack_bytes(), SMALL_ROOM).as_str(),
            format!(
                "the check of a pattern holds {PATTERN_STACK_BYTES} bytes of stack with \
                 reflect.pattern.program_capacity {PATTERN_PROGRAM_CAPACITY}, \
                 reflect.pattern.interval_capacity {PATTERN_INTERVAL_CAPACITY} and \
                 reflect.pattern.kept_on_stack {PATTERN_KEPT_ON_STACK}: more than \
                 reflect.pattern.stack_room_bytes {SMALL_ROOM}"
            )
        );
        // The widest numbers fit the room the refusal takes.
        let widest = stack_refusal::<STACK_REFUSAL_BYTES>(u64::MAX, u64::MAX);
        assert!(widest.as_str().ends_with(&u64::MAX.to_string()));
    }

    #[test]
    #[should_panic(expected = "bytes of stack with reflect.pattern.program_capacity")]
    fn patterns_that_outgrow_their_room_stop() {
        check_stack_room::<STACK_REFUSAL_BYTES>(stack_bytes(), stack_bytes() - 1);
    }

    #[test]
    fn more_patterns_than_kept_keep_their_verdict() {
        // One pattern more than the walk keeps: the oldest goes, and is compiled again. Each is
        // its rank between the anchors, at most two digits: within the least program capacity
        // the build settings admit.
        let patterns: Vec<&'static str> = (0..=PATTERN_KEPT_ON_STACK)
            .map(|at| &*String::leak(format!("^{at}$")))
            .collect();
        let mut kept = KeptPatterns::default();
        for _ in 0..2 {
            for (at, pattern) in patterns.iter().enumerate() {
                assert_eq!(
                    kept.matches(pattern, &at.to_string()),
                    Ok(true),
                    "{pattern}"
                );
                assert_eq!(kept.matches(pattern, "y"), Ok(false), "{pattern}");
            }
        }
    }

    #[test]
    fn no_exponential_search() {
        // A pattern that makes a search by trial and error take exponential time.
        let text = "a".repeat(10_000);
        assert_eq!(pattern_matches("^(a*)*b$", &text), Ok(false));
        assert_eq!(pattern_matches("^(a|aa)+$", &text), Ok(true));
    }
}
