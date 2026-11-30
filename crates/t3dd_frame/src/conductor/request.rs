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
//! **What each path pays.** Nobody asks: the conductor reads the summary word once per cycle, one
//! relaxed load, and nothing else. A request for one stage: an acquire load of the count of
//! stages and of its segment, a relaxed store of its flag, one read-modify-write of the summary
//! word; and a wake of the conductor only when no request was raised in the summary, once for
//! every request until the conductor lowers it. A request for every stage: the read-modify-write and the same
//! wake, whatever the count of stages. The cycle that finds the summary raised: one exchange of
//! the summary, then per stage a relaxed load of its flag, and an exchange of each flag raised;
//! one call on each stage asked. Nothing allocates, nothing locks, nothing waits.
//!
//! **Why no request is lost, and none is served twice.** A request raises its flag, then the
//! summary with a release; the conductor lowers the summary with an acquire, then reads the
//! flags. A request whose summary write comes before the conductor's exchange is seen by it, its
//! flag with it (the release and the acquire order them). One that comes after found the summary
//! down: it wakes the conductor, whose next wait returns at once (a wake that comes while it is
//! awake is kept), and it is served at the next cycle; its flag, if the cycle before took it
//! early, was served then, and the next cycle finds only the summary raised and calls nothing. A
//! stage is called at most once per cycle, however many requests and sources: its own image
//! then answers them all.

use core::sync::atomic::{AtomicBool, AtomicU32, AtomicUsize, Ordering};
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
/// The bits a request of the system raises: a request that finds none of them raised wakes the
/// conductor.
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
    /// `SOME_STAGE` and `EVERY_STAGE`, raised by the requests, `ASKED_AGAIN` by the conductor;
    /// lowered by the conductor.
    summary: CacheAligned<AtomicU32>,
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
    /// the conductor, which alone calls it, serves it at its next cycle. No wake: the retry of
    /// the image wakes the conductor. A request of the system that comes meanwhile still wakes
    /// it: this bit is not one of theirs. Relaxed: the conductor reads it on its own thread.
    pub(crate) fn ask_again(&self, place: usize) {
        if let Some(flag) = self.flag(place) {
            flag.store(true, Ordering::Relaxed);
            self.summary.fetch_or(ASKED_AGAIN, Ordering::Relaxed);
        }
    }

    /// Raises `bit` in the summary, and wakes the conductor if no request was raised in it.
    #[inline]
    fn raise(&self, bit: u32) {
        // Release: the flag stored before is seen by the conductor that takes the summary with
        // an acquire.
        if self.summary.fetch_or(bit, Ordering::Release) & ASKED == 0 {
            self.wake.wake();
        }
    }

    /// Whether a request waits: the conductor's one read per cycle. Relaxed: a request it misses
    /// here woke it, and the wake orders the read of the next cycle after the request.
    #[inline]
    pub(crate) fn raised(&self) -> bool {
        self.summary.load(Ordering::Relaxed) != 0
    }

    /// Lowers the summary and says whether every stage was asked. Acquire: the flags raised
    /// before the requests it takes are seen by the reads that follow.
    #[inline]
    pub(crate) fn take(&self) -> bool {
        self.summary.swap(0, Ordering::Acquire) & EVERY_STAGE != 0
    }

    /// Lowers the flag of the stage of place `place` and says whether it was raised. Relaxed:
    /// ordered by the exchange of the summary before it; a flag raised after that exchange is
    /// taken now or at the next raise of the summary, never twice.
    #[inline]
    pub(crate) fn take_stage(&self, place: usize) -> bool {
        self.flag(place)
            .is_some_and(|flag| flag.load(Ordering::Relaxed) && flag.swap(false, Ordering::Relaxed))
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
        let taken: Vec<bool> = (0..5).map(|place| requests.take_stage(place)).collect();
        assert_eq!(taken, [false, false, false, true, false]);
        assert!(!requests.take_stage(3));
        handle.request_all();
        assert!(requests.take());
        assert!((0..5).all(|place| !requests.take_stage(place)));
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
        handle.request(OutputId(0));
        assert!(woke(), "the first request wakes the conductor");
        handle.request(OutputId(1));
        handle.request(OutputId(0));
        handle.request_all();
        assert!(!woke(), "the summary raised, no request wakes it again");
        let _ = handle.requests.take();
        handle.request_all();
        assert!(woke(), "the summary lowered, the next request wakes it");
        // A refused image asked again wakes nothing: its retry does; a request of the system
        // that comes meanwhile still wakes the conductor, once.
        let _ = handle.requests.take();
        handle.requests.ask_again(1);
        assert!(!woke());
        assert!(handle.requests.raised());
        handle.request(OutputId(0));
        handle.request(OutputId(1));
        assert!(woke(), "a request after a refusal wakes the conductor");
        assert!(!woke());
        assert!(!handle.requests.take());
        assert!(handle.requests.take_stage(0));
        assert!(handle.requests.take_stage(1));
    }
}
