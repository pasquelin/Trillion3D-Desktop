//! What each image of an output did, for a module that measures it
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/024-presentation-api-publique.md`
//! PM.1 to PM.4): the instant each image showed, as the surface says it, the time each one took, and
//! which images left after a rest.
//!
//! Nothing is noted while nobody follows: one load per image. Followed, each note is a push into a
//! queue of fixed places, without a lock nor an allocation. The follower may sleep while the window
//! rests: the thread of presentation wakes it at the next instant read, never a node of the image.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, AtomicU8, AtomicU32, AtomicU64, Ordering, fence};
use std::sync::{Arc, OnceLock};
use std::thread::Thread;

use arc_swap::ArcSwapOption;
use t3dd_base::{MonotonicClock, Nanos};
use t3dd_collections::BoundedQueue;
use t3dd_gpu::{PresentedKind, PresentedTime};

/// Fixed (structure): the notes kept for a follower: three per image and one more per rest, for
/// a second at a thousand images per second. Past them the follower is told that notes were missed.
/// Not a setting: its follower reads them at each image, so that no person ever waits on them, and
/// their room is reserved once.
const NOTES: usize = 4096;

/// Fixed (format): the byte of no rest since the last image submitted.
const NO_REST: u8 = 0;
/// Fixed (format): the byte of a rest seen: a refresh had nothing new to show.
const SEEN: u8 = 1;
/// Fixed (format): the byte of a rest its painter said.
const SAID: u8 = 2;
/// Fixed (format): the byte of a rest its painter said, before an image of no figure.
const ASIDE: u8 = 3;

/// Fixed (format): the instant of no image read yet.
const NO_INSTANT: u64 = 0;

/// One note of an output.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ImageEvent {
    /// The image leaves after a refresh that had nothing new to show: the time since the image
    /// before it is a rest, not a delay.
    AfterRest {
        /// Its number.
        image: u64,
        /// Whether its painter said the rest ([`Lead::Rest`], [`Lead::Aside`]): however short, that time is of no
        /// movement. Else a refresh without news is all that is known, which a source slower than
        /// the screen has too.
        said: bool,
        /// Whether its painter said it is of no figure ([`Lead::Aside`]).
        aside: bool,
    },
    /// The image showed.
    Shown {
        /// Its number.
        image: u64,
        /// When, on the clock of the engine.
        at: Nanos,
    },
    /// The image was handed to the system, which took it: said whether or not the system tells later
    /// when it showed.
    Presented {
        /// Its number.
        image: u64,
        /// When it was handed over, on the clock of the engine.
        at: Nanos,
    },
    /// The image came back to the loop.
    Worked {
        /// Its number.
        image: u64,
        /// When it came back.
        at: Nanos,
        /// From its start on the processor to its return.
        cpu_ns: u64,
        /// The part of it the processor worked: from its start until the image was handed to the
        /// card. The rest, it waited for the image to be taken back. `None` for an image never
        /// handed.
        cpu_work_ns: Option<u64>,
        /// The time the card spent on an image, when the card says it.
        gpu_ns: Option<u64>,
    },
}

/// What came before an image, as who paints it says it: only it knows whether the refreshes without
/// news were a rest, or the time it took to paint.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
#[repr(u8)]
pub enum Lead {
    /// Nothing said: a refresh without news is a rest.
    #[default]
    Unsaid,
    /// Work: the image was wanted since the one before, which it follows however late it is.
    Work,
    /// A rest: nothing was to paint, whatever its length.
    Rest,
    /// A rest, and the image shows nothing new of what is measured (the interface around a view
    /// painted alone): its own work is of no figure either.
    Aside,
}

impl Lead {
    /// Fixed (structure): every lead, each at the place of its byte.
    const ALL: [Self; 4] = [Self::Unsaid, Self::Work, Self::Rest, Self::Aside];

    /// The byte it is kept as.
    pub(crate) const fn byte(self) -> u8 {
        self as u8
    }

    /// This lead once `said` is said of the same image: the first holds, but an image aside that
    /// shows something measured after all is one after a rest.
    pub(crate) const fn then(self, said: Self) -> Self {
        match (self, said) {
            (Self::Unsaid, said) => said,
            (Self::Aside, Self::Rest | Self::Work) => Self::Rest,
            (held, _) => held,
        }
    }

    /// Whether its painter said a rest.
    pub(crate) const fn is_rest(self) -> bool {
        matches!(self, Self::Rest | Self::Aside)
    }

    /// The lead kept as `byte`.
    pub(crate) fn of_byte(byte: u8) -> Self {
        Self::ALL
            .get(usize::from(byte))
            .copied()
            .unwrap_or_default()
    }
}

/// The turn of a follower of an output, given in the order they were wanted: one never takes the place
/// of a later one.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub struct FollowerTurn(u64);

/// A follower that may sleep.
#[derive(Debug)]
struct Sleeper {
    turn: FollowerTurn,
    thread: Thread,
}

/// The notes of one output, and who follows them.
#[derive(Debug, Default)]
pub struct ImageEvents {
    /// Its followers: one, and two for the moment a new one takes over from one that ends.
    followers: AtomicU32,
    /// Made at the first follow: an output nobody measures reserves nothing.
    notes: OnceLock<BoundedQueue<ImageEvent>>,
    missed: AtomicBool,
    /// The last instant noted, `NO_INSTANT` before one: what the surface kept from before the follow
    /// is not told. Written by the thread of presentation, cleared by the follow.
    last: AtomicU64,
    /// The rest since the last image submitted (`NO_REST`, `SEEN`, `SAID`, `ASIDE`): written by the stage as it
    /// asks an image, taken by the notice of the first that leaves. An image lost before its notice
    /// ends no rest.
    rest: AtomicU8,
    asleep: AtomicBool,
    /// The turns given.
    turns: AtomicU64,
    /// The follower of the last turn that slept, swapped without a lock: read by the thread of
    /// presentation as it wakes it.
    follower: ArcSwapOption<Sleeper>,
    /// Whether the thread of presentation gave an instant, for the tests.
    #[cfg(test)]
    given: AtomicBool,
}

impl ImageEvents {
    /// The turn of a new follower: after all those given before. Taken by who replaces a follower by
    /// another, not by their threads: one that ends may be the last to run.
    pub fn next_turn(&self) -> FollowerTurn {
        FollowerTurn(self.turns.fetch_add(1, Ordering::Relaxed))
    }

    /// Starts to note the images, for one follower at a time: what the surface kept from before is not
    /// told. A new follower may come before the one it replaces left.
    pub fn follow(&self) {
        let _ = self.notes.get_or_init(|| {
            BoundedQueue::new(NonZeroUsize::new(NOTES).unwrap_or(NonZeroUsize::MIN))
        });
        self.last.store(NO_INSTANT, Ordering::Relaxed);
        self.followers.fetch_add(1, Ordering::AcqRel);
    }

    /// Stops noting them, the notes left let go, unless another follower came meanwhile. The thread
    /// that slept is kept: taken away here, it could be that of a follower that just came.
    pub fn unfollow(&self) {
        if self.followers.fetch_sub(1, Ordering::AcqRel) == 1 {
            while self.next().is_some() {}
        }
    }

    /// The oldest note not taken yet.
    pub fn next(&self) -> Option<ImageEvent> {
        self.notes.get()?.pop()
    }

    /// Whether notes were missed since the last look, the queue full: what is known of the images
    /// before then has a hole.
    pub fn take_missed(&self) -> bool {
        self.missed.swap(false, Ordering::Relaxed)
    }

    /// Asks `thread`, the follower of `turn`, woken at the next image handed over or shown; nothing once
    /// a follower of a later turn asked: this one is being stopped, and who stops it wakes it. Look for
    /// notes once more before the sleep: one written meanwhile wakes nobody.
    pub fn wake_at_next(&self, turn: FollowerTurn, thread: Thread) {
        // Swapped only for another turn. The memory comes and goes on the threads of the followers; the
        // thread of presentation may give back that of a follower replaced as it woke it, once.
        let held = self.follower.load().as_ref().map(|held| held.turn);
        if held != Some(turn) {
            let sleeper = Arc::new(Sleeper { turn, thread });
            let before = self.follower.rcu(|held| {
                let later = held.as_ref().filter(|held| held.turn > turn);
                Some(Arc::clone(later.unwrap_or(&sleeper)))
            });
            if before.is_some_and(|before| before.turn > turn) {
                return;
            }
        }
        self.asleep.store(true, Ordering::SeqCst);
        // With that of `wake`: either the look for notes that follows sees the note, or the thread
        // that wrote it sees the sleep.
        fence(Ordering::SeqCst);
    }

    /// Whether the thread of presentation gave an instant, for the tests.
    #[cfg(test)]
    pub(crate) fn an_instant_was_given(&self) -> bool {
        self.given.load(Ordering::Relaxed)
    }

    /// Whether somebody follows: one load.
    #[inline]
    fn on(&self) -> bool {
        self.followers.load(Ordering::Acquire) > 0
    }

    /// Pushes `event`.
    fn push(&self, event: ImageEvent) {
        if let Some(notes) = self.notes.get()
            && notes.push(event).is_err()
        {
            self.missed.store(true, Ordering::Relaxed);
        }
    }

    /// Notes, as an image is asked, what came before it, when the one asked before it was refused for
    /// want of news or its painter says a rest: `Unsaid`, the refusal alone; else what it says.
    pub(crate) fn note_lead(&self, lead: Lead) {
        let noted = match lead {
            Lead::Unsaid => SEEN,
            Lead::Work => NO_REST,
            Lead::Rest => SAID,
            Lead::Aside => ASIDE,
        };
        // Written only when it changes: a window at rest asks at each refresh.
        if self.rest.load(Ordering::Relaxed) != noted {
            self.rest.store(noted, Ordering::Relaxed);
        }
    }

    /// Notes the image `image` submitted.
    pub(crate) fn note_submitted(&self, image: u64) {
        // Read first: most images follow one another.
        if self.rest.load(Ordering::Relaxed) == NO_REST {
            return;
        }
        let rest = self.rest.swap(NO_REST, Ordering::Relaxed);
        if self.on() {
            self.push(ImageEvent::AfterRest {
                image,
                said: matches!(rest, SAID | ASIDE),
                aside: rest == ASIDE,
            });
        }
    }

    /// Notes the image `image` back at `at`: its whole time on the processor and the part it worked,
    /// then its time on the card.
    pub(crate) fn note_worked(
        &self,
        (image, at): (u64, Nanos),
        (cpu_ns, cpu_work_ns): (u64, Option<u64>),
        gpu_ns: Option<u64>,
    ) {
        if self.on() {
            self.push(ImageEvent::Worked {
                image,
                at,
                cpu_ns,
                cpu_work_ns,
                gpu_ns,
            });
        }
    }

    /// Notes the image `image` handed to the system and taken, the instant read on `clock` only when
    /// somebody follows. On the thread of presentation, which wakes the follower asleep.
    pub(crate) fn note_presented(&self, image: u64, clock: &MonotonicClock) {
        if self.on() {
            self.push(ImageEvent::Presented {
                image,
                at: clock.now(),
            });
            self.wake();
        }
    }

    /// Wakes the follower, if it sleeps.
    fn wake(&self) {
        // The note first, then the look: see `wake_at_next`.
        fence(Ordering::SeqCst);
        if self.asleep.load(Ordering::SeqCst)
            && self.asleep.swap(false, Ordering::SeqCst)
            && let Some(follower) = self.follower.load().as_ref()
        {
            follower.thread.unpark();
        }
    }

    /// Notes the instants of `times`, those the surface keeps, not noted yet: those the system said.
    /// An image replaced before it showed is no image shown, an instant estimated is no measure. On
    /// the thread of presentation, which wakes the follower asleep when there is a new one.
    pub(crate) fn note_shown(&self, times: &[PresentedTime]) {
        #[cfg(test)]
        self.given.fetch_or(!times.is_empty(), Ordering::Relaxed);
        if !self.on() {
            return;
        }
        let said = |time: &&PresentedTime| time.kind == PresentedKind::Displayed;
        let Some(newest) = times.iter().rev().find(said) else {
            return;
        };
        let last = self.last.swap(newest.at.0, Ordering::Relaxed);
        if last == NO_INSTANT {
            return;
        }
        let new = times
            .iter()
            .rposition(|time| said(&time) && time.at.0 <= last)
            .map_or(0, |at| at + 1);
        for time in times.get(new..).unwrap_or(&[]).iter().filter(said) {
            self.push(ImageEvent::Shown {
                image: time.frame.0,
                at: time.at,
            });
        }
        // Looked at again at rest too, with nothing new: the follower sleeps on.
        if newest.at.0 != last {
            self.wake();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use t3dd_base::FrameIndex;

    fn shown(image: u64, at: u64, kind: PresentedKind) -> PresentedTime {
        PresentedTime {
            frame: FrameIndex(image),
            at: Nanos(at),
            kind,
        }
    }

    fn taken(events: &ImageEvents) -> Vec<ImageEvent> {
        core::iter::from_fn(|| events.next()).collect()
    }

    /// Nothing is noted before the follow nor after it, and no queue is made.
    #[test]
    fn nothing_is_noted_for_nobody() {
        let events = ImageEvents::default();
        events.note_lead(Lead::Unsaid);
        events.note_submitted(1);
        events.note_worked((1, Nanos(1)), (1, None), None);
        events.note_shown(&[shown(1, 1, PresentedKind::Displayed)]);
        assert!(events.notes.get().is_none(), "nothing reserved");
        events.follow();
        events.note_worked((2, Nanos(2)), (1, None), None);
        events.unfollow();
        events.note_worked((3, Nanos(3)), (1, None), None);
        assert_eq!(taken(&events), []);
    }

    /// A follower that takes over from another keeps its notes, whichever goes first.
    #[test]
    fn a_follower_takes_over_from_another() {
        let events = ImageEvents::default();
        events.follow();
        events.follow();
        events.unfollow();
        events.note_worked((1, Nanos(1)), (1, None), None);
        assert_eq!(taken(&events).len(), 1);
    }

    /// Each instant the system said is told once, from the follow on; an image replaced is not shown,
    /// and an instant estimated ahead hides none that follows. The follower wakes for a new instant
    /// alone.
    #[test]
    fn each_instant_is_told_once() {
        use PresentedKind::{Displayed, Estimated, Replaced};
        let events = ImageEvents::default();
        events.follow();
        let times = [
            shown(1, 10, Displayed),
            shown(2, 20, Displayed),
            shown(3, 30, Replaced),
            shown(4, 30, Displayed),
            shown(5, 90, Estimated),
        ];
        events.note_shown(&times[..1]);
        assert_eq!(taken(&events), [], "from before the follow");
        events.note_shown(&times[..2]);
        events.note_shown(&times);
        events.wake_at_next(events.next_turn(), std::thread::current());
        events.note_shown(&times);
        assert!(events.asleep.load(Ordering::SeqCst), "nothing new");
        let at = |image, at| ImageEvent::Shown {
            image,
            at: Nanos(at),
        };
        assert_eq!(taken(&events), [at(2, 20), at(4, 30)]);
        events.note_shown(&[times[3], times[4], shown(6, 40, Displayed)]);
        assert!(!events.asleep.load(Ordering::SeqCst), "woken");
        assert_eq!(taken(&events), [at(6, 40)]);
    }

    /// A follower asleep wakes for each note of another thread, whenever it comes: before its sleep,
    /// after it, or between its last look and it. Fault seen failing: the follower never woken.
    #[test]
    fn no_wake_of_a_follower_is_lost() {
        use t3dd_base::test_support::TEST_INNER_WAIT_LIMIT;
        const NOTED: u64 = 2_000;
        let events = ImageEvents::default();
        events.follow();
        let took = AtomicU64::new(0);
        let overslept = std::thread::scope(|scope| {
            let follower = scope.spawn(|| {
                let turn = events.next_turn();
                let mut taken = 0;
                while taken < NOTED {
                    if events.next().is_none() {
                        events.wake_at_next(turn, std::thread::current());
                        if events.next().is_none() {
                            let start = std::time::Instant::now();
                            std::thread::park_timeout(TEST_INNER_WAIT_LIMIT);
                            if start.elapsed() >= TEST_INNER_WAIT_LIMIT {
                                took.store(NOTED, Ordering::Release);
                                return true;
                            }
                            continue;
                        }
                    }
                    taken += 1;
                    took.store(taken, Ordering::Release);
                }
                false
            });
            let clock = MonotonicClock::start();
            for image in 0..NOTED {
                events.note_presented(image, &clock);
                while took.load(Ordering::Acquire) <= image {
                    std::thread::yield_now();
                }
            }
            follower
                .join()
                .unwrap_or_else(|_| panic!("the follower ends"))
        });
        assert!(!overslept, "a wake lost");
    }

    /// A follower being stopped, held up by the system until the one that replaces it sleeps, does not
    /// take its place: the image after wakes the new one. Fault seen failing: the turns not compared.
    #[test]
    fn a_follower_replaced_never_takes_the_place_again() {
        let events = ImageEvents::default();
        let ended = std::thread::spawn(|| ());
        let old_thread = ended.thread().clone();
        ended.join().unwrap_or_else(|_| panic!("a thread"));
        let (old, new) = (events.next_turn(), events.next_turn());
        let held = || events.follower.load().as_ref().map(|held| held.thread.id());
        events.wake_at_next(old, old_thread.clone());
        assert_eq!(held(), Some(old_thread.id()));
        events.wake_at_next(new, std::thread::current());
        assert_eq!(held(), Some(std::thread::current().id()), "replaced");
        events.wake_at_next(old, old_thread);
        assert_eq!(held(), Some(std::thread::current().id()), "too late");
    }

    /// The image after a refusal says so, the next one not.
    #[test]
    fn the_image_after_a_rest_says_so_once() {
        let events = ImageEvents::default();
        events.follow();
        events.note_lead(Lead::Unsaid);
        events.note_submitted(7);
        events.note_submitted(8);
        let after = |image, said, aside| ImageEvent::AfterRest { image, said, aside };
        assert_eq!(taken(&events), [after(7, false, false)]);
        // What the painter says goes first: the refreshes without news were its work, or a rest.
        events.note_lead(Lead::Unsaid);
        events.note_lead(Lead::Work);
        events.note_submitted(9);
        events.note_lead(Lead::Rest);
        events.note_submitted(10);
        events.note_lead(Lead::Aside);
        events.note_submitted(11);
        assert_eq!(
            taken(&events),
            [after(10, true, false), after(11, true, true)]
        );
    }

    /// The image of the return of a window hidden is aside unless its painter says otherwise. Fault to
    /// see failing: the interface painted alone at the return counted in the figures.
    #[test]
    fn a_rest_of_the_window_lets_its_painter_say_more() {
        assert_eq!(Lead::Aside.then(Lead::Aside), Lead::Aside);
        assert_eq!(Lead::Aside.then(Lead::Unsaid), Lead::Aside);
        assert_eq!(Lead::Aside.then(Lead::Rest), Lead::Rest);
        assert_eq!(Lead::Aside.then(Lead::Work), Lead::Rest, "it was hidden");
        assert_eq!(Lead::Unsaid.then(Lead::Work), Lead::Work);
        assert_eq!(Lead::Work.then(Lead::Rest), Lead::Work, "the first holds");
    }

    /// A queue full says so, once.
    #[test]
    fn notes_missed_are_said() {
        let events = ImageEvents::default();
        events.follow();
        for _ in 0..NOTES {
            events.note_worked((1, Nanos(1)), (1, None), None);
        }
        assert!(!events.take_missed());
        events.note_worked((1, Nanos(1)), (1, None), None);
        assert!(events.take_missed() && !events.take_missed());
    }

    /// Noting allocates nothing once followed.
    #[test]
    fn noting_allocates_nothing() {
        let events = ImageEvents::default();
        events.follow();
        let times = [shown(1, 10, PresentedKind::Displayed)];
        events.note_shown(&times);
        let clock = MonotonicClock::start();
        let next = [shown(2, 20, PresentedKind::Displayed)];
        let counted = t3dd_base::test_support::allocations_of!(|| {
            events.note_lead(Lead::Unsaid);
            events.note_submitted(2);
            events.note_worked((2, Nanos(15)), (1, Some(1)), Some(1));
            events.note_presented(2, &clock);
            events.note_shown(&next);
        });
        assert_eq!(counted, 0);
        assert_eq!(taken(&events).len(), 4);
    }
}
