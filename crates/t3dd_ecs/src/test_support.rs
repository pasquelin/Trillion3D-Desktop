//! What the tests of this crate and of the crates that declare components share, and nothing the
//! crate ships (docs/regles/07-conventions-rust.md, the section on the test aids shared between
//! crates): the frozen types of a list of modules, the key of a type, the versions of a step, a
//! step closed by one node, a declaration of a system written by hand and never built, a value
//! given to a bundle, bundles of one and two values and of none, the machine of the tests (with a cache of its own size or not) and a world of given types on
//! it, or of none, the bytes the structure log of a world holds, the stores of columns its trims
//! walked (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md,
//! point 31.19), the global placement of an entity computed from its root
//! (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/015-plan-de-tests-et-de-mesures.md,
//! précision 61), and, with the option `rollback`, the values the
//! graveyard of a store keeps under a step.

use t3dd_tasks::NodeRank;

use crate::change::{NodeSet, VersionRange, WorldVersion};
use crate::spatial::{GlobalPlacement, Placement};
use crate::{
    BuiltSystem, BundleValue, BundleVisitor, Component, ComponentBundle, ComponentKey,
    ComponentSet, EcsError, EcsFacts, EcsRules, EntityHandle, FrozenTypes, SystemClasses,
    SystemDecl, SystemSetup, TypeRegistry, World,
};

/// The machine of most tests: a first-level cache of 128 KiB, pages of 4 KiB, 16 GiB allowed
/// and a budget of 8 GiB, a step of 1/120 s.
pub fn test_facts() -> EcsFacts {
    EcsFacts {
        l1d_bytes: Some(128 * 1024),
        page_bytes: 4 * 1024,
        allowed_bytes: 16 << 30,
        returns_to_system: true,
        memory_budget_bytes: 8 << 30,
        max_backlog_ticks: 16,
        step_nanos: 8_333_333,
    }
}

/// The rules of the machine of the tests with a first-level cache of `l1d_bytes`: what sizes the
/// blocks of a query.
pub fn test_rules_with_l1d(l1d_bytes: u32) -> EcsRules {
    EcsRules::with_rules(EcsFacts {
        l1d_bytes: Some(l1d_bytes),
        ..test_facts()
    })
}

/// The rules of the machine of the tests.
pub fn test_rules() -> EcsRules {
    EcsRules::with_rules(test_facts())
}

/// A world of `types`, frozen, under the rules of the machine of the tests.
pub fn test_world(types: TypeRegistry) -> Result<World, EcsError> {
    World::new(&types.freeze()?, &test_rules())
}

/// A world without a type, under the rules of the machine of the tests: the world a test of a
/// host, a module or a link lends to what it runs (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md `015-plan-de-tests-et-de-mesures.md` precision 78).
pub fn empty_world() -> Result<World, EcsError> {
    test_world(TypeRegistry::new())
}

/// The bytes the structure log of `world` holds, its two rings and its table: what a test of the
/// memory of the world sets apart from the rest. `Busy` while the log is borrowed.
pub fn log_held(world: &World) -> Result<u64, EcsError> {
    use crate::registry::error::BorrowNow;
    Ok(world.cells.log.shared()?.held())
}

/// The stores of columns the trims of `world` walked since it was made: one per store a node of
/// the step `trim` walks, one per store the trim of the world takes. What a test of the trim at
/// node S5 compares with the stores the nodes walked, to prove none is walked twice.
pub fn trim_store_walks(world: &World) -> u64 {
    world
        .cells
        .stores
        .trim_walks
        .load(core::sync::atomic::Ordering::Relaxed)
}

/// A world of the types of the modules `sets`, declared in this order, under the rules of the
/// machine of the tests.
pub fn world_of_sets(sets: &[&'static ComponentSet]) -> Result<World, EcsError> {
    World::new(&types_of(sets)?, &test_rules())
}

/// The types of the modules `sets`, declared in this order, frozen.
pub fn types_of(sets: &[&'static ComponentSet]) -> Result<FrozenTypes, EcsError> {
    let mut registry = TypeRegistry::new();
    for set in sets {
        registry.declare(set);
    }
    registry.freeze()
}

/// The key of the type `T` in `world`: `UnknownType` when its freeze does not know it.
pub fn type_key<T: Component>(world: &World) -> Result<ComponentKey, EcsError> {
    world.types().key_of::<T>().ok_or(EcsError::UnknownType)
}

/// Closes the step `step`, run by the node of rank 0 of the graph 0; whether the step's write
/// summary says it wrote.
pub fn close_step(world: &mut World, step: VersionRange) -> bool {
    let mut ran = NodeSet::with_capacity(1);
    ran.insert(NodeRank(0));
    world.written_in(step, &ran)
}

/// The versions of the step of base `base` and `nodes` nodes.
pub fn step_versions(base: u64, nodes: u64) -> VersionRange {
    VersionRange::starting(WorldVersion(base), nodes)
}

/// Builds nothing: a declaration written by hand that is refused before it is built.
pub fn never_built(_setup: &SystemSetup<'_>) -> Result<BuiltSystem, EcsError> {
    Err(EcsError::Busy)
}

/// A declaration `name` of `module` written by hand, never built: exclusive or not, in a family
/// or not, in the passes of a setting or not.
pub const fn system_by_hand(
    (name, module): (&'static str, &'static str),
    exclusive: bool,
    family: Option<&'static str>,
    passes: Option<&'static str>,
) -> SystemDecl {
    SystemDecl {
        name,
        module,
        build: never_built,
        exclusive,
        always: false,
        order: &[],
        phase: None,
        classes: SystemClasses {
            predicted: false,
            cosmetic: false,
            derived: false,
        },
        family,
        touches: None,
        destroys_with: None,
        passes,
    }
}

/// The global placement of `entity` computed from its root, parent before child, by the one
/// composition (`GlobalPlacement::of_root`, `then_local`), each placement read through the
/// reflection: what the tests check every form of the propagation against, to the bit, never by
/// the propagation itself. A node without `Placement` (a group) has the neutral one.
pub fn placement_from_root(
    world: &World,
    entity: EntityHandle,
) -> Result<GlobalPlacement, EcsError> {
    placement_from_root_of(world, type_key::<Placement>(world)?, entity)
}

/// `placement_from_root`, the key of `Placement` looked up once for the whole chain. An entity
/// without `Placement` (`EcsError::NoComponent`) takes its default, the neutral placement.
fn placement_from_root_of(
    world: &World,
    key: ComponentKey,
    entity: EntityHandle,
) -> Result<GlobalPlacement, EcsError> {
    // Read, its store let go, before the parent; the entity found once.
    let own = match reflected_at::<Placement>(world, entity, key) {
        Err(EcsError::NoComponent) => Placement::default(),
        read => read?,
    };
    match world.parent_of(entity)? {
        None => Ok(GlobalPlacement::of_root(&own)),
        Some(parent) => Ok(placement_from_root_of(world, key, parent)?.then_local(&own)),
    }
}

/// The value of the type `T` of `entity`, read through the reflection, as the tests read it
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/015-plan-de-tests-et-de-mesures.md,
/// précision 61). Generic over the type read, as [`type_key`] is: the tests name the type.
pub fn reflected<T: Component + Copy>(world: &World, entity: EntityHandle) -> Result<T, EcsError> {
    reflected_at(world, entity, type_key::<T>(world)?)
}

/// [`reflected`], the key of `T` already looked up. The store of `T` is held only while the
/// value is copied out.
fn reflected_at<T: Component + Copy>(
    world: &World,
    entity: EntityHandle,
    key: ComponentKey,
) -> Result<T, EcsError> {
    let value = world.read_reflected(entity, key)?;
    t3dd_reflect::value_as::<T>(&*value)
        .copied()
        .ok_or(EcsError::WrongType)
}

/// Gives `visitor` the value of `value`, moved, when there is one.
pub fn give<T: Component>(visitor: &mut dyn BundleVisitor, value: &mut Option<T>) {
    if value.is_some() {
        visitor.component(T::DECL, BundleValue::Moved(value));
    }
}

/// A bundle of one value, moved.
pub struct One<A>(pub Option<A>);

impl<A: Component> ComponentBundle for One<A> {
    fn visit(&mut self, visitor: &mut dyn BundleVisitor) {
        visitor.component(A::DECL, BundleValue::Moved(&mut self.0));
    }
}

/// A bundle of two values, moved.
pub struct Two<A, B>(pub Option<A>, pub Option<B>);

impl<A: Component, B: Component> ComponentBundle for Two<A, B> {
    fn visit(&mut self, visitor: &mut dyn BundleVisitor) {
        visitor.component(A::DECL, BundleValue::Moved(&mut self.0));
        visitor.component(B::DECL, BundleValue::Moved(&mut self.1));
    }
}

/// A bundle of no value.
pub struct Nothing;

impl ComponentBundle for Nothing {
    fn visit(&mut self, _visitor: &mut dyn BundleVisitor) {}
}

/// The values the graveyard of the store of `key` keeps under the step `label`, not given back:
/// 0 for a store without one.
#[cfg(feature = "rollback")]
pub fn grave_values(world: &World, key: ComponentKey, label: u64) -> u32 {
    world
        .cells
        .grave(key)
        .map_or(0, |grave| grave.count_label(label, &mut 0))
}
