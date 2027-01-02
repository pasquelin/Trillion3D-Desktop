//! The commands whose work reads or writes files and answers from a job (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/171-reglages-surface-de-commande.md`
//! §9, `001-socle-du-moteur-et-reglages/191-reglages-decision-016-validation.md`, point 10): `setting.export {path}`, `setting.import {path}`,
//! `setting.diff` with a file, `setting.file.check {path}`, `setting.file.merge`,
//! `setting.machine.check`, `setting.get {facts}`, `setting.profile.check`,
//! `setting.schema.generate`; and what `setting.file.migrate` and
//! `setting.file.reload` prepare for the work on the files (`edit.rs`).
//!
//! The preparation at S2 copies what the command reads of the state (the values, the settings
//! of the moment); the job reads the files and answers. A call that reads no file answers at
//! S2, from its preparation, without a job.

use t3dd_base::{HostProfile, NO_MODULES, NameKey};
use t3dd_collections::ContentHash;
use t3dd_command::{
    Applied, CommandError, ControlCtx, EditCtx, FileWrite, JobCtx, JobStep, Prepared, PutBackRead,
    PutBackReader, PutBackRefused, StoragePath, WrittenFiles, published,
};

use crate::address::Address;
use crate::codes;
use crate::commands::admin_writes::{class_admits, keep_marked_values};
use crate::commands::answer::{
    ValueTexts, argument_failure, catalog, failure, no_service, position_text, read_value,
    settings_file_error,
};
use crate::commands::edit::{
    AbsentSource, AuthorWork, FileChange, FileWork, FileWriter, handed_work, place_of_same,
    project_path_fits, replace_unchanged, storage_path, stored,
};
use crate::commands::former::{Former, say_way_back};
use crate::commands::forms::{
    CheckResult, ConflictRow, DiffArgs, DiffResult, DiffSide, ExportArgs, ExportInclude,
    ExportResult, Exported, FileWritten, Finding, GetArgs, GetResult, ImportArgs, ImportResult,
    ImportTarget, MachineCheck, MachineCheckArgs, MachineRow, MergeArgs, MergeResult,
    MigrateResult, MigratedEntry, NamesArgs, PLATFORM_SOURCE, PathArgs, RefusedEntry,
    SchemaGenerateArgs, SchemaWritten,
};
use crate::commands::observe::{self, ProfileCheckWork, differences};
use crate::commands::search::NameOrder;
use crate::commands::service::SettingsService;
use crate::commands::session::{facts_of, internal};
use crate::commands::work::{merge_files, schema_file};
use crate::decl::Source;
use crate::file::{
    FileLimits, KeptEntries, ListCapText, SettingsFileError, SettingsFileFormat, UserFilePlace,
    parse_player_file, read_settings_text, settings_file_format, write_player_file,
};
use crate::index::{DeclIndex, SettingKey};
use crate::own::{RegistrySettings, entry_past_cap};
use crate::registry::types::{Position, ReplyOutcome, SettingsEntry, WriteStatus};
use crate::registry::{Ctx, SettingsRegistry};
use crate::source::{
    EntryValue, FileEntry, FileError, FileLayer, FileOrigin, FilePosition, ParsedSettingsFile,
    PreparedSource, SourceEntry, SourceSnapshot, ValueOrigin, prepare_source,
};

/// The findings of an error of a file into `out`, each at its place: its own, then one per
/// further fault of the same sort.
fn push_findings(file: &str, error: &FileError, out: &mut Vec<Finding>) {
    let code = error.code.to_string();
    let mut found = |at: FilePosition, message: &str| {
        out.push(Finding {
            code: code.clone(),
            file: String::from(file),
            line: at.line,
            column: at.column,
            message: String::from(message),
        });
    };
    found(error.at, &error.message);
    error.write_further(&mut found);
}

/// A file of settings read from its text, by its format (`file_format`): a file of the player
/// (JSON) in every build, a file of the author (`.toml`) when the build reads them. The one way
/// a file is read by its format, for the checks and for the writes of the author.
pub(crate) fn parse_file(
    path: &StoragePath,
    layer: FileLayer,
    text: &str,
    content: t3dd_collections::ContentHash,
    (index, own, limits): (&DeclIndex, &RegistrySettings, &FileLimits),
) -> Result<ParsedSettingsFile, CommandError> {
    let origin = FileOrigin {
        layer,
        path: path.to_text().into_boxed_str(),
        content,
    };
    let format = file_format(&path.relative, layer).map_err(argument_failure)?;
    Ok(match format {
        SettingsFileFormat::Json => parse_player_file(text, origin, index, own, limits).0,
        #[cfg(feature = "author-files")]
        SettingsFileFormat::Toml => crate::file::parse_settings_file(text, origin, index, own),
        // Never reached: a build without the files of the author refuses `.toml` above.
        #[cfg(not(feature = "author-files"))]
        SettingsFileFormat::Toml => ParsedSettingsFile::new(origin),
    })
}

/// The format of the file `path` that feeds `layer`: a file of the player or of a user profile
/// is JSON whatever its name (`setting.user_file` names it freely); any other file by its
/// extension (`settings_file_format`).
pub(crate) fn file_format(
    path: &str,
    layer: FileLayer,
) -> Result<SettingsFileFormat, crate::file::ArgumentError> {
    match layer {
        FileLayer::User | FileLayer::UserProfile(_) => Ok(SettingsFileFormat::Json),
        _ => settings_file_format(path, 0),
    }
}

/// A file a call names, for the job that reads it.
#[derive(Clone)]
pub(crate) struct NamedFile {
    /// The source it is read as, unless it is one of `known`.
    layer: FileLayer,
    path: StoragePath,
    /// The files the registry reads, each with its source, when it knows `path` by no text: one
    /// of them may be this very file, written another way, which the job asks the storage.
    known: Vec<(FileLayer, StoragePath)>,
    /// The file for all the projects on a host without it, which this one must not be.
    absent: Option<AbsentSource>,
}

impl NamedFile {
    /// The file `path` read as the source the registry gives it (`layer_of`), whatever the
    /// spelling of `path`. Refused when it is the file of a source this host has not
    /// (`AbsentSource`).
    fn of(
        registry: &SettingsRegistry,
        path: StoragePath,
        place: Option<&UserFilePlace>,
    ) -> Result<Self, CommandError> {
        let (layer, known) = match known_layer(registry, &path, place) {
            Some(layer) => (layer, Vec::new()),
            None => (layer_of_place(&path), files_read(registry, place)),
        };
        Ok(Self {
            known,
            ..Self::read_as(registry, layer, path)?
        })
    }

    /// The file `path` read as `layer`, whatever the registry knows of it; refused as by
    /// [`NamedFile::of`].
    fn read_as(
        registry: &SettingsRegistry,
        layer: FileLayer,
        path: StoragePath,
    ) -> Result<Self, CommandError> {
        Ok(Self {
            absent: AbsentSource::of(registry, &path)?,
            layer,
            path,
            known: Vec::new(),
        })
    }

    /// The source and the path to read it by: those of the file the registry reads, when the
    /// storage says it is this one. Refused, nothing read, when the storage says it is the file
    /// of a source this host has not.
    fn recognized(
        mut self,
        ctx: &mut JobCtx<'_>,
    ) -> Result<(FileLayer, StoragePath), CommandError> {
        if let Some(absent) = &self.absent {
            absent.is_not(ctx, &self.path)?;
        }
        let (layers, paths): (Vec<FileLayer>, Vec<StoragePath>) = self.known.drain(..).unzip();
        Ok(place_of_same(ctx, &self.path, &paths)?
            .and_then(|at| layers.into_iter().zip(paths).nth(at))
            .unwrap_or((self.layer, self.path)))
    }
}

/// What a job reads a file with: the settings `setting.*` of the moment, and the file, when the
/// work does not hold it elsewhere.
#[derive(Default)]
pub(crate) struct FileRead {
    file: Option<NamedFile>,
    own: RegistrySettings,
    limits: FileLimits,
}

impl FileRead {
    /// The reading of `file` with the settings of `service`.
    fn of(service: &SettingsService, file: Option<NamedFile>) -> Self {
        Self {
            file,
            own: service.registry().registry_settings().clone(),
            limits: service.file_settings().file_limits(),
        }
    }
}

/// The source the file `path` feeds: the one the registry gives it when it reads it (a file of
/// the author, of the player, of a user profile), otherwise the one of its folder
/// (`settings/project.toml`, the project; `settings/platforms/<name>.toml`, a platform;
/// `settings/profiles/<name>.toml`, the profiles of the project; a `.json`, the player);
/// a file of no known place is read as the session (`001-socle-du-moteur-et-reglages/193-reglages-decision-018-validation.md`,
/// point 1). The writes of the author and the checks read a file by this one rule. It compares
/// texts alone: another spelling of a known path is asked of the storage by the job
/// ([`NamedFile`], `AuthorWork::or_known`).
fn layer_of(
    registry: &SettingsRegistry,
    path: &StoragePath,
    place: Option<&UserFilePlace>,
) -> FileLayer {
    known_layer(registry, path, place).unwrap_or_else(|| layer_of_place(path))
}

/// The source of the file `path` when the registry reads it under this very text.
fn known_layer(
    registry: &SettingsRegistry,
    path: &StoragePath,
    place: Option<&UserFilePlace>,
) -> Option<FileLayer> {
    let held = author_files(registry).find(|(_, snapshot)| {
        snapshot
            .origin
            .as_ref()
            .is_some_and(|origin| names_path(&origin.path, path))
    });
    if let Some((layer, _)) = held {
        return Some(layer);
    }
    // The file for all the projects, by the path its setting names, whatever the profile of
    // the host: a call that names it on a host without that source is refused, never read as
    // another file (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`, point 5).
    if crate::commands::edit::is_all_projects_path(registry, path) {
        return Some(FileLayer::AllProjects);
    }
    if place.is_some_and(|place| place.file() == path) {
        return Some(FileLayer::User);
    }
    // A file of a user profile: the one the registry read for it, or the one of its place.
    for context in &registry.users {
        if let crate::registry::ContextName::User(id) = context.name
            && (context
                .own
                .origin
                .as_ref()
                .is_some_and(|origin| names_path(&origin.path, path))
                || place
                    .and_then(|place| place.profile_file(id))
                    .is_some_and(|file| file == *path))
        {
            return Some(FileLayer::UserProfile(id));
        }
    }
    None
}

/// The files the registry reads, each with the source it feeds: those `known_layer` knows.
fn files_read(
    registry: &SettingsRegistry,
    place: Option<&UserFilePlace>,
) -> Vec<(FileLayer, StoragePath)> {
    let mut files: Vec<(FileLayer, StoragePath)> = author_files(registry)
        .filter_map(|(layer, snapshot)| Some((layer, path_of(snapshot)?)))
        .collect();
    if let Ok(path) = crate::commands::edit::all_projects_place(registry) {
        files.push((FileLayer::AllProjects, path));
    }
    if let Some(place) = place {
        files.push((FileLayer::User, place.file().clone()));
    }
    for context in &registry.users {
        if let crate::registry::ContextName::User(id) = context.name {
            let path = path_of(&context.own).or_else(|| place?.profile_file(id));
            files.extend(path.map(|path| (FileLayer::UserProfile(id), path)));
        }
    }
    files
}

/// The source of a file the registry does not read, by its folder alone (`layer_of`).
fn layer_of_place(path: &StoragePath) -> FileLayer {
    let relative = path.relative.as_str();
    if path.root == t3dd_command::StorageRoot::Project {
        if relative == crate::PROJECT_FILE {
            return FileLayer::Project;
        }
        if let Some(name) = relative
            .strip_prefix(crate::PLATFORMS_FOLDER)
            .and_then(|rest| rest.strip_prefix('/'))
            .and_then(|rest| rest.strip_suffix(crate::AUTHOR_EXTENSION))
            .and_then(|name| NameKey::new(name).ok())
        {
            return FileLayer::Platform(name);
        }
        if crate::commands::edit::is_project_profiles_file(path) {
            return FileLayer::ProjectProfiles;
        }
    }
    match settings_file_format(relative, 0) {
        Ok(SettingsFileFormat::Json) => FileLayer::User,
        _ => FileLayer::Session,
    }
}

/// The files of the author the registry reads, each with the source it feeds: the project, its
/// platforms, the files of profiles.
fn author_files(registry: &SettingsRegistry) -> impl Iterator<Item = (FileLayer, &SourceSnapshot)> {
    core::iter::once((FileLayer::Project, &registry.project))
        .chain(
            registry
                .platforms
                .iter()
                .map(|platform| (FileLayer::Platform(platform.name), &platform.snapshot)),
        )
        .chain(
            registry
                .profile_files
                .iter()
                .map(|(layer, snapshot)| (*layer, snapshot)),
        )
}

/// Whether `text`, a path as an origin writes it (`root:relative`), names `path`: read in
/// place, nothing made.
pub(crate) fn names_path(text: &str, path: &StoragePath) -> bool {
    text.split_once(':')
        .is_some_and(|(root, relative)| root == path.root.as_str() && relative == path.relative)
}

/// The path of the file a source was read from, when it was one.
pub(crate) fn path_of(snapshot: &SourceSnapshot) -> Option<StoragePath> {
    snapshot
        .origin
        .as_ref()
        .and_then(|origin| StoragePath::parse(&origin.path))
}

/// The file `path` read whole, which must exist ([`crate::commands::work::read_existing`]), its
/// refusal answered as a command's.
fn read_answered(
    ctx: &mut JobCtx<'_>,
    path: &StoragePath,
    limits: &FileLimits,
) -> Result<crate::file::SettingsText, CommandError> {
    crate::commands::work::read_existing(&mut ctx.files(), path, limits)
        .map_err(|error| settings_file_error(&error))
}

// ----- setting.export ----------------------------------------------------------------------

/// The values `setting.export` gives: every effective value, or those a source writes, by name;
/// as rows answered, or as the source a file is written from (`to_file`), never both.
fn exported(
    registry: &SettingsRegistry,
    order: &NameOrder,
    args: &ExportArgs,
    to_file: bool,
) -> (Vec<Exported>, SourceSnapshot) {
    let mut texts = ValueTexts::new(registry.decl_index());
    let mut values = Vec::new();
    let mut snapshot = SourceSnapshot::default();
    for &key in order.keys() {
        let Some(resolved) = registry.resolved_at(key, Ctx::Common) else {
            continue;
        };
        if args.include == ExportInclude::Explicit
            && matches!(resolved.position, Position::Default { .. })
        {
            continue;
        }
        if !to_file {
            values.push(Exported {
                name: String::from(registry.name(key)),
                value: texts.value(key, &resolved.value),
                position: args
                    .with_provenance
                    .then(|| position_text(registry, key, resolved.position)),
            });
            continue;
        }
        // A setting fixed by the build is read, never written in a file.
        let built = registry.info(key).is_some_and(|info| {
            matches!(
                info.decl.takes_effect,
                crate::decl::TakesEffect::Build { .. }
            )
        });
        if built {
            continue;
        }
        snapshot.values.push((
            key,
            SourceEntry {
                value: EntryValue::Value(resolved.value.clone()),
                origin: ValueOrigin::Code,
            },
        ));
    }
    snapshot.values.sort_unstable_by_key(|(key, _)| *key);
    (values, snapshot)
}

/// What an export to a file carries to its job.
pub(crate) struct ExportWrite {
    path: StoragePath,
    snapshot: SourceSnapshot,
}

/// `setting.export`, prepared at S2: the values read now; answered at once without a path,
/// written by a job with one, in the form of the player's file (`setting.import` reads it
/// back).
pub(crate) fn export_prepare(
    args: &ExportArgs,
    result: &mut ExportResult,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    let path = args.path.as_deref().map(storage_path).transpose()?;
    if let Some(path) = &path
        && !matches!(
            settings_file_format(&path.relative, 0),
            Ok(SettingsFileFormat::Json)
        )
    {
        return Err(failure(
            codes::FILE_FORMAT_UNKNOWN,
            format!(
                "{}: an export is a file of the player, `.json`",
                path.to_text()
            ),
        ));
    }
    let search = crate::commands::answer::search(ctx.registry())?;
    let (values, snapshot) = ctx
        .with_module_state::<SettingsService, _>(|service| {
            exported(
                service.registry(),
                search.name_order(),
                args,
                path.is_some(),
            )
        })
        .map_err(|_| no_service())?;
    Ok(match path {
        None => {
            result.values = values;
            Prepared::Answered(Applied::Done)
        }
        Some(path) => {
            result.written = Some(path.to_text());
            Prepared::Job(Box::new(ExportWrite { path, snapshot }))
        }
    })
}

/// The job of `setting.export {path}`.
pub(crate) fn export_run(
    _args: &ExportArgs,
    result: &mut ExportResult,
    ctx: &mut t3dd_command::PersistCtx<'_>,
) -> Result<Applied, CommandError> {
    let index = catalog(ctx.site().registry())?.index();
    let write = ctx
        .handed()
        .and_then(|handed| handed.downcast_ref::<ExportWrite>())
        .ok_or_else(internal)?;
    let path = write.path.clone();
    let mut text = String::new();
    write_player_file(
        index,
        &write.snapshot,
        &KeptEntries::default(),
        "",
        &mut text,
    )
    .map_err(|error| settings_file_error(&error))?;
    let written = ctx.replace_files(&[FileWrite {
        path: &path,
        bytes: text.as_bytes(),
    }])?;
    result.written = (!written.dry_run).then(|| path.to_text());
    Ok(Applied::Done)
}

/// The scopes of `setting.export`: without `path` it reads only, the class `observe` is enough.
pub(crate) fn export_check(
    registry: &t3dd_command::Registry,
    args: &ExportArgs,
    grants: t3dd_command::Grants,
) -> Result<bool, CommandError> {
    path_check(registry, args.path.as_deref(), grants)
}

/// The scopes of a call that writes the file `path`, when it gives one: `persist`, and a person for
/// a file of settings (`t3dd_command::FilesGuard`); `observe` otherwise. Whether a person must
/// confirm.
fn path_check(
    registry: &t3dd_command::Registry,
    path: Option<&str>,
    grants: t3dd_command::Grants,
) -> Result<bool, CommandError> {
    match path {
        Some(path) => {
            t3dd_command::write_waits_at(registry, t3dd_command::Effect::Persist, path, grants)
        }
        None => class_admits(t3dd_command::Effect::Observe, grants),
    }
}

// ----- setting.import ----------------------------------------------------------------------

/// `setting.import`, prepared at S2: values given are posed in the session at once, each
/// refused alone; a file is read by a job and swapped into the session at its end applied.
pub(crate) fn import_prepare(
    args: &ImportArgs,
    result: &mut ImportResult,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    let call = ctx.site().invocation();
    let commands = ctx.site().registry();
    let dry_run = ctx.site().dry_run();
    if let Some(path) = &args.path {
        if !args.values.is_empty() || !args.clear.is_empty() {
            return Err(failure(
                t3dd_command::codes::INVALID_ARGUMENTS,
                String::from("give a `path`, or `values` and `clear`, not both"),
            ));
        }
        if args.to != ImportTarget::Session {
            return Err(failure(
                t3dd_command::codes::INVALID_ARGUMENTS,
                String::from("a file is read into the session: leave `to` out"),
            ));
        }
        let path = storage_path(path)?;
        // An import poses in the session whatever the file is: it is read as the session.
        let read = ctx
            .with_module_state::<SettingsService, _>(|service| {
                let file = NamedFile::read_as(service.registry(), FileLayer::Session, path)?;
                Ok::<_, CommandError>(FileRead::of(service, Some(file)))
            })
            .map_err(|_| no_service())??;
        return Ok(Prepared::Job(Box::new(ImportRead {
            read,
            prepared: None,
        })));
    }
    let way_back;
    (*result, way_back) = ctx
        .with_module_state::<SettingsService, _>(|service| {
            let mut former = Former::of(args.to);
            for name in args
                .values
                .iter()
                .map(|given| &given.name)
                .chain(&args.clear)
            {
                former.keep_named(service.registry(), name);
            }
            let result = pose_given(service, (call, commands), args, dry_run);
            (result, former.way_back(service.registry()))
        })
        .map_err(|_| no_service())?;
    say_way_back(way_back, ctx.site());
    Ok(Prepared::Answered(
        if result.posed == 0 && result.cleared == 0 {
            Applied::Unchanged
        } else {
            Applied::Done
        },
    ))
}

/// Poses the values of an import and removes those it clears, each refused alone. One the check of
/// its set refuses is tried again once another entry went through: values tied to one another are
/// given in any order, and the way back of a call is one of them.
fn pose_given(
    service: &mut SettingsService,
    (call, commands): (t3dd_command::InvocationId, &t3dd_command::Registry),
    args: &ImportArgs,
    dry_run: bool,
) -> ImportResult {
    let source = args.to.source();
    let mut result = ImportResult::default();
    let mut entries: Vec<(&str, Option<&str>)> = args
        .values
        .iter()
        .map(|given| (given.name.as_str(), Some(given.value.as_str())))
        .chain(args.clear.iter().map(|name| (name.as_str(), None)))
        .collect();
    loop {
        let waiting = entries.len();
        result.refused.clear();
        entries.retain(|&(name, value)| {
            let (count, outcome) = match value {
                Some(value) => (
                    &mut result.posed,
                    pose_one(service, (call, commands), (name, value), source, dry_run),
                ),
                None => (
                    &mut result.cleared,
                    clear_named(service, (call, commands), name, args.to, dry_run),
                ),
            };
            match outcome {
                Ok(changed) => {
                    *count += changed;
                    false
                }
                Err(error) => {
                    result.refused.push(RefusedEntry {
                        name: String::from(name),
                        code: error.code().to_string(),
                        message: error.to_string(),
                    });
                    true
                }
            }
        });
        if entries.is_empty() || entries.len() == waiting {
            return result;
        }
    }
}

/// Poses one value of an import: how many entries changed.
fn pose_one(
    service: &mut SettingsService,
    (call, commands): (t3dd_command::InvocationId, &t3dd_command::Registry),
    (name, value): (&str, &str),
    source: Source,
    dry_run: bool,
) -> Result<u32, CommandError> {
    let set = crate::commands::forms::SetArgs {
        name: String::from(name),
        value: String::from(value),
    };
    let outcome = if dry_run {
        crate::commands::session::try_write(service.registry(), &set, source)
    } else {
        crate::commands::session::write(service, call, commands, &set, source)
    }?;
    Ok(u32::from(outcome.status == WriteStatus::Done))
}

/// Removes one value for an import: how many entries went.
fn clear_named(
    service: &mut SettingsService,
    (call, commands): (t3dd_command::InvocationId, &t3dd_command::Registry),
    name: &str,
    target: ImportTarget,
    dry_run: bool,
) -> Result<u32, CommandError> {
    let names = NamesArgs {
        names: vec![String::from(name)],
        ..NamesArgs::default()
    };
    if dry_run {
        return crate::commands::session::clear_count(service.registry(), &names, target.source());
    }
    // The import says itself what the whole call changed: this reading goes.
    let mut former = Former::of(target);
    crate::commands::session::clear(service, call, commands, &names, &mut former)
        .map(|(cleared, _)| cleared.removed)
}

/// What an import of a file carries: the reading, then the source the job made of it.
pub(crate) struct ImportRead {
    read: FileRead,
    prepared: Option<Box<PreparedSource>>,
}

/// The job of `setting.import {path}`: the file read as the session; the swap of the end
/// applied says what it posed and refused.
pub(crate) fn import_run(
    result: &mut ImportResult,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let catalog = catalog(ctx.registry())?;
    let index = catalog.index();
    let admin = ctx.caller_grants().admin();
    let (named, limits) = ctx
        .handed()
        .and_then(|handed| handed.downcast_ref::<ImportRead>())
        .and_then(|import| Some((import.read.file.clone()?, import.read.limits)))
        .ok_or_else(internal)?;
    let (_, path) = named.recognized(ctx)?;
    let text = read_answered(ctx, &path, &limits)?;
    // A dry run answers its plan: the file read (an unreadable one, or one of no known
    // format, refuses the call), nothing prepared, nothing counted.
    if ctx.dry_run() {
        file_format(&path.relative, FileLayer::Session).map_err(argument_failure)?;
        return Ok(JobStep::Done);
    }
    let import = ctx
        .handed()
        .and_then(|handed| handed.downcast_mut::<ImportRead>())
        .ok_or_else(internal)?;
    let parsed = parse_file(
        &path,
        FileLayer::Session,
        &text.text,
        text.content,
        (index, &import.read.own, &limits),
    )?;
    let mut prepared = prepare_source(&SourceSnapshot::default(), parsed);
    // An import takes nothing away: only the values the file gives are judged, the one refusal
    // said here; the swap of the end applied answers every other.
    result.refused.clear();
    if !admin {
        keep_marked_values(
            catalog,
            &mut prepared,
            &SourceSnapshot::default(),
            &[],
            &mut result.refused,
        );
    }
    import.prepared = Some(Box::new(prepared));
    Ok(JobStep::Done)
}

/// The entries refused from the error of a file, into `out`: the setting it names (an entry the
/// registry refused names its setting; another error names none), its code, its place; then one
/// per further fault of the same sort, at its own place.
pub fn push_refused_entries(index: &DeclIndex, error: &FileError, out: &mut Vec<RefusedEntry>) {
    let name = error
        .key
        .map_or_else(String::new, |key| String::from(index.name(key)));
    let code = error.code.to_string();
    let mut refused = |at: FilePosition, message: &str| {
        out.push(RefusedEntry {
            name: name.clone(),
            code: code.clone(),
            message: format!("line {}, column {}: {message}", at.line, at.column),
        });
    };
    refused(error.at, &error.message);
    error.write_further(&mut refused);
}

/// A line the judgment of a change refused, from any file, as an entry refused: its setting, its
/// code, its file and its place
/// (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
/// point 47 (c)).
pub(crate) fn refused_line(
    index: &DeclIndex,
    (path, _, error): &(Box<str>, FileLayer, FileError),
) -> RefusedEntry {
    RefusedEntry {
        name: error
            .key
            .map_or_else(String::new, |key| String::from(index.name(key))),
        code: error.code.to_string(),
        message: crate::registry::types::line_refusal_text(path, error),
    }
}

/// The end applied of `setting.import {path}`: the file swapped into the session, in the pass.
pub(crate) fn import_apply(
    result: &mut ImportResult,
    ctx: &mut EditCtx<'_>,
) -> Result<JobStep, CommandError> {
    let Some(Ok(import)) = ctx
        .take_handed()
        .map(|handed| handed.downcast::<ImportRead>())
    else {
        return Err(internal());
    };
    let finished = ctx.job_outcome() == t3dd_command::JobState::Finished;
    // Nothing prepared in a dry run (`import_run`): it answers its plan, never this result.
    let Some(prepared) = import.prepared.filter(|_| finished) else {
        return Ok(JobStep::Done);
    };
    let call = ctx.site().invocation();
    let commands = ctx.site().registry();
    let way_back = ctx
        .with_module_state::<SettingsService, _>(|service| {
            let mut former = Former::of(ImportTarget::Session);
            for (key, _) in &prepared.snapshot.values {
                former.keep(service.registry(), *key, Address::Common);
            }
            // The file swapped in: its answer gives what it posed, counted by the swap itself, and
            // every refusal, the reading's and the registry's, once each.
            let ReplyOutcome::Swapped(swapped) =
                service.apply_call(call, commands, SettingsEntry::SwapSource(prepared))
            else {
                return Err(internal());
            };
            let index = service.registry().decl_index();
            result.posed = swapped.posed;
            for error in &swapped.errors {
                push_refused_entries(index, error, &mut result.refused);
            }
            result
                .refused
                .extend(swapped.refused.iter().map(|line| refused_line(index, line)));
            Ok(former.way_back(service.registry()))
        })
        .map_err(|_| no_service())??;
    say_way_back(way_back, ctx.site());
    Ok(JobStep::Done)
}

// ----- setting.diff ------------------------------------------------------------------------

/// One side of a comparison, made at S2: values by name, as text, or a file to read.
pub(crate) enum Side {
    /// Values read now.
    Values(Vec<(String, String)>),
    /// A file, read by the job as the source it feeds.
    File(Box<NamedFile>),
}

/// The values of a source of the registry, by name.
fn source_values(
    registry: &SettingsRegistry,
    source: &str,
) -> Result<Vec<(String, String)>, CommandError> {
    let mut texts = ValueTexts::new(registry.decl_index());
    let entries = |snapshot: &SourceSnapshot, texts: &mut ValueTexts<'_>| {
        snapshot
            .values
            .iter()
            .map(|(key, entry)| {
                (
                    String::from(registry.name(*key)),
                    texts.entry(*key, &entry.value),
                )
            })
            .collect::<Vec<_>>()
    };
    let dense = |store: &[Option<SourceEntry>], texts: &mut ValueTexts<'_>| {
        store
            .iter()
            .enumerate()
            .filter_map(|(at, entry)| {
                // An empty slot first: no name is made for it.
                let entry = entry.as_ref()?;
                let key = crate::registry::key_at(at)?;
                Some((
                    String::from(registry.name(key)),
                    texts.entry(key, &entry.value),
                ))
            })
            .collect::<Vec<_>>()
    };
    let all = || (0..registry.len()).filter_map(crate::registry::key_at);
    Ok(match source {
        "effective" => all()
            .filter_map(|key| {
                let value = registry.effective(key, Address::Common)?;
                Some((String::from(registry.name(key)), texts.value(key, value)))
            })
            .collect(),
        "default" => {
            let mut released = Vec::new();
            all()
                .map(|key| {
                    let (value, _) = registry.derive(key, Ctx::Common, &mut released);
                    (String::from(registry.name(key)), texts.value(key, &value))
                })
                .collect()
        }
        "project" => entries(&registry.project, &mut texts),
        // Where this host has no such source, refused: never read as empty in silence.
        "all_projects" => {
            crate::commands::edit::all_projects_place(registry)?;
            entries(&registry.all_projects, &mut texts)
        }
        "user" => dense(&registry.user, &mut texts),
        "session" => dense(&registry.session, &mut texts),
        other => {
            let platform = other
                .strip_prefix(PLATFORM_SOURCE)
                .and_then(|name| NameKey::new(name).ok())
                .and_then(|name| registry.platforms.iter().find(|state| state.name == name))
                .ok_or_else(|| {
                    failure(
                        t3dd_command::codes::INVALID_ARGUMENTS,
                        format!(
                            "{other}: a source is `effective`, `default`, `all_projects`, `project`, `user`, `session` or `{PLATFORM_SOURCE}<name>`"
                        ),
                    )
                })?;
            entries(&platform.snapshot, &mut texts)
        }
    })
}

/// One side of `setting.diff`, read at S2; a file is left to the job.
fn side_of(
    registry: &SettingsRegistry,
    side: &DiffSide,
    place: Option<&UserFilePlace>,
) -> Result<Side, CommandError> {
    if let Some(file) = &side.file {
        let path = storage_path(file)?;
        return Ok(Side::File(Box::new(NamedFile::of(registry, path, place)?)));
    }
    if let Some(source) = &side.source {
        return Ok(Side::Values(source_values(registry, source)?));
    }
    // An export given back: each value read and written again, so that two forms of one value
    // are one.
    let mut texts = ValueTexts::new(registry.decl_index());
    let mut values = Vec::with_capacity(side.export.len());
    for given in &side.export {
        let value = read_value(
            registry.decl_index(),
            registry.registry_settings(),
            &given.name,
            &given.value,
        )?;
        let key = crate::commands::observe::key_named(registry, &given.name)?;
        values.push((given.name.clone(), texts.entry(key, &value)));
    }
    Ok(Side::Values(values))
}

/// Fixed (structure): the sides a diff compares, `a` and `b`.
const DIFF_SIDES: usize = 2;

/// What `setting.diff` carries to its job.
pub(crate) struct DiffWork {
    a: Side,
    b: Side,
    read: FileRead,
}

/// `setting.diff`, prepared at S2: two sources or exports compared at once; a file is read by a
/// job, as the source the registry gives it.
pub(crate) fn diff_prepare(
    args: &DiffArgs,
    result: &mut DiffResult,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    let place = published_place(ctx);
    let work = ctx
        .with_module_state::<SettingsService, _>(|service| {
            let a = side_of(service.registry(), &args.a, place.as_ref())?;
            let b = side_of(service.registry(), &args.b, place.as_ref())?;
            // What a file is read with, only when a side is one.
            let read = if matches!(a, Side::File(..)) || matches!(b, Side::File(..)) {
                FileRead::of(service, None)
            } else {
                FileRead::default()
            };
            Ok::<_, CommandError>(DiffWork { a, b, read })
        })
        .map_err(|_| no_service())??;
    Ok(match work {
        // Both sides read now: compared at once, their texts moved, not copied.
        DiffWork {
            a: Side::Values(a),
            b: Side::Values(b),
            ..
        } => {
            *result = DiffResult {
                differences: differences(a, b),
                refused: Vec::new(),
            };
            Prepared::Answered(Applied::Done)
        }
        work => Prepared::Job(Box::new(work)),
    })
}

/// A file read, as the job reads it before parsing: its source, its path and its text.
type ReadFile = Option<(FileLayer, StoragePath, crate::file::SettingsText)>;

/// The values of a side compared, by name, as text.
type SideValues = Vec<(String, String)>;

/// Judges each list of `parsed`, a file of `layer` read at the most the cap of every list
/// admits, at the cap its source would have: for the file of the project, the cap it brings;
/// for another, the cap in force in `own`. A list past it leaves the values, an error of the
/// file at its entry with the text of the cap: what the registry would refuse it with.
fn judge_list_caps(
    layer: FileLayer,
    parsed: &mut ParsedSettingsFile,
    index: &DeclIndex,
    own: &RegistrySettings,
) {
    let cap = if layer == FileLayer::Project {
        // The entries of a file read are in the order of its text: the first of the key holds,
        // as when the registry sorts them.
        let brought = RegistrySettings::list_cap_key(index)
            .and_then(|key| parsed.values.iter().find(|entry| entry.key == key));
        RegistrySettings::list_cap_brought(brought.map(|entry| &entry.value))
    } else {
        own.max_list_items
    };
    let errors = &mut parsed.errors;
    let mut kept = |entry: &FileEntry| {
        let past = entry_past_cap(&entry.value, cap);
        if past {
            errors.push(FileError::of_entry(
                codes::LIST_TOO_LONG,
                entry.at,
                format!("{}: {}", index.name(entry.key), ListCapText { max: cap }).into_boxed_str(),
                Some(entry.key),
            ));
        }
        !past
    };
    parsed.values.retain(&mut kept);
    for profile in &mut parsed.profiles {
        profile.values.retain(&mut kept);
    }
}

/// The values of a file read, by name, as text, and the entries its reading refused.
fn file_values(
    layer: FileLayer,
    path: &StoragePath,
    text: &crate::file::SettingsText,
    read: &FileRead,
    index: &DeclIndex,
) -> Result<(SideValues, Vec<RefusedEntry>), CommandError> {
    let mut parsed = parse_file(
        path,
        layer,
        &text.text,
        text.content,
        (index, &read.own, &read.limits),
    )?;
    judge_list_caps(layer, &mut parsed, index, &read.own);
    let mut refused = Vec::new();
    for error in &parsed.errors {
        push_refused_entries(index, error, &mut refused);
    }
    let mut texts = ValueTexts::new(index);
    let values = parsed
        .values
        .iter()
        .map(|entry| {
            (
                String::from(index.name(entry.key)),
                texts.entry(entry.key, &entry.value),
            )
        })
        .collect();
    Ok((values, refused))
}

/// The job of `setting.diff` with a file: each file read first, the work handed borrowed, so
/// that a step run again from its start finds it whole.
pub(crate) fn diff_run(
    result: &mut DiffResult,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let index = catalog(ctx.registry())?.index();
    let (files, limits) = ctx
        .handed()
        .and_then(|handed| handed.downcast_ref::<DiffWork>())
        .map(|work| {
            let file = |side: &Side| match side {
                Side::File(file) => Some(NamedFile::clone(file)),
                Side::Values(_) => None,
            };
            ([file(&work.a), file(&work.b)], work.read.limits)
        })
        .ok_or_else(internal)?;
    let mut texts: [ReadFile; DIFF_SIDES] = [None, None];
    for (text, file) in texts.iter_mut().zip(files) {
        if let Some(file) = file {
            let (layer, path) = file.recognized(ctx)?;
            let read = read_answered(ctx, &path, &limits)?;
            *text = Some((layer, path, read));
        }
    }
    let DiffWork { a, b, read } = ctx
        .handed()
        .and_then(|handed| handed.downcast_mut::<DiffWork>())
        .ok_or_else(internal)?;
    let read: &FileRead = read;
    let mut refused = Vec::new();
    // Every read is answered: no step runs again, the values given move out of the work.
    let mut side = |side: &mut Side, text: &ReadFile| match (side, text) {
        (Side::Values(values), _) => Ok(core::mem::take(values)),
        (Side::File(_), Some((layer, path, text))) => {
            let (values, errors) = file_values(*layer, path, text, read, index)?;
            refused.extend(errors);
            Ok(values)
        }
        (Side::File(..), None) => Err(internal()),
    };
    let a = side(a, &texts[0])?;
    let b = side(b, &texts[1])?;
    *result = DiffResult {
        differences: differences(a, b),
        refused,
    };
    Ok(JobStep::Done)
}

// ----- setting.file.check ------------------------------------------------------------------

/// `setting.file.check`, prepared at S2: without a path, the values of the project each
/// platform that applies masks, answered at once; with one, the file read by a job.
pub(crate) fn check_prepare(
    args: &PathArgs,
    result: &mut CheckResult,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    if let Some(path) = &args.path {
        let path = storage_path(path)?;
        let place = published_place(ctx);
        let read = ctx
            .with_module_state::<SettingsService, _>(|service| {
                let file = NamedFile::of(service.registry(), path, place.as_ref())?;
                Ok::<_, CommandError>(FileRead::of(service, Some(file)))
            })
            .map_err(|_| no_service())??;
        return Ok(Prepared::Job(Box::new(read)));
    }
    result.findings = ctx
        .with_module_state::<SettingsService, _>(|service| masked(service.registry()))
        .map_err(|_| no_service())?;
    Ok(Prepared::Answered(Applied::Done))
}

/// The values of the project a platform that applies masks.
fn masked(registry: &SettingsRegistry) -> Vec<Finding> {
    let mut findings = Vec::new();
    for &at in &registry.applying {
        let Some(platform) = registry.platforms.get(at) else {
            continue;
        };
        for (key, entry) in &registry.project.values {
            if platform.snapshot.get(*key).is_some() {
                let place = entry.origin.place();
                findings.push(Finding {
                    code: codes::warnings::MASKED.to_string(),
                    file: registry
                        .project
                        .origin
                        .as_ref()
                        .map_or_else(String::new, |origin| String::from(&*origin.path)),
                    line: place.line,
                    column: place.column,
                    message: format!(
                        "{}: masked on the platform {}",
                        registry.name(*key),
                        platform.name
                    ),
                });
            }
        }
    }
    findings
}

/// The job of `setting.file.check {path}`: every error with its line and column, the entries
/// of absent modules kept, the conflicts of a merge left; the file read as the source it feeds.
/// The answer is set whole once the file is read: a step run again answers once, and a read
/// that answers later is never a finding.
pub(crate) fn check_run(
    result: &mut CheckResult,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let index = catalog(ctx.registry())?.index();
    let (named, limits) = ctx
        .handed()
        .and_then(|handed| handed.downcast_ref::<FileRead>())
        .and_then(|read| Some((read.file.clone()?, read.limits)))
        .ok_or_else(internal)?;
    let (layer, path) = named.recognized(ctx)?;
    let file = path.to_text();
    // Read here, not by `read_answered`: a text that cannot be read is a finding of the check,
    // not a refusal of the call; only a file that is not there, or a storage that answers later,
    // refuses it.
    let text = match read_settings_text(&mut ctx.files(), &path, &limits) {
        Ok(Some(text)) => text,
        Ok(None) => {
            return Err(settings_file_error(&SettingsFileError::not_found(&path)));
        }
        // The storage answers later: the step runs again once it has.
        Err(error) if error.is_waiting() => {
            return Err(settings_file_error(&error));
        }
        // A text refused at its place: the finding at that place, its message alone, as a fault
        // of a text read is said (the code in its field, not in the message).
        Err(SettingsFileError::Invalid(error)) => {
            result.findings.clear();
            push_findings(&file, &error, &mut result.findings);
            return Ok(JobStep::Done);
        }
        Err(error) => {
            result.findings = vec![Finding {
                code: error.code().to_string(),
                file,
                line: 0,
                column: 0,
                message: error.to_string(),
            }];
            return Ok(JobStep::Done);
        }
    };
    let read = ctx
        .handed()
        .and_then(|handed| handed.downcast_ref::<FileRead>())
        .ok_or_else(internal)?;
    let mut parsed = parse_file(
        &path,
        layer,
        &text.text,
        text.content,
        (index, &read.own, &read.limits),
    )?;
    judge_list_caps(layer, &mut parsed, index, &read.own);
    result.findings.clear();
    for error in &parsed.errors {
        push_findings(&file, error, &mut result.findings);
    }
    result
        .findings
        .extend(parsed.kept.iter().map(|kept| Finding {
            code: codes::warnings::MODULE_ABSENT_KEPT.to_string(),
            file: file.clone(),
            line: kept.at.line,
            column: kept.at.column,
            message: format!(
                "{}: a setting of a module the project does not take, kept",
                kept.name
            ),
        }));
    result.findings.extend(conflicts_of(&text.text, &file));
    Ok(JobStep::Done)
}

/// The conflicts a merge left in a file of the author.
#[cfg(feature = "author-files")]
fn conflicts_of(text: &str, file: &str) -> Vec<Finding> {
    if !file.ends_with(crate::AUTHOR_EXTENSION) {
        return Vec::new();
    }
    crate::file::merge_conflicts(text)
        .unwrap_or_default()
        .iter()
        .map(|conflict| Finding {
            code: codes::FILE_INVALID.to_string(),
            file: String::from(file),
            line: 0,
            column: 0,
            message: format!(
                "{}: a conflict of a merge left in [{}]",
                conflict.name, conflict.section
            ),
        })
        .collect()
}

/// A build without the files of the author reads no conflict.
#[cfg(not(feature = "author-files"))]
fn conflicts_of(_text: &str, _file: &str) -> Vec<Finding> {
    Vec::new()
}

// ----- setting.file.merge ------------------------------------------------------------------

/// What `setting.file.merge` carries to its job.
pub(crate) struct MergeWork {
    paths: [StoragePath; crate::commands::work::MERGE_VERSIONS],
    out: Option<StoragePath>,
    limits: FileLimits,
}

/// `setting.file.merge`, prepared at S2: the paths and the settings of the moment.
pub(crate) fn merge_prepare(
    args: &MergeArgs,
    _result: &mut MergeResult,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    let paths = [
        storage_path(&args.base)?,
        storage_path(&args.ours)?,
        storage_path(&args.theirs)?,
    ];
    let out = args.out.as_deref().map(storage_path).transpose()?;
    let limits = ctx
        .with_module_state::<SettingsService, _>(|service| service.file_settings().file_limits())
        .map_err(|_| no_service())?;
    Ok(Prepared::Job(Box::new(MergeWork { paths, out, limits })))
}

/// The job of `setting.file.merge`: three versions merged by name of setting; the file written
/// when `out` is given.
pub(crate) fn merge_run(
    result: &mut MergeResult,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let (paths, out, limits) = ctx
        .handed()
        .and_then(|handed| handed.downcast_ref::<MergeWork>())
        .map(|work| (work.paths.clone(), work.out.clone(), work.limits))
        .ok_or_else(internal)?;
    let (merged, written) = merge_into(ctx, &paths, out.as_ref(), &limits)?;
    result.conflicts = conflict_rows(&merged);
    if let (Some(out), Some(written)) = (&out, written) {
        result.written = (!written.dry_run).then(|| out.to_text());
    }
    Ok(JobStep::Done)
}

/// Merges the three versions `paths` and writes the merge into `out`, if any: never over a text
/// of another program the merge has not read (`command.conflict`).
///
/// `out` is read first, then the versions, and the write expects the text so read. Whatever name
/// `out` bears, it may be one of the versions (another case on a disk that ignores it, a link):
/// a text another program writes there after this first reading is a conflict. Nothing compares
/// paths, nor supposes what the disk makes of them.
pub(crate) fn merge_into(
    ctx: &mut dyn FileWriter,
    [base, ours, theirs]: &[StoragePath; crate::commands::work::MERGE_VERSIONS],
    out: Option<&StoragePath>,
    limits: &FileLimits,
) -> Result<(crate::commands::work::FileMerge, Option<WrittenFiles>), CommandError> {
    let held = match out.map(|out| ctx.storage().map(|mut files| files.read(out))) {
        None => None,
        Some(read) => match read? {
            Ok(bytes) => Some(ContentHash::of(&bytes)),
            Err(error) if error.not_found => None,
            Err(error) => return Err(stored(error)),
        },
    };
    let merged = merge_files(&mut ctx.storage()?, [base, ours, theirs], limits)
        .map_err(|error| settings_file_error(&error))?;
    let written = match out {
        Some(out) => {
            let file = FileWrite {
                path: out,
                bytes: merged.text.as_bytes(),
            };
            Some(replace_unchanged(ctx, &[file], &[held])?)
        }
        None => None,
    };
    Ok((merged, written))
}

/// The conflicts of a merge, as rows.
#[cfg(feature = "author-files")]
fn conflict_rows(merged: &crate::commands::work::FileMerge) -> Vec<ConflictRow> {
    merged
        .conflicts
        .iter()
        .map(|conflict| ConflictRow {
            section: String::from(&*conflict.section),
            name: String::from(&*conflict.name),
            base: conflict.base.as_deref().map(String::from),
            ours: conflict.ours.as_deref().map(String::from),
            theirs: conflict.theirs.as_deref().map(String::from),
        })
        .collect()
}

/// A build without the files of the author merges none.
#[cfg(not(feature = "author-files"))]
fn conflict_rows(_merged: &crate::commands::work::FileMerge) -> Vec<ConflictRow> {
    Vec::new()
}

/// Whether `setting.file.merge` reads only: without `out`, the class `observe` is enough.
pub(crate) fn merge_check(
    registry: &t3dd_command::Registry,
    args: &MergeArgs,
    grants: t3dd_command::Grants,
) -> Result<bool, CommandError> {
    path_check(registry, args.out.as_deref(), grants)
}

// ----- setting.file.migrate and setting.file.reload ----------------------------------------

/// The files the registry reads, each with its layer, its path and what it holds; the file of
/// the user from the place the facade published. With `only`, that file alone is made.
fn known_files(
    service: &SettingsService,
    place: Option<&UserFilePlace>,
    only: Option<&StoragePath>,
) -> Vec<FileWork> {
    let registry = service.registry();
    let mut files = Vec::new();
    let mut add = |layer: FileLayer, snapshot: &SourceSnapshot| {
        // With `only`, a file of another path is passed by its text: no path is made for it.
        let wanted = only.is_none_or(|only| {
            snapshot
                .origin
                .as_ref()
                .is_some_and(|origin| names_path(&origin.path, only))
        });
        if !wanted {
            return;
        }
        // The path wanted is in hand: it is not read again from the text.
        if let Some(path) = only.cloned().or_else(|| path_of(snapshot)) {
            files.push(
                FileWork::of(layer, path, Some(snapshot), FileChange::Reload)
                    .remembering(snapshot.clone()),
            );
        }
    };
    for (layer, snapshot) in author_files(registry) {
        add(layer, snapshot);
    }
    for context in &registry.users {
        if let crate::registry::ContextName::User(id) = context.name {
            add(FileLayer::UserProfile(id), &context.own);
        }
    }
    // The file for all the projects, where this host has that source: read even when the
    // registry holds no text of it yet, as the file of the player is.
    if let Ok(path) = crate::commands::edit::all_projects_place(registry)
        && only.is_none_or(|only| *only == path)
    {
        let held = registry.all_projects.clone();
        files.push(FileWork::all_projects(registry, path, FileChange::Reload).remembering(held));
    }
    if let Some(place) = place.filter(|place| only.is_none_or(|only| only == place.file())) {
        let mut user = FileWork::of(
            FileLayer::User,
            place.file().clone(),
            None,
            FileChange::Reload,
        );
        // The hash of the file as the registry last read or wrote it, when it is this file: a
        // reading of it unchanged swaps nothing (`001-socle-du-moteur-et-reglages/193-reglages-decision-018-validation.md`,
        // point 8).
        user.held = registry
            .user_origin
            .as_ref()
            .filter(|origin| names_path(&origin.path, place.file()))
            .map(|origin| origin.content);
        user.names = registry
            .user
            .iter()
            .enumerate()
            .filter_map(|(at, entry)| entry.as_ref().and(crate::registry::key_at(at)))
            .collect();
        files.push(user.remembering(registry.user_snapshot()));
    }
    // A file of the player whose profile has a change not written yet: the registry holds
    // more than the file says, an equal hash (or a file absent both times) proves nothing.
    // Read or migrated, it is taken whole, as the file says it (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
    // `001-socle-du-moteur-et-reglages/193-reglages-decision-018-validation.md`, points 8 and 13).
    for file in &mut files {
        if let Some(profile) = file.player_file() {
            file.pending = service.user_generation(profile);
            // A list of it the registry refused for the cap may hold now: read again, it is
            // swapped even unchanged, as its next loading.
            if !registry.refused_lists_of(profile).is_empty() {
                file.held = None;
            }
        }
    }
    files
}

/// `setting.file.reload`, prepared at S2: every file the registry reads, or the one named.
pub(crate) fn reload_work(
    service: &mut SettingsService,
    args: &PathArgs,
    place: Option<&UserFilePlace>,
) -> Result<AuthorWork, CommandError> {
    // A user profile that never had a file is not read: its starting values stay, and the
    // write due makes its file (`001-socle-du-moteur-et-reglages/193-reglages-decision-018-validation.md`, point 13).
    let wanted = args.path.as_deref().map(storage_path).transpose()?;
    let absent = match &wanted {
        Some(wanted) => AbsentSource::of(service.registry(), wanted)?,
        None => None,
    };
    let files = known_files(service, place, wanted.as_ref());
    let Some(wanted) = wanted.filter(|_| files.is_empty()) else {
        return Ok(AuthorWork::new(service, files));
    };
    // Known under no such spelling: one of the files may be this very one, which the job asks
    // the storage.
    let known = known_files(service, place, None);
    if known.is_empty() && absent.is_none() {
        return Err(crate::commands::edit::no_file_read(&wanted.to_text()));
    }
    Ok(AuthorWork::new(service, files).or_known(wanted, known, absent))
}

/// The scopes of `setting.file.migrate`: `persist`, and a person for a file of settings.
pub(crate) fn migrate_check(
    registry: &t3dd_command::Registry,
    args: &PathArgs,
    grants: t3dd_command::Grants,
) -> Result<bool, CommandError> {
    let path = args.path.as_deref().unwrap_or_default();
    t3dd_command::write_waits_at(registry, t3dd_command::Effect::Persist, path, grants)
}

/// `setting.file.migrate`, prepared at S2: the file migrated; taken in by the registry when it
/// reads it, under this spelling of its path or another one, which the job asks the storage.
pub(crate) fn migrate_work(
    service: &mut SettingsService,
    args: &PathArgs,
    place: Option<&UserFilePlace>,
) -> Result<AuthorWork, CommandError> {
    let path = storage_path(args.path.as_deref().unwrap_or_default())?;
    let absent = AbsentSource::of(service.registry(), &path)?;
    let known = known_files(service, place, Some(&path)).into_iter().next();
    if let Some(mut file) = known {
        file.change = FileChange::Migrate;
        return Ok(AuthorWork::new(service, vec![file]));
    }
    let known = known_files(service, place, None);
    let layer = layer_of(service.registry(), &path, place);
    let file = FileWork::of(layer, path.clone(), None, FileChange::Migrate).unswapped();
    Ok(AuthorWork::new(service, vec![file]).or_known(path, known, absent))
}

/// What `backup.restore` plays so that the registry reads again the files of settings it puts back:
/// the host publishes it with its registry of commands. The same work as `setting.file.reload`, on
/// the files put back alone.
pub const PUT_BACK_READER: PutBackReader = PutBackReader {
    prepare: put_back_prepare,
    read: put_back_read,
    apply: put_back_apply,
};

/// The files the registry holds, prepared at S2: the one put back when the call names it, each of
/// them for a group, whose job alone knows the files.
fn put_back_prepare(
    path: Option<&StoragePath>,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    let place = published_place(ctx);
    let prepared = crate::commands::edit::prepare(ctx, |service| {
        let mut files = known_files(service, place.as_ref(), path);
        // A build without the files of the author reads none again: the call says so of those it
        // puts back.
        files.retain(|file| cfg!(feature = "author-files") || !file.is_author_file());
        // A file the registry does not hold, or a group whose job alone knows the files: the work
        // takes the compiler all the same, for what it will read.
        if files.is_empty() && cfg!(feature = "author-files") {
            let project =
                || StoragePath::new(t3dd_command::StorageRoot::Project, crate::PROJECT_FILE);
            let named = path.cloned().or_else(project);
            files.extend(named.as_ref().and_then(put_back_by_place));
        }
        Ok(AuthorWork::new(service, files))
    })?;
    Ok(match prepared {
        // No file of settings: the restore is a job all the same.
        Prepared::Answered(_) => Prepared::Job(Box::new(AuthorWork::default())),
        prepared => prepared,
    })
}

/// The files of settings put back, read as `setting.file.reload` reads them: those the registry
/// holds, and those a start would read by their place, as a platform removed before.
fn put_back_read(
    written: &WrittenFiles,
    read: &mut PutBackRead,
    ctx: &mut JobCtx<'_>,
) -> Result<(), CommandError> {
    let work = handed_work(ctx.handed())?;
    work.keep_files(|file| written.files.iter().any(|put| put.path == file.path));
    for put in &written.files {
        let held = work.files().iter().map(|file| &file.path);
        let aside = work.set_aside().iter().map(|(path, _)| path);
        if held.chain(aside).any(|path| *path == put.path) {
            continue;
        }
        let Some(file) = put_back_by_place(&put.path) else {
            continue;
        };
        if cfg!(feature = "author-files") {
            work.add_file(file);
        } else {
            let absent = crate::commands::answer::author_files_absent();
            read.refused.push(not_in_force(put.path.to_text(), &absent));
        }
    }
    crate::commands::edit::set_unread_aside(ctx)?;
    let work = handed_work(ctx.handed())?;
    for (path, error) in work.set_aside() {
        read.refused.push(not_in_force(path.to_text(), error));
    }
    let files: Vec<StoragePath> = work.files().iter().map(|file| file.path.clone()).collect();
    if files.is_empty() {
        return Ok(());
    }
    // The version put back took the place of one kept as a copy: when that one is what the registry
    // holds, it is not kept twice.
    let mut replaced = Vec::with_capacity(files.len());
    for path in &files {
        let put = written.files.iter().find(|put| put.path == *path);
        replaced.push(match put.and_then(|put| put.backup.as_ref()) {
            Some(copy) => Some(t3dd_collections::ContentHash::of(
                &ctx.files().read(copy).map_err(stored)?,
            )),
            None => None,
        });
    }
    handed_work(ctx.handed())?.forget_kept(&replaced);
    let mut result = FileWritten::default();
    match crate::commands::edit::run(&mut result, ctx) {
        Ok(_) => {
            let again = written.files.iter().map(|put| &put.path);
            read.files = again
                .filter(|path| files.contains(path))
                .map(StoragePath::to_text)
                .collect();
            read.changed = result.changed;
            let refused = result.refused.into_iter().map(put_back_refused);
            read.refused.extend(refused);
        }
        Err(error) if error.code() == t3dd_command::codes::STORAGE_WAITING => return Err(error),
        // The files are back all the same: the call says they are not in force, and why.
        Err(error) => {
            handed_work(ctx.handed())?.takes_nothing_in();
            let refused = files
                .iter()
                .map(|path| not_in_force(path.to_text(), &error));
            read.refused.extend(refused);
        }
    }
    Ok(())
}

/// The file of settings put back at `path`, by its place alone, when a start reads that place: the
/// project, a platform, the profiles of the project.
fn put_back_by_place(path: &StoragePath) -> Option<FileWork> {
    let layer = layer_of_place(path);
    matches!(
        layer,
        FileLayer::Project | FileLayer::Platform(_) | FileLayer::ProjectProfiles
    )
    .then(|| FileWork::of(layer, path.clone(), None, FileChange::Reload))
}

/// The file `name` put back and not in force, for `error`.
fn not_in_force(name: String, error: &CommandError) -> PutBackRefused {
    PutBackRefused {
        name,
        code: String::from(error.code().as_str()),
        message: error.to_string(),
    }
}

/// The sources read swapped in the pass, as the end applied of `setting.file.reload` does.
fn put_back_apply(read: &mut PutBackRead, ctx: &mut EditCtx<'_>) -> Result<(), CommandError> {
    let mut result = FileWritten {
        changed: read.changed,
        ..FileWritten::default()
    };
    crate::commands::edit::apply(&mut result, ctx)?;
    read.changed = result.changed;
    read.refused
        .extend(result.refused.into_iter().map(put_back_refused));
    Ok(())
}

/// An entry refused, as the answer of `backup.restore` says it.
fn put_back_refused(entry: RefusedEntry) -> PutBackRefused {
    PutBackRefused {
        name: entry.name,
        code: entry.code,
        message: entry.message,
    }
}

/// The place of the files of the player the facade published.
pub(crate) fn published_place(ctx: &ControlCtx<'_>) -> Option<UserFilePlace> {
    published::<UserFilePlace>(ctx.registry()).cloned()
}

/// The report of a migration, in its answer.
pub(crate) fn migrated(report: &crate::file::MigrationReport, result: &mut MigrateResult) {
    result.renamed = report
        .renamed
        .iter()
        .map(|entry| MigratedEntry {
            from: String::from(&*entry.from),
            to: String::from(&*entry.to),
            value: String::new(),
        })
        .collect();
    result.dropped = report
        .dropped
        .iter()
        .map(|entry| MigratedEntry {
            from: String::from(&*entry.name),
            to: String::new(),
            value: String::from(&*entry.value),
        })
        .collect();
}

/// The job of `setting.file.migrate`: the work on the files, and its report.
pub(crate) fn migrate_run(
    result: &mut MigrateResult,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let step = crate::commands::edit::run(&mut result.file, ctx)?;
    if let Some(work) = ctx
        .handed()
        .and_then(|handed| handed.downcast_ref::<AuthorWork>())
    {
        migrated(&work.report, result);
    }
    result.path = result.file.files.first().cloned().unwrap_or_default();
    Ok(step)
}

/// The end applied of `setting.file.migrate`.
pub(crate) fn migrate_apply(
    result: &mut MigrateResult,
    ctx: &mut EditCtx<'_>,
) -> Result<JobStep, CommandError> {
    crate::commands::edit::apply(&mut result.file, ctx)?;
    Ok(JobStep::Done)
}

/// The end applied of a work on the files whose answer is `FileWritten`.
pub(crate) fn written_apply(
    result: &mut FileWritten,
    ctx: &mut EditCtx<'_>,
) -> Result<JobStep, CommandError> {
    crate::commands::edit::apply(result, ctx)?;
    Ok(JobStep::Done)
}

// ----- setting.machine.check ---------------------------------------------------------------

/// What `setting.machine.check` carries to its job: the machines, the sets and their keys, the
/// facts derived, the files of the author to read again, the profile of the host.
pub(crate) struct MachineWork {
    machines: Vec<crate::synthetic::SyntheticMachine>,
    prefix: Option<String>,
    profile: HostProfile,
    derived: Vec<(&'static str, &'static [&'static str])>,
    files: Vec<(FileLayer, StoragePath)>,
    read: FileRead,
}

/// `setting.machine.check`, prepared at S2: the machines asked, and what a registry is made
/// of; the job freezes one registry per machine, never S2 (it costs milliseconds).
pub(crate) fn machine_prepare(
    args: &MachineCheckArgs,
    _result: &mut MachineCheck,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    // The table of the machines is a check of the author: a build without its files has none
    // (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
    // point 42 (a)).
    #[cfg(not(feature = "author-files"))]
    {
        let _ = (args, ctx);
        Err(crate::commands::answer::author_files_absent())
    }
    #[cfg(feature = "author-files")]
    machine_prepare_with(args, ctx)
}

/// `machine_prepare`, with the table of the machines.
#[cfg(feature = "author-files")]
fn machine_prepare_with(
    args: &MachineCheckArgs,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    // A table that does not read is said, with its line: never no machine in silence.
    let mut machines =
        crate::synthetic::machine_table().map_err(|why| failure(codes::FILE_INVALID, why))?;
    if !args.machines.is_empty() {
        machines.retain(|machine| args.machines.iter().any(|name| name == machine.name));
        if machines.is_empty() {
            return Err(failure(
                t3dd_command::codes::INVALID_ARGUMENTS,
                format!(
                    "{}: no synthetic machine of these names",
                    args.machines.join(", ")
                ),
            ));
        }
    }
    let work = ctx
        .with_module_state::<SettingsService, _>(|service| {
            MachineWork::of(service, machines, args.prefix.clone())
        })
        .map_err(|_| no_service())?;
    Ok(Prepared::Job(Box::new(work)))
}

impl MachineWork {
    /// The form of the registry of `service` a registry is frozen from for each of `machines`:
    /// its profile of host, its derived facts and the files of the project, its platforms and
    /// its profiles, read again by the job. Copied at S2 by `setting.machine.check` and by
    /// `setting.get {facts}`, which freeze the same way.
    fn of(
        service: &SettingsService,
        machines: Vec<crate::synthetic::SyntheticMachine>,
        prefix: Option<String>,
    ) -> Self {
        let registry = service.registry();
        // Only the layer and the path of each file of the form: nothing else of it is copied
        // at S2.
        let files = author_files(registry)
            .filter_map(|(layer, snapshot)| Some((layer, path_of(snapshot)?)))
            .collect();
        Self {
            machines,
            prefix,
            profile: registry.profile,
            derived: registry.derived_facts.clone(),
            files,
            read: FileRead::of(service, None),
        }
    }
}

/// The files of the form a job was handed (`form` finds it in what was handed), read then
/// parsed: the form stays where it was handed, so that a step run again from its start finds
/// it whole.
fn read_form_files(
    ctx: &mut JobCtx<'_>,
    index: &DeclIndex,
    form: fn(&(dyn core::any::Any + Send)) -> Option<&MachineWork>,
) -> Result<Vec<ParsedSettingsFile>, CommandError> {
    let (paths, limits) = ctx
        .handed()
        .and_then(|handed| form(handed))
        .map(|work| (work.files.clone(), work.read.limits))
        .ok_or_else(internal)?;
    let mut texts = Vec::with_capacity(paths.len());
    for (layer, path) in &paths {
        if let Some(text) = read_settings_text(&mut ctx.files(), path, &limits)
            .map_err(|error| settings_file_error(&error))?
        {
            texts.push((*layer, path, text));
        }
    }
    let work = ctx
        .handed()
        .and_then(|handed| form(handed))
        .ok_or_else(internal)?;
    texts
        .iter()
        .map(|(layer, path, text)| {
            parse_file(
                path,
                *layer,
                &text.text,
                text.content,
                (index, &work.read.own, &work.read.limits),
            )
        })
        .collect()
}

/// What every registry of a check is declared with, the same for each machine: made once per
/// job.
struct FreezeForm {
    /// The sets declared, each once, with their module.
    sets: Vec<(t3dd_base::ModuleName, &'static crate::decl::SettingSetDecl)>,
}

impl FreezeForm {
    /// The form of the declarations of `index`; its sets of keys, with the defaults of their
    /// keys, are read in the index itself.
    fn of(index: &DeclIndex) -> Self {
        // The sets added, by the address of their static declaration: the set of the registry
        // is added by the builder itself.
        let own_set = crate::registry::own_set().address();
        let mut sets: Vec<(t3dd_base::ModuleName, &'static crate::decl::SettingSetDecl)> =
            Vec::new();
        for key in (0..index.len()).filter_map(crate::registry::key_at) {
            let (Some((set, _)), Some(module)) = (index.location(key), index.module(key)) else {
                continue;
            };
            let address = set.address();
            if address == own_set || sets.iter().any(|(_, held)| held.address() == address) {
                continue;
            }
            sets.push((module, set));
        }
        Self { sets }
    }
}

/// A registry frozen for one machine, from the declarations of `index`, the files read and the
/// facts of the machine.
fn freeze_for(
    index: &DeclIndex,
    form: &FreezeForm,
    work: &MachineWork,
    machine: &crate::synthetic::SyntheticMachine,
    files: &[ParsedSettingsFile],
) -> Result<(SettingsRegistry, crate::registry::FreezeReport), crate::registry::SettingsError> {
    let host = index
        .host()
        .map_or(t3dd_base::HostKind::Game, |host| host.host);
    let mut builder = crate::registry::SettingsBuilder::new(NO_MODULES, host, work.profile);
    for (name, keys) in index.key_sets() {
        builder.declare_keys(name, keys);
    }
    for (name, reads) in &work.derived {
        builder.declare_derived_fact(name, reads);
    }
    for (module, set) in &form.sets {
        builder.add_set(*module, set)?;
    }
    builder.add_facts(machine.facts.clone());
    for file in files {
        builder.add_source_file(file.clone());
    }
    builder.freeze()
}

/// The job of `setting.machine.check`: for each machine, the platform files that apply, the
/// effective values, the values brought within a limit, the errors.
pub(crate) fn machine_run(
    result: &mut MachineCheck,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let index = catalog(ctx.registry())?.index();
    let files = read_form_files(ctx, index, |handed| handed.downcast_ref::<MachineWork>())?;
    let work = ctx
        .handed()
        .and_then(|handed| handed.downcast_ref::<MachineWork>())
        .ok_or_else(internal)?;
    let form = FreezeForm::of(index);
    let mut rows = Vec::with_capacity(work.machines.len());
    for machine in &work.machines {
        let mut row = MachineRow {
            machine: String::from(machine.name),
            ..MachineRow::default()
        };
        match freeze_for(index, &form, work, machine, &files) {
            Ok((registry, report)) => {
                row.platforms = registry
                    .applying
                    .iter()
                    .filter_map(|at| registry.platforms.get(*at))
                    .map(|platform| String::from(platform.name.as_str()))
                    .collect();
                let mut texts = ValueTexts::new(registry.decl_index());
                let mut keys: Vec<SettingKey> = (0..registry.len())
                    .filter_map(crate::registry::key_at)
                    .filter(|key| {
                        work.prefix
                            .as_deref()
                            .is_none_or(|prefix| registry.name(*key).starts_with(prefix))
                    })
                    .collect();
                keys.sort_unstable_by(|a, b| registry.name(*a).cmp(registry.name(*b)));
                for key in keys {
                    let Some(resolved) = registry.resolved_at(key, Ctx::Common) else {
                        continue;
                    };
                    row.values.push(Exported {
                        name: String::from(registry.name(key)),
                        value: texts.value(key, &resolved.value),
                        position: Some(position_text(&registry, key, resolved.position)),
                    });
                    if resolved.clamped {
                        row.clamped.push(String::from(registry.name(key)));
                    }
                }
                for (file, _, error) in &report.file_errors {
                    push_findings(file, error, &mut row.errors);
                }
                row.errors.extend(report.notes.iter().map(Finding::of_note));
            }
            Err(error) => row.errors.push(Finding {
                code: error
                    .code()
                    .map_or_else(String::new, |code| code.to_string()),
                file: String::new(),
                line: 0,
                column: 0,
                message: error.to_string(),
            }),
        }
        rows.push(row);
    }
    result.machines = rows;
    Ok(JobStep::Done)
}

// ----- setting.get {facts} -----------------------------------------------------------------

/// The name of the machine of a preview, in the errors of its freeze.
const PREVIEW_MACHINE: &str = "preview";

/// What `setting.get {facts}` carries to its job: the form of the registry, as
/// `setting.machine.check` copies it, the facts of the machine with those given in their place,
/// and the names asked.
pub(crate) struct PreviewWork {
    form: MachineWork,
    /// The call, without its facts: the names, the prefix, its page.
    args: GetArgs,
    /// `setting.list_page_size` of the moment.
    page_size: u32,
}

/// `setting.get`, prepared at S2: without facts, the states answered at once from the
/// registry; with facts, a preview on another device (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.6,
/// `001-socle-du-moteur-et-reglages/192-reglages-decision-017-validation.md`, point 5): the facts of the machine with those given in their place, frozen in
/// a job as `setting.machine.check` freezes a machine, the registry left as it is.
pub(crate) fn get_prepare(
    args: &GetArgs,
    result: &mut GetResult,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    if args.facts.is_empty() {
        let order = crate::commands::answer::search(ctx.registry())?.name_order();
        *result = ctx
            .with_module_state::<SettingsService, _>(|service| observe::get(service, order, args))
            .map_err(|_| no_service())??;
        return Ok(Prepared::Answered(Applied::Unchanged));
    }
    if args.names.is_empty() && args.prefix.is_none() {
        return Err(failure(
            t3dd_command::codes::INVALID_ARGUMENTS,
            String::from("name the settings: `names` or `prefix`"),
        ));
    }
    let work = ctx
        .with_module_state::<SettingsService, _>(|service| {
            let registry = service.registry();
            let given = facts_of(registry, &args.facts)?;
            let mut facts = registry.facts().clone();
            for (name, value) in given.iter() {
                facts.set(name, value.clone());
            }
            let machine = crate::synthetic::SyntheticMachine {
                name: PREVIEW_MACHINE,
                facts,
            };
            Ok::<_, CommandError>(PreviewWork {
                // The prefix is read from the call, where `setting.get` reads it.
                form: MachineWork::of(service, vec![machine], None),
                // The call without its facts, which the form holds already: nothing of them
                // copied twice.
                args: GetArgs {
                    names: args.names.clone(),
                    prefix: args.prefix.clone(),
                    facts: Vec::new(),
                    cursor: args.cursor.clone(),
                    limit: args.limit,
                },
                page_size: service.file_settings().list_page_size,
            })
        })
        .map_err(|_| no_service())??;
    Ok(Prepared::Job(Box::new(work)))
}

/// The job of `setting.get {facts}`: a registry frozen from the form and the facts, read as
/// `setting.get` reads the registry; nothing is applied.
pub(crate) fn get_run(
    result: &mut GetResult,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let index = catalog(ctx.registry())?.index();
    let files = read_form_files(ctx, index, |handed| {
        handed.downcast_ref::<PreviewWork>().map(|work| &work.form)
    })?;
    let work = ctx
        .handed()
        .and_then(|handed| handed.downcast_ref::<PreviewWork>())
        .ok_or_else(internal)?;
    let [machine] = work.form.machines.as_slice() else {
        return Err(internal());
    };
    let form = FreezeForm::of(index);
    let (registry, _) = freeze_for(index, &form, &work.form, machine, &files).map_err(|error| {
        failure(
            error.code().unwrap_or(t3dd_command::codes::INTERNAL),
            format!("{PREVIEW_MACHINE}: {error}"),
        )
    })?;
    // The order of the names of the registry frozen here, made in the job.
    let order = NameOrder::of(registry.decl_index());
    *result = observe::get_in(&registry, &order, &work.args, work.page_size)?;
    Ok(JobStep::Done)
}

// ----- setting.profile.check ---------------------------------------------------------------

/// `setting.profile.check`, prepared at S2: the copies its job compiles.
pub(crate) fn profile_check_prepare(
    _result: &mut CheckResult,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    let work = ctx
        .with_module_state::<SettingsService, _>(|service| observe::profile_check_work(service))
        .map_err(|_| no_service())?;
    Ok(Prepared::Job(Box::new(work)))
}

/// The job of `setting.profile.check`: the profiles compiled on the copies.
pub(crate) fn profile_check_run(
    result: &mut CheckResult,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let work = ctx
        .handed()
        .and_then(|handed| handed.downcast_mut::<ProfileCheckWork>())
        .ok_or_else(internal)?;
    *result = observe::profile_check(work);
    Ok(JobStep::Done)
}

// ----- setting.schema.generate -------------------------------------------------------------

/// The place `setting.schema.generate` writes the schema at, chosen at node S2: the path the
/// call names, or `setting.schema_path` of the moment, which the job then holds.
pub(crate) struct SchemaPlace(String);

/// The scopes of `setting.schema.generate`: `persist`, and a person for a file of settings. The place
/// of `setting.schema_path` is not read here: a setting, written by who may write it.
pub(crate) fn schema_generate_check(
    registry: &t3dd_command::Registry,
    args: &SchemaGenerateArgs,
    grants: t3dd_command::Grants,
) -> Result<bool, CommandError> {
    match args.path.as_deref() {
        Some(path) => {
            t3dd_command::write_waits_at(registry, t3dd_command::Effect::Persist, path, grants)
        }
        None => class_admits(t3dd_command::Effect::Persist, grants),
    }
}

/// The preparation of `setting.schema.generate` at node S2: the path the call names, or the
/// setting `setting.schema_path` read on the service, handed to the job.
pub(crate) fn schema_generate_prepare(
    args: &SchemaGenerateArgs,
    ctx: &mut ControlCtx<'_>,
) -> Result<Prepared, CommandError> {
    let path = match args.path.as_deref() {
        Some(path) => String::from(path),
        None => ctx
            .with_module_state::<SettingsService, _>(|service| {
                service.file_settings().schema_path.clone()
            })
            .map_err(|_| no_service())?,
    };
    project_path_fits(&path)?;
    Ok(Prepared::Job(Box::new(SchemaPlace(path))))
}

/// The job of `setting.schema.generate`: the schema of the catalogue written in the project,
/// at the place its preparation chose.
pub(crate) fn schema_generate(
    result: &mut SchemaWritten,
    ctx: &mut JobCtx<'_>,
) -> Result<JobStep, CommandError> {
    let catalog = catalog(ctx.registry())?;
    // The job ends at this step, whatever it gives: the path moves out of its place.
    let place = ctx
        .handed()
        .and_then(|handed| handed.downcast_mut::<SchemaPlace>())
        .map(|place| core::mem::take(&mut place.0))
        .ok_or_else(internal)?;
    let file = schema_file(catalog, &place).map_err(|error| settings_file_error(&error))?;
    let written = ctx.replace_files(&[FileWrite {
        path: &file.path,
        bytes: file.bytes,
    }])?;
    result.path = file.path.to_text();
    result.fingerprint = file.fingerprint.to_string();
    if written.dry_run {
        result.path.clear();
    }
    Ok(JobStep::Done)
}
