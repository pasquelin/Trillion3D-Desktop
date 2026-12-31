//! The one-shot launches under Windows
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/023-core-transport-par-processus.md`
//! point 17): one thread, `tool-runs-wait`, carries a runtime of `tokio` on one thread. It launches
//! each program in a job of its own (`process-wrap`, its `JobObject` and `KillOnDrop` over
//! `tokio`), nested in the job of the caller when it has one; it waits for the leader alone, by the
//! `Child` of `tokio` (the wait of the pool of threads of the system on its handle, no thread of
//! ours, no poll), then terminates the job, so that a grandchild left by a leader that ended
//! normally is stopped. The wait of the whole job that `process-wrap` offers is never called: it
//! looks at the job at an interval. The deadline and the cancel are awaited with the end; the end
//! is kept and the caller woken.

use core::future::Future;
use core::pin::Pin;
use core::task::Poll;
use std::any::Any;
use std::io;
use std::process::{Command, ExitStatus};
use std::sync::{Arc, Mutex};
use std::thread::{self, JoinHandle};
use std::time::Instant;

use process_wrap::tokio::{ChildWrapper, CommandWrap, JobObject, JobObjectChild, KillOnDrop};
use t3dd_base::sync::MutexThroughPoison;
use tokio::runtime::Runtime;
use tokio::sync::{mpsc, oneshot};

use super::{
    OutputFiles, RunDeadline, Shared, StopAsk, ToolRunEnd, ToolRunId, WAIT_THREAD, launch_refused,
};

/// A launch in flight: the lane that stops it.
pub(crate) struct Run {
    /// Sends the stop to the task of the launch; taken by the first stop.
    stop: Option<oneshot::Sender<()>>,
}

/// The waiting side under Windows, born at the first launch.
#[derive(Default)]
pub(crate) struct Backend {
    /// The lane to the thread and the thread, once born.
    born: Mutex<Option<Born>>,
}

/// What is born at the first launch.
struct Born {
    /// The lane of the launches to the thread.
    requests: mpsc::UnboundedSender<Request>,
    /// The thread of the runtime.
    thread: JoinHandle<()>,
}

/// A launch handed to the thread.
struct Request {
    /// Its handle.
    run: ToolRunId,
    /// Its command.
    command: Command,
    /// Its deadline.
    deadline: Option<RunDeadline>,
    /// The output files it made, removed when it is refused.
    outputs: OutputFiles,
    /// Its stop, sent by `cancel` or by the destruction, even before it is launched.
    stopped: oneshot::Receiver<()>,
}

/// How the wait of a leader ended.
enum Race {
    /// The leader ended by itself.
    Ended(io::Result<ExitStatus>),
    /// The deadline passed.
    TimedOut(RunDeadline),
    /// A stop came: `cancel`, or the destruction.
    Stopped,
}

impl Backend {
    /// Hands `command` to the thread, born first; the launch is in the table before it returns,
    /// so that a cancel that follows reaches it. A launch refused removes the output files it made
    /// (`outputs`).
    pub(crate) fn start(
        &self,
        shared: &Arc<Shared>,
        run: ToolRunId,
        command: Command,
        outputs: OutputFiles,
        deadline: Option<RunDeadline>,
    ) {
        let requests = {
            let mut born = self.born.locked();
            match &mut *born {
                Some(born) => Ok(born.requests.clone()),
                None => bear(shared).map(|new| born.insert(new).requests.clone()),
            }
        };
        let requests = match requests {
            Ok(requests) => requests,
            Err(error) => {
                // The command holds the files open: closed first, so that their removal frees their
                // name and their room at once, on every system and file system (a file removed
                // while open lives on until its last handle closes).
                drop(command);
                outputs.remove();
                shared.end_now(run, ToolRunEnd::wait_not_made(&error));
                return;
            }
        };
        let (stop, stopped) = oneshot::channel();
        shared.table.locked().hold(run, Run { stop: Some(stop) });
        if let Err(unsent) = requests.send(Request {
            run,
            command,
            deadline,
            outputs,
            stopped,
        }) {
            let Request {
                command, outputs, ..
            } = unsent.0;
            drop(command);
            outputs.remove();
            not_launched(shared, run, "the thread of the ends is gone");
        }
    }

    /// Nothing under Windows: the console gives the event to the child already.
    pub(crate) fn ask_stop(&self, _shared: &Shared, _run: ToolRunId, _ask: StopAsk) -> bool {
        false
    }

    /// Stops the whole job of `run`; its end is `Cancelled`.
    pub(crate) fn cancel(&self, shared: &Shared, run: ToolRunId) {
        let stop = shared
            .table
            .locked()
            .run_mut(run)
            .and_then(|live| live.stop.take());
        if let Some(stop) = stop {
            // A task that ended already has no one to stop.
            let _sent = stop.send(());
        }
    }

    /// Stops every launch in flight, closes the lane, and joins the thread, which waits for
    /// the end of each task first; not on that thread itself (`is_own`), which does so once the wake
    /// returns.
    pub(crate) fn close(&self, shared: &Shared) {
        let stops: Vec<oneshot::Sender<()>> = shared
            .table
            .locked()
            .runs_mut()
            .filter_map(|(_, live)| live.stop.take())
            .collect();
        for stop in stops {
            let _sent = stop.send(());
        }
        let born = self.born.locked().take();
        if let Some(Born { requests, thread }) = born {
            drop(requests);
            if !super::is_own(&thread) {
                let _joined = thread.join();
            }
        }
    }
}

/// Bears the thread of the runtime. The runtime makes no thread of its own: the wait of a leader
/// is the one of the system, and nothing here asks its pool of blocking threads (the tests count
/// each thread it would make).
fn bear(shared: &Arc<Shared>) -> io::Result<Born> {
    let mut builder = tokio::runtime::Builder::new_current_thread();
    builder.enable_all();
    #[cfg(test)]
    {
        let shared = Arc::clone(shared);
        builder.on_thread_start(move || shared.probe.runtime_thread_born());
    }
    let runtime = builder.build()?;
    let (requests, received) = mpsc::unbounded_channel();
    let shared = Arc::clone(shared);
    let thread = thread::Builder::new()
        .name(WAIT_THREAD.to_owned())
        .spawn(move || serve(&shared, &runtime, received))?;
    Ok(Born { requests, thread })
}

/// The life of the thread: launches each request, then, once the lane is closed, waits for the end
/// of every task.
fn serve(shared: &Arc<Shared>, runtime: &Runtime, mut received: mpsc::UnboundedReceiver<Request>) {
    #[cfg(test)]
    shared.probe.wait_thread_born();
    runtime.block_on(async {
        let mut tasks = tokio::task::JoinSet::new();
        while let Some(request) = received.recv().await {
            // The tasks ended let go, without a walk of those in flight.
            while tasks.try_join_next().is_some() {}
            launch(shared, request, &mut tasks);
        }
        // A task that fell has dropped its child: its job closed, its tree stopped.
        while tasks.join_next().await.is_some() {}
    });
}

/// Launches `request` in a job of its own, and the task that waits for its end in `tasks`; when
/// nothing was launched, its end kept and its output files removed.
fn launch(shared: &Arc<Shared>, request: Request, tasks: &mut tokio::task::JoinSet<()>) {
    let Request {
        run,
        command,
        deadline,
        outputs,
        stopped,
    } = request;
    if shared.table.locked().closing {
        drop(command);
        outputs.remove();
        not_launched(shared, run, "the launches are closing");
        return;
    }
    let program = command.get_program().to_owned();
    let mut wrapped = CommandWrap::from(tokio::process::Command::from(command));
    wrapped.wrap(KillOnDrop).wrap(JobObject);
    let child = match wrapped.spawn() {
        Ok(child) => child,
        Err(error) => {
            drop(wrapped);
            outputs.remove();
            shared.end_now(
                run,
                ToolRunEnd::NotLaunched {
                    reason: launch_refused(&program, &error),
                },
            );
            return;
        }
    };
    if !(child.as_ref() as &dyn Any).is::<JobObjectChild>() {
        // Without a job, nothing runs: dropped, the child is killed (`KillOnDrop`).
        drop(child);
        drop(wrapped);
        outputs.remove();
        not_launched(
            shared,
            run,
            "the program was launched outside a job object: its tree could not be stopped",
        );
        return;
    }
    let started = Instant::now();
    let shared = Arc::clone(shared);
    let _task = tasks.spawn(async move {
        let end = wait_run(child, started, deadline, stopped).await;
        shared.end_now(run, end);
    });
}

/// Ends the launch `run`, held in the table, with `reason`: nothing runs.
fn not_launched(shared: &Shared, run: ToolRunId, reason: &str) {
    shared.end_now(
        run,
        ToolRunEnd::NotLaunched {
            reason: reason.to_owned(),
        },
    );
}

/// Waits for the leader of `child` alone, its deadline and its stop together; then terminates its
/// job, even after a normal end; its end.
async fn wait_run(
    mut child: Box<dyn ChildWrapper>,
    started: Instant,
    deadline: Option<RunDeadline>,
    mut stopped: oneshot::Receiver<()>,
) -> ToolRunEnd {
    let race = {
        let mut leader = child.inner_mut().wait();
        let mut sleep =
            deadline.map(|deadline| (Box::pin(tokio::time::sleep(deadline.after)), deadline));
        core::future::poll_fn(|context| {
            if let Poll::Ready(status) = leader.as_mut().poll(context) {
                return Poll::Ready(Race::Ended(status));
            }
            if Pin::new(&mut stopped).poll(context).is_ready() {
                return Poll::Ready(Race::Stopped);
            }
            if let Some((sleep, deadline)) = sleep.as_mut()
                && sleep.as_mut().poll(context).is_ready()
            {
                return Poll::Ready(Race::TimedOut(*deadline));
            }
            Poll::Pending
        })
        .await
    };
    // The whole job, the leader and what it left: terminated (`TerminateJobObject`).
    if child.start_kill().is_err() {
        // The job not terminated: the leader at least, by its own handle.
        let _killed = child.inner_mut().start_kill();
    }
    let end = match race {
        Race::Ended(Ok(status)) => ToolRunEnd::Exited { status },
        Race::Ended(Err(error)) => ToolRunEnd::unreadable(&error),
        Race::TimedOut(deadline) => ToolRunEnd::timed_out(started.elapsed(), deadline),
        Race::Stopped => ToolRunEnd::Cancelled,
    };
    if !matches!(end, ToolRunEnd::Exited { .. }) {
        // The leader terminated with its job: its end awaited, so that none lives past its end.
        let _leader_ended = child.inner_mut().wait().await;
    }
    end
}
