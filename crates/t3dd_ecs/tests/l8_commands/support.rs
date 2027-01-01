//! The bench of the commands of the world: a registry of the foundation and of the commands of
//! the world, the main track opened on it, and a world that keeps its hierarchy, lent to the
//! boundary as a track lends it. A call goes through the gate, then node 1 plays the writes on
//! the world, then node 2 plays the reads on the world or on a share of its storage; its
//! answer is read back as the type of its result.

use std::num::NonZeroU32;

use t3dd_base::{Nanos, TickIndex, TrackId};
use t3dd_command::test_support::{KeptAnswers, local_person, result_of};
use t3dd_command::{
    BoundaryBudget, BoundaryInput, BoundaryReads, CallRequest, CallSource, CallTicket, Envelope,
    NoDocuments, PlayLimits, Registry, Status, TrackCommands, apply_surface_writes,
    boundary_read_count, play_boundary_reads,
};
use t3dd_ecs::spatial::{GlobalPlacement, ParentLink, Placement, SPATIAL_RESOURCES, SPATIAL_TYPES};
use t3dd_ecs::test_support::{reflected, test_world};
use t3dd_ecs::{
    Component, EntityHandle, ReflectedValues, RelationOrder, StorageShare, TypeRegistry, World,
    component_set,
};
use t3dd_reflect::Reflect;

use t3dd_base::test_support::Outcome;

/// A count of life, its changes marked row by row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "game.health")]
#[component(tracking = "rows")]
pub struct Health(pub u32);

/// Whether an entity is seen: a switch per row.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "game.visible")]
#[component(toggle)]
pub struct Visible;

/// What an entity follows: one target, removed with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "game.follows")]
#[component(relation(targets = "one", on_target_destroyed = "remove"))]
pub struct Follows;

/// Who an entity knows: many targets, ordered by rank.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "game.knows")]
#[component(relation(targets = "many", on_target_destroyed = "remove", ordered))]
pub struct Knows {
    pub rank: u32,
}

impl RelationOrder for Knows {
    fn order_key(&self) -> u32 {
        self.rank
    }
}

/// What an entity is tethered to: one target, the source destroyed with it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "game.tethered")]
#[component(relation(targets = "one", on_target_destroyed = "destroy_source"))]
pub struct Tethered;

/// The types of the game of the tests.
pub static GAME: t3dd_ecs::ComponentSet =
    component_set!(game: Health, Visible, Follows, Knows, Tethered);

/// The types the tests declare, in this order: the module `spatial`, then the game.
pub fn declared() -> TypeRegistry {
    let mut types = TypeRegistry::new();
    types.declare(&SPATIAL_TYPES);
    types.declare(&GAME);
    types.declare_resources(&SPATIAL_RESOURCES);
    types
}

/// The bench: the registry, the main track, the world and the person who calls.
pub struct Bench {
    pub registry: Registry,
    track: TrackCommands,
    pub world: World,
    source: CallSource,
    limits: PlayLimits,
    tick: u64,
    /// The answers to other calls met while looking for one.
    answers: KeptAnswers,
}

impl Bench {
    /// A bench whose world holds the types of `declared`, which the registry publishes for a
    /// reload.
    pub fn new() -> Outcome<Self> {
        Self::publishing(declared())
    }

    /// A bench whose world holds the types of `declared`, the registry publishing `published`
    /// for a reload: the declarations of a code of the game reloaded.
    pub fn publishing(published: TypeRegistry) -> Outcome<Self> {
        Self::holding(declared(), published)
    }

    /// A bench whose world holds the types of `types`, the registry publishing `published`.
    pub fn holding(types: TypeRegistry, published: TypeRegistry) -> Outcome<Self> {
        Self::around(test_world(types)?, published)
    }

    /// A bench on `world`, which holds no table of reads yet.
    pub fn on(world: World) -> Outcome<Self> {
        Self::around(world, declared())
    }

    /// A bench on `world`, the registry publishing `published`.
    fn around(mut world: World, published: TypeRegistry) -> Outcome<Self> {
        let registry = t3dd_command::test_support::test_registry(
            &[&t3dd_command::CORE_SET, &t3dd_ecs::commands::SET],
            vec![Box::new(published)],
        )?;
        let rate = NonZeroU32::new(registry.host().steps_per_second).ok_or("a rate of steps")?;
        let limits = PlayLimits::with_rules(rate);
        let track = registry
            .open_track(TrackId::MAIN, &limits)
            .map_err(|error| format!("the main track opens: {error:?}"))?;
        world.insert_resource(BoundaryReads::new(&track))?;
        Ok(Self {
            registry,
            track,
            world,
            source: local_person(true),
            limits,
            tick: 0,
            answers: KeptAnswers::default(),
        })
    }

    /// Calls `name` with `args`; reads at node 2 on a share of the storage when `on_share`.
    fn answer(&mut self, request: CallRequest<'_>, on_share: bool) -> Outcome<Box<Envelope>> {
        let name = request.name.to_owned();
        let invocation = match self.registry.call(&mut self.source, request) {
            CallTicket::Ready(envelope) => return Ok(envelope),
            CallTicket::Queued(invocation) => invocation,
        };
        let step_ns = 1_000_000_000 / u64::from(self.registry.host().steps_per_second.max(1));
        apply_surface_writes(
            &self.registry,
            BoundaryInput {
                world: &mut self.world,
                steps: &mut NoDocuments,
                tick: TickIndex(self.tick),
                opens_step: true,
                track: TrackId::MAIN,
                budget: BoundaryBudget::with_defaults(step_ns),
                play_limits: self.limits,
                commands: &mut self.track,
                hook: None,
                owner_state: None,
            },
        );
        self.tick += 1;
        let reads = boundary_read_count(&self.world);
        if on_share {
            let share: StorageShare = self.world.storage_binding()?.share();
            play_boundary_reads(&self.registry, &share, 0..reads, Nanos(u64::MAX));
        } else {
            play_boundary_reads(&self.registry, &self.world, 0..reads, Nanos(u64::MAX));
        }
        self.answers
            .take(&self.registry, invocation)
            .ok_or_else(|| format!("{name} gave no answer").into())
    }

    /// The result of `name` called with `args`, read as `T`, its reads on the world.
    pub fn call<T: Reflect + Clone>(&mut self, name: &str, args: &str) -> Outcome<T> {
        let envelope = self.answer(CallRequest::json(name, args), false)?;
        Ok(result_of(name, &envelope)?)
    }

    /// The result of `name` called with `args`, read as `T`, its reads on a share of the
    /// storage, as node 2 of a step reads.
    pub fn call_on_share<T: Reflect + Clone>(&mut self, name: &str, args: &str) -> Outcome<T> {
        let envelope = self.answer(CallRequest::json(name, args), true)?;
        Ok(result_of(name, &envelope)?)
    }

    /// The member `way_back` of the answer of `name` called with `args`, which goes through.
    pub fn way_back(&mut self, name: &str, args: &str) -> Outcome<serde_json::Value> {
        let envelope = self.answer(CallRequest::json(name, args), false)?;
        if envelope.error.is_some() {
            return Err(format!("{name} {args}: {envelope:?}").into());
        }
        Ok(envelope.json_value(&self.registry)["way_back"].clone())
    }

    /// Calls `name` with `args`, then the command its answer names: the name of that command.
    pub fn undone(&mut self, name: &str, args: &str) -> Outcome<String> {
        let back = self.way_back(name, args)?;
        let command = back["command"]
            .as_str()
            .ok_or_else(|| format!("{name} {args} names no way back: {back}"))?;
        self.way_back(command, &back["args"].to_string())?;
        Ok(command.to_owned())
    }

    /// The plan of a dry run of `name` with `args`.
    pub fn plan(&mut self, name: &str, args: &str) -> Outcome<t3dd_command::Plan> {
        let envelope = self.answer(CallRequest::json(name, args).dry_run(), false)?;
        Ok(result_of(name, &envelope)?)
    }

    /// The plan of a dry run of `name` with `args`, read on a share of the storage, as node 2
    /// of a step reads.
    pub fn plan_on_share(&mut self, name: &str, args: &str) -> Outcome<t3dd_command::Plan> {
        let envelope = self.answer(CallRequest::json(name, args).dry_run(), true)?;
        Ok(result_of(name, &envelope)?)
    }

    /// The code the plan of `name` with `args` is refused with.
    pub fn plan_refusal(&mut self, name: &str, args: &str) -> Outcome<String> {
        let envelope = self.answer(CallRequest::json(name, args).dry_run(), false)?;
        let error = envelope.error.as_ref().ok_or("the plan is refused")?;
        Ok(error.0.code.as_str().to_owned())
    }

    /// The code `name` called with `args` is refused with.
    pub fn refusal(&mut self, name: &str, args: &str) -> Outcome<String> {
        Ok(self.refusal_text(name, args)?.0)
    }

    /// The code and the text `name` called with `args` is refused with.
    pub fn refusal_text(&mut self, name: &str, args: &str) -> Outcome<(String, String)> {
        let envelope = self.answer(CallRequest::json(name, args), false)?;
        if envelope.status == Status::Done {
            return Err(format!("{name} {args} was not refused").into());
        }
        let error = envelope.error.as_ref().ok_or("an error")?;
        Ok((error.0.code.as_str().to_owned(), error.0.to_string()))
    }

    /// An entity placed `local` in the world, under `parent` if any, its global placement
    /// computed from that of its parent, as the propagation leaves it.
    pub fn spawn(
        &mut self,
        local: Placement,
        parent: Option<EntityHandle>,
    ) -> Outcome<EntityHandle> {
        let global = match parent {
            Some(parent) => reflected::<GlobalPlacement>(&self.world, parent)?.then_local(&local),
            None => GlobalPlacement::of_root(&local),
        };
        let entity = match parent {
            Some(parent) => self.world.create_now(&mut ReflectedValues(&[
                (Placement::DECL, &local),
                (GlobalPlacement::DECL, &global),
                (ParentLink::DECL, &ParentLink { parent }),
            ]))?,
            None => self.world.create_now(&mut ReflectedValues(&[
                (Placement::DECL, &local),
                (GlobalPlacement::DECL, &global),
            ]))?,
        };
        Ok(entity)
    }

    /// Two entities to link: a target of `Health(1)`, then a source of `Health(2)`.
    pub fn target_and_source(&mut self) -> Outcome<(EntityHandle, EntityHandle)> {
        let target = self
            .world
            .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(1))]))?;
        let source = self
            .world
            .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(2))]))?;
        Ok((target, source))
    }
}

/// The text of `entity`, as the commands write it.
pub fn text(entity: EntityHandle) -> String {
    entity.to_string()
}
