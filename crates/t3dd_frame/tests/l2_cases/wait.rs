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

/// The wakes measured: fewer under Windows, whose timer of 1 to 15.6 ms makes each wait
/// longer, so that the test stays under its bound everywhere.
#[cfg(not(windows))]
const WAKES: u32 = 10_000;
#[cfg(windows)]
const WAKES: u32 = 200;

#[test]
fn waiter_precision_is_reported() {
    within(|| {
        let scheduler = match Scheduler::start(&config(1, None), &one_level(2)) {
            Ok(scheduler) => scheduler,
            Err(error) => panic!("{error}"),
        };
        let clock = scheduler.clock();
        let window = usize::try_from(WAKES).unwrap_or(usize::MAX);
        let mut waiter = ParkWaiter::new(clock, NanoDuration(0), window);
        assert_eq!(waiter.precision().samples, 0);
        // Only the waits that slept count: one whose deadline passed before it began, or
        // woken before, measures nothing.
        while waiter.precision().samples < WAKES {
            let deadline = Nanos(clock.now().0 + 50_000);
            if waiter.wait_until(Some(deadline)) == WakeCause::Deadline {
                assert!(clock.now() >= deadline);
            }
        }
        let precision = waiter.precision();
        assert_eq!(precision.method, WaitMethod::Park);
        assert_eq!(precision.samples, WAKES);
        // A deadline already past: back at once, nothing measured.
        assert_eq!(waiter.wait_until(Some(Nanos(0))), WakeCause::Deadline);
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
        // Early: woken by its handle well before a far deadline, and not before the handle
        // woke it (a token left by a helper would end the wait at once).
        let handle = waiter.wake_handle();
        let started = Instant::now();
        let waker = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            handle.wake();
        });
        let deadline = Nanos(clock.now().0 + 2_000 * MS);
        let mut cause = waiter.wait_until(Some(deadline));
        while cause == WakeCause::Woken && started.elapsed() < Duration::from_millis(20) {
            cause = waiter.wait_until(Some(deadline));
        }
        assert_eq!(cause, WakeCause::Woken);
        assert!(started.elapsed() >= Duration::from_millis(20));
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

/// A wake received while the conductor is awake ends its next wait at once, for each wait
/// (`frame.md` amendment 9, point 8; the futex has its own test, under Linux and Android).
#[test]
fn wake_before_wait_returns_at_once() {
    within(|| {
        let scheduler = match Scheduler::start(&config(1, None), &one_level(2)) {
            Ok(scheduler) => scheduler,
            Err(error) => panic!("{error}"),
        };
        let clock = scheduler.clock();
        let helper = match HelperSleepWaiter::new(&scheduler, 2, 16) {
            Ok(waiter) => waiter,
            Err(error) => panic!("{error}"),
        };
        let waiters: [Box<dyn ConductorWaiter>; 2] = [
            Box::new(ParkWaiter::new(clock, NanoDuration(0), 16)),
            Box::new(helper),
        ];
        for mut waiter in waiters {
            let far = Nanos(clock.now().0 + 30_000 * MS);
            waiter.wake_handle().wake();
            let started = Instant::now();
            assert_eq!(waiter.wait_until(None), WakeCause::Woken);
            waiter.wake_handle().wake();
            assert_eq!(waiter.wait_until(Some(far)), WakeCause::Woken);
            assert!(started.elapsed() < Duration::from_secs(10));
            assert_eq!(waiter.precision().samples, 0, "no wake at a deadline");
        }
    });
}

/// Without a free helper, the conductor waits to its deadline on its own thread: three
/// deadlines brought forward in a row are each kept (`frame.md` amendment 9, point 8).
#[test]
fn helper_sleep_waiter_without_a_free_helper_keeps_its_deadline() {
    within(|| {
        let scheduler = match Scheduler::start(&config(1, None), &one_level(2)) {
            Ok(scheduler) => scheduler,
            Err(error) => panic!("{error}"),
        };
        let clock = scheduler.clock();
        let mut waiter = match HelperSleepWaiter::new(&scheduler, 1, 16) {
            Ok(waiter) => waiter,
            Err(error) => panic!("{error}"),
        };
        // The one helper sleeps toward a far deadline; the wait is ended early by the handle.
        let handle = waiter.wake_handle();
        let waker = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(10));
            handle.wake();
        });
        let far = Nanos(clock.now().0 + 30_000 * MS);
        let mut cause = waiter.wait_until(Some(far));
        while cause == WakeCause::Deadline {
            cause = waiter.wait_until(Some(far));
        }
        assert!(waker.join().is_ok());
        // A near deadline, the helper still busy with the far one: kept all the same.
        let near = Nanos(clock.now().0 + 20 * MS);
        let started = Instant::now();
        let mut cause = waiter.wait_until(Some(near));
        while cause == WakeCause::Woken && clock.now() < near {
            cause = waiter.wait_until(Some(near));
        }
        assert!(clock.now() >= near);
        assert!(
            started.elapsed() < Duration::from_secs(10),
            "not the far deadline"
        );
    });
}
