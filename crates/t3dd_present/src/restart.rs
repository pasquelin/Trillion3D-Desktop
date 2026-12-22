//! The recovery of an output that failed (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/018-presentation-la-fenetre.md` §3.7, « Après l'échec
//! d'une sortie, la reprise »; amendment 13): an output whose thread ends on an error or a panic
//! is started again, a bounded number of times; the count starts from nothing after a healthy run
//! of `present.output.healthy_run_ms`; a restart asked from outside poses a base for the count,
//! the total read on. Costs nothing while no output fails: a read of the clock and a comparison
//! per failure.

use t3dd_base::{NanoDuration, Nanos};

use crate::settings::{FailurePolicy, PresentOutputSettings};

/// What follows a failure.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AfterFailure {
    /// The output starts again.
    Restart,
    /// The output stays failed: past the bound, or under `stay_failed`.
    StayFailed,
}

/// The restarts of one output.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct RestartBook {
    /// Every restart since the output was made: what `present.status` reads.
    pub total: u32,
    /// The restarts counted against the bound.
    counted: u32,
    /// When the output last started.
    started: Option<Nanos>,
}

impl RestartBook {
    /// The output started at `now`.
    pub fn started(&mut self, now: Nanos) {
        self.started = Some(now);
    }

    /// The output runs again at `now` without a start of its thread: a start after a failure; a
    /// run under way goes on.
    pub fn runs(&mut self, now: Nanos) {
        self.started.get_or_insert(now);
    }

    /// The restarts counted against the bound.
    pub fn counted(&self) -> u32 {
        self.counted
    }

    /// The output failed at `now`: what follows, by `settings`, the restart counted when one
    /// follows. A run of at least `healthy_run_ms` since its last start sets the count back to
    /// nothing first.
    pub fn failed(&mut self, now: Nanos, settings: &PresentOutputSettings) -> AfterFailure {
        let after = self.may_restart(now, settings);
        if after == AfterFailure::Restart {
            self.restarted_after_failure();
        }
        after
    }

    /// The output failed at `now`: whether a restart may follow, by `settings`, nothing counted
    /// yet: the restart posed by the command `present.output.run` (`reason = failure`) counts
    /// itself as it is applied (`restarted_after_failure`). A run of at least `healthy_run_ms`
    /// since its last start sets the count back to nothing first.
    pub fn may_restart(&mut self, now: Nanos, settings: &PresentOutputSettings) -> AfterFailure {
        let healthy = NanoDuration::from_millis(u64::from(settings.healthy_run_ms));
        if self
            .started
            .is_some_and(|started| now.saturating_since(started) >= healthy)
        {
            self.counted = 0;
        }
        // A healthy run counts once: the failures after it, without a start between (a stage
        // not built), are counted against the bound.
        self.started = None;
        if settings.failure_policy == FailurePolicy::StayFailed
            || self.counted >= settings.max_restarts
        {
            AfterFailure::StayFailed
        } else {
            AfterFailure::Restart
        }
    }

    /// A restart after a failure applied: counted against the bound, and in the total.
    pub fn restarted_after_failure(&mut self) {
        self.counted += 1;
        self.total += 1;
    }

    /// A restart asked from outside: a base for the count, the total kept.
    pub fn asked_from_outside(&mut self) {
        self.counted = 0;
        self.total += 1;
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn settings(max_restarts: u32) -> PresentOutputSettings {
        PresentOutputSettings {
            failure_policy: FailurePolicy::Restart,
            max_restarts,
            healthy_run_ms: 1_000,
        }
    }

    /// An output that fails at each start is restarted `max_restarts` times, then stays failed; a
    /// restart from outside lets it start again; a healthy run sets the count back. Fault seen
    /// failing: the count never compared with the bound (restarts without end).
    #[test]
    fn failed_output_restarts_a_bounded_number_of_times() {
        let settings = settings(3);
        let mut book = RestartBook::default();
        let mut restarts = 0;
        for at in 0..10_u64 {
            book.started(Nanos(at));
            if book.failed(Nanos(at + 1), &settings) == AfterFailure::Restart {
                restarts += 1;
            }
        }
        assert_eq!(restarts, 3);
        assert_eq!(book.failed(Nanos(20), &settings), AfterFailure::StayFailed);
        book.asked_from_outside();
        assert_eq!(book.total, 4);
        book.started(Nanos(30));
        assert_eq!(book.failed(Nanos(31), &settings), AfterFailure::Restart);
        // A healthy run: the count starts again from nothing.
        book.started(Nanos(100));
        let healthy = Nanos(100 + settings.healthy_run_ms as u64 * t3dd_base::NS_PER_MS);
        assert_eq!(book.failed(healthy, &settings), AfterFailure::Restart);
        assert_eq!(book.counted(), 1);
        // Run on after that failure, its stage added again long after: the run counts from the first.
        book.runs(Nanos(0));
        book.runs(healthy);
        assert_eq!(book.failed(healthy, &settings), AfterFailure::Restart);
        assert_eq!(book.counted(), 1);
        let stay = PresentOutputSettings {
            failure_policy: FailurePolicy::StayFailed,
            ..settings
        };
        assert_eq!(book.failed(healthy, &stay), AfterFailure::StayFailed);
    }

    /// A stage made anew with its thread kept starts the run after a failure, and leaves the run
    /// under way as it is without one. Faults: a run never started again (failures apart add up); a
    /// run started at each stage (a healthy one forgotten).
    #[test]
    fn a_stage_made_anew_starts_a_run_only_after_a_failure() {
        let settings = settings(1);
        let healthy = settings.healthy_run_ms as u64 * t3dd_base::NS_PER_MS;
        let mut book = RestartBook::default();
        book.started(Nanos(0));
        assert_eq!(book.failed(Nanos(1), &settings), AfterFailure::Restart);
        book.runs(Nanos(2));
        // A rebuild that is no failure, just before the next one.
        book.runs(Nanos(1 + healthy));
        assert_eq!(
            book.failed(Nanos(2 + healthy), &settings),
            AfterFailure::Restart
        );
        assert_eq!(book.counted(), 1, "the healthy run counted from its start");
    }
}
