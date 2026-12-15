//! The commands `module.*`, called through the gate of a registry where the board of a host is
//! published, as a person or an agent calls them: what they read, the plans of the switches,
//! and their refusals.

use core::sync::atomic::{AtomicU8, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use super::common::{
    Gate, Log, Witness, ask, board_registry, call, closed, command_settings, host_facts,
    prepare_and_attach, prepared_host, present, result, said_host, scheduler, serve, serve_until,
    switch_and_serve, values, witness, world,
};
use t3dd_base::test_support::Outcome;
use t3dd_base::{EngineError, HostKind, HostSet, KnownModule, ModuleName, MonotonicClock, TrackId};
use t3dd_command::test_support::{ResourceList, TestServiceLot};
use t3dd_command::{
    CallRequest, CallSource, CallTicket, CommandSet, Envelope, Plan, Registry, RegistryBuilder,
    Status,
};
use t3dd_ecs::{AuthorityCheck, World};
use t3dd_module::commands::{ChangeList, HostStatus, ModuleDescription, ModuleList};
use t3dd_module::commands::{
    ModuleDescribeCommand, ModuleDisableCommand, ModuleEnableCommand,
    ModuleGetSwitchOutcomeCommand, ModuleListChangesCommand, ModuleListCommand,
    ModuleStatusCommand,
};
use t3dd_module::{
    ChangeCause, HeldResource, ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleState,
    PrepareContext, PreparedModule, PresentModule, RunningModule, ServiceContext, StartOutput,
    codes,
};

static LOG: Log = Log::new();
static CORE: Witness = witness("core_part", &LOG);
static TOP: Witness = witness("top_part", &LOG);
static P_CORE: PresentModule = present("core_part", &[], &CORE);
/// It needs a fact, which `module.list` says.
static P_TOP: PresentModule = PresentModule {
    needs: &["device.gpu"],
    ..present("top_part", &["core_part"], &TOP)
};
static GUARD: Witness = witness("guard_part", &LOG);
/// A module whose switch needs the scope `admin`, which requires `core_part`.
static P_GUARD: PresentModule = PresentModule {
    switch_needs_admin: true,
    ..present("guard_part", &["core_part"], &GUARD)
};

/// The directory of this program: the two modules present, and one it does not hold.
static DIRECTORY: &[KnownModule] = &[
    KnownModule {
        name: ModuleName("core_part"),
        extra_domains: &[],
        hosts: HostSet::of(&[HostKind::Game]),
    },
    KnownModule {
        name: ModuleName("top_part"),
        extra_domains: &[],
        hosts: HostSet::of(&[HostKind::Game]),
    },
    KnownModule {
        name: ModuleName("far_part"),
        extra_domains: &["far_extra"],
        hosts: HostSet::of(&[HostKind::Game]),
    },
];

/// The directory of the program of the module whose switch needs the scope `admin`.
static GUARDED_DIRECTORY: &[KnownModule] = &[
    KnownModule {
        name: ModuleName("core_part"),
        extra_domains: &[],
        hosts: HostSet::of(&[HostKind::Game]),
    },
    KnownModule {
        name: ModuleName("guard_part"),
        extra_domains: &[],
        hosts: HostSet::of(&[HostKind::Game]),
    },
];

/// A registry of the commands `module.*`, the board of a host of the two modules published.
fn registry() -> Outcome<(Registry, ModuleHost)> {
    let host = ModuleHost::declare(
        &[&P_TOP, &P_CORE],
        DIRECTORY,
        values(),
        MonotonicClock::start(),
    )?;
    Ok((board_registry(&host, DIRECTORY)?, host))
}

#[test]
fn module_commands_enter_the_registry() -> Outcome {
    let (registry, host) = registry()?;
    for (name, has_plan) in [
        (ModuleListCommand::NAME, false),
        (ModuleDescribeCommand::NAME, false),
        (ModuleListChangesCommand::NAME, false),
        (ModuleEnableCommand::NAME, true),
        (ModuleDisableCommand::NAME, true),
    ] {
        let decl = registry
            .find(name)
            .and_then(|id| registry.decl(id))
            .ok_or_else(|| format!("{name} is declared"))?;
        assert_eq!(decl.plan.is_some(), has_plan, "{name}: its plan");
        assert!(!decl.examples.is_empty(), "{name}: an example");
    }
    for topic in ["module.started", "module.stopped", "module.stop_left_over"] {
        assert!(registry.topic(topic).is_some(), "{topic} is declared");
    }
    drop(registry);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// `module.list` says every module of the directory, in the order of the start then absent;
/// `module.describe` a module present; a module absent and a name unknown are told apart.
#[test]
fn module_list_and_describe_read_the_board() -> Outcome {
    let (registry, host) = registry()?;
    let list: ModuleList = result(&registry, ModuleListCommand::NAME, "{}")?;
    let seen: Vec<(&str, &str)> = list
        .modules
        .iter()
        .map(|entry| (entry.name.as_str(), entry.state.as_str()))
        .collect();
    assert_eq!(
        seen,
        [
            ("core_part", "off"),
            ("top_part", "off"),
            ("far_part", "absent")
        ]
    );
    assert_eq!(list.modules[1].requires, ["core_part"]);
    assert_eq!(list.modules[1].needs, ["device.gpu"]);
    assert!(list.modules.iter().all(|entry| entry.capability.is_empty()));
    assert_eq!(list.modules[2].domains, ["far_part", "far_extra"]);
    let described: ModuleDescription = result(
        &registry,
        ModuleDescribeCommand::NAME,
        r#"{"name":"top_part"}"#,
    )?;
    assert_eq!(described.requires, ["core_part"]);
    assert_eq!(described.rank, 1);
    assert_eq!(described.channels, ["top_part"]);
    assert_eq!(described.systems, ["witness.system"]);
    assert_eq!(described.last_cause, "", "no change yet");
    let core: ModuleDescription = result(
        &registry,
        ModuleDescribeCommand::NAME,
        r#"{"name":"core_part"}"#,
    )?;
    assert_eq!(core.required_by, ["top_part"]);
    let absent = call(
        &registry,
        CallRequest::json(ModuleDescribeCommand::NAME, r#"{"name":"far_part"}"#),
    )?;
    assert_eq!(absent.error_code(), Some(codes::ABSENT));
    let unknown = call(
        &registry,
        CallRequest::json(ModuleDescribeCommand::NAME, r#"{"name":"nowhere"}"#),
    )?;
    assert_eq!(unknown.error_code(), Some(codes::UNKNOWN));
    let changes: ChangeList = result(
        &registry,
        ModuleListChangesCommand::NAME,
        r#"{"after":"0"}"#,
    )?;
    assert!(changes.changes.is_empty());
    drop(registry);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// `module.status` reads the host: a switch accepted raises the generation wanted, graphs said
/// in force and refused, a mode of authority waited; nothing in flight with no recipe built.
#[test]
fn module_status_reads_the_host() -> Outcome {
    let (registry, mut host) = registry()?;
    let before: HostStatus = result(&registry, ModuleStatusCommand::NAME, "{}")?;
    assert_eq!(before, HostStatus::default());
    ask(&host, "top_part", true, 4)?;
    // The pass applies the request: the generation wanted rises; no scheduler is given, so the
    // switch-on fails there, which asks a set without it: the generation wanted rises again
    // (`docs/design/core.md` amendment 51 point 3b (d)).
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    serve(&mut host, &mut ctx);
    host.graphs_in_force(1);
    host.graphs_refused(2, codes::GRAPHS_REFUSED);
    host.board().authority_waits(AuthorityCheck::Remote);
    let status: HostStatus = result(&registry, ModuleStatusCommand::NAME, "{}")?;
    assert_eq!(
        (
            status.wanted_generation,
            status.generation_in_force,
            status.refused_generation,
            status.refused_code.as_str(),
            status.authority_waited.as_str(),
            status.authority_refused,
            status.in_flight,
        ),
        (2, 1, 2, "module.graphs_refused", "remote", false, false)
    );
    drop(registry);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// A switch of a module whose switch needs the scope `admin` carries the scope of its caller into
/// its request. By a caller without it, it is refused on the thread of the command, by
/// `module.enable`, by `module.disable` and by their dry runs: the refusal names the module, and
/// nothing is deposited. By a caller that holds it (the interface), it is deposited, answered done
/// with its invocation, as a module that needs no scope is for any caller. (The gate refuses the
/// first before the command runs once the facade gives it the modules whose switch needs `admin`:
/// `switching_an_admin_module_needs_admin`. The cascade over a dependent that needs `admin` is
/// refused by the host at its pass: `a_cascade_without_admin_never_stops_an_admin_dependent`.)
#[test]
fn switching_an_admin_module_follows_the_scope_of_its_caller() -> Outcome {
    let host = ModuleHost::declare(
        &[&P_CORE, &P_GUARD],
        GUARDED_DIRECTORY,
        values(),
        MonotonicClock::start(),
    )?;
    let registry = board_registry(&host, GUARDED_DIRECTORY)?;
    let mut lot = TestServiceLot::open(&registry)?;
    let mut lent = ResourceList::default();
    // An agent of every class, without `admin`; the interface, which holds it.
    let mut agent = super::endings::agent();
    let mut interface = CallSource::interface(3);
    let mut answers = t3dd_command::test_support::KeptAnswers::default();
    let mut answer =
        |source: &mut CallSource, request: CallRequest<'_>| -> Outcome<Box<Envelope>> {
            let invocation = match registry.call(source, request) {
                CallTicket::Ready(envelope) => return Ok(envelope),
                CallTicket::Queued(invocation) => invocation,
            };
            for _ in 0..SWITCH_LOTS {
                lot.run(&registry, &mut lent);
                if let Some(envelope) = answers.take(&registry, invocation) {
                    return Ok(envelope);
                }
            }
            Err("a switch answers within a few service lots".into())
        };
    for dry_run in [true, false] {
        for (name, args) in [
            (ModuleEnableCommand::NAME, r#"{"name":"guard_part"}"#),
            (
                ModuleDisableCommand::NAME,
                r#"{"name":"guard_part","cascade":false}"#,
            ),
        ] {
            let request = CallRequest::json(name, args);
            let envelope = answer(
                &mut agent,
                if dry_run { request.dry_run() } else { request },
            )?;
            assert_eq!(
                envelope.error_code(),
                Some(t3dd_command::codes::PERMISSION_DENIED),
                "{name} {args}, dry run {dry_run}"
            );
            let text = envelope
                .error
                .as_ref()
                .map(|error| error.0.to_string())
                .unwrap_or_default();
            assert!(text.contains("guard_part"), "{text}");
            assert!(text.contains("admin"), "{text}");
        }
    }
    // Nothing was deposited: a deposit would have given the host work.
    assert!(!host.board().pending(), "a refused switch was deposited");
    // A module that needs no scope is deposited for the agent, and the module that needs it for
    // the interface: the host never serves here, so each wait ends `pending`, naming the command
    // that reads its outcome by the number of its invocation.
    for (source, module) in [(&mut agent, "core_part"), (&mut interface, "guard_part")] {
        let args = format!("{{\"name\":\"{module}\"}}");
        let switched = answer(source, CallRequest::json(ModuleEnableCommand::NAME, &args))?;
        assert_eq!(switched.status, Status::Pending, "{switched:?}");
        assert_eq!(
            switched.after_pending,
            Some(ModuleGetSwitchOutcomeCommand::NAME),
            "{switched:?}"
        );
    }
    assert!(
        host.board().pending(),
        "the deposits gave the host its work"
    );
    drop(lot);
    drop(registry);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// Fixed (structure): the service lots a switch is answered within in this test.
const SWITCH_LOTS: u32 = 4;

/// Each example the commands `module.*` give is accepted by the gate as it is written: called
/// through it, none is refused for its arguments.
#[test]
fn every_example_of_the_module_commands_passes_the_gate() -> Outcome {
    let (registry, host) = registry()?;
    let decls: Vec<_> = registry
        .decls()
        .filter(|decl| decl.name.starts_with("module."))
        .collect();
    assert!(!decls.is_empty());
    let mut gate = Gate::open(registry)?;
    for decl in decls {
        for example in decl.examples {
            let envelope = gate.answer(CallRequest::json(decl.name, example.args))?;
            assert_ne!(
                envelope.error_code(),
                Some(t3dd_command::codes::INVALID_ARGUMENTS),
                "{} {}: {:?}",
                decl.name,
                example.args,
                envelope.error
            );
        }
    }
    drop(gate);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// The plan of `name` called with `args` as a dry run through `gate`.
fn plan(gate: &mut Gate, name: &str, args: &str) -> Outcome<Plan> {
    let envelope = gate.answer(CallRequest::json(name, args).dry_run())?;
    envelope
        .result_as::<Plan>()
        .cloned()
        .ok_or_else(|| format!("{name} {args}: no plan, {:?}", envelope.error).into())
}

/// The switches through the gate, as dry runs: `module.enable` plans each module it switches
/// on, in order, and a job; `module.disable` of a module another switched on requires is
/// refused, naming it, unless the cascade is asked, which plans both, in the reverse order.
#[test]
fn module_switch_plans_and_refusals_through_the_gate() -> Outcome {
    let scheduler = scheduler()?;
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(&[&P_TOP, &P_CORE], DIRECTORY, values(), clock)?;
    let registry = board_registry(&host, DIRECTORY)?;
    prepare_and_attach(
        &mut host,
        false,
        &scheduler,
        &super::common::commands()?,
        clock,
    )?;
    let mut gate = Gate::open(registry)?;
    let enable = plan(
        &mut gate,
        ModuleEnableCommand::NAME,
        r#"{"name":"top_part"}"#,
    )?;
    assert_eq!(enable.changes, ["core_part", "top_part"]);
    assert!(enable.starts_job, "{enable:?}");
    assert_eq!(
        host.board().wanted_generation(),
        0,
        "a dry run asks nothing"
    );
    ask(&host, "top_part", true, 6)?;
    // The dry run reads the state the host published: its pass applies the request first.
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    serve(&mut host, &mut ctx);
    let refused = gate.answer(
        CallRequest::json(
            ModuleDisableCommand::NAME,
            r#"{"name":"core_part","cascade":false}"#,
        )
        .dry_run(),
    )?;
    assert_eq!(refused.error_code(), Some(codes::REQUIRED));
    let text = refused
        .error
        .as_ref()
        .map(|error| error.0.to_string())
        .unwrap_or_default();
    assert!(text.contains("top_part"), "{text}");
    let cascade = plan(
        &mut gate,
        ModuleDisableCommand::NAME,
        r#"{"name":"core_part","cascade":true}"#,
    )?;
    assert_eq!(cascade.changes, ["top_part", "core_part"]);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(gate);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// A name of a module as long as the longest name of the engine passes the gate of the commands
/// that take one; one byte more is refused for its arguments.
#[test]
fn a_module_name_is_bound_by_the_longest_name_of_the_engine() -> Outcome {
    let (registry, host) = registry()?;
    let mut gate = Gate::open(registry)?;
    for (bytes, refused) in [
        (t3dd_base::NAME_MAX_BYTES, false),
        (t3dd_base::NAME_MAX_BYTES + 1, true),
    ] {
        let args = format!("{{\"name\":\"{}\"}}", "m".repeat(bytes));
        for command in [
            ModuleDescribeCommand::NAME,
            ModuleEnableCommand::NAME,
            ModuleDisableCommand::NAME,
        ] {
            let envelope = gate.answer(CallRequest::json(command, &args).dry_run())?;
            assert_eq!(
                envelope.error_code() == Some(t3dd_command::codes::INVALID_ARGUMENTS),
                refused,
                "{command} {bytes}: {:?}",
                envelope.error
            );
        }
    }
    drop(gate);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// The track and the lots the facade carries graphs of the mode waited over.
const CARRIED_TRACK: u16 = 2;
const CARRIED_LOTS: u32 = 5;

/// `module.status` says the mode of authority waited with the track and the lots the facade
/// carried its graphs over; a new wait forgets them.
#[test]
fn module_status_says_the_carried_authority() -> Outcome {
    let (registry, host) = registry()?;
    let board = host.board();
    board.authority_waits(AuthorityCheck::Remote);
    board.authority_carried(TrackId::from_raw(CARRIED_TRACK), CARRIED_LOTS);
    let status: HostStatus = result(&registry, ModuleStatusCommand::NAME, "{}")?;
    assert_eq!(
        (
            status.authority_waited.as_str(),
            status.authority_track,
            status.authority_lots
        ),
        ("remote", u32::from(CARRIED_TRACK), CARRIED_LOTS)
    );
    board.authority_waits(AuthorityCheck::Off);
    let status: HostStatus = result(&registry, ModuleStatusCommand::NAME, "{}")?;
    assert_eq!(
        (
            status.authority_waited.as_str(),
            status.authority_track,
            status.authority_lots
        ),
        ("off", 0, 0)
    );
    drop((registry, board));
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static CAUSED_LOG: Log = Log::new();
static CAUSED: Witness = witness("caused_part", &CAUSED_LOG);
static P_CAUSED: PresentModule = present("caused_part", &[], &CAUSED);

/// `module.describe` says the cause of the last change of state of the module: the start of
/// the host, then the command that switched it off.
#[test]
fn module_describe_says_the_last_cause() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_CAUSED], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let cause = |commands| -> Outcome<String> {
        let described: ModuleDescription = result(
            commands,
            ModuleDescribeCommand::NAME,
            r#"{"name":"caused_part"}"#,
        )?;
        Ok(described.last_cause)
    };
    serve(&mut host, &mut ctx);
    assert_eq!(cause(&commands)?, "host_start");
    ask(&host, "caused_part", false, 81)?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "caused_part",
        ModuleState::Off
    ));
    assert_eq!(cause(&commands)?, "command");
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// What the module of the gate read of its own flag at the gate of the commands: not read yet.
const GATE_UNREAD: u8 = 0;
/// See `GATE_UNREAD`: the gate said it off.
const GATE_OFF: u8 = 1;
/// See `GATE_UNREAD`: the gate said it on.
const GATE_ON: u8 = 2;

/// The registry of the commands the module of the gate reads its flag in, set by the test.
static GATED_COMMANDS: OnceLock<Arc<Registry>> = OnceLock::new();
/// What its installation read of its flag.
static GATED_AT_INSTALL: AtomicU8 = AtomicU8::new(GATE_UNREAD);
/// What the removal of its state read of its flag.
static GATED_AT_REMOVAL: AtomicU8 = AtomicU8::new(GATE_UNREAD);
/// How many times its state was taken out of the world.
static GATED_REMOVED: AtomicUsize = AtomicUsize::new(0);

/// The set of commands of the module of the gate: no command, its domain known to the registry.
static GATED_SET: CommandSet = CommandSet {
    module: Some(ModuleName("gated")),
    commands: &[],
    topics: &[],
};

/// What the gate says of the module `gated` now.
fn gate_word() -> u8 {
    match GATED_COMMANDS
        .get()
        .and_then(|commands| commands.module_on("gated"))
    {
        Some(true) => GATE_ON,
        Some(false) => GATE_OFF,
        None => GATE_UNREAD,
    }
}

/// The removal of the state of the module of the gate: it reads the flag as its state goes.
fn remove_gated(_world: &mut World) -> bool {
    GATED_AT_REMOVAL.store(gate_word(), Ordering::Relaxed);
    GATED_REMOVED.fetch_add(1, Ordering::Relaxed);
    true
}

/// A module whose installation reads its own flag at the gate, and whose state, left to the
/// host at its stop, reads it as the host takes it out.
struct Gated;

impl ModuleDefinition for Gated {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            declared.commands(&GATED_SET);
        })
    }

    fn prepare(
        &self,
        _context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        Ok(Box::new(Gated))
    }
}

impl PreparedModule for Gated {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        GATED_AT_INSTALL.store(gate_word(), Ordering::Relaxed);
        output.resource(HeldResource {
            name: "gated",
            remove: remove_gated,
        });
        Ok(self)
    }
}

impl RunningModule for Gated {
    t3dd_module::trims_nothing!();

    // It leaves its state: the host takes it out.
    t3dd_module::stops_nothing!();
}

static GATED: Gated = Gated;
static P_GATED: PresentModule = present("gated", &[], &GATED);

/// The flag the gate of the commands reads for a module follows the state of the module: down
/// at the start for a module taken and not installed; still down while its installation runs;
/// up once installed; still up while the host takes its state out at its stop; down after, its
/// state gone.
#[test]
fn gate_says_off_only_after_the_state_is_gone() -> Outcome {
    let scheduler = scheduler()?;
    let settings = command_settings();
    let mut builder = RegistryBuilder::new(&[], &settings, host_facts());
    builder.add_set(&GATED_SET)?;
    let commands = Arc::new(builder.freeze()?);
    GATED_COMMANDS
        .set(Arc::clone(&commands))
        .map_err(|_| "the registry of the gate is set once")?;
    assert_eq!(commands.module_on("gated"), Some(true), "born up");
    let mut host = prepared_host(&[&P_GATED], false, &scheduler, &commands)?;
    assert_eq!(
        commands.module_on("gated"),
        Some(false),
        "a module taken and not installed is off at the gate"
    );
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    switch_and_serve(&mut host, &mut ctx, "gated", true)?;
    assert_eq!(
        GATED_AT_INSTALL.load(Ordering::Relaxed),
        GATE_OFF,
        "off while it is installed"
    );
    assert_eq!(commands.module_on("gated"), Some(true));
    switch_and_serve(&mut host, &mut ctx, "gated", false)?;
    assert_eq!(
        GATED_REMOVED.load(Ordering::Relaxed),
        1,
        "the host took its state out"
    );
    assert_eq!(
        GATED_AT_REMOVAL.load(Ordering::Relaxed),
        GATE_ON,
        "on while its state goes"
    );
    assert_eq!(commands.module_on("gated"), Some(false));
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}
