//! A panic of the code of a module at node S3 (docs/design/core.md §3.7): it turns that module
//! off — and, first, the modules that require it —, never the engine. Nothing of its life stays
//! held: its resources leave the world, its thread is asked to stop, its handles refuse; the
//! other modules run on.

use core::num::NonZeroU32;
use core::sync::atomic::{AtomicUsize, Ordering};
use t3dd_base::test_support::Outcome;

use super::common::{
    CAUSE_COMMAND, CAUSE_FAILURE, Heard, Inert, KeptOpener, Log, Step, Witness, ask, closed,
    commands, head_of, history, install_launch, open_thread, place, prepared_host, present,
    present_now, remove_nothing, said_host, scheduler, serve, serve_with, settings_service, until,
    witness, world,
};
use super::threads::LingerSettings;
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, TrackId};
use t3dd_ecs::World;
use t3dd_module::{
    ChangeCause, HeldResource, ModuleDeclarations, ModuleDefinition, ModuleOpener, ModuleState,
    PrepareContext, PreparedModule, PresentModule, RunningModule, ServiceContext, StartOutput,
    StopContext, codes,
};
use t3dd_settings::{FactSet, FactValue, fact_names};
use t3dd_tasks::{Band, DedicatedThread, LaneSpec, TaskError};

/// Where a fragile module panics.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PanicsIn {
    Install,
    Serve,
    Trim,
}

/// What one fragile module of the tests holds and counts.
struct Held {
    /// The removals of the resource its installation registers.
    removed: AtomicUsize,
    /// The ends of the thread its preparation starts.
    thread_ended: AtomicUsize,
    /// The calls of its own stop.
    stopped: AtomicUsize,
    /// The opener of its last preparation.
    opener: KeptOpener,
}

impl Held {
    const fn new() -> Self {
        Self {
            removed: AtomicUsize::new(0),
            thread_ended: AtomicUsize::new(0),
            stopped: AtomicUsize::new(0),
            opener: KeptOpener::new(),
        }
    }

    fn stopped(&self) -> usize {
        self.stopped.load(Ordering::Relaxed)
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
    /// The fact it gives, if any, published at its preparation.
    gives: Option<&'static str>,
}

impl ModuleDefinition for Fragile {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            if let Some(set) = self.set {
                declared.settings(set);
            }
            if let Some(fact) = self.gives {
                declared.fact(fact);
            }
        })
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        if let Some(fact) = self.gives {
            context.facts_out().publish(fact, FactValue::Bool(true))?;
        }
        let held = self.held;
        held.opener.keep(context.opener());
        let thread = open_thread(
            context.opener(),
            "test-fragile",
            Box::new(move |thread| {
                while !thread.should_stop() {
                    std::thread::yield_now();
                }
                held.thread_ended.fetch_add(1, Ordering::Relaxed);
            }),
        )?;
        Ok(Box::new(Shaky {
            held,
            remove: self.remove,
            panics_in: self.panics_in,
            _thread: thread,
        }))
    }
}

/// A fragile module prepared, then running, which keeps its thread.
struct Shaky {
    held: &'static Held,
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
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {
        assert!(
            self.panics_in != PanicsIn::Trim,
            "the trim panics on purpose"
        );
    }

    fn serve(&mut self, _ctx: &mut ServiceContext<'_>) {
        assert!(
            self.panics_in != PanicsIn::Serve,
            "the service panics on purpose"
        );
    }

    fn stop(self: Box<Self>, context: &mut StopContext<'_>) {
        self.held.stopped.fetch_add(1, Ordering::Relaxed);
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

static SERVE_HELD: Held = Held::new();
fn remove_serve(_world: &mut World) -> bool {
    SERVE_HELD.removed.fetch_add(1, Ordering::Relaxed);
    true
}
static SERVE_FRAGILE: Fragile = Fragile {
    gives: None,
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
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    install_launch(&mut host, &mut ctx)?;
    let place = host
        .board()
        .place_of("fragile")
        .ok_or("fragile is present")?;
    let wanted = host.board().wanted_generation();
    let opener = SERVE_HELD.opener.take()?;
    opener.request_service();
    let report = serve(&mut host, &mut ctx);
    assert_eq!((report.failed, report.served), (1, 0), "{report:?}");
    assert_eq!(host.board().state_of("fragile"), Some(ModuleState::Off));
    assert!(!present_now(&host, "fragile"));
    assert_eq!(SERVE_HELD.removed.load(Ordering::Relaxed), 1);
    assert_eq!(
        SERVE_HELD.stopped(),
        0,
        "the stop of a module torn down is not called"
    );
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
    // The cause of a failure, the state changed, and the code of the panic.
    assert_eq!(
        words[4..],
        [CAUSE_FAILURE, head_of(codes::PANICKED.as_str())]
    );
    assert!(SERVE_LOG.of(Step::Stop).is_empty());
    assert_eq!(host.board().state_of("steady"), Some(ModuleState::On));
    let mut trimmed = TrimReport::new();
    assert!(host.trim(TrimScope::All, &mut trimmed, None));
    assert_eq!(SERVE_LOG.of(Step::Trim), ["steady"]);
    assert_eq!(serve(&mut host, &mut ctx).failed, 0);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    drop(opener);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static INSTALL_HELD: Held = Held::new();
fn remove_install(_world: &mut World) -> bool {
    INSTALL_HELD.removed.fetch_add(1, Ordering::Relaxed);
    true
}
static INSTALL_FRAGILE: Fragile = Fragile {
    gives: None,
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
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    ask(&host, "steady", true, PANICKING_INSTALL_INVOCATION - 1)?;
    ask(&host, "fragile", true, PANICKING_INSTALL_INVOCATION)?;
    let mut failed = 0;
    assert!(until(|| {
        failed += serve(&mut host, &mut ctx).failed;
        failed > 0 && host.board().state_of("steady") == Some(ModuleState::On)
    }));
    assert_eq!(failed, 1);
    assert_eq!(host.board().state_of("fragile"), Some(ModuleState::Off));
    assert!(!present_now(&host, "fragile"));
    assert_eq!(INSTALL_HELD.removed.load(Ordering::Relaxed), 1);
    assert_eq!(
        INSTALL_HELD.stopped(),
        0,
        "a module never installed is not stopped"
    );
    assert!(until(
        || INSTALL_HELD.thread_ended.load(Ordering::Relaxed) == 1
    ));
    assert!(revoked(&INSTALL_HELD.opener.take()?));
    let place = place(&host, "fragile")?;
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
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static DOWN_HELD: Held = Held::new();
fn remove_down(_world: &mut World) -> bool {
    DOWN_HELD.removed.fetch_add(1, Ordering::Relaxed);
    true
}
static DOWN_FRAGILE: Fragile = Fragile {
    gives: None,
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
    let (mut host, commands) = said_host(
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
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    install_launch(&mut host, &mut ctx)?;
    let before = history(&host).len();
    DOWN_HELD.opener.take()?.request_service();
    let report = serve(&mut host, &mut ctx);
    assert_eq!(report.failed, 1, "{report:?}");
    assert_eq!(DOWN_LOG.of(Step::Stop), ["grandchild", "child"]);
    for name in ["fragile", "child", "grandchild"] {
        assert_eq!(
            host.board().state_of(name),
            Some(ModuleState::Off),
            "{name}"
        );
        assert!(!present_now(&host, name), "{name}");
    }
    assert_eq!(host.board().state_of("aside"), Some(ModuleState::On));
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
    assert_eq!(
        DOWN_HELD.stopped(),
        0,
        "the stop of the module that panicked is not called"
    );
    assert!(until(|| DOWN_HELD.thread_ended.load(Ordering::Relaxed) == 1));
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// A module that requires the fragile one and gives a fact, published at its preparation.
struct Giver {
    fact: &'static str,
}

impl ModuleDefinition for Giver {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        super::common::declaring(|declared| {
            declared.fact(self.fact);
        })
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        context
            .facts_out()
            .publish(self.fact, FactValue::Bool(true))?;
        Ok(Box::new(Inert))
    }
}

static FACTS_HELD: Held = Held::new();
fn remove_facts(_world: &mut World) -> bool {
    FACTS_HELD.removed.fetch_add(1, Ordering::Relaxed);
    true
}
/// The fragile module and its dependent are named for the providers of their facts.
static FACTS_FRAGILE: Fragile = Fragile {
    gives: Some(fact_names::OS),
    held: &FACTS_HELD,
    remove: remove_facts,
    panics_in: PanicsIn::Serve,
    set: None,
};
static FACTS_CHILD: Giver = Giver {
    fact: fact_names::CPU_MODEL,
};
static P_FACTS_FRAGILE: PresentModule = present("facade", &[], &FACTS_FRAGILE);
static P_FACTS_CHILD: PresentModule = present("t3dd_topology", &["facade"], &FACTS_CHILD);

/// The facts a module gives go absent when its `serve` panics, and those of the module that
/// requires it, stopped with it: the registry of the settings not lent, the board says each
/// absent.
#[test]
fn a_panicking_module_makes_its_facts_absent() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_FACTS_FRAGILE, &P_FACTS_CHILD], true, &scheduler)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    install_launch(&mut host, &mut ctx)?;
    let board = host.board();
    let mut published = FactSet::new();
    board.take_facts(&mut published);
    let given = [fact_names::OS, fact_names::CPU_MODEL];
    for name in given {
        assert_eq!(published.get(name), &FactValue::Bool(true), "{name}");
    }
    FACTS_HELD.opener.take()?.request_service();
    assert_eq!(serve(&mut host, &mut ctx).failed, 1);
    assert_eq!(
        host.board().state_of("t3dd_topology"),
        Some(ModuleState::Off)
    );
    let mut absent = FactSet::new();
    board.take_facts(&mut absent);
    assert_eq!(absent.len(), given.len(), "each fact said");
    for name in given {
        assert_eq!(absent.get(name), &FactValue::Absent, "{name}");
    }
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(board);
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static TRIM_HELD: Held = Held::new();
fn remove_trim(_world: &mut World) -> bool {
    TRIM_HELD.removed.fetch_add(1, Ordering::Relaxed);
    true
}
static TRIM_CHILD_HELD: Held = Held::new();
fn remove_trim_child(_world: &mut World) -> bool {
    TRIM_CHILD_HELD.removed.fetch_add(1, Ordering::Relaxed);
    true
}
static TRIM_FRAGILE: Fragile = Fragile {
    gives: None,
    held: &TRIM_HELD,
    remove: remove_trim,
    panics_in: PanicsIn::Trim,
    set: None,
};
static TRIM_CHILD: Fragile = Fragile {
    gives: None,
    held: &TRIM_CHILD_HELD,
    remove: remove_trim_child,
    panics_in: PanicsIn::Trim,
    set: None,
};
static P_TRIM_FRAGILE: PresentModule = present("fragile", &[], &TRIM_FRAGILE);
static P_TRIM_CHILD: PresentModule = present("child", &["fragile"], &TRIM_CHILD);

/// The invocation that asks the child off before the trims panic.
const TRIM_CHILD_OFF: u64 = 23;

/// A module whose trim panics is absent at once, before node S3 tears it down; a module that
/// requires it and panics in the same trim, asked off just before, is torn down for its own
/// panic with it, never stopped: two failures counted, one change recorded each with the code
/// of a panic, each resource removed by the host, no switch-on said failed; the switch-off
/// asked is said done by its own `module.stopped`, without a code and without the bit
/// « unchanged »: the child ran, and it is off.
#[test]
fn a_panicking_trim_makes_its_module_absent_at_once() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_TRIM_FRAGILE, &P_TRIM_CHILD], true, &scheduler)?;
    let mut heard = Heard::of(&commands, &["module.start_failed", "module.stopped"])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    install_launch(&mut host, &mut ctx)?;
    let before = history(&host).len();
    ask(&host, "child", false, TRIM_CHILD_OFF)?;
    let mut trimmed = TrimReport::new();
    host.trim(TrimScope::All, &mut trimmed, None);
    for name in ["fragile", "child"] {
        assert!(!present_now(&host, name), "{name} absent before node S3");
    }
    let mut failed = 0;
    assert!(until(|| {
        failed += serve(&mut host, &mut ctx).failed;
        !host.board().pending()
    }));
    assert_eq!(failed, 2);
    assert_eq!(TRIM_CHILD_HELD.stopped(), 0, "the child was stopped");
    assert_eq!(TRIM_HELD.removed.load(Ordering::Relaxed), 1);
    assert_eq!(TRIM_CHILD_HELD.removed.load(Ordering::Relaxed), 1);
    for name in ["fragile", "child"] {
        assert_eq!(
            host.board().state_of(name),
            Some(ModuleState::Off),
            "{name}"
        );
    }
    assert_eq!(history(&host).len(), before + 2, "{:?}", history(&host));
    let said = heard.said(&commands);
    assert!(said.iter().all(|(topic, _)| *topic == 1), "{said:?}");
    let child = place(&host, "child")?;
    let fragile = place(&host, "fragile")?;
    let asked: Vec<[u64; 3]> = said
        .iter()
        .filter(|(_, words)| words[0] == child && words[2] == TRIM_CHILD_OFF)
        .map(|(_, words)| [words[2], words[4], words[5]])
        .collect();
    assert_eq!(asked, [[TRIM_CHILD_OFF, CAUSE_COMMAND, 0]], "{said:?}");
    // The child torn down for its panic, its stop said before the one of what it requires.
    let panicked = head_of(codes::PANICKED.as_str());
    let torn: Vec<[u64; 3]> = said
        .iter()
        .filter(|(_, words)| words[2] != TRIM_CHILD_OFF)
        .map(|(_, words)| [words[0], words[4], words[5]])
        .collect();
    assert_eq!(
        torn,
        [
            [child, CAUSE_FAILURE, panicked],
            [fragile, CAUSE_FAILURE, panicked]
        ],
        "{said:?}"
    );
    assert_eq!(said.len(), 3, "{said:?}");
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    drop((TRIM_HELD.opener.take()?, TRIM_CHILD_HELD.opener.take()?));
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static TUNED_HELD: Held = Held::new();
fn remove_tuned(_world: &mut World) -> bool {
    TUNED_HELD.removed.fetch_add(1, Ordering::Relaxed);
    true
}
static TUNED_FRAGILE: Fragile = Fragile {
    gives: None,
    held: &TUNED_HELD,
    remove: remove_tuned,
    panics_in: PanicsIn::Serve,
    set: Some(super::settings::TunedSettings::DECL),
};
static P_TUNED_FRAGILE: PresentModule = present("tuned", &[], &TUNED_FRAGILE);
static TUNED_CHILD_HELD: Held = Held::new();
/// A module that requires the tuned one, with a set of its own; its service is never asked.
static TUNED_CHILD: Fragile = Fragile {
    gives: None,
    held: &TUNED_CHILD_HELD,
    remove: remove_nothing,
    panics_in: PanicsIn::Serve,
    set: Some(LingerSettings::DECL),
};
static P_TUNED_CHILD: PresentModule = present("linger", &["tuned"], &TUNED_CHILD);

/// Whether the registry of `service` holds the module that declares the setting `key` on.
fn module_on(service: &t3dd_settings::commands::SettingsService, key: &str) -> Outcome<bool> {
    let registry = service.registry();
    let t3dd_settings::Lookup::Found { key: found, .. } = registry.decl_index().lookup(key) else {
        return Err(format!("{key} is declared").into());
    };
    let provenance = registry
        .provenance(found, t3dd_settings::Address::Common)
        .ok_or_else(|| format!("{key} has its provenance"))?;
    let row = provenance.rows.first().ok_or("one row")?;
    Ok(row.module_on)
}

/// A module torn down by a panic is off in the registry of the settings too, as a module
/// stopped is, and so is the module that requires it, stopped with it: a write to their
/// settings says the module is off.
#[test]
fn a_module_torn_down_is_off_in_the_settings() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut service = settings_service(
        &[
            ("tuned", super::settings::TunedSettings::DECL),
            ("linger", LingerSettings::DECL),
        ],
        &[],
        t3dd_settings::FactSet::new(),
        &[],
    )?;
    let mut host = prepared_host(
        &[&P_TUNED_FRAGILE, &P_TUNED_CHILD],
        true,
        &scheduler,
        &commands,
    )?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert_eq!(serve_with(&mut host, &mut ctx, &mut service).installed, 2);
    for key in ["tuned.width", "linger.wait_ms"] {
        assert!(
            module_on(&service, key)?,
            "{key}: installed, the module is on"
        );
    }
    TUNED_HELD.opener.take()?.request_service();
    assert_eq!(serve_with(&mut host, &mut ctx, &mut service).failed, 1);
    for name in ["tuned", "linger"] {
        assert_eq!(
            host.board().state_of(name),
            Some(ModuleState::Off),
            "{name}"
        );
    }
    for key in ["tuned.width", "linger.wait_ms"] {
        assert!(
            !module_on(&service, key)?,
            "{key}: torn down, the module is still on"
        );
    }
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    drop(service);
    drop(TUNED_CHILD_HELD.opener.take()?);
    assert!(closed(host), "the host kept its board");
    Ok(())
}
