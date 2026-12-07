//! The thread of presentation of a window, and the hand-off of its images to it
//! (`docs/design/presentation.md` §3.6, the thread of presentation, which alone may wait;
//! `docs/design/gpu.md` §3.20, demand 2, the display link).
//!
//! The main thread composes an image on the processor, writes it where the GPU reads it, and hands
//! it over ([`Handoff::post`]): sent, the thread unparked; it never takes an image of the screen
//! and never waits for one. The thread of presentation of the window parks between two images.
//! The display link wakes it at each update of the screen (as do an image handed over, a surface
//! given back and the end); at each wake it reads, in this order, the surface given back, a lend
//! asked, the newest update of the link, the images handed over (the newest replaces one that
//! waits, given back unpresented), then presents the newest image into the image of the update,
//! kept until its time is past (an image handed over between two updates shows at the time of the
//! last, never waits a period for the next), and parks again. A window made small, covered or put away holds nothing: its link slows or
//! stops, the thread parks, the main thread goes on.
//!
//! The surface is lent to the main thread for what only it may do (the size of its layer): asked
//! by [`Handoff::ask_lend`], sent by the thread, changed and sent back by [`Handoff::follow`], the
//! main thread woken for it; never awaited. An image of a size the surface does not have yet waits
//! for it while a lend is under way.
//!
//! The rule of every wait of the thread: each `park` is followed by a reading of every source
//! before the next, and no other `park` is made on it (only `try_recv`, never a wait on a channel):
//! a wake that comes while it works leaves its token, and the next `park` returns at once.

use core::time::Duration;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, SyncSender, TryRecvError, TrySendError, sync_channel};
use std::thread::{JoinHandle, Thread};
use std::time::Instant;

use t3dd_metal_bridge::LayerExtent;

/// Fixed (structure): the places of the way a lent surface goes, there and back: one, a surface
/// lent at a time.
const LENT_PLACES: usize = 1;

/// Fixed (structure): the places of the way of a failure of the thread: its first, after which it
/// ends.
const FAILURE_PLACES: usize = 1;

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
    /// main thread needs to write there again.
    fn show(&mut self, image: &mut Self::Image) -> Result<Shown, String>;

    /// Lends what the main thread changes; none when it is lent already.
    fn lend(&mut self) -> Option<Self::Lent>;

    /// Takes back what it lent, as the main thread changed it; true when the image of the last
    /// update was let go with it (the surface made at a new size).
    fn take_back(&mut self, lent: Self::Lent) -> Result<bool, String>;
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
    /// passing refusal, never a fault. Nothing was submitted, the image of the update is held by
    /// the surface again: the thread yields its turn and sends again until the deadline of the
    /// update, then the image waits for the next update.
    Busy,
}

/// An image handed over, its size, and when it was handed over.
#[derive(Debug)]
struct Frame<I> {
    image: I,
    extent: LayerExtent,
    handed: Instant,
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
    /// The most submissions sent again for one image.
    longest_busy_run: AtomicU64,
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
    /// The submissions sent again after the queue was busy (`gpu.queue_busy`).
    pub(crate) busy_retries: u64,
    /// The images put off to the next update, the queue busy until the deadline of theirs.
    pub(crate) busy_put_off: u64,
    /// The most submissions sent again for one image.
    pub(crate) longest_busy_run: u64,
}

/// The nanoseconds of `duration`, saturated.
fn nanos(duration: Duration) -> u64 {
    u64::try_from(duration.as_nanos()).unwrap_or(u64::MAX)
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
}

/// The main thread's side of the hand-off of a window: the ways to its thread of presentation,
/// and the thread, ended with it.
#[derive(Debug)]
pub(crate) struct Handoff<S: Screen> {
    thread: Option<JoinHandle<Option<S>>>,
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
    /// ([`Self::start`]); at most `images` images are alive at once, handed over or not; `wake`
    /// wakes the loop of the main thread. Off the images: it makes a thread.
    pub(crate) fn spawn(
        name: &str,
        images: usize,
        wake: Box<dyn Fn() + Send>,
    ) -> Result<Self, String> {
        let (start, start_end) = sync_channel(1);
        let (frames, frames_end) = sync_channel(images);
        let (free_end, free) = sync_channel(images);
        let (home_end, home) = sync_channel(LENT_PLACES);
        let (back, back_end) = sync_channel(LENT_PLACES);
        let (failure_end, failure) = sync_channel(FAILURE_PLACES);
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
        };
        let thread = std::thread::Builder::new()
            .name(name.to_owned())
            .spawn(move || present_on_its_thread(ends))
            .map_err(|error| format!("the thread of presentation: {error}"))?;
        Ok(Self {
            unpark: thread.thread().clone(),
            thread: Some(thread),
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
            busy_retries: read(&shared.busy_retries),
            busy_put_off: read(&shared.busy_put_off),
            longest_busy_run: read(&shared.longest_busy_run),
        }
    }

    /// Ends the thread and gives its screen back, on this thread; none if it never had one.
    /// Off the images: it waits for the thread to end its turn.
    pub(crate) fn finish(mut self) -> Result<Option<S>, String> {
        self.end()
    }

    /// The body of [`Self::finish`], also run by the end of the hand-off.
    fn end(&mut self) -> Result<Option<S>, String> {
        // The thread waiting for its screen sees its way closed.
        self.start = None;
        self.shared.stop.store(true, Ordering::Release);
        self.unpark.unpark();
        match self.thread.take() {
            Some(thread) => thread
                .join()
                .map_err(|_| "the thread of presentation stopped on a panic".to_owned()),
            None => Ok(None),
        }
    }
}

impl<S: Screen> Drop for Handoff<S> {
    /// The thread never outlives its window: ended, its screen given back here.
    fn drop(&mut self) {
        let _ = self.end();
    }
}

/// The thread of presentation: takes its screen, then turns until it is told to stop, parked
/// between two turns; gives its screen back. A failure is sent once, the loop woken, and ends it.
fn present_on_its_thread<S: Screen>(ends: ThreadEnds<S>) -> Option<S> {
    let mut screen = ends.start.recv().ok()?;
    let mut turns = Turns::new();
    while !ends.shared.stop.load(Ordering::Acquire) {
        if let Err(message) = turns.turn(&mut screen, &ends) {
            let _ = ends.failure.try_send(message);
            (ends.wake)();
            break;
        }
        // Woken by the next update of the link, an image handed over, a surface given back, or
        // the end; a wake without any costs a turn.
        std::thread::park();
    }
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
}

impl<I: Send + 'static> Turns<I> {
    /// The thread's state at its start: nothing handed over, no image of an update, the surface
    /// at home.
    fn new() -> Self {
        Self {
            pending: None,
            image: None,
            lent: false,
            last: None,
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
    /// never a fault: the thread yields its turn and sends again until the time of the image of
    /// the update, then the image waits for the next update; each sending again is counted.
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
        let Some(until) = self.image else {
            return Ok(());
        };
        if !fresh && Instant::now() >= until {
            self.image = None;
            return Ok(());
        }
        // The submissions sent again for this image, the queue busy.
        let mut retries = 0;
        loop {
            match screen.show(&mut frame.image)? {
                Shown::Presented { acquired_in } => {
                    self.image = None;
                    let now = Instant::now();
                    let from = self
                        .last
                        .map_or(frame.handed, |last| last.max(frame.handed));
                    let wait = nanos(now.saturating_duration_since(from));
                    shared.longest_wait_ns.fetch_max(wait, Ordering::Relaxed);
                    shared.waits_ns.fetch_add(wait, Ordering::Relaxed);
                    if let Some(last) = self.last.replace(now) {
                        let gap = nanos(now.saturating_duration_since(last));
                        shared.longest_gap_ns.fetch_max(gap, Ordering::Relaxed);
                    }
                    shared
                        .longest_acquire_ns
                        .fetch_max(nanos(acquired_in), Ordering::Relaxed);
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
                    shared
                        .longest_acquire_ns
                        .fetch_max(nanos(acquired_in), Ordering::Relaxed);
                    shared.no_image.fetch_add(1, Ordering::Relaxed);
                    let run = shared.no_image_run.fetch_add(1, Ordering::Relaxed) + 1;
                    shared
                        .longest_no_image_run
                        .fetch_max(run, Ordering::Relaxed);
                }
                Shown::Busy if Instant::now() < until => {
                    // The token is held only for a few calls that never wait: the other window's
                    // submission ends within the turn yielded.
                    std::thread::yield_now();
                    retries += 1;
                    shared.busy_retries.fetch_add(1, Ordering::Relaxed);
                    continue;
                }
                Shown::Busy => {
                    // Its time past: the image waits for the next update, never shown late.
                    self.image = None;
                    shared.busy_put_off.fetch_add(1, Ordering::Relaxed);
                }
            }
            break;
        }
        if retries > 0 {
            shared
                .longest_busy_run
                .fetch_max(retries, Ordering::Relaxed);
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
    use std::sync::atomic::AtomicUsize;
    use std::thread::ThreadId;

    /// Fixed (time): how long a test waits for the thread, at most, on a machine under load.
    const PATIENCE: Duration = Duration::from_secs(20);

    /// Fixed (time): how long the screen of a test takes to give an image, as a covered window
    /// whose layer waits for one.
    const SLOW_IMAGE: Duration = Duration::from_millis(1500);

    /// Fixed (count): the images alive at once in a test.
    const IMAGES: usize = 4;

    /// Fixed (count): the presentations a test screen tells, at most, before the test reads them:
    /// their way is made once, so that telling one allocates nothing.
    const SHOWN_PLACES: usize = 64;

    /// A screen of a test: its updates raised by the test, as the display link would, each image
    /// of an update to show `display_in` after it and held until it is presented or the surface is
    /// made at a new size; what it presented sent back to the test with the thread that took the
    /// image of the screen. Its submissions are refused as a busy queue refuses them `busy` times,
    /// and, with a `queue` shared by several screens, while another holds it, each holding it
    /// `submit_for`.
    struct TestScreen {
        updates: Arc<AtomicUsize>,
        seen: usize,
        extent: LayerExtent,
        lent: bool,
        slow: bool,
        display_in: Duration,
        held: bool,
        shown: SyncSender<(u8, ThreadId)>,
        busy: u32,
        queue: Option<Arc<AtomicBool>>,
        submit_for: Duration,
    }

    impl Screen for TestScreen {
        type Image = u8;
        type Lent = LayerExtent;

        fn updated(&mut self) -> Option<Instant> {
            let updates = self.updates.load(Ordering::Acquire);
            let came = updates > self.seen;
            self.seen = updates;
            self.held |= came;
            came.then(|| Instant::now() + self.display_in)
        }

        fn extent(&self) -> Option<LayerExtent> {
            (!self.lent).then_some(self.extent)
        }

        fn show(&mut self, image: &mut u8) -> Result<Shown, String> {
            let began = Instant::now();
            if !std::mem::take(&mut self.held) {
                return Ok(Shown::NoImage {
                    acquired_in: began.elapsed(),
                });
            }
            if self.slow {
                std::thread::sleep(SLOW_IMAGE);
            }
            let acquired_in = began.elapsed();
            // Refused, the image of the update goes back to the screen, held.
            if self.busy > 0 {
                self.busy -= 1;
                self.held = true;
                return Ok(Shown::Busy);
            }
            if let Some(queue) = &self.queue {
                if queue
                    .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
                    .is_err()
                {
                    self.held = true;
                    return Ok(Shown::Busy);
                }
                std::thread::sleep(self.submit_for);
                queue.store(false, Ordering::Release);
            }
            let _ = self.shown.try_send((*image, std::thread::current().id()));
            Ok(Shown::Presented { acquired_in })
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
            self.held &= !made;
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
        seen: Receiver<(u8, ThreadId)>,
        woken: Arc<AtomicUsize>,
    }

    impl Bench {
        /// A hand-off to a test screen of `extent`, slow to give an image if `slow`.
        fn new(extent: LayerExtent, slow: bool) -> Self {
            Self::sharing(extent, slow, None)
        }

        /// A hand-off to a test screen of `extent`, slow to give an image if `slow`, submitting
        /// to `queue` (its images to show `display_in` after an update, each submission holding
        /// the queue `submit_for`) if one is given.
        fn sharing(
            extent: LayerExtent,
            slow: bool,
            queue: Option<(Arc<AtomicBool>, Duration, Duration)>,
        ) -> Self {
            let updates = Arc::new(AtomicUsize::new(0));
            let woken = Arc::new(AtomicUsize::new(0));
            let (shown, seen) = sync_channel(SHOWN_PLACES);
            let wakes = Arc::clone(&woken);
            let wake = Box::new(move || {
                wakes.fetch_add(1, Ordering::SeqCst);
            });
            let Ok(mut handoff) = Handoff::spawn("test-presentation", IMAGES, wake) else {
                panic!("no thread of presentation");
            };
            let (queue, display_in, submit_for) = match queue {
                Some((queue, display_in, submit_for)) => (Some(queue), display_in, submit_for),
                None => (None, PATIENCE, Duration::ZERO),
            };
            let screen = TestScreen {
                updates: Arc::clone(&updates),
                seen: 0,
                extent,
                lent: false,
                slow,
                display_in,
                held: false,
                shown,
                busy: 0,
                queue,
                submit_for,
            };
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
        fn presented(&self) -> (u8, ThreadId) {
            let Ok(presented) = self.seen.recv_timeout(PATIENCE) else {
                panic!("nothing presented");
            };
            presented
        }

        /// The wakes of the loop so far.
        fn wakes(&self) -> usize {
            self.woken.load(Ordering::SeqCst)
        }
    }

    /// Waits for `done`, at most [`PATIENCE`].
    fn until(mut done: impl FnMut() -> bool) -> bool {
        let began = Instant::now();
        while !done() {
            if began.elapsed() > PATIENCE {
                return false;
            }
            std::thread::yield_now();
        }
        true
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
        let (image, taker) = bench.presented();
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
            matches!(bench.handoff.finish(), Ok(Some(_))),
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
    /// ends the rest, and its presentation starts the count again.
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
        bench.update();
        assert_eq!(bench.presented().0, 6);
        assert!(until(|| !bench.handoff.waiting()), "taken");
        assert!(
            !bench.handoff.at_rest(1),
            "counted again from the presentation"
        );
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
        seen: Receiver<(u8, ThreadId)>,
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
        let screen = TestScreen {
            updates: Arc::clone(&updates),
            seen: 0,
            extent,
            lent,
            slow: false,
            display_in: PATIENCE,
            held: false,
            shown,
            busy: 0,
            queue: None,
            submit_for: Duration::ZERO,
        };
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
            };
            assert!(self.frames.try_send(frame).is_ok(), "handed over");
        }

        /// An update of the screen, as the display link gives it.
        fn update(&self) {
            self.updates.fetch_add(1, Ordering::Release);
        }
    }

    /// A thread turned by the test, its ways, and its screen, taken from its way.
    fn turned(woken: &Arc<AtomicUsize>) -> (ThreadEnds<TestScreen>, Ways, TestScreen, Turns<u8>) {
        let (ends, ways) = ways(SMALL, false, woken);
        let Ok(screen) = ends.start.try_recv() else {
            panic!("no screen");
        };
        (ends, ways, screen, Turns::new())
    }

    /// The fault: the image of an update with nothing to present was let go at once, and an image
    /// handed over a moment later waited a whole period for the next update. Now it is presented
    /// into the image of the update, whose time is not past.
    #[test]
    fn an_image_handed_over_after_an_update_with_nothing_is_presented_without_waiting() {
        let woken = Arc::new(AtomicUsize::new(0));
        let (ends, ways, mut screen, mut turns) = turned(&woken);
        ways.update();
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        std::thread::sleep(Duration::from_millis(2));
        ways.hand(7, SMALL);
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        assert_eq!(
            ways.seen.try_recv().map(|(image, _)| image),
            Ok(7),
            "it waited for the next update"
        );
    }

    /// The image of an update whose time is past is let go: an image handed over after it waits
    /// for the next update, never presented into an image that would show late.
    #[test]
    fn an_image_handed_over_after_the_time_of_an_update_waits_for_the_next_update() {
        let woken = Arc::new(AtomicUsize::new(0));
        let (ends, ways, mut screen, mut turns) = turned(&woken);
        screen.display_in = Duration::ZERO;
        ways.update();
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        ways.hand(7, SMALL);
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        assert!(
            ways.seen.try_recv().is_err(),
            "presented into the image of an update past"
        );
        screen.display_in = PATIENCE;
        ways.update();
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        assert_eq!(ways.seen.try_recv().map(|(image, _)| image), Ok(7));
    }

    /// The fault: the thread woken late, past the time of the update it reads, let go the image
    /// of the update and the image waiting waited for the next, every update under load: the
    /// window froze. An image waiting when the update is read is always presented into it.
    #[test]
    fn a_late_wake_loses_no_image_waiting() {
        let woken = Arc::new(AtomicUsize::new(0));
        let (ends, ways, mut screen, mut turns) = turned(&woken);
        screen.display_in = Duration::ZERO;
        ways.hand(7, SMALL);
        ways.update();
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        assert_eq!(
            ways.seen.try_recv().map(|(image, _)| image),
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
        let woken = Arc::new(AtomicUsize::new(0));
        let (ends, ways, mut screen, mut turns) = turned(&woken);
        ways.update();
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        ways.hand(5, LARGE);
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        assert_eq!(ends.shared.unfit.load(Ordering::Relaxed), 1, "let go");
        assert_eq!(ways.free.try_recv(), Ok(5), "given back");
        ways.hand(6, SMALL);
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        assert_eq!(
            ways.seen.try_recv().map(|(image, _)| image),
            Ok(6),
            "it waited for the next update"
        );
    }

    /// The fault: a surface lent for a new size came back without the image of the update, let
    /// go with its images of the size before, and the thread asked it all the same: an update that
    /// gave no image, counted. The image waits for the next update.
    #[test]
    fn a_surface_made_at_a_new_size_asks_no_image_it_let_go() {
        let woken = Arc::new(AtomicUsize::new(0));
        let (ends, ways, mut screen, mut turns) = turned(&woken);
        ways.update();
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        ends.shared.lend.store(true, Ordering::Release);
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        assert_eq!(ways.home.try_recv(), Ok(SMALL), "lent");
        assert!(ways.back.try_send(LARGE).is_ok(), "given back");
        ways.hand(8, LARGE);
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        assert!(ways.seen.try_recv().is_err(), "no image to present into");
        ways.update();
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        assert_eq!(ways.seen.try_recv().map(|(image, _)| image), Ok(8));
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
    /// same moment) was a fault that ended the thread of presentation. It is sent again until
    /// the time of the image of the update: the image is presented at this update, each sending
    /// again counted.
    #[test]
    fn a_busy_queue_is_tried_again_until_the_deadline() {
        let woken = Arc::new(AtomicUsize::new(0));
        let (ends, ways, mut screen, mut turns) = turned(&woken);
        screen.busy = 3;
        ways.hand(7, SMALL);
        ways.update();
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()), "no fault");
        assert_eq!(ways.seen.try_recv().map(|(image, _)| image), Ok(7));
        assert_eq!(ways.free.try_recv(), Ok(7), "given back");
        let shared = &ends.shared;
        assert_eq!(shared.busy_retries.load(Ordering::Relaxed), 3);
        assert_eq!(shared.longest_busy_run.load(Ordering::Relaxed), 3);
        assert_eq!(shared.busy_put_off.load(Ordering::Relaxed), 0);
        assert_eq!(shared.presented.load(Ordering::Relaxed), 1);
    }

    /// The queue busy until past the time of the image of the update: never a fault, the image
    /// put off, counted, and presented at the next update.
    #[test]
    fn a_queue_busy_past_the_deadline_waits_for_the_next_update() {
        let woken = Arc::new(AtomicUsize::new(0));
        let (ends, ways, mut screen, mut turns) = turned(&woken);
        screen.busy = u32::MAX;
        screen.display_in = Duration::from_millis(5);
        ways.hand(7, SMALL);
        ways.update();
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()), "no fault");
        assert!(ways.seen.try_recv().is_err(), "presented while busy");
        assert_eq!(ends.shared.busy_put_off.load(Ordering::Relaxed), 1);
        assert!(ends.shared.busy_retries.load(Ordering::Relaxed) > 0);
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()), "no update");
        assert!(ways.seen.try_recv().is_err(), "presented late");
        screen.busy = 0;
        ways.update();
        assert_eq!(turns.turn(&mut screen, &ends), Ok(()));
        assert_eq!(ways.seen.try_recv().map(|(image, _)| image), Ok(7));
        assert_eq!(ends.shared.presented.load(Ordering::Relaxed), 1);
    }

    /// Two windows presenting through one queue, their threads woken together at each update of
    /// the screen, as when the screen wakes: some submissions find the queue busy; no thread
    /// ends, and every image handed over is presented.
    #[test]
    fn two_windows_sending_at_once_never_end_a_thread() {
        /// Fixed (time): how long the windows present.
        const FOR: Duration = Duration::from_secs(2);
        /// Fixed (time): a period of the screen.
        const PERIOD: Duration = Duration::from_millis(8);
        /// Fixed (time): how long a submission holds the queue.
        const SUBMIT: Duration = Duration::from_millis(1);
        let queue = Arc::new(AtomicBool::new(false));
        let mut windows = [(); 2]
            .map(|()| Bench::sharing(SMALL, false, Some((Arc::clone(&queue), PERIOD, SUBMIT))));
        let mut posted = [0_u64; 2];
        let began = Instant::now();
        while began.elapsed() < FOR {
            for (window, count) in windows.iter_mut().zip(&mut posted) {
                while window.handoff.given_back().is_some() {}
                if !window.handoff.waiting() {
                    assert_eq!(window.handoff.post(1, SMALL), Ok(()));
                    *count += 1;
                }
            }
            for window in &windows {
                window.update();
            }
            std::thread::sleep(PERIOD);
            for window in &mut windows {
                assert_eq!(window.handoff.follow(|_| Ok(())), Ok(()), "a thread ended");
            }
        }
        let mut busy = 0;
        for (window, count) in windows.iter_mut().zip(posted) {
            assert!(
                until(|| {
                    window.update();
                    std::thread::sleep(PERIOD);
                    !window.handoff.waiting()
                }),
                "an image never presented"
            );
            assert_eq!(window.handoff.follow(|_| Ok(())), Ok(()), "a thread ended");
            let times = window.handoff.times();
            assert_eq!(times.presented, count, "{times:?}");
            assert_eq!((times.replaced, times.unfit), (0, 0), "{times:?}");
            busy += times.busy_retries + times.busy_put_off;
        }
        assert!(busy > 0, "the two never sent at once");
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
        let mut turns = Turns::new();
        let cycle = |turns: &mut Turns<u8>, screen: &mut TestScreen| {
            ways.hand(1, SMALL);
            ways.hand(2, SMALL);
            ways.update();
            ends.shared.wake_main.store(true, Ordering::SeqCst);
            let turned = turns.turn(screen, &ends);
            let back = (ways.free.try_recv(), ways.free.try_recv());
            let shown = ways.seen.try_recv().map(|(image, _)| image);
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
