//! The wait of the conductor made from its settings (`docs/design/frame.md` §9,
//! `frame.wait.method` and `frame.wait.spin_margin_us`): one call, when a host makes its
//! conductor. The wait of each method is chosen at compile time for the target; a method the
//! target does not carry, written by an author, is refused (`frame.wait_method_unavailable`),
//! never replaced by another in silence. The rule of the default never gives one.

use std::num::NonZeroUsize;

use t3dd_base::{EngineError, MonotonicClock, NS_PER_US, NanoDuration, message};
use t3dd_reflect::Reflect;
use t3dd_tasks::Scheduler;

use super::codes::WAIT_METHOD_UNAVAILABLE;
use super::config::{count_out_of_range, within};
use super::{ConductorWaiter, ParkWaiter, WaitMethod};
use crate::settings::{FrameWaitHelperSettings, FrameWaitSettings};
use crate::track::FrameError;

impl FrameWaitSettings {
    /// The wait of the conductor, of the method `method`: a park (`park`), a park then a spin
    /// over `spin_margin_us` (`park_then_spin`), helpers that sleep to the deadline
    /// (`helper_sleep`, which takes `helpers` and the threads of `scheduler`), a futex with an
    /// absolute deadline (`futex_deadline`). The wait reads `scheduler.clock()`, the clock the
    /// conductor reads its deadlines on: no caller can give it another origin. The precision of
    /// the wait is measured over `precision_window` wakes. Called on the conductor's thread,
    /// whose park the wait wakes.
    ///
    /// # Errors
    ///
    /// A method the target does not carry (`frame.wait_method_unavailable`, the method and the
    /// system named); a window, a margin, a count of helpers or a slice outside their bounds
    /// (`setting.out_of_range`); the scheduler refused a helper thread
    /// (`task.too_many_threads`, `task.thread_spawn_failed`).
    pub fn make_waiter(
        &self,
        helpers: &FrameWaitHelperSettings,
        scheduler: &Scheduler,
    ) -> Result<Box<dyn ConductorWaiter>, FrameError> {
        let clock = scheduler.clock();
        let window = window_of(self.precision_window)?;
        within(
            FrameWaitSettings::SPIN_MARGIN_US,
            self.spin_margin_us,
            &FrameWaitSettings::SPIN_MARGIN_US_RANGE,
        )?;
        match self.method {
            WaitMethod::Park => Ok(Box::new(ParkWaiter::new(clock, NanoDuration(0), window))),
            WaitMethod::ParkThenSpin => {
                let margin = NanoDuration(u64::from(self.spin_margin_us) * NS_PER_US);
                Ok(Box::new(ParkWaiter::new(clock, margin, window)))
            }
            WaitMethod::HelperSleep => helper_sleep(self, helpers, scheduler, window),
            WaitMethod::FutexDeadline => futex_deadline(self, clock, window),
        }
    }
}

/// The window of `frame.wait.precision_window`, never none.
fn window_of(precision_window: u32) -> Result<NonZeroUsize, FrameError> {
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
    window: NonZeroUsize,
) -> Result<Box<dyn ConductorWaiter>, FrameError> {
    let slice = NanoDuration(u64::from(settings.helper_slice_ms) * t3dd_base::NS_PER_MS);
    let waiter = super::HelperSleepWaiter::new(scheduler, helpers.helper_threads, slice, window)?;
    Ok(Box::new(waiter))
}

/// The wait by helpers, refused where the target has no thread.
#[cfg(all(target_arch = "wasm32", target_os = "unknown"))]
fn helper_sleep(
    _settings: &FrameWaitSettings,
    _helpers: &FrameWaitHelperSettings,
    _scheduler: &Scheduler,
    _window: NonZeroUsize,
) -> Result<Box<dyn ConductorWaiter>, FrameError> {
    Err(unavailable(WaitMethod::HelperSleep))
}

/// The futex with an absolute deadline, under Linux and Android.
#[cfg(any(target_os = "linux", target_os = "android"))]
fn futex_deadline(
    _settings: &FrameWaitSettings,
    clock: MonotonicClock,
    window: NonZeroUsize,
) -> Result<Box<dyn ConductorWaiter>, FrameError> {
    Ok(Box::new(super::FutexDeadlineWaiter::new(clock, window)))
}

/// The futex with an absolute deadline, refused on every other system.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
fn futex_deadline(
    _settings: &FrameWaitSettings,
    _clock: MonotonicClock,
    _window: NonZeroUsize,
) -> Result<Box<dyn ConductorWaiter>, FrameError> {
    Err(unavailable(WaitMethod::FutexDeadline))
}

/// `frame.wait_method_unavailable`: `method` does not exist on the system of this build.
fn unavailable(method: WaitMethod) -> FrameError {
    let name = method
        .variant_rank()
        .and_then(|rank| method.type_desc().variants.get(rank))
        .map_or("", |variant| variant.name);
    EngineError::new(
        WAIT_METHOD_UNAVAILABLE,
        message!("the wait method {method} does not exist on {os}",
                 method = name, os = std::env::consts::OS;
                 hint = "write another frame.wait.method, or remove it to take the rule of the platform";
                 hint_command = "setting.describe"),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conductor::WakeCause;
    use t3dd_base::Nanos;

    /// Fixed (test): how long after the start of the scheduler the wait is made, so that a
    /// clock started then has an origin this far from the scheduler's.
    const ORIGIN_GAP: core::time::Duration = core::time::Duration::from_millis(300);
    /// Fixed (test): the deadline, on the scheduler's clock, past the instant it is asked.
    const DEADLINE_AHEAD_NS: u64 = 5_000_000;
    /// Fixed (test): how late a wake may come past its deadline on a loaded machine: half the
    /// gap, so that a wait on another origin, late by the whole gap, is seen.
    const LATE_AT_MOST_NS: u64 = 150_000_000;

    #[test]
    fn the_waiter_wakes_on_the_conductors_clock() -> crate::step::tests::Outcome {
        let (scheduler, _attached, _, _) = crate::step::tests::scheduler()?;
        std::thread::sleep(ORIGIN_GAP);
        let clock = scheduler.clock();
        let helpers = FrameWaitHelperSettings::default();
        for method in [WaitMethod::Park, WaitMethod::ParkThenSpin] {
            let settings = FrameWaitSettings {
                method,
                spin_margin_us: 100,
                ..FrameWaitSettings::default()
            };
            let mut waiter = settings.make_waiter(&helpers, &scheduler)?;
            let deadline = Nanos(clock.now().0 + DEADLINE_AHEAD_NS);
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
