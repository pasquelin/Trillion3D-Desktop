//! The working folder of the process, which the start and the settings both read: the root
//! `local` of the storage, and the default of `engine.project_dir`.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;

/// The working folder of the process at its launch, read once per process. Empty where the
/// system gives none: no path of the root `local` is then found.
pub(crate) fn working_folder() -> &'static Path {
    static WORKING: OnceLock<PathBuf> = OnceLock::new();
    WORKING.get_or_init(|| std::env::current_dir().unwrap_or_default())
}
