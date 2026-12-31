//! The rules of every family of systems, on an environment given by a closure: the environment
//! of the process is never touched, so every rule is proven on every target.

use std::cell::RefCell;
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::PathBuf;

use super::{
    FolderRule, UNIX_FOLDER_VARIABLES, UserFolders, WINDOWS_FOLDER_VARIABLES, folders_by_rule,
    read_user_folders,
};

/// The variable `name` of the environment `pairs`.
fn given(pairs: &[(&str, &str)], name: &str) -> Option<OsString> {
    pairs
        .iter()
        .find(|(key, _)| *key == name)
        .map(|(_, value)| OsString::from(value))
}

/// The folders `rule` gives in the environment `pairs`, without a record of the person.
fn folders(rule: FolderRule, pairs: &[(&str, &str)]) -> UserFolders {
    folders_by_rule(rule, &|name| given(pairs, name), &|| None)
}

/// The folders `rule` gives in the environment `pairs`, with the record `record`.
fn folders_with_record(rule: FolderRule, pairs: &[(&str, &str)], record: &str) -> UserFolders {
    folders_by_rule(rule, &|name| given(pairs, name), &|| {
        Some(PathBuf::from(record))
    })
}

/// A record of the person that fails the test when it is read.
fn record_never_read() -> Option<PathBuf> {
    panic!("the record of the person was read")
}

/// The folder `text`, as a rule gives it.
fn path(text: &str) -> Option<PathBuf> {
    Some(PathBuf::from(text))
}

#[test]
fn apple_folders_lie_under_the_library_of_the_home() {
    let folders = folders(FolderRule::Apple, &[("HOME", "/u"), ("TMPDIR", "/t")]);
    assert_eq!(
        folders,
        UserFolders {
            config: path("/u/Library/Application Support"),
            data: path("/u/Library/Application Support"),
            cache: path("/u/Library/Caches"),
            runtime: path("/t"),
        }
    );
}

#[test]
fn apple_without_home_nor_record_gives_only_the_run_folder() {
    let folders = folders(
        FolderRule::Apple,
        &[
            ("TMPDIR", "/t"),
            ("XDG_CONFIG_HOME", "/x"),
            ("APPDATA", "/a"),
        ],
    );
    assert_eq!(
        folders,
        UserFolders {
            runtime: path("/t"),
            ..UserFolders::default()
        }
    );
}

#[test]
fn a_missing_home_falls_back_on_the_record_of_the_person() {
    for home in [None, Some("")] {
        let mut pairs = vec![("TMPDIR", "/t")];
        pairs.extend(home.map(|home| ("HOME", home)));
        let apple = folders_with_record(FolderRule::Apple, &pairs, "/r");
        assert_eq!(apple.config, path("/r/Library/Application Support"));
        assert_eq!(apple.data, path("/r/Library/Application Support"));
        assert_eq!(apple.cache, path("/r/Library/Caches"));

        pairs.push(("XDG_CACHE_HOME", "/c"));
        let free = folders_with_record(FolderRule::FreeDesktop, &pairs, "/r");
        assert_eq!(free.config, path("/r/.config"));
        assert_eq!(free.data, path("/r/.local/share"));
        assert_eq!(free.cache, path("/c"));
    }
    for (rule, config) in [
        (FolderRule::Apple, "/u/Library/Application Support"),
        (FolderRule::FreeDesktop, "/u/.config"),
    ] {
        let folders = folders_by_rule(
            rule,
            &|name| given(&[("HOME", "/u")], name),
            &record_never_read,
        );
        assert_eq!(folders.config, path(config));
    }
}

#[test]
fn an_empty_record_counts_as_absent() {
    for rule in [FolderRule::Apple, FolderRule::FreeDesktop] {
        let pairs = [("TMPDIR", "/t"), ("XDG_RUNTIME_DIR", "/run")];
        assert_eq!(folders_with_record(rule, &pairs, ""), folders(rule, &pairs));
    }
}

#[test]
fn windows_and_unread_never_read_the_record() {
    for rule in [FolderRule::Windows, FolderRule::Unread] {
        let folders = folders_by_rule(rule, &|_| None, &record_never_read);
        assert_eq!(folders.config, None);
    }
}

#[test]
fn windows_takes_the_roaming_folder_for_configuration_and_the_local_one_for_the_rest() {
    let folders = folders(
        FolderRule::Windows,
        &[("APPDATA", "C:\\roaming"), ("LOCALAPPDATA", "C:\\local")],
    );
    assert_eq!(
        folders,
        UserFolders {
            config: path("C:\\roaming"),
            data: path("C:\\local"),
            cache: path("C:\\local"),
            runtime: path("C:\\local"),
        }
    );
}

#[test]
fn freedesktop_takes_an_absolute_variable_first() {
    let every_variable = folders(
        FolderRule::FreeDesktop,
        &[
            ("HOME", "/u"),
            ("XDG_CONFIG_HOME", "/c"),
            ("XDG_DATA_HOME", "/d"),
            ("XDG_CACHE_HOME", "/k"),
            ("XDG_RUNTIME_DIR", "/r"),
        ],
    );
    assert_eq!(
        every_variable,
        UserFolders {
            config: path("/c"),
            data: path("/d"),
            cache: path("/k"),
            runtime: path("/r"),
        }
    );
    // One default reached, so the folder of the person is read: the variables still win.
    let one_default = folders(
        FolderRule::FreeDesktop,
        &[
            ("HOME", "/u"),
            ("XDG_CONFIG_HOME", "/c"),
            ("XDG_DATA_HOME", "/d"),
        ],
    );
    assert_eq!(one_default.config, path("/c"));
    assert_eq!(one_default.data, path("/d"));
    assert_eq!(one_default.cache, path("/u/.cache"));
}

#[test]
fn freedesktop_falls_back_under_the_home() {
    let folders = folders(FolderRule::FreeDesktop, &[("HOME", "/u")]);
    assert_eq!(folders.config, path("/u/.config"));
    assert_eq!(folders.data, path("/u/.local/share"));
    assert_eq!(folders.cache, path("/u/.cache"));
}

#[test]
fn freedesktop_ignores_a_relative_variable() {
    let folders = folders(
        FolderRule::FreeDesktop,
        &[
            ("HOME", "/u"),
            ("XDG_CONFIG_HOME", "rel"),
            ("XDG_DATA_HOME", "rel"),
            ("XDG_CACHE_HOME", "rel"),
            ("XDG_RUNTIME_DIR", "rel"),
        ],
    );
    assert_eq!(
        folders,
        UserFolders {
            config: path("/u/.config"),
            data: path("/u/.local/share"),
            cache: path("/u/.cache"),
            runtime: None,
        }
    );
}

#[test]
fn freedesktop_run_folder_has_no_fallback() {
    let folders = folders(FolderRule::FreeDesktop, &[("HOME", "/u"), ("TMPDIR", "/t")]);
    assert_eq!(folders.runtime, None);
}

#[test]
fn an_empty_variable_counts_as_unset() {
    let unix: Vec<(&str, &str)> = UNIX_FOLDER_VARIABLES
        .iter()
        .map(|name| (*name, ""))
        .collect();
    let windows: Vec<(&str, &str)> = WINDOWS_FOLDER_VARIABLES
        .iter()
        .map(|name| (*name, ""))
        .collect();
    assert_eq!(folders(FolderRule::Apple, &unix), UserFolders::default());
    assert_eq!(
        folders(FolderRule::FreeDesktop, &unix),
        UserFolders::default()
    );
    assert_eq!(
        folders(FolderRule::Windows, &windows),
        UserFolders::default()
    );
}

#[test]
fn unread_reads_no_variable() {
    let folders = folders_by_rule(
        FolderRule::Unread,
        &|name| panic!("the variable {name} was read"),
        &record_never_read,
    );
    assert_eq!(folders, UserFolders::default());
}

#[test]
fn each_target_has_the_rule_of_its_family() {
    #[cfg(any(
        target_os = "macos",
        target_os = "ios",
        target_os = "tvos",
        target_os = "visionos",
        target_os = "watchos"
    ))]
    assert_eq!(FolderRule::of_target(), FolderRule::Apple);
    #[cfg(windows)]
    assert_eq!(FolderRule::of_target(), FolderRule::Windows);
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
    assert_eq!(FolderRule::of_target(), FolderRule::FreeDesktop);
    #[cfg(any(target_os = "android", not(any(unix, windows))))]
    assert_eq!(FolderRule::of_target(), FolderRule::Unread);
}

/// The variable `name` of this process as a folder, absent when unset or empty.
#[cfg(any(windows, all(unix, not(target_os = "android"))))]
fn variable_folder(name: &str) -> Option<PathBuf> {
    std::env::var_os(name)
        .filter(|value| !value.is_empty())
        .map(PathBuf::from)
}

/// The folder of the person on this machine, as the standard library reads it: `HOME`, else the
/// record of the account.
#[cfg(all(unix, not(target_os = "android")))]
fn home_of_this_machine() -> Option<PathBuf> {
    std::env::home_dir().filter(|home| !home.as_os_str().is_empty())
}

/// What this machine must give, written from the conventions of its family, not from the rule.
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos",
    target_os = "watchos"
))]
fn expected_on_this_machine() -> UserFolders {
    let home = home_of_this_machine();
    let support = home
        .as_ref()
        .map(|home| home.join("Library/Application Support"));
    UserFolders {
        config: support.clone(),
        data: support,
        cache: home.map(|home| home.join("Library/Caches")),
        runtime: variable_folder("TMPDIR"),
    }
}

/// See the Apple one.
#[cfg(windows)]
fn expected_on_this_machine() -> UserFolders {
    let local = variable_folder("LOCALAPPDATA");
    UserFolders {
        config: variable_folder("APPDATA"),
        data: local.clone(),
        cache: local.clone(),
        runtime: local,
    }
}

/// See the Apple one.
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
fn expected_on_this_machine() -> UserFolders {
    let rooted = |name: &str| variable_folder(name).filter(|folder| folder.has_root());
    let home = home_of_this_machine();
    let or_under = |name: &str, default: &str| {
        rooted(name).or_else(|| home.as_ref().map(|home| home.join(default)))
    };
    UserFolders {
        config: or_under("XDG_CONFIG_HOME", ".config"),
        data: or_under("XDG_DATA_HOME", ".local/share"),
        cache: or_under("XDG_CACHE_HOME", ".cache"),
        runtime: rooted("XDG_RUNTIME_DIR"),
    }
}

/// See the Apple one.
#[cfg(any(target_os = "android", not(any(unix, windows))))]
fn expected_on_this_machine() -> UserFolders {
    UserFolders::default()
}

#[test]
fn this_machine_follows_the_rule_of_its_target() {
    assert_eq!(read_user_folders(), expected_on_this_machine());
    // The same read in a copy of this test launched without `HOME`, where only the record of
    // the account gives the folder of the person (on the systems that launch a process).
    #[cfg(all(
        unix,
        not(any(
            target_os = "ios",
            target_os = "tvos",
            target_os = "visionos",
            target_os = "watchos",
            target_os = "android"
        ))
    ))]
    {
        /// Fixed (test): the variable that makes the test binary the copy of the test run
        /// without `HOME`.
        const WITHOUT_HOME_CHILD: &str = "T3DD_USER_FOLDERS_WITHOUT_HOME_CHILD";
        if std::env::var_os(WITHOUT_HOME_CHILD).is_some() {
            assert!(
                std::env::var_os(super::HOME).is_none(),
                "the copy runs without HOME"
            );
            // A Mac always holds the record of its account: the check is not between two
            // absences there.
            if cfg!(target_os = "macos") {
                assert!(
                    expected_on_this_machine().cache.is_some(),
                    "the record gives a folder"
                );
            }
            return;
        }
        let Ok(program) = std::env::current_exe() else {
            panic!("the test binary is known");
        };
        let output = std::process::Command::new(program)
            .args([
                "tests::this_machine_follows_the_rule_of_its_target",
                "--exact",
                "--test-threads=1",
            ])
            .env_remove(super::HOME)
            .env_remove(super::XDG_CONFIG_HOME)
            .env_remove(super::XDG_DATA_HOME)
            .env_remove(super::XDG_CACHE_HOME)
            .env(WITHOUT_HOME_CHILD, "1")
            .output();
        let Ok(output) = output else {
            panic!("the test binary runs again");
        };
        let said = String::from_utf8_lossy(&output.stdout);
        assert!(
            output.status.success() && said.contains("1 passed"),
            "the copy without HOME: {said}{}",
            String::from_utf8_lossy(&output.stderr)
        );
    }
}

/// The names `rule` reads, in an environment where every variable is set and in one where none
/// is, so that every default is reached.
fn names_read(rule: FolderRule) -> BTreeSet<String> {
    let read = RefCell::new(BTreeSet::new());
    for set in [true, false] {
        folders_by_rule(
            rule,
            &|name| {
                read.borrow_mut().insert(name.to_owned());
                set.then(|| OsString::from("/v"))
            },
            &|| None,
        );
    }
    read.into_inner()
}

#[test]
fn every_variable_a_rule_reads_is_published() {
    let published = |list: &[&str]| -> BTreeSet<String> {
        list.iter().map(|name| (*name).to_owned()).collect()
    };
    let unix: BTreeSet<String> = names_read(FolderRule::Apple)
        .union(&names_read(FolderRule::FreeDesktop))
        .cloned()
        .collect();
    assert_eq!(unix, published(UNIX_FOLDER_VARIABLES));
    assert_eq!(
        names_read(FolderRule::Windows),
        published(WINDOWS_FOLDER_VARIABLES)
    );
    // The same content in the same order as the lists `t3dd_utcp` published before them.
    assert_eq!(
        UNIX_FOLDER_VARIABLES,
        [
            "HOME",
            "TMPDIR",
            "XDG_CONFIG_HOME",
            "XDG_DATA_HOME",
            "XDG_CACHE_HOME",
            "XDG_RUNTIME_DIR",
        ]
    );
    assert_eq!(WINDOWS_FOLDER_VARIABLES, ["APPDATA", "LOCALAPPDATA"]);
}
