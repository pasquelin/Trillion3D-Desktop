//! A preparation that says itself blocked (docs/design/core.md §3.7): the module waits, its life
//! kept — a thread that watches for what it misses lives on —; that thread asks its service and
//! the preparation runs again, for the same life, with what it kept; switched off while it
//! waits, its life ends and what it kept drops.

use core::sync::atomic::{AtomicUsize, Ordering};
use core::time::Duration;
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Mutex, PoisonError};
use t3dd_base::test_support::Outcome;

use super::common::{
    Heard, Inert, Log, TRACK, Witness, ask, closed, commands, head_of, install_launch, open_thread,
    place, prepared_host, present, result, said_host, scheduler, serve, serve_until, until,
    witness, world,
};
use t3dd_base::EngineError;
use t3dd_command::EVENT_PAYLOAD_WORDS;
use t3dd_module::commands::{HostStatus, ModuleList};
use t3dd_module::{
    ChangeCause, ModuleDeclarations, ModuleDefinition, ModuleState, PrepareContext, PreparedModule,
    PresentModule, ServiceContext,
};

/// What the capability the tests miss is named.
const CARD: &str = "test_card";

/// How long a watching thread waits for its card before it looks at its stop again: it sleeps
/// meanwhile, as its thread says.
const WATCH_PAUSE: Duration = Duration::from_millis(1);

/// What a blocked module keeps: a number, and a count of its drops.
pub(super) struct Kept {
    pub(super) number: u32,
    pub(super) dropped: &'static AtomicUsize,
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

    /// Tells the watching thread the card came.
    fn card_arrives(&self) -> Outcome {
        self.arrive
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .as_ref()
            .ok_or("no watching thread was started")?
            .send(())?;
        Ok(())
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
            return Ok(Box::new(Inert));
        }
        let (arrive, arrived) = channel::<()>();
        *self
            .seen
            .arrive
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = Some(arrive);
        let opener = context.opener().clone();
        let seen = self.seen;
        open_thread(
            context.opener(),
            "test-card-watch",
            Box::new(move |thread| {
                while !thread.should_stop() {
                    match arrived.recv_timeout(WATCH_PAUSE) {
                        Ok(()) => opener.request_service(),
                        Err(RecvTimeoutError::Timeout) => {}
                        // No card can come any more: it waits for its stop alone.
                        Err(RecvTimeoutError::Disconnected) => std::thread::sleep(WATCH_PAUSE),
                    }
                }
                seen.watchers_ended.fetch_add(1, Ordering::Relaxed);
            }),
        )?;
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
        output: None,
    };
    install_launch(&mut host, &mut ctx)?;
    let blocked = Some(ModuleState::Blocked { capability: CARD });
    for _ in 0..5 {
        serve(&mut host, &mut ctx);
        assert_eq!(host.board().state_of("restart_watch"), blocked);
    }
    assert_eq!(RESTART_SEEN.took_back(), [None]);
    RESTART_SEEN.card_arrives()?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "restart_watch",
        ModuleState::On
    ));
    assert_eq!(RESTART_SEEN.took_back(), [None, Some(7)]);
    assert_eq!(RESTART_SEEN.dropped.load(Ordering::Relaxed), 1);
    // The stop of the host asks its watching thread to stop: nothing of the test runs on.
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    assert!(until(|| RESTART_SEEN
        .watchers_ended
        .load(Ordering::Relaxed)
        > 0));
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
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
        output: None,
    };
    install_launch(&mut host, &mut ctx)?;
    assert_eq!(
        host.board().state_of("disabled_watch"),
        Some(ModuleState::Blocked { capability: CARD })
    );
    ask(&host, "disabled_watch", false, 2)?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "disabled_watch",
        ModuleState::Off
    ));
    assert_eq!(DISABLED_SEEN.dropped.load(Ordering::Relaxed), 1);
    assert!(
        until(|| DISABLED_SEEN.watchers_ended.load(Ordering::Relaxed) > 0),
        "the watching thread never ended"
    );
    scheduler.stop();
    assert!(closed(host), "the host kept its board");
    Ok(())
}

static SAYING_SEEN: Seen = Seen::new();
static SAYING: Watcher = Watcher { seen: &SAYING_SEEN };
static P_SAYING: PresentModule = present("saying_watch", &[], &SAYING);
static ASIDE_LOG: Log = Log::new();
static ASIDE: Witness = witness("a_first", &ASIDE_LOG);
/// A module placed first, never switched on: the watcher is at the place 1.
static P_ASIDE: PresentModule = present("a_first", &[], &ASIDE);

/// An event carries only numbers: `module.blocked` the place of the module, then the head of
/// the hash of the capability it misses; `module.unblocked` the place alone.
#[test]
fn blocked_and_unblocked_carry_the_place_and_the_capability() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_ASIDE, &P_SAYING], false, &scheduler)?;
    let place = place(&host, "saying_watch")?;
    assert_eq!(place, 1);
    let mut heard = Heard::of(&commands, &["module.blocked", "module.unblocked"])?;

    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
        output: None,
    };
    ask(&host, "saying_watch", true, 3)?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "saying_watch",
        ModuleState::Blocked { capability: CARD }
    ));
    let list: ModuleList = result(&commands, "module.list", "{}")?;
    let listed: Vec<(&str, &str)> = list
        .modules
        .iter()
        .map(|entry| (entry.state.as_str(), entry.capability.as_str()))
        .collect();
    assert_eq!(listed, [("off", ""), ("blocked", CARD)]);
    let status: HostStatus = result(&commands, "module.status", "{}")?;
    let blocked: Vec<(&str, &str, u64)> = status
        .blocked
        .iter()
        .map(|entry| {
            (
                entry.module.as_str(),
                entry.capability.as_str(),
                entry.capability_head,
            )
        })
        .collect();
    assert_eq!(blocked, [("saying_watch", CARD, head_of(CARD))]);
    SAYING_SEEN.card_arrives()?;
    assert!(serve_until(
        &mut host,
        &mut ctx,
        "saying_watch",
        ModuleState::On
    ));
    let status: HostStatus = result(&commands, "module.status", "{}")?;
    assert!(status.blocked.is_empty(), "unblocked");
    let said = heard.said(&commands);
    let mut blocked_words = [0; EVENT_PAYLOAD_WORDS];
    blocked_words[0] = place;
    blocked_words[1] = head_of(CARD);
    let mut unblocked_words = [0; EVENT_PAYLOAD_WORDS];
    unblocked_words[0] = place;
    assert_eq!(said, [(0, blocked_words), (1, unblocked_words)]);
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    // Its watching thread holds the opener of its life until it ends.
    assert!(until(
        || SAYING_SEEN.watchers_ended.load(Ordering::Relaxed) > 0
    ));
    assert!(closed(host), "the host kept its board");
    Ok(())
}

/// The preparations of the module blocked once.
static ONCE_PREPARED: AtomicUsize = AtomicUsize::new(0);

/// A module whose first preparation says it blocked, with no thread to unblock it; every later
/// preparation runs.
struct BlockedOnce;

impl ModuleDefinition for BlockedOnce {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        Ok(ModuleDeclarations::new())
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        if ONCE_PREPARED.fetch_add(1, Ordering::Relaxed) == 0 {
            return Err(context.blocked(
                CARD,
                t3dd_base::message!("no card of the tests yet"),
                None,
            ));
        }
        Ok(Box::new(Inert))
    }
}

static ONCE: BlockedOnce = BlockedOnce;
static P_ONCE: PresentModule = present("once_blocked", &[], &ONCE);

/// A module blocked, then switched off, whose next life is prepared at once, says no
/// unblocking: the life that was blocked ended with its switch-off.
#[test]
fn unblocked_is_not_said_for_a_life_never_blocked() -> Outcome {
    let scheduler = scheduler()?;
    let (mut host, commands) = said_host(&[&P_ONCE], false, &scheduler)?;
    let mut heard = Heard::of(&commands, &["module.unblocked"])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TRACK,
        world: &mut world,
        output: None,
    };
    let blocked = ModuleState::Blocked { capability: CARD };
    for (invocation, on, state) in [
        (4, true, blocked),
        (5, false, ModuleState::Off),
        (6, true, ModuleState::On),
    ] {
        ask(&host, "once_blocked", on, invocation)?;
        assert!(serve_until(&mut host, &mut ctx, "once_blocked", state));
    }
    assert!(heard.said(&commands).is_empty());
    host.stop_all(&mut ctx, ChangeCause::HostStop);
    scheduler.stop();
    drop(commands);
    assert!(closed(host), "the host kept its board");
    Ok(())
}
