//! The errors of the world and their stable codes, in the domain `ecs` that owns them (and
//! `component.module_absent`, the code the commands of the domain `component` give a type
//! whose module is absent).

use core::fmt;

use atomic_refcell::{AtomicRef, AtomicRefCell, AtomicRefMut};
use t3dd_base::{ErrorCode, HasErrorCode, ModuleName, NameKey, TickIndex};
use t3dd_reflect::ReflectError;
use t3dd_tasks::TaskFault;

use crate::deferred::AuthorityCheck;
use crate::entity::EntityHandle;
use crate::identity::CellKey;
use crate::registry::frozen::UI_MODULE;

/// What `ecs.family_on_exclusive` says: the text the derivation says too.
const FAMILY_ON_EXCLUSIVE: &str = t3dd_ecs_macros::refusal_text!(family_on_exclusive);

/// The codes of the world: a closed list, and `ALL` holds it.
pub mod codes {
    use t3dd_base::ErrorCode;

    t3dd_base::error_codes! {
        /// A handle whose entity was destroyed, or that never named one
        /// (`EntityHandle::DANGLING`): never another entity. The same for a reader of events
        /// and a writer of deferred changes retired with their node, when the graph was
        /// prepared again without it: never another's.
        pub STALE = "ecs.stale";
        /// A handle reserved in advance whose entity is not created yet.
        pub RESERVED = "ecs.reserved";
        /// A share of the storage asked inside a step: shares are taken when a graph is
        /// bound, in the service batch, out of a step.
        pub SHARE_IN_STEP = "ecs.share_in_step";
        /// A step opened while a binding of the storage still lives.
        pub BINDING_OPEN = "ecs.binding_open";
        /// The entity does not have the component.
        pub NO_COMPONENT = "ecs.no_component";
        /// No type of this world has this stable name or alias, nor this key.
        pub UNKNOWN_TYPE = "ecs.unknown_type";
        /// The type is not the one the store holds: a typed access with another type.
        pub WRONG_TYPE = "ecs.wrong_type";
        /// The stable name names a module absent from this build or this world.
        pub MODULE_ABSENT = "component.module_absent";
        /// A stable identity already held by another entity of the world: refused, never
        /// overwritten.
        pub IDENTITY_TAKEN = "ecs.identity_taken";
        /// A copy of rows of a type that is not `Clone`.
        pub NOT_COPYABLE = "ecs.not_copyable";
        /// The table of entities holds `ecs.entity.max` entities, or a count passed a format.
        pub FULL = "ecs.full";
        /// A cell of the world is borrowed elsewhere: a defect of ordering, never a race,
        /// and never a wait.
        pub BUSY = "ecs.busy";
        /// A type is declared twice: one stable name by two modules, or one type under two
        /// stable names.
        pub DUPLICATE_TYPE = "ecs.duplicate_type";
        /// A declaration of a type that the registry refuses: its stable name outside its
        /// module, a combination of storage and flags that cannot hold.
        pub DECLARATION_REFUSED = "ecs.declaration_refused";
        /// More types than a key of 16 bits numbers.
        pub TOO_MANY_TYPES = "ecs.too_many_types";
        /// A level or a coordinate outside the bits of the key of a cell.
        pub CELL_KEY_OUT_OF_RANGE = "ecs.cell_key_out_of_range";
        /// The type is not a switch (`toggle`).
        pub NOT_TOGGLE = "ecs.not_toggle";
        /// The type is not a link between entities (`relation`).
        pub NOT_RELATION = "ecs.not_relation";
        /// A row that a column or an archetype does not have.
        pub NO_SUCH_ROW = "ecs.no_such_row";
        /// A parent refused to an entity: not live, the entity itself, one of its descendants,
        /// or a tree too deep (`ParentRefusal`); nothing changed.
        pub PARENT_REFUSED = "ecs.parent_refused";
        /// The same type of component given twice for one entity.
        pub DUPLICATE_COMPONENT = "ecs.duplicate_component";
        /// A number of archetype that this world does not have.
        pub UNKNOWN_ARCHETYPE = "ecs.unknown_archetype";
        /// A memory account of the world that could not be opened: the table of accounts of
        /// the process is full.
        pub NO_MEMORY_ACCOUNT = "ecs.no_memory_account";
        /// A column, a keyed store or a store of links that passes the rows its addresses
        /// number.
        pub COLUMN_FULL = "ecs.column_full";
        /// A step opened, or the types its nodes write declared, while a step is open: the
        /// step's write summary (`written_in`) or `abandon_step` closes a step first.
        pub STEP_OPEN = "ecs.step_open";
        /// A version out of the step open (or past the version of the boundary out of a
        /// step), a step that does not start after the boundary or holds no version, a node
        /// entered out of a step, or a run that compares with a version after its own: the
        /// versions of a world never go back.
        pub VERSION_OUT_OF_STEP = "ecs.version_out_of_step";
        /// A query the world cannot run: a type outside the archetypes, without a column, or
        /// read and written at once; a filter over too many types.
        pub QUERY_REFUSED = "ecs.query_refused";
        /// A node of the world bound with a value that is not the binding of its world, or a
        /// graph built for another mode of authority than the world's, prepared for it or
        /// bound to it (`AuthorityMismatch`, which names both): the graph is refused.
        pub BIND_WRONG_VALUE = "ecs.bind_wrong_value";
        /// An exclusive node of the world run with an owned input that is not a world.
        pub NODE_INPUT_NOT_WORLD = "ecs.node_input_not_world";
        /// An exclusive node of the world run on another world than the one its graph was
        /// compiled for.
        pub RUN_WRONG_WORLD = "ecs.run_wrong_world";
        /// A node of a store of the world run without the share its binding gives.
        pub NODE_NOT_BOUND = "ecs.node_not_bound";
        /// A task of a system refused a borrow at run time, without waiting: a store or a chunk
        /// held elsewhere, which only a defect of declaration makes. In the domain of the
        /// tasks, which the user sees refused; declared here, by the checks of access that
        /// make it (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/011-api-publique.md precision 24 point 7).
        pub ACCESS_CONFLICT = "task.access_conflict";
        /// Two accesses of one system that contradict each other (a type written by one
        /// parameter and read or written by another): refused when the system is built.
        pub ACCESS_CONTRADICTION = "ecs.access_contradiction";
        /// An exclusive system declared in a family of systems with a cadence and a budget:
        /// an exclusive node is a barrier, never cut by a quota. Refused when it is built.
        pub FAMILY_ON_EXCLUSIVE = "ecs.family_on_exclusive";
        /// A system `predicted` that reads a type `cosmetic` or filters on one (`With<T>`,
        /// `Without<T>`), or reads an event a system `cosmetic` emits or a resource it writes:
        /// what is replayed never reads what is local to each machine. Refused when the system
        /// is built, and when its graph is compiled and prepared.
        pub COSMETIC_READ_BY_PREDICTED = "ecs.cosmetic_read_by_predicted";
        /// A system `cosmetic` that writes, touches or destroys with a type that is not
        /// `cosmetic` (whether it takes the deferred writer or not), or writes a resource
        /// `predicted`, or takes the deferred writer without `touches(…)` and
        /// `destroys_with(…)` of types `cosmetic`. Refused when it is built; a type of
        /// `touches(…)` or `destroys_with(…)` by the derivation too.
        pub COSMETIC_WRITE_REFUSED = "ecs.cosmetic_write_refused";
        /// A system `derived` that writes, touches or destroys with a type that is not of the
        /// role `derived` (whether it takes the deferred writer or not), or takes the deferred
        /// writer without `touches(…)` and `destroys_with(…)` of types `derived`. Refused when
        /// it is built; a type of `touches(…)` or `destroys_with(…)` by the derivation too.
        pub DERIVED_WRITE_REFUSED = "ecs.derived_write_refused";
        /// A system that simulates and reads or writes a resource of the session, which only the
        /// world of the main track holds. Refused when the graph of an authority is compiled: the
        /// pair does not form.
        pub SESSION_RESOURCE_IN_SIMULATION = "ecs.session_resource_in_simulation";
        /// A type of the module of the interface declared `predicted`: the interface lives out
        /// of the photo of the world. Refused by the derivation, and at the freeze for a
        /// declaration written by hand.
        pub UI_TYPE_PREDICTED = "ecs.ui_type_predicted";
        /// The rules a world is made with, or that it is given while it runs
        /// (`World::apply_rules`), hold a value out of the range its setting declares, a real
        /// that is not a number, or a least count of rows of a chunk above the most; or a
        /// reader of the structure log asks for a window past the bound of
        /// `ecs.log.retained_ticks`: refused with the setting, the value received and the
        /// range, never brought back within it; the world is left as it was.
        pub RULES_OUT_OF_RANGE = "ecs.rules_out_of_range";
        /// A system compiled in passes (`#[system(passes = "…")]`) that cannot be: exclusive,
        /// a member of a family, a key of setting that breaks the grammar, refused when it is
        /// built; or a setting the index does not hold, or that is not an integer with bounds,
        /// refused when its graph is compiled (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 27 point 22 (b)).
        pub PASSES_REFUSED = "ecs.passes_refused";
        /// The types of a world not given new keys (`World::rekey`), nothing changed: a step
        /// open, a binding or a share of the storage that lives, a deferred change that waits, a
        /// type of another shape or declared otherwise in the new types, or a type the new types
        /// forget that the world still holds (`RekeyRefusal`).
        pub REKEY_REFUSED = "ecs.rekey_refused";
        /// A graph, a node or a query built for the types of another freeze than the world's,
        /// such as its types before they were given new keys (`World::rekey`), prepared for it,
        /// bound to it or run on it: build it again from the types of the world.
        pub TYPES_CHANGED = "ecs.types_changed";
        /// A reader of events added by hand under a name a reader added by hand of the same
        /// type already holds: the name is what finds the reader again after new keys
        /// (`World::event_reader`), so it is held once per type.
        pub EVENT_READER_NAME_TAKEN = "ecs.event_reader_name_taken";
        /// The world is the one a running pair of tracks holds as its reference: a passage of
        /// entities, a reload of the types or a restore of a photo would change what the other
        /// machine compares with. In the domain `world`: the refusal says the state of a world,
        /// read by commands of several domains (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md precision 75 point 16).
        pub PAIR_RUNNING = "world.pair_running";
        /// A step to go back to older than the floor of the window the world keeps: the oldest
        /// step it can still reach is said; a full state is asked for instead.
        pub ROLLBACK_TOO_OLD = "ecs.rollback_too_old";
        /// A step to go back to older than a batch of a service the world applied since (a
        /// load of the scene): the world never goes back past it; the step of the batch and the
        /// service are said.
        pub ROLLBACK_BEFORE_LOAD = "ecs.rollback_before_load";
        /// A going back asked of a world that keeps no window: it captures nothing.
        pub ROLLBACK_OFF = "ecs.rollback_off";
        /// A going back past the entry of the content of a cell that its service can no longer
        /// give again, the same (`EcsError::RollbackCellUnavailable`): the steps played again
        /// would lack it.
        pub ROLLBACK_CELL_UNAVAILABLE = "ecs.rollback_cell_unavailable";
        /// The window of the going back opened while a sink of removed rows of a host is
        /// plugged on a store: the graveyard would take its place; unplug it first.
        pub ROLLBACK_SINK_TAKEN = "ecs.rollback_sink_taken";
        /// A sink of removed rows plugged or unplugged while the window of the going back is
        /// open: the graveyard holds every store; close the window first.
        pub ROLLBACK_SINK_WINDOW_OPEN = "ecs.rollback_sink_window_open";
        /// A node of the photo run for another scope of the going back than the one it was
        /// built for: it would read the switch `Predicted` without having said it.
        pub ROLLBACK_SCOPE_CHANGED = "ecs.rollback_scope_changed";
        /// Two different systems of one stable name in a graph: what a system says it reaches,
        /// its refusals and `system.list` go by the name. The passes of one system are one.
        pub SYSTEM_NAME_TAKEN = "ecs.system_name_taken";
        /// A batch of the world applied by an exclusive system that does not name one of its
        /// types in `touches(…)`, in a world whose authority is elsewhere or in the scope `all`
        /// of the going back: refused whole, counted in `authority_refused`.
        pub BATCH_OUTSIDE_TOUCHES = "ecs.batch_outside_touches";
        /// A graph of a world whose going back follows every entity (the scope `all`) that breaks
        /// its rule: a system not `predicted` writes what is `predicted`, a system `predicted`
        /// writes what is not, or one of them changes the structure without saying what it
        /// touches. The scope is not opened, or the graph not prepared.
        pub ROLLBACK_SCOPE_REFUSED = "ecs.rollback_scope_refused";
        /// A warning, never a refusal: the rows left empty in the last chunks of the
        /// archetypes passed `ecs.archetype.warn_tail_fraction` of the chunks that hold rows and
        /// reached `ecs.archetype.warn_tail_min_bytes`, said once each time they pass upward, in
        /// one line: the bytes left empty, the bytes of the chunks used, the share and the
        /// floor; `world.archetype.list` gives each archetype.
        pub ARCHETYPE_TAIL_FRAGMENTED = "ecs.archetype_tail_fragmented";
    }

    /// The codes the world says in its journal without refusing anything: the end of `ALL`,
    /// after the codes of its errors.
    pub static WARNED: &[&ErrorCode] = &[&ARCHETYPE_TAIL_FRAGMENTED];
}

/// Why a graph breaks the rule of the scope `all`: the system and the type in cause.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum RollbackScopeRefusal {
    /// A system not `predicted` writes, creates, adds or removes a type `predicted`, or writes a
    /// resource `predicted`: what it writes would not be played again after a going back.
    UnpredictedWriter {
        /// The stable name of the system.
        system: &'static str,
        /// The stable name of the type.
        ty: &'static str,
    },
    /// A system not `predicted` changes the structure without saying what it touches
    /// (`touches(…)`): it may create or remove a type `predicted`.
    UnpredictedStructureUnsaid {
        /// The stable name of the system.
        system: &'static str,
    },
    /// A system `predicted` writes, creates, adds or removes a type that is not `predicted`:
    /// what it writes would not be given back by a going back.
    PredictedWritesOther {
        /// The stable name of the system.
        system: &'static str,
        /// The stable name of the type or of the resource.
        ty: &'static str,
    },
    /// A system `predicted` changes the structure without saying what it touches.
    PredictedStructureUnsaid {
        /// The stable name of the system.
        system: &'static str,
    },
}

impl fmt::Display for RollbackScopeRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::UnpredictedWriter { system, ty } => write!(
                f,
                "the system `{system}`, not `predicted`, writes `{ty}`, which is: declare the system `predicted`"
            ),
            Self::PredictedWritesOther { system, ty } => write!(
                f,
                "the system `{system}`, `predicted`, writes `{ty}`, which is not: declare the type `predicted`"
            ),
            Self::UnpredictedStructureUnsaid { system }
            | Self::PredictedStructureUnsaid { system } => write!(
                f,
                "the system `{system}` changes the structure of the world without saying what it touches: declare `touches(...)`"
            ),
        }
    }
}

/// Which part of a key of a cell is out of its bits.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum CellKeyPart {
    /// The level of nesting.
    Level,
    /// The coordinate along x.
    X,
    /// The coordinate along y.
    Y,
    /// The coordinate along z.
    Z,
}

impl CellKeyPart {
    /// The name of the part, in messages.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Level => "level",
            Self::X => "x",
            Self::Y => "y",
            Self::Z => "z",
        }
    }
}

/// Why a parent is refused to an entity (`World::set_parent_now`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ParentRefusal {
    /// The parent is not a live entity.
    NotLive,
    /// The parent is the entity itself.
    Itself,
    /// The parent is one of the descendants of the entity: a cycle.
    Descendant,
    /// The tree would be deeper than a depth can say.
    TooDeep,
}

impl ParentRefusal {
    /// The reason, in messages.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::NotLive => "the parent is not live",
            Self::Itself => "the parent is the entity itself",
            Self::Descendant => "the parent is one of the descendants of the entity",
            Self::TooDeep => "the tree would be deeper than a depth can say",
        }
    }
}

/// Why the types of a world are not given new keys (`World::rekey`): the world is left as it
/// was.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum RekeyRefusal {
    /// Shares of the storage live: a graph of the world is still bound, or its nodes kept.
    SharesAlive {
        /// The shares that live.
        shares: u32,
    },
    /// Deferred changes or commands wait for an application, or a plan of application is
    /// begun.
    DeferredPending,
    /// The type has another shape, another version or another type of value in the new types:
    /// its rows cannot keep their columns.
    LayoutChanged,
    /// The type is declared otherwise in the new types: its storage, its marks, its switch,
    /// its role, its classes, its group key, its link, the record of its replacements or its
    /// companion.
    DeclarationChanged,
    /// The type is absent from the new types, and the world still holds it: an archetype, even
    /// empty, a keyed store or a store of links that holds values, a resource placed, or a queue
    /// of events that holds events.
    TypeGone,
    /// The world changed since the new keys were prepared (`World::prepare_rekey`): its version
    /// moved, the freeze of its types changed, an archetype was made, or a rule the tables of
    /// the new keys are made with (`TableRules`: the size of a chunk and what its rule reads,
    /// the page, the retention of the events) changed, in force or given; the tables prepared no
    /// longer match it.
    ChangedSincePrepared,
    /// The new keys were prepared for another world: their tables are of that world.
    PreparedForAnotherWorld,
    /// The window of the going back is open: its photos, its graveyard and its records hold
    /// the keys of the types now.
    RollbackWindowOpen,
}

impl RekeyRefusal {
    /// Why, in messages, the one text of it: after the count of the shares for `SharesAlive`,
    /// after the type for the refusals of a type.
    pub(crate) const fn cause(self) -> &'static str {
        match self {
            Self::SharesAlive { .. } => "shares of its storage live",
            Self::DeferredPending => {
                "deferred changes or commands wait, or an application is begun"
            }
            Self::LayoutChanged => "has another shape, version or type of value in the new types",
            Self::DeclarationChanged => "is declared otherwise in the new types",
            Self::TypeGone => "is absent from the new types and the world still holds it",
            Self::ChangedSincePrepared => "the world changed since the new keys were prepared",
            Self::PreparedForAnotherWorld => "the new keys were prepared for another world",
            Self::RollbackWindowOpen => {
                "the window of the going back is open, its photos held by the keys of now"
            }
        }
    }

    /// What to do, in messages.
    pub(crate) const fn remedy(self) -> &'static str {
        match self {
            Self::SharesAlive { .. } => {
                "let go of the graphs bound to the world and of their nodes first"
            }
            Self::DeferredPending => {
                "apply what waits first (`write_queued_now`, or the boundary of the next step)"
            }
            Self::LayoutChanged => {
                "a type whose shape changed is carried by the migration of the scene, never by new keys"
            }
            Self::DeclarationChanged => {
                "declare it as it was, or carry the world by the migration of the scene"
            }
            Self::TypeGone => {
                "declare it again, or take it out of the world (its entities, its values, its resource, its events) first"
            }
            Self::ChangedSincePrepared => {
                "prepare the new keys again (`World::prepare_rekey`) at the boundary that applies them"
            }
            Self::PreparedForAnotherWorld => {
                "prepare the new keys on the world that applies them (`World::prepare_rekey`)"
            }
            Self::RollbackWindowOpen => {
                "close the window first (set `ecs.rollback.window_ticks` to 0, then `World::set_rollback_scope`), reload, then open it again"
            }
        }
    }
}

/// A value in a refusal of a range: the value received or a bound of the range, as it is, never
/// rounded. A real compared by its bits, so that a refusal stays comparable whole (`Eq`), a value
/// received that is not a number included.
#[derive(Clone, Copy, Debug)]
pub enum BoundValue {
    /// A value of a whole setting.
    Whole(u64),
    /// A value of a real setting.
    Real(f64),
}

impl PartialEq for BoundValue {
    fn eq(&self, other: &Self) -> bool {
        match (self, other) {
            (Self::Whole(one), Self::Whole(two)) => one == two,
            (Self::Real(one), Self::Real(two)) => one.to_bits() == two.to_bits(),
            _ => false,
        }
    }
}

impl Eq for BoundValue {}

impl fmt::Display for BoundValue {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Whole(value) => value.fmt(f),
            Self::Real(value) => value.fmt(f),
        }
    }
}

/// What the world refuses. Small and `Copy`: it never allocates.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EcsError {
    /// `ecs.stale`.
    Stale,
    /// `ecs.reserved`.
    Reserved,
    /// `ecs.share_in_step`.
    ShareInStep,
    /// `ecs.binding_open`.
    BindingOpen,
    /// `ecs.no_component`.
    NoComponent,
    /// `ecs.unknown_type`.
    UnknownType,
    /// `ecs.wrong_type`.
    WrongType,
    /// `component.module_absent`: the module named by the prefix of the stable name.
    ModuleAbsent {
        /// The module, as the prefix of the name gives it.
        module: NameKey,
    },
    /// A refusal of the reflection, with its own code.
    Reflect(ReflectError),
    /// `ecs.identity_taken`: the entity that holds the identity.
    IdentityTaken {
        /// The entity that already holds it.
        existing: EntityHandle,
    },
    /// `ecs.not_copyable`.
    NotCopyable,
    /// `ecs.full`.
    Full,
    /// `ecs.busy`.
    Busy,
    /// `ecs.duplicate_type`: the name and the two modules that declare it.
    DuplicateType {
        /// The stable name declared twice.
        name: &'static str,
        /// The module that declared it first.
        first: &'static str,
        /// The module that declared it again.
        second: &'static str,
    },
    /// `ecs.duplicate_type`: one type declared under two stable names, each with the module
    /// that declares it.
    TypeUnderTwoNames {
        /// The stable name of the first declaration.
        first: &'static str,
        /// The module of the first declaration.
        first_module: &'static str,
        /// The stable name of the second declaration.
        second: &'static str,
        /// The module of the second declaration.
        second_module: &'static str,
    },
    /// `ecs.declaration_refused`: a declaration whose description carries the identity of
    /// another type, with the stable name of that description and the module that declares
    /// it.
    DescriptionOfAnotherType {
        /// The stable name the borrowed description gives: that of the other type, not of the
        /// type declared.
        name: &'static str,
        /// The module that makes the declaration.
        module: &'static str,
    },
    /// `ecs.declaration_refused`: the type and why.
    DeclarationRefused {
        /// The stable name of the type.
        ty: &'static str,
        /// Why, in a sentence.
        reason: &'static str,
    },
    /// A refusal of another crate, said through the world by what that crate builds or plans
    /// there (a parameter of a system, a node): the code of the crate that refuses, which the
    /// error gives as its own, and why, in a sentence that says what to change
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/011-api-publique.md precision 71).
    Refused {
        /// The code of the crate that refuses.
        code: ErrorCode,
        /// Why, in a sentence, with its remedy.
        reason: &'static str,
    },
    /// `ecs.too_many_types`: the module whose types pass the count.
    TooManyTypes {
        /// The module being declared when the count passed.
        module: &'static str,
    },
    /// `ecs.cell_key_out_of_range`: the part, its value and its bounds.
    CellKeyOutOfRange {
        /// The part out of its bits.
        part: CellKeyPart,
        /// The value given.
        value: i64,
        /// The least value the part holds.
        min: i64,
        /// The greatest value the part holds.
        max: i64,
    },
    /// `ecs.not_toggle`.
    NotToggle,
    /// `ecs.not_relation`.
    NotRelation,
    /// `ecs.no_such_row`.
    NoSuchRow,
    /// `ecs.no_such_row`: `DeferredWriter::at_row` called on the writer lent to a system, whose
    /// rows its query says (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 35 point 1 (e)).
    RowSaidBySystem,
    /// `ecs.parent_refused`: the parent refused, and why.
    ParentRefused(ParentRefusal),
    /// `ecs.duplicate_component`.
    DuplicateComponent,
    /// `ecs.unknown_archetype`.
    UnknownArchetype,
    /// `ecs.no_memory_account`.
    NoMemoryAccount,
    /// `ecs.column_full`.
    ColumnFull,
    /// `ecs.step_open`.
    StepOpen,
    /// `ecs.version_out_of_step`.
    VersionOutOfStep,
    /// `ecs.query_refused`: the type and why.
    QueryRefused {
        /// The stable name of the type, or empty for the query as a whole.
        ty: &'static str,
        /// Why, in a sentence.
        reason: &'static str,
    },
    /// `ecs.query_refused`: a query of more reads or writes than one mask of the types
    /// changed by a walk holds.
    QueryTooManyData {
        /// The most reads or writes of a query.
        most: usize,
    },
    /// `ecs.query_refused`: a filter of more types the query does not read than its stores
    /// beside those of the data hold.
    QueryTooManyFiltered {
        /// The most types a filter tests that the query does not read.
        most: usize,
    },
    /// `ecs.bind_wrong_value`.
    BindWrongValue,
    /// `ecs.node_input_not_world`.
    NodeInputNotWorld,
    /// `ecs.run_wrong_world`.
    RunWrongWorld,
    /// `ecs.node_not_bound`.
    NodeNotBound,
    /// `task.access_conflict`: a task of `system` refused a borrow of the type `other`
    /// (its stable name; who holds it is not known without a cost per borrow).
    AccessConflict {
        /// The stable name of the system.
        system: &'static str,
        /// The stable name of the type whose borrow was refused.
        other: &'static str,
    },
    /// `ecs.access_contradiction`: two parameters of `system` touch `ty`, one writing it.
    AccessContradiction {
        /// The stable name of the system.
        system: &'static str,
        /// The stable name of the type, or what the two parameters both take.
        ty: &'static str,
    },
    /// `ecs.family_on_exclusive`: the exclusive system declared in a family.
    FamilyOnExclusive {
        /// The stable name of the system.
        system: &'static str,
    },
    /// `ecs.cosmetic_read_by_predicted`: the system `predicted` and what it reads.
    CosmeticReadByPredicted {
        /// The stable name of the system `predicted`.
        system: &'static str,
        /// The stable name of the type `cosmetic` it reads or filters on.
        ty: &'static str,
    },
    /// `ecs.session_resource_in_simulation`: the system, the resource and the module that
    /// declares it.
    SessionResourceInSimulation {
        /// The stable name of the system.
        system: &'static str,
        /// The stable name of the resource.
        ty: &'static str,
        /// The module that declares the resource.
        module: &'static str,
    },
    /// `ecs.cosmetic_write_refused`: the system `cosmetic` and the type it writes, touches or
    /// destroys with.
    CosmeticWrite {
        /// The stable name of the system.
        system: &'static str,
        /// The stable name of the type, which is not `cosmetic`.
        ty: &'static str,
    },
    /// `ecs.bind_wrong_value`: a graph built for one mode of authority, prepared for or bound
    /// to a world of another (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md precision 24 point 41 (a)).
    AuthorityMismatch {
        /// The mode the systems of the graph were built for.
        graph: AuthorityCheck,
        /// The mode of the world; from `GraphSystems::add`, the mode the system added was built
        /// for.
        world: AuthorityCheck,
    },
    /// `ecs.cosmetic_read_by_predicted`: the system `predicted` and the event or the resource
    /// it reads, which a system `cosmetic` of its graph emits or writes.
    CosmeticSourceReadByPredicted {
        /// The stable name of the system `predicted`.
        system: &'static str,
        /// The stable name of the event or of the resource.
        ty: &'static str,
    },
    /// `ecs.cosmetic_write_refused`: the system `cosmetic` and the resource `predicted` it
    /// writes.
    CosmeticWritesPredictedResource {
        /// The stable name of the system.
        system: &'static str,
        /// The stable name of the resource.
        ty: &'static str,
    },
    /// `ecs.cosmetic_write_refused`: the system `cosmetic` that takes the deferred writer
    /// without saying what it touches and what the entities it destroys carry.
    CosmeticWriterUnsaid {
        /// The stable name of the system.
        system: &'static str,
    },
    /// `ecs.derived_write_refused`: the system `derived` and the type it writes, touches or
    /// destroys with.
    DerivedWrite {
        /// The stable name of the system.
        system: &'static str,
        /// The stable name of the type, which is not of the role `derived`.
        ty: &'static str,
    },
    /// `ecs.derived_write_refused`: the system `derived` that takes the deferred writer without
    /// saying what it touches and what the entities it destroys carry.
    DerivedWriterUnsaid {
        /// The stable name of the system.
        system: &'static str,
    },
    /// `ecs.ui_type_predicted`: the type of the interface declared `predicted`.
    UiTypePredicted {
        /// The stable name of the type.
        ty: &'static str,
    },
    /// `ecs.rules_out_of_range`: a value of the rules out of the range of its setting.
    RulesOutOfRange {
        /// The name of the setting.
        setting: &'static str,
        /// The value received, of the form of the bounds.
        value: BoundValue,
        /// The least value it takes.
        min: BoundValue,
        /// The greatest value it takes.
        max: BoundValue,
    },
    /// `ecs.rules_out_of_range`: a window a reader of the structure log asks for, out of the
    /// range of a request (0 withdraws it, the bound of the setting at most).
    WindowOutOfRange {
        /// The name of the setting whose bound a request may not pass.
        setting: &'static str,
        /// The window asked, in steps.
        value: BoundValue,
        /// The least request.
        min: BoundValue,
        /// The greatest request: the bound of the setting.
        max: BoundValue,
    },
    /// `ecs.binding_open`: the mode of authority set at once while a graph is bound to the
    /// world; given to `World::apply_rules`, it waits instead.
    AuthorityWhileBound,
    /// `ecs.passes_refused`: the system declared in passes that cannot be, and why.
    PassesRefused {
        /// The stable name of the system.
        system: &'static str,
        /// The key of the setting of its passes.
        setting: &'static str,
        /// What the declaration breaks, and what to write instead.
        reason: &'static str,
    },
    /// `ecs.rekey_refused`: the type in cause, when the refusal is of one type, and why.
    RekeyRefused {
        /// The stable name of the type, in the types of the world before the refusal.
        ty: Option<&'static str>,
        /// Why.
        reason: RekeyRefusal,
    },
    /// `ecs.types_changed`.
    TypesChanged,
    /// `ecs.event_reader_name_taken`: a reader of the events of `event` added by hand under
    /// `name`, which a reader added by hand of that type already holds.
    EventReaderNameTaken {
        /// The stable name of the type of event.
        event: &'static str,
        /// The name of the reader.
        name: &'static str,
    },
    /// `world.pair_running`: the world carries the mark of a running pair
    /// (`WorldCells::pair_running`).
    PairRunning,
    /// `ecs.rollback_too_old`: the step asked is older than the floor of the window kept.
    RollbackTooOld {
        /// The oldest step the world can still go back to.
        floor: TickIndex,
    },
    /// `ecs.rollback_before_load`: the step asked is older than a batch of a service applied
    /// since, which the world never goes back past.
    RollbackBeforeLoad {
        /// The step the batch was applied in.
        at: TickIndex,
        /// The service that applied it, or the world itself for what left it whole (an
        /// extraction of entities it keeps no row of).
        owner: ModuleName,
    },
    /// `ecs.rollback_cell_unavailable`: the cell whose content entered after the step asked for,
    /// which its service no longer gives (unloaded, or of another version now).
    RollbackCellUnavailable {
        /// The cell.
        cell: CellKey,
    },
    /// `ecs.rollback_off`: the world keeps no window of steps to go back in.
    RollbackOff,
    /// `ecs.rollback_sink_taken`: a sink of a host is plugged on a store; the window of the
    /// going back does not open over it.
    RollbackSinkTaken,
    /// `ecs.rollback_sink_window_open`: a sink plugged or unplugged while the window of the
    /// going back is open.
    RollbackSinkWindowOpen,
    /// `ecs.rollback_scope_changed`: a node of the photo built for another scope than the one
    /// the world follows.
    RollbackScopeChanged,
    /// `ecs.system_name_taken`: another system of the graph has the stable name.
    SystemNameTaken {
        /// The stable name both have.
        system: &'static str,
    },
    /// `ecs.batch_outside_touches`: the exclusive system that applies the batch and the type of
    /// the batch it does not say it touches.
    BatchOutsideTouches {
        /// The stable name of the system.
        system: &'static str,
        /// The stable name of the type.
        ty: &'static str,
    },
    /// `ecs.rollback_scope_refused`: the system of the graph that breaks the rule of the scope
    /// `all` of the going back, and how.
    RollbackScopeRefused(RollbackScopeRefusal),
}

impl From<ReflectError> for EcsError {
    fn from(error: ReflectError) -> Self {
        Self::Reflect(error)
    }
}

/// The borrows of a cell of the world, without waiting: `Busy` when the cell is held
/// elsewhere, a defect of ordering, never a wait.
pub(crate) trait BorrowNow<T: ?Sized> {
    /// The cell, shared.
    fn shared(&self) -> Result<AtomicRef<'_, T>, EcsError>;
    /// The cell, exclusive.
    fn exclusive(&self) -> Result<AtomicRefMut<'_, T>, EcsError>;
}

impl<T: ?Sized> BorrowNow<T> for AtomicRefCell<T> {
    fn shared(&self) -> Result<AtomicRef<'_, T>, EcsError> {
        self.try_borrow().map_err(|_| EcsError::Busy)
    }

    fn exclusive(&self) -> Result<AtomicRefMut<'_, T>, EcsError> {
        self.try_borrow_mut().map_err(|_| EcsError::Busy)
    }
}

impl HasErrorCode for EcsError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Stale => codes::STALE,
            Self::Reserved => codes::RESERVED,
            Self::ShareInStep => codes::SHARE_IN_STEP,
            Self::BindingOpen => codes::BINDING_OPEN,
            Self::NoComponent => codes::NO_COMPONENT,
            Self::UnknownType => codes::UNKNOWN_TYPE,
            Self::WrongType => codes::WRONG_TYPE,
            Self::ModuleAbsent { .. } => codes::MODULE_ABSENT,
            Self::Reflect(error) => error.code(),
            Self::IdentityTaken { .. } => codes::IDENTITY_TAKEN,
            Self::NotCopyable => codes::NOT_COPYABLE,
            Self::Full => codes::FULL,
            Self::Busy => codes::BUSY,
            Self::DuplicateType { .. } | Self::TypeUnderTwoNames { .. } => codes::DUPLICATE_TYPE,
            Self::DeclarationRefused { .. } | Self::DescriptionOfAnotherType { .. } => {
                codes::DECLARATION_REFUSED
            }
            Self::Refused { code, .. } => *code,
            Self::TooManyTypes { .. } => codes::TOO_MANY_TYPES,
            Self::CellKeyOutOfRange { .. } => codes::CELL_KEY_OUT_OF_RANGE,
            Self::NotToggle => codes::NOT_TOGGLE,
            Self::NotRelation => codes::NOT_RELATION,
            Self::NoSuchRow | Self::RowSaidBySystem => codes::NO_SUCH_ROW,
            Self::ParentRefused(_) => codes::PARENT_REFUSED,
            Self::DuplicateComponent => codes::DUPLICATE_COMPONENT,
            Self::UnknownArchetype => codes::UNKNOWN_ARCHETYPE,
            Self::NoMemoryAccount => codes::NO_MEMORY_ACCOUNT,
            Self::ColumnFull => codes::COLUMN_FULL,
            Self::StepOpen => codes::STEP_OPEN,
            Self::VersionOutOfStep => codes::VERSION_OUT_OF_STEP,
            Self::QueryRefused { .. }
            | Self::QueryTooManyData { .. }
            | Self::QueryTooManyFiltered { .. } => codes::QUERY_REFUSED,
            Self::BindWrongValue | Self::AuthorityMismatch { .. } => codes::BIND_WRONG_VALUE,
            Self::NodeInputNotWorld => codes::NODE_INPUT_NOT_WORLD,
            Self::RunWrongWorld => codes::RUN_WRONG_WORLD,
            Self::NodeNotBound => codes::NODE_NOT_BOUND,
            Self::AccessConflict { .. } => codes::ACCESS_CONFLICT,
            Self::AccessContradiction { .. } => codes::ACCESS_CONTRADICTION,
            Self::FamilyOnExclusive { .. } => codes::FAMILY_ON_EXCLUSIVE,
            Self::CosmeticReadByPredicted { .. } | Self::CosmeticSourceReadByPredicted { .. } => {
                codes::COSMETIC_READ_BY_PREDICTED
            }
            Self::SessionResourceInSimulation { .. } => codes::SESSION_RESOURCE_IN_SIMULATION,
            Self::CosmeticWrite { .. }
            | Self::CosmeticWritesPredictedResource { .. }
            | Self::CosmeticWriterUnsaid { .. } => codes::COSMETIC_WRITE_REFUSED,
            Self::DerivedWrite { .. } | Self::DerivedWriterUnsaid { .. } => {
                codes::DERIVED_WRITE_REFUSED
            }
            Self::UiTypePredicted { .. } => codes::UI_TYPE_PREDICTED,
            Self::RulesOutOfRange { .. } | Self::WindowOutOfRange { .. } => {
                codes::RULES_OUT_OF_RANGE
            }
            Self::AuthorityWhileBound => codes::BINDING_OPEN,
            Self::PassesRefused { .. } => codes::PASSES_REFUSED,
            Self::RekeyRefused { .. } => codes::REKEY_REFUSED,
            Self::TypesChanged => codes::TYPES_CHANGED,
            Self::EventReaderNameTaken { .. } => codes::EVENT_READER_NAME_TAKEN,
            Self::PairRunning => codes::PAIR_RUNNING,
            Self::RollbackTooOld { .. } => codes::ROLLBACK_TOO_OLD,
            Self::RollbackBeforeLoad { .. } => codes::ROLLBACK_BEFORE_LOAD,
            Self::RollbackCellUnavailable { .. } => codes::ROLLBACK_CELL_UNAVAILABLE,
            Self::RollbackOff => codes::ROLLBACK_OFF,
            Self::RollbackSinkTaken => codes::ROLLBACK_SINK_TAKEN,
            Self::RollbackSinkWindowOpen => codes::ROLLBACK_SINK_WINDOW_OPEN,
            Self::RollbackScopeChanged => codes::ROLLBACK_SCOPE_CHANGED,
            Self::SystemNameTaken { .. } => codes::SYSTEM_NAME_TAKEN,
            Self::BatchOutsideTouches { .. } => codes::BATCH_OUTSIDE_TOUCHES,
            Self::RollbackScopeRefused(_) => codes::ROLLBACK_SCOPE_REFUSED,
        }
    }
}

impl EcsError {
    /// The fault of a node of the scheduler that met this error: its code.
    pub(crate) fn fault(self) -> TaskFault {
        TaskFault { code: self.code() }
    }
}

impl fmt::Display for EcsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Stale => f.write_str(
                "what this handle names no longer exists: its entity was destroyed, or its reader of events or its writer of deferred changes was retired with its node, the graph prepared again without it",
            ),
            Self::Reserved => f.write_str("this handle is reserved; its entity is not created yet"),
            Self::ShareInStep => f.write_str(
                "a share of the storage is taken when a graph is bound, in the service batch, never inside a step",
            ),
            Self::BindingOpen => {
                f.write_str("a step cannot open while a binding of the storage lives")
            }
            Self::NoComponent => f.write_str("the entity does not have this component"),
            Self::UnknownType => f.write_str("no type of this world has this name or key"),
            Self::WrongType => f.write_str("the type asked is not the type this store holds"),
            Self::ModuleAbsent { module } => write!(
                f,
                "the type belongs to the module `{}`, absent from this world",
                module.as_str()
            ),
            Self::Reflect(error) => fmt::Display::fmt(error, f),
            Self::IdentityTaken { existing } => {
                write!(f, "the stable identity is already held by {existing}")
            }
            Self::NotCopyable => f.write_str("the type is not `Clone`: its rows cannot be copied"),
            Self::Full => write!(
                f,
                "the world is full: as many entities as `{setting}`, or no more room, the memory refused or a count at its bound",
                setting = crate::settings::EcsEntitySettings::MAX_NAME
            ),
            Self::Busy => f.write_str(
                "a cell of the world is borrowed elsewhere: a defect of ordering, refused without waiting",
            ),
            Self::DuplicateType {
                name,
                first,
                second,
            } => write!(
                f,
                "the type `{name}` is declared by the module `{first}` and again by `{second}`"
            ),
            Self::TypeUnderTwoNames {
                first,
                first_module,
                second,
                second_module,
            } => write!(
                f,
                "the type of `{second}`, declared by the module `{second_module}`, is already declared as `{first}` by the module `{first_module}`: one type, one declaration; keep one of the two"
            ),
            Self::DeclarationRefused { ty, reason } => {
                write!(f, "the declaration of `{ty}` is refused: {reason}")
            }
            Self::Refused { code, reason } => write!(f, "{reason} ({})", code.as_str()),
            Self::DescriptionOfAnotherType { name, module } => write!(
                f,
                "a declaration of the module `{module}` is given the description of `{name}`, which belongs to another type: give it the description of its own type"
            ),
            Self::TooManyTypes { module } => write!(
                f,
                "the module `{module}` passes the count of types a key of 16 bits numbers"
            ),
            Self::CellKeyOutOfRange {
                part,
                value,
                min,
                max,
            } => write!(
                f,
                "the {} of a cell key is {value}, outside {min} to {max}",
                part.as_str()
            ),
            Self::NotToggle => f.write_str("the type is not declared `toggle`"),
            Self::NotRelation => f.write_str("the type is not a link between entities"),
            Self::NoSuchRow => f.write_str("the column or the archetype has no such row"),
            Self::RowSaidBySystem => f.write_str(
                "`at_row` is forbidden in a system: its query says the row of its records \
                 (`for_each`, `ChunkView::rows`, `RunRows::say`)",
            ),
            Self::ParentRefused(refusal) => {
                write!(f, "the parent is refused, nothing changed: {}", refusal.as_str())
            }
            Self::DuplicateComponent => {
                f.write_str("the same type of component is given twice for one entity")
            }
            Self::UnknownArchetype => f.write_str("this world has no archetype of this number"),
            Self::NoMemoryAccount => f.write_str(
                "a memory account of the world could not be opened: the accounts of the process are full",
            ),
            Self::ColumnFull => {
                f.write_str("a column passes the count of rows its addresses number")
            }
            Self::StepOpen => f.write_str(
                "a step is open: it is closed by its write summary (`written_in`) or left by `abandon_step` first",
            ),
            Self::VersionOutOfStep => f.write_str(
                "the version is out of the step open, or of the boundary out of a step: the versions of a world never go back",
            ),
            // The type named when one is at fault; the query as a whole otherwise. The reason
            // says what to change.
            Self::QueryRefused { ty: "", reason } => write!(f, "the query is refused: {reason}"),
            Self::QueryRefused { ty, reason } => {
                write!(f, "the query is refused (`{ty}`): {reason}")
            }
            Self::QueryTooManyData { most } => write!(
                f,
                "the query is refused: a query holds {most} reads or writes at most, a type counted at each place: split it into two queries"
            ),
            Self::QueryTooManyFiltered { most } => write!(
                f,
                "the query is refused: a filter tests {most} types at most that the query does not read: read some of them, or split the filter over two queries"
            ),
            Self::BindWrongValue => f.write_str(
                "a node of the world was bound with something other than the binding of its world",
            ),
            Self::AuthorityMismatch { graph, world } => write!(
                f,
                "the graph was built for the mode of authority {graph:?} and the world, or a system added to the graph after, is in the mode {world:?}: build the graph again for the mode of the world, and prepare the world for it again"
            ),
            Self::RunWrongWorld => {
                f.write_str("a node of the world was run on another world than its graph's")
            }
            Self::NodeNotBound => {
                f.write_str("a node of a store of the world was run without its binding")
            }
            Self::NodeInputNotWorld => {
                f.write_str("an exclusive node of the world was run with an input that is not a world")
            }
            Self::AccessConflict { system, other } => write!(
                f,
                "a task of the system `{system}` was refused the borrow of `{other}`: held elsewhere, which only an access left undeclared makes"
            ),
            Self::AccessContradiction { system, ty } => write!(
                f,
                "two parameters of the system `{system}` touch `{ty}`, one writing it: a type written is touched by one parameter"
            ),
            Self::FamilyOnExclusive { system } => write!(
                f,
                "the system `{system}` is exclusive and declared in a family: {FAMILY_ON_EXCLUSIVE}"
            ),
            Self::CosmeticReadByPredicted { system, ty } => write!(
                f,
                "the system `{system}` is `predicted` and reads or filters on `{ty}`, which is `cosmetic`: what is replayed never reads what is local to each machine; read it from a system that is not `predicted`, or do not make `{ty}` `cosmetic`"
            ),
            Self::CosmeticSourceReadByPredicted { system, ty } => write!(
                f,
                "the system `{system}` is `predicted` and reads `{ty}`, which a system `cosmetic` of its graph emits or writes: what is replayed never reads what is local to each machine; read it from a system that is not `predicted`, or emit or write it from a system that is not `cosmetic`"
            ),
            Self::SessionResourceInSimulation { system, ty, module } => write!(
                f,
                "the system `{system}` simulates and uses the resource `{ty}` of the module `{module}`, which belongs to the session: the second world of a pair does not hold it; declare `{ty}` `simulation` with the function that makes it, or move the work to a system that only watches the world"
            ),
            Self::CosmeticWrite { system, ty } => write!(
                f,
                "the system `{system}` is `cosmetic` and writes, touches or destroys with `{ty}`, a type that is not `cosmetic`: a system `cosmetic` writes only what is local to each machine; declare `{ty}` `cosmetic`, or take `cosmetic` off the system"
            ),
            Self::CosmeticWritesPredictedResource { system, ty } => write!(
                f,
                "the system `{system}` is `cosmetic` and writes the resource `predicted` `{ty}`: a system `cosmetic` writes only what is local to each machine; write it from a system that is not `cosmetic`, or take `predicted` off the resource"
            ),
            Self::CosmeticWriterUnsaid { system } => write!(
                f,
                "the system `{system}` is `cosmetic` and takes the deferred writer without saying what it touches and what the entities it destroys carry: declare `touches(…)` and `destroys_with(…)` of `cosmetic` types (`touches()`, `destroys_with()` for none), and send its events by `EventOutbox`"
            ),
            Self::DerivedWrite { system, ty } => write!(
                f,
                "the system `{system}` is `derived` and writes, touches or destroys with `{ty}`, which is not of the role `derived`: a system `derived` writes only types deduced from others; declare `{ty}` `derived`, or take `derived` off the system"
            ),
            Self::DerivedWriterUnsaid { system } => write!(
                f,
                "the system `{system}` is `derived` and takes the deferred writer without saying what it touches and what the entities it destroys carry: declare `touches(…)` and `destroys_with(…)` of `derived` types (`touches()`, `destroys_with()` for none)"
            ),
            Self::UiTypePredicted { ty } => write!(
                f,
                "the type `{ty}` belongs to the interface and is declared `predicted`: the interface lives out of the photo of the world; take `predicted` off it, or move the type out of the module `{UI_MODULE}`"
            ),
            Self::RulesOutOfRange {
                setting,
                value,
                min,
                max,
            } => write!(
                f,
                "the value {value} of `{setting}` is out of the range admitted for it here, from {min} to {max}: refused, the world left as it was"
            ),
            Self::WindowOutOfRange {
                setting,
                value,
                min,
                max,
            } => write!(
                f,
                "a reader of the structure log asks for a window of {value} steps: a request takes from {min} to {max}, the bound of `{setting}`; refused, its request before kept"
            ),
            Self::AuthorityWhileBound => f.write_str(
                "the mode of authority does not change while a graph is bound to the world: release the graph, set the mode, then prepare the world for a graph built again",
            ),
            Self::PassesRefused {
                system,
                setting,
                reason,
            } => write!(
                f,
                "the system `{system}` cannot be compiled in the passes of `{setting}`: {reason}"
            ),
            Self::RekeyRefused { ty, reason } => {
                f.write_str("the types of the world keep their keys, nothing changed: ")?;
                let cause = reason.cause();
                match (reason, ty) {
                    (RekeyRefusal::SharesAlive { shares }, _) => write!(f, "{shares} {cause}")?,
                    (
                        RekeyRefusal::DeferredPending
                        | RekeyRefusal::ChangedSincePrepared
                        | RekeyRefusal::PreparedForAnotherWorld
                        | RekeyRefusal::RollbackWindowOpen,
                        _,
                    )
                    | (_, None) => f.write_str(cause)?,
                    (_, Some(ty)) => write!(f, "the type `{ty}` {cause}")?,
                }
                write!(f, "; {}", reason.remedy())
            }
            Self::TypesChanged => f.write_str(
                "this was built for the types of another freeze than the world's, such as its types before they were given new keys by a reload: build it again from the types of the world, and prepare the world for it again",
            ),
            Self::EventReaderNameTaken { event, name } => write!(
                f,
                "a reader of the events `{event}` named `{name}` is held already: a name finds its reader again after a reload, so it is held once per type; read through that reader (`World::event_reader`), or give this one another name"
            ),
            Self::PairRunning => f.write_str(
                "this world is the reference of a running pair of tracks: passing entities, reloading its types or restoring a photo would change what the other machine compares with; stop the pair first",
            ),
            Self::RollbackTooOld { floor } => write!(
                f,
                "the step asked is older than the window the world keeps: the oldest step it can go back to is {}; ask for a full state instead",
                floor.0
            ),
            Self::RollbackBeforeLoad { at, owner } => write!(
                f,
                "the world never goes back past a batch the service `{}` applied at step {}: ask for a step at or after it",
                owner.0, at.0
            ),
            Self::RollbackCellUnavailable { cell } => write!(
                f,
                "the content of the cell {cell} entered after the step asked for, and its service no longer gives the same: load that cell again, or go back to a step after its entry"
            ),
            Self::RollbackOff => f.write_str(
                "this world keeps no window of steps to go back in: it captures nothing; turn its track predicting first",
            ),
            Self::RollbackSinkTaken => f.write_str(
                "a sink of removed rows is plugged on a store of this world: the graveyard of the going back would take its place; unplug it (`set_removed_row_sink` with none), then open the window",
            ),
            Self::RollbackSinkWindowOpen => f.write_str(
                "the window of the going back is open: its graveyard holds every store, and no sink is plugged or unplugged meanwhile; close the window first (set `ecs.rollback.window_ticks` to 0, then `World::set_rollback_scope`)",
            ),
            Self::RollbackScopeChanged => f.write_str(
                "this node of the photo was built for another scope of the going back than the one the world follows now: build the graph again (`capture_nodes` with the scope given to `World::set_rollback_scope`)",
            ),
            Self::SystemNameTaken { system } => write!(
                f,
                "two different systems of this graph are named `{system}`: a stable name says one system; give one of them another name"
            ),
            Self::BatchOutsideTouches { system, ty } => write!(
                f,
                "the system `{system}` applies a batch of the world that holds `{ty}`, which it does not say it touches: name `{ty}` in its `touches(...)`, or take it out of the batch"
            ),
            Self::RollbackScopeRefused(why) => {
                write!(f, "the going back cannot follow every entity of this world: {why}")
            }
        }
    }
}

impl std::error::Error for EcsError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_stale_handle_names_the_three_things_that_go_stale() {
        // `ecs.stale` comes back for an entity destroyed, a reader of events and a writer of
        // deferred changes retired (`011-api-publique.md` precision 24 point 13): the message names each.
        let message = EcsError::Stale.to_string();
        for named in ["entity", "reader of events", "writer of deferred changes"] {
            assert!(message.contains(named), "{named}: {message}");
        }
    }

    /// `at_row` refused in a system keeps the code of a row out of reach, and says that it is
    /// forbidden there (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 39 point 8).
    #[test]
    fn a_row_said_by_a_system_keeps_the_code_of_no_such_row() {
        assert_eq!(EcsError::RowSaidBySystem.code(), codes::NO_SUCH_ROW);
        let message = EcsError::RowSaidBySystem.to_string();
        assert!(message.contains("forbidden in a system"), "{message}");
    }

    /// A refusal of another crate keeps that crate's code as its own, and says why with it
    /// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/011-api-publique.md precision 71).
    #[test]
    fn a_refusal_of_another_crate_keeps_its_code() {
        let code = t3dd_tasks::graph_codes::GRAPH_TOO_LARGE;
        let refused = EcsError::Refused {
            code,
            reason: "the graph holds too many nodes: split it",
        };
        assert_eq!(refused.code(), code);
        let message = refused.to_string();
        assert!(
            message.contains("split it") && message.contains(code.as_str()),
            "{message}"
        );
    }

    #[test]
    fn codes_are_listed_and_distinct() -> Result<(), t3dd_base::BaseError> {
        let module = NameKey::new("audio")?;
        let all = [
            EcsError::Stale,
            EcsError::Reserved,
            EcsError::ShareInStep,
            EcsError::BindingOpen,
            EcsError::NoComponent,
            EcsError::UnknownType,
            EcsError::WrongType,
            EcsError::ModuleAbsent { module },
            EcsError::IdentityTaken {
                existing: EntityHandle::DANGLING,
            },
            EcsError::NotCopyable,
            EcsError::Full,
            EcsError::Busy,
            EcsError::DuplicateType {
                name: "a.b",
                first: "a",
                second: "c",
            },
            EcsError::DeclarationRefused {
                ty: "a.b",
                reason: "a test",
            },
            EcsError::TooManyTypes { module: "a" },
            EcsError::CellKeyOutOfRange {
                part: CellKeyPart::X,
                value: 1,
                min: 0,
                max: 0,
            },
            EcsError::NotToggle,
            EcsError::NotRelation,
            EcsError::NoSuchRow,
            EcsError::ParentRefused(ParentRefusal::Descendant),
            EcsError::DuplicateComponent,
            EcsError::UnknownArchetype,
            EcsError::NoMemoryAccount,
            EcsError::ColumnFull,
            EcsError::StepOpen,
            EcsError::VersionOutOfStep,
            EcsError::QueryRefused {
                ty: "a.b",
                reason: "a test",
            },
            EcsError::BindWrongValue,
            EcsError::NodeInputNotWorld,
            EcsError::RunWrongWorld,
            EcsError::NodeNotBound,
            EcsError::AccessConflict {
                system: "a.b",
                other: "a.c",
            },
            EcsError::AccessContradiction {
                system: "a.b",
                ty: "a.c",
            },
            EcsError::FamilyOnExclusive { system: "a.b" },
            EcsError::CosmeticReadByPredicted {
                system: "a.b",
                ty: "a.c",
            },
            EcsError::CosmeticWrite {
                system: "a.b",
                ty: "a.c",
            },
            EcsError::DerivedWrite {
                system: "a.b",
                ty: "a.c",
            },
            EcsError::SessionResourceInSimulation {
                system: "a.b",
                ty: "a.c",
                module: "a",
            },
            EcsError::UiTypePredicted { ty: "ui.b" },
            EcsError::RulesOutOfRange {
                setting: crate::settings::EcsChunkSettings::MIN_ROWS_NAME,
                value: BoundValue::Whole(0),
                min: BoundValue::Whole(1),
                max: BoundValue::Whole(64),
            },
            EcsError::PassesRefused {
                system: "a.b",
                setting: "a.passes",
                reason: "a reason",
            },
            EcsError::RekeyRefused {
                ty: Some("a.b"),
                reason: RekeyRefusal::TypeGone,
            },
            EcsError::TypesChanged,
            EcsError::EventReaderNameTaken {
                event: "a.b",
                name: "a.reader",
            },
            EcsError::PairRunning,
            EcsError::RollbackTooOld {
                floor: TickIndex(3),
            },
            EcsError::RollbackBeforeLoad {
                at: TickIndex(5),
                owner: ModuleName("scene"),
            },
            EcsError::RollbackOff,
            EcsError::RollbackCellUnavailable {
                cell: CellKey::default(),
            },
            EcsError::RollbackSinkTaken,
            EcsError::RollbackSinkWindowOpen,
            EcsError::RollbackScopeChanged,
            EcsError::SystemNameTaken { system: "a.b" },
            EcsError::BatchOutsideTouches {
                system: "a.b",
                ty: "a.c",
            },
            EcsError::RollbackScopeRefused(RollbackScopeRefusal::PredictedStructureUnsaid {
                system: "a.b",
            }),
        ];
        // The codes of the errors, then those the world only says.
        assert_eq!(all.len() + codes::WARNED.len(), codes::ALL.len());
        assert_eq!(codes::ALL.get(all.len()..), Some(codes::WARNED));
        for (error, code) in all.iter().zip(codes::ALL) {
            assert_eq!(error.code(), **code);
            assert!(!error.to_string().is_empty());
        }
        for (at, code) in codes::ALL.iter().enumerate() {
            assert!(
                codes::ALL[..at].iter().all(|earlier| earlier != code),
                "{code} listed twice"
            );
        }
        // The refusals of a resource and of an event a system `cosmetic` writes or emits, under
        // the codes of their classes; each says what can be done.
        for (error, code, said) in [
            (
                EcsError::CosmeticWritesPredictedResource {
                    system: "a.b",
                    ty: "a.c",
                },
                codes::COSMETIC_WRITE_REFUSED,
                "take `predicted` off the resource",
            ),
            (
                EcsError::CosmeticSourceReadByPredicted {
                    system: "a.b",
                    ty: "a.c",
                },
                codes::COSMETIC_READ_BY_PREDICTED,
                "emit or write it from a system that is not `cosmetic`",
            ),
            (
                EcsError::TypeUnderTwoNames {
                    first: "a.b",
                    first_module: "a",
                    second: "c.d",
                    second_module: "c",
                },
                codes::DUPLICATE_TYPE,
                "already declared as `a.b` by the module `a`",
            ),
            (
                EcsError::DescriptionOfAnotherType {
                    name: "a.b",
                    module: "a",
                },
                codes::DECLARATION_REFUSED,
                "a declaration of the module `a` is given the description of `a.b`, which belongs to another type",
            ),
        ] {
            assert_eq!(error.code(), code);
            assert!(error.to_string().contains(said), "{error}");
        }
        // A graph of another mode of authority, under the code of a wrong binding, says both
        // modes and to prepare again.
        let mismatch = EcsError::AuthorityMismatch {
            graph: AuthorityCheck::Off,
            world: AuthorityCheck::Remote,
        };
        assert_eq!(mismatch.code(), codes::BIND_WRONG_VALUE);
        let said = mismatch.to_string();
        for part in ["Off", "Remote", "prepare the world for it again"] {
            assert!(said.contains(part), "{said}");
        }
        // The mode set at once while a graph is bound, under the code of a binding open.
        assert_eq!(EcsError::AuthorityWhileBound.code(), codes::BINDING_OPEN);
        // A window a reader asks past the bound: under the code of the rules, and said as the
        // range of a request, not of the setting.
        let window = EcsError::WindowOutOfRange {
            setting: crate::settings::EcsLogSettings::RETAINED_TICKS_NAME,
            value: BoundValue::Whole(65_537),
            min: BoundValue::Whole(0),
            max: BoundValue::Whole(65_536),
        };
        assert_eq!(window.code(), codes::RULES_OUT_OF_RANGE);
        let said = window.to_string();
        for part in [
            crate::settings::EcsLogSettings::RETAINED_TICKS_NAME,
            "65537",
            "request",
            "65536",
        ] {
            assert!(said.contains(part), "{said}");
        }
        // A refusal of the rules names the setting, the value received and the range.
        let said = EcsError::RulesOutOfRange {
            setting: crate::settings::EcsChunkSettings::MIN_ROWS_NAME,
            value: BoundValue::Whole(65),
            min: BoundValue::Whole(1),
            max: BoundValue::Whole(64),
        }
        .to_string();
        for part in [
            crate::settings::EcsChunkSettings::MIN_ROWS_NAME,
            "65",
            "1",
            "64",
            // True also when the range is the one another setting leaves it (the fewest rows
            // of a chunk at most the most).
            "the range admitted for it here",
        ] {
            assert!(said.contains(part), "{said}");
        }
        // The writers that do not say what they touch, under the codes of the writes of their
        // classes; each message says what to declare.
        for (error, code) in [
            (
                EcsError::CosmeticWriterUnsaid { system: "a.b" },
                codes::COSMETIC_WRITE_REFUSED,
            ),
            (
                EcsError::DerivedWriterUnsaid { system: "a.b" },
                codes::DERIVED_WRITE_REFUSED,
            ),
        ] {
            assert_eq!(error.code(), code);
            assert!(error.to_string().contains("touches("), "{error}");
            assert!(error.to_string().contains("destroys_with("), "{error}");
        }
        // Each refusal of new keys says that nothing changed, names its type when it has one,
        // and says what to do.
        for (reason, said) in [
            (RekeyRefusal::SharesAlive { shares: 3 }, "3 shares"),
            (RekeyRefusal::DeferredPending, "write_queued_now"),
            (RekeyRefusal::LayoutChanged, "`a.b`"),
            (RekeyRefusal::DeclarationChanged, "`a.b`"),
            (RekeyRefusal::TypeGone, "`a.b`"),
            (RekeyRefusal::ChangedSincePrepared, "prepare_rekey"),
            (RekeyRefusal::PreparedForAnotherWorld, "another world"),
        ] {
            let error = EcsError::RekeyRefused {
                ty: Some("a.b"),
                reason,
            };
            assert_eq!(error.code(), codes::REKEY_REFUSED);
            let message = error.to_string();
            assert!(message.contains("nothing changed"), "{message}");
            assert!(message.contains(said), "{message}");
            assert!(message.contains(reason.remedy()), "{message}");
        }
        // The bounds of a query, refused under the code of a query refused, said from the
        // value they carry.
        for (error, most) in [
            (EcsError::QueryTooManyData { most: 7 }, "7"),
            (EcsError::QueryTooManyFiltered { most: 5 }, "5"),
        ] {
            assert_eq!(error.code(), codes::QUERY_REFUSED);
            assert!(error.to_string().contains(most), "{error}");
        }
        assert_eq!(
            EcsError::from(ReflectError::OutOfRange).code(),
            t3dd_reflect::codes::OUT_OF_RANGE
        );
        Ok(())
    }
}
