//! The declaration of a system (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md §3.9): static, written by `#[system]`, and
//! what building it gives — its accesses, its activation, and its node for the scheduler.

use std::sync::Arc;

use t3dd_base::{ModuleName, is_dotted_name};
use t3dd_reflect::ValueKind;
use t3dd_settings::{DeclIndex, Lookup, ReloadTarget, SettingKey, TakesEffect};
use t3dd_tasks::{NodeKind, NodeOrigin, NodeRank, NodeSpec};

use crate::change::step::NodeRewind;
use crate::deferred::AuthorityCheck;
use crate::entity::world::WorldId;
use crate::query::AccessMode;
use crate::registry::decl::{ComponentDecl, Role};
use crate::registry::error::{EcsError, codes};
use crate::registry::frozen::FrozenTypes;
use crate::stage::access::{AccessKey, AccessList};
use crate::stage::node::{EventReaders, StageNode, WriterCell};

/// A constraint of order, by the stable name of a system or the name of a set of systems: the
/// compiler of the graph resolves it to the place of the other node.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum SystemOrder {
    /// This system runs after that one.
    After(&'static str),
    /// This system runs before that one.
    Before(&'static str),
}

/// The name of a phase of the step: the names and their meaning are the template's
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`), never this crate's.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PhaseName(pub &'static str);

/// How a system is woken (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.6), drawn from what it declares.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Activation {
    /// Its plan gives no block when no type, resource or event it reads moved since its last
    /// run (one read per type). A system that reads nothing runs once.
    OnChange,
    /// It reads a resource that changes at each step (the clock): it runs at each step.
    EveryStep,
    /// It asks to be called back at a step (`WakeAt`): no block before it, unless a type it
    /// reads moved.
    AtDeadline,
    /// Declared: it runs at each pass, and keeps its track awake.
    Always,
}

/// What a system is to the prediction and to the classes of state (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md
/// §3.17.1, §3.20): declared by `#[system(predicted)]`, `#[system(cosmetic)]`,
/// `#[system(derived)]`, and checked when the system is built, never at a step.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct SystemClasses {
    /// In the graph of resimulation of a track in the scope `marked`, and in the step of a
    /// world whose authority is elsewhere: its queries that write keep the entities predicted
    /// there (unless it is `derived`), those that only read see every entity; it reads no type
    /// `cosmetic`, filters on none, and reads no event nor resource a system `cosmetic` emits
    /// or writes (`ecs.cosmetic_read_by_predicted`); its body calls only the maths of
    /// `t3dd_math`.
    pub predicted: bool,
    /// Local to each machine (the class B of the animation): it writes only types `cosmetic`,
    /// and no resource `predicted`; with the deferred writer, it says `touches(…)` and
    /// `destroys_with(…)` of types `cosmetic` (`ecs.cosmetic_write_refused`).
    pub cosmetic: bool,
    /// It writes only types of the role `derived`, deduced from others, and gives the same
    /// result when it runs twice; with the deferred writer, it says `touches(…)` and
    /// `destroys_with(…)` of types `derived` (`ecs.derived_write_refused`): never filtered by
    /// entity.
    pub derived: bool,
}

/// What a system of a class may not write, create, add, remove or destroy (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md
/// precision 24 points 35 (a) and 39 (a), (b)): one rule, read when the system is built and by
/// the code the derivation writes for each type of its `touches(…)` and `destroys_with(…)`, so
/// that the two give the same verdict.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ReachRule {
    /// A system `cosmetic` reaches a type that is not `cosmetic`.
    NotCosmetic,
    /// A system `derived` reaches a type that is not of the role `derived`.
    NotDerived,
}

impl ReachRule {
    /// What the refusal at compile time says: the rule, and what to write instead.
    pub const fn reason(self) -> &'static str {
        match self {
            Self::NotCosmetic => {
                t3dd_base::joined_text!(
                    "a system `cosmetic` writes, touches and destroys only types `cosmetic` (`",
                    codes::COSMETIC_WRITE_REFUSED.as_str(),
                    "`): declare the type `cosmetic`, or take it out of `touches` and `destroys_with`"
                )
            }
            Self::NotDerived => {
                t3dd_base::joined_text!(
                    "a system `derived` writes, touches and destroys only types of the role `derived` (`",
                    codes::DERIVED_WRITE_REFUSED.as_str(),
                    "`): declare the type `derived`, or take it out of `touches` and `destroys_with`"
                )
            }
        }
    }
}

impl SystemClasses {
    /// The rule a type of `decl` breaks when a system of these classes writes it, says it
    /// touches it, or says the entities it destroys carry it; `None` when it may.
    pub const fn reach_refusal(self, decl: &ComponentDecl) -> Option<ReachRule> {
        if self.cosmetic && !decl.cosmetic {
            Some(ReachRule::NotCosmetic)
        } else if self.derived && !matches!(decl.role, Role::Derived) {
            Some(ReachRule::NotDerived)
        } else {
            None
        }
    }
}

/// The declaration of a system, written by `#[system]`.
#[derive(Clone, Copy, Debug)]
pub struct SystemDecl {
    /// Its stable name, `module.system`.
    pub name: &'static str,
    /// The module that owns it.
    pub module: &'static str,
    /// Builds it for one world and one place of a graph: its parameters, its accesses, its
    /// node. Out of a frame, without the world.
    pub build: fn(&SystemSetup<'_>) -> Result<BuiltSystem, EcsError>,
    /// Whether it needs the world in exclusive mode: a barrier in the graph.
    pub exclusive: bool,
    /// Whether it is declared to run at each pass (`always`).
    pub always: bool,
    /// Its constraints of order.
    pub order: &'static [SystemOrder],
    /// The phase it runs in; `None`: the one the template gives the systems by default.
    pub phase: Option<PhaseName>,
    /// What it is to the prediction and to the classes of state.
    pub classes: SystemClasses,
    /// The family of systems of a cadence and a budget it is a member of
    /// (`#[system(family = "npc_decide")]`), a `NameKey` of one segment; the family, its
    /// cadence and its budget are the template's (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`). An exclusive system is never
    /// one (`ecs.family_on_exclusive`).
    pub family: Option<&'static str>,
    /// The types it creates, adds or removes by deferred changes (`touches(A, B)`; `touches()`:
    /// none); `None`: every type. A system that declares it sends its events by `EventOutbox`,
    /// never by its deferred writer. Read when it is built: by the rules of its classes (a
    /// system `cosmetic` or `derived` that takes the deferred writer names types of its class),
    /// and to say whether it is of the authority (`BuiltSystem::authority_only`), which decides
    /// whether a world whose authority is elsewhere runs it. In such a world, and in the
    /// scope `all` of the going back, the node of plan refuses a record outside it (`006-systemes-ressources-et-couts.md` precision 24
    /// point 36); any other world trusts the declaration.
    pub touches: Option<&'static [&'static ComponentDecl]>,
    /// The types an entity it destroys carries (`destroys_with(C)`; `destroys_with()`: it
    /// destroys none); `None`: any entity. Read when it is built by the rules of its classes: a
    /// system `cosmetic` or `derived` that takes the deferred writer declares it, of types of
    /// its class (`006-systemes-ressources-et-couts.md` precision 24 point 39 (a)). Where the records are checked (see
    /// `touches`), an entity that carries another type, but for those the engine sets itself, is
    /// not destroyed (precision 24 points 36 and 39 (a)).
    pub destroys_with: Option<&'static [&'static ComponentDecl]>,
    /// The key of the setting that gives the count of passes the system is compiled in
    /// (`#[system(passes = EcsSpatialSettings::DEPTH_PASSES_NAME)]`, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27
    /// points 2 and 22 (b)): one node per pass, built with `SystemSetup::pass` from 0, in the
    /// order of the passes, without a part of the step, a budget nor a quota; the count read
    /// when the graph is compiled, a change of it compiling the graph again. `None`: one node.
    /// Never on an exclusive system nor a member of a family (`ecs.passes_refused`).
    pub passes: Option<&'static str>,
}

/// What `ecs.passes_refused` says of an exclusive system: the text the derivation says too.
const PASSES_ON_EXCLUSIVE: &str = t3dd_ecs_macros::refusal_text!(passes_on_exclusive);

/// What `ecs.passes_refused` says of a member of a family: the text the derivation says too.
const PASSES_IN_FAMILY: &str = t3dd_ecs_macros::refusal_text!(passes_in_family);

/// What `ecs.passes_refused` says of a key that breaks the grammar: the text the derivation
/// says too.
const PASSES_KEY_INVALID: &str = t3dd_ecs_macros::refusal_text!(passes_key_invalid);

/// What `ecs.passes_refused` says of a setting the index does not hold.
const PASSES_UNKNOWN: &str =
    "no setting of the build has this key: declare it, or name one that is";

/// What `ecs.passes_refused` says of a setting that is not an integer with bounds.
const PASSES_NOT_BOUNDED: &str = "the count of passes is an integer with bounds (`range(a..=b)`): a count without bounds would make a graph of any size";

/// What `ecs.passes_refused` says of a setting whose new value does not take effect at a reload
/// that compiles the graph of the step again (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 15).
const PASSES_NOT_AT_A_RELOAD: &str = "the count of passes is read when the graph of the step is compiled: its setting takes effect at a reload that compiles the graph again (`takes_effect = reload(resource(\"step_graph\"))`, the module or the host), never at the next boundary, where its value would change and nothing with it";

/// The reload of the graph of the steps of a world: what a setting read when that graph is
/// compiled waits for (`takes_effect = reload(resource("step_graph"))`), and what node S3 of
/// the host of the modules says reloaded once the graphs compiled with its new value are in
/// force (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md precision 55).
pub const STEP_GRAPH_RELOAD: ReloadTarget = ReloadTarget::Resource("step_graph");

/// Whether a new value of a setting taking effect `takes_effect` compiles the graph of the step
/// again: a reload of the graph, of the module that owns the system, or of the host.
fn recompiles_the_graph(takes_effect: TakesEffect) -> bool {
    matches!(
        takes_effect,
        TakesEffect::Reload {
            target: STEP_GRAPH_RELOAD | ReloadTarget::Module | ReloadTarget::Host,
            ..
        }
    )
}

impl SystemDecl {
    /// Builds the system (`build`). `ecs.passes_refused` for a system in passes that is
    /// exclusive, a member of a family, or whose key breaks the grammar: what a declaration
    /// written by hand may say, which the derivation refuses when it compiles.
    /// `ecs.session_resource_in_simulation` in a graph of the simulation alone
    /// (`BuiltSystem::simulates`).
    pub fn build_for(&self, setup: &SystemSetup<'_>) -> Result<BuiltSystem, EcsError> {
        if let Some(setting) = self.passes {
            if self.exclusive {
                return Err(self.passes_refused(setting, PASSES_ON_EXCLUSIVE));
            }
            if self.family.is_some() {
                return Err(self.passes_refused(setting, PASSES_IN_FAMILY));
            }
            if !is_dotted_name(setting) {
                return Err(self.passes_refused(setting, PASSES_KEY_INVALID));
            }
        }
        let mut built = (self.build)(setup)?;
        if setup.simulation_alone && !built.simulates(setup.types)? {
            built.left_out = true;
        }
        Ok(built)
    }

    /// The refusal of the passes `setting` of the system, said why (`ecs.passes_refused`).
    fn passes_refused(&self, setting: &'static str, reason: &'static str) -> EcsError {
        EcsError::PassesRefused {
            system: self.name,
            setting,
            reason,
        }
    }

    /// The key of the setting of the passes of the system in `index`, found by its name or a
    /// former one, not judged (`passes_setting` judges it): `None` for a system without passes
    /// or a setting the index does not hold. Without allocating.
    pub fn passes_key(&self, index: &DeclIndex) -> Option<SettingKey> {
        match index.lookup(self.passes?) {
            Lookup::Found { key, .. } => Some(key),
            _ => None,
        }
    }

    /// The setting of the passes of the system, judged in the index of the settings of the
    /// build: what the compiler of the graph of the step calls before it reads the count
    /// there
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md
    /// precision 27 point 22 (b);
    /// `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` A12.71).
    /// `Ok(None)` for a system without passes; the key of the setting otherwise, found by its
    /// name or a former one. `ecs.passes_refused` when the index holds no such setting, one whose
    /// new value does not take effect at a reload that compiles the graph again
    /// (`007-placement-hierarchie-replication-et-reflexion.md` precision 31 point 15),
    /// or one that is not an integer with bounds. Out of a frame: it makes the starting value
    /// of the set to read the reflection of its field.
    pub fn passes_setting(&self, index: &DeclIndex) -> Result<Option<SettingKey>, EcsError> {
        let Some(setting) = self.passes else {
            return Ok(None);
        };
        let refused = |reason| self.passes_refused(setting, reason);
        let key = self.passes_key(index).ok_or(refused(PASSES_UNKNOWN))?;
        let (set, field) = index.location(key).ok_or(refused(PASSES_UNKNOWN))?;
        let decl = set
            .settings
            .get(field.index())
            .ok_or(refused(PASSES_UNKNOWN))?;
        let rank = decl
            .path
            .first()
            .and_then(|&rank| usize::try_from(rank).ok())
            .ok_or(refused(PASSES_UNKNOWN))?;
        let host = index.host().ok_or(refused(PASSES_UNKNOWN))?;
        let made = (set.new_default)(&host);
        let bounded = made.type_desc().fields.get(rank).is_some_and(|field| {
            matches!(field.value_kind, ValueKind::Int { .. }) && field.range.is_some()
        });
        if !bounded {
            return Err(refused(PASSES_NOT_BOUNDED));
        }
        if !recompiles_the_graph(decl.takes_effect) {
            return Err(refused(PASSES_NOT_AT_A_RELOAD));
        }
        Ok(Some(key))
    }
}

/// What the one that assembles a graph lends every building of its systems
/// (`SystemSetup::with_host`): read by a parameter that knows it, never by the world. Its
/// `Debug` says only whether one is lent.
#[derive(Clone, Copy)]
pub(crate) struct SetupHost<'a>(Option<&'a (dyn core::any::Any + Send + Sync)>);

impl<'a> SetupHost<'a> {
    /// What is lent, if anything.
    pub(crate) fn get(self) -> Option<&'a (dyn core::any::Any + Send + Sync)> {
        self.0
    }
}

impl core::fmt::Debug for SetupHost<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.write_str(if self.0.is_some() { "lent" } else { "none" })
    }
}

/// What the building of a system is told: the world its graph is compiled for, the types of
/// that world, the place the node will take in the graph — its rank, which the compiler of
/// the graph knows before it pushes the node (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/011-api-publique.md precision 24 point 3) —, the
/// pass of the step it is built for, the graph it is in, and what the one that assembles the
/// graph lends its systems.
#[derive(Clone, Copy, Debug)]
pub struct SystemSetup<'a> {
    /// The world the graph is compiled for.
    pub world: WorldId,
    /// The types of that world.
    pub types: &'a FrozenTypes,
    /// The rank of the node in its graph: the writer of a system that records deferred changes
    /// is the one of (graph, rank), its records in the order of `SystemId(rank)`.
    pub rank: NodeRank,
    /// The rank of the pass in the step, for a family of `n` passes per step: one node per
    /// pass, built with `pass` from 0 to n − 1, each at its own rank (`011-api-publique.md` precision 24 point 4);
    /// 0 out of such a family.
    pub pass: u32,
    /// The count of the passes of the step the system is compiled in: the value of the setting
    /// a system declared in passes names, as the graph read it when it was compiled, or the
    /// passes of its family of sub-steps; 1 otherwise (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 46 point
    /// 1). What a system that shares its work between its passes reads, never the setting
    /// itself, whose value may have changed since the graph was compiled.
    pub passes: u32,
    /// Whether the graph is the resimulation of a track in the scope `marked` (a client, which
    /// replays the entities it marks `Predicted`): the queries of a system `predicted`, not
    /// `derived`, keep the rows of `Predicted`. False for every other graph, the resimulation
    /// of a track in the scope `all` among them (it replays every entity that has a type
    /// `predicted`: no filter).
    pub resim: bool,
    /// The mode of authority of the world of the graph: `Remote` leaves out the systems of the
    /// authority (`BuiltSystem::authority_only`), and keeps the queries of a system
    /// `predicted`, not `derived`, to the rows of `Predicted`.
    pub authority: AuthorityCheck,
    /// Whether the graph runs the systems of simulation alone (`BuiltSystem::simulates`): that of
    /// an authority played beside its mirror. False for every other graph.
    pub simulation_alone: bool,
    /// What the one that assembles the graph lends the building of each of its systems
    /// (`with_host`, `NeedBuild::host`); none by default.
    pub(crate) host: SetupHost<'a>,
}

impl<'a> SystemSetup<'a> {
    /// The setup of a node of rank `rank` of a graph of `world`, of types `types`: the pass 0
    /// of a step of one pass, not a resimulation, a world that is its own authority.
    pub const fn new(world: WorldId, types: &'a FrozenTypes, rank: NodeRank) -> Self {
        Self {
            world,
            types,
            rank,
            pass: 0,
            passes: 1,
            resim: false,
            authority: AuthorityCheck::Off,
            simulation_alone: false,
            host: SetupHost(None),
        }
    }

    /// The same setup, for the pass `pass` of the step.
    pub const fn with_pass(self, pass: u32) -> Self {
        Self { pass, ..self }
    }

    /// The same setup, for a system compiled in `passes` passes of the step.
    pub const fn with_passes(self, passes: u32) -> Self {
        Self { passes, ..self }
    }

    /// The same setup, for the graph of a resimulation in the scope `marked` (`true`), or any
    /// other graph (`false`, a resimulation in the scope `all` among them).
    pub const fn with_resim(self, resim: bool) -> Self {
        Self { resim, ..self }
    }

    /// The same setup, for a world of this mode of authority.
    pub const fn with_authority(self, authority: AuthorityCheck) -> Self {
        Self { authority, ..self }
    }

    /// The same setup, for a graph that runs the systems of simulation alone.
    pub const fn with_simulation_alone(self, simulation_alone: bool) -> Self {
        Self {
            simulation_alone,
            ..self
        }
    }

    /// The same setup, `host` lent to the building of each system: the one that assembles the
    /// graph gives it to the parameters that know it (`NeedBuild::host`), which convert it;
    /// the world never reads it.
    pub const fn with_host(self, host: &'a (dyn core::any::Any + Send + Sync)) -> Self {
        Self {
            host: SetupHost(Some(host)),
            ..self
        }
    }
}

/// A type of event a system reads or emits, or a resource it reads or writes, by its stable
/// name: what the check of a graph reads (`GraphSystems::check`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct SharedUse {
    pub(crate) key: AccessKey,
    pub(crate) mode: AccessMode,
    pub(crate) name: &'static str,
}

/// A system built for one place of one graph: its accesses, its activation, and its node.
pub struct BuiltSystem {
    /// Its stable name.
    pub name: &'static str,
    /// The module that owns it.
    pub module: &'static str,
    /// Its rank in its graph.
    pub rank: NodeRank,
    /// What it reads and writes.
    pub accesses: AccessList,
    /// How it is woken.
    pub activation: Activation,
    /// What it is to the prediction and to the classes of state, as declared.
    pub classes: SystemClasses,
    /// Whether it is a system of the authority: not `predicted`, it writes a type
    /// `replicated` by a query, or changes the structure without `touches(…)` or with a
    /// `touches(…)` that names a type `replicated`, or is exclusive. A world whose authority is
    /// elsewhere does not run it: what it would write comes from the network.
    pub authority_only: bool,
    /// Whether it is left out of its graph: of the authority, built for a world whose
    /// authority is elsewhere (`SystemSetup::authority`), or a system that does not simulate in a
    /// graph of the simulation alone (`SystemSetup::simulation_alone`). Its graph places no node for it.
    pub(crate) left_out: bool,
    /// The mode of authority it was built for: its graph keeps it, and a world of another
    /// mode refuses the graph (`006-systemes-ressources-et-couts.md` precision 24 point 37 (a)).
    pub(crate) authority: AuthorityCheck,
    /// The types of events it reads and emits and the resources it reads and writes, by name.
    pub(crate) shared: Vec<SharedUse>,
    pub(crate) node: StageNode,
    pub(crate) readers: EventReaders,
    /// The world and the stamp of the types it was built for: a graph of another refuses it.
    pub(crate) world: WorldId,
    pub(crate) stamp: u64,
    /// The writer of its deferred changes, for a system that records them.
    pub(crate) writer: Option<WriterCell>,
    /// The rewind its node holds: where each plan notes its version, read by the view of the
    /// systems of its graph (`GraphSystems::systems`).
    pub(crate) rewind: Arc<NodeRewind>,
}

impl BuiltSystem {
    /// Whether it is an exclusive node.
    pub fn is_exclusive(&self) -> bool {
        matches!(self.node, StageNode::Exclusive(_))
    }

    /// Whether its graph leaves it out: a system of the authority (`authority_only`) built for
    /// a world whose authority is elsewhere. The compiler of the graph places no node for it,
    /// and `GraphSystems::add` lists it (`GraphSystems::left_out`).
    pub fn left_out(&self) -> bool {
        self.left_out
    }

    /// The step it asked to be called back at, if it has `WakeAt` and asked: at a fixed step,
    /// the earlier of the step asked and of the step its instant falls on, the least of these
    /// over a graph being what the end of the step reads (`World::next_deadline`); under a
    /// variable step, the step asked alone, or none, while an instant waits (the step it falls
    /// on is known only when that step comes, and `World::next_deadline` gives the next step).
    pub fn deadline(&self) -> Option<u64> {
        match &self.node {
            StageNode::Parallel(node) => node.deadline(),
            StageNode::Exclusive(_) => None,
        }
    }

    /// Its node, for the scheduler.
    pub fn into_node_kind(self) -> NodeKind {
        self.node.into_kind()
    }

    /// The spec of its node: its name, its module, what it reads and writes, a system by its
    /// origin. Its constraints of order and its band are the compiler's of the graph.
    pub fn into_node_spec(self) -> NodeSpec {
        let access = self.accesses.to_access_set();
        let name = self.name;
        let module = ModuleName(self.module);
        let mut spec = NodeSpec::new(name, module, self.into_node_kind());
        spec.access = access;
        spec.origin = NodeOrigin::System;
        spec
    }
}

impl core::fmt::Debug for BuiltSystem {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("BuiltSystem")
            .field("name", &self.name)
            .field("rank", &self.rank)
            .field("activation", &self.activation)
            .field("classes", &self.classes)
            .field("authority_only", &self.authority_only)
            .field("left_out", &self.left_out)
            .field("accesses", &self.accesses)
            .finish()
    }
}
