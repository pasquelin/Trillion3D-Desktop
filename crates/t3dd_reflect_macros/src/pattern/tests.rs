//! The proofs of the compiler of patterns: the automaton gives the verdict of the reference
//! search on every pattern of a corpus and every text of an alphabet up to a length, the subset
//! and the limits are kept, each refusal says what to write, and the tables have their form.

use t3dd_base::{BuildSetting, BuildSettingFault, BuildSettingRefusal};

use super::automaton::{Tables, tables};
use super::syntax::{Inst, PATTERN_INTERVALS_MOST, Program, Shorthand, compile};
use super::tables::{
    DEAD_ROW, END_COLUMNS, FOUND_ROW, PATTERN_PROGRAM_CAPACITY, PATTERN_PROGRAM_CAPACITY_MAX,
    PATTERN_PROGRAM_CAPACITY_MIN, PATTERN_TABLE_ENTRIES_MOST, PROGRAM_CAPACITY_SETTING, search,
};
use super::utf8::char_set;
use super::{PatternError, compiled, pattern_expression, program_needs, program_refusal, refusal};

/// Whether the tables find their pattern in `text`, by the search the reflection ships.
fn found(tables: &Tables, text: &str) -> bool {
    search(
        &tables.classes,
        &tables.next,
        tables.start,
        tables.stride,
        text.as_bytes(),
    )
}

/// The reference search: every path of the program at once, one character at a time, each
/// instruction once per position.
mod reference {
    use super::{Inst, Program, Shorthand};

    /// The characters `.` does not match.
    const LINE_TERMINATORS: [char; 4] = ['\n', '\r', '\u{2028}', '\u{2029}'];

    /// The white space of `\s`.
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

    fn contains(class: Shorthand, c: char) -> bool {
        match class {
            Shorthand::Digit => c.is_ascii_digit(),
            Shorthand::Word => c.is_ascii_alphanumeric() || c == '_',
            Shorthand::Space => is_pattern_space(c),
        }
    }

    /// Whether the instruction `inst` reads `c`.
    fn reads(program: &Program, inst: Inst, c: char) -> bool {
        match inst {
            Inst::Char(expected) => expected == c,
            Inst::Any => !LINE_TERMINATORS.contains(&c),
            Inst::Shorthand { class, negated } => contains(class, c) != negated,
            Inst::Class {
                first,
                count,
                shorthands,
                negated_shorthands,
                negated,
            } => {
                let first = usize::from(first);
                let intervals = &program.intervals[first..first + usize::from(count)];
                let in_shorthands = Shorthand::ALL.iter().any(|&class| {
                    (shorthands & class.bit() != 0 && contains(class, c))
                        || (negated_shorthands & class.bit() != 0 && !contains(class, c))
                });
                let found = intervals
                    .iter()
                    .any(|&(low, high)| (low..=high).contains(&c))
                    || in_shorthands;
                found != negated
            }
            _ => false,
        }
    }

    /// The instructions alive at one position of the text, each once.
    struct Threads {
        pcs: Vec<usize>,
        seen: Vec<bool>,
        matched: bool,
    }

    impl Threads {
        fn new(len: usize) -> Self {
            Self {
                pcs: Vec::new(),
                seen: vec![false; len],
                matched: false,
            }
        }

        fn clear(&mut self) {
            self.pcs.clear();
            self.seen.fill(false);
            self.matched = false;
        }

        /// Adds `pc` and every instruction reached from it without reading a character.
        fn add(&mut self, program: &Program, pc: usize, at_start: bool, at_end: bool) {
            let mut pending = vec![pc];
            while let Some(pc) = pending.pop() {
                let Some(seen) = self.seen.get_mut(pc) else {
                    continue;
                };
                if *seen {
                    continue;
                }
                *seen = true;
                let target = |relative: i16| pc.checked_add_signed(isize::from(relative));
                match program.insts[pc] {
                    Inst::Jump(relative) => pending.extend(target(relative)),
                    Inst::Split(first, second) => {
                        pending.extend(target(second));
                        pending.extend(target(first));
                    }
                    Inst::Start => pending.extend(at_start.then_some(pc + 1)),
                    Inst::End => pending.extend(at_end.then_some(pc + 1)),
                    Inst::Match => self.matched = true,
                    _ => self.pcs.push(pc),
                }
            }
        }
    }

    /// Whether the program is found in `text`, searched from every position.
    pub(super) fn searched(program: &Program, text: &str) -> bool {
        let len = program.insts.len();
        let (mut current, mut next) = (Threads::new(len), Threads::new(len));
        let mut chars = text.chars();
        let mut at_start = true;
        loop {
            let c = chars.next();
            current.add(program, 0, at_start, c.is_none());
            if current.matched {
                return true;
            }
            let Some(c) = c else {
                return false;
            };
            let following_is_end = chars.as_str().is_empty();
            next.clear();
            for &pc in &current.pcs {
                if reads(program, program.insts[pc], c) {
                    next.add(program, pc + 1, false, following_is_end);
                }
            }
            core::mem::swap(&mut current, &mut next);
            at_start = false;
        }
    }
}

/// The patterns of the corpus: those of the tests of the reflection and of the fields of the
/// engine, and the corners of the meaning of a search.
const CORPUS: &[&str] = &[
    // The tests of the search.
    "a",
    "^a",
    "^c",
    "t$",
    "^ca$",
    "",
    "^$",
    "^[a-z][a-z0-9_]*(\\.[a-z][a-z0-9_]*)*$",
    "^-?[0-9]{1,3}$",
    "^\\d{2,}$",
    "^a{3}$",
    "^(a|cd)+$",
    "^(?:x|y)?z$",
    "^[^0-9]+$",
    "^\\w+\\s\\w+$",
    "^[\\w-]+$",
    "^[\\D]+$",
    "^.$",
    "^a+?$",
    "^[a-]$",
    "^[-a]$",
    "^[a\\-z]$",
    "^a\\.b$",
    "^\\/\\{\\}\\]$",
    "^[}{[]+$",
    "^(a*)*b$",
    "^(a|aa)+$",
    "^[a-c]{2}\\d$",
    "^x$",
    "^b",
    // The fields of the engine and of its tests.
    "^[a-z]+$",
    "^[a-z_]+$",
    "^[^/:]+$",
    "^a$",
    "^-?[0-9]{1,19}$",
    // The corners: anchors out of place, an alternative ended by `$`, any character, classes
    // negated, the shorthands and their negations, characters past ASCII.
    "$^",
    "^",
    "$",
    "a$|^b",
    "(^a|b)c",
    "x*$",
    ".",
    "^.+$",
    "[^a]",
    "^[^a]*$",
    "\\s",
    "\\S",
    "^\\s*$",
    "^\\S+$",
    "\\d",
    "\\D",
    "\\w",
    "\\W",
    "[\\s\\S]",
    "^[^\\s]$",
    "^[\\S\\d]$",
    "^[^\\W_]+$",
    "é",
    "^[é-ü]+$",
    "^[^é]$",
    "😀",
    "^[😀-😂]$",
    "^[a😀]+$",
    "€+",
    "\\n",
    "\\r\\n",
    "^[\\t-\\r]$",
    "[.]",
    "(?:)",
    "()",
    "a{0}",
    "^a{0,2}b",
    "a{2,}b",
];

/// The characters of the texts: ASCII, characters of two, three and four bytes in UTF-8, the
/// four ends of line and spaces of `\s` past ASCII.
const ALPHABET: &[char] = &[
    'a', 'b', 'c', 'x', 'z', 'A', '0', '_', '-', '.', ' ', '/', '}', '\t', 'é', 'ü', '€', '😀',
    '\n', '\r', '\u{2028}', '\u{2029}', '\u{A0}', '\u{3000}', '\u{FEFF}',
];

/// The longest text of the alphabet the corpus is searched in, every text up to it.
const LONGEST_TEXT: u32 = 3;

/// Texts past the alphabet's length: those of the tests of the search, and long ones.
fn longer_texts() -> Vec<String> {
    let mut texts: Vec<String> = [
        "cat",
        "menu",
        "menu.start",
        "a1.b_2.c",
        "Menu",
        "menu.",
        ".menu",
        "menu..a",
        "a-b",
        "-123",
        "1234",
        "acda",
        "acdc",
        "hello world",
        "a-b_c",
        "aaaa",
        "a.b",
        "/{}]",
        "}{[",
        "ab1",
        "cc9",
        "ad1",
        "-9223372036854775808",
        "18446744073709551615",
        "ééé😀😀",
        "a\r\nb",
    ]
    .map(String::from)
    .to_vec();
    texts.extend([
        "a".repeat(64),
        "é".repeat(32),
        "😀".repeat(16),
        format!("{}b", "a".repeat(40)),
    ]);
    texts
}

/// Every text of `ALPHABET` up to `LONGEST_TEXT` characters, the empty one first.
fn alphabet_texts() -> Vec<String> {
    let mut texts = vec![String::new()];
    let mut last = vec![String::new()];
    for _ in 0..LONGEST_TEXT {
        let grown: Vec<String> = last
            .iter()
            .flat_map(|text| {
                ALPHABET.iter().map(move |&c| {
                    let mut grown = text.clone();
                    grown.push(c);
                    grown
                })
            })
            .collect();
        texts.extend(grown.iter().cloned());
        last = grown;
    }
    texts
}

/// The program of `pattern`, with the room of the build setting
/// `reflect.pattern.program_capacity` at its most, whatever its value in this build: the proofs
/// that hold the automaton to the search and to its table, not to the room the build gives.
fn program(pattern: &str) -> Result<Program, String> {
    let widest =
        usize::try_from(PATTERN_PROGRAM_CAPACITY_MAX).map_err(|error| error.to_string())?;
    compile(pattern, widest).map_err(|error| format!("{pattern}: {error:?}"))
}

#[test]
fn the_automaton_gives_every_verdict_of_the_search() -> Result<(), String> {
    let mut texts = alphabet_texts();
    texts.extend(longer_texts());
    for &pattern in CORPUS {
        let program = program(pattern)?;
        let tables = tables(&program).map_err(|error| format!("{pattern}: {error:?}"))?;
        for text in &texts {
            assert_eq!(
                found(&tables, text),
                reference::searched(&program, text),
                "{pattern:?} in {text:?}"
            );
        }
    }
    Ok(())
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
            compiled(refused, PATTERN_PROGRAM_CAPACITY).err(),
            Some(PatternError::Unsupported),
            "{refused}"
        );
    }
}

/// Groups nested far deeper than the stack of the compiler would hold, were each read by a
/// call of its own.
const DEEP_NESTING: usize = 100_000;

/// The tables of `pattern` at the capacity of this build, as values one can compare.
fn table_values(pattern: &str) -> Result<(Vec<u8>, Vec<u16>, u16, u16), PatternError> {
    compiled(pattern, PATTERN_PROGRAM_CAPACITY).map(|tables| {
        (
            tables.classes.to_vec(),
            tables.next,
            tables.start,
            tables.stride,
        )
    })
}

#[test]
fn a_pattern_nested_deep_or_counted_past_any_number_meets_the_ordinary_refusals() {
    // A group adds no instruction: nested however deep, it is read without recursion, the
    // same pattern as its content alone, or refused as any other pattern is, at its text.
    let opened = "(".repeat(DEEP_NESTING);
    let nested = format!("{opened}a{}", ")".repeat(DEEP_NESTING));
    assert!(table_values(&nested).is_ok_and(|nested| table_values("a") == Ok(nested)));
    let unclosed = format!("{opened}a");
    assert_eq!(
        table_values(&unclosed).err(),
        Some(PatternError::Unsupported)
    );
    let literal = syn::LitStr::new(&unclosed, proc_macro2::Span::call_site());
    let refused = pattern_expression(&quote::quote!(::t3dd_reflect), &literal, "this pattern")
        .map(|_| ())
        .map_err(|error| error.to_string());
    assert!(
        refused
            .as_ref()
            .is_err_and(|message| message.starts_with("this pattern is outside the subset")),
        "{refused:?}"
    );
    // A count past any number a `usize` holds: refused for the room of its program, as any
    // count too large is; an empty block repeated stays empty; counts out of order stay
    // outside the subset, however long.
    let past_any = format!("{}0", usize::MAX);
    for refused in [format!("a{{{past_any}}}"), format!("a{{0,{past_any}}}")] {
        assert_eq!(
            table_values(&refused).err(),
            Some(PatternError::Program),
            "{refused}"
        );
    }
    assert!(table_values(&format!("x(?:){{{past_any}}}")).is_ok());
    let out_of_order = format!("a{{{past_any}1,{past_any}}}");
    assert_eq!(
        table_values(&out_of_order).err(),
        Some(PatternError::Unsupported)
    );
}

#[test]
fn a_refusal_gives_the_instructions_a_pattern_needs() {
    // Each optional repetition a split and its character, and one instruction to end.
    assert_eq!(program_needs("a{0,99}"), Ok(Some(199)));
    let said = refusal(PatternError::Program, "a{0,99}", "this pattern");
    assert!(
        said.starts_with("this pattern needs 199 instructions once its repetitions are unrolled"),
        "{said}"
    );
    // A repetition of none takes its block away once compiled, but the capacity held it first.
    assert_eq!(program_needs("(?:a{200}){0}b"), Ok(Some(200)));
    assert!(compiled("(?:a{200}){0}b", 199).is_err());
    assert!(compiled("(?:a{200}){0}b", 200).is_ok());
    // More than any value admits: the pattern to simplify, not a value to raise to.
    assert_eq!(program_needs("a{70000}"), Ok(None));
    let beyond = refusal(PatternError::Program, "a{70000}", "this pattern");
    assert!(
        beyond.contains("simplify it") && !beyond.contains("raise"),
        "{beyond}"
    );
    // Read in full, a pattern refused for another reason says that reason.
    assert_eq!(program_needs("\\x09"), Err(PatternError::Unsupported));
    let outside = refusal(PatternError::Program, "\\x09", "this pattern");
    assert!(
        outside.starts_with("this pattern is outside the subset the reflection checks"),
        "{outside}"
    );
}

#[test]
fn a_pattern_fills_its_program_capacity() {
    // Each optional repetition a split and its character, and one instruction to end: an
    // automaton of a few states, whatever the count.
    let most = (PATTERN_PROGRAM_CAPACITY - 1) / 2;
    let fits = format!("a{{0,{most}}}");
    let huge = format!("a{{0,{}}}", most + 1);
    assert!(compiled(&fits, PATTERN_PROGRAM_CAPACITY).is_ok());
    assert_eq!(
        compiled(&huge, PATTERN_PROGRAM_CAPACITY).err(),
        Some(PatternError::Program)
    );
}

#[test]
fn a_jump_past_sixteen_bits_is_refused_as_a_program_too_big() {
    // Room past any value of the build setting, which no build gives: a loop whose jump back
    // spans more than 16 signed bits reach is refused as a program too big, never a panic.
    let past = i32::from(i16::MAX) + 1;
    assert_eq!(
        compile(&format!("(?:a{{{past}}})*"), usize::MAX).err(),
        Some(PatternError::Program)
    );
}

#[test]
fn a_class_past_the_intervals_of_its_program_is_refused_not_read_empty() {
    // No program writes it: a class whose intervals its program does not hold.
    let class = Inst::Class {
        first: 1,
        count: 1,
        shorthands: 0,
        negated_shorthands: 0,
        negated: false,
    };
    assert_eq!(
        char_set(class, &[('a', 'z')]).err(),
        Some(PatternError::Intervals)
    );
}

#[test]
fn an_automaton_past_its_table_is_refused() -> Result<(), String> {
    // An `a` some characters before the end of the text: even minimal, the automaton remembers
    // each of the last characters, twice as many states for each one more.
    let program_of = |count: usize| program(&format!("a[ab]{{{count}}}$"));
    assert!(tables(&program_of(4)?).is_ok());
    assert_eq!(tables(&program_of(16)?).err(), Some(PatternError::Table));
    Ok(())
}

#[test]
fn each_refusal_says_what_to_write() -> Result<(), String> {
    // The room of the build setting at its most, whatever its value in this build: the limits
    // no setting moves.
    let capacity =
        usize::try_from(PATTERN_PROGRAM_CAPACITY_MAX).map_err(|error| error.to_string())?;
    let said = |pattern: &str| match compiled(pattern, capacity) {
        Ok(_) => Err(format!("`{pattern}` was admitted")),
        Err(error) => Ok(refusal(error, pattern, "this pattern")),
    };
    let holds = |text: &str, part: &str| {
        if text.contains(part) {
            Ok(())
        } else {
            Err(format!("`{part}` is not in: {text}"))
        }
    };
    // Past its table while it is built, though its finished table would be small; anchored at
    // its start, the same pattern is admitted.
    let table = said("a[ab]{16}")?;
    holds(
        &table,
        &format!(
            "this pattern makes an automaton of more than {PATTERN_TABLE_ENTRIES_MOST} entries \
             in its table while it is built, before it is made minimal"
        ),
    )?;
    holds(
        &table,
        "anchor it at its start with `^`, or write fewer counted repetitions",
    )?;
    assert!(compiled("^a[ab]{16}", capacity).is_ok());
    // More intervals in its classes than an index reaches.
    let intervals = said(&format!("[{}]", "a".repeat(PATTERN_INTERVALS_MOST + 1)))?;
    holds(
        &intervals,
        &format!("this pattern holds more than {PATTERN_INTERVALS_MOST} intervals in its classes"),
    )?;
    holds(
        &intervals,
        "write its classes with fewer characters and ranges",
    )?;
    // Outside the subset: all the subset admits, the escapes of a character among it.
    let outside = said("\\x09")?;
    holds(
        &outside,
        "this pattern is outside the subset the reflection checks",
    )?;
    holds(&outside, "`\\n` `\\r` `\\t` `\\f` `\\v`, `\\-` in a class")?;
    // Past the room of its program: the value to raise the setting to while one admits the
    // pattern, the pattern to simplify when none does.
    let under = program_refusal("this pattern", Some(200), PATTERN_PROGRAM_CAPACITY_MIN);
    holds(
        &under,
        &format!(
            "this pattern needs 200 instructions once its repetitions are unrolled, more than \
             the {PATTERN_PROGRAM_CAPACITY_MIN} of this build"
        ),
    )?;
    holds(
        &under,
        &format!(
            "raise the build setting `reflect.pattern.program_capacity` \
             (`T3DD_REFLECT_PATTERN_PROGRAM_CAPACITY`, compiled at \
             {PATTERN_PROGRAM_CAPACITY_MIN}, at most {PATTERN_PROGRAM_CAPACITY_MAX}) to 200 or \
             more"
        ),
    )?;
    let at_most = program_refusal("this pattern", None, PATTERN_PROGRAM_CAPACITY_MAX);
    holds(
        &at_most,
        &format!(
            "this pattern needs more than {PATTERN_PROGRAM_CAPACITY_MAX} instructions once its \
             repetitions are unrolled, the most the build setting \
             `reflect.pattern.program_capacity` (`T3DD_REFLECT_PATTERN_PROGRAM_CAPACITY`, \
             compiled at {PATTERN_PROGRAM_CAPACITY_MAX}) admits: simplify it, with fewer \
             repetitions"
        ),
    )?;
    assert!(!at_most.contains("raise"), "{at_most}");
    Ok(())
}

#[test]
fn special_states_come_first_and_the_automaton_is_minimal() -> Result<(), String> {
    let tables_of = |pattern: &str| {
        compiled(pattern, PATTERN_PROGRAM_CAPACITY).map_err(|error| format!("{error:?}"))
    };
    // A lowercase word, whole: the dead, the found, the start, and a word read.
    let word = tables_of("^[a-z]+$")?;
    let stride = usize::from(word.stride);
    // Lowercase letters, any other byte, and the end of the text.
    assert_eq!(stride, 2 + END_COLUMNS);
    assert_eq!(word.next.len(), 4 * stride);
    for (row, rank) in [
        (DEAD_ROW, DEAD_ROW * stride),
        (FOUND_ROW, FOUND_ROW * stride),
    ] {
        let rank = u16::try_from(rank).map_err(|error| error.to_string())?;
        let row = &word.next[row * stride..(row + 1) * stride];
        assert!(row.iter().all(|&next| next == rank), "{row:?}");
    }
    assert_eq!(usize::from(word.start), 2 * stride);
    assert!(word.classes[usize::from(b'a')] == word.classes[usize::from(b'z')]);
    assert!(word.classes[usize::from(b'a')] != word.classes[usize::from(b'A')]);
    // One character searched anywhere: the start and the start taken up again are one state.
    let one = tables_of("a")?;
    assert_eq!(one.next.len(), 3 * usize::from(one.stride));
    // Found before anything is read: the start is the found state.
    let empty = tables_of("")?;
    assert_eq!(
        usize::from(empty.start),
        FOUND_ROW * usize::from(empty.stride)
    );
    Ok(())
}

#[test]
fn the_same_pattern_gives_the_same_tables() -> Result<(), String> {
    let reflection = quote::quote!(::t3dd_reflect);
    let pattern: syn::LitStr = syn::parse_quote!("^[a-z][a-z0-9_]*(\\.[a-z][a-z0-9_]*)*$");
    let written = || {
        pattern_expression(&reflection, &pattern, "this pattern")
            .map(|code| code.to_string())
            .map_err(|error| error.to_string())
    };
    assert_eq!(written()?, written()?);
    Ok(())
}

/// `setting` declared again, its variable giving `given`: what the build would read.
fn declared(
    setting: BuildSetting,
    given: Option<&str>,
) -> Result<BuildSetting, BuildSettingRefusal> {
    BuildSetting::declare(
        setting.key(),
        setting.variable(),
        given,
        setting.default(),
        setting.bounds(),
    )
}

#[test]
fn the_program_capacity_keeps_its_key_default_and_bounds() {
    let program = PROGRAM_CAPACITY_SETTING;
    assert_eq!(
        (program.key(), program.variable()),
        (
            "reflect.pattern.program_capacity",
            "T3DD_REFLECT_PATTERN_PROGRAM_CAPACITY"
        )
    );
    assert_eq!((program.default(), program.bounds()), (256, (165, 4_096)));
    // The value this build was compiled with is the value read.
    assert_eq!(u64::try_from(PATTERN_PROGRAM_CAPACITY), Ok(program.value()));
}

#[test]
fn build_settings_refuse_a_value_outside_their_bounds() {
    let setting = PROGRAM_CAPACITY_SETTING;
    let (least, most) = setting.bounds();
    for admitted in [least, most] {
        let value = declared(setting, Some(&admitted.to_string())).map(|read| read.value());
        assert_eq!(value, Ok(admitted));
    }
    for refused in [least - 1, most + 1] {
        let fault = declared(setting, Some(&refused.to_string())).map_err(|no| no.fault());
        assert_eq!(fault, Err(BuildSettingFault::Outside(refused)));
    }
    for text in ["", "+512", " 64", "0x40", "many"] {
        let fault = declared(setting, Some(text)).map_err(|no| no.fault());
        assert_eq!(fault, Err(BuildSettingFault::NotWhole), "{text:?}");
    }
}

#[test]
fn a_refused_build_setting_says_its_variable_and_bounds() {
    let refusal = declared(PROGRAM_CAPACITY_SETTING, Some("70000")).map_err(|no| no.message());
    let said = refusal.as_ref().map_err(|message| message.as_str());
    assert!(
        said.is_err_and(|said| said.starts_with(
            "the build setting `reflect.pattern.program_capacity` \
             (`T3DD_REFLECT_PATTERN_PROGRAM_CAPACITY`) takes a whole number from 165 to 4096"
        )),
        "{said:?}"
    );
}

/// Fixed (format): the attribute whose `pattern = "…"` gives the pattern of a field.
const REFLECT_ATTRIBUTE: &str = "reflect";

/// Fixed (format): the key of that attribute that gives the pattern.
const PATTERN_KEY: &str = "pattern";

/// Fixed (format): the macro that compiles a pattern written by hand.
const TEXT_PATTERN_MACRO: &str = "text_pattern";

/// Fixed (structure): the folder of the crates of the engine, beside this crate.
const CRATES_FOLDER: &str = "..";

/// Fixed (structure): the folders a crate keeps its code and its tests in.
const CODE_FOLDERS: &[&str] = &["src", "tests", "benches", "examples"];

/// The patterns `tokens` writes, at any depth: the text of a `pattern = "…"` inside
/// `reflect(…)`, and the literal given to `text_pattern!`.
fn patterns_in(tokens: proc_macro2::TokenStream, inside_reflect: bool, found: &mut Vec<String>) {
    use proc_macro2::TokenTree;
    let trees: Vec<TokenTree> = tokens.into_iter().collect();
    for (at, tree) in trees.iter().enumerate() {
        let next = |step: usize| trees.get(at + step);
        match tree {
            TokenTree::Ident(name) if inside_reflect && name == PATTERN_KEY => {
                if let (Some(TokenTree::Punct(mark)), Some(TokenTree::Literal(text))) =
                    (next(1), next(2))
                    && mark.as_char() == '='
                    && let syn::Lit::Str(text) = syn::Lit::new(text.clone())
                {
                    found.push(text.value());
                }
            }
            TokenTree::Ident(name) if name == TEXT_PATTERN_MACRO => {
                if let (Some(TokenTree::Punct(mark)), Some(TokenTree::Group(call))) =
                    (next(1), next(2))
                    && mark.as_char() == '!'
                    && let Some(TokenTree::Literal(text)) = call.stream().into_iter().next()
                    && let syn::Lit::Str(text) = syn::Lit::new(text)
                {
                    found.push(text.value());
                }
            }
            TokenTree::Group(group) => {
                let reflect = at
                    .checked_sub(1)
                    .and_then(|before| trees.get(before))
                    .is_some_and(|before| {
                        matches!(before, TokenTree::Ident(name) if name == REFLECT_ATTRIBUTE)
                    });
                patterns_in(group.stream(), reflect, found);
            }
            _ => {}
        }
    }
}

/// The files of Rust of the crate in `member`, under those of `folders` it has: a crate may have no
/// benches, but a folder it has that cannot be read is an error, never a folder without files.
fn code_of(member: &std::path::Path, folders: &[&str]) -> Result<Vec<std::path::PathBuf>, String> {
    let mut files = Vec::new();
    if !member.is_dir() {
        // A file the system left among the crates.
        return Ok(files);
    }
    for folder in folders {
        let folder = member.join(folder);
        let said = |error: std::io::Error| format!("{}: {error}", folder.display());
        if folder.try_exists().map_err(said)? {
            files.extend(t3dd_base::test_support::rust_files(&folder).map_err(said)?);
        }
    }
    Ok(files)
}

/// A folder a crate has not is passed over, and one that cannot be read fails the test that reads
/// it. Fault seen failing: the folder that cannot be read passed in silence, its patterns never
/// measured.
#[test]
fn a_folder_absent_is_passed_and_one_unreadable_is_not() {
    let own = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    assert_eq!(code_of(own, &["no_such_folder"]), Ok(Vec::new()));
    let file = own.join("Cargo.toml");
    assert_eq!(code_of(&file, &["src"]), Ok(Vec::new()), "no crate");
    assert!(code_of(own, &["src"]).is_ok_and(|files| !files.is_empty()));
    // A file in the place of a folder: the system refuses to list it, for every user.
    assert!(code_of(own, &["Cargo.toml"]).is_err());
}

/// The least capacity of the program, `PATTERN_PROGRAM_CAPACITY_MIN`, is the measure of the
/// longest pattern of the engine: each pattern a crate of the engine writes, in its code or its
/// tests, compiles at it, and the longest needs it all. This crate is passed over, its tests write
/// patterns made to be refused; so is a pattern refused at the most room, made to be refused too.
/// A longer pattern fails here, in whatever crate it is: the bound then rises to its measure.
/// Fault seen failing: at a bound of 164, the shape of the cursor of a window needs 165.
#[test]
fn the_least_capacity_is_the_longest_pattern_of_the_engine() -> Result<(), String> {
    let manifest = std::path::Path::new(env!("CARGO_MANIFEST_DIR"));
    let crates = manifest.join(CRATES_FOLDER);
    let own = manifest.canonicalize().map_err(|error| error.to_string())?;
    let mut files = Vec::new();
    for member in std::fs::read_dir(&crates).map_err(|error| error.to_string())? {
        let member = member.map_err(|error| error.to_string())?.path();
        if member.canonicalize().is_ok_and(|member| member == own) {
            continue;
        }
        files.extend(code_of(&member, CODE_FOLDERS)?);
    }
    let least = usize::try_from(PATTERN_PROGRAM_CAPACITY_MIN).map_err(|error| error.to_string())?;
    let mut longest: Option<(usize, String, std::path::PathBuf)> = None;
    let mut over = Vec::new();
    let mut found = Vec::new();
    for file in files {
        let text = std::fs::read_to_string(&file)
            .map_err(|error| format!("{}: {error}", file.display()))?;
        let Ok(tokens) = text.parse::<proc_macro2::TokenStream>() else {
            continue;
        };
        patterns_in(tokens, false, &mut found);
        for pattern in found.drain(..) {
            let Ok(Some(needs)) = program_needs(&pattern) else {
                continue;
            };
            if needs > least {
                over.push(format!("{} `{pattern}`: {needs}", file.display()));
            }
            if longest.as_ref().is_none_or(|(most, ..)| needs > *most) {
                longest = Some((needs, pattern, file.clone()));
            }
        }
    }
    assert!(
        over.is_empty(),
        "patterns of the engine past the least capacity {least}: {over:?}"
    );
    let (needs, pattern, file) = longest.ok_or("no pattern of the engine found")?;
    assert_eq!(
        needs,
        least,
        "the longest pattern of the engine, `{pattern}` in {}, needs {needs}: the least \
         capacity follows it",
        file.display()
    );
    Ok(())
}
