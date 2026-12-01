//! The helpers of the wait of the conductor (`docs/design/frame.md` §9, §3.16): a count
//! outside the bounds of `frame.wait.helper_threads` is refused, its key and its bounds
//! cited. Under the bounds, no helper, the refusal is `helper_sleep_waiter_refuses_no_helper`
//! (`tests/l2_cases/wait.rs`): the same check of the same range.

#[expect(
    dead_code,
    reason = "the helpers of the tests of the conductor, shared whole: this program uses the scheduler of the tests alone"
)]
mod l2_common;

use t3dd_frame::conductor::{FrameSettings, HelperSleepWaiter};
use t3dd_frame::settings::FrameWaitHelperSettings;
use t3dd_tasks::Scheduler;

use l2_common::{config, one_level, wakes, within};

#[test]
fn helper_count_outside_its_bounds_is_refused() {
    within(|| {
        let scheduler = match Scheduler::start(&config(1, None), &one_level(2)) {
            Ok(scheduler) => scheduler,
            Err(error) => panic!("{error}"),
        };
        let slice = FrameSettings::default().helper_slice();
        let counts = FrameWaitHelperSettings::HELPER_THREADS_RANGE;
        let refused = *counts.end() + 1;
        let Err(error) = HelperSleepWaiter::new(&scheduler, refused, slice, wakes(16)) else {
            panic!("a wait of {refused} helpers is refused");
        };
        assert_eq!(error.code, t3dd_settings::codes::OUT_OF_RANGE);
        let text = error.to_string();
        assert!(text.contains("frame.wait.helper_threads"), "{text}");
        assert!(
            text.contains(&format!("{} to {}", counts.start(), counts.end())),
            "{text}"
        );
        if let Err(error) = HelperSleepWaiter::new(&scheduler, *counts.start(), slice, wakes(16)) {
            panic!("the lower bound is taken: {error}");
        }
    });
}
