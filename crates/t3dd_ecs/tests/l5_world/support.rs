//! The types, the worlds and the helpers the tests of the lot L5 share: their reflection
//! derived, their declarations written by hand, as the derivation of `Component` will write
//! them.

#[path = "../common/type_key.rs"]
mod type_key;

pub use type_key::key;

use t3dd_ecs::{
    BundleValue, BundleVisitor, Component, ComponentBundle, ComponentDecl, ComponentSet, EcsError,
    EcsRules, EntityHandle, Event, EventDecl, FingerprintForm, FrozenTypes, GroupKey,
    OnTargetDestroyed, QueryFilter, RelationDecl, RelationOrder, RelationTargets, Resource,
    ResourceDecl, ResourceSet, Role, StableIdentity, Storage, Tracking, TypeRegistry, World,
};
use t3dd_reflect::Reflect;

/// The result of a test that may fail on an error.
pub type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A place, of the role `authored`: marked by row.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect)]
#[reflect(name = "game.position")]
pub struct Position {
    pub x: f32,
    pub y: f32,
}

/// A speed.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect)]
#[reflect(name = "game.velocity")]
pub struct Velocity {
    pub x: f32,
}

/// A count of life.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "game.health")]
pub struct Health(pub u32);

/// A marker, without a column.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "game.frozen")]
pub struct Frozen;

/// The cell of an entity, a key that groups the rows of its archetype.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "game.cell")]
pub struct Cell(pub u32);

/// A mood, kept by key, outside the archetypes.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect)]
#[reflect(name = "game.mood")]
pub struct Mood {
    pub level: f32,
}

/// What an entity aims at: a reference to another entity.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Reflect)]
#[reflect(name = "game.aims", default)]
pub struct Aims {
    pub target: EntityHandle,
}

impl Default for Aims {
    fn default() -> Self {
        Self {
            target: EntityHandle::DANGLING,
        }
    }
}

/// A heavy row: 512 bytes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "game.heavy")]
pub struct Heavy {
    pub words: [u64; 32],
    pub more: [u64; 32],
}

/// A link: the source holds its targets; removed with its target.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "game.holds")]
pub struct Holds;

/// A link: the source is a part of its target, destroyed with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "game.part_of")]
pub struct PartOf;

/// A link that stays dangling when its target is destroyed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "game.remembers")]
pub struct Remembers;

/// An ordered link: a child among its siblings, by its key of order.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "game.child_of")]
pub struct ChildOf {
    pub order: u32,
}

impl RelationOrder for ChildOf {
    fn order_key(&self) -> u32 {
        self.order
    }
}

impl GroupKey for Cell {
    fn group_value(&self) -> u128 {
        u128::from(self.0)
    }
}

impl Component for Position {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Position>()
        .with_role(Role::Authored)
        .with_tracking(Tracking::Rows);
}

impl Component for Velocity {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Velocity>();
}

impl Component for Health {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Health>();
}

impl Component for Frozen {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Frozen>();
}

impl Component for Cell {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Cell>().with_group_key::<Cell>();
}

impl Component for Mood {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Mood>().with_storage(Storage::Keyed);
}

impl Component for Aims {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Aims>();
}

impl Component for Heavy {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Heavy>();
}

impl Component for Holds {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Holds>().with_relation(RelationDecl {
            targets: RelationTargets::Many,
            on_target_destroyed: OnTargetDestroyed::Remove,
            ordered: false,
        });
}

impl Component for PartOf {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<PartOf>().with_relation(RelationDecl {
            targets: RelationTargets::One,
            on_target_destroyed: OnTargetDestroyed::DestroySource,
            ordered: false,
        });
}

impl Component for Remembers {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of_cloneable::<Remembers>().with_relation(RelationDecl {
            targets: RelationTargets::Many,
            on_target_destroyed: OnTargetDestroyed::KeepDangling,
            ordered: false,
        });
}

impl Component for ChildOf {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<ChildOf>()
        .with_ordered_relation::<ChildOf>(RelationTargets::One, OnTargetDestroyed::DestroySource);
}

/// The types of the module `game`.
pub static GAME_TYPES: ComponentSet = ComponentSet {
    module: "game",
    components: &[
        Position::DECL,
        Velocity::DECL,
        Health::DECL,
        Frozen::DECL,
        Cell::DECL,
        Mood::DECL,
        Aims::DECL,
        Heavy::DECL,
        Holds::DECL,
        PartOf::DECL,
        Remembers::DECL,
        ChildOf::DECL,
    ],
};

/// The entities with a mood, kept by key.
pub static MOODY: QueryFilter = QueryFilter::new(&[Mood::DECL], &[]);

/// An event of the game.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "game.ping")]
pub struct Ping {
    pub value: u32,
}

impl Event for Ping {
    const DECL: &'static EventDecl = &EventDecl::of::<Ping>();
}

/// The clock of the step: changes at each step, never a write of the game.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "game.clock")]
pub struct Clock {
    pub tick: u64,
}

impl Resource for Clock {
    const DECL: &'static ResourceDecl = &ResourceDecl::of::<Clock>().every_step();
}

/// A score: a resource of the game.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "game.score")]
pub struct Score {
    pub points: u64,
}

impl Resource for Score {
    const DECL: &'static ResourceDecl = &ResourceDecl::of::<Score>();
}

/// The resources and the events of the module `game`.
pub static GAME_RESOURCES: ResourceSet = ResourceSet {
    module: "game",
    resources: &[Clock::DECL, Score::DECL],
    events: &[Ping::DECL],
};

/// A chirp: an event of the module `signal`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "signal.chirp")]
pub struct Chirp(pub u32);

impl Event for Chirp {
    const DECL: &'static EventDecl = &EventDecl::of::<Chirp>();
}

/// A hum: an event of the module `signal`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "signal.hum")]
pub struct Hum(pub u32);

impl Event for Hum {
    const DECL: &'static EventDecl = &EventDecl::of::<Hum>();
}

/// A knock: an event of the module `signal`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "signal.knock")]
pub struct Knock(pub u32);

impl Event for Knock {
    const DECL: &'static EventDecl = &EventDecl::of::<Knock>();
}

/// A whistle: an event of the module `signal`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "signal.whistle")]
pub struct Whistle(pub u32);

impl Event for Whistle {
    const DECL: &'static EventDecl = &EventDecl::of::<Whistle>();
}

/// The events of the module `signal`: with `Ping`, five types of events, for the tests that
/// fill more queues of events at once than a list gives places at its first push.
pub static SIGNAL_EVENTS: ResourceSet = ResourceSet {
    module: "signal",
    resources: &[],
    events: &[Chirp::DECL, Hum::DECL, Knock::DECL, Whistle::DECL],
};

/// The frozen types of the module `game`, with the events of the module `signal`: the other
/// tests keep the types of `types`, and their fingerprints.
pub fn types_with_signals() -> Result<FrozenTypes, EcsError> {
    let mut registry = TypeRegistry::new();
    registry.declare(&GAME_TYPES);
    registry.declare_resources(&GAME_RESOURCES);
    registry.declare_resources(&SIGNAL_EVENTS);
    registry.freeze()
}

/// A type of another module, declared before the module `game` in a second set of modules:
/// every key of type of that world differs.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "other.tag")]
pub struct Tag(pub u32);

impl Component for Tag {
    const DECL: &'static ComponentDecl = &ComponentDecl::of_cloneable::<Tag>();
}

/// The module `other`.
pub static OTHER_TYPES: ComponentSet = ComponentSet {
    module: "other",
    components: &[Tag::DECL],
};

/// The frozen types of the module `game`.
pub fn types() -> Result<FrozenTypes, EcsError> {
    types_with(false)
}

/// The frozen types of the module `game`, after the module `other` when `other_first`.
pub fn types_with(other_first: bool) -> Result<FrozenTypes, EcsError> {
    let mut registry = TypeRegistry::new();
    if other_first {
        registry.declare(&OTHER_TYPES);
    }
    registry.declare(&GAME_TYPES);
    registry.declare_resources(&GAME_RESOURCES);
    registry.freeze()
}

/// The rules of a world whose chunks aim at `target_bytes` bytes, 64 rows at least.
pub fn rules(target_bytes: u32) -> EcsRules {
    crate::machine::rules_with_chunk(target_bytes, 64)
}

/// A world of the module `game`, its chunks of `target_bytes` bytes.
pub fn world(target_bytes: u32) -> Result<World, EcsError> {
    World::new(&types()?, &rules(target_bytes))
}

/// The smallest and the greatest chunks the rules admit: a page, and 1 MiB.
pub const CHUNK_SIZES: [u32; 2] = [4 * 1024, 1024 * 1024];

/// The fingerprint `layout` of `world`.
pub fn layout(world: &World) -> Result<t3dd_collections::ContentHash, EcsError> {
    world.fingerprint(FingerprintForm::Layout)
}

/// A bundle of values, moved: each `Some` is given.
#[derive(Default, Clone, Copy, Debug)]
pub struct Bundle {
    pub position: Option<Position>,
    pub velocity: Option<Velocity>,
    pub health: Option<Health>,
    pub frozen: Option<Frozen>,
    pub cell: Option<Cell>,
    pub mood: Option<Mood>,
    pub aims: Option<Aims>,
    pub heavy: Option<Heavy>,
    pub identity: Option<StableIdentity>,
}

impl Bundle {
    /// A bundle of a position only.
    pub fn at(x: f32) -> Self {
        Self {
            position: Some(Position { x, y: -x }),
            ..Self::default()
        }
    }
}

/// Gives `value` to `visitor` when there is one.
fn give<T: Component>(visitor: &mut dyn BundleVisitor, value: &mut Option<T>) {
    if value.is_some() {
        visitor.component(T::DECL, BundleValue::Moved(value));
    }
}

impl ComponentBundle for Bundle {
    fn visit(&mut self, visitor: &mut dyn BundleVisitor) {
        give(visitor, &mut self.position);
        give(visitor, &mut self.velocity);
        give(visitor, &mut self.health);
        give(visitor, &mut self.frozen);
        give(visitor, &mut self.cell);
        give(visitor, &mut self.mood);
        give(visitor, &mut self.aims);
        give(visitor, &mut self.heavy);
        give(visitor, &mut self.identity);
    }
}

/// A value read through the reflection, as a `T`.
pub fn read<T: Component + Reflect + Copy>(
    world: &World,
    entity: EntityHandle,
) -> Result<T, EcsError> {
    let value = world.read_reflected(entity, key::<T>(world)?)?;
    t3dd_reflect::value_as::<T>(&*value)
        .copied()
        .ok_or(EcsError::WrongType)
}

/// The rounds a world plays before its allocations are counted: enough for every list it keeps
/// to reach the room the round needs.
pub const WARM_ROUNDS: u32 = 50;

/// The allocations of one `round` of `world`, played once it is warm (`WARM_ROUNDS` rounds
/// before): what a test of a hot path asks to be zero.
pub fn steady_allocations(
    world: &mut World,
    round: &mut dyn FnMut(&mut World) -> Result<(), EcsError>,
) -> Result<u64, EcsError> {
    for _ in 0..WARM_ROUNDS {
        round(world)?;
    }
    let mut outcome = Ok(());
    let allocations = allocation_counter::measure(|| outcome = round(world)).count_total;
    outcome?;
    Ok(allocations)
}

/// A mix of 32 bits, the same on every machine: what the scripts decide by.
pub fn mix(value: u64) -> u32 {
    let mut x = value.wrapping_mul(0x9E37_79B9_7F4A_7C15);
    x ^= x >> 29;
    x = x.wrapping_mul(0xBF58_476D_1CE4_E5B9);
    x ^= x >> 32;
    u32::try_from(x & u64::from(u32::MAX)).unwrap_or(0)
}

/// What an observer of the structure keeps, shared with the test that reads it: a value
/// behind a lock. A lock left poisoned (an observer that panicked) fails the next read of
/// the same test, never a silent empty value.
pub struct Recorder<T> {
    kept: std::sync::Arc<std::sync::RwLock<T>>,
}

impl<T> Clone for Recorder<T> {
    fn clone(&self) -> Self {
        Self {
            kept: std::sync::Arc::clone(&self.kept),
        }
    }
}

impl<T: Default + 'static> Recorder<T>
where
    Self: t3dd_ecs::StructureObserver,
{
    /// A recorder, and its observer, to register with a world.
    pub fn new() -> (Self, Box<dyn t3dd_ecs::StructureObserver>) {
        let recorder = Self {
            kept: std::sync::Arc::default(),
        };
        (recorder.clone(), Box::new(recorder))
    }
}

impl<T> Recorder<T> {
    /// What was kept, read.
    pub fn read(&self) -> std::sync::RwLockReadGuard<'_, T> {
        self.kept
            .read()
            .unwrap_or_else(|_| panic!("the recorder is poisoned"))
    }

    /// What was kept, to write.
    pub fn write(&self) -> std::sync::RwLockWriteGuard<'_, T> {
        self.kept
            .write()
            .unwrap_or_else(|_| panic!("the recorder is poisoned"))
    }
}

/// The types of the modules `sets`, in this order.
pub fn types_of(sets: &[&'static ComponentSet]) -> Result<FrozenTypes, EcsError> {
    let mut registry = TypeRegistry::new();
    for set in sets {
        registry.declare(set);
    }
    registry.freeze()
}
