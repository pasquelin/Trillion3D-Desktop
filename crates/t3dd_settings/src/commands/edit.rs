//! The commands that write or read again the files of settings the registry holds, in three
//! times (`docs/design/reglages.md` §3.11, §9, amendment 16, point 8): `setting.project.*`,
//! `setting.platform.*`, `setting.profile.*` that write, `setting.save {to: project|platform}`,
//! `setting.file.migrate`, `setting.file.reload`.
//!
//! The file for all the projects (shown « Global », `setting.all_projects.*`, `setting.save {to:
//! all_projects}`) goes the same way, under the root `user`, on a host of development alone
//! (`docs/design/reglages.md`, amendment 26): it names no schema.
//!
//! 1. **At S2, the preparation**: the full validation by the registry (§3.8), the list of the
//!    changes, the hash of the content the registry holds for each file and the settings it
//!    holds, the settings `setting.*` of the moment. It takes the compiler of the profiles: one
//!    work on the files at a time, without a lock; when another holds it, the command waits for
//!    it (`Prepared::Later`).
//! 2. **The job** reads each text (a bounded read), edits it keeping its form, writes every
//!    file of the call in one batch by `replace_files` (the former versions kept; a text that
//!    did not change is not written again), removes the files a call removes by
//!    `remove_files` (their last versions kept), reads each back as a source and prepares its
//!    swap: against the text read when its hash is the one handed, otherwise (the file changed
//!    by hand without being read again) every setting of both is taken as changed, and the
//!    answer says `setting.file_changed_on_disk`; a file read again whose hash is the one the
//!    registry holds swaps nothing. The job compiles the shape. A step run again from its
//!    start (an operation of storage that answers later) finds its work whole: nothing is
//!    taken out of it before the last read.
//! 3. **At S2, the end applied**: the sources swapped in the pass, the compiler given back, the
//!    state read back. It runs even when the job failed or was cancelled: it gives the compiler
//!    back then, and the envelope keeps the failure. A value refused once written (the state
//!    changed meanwhile) answers `setting.written_not_applied`: the line stays in the file,
//!    read as a refused line, and `backup.restore` gives the former file back.
//!
//! A dry run goes the same way: its preparation takes nothing, its job writes nothing (the
//! storage refuses it), its end applied poses nothing; the answer is a plan.
//!
//! The files of the author need the build setting `setting.author_files`; the file of the
//! player and of its profiles (JSON) is read again and migrated in every build.

use std::collections::HashSet;

use t3dd_base::{ErrorCode, NameKey};
use t3dd_collections::ContentHash;
use t3dd_command::{
    Applied, CommandError, ControlCtx, EditCtx, FileWrite, InvocationId, JobCtx, JobState, JobStep,
    Prepared, StoragePath,
};

use crate::address::{Address, UserProfileId};
use crate::codes;
use crate::commands::answer::{
    ValueTexts, all_projects_absent, author_files_absent, catalog, failure, no_service,
    settings_file_error,
};
use crate::commands::declared::FileSettings;
use crate::commands::forms::{FileWritten, PATH_BYTES, SettingState};
use crate::commands::observe::{Aim, Said, written_states_of};
use crate::commands::service::SettingsService;
use crate::decl::Source;
use crate::file::{
    FileLimits, MigrationReport, SettingsFileError, SettingsFileFormat, SettingsText,
    migrate_player_file, read_settings_text,
};
use crate::index::{DeclIndex, SettingKey};
use crate::own::{LIST_ITEMS_MOST, RegistrySettings};
use crate::registry::types::{ClearRequest, ClearWhat, ReplyOutcome, SettingTarget, SettingsEntry};
use crate::registry::{ProfileCompiler, SettingsRegistry};
use crate::source::{
    EntryValue, FileLayer, ParsedSettingsFile, PreparedSource, SourceSnapshot, prepare_source,
};

/// Fixed (format): the extension of a file of the author.
pub const AUTHOR_EXTENSION: &str = ".toml";
/// Fixed (format): the file of the project, in the project: a name of format, the one every
/// project has, which the facade and the tooling read from here.
pub const PROJECT_FILE: &str = "settings/project.toml";
/// Fixed (format): the folder of the platform files, in the project.
pub const PLATFORMS_FOLDER: &str = "settings/platforms";
/// Fixed (format): the folder of the files of profiles of the project.
pub const PROFILES_FOLDER: &str = "settings/profiles";

/// Whether `path` is a file of profiles of the project: `settings/profiles/<name>.toml`, one
/// level down. The one rule of the place, for a write of a profile and for a reading.
pub(crate) fn is_project_profiles_file(path: &StoragePath) -> bool {
    path.root == t3dd_command::StorageRoot::Project
        && path
            .relative
            .strip_prefix(PROFILES_FOLDER)
            .and_then(|rest| rest.strip_prefix('/'))
            .is_some_and(|name| {
                !name.contains('/')
                    && name.len() > AUTHOR_EXTENSION.len()
                    && name.ends_with(AUTHOR_EXTENSION)
            })
}

/// What a call does to one file.
pub(crate) enum FileChange {
    /// Edits it, keeping its form; makes it when it does not exist and `create`.
    #[cfg(feature = "author-files")]
    Edit {
        /// The edits, in order.
        edits: Vec<crate::file::FileEdit>,
        /// Whether it is made when it does not exist.
        create: bool,
    },
    /// Migrates it: former names renamed, the format brought to the current one.
    Migrate,
    /// Reads it again, writes nothing.
    Reload,
    /// Removes it, its last version kept.
    #[cfg(feature = "author-files")]
    Remove,
}

impl FileChange {
    /// Whether the call reads the file again, migrated or not, and edits nothing of it: a file
    /// that did not change swaps nothing (`docs/design/reglages.md`, amendment 18, point 8).
    fn reads_again(&self) -> bool {
        matches!(self, Self::Reload | Self::Migrate)
    }

    /// Whether the file is removed.
    fn removes(&self) -> bool {
        match self {
            #[cfg(feature = "author-files")]
            Self::Remove => true,
            _ => false,
        }
    }
}

/// One file of a work, prepared at S2.
pub(crate) struct FileWork {
    /// The source it feeds.
    pub(crate) layer: FileLayer,
    /// Where it is.
    pub(crate) path: StoragePath,
    /// The hash of the content the registry holds for it; none when it holds none.
    pub(crate) held: Option<ContentHash>,
    /// The settings the registry holds for it.
    pub(crate) names: Vec<SettingKey>,
    /// Whether it held profiles, conditions, limits or an order: its shape.
    pub(crate) shaped: bool,
    /// What the call does to it.
    pub(crate) change: FileChange,
    /// Whether the registry takes it in once written: a file it does not read (a file migrated
    /// that no source holds) is only written.
    pub(crate) swaps: bool,
    /// For a file of the player, the count of changes not written of its profile when the
    /// work was prepared (0: none). Not 0, the file is read again or migrated whole, whatever
    /// its hash, present or not; once read, its write is forgotten. If the count rose
    /// meanwhile, 0 at the start or not, the file is not taken in (`docs/design/reglages.md`,
    /// amendment 18, point 13).
    pub(crate) pending: u64,
    /// Whether the registry holds the file refused whole, no text of it: read again, it is
    /// swapped whatever it gives, an absent file included, never taken as unchanged
    /// (`docs/design/reglages.md`, amendment 49, point 20).
    pub(crate) held_unreadable: bool,
    /// The values the registry holds for it, copied at S2 when it holds a file, which a text read
    /// is compared to rather than taking every setting as changed: the file for all the projects,
    /// values only, a few dozen lines (`docs/design/reglages.md`, amendments 26 point 12 and
    /// 49 point 6). Given back to be freed off the frame at the end applied.
    pub(crate) held_source: Option<SourceSnapshot>,
}

impl FileWork {
    /// The file the registry holds as `snapshot` (none when it holds none), at `path`.
    pub(crate) fn of(
        layer: FileLayer,
        path: StoragePath,
        snapshot: Option<&SourceSnapshot>,
        change: FileChange,
    ) -> Self {
        Self {
            layer,
            path,
            held: snapshot
                .and_then(|snapshot| snapshot.origin.as_ref().map(|origin| origin.content)),
            names: snapshot.map_or_else(Vec::new, keys_of),
            shaped: snapshot.is_some_and(|snapshot| {
                !snapshot.profiles.is_empty()
                    || !snapshot.conditions.is_empty()
                    || !snapshot.limits.is_empty()
                    || snapshot.platform_order.is_some()
            }),
            change,
            swaps: true,
            pending: 0,
            held_source: None,
            held_unreadable: false,
        }
    }

    /// The file for all the projects at `path`, as the registry holds it: a text changed on the
    /// disk is compared to that source, so that only the settings whose entry differs are
    /// changed.
    pub(crate) fn all_projects(
        registry: &SettingsRegistry,
        path: StoragePath,
        change: FileChange,
    ) -> Self {
        let held = &registry.all_projects;
        // A file refused whole holds no text: never taken as unchanged, never changed on the
        // disk since its reading.
        let text_held = !registry.all_projects_unreadable;
        // Only a file it holds is compared to, and only its values: no profile, no limit.
        let held_source = (text_held && held.origin.is_some()).then(|| SourceSnapshot {
            values: held.values.clone(),
            ..SourceSnapshot::default()
        });
        let work = Self::of(FileLayer::AllProjects, path, Some(held), change);
        Self {
            held_source,
            held: work.held.filter(|_| text_held),
            held_unreadable: !text_held,
            ..work
        }
    }

    /// The same file, written without the registry taking it in.
    pub(crate) fn unswapped(mut self) -> Self {
        self.swaps = false;
        self
    }

    /// Whether the call leaves this file as it is: no edit, nothing to read again.
    fn is_idle(&self) -> bool {
        match &self.change {
            #[cfg(feature = "author-files")]
            FileChange::Edit { edits, .. } => edits.is_empty(),
            _ => false,
        }
    }

    /// Whether it is a file of the author (TOML), which a build without them neither reads nor
    /// writes: by the one rule of the format (`files::file_format`, by its layer then its
    /// extension), which a build without them answers by `AUTHOR_FILES_ABSENT`.
    fn is_author_file(&self) -> bool {
        match crate::commands::files::file_format(&self.path.relative, self.layer) {
            Ok(format) => matches!(format, SettingsFileFormat::Toml),
            Err(error) => error.code == codes::AUTHOR_FILES_ABSENT,
        }
    }

    /// The file of the player it is, by its source: `Some(None)` for the file of the user,
    /// `Some(Some(profile))` for that of a user profile.
    pub(crate) fn player_file(&self) -> Option<Option<UserProfileId>> {
        match self.layer {
            FileLayer::User => Some(None),
            FileLayer::UserProfile(profile) => Some(Some(profile)),
            _ => None,
        }
    }
}

/// The settings a source names: its values, the values of its profiles, its limits.
fn keys_of(snapshot: &SourceSnapshot) -> Vec<SettingKey> {
    let mut keys: Vec<SettingKey> = snapshot.values.iter().map(|(key, _)| *key).collect();
    for profile in &snapshot.profiles {
        keys.extend(profile.values.iter().map(|entry| entry.key));
    }
    keys.extend(snapshot.limits.iter().map(|limit| limit.key));
    keys.sort_unstable();
    keys.dedup();
    keys
}

/// What a work on the files carries from its preparation to its job and to its end applied:
/// the compiler (none in a dry run), the files, what the job made.
#[derive(Default)]
pub(crate) struct AuthorWork {
    compiler: Option<ProfileCompiler>,
    files: Vec<FileWork>,
    own: RegistrySettings,
    limits: FileLimits,
    /// The schema a new file of the author names on its first line, in the project.
    #[cfg(feature = "author-files")]
    schema: Option<String>,
    /// The settings whose entries the call writes: refused once written, the answer says so.
    written: Vec<SettingKey>,
    /// What the call fills of them, for what its answer says (`docs/design/reglages.md`,
    /// amendment 45).
    aim: Aim,
    /// The entries of the session to clear once the files are in (`setting.save`), each with
    /// the value written: an entry the session changed meanwhile stays.
    clear_session: Vec<(SettingKey, EntryValue)>,
    /// The files of the player this work holds (`None`: the file of the user), let go at its
    /// end applied.
    held_users: Vec<Option<UserProfileId>>,
    /// The warnings the preparation found.
    warnings: Vec<ErrorCode>,
    /// What the job made: the sources to swap, in order; none for a file the registry does not
    /// take in.
    prepared: Vec<Option<Box<PreparedSource>>>,
    /// What a migration did.
    pub(crate) report: MigrationReport,
    /// Whether a file changed on the disk without being read again.
    changed_on_disk: bool,
}

impl AuthorWork {
    /// A work on `files`, with the settings `setting.*` of the moment.
    pub(crate) fn new(service: &SettingsService, files: Vec<FileWork>) -> Self {
        let settings = service.file_settings();
        Self {
            files,
            own: service.registry().registry_settings().clone(),
            limits: settings.file_limits(),
            #[cfg(feature = "author-files")]
            schema: settings
                .schema_directive
                .then(|| settings.schema_path.clone()),
            ..Self::default()
        }
    }

    /// The settings the call writes, and what it fills of them (`Aim`).
    #[cfg(feature = "author-files")]
    pub(crate) fn writes(mut self, keys: Vec<SettingKey>, aim: Aim) -> Self {
        self.written = keys;
        self.aim = aim;
        self
    }

    /// The entries of the session to clear once the files are in, with the values written.
    #[cfg(feature = "author-files")]
    pub(crate) fn then_clear_session(mut self, entries: Vec<(SettingKey, EntryValue)>) -> Self {
        self.clear_session = entries;
        self
    }

    /// A warning of the preparation, for the answer.
    #[cfg(feature = "author-files")]
    pub(crate) fn warn(mut self, code: ErrorCode) -> Self {
        self.warnings.push(code);
        self
    }
}

/// The text of `setting.all_projects_file` as the registry runs it; empty when its set is not
/// declared (no such source).
fn all_projects_text(registry: &SettingsRegistry) -> &str {
    registry
        .current(FileSettings::DECL, None)
        .and_then(|set| t3dd_reflect::value_as::<FileSettings>(set))
        .map_or("", |settings| &settings.all_projects_file)
}

/// Whether `path` is the file for all the projects, as `setting.all_projects_file` names it,
/// whatever the profile of the host: how a path a call names is known as that file.
pub(crate) fn is_all_projects_path(registry: &SettingsRegistry, path: &StoragePath) -> bool {
    crate::commands::declared::all_projects_path(all_projects_text(registry)).as_ref() == Some(path)
}

/// The file for all the projects where this host has that source: a host whose profile reads it
/// (`Source::read_by`) and whose `setting.all_projects_file` names a file
/// (`docs/design/reglages.md`, amendment 26, points 5 and 8). A build without the files of the
/// author refuses first (`setting.author_files_absent`), then a host without the source
/// (`setting.all_projects_absent`, its profile named): nothing is written, read or swapped.
pub(crate) fn all_projects_place(registry: &SettingsRegistry) -> Result<StoragePath, CommandError> {
    if !cfg!(feature = "author-files") {
        return Err(author_files_absent());
    }
    crate::commands::declared::all_projects_file_of(registry.profile, all_projects_text(registry))
        .ok_or_else(|| all_projects_absent(registry))
}

/// A path written `root:path` by a call.
pub(crate) fn storage_path(text: &str) -> Result<StoragePath, CommandError> {
    path_fits(text)?;
    StoragePath::parse(text).ok_or_else(|| {
        failure(
            t3dd_command::codes::INVALID_ARGUMENTS,
            format!("{text}: a path is `root:path`, as `project:settings/project.toml`"),
        )
    })
}

/// A path a call gives refused when it is longer than a path may be, in bytes (the argument
/// is bounded in characters): read in place, nothing made.
pub(crate) fn path_fits(text: &str) -> Result<(), CommandError> {
    if text.len() > PATH_BYTES {
        return Err(failure(
            t3dd_command::codes::INVALID_ARGUMENTS,
            format!(
                "a path of {} bytes: a path holds {PATH_BYTES} at most",
                text.len()
            ),
        ));
    }
    Ok(())
}

/// Refuses `text` when it is no path of the project (`project_path_refusal`), with the bound
/// of its length when it is too long.
pub(crate) fn project_path_fits(text: &str) -> Result<(), CommandError> {
    path_fits(text)?;
    match project_path_refusal(text) {
        Some(reason) => Err(failure(
            t3dd_command::codes::INVALID_ARGUMENTS,
            format!("{text}: {reason}"),
        )),
        None => Ok(()),
    }
}

/// Why `text` is no path of the project a setting or a call may name, if it is not, the rule
/// it breaks said: longer than a path of the engine, empty, with a control character, with
/// another separator than `/`, with an empty folder (a `/` at its start or its end, `//`), or
/// with a folder `.` or `..`. Every text the path of the engine would read otherwise is
/// refused: what is written is the path, as it is (`docs/design/reglages.md`, amendment 19,
/// point 48 (c)). The one check of a path of the project: `setting.schema_path` at its write,
/// the `path` of `setting.schema.generate` at its call (point 41 (a)).
pub(crate) fn project_path_refusal(text: &str) -> Option<&'static str> {
    if text.len() > PATH_BYTES {
        return Some(PATH_TOO_LONG);
    }
    if text.is_empty() {
        return Some(PATH_EMPTY);
    }
    if text.chars().any(char::is_control) {
        return Some(PATH_CONTROL);
    }
    if text.contains(['\\', ':']) {
        return Some(PATH_SEPARATOR);
    }
    let mut folders = text.split('/');
    if folders.clone().any(str::is_empty) {
        return Some(PATH_EMPTY_FOLDER);
    }
    // What is left reads as written: every rule of the path of the engine is said here.
    folders
        .any(|folder| folder == "." || folder == "..")
        .then_some(PATH_DOTS)
}

/// Why a path is refused: its length.
const PATH_TOO_LONG: &str = "a path holds the bytes of a path of the engine at most";

/// Why a path is refused: it is empty.
const PATH_EMPTY: &str = "a path of the project is not empty";

/// Why a path is refused: a control character, a line break among them.
const PATH_CONTROL: &str = "a path of the project holds no control character";

/// Why a path is refused: another separator.
const PATH_SEPARATOR: &str =
    "a path of the project separates its folders by `/` alone, without `\\` or `:`";

/// Why a path is refused: an empty folder.
const PATH_EMPTY_FOLDER: &str = "a path of the project is relative and has no empty folder: \
                                 no `/` at its start or at its end, no `//`";

/// Why a path is refused: a folder that is no folder.
const PATH_DOTS: &str =
    "a path of the project names no folder `.` or `..`: it never climbs out of the project";

/// A name of a platform or a profile, as a call gives it.
pub(crate) fn name_key(text: &str) -> Result<NameKey, CommandError> {
    NameKey::new(text).map_err(|_| {
        failure(
            t3dd_command::codes::INVALID_ARGUMENTS,
            format!(
                "{text}: a name is `[a-z][a-z0-9_]*`, {} bytes at most",
                t3dd_base::NAME_KEY_MAX_BYTES
            ),
        )
    })
}

/// The preparation of a work on the files, at S2: made by `make` (the validation and the
/// changes); refused by a build without the files of the author when it touches one; answered
/// at once when it changes nothing; then the compiler taken, or the call waits for it. A dry
/// run takes nothing.
pub(crate) fn prepare(
    ctx: &mut ControlCtx<'_>,
    make: impl FnOnce(&mut SettingsService) -> Result<AuthorWork, CommandError>,
) -> Result<Prepared, CommandError> {
    let dry_run = ctx.site().dry_run();
    let prepared = ctx
        .with_module_state::<SettingsService, _>(|service| {
            let mut work = make(service)?;
            if !cfg!(feature = "author-files") && work.files.iter().any(FileWork::is_author_file) {
                return Err(author_files_absent());
            }
            if work.files.iter().all(FileWork::is_idle) {
                return Ok((None, work.warnings));
            }
            if !dry_run {
                // A file of the player is held while the work runs on it, as a write of it is
                // (`docs/design/reglages.md`, amendment 18, point 3); held elsewhere, the call
                // waits.
                for profile in work.files.iter().filter_map(FileWork::player_file) {
                    if !service.hold_user_file(profile) {
                        // Stopped before its work starts: each file let go as it was, a
                        // write stopped for good left stopped.
                        for held in work.held_users.drain(..) {
                            service.unhold_user_file(held);
                        }
                        return Ok((Some(None), Vec::new()));
                    }
                    work.held_users.push(profile);
                }
                match service.take_compiler() {
                    Some(compiler) => work.compiler = Some(compiler),
                    None => {
                        // Stopped before its work starts: each file let go as it was, a
                        // write stopped for good left stopped.
                        for held in work.held_users.drain(..) {
                            service.unhold_user_file(held);
                        }
                        return Ok((Some(None), Vec::new()));
                    }
                }
            }
            let warnings = core::mem::take(&mut work.warnings);
            Ok((Some(Some(work)), warnings))
        })
        .map_err(|_| no_service())??;
    let (work, warnings) = prepared;
    for code in warnings {
        ctx.site().warn(code);
    }
    Ok(match work {
        None => Prepared::Answered(Applied::Unchanged),
        Some(None) => Prepared::Later,
        Some(Some(work)) => Prepared::Job(Box::new(work)),
    })
}

/// The work handed to a job.
fn handed_work(
    handed: Option<&mut (dyn core::any::Any + Send)>,
) -> Result<&mut AuthorWork, CommandError> {
    handed
        .and_then(|handed| handed.downcast_mut::<AuthorWork>())
        .ok_or_else(crate::commands::session::internal)
}

/// The job of a work on the files: reads, changes, writes in one batch, reads back as sources
/// and compiles their shape. The work stays where it was handed: a step run again from its
/// start finds it whole, and the end applied gives its compiler back.
pub(crate) fn run(result: &mut FileWritten, ctx: &mut JobCtx<'_>) -> Result<JobStep, CommandError> {
    let index = catalog(ctx.registry())?.index();
    run_work(index, result, ctx)
}

/// The edits of a file of the author applied to `read`, or a new file made of them.
#[cfg(feature = "author-files")]
fn edited(
    file: &FileWork,
    edits: &[crate::file::FileEdit],
    create: bool,
    read: Option<&SettingsText>,
    schema: Option<&str>,
    index: &DeclIndex,
) -> Result<String, SettingsFileError> {
    match read {
        Some(read) => crate::file::edit_settings_file(&read.text, edits, index),
        None if create => {
            // The file for all the projects names no schema: the schema is a project's, and that
            // file is no project's (`docs/design/reglages.md`, amendment 26, point 4).
            let directive = schema
                .filter(|_| file.layer != FileLayer::AllProjects)
                .map(|schema| crate::file::schema_directive(&file.path.relative, schema));
            crate::file::new_settings_file(directive.as_deref(), edits, index)
        }
        None => Err(SettingsFileError::not_found(&file.path)),
    }
}

/// What a file is read and written with: the settings `setting.*` of the moment, the schema a
/// new file names.
struct FileContext<'w> {
    own: &'w RegistrySettings,
    /// What a file of the player is read with: `own`, its cap of every list at the most it
    /// admits when the work carries the file of the project.
    player_own: &'w RegistrySettings,
    limits: &'w FileLimits,
    #[cfg(feature = "author-files")]
    schema: Option<&'w str>,
}

impl FileContext<'_> {
    /// What `file` is read with.
    fn own_of(&self, file: &FileWork) -> &RegistrySettings {
        if file.player_file().is_some() {
            self.player_own
        } else {
            self.own
        }
    }
}

/// The text a file gets from its change; none when the call writes nothing to it. A migration
/// says what it did in `report`.
fn new_text(
    file: &FileWork,
    read: Option<&SettingsText>,
    context: &FileContext<'_>,
    index: &DeclIndex,
    report: &mut MigrationReport,
) -> Result<Option<String>, SettingsFileError> {
    match &file.change {
        #[cfg(feature = "author-files")]
        FileChange::Edit { edits, create } => {
            edited(file, edits, *create, read, context.schema, index).map(Some)
        }
        FileChange::Migrate => {
            let read = read.ok_or_else(|| SettingsFileError::not_found(&file.path))?;
            let format = crate::commands::files::file_format(&file.path.relative, file.layer)
                .map_err(SettingsFileError::of_argument)?;
            let (text, migrated) = match format {
                SettingsFileFormat::Json => migrate_player_file(&read.text, index, context.limits)?,
                #[cfg(feature = "author-files")]
                SettingsFileFormat::Toml => crate::file::migrate_settings_file(&read.text, index)?,
                // Never reached: the preparation refuses a file of the author first.
                #[cfg(not(feature = "author-files"))]
                SettingsFileFormat::Toml => {
                    return Err(SettingsFileError::author_files_absent());
                }
            };
            *report = migrated;
            Ok(Some(text))
        }
        _ => Ok(None),
    }
}

/// The text `text` of `file` read as the source it feeds.
fn parse(
    file: &FileWork,
    text: &str,
    content: ContentHash,
    context: &FileContext<'_>,
    index: &DeclIndex,
) -> Result<ParsedSettingsFile, CommandError> {
    crate::commands::files::parse_file(
        &file.path,
        file.layer,
        text,
        content,
        (index, context.own_of(file), context.limits),
    )
}

/// The work of the job, on the work handed, borrowed: nothing is taken out of it, so that a
/// step run again from its start finds it whole. What the job answers is set whole, never
/// added to: a step run again answers once.
fn run_work(
    index: &DeclIndex,
    result: &mut FileWritten,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let work = handed_work(ctx.handed())?;
    let paths: Vec<StoragePath> = work.files.iter().map(|file| file.path.clone()).collect();
    let limits = work.limits;
    // Every text first: a file that cannot be read writes nothing of the call.
    // The file for all the projects read again that cannot be read at all is taken in refused
    // whole, as at the start: the other files of the call are read again all the same
    // (`docs/design/reglages.md`, amendment 49). Every other fault stops the call.
    // A call holds one file for all the projects at most: its place, when it is read again.
    let all_projects_reload = work.files.iter().position(|file| {
        file.layer == FileLayer::AllProjects && matches!(file.change, FileChange::Reload)
    });
    let mut reads: Vec<Option<SettingsText>> = Vec::with_capacity(paths.len());
    let mut unread: Option<ParsedSettingsFile> = None;
    for (at, path) in paths.iter().enumerate() {
        match read_settings_text(&mut ctx.files(), path, &limits) {
            Ok(read) => reads.push(read),
            Err(error) if all_projects_reload == Some(at) && !error.is_waiting() => {
                reads.push(None);
                unread = Some(crate::file::unread_file(
                    FileLayer::AllProjects,
                    path,
                    error,
                ));
            }
            Err(error) => return Err(settings_file_error(&error)),
        }
    }
    let work = handed_work(ctx.handed())?;
    let AuthorWork {
        compiler,
        files,
        own,
        limits,
        #[cfg(feature = "author-files")]
        schema,
        prepared,
        report,
        changed_on_disk,
        ..
    } = work;
    // A work that carries the file of the project reads the files of the player at the most
    // the cap of every list admits, as a launch does: the project may raise the cap, and its
    // swap, first, makes the cap each is judged at.
    let players_at_most = files
        .iter()
        .any(|file| file.layer == FileLayer::Project)
        .then(|| RegistrySettings {
            max_list_items: LIST_ITEMS_MOST,
            ..own.clone()
        });
    let context = FileContext {
        own,
        player_own: players_at_most.as_ref().unwrap_or(own),
        limits,
        #[cfg(feature = "author-files")]
        schema: schema.as_deref(),
    };
    // Then every new text: a file that cannot be changed writes nothing of the call either.
    let mut texts: Vec<Option<String>> = Vec::with_capacity(files.len());
    for (file, read) in files.iter().zip(&reads) {
        let text = new_text(file, read.as_ref(), &context, index, report)
            .map_err(|error| settings_file_error(&error))?;
        // A text that did not change is not written again: no copy, no event.
        texts.push(text.filter(|text| read.as_ref().is_none_or(|read| read.text != *text)));
    }
    // Each file read back as the source it feeds, before anything is written: the work is
    // made whole from the texts, then the files are written and removed at the end.
    prepared.clear();
    let mut changed = 0_u32;
    let mut on_disk = false;
    // The faults of a file whose swap is skipped; the swaps of the end applied add theirs.
    let mut refused = Vec::new();
    for (at, ((file, read), text)) in files.iter().zip(&reads).zip(&texts).enumerate() {
        // Not read at all: refused whole, every setting it held changed.
        if all_projects_reload == Some(at)
            && let Some(parsed) = unread.take()
        {
            let mut source = prepare_source(&SourceSnapshot::default(), parsed);
            widen(&mut source, file);
            changed = changed.saturating_add(t3dd_base::noise::saturated_u32(source.changed.len()));
            prepared.push(Some(Box::new(source)));
            continue;
        }
        let held = read.as_ref().map(|read| read.content);
        // A file read again unchanged (the hash the registry holds) swaps nothing. A file
        // edited to the same text is not written, but is swapped against the text read: a line
        // the registry refused before and admits now is taken back.
        let edited = !file.change.reads_again() && !file.change.removes();
        let unchanged = file.change.reads_again()
            && text.is_none()
            && held == file.held
            && file.pending == 0
            && !file.held_unreadable;
        if !file.swaps || unchanged {
            prepared.push(None);
            continue;
        }
        let now = match (text.as_deref(), read) {
            _ if file.change.removes() => None,
            (Some(text), _) => Some((text, ContentHash::of(text.as_bytes()))),
            (None, Some(read)) => Some((read.text.as_str(), read.content)),
            (None, None) => None,
        };
        let read_text = now.is_some();
        // Against the text read when it is what the registry holds and the call changed it or
        // edited it; otherwise every setting of both is taken as changed.
        // A file of the player with a change not written yet never is: the registry holds
        // more than it says.
        let against_read =
            held.is_some() && held == file.held && (text.is_some() || edited) && file.pending == 0;
        // Edited to the very text the registry holds: read once, nothing changed but the
        // settings the registry does not hold (`beyond_held`).
        let same_text = against_read && text.is_none();
        let mut source = match now {
            Some((now, content)) if same_text => {
                let mut source = prepare_source(
                    &SourceSnapshot::default(),
                    parse(file, now, content, &context, index)?,
                );
                source.changed.clear();
                source.shape_changed = false;
                source.moved = false;
                source
            }
            Some((now, content)) => {
                let parsed = parse(file, now, content, &context, index)?;
                // The source compared to: the text read before, or the one the registry holds,
                // borrowed as it is.
                let read_before;
                let none = SourceSnapshot::default();
                let old = match (against_read, read) {
                    (true, Some(read)) => {
                        read_before = prepare_source(
                            &none,
                            parse(file, &read.text, read.content, &context, index)?,
                        )
                        .snapshot;
                        &read_before
                    }
                    _ => file.held_source.as_ref().unwrap_or(&none),
                };
                prepare_source(old, parsed)
            }
            None => PreparedSource::empty(file.layer),
        };
        if against_read {
            // Compared to the source the registry holds: a setting it does not hold (refused
            // before, admitted now) is changed though its line is not.
            beyond_held(&mut source, file);
            // The same text, every line held already: nothing to swap. The faults of its
            // reading are said all the same, as a swap would say them.
            if same_text && source.changed.is_empty() {
                for error in &source.errors {
                    crate::commands::files::push_refused_entries(index, error, &mut refused);
                }
                prepared.push(None);
                continue;
            }
        } else {
            // A text read compared to the source the registry holds: the changes are those of
            // its entries. Otherwise, a file gone among them, every setting it held is changed.
            if file.held_source.is_none() || !read_text {
                widen(&mut source, file);
            }
            on_disk |= file.held.is_some()
                && held != file.held
                && !matches!(file.change, FileChange::Reload)
                && !file.change.removes();
        }
        if let Some(compiler) = compiler.as_mut() {
            compiler.compile(&mut source, own);
        }
        changed = changed.saturating_add(t3dd_base::noise::saturated_u32(source.changed.len()));
        prepared.push(Some(Box::new(source)));
    }
    *changed_on_disk = on_disk;
    result.changed = changed;
    result.refused = refused;
    // The paths are the work's, copied: the work handed is borrowed no more once these are
    // made.
    let removed: Vec<&StoragePath> = paths
        .iter()
        .zip(files.iter().zip(&reads))
        .filter_map(|(path, (file, read))| {
            (file.change.removes() && read.is_some()).then_some(path)
        })
        .collect();
    let writes: Vec<FileWrite<'_>> = paths
        .iter()
        .zip(&texts)
        .filter_map(|(path, text)| {
            text.as_ref().map(|text| FileWrite {
                path,
                bytes: text.as_bytes(),
            })
        })
        .collect();
    let mut answered = Vec::new();
    if !writes.is_empty() {
        let written = ctx.replace_files(&writes)?;
        answered.extend(written.files.iter().map(|file| file.path.to_text()));
    }
    if !removed.is_empty() {
        // A file removed keeps its last version in the common store of copies.
        let gone = ctx.remove_files(&removed)?;
        answered.extend(gone.files.iter().map(|file| file.path.to_text()));
    }
    result.files = answered;
    Ok(JobStep::Done)
}

/// A source prepared against the text read: every setting it poses that the registry does not
/// hold for the file (a line refused before and admitted now) is taken as changed too.
fn beyond_held(prepared: &mut PreparedSource, file: &FileWork) {
    let before = prepared.changed.len();
    for key in keys_of(&prepared.snapshot) {
        if file.names.binary_search(&key).is_err() {
            prepared.changed.push(key);
        }
    }
    if prepared.changed.len() > before {
        prepared.changed.sort_unstable();
        prepared.changed.dedup();
    }
}

/// A source prepared against no former text: every setting the registry held for it is taken
/// as changed too, and its shape as new.
fn widen(prepared: &mut PreparedSource, file: &FileWork) {
    prepared.changed.extend_from_slice(&file.names);
    prepared.changed.sort_unstable();
    prepared.changed.dedup();
    prepared.shape_changed |= file.shaped
        || !prepared.snapshot.profiles.is_empty()
        || !prepared.snapshot.conditions.is_empty()
        || !prepared.snapshot.limits.is_empty()
        || prepared.snapshot.platform_order.is_some();
}

/// The end applied at S2: the compiler given back, whatever became of the job; then, the job
/// done and not a dry run, the sources swapped in the pass, the session cleared when asked,
/// and the state read back. A value the registry refuses once written answers
/// `setting.written_not_applied`. Gives back the work, for what the caller reads of it.
pub(crate) fn apply(
    result: &mut FileWritten,
    ctx: &mut EditCtx<'_>,
) -> Result<Option<Box<AuthorWork>>, CommandError> {
    let Some(Ok(mut work)) = ctx
        .take_handed()
        .map(|handed| handed.downcast::<AuthorWork>())
    else {
        return Err(crate::commands::session::internal());
    };
    let finished = ctx.job_outcome() == JobState::Finished && !ctx.dry_run();
    let call = ctx.site().invocation();
    let compiler = work.compiler.take();
    let held_users = core::mem::take(&mut work.held_users);
    let mut changed_during_read = false;
    let (refused, said) = ctx
        .with_module_state::<SettingsService, _>(|service| {
            if let Some(compiler) = compiler {
                service.give_back_compiler(compiler);
            }
            // A file of the player read again or migrated: changed in the registry while it
            // was read (its count of changes rose, from 0 or not), it is not taken in: the most
            // recent change wins and its write stays due. Otherwise a change not written yet
            // goes, and nothing is due for it any more (`docs/design/reglages.md`,
            // amendment 18, point 13).
            if finished {
                let AuthorWork {
                    files,
                    prepared,
                    changed_on_disk,
                    ..
                } = &mut *work;
                for (file, source) in files.iter().zip(prepared.iter_mut()) {
                    // Every file of the player, a write due at the start or not: a change made
                    // during the work is never undone.
                    let Some(profile) = file.player_file() else {
                        continue;
                    };
                    if service.user_generation(profile) == file.pending {
                        if file.pending != 0 {
                            service.forget_user_change(profile);
                        }
                    } else if let Some(source) = source.take() {
                        let skipped = t3dd_base::noise::saturated_u32(source.changed.len());
                        result.changed = result.changed.saturating_sub(skipped);
                        service.release_prepared(source);
                        changed_during_read = true;
                        // Not taken in, its change on the disk is not either. Only a migration
                        // says one (a reading never does), and it has this file alone.
                        *changed_on_disk = false;
                    }
                }
            }
            // The values compared to leave to be freed off the frame.
            for file in &mut work.files {
                if let Some(held) = file.held_source.take() {
                    service.release_source(held);
                }
            }
            for profile in held_users {
                service.release_user_file(profile);
            }
            if finished {
                pose(service, call, &mut work, result)
            } else {
                Ok((Vec::new(), Said::default()))
            }
        })
        .map_err(|_| no_service())??;
    if !finished {
        return Ok(None);
    }
    if work.changed_on_disk {
        ctx.site().warn(codes::warnings::FILE_CHANGED_ON_DISK);
    }
    if changed_during_read {
        ctx.site().warn(codes::warnings::CHANGED_DURING_READ);
    }
    // A value written that a stronger position masks, or that another setting of its set
    // outweighs, or that outweighs another (`docs/design/reglages.md` §3.8, amendment 45): never
    // without effect in silence (REG-14).
    for code in said.codes() {
        ctx.site().warn(code);
    }
    if !refused.is_empty() {
        return Err(failure(
            codes::WRITTEN_NOT_APPLIED,
            format!(
                "{}: written in the file, then refused by the registry, whose state changed meanwhile; the line stays, read as refused; backup.restore gives the former file back",
                refused.join(", ")
            ),
        ));
    }
    Ok(Some(work))
}

/// The sources of the work swapped in the pass; the names of the settings written and refused,
/// and what `setting.masked` and `setting.outweighs` say of those not refused (`Said`).
fn pose(
    service: &mut SettingsService,
    call: InvocationId,
    work: &mut AuthorWork,
    result: &mut FileWritten,
) -> Result<(Vec<String>, Said), CommandError> {
    let mut refused: Vec<SettingKey> = Vec::new();
    for prepared in work.prepared.drain(..).flatten() {
        // The file written: a line of another file the judgment took out is no value of the
        // call refused (N3).
        let path = prepared
            .snapshot
            .origin
            .as_ref()
            .map_or_else(Box::default, |origin| origin.path.clone());
        let ReplyOutcome::Swapped(swapped) =
            service.apply_call(call, SettingsEntry::SwapSource(prepared))
        else {
            return Err(crate::commands::session::internal());
        };
        let index = service.registry().decl_index();
        for error in &swapped.errors {
            crate::commands::files::push_refused_entries(index, error, &mut result.refused);
        }
        result.refused.extend(
            swapped
                .refused
                .iter()
                .map(|line| crate::commands::files::refused_line(index, line)),
        );
        // Written then refused: an entry the registry refused (after the errors of the
        // reading), or a line its judgment took out, of a setting the call wrote. An error of
        // the reading is no refusal of a value written well.
        refused.extend(
            swapped
                .errors
                .iter()
                .skip(swapped.read_errors)
                .chain(
                    swapped
                        .refused
                        .iter()
                        .filter(|(file, _, _)| *file == path)
                        .map(|(_, _, error)| error),
                )
                .filter_map(|error| error.key.filter(|key| work.written.contains(key))),
        );
    }
    // Looked up once per setting below: a set, never a walk of the list.
    let refused_set: HashSet<SettingKey> = refused.iter().copied().collect();
    // The session gives up only what was written, not refused, and still as written: an entry
    // the session changed during the job stays (`docs/design/reglages.md`, amendment 18,
    // point 5).
    for (key, value) in core::mem::take(&mut work.clear_session) {
        let registry = service.registry();
        let still = registry
            .session
            .get(key.index())
            .and_then(Option::as_ref)
            .is_some_and(|entry| entry.value == value);
        if !still || refused_set.contains(&key) {
            continue;
        }
        let name = Box::from(registry.name(key));
        let request = ClearRequest {
            what: ClearWhat::One(SettingTarget::Name(name)),
            source: Source::Session,
        };
        // What its judgment refuses is the answer of the call, as the refusals of its swaps
        // (`docs/design/reglages.md`, amendment 19, point 51 (c)).
        if let ReplyOutcome::Cleared(Ok(cleared)) =
            service.apply_call(call, SettingsEntry::Clear(request))
        {
            let index = service.registry().decl_index();
            result.refused.extend(
                cleared
                    .refused
                    .iter()
                    .map(|line| crate::commands::files::refused_line(index, line)),
            );
        }
    }
    let registry = service.registry();
    let mut texts = ValueTexts::new(registry.decl_index());
    let mut states: Vec<SettingState> = Vec::new();
    let mut said = Said::default();
    for key in &work.written {
        let of_key = written_states_of(
            registry,
            &mut texts,
            (*key, Address::Common),
            work.aim,
            &mut states,
        )?;
        // A value the registry refused acts nowhere: nothing to say of it but its refusal.
        if !refused_set.contains(key) {
            said = said.and(of_key);
        }
    }
    result.states = states;
    let refused: Vec<String> = refused
        .iter()
        .map(|key| String::from(registry.name(*key)))
        .collect();
    Ok((refused, said))
}
