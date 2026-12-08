//! The commands `module.*`, called through the gate of a registry where the board of a host is
//! published, as a person or an agent calls them: what they read, the plans of the switches,
//! and their refusals.

use super::common::{
    Gate, Log, Outcome, TRACK, Witness, ask, board_registry, call, closed, prepare_and_attach,
    present, result, said_host, scheduler, serve, serve_until, values, witness, world,
};
use t3dd_base::{HostKind, HostSet, KnownModule, ModuleName, MonotonicClock, TrackId};
use t3dd_command::{CallRequest, Plan, Registry};
use t3dd_ecs::AuthorityCheck;
use t3dd_module::commands::{ChangeList, HostStatus, ModuleDescription, ModuleList, Switched};
use t3dd_module::{ChangeCause, ModuleHost, ModuleState, PresentModule, ServiceContext, codes};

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
        ("module.list", false),
        ("module.describe", false),
        ("module.list_changes", false),
        ("module.enable", true),
        ("module.disable", true),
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
    let list: ModuleList = result(&registry, "module.list", "{}")?;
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
    let described: ModuleDescription =
        result(&registry, "module.describe", r#"{"name":"top_part"}"#)?;
    assert_eq!(described.requires, ["core_part"]);
    assert_eq!(described.rank, 1);
    assert_eq!(described.channels, ["top_part"]);
    assert_eq!(described.systems, ["witness.system"]);
    assert_eq!(described.last_cause, "", "no change yet");
    let core: ModuleDescription = result(&registry, "module.describe", r#"{"name":"core_part"}"#)?;
    assert_eq!(core.required_by, ["top_part"]);
    let absent = call(
        &registry,
        CallRequest::json("module.describe", r#"{"name":"far_part"}"#),
    )?;
    assert_eq!(absent.error_code(), Some(codes::ABSENT));
    let unknown = call(
        &registry,
        CallRequest::json("module.describe", r#"{"name":"nowhere"}"#),
    )?;
    assert_eq!(unknown.error_code(), Some(codes::UNKNOWN));
    let changes: ChangeList = result(&registry, "module.list_changes", r#"{"after":"0"}"#)?;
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
    let before: HostStatus = result(&registry, "module.status", "{}")?;
    assert_eq!(before, HostStatus::default());
    ask(&host, "top_part", true, 4)?;
    // The pass applies the request: the generation wanted rises once; no scheduler is given,
    // so the switch-on fails there, which asks no other generation.
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
        output: None,
    };
    serve(&mut host, &mut ctx);
    host.graphs_in_force(1);
    host.graphs_refused(2, codes::GRAPHS_REFUSED);
    host.board().authority_waits(AuthorityCheck::Remote);
    let status: HostStatus = result(&registry, "module.status", "{}")?;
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
        (1, 1, 2, "module.graphs_refused", "remote", false, false)
    );
    drop(registry);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// A switch of a module whose switch needs the scope `admin` is refused on the thread of the
/// command, by `module.enable`, by `module.disable` and by their dry runs: the refusal names the
/// module, and nothing is deposited. A module that needs no scope is deposited, answered done
/// with its invocation. (The cascade over a dependent that needs `admin` is refused by the host
/// at its pass: `a_cascade_without_admin_never_stops_an_admin_dependent`.)
#[test]
fn switching_an_admin_module_is_refused_for_now() -> Outcome {
    let host = ModuleHost::declare(
        &[&P_CORE, &P_GUARD],
        GUARDED_DIRECTORY,
        values(),
        MonotonicClock::start(),
    )?;
    let mut gate = Gate::open(board_registry(&host, GUARDED_DIRECTORY)?)?;
    let refused = |gate: &mut Gate, name: &str, args: &str, dry_run: bool| -> Outcome {
        let envelope = gate.answer(CallRequest {
            dry_run,
            ..CallRequest::json(name, args)
        })?;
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
        Ok(())
    };
    for dry_run in [true, false] {
        refused(
            &mut gate,
            "module.enable",
            r#"{"name":"guard_part"}"#,
            dry_run,
        )?;
        refused(
            &mut gate,
            "module.disable",
            r#"{"name":"guard_part","cascade":false}"#,
            dry_run,
        )?;
    }
    // Nothing was deposited: a deposit would have given the host work.
    assert!(!host.board().pending(), "a refused switch was deposited");
    // A module that needs no scope is deposited: done at once, with the number of its
    // invocation, which `module.get_switch_outcome` takes; the host decides it at its pass.
    let switched = gate.answer(CallRequest::json(
        "module.enable",
        r#"{"name":"core_part"}"#,
    ))?;
    let answer = switched
        .result_as::<Switched>()
        .ok_or("the answer of a switch")?;
    assert!(answer.modules.is_empty(), "{answer:?}");
    assert_ne!(answer.invocation, 0, "{answer:?}");
    assert!(host.board().pending(), "the deposit gave the host its work");
    drop(gate);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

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
    let enable = plan(&mut gate, "module.enable", r#"{"name":"top_part"}"#)?;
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
        track: TRACK,
        world: &mut world,
        output: None,
    };
    serve(&mut host, &mut ctx);
    let refused = gate.answer(
        CallRequest::json("module.disable", r#"{"name":"core_part","cascade":false}"#).dry_run(),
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
        "module.disable",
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
        for command in ["module.describe", "module.enable", "module.disable"] {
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
    let status: HostStatus = result(&registry, "module.status", "{}")?;
    assert_eq!(
        (
            status.authority_waited.as_str(),
            status.authority_track,
            status.authority_lots
        ),
        ("remote", u32::from(CARRIED_TRACK), CARRIED_LOTS)
    );
    board.authority_waits(AuthorityCheck::Off);
    let status: HostStatus = result(&registry, "module.status", "{}")?;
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
        track: TRACK,
        world: &mut world,
        output: None,
    };
    let cause = |commands| -> Outcome<String> {
        let described: ModuleDescription =
            result(commands, "module.describe", r#"{"name":"caused_part"}"#)?;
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
