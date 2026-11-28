//! The types, the worlds and the readings the tests of the new keys share: two modules of
//! components, of resources and of events, frozen in one order then in the other, so that every
//! key of their types moves while the types stay the same.

use std::sync::{Arc, Mutex, PoisonError};

use t3dd_base::StableId;
use t3dd_collections::ContentHash;
use t3dd_ecs::change::{NodeSet, VersionRange, WorldVersion};
use t3dd_ecs::query::QueryState;
use t3dd_ecs::{
    AppliedFrom, BundleValue, BundleVisitor, Component, ComponentBundle, ComponentDecl,
    ComponentSet, EcsError, EntityHandle, Event, EventDecl, FingerprintForm, FrozenTypes, GroupKey,
    OnTargetDestroyed, RelationDecl, RelationTargets, Resource, ResourceDecl, ResourceSet,
    StableIdentity, StructureKind, StructureObserver, StructureRecord, TypeRegistry, World,
    component_set,
};
use t3dd_reflect::Reflect;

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

/// The module `first` without its keyed type and its link.
pub static FIRST_DENSE: ComponentSet = component_set!(first: Speed, Anchor, Spot, Mark);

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

/// The shape of a speed under a new stable name, its former name kept: what a type renamed in a
/// reload is declared with.
#[derive(Clone, Copy, Default, Reflect)]
#[reflect(name = "first.zeal", alias("first.speed"))]
struct Zeal {
    x: f32,
}

/// The speed renamed: `first.zeal`, formerly `first.speed`, a name that sorts after the other
/// names of its module.
pub static RENAMED_SPEED: ComponentDecl = {
    let mut decl = *Speed::DECL;
    decl.desc = <Zeal as t3dd_reflect::Reflected>::TYPE_DESC;
    decl
};

/// The shape of an anchor that claims the former name of the speed, its own name kept.
#[derive(Clone, Copy, Default, Reflect)]
#[reflect(name = "first.anchor", alias("first.speed"))]
struct ClaimingAnchor(u32);

/// The anchor, `first.speed` among its former names.
pub static CLAIMING_ANCHOR: ComponentDecl = {
    let mut decl = *Anchor::DECL;
    decl.desc = <ClaimingAnchor as t3dd_reflect::Reflected>::TYPE_DESC;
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

/// The score renamed: `first.tally`, formerly `first.score`.
pub static RENAMED_SCORE: ResourceDecl = {
    let mut decl = *Score::DECL;
    decl.desc = <Tally as t3dd_reflect::Reflected>::TYPE_DESC;
    decl
};

/// The ping renamed: `first.chime`, formerly `first.ping`.
pub static RENAMED_PING: EventDecl = {
    let mut decl = *Ping::DECL;
    decl.desc = <Chime as t3dd_reflect::Reflected>::TYPE_DESC;
    decl
};

/// The resources and the events of the module `first`, renamed.
pub static FIRST_RESOURCES_RENAMED: ResourceSet = ResourceSet {
    module: "first",
    resources: &[&RENAMED_SCORE],
    events: &[&RENAMED_PING],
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
    let page = crate::machine::rules().facts.page_bytes;
    World::new(&types(modules)?, &crate::machine::rules_with_chunk(page, 1))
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

/// Moves the boundary of `world` on by a step of one node, so that what changes after it is
/// read in the structure log; returns the version before it.
pub fn next_boundary(world: &mut World) -> Result<WorldVersion, EcsError> {
    let before = world.version();
    let step = VersionRange {
        start: WorldVersion(before.0 + 1),
        end: WorldVersion(before.0 + 2),
    };
    world.open_step(step)?;
    world.written_in(step, &NodeSet::with_capacity(0));
    Ok(before)
}

/// The key of `T` in the types of `world`.
pub fn key<T: Component>(world: &World) -> Result<t3dd_ecs::ComponentKey, EcsError> {
    world.types().key_of::<T>().ok_or(EcsError::UnknownType)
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

/// Gives `visitor` the value of `value`, moved, when there is one.
fn give<T: Component>(visitor: &mut dyn BundleVisitor, value: &mut Option<T>) {
    if value.is_some() {
        visitor.component(T::DECL, BundleValue::Moved(value));
    }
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

/// A world of the modules `first` then `second` peopled with `count` members, a heat and a link
/// on some of them, the two resources placed and an event of each type ranged.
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
    for (at, &[first, second]) in made.as_chunks::<2>().0.iter().enumerate().step_by(16) {
        world.insert_now(first, Heat(u32::try_from(at)?))?;
        world.relate_now(key::<Leads>(&world)?, first, second, &Leads)?;
    }
    world.insert_resource(Score { points: 7 })?;
    world.insert_resource(Gauge(3))?;
    let ping = world.types().events().key_of::<Ping>().ok_or("ping")?;
    let pong = world.types().events().key_of::<Pong>().ok_or("pong")?;
    world.add_event(ping, &Ping { value: 1 })?;
    world.add_event(pong, &Pong { value: 2 })?;
    Ok((world, made))
}

/// What a world is, for the tests that compare it before and after: its fingerprints, its
/// count of entities and of archetypes, its version, its resources and its events, each read
/// by its type, never by its key.
#[derive(PartialEq, Debug)]
pub struct Sight {
    layout: ContentHash,
    content: ContentHash,
    entities: u32,
    archetypes: u32,
    resident_bytes: u64,
    version: WorldVersion,
    score: Option<Score>,
    gauge: Option<Gauge>,
    pings: Vec<(u64, Option<Ping>)>,
}

/// What `world` is.
pub fn sight(world: &World) -> Result<Sight, EcsError> {
    let status = world.status()?;
    let mut pings = Vec::new();
    let ping = world
        .types()
        .events()
        .key_of::<Ping>()
        .ok_or(EcsError::UnknownType)?;
    world.read_events(ping, 0, &mut |number, value| {
        pings.push((number, t3dd_reflect::value_as::<Ping>(value).copied()));
    })?;
    Ok(Sight {
        layout: world.fingerprint(FingerprintForm::Layout)?,
        content: world.fingerprint(FingerprintForm::Content)?,
        entities: status.entities,
        archetypes: status.archetypes,
        resident_bytes: status.resident_bytes,
        version: world.version(),
        score: world.resource::<Score>().ok().map(|score| *score),
        gauge: world.resource::<Gauge>().ok().map(|gauge| *gauge),
        pings,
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

    fn rekeyed(&mut self, map: &t3dd_ecs::stage::KeyMap) {
        let mut anchor = self.anchor.lock().unwrap_or_else(PoisonError::into_inner);
        *anchor = anchor.and_then(|key| map.component(key));
    }
}
