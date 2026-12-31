//! The wait of the conductor made from its settings (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` §9,
//! `frame.wait.method` and `frame.wait.spin_margin_us`): one call when a host makes its
//! conductor, and one at the boundary after either setting changed (`WaitChange`), the new wait
//! made over the handle of the one it replaces. The wait of each method is chosen at compile
//! time for the target; a method the target does not carry, written by an author, is refused
//! (`frame.wait_method_unavailable`), never replaced by another in silence. The rule of the
//! default never gives one.

use std::num::NonZeroUsize;

use t3dd_base::{MonotonicClock, NS_PER_US, NanoDuration};
use t3dd_tasks::Scheduler;

use super::config::{check_play, count_out_of_range, within};
use super::{ConductorWaiter, ParkWaiter, WaitMethod, WakeHandle};
use crate::settings::{FrameWaitHelperSettings, FrameWaitSettings};
use crate::track::FrameError;

impl FrameWaitSettings {
    /// The wait of the conductor, of the method `method`: a park (`park`), a park then a spin
    /// over `spin_margin_us` (`park_then_spin`), helpers that sleep to the deadline
    /// (`helper_sleep`, which takes `helpers` and the threads of `scheduler`), a futex with an
    /// absolute deadline (`futex_deadline`), a timer of the kernel without a margin
    /// (`strict_timer`). The wait reads `scheduler.clock()`, the clock the
    /// conductor reads its deadlines on: no caller can give it another origin. The precision of
    /// the wait is measured over `precision_window` wakes. Called on the conductor's thread,
    /// whose park the wait wakes.
    ///
    /// # Errors
    ///
    /// A method the target does not carry, or whose queue of events the system refused
    /// (`frame.wait_method_unavailable`, the method and the system named); a window, a margin, a count of helpers or a slice outside their bounds
    /// (`setting.out_of_range`); the scheduler refused a helper thread
    /// (`task.too_many_threads`, `task.thread_spawn_failed`).
    pub fn make_waiter(
        &self,
        helpers: &FrameWaitHelperSettings,
        scheduler: &Scheduler,
    ) -> Result<Box<dyn ConductorWaiter>, FrameError> {
        self.make_waiter_over(helpers, scheduler, WakeHandle::of_current_thread())
    }

    /// The wait of `make_waiter`, woken by `handle`, the handle of the wait it replaces: every
    /// handle given out before goes on waking the conductor, and a wake given and not yet taken
    /// ends the first wait of the new one. Called on the conductor's thread.
    ///
    /// # Errors
    ///
    /// Those of `make_waiter`.
    pub fn make_waiter_over(
        &self,
        helpers: &FrameWaitHelperSettings,
        scheduler: &Scheduler,
        handle: WakeHandle,
    ) -> Result<Box<dyn ConductorWaiter>, FrameError> {
        let clock = scheduler.clock();
        let window = window_of(self.precision_window)?;
        within(
            FrameWaitSettings::SPIN_MARGIN_US,
            self.spin_margin_us,
            &FrameWaitSettings::SPIN_MARGIN_US_RANGE,
        )?;
        match self.method {
            WaitMethod::Park => Ok(Box::new(ParkWaiter::over(
                handle,
                clock,
                NanoDuration(0),
                window,
            ))),
            WaitMethod::ParkThenSpin => {
                let margin = NanoDuration(u64::from(self.spin_margin_us) * NS_PER_US);
                Ok(Box::new(ParkWaiter::over(handle, clock, margin, window)))
            }
            WaitMethod::HelperSleep => helper_sleep(self, helpers, scheduler, (handle, window)),
            WaitMethod::FutexDeadline => futex_deadline(handle, clock, window),
            WaitMethod::StrictTimer => strict_timer(handle, clock, window),
        }
    }
}

/// The settings of the wait a host asks at the next boundary, once `frame.wait.method`,
/// `frame.wait.spin_margin_us`, `frame.wait.play_slice_us` or `frame.wait.timer_slack_ns`
/// changed: the settings of the wait in force but these four, and the helpers of the wait, as the host read them when it made its
/// conductor (they take effect when it is made again). The conductor makes its wait again only
/// for another method, or another margin under `park_then_spin`.
#[derive(Clone, Debug, PartialEq)]
pub struct WaitChange {
    /// The settings of the new wait.
    pub wait: FrameWaitSettings,
    /// The settings of its helpers.
    pub helpers: FrameWaitHelperSettings,
}

impl WaitChange {
    /// The two values the conductor takes at once, whether or not it makes its wait again, against
    /// their bounds: a slice of 0 would have the conductor play for ever without playing a task.
    ///
    /// # Errors
    ///
    /// `setting.out_of_range`.
    pub(super) fn check_play(&self) -> Result<(), FrameError> {
        check_play(self.wait.play_slice_us, self.wait.timer_slack_ns)
    }
}

/// The window of `frame.wait.precision_window`, within its bounds, never none.
fn window_of(precision_window: u32) -> Result<NonZeroUsize, FrameError> {
    within(
        FrameWaitSettings::PRECISION_WINDOW,
        precision_window,
        &FrameWaitSettings::PRECISION_WINDOW_RANGE,
    )?;
    let wakes = usize::try_from(precision_window).unwrap_or(usize::MAX);
    NonZeroUsize::new(wakes).ok_or_else(|| {
        count_out_of_range(
            FrameWaitSettings::PRECISION_WINDOW,
            wakes,
            &FrameWaitSettings::PRECISION_WINDOW_RANGE,
        )
    })
}

/// The wait by helpers, where the target has threads.
#[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
fn helper_sleep(
    settings: &FrameWaitSettings,
    helpers: &FrameWaitHelperSettings,
    scheduler: &Scheduler,
    (handle, window): (WakeHandle, NonZeroUsize),
) -> Result<Box<dyn ConductorWaiter>, FrameError> {
    let slice = NanoDuration(u64::from(settings.helper_slice_ms) * t3dd_base::NS_PER_MS);
    let waiter =
        super::HelperSleepWaiter::over(handle, scheduler, helpers.helper_threads, slice, window)?;
    Ok(Box::new(waiter))
}

/// The wait by helpers, refused where the target has no thread.
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
fn helper_sleep(
    _settings: &FrameWaitSettings,
    _helpers: &FrameWaitHelperSettings,
    _scheduler: &Scheduler,
    _over: (WakeHandle, NonZeroUsize),
) -> Result<Box<dyn ConductorWaiter>, FrameError> {
    Err(unavailable(WaitMethod::HelperSleep))
}

/// The futex with an absolute deadline, under Linux and Android.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn futex_deadline(
    handle: WakeHandle,
    clock: MonotonicClock,
    window: NonZeroUsize,
) -> Result<Box<dyn ConductorWaiter>, FrameError> {
    Ok(Box::new(super::FutexDeadlineWaiter::over(
        handle, clock, window,
    )))
}

/// The futex with an absolute deadline, refused on every other system.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn futex_deadline(
    _handle: WakeHandle,
    _clock: MonotonicClock,
    _window: NonZeroUsize,
) -> Result<Box<dyn ConductorWaiter>, FrameError> {
    Err(unavailable(WaitMethod::FutexDeadline))
}

/// The timer of the kernel without a margin, under the systems of Apple.
#[cfg(target_vendor = "apple")]
fn strict_timer(
    handle: WakeHandle,
    clock: MonotonicClock,
    window: NonZeroUsize,
) -> Result<Box<dyn ConductorWaiter>, FrameError> {
    match super::StrictTimerWaiter::over(handle, clock, window) {
        Ok(waiter) => Ok(Box::new(waiter)),
        Err(refused) => Err(queue_refused(&refused)),
    }
}

/// The timer of the kernel without a margin, refused on every other system.
#[cfg(not(target_vendor = "apple"))]
fn strict_timer(
    _handle: WakeHandle,
    _clock: MonotonicClock,
    _window: NonZeroUsize,
) -> Result<Box<dyn ConductorWaiter>, FrameError> {
    Err(unavailable(WaitMethod::StrictTimer))
}

/// `frame.wait_method_unavailable`: `method` does not exist on the system of this build.
fn unavailable(method: WaitMethod) -> FrameError {
    use t3dd_base::{EngineError, message};
    use t3dd_reflect::Reflect as _;

    use super::codes::WAIT_METHOD_UNAVAILABLE;

    let name = method
        .variant_rank()
        .and_then(|rank| method.type_desc().variants.get(rank))
        .map_or("", |variant| variant.name);
    EngineError::new(
        WAIT_METHOD_UNAVAILABLE,
        message!("the wait method {method} does not exist on {os}",
                 method = name, os = std::env::consts::OS;
                 hint = t3dd_base::joined_text!(
                     "write another ",
                     FrameWaitSettings::METHOD_NAME,
                     ", or remove it to take the rule of the platform"
                 );
                 hint_command = t3dd_settings::commands::commands::DescribeCommand::NAME),
    )
}

/// `frame.wait_method_unavailable`: the system `refused` the queue of events the strict timer
/// sleeps on.
#[cfg(target_vendor = "apple")]
fn queue_refused(refused: &std::io::Error) -> FrameError {
    use t3dd_base::{EngineError, message};

    EngineError::new(
        super::codes::WAIT_METHOD_UNAVAILABLE,
        message!("the system refused the queue of events of the wait method strict_timer: {refused}",
                 refused = refused.to_string();
                 hint = t3dd_base::joined_text!(
                     "close files or connections of the process, or write another ",
                     FrameWaitSettings::METHOD_NAME
                 );
                 hint_command = t3dd_settings::commands::commands::DescribeCommand::NAME),
    )
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::Outcome;
    use t3dd_tasks::AttachedThread;

    use super::*;
    use crate::conductor::WakeCause;

    /// Fixed (test): how long after the start of the scheduler the wait is made, so that a
    /// clock started then has an origin this far from the scheduler's.
    const ORIGIN_GAP: core::time::Duration = core::time::Duration::from_millis(300);
    /// Fixed (test): the deadline, on the scheduler's clock, past the instant it is asked.
    const DEADLINE_AHEAD_NS: u64 = 5_000_000;
    /// Fixed (test): how late a wake may come past its deadline on a loaded machine: half the
    /// gap, so that a wait on another origin, late by the whole gap, is seen.
    const LATE_AT_MOST_NS: u64 = 150_000_000;

    /// Fixed (test): the deadline of a wait that a wake must end before it.
    const FAR: core::time::Duration = core::time::Duration::from_secs(2);
    /// Fixed (test): how soon such a wait returns woken, on a loaded machine.
    const WOKEN_WITHIN: core::time::Duration = core::time::Duration::from_millis(500);
    /// Fixed (test): how long the thread that wakes waits before it wakes, so that the wait
    /// sleeps first.
    const WAKER_DELAY: core::time::Duration = core::time::Duration::from_millis(20);

    /// What a test of a wait makes it from: a scheduler whose test thread does all the work (the
    /// thread kept attached), its clock — the one the conductor reads its deadlines on — and the
    /// default settings of the helpers of the wait.
    fn wait_parts() -> Outcome<(
        Scheduler,
        AttachedThread,
        MonotonicClock,
        FrameWaitHelperSettings,
    )> {
        let (scheduler, attached, _, _) = crate::step::tests::scheduler()?;
        let clock = scheduler.clock();
        Ok((
            scheduler,
            attached,
            clock,
            FrameWaitHelperSettings::default(),
        ))
    }

    /// Waits on `waiter` until it returns woken, a spurious return allowed: whether it did
    /// before `FAR`, within `WOKEN_WITHIN`.
    fn woken_soon(waiter: &mut dyn ConductorWaiter, clock: MonotonicClock) -> bool {
        let began = std::time::Instant::now();
        let deadline = clock.now().saturating_add(NanoDuration::from_duration(FAR));
        waiter.wait_until(Some(deadline)) == WakeCause::Woken && began.elapsed() < WOKEN_WITHIN
    }

    /// A wait made over the handle of the wait in force (`make_waiter_over`), as the conductor
    /// replaces its wait at a boundary: a wake given before and not yet taken ends its first
    /// wait at once, and a handle given out before wakes it, whatever the new method.
    #[test]
    fn a_wake_not_taken_passes_to_the_wait_made_over_its_handle() -> Outcome {
        let (scheduler, _attached, clock, helpers) = wait_parts()?;
        for method in [
            WaitMethod::Park,
            WaitMethod::ParkThenSpin,
            WaitMethod::HelperSleep,
            #[cfg(target_vendor = "apple")]
            WaitMethod::StrictTimer,
        ] {
            let first = FrameWaitSettings::default().make_waiter(&helpers, &scheduler)?;
            let given = first.wake_handle();
            given.wake();
            let settings = FrameWaitSettings {
                method,
                spin_margin_us: 100,
                ..FrameWaitSettings::default()
            };
            let mut next = settings.make_waiter_over(&helpers, &scheduler, first.wake_handle())?;
            drop(first);
            assert!(
                woken_soon(&mut *next, clock),
                "{method:?}: the wake not taken was lost"
            );
            let waker = std::thread::spawn(move || {
                std::thread::sleep(WAKER_DELAY);
                given.wake();
            });
            assert!(
                woken_soon(&mut *next, clock),
                "{method:?}: a handle given before does not wake the new wait"
            );
            if waker.join().is_err() {
                return Err("the thread that wakes ended badly".into());
            }
        }
        Ok(())
    }

    /// A wait made over the handle of a strict timer, whatever its method, is woken by the handles
    /// given out before: a wake that went on triggering the queue alone would hold the conductor to
    /// its deadline.
    #[cfg(target_vendor = "apple")]
    #[test]
    fn a_wait_made_over_a_strict_timer_is_woken_by_its_handles() -> Outcome {
        let (scheduler, _attached, clock, helpers) = wait_parts()?;
        let of = |method| FrameWaitSettings {
            method,
            ..FrameWaitSettings::default()
        };
        for method in [
            WaitMethod::Park,
            WaitMethod::HelperSleep,
            WaitMethod::StrictTimer,
        ] {
            let mut first = of(WaitMethod::StrictTimer).make_waiter(&helpers, &scheduler)?;
            let given = first.wake_handle();
            given.wake();
            assert!(woken_soon(&mut *first, clock), "{method:?}: the first wait");
            let mut next =
                of(method).make_waiter_over(&helpers, &scheduler, first.wake_handle())?;
            drop(first);
            let waker = std::thread::spawn(move || {
                std::thread::sleep(WAKER_DELAY);
                given.wake();
            });
            assert!(
                woken_soon(&mut *next, clock),
                "{method:?}: a handle given before does not wake the new wait"
            );
            if waker.join().is_err() {
                return Err("the thread that wakes ended badly".into());
            }
        }
        Ok(())
    }

    /// Fixed (test): the deadline of a wait that no wake must end, past the instant it is asked.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    const NEAR_NS: u64 = 20_000_000;

    /// A park, or another futex wait, made over the handle of a futex wait loses no wake and sees
    /// none twice: a wake left in the futex word alone — its flag taken by the futex wait before
    /// its count moved — ends the first wait of the new one at once (a wake lost there would hold
    /// the conductor to its deadline, or for ever without one; a futex wait made anew would read
    /// it as seen); the wake the futex wait took ends no more than that first wait, which costs
    /// one empty cycle at the change of wait only; the second wait waits to its deadline; a wake
    /// given after the change ends the new wait.
    #[cfg(any(target_os = "linux", target_os = "android"))]
    #[test]
    fn a_wake_left_in_the_futex_word_ends_the_wait_after_it() -> Outcome {
        let (scheduler, _attached, clock, helpers) = wait_parts()?;
        let futex = FrameWaitSettings {
            method: WaitMethod::FutexDeadline,
            ..FrameWaitSettings::default()
        };
        for method in [WaitMethod::Park, WaitMethod::FutexDeadline] {
            let mut first = futex.make_waiter(&helpers, &scheduler)?;
            let given = first.wake_handle();
            given.wake();
            assert!(
                woken_soon(&mut *first, clock),
                "{method:?}: the futex wait takes the wake"
            );
            // A wake whose flag the last return of the futex wait took before its count moved:
            // in the word alone.
            given.futex_word().wake();
            let settings = FrameWaitSettings {
                method,
                ..FrameWaitSettings::default()
            };
            let mut next = settings.make_waiter_over(&helpers, &scheduler, first.wake_handle())?;
            drop(first);
            assert!(
                woken_soon(&mut *next, clock),
                "{method:?}: the wake left in the futex word was lost"
            );
            let deadline = clock.now().saturating_add(NanoDuration(NEAR_NS));
            assert_eq!(
                next.wait_until(Some(deadline)),
                WakeCause::Deadline,
                "{method:?}: the wait returned twice for wakes the futex wait took"
            );
            given.wake();
            assert!(
                woken_soon(&mut *next, clock),
                "{method:?}: a wake after the change ends the wait"
            );
        }
        Ok(())
    }

    #[test]
    fn the_waiter_wakes_on_the_conductors_clock() -> Outcome {
        let (scheduler, _attached, clock, helpers) = wait_parts()?;
        std::thread::sleep(ORIGIN_GAP);
        for method in [
            WaitMethod::Park,
            WaitMethod::ParkThenSpin,
            #[cfg(target_vendor = "apple")]
            WaitMethod::StrictTimer,
        ] {
            let settings = FrameWaitSettings {
                method,
                spin_margin_us: 100,
                ..FrameWaitSettings::default()
            };
            let mut waiter = settings.make_waiter(&helpers, &scheduler)?;
            let deadline = clock.now().saturating_add(NanoDuration(DEADLINE_AHEAD_NS));
            // A spurious return is allowed: the wait is asked again until the deadline.
            while let WakeCause::Woken = waiter.wait_until(Some(deadline)) {}
            let woke = clock.now();
            assert!(
                woke >= deadline,
                "{method:?}: woke {} ns before its deadline on the conductor's clock",
                deadline.0 - woke.0
            );
            assert!(
                woke.0 - deadline.0 <= LATE_AT_MOST_NS,
                "{method:?}: woke {} ns past its deadline: the wait reads another origin",
                woke.0 - deadline.0
            );
        }
        Ok(())
    }
}
