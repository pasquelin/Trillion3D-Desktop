//! The demonstration of the world, written as the module of the game of the example (`demo`,
//! docs/design/core.md amendment 49 point 4; docs/design/ecs.md amendment 44 point 9): a swarm of
//! movers born at each step, moved by their velocity and gone at the end of their span, and the
//! game action `demo.move`, which gives a mover a new velocity.
//!
//! Everything the swarm is made of is predicted (DEC-136), so that the example goes back and plays
//! its steps again: its types (`Velocity`, `Lifespan`, the placement of the engine), its rules
//! (`DemoRules`) and its systems. The systems that change the structure say what they touch
//! (`touches`, `destroys_with`). The draws are those of the world's generator, a function of the
//! step and of the rank of the mover: a step played again draws the same movers. The span is an
//! absolute step, written once at the birth, so that no system writes a mover only to age it.
//!
//! The rules come from the settings `demo.*`, of the class `simulation`, by world: the system
//! `demo.take_rules` reads the copy of the world at the step its version is applied, and only
//! then writes the resource the other systems read.

use t3dd_base::{EngineError, ModuleName};
use t3dd_ecs::spatial::{GlobalPlacement, Placement};
use t3dd_ecs::{
    Component, ComponentSet, DeferredWriter, EcsError, Query, Random, ReflectedValues, Resource,
    ResourceRead, ResourceSet, SystemDecl, World, component_set, system,
};
use t3dd_frame::clock::SimClock;
use t3dd_math::{Vec3, WorldPosition};
use t3dd_module::{
    HeldResource, ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule,
    RunningModule, ServiceContext, StartOutput, StopContext,
};
use t3dd_reflect::Reflect;
use t3dd_settings::Settings;

/// Fixed (format): the name of the module of the game, the domain of its commands and of its
/// settings.
pub const MODULE_NAME: ModuleName = ModuleName("demo");

/// Setting bound (demo.spawn_per_step): the most movers born at one step.
pub const SPAWN_PER_STEP_MOST: u32 = 4096;

/// Setting bound (demo.lifespan_steps): the fewest steps a mover lives.
pub const LIFESPAN_STEPS_LEAST: u32 = 1;

/// Setting bound (demo.lifespan_steps): the most steps a mover lives.
pub const LIFESPAN_STEPS_MOST: u32 = 1_000_000;

/// Setting bound (demo.speed_m_per_s): the fastest a mover is born, on each axis.
pub const SPEED_MOST: f32 = 1000.0;

/// Fixed (format): the key of the draws of the births, the bytes of `demospwn`: a stream of the
/// world's generator of its own, which no other draw of the game takes.
const BIRTH_DRAWS: u64 = u64::from_be_bytes(*b"demospwn");

/// Fixed (math): the width of the range `[-1, 1)` a draw in `[0, 1)` is stretched to.
const SIGNED_WIDTH: f32 = 2.0;

/// The settings `demo.*`: how many movers are born, how long they live and how fast they go.
/// Of the class `simulation`, by world: they change what the world becomes, so a pair of tracks
/// imposes them and a replay takes them from its record.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "demo.settings", version = 1, default)]
#[settings(domain = "demo", group = none)]
pub struct DemoSettings {
    /// The movers born at each step.
    #[reflect(range(0..=SPAWN_PER_STEP_MOST), unit = "count(entities)")]
    #[setting(default = 16, machine = none,
              origin = "reasoning: sixteen births a step keep a few thousand movers alive at the default span, enough for the systems to run in several blocks without a measure being needed",
              scope = track, simulation, sources = "project, scene, session", writer = author,
              takes_effect = next_boundary)]
    pub spawn_per_step: u32,

    /// The steps a mover lives, from the step of its birth.
    #[reflect(range(LIFESPAN_STEPS_LEAST..=LIFESPAN_STEPS_MOST), unit = "ticks")]
    #[setting(default = 240, machine = none,
              origin = "reasoning: two seconds at the default rate of 120 steps a second, so that a mover is seen to cross the view before it goes",
              scope = track, simulation, sources = "project, scene, session", writer = author,
              takes_effect = next_boundary)]
    pub lifespan_steps: u32,

    /// The fastest a mover is born on each axis: each axis of its velocity is drawn between the
    /// opposite of this and this.
    #[reflect(range(0.0..=SPEED_MOST), unit = "m/s")]
    #[setting(default = 2.0, machine = none,
              origin = "reasoning: a walk on each axis, so that the movers stay within a few metres of their birth over their span",
              scope = track, simulation, sources = "project, scene, session", writer = author,
              takes_effect = next_boundary)]
    pub speed_m_per_s: f32,
}

/// The velocity of a mover, in metres per second, in the axes of the world.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "demo.velocity", version = 1, default)]
#[component(predicted)]
pub struct Velocity {
    /// Metres per second on each axis.
    pub metres_per_second: Vec3,
}

/// The step at which a mover ends: written once, at its birth.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "demo.lifespan", version = 1, default)]
#[component(predicted)]
pub struct Lifespan {
    /// The first step it does not live through.
    pub ends_at_tick: u64,
}

/// The rules of the swarm, as the systems read them: the settings `demo.*` of the world, and
/// the version of its copy they were taken at.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Resource)]
#[reflect(name = "demo.rules", version = 1, default)]
#[resource(predicted)]
pub struct DemoRules {
    /// The movers born at each step.
    pub spawn_per_step: u32,
    /// The steps a mover lives.
    pub lifespan_steps: u32,
    /// The fastest a mover is born on each axis, in metres per second.
    pub speed_m_per_s: f32,
    /// The version of the copy of the settings these were taken at; `None` before any copy
    /// was read.
    #[reflect(read_only)]
    pub taken_at: Option<u64>,
}

impl DemoRules {
    /// The rules of `settings`, taken at the version `taken_at` of their copy.
    pub fn of(settings: &DemoSettings, taken_at: Option<u64>) -> Self {
        Self {
            spawn_per_step: settings.spawn_per_step,
            lifespan_steps: settings.lifespan_steps,
            speed_m_per_s: settings.speed_m_per_s,
            taken_at,
        }
    }

    /// The rules of the copy of the settings `demo.*` that `world` holds, with its version;
    /// `None` when the world holds no copy of them.
    ///
    /// # Errors
    ///
    /// The copies are being written (`Busy`).
    pub fn of_world(world: &World) -> Result<Option<Self>, EcsError> {
        let Some(version) = world.settings_version(DemoSettings::DECL)? else {
            return Ok(None);
        };
        let mut rules = None;
        world.with_settings(DemoSettings::DECL, &mut |copy, _| {
            rules = t3dd_reflect::value_as::<DemoSettings>(copy)
                .map(|settings| Self::of(settings, Some(version.0)));
        })?;
        Ok(rules)
    }
}

/// The types of the module.
pub(crate) static DEMO_COMPONENTS: ComponentSet = component_set!(demo: Velocity, Lifespan);

/// The resources of the module.
pub(crate) static DEMO_RESOURCES: ResourceSet = ResourceSet {
    module: MODULE_NAME.0,
    resources: &[DemoRules::DECL],
    events: &[],
};

/// The name of the rules, as the installation registers them.
const RULES_RESOURCE: &str = <DemoRules as Resource>::DECL.desc.stable_name;

/// Takes the rules from the copy of the settings of the world when its version moved: one read
/// of a version at each step, the copy read and the resource written only after a change. At
/// the step a version is applied, before any system reads the rules.
#[system(module = "demo", exclusive, predicted)]
pub fn take_rules(world: &mut World) -> Result<(), EcsError> {
    let Some(version) = world.settings_version(DemoSettings::DECL)? else {
        return Ok(());
    };
    if world.resource::<DemoRules>()?.taken_at == Some(version.0) {
        return Ok(());
    }
    if let Some(rules) = DemoRules::of_world(world)? {
        *world.resource_mut::<DemoRules>()? = rules;
    }
    Ok(())
}

/// The births of the step: `spawn_per_step` movers at the origin of the world, each with a
/// velocity drawn on each axis and the step it ends at. The draws are those of the world's
/// generator for the step and the rank of the birth: the same in a step played again.
#[system(
    module = "demo",
    predicted,
    after = "demo.take_rules",
    touches(Placement, GlobalPlacement, Velocity, Lifespan),
    destroys_with()
)]
pub fn spawn(
    rules: ResourceRead<'_, DemoRules>,
    clock: ResourceRead<'_, SimClock>,
    random: Random<'_>,
    deferred: &mut DeferredWriter<'_>,
) {
    let ends_at_tick = clock.tick.0.saturating_add(u64::from(rules.lifespan_steps));
    for rank in 0..rules.spawn_per_step {
        let [x, y, z, _] = random.draw(BIRTH_DRAWS, clock.tick, rank);
        let velocity = Velocity {
            metres_per_second: Vec3::new(signed(x), signed(y), signed(z)) * rules.speed_m_per_s,
        };
        let _born = deferred.create(&mut ReflectedValues(&[
            (Placement::DECL, &Placement::default()),
            (Velocity::DECL, &velocity),
            (Lifespan::DECL, &Lifespan { ends_at_tick }),
        ]));
    }
}

/// A draw in `[-1, 1)`, from its 32 bits.
fn signed(bits: u32) -> f32 {
    t3dd_math::draw::unit_f32(bits) * SIGNED_WIDTH - 1.0
}

/// Moves each mover by its velocity over the step: the position in `f64`, the offset of the step
/// computed in `f64` from the velocity, so that a mover far from the origin moves as exactly as
/// one near it. A mover at rest is not written.
#[system(module = "demo", predicted)]
pub fn advance(
    mut movers: Query<'_, (&mut Placement, &Velocity)>,
    clock: ResourceRead<'_, SimClock>,
) -> Result<(), EcsError> {
    let seconds = step_seconds(&clock);
    movers.for_each_chunk(|view| {
        let (mut placements, velocities) = view.split();
        placements.write_tracked_with(velocities, |placed, velocity| {
            moved(placed, velocity, seconds)
        });
    })
}

/// The duration of the step of `clock`, in seconds.
fn step_seconds(clock: &SimClock) -> f64 {
    t3dd_base::seconds_from_nanoseconds(clock.end.0.saturating_sub(clock.start.0))
}

/// `placed` moved by `velocity` over `seconds`.
fn moved(placed: &Placement, velocity: &Velocity, seconds: f64) -> Placement {
    let [x, y, z] = placed.position.to_array();
    let speed = velocity.metres_per_second;
    Placement {
        position: WorldPosition::from_array([
            x + f64::from(speed.x) * seconds,
            y + f64::from(speed.y) * seconds,
            z + f64::from(speed.z) * seconds,
        ]),
        ..*placed
    }
}

/// Ends each mover whose span is over: a read of the step it ends at, a destruction recorded for
/// each one that ends at this step or before.
#[system(
    module = "demo",
    predicted,
    touches(),
    destroys_with(Placement, GlobalPlacement, Velocity, Lifespan)
)]
pub fn expire(
    mut movers: Query<'_, &Lifespan>,
    clock: ResourceRead<'_, SimClock>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    let now = clock.tick.0;
    movers.for_each_chunk(|view| {
        for ((_, mover), span) in view.rows().zip(view.split()) {
            if span.ends_at_tick <= now {
                deferred.destroy(mover);
            }
        }
    })
}

/// The systems of the module, in the order they are declared.
pub(crate) static SYSTEMS: &[&SystemDecl] = &[&TAKE_RULES, &SPAWN, &ADVANCE, &EXPIRE];

/// The arguments of `demo.move`: the mover and its new velocity.
#[t3dd_command::command_args]
#[reflect(name = "demo.move_args", default)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct MoveArgs {
    /// The mover.
    pub entity: t3dd_ecs::EntityHandle,
    /// Its new velocity, in metres per second on each axis.
    pub metres_per_second: Vec3,
}

impl Default for MoveArgs {
    fn default() -> Self {
        Self {
            entity: t3dd_ecs::EntityHandle::DANGLING,
            metres_per_second: Vec3::ZERO,
        }
    }
}

/// The game action of the module.
#[t3dd_command::command_set(module = "demo")]
pub mod commands {
    use t3dd_command::{CommandError, NoResult, ObserveCtx, Plan, PlayCtx};
    use t3dd_ecs::commands::PlayWorld;

    use super::{MoveArgs, Velocity};

    /// Give a mover a new velocity: the push of a player, played at the boundary of its step.
    #[command(name = "demo.move", play = input, alloc_free,
              example(args = r#"{"entity": "0v1", "metres_per_second": [1.0, 0.0, 0.0]}"#))]
    pub fn push(args: MoveArgs, ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
        let _written = PlayWorld::of(ctx)?.insert(
            args.entity,
            Velocity {
                metres_per_second: args.metres_per_second,
            },
        )?;
        Ok(NoResult::default())
    }

    /// What `demo.move` would change.
    #[plan]
    pub fn push_plan(_args: &MoveArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }
}

/// The module of the game, which the generated list names.
pub static MODULE: DemoModule = DemoModule;

/// The module of the game: its settings, its types, its rules, its systems and its game action.
#[derive(Debug)]
pub struct DemoModule;

impl ModuleDefinition for DemoModule {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        declared.settings(DemoSettings::DECL);
        declared.components(&DEMO_COMPONENTS);
        declared.resources(&DEMO_RESOURCES);
        declared.commands(&commands::SET);
        for system in SYSTEMS {
            declared.system(system);
        }
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let settings = context.settings_or_default::<DemoSettings>(DemoSettings::DECL);
        Ok(Box::new(Prepared {
            rules: DemoRules::of(&settings, None),
        }))
    }
}

/// The module prepared: its rules, placed in the world at its installation.
struct Prepared {
    rules: DemoRules,
}

/// What refuses an installation, the world's refusal named.
fn refused(what: &str, error: &EcsError) -> EngineError {
    EngineError::new(
        t3dd_base::HasErrorCode::code(error),
        t3dd_base::message!(
            "the module demo could not {what}: {error}",
            what = what,
            error = error.to_string().as_str()
        ),
    )
}

impl PreparedModule for Prepared {
    fn install(
        self: Box<Self>,
        ctx: &mut ServiceContext<'_>,
        output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        // The copy of the world when it holds one, at its version: the system that takes the
        // rules then reads nothing until a version moves it.
        let rules = DemoRules::of_world(ctx.world)
            .map_err(|error| refused("read its settings", &error))?
            .unwrap_or(self.rules);
        ctx.world
            .insert_resource(rules)
            .map_err(|error| refused("place its rules", &error))?;
        output.resource(HeldResource::of::<DemoRules>(RULES_RESOURCE));
        Ok(Box::new(Running))
    }
}

/// The module running: its state is in the world.
struct Running;

impl RunningModule for Running {
    t3dd_module::trims_nothing!();

    fn stop(self: Box<Self>, context: &mut StopContext<'_>) {
        let _removed = context.remove_resource(RULES_RESOURCE);
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::Outcome;
    use t3dd_base::{HostKind, IdSource, SessionSeed, TickIndex, TrackId};
    use t3dd_command::run_sent;
    use t3dd_command::test_support::{CountingSink, test_registry};
    use t3dd_ecs::query::QueryState;
    use t3dd_ecs::{EcsFacts, EcsRules, EntityHandle, TestWorld};
    use t3dd_frame::clock::{RateAnchor, SimClock};
    use t3dd_frame::step::STEP_RESOURCES;
    use t3dd_settings::test_support::registry_of_sets;
    use t3dd_settings::{FactSet, SettingValue};

    use super::*;

    /// The rate of the steps of the tests.
    const RATE: u32 = 120;

    /// A world of the module's types, and of the clock of a track.
    fn world() -> Outcome<TestWorld> {
        let facts = EcsFacts {
            l1d_bytes: Some(32 * 1024),
            page_bytes: 4096,
            allowed_bytes: 1 << 30,
            returns_to_system: true,
            memory_budget_bytes: 1 << 29,
            max_backlog_ticks: 16,
            step_nanos: 8_333_333,
        };
        Ok(TestWorld::new(
            &[&DEMO_COMPONENTS],
            &[&DEMO_RESOURCES, &STEP_RESOURCES],
            &EcsRules::with_rules(facts),
        )?)
    }

    /// The anchor of the steps of the tests.
    fn anchor() -> RateAnchor {
        RateAnchor::at_birth(t3dd_base::Rate::whole(RATE))
    }

    /// Plays the step `tick` of the swarm: its clock, then its systems in their order.
    fn step(world: &mut TestWorld, tick: u64) -> Outcome {
        *world.resource_mut::<SimClock>()? = SimClock::of_tick(anchor(), TickIndex(tick));
        for system in SYSTEMS {
            let _report = world.run(system)?;
        }
        Ok(())
    }

    /// The movers of `world`, with their placement and their velocity.
    fn movers(world: &mut TestWorld) -> Outcome<Vec<(EntityHandle, Placement, Velocity)>> {
        let mut state = QueryState::<(&Placement, &Velocity)>::new(world.types())?;
        let mut found = Vec::new();
        world
            .query(&mut state, t3dd_ecs::change::WorldVersion(0))?
            .for_each_chunk(|view| {
                let entities = view.entities();
                let (placements, velocities) = view.split();
                for ((entity, placed), velocity) in entities.iter().zip(placements).zip(velocities)
                {
                    found.push((*entity, *placed, *velocity));
                }
            })?;
        Ok(found)
    }

    /// A swarm of `per_step` births a step, each living `lifespan` steps, at `speed`.
    fn swarm(per_step: u32, lifespan: u32, speed: f32) -> Outcome<TestWorld> {
        let mut world = world()?;
        world.insert_resource(SimClock::of_tick(anchor(), TickIndex(0)))?;
        world.insert_resource(DemoRules {
            spawn_per_step: per_step,
            lifespan_steps: lifespan,
            speed_m_per_s: speed,
            taken_at: None,
        })?;
        Ok(world)
    }

    #[test]
    fn movers_are_born_move_and_end() -> Outcome {
        let mut world = swarm(4, 3, 2.0)?;
        // The births alone first: each mover where it is born.
        let _report = world.run(&SPAWN)?;
        let born = movers(&mut world)?;
        assert_eq!(born.len(), 4, "four births at the first step");
        for (_, placed, velocity) in &born {
            assert_eq!(placed.position, WorldPosition::ORIGIN, "born at the origin");
            let speed = velocity.metres_per_second;
            for axis in [speed.x, speed.y, speed.z] {
                assert!((-2.0..2.0).contains(&axis), "{axis}");
            }
        }
        // The draws differ from one birth to the next.
        assert_ne!(born[0].2, born[1].2);
        step(&mut world, 1)?;
        let seconds = step_seconds(&SimClock::of_tick(anchor(), TickIndex(1)));
        let after = movers(&mut world)?;
        for (entity, placed, velocity) in &born {
            let (_, now, _) = after
                .iter()
                .find(|(other, _, _)| other == entity)
                .ok_or("a mover of the first step lives at the second")?;
            assert_eq!(now.position, moved(placed, velocity, seconds).position);
        }
        // Three steps of four births: the swarm stays at twelve, each step ending as many as it
        // makes.
        for tick in 2..10 {
            step(&mut world, tick)?;
            assert_eq!(movers(&mut world)?.len(), 12, "at the step {tick}");
        }
        Ok(())
    }

    #[test]
    fn a_step_played_again_draws_the_same_movers() -> Outcome {
        let mut first = swarm(8, 5, 3.0)?;
        let mut second = swarm(8, 5, 3.0)?;
        step(&mut first, 7)?;
        step(&mut second, 7)?;
        let velocities = |world: &mut TestWorld| -> Outcome<Vec<Velocity>> {
            Ok(movers(world)?.into_iter().map(|(_, _, v)| v).collect())
        };
        assert_eq!(velocities(&mut first)?, velocities(&mut second)?);
        Ok(())
    }

    #[test]
    fn the_rules_follow_the_copy_of_the_settings() -> Outcome {
        let mut registry = registry_of_sets(
            HostKind::Game,
            &[(MODULE_NAME.0, DemoSettings::DECL)],
            FactSet::new(),
            Some(&[(DemoSettings::SPAWN_PER_STEP_NAME, SettingValue::Unsigned(3))]),
        )?;
        let mut world = swarm(0, 1, 0.0)?;
        world.install_settings(
            registry.track_born(TrackId::MAIN, None, None),
            registry.decl_index(),
        )?;
        step(&mut world, 0)?;
        let rules = *world.resource::<DemoRules>()?;
        assert_eq!(rules.spawn_per_step, 3);
        assert_eq!(rules.lifespan_steps, DemoSettings::default().lifespan_steps);
        assert!(rules.taken_at.is_some(), "taken at the version of the copy");
        assert_eq!(movers(&mut world)?.len(), 3, "born by the rules taken");
        Ok(())
    }

    #[test]
    fn demo_move_gives_a_mover_its_velocity() -> Outcome {
        let registry = test_registry(&[&t3dd_command::CORE_SET, &commands::SET], Vec::new())?;
        let mut sink = CountingSink::new(&registry, IdSource::new(SessionSeed(0x1d), 0)?);
        let mut world = swarm(1, 100, 1.0)?;
        step(&mut world, 0)?;
        let (mover, _, _) = *movers(&mut world)?.first().ok_or("one mover")?;
        let args = MoveArgs {
            entity: mover,
            metres_per_second: Vec3::new(0.0, 5.0, 0.0),
        };
        run_sent::<commands::PushCommand>(&args, &mut *world, &mut sink);
        assert_eq!(sink.done, 1);
        let moved_to = movers(&mut world)?
            .into_iter()
            .find(|(entity, _, _)| *entity == mover)
            .ok_or("the mover lives")?;
        assert_eq!(moved_to.2.metres_per_second, Vec3::new(0.0, 5.0, 0.0));
        Ok(())
    }
}
