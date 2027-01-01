//! Where node S3 puts in force the settings of the foundation in a host with a conductor
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`): the application of the
//! foundation the host without a track makes, one path — the memory, the journal, the names,
//! the values of the commands, writes of values only —; the values of `task.*`, which may make a
//! thread or take the locks of the scheduler, deposited for the facade, which applies them out
//! of the lot.

use std::num::NonZeroUsize;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

use t3dd_base::NanoDuration;
use t3dd_collections::BoundedQueue;
use t3dd_command::Registry;
use t3dd_frame::conductor::{WaitChange, WaitMethod};
use t3dd_frame::settings::{FramePublishProbeSettings, FrameWaitSettings};
use t3dd_module::{CoreSettingsSink, ModuleBoard, ModuleDemand};
use t3dd_settings::{SettingSetDecl, SettingsRegistry};
use t3dd_tasks::SchedulerConfig;

use super::copies::CopyMeasure;
use super::journal_file::JournalFile;
use super::pressure::PressureOut;
use crate::engine_commands::memory::TrimAsks;
use crate::host::HostState;
use crate::settings::apply::{ChangedParts, FoundationInForce};
use crate::settings::foundation::EngineSettings;
use crate::settings::{memory_sets, resolved, task_sets};
use crate::tasks::scheduler_config;

/// The passage of the values of `task.*` from the sink to the facade: one place, the last values
/// win.
pub(crate) struct TaskValues(BoundedQueue<SchedulerConfig>);

impl TaskValues {
    /// An empty passage.
    pub(crate) fn new() -> Self {
        Self(BoundedQueue::new(NonZeroUsize::MIN))
    }

    /// Deposits `config`, in place of the values not yet taken.
    pub(super) fn put(&self, config: SchedulerConfig) {
        super::put_last(&self.0, config);
    }

    /// The last values deposited.
    pub(crate) fn take(&self) -> Option<SchedulerConfig> {
        self.0.pop()
    }
}

/// The passage of a new wait from node S3 to the facade, which hands it to the conductor at the
/// return of the lot: one place, the last wait wins; and the word the facade raises when the
/// conductor refused the wait it was handed.
pub(crate) struct WaitOut {
    next: BoundedQueue<WaitChange>,
    refused: AtomicBool,
}

impl WaitOut {
    /// An empty passage.
    pub(crate) fn new() -> Self {
        Self {
            next: BoundedQueue::new(NonZeroUsize::MIN),
            refused: AtomicBool::new(false),
        }
    }

    /// The last wait deposited, once.
    pub(crate) fn take(&self) -> Option<WaitChange> {
        self.next.pop()
    }

    /// The conductor refused the wait it was handed: it keeps the one in force.
    pub(crate) fn refuse(&self) {
        self.refused.store(true, Ordering::Release);
    }
}

/// The wait of the conductor as node S3 follows it: the one in force, the one deposited last and
/// not yet known taken, and the passage of the next. `frame.wait.method`,
/// `frame.wait.spin_margin_us`, `frame.wait.play_slice_us` and `frame.wait.timer_slack_ns` take
/// effect at a boundary; the
/// other settings of the wait keep the values the host read when it made its conductor.
pub(crate) struct WaitFollow {
    in_force: WaitChange,
    deposited: Option<WaitChange>,
    out: Arc<WaitOut>,
}

impl WaitFollow {
    /// The wait the conductor was made with, `in_force`, followed through `out`.
    pub(crate) fn new(in_force: WaitChange, out: Arc<WaitOut>) -> Self {
        Self {
            in_force,
            deposited: None,
            out,
        }
    }

    /// The set `frame.wait` changed in `registry`: followed (`follow`).
    fn changed(&mut self, registry: &SettingsRegistry) {
        self.follow(&resolved::<FrameWaitSettings>(
            registry,
            FrameWaitSettings::DECL,
        ));
    }

    /// The set `frame.wait` reads `read`: a method other than the wait in force, a margin other
    /// than its own under the method that spins, another slice of the play or another timer
    /// slack, deposits the new
    /// settings of the wait; nothing else does.
    /// The wait deposited last is in force from now on unless the conductor refused it: it was
    /// handed at the return of the lot that deposited it, before this pass.
    fn follow(&mut self, read: &FrameWaitSettings) {
        if let Some(deposited) = self.deposited.take()
            && !self.out.refused.swap(false, Ordering::AcqRel)
        {
            self.in_force = deposited;
        }
        let wait = &self.in_force.wait;
        let margin_counts = read.method == WaitMethod::ParkThenSpin;
        if read.method == wait.method
            && (!margin_counts || read.spin_margin_us == wait.spin_margin_us)
            && read.play_slice_us == wait.play_slice_us
            && read.timer_slack_ns == wait.timer_slack_ns
        {
            return;
        }
        let mut next = self.in_force.clone();
        next.wait.method = read.method;
        next.wait.spin_margin_us = read.spin_margin_us;
        next.wait.play_slice_us = read.play_slice_us;
        next.wait.timer_slack_ns = read.timer_slack_ns;
        super::put_last(&self.out.next, next.clone());
        self.deposited = Some(next);
    }
}

/// The sink of the foundation.
pub(crate) struct CoreSink {
    /// The measure of the saturation of the copies, whose values are read at its next run.
    pub(crate) copies: Option<Arc<CopyMeasure>>,
    pub(crate) socle: FoundationInForce,
    pub(crate) commands: Arc<Registry>,
    pub(crate) board: Arc<ModuleBoard>,
    pub(crate) task_values: Arc<TaskValues>,
    pub(crate) resolution_ns: u64,
    /// The file of the journal, as the last pass left it.
    pub(crate) journal_file: Arc<JournalFile>,
    /// The reading of the pressure: the allowed memory it read last, which the rules of the
    /// memory are evaluated on, and the passage of the values of `memory.*` to its watcher.
    pub(crate) pressure: Arc<PressureOut>,
    /// `engine.post_retry_us`, in nanoseconds, for the facade, which reads it at each refusal.
    pub(crate) post_retry: Arc<AtomicU64>,
    /// The limit of the waits of the stop, in nanoseconds (`stop::user_files_budget`), for the
    /// end common to every host, which comes once the settings are let go.
    pub(crate) stop_limit: Arc<AtomicU64>,
    /// The energy state passed to the scheduler last, followed on the facts.
    pub(crate) energy: crate::tasks::EnergyFollower,
    /// The passage of the pump, which passes a new energy state to the scheduler.
    pub(crate) upkeep: Arc<crate::tasks::upkeep::UpkeepOut>,
    /// The wait of the conductor, which a change of `frame.wait.*` makes again at the boundary.
    pub(crate) wait: WaitFollow,
    /// The sets the program beside the conductor may follow, and the state that holds its
    /// followers; none in a game.
    pub(crate) followed: Option<(Arc<[&'static SettingSetDecl]>, Arc<HostState>)>,
}

/// `engine.post_retry_us` as `registry` resolves it, in nanoseconds.
pub(crate) fn post_retry_ns(registry: &SettingsRegistry) -> u64 {
    NanoDuration::from_micros(
        resolved::<EngineSettings>(registry, EngineSettings::DECL).post_retry_us,
    )
    .0
}

impl CoreSettingsSink for CoreSink {
    fn facts_moved(&mut self, registry: &SettingsRegistry) {
        // The follower compares the generation of the facts and reads the two facts of the power
        // only when it moved; a state that changed is deposited for the pump, which passes it
        // to the scheduler off the image (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`).
        if let Some(state) = self.energy.changed(registry) {
            self.upkeep.deposit_energy(state);
        }
        // The facts of a rereading resolved, none left to settle: the topology read again goes
        // to the scheduler with a configuration built on the values they resolved.
        if self
            .upkeep
            .topology_at_node(registry.next_fact_due().is_none(), false)
        {
            self.task_values.put(scheduler_config(
                registry,
                &memory_sets(registry),
                self.resolution_ns,
            ));
            self.board.raise(ModuleDemand::TASK_VALUES);
        }
    }

    fn sets_changed(&mut self, sets: &[usize], registry: &SettingsRegistry) {
        let mut parts = ChangedParts::default();
        let mut wait = false;
        for &rank in sets {
            if let Some(set) = registry.set_decl(rank) {
                parts.mark(set);
                wait |= core::ptr::eq(set, FrameWaitSettings::DECL);
                if core::ptr::eq(set, FramePublishProbeSettings::DECL)
                    && let Some(copies) = &self.copies
                {
                    copies.deposit(resolved(registry, set));
                }
                if let Some((followed, state)) = &self.followed
                    && let Some(values) = registry.current(set, None)
                {
                    state.tell_follower(followed, set, values);
                }
            }
        }
        if wait {
            self.wait.changed(registry);
        }
        if parts.post_retry {
            self.post_retry
                .store(post_retry_ns(registry), Ordering::Relaxed);
        }
        if parts.stop {
            self.stop_limit.store(
                crate::stop::user_files_budget(registry).0,
                Ordering::Relaxed,
            );
        }
        if !parts.foundation_changed() {
            return;
        }
        self.socle.memory_facts.allowed_bytes = self.pressure.allowed_bytes();
        let memory = (parts.memory || parts.scheduler).then(|| memory_sets(registry));
        if let Some(memory) = memory.as_ref().filter(|_| parts.memory) {
            let values = self.socle.apply_memory(memory);
            self.pressure.deposit(values);
            if let Some(trims) = t3dd_command::published::<Arc<TrimAsks>>(&self.commands) {
                trims.put_values(values);
            }
        }
        self.socle.apply_journal_and_names(registry, parts);
        self.journal_file.follow(self.socle.holds_journal_file());
        if parts.command {
            self.socle.apply_commands(registry, &self.commands);
        }
        if let Some(memory) = memory.as_ref().filter(|_| parts.scheduler) {
            self.upkeep
                .deposit_ratio(task_sets(registry).topology.same_level_ratio);
            // The configuration of a changed set holds the topology read again once the pass
            // of its facts is over, a refused one too.
            let _holds = self
                .upkeep
                .topology_at_node(registry.next_fact_due().is_none(), true);
            self.task_values
                .put(scheduler_config(registry, memory, self.resolution_ns));
            self.board.raise(ModuleDemand::TASK_VALUES);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::sync::Arc;

    use t3dd_frame::conductor::{WaitChange, WaitMethod};
    use t3dd_frame::settings::{FrameWaitHelperSettings, FrameWaitSettings};

    use super::{WaitFollow, WaitOut};

    /// Fixed (test): a margin of the wait that spins, within the bounds of its setting.
    const SPIN_MARGIN_US: u32 = 100;

    /// The settings of the wait read with `method` and `spin_margin_us`, the others at their
    /// defaults.
    fn read(method: WaitMethod, spin_margin_us: u32) -> FrameWaitSettings {
        FrameWaitSettings {
            method,
            spin_margin_us,
            ..FrameWaitSettings::default()
        }
    }

    /// A wait made with a park, followed.
    fn parked() -> (WaitFollow, Arc<WaitOut>) {
        let out = Arc::new(WaitOut::new());
        let follow = WaitFollow::new(
            WaitChange {
                wait: read(WaitMethod::Park, 0),
                helpers: FrameWaitHelperSettings::default(),
            },
            Arc::clone(&out),
        );
        (follow, out)
    }

    /// `frame.wait.spin_margin_us` counts only for the wait that spins: changed under a park, it
    /// deposits no wait; under a park then a spin, it does, and the method that comes to spin
    /// takes the margin read
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` §9).
    #[test]
    fn a_margin_deposits_a_wait_only_under_the_wait_that_spins() {
        let (mut follow, out) = parked();
        follow.follow(&read(WaitMethod::Park, SPIN_MARGIN_US));
        assert_eq!(out.take(), None, "a margin under a park changes no wait");
        follow.follow(&read(WaitMethod::ParkThenSpin, SPIN_MARGIN_US));
        assert_eq!(
            out.take()
                .map(|change| (change.wait.method, change.wait.spin_margin_us)),
            Some((WaitMethod::ParkThenSpin, SPIN_MARGIN_US)),
            "the wait that spins, with the margin read"
        );
        follow.follow(&read(WaitMethod::ParkThenSpin, SPIN_MARGIN_US + 1));
        assert!(
            out.take().is_some(),
            "a margin under the wait that spins changes it"
        );
    }

    /// Fixed (test): a slice of the play other than the default, within the bounds of its
    /// setting.
    const OTHER_SLICE_US: u32 = 2_000;

    /// A slice of the play changed alone deposits the settings of the wait, the method and the
    /// margin in force kept, once: read again, it deposits nothing more
    /// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` `008-api-publique.md` A35.5).
    #[test]
    fn a_play_slice_alone_deposits_a_change() {
        let (mut follow, out) = parked();
        let sliced = FrameWaitSettings {
            play_slice_us: OTHER_SLICE_US,
            ..read(WaitMethod::Park, 0)
        };
        follow.follow(&sliced);
        assert_eq!(
            out.take()
                .map(|change| (change.wait.method, change.wait.play_slice_us)),
            Some((WaitMethod::Park, OTHER_SLICE_US)),
            "the slice alone is deposited, the method in force kept"
        );
        follow.follow(&sliced);
        assert_eq!(out.take(), None, "deposited once");
    }

    /// Fixed (test): a timer slack other than the default, within the bounds of its setting.
    const OTHER_SLACK_NS: u32 = 1_000;

    /// A timer slack changed alone deposits the settings of the wait, the method in force kept,
    /// once (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/010-reglages.md` A69.7).
    #[test]
    fn a_timer_slack_alone_deposits_a_change() {
        let (mut follow, out) = parked();
        let slack = FrameWaitSettings {
            timer_slack_ns: OTHER_SLACK_NS,
            ..read(WaitMethod::Park, 0)
        };
        follow.follow(&slack);
        assert_eq!(
            out.take()
                .map(|change| (change.wait.method, change.wait.timer_slack_ns)),
            Some((WaitMethod::Park, OTHER_SLACK_NS)),
            "the slack alone is deposited, the method in force kept"
        );
        follow.follow(&slack);
        assert_eq!(out.take(), None, "deposited once");
    }

    /// A wait the conductor refused is not taken for the wait in force: the method in force read
    /// again deposits nothing, and the method refused read again is asked again.
    #[test]
    fn a_wait_refused_is_not_taken_for_the_wait_in_force() {
        let (mut follow, out) = parked();
        follow.follow(&read(WaitMethod::HelperSleep, 0));
        assert!(out.take().is_some(), "the new wait is handed");
        out.refuse();
        follow.follow(&read(WaitMethod::Park, 0));
        assert_eq!(
            out.take(),
            None,
            "the wait in force read again changes nothing"
        );
        follow.follow(&read(WaitMethod::HelperSleep, 0));
        assert_eq!(
            out.take().map(|change| change.wait.method),
            Some(WaitMethod::HelperSleep),
            "the wait refused read again is asked again"
        );
    }
}
