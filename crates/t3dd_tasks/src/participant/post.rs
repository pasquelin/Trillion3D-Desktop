//! Posting a task (§3.6, when the global queue is full): a participant that serves
//! the bands of a frame puts a task of a frame in its own queue, then in the global one,
//! and runs it on the spot when both are full — an attached thread outside a task skips its
//! own queue (amendment 25 point 16); everyone else, and every task of a band of
//! service, goes to the global shelf of its band, refused when it is full — never run on
//! the spot by a thread that does not serve it, never waited for, never lost.

use core::sync::atomic::Ordering;

use super::take::{cap_has_room, helper_takes_after_post, wake_for_waited_token};
use super::{Family, Occupant, Shared, TaskError, unpark_participant};
use crate::counters::Counter;
use crate::fixed::{PooledTask, Posted, TaskKind, TaskPayload, TaskTraits};
use crate::queue::{Band, Shelf, TaskRef};
use crate::sleep::{notify, wake_worker};

/// Who posts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Poster {
    /// A thread that does not participate: the conductor, a dedicated thread, any other.
    Outside,
    /// The participant of this place, from its own thread, inside a task it runs.
    Participant(usize),
    /// The attached participant of this place, from its own thread outside a task it runs —
    /// the start of a run, a post of `AttachedThread` (amendment 25 point 16): a task of a
    /// frame band goes on the global shelf of its band, counted exactly, never in its own
    /// queue, which it may never come back to and whose bit would stay posed.
    Launcher(usize),
}

/// Where a task landed.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Placed {
    /// In a queue.
    Queued(Posted),
    /// The queues the poster may use were full: the poster, which serves the band, runs it
    /// now.
    RunNow(Posted),
}

/// Whether the participant of `place` serves the bands of a frame.
#[inline]
pub(crate) fn serves_frame(shared: &Shared, place: usize) -> bool {
    match shared
        .slots
        .get(place)
        .map(super::ParticipantSlot::occupant)
    {
        Some(Occupant::FrameWorker | Occupant::AttachedParticipant) => true,
        Some(Occupant::ServiceWorker) => shared.tunables.service_helps.load(Ordering::Relaxed),
        _ => false,
    }
}

/// The shelf of a task of `band` with `traits`.
#[inline]
pub(crate) fn shelf_of(band: Band, traits: TaskTraits, frame_helps: bool) -> Shelf {
    if traits.blocking {
        Shelf::Blocking(band)
    } else if band == Band::Deferred && traits.family == Some(Family::Frame) && frame_helps {
        Shelf::DeferredForFrame
    } else {
        Shelf::Band(band)
    }
}

/// Wakes who serves `shelf`, when nobody of the family searches. `in_queue`: the task went
/// into the queue of the participant at `start`, the poster, not on the global shelf.
#[inline]
pub(crate) fn notify_shelf(shared: &Shared, shelf: Shelf, start: usize, in_queue: bool) {
    match shelf {
        Shelf::Band(band @ (Band::Urgent | Band::Frame)) => {
            notify(shared, Family::Frame, start);
            // Under the tail rule, the slow helper leaves the last task to the fast family:
            // woken only for a task it takes (amendment 10 point 2): the poster's queue, when
            // the task went there, then the shelf (amendment 11 point 3). The look comes
            // after the barrier of the wake of the frame, so two posts racing see each other.
            if shared.tunables.service_helps.load(Ordering::Relaxed)
                && (!shared.tunables.tail_fast_only.load(Ordering::Relaxed)
                    || helper_takes_after_post(shared, band, in_queue.then_some(start)))
            {
                notify(shared, Family::Service, start);
            }
        }
        Shelf::DeferredForFrame => {
            // The shelf of steps (amendment 21 point 7): a worker of service if one sleeps —
            // it delays no step —, otherwise, between two runs, a worker of frame. The task
            // pushed, then the looks at the sleepers and at the runs: a barrier between, as a
            // sleeper has between its bit and its last look, and the close of the last run
            // between its write and its look (amendment 10 point 5).
            core::sync::atomic::fence(Ordering::SeqCst);
            if shared.family_size(Family::Service) == 0 {
                // Without workers of service, an attached participant takes it.
                notify(shared, Family::Service, start);
            } else if shared.sleep.searching(Family::Service) == 0
                && wake_worker(shared, Family::Service, start)
            {
                return;
            }
            if super::take::between_runs(shared) {
                notify(shared, Family::Frame, start);
            }
        }
        Shelf::Band(Band::Service | Band::Deferred) | Shelf::Blocking(_) => {
            notify(shared, Family::Service, start);
        }
        Shelf::Waited | Shelf::WaitedUncapped => {
            wake_for_waited(shared, start, shelf == Shelf::Waited);
        }
        Shelf::Preparation | Shelf::PreparationWaited => {
            // A helper of preparation asleep and allowed first, while a window is open; else, as
            // an indivisible step. The token pushed, a barrier, then the looks.
            core::sync::atomic::fence(Ordering::SeqCst);
            crate::preparation::wake_for_shelf(shared);
        }
        Shelf::Indivisible => {
            // A worker of service takes it at once; without any, an attached participant takes it
            // between two runs only: woken now when no run is open, by the close of the last run
            // otherwise. The token pushed, a barrier, then the look at the runs, as the close has
            // between its write and its look.
            core::sync::atomic::fence(Ordering::SeqCst);
            if super::take::indivisible_takeable(shared) {
                notify(shared, Family::Service, start);
            }
        }
    }
}

/// A token went onto `shelf`, one of the two shelves of the waited steps, or into its list of
/// resumes (P1): its count goes up (P2), then, when `wake`, who takes it is woken (P3 to P5).
/// Only a waited worker that posts again the step it just played leaves `wake` off: it looks at
/// the shelves itself next, before any sleep, counted free again (amendment 42 point 5 (h), (P)).
pub(crate) fn waited_posted(shared: &Shared, shelf: Shelf, start: usize, wake: bool) {
    // P2. `SeqCst`: the write a take reads at T3 and T4, and a sleep (S) in its last look.
    shared.waited_count(shelf).fetch_add(1, Ordering::SeqCst);
    if wake {
        notify_shelf(shared, shelf, start, false);
    }
}

/// P3 to P5 of the post of a waited step (amendment 42 point 5 (h)): a barrier, then the free
/// waited workers read, and the cap when the step holds a place of it (`capped`). No place under
/// the cap for such a step: nobody is woken — the release of a place wakes (R). Otherwise a
/// waited worker free: one asleep is woken, one that searches sees the token in its take (T3) or
/// in the last look of its sleep (S); none free: a sleeper of service, as for a blocking task
/// before the amendment.
fn wake_for_waited(shared: &Shared, start: usize, capped: bool) {
    // P3. The count of P2 before the reads below, as T2 orders T1 before T3 and T4.
    core::sync::atomic::fence(Ordering::SeqCst);
    // P4.
    if capped && !cap_has_room(shared) {
        return;
    }
    // P5.
    wake_for_waited_token(shared, start);
}

/// Where a reference of a task went (`route`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Route {
    /// In a queue.
    Queued,
    /// The queues the poster may use full — for a launcher, the global shelf alone: the
    /// poster, which serves the band, runs it now.
    RunNow,
    /// The global shelf full, for a poster that does not run it: refused.
    Refused,
}

/// Routes the reference `task` of `band` on `shelf` from `poster` (§3.6): the one place where
/// the rules of the queues and of the wakes are written, for the tasks of the reserve and for
/// those of a graph (amendment 12 point 1). `wake`: tell a sleeper of a task put in the
/// poster's own queue — a task of a graph not worth a wake (§3.20) is not told, its poster
/// takes it; a task on a global shelf always tells, and so does a task an attached thread
/// puts in its own queue, which it may never come back to (amendment 14 point 1).
pub(crate) fn route(
    shared: &Shared,
    task: TaskRef,
    band: Band,
    shelf: Shelf,
    poster: Poster,
    wake: bool,
) -> Route {
    match poster {
        Poster::Participant(place) | Poster::Launcher(place)
            if band.is_frame() && serves_frame(shared, place) =>
        {
            // In bounds: `serves_frame` just read `slots.get(place)`, a slice fixed at the start.
            let slot = &shared.slots[place];
            // Its own queue from inside a task only: a launcher may never come back to it
            // (amendment 25 point 16).
            if matches!(poster, Poster::Participant(_))
                && slot.queues[band.rank()].push(task).is_ok()
            {
                shared.band_masks[band.rank()].insert_owned(place);
                if wake
                    || !matches!(
                        slot.occupant(),
                        Occupant::FrameWorker | Occupant::ServiceWorker
                    )
                {
                    notify_shelf(shared, shelf, place, true);
                }
                return Route::Queued;
            }
            if shared.globals.push(shelf, task).is_ok() {
                notify_shelf(shared, shelf, place, false);
                return Route::Queued;
            }
            if shared.counting() {
                slot.counters.add(Counter::OverflowInline, 1);
            }
            Route::RunNow
        }
        _ => {
            if shared.globals.push(shelf, task).is_err() {
                if let Poster::Participant(place) | Poster::Launcher(place) = poster
                    && shared.counting()
                    && let Some(slot) = shared.slots.get(place)
                {
                    slot.counters.add(Counter::QueueFullRefused, 1);
                }
                return Route::Refused;
            }
            notify_shelf(shared, shelf, start_of(poster, task), false);
            Route::Queued
        }
    }
}

/// Where the wake of a task posted by `poster` on a global shelf starts: the poster's place;
/// from outside, spread over the sleepers by the slot of the reserve, or of the graph.
#[inline]
fn start_of(poster: Poster, task: TaskRef) -> usize {
    match poster {
        Poster::Participant(place) | Poster::Launcher(place) => place,
        Poster::Outside => task
            .pool_slot()
            .or_else(|| task.graph_work().map(|graph| graph.slot()))
            .map_or(0, |slot| slot as usize),
    }
}

/// The shelf of the waited steps of work a person waits for, `blocking` as its traits say, while
/// a waited worker lives (amendment 51 point 4): under the cap of the blocking tasks only
/// when it blocks and the service family has workers — without them nothing holds a place of
/// that cap (amendment 42 point 5 (d)). The one rule of the steps of a job and of the tasks of
/// the reserve; `None` while no waited worker lives.
#[inline]
pub(crate) fn waited_shelf(shared: &Shared, blocking: bool) -> Option<Shelf> {
    if shared.waited_live.load(Ordering::Acquire) == 0 {
        return None;
    }
    Some(Shelf::waited(
        blocking && shared.family_size(Family::Service) > 0,
    ))
}

/// Puts a task a person waits for (`TaskTraits::waited`) on a shelf of the waited steps — the
/// one under the cap of the blocking tasks when it blocks, the other otherwise —, when a waited
/// worker lives (amendment 42 point 5 (b), (f)) and the shelf has room: P1, then its count and
/// the wake of who takes it (P2 to P5, `waited_posted`). Whether it went there; otherwise the
/// caller routes it as its traits say, never refused for this shelf. Read only for a task posted
/// `waited`: nothing more for the others.
#[inline]
fn post_waited(shared: &Shared, task: TaskRef, blocking: bool, poster: Poster) -> bool {
    let Some(shelf) = waited_shelf(shared, blocking) else {
        return false;
    };
    if shared.globals.push(shelf, task).is_err() {
        return false;
    }
    waited_posted(shared, shelf, start_of(poster, task), true);
    true
}

/// Posts the reference of a task of a graph in `band` (§3.6, §3.7), by the rules of `route`.
#[inline]
pub(crate) fn post_ref(
    shared: &Shared,
    task: TaskRef,
    band: Band,
    poster: Poster,
    wake: bool,
) -> Route {
    route(shared, task, band, Shelf::Band(band), poster, wake)
}

/// What became of a push in the inbox of an attached thread.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Inboxed {
    /// In the inbox: the caller wakes the thread.
    Pushed,
    /// The inbox is full.
    Full,
    /// The thread left, its inbox with it (or is leaving and holds it).
    Gone,
}

/// Pushes `bits` in the inbox of band `band` of the attached thread of `place` — of its
/// attachment `attachment` when one is given: another thread attached to the place since reads
/// gone.
pub(crate) fn push_to_inbox(
    shared: &Shared,
    place: usize,
    attachment: Option<u64>,
    bits: u64,
    band: Band,
) -> Inboxed {
    let Some(slot) = shared.slots.get(place) else {
        return Inboxed::Gone;
    };
    let Ok(inbox) = slot.inbox.try_borrow() else {
        return Inboxed::Gone;
    };
    // Read under the borrow: the inbox is the one of that attachment, or of another thread.
    if attachment.is_some_and(|attachment| slot.attachment.load(Ordering::Acquire) != attachment) {
        return Inboxed::Gone;
    }
    let Some(queue) = inbox.as_ref().and_then(|queues| queues.get(band.rank())) else {
        return Inboxed::Gone;
    };
    if queue.push(bits).is_ok() {
        Inboxed::Pushed
    } else {
        Inboxed::Full
    }
}

/// Posts `task` in `band` (§3.6).
///
/// # Errors
///
/// `task.blocking_in_frame_band`, `task.blocking_without_worker`, `task.pool_full`,
/// `task.queue_full`.
pub(crate) fn post(
    shared: &Shared,
    task: PooledTask,
    band: Band,
    traits: TaskTraits,
    poster: Poster,
) -> Result<Placed, TaskError> {
    if shared.stopping.load(Ordering::Acquire) {
        return Err(TaskError::Stopping);
    }
    if traits.blocking {
        if band.is_frame() {
            return Err(TaskError::BlockingInFrameBand);
        }
        if shared.family_size(Family::Service) == 0 {
            return Err(TaskError::BlockingWithoutWorker);
        }
    }
    let posted = shared.pool.put(task).map_err(|_| TaskError::PoolFull)?;
    // A person waits for it: the waited workers, never a thread that plays images.
    if traits.waited
        && !band.is_frame()
        && post_waited(
            shared,
            TaskRef::pooled(posted.slot),
            traits.blocking,
            poster,
        )
    {
        return Ok(Placed::Queued(posted));
    }
    // With `task.frame_helps_background = never`, background work of the frame family goes
    // to the background of service (amendment 6, point 8).
    let frame_helps = shared
        .tunables
        .frame_helps_background
        .load(Ordering::Relaxed);
    let shelf = shelf_of(band, traits, frame_helps);
    match route(
        shared,
        TaskRef::pooled(posted.slot),
        band,
        shelf,
        poster,
        true,
    ) {
        Route::Queued => Ok(Placed::Queued(posted)),
        Route::RunNow => Ok(Placed::RunNow(posted)),
        Route::Refused => {
            drop(shared.pool.take(posted.slot));
            shared.pool.finish(posted.slot);
            Err(TaskError::QueueFull)
        }
    }
}

/// Posts a task of fixed payload from a thread that does not participate: on the global shelf of
/// its band, refused when full; what `Scheduler::spawn_fixed` and `TaskOpener::spawn_fixed` do.
///
/// # Errors
///
/// `task.pool_full`, `task.queue_full`, `task.stopping`.
pub(crate) fn post_fixed_outside(
    shared: &Shared,
    kind: &'static TaskKind,
    payload: TaskPayload,
    band: Band,
) -> Result<(), TaskError> {
    post(
        shared,
        PooledTask::Fixed { kind, payload },
        band,
        TaskTraits::default(),
        Poster::Outside,
    )
    .map(drop)
}

/// Posts `task` in the inbox of the attached participant `place` — of its attachment
/// `attachment` when one is given —, in `band`; wakes it.
///
/// # Errors
///
/// `task.pool_full`, `task.inbox_full` (no place is kept for a task of fixed payload),
/// `task.bound_thread_gone` (the thread left).
pub(crate) fn post_to_inbox(
    shared: &Shared,
    place: usize,
    attachment: Option<u64>,
    task: PooledTask,
    band: Band,
) -> Result<Posted, TaskError> {
    let posted = shared.pool.put(task).map_err(|_| TaskError::PoolFull)?;
    let bits = TaskRef::pooled(posted.slot).to_bits();
    let refused = match push_to_inbox(shared, place, attachment, bits, band) {
        Inboxed::Pushed => None,
        Inboxed::Full => Some(TaskError::InboxFull),
        Inboxed::Gone => Some(TaskError::BoundThreadGone),
    };
    if let Some(error) = refused {
        drop(shared.pool.take(posted.slot));
        shared.pool.finish(posted.slot);
        return Err(error);
    }
    unpark_participant(shared, place);
    Ok(posted)
}

#[cfg(test)]
mod tests {
    use super::shelf_of;
    use crate::fixed::TaskTraits;
    use crate::participant::Family;
    use crate::queue::{Band, Shelf};

    /// Steps of the frame family go to the shelf of steps, unless the frame never helps: then
    /// to the background of service.
    #[test]
    fn background_of_the_frame_family_follows_frame_helps_background() {
        let frame_family = crate::test_support::frame_family();
        assert_eq!(
            shelf_of(Band::Deferred, frame_family, true),
            Shelf::DeferredForFrame
        );
        assert_eq!(
            shelf_of(Band::Deferred, frame_family, false),
            Shelf::Band(Band::Deferred)
        );
        assert_eq!(
            shelf_of(Band::Deferred, TaskTraits::default(), true),
            Shelf::Band(Band::Deferred)
        );
        let blocking = TaskTraits {
            blocking: true,
            family: Some(Family::Frame),
            ..TaskTraits::default()
        };
        assert_eq!(
            shelf_of(Band::Deferred, blocking, false),
            Shelf::Blocking(Band::Deferred)
        );
    }
}
