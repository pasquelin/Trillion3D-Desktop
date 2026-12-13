//! The helpers of the wait of the conductor (`docs/design/frame.md` §9, §3.16): a count
//! outside the bounds of `frame.wait.helper_threads`, under them or above them, is refused,
//! its key and its bounds cited, and both bounds are taken. Under the bounds, while they start
//! at one, is no helper: `helper_sleep_waiter_refuses_no_helper` (`tests/l2_cases/wait.rs`)
//! reads the code of that refusal alone; this test also reads what it cites.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the scheduler of the tests alone"
)]
mod l2_common;

use t3dd_frame::conductor::{FrameSettings, HelperSleepWaiter};
use t3dd_frame::settings::FrameWaitHelperSettings;
use t3dd_tasks::Scheduler;

use l2_common::{config, wakes, within};

#[test]
fn helper_count_outside_its_bounds_is_refused() {
    within(|| {
        let scheduler = match Scheduler::start(
            &config(1, None),
            &t3dd_topology::test_support::one_level_machine(2),
        ) {
            Ok(scheduler) => scheduler,
            Err(error) => panic!("{error}"),
        };
        let slice = FrameSettings::default().helper_slice();
        let counts = FrameWaitHelperSettings::HELPER_THREADS_RANGE;
        let under = counts.start().checked_sub(1);
        assert!(
            under.is_some(),
            "no helper is outside the range, so never refused"
        );
        let above = counts.end().checked_add(1);
        for refused in under.into_iter().chain(above) {
            let Err(error) = HelperSleepWaiter::new(&scheduler, refused, slice, wakes(16)) else {
                panic!("a wait of {refused} helpers is refused");
            };
            assert_eq!(error.code, t3dd_settings::codes::OUT_OF_RANGE);
            let text = error.to_string();
            assert!(
                text.contains(t3dd_frame::settings::FrameWaitHelperSettings::HELPER_THREADS_NAME),
                "{text}"
            );
            assert!(
                text.contains(&format!("{} to {}", counts.start(), counts.end())),
                "{text}"
            );
        }
        for taken in [*counts.start(), *counts.end()] {
            if let Err(error) = HelperSleepWaiter::new(&scheduler, taken, slice, wakes(16)) {
                panic!("a wait of {taken} helpers, a bound, is taken: {error}");
            }
        }
    });
}
