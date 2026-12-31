//! The exit statuses of the programs of the engine (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/007-commandes-les-trois-surfaces.md §3.12.1): the
//! terminal, the examples, every program that ends with a status says it by these, written once.

/// Fixed (structure): the exit status of `done` or `unchanged`.
pub const DONE: u8 = 0;
/// Fixed (structure): the exit status of a command that failed, the general failure of a program.
pub const FAILED: u8 = 1;
/// Fixed (structure): the exit status of a command line not understood, the misuse of a command
/// as the shells give it.
pub const USAGE: u8 = 2;
/// Fixed (structure): the exit status of a call refused.
pub const REFUSED: u8 = 3;
/// Fixed (structure): the exit status of the link: no host, a link broken, no answer in time.
pub const LINK: u8 = 4;
/// Fixed (structure): the exit status of a lot that went on past a failed step.
pub const PARTIAL: u8 = 5;
