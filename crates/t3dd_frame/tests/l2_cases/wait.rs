//! The waits of the conductor: the precision of its wakes, measured and reported, and the
//! safe fallback of Windows, whose helpers wake it at the deadline or sooner on demand.

use core::time::Duration;
use std::time::Instant;

use t3dd_base::{NanoDuration, Nanos};
use t3dd_frame::conductor::{
    ConductorWaiter, HelperSleepWaiter, ParkWaiter, WaitMethod, WakeCause,
};
use t3dd_tasks::Scheduler;

use crate::l2_common::{MS, config, one_level, within};

#[test]
fn waiter_precision_is_reported() {
    within(|| {
        let scheduler = match Scheduler::start(&config(1, None), &one_level(2)) {
            Ok(scheduler) => scheduler,
            Err(error) => panic!("{error}"),
        };
        let clock = scheduler.clock();
        let wakes = 10_000_u32;
        let mut waiter = ParkWaiter::new(clock, NanoDuration(0), 10_000);
        assert_eq!(waiter.precision().samples, 0);
        let mut at_deadline = 0;
        while at_deadline < wakes {
            let deadline = Nanos(clock.now().0 + 50_000);
            if waiter.wait_until(Some(deadline)) == WakeCause::Deadline {
                at_deadline += 1;
                assert!(clock.now() >= deadline);
            }
        }
        let precision = waiter.precision();
        assert_eq!(precision.method, WaitMethod::Park);
        assert_eq!(precision.samples, wakes);
        assert!(precision.p999_ns >= precision.p99_ns);
        assert!(
            precision.p99_ns > 0,
            "a park is never early, and never exactly on time"
        );
        // A margin of spin is said as such.
        let spinning = ParkWaiter::new(clock, NanoDuration(MS), 16);
        assert_eq!(spinning.precision().method, WaitMethod::ParkThenSpin);
    });
}

#[test]
fn helper_sleep_waiter_wakes_early_and_on_time() {
    within(|| {
        let scheduler = match Scheduler::start(&config(1, None), &one_level(2)) {
            Ok(scheduler) => scheduler,
            Err(error) => panic!("{error}"),
        };
        let clock = scheduler.clock();
        let mut waiter = match HelperSleepWaiter::new(&scheduler, 2, 64) {
            Ok(waiter) => waiter,
            Err(error) => panic!("{error}"),
        };
        assert_eq!(waiter.precision().method, WaitMethod::HelperSleep);
        // On time: no wake, the helper wakes it at the deadline.
        for _ in 0..5 {
            let deadline = Nanos(clock.now().0 + 20 * MS);
            let mut cause = waiter.wait_until(Some(deadline));
            while cause == WakeCause::Woken {
                cause = waiter.wait_until(Some(deadline));
            }
            assert!(clock.now() >= deadline);
        }
        assert_eq!(waiter.precision().samples, 5);
        // Early: woken by its handle well before a far deadline.
        let handle = waiter.wake_handle();
        let waker = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            handle.wake();
        });
        let started = Instant::now();
        let deadline = Nanos(clock.now().0 + 2_000 * MS);
        assert_eq!(waiter.wait_until(Some(deadline)), WakeCause::Woken);
        assert!(started.elapsed() < Duration::from_millis(1_500));
        assert!(waker.join().is_ok());
        // A deadline brought forward: one helper still sleeps toward the far one, the other
        // takes the near one at once.
        let near = Nanos(clock.now().0 + 30 * MS);
        let started = Instant::now();
        let mut cause = waiter.wait_until(Some(near));
        while cause == WakeCause::Woken {
            cause = waiter.wait_until(Some(near));
        }
        assert!(clock.now() >= near);
        assert!(
            started.elapsed() < Duration::from_millis(1_500),
            "not the far deadline"
        );
    });
}
