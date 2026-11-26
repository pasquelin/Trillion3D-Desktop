//! Building the registry, before the first frame: the sets declared, the facts gathered, the
//! files read, the command line, then the freeze and the first resolution
//! (`docs/design/reglages.md` §3.3, §3.6, §3.12, §5).

use core::fmt;
use std::collections::BinaryHeap;

use t3dd_base::{
    FieldPath, HostKind, HostProfile, KnownModule, ModuleName, MonotonicClock, NameKey,
};
use t3dd_reflect::{FieldDesc, Reflect, TypeDesc, value_as};

use crate::address::{Address, UserProfileId, split_address};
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
        /// For a name no setting has: the names close to it.
        suggested: Vec<Box<str>>,
    },
    /// A user profile created when it is live already.
    UserProfileExists(UserProfileId),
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
            Self::UserProfileExists(_) => Some(codes::USER_PROFILE_EXISTS),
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
            Self::CommandLine {
                argument,
                refusal,
                suggested,
            } => {
                write!(f, "argument {argument} refused")?;
                // Every refusal has a code but an absent module, whose reason is said.
                if let Refusal::ModuleAbsent { module } = refusal {
                    write!(
                        f,
                        ": the module `{}` that declares this setting is not in the project",
                        module.0
                    )?;
                } else if let Some(code) = refusal.code() {
                    write!(f, ": {code}")?;
                }
                if !suggested.is_empty() {
                    write!(f, " (close names: {})", suggested.join(", "))?;
                }
                Ok(())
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
    /// The errors of the files, each at its place, with the path of its file.
    pub file_errors: Vec<(Box<str>, FileError)>,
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
            index: DeclIndex::new(directory, DefaultContext { host, profile }),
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
        // The time of each step, said when the whole passes `setting.freeze_warn_ms`.
        let mut steps: Vec<(&'static str, u64)> = Vec::with_capacity(FREEZE_STEPS);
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
        let order = registry.link()?;
        registry.order_scopes(&order);
        step_done("declarations");
        let mut report = FreezeReport::default();
        registry.install_files(self.files, &mut report);
        step_done("files");
        // The settings of the registry alone first: the command line, the profiles and the
        // limits read them. Then the command line, then everything, then what depends on the
        // shape of the files, then everything again.
        registry.settle_own(&order);
        step_done("first resolution");
        registry.take_command_line(&self.command_line)?;
        step_done("command line");
        registry.settle(&order);
        // From here every value read passes the check of its set, the files resolved: the
        // profiles compiled next, and the files swapped in later.
        registry.checks_sets = true;
        report.notes.extend(registry.reshape());
        step_done("reshape");
        registry.settle(&order);
        registry.check_command_line()?;
        // The entries of the files installed before, against the check of their set; what
        // one refuses is resolved again from the next source.
        registry.check_installed_sets(&order, &mut report);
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
                        message: Box::from(registry.name(key)),
                    });
                }
            }
        }
        let spent = clock.now().0 / NS_PER_MS;
        if spent > u64::from(registry.own.freeze_warn_ms) {
            t3dd_journal::journal!(
                warn,
                "setting",
                "{}",
                freeze_warning(registry.settings.len(), spent, &mut steps)
            );
        }
        Ok((registry, report))
    }
}

/// Nanoseconds in a millisecond.
pub(crate) const NS_PER_MS: u64 = 1_000_000;

/// Fixed (structure): the steps of the freeze whose time the journal says: the declarations,
/// the files, the first resolution, the command line, the reshape, the resolution.
const FREEZE_STEPS: usize = 6;

/// What the journal says of a freeze of `settings` settings that took `spent` ms: each of its
/// `steps` and its time, the slowest first.
fn freeze_warning(settings: usize, spent: u64, steps: &mut [(&'static str, u64)]) -> String {
    steps.sort_by_key(|step| core::cmp::Reverse(step.1));
    let steps: Vec<String> = steps
        .iter()
        .map(|(name, ns)| format!("{name} {} ms", ns / NS_PER_MS))
        .collect();
    format!(
        "the freeze of {settings} settings took {spent} ms: {}",
        steps.join(", ")
    )
}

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
            project: SourceSnapshot::default(),
            platforms: Vec::new(),
            applying: Vec::new(),
            profile_files: Vec::new(),
            book: ProfileBook::default(),
            limits: Vec::new(),
            limits_spare: Vec::new(),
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
            leaving: Vec::new(),
            pass: super::engine::Pass::default(),
            checks_sets: false,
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
        let address = core::ptr::from_ref(decl).addr();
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
            reference,
            changed: FieldBits::for_fields(decl.settings.len()),
            scoped,
        });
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
            if !prepared.errors.is_empty() {
                // Each error keeps the file it comes from: two files may err at the same place.
                let path = prepared
                    .snapshot
                    .origin
                    .as_ref()
                    .map_or_else(Box::default, |origin| origin.path.clone());
                report
                    .file_errors
                    .extend(prepared.errors.drain(..).map(|error| (path.clone(), error)));
            }
            for kept in &prepared.kept {
                report.notes.push(Note {
                    code: codes::warnings::MODULE_ABSENT_KEPT,
                    key: None,
                    message: kept.name.clone(),
                });
            }
            let mut snapshot = prepared.snapshot;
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
    }

    /// Writes the command line into the session, in the order of the arguments; an entry
    /// aimed at a world, an output or a profile waits for it to be born.
    fn take_command_line(&mut self, arguments: &[CommandLineSetting]) -> Result<(), SettingsError> {
        for argument in arguments {
            let refused = |refusal| SettingsError::CommandLine {
                argument: argument.argument,
                refusal,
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
                    refusal,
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
                    self.check_value(key, Ctx::Common, &mut value, false)
                        .map_err(refused)?;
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
                self.check_argument(key, entry)?;
            }
        }
        // The arguments aimed at a world, an output or a user profile not born yet: checked
        // the same, against the limits of the device and the check of their set.
        for at in 0..self.deferred.len() {
            let (_, key, entry) = &self.deferred[at];
            let (key, entry) = (*key, entry.clone());
            self.check_argument(key, Some(entry))?;
        }
        Ok(())
    }

    /// Checks the entries of the files installed at the freeze against the check of their set,
    /// once the files are shaped and resolved (`docs/design/reglages.md` §3.8, step 7;
    /// amendment 19, point 35). The lines are read from the strongest source down, the last
    /// line of a file first: of two lines that break a combination together, the one written
    /// last is refused. Each refused leaves its source, an error at its place in its file,
    /// and the registry resolves again before the next check: the next source decides.
    fn check_installed_sets(&mut self, order: &[SettingKey], report: &mut FreezeReport) {
        while let Some((path, error)) = self.take_one_set_refusal() {
            report.file_errors.push((path, error));
            self.settle(order);
        }
    }

    /// The first entry of a file installed that the check of its set refuses, in the order
    /// of `check_installed_sets`, taken out of its source with its file and its error.
    fn take_one_set_refusal(&mut self) -> Option<(Box<str>, FileError)> {
        let path_of = |origin: Option<&crate::source::FileOrigin>| {
            origin.map_or_else(Box::default, |origin| origin.path.clone())
        };
        let session_path: Box<str> = Box::default();
        let mut session = core::mem::take(&mut self.session);
        let found = self.take_dense_refusal(&mut session);
        self.session = session;
        if let Some(error) = found {
            return Some((session_path, error));
        }
        let user_path = path_of(self.user_origin.as_ref());
        let mut user = core::mem::take(&mut self.user);
        let found = self.take_dense_refusal(&mut user);
        self.user = user;
        if let Some(error) = found {
            return Some((user_path, error));
        }
        for at in (0..self.platforms.len()).rev() {
            let mut snapshot = core::mem::take(&mut self.platforms[at].snapshot);
            let found = self.take_snapshot_refusal(&mut snapshot);
            let path = path_of(snapshot.origin.as_ref());
            self.platforms[at].snapshot = snapshot;
            if let Some(error) = found {
                return Some((path, error));
            }
        }
        let mut project = core::mem::take(&mut self.project);
        let found = self.take_snapshot_refusal(&mut project);
        let path = path_of(project.origin.as_ref());
        self.project = project;
        found.map(|error| (path, error))
    }

    /// The last line of `snapshot` the check of its set refuses, taken out.
    fn take_snapshot_refusal(&mut self, snapshot: &mut SourceSnapshot) -> Option<FileError> {
        for at in (0..snapshot.values.len()).rev() {
            let (key, entry) = &mut snapshot.values[at];
            if let Some(error) = self.set_refusal_of(*key, entry) {
                snapshot.values.remove(at);
                return Some(error);
            }
        }
        None
    }

    /// The entry of a dense store read from a file that the check of its set refuses, the
    /// last setting first, taken out.
    fn take_dense_refusal(&mut self, store: &mut [Option<SourceEntry>]) -> Option<FileError> {
        for at in (0..store.len()).rev() {
            let (Some(key), Some(entry)) = (crate::registry::key_at(at), store[at].as_mut()) else {
                continue;
            };
            if let Some(error) = self.set_refusal_of(key, entry) {
                store[at] = None;
                return Some(error);
            }
        }
        None
    }

    /// The error of an entry of a file the check of its set refuses; none for an entry of
    /// the command line, which `check_command_line` checks, or for a rule (`auto`).
    fn set_refusal_of(&mut self, key: SettingKey, entry: &mut SourceEntry) -> Option<FileError> {
        let ValueOrigin::File(at) = entry.origin else {
            return None;
        };
        let EntryValue::Value(value) = &mut entry.value else {
            return None;
        };
        let code = self.check_set_of(key, value).err()?.code()?;
        Some(FileError {
            code,
            at,
            message: Box::from(self.name(key)),
            key: Some(key),
        })
    }

    /// Checks the value of `entry` for `key` when it comes from the command line.
    fn check_argument(
        &mut self,
        key: SettingKey,
        entry: Option<SourceEntry>,
    ) -> Result<(), SettingsError> {
        let Some(SourceEntry {
            value: EntryValue::Value(mut value),
            origin: ValueOrigin::Argument(argument),
        }) = entry
        else {
            return Ok(());
        };
        self.check_value(key, Ctx::Common, &mut value, true)
            .map_err(|refusal| SettingsError::CommandLine {
                argument,
                refusal,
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
        debug_assert!(written.is_ok(), "a resolved value fits its field");
    }
}

/// The rank of a layer in the order files are installed.
fn layer_rank(layer: FileLayer) -> u8 {
    /// The layers, in the order files are installed: the rank of each is its place.
    #[derive(Clone, Copy)]
    enum Rank {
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
    use super::*;

    #[test]
    fn slow_freeze_names_each_step_and_its_time() {
        let mut steps = [
            ("declarations", 2 * NS_PER_MS),
            ("files", 80 * NS_PER_MS),
            ("first resolution", 3 * NS_PER_MS),
            ("command line", 0),
            ("reshape", NS_PER_MS),
            ("resolution", 15 * NS_PER_MS),
        ];
        assert_eq!(steps.len(), FREEZE_STEPS);
        assert_eq!(
            freeze_warning(10_000, 101, &mut steps),
            "the freeze of 10000 settings took 101 ms: files 80 ms, resolution 15 ms, first \
             resolution 3 ms, declarations 2 ms, reshape 1 ms, command line 0 ms"
        );
    }
}
