//! The waits of the conductor: the precision of its wakes, measured and reported, and the
//! safe fallback of Windows, whose helpers wake it at the deadline or sooner on demand.

use core::time::Duration;
use std::time::Instant;

use t3dd_base::test_support::TEST_WAIT_LIMIT;
use t3dd_base::{MonotonicClock, NS_PER_MS, NanoDuration, Nanos};
use t3dd_frame::conductor::{
    ConductorWaiter, FrameSettings, HelperSleep, HelperSleepWaiter, ParkWaiter, WaitMethod,
    WakeCause,
};
use t3dd_frame::settings::{FrameWaitHelperSettings, FrameWaitSettings};
use t3dd_tasks::{AttachedRole, CoreOccupancy, Scheduler};

use crate::l2_common::{MS, one_worker, wait_for, wakes, within};

/// A waiter of `helpers` helpers on `scheduler`, at the slice of the defaults.
fn helpers(scheduler: &Scheduler, helpers: u32, window: usize) -> HelperSleepWaiter {
    let slice = FrameSettings::default().helper_slice();
    match HelperSleepWaiter::new(scheduler, helpers, slice, wakes(window)) {
        Ok(waiter) => waiter,
        Err(error) => panic!("{error}"),
    }
}

/// A waiter of one helper on `scheduler`, which sleeps in slices of `slice`, once that helper
/// is free.
fn sliced_helper(scheduler: &Scheduler, slice: NanoDuration) -> HelperSleepWaiter {
    one_helper(scheduler, HelperSleep::Slices, slice)
}

/// A waiter of one helper on `scheduler`, which sleeps by `sleep`, once that helper is free.
fn one_helper(scheduler: &Scheduler, sleep: HelperSleep, slice: NanoDuration) -> HelperSleepWaiter {
    let waiter = match HelperSleepWaiter::with_sleep(scheduler, 1, sleep, slice, wakes(16)) {
        Ok(waiter) => waiter,
        Err(error) => panic!("{error}"),
    };
    wait_for("the helper free", || waiter.helpers_idle() == 1);
    waiter
}

/// Waits to `deadline`, again when a wake comes first: what a wait at its deadline gives.
fn wait_to(waiter: &mut dyn ConductorWaiter, clock: MonotonicClock, deadline: Nanos) {
    while waiter.wait_until(Some(deadline)) == WakeCause::Woken && clock.now() < deadline {}
    assert!(clock.now() >= deadline);
}

/// The wakes measured: fewer under Windows, whose timer of 1 to 15.6 ms makes each wait
/// longer, so that the test stays under its bound everywhere.
#[cfg(not(windows))]
const WAKES: u32 = 10_000;
#[cfg(windows)]
const WAKES: u32 = 200;

/// A wait with helpers and no helper is refused: it would never wake. No helper used to be
/// raised to one in silence (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md`
/// A11.51 (f)).
#[test]
fn helper_sleep_waiter_refuses_no_helper() {
    within(|| {
        let scheduler = one_worker();
        let slice = FrameSettings::default().helper_slice();
        let Err(error) = HelperSleepWaiter::new(&scheduler, 0, slice, wakes(16)) else {
            panic!("a wait with no helper is refused");
        };
        assert_eq!(error.code, t3dd_settings::codes::OUT_OF_RANGE);
    });
}

/// A slice of the helpers outside the bounds of `frame.wait.helper_slice_ms`, on either side,
/// is refused, its key, its value as given and its bounds cited, and both bounds are taken: a
/// slice of no time used to be raised to a nanosecond in silence
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md` A11.52 (a)
/// and 53 (a)).
#[test]
fn helper_sleep_waiter_refuses_a_slice_outside_its_bounds() {
    within(|| {
        let scheduler = one_worker();
        let slices = FrameWaitSettings::HELPER_SLICE_MS_RANGE;
        let shortest = NanoDuration(u64::from(*slices.start()) * NS_PER_MS);
        let under = NanoDuration(shortest.0 - 1);
        let Err(error) = HelperSleepWaiter::new(&scheduler, 1, under, wakes(16)) else {
            panic!("a slice under its bounds is refused");
        };
        assert_eq!(error.code, t3dd_settings::codes::OUT_OF_RANGE);
        let text = error.to_string();
        assert!(
            text.contains(FrameWaitSettings::HELPER_SLICE_MS_NAME),
            "{text}"
        );
        assert!(
            text.contains(&format!("{} to {}", slices.start(), slices.end())),
            "{text}"
        );
        // The value as given, never rounded down to the bound's unit.
        let given = under.0 as f64 / NS_PER_MS as f64;
        assert!(text.contains(&format!("is {given},")), "{text}");
        let longest = NanoDuration(u64::from(*slices.end()) * NS_PER_MS);
        let over = NanoDuration(longest.0 + 1);
        let Err(error) = HelperSleepWaiter::new(&scheduler, 1, over, wakes(16)) else {
            panic!("a slice above its bounds is refused");
        };
        assert_eq!(error.code, t3dd_settings::codes::OUT_OF_RANGE);
        for slice in [shortest, longest] {
            if let Err(error) = HelperSleepWaiter::new(&scheduler, 1, slice, wakes(16)) {
                panic!("a bound is taken: {error}");
            }
        }
    });
}

#[test]
fn waiter_precision_is_reported() {
    within(|| {
        let scheduler = one_worker();
        let clock = scheduler.clock();
        let window = usize::try_from(WAKES).unwrap_or(usize::MAX);
        let mut waiter = ParkWaiter::new(clock, NanoDuration(0), wakes(window));
        assert_eq!(waiter.precision().samples, 0);
        // Only the waits that slept count: one whose deadline passed before it began, or
        // woken before, measures nothing.
        while waiter.precision().samples < WAKES {
            let deadline = clock.now().saturating_add(NanoDuration(50_000));
            if waiter.wait_until(Some(deadline)) == WakeCause::Deadline {
                assert!(clock.now() >= deadline);
            }
        }
        let precision = waiter.precision();
        assert_eq!(precision.method, WaitMethod::Park);
        assert_eq!(precision.samples, WAKES);
        assert!(precision.p999_ns >= precision.p99_ns);
        assert!(
            precision.p99_ns > 0,
            "a park is never early, and never exactly on time"
        );
        // A margin of spin is said as such.
        let spinning = ParkWaiter::new(clock, NanoDuration(MS), wakes(16));
        assert_eq!(spinning.precision().method, WaitMethod::ParkThenSpin);
    });
}

/// A wait whose deadline passed before it began measures nothing: only real wakes make the
/// precision published
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
/// A9.8).
#[test]
fn a_deadline_already_past_measures_nothing() {
    within(|| {
        let scheduler = one_worker();
        let clock = scheduler.clock();
        let park = ParkWaiter::new(clock, NanoDuration(0), wakes(16));
        let helper = helpers(&scheduler, 2, 16);
        let waiters: [Box<dyn ConductorWaiter>; 2] = [Box::new(park), Box::new(helper)];
        for mut waiter in waiters {
            // One wake measured first: a deadline already past when the wait begins, the
            // thread paused meanwhile, measures nothing, and is tried again.
            while waiter.precision().samples == 0 {
                wait_to(
                    &mut *waiter,
                    clock,
                    clock.now().saturating_add(NanoDuration(2 * MS)),
                );
            }
            let before = waiter.precision().samples;
            assert_eq!(waiter.wait_until(Some(Nanos(0))), WakeCause::Deadline);
            assert_eq!(waiter.precision().samples, before, "nothing measured");
        }
    });
}

#[test]
#[ignore = "real-time timing, run at rest by the step frame-realtime of tools/check.sh"]
fn helper_sleep_waiter_wakes_early_and_on_time() {
    within(|| {
        let scheduler = one_worker();
        let clock = scheduler.clock();
        let mut waiter = helpers(&scheduler, 2, 64);
        assert_eq!(waiter.precision().method, WaitMethod::HelperSleep);
        // On time: no wake, the helper wakes it at the deadline.
        for _ in 0..5 {
            wait_to(
                &mut waiter,
                clock,
                clock.now().saturating_add(NanoDuration(20 * MS)),
            );
        }
        assert_eq!(waiter.precision().samples, 5);
        // Early: woken by its handle well before a far deadline, and not before the handle
        // woke it: no helper of an earlier wait leaves a token that would end it at once.
        wait_for("both helpers free", || waiter.helpers_idle() == 2);
        let handle = waiter.wake_handle();
        let started = Instant::now();
        let waker = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(20));
            handle.wake();
        });
        let deadline = clock.now().saturating_add(NanoDuration(2_000 * MS));
        assert_eq!(waiter.wait_until(Some(deadline)), WakeCause::Woken);
        assert!(started.elapsed() >= Duration::from_millis(20));
        assert!(started.elapsed() < Duration::from_millis(1_500));
        assert!(waker.join().is_ok());
        // A deadline brought forward: one helper still sleeps toward the far one, the other
        // takes the near one at once.
        let near = clock.now().saturating_add(NanoDuration(30 * MS));
        let started = Instant::now();
        wait_to(&mut waiter, clock, near);
        assert!(
            started.elapsed() < Duration::from_millis(1_500),
            "not the far deadline"
        );
    });
}

/// A wake received while the conductor is awake ends its next wait at once, for each wait
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
/// A9.8; the futex has its own test, under Linux and Android).
#[test]
fn wake_before_wait_returns_at_once() {
    within(|| {
        let scheduler = one_worker();
        let clock = scheduler.clock();
        let helper = helpers(&scheduler, 2, 16);
        let waiters: [Box<dyn ConductorWaiter>; 2] = [
            Box::new(ParkWaiter::new(clock, NanoDuration(0), wakes(16))),
            Box::new(helper),
        ];
        for mut waiter in waiters {
            let far_in = NanoDuration(30_000 * MS);
            let far = clock.now().saturating_add(far_in);
            waiter.wake_handle().wake();
            let started = Instant::now();
            assert_eq!(waiter.wait_until(None), WakeCause::Woken);
            waiter.wake_handle().wake();
            assert_eq!(waiter.wait_until(Some(far)), WakeCause::Woken);
            assert!(
                started.elapsed() < Duration::from_nanos(far_in.0),
                "woken before the deadline"
            );
            assert_eq!(waiter.precision().samples, 0, "no wake at a deadline");
        }
    });
}

/// The waits played after the helpers were asked to stop, each on a new waiter: a helper woken
/// by the stop leaves before or after the next wait looks at it.
const WAITS_AFTER_STOP: usize = 20;

/// A wait after the helpers were asked to stop keeps its deadline on the conductor's thread:
/// it hands it to no helper, which would leave without ending it and let the conductor sleep
/// for ever.
#[test]
fn a_wait_after_the_stop_keeps_its_deadline() {
    // `within` runs the conductor's thread apart and fails the test if a wait never returns.
    within(|| {
        let scheduler = one_worker();
        let clock = scheduler.clock();
        for _ in 0..WAITS_AFTER_STOP {
            let mut waiter = helpers(&scheduler, 2, 16);
            wait_for("both helpers free", || waiter.helpers_idle() == 2);
            waiter.stop();
            wait_to(
                &mut waiter,
                clock,
                clock.now().saturating_add(NanoDuration(MS)),
            );
            wait_for("the helpers ended", || waiter.helpers_ended());
        }
    });
}

/// Without a free helper, the conductor waits to its deadline on its own thread: three
/// deadlines brought forward in a row are each kept
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
/// A9.8).
#[test]
#[ignore = "real-time timing, run at rest by the step frame-realtime of tools/check.sh"]
fn helper_sleep_waiter_without_a_free_helper_keeps_its_deadline() {
    within(|| {
        let scheduler = one_worker();
        let clock = scheduler.clock();
        // One helper, whose slices are long: once busy, it stays so a while.
        let slice = NanoDuration(1_000 * MS);
        let mut waiter = sliced_helper(&scheduler, slice);
        // The one helper is free, and serves a short wait.
        wait_to(
            &mut waiter,
            clock,
            clock.now().saturating_add(NanoDuration(5 * MS)),
        );
        assert_eq!(waiter.helper_wakes(), 1, "the helper served it");
        // It sleeps toward a far deadline; the wait is ended early by the handle.
        wait_for("the helper free", || waiter.helpers_idle() == 1);
        woken_early(&mut waiter, clock);
        // A near deadline, the helper still in its slice: the conductor keeps it alone
        // (`002-architecture-conducteur-et-lots.md` A9.25).
        assert_eq!(waiter.helpers_idle(), 0, "no helper free");
        let near = clock.now().saturating_add(NanoDuration(20 * MS));
        let started = Instant::now();
        wait_to(&mut waiter, clock, near);
        assert!(
            started.elapsed() < Duration::from_millis(500),
            "not the slice of the helper, nor the far deadline: {:?}",
            started.elapsed()
        );
        assert_eq!(waiter.helper_wakes(), 1, "kept by the conductor itself");
    });
}

/// Fixed (test): the waits of the test below: the median of their lateness is read.
const ALONE_WAITS: usize = 21;

/// Without a free helper, the conductor is on time all the same, in the way of Windows: half its
/// waits at least end well within the step of the timer that ends a park there (15.6 ms). Fault
/// seen failing under Windows: the park up to the deadline (request 291).
#[test]
#[ignore = "real-time timing, run at rest by the step frame-realtime of tools/check.sh"]
fn a_conductor_without_a_free_helper_is_on_time() {
    within(|| {
        let scheduler = one_worker();
        let clock = scheduler.clock();
        // One helper, its slices longer than the test: busy from the first wait on.
        let mut waiter = sliced_helper(&scheduler, NanoDuration(1_000 * MS));
        let mut late = Vec::with_capacity(ALONE_WAITS);
        while late.len() < ALONE_WAITS {
            if waiter.helpers_idle() > 0 {
                woken_early(&mut waiter, clock);
            }
            let served = waiter.helper_wakes();
            let deadline = clock.now().saturating_add(NanoDuration(5 * MS));
            wait_to(&mut waiter, clock, deadline);
            let after = clock.now().saturating_since(deadline);
            // A wait that a helper took by itself says nothing of the conductor alone.
            if waiter.helper_wakes() == served {
                late.push(after);
            }
        }
        late.sort_unstable();
        let median = late.get(ALONE_WAITS / 2).copied();
        assert!(median < Some(NanoDuration(4 * MS)), "late by {late:?}");
    });
}

/// Waits toward a far deadline, woken after ten milliseconds: how long the wait lasted.
fn woken_early(waiter: &mut HelperSleepWaiter, clock: MonotonicClock) -> Duration {
    woken_after(waiter, clock, Duration::from_millis(10))
}

/// Waits toward a deadline past the limit of the tests, woken once `after` passed: how long the
/// wait lasted.
fn woken_after(waiter: &mut HelperSleepWaiter, clock: MonotonicClock, after: Duration) -> Duration {
    let handle = waiter.wake_handle();
    let waker = std::thread::spawn(move || {
        std::thread::sleep(after);
        handle.wake();
    });
    let far = clock
        .now()
        .saturating_add(NanoDuration::from_duration(2 * TEST_WAIT_LIMIT));
    let started = Instant::now();
    assert_eq!(waiter.wait_until(Some(far)), WakeCause::Woken);
    let waited = started.elapsed();
    assert!(waker.join().is_ok());
    waited
}

/// Fixed (test): the tries of the test below: a machine that pauses for a whole slice costs one.
const TRIES: usize = 5;

/// Without a free helper, a wake ends the wait of the conductor at once, never at the end of a
/// slice: the lots that end wake it several times an image, and each early end leaves a helper in
/// its slice. A conductor that slept in slices itself returned a whole slice after the wake at
/// best, in every try.
#[test]
fn a_wake_without_a_free_helper_ends_the_wait_before_a_slice() {
    within(|| {
        let scheduler = one_worker();
        let clock = scheduler.clock();
        let slice = Duration::from_millis(250);
        let mut waiter = sliced_helper(&scheduler, NanoDuration::from_duration(slice));
        let mut lasted = Vec::with_capacity(TRIES);
        for _ in 0..TRIES {
            wait_for("the helper free", || waiter.helpers_idle() == 1);
            // The helper takes this wait, whose early end leaves it in its slice.
            woken_early(&mut waiter, clock);
            let waited = woken_early(&mut waiter, clock);
            if waited < slice {
                return;
            }
            lasted.push(waited);
        }
        panic!("each wake waited for a slice of {slice:?}: {lasted:?}");
    });
}

/// The waits of the test below: a helper takes by itself only a wait that begins while it ends
/// the one before, which one wait in several does.
const WAITS_IN_A_ROW: usize = 100;

/// A helper that parks leaves a wait ended early at once, even one it was not handed and took by
/// itself: it does not sleep on to the deadline of a wait that is over. Fault seen failing: only
/// the helper handed the wait woken, the other parked to the far deadline.
#[test]
fn a_parked_helper_leaves_a_wait_it_took_by_itself() {
    within(|| {
        let scheduler = one_worker();
        let clock = scheduler.clock();
        let mut waiter = one_helper(
            &scheduler,
            HelperSleep::Park,
            FrameSettings::default().helper_slice(),
        );
        for _ in 0..WAITS_IN_A_ROW {
            // The helper ends this wait, and is not idle yet when the next one begins.
            wait_to(
                &mut waiter,
                clock,
                clock.now().saturating_add(NanoDuration(MS / 10)),
            );
            woken_after(&mut waiter, clock, Duration::from_millis(1));
            wait_for("the helper free", || waiter.helpers_idle() == 1);
        }
    });
}

/// The way of Windows and Xbox, played here: a helper sleeps in slices, on time, and ends
/// within a slice of the stop even while it sleeps toward a far deadline
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md`
/// A9.15).
#[test]
#[ignore = "real-time timing, run at rest by the step frame-realtime of tools/check.sh"]
fn sliced_helpers_keep_time_and_end_within_a_slice() {
    within(|| {
        let scheduler = one_worker();
        let clock = scheduler.clock();
        let slice = NanoDuration(20 * MS);
        let mut waiter = sliced_helper(&scheduler, slice);
        // On time across several slices, served by the helper.
        wait_to(
            &mut waiter,
            clock,
            clock.now().saturating_add(NanoDuration(70 * MS)),
        );
        assert_eq!(waiter.precision().samples, 1);
        assert_eq!(waiter.helper_wakes(), 1, "the helper served it");
        wait_for("the helper free", || waiter.helpers_idle() == 1);
        // The helper sleeps toward a far deadline; the wait ends early, then the helpers stop.
        let handle = waiter.wake_handle();
        let waker = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(5));
            handle.wake();
        });
        let far = clock.now().saturating_add(NanoDuration(30_000 * MS));
        assert_eq!(waiter.wait_until(Some(far)), WakeCause::Woken);
        assert!(waker.join().is_ok());
        let stopped = Instant::now();
        waiter.stop();
        wait_for("the helper ended", || waiter.helpers_ended());
        assert!(
            stopped.elapsed() < Duration::from_millis(500),
            "within a slice, not at the far deadline: {:?}",
            stopped.elapsed()
        );
    });
}

/// Fixed (test): the deadlines of the budget of the wake, from 1 to 33 ms
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md` A22.6).
const BUDGET_DEADLINES_NS: [u64; 5] = [1_000_000, 4_000_000, 8_333_333, 16_666_667, 33_333_333];
/// Fixed (test): the waits at each deadline, or on the grid: the fewest that give a 99.9th centile.
const BUDGET_WAITS: usize = 1_000;
/// Fixed (test): the most a wake may be late at the 99th centile, the reading of EX-6 (A22.6).
const BUDGET_P99_NS: u64 = 250_000;
/// Fixed (test): the same at the 99.9th centile.
const BUDGET_P999_NS: u64 = NS_PER_MS;
/// Fixed (test): the step of the grid of the test of the drift, 120 Hz.
const GRID_STEP_NS: u64 = 8_333_333;

/// The precise wait of this system, on a thread attached as the conductor, in its class.
fn precise_wait(body: impl FnOnce(&mut dyn ConductorWaiter, MonotonicClock)) {
    let scheduler = one_worker();
    let attached =
        scheduler.attach_current_thread(AttachedRole::Conductor, CoreOccupancy::Sleeping);
    let _attached = match attached {
        Ok(attached) => attached,
        Err(error) => panic!("the conductor was not attached: {error}"),
    };
    let settings = FrameWaitSettings {
        method: if cfg!(target_vendor = "apple") {
            WaitMethod::StrictTimer
        } else if cfg!(any(target_os = "linux", target_os = "android")) {
            WaitMethod::FutexDeadline
        } else {
            WaitMethod::HelperSleep
        },
        ..FrameWaitSettings::default()
    };
    match settings.make_waiter(&FrameWaitHelperSettings::default(), &scheduler) {
        Ok(mut waiter) => body(&mut *waiter, scheduler.clock()),
        Err(error) => panic!("{error}"),
    }
}

/// How late a wait to `deadline` came back.
fn late_at(waiter: &mut dyn ConductorWaiter, clock: MonotonicClock, deadline: Nanos) -> u64 {
    wait_to(waiter, clock, deadline);
    clock.now().0 - deadline.0
}

/// The value of `late`, sorted, that `permille` thousandths of them do not pass.
fn centile_of(late: &[u64], permille: usize) -> u64 {
    let rank = (late.len() * permille).div_ceil(1_000).max(1);
    late.get(rank - 1).copied().unwrap_or(u64::MAX)
}

/// The wait of the engine wakes the conductor within the budget of EX-6 at every deadline from 1 to
/// 33 ms, on a machine at rest (A22.8 (c)). The cost, the loads and the 10⁵ waits are measured by
/// `bench/prep-frame-attente`.
#[test]
#[ignore = "real-time timing, run at rest by the step frame-realtime of tools/check.sh"]
fn conductor_wake_within_budget_1_to_33_ms() {
    for ahead in BUDGET_DEADLINES_NS {
        // A bound of time for each deadline.
        within(move || {
            precise_wait(|waiter, clock| {
                let mut late: Vec<u64> = (0..BUDGET_WAITS)
                    .map(|_| {
                        let deadline = clock.now().saturating_add(NanoDuration(ahead));
                        late_at(waiter, clock, deadline)
                    })
                    .collect();
                late.sort_unstable();
                let (p99, p999) = (centile_of(&late, 990), centile_of(&late, 999));
                assert!(
                    p99 <= BUDGET_P99_NS && p999 <= BUDGET_P999_NS,
                    "at {ahead} ns: late by {p99} ns at p99, {p999} ns at p99.9"
                );
            });
        });
    }
}

/// On a grid of steps, a wake late never delays the ones after it: the second half of the waits is
/// no later than the first, by its median, but for the budget itself (A22.8 (c)).
#[test]
#[ignore = "real-time timing, run at rest by the step frame-realtime of tools/check.sh"]
fn conductor_wake_never_drifts() {
    within(|| {
        precise_wait(|waiter, clock| {
            let start = clock.now();
            let late: Vec<u64> = (1..)
                .take(BUDGET_WAITS)
                .map(|step: u64| {
                    let deadline = start.saturating_add(NanoDuration(step * GRID_STEP_NS));
                    late_at(waiter, clock, deadline)
                })
                .collect();
            let median = |half: &[u64]| {
                let mut half = half.to_vec();
                half.sort_unstable();
                centile_of(&half, 500)
            };
            let (first, second) = late.split_at(late.len() / 2);
            let (first, second) = (median(first), median(second));
            assert!(
                second <= first + BUDGET_P99_NS,
                "late by {first} ns, then by {second} ns"
            );
        });
    });
}
