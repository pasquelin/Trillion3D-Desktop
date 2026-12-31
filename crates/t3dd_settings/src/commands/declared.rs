//! The settings `setting.*` that the files and the player's profiles read
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/171-reglages-surface-de-commande.md` §9, table « Réglages »; `001-socle-du-moteur-et-reglages/178-reglages-decision-003-validation.md` point 8, and the decisions 13 point 4,
//! 14 points 9 and 13, 16 point 12): declared by the derivation, as `own.rs` declares the settings
//! of the registry
//! (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
//! point 17). Two sets: the files (domain `setting`, global) and the user profiles (domain
//! `setting.user`, one value per profile).
//!
//! Every default is written once: in the attributes of its set, or as a rule on the facts.
//! `FileLimits::default()`, which the readers of the files take when no registry is there,
//! reads the defaults of `setting.file_max_depth` and `setting.file_max_bytes` from here.

use t3dd_base::HostProfile;
use t3dd_command::{StoragePath, StorageRoot};
use t3dd_reflect::Reflect;

use crate::Settings;
use crate::commands::edit::project_path_refusal;
use crate::commands::forms::PATH_CHARS;
use crate::decl::{CombinationError, SettingDecl, SettingSetDecl, SettingSetValue, Source};
use crate::fact::FactView;
use crate::fact_names::USER_CONFIG_DIR;
use crate::file::{AUTHOR_EXTENSION, FileLimits, PLAYER_FILE_NAME};
use crate::registry::{SETTING_MODULE, SettingsBuilder, SettingsError};
use crate::value::SettingValue;
use t3dd_user_folders::ENGINE_USER_FOLDER;

/// Fixed (format): the folder, in the storage of the user, that holds one file of settings per
/// project for a host of development (`setting.dev_user_dir`): the tool's own folder; the files
/// already written there are found by it.
pub const DEV_USER_FOLDER: &str = t3dd_base::joined_text!(ENGINE_USER_FOLDER, "/projects");

/// Fixed (format): the file, in the storage of the user, that holds the values of the person for
/// all the projects on this computer (shown « Global », `setting.all_projects_file`), beside the
/// folder of the files of the user per project (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`).
pub const ALL_PROJECTS_FILE_PATH: &str =
    t3dd_base::joined_text!(ENGINE_USER_FOLDER, "/all-projects", AUTHOR_EXTENSION);

/// Setting default (setting.schema_directive): an author's file the engine makes names its schema
/// on its first line; read by the declaration and by a tool whose registry does not declare
/// `setting.*` (`001-socle-du-moteur-et-reglages/232-reglages-decision-054-la-reponse-du-schema-et-les-listes-de-codes-d.md`).
pub const SCHEMA_DIRECTIVE_DEFAULT: bool = true;

/// Setting default (setting.schema_path): the schema an author's file names, relative to the
/// project; read by the declaration and by a tool whose registry does not declare `setting.*`
/// (`001-socle-du-moteur-et-reglages/232-reglages-decision-054-la-reponse-du-schema-et-les-listes-de-codes-d.md`).
pub const SCHEMA_PATH_DEFAULT: &str = ".t3dd/schema/settings.schema.json";

/// The path of the file for all the projects that `text`, the value of
/// `setting.all_projects_file`, names under the root `user`, whatever the profile of the host:
/// how a path is known as that file. None when the text is empty (no such source), or no path
/// of the storage. A value the registry holds is one the pattern of the field admitted
/// (`001-socle-du-moteur-et-reglages/227-reglages-decision-049-la-source-global-telle-que-le-lot-lecrit.md`, point 12).
pub(crate) fn all_projects_path(text: &str) -> Option<StoragePath> {
    if text.is_empty() {
        return None;
    }
    StoragePath::new(StorageRoot::User, text)
}

/// The place of the file for all the projects on a host of `profile`: the path `text` names, on a
/// host that has that source ([`Source::read_by`]); none on any other.
pub fn all_projects_file_of(profile: HostProfile, text: &str) -> Option<StoragePath> {
    if !Source::AllProjects.read_by(profile) {
        return None;
    }
    all_projects_path(text)
}

/// Declares the sets of this module in `builder`: the settings of the files and of the user
/// profiles. The facade calls it next to the sets of the modules.
pub fn declare_sets(builder: &mut SettingsBuilder) -> Result<(), SettingsError> {
    for decl in SETTING_SETS {
        builder.add_set(SETTING_MODULE, decl)?;
    }
    Ok(())
}

/// Every set `setting.*` this crate declares, in the order `declare_sets` inscribes them: the
/// list a host reads, never copied.
pub const SETTING_SETS: &[&SettingSetDecl] = &[FileSettings::DECL, UserSettings::DECL];

// ----- the files ---------------------------------------------------------------------------

/// Fixed (format): the entries of a page at most, a limit of the protocol of the commands: the
/// bound of the `limit` of every call that pages, which the settings of the size of a page read
/// as their greatest bound.
pub(crate) const PAGE_SIZE_MAX: u32 = 10_000;

/// A kibibyte, in 32 bits.
const KIB: u32 = t3dd_base::KIB_U32;

/// A mebibyte, likewise, narrowed exactly at compile time.
const MIB: u32 = t3dd_base::exact_u32_of_u64(t3dd_base::MIB);

/// A gibibyte, likewise.
const GIB: u32 = t3dd_base::exact_u32_of_u64(t3dd_base::GIB);

/// Setting bound (setting.file_max_bytes): the smallest file a project may set as the largest,
/// 64 KiB: a file of the player of some hundreds of settings fits. Visible in the crate only:
/// `pub` in this private module, as the check of the values written in code reads a bound, and
/// given out by no `use`
/// (`001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md`, point
/// 55 (f)).
pub const FILE_BYTES_LEAST: u32 = 64 * KIB;

/// Setting bound (setting.file_max_bytes): the greatest, 1 GiB: past any file of settings.
/// Visible in the crate only, as its neighbour: `pub` in this private module, given out by no
/// `use`.
pub const FILE_BYTES_MOST: u32 = GIB;

/// The settings the reading and the writing of the files of settings take.
#[derive(Clone, PartialEq, Debug, Settings, Reflect)]
#[reflect(name = "setting.file_settings", version = 1, default)]
#[settings(domain = "setting", group = none, check = file_settings_valid)]
pub struct FileSettings {
    /// Whether a wrong line in a settings file stops the start. Off for a game, which starts
    /// with the other lines; the CI turns it on with `--set`.
    #[setting(default = false, machine = none,
              origin = "reasoning: a game must not refuse to start for one wrong line; the CI \
                        must refuse it",
              sources = "project, session", writer = author,
              takes_effect = reload(resource("settings_files"),
                                    reason = "read when the files of settings are loaded"))]
    pub strict_files: bool,

    /// Whether an author's file (TOML) the engine writes names its schema on its first line,
    /// so that any TOML editor colours, completes and checks it. The player's file, in JSON,
    /// has no such line.
    #[setting(default = SCHEMA_DIRECTIVE_DEFAULT, machine = none,
              origin = "reasoning: one line of comment gives the schema to any editor of TOML",
              sources = "project", writer = author)]
    pub schema_directive: bool,

    /// The folder, in the user's storage, that holds one user file per project for a
    /// development host, never inside the project. Empty when the system has no configuration
    /// folder.
    #[setting(default = derived(dev_user_dir_rule, reads = [USER_CONFIG_DIR]),
              origin = "fact: os.user_config_dir: outside the project, one file per project",
              sources = "session", writer = author, admin,
              takes_effect = reload(resource("settings_files"),
                                    reason = "read when the files of settings are loaded"))]
    pub dev_user_dir: String,

    /// The file of the values of the person for all the projects on this computer (shown
    /// « Global »), a path in the user's storage, outside every project; read by a host of
    /// development alone. Empty: no such source, nothing read nor written. Its place comes from
    /// the session alone: a project never moves the file of a person, and the file cannot say
    /// where it is itself. A path relative to the folder of configuration, its folders separated
    /// by `/` alone, none empty nor `.` nor `..`, that ends with `.toml`; or empty.
    #[reflect(
        pattern = "^(?:(?:(?:[^./\\\\:\u{0}-\u{1f}\u{7f}-\u{9f}][^/\\\\:\u{0}-\u{1f}\u{7f}-\u{9f}]*|\\.[^./\\\\:\u{0}-\u{1f}\u{7f}-\u{9f}][^/\\\\:\u{0}-\u{1f}\u{7f}-\u{9f}]*|\\.\\.[^/\\\\:\u{0}-\u{1f}\u{7f}-\u{9f}]+)/)*[^/\\\\:\u{0}-\u{1f}\u{7f}-\u{9f}]*\\.toml)?$"
    )]
    #[setting(default = derived(all_projects_file_rule, reads = [USER_CONFIG_DIR]),
              origin = "fact: os.user_config_dir: outside every project, one file for all the \
                        projects of the person",
              sources = "session", writer = author, admin,
              takes_effect = reload(resource("settings_files"),
                                    reason = "read when the files of settings are loaded"))]
    pub all_projects_file: String,

    /// The player's file, in JSON, a path in the user's storage. Empty when the system has no
    /// configuration folder: nothing of the player is then written.
    #[setting(default = derived(user_file_rule, reads = [USER_CONFIG_DIR]),
              origin = "standard: the folder of configuration of the user each system defines \
                        (Application Support on macOS, the known folder APPDATA on Windows, \
                        XDG_CONFIG_HOME of the XDG Base Directory specification on Linux)",
              sources = "project, session", writer = author, admin,
              takes_effect = reload(host, reason = "read when the host starts, before the \
                                                    registry freezes"))]
    pub user_file: String,

    /// How long the player's values stay unchanged before their file is written: dragging a
    /// slider writes once, at the end of the gesture.
    #[reflect(range(0..=60_000), unit = "ms")]
    #[setting(default = 500, machine = none, origin = "to_measure: bench/reglages, scenario burst",
              sources = "project, user, session", writer = player)]
    pub user_save_delay_ms: u32,

    /// What an unreadable user file is renamed with, before the date: it is set aside, never
    /// read again, never removed.
    #[reflect(length(1..=32), pattern = "^[^/:]+$")]
    #[setting(default = String::from(".unreadable"), machine = none,
              origin = "reasoning: the name of a file set aside says why: never read again, \
                        never removed",
              sources = "project", writer = author)]
    pub unreadable_user_file_suffix: String,

    /// How many entries a page of `setting.list`, of `setting.get` by prefix and of
    /// `setting.export` holds when a call gives no limit; `setting.search` has its own,
    /// `setting.search_page_size`.
    #[reflect(range(1..=PAGE_SIZE_MAX), unit = "count(entries)")]
    #[setting(default = 100, machine = none,
              origin = "reasoning: a page an agent reads in one call without filling its context",
              sources = "project, user, session", writer = player)]
    pub list_page_size: u32,

    /// A file of facts read instead of the machine (tests, another kind of machine); empty to
    /// read the machine.
    #[setting(default = String::new(), machine = none,
              origin = "reasoning: the facts are read on the machine unless a file is given",
              sources = "project, session", writer = author, admin,
              takes_effect = reload(host, reason = "read when the host starts, before the \
                                                    registry freezes"))]
    pub facts_override: String,

    /// How many entries (facts, reloads) may wait for the settings task between two service
    /// batches; past it, a caller is told to try again.
    #[reflect(range(16..=65_536), unit = "count(entries)")]
    #[setting(default = 1_024, machine = none, origin = "to_measure: bench/reglages, scenario burst",
              sources = "project, session", writer = author,
              takes_effect = reload(host, reason = "read when the host starts, before the \
                                                    registry freezes"))]
    pub queue_capacity: u32,

    /// How deep objects and lists may nest in a settings file, checked before any value is
    /// read.
    #[reflect(range(16..=1_024), unit = "count(levels)")]
    #[setting(default = 128, machine = none,
              origin = "standard: the depth serde_json accepts by default, 128, with which the \
                        commands read their arguments",
              sources = "project, session", writer = author, admin,
              takes_effect = reload(resource("settings_files"),
                                    reason = "read when the files of settings are loaded"))]
    pub file_max_depth: u32,

    /// The largest settings file, checked before its text is parsed.
    #[reflect(range(FILE_BYTES_LEAST..=FILE_BYTES_MOST), unit = "bytes")]
    #[setting(default = 16 * MIB, machine = none,
              origin = "reasoning: a file of the player holds some hundreds of settings, tens of \
                        kibibytes; 16 MiB is past any file of settings and keeps a task from \
                        parsing without end",
              sources = "project, session", writer = author, admin,
              takes_effect = reload(resource("settings_files"),
                                    reason = "read when the files of settings are loaded"))]
    pub file_max_bytes: u32,

    /// How many hits a page of `setting.search` holds when a call gives no limit. The index of
    /// the search is made once, when the registry freezes: a new value applies at the next
    /// start of the host.
    #[reflect(range(1..=PAGE_SIZE_MAX), unit = "count(entries)")]
    #[setting(default = 100, machine = none,
              origin = "reasoning: the page of setting.list, which it replaces for the search",
              sources = "project, user, session", writer = player,
              takes_effect = reload(host, reason = "the index of the search is frozen with the \
                                                    registry"))]
    pub search_page_size: u32,

    /// The schema an author's file (TOML) names on its first line, and where
    /// `setting.schema.generate` writes it when a call names no path: a path of the project,
    /// relative, without a control character, folders separated by `/` alone, none empty nor
    /// `.` nor `..`, its greatest length counted in bytes too, since its text is written after
    /// `#:schema` at the head of every new file of the author.
    #[reflect(length(1..=PATH_CHARS))]
    #[setting(default = String::from(SCHEMA_PATH_DEFAULT), machine = none,
              origin = "reasoning: one schema for every file of the author, kept in the folder \
                        the engine keeps in the project, apart from the files it describes",
              sources = "project, session", writer = author, admin)]
    pub schema_path: String,
}

/// The check of the settings of the files: the path of the schema is a path of the project, the
/// one check a call of `setting.schema.generate` passes for its own `path`. The place of the file
/// for all the projects is held by the pattern of its field, which the schema publishes: a value
/// refused never reaches this check.
fn file_settings_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    let path = set.read(FileSettings::SCHEMA_PATH.field);
    match path.as_text().and_then(project_path_refusal) {
        Some(reason) => Err(CombinationError {
            settings: &[FileSettings::SCHEMA_PATH_NAME],
            reason,
        }),
        None => Ok(()),
    }
}

impl FileSettings {
    /// The limits a reader of a file takes from these settings.
    pub fn file_limits(&self) -> FileLimits {
        FileLimits::of(self.file_max_depth, self.file_max_bytes)
    }
}

/// `setting.dev_user_dir`: the tool's folder in the storage of the user when the system gives
/// a folder of configuration; nothing otherwise, and then no file of the user is written.
fn dev_user_dir_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Text(Box::from(
        view.text(USER_CONFIG_DIR).map_or("", |_| DEV_USER_FOLDER),
    ))
}

/// `setting.all_projects_file`: the file for all the projects in the storage of the user when the
/// system gives a folder of configuration; nothing otherwise, and then there is no such source.
fn all_projects_file_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Text(Box::from(
        view.text(USER_CONFIG_DIR)
            .map_or("", |_| ALL_PROJECTS_FILE_PATH),
    ))
}

/// `setting.user_file`: the file of the player at the root of the storage of the user, which
/// the host maps to the folder of configuration the system gives; nothing when it gives none.
fn user_file_rule(view: &FactView<'_>) -> SettingValue {
    SettingValue::Text(Box::from(
        view.text(USER_CONFIG_DIR).map_or("", |_| PLAYER_FILE_NAME),
    ))
}

// ----- the user profiles -------------------------------------------------------------------

/// The settings of a user profile itself.
#[derive(Clone, PartialEq, Debug, Settings, Reflect)]
#[reflect(name = "setting.user_settings", version = 1, default)]
#[settings(domain = "setting.user", group = none)]
pub struct UserSettings {
    /// Whether the accessibility settings of a profile follow the platform while the person
    /// has chosen nothing. Off, they are written into the profile when it is made, then stay as
    /// they are; turned off by the person, the values of the moment are kept.
    #[setting(default = false, machine = none,
              origin = "reasoning: a value of accessibility that changes alone during a game \
                        surprises: the platform gives the starting values, then the person \
                        decides",
              scope = user, sources = "platform, user, session", writer = player)]
    pub follow_platform: bool,
}

/// The declaration of `setting.user.follow_platform`, by which the registry knows it without
/// a name: through the static of the set, the address the registry holds.
pub(crate) fn follow_platform_decl() -> &'static SettingDecl {
    &UserSettings::DECL.settings[UserSettings::FOLLOW_PLATFORM.field.index()]
}

#[cfg(test)]
mod tests {
    use super::FileSettings;
    use crate::RegistrySettings;
    use crate::test_support::all_marked_admin;

    /// The settings that choose the player's file, its folder, or the facts their defaults
    /// read: an agent that moved them would make a reduction a person wrote in that file stop
    /// acting.
    #[test]
    fn the_settings_that_move_the_players_file_are_marked_admin() {
        all_marked_admin(&[
            FileSettings::DEV_USER_DIR.decl(),
            FileSettings::USER_FILE.decl(),
            FileSettings::FACTS_OVERRIDE.decl(),
        ]);
    }

    /// The place of the file for all the projects decides where values come from: an agent that
    /// moved it would make every project of the person read another file
    /// (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`, point 6).
    #[test]
    fn the_all_projects_file_setting_is_marked_admin() {
        all_marked_admin(&[FileSettings::ALL_PROJECTS_FILE.decl()]);
    }

    /// The limits under which the files of settings are read, and the schema the author's files
    /// name: an agent that moved them would make a file a person wrote stop being read.
    #[test]
    fn the_file_limits_and_the_schema_path_are_marked_admin() {
        all_marked_admin(&[
            FileSettings::FILE_MAX_BYTES.decl(),
            FileSettings::FILE_MAX_DEPTH.decl(),
            FileSettings::SCHEMA_PATH.decl(),
            RegistrySettings::MAX_TEXT_BYTES.decl(),
            RegistrySettings::MAX_LIST_ITEMS.decl(),
        ]);
    }
}
