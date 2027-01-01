//! The frame loop: a conductor that only decides, simulation tracks on a fixed step,
//! frame slots handed from stage to stage, per-step publication and interpolation, and a
//! simulation that sleeps when nothing changes.
//!
//! Work package P1. Design: `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`.
//!
//! The conductor reads the time, takes back the lots that finished, decides, launches step,
//! service and image lots on the workers, and sleeps until its next deadline. Each track
//! keeps its own clock, in integers, and a step runs at the start of its interval. A lot
//! owns what it touches; a step is one graph of the scheduler, whose single-thread sections
//! are exclusive nodes. A step proven empty is not played.
//!
//! Each module below is written by one lot of the design (§14). The two options of the
//! crate, `paired-tracks` and `rollback`, are off by default; without them their code is
//! not compiled.

pub mod cadence;
pub mod clock;
pub mod clock_source;
pub mod commands;
pub mod conductor;
pub mod effects;
pub mod family;
mod history;
pub mod idle;
pub mod input;
pub mod interp;
pub mod pacing;
#[cfg(feature = "paired-tracks")]
pub mod pairing;
pub mod publish;
#[cfg(feature = "rollback")]
pub mod resim;
pub mod ring;
pub mod service;
pub mod settings;
pub mod step;
// The aids the tests of the crate and its programs of tests share, under the two barriers of the
// rule of the test aids.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub mod test_support;
pub mod track;

pub use settings::{FAMILY_KEYS, SETS_TO_RUN, SETTING_SETS, declare_sets_to_run};

/// Whether this build has the option `paired-tracks`: two tracks play one game, an authority and its
/// mirror.
pub const PAIRED_TRACKS_BUILT: bool = cfg!(feature = "paired-tracks");

/// Fixed (format): the channel of the journal of the frame loop, which its crate writes and the
/// facade lists with its owner: another name than `step::FRAME_MODULE`, a channel of the journal,
/// that happens to be the same word; one may change without the other.
pub const CHANNEL: &str = "frame";
