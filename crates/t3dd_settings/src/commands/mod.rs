//! How the commands `setting.*` reach the registry (`docs/design/reglages.md` §9, amendment
//! 16): the state the service batch lends, the catalogue frozen once, the settings of the
//! files and of the user profiles, the topics, and the work of the commands that read or
//! write files, as ordinary functions.
//!
//! - **`SettingsService`**, the state lent to nodes S1 and S2 of the service batch of the main
//!   track: it owns the registry, the entries that come from no command (facts, reloads), the
//!   output of the pass, the compiler of the profiles, the files of the player to write and a
//!   local source of calls. One pass of settings per service batch, one version at most.
//! - **`SettingsCatalog`**, made once at the freeze: a copy of the index of the names and the
//!   schema of every setting, in two forms. It holds no live value: what changes after the
//!   freeze is read at S2.
//! - **The settings** `setting.*` the files and the profiles read (`FileSettings`,
//!   `UserSettings`), declared by `declare_sets`.
//! - **The topics** `setting.changed`, `setting.pending.changed`, `setting.file.changed`,
//!   `setting.fact.changed`, emitted by the service at the end of a pass.
//! - **The work** of `setting.schema.generate`, `setting.file.merge` and
//!   `setting.file.migrate`, without the registry of commands.
//!
//! The commands themselves are declared by the macro of `t3dd_command`, next to these modules.

mod catalog;
mod declared;
mod service;
mod topics;
mod work;

pub use catalog::{SchemaBytes, SettingsCatalog, settings_manual};
pub(crate) use declared::follow_platform_decl;
pub use declared::{
    DEV_USER_FOLDER, FILE_SET, FileSettings, SETTING_MODULE, USER_SET, UserSettings, declare_sets,
};
pub use service::{SettingsService, UserSave, invocation_of, invocation_word};
pub use topics::{
    EventTarget, FACT_CHANGED, FILE_CHANGED, PENDING_CHANGED, PendingChangedEvent, SETTING_CHANGED,
    SettingChangedEvent, SettingEventWords, TOPICS, WaitMoment,
};
pub use work::{
    FileMerge, FileMigration, SCHEMA_PATH, SchemaFile, merge_files, migrate_file, schema_file,
};
