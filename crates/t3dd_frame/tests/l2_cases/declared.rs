//! The settings of the conductor, read from their declarations (`docs/design/frame.md`
//! amendment 11 points 38 to 41): a conductor made without a registry refuses a value out of
//! the bounds its setting declares, and cites them.

use t3dd_base::NanoDuration;
use t3dd_frame::conductor::{ConductorDrive, FrameConductor, FrameSettings, ParkWaiter};
use t3dd_frame::settings::{FrameMailboxSettings, FrameWaitSettings};
use t3dd_tasks::{AttachedRole, CoreOccupancy, Scheduler};

use crate::l2_common::{config, one_level, wakes, within};

/// What making a conductor of `settings` gives: its error, if it is refused.
fn made(settings: &FrameSettings) -> Option<t3dd_frame::track::FrameError> {
    let scheduler = match Scheduler::start(&config(2, None), &one_level(8)) {
        Ok(scheduler) => scheduler,
        Err(error) => panic!("the scheduler did not start: {error}"),
    };
    let attached =
        match scheduler.attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping) {
            Ok(attached) => attached,
            Err(error) => panic!("the conductor was not attached: {error}"),
        };
    let waiter = Box::new(ParkWaiter::new(
        scheduler.clock(),
        NanoDuration(0),
        wakes(settings.wait_precision_window),
    ));
    FrameConductor::new(
        settings,
        waiter,
        attached,
        &scheduler,
        ConductorDrive::Owned,
    )
    .err()
}

/// A mailbox of fewer places than `frame.settings.mailbox_slots` admits, and a slice of the
/// helpers past `frame.wait.helper_slice_ms`, are refused with their bounds: the first used
/// to be raised to one place, the second brought back to its bound, in silence.
#[test]
fn conductor_refuses_a_value_out_of_its_bounds() {
    within(|| {
        let mailbox = FrameMailboxSettings::MAILBOX_SLOTS_RANGE;
        let fewest = usize::from(*mailbox.start());
        let settings = FrameSettings {
            settings_mailbox_slots: fewest - 1,
            ..FrameSettings::default()
        };
        let Some(error) = made(&settings) else {
            panic!("a mailbox under its bounds is refused");
        };
        assert_eq!(error.code, t3dd_settings::codes::OUT_OF_RANGE);
        let text = error.to_string();
        assert!(text.contains("frame.settings.mailbox_slots"), "{text}");
        assert!(
            text.contains(&format!("{} to {}", mailbox.start(), mailbox.end())),
            "{text}"
        );

        let slice = FrameWaitSettings::HELPER_SLICE_MS_RANGE;
        let settings = FrameSettings {
            wait_helper_slice_ms: *slice.end() + 1,
            ..FrameSettings::default()
        };
        let Some(error) = made(&settings) else {
            panic!("a slice past its bounds is refused");
        };
        assert!(error.to_string().contains("frame.wait.helper_slice_ms"));
        assert!(made(&FrameSettings::default()).is_none());
    });
}
