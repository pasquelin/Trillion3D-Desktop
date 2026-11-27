//! The types, the systems and the worlds the tests of the lot L6b share: each attribute of the
//! lot written as a game writes it, so that this file compiling is the compilation that
//! succeeds of each (docs/design/ecs.md amendment 24 point 9).

use t3dd_ecs::query::{AccessMode, QueryState};
use t3dd_ecs::{
    AccessKey, Component, ComponentSet, DeferredWriter, EcsError, Event, EventInbox, EventOutbox,
    GroupKey, NeedBuild, NeedPlan, Query, ReflectedValues, RelationOrder, Resource, ResourceSet,
    ResourceWrite, RollbackCopy, RunCtx, SystemNeed, TestWorld, World, component_set, system,
};
use t3dd_reflect::Reflect;

use crate::machine;

/// The result of a test that may fail on an error of the world.
pub type Outcome = Result<(), Box<dyn std::error::Error>>;

/// A body a client predicts.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "duel.body")]
#[component(predicted)]
pub struct Body {
    pub x: f32,
}

/// The reach of a body, deduced from it: predicted, and of the role `derived`.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "duel.reach")]
#[component(predicted, derived)]
pub struct Reach {
    pub x: f32,
}

/// The health the authority keeps, sent over the network.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "duel.health")]
#[component(replicated)]
pub struct Health(pub u32);

/// A glow of the screen, local to each machine but not of the class `cosmetic`.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "duel.glow")]
pub struct Glow(pub f32);

/// The sway of a cloth: the class B of the animation, local to each machine.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "duel.sway")]
#[component(cosmetic)]
pub struct Sway(pub f32);

/// The cell of an entity: a key that groups the rows of its archetypes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "duel.cell")]
#[component(group_key)]
pub struct Cell(pub u32);

impl GroupKey for Cell {
    fn group_value(&self) -> u128 {
        u128::from(self.0)
    }
}

/// A tether between two entities, many from one source, removed with its target.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "duel.tether")]
#[component(relation(targets = "many", on_target_destroyed = "remove"))]
pub struct Tether;

/// The place of a child among the children of its parent: an ordered link, destroyed with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "duel.child_of")]
#[component(relation(targets = "one", on_target_destroyed = "destroy_source", ordered))]
pub struct ChildOf {
    pub order: u32,
}

impl RelationOrder for ChildOf {
    fn order_key(&self) -> u32 {
        self.order
    }
}

/// What a family served: the step a row was served at, 0 never.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "duel.served")]
pub struct Served(pub u32);

/// The pass of the step an entity was created in.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "duel.born_in")]
pub struct BornIn(pub u32);

/// The components of the tests.
pub static DUEL: ComponentSet = component_set!(
    duel: Body, Reach, Health, Glow, Sway, Cell, Tether, ChildOf, Served, BornIn
);

/// The cursor of a family: the rank of the next row to serve, in the order of the walk.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "duel.cursor")]
#[resource(predicted)]
pub struct Cursor {
    pub next: u32,
    pub step: u32,
}

/// A table a client predicts, of a capacity fixed at its making: copied without allocation.
#[derive(Clone, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "duel.roster")]
#[resource(predicted)]
pub struct Roster {
    pub names: Vec<u32>,
}

impl RollbackCopy for Roster {
    fn copy_into(&self, dst: &mut Self) {
        dst.names.clear();
        dst.names.extend_from_slice(&self.names);
    }
}

/// What the template of the step says of a family (a double of `StepQuota` of `frame.md`):
/// whether it is due at this step, how many units it serves, how many passes it makes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "duel.cadence")]
pub struct Cadence {
    pub due: bool,
    pub quota: u32,
    pub passes: u32,
}

/// The wind the cloths feel: local, written by a system `cosmetic`.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Resource)]
#[reflect(name = "duel.wind")]
pub struct Wind(pub f32);

/// A step heard by the feet: emitted by a system `cosmetic`.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Event)]
#[reflect(name = "duel.footstep")]
pub struct Footstep {
    pub x: f32,
}

/// A burst of an effect: an event of presentation.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Event)]
#[reflect(name = "duel.burst")]
#[event(presentation)]
pub struct Burst {
    pub x: f32,
}

/// The resources and the events of the tests.
pub static DUEL_RESOURCES: ResourceSet = ResourceSet {
    module: "duel",
    resources: &[
        <Cursor as Resource>::DECL,
        <Roster as Resource>::DECL,
        <Cadence as Resource>::DECL,
        <Wind as Resource>::DECL,
    ],
    events: &[<Footstep as Event>::DECL, <Burst as Event>::DECL],
};

/// The quota of a family at a pass, a double of `StepQuota` of `frame.md`: its gate is shut off
/// the cadence, for a quota of zero, and for a pass the step does not make.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Quota {
    pub units: u32,
    pub pass: u32,
}

/// What a quota keeps: the pass its node was built for.
pub struct QuotaNeed {
    pass: u32,
}

impl SystemNeed for Quota {
    type State = QuotaNeed;
    type Item<'a, 'b>
        = Quota
    where
        'b: 'a;

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::State, EcsError> {
        let key = need
            .types()
            .resources()
            .key_of::<Cadence>()
            .ok_or(EcsError::UnknownType)?;
        need.accesses()
            .push(AccessKey::Resource(key), AccessMode::Read);
        Ok(QuotaNeed { pass: need.pass() })
    }

    fn gate(state: &Self::State, plan: &NeedPlan<'_>) -> bool {
        plan.share()
            .resource_read::<Cadence>()
            .is_ok_and(|cadence| cadence.due && cadence.quota > 0 && state.pass < cadence.passes)
    }

    fn fetch<'a, 'c: 'a, 'b: 'c>(
        state: &'a Self::State,
        ctx: &'a RunCtx<'c, 'b>,
    ) -> Result<Self::Item<'a, 'b>, EcsError> {
        let cadence = ctx.share().resource_read::<Cadence>()?;
        Ok(Quota {
            units: cadence.quota,
            pass: state.pass,
        })
    }
}

/// Moves each body a step: predicted.
#[system(module = "duel", predicted)]
pub fn swing(mut bodies: Query<'_, &mut Body>) -> Result<(), EcsError> {
    bodies.for_each(|mut body| body.x += 1.0)
}

/// Deduces the reach of each body: predicted and derived, never filtered by entity.
#[system(module = "duel", predicted, derived)]
pub fn stretch(mut reaches: Query<'_, (&mut Reach, &Body)>) -> Result<(), EcsError> {
    reaches.for_each(|(mut reach, body)| reach.x = body.x + 1.0)
}

/// Sways each cloth after its body: cosmetic, and says each step it hears.
#[system(module = "duel", cosmetic)]
pub fn sway(
    mut cloths: Query<'_, (&mut Sway, &Body)>,
    mut steps: EventOutbox<'_, '_, Footstep>,
) -> Result<(), EcsError> {
    cloths.for_each(|(mut sway, body)| {
        sway.0 = body.x;
        steps.send(Footstep { x: body.x });
    })
}

/// Heals each entity: a system of the authority (it writes a type `replicated`).
#[system(module = "duel", always)]
pub fn heal(mut healths: Query<'_, &mut Health>) -> Result<(), EcsError> {
    healths.for_each(|mut health| health.0 += 1)
}

/// Makes each screen glow: local, it runs wherever the authority is.
#[system(module = "duel", always)]
pub fn glow(mut glows: Query<'_, &mut Glow>) -> Result<(), EcsError> {
    glows.for_each(|mut glow| glow.0 += 1.0)
}

/// Creates the bodies of a wave and destroys the bodies past the limit: predicted, it says
/// what it touches.
#[system(module = "duel", predicted, touches(Body, BornIn), destroys_with(Body))]
pub fn wave(bodies: Query<'_, &Body>, deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    let mut bodies = bodies;
    bodies.for_each(|_| ())?;
    deferred.create(&mut ReflectedValues(&[(Body::DECL, &Body { x: 0.0 })]));
    Ok(())
}

/// A pass of an exclusive system that rewinds with the world: predicted, it says what it
/// touches.
#[system(module = "duel", exclusive, predicted, touches(Body))]
pub fn pace(_world: &mut World) -> Result<(), EcsError> {
    Ok(())
}

/// An exclusive system that is not predicted: one of the authority, since what it writes is not
/// declared.
#[system(module = "duel", exclusive)]
pub fn herd(_world: &mut World) -> Result<(), EcsError> {
    Ok(())
}

/// Creates an entity of a replicated type at each run, without saying what it touches: one of
/// the authority.
#[system(module = "duel", always)]
pub fn breed(deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    deferred.create(&mut ReflectedValues(&[(Health::DECL, &Health(1))]));
    Ok(())
}

/// Creates an entity of a replicated type at each run, saying so: one of the authority.
#[system(module = "duel", always, touches(Health))]
pub fn breed_said(deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    deferred.create(&mut ReflectedValues(&[(Health::DECL, &Health(1))]));
    Ok(())
}

/// Creates an entity of a local type at each run, saying it touches no replicated type: it runs
/// wherever the authority is.
#[system(module = "duel", always, touches(Glow))]
pub fn sparkle(deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    deferred.create(&mut ReflectedValues(&[(Glow::DECL, &Glow(0.0))]));
    Ok(())
}

/// Takes the deferred writer and says it touches no type: it runs wherever the authority is.
#[system(module = "duel", always, touches())]
pub fn hold(deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    let _ = deferred;
    Ok(())
}

/// Blows the wind: cosmetic.
#[system(module = "duel", cosmetic, always)]
pub fn gust(mut wind: ResourceWrite<'_, Wind>) -> Result<(), EcsError> {
    wind.0 += 1.0;
    Ok(())
}

/// Leans each body in the wind though predicted: refused when its graph is checked with the
/// system `cosmetic` that writes the wind.
#[system(module = "duel", predicted)]
pub fn lean(wind: t3dd_ecs::ResourceRead<'_, Wind>) -> Result<(), EcsError> {
    let _ = wind.0;
    Ok(())
}

/// Moves the cursor of a family though cosmetic: refused when it is built (the cursor is
/// predicted).
#[system(module = "duel", cosmetic)]
pub fn scatter(mut cursor: ResourceWrite<'_, Cursor>) -> Result<(), EcsError> {
    cursor.next += 1;
    Ok(())
}

/// Serves rows of its quota in the order of the walk, from its cursor, each marked with the
/// step it was served at: a family of a cadence and a budget.
#[system(module = "duel", family = "duel_serve", always)]
pub fn serve(
    quota: Quota,
    mut cursor: ResourceWrite<'_, Cursor>,
    mut rows: Query<'_, &mut Served>,
) -> Result<(), EcsError> {
    let start = cursor.next;
    let end = start.saturating_add(quota.units);
    let step = cursor.step.saturating_add(1);
    let mut rank = 0_u32;
    let mut walked = 0_u32;
    rows.for_each(|mut served| {
        if (start..end).contains(&rank) {
            served.0 = step;
        }
        rank += 1;
        walked += 1;
    })?;
    // What did not fit waits for the next step; past the last row, the walk starts again.
    cursor.next = if end >= walked { 0 } else { end };
    cursor.step = step;
    Ok(())
}

/// Moves each body one step further at each pass, and creates a body born in its pass: the
/// passes of a family of several passes per step.
#[system(module = "duel", family = "duel_settle", always)]
pub fn settle(
    quota: Quota,
    mut bodies: Query<'_, &mut Body>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    bodies.for_each(|mut body| body.x += 1.0)?;
    deferred.create(&mut ReflectedValues(&[
        (Body::DECL, &Body { x: 0.0 }),
        (BornIn::DECL, &BornIn(quota.pass)),
    ]));
    Ok(())
}

/// An exclusive system declared in a family: refused when it is built.
#[system(module = "duel", exclusive, family = "duel_tidy")]
pub fn tidy(_world: &mut World) -> Result<(), EcsError> {
    Ok(())
}

/// Reads the sway of the cloths though predicted: refused when it is built.
#[system(module = "duel", predicted)]
pub fn peek(cloths: Query<'_, &Sway>) -> Result<(), EcsError> {
    let _ = cloths;
    Ok(())
}

/// Writes the bodies though cosmetic: refused when it is built.
#[system(module = "duel", cosmetic)]
pub fn ripple(mut bodies: Query<'_, &mut Body>) -> Result<(), EcsError> {
    bodies.for_each(|mut body| body.x += 0.5)
}

/// Writes the bodies though derived: refused when it is built.
#[system(module = "duel", derived)]
pub fn bend(mut bodies: Query<'_, &mut Body>) -> Result<(), EcsError> {
    bodies.for_each(|mut body| body.x -= 0.5)
}

/// Hears the steps of the feet though predicted: refused when its graph is compiled with the
/// system `cosmetic` that emits them.
#[system(module = "duel", predicted)]
pub fn listen(mut steps: EventInbox<'_, Footstep>) -> Result<(), EcsError> {
    steps.for_each(|_| ());
    Ok(())
}

/// Says a burst at each body: an event of presentation, which a system `predicted` emits.
#[system(module = "duel", predicted)]
pub fn burst(
    bodies: Query<'_, &Body>,
    mut bursts: EventOutbox<'_, '_, Burst>,
) -> Result<(), EcsError> {
    let mut bodies = bodies;
    bodies.for_each(|body| bursts.send(Burst { x: body.x }))
}

/// The rules of the tests: chunks of one page, of one row at least.
pub fn rules() -> t3dd_ecs::EcsRules {
    machine::rules_with_chunk(1024, 1)
}

/// A world of the types of the tests, made with `rules`, its resources placed.
pub fn duel_with(rules: &t3dd_ecs::EcsRules) -> Result<TestWorld, EcsError> {
    let mut world = TestWorld::new(&[&DUEL], &[&DUEL_RESOURCES], rules)?;
    world.insert_resource(Cursor::default())?;
    world.insert_resource(Wind::default())?;
    world.insert_resource(Cadence {
        due: true,
        quota: 1,
        passes: 1,
    })?;
    Ok(world)
}

/// A world of the types of the tests, of the rules of the tests.
pub fn duel() -> Result<TestWorld, EcsError> {
    duel_with(&rules())
}

/// Creates `count` entities of the values `values` in `world`.
pub fn create(
    world: &mut World,
    count: u32,
    values: &[(&'static t3dd_ecs::ComponentDecl, &dyn Reflect)],
) -> Result<Vec<t3dd_ecs::EntityHandle>, EcsError> {
    (0..count)
        .map(|_| world.create_now(&mut ReflectedValues(values)))
        .collect()
}

/// The values of `T` in `world`, in the order of a walk.
pub fn values<T: Component + Copy>(world: &mut World) -> Result<Vec<T>, EcsError> {
    let mut all = QueryState::<&T>::new(world.types())?;
    let mut found = Vec::new();
    world
        .query(&mut all, t3dd_ecs::change::WorldVersion(0))?
        .for_each(|value| found.push(*value))?;
    Ok(found)
}

/// Sets the cadence of the families of `world`.
pub fn set_cadence(world: &mut World, cadence: Cadence) -> Result<(), EcsError> {
    *world.resource_mut::<Cadence>()? = cadence;
    Ok(())
}
