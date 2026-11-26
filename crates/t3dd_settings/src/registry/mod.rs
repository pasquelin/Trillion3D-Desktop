//! The registry: one owner, held by the conductor and moved into the settings task when work
//! waits (`docs/design/reglages.md` §3.1, §3.10). Six sources, one rule of composition for the
//! profiles, the limits of the device, the derived defaults, the provenance, the versions.
//!
//! The values live densely: one resolved value per setting for the common context, and one
//! per setting of each scope for each live world, output or user profile. A resolution walks
//! at most twelve positions, then the limits. Nothing is done when nothing changes.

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

pub(crate) use build::NS_PER_MS;
pub use build::{CommandLineSetting, FreezeReport, SettingsBuilder, SettingsError};
pub(crate) use engine::Wait;
use kind::SettingKind;
use profiles::ProfileBook;
use publish::{PublishTarget, PublishedCopies, TrackDelta};
pub use shape::{CompiledShape, ProfileCompiler};
use types::{Candidate, Position, Provenance, ProvenanceRow};

/// A context of values: the common one, or one live world, output or user profile.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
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
    /// The running common values: what `current` gives, and where a write is checked.
    pub(crate) reference: Box<dyn SettingSetValue>,
    /// The fields of the reference changed by the last batch.
    pub(crate) changed: FieldBits,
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
            reference: self.reference.clone_set(),
            changed: self.changed.clone(),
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

/// A live world, output or user profile.
pub(crate) struct Context {
    pub(crate) name: ContextName,
    /// One resolved value per setting of its scope.
    pub(crate) values: Vec<Resolved>,
    /// Its entries of the session, sorted.
    pub(crate) session: Vec<(SettingKey, SourceEntry)>,
    /// Its own source: the scene of a world, the file of a user profile.
    pub(crate) own: SourceSnapshot,
    /// The values imposed by the world that decides, sorted (a world only).
    pub(crate) imposed: Vec<(SettingKey, SettingValue)>,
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
    fn target(&self) -> PublishTarget {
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
type Work = Reverse<(u32, u32, Ctx)>;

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
    /// S2, one version at most (`docs/design/reglages.md`, amendment 16, point 2).
    pub(crate) pass: engine::Pass,
    /// Whether a source is judged by the check of its sets, whole, on the structure it gives
    /// (§3.8, step 7; amendment 19, points 35 and 38): from the moment the files are shaped at
    /// the freeze, which judges the sources installed before, each in turn.
    pub(crate) checks_sets: bool,
    /// The lists of the judgment of a source, kept from one judgment to the next.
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
        let address = core::ptr::from_ref(decl).addr();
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
            return Some(&**reference);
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

    /// The facts the registry holds.
    pub fn facts(&self) -> &FactSet {
        &self.facts
    }

    /// When the next fact that gives means back matures: the conductor gives a batch then.
    pub fn next_fact_due(&self) -> Option<Nanos> {
        self.waiting_facts.iter().map(|fact| fact.due).min()
    }

    /// The sets whose common values the last batch changed: for `settings_changed` of their
    /// modules, with the changed fields and the running values.
    pub fn changed_sets(
        &self,
    ) -> impl Iterator<Item = (&'static SettingSetDecl, &FieldBits, &dyn SettingSetValue)> {
        self.sets
            .iter()
            .filter(|state| !state.changed.is_clear())
            .map(|state| (state.decl, &state.changed, &*state.reference))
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

    pub(crate) fn limit_of(&self, key: SettingKey) -> Option<&Limit> {
        sorted_get(&self.limits, key)
    }

    // ----- resolution ------------------------------------------------------------------

    /// Walks the positions of `key` in `ctx`, from the strongest, until `visit` says stop.
    pub(crate) fn visit_candidates(
        &self,
        key: SettingKey,
        ctx: Ctx,
        visit: &mut dyn FnMut(Position, CandidateRef<'_>) -> bool,
    ) {
        self.visit_candidates_with(key, ctx, None, visit);
    }

    /// The same walk, with `substitute` in the place of what its position holds: a source
    /// judged as it will be, the line it poses, or nothing where it poses none
    /// (`docs/design/reglages.md` §3.8, step 7; amendment 19, point 38).
    pub(crate) fn visit_candidates_with(
        &self,
        key: SettingKey,
        ctx: Ctx,
        substitute: Option<Substitute<'_>>,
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
                if !sources.contains(source) {
                    return false;
                }
                at_place(substitute, Position::direct(source, addressed), entry).is_some_and(
                    |(value, origin)| {
                        let position = Position::Direct {
                            source,
                            addressed,
                            platform: 0,
                            auto: matches!(value, EntryValue::Auto),
                        };
                        visit_entry(position, value, origin, visit)
                    },
                )
            };
        // The profile of its group: the one substituted, chosen where its selector is.
        let group: GroupEntry<'_> = match substitute {
            Some(Substitute {
                position: Position::Profile { source, selector },
                entry,
            }) if info.group_selector == Some(selector) => {
                entry.map(|(value, origin)| (source, selector, value, origin))
            }
            _ => self
                .group_profile(key, ctx)
                .map(|(source, selector, entry)| (source, selector, &entry.value, entry.origin)),
        };
        let profile =
            |source: Source, visit: &mut dyn FnMut(Position, CandidateRef<'_>) -> bool| {
                self.visit_profile(key, source, (group, substitute), visit)
            };
        if let (Some(context), true) = (context, info.decl.simulation)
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
                let rank = state.rank.unwrap_or_default();
                let place = Position::Direct {
                    source: Source::Platform,
                    addressed: false,
                    platform: rank,
                    auto: false,
                };
                if let Some((value, origin)) = at_place(substitute, place, state.snapshot.get(key))
                {
                    let position = Position::Direct {
                        source: Source::Platform,
                        addressed: false,
                        platform: rank,
                        auto: matches!(value, EntryValue::Auto),
                    };
                    if visit_entry(position, value, origin, visit) {
                        return;
                    }
                }
            }
        }
        if profile(Source::Platform, visit)
            || direct(Source::Project, false, self.project.get(key), visit)
            || profile(Source::Project, visit)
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
        let selector = self.info(key)?.group_selector?;
        let state = self.resolved_at(selector, self.ctx_for(selector, ctx))?;
        let SettingValue::Name(name) = state.value else {
            return None;
        };
        let entry = self.book.find(selector, name)?.get(key)?;
        Some((state.position.source(), selector, entry))
    }

    /// What the profile chosen in common by the level of the group of `key` gives `key`, when
    /// it gives it a value (`setting.selector.list`, the groups that depart from their level).
    pub(crate) fn level_choice(&self, key: SettingKey) -> Option<&EntryValue> {
        self.group_profile(key, Ctx::Common)
            .map(|(_, _, entry)| &entry.value)
    }

    /// The value the profiles chosen in `source` give `key`, if any: the free profiles first,
    /// the strongest first, then `group`, the profile of its group.
    /// A free profile substituted is chosen in its source, whether its selector is on or not:
    /// it is judged as it gives its values.
    fn visit_profile(
        &self,
        key: SettingKey,
        source: Source,
        (group, substitute): (GroupEntry<'_>, Option<Substitute<'_>>),
        visit: &mut dyn FnMut(Position, CandidateRef<'_>) -> bool,
    ) -> bool {
        // The free profile substituted in this source, until its place in the order.
        let mut substituted = substitute.and_then(|substitute| match substitute.position {
            Position::Profile {
                source: chosen,
                selector,
            } if chosen == source && self.is_free_selector(selector) => {
                Some((selector, substitute.entry))
            }
            _ => None,
        });
        for &selector in &self.book.free_order {
            let entry = match substituted {
                Some((held, entry)) if held == selector => {
                    substituted = None;
                    entry
                }
                _ => self
                    .resolved_at(selector, Ctx::Common)
                    .filter(|state| state.value == SettingValue::Bool(true))
                    .filter(|state| state.position.source() == source)
                    .and_then(|_| self.book.free(selector))
                    .and_then(|profile| profile.get(key))
                    .map(|entry| (&entry.value, entry.origin)),
            };
            if let Some((value, origin)) = entry
                && visit_entry(Position::Profile { source, selector }, value, origin, visit)
            {
                return true;
            }
        }
        // A free profile the book does not order yet: after those it orders.
        if let Some((selector, Some((value, origin)))) = substituted
            && visit_entry(Position::Profile { source, selector }, value, origin, visit)
        {
            return true;
        }
        match group {
            Some((chosen, selector, value, origin)) if chosen == source => {
                visit_entry(Position::Profile { source, selector }, value, origin, visit)
            }
            _ => false,
        }
    }

    /// Whether `selector` chooses a free profile.
    fn is_free_selector(&self, selector: SettingKey) -> bool {
        matches!(
            self.info(selector).and_then(|info| info.decl.selects),
            Some(crate::decl::Selects::Free(_))
        )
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
        let Some(info) = self.info(key) else {
            return (SettingValue::Empty, false);
        };
        let DefaultRule::Derived { rule, reads } = info.decl.default else {
            return (info.declared.clone(), false);
        };
        let lookup = LookupAt {
            registry: self,
            ctx,
        };
        let value = rule(&FactView::with_settings(&self.facts, reads, &lookup));
        if info.kind.check(&value).is_err() {
            if !value.is_scalar() {
                released.push(value);
            }
            return (info.declared.clone(), true);
        }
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
        self.resolve_with(key, ctx, None, released)
    }

    /// The resolution of `key` in `ctx` with `substitute` in the place of what its position
    /// holds: what a source judged gives, nothing in the registry changed. The one path of a
    /// resolution: `resolve` is this one without a substitute.
    pub(crate) fn resolve_with(
        &self,
        key: SettingKey,
        ctx: Ctx,
        substitute: Option<Substitute<'_>>,
        released: &mut Vec<SettingValue>,
    ) -> Resolved {
        let limit = self.limit_of(key);
        let mut found: Option<(Position, SettingValue, bool)> = None;
        self.visit_candidates_with(key, ctx, substitute, &mut |position, candidate| {
            if !self.admits(key, position, &candidate) {
                return false;
            }
            let (value, derived_clamped) = match candidate {
                CandidateRef::Value(value, _) => (value.clone(), false),
                CandidateRef::Auto(_) | CandidateRef::Default => self.derive(key, ctx, released),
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

/// The profile of the group of a setting, chosen in a source: the source, the selector, the
/// value and where it was written.
type GroupEntry<'a> = Option<(Source, SettingKey, &'a EntryValue, ValueOrigin)>;

/// A line put in the place of what a source holds, for the judgment of the sets it poses
/// (`docs/design/reglages.md` §3.8, step 7): the position of the source, and its line, or
/// none where it poses none.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Substitute<'a> {
    /// The position of the source: a direct entry (its source, whether it aims at a context,
    /// the rank of its platform), or the profile of a selector.
    pub(crate) position: Position,
    /// The line, and where it was written.
    pub(crate) entry: Option<(&'a EntryValue, ValueOrigin)>,
}

impl Substitute<'_> {
    /// Whether it stands at `place`.
    pub(crate) fn stands_at(&self, place: Position) -> bool {
        same_place(self.position, place)
    }
}

/// Whether two positions are one place of a resolution, whatever their values: the same
/// source, the same aim, the same platform, the same selector; `auto` does not count.
pub(crate) fn same_place(a: Position, b: Position) -> bool {
    match (a, b) {
        (
            Position::Direct {
                source,
                addressed,
                platform,
                ..
            },
            Position::Direct {
                source: other,
                addressed: aimed,
                platform: rank,
                ..
            },
        ) => source == other && addressed == aimed && platform == rank,
        (a, b) => a == b,
    }
}

/// What `place` gives: the line of `substitute` when it stands there, what it holds
/// otherwise.
fn at_place<'a>(
    substitute: Option<Substitute<'a>>,
    place: Position,
    held: Option<&'a SourceEntry>,
) -> Option<(&'a EntryValue, ValueOrigin)> {
    match substitute {
        Some(substitute) if substitute.stands_at(place) => substitute.entry,
        _ => held.map(|entry| (&entry.value, entry.origin)),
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

/// The entry of `key` in a table sorted by key.
pub(crate) fn sorted_get<T>(table: &[(SettingKey, T)], key: SettingKey) -> Option<&T> {
    table
        .binary_search_by_key(&key, |(held, _)| *held)
        .ok()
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
}

impl ImposedValues {
    /// No value yet, imposed by `authority`.
    pub fn new(authority: TrackId) -> Self {
        Self {
            authority,
            entries: Vec::new(),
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

/// The scopes with stores of their own: track, output, user.
pub(crate) const COPIED_SCOPES: usize = ScopeSlot::User as usize + 1;

/// The rank of the stores of a scope: track, output, user; none for a global setting.
pub(crate) const fn scope_rank(scope: Scope) -> Option<usize> {
    let slot = match scope {
        Scope::Global => return None,
        Scope::Track => ScopeSlot::Track,
        Scope::Output => ScopeSlot::Output,
        Scope::User => ScopeSlot::User,
    };
    Some(slot as usize)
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
        for key in &state.members {
            let Some(info) = registry.info(*key) else {
                continue;
            };
            let inner = registry.ctx_for(*key, ctx);
            if inner != Ctx::Common
                && let Some(value) = registry.running_at(*key, inner)
            {
                // A resolved value is of the kind of its setting: the write cannot miss.
                let written = write_at(&mut *copy, info.field, info.key_slot, value);
                debug_assert!(written.is_ok(), "a running value fits its field");
            }
        }
        copies.push(rank, copy);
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
    pending
        .iter()
        .find(|pending| pending.key == key && pending.ctx == ctx)
        .map(|pending| &pending.running)
        .or_else(|| resolved.map(|held| &held.value))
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
    if !moved.is_scalar() {
        released.push(moved);
    }
    swapped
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
