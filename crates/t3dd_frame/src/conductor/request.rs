//! The images the system asks for (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/005-scene-immobile-et-latence.md` §3.10, §3.16 point 5, §3.17 point 8):
//! one route, the loop's. A window exposed again, resized, moved to another scale or display, a
//! surface made again, a resource of the graphics card made ready: each asks the stage it
//! concerns, or every stage, for one image. The image is drawn from the last state published,
//! without a new step, and it never wakes the simulation of a sleeping track.
//!
//! **The table.** A summary word, alone on its cache line, and one flag per place of an output
//! stage, reserved when the stage is added, off the frame: the flags live in segments of growing
//! size (the first holds one flag, each next one twice as many), each made once and never moved,
//! so that a handle shared with other threads reaches every flag without a lock while the table
//! grows. The table holds the conductor's `WakeHandle`.
//!
//! **When a request wakes the conductor.** Only when it rests: no lot out, no track awake, the
//! rest where it arms the wake of the log. Going to rest, the conductor raises a bit of rest in
//! the summary word by one read-modify-write, and does not sleep if a request was raised in it
//! already; it lowers the bit as it leaves the rest. A request reads the bit in the result of its
//! own write of the summary: the conductor rests and no request was raised before, it wakes it,
//! once for every request until the conductor lowers the summary. In play, or with a lot out, a
//! request wakes nothing: the next cycle, which the deadline of a step, the return of a lot or
//! the deadline of a stage brings, serves it. The bit of rest is never taken for a request.
//!
//! **The news of the stages** (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 39 point 2). The same word carries one more
//! bit, raised by a request of a stage deposited on the board of the outputs and by a lease that
//! drops: the conductor reads it with the requests, in the read it already makes, and applies the
//! news once the load of the main track is home. The first news not taken wakes the conductor, at
//! rest or in play (`raise_stage_news`).
//!
//! **What each path pays.** Nobody asks, in play: the conductor reads the summary word once per
//! cycle, one relaxed load, and nothing else. Going to rest: one read-modify-write; leaving it:
//! one. A request for one stage: an acquire load of the count of stages and of its segment, a
//! relaxed store of its flag, one read-modify-write of the summary word; at rest, the first one
//! also wakes the conductor and counts the wake (a relaxed add). A request for every stage: the
//! read-modify-write, and the same wake at rest, whatever the count of stages. The cycle that
//! finds a request raised: one read-modify-write of the summary, then the flags walked in their
//! order, segment by segment: an acquire load per segment, a relaxed load per stage, and an
//! exchange of each flag raised; one call on each stage asked. Nothing allocates, nothing locks,
//! nothing waits.
//!
//! **Why no request is lost, and none is served twice.** A request raises its flag, then the
//! summary with a release; the conductor lowers the requests of the summary with an acquire,
//! then reads the flags. A request whose summary write comes before the conductor's is seen by
//! it, its flag with it (the release and the acquire order them). One that comes after is served
//! at the next cycle: in play, that cycle comes by itself; at rest, the request and the
//! conductor's raise of its bit of rest are two writes of one word, in one order: the request
//! that comes first is found by the raise, and the conductor does not sleep; the one that comes
//! after finds the bit and wakes it (a wake that comes while it is awake makes its next wait
//! return at once). A flag the cycle before took early was served then, and the next cycle finds
//! only the summary raised and calls nothing. A stage is called at most once per cycle, however
//! many requests and sources: its own image then answers them all.

use core::sync::atomic::{AtomicU8, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use t3dd_alloc::CacheAligned;
use t3dd_base::Nanos;

use super::output::OutputId;
use super::waiter::WakeHandle;

/// Fixed (format): the bit of the summary word that says at least one stage's flag is raised,
/// the first.
const SOME_STAGE: u32 = 1;
/// Fixed (format): the bit of the summary word that says every stage is asked, the next.
const EVERY_STAGE: u32 = SOME_STAGE << 1;
/// Fixed (format): the bit of the summary word that says the conductor asks a stage again, its
/// image refused by the scheduler, the next.
const ASKED_AGAIN: u32 = EVERY_STAGE << 1;
/// Fixed (format): the bit of the summary word that says the conductor rests, the next: never a
/// request.
const RESTING: u32 = ASKED_AGAIN << 1;
/// Fixed (format): the bit of the summary word that says the board of the outputs has news of
/// its stages, the next: a request of a stage, of a graph that replaces its own or of a consumer
/// deposited, or a lease dropped (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
/// amendment 39 point 2, `008-api-publique.md` F1.4).
const STAGE_NEWS: u32 = RESTING << 1;
/// The bits a request of the system or a news of the stages raises: one that finds none of them
/// raised, the conductor resting, wakes it.
const ASKED: u32 = SOME_STAGE | EVERY_STAGE | STAGE_NEWS;
/// The bits whose cases of the stages a cycle walks.
const WALKED: u32 = SOME_STAGE | EVERY_STAGE | ASKED_AGAIN;

/// Fixed (format): the bit of a stage's case that says it is asked an image now.
const CASE_ASKED: u8 = 1;
/// Fixed (format): the bit of a stage's case that says an image is asked for a time of display,
/// kept in its dated word, the next.
const CASE_DATED: u8 = CASE_ASKED << 1;
/// Fixed (format): the dated word of a case that holds no time.
const NO_TIME: u64 = u64::MAX;

/// Fixed (structure): the segments of flags, enough for every identifier of a stage. A stage's
/// place `p` lives in the segment `log2(p + 1)`, which holds `2^segment` flags: the places of a
/// `u16` identifier, up to `u16::MAX`, need `u16::BITS + 1` segments.
const SEGMENTS: usize = u16::BITS as usize + 1;

/// The segment of the place `place`, and the place in it: segments of 1, 2, 4… flags.
#[inline]
fn segment_of(place: usize) -> (usize, usize) {
    t3dd_collections::doubling_segment(place, 1)
}

/// The case of one stage: its bits, and the nearest time of display asked of it (`NO_TIME`
/// when none).
#[derive(Debug)]
struct Case {
    bits: AtomicU8,
    dated: AtomicU64,
}

impl Case {
    fn new() -> Self {
        Self {
            bits: AtomicU8::new(0),
            dated: AtomicU64::new(NO_TIME),
        }
    }
}

/// What a cycle takes of the summary word (`ImageRequests::take`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct SummaryTaken {
    /// Every stage is asked an image.
    pub(crate) every: bool,
    /// Some case of a stage may be raised: the cases are walked.
    pub(crate) cases: bool,
    /// The board of the outputs has news of its stages.
    pub(crate) stage_news: bool,
}

/// What a cycle takes of the case of one stage: whether it is asked an image now, and the time
/// of display asked of it, if any (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` amendment 22 point 10 (c)).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) struct Taken {
    /// An image is asked now.
    pub(crate) asked: bool,
    /// An image is asked for this time of display.
    pub(crate) dated: Option<Nanos>,
}

/// The table of the image requests of one conductor: shared by every handle it gave, read by the
/// conductor once per cycle.
#[derive(Debug)]
pub(crate) struct ImageRequests {
    /// `SOME_STAGE` and `EVERY_STAGE`, raised by the requests, `ASKED_AGAIN` and `RESTING` by
    /// the conductor; lowered by the conductor.
    summary: CacheAligned<AtomicU32>,
    /// The requests that woke the conductor at rest.
    wakes: AtomicU64,
    /// The stages whose flag is reserved: a request names one of them, or nothing.
    stages: AtomicUsize,
    /// The cases, by segment; a segment is made when its first stage is added.
    flags: [OnceLock<Box<[Case]>>; SEGMENTS],
    /// The conductor's wake.
    wake: WakeHandle,
}

impl ImageRequests {
    /// The table of a conductor woken by `wake`, without a stage yet.
    pub(crate) fn new(wake: WakeHandle) -> Self {
        Self {
            summary: CacheAligned(AtomicU32::new(0)),
            wakes: AtomicU64::new(0),
            stages: AtomicUsize::new(0),
            flags: core::array::from_fn(|_| OnceLock::new()),
            wake,
        }
    }

    /// Reserves the flag of the stage of place `place`, the next one added, off the frame: its
    /// segment is made if it is the first of it. Only the conductor adds, so the making is never
    /// contended; the count is published after, with a release, so that a request that reads it
    /// finds the segment made.
    pub(crate) fn reserve(&self, place: usize) {
        let (segment, _) = segment_of(place);
        if let Some(cell) = self.flags.get(segment) {
            // A segment of the table holds `2^segment` flags, `segment` below `SEGMENTS`.
            let length = 1_usize << segment;
            cell.get_or_init(|| (0..length).map(|_| Case::new()).collect());
        }
        // A place taken again keeps the count: the places under it are reserved already.
        self.stages
            .fetch_max(place.saturating_add(1), Ordering::Release);
    }

    /// The case of the stage of place `place`, if it is reserved.
    #[inline]
    fn flag(&self, place: usize) -> Option<&Case> {
        let (segment, at) = segment_of(place);
        self.flags.get(segment)?.get()?.get(at)
    }

    /// The case of `stage`, if this conductor added it.
    #[inline]
    fn case_of(&self, stage: OutputId) -> Option<&Case> {
        let place = usize::from(stage.to_raw());
        // Acquire: the segment of a stage counted is made before the count is published.
        if place >= self.stages.load(Ordering::Acquire) {
            return None;
        }
        self.flag(place)
    }

    /// Asks one image of `stage`. A stage this conductor never added asks nothing.
    #[inline]
    pub(crate) fn request(&self, stage: OutputId) {
        let Some(case) = self.case_of(stage) else {
            return;
        };
        // Relaxed: the release of the summary below publishes it to the conductor.
        case.bits.fetch_or(CASE_ASKED, Ordering::Relaxed);
        self.raise(SOME_STAGE);
    }

    /// Asks an image of `stage` for the time of display `display_at`: the case keeps the nearest
    /// time asked, written before its bit, then the summary is raised as for a request. A stage
    /// this conductor never added asks nothing.
    #[inline]
    fn request_at(&self, stage: OutputId, display_at: Nanos) {
        let Some(case) = self.case_of(stage) else {
            return;
        };
        // The time, then its bit with a release: a cycle that takes the bit with an acquire sees
        // the time written before it. A time written after the conductor took the bit is taken
        // with the next bit, or by a cycle that finds a bit whose time is gone and does nothing.
        case.dated.fetch_min(display_at.0, Ordering::Relaxed);
        case.bits.fetch_or(CASE_DATED, Ordering::Release);
        self.raise(SOME_STAGE);
    }

    /// Raises again the flag of the stage of place `place`, whose image the scheduler refused:
    /// the conductor, which alone calls it, serves it at its next cycle. No wake, and the bit
    /// does not keep the conductor from sleeping: the next cycle comes by the deadline of the
    /// retry of the image, or, for a conductor with neither a track nor a stage at a cadence,
    /// which gives the retry no deadline, by its next wake, whatever brings it; a conductor kept
    /// awake would spin for as long as the refusal lasts. A request of the system that comes
    /// meanwhile still wakes it at rest: this bit is not one of theirs. Relaxed: the conductor
    /// reads it on its own thread.
    pub(crate) fn ask_again(&self, place: usize) {
        if let Some(case) = self.flag(place) {
            case.bits.fetch_or(CASE_ASKED, Ordering::Relaxed);
            self.summary.fetch_or(ASKED_AGAIN, Ordering::Relaxed);
        }
    }

    /// Says to the conductor that the board has news of its stages: a request of a stage
    /// deposited, or a lease dropped. The same write as a request; the first news not yet taken
    /// wakes the conductor whether it rests or not: a conductor in play may have no deadline to
    /// bring its next cycle (a track in lockstep whose last stage left waits for a stage, its
    /// only due being the image of a stage). A wake while it is awake makes its next wait return
    /// at once: one cycle more, at a news, which is rare.
    #[inline]
    pub(crate) fn raise_stage_news(&self) {
        self.raise_waking(STAGE_NEWS, true);
    }

    /// Raises `bit` in the summary, and wakes the conductor if it rests and no request was
    /// raised in it before.
    #[inline]
    fn raise(&self, bit: u32) {
        self.raise_waking(bit, false);
    }

    /// Raises `bit` in the summary, and wakes the conductor if it rests and no request was raised
    /// in it before, a wake counted; with `first_wakes`, also when `bit` was not yet raised,
    /// whether it rests or not.
    #[inline]
    fn raise_waking(&self, bit: u32, first_wakes: bool) {
        // Release: what is stored before is seen by the conductor that takes the summary with an
        // acquire.
        let before = self.summary.fetch_or(bit, Ordering::Release);
        let at_rest = before & RESTING != 0 && before & ASKED == 0;
        if at_rest {
            self.wakes.fetch_add(1, Ordering::Relaxed);
        }
        if at_rest || (first_wakes && before & bit == 0) {
            self.wake.wake();
        }
    }

    /// Whether the table wakes the wait `wake` wakes.
    pub(crate) fn wakes_through(&self, wake: &WakeHandle) -> bool {
        self.wake.same_as(wake)
    }

    /// The conductor goes to rest: its bit raised, and whether a request waits already, in which
    /// case it does not sleep. One write of the word: a request either comes before it, and is
    /// found here, or after it, and wakes the conductor. Relaxed: the cycle that serves the
    /// request takes the summary with an acquire.
    #[inline]
    pub(crate) fn rest(&self) -> bool {
        self.summary.fetch_or(RESTING, Ordering::Relaxed) & ASKED != 0
    }

    /// The conductor leaves the rest: its bit lowered, and no request wakes it any more.
    #[inline]
    pub(crate) fn leave_rest(&self) {
        self.summary.fetch_and(!RESTING, Ordering::Relaxed);
    }

    /// The requests that woke the conductor at rest.
    #[inline]
    pub(crate) fn wakes(&self) -> u64 {
        self.wakes.load(Ordering::Relaxed)
    }

    /// Whether a request waits: the conductor's one read per cycle; the bit of rest is no
    /// request. Relaxed: a request it misses here woke it, or is read at the next cycle, which
    /// the play brings, or which the rest refuses to sleep before.
    #[inline]
    pub(crate) fn raised(&self) -> bool {
        self.summary.load(Ordering::Relaxed) & !RESTING != 0
    }

    /// Lowers the requests of the summary, keeping the bit of rest, and says what was raised.
    /// Acquire: the flags raised before the requests it takes, and the requests of stages
    /// deposited before their news, are seen by the reads that follow.
    #[inline]
    pub(crate) fn take(&self) -> SummaryTaken {
        let taken = self.summary.fetch_and(RESTING, Ordering::Acquire);
        SummaryTaken {
            every: taken & EVERY_STAGE != 0,
            cases: taken & WALKED != 0,
            stage_news: taken & STAGE_NEWS != 0,
        }
    }

    /// The cases of the stages, in the order of their places, each lowered as it is reached and
    /// said asked or not, with the time of display asked of it: walked segment by segment, each
    /// segment read once. The caller stops at its count of stages; a case it does not reach is
    /// left as it is. Relaxed: ordered by the exchange of the summary before it; a bit raised
    /// after that exchange is taken now or at the next raise of the summary, never twice. A dated
    /// bit is taken before its word: a time written meanwhile is taken now, and the bit it raises
    /// finds an empty word at the next cycle, which does nothing.
    #[inline]
    pub(crate) fn take_in_order(&self) -> impl Iterator<Item = Taken> + '_ {
        // The segments are made in the order of the places: the first one not made ends them.
        self.flags
            .iter()
            .map_while(OnceLock::get)
            .flat_map(|segment| segment.iter())
            .map(|case| {
                let bits = match case.bits.load(Ordering::Relaxed) {
                    0 => 0,
                    // Acquire: the time written before a dated bit is seen with it.
                    _ => case.bits.swap(0, Ordering::Acquire),
                };
                let dated = if bits & CASE_DATED == 0 {
                    None
                } else {
                    match case.dated.swap(NO_TIME, Ordering::Relaxed) {
                        NO_TIME => None,
                        at => Some(Nanos(at)),
                    }
                };
                Taken {
                    asked: bits & CASE_ASKED != 0,
                    dated,
                }
            })
    }
}

/// The handle that asks a conductor for images: given to the modules at their installation, off
/// the frame (`FrameConductor::image_requests`); clone it for each thread that asks. A request
/// never allocates, never locks, never waits: a few atomic operations, and a wake of the
/// conductor when none was waiting. However many requests come between two images of a stage,
/// from however many sources, the stage draws one image.
#[derive(Clone, Debug)]
pub struct ImageRequestHandle {
    requests: Arc<ImageRequests>,
}

impl ImageRequestHandle {
    /// The handle of `requests`.
    pub(crate) fn new(requests: Arc<ImageRequests>) -> Self {
        Self { requests }
    }

    /// What wakes the conductor without asking an image: a stage that waits for an event of its
    /// own (the end of an image on the card) has it raised, and answers at its next look
    /// (`OutputStage::image_due`). A wake without cause costs one look.
    pub fn wake_handle(&self) -> WakeHandle {
        self.requests.wake.clone()
    }

    /// Asks one image of `stage`, drawn even without a new step: a window exposed, resized,
    /// moved to another scale or display, a surface made again. An identifier no stage of this
    /// conductor has asks nothing. An identifier kept past its stage, whose place another stage
    /// took again, makes at most one image more of that stage: never a fault (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
    /// amendment 39 point 5).
    #[inline]
    pub fn request(&self, stage: OutputId) {
        self.requests.request(stage);
    }

    /// Asks one image of every stage: a resource of the graphics card made ready, which every
    /// image may show. One write, whatever the count of stages; a stage added before the
    /// conductor serves it is asked too.
    #[inline]
    pub fn request_all(&self) {
        self.requests.raise(EVERY_STAGE);
    }

    /// Asks an image of `stage` for the time of display `display_at`: the image of a video, which
    /// its decoder prepares ahead. The stage serves it at its first due image whose time of
    /// display aimed at is not earlier than `display_at` by more than half its period, and only
    /// once; a stage at rest stays at rest, and the request wakes the conductor when it rests.
    /// The stage keeps the nearest time asked: a producer poses only its next time, and poses it
    /// again at each image it prepares. No lock, no allocation: a `fetch_min`, two bits, and a
    /// wake when the conductor rests. An identifier no stage of this conductor has asks nothing.
    #[inline]
    pub fn request_at(&self, stage: OutputId, display_at: Nanos) {
        self.requests.request_at(stage, display_at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first `count` flags, taken as a cycle takes them.
    fn taken(requests: &ImageRequests, count: usize) -> Vec<bool> {
        requests
            .take_in_order()
            .take(count)
            .map(|taken| taken.asked)
            .collect()
    }

    /// Whether `T` crosses threads.
    fn shared<T: Send + Sync>() {}

    #[test]
    fn the_handle_crosses_threads() {
        shared::<ImageRequestHandle>();
    }

    #[test]
    fn places_fill_their_segments_in_order() {
        assert_eq!(segment_of(0), (0, 0));
        assert_eq!(segment_of(1), (1, 0));
        assert_eq!(segment_of(2), (1, 1));
        assert_eq!(segment_of(3), (2, 0));
        assert_eq!(segment_of(6), (2, 3));
        assert_eq!(segment_of(7), (3, 0));
        // The last identifier of a stage has a segment.
        let (segment, at) = segment_of(usize::from(u16::MAX));
        assert_eq!(segment, SEGMENTS - 1);
        assert!(at < 1 << segment);
    }

    #[test]
    fn a_request_is_taken_once() {
        let requests = ImageRequests::new(WakeHandle::of_current_thread());
        for place in 0..5 {
            requests.reserve(place);
        }
        let handle = ImageRequestHandle::new(Arc::new(requests));
        handle.request(OutputId(3));
        handle.request(OutputId(3));
        // Never added: nothing.
        handle.request(OutputId(9));
        let requests = &handle.requests;
        assert!(requests.raised());
        assert!(!requests.take().every);
        assert!(!requests.raised());
        assert_eq!(taken(requests, 5), [false, false, false, true, false]);
        assert_eq!(taken(requests, 5), [false; 5]);
        handle.request_all();
        assert!(requests.take().every);
        assert_eq!(taken(requests, 5), [false; 5]);
    }

    #[test]
    fn a_dated_request_keeps_the_nearest_time_once() {
        let requests = ImageRequests::new(WakeHandle::of_current_thread());
        requests.reserve(0);
        requests.reserve(1);
        let handle = ImageRequestHandle::new(Arc::new(requests));
        handle.request_at(OutputId(1), Nanos(900));
        handle.request_at(OutputId(1), Nanos(400));
        handle.request_at(OutputId(1), Nanos(700));
        // Never added: nothing.
        handle.request_at(OutputId(5), Nanos(1));
        let requests = &handle.requests;
        assert!(requests.raised());
        assert!(!requests.take().every);
        let cases: Vec<Taken> = requests.take_in_order().take(2).collect();
        let dated = Taken {
            asked: false,
            dated: Some(Nanos(400)),
        };
        assert_eq!(cases, [Taken::default(), dated]);
        // Taken once: the next walk finds nothing.
        assert!(
            requests
                .take_in_order()
                .take(2)
                .all(|taken| taken == Taken::default())
        );
        // A bit whose time was already taken does nothing.
        if let Some(case) = requests.flag(1) {
            case.bits.fetch_or(CASE_DATED, Ordering::Relaxed);
        }
        assert!(
            requests
                .take_in_order()
                .take(2)
                .all(|taken| taken == Taken::default())
        );
    }

    #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
    #[test]
    fn a_raised_summary_wakes_no_more() {
        let woken = Arc::new(core::sync::atomic::AtomicBool::new(false));
        let requests = ImageRequests::new(WakeHandle::of_flagged_thread(Arc::clone(&woken)));
        requests.reserve(0);
        requests.reserve(1);
        let handle = ImageRequestHandle::new(Arc::new(requests));
        // Each wake sets the flag before it returns: one swap says whether one came.
        let woke = || woken.swap(false, Ordering::SeqCst);
        // What a cycle does: the summary lowered, every flag taken.
        let serve = |requests: &ImageRequests| {
            let _ = requests.take();
            let _ = taken(requests, 2);
        };
        // The conductor does not rest: no request wakes it.
        handle.request(OutputId(0));
        handle.request_all();
        assert!(!woke(), "a request in play wakes nothing");
        assert!(handle.requests.raised());
        serve(&handle.requests);
        // At rest, the first request wakes it.
        assert!(!handle.requests.rest(), "nothing waits");
        assert!(!handle.requests.raised(), "the rest is no request");
        handle.request(OutputId(0));
        assert!(woke(), "the first request wakes the conductor");
        handle.request(OutputId(1));
        handle.request(OutputId(0));
        handle.request_all();
        assert!(!woke(), "the summary raised, no request wakes it again");
        serve(&handle.requests);
        handle.request_all();
        assert!(woke(), "the summary lowered, the next request wakes it");
        assert_eq!(handle.requests.wakes(), 2);
        // A request raised before the conductor rests: it does not sleep, and nothing wakes it.
        serve(&handle.requests);
        handle.requests.leave_rest();
        handle.request(OutputId(1));
        assert!(handle.requests.rest(), "a request waits: no sleep");
        assert!(!woke());
        assert!(!handle.requests.take().every);
        assert_eq!(taken(&handle.requests, 2), [false, true]);
        // A refused image asked again wakes nothing; a request of the system that comes
        // meanwhile still wakes the conductor, once.
        let _ = handle.requests.take();
        handle.requests.ask_again(1);
        assert!(!woke());
        assert!(handle.requests.raised());
        handle.request(OutputId(0));
        handle.request(OutputId(1));
        assert!(woke(), "a request after a refusal wakes the conductor");
        assert!(!woke());
        assert!(!handle.requests.take().every);
        assert_eq!(taken(&handle.requests, 2), [true, true]);
    }
}
