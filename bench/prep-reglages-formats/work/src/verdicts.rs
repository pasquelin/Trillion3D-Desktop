//! What the measured program writes of each fault and the summary of the command reads
//! (`#[path]`): written once.

/// The error of a syntax fault names the line of the fault.
pub const NAMES_THE_FAULT_LINE: &str = "names_the_fault_line";
/// The walk of a parsed file was refused, and why.
pub const WALK_REFUSED: &str = "walk_refused";
/// The kind read differs from the kind expected, so a strict reader refuses the value.
pub const KIND_DIFFERS: &str = "kind_differs_so_a_strict_reader_refuses";
/// The reader gives the position of the value.
pub const VALUE_POSITION_GIVEN: &str = "value_position_given";
/// That position points to the line of the fault.
pub const POINTS_TO_FAULT_LINE: &str = "points_to_fault_line";
/// A duplicate key was kept without a word.
pub const DUPLICATE_KEPT_IN_SILENCE: &str = "duplicate_kept_in_silence";
