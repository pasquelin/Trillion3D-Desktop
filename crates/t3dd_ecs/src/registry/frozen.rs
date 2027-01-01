//! The registry of types and its freeze: each module declares its types at its step
//! `declare`; before the first frame the registry freezes, and each type gets its key, local
//! to this build (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md §3.4). The freeze can start again: a reload of the game
//! code freezes a new registry and matches the old one by stable names.

use core::any::TypeId;
use core::sync::atomic::{AtomicU64, Ordering};

use t3dd_base::{NameKey, is_name_segment};
use t3dd_collections::FastMap;
use t3dd_reflect::{Reflect, TypeDesc, check_bounds_keeping_infinities, fields_of};

use crate::deferred::reference_table::ReferenceTable;
use crate::event::FrozenEvents;
use crate::identity::IDENTITY_TYPES;
use crate::registry::decl::{Component, ComponentDecl, ComponentSet, Role, Storage, Tracking};
use crate::registry::error::{EcsError, RekeyRefusal};
use crate::registry::{ComponentKey, KeyMap, KeyTable, REPLICATION_BUILT, ROLLBACK_BUILT};
use crate::resource::{FOUNDATION_RESOURCES, FrozenResources, ResourceSet};
use crate::spatial::{SPATIAL_RESOURCES, SPATIAL_TYPES};

/// Refuses a declaration whose description carries the identity of another type
/// (`ecs.declaration_refused`), in every build: such a description would share its verdicts
/// on references with that type, and the entities its values hold would no longer be
/// remapped, without an error (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md precision 50). One check for every frozen
/// kind (components, resources, events), once per declaration, out of any frame.
pub(crate) fn check_identity(
    desc: &TypeDesc,
    value_type: TypeId,
    module: &'static str,
) -> Result<(), EcsError> {
    if desc.identity == value_type {
        Ok(())
    } else {
        Err(EcsError::DescriptionOfAnotherType {
            name: desc.stable_name,
            module,
        })
    }
}

/// The name of the module of the interface (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/010-grands-mondes-interface-effets-et-son.md §3.22.3): none of its types is
/// `predicted` (`ecs.ui_type_predicted`), since the interface lives in the world of its track
/// of presentation, out of the photo. The derivation refuses it at compile time; the freeze
/// refuses a declaration written by hand.
pub const UI_MODULE: &str = "ui";

/// A rule of the shape of a declaration of component: what it may not hold together. One
/// source for the freeze, which refuses a declaration written by hand that breaks one
/// (`ecs.declaration_refused`), and for the derivation, which asserts it at compile time on
/// the key in cause (`__support::refuse_shape`), so that the two never part (`006-systemes-ressources-et-couts.md` precision 24
/// point 38 (a)).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ShapeRule {
    /// A switch (`toggle`) on a type that is keyed or a link.
    ToggleNotDense,
    /// A type `predicted` that is keyed.
    PredictedNotDense,
    /// A type `cosmetic` that is `predicted`, `replicated`, or of a role other than `runtime`.
    CosmeticNotLocal,
    /// A group key on a type that is keyed or a link.
    GroupKeyNotDense,
    /// A type out of the fingerprints that is not `derived`, or that is `predicted` or
    /// `replicated`: a state that cannot be rebuilt, or that a machine compares with another,
    /// never leaves a fingerprint (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md precision 75 point 21 (b)).
    FingerprintOnlyRebuilt,
}

impl ShapeRule {
    /// What the refusal says: the rule, and what to write instead.
    pub const fn reason(self) -> &'static str {
        match self {
            Self::ToggleNotDense => {
                "a switch lives in the column of the archetype: the type must be dense, neither keyed nor a link; take `toggle` off, or keep the type in the columns"
            }
            Self::PredictedNotDense => {
                "a predicted type is photographed by columns, or by its pairs when it is a link: it is never keyed; take `predicted` off, or the keyed storage"
            }
            Self::CosmeticNotLocal => {
                "a type `cosmetic` is local to each machine, of role `runtime`: never `predicted`, `replicated`, `authored` nor `derived`; take one of the two off"
            }
            Self::GroupKeyNotDense => {
                "a group key orders the rows of an archetype: it must be dense, neither keyed nor a link; take `group_key` off, or keep the type in the columns"
            }
            Self::FingerprintOnlyRebuilt => {
                "only a type `derived`, rebuilt from others and neither `predicted` nor `replicated`, leaves the fingerprints: a state that cannot be rebuilt, or that a machine compares with another, is always fingerprinted; take `out_of_fingerprints` off"
            }
        }
    }
}

/// The first rule of shape `decl` breaks, if one (`ShapeRule`): read by the freeze, and in a
/// constant by the code the derivation writes.
pub const fn shape_refusal(decl: &ComponentDecl) -> Option<ShapeRule> {
    let link = decl.relation.is_some();
    let keyed = matches!(decl.storage, Storage::Keyed);
    if decl.toggle && (keyed || link) {
        return Some(ShapeRule::ToggleNotDense);
    }
    if decl.predicted && keyed {
        return Some(ShapeRule::PredictedNotDense);
    }
    // The class B of the animation: local to each machine, out of the photo and of the
    // network, rebuilt at start (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/009-operations-en-masse-et-plateformes.md §3.20).
    let local = !decl.predicted && !decl.replicated && matches!(decl.role, Role::Runtime);
    if decl.cosmetic && !local {
        return Some(ShapeRule::CosmeticNotLocal);
    }
    if decl.group_key && (keyed || link) {
        return Some(ShapeRule::GroupKeyNotDense);
    }
    if !decl.fingerprinted
        && (!matches!(decl.role, Role::Derived) || decl.predicted || decl.replicated)
    {
        return Some(ShapeRule::FingerprintOnlyRebuilt);
    }
    None
}

/// The types declared so far, set after set, in the order the modules start: the socle's
/// first.
#[derive(Clone, Debug)]
pub struct TypeRegistry {
    sets: Vec<&'static ComponentSet>,
    /// The resources and events of each module, the foundation's first (lot L5).
    resource_sets: Vec<&'static ResourceSet>,
}

impl Default for TypeRegistry {
    fn default() -> Self {
        Self::new()
    }
}

/// The types of the modules of the socle, which every registry declares first, in this order:
/// every world holds them, as every reader of them expects (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/003-architecture-crates-identites-et-stockage.md §3.2,
/// `007-placement-hierarchie-replication-et-reflexion.md` precision 27 point 6): the identity, then the placement and the hierarchy.
const SOCLE_TYPES: &[&ComponentSet] = &[&IDENTITY_TYPES, &SPATIAL_TYPES];

/// The resources and the events of the modules of the socle, declared first, in the order of
/// `SOCLE_TYPES` (`007-placement-hierarchie-replication-et-reflexion.md` precision 27 point 6): the foundation's, then the table of the hierarchy.
const SOCLE_RESOURCES: &[&ResourceSet] = &[&FOUNDATION_RESOURCES, &SPATIAL_RESOURCES];

impl TypeRegistry {
    /// A registry that holds the types and the resources of the socle (`SOCLE_TYPES`,
    /// `SOCLE_RESOURCES`), declared first.
    pub fn new() -> Self {
        Self {
            sets: SOCLE_TYPES.to_vec(),
            resource_sets: SOCLE_RESOURCES.to_vec(),
        }
    }

    /// Declares the types of a module, after those already declared. A set of the socle, which
    /// every registry holds from its making, is not declared twice: the call changes nothing.
    /// Any other set declared twice is refused at the freeze (`DuplicateType`).
    pub fn declare(&mut self, set: &'static ComponentSet) {
        if !SOCLE_TYPES.iter().any(|&socle| core::ptr::eq(socle, set)) {
            self.sets.push(set);
        }
    }

    /// The sets of components declared so far, the socle's first: what the keys of the setting
    /// of the links are made of (`settings::relation_keys`, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 79
    /// point 1).
    pub fn component_sets(&self) -> &[&'static ComponentSet] {
        &self.sets
    }

    /// Declares the resources and the events of a module, after those already declared. A set
    /// of the socle is not declared twice, as for `declare`.
    pub fn declare_resources(&mut self, set: &'static ResourceSet) {
        if !SOCLE_RESOURCES
            .iter()
            .any(|&socle| core::ptr::eq(socle, set))
        {
            self.resource_sets.push(set);
        }
    }

    /// The resources and the events, frozen: each stable name in its module, keys in the
    /// order of the declarations.
    fn freeze_resources(&self) -> Result<(FrozenResources, FrozenEvents), EcsError> {
        let mut resources = Vec::new();
        let mut events = Vec::new();
        for set in &self.resource_sets {
            check_module_name(set.module)?;
            let names = set
                .resources
                .iter()
                .map(|decl| decl.desc.stable_name)
                .chain(set.events.iter().map(|decl| decl.desc.stable_name));
            for name in names {
                let in_module = name
                    .strip_prefix(set.module)
                    .and_then(|rest| rest.strip_prefix('.'))
                    .is_some_and(|rest| !rest.is_empty());
                if !in_module {
                    return Err(EcsError::DeclarationRefused {
                        ty: name,
                        reason: "its stable name does not start with the name of its module and a dot",
                    });
                }
            }
            // A resource of the interface is a type of the interface too.
            if set.module == UI_MODULE
                && let Some(decl) = set.resources.iter().find(|decl| decl.predicted)
            {
                return Err(EcsError::UiTypePredicted {
                    ty: decl.desc.stable_name,
                });
            }
            resources.extend(set.resources.iter().map(|decl| (*decl, set.module)));
            events.extend(set.events.iter().map(|decl| (*decl, set.module)));
        }
        Ok((FrozenResources::new(resources)?, FrozenEvents::new(events)?))
    }

    /// Freezes the registry: checks every declaration and gives each type its key, in the
    /// order of the modules, then of the stable names within a module.
    pub fn freeze(&self) -> Result<FrozenTypes, EcsError> {
        let mut entries: Vec<TypeEntry> = Vec::new();
        let mut modules: Vec<&'static str> = Vec::new();
        for set in &self.sets {
            check_module_name(set.module)?;
            if !modules.contains(&set.module) {
                modules.push(set.module);
            }
            let first = entries.len();
            for &decl in set.components {
                check_declaration(set.module, decl)?;
                check_identity(decl.desc, (decl.ops().type_id)(), set.module)?;
                // The photo `predicted::<T>()` made is of the type declared, never of another
                // (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md precision 82, draft).
                #[cfg(feature = "rollback")]
                if let Some(photo_type) = decl.ops().photo_type {
                    check_identity(decl.desc, photo_type(), set.module)?;
                }
                entries.push(TypeEntry {
                    decl,
                    module: set.module,
                    tracking: resolved_tracking(decl),
                });
            }
            if let Some(module_entries) = entries.get_mut(first..) {
                module_entries.sort_unstable_by_key(|entry| entry.decl.desc.stable_name);
            }
            if entries.len() > usize::from(u16::MAX) {
                return Err(EcsError::TooManyTypes { module: set.module });
            }
        }
        let mut by_name: Vec<ComponentKey> = (0..entries.len())
            .filter_map(|at| u16::try_from(at).ok().map(ComponentKey))
            .collect();
        by_name.sort_unstable_by_key(|key| {
            entries
                .get(key.index())
                .map_or("", |entry| entry.decl.desc.stable_name)
        });
        let names = ranks_by_name(entries.iter().map(|entry| (entry.decl.desc, entry.module)))?;
        // One declaration per type, found with its key by one search (`007-placement-hierarchie-replication-et-reflexion.md` precision 27 point
        // 22 (f)): two declarations under one stable name are refused above; a second under
        // another name is refused here.
        let mut by_type: FastMap<TypeId, (ComponentKey, &'static ComponentDecl)> =
            FastMap::default();
        for (key, entry) in entries
            .iter()
            .enumerate()
            .filter_map(|(at, entry)| Some((ComponentKey(u16::try_from(at).ok()?), entry)))
        {
            let value_type = (entry.decl.ops().type_id)();
            if let Some((first, _)) = by_type.insert(value_type, (key, entry.decl)) {
                let first = entries.get(first.index()).ok_or(EcsError::UnknownType)?;
                return Err(EcsError::TypeUnderTwoNames {
                    first: first.decl.desc.stable_name,
                    first_module: first.module,
                    second: entry.decl.desc.stable_name,
                    second_module: entry.module,
                });
            }
        }
        let (resources, events) = self.freeze_resources()?;
        let mut frozen = FrozenTypes {
            entries,
            by_name,
            names,
            by_type,
            modules,
            resources,
            events,
            references: ReferenceTable::default(),
            stamp: NEXT_FREEZE.fetch_add(1, Ordering::Relaxed),
        };
        // Once per freeze, for every type: never again for a world made of it, nor at a rekey.
        frozen.references = ReferenceTable::of(&frozen)?;
        Ok(frozen)
    }
}

/// The table of every stable name and every former name (alias) to the rank of its declaration
/// among `declared` (description, module), the declarations of one kind in their order. Refuses
/// a name or an alias given to two types, and an alias equal to the name of another type
/// (`DuplicateType`): a name read in a document names one type only.
pub(crate) fn ranks_by_name(
    declared: impl Iterator<Item = (&'static TypeDesc, &'static str)> + Clone,
) -> Result<FastMap<&'static str, u16>, EcsError> {
    let mut names: FastMap<&'static str, u16> = FastMap::default();
    names.reserve(declared.size_hint().0);
    // The stable names first, so that an alias equal to any of them is refused whatever the
    // order of the declarations.
    let named = declared
        .clone()
        .enumerate()
        .map(|(rank, (desc, module))| (rank, module, desc.stable_name));
    let aliased = declared
        .clone()
        .enumerate()
        .flat_map(|(rank, (desc, module))| {
            desc.aliases.iter().map(move |alias| (rank, module, *alias))
        });
    for (rank, module, name) in named.chain(aliased) {
        let rank = u16::try_from(rank).map_err(|_| EcsError::Full)?;
        match names.insert(name, rank) {
            Some(first) if first != rank => {
                return Err(EcsError::DuplicateType {
                    name,
                    first: declared
                        .clone()
                        .nth(usize::from(first))
                        .map_or("", |(_, module)| module),
                    second: module,
                });
            }
            _ => {}
        }
    }
    Ok(names)
}

/// What the freeze checks of one declaration.
fn check_declaration(module: &'static str, decl: &'static ComponentDecl) -> Result<(), EcsError> {
    let ty = decl.desc.stable_name;
    let refused = |reason| Err(EcsError::DeclarationRefused { ty, reason });
    let in_module = ty
        .strip_prefix(module)
        .and_then(|rest| rest.strip_prefix('.'))
        .is_some_and(|rest| !rest.is_empty());
    if !in_module {
        return refused("its stable name does not start with the name of its module and a dot");
    }
    if let Some(rule) = shape_refusal(decl) {
        return refused(rule.reason());
    }
    if decl.predicted && module == UI_MODULE {
        return Err(EcsError::UiTypePredicted { ty });
    }
    // An ordered link keeps its sources by a key of order its payload gives: a link said
    // ordered without that key would lose its order in silence (`003-architecture-crates-identites-et-stockage.md` precision 23 point 13).
    if let Some(relation) = decl.relation {
        let keyed = decl.ops().order_of.is_some();
        if relation.ordered && !keyed {
            return refused(
                "an ordered link needs a key of order of its payload: declare it with `with_ordered_relation`",
            );
        }
        if !relation.ordered && keyed {
            return refused("a link with a key of order is ordered: its declaration must say so");
        }
        // A key read in a value of another type is never found in the payload: the sources
        // would keep the order of their links, in silence.
        let own_type = decl
            .ops()
            .order_type
            .is_none_or(|order_type| order_type() == (decl.ops().type_id)());
        if !own_type {
            return refused("the key of order must be the type of the component itself");
        }
    }
    if decl.group_key {
        let own_type = decl
            .ops()
            .group_type
            .is_some_and(|group_type| group_type() == (decl.ops().type_id)());
        if !own_type {
            return refused("the group key must be the type of the component itself");
        }
    }
    Ok(())
}

/// The marks the world keeps for a type: by row for a type of role `authored`, and, in a
/// build that has their option, for a type `replicated` (`replication`) or `predicted`
/// (`rollback`); otherwise what the declaration says.
fn resolved_tracking(decl: &ComponentDecl) -> Tracking {
    let forced = matches!(decl.role, Role::Authored)
        || (decl.replicated && replication_forces_rows())
        || (decl.predicted && ROLLBACK_BUILT);
    if forced {
        Tracking::Rows
    } else {
        decl.tracking
    }
}

/// Whether the option `replication` imposes the row marks of a type `replicated`.
#[cfg(feature = "replication")]
fn replication_forces_rows() -> bool {
    // The marker of the option, read by its code: in the binary if and only if this code is.
    core::hint::black_box(crate::registry::REPLICATION_MARKER);
    REPLICATION_BUILT
}

/// Without the option `replication`, a type `replicated` is static data and costs no mark.
#[cfg(not(feature = "replication"))]
fn replication_forces_rows() -> bool {
    REPLICATION_BUILT
}

/// One frozen type.
#[derive(Clone, Copy, Debug)]
struct TypeEntry {
    decl: &'static ComponentDecl,
    module: &'static str,
    tracking: Tracking,
}

/// The frozen registry: each type with its key, a number local to this build that never
/// leaves the process (an empty module changes it). Read by every world made from it.
#[derive(Clone, Debug)]
pub struct FrozenTypes {
    entries: Vec<TypeEntry>,
    by_name: Vec<ComponentKey>,
    /// Every stable name and former name to the rank of its type: one read for `type_by_name`.
    names: FastMap<&'static str, u16>,
    /// Every type to its key and the registry's declaration of it: both in one search.
    by_type: FastMap<TypeId, (ComponentKey, &'static ComponentDecl)>,
    modules: Vec<&'static str>,
    /// The resources, by key.
    resources: FrozenResources,
    /// The events, by key.
    events: FrozenEvents,
    /// The verdicts of the references, by type and by part: made by one walk of every type at
    /// the end of the freeze (`may_hold_references`, `reference_table`).
    references: ReferenceTable,
    /// The number of this freeze.
    stamp: u64,
}

/// The number the next freeze takes: two freezes never share one.
static NEXT_FREEZE: AtomicU64 = AtomicU64::new(1);

impl FrozenTypes {
    /// The number of this freeze, drawn from a counter at each `freeze`: a copy shares it, two
    /// freezes never have the same, whatever their types. What a cache that depends on the
    /// types knows them by, never by their address (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md `020-decoupage-en-lots.md` precision 19 point 3).
    pub fn stamp(&self) -> u64 {
        self.stamp
    }

    /// The count of types.
    pub fn len(&self) -> usize {
        self.entries.len()
    }

    /// Whether no type is frozen.
    pub fn is_empty(&self) -> bool {
        self.entries.is_empty()
    }

    /// Every key, in order.
    pub fn keys(&self) -> impl Iterator<Item = ComponentKey> + '_ {
        (0..self.entries.len()).filter_map(|at| u16::try_from(at).ok().map(ComponentKey))
    }

    /// Whether a module declares a component or a resource `predicted`, the socle set apart: its
    /// placement and its hierarchy are so in every world.
    pub fn declares_predicted(&self) -> bool {
        let components: usize = SOCLE_TYPES.iter().map(|set| set.components.len()).sum();
        let resources: usize = SOCLE_RESOURCES.iter().map(|set| set.resources.len()).sum();
        // The socle is declared first, and its sets keep their place in the keys.
        self.entries
            .iter()
            .skip(components)
            .any(|entry| entry.decl.predicted)
            || self
                .resources
                .decls()
                .skip(resources)
                .any(|decl| decl.predicted)
    }

    /// Every key, in the order of the stable names: the order of the fingerprints.
    pub fn keys_by_name(&self) -> &[ComponentKey] {
        &self.by_name
    }

    /// The key of `T` in this build.
    pub fn key_of<T: Component>(&self) -> Option<ComponentKey> {
        self.by_type.get(&TypeId::of::<T>()).map(|&(key, _)| key)
    }

    /// The key of the type that `decl` declares, in this build.
    pub fn key_of_decl(&self, decl: &ComponentDecl) -> Option<ComponentKey> {
        self.found_by_decl(decl).map(|(key, _)| key)
    }

    /// The key of the type that `decl` declares and the registry's declaration of it, found
    /// by one search: what a creation reads, whatever declaration its bundle names.
    pub(crate) fn found_by_decl(
        &self,
        decl: &ComponentDecl,
    ) -> Option<(ComponentKey, &'static ComponentDecl)> {
        self.by_type.get(&(decl.ops().type_id)()).copied()
    }

    /// The declaration of the type of `key`.
    pub fn decl(&self, key: ComponentKey) -> Result<&'static ComponentDecl, EcsError> {
        self.entry(key).map(|entry| entry.decl)
    }

    /// Whether a value of the type of `key` may hold a reference to an entity (a field of the
    /// kind `entity_ref`, at any depth): answered once for every type at the end of the
    /// freeze, each description walked once, exact: a « yes » when a reference is reachable
    /// through its description, never a wrong « no ». A key out of the table is `false`: no
    /// type of this freeze has that rank. A key of another freeze is a fault of the caller, not
    /// seen: a key carries no mark of its freeze, and one that falls in the table gives the
    /// answer of the type of this freeze at that rank, as `decl` gives its declaration.
    pub fn may_hold_references(&self, key: ComponentKey) -> bool {
        self.references.may_hold(key)
    }

    /// The verdicts of the references of this freeze, by type and by part: what the plan, a
    /// creation batch and an extraction replace the references of a value through.
    pub(crate) fn reference_table(&self) -> &ReferenceTable {
        &self.references
    }

    /// The module that declared the type of `key`.
    pub fn module(&self, key: ComponentKey) -> Result<&'static str, EcsError> {
        self.entry(key).map(|entry| entry.module)
    }

    /// The marks the world keeps for the type of `key`: its declaration, or `Rows` where its
    /// role or a built option imposes them.
    pub fn tracking(&self, key: ComponentKey) -> Result<Tracking, EcsError> {
        self.entry(key).map(|entry| entry.tracking)
    }

    /// The modules that declared types, in their order.
    pub fn modules(&self) -> &[&'static str] {
        &self.modules
    }

    /// The resources of the build.
    pub fn resources(&self) -> &FrozenResources {
        &self.resources
    }

    /// The events of the build.
    pub fn events(&self) -> &FrozenEvents {
        &self.events
    }

    /// The key of the type named `stable_name`, by its stable name or a former name, in one
    /// read of the table made at the freeze; a name whose module (its prefix) declared nothing
    /// here is `ModuleAbsent`.
    pub fn type_by_name(&self, stable_name: &str) -> Result<ComponentKey, EcsError> {
        if let Some(&rank) = self.names.get(stable_name) {
            return Ok(ComponentKey(rank));
        }
        let module = stable_name
            .split_once('.')
            .map_or(stable_name, |(module, _)| module);
        if self.modules.contains(&module) {
            return Err(EcsError::UnknownType);
        }
        NameKey::new(module)
            .map(|module| Err(EcsError::ModuleAbsent { module }))
            .unwrap_or(Err(EcsError::UnknownType))
    }

    /// The stable name of the type of `key`; empty for a key of another build.
    pub fn name_of(&self, key: ComponentKey) -> &'static str {
        self.entry(key)
            .map_or("", |entry| entry.decl.desc.stable_name)
    }

    /// The frozen entry of `key`.
    fn entry(&self, key: ComponentKey) -> Result<&TypeEntry, EcsError> {
        self.entries.get(key.index()).ok_or(EcsError::UnknownType)
    }
}

impl FrozenTypes {
    /// Whether `other` holds, rank by rank, the very declarations this freeze holds — the same
    /// addresses, so the same descriptions — for each type, resource and event: what says a
    /// freeze gives the world nothing new (`world.types.reload`). Anything else a declaration or
    /// its description says (a name, a former name, a range, a length, a pattern, a starting
    /// value, the texts, a flag) is then the same. A declaration equal in all but its address
    /// gives a renumbering more, at a reload only. Compared as they are read, without a list of
    /// either.
    pub(crate) fn same_declarations(&self, other: &FrozenTypes) -> bool {
        let (resources, new_resources) = (self.resources(), other.resources());
        let (events, new_events) = (self.events(), other.events());
        same_at_each_rank(
            (self.entries.len(), other.entries.len()),
            self.entries.iter().map(|entry| Some(entry.decl)),
            other.entries.iter().map(|entry| Some(entry.decl)),
        ) && same_at_each_rank(
            (resources.len(), new_resources.len()),
            resources.keys().map(|key| resources.decl(key)),
            new_resources.keys().map(|key| new_resources.decl(key)),
        ) && same_at_each_rank(
            (events.len(), new_events.len()),
            events.keys().map(|key| events.decl(key)),
            new_events.keys().map(|key| new_events.decl(key)),
        )
    }

    /// What new keys from `self` to `new` would give, read without a table made: the first
    /// type of `self` (in the order of the keys) that `new` declares of another shape, version
    /// or type of value (`LayoutChanged`) or otherwise (`DeclarationChanged`), each found in
    /// `new` by its stable name or a former name there; else `None`. One read of the table of
    /// the names per type, nothing allocated:
    /// what the dry run of `world.types.reload` reads at node 2 (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 52
    /// point 10 (c)). A type `new` forgets is judged by the world, which knows whether it holds
    /// it (`TypeGone`); a former name claimed by two types is judged by the reload itself.
    pub(crate) fn rekey_refusal(&self, new: &FrozenTypes) -> Option<(&'static str, RekeyRefusal)> {
        (0..self.entries.len()).find_map(|at| {
            let old = self.entries.get(at)?;
            let found = new.entries.get(self.matched_in(at, new)?)?;
            match same_component(old, found) {
                Err(EcsError::RekeyRefused { reason, .. }) => {
                    Some((old.decl.desc.stable_name, reason))
                }
                _ => None,
            }
        })
    }

    /// The types of `self` that `new` holds, found as `rekey_refusal` finds them.
    pub(crate) fn kept_in(&self, new: &FrozenTypes) -> u32 {
        let kept = (0..self.entries.len())
            .filter(|&at| self.matched_in(at, new).is_some())
            .count();
        t3dd_base::saturated_u32(kept)
    }

    /// Whether `new` forgets the type of `key`, as the reload judges it (`match_by_name`),
    /// read without its tables: what the dry run of a reload reads.
    pub(crate) fn forgets(&self, key: ComponentKey, new: &FrozenTypes) -> bool {
        self.matched_in(key.index(), new).is_none()
    }

    /// The rank in `new` of the type of rank `at` of `self`, found as `key_map_to` finds it
    /// (`matched_by_name`), nothing allocated.
    fn matched_in(&self, at: usize, new: &FrozenTypes) -> Option<usize> {
        let name = |entries: &[TypeEntry], at: usize| {
            entries.get(at).map(|entry| entry.decl.desc.stable_name)
        };
        matched_by_name(
            at,
            (self.entries.len(), |at| name(&self.entries, at)),
            |at| name(&new.entries, at),
            |name| new.names.get(name).map(|&rank| usize::from(rank)),
            |old_at, new_at| self.same_type(old_at, new, new_at),
        )
    }

    /// Whether the type of rank `at` and that of rank `new_at` in `new` are one type of value.
    fn same_type(&self, at: usize, new: &FrozenTypes, new_at: usize) -> bool {
        self.entries
            .get(at)
            .zip(new.entries.get(new_at))
            .is_some_and(|(old, new)| (old.decl.ops().type_id)() == (new.decl.ops().type_id)())
    }

    /// How the keys of `self` become those of `new` (`World::rekey`): each type of component,
    /// each resource and each type of event of `self` found in `new` by its stable name, then,
    /// for those not found so, by a former name of a type of `new` not found already; `None` for
    /// one `new` forgets. A type found of another shape, version or type of value is refused
    /// (`LayoutChanged`), one declared otherwise too (`DeclarationChanged`): the first in the
    /// order of the keys, components, then resources, then events. Reads the types alone: what
    /// the world still holds of a type forgotten is judged by the world.
    pub(crate) fn key_map_to(&self, new: &FrozenTypes) -> Result<KeyMap, EcsError> {
        let old_names: Vec<&'static str> = self
            .entries
            .iter()
            .map(|entry| entry.decl.desc.stable_name)
            .collect();
        let new_names: Vec<&'static str> = new
            .entries
            .iter()
            .map(|entry| entry.decl.desc.stable_name)
            .collect();
        let components = match_by_name(
            &old_names,
            &new_names,
            |name| new.names.get(name).map(|&rank| usize::from(rank)),
            |old_at, new_at| self.same_type(old_at, new, new_at),
            |old_at, new_at| {
                let (Some(old), Some(new)) = (self.entries.get(old_at), new.entries.get(new_at))
                else {
                    return Err(EcsError::UnknownType);
                };
                same_component(old, new)
            },
        )?
        .keyed(ComponentKey)?;
        let resources = self.resources.key_table_to(&new.resources)?;
        let events = self.events.key_table_to(&new.events)?;
        Ok(KeyMap::new(components, resources, events))
    }
}

/// Whether two lists of declarations, `lens` long, hold rank by rank the very same declaration
/// — the same address — and none missing (`FrozenTypes::same_declarations`).
fn same_at_each_rank<D: 'static>(
    lens: (usize, usize),
    was: impl Iterator<Item = Option<&'static D>>,
    is: impl Iterator<Item = Option<&'static D>>,
) -> bool {
    lens.0 == lens.1
        && was
            .zip(is)
            .all(|pair| matches!(pair, (Some(was), Some(is)) if core::ptr::eq(was, is)))
}

/// Whether two descriptions of one type of value have the same shape and the same version:
/// what its values were written with holds for the other.
pub(crate) fn same_shape(was: &TypeDesc, is: &TypeDesc) -> bool {
    was.shape_hash == is.shape_hash && was.version == is.version
}

/// Whether the type of `old` keeps its columns and its rules as the type of `new`: the same
/// type of value, shape and version (`LayoutChanged` otherwise: its values would be read as
/// another type), and the same declaration, its marks as the registry resolved them
/// (`DeclarationChanged` otherwise: its stores were made for the old one).
fn same_component(old: &TypeEntry, new: &TypeEntry) -> Result<(), EcsError> {
    let refused = |reason| {
        Err(EcsError::RekeyRefused {
            ty: Some(old.decl.desc.stable_name),
            reason,
        })
    };
    let (was, is) = (old.decl, new.decl);
    if (was.ops().type_id)() != (is.ops().type_id)() || !same_shape(was.desc, is.desc) {
        return refused(RekeyRefusal::LayoutChanged);
    }
    let same_declaration = was.storage == is.storage
        && old.tracking == new.tracking
        && was.toggle == is.toggle
        && was.switched_off_at_birth == is.switched_off_at_birth
        && was.role == is.role
        && was.replicated == is.replicated
        && was.predicted == is.predicted
        && was.cosmetic == is.cosmetic
        && was.group_key == is.group_key
        && was.relation == is.relation
        && was.replace_recorded == is.replace_recorded
        && was.fingerprinted == is.fingerprinted
        && was.companion.map(ComponentDecl::stable_name)
            == is.companion.map(ComponentDecl::stable_name);
    if !same_declaration {
        return refused(RekeyRefusal::DeclarationChanged);
    }
    Ok(())
}

/// A pass of `match_by_name` over the old types not found yet, in their order.
#[derive(Clone, Copy)]
enum Pass {
    /// Those found, by either name, as the same type of value.
    SameType,
    /// Those found by their own stable name.
    OwnName,
    /// Those found by a former name.
    FormerName,
}

/// The rank in the new types of each type of the old ones, by its rank, and the old rank of
/// each new one: `old_names` and `new_names` the stable names by rank, `find` the rank of a new
/// type by its stable name or a former name, `same_type` whether an old type and a new one, by
/// their ranks, are one type of value. A type found by either name that is still the same type
/// of value is taken first: a type removed whose name another takes is forgotten, and the other
/// is the one renamed. Then each by its own stable name, then, for the types left, by a former
/// name of a new type not found already, in the order of the ranks: the same on every machine.
/// `check` judges each pair found before it is kept.
pub(crate) fn match_by_name(
    old_names: &[&'static str],
    new_names: &[&'static str],
    find: impl Fn(&str) -> Option<usize>,
    same_type: impl Fn(usize, usize) -> bool,
    mut check: impl FnMut(usize, usize) -> Result<(), EcsError>,
) -> Result<KeyTable<usize>, EcsError> {
    let mut to: Box<[Option<usize>]> = vec![None; old_names.len()].into_boxed_slice();
    let mut from: Box<[Option<usize>]> = vec![None; new_names.len()].into_boxed_slice();
    for pass in [Pass::SameType, Pass::OwnName, Pass::FormerName] {
        for (old_at, &name) in old_names.iter().enumerate() {
            if to.get(old_at).copied().flatten().is_some() {
                continue;
            }
            let Some(new_at) = find(name) else {
                continue;
            };
            let taken = match pass {
                Pass::SameType => same_type(old_at, new_at),
                Pass::OwnName => new_names.get(new_at) == Some(&name),
                Pass::FormerName => true,
            };
            let free = from.get(new_at).is_some_and(Option::is_none);
            if !taken || !free {
                continue;
            }
            check(old_at, new_at)?;
            if let Some(place) = to.get_mut(old_at) {
                *place = Some(new_at);
            }
            if let Some(place) = from.get_mut(new_at) {
                *place = Some(old_at);
            }
        }
    }
    Ok(KeyTable { to, from })
}

/// The rank of the new type `match_by_name` gives the old type of rank `old_at`, read without
/// the tables it makes, so that a dry run judges as the reload: `old` the count of the old types
/// and the stable name of each by rank, `new_name` the stable name of a new type by rank, `find`
/// the rank of a new type by its stable name or a former name, `same_type` whether an old type
/// and a new one are one type of value. Found by either name as the same type of value; else,
/// unless the new type is another old one of the same type of value (the first pass), by its own
/// stable name; else by a former name, unless the old type of its own stable name (the second
/// pass) or an old type of a lower rank found by a former name too (the third pass, in the order
/// of the ranks) takes it. One search for a type kept as it is, linear in the old types
/// otherwise; nothing allocated.
pub(crate) fn matched_by_name<'n>(
    old_at: usize,
    (old_len, old_name): (usize, impl Fn(usize) -> Option<&'n str>),
    new_name: impl Fn(usize) -> Option<&'n str>,
    find: impl Fn(&str) -> Option<usize>,
    same_type: impl Fn(usize, usize) -> bool,
) -> Option<usize> {
    let name = old_name(old_at)?;
    let new_at = find(name)?;
    if same_type(old_at, new_at) {
        return Some(new_at);
    }
    let renamed = (0..old_len)
        .any(|at| same_type(at, new_at) && old_name(at).and_then(&find) == Some(new_at));
    if renamed {
        return None;
    }
    let own = new_name(new_at)?;
    if own == name {
        return Some(new_at);
    }
    let taken_first = (0..old_len).any(|at| old_name(at) == Some(own));
    let taken_before = (0..old_at).any(|at| {
        old_name(at).is_some_and(|earlier| {
            find(earlier) == Some(new_at) && new_name(new_at) != Some(earlier)
        })
    });
    (!taken_first && !taken_before).then_some(new_at)
}

/// Refuses a module whose name is not one segment (`t3dd_base::MODULE_NAME_RULE`): the check
/// of the resources and of the types alike.
fn check_module_name(module: &'static str) -> Result<(), EcsError> {
    if is_name_segment(module) {
        Ok(())
    } else {
        Err(EcsError::DeclarationRefused {
            ty: module,
            reason: t3dd_base::MODULE_NAME_RULE,
        })
    }
}

/// Checks the bounds of every field of `value`, nested composites included. An infinity a
/// float field holds is kept wherever its ranges hold it: a value read from a scene keeps
/// its infinities in the world (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md, precision 18, point 5).
pub(crate) fn check_value_bounds(value: &dyn Reflect) -> Result<(), EcsError> {
    for (rank, field) in fields_of(value).iter().enumerate() {
        if let Some(inner) = value.field(rank) {
            check_bounds_keeping_infinities(field, inner)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::Outcome;
    use t3dd_reflect::{
        NameRule, ReflectError, ReflectReader, TextSpan, UnknownFields, ValueEvent, value_as,
    };

    use crate::{Component, ComponentDecl, ComponentSet, EcsError, ReflectedValues, World};

    /// A light: a reach without a range, a level within one.
    #[derive(Clone, Copy, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "glow.light")]
    struct Light {
        reach: f32,
        #[reflect(range(0.0..=1.0))]
        level: f64,
    }

    impl Component for Light {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Light>();
    }

    /// A note: a text, and a bounded count.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "glow.note")]
    struct Note {
        text: String,
        #[reflect(range(0..=10))]
        count: u32,
    }

    impl Component for Note {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Note>();
    }

    /// A count, and a cache the reflection skips.
    #[derive(Clone, Debug, Default, PartialEq, t3dd_reflect::Reflect)]
    #[reflect(name = "glow.counted")]
    struct Counted {
        count: u32,
        #[reflect(skip)]
        cache: u32,
    }

    impl Component for Counted {
        const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Counted>();
    }

    static GLOW_TYPES: ComponentSet = ComponentSet {
        module: "glow",
        components: &[Light::DECL, Note::DECL, Counted::DECL],
    };

    /// A world of the module `glow`, on a machine of a cache of 128 KiB.
    fn glow_world() -> Result<World, EcsError> {
        crate::test_support::world_of_sets(&[&GLOW_TYPES])
    }

    /// The comparison of the declarations the dry run of a reload reads at node 2: nothing
    /// allocated, nothing refused for the same types frozen again with one more.
    #[test]
    fn the_comparison_of_the_declarations_allocates_nothing() -> Outcome {
        let world = glow_world()?;
        let mut reloaded = crate::TypeRegistry::new();
        reloaded.declare(&GLOW_TYPES);
        reloaded.declare(&crate::spatial::SPATIAL_TYPES);
        let frozen = reloaded.freeze()?;
        let types = world.types();
        let mut said = Some(None);
        let allocations = allocation_counter::measure(|| {
            said = Some(types.rekey_refusal(&frozen));
        })
        .count_total;
        assert_eq!((allocations, said), (0, Some(None)));
        Ok(())
    }

    #[test]
    fn a_value_read_from_a_scene_keeps_its_infinities_in_the_world() -> Outcome {
        // docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md, precision 18, point 5: `reach = -inf`, as a scene reads it.
        let mut read = Light::default();
        let mut reader = ReflectReader::new(&mut read, UnknownFields::Refuse, NameRule::Intern);
        for event in [
            ValueEvent::TableStart,
            ValueEvent::Key("reach"),
            ValueEvent::Float(f64::NEG_INFINITY),
            ValueEvent::TableEnd,
        ] {
            reader.push(event, TextSpan::NONE)?;
        }
        reader.finish()?;
        let mut world = glow_world()?;
        let key = world.types().key_of::<Light>().ok_or("the light")?;
        let entity = world.create_now(&mut ReflectedValues(&[]))?;
        world.insert_reflected(entity, key, &read)?;
        let kept = {
            let kept = world.read_reflected(entity, key)?;
            value_as::<Light>(&*kept).copied()
        };
        assert_eq!(kept.map(|light| light.reach), Some(f32::NEG_INFINITY));
        // A range that does not hold the infinity refuses it, and the light stays as it was.
        let beyond = Light {
            reach: 1.0,
            level: f64::INFINITY,
        };
        assert_eq!(
            world.insert_reflected(entity, key, &beyond),
            Err(EcsError::Reflect(ReflectError::OutOfRange))
        );
        let kept = world.read_reflected(entity, key)?;
        assert_eq!(value_as::<Light>(&*kept).copied(), Some(read));
        Ok(())
    }

    /// A value of the type over the one an entity has is written in place (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/011-api-publique.md
    /// precision 80): a text that fits the room of the old one allocates nothing, and a value
    /// out of its bounds is refused before anything is written.
    #[test]
    fn a_reflected_value_over_one_held_is_written_in_place() -> Outcome {
        let mut world = glow_world()?;
        let key = world.types().key_of::<Note>().ok_or("the note")?;
        let first = Note {
            text: "a first note, long".into(),
            count: 1,
        };
        let entity = world.create_now(&mut ReflectedValues(&[(Note::DECL, &first)]))?;
        let shorter = Note {
            text: "short".into(),
            count: 2,
        };
        // Warm: the change and the records of the world.
        world.insert_reflected(entity, key, &first)?;
        let mut written = Ok(());
        let counted = t3dd_base::test_support::allocations_of!(|| {
            written = world.insert_reflected(entity, key, &shorter);
        });
        written?;
        assert_eq!(counted, 0, "the text fits the room of the old one");
        let note = |world: &World| -> Outcome<Option<Note>> {
            let held = world.read_reflected(entity, key)?;
            Ok(value_as::<Note>(&*held).cloned())
        };
        assert_eq!(note(&world)?, Some(shorter.clone()));
        let refused = Note {
            text: "refused".into(),
            count: 11,
        };
        assert_eq!(
            world.insert_reflected(entity, key, &refused),
            Err(EcsError::Reflect(ReflectError::OutOfRange))
        );
        assert_eq!(note(&world)?, Some(shorter));
        Ok(())
    }

    /// A value of a type with a skipped field replaces the one held by a new value, never in
    /// place: the skipped field takes its starting value again, as before `011-api-publique.md` precision 80.
    #[test]
    fn a_value_with_a_skipped_field_is_replaced_by_a_new_one() -> Outcome {
        let mut world = glow_world()?;
        let key = world.types().key_of::<Counted>().ok_or("the count")?;
        let entity = world.create_now(&mut ReflectedValues(&[(
            Counted::DECL,
            &Counted { count: 1, cache: 0 },
        )]))?;
        world.insert_now(entity, Counted { count: 1, cache: 7 })?;
        world.insert_reflected(entity, key, &Counted { count: 2, cache: 9 })?;
        let held = world.read_reflected(entity, key)?;
        assert_eq!(
            value_as::<Counted>(&*held).cloned(),
            Some(Counted { count: 2, cache: 0 })
        );
        Ok(())
    }
}
