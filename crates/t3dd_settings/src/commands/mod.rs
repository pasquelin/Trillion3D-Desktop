//! How the commands `setting.*` reach the registry: the state the service batch lends, the
//! catalogue frozen once, the settings of the files and of the user profiles, the topics, and the
//! work of the commands that read or write files, as ordinary functions.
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
//! - **The topics** `setting.changed`, `setting.origin.changed`, `setting.pending.changed`,
//!   `setting.file.changed`, `setting.fact.changed`, emitted by the service at the end of a pass.
//! - **The work** of `setting.schema.generate`, `setting.file.merge` and
//!   `setting.file.migrate`, without the registry of commands.
//! - **The commands** `setting.*` (`SETTING_COMMANDS`, with the topics), declared by the
//!   macro of `t3dd_command`, each where the design places it (`set.rs`): at once on the
//!   frozen catalogue and its search (`SettingsSearch`), at S2 on the service, or prepared at
//!   S2, carried out by a job and applied at S2.

mod admin_writes;
mod answer;
mod catalog;
mod declared;
pub(crate) mod edit;
mod files;
mod former;
pub mod forms;
mod observe;
mod player;
#[cfg(feature = "author-files")]
mod project;
mod search;
mod service;
mod session;
mod set;
mod topics;
mod work;

pub use answer::settings_file_error;
pub(crate) use answer::{clamp_text, refusal_text};
pub use catalog::{MANIFEST_ORIGIN_PREFIX, SchemaBytes, SettingsCatalog, settings_manual};
// The answer of the schema, the defaults of the schema a new file names and the lists of the
// codes the commands of the files declare, which a tool that serves the settings of its own
// registry takes as the host's (`001-socle-du-moteur-et-reglages/232-reglages-decision-054-la-reponse-du-schema-et-les-listes-de-codes-d.md`).
pub use catalog::schema_answer;
pub use declared::SCHEMA_DIRECTIVE_DEFAULT;
pub use declared::SCHEMA_PATH_DEFAULT;
pub(crate) use declared::follow_platform_decl;
pub use declared::{
    ALL_PROJECTS_FILE_PATH, DEV_USER_FOLDER, FileSettings, SETTING_SETS, UserSettings,
    all_projects_file_of, declare_sets,
};
// The module of the registry's own set, declared beside it; its files' sets are declared under it.
pub use crate::registry::SETTING_MODULE;
// The answers of the commands that read and write the files of the author, on a registry alone:
// what the host answers and what a tool answers on a registry it froze (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
// `001-socle-du-moteur-et-reglages/230-reglages-decision-052-validation.md`).
#[cfg(feature = "author-files")]
pub use edit::{
    AuthorFile, AuthorValuesWritten, WrittenStates, write_author_values, written_states,
};
pub use edit::{
    AuthorTarget, AuthorWrite, file_write_plan, project_path_fits, written_not_applied,
};
pub use files::{PUT_BACK_READER, push_refused_entries};
pub use observe::{limit_bounds, setting_provenance, settings_page};
#[cfg(feature = "author-files")]
pub use project::{AuthorClear, author_values_to_clear, author_values_to_set};
// What `setting.pending.list` answers, which the test aids read (`test_support::pending_rows`).
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub(crate) use observe::pending_list;
pub use search::{NameOrder, SettingsSearch, declaration_lacks};
pub use service::{
    PendingCommonReload, PendingReload, SettingsService, UserSave, invocation_of, invocation_word,
};
// The functions `memory.pressure.simulate` shares with `setting.fact.simulate` and
// `setting.fact.clear`: one simulated value of a fact, whatever the command.
pub use admin_writes::{fact_clear_check, fact_simulate_check};
pub use session::{
    MASKED_PLAN, clear_facts, clear_facts_plan, simulate_facts, simulate_facts_plan,
};
pub use set::commands::{AUTHOR_ERRORS, FILE_WRITE_ERRORS, LIST_ERRORS, READ_ERRORS};
pub use set::{SETTING_COMMANDS, commands};
pub use topics::{
    EventTarget, FACT_CHANGED, FILE_CHANGED, ORIGIN_CHANGED, PENDING_CHANGED, PendingChangedEvent,
    SETTING_CHANGED, SettingChangedEvent, TOPICS, WaitMoment,
};
pub use work::{FileMerge, FileMigration, SchemaFile, merge_files, migrate_file, schema_file};
