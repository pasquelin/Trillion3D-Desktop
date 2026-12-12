//! What a module hands the host for the whole life of the host (docs/design/core.md §3.7, §4):
//! written at once in a cell the host holds, it outlives a preparation that fails, panics or is
//! abandoned, is read back by the next preparations and never taken, and drops, caught, when
//! the host ends. And the frozen registry a preparation shares with a thread of its module.

use core::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, PoisonError, Weak};
use t3dd_base::test_support::Outcome;

use super::common::{
    Inert, Latch, ask, closed, commands, journal_lines_after, open_thread, prepared_host, present,
    scheduler, serve, serve_until, switch_and_serve, until, world,
};
use t3dd_alloc::{TrimReport, TrimScope};
use t3dd_base::{EngineError, TrackId};
use t3dd_command::Registry;
use t3dd_module::{
    ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleState, PrepareContext, PreparedModule,
    PresentModule, RunningModule, ServiceContext, StartOutput, StopContext, codes,
};

/// A value a module hands the host: the number of the preparation that gave it.
struct Doorbell {
    given_by: usize,
}

/// What the value a preparation reads back says: the number of the preparation that gave it,
/// `None` when it reads none.
fn read_back(context: &PrepareContext<'_>) -> Option<usize> {
    context
        .kept_for_host()
        .and_then(|value| value.downcast_ref::<Doorbell>().map(|bell| bell.given_by))
}

/// How the first preparation of a keeper ends, once it handed its value to the host.
#[derive(Clone, Copy)]
enum FirstEnd {
    /// With an error.
    Fails,
    /// With a panic.
    Panics,
    /// Once the latch opens, the test having asked the module off meanwhile.
    Waits(&'static Latch),
}

/// What the preparations of one keeper saw.
struct Seen {
    /// The preparations that began.
    prepared: AtomicUsize,
    /// Whether the first preparation handed its value and waits behind its latch.
    began: AtomicBool,
    /// Whether the first preparation came back from its latch.
    returned: AtomicBool,
    /// What each preparation read back as it began.
    read: Mutex<Vec<Option<usize>>>,
    /// The value the first preparation handed, weakly.
    given: Mutex<Option<Weak<Doorbell>>>,
}

impl Seen {
    const fn new() -> Self {
        Self {
            prepared: AtomicUsize::new(0),
            began: AtomicBool::new(false),
            returned: AtomicBool::new(false),
            read: Mutex::new(Vec::new()),
            given: Mutex::new(None),
        }
    }

    fn prepared(&self) -> usize {
        self.prepared.load(Ordering::Acquire)
    }

    fn read(&self) -> Vec<Option<usize>> {
        self.read
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }

    /// Whether the value the first preparation handed is still held by someone.
    fn given_alive(&self) -> bool {
        self.given
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .is_some_and(|given| given.strong_count() > 0)
    }
}

/// A module whose first preparation hands a value to the host, then ends as `first` says;
/// every later preparation only reads the value back and succeeds.
struct Keeper {
    first: FirstEnd,
    seen: &'static Seen,
}

impl ModuleDefinition for Keeper {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let seen = self.seen;
        let number = seen.prepared.fetch_add(1, Ordering::AcqRel) + 1;
        seen.read
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(read_back(context));
        if number > 1 {
            return Ok(Box::new(Inert));
        }
        let value = Arc::new(Doorbell { given_by: number });
        *seen.given.lock().unwrap_or_else(PoisonError::into_inner) = Some(Arc::downgrade(&value));
        context.keep_for_host(value);
        match self.first {
            FirstEnd::Fails => {
                t3dd_base::error_code!(FAILED = "witness.failed_on_purpose");
                Err(EngineError::new(
                    FAILED,
                    t3dd_base::message!("the first preparation of the keeper fails on purpose"),
                ))
            }
            FirstEnd::Panics => panic!("the first preparation of the keeper panics on purpose"),
            FirstEnd::Waits(latch) => {
                seen.began.store(true, Ordering::Release);
                let passed = latch.pass();
                seen.returned.store(true, Ordering::Release);
                passed?;
                Ok(Box::new(Inert))
            }
        }
    }
}

static FAILS_SEEN: Seen = Seen::new();
static FAILS: Keeper = Keeper {
    first: FirstEnd::Fails,
    seen: &FAILS_SEEN,
};
static P_FAILS: PresentModule = present("keeper_fails", &[], &FAILS);

static PANICS_SEEN: Seen = Seen::new();
static PANICS: Keeper = Keeper {
    first: FirstEnd::Panics,
    seen: &PANICS_SEEN,
};
static P_PANICS: PresentModule = present("keeper_panics", &[], &PANICS);

static ABANDONED_LATCH: Latch = Latch::new();
static ABANDONED_SEEN: Seen = Seen::new();
static ABANDONED: Keeper = Keeper {
    first: FirstEnd::Waits(&ABANDONED_LATCH),
    seen: &ABANDONED_SEEN,
};
static P_ABANDONED: PresentModule = present("keeper_abandoned", &[], &ABANDONED);

/// Asks `name` on, then serves until its first preparation ran and the module is off again: its
/// switch-on failed.
fn first_switch_on_fails(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    name: &str,
    seen: &Seen,
) -> Outcome {
    ask(host, name, true, 1)?;
    let failed = until(|| {
        serve(host, ctx);
        seen.prepared() == 1 && host.board().state_of(name) == Some(ModuleState::Off)
    });
    if !failed {
        return Err(format!("the first switch-on of {name} never ended").into());
    }
    Ok(())
}

/// The second switch-on of `name` reads back the value its first preparation handed — which
/// `first_ends` made end without an outcome the host takes —; the host holds the value until it
/// ends, then lets it go.
fn kept_after(
    present: &'static PresentModule,
    seen: &'static Seen,
    first_ends: fn(&mut ModuleHost, &mut ServiceContext<'_>, &str, &Seen) -> Outcome,
) -> Outcome {
    let name = present.name.0;
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[present], false, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    first_ends(&mut host, &mut ctx, name, seen)?;
    assert!(
        seen.given_alive(),
        "the host let the value go with the preparation"
    );
    switch_and_serve(&mut host, &mut ctx, name, true)?;
    assert_eq!(seen.read(), [None, Some(1)]);
    assert!(seen.given_alive(), "a preparation took the value");
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    assert!(!seen.given_alive(), "the value outlived the host");
    Ok(())
}

/// A value handed to the host by a preparation that then fails is read back by the next
/// preparation of the module.
#[test]
fn a_value_kept_for_the_host_survives_a_failed_preparation() -> Outcome {
    kept_after(&P_FAILS, &FAILS_SEEN, first_switch_on_fails)
}

/// A value handed to the host by a preparation that then panics is read back by the next
/// preparation of the module.
#[test]
fn a_value_kept_for_the_host_survives_a_panicking_preparation() -> Outcome {
    kept_after(&P_PANICS, &PANICS_SEEN, first_switch_on_fails)
}

/// Asks `name` on, then off while its first preparation waits behind its latch: the host
/// abandons that preparation, whose success comes after the end of its life.
fn first_preparation_abandoned(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    name: &str,
    seen: &Seen,
) -> Outcome {
    let latch = ABANDONED_LATCH.held();
    ask(host, name, true, 1)?;
    serve(host, ctx);
    if !until(|| seen.began.load(Ordering::Acquire)) {
        return Err("the first preparation never began".into());
    }
    ask(host, name, false, 2)?;
    serve(host, ctx);
    // The switch-off taken while the preparation waits: the host abandons it, it does not stop
    // a module that ran.
    assert_eq!(host.board().state_of(name), Some(ModuleState::Stopping));
    latch.open();
    if !serve_until(host, ctx, name, ModuleState::Off) {
        return Err(format!("{name} never went off").into());
    }
    if !until(|| seen.returned.load(Ordering::Acquire)) {
        return Err("the first preparation never came back".into());
    }
    Ok(())
}

/// A value handed to the host by a preparation the host abandons — its module asked off while
/// it runs — is read back by the next preparation of the module.
#[test]
fn a_value_kept_for_the_host_survives_an_abandoned_preparation() -> Outcome {
    kept_after(&P_ABANDONED, &ABANDONED_SEEN, first_preparation_abandoned)
}

/// What the preparation of the replacer saw: what it read back at each of its four reads,
/// whether the first value dropped once replaced, and whether `take_kept` gave anything.
type Replaced = (Vec<Option<usize>>, bool, bool);

static REPLACED: Mutex<Option<Replaced>> = Mutex::new(None);

/// A module whose preparation hands a value, reads it back, hands a second one in its place,
/// then reads again around a `take_kept`.
struct Replacer;

impl ModuleDefinition for Replacer {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let mut read = vec![read_back(context)];
        let first = Arc::new(Doorbell { given_by: 1 });
        let first_held = Arc::downgrade(&first);
        context.keep_for_host(first);
        read.push(read_back(context));
        context.keep_for_host(Arc::new(Doorbell { given_by: 2 }));
        let first_dropped = first_held.strong_count() == 0;
        read.push(read_back(context));
        let took = context.take_kept().is_some();
        read.push(read_back(context));
        *REPLACED.lock().unwrap_or_else(PoisonError::into_inner) =
            Some((read, first_dropped, took));
        Ok(Box::new(Inert))
    }
}

static REPLACER: Replacer = Replacer;
static P_REPLACER: PresentModule = present("keeper_replacer", &[], &REPLACER);

/// A value handed in a preparation is read back by that same preparation; a second one takes
/// its place, the first dropped; `take_kept`, the value of a blocked life, neither gives nor
/// touches it.
#[test]
fn a_value_kept_in_the_same_preparation_is_read_back() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let host = prepared_host(&[&P_REPLACER], true, &scheduler, &commands)?;
    let seen = REPLACED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .ok_or("the replacer was never prepared")?;
    assert_eq!(seen, (vec![None, Some(1), Some(2), Some(2)], true, false));
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// A value whose drop panics.
struct Bomb;

impl Drop for Bomb {
    fn drop(&mut self) {
        panic!("the drop of the value kept for the host panics on purpose");
    }
}

/// A module whose preparation hands the host a value whose drop panics.
struct BombKeeper;

impl ModuleDefinition for BombKeeper {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        context.keep_for_host(Arc::new(Bomb));
        Ok(Box::new(Inert))
    }
}

static BOMB_KEEPER: BombKeeper = BombKeeper;
static P_BOMB_KEEPER: PresentModule = present("keeper_bomb", &[], &BOMB_KEEPER);

/// The value a module kept for the host drops at the end of the host, caught: a drop that panics
/// is said in the journal and never leaves the drop of the host.
#[test]
fn a_value_kept_for_the_host_drops_caught_at_its_end() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let host = prepared_host(&[&P_BOMB_KEEPER], true, &scheduler, &commands)?;
    let after = t3dd_journal::newest_sequence();
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    let said = format!(
        "{}: a value the module keeper_bomb made",
        codes::DROP_PANICKED.as_str()
    );
    assert_eq!(journal_lines_after(after, &said)?, 1);
    Ok(())
}

/// The values of the ordered keepers, in the order they dropped: the module, and whether the
/// value was its life or the one it kept for the host.
static DROPPED: Mutex<Vec<(&'static str, &'static str)>> = Mutex::new(Vec::new());

/// Notes that `what` of `module` dropped.
fn note_dropped(module: &'static str, what: &'static str) {
    DROPPED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push((module, what));
}

/// The value an ordered keeper hands the host: it notes its drop.
struct Noted {
    module: &'static str,
}

impl Drop for Noted {
    fn drop(&mut self) {
        note_dropped(self.module, "kept");
    }
}

/// The value of a life of an ordered keeper, prepared then running: it notes its drop.
struct NotedLife {
    module: &'static str,
}

impl Drop for NotedLife {
    fn drop(&mut self) {
        note_dropped(self.module, "life");
    }
}

impl PreparedModule for NotedLife {
    fn install(
        self: Box<Self>,
        _ctx: &mut ServiceContext<'_>,
        _output: &mut StartOutput,
    ) -> Result<Box<dyn RunningModule>, EngineError> {
        Ok(self)
    }
}

impl RunningModule for NotedLife {
    fn trim(&mut self, _scope: TrimScope, _report: &mut TrimReport) {}

    fn stop(self: Box<Self>, _context: &mut StopContext<'_>) {}
}

/// A module whose life and whose value handed to the host both note their drop.
struct OrderedKeeper {
    module: &'static str,
}

impl ModuleDefinition for OrderedKeeper {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        context.keep_for_host(Arc::new(Noted {
            module: self.module,
        }));
        Ok(Box::new(NotedLife {
            module: self.module,
        }))
    }
}

static ORDERED_FIRST: OrderedKeeper = OrderedKeeper {
    module: "ordered_first",
};
static P_ORDERED_FIRST: PresentModule = present("ordered_first", &[], &ORDERED_FIRST);
static ORDERED_SECOND: OrderedKeeper = OrderedKeeper {
    module: "ordered_second",
};
static P_ORDERED_SECOND: PresentModule =
    present("ordered_second", &["ordered_first"], &ORDERED_SECOND);

/// At the end of the host, the value a module kept for it drops with its module, after the
/// value of its life, in the reverse order of the start: all of a module before anything of the
/// module it requires.
#[test]
fn the_values_kept_for_the_host_drop_with_their_module() -> Outcome {
    let scheduler = scheduler()?;
    let commands = commands()?;
    let host = prepared_host(
        &[&P_ORDERED_SECOND, &P_ORDERED_FIRST],
        true,
        &scheduler,
        &commands,
    )?;
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    let dropped = core::mem::take(&mut *DROPPED.lock().unwrap_or_else(PoisonError::into_inner));
    assert_eq!(
        dropped,
        [
            ("ordered_second", "life"),
            ("ordered_second", "kept"),
            ("ordered_first", "life"),
            ("ordered_first", "kept"),
        ]
    );
    Ok(())
}

/// Whether the preparation of the replacing bomb keeper went on past its second hand-over.
static WENT_ON: AtomicBool = AtomicBool::new(false);

/// A module whose preparation hands the host a value whose drop panics, then another in its
/// place.
struct BombReplacer;

impl ModuleDefinition for BombReplacer {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        context.keep_for_host(Arc::new(Bomb));
        context.keep_for_host(Arc::new(Doorbell { given_by: 1 }));
        WENT_ON.store(true, Ordering::Release);
        Ok(Box::new(Inert))
    }
}

static BOMB_REPLACER: BombReplacer = BombReplacer;
static P_BOMB_REPLACER: PresentModule = present("keeper_replaced_bomb", &[], &BOMB_REPLACER);

/// A value replaced by a second hand-over drops caught, as every value of a module the host lets
/// go: its drop that panics is said in the journal, and the preparation goes on and succeeds.
#[test]
fn a_replaced_value_drops_caught() -> Outcome {
    let after = t3dd_journal::newest_sequence();
    let scheduler = scheduler()?;
    let commands = commands()?;
    let host = prepared_host(&[&P_BOMB_REPLACER], true, &scheduler, &commands)?;
    assert!(
        WENT_ON.load(Ordering::Acquire),
        "the preparation stopped at the drop"
    );
    let said = format!(
        "{}: a value the module keeper_replaced_bomb made",
        codes::DROP_PANICKED.as_str()
    );
    assert_eq!(journal_lines_after(after, &said)?, 1);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// Opened by the test once the host ended: the late keeper hands its value then.
static LATE_LATCH: Latch = Latch::new();
/// Whether the preparation of the late keeper waits behind its latch.
static LATE_BEGAN: AtomicBool = AtomicBool::new(false);
/// Whether the preparation of the late keeper handed its value.
static LATE_KEPT: AtomicBool = AtomicBool::new(false);

/// A module whose preparation waits behind its latch, then hands the host a value whose drop
/// panics.
struct LateKeeper;

impl ModuleDefinition for LateKeeper {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        LATE_BEGAN.store(true, Ordering::Release);
        LATE_LATCH.pass()?;
        context.keep_for_host(Arc::new(Bomb));
        LATE_KEPT.store(true, Ordering::Release);
        Ok(Box::new(Inert))
    }
}

static LATE_KEEPER: LateKeeper = LateKeeper;
static P_LATE_KEEPER: PresentModule = present("keeper_late", &[], &LATE_KEEPER);

/// A value handed to the host by a preparation still running when the host ended drops caught
/// once the last preparation lets the outcomes go: a drop that panics is said in the journal
/// and never leaves the worker.
#[test]
fn a_value_kept_after_the_end_of_the_host_drops_caught() -> Outcome {
    let after = t3dd_journal::newest_sequence();
    let scheduler = scheduler()?;
    let commands = commands()?;
    let mut host = prepared_host(&[&P_LATE_KEEPER], false, &scheduler, &commands)?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let latch = LATE_LATCH.held();
    ask(&host, "keeper_late", true, 1)?;
    serve(&mut host, &mut ctx);
    if !until(|| LATE_BEGAN.load(Ordering::Acquire)) {
        return Err("the preparation never began".into());
    }
    let board = Arc::downgrade(&host.board());
    drop(host);
    // The host ended: the value is handed now, to the cell the preparation still holds.
    latch.open();
    assert!(
        until(|| board.upgrade().is_none()),
        "the outcomes kept the board"
    );
    assert!(
        LATE_KEPT.load(Ordering::Acquire),
        "the value was never handed"
    );
    let said = format!(
        "{}: a value the module keeper_late made",
        codes::DROP_PANICKED.as_str()
    );
    assert_eq!(journal_lines_after(after, &said)?, 1);
    scheduler.stop();
    drop(commands);
    Ok(())
}

/// The registry the preparation of the holder shared with its thread, as the thread read it
/// once the preparation had ended.
static HELD_REGISTRY: Mutex<Option<Arc<Registry>>> = Mutex::new(None);
/// Opened by the test once the preparation ended: the thread reads its registry then.
static HOLDER_LATCH: Latch = Latch::new();

/// A module whose preparation hands the shared registry to a thread of its own, which reads it
/// once the preparation ended.
struct RegistryHolder;

impl ModuleDefinition for RegistryHolder {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let registry = context.shared_commands();
        open_thread(
            context.opener(),
            "test-registry-holder",
            Box::new(move |_thread| {
                if HOLDER_LATCH.pass().is_ok() {
                    *HELD_REGISTRY.lock().unwrap_or_else(PoisonError::into_inner) = Some(registry);
                }
            }),
        )?;
        Ok(Box::new(Inert))
    }
}

static REGISTRY_HOLDER: RegistryHolder = RegistryHolder;
static P_REGISTRY_HOLDER: PresentModule = present("registry_holder", &[], &REGISTRY_HOLDER);

/// A thread of a module holds the frozen registry its preparation shared with it beyond the end
/// of that preparation: the very registry the preparation read.
#[test]
fn a_prepared_module_holds_the_registry_on_its_thread() -> Outcome {
    let scheduler = scheduler()?;
    let latch = HOLDER_LATCH.held();
    let commands = commands()?;
    let host = prepared_host(&[&P_REGISTRY_HOLDER], true, &scheduler, &commands)?;
    // The preparation ended: what the thread reads now, it holds by itself.
    latch.open();
    assert!(until(|| HELD_REGISTRY
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .is_some()));
    let held = HELD_REGISTRY
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .ok_or("the thread read no registry")?;
    assert!(Arc::ptr_eq(&held, &commands));
    let topics = commands.topic_decls().count();
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    // The preparation, the host and the test let it go: the copy of the thread alone holds the
    // registry, and reads it.
    assert!(
        until(|| Arc::strong_count(&held) == 1),
        "the registry is held by {} copies",
        Arc::strong_count(&held)
    );
    assert_eq!(held.topic_decls().count(), topics);
    Ok(())
}
