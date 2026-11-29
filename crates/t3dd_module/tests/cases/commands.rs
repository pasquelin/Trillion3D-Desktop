//! The commands `module.*`, called through the gate of a registry where the board of a host is
//! published, as a person or an agent calls them: what they read, the plans of the switches,
//! and their refusals.

use super::common::{Fault, Log, Outcome, Witness, present, remove_nothing};
use t3dd_base::{
    HostKind, HostProfile, HostSet, KnownModule, ModuleName, MonotonicClock, SessionSeed,
};
use t3dd_command::{
    AuthorKind, CallOrigin, CallRequest, CallSource, Capabilities, CommandSettingsValues, Envelope,
    Grants, HostFacts, Registry, RegistryBuilder, ShippedOutput, Status,
};
use t3dd_module::commands::{ChangeList, ModuleDescription, ModuleList};
use t3dd_module::{ModuleHost, PresentModule, codes};

static LOG: Log = Log::new();
static CORE: Witness = Witness {
    name: "core_part",
    log: &LOG,
    fault: Fault::None,
    remove: remove_nothing,
};
static TOP: Witness = Witness {
    name: "top_part",
    log: &LOG,
    fault: Fault::None,
    remove: remove_nothing,
};
static P_CORE: PresentModule = present("core_part", &[], &CORE);
static P_TOP: PresentModule = present("top_part", &["core_part"], &TOP);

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

/// A registry of the commands `module.*`, the board of a host of the two modules published.
fn registry() -> Outcome<(Registry, ModuleHost)> {
    let host = ModuleHost::declare(
        &[&P_TOP, &P_CORE],
        DIRECTORY,
        super::common::values(),
        MonotonicClock::start(),
    )?;
    let settings = CommandSettingsValues::with_rules(None, 1 << 30);
    let facts = HostFacts {
        kind: HostKind::Game,
        profile: HostProfile::Development,
        output: ShippedOutput::Development,
        capabilities: Capabilities::NONE,
        caller_may_wait: true,
        session_seed: SessionSeed(0x5e),
        steps_per_second: 120,
        project_fingerprint: 0x5e7,
    };
    let mut builder = RegistryBuilder::new(DIRECTORY, &settings, facts);
    builder.add_set(&t3dd_module::commands::SET)?;
    builder.publish(Box::new(host.board()))?;
    Ok((builder.freeze()?, host))
}

/// Makes `request` as a person granted every class; the envelope, at once.
fn call(registry: &Registry, request: CallRequest<'_>) -> Outcome<Box<Envelope>> {
    let mut source = CallSource::new(
        1,
        CallOrigin::Local,
        Grants::NONE.grant_all(),
        (AuthorKind::Person, 0),
        true,
    );
    let name = request.name.to_owned();
    registry
        .call(&mut source, request)
        .ready()
        .ok_or_else(|| format!("{name} answers at once").into())
}

/// The result of `name` called with `args`, read as `T`.
fn result<T: t3dd_reflect::Reflect + Clone>(
    registry: &Registry,
    name: &str,
    args: &str,
) -> Outcome<T> {
    let envelope = call(registry, CallRequest::json(name, args))?;
    if envelope.status != Status::Done {
        return Err(format!("{name}: {:?}", envelope.error).into());
    }
    envelope
        .result_as::<T>()
        .cloned()
        .ok_or_else(|| format!("{name} answers its result").into())
}

#[test]
fn module_commands_enter_the_registry() -> Outcome {
    let (registry, _host) = registry()?;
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
    Ok(())
}

/// `module.list` says every module of the directory, in the order of the start then absent;
/// `module.describe` a module present; a module absent and a name unknown are told apart.
#[test]
fn module_list_and_describe_read_the_board() -> Outcome {
    let (registry, _host) = registry()?;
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
    assert_eq!(list.modules[2].domains, ["far_part", "far_extra"]);
    let described: ModuleDescription =
        result(&registry, "module.describe", r#"{"name":"top_part"}"#)?;
    assert_eq!(described.requires, ["core_part"]);
    assert_eq!(described.rank, 1);
    assert_eq!(described.channels, ["top_part"]);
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
    Ok(())
}
