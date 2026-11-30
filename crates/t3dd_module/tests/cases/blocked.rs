//! A preparation that says itself blocked (docs/design/core.md §3.7): the module waits, its life
//! kept — a thread that watches for what it misses lives on —; that thread asks its service and
//! the preparation runs again, for the same life, with what it kept; switched off while it
//! waits, its life ends and what it kept drops.

use core::sync::atomic::{AtomicUsize, Ordering};
use std::sync::mpsc::{Sender, channel};
use std::sync::{Arc, Mutex, PoisonError};

use super::common::{
    DIRECTORY, Outcome, TRACK, command_settings, commands, host_facts, install_launch,
    prepared_host, present, scheduler, serve, until, values, world,
};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, MonotonicClock};
use t3dd_collections::ContentHash;
use t3dd_command::{EVENT_PAYLOAD_WORDS, RegistryBuilder, SourceId};
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleState, PrepareContext, PrepareInputs,
    PreparedModule, PresentModule, RunningModule, ServiceContext, StartOutput, StopContext, Switch,
};
use t3dd_settings::FactSet;
use t3dd_tasks::{CoreOccupancy, DedicatedRole, DedicatedSpec};

/// What the capability the tests miss is named.
const CARD: &str = "test_card";

/// What a blocked module keeps: a number, and a count of its drops.
struct Kept {
    number: u32,
    dropped: &'static AtomicUsize,
}

impl Drop for Kept {
    fn drop(&mut self) {
        self.dropped.fetch_add(1, Ordering::Relaxed);
    }
}

/// What one watcher module of the tests sees.
struct Seen {
    /// The drops of what it kept.
    dropped: AtomicUsize,
    /// What each of its preparations took back of what it kept.
    took_back: Mutex<Vec<Option<u32>>>,
    /// What tells its watching thread the card came.
    arrive: Mutex<Option<Sender<()>>>,
    /// The threads of its watching that ended.
    watchers_ended: AtomicUsize,
}

impl Seen {
    const fn new() -> Self {
        Self {
            dropped: AtomicUsize::new(0),
            took_back: Mutex::new(Vec::new()),
            arrive: Mutex::new(None),
            watchers_ended: AtomicUsize::new(0),
        }
    }

    fn took_back(&self) -> Vec<Option<u32>> {
        self.took_back
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// A module whose first preparation finds no card: it starts a thread that watches for one,
/// keeps a number, and says itself blocked; the next takes the number back and runs.
struct Watcher {
    seen: &'static Seen,
}

impl ModuleDefinition for Watcher {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let kept = context
            .take_kept()
            .and_then(|kept| kept.downcast::<Kept>().ok());
        self.seen
            .took_back
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(kept.as_ref().map(|kept| kept.number));
        if kept.is_some() {
            return Ok(Box::new(Running));
        }
        let (arrive, arrived) = channel::<()>();
        *self
            .seen
            .arrive
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(arrive);
        let opener = context.opener().clone();
        let seen = self.seen;
        context
            .opener()
            .spawn_dedicated(
                DedicatedSpec {
                    name: "test-card-watch",
                    role: DedicatedRole::Service,
                    class: None,
                    stack_bytes: None,
                    occupancy: CoreOccupancy::Sleeping,
                },
                Box::new(move |thread| {
                    while !thread.should_stop() {
                        if arrived.try_recv().is_ok() {
                            opener.request_service();
                        }
                        std::thread::yield_now();
                    }
                    seen.watchers_ended.fetch_add(1, Ordering::Relaxed);
                }),
            )
            .map_err(|error| {
                EngineError::new(
                    t3dd_base::HasErrorCode::code(&error),
                    t3dd_base::message!("the watching thread did not start"),
                )
            })?;
        Err(context.blocked(
            CARD,
            t3dd_base::message!("no card of the tests yet"),
            Some(Box::new(Kept {
                number: 7,
                dropped: &self.seen.dropped,
            })),
        ))
    }
}

/// A watcher installed and running.
struct Running;

impl PreparedModule for Running {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for Running {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

static RESTART_SEEN: Seen = Seen::new();
static RESTART: Watcher = Watcher {
    seen: &RESTART_SEEN,
};
static P_RESTART: PresentModule = present("restart_watch", &[], &RESTART);

/// A preparation blocked at the launch leaves the start whole and the module blocked, naming
/// what it misses, lot after lot; its thread asks its service, and the preparation runs again
/// with what it kept, and the module is installed.
#[test]
fn a_blocked_preparation_restarts_on_request() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_RESTART], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    let blocked = Some(ModuleState::Blocked { capability: CARD });
    for _ in 0..5 {
        serve(&mut host, &mut ctx);
        assert_eq!(host.state_of("restart_watch"), blocked);
    }
    assert_eq!(RESTART_SEEN.took_back(), [None]);
    if let Some(arrive) = RESTART_SEEN
        .arrive
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
    {
        arrive.send(())?;
    }
    while host.state_of("restart_watch") != Some(ModuleState::On) {
        serve(&mut host, &mut ctx);
        std::thread::yield_now();
    }
    assert_eq!(RESTART_SEEN.took_back(), [None, Some(7)]);
    assert_eq!(RESTART_SEEN.dropped.load(Ordering::Relaxed), 1);
    scheduler.stop();
    Ok(())
}

static DISABLED_SEEN: Seen = Seen::new();
static DISABLED: Watcher = Watcher {
    seen: &DISABLED_SEEN,
};
static P_DISABLED: PresentModule = present("disabled_watch", &[], &DISABLED);

/// A module switched off while it waits blocked ends its life: what it kept drops, and its
/// watching thread is asked to stop, and ends.
#[test]
fn a_blocked_module_disabled_closes_what_it_kept() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_DISABLED], true, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    install_launch(&mut host, &mut ctx)?;
    assert_eq!(
        host.state_of("disabled_watch"),
        Some(ModuleState::Blocked { capability: CARD })
    );
    let off = Switch {
        on: false,
        cascade: false,
        dry_run: false,
        invocation: 2,
    };
    host.board().request("disabled_watch", off)?;
    while host.state_of("disabled_watch") != Some(ModuleState::Off) {
        serve(&mut host, &mut ctx);
        std::thread::yield_now();
    }
    assert_eq!(DISABLED_SEEN.dropped.load(Ordering::Relaxed), 1);
    while DISABLED_SEEN.watchers_ended.load(Ordering::Relaxed) == 0 {
        std::thread::yield_now();
    }
    scheduler.stop();
    Ok(())
}

static SAYING_SEEN: Seen = Seen::new();
static SAYING: Watcher = Watcher { seen: &SAYING_SEEN };
static P_SAYING: PresentModule = present("saying_watch", &[], &SAYING);

/// The first eight bytes of the hash of `text`, as an event carries a name.
fn head_of(text: &str) -> u64 {
    let hash = ContentHash::of(text.as_bytes());
    let mut head = [0_u8; size_of::<u64>()];
    head.copy_from_slice(&hash.0[..size_of::<u64>()]);
    u64::from_le_bytes(head)
}

/// An event carries only numbers: `module.blocked` the place of the module, then the head of
/// the hash of the capability it misses; `module.unblocked` the place alone.
#[test]
fn blocked_and_unblocked_carry_the_place_and_the_capability() -> Outcome {
    let scheduler = scheduler()?;
    let clock = MonotonicClock::start();
    let mut host = ModuleHost::declare(&[&P_SAYING], DIRECTORY, values(), clock)?;
    let settings = command_settings();
    let mut builder = RegistryBuilder::new(DIRECTORY, &settings, host_facts());
    builder.add_set(&t3dd_module::commands::SET)?;
    builder.publish(Box::new(host.board()))?;
    let commands = Arc::new(builder.freeze()?);
    host.prepare_all(
        &scheduler.job_spawner(),
        &scheduler.task_opener(),
        &|_| false,
        &mut |_| PrepareInputs::new(Arc::clone(&commands), FactSet::default(), clock),
        &mut |_| {},
    )?;
    host.attach_commands(Arc::clone(&commands));
    let topics = [
        commands.topic("module.blocked").ok_or("module.blocked")?,
        commands
            .topic("module.unblocked")
            .ok_or("module.unblocked")?,
    ];
    commands
        .subscribe(SourceId::live(1), &topics)
        .ok_or("subscribed")?;
    let mut sorter = commands.event_sorter().ok_or("one sorter")?;

    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
    };
    let on = Switch {
        on: true,
        cascade: false,
        dry_run: false,
        invocation: 3,
    };
    host.board().request("saying_watch", on)?;
    let blocked = Some(ModuleState::Blocked { capability: CARD });
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        host.state_of("saying_watch") == blocked
    }));
    if let Some(arrive) = SAYING_SEEN
        .arrive
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .as_ref()
    {
        arrive.send(())?;
    }
    assert!(until(|| {
        serve(&mut host, &mut ctx);
        host.state_of("saying_watch") == Some(ModuleState::On)
    }));
    commands.sort_events(&mut sorter);
    let read = commands.read_events(&topics, 0, 16);
    let said: Vec<(u16, [u64; EVENT_PAYLOAD_WORDS])> = read
        .events
        .iter()
        .map(|event| (event.topic, event.payload))
        .collect();
    let mut blocked_words = [0; EVENT_PAYLOAD_WORDS];
    blocked_words[1] = head_of(CARD);
    let unblocked_words = [0; EVENT_PAYLOAD_WORDS];
    assert_eq!(
        said,
        [(topics[0].0, blocked_words), (topics[1].0, unblocked_words)]
    );
    host.stop_all(&mut ctx, t3dd_module::ChangeCause::HostStop);
    scheduler.stop();
    Ok(())
}
