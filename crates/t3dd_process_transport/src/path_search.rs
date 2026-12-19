//! The one search of a program in the path of the system (`007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md`,
//! point 11): built without any option, for the tooling on every system and for whoever looks
//! for a program to launch.

use std::ffi::OsStr;
use std::path::PathBuf;

/// Every file named `file_name` in the folders of `path`, in their order: each folder of the path
/// of the system, joined to the name, kept when it is a file; an empty entry or a relative one is
/// skipped (it would name the current folder, or one under it, where a program planted would be
/// run). The name carries its extension (the
/// caller adds `std::env::consts::EXE_SUFFIX` where the system wants one).
pub fn programs_on_path(path: &OsStr, file_name: &str) -> Vec<PathBuf> {
    let mut found = Vec::new();
    // Each folder is a buffer of its own already: the name pushed on it, kept only when a file.
    for mut candidate in std::env::split_paths(path) {
        if candidate.is_relative() {
            continue;
        }
        candidate.push(file_name);
        if candidate.is_file() {
            found.push(candidate);
        }
    }
    found
}
