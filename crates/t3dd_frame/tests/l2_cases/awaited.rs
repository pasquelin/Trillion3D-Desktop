//! The work of the service a facade awaits: the conductor plays it between two images, with no
//! lot out, while the workers of the service are held — as the system holds them at `idle` off
//! the cores under a load of other programs (`core.md` §3.7).

use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::sync::{Arc, Mutex, PoisonError};
use std::thread::ThreadId;
use std::time::Instant;

use t3dd_base::TrackId;
use t3dd_frame::conductor::{FrameSettings, ServiceBundle, ServiceDemand, ServiceSource};
use t3dd_tasks::{Band, TaskTraits};

use crate::l2_common::{Lift, Rig, wait_for, within};

/// Fixed (test): how long the loop may take to play the work awaited: far above a slice of play
/// on a loaded machine; past it, the loop is stopped and the test fails.
const PLAYED_WITHIN: Duration = Duration::from_secs(10);

/// Fixed (test): how often the thread that stops the loop looks at the work awaited.
const LOOK: Duration = Duration::from_millis(1);

/// A facade with nothing to serve, which awaits one work of the service until it begins.
struct Awaiting {
    begun: Arc<AtomicBool>,
}

impl ServiceSource for Awaiting {
    fn pending(&self, _track: TrackId) -> ServiceDemand {
        ServiceDemand::NONE
    }

    fn take(&mut self, track: TrackId, demand: ServiceDemand) -> ServiceBundle {
        ServiceBundle::new(track, demand)
    }

    fn give_back(&mut self, _bundle: ServiceBundle) {}

    fn awaits_service(&self) -> bool {
        !self.begun.load(Ordering::Acquire)
    }
}

/// The one worker of service held at work, a work of the service posted that the facade awaits:
/// the loop of the conductor plays it on its own thread before it sleeps, while the worker is
/// still held. Fault posed: the conductor that never reads what the facade awaits — it sleeps,
/// and the work waits for the worker held.
#[test]
fn the_conductor_plays_the_awaited_service_while_the_service_is_held() {
    within(|| {
        let mut rig = Rig::new(2, &FrameSettings::default());
        let held = Arc::new(AtomicBool::new(true));
        let holding = Arc::new(AtomicBool::new(false));
        let (hold, holds) = (Arc::clone(&held), Arc::clone(&holding));
        let posted = rig.scheduler.spawn_boxed(
            Band::Service,
            TaskTraits::default(),
            Box::new(move |_| {
                holds.store(true, Ordering::Release);
                let began = Instant::now();
                while hold.load(Ordering::Acquire) && began.elapsed() < PLAYED_WITHIN * 2 {
                    std::thread::sleep(LOOK);
                }
            }),
        );
        assert!(posted.is_ok(), "the holder was posted");
        let _let_go = Lift::new(&held, false);
        wait_for("the worker of service holds", || {
            holding.load(Ordering::Acquire)
        });
        let begun = Arc::new(AtomicBool::new(false));
        let played_on: Arc<Mutex<Option<ThreadId>>> = Arc::new(Mutex::new(None));
        let (starts, records) = (Arc::clone(&begun), Arc::clone(&played_on));
        let posted = rig.scheduler.spawn_boxed(
            Band::Service,
            TaskTraits::default(),
            Box::new(move |_| {
                *records.lock().unwrap_or_else(PoisonError::into_inner) =
                    Some(std::thread::current().id());
                starts.store(true, Ordering::Release);
            }),
        );
        assert!(posted.is_ok(), "the work awaited was posted");
        let mut source = Awaiting {
            begun: Arc::clone(&begun),
        };
        let stop = rig.conductor.stop_handle();
        let watched = Arc::clone(&begun);
        let stopper = std::thread::spawn(move || {
            let began = Instant::now();
            while !watched.load(Ordering::Acquire) && began.elapsed() < PLAYED_WITHIN {
                std::thread::sleep(LOOK);
            }
            stop.request();
        });
        let ran = rig.conductor.run(&rig.scheduler, &mut source);
        assert!(stopper.join().is_ok());
        if let Err(error) = ran {
            panic!("the loop failed: {error}");
        }
        let still_held = holding.load(Ordering::Acquire) && held.load(Ordering::Acquire);
        assert!(still_held, "the worker of service was let go");
        assert!(
            begun.load(Ordering::Acquire),
            "the work awaited waited for the worker of service held"
        );
        assert_eq!(
            *played_on.lock().unwrap_or_else(PoisonError::into_inner),
            Some(std::thread::current().id()),
            "the work awaited played on the thread of the conductor"
        );
    });
}
