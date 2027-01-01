//! The registry: one owner, held by the conductor and moved into the settings task when work
//! waits (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/165-reglages-architecture.md` §3.1, §3.10). Seven sources, one rule of composition for the
//! profiles, the limits of the device, the derived defaults, the provenance, the versions.
//!
//! The values live densely: one resolved value per setting for the common context, and one
//! per setting of each scope for each live world, output or user profile. A resolution walks
//! at most fourteen positions, then the limits. Nothing is done when nothing changes.

mod build;
mod engine;
pub(crate) mod kind;
pub(crate) mod profiles;
pub(crate) mod publish;
pub(crate) mod shape;
pub(crate) mod types;

use std::collections::BinaryHeap;

use core::cmp::Reverse;

use t3dd_base::FieldPath;
use t3dd_base::{HostProfile, ModuleName, NameKey, Nanos, TickIndex, TrackId};
use t3dd_collections::{ContentHash, ContentHasher};
use t3dd_reflect::FieldDesc;

use crate::address::{Address, TrackName, UserProfileId};
use crate::decl::{
    DefaultRule, FieldBits, FieldIndex, GroupName, ReloadTarget, Scope, SettingDecl, SettingRef,
    SettingSetDecl, SettingSetValue, Source,
};
use crate::fact::{FactSet, FactValue, FactView, SettingLookup};
use crate::index::{DeclIndex, SettingKey};
use crate::own::{ProfileLimitPolicy, RegistrySettings};
use crate::source::{
    EntryValue, FileLayer, FilePosition, SourceEntry, SourceSnapshot, ValueOrigin,
};
use crate::value::SettingValue;

pub use build::{
    CommandLineSetting, FreezeReport, KeySetFault, SettingsBuilder, SettingsError,
    value_before_freeze,
};
pub(crate) use engine::{Wait, WaitStep};
use kind::SettingKind;
use profiles::ProfileBook;
use publish::{PublishTarget, PublishedCopies, TrackDelta};
pub use shape::{CompiledShape, ProfileCompiler};
use types::{Candidate, Position, Provenance, ProvenanceRow};

/// A context of values: the common one, or one live world, output or user profile.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub(crate) enum Ctx {
    Common,
    Track(usize),
    Output(usize),
    User(usize),
}

/// The resolved value of one setting in one context.
#[derive(Clone, Debug)]
pub(crate) struct Resolved {
    pub(crate) value: SettingValue,
    pub(crate) position: Position,
    /// Brought within a limit of the device.
    pub(crate) clamped: bool,
    /// A derived default gave a value out of its bounds, brought within them.
    pub(crate) derived_clamped: bool,
    /// Waiting in the work list.
    queued: bool,
    /// Its position among the values the pass changed, to publish; `None` when not listed.
    listed: Option<u32>,
    /// Whether what is listed is a value that moved; otherwise its origin alone did.
    value_listed: bool,
    /// How many times its value changed, wrapping: a write tells whether it changed the
    /// value without keeping a copy of it.
    pub(crate) changes: u32,
}

impl Resolved {
    fn new(value: SettingValue, position: Position) -> Self {
        Self {
            value,
            position,
            clamped: false,
            derived_clamped: false,
            queued: false,
            listed: None,
            value_listed: false,
            changes: 0,
        }
    }
}

/// What the registry knows of one setting, fixed at the freeze.
#[derive(Clone)]
pub(crate) struct SettingInfo {
    pub(crate) decl: &'static SettingDecl,
    pub(crate) set: usize,
    pub(crate) field: FieldIndex,
    /// For a setting per key: the rank of its key in its `KeyedSetting`.
    pub(crate) key_slot: Option<u32>,
    pub(crate) leaf: &'static FieldDesc,
    pub(crate) path: FieldPath,
    pub(crate) kind: SettingKind,
    pub(crate) group: GroupName,
    /// The rank among the settings of its scope: its place in each context of that scope.
    pub(crate) slot: usize,
    /// The fixed default, or the default for the profile of the host.
    pub(crate) declared: SettingValue,
    /// Its rank in the order of the dependencies.
    pub(crate) topo: u32,
    /// The derived defaults that read it.
    pub(crate) dependents: Vec<SettingKey>,
    /// The settings its rule reads.
    pub(crate) reads_settings: Vec<SettingKey>,
    /// The selector whose profiles may set it.
    pub(crate) group_selector: Option<SettingKey>,
}

/// One set present in the registry.
pub(crate) struct SetState {
    pub(crate) decl: &'static SettingSetDecl,
    pub(crate) module: usize,
    /// The key of each field; none for a setting absent from this host (`only_in`).
    pub(crate) keys: Vec<Option<SettingKey>>,
    /// Every setting of the set, settings per key included.
    pub(crate) members: Vec<SettingKey>,
    /// Its members whose default is a rule, in the order of the dependencies (a rule after
    /// what it reads): what a dry run recomputes, ranked once at the freeze.
    pub(crate) derived_members: Vec<SettingKey>,
    /// The running common values: what `current` gives, and where a write is checked.
    pub(crate) reference: Box<dyn SettingSetValue>,
    /// The fields of the reference changed by the last batch.
    pub(crate) changed: FieldBits,
    /// Whether the last batch listed it among the sets it marked: a common value changed, or the
    /// origin of one.
    pub(crate) marked: bool,
    /// Whether it has fields of each scope: track, output, user.
    pub(crate) scoped: [bool; COPIED_SCOPES],
}

impl Clone for SetState {
    fn clone(&self) -> Self {
        Self {
            decl: self.decl,
            module: self.module,
            keys: self.keys.clone(),
            members: self.members.clone(),
            derived_members: self.derived_members.clone(),
            reference: self.reference.clone_set(),
            changed: self.changed.clone(),
            marked: self.marked,
            scoped: self.scoped,
        }
    }
}

/// One module that declared sets.
pub(crate) struct ModuleState {
    pub(crate) name: ModuleName,
    pub(crate) on: bool,
}

/// What a live world, output or user profile is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ContextName {
    Track(TrackId, Option<NameKey>),
    Output(NameKey),
    User(UserProfileId),
}

impl ContextName {
    /// The layer of the own source of the context: the scene of a world, the file of a user
    /// profile; an output has none, its entries are the session's.
    pub(crate) fn own_layer(self) -> FileLayer {
        match self {
            Self::Track(track, _) => FileLayer::Scene(track),
            Self::User(id) => FileLayer::UserProfile(id),
            Self::Output(_) => FileLayer::Session,
        }
    }
}

/// A live world, output or user profile.
pub(crate) struct Context {
    pub(crate) name: ContextName,
    /// One resolved value per setting of its scope.
    pub(crate) values: Vec<Resolved>,
    /// Its entries of the session, sorted.
    pub(crate) session: Vec<(SettingKey, SourceEntry)>,
    /// Its own source: the scene of a world, the file of a user profile.
    pub(crate) own: SourceSnapshot,
    /// For a user profile, the settings whose list from its file was refused for the cap of
    /// every list since that file was last loaded: its write copies them back.
    pub(crate) refused_lists: Vec<SettingKey>,
    /// The values imposed by the world that decides, sorted (a world only).
    pub(crate) imposed: Vec<(SettingKey, SettingValue)>,
    /// The values imposed before the imposition not yet judged, sorted: what comes back when
    /// the check of a set refuses it. Kept from `impose` to the end of the series that applies
    /// it.
    pub(crate) imposed_before: Vec<(SettingKey, SettingValue)>,
    /// Whether `imposed_before` holds the imposition of before this series: its buffer stays
    /// with the world from one series to the next, never freed in the task.
    pub(crate) before_kept: bool,
    pub(crate) authority: Option<TrackId>,
    pub(crate) apply_at: Option<TickIndex>,
    /// The running values of the sets with fields of its scope.
    pub(crate) references: Vec<(usize, Box<dyn SettingSetValue>)>,
    /// Its buffer in the version being built.
    pub(crate) delta: Option<usize>,
    /// The position of the list of the values the pass changed (`touched`) its copies caught
    /// up to: they hold every common value listed before it, and a check in the context
    /// catches up only what was listed since.
    pub(crate) caught: usize,
}

impl Context {
    /// The target this live context publishes to.
    pub(crate) fn target(&self) -> PublishTarget {
        match self.name {
            ContextName::Track(id, _) => PublishTarget::Track(id),
            ContextName::Output(name) => PublishTarget::Output(name),
            ContextName::User(id) => PublishTarget::User(id),
        }
    }
}

/// A value waiting for its target to reload.
#[derive(Clone, Debug)]
pub(crate) struct Pending {
    pub(crate) key: SettingKey,
    pub(crate) ctx: Ctx,
    pub(crate) running: SettingValue,
    /// Where the value that runs comes from, and whether a limit of the device brought it
    /// within its bounds.
    pub(crate) running_from: (Position, bool),
    pub(crate) target: ReloadTarget,
}

/// A limit of the device on one setting, merged over the platforms that apply.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Limit {
    pub(crate) min: Option<SettingValue>,
    pub(crate) max: Option<SettingValue>,
    pub(crate) platform: u16,
    pub(crate) at: FilePosition,
}

/// A platform file.
#[derive(Clone)]
pub(crate) struct PlatformState {
    pub(crate) name: NameKey,
    pub(crate) snapshot: SourceSnapshot,
    pub(crate) rank: Option<u16>,
    pub(crate) applies: bool,
}

/// A fact that gives means back, held until it has stayed `setting.fact_settle_ms`.
pub(crate) struct WaitingFact {
    pub(crate) name: Box<str>,
    pub(crate) value: FactValue,
    pub(crate) due: Nanos,
}

/// One entry of the work list: the rank of the setting, the setting, its context.
pub(crate) type Work = Reverse<(u32, u32, Ctx)>;

/// The registry moves into the settings task, on another thread: checked when compiling.
const _: fn() = || {
    fn moves<T: Send>() {}
    moves::<SettingsRegistry>();
};

/// The registry of settings.
pub struct SettingsRegistry {
    pub(crate) profile: HostProfile,
    pub(crate) index: DeclIndex,
    pub(crate) settings: Vec<SettingInfo>,
    pub(crate) common: Vec<Resolved>,
    pub(crate) sets: Vec<SetState>,
    /// The rank of each set by the address of its static declaration, sorted: how a
    /// reference by constant finds its set, without hashing a name.
    pub(crate) set_addresses: Vec<(usize, usize)>,
    /// The rank of the set of the registry's own settings.
    pub(crate) own_rank: Option<usize>,
    pub(crate) modules: Vec<ModuleState>,
    /// The settings of each scope, by slot: track, output, user.
    pub(crate) scoped: [Vec<SettingKey>; COPIED_SCOPES],
    /// The settings of each scope in the order of the dependencies: how a context is born.
    pub(crate) scoped_order: [Vec<SettingKey>; COPIED_SCOPES],
    // The sources.
    pub(crate) session: Vec<Option<SourceEntry>>,
    pub(crate) user: Vec<Option<SourceEntry>>,
    /// Where the file of the user was read from: `setting.file.list` lists it.
    pub(crate) user_origin: Option<crate::source::FileOrigin>,
    /// The settings whose list from the file of the user was refused for the cap of every list
    /// since that file was last loaded: its write copies them back.
    pub(crate) user_refused_lists: Vec<SettingKey>,
    /// The file each list of the session read from a file comes from, by setting, sorted: the
    /// store by key keeps no path. Made at the freeze, kept up to date at each swap of the
    /// session.
    pub(crate) session_list_files: Vec<(SettingKey, Box<str>)>,
    /// The file of the person for all the projects (shown « Global »): empty on a host that
    /// is not of development, or without the file (`001-socle-du-moteur-et-reglages/205-reglages-decision-026-global.md`).
    pub(crate) all_projects: SourceSnapshot,
    /// The faults of the last reading of the file for all the projects, which never stop a
    /// start: `setting.file.list` says them on its row.
    pub(crate) all_projects_errors: Vec<crate::source::FileError>,
    /// Whether the file for all the projects could not be read as settings at all, at its last
    /// reading: its row says `unreadable`.
    pub(crate) all_projects_unreadable: bool,
    pub(crate) project: SourceSnapshot,
    pub(crate) platforms: Vec<PlatformState>,
    /// The platforms that apply, by index, in the order of the project.
    pub(crate) applying: Vec<usize>,
    pub(crate) profile_files: Vec<(FileLayer, SourceSnapshot)>,
    pub(crate) book: ProfileBook,
    pub(crate) limits: Vec<(SettingKey, Limit)>,
    /// The former limits, kept to merge the next ones in without allocation.
    pub(crate) limits_spare: Vec<(SettingKey, Limit)>,
    pub(crate) facts: FactSet,
    /// Moved each time an entry of facts, or a fact that matured, changes at least one value.
    pub(crate) facts_generation: u64,
    pub(crate) waiting_facts: Vec<WaitingFact>,
    pub(crate) derived_facts: Vec<(&'static str, &'static [&'static str])>,
    pub(crate) fact_readers: Vec<(&'static str, SettingKey)>,
    pub(crate) group_selectors: Vec<(&'static str, SettingKey)>,
    // The live contexts.
    pub(crate) tracks: Vec<Context>,
    pub(crate) outputs: Vec<Context>,
    pub(crate) users: Vec<Context>,
    pub(crate) pending: Vec<Pending>,
    // The work of a batch, kept from one to the next.
    pub(crate) work: BinaryHeap<Work>,
    /// The values the pass changed, to publish: an entry empties when its value moves after a
    /// context born in the pass.
    pub(crate) touched: Vec<Option<(SettingKey, Ctx)>>,
    pub(crate) spare_deltas: Vec<TrackDelta>,
    pub(crate) spare_versions: Vec<Vec<TrackDelta>>,
    pub(crate) version: u64,
    /// Whether values imposed or released wait for the next batch.
    pub(crate) dirty: bool,
    /// The entries of the command line aimed at a world, an output or a profile not yet born.
    pub(crate) deferred: Vec<(Address, SettingKey, SourceEntry)>,
    /// The settings the registry itself reads.
    pub(crate) own: RegistrySettings,
    /// What leaves the registry outside an answer (a value read back by a check, an entry of
    /// a file refused): handed to `released_values` at the end of the next batch.
    pub(crate) leaving: Vec<SettingValue>,
    /// The pass of settings of a service batch: open from its first entry to the end of node
    /// S2, one version at most.
    pub(crate) pass: engine::Pass,
    /// The judgment of the sets with a check, opened at the freeze (§3.8), and its lists, kept from
    /// one pass to the next.
    pub(crate) judging: engine::JudgeScratch,
}

impl SettingsRegistry {
    /// The index of the names: a copy goes to the tasks that read files.
    pub fn decl_index(&self) -> &DeclIndex {
        &self.index
    }

    /// The setting `reference` designates.
    pub(crate) fn key_of(&self, reference: SettingRef) -> Option<SettingKey> {
        let set = self.set_rank(reference.set)?;
        self.sets
            .get(set)?
            .keys
            .get(reference.field.index())
            .copied()
            .flatten()
    }

    /// The rank of the set `decl`: by the address of its static declaration, a search in a
    /// short sorted list. A declaration the registry did not receive has no rank: what
    /// names it is refused.
    pub(crate) fn set_rank(&self, decl: &'static SettingSetDecl) -> Option<usize> {
        let address = decl.address();
        let at = self
            .set_addresses
            .binary_search_by_key(&address, |(held, _)| *held)
            .ok()?;
        self.set_addresses.get(at).map(|(_, rank)| *rank)
    }

    /// The kind the registry froze for `key`: what a check of the declarations reads (C-9).
    pub fn kind(&self, key: SettingKey) -> Option<SettingKind> {
        self.info(key).map(|info| info.kind)
    }

    /// The descriptor of the field of `key`, by the reflection: its bounds, its length, its
    /// unit and its description.
    pub fn field_desc(&self, key: SettingKey) -> Option<&'static FieldDesc> {
        self.info(key).map(|info| info.leaf)
    }

    /// The count of settings.
    pub fn len(&self) -> usize {
        self.settings.len()
    }

    /// Whether the registry holds no setting.
    pub fn is_empty(&self) -> bool {
        self.settings.is_empty()
    }

    /// The name of `key`: for a setting per key, with its key.
    pub fn name(&self, key: SettingKey) -> &str {
        self.index.name(key)
    }

    /// The declared name of `key`: for a setting per key, with its `*`.
    pub(crate) fn decl_name(&self, key: SettingKey) -> &'static str {
        self.settings
            .get(key.index())
            .map_or("", |info| info.decl.name)
    }

    /// The running values of `set`: the common ones, or those of `track` for a set that has
    /// fields per world. What a module receives at its start, and what a command reads.
    /// `None` for the copy of a world while a pass is open and holds common values of the set
    /// that copy has not taken yet: never values the pass has replaced; read it once the pass
    /// is closed.
    pub fn current(
        &self,
        set: &'static SettingSetDecl,
        track: Option<TrackId>,
    ) -> Option<&dyn SettingSetValue> {
        let rank = self.set_rank(set)?;
        if let Some(track) = track
            && let Some(context) = self
                .tracks
                .iter()
                .find(|context| matches!(context.name, ContextName::Track(id, _) if id == track))
            && let Some((_, reference)) = context.references.iter().find(|(held, _)| *held == rank)
        {
            let behind = self
                .touched
                .get(context.caught..)
                .unwrap_or_default()
                .iter()
                .flatten()
                .any(|(key, _)| self.info(*key).is_some_and(|info| info.set == rank));
            return (!behind).then_some(&**reference);
        }
        self.sets.get(rank).map(|state| &*state.reference)
    }

    /// The effective value of `key` for `address`: the common one, or that of a live world,
    /// output or profile.
    pub fn effective(&self, key: SettingKey, address: Address) -> Option<&SettingValue> {
        let ctx = self.context_of(address)?;
        let ctx = self.ctx_for(key, ctx);
        self.resolved_at(key, ctx).map(|resolved| &resolved.value)
    }

    /// The common effective value of `key` as a count (a number of passes, of items): `None`
    /// when it holds no whole number, or one past what `u32` holds. The one reading of a count
    /// a recipe or a host takes from the registry.
    pub fn common_count(&self, key: SettingKey) -> Option<u32> {
        match self.effective(key, Address::Common) {
            Some(SettingValue::Unsigned(count)) => u32::try_from(*count).ok(),
            _ => None,
        }
    }

    /// The running value of `key` for `address`: the effective one, unless it waits for a
    /// reload.
    pub fn running(&self, key: SettingKey, address: Address) -> Option<&SettingValue> {
        let ctx = self.context_of(address)?;
        let ctx = self.ctx_for(key, ctx);
        self.running_at(key, ctx)
    }

    /// The position that gives the effective value of `key` for `address`.
    pub fn position(&self, key: SettingKey, address: Address) -> Option<Position> {
        let ctx = self.context_of(address)?;
        let ctx = self.ctx_for(key, ctx);
        self.resolved_at(key, ctx).map(|resolved| resolved.position)
    }

    /// Whether the running value of `key` for `address` comes from its rule
    /// (`Position::by_rule`): for a value that waits for a reload, the origin of the one it
    /// will replace.
    pub fn running_by_rule(&self, key: SettingKey, address: Address) -> Option<bool> {
        let ctx = self.context_of(address)?;
        self.running_by_rule_at(key, self.ctx_for(key, ctx))
    }

    /// Where the running value of `key` for `address` comes from, and whether a limit of the
    /// device brought it within its bounds: for a value that waits for a reload, those of the
    /// one it will replace.
    pub fn running_from(&self, key: SettingKey, address: Address) -> Option<(Position, bool)> {
        let ctx = self.context_of(address)?;
        self.running_from_at(key, self.ctx_for(key, ctx))
    }

    /// The facts the registry holds.
    pub fn facts(&self) -> &FactSet {
        &self.facts
    }

    /// The generation of the facts: it moves each time an entry of facts, or a fact that
    /// matured after `setting.fact_settle_ms`, changes at least one value, and only then. A
    /// reader that keeps the last it saw knows by one comparison whether any fact changed.
    pub fn facts_generation(&self) -> u64 {
        self.facts_generation
    }

    /// When the next fact that gives means back matures: the conductor gives a batch then.
    pub fn next_fact_due(&self) -> Option<Nanos> {
        self.waiting_facts.iter().map(|fact| fact.due).min()
    }

    /// The sets whose common values the last batch changed: for `settings_changed` of their
    /// modules, with the changed fields and the running values, in the order of their ranks.
    /// Read from the list the pass kept of the sets it marked: never a walk of every set.
    pub fn changed_sets(
        &self,
    ) -> impl Iterator<Item = (&'static SettingSetDecl, &FieldBits, &dyn SettingSetValue)> {
        self.marked_sets()
            .iter()
            .filter_map(|&rank| self.sets.get(rank))
            .filter(|state| !state.changed.is_clear())
            .map(|state| (state.decl, &state.changed, &*state.reference))
    }

    /// The sets the last batch marked, in the order of their ranks: a common value changed, or
    /// stayed and comes from elsewhere now. For what reads where a value comes from
    /// (`running_from`, `position`); `changed_sets` gives the first ones alone.
    pub fn marked_decls(&self) -> impl Iterator<Item = &'static SettingSetDecl> {
        self.marked_sets()
            .iter()
            .filter_map(|&rank| self.set_decl(rank))
    }

    /// The declaration of the set of rank `rank`, changed or not: what the core reads for each
    /// rank `SettingsService::take_changed_sets` gives. One read, no walk.
    pub fn set_decl(&self, rank: usize) -> Option<&'static SettingSetDecl> {
        self.sets.get(rank).map(|state| state.decl)
    }

    /// The set of rank `rank`, when the last batch changed its common values: its declaration,
    /// its changed fields and its running values. One read, no walk: what node S3 calls for
    /// each rank `SettingsService::take_changed_sets` gives.
    pub fn changed_set(
        &self,
        rank: usize,
    ) -> Option<(&'static SettingSetDecl, &FieldBits, &dyn SettingSetValue)> {
        let state = self.sets.get(rank)?;
        (!state.changed.is_clear()).then_some((state.decl, &state.changed, &*state.reference))
    }

    /// The number of sets the registry holds: the most ranks a batch may change.
    pub fn set_count(&self) -> usize {
        self.sets.len()
    }

    /// Turns the module `module` on or off: a write to its settings while it is off is done,
    /// and says `setting.module_off`.
    pub fn set_module_on(&mut self, module: ModuleName, on: bool) {
        if let Some(state) = self.modules.iter_mut().find(|state| state.name == module) {
            state.on = on;
        }
    }

    /// The fingerprint of the `simulation` settings of `track`, by name, running values in
    /// their canonical text: two worlds that share it play the same game (DEC-136).
    pub fn simulation_fingerprint(&self, track: TrackId) -> Option<ContentHash> {
        let ctx = self.track_ctx(track)?;
        let mut keys: Vec<SettingKey> = (0..self.settings.len())
            .filter_map(key_at)
            .filter(|key| self.info(*key).is_some_and(|info| info.decl.simulation))
            .collect();
        keys.sort_by_key(|key| self.name(*key));
        let mut hasher = ContentHasher::new();
        for key in keys {
            let value = self.running_at(key, self.ctx_for(key, ctx))?;
            hasher.update(self.name(key).as_bytes());
            hasher.update(b"=");
            hasher.update(value.to_string().as_bytes());
            hasher.update(b"\n");
        }
        Some(hasher.finish())
    }

    /// The values of the `simulation` settings of `track`: what its authority imposes on a
    /// world that does not decide.
    pub fn simulation_values(&self, track: TrackId) -> ImposedValues {
        let mut values = ImposedValues::new(track);
        let Some(ctx) = self.track_ctx(track) else {
            return values;
        };
        for (at, info) in self.settings.iter().enumerate() {
            if info.decl.simulation
                && let Some(key) = key_at(at)
                && let Some(value) = self.running_at(key, self.ctx_for(key, ctx))
            {
                values.entries.push((key, value.clone()));
            }
        }
        values
    }

    /// The provenance of `key` (`setting.source.list`): for each context, every position that
    /// has a value, the one that wins, what would come back, the limit, the rule.
    pub fn provenance(&self, key: SettingKey, address: Address) -> Option<Provenance> {
        self.provenance_into(key, address, &mut Vec::new())
    }

    /// The provenance of `key`; what the rules give that is not of its kind goes to
    /// `released`. Builds its rows and nothing else: no list of its own to free.
    pub(crate) fn provenance_into(
        &self,
        key: SettingKey,
        address: Address,
        released: &mut Vec<SettingValue>,
    ) -> Option<Provenance> {
        let info = self.info(key)?;
        // The common context and each live one of the scope, or the one the address names.
        let (first, scope) = match address {
            Address::Common => (Ctx::Common, info.decl.scope),
            other => (self.ctx_for(key, self.context_of(other)?), Scope::Global),
        };
        let mut rows = Vec::new();
        for ctx in core::iter::once(first).chain(self.contexts_of_scope(scope)) {
            if let Some(row) = self.provenance_row(key, ctx, released) {
                rows.push(row);
            }
        }
        Some(Provenance { key, rows })
    }

    fn provenance_row(
        &self,
        key: SettingKey,
        ctx: Ctx,
        released: &mut Vec<SettingValue>,
    ) -> Option<ProvenanceRow> {
        let info = self.info(key)?;
        let resolved = self.resolved_at(key, ctx)?;
        let mut candidates: Vec<Candidate> = Vec::new();
        // What would give the value if the winning position went: the next position the
        // resolution admits, by the same rule.
        let mut past_winner = false;
        let mut would_return: Option<usize> = None;
        self.visit_candidates(key, ctx, &mut |position, candidate| {
            let admitted = self.admits(key, position, &candidate);
            let (value, origin) = match candidate {
                CandidateRef::Value(value, origin) => (value.clone(), origin),
                CandidateRef::Auto(origin) => (self.derive(key, ctx, released).0, origin),
                CandidateRef::Default => (self.derive(key, ctx, released).0, ValueOrigin::Code),
            };
            if past_winner && admitted && would_return.is_none() {
                would_return = Some(candidates.len());
            }
            past_winner |= position == resolved.position;
            candidates.push(Candidate {
                position,
                value,
                origin,
                masked: position != resolved.position,
            });
            false
        });
        let would_return = would_return.and_then(|at| candidates.get(at)).cloned();
        let pending = self
            .pending
            .iter()
            .find(|pending| pending.key == key && pending.ctx == ctx)
            .map(|pending| (pending.running.clone(), pending.target));
        let limit = self
            .limit_of(key)
            .map(|limit| (limit.min.clone(), limit.max.clone(), limit.platform));
        let derived_reads = match info.decl.default {
            DefaultRule::Derived { reads, .. } => reads,
            _ => &[],
        };
        Some(ProvenanceRow {
            target: self.target_of(ctx),
            effective: resolved.value.clone(),
            position: resolved.position,
            pending,
            candidates,
            would_return,
            limit,
            clamped: resolved.clamped,
            derived_reads,
            module_on: self.module_on(info.set),
            outweighing: self.outweighing(key, ctx, &resolved.value),
        })
    }

    // ----- contexts --------------------------------------------------------------------

    pub(crate) fn info(&self, key: SettingKey) -> Option<&SettingInfo> {
        self.settings.get(key.index())
    }

    pub(crate) fn module_on(&self, set: usize) -> bool {
        self.sets
            .get(set)
            .and_then(|state| self.modules.get(state.module))
            .is_none_or(|module| module.on)
    }

    pub(crate) fn track_ctx(&self, track: TrackId) -> Option<Ctx> {
        self.tracks
            .iter()
            .position(|context| matches!(context.name, ContextName::Track(id, _) if id == track))
            .map(Ctx::Track)
    }

    /// The context an address names, when it is live.
    pub(crate) fn context_of(&self, address: Address) -> Option<Ctx> {
        match address {
            Address::Common => Some(Ctx::Common),
            Address::Track(name) => self
                .tracks
                .iter()
                .position(|context| match (context.name, name) {
                    (ContextName::Track(id, _), TrackName::Id(wanted)) => id == wanted,
                    (ContextName::Track(_, Some(held)), TrackName::Named(wanted)) => held == wanted,
                    _ => false,
                })
                .map(Ctx::Track),
            Address::Output(name) => self
                .outputs
                .iter()
                .position(|context| context.name == ContextName::Output(name))
                .map(Ctx::Output),
            Address::User(id) => self
                .users
                .iter()
                .position(|context| context.name == ContextName::User(id))
                .map(Ctx::User),
        }
    }

    pub(crate) fn target_of(&self, ctx: Ctx) -> Option<PublishTarget> {
        self.context(ctx).map(Context::target)
    }

    pub(crate) fn context(&self, ctx: Ctx) -> Option<&Context> {
        match ctx {
            Ctx::Common => None,
            Ctx::Track(at) => self.tracks.get(at),
            Ctx::Output(at) => self.outputs.get(at),
            Ctx::User(at) => self.users.get(at),
        }
    }

    pub(crate) fn context_mut(&mut self, ctx: Ctx) -> Option<&mut Context> {
        match ctx {
            Ctx::Common => None,
            Ctx::Track(at) => self.tracks.get_mut(at),
            Ctx::Output(at) => self.outputs.get_mut(at),
            Ctx::User(at) => self.users.get_mut(at),
        }
    }

    /// The settings whose list from the file of the player of `profile` (`None`: the file of
    /// the user) was refused for the cap of every list since that file was last loaded.
    pub(crate) fn refused_lists_of(&self, profile: Option<UserProfileId>) -> &[SettingKey] {
        match profile {
            None => self.user_refused_lists.as_slice(),
            Some(id) => self
                .context_of(Address::User(id))
                .and_then(|ctx| self.context(ctx))
                .map(|context| context.refused_lists.as_slice())
                .unwrap_or_default(),
        }
    }

    /// The live contexts of `scope`.
    pub(crate) fn contexts_of_scope(&self, scope: Scope) -> impl Iterator<Item = Ctx> + use<> {
        let (count, make): (usize, fn(usize) -> Ctx) = match scope {
            Scope::Global => (0, Ctx::Track),
            Scope::Track => (self.tracks.len(), Ctx::Track),
            Scope::Output => (self.outputs.len(), Ctx::Output),
            Scope::User => (self.users.len(), Ctx::User),
        };
        (0..count).map(make)
    }

    /// The context in which `key` has a value for `ctx`: its own when the scope matches,
    /// the common one otherwise.
    pub(crate) fn ctx_for(&self, key: SettingKey, ctx: Ctx) -> Ctx {
        let scope = self.info(key).map_or(Scope::Global, |info| info.decl.scope);
        match (scope, ctx) {
            (Scope::Track, Ctx::Track(_))
            | (Scope::Output, Ctx::Output(_))
            | (Scope::User, Ctx::User(_)) => ctx,
            _ => Ctx::Common,
        }
    }

    /// The resolved value of `key` in `ctx`; a context of another scope reads the common one.
    pub(crate) fn resolved_at(&self, key: SettingKey, ctx: Ctx) -> Option<&Resolved> {
        let info = self.info(key)?;
        match self.ctx_for(key, ctx) {
            Ctx::Common => self.common.get(key.index()),
            _ => self.context(ctx)?.values.get(info.slot),
        }
    }

    pub(crate) fn resolved_at_mut(&mut self, key: SettingKey, ctx: Ctx) -> Option<&mut Resolved> {
        let slot = self.info(key)?.slot;
        match self.ctx_for(key, ctx) {
            Ctx::Common => self.common.get_mut(key.index()),
            _ => self.context_mut(ctx)?.values.get_mut(slot),
        }
    }

    pub(crate) fn running_at(&self, key: SettingKey, ctx: Ctx) -> Option<&SettingValue> {
        running_of(&self.pending, key, ctx, self.resolved_at(key, ctx))
    }

    /// Whether the running value of `key` in `ctx` comes from its rule.
    pub(crate) fn running_by_rule_at(&self, key: SettingKey, ctx: Ctx) -> Option<bool> {
        self.running_from_at(key, ctx)
            .map(|(position, _)| position.by_rule())
    }

    /// Where the running value of `key` in `ctx` comes from, and whether a limit bounds it.
    fn running_from_at(&self, key: SettingKey, ctx: Ctx) -> Option<(Position, bool)> {
        let resolved = self.resolved_at(key, ctx)?;
        Some(
            waiting(&self.pending, key, ctx)
                .map_or((resolved.position, resolved.clamped), |held| {
                    held.running_from
                }),
        )
    }

    pub(crate) fn limit_of(&self, key: SettingKey) -> Option<&Limit> {
        sorted_get(&self.limits, key)
    }

    // ----- resolution ------------------------------------------------------------------

    /// Walks the positions of `key` in `ctx`, from the strongest, until `visit` says stop: the
    /// order of the places of the engine (`Place`, in `engine.rs`), which its rankings read.
    pub(crate) fn visit_candidates(
        &self,
        key: SettingKey,
        ctx: Ctx,
        visit: &mut dyn FnMut(Position, CandidateRef<'_>) -> bool,
    ) {
        let Some(info) = self.info(key) else {
            return;
        };
        let sources = info.decl.sources;
        let context = self.context(ctx);
        let direct =
            |source: Source,
             addressed: bool,
             entry: Option<&SourceEntry>,
             visit: &mut dyn FnMut(Position, CandidateRef<'_>) -> bool| {
                entry.is_some_and(|entry| {
                    if !sources.contains(source) {
                        return false;
                    }
                    let position = Position::Direct {
                        source,
                        addressed,
                        platform: 0,
                        auto: matches!(entry.value, EntryValue::Auto),
                    };
                    visit_entry(position, &entry.value, entry.origin, visit)
                })
            };
        let group = self.group_profile(key, ctx);
        let profile =
            |source: Source, visit: &mut dyn FnMut(Position, CandidateRef<'_>) -> bool| {
                self.visit_profile(key, source, group, visit)
            };
        if let (Some(context), Scope::Track) = (context, info.decl.scope)
            && let Some(authority) = context.authority
            && let Some(value) = sorted_get(&context.imposed, key)
            && visit(
                Position::Imposed { authority },
                CandidateRef::Value(value, ValueOrigin::Code),
            )
        {
            return;
        }
        // The session: the entry aimed at this context, then the common one.
        let aimed = context.and_then(|c| sorted_get(&c.session, key));
        let common = self.session.get(key.index()).and_then(Option::as_ref);
        if direct(Source::Session, true, aimed, visit)
            || direct(Source::Session, false, common, visit)
            || profile(Source::Session, visit)
        {
            return;
        }
        // The user: the file of this profile, then the common file.
        let own_user = matches!(ctx, Ctx::User(_))
            .then(|| context.and_then(|c| c.own.get(key)))
            .flatten();
        let common = self.user.get(key.index()).and_then(Option::as_ref);
        if direct(Source::User, true, own_user, visit)
            || direct(Source::User, false, common, visit)
            || profile(Source::User, visit)
        {
            return;
        }
        // The scene of this world.
        let scene = matches!(ctx, Ctx::Track(_))
            .then(|| context.and_then(|c| c.own.get(key)))
            .flatten();
        if direct(Source::Scene, false, scene, visit) || profile(Source::Scene, visit) {
            return;
        }
        // The platforms that apply, the last of the order first.
        if sources.contains(Source::Platform) {
            for &platform in self.applying.iter().rev() {
                let Some(state) = self.platforms.get(platform) else {
                    continue;
                };
                if let Some(entry) = state.snapshot.get(key) {
                    let position = Position::Direct {
                        source: Source::Platform,
                        addressed: false,
                        platform: state.rank.unwrap_or_default(),
                        auto: matches!(entry.value, EntryValue::Auto),
                    };
                    if visit_entry(position, &entry.value, entry.origin, visit) {
                        return;
                    }
                }
            }
        }
        if profile(Source::Platform, visit)
            || direct(Source::Project, false, self.project.get(key), visit)
            || profile(Source::Project, visit)
            // The two positions of the file for all the projects, tried only for a setting that
            // takes that source: no search in its snapshot otherwise.
            || (sources.contains(Source::AllProjects)
                && (direct(
                    Source::AllProjects,
                    false,
                    self.all_projects.get(key),
                    visit,
                ) || profile(Source::AllProjects, visit)))
            || profile(Source::Declared, visit)
        {
            return;
        }
        visit(
            Position::Default {
                derived: info.decl.default.is_derived(),
            },
            CandidateRef::Default,
        );
    }

    /// The profile of the group of `key` chosen in `ctx`, when it gives `key` a value: the
    /// source its selector takes its value from, the selector, the entry.
    fn group_profile(
        &self,
        key: SettingKey,
        ctx: Ctx,
    ) -> Option<(Source, SettingKey, &profiles::ProfileEntry)> {
        let info = self.info(key)?;
        let selector = info.group_selector?;
        let state = self.resolved_at(selector, self.ctx_for(selector, ctx))?;
        let SettingValue::Name(name) = state.value else {
            return None;
        };
        // A profile the file for all the projects chooses gives no value to a setting that does
        // not take that source (`001-socle-du-moteur-et-reglages/227-reglages-decision-049-la-source-global-telle-que-le-lot-lecrit.md`, point 15).
        let source = state.position.source();
        if source == Source::AllProjects && !info.decl.sources.contains(Source::AllProjects) {
            return None;
        }
        let entry = self.book.find(selector, name)?.get(key)?;
        Some((source, selector, entry))
    }

    /// What the profile chosen in common by the level of the group of `key` gives `key`, when
    /// it gives it a value (`setting.selector.list`, the groups that depart from their level).
    pub(crate) fn level_choice(&self, key: SettingKey) -> Option<&EntryValue> {
        self.group_profile(key, Ctx::Common)
            .map(|(_, _, entry)| &entry.value)
    }

    /// The value the profiles chosen in `source` give `key`, if any: the free profiles first,
    /// the strongest first, then `group`, the profile of its group.
    fn visit_profile(
        &self,
        key: SettingKey,
        source: Source,
        group: Option<(Source, SettingKey, &profiles::ProfileEntry)>,
        visit: &mut dyn FnMut(Position, CandidateRef<'_>) -> bool,
    ) -> bool {
        for &selector in &self.book.free_order {
            let chosen = self
                .resolved_at(selector, Ctx::Common)
                .filter(|state| state.value == SettingValue::Bool(true))
                .filter(|state| state.position.source() == source);
            if chosen.is_some()
                && let Some(entry) = self
                    .book
                    .free(selector)
                    .and_then(|profile| profile.get(key))
                && visit_entry(
                    Position::Profile { source, selector },
                    &entry.value,
                    entry.origin,
                    visit,
                )
            {
                return true;
            }
        }
        match group {
            Some((chosen, selector, entry)) if chosen == source => {
                let position = Position::Profile { source, selector };
                visit_entry(position, &entry.value, entry.origin, visit)
            }
            _ => false,
        }
    }

    /// The default of `key` in `ctx`: the value of the declaration, or that of its rule brought
    /// within its bounds; whether the rule gave a value out of its bounds.
    /// A value of the rule that is not of the kind of its setting goes to `released`.
    pub(crate) fn derive(
        &self,
        key: SettingKey,
        ctx: Ctx,
        released: &mut Vec<SettingValue>,
    ) -> (SettingValue, bool) {
        let lookup = LookupAt {
            registry: self,
            ctx,
        };
        self.derive_through(key, &lookup, released)
    }

    /// The default of `key` as [`Self::derive`] gives it, its rule reading the settings through
    /// `lookup`: the resolved values, or, for a dry run, the values tried in their place.
    pub(crate) fn derive_through(
        &self,
        key: SettingKey,
        lookup: &dyn SettingLookup,
        released: &mut Vec<SettingValue>,
    ) -> (SettingValue, bool) {
        self.derive_on(key, (&self.facts, lookup), released)
    }

    /// What `auto` of `key` would give on `facts`, the settings read at their common values,
    /// as the resolution gives it: the kind, the bounds and the limit of the device applied.
    /// None for a setting whose default is not derived.
    pub(crate) fn auto_on_facts(&self, key: SettingKey, facts: &FactSet) -> Option<SettingValue> {
        let info = self.info(key)?;
        if !matches!(info.decl.default, DefaultRule::Derived { .. }) {
            return None;
        }
        let lookup = LookupAt {
            registry: self,
            ctx: Ctx::Common,
        };
        // A command's own call, off the path of a frame: what it lets go is dropped here.
        let mut released = Vec::new();
        let (value, _) = self.derive_on(key, (facts, &lookup), &mut released);
        Some(match self.limit_of(key) {
            Some(limit) => clamp_to_limit(value, limit).0,
            None => value,
        })
    }

    /// [`Self::derive_through`] on the facts given.
    fn derive_on(
        &self,
        key: SettingKey,
        (facts, lookup): (&FactSet, &dyn SettingLookup),
        released: &mut Vec<SettingValue>,
    ) -> (SettingValue, bool) {
        let Some(info) = self.info(key) else {
            return (SettingValue::Empty, false);
        };
        let DefaultRule::Derived { rule, reads } = info.decl.default else {
            return (info.declared.clone(), false);
        };
        let mut value = rule(&FactView::with_settings(facts, reads, lookup));
        if info.kind.check(&value).is_err() {
            release_into(value, released);
            return (info.declared.clone(), true);
        }
        // The form the field gives back, so that the value compares and clamps as a written one
        // does: a rule may give an integer for a float, or items of a list in another form.
        info.kind.canonicalize(&mut value);
        match info.leaf.range {
            Some(range) => clamp_to_range(value, range),
            None => (value, false),
        }
    }

    /// Whether the resolution takes the value of `candidate` at `position`: a value of a
    /// profile beyond a limit of the device is passed over under the policy `refuse`, and
    /// `auto` stands only for a derived default. The provenance asks the same.
    pub(crate) fn admits(
        &self,
        key: SettingKey,
        position: Position,
        candidate: &CandidateRef<'_>,
    ) -> bool {
        match candidate {
            CandidateRef::Value(value, _) => {
                !(matches!(position, Position::Profile { .. })
                    && self.own.profile_limit_policy == ProfileLimitPolicy::Refuse
                    && self.limit_of(key).is_some_and(|limit| beyond(value, limit)))
            }
            CandidateRef::Auto(_) => self
                .info(key)
                .is_some_and(|info| info.decl.default.is_derived()),
            CandidateRef::Default => true,
        }
    }

    /// Resolves `key` in `ctx`: the first position that has a value, then the limits.
    /// What the rule of a derived default gives that is not of its kind goes to `released`.
    pub(crate) fn resolve(
        &self,
        key: SettingKey,
        ctx: Ctx,
        released: &mut Vec<SettingValue>,
    ) -> Resolved {
        let lookup = LookupAt {
            registry: self,
            ctx,
        };
        self.resolve_through(key, ctx, &lookup, released)
    }

    /// Resolves `key` in `ctx` as [`Self::resolve`] does, a derived default (the declared one,
    /// or an `auto` at any position) reading the settings through `lookup`: the resolved values,
    /// or, for a dry run, the values tried in their place.
    pub(crate) fn resolve_through(
        &self,
        key: SettingKey,
        ctx: Ctx,
        lookup: &dyn SettingLookup,
        released: &mut Vec<SettingValue>,
    ) -> Resolved {
        let limit = self.limit_of(key);
        let mut found: Option<(Position, SettingValue, bool)> = None;
        self.visit_candidates(key, ctx, &mut |position, candidate| {
            if !self.admits(key, position, &candidate) {
                return false;
            }
            let (value, derived_clamped) = match candidate {
                CandidateRef::Value(value, _) => (value.clone(), false),
                CandidateRef::Auto(_) | CandidateRef::Default => {
                    self.derive_through(key, lookup, released)
                }
            };
            found = Some((position, value, derived_clamped));
            true
        });
        let (position, value, derived_clamped) = found.unwrap_or((
            Position::Default { derived: false },
            SettingValue::Empty,
            false,
        ));
        let (value, clamped) = match limit {
            Some(limit) => clamp_to_limit(value, limit),
            None => (value, false),
        };
        Resolved {
            clamped,
            derived_clamped,
            ..Resolved::new(value, position)
        }
    }
}

/// What a position holds.
pub(crate) enum CandidateRef<'a> {
    Value(&'a SettingValue, ValueOrigin),
    Auto(ValueOrigin),
    Default,
}

/// Visits the value of an entry of a source or of a profile.
fn visit_entry(
    position: Position,
    value: &EntryValue,
    origin: ValueOrigin,
    visit: &mut dyn FnMut(Position, CandidateRef<'_>) -> bool,
) -> bool {
    match value {
        EntryValue::Value(value) => visit(position, CandidateRef::Value(value, origin)),
        EntryValue::Auto => visit(position, CandidateRef::Auto(origin)),
    }
}

/// The rank of the entry of `key` in a table sorted by key: a search by halves.
pub(crate) fn sorted_at<T>(table: &[(SettingKey, T)], key: SettingKey) -> Option<usize> {
    table.binary_search_by_key(&key, |(held, _)| *held).ok()
}

/// The entry of `key` in a table sorted by key.
pub(crate) fn sorted_get<T>(table: &[(SettingKey, T)], key: SettingKey) -> Option<&T> {
    sorted_at(table, key)
        .and_then(|at| table.get(at))
        .map(|(_, value)| value)
}

/// Whether `value` lies beyond `limit`.
pub(crate) fn beyond(value: &SettingValue, limit: &Limit) -> bool {
    let below = limit
        .min
        .as_ref()
        .and_then(|min| value.compare_number(min))
        .is_some_and(core::cmp::Ordering::is_lt);
    let above = limit
        .max
        .as_ref()
        .and_then(|max| value.compare_number(max))
        .is_some_and(core::cmp::Ordering::is_gt);
    below || above
}

/// `value` brought within `limit`; whether it had to be.
fn clamp_to_limit(value: SettingValue, limit: &Limit) -> (SettingValue, bool) {
    if let Some(min) = &limit.min
        && value
            .compare_number(min)
            .is_some_and(core::cmp::Ordering::is_lt)
    {
        return (min.clone(), true);
    }
    if let Some(max) = &limit.max
        && value
            .compare_number(max)
            .is_some_and(core::cmp::Ordering::is_gt)
    {
        return (max.clone(), true);
    }
    (value, false)
}

/// `value` brought within the declared `range`; whether it had to be.
fn clamp_to_range(value: SettingValue, range: t3dd_reflect::NumericRange) -> (SettingValue, bool) {
    use t3dd_reflect::NumericRange;
    match (&value, range) {
        (SettingValue::Signed(number), NumericRange::Signed { min, max }) => {
            let held = (*number).clamp(min, max);
            (SettingValue::Signed(held), held != *number)
        }
        (SettingValue::Unsigned(number), NumericRange::Unsigned { min, max }) => {
            let held = (*number).clamp(min, max);
            (SettingValue::Unsigned(held), held != *number)
        }
        (SettingValue::Float(number), NumericRange::Float { min, max }) => {
            let held = number.clamp(min, max);
            (
                SettingValue::Float(held),
                held.to_bits() != number.to_bits(),
            )
        }
        _ => (value, false),
    }
}

/// The settings of a registry, seen from one context, for a derived rule.
struct LookupAt<'r> {
    registry: &'r SettingsRegistry,
    ctx: Ctx,
}

impl SettingLookup for LookupAt<'_> {
    fn setting(&self, name: &str) -> Option<&SettingValue> {
        let crate::index::Lookup::Found { key, .. } = self.registry.index.lookup(name) else {
            return None;
        };
        let ctx = self.registry.ctx_for(key, self.ctx);
        self.registry
            .resolved_at(key, ctx)
            .map(|resolved| &resolved.value)
    }
}

/// The values of the `simulation` settings of an authority, imposed on a world that does not
/// decide, from a step.
#[derive(Clone, Debug, PartialEq)]
pub struct ImposedValues {
    pub(crate) authority: TrackId,
    pub(crate) entries: Vec<(SettingKey, SettingValue)>,
    /// Whether settings of another class than `simulation` may be among them
    /// (`ImposedSettings::Named`).
    pub(crate) named: bool,
}

/// Which settings of a world are imposed on another.
#[derive(Clone, Copy, Debug)]
pub enum ImposedSettings<'a> {
    /// Every setting of the class `simulation`: an authority on a world that does not decide.
    Simulation,
    /// These settings of a track, whatever their class: those of the clock that two worlds share.
    Named(&'a [SettingRef]),
}

impl ImposedValues {
    /// No value yet, imposed by `authority`.
    pub fn new(authority: TrackId) -> Self {
        Self {
            authority,
            entries: Vec::new(),
            named: false,
        }
    }

    /// Adds the value of `key`.
    pub fn push(&mut self, key: SettingKey, value: SettingValue) {
        self.entries.push((key, value));
    }

    /// The world that decides.
    pub fn authority(&self) -> TrackId {
        self.authority
    }

    /// The settings and their values.
    pub fn iter(&self) -> impl Iterator<Item = (SettingKey, &SettingValue)> {
        self.entries.iter().map(|(key, value)| (*key, value))
    }

    /// The count of values.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether there is none.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }
}

/// The module that declares the settings of the registry and of its files: the foundation's
/// domain `setting`, under which `SettingsBuilder::new` declares the registry's own set.
pub const SETTING_MODULE: ModuleName = ModuleName("setting");

/// The declaration of the settings of the registry itself: always present.
pub(crate) fn own_set() -> &'static SettingSetDecl {
    RegistrySettings::DECL
}

/// The size a buffer of a version is made with (`setting.delta_capacity`).
pub(crate) fn delta_capacity(own: &RegistrySettings) -> usize {
    usize::try_from(own.delta_capacity).unwrap_or(usize::MAX)
}

/// The scopes whose values each context of theirs holds, by the slot of their stores: the
/// rank of each is its slot.
#[derive(Clone, Copy)]
enum ScopeSlot {
    Track,
    Output,
    User,
}

t3dd_base::define_choice_table!(pub(crate) ScopeSlot { Track, Output, User });

/// What a debug build asserts when it writes a running value back into the copy of its set: a
/// running value is of the kind of its setting, so the write cannot miss.
const RUNNING_VALUE_FITS: &str = "a running value fits its field";

/// What a debug build asserts when it writes a resolved value into the copy of its set: a
/// resolved value is of the kind of its setting, so the write cannot miss.
const RESOLVED_VALUE_FITS: &str = "a resolved value fits its field";

/// The scopes with stores of their own: track, output, user.
pub(crate) const COPIED_SCOPES: usize = ScopeSlot::ALL.len();

/// The rank of the stores of a scope: track, output, user; none for a global setting.
pub(crate) const fn scope_rank(scope: Scope) -> Option<usize> {
    let slot = match scope {
        Scope::Global => return None,
        Scope::Track => ScopeSlot::Track,
        Scope::Output => ScopeSlot::Output,
        Scope::User => ScopeSlot::User,
    };
    Some(slot.rank())
}

/// The key at a rank of the dense stores.
pub(crate) fn key_at(at: usize) -> Option<SettingKey> {
    u32::try_from(at).ok().map(SettingKey)
}

/// The copies of the sets for a context: the running common values, and the context's own
/// for the settings of its scope. A world receives every set; an output or a user profile
/// only the sets with fields of its scope, the only ones it reads.
pub(crate) fn copies_for(registry: &SettingsRegistry, ctx: Ctx) -> PublishedCopies {
    let mut copies = PublishedCopies::default();
    let only = match ctx {
        Ctx::Output(_) => scope_rank(Scope::Output),
        Ctx::User(_) => scope_rank(Scope::User),
        Ctx::Common | Ctx::Track(_) => None,
    };
    for (rank, state) in registry.sets.iter().enumerate() {
        if only.is_some_and(|scope| !state.scoped[scope]) {
            continue;
        }
        let mut copy = state.reference.clone_set();
        let mut by_rule = FieldBits::for_fields(state.decl.settings.len());
        for key in &state.members {
            let Some(info) = registry.info(*key) else {
                continue;
            };
            let inner = registry.ctx_for(*key, ctx);
            if info.key_slot.is_none() && registry.running_by_rule_at(*key, inner) == Some(true) {
                by_rule.mark(info.field);
            }
            if inner != Ctx::Common
                && let Some(value) = registry.running_at(*key, inner)
            {
                // A running value is of the kind of its setting: the write cannot miss.
                let written = write_at(&mut *copy, info.field, info.key_slot, value);
                debug_assert!(written.is_ok(), "{RUNNING_VALUE_FITS}");
            }
        }
        copies.push(rank, copy, by_rule);
    }
    copies
}

/// The value of the setting at `field` of `set`, or of the key `slot` of a setting per key.
pub(crate) fn read_at(
    set: &dyn SettingSetValue,
    field: FieldIndex,
    slot: Option<u32>,
) -> SettingValue {
    match slot.and_then(|slot| usize::try_from(slot).ok()) {
        Some(slot) => set.read_keyed(field, slot),
        None => set.read(field),
    }
}

/// The running value of `key` in `ctx`: the one a value waiting for its reload keeps, or the
/// resolved one, `resolved`. Reads fields apart, so that a caller may write elsewhere meanwhile.
pub(crate) fn running_of<'a>(
    pending: &'a [Pending],
    key: SettingKey,
    ctx: Ctx,
    resolved: Option<&'a Resolved>,
) -> Option<&'a SettingValue> {
    waiting(pending, key, ctx)
        .map(|pending| &pending.running)
        .or_else(|| resolved.map(|held| &held.value))
}

/// The wait of `key` in `ctx`, when its value waits for a reload.
fn waiting(pending: &[Pending], key: SettingKey, ctx: Ctx) -> Option<&Pending> {
    pending
        .iter()
        .find(|pending| pending.key == key && pending.ctx == ctx)
}

/// Puts `value` in the setting at `field` of `set`, or in the key `slot` of a setting per
/// key, as a running value is published: the former text or list leaves for `released`, to
/// be freed off the frame, never in the settings task.
pub(crate) fn put_at(
    set: &mut dyn SettingSetValue,
    field: FieldIndex,
    slot: Option<u32>,
    value: &SettingValue,
    released: &mut Vec<SettingValue>,
) -> Result<(), crate::value::KindMismatch> {
    // A key holds a scalar; a field may hold a text even when the new value holds none (an
    // optional text that empties), so it is swapped too.
    if slot.is_some() {
        return write_at(set, field, slot, value);
    }
    let mut moved = value.clone();
    let swapped = set.swap(field, &mut moved);
    release_into(moved, released);
    swapped
}

/// A value done with, into `released`, when it holds the heap (a text, a list): freed off the
/// frame, never in it; a scalar holds nothing to free. The one writing of this rule, for the
/// registry, its modules and the service of the settings, which see it here; nothing outside
/// the crate does.
pub(crate) fn release_into(value: SettingValue, released: &mut Vec<SettingValue>) {
    if !value.is_scalar() {
        released.push(value);
    }
}

/// Writes the setting at `field` of `set`, or the key `slot` of a setting per key.
pub(crate) fn write_at(
    set: &mut dyn SettingSetValue,
    field: FieldIndex,
    slot: Option<u32>,
    value: &SettingValue,
) -> Result<(), crate::value::KindMismatch> {
    match slot.and_then(|slot| usize::try_from(slot).ok()) {
        Some(slot) => set.write_keyed(field, slot, value),
        None => set.write(field, value),
    }
}
