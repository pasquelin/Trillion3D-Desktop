//! Boundary crate to the disposition of a signal on the systems of the Unix family
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): whether the program that launched the engine ignores it
//! — `nohup` ignores `SIGHUP`, a shell that starts a command in the background without a
//! terminal ignores `SIGINT` —, so that the engine leaves such a signal ignored, as the launcher
//! asked. One call that is not safe Rust, `sigaction` asked for the action in force and given no
//! new one; it changes nothing. Every other system builds an empty crate.

#[cfg(unix)]
mod disposition;

#[cfg(unix)]
pub use disposition::is_ignored;
