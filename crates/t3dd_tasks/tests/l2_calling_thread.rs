//! What the calling thread is to the image (docs/design/ordonnanceur.md §3.10, §3.11): a frame
//! worker reads as one whatever it runs, a thread attached as the conductor reads as the
//! conductor while that attachment lives, a task of the bands of the image run elsewhere reads
//! as such by the band its place runs, a task of service the conductor plays as its player
//! reads as another thread, and every other thread reads as another thread, which holds no
//! image. Every test waits for a fact, within a bound of time, or fails.

mod l2_common;
mod poll;

use std::sync::{Mutex, mpsc};

use l2_common::{LIMIT, one_level, quiet_config, until, within};
use t3dd_base::NanoDuration;
use t3dd_tasks::{
    AttachedRole, Band, CallingThread, Choice, CoreOccupancy, Count, DedicatedRole, DedicatedSpec,
    Scheduler, TaskContext, TaskError, TaskKind, TaskPayload, TaskTraits, calling_thread,
    on_conductor_thread,
};

/// The time a turn of `pump` may take.
const PUMP_BUDGET: NanoDuration = NanoDuration(1_000_000);

/// What the bound tasks of a test read, by the band their payload names.
static BOUND_READINGS: Mutex<Vec<(u64, CallingThread)>> = Mutex::new(Vec::new());

fn read_bound(_ctx: &TaskContext<'_>, payload: TaskPayload) {
    let reading = calling_thread();
    if let Ok(mut readings) = BOUND_READINGS.lock() {
        readings.push((payload.0[0], reading));
    }
}

static READ_BOUND: TaskKind = TaskKind {
    name: "test.read_bound",
    run: read_bound,
};

/// What the tasks the conductor's player plays read, by the band their payload names, with
/// whether they read the conductor's thread: a list of their own, so that a test beside it never
/// mixes its readings in.
static PLAYED_READINGS: Mutex<Vec<(u64, CallingThread, bool)>> = Mutex::new(Vec::new());

fn read_played(_ctx: &TaskContext<'_>, payload: TaskPayload) {
    let reading = calling_thread();
    let on_conductor = on_conductor_thread();
    if let Ok(mut readings) = PLAYED_READINGS.lock() {
        readings.push((payload.0[0], reading, on_conductor));
    }
}

static READ_PLAYED: TaskKind = TaskKind {
    name: "test.read_played",
    run: read_played,
};

/// The band a bound task names in its payload.
fn payload_of(band: Band) -> TaskPayload {
    TaskPayload([u64::try_from(band.index()).unwrap_or(u64::MAX), 0, 0, 0])
}

/// What a boxed task of `band`, posted from outside, read where it ran.
fn read_in_task(scheduler: &Scheduler, band: Band) -> Result<CallingThread, TaskError> {
    let (sender, receiver) = mpsc::channel();
    scheduler.spawn_boxed(
        band,
        TaskTraits::default(),
        Box::new(move |_ctx| {
            let _ = sender.send(calling_thread());
        }),
    )?;
    Ok(received(&receiver))
}

/// What `receiver` gives, within the bound of the test; nothing received fails the test.
fn received(receiver: &mpsc::Receiver<CallingThread>) -> CallingThread {
    let mut reading = None;
    until(|| {
        reading = receiver.try_recv().ok();
        reading.is_some()
    });
    reading.unwrap_or_else(|| panic!("nothing received within {LIMIT:?}"))
}

#[test]
fn a_frame_worker_reads_as_a_frame_worker() {
    within(|| {
        let mut config = quiet_config();
        config.frame_workers = Count::Set(1);
        config.service_helps_frame = Choice::Off;
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let reading = read_in_task(&scheduler, Band::Frame)?;
        assert_eq!(reading, CallingThread::FrameWorker);
        assert!(reading.holds_an_image());
        assert_eq!(reading.name(), "a frame worker");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn the_conductor_reads_as_the_conductor() {
    within(|| {
        let scheduler = Scheduler::start(&quiet_config(), &one_level(4))?;
        let conductor =
            scheduler.attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)?;
        assert_eq!(calling_thread(), CallingThread::Conductor);
        assert!(calling_thread().holds_an_image());
        assert!(on_conductor_thread());
        let participant = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
        assert_eq!(
            calling_thread(),
            CallingThread::Conductor,
            "a second attachment hides the conductor"
        );
        drop(conductor);
        assert_eq!(
            calling_thread(),
            CallingThread::Other,
            "a participant alone reads as the conductor"
        );
        assert!(
            !on_conductor_thread(),
            "a participant alone reads as the conductor's thread"
        );
        drop(participant);
        assert_eq!(calling_thread(), CallingThread::Other);
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn a_frame_task_elsewhere_reads_as_a_frame_task() {
    within(|| {
        let mut config = quiet_config();
        config.frame_workers = Count::Set(0);
        config.service_workers = Count::Set(1);
        config.service_helps_frame = Choice::On;
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        // The worker of service runs what is posted from outside.
        let frame = read_in_task(&scheduler, Band::Frame)?;
        assert_eq!(
            frame,
            CallingThread::FrameTask,
            "a frame task on the service"
        );
        assert!(frame.holds_an_image());
        let deferred = read_in_task(&scheduler, Band::Deferred)?;
        assert_eq!(
            deferred,
            CallingThread::Other,
            "a deferred task on the service"
        );
        // An attached participant runs the tasks bound to it, at its pump.
        let mut me = scheduler
            .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)?;
        let to = me.id().ok_or(TaskError::Stopping)?;
        for band in [Band::Frame, Band::Service] {
            scheduler.spawn_fixed_to(to, &READ_BOUND, payload_of(band), band)?;
        }
        let mut readings = Vec::new();
        let came = until(|| {
            assert!(me.pump(PUMP_BUDGET).is_ok(), "the pump was refused");
            if let Ok(mut taken) = BOUND_READINGS.lock() {
                readings.append(&mut taken);
            }
            readings.len() >= 2
        });
        assert!(came, "the bound tasks did not run");
        readings.sort_by_key(|(band, _)| *band);
        assert_eq!(
            readings,
            [
                (payload_of(Band::Frame).0[0], CallingThread::FrameTask),
                (payload_of(Band::Service).0[0], CallingThread::Other),
            ]
        );
        assert_eq!(calling_thread(), CallingThread::Other, "between two tasks");
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

/// The conductor's thread that plays, as its player, a task of service while the service has no
/// worker reads as a worker of service does, `Other`, which holds no image, so that a wait or a
/// submission is granted to it as to a worker of service; a task of the image it plays still
/// reads as the conductor (`frame.md` amendment 34). Its player takes the place kept for it, out
/// of the count of `task.attached_participants_max`, even when that count is zero.
#[test]
fn a_task_of_service_the_conductor_plays_reads_as_service() {
    within(|| {
        let mut config = quiet_config();
        config.frame_workers = Count::Set(0);
        config.service_workers = Count::Set(0);
        config.attached_participants_max = 0;
        let scheduler = Scheduler::start(&config, &one_level(4))?;
        let _conductor =
            scheduler.attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping)?;
        assert!(
            matches!(
                scheduler.attach_current_thread(
                    AttachedRole::Participant("test"),
                    CoreOccupancy::Sleeping
                ),
                Err(TaskError::TooManyThreads { .. })
            ),
            "no place of attached thread at task.attached_participants_max = 0"
        );
        let mut player =
            scheduler.attach_conductor_player("test-player", CoreOccupancy::Sleeping)?;
        let to = player.id().ok_or(TaskError::Stopping)?;
        for band in [Band::Frame, Band::Service, Band::Deferred] {
            scheduler.spawn_fixed_to(to, &READ_PLAYED, payload_of(band), band)?;
        }
        let mut readings = Vec::new();
        let came = until(|| {
            assert!(player.pump(PUMP_BUDGET).is_ok(), "the pump was refused");
            if let Ok(mut taken) = PLAYED_READINGS.lock() {
                readings.append(&mut taken);
            }
            readings.len() >= 3
        });
        assert!(came, "the bound tasks did not run");
        readings.sort_by_key(|(band, _, _)| *band);
        // Whatever it plays, the thread reads as the conductor's to a blocking wait.
        let mut expected = [
            (payload_of(Band::Frame).0[0], CallingThread::Conductor, true),
            (payload_of(Band::Service).0[0], CallingThread::Other, true),
            (payload_of(Band::Deferred).0[0], CallingThread::Other, true),
        ];
        expected.sort_by_key(|(band, _, _)| *band);
        assert_eq!(readings, expected);
        assert_eq!(
            calling_thread(),
            CallingThread::Conductor,
            "between two tasks"
        );
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}

#[test]
fn other_threads_read_as_other() {
    within(|| {
        let scheduler = Scheduler::start(&quiet_config(), &one_level(4))?;
        let mut readings = Vec::new();
        // The thread of the test, not attached.
        readings.push(("the test", calling_thread()));
        assert!(
            !on_conductor_thread(),
            "the thread of the test is no conductor"
        );
        // A dedicated thread.
        let (sender, receiver) = mpsc::channel();
        let dedicated = scheduler.spawn_dedicated(
            DedicatedSpec {
                name: "t3dd-test-dedicated",
                role: DedicatedRole::Service,
                class: None,
                stack_bytes: None,
                occupancy: CoreOccupancy::Sleeping,
            },
            Box::new(move |_ctx| {
                let _ = sender.send(calling_thread());
            }),
        )?;
        readings.push(("a dedicated thread", received(&receiver)));
        assert!(until(|| dedicated.is_finished()));
        // A thread of the standard library.
        let on_plain = std::thread::spawn(calling_thread)
            .join()
            .unwrap_or_else(|payload| std::panic::resume_unwind(payload));
        readings.push(("a plain thread", on_plain));
        // The main thread attached, outside a task.
        let main = scheduler.attach_current_thread(AttachedRole::Main, CoreOccupancy::Sleeping)?;
        readings.push(("an attached main", calling_thread()));
        assert!(!on_conductor_thread(), "an attached main is no conductor");
        drop(main);
        for (on, reading) in readings {
            assert_eq!(reading, CallingThread::Other, "on {on}");
            assert!(!reading.holds_an_image(), "on {on}");
            assert_eq!(reading.name(), "another thread", "on {on}");
        }
        Ok::<(), TaskError>(())
    })
    .unwrap_or_else(|error| panic!("{error}"));
}
