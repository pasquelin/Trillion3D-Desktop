//! The conductor's own loop at rest, watched from the test's other thread, which the tests of
//! the images asked by the system and of the state of the loop share: a waiter that says what
//! its waits do and holds the loop at the end of a wait while asked, and a stage that relays a
//! request of an image when the conductor asks it for its own. Included by the programs that use
//! them, beside `l2_common`.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_base::{NanoDuration, Nanos, Rate};
use t3dd_frame::conductor::{
    ConductorDrive, ConductorWaiter, FrameSettings, ImageReport, ImageRequest, ImageRequestHandle,
    LatenessReader, OutputId, OutputStage, ParkWaiter, WaitPrecision, WakeCause, WakeHandle,
};
use t3dd_settings::PublishedCopies;
use t3dd_tasks::GraphSlot;

use crate::l2_common::{INNER_LIMIT, Probe, Rig, config, idle_service, wakes};

/// What the waits of the conductor's loop say, read from the test's other thread.
///
/// `resting` and `gate` are sequentially consistent on both sides: a test that closes the gate,
/// then sees the loop resting, knows the loop will hold at the gate when its wait ends, before
/// it leaves the rest.
#[derive(Default)]
pub struct WaitsSeen {
    /// Inside a wait without a deadline: at rest, or waiting for a lot.
    pub resting: AtomicBool,
    /// The waits with a deadline.
    pub timed: AtomicU64,
    /// The waits ended by a wake.
    pub woken: AtomicU64,
    /// While set, a wait holds before it returns, and says so in `held`.
    pub gate: AtomicBool,
    /// A wait holds at the gate.
    pub held: AtomicBool,
}

/// A park of the conductor's thread that says what its waits do.
pub struct SeenWaiter {
    inner: ParkWaiter,
    seen: Arc<WaitsSeen>,
}

impl ConductorWaiter for SeenWaiter {
    fn wait_until(&mut self, deadline: Option<Nanos>) -> WakeCause {
        if deadline.is_some() {
            self.seen.timed.fetch_add(1, Ordering::AcqRel);
        }
        self.seen
            .resting
            .store(deadline.is_none(), Ordering::SeqCst);
        let cause = self.inner.wait_until(deadline);
        self.seen.resting.store(false, Ordering::SeqCst);
        if cause == WakeCause::Woken {
            self.seen.woken.fetch_add(1, Ordering::AcqRel);
        }
        // Held at most half the bound of a wait of the tests: a test whose step never comes
        // still ends with its own message.
        let held = std::time::Instant::now();
        while self.seen.gate.load(Ordering::SeqCst) && held.elapsed() < INNER_LIMIT / 2 {
            self.seen.held.store(true, Ordering::Release);
            std::thread::yield_now();
        }
        self.seen.held.store(false, Ordering::Release);
        cause
    }

    fn wake_handle(&self) -> WakeHandle {
        self.inner.wake_handle()
    }

    fn precision(&self) -> WaitPrecision {
        self.inner.precision()
    }

    fn lateness(&self) -> LatenessReader {
        self.inner.lateness()
    }
}

/// A rig whose conductor waits by a `SeenWaiter`, with one paused track named `track`: at rest
/// from its start.
pub fn seen_rig(track: &str) -> (Rig, Arc<WaitsSeen>) {
    let seen = Arc::new(WaitsSeen::default());
    let settings = FrameSettings::default();
    let window = wakes(settings.wait_precision_window);
    let waiter_seen = Arc::clone(&seen);
    let mut rig = Rig::with_waiter(
        &config(2, None),
        &settings,
        ConductorDrive::Owned,
        move |scheduler| {
            Box::new(SeenWaiter {
                inner: ParkWaiter::new(scheduler.clock(), NanoDuration(0), window),
                seen: waiter_seen,
            })
        },
    );
    let probe = Arc::new(Probe::default());
    let service = idle_service(&rig.scheduler);
    let _track = rig.add_track(track, Rate::whole(120), true, &probe, service);
    (rig, seen)
}

/// A stage that draws only when the system asks it and, once armed, asks the system's route for
/// an image as the conductor asks it for its own: a request after the cycle read the summary,
/// before the conductor goes to rest.
pub struct Relay {
    graph: GraphSlot,
    requests: ImageRequestHandle,
    /// The stage it asks an image of; every stage, itself among them, when none.
    target: Option<OutputId>,
    armed: Arc<AtomicBool>,
    /// Asked by the system: it draws at its next turn.
    pending: bool,
}

impl Relay {
    /// A relay that draws by `graph` and, once `armed`, asks `requests` for an image of
    /// `target`, or of every stage when none; armed again for each request.
    pub fn new(
        graph: GraphSlot,
        requests: ImageRequestHandle,
        target: Option<OutputId>,
        armed: Arc<AtomicBool>,
    ) -> Self {
        Self {
            graph,
            requests,
            target,
            armed,
            pending: false,
        }
    }
}

impl OutputStage for Relay {
    fn image_due(&mut self, now: Nanos) -> Option<ImageRequest> {
        if self.armed.swap(false, Ordering::AcqRel) {
            match self.target {
                Some(target) => self.requests.request(target),
                None => self.requests.request_all(),
            }
        }
        core::mem::take(&mut self.pending).then_some(ImageRequest {
            redraw: true,
            ..ImageRequest::at(now)
        })
    }

    fn next_due(&self) -> Option<Nanos> {
        // Due at once while asked; otherwise only on news.
        self.pending.then_some(Nanos(0))
    }

    fn system_image_requested(&mut self) {
        self.pending = true;
    }

    fn rate(&self) -> Option<Rate> {
        None
    }

    fn graph(&self) -> GraphSlot {
        self.graph
    }

    fn image_done(&mut self, _: &ImageReport, _: &PublishedCopies) {}
}
