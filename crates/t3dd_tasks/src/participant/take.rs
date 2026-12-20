//! The order of taking (§3.6): the priority before the locality. For each band it serves,
//! from the highest to the lowest, a participant looks at its own queue, its inbox (an
//! attached thread), the global shelf, then steals; it stops at the first task found. An
//! empty band is told by one read per word of its mask, never by walking the queues. The
//! thief starts from a queue drawn at random among those of the mask, steals in its domain
//! first when it knows it, and leaves the last batches of a frame to the fast family when the
//! slow one helps. The shelf of steps is taken by the frame workers between two runs and by
//! the service family at any time (amendment 21 point 7); a take on a background shelf takes
//! back a token its list of resumes kept (point 8).
//!
//! The two shelves of the waited steps (amendment 51) are taken by the waited workers while one
//! is free, by the other workers of service otherwise: the steps that do not block first, which
//! hold no place of the cap of the blocking tasks, then the blocking ones, which each hold one.
//! Their takes, the release of a place of that cap, and the sleep of a waited worker follow the
//! order of point 5 (h) of that amendment, written here once.
//!
//! The shelf of the indivisible steps (amendment 70, `001-socle-du-moteur-et-reglages/amendements/086-les-choix-du-lot-core-travail-de-fond-une-etagere-reservee.md`) is taken by the
//! workers of service at any time and never by a frame worker; without a worker of service, by
//! an attached participant while no run of a frame band is open (`indivisible_open`); by a thread
//! that waits on the service (`find_serving_service`), which takes every band of the service,
//! while no run is open, workers of service or not. The reading of the runs and the take are two
//! steps: a run opened between them finds the step begun, which it may wait for (the open gap of
//! amendment 39 point 6).

use core::sync::atomic::{Ordering, fence};

use super::{Family, Occupant, Shared};
use crate::counters::Counter;
use crate::queue::{Band, Shelf, Stolen, TaskRef, Within};
use crate::sleep::{notify, wake_waited};

/// A task found, and where it runs.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Found {
    /// The task.
    pub(crate) task: TaskRef,
    /// Its band.
    pub(crate) band: Band,
    /// Whether it holds a place of the cap of the blocking tasks, to give back once it ran.
    pub(crate) blocking: bool,
    /// A step of preparation, and who took it: its place under the bound of memory, given back
    /// once it ran (`005-ordonnanceur-de-taches/amendements/072-la-fenetre-de-preparation-et-les-fils-de-preparation.md` point 6 (c)).
    pub(crate) preparation: Option<crate::preparation::Taker>,
}

/// Fixed (structure): the rule of the tail leaves the last task of a queue to the fast family
/// (§3.23, an approached rule): a queue, or the global shelf, gives one to a slow helper only
/// when a read of its length finds two at least. The length is read, then the task taken, in
/// two steps: a race between them can still give the last task to a slow helper, never a
/// wrong result (a task is taken once).
const TAIL_LEAST: usize = 2;

/// What a participant needs to search: its place, what it is, its generator.
pub(crate) struct Seeker {
    /// Its place.
    pub(crate) place: usize,
    /// What it is.
    pub(crate) occupant: Occupant,
    /// Its generator of random starts.
    rng: u64,
}

impl Seeker {
    /// The seeker of place `place`.
    pub(crate) fn new(place: usize, occupant: Occupant) -> Self {
        Self {
            place,
            occupant,
            // The place spread over the 64 bits by the golden ratio, made odd: no generator starts
            // at 0, where xorshift stays.
            rng: (place as u64)
                .wrapping_add(1)
                .wrapping_mul(t3dd_base::mix::GAMMA)
                | 1,
        }
    }

    /// The next 64 random bits of its generator.
    #[inline]
    fn next_draw(&mut self) -> u64 {
        t3dd_base::mix::xorshift(&mut self.rng)
    }

    /// Searches every band it serves, from the highest; the first task found.
    #[inline]
    pub(crate) fn find(&mut self, shared: &Shared) -> Option<Found> {
        let service_helps = shared.tunables.service_helps.load(Ordering::Relaxed);
        let no_service = || shared.family_size(Family::Service) == 0;
        match self.occupant {
            Occupant::FrameWorker => self
                .band(shared, Band::Urgent, false)
                .or_else(|| self.band(shared, Band::Frame, false))
                .or_else(|| {
                    if between_runs(shared) {
                        self.shelf(shared, Shelf::DeferredForFrame)
                    } else {
                        None
                    }
                }),
            Occupant::ServiceWorker => {
                let tail = service_helps && shared.tunables.tail_fast_only.load(Ordering::Relaxed);
                let frame = if service_helps {
                    self.band(shared, Band::Urgent, tail)
                        .or_else(|| self.band(shared, Band::Frame, tail))
                } else {
                    None
                };
                frame
                    .or_else(|| self.band(shared, Band::Service, false))
                    .or_else(|| self.blocking(shared, Band::Service, true))
                    // The waited steps no waited worker is free to take (amendment 42 point 5
                    // (c)), at its own class, after the blocking tasks of service.
                    .or_else(|| waited_for_service(shared, Some(Releaser::of(self.occupant))))
                    .or_else(|| self.band(shared, Band::Deferred, false))
                    .or_else(|| self.shelf_held(shared, Shelf::Indivisible))
                    .or_else(|| preparation_step(shared))
                    .or_else(|| self.blocking(shared, Band::Deferred, true))
                    .or_else(|| self.shelf(shared, Shelf::DeferredForFrame))
            }
            Occupant::AttachedParticipant => self.as_participant(shared, no_service, true),
            Occupant::AttachedMain => Band::ALL.iter().find_map(|band| self.inbox(shared, *band)),
            // A waited worker never searches here: it takes the shelf of the waited steps, and the
            // steps a person waits for on the shelf of preparation, by `take_as_waited`
            // (amendment 42 point 5 (b), `005-ordonnanceur-de-taches/amendements/076-ce-que-le-code-de-taches-pret-de-preparation-precise-de-15.md` point 2); a helper of
            // preparation the shelf of preparation alone (amendment 72 point 4 (a)).
            Occupant::WaitedWorker | Occupant::Free | Occupant::PreparationHelper => None,
        }
    }

    /// What an attached participant takes: the bands of a frame, then, when it serves the bands
    /// of the service (`serves_service`, read only once the bands of a frame are empty: no
    /// worker of service exists, or a thread that waits on the service plays it meanwhile),
    /// those bands and the shelf of steps; otherwise the bands of the service its inbox holds
    /// alone. `capped`: whether a blocking task it takes holds a place of the cap — always, but
    /// for a thread that waits on the service (`find_serving_service`).
    #[inline]
    fn as_participant(
        &mut self,
        shared: &Shared,
        serves_service: impl FnOnce() -> bool,
        capped: bool,
    ) -> Option<Found> {
        self.band(shared, Band::Urgent, false)
            .or_else(|| self.band(shared, Band::Frame, false))
            .or_else(|| {
                if serves_service() {
                    self.band(shared, Band::Service, false)
                        .or_else(|| self.band(shared, Band::Deferred, false))
                        .or_else(|| {
                            shelf_open_to_participant(shared, Shelf::Indivisible, capped)
                                .then(|| self.shelf(shared, Shelf::Indivisible))
                                .flatten()
                        })
                        // The steps of preparation, by the same rule, within the bound of memory
                        // (amendment 72).
                        .or_else(|| {
                            (crate::preparation::holds(shared) && open_to_participant(shared, capped))
                                .then(|| preparation_step(shared))
                                .flatten()
                        })
                        .or_else(|| self.shelf(shared, Shelf::DeferredForFrame))
                        // What was posted for the workers of service before they went
                        // (amendment 24 point 11), or what they leave waiting: never left
                        // waiting for them.
                        .or_else(|| self.blocking(shared, Band::Service, capped))
                        .or_else(|| {
                            waited_for_service(
                                shared,
                                capped.then(|| Releaser::of(self.occupant)),
                            )
                        })
                        .or_else(|| self.blocking(shared, Band::Deferred, capped))
                } else {
                    self.inbox(shared, Band::Service)
                        .or_else(|| self.inbox(shared, Band::Deferred))
                }
            })
    }

    /// What an attached participant takes while its thread waits on work of the service it
    /// posted (a start that waits for its preparations): every band of the service, as when no
    /// worker of service exists, so that the wait never hangs on a worker of the service kept
    /// off the cores by its class. A blocking task it takes holds no place of the cap
    /// (`task.service.max_blocking`): the cap keeps workers free for the work that does not
    /// block, and this thread is no worker — it waits, blocked whatever it plays —; a place
    /// taken would leave it asleep behind the worker that holds the last one.
    #[inline]
    pub(crate) fn find_serving_service(&mut self, shared: &Shared) -> Option<Found> {
        match self.occupant {
            Occupant::AttachedParticipant => self.as_participant(shared, || true, false),
            _ => self.find(shared),
        }
    }

    /// One band: its own queue, its inbox, the global shelf, then the thieves' turn.
    /// `tail`: a slow helper leaves the last task of a queue to the fast family.
    #[inline]
    fn band(&mut self, shared: &Shared, band: Band, tail: bool) -> Option<Found> {
        let found = |task| Found {
            task,
            band,
            blocking: false,
            preparation: None,
        };
        let mine = &shared.slots[self.place].queues[band.rank()];
        if let Some(task) = mine.pop() {
            return Some(found(task));
        }
        // Only the owner removes its bit, and only when it finds its queue empty: a bit can
        // never be missing for a queue that has work.
        shared.band_masks[band.rank()].remove_owned(self.place);
        // Only an attached thread has an inbox: a worker never reads one.
        if self.occupant == Occupant::AttachedParticipant
            && let Some(task) = self.inbox(shared, band)
        {
            return Some(task);
        }
        let shelf = Shelf::Band(band);
        if (!tail || shared.globals.len(shelf) >= TAIL_LEAST)
            && let Some(task) = crate::job::take_shelf(shared, shelf)
        {
            return Some(found(task));
        }
        self.steal(shared, band, tail).map(found)
    }

    /// The inbox of an attached thread, for `band`.
    #[inline]
    fn inbox(&self, shared: &Shared, band: Band) -> Option<Found> {
        let slot = shared.slots.get(self.place)?;
        let inbox = slot.inbox.try_borrow().ok()?;
        let bits = inbox.as_ref()?.get(band.rank())?.pop()?;
        Some(Found {
            task: TaskRef::from_bits(bits),
            band,
            blocking: false,
            preparation: None,
        })
    }

    /// A global shelf alone.
    #[inline]
    fn shelf(&self, shared: &Shared, shelf: Shelf) -> Option<Found> {
        crate::job::take_shelf(shared, shelf).map(|task| Found {
            task,
            band: shelf.band(),
            blocking: false,
            preparation: None,
        })
    }

    /// The shelf `shelf`, as `shelf`, looked at first: an empty shelf costs two loads, never the
    /// barrier of a pop on an empty queue.
    #[inline]
    fn shelf_held(&self, shared: &Shared, shelf: Shelf) -> Option<Found> {
        if shared.globals.is_empty(shelf) {
            return None;
        }
        self.shelf(shared, shelf)
    }

    /// A blocking task of `band`; `capped`, when a place of blocking task is free once the
    /// waited tokens that wait have theirs (amendment 42 point 5 (d)): one read of their count
    /// more, at the take of a blocking task only. Not `capped` (a thread that waits on the
    /// service, `find_serving_service`): no place taken, none given back.
    #[inline]
    fn blocking(&self, shared: &Shared, band: Band, capped: bool) -> Option<Found> {
        let shelf = Shelf::Blocking(band);
        if shared.globals.is_empty(shelf) {
            return None;
        }
        if capped {
            let held_back = shared.waited_pending(Shelf::Waited, Ordering::Acquire);
            take_cap_place(shared, held_back)?;
        }
        match crate::job::take_shelf(shared, shelf) {
            Some(task) => Some(Found {
                task,
                band,
                blocking: capped,
                preparation: None,
            }),
            None => {
                if capped {
                    release_blocking_place(shared, Releaser::of(self.occupant));
                }
                None
            }
        }
    }

    /// Steals in `band`: from a start drawn at random among the bits of the mask, every queue
    /// that may hold work with the same chance of being tried first, in its domain first when
    /// it steals by domain, then anywhere; a steal lost to a race is tried again
    /// `task.steal_retries` times. The one read per word that draws the starts also tells an
    /// empty band. A mask that changes between the draw and the walk leaves the steal right:
    /// the walk reads the mask again and tries every queue whose bit it finds before giving
    /// up; a bit gone moves the start to the next bit set, a part empty when drawn is not
    /// walked.
    #[inline]
    fn steal(&mut self, shared: &Shared, band: Band, tail: bool) -> Option<TaskRef> {
        let mask = &shared.band_masks[band.rank()];
        let me = &shared.slots[self.place];
        // Its domain is looked up at the first word of the mask with bits only: an empty band
        // costs the read of its mask alone.
        let mut domain = None;
        let find = || {
            domain = if shared.tunables.domain_first.load(Ordering::Relaxed) {
                usize::try_from(me.state.domain.load(Ordering::Relaxed))
                    .ok()
                    .and_then(|domain| shared.domain_masks.get(domain))
            } else {
                None
            };
            domain
        };
        let starts = mask.random_starts(self.place, find, || self.next_draw());
        if starts.is_none() {
            return None;
        }
        let retries = shared.tunables.steal_retries.load(Ordering::Relaxed);
        let counting = shared.counting();
        let mut taken = None;
        if let (Some(domain), Some(start)) = (domain, starts.inside) {
            mask.each_from(start, self.place, Within::Inside(domain), |victim| {
                taken = try_victim(shared, me, victim, band, tail, retries, counting);
                taken.is_none()
            });
            if taken.is_some() {
                return taken;
            }
        }
        // The second pass leaves out the domain the first one walked.
        if let Some(start) = starts.rest {
            let rest = domain.map_or(Within::All, Within::Outside);
            mask.each_from(start, self.place, rest, |victim| {
                taken = try_victim(shared, me, victim, band, tail, retries, counting);
                taken.is_none()
            });
        }
        taken
    }
}

/// Steals once in the queue of `band` of `victim`, trying again `retries` times a steal
/// lost to a race. `tail`: a slow helper leaves the last task to the fast family.
#[inline]
fn try_victim(
    shared: &Shared,
    me: &super::ParticipantSlot,
    victim: usize,
    band: Band,
    tail: bool,
    retries: u32,
    counting: bool,
) -> Option<TaskRef> {
    let queue = &shared.slots.get(victim)?.queues[band.rank()];
    if tail && queue.len() < TAIL_LEAST {
        return None;
    }
    for _ in 0..=retries {
        match queue.steal() {
            Stolen::Taken(task) => {
                if counting {
                    me.counters.add(Counter::StealsTaken, 1);
                }
                return Some(task);
            }
            Stolen::Retry => {
                if counting {
                    me.counters.add(Counter::StealsMissed, 1);
                }
            }
            Stolen::Empty => return None,
        }
    }
    None
}

/// Takes a place of the cap of the blocking tasks (`task.service.max_blocking`, §3.10), when
/// the tasks running plus `held_back` stay under it: whether one was taken. The cap is never
/// passed: the count moves by one exchange that reads it.
#[inline]
fn take_cap_place(shared: &Shared, held_back: u32) -> Option<()> {
    let most = shared.tunables.max_blocking.load(Ordering::Relaxed);
    shared
        .running_blocking
        // `SeqCst`: the take of a waited worker (T3) and the release of a place (R1) are read
        // by the barriers of the order of point 5 (h); the others pay it at the take of a
        // blocking task only.
        .try_update(Ordering::SeqCst, Ordering::SeqCst, |running| {
            (running.saturating_add(held_back) < most).then_some(running + 1)
        })
        .ok()
        .map(drop)
}

/// Whether a place of the cap of the blocking tasks is free now.
#[inline]
pub(crate) fn cap_has_room(shared: &Shared) -> bool {
    shared.running_blocking.load(Ordering::SeqCst)
        < shared.tunables.max_blocking.load(Ordering::Relaxed)
}

/// The take of a waited step by a waited worker (amendment 42 point 5 (h), (T)). T1, its count
/// among the free waited workers given back; T2, a barrier; T3, a token of the shelf of the
/// waited steps that do not block, or a place of the cap and a token of the shelf of the
/// blocking ones, the two shelves in turn (`take_waited_token`) — each its list of resumes
/// first, by `take_shelf` —; none found, it counts
/// free again and goes back to its search, which ends in its sleep (S); otherwise the count of
/// the waited tokens of its shelf goes down by one; T4, the counts and the free waited workers
/// read again: a token still waits that may be taken now — one that does not block, or a
/// blocking one with a place free —, and no waited worker is free, a sleeper of service is
/// woken. The caller counts free again once the step ran.
///
/// Why no wake is lost: a post (P) writes its count of the waited tokens (P2), a barrier, then
/// reads the free waited workers (P4); a take writes the free waited workers (T1), a barrier,
/// then reads the waited tokens (T3, T4). With the two barriers in one total order, one of the
/// two sees the other: the post reads no waited worker free and wakes a sleeper of service, or
/// this take reads the token posted and takes it, or wakes a sleeper of service for it. T1
/// comes before T3: a second step posted between the take of the first and the count given
/// back is seen by T4 (M9).
pub(crate) fn take_as_waited(shared: &Shared) -> Option<Found> {
    #[cfg(test)]
    shared.waited_test.turns.fetch_add(1, Ordering::Relaxed);
    // T1. `SeqCst`: the write a post reads at P4, in the total order of the barriers.
    shared.waited_free.fetch_sub(1, Ordering::SeqCst);
    // T2. The count given back before every read below, as P3 orders P2 before P4.
    fence(Ordering::SeqCst);
    #[cfg(test)]
    super::hold_at_point(
        &shared.waited_test.hold_in_take,
        &shared.waited_test.held_in_take,
    );
    #[cfg(test)]
    super::wait_let_go(
        shared.waited_test.hold_in_take_given.as_deref(),
        &shared.stopping,
    );
    // T3. The place taken for a token another took first is given back by the rule of (R). Then
    // the steps a person waits for on the shelf of preparation, while they go there
    // (`005-ordonnanceur-de-taches/amendements/076-ce-que-le-code-de-taches-pret-de-preparation-precise-de-15.md` point 2): the helpers add width, never in its place.
    let Some(found) = take_waited_token(shared, Some(Releaser::Waited))
        .or_else(|| crate::preparation::take_for_waited(shared))
    else {
        // `SeqCst`: counted free again before its sleep (S) announces itself.
        shared.waited_free.fetch_add(1, Ordering::SeqCst);
        return None;
    };
    // T4. After the barrier of T2: a token posted before T1 is counted here, whichever count is
    // read first; the free waited workers first, so that one free — the usual case — costs one
    // read instead of three (amendment 56 point 13).
    if shared.waited_free.load(Ordering::SeqCst) == 0 && waited_has_work(shared) {
        notify(shared, Family::Service, 0);
    }
    Some(found)
}

/// A waited token: of the two shelves of the waited steps, the one not taken last first — the
/// shelf of the steps that do not block holds no place of the cap, the blocking one a place
/// of it —, then the other. Taken in turn, a flow of work that does not block keeps a blocking
/// step from a free place of the cap one take per taker at most, and the other way round
/// (`Shared::waited_blocking_first`). `cap`: who gives back the place a blocking token takes;
/// `None` for a thread that waits on the service, which takes none (`find_serving_service`).
#[inline]
fn take_waited_token(shared: &Shared, cap: Option<Releaser>) -> Option<Found> {
    let turn = &shared.waited_blocking_first;
    let (first, then) = if turn.load(Ordering::Relaxed) {
        (Shelf::Waited, Shelf::WaitedUncapped)
    } else {
        (Shelf::WaitedUncapped, Shelf::Waited)
    };
    let from = |shelf| take_waited_from(shared, shelf, cap).map(|found| (found, shelf));
    let (found, shelf) = from(first).or_else(|| from(then))?;
    // The other shelf first next time; written only when it changes: no shared write while
    // one shelf alone is taken.
    let blocking_next = shelf != Shelf::Waited;
    if turn.load(Ordering::Relaxed) != blocking_next {
        turn.store(blocking_next, Ordering::Relaxed);
    }
    Some(found)
}

/// A token of `shelf`, one of the two shelves of the waited steps — its list of resumes first,
/// by `take_shelf` —, a place of the cap taken first when it is the blocking one and `cap`
/// says who gives it back (none for a thread that waits on the service), then the count of its
/// tokens down by one. A place taken for a token another took first is given back by
/// `release_blocking_place`.
#[inline]
fn take_waited_from(shared: &Shared, shelf: Shelf, cap: Option<Releaser>) -> Option<Found> {
    if shared.globals.is_empty(shelf) {
        return None;
    }
    let held = cap.filter(|_| shelf == Shelf::Waited);
    if held.is_some() {
        take_cap_place(shared, 0)?;
    }
    let Some(task) = crate::job::take_shelf(shared, shelf) else {
        if let Some(by) = held {
            release_blocking_place(shared, by);
        }
        return None;
    };
    // `SeqCst`: one of the counts the barriers of the posts, the takes and the releases order.
    shared.waited_count(shelf).fetch_sub(1, Ordering::SeqCst);
    Some(Found {
        task,
        band: Band::Service,
        blocking: held.is_some(),
        preparation: None,
    })
}

/// The take of a waited step by a worker of service, or by an attached participant when the
/// service family has no worker or while it waits on the service: only while no waited worker
/// is free (amendment 42 point 5 (c)): a step that does not block, or a blocking one with a
/// place of the cap — with none for a thread that waits (`cap` at `None`) —, the two shelves
/// in turn (`take_waited_token`). One read of the free waited workers per search of a worker
/// of service, after its blocking tasks of service. A thread that waits takes the blocking
/// shelf even while a waited worker is free, when the cap is full: that worker cannot take a
/// blocking token then (`waited_has_work`), and the wait would sleep behind the worker that
/// holds the cap (amendment 52 point 6); the shelf that does not block stays to the free
/// waited worker.
fn waited_for_service(shared: &Shared, cap: Option<Releaser>) -> Option<Found> {
    // `SeqCst`: read in the order the barriers of the takes (T1) and the leaves write it.
    if shared.waited_free.load(Ordering::SeqCst) == 0 {
        take_waited_token(shared, cap)
    } else if cap.is_none() && !cap_has_room(shared) {
        take_waited_from(shared, Shelf::Waited, None)
    } else {
        None
    }
}

/// Who gives back a place of the cap of the blocking tasks: what it looks at itself next.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Releaser {
    /// A waited worker: the shelf of the waited steps, and nothing else, right after.
    Waited,
    /// Another participant — a worker of service, an attached thread that serves the service
    /// family without workers —: it may look at other work first (the bands of an image, the
    /// band `Service`, the shelf of steps), so a waited token is never left to its next look.
    Other,
}

impl Releaser {
    /// The releaser `occupant` is.
    pub(crate) fn of(occupant: Occupant) -> Self {
        match occupant {
            Occupant::WaitedWorker => Self::Waited,
            _ => Self::Other,
        }
    }
}

/// Gives back a place of the cap of the blocking tasks (amendment 42 point 5 (h), (R)): R1, the
/// count of the tasks running goes down by one; R2, a barrier; R3, the waited tokens and the free
/// waited workers read. A waited token waits and a waited worker is free: one asleep is woken — one
/// that searches sees the place in the last look of its sleep (S), whose announcement and R1 the
/// two barriers order —; a waited token waits and no waited worker is free: a sleeper of service is
/// woken, even when a worker of service gives it back — it may take other work of the service
/// before it looks at the shelf of the waited steps (amendment 46 point 11 (a)). A waited worker
/// gives it back: it looks at the shelf of the waited steps itself next, and takes no other
/// blocking task: with no waited token, a blocking task that waited for the place wakes a sleeper
/// of service. At most one wake per place given back; with no waited token and a worker of service
/// giving it back, the rule before the amendment: it looks itself.
pub(crate) fn release_blocking_place(shared: &Shared, by: Releaser) {
    // R1. `SeqCst`: the write the last look of a sleep (S) reads after its own barrier.
    shared.running_blocking.fetch_sub(1, Ordering::SeqCst);
    // R2.
    fence(Ordering::SeqCst);
    // R3.
    if shared.waited_pending(Shelf::Waited, Ordering::SeqCst) > 0 {
        if by == Releaser::Other {
            wake_for_waited_token(shared, 0);
        }
    } else if by == Releaser::Waited
        && (!shared.globals.is_empty(Shelf::Blocking(Band::Service))
            || !shared.globals.is_empty(Shelf::Blocking(Band::Deferred)))
    {
        notify(shared, Family::Service, 0);
    }
}

/// Wakes who takes a waited token, from `start`: a waited worker asleep while one is free —
/// one that searches sees the token itself —, a sleeper of service while none is.
#[inline]
pub(crate) fn wake_for_waited_token(shared: &Shared, start: usize) {
    // `SeqCst`: read in the order the barriers of the takes (T1) and the leaves write it.
    if shared.waited_free.load(Ordering::SeqCst) > 0 {
        wake_waited(shared, start);
    } else {
        notify(shared, Family::Service, start);
    }
}

/// What a waited worker takes now (amendment 42 point 5 (h), (S)): a waited token that does not
/// block waits, or a blocking one waits and a place of the cap is free. Read in its spin-free
/// sleep after its announcement and its barrier: with the cap held and only blocking tokens, it
/// sleeps instead of turning (D16).
pub(crate) fn waited_has_work(shared: &Shared) -> bool {
    shared.waited_pending(Shelf::WaitedUncapped, Ordering::SeqCst) > 0
        || (shared.waited_pending(Shelf::Waited, Ordering::SeqCst) > 0 && cap_has_room(shared))
        || crate::preparation::waited_takes(shared)
}

/// A waited worker leaves (a reduction, a class refused, a panic of the engine, the stop):
/// its count among the free waited workers given back when it held one, a barrier, then the
/// waited tokens read — as a take (T1, T2, T4) —: a token waits and a place is free, a waited
/// worker free is woken, or, none free, a sleeper of service. A post that read it free woke
/// nobody else. One that `entered` its turns is counted gone from them before it leaves the
/// living: a start that waits never counts it among those still alive that came.
pub(crate) fn waited_leaves(shared: &Shared, counted_free: bool, entered: bool) {
    if counted_free {
        // `SeqCst`: the write a post reads at P4.
        shared.waited_free.fetch_sub(1, Ordering::SeqCst);
    }
    if entered {
        shared.waited_entered_gone.fetch_add(1, Ordering::AcqRel);
    }
    shared.waited_live.fetch_sub(1, Ordering::AcqRel);
    fence(Ordering::SeqCst);
    if waited_has_work(shared) {
        wake_for_waited_token(shared, 0);
    }
}

/// Whether an attached participant takes `shelf` — the indivisible steps, or the steps of
/// preparation — now. The shelf looked at first: almost always empty, it costs one load, never
/// the read of the runs nor the barrier of a pop. A thread that waits on the service (`capped`
/// off) takes every band of the service, workers of service or not, out of a run only.
#[inline]
fn shelf_open_to_participant(shared: &Shared, shelf: Shelf, capped: bool) -> bool {
    !shared.globals.is_empty(shelf) && open_to_participant(shared, capped)
}

/// The rule of `shelf_open_to_participant` once a step waits — the indivisible steps, or the
/// steps of preparation on either of their shelves —, written once: a thread that waits on the
/// service (`capped` off) takes out of a run only; one capped, by the rule of the indivisible
/// steps.
#[inline]
fn open_to_participant(shared: &Shared, capped: bool) -> bool {
    if capped {
        indivisible_open(shared)
    } else {
        no_run_open(shared)
    }
}

/// A step of preparation for a worker of service or an attached thread, within the bound of
/// memory (amendment 72).
#[inline]
fn preparation_step(shared: &Shared) -> Option<Found> {
    let taker = crate::preparation::Taker::Other;
    crate::preparation::take(shared, taker, || true).map(|task| Found {
        task,
        band: Shelf::Preparation.band(),
        blocking: false,
        preparation: Some(taker),
    })
}

/// Whether an attached participant takes the shelf of the indivisible steps now: no worker of
/// service exists — one takes it at any time —, and no run of a frame band is open: the reading
/// `runs_open == 0` of `between_runs`, without the flag `task.frame_helps_background`, which rules
/// the frame workers alone (amendment 70 point 1, `001-socle-du-moteur-et-reglages/amendements/086-les-choix-du-lot-core-travail-de-fond-une-etagere-reservee.md` point 1).
#[inline]
pub(crate) fn indivisible_open(shared: &Shared) -> bool {
    shared.family_size(Family::Service) == 0 && no_run_open(shared)
}

/// Whether no run of a frame band is open: the one reading of `runs_open` an indivisible step is
/// taken by, outside the workers of service.
#[inline]
fn no_run_open(shared: &Shared) -> bool {
    shared.runs_open.load(Ordering::SeqCst) == 0
}

/// Whether someone takes the shelf of the indivisible steps now: a worker of service, at any
/// time, or, without any, an attached participant while no run of a frame band is open
/// (`indivisible_open`). Read by the post of such a step, after its barrier, and by the sleep.
#[inline]
pub(crate) fn indivisible_takeable(shared: &Shared) -> bool {
    indivisible_takeable_by(
        shared.family_size(Family::Service),
        shared.runs_open.load(Ordering::SeqCst),
    )
}

/// The rule of `indivisible_takeable` on the two values it reads — the workers of service, the
/// runs of a frame band open —, written once: the engine reads them on its atomics, the model of
/// the wakes (`wake_model.rs`) on the checker's.
#[inline]
pub(crate) const fn indivisible_takeable_by(service_workers: u32, runs_open: u32) -> bool {
    service_workers > 0 || runs_open == 0
}

/// Whether the frame workers take background work now: allowed, and no run of a frame band
/// open.
#[inline]
pub(crate) fn between_runs(shared: &Shared) -> bool {
    shared
        .tunables
        .frame_helps_background
        .load(Ordering::Relaxed)
        && shared.runs_open.load(Ordering::Acquire) == 0
}

/// Whether a task of `band` waits: in a participant's queue or on the global shelf. A bit of
/// the mask says only that a queue may hold one: the queue behind it is read.
pub(crate) fn band_has(shared: &Shared, band: Band) -> bool {
    band_queues_hold(shared, band, 1) || !shared.globals.is_empty(Shelf::Band(band))
}

/// Whether a participant's queue of `band` holds `at_least` tasks, the global shelf left
/// out: the mask asked first whether it is empty, in the order of the sleep, then walked.
fn band_queues_hold(shared: &Shared, band: Band, at_least: usize) -> bool {
    !shared.band_masks[band.rank()].is_empty(Ordering::SeqCst)
        && queues_hold(shared, band, at_least)
}

/// Whether a participant's queue of `band` holds `at_least` tasks: the queue behind each bit
/// of its mask read, the mask not asked first whether it is empty — for a caller that already
/// did — and the global shelf left out.
pub(crate) fn queues_hold(shared: &Shared, band: Band, at_least: usize) -> bool {
    let mut found = false;
    shared.band_masks[band.rank()].each_from(0, usize::MAX, Within::All, |victim| {
        found = shared
            .slots
            .get(victim)
            .is_some_and(|slot| slot.queues[band.rank()].len() >= at_least);
        !found
    });
    found
}

/// Whether a task of `band` waits that a helper takes: with `tail`, a slow helper leaves the
/// last task to the fast family — a queue of two tasks at least, a shelf of more than one —
/// as `find` does (amendment 10 point 2): it never turns before a task it does not take.
fn band_has_for(shared: &Shared, band: Band, tail: bool) -> bool {
    if !tail {
        return band_has(shared, band);
    }
    band_queues_hold(shared, band, TAIL_LEAST)
        || shared.globals.len(Shelf::Band(band)) >= TAIL_LEAST
}

/// After a post of a frame band, whether a slow helper under the tail rule takes a task now
/// (amendment 10 point 2, amendment 11 point 3): the queue the task went into, `queue` (the
/// poster's own), holds two tasks at least, or else the shelf more than one. Never a walk of
/// the queues, never the queue of another participant: a queue that holds two got them by
/// two posts of its owner, the second of which looked; a post on the shelf reads the shelf
/// alone.
pub(crate) fn helper_takes_after_post(shared: &Shared, band: Band, queue: Option<usize>) -> bool {
    queue
        .and_then(|place| shared.slots.get(place))
        .is_some_and(|slot| slot.queues[band.rank()].len() >= TAIL_LEAST)
        || shared.globals.len(Shelf::Band(band)) >= TAIL_LEAST
}

/// Whether a task of a frame waits that a worker of service takes: the service helps the
/// frame, and under the tail rule leaves the last task to the fast family, as `find` does.
fn service_helps_with_frame(shared: &Shared) -> bool {
    if !shared.tunables.service_helps.load(Ordering::Relaxed) {
        return false;
    }
    let tail = shared.tunables.tail_fast_only.load(Ordering::Relaxed);
    band_has_for(shared, Band::Urgent, tail) || band_has_for(shared, Band::Frame, tail)
}

/// The work a sleeper of a family would take now (amendment 9 point 2): the one predicate read
/// by `has_work` and by `stop_searching` — never two copies of the rule.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum SleeperWork {
    /// None.
    Nothing,
    /// Work any sleeper of the family takes — a worker as an attached participant serving
    /// it: the bands, the tasks of a frame the service helps with, the shelf of steps and the
    /// blocking tasks when the service family has no worker.
    Anyone,
    /// Work only the workers of the family take: the shelf of steps (between two runs for the
    /// frame family) when the family has workers; the blocking tasks while the service family
    /// has workers.
    WorkersOnly,
}

/// What a sleeper of `family` would take now (see `SleeperWork`).
pub(crate) fn sleeper_work(shared: &Shared, family: Family) -> SleeperWork {
    match family {
        Family::Frame => {
            if shared.frame_waiting() {
                return SleeperWork::Anyone;
            }
            // The shelf of steps is the frame workers' between two runs; without them, the
            // service's (amendment 21 point 7).
            if between_runs(shared)
                && shared.family_size(Family::Frame) > 0
                && !shared.globals.is_empty(Shelf::DeferredForFrame)
            {
                return SleeperWork::WorkersOnly;
            }
            SleeperWork::Nothing
        }
        Family::Service => {
            // The tasks of a frame it helps with first, in the order of `find` (amendment 11
            // point 2): one function says what a worker of service takes.
            if service_helps_with_frame(shared)
                || band_has(shared, Band::Service)
                || band_has(shared, Band::Deferred)
            {
                return SleeperWork::Anyone;
            }
            let only_workers = if shared.family_size(Family::Service) > 0 {
                SleeperWork::WorkersOnly
            } else {
                SleeperWork::Anyone
            };
            // The shelf of steps, at any time (amendment 21 point 7): the workers of service
            // take it; without them, an attached participant.
            if !shared.globals.is_empty(Shelf::DeferredForFrame) {
                return only_workers;
            }
            // The indivisible steps: the workers of service at any time; without them, an
            // attached participant while no run is open — the close of the last run wakes it.
            if !shared.globals.is_empty(Shelf::Indivisible) && indivisible_takeable(shared) {
                return only_workers;
            }
            // The steps of preparation, by the same rule, while the bound of memory admits one:
            // the end of a creation wakes a sleeper otherwise (amendment 72 point 6 (c)).
            if crate::preparation::holds(shared)
                && indivisible_takeable(shared)
                && crate::preparation::admits(shared)
            {
                return only_workers;
            }
            let running = shared.running_blocking.load(Ordering::SeqCst);
            let most = shared.tunables.max_blocking.load(Ordering::Relaxed);
            // The waited steps, for a sleeper of service only while no waited worker is free:
            // those that do not block, and the blocking ones while a place is (amendment 42
            // point 6 (m)): never a wake for nothing.
            if shared.waited_free.load(Ordering::SeqCst) == 0
                && (!shared.globals.is_empty(Shelf::WaitedUncapped)
                    || (running < most && !shared.globals.is_empty(Shelf::Waited)))
            {
                return only_workers;
            }
            // Blocking tasks: only the workers of service take them, while a place of
            // blocking task is free once the waited tokens have theirs (amendment 10 point 2,
            // amendment 42 point 5 (d)); with none left, the attached participants (amendment
            // 24 point 11).
            let blocking_room = running
                .saturating_add(shared.waited_pending(Shelf::Waited, Ordering::SeqCst))
                < most;
            if blocking_room
                && (!shared.globals.is_empty(Shelf::Blocking(Band::Service))
                    || !shared.globals.is_empty(Shelf::Blocking(Band::Deferred)))
            {
                only_workers
            } else {
                SleeperWork::Nothing
            }
        }
    }
}

/// Whether there may be work for `seeker`, without taking it: what a participant checks
/// while it spins, and once more after it announced its sleep. Read through `sleeper_work`,
/// the same predicate the one that stops searching reads.
pub(crate) fn has_work(shared: &Shared, occupant: Occupant, place: usize) -> bool {
    let inbox_has = || {
        shared
            .slots
            .get(place)
            .and_then(|slot| slot.inbox.try_borrow().ok())
            .is_some_and(|inbox| {
                inbox
                    .as_ref()
                    .is_some_and(|queues| queues.iter().any(|queue| !queue.is_empty()))
            })
    };
    match occupant {
        Occupant::FrameWorker => sleeper_work(shared, Family::Frame) != SleeperWork::Nothing,
        Occupant::ServiceWorker => sleeper_work(shared, Family::Service) != SleeperWork::Nothing,
        // What `find` serves it: the work of a frame any sleeper takes, and that of service
        // when there is no worker of service.
        Occupant::AttachedParticipant => {
            inbox_has()
                || sleeper_work(shared, Family::Frame) == SleeperWork::Anyone
                || (shared.family_size(Family::Service) == 0
                    && sleeper_work(shared, Family::Service) == SleeperWork::Anyone)
        }
        // A waited worker reads `waited_has_work` in its own sleep, never this; a helper of
        // preparation its own last look (`preparation/helpers.rs`).
        Occupant::AttachedMain
        | Occupant::Free
        | Occupant::WaitedWorker
        | Occupant::PreparationHelper => inbox_has(),
    }
}

#[cfg(test)]
mod tests {
    use core::sync::atomic::Ordering;

    use t3dd_topology::{
        CpuTopology, DomainDescription, LevelDescription, TopologyDescription, UnitSet,
    };

    use super::Seeker;
    use crate::participant::{Choice, Count, Occupant, SchedulerConfig, TaskError};
    use crate::queue::{Band, ParticipantMask, TaskRef, Within};

    /// The first queue a thief tries is drawn among the bits set, each with the same chance,
    /// however unevenly they are spaced: places 0 and 1 of 16, then places 3, 64 and 100 of
    /// 128 (two words). Fixed seeds: the generators of 64 seekers, 64 draws each; each bit is
    /// tried first within 15% of its fair share.
    #[test]
    fn the_first_victim_is_drawn_evenly_among_the_bits() {
        let cases: [(usize, &[usize]); 2] = [(16, &[0, 1]), (128, &[3, 64, 100])];
        for (participants, set) in cases {
            let mask = ParticipantMask::new(participants);
            for &place in set {
                mask.insert(place, Ordering::SeqCst);
            }
            let mut firsts = vec![0_u32; participants];
            let mut trials = 0_u32;
            for place in 0..64 {
                let mut seeker = Seeker::new(place, Occupant::FrameWorker);
                for _ in 0..64 {
                    let starts = mask.random_starts(usize::MAX, || None, || seeker.next_draw());
                    let mut first = None;
                    if let Some(start) = starts.rest {
                        mask.each_from(start, usize::MAX, Within::All, |victim| {
                            first = Some(victim);
                            false
                        });
                    }
                    let Some(first) = first else {
                        panic!("a mask with bits set gives a first victim");
                    };
                    firsts[first] += 1;
                    trials += 1;
                }
            }
            let share = f64::from(trials) / set.len() as f64;
            for &place in set {
                let seen = f64::from(firsts[place]);
                assert!(
                    (seen - share).abs() <= share * 0.15,
                    "place {place} tried first {seen} times of {trials}, fair share {share}"
                );
            }
        }
    }

    /// Two domains of two places each, given; places 0 and 1 in the first, 2 and 3 in the
    /// second, as the rule of placement would put four placed workers. Work waits in the
    /// queue of place 1 (the thief's domain) and of place 2 (the other): the thief of place 0
    /// empties its domain first, then steals in the other.
    #[test]
    fn domain_first_steals_local_then_remote() -> Result<(), TaskError> {
        let mut description = TopologyDescription::of_levels(
            vec![LevelDescription::cores("Performance", 4)],
            128,
            16_384,
        );
        description.domains = vec![
            DomainDescription {
                units: UnitSet::range(0, 2),
                last_level_bytes: None,
                memory_node: 0,
            },
            DomainDescription {
                units: UnitSet::range(2, 2),
                last_level_bytes: None,
                memory_node: 0,
            },
        ];
        let topology = CpuTopology::from_description(&description)?;
        let mut config = SchedulerConfig::default();
        config.throttle.probe = false;
        config.max_participants = Count::Set(4);
        config.steal_domain_first = Choice::On;
        let scheduler = crate::test_support::threadless_on(&config, &topology);
        let shared = &scheduler.shared;
        for place in 0..4_usize {
            let domain = usize::from(place >= 2);
            let slot = &shared.slots[place];
            slot.state
                .occupant
                .store(Occupant::FrameWorker.byte(), Ordering::Release);
            slot.state
                .domain
                .store(u32::try_from(domain).unwrap_or(0), Ordering::Release);
            shared.domain_masks[domain].insert(place, Ordering::Release);
        }
        let frame = Band::Frame.rank();
        for at in 0..3 {
            assert!(
                shared.slots[1].queues[frame]
                    .push(TaskRef::pooled(100 + at))
                    .is_ok()
            );
            assert!(
                shared.slots[2].queues[frame]
                    .push(TaskRef::pooled(200 + at))
                    .is_ok()
            );
        }
        shared.band_masks[frame].insert(1, Ordering::SeqCst);
        shared.band_masks[frame].insert(2, Ordering::SeqCst);
        let mut thief = Seeker::new(0, Occupant::FrameWorker);
        let taken: Vec<u32> = (0..7)
            .filter_map(|_| thief.steal(shared, Band::Frame, false))
            .filter_map(TaskRef::pool_slot)
            .collect();
        assert_eq!(taken, [100, 101, 102, 200, 201, 202]);
        // Off, the thief takes wherever it finds work.
        shared.tunables.domain_first.store(false, Ordering::Relaxed);
        assert!(
            shared.slots[2].queues[frame]
                .push(TaskRef::pooled(300))
                .is_ok()
        );
        assert_eq!(
            thief.steal(shared, Band::Frame, false),
            Some(TaskRef::pooled(300))
        );
        for slot in &shared.slots[..4] {
            slot.state
                .occupant
                .store(Occupant::Free.byte(), Ordering::Release);
        }
        Ok(())
    }
}
