//! The window of loading and its depots (`docs/design/core.md` amendment 90, part A): a window
//! closes at the service point of the host once every living hold said it done, and each taker
//! of a depot after every poster of it; never on a timer; a module stopped holds nothing; the
//! opening and the closing wake the modules that watch or hold; a depot gives back a value it
//! cannot hold, wakes its taker at each post and its posters when room comes back, refuses a value
//! of a foreign type and counts it, and a taker started late or again receives every value its
//! posters keep living. At rest, a window open costs nothing per image, and the ways of a value
//! allocate nothing.

use core::any::Any;
use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use t3dd_base::test_support::Outcome;
use t3dd_base::{EngineError, ModuleName, NanoDuration, TrackId};
use t3dd_module::{
    ChangeCause, LoadingDepot, LoadingDepotIntake, LoadingHeld, LoadingHold, LoadingPhase,
    LoadingRelay, LoadingWatch, ModuleDeclarations, ModuleDefinition, ModuleHost, ModuleHostValues,
    ModuleState, PrepareContext, PreparedModule, PresentModule, RunningModule, ServiceContext,
};
use t3dd_settings::SettingsRegistry;
use t3dd_tasks::{Scheduler, WindowKind};

use super::common::{
    DIRECTORY, KeptOpener, closed, journal_lines_after, present, rest, said_host, scheduler, serve,
    switch_and_serve, until, values, world,
};

/// What a module of the tests that takes part in the window sees and is asked: its opener, its
/// services, whether it says the window done at its service, the last window it said done, the
/// values it took, those it posts once, those it keeps living, and its posts that went through.
struct Seen {
    opener: KeptOpener,
    served: AtomicU32,
    ready: AtomicBool,
    said_done: AtomicU64,
    taken: Mutex<Vec<u64>>,
    to_post: Mutex<Vec<u64>>,
    live: Mutex<Vec<u64>>,
    posted: AtomicU32,
    /// The count its hold says it waits for, at each of its services.
    pending: AtomicU32,
    /// Whether its service leaves the values of its depot where they are.
    takes_nothing: AtomicBool,
}

impl Seen {
    const fn new() -> Self {
        Self {
            opener: KeptOpener::new(),
            served: AtomicU32::new(0),
            ready: AtomicBool::new(false),
            said_done: AtomicU64::new(0),
            taken: Mutex::new(Vec::new()),
            to_post: Mutex::new(Vec::new()),
            live: Mutex::new(Vec::new()),
            posted: AtomicU32::new(0),
            pending: AtomicU32::new(0),
            takes_nothing: AtomicBool::new(false),
        }
    }

    fn served(&self) -> u32 {
        self.served.load(Ordering::Acquire)
    }

    fn taken(&self) -> Vec<u64> {
        self.taken
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
    }
}

/// What a module of the tests does in the window.
#[derive(Clone, Copy)]
struct Part {
    /// It takes a hold at its preparation, and says the window done at its service once ready.
    holds: bool,
    /// It watches the window.
    watches: bool,
    /// The depot it posts in.
    posts: Option<&'static str>,
    /// The depot it takes from; at its service under `takes_at_service`.
    takes: Option<&'static str>,
    takes_at_service: bool,
    /// Its first preparation says it blocked; prepared again, it runs.
    blocks_first: bool,
    /// The depots it also posts in, and those it also takes from (never at its service).
    more_posts: &'static [&'static str],
    more_takes: &'static [&'static str],
}

/// Nothing in the window.
const NOTHING: Part = Part {
    holds: false,
    watches: false,
    posts: None,
    takes: None,
    takes_at_service: false,
    blocks_first: false,
    more_posts: &[],
    more_takes: &[],
};

/// Fixed (structure): what a module of the tests that waits blocked misses.
const BLOCKED_CARD: &str = "test.loading_card";

/// A module of the tests that takes part in the window.
struct Loader {
    seen: &'static Seen,
    part: Part,
}

impl ModuleDefinition for Loader {
    fn declare(&self) -> Result<ModuleDeclarations, EngineError> {
        let mut declared = ModuleDeclarations::new();
        if let Some(name) = self.part.posts {
            declared.loading_depot_posts(name);
        }
        if let Some(name) = self.part.takes {
            declared.loading_depot_takes(name);
        }
        for &name in self.part.more_posts {
            declared.loading_depot_posts(name);
        }
        for &name in self.part.more_takes {
            declared.loading_depot_takes(name);
        }
        Ok(declared)
    }

    fn prepare(
        &self,
        context: &mut PrepareContext<'_>,
    ) -> Result<Box<dyn PreparedModule>, EngineError> {
        let opener = context.opener();
        self.seen.opener.keep(opener);
        if self.part.blocks_first && context.take_kept().is_none() {
            return Err(context.blocked(
                BLOCKED_CARD,
                t3dd_base::message!("no card of the tests yet"),
                Some(Box::new(())),
            ));
        }
        let opener = context.opener();
        self.seen
            .taken
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clear();
        let hold = if self.part.holds {
            Some(opener.loading_hold()?)
        } else {
            None
        };
        // A module that holds is woken by the window as one that watches: both read it.
        let watch = (self.part.holds || self.part.watches).then(|| opener.loading_watch());
        let depot = self
            .part
            .posts
            .map(|name| opener.loading_depot(name))
            .transpose()?;
        let intake = self
            .part
            .takes
            .filter(|_| self.part.takes_at_service)
            .map(|name| opener.loading_depot_intake(name))
            .transpose()?;
        Ok(Box::new(LoaderRunning {
            seen: self.seen,
            hold,
            watch,
            depot,
            intake,
            life_seen: 0,
            back: Vec::new(),
        }))
    }
}

/// A module of the tests running.
struct LoaderRunning {
    seen: &'static Seen,
    hold: Option<LoadingHold>,
    watch: Option<LoadingWatch>,
    depot: Option<LoadingDepot>,
    intake: Option<LoadingDepotIntake>,
    /// The life of the taker its live values were last posted for.
    life_seen: u64,
    /// The values it keeps to post.
    back: Vec<Box<dyn Any + Send>>,
}

impl PreparedModule for LoaderRunning {
    t3dd_module::installs_as_is!();
}

impl RunningModule for LoaderRunning {
    t3dd_module::trims_nothing!();
    t3dd_module::stops_nothing!();

    fn serve(&mut self, _ctx: &mut ServiceContext<'_>) {
        self.seen.served.fetch_add(1, Ordering::AcqRel);
        if let Some(depot) = &self.depot {
            let life = depot.taker_life();
            if life != self.life_seen {
                self.life_seen = life;
                if life != 0 {
                    let live = self
                        .seen
                        .live
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner);
                    self.back.extend(
                        live.iter()
                            .map(|&value| Box::new(value) as Box<dyn Any + Send>),
                    );
                }
            }
            let once = core::mem::take(
                &mut *self
                    .seen
                    .to_post
                    .lock()
                    .unwrap_or_else(PoisonError::into_inner),
            );
            self.back.extend(
                once.into_iter()
                    .map(|value| Box::new(value) as Box<dyn Any + Send>),
            );
            while let Some(value) = self.back.pop() {
                match depot.post(value) {
                    Ok(()) => {
                        self.seen.posted.fetch_add(1, Ordering::AcqRel);
                    }
                    Err(full) => {
                        self.back.push(full.0);
                        break;
                    }
                }
            }
        }
        if let Some(intake) = &self.intake
            && !self.seen.takes_nothing.load(Ordering::Acquire)
        {
            while let Some(value) = intake.take() {
                match value.downcast::<u64>() {
                    Ok(value) => self
                        .seen
                        .taken
                        .lock()
                        .unwrap_or_else(PoisonError::into_inner)
                        .push(*value),
                    Err(value) => intake.refuse_foreign(value),
                }
            }
        }
        if let Some(hold) = &self.hold {
            hold.set_pending(self.seen.pending.load(Ordering::Acquire));
        }
        if let (Some(hold), Some(watch)) = (&self.hold, &self.watch)
            && let LoadingPhase::Open { epoch } = watch.phase()
            && self.seen.ready.load(Ordering::Acquire)
        {
            hold.done(epoch);
            self.seen.said_done.store(epoch, Ordering::Release);
        }
    }
}

/// What a relay of the tests heard.
#[derive(Default)]
struct Heard {
    opened: AtomicU64,
    late: AtomicU32,
    late_held: Mutex<Vec<LoadingHeld>>,
    closed: AtomicU64,
}

/// A relay of the tests: what it hears, and the delay it gives.
struct Relay {
    heard: Arc<Heard>,
    late_after: NanoDuration,
}

impl LoadingRelay for Relay {
    fn opened(
        &mut self,
        epoch: u64,
        _kind: WindowKind,
        _registry: Option<&SettingsRegistry>,
    ) -> NanoDuration {
        self.heard.opened.store(epoch, Ordering::Release);
        self.late_after
    }

    fn late(&mut self, _epoch: u64, held: &[LoadingHeld]) {
        self.heard.late.fetch_add(1, Ordering::AcqRel);
        *self
            .heard
            .late_held
            .lock()
            .unwrap_or_else(PoisonError::into_inner) = held.to_vec();
    }

    fn late_after(&self) -> NanoDuration {
        self.late_after
    }

    fn closed(&mut self, epoch: u64, _kind: WindowKind, _lasted: NanoDuration) {
        self.heard.closed.store(epoch, Ordering::Release);
    }
}

/// Fixed (structure): a delay before a window is said late longer than any test.
const NEVER_LATE: NanoDuration = NanoDuration(u64::MAX / 2);

/// A host of `present`, every module asked on and installed, with the world of the test.
struct Bench {
    scheduler: Scheduler,
    host: ModuleHost,
}

impl Bench {
    fn of(present: &[&'static PresentModule]) -> Outcome<Self> {
        let scheduler = scheduler()?;
        let (host, _commands) = said_host(present, true, &scheduler)?;
        Ok(Self { scheduler, host })
    }

    /// Ends the test: the host stopped, the openers let go, the scheduler stopped; whether the
    /// board went with the host.
    fn end(self, ctx: &mut ServiceContext<'_>, seen: &[&Seen]) -> bool {
        let Self {
            mut host,
            scheduler,
        } = self;
        host.stop_all(ctx, ChangeCause::HostStop);
        for seen in seen {
            drop(seen.opener.take());
        }
        scheduler.stop();
        closed(host)
    }
}

/// Serves `host` until `done`: whether it came.
fn serve_until_seen(
    host: &mut ModuleHost,
    ctx: &mut ServiceContext<'_>,
    mut done: impl FnMut(&ModuleHost) -> bool,
) -> bool {
    until(|| {
        serve(host, ctx);
        done(host)
    })
}

/// Whether the window of `host` is closed.
fn closed_window(host: &ModuleHost) -> bool {
    matches!(host.board().loading_phase(), LoadingPhase::Closed { .. })
}

static CLOSE_A_SEEN: Seen = Seen::new();
static CLOSE_A: Loader = Loader {
    seen: &CLOSE_A_SEEN,
    part: Part {
        holds: true,
        ..NOTHING
    },
};
static P_CLOSE_A: PresentModule = present("load_close_a", &[], &CLOSE_A);
static CLOSE_B_SEEN: Seen = Seen::new();
static CLOSE_B: Loader = Loader {
    seen: &CLOSE_B_SEEN,
    part: Part {
        holds: true,
        ..NOTHING
    },
};
static P_CLOSE_B: PresentModule = present("load_close_b", &[], &CLOSE_B);

/// The first window opens once the modules of the start are installed, and closes once each
/// hold said it done: one hold done leaves it open (fault planted: a close at the first `done`).
#[test]
fn window_closes_when_every_hold_is_done() -> Outcome {
    let mut bench = Bench::of(&[&P_CLOSE_A, &P_CLOSE_B])?;
    let heard = Arc::new(Heard::default());
    bench.host.open_first_loading(Box::new(Relay {
        heard: Arc::clone(&heard),
        late_after: NEVER_LATE,
    }));
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(rest(&mut bench.host, &mut ctx));
    assert_eq!(
        bench.host.board().state_of("load_close_a"),
        Some(ModuleState::On)
    );
    assert_eq!(
        heard.opened.load(Ordering::Acquire),
        1,
        "the first window opened"
    );
    assert_eq!(
        bench.host.board().loading_phase(),
        LoadingPhase::Open { epoch: 1 }
    );
    let a = CLOSE_A_SEEN.opener.take()?;
    let b = CLOSE_B_SEEN.opener.take()?;
    CLOSE_A_SEEN.ready.store(true, Ordering::Release);
    a.request_service();
    assert!(rest(&mut bench.host, &mut ctx));
    assert_eq!(CLOSE_A_SEEN.said_done.load(Ordering::Acquire), 1);
    assert_eq!(
        bench.host.board().loading_phase(),
        LoadingPhase::Open { epoch: 1 },
        "one hold is not done"
    );
    CLOSE_B_SEEN.ready.store(true, Ordering::Release);
    b.request_service();
    assert!(serve_until_seen(&mut bench.host, &mut ctx, closed_window));
    assert_eq!(heard.closed.load(Ordering::Acquire), 1);
    drop((a, b));
    assert!(bench.end(&mut ctx, &[&CLOSE_A_SEEN, &CLOSE_B_SEEN]));
    Ok(())
}

static TIMER_SEEN: Seen = Seen::new();
static TIMER: Loader = Loader {
    seen: &TIMER_SEEN,
    part: Part {
        holds: true,
        ..NOTHING
    },
};
static P_TIMER: PresentModule = present("load_timer", &[], &TIMER);

/// Fixed (structure): the delay past which the window of the test is said late.
const LATE_AFTER: Duration = Duration::from_millis(5);

/// A window open past its delay is said late once, naming who holds it with the count it says it
/// waits for, and stays open until its hold says it done (faults planted: a close at
/// `engine.loading.warn_after_ms`; the count of `set_pending` not stored).
#[test]
fn window_never_closes_on_a_timer() -> Outcome {
    let mut bench = Bench::of(&[&P_TIMER])?;
    // What the module says it waits for, at its service: the late window names it with it.
    TIMER_SEEN.pending.store(2, Ordering::Release);
    let heard = Arc::new(Heard::default());
    bench.host.open_first_loading(Box::new(Relay {
        heard: Arc::clone(&heard),
        late_after: NanoDuration::from_duration(LATE_AFTER),
    }));
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(rest(&mut bench.host, &mut ctx));
    let opened = Instant::now();
    assert!(
        until(|| {
            serve(&mut bench.host, &mut ctx);
            heard.late.load(Ordering::Acquire) > 0
        }),
        "the window was never said late"
    );
    // Many times its delay: never closed, said late once.
    while opened.elapsed() < LATE_AFTER * 10 {
        serve(&mut bench.host, &mut ctx);
    }
    assert_eq!(heard.late.load(Ordering::Acquire), 1);
    assert_eq!(
        *heard
            .late_held
            .lock()
            .unwrap_or_else(PoisonError::into_inner),
        vec![LoadingHeld {
            module: ModuleName("load_timer"),
            pending: 2
        }]
    );
    assert_eq!(
        bench.host.board().loading_phase(),
        LoadingPhase::Open { epoch: 1 }
    );
    let opener = TIMER_SEEN.opener.take()?;
    TIMER_SEEN.ready.store(true, Ordering::Release);
    opener.request_service();
    assert!(serve_until_seen(&mut bench.host, &mut ctx, closed_window));
    drop(opener);
    assert!(bench.end(&mut ctx, &[&TIMER_SEEN]));
    Ok(())
}

static STOPPED_SEEN: Seen = Seen::new();
static STOPPED: Loader = Loader {
    seen: &STOPPED_SEEN,
    part: NOTHING,
};
static P_STOPPED: PresentModule = present("load_stopped", &[], &STOPPED);
static STAYS_SEEN: Seen = Seen::new();
static STAYS: Loader = Loader {
    seen: &STAYS_SEEN,
    part: Part {
        holds: true,
        ..NOTHING
    },
};
static P_STAYS: PresentModule = present("load_stays", &[], &STAYS);

/// A module switched off holds nothing, even when a value of its life still keeps its hold — a
/// thread of it that outlives its stop: the window closes without its `done` (fault planted: the
/// hold kept after the end of its life, and read without its life).
#[test]
fn hold_of_a_stopped_module_holds_nothing() -> Outcome {
    let mut bench = Bench::of(&[&P_STOPPED, &P_STAYS])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(rest(&mut bench.host, &mut ctx));
    let stays = STAYS_SEEN.opener.take()?;
    let stopped = STOPPED_SEEN.opener.take()?;
    let kept = stopped.loading_hold()?;
    let epoch = stays.open_loading("the test", WindowKind::LoadingScreen)?;
    STAYS_SEEN.ready.store(true, Ordering::Release);
    assert!(rest(&mut bench.host, &mut ctx));
    assert_eq!(STAYS_SEEN.said_done.load(Ordering::Acquire), epoch);
    assert_eq!(
        bench.host.board().loading_phase(),
        LoadingPhase::Open { epoch }
    );
    switch_and_serve(&mut bench.host, &mut ctx, "load_stopped", false)?;
    assert!(serve_until_seen(&mut bench.host, &mut ctx, closed_window));
    drop((kept, stopped, stays));
    assert!(bench.end(&mut ctx, &[&STOPPED_SEEN, &STAYS_SEEN]));
    Ok(())
}

/// Fixed (structure): the depot of the tests of a depot full.
const FULL_DEPOT: &str = "test.full_depot";

static FULL_POSTER_SEEN: Seen = Seen::new();
static FULL_POSTER: Loader = Loader {
    seen: &FULL_POSTER_SEEN,
    part: Part {
        posts: Some(FULL_DEPOT),
        ..NOTHING
    },
};
static P_FULL_POSTER: PresentModule = present("load_full_poster", &[], &FULL_POSTER);
static FULL_TAKER_SEEN: Seen = Seen::new();
static FULL_TAKER: Loader = Loader {
    seen: &FULL_TAKER_SEEN,
    part: Part {
        takes: Some(FULL_DEPOT),
        ..NOTHING
    },
};
static P_FULL_TAKER: PresentModule = present("load_full_taker", &[], &FULL_TAKER);

/// Fixed (structure): past this many posts, a depot that never fills fails its test.
const FILL_MOST: u64 = 1 << 20;

/// Posts values from `from` in `depot` until it gives one back: that value.
fn fill(depot: &LoadingDepot, from: u64) -> Outcome<(u64, Box<dyn Any + Send>)> {
    for value in from..from.saturating_add(FILL_MOST) {
        if let Err(full) = depot.post(Box::new(value)) {
            assert_eq!(full.code(), t3dd_module::codes::LOADING_DEPOT_FULL);
            return Ok((value, full.0));
        }
    }
    Err("the depot never filled".into())
}

/// A depot full gives the value back, never losing it, after as many values as its places
/// (fault planted: the value of a second try dropped and the post said done; the depot never
/// fills).
#[test]
fn depot_full_gives_the_value_back() -> Outcome {
    let mut bench = Bench::of(&[&P_FULL_POSTER, &P_FULL_TAKER])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(rest(&mut bench.host, &mut ctx));
    let poster = FULL_POSTER_SEEN.opener.take()?;
    let taker = FULL_TAKER_SEEN.opener.take()?;
    let depot = poster.loading_depot(FULL_DEPOT)?;
    assert!(depot.taken());
    let (value, back) = fill(&depot, 0)?;
    assert_eq!(
        back.downcast_ref::<u64>(),
        Some(&value),
        "the value given back"
    );
    assert_eq!(
        usize::try_from(value)?,
        usize::try_from(t3dd_module::depot::DEFAULT_LOADING_DEPOT_SLOTS)?,
        "as many places as the default"
    );
    assert_eq!(bench.host.board().loading_report().depots[0].waiting, value);
    drop((depot, poster, taker));
    assert!(bench.end(&mut ctx, &[&FULL_POSTER_SEEN, &FULL_TAKER_SEEN]));
    Ok(())
}

/// Fixed (structure): the depot of the test of the wake of a poster.
const ROOM_DEPOT: &str = "test.room_depot";

static ROOM_POSTER_SEEN: Seen = Seen::new();
static ROOM_POSTER: Loader = Loader {
    seen: &ROOM_POSTER_SEEN,
    part: Part {
        posts: Some(ROOM_DEPOT),
        ..NOTHING
    },
};
static P_ROOM_POSTER: PresentModule = present("load_room_poster", &[], &ROOM_POSTER);
static ROOM_TAKER_SEEN: Seen = Seen::new();
static ROOM_TAKER: Loader = Loader {
    seen: &ROOM_TAKER_SEEN,
    part: Part {
        takes: Some(ROOM_DEPOT),
        ..NOTHING
    },
};
static P_ROOM_TAKER: PresentModule = present("load_room_taker", &[], &ROOM_TAKER);

/// Fixed (structure): the value the poster keeps while the depot is full.
const KEPT_VALUE: u64 = 999_999;

/// A poster that kept a value, the depot full, is woken by the take that makes room, and nothing
/// else: its service posts the value (fault planted: the wake of the posters taken out; the wait
/// for the post ends at its deadline).
#[test]
fn full_depot_poster_is_woken_when_room_returns() -> Outcome {
    let mut bench = Bench::of(&[&P_ROOM_POSTER, &P_ROOM_TAKER])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(rest(&mut bench.host, &mut ctx));
    let poster = ROOM_POSTER_SEEN.opener.take()?;
    let taker = ROOM_TAKER_SEEN.opener.take()?;
    let depot = poster.loading_depot(ROOM_DEPOT)?;
    let intake = taker.loading_depot_intake(ROOM_DEPOT)?;
    let (_, back) = fill(&depot, 0)?;
    drop(back);
    // The module itself finds the box full and keeps its value.
    ROOM_POSTER_SEEN
        .to_post
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(KEPT_VALUE);
    poster.request_service();
    assert!(rest(&mut bench.host, &mut ctx));
    assert_eq!(
        ROOM_POSTER_SEEN.posted.load(Ordering::Acquire),
        0,
        "the box is full"
    );
    let served = ROOM_POSTER_SEEN.served();
    // One take makes room: the poster is woken, and posts.
    assert!(intake.take().is_some());
    assert!(
        serve_until_seen(&mut bench.host, &mut ctx, |_| {
            ROOM_POSTER_SEEN.posted.load(Ordering::Acquire) == 1
        }),
        "the poster was never woken"
    );
    assert!(ROOM_POSTER_SEEN.served() > served);
    let mut last = None;
    while let Some(value) = intake.take() {
        last = value.downcast::<u64>().ok().map(|value| *value);
    }
    assert_eq!(last, Some(KEPT_VALUE));
    drop((intake, depot, poster, taker));
    assert!(bench.end(&mut ctx, &[&ROOM_POSTER_SEEN, &ROOM_TAKER_SEEN]));
    Ok(())
}

/// Fixed (structure): the depot of the tests of the wake of a taker and of a foreign value.
const WAKE_DEPOT: &str = "test.wake_depot";

static WAKE_POSTER_SEEN: Seen = Seen::new();
static WAKE_POSTER: Loader = Loader {
    seen: &WAKE_POSTER_SEEN,
    part: Part {
        posts: Some(WAKE_DEPOT),
        ..NOTHING
    },
};
static P_WAKE_POSTER: PresentModule = present("load_wake_poster", &[], &WAKE_POSTER);
static WAKE_TAKER_SEEN: Seen = Seen::new();
static WAKE_TAKER: Loader = Loader {
    seen: &WAKE_TAKER_SEEN,
    part: Part {
        takes: Some(WAKE_DEPOT),
        takes_at_service: true,
        ..NOTHING
    },
};
static P_WAKE_TAKER: PresentModule = present("load_wake_taker", &[], &WAKE_TAKER);

/// A post asks the service of the taker: at rest, the post wakes the host, and the taker takes
/// the value at its service (fault planted: the post without the wake; the host stays at rest).
#[test]
fn depot_wakes_its_taker() -> Outcome {
    let mut bench = Bench::of(&[&P_WAKE_POSTER, &P_WAKE_TAKER])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(rest(&mut bench.host, &mut ctx));
    let poster = WAKE_POSTER_SEEN.opener.take()?;
    let depot = poster.loading_depot(WAKE_DEPOT)?;
    assert!(!bench.host.board().pending());
    depot
        .post(Box::new(7_u64))
        .map_err(|_| "the depot took the value")?;
    assert!(bench.host.board().pending(), "the post asks a lot");
    serve(&mut bench.host, &mut ctx);
    assert_eq!(WAKE_TAKER_SEEN.taken(), vec![7]);
    drop((depot, poster));
    drop(WAKE_TAKER_SEEN.opener.take());
    assert!(bench.end(&mut ctx, &[&WAKE_POSTER_SEEN, &WAKE_TAKER_SEEN]));
    Ok(())
}

static FOREIGN_POSTER_SEEN: Seen = Seen::new();
static FOREIGN_POSTER: Loader = Loader {
    seen: &FOREIGN_POSTER_SEEN,
    part: Part {
        posts: Some("test.foreign_depot"),
        ..NOTHING
    },
};
static P_FOREIGN_POSTER: PresentModule = present("load_foreign_poster", &[], &FOREIGN_POSTER);
static FOREIGN_TAKER_SEEN: Seen = Seen::new();
static FOREIGN_TAKER: Loader = Loader {
    seen: &FOREIGN_TAKER_SEEN,
    part: Part {
        takes: Some("test.foreign_depot"),
        takes_at_service: true,
        ..NOTHING
    },
};
static P_FOREIGN_TAKER: PresentModule = present("load_foreign_taker", &[], &FOREIGN_TAKER);

/// A value of a foreign type is refused by its taker and counted, the depot named in the
/// journal; the values around it pass (fault planted: the count taken out).
#[test]
fn foreign_payload_is_refused_and_counted() -> Outcome {
    let mut bench = Bench::of(&[&P_FOREIGN_POSTER, &P_FOREIGN_TAKER])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(rest(&mut bench.host, &mut ctx));
    let poster = FOREIGN_POSTER_SEEN.opener.take()?;
    let depot = poster.loading_depot("test.foreign_depot")?;
    depot.post(Box::new(1_u64)).map_err(|_| "the first value")?;
    depot
        .post(Box::new("a foreign value"))
        .map_err(|_| "the foreign value")?;
    depot
        .post(Box::new(2_u64))
        .map_err(|_| "the second value")?;
    assert!(rest(&mut bench.host, &mut ctx));
    assert_eq!(FOREIGN_TAKER_SEEN.taken(), vec![1, 2]);
    let report = bench.host.board().loading_report();
    assert_eq!(report.depots[0].foreign, 1);
    assert_eq!(report.depots[0].name, "test.foreign_depot");
    drop((depot, poster));
    drop(FOREIGN_TAKER_SEEN.opener.take());
    assert!(bench.end(&mut ctx, &[&FOREIGN_POSTER_SEEN, &FOREIGN_TAKER_SEEN]));
    Ok(())
}

static TWICE_SEEN: Seen = Seen::new();
static TWICE: Loader = Loader {
    seen: &TWICE_SEEN,
    part: Part {
        holds: true,
        ..NOTHING
    },
};
static P_TWICE: PresentModule = present("load_twice", &[], &TWICE);

/// One window at a time: a second opening while one is open is refused, and so is a second hold
/// of one life; once the window closed, the next opens with the next number.
#[test]
fn second_open_is_refused() -> Outcome {
    let mut bench = Bench::of(&[&P_TWICE])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(rest(&mut bench.host, &mut ctx));
    let opener = TWICE_SEEN.opener.take()?;
    let refused = opener
        .loading_hold()
        .err()
        .ok_or("a second hold is refused")?;
    assert_eq!(refused.code, t3dd_module::codes::LOADING_HOLD_TWICE);
    assert_eq!(opener.open_loading("the test", WindowKind::InPlay)?, 1);
    let refused = bench
        .host
        .board()
        .open_loading("again", WindowKind::LoadingScreen)
        .err()
        .ok_or("a second opening is refused")?;
    assert_eq!(
        refused.code,
        t3dd_module::codes::loading::LOADING_ALREADY_OPEN
    );
    TWICE_SEEN.ready.store(true, Ordering::Release);
    opener.request_service();
    assert!(serve_until_seen(&mut bench.host, &mut ctx, closed_window));
    assert_eq!(
        opener.open_loading("the next", WindowKind::LoadingScreen)?,
        2
    );
    assert!(serve_until_seen(&mut bench.host, &mut ctx, closed_window));
    drop(opener);
    assert!(bench.end(&mut ctx, &[&TWICE_SEEN]));
    Ok(())
}

/// Fixed (structure): the depot of the tests of the order of the `done`.
const ORDER_DEPOT: &str = "test.order_depot";

static ORDER_POSTER_SEEN: Seen = Seen::new();
static ORDER_POSTER: Loader = Loader {
    seen: &ORDER_POSTER_SEEN,
    part: Part {
        holds: true,
        posts: Some(ORDER_DEPOT),
        ..NOTHING
    },
};
static P_ORDER_POSTER: PresentModule = present("load_order_poster", &[], &ORDER_POSTER);
static ORDER_TAKER_SEEN: Seen = Seen::new();
static ORDER_TAKER: Loader = Loader {
    seen: &ORDER_TAKER_SEEN,
    part: Part {
        holds: true,
        takes: Some(ORDER_DEPOT),
        takes_at_service: true,
        ..NOTHING
    },
};
static P_ORDER_TAKER: PresentModule = present("load_order_taker", &[], &ORDER_TAKER);

/// A taker that says the window done before its poster does not count: the window stays open
/// until the taker says it again after its poster (fault planted: the order of the ranks not
/// read; the window closes at the poster's `done`).
#[test]
fn taker_done_before_its_posters_does_not_count() -> Outcome {
    let mut bench = Bench::of(&[&P_ORDER_POSTER, &P_ORDER_TAKER])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(rest(&mut bench.host, &mut ctx));
    let poster = ORDER_POSTER_SEEN.opener.take()?;
    let taker = ORDER_TAKER_SEEN.opener.take()?;
    let poster_watch = poster.loading_watch();
    let epoch = taker.open_loading("the test", WindowKind::LoadingScreen)?;
    ORDER_TAKER_SEEN.ready.store(true, Ordering::Release);
    assert!(rest(&mut bench.host, &mut ctx));
    assert_eq!(ORDER_TAKER_SEEN.said_done.load(Ordering::Acquire), epoch);
    // The taker said it before its poster, which says it now, by its service, without the
    // taker being served after.
    ORDER_TAKER_SEEN.ready.store(false, Ordering::Release);
    ORDER_POSTER_SEEN.ready.store(true, Ordering::Release);
    poster.request_service();
    assert!(rest(&mut bench.host, &mut ctx));
    assert_eq!(
        poster_watch.hold_done(ModuleName("load_order_poster")),
        Some(epoch)
    );
    assert_eq!(
        bench.host.board().loading_phase(),
        LoadingPhase::Open { epoch },
        "the taker said it before its poster"
    );
    // Asked again, it says it after its poster: the window closes.
    ORDER_TAKER_SEEN.ready.store(true, Ordering::Release);
    taker.request_service();
    assert!(serve_until_seen(&mut bench.host, &mut ctx, closed_window));
    drop((poster_watch, poster, taker));
    assert!(bench.end(&mut ctx, &[&ORDER_POSTER_SEEN, &ORDER_TAKER_SEEN]));
    Ok(())
}

/// Fixed (structure): the depot of the test of the wake of a taker at its poster's `done`.
const WOKEN_DEPOT: &str = "test.woken_depot";

static WOKEN_POSTER_SEEN: Seen = Seen::new();
static WOKEN_POSTER: Loader = Loader {
    seen: &WOKEN_POSTER_SEEN,
    part: Part {
        holds: true,
        posts: Some(WOKEN_DEPOT),
        ..NOTHING
    },
};
static P_WOKEN_POSTER: PresentModule = present("load_woken_poster", &[], &WOKEN_POSTER);
static WOKEN_TAKER_SEEN: Seen = Seen::new();
static WOKEN_TAKER: Loader = Loader {
    seen: &WOKEN_TAKER_SEEN,
    part: Part {
        holds: true,
        takes: Some(WOKEN_DEPOT),
        takes_at_service: true,
        ..NOTHING
    },
};
static P_WOKEN_TAKER: PresentModule = present("load_woken_taker", &[], &WOKEN_TAKER);

/// A taker that saw the depot before its poster said the window done, and has nothing else
/// asked, is woken when its poster says it, and the window closes (fault planted: the wakes of
/// the taker taken out; the wait for the close ends at its deadline).
#[test]
fn taker_is_woken_when_its_poster_says_done() -> Outcome {
    let mut bench = Bench::of(&[&P_WOKEN_POSTER, &P_WOKEN_TAKER])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(rest(&mut bench.host, &mut ctx));
    let poster = WOKEN_POSTER_SEEN.opener.take()?;
    let epoch = poster.open_loading("the test", WindowKind::LoadingScreen)?;
    WOKEN_TAKER_SEEN.ready.store(true, Ordering::Release);
    WOKEN_POSTER_SEEN
        .to_post
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .push(5);
    poster.request_service();
    assert!(rest(&mut bench.host, &mut ctx));
    assert_eq!(WOKEN_TAKER_SEEN.taken(), vec![5]);
    assert_eq!(WOKEN_TAKER_SEEN.said_done.load(Ordering::Acquire), epoch);
    assert_eq!(
        bench.host.board().loading_phase(),
        LoadingPhase::Open { epoch }
    );
    // The poster says it at its service: nothing else asks the taker.
    let served = WOKEN_TAKER_SEEN.served();
    WOKEN_POSTER_SEEN.ready.store(true, Ordering::Release);
    poster.request_service();
    assert!(
        serve_until_seen(&mut bench.host, &mut ctx, closed_window),
        "the taker was never woken"
    );
    assert!(WOKEN_TAKER_SEEN.served() > served);
    drop(poster);
    drop(WOKEN_TAKER_SEEN.opener.take());
    assert!(bench.end(&mut ctx, &[&WOKEN_POSTER_SEEN, &WOKEN_TAKER_SEEN]));
    Ok(())
}

static WATCHER_SEEN: Seen = Seen::new();
static WATCHER: Loader = Loader {
    seen: &WATCHER_SEEN,
    part: Part {
        watches: true,
        ..NOTHING
    },
};
static P_WATCHER: PresentModule = present("load_watcher", &[], &WATCHER);
static WATCHED_SEEN: Seen = Seen::new();
static WATCHED: Loader = Loader {
    seen: &WATCHED_SEEN,
    part: Part {
        holds: true,
        ..NOTHING
    },
};
static P_WATCHED: PresentModule = present("load_watched", &[], &WATCHED);

/// A module that watches the window, with nothing else to do, is served at its opening and at
/// its closing (fault planted: the wakes of the window taken out; it never sees the closing).
#[test]
fn watchers_are_woken_at_open_and_close() -> Outcome {
    let mut bench = Bench::of(&[&P_WATCHER, &P_WATCHED])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(rest(&mut bench.host, &mut ctx));
    let watched = WATCHED_SEEN.opener.take()?;
    let before = WATCHER_SEEN.served();
    let epoch = watched.open_loading("the test", WindowKind::LoadingScreen)?;
    assert!(rest(&mut bench.host, &mut ctx));
    assert_eq!(WATCHER_SEEN.served(), before + 1, "served at the opening");
    WATCHED_SEEN.ready.store(true, Ordering::Release);
    watched.request_service();
    assert!(rest(&mut bench.host, &mut ctx));
    assert_eq!(
        bench.host.board().loading_phase(),
        LoadingPhase::Closed { epoch }
    );
    assert_eq!(WATCHER_SEEN.served(), before + 2, "served at the closing");
    drop(watched);
    drop(WATCHER_SEEN.opener.take());
    assert!(bench.end(&mut ctx, &[&WATCHER_SEEN, &WATCHED_SEEN]));
    Ok(())
}

static STATUS_SEEN: Seen = Seen::new();
static STATUS: Loader = Loader {
    seen: &STATUS_SEEN,
    part: Part {
        holds: true,
        posts: Some("test.status_depot"),
        ..NOTHING
    },
};
static P_STATUS: PresentModule = present("load_status", &[], &STATUS);

/// What the status of the window says: the window, each module that holds it with the count it
/// waits for (`set_pending`), and each depot with its poster and its missing taker (fault
/// planted: the count of `set_pending` not stored).
#[test]
fn loading_status_names_who_holds() -> Outcome {
    let mut bench = Bench::of(&[&P_STATUS])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(rest(&mut bench.host, &mut ctx));
    let opener = STATUS_SEEN.opener.take()?;
    // The count its hold says it waits for, at its service: the bar of the loading.
    STATUS_SEEN.pending.store(3, Ordering::Release);
    let epoch = opener.open_loading("the test", WindowKind::InPlay)?;
    assert!(rest(&mut bench.host, &mut ctx));
    let report = bench.host.board().loading_report();
    assert_eq!(report.phase, LoadingPhase::Open { epoch });
    assert_eq!(report.kind, WindowKind::InPlay);
    assert_eq!(report.holds.len(), 1);
    assert_eq!(report.holds[0].module, ModuleName("load_status"));
    assert_eq!(report.holds[0].done, None);
    assert_eq!(report.holds[0].pending, 3, "the count set_pending said");
    assert_eq!(report.depots[0].posters, vec![ModuleName("load_status")]);
    assert_eq!(report.depots[0].taker, None);
    assert!(!report.depots[0].taken);
    let depot = opener.loading_depot("test.status_depot")?;
    assert!(!depot.taken());
    assert!(depot.post(Box::new(1_u64)).is_err(), "no taker: given back");
    let refused = opener
        .loading_depot("test.not_declared")
        .err()
        .ok_or("an undeclared depot is refused")?;
    assert_eq!(refused.code, t3dd_module::codes::LOADING_DEPOT_UNDECLARED);
    drop((depot, opener));
    assert!(bench.end(&mut ctx, &[&STATUS_SEEN]));
    Ok(())
}

static IDLE_SEEN: Seen = Seen::new();
static IDLE_POSTER: Loader = Loader {
    seen: &IDLE_SEEN,
    part: Part {
        holds: true,
        posts: Some("test.idle_depot"),
        ..NOTHING
    },
};
static P_IDLE_POSTER: PresentModule = present("load_idle_poster", &[], &IDLE_POSTER);
static IDLE_TAKER_SEEN: Seen = Seen::new();
static IDLE_TAKER: Loader = Loader {
    seen: &IDLE_TAKER_SEEN,
    part: Part {
        takes: Some("test.idle_depot"),
        ..NOTHING
    },
};
static P_IDLE_TAKER: PresentModule = present("load_idle_taker", &[], &IDLE_TAKER);

/// Fixed (structure): the images of the test of a window at rest.
const IDLE_IMAGES: usize = 64;

/// A window open that nothing moves costs nothing per image: no lot asked, nothing read out of
/// the service points; a `done`, a post, a take and the pass that reads the holds allocate
/// nothing (fault planted: a reading of the holds at each pass, which asks a lot).
#[test]
fn idle_window_costs_nothing_per_image() -> Outcome {
    let mut bench = Bench::of(&[&P_IDLE_POSTER, &P_IDLE_TAKER])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(rest(&mut bench.host, &mut ctx));
    let poster = IDLE_SEEN.opener.take()?;
    let taker = IDLE_TAKER_SEEN.opener.take()?;
    let epoch = poster.open_loading("the test", WindowKind::LoadingScreen)?;
    assert!(rest(&mut bench.host, &mut ctx));
    for _ in 0..IDLE_IMAGES {
        assert!(!bench.host.board().pending(), "a window at rest asks a lot");
        assert_eq!(serve(&mut bench.host, &mut ctx).served, 0);
    }
    let depot = poster.loading_depot("test.idle_depot")?;
    let intake = taker.loading_depot_intake("test.idle_depot")?;
    let hold = poster.loading_hold();
    assert!(hold.is_err(), "the module holds the window already");
    let value: Box<dyn Any + Send> = Box::new(3_u64);
    let mut posted = Ok(());
    let counted = allocation_counter::measure(|| {
        posted = depot.post(value).map_err(|_| ());
    });
    assert_eq!(counted.count_total, 0, "a post: {counted:?}");
    assert!(posted.is_ok());
    let mut taken = None;
    let counted = allocation_counter::measure(|| {
        taken = intake.take();
    });
    assert_eq!(counted.count_total, 0, "a take: {counted:?}");
    assert!(taken.is_some());
    // The module says the window done at its service: the pass that serves it, reads the holds
    // and closes the window allocates nothing.
    IDLE_SEEN.ready.store(true, Ordering::Release);
    poster.request_service();
    let counted = allocation_counter::measure(|| {
        serve(&mut bench.host, &mut ctx);
    });
    assert_eq!(
        counted.count_total, 0,
        "a pass that reads the holds: {counted:?}"
    );
    assert_eq!(
        bench.host.board().loading_phase(),
        LoadingPhase::Closed { epoch }
    );
    drop((taken, intake, depot, poster, taker));
    assert!(bench.end(&mut ctx, &[&IDLE_SEEN, &IDLE_TAKER_SEEN]));
    Ok(())
}

/// Fixed (structure): the depot of the tests of a taker started late or again.
const LIVE_DEPOT: &str = "test.live_depot";

static LIVE_POSTER_SEEN: Seen = Seen::new();
static LIVE_POSTER: Loader = Loader {
    seen: &LIVE_POSTER_SEEN,
    part: Part {
        posts: Some(LIVE_DEPOT),
        ..NOTHING
    },
};
static P_LIVE_POSTER: PresentModule = present("load_live_poster", &[], &LIVE_POSTER);
static LIVE_TAKER_SEEN: Seen = Seen::new();
static LIVE_TAKER: Loader = Loader {
    seen: &LIVE_TAKER_SEEN,
    part: Part {
        takes: Some(LIVE_DEPOT),
        takes_at_service: true,
        ..NOTHING
    },
};
static P_LIVE_TAKER: PresentModule = present("load_live_taker", &[], &LIVE_TAKER);

/// The values a poster keeps living: three shapes.
const LIVE_SHAPES: [u64; 3] = [11, 12, 13];

/// Sorted.
fn sorted(mut values: Vec<u64>) -> Vec<u64> {
    values.sort_unstable();
    values
}

/// A host whose poster keeps `LIVE_SHAPES` living, and whose taker is off.
fn live_bench(ctx: &mut ServiceContext<'_>) -> Outcome<Bench> {
    let mut bench = Bench::of(&[&P_LIVE_POSTER, &P_LIVE_TAKER])?;
    LIVE_POSTER_SEEN
        .live
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .extend(LIVE_SHAPES);
    assert!(rest(&mut bench.host, ctx));
    switch_and_serve(&mut bench.host, ctx, "load_live_taker", false)?;
    drop(LIVE_TAKER_SEEN.opener.take());
    Ok(bench)
}

/// A taker switched on after its poster made its shapes receives every one the poster keeps
/// living: its start changes the life the poster reads, and wakes the poster, which posts them
/// again (fault planted: the life of the taker unchanged at its start; nothing is posted).
#[test]
fn late_taker_receives_every_live_shape() -> Outcome {
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let mut bench = live_bench(&mut ctx)?;
    switch_and_serve(&mut bench.host, &mut ctx, "load_live_taker", true)?;
    assert!(
        serve_until_seen(&mut bench.host, &mut ctx, |_| {
            LIVE_TAKER_SEEN.taken().len() == LIVE_SHAPES.len()
        }),
        "the late taker never received the shapes"
    );
    assert_eq!(sorted(LIVE_TAKER_SEEN.taken()), LIVE_SHAPES.to_vec());
    drop(LIVE_TAKER_SEEN.opener.take());
    assert!(bench.end(&mut ctx, &[&LIVE_POSTER_SEEN, &LIVE_TAKER_SEEN]));
    Ok(())
}

static AGAIN_POSTER_SEEN: Seen = Seen::new();
static AGAIN_POSTER: Loader = Loader {
    seen: &AGAIN_POSTER_SEEN,
    part: Part {
        posts: Some("test.again_depot"),
        ..NOTHING
    },
};
static P_AGAIN_POSTER: PresentModule = present("load_again_poster", &[], &AGAIN_POSTER);
static AGAIN_TAKER_SEEN: Seen = Seen::new();
static AGAIN_TAKER: Loader = Loader {
    seen: &AGAIN_TAKER_SEEN,
    part: Part {
        takes: Some("test.again_depot"),
        takes_at_service: true,
        ..NOTHING
    },
};
static P_AGAIN_TAKER: PresentModule = present("load_again_taker", &[], &AGAIN_TAKER);

/// A taker started again receives every live shape again, and none of the values posted for its
/// earlier life (fault planted: the values of the earlier life kept at its end, at the next start
/// and at the take; the value of the earlier life comes to the next).
#[test]
fn restarted_taker_receives_them_again() -> Outcome {
    let mut bench = Bench::of(&[&P_AGAIN_POSTER, &P_AGAIN_TAKER])?;
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    AGAIN_POSTER_SEEN
        .live
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .extend(LIVE_SHAPES);
    assert!(rest(&mut bench.host, &mut ctx));
    assert!(serve_until_seen(&mut bench.host, &mut ctx, |_| {
        AGAIN_TAKER_SEEN.taken().len() == LIVE_SHAPES.len()
    }));
    let poster = AGAIN_POSTER_SEEN.opener.take()?;
    let depot = poster.loading_depot("test.again_depot")?;
    let first = depot.taker_life();
    // A value posted for the life that ends, and left in the depot: never handed to the next.
    AGAIN_TAKER_SEEN
        .takes_nothing
        .store(true, Ordering::Release);
    depot
        .post(Box::new(99_u64))
        .map_err(|_| "the stale value")?;
    assert!(rest(&mut bench.host, &mut ctx));
    assert_eq!(bench.host.board().loading_report().depots[0].waiting, 1);
    drop(AGAIN_TAKER_SEEN.opener.take());
    switch_and_serve(&mut bench.host, &mut ctx, "load_again_taker", false)?;
    assert_eq!(depot.taker_life(), 0);
    AGAIN_TAKER_SEEN
        .takes_nothing
        .store(false, Ordering::Release);
    switch_and_serve(&mut bench.host, &mut ctx, "load_again_taker", true)?;
    assert_ne!(depot.taker_life(), first);
    assert!(serve_until_seen(&mut bench.host, &mut ctx, |_| {
        AGAIN_TAKER_SEEN.taken().len() >= LIVE_SHAPES.len()
    }));
    assert!(rest(&mut bench.host, &mut ctx));
    assert_eq!(sorted(AGAIN_TAKER_SEEN.taken()), LIVE_SHAPES.to_vec());
    drop((depot, poster));
    drop(AGAIN_TAKER_SEEN.opener.take());
    assert!(bench.end(&mut ctx, &[&AGAIN_POSTER_SEEN, &AGAIN_TAKER_SEEN]));
    Ok(())
}

static BLOCKED_SEEN: Seen = Seen::new();
static BLOCKED: Loader = Loader {
    seen: &BLOCKED_SEEN,
    part: Part {
        holds: true,
        blocks_first: true,
        ..NOTHING
    },
};
static P_BLOCKED: PresentModule = present("load_blocked", &[], &BLOCKED);

/// A module asked on that waits blocked — a device missing — keeps the first window shut: it
/// opens once the module runs, held by it, and closes when it says it done (fault planted: the
/// first window opened once no module prepares nor waits for its installation; it opens, and
/// closes, before the module runs).
#[test]
fn first_window_waits_for_a_blocked_module() -> Outcome {
    let mut bench = Bench::of(&[&P_BLOCKED])?;
    let heard = Arc::new(Heard::default());
    bench.host.open_first_loading(Box::new(Relay {
        heard: Arc::clone(&heard),
        late_after: NEVER_LATE,
    }));
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(rest(&mut bench.host, &mut ctx));
    assert!(matches!(
        bench.host.board().state_of("load_blocked"),
        Some(ModuleState::Blocked { .. })
    ));
    assert_eq!(
        bench.host.board().loading_phase(),
        LoadingPhase::Closed { epoch: 0 },
        "the first window waits for the module blocked"
    );
    assert_eq!(heard.opened.load(Ordering::Acquire), 0);
    // What it missed comes: prepared again, it runs and holds the first window.
    BLOCKED_SEEN.opener.take()?.request_service();
    assert!(serve_until_seen(&mut bench.host, &mut ctx, |host| {
        host.board().loading_phase() == LoadingPhase::Open { epoch: 1 }
    }));
    assert!(rest(&mut bench.host, &mut ctx));
    assert_eq!(
        bench.host.board().loading_phase(),
        LoadingPhase::Open { epoch: 1 },
        "held by the module that runs now"
    );
    let opener = BLOCKED_SEEN.opener.take()?;
    BLOCKED_SEEN.ready.store(true, Ordering::Release);
    opener.request_service();
    assert!(serve_until_seen(&mut bench.host, &mut ctx, closed_window));
    assert_eq!(heard.closed.load(Ordering::Acquire), 1);
    drop(opener);
    assert!(bench.end(&mut ctx, &[&BLOCKED_SEEN]));
    Ok(())
}

static SELF_LOOP: Loader = Loader {
    seen: &SELF_LOOP_SEEN,
    part: Part {
        posts: Some("test.self_loop"),
        takes: Some("test.self_loop"),
        ..NOTHING
    },
};
static SELF_LOOP_SEEN: Seen = Seen::new();
static P_SELF_LOOP: PresentModule = present("load_self_loop", &[], &SELF_LOOP);
static LOOP_A_SEEN: Seen = Seen::new();
static LOOP_A: Loader = Loader {
    seen: &LOOP_A_SEEN,
    part: Part {
        posts: Some("test.loop_one"),
        takes: Some("test.loop_two"),
        ..NOTHING
    },
};
static P_LOOP_A: PresentModule = present("load_loop_a", &[], &LOOP_A);
static LOOP_B_SEEN: Seen = Seen::new();
static LOOP_B: Loader = Loader {
    seen: &LOOP_B_SEEN,
    part: Part {
        posts: Some("test.loop_two"),
        takes: Some("test.loop_one"),
        ..NOTHING
    },
};
static P_LOOP_B: PresentModule = present("load_loop_b", &[], &LOOP_B);
static LOOP_C_SEEN: Seen = Seen::new();
static LOOP_C: Loader = Loader {
    seen: &LOOP_C_SEEN,
    part: Part {
        posts: Some("test.loop_one"),
        ..NOTHING
    },
};
static P_LOOP_C: PresentModule = present("load_loop_c", &[], &LOOP_C);

/// The code a host of `present` is refused with, if any.
fn refused(present: &[&'static PresentModule], values: ModuleHostValues) -> Option<String> {
    ModuleHost::declare(
        present,
        DIRECTORY,
        values,
        t3dd_base::MonotonicClock::start(),
    )
    .err()
    .map(|error| error.code.as_str().to_owned())
}

/// Depots of loading that close a loop are refused at the launch, the modules named: a module
/// that posts in the depot it takes from, or two modules each posting in the depot the other
/// takes from; a poster that takes nothing closes none (fault planted: the loops not looked at;
/// the host is born, and its window would never close).
#[test]
fn depots_that_close_a_loop_are_refused() {
    let code = Some(t3dd_module::codes::LOADING_DEPOT_LOOP.as_str().to_owned());
    assert_eq!(refused(&[&P_SELF_LOOP], values()), code);
    assert_eq!(refused(&[&P_LOOP_A, &P_LOOP_B], values()), code);
    assert_eq!(refused(&[&P_LOOP_A, &P_LOOP_C], values()), None);
}

static LATE_SEEN: Seen = Seen::new();
static LATE: Loader = Loader {
    seen: &LATE_SEEN,
    part: Part {
        holds: true,
        ..NOTHING
    },
};
static P_LATE: PresentModule = present("load_late", &[], &LATE);

/// A relay of the tests that only keeps how many modules the window said late named, allocating
/// nothing.
struct CountsLate {
    late: Arc<AtomicU32>,
}

impl LoadingRelay for CountsLate {
    fn opened(
        &mut self,
        _epoch: u64,
        _kind: WindowKind,
        _registry: Option<&SettingsRegistry>,
    ) -> NanoDuration {
        NanoDuration::from_duration(LATE_AFTER)
    }

    fn late(&mut self, _epoch: u64, held: &[LoadingHeld]) {
        self.late.store(
            u32::try_from(held.len()).unwrap_or(u32::MAX),
            Ordering::Release,
        );
    }

    fn late_after(&self) -> NanoDuration {
        NanoDuration::from_duration(LATE_AFTER)
    }

    fn closed(&mut self, _epoch: u64, _kind: WindowKind, _lasted: NanoDuration) {}
}

/// The pass that says a window late allocates nothing: its lists are reserved at the birth of
/// the host for every module (fault planted: the lists made in the pass).
#[test]
fn a_late_window_is_said_without_allocation() -> Outcome {
    let mut bench = Bench::of(&[&P_LATE])?;
    let late = Arc::new(AtomicU32::new(0));
    bench.host.open_first_loading(Box::new(CountsLate {
        late: Arc::clone(&late),
    }));
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(rest(&mut bench.host, &mut ctx));
    let mut counted = None;
    assert!(until(|| {
        let measured = allocation_counter::measure(|| {
            serve(&mut bench.host, &mut ctx);
        });
        if late.load(Ordering::Acquire) > 0 {
            counted = Some(measured.count_total);
            true
        } else {
            false
        }
    }));
    assert_eq!(
        counted,
        Some(0),
        "the pass that said the window late allocated"
    );
    drop(LATE_SEEN.opener.take());
    assert!(bench.end(&mut ctx, &[&LATE_SEEN]));
    Ok(())
}

static MANY_TAKER_SEEN: Seen = Seen::new();
static MANY_TAKER: Loader = Loader {
    seen: &MANY_TAKER_SEEN,
    part: Part {
        holds: true,
        takes: Some("test.many_one"),
        more_takes: &["test.many_two", "test.many_three"],
        ..NOTHING
    },
};
static P_MANY_TAKER: PresentModule = present("load_many_taker", &[], &MANY_TAKER);
static MANY_POSTER_SEEN: Seen = Seen::new();
static MANY_POSTER: Loader = Loader {
    seen: &MANY_POSTER_SEEN,
    part: Part {
        holds: true,
        posts: Some("test.many_one"),
        more_posts: &["test.many_two", "test.many_three"],
        ..NOTHING
    },
};
static P_MANY_POSTER: PresentModule = present("load_many_poster", &[], &MANY_POSTER);

/// A taker of three depots that said the window done before its poster is named once when the
/// window is said late, and the pass that says it allocates nothing: its lists never pass the
/// modules present (fault planted: the taker listed once per depot, past the room reserved).
#[test]
fn a_taker_of_three_depots_is_said_late_once_without_allocation() -> Outcome {
    let mut bench = Bench::of(&[&P_MANY_TAKER, &P_MANY_POSTER])?;
    let late = Arc::new(AtomicU32::new(0));
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    assert!(rest(&mut bench.host, &mut ctx));
    // The taker says the window done; its poster does not.
    MANY_TAKER_SEEN.ready.store(true, Ordering::Release);
    bench.host.open_first_loading(Box::new(CountsLate {
        late: Arc::clone(&late),
    }));
    let mut counted = None;
    assert!(until(|| {
        let measured = allocation_counter::measure(|| {
            serve(&mut bench.host, &mut ctx);
        });
        if late.load(Ordering::Acquire) > 0 {
            counted = Some(measured.count_total);
            true
        } else {
            false
        }
    }));
    assert_eq!(
        counted,
        Some(0),
        "the pass that said the window late allocated"
    );
    assert_eq!(
        late.load(Ordering::Acquire),
        2,
        "the taker once, and its poster"
    );
    drop(MANY_TAKER_SEEN.opener.take());
    drop(MANY_POSTER_SEEN.opener.take());
    assert!(bench.end(&mut ctx, &[&MANY_TAKER_SEEN, &MANY_POSTER_SEEN]));
    Ok(())
}

static STAYS_BLOCKED_SEEN: Seen = Seen::new();
static STAYS_BLOCKED: Loader = Loader {
    seen: &STAYS_BLOCKED_SEEN,
    part: Part {
        holds: true,
        blocks_first: true,
        ..NOTHING
    },
};
static P_STAYS_BLOCKED: PresentModule = present("load_stays_blocked", &[], &STAYS_BLOCKED);

/// A module asked on that stays blocked keeps the first window shut; past the delay of the relay,
/// the journal names it once, with its code (fault planted: the delay armed at the opening only;
/// nothing is said).
#[test]
fn a_module_that_keeps_the_first_window_shut_is_said_once() -> Outcome {
    let mut bench = Bench::of(&[&P_STAYS_BLOCKED])?;
    let after = t3dd_journal::newest_sequence();
    let heard = Arc::new(Heard::default());
    bench.host.open_first_loading(Box::new(Relay {
        heard: Arc::clone(&heard),
        late_after: NanoDuration::from_duration(LATE_AFTER),
    }));
    let mut world = world()?;
    let mut ctx = ServiceContext {
        track: TrackId::MAIN,
        world: &mut world,
        output: None,
    };
    let began = Instant::now();
    while began.elapsed() < LATE_AFTER * 10 {
        serve(&mut bench.host, &mut ctx);
    }
    assert_eq!(
        bench.host.board().loading_phase(),
        LoadingPhase::Closed { epoch: 0 }
    );
    let text = format!(
        "the first window of loading waits for the module load_stays_blocked, asked on and not running yet ({})",
        t3dd_module::codes::loading::LOADING_FIRST_WAITS.as_str()
    );
    assert_eq!(journal_lines_after(after, &text)?, 1);
    drop(STAYS_BLOCKED_SEEN.opener.take());
    assert!(bench.end(&mut ctx, &[&STAYS_BLOCKED_SEEN]));
    Ok(())
}
