//! What takes a job of the tool again after a while (docs/design/commandes.md, amendment of
//! `commandes-L6`, points 28 (e) and 29): a step that looks for something outside the engine (the
//! announcement of a host) sleeps between two looks (`JobCtx::sleep`) instead of holding a thread
//! of the scheduler, and is taken again by `Registry::resume_job`, which takes up a job kept
//! aside, asleep or paused, and leaves alone one that runs: a wake that comes while the step runs
//! changes nothing, and the next comes a turn later; none is lost for longer.
//!
//! One thread for the whole process, started at the first wake asked, serves every job that
//! sleeps so. It never keeps the registry between two wakes: each job is held by a weak
//! reference, taken for the call and let go before any wait. It is stopped and joined before the
//! server of the tool lets the registry go (`stop_and_join`), so that the last hold of the
//! registry, which stops the trees of the federated calls, is never on this thread.

use std::sync::{Arc, Condvar, Mutex, OnceLock, Weak};
use std::thread::JoinHandle;
use std::time::{Duration, Instant};

use t3dd_command::{JobId, Registry};

use crate::commands::locked;

/// Fixed (format): the name of the thread that takes the jobs of the tool again.
const THREAD_NAME: &str = "t3dd-cli-step-waker";

/// A job to take again: its registry, held weakly, and when.
struct Asleep {
    number: u64,
    registry: Weak<Registry>,
    job: JobId,
    every: Duration,
    due: Instant,
}

/// The jobs to take again, and whether the service stops.
#[derive(Default)]
struct Wakes {
    asleep: Vec<Asleep>,
    next: u64,
    stopped: bool,
}

/// The service of the wakes of a process: its jobs, and its one thread.
#[derive(Default)]
pub(crate) struct StepWakers {
    wakes: Mutex<Wakes>,
    told: Condvar,
    thread: Mutex<Option<JoinHandle<()>>>,
}

/// The service of the process.
pub(crate) fn process_wakers() -> &'static Arc<StepWakers> {
    static WAKERS: OnceLock<Arc<StepWakers>> = OnceLock::new();
    WAKERS.get_or_init(Arc::default)
}

impl StepWakers {
    /// Takes the job `job` of `registry` again every `every`, while the returned handle lives.
    ///
    /// # Errors
    ///
    /// The service stopped (the tool stops), or its thread could not be started.
    pub(crate) fn wake(
        self: &Arc<Self>,
        registry: Weak<Registry>,
        job: JobId,
        every: Duration,
    ) -> std::io::Result<StepWaker> {
        let mut wakes = locked(&self.wakes);
        if wakes.stopped {
            return Err(std::io::Error::other(
                "the tool stops: no job is taken again",
            ));
        }
        let mut thread = locked(&self.thread);
        if thread.is_none() {
            let service = Arc::clone(self);
            *thread = Some(
                std::thread::Builder::new()
                    .name(THREAD_NAME.to_owned())
                    .spawn(move || service.serve())?,
            );
        }
        drop(thread);
        let number = wakes.next;
        wakes.next = wakes.next.wrapping_add(1);
        wakes.asleep.push(Asleep {
            number,
            registry,
            job,
            every,
            due: Instant::now() + every,
        });
        drop(wakes);
        self.told.notify_all();
        Ok(StepWaker {
            service: Arc::clone(self),
            number,
        })
    }

    /// The thread: each job due taken again, the registry held for that call alone; then a wait
    /// until the next due, a new job, or the stop.
    fn serve(&self) {
        let mut due = Vec::new();
        let mut wakes = locked(&self.wakes);
        loop {
            if wakes.stopped {
                return;
            }
            let now = Instant::now();
            for asleep in wakes.asleep.iter_mut().filter(|asleep| asleep.due <= now) {
                due.push((asleep.registry.clone(), asleep.job));
                asleep.due = now + asleep.every;
            }
            if due.is_empty() {
                let next = wakes.asleep.iter().map(|asleep| asleep.due).min();
                wakes = match next {
                    Some(next) => {
                        let wait = next.saturating_duration_since(now);
                        self.told
                            .wait_timeout(wakes, wait)
                            .map(|(wakes, _)| wakes)
                            .unwrap_or_else(|fallen| fallen.into_inner().0)
                    }
                    None => self
                        .told
                        .wait(wakes)
                        .unwrap_or_else(std::sync::PoisonError::into_inner),
                };
                continue;
            }
            drop(wakes);
            for (registry, job) in due.drain(..) {
                // Taken for the call, let go before any wait. A job that runs is left alone.
                if let Some(registry) = registry.upgrade() {
                    let _taken = registry.resume_job(job);
                }
            }
            wakes = locked(&self.wakes);
        }
    }

    /// Stops the service and joins its thread: no job is taken again after, and none is asked.
    /// Called before the server of the tool lets the registry go.
    pub(crate) fn stop_and_join(&self) {
        locked(&self.wakes).stopped = true;
        self.told.notify_all();
        let thread = locked(&self.thread).take();
        if let Some(thread) = thread {
            let _joined = thread.join();
        }
    }
}

/// A job taken again while this lives.
pub(crate) struct StepWaker {
    service: Arc<StepWakers>,
    number: u64,
}

impl Drop for StepWaker {
    fn drop(&mut self) {
        locked(&self.service.wakes)
            .asleep
            .retain(|asleep| asleep.number != self.number);
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::{Outcome, TEST_WAIT_LIMIT, until_within};
    use t3dd_command::test_support::{HeldJobs, call_now, local_person, test_registry};
    use t3dd_command::{CallRequest, JobState};

    use super::*;

    /// How many steps the job of the tests made.
    static NAPS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    /// A job of the tests that sleeps after its first step, and ends at its second.
    #[t3dd_command::command_set]
    mod nap_commands {
        use t3dd_command::{CommandError, JobCtx, JobStep, NoArgs, NoResult};

        /// Sleep once, then end.
        #[command(name = "session.nap.run", effect = control, phase = background,
                  scope = global, example(args = "{}"))]
        fn nap_run(
            _args: &NoArgs,
            _out: &mut NoResult,
            ctx: &mut JobCtx<'_>,
        ) -> Result<JobStep, CommandError> {
            if super::NAPS.fetch_add(1, std::sync::atomic::Ordering::AcqRel) == 0 {
                ctx.sleep();
                return Ok(JobStep::Continue);
            }
            Ok(JobStep::Done)
        }

        /// What `session.nap.run` would do: nothing.
        #[plan]
        fn nap_run_plan(
            _args: &NoArgs,
            _ctx: &t3dd_command::ObserveCtx<'_>,
        ) -> Result<t3dd_command::Plan, CommandError> {
            Ok(t3dd_command::Plan::default())
        }
    }

    /// A job that sleeps between two looks is taken again by the service, and ends; the service
    /// holds the registry for no longer than a call; stopped, its thread is joined, and no wake is
    /// asked after.
    #[test]
    fn a_sleeping_job_is_taken_again_then_the_service_stops() -> Outcome {
        let registry = Arc::new(test_registry(
            &[&t3dd_command::CORE_SET, &nap_commands::SET],
            Vec::new(),
        )?);
        let jobs = Arc::new(HeldJobs::default());
        registry.set_runner(Box::new(Arc::clone(&jobs)));
        let envelope = call_now(
            &registry,
            &mut local_person(false),
            CallRequest::json("session.nap.run", "{}"),
        );
        let job = envelope.job.ok_or("no job")?;
        assert_eq!(jobs.run_once(&registry), 1);
        assert_eq!(jobs.held(), 0, "the job does not sleep");
        let service = Arc::new(StepWakers::default());
        let waker = service.wake(Arc::downgrade(&registry), job, Duration::from_millis(1))?;
        let taken = until_within(TEST_WAIT_LIMIT, Duration::from_millis(1), &mut || {
            jobs.held() > 0
        });
        assert!(taken, "the sleeping job is never taken again");
        while jobs.run_once(&registry) > 0 {}
        assert_eq!(
            registry.job_info(job).map(|info| info.state),
            Some(JobState::Finished)
        );
        drop(waker);
        // Between two calls, the registry is held by the test alone.
        let alone = until_within(TEST_WAIT_LIMIT, Duration::from_millis(1), &mut || {
            Arc::strong_count(&registry) == 1
        });
        assert!(alone, "the service keeps the registry");
        service.stop_and_join();
        assert!(
            locked(&service.thread).is_none(),
            "the thread is not joined"
        );
        assert!(
            service
                .wake(Arc::downgrade(&registry), job, Duration::from_millis(1))
                .is_err(),
            "a wake is asked after the stop"
        );
        Ok(())
    }
}
