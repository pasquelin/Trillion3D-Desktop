//! The end of the jobs at the stop of the host
//! (docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/005-commandes-la-porte-unique-et-l-enveloppe.md
//! §3.7.1, « L'arrêt de l'hôte dit la fin de chaque travail »): the end of a job is told once,
//! never zero times. First, while the host still gives lots, each job that goes on is cancelled
//! and the ends already deposited are applied (`Registry::cancel_jobs_for_the_stop`); then, once
//! the scheduler stopped, what is left is told cancelled here (`Registry::end_jobs_left`).

use super::{JobSlot, JobState, JobTask, SpawnRefused, cancelled};
use crate::envelope::{CallKind, Envelope};
use crate::error::CommandError;
use crate::ids::InvocationId;
use crate::registry::Registry;
use core::sync::atomic::{Ordering, fence};
use t3dd_base::TrackId;
use t3dd_collections::BoundedQueue;

/// Whether a job of the word of state `word` started and is not over.
fn goes_on(word: u8) -> bool {
    matches!(
        JobState::from_word(word),
        JobState::Running | JobState::Paused | JobState::Finishing
    )
}

impl Registry {
    /// Cancels each job that goes on, once, and gives how many are not over: what the host calls
    /// after each of the lots of its stop, until none is left or its due has passed. A job whose
    /// end is deposited already (`JobState::Finishing`) is not cancelled: a lot applies its end.
    /// From the first call, the end of each job wakes the service, so that a host asleep between
    /// two lots looks again. One walk of the places; nothing allocated here.
    pub fn cancel_jobs_for_the_stop(&self) -> usize {
        self.jobs.stop_waits.store(true, Ordering::Relaxed);
        // Against `end_job`, which writes the state of its job, passes the same barrier, then
        // reads this mark: this walk sees the job over, or its end wakes the service.
        fence(Ordering::SeqCst);
        let mut left = 0;
        for id in self.jobs.listed() {
            let Some(slot) = self.jobs.slot(id) else {
                continue;
            };
            if !goes_on(slot.state.load(Ordering::Acquire)) {
                continue;
            }
            left += 1;
            if !slot.cancel.load(Ordering::Acquire) {
                // Over meanwhile, or its end deposited: nothing to cancel.
                let _asked = self.cancel_job(id);
            }
        }
        left
    }

    /// Closes the table of every open track but the main one (`Registry::close_track`): what a
    /// host whose main track alone still plays its boundary does before it waits for its jobs, so
    /// that the end of a job of another track is told at once, its track closed, never left in a
    /// queue nobody reads.
    pub fn close_every_other_track(&self) {
        self.close_tracks(|track| track != TrackId::MAIN);
    }

    /// Closes the table of every open track that `closes` names.
    fn close_tracks(&self, closes: impl Fn(TrackId) -> bool) {
        for number in 0..self.tracks.iter().count() {
            if let Ok(number) = u16::try_from(number) {
                let track = TrackId::from_raw(number);
                if closes(track) {
                    let _closed = self.close_track(track);
                }
            }
        }
    }

    /// The scheduler stopped with the job `task` still in one of its places, never to be run
    /// again: kept with the jobs the runner refused, `error` saying why, for `end_jobs_left`.
    pub fn keep_job_of_a_stopped_runner(&self, task: JobTask, error: CommandError) {
        if let Err(refused) = self.refused.push(Box::new(SpawnRefused { task, error })) {
            // A place per job: never full; ended at once if it were.
            let SpawnRefused { task, error } = *refused;
            self.end_task_left(task, error);
        }
    }

    /// Tells cancelled, once each, every job not over: the scheduler stopped, no step runs any
    /// more and no lot comes. A job whose last step had begun ends as it began, unless it finished
    /// and its end was still to be applied. Every checkpoint is kept, to resume; an
    /// operation of storage a job waits on is left to the storage. Gives how many it ended.
    pub fn end_jobs_left(&self) -> usize {
        let before = self.jobs_going_on();
        if before == 0 {
            return 0;
        }
        for slot in &self.jobs.slots {
            if let Some(task) = slot.parked.pop() {
                self.end_task_left(task, cancelled());
            }
        }
        while let Some(refused) = self.refused.pop() {
            let SpawnRefused { task, error } = *refused;
            self.end_task_left(task, error);
        }
        for queue in [
            &self.global_front,
            &self.poses,
            &self.ends_from_workers,
            &self.global_queue,
        ] {
            self.cancel_ends_of(queue);
        }
        // Before their tables close, which would tell these ends failed, their track closed.
        for inbound in self.tracks.iter() {
            self.cancel_ends_of(&inbound.inbound);
        }
        self.close_tracks(|_every| true);
        // What the queues above do not hold: a job whose `pending` never found room, held with it.
        for id in self.jobs.listed() {
            if let Some(slot) = self.jobs.slot(id)
                && goes_on(slot.state.load(Ordering::Acquire))
                && !slot.end_told.swap(true, Ordering::AcqRel)
            {
                self.end_job(slot, JobState::Cancelled);
                let words = [u64::from(JobState::Cancelled.byte()), 0];
                self.job_event(true, id, InvocationId::NONE, TrackId::MAIN, words);
            }
        }
        before
    }

    /// How many jobs started and are not over.
    fn jobs_going_on(&self) -> usize {
        let on = |slot: &&JobSlot| goes_on(slot.state.load(Ordering::Acquire));
        self.jobs.slots.iter().filter(on).count()
    }

    /// Ends the job of `task`, which no runner takes any more: as its last step began, a failure
    /// kept with its error, or cancelled, `error` saying why.
    fn end_task_left(&self, mut task: JobTask, error: CommandError) {
        let Some(slot) = self.jobs.slot(task.control.id) else {
            return;
        };
        // Its last step begun, or done, the end of a prepared command still to be posted.
        let prepared = task.envelope.prepared.as_ref();
        let ended = match task.control.closing {
            Some((state, _)) => Some(state),
            None if task.control.ending => prepared.map(|prepared| prepared.outcome),
            None => None,
        };
        let state = match ended {
            Some(state) if state != JobState::Finished || task.decl.apply.is_none() => state,
            _ => {
                task.envelope.fail(error);
                JobState::Cancelled
            }
        };
        // What the preparation of its command handed on goes, never applied.
        task.envelope.release_prepared();
        self.finish_job(slot, task, state);
    }

    /// Ends the job of each end `queue` still holds, by its own failure when it failed, cancelled
    /// otherwise; the calls stay, in their order.
    fn cancel_ends_of(&self, queue: &BoundedQueue<Box<Envelope>>) {
        for _ in 0..queue.len() {
            let Some(envelope) = queue.pop() else {
                break;
            };
            if envelope.kind == CallKind::JobEnd {
                self.answer_gone(envelope, &cancelled());
            } else if let Err(envelope) = queue.push(envelope)
                && envelope.kind != CallKind::SourceEnded
            {
                // Its place, just freed, taken by a call that came meanwhile: answered, never lost.
                self.answer_gone(envelope, &cancelled());
            }
        }
    }
}
