//! What the tests of this crate and of the crates that lend a world to commands share, and nothing
//! the crate ships (docs/regles/07-conventions-rust.md, the section on the test aids shared between
//! crates; docs/design/commandes.md amendment 50 point 2 (b)): the two forms of a world of the
//! tests, each written once; one service lot and the gate of the commands of the tests, each
//! written once.

use core::any::{Any, TypeId};
use core::num::NonZeroU32;
use core::time::Duration;
use std::sync::Arc;
use std::time::Instant;

use t3dd_base::{EngineError, HostKind, HostProfile, SessionSeed, TickIndex};
use t3dd_reflect::Reflect;

use crate::context::{WorldAccess, WorldRead};
use crate::{
    BoundaryBudget, BoundaryInput, BoundaryReads, CallRequest, CallSource, CallTicket,
    Capabilities, Envelope, GlobalCommands, Grants, HistoryBounds, HistoryStore, HostFacts,
    MAIN_TRACK, PlayLimits, Registry, ShippedOutput, Status, TrackCommands, apply_global_writes,
    apply_surface_writes,
};

/// A world of the tests that holds a list of resources, each found by its type: the first of
/// the type answers.
#[derive(Default)]
pub struct ResourceList {
    /// The resources, in the order they were given.
    pub resources: Vec<Box<dyn Any + Send + Sync>>,
}

impl ResourceList {
    /// A world of `resources`.
    pub fn new(resources: Vec<Box<dyn Any + Send + Sync>>) -> Self {
        Self { resources }
    }

    /// The resource of type `T`, to write; `None` when the world has none.
    pub fn resource<T: 'static>(&mut self) -> Option<&mut T> {
        self.resources
            .iter_mut()
            .find_map(|resource| resource.as_mut().downcast_mut::<T>())
    }
}

impl WorldRead for ResourceList {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        for resource in &self.resources {
            let any: &dyn Any = resource.as_ref();
            if any.type_id() == id {
                f(any);
                return true;
            }
        }
        false
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl WorldAccess for ResourceList {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        for resource in &mut self.resources {
            let any: &mut dyn Any = resource.as_mut();
            if (*any).type_id() == id {
                f(any);
                return true;
            }
        }
        false
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// A world of the tests that holds one resource, given typed back to the test, and answers
/// for its type alone: what a service lot lends a node (the settings service to node S2, the
/// table of reads to the boundary of a track).
#[derive(Default)]
pub struct OneResource<T>(pub T);

impl<T: Any + Send + Sync> WorldRead for OneResource<T> {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        let found = id == TypeId::of::<T>();
        if found {
            f(&self.0);
        }
        found
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl<T: Any + Send + Sync> WorldAccess for OneResource<T> {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        let found = id == TypeId::of::<T>();
        if found {
            f(&mut self.0);
        }
        found
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// The host the registries of the commands of the tests serve: a game in development, without
/// capability, whose caller may wait, playing 120 steps a second; a test that needs another host
/// changes its fields (`HostFacts { kind: HostKind::Tool, ..test_host() }`).
pub fn test_host() -> HostFacts {
    HostFacts {
        kind: HostKind::Game,
        profile: HostProfile::Development,
        output: ShippedOutput::Development,
        capabilities: Capabilities::NONE,
        caller_may_wait: true,
        session_seed: SessionSeed(TEST_SEED),
        steps_per_second: TEST_STEPS_PER_SECOND,
        project_fingerprint: TEST_FINGERPRINT,
    }
}

/// Fixed (structure): the seed of the session of the host of the tests.
const TEST_SEED: u64 = 0x5e;
/// Fixed (structure): the fingerprint of the project of the host of the tests.
const TEST_FINGERPRINT: u64 = 0x5e7;
/// Fixed (structure): the steps a second the host of the tests plays.
const TEST_STEPS_PER_SECOND: u32 = 120;

/// Fixed (structure): the history the main track of the tests keeps, far more than their calls
/// record.
pub const TEST_HISTORY: HistoryBounds = HistoryBounds {
    max_steps: 100,
    max_bytes: 1 << 20,
};

/// Fixed (structure): the nanoseconds of a second, from which the step of the main track of the
/// tests is counted.
const NANOS_PER_SECOND: u64 = 1_000_000_000;

/// One service lot of the tests, as the host runs it: the boundary of the main track, then node
/// S2 on the world the test lends.
pub struct ServicePass {
    main: TrackCommands,
    /// What the boundary of the main track reads: its table of reads.
    boundary: OneResource<BoundaryReads>,
    history: HistoryStore,
    global: GlobalCommands,
    limits: PlayLimits,
    step_ns: u64,
    tick: u64,
}

impl ServicePass {
    /// The service lot of `registry`, its main track playing `steps_per_second`: the main track
    /// and node S2 opened.
    pub fn open(registry: &Registry, steps_per_second: u32) -> Result<Self, String> {
        let rate = NonZeroU32::new(steps_per_second).ok_or("a rate of steps")?;
        let limits = PlayLimits::with_rules(rate);
        let main = registry
            .open_track(MAIN_TRACK, &limits)
            .map_err(|error| format!("the main track opens: {error:?}"))?;
        Ok(Self {
            boundary: OneResource(BoundaryReads::new(&main)),
            main,
            history: HistoryStore::new(TEST_HISTORY),
            global: registry.open_global().ok_or("the state of node S2 opens")?,
            limits,
            step_ns: NANOS_PER_SECOND / u64::from(rate.get()),
            tick: 0,
        })
    }

    /// The step the next lot plays.
    pub fn tick(&self) -> u64 {
        self.tick
    }

    /// The duration of a step of the main track, in nanoseconds.
    pub fn step_ns(&self) -> u64 {
        self.step_ns
    }

    /// One lot: the boundary of the main track, then node S2 on `lent`; the calls each applied.
    pub fn run(&mut self, registry: &Registry, lent: &mut dyn WorldAccess) -> (u32, u32) {
        let boundary = apply_surface_writes(
            registry,
            BoundaryInput {
                world: &mut self.boundary,
                steps: &mut self.history,
                tick: TickIndex(self.tick),
                opens_step: true,
                track: MAIN_TRACK,
                budget: BoundaryBudget::with_defaults(self.step_ns),
                play_limits: self.limits,
                commands: &mut self.main,
                hook: None,
            },
        );
        let global = apply_global_writes(
            registry,
            self.global
                .input(lent, &mut self.history, TickIndex(self.tick), None, None),
        );
        self.tick += 1;
        (boundary.applied, global.applied)
    }
}

/// The gate of the commands of the tests: a person who may call every class, whose calls a
/// service lot runs on the world the test lends.
pub struct CommandGate {
    registry: Arc<Registry>,
    pass: ServicePass,
    source: CallSource,
}

impl CommandGate {
    /// The gate of `registry`, its main track playing `steps_per_second`.
    pub fn new(registry: &Arc<Registry>, steps_per_second: u32) -> Result<Self, String> {
        let mut source = CallSource::interface(1);
        source.set_grants(Grants::interface().grant_all());
        Ok(Self {
            registry: Arc::clone(registry),
            pass: ServicePass::open(registry, steps_per_second)?,
            source,
        })
    }

    /// Calls `name` with `args`; its answer, once the service lot that runs it is over.
    pub fn run(
        &mut self,
        world: &mut dyn WorldAccess,
        name: &str,
        args: &str,
    ) -> Result<Envelope, String> {
        self.call(world, CallRequest::json(name, args))
    }

    /// Calls `request`; its answer, once the service lot that runs it is over.
    pub fn call(
        &mut self,
        world: &mut dyn WorldAccess,
        request: CallRequest<'_>,
    ) -> Result<Envelope, String> {
        let name = request.name;
        let invocation = match self.registry.call(&mut self.source, request) {
            CallTicket::Ready(envelope) => return Ok(*envelope),
            CallTicket::Queued(invocation) => invocation,
        };
        self.pass(world);
        while let Some(envelope) = self.registry.take_outbound() {
            if envelope.invocation == invocation {
                return Ok(*envelope);
            }
        }
        Err(format!("{name} answers after its service lot"))
    }

    /// One service lot on `world`.
    pub fn pass(&mut self, world: &mut dyn WorldAccess) {
        self.pass.run(&self.registry, world);
    }

    /// The result of `name` called with `args`, read as `T`.
    pub fn result<T: Reflect + Clone>(
        &mut self,
        world: &mut dyn WorldAccess,
        name: &str,
        args: &str,
    ) -> Result<T, String> {
        let envelope = self.run(world, name, args)?;
        result_of(name, &envelope)
    }

    /// The result of `name` called with `args`, read as `T`: a command whose job runs on the
    /// scheduler, answered `pending` first, then by its end, which node S2 puts out at a later
    /// pass; at most `wait`.
    pub fn job_result<T: Reflect + Clone>(
        &mut self,
        world: &mut dyn WorldAccess,
        name: &str,
        args: &str,
        wait: Duration,
    ) -> Result<T, String> {
        let mut envelope = self.run(world, name, args)?;
        let start = Instant::now();
        while envelope.status == Status::Pending {
            if start.elapsed() > wait {
                return Err(format!("{name}: its job never ended"));
            }
            std::thread::yield_now();
            self.pass(world);
            while let Some(out) = self.registry.take_outbound() {
                if out.invocation == envelope.invocation {
                    envelope = *out;
                }
            }
        }
        result_of(name, &envelope)
    }

    /// The refusal of `name` called with `args`.
    pub fn refused(
        &mut self,
        world: &mut dyn WorldAccess,
        name: &str,
        args: &str,
    ) -> Result<EngineError, String> {
        self.run(world, name, args)?
            .error
            .map(|error| error.0)
            .ok_or_else(|| format!("{name} is refused"))
    }

    /// The code `name` called with `args` is refused with.
    pub fn refusal(
        &mut self,
        world: &mut dyn WorldAccess,
        name: &str,
        args: &str,
    ) -> Result<String, String> {
        self.refused(world, name, args)
            .map(|error| error.code.as_str().to_owned())
    }
}

/// The result of `name` its answer `envelope` carries, read as `T`; an error when it was not
/// done.
fn result_of<T: Reflect + Clone>(name: &str, envelope: &Envelope) -> Result<T, String> {
    if envelope.status != Status::Done {
        return Err(format!("{name}: {:?}", envelope.error));
    }
    envelope
        .result_as::<T>()
        .cloned()
        .ok_or_else(|| format!("{name} answers its result"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_list_answers_for_the_first_resource_of_a_type_and_no_other() {
        let mut world = ResourceList::new(vec![Box::new(1_u32), Box::new(2_u32), Box::new('a')]);
        let mut seen = None;
        assert!(world.with_resource(TypeId::of::<u32>(), &mut |any| {
            seen = any.downcast_ref::<u32>().copied();
        }));
        assert_eq!(seen, Some(1));
        assert!(world.with_resource_mut(TypeId::of::<char>(), &mut |any| {
            if let Some(c) = any.downcast_mut::<char>() {
                *c = 'b';
            }
        }));
        assert_eq!(world.resource::<char>().copied(), Some('b'));
        assert!(!world.with_resource(TypeId::of::<u64>(), &mut |_| {}));
    }

    #[test]
    fn one_resource_answers_for_its_type_alone() {
        let mut world = OneResource(5_u8);
        assert!(world.with_resource_mut(TypeId::of::<u8>(), &mut |any| {
            if let Some(n) = any.downcast_mut::<u8>() {
                *n += 1;
            }
        }));
        assert_eq!(world.0, 6);
        assert!(!world.with_resource(TypeId::of::<u16>(), &mut |_| {}));
    }
}
