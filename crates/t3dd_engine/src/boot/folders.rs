//! The four folders of the user (docs/design/reglages.md §3.6): configuration, data, cache and
//! run, read once at the start by the standard library alone (variables of the environment
//! and the folder of the person), as each system defines them. A folder the system does not
//! give is absent, never guessed.

use std::path::PathBuf;

/// The folders of the user, each absent where the system gives none.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct UserFolders {
    /// `os.user_config_dir`.
    pub config: Option<PathBuf>,
    /// `os.user_data_dir`.
    pub data: Option<PathBuf>,
    /// `os.user_cache_dir`.
    pub cache: Option<PathBuf>,
    /// `os.user_runtime_dir`.
    pub runtime: Option<PathBuf>,
}

/// The variable `name` of the environment as a folder: absent when unset or empty.
fn folder_of(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// The folders of the Apple systems: under the folder of the person, its library.
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos",
    target_os = "watchos"
))]
pub fn read_user_folders() -> UserFolders {
    let home = folder_of("HOME");
    let library = home.map(|home| home.join("Library"));
    let support = library
        .as_ref()
        .map(|library| library.join("Application Support"));
    UserFolders {
        config: support.clone(),
        data: support,
        cache: library.map(|library| library.join("Caches")),
        runtime: folder_of("TMPDIR"),
    }
}

/// The folders of Windows: the roaming folder of the application data for the configuration,
/// the local one for the rest.
#[cfg(target_os = "windows")]
pub fn read_user_folders() -> UserFolders {
    let local = folder_of("LOCALAPPDATA");
    UserFolders {
        config: folder_of("APPDATA"),
        data: local.clone(),
        cache: local.clone(),
        runtime: local,
    }
}

/// The folders of the XDG Base Directory specification (Linux, the BSDs): each variable holding
/// an absolute path, else its folder under the folder of the person; the folder of run has no
/// fallback.
#[cfg(all(
    unix,
    not(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "tvos",
        target_os = "visionos",
        target_os = "watchos",
        target_os = "android"
    ))
))]
pub fn read_user_folders() -> UserFolders {
    let home = folder_of("HOME");
    let under_home = |parts: &[&str]| {
        home.as_ref().map(|home| {
            parts
                .iter()
                .fold(home.clone(), |path, part| path.join(part))
        })
    };
    // The specification ignores a relative path in a variable: as if it were unset.
    let absolute = |name| folder_of(name).filter(|folder| folder.is_absolute());
    UserFolders {
        config: absolute("XDG_CONFIG_HOME").or_else(|| under_home(&[".config"])),
        data: absolute("XDG_DATA_HOME").or_else(|| under_home(&[".local", "share"])),
        cache: absolute("XDG_CACHE_HOME").or_else(|| under_home(&[".cache"])),
        runtime: absolute("XDG_RUNTIME_DIR"),
    }
}

/// The systems that are neither a Unix nor Windows (a browser, a console): every folder absent,
/// the consumers refuse to write and say why.
#[cfg(not(any(unix, target_os = "windows")))]
pub fn read_user_folders() -> UserFolders {
    UserFolders::default()
}

/// Android: the folders come from the platform, which the standard library does not read.
#[cfg(target_os = "android")]
pub fn read_user_folders() -> UserFolders {
    UserFolders::default()
}
