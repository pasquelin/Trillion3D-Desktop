//! The commands that write or read again the files of settings the registry holds, in three times
//! (`001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md` §3.11,
//! `001-socle-du-moteur-et-reglages/171-reglages-surface-de-commande.md` §9,
//! `001-socle-du-moteur-et-reglages/191-reglages-decision-016-validation.md`, point 8):
//! `setting.project.*`, `setting.platform.*`, `setting.profile.*` that write,
//! `setting.save {to: project|platform}`, `setting.file.migrate`, `setting.file.reload`.
//!
//! The file for all the projects (shown « Global », `setting.all_projects.*`, `setting.save {to:
//! all_projects}`) goes the same way, under the root `user`, on a host of development alone
//! (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`): it names no schema.
//!
//! 1. **At S2, the preparation**: the full validation by the registry (§3.8), the list of the
//!    changes, the hash of the content the registry holds for each file and the settings it
//!    holds, the settings `setting.*` of the moment. It takes the compiler of the profiles: one
//!    work on the files at a time, without a lock; when another holds it, the command waits for
//!    it (`Prepared::Later`).
//! 2. **The job** reads each text (a bounded read), edits it keeping its form, writes every
//!    file of the call in one batch by `replace_files` (the former versions kept; a text that
//!    did not change is not written again), removes the files a call removes by
//!    `remove_files` (their last versions kept); a file another program wrote since it was read
//!    is put back, and the call answers `command.conflict` (`replace_unchanged`); reads each back
//!    as a source and prepares its swap: against the text read when its hash is the one handed,
//!    otherwise (the file changed by hand without being read again) every setting of both is taken as changed, and the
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
#[cfg(feature = "author-files")]
use t3dd_command::PersistCtx;
use t3dd_command::{
    Applied, CommandError, ControlCtx, EditCtx, FileWrite, InvocationId, JobCtx, JobState, JobStep,
    ObserveCtx, Plan, Prepared, RemovedFiles, StorageError, StoragePath, StorageReads,
    WrittenFiles,
};

use crate::address::{Address, UserProfileId};
use crate::codes;
use crate::commands::admin_writes::{MarkedTargets, keep_marked_values, marked_file_kept, names};
use crate::commands::answer::{
    ValueTexts, all_projects_absent, author_files_absent, catalog, failure, no_service, search,
    settings_file_error,
};
use crate::commands::catalog::SettingsCatalog;
use crate::commands::declared::FileSettings;
use crate::commands::former::session_value;
use crate::commands::forms::{FileWritten, NamedValue, NamesArgs, PATH_BYTES, SettingState};
use crate::commands::observe::{Aim, Said, written_states_of};
use crate::commands::search::SettingsSearch;
use crate::commands::service::SettingsService;
use crate::commands::session::{
    MarkedChange, clear_one, file_write_lines, many_writes, mark_plan, marked_plan, names_text,
    one_write,
};
use crate::decl::Source;
use crate::file::{
    AUTHOR_EXTENSION, FileLimits, MigrationReport, SettingsFileError, SettingsFileFormat,
    SettingsText, migrate_player_file, read_settings_text,
};
use crate::index::{DeclIndex, SettingKey};
use crate::own::{LIST_ITEMS_MOST, RegistrySettings};
use crate::registry::types::{ReplyOutcome, SettingsEntry};
use crate::registry::{ProfileCompiler, SettingsRegistry};
use crate::source::{
    EntryValue, FileLayer, ParsedSettingsFile, PreparedSource, SourceSnapshot, prepare_source,
};

/// Fixed (format): the folder of the files of settings, in the project: the one place of the
/// project file, the platform files and the files of profiles.
pub const SETTINGS_FOLDER: &str = "settings";
/// Fixed (format): the file of the project, in the project: a name of format, the one every
/// project has, which the facade and the tooling read from here.
pub const PROJECT_FILE: &str =
    t3dd_base::joined_text!(SETTINGS_FOLDER, "/project", AUTHOR_EXTENSION);
/// Fixed (format): the folder of the platform files, in the project.
pub const PLATFORMS_FOLDER: &str = t3dd_base::joined_text!(SETTINGS_FOLDER, "/platforms");
/// Fixed (format): the folder of the files of profiles of the project.
pub const PROFILES_FOLDER: &str = t3dd_base::joined_text!(SETTINGS_FOLDER, "/profiles");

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
    /// Writes values to a file of the author, posed or removed, keeping its form
    /// (`author_values_text`); makes it when it does not exist and `create`
    /// (`001-socle-du-moteur-et-reglages/230-reglages-decision-052-validation.md`, point 7).
    #[cfg(feature = "author-files")]
    Values {
        /// The values, in the order of the call.
        values: Vec<crate::file::AuthorValue>,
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
    /// that did not change swaps nothing (`001-socle-du-moteur-et-reglages/193-reglages-decision-018-validation.md`, point 8).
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
    /// For a file of the player, the count of changes not written of its profile when the work was
    /// prepared (0: none). Not 0, the file is read again or migrated whole, whatever its hash,
    /// present or not; once read, its write is forgotten. If the count rose meanwhile, 0 at the
    /// start or not, the file is not taken in
    /// (`001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md`,
    /// `001-socle-du-moteur-et-reglages/193-reglages-decision-018-validation.md`, point 13).
    pub(crate) pending: u64,
    /// Whether the registry holds the file refused whole, no text of it: read again, it is
    /// swapped whatever it gives, an absent file included, never taken as unchanged
    /// (`001-socle-du-moteur-et-reglages/227-reglages-decision-049-la-source-global-telle-que-le-lot-lecrit.md`, point 20).
    pub(crate) held_unreadable: bool,
    /// The values the registry holds for it, copied at S2 when it holds a file, which a text read
    /// is compared to rather than taking every setting as changed: the file for all the projects,
    /// values only, a few dozen lines (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md` point 12 and
    /// `001-socle-du-moteur-et-reglages/227-reglages-decision-049-la-source-global-telle-que-le-lot-lecrit.md` point 6). Given back to be freed off the frame at the end applied.
    pub(crate) held_source: Option<SourceSnapshot>,
    /// For a file read again, what the registry holds of it, copied at S2: kept as a copy before a
    /// text another tool wrote replaces it
    /// (`001-socle-du-moteur-et-reglages/201-reglages-decision-023-destructrice.md`, point 4).
    pub(crate) in_memory: Option<SourceSnapshot>,
    /// What the registry holds for it of the settings marked `admin`, copied at S2.
    pub(crate) marked: SourceSnapshot,
    /// The settings marked `admin` whose entry the job left unapplied, its caller without the
    /// scope `admin`: the file says something else of them.
    pub(crate) unapplied: Vec<SettingKey>,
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
            in_memory: None,
            marked: SourceSnapshot::default(),
            unapplied: Vec::new(),
        }
    }

    /// The same file, with what the registry holds of it: nothing when that is empty, nor for a file
    /// the engine ships, which no call writes.
    pub(crate) fn remembering(mut self, source: SourceSnapshot) -> Self {
        let empty = self.layer == FileLayer::EngineProfiles
            || source.values.is_empty()
                && source.profiles.is_empty()
                && source.conditions.is_empty()
                && source.limits.is_empty()
                && source.platform_order.is_none();
        self.in_memory = (!empty).then_some(source);
        self
    }

    /// The text of what the registry holds of this file, when the text `read` of the disk is about
    /// to replace it and says something else.
    fn text_given_up(
        &self,
        read: Option<&SettingsText>,
        index: &DeclIndex,
    ) -> Result<Option<String>, SettingsFileError> {
        let Some(source) = self
            .in_memory
            .as_ref()
            .filter(|_| matches!(self.change, FileChange::Reload))
        else {
            return Ok(None);
        };
        let of_player = || {
            let mut text = String::new();
            crate::file::write_player_file(
                index,
                source,
                &crate::file::KeptEntries::default(),
                "",
                &mut text,
            )
            .map(|()| text)
        };
        #[cfg(feature = "author-files")]
        let text = if self.is_author_file() {
            crate::file::author_source_text(source, index)
        } else {
            of_player()
        }?;
        // A build without the files of the author refuses one before its work.
        #[cfg(not(feature = "author-files"))]
        let text = of_player()?;
        Ok(Some(text).filter(|text| read.is_none_or(|read| read.text != *text)))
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
            #[cfg(feature = "author-files")]
            FileChange::Values { values, .. } => values.is_empty(),
            _ => false,
        }
    }

    /// Whether it is a file of the author (TOML), which a build without them neither reads nor
    /// writes: by the one rule of the format (`files::file_format`, by its layer then its
    /// extension), which a build without them answers by `AUTHOR_FILES_ABSENT`.
    pub(crate) fn is_author_file(&self) -> bool {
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

/// A file the registry reads, that a call may name by a path written another way: the job asks
/// the storage, never S2, which reads no disk.
struct KnownFile {
    /// Its path, as the registry holds it; kept once its work is taken, so that a step run again
    /// asks the storage the same questions in the same order.
    path: StoragePath,
    /// What the call does to it, when it is the one named; none once taken.
    work: Option<FileWork>,
}

/// A path a call names and the registry does not know under this spelling, which the job asks the
/// storage.
struct AskedPath {
    path: StoragePath,
    /// The files the registry reads that it may name.
    known: Vec<KnownFile>,
    /// The file it must not be, on a host without its source.
    absent: Option<AbsentSource>,
}

/// The file for all the projects on a host without that source, with the refusal of a call that
/// names it: nothing of it is read, written nor swapped
/// (`001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md`,
/// `001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`, points 5 and 8).
#[derive(Clone)]
pub(crate) struct AbsentSource {
    path: StoragePath,
    refusal: CommandError,
}

impl AbsentSource {
    /// Refuses `path` when its text is the one of that file (`setting.all_projects_absent`, after
    /// `setting.author_files_absent` in a build without the files of the author). Any other text
    /// may name it too: the file is given, for the job to ask the storage (`is_not`); none on a
    /// host that has the source, or whose setting names no file.
    pub(crate) fn of(
        registry: &SettingsRegistry,
        path: &StoragePath,
    ) -> Result<Option<Self>, CommandError> {
        let text = all_projects_text(registry);
        let Some(file) = crate::commands::declared::all_projects_path(text) else {
            return Ok(None);
        };
        match all_projects_place(registry) {
            Ok(_) => Ok(None),
            Err(refusal) if file == *path => Err(refusal),
            Err(refusal) => Ok(Some(Self {
                path: file,
                refusal,
            })),
        }
    }

    /// Refuses `asked` when the storage says it is this file, written another way.
    pub(crate) fn is_not(
        &self,
        ctx: &mut JobCtx<'_>,
        asked: &StoragePath,
    ) -> Result<(), CommandError> {
        match place_of_same(ctx, asked, core::slice::from_ref(&self.path))? {
            Some(_) => Err(self.refusal.clone()),
            None => Ok(()),
        }
    }
}

/// What a work on the files carries from its preparation to its job and to its end applied:
/// the compiler (none in a dry run), the files, what the job made.
#[derive(Default)]
pub(crate) struct AuthorWork {
    compiler: Option<ProfileCompiler>,
    files: Vec<FileWork>,
    /// The path the registry does not know under this spelling: the job takes the one of the
    /// files it reads that is this very file (`recognized`).
    asked: Option<AskedPath>,
    own: RegistrySettings,
    limits: FileLimits,
    /// The schema a new file of the author names on its first line, in the project.
    #[cfg(feature = "author-files")]
    schema: Option<String>,
    /// The settings whose entries the call writes: refused once written, the answer says so.
    written: Vec<SettingKey>,
    /// What the call fills of them, for what its answer says
    /// (`001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md`,
    /// `001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`).
    aim: Aim,
    /// The setting the call limits in a platform, with that platform.
    #[cfg(feature = "author-files")]
    limited: Option<(SettingKey, NameKey)>,
    /// The entries of the session to clear once the files are in (`setting.save`), each with
    /// the value written: an entry the session changed meanwhile stays.
    clear_session: Vec<(SettingKey, EntryValue)>,
    /// Whether the values written are those of the session (`setting.save`), which it may keep.
    saves_session: bool,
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
    /// The files put back that do not read at all, each with why ([`set_unread_aside`]).
    set_aside: Vec<(StoragePath, CommandError)>,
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

    /// The same work, whose path `asked` may name one of `known`, the files the registry reads,
    /// written another way: that file then takes the place of the one of the work, and what the
    /// call does to it. It is refused when it is `absent`.
    pub(crate) fn or_known(
        mut self,
        asked: StoragePath,
        known: Vec<FileWork>,
        absent: Option<AbsentSource>,
    ) -> Self {
        let known = known
            .into_iter()
            .map(|work| KnownFile {
                path: work.path.clone(),
                work: Some(work),
            })
            .collect();
        self.asked = Some(AskedPath {
            path: asked,
            known,
            absent,
        });
        self
    }

    /// The files of the work.
    pub(crate) fn files(&self) -> &[FileWork] {
        &self.files
    }

    /// The files set aside, each with why.
    pub(crate) fn set_aside(&self) -> &[(StoragePath, CommandError)] {
        &self.set_aside
    }

    /// One more file to read.
    pub(crate) fn add_file(&mut self, file: FileWork) {
        self.files.push(file);
    }

    /// Leaves out of the work the files `keep` refuses. What was taken for them at S2 is given back
    /// at the end applied all the same.
    pub(crate) fn keep_files(&mut self, keep: impl FnMut(&FileWork) -> bool) {
        self.files.retain(keep);
    }

    /// What the registry holds of each file is not to be kept as a copy when `replaced`, in the order
    /// of the files, says the hash of a version kept already that is the same.
    pub(crate) fn forget_kept(&mut self, replaced: &[Option<ContentHash>]) {
        for (file, replaced) in self.files.iter_mut().zip(replaced) {
            if replaced.is_some() && *replaced == file.held && file.pending == 0 {
                file.in_memory = None;
            }
        }
    }

    /// The registry takes none of the files in: they could not be read.
    pub(crate) fn takes_nothing_in(&mut self) {
        self.prepared.clear();
    }

    /// Every file the work may touch: its own, then those its path may name.
    fn every_file(&mut self) -> impl Iterator<Item = &mut FileWork> {
        let known = self.asked.iter_mut().flat_map(|asked| &mut asked.known);
        self.files
            .iter_mut()
            .chain(known.filter_map(|known| known.work.as_mut()))
    }

    /// The settings the call writes, and what it fills of them (`Aim`).
    #[cfg(feature = "author-files")]
    pub(crate) fn writes(mut self, keys: Vec<SettingKey>, aim: Aim) -> Self {
        self.written = keys;
        self.aim = aim;
        self
    }

    /// The call writes a limit of a platform on a setting.
    #[cfg(feature = "author-files")]
    pub(crate) fn limiting(mut self, limited: Option<(SettingKey, NameKey)>) -> Self {
        self.limited = limited;
        self
    }

    /// The values written are those of the session: the entries it gives up once the files are in,
    /// with the values written.
    #[cfg(feature = "author-files")]
    pub(crate) fn saving_session(mut self, given_up: Vec<(SettingKey, EntryValue)>) -> Self {
        self.saves_session = true;
        self.clear_session = given_up;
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
/// (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`, points 5 and 8). A build without the files of the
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
            format!("{text}: a path is `root:path`, as `project:{PROJECT_FILE}`"),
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
pub fn project_path_fits(text: &str) -> Result<(), CommandError> {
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
/// with a folder `.` or `..`. Every text the path of the engine would read otherwise is refused:
/// what is written is the path, as it is
/// (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
/// point 48 (c)). The one check of a path of the project: `setting.schema_path` at its write, the
/// `path` of `setting.schema.generate` at its call (point 41 (a)).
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
    let admin = ctx.caller_grants().admin();
    let prepared = ctx
        .with_module_state::<SettingsService, _>(|service| {
            let mut work = make(service)?;
            for file in work.every_file() {
                if !admin {
                    file.marked = service.registry().marked_of(file.layer);
                } else if service.has_unapplied(file.layer) {
                    // An entry of it waited for the scope `admin`: the same text says more now.
                    file.held = None;
                }
            }
            if !cfg!(feature = "author-files") && work.files.iter().any(FileWork::is_author_file) {
                return Err(author_files_absent());
            }
            if work.every_file().all(|file| file.is_idle()) {
                return Ok((None, work.warnings));
            }
            if !dry_run {
                // A file of the player is held while the work runs on it, as a write of it is
                // (`001-socle-du-moteur-et-reglages/193-reglages-decision-018-validation.md`, point 3); held elsewhere, the call
                // waits.
                let mut players: Vec<Option<UserProfileId>> = Vec::new();
                for profile in work.every_file().filter_map(|file| file.player_file()) {
                    if !players.contains(&profile) {
                        players.push(profile);
                    }
                }
                for profile in players {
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
pub(crate) fn handed_work(
    handed: Option<&mut (dyn core::any::Any + Send)>,
) -> Result<&mut AuthorWork, CommandError> {
    handed
        .and_then(|handed| handed.downcast_mut::<AuthorWork>())
        .ok_or_else(crate::commands::session::internal)
}

/// Sets aside the files of the work that do not read at all, each with why: the others are read
/// all the same. A step run again finds those set aside before; the storage that answers later is
/// the error.
pub(crate) fn set_unread_aside(ctx: &mut JobCtx<'_>) -> Result<(), CommandError> {
    let catalog = catalog(ctx.registry())?;
    let work = handed_work(ctx.handed())?;
    let limits = work.limits;
    let paths: Vec<StoragePath> = work.files.iter().map(|file| file.path.clone()).collect();
    for path in paths {
        let read = read_settings_text(&mut ctx.files(), &path, &limits);
        let work = handed_work(ctx.handed())?;
        let Some(at) = work.files.iter().position(|file| file.path == path) else {
            continue;
        };
        let error = match read {
            Ok(None) => continue,
            Ok(Some(read)) => match crate::commands::files::parse_file(
                &path,
                work.files[at].layer,
                &read.text,
                read.content,
                (catalog.index(), &work.own, &limits),
            ) {
                Ok(parsed) if parsed.whole_refused => parsed.errors.first().map(|error| {
                    let text = crate::registry::types::line_refusal_text(&path.to_text(), error);
                    failure(error.code, text)
                }),
                Ok(_) => continue,
                Err(error) => Some(error),
            },
            Err(error) if error.is_waiting() => return Err(settings_file_error(&error)),
            Err(error) => Some(settings_file_error(&error)),
        };
        work.files.remove(at);
        let error = error.unwrap_or_else(|| no_file_read(&path.to_text()));
        work.set_aside.push((path, error));
    }
    Ok(())
}

/// The job of a work on the files: reads, changes, writes in one batch, reads back as sources
/// and compiles their shape. The work stays where it was handed: a step run again from its
/// start finds it whole, and the end applied gives its compiler back.
pub(crate) fn run(result: &mut FileWritten, ctx: &mut JobCtx<'_>) -> Result<JobStep, CommandError> {
    let catalog = catalog(ctx.registry())?;
    run_work(catalog, result, ctx)
}

/// Takes, for the work, the file the registry reads that its path names written another way:
/// the storage says which, by the identity of the file (`StorageOp::SameFile`), so that nothing
/// is supposed of the case of its names. Refused when the work then holds no file.
fn recognized(ctx: &mut JobCtx<'_>) -> Result<(), CommandError> {
    let Some(AskedPath {
        path,
        known,
        absent,
    }) = &handed_work(ctx.handed())?.asked
    else {
        return Ok(());
    };
    let (asked, absent) = (path.clone(), absent.clone());
    let paths: Vec<StoragePath> = known.iter().map(|known| known.path.clone()).collect();
    if let Some(absent) = absent {
        absent.is_not(ctx, &asked)?;
    }
    let found = place_of_same(ctx, &asked, &paths)?;
    let work = handed_work(ctx.handed())?;
    if let Some(at) = found
        && let Some(asked) = &mut work.asked
        && let Some(mut file) = asked.known.get_mut(at).and_then(|known| known.work.take())
    {
        if let Some(named) = work.files.pop() {
            file.change = named.change;
        }
        work.files = vec![file];
    }
    if work.files.is_empty() {
        return Err(no_file_read(&asked.to_text()));
    }
    Ok(())
}

/// The place, among `paths`, of the one that names the very file `asked` does, as the storage
/// says it (`StorageOp::SameFile`): the one question every command asks of a path the registry
/// does not know by its text.
pub(crate) fn place_of_same(
    ctx: &mut JobCtx<'_>,
    asked: &StoragePath,
    paths: &[StoragePath],
) -> Result<Option<usize>, CommandError> {
    for (at, path) in paths.iter().enumerate() {
        match ctx.files().same_file(asked, path) {
            Ok(true) => return Ok(Some(at)),
            Err(error) if error.waiting => return Err(stored(error)),
            // A file the storage cannot look at is not known as this one.
            _ => {}
        }
    }
    Ok(None)
}

/// The refusal of a path that names no file the registry reads.
pub(crate) fn no_file_read(path: &str) -> CommandError {
    failure(
        t3dd_command::codes::NOT_FOUND,
        format!("{path}: no file the registry reads; setting.file.list lists them"),
    )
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
            let directive = new_file_directive(&file.path, file.layer, schema);
            crate::file::new_settings_file(directive.as_deref(), edits, index)
        }
        None => Err(SettingsFileError::not_found(&file.path)),
    }
}

/// The directive a new file of the author at `path`, of the source `layer`, names on its first
/// line: the path of `schema` from the file, when the directive is on (`schema`). The file for
/// all the projects names none: the schema is a project's, and that file is no project's
/// (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`, point 4). The one rule, for an edit and for values.
#[cfg(feature = "author-files")]
fn new_file_directive(
    path: &StoragePath,
    layer: FileLayer,
    schema: Option<&str>,
) -> Option<String> {
    schema
        .filter(|_| layer != FileLayer::AllProjects)
        .map(|schema| crate::file::schema_directive(&path.relative, schema))
}

/// The values of a file of the author written to `read`, or a new file made of them; `None` when
/// the text is the one read.
#[cfg(feature = "author-files")]
fn valued(
    file: &FileWork,
    values: &[crate::file::AuthorValue],
    create: bool,
    read: Option<&SettingsText>,
    schema: Option<&str>,
    index: &DeclIndex,
) -> Result<Option<String>, SettingsFileError> {
    // The directive is made only for a file made.
    let directive = match read {
        None if create => new_file_directive(&file.path, file.layer, schema),
        _ => None,
    };
    let new_file = if create {
        crate::file::NewAuthorFile::Made {
            directive: directive.as_deref(),
        }
    } else {
        crate::file::NewAuthorFile::Refused { path: &file.path }
    };
    crate::file::author_values_text(read.map(|read| read.text.as_str()), values, new_file, index)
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
        #[cfg(feature = "author-files")]
        FileChange::Values { values, create } => {
            valued(file, values, *create, read, context.schema, index)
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
    catalog: &SettingsCatalog,
    result: &mut FileWritten,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let index = catalog.index();
    let admin = ctx.caller_grants().admin();
    recognized(ctx)?;
    let work = handed_work(ctx.handed())?;
    let paths: Vec<StoragePath> = work.files.iter().map(|file| file.path.clone()).collect();
    let limits = work.limits;
    // Every text first: a file that cannot be read writes nothing of the call.
    // The file for all the projects read again that cannot be read at all is taken in refused
    // whole, as at the start: the other files of the call are read again all the same
    // (`001-socle-du-moteur-et-reglages/227-reglages-decision-049-la-source-global-telle-que-le-lot-lecrit.md`). Every other fault stops the call.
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
        files,
        own,
        limits,
        #[cfg(feature = "author-files")]
        schema,
        prepared,
        report,
        changed_on_disk,
        written,
        #[cfg(feature = "author-files")]
        limited,
        ..
    } = work;
    if !admin
        && let Some(refusal) = files
            .iter()
            .filter(|file| file.change.removes())
            .find_map(|file| marked_file_kept(catalog, &file.path, &file.marked))
    {
        return Err(refusal);
    }
    // What the call itself writes, which its caller may: the gate asked a person.
    #[cfg(feature = "author-files")]
    let limited_key = limited.as_ref().map(|(key, _)| *key);
    #[cfg(not(feature = "author-files"))]
    let limited_key = None;
    let own_keys: Vec<_> = written.iter().copied().chain(limited_key).collect();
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
    // What the registry holds of the files another tool rewrote, kept before they replace it.
    let mut given_up: Vec<(StoragePath, String)> = Vec::new();
    // For each file, the entries marked `admin` its caller may not apply.
    let mut unapplied: Vec<Vec<SettingKey>> = vec![Vec::new(); files.len()];
    for (at, ((file, read), text)) in files.iter().zip(&reads).zip(&texts).enumerate() {
        // Not read at all: refused whole, every setting it held changed.
        if all_projects_reload == Some(at)
            && let Some(parsed) = unread.take()
        {
            let mut source = prepare_source(&SourceSnapshot::default(), parsed);
            widen(&mut source, file);
            unapplied[at] = if admin {
                Vec::new()
            } else {
                keep_marked_values(catalog, &mut source, &file.marked, &own_keys, &mut refused)
            };
            given_up.extend(
                file.text_given_up(None, index)
                    .map_err(|error| settings_file_error(&error))?
                    .map(|text| (file.path.clone(), text)),
            );
            changed = changed.saturating_add(t3dd_base::saturated_u32(source.changed.len()));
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
        given_up.extend(
            file.text_given_up(read.as_ref(), index)
                .map_err(|error| settings_file_error(&error))?
                .map(|text| (file.path.clone(), text)),
        );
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
        if !admin && !file.change.removes() {
            unapplied[at] =
                keep_marked_values(catalog, &mut source, &file.marked, &own_keys, &mut refused);
        }
        // The same text, every line held already: nothing to swap. The faults of its reading are
        // said all the same, as a swap would say them.
        if same_text && source.changed.is_empty() {
            for error in &source.errors {
                crate::commands::files::push_refused_entries(index, error, &mut refused);
            }
            prepared.push(None);
            continue;
        }
        changed = changed.saturating_add(t3dd_base::saturated_u32(source.changed.len()));
        prepared.push(Some(Box::new(source)));
    }
    *changed_on_disk = on_disk;
    result.changed = changed;
    result.refused = refused;
    // The paths are the work's, copied: the work handed is borrowed no more once these are
    // made.
    let (removed, gone_read): (Vec<&StoragePath>, Vec<ContentHash>) = paths
        .iter()
        .zip(files.iter().zip(&reads))
        .filter(|(_, (file, _))| file.change.removes())
        .filter_map(|(path, (_, read))| Some((path, read.as_ref()?.content)))
        .unzip();
    let (writes, held): (Vec<FileWrite<'_>>, Vec<Option<ContentHash>>) = paths
        .iter()
        .zip(texts.iter().zip(&reads))
        .filter_map(|(path, (text, read))| {
            let write = FileWrite {
                path,
                bytes: text.as_ref()?.as_bytes(),
            };
            Some((write, read.as_ref().map(|read| read.content)))
        })
        .unzip();
    for (file, unapplied) in handed_work(ctx.handed())?.files.iter_mut().zip(unapplied) {
        file.unapplied = unapplied;
    }
    if !given_up.is_empty() {
        // Before anything is applied: a copy that cannot be written refuses the call.
        let copies: Vec<FileWrite<'_>> = given_up
            .iter()
            .map(|(path, text)| FileWrite {
                path,
                bytes: text.as_bytes(),
            })
            .collect();
        ctx.keep_copies(&copies)?;
    }
    let mut answered = Vec::new();
    let mut written = WrittenFiles::default();
    if !writes.is_empty() {
        written = replace_unchanged(ctx, &writes, &held)?;
        answered.extend(written.files.iter().map(|file| file.path.to_text()));
    }
    if !removed.is_empty() {
        // A file removed keeps its last version in the common store of copies.
        let gone = remove_unchanged(ctx, &removed, &gone_read, &written)?;
        answered.extend(gone.files.iter().map(|file| file.path.to_text()));
    }
    // The compiler takes the files in once they are on the disk, never before: a call refused,
    // by a conflict or by the storage, leaves it as the registry is.
    let AuthorWork {
        compiler,
        own,
        prepared,
        ..
    } = handed_work(ctx.handed())?;
    if let Some(compiler) = compiler {
        for source in prepared.iter_mut().flatten() {
            compiler.compile(source, own);
        }
    }
    result.files = answered;
    Ok(JobStep::Done)
}

/// What writes files the one way a command does, and reads them: a job, or the handler of a tool.
pub(crate) trait FileWriter {
    /// The files, to read.
    fn storage(&mut self) -> Result<StorageReads<'_>, CommandError>;
    /// The file put back as the call found it ([`JobCtx::take_back`]).
    fn take_back(
        &mut self,
        path: &StoragePath,
        left: Option<ContentHash>,
        copy: Option<&StoragePath>,
    ) -> Result<(), StorageError>;
    /// The files written in one batch, their former versions kept.
    fn replace(&mut self, files: &[FileWrite<'_>]) -> Result<WrittenFiles, CommandError>;
}

impl FileWriter for JobCtx<'_> {
    fn storage(&mut self) -> Result<StorageReads<'_>, CommandError> {
        Ok(self.files())
    }

    fn take_back(
        &mut self,
        path: &StoragePath,
        left: Option<ContentHash>,
        copy: Option<&StoragePath>,
    ) -> Result<(), StorageError> {
        self.take_back(path, left, copy)
    }

    fn replace(&mut self, files: &[FileWrite<'_>]) -> Result<WrittenFiles, CommandError> {
        self.replace_files(files)
    }
}

#[cfg(feature = "author-files")]
impl FileWriter for PersistCtx<'_> {
    fn storage(&mut self) -> Result<StorageReads<'_>, CommandError> {
        self.files()
    }

    fn take_back(
        &mut self,
        path: &StoragePath,
        left: Option<ContentHash>,
        copy: Option<&StoragePath>,
    ) -> Result<(), StorageError> {
        self.take_back(path, left, copy)
    }

    fn replace(&mut self, files: &[FileWrite<'_>]) -> Result<WrittenFiles, CommandError> {
        self.replace_files(files)
    }
}

/// Writes `files`, each made from a text read before (`read`: the hash of that text, `None` for a
/// file that did not exist), and refuses with `command.conflict` when another program wrote one
/// of them since: each file of the batch is put back as that write found it, and nothing of the
/// call holds.
///
/// The copy a write keeps is the version it replaced: its hash says whether that was the text
/// read. Nothing more is read when the files are only planned. No system replaces a file on the
/// condition of its content, so two moments, each very short, stay out of sight: a program that
/// puts another file under the name between the keeping of the copy and the rename of the same
/// batch, and one that does so between the reading of the file and its putting back
/// ([`JobCtx::take_back`]).
///
/// A kept copy that cannot be read leaves the write unjudged: the call is refused, and every file
/// put back too. A file that cannot be put back leaves the others put back all the same: the answer
/// is then the refusal of the storage, which names each such file and the copy that keeps its text.
pub(crate) fn replace_unchanged(
    ctx: &mut dyn FileWriter,
    files: &[FileWrite<'_>],
    read: &[Option<ContentHash>],
) -> Result<WrittenFiles, CommandError> {
    let written = ctx.replace(files)?;
    if written.dry_run {
        return Ok(written);
    }
    let touched = touched_by_write(ctx, &written)?;
    let refused = touched
        .iter()
        .zip(read)
        .find_map(|(file, read)| file.refusal(*read));
    match refused {
        Some(refusal) => Err(undo(ctx, refusal, &touched)),
        None => Ok(written),
    }
}

/// Removes the files `paths`, each read before (`read`: the hash of its text), in the call that
/// made the write `written`; refuses with `command.conflict` when another program wrote one of
/// them since: the files removed and those written are put back, and nothing of the call holds.
fn remove_unchanged(
    ctx: &mut JobCtx<'_>,
    paths: &[&StoragePath],
    read: &[ContentHash],
    written: &WrittenFiles,
) -> Result<RemovedFiles, CommandError> {
    let gone = match ctx.remove_files(paths) {
        Ok(gone) => gone,
        Err(error) if error.code() == t3dd_command::codes::STORAGE_WAITING => return Err(error),
        // Nothing of the call holds: what it wrote goes back too.
        Err(error) => {
            let touched = touched_by_write(ctx, written)?;
            return Err(undo(ctx, error, &touched));
        }
    };
    if gone.dry_run {
        return Ok(gone);
    }
    let mut touched = Vec::with_capacity(gone.files.len());
    for file in &gone.files {
        touched.push(Touched::read(ctx, &file.path, None, file.backup.as_ref())?);
    }
    let refused = touched.iter().find_map(|file| {
        let (_, read) = paths
            .iter()
            .zip(read)
            .find(|(path, _)| ***path == file.path)?;
        file.refusal(Some(*read))
    });
    let Some(refusal) = refused else {
        return Ok(gone);
    };
    touched.extend(touched_by_write(ctx, written)?);
    Err(undo(ctx, refusal, &touched))
}

/// A file a call wrote or removed: what the call left there and the version it found.
struct Touched {
    path: StoragePath,
    /// The hash of the bytes the call left; none for a file it removed.
    left: Option<ContentHash>,
    /// The version found; none for a file that did not exist.
    former: Option<Former>,
}

/// The version of a file a call found: its kept copy, and its bytes or why they cannot be read.
struct Former {
    copy: StoragePath,
    bytes: Result<Vec<u8>, StorageError>,
}

impl Touched {
    /// The file at `path`, the version found read in `copy`. A copy that cannot be read is held
    /// as such: the other files of the call are judged and put back all the same.
    fn read(
        ctx: &mut dyn FileWriter,
        path: &StoragePath,
        left: Option<ContentHash>,
        copy: Option<&StoragePath>,
    ) -> Result<Self, CommandError> {
        let former = match copy {
            Some(copy) => {
                let bytes = ctx.storage()?.read(copy);
                if let Err(error) = &bytes
                    && error.waiting
                {
                    return Err(stored(error.clone()));
                }
                Some(Former {
                    copy: copy.clone(),
                    bytes,
                })
            }
            None => None,
        };
        Ok(Self {
            path: path.clone(),
            left,
            former,
        })
    }

    /// Why the call is refused for this file, whose text read before was `read`: another program
    /// wrote it since, or the copy that would say so cannot be read; none when the version found
    /// is the one read.
    fn refusal(&self, read: Option<ContentHash>) -> Option<CommandError> {
        let found = match &self.former {
            Some(former) => match &former.bytes {
                Ok(bytes) => Some(ContentHash::of(bytes)),
                Err(error) => return Some(stored(error.clone())),
            },
            None => None,
        };
        (found != read).then(|| {
            settings_file_error(&SettingsFileError::Conflict {
                path: self.path.to_text().into_boxed_str(),
            })
        })
    }
}

/// The files of the write `written`, the version each replaced read in its kept copy.
fn touched_by_write(
    ctx: &mut dyn FileWriter,
    written: &WrittenFiles,
) -> Result<Vec<Touched>, CommandError> {
    let mut touched = Vec::with_capacity(written.files.len());
    for file in &written.files {
        touched.push(Touched::read(
            ctx,
            &file.path,
            Some(file.hash),
            file.backup.as_ref(),
        )?);
    }
    Ok(touched)
}

/// Puts back every file of `touched`, the call refused by `refusal`: that refusal, or, when some
/// could not be put back, the one of the storage, which names each of them and its kept copy.
fn undo(ctx: &mut dyn FileWriter, refusal: CommandError, touched: &[Touched]) -> CommandError {
    let mut left: Option<StorageError> = None;
    for file in touched {
        let copy = file.former.as_ref().map(|former| &former.copy);
        let put = ctx.take_back(&file.path, file.left, copy);
        match put {
            Ok(()) => {}
            Err(error) if error.waiting => return stored(error),
            Err(error) => match &mut left {
                Some(first) => {
                    first.cause = format!(
                        "{}; not put back either: {}: {}",
                        first.cause,
                        file.path.to_text(),
                        error.cause
                    );
                }
                None => {
                    left = Some(StorageError {
                        path: file.path.to_text(),
                        ..error
                    });
                }
            },
        }
    }
    left.map_or(refusal, stored)
}

/// A refusal of the storage, as a command answers it.
pub(crate) fn stored(error: StorageError) -> CommandError {
    settings_file_error(&SettingsFileError::Storage(error))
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
    let commands = ctx.site().registry();
    let compiler = work.compiler.take();
    let held_users = core::mem::take(&mut work.held_users);
    let mut changed_during_read = false;
    let (refused, said) = ctx
        .with_module_state::<SettingsService, _>(|service| {
            if let Some(compiler) = compiler {
                service.give_back_compiler(compiler);
            }
            // A file of the player read again or migrated: changed in the registry while it was
            // read (its count of changes rose, from 0 or not), it is not taken in: the most recent
            // change wins and its write stays due. Otherwise a change not written yet goes, and
            // nothing is due for it any more
            // (`001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md`,
            // `001-socle-du-moteur-et-reglages/193-reglages-decision-018-validation.md`, point 13).
            if finished {
                let AuthorWork {
                    files,
                    prepared,
                    changed_on_disk,
                    ..
                } = &mut *work;
                for (file, source) in files.iter().zip(prepared.iter_mut()) {
                    // A source swapped in says anew what of it waits for the scope `admin`.
                    if source.is_some() {
                        service.say_unapplied(file.layer, &file.unapplied);
                    }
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
                        let skipped = t3dd_base::saturated_u32(source.changed.len());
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
            for file in work.every_file() {
                if let Some(held) = file.held_source.take() {
                    service.release_source(held);
                }
                if let Some(held) = file.in_memory.take() {
                    service.release_source(held);
                }
            }
            for profile in held_users {
                service.release_user_file(profile);
            }
            if finished {
                pose(service, call, commands, &mut work, result)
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
    // A value written that a stronger position masks, or that another setting of its set outweighs,
    // or that outweighs another
    // (`001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.8,
    // `001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`):
    // never without effect in silence (REG-14).
    for code in said.codes() {
        ctx.site().warn(code);
    }
    if !refused.is_empty() {
        return Err(written_not_applied(&refused));
    }
    Ok(Some(work))
}

/// The refusal of a write whose values, `refused` by name, are in the file but refused by the
/// registry once read back (`setting.written_not_applied`): what the host answers, and a tool
/// that reads its file back (`001-socle-du-moteur-et-reglages/232-reglages-decision-054-la-reponse-du-schema-et-les-listes-de-codes-d.md`). A name refused by several
/// entries is said once, in the order of its first refusal.
pub fn written_not_applied(refused: &[String]) -> CommandError {
    let mut seen = HashSet::with_capacity(refused.len());
    let named: Vec<&str> = refused
        .iter()
        .map(String::as_str)
        .filter(|name| seen.insert(*name))
        .collect();
    failure(
        codes::WRITTEN_NOT_APPLIED,
        format!(
            "{}: written in the file, then refused by the registry, whose state changed meanwhile; the line stays, read as refused; backup.restore gives the former file back",
            named.join(", ")
        ),
    )
}

/// The sources of the work swapped in the pass; the names of the settings written and refused,
/// and what `setting.masked` and `setting.outweighs` say of those not refused (`Said`).
fn pose(
    service: &mut SettingsService,
    call: InvocationId,
    commands: &t3dd_command::Registry,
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
            service.apply_call(call, commands, SettingsEntry::SwapSource(prepared))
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
    // the session changed during the job stays (`001-socle-du-moteur-et-reglages/193-reglages-decision-018-validation.md`,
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
        let name: Box<str> = Box::from(registry.name(key));
        let left = session_value(registry, &name, &value);
        // What its judgment refuses is the answer of the call, as the refusals of its swaps
        // (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
        // point 51 (c)).
        if let Some(cleared) = clear_one(service, call, commands, name, Source::Session) {
            result.left_session.extend(left);
            let index = service.registry().decl_index();
            result.refused.extend(
                cleared
                    .refused
                    .iter()
                    .map(|line| crate::commands::files::refused_line(index, line)),
            );
        }
    }
    // A value written the same as the one that waits for its reload: its file is not swapped, so
    // its wait is said again here, for its reload to be tried once more (a reload refused, say),
    // once the session gave up what it gives up. A value the swaps changed was said already, the
    // same; one in force asks nothing.
    for &key in work.written.iter().filter(|key| !refused_set.contains(key)) {
        if work.saves_session {
            service.say_saved_waits_again(call, key, work.aim);
        } else {
            service.say_written_waits_again(call, key, work.aim);
        }
    }
    // The same for a limit written the same, which bounds the value that waits.
    #[cfg(feature = "author-files")]
    if let Some(limited) = work.limited.filter(|(key, _)| !refused_set.contains(key)) {
        service.say_bounded_waits_again(call, limited);
    }
    let registry = service.registry();
    let (states, said) = states_written(registry, work.aim, &work.written, |key| {
        refused_set.contains(&key)
    })?;
    result.states = states;
    let refused: Vec<String> = refused
        .iter()
        .map(|key| String::from(registry.name(*key)))
        .collect();
    Ok((refused, said))
}

/// The states of the settings `written` read back after a write of a file that fills `aim`, and
/// what they say (`Said`), a setting `refused` (written, then refused once read back) saying
/// nothing: the end of every write of a file of the host (`pose`) and of a tool
/// ([`written_states`]; `001-socle-du-moteur-et-reglages/230-reglages-decision-052-validation.md`, point 10).
fn states_written(
    registry: &SettingsRegistry,
    aim: Aim,
    written: &[SettingKey],
    refused: impl Fn(SettingKey) -> bool,
) -> Result<(Vec<SettingState>, Said), CommandError> {
    let mut texts = ValueTexts::new(registry.decl_index());
    let mut states: Vec<SettingState> = Vec::new();
    let mut said = Said::default();
    for &key in written {
        let of_key = written_states_of(
            registry,
            &mut texts,
            (key, Address::Common),
            aim,
            &mut states,
        )?;
        // A value the registry refused acts nowhere: nothing to say of it but its refusal.
        if !refused(key) {
            said = said.and(of_key);
        }
    }
    Ok((states, said))
}

// ----- the answers of a write of a file of the author, on a registry alone ------------------

/// The files of the author a call writes values to by name, outside the platforms and the
/// profiles (`001-socle-du-moteur-et-reglages/230-reglages-decision-052-validation.md`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AuthorTarget {
    /// `settings/project.toml`.
    Project,
    /// The file for all the projects of the person (shown « Global »).
    AllProjects,
}

impl AuthorTarget {
    /// The source the file feeds.
    pub(crate) fn source(self) -> Source {
        match self {
            Self::Project => Source::Project,
            Self::AllProjects => Source::AllProjects,
        }
    }

    /// The file, as a plan names it.
    fn place(self) -> &'static str {
        match self {
            Self::Project => PROJECT_FILE,
            Self::AllProjects => "the all-projects file",
        }
    }

    /// What a write of values to the file fills, for what its answer says (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`).
    #[cfg(feature = "author-files")]
    pub(crate) fn written_aim(self) -> Aim {
        Aim::Direct(crate::Position::direct(self.source(), false))
    }

    /// What a removal of values from the file fills.
    #[cfg(feature = "author-files")]
    pub(crate) fn cleared_aim(self) -> Aim {
        Aim::Cleared(crate::Position::direct(self.source(), false))
    }
}

/// A write of a file of the author, as a call gives it.
#[derive(Clone, Copy, Debug)]
pub enum AuthorWrite<'a> {
    /// One value: `setting.project.set`, `setting.all_projects.set`.
    Set {
        /// The setting, by its name.
        name: &'a str,
        /// Its value, as on the command line.
        value: &'a str,
    },
    /// Several values in one write, in their order.
    Values(&'a [NamedValue]),
    /// Values removed: `setting.project.clear`, `setting.all_projects.clear`.
    Clear(&'a NamesArgs),
}

impl AuthorWrite<'_> {
    /// The summary of its plan: the file, then each value written, or the values removed.
    fn summary(&self, target: AuthorTarget) -> String {
        let place = target.place();
        match self {
            Self::Set { name, value } => format!("{place}: {name} = {value}"),
            Self::Values(values) => {
                let written: Vec<String> = values
                    .iter()
                    .map(|given| format!("{} = {}", given.name, given.value))
                    .collect();
                format!("{place}: {}", written.join("; "))
            }
            Self::Clear(args) => format!("{place}: {} removed", names_text(args)),
        }
    }

    /// The settings marked `admin` it may touch, and what it does to them.
    fn marked(&self, source: Source) -> (MarkedTargets<'_>, MarkedChange<'_>) {
        match *self {
            Self::Set { name, value } => one_write(name, value, source),
            Self::Values(values) => many_writes(values, source),
            Self::Clear(args) => (names(args), MarkedChange::Clear(source)),
        }
    }

    /// What it fills, for what its answer says.
    #[cfg(feature = "author-files")]
    fn aim(&self, target: AuthorTarget) -> Aim {
        match self {
            Self::Set { .. } | Self::Values(_) => target.written_aim(),
            Self::Clear(_) => target.cleared_aim(),
        }
    }
}

/// The plan of a write of the file `target` (`001-socle-du-moteur-et-reglages/230-reglages-decision-052-validation.md`, point 4),
/// read on `registry`, `catalog` and `search`: the summary, what each value written leaves
/// (masked, outweighed or outweighing, `001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`), then the settings marked `admin` it touches
/// and their value before and after. What the host plans with the service lent, and what a tool
/// plans on a registry it froze.
pub fn file_write_plan(
    registry: &SettingsRegistry,
    catalog: &SettingsCatalog,
    search: &SettingsSearch,
    target: AuthorTarget,
    write: &AuthorWrite<'_>,
) -> Plan {
    plan_on(registry, (Some(catalog), Some(search)), target, write)
}

/// [`file_write_plan`], the catalogue and the search as published: without the catalogue, no
/// line of the settings marked `admin`; without the search, their names without what each
/// decides.
fn plan_on(
    registry: &SettingsRegistry,
    (catalog, search): (Option<&SettingsCatalog>, Option<&SettingsSearch>),
    target: AuthorTarget,
    write: &AuthorWrite<'_>,
) -> Plan {
    let source = target.source();
    let mut plan = Plan {
        summary: write.summary(target),
        ..Plan::default()
    };
    let (targets, change) = write.marked(source);
    // One writer of the values for every line of the plan.
    let mut texts = ValueTexts::new(registry.decl_index());
    if let MarkedChange::Write { values, .. } = change {
        plan.changes
            .extend(file_write_lines(registry, &mut texts, values, source));
    }
    if let Some(catalog) = catalog {
        let covered = targets.covered(catalog);
        if !covered.is_empty() {
            marked_plan(
                &mut plan,
                &covered,
                (catalog, search),
                Some((registry, &mut texts)),
                (change, || None),
            );
        }
    }
    plan
}

/// The plan of a write of a file of the author by a command of the host: [`file_write_plan`] on
/// the registry of the service the lot lends, with the catalogue and the search as published;
/// at the gate, where none is lent (a call parked for a person), the summary and the names of the
/// settings marked `admin` alone.
pub(crate) fn author_plan(
    ctx: &ObserveCtx<'_>,
    target: AuthorTarget,
    write: &AuthorWrite<'_>,
) -> Plan {
    let commands = ctx.registry();
    let published = (catalog(commands).ok(), search(commands).ok());
    if let Ok(plan) = ctx.with_module_state::<SettingsService, _>(|service| {
        plan_on(service.registry(), published, target, write)
    }) {
        return plan;
    }
    let mut plan = Plan {
        summary: write.summary(target),
        ..Plan::default()
    };
    let (targets, change) = write.marked(target.source());
    mark_plan(&mut plan, ctx, targets, change);
    plan
}

/// The states of the settings `written` read back after a write of the file `target`, and the
/// warnings of what does not act (`setting.masked`, `setting.outweighs`), a setting `refused`
/// saying nothing: what the answer of the host says once its write is applied
/// (`001-socle-du-moteur-et-reglages/230-reglages-decision-052-validation.md`, point 10).
#[cfg(feature = "author-files")]
pub struct WrittenStates {
    /// The state of each setting written, read back.
    pub states: Vec<SettingState>,
    /// What does not act, as warnings.
    pub warnings: Vec<ErrorCode>,
}

/// The states `registry`, read again after a write of the file `target`, gives the settings
/// `written`, and the warnings of what does not act; `refused`: the settings written whose entry
/// the registry refused once read back (`001-socle-du-moteur-et-reglages/230-reglages-decision-052-validation.md`, point 10).
#[cfg(feature = "author-files")]
pub fn written_states(
    registry: &SettingsRegistry,
    target: AuthorTarget,
    write: &AuthorWrite<'_>,
    written: &[SettingKey],
    refused: &[SettingKey],
) -> Result<WrittenStates, CommandError> {
    // Looked up once per setting written: a set, never a walk of the list, as `pose` does.
    let refused: HashSet<SettingKey> = refused.iter().copied().collect();
    let (states, said) = states_written(registry, write.aim(target), written, |key| {
        refused.contains(&key)
    })?;
    Ok(WrittenStates {
        states,
        warnings: said.codes().collect(),
    })
}

/// A file of the author a tool writes values to: where it lives on a registry, and the directive
/// a new file names (`001-socle-du-moteur-et-reglages/230-reglages-decision-052-validation.md`, point 8).
#[cfg(feature = "author-files")]
pub struct AuthorFile {
    path: StoragePath,
    /// The directive of the schema a new file names on its first line; none for the file for all
    /// the projects, or when the directive is off.
    directive: Option<String>,
}

#[cfg(feature = "author-files")]
impl AuthorFile {
    /// Where `target` lives on this registry, and the directive a new file names (`schema`: the
    /// path of the schema when `setting.schema_directive` is on; none for the file for all
    /// projects). The file for all the projects is refused where this host has no such source
    /// (`setting.all_projects_absent`), as the host refuses it.
    pub fn of(
        registry: &SettingsRegistry,
        target: AuthorTarget,
        schema: Option<&str>,
    ) -> Result<Self, CommandError> {
        let (path, layer) = match target {
            AuthorTarget::Project => (
                crate::commands::project::project_path(PROJECT_FILE)?,
                FileLayer::Project,
            ),
            AuthorTarget::AllProjects => (all_projects_place(registry)?, FileLayer::AllProjects),
        };
        let directive = new_file_directive(&path, layer, schema);
        Ok(Self { path, directive })
    }

    /// Where the file is.
    pub fn path(&self) -> &StoragePath {
        &self.path
    }
}

/// What [`write_author_values`] read and wrote.
#[cfg(feature = "author-files")]
pub struct AuthorValuesWritten {
    /// The text read, with its hash; none: no file, or no value to write (nothing is read).
    pub read: Option<SettingsText>,
    /// The text written; none: nothing changed, nothing written.
    pub text: Option<String>,
    /// What the write made (`dry_run` when it is one); none when nothing was written.
    pub written: Option<WrittenFiles>,
}

/// Writes `values` to the file of the author `file` from a command `persist` of a tool, which has
/// nothing to do between the reading and the writing
/// (`001-socle-du-moteur-et-reglages/230-reglages-decision-052-validation.md`, point 8): the
/// bounded reading (`limits`), the text (`author_values_text`), then, when it changed, one write by
/// the one way of a command (temporary file, kept copy, resume record, rename). Given a context in
/// a dry run, nothing is touched and the answer says what would be written
/// (`WrittenFiles::dry_run`); no tool gives it one today: the command of a tool runs at once, and
/// its dry run answers its plan without running it
/// (`001-socle-du-moteur-et-reglages/168-reglages-les-fichiers.md`,
/// `001-socle-du-moteur-et-reglages/234-reglages-decision-056-ce-que-le-lot-de-lamendement-52-a-trouve-en-l.md`,
/// point 2). The host takes the same three steps in its job, every file read before one is edited.
#[cfg(feature = "author-files")]
pub fn write_author_values(
    ctx: &mut PersistCtx<'_>,
    file: &AuthorFile,
    values: &[crate::file::AuthorValue],
    limits: &FileLimits,
    index: &DeclIndex,
) -> Result<AuthorValuesWritten, CommandError> {
    // No value: nothing read, nothing written, an absent file not made, as the host leaves an
    // idle file (`FileWork::is_idle`) without reading it.
    if values.is_empty() {
        return Ok(AuthorValuesWritten {
            read: None,
            text: None,
            written: None,
        });
    }
    let read = read_settings_text(&mut ctx.files()?, &file.path, limits)
        .map_err(|error| settings_file_error(&error))?;
    let new_file = crate::file::NewAuthorFile::Made {
        directive: file.directive.as_deref(),
    };
    let text = crate::file::author_values_text(
        read.as_ref().map(|read| read.text.as_str()),
        values,
        new_file,
        index,
    )
    .map_err(|error| settings_file_error(&error))?;
    let written = match &text {
        Some(text) => Some(replace_unchanged(
            ctx,
            &[FileWrite {
                path: &file.path,
                bytes: text.as_bytes(),
            }],
            &[read.as_ref().map(|read| read.content)],
        )?),
        None => None,
    };
    Ok(AuthorValuesWritten {
        read,
        text,
        written,
    })
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicU32, Ordering};

    use t3dd_collections::ContentHash;
    use t3dd_command::copies::copies_of;
    use t3dd_command::persist::{PersistOptions, StorageLock, replace_files, take_back};
    use t3dd_command::settings::PersistSync;
    use t3dd_command::{
        CommandError, FileWrite, MemoryStorage, StorageBackend, StorageCalls, StorageError,
        StorageOp, StoragePath, StorageReads, StorageResult, StorageRoot, StorageStart,
        StorageTicket, StorageWake, WrittenFiles,
    };

    use super::{FileWriter, replace_unchanged};

    /// A storage whose reserve lies on another disk than its files, which no rename crosses,
    /// and that refuses a file written where it is read; `refused` is a name no rename reaches.
    #[derive(Default)]
    struct TwoDisks {
        files: MemoryStorage,
        refused: Option<&'static str>,
        /// The file whose kept copies cannot be read.
        unread: Option<&'static str>,
        /// Whether the reserve lies on the disk of the files after all.
        one_disk: bool,
        /// The writes and the folders synced.
        synced: AtomicU32,
    }

    impl TwoDisks {
        /// A writer on these disks, which syncs, and during whose write no one writes.
        fn writer(&self) -> Overtaken<'_> {
            Overtaken {
                storage: self,
                files: &self.files,
                sync: PersistSync::Full,
                after: None,
            }
        }
    }

    impl StorageBackend for TwoDisks {
        fn begin(&self, op: StorageOp<'_>, wake: StorageWake) -> StorageStart {
            if matches!(
                op,
                StorageOp::SyncFolder(_) | StorageOp::Write { sync: true, .. }
            ) {
                self.synced.fetch_add(1, Ordering::Relaxed);
            }
            let refused = match &op {
                StorageOp::Read(path)
                    if path.relative.starts_with("copies/")
                        && self.unread.is_some_and(|name| path.relative.contains(name)) =>
                {
                    Some(*path)
                }
                StorageOp::Rename { from, to, .. }
                    if (from.root != to.root && !self.one_disk)
                        || (from.file_name().contains(t3dd_command::persist::BACK)
                            && Some(to.file_name()) == self.refused) =>
                {
                    Some(*to)
                }
                StorageOp::Write { path, .. }
                    if path.root == StorageRoot::Project && !path.file_name().starts_with('.') =>
                {
                    Some(*path)
                }
                _ => None,
            };
            match refused {
                Some(path) => StorageStart::Ready(Err(StorageError {
                    path: path.to_text(),
                    cause: "refused".to_owned(),
                    not_found: false,
                    waiting: false,
                    keeps_no_lock: false,
                })),
                None => self.files.begin(op, wake),
            }
        }

        fn take(&self, ticket: StorageTicket) -> Option<StorageResult> {
            self.files.take(ticket)
        }

        fn woken(&self, out: &mut dyn FnMut(StorageWake)) {
            self.files.woken(out);
        }

        fn answers_at_once(&self) -> bool {
            self.files.answers_at_once()
        }

        fn holds_root(&self, root: StorageRoot) -> bool {
            self.files.holds_root(root)
        }

        fn link_out_of_project(&self, path: &StoragePath) -> Result<Option<String>, StorageError> {
            self.files.link_out_of_project(path)
        }

        fn try_lock(&self, path: &StoragePath) -> Result<Option<StorageLock>, StorageError> {
            self.files.try_lock(path)
        }

        fn write_locked(
            &self,
            path: &StoragePath,
            bytes: &[u8],
            sync: bool,
        ) -> Result<Option<StorageLock>, StorageError> {
            self.synced.fetch_add(u32::from(sync), Ordering::Relaxed);
            self.files.write_locked(path, bytes, sync)
        }

        fn create_locked(
            &self,
            path: &StoragePath,
            attempts: u32,
        ) -> Result<StorageLock, StorageError> {
            self.files.create_locked(path, attempts)
        }
    }

    /// A writer during whose write another program writes: `after`, once the files are written.
    struct Overtaken<'a> {
        storage: &'a dyn StorageBackend,
        files: &'a MemoryStorage,
        sync: PersistSync,
        after: Option<(&'a StoragePath, &'a [u8])>,
    }

    impl FileWriter for Overtaken<'_> {
        fn storage(&mut self) -> Result<StorageReads<'_>, CommandError> {
            Ok(StorageReads::immediate(self.storage))
        }

        fn take_back(
            &mut self,
            path: &StoragePath,
            left: Option<ContentHash>,
            copy: Option<&StoragePath>,
        ) -> Result<(), StorageError> {
            let full = self.sync == PersistSync::Full;
            let mut storage = StorageCalls::immediate(self.storage);
            take_back(&mut storage, path, left, copy, full)
        }

        fn replace(&mut self, files: &[FileWrite<'_>]) -> Result<WrittenFiles, CommandError> {
            let options = PersistOptions {
                sync: self.sync,
                backups_kept: 4,
                keeps_copies: true,
                cut: None,
            };
            let written =
                replace_files(&mut StorageCalls::immediate(self.storage), files, &options)?;
            if let Some((path, bytes)) = self.after {
                put(self.files, path, bytes);
            }
            Ok(written)
        }
    }

    fn project(name: &str) -> StoragePath {
        StoragePath::new(StorageRoot::Project, name).unwrap_or_else(|| panic!("a path: {name}"))
    }

    fn put(files: &MemoryStorage, path: &StoragePath, bytes: &[u8]) {
        assert!(files.write(path, bytes).is_ok(), "{path:?} is written");
    }

    /// Writes `ours` in `paths`, whose text read before was `read`.
    fn refused(writer: &mut Overtaken<'_>, paths: &[&StoragePath]) -> CommandError {
        let writes: Vec<FileWrite<'_>> = paths
            .iter()
            .map(|path| FileWrite {
                path,
                bytes: b"ours",
            })
            .collect();
        let read = vec![Some(ContentHash::of(b"read")); paths.len()];
        match replace_unchanged(writer, &writes, &read) {
            Err(error) => error,
            Ok(written) => panic!("a file overtaken is refused: {written:?}"),
        }
    }

    /// The reserve on another disk: the text of the other program comes back by a rename, never
    /// written where a reader may see half of it, and no file made aside stays. Fault seen
    /// failing: the bytes were written over the file itself.
    #[test]
    fn a_text_comes_back_whole_from_a_reserve_on_another_disk() {
        let disks = TwoDisks::default();
        let path = project("settings/a.toml");
        put(&disks.files, &path, b"by hand");
        let mut writer = Overtaken {
            storage: &disks,
            files: &disks.files,
            sync: PersistSync::Full,
            after: None,
        };
        let error = refused(&mut writer, &[&path]);
        assert_eq!(error.code(), t3dd_command::codes::CONFLICT, "{error:?}");
        assert_eq!(disks.files.read(&path).ok(), Some(b"by hand".to_vec()));
        assert_eq!(
            disks.files.list(&path.folder()).ok(),
            Some(vec!["a.toml".to_owned()])
        );
    }

    /// A file that cannot be put back leaves the next ones put back, and the answer names the
    /// copy that keeps its text. Fault seen failing: the first refusal left the others as this
    /// write made them.
    #[test]
    fn one_file_that_cannot_be_put_back_leaves_the_others_put_back() {
        let disks = TwoDisks {
            refused: Some("a.toml"),
            ..TwoDisks::default()
        };
        let (a, b) = (project("settings/a.toml"), project("settings/b.toml"));
        put(&disks.files, &a, b"by hand");
        put(&disks.files, &b, b"read");
        let mut writer = Overtaken {
            storage: &disks,
            files: &disks.files,
            sync: PersistSync::Full,
            after: None,
        };
        let error = refused(&mut writer, &[&a, &b]);
        assert_ne!(error.code(), t3dd_command::codes::CONFLICT, "{error:?}");
        assert!(format!("{error:?}").contains("is kept in"), "{error:?}");
        assert_eq!(disks.files.read(&b).ok(), Some(b"read".to_vec()));
    }

    /// The other program writes before this write, then again after it: its last text stays.
    /// Fault seen failing: its first text was put back over the last one.
    #[test]
    fn a_text_written_again_after_the_write_stays() {
        let files = MemoryStorage::new();
        let path = project("settings/a.toml");
        put(&files, &path, b"by hand");
        let mut writer = Overtaken {
            storage: &files,
            files: &files,
            sync: PersistSync::Full,
            after: Some((&path, b"by hand again")),
        };
        let error = refused(&mut writer, &[&path]);
        assert_eq!(error.code(), t3dd_command::codes::CONFLICT, "{error:?}");
        assert_eq!(files.read(&path).ok(), Some(b"by hand again".to_vec()));
    }

    /// Putting a file back syncs what the setting `persist.sync` asks, and nothing when it asks
    /// none. Fault seen failing: the folder and the file made aside were always synced.
    #[test]
    fn a_text_put_back_is_synced_as_the_setting_says() {
        for (sync, synced) in [(PersistSync::Full, true), (PersistSync::None, false)] {
            let disks = TwoDisks::default();
            let path = project("settings/a.toml");
            put(&disks.files, &path, b"by hand");
            let mut writer = Overtaken {
                storage: &disks,
                files: &disks.files,
                sync,
                after: None,
            };
            let error = refused(&mut writer, &[&path]);
            assert_eq!(error.code(), t3dd_command::codes::CONFLICT, "{error:?}");
            assert_eq!(disks.files.read(&path).ok(), Some(b"by hand".to_vec()));
            assert_eq!(disks.synced.load(Ordering::Relaxed) > 0, synced, "{sync:?}");
        }
    }

    /// A file the call made, removed again, is synced as one put back. Fault seen failing: the
    /// folder was not synced, and the file refused came back after a cut of the power.
    #[test]
    fn a_file_made_and_taken_back_is_synced_as_the_setting_says() {
        for (sync, synced) in [(PersistSync::Full, 1), (PersistSync::None, 0)] {
            let disks = TwoDisks::default();
            let path = project("settings/new.toml");
            put(&disks.files, &path, b"ours");
            let back = take_back(
                &mut StorageCalls::immediate(&disks),
                &path,
                Some(ContentHash::of(b"ours")),
                None,
                sync == PersistSync::Full,
            );
            assert_eq!(back, Ok(()));
            assert!(disks.files.read(&path).is_err(), "the file is gone");
            assert_eq!(disks.synced.load(Ordering::Relaxed), synced, "{sync:?}");
        }
    }

    /// A copy that cannot be read is named by the answer: it keeps the text the write replaced.
    /// Fault seen failing: the refusal of the storage alone.
    #[test]
    fn a_kept_copy_that_cannot_be_read_is_named() {
        let disks = TwoDisks {
            unread: Some("a.toml"),
            ..TwoDisks::default()
        };
        let path = project("settings/a.toml");
        put(&disks.files, &path, b"by hand");
        let mut writer = Overtaken {
            storage: &disks,
            files: &disks.files,
            sync: PersistSync::Full,
            after: None,
        };
        let error = format!("{:?}", refused(&mut writer, &[&path]));
        assert!(error.contains("the text it had is kept in"), "{error}");
    }

    /// A copy that cannot be read stops neither the judgment nor the putting back of the other
    /// files, its own included when the reserve is on the same disk. Fault seen failing: the call
    /// stopped at this copy, every file left as the write made it.
    #[test]
    fn a_kept_copy_that_cannot_be_read_leaves_every_file_put_back() {
        let disks = TwoDisks {
            unread: Some("a.toml"),
            one_disk: true,
            ..TwoDisks::default()
        };
        let (a, b) = (project("settings/a.toml"), project("settings/b.toml"));
        put(&disks.files, &a, b"one");
        put(&disks.files, &b, b"two");
        let error = refused(&mut disks.writer(), &[&a, &b]);
        assert_eq!(error.code(), t3dd_command::codes::IO_FAILED, "{error:?}");
        assert_eq!(disks.files.read(&a).ok(), Some(b"one".to_vec()));
        assert_eq!(disks.files.read(&b).ok(), Some(b"two".to_vec()));
    }

    /// Two files that cannot be put back are both named, each with its copy, and the third one is
    /// put back. Fault seen failing: the first alone was named.
    #[test]
    fn every_file_not_put_back_is_named_with_its_copy() {
        let disks = TwoDisks {
            unread: Some("a.toml"),
            refused: Some("b.toml"),
            ..TwoDisks::default()
        };
        let [a, b, c] = ["a", "b", "c"].map(|name| project(&format!("settings/{name}.toml")));
        for path in [&a, &b, &c] {
            put(&disks.files, path, b"former");
        }
        let said = refused(&mut disks.writer(), &[&a, &b, &c]).to_string();
        for path in [&a, &b] {
            assert_eq!(disks.files.read(path).ok(), Some(b"ours".to_vec()));
            let copies = copies_of(&mut StorageCalls::immediate(&disks.files), path);
            let copy = copies.unwrap_or_default().pop().map(|copy| copy.to_text());
            assert!(said.contains(&path.to_text()), "{said}");
            assert!(copy.is_some_and(|copy| said.contains(&copy)), "{said}");
        }
        assert_eq!(disks.files.read(&c).ok(), Some(b"former".to_vec()));
        assert!(!said.contains(&c.to_text()), "{said}");
    }

    /// What a cut leaves of a file put back goes with the next write of this file. Fault seen
    /// failing: its name was no name of a temporary, and it stayed for ever.
    #[test]
    fn what_a_cut_leaves_of_a_file_put_back_goes_with_the_next_write() {
        let disks = TwoDisks {
            refused: Some("a.toml"),
            ..TwoDisks::default()
        };
        let path = project("settings/a.toml");
        put(&disks.files, &path, b"by hand");
        let mut writer = Overtaken {
            storage: &disks,
            files: &disks.files,
            sync: PersistSync::Full,
            after: None,
        };
        // The cut: the file made aside, neither renamed nor removed.
        disks.files.fail_removes_ending(Some("t3dd-writing"));
        let _ = refused(&mut writer, &[&path]);
        disks.files.fail_removes_ending(None);
        let names = || disks.files.list(&path.folder()).unwrap_or_default();
        assert_eq!(names().len(), 2, "{:?}", names());
        let next = writer.replace(&[FileWrite {
            path: &path,
            bytes: b"next",
        }]);
        assert!(next.is_ok(), "{next:?}");
        assert_eq!(names(), ["a.toml"]);
    }

    /// A writer on the disk, just before whose write another program writes `text` in `by_hand`.
    #[cfg(feature = "author-files")]
    struct WrittenMeanwhile<'a> {
        storage: &'a t3dd_command::NativeFiles,
        by_hand: &'a std::path::Path,
        text: &'a str,
    }

    #[cfg(feature = "author-files")]
    impl FileWriter for WrittenMeanwhile<'_> {
        fn storage(&mut self) -> Result<StorageReads<'_>, CommandError> {
            Ok(StorageReads::immediate(self.storage))
        }

        fn take_back(
            &mut self,
            path: &StoragePath,
            left: Option<ContentHash>,
            copy: Option<&StoragePath>,
        ) -> Result<(), StorageError> {
            let mut storage = StorageCalls::immediate(self.storage);
            take_back(&mut storage, path, left, copy, false)
        }

        fn replace(&mut self, files: &[FileWrite<'_>]) -> Result<WrittenFiles, CommandError> {
            assert!(std::fs::write(self.by_hand, self.text).is_ok());
            let options = PersistOptions {
                sync: PersistSync::None,
                backups_kept: 4,
                keeps_copies: true,
                cut: None,
            };
            replace_files(&mut StorageCalls::immediate(self.storage), files, &options)
        }
    }

    /// A merge written into one of its versions under another name of that file, which another
    /// program writes meanwhile: its text stays, under `command.conflict`. The other names: a hard
    /// link, which every system has; a symbolic link; another case, where this disk ignores it. No one
    /// writing, the merge is written. Faults seen failing: only the same spelling was recognised,
    /// the merge went over the text; a merge into a symbolic link was always refused.
    #[cfg(feature = "author-files")]
    #[test]
    fn a_merge_into_a_version_under_another_name_never_loses_a_text() {
        let count = |count: u32| {
            format!("format = \"t3dd.settings.v1\"\n\n[values]\n\"calls.count\" = {count}\n")
        };
        let names = ["ours.toml", "hard.toml", "symbolic.toml", "OURS.toml"];
        // Written meanwhile, or not: nothing then refuses the merge.
        for (name, by_hand) in names.iter().flat_map(|name| [(*name, 7), (*name, 4)]) {
            let folder = t3dd_base::test_support::TestFolder::new("t3dd-merge");
            let root = folder.path().join("project");
            assert!(std::fs::create_dir_all(&root).is_ok());
            let storage = t3dd_command::NativeFiles::new(vec![
                (StorageRoot::Project, root.clone()),
                (StorageRoot::Backup, folder.path().join("backup")),
            ]);
            for (version, text) in [("base", 3), ("ours", 4), ("theirs", 3)] {
                let file = root.join(format!("{version}.toml"));
                assert!(std::fs::write(file, count(text)).is_ok());
            }
            let (ours, out) = (root.join("ours.toml"), root.join(name));
            match name {
                "hard.toml" => assert!(std::fs::hard_link(&ours, &out).is_ok()),
                // Its target is relative, as a person writes it.
                #[cfg(unix)]
                "symbolic.toml" => {
                    assert!(std::os::unix::fs::symlink("ours.toml", &out).is_ok());
                }
                _ => {}
            }
            // Read of the disk, never supposed: without this name, it tells the cases apart (or
            // the test makes no symbolic link on this system).
            if !out.exists() {
                continue;
            }
            let text = count(by_hand);
            let mut writer = WrittenMeanwhile {
                storage: &storage,
                by_hand: &ours,
                text: &text,
            };
            let versions = ["base.toml", "ours.toml", "theirs.toml"].map(project);
            let merged = crate::commands::files::merge_into(
                &mut writer,
                &versions,
                Some(&project(name)),
                &crate::file::FileLimits::default(),
            );
            let code = merged.err().map(|error| error.code());
            let refused = (by_hand == 7).then_some(t3dd_command::codes::CONFLICT);
            assert_eq!(code, refused, "{name}");
            for file in [&ours, &out] {
                assert_eq!(
                    std::fs::read_to_string(file).ok().as_ref(),
                    Some(&text),
                    "{name}: {file:?}"
                );
            }
        }
    }
}
