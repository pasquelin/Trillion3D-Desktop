//! The player of a loop: the attachment by which the thread of a loop that sleeps between two
//! turns — the conductor of the frame, the loop of a host without a track — plays the work of a
//! family without a worker (`task.frame_workers` or `task.service_workers` at 0: the work passes
//! on the caller). Written once for every such loop.
//!
//! It plays behind the frontier of a worker (§3.24 « 1 bis »): a task of the application that
//! panics never ends the loop, which has the rest of the program to run and the files of the
//! player to write.
//!
//! The loop sleeps among the sleepers of each family without a worker ([`LoopSleep`]): who posts a
//! task of that family wakes it as it would wake a worker, and nothing is added to a post while
//! both families have workers. It keeps no role of keeper of time: without a worker of service, it
//! reads the deadline of the timers as it falls asleep, and a deadline posed after wakes it.

use core::sync::atomic::{Ordering, fence};
use std::panic::{AssertUnwindSafe, catch_unwind, resume_unwind};
use std::sync::Arc;
use std::task::Waker;

use t3dd_base::sync::MutexThroughPoison;
use t3dd_base::{NanoDuration, Nanos};

use super::perf_hint::perf_hint_pending;
use super::take::{SleeperWork, sleeper_work};
use super::worker::Frontier;
use super::{AttachedThread, Family, PumpReport, Scheduler, Shared, TaskError};
use crate::diagnostics::PanicSource;
use crate::sleep::{StopSearch, stop_searching};
use crate::threads::CoreOccupancy;

/// The sleep of a loop, from its last look at the work to its wake: the player of the loop is among
/// the sleepers of each family without a worker. Dropped once the loop woke.
#[must_use = "the loop is among the sleepers only while this is held"]
pub struct LoopSleep<'a> {
    until: Option<Nanos>,
    /// The scheduler, the place of the player, and the families it sleeps among; none when each
    /// family has a worker.
    among: Option<(&'a Shared, usize, WithoutWorker)>,
}

impl<'a> LoopSleep<'a> {
    /// A sleep that nothing of the scheduler ends, until `until`.
    pub(super) const fn alone(until: Option<Nanos>) -> Self {
        Self { until, among: None }
    }

    /// The sleep of the participant of `place`, until `until` or, without a worker of service, the
    /// deadline of the timers. With workers of both families, two reads and nothing else. Without,
    /// as a worker does: its bit in each family without a worker, a barrier, then its last look at
    /// the work of each; a poster writes its work, passes a barrier, then reads the bits, so one of
    /// the two sees the other. `None` when that look sees work it takes. The work of a family that
    /// has workers never keeps the loop awake: they play it.
    pub(super) fn among_the_sleepers(
        shared: &'a Shared,
        place: usize,
        until: Option<Nanos>,
    ) -> Option<Self> {
        let families = without_worker(shared);
        if families.iter().all(Option::is_none) {
            return Some(Self::alone(until));
        }
        for family in families.iter().flatten() {
            shared.sleep.sleepers[family.rank()].insert(place, Ordering::SeqCst);
        }
        fence(Ordering::SeqCst);
        // Dropped on the way out without a sleep, its bits are taken off.
        let mut sleep = Self {
            until,
            among: Some((shared, place, families)),
        };
        let mut served = families.iter().flatten();
        if served.any(|family| sleeper_work(shared, *family) == SleeperWork::Anyone) {
            return None;
        }
        // The hint and the timers are the service's.
        if families.contains(&Some(Family::Service)) {
            if perf_hint_pending(shared) {
                return None;
            }
            if let Some(deadline) = shared.sleep.deadline_of_sleepers() {
                sleep.until = Some(until.map_or(deadline, |until| until.min(deadline)));
            }
        }
        Some(sleep)
    }

    /// The instant the loop sleeps to at most; `None`: until it is woken.
    pub const fn until(&self) -> Option<Nanos> {
        self.until
    }
}

impl Drop for LoopSleep<'_> {
    /// Its bits taken off. One taken by who woke it, it counted as searching in that family from
    /// then on: the count is given back by the rule of a participant that leaves, so that a wake
    /// left to it is passed on.
    fn drop(&mut self) {
        let Some((shared, place, families)) = self.among else {
            return;
        };
        for family in families.into_iter().flatten() {
            if !shared.sleep.sleepers[family.rank()].remove(place, Ordering::SeqCst) {
                stop_searching(shared, family, place, StopSearch::Leaving);
            }
        }
    }
}

/// The families without a worker, whose work passes on the caller.
type WithoutWorker = [Option<Family>; Family::COUNT];

/// The families without a worker now: one read of a count each.
fn without_worker(shared: &Shared) -> WithoutWorker {
    Family::ALL.map(|family| (shared.family_size(family) == 0).then_some(family))
}

/// A loop that has a player: what wakes it (`Shared::loops`).
pub(crate) struct PlayingLoop {
    /// The number of its player.
    number: u64,
    waker: Waker,
}

/// Wakes every loop that has a player, attached or not: a family lost its last worker. The counts
/// written before; a loop that read those of before wakes, and reads them again.
pub(super) fn wake_loops(shared: &Shared) {
    for playing in shared.loops.locked().iter() {
        playing.waker.wake_by_ref();
    }
}

/// The attachment by which the thread of a loop plays what has no worker: a `Participant`, on the
/// place the scheduler keeps for it (`Scheduler::attach_conductor_player`), made the first time it
/// plays and kept until the loop gives it back (`leave`), a panic not taken up, or the fall of the
/// player. A loop that never plays takes no place, no arena.
pub struct LoopPlayer {
    shared: Arc<Shared>,
    /// Its number among the loops of the scheduler.
    number: u64,
    /// What ends the sleep of the loop.
    waker: Waker,

    /// The name of the participant, for the diagnostics.
    name: &'static str,
    /// The family `task.worker_panicked` names for a panic it caught: that of the loop, whatever
    /// the band of the task.
    family: Family,
    attached: Option<(AttachedThread, Frontier)>,
    /// The scheduler refused its last attachment: the loop sleeps all the same.
    refused: bool,
}

impl LoopPlayer {
    /// The player of a loop on `scheduler`, not attached yet, whose participant is named `name`; a
    /// panic it catches is told as one of `family`. `waker` ends the sleep of the loop, or its next
    /// one when it comes while the loop is awake.
    pub fn new(scheduler: &Scheduler, name: &'static str, family: Family, waker: Waker) -> Self {
        let shared = Arc::clone(&scheduler.shared);
        let number = {
            let mut loops = shared.loops.locked();
            // Past every number held: never one of two players at once.
            let number = loops.iter().map(|held| held.number + 1).max().unwrap_or(0);
            loops.push(PlayingLoop {
                number,
                waker: waker.clone(),
            });
            number
        };
        Self {
            shared,
            number,
            waker,
            name,
            family,
            attached: None,
            refused: false,
        }
    }

    /// The loop is about to sleep until `until` at most (`AttachedThread::falls_asleep`), after a
    /// play that left nothing: the sleep to make, or `None` when it must play instead — work came
    /// meanwhile, or a family lost its last worker since the loop looked. Two reads of a count
    /// while both families have workers.
    pub fn falls_asleep(&self, until: Option<Nanos>) -> Option<LoopSleep<'_>> {
        match &self.attached {
            Some((attached, _)) => attached.falls_asleep(until),
            // Without a place, no post finds it: it takes one by playing first, unless refused.
            None if !self.refused && without_worker(&self.shared).iter().any(Option::is_some) => {
                None
            }
            None => Some(LoopSleep::alone(until)),
        }
    }

    /// The loop has nothing left to play: each family has a worker again, or it helped only once.
    /// Its player gives its place and its arena back; it attaches again the next time it plays.
    /// Without this, a player that plays no more would say no more that its cache of the graphs is
    /// clean, and no graph replaced since would ever be freed (§3.7). Off an image.
    pub fn leave(&mut self) {
        self.attached = None;
    }

    /// The player, attached, plays nothing now but may later: it says its cache of the graphs is
    /// clean, as a participant at its rest. A few reads; nothing when it is not attached.
    pub fn rest(&mut self) {
        if let Some((attached, _)) = &mut self.attached {
            attached.at_rest();
        }
    }

    /// Plays as `AttachedThread::pump` does, over `budget`, on the calling thread, attached to
    /// `scheduler` the first time.
    ///
    /// A task that panics ends the slice, counted as one that ran, work perhaps left. The panic is
    /// counted and told as one of a worker. Taken up, the player plays on at its next slice; under
    /// `task.panic.on_system = stop`, it gives its place back, and the engine stops in order.
    ///
    /// # Errors
    ///
    /// Those of `Scheduler::attach_conductor_player`, asked again at the next call, and of
    /// `AttachedThread::pump`.
    ///
    /// # Panics
    ///
    /// A panic of the engine, or of a site no guard covers, goes on to the caller.
    pub fn pump(
        &mut self,
        scheduler: &Scheduler,
        budget: NanoDuration,
    ) -> Result<PumpReport, TaskError> {
        self.play(scheduler, |attached| attached.pump(budget))
    }

    /// `pump`, the bands of the service taken whatever workers of the service exist
    /// (`AttachedThread::pump_service`).
    ///
    /// # Errors
    ///
    /// Those of `pump`.
    ///
    /// # Panics
    ///
    /// As `pump`.
    pub fn pump_service(
        &mut self,
        scheduler: &Scheduler,
        budget: NanoDuration,
    ) -> Result<PumpReport, TaskError> {
        self.play(scheduler, |attached| attached.pump_service(budget))
    }

    /// One slice, `turn`, behind the frontier.
    fn play(
        &mut self,
        scheduler: &Scheduler,
        turn: impl FnOnce(&mut AttachedThread) -> Result<PumpReport, TaskError>,
    ) -> Result<PumpReport, TaskError> {
        let (attached, frontier) = match self.attached {
            Some(ref mut held) => held,
            None => {
                let attached =
                    scheduler.attach_conductor_player(self.name, CoreOccupancy::Sleeping);
                self.refused = attached.is_err();
                let attached = attached?;
                attached.woken_by(self.waker.clone());
                self.attached.insert((attached, Frontier::born()))
            }
        };
        let turned = catch_unwind(AssertUnwindSafe(|| {
            frontier.let_go();
            turn(attached)
        }));
        let payload = match turned {
            Ok(played) => return played,
            Err(payload) => payload,
        };
        if let Err((source, payload)) = attached.caught(frontier, self.family, self.name, payload) {
            // Its place given back before the panic is let go, or goes on.
            self.attached = None;
            match source {
                PanicSource::Application => crate::diagnostics::let_go_caught(payload),
                PanicSource::Engine => resume_unwind(payload),
            }
        }
        Ok(PumpReport {
            ran: 1,
            idle: false,
        })
    }
}

impl Drop for LoopPlayer {
    fn drop(&mut self) {
        self.shared
            .loops
            .locked()
            .retain(|held| held.number != self.number);
    }
}

#[cfg(test)]
pub(super) mod tests {
    use core::sync::atomic::AtomicU32;
    use std::task::Wake;

    use t3dd_topology::test_support::TEST_CORES;
    use t3dd_topology::{CpuTopology, ThreadClass};

    use super::*;
    use crate::test_support::threadless_on_one_core;
    use crate::{Band, SchedulerConfig, TaskTraits};

    /// The player of a test loop on `scheduler`, woken by `waker`.
    fn player_of(scheduler: &Scheduler, waker: Waker) -> LoopPlayer {
        LoopPlayer::new(scheduler, "test-loop-player", Family::Service, waker)
    }

    /// Counts the wakes of a loop.
    #[derive(Default)]
    pub(in crate::participant) struct Wakes(AtomicU32);

    impl Wake for Wakes {
        fn wake(self: Arc<Self>) {
            self.0.fetch_add(1, Ordering::AcqRel);
        }
    }

    impl Wakes {
        /// The wakes since the last look.
        pub(in crate::participant) fn taken(&self) -> u32 {
            self.0.swap(0, Ordering::AcqRel)
        }
    }

    /// A scheduler without a worker, and the attached player of a loop on it, nothing left to
    /// play, its wakes counted.
    fn at_rest(config: &SchedulerConfig) -> Result<(Scheduler, LoopPlayer, Arc<Wakes>), TaskError> {
        let scheduler = threadless_on_one_core(config);
        let wakes = Arc::new(Wakes::default());
        let mut player = player_of(&scheduler, Waker::from(Arc::clone(&wakes)));
        assert!(
            player.falls_asleep(None).is_none(),
            "asleep where no post finds it"
        );
        assert!(player.pump(&scheduler, NanoDuration(u64::MAX))?.idle);
        Ok((scheduler, player, wakes))
    }

    /// The loop asleep is woken by a task of each family without a worker, once, and declines to
    /// sleep before that task; its counts of searcher are given back in both. Faults posed: the bit
    /// of the loop left out of the sleepers of a family; the count of one kept.
    #[test]
    fn a_loop_asleep_is_woken_by_each_family_without_a_worker() -> Result<(), TaskError> {
        let (scheduler, mut player, wakes) = at_rest(&SchedulerConfig::for_tests(0, 0))?;
        let post = |band| scheduler.spawn_boxed(band, TaskTraits::default(), Box::new(|_| {}));
        for band in [Band::Urgent, Band::Frame, Band::Service] {
            {
                let _asleep = player.falls_asleep(None).ok_or(TaskError::Stopping)?;
                post(band)?;
                post(band)?;
                assert_eq!(wakes.taken(), 1, "one wake for two tasks of {band:?}");
            }
            assert!(
                player.falls_asleep(None).is_none(),
                "asleep before a task of {band:?}"
            );
            assert!(player.pump(&scheduler, NanoDuration(u64::MAX))?.idle);
        }
        {
            let _asleep = player.falls_asleep(None).ok_or(TaskError::Stopping)?;
            post(Band::Frame)?;
            post(Band::Service)?;
        }
        for family in Family::ALL {
            assert_eq!(scheduler.shared.sleep.searching(family), 0, "{family:?}");
        }
        Ok(())
    }

    /// Without a frame worker, a background step given to the frame family is the workers' of
    /// service, all busy here: neither its post nor the end of the last run wakes the loop, which
    /// would not take it (request 216).
    #[test]
    fn a_loop_asleep_is_not_woken_for_a_step_it_does_not_take() -> Result<(), TaskError> {
        let (scheduler, mut player, wakes) = at_rest(&SchedulerConfig::for_tests(0, 0))?;
        let shared = &*scheduler.shared;
        // One worker of service, never asleep: no thread stands for it.
        shared.tunables.wanted[Family::Service.rank()].store(1, Ordering::Relaxed);
        {
            let _asleep = player.falls_asleep(None).ok_or(TaskError::Stopping)?;
            let step = crate::test_support::frame_family();
            scheduler.spawn_boxed(Band::Deferred, step, Box::new(|_| {}))?;
            assert_eq!(wakes.taken(), 0, "woken by the post of the step");
            shared.runs_open.fetch_add(1, Ordering::AcqRel);
            crate::participant::scheduler::close_frame_run(shared);
            assert_eq!(wakes.taken(), 0, "woken by the end of the last run");
            assert!(
                !shared
                    .globals
                    .is_empty(crate::queue::Shelf::DeferredForFrame),
                "the step waits for a worker of service"
            );
        }
        // Nothing for it: it sleeps again, the step still there; a task of a frame wakes it.
        let asleep = player.falls_asleep(None).ok_or(TaskError::Stopping)?;
        scheduler.spawn_boxed(Band::Frame, TaskTraits::default(), Box::new(|_| {}))?;
        assert_eq!(wakes.taken(), 1, "a task it plays wakes it");
        drop(asleep);
        assert!(player.pump(&scheduler, NanoDuration(u64::MAX))?.idle);
        Ok(())
    }

    /// Each family has a worker: the loop asleep is among no sleeper, a post finds it nowhere.
    #[test]
    fn a_loop_asleep_beside_workers_is_among_no_sleeper() -> t3dd_base::test_support::Outcome {
        let machine = CpuTopology::given_one_level(TEST_CORES)?;
        let scheduler = crate::test_support::test_scheduler(&machine)?;
        let mut player = player_of(&scheduler, Waker::noop().clone());
        let _played = player.pump(&scheduler, NanoDuration(0))?;
        let asleep = player.falls_asleep(None).ok_or(TaskError::Stopping)?;
        assert!(asleep.among.is_none(), "a post pays for the loop");
        Ok(())
    }

    /// The loop sleeps until the deadline of the timers at most. One posed nearer wakes it; told to
    /// the participant that keeps time while it waits, it wakes the loop once that participant
    /// works. Fault posed: `pass_time_on` empty.
    #[test]
    fn a_loop_asleep_follows_the_deadline_of_the_timers() -> Result<(), TaskError> {
        static DUE: crate::TaskKind = crate::TaskKind {
            name: "tasks_test.due",
            run: |_, _| {},
        };
        let (scheduler, player, wakes) = at_rest(&SchedulerConfig::for_tests(0, 0))?;
        let shared = &*scheduler.shared;
        let pose = |at| {
            let due = (Nanos(at), &DUE, crate::TaskPayload::default());
            crate::sleep::Sleep::set_deadline(shared, Some(due));
        };
        let far = shared.clock.now().0 + t3dd_base::NS_PER_SECOND * 3_600;
        {
            let _asleep = player.falls_asleep(None).ok_or(TaskError::Stopping)?;
            pose(far);
            assert_eq!(wakes.taken(), 1, "a deadline posed in the sleep");
        }
        // Another participant keeps the time while it waits.
        let keeper = 0;
        assert_eq!(shared.sleep.become_keeper(keeper), Some(Nanos(far)));
        let asleep = player
            .falls_asleep(Some(Nanos(far + 1)))
            .ok_or(TaskError::Stopping)?;
        assert_eq!(asleep.until(), Some(Nanos(far)));
        pose(far - 1);
        assert_eq!(wakes.taken(), 0, "the keeper is told, not the loop");
        shared.sleep.leave_keeper(keeper);
        crate::sleep::pass_time_on(shared);
        assert_eq!(wakes.taken(), 1, "the deadline is left to nobody");
        drop(asleep);
        let again = player.falls_asleep(None).ok_or(TaskError::Stopping)?;
        assert_eq!(again.until(), Some(Nanos(far - 1)));
        Ok(())
    }

    /// The thread of a loop keeps its class while its player plays, and after: a host without a
    /// track never leaves its thread at the class of the conductor. Fault posed: the player
    /// attached as any participant → a class posed on the thread.
    #[test]
    fn the_player_of_a_loop_poses_no_class() -> Result<(), TaskError> {
        let scheduler = threadless_on_one_core(&SchedulerConfig::for_tests(0, 0));
        scheduler.spawn_boxed(Band::Service, TaskTraits::default(), Box::new(|_| {}))?;
        // A thread of its own, whose class nothing posed before.
        let posed = std::thread::scope(|threads| {
            threads
                .spawn(|| {
                    let mut player = player_of(&scheduler, Waker::noop().clone());
                    let ran = player.pump(&scheduler, NanoDuration(u64::MAX))?.ran;
                    let posed = crate::participant::posed_class_here();
                    // The conductor's class changed on the thread: the listing follows it.
                    crate::participant::note_posed_class(ThreadClass::Economy);
                    player.pump(&scheduler, NanoDuration(u64::MAX))?;
                    let listed = scheduler
                        .thread_list()
                        .iter()
                        .find(|record| record.name == "test-loop-player")
                        .map(|record| record.requested);
                    Ok::<_, TaskError>((ran, posed, listed))
                })
                .join()
        });
        assert!(
            matches!(posed, Ok(Ok((1, None, Some(ThreadClass::Economy))))),
            "the task not played, a class posed, or listed wrong: {posed:?}"
        );
        Ok(())
    }
}
