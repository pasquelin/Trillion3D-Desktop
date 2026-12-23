//! What the tests share, and nothing the crate ships (docs/regles/07-conventions-rust.md, the
//! section on the test aids shared between crates; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 5 and
//! `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): for the tests of every crate, the outcome of a test ([`Outcome`]), the key of a
//! text ([`name_key`]), the name of the module of a test ([`TEST_MODULE`], docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md amendment
//! 104), a generator of scattered numbers, the same on every machine ([`Draws`]),
//! the one wait for a fact, the bound of a wait inside another and the pause between two looks,
//! the guard that lifts a hold of a test as it falls ([`Lift`]) and the one wait of such a hold
//! ([`held_while`], [`held_until`]), the list of the Rust files of a folder, which the tests that
//! read a crate's source walk, the check of a crate's list of error codes, what a program of the
//! system prints, a file written with its folders, a folder of a test removed at its end
//! ([`TestFolder`]), the run of a test body on a thread of its own under a bound, the check
//! that the `ALL` of an enumeration lists every variant, and the filters of the comments of a
//! line of Rust that the tests reading a crate's source share ([`is_comment_line`],
//! [`without_line_comment`]; `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 3 ter), with the code of a source
//! read without its comments, its modules of tests and its spaces ([`bare_code`]), the texts of a
//! source ([`texts_in`]) and the code of the files of a crate ([`code_files`]).
//!
//! The module is opened by the option `test-support`; one aid alone is opened by the option
//! without the debug assertions, an exception of the rule of the two barriers (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md amendment
//! 69 point 7): the bound of a wait of the tests ([`TEST_WAIT_LIMIT`], a constant). The build of
//! tests without the debug assertions is the profile `bridge-alloc`, which turns them off to
//! count the allocations: the tests of `t3dd_gpu_metal` it builds take the bound of a wait there.
//! The option is asked only by a `[dev-dependencies]`, so no shipped build holds it. Every other
//! aid stays behind the debug assertions (`aids`): the tests run in an optimised build by the
//! profile that keeps them, `cargo test --profile test-optimized` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` point 9
//! (a)).

/// Fixed (structure): the bound of a wait of a test for something that must come, a lot, a
/// service, a fact. Only a hang reaches it: a slow machine does not change the result.
pub const TEST_WAIT_LIMIT: core::time::Duration = core::time::Duration::from_secs(60);

// The other aids, behind the two barriers.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
mod aids;
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub use aids::*;
