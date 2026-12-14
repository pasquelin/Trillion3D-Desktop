//! The one search of a program in the path of the system (docs/design/core.md, amendment 90,
//! point 11): built without any option, for the tooling on every system and for whoever looks
//! for a program to launch.

use std::ffi::OsStr;
use std::path::PathBuf;

/// Every file named `file_name` in the folders of `path`, in their order: each folder of the path
/// of the system, joined to the name, kept when it is a file. The name carries its extension (the
/// caller adds `std::env::consts::EXE_SUFFIX` where the system wants one).
pub fn programs_on_path(path: &OsStr, file_name: &str) -> Vec<PathBuf> {
    std::env::split_paths(path)
        .map(|folder| folder.join(file_name))
        .filter(|candidate| candidate.is_file())
        .collect()
}
