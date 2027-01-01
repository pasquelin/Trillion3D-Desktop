//! The scheduler (§3.3, §3.9, §3.11 to §3.15, §3.23, §3.25; §4): it reads the rule
//! of the numbers of workers on the topology, reserves its places for the most participants
//! the process may ever have, starts its workers through the provider of threads, calibrates
//! the spinning on the cost of a wake of this machine and then — never together — measures
//! the ratio of the levels of cores; it follows the changes of settings and of topology
//! without restarting, and stops its workers in order.

use core::num::{NonZeroU64, NonZeroUsize};
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering};
use std::sync::{Arc, Mutex, Weak};

use t3dd_alloc::rules::{DEFAULT_ARENA_INITIAL_PAGES, arena_initial_rule};
use t3dd_alloc::settings::{ArenaPolicy, arena_policy_in_force};
use t3dd_alloc::{CacheAligned, declare_account};
use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{MonotonicClock, NanoDuration, Nanos};
use t3dd_collections::BoundedQueue;
use t3dd_topology::{
    CpuTopology, EnergyState, LevelRatioReading, Placement, SystemKind, ThreadClass, WorkerPlan,
    WorkerRules, level_ratio_participants, placement_rule, plan_workers, worker_placement,
};

use super::attached::{AttachedRole, AttachedThread, attach, attach_player};
use super::perf_hint::{PerfHintMessage, PerfHintSession, PerfHintSink, PerfHintState};
use super::post::{Placed, Poster, post, post_fixed_outside, post_to_inbox};
use super::rest::{end_wait, pose_wait, waiter_to_wake, write_stop};
use super::take::{SleeperWork, sleeper_work};
use super::throttle::{Throttle, ThrottleReading};
use super::worker::{BirthPlacement, spawn_worker};
use super::{
    AttachedId, Choice, Count, CreationRules, Family, FrameHelpsBackground, Occupant,
    ParticipantIndex, ParticipantSlot, ReserveRule, SchedulerConfig, Shared, StartRules, TaskError,
    Tunables, WaitedAbsence, WakePolicy, fraction_of, real_of,
};
use crate::atomics::Hardware;
use crate::counters::Counter;
use crate::fixed::{BoxedBody, PooledTask, Posted, TaskKind, TaskPayload, TaskPool, TaskTraits};
use crate::job::{JobRunner, JobSpawner, JobStatus};
use crate::lane::{Lane, LaneReading, LaneSpec};
use crate::opener::TaskOpener;
use crate::preparation::{PreparationWindow, WindowKind};
use crate::queue::{Band, GlobalQueues, ParticipantMask, Shelf};
use crate::sleep::{
    Sleep, calibrate_as_pinger, notify, prewake, refresh_spin, wake_all, wake_one_after_write,
};
use crate::threads::{
    CoreOccupancy, DedicatedContext, DedicatedRole, DedicatedSpec, DedicatedThread, NativeThreads,
    ThreadProvider, ThreadRecord, ThreadRegistry, most_dedicated_threads,
};
use crate::timer::{TimerHandle, TimerReading, TimerSpec, TimerStatus};

/// The numbers of workers applied.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct WorkerCounts {
    /// The frame family.
    pub frame: u32,
    /// The service family.
    pub service: u32,
    /// The blocking tasks allowed at once.
    pub blocking_allowed: u32,
    /// The waited workers of the service family (`task.waited_workers`, `docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`):
    /// counted apart from `service`, which the rule of the numbers gives.
    pub waited: u32,
}

/// What the arena of one worker counts, as `memory.arena.list` shows it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct WorkerArenaCounts {
    /// The place of the worker.
    pub participant: ParticipantIndex,
    /// The bytes of its chunks.
    pub capacity_bytes: u64,
    /// The most a recent stage used.
    pub high_water_bytes: u64,
    /// The resets since its creation.
    pub resets: u64,
}

/// What the calibration of the spinning read (§3.9).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct SpinCalibration {
    /// The round trips timed.
    pub round_trips: u32,
    /// Their median.
    pub median: NanoDuration,
    /// Their ninetieth percentile.
    pub p90: NanoDuration,
    /// The cost of a wake kept: the median, or the percentile of the fallback.
    pub chosen: NanoDuration,
    /// Whether the dispersion was too high and the fallback taken.
    pub fallback_used: bool,
    /// When it started.
    pub started: Nanos,
    /// When it ended.
    pub ended: Nanos,
}

/// What the measures of the ratio of the levels read.
#[derive(Clone, PartialEq, Debug, Default)]
pub struct LevelMeasureReport {
    /// The measures launched.
    pub launched: u32,
    /// The measures cut by a lot posted.
    pub cut: u32,
    /// When the last one started.
    pub started: Option<Nanos>,
    /// When the last one ended.
    pub ended: Option<Nanos>,
    /// What the last one read.
    pub last: Option<LevelRatioReading>,
}

/// The two calibrations of the start: the spinning, then the ratio of the levels.
#[derive(Clone, PartialEq, Debug)]
pub struct CalibrationReport {
    /// The spinning; `None` with fewer than two workers.
    pub spin: Option<SpinCalibration>,
    /// The ratio of the levels.
    pub level: LevelMeasureReport,
}

/// The state of the scheduler, for `task.status`; read off the frame.
#[derive(Clone, PartialEq, Debug)]
pub struct SchedulerStatus {
    /// The numbers applied.
    pub counts: WorkerCounts,
    /// The workers alive.
    pub live_workers: u32,
    /// The workers asleep, per family.
    pub asleep: [u32; Family::COUNT],
    /// The workers searching, per family.
    pub searching: [u32; Family::COUNT],
    /// Each counter, summed over the participants, in the order of `Counter::ALL`.
    pub counters: [u64; Counter::ALL.len()],
    /// The slots of the reserve in use, and its size.
    pub pool_in_use: usize,
    /// The slots of the reserve.
    pub pool_capacity: usize,
    /// The slots of each global queue.
    pub global_queue_slots: usize,
    /// The places of participants: workers and attached threads.
    pub participant_places: usize,
    /// The performance hint.
    pub perf_hint: PerfHintState,
    /// The calibrations.
    pub calibration: CalibrationReport,
    /// The speed probe.
    pub throttle: ThrottleReading,
    /// The threads listed that occupy a core during the frame (`cpu.occupied_units`).
    pub occupied_units: u32,
    /// Whether the counters count.
    pub counters_on: bool,
    /// The panics of the application the frontiers of the workers caught (§3.24 « 1 bis »):
    /// taken up, the worker went on, unless `task.panic.on_system` is `stop`. Always counted.
    pub worker_panics_application: u64,
    /// The panics of the engine, or of a site no guard covers, the frontiers of the workers
    /// caught: never taken up, the worker left. Always counted.
    pub worker_panics_engine: u64,
    /// The lists of waiting tasks of the graphs grown during a run, every queue full and the
    /// room reserved full too.
    pub graph_spill_growths: u64,
    /// The last batches of a node a slow helper gave back to the fast family.
    pub graph_tail_handoffs: u64,
    /// The graphs replaced or given back whose destructor panicked as they were freed: the rest
    /// of the graphs retired is freed all the same. Always counted.
    pub graph_retire_panics: u64,
    /// The tasks waiting in the inboxes of the attached threads, every band.
    pub inbox_waiting: usize,
    /// The background jobs.
    pub jobs: JobStatus,
    /// The timers.
    pub timers: TimerStatus,
}

impl SchedulerStatus {
    /// The count of `which`, summed over the participants.
    pub fn counter(&self, which: Counter) -> u64 {
        self.counters.get(which.rank()).copied().unwrap_or(0)
    }
}

/// What `Scheduler::apply` changed.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ApplyReport {
    /// The numbers before.
    pub before: WorkerCounts,
    /// The numbers after.
    pub after: WorkerCounts,
    /// Whether the topology changed (a measure of the ratio is asked again).
    pub topology_changed: bool,
}

/// What `Scheduler::stop` left.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct StopReport {
    /// The workers that had not left when it returned: those of service at rest — asleep, not
    /// begun, or woken and not at work yet — which it does not wait for, and every worker when the
    /// calling thread may not block. Each leaves on its own, at the first core it gets.
    pub workers_left: u32,
}

/// A boxed task posted: whether it finished, cancel it, wait for it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct TaskHandle {
    pub(crate) posted: Posted,
}

/// The scheduler.
pub struct Scheduler {
    pub(crate) shared: Arc<Shared>,
    /// Whether the stop is written: swapped once, by the first stop.
    stopped: AtomicBool,
    /// Whether a stop waited for the workers, on a thread that may block: until one did, the
    /// drop of the scheduler stops it again, and waits — a stop asked from a task waited for
    /// nobody, and the host that drops the scheduler after it never finds workers still at work.
    stop_waited: AtomicBool,
    /// Whether the host wrote the last stacks of panics and was given the count of those left
    /// (`write_last_stacks`): the drop then neither writes nor tells them again, the file of the
    /// journal closed maybe.
    pub(crate) last_stacks_written: AtomicBool,
}

/// A handle on the shared state of a scheduler that applies new settings or a new topology,
/// as [`Scheduler::apply`] does (`Scheduler::control`): `Send + Sync`, cloned, held by a job of
/// the background; never by the cycle of the conductor. Once the scheduler stops, it applies
/// nothing: a handle kept elsewhere starts no worker.
#[derive(Clone)]
pub struct SchedulerControl {
    shared: Arc<Shared>,
}

impl core::fmt::Debug for SchedulerControl {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("SchedulerControl").finish_non_exhaustive()
    }
}

/// The numbers of workers applied, as the tunables of `shared` hold them.
fn counts_of(shared: &Shared) -> WorkerCounts {
    let tunables = &shared.tunables;
    WorkerCounts {
        frame: tunables.wanted[Family::Frame.rank()].load(Ordering::Relaxed),
        service: tunables.wanted[Family::Service.rank()].load(Ordering::Relaxed),
        blocking_allowed: tunables.max_blocking.load(Ordering::Relaxed),
        waited: tunables.wanted_waited.load(Ordering::Relaxed),
    }
}

/// Whether a new worker may take the place of `slot`: nobody occupies it, and its queues are empty.
fn takes_a_worker(slot: &ParticipantSlot) -> bool {
    slot.occupant() == Occupant::Free && slot.queues_empty()
}

/// The refusal of a worker of the two families for want of a free place.
fn no_place_for_a_worker() -> TaskError {
    TaskError::TooManyThreads {
        places: t3dd_base::joined_text!(
            "the workers (`",
            crate::TaskSettings::MAX_PARTICIPANTS_NAME,
            "`)"
        ),
    }
}

impl SchedulerControl {
    /// The control of the scheduler of `shared`.
    pub(crate) fn of(shared: &Arc<Shared>) -> Self {
        Self {
            shared: Arc::clone(shared),
        }
    }

    /// The topology the scheduler runs on now: a copy taken under its lock, off the frame. What
    /// an application of settings that fails part way reads to know whether the scheduler took
    /// the topology it was given.
    pub fn topology(&self) -> CpuTopology {
        self.shared.topology.locked().clone()
    }

    /// The unit each frame worker in its place and not asked to leave is given by the plan of
    /// workers as it is applied (`frame_worker_unit`): what tells the level of each frame worker.
    /// The plan, then the topology, read under their locks in the order of every reader, nothing
    /// copied but the list given back; off the frame: it allocates.
    pub fn frame_worker_units(&self) -> Vec<u16> {
        let shared = &self.shared;
        let plan = shared.plan.locked();
        let topology = shared.topology.locked();
        shared.slots[..shared.worker_places]
            .iter()
            .filter(|slot| {
                slot.occupant() == Occupant::FrameWorker && !slot.state.departure_asked()
            })
            .filter_map(|slot| {
                let rank = usize::try_from(slot.state.rank.load(Ordering::Relaxed)).ok()?;
                Self::frame_worker_unit(&topology, &plan, rank)
            })
            .collect()
    }

    /// The unit the frame worker of rank `rank` is counted on, by `plan` on `topology`: where
    /// the placement `core` fixes it (`worker_placement`) — in the domain its rank gives it
    /// (`WorkerPlan::frame_domains`), the next unit of the frame (`WorkerPlan::frame_units`)
    /// after those of the workers of the same domain before it; else the unit of its rank among
    /// the units of the frame. A rank past the units of the frame (more workers than units:
    /// `task.frame_workers` written, or a share of the frame past the fast units) is left
    /// unpinned by the placement; it is counted on the unit `rank % count` of the units of the
    /// frame — a choice of the agent that drives the work, 2026-12-18, so that no worker vanishes
    /// from the count. `None` only when the plan has no unit of the frame. Reads the units of the
    /// frame in place, without a copy.
    pub(crate) fn frame_worker_unit(
        topology: &CpuTopology,
        plan: &WorkerPlan,
        rank: usize,
    ) -> Option<u16> {
        let pool = &plan.frame_units;
        let in_domain = plan.frame_domains.get(rank).and_then(|domain| {
            let before = plan.frame_domains[..rank]
                .iter()
                .filter(|other| *other == domain)
                .count();
            topology
                .domains()
                .get(usize::from(*domain))?
                .units
                .iter()
                .filter(|unit| pool.contains(*unit))
                .nth(before)
        });
        in_domain.or_else(|| {
            let count = usize::try_from(pool.len()).ok()?;
            pool.iter().nth(rank.checked_rem(count)?)
        })
    }

    /// Starts `count` more workers of `family`, in free places, each with its domain and
    /// the units `task.pin_workers` gives it.
    fn grow(&self, family: Family, count: u32, resolved: &Resolved) -> Result<(), TaskError> {
        let shared = &self.shared;
        let plan = &resolved.plan;
        let occupant = Occupant::of_family(family);
        let mut started = self.keep_leaving(occupant, count);
        if started == count {
            return Ok(());
        }
        // The ranks the workers that stay hold: a new worker takes the lowest free one, never
        // a rank a kept worker still has. Off the frame: it allocates.
        let mut taken: Vec<bool> = vec![false; shared.family_places];
        for slot in &shared.slots[..shared.family_places] {
            if slot.occupant() == occupant && !slot.state.departure_asked() {
                let held = usize::try_from(slot.state.rank.load(Ordering::Relaxed));
                if let Some(seat) = held.ok().and_then(|held| taken.get_mut(held)) {
                    *seat = true;
                }
            }
        }
        for place in 0..shared.family_places {
            if started == count {
                break;
            }
            if !takes_a_worker(&shared.slots[place]) {
                continue;
            }
            let rank = taken.iter().position(|held| !held).unwrap_or(taken.len());
            if let Some(seat) = taken.get_mut(rank) {
                *seat = true;
            }
            // A stop written since the start of the call starts no worker: a handle kept
            // elsewhere applies nothing once the scheduler stops.
            if shared.stopping.load(Ordering::Acquire) {
                return Err(TaskError::Stopping);
            }
            self.start_at(place, family, rank, plan, resolved.placement)?;
            started += 1;
            // The first worker of service, the keeper of time among its family, comes with the
            // timekeeper that wakes it at its deadline: once.
            if family == Family::Service {
                if shared.stopping.load(Ordering::Acquire) {
                    return Err(TaskError::Stopping);
                }
                crate::sleep::spawn_timekeeper(shared);
            }
        }
        if started < count {
            return Err(no_place_for_a_worker());
        }
        Ok(())
    }

    /// Starts a worker of `family` in the free place `place`, of rank `rank` in its family, with
    /// the domain `plan` gives it and the units `placement` gives it.
    fn start_at(
        &self,
        place: usize,
        family: Family,
        rank: usize,
        plan: &WorkerPlan,
        placement: Placement,
    ) -> Result<(), TaskError> {
        let shared = &self.shared;
        let slot = &shared.slots[place];
        let domains = match family {
            Family::Frame => &plan.frame_domains,
            Family::Service => &plan.service_domains,
        };
        let domain = domains.get(rank).copied().unwrap_or(0);
        // The number before the units: a placement changed from here on is taken by the worker at
        // its first rest. Read by the worker itself, at its birth, the number would already be that
        // of the change, and the units those of before.
        let epoch = shared.tunables.placement_epoch.load(Ordering::Acquire);
        let units = worker_placement(
            &shared.topology.locked(),
            plan,
            placement,
            family == Family::Frame,
            rank,
        );
        slot.state
            .rank
            .store(t3dd_base::saturated_u32(rank), Ordering::Relaxed);
        for mask in shared.domain_masks.iter() {
            mask.remove(place, Ordering::Relaxed);
        }
        if let Some(mask) = shared.domain_masks.get(usize::from(domain)) {
            mask.insert(place, Ordering::Relaxed);
        }
        slot.state
            .domain
            .store(u32::from(domain), Ordering::Relaxed);
        spawn_worker(
            shared,
            place,
            family,
            BirthPlacement { units, epoch },
            false,
        )
    }

    /// Starts a new worker of `family` when the last one just left on a panic not taken up: work
    /// that a stop in order waits for (a file of the player being written by the service, a lot of
    /// the conductor in flight) would otherwise be played by nobody. The service does not stand in
    /// for the frame: it may never help it, and leaves the last task of a queue to it when it does.
    /// Called by the thread that leaves, its place given back. Nothing when another worker of the
    /// family stays, when none is asked, or once the scheduler stops. `played`: whether the worker
    /// that leaves played anything since its birth. One that played nothing is not replaced: a new
    /// one would meet the same panic, without end. That, like a thread refused, is said in the
    /// journal: the family then has no worker.
    pub(crate) fn replace_last_of(&self, family: Family, played: bool) {
        let shared = &self.shared;
        // As an application does, one at a time: the count read and the worker made belong
        // together. An application that ran first made the missing worker itself.
        let _applying = shared.applying.locked();
        if shared.stopping.load(Ordering::Acquire)
            || shared.family_size(family) == 0
            || shared.workers_of(family) > 0
        {
            return;
        }
        if !played {
            t3dd_journal::journal!(
                error,
                crate::CHANNEL,
                "the last worker of the family {} left on a panic before it played anything: it is not replaced, the work of the family waits",
                family.name()
            );
            return;
        }
        // No worker of the family stays: the lowest free rank is the first.
        let plan = shared.plan.locked().clone();
        let placement = shared.tunables.placement();
        let started = (0..shared.family_places)
            .find(|place| takes_a_worker(&shared.slots[*place]))
            .ok_or_else(no_place_for_a_worker)
            .and_then(|place| self.start_at(place, family, 0, &plan, placement));
        match started {
            Ok(()) => t3dd_journal::journal!(
                info,
                crate::CHANNEL,
                "the last worker of the family {} left on a panic: a new one takes up the work of the family that waits",
                family.name()
            ),
            // The stop came meanwhile: nothing is left to play.
            Err(TaskError::Stopping) => {}
            Err(refused) => t3dd_journal::journal!(
                error,
                crate::CHANNEL,
                "the last worker of the family {} left on a panic and no new one could start, the work of the family waits: {}",
                family.name(),
                refused.to_string()
            ),
        }
    }

    /// Keeps up to `count` workers occupied by `occupant` asked to leave and not gone yet: no
    /// thread is ended and made again, and their places are not missing. How many stay.
    fn keep_leaving(&self, occupant: Occupant, count: u32) -> u32 {
        let shared = &self.shared;
        let mut kept = 0;
        for slot in &shared.slots[..shared.worker_places] {
            if kept == count {
                break;
            }
            if slot.occupant() == occupant && slot.state.keep() {
                kept += 1;
            }
        }
        kept
    }

    /// Asks `count` workers occupied by `occupant` to leave, from the last place: each finishes
    /// its task, leaves its queues to the thieves, and leaves at its next rest. Gives how many it
    /// asked: a waited worker that left on its own meanwhile (`leave_at_once`, a class refused)
    /// is not asked, and took itself out of the count applied already.
    fn shrink(&self, occupant: Occupant, count: u32) -> u32 {
        let shared = &self.shared;
        let mut asked = 0;
        for place in (0..shared.worker_places).rev() {
            if asked == count {
                break;
            }
            let slot = &shared.slots[place];
            if slot.occupant() == occupant && slot.state.ask_to_leave() {
                super::unpark_participant(shared, place);
                asked += 1;
            }
        }
        asked
    }

    /// Starts `count` more waited workers, in free places, after the
    /// workers of the two families: never placed on units, never stealing, so with no domain.
    /// Never more waited workers at once than the places reserved for them at start
    /// (`waited_places`): past them, the missing ones are not born — a place of the two
    /// families is never taken. Fails with the
    /// number kept or started before the error.
    fn grow_waited(&self, count: u32) -> Result<(), (u32, TaskError)> {
        let shared = &self.shared;
        let mut started = self.keep_leaving(Occupant::WaitedWorker, count);
        // Every place a waited worker holds, one leaving included: its place is not free yet.
        let mut held = waited_places_held(shared);
        for place in 0..shared.family_places {
            if started == count {
                return Ok(());
            }
            if held >= shared.waited_places {
                break;
            }
            let slot = &shared.slots[place];
            if !takes_a_worker(slot) {
                continue;
            }
            if shared.stopping.load(Ordering::Acquire) {
                return Err((started, TaskError::Stopping));
            }
            for mask in shared.domain_masks.iter() {
                mask.remove(place, Ordering::Relaxed);
            }
            slot.state.domain.store(super::NO_DOMAIN, Ordering::Relaxed);
            let unplaced = BirthPlacement::default();
            spawn_worker(shared, place, Family::Service, unplaced, true)
                .map_err(|error| (started, error))?;
            started += 1;
            held += 1;
        }
        if started < count {
            return Err((
                started,
                TaskError::TooManyThreads {
                    places: t3dd_base::joined_text!(
                        "the waited workers (`",
                        crate::TaskSettings::WAITED_WORKERS_NAME,
                        "` at start)"
                    ),
                },
            ));
        }
        Ok(())
    }

    /// Brings the waited workers to `resolved.counts.waited`,
    /// after the workers of the two families: a growth from a thread the engine posed
    /// under `task.waited_class` makes none, and waits for an application from a thread high
    /// enough — said once in the journal and by `task.worker.list` (`waited_growth_waits`),
    /// even while one runs; a thread the provider does not give, or a place of participant
    /// missing, leaves the waited steps to the workers of service — said by `task.worker.list`,
    /// never an error: the workers of the two families pass before. A waited worker that refused
    /// the classes `application` wrote leaves the growth to the next application, said in the
    /// journal, and as the reason when none runs. The number applied, and why none
    /// runs when none does, written for `task.worker.list` and `WorkerCounts`.
    fn apply_waited(&self, resolved: &Resolved, application: u64) {
        let shared = &self.shared;
        let tunables = &shared.tunables;
        let wanted = resolved.counts.waited;
        #[cfg(test)]
        super::hold_at_point(
            &shared.waited_test.hold_before_count,
            &shared.waited_test.held_before_count,
        );
        let have = shared.occupants_staying(Occupant::WaitedWorker);
        // Read after `have`: a worker that left `have` by its refusal wrote it before it left. Only
        // a refusal of the classes this application wrote, or of a later one's, counts.
        let refused_meanwhile = shared.waited_refused_in.load(Ordering::Acquire) >= application;
        #[cfg(test)]
        super::hold_at_point(
            &shared.waited_test.hold_in_apply,
            &shared.waited_test.held_in_apply,
        );
        // A waited worker refused the classes of this application: its place is held until it is
        // gone, and a growth would find none, or make a thread to read the same classes. Looked
        // at before the class of the thread that applies: the refusal is the reason, never a
        // creator too low. Said, whether some run or none; the refusal stays the reason when none
        // does; a new one is born at the next application.
        // The mark of a growth waiting for a higher creator is written for this thread too,
        // never left from an earlier application: the next one must still come from high
        // enough. Raised here without its line — this one says the refusal —, it leaves the
        // mark of that line as it is: the next application from a thread too low still says it.
        // Off every image: the application runs on a thread of the
        // service.
        if wanted > have && refused_meanwhile {
            t3dd_journal::journal!(
                info,
                crate::CHANNEL,
                "{} waited worker(s) more wait for the next application of task.*: a waited worker refused the classes of this one",
                wanted - have
            );
            let waits = !super::creator_reaches(tunables.waited_class());
            shared.waited_growth_waits.store(waits, Ordering::Release);
            if !waits {
                shared.waited_growth_said.store(false, Ordering::Release);
            }
            if have == 0 {
                shared.set_waited_absence(WaitedAbsence::ClassRefused);
            }
            return;
        }
        // The count applied moves by differences only, never by a value written: a worker that
        // refuses its class between the count of `have` and here lowers it by its own, and stays
        // lowered (`waited_class_refused`).
        let waits = wanted > have && !super::creator_reaches(tunables.waited_class());
        shared.waited_growth_waits.store(waits, Ordering::Release);
        // Said once per growth left waiting, by its own mark — never by `waited_growth_waits`,
        // which a refusal raises without this line —, off every image: the application runs on a
        // thread of the service, never on a thread that plays images.
        if waits && !shared.waited_growth_said.swap(true, Ordering::AcqRel) {
            t3dd_journal::journal!(
                info,
                crate::CHANNEL,
                "{} waited worker(s) more wait for an application of task.* from a thread at the class {} or above: this one ran under it",
                wanted - have,
                tunables.waited_class().name()
            );
        } else if !waits {
            shared.waited_growth_said.store(false, Ordering::Release);
        }
        if wanted > have {
            if waits {
                if have == 0 {
                    shared.set_waited_absence(WaitedAbsence::WaitingForAHigherCreator);
                }
                return;
            }
            // The count and the reason before any worker is made: a worker born that refuses
            // its class lowers a count already raised, and writes its reason after this one when
            // it is the last (`waited_class_refused`); nothing written after its birth undoes it.
            tunables
                .wanted_waited
                .fetch_add(wanted - have, Ordering::AcqRel);
            shared.set_waited_absence(WaitedAbsence::None);
            if let Err((started, error)) = self.grow_waited(wanted - have) {
                t3dd_journal::journal!(
                    info,
                    crate::CHANNEL,
                    "a waited worker was not made ({}): the work a person waits for goes to the workers of service",
                    t3dd_base::HasErrorCode::code(&error).as_str()
                );
                // The workers not made leave the count; the last place missing says why.
                let missing = wanted - have - started;
                let before = tunables.wanted_waited.try_update(
                    Ordering::AcqRel,
                    Ordering::Acquire,
                    |applied| Some(applied.saturating_sub(missing)),
                );
                if before.is_ok_and(|applied| applied <= missing) {
                    shared.set_waited_absence(WaitedAbsence::NoThread);
                }
            }
        } else {
            if wanted < have {
                let asked = self.shrink(Occupant::WaitedWorker, have - wanted);
                // Those asked only: one that refused meanwhile lowered the count itself.
                let before = tunables.wanted_waited.try_update(
                    Ordering::AcqRel,
                    Ordering::Acquire,
                    |applied| Some(applied.saturating_sub(asked)),
                );
                // Some were wanted and none is left: the refusals took the rest.
                if wanted > 0 && before.is_ok_and(|applied| applied <= asked) {
                    shared.set_waited_absence(WaitedAbsence::ClassRefused);
                }
            }
            if wanted == 0 {
                shared.set_waited_absence(resolved.waited_absence);
            }
        }
    }

    /// Takes new settings or a new topology (§3.15, from `settings_changed`): the rule is
    /// played again, workers come or leave, classes are posed again at the next rest of
    /// each thread; a topology that changed asks a new measure of the ratio of the levels.
    /// Off the frame.
    ///
    /// # Errors
    ///
    /// `task.stopping` once the scheduler stops, nothing applied; `task.setting_out_of_range`
    /// for a value outside its declared range or a combination refused, nothing applied;
    /// `task.thread_spawn_failed`, `task.too_many_threads` when workers cannot come.
    pub fn apply(
        &self,
        config: &SchedulerConfig,
        topology: &CpuTopology,
    ) -> Result<ApplyReport, TaskError> {
        // One application at a time: the counts read, the workers made or asked to leave and
        // the settings written all belong to the same one.
        let _applying = self.shared.applying.locked();
        if self.shared.stopping.load(Ordering::Acquire) {
            return Err(TaskError::Stopping);
        }
        super::check::check_config(config)?;
        let shared = &self.shared;
        let before = counts_of(shared);
        // The combinations judged once the rules are resolved, before anything is applied.
        let (resolved, _) = resolve_judged(
            config,
            &shared.worker_rules,
            topology,
            shared.threads.occupying(),
            shared.provider.max_threads(),
            shared.throttle.measured(),
        )?;
        // The topology and its plan written together, under their two locks taken in the
        // order of every reader (the plan, then the topology): a worker that reads the
        // topology at the same moment never loses the new one, and a reader of both never
        // sees the topology of one call with the plan of another.
        // The plan copied before the locks; the topology only when it changes, under them —
        // no reader of these locks is on the path of an image.
        let plan_now = resolved.plan.clone();
        let topology_changed = {
            let mut plan = shared.plan.locked();
            let mut current = shared.topology.locked();
            // Judged as the dry run of `task.topology.reread` judges it, by one comparison: the
            // same machine, wherever it came from; a new source is kept all the same.
            let changed = !current.same_machine(topology);
            if changed || current.source() != topology.source() {
                *current = topology.clone();
            }
            *plan = plan_now;
            changed
        };
        // Each setting at its moment (§9): what a thread is made with, at its creation; the classes
        // and the placement at the next rest of each thread; `max_dedicated` and the rest at once.
        *shared.creation.locked() = creation_rules(config);
        // The policy of the arenas: a new one is written in the words the workers read without a
        // lock, under the lock of the writers, and each worker passes it to its arena at its next
        // rest.
        let policy = arena_policy(config);
        {
            let mut held = shared.arena_policy.locked();
            if *held != policy {
                *held = policy;
                shared.arena_words.write(policy);
            }
        }
        // What a sleeper of each family takes, before any setting changes: a family whose
        // work changes is told, whether by a family gone to zero (its
        // shelf left to the attached threads) or by a setting (more places of blocking task,
        // the fast family helping the background).
        let work_before = Family::ALL.map(|family| sleeper_work(shared, family));
        let perf_hint_before = shared.tunables.perf_hint.load(Ordering::Acquire);
        let epochs = |tunables: &Tunables| {
            (
                tunables.class_epoch.load(Ordering::Acquire),
                tunables.placement_epoch.load(Ordering::Acquire),
            )
        };
        let epochs_before = epochs(&shared.tunables);
        let timekeeper_before = shared.tunables.timekeeper_class.load(Ordering::Relaxed);
        // Numbered before any class changes, and written with the classes of the waited workers:
        // one that refuses them names this application.
        let application = shared.begin_application();
        #[cfg(test)]
        if shared.waited_test.tune_held_for.load(Ordering::Acquire) == application {
            super::hold_at_point(
                &shared.waited_test.hold_before_tune,
                &shared.waited_test.held_before_tune,
            );
        }
        tune(&shared.tunables, config, &resolved, application);
        if shared.tunables.timekeeper_class.load(Ordering::Relaxed) != timekeeper_before
            || shared.tunables.class_epoch.load(Ordering::Acquire) != epochs_before.0
        {
            // The thread of the timekeeper takes its new class at once, woken for it; a class
            // changed elsewhere, it poses again a class the system refused it:
            // one wake per change of the settings.
            crate::sleep::wake_timekeeper(shared);
        }
        if perf_hint_before != config.perf_hint {
            // `task.perf_hint` at once: off closes the session, on
            // reopens it, by its owner, woken for it.
            shared.perf_hint_switch.store(true, Ordering::Release);
            wake_one_after_write(shared, Family::Service, 0);
        }
        if topology_changed {
            shared
                .tunables
                .placement_epoch
                .fetch_add(1, Ordering::AcqRel);
        }
        if epochs(&shared.tunables) != epochs_before {
            // A class or a placement changed: every worker asleep is woken to take it at its
            // rest, rather than keep the old one, shown by `task.thread.list` and
            // `task.worker.list`, until work comes to it.
            crate::sleep::wake_all(shared);
            crate::sleep::wake_every_waited(shared);
        }
        refresh_budgets(shared);
        shared.signals.configure(config);
        shared.throttle.configure(shared, config.throttle);
        shared.graphs.tunables.apply(&config.graph);
        shared.timers.apply(&config.timers);
        shared.lanes.apply(&config.lanes);
        crate::job::JobTable::apply(shared, &config.jobs);
        let after = resolved.counts;
        // Each family is applied, even when the other fails; a growth that fails part way
        // leaves the number of workers that run; the first error is given back.
        let mut failed = None;
        for (family, wanted) in [
            (Family::Frame, after.frame),
            (Family::Service, after.service),
        ] {
            let have = shared.workers_of(family);
            let applied = if wanted > have {
                match self.grow(family, wanted - have, &resolved) {
                    Ok(()) => wanted,
                    Err(error) => {
                        failed.get_or_insert(error);
                        shared.workers_of(family)
                    }
                }
            } else {
                if wanted < have {
                    let _asked = self.shrink(Occupant::of_family(family), have - wanted);
                }
                wanted
            };
            set_wanted(&shared.tunables, family, applied, config);
        }
        self.apply_waited(&resolved, application);
        // The window of preparation, once the families are applied: `s` read anew.
        crate::preparation::apply(shared, &config.preparation, topology);
        for family in Family::ALL {
            let now = sleeper_work(shared, family);
            if now != work_before[family.rank()] && now != SleeperWork::Nothing {
                notify(shared, family, 0);
            }
        }
        // The numbers that run, not those asked: a growth that failed part way tells what
        // it reached.
        let applied = counts_of(shared);
        // A family left without a worker: the loops play its work from now on, and one asleep on
        // the counts of before is woken to read them again.
        if (applied.frame == 0 && before.frame != 0)
            || (applied.service == 0 && before.service != 0)
        {
            super::wake_loops(shared);
        }
        if applied != before {
            shared.signals.raise(
                crate::diagnostics::Signal::WorkersChanged,
                t3dd_base::word_of_pair([applied.frame, applied.service]),
            );
        }
        if topology_changed {
            shared
                .signals
                .raise(crate::diagnostics::Signal::TopologyChanged, 0);
            shared.throttle.ask_measure(shared);
            for family in Family::ALL {
                prewake(shared, family, 1);
            }
        }
        if let Some(error) = failed {
            return Err(error);
        }
        Ok(ApplyReport {
            before,
            after,
            topology_changed,
        })
    }
}

/// `count`, or the rule's `auto`.
fn resolve(count: Count, auto: u32) -> u32 {
    match count {
        Count::Auto => auto,
        Count::Set(value) => value,
    }
}

/// `count`, or the places `rule` gives over `reserved` participants (`reserve_participants`),
/// within `range`, the range of the setting it stands for (the function of the registry).
fn per_place(
    count: Count,
    reserved: u32,
    rule: ReserveRule,
    range: core::ops::RangeInclusive<u32>,
) -> NonZeroUsize {
    let wanted = resolve(count, rule.places_within(reserved, range));
    NonZeroUsize::new(usize::try_from(wanted).unwrap_or(usize::MAX)).unwrap_or(NonZeroUsize::MIN)
}

/// The participants of `config` on `topology` for the workers `counts` resolved: written, or
/// the rule of the registry (`participants_within`). The start and `apply` read it here.
fn participants_of(config: &SchedulerConfig, topology: &CpuTopology, counts: WorkerCounts) -> u32 {
    resolve(
        config.max_participants,
        crate::commands::participants_within(topology.units_max(), counts.frame, counts.service),
    )
}

/// A choice: `Auto` gives `rule`.
fn choose(choice: Choice, rule: bool) -> bool {
    match choice {
        Choice::Auto => rule,
        Choice::On => true,
        Choice::Off => false,
    }
}

/// The most searchers of a family of `size` workers: `ratio` of them, a part of a count of workers,
/// rounded up as the workers of a part are (`whole_rounded_up`), and one at least. Not the rounding
/// of a duration (`fraction_of`).
fn searchers_of(size: u32, ratio: f64) -> u32 {
    t3dd_base::saturated_u32_of(
        t3dd_base::noise::whole_rounded_up(t3dd_base::noise::real(u64::from(size)) * ratio).max(1),
    )
}

/// What the rule and the settings give on `topology`.
struct Resolved {
    counts: WorkerCounts,
    /// Why `counts.waited` is zero, when it is.
    waited_absence: WaitedAbsence,
    plan: WorkerPlan,
    service_class: ThreadClass,
    spin_ratio_service: f64,
    service_helps: bool,
    tail_fast_only: bool,
    domain_first: bool,
    placement: Placement,
}

/// Resolves `config` on `topology` by the values of the rule `rules`, read at start, with
/// `occupying` threads that occupy a core and a provider that gives `threads` threads.
fn resolve_all(
    config: &SchedulerConfig,
    rules: &WorkerRules,
    topology: &CpuTopology,
    occupying: u32,
    threads: u32,
) -> Resolved {
    let plan = plan_workers(topology, occupying, rules);
    let (frame, service) = if threads == 0 {
        (0, 0)
    } else {
        // The service workers retained, written or of the rule, which the rule of the frame
        // workers leaves their places to.
        let service = resolve(
            config.service_workers,
            crate::commands::service_workers_within(plan.service),
        );
        (
            resolve(
                config.frame_workers,
                crate::commands::frame_workers_within(plan.frame, service),
            ),
            service,
        )
    };
    let blocking = resolve(
        config.max_blocking,
        crate::commands::blocking_within(plan.blocking),
    );
    // Without a worker of service, nobody helps: a post of the frame then tells no sleeper of the
    // service, among which the loop that plays its work sleeps (`loop_player`).
    let service_helps = service > 0
        && choose(
            config.service_helps_frame,
            crate::commands::service_helps_on(topology, rules.fast_level_min_capacity),
        );
    let rule = placement_rule(SystemKind::current(), topology);
    let placement = config.pin_workers.unwrap_or(rule);
    let service_class = config.service_class.unwrap_or_else(|| {
        // No class resolved: the rules the settings derive — the class, on the kind of this host,
        // lifted to the floor of the system.
        let system = SystemKind::current();
        let plays_images = crate::commands::host_plays_images(config.host_kind);
        crate::commands::lifted_to_floor(
            crate::commands::service_class_of_host(system, topology.levels_in_use(), plays_images),
            crate::commands::service_class_floor_of_system(system),
        )
    });
    let (waited, waited_absence) = waited_of(config, service, service_class);
    Resolved {
        counts: WorkerCounts {
            frame,
            service,
            blocking_allowed: blocking,
            waited,
        },
        waited_absence,
        service_class,
        spin_ratio_service: config
            .spin_ratio_service
            .unwrap_or_else(|| crate::commands::service_spin_ratio(topology.levels_in_use())),
        service_helps,
        tail_fast_only: choose(
            config.tail_fast_only,
            service_helps && topology.levels_in_use() > 1,
        ),
        domain_first: choose(
            config.steal_domain_first,
            topology.domains().len() > 1 && placement != Placement::Off,
        ),
        placement,
        plan,
    }
}

/// The waited workers `config` asks with `service` workers of service at `service_class`:
/// none without a worker of service, none asked, or none when the
/// workers of service are not under `task.waited_class` — a thread more would gain nothing —,
/// unless those are at `prompt` (`waited_worker_gains`); and why, when none.
fn waited_of(
    config: &SchedulerConfig,
    service: u32,
    service_class: ThreadClass,
) -> (u32, WaitedAbsence) {
    if service == 0 {
        (0, WaitedAbsence::NoServiceWorker)
    } else if config.waited_workers == 0 {
        (0, WaitedAbsence::NoneAsked)
    } else if !crate::commands::waited_worker_gains(config.waited_class, service_class) {
        (0, WaitedAbsence::ServiceNotBelow)
    } else {
        (config.waited_workers, WaitedAbsence::None)
    }
}

#[cfg(test)]
thread_local! {
    /// Tests only: the places of the shelf of the waited steps of a scheduler started on this
    /// thread, in place of those of the table of the jobs (test (o)); `None`: the table's.
    pub(crate) static WAITED_SHELF_SLOTS_FOR_TESTS: core::cell::Cell<Option<NonZeroUsize>> =
        const { core::cell::Cell::new(None) };
}

/// The places of each of the two shelves of the waited steps: every place of the table of the
/// jobs `jobs`, those of the commands and those of the jobs in steps of the engine
/// (`JobTable::new`), one token per place at a time, plus every boxed
/// slot of the reserve of tasks, `boxed` — the tasks a person waits for (`TaskTraits::waited`)
/// are boxed, one slot each while posted (`Scheduler::spawn_boxed`) —: a token of a step never
/// finds its shelf full, whatever the tasks posted meanwhile.
fn waited_shelf_slots(jobs: &crate::job::JobTable, boxed: NonZeroUsize) -> NonZeroUsize {
    #[cfg(test)]
    if let Some(slots) = WAITED_SHELF_SLOTS_FOR_TESTS.with(core::cell::Cell::get) {
        return slots;
    }
    boxed.saturating_add(jobs.place_count())
}

/// Resolves `config` on `topology` (`resolve_all`), with its participants by the rule of the
/// registry (`participants_of`), and judges the combinations once the rules are resolved, as the
/// registry judges them, with the ratio of the levels `measured`: the start and `apply` read it
/// here, before anything is made.
fn resolve_judged(
    config: &SchedulerConfig,
    rules: &WorkerRules,
    topology: &CpuTopology,
    occupying: u32,
    threads: u32,
    measured: Option<f64>,
) -> Result<(Resolved, u32), TaskError> {
    let resolved = resolve_all(config, rules, topology, occupying, threads);
    let counts = resolved.counts;
    let participants = participants_of(config, topology, counts);
    super::check::check_resolved(
        config,
        counts.frame,
        counts.service,
        participants,
        topology,
        measured,
    )?;
    super::check::preparation_classes(config, resolved.service_class)?;
    Ok((resolved, participants))
}

/// The places of workers held by a waited worker, one leaving included: its place is not free
/// until it gave it back.
fn waited_places_held(shared: &Shared) -> usize {
    shared.slots[..shared.worker_places]
        .iter()
        .filter(|slot| slot.occupant() == Occupant::WaitedWorker)
        .count()
}

/// Writes the values of `config` and `resolved` into the tunables.
/// `application`: the number of the application that writes them, kept with the classes of the
/// waited workers.
fn tune(tunables: &Tunables, config: &SchedulerConfig, resolved: &Resolved, application: u64) {
    let counts = resolved.counts;
    tunables.spin_ratio[Family::Frame.rank()]
        .store(config.spin_ratio_frame.to_bits(), Ordering::Relaxed);
    tunables.spin_ratio[Family::Service.rank()]
        .store(resolved.spin_ratio_service.to_bits(), Ordering::Relaxed);
    tunables
        .spin_max_fraction
        .store(config.spin_max_fraction.to_bits(), Ordering::Relaxed);
    tunables
        .steal_retries
        .store(config.steal_retries, Ordering::Relaxed);
    tunables
        .service_helps
        .store(resolved.service_helps, Ordering::Relaxed);
    tunables
        .tail_fast_only
        .store(resolved.tail_fast_only, Ordering::Relaxed);
    tunables
        .domain_first
        .store(resolved.domain_first, Ordering::Relaxed);
    tunables.frame_helps_background.store(
        config.frame_helps_background != FrameHelpsBackground::Never,
        Ordering::Relaxed,
    );
    let wake_count = match config.wake_policy {
        WakePolicy::Chain => 1,
        WakePolicy::Burst => {
            searchers_of(counts.frame.max(counts.service), config.wake_burst_ratio)
        }
    };
    tunables.wake_count.store(wake_count, Ordering::Relaxed);
    tunables
        .batch_fraction
        .store(config.batch_budget_fraction.to_bits(), Ordering::Relaxed);
    tunables.step_fraction.store(
        config.background_step_budget_fraction.to_bits(),
        Ordering::Relaxed,
    );
    tunables.counters.store(config.counters, Ordering::Relaxed);
    tunables
        .perf_hint
        .store(config.perf_hint, Ordering::Relaxed);
    tunables
        .max_blocking
        .store(counts.blocking_allowed, Ordering::Relaxed);
    tunables
        .max_dedicated
        .store(config.max_dedicated_threads, Ordering::Relaxed);
    tunables
        .spins_before_yield
        .store(config.spins_before_yield, Ordering::Relaxed);
    tunables
        .same_level_ratio
        .store(config.same_level_ratio.to_bits(), Ordering::Relaxed);
    let classes = [config.frame_class, resolved.service_class];
    let mut changed = false;
    for family in Family::ALL {
        let class = classes[family.rank()].byte();
        changed |= tunables.class[family.rank()].swap(class, Ordering::Relaxed) != class;
    }
    // The class of the waited workers: each poses it again at its next wake, as the workers of
    // the two families at their rest. Written whole with the class of
    // the service and the number of this application, in one word: a waited worker that refuses
    // them names the application that wrote them. Never written over the
    // word of a later application — applications run one after the other (`Shared::applying`),
    // each number above the one before —, nor when the two classes are those held: the number stays that of the application that wrote them, so a refusal never
    // names one that changed no class, whose epoch did not move. The word of the start, never
    // written (number 0), is always replaced.
    let waited = super::WaitedClasses {
        waited: config.waited_class,
        service: resolved.service_class,
        application,
    };
    let written =
        tunables
            .waited_classes
            .try_update(Ordering::Relaxed, Ordering::Relaxed, |held| {
                let held = super::WaitedClasses::of(held);
                let later = held.application >= application;
                let same = held.application != 0
                    && held.waited == waited.waited
                    && held.service == waited.service;
                (!later && !same).then(|| waited.word())
            });
    // A change only when the word is written: a word left to a later application, or kept the
    // same, moves no epoch, and wakes no waited worker for nothing.
    changed |=
        written.is_ok_and(|before| super::WaitedClasses::of(before).waited != config.waited_class);
    tunables.waited_budget_ns.store(
        NanoDuration::from_millis(u64::from(config.waited_job_budget_ms)).0,
        Ordering::Relaxed,
    );
    // The class of the attached threads: each compares it with its own at its next call;
    // the workers are not asked to pose theirs again.
    tunables
        .attached_class
        .store(config.conductor_class.byte(), Ordering::Relaxed);
    // The class of the thread of the timekeeper: it compares it with its own at each wake.
    tunables
        .timekeeper_class
        .store(config.timekeeper_class.byte(), Ordering::Relaxed);
    if changed {
        tunables.class_epoch.fetch_add(1, Ordering::AcqRel);
    }
    // Four placements: the rank fits a byte.
    let placement = resolved.placement.byte();
    if tunables.placement.swap(placement, Ordering::Relaxed) != placement {
        tunables.placement_epoch.fetch_add(1, Ordering::AcqRel);
    }
}

/// The workers of `family` applied, and the searchers they allow: written only once they
/// run.
fn set_wanted(tunables: &Tunables, family: Family, size: u32, config: &SchedulerConfig) {
    tunables.wanted[family.rank()].store(size, Ordering::Relaxed);
    tunables.max_searching[family.rank()].store(
        searchers_of(size, config.max_searching_ratio),
        Ordering::Relaxed,
    );
}

/// The places of the queue of the performance hint (`task.perf_hint.queue_slots`), within
/// the bounds of its declaration, which `Scheduler::start` checked first.
fn perf_hint_queue_slots(config: &SchedulerConfig) -> NonZeroUsize {
    NonZeroUsize::new(usize::try_from(config.perf_hint_queue_slots).unwrap_or(usize::MAX))
        .unwrap_or(NonZeroUsize::MIN)
}

/// The reports in a queue of `slots` places that wake the owner of the session:
/// `task.perf_hint.wake_fill_fraction` of them, rounded up after the tolerance of the
/// rounding down (`t3dd_base::noise::whole_rounded_up`): one at least, since a fill under
/// one place is refused before (`wake_fill_valid`).
fn perf_hint_wake_at(slots: NonZeroUsize, fraction: f64) -> usize {
    let places = u64::try_from(slots.get()).unwrap_or(u64::MAX);
    let fill = t3dd_base::noise::whole_rounded_up(t3dd_base::noise::real(places) * fraction);
    usize::try_from(fill).unwrap_or(usize::MAX)
}

/// What threads are made with, from `config`: each role of a dedicated thread with its own
/// class and stack.
fn creation_rules(config: &SchedulerConfig) -> CreationRules {
    CreationRules {
        dedicated_classes: DedicatedRole::ALL.map(|role| match role {
            DedicatedRole::Service => config.dedicated_class,
            DedicatedRole::Peripheral { clock: false } => config.peripheral_class,
            DedicatedRole::Peripheral { clock: true } => config.peripheral_clock_class,
        }),
        audio_fallback: config.realtime_audio_fallback_class,
        // Each role its own stack (`task.stack_bytes.dedicated.<role>`): the role of service
        // has the key `link`.
        dedicated_stacks: DedicatedRole::ALL.map(|role| match role {
            DedicatedRole::Service => config.stack_bytes_dedicated,
            DedicatedRole::Peripheral { clock: false } => config.stack_bytes_peripheral,
            DedicatedRole::Peripheral { clock: true } => config.stack_bytes_peripheral_clock,
        }),
        stack_bytes: [config.stack_bytes_frame, config.stack_bytes_service],
        inbox_slots: config.attached_inbox_slots,
        service_timer_slack_us: config.timers.service_timer_slack_us,
        timekeeper_class: config.timekeeper_class,
    }
}

/// The policy of the arenas of the workers from `config` (`memory.arena.retention`,
/// `memory.arena.high_water_window_s`), with the prefault and the page in force.
fn arena_policy(config: &SchedulerConfig) -> ArenaPolicy {
    ArenaPolicy {
        retention: config.arena_retention,
        high_water_window: config.arena_high_water_window,
        ..arena_policy_in_force()
    }
}

/// The budgets that are fractions of the period of the image.
fn refresh_budgets(shared: &Shared) {
    let tunables = &shared.tunables;
    let period = NanoDuration(tunables.frame_period_ns.load(Ordering::Relaxed));
    tunables.batch_budget_ns.store(
        fraction_of(period, real_of(&tunables.batch_fraction)),
        Ordering::Relaxed,
    );
    tunables.step_budget_ns.store(
        fraction_of(period, real_of(&tunables.step_fraction)),
        Ordering::Relaxed,
    );
    refresh_spin(shared);
}

/// The wait of the start on its workers, taken off as it falls: on the return of the
/// calibration, and on its unwinding by a panic. One store, the one the start makes anyway.
struct StartWait<'a>(&'a AtomicBool);

impl Drop for StartWait<'_> {
    #[inline]
    fn drop(&mut self) {
        self.0.store(false, Ordering::SeqCst);
    }
}

/// Wakes the thread that waits for the workers (the start, the stop, a cooperative wait of
/// the starting thread). Nobody waits — the frames between the start and the stop — it is
/// one read and no lock. The barrier orders what the caller just wrote (a worker ready, a
/// measure read) before that read, as the waiter orders its flag before its look at the
/// condition: one of the two always sees the other.
pub(crate) fn wake_waiter(shared: &Shared) {
    if waiter_to_wake::<Hardware>(&shared.waiter_waits) {
        unpark_waiter(shared);
    }
}

/// The thread of the timekeeper made its last act — its place and its listing given back — then
/// wakes the stop that waits for it: its mark taken off, a barrier, then the read of the wait,
/// as a worker that leaves does.
pub(crate) fn timekeeper_ended(shared: &Shared) {
    if super::rest::leave_place::<Hardware>(|| shared.sleep.timekeeper_gone(), &shared.waiter_waits)
    {
        unpark_waiter(shared);
    }
}

/// Unparks the thread that waits for the workers: off the frame, under the ordinary lock of
/// its handle.
pub(crate) fn unpark_waiter(shared: &Shared) {
    if let Some(thread) = shared.waiter.locked().as_ref() {
        thread.unpark();
    }
}

/// The calling thread waits for the workers from here on (a stop), if no other thread waits
/// already: its place of waiter, then its wait posed with its own barrier, before every look at
/// what it waits for. Whether it waits: one thread waits at a time, under the ordinary lock of
/// the place, off the frame.
fn begin_waiting(shared: &Shared) -> bool {
    let mut waiter = shared.waiter.locked();
    if shared.waiter_waits.load(Ordering::SeqCst) {
        return false;
    }
    *waiter = Some(std::thread::current());
    pose_wait::<Hardware>(&shared.waiter_waits);
    true
}

/// A worker of `family` took its place and waits at the gate: the start waits for those of
/// frame only.
pub(crate) fn worker_ready(shared: &Shared, family: Family) {
    if family == Family::Frame {
        shared.ready.fetch_add(1, Ordering::AcqRel);
        wake_waiter(shared);
    }
}

/// The pinger and the ponger of the calibration, while one is asked.
fn calibration_pair(shared: &Shared) -> Option<(usize, usize)> {
    // The pinger in the high half of the word, the ponger in the low, each plus one: 0, none.
    let [pinger, ponger] =
        t3dd_base::pair_of_word(shared.calibration_roles.load(Ordering::Acquire));
    let pinger = usize::try_from(pinger.checked_sub(1)?).ok()?;
    let ponger = usize::try_from(ponger.checked_sub(1)?).ok()?;
    Some((pinger, ponger))
}

/// The ponger the worker of `place` throws to, when it is the pinger.
pub(crate) fn pinger_role(shared: &Shared, place: usize) -> Option<usize> {
    let (pinger, ponger) = calibration_pair(shared)?;
    (pinger == place).then_some(ponger)
}

/// The pinger the worker of `place` answers, when it is the ponger.
pub(crate) fn ponger_role(shared: &Shared, place: usize) -> Option<usize> {
    let (pinger, ponger) = calibration_pair(shared)?;
    (ponger == place).then_some(pinger)
}

/// Fixed (structure): two threads, the fewest between which a wake is thrown and a work is
/// shared: the pinger and the ponger of a calibration of the wake, the workers of the frame that
/// share the propagation. One writing, read by the calibration and by `frame_shares_work`.
pub(crate) const CALIBRATION_WORKERS_LEAST: u32 = 2;

#[cfg(test)]
std::thread_local! {
    /// Tests only: the mark a test gives the thread that starts its scheduler, raised when that
    /// start begins to wait for its workers of service — this start's, never another's.
    pub(crate) static START_WAIT_MARK: core::cell::RefCell<Option<Arc<AtomicBool>>> =
        const { core::cell::RefCell::new(None) };
}

#[cfg(test)]
std::thread_local! {
    /// Tests only: the hold a test gives the thread that starts its scheduler, which that
    /// scheduler's waited workers wait on before their first count among the free ones — this
    /// start's, never another's (test (y)).
    pub(crate) static WAITED_HELD_AT_BIRTH: core::cell::RefCell<Option<Arc<AtomicBool>>> =
        const { core::cell::RefCell::new(None) };

    /// Tests only: the hold a test gives the thread that starts its scheduler, which that
    /// scheduler's waited workers wait on in each of their takes, between their count given back
    /// (T1) and their take (T3) — this start's, never another's (test (z)).
    pub(crate) static WAITED_HELD_IN_TAKE_AT_BIRTH: core::cell::RefCell<Option<Arc<AtomicBool>>> =
        const { core::cell::RefCell::new(None) };

    /// Tests only: the class a test gives the thread that starts its scheduler, which that
    /// scheduler's waited workers read back in place of the system's (`WaitedTestHooks::read_back`,
    /// by its rank (`ThreadClass::rank`) plus one; 0: the system's) — so that one born at it
    /// leaves before its turns, this start's, never another's.
    pub(crate) static WAITED_READ_BACK_AT_BIRTH: core::cell::Cell<u8> =
        const { core::cell::Cell::new(0) };
}

#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
std::thread_local! {
    /// Tests only: the hold a test gives the thread that starts its scheduler
    /// (`Shared::service_held_before_class`) — this start's, never another's.
    pub(crate) static SERVICE_HELD_BEFORE_CLASS_AT_BIRTH: core::cell::RefCell<Option<Arc<AtomicBool>>> =
        const { core::cell::RefCell::new(None) };
}

/// A worker of service, waited or not, made what it keeps, before it poses its class: the
/// start that waits for it is woken.
pub(crate) fn service_worker_provisioned(shared: &Shared) {
    shared.service_provisioned.fetch_add(1, Ordering::AcqRel);
    wake_waiter(shared);
}

/// The start waits until its `count` workers of service made what they keep, for
/// `task.service.start_wait_ms` at most: a worker of service then poses a low
/// class, which a loaded machine may keep off the cores for seconds, and what it would make
/// later would be asked of the global heap in the images of a steady state. Past the bound, the
/// start goes on and says so once to the journal; the late worker makes them at the class it
/// was born with, as soon as it runs. A bound of 0 waits for none and says nothing. When the
/// wait ended within its bound, the moment it began: the wait for the waited workers
/// (`wait_for_waited_workers`) takes what is left of the same bound.
fn wait_for_service_workers(shared: &Shared, count: u32) -> Option<Nanos> {
    let bound = shared.rules.service_wait;
    if count == 0 || bound.0 == 0 {
        return None;
    }
    #[cfg(test)]
    START_WAIT_MARK.with_borrow(|mark| {
        if let Some(mark) = mark {
            mark.store(true, Ordering::Release);
        }
    });
    let started = shared.clock.now();
    if wait_within_start_bound(shared, started, || {
        shared.service_provisioned.load(Ordering::Acquire) >= count
    }) {
        return Some(started);
    }
    t3dd_journal::journal!(
        warn,
        crate::CHANNEL,
        t3dd_base::joined_text!(
            "the start of the scheduler did not wait longer for its workers of service: {} of {} made what they keep within ",
            crate::TaskServiceSettings::START_WAIT_MS_NAME,
            " ({} ms); the others make it when the machine lets them run, at the class they were born with, or never if it never does"
        ),
        shared.service_provisioned.load(Ordering::Acquire),
        count,
        bound.0 / t3dd_base::NS_PER_MS
    );
    None
}

/// Once the gate is open, the start waits until its `count` waited workers came into their turns
/// — counted once each, a count that never goes down (`waited_entered`), less those of them that
/// left since (`waited_entered_gone`) —, or left: those still alive at most (`waited_live`); a
/// worker that came then left never stands for one that has not come yet. In what is left of
/// the bound of the wait begun at `started`
/// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`). The first work a person waits
/// for — the preparations of the launch — then finds a waited worker in its turns. Past the
/// bound, the start goes on and says so once to the journal; a waited worker that left is no
/// reason to say anything.
fn wait_for_waited_workers(shared: &Shared, count: u32, started: Nanos) {
    let wanted = || count.min(shared.waited_live.load(Ordering::Acquire));
    // The living read first, then those gone, then those that came: one that leaves counted
    // itself gone before it left the living, and came before it went, so a worker seen gone
    // from the living is seen gone from those that came too.
    let came = || {
        let wanted = wanted();
        let gone = shared.waited_entered_gone.load(Ordering::Acquire);
        let entered = shared.waited_entered.load(Ordering::Acquire);
        entered.saturating_sub(gone) >= wanted
    };
    if count == 0 || wait_within_start_bound(shared, started, came) {
        return;
    }
    t3dd_journal::journal!(
        warn,
        crate::CHANNEL,
        t3dd_base::joined_text!(
            "the start of the scheduler did not wait longer for its waited workers: {} of {} came into their turns within ",
            crate::TaskServiceSettings::START_WAIT_MS_NAME,
            " ({} ms); until they do, the work a person waits for may go to the workers of service, at their class"
        ),
        shared.waited_entered.load(Ordering::Acquire),
        wanted(),
        shared.rules.service_wait.0 / t3dd_base::NS_PER_MS
    );
}

/// Parks the start until `reached`, woken by the workers it waits for (`wake_waiter`), at most
/// until `task.service.start_wait_ms` past `started`. Whether `reached` came in time.
fn wait_within_start_bound(
    shared: &Shared,
    started: Nanos,
    mut reached: impl FnMut() -> bool,
) -> bool {
    let bound = shared.rules.service_wait;
    while !reached() {
        let waited = shared.clock.now().saturating_since(started);
        if waited >= bound {
            return false;
        }
        std::thread::park_timeout(core::time::Duration::from_nanos(bound.0 - waited.0));
    }
    true
}

/// The pinger calibrates, then tells the start.
pub(crate) fn calibrate(shared: &Shared, ponger: usize) {
    calibrate_as_pinger(
        shared,
        &|| super::unpark_participant(shared, ponger),
        &shared.rules,
    );
    #[cfg(test)]
    shared.throttle.hold_calibration_point();
    shared.calibration_roles.store(0, Ordering::Release);
    wake_waiter(shared);
}

/// Whether a session of the performance hint is active: one read.
#[inline]
fn perf_hint_live(shared: &Shared) -> bool {
    shared.perf_hint_state.load(Ordering::Acquire) == PerfHintState::Active.byte()
}

#[cfg(test)]
thread_local! {
    /// The stops of this thread that posed their wait.
    static STOPS_THAT_WAITED: core::cell::Cell<u32> = const { core::cell::Cell::new(0) };
}

/// Parks the calling thread until `done` says so, woken by `wake_waiter`.
fn park_until(mut done: impl FnMut() -> bool) {
    while !done() {
        std::thread::park();
    }
}

impl Scheduler {
    /// Starts the scheduler with the threads of the system (`NativeThreads`).
    ///
    /// # Errors
    ///
    /// `task.setting_out_of_range` for a value outside its declared range or a combination
    /// refused, the configuration left whole; `task.thread_spawn_failed` when a worker cannot
    /// be started; `task.too_many_threads`.
    pub fn start(config: &SchedulerConfig, topology: &CpuTopology) -> Result<Scheduler, TaskError> {
        Self::start_with(config, topology, Box::new(NativeThreads))
    }

    /// Starts the scheduler with the threads `provider` gives (§3.24): off the
    /// frame, it allocates every place now, starts the workers, calibrates the spinning,
    /// then measures the ratio of the levels where the system does not give it.
    ///
    /// # Errors
    ///
    /// `task.setting_out_of_range` for a value outside its declared range or a combination
    /// refused, the configuration left whole; `task.thread_spawn_failed` when a worker cannot
    /// be started; `task.too_many_threads`.
    pub fn start_with(
        config: &SchedulerConfig,
        topology: &CpuTopology,
        provider: Box<dyn ThreadProvider>,
    ) -> Result<Scheduler, TaskError> {
        Self::start_on(config, topology, provider, MonotonicClock::start())
    }

    /// Starts the scheduler as `start_with` does, on `clock`, the clock of its host, which
    /// `Scheduler::clock` gives back: the scheduler, the journal, the conductor and the
    /// registry of a host read one origin.
    ///
    /// # Errors
    ///
    /// As `start_with`.
    pub fn start_on(
        config: &SchedulerConfig,
        topology: &CpuTopology,
        provider: Box<dyn ThreadProvider>,
        clock: MonotonicClock,
    ) -> Result<Scheduler, TaskError> {
        super::check::check_config(config)?;
        // The hook of panics, always, whatever `task.panic.capture_backtrace` says: it counts
        // the panics the frontier of a worker reads (§3.24 « 1 bis »). Once for the process.
        crate::diagnostics::install_panic_hook();
        // Before any thread: no task, however late the first one, builds the site of its zone.
        super::ready_zone_sites();
        let (resolved, participants) = resolve_judged(
            config,
            &config.worker_rules,
            topology,
            0,
            provider.max_threads(),
            None,
        )?;
        let counts = resolved.counts;
        // The participants judged are taken as they are: nothing raises them. The waited workers
        // asked each hold a place of their own beside them (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`), as
        // the places kept below: never one the rule of the numbers gives to the two families.
        let families = participants as usize + config.waited_workers as usize;
        // The places of the helpers of preparation, after them: two sets of the most helpers
        // `task.preparation.max_helpers` asks, `P` at least — none where no thread can be made.
        let helpers_per_set = if provider.max_threads() == 0 {
            0
        } else {
            let hardware = crate::preparation::hardware_threads_permitted(topology);
            match config.preparation.max_helpers {
                Count::Auto => hardware,
                Count::Set(most) => most.max(hardware),
            }
            .min(crate::commands::PREPARATION_HELPERS_MOST) as usize
        };
        let workers = families + crate::preparation::HELPER_SETS * helpers_per_set;
        // The workers, the attached threads, then the places kept for the conductor's player and
        // the timekeeper.
        let places = workers
            + config.attached_participants_max as usize
            + crate::commands::KEPT_PLACES as usize;
        // The participants the reserves count, the count the registry reads too.
        let reserved =
            crate::commands::reserve_participants(participants, config.attached_participants_max);
        // The policy of the arenas, read once for the lock of its writers and for its words.
        let policy = arena_policy(config);
        let account = declare_account("task.arena").map_err(|_| TaskError::AccountsFull)?;
        let arena_initial_bytes = config.arena_initial_bytes.unwrap_or_else(|| {
            usize::try_from(arena_initial_rule(
                topology.page_bytes(),
                DEFAULT_ARENA_INITIAL_PAGES,
            ))
            .unwrap_or(usize::MAX)
        });
        let domains = topology.domains().len().max(1);
        // The table of the lanes first: the reserves of the jobs are sized on its bound.
        let lanes = crate::lane::LaneTable::new(&config.lanes);
        let lane_cases = lanes.cases();
        let perf_hint_slots = perf_hint_queue_slots(config);
        // A place of a job of a command per participant that may run one: never a helper of
        // preparation, which takes the steps of preparation alone.
        let jobs = crate::job::JobTable::new(
            &config.jobs,
            places - crate::preparation::HELPER_SETS * helpers_per_set,
            reserved,
            lane_cases,
        );
        let boxed_slots = per_place(
            config.boxed_task_slots,
            reserved,
            config.global_queue_rule,
            crate::commands::TaskSettings::BOXED_TASK_SLOTS_RANGE,
        );
        let shared = Arc::new(Shared {
            clock,
            provider,
            slots: (0..places)
                .map(|_| ParticipantSlot::new(config.local_queue_slots))
                .collect(),
            worker_places: workers,
            family_places: families,
            waited_places: config.waited_workers as usize,
            preparation: crate::preparation::PreparationState::new(
                &config.preparation,
                topology,
                families,
                helpers_per_set,
            ),
            band_masks: core::array::from_fn(|_| ParticipantMask::new(places)),
            domain_masks: (0..domains).map(|_| ParticipantMask::new(places)).collect(),
            globals: GlobalQueues::new(
                per_place(
                    config.global_queue_slots,
                    reserved,
                    config.global_queue_rule,
                    crate::commands::TaskSettings::GLOBAL_QUEUE_SLOTS_RANGE,
                ),
                waited_shelf_slots(&jobs, boxed_slots),
                // One token per place of the table of the jobs at a time: never full.
                NonZeroUsize::new(jobs.place_count()).unwrap_or(NonZeroUsize::MIN),
            ),
            pool: TaskPool::new(
                per_place(
                    config.fixed_task_slots,
                    reserved,
                    config.fixed_task_rule,
                    crate::commands::TaskSettings::FIXED_TASK_SLOTS_RANGE,
                ),
                boxed_slots,
            ),
            sleep: Sleep::new(places),
            tunables: Tunables {
                spin_ns: core::array::from_fn(|_| AtomicU64::new(0)),
                spin_ratio: core::array::from_fn(|_| AtomicU64::new(0)),
                spin_max_fraction: AtomicU64::new(0),
                steal_retries: AtomicU32::new(0),
                max_searching: core::array::from_fn(|_| AtomicU32::new(1)),
                service_helps: AtomicBool::new(false),
                tail_fast_only: AtomicBool::new(false),
                domain_first: AtomicBool::new(false),
                frame_helps_background: AtomicBool::new(true),
                wake_count: AtomicU32::new(1),
                batch_fraction: AtomicU64::new(0),
                step_fraction: AtomicU64::new(0),
                batch_budget_ns: AtomicU64::new(0),
                step_budget_ns: AtomicU64::new(0),
                // No period given: unknown (0), and the budgets that are fractions of it do
                // not apply until the conductor gives one.
                frame_period_ns: AtomicU64::new(
                    config.initial_frame_period.map_or(0, |period| period.0),
                ),
                counters: AtomicBool::new(true),
                perf_hint: AtomicBool::new(false),
                max_blocking: AtomicU32::new(1),
                max_dedicated: AtomicU32::new(0),
                class: core::array::from_fn(|_| AtomicU8::new(0)),
                attached_class: AtomicU8::new(0),
                timekeeper_class: AtomicU8::new(0),
                waited_classes: AtomicU64::new(0),
                wanted_waited: AtomicU32::new(0),
                waited_budget_ns: AtomicU64::new(0),
                class_epoch: AtomicU64::new(0),
                placement: AtomicU8::new(0),
                placement_epoch: AtomicU64::new(0),
                wanted: core::array::from_fn(|_| AtomicU32::new(0)),
                spins_before_yield: AtomicU32::new(config.spins_before_yield),
                same_level_ratio: AtomicU64::new(0),
            },
            // Workers and attached threads with their places, the conductors, and the most
            // dedicated threads the setting admits.
            threads: ThreadRegistry::new(
                places * usize::try_from(config.threads_per_place).unwrap_or(usize::MAX)
                    + most_dedicated_threads(),
            ),
            throttle: Throttle::new(config.throttle, places),
            perf_hint: {
                let session = BoundedQueue::new(NonZeroUsize::MIN);
                let _ = session.push(PerfHintSession::empty(workers));
                session
            },
            perf_hint_inbox: BoundedQueue::new(perf_hint_slots),
            perf_hint_wake_at: perf_hint_wake_at(
                perf_hint_slots,
                config.perf_hint_wake_fill_fraction,
            ),
            perf_hint_sink: BoundedQueue::new(NonZeroUsize::MIN),
            perf_hint_switch: AtomicBool::new(false),
            perf_hint_state: AtomicU8::new(PerfHintState::Absent.byte()),
            stage_epoch: CacheAligned(AtomicU64::new(0)),
            runs_open: CacheAligned(AtomicU32::new(0)),
            running_blocking: CacheAligned(AtomicU32::new(0)),
            waited_free: CacheAligned(AtomicU32::new(0)),
            waited_pending: CacheAligned(core::sync::atomic::AtomicI64::new(0)),
            waited_uncapped_pending: CacheAligned(core::sync::atomic::AtomicI64::new(0)),
            waited_blocking_first: CacheAligned(AtomicBool::new(false)),
            waited_live: AtomicU32::new(0),
            waited_running: CacheAligned(AtomicU32::new(0)),
            waited_entered: AtomicU32::new(0),
            waited_entered_gone: AtomicU32::new(0),
            waited_absence: AtomicU8::new(WaitedAbsence::NoneAsked.byte()),
            applications: AtomicU64::new(0),
            applying: Mutex::new(()),
            loops: Mutex::new(Vec::new()),
            attachments: AtomicU64::new(0),
            waited_refused_in: AtomicU64::new(0),
            waited_growth_waits: AtomicBool::new(false),
            waited_growth_said: AtomicBool::new(false),
            #[cfg(test)]
            waited_test: super::WaitedTestHooks {
                hold_before_turns: WAITED_HELD_AT_BIRTH.with_borrow(Clone::clone),
                hold_in_take_given: WAITED_HELD_IN_TAKE_AT_BIRTH.with_borrow(Clone::clone),
                read_back: AtomicU8::new(WAITED_READ_BACK_AT_BIRTH.get()),
                ..super::WaitedTestHooks::default()
            },
            #[cfg(test)]
            class_test: super::ClassTestHooks::default(),
            #[cfg(any(test, all(feature = "test-support", debug_assertions)))]
            service_held_before_class: SERVICE_HELD_BEFORE_CLASS_AT_BIRTH.with_borrow(Clone::clone),
            stopping: AtomicBool::new(false),
            live_workers: AtomicU32::new(0),
            gate_open: AtomicBool::new(false),
            // The starting thread waits for its workers until the start ends.
            waiter: Mutex::new(Some(std::thread::current())),
            waiter_waits: AtomicBool::new(true),
            main_participant: AtomicU64::new(0),
            account,
            arena_initial_bytes,
            arena_policy: Mutex::new(policy),
            arena_words: super::arena_words::ArenaPolicyWords::new(policy),
            worker_rules: config.worker_rules,
            creation: Mutex::new(creation_rules(config)),
            topology: Mutex::new(topology.clone()),
            plan: Mutex::new(resolved.plan.clone()),
            clock_resolution: config.clock_resolution,
            ready: AtomicU32::new(0),
            service_provisioned: AtomicU32::new(0),
            calibration_roles: AtomicU64::new(0),
            rules: StartRules {
                round_trips: config.spin_round_trips,
                max_dispersion: config.spin_max_dispersion,
                fallback_percentile: config.spin_fallback_percentile,
                max_duration: config.spin_calibration_max,
                rest: NanoDuration::from_micros(u64::from(config.spin_calibration_rest_us)),
                service_wait: config.service_start_wait,
            },
            graphs: crate::graph::GraphRuntime::new(&config.graph, places),
            lanes,
            timers: crate::timer::TimerTable::new(&config.timers),
            jobs,
            signals: crate::diagnostics::TaskSignals::new(config, places),
            priming: crate::priming::PrimingTable::new(config.priming_max_entries),
        });
        // The start is the first application: numbered before its classes are written.
        let application = shared.begin_application();
        tune(&shared.tunables, config, &resolved, application);
        // The class of service the set of the screen of loading follows, as resolved at the
        // start: the first application that changes it renews that set.
        crate::preparation::note_service_class(&shared);
        crate::preparation::hold_this(&shared);
        refresh_budgets(&shared);
        shared.throttle.refresh_factor(&shared);
        let scheduler = Scheduler {
            shared,
            stopped: AtomicBool::new(false),
            stop_waited: AtomicBool::new(false),
            last_stacks_written: AtomicBool::new(false),
        };
        for (family, size) in [
            (Family::Frame, counts.frame),
            (Family::Service, counts.service),
        ] {
            if let Err(error) = scheduler.control().grow(family, size, &resolved) {
                // The start ends here, the waiter of its own wait: it takes it off, as a stop
                // that posed its wait does, so that the stop of the drop that follows waits for
                // the workers it started.
                end_wait::<Hardware>(true, &scheduler.shared.waiter_waits);
                return Err(error);
            }
            set_wanted(&scheduler.shared.tunables, family, size, config);
        }
        scheduler.control().apply_waited(&resolved, application);
        // The start ended: nobody waits until the stop. Written as the guard falls, after the
        // calibration — the same one write on the return — and on the unwinding of a panic of
        // the calibration too, before the scheduler falls: the stop of that fall then waits for
        // the workers it started, as after a failed `grow`.
        let start_wait = StartWait(&scheduler.shared.waiter_waits);
        scheduler.calibrate_at_start();
        drop(start_wait);
        Ok(scheduler)
    }

    /// Opens the gate of the workers, calibrates the spinning on two of them, then — after
    /// it, never with it — calibrates the loop of the probe and measures the ratio of the
    /// levels with every worker and this thread. A start that may not wait leaves the loop and
    /// the measure to its workers of frame at rest, after the spinning.
    fn calibrate_at_start(&self) {
        let shared = &self.shared;
        // The workers of frame calibrate the spinning. A worker of service is waited for until
        // it made what it keeps, before its low class, `task.service.start_wait_ms` at most;
        // it joins the measure if it comes in time. A waited worker passes the
        // gate and joins no measure.
        // Their places are taken before their threads are made: read once, here.
        let workers: Vec<usize> = (0..shared.worker_places)
            .filter(|place| shared.slots[*place].occupant() != Occupant::Free)
            .collect();
        let joining = workers
            .iter()
            .filter(|place| shared.slots[**place].occupant() != Occupant::WaitedWorker)
            .count();
        // The spinning is calibrated between two workers of frame: never one of a low class,
        // which the start would wait for as long as a loaded machine keeps it off the cores.
        let frame: Vec<usize> = workers
            .iter()
            .copied()
            .filter(|place| shared.slots[*place].occupant() == Occupant::FrameWorker)
            .collect();
        let started = t3dd_base::saturated_u32(frame.len());
        // The start waits as any wait of the scheduler: never inside a task nor on a worker,
        // where it waits for none of its workers and leaves the calibration and the measure to
        // them, at rest.
        let may_block = shared.provider.caller_may_block();
        let refused = may_block && super::caller::refuse_wait(None).is_err();
        let may_wait = may_block && !refused;
        let mut service_wait = None;
        if may_wait {
            park_until(|| shared.ready.load(Ordering::Acquire) >= started);
            let service = workers
                .iter()
                .filter(|place| {
                    matches!(
                        shared.slots[**place].occupant(),
                        Occupant::ServiceWorker | Occupant::WaitedWorker
                    )
                })
                .count();
            service_wait = wait_for_service_workers(shared, t3dd_base::saturated_u32(service));
        }
        let calibrating = started >= CALIBRATION_WORKERS_LEAST && shared.rules.round_trips > 0;
        if let [pinger, ponger, ..] = frame[..]
            && calibrating
        {
            let roles = t3dd_base::word_of_pair([
                t3dd_base::saturated_u32(pinger + 1),
                t3dd_base::saturated_u32(ponger + 1),
            ]);
            shared.calibration_roles.store(roles, Ordering::Release);
        }
        shared.gate_open.store(true, Ordering::Release);
        for place in &workers {
            super::unpark_participant(shared, *place);
        }
        if let Some(wait_began) = service_wait {
            // The waited workers: those of `workers` that join no measure.
            let waited = workers.len().saturating_sub(joining);
            wait_for_waited_workers(shared, t3dd_base::saturated_u32(waited), wait_began);
        }
        if calibrating && may_wait {
            park_until(|| shared.calibration_roles.load(Ordering::Acquire) == 0);
        }
        // The cost of a wake is a property of the machine: without two workers of the frame, it
        // is calibrated between two threads made for it, which the start waits for and joins.
        // A start that may not wait calibrates none, nor a configuration made by hand with no
        // round trip (the setting asks at least some); a calibration waited for
        // that measured nothing gives none either, and is not tried again: what reads it stays
        // in series, said once. A calibration of the workers not waited for ends later.
        if !calibrating && shared.rules.round_trips > 0 && may_wait {
            crate::sleep::calibrate_on_threads_of_its_own(shared);
        }
        if (!calibrating || may_wait) && shared.sleep.wake_cost().0 == 0 {
            t3dd_journal::journal!(
                info,
                crate::CHANNEL,
                "the wake is not calibrated (a start that may not wait, no thread to calibrate on, a calibration that measured nothing, or a configuration made by hand with no round trip): what is shared among the workers of the frame, as the propagation of the placement, stays in series"
            );
        }
        if may_wait || frame.is_empty() {
            shared.throttle.calibrate_length(shared);
        } else {
            // Not waited for, the spinning may be calibrated now between two workers of frame:
            // the loop of the probe is calibrated after it, by one of them at rest, never with
            // it, nor on this thread. The probe off, nothing is asked: a probe turned on later
            // is calibrated by the settings that turn it on.
            shared.throttle.ask_length();
        }
        shared.throttle.refresh_factor(shared);
        shared.throttle.reserve_places();
        if refused {
            t3dd_journal::journal!(
                info,
                crate::CHANNEL,
                "the scheduler starts from a task or on a worker: it waits for none of its workers; the spinning and the loop of the probe are calibrated and the ratio of the levels measured later, at rest"
            );
        }
        if workers.is_empty() {
            return;
        }
        if !may_wait {
            // Asked, never played here: a worker of frame at rest launches it once the
            // calibration of the spinning ended, never with it.
            shared.throttle.ask_measure(shared);
        } else if shared.throttle.measure_needed(shared) {
            let wanted = level_ratio_participants(&shared.topology.locked()).count;
            let joining = t3dd_base::saturated_u32(joining + 1);
            // This thread reads the measure itself: never a worker of a low class kept off the
            // cores of a loaded machine, which would hold the start.
            shared.throttle.start_reads(true);
            if shared.throttle.launch_measure(shared, wanted.min(joining))
                && let Some(epoch) = shared.throttle.measure_epoch()
            {
                shared.throttle.join_measure(shared, epoch);
                shared.throttle.wait_measure(shared);
            }
            shared.throttle.start_reads(false);
        }
    }

    /// Takes new settings or a new topology (§3.15, from `settings_changed`): what
    /// [`SchedulerControl::apply`] does, on this scheduler. Off the frame.
    ///
    /// # Errors
    ///
    /// Those of [`SchedulerControl::apply`].
    pub fn apply(
        &self,
        config: &SchedulerConfig,
        topology: &CpuTopology,
    ) -> Result<ApplyReport, TaskError> {
        self.control().apply(config, topology)
    }

    /// A handle that applies new settings or a new topology to this scheduler from a job of
    /// the background, never from the cycle of the conductor: a clone of its shared state.
    pub fn control(&self) -> SchedulerControl {
        SchedulerControl::of(&self.shared)
    }

    /// The period of the image aimed at (from the conductor,
    /// docs/specs/P1-coeur-du-moteur/002-boucle-d-image/002-architecture-conducteur-et-lots.md
    /// §3.5): the budgets of a batch and of a background step, and the cap of the spinning, are
    /// fractions of it.
    pub fn set_target_frame_period(&self, period: NanoDuration) {
        let shared = &self.shared;
        let before = shared
            .tunables
            .frame_period_ns
            .swap(period.0, Ordering::Relaxed);
        refresh_budgets(shared);
        if perf_hint_live(shared) {
            // Full, the target is dropped: the next one carries the period. A new period is
            // rare: the owner is woken to pass it on at once.
            let _ = shared
                .perf_hint_inbox
                .push(PerfHintMessage::Target(period.0));
            wake_one_after_write(shared, Family::Service, 0);
        } else if before == 0 && period.0 != 0 && shared.tunables.perf_hint.load(Ordering::Acquire)
        {
            // The first period known: the session that waited for it opens, with it as its
            // target, at the next rest of its owner.
            shared.perf_hint_switch.store(true, Ordering::Release);
            wake_one_after_write(shared, Family::Service, 0);
        }
    }

    /// The budget of a batch and of a background step now.
    pub fn budgets(&self) -> (NanoDuration, NanoDuration) {
        let tunables = &self.shared.tunables;
        (
            NanoDuration(tunables.batch_budget_ns.load(Ordering::Relaxed)),
            NanoDuration(tunables.step_budget_ns.load(Ordering::Relaxed)),
        )
    }

    /// The spinning of each family before sleep now.
    pub fn spin_before_sleep(&self, family: Family) -> NanoDuration {
        NanoDuration(self.shared.tunables.spin_ns[family.rank()].load(Ordering::Relaxed))
    }

    /// The numbers of workers applied.
    pub fn worker_counts(&self) -> WorkerCounts {
        counts_of(&self.shared)
    }

    /// The arena of each worker, by place, as its worker published it at the end of its last
    /// stage or as it went to rest: relaxed reads of three counts, no worker is asked anything.
    pub fn arena_list(&self) -> impl Iterator<Item = WorkerArenaCounts> + '_ {
        self.shared
            .slots
            .iter()
            .enumerate()
            .filter(|(_, slot)| slot.occupant().family().is_some())
            .map(|(place, slot)| WorkerArenaCounts {
                participant: ParticipantIndex(place),
                capacity_bytes: slot.state.arena_capacity.load(Ordering::Relaxed),
                high_water_bytes: slot.state.arena_high_water.load(Ordering::Relaxed),
                resets: slot.state.arena_resets.load(Ordering::Relaxed),
            })
    }

    /// The cost of one wake, calibrated at start: the value the wait before sleeping already
    /// uses, one atomic read. `None` while the calibration has not given it (none read
    /// before it ran, and none with fewer than two workers to throw the ball).
    pub fn wake_cost(&self) -> Option<NanoDuration> {
        let cost = self.shared.sleep.wake_cost();
        (cost.0 > 0).then_some(cost)
    }

    /// Whether the workers of the frame can share work between them: two of them or more. With
    /// fewer, what is shared among them stays in series.
    pub fn frame_shares_work(&self) -> bool {
        Self::shares_work(self.frame_workers())
    }

    /// Whether `workers` workers of the frame can share work between them: two or more. The one
    /// threshold, for a reader that already holds the number.
    pub const fn shares_work(workers: u32) -> bool {
        workers >= CALIBRATION_WORKERS_LEAST
    }

    /// The workers of the frame the settings in force ask, as the last application applied
    /// them: one relaxed read, for what follows them at each cycle.
    pub fn frame_workers(&self) -> u32 {
        self.shared.family_size(Family::Frame)
    }

    /// The places of participants: what a `WorkerLocal` holds one cell for.
    pub fn participant_slots(&self) -> usize {
        self.shared.participant_count()
    }

    /// Attaches the calling thread (§3.11), with its role and whether it occupies a core
    /// during the frame: its class is posed and read back; a `Main` or a `Participant` gets
    /// a place, an arena and an inbox.
    ///
    /// # Errors
    ///
    /// `task.too_many_threads` when every place of attached thread is taken;
    /// `task.wait_inside_task` from inside a task, `task.wait_on_worker` on a worker outside a
    /// task: at once, nothing taken.
    pub fn attach_current_thread(
        &self,
        role: AttachedRole,
        occupancy: CoreOccupancy,
    ) -> Result<AttachedThread, TaskError> {
        attach(&self.shared, role, occupancy)
    }

    /// Attaches the calling thread, that of a loop — the conductor, attached a second time, or the
    /// loop of a host without a track — as a `Participant` named `name`, to play
    /// what has no worker (`002-boucle-d-image` A34): on the place of participant kept for it, out
    /// of the count of `task.attached_participants_max`, so that a conductor without a worker of a family always finds one; that place taken (a
    /// second conductor on the same scheduler), on a place of the attached threads. The class of
    /// the thread is left as it is.
    ///
    /// # Errors
    ///
    /// Those of `attach_current_thread`: `task.too_many_threads` once the place kept and every
    /// place of attached thread are taken.
    pub fn attach_conductor_player(
        &self,
        name: &'static str,
        occupancy: CoreOccupancy,
    ) -> Result<AttachedThread, TaskError> {
        attach_player(&self.shared, name, occupancy)
    }

    /// Starts a dedicated thread (§3.11, §3.23), through the provider.
    ///
    /// # Errors
    ///
    /// `task.too_many_threads` past `task.max_dedicated_threads`; `task.thread_spawn_failed`.
    pub fn spawn_dedicated(
        &self,
        spec: DedicatedSpec,
        body: Box<dyn FnOnce(&DedicatedContext) + Send>,
    ) -> Result<DedicatedThread, TaskError> {
        crate::threads::spawn_dedicated(&self.shared, spec, body)
    }

    /// Opens a window of preparation of `kind`: while one is open, the steps of preparation are
    /// taken by the workers of service and by the helpers of preparation, every hardware thread at
    /// the screen of loading. A second opening during an open window counts one more on the same
    /// window, the strictest kind winning; the window closes with its last value. Off the frame:
    /// the first opening may make threads.
    pub fn open_preparation_window(&self, kind: WindowKind) -> PreparationWindow {
        crate::preparation::open_window(&self.shared, kind)
    }

    /// The creations that may run together now: `min(s + H, M)`, one
    /// atomic read per term.
    pub fn preparation_width(&self) -> u32 {
        crate::preparation::width(&self.shared)
    }

    /// Posts a task of fixed payload from a thread that does not participate: on the global
    /// shelf of its band, refused when full.
    ///
    /// # Errors
    ///
    /// `task.pool_full`, `task.queue_full`.
    pub fn spawn_fixed(
        &self,
        kind: &'static TaskKind,
        payload: TaskPayload,
        band: Band,
    ) -> Result<(), TaskError> {
        post_fixed_outside(&self.shared, kind, payload, band)
    }

    /// Posts a task of fixed payload in the inbox of the attached thread `to`: it runs it
    /// at its service point. No place is kept for it: a full inbox refuses.
    ///
    /// # Errors
    ///
    /// `task.pool_full`, `task.inbox_full`, `task.bound_thread_gone` (the thread left).
    pub fn spawn_fixed_to(
        &self,
        to: AttachedId,
        kind: &'static TaskKind,
        payload: TaskPayload,
        band: Band,
    ) -> Result<(), TaskError> {
        post_to_inbox(
            &self.shared,
            to.place,
            Some(to.attachment.get()),
            PooledTask::Fixed { kind, payload },
            band,
        )
        .map(drop)
    }

    /// Posts a boxed task (§3.5): off the frame only, it was allocated by its caller.
    ///
    /// # Errors
    ///
    /// `task.blocking_in_frame_band`, `task.blocking_without_worker`, `task.pool_full`,
    /// `task.queue_full`.
    pub fn spawn_boxed(
        &self,
        band: Band,
        traits: TaskTraits,
        body: BoxedBody,
    ) -> Result<TaskHandle, TaskError> {
        let placed = post(
            &self.shared,
            PooledTask::Boxed(body),
            band,
            traits,
            Poster::Outside,
        )?;
        match placed {
            Placed::Queued(posted) | Placed::RunNow(posted) => Ok(TaskHandle { posted }),
        }
    }

    /// Whether the task of `handle` finished.
    pub fn is_finished(&self, handle: TaskHandle) -> bool {
        self.shared.pool.is_finished(handle.posted)
    }

    /// Cancels the task of `handle`: it reads it by `TaskContext::is_cancelled` between two
    /// steps; never interrupted.
    pub fn cancel(&self, handle: TaskHandle) {
        self.shared.pool.cancel(handle.posted);
    }

    /// Wakes up to `count` sleepers of `family` ahead of a frame (§3.9).
    pub fn prewake(&self, family: Family, count: u32) {
        prewake(&self.shared, family, count);
    }

    /// The keeper of time (§3.9): at `at`, the service worker that sleeps last wakes and runs
    /// `kind` in the band `Service`; without workers of service, the attached participant runs it
    /// at its pump. A newer setting replaces it. Through the table of the timers, a timer of one
    /// due and no tolerance in its case of its own.
    pub fn wake_service_at(&self, at: Nanos, kind: &'static TaskKind, payload: TaskPayload) {
        crate::timer::set_service_deadline(&self.shared, at, kind, payload, None);
    }

    /// Clears the deadline `wake_service_at` set.
    pub fn clear_service_deadline(&self) {
        crate::timer::clear_service_deadline(&self.shared, None);
    }

    /// The runner of the background jobs of the commands, given to
    /// `Registry::set_runner`: it holds the registry weakly, never owns it.
    pub fn job_runner(&self, registry: Weak<t3dd_command::Registry>) -> JobRunner {
        JobRunner::new(Arc::clone(&self.shared), registry)
    }

    /// What starts the jobs in steps of the engine.
    pub fn job_spawner(&self) -> JobSpawner {
        JobSpawner::new(Arc::clone(&self.shared))
    }

    /// What opens, off the frame, what a background work keeps beyond its end — lanes,
    /// dedicated threads, tasks of fixed payload, timers — handed to the works the owner of
    /// the scheduler chooses (the preparations of the modules).
    pub fn task_opener(&self) -> TaskOpener {
        TaskOpener::new(&self.shared)
    }

    /// The state of energy: at start and at each change of the facts
    /// `power.low_power_mode` and `power.thermal_state`. The jobs of priority `Background`
    /// pause while it asks so.
    pub fn set_energy_state(&self, state: &EnergyState) {
        crate::job::set_energy_state(&self.shared, state);
    }

    /// The host stops: the jobs of priority `Background` paused for the energy go on, and none
    /// pauses for it any more, so that the stop never waits for a job that would not run — the
    /// write of a file of the player is one.
    pub fn lift_energy_pause_for_the_stop(&self) {
        crate::job::lift_pause_for_the_stop(&self.shared);
    }

    /// Opens a lane (§3.14): off the frame, it allocates the queue of the lane.
    ///
    /// # Errors
    ///
    /// `task.lane_table_full`, `task.lane_too_large`, `task.stopping`.
    pub fn open_lane(&self, spec: LaneSpec) -> Result<Lane, TaskError> {
        crate::lane::open_lane(&self.shared, spec)
    }

    /// The lanes open (`task.lane.list`). Off the frame: it allocates.
    pub fn lane_list(&self) -> Vec<LaneReading> {
        crate::lane::lane_list(&self.shared)
    }

    /// Arms a timer (§3.12). Off the frame.
    ///
    /// # Errors
    ///
    /// `task.timer_table_full`, `task.stopping`.
    pub fn arm_timer(&self, spec: TimerSpec) -> Result<TimerHandle, TaskError> {
        crate::timer::arm_timer(&self.shared, spec, None)
    }

    /// Disarms a timer: after the return no departure begins; one that runs ends. Whether it
    /// was armed.
    pub fn disarm_timer(&self, timer: TimerHandle) -> bool {
        crate::timer::disarm_timer(&self.shared, timer, None)
    }

    /// Changes the period of a timer, from its next due on. Whether it is armed; refused once
    /// the stop is written.
    pub fn retime_timer(&self, timer: TimerHandle, period: NanoDuration) -> bool {
        crate::timer::retime_timer(&self.shared, timer, period, None)
    }

    /// The timers armed (`task.timer.list`). Off the frame: it allocates.
    pub fn timer_list(&self) -> Vec<TimerReading> {
        crate::timer::timer_list(&self.shared)
    }

    /// The clock of the scheduler.
    pub fn clock(&self) -> MonotonicClock {
        self.shared.clock
    }

    /// Plugs the sink of the performance hint (§3.23): it goes to the owner of the
    /// session, the keeper of time, which closes the old sink and opens the new one for the
    /// frame workers, with the period aimed at, at its next rest (this call wakes it);
    /// `task.perf_hint` off keeps it shut. Without a worker of service, the attached
    /// participant serves it at its pump or its wait.
    pub fn set_perf_hint(&self, mut sink: Box<dyn PerfHintSink>) {
        let shared = &self.shared;
        // Its place holds one sink: a newer one replaces the one the owner has not taken
        // yet, which was never opened. The caller never serves the session itself.
        while let Err(back) = shared.perf_hint_sink.push(sink) {
            sink = back;
            drop(shared.perf_hint_sink.pop());
        }
        wake_one_after_write(shared, Family::Service, 0);
    }

    /// The real duration of a lot (reported by the port of end): posted to the owner of the
    /// session, which passes it on at its next rest; the empty sink costs one test, and a full
    /// queue drops the report. The owner is woken for them only when its queue is half full:
    /// never a wake per lot.
    #[inline]
    pub fn report_lot_duration(&self, work: NanoDuration) {
        let shared = &self.shared;
        if perf_hint_live(shared) {
            let _ = shared.perf_hint_inbox.push(PerfHintMessage::Actual(work.0));
            if shared.perf_hint_inbox.len() >= shared.perf_hint_wake_at {
                wake_one_after_write(shared, Family::Service, 0);
            }
        }
    }

    /// Opens a run of a frame band: the probe waits while one is open (the graphs open and
    /// close their runs; a conductor may open one around its own work).
    pub fn open_frame_run(&self) {
        self.shared.runs_open.fetch_add(1, Ordering::AcqRel);
    }

    /// Closes a run opened by `open_frame_run`: the last one closed lets the frame workers
    /// take the background work that waits for them, and wakes one.
    pub fn close_frame_run(&self) {
        close_frame_run(&self.shared);
    }

    /// Ends the stage: each participant resets its arena before its next task (§3.16).
    pub fn advance_stage(&self) {
        self.shared.stage_epoch.fetch_add(1, Ordering::AcqRel);
    }

    /// What the speed probe says now (`cpu.throttled`, its ratio, its age).
    pub fn throttle_reading(&self) -> ThrottleReading {
        self.shared.throttle.reading(&self.shared)
    }

    /// The threads of the scheduler (`task.thread.list`). Off the frame: it allocates.
    pub fn thread_list(&self) -> Vec<ThreadRecord> {
        self.shared.threads.list()
    }

    /// Back to zero, every counter (`task.counter.clear`).
    pub fn clear_counters(&self) {
        for slot in self.shared.slots.iter() {
            slot.counters.clear();
        }
    }

    /// The state of the scheduler (`task.status`). Off the frame: it allocates.
    pub fn status(&self) -> SchedulerStatus {
        let shared = &self.shared;
        let mut counters = [0_u64; Counter::ALL.len()];
        let mut inbox_waiting = 0;
        for slot in shared.slots.iter() {
            for (at, counter) in Counter::ALL.iter().enumerate() {
                counters[at] += slot.counters.get(*counter);
            }
            if let Ok(inbox) = slot.inbox.try_borrow()
                && let Some(queues) = inbox.as_ref()
            {
                inbox_waiting += queues.iter().map(BoundedQueue::len).sum::<usize>();
            }
        }
        let level = shared.throttle.level_report();
        let [worker_panics_application, worker_panics_engine] = shared.signals.all_worker_panics();
        SchedulerStatus {
            counts: self.worker_counts(),
            live_workers: shared.live_workers.load(Ordering::Acquire),
            asleep: Family::ALL.map(|family| shared.sleep.sleepers[family.rank()].count()),
            searching: Family::ALL.map(|family| shared.sleep.searching(family)),
            counters,
            pool_in_use: shared.pool.in_use(),
            pool_capacity: shared.pool.capacity(),
            global_queue_slots: shared.globals.capacity(),
            participant_places: shared.participant_count(),
            perf_hint: PerfHintState::from_u8(shared.perf_hint_state.load(Ordering::Acquire)),
            calibration: CalibrationReport {
                spin: shared
                    .sleep
                    .calibration
                    .try_borrow()
                    .ok()
                    .and_then(|report| *report),
                level,
            },
            throttle: shared.throttle.reading(shared),
            occupied_units: shared.threads.occupying(),
            counters_on: shared.counting(),
            worker_panics_application,
            worker_panics_engine,
            graph_spill_growths: shared.graphs.spill_growths.load(Ordering::Relaxed),
            graph_tail_handoffs: shared.graphs.tail_handoffs.load(Ordering::Relaxed),
            graph_retire_panics: shared.graphs.retire_panics.load(Ordering::Relaxed),
            inbox_waiting,
            jobs: shared.jobs.status(),
            timers: shared.timers.status(),
        }
    }

    /// The local queue of a participant, in slots.
    pub fn local_queue_slots(&self) -> usize {
        self.shared
            .slots
            .first()
            .map_or(0, |slot| slot.queues[0].capacity())
    }

    /// Stops the workers: each finishes its task and leaves. When the calling thread may
    /// block, the call waits for every task under way and for every worker of frame to leave;
    /// it does not wait for a worker of service at rest — asleep, not begun, or woken and not
    /// at work yet — which a loaded machine may keep off the cores for long: it leaves at the
    /// first core it gets, having run nothing more — no task, no deadline it kept, no call to
    /// the sink of the performance hint, no measure — and
    /// `StopReport::workers_left` counts it. The jobs in steps and the boxed tasks still
    /// queued are dropped by the stop, never run; the jobs of the commands still queued go back to
    /// their registry (`Registry::keep_job_of_a_stopped_runner`); the other tasks still queued,
    /// which hold only words, go with the last holder of the scheduler's state.
    ///
    /// Asked inside a task or on a worker — of this scheduler or another —, the stop never
    /// waits for itself: it waits for no worker, returns at once, and `workers_left` counts each
    /// worker still in place, the calling thread included when it is one; each leaves by its
    /// own way at its next turn. Dropping the last handle of the scheduler stops it the same way.
    pub fn stop(self) -> StopReport {
        self.stop_here()
    }

    /// Stops the scheduler from the calling thread, whatever other handles of it live: writes
    /// the stop — again, if another thread wrote it — then, when this thread may wait, wakes the
    /// workers and waits as `stop` does, even when another thread that did not wait wrote the
    /// stop before; then drops what the stop drops. One thread waits at a time: a second call
    /// during a wait returns its report at once. The drop of the scheduler after a stop that
    /// waited has nothing left to do; after one that could not wait — from a task or a worker —,
    /// it stops again, and waits when its thread may block.
    pub fn stop_here(&self) -> StopReport {
        let shared = &self.shared;
        // The stop never waits for itself: inside a task or on a worker, it waits for nobody,
        // as no wait of the scheduler is ever served there.
        let may_block = shared.provider.caller_may_block();
        let refused = may_block && super::caller::refuse_wait(None).is_err();
        let waits = may_block && !refused && begin_waiting(shared);
        #[cfg(test)]
        if waits {
            STOPS_THAT_WAITED.with(|count| count.set(count.get() + 1));
        }
        // Each call writes the stop before its first look, not the first alone: a stop that
        // waits behind a first one kept off the cores between its turn and its write would else
        // leave a worker of service seen at rest, which goes back to work not seeing the stop.
        // Written again, it changes nothing.
        write_stop::<Hardware>(&shared.stopping);
        // The timekeeper sees the stop and leaves.
        crate::sleep::wake_timekeeper(shared);
        let first = !self.stopped.swap(true, Ordering::AcqRel);
        if first {
            // After the stop and its barrier: the priming tasks leave the table.
            crate::priming::clear(shared);
            shared.gate_open.store(true, Ordering::Release);
        }
        // The first look, before the wakes below: a worker of service woken first would take
        // its mark off, and be waited for until it leaves.
        let left = waits.then(|| {
            let mut left = vec![false; shared.worker_places];
            look_at_workers(shared, &mut left);
            left
        });
        // A stop that waits wakes the workers itself, even behind a first one: that one may be
        // kept off the cores before its wakes, and the wait would hang on it. Woken twice, a
        // worker sees the same stop.
        if first || waits {
            wake_all(shared);
            crate::preparation::stop(shared);
            for place in 0..shared.worker_places {
                super::unpark_participant(shared, place);
            }
        }
        if let Some(mut left) = left {
            // Each wake looks again: a worker of service at work is waited for until its task
            // ends — it then poses its mark, lets its hold of life go and wakes this thread —,
            // not until it leaves.
            // The thread of the timekeeper too, woken by the stop: until its last act, its place
            // given back and its listing with it.
            wait_for_workers(shared, &mut left);
            self.stop_waited.store(true, Ordering::Release);
            crate::preparation::after_stop();
            // Its wait ended, the stop frees here, on its own thread, the bodies retired the
            // task of retirement had not freed yet.
            shared.graphs.free_retired_at_stop(shared);
        }
        // Nobody waits any more, if this stop waited: a worker of service that leaves later
        // wakes no one. A stop that did not wait leaves the wait of another as it is.
        end_wait::<Hardware>(waits, &shared.waiter_waits);
        if first || waits {
            // The jobs left in the table (those of the commands go back to their registry), and
            // the boxed tasks left queued, fall now,
            // not with the shared state, which one of them may hold; whoever waits for a boxed
            // task dropped is woken, and reads it finished.
            crate::job::drop_left(shared);
            shared
                .pool
                .drop_left(|waiter| super::unpark_participant(shared, waiter));
        }
        let report = StopReport {
            workers_left: workers_in_place(shared),
        };
        if first && refused {
            t3dd_journal::journal!(
                info,
                crate::CHANNEL,
                "the scheduler stops from one of its threads or from a task: it waits for no worker, {} still in place",
                report.workers_left
            );
        }
        report
    }
}

/// One look of the stop at its workers: `left` marks, by place, those
/// it no longer waits for — of service, seen at rest (not begun, asleep, woken and not at work
/// yet, or back at rest, its task ended) — once and for all. Read after the stop and its
/// barrier: a worker seen at rest takes its mark off, then reads the stop, in the same total
/// order, before it runs anything, so it sees the stop and leaves without running a task.
/// Whether every other worker left, its place given back. Off the frame: one walk of the
/// places.
fn look_at_workers(shared: &Shared, left: &mut [bool]) -> bool {
    let mut all_left = true;
    for (place, (slot, left)) in shared.slots.iter().zip(left.iter_mut()).enumerate() {
        // A worker of service at rest counts as gone only when its cache is clean of every
        // installation; one behind is waited for until its place is
        // given back.
        *left = *left
            || (slot.occupant().rests_in_service()
                && shared.graphs.gone_at_rest(place, &slot.state.resting));
        all_left &= *left || !holds_worker(slot);
    }
    all_left
}

/// The wait of a stop for its workers and the thread of the timekeeper, until `look_at_workers`
/// says every worker it waits for left and the timekeeper made its last act. While a worker it
/// waits for holds its hold of life (`ParticipantSlot::life`), it waits on that hold: where the
/// system lends the class of a thread that waits on a lock to its holder (macOS), the worker runs
/// at the class of the stop until it counts as gone — its mark of rest posed after the stop with
/// its cache clean, or its place given back, just after which it lets the hold go —, never kept off
/// the cores by its own class (a worker of the service at `idle`) under a load of other programs;
/// never until its thread ends. Otherwise — a hold not taken yet or let go, or the timekeeper alone
/// left — it parks until a worker or the timekeeper wakes it, as every wait of the stop does. Off
/// the frame.
fn wait_for_workers(shared: &Shared, left: &mut [bool]) {
    loop {
        let workers_left = look_at_workers(shared, left);
        if workers_left && !shared.sleep.timekeeper_alive() {
            return;
        }
        // A hold of a worker it waits for, held: waited on until it lets it go, as it counts gone.
        let held = shared
            .slots
            .iter()
            .zip(left.iter())
            .find(|(slot, left)| !**left && holds_worker(slot) && slot.life_held())
            .map(|(slot, _)| &slot.life);
        match held {
            Some(life) => drop(life.locked()),
            None => std::thread::park(),
        }
    }
}

/// The workers whose place is not given back yet.
fn workers_in_place(shared: &Shared) -> u32 {
    let held = shared
        .slots
        .iter()
        .take(shared.worker_places)
        .filter(|slot| holds_worker(slot))
        .count();
    t3dd_base::saturated_u32(held)
}

/// Whether `slot` holds a worker, or a helper of preparation (`Occupant::lives_as_worker`).
fn holds_worker(slot: &ParticipantSlot) -> bool {
    slot.occupant().lives_as_worker()
}

impl Drop for Scheduler {
    fn drop(&mut self) {
        // A stop that waited (`stop`, `stop_here`) left nothing to do; one that could not wait —
        // asked from a task or a worker — leaves the wait to this drop, when it may block.
        if !self.stop_waited.load(Ordering::Acquire) {
            self.stop_here();
        }
        // The stacks of panics no host wrote: a tool without a pump, a start refused. Nothing is
        // waited for here: those a thread inside the hook of panics holds are lost, and told.
        if self.last_stacks_written.load(Ordering::Acquire) {
            return;
        }
        let left = self.write_last_stacks(NanoDuration(0));
        if left > 0 {
            t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "{} stacks of panics are lost with their scheduler: another panic was under way as it fell",
                left
            );
        }
    }
}

/// Closes a run of a frame band: the last one closed lets the frame workers take the
/// background work that waits for them, and wakes one (`Scheduler::close_frame_run`, and the
/// end of a run of a graph).
pub(crate) fn close_frame_run(shared: &Shared) {
    let before = shared
        .runs_open
        .try_update(Ordering::AcqRel, Ordering::Acquire, |open| {
            Some(open.saturating_sub(1))
        });
    // The run closed, then the look at the shelf: a barrier between, as the post on the shelf
    // has between its write and its look.
    core::sync::atomic::fence(Ordering::SeqCst);
    if before == Ok(1) && !shared.globals.is_empty(Shelf::DeferredForFrame) {
        super::take::wake_frame_for_steps(shared, 0);
    }
    // The end of each pass, not only the last — the runs of images that overlap may never bring
    // the count to zero: a birth of helpers asked and not posted is posted now, and a step of
    // preparation left to helpers below the service is given a worker of service.
    if before.is_ok_and(|open| open > 0) {
        crate::preparation::at_run_end(shared);
    }
    // Without a worker of service, the indivisible steps posted during the run are an attached
    // participant's again: after the same barrier, facing the post of such a step (its token
    // pushed, a barrier, the runs read), one of the two wakes it. So are the steps of preparation,
    // within the bound of memory.
    if before == Ok(1)
        && shared.family_size(Family::Service) == 0
        && (!shared.globals.is_empty(Shelf::Indivisible)
            || (crate::preparation::holds(shared) && crate::preparation::admits(shared)))
    {
        notify(shared, Family::Service, 0);
    }
}

/// The timer slack of the calling thread
/// (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/007-temps-du-film-et-horloges.md §3.16): under
/// Linux and Android, by `rustix`.
#[cfg(any(target_os = "linux", target_os = "android"))]
pub(crate) fn set_current_timer_slack(ns: Option<NonZeroU64>) -> Result<(), TaskError> {
    rustix::thread::set_current_timer_slack(ns).map_err(|_| TaskError::UnsupportedOnPlatform {
        what: "a timer slack refused by the system",
    })
}

/// The timer slack of the calling thread: only the Linux kernel (Linux, Android) has one a
/// thread sets for itself.
#[cfg(not(any(target_os = "linux", target_os = "android")))]
pub(crate) fn set_current_timer_slack(_ns: Option<NonZeroU64>) -> Result<(), TaskError> {
    Err(TaskError::UnsupportedOnPlatform {
        what: "the timer slack of a thread",
    })
}

#[cfg(test)]
mod tests {
    use core::num::NonZeroUsize;
    use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, Ordering};
    use std::sync::Arc;
    use t3dd_topology::CpuTopology;
    use t3dd_topology::test_support::TEST_CORES;

    use t3dd_alloc::settings::ArenaRetention;
    use t3dd_base::NanoDuration;
    use t3dd_base::sync::MutexThroughPoison;
    use t3dd_base::test_support::{Lift, held_until};
    use t3dd_topology::{Placement, ThreadClass};

    use super::{
        AttachedThread, Scheduler, look_at_workers, perf_hint_wake_at, searchers_of,
        workers_in_place,
    };
    use crate::fixed::{TaskKind, TaskPayload, TaskTraits};
    use crate::participant::test_waits::until;
    use crate::participant::worker::tests::HeldThreads;
    use crate::participant::{
        Count, Family, Occupant, OsThreadId, PerfHintSink, PerfHintState, SchedulerConfig,
        TaskContext, TaskError, WakePolicy,
    };
    use crate::queue::Band;
    use crate::test_support::TEST_POLL;
    use crate::test_support::{threadless_on, threadless_on_one_core};
    use crate::threads::{DedicatedRole, NativeThreads, PinState, ThreadKind, ThreadProvider};
    use crate::timer::TimerSpec;
    use t3dd_topology::test_support::{levels_machine, one_level_machine};

    /// The period of an image the tests give, at 120 Hz.
    const IMAGE_PERIOD: NanoDuration = NanoDuration(t3dd_base::NS_PER_SECOND / 120);

    /// A scheduler of `config` whose threads come from `provider`, on `TEST_CORES` cores of one
    /// level: the scheduler and its machine.
    fn started_with_provider(
        config: &SchedulerConfig,
        provider: Box<dyn ThreadProvider>,
    ) -> (Scheduler, CpuTopology) {
        let topology = one_level_machine(TEST_CORES);
        let scheduler = match Scheduler::start_with(config, &topology, provider) {
            Ok(scheduler) => scheduler,
            Err(error) => panic!("no scheduler: {error}"),
        };
        (scheduler, topology)
    }

    /// The calling thread attached to `scheduler` as a participant of the tests, asleep while it
    /// waits.
    fn attach_participant(scheduler: &Scheduler) -> AttachedThread {
        let Ok(attached) = scheduler.attach_current_thread(
            crate::participant::AttachedRole::Participant("test"),
            crate::threads::CoreOccupancy::Sleeping,
        ) else {
            panic!("not attached");
        };
        attached
    }

    /// A handle of control applies what the scheduler applies, from another thread; once the
    /// scheduler stops, it applies nothing and says the stop.
    #[test]
    fn control_applies_like_the_scheduler() {
        let topology = one_level_machine(1);
        let scheduler = threadless_on(&SchedulerConfig::for_tests(0, 0), &topology);
        let control = scheduler.control();
        let mut config = SchedulerConfig::for_tests(0, 0);
        let before = scheduler.worker_counts().blocking_allowed;
        let wanted = before.saturating_add(2);
        config.max_blocking = Count::Set(wanted);
        // Applied from a thread of its own, as a job of the background applies it.
        let applied = std::thread::scope(|scope| {
            scope
                .spawn(|| control.apply(&config, &topology))
                .join()
                .unwrap_or_else(|_| panic!("the thread of the control panicked"))
        });
        let report = applied.unwrap_or_else(|error| panic!("refused: {error}"));
        assert_eq!(report.after.blocking_allowed, wanted);
        assert_eq!(scheduler.worker_counts().blocking_allowed, wanted);
        // The same values through the scheduler: the same counts.
        config.max_blocking = Count::Set(before);
        let by_scheduler = scheduler
            .apply(&config, &topology)
            .unwrap_or_else(|error| panic!("refused: {error}"));
        assert_eq!(by_scheduler.after.blocking_allowed, before);
        let _ = scheduler.stop();
        config.max_blocking = Count::Set(wanted);
        assert!(matches!(
            control.apply(&config, &topology),
            Err(super::TaskError::Stopping)
        ));
    }

    /// Before the conductor gives a period, the period is unknown and
    /// no budget that is a part of it applies — no family spins before it sleeps, no batch
    /// and no step of a job is cut; the period given, they do.
    #[test]
    fn no_frame_period_waits_nothing() {
        let scheduler = threadless_on_one_core(&SchedulerConfig::for_tests(0, 0));
        let shared = &scheduler.shared;
        let tunables = &shared.tunables;
        // A wake that costs, as a calibration finds: only the period keeps the spinning off.
        shared.sleep.pose_wake_cost(NanoDuration(50_000));
        crate::sleep::refresh_spin(shared);
        assert_eq!(tunables.frame_period_ns.load(Ordering::Relaxed), 0);
        assert_eq!(tunables.batch_budget_ns.load(Ordering::Relaxed), 0);
        assert_eq!(tunables.step_budget_ns.load(Ordering::Relaxed), 0);
        let spin = |family: Family| tunables.spin_ns[family.rank()].load(Ordering::Relaxed);
        for family in Family::ALL {
            assert_eq!(spin(family), 0);
        }
        scheduler.set_target_frame_period(IMAGE_PERIOD);
        assert!(tunables.batch_budget_ns.load(Ordering::Relaxed) > 0);
        assert!(tunables.step_budget_ns.load(Ordering::Relaxed) > 0);
        assert!(spin(Family::Frame) > 0);
    }

    /// The threads of the system, those running counted.
    struct CountedThreads(Arc<AtomicU32>);

    /// Takes one off the count of the running threads as the body of a thread ends.
    struct Running(Arc<AtomicU32>);

    impl Drop for Running {
        fn drop(&mut self) {
            self.0.fetch_sub(1, Ordering::SeqCst);
        }
    }

    impl ThreadProvider for CountedThreads {
        fn spawn(
            &self,
            name: &str,
            stack_bytes: usize,
            body: Box<dyn FnOnce() + Send>,
        ) -> Result<(), crate::participant::TaskError> {
            let running = Arc::clone(&self.0);
            running.fetch_add(1, Ordering::SeqCst);
            let counted: Box<dyn FnOnce() + Send> = Box::new(move || {
                let _running = Running(running);
                body();
            });
            NativeThreads.spawn(name, stack_bytes, counted)
        }

        fn max_threads(&self) -> u32 {
            NativeThreads.max_threads()
        }

        fn caller_may_block(&self) -> bool {
            NativeThreads.caller_may_block()
        }
    }

    /// A worker of the frame, held at its birth.
    fn holds_a_worker_of_frame(name: &str) -> bool {
        name.strip_prefix(crate::participant::worker::WORKER_THREAD_PREFIX)
            .is_some_and(|role| role.starts_with(Family::Frame.name()))
    }

    /// A placement applied while a worker is being born — its units computed by the thread that
    /// makes it, its own thread not begun yet — is taken at its first rest: it never keeps the
    /// placement of before. Fault caught: the worker reads the number of the placements itself,
    /// after the change, and takes it for the one its units were computed from.
    #[test]
    fn a_placement_changed_during_a_birth_reaches_the_worker() {
        let held = HeldThreads::new(holds_a_worker_of_frame);
        let let_go = Arc::clone(&held.let_go);
        let mut config = SchedulerConfig::for_tests(0, 0);
        config.pin_workers = Some(Placement::Off);
        let (scheduler, topology) = started_with_provider(&config, Box::new(held));
        let _released = Lift::releasing(&let_go);
        config.frame_workers = Count::Set(1);
        assert!(scheduler.apply(&config, &topology).is_ok());
        config.pin_workers = Some(Placement::Core);
        assert!(scheduler.apply(&config, &topology).is_ok());
        let_go.store(true, Ordering::Release);
        // Placed, or refused by the system: either way it was asked.
        assert!(
            until(|| scheduler.thread_list().iter().any(|thread| {
                thread.kind == ThreadKind::Worker(Family::Frame)
                    && thread.pinned != PinState::NotAsked
            })),
            "the worker keeps the placement of before its birth"
        );
    }

    /// The cost of a wake is a property of the machine, calibrated once at the start: without a
    /// worker of the frame, between two threads made for it, which the start joins — no thread
    /// of it runs once the start returned.
    #[test]
    fn the_wake_is_calibrated_at_start_without_workers_of_the_frame() {
        let running = Arc::new(AtomicU32::new(0));
        let (scheduler, _) = started_with_provider(
            &SchedulerConfig::for_tests(0, 0),
            Box::new(CountedThreads(Arc::clone(&running))),
        );
        // The start joined them: their ends told, each body leaves its count just after.
        assert!(
            until(|| running.load(Ordering::SeqCst) == 0),
            "the threads of the calibration joined"
        );
        assert!(
            scheduler.wake_cost().is_some(),
            "the wake calibrated without a worker of the frame"
        );
        let _report = scheduler.stop_here();
    }

    /// The cost of a wake is none before the calibration gives it, then
    /// the value it gave, read from outside and in `task.status`.
    #[test]
    fn the_wake_cost_is_read_once_calibrated() {
        let scheduler = threadless_on_one_core(&SchedulerConfig::for_tests(0, 0));
        // No worker: no calibration ran.
        assert_eq!(scheduler.wake_cost(), None);
        assert_eq!(crate::diagnostics::status_of(&scheduler).wake_cost_ns, None);
        // The value a calibration gives, posed as it would pose it.
        let calibrated = NanoDuration(7_000);
        scheduler.shared.sleep.pose_wake_cost(calibrated);
        assert_eq!(scheduler.wake_cost(), Some(calibrated));
        assert_eq!(
            crate::diagnostics::status_of(&scheduler).wake_cost_ns,
            Some(calibrated.0)
        );
    }

    /// Each role of a dedicated thread is made with its own class.
    #[test]
    fn each_dedicated_role_has_its_class() {
        let mut config = SchedulerConfig::for_tests(0, 0);
        config.dedicated_class = ThreadClass::Prompt;
        config.peripheral_class = ThreadClass::Economy;
        config.peripheral_clock_class = ThreadClass::Critical;
        let scheduler = threadless_on_one_core(&config);
        let classes = scheduler.shared.creation.locked().dedicated_classes;
        assert_eq!(classes[DedicatedRole::Service.index()], ThreadClass::Prompt);
        assert_eq!(
            classes[DedicatedRole::Peripheral { clock: false }.index()],
            ThreadClass::Economy
        );
        assert_eq!(
            classes[DedicatedRole::Peripheral { clock: true }.index()],
            ThreadClass::Critical
        );
    }

    /// Each role of a dedicated thread is made with its own
    /// stack, never the one of the link.
    #[test]
    fn each_dedicated_role_has_its_stack() {
        let mut config = SchedulerConfig::for_tests(0, 0);
        let least = crate::commands::TaskDedicatedStackSettings::LINK_RANGE.start();
        let stack = |times: u64| usize::try_from(least * times).unwrap_or(usize::MAX);
        config.stack_bytes_dedicated = stack(1);
        config.stack_bytes_peripheral = stack(2);
        config.stack_bytes_peripheral_clock = stack(4);
        let scheduler = threadless_on_one_core(&config);
        let stacks = scheduler.shared.creation.locked().dedicated_stacks;
        assert_eq!(stacks[DedicatedRole::Service.index()], stack(1));
        assert_eq!(
            stacks[DedicatedRole::Peripheral { clock: false }.index()],
            stack(2)
        );
        assert_eq!(
            stacks[DedicatedRole::Peripheral { clock: true }.index()],
            stack(4)
        );
    }

    /// The threads the list holds for `per_place` threads per place, before it refuses one.
    fn threads_held(per_place: u32) -> (usize, crate::participant::TaskError) {
        let config = SchedulerConfig {
            threads_per_place: per_place,
            ..SchedulerConfig::for_tests(0, 0)
        };
        let scheduler = threadless_on_one_core(&config);
        let record = || crate::threads::ThreadRecord {
            name: "test".to_owned(),
            kind: crate::threads::ThreadKind::Attached(crate::participant::AttachedRole::Main),
            requested: ThreadClass::Standard,
            read_back: t3dd_topology::ReadBack::NotReadable,
            state: crate::threads::ThreadState::Ok,
            stack_bytes: None,
            occupancy: crate::threads::CoreOccupancy::Sleeping,
            participant: None,
            pinned: crate::threads::PinState::NotAsked,
            slack_refused: false,
            refusal: None,
            fallback: None,
        };
        let mut held = 0;
        loop {
            match scheduler.shared.threads.enlist(record()) {
                Ok(_) => held += 1,
                Err(refused) => return (held, refused),
            }
        }
    }

    /// `task.threads.per_place` sizes the list of the threads, at
    /// one and past its default, and a list full says the setting to raise.
    #[test]
    fn the_threads_per_place_size_the_list() {
        let (one, refused) = threads_held(1);
        let (more, _) = threads_held(crate::commands::TaskThreadsSettings::PER_PLACE_DEFAULT + 1);
        let (default, _) = threads_held(crate::commands::TaskThreadsSettings::PER_PLACE_DEFAULT);
        assert!(one < default && default < more, "{one} {default} {more}");
        assert!(
            refused
                .to_string()
                .contains(crate::TaskThreadsSettings::PER_PLACE_NAME),
            "{refused}"
        );
    }

    /// An attached thread takes `task.spins_before_yield` again at
    /// the entry of its next wait once it moved, as a worker does at its rest.
    #[test]
    fn an_attached_thread_takes_the_turns_again_when_they_move() {
        let config = SchedulerConfig::for_tests(0, 0);
        let topology = one_level_machine(1);
        let scheduler = threadless_on(&config, &topology);
        let moved = config.spins_before_yield + 1;
        std::thread::scope(|scope| {
            let attached = scope.spawn(|| {
                let mut me = attach_participant(&scheduler);
                assert_eq!(crate::atomics::spins_taken(), config.spins_before_yield);
                let changed = SchedulerConfig {
                    spins_before_yield: moved,
                    ..config
                };
                assert!(scheduler.apply(&changed, &topology).is_ok());
                // Not before its next wait.
                assert_eq!(crate::atomics::spins_taken(), config.spins_before_yield);
                let _ = me.pump(NanoDuration(0));
                crate::atomics::spins_taken()
            });
            assert_eq!(attached.join().ok(), Some(moved));
        });
    }

    /// The arena of an attached thread takes the policy of the
    /// scheduler when it attaches, and a new one at the entry of its next wait, not before.
    #[test]
    fn the_arena_of_an_attached_thread_follows_the_policy() {
        let mut config = SchedulerConfig::for_tests(0, 0);
        let topology = one_level_machine(1);
        let scheduler = threadless_on(&config, &topology);
        let words = &scheduler.shared.arena_words;
        std::thread::scope(|scope| {
            let attached = scope.spawn(|| {
                let mut me = attach_participant(&scheduler);
                let first = me.arena_sequence();
                assert_eq!(first, words.sequence());
                config.arena_retention = ArenaRetention::HighWater;
                config.arena_high_water_window = NanoDuration(1_000_000_000);
                assert!(scheduler.apply(&config, &topology).is_ok());
                let moved = words.sequence();
                assert_ne!(moved, first);
                assert_eq!(me.arena_sequence(), first, "not before its next wait");
                let _ = me.pump(NanoDuration(0));
                assert_eq!(me.arena_sequence(), moved);
            });
            assert!(attached.join().is_ok());
        });
    }

    /// An attached thread spins the turns of its scheduler while
    /// attached, and gets back the turns it had once detached; of two attachments on one
    /// thread, the one that leaves first changes nothing for the other.
    #[test]
    fn a_detached_thread_gets_its_turns_back() {
        let default = crate::commands::TaskSettings::SPINS_BEFORE_YIELD_DEFAULT;
        let (own, first, second) = (default + 1, default + 2, default + 3);
        let attach = |spins| {
            threadless_on_one_core(&SchedulerConfig {
                spins_before_yield: spins,
                ..SchedulerConfig::for_tests(0, 0)
            })
        };
        let (one, two) = (attach(first), attach(second));
        std::thread::scope(|scope| {
            let attached = scope.spawn(|| {
                // The thread's own turns, other than the default.
                crate::atomics::take_spins_before_yield(own);
                let to_one = attach_participant(&one);
                assert_eq!(crate::atomics::spins_taken(), first);
                let to_two = attach_participant(&two);
                assert_eq!(crate::atomics::spins_taken(), second);
                // The first leaves before the second: nothing changes for the second.
                drop(to_one);
                assert_eq!(crate::atomics::spins_taken(), second);
                drop(to_two);
                assert_eq!(crate::atomics::spins_taken(), own);
                // The second leaves before the first: the first gets its turns back. Each
                // attachment is told apart by its name, unique in the thread.
                let to_one = attach_participant(&one);
                let to_two = attach_participant(&two);
                drop(to_two);
                assert_eq!(crate::atomics::spins_taken(), first);
                drop(to_one);
                crate::atomics::spins_taken()
            });
            assert_eq!(attached.join().ok(), Some(own));
        });
    }

    /// Zone 3 F2: the first period known wakes the owner of the session of the performance
    /// hint only when the hint is on.
    #[test]
    fn a_hint_off_wakes_nobody_at_the_first_period() {
        for on in [false, true] {
            let config = SchedulerConfig {
                perf_hint: on,
                ..SchedulerConfig::for_tests(0, 0)
            };
            let scheduler = threadless_on_one_core(&config);
            scheduler.set_target_frame_period(IMAGE_PERIOD);
            assert_eq!(
                scheduler.shared.perf_hint_switch.load(Ordering::Acquire),
                on,
                "{on}"
            );
        }
    }

    /// The places of each reserve follow its places
    /// per participant, and stop at the most places its setting admits.
    #[test]
    fn the_reserves_follow_their_rules_within_their_ranges() {
        type T = crate::commands::TaskSettings;
        let per = |per_participant: u32| {
            let base = SchedulerConfig::for_tests(0, 0);
            SchedulerConfig {
                global_queue_rule: crate::participant::ReserveRule {
                    per_participant,
                    ..base.global_queue_rule
                },
                jobs: crate::job::JobConfig {
                    job_slots_rule: crate::participant::ReserveRule {
                        per_participant,
                        ..base.jobs.job_slots_rule
                    },
                    ..base.jobs
                },
                boxed_task_slots: Count::Set(*T::BOXED_TASK_SLOTS_RANGE.start()),
                ..base
            }
        };
        // A thousand per participant: past the least of each.
        let status = threadless_on_one_core(&per(1_000)).status();
        let places = status.participant_places;
        assert_eq!(status.global_queue_slots, places * 1_000);
        assert_eq!(
            usize::try_from(status.jobs.stepped_places).ok(),
            Some(places * 1_000)
        );
        // The most per participant on many places: the most places of each setting.
        let most = crate::commands::TaskGlobalQueueSlotsSettings::PER_PARTICIPANT_RANGE;
        let wide = SchedulerConfig {
            max_participants: Count::Set(*T::MAX_PARTICIPANTS_RANGE.end() / 8),
            ..per(*most.end())
        };
        let status = threadless_on_one_core(&wide).status();
        assert_eq!(
            u32::try_from(status.global_queue_slots).ok(),
            Some(*T::GLOBAL_QUEUE_SLOTS_RANGE.end())
        );
        assert_eq!(status.jobs.stepped_places, *T::JOB_SLOTS_RANGE.end());
    }

    /// A new policy of the arenas moves the epoch each worker
    /// reads at its rest; the same policy moves nothing.
    #[test]
    fn a_new_policy_of_the_arenas_reaches_the_workers() {
        let mut config = SchedulerConfig::for_tests(2, 1);
        let (scheduler, topology) = started_with_provider(&config, Box::new(NativeThreads));
        let shared = &scheduler.shared;
        let before = shared.arena_words.sequence();
        assert!(scheduler.apply(&config, &topology).is_ok());
        assert_eq!(
            shared.arena_words.sequence(),
            before,
            "the same policy moves nothing"
        );
        config.arena_retention = ArenaRetention::HighWater;
        config.arena_high_water_window = NanoDuration(1_000_000_000);
        assert!(scheduler.apply(&config, &topology).is_ok());
        let (written, sequence) = shared.arena_words.read_whole();
        assert_ne!(sequence, before);
        assert_eq!(written.retention, ArenaRetention::HighWater);
        assert_eq!(written.high_water_window, NanoDuration(1_000_000_000));
        // Each worker takes it at its next rest: work for each family, then the rest.
        let workers: Vec<usize> = (0..shared.worker_places)
            .filter(|place| shared.slots[*place].occupant().family().is_some())
            .collect();
        assert!(!workers.is_empty());
        let taken = || {
            workers.iter().all(|place| {
                shared.slots[*place]
                    .state
                    .arena_sequence
                    .load(Ordering::Acquire)
                    == sequence
            })
        };
        assert!(
            until(|| {
                for band in [crate::queue::Band::Frame, crate::queue::Band::Service] {
                    let _ = scheduler.spawn_boxed(
                        band,
                        crate::fixed::TaskTraits::default(),
                        Box::new(|_| {}),
                    );
                }
                taken()
            }),
            "a worker never took the new policy at its rest"
        );
    }

    /// The stop does not wait for a worker of service asleep, and
    /// always for a worker of frame, asleep or not. A worker not begun is the test of the stop
    /// in `tests/l2_probe.rs`; one woken but kept off before its work,
    /// `stop_never_waits_for_a_worker_of_service_woken_and_kept_off_the_cores`, below.
    #[test]
    fn the_stop_waits_for_no_worker_of_service_asleep() {
        let config = SchedulerConfig::for_tests(1, 0);
        let (scheduler, service) = one_worker_of_service(config);
        let shared = &scheduler.shared;
        let Some(frame) = (0..shared.worker_places)
            .find(|place| shared.slots[*place].occupant() == Occupant::FrameWorker)
        else {
            panic!("no worker of frame");
        };
        // Both asleep: the one of service only is left to leave on its own.
        assert!(
            until(|| {
                let mut left = vec![false; shared.worker_places];
                scheduler.status().asleep.iter().sum::<u32>() == 2
                    && !look_at_workers(shared, &mut left)
                    && left.get(service) == Some(&true)
                    && left.get(frame) == Some(&false)
            }),
            "the worker of service asleep is waited for, or the one of frame is not"
        );
    }

    /// The stop looks at the marks again at each wake: a worker of
    /// service at work at its first look is left once back at rest, its task ended, and stays
    /// left whatever its mark does after — it then runs nothing more. A place of worker the
    /// test fills by hand, on a scheduler without threads.
    #[test]
    fn the_stop_leaves_a_worker_of_service_back_at_rest() {
        let scheduler = threadless_on_one_core(&SchedulerConfig::for_tests(0, 0));
        let shared = &scheduler.shared;
        let Some(slot) = shared.slots.first().filter(|_| shared.worker_places > 0) else {
            panic!("no place of worker");
        };
        slot.state
            .occupant
            .store(Occupant::ServiceWorker.byte(), Ordering::Release);
        let mut left = vec![false; shared.worker_places];
        // At work: waited for.
        slot.state.resting.store(false, Ordering::Release);
        assert!(!look_at_workers(shared, &mut left));
        // Its task ended, back at rest: left at the next look.
        slot.state.resting.store(true, Ordering::Release);
        assert!(look_at_workers(shared, &mut left));
        // Its mark taken off on its way out: still left.
        slot.state.resting.store(false, Ordering::Release);
        assert!(look_at_workers(shared, &mut left));
        slot.state
            .occupant
            .store(Occupant::Free.byte(), Ordering::Release);
    }

    /// On a machine past the most workers of service and blocking
    /// tasks the settings admit, the scheduler resolves them within their ranges, by the
    /// functions the registry reads (`the_counts_of_the_rules_stay_within_their_ranges`).
    #[test]
    fn the_counts_resolved_stay_within_their_ranges() {
        use crate::commands::{TaskServiceSettings, TaskSettings};

        // Two levels of three times the most blocking tasks: the service, the slow level, and
        // its half that may block, pass their most.
        let level =
            t3dd_base::saturated_u16_of_u32(*TaskServiceSettings::MAX_BLOCKING_RANGE.end() * 3);
        let topology = levels_machine(&[("Performance", level), ("Efficiency", level)]);
        let config = SchedulerConfig::default();
        let resolved = super::resolve_all(&config, &config.worker_rules, &topology, 0, u32::MAX);
        assert!(resolved.plan.service > *TaskSettings::SERVICE_WORKERS_RANGE.end());
        assert_eq!(
            resolved.counts.service,
            *TaskSettings::SERVICE_WORKERS_RANGE.end()
        );
        assert!(resolved.plan.blocking > *TaskServiceSettings::MAX_BLOCKING_RANGE.end());
        assert_eq!(
            resolved.counts.blocking_allowed,
            *TaskServiceSettings::MAX_BLOCKING_RANGE.end()
        );
    }

    /// On a machine of more units than the most places of
    /// participant, everything left to its rule, the start judges the counts derived and
    /// takes them: the workers of the two families fill the most places, the service at the
    /// count of its rule, the frame family yielding.
    #[test]
    fn a_machine_past_the_most_places_starts_with_its_defaults() {
        use crate::commands::{TaskSettings, service_workers_within};

        let most = *TaskSettings::MAX_PARTICIPANTS_RANGE.end();
        for units in [5_000_u16, 8_192] {
            let topology = one_level_machine(units);
            let config = SchedulerConfig::default();
            // As `start` judges them, with every thread the system may give.
            let judged =
                super::resolve_judged(&config, &config.worker_rules, &topology, 0, u32::MAX, None);
            let (resolved, participants) = match judged {
                Ok(judged) => judged,
                Err(refused) => panic!("{units} units: the defaults are refused: {refused:?}"),
            };
            let counts = resolved.counts;
            assert_eq!(counts.frame + counts.service, most, "{units} units");
            assert_eq!(participants, most, "{units} units");
            assert_eq!(
                counts.service,
                service_workers_within(resolved.plan.service),
                "{units} units"
            );
            assert!(counts.frame < resolved.plan.frame, "{units} units");
        }
    }

    /// On a machine past the most places, a service count written
    /// alone, more than the rule gives, is taken: the frame workers of the rule leave their
    /// places to the service workers retained.
    #[test]
    fn a_service_written_past_the_most_places_starts() {
        use crate::commands::TaskSettings;

        let most = *TaskSettings::MAX_PARTICIPANTS_RANGE.end();
        let topology = one_level_machine(8_192);
        let written = 1_024;
        let config = SchedulerConfig {
            service_workers: Count::Set(written),
            ..SchedulerConfig::default()
        };
        let judged =
            super::resolve_judged(&config, &config.worker_rules, &topology, 0, u32::MAX, None);
        let (resolved, participants) = match judged {
            Ok(judged) => judged,
            Err(refused) => panic!("one service count written is refused: {refused:?}"),
        };
        let counts = resolved.counts;
        assert!(written > resolved.plan.service);
        assert_eq!(counts.service, written);
        assert_eq!(counts.frame + counts.service, most);
        assert_eq!(participants, most);
    }

    /// The service does not yield to frame
    /// workers written; past the most places less the service retained, they are refused at
    /// start, the three keys named.
    #[test]
    fn frame_workers_written_past_the_places_left_are_refused() {
        use crate::commands::{TaskSettings, service_workers_within};
        use crate::participant::TaskError;
        use t3dd_topology::plan_workers;

        let topology = one_level_machine(8_192);
        let written = 3_700;
        let config = SchedulerConfig {
            frame_workers: Count::Set(written),
            ..SchedulerConfig::default()
        };
        let plan = plan_workers(&topology, 0, &config.worker_rules);
        let most = *TaskSettings::MAX_PARTICIPANTS_RANGE.end();
        assert!(written + service_workers_within(plan.service) > most);
        match super::resolve_judged(&config, &config.worker_rules, &topology, 0, u32::MAX, None) {
            Err(TaskError::SettingsRefused { settings, .. }) => {
                for key in [
                    TaskSettings::FRAME_WORKERS_NAME,
                    TaskSettings::SERVICE_WORKERS_NAME,
                    TaskSettings::MAX_PARTICIPANTS_NAME,
                ] {
                    assert!(settings.contains(&key), "{settings:?}");
                }
            }
            Err(error) => panic!("refused for another reason: {error}"),
            Ok(_) => panic!("frame workers past the places left were taken"),
        }
    }

    /// The most searchers of a family, a part of a count of workers,
    /// round up, on every size of family: at the declared ratio, 3 workers give 2, 5 give 3,
    /// 7 give 4, 13 give 7, 8 give 4; one at least.
    #[test]
    fn the_searchers_of_a_family_round_up() {
        let ratio = crate::commands::TaskSettings::default().max_searching_ratio;
        assert_eq!(searchers_of(3, ratio), 2);
        assert_eq!(searchers_of(5, ratio), 3);
        assert_eq!(searchers_of(7, ratio), 4);
        assert_eq!(searchers_of(13, ratio), 7);
        assert_eq!(searchers_of(8, ratio), 4);
        assert_eq!(searchers_of(1, ratio), 1);
        assert_eq!(searchers_of(0, ratio), 1);
    }

    /// A post wakes the sleepers `task.wake_policy` says: one for `chain`, and for `burst` the share
    /// of the family `task.wake_burst_ratio` gives. Four frame workers asleep, a post, those still
    /// asleep counted. Fault to see failing: one sleeper woken whatever the policy.
    #[test]
    fn a_post_wakes_the_sleepers_of_the_policy() {
        for (wake_policy, asleep) in [(WakePolicy::Chain, 3), (WakePolicy::Burst, 1)] {
            let scheduler = threadless_on_one_core(&SchedulerConfig::for_tests(0, 0));
            let config = SchedulerConfig {
                wake_policy,
                wake_burst_ratio: 0.75,
                ..SchedulerConfig::for_tests(4, 0)
            };
            let machine = one_level_machine(TEST_CORES);
            let resolved = super::resolve_all(&config, &config.worker_rules, &machine, 0, u32::MAX);
            let shared = &scheduler.shared;
            super::tune(&shared.tunables, &config, &resolved, 1);
            let sleepers = &shared.sleep.sleepers[Family::Frame.rank()];
            for place in 0..4 {
                sleepers.insert(place, Ordering::SeqCst);
            }
            crate::sleep::notify(shared, Family::Frame, 0);
            let left = (0..4)
                .filter(|place| sleepers.remove(*place, Ordering::SeqCst))
                .count();
            assert_eq!(left, asleep, "{wake_policy:?}");
        }
    }

    /// `task.perf_hint.wake_fill_fraction`: the owner of the session is
    /// woken at that share of its queue, one place at least.
    #[test]
    fn the_fill_that_wakes_the_owner_follows_its_fraction() {
        let slots = NonZeroUsize::new(64).unwrap_or(NonZeroUsize::MIN);
        assert_eq!(perf_hint_wake_at(slots, 0.5), 32);
        assert_eq!(perf_hint_wake_at(slots, 0.25), 16);
        assert_eq!(perf_hint_wake_at(slots, 1.0), 64);
        // A product a hair above a whole number gives that number: 50 × 0.14 is 7.000000000000001
        // in reals.
        let fifty = NonZeroUsize::new(50).unwrap_or(NonZeroUsize::MIN);
        assert_eq!(perf_hint_wake_at(fifty, 0.14), 7);
        // One place exactly, a hair under one in reals: one place, as the check takes it.
        let places = NonZeroUsize::new(49).unwrap_or(NonZeroUsize::MIN);
        assert_eq!(perf_hint_wake_at(places, 1.0 / 49.0), 1);
    }

    /// The tasks a worker of service ran after a stop that did not wait for it: never one.
    static RAN_AFTER_THE_STOP: AtomicU64 = AtomicU64::new(0);

    fn count_after_the_stop(_: &TaskContext<'_>, _: TaskPayload) {
        RAN_AFTER_THE_STOP.fetch_add(1, Ordering::AcqRel);
    }

    static COUNT_AFTER_THE_STOP: TaskKind = TaskKind {
        name: "test.count_after_the_stop",
        run: count_after_the_stop,
    };

    /// A sink that counts the calls it received.
    struct CountingSink(Arc<AtomicU64>);

    impl CountingSink {
        fn called(&self) {
            self.0.fetch_add(1, Ordering::AcqRel);
        }
    }

    impl PerfHintSink for CountingSink {
        fn open(&mut self, _threads: &[OsThreadId], _target_ns: u64) -> PerfHintState {
            self.called();
            PerfHintState::Active
        }

        fn report_actual(&mut self, _work_ns: u64) {
            self.called();
        }

        fn set_target(&mut self, _target_ns: u64) {
            self.called();
        }

        fn close(&mut self) {
            self.called();
        }
    }

    /// A sink that counts its openings and panics as it closes.
    struct PanicsAtClose(Arc<AtomicU64>);

    impl PerfHintSink for PanicsAtClose {
        fn open(&mut self, _threads: &[OsThreadId], _target_ns: u64) -> PerfHintState {
            self.0.fetch_add(1, Ordering::AcqRel);
            PerfHintState::Active
        }

        fn report_actual(&mut self, _work_ns: u64) {}

        fn set_target(&mut self, _target_ns: u64) {}

        fn close(&mut self) {
            panic!("test: the sink panics as it closes");
        }
    }

    /// A sink of the application whose `close` panicked as `task.perf_hint` turned off falls,
    /// as a sink replaced does: turned on again, the setting never opens it in a state nobody
    /// knows. Without a worker of service, the test serves the session in place of the attached
    /// participant.
    #[test]
    fn a_sink_whose_close_panicked_is_never_opened_again() -> Result<(), TaskError> {
        let mut config = SchedulerConfig::for_tests(0, 0);
        config.initial_frame_period = Some(IMAGE_PERIOD);
        config.perf_hint = true;
        let (scheduler, topology) = started_with_provider(&config, Box::new(NativeThreads));
        let shared = &scheduler.shared;
        let serve = || {
            std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                super::super::perf_hint::serve_perf_hint(shared);
            }))
        };
        let opened = Arc::new(AtomicU64::new(0));
        scheduler.set_perf_hint(Box::new(PanicsAtClose(Arc::clone(&opened))));
        assert!(serve().is_ok());
        assert_eq!(opened.load(Ordering::Acquire), 1);
        config.perf_hint = false;
        scheduler.apply(&config, &topology)?;
        assert!(serve().is_err(), "the sink did not panic as it closed");
        config.perf_hint = true;
        scheduler.apply(&config, &topology)?;
        assert!(serve().is_ok());
        assert_eq!(
            opened.load(Ordering::Acquire),
            1,
            "the sink whose close panicked was opened again"
        );
        Ok(())
    }

    /// A scheduler of `config` with one worker of service, on four fast cores, and the place
    /// of that worker.
    fn one_worker_of_service(config: SchedulerConfig) -> (Scheduler, usize) {
        one_worker_of_service_on(config, Box::new(NativeThreads))
    }

    /// `one_worker_of_service`, its threads given by `provider`.
    fn one_worker_of_service_on(
        mut config: SchedulerConfig,
        provider: Box<dyn ThreadProvider>,
    ) -> (Scheduler, usize) {
        config.service_workers = Count::Set(1);
        let (scheduler, _) = started_with_provider(&config, provider);
        let shared = &scheduler.shared;
        let Some(place) = (0..shared.worker_places)
            .find(|place| shared.slots[*place].occupant() == Occupant::ServiceWorker)
        else {
            panic!("no worker of service");
        };
        (scheduler, place)
    }

    /// A worker of service alone — nobody else takes the work of its band — brought to its
    /// point of the tests and held there, at rest; then `meanwhile` gives it something to do
    /// (a sink, a task), and the stop: it returns at once and counts the worker; let go, the
    /// worker leaves. What it ran after the stop is the test's to say.
    ///
    /// Wherever the worker is when the test asks it held — before its first rest, past its
    /// point of the tests, spinning, asleep — the task of service posted after the ask brings
    /// it back to its work, then to its next rest, where it is held: no order of the two
    /// threads lets it pass the point unheld after the ask.
    fn stopped_while_held_at_rest(meanwhile: impl FnOnce(&Scheduler)) {
        let mut config = SchedulerConfig::for_tests(0, 0);
        config.initial_frame_period = Some(IMAGE_PERIOD);
        let (scheduler, place) = one_worker_of_service(config);
        let shared = Arc::clone(&scheduler.shared);
        let slot = &shared.slots[place];
        let hold_at_rest_raised = Lift::holding(&slot.state.hold_at_rest);
        assert!(
            scheduler
                .spawn_boxed(Band::Service, TaskTraits::default(), Box::new(|_| {}))
                .is_ok()
        );
        assert!(
            until(|| slot.state.held_at_rest.load(Ordering::Acquire)),
            "the worker of service never came to its rest"
        );
        meanwhile(&scheduler);
        let report = scheduler.stop();
        drop(hold_at_rest_raised);
        assert_eq!(
            report.workers_left, 1,
            "the worker of service at rest is counted"
        );
        assert!(
            until(|| slot.occupant() == Occupant::Free),
            "the worker of service let go after the stop never left"
        );
    }

    /// A worker of service woken, then kept off the cores before its
    /// work, is at rest: the stop does not wait for it and counts it; let go, it leaves at its
    /// return to work — the end of its spinning, or its wake — without running the task that
    /// waits for it. Were that guard gone, the look at the head of its loop would still keep it
    /// from the task: the models (`rest.rs`), not this test, keep the guards, and
    /// `a_timer_due_at_the_stop_never_fires_after_it` the deadline kept.
    #[test]
    fn stop_never_waits_for_a_worker_of_service_woken_and_kept_off_the_cores() {
        stopped_while_held_at_rest(|scheduler| {
            assert!(
                scheduler
                    .spawn_fixed(&COUNT_AFTER_THE_STOP, TaskPayload::default(), Band::Service)
                    .is_ok()
            );
        });
        assert_eq!(
            RAN_AFTER_THE_STOP.load(Ordering::Acquire),
            0,
            "a worker of service the stop did not wait for ran a task"
        );
    }

    /// Serving the sink of the performance hint is work: a worker
    /// the stop left at its rest, with a sink waiting for it, leaves without calling it.
    #[test]
    fn a_worker_left_by_the_stop_never_serves_the_probe() {
        let calls = Arc::new(AtomicU64::new(0));
        let sink = CountingSink(Arc::clone(&calls));
        stopped_while_held_at_rest(|scheduler| scheduler.set_perf_hint(Box::new(sink)));
        assert_eq!(
            calls.load(Ordering::Acquire),
            0,
            "a worker of service the stop did not wait for called the sink"
        );
    }

    /// The tasks a worker of service ran after a stop that waited behind a first stop: never
    /// one.
    static RAN_BEHIND_A_FIRST_STOP: AtomicU64 = AtomicU64::new(0);

    fn count_behind_a_first_stop(_: &TaskContext<'_>, _: TaskPayload) {
        RAN_BEHIND_A_FIRST_STOP.fetch_add(1, Ordering::AcqRel);
    }

    static COUNT_BEHIND_A_FIRST_STOP: TaskKind = TaskKind {
        name: "test.count_behind_a_first_stop",
        run: count_behind_a_first_stop,
    };

    /// Two stops cross: the first — a task's, which waits for nobody — has taken its turn and
    /// is kept off the cores before it writes the stop; the second, the host's, waits. The
    /// second writes the stop itself before it looks: the worker of service it sees at rest,
    /// and does not wait for, leaves without running the task that waits for it. The test
    /// takes the turn of the first stop by hand, and never writes it.
    #[test]
    fn a_stop_behind_a_first_one_not_written_writes_it_before_it_looks() {
        stopped_while_held_at_rest(|scheduler| {
            assert!(
                scheduler
                    .spawn_fixed(
                        &COUNT_BEHIND_A_FIRST_STOP,
                        TaskPayload::default(),
                        Band::Service
                    )
                    .is_ok()
            );
            scheduler.stopped.store(true, Ordering::Release);
        });
        assert_eq!(
            RAN_BEHIND_A_FIRST_STOP.load(Ordering::Acquire),
            0,
            "a worker of service a second stop left ran a task"
        );
    }

    /// Two stops cross: the first, which waits for nobody, has taken its turn and is kept off
    /// the cores before it wakes the workers; the second, the host's, waits. The second wakes
    /// them itself: the worker of frame asleep leaves, and the second stop returns without
    /// the first. The test takes the turn of the first stop by hand, and never wakes a worker.
    #[test]
    fn a_stop_behind_a_first_one_that_woke_nobody_wakes_the_workers() {
        let config = SchedulerConfig::for_tests(1, 0);
        let (scheduler, _) = started_with_provider(&config, Box::new(NativeThreads));
        let shared = &scheduler.shared;
        assert!(
            until(|| shared.sleep.sleepers[Family::Frame.rank()].count() == 1),
            "the worker of frame never slept"
        );
        scheduler.stopped.store(true, Ordering::Release);
        let returned = AtomicBool::new(false);
        let (report, woke) = std::thread::scope(|scope| {
            let stop = scope.spawn(|| {
                let report = scheduler.stop_here();
                returned.store(true, Ordering::Release);
                report
            });
            let woke = until(|| returned.load(Ordering::Acquire));
            if !woke {
                // Let the worker go, so that the test ends and says what it saw.
                for place in 0..shared.worker_places {
                    crate::participant::unpark_participant(shared, place);
                }
            }
            match stop.join() {
                Ok(report) => (report, woke),
                Err(_) => panic!("the stop panicked"),
            }
        });
        assert!(
            woke,
            "a stop behind a first one left the worker of frame asleep"
        );
        assert_eq!(
            report.workers_left, 0,
            "a worker of frame is still in place"
        );
    }

    /// The timers of the test of the stop that fired: never one.
    static FIRED_AFTER_THE_STOP: AtomicU64 = AtomicU64::new(0);

    fn count_fired(_: &TaskContext<'_>, _: TaskPayload) {
        FIRED_AFTER_THE_STOP.fetch_add(1, Ordering::AcqRel);
    }

    static COUNT_FIRED: TaskKind = TaskKind {
        name: "test.count_fired",
        run: count_fired,
    };

    /// A timer due at the stop never fires after it, where no thread of the timekeeper runs (the
    /// provider refuses it). The worker of
    /// service, the keeper of time, is held as it wakes from a sleep where it kept time,
    /// before it takes what is due — asleep, at rest — while the stop comes: the stop does
    /// not wait for it; let go, it takes what is due — the timer, armed before the stop, is
    /// due by then — sees the stop as it goes back to work, and leaves without firing it.
    #[test]
    fn a_timer_due_at_the_stop_never_fires_after_it_without_timekeeper() {
        let (scheduler, place) = one_worker_of_service_on(
            SchedulerConfig::for_tests(0, 0),
            Box::new(crate::test_support::WithoutTimekeeper),
        );
        let shared = Arc::clone(&scheduler.shared);
        let slot = &shared.slots[place];
        let hold_after_sleep_raised = Lift::holding(&slot.state.hold_after_sleep);
        // Due now, without tolerance: the worker, the keeper of time, sleeps to it at once,
        // wherever it was, and is held as it wakes, before it takes what is due.
        let armed = scheduler.arm_timer(TimerSpec {
            name: "test.due_at_the_stop",
            module: t3dd_base::test_support::TEST_MODULE,
            kind: &COUNT_FIRED,
            payload: TaskPayload::default(),
            first_due: shared.clock.now(),
            period: None,
            tolerance_ns: Some(0),
        });
        assert!(armed.is_ok());
        assert!(
            until(|| slot.state.held_after_sleep.load(Ordering::Acquire)),
            "the keeper of time never woke for the timer due"
        );
        let report = scheduler.stop();
        drop(hold_after_sleep_raised);
        assert_eq!(
            report.workers_left, 1,
            "the keeper of time asleep is counted"
        );
        assert!(
            until(|| slot.occupant() == Occupant::Free),
            "the keeper of time let go after the stop never left"
        );
        assert_eq!(
            FIRED_AFTER_THE_STOP.load(Ordering::Acquire),
            0,
            "a timer due at the stop fired after it"
        );
    }

    /// The last worker of service, the keeper of time, taken away while a loop sleeps until the
    /// same deadline: one posed nearer meanwhile is told to that worker, which leaves and wakes the
    /// loop for it. Without the thread of the timekeeper, which would keep it. Fault posed: the
    /// worker leaves without passing the time on → the loop sleeps past the nearer deadline.
    #[test]
    fn the_last_worker_of_service_passes_the_time_to_the_loop() -> Result<(), TaskError> {
        let (scheduler, place) = one_worker_of_service_on(
            SchedulerConfig::for_tests(0, 0),
            Box::new(crate::test_support::WithoutTimekeeper),
        );
        let shared = &*scheduler.shared;
        let pose = |at| {
            let due = (t3dd_base::Nanos(at), &COUNT_FIRED, TaskPayload::default());
            crate::sleep::Sleep::set_deadline(shared, Some(due));
        };
        // Never due in the test.
        let far = shared.clock.now().0 + t3dd_base::NS_PER_SECOND * 3_600;
        pose(far);
        assert!(until(|| shared.sleep.has_keeper()), "nobody keeps the time");
        // The count alone, the worker not asked to leave yet: it keeps the time a while longer.
        shared.tunables.wanted[Family::Service.rank()].store(0, Ordering::Release);
        let wakes = Arc::new(crate::participant::loop_player::tests::Wakes::default());
        let waker = std::task::Waker::from(Arc::clone(&wakes));
        let mut player =
            crate::LoopPlayer::new(&scheduler, "test-loop-player", Family::Service, waker);
        assert!(
            player
                .pump(&scheduler, t3dd_base::NanoDuration(u64::MAX))?
                .idle
        );
        let _asleep = player.falls_asleep(None).ok_or(TaskError::Stopping)?;
        pose(far - 1);
        assert_eq!(wakes.taken(), 0, "the keeper is told, not the loop");
        assert!(shared.slots[place].state.ask_to_leave());
        crate::participant::unpark_participant(shared, place);
        assert!(
            until(|| wakes.taken() > 0),
            "the nearer deadline left to nobody"
        );
        Ok(())
    }

    /// The timers of the test of the stop with the timekeeper that fired: never one.
    static FIRED_ON_THE_TIMEKEEPER: AtomicU64 = AtomicU64::new(0);

    fn count_fired_on_the_timekeeper(_: &TaskContext<'_>, _: TaskPayload) {
        FIRED_ON_THE_TIMEKEEPER.fetch_add(1, Ordering::AcqRel);
    }

    static COUNT_FIRED_ON_THE_TIMEKEEPER: TaskKind = TaskKind {
        name: "test.count_fired_on_the_timekeeper",
        run: count_fired_on_the_timekeeper,
    };

    /// Fixed (test): how long the test reads that the stop still waits for the timekeeper held.
    const STOP_STILL_WAITS: core::time::Duration = core::time::Duration::from_millis(50);

    /// A timer due at the stop never fires after it, on the thread of the timekeeper
    /// (`docs/specs/P1-coeur-du-moteur/005-ordonnanceur-de-taches/001-ordonnanceur-sommaire-et-validation.md`): the timekeeper is held as it finds the deadline passed,
    /// the stop read before it; the stop comes and waits for it — it has not returned while the
    /// timekeeper is held —; let go, the timekeeper takes what is due, reads the stop, lets it
    /// go and leaves; the stop returns, the place of the timekeeper given back, nothing fired.
    #[test]
    fn a_timer_due_at_the_stop_never_fires_after_it() {
        let (scheduler, _) = one_worker_of_service(SchedulerConfig::for_tests(0, 0));
        let shared = Arc::clone(&scheduler.shared);
        assert!(
            until(|| shared.sleep.timekeeper_place().is_some()),
            "the timekeeper runs"
        );
        let slot = &shared.slots[shared.timekeeper_slot()];
        std::thread::scope(|scope| {
            // Inside the scope, so that a failure lets the timekeeper go before the scope joins
            // the stop.
            let hold_after_sleep_raised = Lift::holding(&slot.state.hold_after_sleep);
            let armed = scheduler.arm_timer(TimerSpec {
                name: "test.due_at_the_stop_kept",
                module: t3dd_base::test_support::TEST_MODULE,
                kind: &COUNT_FIRED_ON_THE_TIMEKEEPER,
                payload: TaskPayload::default(),
                first_due: shared.clock.now(),
                period: None,
                tolerance_ns: Some(0),
            });
            assert!(armed.is_ok());
            assert!(
                until(|| slot.state.held_after_sleep.load(Ordering::Acquire)),
                "the timekeeper never found the timer due"
            );
            let stop = scope.spawn(|| scheduler.stop_here());
            assert!(until(|| shared.stopping.load(Ordering::Acquire)));
            std::thread::sleep(STOP_STILL_WAITS);
            assert!(
                !stop.is_finished(),
                "the stop returned while the timekeeper may still fire"
            );
            drop(hold_after_sleep_raised);
            assert!(stop.join().is_ok());
        });
        assert_eq!(
            slot.occupant(),
            Occupant::Free,
            "the stop returned before the timekeeper gave its place back"
        );
        assert_eq!(
            FIRED_ON_THE_TIMEKEEPER.load(Ordering::Acquire),
            0,
            "a timer due at the stop fired after it began"
        );
    }

    /// Fixed (test): how long the stop may take to return once the worker of service it waits
    /// for is at rest: far above a look of the stop on a loaded machine, and far below the bound
    /// past which the worker held at its rest is let go by its point of the tests.
    const STOP_RETURNS_WITHIN: core::time::Duration = core::time::Duration::from_secs(10);

    /// A stop never waits for the way out of a worker that counts as gone
    /// (`ParticipantSlot::life`): the one worker of service plays a task while the stop comes, and
    /// the stop waits for it; the task ends, the worker poses its mark of rest and is held there,
    /// before it leaves; the stop returns while it is still held. Fault posed: the hold of life
    /// kept until the thread ends — the stop waits on it until the worker is let go.
    #[test]
    fn a_stop_never_waits_on_the_hold_of_a_worker_at_rest() {
        let (scheduler, place) = one_worker_of_service(SchedulerConfig::for_tests(0, 0));
        let shared = Arc::clone(&scheduler.shared);
        let slot = &shared.slots[place];
        let began = Arc::new(AtomicBool::new(false));
        let go = Arc::new(AtomicBool::new(false));
        let (begun, let_go) = (Arc::clone(&began), Arc::clone(&go));
        std::thread::scope(|scope| {
            // The task let go as the guard falls, whatever way the test ends; the guards inside
            // the scope, so that a failure lets the worker go before the scope joins the stop.
            let released = Lift::releasing(&go);
            assert!(
                scheduler
                    .spawn_boxed(
                        Band::Service,
                        TaskTraits::default(),
                        Box::new(move |_| {
                            begun.store(true, Ordering::Release);
                            held_until(&let_go);
                        }),
                    )
                    .is_ok()
            );
            assert!(
                until(|| began.load(Ordering::Acquire)),
                "the worker of service never took the task"
            );
            let hold_at_rest_raised = Lift::holding(&slot.state.hold_at_rest);
            let stop = scope.spawn(|| scheduler.stop_here());
            assert!(until(|| shared.stopping.load(Ordering::Acquire)));
            std::thread::sleep(STOP_STILL_WAITS);
            assert!(
                !stop.is_finished(),
                "the stop returned while the worker of service was at work"
            );
            drop(released);
            assert!(
                until(|| slot.state.held_at_rest.load(Ordering::Acquire)),
                "the worker of service never came to its rest"
            );
            let returned =
                t3dd_base::test_support::until_within(STOP_RETURNS_WITHIN, TEST_POLL, &mut || {
                    stop.is_finished()
                });
            let still_held = slot.state.held_at_rest.load(Ordering::Acquire);
            drop(hold_at_rest_raised);
            assert!(stop.join().is_ok());
            assert!(still_held, "the worker of service was let go too early");
            assert!(
                returned,
                "the stop waited for the way out of a worker at rest"
            );
        });
        assert!(
            until(|| slot.occupant() == Occupant::Free),
            "the worker of service let go after the stop never left"
        );
    }

    /// `grow` reads the stop before each thread it starts: a handle of control that passed its
    /// look at the stop before the stop came starts no worker after it, and says the stop.
    #[test]
    fn grow_starts_no_worker_once_the_stop_is_written() {
        let config = SchedulerConfig::for_tests(0, 1);
        let (scheduler, topology) =
            started_with_provider(&SchedulerConfig::for_tests(0, 0), Box::new(NativeThreads));
        let shared = &scheduler.shared;
        let resolved = match super::resolve_judged(
            &config,
            &shared.worker_rules,
            &topology,
            0,
            shared.provider.max_threads(),
            None,
        ) {
            Ok((resolved, _)) => resolved,
            Err(error) => panic!("not resolved: {error}"),
        };
        let control = scheduler.control();
        let _report = scheduler.stop_here();
        assert!(matches!(
            control.grow(Family::Service, 1, &resolved),
            Err(TaskError::Stopping)
        ));
        assert_eq!(shared.workers_of(Family::Service), 0, "no worker started");
        assert!(!shared.sleep.timekeeper_alive(), "no timekeeper started");
    }

    /// `stop_here` from a thread outside every task waits for a task under way: one worker of
    /// frame, none of service; a boxed task notes it began, then waits for a signal of the test.
    /// The stop, asked from a thread of the test, poses its wait; the test reads it has not
    /// returned, then lets the task go: the stop returns once the task ended and the worker
    /// left.
    #[test]
    fn stop_here_waits_for_a_task_under_way() {
        let config = SchedulerConfig::for_tests(1, 0);
        let (scheduler, _) = started_with_provider(&config, Box::new(NativeThreads));
        let began = Arc::new(AtomicBool::new(false));
        let finished = Arc::new(AtomicBool::new(false));
        let returned = AtomicBool::new(false);
        let (release, released) = std::sync::mpsc::channel::<()>();
        let task = {
            let began = Arc::clone(&began);
            let finished = Arc::clone(&finished);
            Box::new(move |_: &TaskContext<'_>| {
                began.store(true, Ordering::Release);
                let _ = released.recv();
                finished.store(true, Ordering::Release);
            })
        };
        assert!(
            scheduler
                .spawn_boxed(Band::Frame, TaskTraits::default(), task)
                .is_ok()
        );
        assert!(
            until(|| began.load(Ordering::Acquire)),
            "the worker never took the task"
        );
        let (report, finished_at_return) = std::thread::scope(|scope| {
            let stop = scope.spawn(|| {
                let report = scheduler.stop_here();
                returned.store(true, Ordering::Release);
                (report, finished.load(Ordering::Acquire))
            });
            assert!(
                until(|| scheduler.shared.waiter_waits.load(Ordering::SeqCst)
                    || returned.load(Ordering::Acquire)),
                "the stop neither waited nor returned"
            );
            assert!(
                !returned.load(Ordering::Acquire),
                "the stop returned with a task under way"
            );
            assert!(release.send(()).is_ok());
            match stop.join() {
                Ok(outcome) => outcome,
                Err(_) => panic!("the stop panicked"),
            }
        });
        assert!(
            finished_at_return,
            "the stop returned before the task ended"
        );
        assert_eq!(
            report.workers_left, 0,
            "a worker of frame is still in place"
        );
    }

    /// The threads of the system for the first thread asked, refused for every other; each body
    /// started counted as it ends.
    struct FirstThreadOnly {
        asked: AtomicU32,
        ended: Arc<AtomicU32>,
    }

    impl ThreadProvider for FirstThreadOnly {
        fn spawn(
            &self,
            name: &str,
            stack_bytes: usize,
            body: Box<dyn FnOnce() + Send>,
        ) -> Result<(), TaskError> {
            if self.asked.fetch_add(1, Ordering::AcqRel) > 0 {
                return Err(TaskError::ThreadSpawnFailed {
                    reason: "the provider of the test gives one thread",
                });
            }
            let ended = Arc::clone(&self.ended);
            NativeThreads.spawn(
                name,
                stack_bytes,
                Box::new(move || {
                    body();
                    ended.fetch_add(1, Ordering::AcqRel);
                }),
            )
        }

        fn max_threads(&self) -> u32 {
            NativeThreads.max_threads()
        }

        fn caller_may_block(&self) -> bool {
            true
        }
    }

    /// Fixed (test): the bound of the wait of a start for its workers, short.
    const SHORT_START_WAIT: NanoDuration = NanoDuration(20_000_000);

    /// The start waits for two waited workers: one came into its turns then left, the other,
    /// alive, has not come yet — the one that left never stands for it, and the start waits to
    /// its bound.
    #[test]
    fn a_waited_worker_that_came_then_left_never_stands_for_another() {
        let mut config = SchedulerConfig::for_tests(0, 0);
        config.service_start_wait = SHORT_START_WAIT;
        let scheduler = crate::test_support::threadless_on(&config, &one_level_machine(1));
        let shared = &scheduler.shared;
        // Two were alive; the first came, then left.
        shared.waited_live.store(2, Ordering::Release);
        shared.waited_entered.store(1, Ordering::Release);
        shared.waited_entered_gone.store(1, Ordering::Release);
        shared.waited_live.store(1, Ordering::Release);
        let started = shared.clock.now();
        super::wait_for_waited_workers(shared, 2, started);
        assert!(
            shared.clock.now().saturating_since(started) >= SHORT_START_WAIT,
            "the start went on before the waited worker alive came"
        );
    }

    /// A provider that runs every thread but drops the body of the pinger of the calibration
    /// of the wake without running it.
    struct DropsThePinger;

    impl ThreadProvider for DropsThePinger {
        fn spawn(
            &self,
            name: &str,
            stack_bytes: usize,
            body: Box<dyn FnOnce() + Send>,
        ) -> Result<(), TaskError> {
            if name == crate::sleep::WAKE_CALIBRATION_THREADS[0] {
                drop(body);
                return Ok(());
            }
            NativeThreads.spawn(name, stack_bytes, body)
        }

        fn max_threads(&self) -> u32 {
            NativeThreads.max_threads()
        }

        fn caller_may_block(&self) -> bool {
            true
        }
    }

    /// A provider that accepts the body of the pinger of the calibration of the wake, then drops
    /// it unrun: the ponger is told the calibration is done, ends, and the start returns.
    #[test]
    fn a_pinger_dropped_unrun_never_holds_the_start() {
        let mut config = SchedulerConfig::for_tests(0, 0);
        config.spin_round_trips = config.spin_round_trips.max(1);
        let topology = one_level_machine(TEST_CORES);
        let started = Arc::new(AtomicBool::new(false));
        let done = Arc::clone(&started);
        let _starting = std::thread::spawn(move || {
            let scheduler = Scheduler::start_with(&config, &topology, Box::new(DropsThePinger));
            done.store(true, Ordering::Release);
            drop(scheduler);
        });
        assert!(
            until(|| started.load(Ordering::Acquire)),
            "the start waits for a ponger nobody ends"
        );
    }

    /// A stop asked from a task waits for nobody; the drop of the scheduler after it, on a
    /// thread that may block, stops it again and waits: a host that asked the stop from a task
    /// never drops a scheduler whose workers still run.
    #[test]
    fn a_drop_after_a_stop_from_a_task_waits_for_the_workers() {
        let config = SchedulerConfig::for_tests(1, 0);
        let (scheduler, _) = started_with_provider(&config, Box::new(NativeThreads));
        let shared = Arc::clone(&scheduler.shared);
        let before = super::STOPS_THAT_WAITED.with(core::cell::Cell::get);
        let _ = crate::participant::caller::unmarked_task(|| scheduler.stop_here());
        assert_eq!(
            super::STOPS_THAT_WAITED.with(core::cell::Cell::get),
            before,
            "a stop from a task waited"
        );
        drop(scheduler);
        assert_eq!(
            super::STOPS_THAT_WAITED.with(core::cell::Cell::get) - before,
            1,
            "the drop after a stop from a task did not wait"
        );
        assert_eq!(workers_in_place(&shared), 0, "a worker still runs");
    }

    /// A start whose family fails to grow takes its own wait off before it returns its error:
    /// the stop of its drop poses its wait — one stop on this thread — and every worker it
    /// started ends.
    #[test]
    fn a_start_that_fails_to_grow_waits_for_the_workers_it_started() {
        let config = SchedulerConfig::for_tests(2, 0);
        let topology = one_level_machine(TEST_CORES);
        let ended = Arc::new(AtomicU32::new(0));
        let provider = FirstThreadOnly {
            asked: AtomicU32::new(0),
            ended: Arc::clone(&ended),
        };
        let before = super::STOPS_THAT_WAITED.with(core::cell::Cell::get);
        let started = Scheduler::start_with(&config, &topology, Box::new(provider));
        assert!(
            matches!(started, Err(TaskError::ThreadSpawnFailed { .. })),
            "the second worker was refused"
        );
        assert_eq!(
            super::STOPS_THAT_WAITED.with(core::cell::Cell::get) - before,
            1,
            "the stop of the failed start did not wait"
        );
        assert!(
            until(|| ended.load(Ordering::Acquire) == 1),
            "the worker the start began never ended"
        );
    }

    /// A worker asked once the stop is written — its caller read the stop just before — makes no
    /// thread and gives its place back: none is born behind a stop that said every worker left.
    /// Fault posed: the stop not read again once the place is taken → a thread is asked.
    #[test]
    fn no_worker_is_born_behind_a_stop() {
        let config = SchedulerConfig::for_tests(0, 0);
        let (scheduler, _) = started_with_provider(&config, Box::new(NativeThreads));
        assert_eq!(scheduler.stop_here().workers_left, 0);
        let shared = &scheduler.shared;
        let holds = Arc::strong_count(shared);
        for (family, waited) in [
            (super::Family::Frame, false),
            (super::Family::Service, false),
            (super::Family::Service, true),
        ] {
            assert!(matches!(
                super::spawn_worker(shared, 0, family, super::BirthPlacement::default(), waited),
                Err(TaskError::Stopping)
            ));
            assert_eq!(workers_in_place(shared), 0);
            assert_eq!(Arc::strong_count(shared), holds, "a thread was made");
        }
        assert_eq!(shared.live_workers.load(Ordering::Acquire), 0);
    }

    /// The system refuses the thread that would replace the last worker of service lost to a
    /// panic: the place is given back, no worker is counted, the work of the service waits, and
    /// the stop ends with no worker left. Fault posed: the worker refused still counted → the
    /// count of live workers stays at one.
    #[test]
    fn a_replacement_of_service_refused_by_the_system_leaves_a_clean_stop() {
        let mut config = SchedulerConfig::for_tests(0, 1);
        config.graph.panic_on_system = crate::graph::PanicPolicy::Stop;
        let provider = FirstThreadOnly {
            asked: AtomicU32::new(0),
            ended: Arc::new(AtomicU32::new(0)),
        };
        let (scheduler, _) = started_with_provider(&config, Box::new(provider));
        let shared = &scheduler.shared;
        // The thread of the one worker holds the state of the scheduler until its last act.
        let holds = Arc::strong_count(shared);
        let service = |run: Box<dyn FnOnce(&crate::TaskContext<'_>) + Send>| {
            scheduler
                .spawn_boxed(Band::Service, TaskTraits::default(), run)
                .unwrap_or_else(|error| panic!("{error}"))
        };
        service(Box::new(|_| {
            panic!("a task of the service panics under stop")
        }));
        let waits = service(Box::new(|_| {}));
        assert!(
            until(|| Arc::strong_count(shared) < holds),
            "the worker that panicked never ended"
        );
        assert_eq!(shared.live_workers.load(Ordering::Acquire), 0);
        assert_eq!(workers_in_place(shared), 0);
        assert!(!scheduler.is_finished(waits), "nobody could play it");
        assert_eq!(scheduler.stop().workers_left, 0);
    }

    /// A configuration no registry resolved (a test, a bench) has no class of service: the
    /// scheduler takes the rules the settings derive, on the kind of its host — `prompt` under
    /// Windows; elsewhere `standard` on one level; with slower levels, `economy` for every kind: a
    /// host that plays no image takes it on every system, and a host that plays images (or of a
    /// kind unknown) takes `idle` under macOS, lifted to its floor, `economy`, and
    /// `economy` elsewhere.
    #[test]
    fn the_default_config_takes_the_rule_of_its_host() {
        use t3dd_base::HostKind;

        let kinds = [
            None,
            Some(HostKind::Game),
            Some(HostKind::Editor),
            Some(HostKind::Tool),
            Some(HostKind::Server),
        ];
        let one = one_level_machine(TEST_CORES);
        let two = levels_machine(&[("Performance", 4), ("Efficiency", 4)]);
        assert_eq!(SchedulerConfig::default().service_class, None);
        for host_kind in kinds {
            let config = SchedulerConfig {
                host_kind,
                ..SchedulerConfig::default()
            };
            for (topology, elsewhere) in
                [(&one, ThreadClass::Standard), (&two, ThreadClass::Economy)]
            {
                let expected = if cfg!(target_os = "windows") {
                    ThreadClass::Prompt
                } else {
                    elsewhere
                };
                let resolved =
                    super::resolve_all(&config, &config.worker_rules, topology, 0, u32::MAX);
                assert_eq!(
                    resolved.service_class,
                    expected,
                    "{host_kind:?}, {} levels",
                    topology.levels_in_use()
                );
            }
        }
    }

    /// The thread that plays the work of service of a game, and the one that plays the work a
    /// person waits for, read their own class: never the lowest of the system, which leaves a
    /// thread without a core for as long as other programs fill the machine. Nothing loads the
    /// machine here: the class alone is read. Fault seen failing: the floor of the class of
    /// service at `idle` under the systems of Apple.
    #[test]
    fn the_threads_of_service_of_a_game_read_a_class_that_keeps_a_core() -> Result<(), TaskError> {
        let topology = levels_machine(&[("Performance", 4), ("Efficiency", 4)]);
        let mut config = SchedulerConfig::for_tests(0, 1);
        config.host_kind = Some(t3dd_base::HostKind::Game);
        config.service_class = None;
        config.waited_workers = 1;
        config.waited_class = SchedulerConfig::default().waited_class;
        let waited_class = config.waited_class;
        let scheduler = Scheduler::start(&config, &topology)?;
        let service_class = if cfg!(target_os = "windows") {
            ThreadClass::Prompt
        } else {
            ThreadClass::Economy
        };
        for (waited, expected) in [(false, service_class), (true, waited_class)] {
            let read = Arc::new(std::sync::OnceLock::new());
            let told = Arc::clone(&read);
            let _task = scheduler.spawn_boxed(
                Band::Service,
                TaskTraits {
                    waited,
                    ..TaskTraits::default()
                },
                Box::new(move |_| {
                    let _first = told.set((
                        crate::participant::posed_class_here(),
                        t3dd_topology::current_thread_class(),
                    ));
                }),
            )?;
            assert!(until(|| read.get().is_some()), "waited: {waited}");
            let Some((posed, system)) = read.get().copied() else {
                return Ok(());
            };
            assert_eq!(posed, Some(expected), "waited: {waited}");
            // A system that reads no class back says so; under Apple and Android it reads it.
            assert!(
                system == t3dd_topology::ReadBack::Exact(expected)
                    || (system == t3dd_topology::ReadBack::NotReadable
                        && !cfg!(any(target_vendor = "apple", target_os = "android"))),
                "waited: {waited}, {system:?}"
            );
        }
        scheduler.stop();
        Ok(())
    }

    /// Every frame worker has a unit: in its domain while the units of the frame hold it, then
    /// the units of the frame again from the first, `rank % count` (a choice of the agent that
    /// drives the work, 2026-12-18), so that no worker vanishes from the count of each level.
    #[test]
    fn every_frame_worker_has_a_unit() {
        // Fixed (test): the fast units of the plan of the test, and the workers past them.
        const FAST: u16 = 4;
        const WORKERS: usize = 6;
        let topology = levels_machine(&[("fast", FAST), ("slow", FAST)]);
        let plan = t3dd_topology::WorkerPlan {
            frame: 2,
            service: 1,
            blocking: 1,
            oversubscribed: false,
            units: u32::from(FAST) * 2,
            fast_units: u32::from(FAST),
            frame_domains: vec![0, 0],
            service_domains: Vec::new(),
            frame_units: t3dd_topology::UnitSet::range(0, FAST),
            kept_free: t3dd_topology::UnitSet::default(),
        };
        let units: Vec<Option<u16>> = (0..WORKERS)
            .map(|rank| super::SchedulerControl::frame_worker_unit(&topology, &plan, rank))
            .collect();
        assert_eq!(
            units,
            [Some(0), Some(1), Some(2), Some(3), Some(0), Some(1)],
            "each rank its unit, past the units of the frame from the first again"
        );
        let none = t3dd_topology::WorkerPlan {
            frame_units: t3dd_topology::UnitSet::default(),
            frame_domains: Vec::new(),
            ..plan
        };
        assert_eq!(
            super::SchedulerControl::frame_worker_unit(&topology, &none, 0),
            None,
            "no unit without units of the frame"
        );
    }
}
