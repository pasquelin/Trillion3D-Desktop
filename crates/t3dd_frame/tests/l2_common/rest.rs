//! The conductor's own loop at rest, watched from the test's other thread, which the tests of
//! the images asked by the system and of the state of the loop share: a waiter that says what
//! its waits do and holds the loop at the end of a wait while asked, and a stage that relays a
//! request of an image when the conductor asks it for its own. Included by the programs that use
//! them, beside `l2_common`.

use core::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::Arc;
use t3dd_base::test_support::held_while;

use t3dd_base::{NanoDuration, Nanos, Rate};
use t3dd_frame::conductor::{
    ConductorDrive, ConductorWaiter, FrameSettings, ImageReport, ImageRequest, ImageRequestHandle,
    LatenessReader, OutputId, OutputStage, ParkWaiter, WaitPrecision, WakeCause, WakeHandle,
};
use t3dd_frame::test_support::OnDemandStage;
use t3dd_settings::PublishedCopies;

use crate::l2_common::{Probe, Rig, config, idle_service, wakes};

/// What the waits of the conductor's loop say, read from the test's other thread.
///
/// `resting` and `gate` are sequentially consistent on both sides: a test that closes the gate,
/// then sees the loop resting, knows the loop will hold at the gate when its wait ends, before
/// it leaves the rest.
#[derive(Default)]
pub struct WaitsSeen {
    /// The waits begun.
    pub begun: AtomicU64,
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

impl SeenWaiter {
    /// The park `inner`, its waits said in `seen`.
    pub fn new(inner: ParkWaiter, seen: Arc<WaitsSeen>) -> Self {
        Self { inner, seen }
    }
}

impl ConductorWaiter for SeenWaiter {
    fn wait_until(&mut self, deadline: Option<Nanos>) -> WakeCause {
        self.seen.begun.fetch_add(1, Ordering::SeqCst);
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
        // Held while the gate is closed: the test closes it by a guard (`Lift::holding`), or in
        // a step of its loop under the guard of that loop (`LetGo`), which opens it as it falls.
        if self.seen.gate.load(Ordering::SeqCst) {
            self.seen.held.store(true, Ordering::Release);
            held_while(&self.seen.gate);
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
            Box::new(SeenWaiter::new(
                ParkWaiter::new(scheduler.clock(), NanoDuration(0), window),
                waiter_seen,
            ))
        },
    );
    let probe = Arc::new(Probe::default());
    let service = idle_service(&rig.scheduler);
    let _track = rig.add_track(track, Rate::whole(120), true, &probe, service);
    (rig, seen)
}

/// A stage that draws only when the system asks it ([`OnDemandStage`]) and, once armed, asks
/// the system's route for an image as the conductor asks it for its own: a request after the
/// cycle read the summary, before the conductor goes to rest.
pub struct Relay {
    requests: ImageRequestHandle,
    /// The stage it asks an image of; every stage, itself among them, when none.
    target: Option<OutputId>,
    armed: Arc<AtomicBool>,
    /// The stage on demand it is, which draws at its next turn once the system asked it.
    on_demand: OnDemandStage,
}

impl Relay {
    /// A relay that, once `armed`, asks `requests` for an image of `target`, or of every stage
    /// when none; armed again for each request. The graph of its image goes to the conductor with
    /// it.
    pub fn new(
        requests: ImageRequestHandle,
        target: Option<OutputId>,
        armed: Arc<AtomicBool>,
    ) -> Self {
        Self {
            requests,
            target,
            armed,
            on_demand: OnDemandStage::new(),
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
        self.on_demand.image_due(now)
    }

    fn next_due(&self) -> Option<Nanos> {
        self.on_demand.next_due()
    }

    fn system_image_requested(&mut self) {
        self.on_demand.system_image_requested();
    }

    fn rate(&self) -> Option<Rate> {
        self.on_demand.rate()
    }

    fn image_done(&mut self, report: &ImageReport, copies: &PublishedCopies) {
        self.on_demand.image_done(report, copies);
    }
}
