//! A host without a track served (docs/design/core.md amendment 25 points 7, 8 and 10): the
//! server on a dedicated thread of the scheduler, the service loop on the thread of the facade,
//! until the server ends; then the stop, in its order.

use std::process::ExitCode;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, OnceLock, PoisonError};

use t3dd_tasks::{CoreOccupancy, DedicatedRole, DedicatedSpec};

use super::ServedBy;
use crate::boot::RunningHost;
use crate::service_only::LoopWaker;
use crate::stop::{StopReport, stop};

/// The name of the thread the server runs on.
const SERVER_THREAD: &str = "t3dd-host-server";

/// A server of the host: it receives what it serves with, and returns when it ends.
pub type Serve = Box<dyn FnOnce(ServedBy) -> std::io::Result<()> + Send>;

/// The end of the server, as the facade waits for it.
struct ServerEnd {
    /// Whether it ended.
    ended: AtomicBool,
    /// What it returned.
    outcome: OnceLock<std::io::Result<()>>,
    /// What wakes the loop.
    waker: Arc<LoopWaker>,
}

impl ServerEnd {
    /// Says the server ended with `outcome`, and wakes the loop.
    fn end(&self, outcome: std::io::Result<()>) {
        let _first = self.outcome.set(outcome);
        self.ended.store(true, Ordering::Release);
        self.waker.wake();
    }
}

/// Says the server ended when dropped, whether it returned or unwound: the loop never waits for
/// it in vain.
struct EndsOnDrop(Arc<ServerEnd>);

impl Drop for EndsOnDrop {
    fn drop(&mut self) {
        if !self.0.ended.load(Ordering::Acquire) {
            self.0
                .end(Err(std::io::Error::other("the server of the host unwound")));
        }
    }
}

impl RunningHost {
    /// Runs `serve` on a dedicated thread of the role `Service` and the service loop on the
    /// calling thread, until `serve` returns; then stops in order (docs/design/core.md
    /// amendment 25 point 10). The status is a success when the server returned one.
    pub fn serve_without_track(self, serve: Serve) -> ExitCode {
        let (code, _report) = self.serve_and_report(serve);
        code
    }

    /// `serve_without_track`, and what the stop did.
    pub fn serve_and_report(self, serve: Serve) -> (ExitCode, StopReport) {
        let RunningHost {
            mut service_loop,
            grants,
            sets,
            resolved,
            threads,
            ..
        } = self;
        let state = Arc::clone(&service_loop.state);
        let served = ServedBy {
            commands: Arc::clone(&service_loop.commands),
            scheduler: Arc::downgrade(&service_loop.scheduler),
            grants,
            sets,
            resolved,
            state: Arc::clone(&state),
            threads: Arc::clone(&threads),
        };
        let end = Arc::new(ServerEnd {
            ended: AtomicBool::new(false),
            outcome: OnceLock::new(),
            waker: Arc::clone(service_loop.waker()),
        });
        let ending = EndsOnDrop(Arc::clone(&end));
        let spec = DedicatedSpec {
            name: SERVER_THREAD,
            role: DedicatedRole::Service,
            class: None,
            stack_bytes: None,
            occupancy: CoreOccupancy::Sleeping,
        };
        state.serving.store(true, Ordering::Release);
        let started = service_loop.scheduler.spawn_dedicated(
            spec,
            Box::new(move |_context| {
                let ending = ending;
                let outcome = serve(served);
                ending.0.end(outcome);
            }),
        );
        match started {
            Ok(thread) => threads
                .lock()
                .unwrap_or_else(PoisonError::into_inner)
                .push(thread),
            Err(refused) => end.end(Err(std::io::Error::other(refused.to_string()))),
        }
        service_loop.run_until(&|_| end.ended.load(Ordering::Acquire));
        state.serving.store(false, Ordering::Release);
        let report = stop(service_loop, &threads);
        let code = match end.outcome.get() {
            Some(Ok(())) => ExitCode::SUCCESS,
            Some(Err(why)) => {
                eprintln!("error: the server of the host stopped: {why}");
                ExitCode::FAILURE
            }
            None => ExitCode::FAILURE,
        };
        (code, report)
    }
}
