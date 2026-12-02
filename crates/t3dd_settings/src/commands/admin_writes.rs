//! The check of the gate for a write marked `admin` (`docs/design/reglages.md` §3.8, §9;
//! `docs/design/commandes.md` §3.9.2, §9.1): a command whose arguments name a setting marked
//! `admin` (by its name, a former name, its address cut; or a prefix or `all` that covers one),
//! or a fact the derived default of such a setting reads, writes it only with the scope `admin`
//! of its caller; without it, the call always waits for a person who confirms it at the
//! moment, even when its class is granted. No setting and no other scope lifts that wait.
//!
//! The check runs on the thread of the caller, at the gate, once the arguments are read: a
//! lookup in the frozen index, or a pass over the short lists the catalogue made at its
//! freeze. It takes no lock, reads no disk and allocates nothing.

use t3dd_command::{CommandError, Effect, Grants, Registry};

use crate::codes;
use crate::commands::answer::{catalog, failure};
use crate::commands::catalog::SettingsCatalog;
use crate::commands::forms::{
    FactArg, FactClearArgs, FactSimulateArgs, ImportArgs, NamedValue, NamesArgs, PlatformClearArgs,
    PlatformSetArgs, ProjectSetArgs, SaveArgs, SetArgs,
};
use crate::index::{Lookup, SettingKey};
use crate::registry::SettingsRegistry;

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
    let targets = MarkedTargets::Name(&args.name);
    admin_writes_check(commands, Effect::Control, targets, grants)
}

/// `setting.user.set`: one setting, by name, in the player's file.
pub(crate) fn user_set_check(
    commands: &Registry,
    args: &SetArgs,
    grants: Grants,
) -> Result<bool, CommandError> {
    let targets = MarkedTargets::Name(&args.name);
    admin_writes_check(commands, Effect::Persist, targets, grants)
}

/// `setting.clear`: settings of the session, by name, prefix or all.
pub(crate) fn session_clear_check(
    commands: &Registry,
    args: &NamesArgs,
    grants: Grants,
) -> Result<bool, CommandError> {
    admin_writes_check(commands, Effect::Control, names(args), grants)
}

/// `setting.user.clear` and `setting.project.clear`: entries of a file, by name, prefix or
/// all.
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
    MarkedTargets::Names {
        names: &args.names,
        prefix: args.prefix.as_deref(),
        all: args.all,
    }
}

/// `setting.import`: the values it gives; a file it names is read by a job.
pub(crate) fn import_check(
    commands: &Registry,
    args: &ImportArgs,
    grants: Grants,
) -> Result<bool, CommandError> {
    let targets = MarkedTargets::Values(&args.values);
    admin_writes_check(commands, Effect::Control, targets, grants)
}

/// `setting.project.set`: one setting, or a selector, in the file of the project.
pub(crate) fn project_set_check(
    commands: &Registry,
    args: &ProjectSetArgs,
    grants: Grants,
) -> Result<bool, CommandError> {
    let targets = MarkedTargets::Name(&args.name);
    admin_writes_check(commands, Effect::Persist, targets, grants)
}

/// `setting.platform.set`: a value or a limit of one setting in a platform file.
pub(crate) fn platform_set_check(
    commands: &Registry,
    args: &PlatformSetArgs,
    grants: Grants,
) -> Result<bool, CommandError> {
    let targets = MarkedTargets::Name(&args.name);
    admin_writes_check(commands, Effect::Persist, targets, grants)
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
pub(crate) fn fact_simulate_check(
    commands: &Registry,
    args: &FactSimulateArgs,
    grants: Grants,
) -> Result<bool, CommandError> {
    let targets = MarkedTargets::Facts(&args.facts);
    admin_writes_check(commands, Effect::Control, targets, grants)
}

/// `setting.fact.clear`: facts given back to the machine.
pub(crate) fn fact_clear_check(
    commands: &Registry,
    args: &FactClearArgs,
    grants: Grants,
) -> Result<bool, CommandError> {
    let targets = MarkedTargets::FactNames(&args.names);
    admin_writes_check(commands, Effect::Control, targets, grants)
}

/// The names, the prefix and `all` of `args`.
pub(crate) fn names(args: &NamesArgs) -> MarkedTargets<'_> {
    MarkedTargets::Names {
        names: &args.names,
        prefix: args.prefix.as_deref(),
        all: args.all,
    }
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

/// Whether `grants` hold the class `effect`: `Ok(false)` granted, `Ok(true)` under
/// confirmation, refused otherwise, as the gate answers a command whose class it checks.
fn class_admits(effect: Effect, grants: Grants) -> Result<bool, CommandError> {
    if grants.grants(effect) {
        return Ok(false);
    }
    if grants.confirms(effect) {
        return Ok(true);
    }
    Err(failure(
        t3dd_command::codes::PERMISSION_DENIED,
        format!(
            "this session is not granted the class {} this call needs",
            effect.as_str()
        ),
    ))
}

#[cfg(test)]
mod tests {
    use t3dd_base::{HostKind, HostProfile, SessionSeed};
    use t3dd_command::{
        Capabilities, CommandSettingsValues, HostFacts, RegistryBuilder, ShippedOutput,
    };

    use super::*;
    use crate::SettingsBuilder;
    use crate::commands::declared::declare_sets;

    /// A registry of commands, with the catalogue of the settings `setting.*` published when
    /// `catalogue`.
    fn commands(catalogue: bool) -> Registry {
        let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
        let built = declare_sets(&mut builder).map_err(|error| error.to_string());
        assert_eq!(built, Ok(()));
        let registry = match builder.freeze() {
            Ok((registry, _)) => registry,
            Err(error) => panic!("the settings freeze: {error}"),
        };
        let settings = CommandSettingsValues::with_rules(None, 1 << 30);
        let facts = HostFacts {
            kind: HostKind::Game,
            profile: HostProfile::Development,
            output: ShippedOutput::Development,
            capabilities: Capabilities::NONE,
            caller_may_wait: true,
            session_seed: SessionSeed(0xad),
            steps_per_second: 60,
            project_fingerprint: 0xad,
        };
        let mut commands = RegistryBuilder::new(&[], &settings, facts);
        if catalogue {
            let catalog = SettingsCatalog::freeze(&registry);
            assert!(commands.publish(Box::new(catalog)).is_ok());
        }
        match commands.freeze() {
            Ok(commands) => commands,
            Err(error) => panic!("the commands freeze: {error}"),
        }
    }

    /// A caller with `admin` is answered by its class alone, the catalogue never looked up: it
    /// passes where none is published; a caller without `admin` is refused there.
    #[test]
    fn an_admin_caller_needs_no_catalogue() {
        let commands = commands(false);
        let marked = SetArgs {
            name: String::from("setting.user_file"),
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
            name: String::from("setting.user_file"),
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
            names: vec![String::from("os.user_config_dir")],
        };
        let mut answers = [Ok(false), Ok(false), Ok(false), Ok(false)];
        let counted = allocation_counter::measure(|| {
            answers = [
                session_set_check(&commands, &by_name, agent),
                session_clear_check(&commands, &by_prefix, agent),
                session_clear_check(&commands, &all, agent),
                fact_clear_check(&commands, &fact, agent),
            ];
        });
        assert_eq!(counted.count_total, 0, "{counted:?}");
        for answer in answers {
            assert!(matches!(answer, Ok(true)), "a person confirms: {answer:?}");
        }
    }
}
