//! The types, the systems and the worlds the tests of the lot L6b share: each attribute of the
//! lot written as a game writes it, so that this file compiling is the compilation that
//! succeeds of each (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/006-systemes-ressources-et-couts.md amendment 24 point 9).

use core::marker::PhantomData;

use t3dd_ecs::query::{AccessMode, QueryState, RowsChanged, With, Without};
use t3dd_ecs::{
    AccessKey, BuiltSystem, Component, ComponentSet, DeferredWriter, EcsError, Event, EventInbox,
    EventOutbox, GroupKey, NeedBuild, NeedPlan, Query, ReflectedValues, RelationOrder, Resource,
    ResourceRead, ResourceSet, ResourceWrite, RollbackCopy, RunCtx, SystemClasses, SystemDecl,
    SystemNeed, SystemSetup, TestWorld, World, component_set, system,
};
use t3dd_reflect::Reflect;

pub use crate::page_rules::page_rules;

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

/// A wall of the scenery: no one predicts it, no one sends it.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "duel.wall")]
pub struct Wall {
    pub x: f32,
}

/// The mark of a body a client does not predict this step (its switch `Predicted` off).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "duel.idle")]
pub struct Idle(pub u8);

/// Marks of the tests, nine, each its own type: what a filter tests.
macro_rules! gauges {
    ($($name:ident $stable:literal),+) => {
        $(
            /// A mark a filter tests.
            #[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
            #[reflect(name = $stable)]
            pub struct $name(pub u8);
        )+
    };
}

gauges!(
    Gauge0 "duel.gauge0", Gauge1 "duel.gauge1", Gauge2 "duel.gauge2", Gauge3 "duel.gauge3",
    Gauge4 "duel.gauge4", Gauge5 "duel.gauge5", Gauge6 "duel.gauge6", Gauge7 "duel.gauge7",
    Gauge8 "duel.gauge8"
);

/// The components of the tests.
pub static DUEL: ComponentSet = component_set!(
    duel: Body, Reach, Health, Glow, Sway, Cell, Tether, ChildOf, Served, BornIn, Wall, Idle,
    Gauge0, Gauge1, Gauge2, Gauge3, Gauge4, Gauge5, Gauge6, Gauge7, Gauge8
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

/// What the template of the step says of a family (a double of `StepQuota` of `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`):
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

/// What a system `predicted` saw of the world it does not predict, at its last run.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "duel.probe")]
pub struct Probe {
    /// The walls and the healths it read.
    pub seen: u32,
    /// The players received it read again by their handles.
    pub found: u32,
    /// The entities it read whose write by handle was refused, the switch `Predicted` named.
    pub refused: u32,
}

/// What each pass of a family saw: its rank, and the place of the first body it read.
#[derive(Clone, PartialEq, Debug, Default, Reflect, Resource)]
#[reflect(name = "duel.trail")]
pub struct Trail {
    pub passes: Vec<u32>,
    pub places: Vec<f32>,
}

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
        <Probe as Resource>::DECL,
        <Trail as Resource>::DECL,
    ],
    events: &[<Footstep as Event>::DECL, <Burst as Event>::DECL],
};

/// The quota of a family at a pass, a double of `StepQuota` of `docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`: its gate is shut off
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

/// Creates the bodies of a wave, one at the first row of each block, the row said by the walk
/// (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md amendment 35 point 1): predicted, it says what it touches and what the
/// entities it destroys have (built only, never run).
#[system(module = "duel", predicted, touches(Body, BornIn), destroys_with(Body))]
pub fn wave(
    mut bodies: Query<'_, &Body>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    let mut first = true;
    bodies.for_each(|_| {
        if core::mem::take(&mut first) {
            deferred.create(&mut ReflectedValues(&[(Body::DECL, &Body { x: 0.0 })]));
        }
    })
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
    breed_one(deferred)
}

/// Creates an entity of a replicated type at each run, saying so: one of the authority.
#[system(module = "duel", always, touches(Health))]
pub fn breed_said(deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    breed_one(deferred)
}

/// Creates one entity of a replicated type: the work of `breed` and of `breed_said`.
fn breed_one(deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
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
pub fn hold(_deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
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
pub fn lean(_wind: ResourceRead<'_, Wind>) -> Result<(), EcsError> {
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
    rows.for_each(|mut served| {
        if (start..end).contains(&rank) {
            served.0 = step;
        }
        rank += 1;
    })?;
    // What did not fit waits for the next step; past the last row, the walk starts again.
    cursor.next = if end >= rank { 0 } else { end };
    cursor.step = step;
    Ok(())
}

/// Moves each body one step further at each pass, and creates a body born in its pass at the
/// first row of each block, the row said by the walk (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/005-changements-de-structure-differes.md amendment 35 point
/// 1): the passes of a family of several passes per step.
#[system(module = "duel", family = "duel_settle", always)]
pub fn settle(
    quota: Quota,
    mut bodies: Query<'_, &mut Body>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    let mut first = true;
    bodies.for_each(|mut body| {
        body.x += 1.0;
        if core::mem::take(&mut first) {
            deferred.create(&mut ReflectedValues(&[
                (Body::DECL, &Body { x: 0.0 }),
                (BornIn::DECL, &BornIn(quota.pass)),
            ]));
        }
    })
}

/// Reads the bodies a pass of the family `settle` moved, only when they changed since its own
/// last run (not `always`): what each pass saw.
#[system(module = "duel", family = "duel_settle")]
pub fn trace(
    quota: Quota,
    mut bodies: Query<'_, &Body, RowsChanged<Body>>,
    mut trail: ResourceWrite<'_, Trail>,
) -> Result<(), EcsError> {
    let mut first = None;
    bodies.for_each(|body| {
        first.get_or_insert(body.x);
    })?;
    if let Some(place) = first {
        trail.passes.push(quota.pass);
        trail.places.push(place);
    }
    Ok(())
}

/// Counts the rows of the family `serve`, behind its quota, only when they changed (not
/// `always`): the gate read before the versions.
#[system(module = "duel", family = "duel_serve")]
pub fn tally(_quota: Quota, mut rows: Query<'_, &Served>) -> Result<(), EcsError> {
    rows.for_each(|_| ())
}

/// Moves each body it writes to the count of what it reads of the world it does not predict
/// (the walls, the healths of the players received), and tries to write by handle the bodies it
/// reads that are not predicted here: predicted.
#[system(module = "duel", predicted, always)]
pub fn bump(
    mut bodies: Query<'_, &mut Body>,
    mut walls: Query<'_, &Wall>,
    mut healths: Query<'_, &Health>,
    mut idle: Query<'_, &Idle>,
    mut probe: ResourceWrite<'_, Probe>,
) -> Result<(), EcsError> {
    let mut seen = 0_u32;
    walls.for_each(|_| seen += 1)?;
    let mut received = Vec::new();
    healths.for_each_chunk(|view| received.extend_from_slice(view.entities()))?;
    seen += u32::try_from(received.len()).map_err(|_| EcsError::Full)?;
    let mut found = 0_u32;
    for &entity in &received {
        found += u32::from(healths.get(entity).is_ok());
    }
    let mut others = received;
    idle.for_each_chunk(|view| others.extend_from_slice(view.entities()))?;
    let mut refused = 0_u32;
    for entity in others {
        let written = bodies.get_mut(entity, |_| ());
        if matches!(
            written,
            Err(EcsError::QueryRefused {
                ty: "identity.predicted",
                ..
            })
        ) {
            refused += 1;
        }
    }
    let place = f32::from(t3dd_base::saturated_u16_of_u32(seen));
    bodies.for_each(|mut body| body.x = place)?;
    probe.seen = seen;
    probe.found = found;
    probe.refused = refused;
    Ok(())
}

/// Records changes, cosmetic, without saying what it touches: refused when it is built.
#[system(module = "duel", cosmetic, always)]
pub fn shed(_deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    Ok(())
}

/// Records changes, cosmetic, saying what it touches but not what it destroys: refused when it
/// is built.
#[system(module = "duel", cosmetic, always, touches(Sway))]
pub fn shed_sway(_deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    Ok(())
}

/// Creates a sway at each run, cosmetic, saying so, and that it destroys none: admitted.
#[system(module = "duel", cosmetic, always, touches(Sway), destroys_with())]
pub fn fray(deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    deferred.create(&mut ReflectedValues(&[(Sway::DECL, &Sway(1.0))]));
    Ok(())
}

/// Takes the writer, cosmetic, saying it touches and destroys nothing: admitted.
#[system(module = "duel", cosmetic, always, touches(), destroys_with())]
pub fn still(_deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    Ok(())
}

/// Destroys entities that carry a sway, cosmetic, saying so: admitted.
#[system(module = "duel", cosmetic, always, touches(), destroys_with(Sway))]
pub fn unravel(_deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    Ok(())
}

/// Records changes, derived, without saying what it touches: refused when it is built.
#[system(module = "duel", derived, always)]
pub fn sprout(_deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    Ok(())
}

/// Records changes, derived, saying what it touches but not what it destroys: refused.
#[system(module = "duel", derived, always, touches(Reach))]
pub fn sprout_reach(_deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    Ok(())
}

/// Creates a reach at each run, derived, saying so, and that it destroys none: admitted.
#[system(module = "duel", derived, always, touches(Reach), destroys_with())]
pub fn reckon(deferred: &mut DeferredWriter<'_>) -> Result<(), EcsError> {
    deferred.create(&mut ReflectedValues(&[(Reach::DECL, &Reach { x: 1.0 })]));
    Ok(())
}

/// Writes the glows though cosmetic: a local type, not `cosmetic`, refused when it is built.
#[system(module = "duel", cosmetic)]
pub fn glimmer(mut glows: Query<'_, &mut Glow>) -> Result<(), EcsError> {
    glows.for_each(|mut glow| glow.0 += 1.0)
}

/// Moves the bodies without a sway though predicted: refused (its rows depend on a type
/// `cosmetic`).
#[system(module = "duel", predicted)]
pub fn hide(mut bodies: Query<'_, &mut Body, Without<Sway>>) -> Result<(), EcsError> {
    bodies.for_each(|mut body| body.x += 1.0)
}

/// Moves the bodies with a sway though predicted: refused.
#[system(module = "duel", predicted)]
pub fn show(mut bodies: Query<'_, &mut Body, With<Sway>>) -> Result<(), EcsError> {
    bodies.for_each(|mut body| body.x += 1.0)
}

/// Moves the bodies whose sway changed though predicted: refused.
#[system(module = "duel", predicted)]
pub fn flutter(mut bodies: Query<'_, &mut Body, RowsChanged<Sway>>) -> Result<(), EcsError> {
    bodies.for_each(|mut body| body.x += 1.0)
}

/// Moves the bodies without a glow: predicted, admitted (the glow is not `cosmetic`).
#[system(module = "duel", predicted)]
pub fn dim(mut bodies: Query<'_, &mut Body, Without<Glow>>) -> Result<(), EcsError> {
    bodies.for_each(|mut body| body.x += 1.0)
}

/// Sways the cloths of no body: cosmetic, admitted (a system `cosmetic` filters on what it
/// likes).
#[system(module = "duel", cosmetic)]
pub fn loose(mut cloths: Query<'_, &mut Sway, Without<Body>>) -> Result<(), EcsError> {
    cloths.for_each(|mut sway| sway.0 += 1.0)
}

/// The eight filters of an author, of eight types the query does not read.
pub type EightGauges = (
    RowsChanged<Gauge0>,
    RowsChanged<Gauge1>,
    RowsChanged<Gauge2>,
    RowsChanged<Gauge3>,
    RowsChanged<Gauge4>,
    RowsChanged<Gauge5>,
    RowsChanged<Gauge6>,
    RowsChanged<Gauge7>,
);

/// The eight marks `GAUGE` tests, each written.
pub type EightMarks<'w> = Query<
    'w,
    (
        &'w mut Gauge0,
        &'w mut Gauge1,
        &'w mut Gauge2,
        &'w mut Gauge3,
        &'w mut Gauge4,
        &'w mut Gauge5,
        &'w mut Gauge6,
        &'w mut Gauge7,
    ),
>;

/// Raises the eight marks of every entity that has them: what makes them changed for
/// `GAUGE`.
#[system(module = "duel", always)]
pub fn mark(mut marks: EightMarks<'_>) -> Result<(), EcsError> {
    marks.for_each(|(mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h)| {
        a.0 += 1;
        b.0 += 1;
        c.0 += 1;
        d.0 += 1;
        e.0 += 1;
        f.0 += 1;
        g.0 += 1;
        h.0 += 1;
    })
}

/// Moves the bodies eight filters keep: predicted, admitted everywhere.
#[system(module = "duel", predicted)]
pub fn gauge(mut bodies: Query<'_, &mut Body, EightGauges>) -> Result<(), EcsError> {
    bodies.for_each(|mut body| body.x += 1.0)
}

/// Moves the bodies nine filters keep: predicted, refused everywhere alike.
#[system(module = "duel", predicted)]
pub fn overgauge(
    mut bodies: Query<'_, &mut Body, (EightGauges, RowsChanged<Gauge8>)>,
) -> Result<(), EcsError> {
    bodies.for_each(|mut body| body.x += 1.0)
}

/// A declaration written by hand, as a game may write one without the derivation: what it
/// holds, read by the body of `Hand`.
pub trait Declared: Send + Sync + 'static {
    /// The declaration.
    fn decl() -> &'static SystemDecl;
}

/// The body of a system declared by hand, that does nothing: built from the declaration `D`
/// says, taking the deferred writer when `WRITER` says so.
pub struct Hand<D, const WRITER: bool>(PhantomData<fn() -> D>);

impl<D: Declared, const WRITER: bool> t3dd_ecs::__support::SystemBody for Hand<D, WRITER> {
    type States = ();

    fn decl() -> &'static SystemDecl {
        D::decl()
    }

    fn build(need: &mut NeedBuild<'_>) -> Result<Self::States, EcsError> {
        if WRITER {
            <&'static mut DeferredWriter<'static> as SystemNeed>::build(need)?;
        }
        Ok(())
    }

    fn plan(_states: &mut Self::States, _plan: &mut NeedPlan<'_>) -> Result<(), EcsError> {
        Ok(())
    }

    fn gate(_states: &Self::States, _plan: &NeedPlan<'_>) -> bool {
        true
    }

    fn run(_states: &Self::States, _ctx: &RunCtx<'_, '_>) -> Result<(), EcsError> {
        Ok(())
    }
}

/// A system declared by hand: its static `$decl`, the type `$body` that names it, its stable
/// name, whether it takes the deferred writer, its classes, what it touches and what the
/// entities it destroys carry.
macro_rules! by_hand {
    (
        $(#[$doc:meta])*
        $decl:ident, $body:ident, $name:literal, writer: $writer:literal,
        cosmetic: $cosmetic:literal, derived: $derived:literal,
        touches: $touches:expr, destroys_with: $destroys:expr
    ) => {
        $(#[$doc])*
        pub static $decl: SystemDecl = SystemDecl {
            name: $name,
            module: "duel",
            build: t3dd_ecs::__support::build_system::<Hand<$body, $writer>>,
            exclusive: false,
            always: true,
            order: &[],
            phase: None,
            classes: SystemClasses {
                predicted: false,
                cosmetic: $cosmetic,
                derived: $derived,
            },
            family: None,
            touches: $touches,
            destroys_with: $destroys,
            passes: None,
        };

        /// What the declaration by hand of the same name is.
        pub struct $body;

        impl Declared for $body {
            fn decl() -> &'static SystemDecl {
                &$decl
            }
        }
    };
}

by_hand!(
    /// Cosmetic, the writer, touching a local type that is not `cosmetic`.
    SHED_GLOW, ShedGlow, "duel.shed_glow", writer: true, cosmetic: true, derived: false,
    touches: Some(&[<Glow as Component>::DECL]), destroys_with: Some(&[])
);
by_hand!(
    /// Cosmetic, the writer, touching a replicated type.
    SHED_HEALTH, ShedHealth, "duel.shed_health", writer: true, cosmetic: true, derived: false,
    touches: Some(&[<Health as Component>::DECL]), destroys_with: Some(&[])
);
by_hand!(
    /// Cosmetic, the writer, touching a type of its class then one of another.
    SHED_MIXED, ShedMixed, "duel.shed_mixed", writer: true, cosmetic: true, derived: false,
    touches: Some(&[<Sway as Component>::DECL, <Glow as Component>::DECL]),
    destroys_with: Some(&[])
);
by_hand!(
    /// Cosmetic, the writer, touching nothing, destroying entities that carry a replicated type.
    FADE_HEALTH, FadeHealth, "duel.fade_health", writer: true, cosmetic: true, derived: false,
    touches: Some(&[]), destroys_with: Some(&[<Health as Component>::DECL])
);
by_hand!(
    /// Cosmetic, without the writer, saying it touches a replicated type.
    TINT_HEALTH, TintHealth, "duel.tint_health", writer: false, cosmetic: true, derived: false,
    touches: Some(&[<Health as Component>::DECL]), destroys_with: None
);
by_hand!(
    /// Derived, the writer, touching a type that is not `derived`.
    SPROUT_BODY, SproutBody, "duel.sprout_body", writer: true, cosmetic: false, derived: true,
    touches: Some(&[<Body as Component>::DECL]), destroys_with: Some(&[])
);
by_hand!(
    /// Derived, the writer, destroying entities that carry a type that is not `derived`.
    WITHER_BODY, WitherBody, "duel.wither_body", writer: true, cosmetic: false, derived: true,
    touches: Some(&[]), destroys_with: Some(&[<Body as Component>::DECL])
);

/// An exclusive system declared in a family, written by hand (the derivation refuses it on
/// `family`): refused when it is built.
pub static TIDY: SystemDecl = SystemDecl {
    build: build_tidy,
    ..t3dd_ecs::test_support::system_by_hand(("duel.tidy", "duel"), true, Some("duel_tidy"), None)
};

/// The build of `TIDY`.
fn build_tidy(setup: &SystemSetup<'_>) -> Result<BuiltSystem, EcsError> {
    t3dd_ecs::__support::build_exclusive(setup, &TIDY, tidy)
}

/// What `TIDY` runs.
fn tidy(_world: &mut World) -> Result<(), EcsError> {
    Ok(())
}

/// Reads the sway of the cloths though predicted: refused when it is built.
#[system(module = "duel", predicted)]
pub fn peek(_cloths: Query<'_, &Sway>) -> Result<(), EcsError> {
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
    mut bodies: Query<'_, &Body>,
    mut bursts: EventOutbox<'_, '_, Burst>,
) -> Result<(), EcsError> {
    bodies.for_each(|body| bursts.send(Burst { x: body.x }))
}

/// A world of the types of the tests, made with `rules`, its resources placed.
pub fn duel_with(rules: &t3dd_ecs::EcsRules) -> Result<TestWorld, EcsError> {
    let mut world = TestWorld::new(&[&DUEL], &[&DUEL_RESOURCES], rules)?;
    world.insert_resource(Cursor::default())?;
    world.insert_resource(Wind::default())?;
    world.insert_resource(Probe::default())?;
    world.insert_resource(Trail::default())?;
    world.insert_resource(Cadence {
        due: true,
        quota: 1,
        passes: 1,
    })?;
    Ok(world)
}

/// A world of the types of the tests, of the rules of the tests.
pub fn duel() -> Result<TestWorld, EcsError> {
    duel_with(&page_rules())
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
