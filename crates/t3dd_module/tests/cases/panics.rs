//! A panic of the code of a module at node S3 (docs/design/core.md §3.7): it turns that module
//! off — and, first, the modules that require it —, never the engine. Nothing of its life stays
//! held: its resources leave the world, its thread is asked to stop, its handles refuse; the
//! other modules run on.

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Mutex, PoisonError};

use super::common::{
    Heard, Log, Outcome, Step, TRACK, Witness, commands, head_of, install_launch, prepared_host,
    present, said_host, scheduler, serve, serve_with, settings_service, until, witness, world,
};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::EngineError;
use t3dd_ecs::World;
use t3dd_module::{
    ChangeCause, HeldResource, ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleOpener,
    ModuleState, PrepareContext, PreparedModule, PresentModule, RunningModule, ServiceContext,
    StartOutput, StopContext, Switch, codes,
};
use t3dd_tasks::{
    Band, CoreOccupancy, DedicatedRole, DedicatedSpec, DedicatedThread, LaneSpec, TaskError,
};

/// Where a fragile module panics.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PanicsIn {
    Install,
    Serve,
}

/// What one fragile module of the tests holds and counts.
struct Held {
    /// The removals of the resource its installation registers.
    removed: AtomicUsize,
    /// The ends of the thread its preparation starts.
    thread_ended: AtomicUsize,
    /// The opener of its last preparation.
    opener: Mutex<Option<ModuleOpener>>,
}

impl Held {
    const fn new() -> Self {
        Self {
            removed: AtomicUsize::new(0),
            thread_ended: AtomicUsize::new(0),
            opener: Mutex::new(None),
        }
    }

    fn opener(&self) -> Outcome<ModuleOpener> {
        self.opener
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
            .ok_or_else(|| "the fragile module kept no opener".into())
    }
}

/// A module whose preparation starts a thread that runs until it is asked to stop, whose
/// installation registers a resource, and which panics in `panics_in`.
struct Fragile {
    held: &'static Held,
    remove: fn(&mut World) -> bool,
    panics_in: PanicsIn,
    /// The set of settings it declares, if any.
    set: Option<&'static t3dd_settings::SettingSetDecl>,
}

impl ModuleDefinition for Fragile {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        if let Some(set) = self.set {
            declared.settings(set);
        }
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let held = self.held;
        *held.opener.lock().unwrap_or_else(PoisonError::into_inner) =
            Some(context.opener().clone());
        let thread = context
            .opener()
            .spawn_dedicated(
                DedicatedSpec {
                    name: "test-fragile",
                    role: DedicatedRole::Service,
                    class: None,
                    stack_bytes: None,
                    occupancy: CoreOccupancy::Sleeping,
                },
                Box::new(move |thread| {
                    while !thread.should_stop() {
                        std::thread::yield_now();
                    }
                    held.thread_ended.fetch_add(1, Ordering::Relaxed);
                }),
            )
            .map_err(|error| {
                EngineError::new(
                    t3dd_base::HasErrorCode::code(&error),
                    t3dd_base::message!("the thread of the fragile module did not start"),
                )
            })?;
        Ok(Box::new(Shaky {
            remove: self.remove,
            panics_in: self.panics_in,
            _thread: thread,
        }))
    }
}

/// A fragile module prepared, then running, which keeps its thread.
struct Shaky {
    remove: fn(&mut World) -> bool,
    panics_in: PanicsIn,
    _thread: DedicatedThread,
}

impl PreparedModule for Shaky {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        output.resource(HeldResource {
            name: "test.fragile",
            remove: self.remove,
        });
        assert!(
            self.panics_in != PanicsIn::Install,
            "the installation panics on purpose"
        );
        Ok(self)
    }
}

impl RunningModule for Shaky {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn serve(&mut self, _ctx: &mut ServiceContext<'_>) {
        assert!(
            self.panics_in != PanicsIn::Serve,
            "the service panics on purpose"
        );
    }

    fn stop(self: Box<Self>, context: &mut StopContext<'_>) {
        context.remove_resource("test.fragile");
    }
}

/// Whether the opener of a life that ended refuses: its opening refused as revoked.
fn revoked(opener: &ModuleOpener) -> bool {
    let lane = opener.open_lane(LaneSpec {
        name: "test.fragile.lane",
        max_concurrent: NonZeroU32::MIN,
        capacity: NonZeroU32::MIN,
        band: Band::Deferred,
    });
    matches!(lane, Err(TaskError::OwnerRevoked))
}

/// The causes of the changes the history holds, place by place, in order.
fn history(host: &ModuleHost) -> Vec<(u32, ChangeCause)> {
    let mut changes = Vec::new();
    host.board()
        .history()
        .read_after(0, |_, change| changes.push((change.place, change.cause)));
    changes
}

/// Whether the systems of the module `name` play: its flag of presence.
fn present_now(host: &ModuleHost, name: &str) -> bool {
    host.presence(name)
        .is_some_and(t3dd_tasks::ModulePresence::is_present)
}

static SERVE_HELD: Held = Held::new();
fn remove_serve(_world: &mut World) -> bool {
    SERVE_HELD.removed.fetch_add(1, Ordering::Relaxed);
    true
}
static SERVE_FRAGILE: Fragile = Fragile {
    held: &SERVE_HELD,
    remove: remove_serve,
    panics_in: PanicsIn::Serve,
    set: None,
};
static SERVE_LOG: Log = Log::new();
static SERVE_STEADY: Witness = witness("steady", &SERVE_LOG);
static P_SERVE_FRAGILE: PresentModule = present("fragile", &[], &SERVE_FRAGILE);
static P_SERVE_STEADY: PresentModule = present("steady", &[], &SERVE_STEADY);

/// A `serve` that panics turns its module off, without its stop: its resource leaves the
/// world, its thread is asked to stop and ends, its opener refuses, its systems no longer
/// play, and its stop is recorded and said with the cause of a failure. The engine goes on:
/// the other module runs on, and the next service point serves.
#[test]
fn a_panicking_serve_turns_its_module_off() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_SERVE_FRAGILE, &P_SERVE_STEADY], true, &scheduler)?;
    let mut heard = Heard::of(&commands, &["module.stopped"])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    let place = host
        .board()
        .place_of("fragile")
        .ok_or("fragile is present")?;
    let wanted = host.board().wanted_generation();
    let opener = SERVE_HELD.opener()?;
    opener.request_service();
    let report = serve(&mut host, &mut ctx);
    assert_eq!((report.failed, report.served), (1, 0), "{report:?}");
    assert_eq!(host.state_of("fragile"), Some(ModuleState::Off));
    assert!(!present_now(&host, "fragile"));
    assert_eq!(SERVE_HELD.removed.load(Ordering::Relaxed), 1);
    assert!(until(
        || SERVE_HELD.thread_ended.load(Ordering::Relaxed) == 1
    ));
    assert!(
        revoked(&opener),
        "the opener of a life torn down still opens"
    );
    assert!(
        host.board().wanted_generation() > wanted,
        "the module left the set wanted"
    );
    let place_word = u32::try_from(place)?;
    assert_eq!(
        history(&host).last(),
        Some(&(place_word, ChangeCause::Failure))
    );
    let said = heard.said(&commands);
    let [(0, words)] = said.as_slice() else {
        return Err(format!("one stop said: {said:?}").into());
    };
    assert_eq!(words[..2], [u64::from(place_word), head_of("fragile")]);
    assert!(SERVE_LOG.of(Step::Stop).is_empty());
    assert_eq!(host.state_of("steady"), Some(ModuleState::On));
    let mut trimmed = TrimReport::new();
    assert!(host.trim(TrimScope::All, &mut trimmed, None));
    assert_eq!(SERVE_LOG.of(Step::Trim), ["steady"]);
    assert_eq!(serve(&mut host, &mut ctx).failed, 0);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

static INSTALL_HELD: Held = Held::new();
fn remove_install(_world: &mut World) -> bool {
    INSTALL_HELD.removed.fetch_add(1, Ordering::Relaxed);
    true
}
static INSTALL_FRAGILE: Fragile = Fragile {
    held: &INSTALL_HELD,
    remove: remove_install,
    panics_in: PanicsIn::Install,
    set: None,
};
static INSTALL_LOG: Log = Log::new();
static INSTALL_STEADY: Witness = witness("steady", &INSTALL_LOG);
static P_INSTALL_FRAGILE: PresentModule = present("fragile", &[], &INSTALL_FRAGILE);
static P_INSTALL_STEADY: PresentModule = present("steady", &[], &INSTALL_STEADY);

/// The invocation that asks the module whose installation panics on.
const PANICKING_INSTALL_INVOCATION: u64 = 21;

/// An installation that panics fails its start: the resource it registered leaves the world,
/// its life ends — its thread asked and ended, its opener refusing —, and `module.start_failed`
/// says the invocation that asked it and the code of a panic. The other module runs on.
#[test]
fn a_panicking_install_fails_the_start() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) =
        said_host(&[&P_INSTALL_FRAGILE, &P_INSTALL_STEADY], false, &scheduler)?;
    let mut heard = Heard::of(&commands, &["module.start_failed", "module.started"])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    for (name, invocation) in [
        ("steady", PANICKING_INSTALL_INVOCATION - 1),
        ("fragile", PANICKING_INSTALL_INVOCATION),
    ] {
        let on = Switch {
            on: true,
            cascade: false,
            dry_run: false,
            invocation,
        };
        host.board().request(name, on)?;
    }
    let mut failed = 0;
    assert!(until(|| {
        failed += serve(&mut host, &mut ctx).failed;
        failed > 0 && host.state_of("steady") == Some(ModuleState::On)
    }));
    assert_eq!(failed, 1);
    assert_eq!(host.state_of("fragile"), Some(ModuleState::Off));
    assert!(!present_now(&host, "fragile"));
    assert_eq!(INSTALL_HELD.removed.load(Ordering::Relaxed), 1);
    assert!(until(
        || INSTALL_HELD.thread_ended.load(Ordering::Relaxed) == 1
    ));
    assert!(revoked(&INSTALL_HELD.opener()?));
    let place = u64::try_from(host.board().place_of("fragile").ok_or("fragile")?)?;
    let failures: Vec<[u64; 4]> = heard
        .said(&commands)
        .iter()
        .filter(|(topic, _)| *topic == 0)
        .map(|(_, words)| [words[0], words[1], words[2], words[3]])
        .collect();
    assert_eq!(
        failures,
        [[
            place,
            head_of("fragile"),
            PANICKING_INSTALL_INVOCATION,
            head_of(codes::PANICKED.as_str())
        ]]
    );
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

static DOWN_HELD: Held = Held::new();
fn remove_down(_world: &mut World) -> bool {
    DOWN_HELD.removed.fetch_add(1, Ordering::Relaxed);
    true
}
static DOWN_FRAGILE: Fragile = Fragile {
    held: &DOWN_HELD,
    remove: remove_down,
    panics_in: PanicsIn::Serve,
    set: None,
};
static DOWN_LOG: Log = Log::new();
static DOWN_CHILD: Witness = witness("child", &DOWN_LOG);
static DOWN_GRANDCHILD: Witness = witness("grandchild", &DOWN_LOG);
static DOWN_ASIDE: Witness = witness("aside", &DOWN_LOG);
static P_DOWN_FRAGILE: PresentModule = present("fragile", &[], &DOWN_FRAGILE);
static P_DOWN_CHILD: PresentModule = present("child", &["fragile"], &DOWN_CHILD);
static P_DOWN_GRANDCHILD: PresentModule = present("grandchild", &["child"], &DOWN_GRANDCHILD);
static P_DOWN_ASIDE: PresentModule = present("aside", &[], &DOWN_ASIDE);

/// A module that panics takes down, first, the modules that require it, at any depth, in the
/// reverse order of the sort, each stopped by its own stop and recorded off by a failure; then
/// itself. A module that does not require it runs on.
#[test]
fn a_panicking_module_takes_its_dependents_down() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, _commands) = said_host(
        &[
            &P_DOWN_FRAGILE,
            &P_DOWN_CHILD,
            &P_DOWN_GRANDCHILD,
            &P_DOWN_ASIDE,
        ],
        true,
        &scheduler,
    )?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    let before = history(&host).len();
    DOWN_HELD.opener()?.request_service();
    let report = serve(&mut host, &mut ctx);
    assert_eq!(report.failed, 1, "{report:?}");
    assert_eq!(DOWN_LOG.of(Step::Stop), ["grandchild", "child"]);
    for name in ["fragile", "child", "grandchild"] {
        assert_eq!(host.state_of(name), Some(ModuleState::Off), "{name}");
        assert!(!present_now(&host, name), "{name}");
    }
    assert_eq!(host.state_of("aside"), Some(ModuleState::On));
    let place = |name| {
        host.board()
            .place_of(name)
            .and_then(|place| u32::try_from(place).ok())
    };
    let expected: Vec<(Option<u32>, ChangeCause)> = ["grandchild", "child", "fragile"]
        .into_iter()
        .map(|name| (place(name), ChangeCause::Failure))
        .collect();
    let recorded: Vec<(Option<u32>, ChangeCause)> = history(&host)[before..]
        .iter()
        .map(|&(at, cause)| (Some(at), cause))
        .collect();
    assert_eq!(recorded, expected);
    assert_eq!(DOWN_HELD.removed.load(Ordering::Relaxed), 1);
    assert!(until(|| DOWN_HELD.thread_ended.load(Ordering::Relaxed) == 1));
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}

static TUNED_HELD: Held = Held::new();
fn remove_tuned(_world: &mut World) -> bool {
    TUNED_HELD.removed.fetch_add(1, Ordering::Relaxed);
    true
}
static TUNED_FRAGILE: Fragile = Fragile {
    held: &TUNED_HELD,
    remove: remove_tuned,
    panics_in: PanicsIn::Serve,
    set: Some(super::settings::TunedSettings::DECL),
};
static P_TUNED_FRAGILE: PresentModule = present("tuned", &[], &TUNED_FRAGILE);

/// Whether the registry of `service` holds the module that declares `tuned.width` on.
fn tuned_on(service: &t3dd_settings::commands::SettingsService) -> Outcome<bool> {
    let registry = service.registry();
    let t3dd_settings::Lookup::Found { key, .. } = registry.decl_index().lookup("tuned.width")
    else {
        return Err("tuned.width is declared".into());
    };
    let provenance = registry
        .provenance(key, t3dd_settings::Address::Common)
        .ok_or("tuned.width has its provenance")?;
    let row = provenance.rows.first().ok_or("one row")?;
    Ok(row.module_on)
}

/// A module torn down by a panic is off in the registry of the settings too, as a module
/// stopped is: a write to its settings says the module is off.
#[test]
fn a_module_torn_down_is_off_in_the_settings() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service = settings_service(
        &[("tuned", super::settings::TunedSettings::DECL)],
        &[],
        t3dd_settings::FactSet::new(),
        &[],
    )?;
    let mut host = prepared_host(&[&P_TUNED_FRAGILE], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    assert_eq!(serve_with(&mut host, &mut ctx, &mut service).installed, 1);
    assert!(
        tuned_on(&service)?,
        "an installation switches the module on"
    );
    TUNED_HELD.opener()?.request_service();
    assert_eq!(serve_with(&mut host, &mut ctx, &mut service).failed, 1);
    assert_eq!(host.state_of("tuned"), Some(ModuleState::Off));
    assert!(!tuned_on(&service)?, "the module torn down is still on");
    scheduler.stop();
    Ok(())
}
