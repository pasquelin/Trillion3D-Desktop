//! The expansion compiled against the registry it writes for: a set of the module `demo`
//! declared with the macros, as a module of a game writes it, entered in a registry, called
//! through the gate and sent by a system; the reload of its module; and the proof that a call
//! through the code the expansion writes allocates nothing.

use core::any::{Any, TypeId};

use t3dd_base::{HostKind, HostProfile, HostSet, IdSource, KnownModule, ModuleName, SessionSeed};
use t3dd_base::{TickIndex, TrackId};
use t3dd_command::{
    AuthorKind, CallOrigin, CallRequest, CallSource, Capabilities, CommandId, CommandRef,
    CommandSettingsValues, Effect, Entry, Grants, HostFacts, JobPriority, NoDocuments, NoResult,
    Phase, PlayInput, PlayKind, Registry, RegistryBuilder, Resumable, Scope, SentCommandSink,
    ShippedOutput, Status, StepSink, SystemSendable, TypedCommand, UndoKind, WorldAccess,
    WorldRead, codes,
};
use t3dd_command::{command_args, command_result, command_set};

type Outcome = Result<(), Box<dyn std::error::Error>>;

/// The arguments of the walk of a player: two numbers, `Copy`, a game action's.
#[command_args]
#[reflect(name = "demo.walk_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WalkArgs {
    /// Along the first axis, from -1 to 1.
    #[reflect(range(-1.0..=1.0))]
    pub x: f32,
    /// Along the second axis, from -1 to 1.
    #[reflect(range(-1.0..=1.0))]
    pub y: f32,
}

/// The arguments of the counter.
#[command_args]
#[reflect(name = "demo.counter_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct CounterArgs {
    /// The value to set.
    #[reflect(range(0..=1000))]
    pub value: u32,
}

/// Two numbers to add.
#[command_args]
#[reflect(name = "demo.sum_args", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SumArgs {
    /// The first.
    #[reflect(range(0..=1000))]
    pub a: u32,
    /// The second.
    #[reflect(range(0..=1000))]
    pub b: u32,
}

/// A value of the counter.
#[command_result]
#[reflect(name = "demo.counter", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Counter {
    /// The value.
    pub value: u32,
}

/// The state of the world of the tests: a counter and the last walk.
#[derive(Default)]
struct DemoState {
    counter: u32,
    walked: (f32, f32),
}

/// A set of the module `demo`, declared as a module of a game declares its own.
#[command_set(module = "demo")]
pub mod demo {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, HandlerResult, JobCtx, JobStep, NoResult, ObserveCtx,
        Plan, PlayCtx, with_resource_mut,
    };

    use super::{Counter, CounterArgs, DemoState, SumArgs, WalkArgs};

    /// Add two numbers.
    ///
    /// Answers their sum; changes nothing.
    #[command(name = "demo.sum.get", effect = observe, phase = immediate, idempotent,
              example(args = r#"{"a": 1, "b": 2}"#, result = r#"{"value": 3}"#))]
    pub fn sum(args: &SumArgs, _ctx: &ObserveCtx<'_>) -> Result<Counter, CommandError> {
        Ok(Counter {
            value: args.a + args.b,
        })
    }

    /// Set the counter of the world; nothing to do when it holds the value already.
    #[command(name = "demo.counter.set", effect = control, alloc_free, idempotent,
              example(args = r#"{"value": 4}"#))]
    pub fn set_counter(
        args: CounterArgs,
        result: &mut Counter,
        ctx: &mut ControlCtx<'_>,
    ) -> HandlerResult {
        let changed = with_resource_mut::<DemoState, _>(ctx.world()?, |state| {
            let changed = state.counter != args.value;
            state.counter = args.value;
            changed
        })?;
        result.value = args.value;
        Ok(if changed {
            Applied::Done
        } else {
            Applied::Unchanged
        })
    }

    /// What `demo.counter.set` would change.
    #[plan]
    pub fn set_counter_plan(
        _args: &CounterArgs,
        _ctx: &ObserveCtx<'_>,
    ) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    /// Walk the player of the stamp: a game action.
    #[command(name = "demo.walk.run", play = input, rate = 30 per second, alloc_free,
              example(args = r#"{"x": 1.0, "y": 0.0}"#))]
    pub fn walk(args: WalkArgs, ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
        with_resource_mut::<DemoState, _>(ctx.world(), |state| state.walked = (args.x, args.y))?;
        Ok(NoResult::default())
    }

    /// What `demo.walk.run` would change.
    #[plan]
    pub fn walk_plan(_args: &WalkArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    /// Bake the counter, step by step, in the background band.
    #[command(name = "demo.bake.run", effect = observe, phase = background,
              priority = background, resumable = checkpoint, scope = global,
              example(args = "{}"))]
    pub fn bake(
        _args: &NoResult,
        result: &mut Counter,
        _ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        result.value += 1;
        Ok(JobStep::Done)
    }

    /// The counter changed.
    #[event_topic(name = "demo.counter.changed")]
    pub type CounterChanged = Counter;
}

/// A set whose module and functions are private, as most sets are: only its list leaves it.
/// Warnings fail the build, so a part of the expansion that nothing uses would fail it.
#[command_set(module = "quiet")]
mod quiet {
    use t3dd_command::{CommandError, EditCtx, NoArgs, NoResult, ObserveCtx, Plan};

    /// Rename the quiet document.
    #[command(name = "quiet.name.set", effect = edit, undo = step, example(args = "{}"))]
    fn rename(_args: &NoArgs, _ctx: &mut EditCtx<'_>) -> Result<NoResult, CommandError> {
        Ok(NoResult::default())
    }

    /// What `quiet.name.set` would change.
    #[plan]
    fn rename_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    /// The quiet document was renamed.
    #[event_topic(name = "quiet.name.changed")]
    type NameChanged = NoResult;
}

/// A set of prepared commands: a global `persist` whose preparation answers alone or starts
/// its job, and a global background job of class `control` that reads a file, then poses it
/// at node S2, giving back what its preparation took.
#[command_set(module = "files")]
mod files {
    use t3dd_command::{
        Applied, CommandError, ControlCtx, EditCtx, JobCtx, JobStep, NoArgs, NoResult, ObserveCtx,
        PersistCtx, Plan, Prepared,
    };

    /// Save the files of the module.
    #[command(name = "files.state.save", effect = persist, scope = global,
              prepared_at_boundary = save_prepare, example(args = "{}"))]
    fn save(_args: &NoArgs, ctx: &mut PersistCtx<'_>) -> Result<NoResult, CommandError> {
        let _copied = ctx.handed();
        Ok(NoResult::default())
    }

    /// What `files.state.save` would change.
    #[plan]
    fn save_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    fn save_prepare(
        _args: &NoArgs,
        _result: &mut NoResult,
        ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        if ctx.site().dry_run() {
            return Ok(Prepared::Answered(Applied::Unchanged));
        }
        Ok(Prepared::Job(Box::new(0_u32)))
    }

    /// Read a file of the module, then pose it.
    #[command(name = "files.text.read", effect = control, phase = background, scope = global,
              prepared_at_boundary = read_prepare, applied_at_boundary = read_apply,
              example(args = "{}"))]
    fn read(
        _args: &NoArgs,
        _result: &mut NoResult,
        ctx: &mut JobCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let _held = ctx.handed();
        Ok(JobStep::Done)
    }

    /// What `files.text.read` would change.
    #[plan]
    fn read_plan(_args: &NoArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }

    fn read_prepare(
        _args: &NoArgs,
        _result: &mut NoResult,
        _ctx: &mut ControlCtx<'_>,
    ) -> Result<Prepared, CommandError> {
        Ok(Prepared::Later)
    }

    fn read_apply(
        _args: &NoArgs,
        _result: &mut NoResult,
        ctx: &mut EditCtx<'_>,
    ) -> Result<JobStep, CommandError> {
        let _given_back = (ctx.take_handed(), ctx.job_outcome(), ctx.dry_run());
        Ok(JobStep::Done)
    }
}

/// The directory of the modules of the tests.
static DIRECTORY: &[KnownModule] = &[
    KnownModule {
        name: ModuleName("demo"),
        extra_domains: &[],
        hosts: HostSet::of(&HostKind::ALL),
    },
    KnownModule {
        name: ModuleName("quiet"),
        extra_domains: &[],
        hosts: HostSet::of(&HostKind::ALL),
    },
    KnownModule {
        name: ModuleName("files"),
        extra_domains: &[],
        hosts: HostSet::of(&HostKind::ALL),
    },
];

#[test]
fn prepared_commands_enter_the_registry() -> Outcome {
    let settings = CommandSettingsValues::with_rules(None, 1 << 30);
    let mut builder = RegistryBuilder::new(DIRECTORY, &settings, host());
    builder.add_set(&files::SET)?;
    let registry = builder.freeze()?;
    let save = registry
        .decl(
            registry
                .find("files.state.save")
                .ok_or("files.state.save")?,
        )
        .ok_or("decl")?;
    assert!(matches!(save.entry, Entry::Persist(_)));
    assert_eq!(save.scope, Scope::Global);
    assert!(save.prepare.is_some() && save.apply.is_none());
    let read = registry
        .decl(registry.find("files.text.read").ok_or("files.text.read")?)
        .ok_or("decl")?;
    assert!(matches!(
        read.entry,
        Entry::Background {
            effect: Effect::Control,
            ..
        }
    ));
    assert!(read.prepare.is_some() && read.apply.is_some());
    Ok(())
}

#[test]
fn private_set_enters_the_registry() -> Outcome {
    let settings = CommandSettingsValues::with_rules(None, 1 << 30);
    let mut builder = RegistryBuilder::new(DIRECTORY, &settings, host());
    builder.add_set(&quiet::SET)?;
    let registry = builder.freeze()?;
    let rename = registry
        .decl(registry.find("quiet.name.set").ok_or("quiet.name.set")?)
        .ok_or("decl")?;
    assert!(matches!(rename.entry, Entry::Edit(_)));
    assert_eq!(rename.undo, UndoKind::Step);
    assert!(registry.topic("quiet.name.changed").is_some());
    Ok(())
}

/// The facts of the host of the tests.
fn host() -> HostFacts {
    HostFacts {
        kind: HostKind::Game,
        profile: HostProfile::Development,
        output: ShippedOutput::Development,
        capabilities: Capabilities::NONE,
        caller_may_wait: true,
        session_seed: SessionSeed(0xa1),
        steps_per_second: 120,
        project_fingerprint: 0x7e57,
    }
}

/// A registry of the foundation, with the set of `demo` when `with_demo`, after `previous`.
fn registry(
    with_demo: bool,
    previous: Option<&Registry>,
) -> Result<Registry, Box<dyn std::error::Error>> {
    let settings = CommandSettingsValues::with_rules(None, 1 << 30);
    let mut builder = RegistryBuilder::new(DIRECTORY, &settings, host());
    builder.add_set(&t3dd_command::CORE_SET)?;
    if with_demo {
        builder.add_set(&demo::SET)?;
    }
    if let Some(previous) = previous {
        builder.after(previous);
    }
    Ok(builder.freeze()?)
}

#[test]
fn declared_set_enters_the_registry() -> Outcome {
    let registry = registry(true, None)?;
    let walk = registry
        .decl(registry.find("demo.walk.run").ok_or("demo.walk.run")?)
        .ok_or("decl")?;
    assert_eq!(walk.play, PlayKind::Input);
    assert_eq!(walk.play_rate, 30);
    assert!(walk.alloc_free && walk.plan.is_some());
    assert!(matches!(walk.entry, Entry::Play(_)));
    assert_eq!(walk.effect(), Effect::Control);
    assert_eq!(walk.summary, "Walk the player of the stamp: a game action.");
    let sum = registry
        .decl(registry.find("demo.sum.get").ok_or("demo.sum.get")?)
        .ok_or("decl")?;
    assert_eq!(
        (sum.phase, sum.effect()),
        (Phase::Immediate, Effect::Observe)
    );
    assert_eq!(sum.details, "Answers their sum; changes nothing.");
    assert!(sum.idempotent && sum.plan.is_none());
    assert_eq!(sum.examples[0].result, Some(r#"{"value": 3}"#));
    let bake = <demo::BakeCommand as TypedCommand>::DECL;
    assert!(matches!(
        bake.entry,
        Entry::Background {
            effect: Effect::Observe,
            ..
        }
    ));
    assert_eq!(
        (bake.priority, bake.resumable, bake.scope),
        (
            JobPriority::Background,
            Resumable::Checkpoint,
            Scope::Global
        )
    );
    assert_eq!(bake.undo, UndoKind::None);
    // The type of a command, its declaration and the list of its set share one address.
    assert!(core::ptr::eq(
        <demo::SetCounterCommand as TypedCommand>::DECL,
        demo::SET.commands[1]
    ));
    assert_eq!(demo::SET.module, Some(ModuleName("demo")));
    assert_eq!(demo::COUNTER_CHANGED.name, "demo.counter.changed");
    assert_eq!(demo::SET.topics.len(), 1);
    Ok(())
}

/// A command a system may send is of its track; a game action is one.
fn sendable<C: SystemSendable>() -> &'static str {
    C::DECL.name
}

/// A game action, for the lanes of the paired tracks.
fn input<C: PlayInput>() -> &'static str {
    C::DECL.name
}

#[test]
fn typed_commands_follow_their_declaration() {
    assert_eq!(sendable::<demo::WalkCommand>(), "demo.walk.run");
    assert_eq!(sendable::<demo::SetCounterCommand>(), "demo.counter.set");
    assert_eq!(input::<demo::WalkCommand>(), "demo.walk.run");
    assert_eq!(demo::WalkCommand::REF, CommandRef::new("demo.walk.run"));
}

#[test]
fn gate_calls_the_typed_handler() -> Outcome {
    let registry = registry(true, None)?;
    let mut source = CallSource::new(
        1,
        CallOrigin::Local,
        Grants::NONE.grant_all(),
        (AuthorKind::Person, 0),
        true,
    );
    let envelope = registry
        .call(
            &mut source,
            CallRequest::json("demo.sum.get", r#"{"a": 20, "b": 22}"#),
        )
        .ready()
        .ok_or("immediate")?;
    assert_eq!(envelope.status, Status::Done);
    assert_eq!(
        envelope.result_as::<Counter>(),
        Some(&Counter { value: 42 })
    );
    let refused = registry
        .call(
            &mut source,
            CallRequest::json("demo.sum.get", r#"{"a": 2000}"#),
        )
        .ready()
        .ok_or("immediate")?;
    assert_eq!(refused.error_code(), Some(codes::INVALID_ARGUMENTS));
    Ok(())
}

/// A world of the tests: one state.
#[derive(Default)]
struct TestWorld {
    state: DemoState,
}

impl WorldRead for TestWorld {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        let found = id == TypeId::of::<DemoState>();
        if found {
            f(&self.state);
        }
        found
    }

    fn as_any(&self) -> &dyn Any {
        self
    }
}

impl WorldAccess for TestWorld {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        let found = id == TypeId::of::<DemoState>();
        if found {
            f(&mut self.state);
        }
        found
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }
}

/// What a system's commands report: counted, never stored.
struct Sink<'r> {
    registry: &'r Registry,
    steps: NoDocuments,
    ids: IdSource,
    rank: u32,
    done: u32,
    unchanged: u32,
    failed: u32,
}

impl SentCommandSink for Sink<'_> {
    fn registry(&self) -> &Registry {
        self.registry
    }

    fn tick(&self) -> TickIndex {
        TickIndex(1)
    }

    fn track(&self) -> TrackId {
        TrackId::from_raw(0)
    }

    fn steps(&mut self) -> &mut dyn StepSink {
        &mut self.steps
    }

    fn ids(&mut self) -> &mut IdSource {
        &mut self.ids
    }

    fn next_rank(&mut self) -> u32 {
        self.rank += 1;
        self.rank
    }

    fn record(&mut self, _command: CommandId, status: Status) {
        match status {
            Status::Done => self.done += 1,
            Status::Unchanged => self.unchanged += 1,
            _ => self.failed += 1,
        }
    }
}

#[test]
fn call_through_the_expansion_allocates_nothing() -> Outcome {
    let registry = registry(true, None)?;
    let mut world = TestWorld::default();
    let mut sink = Sink {
        registry: &registry,
        steps: NoDocuments,
        ids: IdSource::new(SessionSeed(0xa1), 0)?,
        rank: 0,
        done: 0,
        unchanged: 0,
        failed: 0,
    };
    let walk = WalkArgs { x: 0.5, y: -1.0 };
    let counter = CounterArgs { value: 7 };
    // Warm: the first call of each path, then counted.
    t3dd_command::run_sent::<demo::WalkCommand>(&walk, &mut world, &mut sink);
    t3dd_command::run_sent::<demo::SetCounterCommand>(&counter, &mut world, &mut sink);
    let counted = allocation_counter::measure(|| {
        for _ in 0..64 {
            t3dd_command::run_sent::<demo::WalkCommand>(&walk, &mut world, &mut sink);
            t3dd_command::run_sent::<demo::SetCounterCommand>(&counter, &mut world, &mut sink);
        }
    })
    .count_total;
    assert_eq!(counted, 0);
    assert_eq!(world.state.walked, (0.5, -1.0));
    assert_eq!(world.state.counter, 7);
    // The first set changed the counter; every later one found it there already.
    assert_eq!((sink.done, sink.unchanged, sink.failed), (66, 64, 0));
    Ok(())
}

#[test]
fn reload_rereg_commands_same_names() -> Outcome {
    let first = registry(true, None)?;
    let names: Vec<&str> = first.decls().map(|decl| decl.name).collect();
    let topics: Vec<&str> = first.topic_decls().map(|(topic, _)| topic.name).collect();
    let fingerprint = first.fingerprint();
    let demo_count = demo::SET.commands.len();
    let mut previous = first;
    for round in 1..=3 {
        // The step `stop` of the module withdraws its commands and its topics.
        let without = registry(false, Some(&previous))?;
        assert_eq!(without.len(), names.len() - demo_count, "round {round}");
        assert!(without.find("demo.walk.run").is_none(), "round {round}");
        assert!(
            without.topic("demo.counter.changed").is_none(),
            "round {round}"
        );
        assert_eq!(
            without
                .resolve(&demo::WalkCommand::REF)
                .err()
                .map(|error| error.code()),
            Some(codes::REF_DANGLING),
            "round {round}"
        );
        // Its step `declare`, replayed, puts them back under the same names.
        let back = registry(true, Some(&without))?;
        let again: Vec<&str> = back.decls().map(|decl| decl.name).collect();
        assert_eq!(again, names, "round {round}");
        let again: Vec<(&str, u32)> = back
            .topic_decls()
            .map(|(topic, subscribers)| (topic.name, subscribers))
            .collect();
        assert_eq!(again.len(), topics.len(), "round {round}");
        assert!(
            again
                .iter()
                .zip(&topics)
                .all(|((name, subscribers), first)| name == first && *subscribers == 0),
            "round {round}: {again:?}"
        );
        assert_eq!(back.fingerprint(), fingerprint, "round {round}");
        assert_eq!(back.generation(), 1 + 2 * round, "round {round}");
        let id = back.resolve(&demo::WalkCommand::REF)?;
        assert_eq!(back.decl(id).map(|decl| decl.name), Some("demo.walk.run"));
        assert!(core::ptr::eq(
            back.decl(id).ok_or("decl")?,
            <demo::WalkCommand as TypedCommand>::DECL
        ));
        previous = back;
    }
    Ok(())
}

#[test]
fn no_result_is_the_foundations() {
    // The arguments of `demo.bake.run` are the foundation's own empty type.
    let _: <demo::BakeCommand as TypedCommand>::Args = NoResult::default();
}
