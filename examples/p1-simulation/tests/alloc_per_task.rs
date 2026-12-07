//! Criterion C-2, task by task (`docs/design/core.md` §12): once warmed up, no task of an image of
//! the example allocates. The counting allocator of `t3dd_alloc` is the global allocator of this
//! program, given to the probe of the scheduler once warmed up; the probe reads the count around
//! each task and names a task whose count moved (`task.probe.status`). The threads outside the
//! image — the services of the background, the door of the commands — are not counted; the probe
//! of the throttling, whose verdicts change a fact the registry publishes, is turned off by
//! setting for this test only, as the global guard turns it off.

mod common;

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};

use t3dd_command::Registry;
use t3dd_module::PresentModule;

use self::common::{Folder, Served, answer, ask_stop, present, run_to_its_stop, started};

t3dd_alloc::install_counting_allocator!();

/// Fixed (test): the images run before the probe counts, past the start and the first image.
const WARM_UP: u32 = 120;

/// Fixed (test): the images the probe counts.
const MEASURED: u32 = 120;

/// The services of the module of the tests so far.
static SERVICES: AtomicU32 = AtomicU32::new(0);

/// What `task.probe.status` answered once every image was counted.
static STATUS: Mutex<Option<serde_json::Value>> = Mutex::new(None);

/// At each service: gives the probe the counting allocator once warmed up; once every image is
/// counted, reads what the probe saw — before this service allocates for its call, which the
/// probe counts once the task of the service ends — and asks the stop.
fn count(commands: &Registry) {
    let service = SERVICES.fetch_add(1, Ordering::Relaxed);
    if service == WARM_UP {
        assert!(t3dd_tasks::install_allocation_probe(&COUNTING_ALLOCATOR));
    } else if service == WARM_UP + MEASURED {
        let status = answer(commands, "task.probe.status", "{}");
        *STATUS.lock().unwrap_or_else(PoisonError::into_inner) = status;
        ask_stop(commands);
    }
}

/// The module of the tests, which counts.
static SERVED: Served = Served(count);

/// Its entry.
static ENTRY: PresentModule = present(&SERVED);

/// The modules of the engine of the test.
static PRESENT: [&PresentModule; 1] = [&ENTRY];

#[test]
fn no_task_of_an_image_allocates() {
    let folder = Folder::new();
    let (engine, commands) = started(&folder, &PRESENT, &["--set=task.throttle.probe=off"]);
    drop(commands);
    run_to_its_stop(engine);
    let status = STATUS
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .take()
        .unwrap_or_else(|| panic!("task.probe.status answered once every image was counted"));
    let result = &status["result"];
    assert_eq!(result["counting"], true, "{status}");
    assert_eq!(
        result["tasks"].as_array().map(Vec::len),
        Some(0),
        "tasks that allocated: {status}"
    );
}
