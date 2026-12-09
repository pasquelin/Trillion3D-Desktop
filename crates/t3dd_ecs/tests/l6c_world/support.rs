//! The types, the worlds and the readings the tests of the new keys share: two modules of
//! components, of resources and of events, frozen in one order then in the other, so that every
//! key of their types moves while the types stay the same.

pub use t3dd_ecs::test_support::type_key;

use core::any::TypeId;
use std::sync::{Arc, Mutex, PoisonError};

use t3dd_base::StableId;
use t3dd_collections::ContentHash;
use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::query::QueryState;
use t3dd_ecs::test_support::give;
use t3dd_ecs::{
    AppliedFrom, BundleVisitor, Component, ComponentBundle, ComponentDecl, ComponentSet, EcsError,
    EntityHandle, Event, EventDecl, FingerprintForm, FrozenTypes, GroupKey, OnTargetDestroyed,
    RelationDecl, RelationTargets, Resource, ResourceDecl, ResourceSet, Role, StableIdentity,
    Storage, StructureKind, StructureObserver, StructureRecord, Tracking, TypeRegistry, World,
    component_set,
};
use t3dd_reflect::{Reflect, TypeDesc};

/// The result of a test that may fail on an error of the world.
pub type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A speed, written by the author: what the fingerprint of the content reads.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "first.speed")]
#[component(role = "authored")]
pub struct Speed {
    pub x: f32,
}

/// The same stable name, of another shape: a type whose fields changed in a reload.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "first.speed")]
#[component(role = "authored")]
pub struct WideSpeed {
    pub x: f32,
    pub y: f32,
}

/// A heat, kept by entity outside the archetypes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "first.heat")]
#[component(storage = "keyed")]
pub struct Heat(pub u32);

/// An anchor: a value that changes only through an application, its replacements recorded.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "first.anchor")]
#[component(replace_recorded)]
pub struct Anchor(pub u32);

/// The same type, declared without the record of its replacements.
pub static UNRECORDED_ANCHOR: ComponentDecl = ComponentDecl::of::<Anchor>();

/// A spot: what an entity is given with its companion, `Mark`, when it has none.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "first.spot")]
#[component(companion = Mark)]
pub struct Spot(pub u32);

/// The same type, declared without its companion.
pub static LONE_SPOT: ComponentDecl = ComponentDecl::of::<Spot>();

/// The companion of a spot, of a starting value no test gives.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Reflect, Component)]
#[reflect(name = "first.mark", default)]
pub struct Mark(pub u32);

/// The starting value of a `Mark`.
pub const MARK_AT_START: u32 = 4_242;

impl Default for Mark {
    fn default() -> Self {
        Self(MARK_AT_START)
    }
}

/// A link of an entity to the entities it leads.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "first.leads")]
pub struct Leads;

impl Component for Leads {
    const DECL: &'static ComponentDecl =
        &ComponentDecl::of::<Leads>().with_relation(RelationDecl {
            targets: RelationTargets::Many,
            on_target_destroyed: OnTargetDestroyed::Remove,
            ordered: false,
        });
}

/// A weight, written by the author.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "second.weight")]
#[component(role = "authored")]
pub struct Weight(pub f32);

/// A band, the key that groups the rows.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "second.band")]
#[component(group_key)]
pub struct Band(pub u16);

impl GroupKey for Band {
    fn group_value(&self) -> u128 {
        u128::from(self.0)
    }
}

/// A lamp: a switch on at the birth of a row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "second.lamp")]
#[component(toggle)]
pub struct Lamp(pub u32);

/// The same type, its switch off at the birth of a row.
pub static DARK_LAMP: ComponentDecl = ComponentDecl::of::<Lamp>()
    .toggled()
    .switched_off_at_birth();

/// A type of a third module, that the first types do not have.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "third.extra")]
pub struct Extra(pub u8);

/// The types of the module `first`.
pub static FIRST: ComponentSet = component_set!(first: Speed, Heat, Anchor, Spot, Mark, Leads);

/// The module `first`, its speed of another shape.
pub static FIRST_WIDE: ComponentSet =
    component_set!(first: WideSpeed, Heat, Anchor, Spot, Mark, Leads);

/// The module `first`, its anchor without the record of its replacements.
pub static FIRST_UNRECORDED: ComponentSet = ComponentSet {
    module: "first",
    components: &[
        Speed::DECL,
        Heat::DECL,
        &UNRECORDED_ANCHOR,
        Spot::DECL,
        Mark::DECL,
        Leads::DECL,
    ],
};

/// The module `first`, its spot without its companion.
pub static FIRST_LONE: ComponentSet = ComponentSet {
    module: "first",
    components: &[
        Speed::DECL,
        Heat::DECL,
        Anchor::DECL,
        &LONE_SPOT,
        Mark::DECL,
        Leads::DECL,
    ],
};

/// The module `first` without its keyed type: the type after it takes its key.
pub static FIRST_UNHEATED: ComponentSet = component_set!(first: Speed, Anchor, Spot, Mark, Leads);

/// The module `first` without its link.
pub static FIRST_UNLINKED: ComponentSet = component_set!(first: Speed, Heat, Anchor, Spot, Mark);

/// The types of the module `second`.
pub static SECOND: ComponentSet = component_set!(second: Weight, Band, Lamp);

/// The module `second`, its lamp off at birth.
pub static SECOND_DARK: ComponentSet = ComponentSet {
    module: "second",
    components: &[Weight::DECL, Band::DECL, &DARK_LAMP],
};

/// The types of the module `third`.
pub static THIRD: ComponentSet = component_set!(third: Extra);

/// A score: a resource of the module `first`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "first.score")]
pub struct Score {
    pub points: u64,
}

impl Resource for Score {
    const DECL: &'static ResourceDecl = &ResourceDecl::of::<Score>();
}

/// A gauge: a resource of the module `second`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "second.gauge")]
pub struct Gauge(pub u32);

impl Resource for Gauge {
    const DECL: &'static ResourceDecl = &ResourceDecl::of::<Gauge>();
}

/// A ping: an event of the module `first`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "first.ping")]
pub struct Ping {
    pub value: u32,
}

impl Event for Ping {
    const DECL: &'static EventDecl = &EventDecl::of::<Ping>();
}

/// A pong: an event of the module `second`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "second.pong")]
pub struct Pong {
    pub value: u32,
}

impl Event for Pong {
    const DECL: &'static EventDecl = &EventDecl::of::<Pong>();
}

/// The same stable name as the score, of another shape.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "first.score")]
pub struct WideScore {
    pub points: u64,
    pub bonus: u64,
}

impl Resource for WideScore {
    const DECL: &'static ResourceDecl = &ResourceDecl::of::<WideScore>();
}

/// The same stable name as the ping, of another shape.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "first.ping")]
pub struct WidePing {
    pub value: u32,
    pub echo: u32,
}

impl Event for WidePing {
    const DECL: &'static EventDecl = &EventDecl::of::<WidePing>();
}

/// The score, declared as changing at each step.
pub static EVERY_STEP_SCORE: ResourceDecl = ResourceDecl::of::<Score>().every_step();

/// The ping, declared as an event of presentation.
pub static PRESENTED_PING: EventDecl = EventDecl::of::<Ping>().presentation();

/// The resources and the events of the module `first`.
pub static FIRST_RESOURCES: ResourceSet = ResourceSet {
    module: "first",
    resources: &[Score::DECL],
    events: &[Ping::DECL],
};

/// The module `first`, its score of another shape.
pub static FIRST_RESOURCES_WIDE: ResourceSet = ResourceSet {
    module: "first",
    resources: &[WideScore::DECL],
    events: &[Ping::DECL],
};

/// A tide: a resource of the module `third`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "third.tide")]
pub struct Tide(pub u32);

impl Resource for Tide {
    const DECL: &'static ResourceDecl = &ResourceDecl::of::<Tide>();
}

/// A chirp: an event of the module `third`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "third.chirp")]
pub struct Chirp(pub u32);

impl Event for Chirp {
    const DECL: &'static EventDecl = &EventDecl::of::<Chirp>();
}

/// The resources and the events of the module `third`.
pub static THIRD_RESOURCES: ResourceSet = ResourceSet {
    module: "third",
    resources: &[Tide::DECL],
    events: &[Chirp::DECL],
};

/// The module `first` without its resource.
pub static FIRST_EVENTS_ONLY: ResourceSet = ResourceSet {
    module: "first",
    resources: &[],
    events: &[Ping::DECL],
};

/// The module `first`, its ping of another shape.
pub static FIRST_RESOURCES_WIDE_PING: ResourceSet = ResourceSet {
    module: "first",
    resources: &[Score::DECL],
    events: &[WidePing::DECL],
};

/// The module `first`, its score changing at each step.
pub static FIRST_RESOURCES_EVERY_STEP: ResourceSet = ResourceSet {
    module: "first",
    resources: &[&EVERY_STEP_SCORE],
    events: &[Ping::DECL],
};

/// The module `first`, its ping of presentation.
pub static FIRST_RESOURCES_PRESENTED: ResourceSet = ResourceSet {
    module: "first",
    resources: &[Score::DECL],
    events: &[&PRESENTED_PING],
};

/// The resources and the events of the module `second`.
pub static SECOND_RESOURCES: ResourceSet = ResourceSet {
    module: "second",
    resources: &[Gauge::DECL],
    events: &[Pong::DECL],
};

/// The module `second` without its event.
pub static SECOND_RESOURCES_SILENT: ResourceSet = ResourceSet {
    module: "second",
    resources: &[Gauge::DECL],
    events: &[],
};

/// `desc`, carrying the identity of `T`: what a reload of the code of a library gives the type
/// `T` (its own identity, a new description), declared here with the description of a stand-in.
const fn described_as<T: 'static>(desc: &TypeDesc) -> TypeDesc {
    TypeDesc {
        identity: TypeId::of::<T>(),
        ..*desc
    }
}

/// The shape of a speed under a new stable name, its former name kept: what a type renamed in a
/// reload is declared with.
#[derive(Clone, Copy, Default, Reflect)]
#[reflect(name = "first.zeal", alias("first.speed"))]
struct Zeal {
    x: f32,
}

/// The description of `Zeal`, carrying the identity of `Speed`: the declared type keeps its
/// identity through a reload, whatever its new description.
static RENAMED_SPEED_DESC: TypeDesc =
    described_as::<Speed>(<Zeal as t3dd_reflect::Reflected>::TYPE_DESC);

/// The speed renamed: `first.zeal`, formerly `first.speed`, a name that sorts after the other
/// names of its module.
pub static RENAMED_SPEED: ComponentDecl = {
    let mut decl = *Speed::DECL;
    decl.desc = &RENAMED_SPEED_DESC;
    decl
};

/// The shape of an anchor that claims the former name of the speed, its own name kept.
#[derive(Clone, Copy, Default, Reflect)]
#[reflect(name = "first.anchor", alias("first.speed"))]
struct ClaimingAnchor(u32);

/// The description of `ClaimingAnchor`, carrying the identity of `Anchor`: the declared type
/// keeps its identity through a reload, whatever its new description.
static CLAIMING_ANCHOR_DESC: TypeDesc =
    described_as::<Anchor>(<ClaimingAnchor as t3dd_reflect::Reflected>::TYPE_DESC);

/// The anchor, `first.speed` among its former names.
pub static CLAIMING_ANCHOR: ComponentDecl = {
    let mut decl = *Anchor::DECL;
    decl.desc = &CLAIMING_ANCHOR_DESC;
    decl
};

/// The module `first`, its speed renamed.
pub static FIRST_RENAMED: ComponentSet = ComponentSet {
    module: "first",
    components: &[
        &RENAMED_SPEED,
        Heat::DECL,
        Anchor::DECL,
        Spot::DECL,
        Mark::DECL,
        Leads::DECL,
    ],
};

/// The module `first` without its speed, its anchor claiming the former name of the speed.
pub static FIRST_CLAIMED: ComponentSet = ComponentSet {
    module: "first",
    components: &[
        Heat::DECL,
        &CLAIMING_ANCHOR,
        Spot::DECL,
        Mark::DECL,
        Leads::DECL,
    ],
};

/// The shape of a score under a new stable name, its former name kept.
#[derive(Clone, Copy, Default, Reflect)]
#[reflect(name = "first.tally", alias("first.score"))]
struct Tally {
    points: u64,
}

/// The shape of a ping under a new stable name, its former name kept.
#[derive(Clone, Copy, Default, Reflect)]
#[reflect(name = "first.chime", alias("first.ping"))]
struct Chime {
    value: u32,
}

/// The description of `Tally`, carrying the identity of `Score`: the declared type keeps its
/// identity through a reload, whatever its new description.
static RENAMED_SCORE_DESC: TypeDesc =
    described_as::<Score>(<Tally as t3dd_reflect::Reflected>::TYPE_DESC);

/// The score renamed: `first.tally`, formerly `first.score`.
pub static RENAMED_SCORE: ResourceDecl = {
    let mut decl = *Score::DECL;
    decl.desc = &RENAMED_SCORE_DESC;
    decl
};

/// The description of `Chime`, carrying the identity of `Ping`: the declared type keeps its
/// identity through a reload, whatever its new description.
static RENAMED_PING_DESC: TypeDesc =
    described_as::<Ping>(<Chime as t3dd_reflect::Reflected>::TYPE_DESC);

/// The ping renamed: `first.chime`, formerly `first.ping`.
pub static RENAMED_PING: EventDecl = {
    let mut decl = *Ping::DECL;
    decl.desc = &RENAMED_PING_DESC;
    decl
};

/// The resources and the events of the module `first`, renamed.
pub static FIRST_RESOURCES_RENAMED: ResourceSet = ResourceSet {
    module: "first",
    resources: &[&RENAMED_SCORE],
    events: &[&RENAMED_PING],
};

/// The description of `WideSpeed`, carrying the identity of `Speed`: the declared type keeps its
/// identity through a reload, whatever its new description.
static RESHAPED_SPEED_DESC: TypeDesc =
    described_as::<Speed>(<WideSpeed as t3dd_reflect::Reflected>::TYPE_DESC);

/// The same Rust type as the speed, of another shape: the speed that gained a field in a reload
/// of the code of its library.
pub static RESHAPED_SPEED: ComponentDecl = {
    let mut decl = *Speed::DECL;
    decl.desc = &RESHAPED_SPEED_DESC;
    decl
};

/// The shape of a speed, of its next version.
#[derive(Clone, Copy, Default, Reflect)]
#[reflect(name = "first.speed", version = 2)]
struct SpeedNext {
    x: f32,
}

/// The description of `SpeedNext`, carrying the identity of `Speed`: the declared type keeps its
/// identity through a reload, whatever its new description.
static NEXT_SPEED_DESC: TypeDesc =
    described_as::<Speed>(<SpeedNext as t3dd_reflect::Reflected>::TYPE_DESC);

/// The same Rust type and shape as the speed, of its next version.
pub static NEXT_SPEED: ComponentDecl = {
    let mut decl = *Speed::DECL;
    decl.desc = &NEXT_SPEED_DESC;
    decl
};

/// The shape of a speed under the name of the heat, its own former name kept.
#[derive(Clone, Copy, Default, Reflect)]
#[reflect(name = "first.heat", alias("first.speed"))]
struct SpeedAsHeat {
    x: f32,
}

/// The description of `SpeedAsHeat`, carrying the identity of `Speed`: the declared type keeps its
/// identity through a reload, whatever its new description.
static SPEED_AS_HEAT_DESC: TypeDesc =
    described_as::<Speed>(<SpeedAsHeat as t3dd_reflect::Reflected>::TYPE_DESC);

/// The speed renamed to the name of the heat, which the same reload takes away.
pub static SPEED_AS_HEAT: ComponentDecl = {
    let mut decl = *Speed::DECL;
    decl.desc = &SPEED_AS_HEAT_DESC;
    decl
};

/// The heat, dense.
pub static DENSE_HEAT: ComponentDecl = {
    let mut decl = *Heat::DECL;
    decl.storage = Storage::Dense;
    decl
};

/// The mark, marked the other way than it is: by row for by chunk, by chunk for by row.
pub static RETRACKED_MARK: ComponentDecl = {
    let mut decl = *Mark::DECL;
    decl.tracking = match decl.tracking {
        Tracking::Rows => Tracking::Chunks,
        Tracking::Chunks => Tracking::Rows,
    };
    decl
};

/// The mark, of the role `derived`.
pub static DERIVED_MARK: ComponentDecl = {
    let mut decl = *Mark::DECL;
    decl.role = Role::Derived;
    decl
};

/// The mark, local to each machine.
pub static COSMETIC_MARK: ComponentDecl = {
    let mut decl = *Mark::DECL;
    decl.cosmetic = true;
    decl
};

/// The band, no longer the key that groups the rows.
pub static UNGROUPED_BAND: ComponentDecl = {
    let mut decl = *Band::DECL;
    decl.group_key = false;
    decl
};

/// The link, to one entity rather than many.
pub static SINGLE_LEADS: ComponentDecl = {
    let mut decl = *Leads::DECL;
    decl.relation = Some(RelationDecl {
        targets: RelationTargets::One,
        on_target_destroyed: OnTargetDestroyed::Remove,
        ordered: false,
    });
    decl
};

/// The module `first`, its speed of another shape, of the same Rust type.
pub static FIRST_RESHAPED: ComponentSet = ComponentSet {
    module: "first",
    components: &[
        &RESHAPED_SPEED,
        Heat::DECL,
        Anchor::DECL,
        Spot::DECL,
        Mark::DECL,
        Leads::DECL,
    ],
};

/// The module `first`, its speed of its next version.
pub static FIRST_NEXT: ComponentSet = ComponentSet {
    module: "first",
    components: &[
        &NEXT_SPEED,
        Heat::DECL,
        Anchor::DECL,
        Spot::DECL,
        Mark::DECL,
        Leads::DECL,
    ],
};

/// The module `first`, its heat taken away and its speed renamed to the name of the heat.
pub static FIRST_HEAT_TAKEN: ComponentSet = ComponentSet {
    module: "first",
    components: &[
        &SPEED_AS_HEAT,
        Anchor::DECL,
        Spot::DECL,
        Mark::DECL,
        Leads::DECL,
    ],
};

/// The module `first`, its heat dense.
pub static FIRST_DENSE_HEAT: ComponentSet = ComponentSet {
    module: "first",
    components: &[
        Speed::DECL,
        &DENSE_HEAT,
        Anchor::DECL,
        Spot::DECL,
        Mark::DECL,
        Leads::DECL,
    ],
};

/// The module `first`, its mark marked the other way.
pub static FIRST_RETRACKED: ComponentSet = ComponentSet {
    module: "first",
    components: &[
        Speed::DECL,
        Heat::DECL,
        Anchor::DECL,
        Spot::DECL,
        &RETRACKED_MARK,
        Leads::DECL,
    ],
};

/// The module `first`, its mark derived.
pub static FIRST_DERIVED: ComponentSet = ComponentSet {
    module: "first",
    components: &[
        Speed::DECL,
        Heat::DECL,
        Anchor::DECL,
        Spot::DECL,
        &DERIVED_MARK,
        Leads::DECL,
    ],
};

/// The module `first`, its mark cosmetic.
pub static FIRST_COSMETIC: ComponentSet = ComponentSet {
    module: "first",
    components: &[
        Speed::DECL,
        Heat::DECL,
        Anchor::DECL,
        Spot::DECL,
        &COSMETIC_MARK,
        Leads::DECL,
    ],
};

/// The module `first`, its link to one entity.
pub static FIRST_SINGLE: ComponentSet = ComponentSet {
    module: "first",
    components: &[
        Speed::DECL,
        Heat::DECL,
        Anchor::DECL,
        Spot::DECL,
        Mark::DECL,
        &SINGLE_LEADS,
    ],
};

/// The module `second`, its band no longer a group key.
pub static SECOND_UNGROUPED: ComponentSet = ComponentSet {
    module: "second",
    components: &[Weight::DECL, &UNGROUPED_BAND, Lamp::DECL],
};

/// The modules of components a freeze declares, in their order, with their resources and
/// events, in their order.
pub struct Modules<'m> {
    pub components: &'m [&'static ComponentSet],
    pub resources: &'m [&'static ResourceSet],
}

/// The modules `first` then `second`.
pub const IN_ORDER: Modules<'static> = Modules {
    components: &[&FIRST, &SECOND],
    resources: &[&FIRST_RESOURCES, &SECOND_RESOURCES],
};

/// The modules `second` then `first`: every key of their types moves.
pub const REVERSED: Modules<'static> = Modules {
    components: &[&SECOND, &FIRST],
    resources: &[&SECOND_RESOURCES, &FIRST_RESOURCES],
};

/// The modules `second` then `first`, a component, a resource and an event of `first` renamed.
pub const RENAMED: Modules<'static> = Modules {
    components: &[&SECOND, &FIRST_RENAMED],
    resources: &[&SECOND_RESOURCES, &FIRST_RESOURCES_RENAMED],
};

/// The types of `modules`, frozen after those of the socle.
pub fn types(modules: &Modules<'_>) -> Result<FrozenTypes, EcsError> {
    let mut registry = TypeRegistry::new();
    for &set in modules.components {
        registry.declare(set);
    }
    for &set in modules.resources {
        registry.declare_resources(set);
    }
    registry.freeze()
}

/// A world of the modules `first` then `second`, its chunks of a page of the machine: many
/// chunks for few rows.
pub fn world() -> Result<World, EcsError> {
    world_of(&IN_ORDER)
}

/// A world of the types of `modules`, its chunks of a page of the machine.
pub fn world_of(modules: &Modules<'_>) -> Result<World, EcsError> {
    World::new(&types(modules)?, &crate::page_rules::page_rules())
}

/// The rows of `T` a query of the world walks.
pub fn rows_of<T: Component>(world: &mut World) -> Result<u32, EcsError> {
    let mut state = QueryState::<&T>::new(world.types())?;
    let mut rows = 0_u32;
    world
        .query(&mut state, WorldVersion(0))?
        .for_each(|_| rows += 1)?;
    Ok(rows)
}

/// The step of one node after the boundary of `world`.
pub fn step_after(world: &World) -> VersionRange {
    let before = world.version();
    VersionRange {
        start: WorldVersion(before.0 + 1),
        end: WorldVersion(before.0 + 2),
    }
}

/// Moves the boundary of `world` on by a step of one node, so that what changes after it is
/// read in the structure log; returns the version before it.
pub fn next_boundary(world: &mut World) -> Result<WorldVersion, EcsError> {
    let before = world.version();
    let step = step_after(world);
    world.open_step(step, crate::track::next(world))?;
    world.written_in(step, &NodeSet::with_capacity(0));
    Ok(before)
}

/// The values an entity of the trial is made of: those it has, moved.
#[derive(Clone, Copy, Default)]
pub struct Bundle {
    pub identity: Option<StableIdentity>,
    pub speed: Option<Speed>,
    pub anchor: Option<Anchor>,
    pub spot: Option<Spot>,
    pub weight: Option<Weight>,
    pub band: Option<Band>,
    pub lamp: Option<Lamp>,
}

impl ComponentBundle for Bundle {
    fn visit(&mut self, visitor: &mut dyn BundleVisitor) {
        give(visitor, &mut self.identity);
        give(visitor, &mut self.speed);
        give(visitor, &mut self.anchor);
        give(visitor, &mut self.spot);
        give(visitor, &mut self.weight);
        give(visitor, &mut self.band);
        give(visitor, &mut self.lamp);
    }
}

/// The entity of rank `rank` of a population: an identity, a speed and a weight its own, and,
/// by its rank, an anchor, a spot, a band and a lamp, so that it spreads over several
/// archetypes and groups.
pub fn member(rank: u32) -> Bundle {
    let low = u16::try_from(rank % 7).unwrap_or(0);
    Bundle {
        identity: Some(StableIdentity(StableId::from_parts(1, u64::from(rank) + 1))),
        speed: Some(Speed {
            x: f32::from(low) * 0.5,
        }),
        anchor: rank.is_multiple_of(3).then_some(Anchor(rank)),
        spot: rank.is_multiple_of(5).then_some(Spot(rank)),
        weight: Some(Weight(f32::from(low) + 1.0)),
        band: rank.is_multiple_of(2).then_some(Band(low)),
        lamp: (rank % 4 == 1).then_some(Lamp(rank)),
    }
}

/// The name of the reader of the pongs a peopled world holds by hand.
pub const LISTENER: &str = "test.reload.listener";

/// A world of the modules `first` then `second` peopled with `count` members, a heat and a link
/// on some of them, the two resources placed, an event of each type ranged and a reader of the
/// pongs.
pub fn peopled(count: u32) -> Result<(World, Vec<EntityHandle>), Box<dyn std::error::Error>> {
    peopled_of(&IN_ORDER, count)
}

/// A world of the types of `modules`, peopled as `peopled` does.
pub fn peopled_of(
    modules: &Modules<'_>,
    count: u32,
) -> Result<(World, Vec<EntityHandle>), Box<dyn std::error::Error>> {
    let mut world = world_of(modules)?;
    let mut made = Vec::with_capacity(usize::try_from(count)?);
    for rank in 0..count {
        made.push(world.create_now(&mut member(rank))?);
    }
    // The keyed values and the links of a later version than the members: the types do not
    // all have the same.
    next_boundary(&mut world)?;
    for (at, &[first, second]) in made.as_chunks::<2>().0.iter().enumerate().step_by(16) {
        world.insert_now(first, Heat(u32::try_from(at)?))?;
        world.relate_now(type_key::<Leads>(&world)?, first, second, &Leads)?;
    }
    world.insert_resource(Score { points: 7 })?;
    world.insert_resource(Gauge(3))?;
    let ping = world.types().events().key_of::<Ping>().ok_or("ping")?;
    let pong = world.types().events().key_of::<Pong>().ok_or("pong")?;
    world.add_event(ping, &Ping { value: 1 })?;
    world.add_event(pong, &Pong { value: 2 })?;
    world.add_event_reader::<Pong>(LISTENER)?;
    Ok((world, made))
}

/// What a world is, for the tests that compare it before and after: its fingerprints, its
/// count of entities and of archetypes, its version and the version of each of its types, its
/// resources and their versions, its events and their readers, each read by its type or its
/// stable name, never by its key.
#[derive(PartialEq, Debug)]
pub struct Sight {
    layout: ContentHash,
    content: ContentHash,
    entities: u32,
    archetypes: u32,
    resident_bytes: u64,
    version: WorldVersion,
    type_versions: Vec<(&'static str, WorldVersion)>,
    score: Option<(Score, WorldVersion)>,
    gauge: Option<(Gauge, WorldVersion)>,
    pings: Events<Ping>,
    pongs: Events<Pong>,
}

/// The events of one type a world keeps, with their numbers, its readers with their losses,
/// and the length of each queue kept.
#[derive(PartialEq, Debug)]
pub struct Events<E> {
    kept: Vec<(u64, Option<E>)>,
    readers: Vec<(&'static str, u64)>,
    lengths: Vec<usize>,
}

/// What `world` keeps of the events of `E`.
fn events_of<E: Event + Copy>(world: &World) -> Result<Events<E>, EcsError> {
    let event = world
        .types()
        .events()
        .key_of::<E>()
        .ok_or(EcsError::UnknownType)?;
    let mut kept = Vec::new();
    world.read_events(event, 0, &mut |number, value| {
        kept.push((number, t3dd_reflect::value_as::<E>(value).copied()));
    })?;
    let (mut readers, mut lengths) = (Vec::new(), Vec::new());
    world.event_readers(
        event,
        &mut |name, lost| readers.push((name, lost)),
        &mut |length| lengths.push(length),
    )?;
    Ok(Events {
        kept,
        readers,
        lengths,
    })
}

/// The resource `T` of `world` and the version of its last write, if it is placed.
fn resource_of<T: Resource + Copy>(world: &World) -> Option<(T, WorldVersion)> {
    let key = world.types().resources().key_of::<T>()?;
    let value = *world.resource::<T>().ok()?;
    Some((value, world.resource_version(key)))
}

/// What `world` is.
pub fn sight(world: &World) -> Result<Sight, EcsError> {
    let status = world.status()?;
    let types = world.types();
    let mut type_versions = types
        .keys()
        .map(|key| Ok((types.name_of(key), world.type_version(key)?)))
        .collect::<Result<Vec<_>, EcsError>>()?;
    type_versions.sort_unstable();
    Ok(Sight {
        layout: world.fingerprint(FingerprintForm::Layout)?,
        content: world.fingerprint(FingerprintForm::Content)?,
        entities: status.entities,
        archetypes: status.archetypes,
        resident_bytes: status.resident_bytes,
        version: world.version(),
        type_versions,
        score: resource_of::<Score>(world),
        gauge: resource_of::<Gauge>(world),
        pings: events_of::<Ping>(world)?,
        pongs: events_of::<Pong>(world)?,
    })
}

/// One record of the structure log or of an observer, its type named by its stable name: the
/// same record before and after new keys.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Seen {
    pub entity: EntityHandle,
    pub kind: StructureKind,
    pub ty: Option<&'static str>,
    pub version: WorldVersion,
}

/// Every record of the structure log of `world` after `since`, its type by its stable name.
pub fn log_after(world: &World, since: WorldVersion) -> Result<(Vec<Seen>, bool), EcsError> {
    let types = world.types();
    let mut seen = Vec::new();
    let read = world.log_since(since, &mut |version, record| {
        seen.push(Seen {
            entity: record.entity(),
            kind: record.kind(),
            ty: record.key().map(|key| types.name_of(key)),
            version,
        });
    })?;
    Ok((seen, read.gap.is_some()))
}

/// The records an observer received: what each did, and its type.
pub type Received = Arc<Mutex<Vec<(StructureKind, Option<t3dd_ecs::ComponentKey>)>>>;

/// An observer of the structure that keeps the records it receives, and the key of `Anchor`
/// it was told when the types were given new keys.
pub struct Keeper {
    pub records: Received,
    pub anchor: Arc<Mutex<Option<t3dd_ecs::ComponentKey>>>,
}

impl StructureObserver for Keeper {
    fn applied(&mut self, _world: &mut World, records: &[StructureRecord], _from: &AppliedFrom) {
        self.records
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .extend(records.iter().map(|record| (record.kind(), record.key())));
    }

    fn rekeyed(&mut self, map: &t3dd_ecs::KeyMap) {
        let mut anchor = self.anchor.lock().unwrap_or_else(PoisonError::into_inner);
        *anchor = anchor.and_then(|key| map.component(key));
    }
}

/// Gives `entity` an anchor, then a mark, then a band, each taken back before the next, and
/// says after each which of the three it has: each move through the edges of its archetypes.
pub fn give_each(world: &mut World, entity: EntityHandle) -> Result<[[bool; 3]; 3], EcsError> {
    let keys = [
        type_key::<Anchor>(world)?,
        type_key::<Mark>(world)?,
        type_key::<Band>(world)?,
    ];
    let has_each = |world: &World| -> Result<[bool; 3], EcsError> {
        Ok([
            world.has(entity, keys[0])?,
            world.has(entity, keys[1])?,
            world.has(entity, keys[2])?,
        ])
    };
    world.insert_now(entity, Anchor(1))?;
    let anchored = has_each(world)?;
    world.remove_now(entity, keys[0])?;
    world.insert_now(entity, Mark(1))?;
    let marked = has_each(world)?;
    world.remove_now(entity, keys[1])?;
    world.insert_now(entity, Band(1))?;
    let banded = has_each(world)?;
    world.remove_now(entity, keys[2])?;
    Ok([anchored, marked, banded])
}

/// What the moves of `give_each` on a second member did, after a first made them.
#[derive(PartialEq, Debug)]
pub struct Followed {
    /// Which of the three types the second had after each move.
    seen: [[bool; 3]; 3],
    /// The allocations of its moves.
    allocations: u64,
    /// Whether it ended where the first did, without an archetype made.
    pub same: bool,
}

/// The moves of `give_each` on a second member after a first made them, `between` done on the
/// world between the two.
pub fn edges_followed(
    between: impl FnOnce(&mut World) -> Result<(), Box<dyn std::error::Error>>,
) -> Result<Followed, Box<dyn std::error::Error>> {
    let mut world = world()?;
    // Two members of the same types (ranks 1 and 13: a speed, a weight and a lamp).
    let (one, two) = (
        world.create_now(&mut member(1))?,
        world.create_now(&mut member(13))?,
    );
    let before = give_each(&mut world, one)?;
    between(&mut world)?;
    let archetypes = world.status()?.archetypes;
    let mut after = Ok(before);
    let allocations =
        allocation_counter::measure(|| after = give_each(&mut world, two)).count_total;
    let after = after?;
    assert_eq!(after, before);
    let same = world.status()?.archetypes == archetypes
        && world.place(two)?.archetype == world.place(one)?.archetype;
    Ok(Followed {
        seen: after,
        allocations,
        same,
    })
}
