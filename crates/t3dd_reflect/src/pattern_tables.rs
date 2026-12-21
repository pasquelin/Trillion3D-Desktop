//! The form of the tables of a pattern of texts, and the one build setting of the patterns.
//!
//! A pattern is compiled when the crate that writes it compiles, by the derivation
//! (`t3dd_reflect_macros`), into a deterministic automaton over the bytes of a text: a table of
//! the 256 values of a byte to their class, and a table of the next states, one row per state,
//! one column per class and a last column for the end of the text. Each state in the table is
//! its row times the width of a row, so that the next state is read at "state + class". The
//! dead state (nothing can find the pattern any more) and the found state (the pattern is
//! found) come first, each looping on itself: the two smallest states.
//!
//! This file stands alone: it names nothing else of the crate. The derivation compiles it too,
//! by `#[path]`, so that the tables it writes and the search that reads them follow the one
//! definition below.
//!
//! The build setting `reflect.pattern.program_capacity` (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md §3.13) bounds
//! the instructions of a pattern once its repetitions are unrolled. The derivation reads it to
//! bound a pattern: it bounds the work of compiling a pattern and the size a pattern may have.
//! The reflection reads it too, only to publish the value compiled. Both read it at compile
//! time, by `t3dd_base::build_setting!`; nothing at run time depends on it. A value outside its
//! bounds, or not a whole number, stops the compilation, its bounds in the message; it is never
//! brought back within them.

use t3dd_base::{BuildSetting, build_setting};

/// Setting default (reflect.pattern.program_capacity): the instructions a pattern holds, its
/// repetitions unrolled, when the variable of the build `T3DD_REFLECT_PATTERN_PROGRAM_CAPACITY`
/// is not set: room for the longest pattern of the engine (`PATTERN_PROGRAM_CAPACITY_MIN`) and
/// for longer patterns of a game, while the work of compiling one stays small.
pub const DEFAULT_PATTERN_PROGRAM_CAPACITY: u64 = 256;

/// Setting bound (reflect.pattern.program_capacity): the least program of a pattern, the
/// instructions the longest pattern of the engine needs, so that every value admitted compiles
/// the engine. Measured, and kept, by the test
/// `the_least_capacity_is_the_longest_pattern_of_the_engine` of `t3dd_reflect_macros`, which
/// reads each pattern of the crates of the engine and fails when one needs more than this bound,
/// or when the longest needs less: the shape of the cursor of a window (`t3dd_platform`,
/// `cursor_icon`) needs 141; next come the choice of an adapter (`t3dd_gpu`, 73) and the kind of
/// an event of input simulated (`t3dd_input`, 66). The bound then follows its measure.
pub const PATTERN_PROGRAM_CAPACITY_MIN: u64 = 141;

/// Setting bound (reflect.pattern.program_capacity): the most instructions the program of a
/// pattern may hold, whatever the build. A choice, not the limit of a structure: the derivation
/// keeps a program in a plain list. It bounds the work and the memory of compiling one pattern,
/// which grow with its instructions times the states of its automaton, so that a pattern
/// written to grow its automaton cannot take gigabytes. No pattern of the engine comes near it.
pub const PATTERN_PROGRAM_CAPACITY_MAX: u64 = 4_096;

/// The build setting `reflect.pattern.program_capacity`, read once, at compile time.
pub(crate) const PROGRAM_CAPACITY_SETTING: BuildSetting = build_setting!(
    "reflect.pattern.program_capacity",
    "T3DD_REFLECT_PATTERN_PROGRAM_CAPACITY",
    DEFAULT_PATTERN_PROGRAM_CAPACITY,
    PATTERN_PROGRAM_CAPACITY_MIN,
    PATTERN_PROGRAM_CAPACITY_MAX
);

/// The most instructions a pattern holds, its repetitions unrolled: the build setting
/// `reflect.pattern.program_capacity` this build was compiled with, a length, read as a `usize`
/// (its most value, 4 096, fits the `usize` of every target the crate compiles for, 32 bits
/// included). A pattern that needs more is refused by the derivation, at compile time.
pub const PATTERN_PROGRAM_CAPACITY: usize = PROGRAM_CAPACITY_SETTING.value_usize();

/// Fixed (structure): the most entries the table of the next states of a pattern holds, every
/// row of every state together: a state in the table is a rank of 16 bits.
pub const PATTERN_TABLE_ENTRIES_MOST: usize = 1 << u16::BITS;

/// Fixed (structure): the values of a byte, the length of the table of the classes.
pub(crate) const BYTE_VALUES: usize = 1 << u8::BITS;

/// Fixed (structure): the row of the dead state, the first: the pattern can no longer be found.
pub(crate) const DEAD_ROW: usize = 0;

/// Fixed (structure): the row of the found state, right after the dead one: the pattern is
/// found, whatever follows.
pub(crate) const FOUND_ROW: usize = 1;

/// Fixed (structure): the columns of a row past those of the classes: the one read at the end
/// of the text, the last of the row.
pub(crate) const END_COLUMNS: usize = 1;

/// Whether the tables of a pattern find it in `text`, the one search there is: per byte, a read
/// of its class, a read of the next state and one comparison, the dead and the found states
/// being the two smallest; at the end of the text, a read of the column of the end. Every read
/// is within tables `TextPattern::from_tables` admits. Compiled where it is read: by the
/// reflection, and by the proofs of the derivation, never by the derivation itself.
#[cfg(any(test, not(proc_macro)))]
#[inline]
pub(crate) fn search(
    classes: &[u8; BYTE_VALUES],
    next: &[u16],
    start: u16,
    stride: u16,
    text: &[u8],
) -> bool {
    let stride = usize::from(stride);
    let found = FOUND_ROW * stride;
    let mut state = usize::from(start);
    for &byte in text {
        let class = usize::from(classes[usize::from(byte)]);
        state = usize::from(next[state + class]);
        if state <= found {
            return state == found;
        }
    }
    usize::from(next[state + stride - END_COLUMNS]) == found
}
