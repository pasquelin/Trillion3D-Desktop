//! A host without a track served: the server on a dedicated thread of the scheduler, the service
//! loop on the thread of the facade, until the server ends; then the stop, in its order.

use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock};

use t3dd_base::TrackId;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_tasks::DedicatedSpec;

use super::ServedBy;
use crate::boot::{MainTrackHolder, RunningHost};
use crate::service_only::LoopWaker;
use crate::stop::{StopReport, stop};

/// The name of the thread the server runs on.
const SERVER_THREAD: &str = "t3dd-host-server";

/// A server of the host: it receives what it serves with, and returns when it ends.
pub type Serve = Box<dyn FnOnce(ServedBy) -> std::io::Result<()> + Send>;

/// The end of the server, as the facade waits for it.
struct ServerEnd {
    /// What it returned, once it ended.
    outcome: OnceLock<std::io::Result<()>>,
    /// What wakes the loop.
    waker: Arc<LoopWaker>,
}

impl ServerEnd {
    /// Says the server ended with `outcome`, and wakes the loop.
    fn end(&self, outcome: std::io::Result<()>) {
        let _first = self.outcome.set(outcome);
        self.waker.wake();
    }
}

/// Says the server unwound when dropped by a panic before it returned: the loop never waits
/// for it in vain. Dropped without a panic and without an end (the body of a thread that did
/// not start), it says nothing: the refusal of the start is said instead.
struct EndsOnDrop(Arc<ServerEnd>);

impl Drop for EndsOnDrop {
    fn drop(&mut self) {
        if std::thread::panicking() && self.0.outcome.get().is_none() {
            self.0
                .end(Err(std::io::Error::other("the server of the host unwound")));
        }
    }
}

impl RunningHost {
    /// Runs `serve` on a dedicated thread of the role `Service` and the service loop on the
    /// calling thread, until `serve` returns; then stops in order.
    /// The status is a success when the server returned one.
    pub fn serve_without_track(self, serve: Serve) -> ExitCode {
        let (code, _report) = self.serve_and_report(serve);
        code
    }

    /// `serve_without_track`, and what the stop did.
    pub fn serve_and_report(self, serve: Serve) -> (ExitCode, StopReport) {
        let RunningHost {
            mut service_loop,
            grants,
            agent,
            sets,
            resolved,
            modules_on,
            threads,
            ..
        } = self;
        let state = Arc::clone(&service_loop.state);
        let main_track = service_loop.main_track_holder();
        let served = ServedBy {
            commands: Arc::clone(&service_loop.commands),
            main_track,
            // Nothing to give when the facade holds the track.
            opener_closed: AtomicBool::new(main_track == MainTrackHolder::Facade),
            track_opened: Arc::new(AtomicBool::new(false)),
            loop_waker: Arc::clone(service_loop.waker()),
            agent,
            scheduler: Arc::downgrade(&service_loop.scheduler),
            grants,
            sets,
            resolved,
            modules_on,
            state: Arc::clone(&state),
            threads: Arc::clone(&threads),
        };
        let end = Arc::new(ServerEnd {
            outcome: OnceLock::new(),
            waker: Arc::clone(service_loop.waker()),
        });
        let ending = EndsOnDrop(Arc::clone(&end));
        state.serving.store(true, Ordering::Release);
        let started = service_loop.scheduler.spawn_dedicated(
            DedicatedSpec::sleeping_service(SERVER_THREAD),
            Box::new(move |_context| {
                let ending = ending;
                let outcome = serve(served);
                ending.0.end(outcome);
            }),
        );
        match started {
            Ok(thread) => threads.locked().push(thread),
            Err(refused) => end.end(Err(std::io::Error::other(refused.to_string()))),
        }
        service_loop.run_until(&|_| end.outcome.get().is_some());
        state.serving.store(false, Ordering::Release);
        // A main track the program left open — its holder lives on, and did not close it —: closed
        // here, the calls of its queue answered `command.unavailable`; those its guard holds are
        // answered when its holder lets it go (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 68 point 6 (iv)). The stop never
        // waits for a boundary nobody plays.
        if main_track == MainTrackHolder::Program {
            let _closed = service_loop.commands.close_track(TrackId::MAIN);
        }
        let (report, stopped_by) = stop(service_loop, &threads);
        // A server that failed says why, whatever ended the host: a panic read by the stop
        // leaves that first cause said all the same, and a stop asked has its line written too,
        // its exit code staying the one of the stop asked (`Asked`).
        let outcome = end.outcome.get();
        if let Some(Err(why)) = outcome {
            t3dd_base::say_error!("error: the server of the host stopped: {why}");
        }
        // What ended the loop, or a panic read by the stop, decides the code: a stop asked ends
        // in success, whatever the server gives back as it stops; a stop on a panic in failure;
        // the end of the server by what it gave back.
        let code = match (stopped_by, outcome) {
            (Some(cause), _) => cause.exit_code(),
            (None, Some(Ok(()))) => ExitCode::SUCCESS,
            (None, _) => ExitCode::FAILURE,
        };
        (code, report)
    }
}
