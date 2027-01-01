//! The check of the gate for a write marked `admin` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md` §3.8, §9;
//! `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/006-commandes-securite.md` §3.9.2, §9.1): a command whose arguments name a setting marked
//! `admin` (by its name, a former name, its address cut; or a prefix or `all` that covers one),
//! or a fact the derived default of such a setting reads, writes it only with the scope `admin`
//! of its caller; without it, the call always waits for a person who confirms it at the
//! moment, even when its class is granted. No setting and no other scope lifts that wait.
//!
//! The check runs on the thread of the caller, at the gate, once the arguments are read: a
//! lookup in the frozen index, or a pass over the short lists the catalogue made at its
//! freeze. It takes no lock, reads no disk and allocates nothing.

use t3dd_command::{CommandError, Effect, Grants, Registry, StoragePath};

use crate::codes;
use crate::commands::answer::{catalog, failure};
use crate::commands::catalog::SettingsCatalog;
use crate::commands::forms::{
    FactArg, FactClearArgs, FactSimulateArgs, ImportArgs, ImportTarget, NamedValue, NamesArgs,
    PlatformClearArgs, PlatformSetArgs, ProjectSetArgs, RefusedEntry, SaveArgs, SetArgs,
};
use crate::index::{Lookup, SettingKey};
use crate::registry::{SettingsRegistry, sorted_get};
use crate::source::{FileLimit, PreparedSource, SourceSnapshot};

/// What the arguments of a write name, which a setting marked `admin` may be among.
#[derive(Clone, Copy)]
pub(crate) enum MarkedTargets<'a> {
    /// One setting, by its name, with its address when it has one.
    Name(&'a str),
    /// Settings by name, every setting under a prefix, or every setting.
    Names {
        /// The names given.
        names: &'a [String],
        /// The prefix given.
        prefix: Option<&'a str>,
        /// Every setting.
        all: bool,
    },
    /// Values given by name.
    Values(&'a [NamedValue]),
    /// The values and the limits a platform file loses.
    PlatformClear(&'a PlatformClearArgs),
    /// Facts given in place of the machine's.
    Facts(&'a [FactArg]),
    /// Facts given back to the machine, by name; every simulated fact when none is named.
    FactNames(&'a [String]),
}

impl MarkedTargets<'_> {
    /// Whether the call touches a setting marked `admin` of `catalog`.
    pub(crate) fn touch_a_marked_setting(&self, catalog: &SettingsCatalog) -> bool {
        let marked = |name: &String| catalog.marked_name(name).is_some();
        match *self {
            Self::Name(name) => catalog.marked_name(name).is_some(),
            Self::Names { names, prefix, all } => {
                all || names.iter().any(marked)
                    || prefix.is_some_and(|prefix| under(catalog, prefix))
            }
            Self::Values(values) => values.iter().any(|value| marked(&value.name)),
            Self::PlatformClear(args) => {
                args.all || args.names.iter().chain(&args.limits).any(marked)
            }
            Self::Facts(facts) => facts
                .iter()
                .any(|fact| catalog.moves_a_marked_setting(&fact.name)),
            Self::FactNames([]) => catalog.marked_read_anything(),
            Self::FactNames(names) => names
                .iter()
                .any(|name| catalog.moves_a_marked_setting(name)),
        }
    }

    /// What the plan of the call names for a person: the settings marked `admin` it touches,
    /// by their names (for a fact, those whose derived default reads it). Made when a call is
    /// parked for a person or planned, never at the check.
    pub(crate) fn covered<'s>(&'s self, catalog: &'s SettingsCatalog) -> Vec<&'s str> {
        match *self {
            Self::Name(name) => catalog.marked_name(name).into_iter().collect(),
            Self::Names { names, prefix, all } => named(catalog, names.iter(), prefix, all),
            Self::Values(values) => values
                .iter()
                .filter_map(|value| catalog.marked_name(&value.name))
                .collect(),
            Self::PlatformClear(args) => named(
                catalog,
                args.names.iter().chain(&args.limits),
                None,
                args.all,
            ),
            Self::Facts(facts) => {
                reading(catalog, facts.iter().map(|fact| Some(fact.name.as_str())))
            }
            Self::FactNames([]) => reading(catalog, [None]),
            Self::FactNames(names) => {
                reading(catalog, names.iter().map(|name| Some(name.as_str())))
            }
        }
    }
}

/// The settings marked `admin` that `names` name, that lie under `prefix`, or all of them for
/// `all`: each once, in the order of the index. Each name is looked up once.
fn named<'s>(
    catalog: &'s SettingsCatalog,
    names: impl Iterator<Item = &'s String>,
    prefix: Option<&'s str>,
    all: bool,
) -> Vec<&'s str> {
    let given: Vec<&str> = names.filter_map(|name| catalog.marked_name(name)).collect();
    catalog
        .marked_names()
        .filter(|marked| {
            all || prefix.is_some_and(|prefix| marked.starts_with(prefix)) || given.contains(marked)
        })
        .collect()
}

/// The settings marked `admin` whose derived default reads one of `facts` (anything, for
/// `None`), each once.
fn reading<'s>(
    catalog: &'s SettingsCatalog,
    facts: impl IntoIterator<Item = Option<&'s str>>,
) -> Vec<&'s str> {
    let mut covered: Vec<&str> = facts
        .into_iter()
        .flat_map(|fact| catalog.marked_reading(fact))
        .collect();
    covered.sort_unstable();
    covered.dedup();
    covered
}

/// Whether a setting marked `admin` of `catalog` has its name under `prefix`.
fn under(catalog: &SettingsCatalog, prefix: &str) -> bool {
    catalog.marked_names().any(|name| name.starts_with(prefix))
}

/// The check of a write that may be marked: the class `effect` of the command for `grants`
/// first (granted, under confirmation, or refused), then, for a caller without `admin`, a
/// person for a write marked `admin`. `Ok(true)` when a person must confirm. A caller with
/// `admin` is answered by its class alone: the catalogue is not looked up for it. Without a
/// catalogue published, the check refuses a caller without `admin`: it never lets pass what
/// it cannot read.
pub(crate) fn admin_writes_check(
    commands: &Registry,
    effect: Effect,
    targets: MarkedTargets<'_>,
    grants: Grants,
) -> Result<bool, CommandError> {
    let confirm = class_admits(effect, grants)?;
    if grants.admin() {
        return Ok(confirm);
    }
    let catalog = catalog(commands)?;
    Ok(confirm || targets.touch_a_marked_setting(catalog))
}

// ----- the checks the commands declare (`checked_by`) -------------------------------------

/// `setting.set`: one setting, by name, in the session.
pub(crate) fn session_set_check(
    commands: &Registry,
    args: &SetArgs,
    grants: Grants,
) -> Result<bool, CommandError> {
    named_check(commands, Effect::Control, &args.name, grants)
}

/// A write of the one setting `name` with `effect`: what `admin_writes_check` says of it.
fn named_check(
    commands: &Registry,
    effect: Effect,
    name: &str,
    grants: Grants,
) -> Result<bool, CommandError> {
    admin_writes_check(commands, effect, MarkedTargets::Name(name), grants)
}

/// `setting.user.set`: one setting, by name, in the player's file.
pub(crate) fn user_set_check(
    commands: &Registry,
    args: &SetArgs,
    grants: Grants,
) -> Result<bool, CommandError> {
    named_check(commands, Effect::Persist, &args.name, grants)
}

/// `setting.clear`: settings of the session, by name, prefix or all.
pub(crate) fn session_clear_check(
    commands: &Registry,
    args: &NamesArgs,
    grants: Grants,
) -> Result<bool, CommandError> {
    admin_writes_check(commands, Effect::Control, names(args), grants)
}

/// `setting.user.clear`, `setting.project.clear` and `setting.all_projects.clear`: entries of a
/// file, by name, prefix or all.
pub(crate) fn file_clear_check(
    commands: &Registry,
    args: &NamesArgs,
    grants: Grants,
) -> Result<bool, CommandError> {
    admin_writes_check(commands, Effect::Persist, names(args), grants)
}

/// `setting.save`: values of the session moved to a file, by name, prefix or all.
pub(crate) fn save_check(
    commands: &Registry,
    args: &SaveArgs,
    grants: Grants,
) -> Result<bool, CommandError> {
    admin_writes_check(commands, Effect::Persist, saved(args), grants)
}

/// The names, the prefix and `all` of `setting.save`.
pub(crate) fn saved(args: &SaveArgs) -> MarkedTargets<'_> {
    listed_targets(&args.names, args.prefix.as_deref(), args.all)
}

/// `setting.import`: the values it gives and the names it clears, in the session or in the
/// player's file (the class of a write of a file then); a file it names is read by a job.
pub(crate) fn import_check(
    commands: &Registry,
    args: &ImportArgs,
    grants: Grants,
) -> Result<bool, CommandError> {
    let effect = match args.to {
        ImportTarget::Session => Effect::Control,
        ImportTarget::User => Effect::Persist,
    };
    let posed = admin_writes_check(
        commands,
        effect,
        MarkedTargets::Values(&args.values),
        grants,
    )?;
    let cleared = listed_targets(&args.clear, None, false);
    Ok(posed | admin_writes_check(commands, effect, cleared, grants)?)
}

/// `setting.project.set` and `setting.all_projects.set`: one setting, or a selector, in the file
/// of the project or in the file for all the projects.
pub(crate) fn project_set_check(
    commands: &Registry,
    args: &ProjectSetArgs,
    grants: Grants,
) -> Result<bool, CommandError> {
    named_check(commands, Effect::Persist, &args.name, grants)
}

/// `setting.platform.set`: a value or a limit of one setting in a platform file.
pub(crate) fn platform_set_check(
    commands: &Registry,
    args: &PlatformSetArgs,
    grants: Grants,
) -> Result<bool, CommandError> {
    named_check(commands, Effect::Persist, &args.name, grants)
}

/// `setting.platform.clear`: values and limits of a platform file.
pub(crate) fn platform_clear_check(
    commands: &Registry,
    args: &PlatformClearArgs,
    grants: Grants,
) -> Result<bool, CommandError> {
    let targets = MarkedTargets::PlatformClear(args);
    admin_writes_check(commands, Effect::Persist, targets, grants)
}

/// `setting.fact.simulate`: facts in place of the machine's.
///
/// # Errors
///
/// The refusal of the marks the caller must confirm.
pub fn fact_simulate_check(
    commands: &Registry,
    args: &FactSimulateArgs,
    grants: Grants,
) -> Result<bool, CommandError> {
    let targets = MarkedTargets::Facts(&args.facts);
    let given = admin_writes_check(commands, Effect::Control, targets, grants)?;
    // No name there gives no fact back: the targets read it as every fact.
    if args.clear.is_empty() {
        return Ok(given);
    }
    let back = MarkedTargets::FactNames(&args.clear);
    Ok(given | admin_writes_check(commands, Effect::Control, back, grants)?)
}

/// `setting.fact.clear`: facts given back to the machine.
///
/// # Errors
///
/// The refusal of the marks the caller must confirm.
pub fn fact_clear_check(
    commands: &Registry,
    args: &FactClearArgs,
    grants: Grants,
) -> Result<bool, CommandError> {
    let targets = MarkedTargets::FactNames(&args.names);
    admin_writes_check(commands, Effect::Control, targets, grants)
}

/// The settings `names`, those under `prefix`, or `all`.
fn listed_targets<'a>(
    names: &'a [String],
    prefix: Option<&'a str>,
    all: bool,
) -> MarkedTargets<'a> {
    MarkedTargets::Names { names, prefix, all }
}

/// The names, the prefix and `all` of `args`.
pub(crate) fn names(args: &NamesArgs) -> MarkedTargets<'_> {
    listed_targets(&args.names, args.prefix.as_deref(), args.all)
}

/// Refuses a value a command would write in a profile for a setting kept out of the profiles
/// (`SettingsRegistry::kept_out_of_profiles`), `name` as the call gives it: for every caller,
/// one with the scope `admin` too; it is no confirmation, nothing is written.
pub(crate) fn admitted_in_a_profile(
    registry: &SettingsRegistry,
    key: SettingKey,
    name: &str,
) -> Result<(), CommandError> {
    if !registry.kept_out_of_profiles(key) {
        return Ok(());
    }
    Err(failure(
        codes::PROFILE_ADMIN_SETTING,
        format!(
            "{name}: marked admin, it takes no value from a profile; write it in the player's file, the session, with --set or by a command"
        ),
    ))
}

/// The refusal of the plan of a command that writes `values` in a profile: the first value
/// whose setting is kept out of the profiles, as the call itself refuses it. A name that is
/// no setting is the call's to refuse.
pub(crate) fn values_admitted_in_a_profile(
    registry: &SettingsRegistry,
    values: &[NamedValue],
) -> Result<(), CommandError> {
    for given in values {
        if let Lookup::Found { key, .. } = registry.decl_index().lookup(&given.name) {
            admitted_in_a_profile(registry, key, &given.name)?;
        }
    }
    Ok(())
}

/// Puts back, in a file read for a caller without the scope `admin`, what the registry held of each
/// setting marked `admin` (`held`): an entry that would pose, change or remove its value or its
/// limit does not apply, and is said refused. The settings `written` by the call itself pass: a
/// person confirmed them. Gives the settings refused.
pub(crate) fn keep_marked_values(
    catalog: &SettingsCatalog,
    source: &mut PreparedSource,
    held: &SourceSnapshot,
    written: &[SettingKey],
    refused: &mut Vec<RefusedEntry>,
) -> Vec<SettingKey> {
    let mut kept = Vec::new();
    for key in catalog
        .marked_keys()
        .iter()
        .copied()
        .filter(|key| !written.contains(key))
    {
        let values = &mut source.snapshot.values;
        let former = held.get(key);
        let value_kept =
            sorted_get(values, key).map(|entry| &entry.value) != former.map(|entry| &entry.value);
        if value_kept {
            let at = values.partition_point(|(other, _)| *other < key);
            values.retain(|(other, _)| *other != key);
            if let Some(former) = former {
                values.insert(at, (key, former.clone()));
            }
            source.changed.retain(|changed| *changed != key);
        }
        let limits = &mut source.snapshot.limits;
        let bounds = |limits: &[FileLimit]| {
            limits
                .iter()
                .find(|limit| limit.key == key)
                .map(|limit| (limit.min.clone(), limit.max.clone()))
        };
        let limit_kept = bounds(limits) != bounds(&held.limits);
        if limit_kept {
            let at = limits.partition_point(|limit| limit.key < key);
            limits.retain(|limit| limit.key != key);
            if let Some(former) = held.limits.iter().find(|limit| limit.key == key) {
                limits.insert(at, former.clone());
            }
        }
        if value_kept || limit_kept {
            refused.push(marked_refused(catalog, key));
            kept.push(key);
        }
    }
    kept
}

/// The refusal of the entry a file holds for the setting `key`, marked `admin`.
pub(crate) fn marked_refused(catalog: &SettingsCatalog, key: SettingKey) -> RefusedEntry {
    let name = catalog.index().name(key);
    RefusedEntry {
        name: String::from(name),
        code: t3dd_command::codes::PERMISSION_DENIED.to_string(),
        message: format!(
            "{name} needs the scope admin: its value stays as it was; write it by its name (setting.set, setting.user.set, setting.project.set), which a person confirms"
        ),
    }
}

/// The refusal of the removal of a file that gives a setting marked `admin`, asked without the
/// scope `admin`; none when it gives none.
pub(crate) fn marked_file_kept(
    catalog: &SettingsCatalog,
    path: &StoragePath,
    held: &SourceSnapshot,
) -> Option<CommandError> {
    let key = held
        .values
        .first()
        .map(|(key, _)| *key)
        .or_else(|| held.limits.first().map(|limit| limit.key))?;
    Some(failure(
        t3dd_command::codes::PERMISSION_DENIED,
        format!(
            "{path} gives {}, which needs the scope admin: clear it by its name first, which a person confirms",
            catalog.index().name(key)
        ),
    ))
}

/// Whether `grants` hold the class `effect`: `Ok(false)` granted, `Ok(true)` under
/// confirmation, refused otherwise, as the gate answers a command whose class it checks; the
/// refusal names the class.
pub(crate) fn class_admits(effect: Effect, grants: Grants) -> Result<bool, CommandError> {
    grants.admits(effect).ok_or_else(|| {
        failure(
            t3dd_command::codes::PERMISSION_DENIED,
            format!(
                "this session is not granted the class {} this call needs",
                effect.as_str()
            ),
        )
    })
}

#[cfg(test)]
mod tests {
    use t3dd_base::{HostKind, HostProfile};

    use super::*;
    use crate::SettingsBuilder;
    use crate::commands::declared::declare_sets;
    use crate::test_support::freeze;

    /// A registry of commands, with the catalogue of the settings `setting.*` published when
    /// `catalogue`.
    fn commands(catalogue: bool) -> Registry {
        let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        let built = declare_sets(&mut builder).map_err(|error| error.to_string());
        assert_eq!(built, Ok(()));
        let registry = freeze(builder);
        let published: Vec<Box<dyn core::any::Any + Send + Sync>> = if catalogue {
            vec![Box::new(SettingsCatalog::freeze(&registry))]
        } else {
            Vec::new()
        };
        t3dd_command::test_support::test_registry(&[], published)
            .unwrap_or_else(|said| panic!("{said}"))
    }

    /// A caller with `admin` is answered by its class alone, the catalogue never looked up: it
    /// passes where none is published; a caller without `admin` is refused there.
    #[test]
    fn an_admin_caller_needs_no_catalogue() {
        let commands = commands(false);
        let marked = SetArgs {
            name: String::from(crate::commands::FileSettings::USER_FILE_NAME),
            value: String::from("\"elsewhere.json\""),
        };
        let every_class = Grants::NONE.grant_all();
        let admin = session_set_check(&commands, &marked, every_class.grant_admin());
        assert!(matches!(admin, Ok(false)), "{admin:?}");
        let agent = session_set_check(&commands, &marked, every_class);
        assert!(agent.is_err(), "{agent:?}");
    }

    /// The check at the gate, by name, by prefix, for all and for a fact, takes nothing from
    /// the heap: a lookup in the frozen index, a pass over the lists made at the freeze.
    #[test]
    fn the_check_of_the_gate_allocates_nothing() {
        let commands = commands(true);
        let agent = Grants::NONE.grant_all();
        let by_name = SetArgs {
            name: String::from(crate::commands::FileSettings::USER_FILE_NAME),
            value: String::from("\"elsewhere.json\""),
        };
        let by_prefix = NamesArgs {
            prefix: Some(String::from("setting.")),
            ..NamesArgs::default()
        };
        let all = NamesArgs {
            all: true,
            ..NamesArgs::default()
        };
        let fact = FactClearArgs {
            names: vec![String::from(crate::fact_names::USER_CONFIG_DIR)],
        };
        let mut answers = [Ok(false), Ok(false), Ok(false), Ok(false)];
        let counted = t3dd_base::test_support::allocations_of!(|| {
            answers = [
                session_set_check(&commands, &by_name, agent),
                session_clear_check(&commands, &by_prefix, agent),
                session_clear_check(&commands, &all, agent),
                fact_clear_check(&commands, &fact, agent),
            ];
        });
        assert_eq!(counted, 0);
        for answer in answers {
            assert!(matches!(answer, Ok(true)), "a person confirms: {answer:?}");
        }
    }
}
