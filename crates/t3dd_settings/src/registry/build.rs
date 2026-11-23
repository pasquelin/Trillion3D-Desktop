//! Building the registry, before the first frame: the sets declared, the facts gathered, the
//! files read, the command line, then the freeze and the first resolution
//! (`docs/design/reglages.md` §3.3, §3.6, §3.12, §5).

use core::fmt;
use std::collections::BinaryHeap;

use t3dd_base::{
    FieldPath, HostKind, HostProfile, KnownModule, ModuleName, MonotonicClock, NameKey,
};
use t3dd_collections::FastMap;
use t3dd_reflect::{FieldDesc, Reflect, TypeDesc, value_as};

use crate::address::{Address, split_address};
use crate::codes;
use crate::decl::{
    DefaultContext, DefaultRule, FieldBits, GroupName, MachineRule, OnlyIn, Scope, Selects,
    SettingDecl, SettingSetDecl, Source, TakesEffect,
};
use crate::fact::FactSet;
use crate::index::{DeclIndex, IndexRefusal, Lookup, SettingKey};
use crate::own::RegistrySettings;
use crate::registry::kind::{ScalarKind, SettingKind, Shape};
use crate::registry::profiles::ProfileBook;
use crate::registry::types::{Note, Position, Refusal};
use crate::registry::{
    Ctx, ModuleState, Resolved, SetState, SettingInfo, SettingsRegistry, own_set, read_at,
    scope_rank, write_at,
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
    /// A value of the command line refused, with the rank of its argument.
    CommandLine {
        /// The rank of the argument.
        argument: u32,
        /// What blocked.
        refusal: Refusal,
    },
    /// A world that is not live.
    UnknownTrack(t3dd_base::TrackId),
    /// A value imposed on a setting that is not `simulation` per world, or of the wrong kind.
    NotSimulation(&'static str),
}

impl SettingsError {
    /// The stable code of the domain `setting`, when the error has one.
    pub fn code(&self) -> Option<t3dd_base::ErrorCode> {
        match self {
            Self::FactCycle(_) => Some(codes::FACT_CYCLE),
            Self::DefaultCycle(_) => Some(codes::DEFAULT_CYCLE),
            Self::CommandLine { refusal, .. } => refusal.code(),
            Self::UnknownTrack(_) => Some(codes::UNKNOWN_TRACK),
            Self::NotSimulation(_) => Some(codes::SOURCE_NOT_ALLOWED),
            Self::BadName(_) | Self::Duplicate(_) | Self::OutsideDomain(_) => Some(codes::UNKNOWN),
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
            Self::CommandLine { argument, refusal } => {
                write!(f, "argument {argument} refused: {refusal:?}")
            }
            Self::UnknownTrack(track) => write!(f, "no live track {track}"),
            Self::NotSimulation(name) => {
                write!(
                    f,
                    "`{name}` is not a `simulation` setting per world, or its value is not of its kind"
                )
            }
        }
    }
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
    /// The errors of the files, each at its place.
    pub file_errors: Vec<FileError>,
}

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
    key_sets: Vec<(&'static str, Vec<NameKey>)>,
    files: Vec<ParsedSettingsFile>,
    command_line: Vec<CommandLineSetting>,
    error: Option<SettingsError>,
}

/// The module that declares the settings of the registry itself.
const REGISTRY_MODULE: ModuleName = ModuleName("setting");

impl SettingsBuilder {
    /// A builder for the host `host`, of profile `profile`, with the directory of the known
    /// modules (to say `module_absent` of a domain of a module not taken). The settings of the
    /// registry itself are declared already.
    pub fn new(directory: &'static [KnownModule], host: HostKind, profile: HostProfile) -> Self {
        let mut builder = Self {
            host,
            profile,
            directory,
            index: DeclIndex::new(directory),
            sets: Vec::new(),
            facts: FactSet::new(),
            derived_facts: Vec::new(),
            key_sets: Vec::new(),
            files: Vec::new(),
            command_line: Vec::new(),
            error: None,
        };
        if let Err(error) = builder.add_set(REGISTRY_MODULE, own_set()) {
            builder.error = Some(error);
        }
        builder
    }

    /// Declares the set `set` of the module `module`. A setting `only_in` development or test
    /// does not exist in a shipped game.
    pub fn add_set(
        &mut self,
        module: ModuleName,
        set: &'static SettingSetDecl,
    ) -> Result<(), SettingsError> {
        self.check_domain(module, set)?;
        for setting in set.settings {
            check_declaration(setting, set.domain)?;
        }
        let shipped = is_shipped(self.profile);
        let keep = move |setting: &SettingDecl| !shipped || setting.only_in == OnlyIn::All;
        if let Some(setting) = set.settings.iter().find(|setting| {
            setting
                .keys
                .is_some_and(|name| !self.key_sets.iter().any(|(held, _)| *held == name))
        }) {
            return Err(SettingsError::UnknownKeySet(setting.name));
        }
        let key_sets = &self.key_sets;
        let keys_of = |name: &str| {
            key_sets
                .iter()
                .find(|(held, _)| *held == name)
                .map_or_else(Vec::new, |(_, keys)| keys.clone())
        };
        let keys =
            self.index
                .add_set(module, set, keep, keys_of)
                .map_err(|refusal| match refusal {
                    IndexRefusal::BadName(name) => SettingsError::BadName(name),
                    IndexRefusal::Duplicate(name) => SettingsError::Duplicate(name),
                })?;
        self.sets.push((module, set, keys));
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
    /// per key of this set gets one setting per key, in this order. Declared before the sets
    /// that use it; declared again, it keeps its first keys.
    pub fn declare_keys(&mut self, name: &'static str, keys: &[NameKey]) {
        if !self.key_sets.iter().any(|(held, _)| *held == name) {
            self.key_sets.push((name, keys.to_vec()));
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
        let context = DefaultContext {
            host: self.host,
            profile: self.profile,
        };
        let mut registry = SettingsRegistry::empty(self.profile, self.index);
        registry.derived_facts = self.derived_facts;
        registry.facts = self.facts;
        for (module, decl, keys) in self.sets {
            registry.declare(module, decl, &keys, &context)?;
        }
        registry.link()?;
        let mut report = FreezeReport::default();
        registry.install_files(self.files, &mut report);
        // The settings of the registry first: the profiles and the limits read them.
        registry.resolve_all();
        registry.fill_references();
        registry.refresh_own();
        report.notes.extend(registry.reshape());
        registry.resolve_all();
        registry.fill_references();
        registry.refresh_own();
        registry.take_command_line(&self.command_line)?;
        registry.resolve_all();
        registry.fill_references();
        registry.refresh_own();
        for (at, held) in registry.common.iter().enumerate() {
            if held.derived_clamped
                && let Some(key) = crate::registry::key_at(at)
            {
                report.notes.push(Note {
                    code: codes::warnings::DERIVED_OUT_OF_BOUNDS,
                    key: Some(key),
                    message: Box::from(registry.name(key)),
                });
            }
        }
        let spent = clock.now().0 / NS_PER_MS;
        if spent > u64::from(registry.own.freeze_warn_ms) {
            t3dd_journal::journal!(
                warn,
                "setting",
                "the freeze of {} settings took {} ms",
                registry.settings.len(),
                spent
            );
        }
        Ok((registry, report))
    }
}

/// Nanoseconds in a millisecond.
const NS_PER_MS: u64 = 1_000_000;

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
    if !setting.sources.has_writable_source() {
        return Err(SettingsError::NoSource(name));
    }
    if setting.sources.contains(Source::Scene) && setting.scope != Scope::Track {
        return Err(SettingsError::SceneOutsideTrack(name));
    }
    if setting.simulation && setting.scope != Scope::Track {
        return Err(SettingsError::SimulationNotPerTrack(name));
    }
    match setting.takes_effect {
        TakesEffect::Reload { reason, .. } | TakesEffect::Build { reason } if reason.is_empty() => {
            Err(SettingsError::NoReason(name))
        }
        _ => Ok(()),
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
    fn empty(profile: HostProfile, index: DeclIndex) -> Self {
        Self {
            profile,
            index,
            settings: Vec::new(),
            common: Vec::new(),
            sets: Vec::new(),
            set_ranks: FastMap::default(),
            modules: Vec::new(),
            scoped: [Vec::new(), Vec::new(), Vec::new()],
            session: Vec::new(),
            user: Vec::new(),
            project: SourceSnapshot::default(),
            platforms: Vec::new(),
            applying: Vec::new(),
            profile_files: Vec::new(),
            book: ProfileBook::default(),
            limits: Vec::new(),
            facts: FactSet::new(),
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
        let reference = (decl.new_default)(context);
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
        let mut scoped = [false; 3];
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
            check_selector(setting, kind, decl.group_of(field))?;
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
                group: decl.group_of(field),
                slot,
                declared: read_at(&*reference, field, key_slot),
                topo: 0,
                dependents: Vec::new(),
                reads_settings: Vec::new(),
                group_selector: None,
            });
        }
        self.set_ranks.insert(decl.type_name, set);
        self.sets.push(SetState {
            decl,
            module: module_rank,
            keys: by_field,
            members: keys.to_vec(),
            reference,
            changed: FieldBits::for_fields(decl.settings.len()),
            scoped,
        });
        Ok(())
    }

    /// Links the settings: the selectors of each group, the settings and facts each rule
    /// reads, the order of the dependencies; a cycle is refused, with its names.
    fn link(&mut self) -> Result<(), SettingsError> {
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
                match self.index.lookup(read) {
                    Lookup::Found { key: read_key, .. } => {
                        self.settings[at].reads_settings.push(read_key);
                        self.settings[read_key.index()].dependents.push(key);
                    }
                    _ => self.fact_readers.push((read, key)),
                }
            }
        }
        self.check_fact_cycles()?;
        self.order()
    }

    /// Refuses a cycle that runs through a derived fact: a rule that reads a fact which reads
    /// back the setting of the rule.
    fn check_fact_cycles(&self) -> Result<(), SettingsError> {
        for &(fact, fact_reads) in &self.derived_facts {
            for read in fact_reads {
                let Lookup::Found { key, .. } = self.index.lookup(read) else {
                    continue;
                };
                // From the setting the fact reads, follow what reads it, down to a rule that
                // reads the fact.
                let mut seen = vec![false; self.settings.len()];
                let mut stack = vec![(key, vec![self.decl_name(key)])];
                while let Some((at, chain)) = stack.pop() {
                    let Some(info) = self.info(at) else {
                        continue;
                    };
                    if let DefaultRule::Derived { reads, .. } = info.decl.default
                        && reads
                            .iter()
                            .any(|name| crate::fact::name_matches(name, fact))
                    {
                        let mut cycle = chain.clone();
                        cycle.push(fact);
                        cycle.push(read);
                        return Err(SettingsError::FactCycle(cycle));
                    }
                    if seen[at.index()] {
                        continue;
                    }
                    seen[at.index()] = true;
                    // A rule that reads `at` depends on it; so does a setting whose own rule
                    // reads the fact through a setting.
                    for dependent in &info.dependents {
                        let mut next = chain.clone();
                        next.push(self.decl_name(*dependent));
                        stack.push((*dependent, next));
                    }
                }
            }
        }
        Ok(())
    }

    /// The order of the dependencies: a rule after what it reads, a setting after the
    /// selector of its group.
    fn order(&mut self) -> Result<(), SettingsError> {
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
        while let Some(at) = ready.pop() {
            self.settings[at].topo = rank;
            rank += 1;
            for &next in &outgoing[at] {
                incoming[next] -= 1;
                if incoming[next] == 0 {
                    ready.push(next);
                }
            }
        }
        let left: Vec<&'static str> = (0..count)
            .filter(|at| incoming[*at] > 0)
            .map(|at| self.settings[at].decl.name)
            .collect();
        if left.is_empty() {
            Ok(())
        } else {
            Err(SettingsError::DefaultCycle(left))
        }
    }

    /// Makes the dense stores and installs the files, in a fixed order: the project, the
    /// platforms by name, the files of profiles by path, the user, the session.
    fn install_files(&mut self, mut files: Vec<ParsedSettingsFile>, report: &mut FreezeReport) {
        let count = self.settings.len();
        self.session = vec![None; count];
        self.user = vec![None; count];
        self.common = (0..count)
            .map(|_| Resolved::new(SettingValue::Empty, Position::Default { derived: false }))
            .collect();
        files.sort_by(|a, b| {
            (layer_rank(a.origin.layer), &a.origin.path)
                .cmp(&(layer_rank(b.origin.layer), &b.origin.path))
        });
        for file in files {
            let mut prepared = prepare_source(&SourceSnapshot::default(), file);
            self.validate_snapshot(prepared.layer, &mut prepared.snapshot, &mut prepared.errors);
            report.file_errors.append(&mut prepared.errors);
            for kept in &prepared.kept {
                report.notes.push(Note {
                    code: codes::warnings::MODULE_ABSENT_KEPT,
                    key: None,
                    message: kept.name.clone(),
                });
            }
            let snapshot = prepared.snapshot;
            match prepared.layer {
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
                FileLayer::User => fill_dense(&mut self.user, snapshot),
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
    }

    /// Writes the command line into the session, in the order of the arguments; an entry
    /// aimed at a world, an output or a profile waits for it to be born.
    fn take_command_line(&mut self, arguments: &[CommandLineSetting]) -> Result<(), SettingsError> {
        for argument in arguments {
            let refused = |refusal| SettingsError::CommandLine {
                argument: argument.argument,
                refusal,
            };
            let (name, address) = split_address(&argument.target).map_err(|_| {
                refused(Refusal::Unknown {
                    suggestions: Default::default(),
                })
            })?;
            let key = match self.index.lookup(name) {
                Lookup::Found { key, .. } => key,
                Lookup::ModuleAbsent(module) => {
                    return Err(refused(Refusal::ModuleAbsent { module }));
                }
                Lookup::Unknown => {
                    return Err(refused(Refusal::Unknown {
                        suggestions: self.index.suggest(
                            name,
                            usize::try_from(self.own.suggestions).unwrap_or_default(),
                            usize::try_from(self.own.suggestion_max_distance).unwrap_or_default(),
                        ),
                    }));
                }
            };
            let Some(info) = self.info(key) else {
                continue;
            };
            let decl = info.decl;
            if !decl.sources.contains(Source::Session) {
                return Err(refused(Refusal::SourceNotAllowed {
                    allowed: decl.sources,
                }));
            }
            if is_shipped(self.profile) && decl.writer == crate::decl::Writer::Author {
                return Err(refused(Refusal::NotWritableByPlayer));
            }
            if matches!(decl.takes_effect, TakesEffect::Build { .. }) {
                return Err(refused(Refusal::BuildTime));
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
                EntryValue::Value(value) => EntryValue::Value(
                    self.check_value(key, Ctx::Common, value, true)
                        .map_err(refused)?,
                ),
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

    /// Resolves every setting in the common context, in the order of the dependencies.
    pub(crate) fn resolve_all(&mut self) {
        let mut order: Vec<SettingKey> = (0..self.settings.len())
            .filter_map(crate::registry::key_at)
            .collect();
        order.sort_by_key(|key| self.settings[key.index()].topo);
        for key in order {
            let fresh = self.resolve(key, Ctx::Common);
            if let Some(held) = self.common.get_mut(key.index()) {
                *held = fresh;
            }
        }
    }

    /// Reads the settings of the registry from its own resolution.
    pub(crate) fn refresh_own(&mut self) {
        let Some(&rank) = self.set_ranks.get(own_set().type_name) else {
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
            for key in &state.members {
                let (Some(info), Some(held)) =
                    (self.settings.get(key.index()), self.common.get(key.index()))
                else {
                    continue;
                };
                if write_at(
                    &mut *state.reference,
                    info.field,
                    info.key_slot,
                    &held.value,
                )
                .is_err()
                {
                    continue;
                }
            }
        }
    }
}

/// The rank of a layer in the order files are installed.
fn layer_rank(layer: FileLayer) -> u8 {
    match layer {
        FileLayer::Project => 0,
        FileLayer::Platform(_) => 1,
        FileLayer::EngineProfiles => 2,
        FileLayer::ProjectProfiles => 3,
        FileLayer::User => 4,
        FileLayer::UserProfile(_) => 5,
        FileLayer::Scene(_) => 6,
        FileLayer::Session => 7,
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
    match setting.selects {
        None => Ok(()),
        Some(Selects::Group(selected)) => {
            let fits =
                kind == SettingKind {
                    scalar: ScalarKind::Name,
                    shape: Shape::One,
                } && group != GroupName::Named(selected)
                    && setting.scope == Scope::Global;
            if fits {
                Ok(())
            } else {
                Err(SettingsError::BadSelector(setting.name))
            }
        }
        Some(Selects::Free(_)) => {
            let fits =
                kind == SettingKind {
                    scalar: ScalarKind::Bool,
                    shape: Shape::One,
                } && setting.scope == Scope::Global;
            if fits {
                Ok(())
            } else {
                Err(SettingsError::BadSelector(setting.name))
            }
        }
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
