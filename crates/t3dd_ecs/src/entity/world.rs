//! The world: an owned value, without global state, movable into a batch of steps; and its
//! storage, held once per world in shared possession (form B, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md §3.9).
//!
//! The storage of a world (`WorldCells`) is infrastructure, not data of the game: one per
//! world, made with it, given back with it. It leaves the crate only as a `StorageShare`, an
//! opaque type without `Clone` that exposes the checked borrows and never the shared pointer;
//! a share is taken only through a `StorageBinding`, out of a step, when a graph is bound.
//! `world.status` counts the live shares and says whether a binding is open (DEC-115).
//!
//! The methods of `&mut World` are those of an exclusive node: each takes, in exclusive mode
//! and without waiting, every cell it touches. At a barrier nothing else runs and they always
//! succeed; otherwise they return `Busy`, a defect of ordering, never a race. Each checks
//! what it needs before it changes anything, so that it never stops half done.

use crate::room_to_free::RoomToFree;
use core::any::Any;
use core::mem;
use core::ops::Deref;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::borrow::Cow;
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::{Arc, OnceLock};

use atomic_refcell::{AtomicRef, AtomicRefCell, AtomicRefMut};
use t3dd_alloc::{CacheAligned, MemoryAccount, TrimReport, TrimScope, declare_account};
use t3dd_base::{HasErrorCode, NanoDuration, StableId};
use t3dd_collections::{BitSet, ContentHash, ContentHasher};
use t3dd_reflect::{Reflect, Reflected, value_as};
use t3dd_tasks::BindError;

use crate::change::log::{LOG_ACCOUNT, LastRemoval, StructureLog, is_removal};
use crate::change::step::{NodeWrites, RunVersions};
use crate::change::{VersionRange, WorldVersion};
use crate::deferred::AuthorityCheck;
use crate::deferred::batch::{Abandoned, batch_budget_of};
use crate::deferred::hooks::{Hooks, IndexFate, SinkTarget};
use crate::deferred::lanes::{DeferredCells, RekeyedDeferred};
use crate::deferred::plan::{ApplyRoom, ApplyState, MovedEntities};
use crate::deferred::reach::Reach;
use crate::entity::EntityHandle;
use crate::entity::bundle::{BundleVisitor, ComponentBundle};
use crate::entity::keyed::KeyedColumn;
use crate::entity::observer::{AppliedFrom, StructureKind, StructureObserver, StructureRecord};
use crate::entity::pairs::{Linked, PairColumn};
use crate::entity::table::{EntityTable, Location};
use crate::event::{EventCells, EventKey, RekeyedEvents};
use crate::identity::WorldSeed;
use crate::identity::stable_index::StableIndex;
use crate::identity::{Authority, Predicted, StableIdentity};
use crate::registry::archetype::{Archetype, ArchetypeGraph, EMPTY_ARCHETYPE};
use crate::registry::decl::{
    BundleValue, COMPANION_IN_ARCHETYPE, Component, ComponentDecl, GroupOf, OnTargetDestroyed,
    Storage, refuse_write_in_place,
};
use crate::registry::error::{BorrowNow, EcsError, RekeyRefusal, codes};
use crate::registry::frozen::FrozenTypes;
use crate::registry::rules::{EcsRules, RuleField, RuleFields, RulesApplied};
use crate::registry::{ArchetypeId, ComponentKey, KeyMap, RekeyReport};
use crate::resource::{
    NodeResources, RekeyedResources, ResourceCells, ResourceKey, SettingsCopies, first_draw_key,
};
use crate::settings::{RelationRules, RelationSlots};
use crate::storage::{
    BlockIndex, Change, ChunkExclusive, ColumnTrim, LayoutsGuard, RekeyedStores, RowAt, RowMove,
    RowTarget, StoreGuard, Stores, TakeOutAll,
};

/// The memory account of the data of the components: the chunks of the columns and the pages
/// of the keyed stores and of the links. Also the owner of what the world gives back at
/// `trim`, in the report.
pub const STORAGE_ACCOUNT: &str = "ecs.storage";

/// The memory account of the blocks of the table of the entities.
pub const ENTITIES_ACCOUNT: &str = "ecs.entities";

/// What a module of the socle places in a world being made, before its first entity: a
/// resource it keeps and the observer of the structure that keeps it. Each returns at once
/// for a world whose types do not hold its module (types built by hand without it).
type SocleKeeper = fn(&mut World) -> Result<(), EcsError>;

/// The keepers of the modules of the socle, run in this order by the creation of every world
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 6), after the observers the world has none of yet:
/// each places what its module keeps in every world. The table of the hierarchy and its
/// keeper, in this build.
const SOCLE_KEEPERS: [SocleKeeper; 1] = [World::keep_hierarchy];

/// The counter of the identities of the worlds of the process: the only counter of the
/// process in this crate, an identifier, not a state of the game. It starts at 1, without code
/// before `main`, and never comes back to a value (2⁶⁴ reservations).
static NEXT_WORLD_ID: AtomicU64 = AtomicU64::new(1);

/// The identity of a world: a graph is compiled for one world, and its nodes compare it with
/// the binding they are bound with.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct WorldId(u64);

impl WorldId {
    /// Reserves an identity, out of any world, without waiting: one relaxed operation on the
    /// counter of the process. Two engines of one process never share an identity.
    pub fn reserve() -> ReservedWorldId {
        ReservedWorldId(Self(NEXT_WORLD_ID.fetch_add(1, Ordering::Relaxed)))
    }

    /// The number of the identity.
    pub const fn raw(self) -> u64 {
        self.0
    }
}

/// An identity reserved for one world: neither `Clone` nor `Copy`, consumed by the creation
/// of its world, so that an identity serves one world only. Unused, it has nothing to give
/// back.
#[derive(Debug)]
pub struct ReservedWorldId(WorldId);

impl ReservedWorldId {
    /// The identity, which the compilation of the graphs of the world gives to each node.
    pub fn id(&self) -> WorldId {
        self.0
    }
}

/// A keyed store, borrowed without waiting.
pub(crate) type KeyedCell = AtomicRefCell<Box<dyn KeyedColumn>>;

/// A store of pairs, borrowed without waiting.
pub(crate) type PairCell = AtomicRefCell<Box<dyn PairColumn>>;

/// The storage of a world, held by the world and by the nodes bound to it.
pub(crate) struct WorldCells {
    pub(crate) id: WorldId,
    pub(crate) types: FrozenTypes,
    /// `ecs.chunk.spare_per_column`, the one rule a share reads in parallel (the nodes of the
    /// step `trim`), written at the boundary by `World::apply_rules`, read relaxed once per
    /// share: the rules themselves live in the world (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 25 point
    /// 31 (a)).
    pub(crate) spare_per_column: AtomicU32,
    /// `memory.returns_to_system`, the one fact a share reads in parallel, as above.
    pub(crate) returns_to_system: AtomicBool,
    pub(crate) stores: Stores,
    pub(crate) keyed: Box<[Option<KeyedCell>]>,
    pub(crate) pairs: Box<[Option<PairCell>]>,
    /// The table of the entities, alone on its cache line: the tasks that read it by handle
    /// write its borrow counter, never the line of the cells beside it.
    pub(crate) entities: CacheAligned<AtomicRefCell<EntityTable>>,
    pub(crate) archetypes: AtomicRefCell<ArchetypeGraph>,
    pub(crate) stable_index: AtomicRefCell<StableIndex>,
    /// The key of `StableIdentity` in this build.
    pub(crate) stable_key: Option<ComponentKey>,
    /// The types of links, in the order of their stable names: the order of the cleaning.
    pub(crate) relations_by_name: Box<[ComponentKey]>,
    /// What becomes of a link when its target is destroyed, by the key of its type (one byte
    /// per type, `RelationRules`): the rule its type declares, or its key of the setting
    /// `ecs.relation.on_target_destroyed.*`, taken at the boundary (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 79 point 1).
    /// Read the same by the plan, the destruction at once, the extraction and the
    /// dry run of `entity.destroy` on a share.
    pub(crate) relation_rules: RelationRules,
    /// The keyed types: what a destruction empties, without a look at the other types.
    pub(crate) keyed_keys: Box<[ComponentKey]>,
    /// The types whose stores the plan of an application replays at once, by key: the
    /// stable identity, and the dense types declared `replace_recorded`, so that the plan
    /// compares a value given with the value held (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 points 11
    /// and 22 (g)). Built once: one read per step of the plan, whatever the count of types.
    pub(crate) replayed: BitSet,
    /// The same, with the authority and the switch of the predicted entities, which a world in
    /// `remote` reads in its plan too.
    pub(crate) replayed_remote: BitSet,
    /// The keys of `Authority` and of `Predicted` in this build: what the plan of a world in
    /// `remote` reads, found once.
    pub(crate) authority_key: Option<ComponentKey>,
    pub(crate) predicted_key: Option<ComponentKey>,
    /// The key of the companion of each type, by key (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point
    /// 15): `None` for a type without one, read only for a type whose declaration has one.
    pub(crate) companions: Box<[Option<ComponentKey>]>,
    /// The keyed types and the types of links, in the order of their stable names: what a
    /// fingerprint merges with the types of an archetype.
    pub(crate) outside_by_name: Box<[ComponentKey]>,
    /// The order of the entities with an identity, kept between two fingerprints.
    pub(crate) identity_order: AtomicRefCell<Vec<(StableId, EntityHandle)>>,
    /// The targets of a link of a fingerprint of identity, sorted, kept between two calls.
    pub(crate) link_order: AtomicRefCell<Vec<(u128, ContentHash)>>,
    /// The hashers of a fingerprint by component, one per type covered, kept between two calls.
    pub(crate) component_hashers: AtomicRefCell<Vec<(&'static str, ContentHasher)>>,
    /// The hasher of each type in a fingerprint by component, by key.
    pub(crate) hasher_slots: AtomicRefCell<Vec<u32>>,
    /// The structure log (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.6), written by the exclusive code, read by the
    /// readers of the steps and of the boundary.
    pub(crate) log: AtomicRefCell<StructureLog>,
    /// The version of the last removal given to the log, read without borrowing it
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md precision 31 point 45).
    pub(crate) last_removal: LastRemoval,
    /// The gaps the readers of the log met (`log_gaps` of `world.status`).
    pub(crate) log_gaps: AtomicU64,
    /// The versions under this one may miss records the log could not take while it was read
    /// elsewhere: a gap for a reader older than it, never a silence.
    pub(crate) log_unwritten_until: AtomicU64,
    /// The applications whose records the log could not take: what a reader that goes on from
    /// its mark (`LogMark`) compares, so that each loss is said once while the version stays.
    pub(crate) log_refusals: AtomicU64,
    /// The versions of the step open, or of the boundary out of a step: what a run of a share
    /// is checked against.
    pub(crate) run_versions: RunVersions,
    /// The shares of the nodes of a graph: while one lives, a graph is bound to the world.
    shares: AtomicU32,
    /// The shares taken for the upkeep of the storage alone (`StorageBinding::upkeep_share`):
    /// they hold the storage, never a graph bound to the world (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md §3.9).
    upkeep_shares: AtomicU32,
    pub(crate) bindings: AtomicU32,
    /// The lanes of the deferred writers, the steps the plan leaves each store, the sinks of
    /// the removed rows (lot L5).
    pub(crate) deferred: DeferredCells,
    /// The resources, by key.
    pub(crate) resources: ResourceCells,
    /// The rings of the events, by key.
    pub(crate) events: EventCells,
    /// The key of the generator of the world, computed once from its seed.
    pub(crate) draw_key: AtomicU64,
    /// The copies of the settings the world reads.
    pub(crate) settings: AtomicRefCell<SettingsCopies>,
    /// The version the last version of the settings was applied at.
    pub(crate) settings_version: AtomicU64,
    /// The bytes the nodes of the step `trim` gave back, summed by their shares, since the
    /// world last read them (`World::take_trimmed_by_nodes`).
    pub(crate) trimmed_by_nodes: AtomicU64,
    /// The trims of the world that succeeded (`World::trim`), counted: a parameter that holds
    /// room of its own gives it back at the first plan that sees the count move
    /// (`StorageShare::trims`).
    pub(crate) trims: AtomicU64,
    /// The reserved handles of the creation batches dropped before their end
    /// (`CreationBatch::drop`), given back at the next step or the next batch
    /// (`World::take_abandoned`).
    pub(crate) abandoned: Arc<Abandoned>,
    /// "A trim is asked" (`World::set_trim_requested`): raised by the conductor when it launches
    /// a lot of service that trims where memory returns to the system, with the nodes of the
    /// step `trim` made present, out of any step; let down by it when that lot comes back or is
    /// refused (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md, A37.1 and A37.3). The plan of each of these
    /// nodes reads it first, and without it walks nothing.
    pub(crate) trim_requested: AtomicBool,
    /// What `world.status` counts and says, written where it changes, read on the world and on
    /// a share alike (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 52 point 2).
    pub(crate) tally: WorldTally,
    /// The bytes the lists of the applications of the deferred changes keep between two, the
    /// lists of the steps of the stores apart: counted once at the end of an application, in a
    /// step or out of one, of a change made at once and of a plan stopped, only when their room
    /// moved (`ApplyState::held_moved`), and at a trim and at new keys; written only when they
    /// changed. What `resident_bytes` reads of them, on the world and on a share alike; a
    /// reader never counts them (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 79 point 5).
    pub(crate) apply_held: AtomicU64,
    /// The bytes of the lists of the steps of the stores the applications keep
    /// (`ApplyState::ops`), a running sum moved where they change room: where a step is pushed
    /// (`Planner::op`) and where a plan exchanges them with the cells of the stores
    /// (`Planner::finish`); set by a trim and by new keys. Never a walk at an application.
    pub(crate) apply_steps_bytes: AtomicU64,
    /// What the nodes of the photo reach by their share: the shadow and the segments of each
    /// store predicted, and what `world.rollback.status` reads on a share (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md
    /// §3.17.2; precision 82, draft): empty while the window is zero.
    #[cfg(feature = "rollback")]
    pub(crate) rollback: crate::rollback::RollbackCells,
}

/// Fixed (format): the words of the first identity refused, in `WorldTally`: the entity, its
/// holder, the head of the name of its system.
const IDENTITY_FIRST_WORDS: usize = 3;
/// Fixed (format): the word of the mode of authority that waits, in `WorldTally`: none.
const AUTHORITY_WAITS_NONE: u8 = 0;
/// Fixed (format): the mode `off` waits.
const AUTHORITY_WAITS_OFF: u8 = 1;
/// Fixed (format): the mode `remote` waits.
const AUTHORITY_WAITS_REMOTE: u8 = 2;

/// What the world counts and says without a walk (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 52 points 2, 3,
/// 6 (a) and 10 (d)): counters of refusals, the rules and the mode of authority that wait, the
/// mark of a running pair, the news its structure events say, and the reload of its types.
/// Each is written where it is counted or where it changes, relaxed, never by a step that
/// refuses nothing; read on the world and on a share of its storage by `WorldCells::status`.
#[derive(Debug, Default)]
pub(crate) struct WorldTally {
    /// The stable identities refused since the world was made.
    pub(crate) identities_refused: AtomicU64,
    /// The changes refused for a value whose reference lies deeper than a path can name.
    pub(crate) values_refused: AtomicU64,
    /// The deferred changes refused.
    pub(crate) deferred_refused: AtomicU64,
    /// The changes of an entity of another machine refused in a world in `remote`.
    pub(crate) authority_refused: AtomicU64,
    /// The records refused for a row not said, and the first system that made one.
    pub(crate) rows_unsaid: AtomicU64,
    pub(crate) rows_unsaid_first: OnceLock<&'static str>,
    /// The groups of creation batches applied alone, bigger than their bound.
    pub(crate) oversized_groups: AtomicU64,
    /// The applications of batches `World` or `Cell` past their part of the step.
    pub(crate) world_batch_over_budget: AtomicU64,
    /// The times the empty tails of the archetypes passed their bound, upward.
    pub(crate) tail_fragmented_warnings: AtomicU64,
    /// The bytes kept after the last trim where memory never returns to the system.
    pub(crate) trim_kept_bytes: AtomicU64,
    /// The fields of the rules given that wait (`RuleFields`, its bits).
    rules_waiting: AtomicU32,
    /// The mode of authority that waits (`AUTHORITY_WAITS_*`).
    authority_waiting: AtomicU8,
    /// Whether the chunk rule read the first-level cache: set at the creation and when rules
    /// are taken.
    chunk_rule_read_the_cache: AtomicBool,
    /// The second trigger of the structure events (`World::tell_structure`): raised by one at
    /// each thing to say that does not move the version of the world, a refused identity or
    /// the outcome of a reload of the types.
    pub(crate) news: AtomicU64,
    /// The mark of a running pair (`World::set_pair_running`, `WorldCells::pair_running`).
    pair_running: AtomicBool,
    /// The count of identities refused the last `world.identity_refused` said: the first
    /// refusal past it is kept in `identity_first`.
    pub(crate) identity_told: AtomicU64,
    /// The first identity refused since the last event: the entity refused, the entity that
    /// holds the identity, the head of the name of the system that wrote it (0 for none).
    pub(crate) identity_first: [AtomicU64; IDENTITY_FIRST_WORDS],
    /// The reload of the types asked and its last outcome (`World::ask_rekey`,
    /// `World::types_reloaded`): written at node 1 and by the service, out of a step.
    pub(crate) types_reload: AtomicRefCell<TypesReloadState>,
}

/// The reload of the types a world was asked, and the outcome of the last one.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TypesReloadState {
    /// The call that asked the reload still waiting, if one does.
    pub(crate) asked: Option<u64>,
    /// The outcome of the last reload, refusal included.
    pub(crate) last: Option<TypesReloadOutcome>,
    /// The outcomes kept since the world was made: `world.types_reloaded` says each once.
    pub(crate) outcomes: u64,
}

/// The outcome of a reload of the types of a world in a running host (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md
/// precision 52 point 10 (d)): the call that asked it, and what the new keys gave, or why they
/// were refused.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TypesReloadOutcome {
    /// The call that asked it.
    pub invocation: u64,
    /// What the new keys gave, or the refusal.
    pub result: Result<RekeyReport, EcsError>,
}

impl TypesReloadOutcome {
    /// The words of `world.types_reloaded`: the call, 1 when the world took new keys, the types
    /// and the archetypes of the new keys, the records of the log written again, the head of
    /// the code of the refusal or 0.
    pub(crate) fn words(&self) -> t3dd_command::EventPayload {
        match self.result {
            Ok(report) => [
                self.invocation,
                u64::from(report != RekeyReport::default()),
                u64::from(report.types_kept.saturating_add(report.types_added)),
                u64::from(report.archetypes),
                report.log_records,
                0,
            ],
            Err(error) => [
                self.invocation,
                0,
                0,
                0,
                0,
                t3dd_collections::name_head(error.code().as_str()),
            ],
        }
    }
}

impl WorldTally {
    /// The tally of a new world whose chunk rule read the cache or not.
    fn new(read_the_cache: bool) -> Self {
        let tally = Self::default();
        tally
            .chunk_rule_read_the_cache
            .store(read_the_cache, Ordering::Relaxed);
        tally
    }

    /// Adds `n` to `counter`: nothing written for none.
    #[inline]
    pub(crate) fn add(counter: &AtomicU64, n: u64) {
        if n > 0 {
            counter.fetch_add(n, Ordering::Relaxed);
        }
    }

    /// Counts one identity refused, `entity` held by `holder`, written by the system `system`
    /// (empty for none): the first refusal since the last `world.identity_refused` keeps its
    /// three words; one more piece of news.
    pub(crate) fn identity_refused(
        &self,
        entity: EntityHandle,
        holder: EntityHandle,
        system: &str,
    ) {
        let before = self.identities_refused.fetch_add(1, Ordering::Relaxed);
        if before == self.identity_told.load(Ordering::Relaxed) {
            let [refused, held, author] = &self.identity_first;
            refused.store(entity.raw().to_word(), Ordering::Relaxed);
            held.store(holder.raw().to_word(), Ordering::Relaxed);
            author.store(
                if system.is_empty() {
                    0
                } else {
                    t3dd_collections::name_head(system)
                },
                Ordering::Relaxed,
            );
        }
        self.news.fetch_add(1, Ordering::Relaxed);
    }

    /// The fields of the rules and the mode of authority that wait are now these: written only
    /// when they changed.
    fn set_waiting(&self, fields: RuleFields, authority: Option<AuthorityCheck>) {
        let word = match authority {
            None => AUTHORITY_WAITS_NONE,
            Some(AuthorityCheck::Off) => AUTHORITY_WAITS_OFF,
            Some(AuthorityCheck::Remote) => AUTHORITY_WAITS_REMOTE,
        };
        if self.rules_waiting.load(Ordering::Relaxed) != fields.bits() {
            self.rules_waiting.store(fields.bits(), Ordering::Relaxed);
        }
        if self.authority_waiting.load(Ordering::Relaxed) != word {
            self.authority_waiting.store(word, Ordering::Relaxed);
        }
    }

    /// The fields of the rules that wait.
    fn rules_waiting(&self) -> RuleFields {
        RuleFields::of_bits(self.rules_waiting.load(Ordering::Relaxed))
    }

    /// The mode of authority that waits.
    fn authority_waiting(&self) -> Option<AuthorityCheck> {
        match self.authority_waiting.load(Ordering::Relaxed) {
            AUTHORITY_WAITS_OFF => Some(AuthorityCheck::Off),
            AUTHORITY_WAITS_REMOTE => Some(AuthorityCheck::Remote),
            _ => None,
        }
    }
}

/// What a reload of the types to a freeze would do, read on the cells without a table made
/// (`WorldCells::reload_outlook`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ReloadOutlook {
    /// The declarations are the world's: nothing changes.
    Same,
    /// The world is one side of a running pair: refused.
    PairRunning,
    /// The reload would be refused for a type, named when the world knows it.
    Refused {
        ty: Option<&'static str>,
        reason: RekeyRefusal,
    },
    /// The types kept and added.
    Rekeys { kept: u32, added: u32 },
}

/// Which types of a world a reload forgets: those the map of the keys gives no new key (the
/// reload and the application of new keys prepared before), or those the new freeze holds
/// under none of its stable names and former names, read without a table made (the dry run of
/// `world.types.reload`). Both find a type as `FrozenTypes::key_map_to` does: by its stable
/// name or a former name, components, resources and events alike.
#[derive(Clone, Copy)]
pub(crate) enum Forgotten<'a> {
    /// By the map of the keys.
    ByMap(&'a KeyMap),
    /// By the names of the types of `new`, those of the world being `old`.
    ByNames {
        old: &'a FrozenTypes,
        new: &'a FrozenTypes,
    },
}

impl Forgotten<'_> {
    /// Whether the type of component `key` is forgotten.
    fn component(self, key: ComponentKey) -> bool {
        match self {
            Self::ByMap(map) => map.component(key).is_none(),
            Self::ByNames { old, new } => old.forgets(key, new),
        }
    }

    /// Whether the resource of `key` is forgotten.
    fn resource(self, key: ResourceKey) -> bool {
        match self {
            Self::ByMap(map) => map.resource(key).is_none(),
            Self::ByNames { old, new } => {
                old.resources().forgotten_in(key, new.resources()).is_some()
            }
        }
    }

    /// Whether the type of event of `key` is forgotten.
    fn event(self, key: EventKey) -> bool {
        match self {
            Self::ByMap(map) => map.event(key).is_none(),
            Self::ByNames { old, new } => old.events().forgotten_in(key, new.events()).is_some(),
        }
    }
}

impl WorldCells {
    /// Refuses (`TypeGone`) the first type `gone` says forgotten that the world still holds, the
    /// type named: an archetype that has it, even empty, a keyed value or a link, then a
    /// resource placed, then an event in a queue, each in the order of the keys. The one
    /// judgement of a reload, the same for its dry run (read in shared mode), its first phase
    /// and the application of new keys prepared before (read again, the world having been
    /// written in between); nothing allocated. A store, a cell or a ring borrowed elsewhere,
    /// which an exclusive call never meets, counts as holding.
    pub(crate) fn refuse_held_gone(&self, gone: Forgotten<'_>) -> Result<(), EcsError> {
        match self.held_gone(gone)? {
            Some(ty) => Err(EcsError::RekeyRefused {
                ty: Some(ty),
                reason: RekeyRefusal::TypeGone,
            }),
            None => Ok(()),
        }
    }

    /// The stable name of the first type `gone` says forgotten that the world still holds, in
    /// the order `refuse_held_gone` judges them; `None` when it holds none.
    fn held_gone(&self, gone: Forgotten<'_>) -> Result<Option<&'static str>, EcsError> {
        let old = &self.types;
        let archetypes = self.archetypes()?;
        for key in old.keys().filter(|&key| gone.component(key)) {
            if archetypes.iter().any(|(_, archetype)| archetype.has(key)) || self.holds_values(key)
            {
                return Ok(Some(old.name_of(key)));
            }
        }
        let resources = old.resources();
        // What the world holds first, one read; the names of the new types only for it.
        for key in resources.keys() {
            if self.resources.holds(key) && gone.resource(key) {
                return Ok(Some(
                    resources.decl(key).map_or("", |decl| decl.desc.stable_name),
                ));
            }
        }
        let events = old.events();
        for key in events.keys() {
            if self.events.holds(key) && gone.event(key) {
                return Ok(Some(
                    events.decl(key).map_or("", |decl| decl.desc.stable_name),
                ));
            }
        }
        Ok(None)
    }

    /// Whether a keyed store or a store of links of `key` holds values; a store borrowed
    /// elsewhere, which an exclusive call never meets, counts as holding.
    fn holds_values(&self, key: ComponentKey) -> bool {
        let keyed = self
            .keyed(key)
            .is_ok_and(|cell| cell.try_borrow().map_or(true, |store| store.len() > 0));
        keyed
            || self
                .pairs(key)
                .is_ok_and(|cell| cell.try_borrow().map_or(true, |store| store.len() > 0))
    }

    /// Whether a holder of the storage other than the world lives: a binding, a share of a node
    /// of a graph, or a share of upkeep. So it is in a running host, whose graphs are bound: new
    /// keys then wait for its point of service (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 79 point 4).
    pub(crate) fn storage_held(&self) -> bool {
        self.bindings.load(Ordering::Acquire) > 0 || self.shares_alive() > 0
    }

    /// What a reload of the types to `frozen` would do, read in shared mode, without a table
    /// made and without allocation, in the order of the call (`world.types.reload`): a running
    /// pair, the comparison of the declarations, type by type
    /// (`FrozenTypes::rekey_refusal`, the type named), and, for a type `frozen` forgets,
    /// whether the world still holds it (`refuse_held_gone`, the judgement of the reload). The
    /// archetypes and the records of the log are counted only by the reload itself.
    pub(crate) fn reload_outlook(&self, frozen: &FrozenTypes) -> Result<ReloadOutlook, EcsError> {
        let types = &self.types;
        if types.same_declarations(frozen) {
            return Ok(ReloadOutlook::Same);
        }
        if self.pair_running() {
            return Ok(ReloadOutlook::PairRunning);
        }
        if let Some((ty, reason)) = types.rekey_refusal(frozen) {
            return Ok(ReloadOutlook::Refused {
                ty: Some(ty),
                reason,
            });
        }
        let gone = Forgotten::ByNames {
            old: types,
            new: frozen,
        };
        if let Some(ty) = self.held_gone(gone)? {
            return Ok(ReloadOutlook::Refused {
                ty: Some(ty),
                reason: RekeyRefusal::TypeGone,
            });
        }
        let kept = types.kept_in(frozen);
        let added = t3dd_base::saturated_u32(frozen.len()).saturating_sub(kept);
        Ok(ReloadOutlook::Rekeys { kept, added })
    }

    /// Whether the world carries the mark of a running pair: one read, on the world and on a
    /// share alike (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 52 point 6 (a)). False until a loop of pairs
    /// sets it (`World::set_pair_running`).
    pub fn pair_running(&self) -> bool {
        self.tally.pair_running.load(Ordering::Acquire)
    }

    /// Whether a reload of the types was asked and waits for the service
    /// (`World::ask_rekey`). A cell borrowed elsewhere, which a read at the boundary never
    /// meets, reads as waiting.
    pub(crate) fn types_waiting(&self) -> bool {
        self.tally
            .types_reload
            .try_borrow()
            .map_or(true, |state| state.asked.is_some())
    }

    /// What `world.status` shows of the world: the counts of its cells, read in shared mode,
    /// and its tally; the same on the world and on a share of its storage (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md
    /// precision 52 point 2). The current version is that of the boundary out of a step, the
    /// first version of the step open in one.
    pub(crate) fn status(&self) -> Result<WorldStatus, EcsError> {
        let entities = self.entities()?;
        let archetypes = self.archetypes()?;
        let mut chunks = 0_u64;
        for (id, _) in archetypes.iter() {
            let count = u64::try_from(self.stores.chunk_count(id)?).unwrap_or(u64::MAX);
            chunks = chunks.saturating_add(count);
        }
        let mut keyed_values = 0_u64;
        for keyed in self.keyed.iter().flatten() {
            let count = keyed.shared()?.len();
            keyed_values = keyed_values.saturating_add(u64::try_from(count).unwrap_or(u64::MAX));
        }
        let tail = self.stores.tail_bytes();
        let mut links = 0_u64;
        for pairs in self.pairs.iter().flatten() {
            let count = pairs.shared()?.len();
            links = links.saturating_add(u64::try_from(count).unwrap_or(u64::MAX));
        }
        let tally = &self.tally;
        let read = |counter: &AtomicU64| counter.load(Ordering::Relaxed);
        let reload = *self.tally.types_reload.shared()?;
        Ok(WorldStatus {
            world: self.id,
            entities: entities.live(),
            reserved: entities.reserved(),
            archetypes: t3dd_base::saturated_u32(archetypes.len()),
            chunks,
            resident_bytes: self.resident_bytes(),
            chunk_target_bytes: archetypes.chunk_target(),
            chunk_rule_read_the_cache: tally.chunk_rule_read_the_cache.load(Ordering::Relaxed),
            identities: u64::try_from(self.index()?.len()).unwrap_or(u64::MAX),
            identities_refused: read(&tally.identities_refused),
            values_refused: read(&tally.values_refused),
            storage_shares: self.shares_alive(),
            storage_binding_open: self.bindings.load(Ordering::Relaxed).min(1),
            trim_kept_bytes: read(&tally.trim_kept_bytes),
            keyed_values,
            links,
            version: WorldVersion(self.run_versions.step_start()),
            log_gaps: self.log_gaps.load(Ordering::Relaxed),
            log_oversized_steps: self.log.shared()?.oversized(),
            deferred_refused: read(&tally.deferred_refused),
            authority_refused: read(&tally.authority_refused),
            rows_unsaid: read(&tally.rows_unsaid),
            rows_unsaid_first: tally.rows_unsaid_first.get().copied(),
            oversized_groups: read(&tally.oversized_groups),
            world_batch_over_budget: read(&tally.world_batch_over_budget),
            events_lost: self.events.lost(),
            tail_empty_bytes: tail.empty(),
            chunk_used_bytes: tail.used,
            tail_fragmented_warnings: read(&tally.tail_fragmented_warnings),
            rules_waiting: tally.rules_waiting(),
            authority_check_waiting: tally.authority_waiting(),
            types_waiting: reload.asked.is_some(),
            last_types_reload: reload.last,
        })
    }

    /// Whether the nodes of the step `trim` give back the chunks of their stores: a trim is asked
    /// and memory given back returns to the system. The first two reads of their plan.
    pub(crate) fn store_nodes_trim(&self) -> bool {
        self.trim_requested.load(Ordering::Relaxed)
            && self.returns_to_system.load(Ordering::Relaxed)
    }

    /// The bytes the world holds: chunks, entities, keyed stores, links, index, log, lanes,
    /// events, and the lists of the applications as their last end left them.
    fn resident_bytes(&self) -> u64 {
        let mut bytes = self.stores.resident_bytes();
        bytes = bytes.saturating_add(self.entities().map_or(0, |entities| entities.bytes()));
        bytes = bytes.saturating_add(self.index().map_or(0, |index| index.bytes()));
        for keyed in self.keyed.iter().flatten() {
            bytes = bytes.saturating_add(keyed.try_borrow().map_or(0, |keyed| keyed.bytes()));
        }
        for pairs in self.pairs.iter().flatten() {
            bytes = bytes.saturating_add(pairs.try_borrow().map_or(0, |pairs| pairs.bytes()));
        }
        bytes
            .saturating_add(self.log.try_borrow().map_or(0, |log| log.held()))
            .saturating_add(self.deferred.held())
            .saturating_add(self.events.held())
            .saturating_add(self.apply_held.load(Ordering::Relaxed))
            .saturating_add(self.apply_steps_bytes.load(Ordering::Relaxed))
    }

    /// The shares of the storage alive: those of the nodes of a graph and those of upkeep,
    /// every holder of the storage but the world and the binding.
    fn shares_alive(&self) -> u32 {
        self.shares
            .load(Ordering::Acquire)
            .saturating_add(self.upkeep_shares.load(Ordering::Acquire))
    }

    /// The table of the entities, exclusive.
    pub(crate) fn entities_mut(&self) -> Result<AtomicRefMut<'_, EntityTable>, EcsError> {
        self.entities.exclusive()
    }

    /// The table of the entities, shared.
    pub(crate) fn entities(&self) -> Result<AtomicRef<'_, EntityTable>, EcsError> {
        self.entities.shared()
    }

    /// The graph of the archetypes, exclusive.
    pub(crate) fn archetypes_mut(&self) -> Result<AtomicRefMut<'_, ArchetypeGraph>, EcsError> {
        self.archetypes.exclusive()
    }

    /// The graph of the archetypes, shared.
    pub(crate) fn archetypes(&self) -> Result<AtomicRef<'_, ArchetypeGraph>, EcsError> {
        self.archetypes.shared()
    }

    /// The index of the stable identities, exclusive.
    pub(crate) fn index_mut(&self) -> Result<AtomicRefMut<'_, StableIndex>, EcsError> {
        self.stable_index.exclusive()
    }

    /// The index of the stable identities, shared.
    pub(crate) fn index(&self) -> Result<AtomicRef<'_, StableIndex>, EcsError> {
        self.stable_index.shared()
    }

    /// The key of the companion `decl` (the declaration of `key`) asks for; `None` for a type
    /// without one: one test of a field for it.
    pub(crate) fn companion_of(
        &self,
        key: ComponentKey,
        decl: &ComponentDecl,
    ) -> Option<ComponentKey> {
        decl.companion?;
        self.companions.get(key.index()).copied().flatten()
    }

    /// The companion of `key` (`companion_of`) when the archetype `from` lacks it: the one an
    /// insertion of `key` adds in the same move (`007-placement-hierarchie-replication-et-reflexion.md` precision 27 point 15, `003-architecture-crates-identites-et-stockage.md` precision 54).
    pub(crate) fn missing_companion(
        &self,
        graph: &ArchetypeGraph,
        from: ArchetypeId,
        key: ComponentKey,
        decl: &ComponentDecl,
    ) -> Result<Option<ComponentKey>, EcsError> {
        Ok(match self.companion_of(key, decl) {
            Some(companion) if !graph.get(from)?.has(companion) => Some(companion),
            _ => None,
        })
    }

    /// The keyed store of `key`.
    pub(crate) fn keyed(&self, key: ComponentKey) -> Result<&KeyedCell, EcsError> {
        self.keyed
            .get(key.index())
            .and_then(Option::as_ref)
            .ok_or(EcsError::NoComponent)
    }

    /// The store of pairs of `key`.
    pub(crate) fn pairs(&self, key: ComponentKey) -> Result<&PairCell, EcsError> {
        self.pairs
            .get(key.index())
            .and_then(Option::as_ref)
            .ok_or(EcsError::NotRelation)
    }
}

/// The world: the entities of a game while it runs, their components and their identities.
/// An owned value (`Send`), movable into a batch of steps, without any global state; the
/// worlds of a process share nothing.
pub struct World {
    pub(crate) cells: Arc<WorldCells>,
    /// The rules the world runs with: judged, rewritten in place by `apply_rules` at the
    /// boundary, out of the storage it shares with the nodes bound to it; every reader on the
    /// side of the world reads them here (the node of plan, the creation batches).
    pub(crate) rules: EcsRules,
    /// The rules last given: what waits for the reload of the world, for a graph released or
    /// for the next step stays in them until it is taken (`World::status`).
    pub(crate) given: EcsRules,
    /// The steps the structure log keeps: the window of the rules applied, the value written
    /// or the rule `auto` on the backlog of the track (`EcsRules::log_window`).
    pub(crate) log_window: u32,
    /// The budget of the clock of a creation batch, in nanoseconds
    /// (`ecs.apply.batch_budget_fraction` of the nominal step of the rules applied): computed
    /// each time the world takes rules (`World::new`, `take_rules`), read by each batch.
    pub(crate) batch_budget: u64,
    observers: Vec<Registered>,
    /// The versions of the step open, if one is: shares are refused inside one.
    pub(crate) step: Option<VersionRange>,
    /// The current version: what a change made at once is marked at.
    pub(crate) version: u64,
    /// The steps dropped in a row (abandoned, or runs alone that failed): past
    /// `ecs.events.retention_steps`, the queues of the events turn all the same.
    pub(crate) dropped_in_row: u32,
    /// The types each node of the graph of a step writes, for `written_in`.
    pub(crate) node_writes: NodeWrites,
    /// The types met in the bundle being walked, to refuse one given twice.
    seen: BitSet,
    /// The types whose value a creation staged, to push them or to drop them.
    staged: Vec<ComponentKey>,
    /// The types a creation gives that have a companion (`007-placement-hierarchie-replication-et-reflexion.md` precision 27 point 15).
    wanting: Vec<(ComponentKey, &'static ComponentDecl)>,
    /// The dense types a creation, an insertion or a section of a creation batch adds, or a
    /// removal of several takes off, sorted: the set its archetype of arrival is reached by,
    /// at once (`003-architecture-crates-identites-et-stockage.md` precision 54).
    pub(crate) adding: Vec<ComponentKey>,
    /// The types an insertion of several gives (`007-placement-hierarchie-replication-et-reflexion.md` precision 27 point 20).
    inserting: Vec<Inserting>,
    /// The entities a destruction destroys in cascade, taken out of the world while it runs and
    /// back in it before the observers are called.
    cascade: Vec<EntityHandle>,
    /// The types of link whose store holds something when a destruction or a passage starts:
    /// the only ones it asks about its entities.
    pub(crate) live_relations: Vec<ComponentKey>,
    /// Of `live_relations`, the types of link that destroy their source with their target,
    /// judged once: the only ones a cascade is found by.
    live_destroying: Vec<ComponentKey>,
    /// The keyed types whose store holds something when a destruction or a passage starts.
    pub(crate) live_keyed: Vec<ComponentKey>,
    /// Where the key of each type of link sits in the copy of `ecs.relation.*`, by stable
    /// name (`World::name_relation_keys`): none until the world is given the names.
    pub(crate) relation_slots: RelationSlots,
    /// The records of a destruction or of a batch, taken out of the world while the observers
    /// read them.
    pub(crate) records: Vec<StructureRecord>,
    /// The list in the place of `records` while the observers read that one, for the changes
    /// they make: its room kept from one notice to the next.
    nested_records: Vec<StructureRecord>,
    /// The notices under way, and the new keys given since the first started.
    notices: Notices,
    /// The entities of the cascade being destroyed, by index: each once.
    doomed: BitSet,
    /// What the applications of the deferred changes keep between two (lot L5).
    pub(crate) apply: ApplyState,
    /// The generic points of hold of the node of plan.
    pub(crate) hooks: Hooks,
    /// What the exclusive system that runs now says it reaches; `None` out of one.
    pub(crate) running: Option<Arc<Reach>>,
    /// The resources each node of the graph writes, for the step's write summary.
    pub(crate) node_resources: NodeResources,
    /// The rows of a creation batch its groups cover, while its first application checks
    /// them: empty between two batches, its room kept from one to the next.
    pub(crate) covered_rows: BitSet,
    /// Whether the rows left empty in the last chunks passed `ecs.archetype.warn_tail_fraction`
    /// when the last step closed: the warning is said when it goes from false to true.
    pub(crate) tail_fragmented: bool,
    /// How far the structure events were said (`World::tell_structure`).
    pub(crate) told: crate::change::told::Told,
    /// The state of the going back that only the world reaches: the window, the scope, the
    /// floor, the records of the structure of the steps kept, the graveyard and the photo of the
    /// resources (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md §3.17.2, `020-decoupage-en-lots.md` precision 75 point 12); empty while the window is
    /// zero.
    #[cfg(feature = "rollback")]
    pub(crate) rollback: crate::rollback::RollbackState,
}

/// An observer of the structure, with what it asked when it was registered.
struct Registered {
    observer: Box<dyn StructureObserver>,
    /// Whether it receives the entities that changed place.
    asks_moves: bool,
}

/// The notices under way (`World::call_observers`): an observer may give the world new types
/// while the others are set aside, where `World::rekey` does not reach them.
#[derive(Default)]
struct Notices {
    /// The notices open, one inside another.
    open: usize,
    /// The maps of the new keys given since the first notice open started, in order; emptied
    /// with the last one closed.
    maps: Vec<KeyMap>,
}

impl Notices {
    /// Opens a notice; returns the count of the maps its observers know: all of them, told as
    /// they were given.
    fn open(&mut self) -> usize {
        self.open += 1;
        self.maps.len()
    }

    /// Closes the last notice open.
    fn close(&mut self) {
        self.open = self.open.saturating_sub(1);
        if self.open == 0 {
            self.maps.clear();
        }
    }

    /// Keeps `map` for the observers set aside; nothing out of a notice.
    fn rekeyed(&mut self, map: &KeyMap) {
        if self.open > 0 {
            self.maps.push(map.clone());
        }
    }

    /// Tells `observers` the new keys given past the `told` first, and returns them; the first
    /// panic of an observer once each was told.
    fn tell(
        &self,
        observers: &mut [Registered],
        told: &mut usize,
    ) -> Result<&[KeyMap], PanicPayload> {
        let maps = self.maps.get(*told..).unwrap_or_default();
        *told = self.maps.len();
        for (at, map) in maps.iter().enumerate() {
            if let Err(panic) = tell_keys(observers, map) {
                // The maps after it are told all the same; a later panic is dropped for the first.
                for map in maps.get(at + 1..).unwrap_or_default() {
                    let _ = tell_keys(observers, map);
                }
                return Err(panic);
            }
        }
        Ok(maps)
    }
}

/// What a panic carries to the caller that resumes it.
type PanicPayload = Box<dyn Any + Send>;

/// Gives `map`, new keys, to every one of `observers`, whatever one of them does: an observer
/// that panics never leaves the others at the old keys. The first panic, to resume.
fn tell_keys(observers: &mut [Registered], map: &KeyMap) -> Result<(), PanicPayload> {
    let mut outcome = Ok(());
    for registered in observers {
        let told = catch_unwind(AssertUnwindSafe(|| registered.observer.rekeyed(map)));
        outcome = outcome.and(told);
    }
    outcome
}

/// Where an entity is: its archetype, its chunk and its row in the chunk.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct EntityPlace {
    /// The archetype.
    pub archetype: ArchetypeId,
    /// The chunk of its row.
    pub block: BlockIndex,
    /// Its row in the chunk.
    pub row_in_block: u32,
    /// The rank of its row in the archetype (groups by key, then rank in the group): the same
    /// for any size of chunk.
    pub rank: u32,
}

/// What `world.status` reads of the world.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WorldStatus {
    /// The identity of the world.
    pub world: WorldId,
    /// The live entities.
    pub entities: u32,
    /// The handles reserved, their entity not created yet.
    pub reserved: u32,
    /// The archetypes.
    pub archetypes: u32,
    /// The chunks, used or kept in reserve.
    pub chunks: u64,
    /// The bytes the world holds (chunks, entities, keyed stores, links, index).
    pub resident_bytes: u64,
    /// The target size of a chunk (`ecs.chunk.target_bytes`).
    pub chunk_target_bytes: u32,
    /// Whether the chunk rule read the first-level cache; false when it took
    /// `ecs.chunk.unread_l1d_bytes` in its place (said in the journal too).
    pub chunk_rule_read_the_cache: bool,
    /// The stable identities indexed.
    pub identities: u64,
    /// The identities refused since the world was made.
    pub identities_refused: u64,
    /// The changes refused since the world was made for a value whose reference to an entity
    /// lies deeper than a path to a field can name: records of the deferred changes, rows of
    /// the creation batches, extractions (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 34 point 13).
    pub values_refused: u64,
    /// The shares of the storage held by nodes (`storage_shares`).
    pub storage_shares: u32,
    /// Whether a binding of the storage is open (`storage_binding_open`, 0 or 1).
    pub storage_binding_open: u32,
    /// The bytes the world still held after the last `trim` where the memory of this target
    /// never returns to the system: the reserve kept, at most the budget once passed; 0 where
    /// memory returns.
    pub trim_kept_bytes: u64,
    /// The values of the keyed stores.
    pub keyed_values: u64,
    /// The pairs of the links between entities.
    pub links: u64,
    /// The current version of the world.
    pub version: WorldVersion,
    /// The gaps of the structure log met by its readers (`log_gaps`).
    pub log_gaps: u64,
    /// The steps whose segment of the structure log alone passed `ecs.log.max_bytes`.
    pub log_oversized_steps: u64,
    /// The deferred changes refused (`deferred_refused`): a stale entity, a value refused,
    /// the check of the records, the authority of another machine.
    pub deferred_refused: u64,
    /// The changes of an entity of another machine refused in a world in `remote`
    /// (`authority_refused`).
    pub authority_refused: u64,
    /// The records a system cut into blocks made while no row was said (`rows_unsaid`): refused
    /// when they were written, counted in `deferred_refused` too (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 35 point 1 (d)).
    pub rows_unsaid: u64,
    /// The stable name of the first system whose records were refused so (`rows_unsaid_first`),
    /// kept whatever the graphs built since; empty for a writer only ever added by hand
    /// (`World::add_writer`), which keeps the name a preparation gave it before; `None` while
    /// none was.
    pub rows_unsaid_first: Option<&'static str>,
    /// The groups of creation batches bigger than their bound, applied alone
    /// (`oversized_groups`).
    pub oversized_groups: u64,
    /// The applications of batches `World` or `Cell` that went past their part of the step
    /// (`world_batch_over_budget`).
    pub world_batch_over_budget: u64,
    /// The events lost by their readers, summed (the detail by `World::event_readers`).
    pub events_lost: u64,
    /// The bytes of the rows left empty in the last chunks of the archetypes, counted in the
    /// columns (`tail_empty_bytes`).
    pub tail_empty_bytes: u64,
    /// The bytes of the columns of the chunks that hold rows (`chunk_used_bytes`).
    pub chunk_used_bytes: u64,
    /// The times the rows left empty in the last chunks passed
    /// `ecs.archetype.warn_tail_fraction` of the chunks that hold rows and
    /// `ecs.archetype.warn_tail_min_bytes`, upward, at the close of a step, each said once in
    /// the journal (`ecs.archetype_tail_fragmented`).
    pub tail_fragmented_warnings: u64,
    /// The fields of the rules given that wait: for a new world, for a graph released (the
    /// mode of authority), or for the next step.
    pub rules_waiting: RuleFields,
    /// The mode of authority received through the rules that waits for the graph bound to be
    /// let go (`ecs.authority.check`); `None` when none waits. A host reads it to release the
    /// graph, set it (`World::set_authority_check`) and prepare the world again.
    pub authority_check_waiting: Option<AuthorityCheck>,
    /// Whether a reload of the types was asked in a running host and waits for the service
    /// (`world.types.reload`, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 52 point 10 (c)).
    pub types_waiting: bool,
    /// The outcome of the last reload of the types done by the service, refusal included.
    pub last_types_reload: Option<TypesReloadOutcome>,
}

/// A value of the world read through the reflection, borrowed while it lives. Its store is
/// held in exclusive mode: a read of an exclusive node or a tool, not of a task.
pub struct BorrowedValue<'w> {
    value: BorrowedForm<'w>,
}

/// Where a borrowed value lives.
enum BorrowedForm<'w> {
    /// In a store of the world.
    Stored(AtomicRefMut<'w, dyn Reflect>),
    /// A marker without a column: its starting value, made for the read.
    Made(Box<dyn Reflect>),
}

impl Deref for BorrowedValue<'_> {
    type Target = dyn Reflect;

    fn deref(&self) -> &Self::Target {
        match &self.value {
            BorrowedForm::Stored(value) => &**value,
            BorrowedForm::Made(value) => &**value,
        }
    }
}

impl core::fmt::Debug for BorrowedValue<'_> {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "BorrowedValue({})", self.type_desc().stable_name)
    }
}

impl World {
    /// A world of the types `types`, made with `rules`, of a new identity.
    pub fn new(types: &FrozenTypes, rules: &EcsRules) -> Result<Self, EcsError> {
        Self::with_reserved_id(WorldId::reserve(), types, rules)
    }

    /// A world of the identity reserved `id`, consumed: a world whose graphs were compiled
    /// before it was made, in the mode of authority of `rules` (`ecs.authority.check`).
    /// `ecs.rules_out_of_range` for rules a value of which is out of the range of its setting
    /// (`EcsRules::check`): nothing is brought back within its bounds.
    pub fn with_reserved_id(
        id: ReservedWorldId,
        types: &FrozenTypes,
        rules: &EcsRules,
    ) -> Result<Self, EcsError> {
        // Where the target size comes from: left to the rule, which took the fallback in place
        // of the cache unread; or given (written by an author, or a value of the registry its
        // host did not say was the rule's), so not called a fallback.
        let origin = if rules.chunk_target_bytes.is_none() {
            "the rule on the fallback"
        } else {
            t3dd_base::joined_text!(
                "the size ",
                crate::settings::EcsChunkSettings::TARGET_BYTES_NAME,
                " gives"
            )
        };
        rules.check()?;
        let rules = *rules;
        if !rules.chunk_rule_read_the_cache() {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                t3dd_base::joined_text!(
                    "the first-level data cache of the frame workers is unknown: chunks aim at {} bytes, {}; the rule takes {} bytes for the cache (",
                    crate::settings::EcsChunkSettings::UNREAD_L1D_BYTES_NAME,
                    ")"
                ),
                rules.chunk_target(),
                origin,
                rules.chunk_unread_l1d_bytes
            );
        }
        let page_bytes = rules.facts.page_bytes;
        let storage_account =
            declare_account(STORAGE_ACCOUNT).map_err(|_| EcsError::NoMemoryAccount)?;
        let entities_account =
            declare_account(ENTITIES_ACCOUNT).map_err(|_| EcsError::NoMemoryAccount)?;
        let log_account = declare_account(LOG_ACCOUNT).map_err(|_| EcsError::NoMemoryAccount)?;
        let tables = TypeTables::of(types)?;
        let relation_count = tables.relations_by_name.len();
        let keyed_count = tables.keyed_keys.len();
        let mut keyed = Vec::with_capacity(types.len());
        let mut pairs = Vec::with_capacity(types.len());
        for key in types.keys() {
            let decl = types.decl(key)?;
            keyed.push(keyed_cell(decl, page_bytes, storage_account));
            pairs.push(pair_cell(decl, page_bytes, storage_account));
        }
        let stores = Stores::new(types, storage_account)?;
        let archetypes = ArchetypeGraph::new(types, &rules)?;
        let empty = archetypes.get(EMPTY_ARCHETYPE)?;
        stores.begin_change(0)?.create_archetype(
            EMPTY_ARCHETYPE,
            empty.columns(),
            empty.rows_per_chunk(),
            empty.row_bytes(),
        )?;
        let cells = WorldCells {
            id: id.0,
            types: types.clone(),
            spare_per_column: AtomicU32::new(rules.chunk_spare_per_column),
            returns_to_system: AtomicBool::new(rules.facts.returns_to_system),
            stores,
            keyed: keyed.into_boxed_slice(),
            pairs: pairs.into_boxed_slice(),
            entities: CacheAligned(AtomicRefCell::new(EntityTable::new(
                rules.entity_max,
                rules.entity_block_entries,
                entities_account,
            ))),
            archetypes: AtomicRefCell::new(archetypes),
            stable_index: AtomicRefCell::new(StableIndex::default()),
            stable_key: tables.stable_key,
            relations_by_name: tables.relations_by_name,
            relation_rules: tables.relation_rules,
            keyed_keys: tables.keyed_keys,
            replayed_remote: tables.replayed_remote,
            replayed: tables.replayed,
            authority_key: tables.authority_key,
            predicted_key: tables.predicted_key,
            companions: tables.companions,
            outside_by_name: tables.outside_by_name,
            identity_order: AtomicRefCell::new(Vec::new()),
            link_order: AtomicRefCell::new(Vec::new()),
            component_hashers: AtomicRefCell::new(Vec::new()),
            hasher_slots: AtomicRefCell::new(Vec::new()),
            log: AtomicRefCell::new(StructureLog::new(
                log_account,
                rules.log_window(),
                rules.log_max_bytes,
            )?),
            last_removal: LastRemoval::default(),
            log_gaps: AtomicU64::new(0),
            log_unwritten_until: AtomicU64::new(0),
            log_refusals: AtomicU64::new(0),
            run_versions: RunVersions::new(),
            shares: AtomicU32::new(0),
            upkeep_shares: AtomicU32::new(0),
            bindings: AtomicU32::new(0),
            deferred: DeferredCells::new(types),
            resources: ResourceCells::new(types.resources()),
            events: EventCells::new(types.events(), rules.events_retention_steps),
            draw_key: AtomicU64::new(first_draw_key()),
            settings: AtomicRefCell::new(SettingsCopies::default()),
            settings_version: AtomicU64::new(0),
            trimmed_by_nodes: AtomicU64::new(0),
            trims: AtomicU64::new(0),
            abandoned: Arc::new(Abandoned::new()),
            trim_requested: AtomicBool::new(false),
            tally: WorldTally::new(rules.chunk_rule_read_the_cache()),
            apply_held: AtomicU64::new(0),
            apply_steps_bytes: AtomicU64::new(0),
            #[cfg(feature = "rollback")]
            rollback: crate::rollback::RollbackCells::new(types)?,
        };
        let mut world = Self {
            cells: Arc::new(cells),
            rules,
            given: rules,
            log_window: rules.log_window(),
            batch_budget: batch_budget_of(&rules),
            observers: Vec::new(),
            step: None,
            version: 0,
            dropped_in_row: 0,
            node_writes: NodeWrites::default(),
            seen: BitSet::with_capacity(types.len()),
            // A bundle stages each type once at most: room for all of them, made once.
            staged: Vec::with_capacity(types.len()),
            wanting: Vec::with_capacity(types.len()),
            adding: Vec::with_capacity(types.len()),
            inserting: Vec::with_capacity(types.len()),
            cascade: Vec::new(),
            nested_records: Vec::new(),
            notices: Notices::default(),
            // Of the types of link and the keyed types at most: room made once, made again
            // by `rekey`.
            live_relations: Vec::with_capacity(relation_count),
            live_destroying: Vec::with_capacity(relation_count),
            live_keyed: Vec::with_capacity(keyed_count),
            relation_slots: RelationSlots::default(),
            records: Vec::new(),
            doomed: BitSet::with_capacity(0),
            apply: ApplyState::default(),
            hooks: Hooks::default(),
            running: None,
            node_resources: NodeResources::default(),
            covered_rows: BitSet::new(),
            tail_fragmented: false,
            told: crate::change::told::Told::default(),
            #[cfg(feature = "rollback")]
            rollback: crate::rollback::RollbackState::default(),
        };
        // The seed of the world, a resource of the foundation, made with it; the conductor
        // sets it from the seed of the session (`set_world_seed`).
        world.insert_resource(WorldSeed([0, 0]))?;
        // What each module of the socle keeps in a world, placed before its first entity.
        for keep in SOCLE_KEEPERS {
            keep(&mut world)?;
        }
        Ok(world)
    }

    /// The identity of the world.
    pub fn id(&self) -> WorldId {
        self.cells.id
    }

    /// The types of the world.
    pub fn types(&self) -> &FrozenTypes {
        &self.cells.types
    }

    /// The rules the world runs with: those it was made with, then what `apply_rules` took.
    pub fn rules(&self) -> &EcsRules {
        &self.rules
    }

    /// The budget of the clock a batch of a service gets per application
    /// (`ecs.apply.batch_budget_fraction` of the step of the world): what the scene node of a
    /// track spends at most per passage (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/001-scene-sommaire-et-validation.md A27).
    pub fn batch_budget(&self) -> NanoDuration {
        NanoDuration(self.batch_budget)
    }

    /// The key of the type named `stable_name` (or by a former name); `ModuleAbsent` with the
    /// module its prefix names when that module declared nothing here.
    pub fn type_by_name(&self, stable_name: &str) -> Result<ComponentKey, EcsError> {
        self.cells.types.type_by_name(stable_name)
    }

    /// Registers an observer of the structure, called after the observers already registered.
    /// Whether it asks for the entities that changed place (`StructureObserver::asks_moves`) is
    /// read here, once: from then on, each move of an entity writes it in the list it is given.
    pub fn add_structure_observer(&mut self, observer: Box<dyn StructureObserver>) {
        let asks_moves = observer.asks_moves();
        if asks_moves {
            self.apply.moved.ask();
        }
        self.observers.push(Registered {
            observer,
            asks_moves,
        });
    }

    /// Writes the records of one application into the structure log, at the current version,
    /// then calls the observers with them; then gives the observers that ask the entities that
    /// changed place, those their own changes moved included.
    pub(crate) fn notify(&mut self, records: &[StructureRecord], from: AppliedFrom) {
        #[cfg(feature = "rollback")]
        self.note_births(records, &from);
        // Out of a step, the bound of the log holds record by record: a world that never steps
        // keeps a bounded log.
        let bound = self.step.is_none().then_some(self.rules.log_max_bytes);
        if !records.is_empty() {
            self.cells.stores.note_written(self.version);
        }
        // The version of the last removal is set once the records are in the log, or their gap
        // said: a reader of the removals that sees it borrows the log and finds them, or the
        // gap.
        let appended = self
            .cells
            .log
            .exclusive()
            .and_then(|mut log| log.append(self.version, records, bound));
        match appended {
            Ok(removed) => {
                if removed {
                    self.cells.last_removal.note(self.version);
                }
            }
            // Read elsewhere, never inside an exclusive node, or its room refused by the memory:
            // said to the readers as a gap rather than lost in silence.
            Err(_) => {
                self.cells
                    .log_unwritten_until
                    .fetch_max(self.version.saturating_add(1), Ordering::AcqRel);
                self.cells.log_refusals.fetch_add(1, Ordering::AcqRel);
                if records.iter().any(is_removal) {
                    self.cells.last_removal.note(self.version);
                }
            }
        }
        if self.observers.is_empty() {
            // A change an observer makes while it is called (the keeper of the hierarchy that
            // detaches the children of a parent destroyed) is told to no observer; the going
            // back follows it all the same, so that nothing an entity followed loses escapes
            // it (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md precision 75 point 4; `008-multijoueur-par-defaut-et-liens-entre-entites.md` precision 82, draft).
            #[cfg(feature = "rollback")]
            if self.rollback.observing {
                self.follow_application(records, &from);
            }
            return;
        }
        let mut records = Cow::Borrowed(records);
        self.call_observers(|world, observers, told| {
            for at in 0..observers.len() {
                if let Some(registered) = observers.get_mut(at) {
                    registered.observer.applied(world, &records, &from);
                }
                // Those after it read the records at the keys the types have now.
                match world.notices.tell(observers, told) {
                    Ok(maps) => {
                        for map in maps {
                            for record in records.to_mut() {
                                *record = record.rekeyed(map);
                            }
                        }
                    }
                    Err(panic) => resume_unwind(panic),
                }
            }
            world.give_moves(observers);
        });
        // The values the graveyards took in the change and in what its observers changed,
        // judged once, at its end (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md precision 82, draft).
        #[cfg(feature = "rollback")]
        {
            self.judge_links();
            self.judge_graves();
        }
    }

    /// Calls `call` with the observers, set aside from the world for the time of the notice so
    /// that each may change it, and with the count of the new keys they know (`Notices::tell`).
    /// They come back before those registered meanwhile, whether an observer panicked or not: a
    /// panic stops one notice, never the observers of the world. So does the report of the
    /// caller (`last_apply_report`), which an observer that applies changes of its own replaced.
    fn call_observers(&mut self, call: impl FnOnce(&mut Self, &mut [Registered], &mut usize)) {
        let mut observers = mem::take(&mut self.observers);
        let applied = self.apply.last;
        let mut told = self.notices.open();
        let called = catch_unwind(AssertUnwindSafe(|| {
            call(self, &mut observers, &mut told);
        }));
        self.apply.last = applied;
        let own = observers.len();
        observers.append(&mut self.observers);
        self.observers = observers;
        // The new keys given since the last told, those of a notice a panic stopped included.
        let own = self.observers.get_mut(..own).unwrap_or_default();
        let last_keys = self.notices.tell(own, &mut told).map(|_| ());
        self.notices.close();
        if let Err(panic) = called.and(last_keys) {
            resume_unwind(panic);
        }
    }

    /// Tells the observers the changes `records` gives, the list of the world taken out for
    /// them, or the entities moved when there is none; then puts the list back, emptied. A
    /// second list takes its place meanwhile: an observer that destroys fills that one, whose
    /// room is kept like the first's. A trim an observer asks for empties both.
    pub(crate) fn notify_list(&mut self, mut records: Vec<StructureRecord>, from: AppliedFrom) {
        let trims = self.trims();
        self.records = mem::take(&mut self.nested_records);
        if records.is_empty() {
            self.notify_moves();
        } else {
            self.notify(&records, from);
        }
        self.nested_records = mem::take(&mut self.records);
        records.clear();
        if self.trims() == trims {
            self.records = records;
        }
    }

    /// Gives the observers that ask the entities that changed place in a change that writes no
    /// record (a change of group alone). Nothing when none moved, or while the observers are
    /// called: what they move is given with the application they follow.
    pub(crate) fn notify_moves(&mut self) {
        if !self.apply.moved.is_empty() && !self.observers.is_empty() {
            self.call_observers(|world, observers, _| world.give_moves(observers));
        }
        // The room the change took (the entities moved, the lists of a destruction): counted
        // once, only when it moved, so that `world.status` reads the bytes of a change made at
        // once right, on a track paused as at a boundary.
        if self.apply.held_moved() {
            self.note_apply_held();
        }
    }

    /// The entities that changed place, given to each observer of `observers` that asks, then
    /// emptied, their room kept (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 12).
    fn give_moves(&mut self, observers: &mut [Registered]) {
        if self.apply.moved.is_empty() {
            return;
        }
        let moved = self.apply.moved.take();
        for registered in observers
            .iter_mut()
            .filter(|registered| registered.asks_moves)
        {
            registered.observer.moved(self, &moved);
        }
        self.apply.moved.give_back(moved);
    }

    /// The binding of the storage, taken out of a step, in the service batch, when a graph is
    /// bound: each node that reaches the storage takes its share from it. `ShareInStep` inside
    /// a step.
    pub fn storage_binding(&self) -> Result<StorageBinding, EcsError> {
        if self.step.is_some() {
            return Err(EcsError::ShareInStep);
        }
        self.cells.bindings.fetch_add(1, Ordering::Relaxed);
        Ok(StorageBinding {
            cells: Arc::clone(&self.cells),
            authority: self.rules.authority_check,
        })
    }

    /// Creates an entity of the components of `values`, at once: an exclusive node, a loader,
    /// a tool or a test. Returns its handle, taken from the free list, then at the end of the
    /// table.
    pub fn create_now(
        &mut self,
        values: &mut dyn ComponentBundle,
    ) -> Result<EntityHandle, EcsError> {
        self.create(None, values)
    }

    /// Creates the entity of the handle reserved `reserved` (`reserve_entities`), of the
    /// components of `values`, at once. `Stale` when the handle is not reserved.
    pub fn create_reserved_now(
        &mut self,
        reserved: EntityHandle,
        values: &mut dyn ComponentBundle,
    ) -> Result<EntityHandle, EcsError> {
        self.create(Some(reserved), values)
    }

    /// Creates an entity, of a reserved handle or of a new one. The bundle is walked once:
    /// each value is converted and its bounds checked into its store, where it waits; only
    /// when every value is accepted does a row move. A refusal drops the values and changes
    /// nothing.
    fn create(
        &mut self,
        reserved: Option<EntityHandle>,
        values: &mut dyn ComponentBundle,
    ) -> Result<EntityHandle, EcsError> {
        let handle = {
            let Self {
                cells,
                seen,
                staged,
                wanting,
                adding,
                version,
                ..
            } = self;
            let cells: &WorldCells = cells;
            let mut change = cells.stores.begin_change(*version)?;
            let mut archetypes = cells.archetypes_mut()?;
            seen.clear();
            staged.clear();
            wanting.clear();
            adding.clear();
            let mut stage = StageValues {
                rules: &self.rules,
                cells,
                change: &mut change,
                graph: &mut archetypes,
                seen,
                staged,
                wanting,
                adding,
                walked: Walked {
                    archetype: EMPTY_ARCHETYPE,
                    group: 0,
                    identity: None,
                    error: None,
                },
            };
            values.visit(&mut stage);
            stage.arrive();
            let walked = stage.walked;
            let placed = place_staged(cells, &mut change, &archetypes, reserved, walked, staged);
            if placed.is_err() {
                unstage_all(cells, &mut change, staged);
            }
            placed?
        };
        self.notify(
            &[StructureRecord::new(handle, None, StructureKind::Create, 0)],
            AppliedFrom::Immediate,
        );
        Ok(handle)
    }

    /// Reserves `out.len()` handles in one go, in an order that depends only on the state of
    /// the table (the free list, then the end of the table): the same from one run to the
    /// next. The handles are real; a read by one is `Reserved` until its entity is created
    /// (`create_reserved_now`), and no query sees it. No allocation while the table has room.
    pub fn reserve_entities(&mut self, out: &mut [EntityHandle]) -> Result<(), EcsError> {
        let mut entities = self.cells.entities_mut()?;
        for at in 0..out.len() {
            match entities.reserve() {
                Ok(handle) => {
                    if let Some(slot) = out.get_mut(at) {
                        *slot = handle;
                    }
                }
                Err(error) => {
                    for handle in out.iter().take(at) {
                        entities.release(*handle)?;
                    }
                    return Err(error);
                }
            }
        }
        Ok(())
    }

    /// Gives back the reserved handles of `handles` whose entity was not created (a cancelled
    /// load): their generation moves on, so that a handle kept by mistake is stale. The others
    /// are left as they are; returns how many were given back.
    pub fn cancel_reserved(&mut self, handles: &[EntityHandle]) -> Result<u32, EcsError> {
        let mut entities = self.cells.entities_mut()?;
        let mut given_back = 0;
        for &handle in handles {
            if entities.locate(handle) == Err(EcsError::Reserved) {
                entities.release(handle)?;
                given_back += 1;
            }
        }
        Ok(given_back)
    }

    /// Gives back the handles of the creation batches dropped with rows not applied, as
    /// `cancel_creation_batch` would have: one look when there is none. While the entities
    /// are read elsewhere they wait for the next call: a step opens all the same.
    pub(crate) fn take_abandoned(&mut self) {
        let handles = self.cells.abandoned.take();
        if !handles.is_empty() && self.cancel_reserved(&handles).is_err() {
            self.cells.abandoned.give(handles);
        }
    }

    /// Whether `entity` is a live entity of the world.
    pub fn contains(&self, entity: EntityHandle) -> bool {
        self.cells
            .entities()
            .is_ok_and(|entities| entities.locate(entity).is_ok())
    }

    /// Where `entity` is: `Stale` or `Reserved` when it is not live.
    pub fn place(&self, entity: EntityHandle) -> Result<EntityPlace, EcsError> {
        let location = self.cells.entities()?.locate(entity)?;
        let (block, row_in_block) = self
            .cells
            .stores
            .block_of(location.archetype, location.row)?;
        Ok(EntityPlace {
            archetype: location.archetype,
            block,
            row_in_block,
            rank: self
                .cells
                .stores
                .rank_of(location.archetype, location.row)?,
        })
    }

    /// Whether the live entity `entity` has the type `key` (a dense, keyed or marker type; for
    /// a link, whether it is the source of one).
    pub fn has(&self, entity: EntityHandle, key: ComponentKey) -> Result<bool, EcsError> {
        let location = self.cells.entities()?.locate(entity)?;
        let archetypes = self.cells.archetypes()?;
        has_type(
            &self.cells,
            entity,
            archetypes.get(location.archetype)?,
            key,
        )
    }

    /// Gives `entity` the component `value` of type `T`, at once; a component it already has
    /// is replaced.
    pub fn insert_now<T: Component>(
        &mut self,
        entity: EntityHandle,
        value: T,
    ) -> Result<(), EcsError> {
        let key = self
            .cells
            .types
            .key_of::<T>()
            .ok_or(EcsError::UnknownType)?;
        let mut value = Some(value);
        self.insert(entity, key, BundleValue::Moved(&mut value))
    }

    /// Gives `entity` the component of type `key` made from `value` (of the type, or of the
    /// carrier of its kind), its bounds checked: the value is built from the starting value of
    /// the type, then filled field by field. A component it already has is replaced; given a
    /// value of the type itself, it is written in place, its bounds checked first, field by
    /// field: no value made, a text or a list keeping its room (one allocation when the new one
    /// is longer than that room), the fields the reflection skips keeping theirs
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/011-api-publique.md precision 80). A group key is never written in place.
    pub fn insert_reflected(
        &mut self,
        entity: EntityHandle,
        key: ComponentKey,
        value: &dyn Reflect,
    ) -> Result<(), EcsError> {
        self.insert(entity, key, BundleValue::Reflected(value))
    }

    /// Gives `entity` the component of `key` from `source`: the record of an addition, or of
    /// a replacement of a type `replace_recorded` that changes its bits (`Replace`).
    fn insert(
        &mut self,
        entity: EntityHandle,
        key: ComponentKey,
        source: BundleValue<'_>,
    ) -> Result<(), EcsError> {
        let done = self.insert_quiet(entity, key, source)?;
        match done {
            Inserted {
                kind: Some(kind),
                companion: None,
            } => self.notify(
                &[StructureRecord::new(entity, Some(key), kind, 0)],
                AppliedFrom::Immediate,
            ),
            // The type and its companion, added in one move: two records, in this order.
            Inserted {
                kind: Some(kind),
                companion: Some(companion),
            } => self.notify(
                &[
                    StructureRecord::new(entity, Some(key), kind, 0),
                    StructureRecord::new(entity, Some(companion), StructureKind::Add, 0),
                ],
                AppliedFrom::Immediate,
            ),
            // A change of group alone, which writes no record.
            Inserted { kind: None, .. } => self.notify_moves(),
        }
        Ok(())
    }

    /// `insert`, without telling the observers: what it did, for its caller to tell them.
    fn insert_quiet(
        &mut self,
        entity: EntityHandle,
        key: ComponentKey,
        source: BundleValue<'_>,
    ) -> Result<Inserted, EcsError> {
        let done = {
            let cells: &WorldCells = &self.cells;
            let decl = cells.types.decl(key)?;
            if decl.relation.is_some() {
                return Err(EcsError::WrongType);
            }
            let location = cells.entities()?.locate(entity)?;
            let identity = if Some(key) == cells.stable_key {
                Some(identity_of(&source)?)
            } else {
                None
            };
            let mut change = cells.stores.begin_change(self.version)?;
            let mut index = cells.index_mut()?;
            if let Some(id) = identity {
                index.check_free(id, entity)?;
            }
            let previous_identity = match identity {
                Some(_) => identity_in(cells, &mut change, location)?,
                None => None,
            };
            let done = match decl.storage {
                Storage::Keyed => {
                    let mut store = cells.keyed(key)?.exclusive()?;
                    // A value held, compared before the new one takes its place: a type that
                    // does not record its replacements compares nothing.
                    let changes = replaces_held(decl, || store.value(entity), &source);
                    let replaced = store.insert(entity, source)?;
                    change.touch(&[key]);
                    Inserted {
                        kind: recorded(replaced, changes),
                        companion: None,
                    }
                }
                Storage::Dense => insert_dense(
                    cells,
                    &self.rules,
                    &mut change,
                    Given {
                        entity,
                        location,
                        key,
                        decl,
                    },
                    source,
                    &mut self.apply.moved,
                )?,
            };
            if let Some(id) = identity {
                if let Some(previous) = previous_identity {
                    index.remove(previous, entity);
                }
                index.insert(id, entity)?;
            }
            done
        };
        Ok(done)
    }

    /// Gives `entity` every component of `values` at once, in one move of archetype
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 20): the types it lacks added, the companion of
    /// each with it when neither it nor `values` has one, the types it has replaced, and its
    /// group changed when a group key is given another value. Each value is converted and its
    /// bounds checked into its store before any row moves: a refusal drops them all and
    /// changes nothing. The records come in the order of `values`, then the companions: `Add`
    /// for a type added, `Replace` for a type `replace_recorded` given other bits. Refused: a
    /// link (`WrongType`, made by `relate_now`), the stable identity (`WrongType`, given by
    /// `insert_now`, which keeps its index), a type given twice (`DuplicateComponent`).
    pub fn insert_all_now(
        &mut self,
        entity: EntityHandle,
        values: &mut dyn ComponentBundle,
    ) -> Result<(), EcsError> {
        self.insert_all(entity, values)?;
        let mut records = mem::take(&mut self.records);
        records.clear();
        records.extend(
            self.inserting
                .iter()
                .filter_map(|inserted| inserted.record(entity)),
        );
        self.notify_list(records, AppliedFrom::Immediate);
        Ok(())
    }

    /// `insert_all_now` during an application, by an observer — the keeper of the hierarchy,
    /// which gives a node its links, its depth and its global placement —: the list of the
    /// records of the world is the application's, so the records are made here, on the stack,
    /// and the change allocates nothing. `STACK_RECORDS` records at most: `Full` past them,
    /// once the row has moved (the records are known only then), so a caller gives no more
    /// types, companions included, than that.
    pub(crate) fn insert_all_in_application(
        &mut self,
        entity: EntityHandle,
        values: &mut dyn ComponentBundle,
    ) -> Result<(), EcsError> {
        self.insert_all(entity, values)?;
        let mut records =
            [StructureRecord::new(entity, None, StructureKind::Add, 0); STACK_RECORDS];
        let mut made = 0;
        for record in self
            .inserting
            .iter()
            .filter_map(|inserted| inserted.record(entity))
        {
            let slot = records.get_mut(made).ok_or(EcsError::Full)?;
            *slot = record;
            made += 1;
        }
        match records.get(..made) {
            Some(said) if made > 0 => self.notify(said, AppliedFrom::Immediate),
            // A change of group alone: the entities that changed place.
            _ => self.notify_moves(),
        }
        Ok(())
    }

    /// `insert_all_now`, its records left to the caller: what it inserted, in `inserting`.
    fn insert_all(
        &mut self,
        entity: EntityHandle,
        values: &mut dyn ComponentBundle,
    ) -> Result<(), EcsError> {
        let Self {
            cells,
            rules,
            seen,
            staged,
            wanting,
            adding,
            inserting,
            version,
            apply,
            ..
        } = self;
        let cells: &WorldCells = cells;
        let location = cells.entities()?.locate(entity)?;
        let mut change = cells.stores.begin_change(*version)?;
        let mut graph = cells.archetypes_mut()?;
        seen.clear();
        staged.clear();
        wanting.clear();
        adding.clear();
        inserting.clear();
        // The columns the entity leaves, held once for its whole change: the move reads
        // them without taking them again (`move_entity`).
        change.hold(graph.get(location.archetype)?.columns())?;
        let mut walk = AddValues {
            cells,
            rules,
            change: &mut change,
            graph: &mut graph,
            seen,
            staged,
            wanting,
            adding,
            inserting,
            entity,
            from: location,
            to: location.archetype,
            group: None,
            error: None,
        };
        values.visit(&mut walk);
        walk.arrive();
        let (to, group, error) = (walk.to, walk.group, walk.error);
        let placed = match error {
            Some(error) => Err(error),
            None => place_all(
                cells,
                &mut change,
                &graph,
                Arrival {
                    entity,
                    location,
                    to,
                    group,
                },
                inserting,
                &mut apply.moved,
            ),
        };
        if placed.is_err() {
            unstage_all(cells, &mut change, staged);
            return placed;
        }
        Ok(())
    }

    /// Removes the component of type `key` from `entity`, at once. `NoComponent` when it has
    /// none; a link is undone by `unrelate_now`.
    pub fn remove_now(&mut self, entity: EntityHandle, key: ComponentKey) -> Result<(), EcsError> {
        self.remove_quiet(entity, key)?;
        self.notify(&[removal_record(entity, key)], AppliedFrom::Immediate);
        Ok(())
    }

    /// `remove_now`, without telling the observers.
    fn remove_quiet(&mut self, entity: EntityHandle, key: ComponentKey) -> Result<(), EcsError> {
        {
            let decl = self.cells.types.decl(key)?;
            if decl.relation.is_some() {
                return Err(EcsError::WrongType);
            }
            let cells: &WorldCells = &self.cells;
            let location = cells.entities()?.locate(entity)?;
            let mut change = cells.stores.begin_change(self.version)?;
            let previous_identity = if Some(key) == cells.stable_key {
                identity_in(cells, &mut change, location)?
            } else {
                None
            };
            // The sinks receive the value that leaves, whatever the path (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md
            // precision 75 point 4 (2)): one read of a boolean without them.
            let mut sinks = self.hooks.any_sink.then(|| self.hooks.sinks(cells));
            match decl.storage {
                Storage::Keyed => {
                    let mut store = cells.keyed(key)?.exclusive()?;
                    let removed = match sinks.as_mut().and_then(|sinks| sinks.column(key)) {
                        Some(out) => store.take_into(entity, out)?,
                        None => store.remove(entity),
                    };
                    if !removed {
                        return Err(EcsError::NoComponent);
                    }
                    change.touch(&[key]);
                }
                Storage::Dense => {
                    if let Some(sinks) = sinks.as_mut() {
                        sinks.keep_switches(
                            &mut change,
                            (location.archetype, location.row),
                            core::slice::from_ref(&key),
                        )?;
                    }
                    remove_dense(
                        cells,
                        &self.rules,
                        &mut change,
                        Removal {
                            entity,
                            location,
                            keys: core::slice::from_ref(&key),
                        },
                        &mut self.apply.moved,
                        sinks.as_mut().map(|sinks| sinks as &mut dyn RowTarget),
                    )?;
                }
            }
            if let Some(sinks) = sinks.as_mut() {
                sinks.deliver(entity);
            }
            if let Some(previous) = previous_identity {
                cells.index_mut()?.remove(previous, entity);
            }
        }
        Ok(())
    }

    /// Removes from `entity` every type of `keys` at once, in one move of archetype
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 46 point 4): the row goes once to the archetype without
    /// them, its group read there. Every type is judged and found on the entity before anything
    /// moves: a refusal changes nothing. The records come in the order of `keys`, `Remove`
    /// each, in one application. Refused: a link (`WrongType`, undone by `unrelate_now`), the
    /// stable identity or a type keyed by entity (`WrongType`: neither moves a row, and
    /// `remove_now` keeps their stores), a type given twice (`DuplicateComponent`), a type the
    /// entity does not have (`NoComponent`). No key: nothing done.
    pub fn remove_all_now(
        &mut self,
        entity: EntityHandle,
        keys: &[ComponentKey],
    ) -> Result<(), EcsError> {
        if keys.is_empty() {
            self.cells.entities()?.locate(entity)?;
            return Ok(());
        }
        self.remove_all(entity, keys)?;
        let mut records = mem::take(&mut self.records);
        records.clear();
        records.extend(keys.iter().map(|&key| removal_record(entity, key)));
        self.notify_list(records, AppliedFrom::Immediate);
        Ok(())
    }

    /// `remove_all_now` during an application, by an observer — the keeper of the hierarchy,
    /// which takes the links and the depth off an entity that leaves every tree —: the list of
    /// the records of the world is the application's, so the records are made here from
    /// `entity` and `keys`, on the stack (`STACK_RECORDS` keys at most, `Full` past them, before
    /// anything moves), and a tree left allocates nothing.
    pub(crate) fn remove_all_in_application(
        &mut self,
        entity: EntityHandle,
        keys: &[ComponentKey],
    ) -> Result<(), EcsError> {
        let Some(&first) = keys.first() else {
            return Ok(());
        };
        let mut records = [removal_record(entity, first); STACK_RECORDS];
        let said = records.get_mut(..keys.len()).ok_or(EcsError::Full)?;
        for (record, &key) in said.iter_mut().zip(keys) {
            *record = removal_record(entity, key);
        }
        self.remove_all(entity, keys)?;
        self.notify(said, AppliedFrom::Immediate);
        Ok(())
    }

    /// `remove_all_now`, without its records: the types judged, then the one move (`remove_dense`).
    fn remove_all(&mut self, entity: EntityHandle, keys: &[ComponentKey]) -> Result<(), EcsError> {
        let cells: &WorldCells = &self.cells;
        // Each key judged in its order, before the entity is looked for and a change opened: a
        // type of the wrong kind, then a type met already (one bit per type seen).
        let seen = &mut self.seen;
        seen.clear();
        for &key in keys {
            let decl = cells.types.decl(key)?;
            if decl.relation.is_some()
                || Some(key) == cells.stable_key
                || matches!(decl.storage, Storage::Keyed)
            {
                return Err(EcsError::WrongType);
            }
            if !seen.insert(key.index()) {
                return Err(EcsError::DuplicateComponent);
            }
        }
        // The set the archetype of arrival is reached by: sorted, in the room made for every
        // type, which never grows (the keys are types of the world, none twice).
        let sorted = &mut self.adding;
        sorted.clear();
        sorted.extend_from_slice(keys);
        sorted.sort_unstable();
        let location = cells.entities()?.locate(entity)?;
        let mut change = cells.stores.begin_change(self.version)?;
        let mut sinks = self.hooks.any_sink.then(|| self.hooks.sinks(cells));
        if let Some(sinks) = sinks.as_mut() {
            sinks.keep_switches(&mut change, (location.archetype, location.row), sorted)?;
        }
        remove_dense(
            cells,
            &self.rules,
            &mut change,
            Removal {
                entity,
                location,
                keys: sorted,
            },
            &mut self.apply.moved,
            sinks.as_mut().map(|sinks| sinks as &mut dyn RowTarget),
        )?;
        if let Some(sinks) = sinks.as_mut() {
            sinks.deliver(entity);
        }
        Ok(())
    }

    /// Destroys `entity` at once: its generation moves on, so that any handle kept reads
    /// `Stale`. Its links are cleaned: first every pair it is the source of, removed, type by
    /// type in the order of their stable names; then, type by type in the same order, the
    /// pairs that target it, which follow the rule of their type (removed, kept dangling, or
    /// their source destroyed in cascade, each entity once). The whole cascade is one change:
    /// its stores are all held before anything is destroyed, so it goes to its end or refuses
    /// (`Busy`) with nothing destroyed. The observers then receive, for each entity destroyed
    /// in order, its record, then two records per pair undone (`Unrelate`, then
    /// `LinkTarget`).
    pub fn destroy_now(&mut self, entity: EntityHandle) -> Result<(), EcsError> {
        self.cells.entities()?.locate(entity)?;
        let mut cascade = mem::take(&mut self.cascade);
        let mut records = mem::take(&mut self.records);
        cascade.clear();
        records.clear();
        let outcome = self.destroy_cascade(entity, &mut cascade, &mut records, true);
        for doomed in &cascade {
            self.doomed.remove(index_of(*doomed));
        }
        // Back in the world before the observers are called: one that destroys fills it again.
        cascade.clear();
        self.cascade = cascade;
        if outcome.is_ok() {
            self.notify_list(records, AppliedFrom::Immediate);
        } else {
            records.clear();
            self.records = records;
        }
        outcome
    }

    /// Destroys `entity` and the cascade it causes as one change: the cascade found first
    /// (the sources of the links that destroy their source, each entity once), then every
    /// column of every entity of it held, then each destroyed in that order. It goes to its
    /// end, or refuses before it starts. Without `follow_links`, `entity` alone goes, its links
    /// undone, never their sources (a birth the going back undoes).
    fn destroy_cascade(
        &mut self,
        entity: EntityHandle,
        cascade: &mut Vec<EntityHandle>,
        records: &mut Vec<StructureRecord>,
        follow_links: bool,
    ) -> Result<(), EcsError> {
        let Self {
            cells,
            live_relations,
            live_destroying,
            live_keyed,
            doomed,
            version,
            apply,
            hooks,
            ..
        } = self;
        let cells: &WorldCells = cells;
        let mut change = cells.stores.begin_change(*version)?;
        // The types of link and the keyed types whose store holds something, judged once for
        // the cascade: a destruction never fills an empty store, so an empty one is never
        // asked about an entity. Of the links, those that destroy their source, judged once
        // as well: the only ones the cascade is found by.
        live_relations.clear();
        live_destroying.clear();
        for &relation in cells.relations_by_name.iter() {
            if cells.pairs(relation)?.shared()?.len() != 0 {
                live_relations.push(relation);
                if cells.relation_rules.of(relation) == OnTargetDestroyed::DestroySource {
                    live_destroying.push(relation);
                }
            }
        }
        live_keyed.clear();
        for &key in cells.keyed_keys.iter() {
            if cells.keyed(key)?.shared()?.len() != 0 {
                live_keyed.push(key);
            }
        }
        let end = usize::try_from(cells.entities()?.end()).unwrap_or(usize::MAX);
        if doomed.capacity() < end {
            *doomed = BitSet::with_capacity(end.next_power_of_two());
        }
        doomed.insert(index_of(entity));
        cascade.push(entity);
        let mut next = 0;
        while let Some(&source_of_cascade) = cascade.get(next).filter(|_| follow_links) {
            next += 1;
            for &relation in live_destroying.iter() {
                #[cfg(test)]
                crate::thread_counts::add(&destroy_counts::CASCADE_LINKS_ASKED);
                cells
                    .pairs(relation)?
                    .shared()?
                    .sources_of(source_of_cascade, &mut |source, _| {
                        if doomed.insert(index_of(source)) {
                            cascade.push(source);
                        }
                    });
            }
        }
        let archetypes = cells.archetypes()?;
        // Every column of the cascade held before anything changes, kept until the end.
        for &doomed in cascade.iter() {
            let location = cells.entities()?.locate(doomed)?;
            change.hold(archetypes.get(location.archetype)?.columns())?;
        }
        let mut lists = Leaving {
            records,
            moved: &mut apply.moved,
        };
        let asked = Asked {
            relations: live_relations,
            keyed: live_keyed,
            never_born: !follow_links,
        };
        // The sinks receive every row the cascade drops, and say the fate of each index
        // (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md precision 75 point 4 (2)): one read of a boolean without them.
        let mut sinks = hooks.any_sink.then(|| hooks.sinks(cells));
        for &doomed in cascade.iter() {
            destroy_one(
                cells,
                &mut change,
                &archetypes,
                &mut lists,
                asked,
                doomed,
                Leaves::Dropped(sinks.as_mut()),
            )?;
        }
        Ok(())
    }

    /// Takes the entities of `all` out of the world without their cascade, under one change
    /// for them all: their links cleaned, their values moved into the columns their target
    /// gives (dropped for a type it has none for), their indexes freed; their records added to
    /// `records`, for one notice of the whole passage (`World::extract`). The columns of each
    /// archetype of `archetypes`, every archetype of the entities of `all` named once, are held
    /// once, before the first entity leaves: a store borrowed elsewhere refuses the passage
    /// (`Busy`) before anything moves. Of the keyed stores and the stores of links, only those
    /// of `keyed` and `relations` are asked about each entity: those the caller found holding
    /// something, the links in the order of the names (a passage never fills an empty store).
    pub(crate) fn take_out_all(
        &mut self,
        all: &mut dyn TakeOutAll,
        archetypes: &[ArchetypeId],
        relations: &[ComponentKey],
        keyed: &[ComponentKey],
        records: &mut Vec<StructureRecord>,
    ) -> Result<(), EcsError> {
        let Self {
            cells,
            version,
            apply,
            ..
        } = self;
        let cells: &WorldCells = cells;
        let mut change = cells.stores.begin_change(*version)?;
        let graph = cells.archetypes()?;
        for &archetype in archetypes {
            change.hold(graph.get(archetype)?.columns())?;
        }
        let asked = Asked {
            relations,
            keyed,
            never_born: false,
        };
        let mut lists = Leaving {
            records,
            moved: &mut apply.moved,
        };
        for at in 0..all.count() {
            let entity = all.entity(at).ok_or(EcsError::NoSuchRow)?;
            let target = all.target(at)?;
            destroy_one(
                cells,
                &mut change,
                &graph,
                &mut lists,
                asked,
                entity,
                Leaves::Moved(target),
            )?;
            all.left()?;
        }
        Ok(())
    }

    /// Brings back the entity `entity`, whose index a sink holds, into a row of `archetype`,
    /// with its handle (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md precision 75 point 5): every column of the archetype
    /// and every keyed value given by `source` (the graveyard of the rollback, which moves them
    /// by `Change::push_detached` and the keyed stores), its stable identity back in its index.
    /// Every column is checked to have a value before a row is taken: a refusal changes
    /// nothing. Its record (`Create`) is written into `records`, for its caller to tell the
    /// observers.
    #[cfg(feature = "rollback")]
    pub(crate) fn revive(
        &mut self,
        entity: EntityHandle,
        archetype: ArchetypeId,
        source: &mut dyn crate::rollback::ReviveSource,
        records: &mut Vec<StructureRecord>,
    ) -> Result<(), EcsError> {
        let cells: &WorldCells = &self.cells;
        let graph = cells.archetypes()?;
        let arrival = graph.get(archetype)?;
        let columns = arrival.columns();
        if columns.iter().any(|&key| !source.holds(cells, key)) {
            return Err(EcsError::NoComponent);
        }
        let group = match arrival.group_key() {
            Some(key) => {
                let group_of = cells
                    .types
                    .decl(key)?
                    .ops()
                    .group_of
                    .ok_or(EcsError::WrongType)?;
                source
                    .group(cells, key, group_of)
                    .ok_or(EcsError::NoComponent)?
            }
            None => 0,
        };
        let mut change = cells.stores.begin_change(self.version)?;
        let row = change.allocate_row(archetype, columns, group, entity)?;
        change.touch(arrival.by_name());
        for &key in columns {
            source.push(cells, &mut change, key, archetype, row)?;
        }
        let location = Location { archetype, row };
        cells
            .entities_mut()?
            .revive_held(entity.raw().index(), location)?;
        for &key in cells.keyed_keys.iter() {
            let mut store = cells.keyed(key)?.exclusive()?;
            if source.give_keyed(cells, key, entity, &mut **store)? {
                change.touch(&[key]);
            }
        }
        if let Some(id) = identity_in(cells, &mut change, location)? {
            cells.index_mut()?.insert(id, entity)?;
        }
        records.push(StructureRecord::new(entity, None, StructureKind::Create, 0));
        Ok(())
    }

    /// Undoes the birth of `entity` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md precision 75 point 5): it alone, never
    /// the sources a link that destroys its source binds to it (an entity older than it would go
    /// for good), its generation moved on and its index freed, so that its handle never names
    /// anything again; the rollback calls it with the sinks set aside, so that nothing
    /// reaches the graveyard: it is not a destruction of the game. Its records are written into
    /// `records`.
    #[cfg(feature = "rollback")]
    pub(crate) fn retract_birth(
        &mut self,
        entity: EntityHandle,
        records: &mut Vec<StructureRecord>,
    ) -> Result<(), EcsError> {
        let mut cascade = mem::take(&mut self.cascade);
        cascade.clear();
        let outcome = self.destroy_cascade(entity, &mut cascade, records, false);
        for doomed in &cascade {
            self.doomed.remove(index_of(*doomed));
        }
        cascade.clear();
        self.cascade = cascade;
        outcome
    }

    /// Gives `entity` again the component of `key` it lost, from `source`, without telling the
    /// observers: its records written into `records` (the rollback, which tells them once).
    #[cfg(feature = "rollback")]
    pub(crate) fn restore_component(
        &mut self,
        entity: EntityHandle,
        key: ComponentKey,
        source: BundleValue<'_>,
        records: &mut Vec<StructureRecord>,
    ) -> Result<(), EcsError> {
        let done = self.insert_quiet(entity, key, source)?;
        if let Some(kind) = done.kind {
            records.push(StructureRecord::new(entity, Some(key), kind, 0));
        }
        if let Some(companion) = done.companion {
            records.push(StructureRecord::new(
                entity,
                Some(companion),
                StructureKind::Add,
                0,
            ));
        }
        Ok(())
    }

    /// Takes the component of `key` off `entity` without telling the observers: its record
    /// written into `records` (the rollback, which undoes an addition).
    #[cfg(feature = "rollback")]
    pub(crate) fn withdraw_component(
        &mut self,
        entity: EntityHandle,
        key: ComponentKey,
        records: &mut Vec<StructureRecord>,
    ) -> Result<(), EcsError> {
        self.remove_quiet(entity, key)?;
        records.push(removal_record(entity, key));
        Ok(())
    }

    /// The component of type `key` of `entity`, read through the reflection. Its store is held
    /// in exclusive mode while the value lives.
    pub fn read_reflected(
        &self,
        entity: EntityHandle,
        key: ComponentKey,
    ) -> Result<BorrowedValue<'_>, EcsError> {
        let cells: &WorldCells = &self.cells;
        let location = cells.entities()?.locate(entity)?;
        let decl = cells.types.decl(key)?;
        if decl.relation.is_some() {
            return Err(EcsError::WrongType);
        }
        let value = match decl.storage {
            Storage::Keyed => {
                let store = cells.keyed(key)?.exclusive()?;
                BorrowedForm::Stored(
                    AtomicRefMut::filter_map(store, |store| store.value_mut(entity))
                        .ok_or(EcsError::NoComponent)?,
                )
            }
            Storage::Dense => {
                if !cells.archetypes()?.get(location.archetype)?.has(key) {
                    return Err(EcsError::NoComponent);
                }
                if cells.stores.has_store(key) {
                    BorrowedForm::Stored(cells.stores.value(
                        key,
                        location.archetype,
                        location.row,
                    )?)
                } else {
                    let made = decl.desc.default_value.ok_or(EcsError::NoComponent)?;
                    BorrowedForm::Made(made())
                }
            }
        };
        Ok(BorrowedValue { value })
    }

    /// Whether the switch of the component `key` of `entity` is on.
    pub fn is_enabled(&self, entity: EntityHandle, key: ComponentKey) -> Result<bool, EcsError> {
        let location = self.toggle_at(entity, key)?;
        self.cells
            .stores
            .switch(key, location.archetype, location.row)
    }

    /// Where `entity` lives, for the switch of its component `key`: refused when the type has
    /// no switch (`NotToggle`).
    fn toggle_at(&self, entity: EntityHandle, key: ComponentKey) -> Result<Location, EcsError> {
        let location = self.cells.entities()?.locate(entity)?;
        if !self.cells.types.decl(key)?.toggle {
            return Err(EcsError::NotToggle);
        }
        Ok(location)
    }

    /// Sets the switch of the component `key` of `entity`, at once, without moving anything;
    /// returns whether it changed. A switch that changes marks its row at the current version.
    pub fn set_enabled_now(
        &mut self,
        entity: EntityHandle,
        key: ComponentKey,
        on: bool,
    ) -> Result<bool, EcsError> {
        let location = self.toggle_at(entity, key)?;
        self.cells
            .stores
            .set_switch(key, location.archetype, location.row, on, self.version)
    }

    /// The stable identity of `entity`, typed: `None` for an entity without one; `Stale` for
    /// an entity that is not live. Its place, then its column of identities read in shared
    /// mode: no exclusive borrow, no walk of the reflection, no allocation (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md `003-architecture-crates-identites-et-stockage.md` precision 22
    /// point 17).
    pub fn stable_id_of(&self, entity: EntityHandle) -> Result<Option<StableId>, EcsError> {
        let location = self.cells.entities()?.locate(entity)?;
        identity_at(&self.cells, location)
    }

    /// The entity that holds the stable identity `id`.
    pub fn find_stable(&self, id: StableId) -> Option<EntityHandle> {
        self.cells.index().ok().and_then(|index| index.find(id))
    }

    /// Links `source` to `target` by the type of link `relation`, with `payload` (of the type
    /// of the link, or of the carrier of its kind), at once. For a type of one target, the
    /// pair of `source` to another target is replaced.
    pub fn relate_now(
        &mut self,
        relation: ComponentKey,
        source: EntityHandle,
        target: EntityHandle,
        payload: &dyn Reflect,
    ) -> Result<(), EcsError> {
        let replaced = {
            let cells: &WorldCells = &self.cells;
            let decl = cells.types.decl(relation)?;
            let link = decl.relation.ok_or(EcsError::NotRelation)?;
            {
                let entities = cells.entities()?;
                entities.locate(source)?;
                entities.locate(target)?;
            }
            let mut pairs = cells.pairs(relation)?.exclusive()?;
            let linked = pairs.link(
                source,
                target,
                BundleValue::Reflected(payload),
                link.targets,
                decl.ops().order_of,
            )?;
            cells.stores.raise_type_version(relation, self.version);
            linked
        };
        if let Linked::ReplacedTarget(old) = replaced {
            self.notify(
                &link_records(source, old, relation, StructureKind::Unrelate),
                AppliedFrom::Immediate,
            );
        }
        if replaced != Linked::Replaced {
            self.notify(
                &link_records(source, target, relation, StructureKind::Relate),
                AppliedFrom::Immediate,
            );
        }
        Ok(())
    }

    /// Undoes the link of `source` to `target` by the type `relation`, at once; returns whether
    /// they were linked.
    pub fn unrelate_now(
        &mut self,
        relation: ComponentKey,
        source: EntityHandle,
        target: EntityHandle,
    ) -> Result<bool, EcsError> {
        let unlinked = self
            .cells
            .pairs(relation)?
            .exclusive()?
            .unlink(source, target);
        if unlinked {
            self.cells.stores.raise_type_version(relation, self.version);
            self.notify(
                &link_records(source, target, relation, StructureKind::Unrelate),
                AppliedFrom::Immediate,
            );
        }
        Ok(unlinked)
    }

    /// Calls `f` with each target of `source` by the type `relation`, and its payload, in the
    /// order of the links. No allocation.
    pub fn for_each_target(
        &self,
        relation: ComponentKey,
        source: EntityHandle,
        f: &mut dyn FnMut(EntityHandle, &dyn Reflect),
    ) -> Result<(), EcsError> {
        self.cells.pairs(relation)?.shared()?.targets_of(source, f);
        Ok(())
    }

    /// Calls `f` with each source that targets `target` by the type `relation` (the inverse
    /// index), and its payload, in the order of the ring: the order of the links, or of the key
    /// of the payload for an ordered link. No allocation.
    pub fn for_each_source(
        &self,
        relation: ComponentKey,
        target: EntityHandle,
        f: &mut dyn FnMut(EntityHandle, &dyn Reflect),
    ) -> Result<(), EcsError> {
        self.cells.pairs(relation)?.shared()?.sources_of(target, f);
        Ok(())
    }

    /// Makes room for `rows` more entities of the dense types `keys` (their archetype found or
    /// made), in whole chunks kept in reserve, and in the list of chunks of the group of key
    /// value `group` (`GroupKey::group_value`; the group of an archetype without a group key
    /// when `None`), and the room of their records of creation in the structure log: a loader
    /// before its batch calls this one reserve, so that the batch allocates nothing for that
    /// group. `WrongType` for a group named for an archetype without a group key, or none for
    /// an archetype with one. Several new groups reserved one after the other each keep their
    /// room. Out of a frame.
    pub fn reserve_rows(
        &mut self,
        keys: &[ComponentKey],
        rows: u32,
        group: Option<u128>,
    ) -> Result<(), EcsError> {
        let cells: &WorldCells = &self.cells;
        // A group named for an archetype without a group key, or none for one with it: the
        // rows would never land where the room was made. A type named twice is reserved once:
        // each type kept the first time it is met (one bit per type seen), so that the set holds
        // no more than the types of the world and its room never grows; the types of it that ask
        // for a companion, each once, with their declaration.
        let mut grouped = false;
        let (seen, adding, wanting) = (&mut self.seen, &mut self.adding, &mut self.wanting);
        seen.clear();
        adding.clear();
        wanting.clear();
        for &key in keys {
            let decl = cells.types.decl(key)?;
            if !decl.in_archetype() {
                return Err(EcsError::WrongType);
            }
            grouped |= decl.group_key;
            if seen.insert(key.index()) {
                adding.push(key);
                if decl.companion.is_some() {
                    wanting.push((key, decl));
                }
            }
        }
        adding.sort_unstable();
        if grouped != group.is_some() {
            return Err(EcsError::WrongType);
        }
        let records = usize::try_from(rows).map_err(|_| EcsError::Full)?;
        // The log first, its room made at once: a reader that holds it, or memory refused,
        // refuses the reserve before any chunk is reserved, so that a loader that tries again
        // reserves the chunks once. The record each row writes when it is created: one reserve.
        let mut log = cells.log.exclusive()?;
        let promised = log.promised();
        log.reserve(records, self.rules.log_max_bytes)?;
        let chunks = reserve_chunks(
            cells,
            &self.rules,
            self.version,
            (&mut self.adding, &self.wanting),
            rows,
            group.unwrap_or(0),
        );
        // The chunks refused: the promise of the log is given back, so that a loader that tries
        // again never promises the same records twice.
        if chunks.is_err() {
            log.withdraw_promise(promised);
        }
        chunks
    }

    /// What the world gives back at the step `trim` (S5): the emptied chunks of each column
    /// past `ecs.chunk.spare_per_column`, the empty pages of the keyed stores and of the links,
    /// the spare room of the index, and the room of what the world keeps between two calls.
    /// Where memory never returns to the system (`memory.returns_to_system` false), the
    /// reserve is kept and only what passes the memory budget is given back, never the room
    /// kept between two calls: giving more would return nothing. Each trim that succeeds moves
    /// the count of the trims (`trims`); one that fails does not.
    ///
    /// What it gives back is freed here, before it returns: for a caller no step waits for.
    pub fn trim(&mut self, scope: TrimScope, report: &mut TrimReport) -> Result<(), EcsError> {
        let mut gone = RoomToFree::default();
        let trimmed = self.trim_columns(scope, ColumnTrim::Walk, report, &mut gone);
        self.take_released(&mut gone);
        trimmed
    }

    /// The trim of node S5, after the nodes of the step `trim` of the same lot of service: as
    /// `trim`, but when those nodes ended every store of columns (each marks its own, by its
    /// plan that found nothing past the reserve or by its run that gave the store back to the
    /// end), the stores of columns are theirs, and this
    /// trim neither takes nor walks any of them again; it gives back the lists the layouts hold
    /// for the slots the nodes emptied, the pages of the keyed stores and of the links, the
    /// index and the rest. Otherwise it walks the columns as `trim` does: no request, memory
    /// that never returns to the system (the nodes give nothing), a lot without these nodes or
    /// with them absent, a lot that failed before every node ended its store.
    ///
    /// It reads what the nodes did, never the request: the mark of a store says the reserve it was
    /// ended for and the layouts it was ended in. A store whose node did not run, or that a row
    /// moved, a chunk reserved or another `ecs.chunk.spare_per_column` came after, is walked with
    /// the others, whatever the caller did in between.
    ///
    /// Nothing is freed here: what the nodes and this trim give up is left in `gone`, also when it
    /// fails midway, for a worker the steps of the track do not wait for. Only the room of a list
    /// cut by less than half is cut in place.
    pub fn trim_after_store_nodes(
        &mut self,
        scope: TrimScope,
        report: &mut TrimReport,
        gone: &mut RoomToFree,
    ) -> Result<(), EcsError> {
        let keep = self.rules.chunk_spare_per_column;
        let columns = if self.cells.stores.all_ended(keep) {
            ColumnTrim::LeftToNodes
        } else {
            ColumnTrim::Walk
        };
        let trimmed = self.trim_columns(scope, columns, report, gone);
        self.take_released(gone);
        trimmed
    }

    /// Moves into `gone` the chunks the nodes of the step `trim` released and no trim of the world
    /// took, after a lot that failed between them: one read when there is none.
    pub fn take_released(&mut self, gone: &mut RoomToFree) {
        self.cells.stores.take_released(gone);
    }

    /// The trim of `trim` and `trim_after_store_nodes`, the stores of columns walked or left to
    /// the nodes of the step `trim` as `columns` says.
    fn trim_columns(
        &mut self,
        scope: TrimScope,
        columns: ColumnTrim,
        report: &mut TrimReport,
        gone: &mut RoomToFree,
    ) -> Result<(), EcsError> {
        let facts = self.rules.facts;
        self.note_apply_held();
        let resident = self.cells.resident_bytes();
        // What may be given back: everything where memory returns, only the bytes past the
        // budget where it never does.
        let mut limit = if facts.returns_to_system {
            u64::MAX
        } else {
            resident.saturating_sub(facts.memory_budget_bytes)
        };
        let mut given_back = 0_u64;
        let mut log_given_back = 0_u64;
        let pools = scope.covers_pools() && limit > 0;
        if pools {
            given_back = given_back.saturating_add(trim_stores(
                &self.cells,
                self.rules.chunk_spare_per_column,
                columns,
                self.version,
                (&mut limit, gone),
            )?);
        }
        // The room kept between two calls goes back only where memory returns: the last
        // thing given, under what is left of the limit (all of it there).
        let buffers = scope.covers_buffers() && facts.returns_to_system && limit > 0;
        // What each resource gives back by its declaration, in the scopes this trim covers
        // (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 29 point 15 (f)): its blocks with the chunks, its
        // buffers with the room of the world.
        let resources_scope = match (pools, buffers) {
            (true, true) => Some(TrimScope::All),
            (true, false) => Some(TrimScope::Pools),
            (false, true) => Some(TrimScope::Buffers),
            (false, false) => None,
        };
        if let Some(resources_scope) = resources_scope {
            self.trim_resources(resources_scope, report, gone);
        }
        if buffers {
            given_back = given_back.saturating_add(self.trim_buffers(gone)?);
            // The room the applications keep between two, the lists of the steps of the stores
            // with it, unless a plan waits for its end.
            if !self.apply.planned {
                let steps = self.cells.apply_steps_bytes.swap(0, Ordering::Relaxed);
                given_back = given_back.saturating_add(steps);
            }
            given_back = given_back.saturating_add(self.apply.trim(gone));
            given_back = given_back.saturating_add(self.cells.deferred.trim(gone));
            given_back = given_back.saturating_add(self.cells.events.trim(gone));
            // The structure log, unless a reader holds it now: its room goes at the next
            // trim. Counted in its own account.
            if let Ok(mut log) = self.cells.log.try_borrow_mut() {
                log_given_back = log.trim(gone);
            }
        }
        self.note_apply_held();
        let kept = if facts.returns_to_system {
            0
        } else {
            self.cells.resident_bytes()
        };
        let tally = &self.cells.tally;
        if tally.trim_kept_bytes.load(Ordering::Relaxed) != kept {
            tally.trim_kept_bytes.store(kept, Ordering::Relaxed);
        }
        report.record(STORAGE_ACCOUNT, given_back);
        if log_given_back > 0 {
            report.record(LOG_ACCOUNT, log_given_back);
        }
        // A trim that succeeded counts, whatever it gave back: the parameters that hold room of
        // their own give theirs back at their next plan (`StorageShare::trims`).
        self.cells.trims.fetch_add(1, Ordering::Release);
        Ok(())
    }

    /// The trims of the world that succeeded so far (`trim`): one word, as `StorageShare::trims`.
    pub fn trims(&self) -> u64 {
        self.cells.trims.load(Ordering::Acquire)
    }

    /// Gives back the room of what the world keeps between two calls (the lists of a
    /// destruction, the rows a creation batch covers, the orders of a fingerprint); returns the
    /// bytes given back. The list of a creation, sized once by the count of types, stays: a
    /// creation never allocates it.
    fn trim_buffers(&mut self, gone: &mut RoomToFree) -> Result<u64, EcsError> {
        let mut given_back = gone
            .empty(&mut self.cascade)
            .saturating_add(gone.empty(&mut self.records))
            .saturating_add(gone.empty(&mut self.nested_records))
            .saturating_add(gone.empty_set(&mut self.covered_rows));
        given_back =
            given_back.saturating_add(gone.empty(&mut *self.cells.identity_order.exclusive()?));
        given_back =
            given_back.saturating_add(gone.empty(&mut *self.cells.link_order.exclusive()?));
        given_back =
            given_back.saturating_add(gone.empty(&mut *self.cells.component_hashers.exclusive()?));
        given_back =
            given_back.saturating_add(gone.empty(&mut *self.cells.hasher_slots.exclusive()?));
        Ok(given_back)
    }

    /// Counts the bytes the lists of the applications keep, read by `resident_bytes`, written
    /// only when they changed: at the end of an application whose lists changed their room
    /// (`ApplyState::held_moved`), at a trim and at new keys. A reader never counts them.
    pub(crate) fn note_apply_held(&mut self) {
        let apply = &mut self.apply;
        apply.room_counted = apply.room();
        #[cfg(test)]
        {
            apply.held_counts = apply.held_counts.saturating_add(1);
        }
        let held = apply.held();
        if self.cells.apply_held.load(Ordering::Relaxed) != held {
            self.cells.apply_held.store(held, Ordering::Relaxed);
        }
    }

    /// Writes the fields of the rules and the mode of authority that wait into the tally, read
    /// by `world.status`: where the rules given or applied change.
    pub(crate) fn note_rules_waiting(&self) {
        self.cells.tally.set_waiting(
            RulesApplied::between(&self.rules, &self.given).fields(),
            self.authority_check_waiting(),
        );
    }

    /// Sets or lets down the mark of a running pair: posed by the loop of the pairs while the
    /// world is the reference of a running pair
    /// (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md
    /// A40.2 (c)); read by `entity.move`, `world.types.reload` and the switches of
    /// the systems, which refuse `world.pair_running` while it is set.
    pub fn set_pair_running(&mut self, running: bool) {
        self.cells
            .tally
            .pair_running
            .store(running, Ordering::Release);
    }

    /// Whether the world carries the mark of a running pair.
    pub fn pair_running(&self) -> bool {
        self.cells.pair_running()
    }

    /// Asks the service to give the world the keys of the types published, for the call
    /// `invocation` (`world.types.reload` in a running host, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 52
    /// point 10 (c)): the last asking wins; `types_waiting` says it until the service keeps the
    /// outcome (`types_reloaded`). `Busy` while the cell is read elsewhere, which a command of
    /// the boundary never meets.
    pub fn ask_rekey(&mut self, invocation: u64) -> Result<(), EcsError> {
        self.cells
            .tally
            .types_reload
            .try_borrow_mut()
            .map_err(|_| EcsError::Busy)?
            .asked = Some(invocation);
        Ok(())
    }

    /// Whether a reload of the types was asked and waits for the service: what node S6 hands
    /// the conductor, as `authority_check_waiting`.
    pub fn types_waiting(&self) -> bool {
        self.cells.types_waiting()
    }

    /// Whether a holder of the storage other than the world lives — a graph bound, a node kept —,
    /// which refuses the exchange of the keys (`apply_rekey`): what the service looks at once it
    /// let the graphs of the world go. Two atomic reads.
    pub fn storage_held(&self) -> bool {
        self.cells.storage_held()
    }

    /// Keeps the outcome of the reload asked, done or refused, for `world.status` and for the
    /// event `world.types_reloaded` of the next boundary (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 52 point
    /// 10 (d)); the asking is answered and nothing waits any more. Returns the outcome kept,
    /// under the call that asked it (0 for a reload no call asked). `Busy` while the cell is
    /// read elsewhere.
    pub fn types_reloaded(
        &mut self,
        result: Result<RekeyReport, EcsError>,
    ) -> Result<TypesReloadOutcome, EcsError> {
        let tally = &self.cells.tally;
        let mut state = tally
            .types_reload
            .try_borrow_mut()
            .map_err(|_| EcsError::Busy)?;
        let outcome = TypesReloadOutcome {
            invocation: state.asked.take().unwrap_or(0),
            result,
        };
        state.last = Some(outcome);
        state.outcomes = state.outcomes.saturating_add(1);
        tally.news.fetch_add(1, Ordering::Relaxed);
        Ok(outcome)
    }

    /// A new version of the world's own settings, at the boundary (step 1c, no node running):
    /// refused inside a step (`StepOpen`); judged first by the function that judges those of
    /// `World::new` (`EcsRules::check`, `ecs.rules_out_of_range`), the world left whole on a
    /// refusal, a room of the log the memory refuses (`Full`) and a cell of the world borrowed
    /// elsewhere (`Busy`) included; then each field taken at the moment its declaration says
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 25 points 2 and 31): at once (the reserve of the columns,
    /// the budget of a batch of a service, the log and its window, the threshold of the
    /// fragmentation, the facts); at the next step (the bounds
    /// of the batches of the game); for the archetypes made from now on (the size of their
    /// chunks); kept and said pending until a new world (the table of the entities, the
    /// queues of the events); and the mode of authority, taken now when no graph is bound to
    /// the world, else kept and said pending (`RulesApplied::at_graph_reload`, `world.status`)
    /// until a call made when none is. Recopied in place: nothing allocated, but the room of a
    /// window of the log that grows, made here, at the boundary (`follow_log_window`).
    pub fn apply_rules(&mut self, rules: &EcsRules) -> Result<RulesApplied, EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        rules.check()?;
        let mut applied = RulesApplied::between(&self.rules, rules);
        let mut taken = *rules;
        // Until a new world: the table of the entities and the rings of the events are made
        // with it.
        taken.entity_max = self.rules.entity_max;
        taken.entity_block_entries = self.rules.entity_block_entries;
        taken.events_retention_steps = self.rules.events_retention_steps;
        // At the next step: a batch of the game is cut at the same steps everywhere.
        taken.world_batch_rows_per_step = self.rules.world_batch_rows_per_step;
        taken.world_batch_bytes_per_step = self.rules.world_batch_bytes_per_step;
        // First, what may fail, before anything moves: the graph of the archetypes borrowed,
        // when the size of a chunk is to be resolved again, then the room of the log; the world
        // is left whole on a refusal of either. The size of a chunk is resolved once for the
        // archetypes made from now on, when its rule moves. The rule reads the size given
        // (`ecs.chunk.target_bytes`), `ecs.chunk.l1_fraction` and `ecs.chunk.unread_l1d_bytes`,
        // all three of the moment « new archetypes », and the facts of the machine (its
        // first-level cache and its page): a change of one of them is a change of that moment
        // or of the facts.
        let resolve = !applied.new_archetypes.is_empty() || applied.now.contains(RuleField::Facts);
        let mut graph = if resolve {
            Some(self.cells.archetypes_mut()?)
        } else {
            None
        };
        self.follow_log_window(&taken)?;
        if let Some(graph) = graph.as_mut() {
            graph.take_chunk_target(&taken);
        }
        drop(graph);
        // The mode of authority, while a graph is bound, waits: the graph was built for the
        // mode it binds with; with none bound, `taken` carries the new one.
        if self.graph_bound() {
            taken.authority_check = self.rules.authority_check;
        } else if applied.at_graph_reload.contains(RuleField::AuthorityCheck) {
            applied.at_graph_reload = applied.at_graph_reload.without(RuleField::AuthorityCheck);
            applied.now = applied.now.with(RuleField::AuthorityCheck);
        }
        self.given = *rules;
        self.take_rules(taken);
        self.note_rules_waiting();
        Ok(applied)
    }

    /// The step period and the backlog the track now runs at (its rate changed at the
    /// service lot): the budget of the batches of a service and the window `auto` of the log
    /// follow at once. Refused inside a step (`StepOpen`), for a step that lasts nothing
    /// (`RulesOutOfRange`), and when the memory refuses the room of the log (`Full`), the world
    /// left whole. Nothing allocated, but the room of a window
    /// of the log that grows, made here, at the boundary (`follow_log_window`).
    pub fn apply_step_facts(
        &mut self,
        step: NanoDuration,
        max_backlog_ticks: u32,
    ) -> Result<RulesApplied, EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        let mut rules = self.rules;
        rules.facts.step_nanos = step.0;
        rules.facts.max_backlog_ticks = max_backlog_ticks;
        rules.facts.check()?;
        self.follow_log_window(&rules)?;
        let applied = RulesApplied::between(&self.rules, &rules);
        self.given.facts = rules.facts;
        self.take_rules(rules);
        self.note_rules_waiting();
        Ok(applied)
    }

    /// Gives the log the room of the window `rules` keep (their rule and the readers living),
    /// when that window or `ecs.log.max_bytes` moves (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 25 point
    /// 33 (a)): a room that grows is made now, at the boundary, so that no step opened after
    /// allocates; one that shrinks is given back by the next trim. Nothing when neither moves.
    /// `Full` when the memory refuses the room.
    fn follow_log_window(&self, rules: &EcsRules) -> Result<(), EcsError> {
        let window = rules.log_window();
        if window != self.log_window || rules.log_max_bytes != self.rules.log_max_bytes {
            self.cells
                .log
                .exclusive()?
                .reserve_window(window, rules.log_max_bytes)?;
        }
        Ok(())
    }

    /// The rules `rules` become the world's: the window of its log, the budget of a creation
    /// batch, and the two values a share reads in parallel, written here, at the boundary.
    fn take_rules(&mut self, rules: EcsRules) {
        self.rules = rules;
        self.log_window = rules.log_window();
        self.batch_budget = batch_budget_of(&rules);
        self.cells
            .spare_per_column
            .store(rules.chunk_spare_per_column, Ordering::Relaxed);
        self.cells
            .returns_to_system
            .store(rules.facts.returns_to_system, Ordering::Relaxed);
        self.cells
            .tally
            .chunk_rule_read_the_cache
            .store(rules.chunk_rule_read_the_cache(), Ordering::Relaxed);
    }

    /// The bounds of the batches of the game given while the world ran, taken when a step
    /// opens: two copies, the same values when none was given.
    pub(crate) fn take_batch_bounds(&mut self) {
        let rows = self.given.world_batch_rows_per_step;
        let bytes = self.given.world_batch_bytes_per_step;
        if self.rules.world_batch_rows_per_step == rows
            && self.rules.world_batch_bytes_per_step == bytes
        {
            return;
        }
        self.rules.world_batch_rows_per_step = rows;
        self.rules.world_batch_bytes_per_step = bytes;
        self.note_rules_waiting();
    }

    /// Whether a graph is bound to the world: a node of a graph holds a share of its storage,
    /// or a binding lives. A share of upkeep alone binds no graph: emptying a store reads and
    /// writes no value of a component, the mode of authority does not concern it.
    pub(crate) fn graph_bound(&self) -> bool {
        self.cells.shares.load(Ordering::Acquire) > 0
            || self.cells.bindings.load(Ordering::Acquire) > 0
    }

    /// What `world.status` shows of the world: what the cells it shares with a share of its
    /// storage give (`WorldCells::status`), the current version its own (the version of the
    /// node that runs, in a step).
    pub fn status(&self) -> Result<WorldStatus, EcsError> {
        let mut status = self.cells.status()?;
        status.version = WorldVersion(self.version);
        Ok(status)
    }
}

/// The lists a destruction writes: the records, and the entities that changed place.
struct Leaving<'a> {
    records: &'a mut Vec<StructureRecord>,
    moved: &'a mut MovedEntities,
}

/// The stores outside the archetypes a destruction asks about each entity that leaves: of the
/// types of link and the keyed types of the world, only those whose store holds something
/// when the destruction or the passage starts (neither ever fills an empty store).
#[derive(Clone, Copy)]
struct Asked<'a> {
    relations: &'a [ComponentKey],
    keyed: &'a [ComponentKey],
    /// Whether the entity leaves as if it had never been (its birth undone): no pair is kept
    /// without it, whatever the rule of its type.
    never_born: bool,
}

/// The stores a destruction asks about an entity that leaves, on the thread that destroys:
/// what the tests count.
#[cfg(test)]
pub(crate) mod destroy_counts {
    use core::cell::Cell;

    thread_local! {
        /// The keyed stores and stores of links asked about an entity that leaves.
        pub(crate) static STORES_ASKED: Cell<u64> = const { Cell::new(0) };
        /// The types of link asked about an entity of a cascade to find the cascade.
        pub(super) static CASCADE_LINKS_ASKED: Cell<u64> = const { Cell::new(0) };
    }
}

/// Where the values of an entity a destruction takes out go: into another world (`extract`
/// in `Move`), or dropped, handed first to the sinks of the stores when the world has any.
enum Leaves<'t, 'h> {
    /// Moved into the columns of a target.
    Moved(&'t mut dyn RowTarget),
    /// Dropped, through the sinks when there are.
    Dropped(Option<&'t mut SinkTarget<'h>>),
}

impl Leaves<'_, '_> {
    /// Where the values go, column by column: the target, or the sinks; none when they are
    /// dropped without sinks.
    fn target(&mut self) -> Option<&mut dyn RowTarget> {
        match self {
            Self::Moved(target) => Some(&mut **target),
            Self::Dropped(sinks) => sinks
                .as_deref_mut()
                .map(|sinks| sinks as &mut dyn RowTarget),
        }
    }
}

/// Destroys one entity of a cascade held by `change`: its records written into the records of
/// `lists`, the entity that takes its row into its moves. Of the stores outside the archetype,
/// only those of `asked` are read, never the other types; each in shared mode, and borrowed to
/// write only when the entity is in it. Its values go where `leaves` says; dropped with sinks,
/// they reach them, and the sinks say whether its index is held.
fn destroy_one(
    cells: &WorldCells,
    change: &mut Change<'_>,
    archetypes: &ArchetypeGraph,
    lists: &mut Leaving<'_>,
    asked: Asked<'_>,
    entity: EntityHandle,
    mut leaves: Leaves<'_, '_>,
) -> Result<(), EcsError> {
    let Leaving {
        records,
        moved: moved_list,
    } = lists;
    let location = cells.entities()?.locate(entity)?;
    let archetype = archetypes.get(location.archetype)?;
    let columns = archetype.columns();
    // What the sinks say of its index, read before anything changes: a sink borrowed
    // elsewhere refuses the destruction before it starts (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md precision 82,
    // draft).
    let fate = match &mut leaves {
        Leaves::Dropped(Some(sinks)) => sinks.fate(columns, entity)?,
        _ => IndexFate::Free,
    };
    records.push(StructureRecord::new(
        entity,
        None,
        StructureKind::Destroy,
        0,
    ));
    // First every pair the entity is the source of, type by type in the order of the names.
    for &relation in asked.relations {
        let cell = cells.pairs(relation)?;
        #[cfg(test)]
        crate::thread_counts::add(&destroy_counts::STORES_ASKED);
        if !cell.shared()?.has_targets(entity) {
            continue;
        }
        cell.exclusive()?.unlink_source(entity, &mut |target| {
            records.extend(link_records(
                entity,
                target,
                relation,
                StructureKind::Unrelate,
            ));
        });
        // Each version raised once its change is made: a refusal raises nothing.
        change.touch(&[relation]);
    }
    // Then, type by type, the pairs that target it: the rule of the type applies (a source to
    // destroy is in the cascade already).
    for &relation in asked.relations {
        let cell = cells.pairs(relation)?;
        #[cfg(test)]
        crate::thread_counts::add(&destroy_counts::STORES_ASKED);
        if !cell.shared()?.has_sources(entity) {
            continue;
        }
        let rule = match cells.relation_rules.of(relation) {
            OnTargetDestroyed::KeepDangling if asked.never_born => OnTargetDestroyed::Remove,
            rule => rule,
        };
        // Each pair taken out of the ring of the target, in its order.
        cell.exclusive()?
            .release_target(entity, rule, &mut |source| {
                records.extend(link_records(
                    source,
                    entity,
                    relation,
                    StructureKind::Unrelate,
                ));
            });
        change.touch(&[relation]);
    }
    // The keyed stores: an empty one is skipped, the others read in shared mode first.
    for &key in asked.keyed {
        let cell = cells.keyed(key)?;
        #[cfg(test)]
        crate::thread_counts::add(&destroy_counts::STORES_ASKED);
        {
            let store = cell.shared()?;
            if store.len() == 0 || store.value(entity).is_none() {
                continue;
            }
        }
        match leaves.target().and_then(|target| target.column(key)) {
            Some(out) => {
                cell.exclusive()?.take_into(entity, out)?;
            }
            None => {
                cell.exclusive()?.remove(entity);
            }
        }
        change.touch(&[key]);
    }
    if let Some(id) = identity_in(cells, change, location)? {
        cells.index_mut()?.remove(id, entity);
    }
    let mut entities = cells.entities_mut()?;
    if let Leaves::Dropped(Some(sinks)) = &mut leaves {
        sinks.keep_switches(change, (location.archetype, location.row), columns)?;
    }
    let moved = change.swap_remove(location.archetype, columns, location.row, leaves.target())?;
    // The row is gone: every type of the entity lost one.
    change.touch(archetype.by_name());
    if let Some(moved) = moved {
        entities.relocate(
            moved.entity,
            Location {
                archetype: location.archetype,
                row: moved.to,
            },
        )?;
        moved_list.note(moved.entity);
    }
    match fate {
        IndexFate::Free => entities.release(entity)?,
        IndexFate::Hold => entities.hold(entity)?,
    }
    if let Leaves::Dropped(Some(sinks)) = leaves {
        sinks.deliver(entity);
        // Noted once the row is gone, never for a destruction refused on its way.
        sinks.note_death(entity, location.archetype, fate);
    }
    Ok(())
}

/// The index of `entity`, as a rank of a set of bits.
pub(crate) fn index_of(entity: EntityHandle) -> usize {
    usize::try_from(entity.raw().index()).unwrap_or(usize::MAX)
}

/// Fixed (structure): the ends of a link, its source and its target: a record for each.
pub(crate) const LINK_ENDS: usize = 2;

/// The two records of a link made or undone: the source and the type, then the target.
pub(crate) fn link_records(
    source: EntityHandle,
    target: EntityHandle,
    relation: ComponentKey,
    kind: StructureKind,
) -> [StructureRecord; LINK_ENDS] {
    [
        StructureRecord::new(source, Some(relation), kind, 0),
        StructureRecord::new(target, Some(relation), StructureKind::LinkTarget, 0),
    ]
}

/// The stable identity a value of `StableIdentity` holds.
fn identity_of(source: &BundleValue<'_>) -> Result<StableId, EcsError> {
    let identity = match source {
        BundleValue::Moved(any) => any
            .downcast_ref::<Option<StableIdentity>>()
            .and_then(|identity| identity.map(|identity| identity.0)),
        BundleValue::Reflected(value) => {
            <StableIdentity as Reflected>::from_reflected(*value).map(|identity| identity.0)
        }
    };
    identity.ok_or(EcsError::WrongType)
}

/// Whether the live entity `entity`, of the archetype `archetype`, has the type `key` (a
/// dense, keyed or marker type; for a link, whether it is the source of one).
pub(crate) fn has_type(
    cells: &WorldCells,
    entity: EntityHandle,
    archetype: &Archetype,
    key: ComponentKey,
) -> Result<bool, EcsError> {
    let decl = cells.types.decl(key)?;
    if decl.relation.is_some() {
        return Ok(cells.pairs(key)?.shared()?.has_targets(entity));
    }
    Ok(match decl.storage {
        Storage::Dense => archetype.has(key),
        Storage::Keyed => cells.keyed(key)?.shared()?.value(entity).is_some(),
    })
}

/// The stable identity the entity at `location` holds, read in its column.
pub(crate) fn identity_at(
    cells: &WorldCells,
    location: Location,
) -> Result<Option<StableId>, EcsError> {
    identity_read(
        cells.stable_key,
        |key| Ok(cells.archetypes()?.get(location.archetype)?.has(key)),
        |key, found| {
            cells
                .stores
                .read(key, location.archetype, location.row, found)
        },
    )
}

/// The stable identity of an entity, read in the column of `stable` (the key of
/// `StableIdentity`; none, nothing read): `None` when its archetype, by `has`, holds no such
/// column; else the value `read` gives of the column of that key.
pub(crate) fn identity_read(
    stable: Option<ComponentKey>,
    has: impl FnOnce(ComponentKey) -> Result<bool, EcsError>,
    read: impl FnOnce(ComponentKey, &mut dyn FnMut(&dyn Reflect)) -> Result<(), EcsError>,
) -> Result<Option<StableId>, EcsError> {
    let Some(key) = stable else {
        return Ok(None);
    };
    if !has(key)? {
        return Ok(None);
    }
    let mut found = None;
    read(key, &mut |value| {
        found = value_as::<StableIdentity>(value).map(|identity| identity.0);
    })?;
    Ok(found)
}

/// The stable identity the entity at `location` holds, read in its column held by `change`.
fn identity_in(
    cells: &WorldCells,
    change: &mut Change<'_>,
    location: Location,
) -> Result<Option<StableId>, EcsError> {
    identity_read(
        cells.stable_key,
        |key| Ok(cells.archetypes()?.get(location.archetype)?.has(key)),
        |key, found| change.read(key, location.archetype, location.row, found),
    )
}

/// Makes in the storage the columns of `to`, an archetype the graph just created.
fn make_columns(
    change: &mut Change<'_>,
    graph: &ArchetypeGraph,
    to: ArchetypeId,
) -> Result<(), EcsError> {
    let archetype = graph.get(to)?;
    change.create_archetype(
        to,
        archetype.columns(),
        archetype.rows_per_chunk(),
        archetype.row_bytes(),
    )
}

/// The archetype reached from `from` by adding or removing `key`, its columns made by the
/// storage when it is new (`step_archetype_set`).
pub(crate) fn step_archetype(
    cells: &WorldCells,
    rules: &EcsRules,
    change: &mut Change<'_>,
    graph: &mut ArchetypeGraph,
    from: ArchetypeId,
    key: ComponentKey,
    add: bool,
) -> Result<ArchetypeId, EcsError> {
    step_archetype_set(cells, rules, change, graph, from, &[key], add)
}

/// The archetype reached from `from` by adding (`add`) or removing every dense type of `keys`
/// at once, sorted by its caller, none twice (`DuplicateComponent` otherwise), its columns
/// made by the storage when it is new: one archetype made at most, never the archetypes
/// between (`ArchetypeGraph::step_set`, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md precision 54); a passage taken
/// again allocates nothing.
pub(crate) fn step_archetype_set(
    cells: &WorldCells,
    rules: &EcsRules,
    change: &mut Change<'_>,
    graph: &mut ArchetypeGraph,
    from: ArchetypeId,
    keys: &[ComponentKey],
    add: bool,
) -> Result<ArchetypeId, EcsError> {
    // A new archetype is made only once its columns are held, with the types stepped (a type
    // removed is in the row that moves, not in the new archetype): a refusal leaves neither
    // an archetype in the graph nor a column in a store.
    let (to, created) = graph.step_set(from, keys, add, &cells.types, rules, &mut |arrival| {
        change.hold(arrival)?;
        change.hold(keys)
    })?;
    if created {
        make_columns(change, graph, to)?;
    }
    Ok(to)
}

/// The archetype reached from `from` by adding `key` and, when given, its companion, in one
/// step (`step_archetype_set`): an insertion of one type, at once or by the writer.
pub(crate) fn step_archetype_adding(
    cells: &WorldCells,
    rules: &EcsRules,
    change: &mut Change<'_>,
    graph: &mut ArchetypeGraph,
    from: ArchetypeId,
    (key, companion): (ComponentKey, Option<ComponentKey>),
) -> Result<ArchetypeId, EcsError> {
    match companion {
        None => step_archetype(cells, rules, change, graph, from, key, true),
        Some(companion) => {
            let both = [key.min(companion), key.max(companion)];
            step_archetype_set(cells, rules, change, graph, from, &both, true)
        }
    }
}

/// The group of a row of the archetype `to`: the value of its group key, from the value
/// staged when `staged` is that key, else from the row `row` of `from`; zero without a group
/// key. `held`, the type the caller gives and its declaration, read once: its function of the
/// group is taken from it when it is the group key.
fn group_for(
    cells: &WorldCells,
    change: &mut Change<'_>,
    graph: &ArchetypeGraph,
    to: ArchetypeId,
    from: Option<Location>,
    staged: Option<ComponentKey>,
    held: Option<(ComponentKey, &ComponentDecl)>,
) -> Result<u128, EcsError> {
    let Some(group_key) = graph.get(to)?.group_key() else {
        return Ok(0);
    };
    let group_of = match held {
        Some((key, decl)) if key == group_key => group_of_decl(decl)?,
        _ => group_of_key(cells, group_key)?,
    };
    match (staged, from) {
        (Some(key), _) if key == group_key => change.staged_group(key, group_of),
        (_, Some(location)) => {
            change.group_of_row(group_key, location.archetype, location.row, group_of)
        }
        _ => Err(EcsError::NoComponent),
    }
}

/// Whether giving `source` to the type `decl` declares, whose value held is `held`, changes
/// its bits: what writes `Replace` for a type `replace_recorded`. A value that cannot be
/// compared counts as changed: a replacement is never lost in silence.
pub(crate) fn changes_bits(
    decl: &ComponentDecl,
    held: &dyn Reflect,
    source: &BundleValue<'_>,
) -> bool {
    decl.ops()
        .same_value
        .and_then(|same| same(held, source))
        .is_none_or(|same| !same)
}

/// Whether `source` replaces by other bits the value `held` reads, for a type
/// `replace_recorded`: what writes `Replace` for a keyed type, at once and by the writer. One
/// test of the flag for any other type, nothing read.
pub(crate) fn replaces_held<'h>(
    decl: &ComponentDecl,
    held: impl FnOnce() -> Option<&'h dyn Reflect>,
    source: &BundleValue<'_>,
) -> bool {
    decl.replace_recorded && held().is_some_and(|held| changes_bits(decl, held, source))
}

/// Whether `source` replaces by other bits the value the row at `location` holds of the dense
/// type `key`, read in its column held by `change`, before it is replaced: for a type
/// `replace_recorded`, at once by one type and by several. One test of the flag for any other
/// type, nothing read.
#[inline]
fn replaces_row(
    change: &mut Change<'_>,
    decl: &ComponentDecl,
    key: ComponentKey,
    location: Location,
    source: &BundleValue<'_>,
) -> Result<bool, EcsError> {
    let mut changes = false;
    if decl.replace_recorded {
        change.read(key, location.archetype, location.row, &mut |held| {
            changes = changes_bits(decl, held, source);
        })?;
    }
    Ok(changes)
}

/// Gives the dense type `key` to `entity`: replaced in place when it has it, else the entity
/// moves to the archetype with it. The value is converted and its bounds checked once, into
/// its store, and the columns of the entity are held, before any row moves; the value is
/// dropped on a refusal. Returns the record it writes: `Add` for a type added, `Replace` for
/// a value of a type `replace_recorded` replaced by one of other bits, none otherwise.
fn insert_dense(
    cells: &WorldCells,
    rules: &EcsRules,
    change: &mut Change<'_>,
    given: Given<'_>,
    source: BundleValue<'_>,
    moved: &mut MovedEntities,
) -> Result<Inserted, EcsError> {
    let Given {
        location,
        key,
        decl,
        ..
    } = given;
    let mut graph = cells.archetypes_mut()?;
    let has_store = change.has_store(key);
    let had = graph.get(location.archetype)?.has(key);
    if had && !has_store {
        return Ok(Inserted::default());
    }
    // A reflected value of the type, over a value the entity has, is written in place: no
    // value made, a text or a list keeping its room (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/011-api-publique.md precision 80); the row
    // is reached once, the bits of before compared there for a type that records its
    // replacements. A group key moves the row to the group of its value: never in place.
    if had
        && has_store
        && !decl.group_key
        && let BundleValue::Reflected(value) = &source
    {
        let mut replaced = false;
        let mut compare = |held: &dyn Reflect| replaced = changes_bits(decl, held, &source);
        let before: crate::storage::HeardBefore<'_> = if decl.replace_recorded {
            Some(&mut compare)
        } else {
            None
        };
        if change.assign_reflected(key, location.archetype, location.row, *value, before)? {
            return Ok(Inserted {
                kind: replaced.then_some(StructureKind::Replace),
                companion: None,
            });
        }
    }
    let replaced = had && replaces_row(change, decl, key, location, &source)?;
    if has_store {
        change.stage(key, source)?;
    }
    let insertion = Insertion {
        given,
        had,
        staged: has_store.then_some(key),
    };
    let placed = place_dense(cells, rules, change, &mut graph, &insertion, moved);
    if placed.is_err() && has_store {
        // The value waits no more: dropped with the refusal.
        change.unstage(key)?;
    }
    Ok(match placed? {
        Placed::Added { companion } => Inserted {
            kind: Some(StructureKind::Add),
            companion,
        },
        Placed::Kept => Inserted {
            kind: replaced.then_some(StructureKind::Replace),
            companion: None,
        },
    })
}

/// What an insertion did: the record of the type given (`Add`, `Replace`, or none), and the
/// companion it added with it.
#[derive(Clone, Copy, Default)]
struct Inserted {
    kind: Option<StructureKind>,
    companion: Option<ComponentKey>,
}

/// What `place_dense` did with the type.
#[derive(Clone, Copy)]
enum Placed {
    /// It was there: replaced in place, or moved to the group of its new value.
    Kept,
    /// It was added, its companion with it when the entity had none.
    Added { companion: Option<ComponentKey> },
}

/// The archetype reached from `from` by adding the dense types of `adding` and the companion
/// of each type of `asking` (its key and its declaration) that has one, when neither `from` nor
/// `adding` has it (given, or added for another type), in one step: one archetype made at most,
/// none between (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 points 15 and 22 (d), and 54). The one walk
/// of a creation, of an insertion of several types, of a creation by the writer, of a batch and
/// of a reserve. `added` hears each companion added, with the change, its key and the
/// declaration of the type that asks for it, before the step. `adding` takes the companions and
/// is sorted; a type twice in it is refused (`DuplicateComponent`). Generic, so that each
/// caller's walk and hearing are direct calls, inlined.
pub(crate) fn arrive_adding<'s, A, F>(
    cells: &WorldCells,
    rules: &EcsRules,
    change: &mut Change<'s>,
    graph: &mut ArchetypeGraph,
    from: ArchetypeId,
    adding: &mut Vec<ComponentKey>,
    (asking, mut added): (A, F),
) -> Result<ArchetypeId, EcsError>
where
    A: IntoIterator<Item = Result<(ComponentKey, &'static ComponentDecl), EcsError>>,
    F: FnMut(&mut Change<'s>, ComponentKey, &'static ComponentDecl) -> Result<(), EcsError>,
{
    let source = graph.get(from)?;
    for asked in asking {
        let (key, decl) = asked?;
        let Some(companion) = cells.companion_of(key, decl) else {
            continue;
        };
        if source.has(companion) || adding.contains(&companion) {
            continue;
        }
        adding.push(companion);
        added(change, companion, decl)?;
    }
    adding.sort_unstable();
    step_archetype_set(cells, rules, change, graph, from, adding, true)
}

/// Stages the starting value of the companion `companion` of the type `decl` declares, in its
/// store held by `change`.
pub(crate) fn stage_companion(
    change: &mut Change<'_>,
    companion: ComponentKey,
    decl: &ComponentDecl,
) -> Result<(), EcsError> {
    let value = decl.ops().companion_value.ok_or(EcsError::WrongType)?;
    value(&mut |given| change.stage(companion, given).map(|()| 0)).map(|_| ())
}

/// What `insert` already read of the component it gives: the entity, where it lives, the type
/// and its declaration, read once.
#[derive(Clone, Copy)]
struct Given<'a> {
    entity: EntityHandle,
    location: Location,
    key: ComponentKey,
    decl: &'a ComponentDecl,
}

/// What `insert_dense` read of one insertion: what `insert` gave, then what the graph holds.
struct Insertion<'a> {
    given: Given<'a>,
    /// Whether the entity had the type.
    had: bool,
    /// The type, when its value is staged in its column.
    staged: Option<ComponentKey>,
}

/// The second half of `insert_dense`, the value staged when the type has a column.
fn place_dense(
    cells: &WorldCells,
    rules: &EcsRules,
    change: &mut Change<'_>,
    graph: &mut ArchetypeGraph,
    insertion: &Insertion<'_>,
    moved: &mut MovedEntities,
) -> Result<Placed, EcsError> {
    let Insertion {
        given:
            Given {
                entity,
                location,
                key,
                decl,
            },
        had,
        staged,
    } = *insertion;
    // The columns the entity leaves, held once for its whole change (`move_entity`).
    change.hold(graph.get(location.archetype)?.columns())?;
    if had {
        if decl.group_key {
            // A new value of the group key moves the row to the group of that value: a change
            // of structure, never a write in place.
            let group_of = group_of_decl(decl)?;
            let group = change.staged_group(key, group_of)?;
            let current = change.group_of_row(key, location.archetype, location.row, group_of)?;
            if group != current {
                let target = Target {
                    to: location.archetype,
                    group,
                    staged,
                    keeps_switch: decl.toggle,
                    companion: None,
                };
                move_entity(
                    cells,
                    change,
                    graph,
                    (entity, location),
                    target,
                    moved,
                    None,
                )?;
                return Ok(Placed::Kept);
            }
        }
        change.assign_staged(key, location.archetype, location.row)?;
        return Ok(Placed::Kept);
    }
    // The companion, when the entity has none: in the same move, to the same archetype of
    // arrival, none made between. One test of a field for a type without one.
    let companion = cells.missing_companion(graph, location.archetype, key, decl)?;
    let mut companion_staged = None;
    if let Some(companion) = companion
        && change.has_store(companion)
    {
        stage_companion(change, companion, decl)?;
        companion_staged = Some(companion);
    }
    let mut add = || -> Result<(), EcsError> {
        let to = step_archetype_adding(
            cells,
            rules,
            change,
            graph,
            location.archetype,
            (key, companion),
        )?;
        let group = group_for(
            cells,
            change,
            graph,
            to,
            Some(location),
            staged,
            Some((key, decl)),
        )?;
        let target = Target {
            to,
            group,
            staged,
            keeps_switch: false,
            companion: companion_staged,
        };
        move_entity(
            cells,
            change,
            graph,
            (entity, location),
            target,
            moved,
            None,
        )
    };
    let added = add();
    if added.is_err()
        && let Some(companion) = companion_staged
    {
        change.unstage(companion)?;
    }
    added.map(|()| Placed::Added { companion })
}

/// The function that reads the group value of the group key `key`, its declaration read.
fn group_of_key(cells: &WorldCells, key: ComponentKey) -> Result<GroupOf, EcsError> {
    group_of_decl(cells.types.decl(key)?)
}

/// The function that reads the group value of the group key `decl` declares.
fn group_of_decl(decl: &ComponentDecl) -> Result<GroupOf, EcsError> {
    decl.ops().group_of.ok_or(EcsError::WrongType)
}

/// Where a row goes: its archetype, its group, the type whose value is staged, and the
/// companion added with it whose starting value is staged.
#[derive(Clone, Copy)]
struct Target {
    to: ArchetypeId,
    group: u128,
    staged: Option<ComponentKey>,
    /// Whether the entity holds the type staged and it has a switch: its row moves with its
    /// switch and its mark, then takes the value, rather than being dropped and pushed again
    /// as at a birth (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 22 (g)). A caller gives `held &&
    /// decl.toggle`; a change of group gives `decl.toggle` alone, the two being equal there:
    /// only a type the entity holds changes its group. A type added gives `false`.
    keeps_switch: bool,
    companion: Option<ComponentKey>,
}

/// Fixed (structure): the records a change made during an application keeps on its stack
/// (`World::insert_all_in_application`, `World::remove_all_in_application`): the most types the
/// keeper of the hierarchy gives or takes off one entity in one move — its links, its depth and
/// its global placement — with one to spare; `the_rows_of_a_node_fit_the_records_of_the_stack`
/// (`spatial/keeper.rs`) fails when the rows the keeper gives outgrow it.
pub(crate) const STACK_RECORDS: usize = 4;

/// The record of `key` taken off `entity` at once.
fn removal_record(entity: EntityHandle, key: ComponentKey) -> StructureRecord {
    StructureRecord::new(entity, Some(key), StructureKind::Remove, 0)
}

/// What `remove_now` and `remove_all_now` read of the components they take off: the entity,
/// where it lives, the types.
#[derive(Clone, Copy)]
struct Removal<'k> {
    entity: EntityHandle,
    location: Location,
    /// Sorted, none twice.
    keys: &'k [ComponentKey],
}

/// Removes the dense types `keys` from `entity` in one move: the entity goes once to the
/// archetype without them; `NoComponent`, nothing moved, when it lacks one. With `dropped`,
/// the values the move leaves go there, moved typed (the sinks of the removed rows).
fn remove_dense(
    cells: &WorldCells,
    rules: &EcsRules,
    change: &mut Change<'_>,
    removal: Removal<'_>,
    moved: &mut MovedEntities,
    dropped: Option<&mut dyn RowTarget>,
) -> Result<(), EcsError> {
    let Removal {
        entity,
        location,
        keys,
    } = removal;
    let mut graph = cells.archetypes_mut()?;
    let from = graph.get(location.archetype)?;
    if keys.iter().any(|&key| !from.has(key)) {
        return Err(EcsError::NoComponent);
    }
    // The columns the entity leaves, held once for its whole change (`move_entity`).
    change.hold(from.columns())?;
    // The archetype without them found at once: none made between (`step_archetype_set`).
    let to = step_archetype_set(
        cells,
        rules,
        change,
        &mut graph,
        location.archetype,
        keys,
        false,
    )?;
    let group = group_for(cells, change, &graph, to, Some(location), None, None)?;
    let target = Target {
        to,
        group,
        staged: None,
        keeps_switch: false,
        companion: None,
    };
    move_entity(
        cells,
        change,
        &graph,
        (entity, location),
        target,
        moved,
        dropped,
    )
}

/// Moves `entity` from `location` to a row of the group `group` of `to` (the same archetype
/// when only its group changes); pushes the value staged in the store of `staged` when
/// given, in place of the value the row had of that type. The entity that takes its old row
/// is placed again.
///
/// The caller holds every column of the archetype of `location` already (it read them to
/// decide the move): they are not taken again here. The columns of `to` are taken by the row
/// it takes, first, before anything moves (`Change::allocate_row`), so that a refusal still
/// changes nothing (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 21).
fn move_entity(
    cells: &WorldCells,
    change: &mut Change<'_>,
    graph: &ArchetypeGraph,
    (entity, location): (EntityHandle, Location),
    target: Target,
    moved_list: &mut MovedEntities,
    dropped: Option<&mut dyn RowTarget>,
) -> Result<(), EcsError> {
    let Target {
        to,
        group,
        staged,
        keeps_switch,
        companion,
    } = target;
    let from_archetype = graph.get(location.archetype)?;
    let to_archetype = graph.get(to)?;
    let from_columns = from_archetype.columns();
    let to_columns = to_archetype.columns();
    let mut entities = cells.entities_mut()?;
    // The columns of arrival taken first, when the archetype changes; a change of group stays
    // in the columns its caller holds (`007-placement-hierarchie-replication-et-reflexion.md` precision 27 point 22 (e)).
    let to_row = if to == location.archetype {
        change.allocate_held_row(to, to_columns, group, entity)?
    } else {
        change.allocate_row(to, to_columns, group, entity)?
    };
    let moved = change.move_held_row(
        RowAt {
            archetype: location.archetype,
            columns: from_columns,
            row: location.row,
        },
        RowAt {
            archetype: to,
            columns: to_columns,
            row: to_row,
        },
        staged.filter(|_| !keeps_switch),
        dropped,
    )?;
    // The row moved: the types of both archetypes saw it leave or come, the type staged
    // among them. A refusal before this point raised nothing.
    change.touch(from_archetype.by_name());
    change.touch(to_archetype.by_name());
    if let Some(key) = staged {
        if keeps_switch {
            change.assign_staged(key, to, to_row)?;
        } else {
            change.push_staged(key, to, to_row)?;
        }
    }
    if let Some(key) = companion {
        change.push_staged(key, to, to_row)?;
    }
    relocate_moved(
        &mut entities,
        entity,
        Location {
            archetype: to,
            row: to_row,
        },
        location.archetype,
        moved,
        moved_list,
    )
}

/// Writes where `entity` is after its move, `at`, and where the entity whose row took its old
/// one in `left` is, if a row moved: both noted in the moves.
pub(crate) fn relocate_moved(
    entities: &mut EntityTable,
    entity: EntityHandle,
    at: Location,
    left: ArchetypeId,
    moved: Option<RowMove>,
    moved_list: &mut MovedEntities,
) -> Result<(), EcsError> {
    entities.relocate(entity, at)?;
    moved_list.note(entity);
    if let Some(moved) = moved {
        entities.relocate(
            moved.entity,
            Location {
                archetype: left,
                row: moved.to,
            },
        )?;
        moved_list.note(moved.entity);
    }
    Ok(())
}

/// What the walk of a bundle found.
struct Walked {
    archetype: ArchetypeId,
    group: u128,
    identity: Option<StableId>,
    error: Option<EcsError>,
}

/// The walk of a bundle: each value converted and its bounds checked into its store, where it
/// waits (`staged`); the archetype found, the group value and the stable identity read.
struct StageValues<'a, 's> {
    cells: &'a WorldCells,
    rules: &'a EcsRules,
    change: &'a mut Change<'s>,
    graph: &'a mut ArchetypeGraph,
    seen: &'a mut BitSet,
    staged: &'a mut Vec<ComponentKey>,
    /// The types given that have a companion, with their declaration, to add it when the
    /// bundle has none.
    wanting: &'a mut Vec<(ComponentKey, &'static ComponentDecl)>,
    /// The dense types the entity is born with, companions included: its archetype, reached
    /// at once once the walk is over (`arrive`).
    adding: &'a mut Vec<ComponentKey>,
    walked: Walked,
}

impl StageValues<'_, '_> {
    /// Stages one value. Its flags and its function of the group come from the registry's
    /// declaration of its type, found with its key by one search, never from the declaration
    /// the bundle names: a bundle written by hand cannot slip in another (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md
    /// precision 27 points 21 and 22 (f)).
    fn stage(
        &mut self,
        named: &'static ComponentDecl,
        value: BundleValue<'_>,
    ) -> Result<(), EcsError> {
        let cells = self.cells;
        let (key, decl) = cells
            .types
            .found_by_decl(named)
            .ok_or(EcsError::UnknownType)?;
        if self.seen.capacity() <= key.index() {
            return Err(EcsError::UnknownType);
        }
        if self.seen.contains(key.index()) {
            return Err(EcsError::DuplicateComponent);
        }
        self.seen.insert(key.index());
        if decl.relation.is_some() {
            return Err(EcsError::WrongType);
        }
        if Some(key) == cells.stable_key {
            self.walked.identity = Some(identity_of(&value)?);
        }
        if decl.companion.is_some() {
            self.wanting.push((key, decl));
        }
        match decl.storage {
            Storage::Dense => {
                if self.change.has_store(key) {
                    self.change.stage(key, value)?;
                    self.staged.push(key);
                    if decl.group_key {
                        self.walked.group = self.change.staged_group(key, group_of_decl(decl)?)?;
                    }
                }
                self.adding.push(key);
            }
            Storage::Keyed => {
                cells.keyed(key)?.exclusive()?.stage(value)?;
                self.staged.push(key);
            }
        }
        Ok(())
    }
}

impl StageValues<'_, '_> {
    /// Adds the companion of each type given that has one, when the bundle gives none (its
    /// starting value staged, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 15), then reaches the
    /// archetype of every dense type at once, none made between (`003-architecture-crates-identites-et-stockage.md` precision 54).
    fn arrive(&mut self) {
        if self.walked.error.is_some() {
            return;
        }
        let staged = &mut *self.staged;
        let arrived = arrive_adding(
            self.cells,
            self.rules,
            self.change,
            self.graph,
            self.walked.archetype,
            self.adding,
            (
                self.wanting.iter().map(|&asking| Ok(asking)),
                |change: &mut Change<'_>, companion, decl| {
                    if change.has_store(companion) {
                        stage_companion(change, companion, decl)?;
                        staged.push(companion);
                    }
                    Ok(())
                },
            ),
        );
        match arrived {
            Ok(archetype) => self.walked.archetype = archetype,
            Err(error) => self.walked.error = Some(error),
        }
    }
}

impl BundleVisitor for StageValues<'_, '_> {
    fn component(&mut self, decl: &'static ComponentDecl, value: BundleValue<'_>) {
        if self.walked.error.is_some() {
            return;
        }
        if let Err(error) = self.stage(decl, value) {
            self.walked.error = Some(error);
        }
    }
}

/// Places the entity of a creation whose values are staged: its handle, its row, its values
/// pushed, its identity indexed. Everything that can refuse does before anything changes.
fn place_staged(
    cells: &WorldCells,
    change: &mut Change<'_>,
    archetypes: &ArchetypeGraph,
    reserved: Option<EntityHandle>,
    walked: Walked,
    staged: &[ComponentKey],
) -> Result<EntityHandle, EcsError> {
    if let Some(error) = walked.error {
        return Err(error);
    }
    let archetype = walked.archetype;
    let columns = archetypes.get(archetype)?.columns();
    let mut index = cells.index_mut()?;
    if let Some(id) = walked.identity {
        index.check_free(id, EntityHandle::DANGLING)?;
    }
    let mut entities = cells.entities_mut()?;
    let handle = match reserved {
        Some(handle) => match entities.locate(handle) {
            Err(EcsError::Reserved) => handle,
            _ => return Err(EcsError::Stale),
        },
        None => entities.reserve()?,
    };
    let row = match change.allocate_row(archetype, columns, walked.group, handle) {
        Ok(row) => row,
        Err(error) => {
            if reserved.is_none() {
                entities.release(handle)?;
            }
            return Err(error);
        }
    };
    // Every value is accepted and the row is taken: every type of the archetype sees a row
    // come, and each keyed type given once its value is in.
    change.touch(archetypes.get(archetype)?.by_name());
    for &key in staged {
        match cells.keyed(key) {
            Ok(keyed) => {
                keyed.exclusive()?.insert_staged(handle)?;
                change.touch(&[key]);
            }
            Err(_) => change.push_staged(key, archetype, row)?,
        }
    }
    entities.place_reserved(handle, Location { archetype, row })?;
    if let Some(id) = walked.identity {
        index.insert(id, handle)?;
    }
    Ok(handle)
}

/// One type an insertion of several gives (`World::insert_all_now`), as its move reads it.
#[derive(Clone, Copy)]
struct Inserting {
    key: ComponentKey,
    /// Whether the entity had it before.
    had: bool,
    /// Whether its value waits in its store of columns (a marker has none).
    staged: bool,
    /// Whether it is keyed: its value waits in its keyed store.
    keyed: bool,
    /// Whether the entity holds it and it has a switch: its row moves with its switch and its
    /// mark, then takes the value, rather than being dropped and pushed again as at a birth
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 22 (g)). Given `had && decl.toggle`, never
    /// `decl.toggle` alone: a value given here may be of a type the entity lacks; `false` for
    /// a keyed value and a companion.
    keeps_switch: bool,
    /// Its record: `Add`, `Replace`, or none for a value replaced that writes none.
    kind: Option<StructureKind>,
}

impl Inserting {
    /// The record of this type given to `entity`, if it writes one.
    fn record(&self, entity: EntityHandle) -> Option<StructureRecord> {
        self.kind
            .map(|kind| StructureRecord::new(entity, Some(self.key), kind, 0))
    }
}

/// The walk of the values of an insertion of several types: each value converted and its
/// bounds checked into its store, compared first for a type `replace_recorded`; the archetype
/// of arrival stepped by each type the entity lacks; the group of a group key given read.
struct AddValues<'a, 's> {
    cells: &'a WorldCells,
    rules: &'a EcsRules,
    change: &'a mut Change<'s>,
    graph: &'a mut ArchetypeGraph,
    seen: &'a mut BitSet,
    staged: &'a mut Vec<ComponentKey>,
    /// The types added that have a companion, with their declaration.
    wanting: &'a mut Vec<(ComponentKey, &'static ComponentDecl)>,
    /// The dense types the entity lacks, companions included: the archetype of arrival,
    /// reached at once once the walk is over (`arrive`).
    adding: &'a mut Vec<ComponentKey>,
    inserting: &'a mut Vec<Inserting>,
    entity: EntityHandle,
    from: Location,
    to: ArchetypeId,
    group: Option<u128>,
    error: Option<EcsError>,
}

impl AddValues<'_, '_> {
    /// Takes one value, read by the registry's declaration of its type (as
    /// `StageValues::stage`).
    fn add(
        &mut self,
        named: &'static ComponentDecl,
        value: BundleValue<'_>,
    ) -> Result<(), EcsError> {
        let cells = self.cells;
        let (key, decl) = cells
            .types
            .found_by_decl(named)
            .ok_or(EcsError::UnknownType)?;
        if self.seen.capacity() <= key.index() {
            return Err(EcsError::UnknownType);
        }
        if self.seen.contains(key.index()) {
            return Err(EcsError::DuplicateComponent);
        }
        self.seen.insert(key.index());
        if decl.relation.is_some() || Some(key) == cells.stable_key {
            return Err(EcsError::WrongType);
        }
        if matches!(decl.storage, Storage::Keyed) {
            let mut store = cells.keyed(key)?.exclusive()?;
            let held = store.value(self.entity);
            let had = held.is_some();
            let changes = replaces_held(decl, || held, &value);
            store.stage(value)?;
            self.staged.push(key);
            self.inserting.push(Inserting {
                key,
                had,
                staged: false,
                keyed: true,
                keeps_switch: false,
                kind: recorded(had, changes),
            });
            return Ok(());
        }
        let had = self.graph.get(self.from.archetype)?.has(key);
        let has_store = self.change.has_store(key);
        if had && !has_store {
            // A marker it has: nothing to give.
            return Ok(());
        }
        let changes = had && replaces_row(self.change, decl, key, self.from, &value)?;
        if has_store {
            self.change.stage(key, value)?;
            self.staged.push(key);
            if decl.group_key {
                self.group = Some(self.change.staged_group(key, group_of_decl(decl)?)?);
            }
        }
        if !had {
            self.adding.push(key);
            if decl.companion.is_some() {
                self.wanting.push((key, decl));
            }
        }
        self.inserting.push(Inserting {
            key,
            had,
            staged: has_store,
            keyed: false,
            keeps_switch: had && decl.toggle,
            kind: recorded(had, changes),
        });
        Ok(())
    }

    /// Adds the companion of each type added that has one, when neither the entity nor the
    /// values have it (its starting value staged), then reaches the archetype of arrival at
    /// once, none made between (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md precision 54).
    fn arrive(&mut self) {
        if self.error.is_some() {
            return;
        }
        let (staged, inserting) = (&mut *self.staged, &mut *self.inserting);
        let arrived = arrive_adding(
            self.cells,
            self.rules,
            self.change,
            self.graph,
            self.from.archetype,
            self.adding,
            (
                self.wanting.iter().map(|&asking| Ok(asking)),
                |change: &mut Change<'_>, companion, decl| {
                    let has_store = change.has_store(companion);
                    if has_store {
                        stage_companion(change, companion, decl)?;
                        staged.push(companion);
                    }
                    inserting.push(Inserting {
                        key: companion,
                        had: false,
                        staged: has_store,
                        keyed: false,
                        keeps_switch: false,
                        kind: Some(StructureKind::Add),
                    });
                    Ok(())
                },
            ),
        );
        match arrived {
            Ok(archetype) => self.to = archetype,
            Err(error) => self.error = Some(error),
        }
    }
}

impl BundleVisitor for AddValues<'_, '_> {
    fn component(&mut self, decl: &'static ComponentDecl, value: BundleValue<'_>) {
        if self.error.is_some() {
            return;
        }
        if let Err(error) = self.add(decl, value) {
            self.error = Some(error);
        }
    }
}

/// The record of a type given: `Add` when the entity lacked it, `Replace` when its value
/// changes its bits and it records its replacements, none otherwise.
fn recorded(had: bool, changes: bool) -> Option<StructureKind> {
    if !had {
        Some(StructureKind::Add)
    } else if changes {
        Some(StructureKind::Replace)
    } else {
        None
    }
}

/// Where an insertion of several types takes an entity: the archetype of arrival, and the
/// value of the group key given, if one is.
#[derive(Clone, Copy)]
struct Arrival {
    entity: EntityHandle,
    location: Location,
    to: ArchetypeId,
    group: Option<u128>,
}

/// Places the values of an insertion of several types, staged: in place when the archetype
/// and the group stay, else in one move to the row of `arrival`; then the keyed values. Only
/// the row taken can refuse, before anything changes.
fn place_all(
    cells: &WorldCells,
    change: &mut Change<'_>,
    graph: &ArchetypeGraph,
    arrival: Arrival,
    inserting: &[Inserting],
    moved_list: &mut MovedEntities,
) -> Result<(), EcsError> {
    let Arrival {
        entity,
        location,
        to,
        group,
    } = arrival;
    let from = location.archetype;
    // The group of the row, read in the layout: zero without a group key.
    let current = change.group_at(from, location.row)?;
    let group = match graph.get(to)?.group_key() {
        Some(_) => group.unwrap_or(current),
        None => 0,
    };
    let columns = inserting.iter().filter(|inserted| inserted.staged);
    if to == from && group == current {
        for inserted in columns {
            change.assign_staged(inserted.key, from, location.row)?;
        }
    } else {
        let from_archetype = graph.get(from)?;
        let to_archetype = graph.get(to)?;
        let mut entities = cells.entities_mut()?;
        // The columns of the archetype left are held since the start (`World::insert_all`).
        let to_row = if to == from {
            change.allocate_held_row(to, to_archetype.columns(), group, entity)?
        } else {
            change.allocate_row(to, to_archetype.columns(), group, entity)?
        };
        // One value replaced takes its new value in the move; the others move, then take it,
        // and so does any with a switch, which keeps its switch and its mark.
        let replaced = inserting
            .iter()
            .find(|inserted| inserted.staged && inserted.had && !inserted.keeps_switch)
            .map(|inserted| inserted.key);
        let moved = change.move_held_row(
            RowAt {
                archetype: from,
                columns: from_archetype.columns(),
                row: location.row,
            },
            RowAt {
                archetype: to,
                columns: to_archetype.columns(),
                row: to_row,
            },
            replaced,
            None,
        )?;
        change.touch(from_archetype.by_name());
        change.touch(to_archetype.by_name());
        for inserted in columns {
            if inserted.had && Some(inserted.key) != replaced {
                change.assign_staged(inserted.key, to, to_row)?;
            } else {
                change.push_staged(inserted.key, to, to_row)?;
            }
        }
        relocate_moved(
            &mut entities,
            entity,
            Location {
                archetype: to,
                row: to_row,
            },
            from,
            moved,
            moved_list,
        )?;
    }
    for inserted in inserting.iter().filter(|inserted| inserted.keyed) {
        cells
            .keyed(inserted.key)?
            .exclusive()?
            .insert_staged(entity)?;
        change.touch(&[inserted.key]);
    }
    Ok(())
}

/// Drops the values a refused creation staged.
fn unstage_all(cells: &WorldCells, change: &mut Change<'_>, staged: &[ComponentKey]) {
    for &key in staged {
        if let Ok(keyed) = cells.keyed(key) {
            if let Ok(mut keyed) = keyed.exclusive() {
                keyed.unstage();
            }
        } else {
            // A refusal to borrow leaves the value staged, dropped by the next stage.
            let _ = change.unstage(key);
        }
    }
}

/// The types a world in `remote` replays at once (`WorldCells::replayed_remote`): those of
/// `replayed`, the authority and the switch of the predicted entities.
fn replayed_remote(
    replayed: &BitSet,
    authority: Option<ComponentKey>,
    predicted: Option<ComponentKey>,
) -> BitSet {
    let mut remote = replayed.clone();
    for key in authority.into_iter().chain(predicted) {
        remote.insert(key.index());
    }
    remote
}

/// What a world reads of its types by key, made of the types alone: when the world is made,
/// and when its types are given new keys (`World::rekey`), so that nothing of it stays at the
/// old keys.
struct TypeTables {
    stable_key: Option<ComponentKey>,
    relations_by_name: Box<[ComponentKey]>,
    relation_rules: RelationRules,
    keyed_keys: Box<[ComponentKey]>,
    replayed: BitSet,
    replayed_remote: BitSet,
    authority_key: Option<ComponentKey>,
    predicted_key: Option<ComponentKey>,
    companions: Box<[Option<ComponentKey>]>,
    outside_by_name: Box<[ComponentKey]>,
}

impl TypeTables {
    /// The tables of `types`. A companion outside this build would never be given, nor one of
    /// a type kept out of the archetypes (a declaration written by hand that changes its
    /// storage after naming it): refused with its type.
    fn of(types: &FrozenTypes) -> Result<Self, EcsError> {
        let mut relations = Vec::new();
        let mut keyed_keys = Vec::new();
        let mut replayed = BitSet::with_capacity(types.len());
        let stable_key = types.key_of::<StableIdentity>();
        if let Some(stable) = stable_key {
            replayed.insert(stable.index());
        }
        let mut companions = Vec::with_capacity(types.len());
        for key in types.keys() {
            let decl = types.decl(key)?;
            if decl.replace_recorded && decl.has_column() {
                replayed.insert(key.index());
            }
            let companion = match decl.companion {
                Some(_) if !decl.in_archetype() => {
                    return Err(EcsError::DeclarationRefused {
                        ty: decl.desc.stable_name,
                        reason: COMPANION_IN_ARCHETYPE,
                    });
                }
                Some(companion) => Some(types.key_of_decl(companion).ok_or(
                    EcsError::DeclarationRefused {
                        ty: decl.desc.stable_name,
                        reason: "its companion is not declared in this build: declare the module of the companion too",
                    },
                )?),
                None => None,
            };
            companions.push(companion);
            if decl.relation.is_some() {
                relations.push(key);
            } else if matches!(decl.storage, Storage::Keyed) {
                keyed_keys.push(key);
            }
        }
        relations.sort_unstable_by_key(|key| types.name_of(*key));
        let relation_rules = RelationRules::declared(types)?;
        let mut outside: Vec<ComponentKey> = keyed_keys.iter().chain(&relations).copied().collect();
        outside.sort_unstable_by_key(|key| types.name_of(*key));
        let authority_key = types.key_of::<Authority>();
        let predicted_key = types.key_of::<Predicted>();
        Ok(Self {
            stable_key,
            relations_by_name: relations.into_boxed_slice(),
            relation_rules,
            keyed_keys: keyed_keys.into_boxed_slice(),
            replayed_remote: replayed_remote(&replayed, authority_key, predicted_key),
            replayed,
            authority_key,
            predicted_key,
            companions: companions.into_boxed_slice(),
            outside_by_name: outside.into_boxed_slice(),
        })
    }

    /// Puts the tables in `cells`, those it had dropped.
    fn put_in(self, cells: &mut WorldCells) {
        cells.stable_key = self.stable_key;
        cells.relations_by_name = self.relations_by_name;
        cells.relation_rules = self.relation_rules;
        cells.keyed_keys = self.keyed_keys;
        cells.replayed = self.replayed;
        cells.replayed_remote = self.replayed_remote;
        cells.authority_key = self.authority_key;
        cells.predicted_key = self.predicted_key;
        cells.companions = self.companions;
        cells.outside_by_name = self.outside_by_name;
    }
}

/// The keyed store of the type of `decl`, empty, for a keyed type that is not a link; `None`
/// for any other type.
fn keyed_cell(decl: &ComponentDecl, page_bytes: u32, account: MemoryAccount) -> Option<KeyedCell> {
    (matches!(decl.storage, Storage::Keyed) && decl.relation.is_none())
        .then(|| AtomicRefCell::new((decl.ops().keyed)(page_bytes, account)))
}

/// The store of pairs of the type of `decl`, empty, for a link; `None` for any other type.
fn pair_cell(decl: &ComponentDecl, page_bytes: u32, account: MemoryAccount) -> Option<PairCell> {
    decl.relation
        .is_some()
        .then(|| AtomicRefCell::new((decl.ops().pairs)(page_bytes, account)))
}

/// The new keys of a world prepared beside it (`World::prepare_rekey`), to give it by
/// `World::apply_rekey`: every table at the new keys, and the point of the world they were made
/// for.
pub struct PreparedRekey {
    at: RekeyPoint,
    made: Option<(Box<Rekeyed>, KeyMap)>,
}

impl core::fmt::Debug for PreparedRekey {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("PreparedRekey")
            .field("at", &self.at)
            .field("rekeys", &self.made.is_some())
            .finish()
    }
}

/// What a world is at for its new keys: the world itself, its version, its freeze, its
/// archetypes and the rules the tables of the new keys are made with, in force and given
/// (`World::apply_rules`, which keeps the version). The changes made at once at a boundary keep
/// the version, never the archetypes they make; what they write of a type the new keys forget is
/// judged again at the application.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct RekeyPoint {
    world: WorldId,
    version: u64,
    types: u64,
    archetypes: usize,
    rules: TableRules,
    given: TableRules,
}

impl RekeyPoint {
    /// Where `world` is now.
    fn of(world: &World) -> Result<Self, EcsError> {
        Ok(Self {
            world: world.cells.id,
            version: world.version,
            types: world.cells.types.stamp(),
            archetypes: world.cells.archetypes()?.len(),
            rules: TableRules::of(&world.rules),
            given: TableRules::of(&world.given),
        })
    }
}

/// The rules the tables of new keys are made with, and only those, a real by its bits (as
/// `RulesApplied::between` compares them): the size of a chunk and what its rule reads (its
/// fraction of the first-level cache, the cache read or taken when unread, its rows), the page
/// of the machine (the pages of the keyed stores and of the links) and the retention of the
/// events (their rings). The cadence, the room of the log or the budgets of a batch never
/// refuse new keys.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct TableRules {
    chunk_target: u32,
    chunk_l1_fraction: u64,
    chunk_min_rows: u32,
    chunk_max_rows: u32,
    chunk_unread_l1d_bytes: u32,
    l1d_bytes: Option<u32>,
    page_bytes: u32,
    events_retention_steps: u32,
}

impl TableRules {
    /// Those of `rules`.
    fn of(rules: &EcsRules) -> Self {
        Self {
            chunk_target: rules.chunk_target(),
            chunk_l1_fraction: rules.chunk_l1_fraction.to_bits(),
            chunk_min_rows: rules.chunk_min_rows,
            chunk_max_rows: rules.chunk_max_rows,
            chunk_unread_l1d_bytes: rules.chunk_unread_l1d_bytes,
            l1d_bytes: rules.facts.l1d_bytes,
            page_bytes: rules.facts.page_bytes,
            events_retention_steps: rules.events_retention_steps,
        }
    }
}

/// The tables of a world at the new keys of its types, made beside it by the first phase of
/// `World::rekey`, which changes nothing; the second phase takes them all, only by exchanges.
struct Rekeyed {
    types: FrozenTypes,
    tables: TypeTables,
    stores: RekeyedStores,
    /// The keyed stores and the stores of pairs, by new key: empty for a type new, nothing for
    /// a type kept, whose own takes the place.
    keyed: Box<[Option<KeyedCell>]>,
    pairs: Box<[Option<PairCell>]>,
    archetypes: ArchetypeGraph,
    deferred: RekeyedDeferred,
    resources: RekeyedResources,
    events: RekeyedEvents,
    /// The room of the lists a creation or an insertion fills, for the count of the new types.
    seen: BitSet,
    staged: Vec<ComponentKey>,
    wanting: Vec<(ComponentKey, &'static ComponentDecl)>,
    adding: Vec<ComponentKey>,
    inserting: Vec<Inserting>,
    /// The room of the lists a destruction fills, for the count of the new types of link and
    /// keyed types.
    live_relations: Vec<ComponentKey>,
    live_destroying: Vec<ComponentKey>,
    live_keyed: Vec<ComponentKey>,
    /// The room of the lists of the plan of application at the new keys, for a world that
    /// applied deferred changes already.
    apply_room: Option<ApplyRoom>,
}

impl Rekeyed {
    /// The first phase of `World::rekey` on `world`, to the types `types` by `map`: every table
    /// of the new keys made, and what the world still holds of a type `types` forgets refused
    /// (`TypeGone`), in the order of the keys of the world: archetypes, keyed stores and stores
    /// of pairs, resources, events. Reads the world, writes nothing in it.
    fn made(world: &World, types: &FrozenTypes, map: &KeyMap) -> Result<Self, EcsError> {
        let cells: &WorldCells = &world.cells;
        let old = &cells.types;
        cells.refuse_held_gone(Forgotten::ByMap(map))?;
        let archetypes = cells.archetypes()?.rekeyed(old, types, map)?;
        let resources = ResourceCells::rekeyed(types.resources());
        let events =
            cells
                .events
                .rekeyed(types.events(), map, world.rules.events_retention_steps)?;
        let tables = TypeTables::of(types)?;
        let live_relations = Vec::with_capacity(tables.relations_by_name.len());
        let live_destroying = Vec::with_capacity(tables.relations_by_name.len());
        let live_keyed = Vec::with_capacity(tables.keyed_keys.len());
        let page_bytes = world.rules.facts.page_bytes;
        let account = cells.stores.account();
        let mut keyed = Vec::with_capacity(types.len());
        let mut pairs = Vec::with_capacity(types.len());
        for (key, from) in types.keys().zip(map.components_from()) {
            let decl = types.decl(key)?;
            // A type kept takes its own store: none is made for it.
            let new = from.is_none();
            keyed.push(new.then(|| keyed_cell(decl, page_bytes, account)).flatten());
            pairs.push(new.then(|| pair_cell(decl, page_bytes, account)).flatten());
        }
        Ok(Self {
            types: types.clone(),
            tables,
            stores: cells.stores.rekeyed(types, map)?,
            keyed: keyed.into_boxed_slice(),
            pairs: pairs.into_boxed_slice(),
            archetypes,
            deferred: cells.deferred.rekeyed(types, map)?,
            resources,
            events,
            seen: BitSet::with_capacity(types.len()),
            staged: Vec::with_capacity(types.len()),
            wanting: Vec::with_capacity(types.len()),
            adding: Vec::with_capacity(types.len()),
            inserting: Vec::with_capacity(types.len()),
            live_relations,
            live_destroying,
            live_keyed,
            apply_room: world.apply.room_for(types.len()),
        })
    }
}

impl World {
    /// Gives the types of the world the keys of `types`, a new freeze of the same types (a
    /// reload of the code of the game in which they keep their shapes): out of a step, in the
    /// service batch, exclusive. Each type of the world, its resources and its events included,
    /// is found in `types` by its stable name or a former name; its rows keep their columns,
    /// their chunks, their marks and the version of their type, never copied, and no system is
    /// woken for it; the entities, their places, the numbers of the archetypes and their order
    /// do not move. The records kept in the structure log are written again at the new keys,
    /// so that a reader reads them without a gap; a type `types` forgets, of which the world
    /// holds nothing, is forgotten; a type new gets an empty store. The graphs are then built
    /// again from the types of the world and the world prepared for them: a graph, a node, a
    /// query or a creation batch made for the types before is refused (`ecs.types_changed`;
    /// `WrongType` for a batch never applied). A batch split over several steps refuses its
    /// rest with `ecs.types_changed`, what it created staying; it is given up as any batch:
    /// give back the handles reserved for its rest (`World::cancel_creation_batch`), then build
    /// the rest again for the new types. A batch done or cancelled gives an empty progress. Each
    /// observer of the structure is told (`StructureObserver::rekeyed`).
    ///
    /// Two phases: the first checks everything and makes every table at the new keys beside
    /// the world, without touching it; the second only exchanges the tables, nothing that can
    /// fail. A refusal therefore leaves the world as it was: `StepOpen`, `BindingOpen`, and
    /// `ecs.rekey_refused` (`RekeyRefused`) while a deferred change or command waits
    /// (`DeferredPending`), while a share of its storage lives (`SharesAlive`), for a
    /// type of another shape, version or type of value (`LayoutChanged`), declared otherwise
    /// (`DeclarationChanged`), or that `types` forgets while the world holds it (`TypeGone`).
    /// Out of a frame: linear in the types, the archetypes, the lanes and the records of the
    /// log, never in the entities. Given the freeze the world has already, it changes nothing
    /// and gives an empty report. The two phases are `prepare_rekey` and `apply_rekey`, which a
    /// running host calls apart (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 52 point 10 (b)).
    pub fn rekey(&mut self, types: &FrozenTypes) -> Result<RekeyReport, EcsError> {
        // The freeze the world has already: nothing to give, nothing touched, the graphs
        // prepared for it kept.
        if types.stamp() == self.cells.types.stamp() {
            return Ok(RekeyReport::default());
        }
        self.check_exchange()?;
        let prepared = self.prepare_rekey(types)?;
        self.apply_rekey(prepared)
    }

    /// The refusal of new keys while a deferred change or a command sent waits: also for a
    /// command that asks for them while the drain runs it (`World::drain_sent_commands`).
    fn check_nothing_waits(&self) -> Result<(), EcsError> {
        if self.apply.planned || self.cells.deferred.pending() {
            return Err(EcsError::RekeyRefused {
                ty: None,
                reason: RekeyRefusal::DeferredPending,
            });
        }
        Ok(())
    }

    /// The refusals of the exchange of the tables at new keys: a step open, a graph bound, a
    /// deferred change that waits, a share of the storage alive. The changes before the shares:
    /// the drain of the commands sent holds the cells twice, and no share is then to let go.
    fn check_exchange(&mut self) -> Result<(), EcsError> {
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        if self.cells.bindings.load(Ordering::Acquire) > 0 {
            return Err(EcsError::BindingOpen);
        }
        self.check_nothing_waits()?;
        let shares = self.cells.shares_alive();
        if shares > 0 || Arc::get_mut(&mut self.cells).is_none() {
            // Every holder of the storage but the world is a share: the count says them.
            let held = Arc::strong_count(&self.cells).saturating_sub(1);
            let shares = shares.max(t3dd_base::saturated_u32(held));
            return Err(EcsError::RekeyRefused {
                ty: None,
                reason: RekeyRefusal::SharesAlive { shares },
            });
        }
        Ok(())
    }

    /// The first phase of `rekey`: every check, and every table at the keys of `types` made
    /// beside the world, without touching it (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 52 point 10 (b)). It
    /// reads the world only, so it is done while a graph is bound and a share lives too: the
    /// refusals of `rekey` but `BindingOpen` and `SharesAlive`, the window of the going back open
    /// included (`RollbackWindowOpen`): nothing is let go for new keys that window would refuse.
    /// Out of a frame: linear in the
    /// types, the archetypes, the lanes and the records of the log.
    pub fn prepare_rekey(&self, types: &FrozenTypes) -> Result<PreparedRekey, EcsError> {
        let at = RekeyPoint::of(self)?;
        if types.stamp() == self.cells.types.stamp() {
            return Ok(PreparedRekey { at, made: None });
        }
        if self.step.is_some() {
            return Err(EcsError::StepOpen);
        }
        #[cfg(feature = "rollback")]
        if self.rollback.active {
            return Err(EcsError::RekeyRefused {
                ty: None,
                reason: RekeyRefusal::RollbackWindowOpen,
            });
        }
        self.check_nothing_waits()?;
        let map = self.cells.types.key_map_to(types)?;
        let made = Rekeyed::made(self, types, &map)?;
        Ok(PreparedRekey {
            at,
            made: Some((Box::new(made), map)),
        })
    }

    /// The second phase of `rekey`: the tables `prepared` made exchanged with the world's,
    /// nothing that can fail. Refused, the world as it was, with `ecs.rekey_refused`:
    /// `PreparedForAnotherWorld` for new keys prepared on another world; `ChangedSincePrepared`
    /// when the world changed since the preparation (its version, its types, its archetypes or
    /// the rules the tables of the new keys were made under, in force or given: `TableRules`);
    /// `TypeGone` when it holds now a keyed value, a link, a resource or an event of a type the
    /// new keys forget (written at once at the boundary, which keeps the version); and the
    /// refusals of `rekey` while a step is open, a graph bound, a share alive or a deferred
    /// change waits. Given a preparation of the freeze the world has already, an empty report.
    pub fn apply_rekey(&mut self, prepared: PreparedRekey) -> Result<RekeyReport, EcsError> {
        let refused = |reason| EcsError::RekeyRefused { ty: None, reason };
        let at = RekeyPoint::of(self)?;
        if at.world != prepared.at.world {
            return Err(refused(RekeyRefusal::PreparedForAnotherWorld));
        }
        if at != prepared.at {
            return Err(refused(RekeyRefusal::ChangedSincePrepared));
        }
        let Some((made, map)) = prepared.made else {
            return Ok(RekeyReport::default());
        };
        // The photos, the graveyard and the records of the going back hold the keys of now:
        // refused while the window is open, the world left as it was (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md
        // precision 82, draft).
        #[cfg(feature = "rollback")]
        if self.rollback.active {
            return Err(refused(RekeyRefusal::RollbackWindowOpen));
        }
        self.check_exchange()?;
        self.cells.refuse_held_gone(Forgotten::ByMap(&map))?;
        let made = *made;
        // The photos of the types `predicted`, made again for the new types: the window is
        // closed (above), they hold nothing (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md precision 82, draft).
        #[cfg(feature = "rollback")]
        let photos = crate::rollback::RollbackCells::new(&made.types)?;
        let Some(cells) = Arc::get_mut(&mut self.cells) else {
            return Err(refused(RekeyRefusal::SharesAlive { shares: 0 }));
        };
        // From here, only exchanges: the world takes every table of the new keys at once.
        let Rekeyed {
            types,
            tables,
            stores,
            keyed,
            pairs,
            archetypes,
            deferred,
            resources,
            events,
            seen,
            staged,
            wanting,
            adding,
            inserting,
            live_relations,
            live_destroying,
            live_keyed,
            apply_room,
        } = made;
        let archetype_count = t3dd_base::saturated_u32(archetypes.len());
        cells.stores.take_rekeyed(stores, &map);
        map.take_components(&mut cells.keyed, keyed);
        map.take_components(&mut cells.pairs, pairs);
        *cells.archetypes.get_mut() = archetypes;
        let (log_records, log_records_without_type) = cells.log.get_mut().rekey(&map);
        cells.deferred.take_rekeyed(deferred, &map);
        cells.resources.take_rekeyed(resources, &map);
        cells.events.take_rekeyed(events, &map);
        cells.run_versions.forget_nodes();
        tables.put_in(cells);
        cells.types = types;
        #[cfg(feature = "rollback")]
        {
            cells.rollback = photos;
        }
        self.hooks.any_sink = cells.deferred.any_sink();
        // What a reader of the state sees follows the photos made again.
        #[cfg(feature = "rollback")]
        self.publish_rollback();
        // The tables of the types written by each graph go with the graphs: each is prepared
        // again for one built from the new types.
        self.node_writes = NodeWrites::default();
        self.node_resources = NodeResources::default();
        self.seen = seen;
        self.staged = staged;
        self.wanting = wanting;
        self.adding = adding;
        self.inserting = inserting;
        self.live_relations = live_relations;
        self.live_destroying = live_destroying;
        self.live_keyed = live_keyed;
        if let Some(room) = apply_room {
            self.apply.rekey(&map, room);
        }
        // The lists of steps exchanged whole at their new keys: their sum walked once.
        self.cells
            .apply_steps_bytes
            .store(self.apply.steps_held(), Ordering::Relaxed);
        self.note_apply_held();
        let told = tell_keys(&mut self.observers, &map);
        self.notices.rekeyed(&map);
        // The rules of the links follow their copy at the new keys; the copies read elsewhere,
        // which the service of a reload never meets, leave the rules the types declare.
        if let Err(refused) = self.take_relation_rules() {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "{}: the rules of the links were not taken from their setting after the new keys: each keeps the rule its type declares",
                refused.code().as_str()
            );
        }
        // Every observer told and the world whole at its new keys: a panic of one goes on.
        if let Err(panic) = told {
            resume_unwind(panic);
        }
        let (types_kept, types_added, types_forgotten) = map.counts();
        Ok(RekeyReport {
            types_kept,
            types_added,
            types_forgotten,
            archetypes: archetype_count,
            log_records,
            log_records_without_type,
        })
    }
}

/// The chunks of `reserve_rows`: the archetype of the dense types of `adding` (sorted and
/// none twice by the caller) found or made at once, with the companion each type of `wanting`
/// asks for, then room for `rows` rows in its group `group`, in whole chunks kept in reserve.
fn reserve_chunks(
    cells: &WorldCells,
    rules: &EcsRules,
    version: u64,
    (adding, wanting): (
        &mut Vec<ComponentKey>,
        &[(ComponentKey, &'static ComponentDecl)],
    ),
    rows: u32,
    group: u128,
) -> Result<(), EcsError> {
    debug_assert!(
        adding.is_sorted_by(|before, after| before < after),
        "the types of a reserve are sorted, none twice"
    );
    let mut change = cells.stores.begin_change(version)?;
    let mut archetypes = cells.archetypes_mut()?;
    // The archetype the rows land in: with the companion of each type that has one, as a
    // creation gives it (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 22 (d)).
    let archetype = arrive_adding(
        cells,
        rules,
        &mut change,
        &mut archetypes,
        EMPTY_ARCHETYPE,
        adding,
        (
            wanting.iter().map(|&asking| Ok(asking)),
            |_: &mut Change<'_>, _, _| Ok(()),
        ),
    )?;
    let columns = archetypes.get(archetype)?.columns();
    change.reserve(archetype, columns, rows, group)
}

/// Gives back the spare chunks past the reserve of each column, the empty pages and spare
/// room of the keyed stores and of the links, and the spare room of the index, until `limit`
/// bytes are given back (lowered by what is given); returns the bytes given back. The stores
/// of columns are walked or left to the nodes of the step `trim` as `columns` says; the rest
/// always goes back.
fn trim_stores(
    cells: &WorldCells,
    spare_per_column: u32,
    columns: ColumnTrim,
    version: u64,
    (limit, gone): (&mut u64, &mut RoomToFree),
) -> Result<u64, EcsError> {
    let mut change = cells.stores.begin_change(version)?;
    let archetypes = cells.archetypes()?;
    let mut given_back = change.trim(
        &archetypes,
        spare_per_column,
        columns,
        (&mut *limit, &mut *gone),
    )?;
    for keyed in cells.keyed.iter().flatten() {
        if *limit == 0 {
            return Ok(given_back);
        }
        let released = keyed.exclusive()?.trim(gone);
        *limit = limit.saturating_sub(released);
        given_back = given_back.saturating_add(released);
    }
    for pairs in cells.pairs.iter().flatten() {
        if *limit == 0 {
            return Ok(given_back);
        }
        let released = pairs.exclusive()?.trim(gone);
        *limit = limit.saturating_sub(released);
        given_back = given_back.saturating_add(released);
    }
    if *limit > 0 {
        let released = cells.index_mut()?.trim(gone);
        *limit = limit.saturating_sub(released);
        given_back = given_back.saturating_add(released);
    }
    Ok(given_back)
}

/// The binding of the storage of a world, while a graph is bound (the service batch, node S6
/// or S2): `'static`, without `Clone`; each node that reaches the storage takes its share from
/// it. A step does not open while one lives.
///
/// ```compile_fail
/// fn twice(binding: &t3dd_ecs::StorageBinding) -> t3dd_ecs::StorageBinding {
///     binding.clone()
/// }
/// ```
pub struct StorageBinding {
    cells: Arc<WorldCells>,
    /// The mode of authority of the world when the binding was made.
    authority: AuthorityCheck,
}

/// Refuses systems built for the mode of authority `graph` in a world of the mode `world`, at
/// the preparation and at the binding alike (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md precision 24 point 41 (a)).
pub(crate) fn same_authority(graph: AuthorityCheck, world: AuthorityCheck) -> Result<(), EcsError> {
    if graph == world {
        Ok(())
    } else {
        Err(EcsError::AuthorityMismatch { graph, world })
    }
}

impl StorageBinding {
    /// The mode of authority of the world of the binding: a node compares it with the mode its
    /// graph was built for (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md precision 24 point 41 (a)).
    pub fn authority(&self) -> AuthorityCheck {
        self.authority
    }

    /// Refuses this binding for a node built for another world than `world`
    /// (`ecs.bind_wrong_value`), then for another mode of authority than `authority`, then for
    /// the types of another freeze than `stamp` (`ecs.types_changed`), those the node was built
    /// for: the comparisons of each node that runs a system and of the node of plan of each
    /// point of application, at its binding, never at a step (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md precision 24
    /// points 41 (a), 42 (b) and 43).
    pub(crate) fn refuse_other(
        &self,
        world: WorldId,
        authority: AuthorityCheck,
        stamp: u64,
    ) -> Result<(), EcsError> {
        if self.world() != world {
            return Err(EcsError::BindWrongValue);
        }
        same_authority(authority, self.authority)?;
        self.refuse_other_types(stamp)
    }

    /// The binding of the storage of `world` that `binding` holds, for a node built for that
    /// world on the types of the freeze `stamp` (`FrozenTypes::stamp`): refused, before any
    /// share is taken, for a value that is not a binding of the storage or for another world
    /// (`ecs.bind_wrong_value`), then for the types of another freeze (`ecs.types_changed`),
    /// whose keys the node would read in the stores of other types. The one reading of a
    /// binding by every node that takes a share of it, in this crate and in the crates that
    /// make nodes of a step; the caller takes its share after it (`share`, `upkeep_share`).
    pub fn for_node(
        binding: &mut dyn Any,
        world: WorldId,
        stamp: u64,
    ) -> Result<&mut Self, BindError> {
        let wrong = BindError {
            code: codes::BIND_WRONG_VALUE,
        };
        let binding = binding.downcast_mut::<Self>().ok_or(wrong)?;
        if binding.world() != world {
            return Err(wrong);
        }
        binding
            .refuse_other_types(stamp)
            .map_err(|error| BindError { code: error.code() })?;
        Ok(binding)
    }

    /// The binding of an exclusive node built for the world `world` in the mode `authority`,
    /// for the types of the freeze `stamp`: it takes nothing, and refuses a value that is not a
    /// binding of the storage, then another world, another mode or other types
    /// (`refuse_other`). An exclusive system binds so, and the node of plan of each point of
    /// application, which every graph of a step has: a graph whose every system is left out is
    /// refused too.
    pub(crate) fn bind_exclusive(
        binding: &mut dyn Any,
        world: WorldId,
        authority: AuthorityCheck,
        stamp: u64,
    ) -> Result<&mut Self, BindError> {
        let binding = binding.downcast_mut::<Self>().ok_or(BindError {
            code: codes::BIND_WRONG_VALUE,
        })?;
        binding
            .refuse_other(world, authority, stamp)
            .map_err(|error| BindError { code: error.code() })?;
        Ok(binding)
    }

    /// The identity of the world of the binding: a node compares it with the identity its
    /// graph was compiled for.
    pub fn world(&self) -> WorldId {
        self.cells.id
    }

    /// The number of the freeze of the types of the world of the binding
    /// (`FrozenTypes::stamp`), which cannot change while it lives (`World::rekey` refuses a
    /// binding open): a node compares it with the types it was built for.
    pub(crate) fn types_stamp(&self) -> u64 {
        self.cells.types.stamp()
    }

    /// Refuses this binding for a node built for the types of another freeze than `stamp`
    /// (`ecs.types_changed`): types given new keys since (`World::rekey`). One comparison per
    /// node, at its binding, never at a step.
    pub(crate) fn refuse_other_types(&self, stamp: u64) -> Result<(), EcsError> {
        if self.types_stamp() == stamp {
            Ok(())
        } else {
            Err(EcsError::TypesChanged)
        }
    }

    /// A share of the storage, for one node of a graph that reaches it: while it lives, a graph
    /// is bound to the world.
    pub fn share(&mut self) -> StorageShare {
        self.counted_share(false)
    }

    /// A share of the storage for its upkeep alone: a node that empties a store, which reads
    /// and writes no value of a component. It holds the storage as any share (`World::rekey`
    /// refuses while it lives), but binds no graph: the mode of authority of the world stays
    /// free to change (`World::set_authority_check`).
    pub fn upkeep_share(&mut self) -> StorageShare {
        self.counted_share(true)
    }

    /// A share of the storage, counted among the shares for its upkeep alone (`upkeep`) or
    /// among those that bind a graph.
    fn counted_share(&self, upkeep: bool) -> StorageShare {
        let count = if upkeep {
            &self.cells.upkeep_shares
        } else {
            &self.cells.shares
        };
        count.fetch_add(1, Ordering::Relaxed);
        StorageShare {
            cells: Arc::clone(&self.cells),
            upkeep,
        }
    }
}

impl Drop for StorageBinding {
    fn drop(&mut self) {
        self.cells.bindings.fetch_sub(1, Ordering::Relaxed);
    }
}

impl core::fmt::Debug for StorageBinding {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "StorageBinding({:?})", self.cells.id)
    }
}

/// The share of the storage of a world that one node holds, taken at the binding of its
/// graph: opaque, without `Clone`; it exposes the checked borrows of the stores and of their
/// chunks, never the shared possession.
///
/// ```compile_fail
/// fn twice(share: &t3dd_ecs::StorageShare) -> t3dd_ecs::StorageShare {
///     share.clone()
/// }
/// ```
pub struct StorageShare {
    pub(crate) cells: Arc<WorldCells>,
    /// Whether the share was taken for the upkeep of the storage alone: the count it is given
    /// back to at its end.
    upkeep: bool,
}

impl StorageShare {
    /// The identity of the world of the share.
    pub fn world(&self) -> WorldId {
        self.cells.id
    }

    /// What `world.status` shows of the world of the share: the same as `World::status`, but
    /// for the current version, that of the boundary out of a step and the first of the step
    /// in one (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 52 point 2).
    ///
    /// # Errors
    ///
    /// `Busy` while a cell it reads is written.
    pub fn status(&self) -> Result<WorldStatus, EcsError> {
        self.cells.status()
    }

    /// Whether the world of the share carries the mark of a running pair.
    pub fn pair_running(&self) -> bool {
        self.cells.pair_running()
    }

    /// The store of the dense type `key`, borrowed in shared mode, without waiting: `Busy`
    /// when it is held in exclusive mode. Its chunks are then borrowed one by one.
    pub fn read_store(&self, key: ComponentKey) -> Result<StoreRead<'_>, EcsError> {
        Ok(StoreRead {
            key,
            types: &self.cells.types,
            stores: &self.cells.stores,
            indexed: Some(key) == self.cells.stable_key,
            versions: &self.cells.run_versions,
            guard: self.cells.stores.borrow_store(key)?,
        })
    }

    /// The trims of the world that succeeded so far (`World::trim`): one word, read by a
    /// parameter at its plan to give back the room it holds at the first plan that sees it
    /// move.
    pub fn trims(&self) -> u64 {
        self.cells.trims.load(Ordering::Acquire)
    }

    /// Where the rows of each archetype are, read once by a task: its chunks, its groups, its
    /// count of rows and the entity of each row then cost no borrow and no barrier each. `Busy`
    /// while a change of structure is being made; while it lives, no change begins.
    pub fn layouts(&self) -> Result<LayoutsRead<'_>, EcsError> {
        Ok(LayoutsRead {
            guard: self.cells.stores.read_layouts()?,
        })
    }
}

/// Where the rows of each archetype are, read by a task once (`StorageShare::layouts`).
pub struct LayoutsRead<'s> {
    guard: LayoutsGuard<'s>,
}

impl LayoutsRead<'_> {
    /// The chunks of `archetype` in the order of its rows, with their count of rows.
    pub fn blocks(
        &self,
        archetype: ArchetypeId,
        f: &mut dyn FnMut(BlockIndex, u32),
    ) -> Result<(), EcsError> {
        self.guard.chunks_in_order(archetype, f)
    }

    /// The groups of `archetype`, by the value of their key, with their count of rows.
    pub fn groups(
        &self,
        archetype: ArchetypeId,
        f: &mut dyn FnMut(u128, u32),
    ) -> Result<(), EcsError> {
        self.guard.groups(archetype, f)
    }

    /// The count of rows of `archetype`.
    pub fn rows(&self, archetype: ArchetypeId) -> Result<u32, EcsError> {
        self.guard.rows(archetype)
    }

    /// The entity at the row `row_in_block` of the chunk `block` of `archetype`.
    pub fn entity_at(
        &self,
        archetype: ArchetypeId,
        block: BlockIndex,
        row_in_block: u32,
    ) -> Result<EntityHandle, EcsError> {
        self.guard.entity_at(archetype, block, row_in_block)
    }
}

impl Drop for StorageShare {
    fn drop(&mut self) {
        let count = if self.upkeep {
            &self.cells.upkeep_shares
        } else {
            &self.cells.shares
        };
        count.fetch_sub(1, Ordering::Relaxed);
    }
}

impl core::fmt::Debug for StorageShare {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        write!(f, "StorageShare({:?})", self.cells.id)
    }
}

/// A store borrowed in shared mode by a task: its chunks are borrowed one by one, in
/// exclusive mode to write, in shared mode to read, without waiting.
pub struct StoreRead<'s> {
    key: ComponentKey,
    types: &'s FrozenTypes,
    /// The stores of the world: the version of the type is raised there by a write.
    stores: &'s Stores,
    /// Whether the type is held by an index (`StableIdentity`): written by the world only.
    indexed: bool,
    /// The versions a write may be marked at.
    versions: &'s RunVersions,
    guard: StoreGuard<'s>,
}

impl StoreRead<'_> {
    /// Checks that `T` is the type of the store.
    fn check<T: Component>(&self) -> Result<(), EcsError> {
        if self.types.key_of::<T>() == Some(self.key) {
            Ok(())
        } else {
            Err(EcsError::WrongType)
        }
    }

    /// The rows of the chunk `block` of the column of `archetype`, to read: `Busy` when the
    /// chunk is borrowed to write.
    pub fn block<T: Component>(
        &self,
        archetype: ArchetypeId,
        block: BlockIndex,
    ) -> Result<BlockRead<'_, T>, EcsError> {
        self.check::<T>()?;
        Ok(BlockRead {
            rows: self.guard.block::<T>(archetype, block)?,
        })
    }

    /// The rows of the chunk `block` of the column of `archetype`, to write at `version` (the
    /// version of the node of the task, `TaskContext::version`): `Busy` when the chunk is
    /// borrowed elsewhere. `WrongType` for a type held by an index (`StableIdentity`): an
    /// identity changes only through the world, which keeps the index. A type
    /// `replace_recorded`, which changes only through an application, its replacements
    /// recorded, is refused when the code compiles (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 22
    /// (c)). `VersionOutOfStep` for
    /// a version out of the step open, or other than the version of the boundary out of a
    /// step. The raw slice of a chunk: the first write through it marks every row of the
    /// chunk at `version` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/004-detection-de-changement-et-requetes.md §3.6, the raw slice); a query marks only the
    /// rows that change.
    pub fn block_mut<T: Component>(
        &self,
        archetype: ArchetypeId,
        block: BlockIndex,
        version: WorldVersion,
    ) -> Result<BlockWrite<'_, T>, EcsError> {
        const { refuse_write_in_place(T::DECL) }
        self.check::<T>()?;
        if self.indexed {
            return Err(EcsError::WrongType);
        }
        self.versions.check(version, version)?;
        Ok(BlockWrite {
            chunk: self.guard.chunk_mut::<T>(archetype, block)?,
            stores: self.stores,
            key: self.key,
            version: version.0,
            marked: false,
        })
    }
}

/// The rows of a chunk, borrowed to read.
pub struct BlockRead<'b, T> {
    rows: AtomicRef<'b, [T]>,
}

impl<T> Deref for BlockRead<'_, T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        &self.rows
    }
}

/// The rows of a chunk, borrowed to write: the first write marks the whole chunk, its column
/// and its type.
pub struct BlockWrite<'b, T> {
    chunk: ChunkExclusive<'b, T>,
    stores: &'b Stores,
    key: ComponentKey,
    version: u64,
    marked: bool,
}

impl<T> Deref for BlockWrite<'_, T> {
    type Target = [T];

    fn deref(&self) -> &[T] {
        self.chunk.rows()
    }
}

impl<T> core::ops::DerefMut for BlockWrite<'_, T> {
    fn deref_mut(&mut self) -> &mut [T] {
        if !self.marked {
            self.marked = true;
            self.chunk
                .parts_mut()
                .1
                .marks_mut()
                .mark_whole(self.version);
            self.chunk.raise_column_version(self.version);
            self.stores.raise_type_version(self.key, self.version);
        }
        self.chunk.parts_mut().0
    }
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::{AtomicU32, Ordering};
    use std::panic::{AssertUnwindSafe, catch_unwind};
    use std::sync::Arc;

    use crate::change::step::{NodeRewind, next_test_time};
    use crate::entity::observer::{AppliedFrom, StructureObserver, StructureRecord};
    use crate::registry::error::RekeyRefusal;
    use crate::test_support::world_of_sets;
    use crate::{
        Component, ComponentDecl, ComponentSet, EcsError, EntityHandle, GroupKey,
        OnTargetDestroyed, ReflectedValues, RelationDecl, RelationTargets, Storage, World,
    };

    /// A position: a value of a column.
    #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "move.spot")]
    struct Spot(f32);

    impl Component for Spot {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Spot>();
    }

    /// A team: the key that groups the rows.
    #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "move.team")]
    struct Team(u16);

    impl GroupKey for Team {
        fn group_value(&self) -> u128 {
            u128::from(self.0)
        }
    }

    impl Component for Team {
        const DECL: &'static ComponentDecl =
            &ComponentDecl::of_cloneable::<Team>().with_group_key::<Team>();
    }

    /// A weight: another value of a column.
    #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "move.weight")]
    struct Weight(u32);

    impl Component for Weight {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Weight>();
    }

    static MOVE_TYPES: ComponentSet = ComponentSet {
        module: "move",
        components: &[Spot::DECL, Team::DECL, Weight::DECL],
    };

    /// A world of the module `move`, on a machine of a cache of 128 KiB.
    fn move_world() -> Result<World, EcsError> {
        world_of_sets(&[&MOVE_TYPES])
    }

    /// The times the columns of the stores were taken, by any change: the one counter both
    /// tests of a move read.
    fn holds(world: &World) -> u64 {
        world.cells.stores.column_holds.load(Ordering::Relaxed)
    }

    /// The columns an entity leaves are taken once for its move, by the change that decides
    /// it, never again by the move (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 points 21 and 22 (g)): an
    /// addition and a removal each take those it leaves once and those of arrival once, a
    /// destruction those it leaves once.
    #[test]
    fn a_move_takes_its_columns_once() -> Result<(), EcsError> {
        let mut world = move_world()?;
        let entity = world.create_now(&mut ReflectedValues(&[
            (Spot::DECL, &Spot(1.0)),
            (Team::DECL, &Team(1)),
        ]))?;
        let weight = world
            .types()
            .key_of::<Weight>()
            .ok_or(EcsError::UnknownType)?;
        // The archetypes made first: what is counted is a move, not a new archetype.
        world.insert_now(entity, Weight(1))?;
        world.remove_now(entity, weight)?;
        let mut before = holds(&world);
        world.insert_now(entity, Weight(3))?;
        assert_eq!(holds(&world) - before, 2, "an addition");
        before = holds(&world);
        world.remove_now(entity, weight)?;
        assert_eq!(holds(&world) - before, 2, "a removal");
        // A destruction takes the columns of the entity once, by the change that decides it.
        let other = world.create_now(&mut ReflectedValues(&[(Spot::DECL, &Spot(2.0))]))?;
        before = holds(&world);
        world.destroy_now(other)?;
        assert_eq!(holds(&world) - before, 1, "a destruction");
        // The entity is whole after its moves.
        let spot = world
            .types()
            .key_of::<Spot>()
            .ok_or(EcsError::UnknownType)?;
        let read = world.read_reflected(entity, spot)?;
        assert_eq!(t3dd_reflect::value_as::<Spot>(&*read), Some(&Spot(1.0)));
        Ok(())
    }

    /// A change of group takes the columns of its row once, by the change that decides it,
    /// and none of arrival: its archetype is the same (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point
    /// 22 (e)), by one type and by several.
    #[test]
    fn a_group_change_takes_its_columns_once() -> Result<(), EcsError> {
        let mut world = move_world()?;
        let entity = world.create_now(&mut ReflectedValues(&[
            (Spot::DECL, &Spot(1.0)),
            (Team::DECL, &Team(1)),
        ]))?;
        let mut before = holds(&world);
        world.insert_now(entity, Team(2))?;
        assert_eq!(holds(&world) - before, 1, "a change of group");
        before = holds(&world);
        world.insert_all_now(entity, &mut ReflectedValues(&[(Team::DECL, &Team(3))]))?;
        assert_eq!(
            holds(&world) - before,
            1,
            "a change of group of several types"
        );
        let team = world
            .types()
            .key_of::<Team>()
            .ok_or(EcsError::UnknownType)?;
        let read = world.read_reflected(entity, team)?;
        assert_eq!(t3dd_reflect::value_as::<Team>(&*read), Some(&Team(3)));
        Ok(())
    }

    /// An observer that sees the applications, and asks nothing more: it counts the lists of
    /// moves it is given anyway, which should be none.
    struct Silent(std::sync::Arc<core::sync::atomic::AtomicU32>);

    impl crate::StructureObserver for Silent {
        fn applied(
            &mut self,
            _world: &mut World,
            _records: &[crate::StructureRecord],
            _from: &crate::AppliedFrom,
        ) {
        }

        fn moved(&mut self, _world: &World, _entities: &[EntityHandle]) {
            self.0.fetch_add(1, Ordering::Relaxed);
        }
    }

    /// An observer that does not ask for the entities that changed place is given none,
    /// whatever moves — additions, removals, changes of group, destructions that move the last
    /// row, at once and by the deferred writer —; and in a world without a tree, the keeper of
    /// the hierarchy, which every world holds, asks for none either: no entity is written
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 points 6 and 12).
    #[test]
    fn no_observer_asks_no_moves() -> Result<(), EcsError> {
        let mut world = move_world()?;
        let given = std::sync::Arc::new(core::sync::atomic::AtomicU32::new(0));
        world.add_structure_observer(Box::new(Silent(std::sync::Arc::clone(&given))));
        world.set_lanes(1)?;
        let writer = world.add_writer(crate::deferred::SystemId(t3dd_tasks::NodeRank(1)))?;
        let weight = world
            .types()
            .key_of::<Weight>()
            .ok_or(EcsError::UnknownType)?;
        let mut made = Vec::new();
        for at in 0..8_u16 {
            made.push(world.create_now(&mut ReflectedValues(&[
                (Spot::DECL, &Spot(f32::from(at))),
                (Team::DECL, &Team(at % 2)),
            ]))?);
        }
        for (&entity, at) in made.iter().zip(0_u16..) {
            world.insert_now(entity, Weight(u32::from(at)))?;
            world.insert_now(entity, Team(at % 3))?;
            if at % 2 == 0 {
                world.remove_now(entity, weight)?;
            }
        }
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| {
            for (&entity, at) in made.iter().zip(0_u16..) {
                deferred.insert(entity, Team(at % 4));
                deferred.insert(entity, Weight(7));
            }
            if let Some(&first) = made.first() {
                deferred.destroy(first);
            }
        })?;
        world.write_queued_now()?;
        if let Some(&second) = made.get(1) {
            world.destroy_now(second)?;
        }
        assert_eq!(given.load(Ordering::Relaxed), 0);
        // The keeper of the hierarchy asks only while its table holds a node: none here, so
        // no entity was ever written.
        assert_eq!(world.apply.moved.room(), 0);
        Ok(())
    }

    /// The budget of a creation batch follows the step and the fraction the world takes: a new
    /// rate moves it, and new rules of another share move it too.
    #[test]
    fn the_budget_of_a_batch_follows_the_step_taken() -> Result<(), EcsError> {
        let mut world = move_world()?;
        let rules = *world.rules();
        let fraction = rules.apply_batch_budget_fraction;
        let step = rules.facts.step_nanos;
        let budget_at = crate::registry::rules::fraction_of;
        assert_eq!(world.batch_budget, budget_at(step, fraction));
        // Another rate: the budget follows it.
        let half = step / 2;
        world.apply_step_facts(t3dd_base::NanoDuration(half), rules.facts.max_backlog_ticks)?;
        assert_eq!(world.batch_budget, budget_at(half, fraction));
        assert_ne!(world.batch_budget, budget_at(step, fraction));
        // Another share of the step, through the rules: the budget follows it.
        let mut wider = *world.rules();
        wider.apply_batch_budget_fraction = 0.5;
        world.apply_rules(&wider)?;
        assert_eq!(world.batch_budget, budget_at(half, 0.5));
        Ok(())
    }

    /// Handles of a batch dropped, met while a share reads the entities: they wait, whole, for the
    /// next call.
    #[test]
    fn handles_abandoned_wait_for_the_entities_read_elsewhere() -> Result<(), EcsError> {
        let mut world = move_world()?;
        let mut handles = [EntityHandle::DANGLING; 3];
        world.reserve_entities(&mut handles)?;
        world.cells.abandoned.give(handles.to_vec());
        let cells = Arc::clone(&world.cells);
        let reading = cells.entities()?;
        world.take_abandoned();
        drop(reading);
        assert_eq!(world.status()?.reserved, 3);
        world.take_abandoned();
        assert_eq!(world.status()?.reserved, 0);
        Ok(())
    }

    /// A step that lasts nothing is refused, given with the rate or with the rules: the world
    /// keeps its step and the budget of its batches.
    #[test]
    fn a_step_that_lasts_nothing_is_refused() -> Result<(), EcsError> {
        let mut world = move_world()?;
        let (rules, budget) = (*world.rules(), world.batch_budget);
        let refused = |outcome: Result<crate::RulesApplied, EcsError>| {
            matches!(outcome, Err(EcsError::RulesOutOfRange { value, .. })
                if value == crate::BoundValue::Whole(0))
        };
        assert!(refused(world.apply_step_facts(
            t3dd_base::NanoDuration(0),
            rules.facts.max_backlog_ticks
        )));
        let mut stopped = rules;
        stopped.facts.step_nanos = 0;
        assert!(refused(world.apply_rules(&stopped)));
        assert_eq!(*world.rules(), rules);
        assert_eq!(world.batch_budget, budget);
        Ok(())
    }

    /// An observer that, at each destruction told, destroys the next entity of its list, and
    /// trims the world when it is told to.
    struct DestroysNext {
        next: Vec<EntityHandle>,
        trims: bool,
    }

    impl StructureObserver for DestroysNext {
        fn applied(&mut self, world: &mut World, _: &[StructureRecord], _: &AppliedFrom) {
            if let Some(entity) = self.next.pop() {
                assert_eq!(world.destroy_now(entity), Ok(()));
            }
            if self.trims {
                let mut report = t3dd_alloc::TrimReport::new();
                let trimmed = world.trim(t3dd_alloc::TrimScope::Buffers, &mut report);
                assert_eq!(trimmed, Ok(()));
            }
        }
    }

    /// A world of `count` rows destroyed at once, of as many its observer destroys in its
    /// notices; the rows destroyed at once.
    fn destroying_world(count: usize, trims: bool) -> Result<(World, Vec<EntityHandle>), EcsError> {
        let mut world = move_world()?;
        let make = |world: &mut World| -> Result<Vec<_>, EcsError> {
            (0..count)
                .map(|_| world.create_now(&mut ReflectedValues(&[(Spot::DECL, &Spot(1.0))])))
                .collect()
        };
        // As many made and destroyed first: the list of the free indexes has its room.
        for entity in [make(&mut world)?, make(&mut world)?].concat() {
            world.destroy_now(entity)?;
        }
        let (own, next) = (make(&mut world)?, make(&mut world)?);
        world.add_structure_observer(Box::new(DestroysNext { next, trims }));
        Ok((world, own))
    }

    /// What an observer destroys in a notice is written in a list of its own, whose room is
    /// kept: past the first notice, nothing is allocated.
    #[test]
    fn an_observer_that_destroys_allocates_nothing_once_warm() -> Result<(), EcsError> {
        const WARM: usize = 2;
        let (mut world, own) = destroying_world(10, false)?;
        // The log has its room: what is counted is the lists of the notices.
        world.reserve_log(1000)?;
        for entity in &own[..WARM] {
            world.destroy_now(*entity)?;
        }
        let allocated = t3dd_base::test_support::allocations_of!(|| {
            for entity in &own[WARM..] {
                assert_eq!(world.destroy_now(*entity), Ok(()));
            }
        });
        assert_eq!(allocated, 0);
        assert_eq!(world.status()?.entities, 0);
        Ok(())
    }

    /// A trim an observer asks for in a notice gives back the list it is reading too.
    #[test]
    fn a_trim_in_a_notice_keeps_no_list() -> Result<(), EcsError> {
        let (mut world, own) = destroying_world(1, true)?;
        world.destroy_now(*own.first().ok_or(EcsError::Stale)?)?;
        assert_eq!(world.records.capacity(), 0);
        assert_eq!(world.nested_records.capacity(), 0);
        Ok(())
    }

    /// An observer that panics at its first notice, then counts those it receives.
    struct PanicsOnce(Option<Arc<AtomicU32>>, Arc<AtomicU32>);

    impl StructureObserver for PanicsOnce {
        fn applied(&mut self, _: &mut World, _: &[StructureRecord], _: &AppliedFrom) {
            let first = self.0.take();
            assert!(first.is_none(), "an observer of the test panics");
            self.1.fetch_add(1, Ordering::AcqRel);
        }
    }

    /// An observer that panics stops one notice: the world keeps its observers, told the next.
    #[test]
    fn an_observer_that_panics_stays_registered() -> Result<(), EcsError> {
        let mut world = move_world()?;
        let count = Arc::new(AtomicU32::new(0));
        world.add_structure_observer(Box::new(PanicsOnce(
            Some(Arc::clone(&count)),
            Arc::clone(&count),
        )));
        let caught = catch_unwind(AssertUnwindSafe(|| {
            world.create_now(&mut ReflectedValues(&[]))
        }));
        assert!(caught.is_err(), "the panic reaches the caller");
        world.create_now(&mut ReflectedValues(&[]))?;
        assert_eq!(count.load(Ordering::Acquire), 1);
        Ok(())
    }

    /// The trim of node S5 after any run of the nodes of the step `trim`, drawn: one node or
    /// another, some twice, some never, the reserve changed, rows made and destroyed, in any
    /// order. The model is a twin of the world that plays the same changes and no node, trimmed
    /// by a walk of every store: the world never holds more than it after S5, so no chunk is kept
    /// (it may hold less: a node gave back what a reserve raised since would have kept).
    /// And S5 walks no store again once every node ended its own with nothing changed since.
    #[test]
    fn the_trim_after_the_nodes_keeps_no_chunk_whatever_came_before() -> Result<(), EcsError> {
        // Fixed (structure): the rounds drawn, and the most operations of each.
        const ROUNDS: usize = 300;
        const OPERATIONS: u64 = 8;
        // Rows of two chunks and more, so that a reserve of one leaves some to give back.
        const ROWS: u64 = 12_000;
        let mut seed = 7;
        let mut draw = |most: u64| t3dd_base::mix::next(&mut seed) % most;
        let set_reserve = |world: &mut World, reserve: u32| {
            let mut rules = *world.rules();
            rules.facts.returns_to_system = true;
            rules.chunk_spare_per_column = reserve;
            world.apply_rules(&rules).map(drop)
        };
        let (mut world, mut twin) = (move_world()?, move_world()?);
        let mut alive: Vec<(EntityHandle, EntityHandle)> = Vec::new();
        let walks = |world: &World| world.cells.stores.trim_walks.load(Ordering::Relaxed);
        let (mut left, mut given) = (0_u32, 0_u64);
        for world in [&mut world, &mut twin] {
            set_reserve(world, 0)?;
        }
        for round in 0..ROUNDS {
            for _ in 0..draw(OPERATIONS) {
                let keep = world.rules().chunk_spare_per_column;
                let keys: Vec<_> = world
                    .types()
                    .keys()
                    .filter(|&key| world.cells.stores.has_store(key))
                    .collect();
                match draw(6) {
                    0 => {
                        for _ in 0..draw(ROWS) {
                            let make = |world: &mut World| {
                                world.create_now(&mut ReflectedValues(&[(Spot::DECL, &Spot(1.0))]))
                            };
                            alive.push((make(&mut world)?, make(&mut twin)?));
                        }
                    }
                    1 => {
                        for (here, there) in alive.drain(..) {
                            world.destroy_now(here)?;
                            twin.destroy_now(there)?;
                        }
                    }
                    2 => {
                        let reserve = u32::from(draw(2) == 0);
                        set_reserve(&mut world, reserve)?;
                        set_reserve(&mut twin, reserve)?;
                    }
                    3 => {
                        // One node alone, as a lot cut or played again runs it.
                        let key = keys[usize::try_from(draw(64)).unwrap_or(0) % keys.len()];
                        if world.cells.stores.spare_or_ended(key, keep)? {
                            world.cells.stores.trim_store(key, keep)?;
                        }
                    }
                    _ => {
                        for key in keys {
                            if world.cells.stores.spare_or_ended(key, keep)? {
                                world.cells.stores.trim_store(key, keep)?;
                            }
                        }
                    }
                }
            }
            let before = walks(&world);
            let mut report = t3dd_alloc::TrimReport::new();
            world.trim_after_store_nodes(
                t3dd_alloc::TrimScope::Pools,
                &mut report,
                &mut crate::RoomToFree::default(),
            )?;
            left += u32::from(walks(&world) == before);
            let mut walked = t3dd_alloc::TrimReport::new();
            twin.trim(t3dd_alloc::TrimScope::Pools, &mut walked)?;
            given += walked.total_bytes();
            let held = [&world, &twin].map(|world| world.cells.stores.resident_bytes());
            assert!(
                held[0] <= held[1],
                "chunks kept after the round {round}: {held:?}"
            );
        }
        assert!(given > 0, "a walk gave chunks back at least once");
        assert!(left > 0, "S5 left the columns to the nodes at least once");
        Ok(())
    }

    /// A node bound before the types took new keys, and kept, is forgotten by the world: a
    /// step abandoned after tells it nothing (what it gives back is of the old keys), and it
    /// cannot be bound again (`ecs.types_changed`).
    #[test]
    fn a_rekey_forgets_the_nodes_bound_before() -> Result<(), EcsError> {
        let mut world = move_world()?;
        let rewind = Arc::new(NodeRewind::new(None, Box::new([])));
        world.cells.run_versions.register(&rewind)?;
        world.rekey(&crate::test_support::types_of(&[&MOVE_TYPES])?)?;
        let step = crate::change::VersionRange::after(world.version(), 1);
        let start = step.start.0;
        world.open_step(step, next_test_time(&world))?;
        world.abandon_step();
        assert!(!rewind.abandoned(Some(start)));
        Ok(())
    }

    /// An application begun waits for its end before new keys: refused `DeferredPending`
    /// while its plan waits for its node "entities and log", whatever the lanes hold. The
    /// record planned leaves nothing in the lanes nor in the stores: the destruction of an
    /// entity already gone (a point with nothing recorded has no plan, and begins nothing).
    #[test]
    fn a_rekey_waits_for_an_application_begun() -> Result<(), EcsError> {
        let mut world = move_world()?;
        let types = crate::test_support::types_of(&[&MOVE_TYPES])?;
        world.set_lanes(1)?;
        let writer = world.add_writer(crate::deferred::SystemId(t3dd_tasks::NodeRank(1)))?;
        let gone = world.create_now(&mut ReflectedValues(&[(Spot::DECL, &Spot(1.0))]))?;
        world.destroy_now(gone)?;
        world.begin_writes(writer, 1)?;
        world.write_deferred(writer, 0, 0, &mut |deferred| deferred.destroy(gone))?;
        world.plan_application()?;
        assert!(!world.cells.deferred.pending());
        assert_eq!(
            world.rekey(&types).err(),
            Some(EcsError::RekeyRefused {
                ty: None,
                reason: RekeyRefusal::DeferredPending,
            })
        );
        world.end_application(crate::deferred::plan::Ending::Boundary)?;
        world.rekey(&types)?;
        Ok(())
    }

    /// A link that destroys its source with its target.
    #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "fall.hold")]
    struct Hold;

    impl Component for Hold {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Hold>().with_relation(
            RelationDecl::unordered(RelationTargets::Many, OnTargetDestroyed::DestroySource),
        );
    }

    /// A link that is only removed with its target, whose store stays empty here.
    #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "fall.tie")]
    struct Tie;

    impl Component for Tie {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Tie>().with_relation(
            RelationDecl::unordered(RelationTargets::Many, OnTargetDestroyed::Remove),
        );
    }

    /// A keyed type, whose store stays empty unless a test fills it.
    #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "fall.memo")]
    struct Memo(u32);

    impl Component for Memo {
        const DECL: &'static ComponentDecl =
            &ComponentDecl::of_cloneable::<Memo>().with_storage(Storage::Keyed);
    }

    static FALL_TYPES: ComponentSet = ComponentSet {
        module: "fall",
        components: &[Hold::DECL, Tie::DECL, Memo::DECL],
    };

    /// A cascade of `count` entities, each the source of a link of holding to the one before:
    /// the first, destroyed, takes all the others with it.
    fn chain(world: &mut World, count: u32) -> Result<Vec<EntityHandle>, EcsError> {
        let hold = world
            .types()
            .key_of::<Hold>()
            .ok_or(EcsError::UnknownType)?;
        let mut chain: Vec<EntityHandle> = Vec::new();
        for _ in 0..count {
            let entity = world.create_now(&mut ReflectedValues(&[(Spot::DECL, &Spot(1.0))]))?;
            if let Some(&target) = chain.last() {
                world.relate_now(hold, entity, target, &Hold)?;
            }
            chain.push(entity);
        }
        Ok(chain)
    }

    /// A destruction asks about the entities of its cascade only the stores that hold
    /// something when it starts: never an empty keyed store or store of links, however many
    /// types the world has.
    #[test]
    fn a_cascade_never_asks_an_empty_store() -> Result<(), EcsError> {
        let count = 12_u32;
        for filled in [false, true] {
            let mut world = world_of_sets(&[&MOVE_TYPES, &FALL_TYPES])?;
            let cascade = chain(&mut world, count)?;
            // An entity out of the cascade: the memos hold something only on it.
            let besides = world.create_now(&mut ReflectedValues(&[(Spot::DECL, &Spot(2.0))]))?;
            if filled {
                world.insert_now(besides, Memo(1))?;
            }
            crate::thread_counts::take(&super::destroy_counts::STORES_ASKED);
            if let Some(&root) = cascade.first() {
                world.destroy_now(root)?;
            }
            // The links of holding, asked twice about each entity (as a source, as a
            // target); the memos once, when they hold something; the ties never.
            let asked = if filled { 3 } else { 2 } * u64::from(count);
            assert_eq!(
                crate::thread_counts::take(&super::destroy_counts::STORES_ASKED),
                asked,
                "filled {filled}"
            );
            for &entity in &cascade {
                assert!(world.cells.entities()?.locate(entity).is_err());
            }
            assert!(world.cells.entities()?.locate(besides).is_ok());
        }
        Ok(())
    }

    /// A second link that destroys its source with its target.
    #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "bind.clasp")]
    struct Clasp;

    impl Component for Clasp {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Clasp>().with_relation(
            RelationDecl::unordered(RelationTargets::Many, OnTargetDestroyed::DestroySource),
        );
    }

    /// A second link that is only removed with its target.
    #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "bind.strap")]
    struct Strap;

    impl Component for Strap {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Strap>().with_relation(
            RelationDecl::unordered(RelationTargets::Many, OnTargetDestroyed::Remove),
        );
    }

    /// A second keyed type.
    #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "bind.mark")]
    struct Mark(u32);

    impl Component for Mark {
        const DECL: &'static ComponentDecl =
            &ComponentDecl::of_cloneable::<Mark>().with_storage(Storage::Keyed);
    }

    static BIND_TYPES: ComponentSet = ComponentSet {
        module: "bind",
        components: &[Clasp::DECL, Strap::DECL, Mark::DECL],
    };

    /// A chain of `count` entities (`chain`), each also tied to the one before and holding a
    /// memo; with `bound`, each also clasped and strapped to the one before and holding a mark.
    /// The first, destroyed, takes all the others with it.
    fn knot(world: &mut World, count: u32, bound: bool) -> Result<EntityHandle, EcsError> {
        let types = world.types().clone();
        let key = |decl| types.key_of_decl(decl).ok_or(EcsError::UnknownType);
        let chain = chain(world, count)?;
        let tie = key(Tie::DECL)?;
        for (at, &entity) in chain.iter().enumerate() {
            world.insert_now(entity, Memo(1))?;
            if bound {
                world.insert_now(entity, Mark(1))?;
            }
            let Some(&target) = at.checked_sub(1).and_then(|before| chain.get(before)) else {
                continue;
            };
            world.relate_now(tie, entity, target, &Tie)?;
            if bound {
                world.relate_now(key(Clasp::DECL)?, entity, target, &Clasp)?;
                world.relate_now(key(Strap::DECL)?, entity, target, &Strap)?;
            }
        }
        chain.first().copied().ok_or(EcsError::NoSuchRow)
    }

    /// A cascade is found by the links that destroy their source alone, their rule judged once
    /// for the destruction: a link that is only removed with its target, though its store
    /// holds something, is never asked about an entity to find the cascade.
    #[test]
    fn a_cascade_is_found_by_the_links_that_destroy_alone() -> Result<(), EcsError> {
        let mut world = world_of_sets(&[&MOVE_TYPES, &FALL_TYPES])?;
        let count = 8_u32;
        let root = knot(&mut world, count, false)?;
        crate::thread_counts::take(&super::destroy_counts::CASCADE_LINKS_ASKED);
        world.destroy_now(root)?;
        // The links of holding, asked once about each entity of the cascade; the ties never.
        assert_eq!(
            crate::thread_counts::take(&super::destroy_counts::CASCADE_LINKS_ASKED),
            u64::from(count)
        );
        assert!(world.cells.entities()?.locate(root).is_err());
        Ok(())
    }

    /// The lists a destruction fills are made again for the types of link and the keyed types
    /// of new keys: the first destruction after a rekey that adds such types, with something
    /// in each of their stores, allocates nothing.
    #[test]
    fn a_destruction_after_a_rekey_that_adds_types_allocates_nothing() -> Result<(), EcsError> {
        let mut world = world_of_sets(&[&MOVE_TYPES, &FALL_TYPES])?;
        // Every other list of a destruction given its room, by a larger knot.
        let root = knot(&mut world, 16, false)?;
        world.destroy_now(root)?;
        world.rekey(&crate::test_support::types_of(&[
            &MOVE_TYPES,
            &FALL_TYPES,
            &BIND_TYPES,
        ])?)?;
        let root = knot(&mut world, 4, true)?;
        // The log keeps the removals of the first destruction out of a step: room for those of
        // the second, as a loader makes it before a batch of destructions.
        world.reserve_log(64)?;
        let mut outcome = Ok(());
        let counted =
            t3dd_base::test_support::allocations_of!(|| outcome = world.destroy_now(root));
        outcome?;
        assert_eq!(counted, 0);
        assert!(world.cells.entities()?.locate(root).is_err());
        Ok(())
    }

    /// The one aid of the binding of a node that takes a share refuses the types of another
    /// freeze before any share is taken (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 35 point 2): a node
    /// bound by it alone, without the guard of a preparation of systems, never reads the
    /// stores of other keys.
    #[test]
    fn a_node_bound_by_for_node_refuses_other_types() -> Result<(), EcsError> {
        let mut world = move_world()?;
        let old = world.types().stamp();
        world.rekey(&crate::test_support::types_of(&[&MOVE_TYPES])?)?;
        let mut binding = world.storage_binding()?;
        let refused = super::StorageBinding::for_node(&mut binding, world.id(), old)
            .map(|_| ())
            .err()
            .map(|error| error.code);
        assert_eq!(refused, Some(crate::codes::TYPES_CHANGED));
        assert_eq!(world.status()?.storage_shares, 0);
        let stamp = world.types().stamp();
        let share = super::StorageBinding::for_node(&mut binding, world.id(), stamp)
            .map(super::StorageBinding::share)
            .map_err(|_| EcsError::TypesChanged)?;
        assert_eq!(world.status()?.storage_shares, 1);
        drop(share);
        Ok(())
    }
}
