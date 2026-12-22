//! The player of a loop: the attachment by which the thread of a loop that sleeps between two
//! turns — the conductor of the frame, the loop of a host without a track — plays the work of a
//! family without a worker (`task.frame_workers` or `task.service_workers` at 0: the work passes
//! on the caller). Written once for every such loop.
//!
//! It plays behind the frontier of a worker (§3.24 « 1 bis »): a task of the application that
//! panics never ends the loop, which has the rest of the program to run and the files of the
//! player to write.
//!
//! While the service has no worker, the loop sleeps among the sleepers of the service
//! ([`LoopSleep`]): who posts a task of the service wakes it as it would wake a worker, and nothing
//! is added to a post while workers of service exist. It keeps no role of keeper of time: it reads
//! the deadline of the timers as it falls asleep, and a deadline posed after wakes it.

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

/// The sleep of a loop, from its last look at the work to its wake: while the service has no
/// worker, the player of the loop is among its sleepers. Dropped once the loop woke.
#[must_use = "the loop is among the sleepers only while this is held"]
pub struct LoopSleep<'a> {
    until: Option<Nanos>,
    /// The scheduler and the place among the sleepers of the service; none when the service has
    /// workers.
    among: Option<(&'a Shared, usize)>,
}

impl<'a> LoopSleep<'a> {
    /// A sleep that nothing of the scheduler ends, until `until`.
    pub(super) const fn alone(until: Option<Nanos>) -> Self {
        Self { until, among: None }
    }

    /// The sleep of the participant of `place`, until `until` or the deadline of the timers. With
    /// workers of service, one read and nothing else. Without, as a worker does: its bit, a
    /// barrier, then its last look; a poster writes its work, passes a barrier, then reads the
    /// bits, so one of the two sees the other. `None` when that look sees work of the service it
    /// takes: the work of a frame alone never keeps the loop awake, the workers of the frame play
    /// it.
    pub(super) fn among_the_service(
        shared: &'a Shared,
        place: usize,
        until: Option<Nanos>,
    ) -> Option<Self> {
        if shared.family_size(Family::Service) != 0 {
            return Some(Self::alone(until));
        }
        shared.sleep.sleepers[Family::Service.rank()].insert(place, Ordering::SeqCst);
        fence(Ordering::SeqCst);
        // Dropped on the way out without a sleep, its bit is taken off.
        let mut sleep = Self {
            until,
            among: Some((shared, place)),
        };
        if sleeper_work(shared, Family::Service) == SleeperWork::Anyone || perf_hint_pending(shared)
        {
            return None;
        }
        if let Some(deadline) = shared.sleep.deadline_of_sleepers() {
            sleep.until = Some(until.map_or(deadline, |until| until.min(deadline)));
        }
        Some(sleep)
    }

    /// The instant the loop sleeps to at most; `None`: until it is woken.
    pub const fn until(&self) -> Option<Nanos> {
        self.until
    }
}

impl Drop for LoopSleep<'_> {
    /// Its bit taken off. Taken by who woke it, it counted as searching from then on: the count is
    /// given back by the rule of a participant that leaves, so that a wake left to it is passed on.
    fn drop(&mut self) {
        if let Some((shared, place)) = self.among
            && !shared.sleep.sleepers[Family::Service.rank()].remove(place, Ordering::SeqCst)
        {
            stop_searching(shared, Family::Service, place, StopSearch::Leaving);
        }
    }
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
    /// meanwhile, or the service lost its last worker since the loop looked. One read of a count
    /// while the service has workers.
    pub fn falls_asleep(&self, until: Option<Nanos>) -> Option<LoopSleep<'_>> {
        match &self.attached {
            Some((attached, _)) => attached.falls_asleep(until),
            // Without a place, no post finds it: it takes one by playing first, unless refused.
            None if self.shared.family_size(Family::Service) == 0 && !self.refused => None,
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

    use t3dd_topology::ThreadClass;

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

    /// The loop asleep is woken by a task of the service, once, and declines to sleep before that
    /// task; a task of the frame, which the workers of the frame play, does neither, whatever
    /// `task.service_helps_frame` says. Faults posed: the bit of the loop left out of the sleepers;
    /// the service told of each task of the frame while it has no worker.
    #[test]
    fn a_loop_asleep_is_woken_by_the_service_alone() -> Result<(), TaskError> {
        let mut config = SchedulerConfig::for_tests(0, 0);
        config.service_helps_frame = crate::Choice::On;
        let (scheduler, mut player, wakes) = at_rest(&config)?;
        let post = |band| scheduler.spawn_boxed(band, TaskTraits::default(), Box::new(|_| {}));
        {
            let _asleep = player.falls_asleep(None).ok_or(TaskError::Stopping)?;
            post(Band::Frame)?;
            assert_eq!(wakes.taken(), 0, "woken by a task of the frame");
            post(Band::Service)?;
            post(Band::Service)?;
            assert_eq!(wakes.taken(), 1, "one wake for the loop");
        }
        assert!(
            player.falls_asleep(None).is_none(),
            "asleep before a task of the service"
        );
        assert!(player.pump(&scheduler, NanoDuration(u64::MAX))?.idle);
        post(Band::Frame)?;
        assert!(
            player.falls_asleep(None).is_some(),
            "kept awake by a task of the frame"
        );
        assert_eq!(scheduler.shared.sleep.searching(Family::Service), 0);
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
