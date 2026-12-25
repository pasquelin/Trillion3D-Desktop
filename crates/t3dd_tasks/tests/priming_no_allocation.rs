//! No allocation after the start for the priming tasks (docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/005-ordonnanceur-le-monde-pendant-une-etape-une-s.md §3.11): an
//! ordinary task that touches what the priming task made on its thread allocates nothing once
//! the enlistment is played everywhere, where the same tasks on a scheduler without priming
//! allocate it once per thread at most; the enlistment, its plays and its withdrawal allocate
//! nothing. One test in this program, so that no other test allocates
//! while its windows are open.

mod born;
mod bound;
mod l4_common;
mod poll;

use core::cell::RefCell;
use core::sync::atomic::{AtomicU64, Ordering};
use std::process::ExitCode;

use l4_common::{one_level, until, within};
use t3dd_alloc::counting::AllocationWindow;
use t3dd_base::{ErrorCode, ModuleName};
use t3dd_tasks::test_support::WithoutTimekeeper;
use t3dd_tasks::{
    Band, PrimingKind, PrimingSpec, PrimingState, Scheduler, SchedulerConfig, TaskContext,
    TaskError, TaskKind, TaskPayload,
};

/// The `main` of the programs whose windows count every allocation, shared by them, included by
/// path: the standard harness allocates on its own thread while a test runs.
#[path = "../../t3dd_base/tests/common/window_tests.rs"]
mod window_tests;

t3dd_alloc::install_counting_allocator!();

/// Runs the test of the program on the main thread, as the arguments choose it.
fn main() -> ExitCode {
    window_tests::run_window_tests(&[(
        "an_ordinary_task_allocates_nothing_after_priming",
        an_ordinary_task_allocates_nothing_after_priming,
    )])
}

thread_local! {
    /// What a module keeps per thread, made at its first use: one allocation per thread.
    static KEPT: RefCell<Option<Box<u64>>> = const { RefCell::new(None) };
}

/// Makes the value of this thread when it has none.
fn touch() {
    KEPT.with(|kept| {
        let mut kept = kept.borrow_mut();
        if kept.is_none() {
            *kept = Some(Box::new(1));
        }
    });
}

fn make_kept(_payload: TaskPayload) -> Result<(), ErrorCode> {
    touch();
    Ok(())
}

/// The priming task of the test: the value of the thread made off the image.
static MAKE_KEPT: PrimingKind = PrimingKind {
    name: "test.make_kept",
    run: make_kept,
};

fn nothing(_payload: TaskPayload) -> Result<(), ErrorCode> {
    Ok(())
}

/// A priming task that allocates nothing itself.
static NOTHING: PrimingKind = PrimingKind {
    name: "test.nothing",
    run: nothing,
};

/// The enlistment of `kind`.
fn enlistment(kind: &'static PrimingKind) -> PrimingSpec {
    PrimingSpec {
        kind,
        payload: TaskPayload::default(),
        module: ModuleName("test.priming"),
    }
}

/// The ordinary tasks run, those that touch the value of their thread and those that do not.
static RAN: AtomicU64 = AtomicU64::new(0);

fn use_kept(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    touch();
    RAN.fetch_add(1, Ordering::AcqRel);
}

static USE_KEPT: TaskKind = TaskKind {
    name: "test.use_kept",
    run: use_kept,
};

fn plain(_ctx: &TaskContext<'_>, _payload: TaskPayload) {
    RAN.fetch_add(1, Ordering::AcqRel);
}

static PLAIN: TaskKind = TaskKind {
    name: "test.plain",
    run: plain,
};

/// The ordinary tasks of a window, and of the warm-up before it.
const TASKS: u64 = 1_000;
/// The workers of each family.
const FRAME: u32 = 2;
const SERVICE: u32 = 2;

/// Posts `TASKS` tasks of `kind`, in the bands of a frame and of service in turn, and waits
/// until they ran.
fn burst(scheduler: &Scheduler, kind: &'static TaskKind) -> Result<(), TaskError> {
    let before = RAN.load(Ordering::Acquire);
    for at in 0..TASKS {
        let band = if at % 2 == 0 {
            Band::Frame
        } else {
            Band::Service
        };
        scheduler.spawn_fixed(kind, TaskPayload::default(), band)?;
    }
    assert!(until(|| RAN.load(Ordering::Acquire) == before + TASKS));
    Ok(())
}

/// The bytes `body` allocates, warm.
fn counted(body: impl FnOnce() -> Result<(), TaskError>) -> Result<usize, TaskError> {
    let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
    body()?;
    Ok(window.allocated_bytes())
}

/// The bytes the first use of the value costs a thread that never used it.
fn first_use() -> usize {
    std::thread::scope(|scope| {
        scope
            .spawn(|| {
                let window = AllocationWindow::open(&COUNTING_ALLOCATOR);
                touch();
                window.allocated_bytes()
            })
            .join()
            .unwrap_or(usize::MAX)
    })
}

/// A started scheduler, warm: its workers were born and ran tasks that do not touch the value.
fn warm() -> Result<Scheduler, TaskError> {
    // Without the timekeeper: a priming task is played everywhere once the workers played it, and
    // that thread, which runs no ordinary task, may play it later, inside a window.
    let scheduler = Scheduler::start_with(
        &SchedulerConfig::for_tests(FRAME, SERVICE),
        &one_level(8),
        Box::new(WithoutTimekeeper),
    )?;
    born::wait_until_born(&scheduler);
    burst(&scheduler, &PLAIN)?;
    Ok(scheduler)
}

fn an_ordinary_task_allocates_nothing_after_priming() {
    let (primed, enlisting, witness, once) = within(|| {
        let scheduler = warm()?;
        // The first enlistment of the scheduler — its first lock, its first wakes —, its plays
        // everywhere and its withdrawal, the task allocating nothing itself.
        let enlisting = counted(|| {
            let first = scheduler.enlist_priming(enlistment(&NOTHING))?;
            assert!(until(|| first.state() == PrimingState::Played));
            first.withdraw();
            Ok(())
        })?;
        let priming = scheduler.enlist_priming(enlistment(&MAKE_KEPT))?;
        assert!(until(|| priming.state() == PrimingState::Played));
        let primed = counted(|| burst(&scheduler, &USE_KEPT))?;
        drop(priming);
        scheduler.stop();
        // The witness: no priming; each thread makes its value at its first task.
        let scheduler = warm()?;
        let witness = counted(|| burst(&scheduler, &USE_KEPT))?;
        scheduler.stop();
        Ok::<_, TaskError>((primed, enlisting, witness, first_use()))
    })
    .unwrap_or_else(|error| panic!("{error}"));
    assert_eq!(primed, 0, "bytes allocated by ordinary tasks after priming");
    assert_eq!(enlisting, 0, "bytes allocated by the first enlistment");
    let threads = usize::try_from(FRAME + SERVICE).unwrap_or(usize::MAX);
    assert!(
        witness >= once && witness <= once * threads,
        "the witness without priming allocates {witness} bytes, one first use costing {once}"
    );
}
