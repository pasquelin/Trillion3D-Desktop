//! What each command that edits a file of the author validates and changes, at S2, before its
//! job (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/171-reglages-surface-de-commande.md` §9, `001-socle-du-moteur-et-reglages/191-reglages-decision-016-validation.md`, point 8): `setting.project.set` and
//! `clear`, `setting.platform.*` that write, `setting.profile.*` that write, and
//! `setting.save {to: project|platform|all_projects}`, `setting.all_projects.set` and `clear`
//! (the file for all the projects, `001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`). Each gives the work
//! its job carries out (`edit.rs`); a build without the files of the author has none of them.

use t3dd_base::NameKey;
use t3dd_collections::find_name;
use t3dd_command::{CommandError, StoragePath, StorageRoot};

use crate::codes;
use crate::commands::answer::{failure, read_value, refusal_error};
use crate::commands::edit::{
    AuthorTarget, AuthorWork, FileChange, FileWork, all_projects_place, name_key, storage_path,
};
use crate::commands::forms::{
    ConditionArg, FactArg, LimitArg, MatchClearArgs, MatchSetArgs, NamedValue, NamesArgs,
    OrderArgs, PlatformArgs, PlatformClearArgs, PlatformCreateArgs, PlatformSetArgs, ProfileArgs,
    ProfileClearArgs, ProfileWriteArgs, ProjectSetArgs, SaveArgs, SaveTarget,
};
use crate::commands::observe::{Aim, key_named};
use crate::commands::service::SettingsService;
use crate::commands::session::{facts_of, session_keys};
use crate::commands::set::ProfileTableUse;
use crate::decl::{Selects, Source, TakesEffect, Writer};
use crate::fact::FactValue;
use crate::file::{AuthorValue, FileEdit, FileSection};
use crate::index::SettingKey;
use crate::registry::SettingsRegistry;
use crate::registry::profiles::{file_path, profile_sources, written_rank};
use crate::registry::types::Refusal;
use crate::source::{ConditionTest, EntryValue, FileLayer, ProfileDef, SourceSnapshot};
use crate::value::SettingValue;
use crate::{AUTHOR_EXTENSION, PLATFORMS_FOLDER, PROFILES_FOLDER, PROJECT_FILE};

/// The path of a file of the project.
pub(crate) fn project_path(relative: &str) -> Result<StoragePath, CommandError> {
    crate::file::SettingsFileError::project_path(relative)
        .map_err(|error| crate::commands::answer::settings_file_error(&error))
}

/// The path of the platform file `platform`.
pub(crate) fn platform_path(platform: NameKey) -> Result<StoragePath, CommandError> {
    project_path(&format!(
        "{PLATFORMS_FOLDER}/{}{AUTHOR_EXTENSION}",
        platform.as_str()
    ))
}

/// Where a value a command writes to a file of the author is posed, which says how it is
/// checked before the file is written.
#[derive(Clone, Copy)]
pub(crate) enum Posed {
    /// A value of a profile: checked as a file reads it, its kind and its bounds.
    InProfile,
    /// A value of the file of the project, or of the platform named: checked as the dry run
    /// of a write checks it, the value posed in its source
    /// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
    /// `001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md`,
    /// point 56 (b)).
    InFile(Option<NameKey>),
}

/// The value `text` of `name` checked by the registry for a file of `source`, as a command
/// would write it (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.8): a common value, the source admits it, the
/// build does not fix it, and what `checked_entries` checks.
pub(crate) fn checked_value(
    registry: &mut SettingsRegistry,
    name: &str,
    text: &str,
    source: Source,
    posed: Posed,
) -> Result<(SettingKey, EntryValue), CommandError> {
    let mut entries = [checked_given(registry, name, text, source)?];
    checked_entries(registry, source, &mut entries, posed)?;
    let [entry] = entries;
    Ok(entry)
}

/// The value `text` of `name` for a file of `source`, alone: the name (`writable_key`), then
/// the value read by its kind and its bounds; its set is judged by the caller
/// (`checked_entries`).
fn checked_given(
    registry: &SettingsRegistry,
    name: &str,
    text: &str,
    source: Source,
) -> Result<(SettingKey, EntryValue), CommandError> {
    let key = writable_key(registry, name, source)?;
    let value = read_value(
        registry.decl_index(),
        registry.registry_settings(),
        name,
        text,
    )?;
    Ok((key, value))
}

/// The values `given` (each a name and its value as text) checked by the registry for a file of
/// `source`, in the order given: each name (`writable_key`) and each value (its kind and its
/// bounds), then one judgment of their sets together (`checked_entries`,
/// `001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md`, point
/// 57 (b)). The check of several values given by name for a file of the author
/// (`author_values_to_set`,
/// `001-socle-du-moteur-et-reglages/230-reglages-decision-052-validation.md`, point 5); one value
/// is `checked_value`, by the same `checked_given`.
fn checked_values<'a>(
    registry: &mut SettingsRegistry,
    source: Source,
    given: impl IntoIterator<Item = (&'a str, &'a str)>,
    posed: Posed,
) -> Result<Vec<(SettingKey, EntryValue)>, CommandError> {
    let given = given.into_iter();
    let mut entries = Vec::with_capacity(given.size_hint().0);
    for (name, text) in given {
        entries.push(checked_given(registry, name, text, source)?);
    }
    checked_entries(registry, source, &mut entries, posed)?;
    Ok(entries)
}

/// The values `given` for the file `target`, checked as `checked_values` checks them, each posed.
fn author_values<'a>(
    registry: &mut SettingsRegistry,
    target: AuthorTarget,
    given: impl IntoIterator<Item = (&'a str, &'a str)>,
) -> Result<Vec<AuthorValue>, CommandError> {
    let entries = checked_values(registry, target.source(), given, Posed::InFile(None))?;
    Ok(entries
        .into_iter()
        .map(|(key, value)| AuthorValue {
            key,
            value: Some(value),
        })
        .collect())
}

/// The values `values` for the file of the author `target`, checked by `registry` as the host
/// checks them before it writes the file (`001-socle-du-moteur-et-reglages/230-reglages-decision-052-validation.md`, point 5): each
/// name (`@` refused, a setting known, a source the setting admits, no setting of the build, no
/// value of the author in a shipped game), each value by its kind and its bounds, then one
/// judgment of their sets together; each posed, in the order given. A refusal is the error the
/// host answers, code and message. The registry lent is given back as it was: nothing is posed in
/// it. The file for all the projects is refused where the host has no such source by
/// [`AuthorFile::of`](crate::commands::AuthorFile::of), which a caller asks first.
pub fn author_values_to_set(
    registry: &mut SettingsRegistry,
    target: AuthorTarget,
    values: &[NamedValue],
) -> Result<Vec<AuthorValue>, CommandError> {
    author_values(
        registry,
        target,
        values
            .iter()
            .map(|given| (given.name.as_str(), given.value.as_str())),
    )
}

/// The values a clear removes from a file of the author, and the settings the file held.
pub struct AuthorClear {
    /// Each setting named, its entry removed.
    pub values: Vec<AuthorValue>,
    /// Those the file held a value of: the only ones the answer speaks of (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`).
    pub held: Vec<SettingKey>,
}

/// The values a clear `args` removes from the file of the author `target`, as `registry` holds
/// it (`001-socle-du-moteur-et-reglages/230-reglages-decision-052-validation.md`, point 5): each name given (an unknown one
/// refused, as the host refuses it), and each value the file holds under the prefix or all of
/// them; and those the file held.
pub fn author_values_to_clear(
    registry: &SettingsRegistry,
    target: AuthorTarget,
    args: &NamesArgs,
) -> Result<AuthorClear, CommandError> {
    let snapshot = match target {
        AuthorTarget::Project => &registry.project,
        AuthorTarget::AllProjects => &registry.all_projects,
    };
    let keys = keys_in(
        registry,
        snapshot,
        &args.names,
        args.prefix.as_deref(),
        args.all,
    )?;
    let held = held_in(snapshot, &keys);
    let values = keys
        .into_iter()
        .map(|key| AuthorValue { key, value: None })
        .collect();
    Ok(AuthorClear { values, held })
}

/// The values `entries` for the file of `source` checked by the registry as `posed` says, in
/// their canonical form. A value of a file is checked as a dry run checks it
/// (`001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md`, points
/// 56 (b), 57 and 58): its kind, its bounds, the limits of the device, and the check of its set on
/// the structure the values would give together, an `auto` by the value its rule gives, each set
/// once, in the common context and in each context that holds a copy of it, so that a value the
/// session masks is not refused. A value for a platform that is not the one the program runs on is
/// checked alone, as its file reads it: its set is judged where the file is read.
fn checked_entries(
    registry: &mut SettingsRegistry,
    source: Source,
    entries: &mut [(SettingKey, EntryValue)],
    posed: Posed,
) -> Result<(), CommandError> {
    // A value of a profile has no place among the sources: checked alone, as its file reads it.
    let at = match posed {
        Posed::InProfile => None,
        Posed::InFile(platform) => registry.posed_in(source, platform),
    };
    registry
        .check_for_file(at, entries)
        .map_err(|(key, refusal)| refusal_error(registry, registry.name(key), &refusal))
}

/// The setting `name`, which a file of `source` may write: a common value, the source admits
/// it, the build does not fix it, and a shipped game writes no value of the author.
fn writable_key(
    registry: &SettingsRegistry,
    name: &str,
    source: Source,
) -> Result<SettingKey, CommandError> {
    if crate::address::addressed_name(name).is_some() {
        return Err(failure(
            t3dd_command::codes::INVALID_ARGUMENTS,
            format!(
                "{name}: a file of the author gives the common value; write the name without `@`"
            ),
        ));
    }
    let key = key_named(registry, name)?;
    let info = registry
        .info(key)
        .ok_or_else(|| refusal_error(registry, name, &registry.unknown(name)))?;
    let decl = info.decl;
    if let TakesEffect::Build { .. } = decl.takes_effect {
        return Err(refusal_error(registry, name, &Refusal::BuildTime));
    }
    if !decl.sources.contains(source) {
        return Err(refusal_error(
            registry,
            name,
            &Refusal::SourceNotAllowed {
                allowed: decl.sources,
            },
        ));
    }
    if crate::commands::answer::shipped(registry) && decl.writer == Writer::Author {
        return Err(refusal_error(registry, name, &Refusal::NotWritableByPlayer));
    }
    Ok(key)
}

/// The section of a file that holds `key`: `[select]` for a selector, `[values]` otherwise, by
/// the one rule of the files (`FileSection::of_value`).
fn section_of(registry: &SettingsRegistry, key: SettingKey) -> FileSection {
    FileSection::of_value(registry.decl_index(), key)
}

/// An edit of a file of the author.
fn edits(edits: Vec<FileEdit>, create: bool) -> FileChange {
    FileChange::Edit { edits, create }
}

/// Values written to a file of the author; made when it does not exist and `create`.
fn values(values: Vec<AuthorValue>, create: bool) -> FileChange {
    FileChange::Values { values, create }
}

/// The work `change` on the file of the project, as the registry holds it.
fn project_file(registry: &SettingsRegistry, change: FileChange) -> Result<FileWork, CommandError> {
    Ok(FileWork::of(
        FileLayer::Project,
        project_path(PROJECT_FILE)?,
        Some(&registry.project),
        change,
    ))
}

/// The work on the file for all the projects at `place`, as the registry holds it: values
/// written, the file made when absent. `place` comes from `all_projects_place`, asked before
/// anything is judged.
fn all_projects_file(
    registry: &SettingsRegistry,
    place: StoragePath,
    change: Vec<AuthorValue>,
) -> FileWork {
    FileWork::all_projects(registry, place, values(change, true))
}

/// The snapshot of the platform file `platform`, which must exist.
fn platform_snapshot(
    registry: &SettingsRegistry,
    platform: NameKey,
) -> Result<&SourceSnapshot, CommandError> {
    registry
        .platforms
        .iter()
        .find(|state| state.name == platform)
        .map(|state| &state.snapshot)
        .ok_or_else(|| {
            failure(
                codes::PLATFORM_UNKNOWN,
                format!(
                    "{platform}: no platform file of this name; setting.platform.list lists them"
                ),
            )
        })
}

/// The work `change` on the platform file `platform`, which must exist.
fn platform_file(
    registry: &SettingsRegistry,
    platform: NameKey,
    change: FileChange,
) -> Result<FileWork, CommandError> {
    Ok(FileWork::of(
        FileLayer::Platform(platform),
        platform_path(platform)?,
        Some(platform_snapshot(registry, platform)?),
        change,
    ))
}

/// The keys of `snapshot` that `names`, `prefix` or `all` name; an unknown name is refused.
fn keys_in(
    registry: &SettingsRegistry,
    snapshot: &SourceSnapshot,
    names: &[String],
    prefix: Option<&str>,
    all: bool,
) -> Result<Vec<SettingKey>, CommandError> {
    let mut keys = Vec::new();
    for name in names {
        keys.push(key_named(registry, name)?);
    }
    keys.extend(
        snapshot.values.iter().map(|(key, _)| *key).filter(|key| {
            all || prefix.is_some_and(|prefix| registry.name(*key).starts_with(prefix))
        }),
    );
    keys.sort_unstable();
    keys.dedup();
    Ok(keys)
}

/// The keys of `keys` that `snapshot` holds a value of: what a clear of its file removes, and
/// the only ones its answer speaks of (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`).
fn held_in(snapshot: &SourceSnapshot, keys: &[SettingKey]) -> Vec<SettingKey> {
    keys.iter()
        .copied()
        .filter(|key| snapshot.get(*key).is_some())
        .collect()
}

/// `setting.project.set`: a value of `settings/project.toml`, or the choice of a profile.
pub(crate) fn project_set(
    service: &mut SettingsService,
    args: &ProjectSetArgs,
) -> Result<AuthorWork, CommandError> {
    let target = AuthorTarget::Project;
    let change = author_values(
        service.registry_mut(),
        target,
        [(args.name.as_str(), args.value.as_str())],
    )?;
    let written = change.iter().map(|value| value.key).collect();
    let file = project_file(service.registry(), values(change, true))?;
    Ok(AuthorWork::new(service, vec![file]).writes(written, target.written_aim()))
}

/// `setting.project.clear`: values removed from `settings/project.toml`.
pub(crate) fn project_clear(
    service: &mut SettingsService,
    args: &NamesArgs,
) -> Result<AuthorWork, CommandError> {
    let target = AuthorTarget::Project;
    let registry = service.registry();
    let AuthorClear {
        values: change,
        held,
    } = author_values_to_clear(registry, target, args)?;
    let file = project_file(registry, values(change, true))?;
    Ok(AuthorWork::new(service, vec![file]).writes(held, target.cleared_aim()))
}

/// `setting.all_projects.set`: a value of the file for all the projects, or the choice of a
/// profile (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`, point 8). Where this host has no such
/// source, refused before the value is read.
pub(crate) fn all_projects_set(
    service: &mut SettingsService,
    args: &ProjectSetArgs,
) -> Result<AuthorWork, CommandError> {
    let target = AuthorTarget::AllProjects;
    let place = all_projects_place(service.registry())?;
    let change = author_values(
        service.registry_mut(),
        target,
        [(args.name.as_str(), args.value.as_str())],
    )?;
    let written = change.iter().map(|value| value.key).collect();
    let file = all_projects_file(service.registry(), place, change);
    Ok(AuthorWork::new(service, vec![file]).writes(written, target.written_aim()))
}

/// `setting.all_projects.clear`: values removed from the file for all the projects.
pub(crate) fn all_projects_clear(
    service: &mut SettingsService,
    args: &NamesArgs,
) -> Result<AuthorWork, CommandError> {
    let target = AuthorTarget::AllProjects;
    let registry = service.registry();
    let place = all_projects_place(registry)?;
    let AuthorClear {
        values: change,
        held,
    } = author_values_to_clear(registry, target, args)?;
    let file = all_projects_file(registry, place, change);
    Ok(AuthorWork::new(service, vec![file]).writes(held, target.cleared_aim()))
}

/// A limit of the device given as text: a number, never `auto`.
fn limit_value(
    registry: &SettingsRegistry,
    name: &str,
    text: Option<&str>,
) -> Result<Option<SettingValue>, CommandError> {
    let Some(text) = text else {
        return Ok(None);
    };
    match read_value(
        registry.decl_index(),
        registry.registry_settings(),
        name,
        text,
    )? {
        // Any number, an integer past 2⁵³ too: the limits compare exactly.
        EntryValue::Value(
            value @ (SettingValue::Float(_) | SettingValue::Signed(_) | SettingValue::Unsigned(_)),
        ) => Ok(Some(value)),
        _ => Err(failure(
            codes::WRONG_TYPE,
            format!("{name}: a limit is a number, never `auto`"),
        )),
    }
}

/// The two ends of the limit `limit` of `name`, refused when they cross.
fn limit_values(
    registry: &SettingsRegistry,
    name: &str,
    limit: &LimitArg,
) -> Result<(Option<SettingValue>, Option<SettingValue>), CommandError> {
    let min = limit_value(registry, name, limit.min.as_deref())?;
    let max = limit_value(registry, name, limit.max.as_deref())?;
    if let (Some(least), Some(greatest)) = (&min, &max)
        && least.compare_number(greatest) == Some(core::cmp::Ordering::Greater)
    {
        return Err(crossed_bounds(name, "a limit"));
    }
    Ok((min, max))
}

/// `setting.platform.set`: a value, or a limit of the device, of a platform file.
pub(crate) fn platform_set(
    service: &mut SettingsService,
    args: &PlatformSetArgs,
) -> Result<AuthorWork, CommandError> {
    let platform = name_key(&args.platform)?;
    let mut change = Vec::new();
    let mut written = Vec::new();
    if let Some(value) = &args.value {
        let (key, value) = checked_value(
            service.registry_mut(),
            &args.name,
            value,
            Source::Platform,
            Posed::InFile(Some(platform)),
        )?;
        let section = section_of(service.registry(), key);
        change.push(FileEdit::Set {
            section,
            key,
            value,
        });
        written.push(key);
    }
    let registry = service.registry();
    let mut limited = None;
    if let Some(limit) = &args.limit {
        // The checks of a value first: the source of a platform admits it, the build does
        // not fix it, the game is not shipped for a setting of the author.
        let key = writable_key(registry, &args.name, Source::Platform)?;
        let (min, max) = limit_values(registry, &args.name, limit)?;
        change.push(FileEdit::SetLimit { key, min, max });
        limited = Some((key, platform));
    }
    if change.is_empty() {
        return Err(failure(
            t3dd_command::codes::INVALID_ARGUMENTS,
            String::from("give a `value`, a `limit`, or both"),
        ));
    }
    let file = platform_file(registry, platform, edits(change, false))?;
    // Placed when the write ends: a platform whose conditions do not hold then fills no place.
    Ok(AuthorWork::new(service, vec![file])
        .writes(written, Aim::Platform(platform))
        .limiting(limited))
}

/// `setting.platform.clear`: values and limits removed from a platform file.
pub(crate) fn platform_clear(
    service: &mut SettingsService,
    args: &PlatformClearArgs,
) -> Result<AuthorWork, CommandError> {
    let registry = service.registry();
    let platform = name_key(&args.platform)?;
    let snapshot = platform_snapshot(registry, platform)?;
    let keys = keys_in(registry, snapshot, &args.names, None, args.all)?;
    let mut change: Vec<FileEdit> = keys
        .iter()
        .map(|key| FileEdit::Remove {
            section: section_of(registry, *key),
            key: *key,
        })
        .collect();
    let mut limits = Vec::new();
    for name in &args.limits {
        limits.push(key_named(registry, name)?);
    }
    if args.all {
        limits.extend(snapshot.limits.iter().map(|limit| limit.key));
    }
    limits.sort_unstable();
    limits.dedup();
    change.extend(limits.into_iter().map(|key| FileEdit::RemoveLimit { key }));
    let held = held_in(snapshot, &keys);
    let file = platform_file(registry, platform, edits(change, false))?;
    // Placed when the write ends: a platform whose conditions do not hold then fills no place.
    Ok(AuthorWork::new(service, vec![file]).writes(held, Aim::PlatformCleared(platform)))
}

/// A condition on a fact, as a call gives it: the fact must be known.
fn condition(registry: &SettingsRegistry, given: &ConditionArg) -> Result<FileEdit, CommandError> {
    let known = crate::fact::known_fact(&given.fact).is_some()
        || registry
            .derived_facts
            .iter()
            .any(|(name, _)| *name == given.fact);
    if !known {
        return Err(failure(
            codes::FACT_UNKNOWN,
            format!(
                "{}: no fact of this name; setting.fact.list lists them",
                given.fact
            ),
        ));
    }
    let test = match &given.equals {
        Some(text) => ConditionTest::Equals(fact_value(registry, &given.fact, text)?),
        None if given.min.is_some() || given.max.is_some() => {
            if let (Some(min), Some(max)) = (given.min, given.max)
                && min > max
            {
                return Err(crossed_bounds(&given.fact, "a condition"));
            }
            ConditionTest::Within {
                min: given.min,
                max: given.max,
            }
        }
        None => {
            return Err(failure(
                t3dd_command::codes::INVALID_ARGUMENTS,
                format!("{}: give `equals`, or `min` and `max`", given.fact),
            ));
        }
    };
    Ok(FileEdit::SetCondition {
        fact: Box::from(given.fact.as_str()),
        test,
    })
}

/// The value of the fact `fact` a condition gives as text, read as `--fact` reads it (one
/// reading of a fact): a boolean, a count, a real, `"14"` a text.
fn fact_value(
    registry: &SettingsRegistry,
    fact: &str,
    text: &str,
) -> Result<FactValue, CommandError> {
    let given = [FactArg {
        name: String::from(fact),
        value: String::from(text),
    }];
    let set = facts_of(registry, &given)?;
    Ok(set.get(fact).clone())
}

/// Whether every condition is on a fact that names a machine rather than describes it, as the
/// registry ranks the platforms (`known_fact`, which knows the families of facts).
fn by_name_only(conditions: &[ConditionArg]) -> bool {
    !conditions.is_empty()
        && conditions.iter().all(|given| {
            crate::fact::known_fact(&given.fact).is_some_and(|fact| fact.names_machine)
        })
}

/// The order of the platforms the project holds now: its `[platforms] order`.
fn current_order(registry: &SettingsRegistry) -> Vec<NameKey> {
    registry.project.platform_order.clone().unwrap_or_default()
}

/// `setting.platform.create`: a platform file made, its name put in the order of the project.
pub(crate) fn platform_create(
    service: &mut SettingsService,
    args: &PlatformCreateArgs,
) -> Result<AuthorWork, CommandError> {
    let registry = service.registry();
    let platform = name_key(&args.platform)?;
    if registry
        .platforms
        .iter()
        .any(|state| state.name == platform)
    {
        return Err(failure(
            codes::PLATFORM_EXISTS,
            format!(
                "{platform}: a platform file of this name exists; setting.platform.set writes it"
            ),
        ));
    }
    let conditions = args
        .conditions
        .iter()
        .map(|given| condition(registry, given))
        .collect::<Result<Vec<_>, _>>()?;
    let mut order = current_order(registry);
    order.retain(|held| *held != platform);
    let position = &args.position;
    let at = if position.first {
        0
    } else if let Some(before) = &position.before {
        let before = name_key(before)?;
        order
            .iter()
            .position(|held| *held == before)
            .ok_or_else(|| unlisted(before))?
    } else if let Some(after) = &position.after {
        let after = name_key(after)?;
        order
            .iter()
            .position(|held| *held == after)
            .ok_or_else(|| unlisted(after))?
            + 1
    } else {
        order.len()
    };
    order.insert(at, platform);
    let new = FileWork::of(
        FileLayer::Platform(platform),
        platform_path(platform)?,
        None,
        edits(conditions, true),
    );
    let project = project_file(registry, edits(vec![FileEdit::SetOrder { order }], true))?;
    let mut work = AuthorWork::new(service, vec![new, project]);
    if by_name_only(&args.conditions) {
        work = work.warn(codes::warnings::PLATFORM_MATCHES_BY_NAME_ONLY);
    }
    Ok(work)
}

/// The refusal of a platform the order does not list.
fn unlisted(platform: NameKey) -> CommandError {
    failure(
        codes::PLATFORM_UNKNOWN,
        format!("{platform}: not in the order of the platforms of the project"),
    )
}

/// `setting.platform.remove`: a platform file removed, its last version kept, its name taken
/// out of the order.
pub(crate) fn platform_remove(
    service: &mut SettingsService,
    args: &PlatformArgs,
) -> Result<AuthorWork, CommandError> {
    let registry = service.registry();
    let platform = name_key(&args.platform)?;
    let snapshot = platform_snapshot(registry, platform)?;
    let removed = FileWork::of(
        FileLayer::Platform(platform),
        platform_path(platform)?,
        Some(snapshot),
        FileChange::Remove,
    );
    let mut order = current_order(registry);
    order.retain(|held| *held != platform);
    let project = project_file(registry, edits(vec![FileEdit::SetOrder { order }], true))?;
    Ok(AuthorWork::new(service, vec![removed, project]))
}

/// `setting.platform.match.set`: conditions of a platform file.
pub(crate) fn match_set(
    service: &mut SettingsService,
    args: &MatchSetArgs,
) -> Result<AuthorWork, CommandError> {
    let registry = service.registry();
    let platform = name_key(&args.platform)?;
    let change = args
        .conditions
        .iter()
        .map(|given| condition(registry, given))
        .collect::<Result<Vec<_>, _>>()?;
    let file = platform_file(registry, platform, edits(change, false))?;
    let mut work = AuthorWork::new(service, vec![file]);
    if by_name_only(&args.conditions) {
        work = work.warn(codes::warnings::PLATFORM_MATCHES_BY_NAME_ONLY);
    }
    Ok(work)
}

/// `setting.platform.match.clear`: conditions removed; a file without any applies everywhere.
pub(crate) fn match_clear(
    service: &mut SettingsService,
    args: &MatchClearArgs,
) -> Result<AuthorWork, CommandError> {
    let registry = service.registry();
    let platform = name_key(&args.platform)?;
    let snapshot = platform_snapshot(registry, platform)?;
    let mut facts: Vec<Box<str>> = args
        .facts
        .iter()
        .map(|fact| Box::from(fact.as_str()))
        .collect();
    if args.all {
        facts.extend(
            snapshot
                .conditions
                .iter()
                .map(|condition| condition.fact.clone()),
        );
    }
    facts.sort();
    facts.dedup();
    let change = facts
        .into_iter()
        .map(|fact| FileEdit::RemoveCondition { fact })
        .collect();
    let file = platform_file(registry, platform, edits(change, false))?;
    Ok(AuthorWork::new(service, vec![file]))
}

/// `setting.platform.order.set`: the whole order of the platforms of the project.
pub(crate) fn order_set(
    service: &mut SettingsService,
    args: &OrderArgs,
) -> Result<AuthorWork, CommandError> {
    let registry = service.registry();
    let mut order = Vec::with_capacity(args.order.len());
    for name in &args.order {
        let platform = name_key(name)?;
        platform_snapshot(registry, platform)?;
        if order.contains(&platform) {
            return Err(failure(
                t3dd_command::codes::INVALID_ARGUMENTS,
                format!("{platform}: given twice in the order; each platform comes once"),
            ));
        }
        order.push(platform);
    }
    let missing: Vec<&str> = registry
        .platforms
        .iter()
        .filter(|state| !order.contains(&state.name))
        .map(|state| state.name.as_str())
        .collect();
    if !missing.is_empty() {
        return Err(failure(
            codes::PLATFORM_NOT_LISTED,
            format!(
                "{}: platform files the order does not list; give the whole order",
                missing.join(", ")
            ),
        ));
    }
    let file = project_file(registry, edits(vec![FileEdit::SetOrder { order }], true))?;
    Ok(AuthorWork::new(service, vec![file]))
}

/// A profile definition, and the file and layer that hold it: of every writing of the profile,
/// the first by `written_rank`, the one the reader keeps (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
/// `001-socle-du-moteur-et-reglages/226-reglages-decision-048-une-edition-ecrit-dans-la-table-que-le-fichie.md`).
pub(crate) fn profile_def(
    registry: &SettingsRegistry,
    selector: SettingKey,
    name: NameKey,
) -> Option<(&ProfileDef, FileLayer, &SourceSnapshot)> {
    writings(registry, selector, name)
        .min_by_key(|&(layer, snapshot, def)| written_rank(layer, file_path(snapshot), def.at))
        .map(|(layer, snapshot, def)| (def, layer, snapshot))
}

/// Every writing of the profile `name` of `selector`, file by file in the order of the sources,
/// each file's in the order it reads them.
fn writings(
    registry: &SettingsRegistry,
    selector: SettingKey,
    name: NameKey,
) -> impl Iterator<Item = (FileLayer, &SourceSnapshot, &ProfileDef)> {
    profile_sources(registry).flat_map(move |(layer, snapshot)| {
        snapshot
            .profiles
            .iter()
            .filter(move |def| def.selector == selector && def.name == name)
            .map(move |def| (layer, snapshot, def))
    })
}

/// The selector named by a call, which must be one, and the profile.
fn selector_named(
    registry: &SettingsRegistry,
    selector: &str,
    profile: &str,
) -> Result<(SettingKey, Selects, NameKey), CommandError> {
    let key = key_named(registry, selector)?;
    let selects = registry
        .info(key)
        .and_then(|info| info.decl.selects)
        .ok_or_else(|| {
            failure(
                codes::PROFILE_UNKNOWN,
                format!("{selector}: not a selector; setting.selector.list lists them"),
            )
        })?;
    Ok((key, selects, name_key(profile)?))
}

/// The file a new profile of the project goes to: the one given, or
/// `settings/profiles/<selector>.toml`; the snapshot the registry holds for it.
fn profile_file<'r>(
    registry: &'r SettingsRegistry,
    selector: &str,
    given: Option<&str>,
) -> Result<
    (
        FileLayer,
        t3dd_command::StoragePath,
        Option<&'r SourceSnapshot>,
    ),
    CommandError,
> {
    let path = match given {
        Some(text) => storage_path(text)?,
        None => project_path(&format!("{PROFILES_FOLDER}/{selector}{AUTHOR_EXTENSION}"))?,
    };
    if path.root == StorageRoot::Project && path.relative == PROJECT_FILE {
        return Ok((FileLayer::Project, path, Some(&registry.project)));
    }
    if !crate::commands::edit::is_project_profiles_file(&path) {
        return Err(failure(
            t3dd_command::codes::INVALID_ARGUMENTS,
            format!(
                "{path}: a profile of the project is written in `project:{PROFILES_FOLDER}/<name>{AUTHOR_EXTENSION}` or in `project:{PROJECT_FILE}`"
            ),
        ));
    }
    // Compared in place: no text is made for the path.
    let held = registry.profile_files.iter().find_map(|(layer, snapshot)| {
        (*layer == FileLayer::ProjectProfiles
            && snapshot
                .origin
                .as_ref()
                .is_some_and(|origin| crate::commands::files::names_path(&origin.path, &path)))
        .then_some(snapshot)
    });
    Ok((FileLayer::ProjectProfiles, path, held))
}

/// The lines of the plan of a write of a profile that name its tables (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
/// `001-socle-du-moteur-et-reglages/226-reglages-decision-048-une-edition-ecrit-dans-la-table-que-le-fichie.md`), as `used` says: the file and the line of each table, or the new table a write
/// makes, under the name of the group of its selector, in `file` or the default file of
/// profiles. None when the call is refused, by the checks of the call (a profile unknown, one
/// created that exists, one in use, a writing kept inline): its answer says why.
pub(crate) fn profile_table_lines(
    registry: &SettingsRegistry,
    (selector, profile): (&str, &str),
    (used, file): (ProfileTableUse, Option<&str>),
) -> Vec<String> {
    let Ok((key, _, name)) = selector_named(registry, selector, profile) else {
        return Vec::new();
    };
    let table = |def: &ProfileDef, snapshot: &SourceSnapshot| {
        editable_in_place(def).ok()?;
        crate::commands::files::path_of(snapshot).map(|path| {
            format!(
                "{path}, line {}: the table of the profile {}",
                def.at.line,
                name.as_str()
            )
        })
    };
    let new_in = match used {
        ProfileTableUse::Remove => {
            // Refused as the call refuses it: no table named.
            if removal_refused(registry, (key, name), (selector, profile)).is_err() {
                return Vec::new();
            }
            // Every writing of the project, as the removal finds them, in the order of the
            // rule: the kept one first.
            let mut writings: Vec<_> = project_writings(registry, key, name).collect();
            writings.sort_by_key(|&(layer, snapshot, def)| {
                written_rank(layer, file_path(snapshot), def.at)
            });
            return writings
                .into_iter()
                .filter_map(|(_, snapshot, def)| {
                    let path = crate::commands::files::path_of(snapshot)?;
                    Some(format!(
                        "{path}, line {}: the table of the profile {}",
                        def.at.line,
                        name.as_str()
                    ))
                })
                .collect();
        }
        ProfileTableUse::Create => {
            // Refused: it exists.
            if profile_def(registry, key, name).is_some() {
                return Vec::new();
            }
            file
        }
        ProfileTableUse::Set => match profile_def(registry, key, name) {
            // Refused: no such profile.
            None => return Vec::new(),
            Some((def, layer, snapshot)) if layer != FileLayer::EngineProfiles => {
                return table(def, snapshot).into_iter().collect();
            }
            // A profile of the engine, replaced in the project.
            Some(_) => file,
        },
        // Refused when unknown or of the engine, as the call refuses it.
        ProfileTableUse::Clear => {
            return editable_profile(registry, key, name, (selector, profile))
                .ok()
                .and_then(|(def, _, snapshot, _)| table(def, snapshot))
                .into_iter()
                .collect();
        }
    };
    let Ok((_, path, _)) = profile_file(registry, selector, new_in) else {
        return Vec::new();
    };
    let group = crate::file::new_profile_table_key(registry.decl_index(), key);
    vec![format!(
        "{path}: a new table [profiles.{group}.{}]",
        name.as_str()
    )]
}

/// Every writing of the profile `name` of `selector` in the files of the project, in the order
/// of `writings`: what a removal takes away, and what its dry run names.
fn project_writings(
    registry: &SettingsRegistry,
    selector: SettingKey,
    name: NameKey,
) -> impl Iterator<Item = (FileLayer, &SourceSnapshot, &ProfileDef)> {
    writings(registry, selector, name).filter(|(layer, _, _)| *layer != FileLayer::EngineProfiles)
}

/// The values of a profile given by a call, each checked as a file reads it, within the group
/// of its selector.
fn profile_values(
    service: &mut SettingsService,
    (selector, selects, profile): (SettingKey, Selects, NameKey),
    selector_name: &str,
    values: &[crate::commands::forms::NamedValue],
) -> Result<(Vec<FileEdit>, Vec<SettingKey>), CommandError> {
    let mut change = Vec::new();
    let mut keys = Vec::new();
    for given in values {
        let (key, value) = checked_value(
            service.registry_mut(),
            &given.name,
            &given.value,
            Source::Project,
            Posed::InProfile,
        )?;
        let registry = service.registry();
        crate::commands::admin_writes::admitted_in_a_profile(registry, key, &given.name)?;
        if matches!(selects, Selects::Group(_))
            && registry.info(key).and_then(|info| info.group_selector) != Some(selector)
        {
            return Err(failure(
                codes::PROFILE_OUTSIDE_GROUP,
                format!(
                    "{}: outside the group {selector_name} chooses; a profile sets only the settings of its group",
                    given.name
                ),
            ));
        }
        change.push(FileEdit::Set {
            section: FileSection::Profile {
                selector,
                name: profile,
            },
            key,
            value,
        });
        keys.push(key);
    }
    Ok((change, keys))
}

/// The names a call gives a profile as its parent and the free profiles it comes after.
fn links(
    extends: Option<&str>,
    after: Option<&[String]>,
    def: Option<&ProfileDef>,
) -> Result<(Option<NameKey>, Vec<NameKey>), CommandError> {
    let extends = match extends {
        Some("") => None,
        Some(parent) => Some(name_key(parent)?),
        None => def.and_then(|def| def.extends),
    };
    let after = match after {
        Some(after) => after
            .iter()
            .map(|name| name_key(name))
            .collect::<Result<_, _>>()?,
        None => def.map_or_else(Vec::new, |def| def.after.clone()),
    };
    Ok((extends, after))
}

/// The edits that write a profile: its links, then the values it keeps of `inherited` that the
/// call does not give, then those of the call; with the settings the call writes.
fn profile_edits(
    service: &mut SettingsService,
    named: (SettingKey, Selects, NameKey),
    (extends, after): (Option<NameKey>, Vec<NameKey>),
    args: &ProfileWriteArgs,
    inherited: Vec<(SettingKey, EntryValue)>,
) -> Result<(Vec<FileEdit>, Vec<SettingKey>), CommandError> {
    let (selector, _, profile) = named;
    let mut change = vec![FileEdit::SetProfileLinks {
        selector,
        name: profile,
        extends,
        after,
    }];
    let (values, keys) = profile_values(service, named, &args.selector, &args.values)?;
    change.extend(
        inherited
            .into_iter()
            .filter(|(key, _)| !keys.contains(key))
            .map(|(key, value)| FileEdit::Set {
                section: FileSection::Profile {
                    selector,
                    name: profile,
                },
                key,
                value,
            }),
    );
    change.extend(values);
    Ok((change, keys))
}

/// `setting.profile.create`: a profile written in its file, keeping the form of the file.
pub(crate) fn profile_create(
    service: &mut SettingsService,
    args: &ProfileWriteArgs,
) -> Result<AuthorWork, CommandError> {
    let registry = service.registry();
    let named = selector_named(registry, &args.selector, &args.profile)?;
    let (selector, _, profile) = named;
    if profile_def(registry, selector, profile).is_some() {
        return Err(failure(
            codes::PROFILE_EXISTS,
            format!(
                "{}: a profile {} of this selector exists; setting.profile.set writes it",
                args.selector, args.profile
            ),
        ));
    }
    let (extends, after) = links(args.extends.as_deref(), args.after.as_deref(), None)?;
    let (change, keys) = profile_edits(service, named, (extends, after), args, Vec::new())?;
    Ok(
        new_profile_work(service, &args.selector, args.file.as_deref(), change)?
            .writes(keys, Aim::Profile { selector, profile }),
    )
}

/// The work that writes `change`, a profile new to the project, to the file `given` names
/// (`profile_file`). A file the registry does not know by its text may be one it reads, written
/// another way: the job asks the storage, so that one file never becomes two sources.
fn new_profile_work(
    service: &SettingsService,
    selector: &str,
    given: Option<&str>,
    change: Vec<FileEdit>,
) -> Result<AuthorWork, CommandError> {
    let registry = service.registry();
    let (layer, path, held) = profile_file(registry, selector, given)?;
    let asked = held.is_none().then(|| path.clone());
    let file = FileWork::of(layer, path, held, edits(change, true));
    let work = AuthorWork::new(service, vec![file]);
    let Some(asked) = asked else {
        return Ok(work);
    };
    let project = (
        FileLayer::Project,
        project_path(PROJECT_FILE)?,
        &registry.project,
    );
    let profiles = registry
        .profile_files
        .iter()
        .filter(|(layer, _)| *layer == FileLayer::ProjectProfiles)
        .filter_map(|(layer, snapshot)| {
            Some((*layer, crate::commands::files::path_of(snapshot)?, snapshot))
        });
    let known = core::iter::once(project)
        .chain(profiles)
        .map(|(layer, path, held)| FileWork::of(layer, path, Some(held), FileChange::Reload))
        .collect();
    Ok(work.or_known(asked, known, None))
}

/// `setting.profile.set`: a profile that exists, changed; a profile shipped by the engine is
/// never changed: the project gets a profile of the same name, which replaces it.
pub(crate) fn profile_set(
    service: &mut SettingsService,
    args: &ProfileWriteArgs,
) -> Result<AuthorWork, CommandError> {
    let registry = service.registry();
    let named = selector_named(registry, &args.selector, &args.profile)?;
    let (selector, _, profile) = named;
    let (def, layer, snapshot) = profile_def(registry, selector, profile).ok_or_else(|| {
        crate::commands::observe::unknown_profile(args.selector.as_str(), args.profile.as_str())
    })?;
    let (extends, after) = links(args.extends.as_deref(), args.after.as_deref(), Some(def))?;
    let replaced = layer == FileLayer::EngineProfiles;
    let in_place = if replaced {
        None
    } else {
        editable_in_place(def)?;
        Some((layer, written_path(snapshot)?, snapshot.clone()))
    };
    // A profile of the engine is replaced whole: the profile of the project takes every value
    // of it first, then those of the call.
    let inherited: Vec<(SettingKey, EntryValue)> = if replaced {
        def.values
            .iter()
            .map(|entry| (entry.key, entry.value.clone()))
            .collect()
    } else {
        Vec::new()
    };
    let (change, keys) = profile_edits(service, named, (extends, after), args, inherited)?;
    let work = match in_place {
        Some((layer, path, held)) => {
            let file = FileWork::of(layer, path, Some(&held), edits(change, true));
            AuthorWork::new(service, vec![file])
        }
        None => new_profile_work(service, &args.selector, args.file.as_deref(), change)?
            .warn(codes::warnings::PROFILE_REPLACED),
    };
    Ok(work.writes(keys, Aim::Profile { selector, profile }))
}

/// The refusal of bounds given crossed, a limit or a condition alike: an argument that holds on
/// no value.
fn crossed_bounds(name: &str, what: &str) -> CommandError {
    failure(
        t3dd_command::codes::INVALID_ARGUMENTS,
        format!("{name}: {what} whose least value passes its greatest holds on no value"),
    )
}

/// The file of the project that holds the profile `profile` of `selector`; a profile of the
/// engine is never edited.
fn editable_profile<'r>(
    registry: &'r SettingsRegistry,
    selector: SettingKey,
    profile: NameKey,
    names: (&str, &str),
) -> Result<
    (
        &'r ProfileDef,
        FileLayer,
        &'r SourceSnapshot,
        t3dd_command::StoragePath,
    ),
    CommandError,
> {
    let (def, layer, snapshot) = profile_def(registry, selector, profile)
        .filter(|(_, layer, _)| *layer != FileLayer::EngineProfiles)
        .ok_or_else(|| crate::commands::observe::unknown_profile(names.0, names.1))?;
    Ok((def, layer, snapshot, written_path(snapshot)?))
}

/// The path of a file of the author the registry holds. One it read always has its path: a
/// snapshot without one is a fault of the registry, said as such, never as a profile unknown.
fn written_path(snapshot: &SourceSnapshot) -> Result<t3dd_command::StoragePath, CommandError> {
    crate::commands::files::path_of(snapshot).ok_or_else(|| {
        failure(
            t3dd_command::codes::INTERNAL,
            String::from("a file of profiles the registry holds has no path"),
        )
    })
}

/// Refuses an edit of a profile whose writing the reader keeps is written inline: it reads, but
/// an edit keeps a table. The call and its dry run refuse it alike, before any file is read
/// (`001-socle-du-moteur-et-reglages/226-reglages-decision-048-une-edition-ecrit-dans-la-table-que-le-fichie.md`).
fn editable_in_place(def: &ProfileDef) -> Result<(), CommandError> {
    match &def.inline {
        Some(inline) => Err(crate::commands::answer::settings_file_error(
            &crate::file::written_inline(&inline.section, &inline.part),
        )),
        None => Ok(()),
    }
}

/// `setting.profile.clear`: values removed from a profile of the project.
pub(crate) fn profile_clear(
    service: &mut SettingsService,
    args: &ProfileClearArgs,
) -> Result<AuthorWork, CommandError> {
    let registry = service.registry();
    let (selector, _, profile) = selector_named(registry, &args.selector, &args.profile)?;
    let (def, layer, snapshot, path) =
        editable_profile(registry, selector, profile, (&args.selector, &args.profile))?;
    editable_in_place(def)?;
    let mut keys = Vec::new();
    for name in &args.names {
        keys.push(key_named(registry, name)?);
    }
    if args.all {
        keys.extend(def.values.iter().map(|entry| entry.key));
    }
    keys.sort_unstable();
    keys.dedup();
    let change = keys
        .iter()
        .map(|key| FileEdit::Remove {
            section: FileSection::Profile {
                selector,
                name: profile,
            },
            key: *key,
        })
        .collect();
    let file = FileWork::of(layer, path, Some(snapshot), edits(change, false));
    Ok(AuthorWork::new(service, vec![file]).writes(keys, Aim::Unplaced))
}

/// Who uses the profile `profile` of `selector`: the sources that choose it, the profiles that
/// extend it.
fn users_of(registry: &SettingsRegistry, selector: SettingKey, profile: NameKey) -> Vec<String> {
    let mut users = Vec::new();
    // Looked up, never interned at S2: a name no table holds is chosen by no value.
    let chosen = find_name(profile.as_str()).map(SettingValue::Name);
    let chooses = |entry: Option<&crate::source::SourceEntry>| {
        entry.is_some_and(|entry| matches!(&entry.value, EntryValue::Value(value) if Some(value) == chosen.as_ref()))
    };
    if chooses(
        registry
            .session
            .get(selector.index())
            .and_then(Option::as_ref),
    ) {
        users.push(String::from("the session"));
    }
    if chooses(registry.user.get(selector.index()).and_then(Option::as_ref)) {
        users.push(String::from("the file of the user"));
    }
    if chooses(registry.project.get(selector)) {
        users.push(String::from(PROJECT_FILE));
    }
    // The file for all the projects chooses it too, for every project of the person.
    if chooses(registry.all_projects.get(selector)) {
        users.push(registry.all_projects.origin.as_ref().map_or_else(
            || String::from(Source::AllProjects.as_str()),
            |origin| String::from(&*origin.path),
        ));
    }
    for platform in &registry.platforms {
        if chooses(platform.snapshot.get(selector)) {
            users.push(format!("the platform {}", platform.name));
        }
    }
    for context in registry.tracks.iter().chain(&registry.users) {
        let own = context.own.get(selector);
        let session = context
            .session
            .binary_search_by_key(&selector, |(key, _)| *key)
            .ok()
            .and_then(|at| context.session.get(at))
            .map(|(_, entry)| entry);
        if chooses(own) || chooses(session) {
            users.push(crate::commands::answer::target_text(Some(context.target())));
        }
    }
    let defs = profile_sources(registry).flat_map(|(_, file)| &file.profiles);
    // Only a writing the reader keeps uses it: one it sets aside (`setting.profile_exists`)
    // extends nothing.
    let kept = |def: &ProfileDef| {
        profile_def(registry, def.selector, def.name)
            .is_some_and(|(held, _, _)| core::ptr::eq(held, def))
    };
    for def in defs.filter(|def| def.selector == selector) {
        let extends = def.extends == Some(profile);
        let after = def.after.contains(&profile);
        if !(extends || after) || !kept(def) {
            continue;
        }
        if extends {
            users.push(format!("the profile {} extends it", def.name));
        }
        if after {
            users.push(format!("the profile {} comes after it", def.name));
        }
    }
    users
}

/// The refusal of the removal of the profile `profile` of `selector`, which the call and its
/// dry run share: unknown, of the engine (never removed), or in use by a source that chooses
/// it or a profile that extends it.
fn removal_refused(
    registry: &SettingsRegistry,
    (selector, profile): (SettingKey, NameKey),
    names: (&str, &str),
) -> Result<(), CommandError> {
    editable_profile(registry, selector, profile, names)?;
    let users = users_of(registry, selector, profile);
    if users.is_empty() {
        return Ok(());
    }
    Err(failure(
        codes::PROFILE_IN_USE,
        format!("{} {}: in use by {}", names.0, names.1, users.join(", ")),
    ))
}

/// `setting.profile.remove`: a profile removed from its file; refused while a source chooses it
/// or a profile extends it.
pub(crate) fn profile_remove(
    service: &mut SettingsService,
    args: &ProfileArgs,
) -> Result<AuthorWork, CommandError> {
    let registry = service.registry();
    let (selector, _, profile) = selector_named(registry, &args.selector, &args.profile)?;
    removal_refused(
        registry,
        (selector, profile),
        (&args.selector, &args.profile),
    )?;
    // From every file of the project that writes it: a writing left would be read as the
    // profile removed.
    let mut files: Vec<FileWork> = Vec::new();
    let mut last: Option<&SourceSnapshot> = None;
    for (layer, snapshot, _) in project_writings(registry, selector, profile) {
        // One change per file, whatever the count of its writings.
        if last.is_some_and(|last| core::ptr::eq(last, snapshot)) {
            continue;
        }
        last = Some(snapshot);
        let path = written_path(snapshot)?;
        let change = vec![FileEdit::RemoveProfile {
            selector,
            name: profile,
        }];
        files.push(FileWork::of(
            layer,
            path,
            Some(snapshot),
            edits(change, false),
        ));
    }
    Ok(AuthorWork::new(service, files))
}

/// `setting.save {to: project|platform|all_projects}`: values of the session moved to a file of
/// the author, or to the file for all the projects. Where this host has no such source, refused
/// before anything is judged: the values stay in the session.
pub(crate) fn save_to_file(
    service: &mut SettingsService,
    args: &SaveArgs,
) -> Result<AuthorWork, CommandError> {
    // `setting.save {to: user}` poses at S2 (`player.rs`), never here.
    if args.to == SaveTarget::User {
        return Err(crate::commands::session::internal());
    }
    let source = args.to.source();
    let all_projects = match args.to {
        SaveTarget::AllProjects => Some(all_projects_place(service.registry())?),
        _ => None,
    };
    let keys = session_keys(service.registry(), args)?;
    let mut entries = Vec::with_capacity(keys.len());
    let mut moved = Vec::with_capacity(keys.len());
    for key in &keys {
        let registry = service.registry();
        let Some(entry) = registry.session.get(key.index()).and_then(Option::as_ref) else {
            continue;
        };
        let held = entry.value.clone();
        // The setting the file may hold: its source, a build that does not fix it, a game that
        // is not shipped for a setting of the author; its value is checked by `checked_entries`.
        writable_key(registry, registry.name(*key), source)?;
        // The value written is kept to compare at the pose only when it leaves the session.
        if !args.keep_in_session {
            moved.push((*key, held.clone()));
        }
        entries.push((*key, held));
    }
    // The platform named, for a platform file: the settings named and what they admit are said
    // before the platform name, and a name it cannot be is refused before any value is judged
    // (`001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md`,
    // point 58 (e)).
    let platform = match args.to {
        SaveTarget::Platform => {
            let platform = args.platform.as_deref().ok_or_else(|| {
                failure(
                    t3dd_command::codes::INVALID_ARGUMENTS,
                    String::from("`to: platform` names its `platform`"),
                )
            })?;
            Some(name_key(platform)?)
        }
        _ => None,
    };
    let posed = Posed::InFile(platform);
    // The values written are those the session holds: in force, judged when the session took
    // them. While the session holds them, the check of their sets before the file finds them
    // masked and adds nothing; what the session gives up after the save is judged by the series
    // that removes it
    // (`001-socle-du-moteur-et-reglages/195-reglages-decision-019-3-les-defauts-ou-un-fait.md`,
    // point 57 (e)). Each set is judged once, whatever the count of its settings saved (point 57
    // (b)).
    checked_entries(service.registry_mut(), source, &mut entries, posed)?;
    let registry = service.registry();
    let change: Vec<AuthorValue> = entries
        .into_iter()
        .map(|(key, value)| AuthorValue {
            key,
            value: Some(value),
        })
        .collect();
    let file = match (platform, all_projects) {
        (Some(platform), _) => platform_file(registry, platform, values(change, false))?,
        (None, Some(place)) => all_projects_file(registry, place, change),
        (None, None) => project_file(registry, values(change, true))?,
    };
    let aim = match platform {
        Some(platform) => Aim::Platform(platform),
        None => registry
            .posed_in(source, None)
            .map_or(Aim::Unplaced, Aim::Direct),
    };
    Ok(AuthorWork::new(service, vec![file])
        .writes(keys, aim)
        .saving_session(moved))
}

#[cfg(test)]
mod tests {
    use t3dd_base::HostKind;
    use t3dd_reflect::Reflect;

    use super::limit_values;
    use crate::commands::forms::LimitArg;
    use crate::test_support::frozen_sets;
    use crate::{SettingValue, Settings};

    /// A number that takes every integer of 64 bits.
    #[derive(Clone, Debug, PartialEq, Settings, Reflect)]
    #[reflect(name = "wide.settings", version = 1, default)]
    #[settings(domain = "wide", group = none)]
    struct WideSettings {
        /// The number.
        #[reflect(range(0..=18_446_744_073_709_551_615), unit = "none")]
        #[setting(default = 1, machine = none, origin = "reasoning: a test",
                  sources = "project, platform", writer = author)]
        size: u64,
    }

    /// Past 2⁵³ the two ends are compared exactly. Fault seen failing: read as floats, such an
    /// end had no value, and was refused as no number.
    #[test]
    fn the_ends_of_a_limit_past_the_exact_floats_are_compared_exactly() {
        let registry = frozen_sets(HostKind::Game, &[("wide", WideSettings::DECL)]);
        let limit = |min: u64, max: u64| LimitArg {
            min: Some(min.to_string()),
            max: Some(max.to_string()),
        };
        let (low, high) = ((1_u64 << 53) + 1, (1_u64 << 53) + 2);
        assert_eq!(
            limit_values(&registry, "wide.size", &limit(low, high)),
            Ok((
                Some(SettingValue::Unsigned(low)),
                Some(SettingValue::Unsigned(high))
            ))
        );
        assert!(limit_values(&registry, "wide.size", &limit(high, low)).is_err());
    }

    /// Every integer of 64 bits comes back exactly from a file of the player, written by the
    /// engine or as a number by hand.
    #[test]
    fn an_integer_past_the_exact_floats_comes_back_from_a_file_of_the_player() {
        use crate::file::{FileLimits, KeptEntries, write_player_file};
        use crate::source::{EntryValue, FileLayer, FileOrigin, SourceEntry, SourceSnapshot};

        let registry = frozen_sets(HostKind::Game, &[("wide", WideSettings::DECL)]);
        let index = registry.decl_index();
        let key = crate::test_support::setting_key(index, "wide.size");
        let edge = 1_u64 << 53;
        for value in [edge - 1, edge, edge + 1, i64::MAX.unsigned_abs(), u64::MAX] {
            let origin = || FileOrigin {
                layer: FileLayer::Project,
                path: Box::from("project:settings.json"),
                content: t3dd_collections::ContentHash::of(b""),
            };
            let read = |text: &str| {
                let (file, _) = crate::file::parse_player_file(
                    text,
                    origin(),
                    index,
                    registry.registry_settings(),
                    &FileLimits::default(),
                );
                assert!(file.errors.is_empty(), "{text}: {:?}", file.errors);
                file.values
                    .into_iter()
                    .map(|entry| entry.value)
                    .collect::<Vec<_>>()
            };
            let held = vec![EntryValue::Value(SettingValue::Unsigned(value))];
            let snapshot = SourceSnapshot {
                values: vec![(
                    key,
                    SourceEntry {
                        value: held[0].clone(),
                        origin: crate::source::ValueOrigin::Code,
                    },
                )],
                ..SourceSnapshot::default()
            };
            let mut text = String::new();
            let written =
                write_player_file(index, &snapshot, &KeptEntries::default(), "", &mut text);
            assert!(written.is_ok(), "{written:?}");
            assert_eq!(read(&text), held, "{text}");
            let by_hand =
                format!("{{\"format\":\"t3dd.settings.v1\",\"values\":{{\"wide.size\":{value}}}}}");
            assert_eq!(read(&by_hand), held, "{by_hand}");
        }
    }
}
