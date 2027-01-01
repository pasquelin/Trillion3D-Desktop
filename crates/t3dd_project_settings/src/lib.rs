//! The settings `project.*` of the tools of a game project, each declared once: the build
//! marks, the proof of presence, the creation, the programs of the toolchain and of git; and the
//! folder of a new project ([`NewProject`]); linked by the tool and by the editor, never by a game.
//!
//! Work package P1. Design: `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/014-core-surface-de-commande.md` (§9).
//!
//! Six sets of settings, declared by the derivation of `t3dd_settings` with the reflection
//! every set derives ([`SETTING_SETS`]): a host that is not the tool, the editor, takes them
//! without the logic of the `project.*` commands, which `t3dd_project` keeps and which reads
//! these sets through its own paths. The sets are declarations and their checks only: no thread, no
//! input or output. What the tool and the editor both write of a project is written once here too:
//! the lines of its files of git, and the folder of a new one, the one part that writes the disk.

pub mod codes;
mod new_project;
mod sets;
// The aids the tests of other crates share, behind two barriers: the option `test-support`,
// which only a `[dev-dependencies]` asks, and the debug assertions, which no shipped build has.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub mod test_support;
mod vcs;
mod vcs_files;

pub use new_project::{
    FIRST_SCENE, FOLDERS, NameFault, NewProject, NotCreated, StartScene, project_name,
};
pub use sets::{
    BUILD_MARK_MOST_BYTES, BuildMarkSettings, CargoSettings, CreateSettings,
    LEAST_READ_BLOCK_BYTES, PresenceSettings, RustcSettings, SETTING_SETS, setting_name,
};
pub use vcs::{GIT_COMMENT_MARK, GIT_ESCAPE, PATTERN_END, VcsSettings};
pub use vcs_files::{
    ATTRIBUTES_FILE, IGNORE_FILE, LFS_ATTRIBUTES, MERGE_DRIVER_NAME, MERGED_DOCUMENT_PATTERNS,
    completed, lacking, wanted_lines,
};
