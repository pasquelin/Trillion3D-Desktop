//! The four folders the system gives the person: configuration, data, cache and run
//! (docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md §3.6), read once at the start by the standard library alone (the
//! variables of the environment and, when `HOME` is missing, the record of the person), as each
//! family of systems defines them. A folder the system does not give is absent, never guessed.
//!
//! Work package P1. Design: `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/006-core-demarrage-allumage-entretien-arr.md` (§3.7, step 1; amendment 79).
//!
//! The facade reads them once and makes them facts (`os.user_config_dir`, …); the tooling,
//! which does not link the facade, reads the same rule here. Every rule is ordinary code
//! compiled on every target, chosen by the target at compile time, so that the rules of the
//! other systems are proven by the tests of any machine. No `unsafe` here.

use std::ffi::OsString;
use std::path::{Path, PathBuf};

/// Fixed (format): the folder of the engine in each folder of the person (configuration, run,
/// cache): the files of settings that belong to no one project, the announcements of the link,
/// the cache of the terminal.
pub const ENGINE_USER_FOLDER: &str = "t3dd";

/// The folders of the person, each absent where the system gives none.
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

/// Fixed (format): the folder of the person on the systems of the Unix family.
const HOME: &str = "HOME";
/// Fixed (format): the private folder of the temporary files of the person, on Apple's systems.
const TMPDIR: &str = "TMPDIR";
/// Fixed (format): the folders of the XDG Base Directory specification, version 0.8.
const XDG_CONFIG_HOME: &str = "XDG_CONFIG_HOME";
/// Fixed (format): see [`XDG_CONFIG_HOME`].
const XDG_DATA_HOME: &str = "XDG_DATA_HOME";
/// Fixed (format): see [`XDG_CONFIG_HOME`].
const XDG_CACHE_HOME: &str = "XDG_CACHE_HOME";
/// Fixed (format): see [`XDG_CONFIG_HOME`].
const XDG_RUNTIME_DIR: &str = "XDG_RUNTIME_DIR";
/// Fixed (format): the roaming folder of the data of the applications, under Windows.
const APPDATA: &str = "APPDATA";
/// Fixed (format): the local folder of the data of the applications, under Windows.
const LOCALAPPDATA: &str = "LOCALAPPDATA";

/// The variables of the environment the rules of Apple and of FreeDesktop read, in this order:
/// the folder of the person, the private folder of Apple, then the four folders of the XDG Base
/// Directory specification. A program that launches the engine passes each on (the `cli`
/// template of UTCP), or the engine would read other folders than the terminal does.
pub const UNIX_FOLDER_VARIABLES: &[&str] = &[
    HOME,
    TMPDIR,
    XDG_CONFIG_HOME,
    XDG_DATA_HOME,
    XDG_CACHE_HOME,
    XDG_RUNTIME_DIR,
];

/// The variables of the environment the rule of Windows reads: the roaming folder of the data
/// of the applications, then the local one.
pub const WINDOWS_FOLDER_VARIABLES: &[&str] = &[APPDATA, LOCALAPPDATA];

/// Fixed (format): the library of the person on Apple's systems, under its folder.
const APPLE_LIBRARY: &str = "Library";
/// Fixed (format): the folder of the data of the applications, in the library.
const APPLE_SUPPORT: &str = "Application Support";
/// Fixed (format): the folder of what can be made again, in the library.
const APPLE_CACHES: &str = "Caches";
/// Fixed (format): the default of `$XDG_CONFIG_HOME`, under the folder of the person.
const XDG_CONFIG_DEFAULT: &[&str] = &[".config"];
/// Fixed (format): the default of `$XDG_DATA_HOME`, under the folder of the person.
const XDG_DATA_DEFAULT: &[&str] = &[".local", "share"];
/// Fixed (format): the default of `$XDG_CACHE_HOME`, under the folder of the person.
const XDG_CACHE_DEFAULT: &[&str] = &[".cache"];

/// The rule of a family of systems.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FolderRule {
    /// macOS, iOS, tvOS, visionOS, watchOS: the library under the folder of the person.
    Apple,
    /// Windows: the two folders of the data of the applications.
    Windows,
    /// Linux and the BSDs: the XDG Base Directory specification, version 0.8.
    FreeDesktop,
    /// Android, a browser, a console: no variable read, every folder absent. The folders of an
    /// Android application come from the platform, which gives them to the facade by its own
    /// boundary; a console's, by the work that ports it.
    Unread,
}

impl FolderRule {
    /// The rule of the target the program is compiled for, chosen by ordinary branches so that
    /// every rule is compiled on every target.
    const fn of_target() -> FolderRule {
        if cfg!(any(
            target_os = "macos",
            target_os = "ios",
            target_os = "tvos",
            target_os = "visionos",
            target_os = "watchos"
        )) {
            FolderRule::Apple
        } else if cfg!(windows) {
            FolderRule::Windows
        } else if cfg!(all(unix, not(target_os = "android"))) {
            FolderRule::FreeDesktop
        } else {
            FolderRule::Unread
        }
    }
}

/// The folder `parts` name under `home`, one part after the other, grown in one buffer.
fn under(home: &Path, parts: &[&str]) -> PathBuf {
    let mut path = home.to_path_buf();
    path.extend(parts);
    path
}

/// The folders `rule` gives, reading the environment by `variable` alone and the record of the
/// person by `home_record` alone, only when the rule needs the folder of the person and `HOME`
/// does not give it. A variable, or a record, that is empty counts as absent.
fn folders_by_rule(
    rule: FolderRule,
    variable: &dyn Fn(&str) -> Option<OsString>,
    home_record: &dyn Fn() -> Option<PathBuf>,
) -> UserFolders {
    let folder = |name: &str| {
        variable(name)
            .filter(|value| !value.is_empty())
            .map(PathBuf::from)
    };
    let home =
        || folder(HOME).or_else(|| home_record().filter(|record| !record.as_os_str().is_empty()));
    match rule {
        FolderRule::Apple => {
            let library = home().map(|mut home| {
                home.push(APPLE_LIBRARY);
                home
            });
            let support = library.as_ref().map(|library| library.join(APPLE_SUPPORT));
            UserFolders {
                config: support.clone(),
                data: support,
                cache: library.map(|library| library.join(APPLE_CACHES)),
                runtime: folder(TMPDIR),
            }
        }
        FolderRule::Windows => {
            let local = folder(LOCALAPPDATA);
            UserFolders {
                config: folder(APPDATA),
                data: local.clone(),
                cache: local.clone(),
                runtime: local,
            }
        }
        FolderRule::FreeDesktop => {
            // The specification ignores a relative path in a variable: as if it were unset. A
            // path of the Unix family is absolute when it starts at the root; read so, the rule
            // reads the same on every machine its tests run on, Windows included.
            let absolute = |name| folder(name).filter(|path| path.has_root());
            let config = absolute(XDG_CONFIG_HOME);
            let data = absolute(XDG_DATA_HOME);
            let cache = absolute(XDG_CACHE_HOME);
            // The folder of the person, read once and only when a default needs it.
            let home = if config.is_none() || data.is_none() || cache.is_none() {
                home()
            } else {
                None
            };
            let or_under = |given: Option<PathBuf>, parts| {
                given.or_else(|| home.as_deref().map(|home| under(home, parts)))
            };
            UserFolders {
                config: or_under(config, XDG_CONFIG_DEFAULT),
                data: or_under(data, XDG_DATA_DEFAULT),
                cache: or_under(cache, XDG_CACHE_DEFAULT),
                // The specification defines no default: an invented one would be a guess.
                runtime: absolute(XDG_RUNTIME_DIR),
            }
        }
        FolderRule::Unread => UserFolders::default(),
    }
}

/// Reads the four folders of the person once, from the environment of the process, by the rule
/// of the system the program is compiled for; a folder the system does not give is `None`.
/// Under Apple's systems and FreeDesktop, the folder of the person is `$HOME`, else its record
/// of the system (`std::env::home_dir`).
pub fn read_user_folders() -> UserFolders {
    folders_by_rule(
        FolderRule::of_target(),
        &|name| std::env::var_os(name),
        &std::env::home_dir,
    )
}

#[cfg(test)]
mod tests;
