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

use crate::commands::answer::{catalog, failure};
use crate::commands::catalog::SettingsCatalog;
use crate::commands::forms::{
    FactArg, FactClearArgs, FactSimulateArgs, ImportArgs, NamedValue, NamesArgs, PlatformClearArgs,
    PlatformSetArgs, ProjectSetArgs, SaveArgs, SetArgs,
};

/// Fixed (text): what the plan of `setting.fact.clear` without names says it gives back.
const EVERY_FACT: &str = "every simulated fact";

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
            Self::FactNames(names) if names.is_empty() => catalog.marked_read_anything(),
            Self::FactNames(names) => names
                .iter()
                .any(|name| catalog.moves_a_marked_setting(name)),
        }
    }

    /// What the plan of the call names for a person: the settings marked `admin` it touches,
    /// by their names, or the facts it gives that such a setting reads. Made when a call is
    /// parked for a person or planned, never at the check.
    pub(crate) fn covered<'s>(&'s self, catalog: &'s SettingsCatalog) -> Vec<&'s str> {
        let named = |names: &'s [String], prefix: Option<&'s str>, all: bool| {
            catalog
                .marked_names()
                .filter(move |marked| {
                    all || prefix.is_some_and(|prefix| marked.starts_with(prefix))
                        || names
                            .iter()
                            .any(|name| catalog.marked_name(name) == Some(*marked))
                })
                .collect::<Vec<&str>>()
        };
        match *self {
            Self::Name(name) => catalog.marked_name(name).into_iter().collect(),
            Self::Names { names, prefix, all } => named(names, prefix, all),
            Self::Values(values) => values
                .iter()
                .filter_map(|value| catalog.marked_name(&value.name))
                .collect(),
            Self::PlatformClear(args) => {
                let mut covered = named(&args.names, None, args.all);
                covered.extend(named(&args.limits, None, false));
                covered.sort_unstable();
                covered.dedup();
                covered
            }
            Self::Facts(facts) => facts
                .iter()
                .map(|fact| fact.name.as_str())
                .filter(|fact| catalog.moves_a_marked_setting(fact))
                .collect(),
            Self::FactNames(names) if names.is_empty() => catalog
                .marked_read_anything()
                .then_some(EVERY_FACT)
                .into_iter()
                .collect(),
            Self::FactNames(names) => names
                .iter()
                .map(String::as_str)
                .filter(|fact| catalog.moves_a_marked_setting(fact))
                .collect(),
        }
    }
}

/// Whether a setting marked `admin` of `catalog` has its name under `prefix`.
fn under(catalog: &SettingsCatalog, prefix: &str) -> bool {
    catalog.marked_names().any(|name| name.starts_with(prefix))
}

/// The check of a write that may be marked: the class `effect` of the command for `grants`
/// first (granted, under confirmation, or refused), then, for a caller without `admin`, a
/// person for a write marked `admin`. `Ok(true)` when a person must confirm. Without a
/// catalogue published, the check refuses: it never lets pass what it cannot read.
pub(crate) fn admin_writes_check(
    commands: &Registry,
    effect: Effect,
    targets: MarkedTargets<'_>,
    grants: Grants,
) -> Result<bool, CommandError> {
    let confirm = class_admits(effect, grants)?;
    let catalog = catalog(commands)?;
    Ok(confirm || (!grants.admin() && targets.touch_a_marked_setting(catalog)))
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
