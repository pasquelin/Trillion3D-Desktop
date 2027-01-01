//! The calibration of the stopwatch is a task of service, never a step of the start. A program of
//! its own: the calibration is made once per process.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the facade, shared whole: this program uses a part of them"
)]
mod common;

use t3dd_base::ThreadStopwatch;
use t3dd_base::test_support::{TEST_PAUSE, TEST_WAIT_LIMIT, until_within};

use self::common::Project;

/// Faults seen failing: the start calibrates on its own path; no task calibrates.
#[test]
fn the_start_leaves_the_calibration_to_a_worker_of_service() {
    let project = Project::new(None);
    // No worker of service: nobody may calibrate, and the start goes on without.
    let without = project.launch(&["--set=task.service_workers=0"], &[]);
    assert!(
        !ThreadStopwatch::calibrated(),
        "the start never calibrates the stopwatch itself"
    );
    drop(without);
    let _with = project.launch(&["--set=task.service_workers=1"], &[]);
    assert!(
        until_within(
            TEST_WAIT_LIMIT,
            TEST_PAUSE,
            &mut ThreadStopwatch::calibrated
        ),
        "a worker of service calibrates it"
    );
}
