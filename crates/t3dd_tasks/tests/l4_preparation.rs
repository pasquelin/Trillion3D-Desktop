//! The window of preparation and its helpers (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`, lot
//! `taches-pret-de-preparation`): while a window is open, the steps of the jobs declared
//! « preparation » are taken by the helpers of preparation besides the workers of service, every
//! hardware thread at the screen of loading; the helpers take nothing else, never a node nor a
//! blocking step; they are listed, not counted as dedicated threads, and sleep out of the window;
//! a track that plays turns the window to the rule of play, `off` by default; the bound of memory
//! holds every creation; the width publishes `min(s + H, M)`.

mod bound;
mod held;
mod l4_common;
mod poll;

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use l4_common::{one_level, until, within};
use t3dd_alloc::MemoryPressure;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::test_support::Lift;
use t3dd_command::{JobPriority, JobStep};
use t3dd_tasks::{
    Band, CoreOccupancy, Count, HelperSet, InPlayMode, JobSpawner, JobTraits, PreparationWindow,
    Scheduler, SchedulerConfig, SteppedJob, SteppedJobState, TaskContext, TaskError, ThreadKind,
    ThreadRecord, WindowKind,
};
use t3dd_topology::ThreadClass;

/// Fixed (format): what the name of the thread of a helper of preparation begins with.
const HELPER: &str = "t3dd-prep-";

/// A job of one step that notes the thread it ran on, and lasts `lasts`.
struct Noted {
    threads: Arc<Mutex<Vec<String>>>,
    ran: Arc<AtomicU64>,
    lasts: Duration,
}

impl SteppedJob for Noted {
    fn step(&mut self, _ctx: &TaskContext<'_>) -> JobStep {
        let name = std::thread::current().name().unwrap_or("").to_owned();
        self.threads.locked().push(name);
        let began = std::time::Instant::now();
        while began.elapsed() < self.lasts {
            core::hint::spin_loop();
        }
        self.ran.fetch_add(1, Ordering::AcqRel);
        JobStep::Done
    }
}

/// What a test reads of its jobs: the threads they ran on, the steps run.
struct Notes {
    threads: Arc<Mutex<Vec<String>>>,
    ran: Arc<AtomicU64>,
}

impl Notes {
    fn new() -> Self {
        Self {
            threads: Arc::new(Mutex::new(Vec::new())),
            ran: Arc::new(AtomicU64::new(0)),
        }
    }

    fn job(&self, lasts: Duration) -> Box<dyn SteppedJob> {
        Box::new(Noted {
            threads: Arc::clone(&self.threads),
            ran: Arc::clone(&self.ran),
            lasts,
        })
    }

    fn threads(&self) -> Vec<String> {
        self.threads.locked().clone()
    }

    fn ran(&self) -> u64 {
        self.ran.load(Ordering::Acquire)
    }
}

/// Posts a task of `band` that holds its worker until `release`, and waits until it runs.
fn hold(
    scheduler: &Scheduler,
    band: Band,
    release: &Arc<AtomicBool>,
) -> Result<t3dd_tasks::TaskHandle, TaskError> {
    held::hold_with(
        scheduler,
        band,
        t3dd_tasks::TaskTraits::default(),
        release,
        |done| until(done),
    )
}

/// The traits of a step of preparation: indivisible, not blocking, marked.
fn preparation() -> JobTraits {
    JobTraits {
        priority: JobPriority::Normal,
        blocking: false,
        indivisible: true,
        preparation: true,
    }
}

/// A scheduler of `frame` workers of frame and `service` of service on a machine of `cores`.
fn started(frame: u32, service: u32, cores: u16) -> Result<Scheduler, TaskError> {
    Scheduler::start(
        &SchedulerConfig::for_tests(frame, service),
        &one_level(cores),
    )
}

/// A scheduler of one worker of frame and one of service on a machine of four cores, its
/// spawner of jobs, and a window of the screen of loading open on it.
fn preparing() -> Result<(Scheduler, JobSpawner, PreparationWindow), TaskError> {
    let scheduler = started(1, 1, 4)?;
    let spawner = scheduler.job_spawner();
    let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
    Ok((scheduler, spawner, window))
}

/// The helpers listed of `set`.
fn helpers_of(scheduler: &Scheduler, set: HelperSet) -> Vec<ThreadRecord> {
    scheduler
        .thread_list()
        .into_iter()
        .filter(|record| record.kind == ThreadKind::Preparation(set))
        .collect()
}

/// Whether `count` helpers of `set` are listed, every one of them passing `each`.
fn helpers_are(
    scheduler: &Scheduler,
    set: HelperSet,
    count: usize,
    each: impl Fn(&ThreadRecord) -> bool,
) -> bool {
    let listed = helpers_of(scheduler, set);
    listed.len() == count && listed.iter().all(each)
}

/// Waits until [`helpers_are`] holds; whether it came within the bound of a wait.
fn helpers_become(
    scheduler: &Scheduler,
    set: HelperSet,
    count: usize,
    each: impl Fn(&ThreadRecord) -> bool,
) -> bool {
    until(|| helpers_are(scheduler, set, count, &each))
}

/// Waits until `count` helpers of `set` are listed; whether they came within the bound of a wait.
fn helpers_listed(scheduler: &Scheduler, set: HelperSet, count: usize) -> bool {
    helpers_become(scheduler, set, count, |_| true)
}

/// What [`helpers_are`] asks of every helper: the class `class` requested.
fn asked(class: ThreadClass) -> impl Fn(&ThreadRecord) -> bool {
    move |record| record.requested == class
}

/// In a window, the helpers take the steps of preparation; an indivisible step not marked, never:
/// it waits for the worker of service, held by the test (`helpers_take_only_preparation_steps_in_a_window`).
/// Fault planted: a helper that took the shelf of the indivisible steps would run the step not
/// marked while the worker of service is held.
#[test]
fn helpers_take_only_preparation_steps_in_a_window() {
    within(|| {
        let (scheduler, spawner, window) = preparing()?;
        let release = Arc::new(AtomicBool::new(false));
        let released = Lift::releasing(&release);
        let busy = hold(&scheduler, Band::Service, &release)?;
        let marked = Notes::new();
        for _ in 0..4 {
            spawner.spawn_job(marked.job(Duration::ZERO), preparation())?;
        }
        let plain = Notes::new();
        let plain_handle = spawner.spawn_job(
            plain.job(Duration::ZERO),
            JobTraits {
                preparation: false,
                ..preparation()
            },
        )?;
        assert!(until(|| marked.ran() == 4));
        assert!(
            marked.threads().iter().all(|name| name.starts_with(HELPER)),
            "a step of preparation ran outside the helpers while the service was held: {:?}",
            marked.threads()
        );
        assert_eq!(
            plain.ran(),
            0,
            "a helper took an indivisible step not marked"
        );
        drop(released);
        assert!(until(|| scheduler.is_finished(busy)));
        assert!(until(
            || spawner.job_state(plain_handle) == SteppedJobState::Finished
        ));
        assert!(plain.threads().iter().all(|name| !name.starts_with(HELPER)));
        window.close();
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A blocking step marked « preparation » is no step of preparation: the helpers never take it,
/// nor a task of a frame (`helpers_never_take_a_frame_node_nor_a_blocking_step`).
/// Fault planted: a helper that searched as a worker of service would take the task of a frame or
/// the blocking step.
#[test]
fn helpers_never_take_a_frame_node_nor_a_blocking_step() {
    within(|| {
        let (scheduler, spawner, window) = preparing()?;
        let release = Arc::new(AtomicBool::new(false));
        let released = Lift::releasing(&release);
        let busy = hold(&scheduler, Band::Service, &release)?;
        let blocking = Notes::new();
        let handle = spawner.spawn_job(
            blocking.job(Duration::ZERO),
            JobTraits {
                blocking: true,
                ..preparation()
            },
        )?;
        // A task of a frame and a step of preparation posted after it: once the step ran on a
        // helper, the helpers have looked at the shelves — a state, never a duration.
        static FRAME_THREAD: Mutex<String> = Mutex::new(String::new());
        fn on_frame(_ctx: &TaskContext<'_>, _payload: t3dd_tasks::TaskPayload) {
            *FRAME_THREAD.locked() = std::thread::current().name().unwrap_or("").to_owned();
        }
        static ON_FRAME: t3dd_tasks::TaskKind = t3dd_tasks::TaskKind {
            name: "test.on_frame",
            run: on_frame,
        };
        scheduler.spawn_fixed(&ON_FRAME, t3dd_tasks::TaskPayload::default(), Band::Frame)?;
        let marked = Notes::new();
        spawner.spawn_job(marked.job(Duration::ZERO), preparation())?;
        assert!(until(
            || marked.ran() == 1 && !FRAME_THREAD.locked().is_empty()
        ));
        assert!(marked.threads().iter().all(|name| name.starts_with(HELPER)));
        assert!(
            !FRAME_THREAD.locked().starts_with(HELPER),
            "a helper took a task of a frame"
        );
        assert_eq!(blocking.ran(), 0, "a helper took a blocking step");
        drop(released);
        assert!(until(|| scheduler.is_finished(busy)));
        assert!(until(
            || spawner.job_state(handle) == SteppedJobState::Finished
        ));
        assert!(
            blocking
                .threads()
                .iter()
                .all(|name| !name.starts_with(HELPER))
        );
        window.close();
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The helpers are listed, of the kind `preparation`, and the bound of the dedicated threads does
/// not count them: with `task.max_dedicated_threads` at zero, they are born
/// (`helpers_are_not_counted_as_dedicated_threads`, `helpers_are_listed_in_the_thread_list`).
/// Fault planted: helpers enlisted as dedicated threads would be refused at
/// `task.max_dedicated_threads = 0`, none born.
#[test]
fn helpers_are_listed_and_not_counted_as_dedicated_threads() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(1, 1);
        config.max_dedicated_threads = 0;
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        // `P − s`: three helpers on four cores with one worker of service.
        assert!(helpers_listed(&scheduler, HelperSet::LoadingScreen, 3));
        assert!(
            helpers_are(&scheduler, HelperSet::LoadingScreen, 3, |record| {
                record.name.starts_with(HELPER)
                    && record.occupancy == CoreOccupancy::Sleeping
                    && record.participant.is_some()
            }),
            "{:?}",
            helpers_of(&scheduler, HelperSet::LoadingScreen)
        );
        window.close();
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The helpers sleep out of a window: a step of preparation posted after the close goes to the
/// workers of service (`helpers_sleep_outside_windows`).
/// Fault planted: a helper that took steps out of its rule would run them after the close.
#[test]
fn helpers_sleep_outside_windows() {
    within(|| {
        let (scheduler, spawner, window) = preparing()?;
        window.close();
        let notes = Notes::new();
        for _ in 0..8 {
            spawner.spawn_job(notes.job(Duration::ZERO), preparation())?;
        }
        assert!(until(|| notes.ran() == 8));
        assert!(
            notes.threads().iter().all(|name| !name.starts_with(HELPER)),
            "a helper took a step out of a window: {:?}",
            notes.threads()
        );
        assert_eq!(
            scheduler.preparation_width(),
            1,
            "`s` alone out of a window"
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The window closes with its last value: a second opening keeps it open, its close closes it
/// (`last_window_value_closes_the_window`).
/// Fault planted: a close of any value that closed the window would give the width of the service
/// with a value still held.
#[test]
fn last_window_value_closes_the_window() {
    within(|| {
        let scheduler = started(1, 1, 4)?;
        let first = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        let second = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        assert_eq!(scheduler.preparation_width(), 4, "`s + H`: 1 + 3");
        first.close();
        assert_eq!(
            scheduler.preparation_width(),
            4,
            "a value left keeps it open"
        );
        drop(second);
        assert_eq!(scheduler.preparation_width(), 1, "the last value closed it");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A track that plays turns a window of the screen of loading to the rule of play, `off` by
/// default on a platform not measured: the set of the screen of loading sleeps
/// (`playing_track_turns_a_loading_screen_window_to_in_play`,
/// `loading_set_sleeps_while_a_track_plays`, `in_play_mode_is_off_on_an_unmeasured_platform`).
/// Fault planted: a set that followed the kind of the window, not its rule, would keep the helpers
/// of the screen of loading while a track plays.
#[test]
fn a_playing_track_turns_the_window_to_play_off_by_default() {
    within(|| {
        assert_eq!(
            SchedulerConfig::default().preparation.in_play_mode,
            InPlayMode::Off,
            "no platform is measured yet"
        );
        let (scheduler, spawner, window) = preparing()?;
        assert_eq!(scheduler.preparation_width(), 4);
        window.set_tracks_playing(true);
        assert_eq!(scheduler.preparation_width(), 1, "the rule of play, `off`");
        let notes = Notes::new();
        for _ in 0..8 {
            spawner.spawn_job(notes.job(Duration::ZERO), preparation())?;
        }
        assert!(until(|| notes.ran() == 8));
        assert!(notes.threads().iter().all(|name| !name.starts_with(HELPER)));
        assert!(helpers_of(&scheduler, HelperSet::InPlay).is_empty());
        window.set_tracks_playing(false);
        assert_eq!(scheduler.preparation_width(), 4);
        window.close();
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// In play, `free_threads` takes only the hardware threads no worker holds; the helpers of play
/// yield, at the lowest class, in a set of their own — a thread never raises its priority
/// (`free_threads_takes_no_thread_carrying_a_worker`, `in_play_helpers_take_the_lowest_class`,
/// `a_helper_never_raises_its_priority`).
/// Fault planted: `free_threads` counting every hardware thread would give six helpers, on the
/// threads of the workers.
#[test]
fn free_threads_takes_only_free_threads_at_the_lowest() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(2, 1);
        config.preparation.in_play_mode = InPlayMode::FreeThreads;
        let scheduler = Scheduler::start(&config, &one_level(6))?;
        let window = scheduler.open_preparation_window(WindowKind::InPlay);
        // `P − (f + s + occ)`: 6 − 3.
        assert_eq!(scheduler.preparation_width(), 1 + 3);
        assert!(helpers_listed(&scheduler, HelperSet::InPlay, 3));
        assert!(
            helpers_are(&scheduler, HelperSet::InPlay, 3, |record| {
                record.occupancy == CoreOccupancy::Yielding && record.requested == ThreadClass::Idle
            }),
            "{:?}",
            helpers_of(&scheduler, HelperSet::InPlay)
        );
        // The screen of loading has its own set: none of its threads is one of play.
        assert!(helpers_of(&scheduler, HelperSet::LoadingScreen).is_empty());
        window.close();
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// In `guarded_all`, without a report of the conductor, no helper takes a step
/// (`no_image_report_keeps_in_play_at_zero`).
/// Fault planted: a guard that started at its ceiling would let the helpers take steps before any
/// report.
#[test]
fn no_image_report_keeps_in_play_at_zero() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(1, 1);
        config.preparation.in_play_mode = InPlayMode::GuardedAll;
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let window = scheduler.open_preparation_window(WindowKind::InPlay);
        assert_eq!(scheduler.preparation_width(), 1, "the guard starts at zero");
        let notes = Notes::new();
        let spawner = scheduler.job_spawner();
        for _ in 0..8 {
            spawner.spawn_job(notes.job(Duration::ZERO), preparation())?;
        }
        assert!(until(|| notes.ran() == 8));
        assert!(notes.threads().iter().all(|name| !name.starts_with(HELPER)));
        window.close();
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The bound of memory holds below the workers of service: one creation at `critical`, and every
/// creation starts only within the margin — never two at once here, whoever takes them
/// (`preparation_width_takes_the_memory_bound_below_service`,
/// `creation_starts_only_within_the_memory_margin`, `helpers_stop_under_critical_pressure`).
/// Fault planted: a bound read by the helpers alone would let the worker of service and a helper
/// run two creations at once.
#[test]
fn the_memory_bound_holds_every_taker() {
    within(|| {
        let scheduler = started(1, 2, 6)?;
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        let gib = 1_u64 << 30;
        window.set_memory(MemoryPressure::Critical, 64 * gib, 0);
        assert_eq!(scheduler.preparation_width(), 1, "`M` below `s`");
        let running = Arc::new(AtomicU64::new(0));
        let most = Arc::new(AtomicU64::new(0));
        struct Counted {
            running: Arc<AtomicU64>,
            most: Arc<AtomicU64>,
            done: Arc<AtomicU64>,
        }
        impl SteppedJob for Counted {
            fn step(&mut self, _ctx: &TaskContext<'_>) -> JobStep {
                let now = self.running.fetch_add(1, Ordering::AcqRel) + 1;
                self.most.fetch_max(now, Ordering::AcqRel);
                std::thread::sleep(Duration::from_millis(2));
                self.running.fetch_sub(1, Ordering::AcqRel);
                self.done.fetch_add(1, Ordering::AcqRel);
                JobStep::Done
            }
        }
        let done = Arc::new(AtomicU64::new(0));
        let spawner = scheduler.job_spawner();
        for _ in 0..16 {
            spawner.spawn_job(
                Box::new(Counted {
                    running: Arc::clone(&running),
                    most: Arc::clone(&most),
                    done: Arc::clone(&done),
                }),
                preparation(),
            )?;
        }
        assert!(until(|| done.load(Ordering::Acquire) == 16));
        assert_eq!(most.load(Ordering::Acquire), 1, "two creations ran at once");
        // The pressure back to normal on a margin of four creations: four at most.
        window.set_memory(MemoryPressure::Normal, 16 * gib, 0);
        assert_eq!(scheduler.preparation_width(), 4);
        window.close();
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A frame worker never takes a step of preparation, window open or not
/// (`frame_workers_never_take_indivisible_steps_in_a_window`).
/// Fault planted: a frame worker that took the shelf of preparation between two runs would run a
/// step.
#[test]
fn frame_workers_never_take_indivisible_steps_in_a_window() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(3, 1);
        config.preparation.helpers = Count::Set(0);
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        let notes = Notes::new();
        let spawner = scheduler.job_spawner();
        for _ in 0..16 {
            spawner.spawn_job(notes.job(Duration::ZERO), preparation())?;
        }
        assert!(until(|| notes.ran() == 16));
        assert!(
            notes.threads().iter().all(|name| !name.contains("-frame-")),
            "{:?}",
            notes.threads()
        );
        window.close();
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A class of the screen of loading above that of the workers of service is refused, never
/// brought back (`helper_class_is_never_above_service`).
/// Fault planted: a class above the service brought back to it would start the scheduler.
#[test]
fn helper_class_is_never_above_service() {
    let mut config = SchedulerConfig::for_tests(1, 1);
    config.service_class = Some(ThreadClass::Idle);
    config.preparation.helper_class = Some(ThreadClass::Economy);
    assert!(matches!(
        Scheduler::start(&config, &one_level(4)),
        Err(TaskError::SettingNotAChoice { .. })
    ));
}

/// A job of preparation whose fall panics, once its step ended: the job ends in fault, the helper
/// that played it goes on, and the stop finds every helper gone (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 1). Fault
/// planted before it: the fall outside any catch — the helper died with its place held, the job
/// never ended, and the stop waited for it forever.
#[test]
fn a_panic_in_a_helper_is_taken_up_and_the_stop_ends() {
    struct FallsPanicking;
    impl SteppedJob for FallsPanicking {
        fn step(&mut self, _ctx: &TaskContext<'_>) -> JobStep {
            JobStep::Done
        }
    }
    impl Drop for FallsPanicking {
        fn drop(&mut self) {
            if std::thread::current()
                .name()
                .is_some_and(|name| name.starts_with(HELPER))
            {
                panic!("the fall of a job of the test panics");
            }
        }
    }
    within(|| {
        let (scheduler, spawner, window) = preparing()?;
        let release = Arc::new(AtomicBool::new(false));
        let released = Lift::releasing(&release);
        let busy = hold(&scheduler, Band::Service, &release)?;
        let handle = spawner.spawn_job(Box::new(FallsPanicking), preparation())?;
        assert!(until(|| matches!(
            spawner.job_state(handle),
            SteppedJobState::Finished | SteppedJobState::Failed { .. }
        )));
        // A helper still takes the steps of preparation.
        let notes = Notes::new();
        for _ in 0..4 {
            spawner.spawn_job(notes.job(Duration::ZERO), preparation())?;
        }
        assert!(until(|| notes.ran() == 4));
        assert!(notes.threads().iter().all(|name| name.starts_with(HELPER)));
        drop(released);
        assert!(until(|| scheduler.is_finished(busy)));
        window.close();
        // The worker of service at rest is not waited for: it alone may still be in place.
        let report = scheduler.stop_here();
        assert!(report.workers_left <= 1, "{report:?}");
        assert!(
            scheduler
                .thread_list()
                .iter()
                .all(|record| !matches!(record.kind, ThreadKind::Preparation(_)))
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A step of preparation a person waits for goes to the waited workers while no helper may take
/// it under the rule in force — in play at `off` — (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 2). Fault planted before
/// it: any open window sent it to the shelf of preparation, the waited workers lost.
#[test]
fn a_waited_step_keeps_its_waited_workers_while_no_helper_takes_it() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(1, 1);
        // A class of service below the waited class: a waited worker is born beside it.
        config.service_class = Some(ThreadClass::Economy);
        config.waited_workers = 1;
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let spawner = scheduler.job_spawner();
        let waited = JobTraits {
            priority: JobPriority::Interactive,
            ..preparation()
        };
        let window = scheduler.open_preparation_window(WindowKind::InPlay);
        // The worker of service held: only the waited worker takes the step, if it goes its way.
        let release = Arc::new(AtomicBool::new(false));
        let released = Lift::releasing(&release);
        let busy = hold(&scheduler, Band::Service, &release)?;
        let notes = Notes::new();
        spawner.spawn_job(notes.job(Duration::ZERO), waited)?;
        assert!(until(|| notes.ran() == 1));
        drop(released);
        assert!(until(|| scheduler.is_finished(busy)));
        assert!(
            notes.threads().iter().all(|name| name.contains("-waited-")),
            "{:?}",
            notes.threads()
        );
        window.close();
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Rounds of the waited step beside free helpers: one taken by a helper fails the test.
const WAITED_ROUNDS: u64 = 12;
/// The time the waited worker is given to fall back asleep between two rounds.
const SETTLE: Duration = Duration::from_millis(20);
/// Steps of no person posted just before each waited step, for the helpers to look at.
const UNWAITED_PER_ROUND: u64 = 6;

/// While helpers may take them (`H > 0`), the steps a person waits for go to the waited worker
/// when it is free, the helpers free beside it: the helpers add width, they take nothing from it,
/// and a step a person waits for never runs at the lowest priority while a waited worker can
/// take it (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 2, round 5 point 1). Its wait before its start is dated
/// (`waited_start_delay_ns_max`, round 5 point 7). Fault planted before it: the helpers took the
/// shelf of the waited steps first, and a woken helper raced the waited worker for it; the token
/// of that shelf was not dated.
#[test]
fn a_waited_step_goes_to_its_waited_worker_beside_the_helpers() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(1, 1);
        config.service_class = Some(ThreadClass::Economy);
        config.waited_workers = 1;
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let spawner = scheduler.job_spawner();
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        // The helpers born and free, every one of them asleep beside the waited worker.
        assert!(helpers_listed(&scheduler, HelperSet::LoadingScreen, 3));
        let release = Arc::new(AtomicBool::new(false));
        let released = Lift::releasing(&release);
        let busy = hold(&scheduler, Band::Service, &release)?;
        let notes = Notes::new();
        let unwaited = Notes::new();
        for round in 1..=WAITED_ROUNDS {
            // Steps of no person first: the helpers wake and look, free, as the waited step comes.
            for _ in 0..UNWAITED_PER_ROUND {
                spawner.spawn_job(unwaited.job(Duration::ZERO), preparation())?;
            }
            spawner.spawn_job(
                notes.job(Duration::ZERO),
                JobTraits {
                    priority: JobPriority::Interactive,
                    ..preparation()
                },
            )?;
            assert!(until(|| notes.ran() == round), "the waited step waited");
            // The waited worker back to its sleep: the next step goes through its wake, the
            // instant a helper awake could race it for the step.
            std::thread::sleep(SETTLE);
        }
        assert!(
            notes.threads().iter().all(|name| name.contains("-waited-")),
            "{:?}",
            notes.threads()
        );
        assert!(
            scheduler.status().jobs.waited_start_delay_ns_max > 0,
            "the waited steps of preparation were not dated"
        );
        assert!(until(
            || unwaited.ran() == WAITED_ROUNDS * UNWAITED_PER_ROUND
        ));
        drop(released);
        assert!(until(|| scheduler.is_finished(busy)));
        window.close();
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Openings and applications at once never make two helpers in one place (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4).
/// Fault planted before it: a place read free, then taken without an exchange.
#[test]
fn births_at_once_never_share_a_place() {
    within(|| {
        let config = SchedulerConfig::for_tests(1, 1);
        let topology = one_level(8);
        let scheduler = Arc::new(Scheduler::start(&config, &topology)?);
        for _ in 0..20 {
            let applying = {
                let scheduler = Arc::clone(&scheduler);
                let topology = topology.clone();
                std::thread::spawn(move || {
                    let mut config = SchedulerConfig::for_tests(1, 1);
                    config.preparation.helpers = Count::Set(7);
                    scheduler.apply(&config, &topology).map(drop)
                })
            };
            let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
            applying
                .join()
                .unwrap_or_else(|_| panic!("the application panicked"))?;
            let listed = helpers_of(&scheduler, HelperSet::LoadingScreen);
            let mut places: Vec<_> = listed.iter().map(|record| record.participant).collect();
            let all = places.len();
            places.sort_unstable_by_key(|place| place.map(|place| place.0));
            places.dedup();
            assert_eq!(places.len(), all, "two helpers in one place: {listed:?}");
            window.close();
        }
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A class of the screen of loading changed during a window: the set is born again at its new
/// class, though its old helpers held the places (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 7). Fault planted before
/// it: the new set, its places held, was never born.
#[test]
fn a_class_changed_in_a_window_makes_the_set_again() {
    within(|| {
        let config = SchedulerConfig::for_tests(1, 1);
        let topology = one_level(4);
        let scheduler = Scheduler::start(&config, &topology)?;
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        assert!(helpers_listed(&scheduler, HelperSet::LoadingScreen, 3));
        let mut lower = config;
        lower.preparation.helper_class = Some(ThreadClass::Idle);
        scheduler.apply(&lower, &topology)?;
        assert!(helpers_become(
            &scheduler,
            HelperSet::LoadingScreen,
            3,
            asked(ThreadClass::Idle)
        ));
        window.close();
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A class of preparation or of play above the class of the workers of service resolved — none
/// written: the rule of the host — is refused (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 10).
/// Fault planted: the classes judged only against a class of service written, none written here,
/// every class taken.
#[test]
fn preparation_classes_are_judged_against_the_service_resolved() {
    for (helper, in_play) in [
        (Some(ThreadClass::Critical), None),
        (None, Some(ThreadClass::Critical)),
    ] {
        let mut config = SchedulerConfig::for_tests(1, 1);
        config.service_class = None;
        config.preparation.helper_class = helper;
        config.preparation.in_play_class = in_play;
        assert!(
            matches!(
                Scheduler::start(&config, &one_level(4)),
                Err(TaskError::SettingNotAChoice { .. })
            ),
            "{helper:?} {in_play:?}"
        );
    }
}

/// The last close forgets the tracks that played: the next window takes the rule of the screen
/// of loading (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 11).
/// Fault planted: the tracks kept from window to window, the next one starting in the rule of play.
#[test]
fn the_last_close_forgets_the_tracks() {
    within(|| {
        let (scheduler, _, window) = preparing()?;
        window.set_tracks_playing(true);
        assert_eq!(scheduler.preparation_width(), 1);
        window.close();
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        assert!(until(|| scheduler.preparation_width() == 4));
        window.close();
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A step of preparation that asks, from a helper, to attach its thread is refused: a helper never
/// waits nor is attached, as a worker (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`). Fault planted before it: the helper was not
/// marked, and the attach was taken.
#[test]
fn a_helper_refuses_an_attach_from_its_step() {
    struct Attaches {
        scheduler: Arc<Scheduler>,
        refused: Arc<AtomicU64>,
    }
    impl SteppedJob for Attaches {
        fn step(&mut self, _ctx: &TaskContext<'_>) -> JobStep {
            if self
                .scheduler
                .attach_current_thread(
                    t3dd_tasks::AttachedRole::Participant("test.helper"),
                    CoreOccupancy::Sleeping,
                )
                .is_err()
            {
                self.refused.fetch_add(1, Ordering::AcqRel);
            }
            JobStep::Done
        }
    }
    within(|| {
        let (scheduler, spawner, window) = preparing()?;
        let scheduler = Arc::new(scheduler);
        let release = Arc::new(AtomicBool::new(false));
        let released = Lift::releasing(&release);
        let busy = hold(&scheduler, Band::Service, &release)?;
        let refused = Arc::new(AtomicU64::new(0));
        let handle = spawner.spawn_job(
            Box::new(Attaches {
                scheduler: Arc::clone(&scheduler),
                refused: Arc::clone(&refused),
            }),
            preparation(),
        )?;
        assert!(until(
            || spawner.job_state(handle) == SteppedJobState::Finished
        ));
        assert_eq!(refused.load(Ordering::Acquire), 1, "the attach was taken");
        drop(released);
        assert!(until(|| scheduler.is_finished(busy)));
        window.close();
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// A class of the screen of loading raised is never posed on a living helper: the set is born
/// again, its new helpers at the new class, the old ones gone (`a_helper_never_raises_its_priority`,
/// `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 4 (a)). Fault planted: a helper that posed the new class on itself would keep
/// its place and its record, the set never born again.
///
/// The old helpers leave at their own class: never the lowest here, which a loaded machine may
/// keep off the cores longer than the bound of a wait (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`) — what the test reads is the
/// set born again, not how long the system starves its lowest class.
#[test]
fn a_helper_never_raises_its_priority() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(1, 1);
        config.service_class = Some(ThreadClass::Standard);
        config.preparation.helper_class = Some(ThreadClass::Economy);
        let topology = one_level(4);
        let scheduler = Scheduler::start(&config, &topology)?;
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        assert!(helpers_become(
            &scheduler,
            HelperSet::LoadingScreen,
            3,
            asked(ThreadClass::Economy)
        ));
        config.preparation.helper_class = Some(ThreadClass::Standard);
        scheduler.apply(&config, &topology)?;
        assert!(helpers_become(
            &scheduler,
            HelperSet::LoadingScreen,
            3,
            asked(ThreadClass::Standard)
        ));
        window.close();
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// Under the pressure `critical`, the helpers take nothing: every step of preparation goes to the
/// worker of service, one at a time (`helpers_stop_under_critical_pressure`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md` point 6
/// (c)). Fault planted: `H` kept at `critical`, the helpers would take the steps while the worker
/// of service is held.
#[test]
fn helpers_stop_under_critical_pressure() {
    within(|| {
        let (scheduler, spawner, window) = preparing()?;
        assert!(helpers_listed(&scheduler, HelperSet::LoadingScreen, 3));
        window.set_memory(MemoryPressure::Critical, 64 << 30, 0);
        assert_eq!(scheduler.preparation_width(), 1, "`H` at zero, `M` at one");
        let release = Arc::new(AtomicBool::new(false));
        let released = Lift::releasing(&release);
        let busy = hold(&scheduler, Band::Service, &release)?;
        let notes = Notes::new();
        for _ in 0..4 {
            spawner.spawn_job(notes.job(Duration::ZERO), preparation())?;
        }
        drop(released);
        assert!(until(|| scheduler.is_finished(busy)));
        assert!(until(|| notes.ran() == 4));
        assert!(
            notes.threads().iter().all(|name| !name.starts_with(HELPER)),
            "a helper took a step under `critical`: {:?}",
            notes.threads()
        );
        window.close();
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}
