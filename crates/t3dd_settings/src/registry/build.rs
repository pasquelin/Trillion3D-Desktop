//! Building the registry, before the first frame: the sets declared, the facts gathered, the
//! files read, the command line, then the freeze and the first resolution
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/165-reglages-architecture.md` §3.3, §3.6, §3.12, §5).

use core::fmt;
use std::collections::BinaryHeap;

use t3dd_base::{
    FieldPath, HostKind, HostProfile, KnownModule, ModuleName, MonotonicClock, NS_PER_MS,
    NS_PER_US, NameKey,
};
use t3dd_collections::FastMap;
use t3dd_reflect::{FieldDesc, Reflect, TypeDesc, value_as};

use crate::address::{Address, UserProfileId, split_address};
use crate::codes;
use crate::decl::{
    DefaultContext, DefaultRule, FieldBits, FieldIndex, GroupName, MachineRule, OnlyIn, Scope,
    Selects, SettingDecl, SettingSetDecl, SettingSetValue, Source, TakesEffect, outweighs_admitted,
};
use crate::fact::{FactSet, FactView};
use crate::index::{DeclIndex, DeclaredKey, IndexRefusal, Lookup, SettingKey};
use crate::own::{LIST_ITEMS_MOST, RegistrySettings, entry_past_cap};
use crate::registry::kind::{ScalarKind, SettingKind, Shape};
use crate::registry::profiles::ProfileBook;
use crate::registry::types::{Note, Position, Refusal};
use crate::registry::{
    Ctx, ModuleState, RESOLVED_VALUE_FITS, Resolved, SETTING_MODULE, SetState, SettingInfo,
    SettingsRegistry, own_set, read_at, scope_rank, write_at,
};
use crate::source::{
    EntryValue, FileError, FileLayer, ParsedSettingsFile, SourceEntry, SourceSnapshot, ValueOrigin,
    prepare_source,
};
use crate::value::SettingValue;

/// Why a registry cannot be built: a declaration that breaks a rule, a cycle, a value of the
/// command line refused (the launch then fails with status 2).
#[derive(Clone, Debug, PartialEq)]
pub enum SettingsError {
    /// A name outside the grammar of the commands.
    BadName(&'static str),
    /// Two settings, or a setting and a former name, share a name.
    Duplicate(&'static str),
    /// A set whose domain the module does not own.
    DomainNotOwned {
        /// The domain.
        domain: &'static str,
        /// The module.
        module: ModuleName,
    },
    /// A setting whose name is outside the domain of its set.
    OutsideDomain(&'static str),
    /// A setting of a type the registry does not admit.
    TypeNotAdmitted(&'static str),
    /// A setting whose path does not lead to a field of its set.
    BadPath(&'static str),
    /// A setting whose declared bounds hold no value (a least value or length above the
    /// greatest, or a bound that is not a number), or a setting per key that bounds a length:
    /// each key holds one value, whose length the bound of the whole list would judge.
    BadBounds(&'static str),
    /// A fixed default without `machine = none` (DEC-105).
    MachineUnstated(&'static str),
    /// A setting with no source but its default: a constant, not a setting.
    NoSource(&'static str),
    /// A scene source without `scope = track`, or a `user` scope with a scene source.
    SceneOutsideTrack(&'static str),
    /// A `simulation` setting that is not per world (DEC-136).
    SimulationNotPerTrack(&'static str),
    /// A reload or a build without its reason.
    NoReason(&'static str),
    /// A selector of the wrong kind, of its own group, or two selectors for one group.
    BadSelector(&'static str),
    /// A cycle through a derived fact, named by its settings and its fact.
    FactCycle(Vec<&'static str>),
    /// A cycle between derived defaults of settings or selectors, without a derived fact,
    /// named by its settings.
    DefaultCycle(Vec<&'static str>),
    /// A setting per key whose set of keys no one declared.
    UnknownKeySet(&'static str),
    /// A rule `outweighs` of a set that links two settings of different scopes, or a setting
    /// per key, named by the setting outweighed (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`).
    OutweighsAcrossScopes(&'static str),
    /// A value of the command line refused, with the rank of its argument.
    CommandLine {
        /// The rank of the argument.
        argument: u32,
        /// What blocked: boxed, so that an error of the freeze stays small.
        refusal: Box<Refusal>,
        /// For a name no setting has: the names close to it.
        suggested: Vec<Box<str>>,
    },
    /// A user profile created when it is live already.
    UserProfileExists(UserProfileId),
    /// A world that is not live.
    UnknownTrack(t3dd_base::TrackId),
    /// A value imposed on a setting that is not `simulation` per world, or of the wrong kind.
    NotSimulation(&'static str),
    /// The default a module gives one key of a setting per key, refused by the check of a
    /// value: its kind, its width, its choices, its bounds.
    KeyDefaultRefused {
        /// The setting per key, by its declared name (`frame.family.*.budget_permille`).
        setting: &'static str,
        /// The key.
        key: NameKey,
        /// The module that gives the default.
        module: ModuleName,
        /// Why it is refused: boxed, so that an error of the freeze stays small.
        refusal: Box<Refusal>,
    },
    /// A limit by a fact (`fact_limit`) no machine can give.
    BadFactLimit {
        /// The setting.
        setting: &'static str,
        /// The fact it names.
        fact: &'static str,
        /// What is wrong.
        fault: FactLimitFault,
    },
    /// A set of keys that breaks a rule of its declaration.
    BadKeySet {
        /// The set of keys.
        keys: &'static str,
        /// The rule it breaks.
        fault: KeySetFault,
    },
    /// A setting of the simulation, of the registry itself (`setting.*`) or of the tooling
    /// (`dev.*`) that takes the source for all the projects, which none of them ever does: the
    /// rule of the derivation, held for a declaration written by hand (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
    /// `001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md` point 7 and
    /// `001-socle-du-moteur-et-reglages/227-reglages-decision-049-la-source-global-telle-que-le-lot-lecrit.md`).
    AllProjectsNotAdmitted(&'static str),
    /// A setting whose one source is the file for all the projects, which a shipped game, the CI
    /// and a server never read: a constant for them (`001-socle-du-moteur-et-reglages/227-reglages-decision-049-la-source-global-telle-que-le-lot-lecrit.md`).
    AllProjectsAlone(&'static str),
    /// A file for all the projects given to a host of another profile than development, which
    /// never reads one (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`, point 5): nothing of it posed.
    AllProjectsAbsent(HostProfile),
}

/// What is wrong with the limit a fact gives to a setting
/// (`001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md`, point 13).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FactLimitFault {
    /// The catalogue of the facts ([`crate::KNOWN_FACTS`]) holds no such fact.
    UnknownFact,
    /// The setting is no number: nothing bounds it.
    NotANumber,
}

impl fmt::Display for FactLimitFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::UnknownFact => "no machine gives this fact",
            Self::NotANumber => "the setting is not a number",
        })
    }
}

/// The rule a set of keys breaks (`001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum KeySetFault {
    /// A key given twice, with the modules that give the defaults of the two, when they do.
    KeyTwice {
        /// The key.
        key: NameKey,
        /// The module of the default given the first time, when there is one.
        first: Option<ModuleName>,
        /// The module of the default given the second time, when there is one.
        second: Option<ModuleName>,
    },
    /// The set declared again with other keys, defaults or modules.
    DeclaredTwiceDifferently,
    /// A default of a key of a setting whose default follows a rule.
    DefaultOnRule {
        /// The setting per key.
        setting: &'static str,
        /// The key.
        key: NameKey,
    },
    /// A set of keys that gives defaults and serves two settings.
    DefaultsShared {
        /// The setting per key it served first.
        first: &'static str,
        /// The other one.
        second: &'static str,
    },
}

impl fmt::Display for KeySetFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::KeyTwice { key, first, second } => {
                write!(f, "the key `{}` is given twice", key.as_str())?;
                match (first, second) {
                    (Some(first), Some(second)) => write!(
                        f,
                        ", with a default of the module `{}`, then of the module `{}`",
                        first.0, second.0
                    ),
                    (Some(first), None) => write!(
                        f,
                        ", first with a default of the module `{}`, then without",
                        first.0
                    ),
                    (None, Some(second)) => write!(
                        f,
                        ", first without a default, then with one of the module `{}`",
                        second.0
                    ),
                    (None, None) => Ok(()),
                }
            }
            Self::DeclaredTwiceDifferently => f.write_str("it is declared twice, differently"),
            Self::DefaultOnRule { setting, key } => write!(
                f,
                "the key `{}` of `{setting}` has a default of its own while its setting follows a rule",
                key.as_str()
            ),
            Self::DefaultsShared { first, second } => write!(
                f,
                "it gives defaults and serves two settings: `{first}`, `{second}`"
            ),
        }
    }
}

impl SettingsError {
    /// The stable code of the domain `setting`, when the error has one.
    pub fn code(&self) -> Option<t3dd_base::ErrorCode> {
        match self {
            Self::FactCycle(_) => Some(codes::FACT_CYCLE),
            Self::DefaultCycle(_) => Some(codes::DEFAULT_CYCLE),
            Self::CommandLine { refusal, .. } => refusal.code(),
            Self::UnknownTrack(_) => Some(codes::UNKNOWN_TRACK),
            Self::UserProfileExists(_) => Some(codes::USER_PROFILE_EXISTS),
            Self::NotSimulation(_) => Some(codes::SOURCE_NOT_ALLOWED),
            Self::KeyDefaultRefused { refusal, .. } => refusal.code(),
            Self::BadName(_) | Self::Duplicate(_) | Self::OutsideDomain(_) => Some(codes::UNKNOWN),
            Self::AllProjectsAbsent(_) => Some(codes::ALL_PROJECTS_ABSENT),
            Self::AllProjectsNotAdmitted(_) | Self::AllProjectsAlone(_) => {
                Some(codes::SOURCE_NOT_ALLOWED)
            }
            _ => None,
        }
    }
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::BadName(name) => {
                write!(f, "`{name}` breaks the grammar of the names of settings")
            }
            Self::Duplicate(name) => write!(f, "`{name}` is declared twice"),
            Self::DomainNotOwned { domain, module } => {
                write!(
                    f,
                    "the module `{}` does not own the domain `{domain}`",
                    module.0
                )
            }
            Self::OutsideDomain(name) => write!(f, "`{name}` is outside the domain of its set"),
            Self::TypeNotAdmitted(name) => write!(f, "`{name}` is of a type a setting cannot have"),
            Self::BadPath(name) => write!(f, "the path of `{name}` leads to no field of its set"),
            Self::BadBounds(name) => write!(
                f,
                "the bounds of `{name}` are refused: the least is above the greatest, one is not a number, or a setting per key bounds a length"
            ),
            Self::MachineUnstated(name) => write!(
                f,
                "`{name}` has a fixed default without `machine = none`: say it does not depend on the machine, or derive it (DEC-105)"
            ),
            Self::NoSource(name) => write!(f, "`{name}` admits no source but its default"),
            Self::SceneOutsideTrack(name) => {
                write!(f, "`{name}` takes a scene source without `scope = track`")
            }
            Self::SimulationNotPerTrack(name) => {
                write!(
                    f,
                    "`{name}` is `simulation` without `scope = track` (DEC-136)"
                )
            }
            Self::NoReason(name) => write!(f, "`{name}` takes effect later without a reason"),
            Self::BadSelector(name) => write!(f, "`{name}` is not a valid selector"),
            Self::FactCycle(names) => {
                write!(f, "a cycle through a derived fact: {}", names.join(" -> "))
            }
            Self::DefaultCycle(names) => {
                write!(f, "a cycle of defaults: {}", names.join(" -> "))
            }
            Self::UnknownKeySet(name) => {
                write!(f, "`{name}` is per key of a set of keys no one declared")
            }
            Self::OutweighsAcrossScopes(name) => write!(
                f,
                "the rule `outweighs` of its set links `{name}` to a setting of another scope, or per key"
            ),
            Self::CommandLine {
                argument,
                refusal,
                suggested,
            } => {
                write!(f, "argument {argument} refused")?;
                // An absent module refuses no value: nothing is admitted or not, the module that
                // declares the setting is missing from the project, and the text says which.
                if let Refusal::ModuleAbsent { module } = &**refusal {
                    return write!(
                        f,
                        ": the module `{}` that declares this setting is not in the project",
                        module.0
                    );
                }
                let close: Vec<&str> = suggested.iter().map(|name| &**name).collect();
                write_refusal(f, refusal, &close)
            }
            Self::UserProfileExists(id) => {
                write!(f, "the user profile `{}` exists already", id.0.as_str())
            }
            Self::UnknownTrack(track) => write!(f, "no live track {track}"),
            Self::NotSimulation(name) => {
                write!(
                    f,
                    "`{name}` is not a `simulation` setting per world, or its value is not of its kind"
                )
            }
            Self::KeyDefaultRefused {
                setting,
                key,
                module,
                refusal,
            } => {
                write!(
                    f,
                    "the default the module `{}` gives the key `{}` of `{setting}` is refused",
                    module.0,
                    key.as_str()
                )?;
                write_refusal(f, refusal, &[])
            }
            Self::BadFactLimit {
                setting,
                fact,
                fault,
            } => write!(f, "the limit of `{setting}` by the fact `{fact}`: {fault}"),
            Self::BadKeySet { keys, fault } => write!(f, "the set of keys `{keys}`: {fault}"),
            Self::AllProjectsNotAdmitted(name) => write!(
                f,
                "`{name}` takes the source `all_projects`: a setting of the simulation, of the \
                 registry (`setting.*`) or of the tooling (`dev.*`) never comes from the \
                 all-projects file"
            ),
            Self::AllProjectsAlone(name) => write!(
                f,
                "`{name}` takes the source `all_projects` alone: a shipped game, the CI and a \
                 server never read it; add `session`, `user` or `project`"
            ),
            Self::AllProjectsAbsent(profile) => {
                f.write_str(&codes::all_projects_absent_text(*profile))
            }
        }
    }
}

/// Writes the code of `refusal`, when it has one, then its text, the one the commands give
/// it: what the setting admits, or what to write instead (REG-6); `close` are the names close
/// to an unknown one.
fn write_refusal(f: &mut fmt::Formatter<'_>, refusal: &Refusal, close: &[&str]) -> fmt::Result {
    if let Some(code) = refusal.code() {
        write!(f, ": {code}")?;
    }
    write!(
        f,
        ": {}",
        crate::commands::refusal_text(None, refusal, close)
    )
}

impl std::error::Error for SettingsError {}

/// A value of the command line (`--set name=value`, `name@track=value`), its value already
/// read for its form: written into the session before the freeze, in the order of the
/// arguments.
#[derive(Clone, Debug, PartialEq)]
pub struct CommandLineSetting {
    /// The name and its address.
    pub target: Box<str>,
    /// The value.
    pub value: EntryValue,
    /// The rank of the argument, for the provenance and the error.
    pub argument: u32,
}

/// What the freeze says: the entries of files refused, the profiles refused or replaced, the
/// platforms not listed, the derived defaults brought within their bounds.
#[derive(Clone, Debug, PartialEq, Default)]
pub struct FreezeReport {
    /// The warnings and the errors that do not stop the start.
    pub notes: Vec<Note>,
    /// The errors of the files, each at its place: the faults of their reading, the lines
    /// refused at the cap of every list or by the judgment of a set, each with the path of its
    /// file and the layer it feeds, carried from where the error is born: what a host reads the
    /// layer of a refusal from, never from a text.
    pub file_errors: Vec<(Box<str>, FileLayer, FileError)>,
    /// How many of the errors of each file in `file_errors`, the first of them, are faults of its
    /// reading (the preparation of its source included), counted as a swap counts them
    /// (`SwapOutcome::read_errors`): the others are entries the registry refused. A file with no
    /// error is not named. The count holds for the first block of a file's errors: cutting
    /// `file_errors` by it is exact for one file, or for the first file in error.
    pub read_errors: Vec<(Box<str>, usize)>,
}

/// The lines refused, at the cap of every list or by the judgment of a set, each with the file it
/// is written in (empty for a value a command or the command line gave) and the layer it feeds.
pub(crate) type RefusedLines = Vec<(Box<str>, FileLayer, FileError)>;

/// Whether the profile of the host is a shipped game.
pub(crate) fn is_shipped(profile: HostProfile) -> bool {
    matches!(profile, HostProfile::ShippedGame)
}

/// Builds the registry before the first frame.
pub struct SettingsBuilder {
    host: HostKind,
    profile: HostProfile,
    directory: &'static [KnownModule],
    index: DeclIndex,
    sets: Vec<(ModuleName, &'static SettingSetDecl, Vec<SettingKey>)>,
    facts: FactSet,
    derived_facts: Vec<(&'static str, &'static [&'static str])>,
    files: Vec<ParsedSettingsFile>,
    command_line: Vec<CommandLineSetting>,
    error: Option<SettingsError>,
}

impl SettingsBuilder {
    /// A builder for the host `host`, of profile `profile`, with the directory of the known
    /// modules (to say `module_absent` of a domain of a module not taken). The settings of the
    /// registry itself are declared already.
    pub fn new(directory: &'static [KnownModule], host: HostKind, profile: HostProfile) -> Self {
        let mut builder = Self {
            host,
            profile,
            directory,
            index: DeclIndex::new(directory, DefaultContext { host, profile }),
            sets: Vec::new(),
            facts: FactSet::new(),
            derived_facts: Vec::new(),
            files: Vec::new(),
            command_line: Vec::new(),
            error: None,
        };
        if let Err(error) = builder.add_set(SETTING_MODULE, own_set()) {
            builder.error = Some(error);
        }
        builder
    }

    /// Declares the set `set` of the module `module`. A setting `only_in` development or test
    /// does not exist in a shipped game. A builder already refused (a set of keys that breaks
    /// a rule) says that refusal, not a consequence of it.
    pub fn add_set(
        &mut self,
        module: ModuleName,
        set: &'static SettingSetDecl,
    ) -> Result<(), SettingsError> {
        if let Some(error) = &self.error {
            return Err(error.clone());
        }
        self.check_domain(module, set)?;
        for setting in set.settings {
            check_declaration(setting, set.domain)?;
        }
        let shipped = is_shipped(self.profile);
        let keep = move |setting: &SettingDecl| !shipped || setting.only_in == OnlyIn::All;
        if let Some(setting) = set.settings.iter().find(|setting| {
            setting
                .keys
                .is_some_and(|name| self.index.keys_of(name).is_none())
        }) {
            return Err(SettingsError::UnknownKeySet(setting.name));
        }
        self.check_outweighs(set)?;
        let keys = self
            .index
            .add_set(module, set, keep)
            .map_err(|refusal| match refusal {
                IndexRefusal::BadName(name) => SettingsError::BadName(name),
                IndexRefusal::Duplicate(name) => SettingsError::Duplicate(name),
            })?;
        self.sets.push((module, set, keys));
        Ok(())
    }

    /// The rule `outweighs` of `set` links only settings of one scope, none per key
    /// (`001-socle-du-moteur-et-reglages/223-reglages-decision-045-une-valeur-quun-autre-reglage-emporte-se-dit.md`): judged on the default of the set for this
    /// host, each field asked once; a pair the default does not show is set aside when the
    /// registry reads it (`SettingsRegistry::outweighing`).
    fn check_outweighs(&self, set: &'static SettingSetDecl) -> Result<(), SettingsError> {
        let Some(rule) = set.outweighs else {
            return Ok(());
        };
        let values = (set.new_default)(&DefaultContext {
            host: self.host,
            profile: self.profile,
        });
        for (at, setting) in set.settings.iter().enumerate() {
            let Ok(field) = u16::try_from(at).map(FieldIndex) else {
                break;
            };
            if let Some(other) = rule(&*values, field)
                && !outweighs_admitted(set, field, other)
            {
                return Err(SettingsError::OutweighsAcrossScopes(setting.name));
            }
        }
        Ok(())
    }

    /// The domain of `set` belongs to `module`: its name or one of its extra domains, or a
    /// domain of the foundation that no known module owns.
    fn check_domain(
        &self,
        module: ModuleName,
        set: &'static SettingSetDecl,
    ) -> Result<(), SettingsError> {
        let owner = self
            .directory
            .iter()
            .find(|known| known.name.0 == set.domain || known.extra_domains.contains(&set.domain));
        let known = self.directory.iter().find(|known| known.name == module);
        let owned = match (owner, known) {
            (Some(owner), _) => owner.name == module,
            (None, Some(known)) => {
                known.name.0 == set.domain || known.extra_domains.contains(&set.domain)
            }
            (None, None) => true,
        };
        if owned {
            Ok(())
        } else {
            Err(SettingsError::DomainNotOwned {
                domain: set.domain,
                module,
            })
        }
    }

    /// Declares the set of keys `name` (`journal_channels`), known at the freeze: a setting
    /// per key of this set gets one setting per key, in this order, each key with the default
    /// its module gives it, if any. Declared before the sets that use it; declared again the
    /// same, nothing changes. A key given twice, or the set declared again differently, is
    /// refused by the freeze.
    pub fn declare_keys(&mut self, name: &'static str, keys: &[DeclaredKey]) {
        if self.error.is_some() {
            return;
        }
        let fault = match self.index.keys_of(name) {
            Some(held) if held == keys => return,
            Some(_) => Some(KeySetFault::DeclaredTwiceDifferently),
            None => key_twice(keys),
        };
        match fault {
            Some(fault) => self.error = Some(SettingsError::BadKeySet { keys: name, fault }),
            None => self.index.add_key_set(name, keys),
        }
    }

    /// Declares a derived fact: a fact its provider classifies by settings of its own
    /// (`cpu.throttled` reads `task.throttle.*`). A cycle through it is refused at the freeze.
    pub fn declare_derived_fact(&mut self, name: &'static str, reads: &'static [&'static str]) {
        self.derived_facts.push((name, reads));
    }

    /// Adds the facts of the machine (or given ones: a synthetic machine, `--fact`).
    pub fn add_facts(&mut self, facts: FactSet) {
        for (name, value) in facts.iter() {
            self.facts.set(name, value.clone());
        }
    }

    /// The index of the names, for the reading of the files before the freeze.
    pub fn decl_index(&self) -> &DeclIndex {
        &self.index
    }

    /// Adds a file read (by the starting thread of the facade, before the freeze).
    pub fn add_source_file(&mut self, parsed: ParsedSettingsFile) {
        self.files.push(parsed);
    }

    /// Adds the values of the command line, in the order of the arguments.
    pub fn add_command_line(&mut self, arguments: &[CommandLineSetting]) {
        self.command_line.extend_from_slice(arguments);
    }

    /// Freezes the declarations and makes the first resolution. Every file applies in a fixed
    /// order whatever the order they were added in; the command line goes last, into the
    /// session.
    pub fn freeze(self) -> Result<(SettingsRegistry, FreezeReport), SettingsError> {
        let clock = MonotonicClock::start();
        if let Some(error) = self.error {
            return Err(error);
        }
        // The file for all the projects, given to a host without that source
        // (`Source::read_by`), is refused whole, never posed (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/163-reglages-sommaire-et-validation.md`,
        // `001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`).
        if !Source::AllProjects.read_by(self.profile)
            && self
                .files
                .iter()
                .any(|file| file.origin.layer == FileLayer::AllProjects)
        {
            return Err(SettingsError::AllProjectsAbsent(self.profile));
        }
        let context = DefaultContext {
            host: self.host,
            profile: self.profile,
        };
        // The time of each step, said when the whole passes `setting.freeze_warn_ms`.
        let mut steps: Vec<(&'static str, u64)> = Vec::new();
        let mut since = clock.now().0;
        let mut step_done = |name: &'static str| {
            let now = clock.now().0;
            steps.push((name, now.saturating_sub(since)));
            since = now;
        };
        let mut registry = SettingsRegistry::empty(self.profile, self.index);
        registry.derived_facts = self.derived_facts;
        registry.facts = self.facts;
        for (module, decl, keys) in self.sets {
            registry.declare(module, decl, &keys, &context)?;
        }
        registry.reserve_marked_sets();
        registry.take_key_defaults()?;
        let order = registry.link()?;
        registry.order_scopes(&order);
        registry.rank_derived_members();
        step_done("declarations");
        let mut report = FreezeReport::default();
        // The files are judged at the most the cap of every list admits, since the project may
        // raise it; each list is judged again at the cap resolved, once the settings of the
        // registry are.
        registry.own.max_list_items = LIST_ITEMS_MOST;
        let held_lists = registry.install_files(self.files, &mut report);
        step_done("files");
        // The settings of the registry alone first: the command line, the profiles and the
        // limits read them. Then the command line, then everything, then what depends on the
        // shape of the files, then everything again.
        registry.settle_own(&order);
        registry.refuse_lists_past_cap(held_lists, &mut report);
        step_done("first resolution");
        registry.take_command_line(&self.command_line)?;
        step_done("command line");
        registry.settle(&order);
        report.notes.extend(registry.reshape());
        step_done("reshape");
        registry.settle(&order);
        registry.check_command_line()?;
        // From here the sets with a check are judged on their resolved structure: now, all
        // sources in place, and at each change after the freeze.
        registry.judge_at_freeze(&mut report);
        step_done("resolution");
        // Said once at the start: a derived default brought within its bounds, a value
        // brought within a limit of the device.
        for (at, held) in registry.common.iter().enumerate() {
            let Some(key) = crate::registry::key_at(at) else {
                continue;
            };
            for (said, code) in [
                (held.derived_clamped, codes::warnings::DERIVED_OUT_OF_BOUNDS),
                (held.clamped, codes::warnings::CLAMPED),
            ] {
                if said {
                    report.notes.push(Note {
                        code,
                        key: Some(key),
                        message: if code == codes::warnings::CLAMPED {
                            registry.clamp_message(key, Ctx::Common)
                        } else {
                            Box::from(registry.name(key))
                        },
                    });
                }
            }
        }
        step_done("notes");
        // The whole is the sum of its steps, each measured from the end of the one before.
        let spent: u64 = steps.iter().map(|(_, ns)| ns).sum();
        if spent / NS_PER_MS > u64::from(registry.own.freeze_warn_ms) {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "{}",
                freeze_warning(registry.settings.len(), spent, &mut steps)
            );
        }
        Ok((registry, report))
    }
}

/// What the journal says of a freeze of `settings` settings: its time, the sum of its
/// `steps`, then each step and its time, the slowest first, to the microsecond, so that the
/// steps add up to the whole as said.
fn freeze_warning(settings: usize, spent: u64, steps: &mut [(&'static str, u64)]) -> String {
    steps.sort_by_key(|step| core::cmp::Reverse(step.1));
    let steps: Vec<String> = steps
        .iter()
        .map(|(name, ns)| format!("{name} {}", milliseconds(*ns)))
        .collect();
    format!(
        "the freeze of {settings} settings took {}: {}",
        milliseconds(spent),
        steps.join(", ")
    )
}

/// `ns` nanoseconds in milliseconds, to the microsecond.
fn milliseconds(ns: u64) -> String {
    let micros = (ns % NS_PER_MS) / NS_PER_US;
    format!("{}.{micros:03} ms", ns / NS_PER_MS)
}

/// The first key of `keys` given twice, with the modules of the defaults of the two; none when
/// each key is given once.
fn key_twice(keys: &[DeclaredKey]) -> Option<KeySetFault> {
    let mut first: FastMap<NameKey, usize> = FastMap::default();
    first.reserve(keys.len());
    let module = |declared: &DeclaredKey| declared.default.as_ref().map(|default| default.module);
    for (at, declared) in keys.iter().enumerate() {
        if let Some(&before) = first.get(&declared.key) {
            return Some(KeySetFault::KeyTwice {
                key: declared.key,
                first: keys.get(before).and_then(module),
                second: module(declared),
            });
        }
        first.insert(declared.key, at);
    }
    None
}

/// The beginnings of the names of the settings that never take the source for all the projects:
/// those of the registry itself and those of the tooling. The rule of the derivation
/// (`t3dd_settings_macros`, which may not depend on this crate, holds its texts), held again at
/// the freeze for a declaration written by hand.
const NEVER_ALL_PROJECTS: &[&str] = &["setting.", "dev."];

/// Checks one declaration against the rules the derivation enforces; a declaration written by
/// hand goes through them too.
fn check_declaration(
    setting: &'static SettingDecl,
    domain: &'static str,
) -> Result<(), SettingsError> {
    let name = setting.name;
    if !name
        .strip_prefix(domain)
        .is_some_and(|rest| rest.starts_with('.'))
    {
        return Err(SettingsError::OutsideDomain(name));
    }
    if !matches!(setting.default, DefaultRule::Derived { .. })
        && setting.machine != MachineRule::None
    {
        return Err(SettingsError::MachineUnstated(name));
    }
    // A setting fixed by the build is in no file: it needs no source a file writes.
    let built = matches!(setting.takes_effect, TakesEffect::Build { .. });
    if !built && !setting.sources.has_writable_source() {
        return Err(SettingsError::NoSource(name));
    }
    if setting.sources.contains(Source::Scene) && setting.scope != Scope::Track {
        return Err(SettingsError::SceneOutsideTrack(name));
    }
    if setting.simulation && setting.scope != Scope::Track {
        return Err(SettingsError::SimulationNotPerTrack(name));
    }
    if setting.sources.contains(Source::AllProjects)
        && (setting.simulation
            || NEVER_ALL_PROJECTS
                .iter()
                .any(|start| name.starts_with(start)))
    {
        return Err(SettingsError::AllProjectsNotAdmitted(name));
    }
    if setting.sources.writable() == crate::decl::SourceSet::of(&[Source::AllProjects]) {
        return Err(SettingsError::AllProjectsAlone(name));
    }
    match setting.takes_effect {
        TakesEffect::Reload { reason, .. } | TakesEffect::Build { reason } if reason.is_empty() => {
            Err(SettingsError::NoReason(name))
        }
        _ => Ok(()),
    }
}

/// Whether the declared bounds hold at least one value, so that a clamp to them never panics.
fn range_holds(range: Option<t3dd_reflect::NumericRange>) -> bool {
    use t3dd_reflect::NumericRange;
    match range {
        None => true,
        Some(NumericRange::Signed { min, max }) => min <= max,
        Some(NumericRange::Unsigned { min, max }) => min <= max,
        // `<=` is false when either bound is not a number.
        Some(NumericRange::Float { min, max }) => min <= max,
    }
}

/// The field at `path` from the type `desc`, and its path.
fn leaf_of(desc: &'static TypeDesc, path: &[u32]) -> Option<(&'static FieldDesc, FieldPath)> {
    let mut fields = desc.fields;
    let mut leaf = None;
    let mut steps = FieldPath::EMPTY;
    for &rank in path {
        let field = fields.get(usize::try_from(rank).ok()?)?;
        steps.push(rank).ok()?;
        fields = field.type_desc().fields;
        leaf = Some(field);
    }
    leaf.map(|leaf| (leaf, steps))
}

impl SettingsRegistry {
    pub(crate) fn empty(profile: HostProfile, index: DeclIndex) -> Self {
        Self {
            profile,
            index,
            settings: Vec::new(),
            common: Vec::new(),
            sets: Vec::new(),
            set_addresses: Vec::new(),
            own_rank: None,
            modules: Vec::new(),
            scoped: core::array::from_fn(|_| Vec::new()),
            scoped_order: core::array::from_fn(|_| Vec::new()),
            session: Vec::new(),
            user: Vec::new(),
            user_origin: None,
            user_refused_lists: Vec::new(),
            session_list_files: Vec::new(),
            all_projects: SourceSnapshot::default(),
            all_projects_errors: Vec::new(),
            all_projects_unreadable: false,
            project: SourceSnapshot::default(),
            platforms: Vec::new(),
            applying: Vec::new(),
            profile_files: Vec::new(),
            book: ProfileBook::default(),
            limits: Vec::new(),
            limits_spare: Vec::new(),
            facts: FactSet::new(),
            facts_generation: 0,
            waiting_facts: Vec::new(),
            derived_facts: Vec::new(),
            fact_readers: Vec::new(),
            group_selectors: Vec::new(),
            tracks: Vec::new(),
            outputs: Vec::new(),
            users: Vec::new(),
            pending: Vec::new(),
            work: BinaryHeap::new(),
            touched: Vec::new(),
            spare_deltas: Vec::new(),
            spare_versions: Vec::new(),
            version: 0,
            dirty: false,
            deferred: Vec::new(),
            own: RegistrySettings::default(),
            leaving: Vec::new(),
            pass: super::engine::Pass::default(),
            judging: crate::registry::engine::JudgeScratch::default(),
        }
    }

    /// Takes the settings of one set.
    fn declare(
        &mut self,
        module: ModuleName,
        decl: &'static SettingSetDecl,
        keys: &[SettingKey],
        context: &DefaultContext,
    ) -> Result<(), SettingsError> {
        let mut reference = (decl.new_default)(context);
        let type_desc = reference.type_desc();
        let module_rank = match self.modules.iter().position(|held| held.name == module) {
            Some(at) => at,
            None => {
                self.modules.push(ModuleState {
                    name: module,
                    on: true,
                });
                self.modules.len() - 1
            }
        };
        let set = self.sets.len();
        let mut scoped = [false; crate::registry::COPIED_SCOPES];
        let mut by_field = vec![None; decl.settings.len()];
        for &key in keys {
            let Some((_, field)) = self.index.location(key) else {
                continue;
            };
            let key_slot = self.index.key_slot(key);
            if key_slot.is_none()
                && let Some(slot) = by_field.get_mut(field.index())
            {
                *slot = Some(key);
            }
            let setting = &decl.settings[field.index()];
            let (leaf, path) =
                leaf_of(type_desc, setting.path).ok_or(SettingsError::BadPath(setting.name))?;
            let kind =
                kind_of(setting, leaf).ok_or(SettingsError::TypeNotAdmitted(setting.name))?;
            let length_holds = match leaf.length {
                Some(length) => setting.keys.is_none() && length.min <= length.max,
                None => true,
            };
            if !range_holds(leaf.range) || !length_holds {
                return Err(SettingsError::BadBounds(setting.name));
            }
            // A setting per key: its list takes its size once, at its first key, so that the
            // check of a default of a key and the values of the freeze write in place.
            if key_slot == Some(0)
                && let Some(count) = setting
                    .keys
                    .and_then(|keys| self.index.keys_of(keys))
                    .map(<[_]>::len)
            {
                let reflected: &mut dyn Reflect = &mut *reference;
                let sized = t3dd_reflect::resolve_mut(reflected, &path)
                    .and_then(|list| list.resize_items(count));
                debug_assert!(
                    sized.is_ok(),
                    "the list of a setting per key takes its size"
                );
            }
            let group = decl.group_of(field);
            check_selector(setting, kind, group)?;
            let slot = match scope_rank(setting.scope) {
                Some(rank) => {
                    scoped[rank] = true;
                    self.scoped[rank].push(key);
                    self.scoped[rank].len() - 1
                }
                None => 0,
            };
            self.settings.push(SettingInfo {
                decl: setting,
                set,
                field,
                key_slot,
                leaf,
                path,
                kind,
                group,
                slot,
                declared: read_at(&*reference, field, key_slot),
                topo: 0,
                dependents: Vec::new(),
                reads_settings: Vec::new(),
                group_selector: None,
            });
        }
        self.take_fact_limits(decl, &*reference, &by_field)?;
        let address = decl.address();
        let at = self
            .set_addresses
            .partition_point(|(held, _)| *held < address);
        self.set_addresses.insert(at, (address, set));
        if core::ptr::eq(decl, own_set()) {
            self.own_rank = Some(set);
        }
        self.sets.push(SetState {
            decl,
            module: module_rank,
            keys: by_field,
            members: keys.to_vec(),
            derived_members: Vec::new(),
            reference,
            changed: FieldBits::for_fields(decl.settings.len()),
            marked: false,
            scoped,
        });
        Ok(())
    }

    /// Takes into the index the limits by a fact the set `decl` declares, its settings of ranks
    /// `by_field`: each fact is known, each setting a number of one value.
    fn take_fact_limits(
        &mut self,
        decl: &'static SettingSetDecl,
        reference: &dyn SettingSetValue,
        by_field: &[Option<SettingKey>],
    ) -> Result<(), SettingsError> {
        for limit in reference.fact_limits() {
            // A setting this host leaves out (`only_in`) has no key, and no limit.
            let Some(key) = by_field.get(limit.field.index()).copied().flatten() else {
                continue;
            };
            let setting = decl
                .settings
                .get(limit.field.index())
                .map_or(decl.domain, |setting| setting.name);
            let number = self.info(key).is_some_and(|info| {
                info.kind.shape != Shape::List
                    && matches!(
                        info.kind.scalar,
                        ScalarKind::Int { .. } | ScalarKind::Float { .. }
                    )
            });
            for fact in limit.min.iter().chain(&limit.max) {
                let fault = if crate::fact::known_fact(fact).is_none() {
                    FactLimitFault::UnknownFact
                } else if !number {
                    FactLimitFault::NotANumber
                } else {
                    continue;
                };
                return Err(SettingsError::BadFactLimit {
                    setting,
                    fact,
                    fault,
                });
            }
            self.index.add_fact_limit(key, *limit);
        }
        Ok(())
    }

    /// Takes the default each module gives a key of a setting per key into the default of that
    /// key, where the resolution reads it: a read, a write and a return to the default cost
    /// nothing more. Each default passes the check of a value (its kind, its width, its
    /// choices, its bounds); a set of keys that gives defaults serves one setting, whose
    /// default is not a rule (`001-socle-du-moteur-et-reglages/198-reglages-decision-020-validation.md`).
    fn take_key_defaults(&mut self) -> Result<(), SettingsError> {
        // Each set of keys that gives defaults, with the one setting it serves.
        let mut served: Vec<(&'static str, &'static str)> = Vec::new();
        // The rank of the set of keys of the setting walked: the keys of a setting follow each
        // other from its first, where its set is found by its name, once. The rank found at
        // rank 0 holds for the keys after it because `DeclIndex::add_set` gives the settings of
        // one setting per key their numbers in a row, its first key first.
        let mut walked = None;
        for at in 0..self.settings.len() {
            let Some(key) = crate::registry::key_at(at) else {
                continue;
            };
            let decl = self.settings[at].decl;
            let (Some(keys), Some(slot)) = (decl.keys, self.settings[at].key_slot) else {
                continue;
            };
            if slot == 0 {
                walked = self.index.key_set_rank(keys);
            }
            let Some(declared) = walked.and_then(|rank| self.index.key_set(rank)) else {
                continue;
            };
            // Once per setting, at its first key: whether its set of keys gives defaults, and
            // then whether another setting is served by it already.
            if slot == 0 && declared.iter().any(|declared| declared.default.is_some()) {
                match served.iter().find(|(held, _)| *held == keys) {
                    Some(&(_, first)) => {
                        return Err(SettingsError::BadKeySet {
                            keys,
                            fault: KeySetFault::DefaultsShared {
                                first,
                                second: decl.name,
                            },
                        });
                    }
                    None => served.push((keys, decl.name)),
                }
            }
            let Some((name_key, mut value, module)) = usize::try_from(slot)
                .ok()
                .and_then(|slot| declared.get(slot))
                .and_then(|declared| {
                    let default = declared.default.as_ref()?;
                    Some((declared.key, default.value.clone(), default.module))
                })
            else {
                continue;
            };
            if decl.default.is_derived() {
                return Err(SettingsError::BadKeySet {
                    keys,
                    fault: KeySetFault::DefaultOnRule {
                        setting: decl.name,
                        key: name_key,
                    },
                });
            }
            self.check_value(key, &mut value, false)
                .map_err(|refusal| SettingsError::KeyDefaultRefused {
                    setting: decl.name,
                    key: name_key,
                    module,
                    refusal: Box::new(refusal),
                })?;
            self.settings[at].declared = value;
        }
        Ok(())
    }

    /// Links the settings: the selectors of each group, the settings and facts each rule
    /// reads, the order of the dependencies, which it returns; a cycle is refused, with its
    /// names.
    fn link(&mut self) -> Result<Vec<SettingKey>, SettingsError> {
        let count = self.settings.len();
        for at in 0..count {
            let Some(key) = crate::registry::key_at(at) else {
                continue;
            };
            if let Some(Selects::Group(group)) = self.settings[at].decl.selects {
                if self.group_selectors.iter().any(|(held, _)| *held == group) {
                    return Err(SettingsError::BadSelector(self.settings[at].decl.name));
                }
                self.group_selectors.push((group, key));
            }
        }
        for at in 0..count {
            if let GroupName::Named(group) = self.settings[at].group {
                self.settings[at].group_selector = self
                    .group_selectors
                    .iter()
                    .find(|(held, _)| *held == group)
                    .map(|(_, key)| *key);
            }
            let DefaultRule::Derived { reads, .. } = self.settings[at].decl.default else {
                continue;
            };
            let Some(key) = crate::registry::key_at(at) else {
                continue;
            };
            for read in reads {
                // A name or a family (`kit.level.*`): every setting it names is linked; a name
                // that names no setting is a fact.
                let named = self.settings_named(read);
                // A family may hold facts too (`platform.*`): it is always read as facts.
                if named.is_empty() || read.ends_with(".*") {
                    self.fact_readers.push((read, key));
                }
                for read_key in named {
                    // A family that holds the setting that reads it (`kit.level.max` reads
                    // `kit.level.*`) does not make it read itself.
                    let itself = read_key == key && read.ends_with(".*");
                    if !itself && !self.settings[at].reads_settings.contains(&read_key) {
                        self.settings[at].reads_settings.push(read_key);
                        self.settings[read_key.index()].dependents.push(key);
                    }
                }
            }
        }
        self.check_fact_cycles()?;
        self.order()
    }

    /// Ranks, in each set, its members whose default is a rule in the order of the
    /// dependencies (`topo`, from `order`): a dry run recomputes them in that order, each rule
    /// after what it reads.
    fn rank_derived_members(&mut self) {
        for at in 0..self.sets.len() {
            let mut derived: Vec<SettingKey> = self.sets[at]
                .members
                .iter()
                .copied()
                .filter(|key| {
                    self.info(*key)
                        .is_some_and(|info| info.decl.default.is_derived())
                })
                .collect();
            derived.sort_unstable_by_key(|key| self.info(*key).map_or(u32::MAX, |info| info.topo));
            self.sets[at].derived_members = derived;
        }
    }

    /// The settings `name` names: one setting, or every setting of a family (`prefix.*`).
    fn settings_named(&self, name: &str) -> Vec<SettingKey> {
        if let Lookup::Found { key, .. } = self.index.lookup(name) {
            return vec![key];
        }
        if !name.ends_with(".*") {
            return Vec::new();
        }
        (0..self.settings.len())
            .filter_map(crate::registry::key_at)
            .filter(|key| crate::fact::name_matches(name, self.name(*key)))
            .collect()
    }

    /// Refuses a cycle that runs through a derived fact: the fact reads settings (by name or
    /// by family), whose rules read, setting by setting, down to a rule that reads the fact
    /// back. The cycle is named, from the fact back to it.
    fn check_fact_cycles(&self) -> Result<(), SettingsError> {
        for &(fact, fact_reads) in &self.derived_facts {
            let reads_fact = |key: SettingKey| {
                self.info(key).is_some_and(|info| match info.decl.default {
                    DefaultRule::Derived { reads, .. } => reads
                        .iter()
                        .any(|name| crate::fact::name_matches(name, fact)),
                    _ => false,
                })
            };
            let mut seen = vec![false; self.settings.len()];
            let mut stack: Vec<(SettingKey, Vec<&'static str>)> = Vec::new();
            for read in fact_reads {
                for key in self.settings_named(read) {
                    stack.push((key, vec![fact, self.decl_name(key)]));
                }
            }
            while let Some((at, chain)) = stack.pop() {
                if reads_fact(at) {
                    let mut cycle = chain;
                    cycle.push(fact);
                    return Err(SettingsError::FactCycle(cycle));
                }
                let Some(info) = self.info(at) else {
                    continue;
                };
                if core::mem::replace(&mut seen[at.index()], true) {
                    continue;
                }
                // What the rule of `at` reads, the settings its value comes from.
                for read in &info.reads_settings {
                    let mut next = chain.clone();
                    next.push(self.decl_name(*read));
                    stack.push((*read, next));
                }
            }
        }
        Ok(())
    }

    /// The order of the dependencies: a rule after what it reads, a setting after the
    /// selector of its group. Ranks each setting, and returns the settings in that order.
    fn order(&mut self) -> Result<Vec<SettingKey>, SettingsError> {
        let count = self.settings.len();
        let mut incoming = vec![0_usize; count];
        let mut outgoing: Vec<Vec<usize>> = vec![Vec::new(); count];
        for at in 0..count {
            for read in &self.settings[at].reads_settings {
                outgoing[read.index()].push(at);
                incoming[at] += 1;
            }
            if let Some(selector) = self.settings[at].group_selector
                && selector.index() != at
            {
                outgoing[selector.index()].push(at);
                incoming[at] += 1;
            }
        }
        let mut ready: Vec<usize> = (0..count).filter(|at| incoming[*at] == 0).rev().collect();
        let mut rank = 0_u32;
        let mut sequence = Vec::with_capacity(count);
        while let Some(at) = ready.pop() {
            self.settings[at].topo = rank;
            rank += 1;
            sequence.extend(crate::registry::key_at(at));
            for &next in &outgoing[at] {
                incoming[next] -= 1;
                if incoming[next] == 0 {
                    ready.push(next);
                }
            }
        }
        match (0..count).find(|at| incoming[*at] > 0) {
            None => Ok(sequence),
            Some(start) => Err(SettingsError::DefaultCycle(
                self.cycle_from(start, &incoming),
            )),
        }
    }

    /// One cycle among the settings the order could not rank, from `start`: each of them
    /// waits on another of them, so walking back what each waits on comes back to a setting
    /// already met; the cycle runs from it. Named in the order of the dependencies (a
    /// setting before the one that reads it).
    fn cycle_from(&self, start: usize, incoming: &[usize]) -> Vec<&'static str> {
        let waits_on = |at: usize| {
            let info = &self.settings[at];
            info.reads_settings
                .iter()
                .chain(info.group_selector.iter())
                .map(|key| key.index())
                .find(|read| *read != at && incoming.get(*read).is_some_and(|left| *left > 0))
                .or_else(|| {
                    info.reads_settings
                        .iter()
                        .map(|key| key.index())
                        .find(|read| *read == at)
                })
        };
        let mut walked = vec![start];
        let mut at = start;
        while let Some(next) = waits_on(at) {
            if let Some(first) = walked.iter().position(|held| *held == next) {
                let mut cycle: Vec<&'static str> = walked[first..]
                    .iter()
                    .map(|at| self.settings[*at].decl.name)
                    .collect();
                cycle.reverse();
                return cycle;
            }
            walked.push(next);
            at = next;
        }
        walked
            .iter()
            .map(|at| self.settings[*at].decl.name)
            .collect()
    }

    /// Makes the dense stores and installs the files, in a fixed order: the project, the
    /// platforms by name, the files of profiles by path, the user, the session. The entries of
    /// a list setting the user and the session give, held with the file each comes from (a
    /// store by key keeps no path), in the order of the files: they go in once judged.
    fn install_files(
        &mut self,
        mut files: Vec<ParsedSettingsFile>,
        report: &mut FreezeReport,
    ) -> Vec<HeldList> {
        let mut held_lists = Vec::new();
        let count = self.settings.len();
        self.session = vec![None; count];
        self.user = vec![None; count];
        // One place for each list the session may pose, in the table of the files of its lists:
        // an import never grows it on the frame.
        let session_lists = self
            .settings
            .iter()
            .filter(|info| {
                info.kind.shape == Shape::List && info.decl.sources.contains(Source::Session)
            })
            .count();
        self.session_list_files.reserve_exact(session_lists);
        self.common = (0..count)
            .map(|_| Resolved::new(SettingValue::Empty, Position::Default { derived: false }))
            .collect();
        files.sort_by(|a, b| {
            (layer_rank(a.origin.layer), &a.origin.path)
                .cmp(&(layer_rank(b.origin.layer), &b.origin.path))
        });
        for file in files {
            // One file per layer that holds one: the first in the order of the paths holds, a
            // second is set aside with a note, as a second file of one platform is.
            let taken = match file.origin.layer {
                FileLayer::AllProjects => self.all_projects.origin.is_some(),
                FileLayer::Project => self.project.origin.is_some(),
                FileLayer::User => self.user_origin.is_some(),
                _ => false,
            };
            if taken {
                report.notes.push(Note {
                    code: codes::FILE_INVALID,
                    key: None,
                    message: format!(
                        "`{}` is a second file of its layer: set aside, the first one holds",
                        file.origin.path
                    )
                    .into_boxed_str(),
                });
                continue;
            }
            let mut prepared = prepare_source(&SourceSnapshot::default(), file);
            let read_errors = prepared.errors.len();
            self.validate_snapshot(prepared.layer, &mut prepared.snapshot, &mut prepared.errors);
            if prepared.layer == FileLayer::AllProjects {
                self.all_projects_errors.clone_from(&prepared.errors);
                self.all_projects_unreadable = prepared.whole_refused;
            }
            if !prepared.errors.is_empty() {
                // Each error keeps the file it comes from: two files may err at the same place.
                let path = prepared
                    .snapshot
                    .origin
                    .as_ref()
                    .map_or_else(Box::default, |origin| origin.path.clone());
                let layer = prepared.layer;
                report.read_errors.push((path.clone(), read_errors));
                report.file_errors.extend(
                    prepared
                        .errors
                        .drain(..)
                        .map(|error| (path.clone(), layer, error)),
                );
            }
            for kept in &prepared.kept {
                report.notes.push(Note {
                    code: codes::warnings::MODULE_ABSENT_KEPT,
                    key: None,
                    message: kept.name.clone(),
                });
            }
            let mut snapshot = prepared.snapshot;
            if matches!(prepared.layer, FileLayer::User | FileLayer::Session) {
                // The entries of a list setting wait for the cap, in the order of the files: no
                // setting of the registry is a list, so none of them is read before.
                let path = snapshot
                    .origin
                    .as_ref()
                    .map_or_else(Box::default, |origin| origin.path.clone());
                let session = prepared.layer == FileLayer::Session;
                let lists = snapshot.values.extract_if(.., |(key, _)| {
                    self.info(*key)
                        .is_some_and(|info| info.kind.shape == Shape::List)
                });
                held_lists.extend(lists.map(|(key, entry)| HeldList {
                    session,
                    key,
                    path: path.clone(),
                    entry,
                }));
            }
            match prepared.layer {
                FileLayer::AllProjects => self.all_projects = snapshot,
                FileLayer::Project => self.project = snapshot,
                FileLayer::Platform(name) => {
                    if self.platforms.iter().any(|held| held.name == name) {
                        report.notes.push(Note {
                            code: codes::PLATFORM_EXISTS,
                            key: None,
                            message: Box::from(name.as_str()),
                        });
                        continue;
                    }
                    self.platforms.push(crate::registry::PlatformState {
                        name,
                        snapshot,
                        rank: None,
                        applies: false,
                    });
                }
                FileLayer::EngineProfiles | FileLayer::ProjectProfiles => {
                    self.profile_files.push((prepared.layer, snapshot));
                }
                FileLayer::User => {
                    self.user_origin = snapshot.origin.take();
                    fill_dense(&mut self.user, snapshot);
                }
                FileLayer::Session => fill_dense(&mut self.session, snapshot),
                FileLayer::Scene(_) | FileLayer::UserProfile(_) => report.notes.push(Note {
                    code: codes::FILE_INVALID,
                    key: None,
                    message: Box::from(
                        "a scene or a user profile comes with its world or its profile",
                    ),
                }),
            }
        }
        self.platforms
            .sort_by(|a, b| a.name.as_str().cmp(b.name.as_str()));
        held_lists
    }

    /// Refuses each list a file gave past the cap of every list resolved, with the code and the
    /// message of a refused entry, at its place, naming its own file: the files were judged at
    /// the most the cap admits, before it was resolved. `held_lists`, the entries of a list
    /// setting of the user and of the session, go in in the order of their files, each judged in
    /// its own: one refused leaves the entry of a file before it, as a launch always did.
    fn refuse_lists_past_cap(&mut self, held_lists: Vec<HeldList>, report: &mut FreezeReport) {
        let cap = self.own.max_list_items;
        self.refuse_held_lists(cap, &mut report.file_errors, false);
        for mut list in held_lists {
            if entry_past_cap(&list.entry.value, cap) {
                let error = list_refusal(&self.index, list.key, list.entry.origin);
                let layer = if list.session {
                    FileLayer::Session
                } else {
                    FileLayer::User
                };
                report.file_errors.push((list.path, layer, error));
                if !list.session {
                    remember_refused(&mut self.user_refused_lists, list.key);
                }
                continue;
            }
            let store = if list.session {
                // The file of a list of the session, which its store by key does not keep.
                set_list_file(&mut self.session_list_files, list.key, &mut list.path);
                &mut self.session
            } else {
                &mut self.user
            };
            if let Some(slot) = store.get_mut(list.key.index()) {
                *slot = Some(list.entry);
            }
        }
    }

    /// Refuses, in every layer the registry holds, each list past `cap`: the project, the file for
    /// all the projects, the platforms, the files of profiles and the profiles compiled from them, the player, the
    /// session and its entries aimed at a world, an output or a user profile, born or not, and
    /// in each live context its scene or the file of its user profile. Each refusal goes to
    /// `refused` with the file of its entry (none for a value a command or the command line
    /// gave), with the code and the message of an entry the registry refuses; the setting of a
    /// list of the player or of a user profile refused is kept for the next write of its file.
    /// With `marks`, each setting refused is marked where its entry reached: it falls to the
    /// next source in the same pass. The one judgment of the layers at a cap, the freeze's and
    /// that of a swap that lowers the cap; a pass over their entries, linear in their items.
    pub(crate) fn refuse_held_lists(&mut self, cap: u32, refused: &mut RefusedLines, marks: bool) {
        let common = refused.len();
        let index = &self.index;
        let leaving = &mut self.leaving;
        let snapshots = core::iter::once((FileLayer::Project, &mut self.project))
            .chain(
                self.platforms
                    .iter_mut()
                    .map(|platform| (FileLayer::Platform(platform.name), &mut platform.snapshot)),
            )
            .chain(
                self.profile_files
                    .iter_mut()
                    .map(|(layer, snapshot)| (*layer, snapshot)),
            );
        for (layer, snapshot) in snapshots {
            refuse_in_snapshot(index, (layer, snapshot), cap, refused, leaving);
        }
        // The file for all the projects: its refusals are said on its row too, kept with the
        // faults of its reading (`001-socle-du-moteur-et-reglages/227-reglages-decision-049-la-source-global-telle-que-le-lot-lecrit.md`).
        let all_projects = refused.len();
        refuse_in_snapshot(
            index,
            (FileLayer::AllProjects, &mut self.all_projects),
            cap,
            refused,
            leaving,
        );
        self.all_projects_errors.extend(
            refused[all_projects..]
                .iter()
                .map(|(_, _, error)| error.clone()),
        );
        // The profiles compiled from the files: each value names the file it is written in.
        for profile in self.book.profiles_mut() {
            let files = &profile.files;
            refuse_lists_in(
                index,
                &mut profile.values,
                cap,
                |(_, entry)| crate::registry::profiles::profile_file(files, entry.file),
                (refused, leaving),
            );
        }
        // The player names its file; a list of the session read from a file names it by the
        // table of the lists of the session.
        let player = refused.len();
        let user_file = self.user_origin.as_ref().map(|origin| &*origin.path);
        refuse_in_store(
            index,
            (FileLayer::User, &mut self.user),
            cap,
            |_| user_file,
            (refused, leaving),
        );
        for (_, _, error) in &refused[player..] {
            if let Some(key) = error.key {
                remember_refused(&mut self.user_refused_lists, key);
            }
        }
        let session_files = &self.session_list_files;
        refuse_in_store(
            index,
            (FileLayer::Session, &mut self.session),
            cap,
            |key| crate::registry::sorted_get(session_files, key).map(|path| &**path),
            (refused, leaving),
        );
        // The command line aimed at a context not born yet.
        refuse_lists_in(
            index,
            &mut self.deferred,
            cap,
            |_| (Box::default(), FileLayer::Session),
            (refused, leaving),
        );
        if marks {
            for (_, _, error) in &refused[common..] {
                if let Some(key) = error.key {
                    self.mark_everywhere(key);
                }
            }
        }
        // Each live context: its scene or the file of its profile, and its entries of the
        // session, which a command or the command line gave.
        let contexts = (0..self.tracks.len())
            .map(Ctx::Track)
            .chain((0..self.outputs.len()).map(Ctx::Output))
            .chain((0..self.users.len()).map(Ctx::User));
        for ctx in contexts {
            let index = &self.index;
            let leaving = &mut self.leaving;
            let Some(context) = (match ctx {
                Ctx::Track(at) => self.tracks.get_mut(at),
                Ctx::Output(at) => self.outputs.get_mut(at),
                Ctx::User(at) => self.users.get_mut(at),
                Ctx::Common => None,
            }) else {
                continue;
            };
            let first = refused.len();
            let own_layer = context.name.own_layer();
            refuse_in_snapshot(index, (own_layer, &mut context.own), cap, refused, leaving);
            if matches!(ctx, Ctx::User(_)) {
                for (_, _, error) in &refused[first..] {
                    if let Some(key) = error.key {
                        remember_refused(&mut context.refused_lists, key);
                    }
                }
            }
            refuse_lists_in(
                index,
                &mut context.session,
                cap,
                |_| (Box::default(), FileLayer::Session),
                (refused, leaving),
            );
            if marks {
                for (_, _, error) in &refused[first..] {
                    if let Some(key) = error.key {
                        self.mark(key, ctx);
                    }
                }
            }
        }
    }

    /// Writes the command line into the session, in the order of the arguments; an entry
    /// aimed at a world, an output or a profile waits for it to be born.
    fn take_command_line(&mut self, arguments: &[CommandLineSetting]) -> Result<(), SettingsError> {
        for argument in arguments {
            let refused = |refusal| SettingsError::CommandLine {
                argument: argument.argument,
                refusal: Box::new(refusal),
                suggested: Vec::new(),
            };
            let unknown = |text: &str| {
                let refusal = self.unknown(text);
                let suggested = match &refusal {
                    Refusal::Unknown { suggestions } => suggestions
                        .iter()
                        .map(|key| Box::from(self.name(key)))
                        .collect(),
                    _ => Vec::new(),
                };
                SettingsError::CommandLine {
                    argument: argument.argument,
                    refusal: Box::new(refusal),
                    suggested,
                }
            };
            let (name, address) = split_address(&argument.target).map_err(|_| {
                match self.address_refusal(&argument.target) {
                    Some(refusal) => refused(refusal),
                    None => unknown(&argument.target),
                }
            })?;
            let key = match self.index.lookup(name) {
                Lookup::Found { key, .. } => key,
                Lookup::ModuleAbsent(module) => {
                    return Err(refused(Refusal::ModuleAbsent { module }));
                }
                Lookup::Unknown => return Err(unknown(name)),
            };
            let Some(info) = self.info(key) else {
                continue;
            };
            let decl = info.decl;
            // Fixed by the build, it has no source: the refusal says how to change it.
            if matches!(decl.takes_effect, TakesEffect::Build { .. }) {
                return Err(refused(Refusal::BuildTime));
            }
            if !decl.sources.contains(Source::Session) {
                return Err(refused(Refusal::SourceNotAllowed {
                    allowed: decl.sources,
                }));
            }
            if is_shipped(self.profile) && decl.writer == crate::decl::Writer::Author {
                return Err(refused(Refusal::NotWritableByPlayer));
            }
            let wanted = match address {
                Address::Common => None,
                Address::Track(_) => Some((Scope::Track, Refusal::NotPerTrack)),
                Address::Output(_) => Some((Scope::Output, Refusal::NotPerOutput)),
                Address::User(_) => Some((Scope::User, Refusal::NotPerUser)),
            };
            if let Some((scope, refusal)) = wanted
                && decl.scope != scope
            {
                return Err(refused(refusal));
            }
            let value = match &argument.value {
                EntryValue::Auto if !decl.default.is_derived() => {
                    return Err(refused(Refusal::WrongType {
                        expected: info.kind,
                    }));
                }
                EntryValue::Auto => EntryValue::Auto,
                // Its kind, its width, its bounds now; the profile it chooses, the limits of
                // the device and the check of its set once the files are shaped
                // (`check_command_line`).
                EntryValue::Value(value) => {
                    let mut value = value.clone();
                    self.check_value(key, &mut value, false).map_err(refused)?;
                    EntryValue::Value(value)
                }
            };
            let entry = SourceEntry {
                value,
                origin: ValueOrigin::Argument(argument.argument),
            };
            if address == Address::Common {
                if let Some(slot) = self.session.get_mut(key.index()) {
                    *slot = Some(entry);
                }
            } else {
                self.deferred.push((address, key, entry));
            }
        }
        Ok(())
    }

    /// Checks the values of the command line as a command is checked, once the files are
    /// shaped: the profile a selector chooses exists, the value lies within the limits of the
    /// device, its set accepts the combination.
    fn check_command_line(&mut self) -> Result<(), SettingsError> {
        for at in 0..self.session.len() {
            if let Some(key) = crate::registry::key_at(at) {
                let entry = self.session[at].clone();
                self.check_argument(key, entry, true)?;
            }
        }
        // The arguments aimed at a world, an output or a user profile not born yet: checked
        // the same against the limits of the device; the check of their set waits for the
        // context, whose birth judges its own lines on its own structure.
        for at in 0..self.deferred.len() {
            let (_, key, entry) = &self.deferred[at];
            let (key, entry) = (*key, entry.clone());
            self.check_argument(key, Some(entry), false)?;
        }
        Ok(())
    }

    /// Opens the judgment of the sets with a check, fixed for the life of the registry, and
    /// judges each on its resolved structure, every source in place
    /// (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/166-reglages-faits-machines-inconnues-et-limi.md`
    /// §3.8, step 7;
    /// `001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
    /// point 40): the judgment that runs at each change after the freeze. Here nothing arrives: a
    /// refused combination loses the line of its strongest source, the last written in it, and the
    /// registry resolves again; each refusal is an error at its place in its file. A set its
    /// defaults alone break is a fault of its declaration, said once.
    fn judge_at_freeze(&mut self, report: &mut FreezeReport) {
        self.judging.on = self.sets.iter().any(|state| state.decl.check.is_some());
        self.note_all_judged(Ctx::Common, None);
        // The path of a pass
        // (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`,
        // point 47 (d), (e)): a line that leaves is marked, what it reaches alone is resolved
        // again, and each set that a new value reaches is judged again.
        while let Some(removed) = self.judge_step() {
            if removed.everywhere {
                self.mark_everywhere(removed.key);
            } else {
                self.mark(removed.key, removed.ctx);
            }
            self.resettle();
        }
        self.refresh_own();
        report.file_errors.append(&mut self.judging.errors);
        while let Some((_, type_name)) = self.next_unmended() {
            report.notes.push(Note {
                code: codes::INVALID_COMBINATION,
                key: None,
                message: format!(
                    "{type_name}: its defaults break the check of the set, which no line mends"
                )
                .into_boxed_str(),
            });
        }
    }

    /// Checks the value of `entry` for `key` when it comes from the command line; with
    /// `common`, the check of its set too, on the common structure.
    fn check_argument(
        &mut self,
        key: SettingKey,
        entry: Option<SourceEntry>,
        common: bool,
    ) -> Result<(), SettingsError> {
        let Some(SourceEntry {
            value: EntryValue::Value(mut value),
            origin: ValueOrigin::Argument(argument),
        }) = entry
        else {
            return Ok(());
        };
        let checked = if common {
            self.check_value(key, &mut value, true)
        } else {
            self.check_written(key, crate::registry::Ctx::Common, &mut value)
        };
        checked.map_err(|refusal| SettingsError::CommandLine {
            argument,
            refusal: Box::new(refusal),
            suggested: Vec::new(),
        })
    }

    /// Ranks the settings of each scope in the order of the dependencies, once: a context is
    /// born in that order.
    fn order_scopes(&mut self, order: &[SettingKey]) {
        for (rank, scoped) in self.scoped_order.iter_mut().enumerate() {
            *scoped = order
                .iter()
                .copied()
                .filter(|key| {
                    self.settings.get(key.index()).is_some_and(|info| {
                        crate::registry::scope_rank(info.decl.scope) == Some(rank)
                    })
                })
                .collect();
        }
    }

    /// Resolves the settings of the registry alone, writes their reference and reads them
    /// back: the command line and the shaping of the files read them.
    fn settle_own(&mut self, order: &[SettingKey]) {
        let Some(own) = self.own_rank else {
            return;
        };
        for &key in order {
            if self
                .settings
                .get(key.index())
                .is_some_and(|info| info.set == own)
            {
                self.resolve_common(key);
            }
        }
        if let Some(state) = self.sets.get_mut(own) {
            fill_reference(state, &self.settings, &self.common);
        }
        self.refresh_own();
    }

    /// Resolves every setting in the common context, writes the references, and reads the
    /// settings of the registry back.
    fn settle(&mut self, order: &[SettingKey]) {
        self.resolve_all(order);
        self.fill_references();
        self.refresh_own();
    }

    /// Resolves every setting in the common context, in `order`, that of the dependencies:
    /// the selectors first, so that a setting a profile gives reads the profile chosen.
    fn resolve_all(&mut self, order: &[SettingKey]) {
        for &key in order {
            if self
                .settings
                .get(key.index())
                .is_some_and(|info| info.decl.selects.is_some())
            {
                self.resolve_common(key);
            }
        }
        for &key in order {
            self.resolve_common(key);
        }
    }

    /// Resolves `key` in the common context.
    fn resolve_common(&mut self, key: SettingKey) {
        let mut leaving = core::mem::take(&mut self.leaving);
        let fresh = self.resolve(key, Ctx::Common, &mut leaving);
        self.leaving = leaving;
        if let Some(held) = self.common.get_mut(key.index()) {
            *held = fresh;
        }
    }

    /// Reads the settings of the registry from its own resolution.
    pub(crate) fn refresh_own(&mut self) {
        let Some(rank) = self.own_rank else {
            return;
        };
        let Some(state) = self.sets.get(rank) else {
            return;
        };
        let reflected: &dyn Reflect = &*state.reference;
        if let Some(own) = value_as::<RegistrySettings>(reflected) {
            self.own = own.clone();
        }
    }

    /// Writes the resolved values into the references of the sets.
    fn fill_references(&mut self) {
        for state in &mut self.sets {
            fill_reference(state, &self.settings, &self.common);
        }
    }
}

/// Writes the resolved common values of its members into the reference of `state`.
fn fill_reference(state: &mut SetState, settings: &[SettingInfo], common: &[Resolved]) {
    for key in &state.members {
        let (Some(info), Some(held)) = (settings.get(key.index()), common.get(key.index())) else {
            continue;
        };
        // A resolved value is of the kind of its setting: the write cannot miss.
        let written = write_at(
            &mut *state.reference,
            info.field,
            info.key_slot,
            &held.value,
        );
        debug_assert!(written.is_ok(), "{RESOLVED_VALUE_FITS}");
    }
}

/// The value of the setting `name` before the freeze, as the registry resolves it from the
/// sources written so far: the strongest written value, read only in the layers the setting
/// declares in its sources — the command line `command_line` (into the session, its last
/// value), then the files `files` in the order the registry installs them (the files of the
/// session by their path, the last that writes it winning; in one file, the first entry of a
/// key) — else its declared default, its rule played on `facts`; `auto` written is its rule.
/// The files of the platforms and of the profiles, chosen at the freeze, are not read. What a
/// host reads before the freeze to find its files; `None` for a name `index` does not know.
pub fn value_before_freeze(
    index: &DeclIndex,
    files: &[ParsedSettingsFile],
    command_line: &[CommandLineSetting],
    facts: &FactSet,
    name: &str,
) -> Option<SettingValue> {
    let Lookup::Found { key, .. } = index.lookup(name) else {
        return None;
    };
    let decl = index.decl(key)?;
    let on_line = || {
        command_line
            .iter()
            .rev()
            .find(|setting| &*setting.target == name)
            .map(|setting| &setting.value)
            .filter(|_| decl.sources.contains(Source::Session))
    };
    // The file the registry installs last among those that write the key: nothing allocated.
    let in_files = || {
        files
            .iter()
            .filter(|file| {
                let source = match file.origin.layer {
                    FileLayer::AllProjects => Source::AllProjects,
                    FileLayer::Project => Source::Project,
                    FileLayer::User => Source::User,
                    FileLayer::Session => Source::Session,
                    _ => return false,
                };
                decl.sources.contains(source)
            })
            .filter_map(|file| {
                file.values
                    .iter()
                    .find(|entry| entry.key == key)
                    .map(|entry| (file, &entry.value))
            })
            .max_by(|(a, _), (b, _)| {
                (layer_rank(a.origin.layer), &a.origin.path)
                    .cmp(&(layer_rank(b.origin.layer), &b.origin.path))
            })
            .map(|(_, value)| value)
    };
    if let Some(EntryValue::Value(value)) = on_line().or_else(in_files) {
        return Some(value.clone());
    }
    let (set, field) = index.location(key)?;
    Some(match decl.default {
        DefaultRule::Derived { rule, reads } => rule(&FactView::of_facts(facts, reads)),
        DefaultRule::Fixed | DefaultRule::ByHost | DefaultRule::Built { .. } => {
            (set.new_default)(&index.host()?).read(field)
        }
    })
}

/// The rank of a layer in the order files are installed.
fn layer_rank(layer: FileLayer) -> u8 {
    /// The layers, in the order files are installed: the rank of each is its place.
    #[derive(Clone, Copy)]
    enum Rank {
        AllProjects,
        Project,
        Platform,
        EngineProfiles,
        ProjectProfiles,
        User,
        UserProfile,
        Scene,
        Session,
    }
    (match layer {
        FileLayer::AllProjects => Rank::AllProjects,
        FileLayer::Project => Rank::Project,
        FileLayer::Platform(_) => Rank::Platform,
        FileLayer::EngineProfiles => Rank::EngineProfiles,
        FileLayer::ProjectProfiles => Rank::ProjectProfiles,
        FileLayer::User => Rank::User,
        FileLayer::UserProfile(_) => Rank::UserProfile,
        FileLayer::Scene(_) => Rank::Scene,
        FileLayer::Session => Rank::Session,
    }) as u8
}

/// The entry of a list setting a file of the player or of the session gave, and that file
/// (its store, by key, keeps no path): held at the freeze until the cap is resolved.
struct HeldList {
    /// Of the session; of the player otherwise.
    session: bool,
    /// Its setting.
    key: SettingKey,
    /// Its file.
    path: Box<str>,
    /// The entry.
    entry: SourceEntry,
}

/// An entry a layer holds, with its setting: what the judgment at a cap reads of it.
trait HeldEntry {
    /// Its setting.
    fn key(&self) -> SettingKey;
    /// Its value.
    fn value(&self) -> &EntryValue;
    /// Where it was posed.
    fn origin(&self) -> ValueOrigin;
    /// Its value, taken out as it leaves.
    fn into_value(self) -> EntryValue;
}

impl HeldEntry for (SettingKey, SourceEntry) {
    fn key(&self) -> SettingKey {
        self.0
    }
    fn value(&self) -> &EntryValue {
        &self.1.value
    }
    fn origin(&self) -> ValueOrigin {
        self.1.origin
    }
    fn into_value(self) -> EntryValue {
        self.1.value
    }
}

impl HeldEntry for (SettingKey, crate::registry::profiles::ProfileEntry) {
    fn key(&self) -> SettingKey {
        self.0
    }
    fn value(&self) -> &EntryValue {
        &self.1.value
    }
    fn origin(&self) -> ValueOrigin {
        self.1.origin
    }
    fn into_value(self) -> EntryValue {
        self.1.value
    }
}

impl HeldEntry for (Address, SettingKey, SourceEntry) {
    fn key(&self) -> SettingKey {
        self.1
    }
    fn value(&self) -> &EntryValue {
        &self.2.value
    }
    fn origin(&self) -> ValueOrigin {
        self.2.origin
    }
    fn into_value(self) -> EntryValue {
        self.2.value
    }
}

/// Takes out of `entries` each list past `cap`, the others kept in their order. Each one goes
/// to `refused` with the file and the layer `file_of` names for it, and its value to `leaving`,
/// to be freed off the frame.
fn refuse_lists_in<E: HeldEntry>(
    index: &DeclIndex,
    entries: &mut Vec<E>,
    cap: u32,
    file_of: impl Fn(&E) -> (Box<str>, FileLayer),
    (refused, leaving): (&mut RefusedLines, &mut Vec<SettingValue>),
) {
    for entry in entries.extract_if(.., |entry| entry_past_cap(entry.value(), cap)) {
        let error = list_refusal(index, entry.key(), entry.origin());
        let (file, layer) = file_of(&entry);
        refused.push((file, layer, error));
        if let EntryValue::Value(value) = entry.into_value() {
            crate::registry::release_into(value, leaving);
        }
    }
}

/// Takes out of `snapshot`, the source of `layer`, each list past `cap`, an error of its file
/// each (`refuse_lists_in`).
fn refuse_in_snapshot(
    index: &DeclIndex,
    (layer, snapshot): (FileLayer, &mut SourceSnapshot),
    cap: u32,
    refused: &mut RefusedLines,
    leaving: &mut Vec<SettingValue>,
) {
    let file = snapshot.origin.as_ref().map(|origin| &*origin.path);
    refuse_lists_in(
        index,
        &mut snapshot.values,
        cap,
        |(_, entry)| (file_of(entry.origin, file), layer),
        (refused, leaving),
    );
}

/// Takes out of `store`, a source by key, each list past `cap` (`refuse_lists_in`); `file`
/// gives the file a setting's entry read from a file comes from.
fn refuse_in_store<'f>(
    index: &DeclIndex,
    (layer, store): (FileLayer, &mut [Option<SourceEntry>]),
    cap: u32,
    file: impl Fn(SettingKey) -> Option<&'f str>,
    (refused, leaving): (&mut RefusedLines, &mut Vec<SettingValue>),
) {
    for (at, slot) in store.iter_mut().enumerate() {
        let (Some(key), Some(entry)) = (crate::registry::key_at(at), slot.as_ref()) else {
            continue;
        };
        if !entry_past_cap(&entry.value, cap) {
            continue;
        }
        refused.push((
            file_of(entry.origin, file(key)),
            layer,
            list_refusal(index, key, entry.origin),
        ));
        if let Some(SourceEntry {
            value: EntryValue::Value(value),
            ..
        }) = slot.take()
        {
            crate::registry::release_into(value, leaving);
        }
    }
}

/// The file an entry posed at `origin` names: `file` for a line of a file, none for a value a
/// command or the command line gave.
fn file_of(origin: ValueOrigin, file: Option<&str>) -> Box<str> {
    match (origin, file) {
        (ValueOrigin::File(_), Some(file)) => Box::from(file),
        _ => Box::default(),
    }
}

/// The error of the entry of `key` posed at `origin`, a list past the cap of every list: the
/// code and the message of an entry the registry refuses, at its place.
fn list_refusal(index: &DeclIndex, key: SettingKey, origin: ValueOrigin) -> FileError {
    FileError::of_entry(
        codes::LIST_TOO_LONG,
        origin.place(),
        Box::from(index.name(key)),
        Some(key),
    )
}

/// Keeps `key` among the settings whose list a file of the player gave and the registry
/// refused for the cap, once.
pub(crate) fn remember_refused(refused: &mut Vec<SettingKey>, key: SettingKey) {
    if !refused.contains(&key) {
        refused.push(key);
    }
}

/// Sets `path` as the file the list of the session of `key` comes from: it moves into the
/// table, and the path it replaces, if any, takes its place in `path`; nothing is copied. The
/// freeze reserved a place for each list the session may pose: nothing grows the table.
pub(crate) fn set_list_file(
    files: &mut Vec<(SettingKey, Box<str>)>,
    key: SettingKey,
    path: &mut Box<str>,
) {
    match files.binary_search_by_key(&key, |(held, _)| *held) {
        Ok(at) => core::mem::swap(&mut files[at].1, path),
        Err(at) => files.insert(at, (key, core::mem::take(path))),
    }
}

/// Fills a dense store from a snapshot.
fn fill_dense(store: &mut [Option<SourceEntry>], snapshot: SourceSnapshot) {
    for (key, entry) in snapshot.values {
        if let Some(slot) = store.get_mut(key.index()) {
            *slot = Some(entry);
        }
    }
}

/// Checks a selector: a group selector holds a name and is not of its own group; a free one
/// is a boolean.
fn check_selector(
    setting: &'static SettingDecl,
    kind: SettingKind,
    group: GroupName,
) -> Result<(), SettingsError> {
    let (scalar, own_group) = match setting.selects {
        None => return Ok(()),
        Some(Selects::Group(selected)) => (ScalarKind::Name, group == GroupName::Named(selected)),
        Some(Selects::Free(_)) => (ScalarKind::Bool, false),
    };
    let wanted = SettingKind {
        scalar,
        shape: Shape::One,
    };
    if kind == wanted && !own_group && setting.scope == Scope::Global {
        Ok(())
    } else {
        Err(SettingsError::BadSelector(setting.name))
    }
}

/// The kind of a setting: that of its field, or, for a setting per key, that of one key,
/// a scalar (a write of a key at step 1c allocates nothing).
fn kind_of(setting: &SettingDecl, leaf: &'static FieldDesc) -> Option<SettingKind> {
    let kind = SettingKind::of_field(leaf)?;
    match setting.keys {
        None => Some(kind),
        Some(_) if kind.shape == Shape::List && kind.scalar != ScalarKind::Text => {
            Some(SettingKind {
                scalar: kind.scalar,
                shape: Shape::One,
            })
        }
        Some(_) => None,
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::{comment_end, literal_at};

    use super::*;

    /// The beginnings of the names the derivation keeps from the file for all the projects, read
    /// from its source: `t3dd_settings_macros` exports macros only, so the two lists are one by
    /// this comparison (`001-socle-du-moteur-et-reglages/227-reglages-decision-049-la-source-global-telle-que-le-lot-lecrit.md`, point 15).
    #[test]
    fn the_derivation_and_the_freeze_keep_the_same_settings_from_all_projects() {
        const EXPAND: &str = include_str!("../../../t3dd_settings_macros/src/expand.rs");
        let start = EXPAND
            .find("const NEVER_ALL_PROJECTS")
            .unwrap_or_else(|| panic!("the list of the derivation"));
        assert_eq!(first_texts_of_items(&EXPAND[start..]), NEVER_ALL_PROJECTS);
    }

    /// The first text of each item `( … )` of the list `[ … ]` the constant `code` begins with is
    /// given, after its `=` (its type holds brackets too), as written, its escapes kept: its texts
    /// and its comments passed over, so that a bracket, a parenthesis or a `];` written inside one
    /// is no part of the list.
    fn first_texts_of_items(code: &str) -> Vec<&str> {
        let mut texts = Vec::new();
        let mut depth = 0_usize;
        let mut wanted = false;
        let mut at = code.find('=').map_or(code.len(), |equals| equals + 1);
        while let Some(sign) = code.as_bytes().get(at) {
            if let Some(end) = comment_end(code, at) {
                at = end;
                continue;
            }
            if let Some(literal) = literal_at(code, at) {
                at = literal.end;
                if let Some(text) = literal.text.filter(|_| wanted) {
                    texts.extend(code.get(text));
                    wanted = false;
                }
                continue;
            }
            at += 1;
            match sign {
                b'[' | b'(' => {
                    depth += 1;
                    wanted = *sign == b'(' && depth == 2;
                }
                b']' | b')' => {
                    depth = depth.saturating_sub(1);
                    if depth == 0 && *sign == b']' {
                        break;
                    }
                }
                _ => {}
            }
        }
        texts
    }

    #[test]
    fn the_items_of_a_list_are_read_through_strings_and_comments() {
        let code = "const X: &[(&str, &str)] = &[\n    // a (comment] with ];\n    /* (\"no\", ]; */\n    (\"a.\", \"why (one]\"),\n    (\"b\\\"c.\", \"];\"),\n];\nconst Y: &[&str] = &[\"z\"];";
        assert_eq!(first_texts_of_items(code), ["a.", "b\\\"c."]);
    }

    #[test]
    fn slow_freeze_names_each_step_and_its_time() {
        let mut steps = [
            ("declarations", 2 * NS_PER_MS),
            ("files", 80 * NS_PER_MS + 250 * NS_PER_US),
            ("first resolution", 3 * NS_PER_MS),
            ("command line", 0),
            ("reshape", NS_PER_MS),
            ("resolution", 15 * NS_PER_MS),
            ("notes", 0),
        ];
        // The steps add up to the whole, to the microsecond.
        let spent = steps.iter().map(|(_, ns)| ns).sum();
        assert_eq!(
            freeze_warning(10_000, spent, &mut steps),
            "the freeze of 10000 settings took 101.250 ms: files 80.250 ms, resolution 15.000 \
             ms, first resolution 3.000 ms, declarations 2.000 ms, reshape 1.000 ms, command \
             line 0.000 ms, notes 0.000 ms"
        );
    }
}
