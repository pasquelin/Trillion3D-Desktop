//! The window of preparation and its helpers (docs/design/ordonnanceur.md amendment 72, lot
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
use std::sync::{Arc, Mutex, PoisonError};
use std::time::Duration;

use l4_common::{one_level, until, within};
use t3dd_alloc::MemoryPressure;
use t3dd_base::test_support::Lift;
use t3dd_command::{JobPriority, JobStep};
use t3dd_tasks::{
    Band, CoreOccupancy, Count, HelperSet, InPlayMode, JobTraits, Scheduler, SchedulerConfig,
    SteppedJob, SteppedJobState, TaskContext, TaskError, ThreadKind, WindowKind,
};
use t3dd_topology::ThreadClass;

/// Fixed (format): what the name of the thread of a helper of preparation begins with.
const HELPER: &str = "t3dd-preparation-";

/// A job of one step that notes the thread it ran on, and lasts `lasts`.
struct Noted {
    threads: Arc<Mutex<Vec<String>>>,
    ran: Arc<AtomicU64>,
    lasts: Duration,
}

impl SteppedJob for Noted {
    fn step(&mut self, _ctx: &TaskContext<'_>) -> JobStep {
        let name = std::thread::current().name().unwrap_or("").to_owned();
        self.threads
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .push(name);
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
        self.threads
            .lock()
            .unwrap_or_else(PoisonError::into_inner)
            .clone()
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

/// The helpers listed of `set`.
fn helpers_of(scheduler: &Scheduler, set: HelperSet) -> Vec<t3dd_tasks::ThreadRecord> {
    scheduler
        .thread_list()
        .into_iter()
        .filter(|record| record.kind == ThreadKind::Preparation(set))
        .collect()
}

/// In a window, the helpers take the steps of preparation; an indivisible step not marked, never:
/// it waits for the worker of service, held by the test (`helpers_take_only_preparation_steps_in_a_window`).
#[test]
fn helpers_take_only_preparation_steps_in_a_window() {
    within(|| {
        let scheduler = started(1, 1, 4)?;
        let spawner = scheduler.job_spawner();
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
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
#[test]
fn helpers_never_take_a_frame_node_nor_a_blocking_step() {
    within(|| {
        let scheduler = started(1, 1, 4)?;
        let spawner = scheduler.job_spawner();
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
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
        std::thread::sleep(Duration::from_millis(50));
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
#[test]
fn helpers_are_listed_and_not_counted_as_dedicated_threads() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(1, 1);
        config.max_dedicated_threads = 0;
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        // `P − s`: three helpers on four cores with one worker of service.
        assert!(until(|| helpers_of(&scheduler, HelperSet::LoadingScreen)
            .len()
            == 3));
        let listed = helpers_of(&scheduler, HelperSet::LoadingScreen);
        assert!(listed.iter().all(|record| record.name.starts_with(HELPER)));
        assert!(
            listed
                .iter()
                .all(|record| record.occupancy == CoreOccupancy::Sleeping)
        );
        assert!(listed.iter().all(|record| record.participant.is_some()));
        window.close();
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The helpers sleep out of a window: a step of preparation posted after the close goes to the
/// workers of service (`helpers_sleep_outside_windows`).
#[test]
fn helpers_sleep_outside_windows() {
    within(|| {
        let scheduler = started(1, 1, 4)?;
        let spawner = scheduler.job_spawner();
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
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
#[test]
fn a_playing_track_turns_the_window_to_play_off_by_default() {
    within(|| {
        assert_eq!(
            SchedulerConfig::default().preparation.in_play_mode,
            InPlayMode::Off,
            "no platform is measured yet"
        );
        let scheduler = started(1, 1, 4)?;
        let window = scheduler.open_preparation_window(WindowKind::LoadingScreen);
        assert_eq!(scheduler.preparation_width(), 4);
        window.set_tracks_playing(true);
        assert_eq!(scheduler.preparation_width(), 1, "the rule of play, `off`");
        let spawner = scheduler.job_spawner();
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
#[test]
fn free_threads_takes_only_free_threads_at_the_lowest() {
    within(|| {
        let mut config = SchedulerConfig::for_tests(2, 1);
        config.preparation.in_play_mode = InPlayMode::FreeThreads;
        let scheduler = Scheduler::start(&config, &one_level(6))?;
        let window = scheduler.open_preparation_window(WindowKind::InPlay);
        // `P − (f + s + occ)`: 6 − 3.
        assert_eq!(scheduler.preparation_width(), 1 + 3);
        assert!(until(
            || helpers_of(&scheduler, HelperSet::InPlay).len() == 3
        ));
        let in_play = helpers_of(&scheduler, HelperSet::InPlay);
        assert!(
            in_play
                .iter()
                .all(|record| record.occupancy == CoreOccupancy::Yielding)
        );
        assert!(
            in_play
                .iter()
                .all(|record| record.requested == ThreadClass::Idle),
            "{in_play:?}"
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
