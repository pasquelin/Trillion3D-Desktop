//! The thread of presentation of a window, and the hand-off of its images to it
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/017-presentation-les-fils-qui-recoit-qui-presente.md` §3.6, the thread of presentation, which alone may wait;
//! `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/012-gpu-suite-la-surface-ne-peut-pas-survivr.md` §3.20, demand 2, the display link).
//!
//! The main thread composes an image on the processor, writes it where the GPU reads it, and hands
//! it over ([`Handoff::post`]): sent, the thread unparked; it never takes an image of the screen
//! and never waits for one. The thread of presentation of the window parks between two images.
//! The display link wakes it at each update of the screen (as do an image handed over, a surface
//! given back and the end); at each wake it reads, in this order, the surface given back, a lend
//! asked, the newest update of the link, the images handed over (the newest replaces one that
//! waits, given back unpresented), then presents the newest image into the image of the update,
//! kept until its time is past (an image handed over between two updates shows at the time of the
//! last, never waits a period for the next), and parks again. An update gives a time alone: "the
//! image of the update" is the image the layer gives when one is presented for that time. A window
//! covered by another keeps its updates; one made small or put away gets none and holds nothing:
//! the thread parks, the main thread goes on. An image handed over for a window hidden, drawn
//! before the window shows, is presented at once; one that could not be is tried again after a
//! wait, longer while its layer gives no image ([`again_after`]), for no update would wake the
//! thread for it ([`Handoff::set_hidden`]).
//!
//! The surface is lent to the main thread for what only it may do (the size of its layer): asked
//! by [`Handoff::ask_lend`], sent by the thread, changed and sent back by [`Handoff::follow`], the
//! main thread woken for it; never awaited. An image of a size the surface does not have yet waits
//! for it while a lend is under way.
//!
//! The rule of every wait of the thread: each `park` is followed by a reading of every source
//! before the next (only `try_recv`, never a wait on a channel): a wake that comes while it works
//! leaves its token, and the next `park` returns at once. The one other `park`, the wait for the
//! token of a busy queue ([`TokenWait::wait`]), may take a wake meant for a source: the turn that
//! made it is followed by another, every source read again, before the thread parks.

use core::time::Duration;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{
    Receiver, RecvTimeoutError, SyncSender, TryRecvError, TrySendError, sync_channel,
};
use std::thread::{JoinHandle, Thread};
use std::time::Instant;

use t3dd_base::NanoDuration;
use t3dd_metal_bridge::LayerExtent;

use crate::token_wait::{Joined, TokenWait, Waited};

/// Fixed (structure): the places of the way a lent surface goes, there and back: one, a surface
/// lent at a time.
const LENT_PLACES: usize = 1;

/// Fixed (structure): the places of the way of a failure of the thread: its first, after which it
/// ends.
const FAILURE_PLACES: usize = 1;

/// Fixed (structure): the doublings of the wait before the image of a window hidden is tried again,
/// at most, its layer giving none: the longest is 64 times `editor.present.busy_wait_most_us`.
const AGAIN_DOUBLINGS: u32 = 6;

/// How long the thread waits before it tries the image of a window hidden again, the layer having
/// given none `no_image` times in a row: `most`, doubled at each time past the first, bounded. A
/// layer that never gives an image does not keep the thread awake; one that was late is soon tried.
fn again_after(most: Duration, no_image: u32) -> Duration {
    let doublings = no_image.saturating_sub(1).min(AGAIN_DOUBLINGS);
    most.saturating_mul(1_u32 << doublings)
}

/// What a thread of presentation presents into: the surface of a window and what its images go
/// through.
pub(crate) trait Screen: Send + 'static {
    /// An image handed over: where the main thread wrote it, given back once presented or replaced.
    type Image: Send + 'static;

    /// What it lends the main thread, and takes back changed.
    type Lent: Send + 'static;

    /// The update the screen gave since the last reading, if one came: an image waits to be
    /// taken, until the time given, after which an image presented into it would show late.
    fn updated(&mut self) -> Option<Instant>;

    /// The size of its images; none while it is lent.
    fn extent(&self) -> Option<LayerExtent>;

    /// Presents `image`, of its size, into the image of the update; notes on `image` what the
    /// main thread needs to write there again. The queue busy ([`Shown::Busy`]), what it made is
    /// kept for [`Self::send_again`] or [`Self::put_off`].
    fn show(&mut self, image: &mut Self::Image) -> Result<Shown, Failure>;

    /// Sends again what [`Self::show`] made and the busy queue refused: the same commands, into
    /// the same image of the update, nothing made again.
    fn send_again(&mut self, image: &mut Self::Image) -> Result<Shown, Failure>;

    /// Gives up what the busy queue refused: the commands thrown away, and the images of the
    /// screen it holds let go, so that the next update presents into its own image, never into
    /// this one, whose time is past; the image of the newest update and the updates waiting are
    /// kept. The images let go.
    fn put_off(&mut self) -> u32;

    /// Lends what the main thread changes; none when it is lent already.
    fn lend(&mut self) -> Option<Self::Lent>;

    /// Takes back what it lent, as the main thread changed it; true when the image of the last
    /// update was let go with it (the surface made at a new size).
    fn take_back(&mut self, lent: Self::Lent) -> Result<bool, String>;
}

/// Why a screen could not present an image, a fault that ends its thread: what failed, and
/// whether it failed in a submission, which may have taken and given back the token of the queue.
/// A failure before any submission touched no token: the threads that wait for it are not woken.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) struct Failure {
    message: String,
    submitted: bool,
}

impl Failure {
    /// A fault before the queue was asked anything: no token taken.
    pub(crate) fn before_sending(message: String) -> Self {
        Self {
            message,
            submitted: false,
        }
    }

    /// A fault in or after a submission: the token may have been taken and given back.
    pub(crate) fn in_sending(message: String) -> Self {
        Self {
            message,
            submitted: true,
        }
    }
}

/// What became of an image the thread presented.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Shown {
    /// Presented; taking the image of the screen took `acquired_in`.
    Presented { acquired_in: Duration },
    /// Not now: the GPU still reads what it goes through. The image of the update is kept for the
    /// next turn.
    Later,
    /// The update gave no image (`acquired_in` to learn it): the image handed over waits for the
    /// next update.
    NoImage { acquired_in: Duration },
    /// The queue was busy: another window submitted at the same moment (`gpu.queue_busy`), a
    /// passing refusal, never a fault. Nothing was submitted, what was made is kept: the thread
    /// waits, parked, for the token given back ([`TokenWait`]), and sends it again until the
    /// deadline of the update, then puts it off and the image waits for the next update.
    Busy,
}

/// An image handed over, its size, and when it was handed over.
#[derive(Debug)]
struct Frame<I> {
    image: I,
    extent: LayerExtent,
    handed: Instant,
    /// Its submissions sent again, the queue busy, over every update it was sent at.
    retries: u64,
}

/// What the main thread and the thread of presentation share: flags and counts, each one atomic.
#[derive(Debug, Default)]
struct Shared {
    /// Raised to end the thread.
    stop: AtomicBool,
    /// Raised by the main thread to have the surface lent.
    lend: AtomicBool,
    /// Raised by the main thread when it waits for an image to be given back or taken, or for
    /// the GPU: the thread wakes the loop then, once, when it gives an image back or at the next
    /// update of the screen.
    wake_main: AtomicBool,
    /// Whether the window is hidden, no update of the screen to come: its images wait for none.
    hidden: AtomicBool,
    /// The images handed over that left the hand-off: presented, replaced by a newer one, or of a
    /// size the surface no longer has.
    taken: AtomicU64,
    /// The updates of the screen in a row that found nothing to present: the window at rest.
    idle_updates: AtomicU64,
    /// The images presented.
    presented: AtomicU64,
    /// The images replaced by a newer one before they were presented.
    replaced: AtomicU64,
    /// The images let go, of a size the surface no longer had.
    unfit: AtomicU64,
    /// The updates of the screen that gave no image.
    no_image: AtomicU64,
    /// The updates of the screen in a row that gave no image, since the last presentation.
    no_image_run: AtomicU64,
    /// The longest of those runs.
    longest_no_image_run: AtomicU64,
    /// The longest acquisition of an image of the screen, in nanoseconds.
    longest_acquire_ns: AtomicU64,
    /// The longest time an image waited for the screen, in nanoseconds: from when it was handed
    /// over, or when the image before it was presented if later, to its presentation.
    longest_wait_ns: AtomicU64,
    /// The sum of those waits, in nanoseconds, for their mean.
    waits_ns: AtomicU64,
    /// The longest time between two presentations, in nanoseconds, a rest of the window included.
    longest_gap_ns: AtomicU64,
    /// The submissions sent again after the queue was busy.
    busy_retries: AtomicU64,
    /// The images put off to the next update, the queue busy until the deadline of theirs.
    busy_put_off: AtomicU64,
    /// The most submissions sent again for one image, over every update it was sent at.
    longest_busy_run: AtomicU64,
    /// The images of the screen let go as images were put off.
    busy_let_go: AtomicU64,
}

/// What the thread of presentation measured, read by the main thread.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct PresentTimes {
    /// The images presented.
    pub(crate) presented: u64,
    /// The images replaced by a newer one before they were presented.
    pub(crate) replaced: u64,
    /// The images let go, of a size the surface no longer had.
    pub(crate) unfit: u64,
    /// The updates of the screen that gave no image.
    pub(crate) no_image: u64,
    /// The most updates of the screen in a row that gave no image.
    pub(crate) longest_no_image_run: u64,
    /// The longest acquisition of an image of the screen.
    pub(crate) longest_acquire: Duration,
    /// The longest time an image waited for the screen.
    pub(crate) longest_wait: Duration,
    /// The mean time an image waited for the screen.
    pub(crate) mean_wait: Duration,
    /// The longest time between two presentations, a rest of the window included.
    pub(crate) longest_gap: Duration,
    /// What the busy queue cost.
    pub(crate) busy: BusyCounts,
}

/// What a busy queue (`gpu.queue_busy`, another window submitting at the same moment) cost a
/// thread of presentation, or the threads of several windows together.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(crate) struct BusyCounts {
    /// The submissions sent again.
    pub(crate) retries: u64,
    /// The images put off to the next update, the queue busy until the deadline of theirs.
    pub(crate) put_off: u64,
    /// The most submissions sent again for one image, over every update it was sent at.
    pub(crate) longest_run: u64,
    /// The images of the screen let go as images were put off.
    pub(crate) let_go: u64,
}

impl BusyCounts {
    /// These and `other` together: the sums, and the longer run.
    pub(crate) fn with(self, other: Self) -> Self {
        Self {
            retries: self.retries + other.retries,
            put_off: self.put_off + other.put_off,
            longest_run: self.longest_run.max(other.longest_run),
            let_go: self.let_go + other.let_go,
        }
    }

    /// Whether the queue was ever busy.
    pub(crate) fn any(self) -> bool {
        self.retries > 0 || self.put_off > 0
    }
}

/// The ends of the ways the thread of presentation holds.
struct ThreadEnds<S: Screen> {
    start: Receiver<S>,
    frames: Receiver<Frame<S::Image>>,
    free: SyncSender<S::Image>,
    home: SyncSender<S::Lent>,
    back: Receiver<S::Lent>,
    failure: SyncSender<String>,
    shared: Arc<Shared>,
    wake: Box<dyn Fn() + Send>,
    /// The sendings again an update read past its deadline still gets, the queue busy
    /// (`editor.present.late_busy_retries`).
    late_retries: u64,
    /// The wait for the token of the queue, shared by every thread of presentation of the queue.
    queue: Arc<TokenWait>,
}

/// The main thread's side of the hand-off of a window: the ways to its thread of presentation,
/// and the thread, ended with it.
#[derive(Debug)]
pub(crate) struct Handoff<S: Screen> {
    thread: Option<JoinHandle<Option<S>>>,
    /// Disconnected once the body of the thread ended: what its end waits on.
    ended: Receiver<()>,
    /// How long its end is waited for when it is let go without [`Self::finish`].
    end_wait: Duration,
    unpark: Thread,
    /// The way the screen goes to the thread, once, then dropped.
    start: Option<SyncSender<S>>,
    frames: SyncSender<Frame<S::Image>>,
    free: Receiver<S::Image>,
    home: Receiver<S::Lent>,
    back: SyncSender<S::Lent>,
    failure: Receiver<String>,
    shared: Arc<Shared>,
    /// The images handed over.
    posted: u64,
}

impl<S: Screen> Handoff<S> {
    /// Starts the thread of presentation of a window, named `name`, waiting for its screen
    /// ([`Self::start`]); at most `images` images are alive at once, handed over or not; an
    /// update read past its deadline still gets `late_retries` sendings again, the queue busy,
    /// whose token it waits for through `queue`, shared with the other threads of the queue;
    /// `wake` wakes the loop of the main thread; let go, its end is waited for `end_wait` at most.
    /// Off the images: it makes a thread.
    pub(crate) fn spawn(
        name: &str,
        (images, late_retries, end_wait): (usize, u32, Duration),
        queue: Arc<TokenWait>,
        wake: Box<dyn Fn() + Send>,
    ) -> Result<Self, String> {
        let (start, start_end) = sync_channel(1);
        let (frames, frames_end) = sync_channel(images);
        let (free_end, free) = sync_channel(images);
        let (home_end, home) = sync_channel(LENT_PLACES);
        let (back, back_end) = sync_channel(LENT_PLACES);
        let (failure_end, failure) = sync_channel(FAILURE_PLACES);
        let (ends_end, ended) = sync_channel(0);
        let shared = Arc::new(Shared::default());
        let ends = ThreadEnds {
            start: start_end,
            frames: frames_end,
            free: free_end,
            home: home_end,
            back: back_end,
            failure: failure_end,
            shared: Arc::clone(&shared),
            wake,
            late_retries: u64::from(late_retries),
            queue,
        };
        let thread = std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || {
                let _ends = ends_end;
                present_on_its_thread(ends)
            })
            .map_err(|error| format!("the thread of presentation: {error}"))?;
        Ok(Self {
            unpark: thread.thread().clone(),
            thread: Some(thread),
            ended,
            end_wait,
            start: Some(start),
            frames,
            free,
            home,
            back,
            failure,
            shared,
            posted: 0,
        })
    }

    /// The thread of presentation, for the display link to wake it.
    pub(crate) fn thread(&self) -> Thread {
        self.unpark.clone()
    }

    /// Gives the thread its screen, once.
    pub(crate) fn start(&mut self, screen: S) -> Result<(), String> {
        self.start
            .take()
            .ok_or("the thread of presentation has its screen already")?
            .send(screen)
            .map_err(|_| "the thread of presentation ended before its screen".to_owned())
    }

    /// Whether an image handed over has not left the hand-off yet.
    pub(crate) fn waiting(&self) -> bool {
        self.shared.taken.load(Ordering::SeqCst) < self.posted
    }

    /// Whether the window is at rest: no image handed over waits, and the screen gave `updates`
    /// updates in a row, at least, with nothing to present.
    pub(crate) fn at_rest(&self, updates: u64) -> bool {
        !self.waiting() && self.shared.idle_updates.load(Ordering::SeqCst) >= updates
    }

    /// The window leaves its rest, its link started again: the updates with nothing to present are
    /// counted again from none, so that the link is not paused again before an update came.
    pub(crate) fn leave_rest(&self) {
        self.shared.idle_updates.store(0, Ordering::SeqCst);
    }

    /// Asks the thread to wake the loop when it gives an image back, or at the next update of the
    /// screen. The caller reads again what it waits for after this: no wake is lost.
    pub(crate) fn ask_wake(&self) {
        self.shared.wake_main.store(true, Ordering::SeqCst);
    }

    /// An image the thread gave back, presented or replaced, if one came.
    pub(crate) fn given_back(&self) -> Option<S::Image> {
        self.free.try_recv().ok()
    }

    /// Hands `image`, of `extent`, over to the thread, and wakes it. Never waits.
    ///
    /// Cost: one send; one `unpark`. No allocation.
    pub(crate) fn post(&mut self, image: S::Image, extent: LayerExtent) -> Result<(), String> {
        let frame = Frame {
            image,
            extent,
            handed: Instant::now(),
            retries: 0,
        };
        // One place per image alive: never full.
        self.frames.try_send(frame).map_err(|error| match error {
            TrySendError::Full(_) => "more images handed over than the hand-off holds".to_owned(),
            TrySendError::Disconnected(_) => "the thread of presentation ended".to_owned(),
        })?;
        self.posted += 1;
        self.unpark.unpark();
        Ok(())
    }

    /// Says whether the window is hidden, before an image is handed over for it.
    pub(crate) fn set_hidden(&self, hidden: bool) {
        self.shared.hidden.store(hidden, Ordering::Release);
    }

    /// Asks the thread to lend its surface; [`Self::follow`] changes it when it comes.
    pub(crate) fn ask_lend(&self) {
        self.shared.lend.store(true, Ordering::Release);
        self.unpark.unpark();
    }

    /// Follows the thread, never waiting: its failure, if it failed; the surface it lent, changed
    /// by `change`, then sent back.
    ///
    /// Cost: two receives; for a surface lent, `change` and one send. No allocation.
    pub(crate) fn follow(
        &mut self,
        change: impl FnOnce(&mut S::Lent) -> Result<(), String>,
    ) -> Result<(), String> {
        match self.failure.try_recv() {
            Ok(message) => return Err(message),
            Err(TryRecvError::Disconnected) => {
                return Err("the thread of presentation stopped".to_owned());
            }
            Err(TryRecvError::Empty) => {}
        }
        if let Ok(mut lent) = self.home.try_recv() {
            change(&mut lent)?;
            // The surface goes back made at the latest size asked: an ask of a resize made while
            // it was lent is answered, and the thread must not lend it again for nothing. A later
            // resize asks again; resize and follow both run on this thread.
            self.shared.lend.store(false, Ordering::Release);
            self.back
                .try_send(lent)
                .map_err(|_| "the thread of presentation ended".to_owned())?;
            self.unpark.unpark();
        }
        Ok(())
    }

    /// What the thread measured so far.
    pub(crate) fn times(&self) -> PresentTimes {
        let shared = &self.shared;
        let read = |count: &AtomicU64| count.load(Ordering::Relaxed);
        let presented = read(&shared.presented);
        PresentTimes {
            presented,
            replaced: read(&shared.replaced),
            unfit: read(&shared.unfit),
            no_image: read(&shared.no_image),
            longest_no_image_run: read(&shared.longest_no_image_run),
            longest_acquire: Duration::from_nanos(read(&shared.longest_acquire_ns)),
            longest_wait: Duration::from_nanos(read(&shared.longest_wait_ns)),
            mean_wait: Duration::from_nanos(
                read(&shared.waits_ns).checked_div(presented).unwrap_or(0),
            ),
            longest_gap: Duration::from_nanos(read(&shared.longest_gap_ns)),
            busy: BusyCounts {
                retries: read(&shared.busy_retries),
                put_off: read(&shared.busy_put_off),
                longest_run: read(&shared.longest_busy_run),
                let_go: read(&shared.busy_let_go),
            },
        }
    }

    /// Ends the thread and gives its screen back, on this thread; none if it never had one.
    /// Off the images: it waits for the thread to end its turn, until `until` at the latest. Past
    /// it, its graphics card answers no more: no system bounds a submission. The thread is then
    /// left to the end of the program, with its screen and all it holds, which is its own or
    /// counted: nothing it uses is let go under it.
    pub(crate) fn finish(mut self, until: Instant) -> Result<Option<S>, String> {
        self.end(until)
    }

    /// The body of [`Self::finish`], also run by the end of the hand-off.
    fn end(&mut self, until: Instant) -> Result<Option<S>, String> {
        // The thread waiting for its screen sees its way closed.
        self.start = None;
        self.shared.stop.store(true, Ordering::Release);
        self.unpark.unpark();
        let Some(thread) = self.thread.take() else {
            return Ok(None);
        };
        let left = until.saturating_duration_since(Instant::now());
        if self.ended.recv_timeout(left) != Err(RecvTimeoutError::Disconnected) {
            return Err(NOT_ENDED.to_owned());
        }
        thread
            .join()
            .map_err(|_| "the thread of presentation stopped on a panic".to_owned())
    }
}

/// What is said of a thread of presentation that did not end in time.
const NOT_ENDED: &str =
    "the thread of presentation did not end in time: the graphics card is silent";

impl<S: Screen> Drop for Handoff<S> {
    /// The thread never outlives its window: ended, its screen given back here; unless the graphics
    /// card answers no more ([`Self::finish`]).
    fn drop(&mut self) {
        let _ = self.end(Instant::now() + self.end_wait);
    }
}

/// The thread of presentation: takes its screen, joins the threads of its queue, then turns until
/// it is told to stop, parked between two turns; leaves the queue (its turns dropped, a panic
/// included) and gives its screen back. A failure is sent once, the loop woken, and ends it.
fn present_on_its_thread<S: Screen>(ends: ThreadEnds<S>) -> Option<S> {
    let mut screen = ends.start.recv().ok()?;
    let mut turns = Turns::new(ends.queue.join());
    while !ends.shared.stop.load(Ordering::Acquire) {
        if let Err(message) = turns.turn(&mut screen, &ends) {
            let _ = ends.failure.try_send(message);
            (ends.wake)();
            break;
        }
        // Woken by the next update of the link, an image handed over, a surface given back, or
        // the end; a wake without any costs a turn. A turn that waited for the token may have
        // taken a wake meant for another source: every source is read again first. The image of a
        // window hidden, not presented, has no update to wait for: tried again after a bounded wait.
        if std::mem::take(&mut turns.waited) {
            continue;
        }
        match turns.again {
            Some(wait) => std::thread::park_timeout(wait),
            None => std::thread::park(),
        }
    }
    drop(turns);
    // A surface given back after the last turn comes home here: its output image is not lost,
    // and the surface ends with the screen, where its owner ends it, not with the ways.
    while let Ok(lent) = ends.back.try_recv() {
        let _ = screen.take_back(lent);
    }
    Some(screen)
}

/// What the thread keeps from one turn to the next.
#[derive(Debug)]
struct Turns<I> {
    /// The newest image handed over, not presented yet.
    pending: Option<Frame<I>>,
    /// Until when the image of the last update of the screen can be presented, if one is held.
    image: Option<Instant>,
    /// Whether the surface is lent.
    lent: bool,
    /// When the last image was presented.
    last: Option<Instant>,
    /// The thread among those of its queue, as it waits for the token; it leaves them with the
    /// turns.
    joined: Joined,
    /// Whether the turn waited for the token, parked: a wake it took may have been meant for
    /// another source, read again before the thread parks.
    waited: bool,
    /// How long the thread parks at most before it tries again the image of a window hidden, not
    /// presented by this turn: no update comes to try it again. None when none waits.
    again: Option<Duration>,
    /// The times in a row the layer gave no image for a window hidden.
    no_image: u32,
}

impl<I: Send + 'static> Turns<I> {
    /// The thread's state at its start: nothing handed over, no image of an update, the surface
    /// at home; `joined`, the thread among those of its queue.
    fn new(joined: Joined) -> Self {
        Self {
            pending: None,
            image: None,
            lent: false,
            last: None,
            joined,
            waited: false,
            again: None,
            no_image: 0,
        }
    }

    /// One turn: the surface given back, a lend asked, the newest update, the images handed
    /// over, then the newest presented into the image of the update; the loop woken at an update
    /// if it asked it and nothing woke it in the turn.
    ///
    /// Cost: a few receives and atomic operations; for an image presented, [`Screen::show`]. No
    /// allocation.
    fn turn<S: Screen<Image = I>>(
        &mut self,
        screen: &mut S,
        ends: &ThreadEnds<S>,
    ) -> Result<(), String> {
        self.again = None;
        while let Ok(lent) = ends.back.try_recv() {
            if screen.take_back(lent)? {
                // The surface made at a new size let the image of the update go: an image waits for
                // the next update, never asks one it no longer holds.
                self.image = None;
            }
            self.lent = false;
        }
        if ends.shared.lend.swap(false, Ordering::AcqRel)
            && let Some(lent) = screen.lend()
        {
            ends.home
                .try_send(lent)
                .map_err(|_| "the main thread holds a surface lent already".to_owned())?;
            self.lent = true;
            (ends.wake)();
        }
        let updated = screen.updated();
        if updated.is_some() {
            self.image = updated;
        }
        while let Ok(frame) = ends.frames.try_recv() {
            if let Some(before) = self.pending.replace(frame) {
                ends.shared.replaced.fetch_add(1, Ordering::Relaxed);
                give_back(before.image, ends);
            }
        }
        if updated.is_some() && self.pending.is_none() {
            // Nothing to present into the image of this update yet: it is kept for an image
            // handed over before its time, presented at once, without waiting for the next update.
            ends.shared.idle_updates.fetch_add(1, Ordering::SeqCst);
        }
        self.present(screen, ends, updated.is_some())?;
        if updated.is_some() && ends.shared.wake_main.swap(false, Ordering::SeqCst) {
            (ends.wake)();
        }
        Ok(())
    }

    /// The image waiting presented into the image of the update, if both are there and of one
    /// size; one of a size the surface no longer has, none asked of it, let go, the image of the
    /// update kept for the next. The image of an update read in this turn (`fresh`) always takes
    /// the image waiting, the thread woken late or not: the screen shows it at its next update at
    /// worst. One kept from a turn before is let go once its time is past: an image handed over
    /// after it waits for the next update, never shown late. A busy queue ([`Shown::Busy`]) is
    /// never a fault: the thread waits, parked, for the token given back by the thread that holds
    /// it, each wait bounded ([`TokenWait::wait`]), then sends again, nothing made again, until the
    /// time of the image of the update (an update read in this turn gets `late_retries` sendings
    /// at least, read late or not), or until it is told to end or to lend its surface; then it
    /// puts the image off to the next update. An image of a window hidden waits for no update: the
    /// time of the last one past, it is presented in this turn; not presented, it is tried again
    /// after a bounded wait ([`Self::again`]). Each sending again is
    /// counted. An image presented gives the token back to the threads that wait.
    fn present<S: Screen<Image = I>>(
        &mut self,
        screen: &mut S,
        ends: &ThreadEnds<S>,
        fresh: bool,
    ) -> Result<(), String> {
        let Some(frame) = &mut self.pending else {
            return Ok(());
        };
        let Some(extent) = screen.extent() else {
            return Ok(());
        };
        let shared = &ends.shared;
        if frame.extent != extent {
            // A size asked of the surface: the image waits for it; else it is let go.
            if !self.lent && !shared.lend.load(Ordering::Acquire) {
                shared.unfit.fetch_add(1, Ordering::Relaxed);
                if let Some(frame) = self.pending.take() {
                    give_back(frame.image, ends);
                }
            }
            return Ok(());
        }
        let hidden = shared.hidden.load(Ordering::Acquire);
        if !fresh && self.image.is_some_and(|until| Instant::now() >= until) {
            self.image = None;
        }
        let (until, fresh) = match self.image {
            Some(until) => (until, fresh),
            None if hidden => (Instant::now(), true),
            None => return Ok(()),
        };
        // The submissions sent again at this update, the queue busy: counted once, past the
        // sending, and added to those of the image.
        let mut retries = 0;
        // Read before each submission: a wait after its refusal ends once the token was given
        // back since.
        let queue = &*ends.queue;
        let mut seen = queue.word();
        // A submission that failed may have taken and given back the token (a submission accepted,
        // then a fault): the word is raised, so that no thread waits on it until its bound. A
        // fault before any submission gave no token back: no thread is woken to be refused again.
        let given_back = |failure: Failure| {
            if failure.submitted {
                queue.give_back();
            }
            failure.message
        };
        let mut shown = screen.show(&mut frame.image).map_err(given_back)?;
        let give_way =
            || shared.stop.load(Ordering::Acquire) || shared.lend.load(Ordering::Acquire);
        // How the last wait for the token ended: a wait that gave way after its thread was
        // reserved passes the wake on, if the image is put off; one that ended on the token given
        // back or at its bound was followed by a sending, which served any wake it took.
        let mut last_wait = None;
        while shown == Shown::Busy && !give_way() {
            let now = Instant::now();
            // Past the deadline, an update read in this turn sends again while its sendings again,
            // those before the deadline counted, are fewer than `late_retries`, each after a wait
            // of its own, bounded by `editor.present.busy_wait_most_us` or ended by a wake.
            let wait_until = if now < until {
                until
            } else if fresh && retries < ends.late_retries {
                now.checked_add(queue.most()).unwrap_or(now)
            } else {
                break;
            };
            // Parked until the holder gives the token back, never turning in place; the end and a
            // lend wake the thread, and it gives way.
            self.waited = true;
            let waited = queue.wait(self.joined.waiter(), seen, wait_until, give_way);
            last_wait = Some(waited);
            if matches!(waited, Waited::GaveWay { .. }) {
                break;
            }
            seen = queue.word();
            retries += 1;
            shown = screen.send_again(&mut frame.image).map_err(given_back)?;
        }
        self.no_image = match shown {
            Shown::NoImage { .. } if hidden => self.no_image.saturating_add(1),
            _ => 0,
        };
        self.again = (hidden && !matches!(shown, Shown::Presented { .. }))
            .then(|| again_after(queue.most(), self.no_image));
        if retries > 0 {
            frame.retries += retries;
            shared.busy_retries.fetch_add(retries, Ordering::Relaxed);
            shared
                .longest_busy_run
                .fetch_max(frame.retries, Ordering::Relaxed);
        }
        match shown {
            Shown::Presented { acquired_in } => {
                // The token given back: the threads that wait for it are woken.
                queue.give_back();
                self.image = None;
                let now = Instant::now();
                let from = self
                    .last
                    .map_or(frame.handed, |last| last.max(frame.handed));
                let wait = NanoDuration::from_duration(now.saturating_duration_since(from)).0;
                shared.longest_wait_ns.fetch_max(wait, Ordering::Relaxed);
                shared.waits_ns.fetch_add(wait, Ordering::Relaxed);
                if let Some(last) = self.last.replace(now) {
                    let gap = NanoDuration::from_duration(now.saturating_duration_since(last)).0;
                    shared.longest_gap_ns.fetch_max(gap, Ordering::Relaxed);
                }
                shared.longest_acquire_ns.fetch_max(
                    NanoDuration::from_duration(acquired_in).0,
                    Ordering::Relaxed,
                );
                shared.presented.fetch_add(1, Ordering::Relaxed);
                shared.no_image_run.store(0, Ordering::Relaxed);
                // Before the image is said taken: no rest is read between the two.
                shared.idle_updates.store(0, Ordering::SeqCst);
                if let Some(frame) = self.pending.take() {
                    give_back(frame.image, ends);
                }
            }
            Shown::Later => {}
            Shown::NoImage { acquired_in } => {
                self.image = None;
                shared.longest_acquire_ns.fetch_max(
                    NanoDuration::from_duration(acquired_in).0,
                    Ordering::Relaxed,
                );
                shared.no_image.fetch_add(1, Ordering::Relaxed);
                let run = shared.no_image_run.fetch_add(1, Ordering::Relaxed) + 1;
                shared
                    .longest_no_image_run
                    .fetch_max(run, Ordering::Relaxed);
            }
            Shown::Busy => {
                // Its time past (or the thread told to end, or to lend its surface): the image
                // waits for the next update, never shown late, nor into the image of this one.
                // The token not taken: a wake given to this thread as it gave way goes on to the
                // next that waits; after a wait ended on the token given back or at its bound, the
                // sending that followed served the wake, and nothing is passed on.
                if matches!(last_wait, Some(Waited::GaveWay { reserved: true })) {
                    queue.pass_on();
                }
                self.image = None;
                let let_go = screen.put_off();
                shared.busy_put_off.fetch_add(1, Ordering::Relaxed);
                shared
                    .busy_let_go
                    .fetch_add(u64::from(let_go), Ordering::Relaxed);
            }
        }
        Ok(())
    }
}

/// Gives `image` back to the main thread, taken; wakes the loop if it waits for that.
fn give_back<S: Screen>(image: S::Image, ends: &ThreadEnds<S>) {
    // One place per image alive: never full; a main thread gone takes nothing back.
    let _ = ends.free.try_send(image);
    ends.shared.taken.fetch_add(1, Ordering::SeqCst);
    if ends.shared.wake_main.swap(false, Ordering::SeqCst) {
        (ends.wake)();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::test_kit::until;
    use std::sync::atomic::AtomicUsize;
    use std::thread::ThreadId;
    use t3dd_base::test_support::{
        TEST_INNER_WAIT_LIMIT, TEST_WAIT_LIMIT, half_below, until_within,
    };

    /// Fixed (time): how long the screen of a test takes to give an image, as a covered window
    /// whose layer waits for one.
    const SLOW_IMAGE: Duration = Duration::from_millis(1500);

    /// Fixed (count): the images alive at once in a test.
    const IMAGES: usize = 4;

    /// Fixed (count): the presentations a test screen tells, at most, before the test reads them:
    /// their way is made once, so that telling one allocates nothing.
    const SHOWN_PLACES: usize = 64;

    /// Fixed (count): the sendings again an update read past its deadline still gets in a test.
    const LATE_RETRIES: u32 = 4;

    /// Fixed (time): the bound of one wait for the token in a test whose queue is refused with no
    /// holder to give it back: short, the test waits it out at each refusal.
    const WAIT_MOST: Duration = Duration::from_millis(1);

    /// Fixed (time): the time under which a thread that waits for the token was woken, and not
    /// left to sleep to the bound of its wait (`TEST_WAIT_LIMIT`, given to its `TokenWait`): half
    /// of that bound, far above what a wake takes on a loaded machine, and far below the bound,
    /// which a lost wake reaches. A threshold of what the test measures, not a bound of a wait.
    const WOKEN_WITHIN: Duration = half_below(TEST_WAIT_LIMIT);

    /// What a test screen presented: the image handed over, the thread that took the image of the
    /// screen, and the update whose image it was presented into.
    type Presented = (u8, ThreadId, usize);

    /// A queue several test screens submit to: whether one holds it, the submissions it
    /// refused; how many refusals a screen that holds it waits for (one at least), and how long
    /// it holds it after them; how long every screen holds it once it took it.
    #[derive(Debug, Default)]
    struct TestQueue {
        held: AtomicBool,
        refused: AtomicUsize,
        refusals_held: usize,
        hold_after_refusal: Duration,
        hold_each: Duration,
    }

    /// A screen of a test, as the surface of a window behaves: its updates raised by the test, as
    /// the display link would, the image of each to show `display_in` after it, held until it is
    /// taken (one not taken is replaced by the next, counted in `replaced`), let go when the
    /// surface is made at a new size; an image taken into commands that are neither sent nor put
    /// off goes back to the screen, held, and is taken before the image of the next update. What
    /// it presented is sent back to the test. Its submissions are refused as a busy queue refuses
    /// them `busy` times, and, with a `queue` shared by several screens, while another holds it;
    /// one that `holds` keeps it until another was refused. At the first refusal, it may raise the
    /// next update (`update_when_refused`, the link going on meanwhile) or ask its surface lent
    /// (`lend_when_refused`). Put off, the commands thrown away, it lets go the images it holds,
    /// and, if `lets_go_waiting` (as a recreation of the surface does), the image of the newest
    /// update and the updates waiting too.
    struct TestScreen {
        updates: Arc<AtomicUsize>,
        seen: usize,
        extent: LayerExtent,
        lent: bool,
        /// Whether its layer gives an image without an update, as the real one does.
        gives_without_update: bool,
        slow: bool,
        /// The images it does not present before it presents one, and what it says of each.
        not_yet: Option<(u32, Shown)>,
        /// Whether its next image ends its thread on a panic.
        panics: bool,
        /// Whether its submissions fail, a fault of the bridge.
        fails: bool,
        /// Whether it fails before any submission, its device gone.
        fails_before: bool,
        display_in: Duration,
        /// The image of the newest update, not taken; one taken and given back, held; one in
        /// commands the queue refused, kept.
        link: Option<usize>,
        held: Option<usize>,
        kept: Option<usize>,
        replaced: u64,
        /// The commands made: one for each image of the screen taken.
        made: u32,
        acquired_in: Duration,
        shown: SyncSender<Presented>,
        busy: u32,
        queue: Option<Arc<TestQueue>>,
        holds: bool,
        update_when_refused: bool,
        lend_when_refused: Option<Arc<Shared>>,
        lets_go_waiting: bool,
        /// Its next image says it began, then waits to be released, as a submission to a graphics
        /// card that answers no more.
        silent: Option<(SyncSender<()>, Receiver<()>)>,
    }

    impl TestScreen {
        /// A screen of `extent`, lent if `lent`, its updates counted in `updates`, telling what it
        /// presents to `shown`.
        fn new(
            updates: &Arc<AtomicUsize>,
            (extent, lent): (LayerExtent, bool),
            shown: SyncSender<Presented>,
        ) -> Self {
            Self {
                updates: Arc::clone(updates),
                seen: 0,
                extent,
                lent,
                gives_without_update: false,
                slow: false,
                not_yet: None,
                panics: false,
                fails: false,
                fails_before: false,
                display_in: TEST_WAIT_LIMIT,
                link: None,
                held: None,
                kept: None,
                replaced: 0,
                made: 0,
                acquired_in: Duration::ZERO,
                shown,
                busy: 0,
                queue: None,
                holds: false,
                update_when_refused: false,
                lend_when_refused: None,
                lets_go_waiting: false,
                silent: None,
            }
        }

        /// A submission refused: the commands of the image of update `taken` kept; the next
        /// update raised, or the surface asked lent, if the test asked it.
        fn refused(&mut self, taken: usize) -> Shown {
            self.kept = Some(taken);
            if std::mem::take(&mut self.update_when_refused) {
                self.updates.fetch_add(1, Ordering::Release);
            }
            if let Some(shared) = self.lend_when_refused.take() {
                shared.lend.store(true, Ordering::Release);
            }
            Shown::Busy
        }

        /// Submits the commands that present `image` into the image of update `taken`.
        fn submit(&mut self, image: u8, taken: usize) -> Shown {
            if self.busy > 0 {
                self.busy -= 1;
                return self.refused(taken);
            }
            if let Some(queue) = &self.queue {
                if queue
                    .held
                    .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                    .is_err()
                {
                    queue.refused.fetch_add(1, Ordering::SeqCst);
                    return self.refused(taken);
                }
                if self.holds {
                    let refused = queue.refused.load(Ordering::SeqCst);
                    // Half the bound of the wait of the test around it: a refusal never come lets
                    // the queue go first, and the message read is the test's own.
                    let _refused = until_within(TEST_INNER_WAIT_LIMIT, Duration::ZERO, &mut || {
                        queue.refused.load(Ordering::SeqCst) - refused >= queue.refusals_held.max(1)
                    });
                    std::thread::sleep(queue.hold_after_refusal);
                }
                std::thread::sleep(queue.hold_each);
                queue.held.store(false, Ordering::Release);
            }
            let _ = self
                .shown
                .try_send((image, std::thread::current().id(), taken));
            Shown::Presented {
                acquired_in: self.acquired_in,
            }
        }
    }

    impl Screen for TestScreen {
        type Image = u8;
        type Lent = LayerExtent;

        fn updated(&mut self) -> Option<Instant> {
            let updates = self.updates.load(Ordering::Acquire);
            let came = updates > self.seen;
            self.seen = updates;
            if came && self.link.replace(updates).is_some() {
                self.replaced += 1;
            }
            came.then(|| Instant::now() + self.display_in)
        }

        fn extent(&self) -> Option<LayerExtent> {
            (!self.lent).then_some(self.extent)
        }

        fn show(&mut self, image: &mut u8) -> Result<Shown, Failure> {
            let began = Instant::now();
            // Commands neither sent nor put off are thrown away: their image back, held.
            if let Some(kept) = self.kept.take() {
                self.held = Some(kept);
            }
            if let Some((left, said)) = &mut self.not_yet
                && *left > 0
            {
                *left -= 1;
                return Ok(*said);
            }
            let of_the_layer = self.gives_without_update.then_some(self.seen);
            let taken = self.held.take().or_else(|| self.link.take());
            let Some(taken) = taken.or(of_the_layer) else {
                return Ok(Shown::NoImage {
                    acquired_in: began.elapsed(),
                });
            };
            if self.slow {
                std::thread::sleep(SLOW_IMAGE);
            }
            if let Some((began, released)) = self.silent.take() {
                let _ = began.send(());
                let _ = released.recv();
            }
            assert!(
                !self.panics,
                "the screen of the test ends its thread on a panic"
            );
            if self.fails_before {
                return Err(Failure::before_sending(
                    "the device of the test is gone".to_owned(),
                ));
            }
            if self.fails {
                return Err(Failure::in_sending(
                    "the submission of the test fails".to_owned(),
                ));
            }
            self.acquired_in = began.elapsed();
            self.made += 1;
            Ok(self.submit(*image, taken))
        }

        fn send_again(&mut self, image: &mut u8) -> Result<Shown, Failure> {
            let taken = self
                .kept
                .take()
                .ok_or_else(|| Failure::before_sending("nothing kept to send again".to_owned()))?;
            Ok(self.submit(*image, taken))
        }

        fn put_off(&mut self) -> u32 {
            // The commands thrown away: their image back, held; then let go.
            if let Some(kept) = self.kept.take() {
                self.held = Some(kept);
            }
            let let_go = u32::from(self.held.take().is_some());
            if self.lets_go_waiting {
                self.link = None;
                self.seen = self.updates.load(Ordering::Acquire);
            }
            let_go
        }

        fn lend(&mut self) -> Option<LayerExtent> {
            (!self.lent).then(|| {
                self.lent = true;
                self.extent
            })
        }

        fn take_back(&mut self, lent: LayerExtent) -> Result<bool, String> {
            let made = lent != self.extent;
            self.lent = false;
            self.extent = lent;
            if made {
                (self.link, self.held, self.kept) = (None, None, None);
            }
            Ok(made)
        }
    }

    const SMALL: LayerExtent = LayerExtent {
        width: 2,
        height: 1,
    };

    const LARGE: LayerExtent = LayerExtent {
        width: 4,
        height: 1,
    };

    /// What a test holds: the hand-off, the count of updates it raises, what the screen presented,
    /// and the count of the wakes of the loop.
    struct Bench {
        handoff: Handoff<TestScreen>,
        updates: Arc<AtomicUsize>,
        seen: Receiver<Presented>,
        woken: Arc<AtomicUsize>,
    }

    impl Bench {
        /// A hand-off to a test screen of `extent`, slow to give an image if `slow`.
        fn new(extent: LayerExtent, slow: bool) -> Self {
            Self::made(extent, Arc::new(TokenWait::new(WAIT_MOST)), |screen| {
                screen.slow = slow;
            })
        }

        /// A hand-off to a test screen of `extent`, submitting to a `queue` shared with other
        /// screens, which it holds until another was refused if `holds`, and waiting for its
        /// token through `wait`, shared with them.
        fn sharing(
            extent: LayerExtent,
            (queue, holds): (Arc<TestQueue>, bool),
            wait: &Arc<TokenWait>,
        ) -> Self {
            Self::made(extent, Arc::clone(wait), |screen| {
                screen.queue = Some(queue);
                screen.holds = holds;
            })
        }

        /// A hand-off to a test screen of `extent`, set by `set`, waiting for the token of its
        /// queue through `wait`.
        fn made(
            extent: LayerExtent,
            wait: Arc<TokenWait>,
            set: impl FnOnce(&mut TestScreen),
        ) -> Self {
            let updates = Arc::new(AtomicUsize::new(0));
            let woken = Arc::new(AtomicUsize::new(0));
            let (shown, seen) = sync_channel(SHOWN_PLACES);
            let wakes = Arc::clone(&woken);
            let wake = Box::new(move || {
                wakes.fetch_add(1, Ordering::SeqCst);
            });
            let Ok(mut handoff) = Handoff::spawn(
                "test-presentation",
                (IMAGES, LATE_RETRIES, TEST_WAIT_LIMIT),
                wait,
                wake,
            ) else {
                panic!("no thread of presentation");
            };
            let mut screen = TestScreen::new(&updates, (extent, false), shown);
            set(&mut screen);
            assert_eq!(handoff.start(screen), Ok(()), "started");
            Self {
                handoff,
                updates,
                seen,
                woken,
            }
        }

        /// An update of the screen, as the display link gives it: counted, the thread unparked.
        fn update(&self) {
            self.updates.fetch_add(1, Ordering::Release);
            self.handoff.thread().unpark();
        }

        /// The next image presented, and the thread that took the image of the screen for it.
        fn presented(&self) -> Presented {
            let Ok(presented) = self.seen.recv_timeout(TEST_WAIT_LIMIT) else {
                panic!("nothing presented");
            };
            presented
        }

        /// The wakes of the loop so far.
        fn wakes(&self) -> usize {
            self.woken.load(Ordering::SeqCst)
        }
    }

    /// The fault this hand-off removes: the image of the screen taken on the main thread, whose
    /// wait (up to a second when the window is covered) stopped the loop. The image is handed over
    /// at once, never waiting for the screen; the image of the screen is taken on the thread of
    /// presentation, never on the thread that hands images over.
    #[test]
    fn the_thread_that_hands_an_image_over_never_takes_an_image_of_the_screen() {
        let mut bench = Bench::new(SMALL, true);
        bench.update();
        let began = Instant::now();
        assert_eq!(bench.handoff.post(1, SMALL), Ok(()));
        let handed_in = began.elapsed();
        assert!(
            handed_in < SLOW_IMAGE,
            "handed over in {handed_in:?}: it waited for the screen"
        );
        let (image, taker, _) = bench.presented();
        assert_eq!(image, 1);
        assert_ne!(
            taker,
            std::thread::current().id(),
            "the image of the screen was taken on the thread that hands images over"
        );
        assert!(until(|| !bench.handoff.waiting()), "taken");
        assert!(
            until(|| bench.handoff.given_back() == Some(1)),
            "given back"
        );
        let times = bench.handoff.times();
        assert_eq!(times.presented, 1);
        assert!(times.longest_acquire >= SLOW_IMAGE, "{times:?}");
        assert!(
            matches!(
                bench.handoff.finish(Instant::now() + TEST_WAIT_LIMIT),
                Ok(Some(_))
            ),
            "its screen back"
        );
    }

    /// Images handed over while none can be presented: the newest replaces the one that waits,
    /// which is given back; the next update presents the newest only.
    #[test]
    fn the_newest_image_handed_over_replaces_the_one_that_waits() {
        let mut bench = Bench::new(SMALL, false);
        assert_eq!(bench.handoff.post(1, SMALL), Ok(()));
        assert_eq!(bench.handoff.post(2, SMALL), Ok(()));
        assert!(until(|| bench.handoff.times().replaced == 1), "replaced");
        assert!(
            until(|| bench.handoff.given_back() == Some(1)),
            "given back"
        );
        assert!(bench.handoff.waiting(), "the newest waits for the screen");
        bench.update();
        assert_eq!(bench.presented().0, 2, "the newest");
        assert!(until(|| !bench.handoff.waiting()), "taken");
        assert_eq!(bench.handoff.times().presented, 1);
    }

    /// An image drawn for a window hidden, which no update of the screen reaches, is presented before
    /// the window shows; in sight again, the next waits for its update. Fault to see failing: the
    /// window hidden not read (it shows its old image first).
    #[test]
    fn the_image_of_a_window_hidden_waits_for_no_update() {
        let mut bench = Bench::made(SMALL, Arc::new(TokenWait::new(WAIT_MOST)), |screen| {
            screen.gives_without_update = true;
        });
        bench.handoff.set_hidden(true);
        assert_eq!(bench.handoff.post(1, SMALL), Ok(()));
        assert_eq!(bench.presented().0, 1, "without an update");
        assert!(until(|| !bench.handoff.waiting()), "taken");
        bench.handoff.set_hidden(false);
        assert_eq!(bench.handoff.post(2, SMALL), Ok(()));
        assert_eq!(bench.handoff.post(3, SMALL), Ok(()));
        assert!(until(|| bench.handoff.times().replaced == 1), "it waits");
        bench.update();
        assert_eq!(bench.presented().0, 3, "at the update");
    }

    /// The image of a window hidden is tried again until it is presented, with no update and no
    /// other wake: its layer gives no image, the GPU still reads what it goes through, or the queue
    /// is busy for longer than its sendings again. Fault to see failing, by the first two: the
    /// thread parks without a bound (the image never comes); a busy queue never lets it park.
    #[test]
    fn the_image_of_a_window_hidden_put_off_is_tried_again() {
        let none = Shown::NoImage {
            acquired_in: Duration::ZERO,
        };
        // More refusals than the wakes the start and the hand-over may leave the thread.
        for (not_yet, busy) in [
            (Some((8, none)), 0),
            (Some((8, Shown::Later)), 0),
            (None, 3 * (LATE_RETRIES + 1)),
        ] {
            let mut bench = Bench::made(SMALL, Arc::new(TokenWait::new(WAIT_MOST)), |screen| {
                screen.gives_without_update = true;
                screen.not_yet = not_yet;
                screen.busy = busy;
            });
            bench.handoff.set_hidden(true);
            assert_eq!(bench.handoff.post(1, SMALL), Ok(()));
            assert_eq!(bench.presented().0, 1, "tried again without an update");
            let put_off = bench.handoff.times().busy.put_off;
            assert_eq!(put_off >= 1, busy > 0, "put off by a busy queue alone");
        }
    }

    /// A layer that gives no image to a window hidden is tried again after longer and longer waits,
    /// bounded, and after the shortest again once it gave one. Fault to see failing: the same wait
    /// each time (the thread wakes for ever at the shortest).
    #[test]
    fn a_layer_that_gives_no_image_to_a_window_hidden_is_tried_less_and_less() {
        let (ends, ways, mut screen, mut turns) = turned();
        screen.gives_without_update = true;
        let none = Shown::NoImage {
            acquired_in: Duration::ZERO,
        };
        ends.shared.hidden.store(true, Ordering::Release);
        for _ in 0..2 {
            screen.not_yet = Some((9, none));
            ways.hand(1, SMALL);
            for times in [1, 2, 4, 8, 16, 32, 64, 64, 64] {
                assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
                assert_eq!(turns.again, Some(WAIT_MOST * times));
            }
            assert_eq!(turned_image(&mut turns, &mut screen, &ends, &ways), Ok(1));
            assert_eq!(turns.again, None, "presented: nothing to try again");
        }
    }

    /// An image handed over for a window hidden after the time of its last update is presented in
    /// that very turn. Fault to see failing: the turn lets the update go and waits for the next try.
    #[test]
    fn the_image_of_a_window_hidden_after_its_last_update_is_presented_in_the_turn() {
        let (ends, ways, mut screen, mut turns) = turned();
        screen.display_in = Duration::ZERO;
        ways.update();
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        ends.shared.hidden.store(true, Ordering::Release);
        ways.hand(7, SMALL);
        assert_eq!(turned_image(&mut turns, &mut screen, &ends, &ways), Ok(7));
    }

    /// A loop that waits for its image to be taken is woken once it is, never left asleep; one
    /// that waits for the GPU, at the next update.
    #[test]
    fn the_loop_waiting_is_woken_when_its_image_is_taken_or_at_the_next_update() {
        let mut bench = Bench::new(SMALL, false);
        assert_eq!(bench.handoff.post(3, SMALL), Ok(()));
        bench.handoff.ask_wake();
        let before = bench.wakes();
        bench.update();
        bench.presented();
        assert!(until(|| bench.wakes() > before), "woken when taken");
        let before = bench.wakes();
        bench.handoff.ask_wake();
        bench.update();
        assert!(until(|| bench.wakes() > before), "woken at the update");
    }

    /// The surface lent for a new size: an image of that size handed over meanwhile waits for it,
    /// presented once the surface comes back; nothing waits on the main thread.
    #[test]
    fn an_image_of_a_new_size_waits_for_its_surface_lent_and_given_back() {
        let mut bench = Bench::new(SMALL, false);
        bench.handoff.ask_lend();
        assert_eq!(bench.handoff.post(4, LARGE), Ok(()));
        bench.update();
        assert!(until(|| bench.wakes() > 0), "woken for the lend");
        // Read before the surface goes back: after, the thread may present at once.
        assert!(
            bench.seen.try_recv().is_err(),
            "nothing presented while lent"
        );
        let mut changed = false;
        assert!(until(|| {
            bench
                .handoff
                .follow(|lent| {
                    *lent = LARGE;
                    changed = true;
                    Ok(())
                })
                .is_ok()
                && changed
        }));
        bench.update();
        assert_eq!(bench.presented().0, 4);
        assert_eq!(bench.handoff.times().unfit, 0);
    }

    /// Updates of the screen with nothing to present say the window rests; an image handed over
    /// ends the rest, and its presentation starts the count again: one update after it is one, not
    /// three. Fault seen failing: the count not started again.
    #[test]
    fn updates_with_nothing_to_present_say_the_window_rests() {
        let mut bench = Bench::new(SMALL, false);
        assert!(!bench.handoff.at_rest(1), "no update yet");
        bench.update();
        assert!(
            until(|| bench.handoff.at_rest(1)),
            "one update with nothing"
        );
        bench.update();
        assert!(until(|| bench.handoff.at_rest(2)), "two");
        assert_eq!(bench.handoff.post(6, SMALL), Ok(()));
        assert!(!bench.handoff.at_rest(1), "an image waits");
        // Presented into the image of the second update, which the thread kept: no update is raised
        // for it, that the thread could count, with nothing to present, before the next look
        // (request 311).
        assert_eq!(bench.presented().0, 6);
        assert!(until(|| !bench.handoff.waiting()), "taken");
        assert!(
            !bench.handoff.at_rest(1),
            "counted again from the presentation"
        );
        bench.update();
        assert!(until(|| bench.handoff.at_rest(1)), "one update since");
        assert!(!bench.handoff.at_rest(2), "those before not counted");
    }

    /// An image of a size the surface no longer has, none asked of it, is let go and given back.
    #[test]
    fn an_image_of_a_size_the_surface_has_not_is_let_go() {
        let mut bench = Bench::new(SMALL, false);
        assert_eq!(bench.handoff.post(5, LARGE), Ok(()));
        assert!(until(|| bench.handoff.times().unfit == 1), "let go");
        assert!(
            until(|| bench.handoff.given_back() == Some(5)),
            "given back"
        );
        assert!(!bench.handoff.waiting());
    }

    /// A window that leaves its rest, its link started again, counts its updates with nothing to
    /// present again from none: its link is not paused again before an update came.
    #[test]
    fn a_window_that_leaves_its_rest_counts_its_updates_again() {
        let bench = Bench::new(SMALL, false);
        bench.update();
        assert!(
            until(|| bench.handoff.at_rest(1)),
            "one update with nothing"
        );
        bench.update();
        assert!(until(|| bench.handoff.at_rest(2)), "at rest");
        bench.handoff.leave_rest();
        assert!(!bench.handoff.at_rest(1), "counted again from none");
        bench.update();
        assert!(until(|| bench.handoff.at_rest(1)), "an update with nothing");
    }

    /// The main thread's ends of the ways of a thread of presentation turned by the test itself,
    /// on its own thread, and what the screen presented. Every end is held for as long as the
    /// test: a way whose end is gone would fail the turn that sends into it.
    struct Ways {
        start: SyncSender<TestScreen>,
        frames: SyncSender<Frame<u8>>,
        free: Receiver<u8>,
        home: Receiver<LayerExtent>,
        back: SyncSender<LayerExtent>,
        _failure: Receiver<String>,
        seen: Receiver<Presented>,
        updates: Arc<AtomicUsize>,
    }

    /// The ways of a thread of presentation that the test turns itself, its screen of `extent`
    /// sent, lent if `lent`; the ends of the thread, and those of the main thread. The wake of the
    /// loop counts in `woken`, allocating nothing.
    fn ways(
        extent: LayerExtent,
        lent: bool,
        woken: &Arc<AtomicUsize>,
    ) -> (ThreadEnds<TestScreen>, Ways) {
        let (start, start_end) = sync_channel(1);
        let (frames, frames_end) = sync_channel(IMAGES);
        let (free_end, free) = sync_channel(IMAGES);
        let (home_end, home) = sync_channel(LENT_PLACES);
        let (back, back_end) = sync_channel(LENT_PLACES);
        let (failure_end, failure) = sync_channel(FAILURE_PLACES);
        let (shown, seen) = sync_channel(SHOWN_PLACES);
        let updates = Arc::new(AtomicUsize::new(0));
        let screen = TestScreen::new(&updates, (extent, lent), shown);
        assert!(start.try_send(screen).is_ok(), "the screen sent");
        let wakes = Arc::clone(woken);
        let ends = ThreadEnds {
            start: start_end,
            frames: frames_end,
            free: free_end,
            home: home_end,
            back: back_end,
            failure: failure_end,
            shared: Arc::new(Shared::default()),
            wake: Box::new(move || {
                wakes.fetch_add(1, Ordering::SeqCst);
            }),
            late_retries: u64::from(LATE_RETRIES),
            queue: Arc::new(TokenWait::new(WAIT_MOST)),
        };
        let ways = Ways {
            start,
            frames,
            free,
            home,
            back,
            _failure: failure,
            seen,
            updates,
        };
        (ends, ways)
    }

    impl Ways {
        /// An image of `extent` handed over, as `post` sends it.
        fn hand(&self, image: u8, extent: LayerExtent) {
            let frame = Frame {
                image,
                extent,
                handed: Instant::now(),
                retries: 0,
            };
            assert!(self.frames.try_send(frame).is_ok(), "handed over");
        }

        /// An update of the screen, as the display link gives it.
        fn update(&self) {
            self.updates.fetch_add(1, Ordering::Release);
        }
    }

    /// A thread turned by the test, its ways, and its screen, taken from its way; the wakes of
    /// its loop are counted aside, read by no test of a turn.
    fn turned() -> (ThreadEnds<TestScreen>, Ways, TestScreen, Turns<u8>) {
        let (ends, ways) = ways(SMALL, false, &Arc::new(AtomicUsize::new(0)));
        let Ok(screen) = ends.start.try_recv() else {
            panic!("no screen");
        };
        let turns = Turns::new(ends.queue.join());
        (ends, ways, screen, turns)
    }

    /// A thread turned by the test, turned once on an update with no image handed over: never a
    /// fault.
    fn turned_on_an_update() -> (ThreadEnds<TestScreen>, Ways, TestScreen, Turns<u8>) {
        let (ends, ways, mut screen, mut turns) = turned();
        ways.update();
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        (ends, ways, screen, turns)
    }

    /// One turn of the thread, never a fault, and the image it presented, if any.
    fn turned_image(
        turns: &mut Turns<u8>,
        screen: &mut TestScreen,
        ends: &ThreadEnds<TestScreen>,
        ways: &Ways,
    ) -> Result<u8, TryRecvError> {
        assert_eq!(turns.turn(screen, ends), Ok(()), "no fault");
        ways.seen.try_recv().map(|(image, ..)| image)
    }

    /// The fault: the image of an update with nothing to present was let go at once, and an image
    /// handed over a moment later waited a whole period for the next update. Now it is presented
    /// into the image of the update, whose time is not past.
    #[test]
    fn an_image_handed_over_after_an_update_with_nothing_is_presented_without_waiting() {
        let (ends, ways, mut screen, mut turns) = turned_on_an_update();
        std::thread::sleep(Duration::from_millis(2));
        ways.hand(7, SMALL);
        assert_eq!(
            turned_image(&mut turns, &mut screen, &ends, &ways),
            Ok(7),
            "it waited for the next update"
        );
    }

    /// The image of an update whose time is past is let go: an image handed over after it waits
    /// for the next update, never presented into an image that would show late.
    #[test]
    fn an_image_handed_over_after_the_time_of_an_update_waits_for_the_next_update() {
        let (ends, ways, mut screen, mut turns) = turned();
        screen.display_in = Duration::ZERO;
        ways.update();
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        ways.hand(7, SMALL);
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        assert!(
            ways.seen.try_recv().is_err(),
            "presented into the image of an update past"
        );
        screen.display_in = TEST_WAIT_LIMIT;
        ways.update();
        assert_eq!(turned_image(&mut turns, &mut screen, &ends, &ways), Ok(7));
    }

    /// The fault: the thread woken late, past the time of the update it reads, let go the image
    /// of the update and the image waiting waited for the next, every update under load: the
    /// window froze. An image waiting when the update is read is always presented into it.
    #[test]
    fn a_late_wake_loses_no_image_waiting() {
        let (ends, ways, mut screen, mut turns) = turned();
        screen.display_in = Duration::ZERO;
        ways.hand(7, SMALL);
        ways.update();
        assert_eq!(
            turned_image(&mut turns, &mut screen, &ends, &ways),
            Ok(7),
            "the image waiting was let go with the update read late"
        );
    }

    /// The fault: an image of a size the surface no longer has, let go, let the image of the
    /// update go with it, and the next image, of the right size, waited a whole period for the
    /// next update. The image of the update is kept, its time not past: the next image is
    /// presented into it.
    #[test]
    fn an_image_let_go_for_its_size_keeps_the_image_of_the_update() {
        let (ends, ways, mut screen, mut turns) = turned_on_an_update();
        ways.hand(5, LARGE);
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        assert_eq!(ends.shared.unfit.load(Ordering::Relaxed), 1, "let go");
        assert_eq!(ways.free.try_recv(), Ok(5), "given back");
        ways.hand(6, SMALL);
        assert_eq!(
            turned_image(&mut turns, &mut screen, &ends, &ways),
            Ok(6),
            "it waited for the next update"
        );
    }

    /// The fault: a surface lent for a new size came back without the image of the update, let
    /// go with its images of the size before, and the thread asked it all the same: an update that
    /// gave no image, counted. The image waits for the next update.
    #[test]
    fn a_surface_made_at_a_new_size_asks_no_image_it_let_go() {
        let (ends, ways, mut screen, mut turns) = turned_on_an_update();
        ends.shared.lend.store(true, Ordering::Release);
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        assert_eq!(ways.home.try_recv(), Ok(SMALL), "lent");
        assert!(ways.back.try_send(LARGE).is_ok(), "given back");
        ways.hand(8, LARGE);
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        assert!(ways.seen.try_recv().is_err(), "no image to present into");
        ways.update();
        assert_eq!(turned_image(&mut turns, &mut screen, &ends, &ways), Ok(8));
        assert_eq!(ends.shared.no_image.load(Ordering::Relaxed), 0);
    }

    /// The fault: a surface given back after the last turn of the thread stayed in its way, its
    /// output image lost and the surface ended there. The thread takes it home before it ends.
    #[test]
    fn a_surface_given_back_after_the_last_turn_comes_home() {
        let woken = Arc::new(AtomicUsize::new(0));
        let (ends, ways) = ways(SMALL, true, &woken);
        assert!(ways.back.try_send(LARGE).is_ok(), "given back");
        ends.shared.stop.store(true, Ordering::Release);
        let Some(screen) = present_on_its_thread(ends) else {
            panic!("no screen back");
        };
        assert!(!screen.lent, "taken back");
        assert_eq!(screen.extent, LARGE);
        drop(ways.start);
    }

    /// The fault: the queue busy at the submission of an image (another window submitting at the
    /// same moment) was a fault that ended the thread of presentation; then each sending again
    /// made the commands again. The same commands are sent again until the time of the image of
    /// the update, made once: the image is presented at this update, into its image, each sending
    /// again counted.
    #[test]
    fn a_busy_queue_is_tried_again_until_the_deadline() {
        let (ends, ways, mut screen, mut turns) = turned();
        screen.busy = 3;
        ways.hand(7, SMALL);
        ways.update();
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()), "no fault");
        assert_eq!(
            ways.seen
                .try_recv()
                .map(|(image, _, update)| (image, update)),
            Ok((7, 1))
        );
        assert_eq!(ways.free.try_recv(), Ok(7), "given back");
        assert_eq!(screen.made, 1, "the commands made again");
        let shared = &ends.shared;
        assert_eq!(shared.busy_retries.load(Ordering::Relaxed), 3);
        assert_eq!(shared.longest_busy_run.load(Ordering::Relaxed), 3);
        assert_eq!(shared.busy_put_off.load(Ordering::Relaxed), 0);
        assert_eq!(shared.presented.load(Ordering::Relaxed), 1);
    }

    /// The queue busy until past the time of the image of the update: never a fault, the image
    /// put off, counted, and presented at the next update; its longest run of sendings again
    /// counts those of both updates.
    #[test]
    fn a_queue_busy_past_the_deadline_waits_for_the_next_update() {
        let (ends, ways, mut screen, mut turns) = turned();
        screen.busy = u32::MAX;
        screen.display_in = Duration::from_millis(5);
        ways.hand(7, SMALL);
        ways.update();
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()), "no fault");
        assert!(ways.seen.try_recv().is_err(), "presented while busy");
        assert_eq!(ends.shared.busy_put_off.load(Ordering::Relaxed), 1);
        assert!(ends.shared.busy_retries.load(Ordering::Relaxed) >= u64::from(LATE_RETRIES));
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()), "no update");
        assert!(ways.seen.try_recv().is_err(), "presented late");
        let first = ends.shared.busy_retries.load(Ordering::Relaxed);
        screen.busy = 2;
        ways.update();
        assert_eq!(turned_image(&mut turns, &mut screen, &ends, &ways), Ok(7));
        assert_eq!(ends.shared.presented.load(Ordering::Relaxed), 1);
        assert_eq!(
            ends.shared.longest_busy_run.load(Ordering::Relaxed),
            first + 2,
            "the sendings again of the image, over both updates"
        );
    }

    /// The fault: an image put off, the queue busy past its time, left the image of its update
    /// held by the screen; the next update presented into that image, of a time past, and the
    /// image of its own update, never taken, was replaced by the one after, counted. Then the
    /// image put off was let go with every update waiting (a recreation of the surface): the next
    /// update, come while the queue was busy, was thrown away uncounted, and the image waited a
    /// period more. Only the images held are let go: the update that came meanwhile presents the
    /// image into its own image.
    #[test]
    fn an_image_put_off_is_presented_into_the_image_of_the_next_update() {
        let (ends, ways, mut screen, mut turns) = turned();
        screen.busy = u32::MAX;
        screen.display_in = Duration::from_millis(5);
        screen.update_when_refused = true;
        ways.hand(7, SMALL);
        ways.update();
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()), "no fault");
        assert_eq!(ends.shared.busy_put_off.load(Ordering::Relaxed), 1);
        assert_eq!(ends.shared.busy_let_go.load(Ordering::Relaxed), 1);
        screen.busy = 0;
        screen.display_in = TEST_WAIT_LIMIT;
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        assert_eq!(
            ways.seen
                .try_recv()
                .map(|(image, _, update)| (image, update)),
            Ok((7, 2)),
            "presented into the image of the update come while the queue was busy"
        );
        ways.update();
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        assert_eq!(screen.replaced, 0, "the image of an update never taken");
    }

    /// A busy queue never holds a thread asked to lend its surface: the image is put off at once,
    /// its time not past, and the surface lent at the next turn.
    #[test]
    fn a_busy_queue_gives_way_to_a_lend_of_the_surface() {
        let (ends, ways, mut screen, mut turns) = busy_gives_way(|ends, screen| {
            screen.lend_when_refused = Some(Arc::clone(&ends.shared));
        });
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        assert_eq!(ways.home.try_recv(), Ok(SMALL), "lent");
    }

    /// The fault: an update read past its deadline (the thread woken late, the machine under
    /// load) put its image off at the first refusal of a busy queue, though the screen shows it at
    /// its next update at worst. It still gets a few sendings again.
    #[test]
    fn a_fresh_update_read_late_still_sends_again() {
        let (ends, ways, mut screen, mut turns) = turned();
        screen.busy = 1;
        screen.display_in = Duration::ZERO;
        ways.hand(7, SMALL);
        ways.update();
        assert_eq!(turned_image(&mut turns, &mut screen, &ends, &ways), Ok(7));
        assert_eq!(ends.shared.busy_put_off.load(Ordering::Relaxed), 0);
        assert_eq!(ends.shared.busy_retries.load(Ordering::Relaxed), 1);
    }

    /// A busy queue never holds a thread told to end: the image is put off at once, its time not
    /// past.
    #[test]
    fn a_busy_queue_gives_way_to_the_end_of_the_thread() {
        let _ = busy_gives_way(|ends, _| {
            ends.shared.stop.store(true, Ordering::Release);
        });
    }

    /// A thread turned by the test whose queue stays busy, an image handed over and an update
    /// given, after `give_way` asked it to give way: its turn puts the image off at once, never a
    /// fault, its time not past. The thread, its ways, its screen and its turns.
    fn busy_gives_way(
        give_way: fn(&ThreadEnds<TestScreen>, &mut TestScreen),
    ) -> (ThreadEnds<TestScreen>, Ways, TestScreen, Turns<u8>) {
        let (ends, ways, mut screen, mut turns) = turned();
        screen.busy = u32::MAX;
        give_way(&ends, &mut screen);
        ways.hand(7, SMALL);
        ways.update();
        let began = Instant::now();
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()), "no fault");
        assert!(
            began.elapsed() < TEST_WAIT_LIMIT,
            "held until the time of the image"
        );
        assert!(ways.seen.try_recv().is_err());
        assert_eq!(ends.shared.busy_put_off.load(Ordering::Relaxed), 1);
        (ends, ways, screen, turns)
    }

    /// Two windows presenting through one queue at the same update, as when the screen wakes: the
    /// first holds the queue until the second was refused, every round. No thread ends, every
    /// image handed over is presented in its round, and each refusal is sent again.
    #[test]
    fn two_windows_sending_at_once_never_end_a_thread() {
        /// Fixed (count): the rounds of the test.
        const ROUNDS: u8 = 10;
        let queue = Arc::new(TestQueue::default());
        let wait = Arc::new(TokenWait::new(WAIT_MOST));
        let (mut first, mut others) = sharing_windows(&queue, &wait, 1);
        run_rounds((&mut first, &mut others), &queue, ROUNDS, true);
        let (first, second) = (first.handoff.times(), others[0].handoff.times());
        assert_eq!((first.presented, second.presented), (10, 10));
        assert_eq!(first.busy.retries, 0, "{first:?}");
        assert!(second.busy.retries >= u64::from(ROUNDS), "{second:?}");
        assert_eq!((first.busy.put_off, second.busy.put_off), (0, 0));
    }

    /// The fault: a thread refused by a busy queue yielded its turn and sent again in a loop until
    /// the token came back, up to hundreds of sendings for one image, a core burnt meanwhile. It
    /// waits, parked, and the window that holds the token wakes it as it gives it back: one
    /// sending again per token given back, however long it is held.
    #[test]
    fn a_busy_queue_is_waited_for_never_turned_in_place() {
        /// Fixed (count): the rounds of the test.
        const ROUNDS: u8 = 5;
        /// Fixed (time): how long the first window holds the token after the second was refused:
        /// a thousand turns yielded and more.
        const HELD: Duration = Duration::from_millis(30);
        let queue = Arc::new(TestQueue {
            hold_after_refusal: HELD,
            ..TestQueue::default()
        });
        // No bound but the deadline: only a token given back ends a wait.
        let wait = Arc::new(TokenWait::new(TEST_WAIT_LIMIT));
        let (mut first, mut others) = sharing_windows(&queue, &wait, 1);
        run_rounds((&mut first, &mut others), &queue, ROUNDS, false);
        let second = others[0].handoff.times();
        assert_eq!(second.presented, u64::from(ROUNDS));
        assert_eq!(second.busy.put_off, 0, "{second:?}");
        assert!(
            second.busy.retries >= u64::from(ROUNDS)
                && second.busy.retries <= 2 * u64::from(ROUNDS),
            "sent again {} times for {ROUNDS} tokens given back",
            second.busy.retries
        );
    }

    /// The fault: the window that gave the token back woke every window waiting for it; all sent
    /// again, one took it, the others were refused and waited again, and so at each token given
    /// back: the sendings again grew as the square of the windows. One window is woken per token
    /// given back: each window waiting sends again once.
    #[test]
    fn a_token_given_back_wakes_one_window_not_all() {
        /// Fixed (count): the windows that wait for the token while the first holds it.
        const WAITING: u8 = 4;
        /// Fixed (count): the rounds of the test.
        const ROUNDS: u8 = 3;
        let queue = Arc::new(TestQueue {
            refusals_held: usize::from(WAITING),
            hold_each: Duration::from_millis(5),
            ..TestQueue::default()
        });
        let wait = Arc::new(TokenWait::new(TEST_WAIT_LIMIT));
        let (mut first, mut others) = sharing_windows(&queue, &wait, WAITING);
        run_rounds((&mut first, &mut others), &queue, ROUNDS, false);
        let retries: u64 = others
            .iter()
            .map(|window| window.handoff.times().busy.retries)
            .sum();
        let once_each = u64::from(WAITING) * u64::from(ROUNDS);
        assert!(
            retries <= once_each + u64::from(ROUNDS),
            "sent again {retries} times, {once_each} needed"
        );
    }

    /// Windows presenting through `queue`, waiting for its token through `wait`: the first, which
    /// holds the queue once it is sent to, and `others` more, refused while it does.
    fn sharing_windows(
        queue: &Arc<TestQueue>,
        wait: &Arc<TokenWait>,
        others: u8,
    ) -> (Bench, Vec<Bench>) {
        let first = Bench::sharing(SMALL, (Arc::clone(queue), true), wait);
        let others = (0..others)
            .map(|_| Bench::sharing(SMALL, (Arc::clone(queue), false), wait))
            .collect();
        (first, others)
    }

    /// `rounds` rounds of the windows of [`sharing_windows`] presenting at the same update: each
    /// hands an image over, the first is updated and holds `queue`, then the others are; each
    /// presents its image in its round and takes back what it gave. With `follow`, the thread of
    /// each is read in each round: none ended.
    fn run_rounds(
        (first, others): (&mut Bench, &mut [Bench]),
        queue: &TestQueue,
        rounds: u8,
        follow: bool,
    ) {
        for round in 0..rounds {
            assert_eq!(first.handoff.post(round, SMALL), Ok(()));
            for window in others.iter_mut() {
                assert_eq!(window.handoff.post(round, SMALL), Ok(()));
            }
            first.update();
            assert!(
                until(|| queue.held.load(Ordering::Acquire)),
                "the first holds the queue"
            );
            for window in others.iter() {
                window.update();
            }
            for window in std::iter::once(&mut *first).chain(others.iter_mut()) {
                assert_eq!(window.presented().0, round, "presented in its round");
                assert!(until(|| !window.handoff.waiting()), "taken");
                if follow {
                    assert_eq!(window.handoff.follow(|_| Ok(())), Ok(()), "a thread ended");
                }
                while window.handoff.given_back().is_some() {}
            }
        }
    }

    /// A graphics card that answers no more holds the close no longer than its limit, and it is
    /// said; let go without an end asked, no longer than the wait of the hand-off. The fault: the
    /// close joined the thread of presentation, for ever.
    #[test]
    fn a_silent_graphics_card_does_not_hold_the_close() {
        let (began, begins) = sync_channel(1);
        let (release, released) = sync_channel::<()>(1);
        let wait = Arc::new(TokenWait::new(WAIT_MOST));
        let mut bench = Bench::made(SMALL, wait, |screen| {
            screen.silent = Some((began, released));
        });
        assert_eq!(bench.handoff.post(1, SMALL), Ok(()));
        bench.update();
        assert!(begins.recv_timeout(TEST_WAIT_LIMIT).is_ok(), "it presents");
        let (closed, close) = sync_channel(1);
        std::thread::spawn(move || {
            let ended = bench.handoff.finish(Instant::now() + WAIT_MOST);
            let _ = closed.send(ended.map(|screen| screen.is_some()));
        });
        let ended = close.recv_timeout(TEST_WAIT_LIMIT);
        // Released, the thread ends, whatever came.
        drop(release);
        assert_eq!(ended, Ok(Err(NOT_ENDED.to_owned())));
    }

    /// The fault: a thread of presentation that ended on a panic left its place among the
    /// threads of its queue, woken for nothing ever after. Its place goes with it.
    #[test]
    fn a_thread_ended_on_a_panic_leaves_its_queue() {
        let wait = Arc::new(TokenWait::new(WAIT_MOST));
        let mut bench = Bench::made(SMALL, Arc::clone(&wait), |screen| {
            screen.panics = true;
        });
        assert!(until(|| wait.threads_count() == 1), "joined");
        assert_eq!(bench.handoff.post(1, SMALL), Ok(()));
        bench.update();
        assert!(until(|| wait.threads_count() == 0), "left on the panic");
        assert!(
            bench
                .handoff
                .finish(Instant::now() + TEST_WAIT_LIMIT)
                .is_err(),
            "ended on a panic"
        );
    }

    /// A hand-off whose screen refuses every submission, as a queue held for ever, its wait
    /// bounded by the deadline alone; once its thread waits for the token.
    fn waiting_for_ever(wait: &Arc<TokenWait>) -> Bench {
        let mut bench = Bench::made(SMALL, Arc::clone(wait), |screen| {
            screen.busy = u32::MAX;
        });
        assert_eq!(bench.handoff.post(7, SMALL), Ok(()));
        bench.update();
        assert!(until(|| wait.waiting() == 1), "the thread waits");
        bench
    }

    /// A thread that waits for the token, of a thread of the test, in the place it joins; gives
    /// how its wait ended and how long it took.
    fn waiting_aside(wait: &Arc<TokenWait>) -> std::thread::JoinHandle<(Waited, Duration)> {
        let wait = Arc::clone(wait);
        std::thread::spawn(move || {
            let joined = wait.join();
            let seen = wait.word();
            let began = Instant::now();
            let waited = wait.wait(joined.waiter(), seen, began + TEST_WAIT_LIMIT, || false);
            let took = began.elapsed();
            // Its place kept until the wait is read: leaving passes a wake on.
            drop(joined);
            (waited, took)
        })
    }

    /// The fault: a thread given the wake of a token, then asked to lend its surface, gave way
    /// without sending and kept the wake: the next thread that waits slept to its bound. A thread
    /// reserved that gives way passes the wake on.
    #[test]
    fn a_thread_reserved_that_gives_way_passes_the_wake_on() {
        let wait = Arc::new(TokenWait::new(TEST_WAIT_LIMIT));
        let bench = waiting_for_ever(&wait);
        assert!(until(|| wait.raised() == [true]), "the first waits");
        let aside = waiting_aside(&wait);
        assert!(until(|| wait.raised() == [true, true]), "the second waits");
        // A lend asked without a wake: the first, asleep, reads it once the wake reserves it.
        bench.handoff.shared.lend.store(true, Ordering::Release);
        wait.pass_on();
        assert!(until(|| wait.woken() == 2), "the wake was not passed on");
        wait.give_back();
        assert!(matches!(aside.join(), Ok((Waited::GivenBack, _))));
    }

    /// The fault: a submission that failed after it took and gave back the token woke nobody: a
    /// thread that waited slept to its bound. The failure raises the word, and wakes it.
    #[test]
    fn a_sending_that_fails_wakes_a_thread_that_waits() {
        let wait = Arc::new(TokenWait::new(TEST_WAIT_LIMIT));
        let aside = waiting_aside(&wait);
        assert!(until(|| wait.raised() == [true]), "a thread waits");
        let mut bench = Bench::made(SMALL, Arc::clone(&wait), |screen| {
            screen.fails = true;
        });
        assert_eq!(bench.handoff.post(1, SMALL), Ok(()));
        bench.update();
        let Ok((waited, took)) = aside.join() else {
            panic!("the thread that waits stopped");
        };
        assert_eq!(waited, Waited::GivenBack);
        assert!(took < WOKEN_WITHIN, "it waited {took:?}");
    }

    /// The fault: a screen that failed before any submission (its device gone) raised the word as
    /// a submission does: a thread that waited was woken to send again, refused once more by the
    /// holder. The word stays; the thread that waits sleeps on.
    #[test]
    fn a_failure_before_any_sending_wakes_no_thread_for_the_token() {
        let wait = Arc::new(TokenWait::new(TEST_WAIT_LIMIT));
        let aside = waiting_aside(&wait);
        assert!(until(|| wait.raised() == [true]), "a thread waits");
        let seen = wait.word();
        let mut bench = Bench::made(SMALL, Arc::clone(&wait), |screen| {
            screen.fails_before = true;
        });
        assert_eq!(bench.handoff.post(1, SMALL), Ok(()));
        bench.update();
        assert!(
            until(|| bench.handoff.follow(|_| Ok(())).is_err()),
            "the thread failed"
        );
        assert_eq!(wait.word(), seen, "a token given back that nobody took");
        wait.give_back();
        assert!(matches!(aside.join(), Ok((Waited::GivenBack, _))));
    }

    /// A thread told to end while it waits for the token is woken, and ends at once.
    #[test]
    fn the_end_of_the_thread_wakes_its_wait_for_the_token() {
        let wait = Arc::new(TokenWait::new(TEST_WAIT_LIMIT));
        let bench = waiting_for_ever(&wait);
        let began = Instant::now();
        assert!(
            bench
                .handoff
                .finish(Instant::now() + TEST_WAIT_LIMIT)
                .is_ok()
        );
        let took = began.elapsed();
        assert!(took < WOKEN_WITHIN, "the end waited {took:?}");
        assert_eq!(wait.waiting(), 0);
    }

    /// A thread asked its surface while it waits for the token is woken, puts its image off and
    /// lends it.
    #[test]
    fn a_lend_wakes_the_wait_for_the_token() {
        let wait = Arc::new(TokenWait::new(TEST_WAIT_LIMIT));
        let mut bench = waiting_for_ever(&wait);
        let began = Instant::now();
        bench.handoff.ask_lend();
        let mut lent = false;
        assert!(until(|| {
            bench
                .handoff
                .follow(|_| {
                    lent = true;
                    Ok(())
                })
                .is_ok()
                && lent
        }));
        assert!(began.elapsed() < WOKEN_WITHIN, "the lend waited");
        assert_eq!(bench.handoff.times().busy.put_off, 1);
    }

    /// An image handed over, the turns of the thread that take it, replace one waiting, present
    /// the newest and give both back, waking the loop that asked it: no allocation, past the
    /// first images.
    #[test]
    fn handing_over_and_a_turn_of_the_thread_allocate_nothing() {
        let woken = Arc::new(AtomicUsize::new(0));
        let (ends, ways) = ways(SMALL, false, &woken);
        let Ok(mut screen) = ends.start.try_recv() else {
            panic!("no screen");
        };
        let mut turns = Turns::new(ends.queue.join());
        let cycle = |turns: &mut Turns<u8>, screen: &mut TestScreen| {
            ways.hand(1, SMALL);
            ways.hand(2, SMALL);
            ways.update();
            ends.shared.wake_main.store(true, Ordering::SeqCst);
            let turned = turns.turn(screen, &ends);
            let back = (ways.free.try_recv(), ways.free.try_recv());
            let shown = ways.seen.try_recv().map(|(image, ..)| image);
            (turned, back, shown)
        };
        // The first images: what is made once (the handle of the thread) is made.
        assert_eq!(
            cycle(&mut turns, &mut screen),
            (Ok(()), (Ok(1), Ok(2)), Ok(2))
        );
        let before = woken.load(Ordering::SeqCst);
        let mut outcome = None;
        let counted = allocation_counter::measure(|| {
            outcome = Some(cycle(&mut turns, &mut screen));
        });
        assert_eq!(outcome, Some((Ok(()), (Ok(1), Ok(2)), Ok(2))));
        assert!(woken.load(Ordering::SeqCst) > before, "the loop woken");
        assert_eq!(counted.count_total, 0, "{counted:?}");
    }

    /// An image handed over to a thread of presentation: one send and one wake, no allocation.
    #[test]
    fn an_image_handed_over_allocates_nothing() {
        let mut bench = Bench::new(SMALL, false);
        // The first image: what is made once is made.
        assert_eq!(bench.handoff.post(1, SMALL), Ok(()));
        bench.update();
        assert_eq!(bench.presented().0, 1);
        assert!(
            until(|| bench.handoff.given_back() == Some(1)),
            "given back"
        );
        let mut posted = None;
        let counted = allocation_counter::measure(|| {
            posted = Some(bench.handoff.post(2, SMALL));
        });
        assert_eq!(posted, Some(Ok(())));
        assert_eq!(counted.count_total, 0, "{counted:?}");
    }
}
