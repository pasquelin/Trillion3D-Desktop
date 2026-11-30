//! The images the system asks for (`docs/design/frame.md` §3.10, §3.16 point 5, §3.17 point 8):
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

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicU64, AtomicUsize, Ordering};
use std::sync::{Arc, OnceLock};

use t3dd_alloc::CacheAligned;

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
/// The bits a request of the system raises: a request that finds none of them raised, the
/// conductor resting, wakes it.
const ASKED: u32 = SOME_STAGE | EVERY_STAGE;

/// Fixed (structure): the segments of flags, enough for every identifier of a stage. A stage's
/// place `p` lives in the segment `log2(p + 1)`, which holds `2^segment` flags: the places of a
/// `u16` identifier, up to `u16::MAX`, need `u16::BITS + 1` segments.
const SEGMENTS: usize = u16::BITS as usize + 1;

/// The segment of the place `place`, and the place in it.
#[inline]
fn segment_of(place: usize) -> (usize, usize) {
    let counted = place.saturating_add(1);
    let segment = counted.ilog2();
    // `counted` is at least `2^segment`, its leading bit.
    (
        usize::try_from(segment).unwrap_or(usize::MAX),
        counted - (1_usize << segment),
    )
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
    /// The flags, by segment; a segment is made when its first stage is added.
    flags: [OnceLock<Box<[AtomicBool]>>; SEGMENTS],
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
            cell.get_or_init(|| (0..length).map(|_| AtomicBool::new(false)).collect());
        }
        self.stages
            .store(place.saturating_add(1), Ordering::Release);
    }

    /// The flag of the stage of place `place`, if it is reserved.
    #[inline]
    fn flag(&self, place: usize) -> Option<&AtomicBool> {
        let (segment, at) = segment_of(place);
        self.flags.get(segment)?.get()?.get(at)
    }

    /// Asks one image of `stage`. A stage this conductor never added asks nothing.
    #[inline]
    fn request(&self, stage: OutputId) {
        let place = usize::from(stage.to_raw());
        // Acquire: the segment of a stage counted is made before the count is published.
        if place >= self.stages.load(Ordering::Acquire) {
            return;
        }
        let Some(flag) = self.flag(place) else {
            return;
        };
        // Relaxed: the release of the summary below publishes it to the conductor.
        flag.store(true, Ordering::Relaxed);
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
        if let Some(flag) = self.flag(place) {
            flag.store(true, Ordering::Relaxed);
            self.summary.fetch_or(ASKED_AGAIN, Ordering::Relaxed);
        }
    }

    /// Raises `bit` in the summary, and wakes the conductor if it rests and no request was
    /// raised in it before.
    #[inline]
    fn raise(&self, bit: u32) {
        // Release: the flag stored before is seen by the conductor that takes the summary with
        // an acquire.
        let before = self.summary.fetch_or(bit, Ordering::Release);
        if before & RESTING != 0 && before & ASKED == 0 {
            self.wakes.fetch_add(1, Ordering::Relaxed);
            self.wake.wake();
        }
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

    /// Lowers the requests of the summary, keeping the bit of rest, and says whether every stage
    /// was asked. Acquire: the flags raised before the requests it takes are seen by the reads
    /// that follow.
    #[inline]
    pub(crate) fn take(&self) -> bool {
        self.summary.fetch_and(RESTING, Ordering::Acquire) & EVERY_STAGE != 0
    }

    /// The flags of the stages, in the order of their places, each lowered as it is reached and
    /// said raised or not: walked segment by segment, each segment read once. The caller stops
    /// at its count of stages; a flag it does not reach is left as it is. Relaxed: ordered by the
    /// exchange of the summary before it; a flag raised after that exchange is taken now or at
    /// the next raise of the summary, never twice.
    #[inline]
    pub(crate) fn take_in_order(&self) -> impl Iterator<Item = bool> + '_ {
        // The segments are made in the order of the places: the first one not made ends them.
        self.flags
            .iter()
            .map_while(OnceLock::get)
            .flat_map(|segment| segment.iter())
            .map(|flag| flag.load(Ordering::Relaxed) && flag.swap(false, Ordering::Relaxed))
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

    /// Asks one image of `stage`, drawn even without a new step: a window exposed, resized,
    /// moved to another scale or display, a surface made again. An identifier no stage of this
    /// conductor has asks nothing.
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
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The first `count` flags, taken as a cycle takes them.
    fn taken(requests: &ImageRequests, count: usize) -> Vec<bool> {
        requests.take_in_order().take(count).collect()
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
        assert!(!requests.take());
        assert!(!requests.raised());
        assert_eq!(taken(requests, 5), [false, false, false, true, false]);
        assert_eq!(taken(requests, 5), [false; 5]);
        handle.request_all();
        assert!(requests.take());
        assert_eq!(taken(requests, 5), [false; 5]);
    }

    #[cfg(not(all(target_arch = "wasm32", target_os = "unknown")))]
    #[test]
    fn a_raised_summary_wakes_no_more() {
        let woken = Arc::new(AtomicBool::new(false));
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
        assert!(!handle.requests.take());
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
        assert!(!handle.requests.take());
        assert_eq!(taken(&handle.requests, 2), [true, true]);
    }
}
