//! The one search of a program in the path of the system
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/023-core-transport-par-processus.md`
//! point 18): built without any option, for the tooling on every system and for whoever looks for a
//! program to launch.

use std::ffi::OsStr;
use std::path::{Path, PathBuf};

/// Every program named `file_name` in the folders of `path`, in their order: each folder of the
/// path of the system, joined to the name, kept when it is a file the system would run (under
/// Unix, one this process has the right to run, as the system's own search takes it: a file
/// without that right, earlier in the path, never hides the program after it); an empty entry
/// or a relative one is skipped (it would name the current folder, or one under it, where a
/// program planted would be run). The name carries its extension (the caller adds
/// `std::env::consts::EXE_SUFFIX` where the system wants one).
pub fn programs_on_path(path: &OsStr, file_name: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    // Each folder is a buffer of its own already: the name pushed on it, kept only when a
    // program.
    for mut candidate in std::env::split_paths(path) {
        if candidate.is_relative() {
            continue;
        }
        candidate.push(file_name);
        if runs(&candidate) {
            found.push(candidate);
        }
    }
    found
}

/// Fixed (format): the bits of the mode of a file under Unix that give the right to run it, to
/// its owner, its group and the others.
#[cfg(unix)]
const RUN_RIGHTS: u32 = 0o111;

/// Whether `candidate` is a file this process has the right to run (Unix). The mode is read too:
/// the system may grant every right to its administrator, on a file that no one runs.
#[cfg(unix)]
fn runs(candidate: &Path) -> bool {
    use std::os::unix::fs::PermissionsExt;
    std::fs::metadata(candidate)
        .is_ok_and(|meta| meta.is_file() && meta.permissions().mode() & RUN_RIGHTS != 0)
        && rustix::fs::access(candidate, rustix::fs::Access::EXEC_OK).is_ok()
}

/// Whether `candidate` is a file: elsewhere, its name, extension included, makes it a program.
#[cfg(not(unix))]
fn runs(candidate: &Path) -> bool {
    candidate.is_file()
}
