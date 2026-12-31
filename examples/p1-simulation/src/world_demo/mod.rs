//! The demonstration of the world, written as the module of the game of the example (`demo`,
//! docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md; docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 44 point 9): a swarm of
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
use t3dd_frame::publish::CpuInterpolated;
use t3dd_frame::settings::{FrameInterpolationSettings, FrameOutputRateSettings};
use t3dd_math::{Vec3, WorldPosition};
use t3dd_module::{
    HeldResource, ModuleDeclarations, ModuleDefinition, PrepareContext, PreparedModule,
    RunningModule, ServiceContext, ServiceRequester, StartOutput, StopContext,
};
use t3dd_reflect::Reflect;
use t3dd_settings::{SettingSetDecl, Settings};

use crate::output_stage::{DemoSizes, TrialOutput, TrialSizes, demo_copy};

/// Fixed (format): the name of the module of the game, the domain of its commands and of its
/// settings.
pub const MODULE_NAME: ModuleName = ModuleName("demo");

/// Fixed (format): the journal channel of the module: another name than `MODULE_NAME`, a channel
/// of the journal, that happens to be the same word; one may change without the other.
pub const DEMO_CHANNEL: &str = "demo";

/// Setting default (journal.level.demo): what the module says, its warnings first; read in
/// development, a shipped game keeping its warnings only (the rule of the levels of the facade).
pub const DEMO_CHANNEL_LEVEL: t3dd_journal::JournalLevel = t3dd_journal::JournalLevel::Info;

/// Setting bound (demo.spawn_per_step): the most movers born at one step. With the longest span,
/// at most `SPAWN_PER_STEP_MOST × LIFESPAN_STEPS_MOST` movers live at once: about 3.7 million, some
/// 500 MB of rows, a swarm a machine of today holds, which a mistyped value never passes.
pub const SPAWN_PER_STEP_MOST: u32 = 1024;

/// Setting bound (demo.lifespan_steps): the fewest steps a mover lives.
pub const LIFESPAN_STEPS_LEAST: u32 = 1;

/// Setting bound (demo.lifespan_steps): the most steps a mover lives: half a minute at 120 steps a
/// second, longer than a mover stays in view.
pub const LIFESPAN_STEPS_MOST: u32 = 3600;

/// Setting bound (demo.output_records_most): the fewest records of the steps queued the
/// interpolation of the stage of trial reserves.
pub const OUTPUT_RECORDS_LEAST: u32 = 1;

/// Setting bound (demo.output_records_most): the most records of the steps queued the
/// interpolation of the stage of trial reserves: 64 million records of 64 bytes, 4 GiB, which a
/// mistyped value never passes.
pub const OUTPUT_RECORDS_MOST: u32 = 1 << 26;

/// Setting bound (demo.output_growth): the least growth of a larger box, twice the swarm seen,
/// so that a swarm that grows asks a box a number of times that grows with the logarithm of its
/// size.
pub const OUTPUT_GROWTH_LEAST: u32 = 2;

/// Setting bound (demo.output_growth): the most growth of a larger box, sixteen times the swarm
/// seen, past which a box holds more than a swarm that doubles at each service needs.
pub const OUTPUT_GROWTH_MOST: u32 = 16;

/// Setting bound (demo.output_ask_at_percent): the least share of the reserve at which the root
/// asks a larger box, one hundredth, the first mover of a large reserve.
pub const OUTPUT_ASK_AT_LEAST: u32 = 1;

/// Setting bound (demo.output_ask_at_percent): the most share of the reserve at which the root
/// asks a larger box, the whole reserve.
pub const OUTPUT_ASK_AT_MOST: u32 = 100;

/// Setting bound (demo.speed_m_per_s): the fastest a mover is born, on each axis; and the bound of
/// each axis of the velocity `demo.move` gives.
pub const SPEED_MOST: f32 = 1000.0;

/// Setting bound (demo.speed_m_per_s): the least of each axis of the velocity `demo.move` gives,
/// the opposite of `SPEED_MOST`, the bound of the arguments of the game action.
pub const VELOCITY_AXIS_LEAST: f32 = -SPEED_MOST;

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

    /// The most records of the steps queued the interpolation of the stage of trial reserves:
    /// the movers it holds times the steps pending, bounded by this. The reserve follows the
    /// swarm the stage shows, at the service of the module, off the image; a catch-up deeper than
    /// the bound grows the queue when it comes. The world takes a new value at the next step
    /// boundary, but the module serves the stage with it at once, at node S3 (`settings_changed`):
    /// the larger box comes at the next image.
    #[reflect(range(OUTPUT_RECORDS_LEAST..=OUTPUT_RECORDS_MOST), unit = "count(records)")]
    #[setting(default = 262_144, machine = none,
              origin = "reasoning: 16 MiB of records of 64 bytes hold 64 steps pending of the default swarm (3 840 movers), whatever the bounds of the rules allow",
              scope = track, sources = "project, session", writer = author,
              takes_effect = next_boundary)]
    pub output_records_most: u32,

    /// How many times the swarm seen a larger box of the stage of trial reserves.
    #[reflect(range(OUTPUT_GROWTH_LEAST..=OUTPUT_GROWTH_MOST), unit = "count(times)")]
    #[setting(default = 2, machine = none,
              origin = "reasoning: twice the swarm seen, so that a swarm that grows asks a box a number of times that grows with the logarithm of its size, and a box never holds more than twice what it shows",
              scope = track, sources = "project, session", writer = author,
              takes_effect = next_boundary)]
    pub output_growth: u32,

    /// The share of the reserve, in hundredths, the movers the root follows reach before it asks
    /// a larger box of the stage of trial.
    #[reflect(range(OUTPUT_ASK_AT_LEAST..=OUTPUT_ASK_AT_MOST), unit = "percent")]
    #[setting(default = 75, machine = none,
              origin = "reasoning: three quarters, so that the service makes the larger box, off the image, before the last quarter of the reserve fills",
              scope = track, sources = "project, session", writer = author,
              takes_effect = next_boundary)]
    pub output_ask_at_percent: u32,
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

/// Where `demo.take_rules` last looked: the version of every copy of the settings of the world
/// (`World::settings_changed_at`) then, and the version of the copy the rules held then; `None`
/// before any look. While both stand, no copy is read. Not predicted: a move of any set of
/// settings changes it, never the rules the predicted state holds; and the rules brought back by
/// a return to an earlier step, their `taken_at` no longer the one seen, are read again.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "demo.rules_look", version = 1, default)]
pub struct RulesLook {
    /// The version of every copy at the last look.
    #[reflect(read_only)]
    pub looked_at: Option<u64>,
    /// `DemoRules::taken_at` at the last look.
    #[reflect(read_only)]
    pub rules_taken_at: Option<u64>,
}

/// Where `demo.take_rules` last saw the copies the stage of trial follows: the versions of the
/// copies of `frame.output.*` and of `frame.interpolation.*` of the world, the sizes of `demo.*` the
/// stage was given last, and what asks the service of the module. The service adds the stage while a
/// cadence holds, removes it when none is left (no cadence, no output), and gives it the distance
/// that cuts its interpolation and those sizes. A world may have sizes of its own, where
/// `settings_changed` gives the stage the common ones: the service is asked, and the look written,
/// only when one of those versions moves or the sizes of the world are not those given. Not
/// predicted: a step played again finds the versions already seen.
#[derive(Debug, Reflect, Resource)]
#[reflect(name = "demo.output_look", version = 2)]
pub struct OutputLook {
    /// The versions of the copies of `frame.output.*` and `frame.interpolation.*` at the last
    /// look; `None` for a copy the world does not hold.
    #[reflect(read_only)]
    pub seen: [Option<u64>; FOLLOWED_SETS],
    /// The sizes of `demo.*` the stage was given last, or is to be given by the service asked.
    #[reflect(skip)]
    sizes: DemoSizes,
    /// What asks the service of the module.
    #[reflect(skip)]
    service: ServiceRequester,
}

/// Fixed (structure): the sets the look follows, `frame.output.*` and `frame.interpolation.*`.
const FOLLOWED_SETS: usize = 2;

/// The sets whose copies the look follows, in the order of `OutputLook::seen`.
const LOOKED_AT: [&SettingSetDecl; FOLLOWED_SETS] = [
    FrameOutputRateSettings::DECL,
    FrameInterpolationSettings::DECL,
];

/// The versions of the copies of `LOOKED_AT` that `world` holds now, and the sizes its copy of
/// `demo.*` asks: what moves the look.
///
/// # Errors
///
/// The copies are being written (`Busy`).
fn followed(world: &World) -> Result<([Option<u64>; FOLLOWED_SETS], DemoSizes), EcsError> {
    let mut versions = [None; FOLLOWED_SETS];
    for (version, set) in versions.iter_mut().zip(LOOKED_AT) {
        *version = world.settings_version(set)?.map(|version| version.0);
    }
    Ok((versions, DemoSizes::of_world(world)))
}

impl OutputLook {
    /// The look of `world` now, the service asked by `service`.
    ///
    /// # Errors
    ///
    /// The copies are being written (`Busy`).
    pub fn of_world(world: &World, service: ServiceRequester) -> Result<Self, EcsError> {
        let (seen, sizes) = followed(world)?;
        Ok(Self {
            seen,
            sizes,
            service,
        })
    }

    /// Notes in `world` the sizes the stage is given, written only when they are others.
    fn note_given(world: &mut World, sizes: DemoSizes) -> Result<(), EcsError> {
        if world.resource::<Self>()?.sizes != sizes {
            world.resource_mut::<Self>()?.sizes = sizes;
        }
        Ok(())
    }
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
    resources: &[DemoRules::DECL, RulesLook::DECL, OutputLook::DECL],
    events: &[],
};

/// The name of the rules, as the installation registers them.
const RULES_RESOURCE: &str = <DemoRules as Resource>::DECL.desc.stable_name;

/// The name of the look at the copies, as the installation registers it.
const LOOK_RESOURCE: &str = <RulesLook as Resource>::DECL.desc.stable_name;

/// The name of the look at the cadence of the output, as the installation registers it.
const OUTPUT_LOOK_RESOURCE: &str = <OutputLook as Resource>::DECL.desc.stable_name;

/// Takes the rules from the copy of the settings of the world when its version moved: one atomic
/// read of the version of every copy at each step; the copies borrowed only when it moved, the
/// copy of `demo.*` read and the resource written only then. At the step a version is applied,
/// before any system reads the rules.
#[system(module = "demo", exclusive, predicted)]
pub fn take_rules(world: &mut World) -> Result<(), EcsError> {
    let looked_at = Some(world.settings_changed_at().0);
    let mut taken_at = world.resource::<DemoRules>()?.taken_at;
    let look = *world.resource::<RulesLook>()?;
    if look.looked_at == looked_at && look.rules_taken_at == taken_at {
        return Ok(());
    }
    // Another set moved, or the world holds no copy: only the look is noted, the rules untouched.
    if let Some(version) = world.settings_version(DemoSettings::DECL)?
        && taken_at != Some(version.0)
        && let Some(rules) = DemoRules::of_world(world)?
    {
        taken_at = rules.taken_at;
        *world.resource_mut::<DemoRules>()? = rules;
    }
    // A copy the stage follows moved: the module is asked, and the look written, then only. A
    // world the module placed no look in (a world of the tests of its systems) asks nothing.
    let now = followed(world)?;
    let moved = match world.resource::<OutputLook>() {
        Ok(output) => (output.seen, output.sizes) != now,
        Err(EcsError::NoComponent) => false,
        Err(error) => return Err(error),
    };
    if moved {
        let mut output = world.resource_mut::<OutputLook>()?;
        (output.seen, output.sizes) = now;
        output.service.request();
    }
    // Noted once the copy is read: a read refused looks again at the next step.
    *world.resource_mut::<RulesLook>()? = RulesLook {
        looked_at,
        rules_taken_at: taken_at,
    };
    Ok(())
}

/// The births of the step: `spawn_per_step` movers at the origin of the world, each with a
/// velocity drawn on each axis and the step it ends at, in the set the processor interpolates
/// (`CpuInterpolated`), which the output stage of trial shows. The draws are those of the world's
/// generator for the step and the rank of the birth: the same in a step played again.
#[system(
    module = "demo",
    predicted,
    after = "demo.take_rules",
    touches(Placement, GlobalPlacement, Velocity, Lifespan, CpuInterpolated),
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
            (CpuInterpolated::DECL, &CpuInterpolated),
        ]));
    }
}

/// A draw in `[-1, 1)`, from its 32 bits.
fn signed(bits: u32) -> f32 {
    t3dd_math::draw::unit_f32(bits) * SIGNED_WIDTH - 1.0
}

/// Moves each mover by its velocity over the step: the position in `f64`, the offset of the step
/// computed in `f64` from the velocity, so that a mover far from the origin moves as exactly as
/// one near it. A mover at rest keeps its bits, and is not marked as changed.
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

/// The duration of the step of `clock`, in seconds: its end less its start, never the nominal
/// step. The instants of the steps are exact, the nominal duration a rounding (8 333 333 ns at
/// 120 a second, against steps of 8 333 333 and 8 333 334 ns): over many steps the sum of these
/// durations is the time elapsed, and each one is a function of the step alone, the same in a
/// replay.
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
    destroys_with(Placement, GlobalPlacement, Velocity, Lifespan, CpuInterpolated)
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
    #[reflect(range(VELOCITY_AXIS_LEAST..=SPEED_MOST), unit = "m/s")]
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

/// The error codes of the domain `demo`.
pub mod codes {
    t3dd_base::error_codes! {
        /// `demo.move` named an entity that is no mover of the swarm (it has no `Lifespan`): the
        /// velocity of an entity of the scene is never set by the game action.
        pub NOT_A_MOVER = "demo.not_a_mover";
    }
}

/// Refuses `entity` unless it is a mover of the swarm: it has a `Lifespan`, and so a `Velocity`
/// the action replaces in place, the archetype of the entity left as it was. Read on what a game
/// action or its plan is lent, by the one check of the world (`PlayWorld::holds`), whose refusals
/// are those of the commands of the world.
fn check_mover(
    world: Option<&dyn t3dd_command::WorldRead>,
    entity: t3dd_ecs::EntityHandle,
) -> Result<(), t3dd_command::CommandError> {
    if t3dd_ecs::commands::PlayWorld::holds::<Lifespan>(world, entity)? {
        return Ok(());
    }
    Err(t3dd_command::CommandError::new(
        codes::NOT_A_MOVER,
        t3dd_base::message!(
            "the entity is no mover of the swarm: demo.move sets the velocity of a mover only";
            hint = "name an entity that has the component demo.lifespan"
        ),
    ))
}

/// What `demo.move` with `args` would change on `world`: the velocity of the mover it names,
/// after the check the call makes, so that a plan never says a change the call refuses.
fn move_plan(
    world: Option<&dyn t3dd_command::WorldRead>,
    args: &MoveArgs,
) -> Result<t3dd_command::Plan, t3dd_command::CommandError> {
    check_mover(world, args.entity)?;
    let speed = args.metres_per_second;
    let velocity = format!("[{}, {}, {}] m/s", speed.x, speed.y, speed.z);
    Ok(t3dd_command::Plan {
        summary: format!("gives the mover {} the velocity {velocity}", args.entity),
        changes: vec![format!("{}: demo.velocity = {velocity}", args.entity)],
        ..t3dd_command::Plan::default()
    })
}

/// Ends every mover of the swarm in `world`, at once: what the stop of the module leaves no
/// trace of. Gives the count ended. Off the frame, at the stop: the handles are gathered first,
/// in a list made once at the size of the swarm, then each mover destroyed by a whole change of
/// the world (no destruction of a list of entities out of a node yet, `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md` `008-multijoueur-par-defaut-et-liens-entre-entites.md` precision 83
/// point 10: at the bound of the settings, millions of changes at the stop). A mover no longer in
/// the world (taken by a link that destroys its source) is skipped.
///
/// # Errors
///
/// The refusals of the world but a mover already gone: its stores borrowed elsewhere, a step
/// open.
fn end_swarm(world: &mut World) -> Result<usize, EcsError> {
    let mut state = t3dd_ecs::query::QueryState::<&Lifespan>::new(world.types())?;
    let mut count = 0;
    world
        .query(&mut state, t3dd_ecs::change::WorldVersion(0))?
        .for_each_chunk(|view| count += view.len())?;
    let mut movers = Vec::with_capacity(count);
    world
        .query(&mut state, t3dd_ecs::change::WorldVersion(0))?
        .for_each_chunk(|view| movers.extend_from_slice(view.entities()))?;
    let mut ended = 0;
    for &mover in &movers {
        match world.destroy_now(mover) {
            Ok(()) => ended += 1,
            Err(EcsError::Stale) => {}
            Err(refused) => return Err(refused),
        }
    }
    Ok(ended)
}

/// The game action of the module.
#[t3dd_command::command_set(module = "demo")]
pub mod commands {
    use t3dd_command::{CommandError, NoResult, ObserveCtx, Plan, PlayCtx};
    use t3dd_ecs::commands::PlayWorld;

    use super::codes::NOT_A_MOVER;
    use super::{MoveArgs, Velocity, check_mover, move_plan};

    /// Give a mover a new velocity: the push of a player, played at the boundary of its step.
    #[command(name = "demo.move", play = input, alloc_free, errors(NOT_A_MOVER),
              example(args = r#"{"entity": "0v1", "metres_per_second": [1.0, 0.0, 0.0]}"#))]
    pub fn move_mover(args: MoveArgs, ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
        let world: &dyn t3dd_command::WorldRead = ctx.world();
        check_mover(Some(world), args.entity)?;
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
    pub fn move_mover_plan(args: &MoveArgs, ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        move_plan(ctx.world(), args)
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
        declared.error_codes(&codes::LIST);
        let _ = declared.memory_account(crate::output_stage::ACCOUNT)?;
        declared.journal_channel(
            DEMO_CHANNEL,
            t3dd_module::channel_level!(DEMO_CHANNEL_LEVEL),
        );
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
        let account = t3dd_alloc::declare_account(crate::output_stage::ACCOUNT).map_err(|_| {
            EngineError::new(
                t3dd_alloc::codes::ACCOUNTS_FULL,
                t3dd_base::message!("every memory tag is taken: the stage of trial has no account"),
            )
        })?;
        let opener = context.opener();
        // Served once installed: the service deposits the stage of trial.
        opener.request_service();
        Ok(Box::new(Prepared {
            rules: DemoRules::of(&settings, None),
            output: TrialOutput::new(account, opener.service_requester()),
        }))
    }
}

/// The module prepared: its rules, placed in the world at its installation, and the stage of
/// trial its service deposits.
struct Prepared {
    rules: DemoRules,
    output: TrialOutput,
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
        ctx.world
            .insert_resource(RulesLook {
                looked_at: Some(ctx.world.settings_changed_at().0),
                rules_taken_at: rules.taken_at,
            })
            .map_err(|error| refused("place its look at the settings", &error))?;
        output.resource(HeldResource::of::<RulesLook>(LOOK_RESOURCE));
        let look = OutputLook::of_world(ctx.world, self.output.service())
            .map_err(|error| refused("read its settings", &error))?;
        ctx.world
            .insert_resource(look)
            .map_err(|error| refused("place its look at the output", &error))?;
        output.resource(HeldResource::of::<OutputLook>(OUTPUT_LOOK_RESOURCE));
        Ok(Box::new(Running {
            output: self.output,
        }))
    }
}

/// The module running: its state is in the world, but the stage of trial, which asks its
/// service.
struct Running {
    output: TrialOutput,
}

impl Running {
    /// Gives the stage of trial the sizes `demo` asks and those of the copies of the world, and
    /// notes them: `demo.take_rules` compares those of the world with them.
    fn give(&mut self, ctx: &mut ServiceContext<'_>, demo: &DemoSettings) {
        let Some(board) = ctx.output else {
            return;
        };
        self.output
            .serve(board, &TrialSizes::of_world_with(ctx.world, demo));
        if let Err(error) = OutputLook::note_given(ctx.world, DemoSizes::of(demo)) {
            t3dd_journal::journal!(
                warn,
                DEMO_CHANNEL,
                "the sizes given to the stage of trial are not noted: {}",
                error.to_string()
            );
        }
    }
}

impl RunningModule for Running {
    t3dd_module::trims_nothing!();

    /// Deposits the stage of trial once, then gives it the rate of the steps of the main track,
    /// read in the copies of the world; asks the service again while the board has not answered.
    /// A host without a conductor has no board: no stage.
    fn serve(&mut self, ctx: &mut ServiceContext<'_>) {
        let demo = demo_copy(ctx.world);
        self.give(ctx, &demo);
    }

    /// A setting of `demo.*` changed (`demo.output_records_most` among them): the stage of trial
    /// follows it at once, as at a service, without waiting for one. The new values come in
    /// `values`: the world still holds the old ones until node 1 of the next step writes them. They
    /// are the common ones: `demo.take_rules` then asks the service for a world that has its own.
    fn settings_changed(
        &mut self,
        _set: &'static t3dd_settings::SettingSetDecl,
        _changed: &t3dd_settings::FieldBits,
        values: &dyn t3dd_settings::SettingSetValue,
        ctx: &mut ServiceContext<'_>,
    ) {
        match t3dd_reflect::value_as::<DemoSettings>(values) {
            Some(demo) => self.give(ctx, demo),
            None => self.serve(ctx),
        }
    }

    /// Ends the movers, so that a module switched off leaves no swarm frozen in the world, then
    /// takes its rules out.
    fn stop(self: Box<Self>, context: &mut StopContext<'_>) {
        if let Err(refused) = end_swarm(context.world()) {
            t3dd_journal::journal!(
                warn,
                DEMO_CHANNEL,
                "the stop of the module demo left movers in the world ({}): {}",
                t3dd_base::HasErrorCode::code(&refused).as_str(),
                refused.to_string()
            );
        }
        let _removed = context.remove_resource(RULES_RESOURCE);
        let _removed = context.remove_resource(LOOK_RESOURCE);
        let _removed = context.remove_resource(OUTPUT_LOOK_RESOURCE);
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::Outcome;
    use t3dd_base::{HostKind, IdSource, SessionSeed, TickIndex, TrackId};
    use t3dd_command::run_sent;
    use t3dd_command::test_support::{CountingSink, test_registry};
    use t3dd_ecs::query::QueryState;
    use t3dd_ecs::settings::EcsSpatialSettings;
    use t3dd_ecs::test_support::test_rules;
    use t3dd_ecs::{EntityHandle, TestWorld};
    use t3dd_frame::clock::{RateAnchor, SimClock};
    use t3dd_frame::step::STEP_RESOURCES;
    use t3dd_settings::test_support::{project_swap, registry_of_sets, session_write};
    use t3dd_settings::{
        Address, FactSet, PublishTarget, SettingValue, SettingsBatch, TrackName, VersionOut,
    };

    use super::*;

    /// The rate of the steps of the tests.
    const RATE: u32 = 120;

    /// A world of the module's types, and of the clock of a track.
    fn world() -> Outcome<TestWorld> {
        Ok(TestWorld::new(
            &[&DEMO_COMPONENTS, &t3dd_frame::publish::DISPLAY_SET_TYPES],
            &[&DEMO_RESOURCES, &STEP_RESOURCES],
            &test_rules(),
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
        world.insert_resource(RulesLook::default())?;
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
        run_sent::<commands::MoveMoverCommand>(&args, &mut *world, &mut sink);
        assert_eq!(sink.done, 1);
        let moved_to = movers(&mut world)?
            .into_iter()
            .find(|(entity, _, _)| *entity == mover)
            .ok_or("the mover lives")?;
        assert_eq!(moved_to.2.metres_per_second, Vec3::new(0.0, 5.0, 0.0));
        Ok(())
    }

    /// The test world with one mover born, and that mover.
    fn one_mover() -> Outcome<(TestWorld, EntityHandle)> {
        let mut world = swarm(1, 100, 1.0)?;
        step(&mut world, 0)?;
        let (mover, _, _) = *movers(&mut world)?.first().ok_or("one mover")?;
        Ok((world, mover))
    }

    #[test]
    fn the_end_of_the_swarm_skips_a_mover_already_gone() -> Outcome {
        let mut world = TestWorld::new(
            &[
                &DEMO_COMPONENTS,
                &TETHERS,
                &t3dd_frame::publish::DISPLAY_SET_TYPES,
            ],
            &[&DEMO_RESOURCES, &STEP_RESOURCES],
            &test_rules(),
        )?;
        world.insert_resource(SimClock::of_tick(anchor(), TickIndex(0)))?;
        world.insert_resource(DemoRules {
            spawn_per_step: 3,
            lifespan_steps: 100,
            speed_m_per_s: 1.0,
            taken_at: None,
        })?;
        world.insert_resource(RulesLook::default())?;
        step(&mut world, 0)?;
        let born: Vec<EntityHandle> = movers(&mut world)?.into_iter().map(|(e, _, _)| e).collect();
        let [first, tethered, _] = born[..] else {
            return Err("three movers".into());
        };
        // The second mover, tied to the first, goes with it: gathered, then gone at its turn.
        let tether = world.types().key_of::<Tether>().ok_or("a tether type")?;
        world.relate_now(tether, tethered, first, &Tether)?;
        assert_eq!(
            end_swarm(&mut world)?,
            2,
            "the one taken by the link is skipped"
        );
        assert!(movers(&mut world)?.is_empty(), "no mover left frozen");
        Ok(())
    }

    #[test]
    fn demo_move_refuses_an_entity_that_is_no_mover() -> Outcome {
        let registry = test_registry(&[&t3dd_command::CORE_SET, &commands::SET], Vec::new())?;
        let mut sink = CountingSink::new(&registry, IdSource::new(SessionSeed(0x1e), 0)?);
        let mut world = swarm(0, 1, 0.0)?;
        let still = world.create_now(&mut ReflectedValues(&[(
            Placement::DECL,
            &Placement::default(),
        )]))?;
        let args = MoveArgs {
            entity: still,
            metres_per_second: Vec3::new(1.0, 0.0, 0.0),
        };
        run_sent::<commands::MoveMoverCommand>(&args, &mut *world, &mut sink);
        assert_eq!((sink.done, sink.failed), (0, 1), "refused");
        let velocity = world
            .types()
            .key_of::<Velocity>()
            .ok_or("a velocity type")?;
        assert!(
            !world.has(still, velocity)?,
            "the entity of the scene keeps still"
        );
        Ok(())
    }

    #[test]
    fn demo_move_refuses_a_velocity_out_of_bounds() -> Outcome {
        let registry = test_registry(&[&t3dd_command::CORE_SET, &commands::SET], Vec::new())?;
        let mut source = t3dd_command::CallSource::interface(u32::MAX);
        source.set_grants(t3dd_command::Grants::interface().grant_all());
        let ticket = registry.call(
            &mut source,
            t3dd_command::CallRequest::json(
                "demo.move",
                r#"{"entity": "0v1", "metres_per_second": [2000.0, 0.0, 0.0]}"#,
            ),
        );
        let t3dd_command::CallTicket::Ready(envelope) = ticket else {
            return Err("an argument out of its bounds is refused at once".into());
        };
        let mut bytes = Vec::new();
        envelope.write_json(&registry, &mut bytes)?;
        let said: serde_json::Value = serde_json::from_slice(&bytes)?;
        assert_eq!(said["status"], "failed", "{said}");
        assert!(
            said["error"]["message"]
                .as_str()
                .is_some_and(|text| text.contains("metres_per_second")),
            "{said}"
        );
        Ok(())
    }

    #[test]
    fn the_plan_of_demo_move_names_the_mover_and_its_velocity() -> Outcome {
        let (mut world, mover) = one_mover()?;
        let still = world.create_now(&mut ReflectedValues(&[(
            Placement::DECL,
            &Placement::default(),
        )]))?;
        let read: &dyn t3dd_command::WorldRead = &*world;
        let refused = move_plan(
            Some(read),
            &MoveArgs {
                entity: still,
                metres_per_second: Vec3::ZERO,
            },
        )
        .err()
        .ok_or("the plan of a refused call is refused")?;
        assert_eq!(refused.code(), codes::NOT_A_MOVER);
        let plan = move_plan(
            Some(read),
            &MoveArgs {
                entity: mover,
                metres_per_second: Vec3::new(0.0, 5.0, 0.0),
            },
        )?;
        let named = mover.to_string();
        assert!(plan.summary.contains(&named), "{}", plan.summary);
        assert!(plan.summary.contains("[0, 5, 0] m/s"), "{}", plan.summary);
        assert_eq!(plan.changes.len(), 1);
        Ok(())
    }

    #[test]
    fn demo_move_says_a_mover_gone_as_the_commands_of_the_world_do() -> Outcome {
        let registry = test_registry(&[&t3dd_command::CORE_SET, &commands::SET], Vec::new())?;
        let mut sink = CountingSink::new(&registry, IdSource::new(SessionSeed(0x1f), 0)?);
        let (mut world, mover) = one_mover()?;
        world.destroy_now(mover)?;
        let read: &dyn t3dd_command::WorldRead = &*world;
        let refused = check_mover(Some(read), mover)
            .err()
            .ok_or("a mover gone is refused")?;
        assert_eq!(refused.code(), t3dd_command::codes::STALE_REFERENCE);
        let args = MoveArgs {
            entity: mover,
            metres_per_second: Vec3::ZERO,
        };
        run_sent::<commands::MoveMoverCommand>(&args, &mut *world, &mut sink);
        assert_eq!((sink.done, sink.failed), (0, 1));
        Ok(())
    }

    #[test]
    fn a_mover_carries_its_global_placement() -> Outcome {
        // What `demo.spawn` declares it touches and `demo.expire` that the movers carry: the
        // companion of the placement comes with it at the birth of every mover.
        let (world, mover) = one_mover()?;
        let global = world
            .types()
            .key_of::<GlobalPlacement>()
            .ok_or("a global placement type")?;
        assert!(world.has(mover, global)?);
        Ok(())
    }

    #[test]
    fn rules_brought_back_by_a_return_are_read_again() -> Outcome {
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
        let _report = world.run(&TAKE_RULES)?;
        assert_eq!(world.resource::<DemoRules>()?.spawn_per_step, 3);
        // What a return to a step before the first look brings back: the old rules, the look kept.
        *world.resource_mut::<DemoRules>()? = DemoRules {
            spawn_per_step: 0,
            lifespan_steps: 1,
            speed_m_per_s: 0.0,
            taken_at: None,
        };
        let _report = world.run(&TAKE_RULES)?;
        let rules = *world.resource::<DemoRules>()?;
        assert_eq!(rules.spawn_per_step, 3, "the copy is read again");
        assert_eq!(
            world.resource::<RulesLook>()?.rules_taken_at,
            rules.taken_at
        );
        Ok(())
    }

    /// At node S3 the world still holds the old copy of `demo.*`: the sizes of the stage take the
    /// new values the change brings, not those of the world.
    #[test]
    fn the_sizes_of_the_stage_take_the_values_of_the_change() -> Outcome {
        let mut registry = registry_of_sets(
            HostKind::Game,
            &[(MODULE_NAME.0, DemoSettings::DECL)],
            FactSet::new(),
            None,
        )?;
        let mut world = swarm(0, 1, 0.0)?;
        world.install_settings(
            registry.track_born(TrackId::MAIN, None, None),
            registry.decl_index(),
        )?;
        let held = TrialSizes::of_world(&world).records_most;
        let changed = DemoSettings {
            output_records_most: DemoSettings::default().output_records_most * 4,
            ..DemoSettings::default()
        };
        assert_ne!(u64::from(changed.output_records_most), held as u64);
        let sizes = TrialSizes::of_world_with(&world, &changed);
        assert_eq!(
            sizes.records_most as u64,
            u64::from(changed.output_records_most)
        );
        assert_eq!(
            TrialSizes::of_world(&world).records_most,
            held,
            "the world kept the old copy"
        );
        Ok(())
    }

    /// A size of the stage written for the track alone asks the service, which reads it in the world:
    /// the change of a module gives the common values only. Fault seen failing: the sizes left out of
    /// what moves the look.
    #[test]
    fn the_look_of_the_stage_follows_the_sizes_of_its_world() -> Outcome {
        let track = TrackId::MAIN;
        let mut registry = registry_of_sets(
            HostKind::Game,
            &[(MODULE_NAME.0, DemoSettings::DECL)],
            FactSet::new(),
            None,
        )?;
        let mut world = swarm(0, 1, 0.0)?;
        world.install_settings(
            registry.track_born(track, None, None),
            registry.decl_index(),
        )?;
        let before = followed(&world)?;
        let most = OUTPUT_RECORDS_LEAST * 2;
        let mut batch = SettingsBatch::new();
        batch.push(
            1,
            session_write(
                DemoSettings::OUTPUT_RECORDS_MOST,
                Address::Track(TrackName::Id(track)),
                SettingValue::Unsigned(u64::from(most)),
            ),
        );
        let mut out = VersionOut::new();
        let mut version = registry
            .apply_batch(&mut batch, &mut out)
            .ok_or_else(|| format!("a version: {:?}", out.replies))?;
        let mut delta = version
            .take_delta(PublishTarget::Track(track))
            .ok_or("a delta")?;
        world.apply_settings_delta(&mut delta)?;
        assert_ne!(followed(&world)?, before);
        assert_eq!(
            TrialSizes::of_world(&world).records_most as u64,
            u64::from(most)
        );
        Ok(())
    }

    #[test]
    fn the_rules_are_not_read_again_when_another_set_moved() -> Outcome {
        let track = TrackId::MAIN;
        let mut registry = registry_of_sets(
            HostKind::Game,
            &[
                (MODULE_NAME.0, DemoSettings::DECL),
                (t3dd_ecs::MODULE_NAME.0, EcsSpatialSettings::DECL),
            ],
            FactSet::new(),
            None,
        )?;
        let mut world = swarm(0, 1, 0.0)?;
        world.install_settings(
            registry.track_born(track, None, None),
            registry.decl_index(),
        )?;
        let _report = world.run(&TAKE_RULES)?;
        assert_eq!(
            world.resource::<RulesLook>()?.looked_at,
            Some(world.settings_changed_at().0)
        );
        // A value no copy holds, kept while `demo.*` is not read again.
        world.resource_mut::<DemoRules>()?.spawn_per_step = 7;
        let _report = world.run(&TAKE_RULES)?;
        assert_eq!(
            world.resource::<DemoRules>()?.spawn_per_step,
            7,
            "nothing moved"
        );
        // Another set moves: the look follows it, the rules are not read again.
        let mut batch = SettingsBatch::new();
        batch.push(
            1,
            project_swap(
                registry.decl_index(),
                &[(
                    EcsSpatialSettings::LEVEL_PASS_MARGIN_NAME,
                    SettingValue::Float(2.0),
                )],
                1,
            ),
        );
        let mut out = VersionOut::new();
        let mut version = registry
            .apply_batch(&mut batch, &mut out)
            .ok_or_else(|| format!("a version: {:?}", out.replies))?;
        let mut delta = version
            .take_delta(PublishTarget::Track(track))
            .ok_or("a delta")?;
        let before = world.settings_changed_at();
        world.apply_settings_delta(&mut delta)?;
        assert_ne!(world.settings_changed_at(), before, "a copy moved");
        let _report = world.run(&TAKE_RULES)?;
        assert_eq!(
            world.resource::<RulesLook>()?.looked_at,
            Some(world.settings_changed_at().0)
        );
        assert_eq!(
            world.resource::<DemoRules>()?.spawn_per_step,
            7,
            "demo.* not read again"
        );
        Ok(())
    }

    /// A link that ends its source with its target: what takes a mover out of the world before
    /// the end of the swarm reaches it.
    #[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
    #[reflect(name = "tether.tether")]
    #[component(relation(targets = "one", on_target_destroyed = "destroy_source"))]
    struct Tether;

    /// The types of the tests of the links.
    static TETHERS: ComponentSet = component_set!(tether: Tether);
}
