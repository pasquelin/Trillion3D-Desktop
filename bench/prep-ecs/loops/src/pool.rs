//! Persistent workers, created once and fed by a queue: the form of the scheduler that the
//! witness T1-B serves (tasks `'static`, no scope that lends). A task is shared by every
//! worker through one `Arc`; dispatching it clones that `Arc` (an atomic increment, no
//! allocation), each worker runs it with its rank, and the caller waits for every worker.

use crate::class::Tally;
use std::ops::Deref;
use std::sync::Arc;
use std::sync::mpsc::{Receiver, SyncSender, sync_channel};
use std::thread::JoinHandle;

/// A value alone on its line of cache: two values written by two workers never share a line.
/// 128 bytes, the line the reference machine reports (`hw.cachelinesize`); a multiple of 64,
/// it covers the lines of 64 bytes of other machines too (two of them). Written here, not
/// read on the machine: an alignment is known when the code is compiled (`repr(align)` takes
/// a constant), before any launch can read the machine.
#[repr(align(128))]
pub struct CacheLine<T>(pub T);

impl<T> Deref for CacheLine<T> {
    type Target = T;
    fn deref(&self) -> &T {
        &self.0
    }
}

/// A task every worker runs once per dispatch, with its rank and the number of workers.
pub trait Task: Send + Sync {
    fn run(&self, worker: usize, workers: usize);
}

pub struct Pool {
    senders: Vec<SyncSender<Arc<dyn Task>>>,
    done: Receiver<()>,
    threads: Vec<JoinHandle<()>>,
}

impl Pool {
    /// `workers` threads, each waiting on its own queue of one task; each poses the class of
    /// `classes` at its start and reads it back (A7), when given.
    pub fn new(workers: usize, classes: Option<Arc<Tally>>) -> Result<Pool, String> {
        let (done_tx, done) = sync_channel(workers.max(1));
        let mut senders = Vec::with_capacity(workers);
        let mut threads = Vec::with_capacity(workers);
        for rank in 0..workers {
            let (tx, rx) = sync_channel::<Arc<dyn Task>>(1);
            let done_tx = done_tx.clone();
            let classes = classes.clone();
            let thread = std::thread::Builder::new()
                .name(format!("prep-ecs-worker-{rank}"))
                .spawn(move || {
                    if let Some(classes) = classes {
                        classes.pose_and_read();
                    }
                    while let Ok(task) = rx.recv() {
                        task.run(rank, workers);
                        // Released before the caller is told, so that it holds the only
                        // reference once every worker has answered.
                        drop(task);
                        if done_tx.send(()).is_err() {
                            break;
                        }
                    }
                })
                .map_err(|e| format!("cannot start a worker: {e}"))?;
            senders.push(tx);
            threads.push(thread);
        }
        Ok(Pool {
            senders,
            done,
            threads,
        })
    }

    /// Runs `task` on every worker and waits for all of them; false if a worker is gone.
    pub fn run(&self, task: &Arc<dyn Task>) -> bool {
        for sender in &self.senders {
            if sender.send(Arc::clone(task)).is_err() {
                return false;
            }
        }
        (0..self.senders.len()).all(|_| self.done.recv().is_ok())
    }
}

impl Drop for Pool {
    fn drop(&mut self) {
        // Closing the queues ends the workers' loops.
        self.senders.clear();
        for thread in self.threads.drain(..) {
            let _ = thread.join();
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicUsize, Ordering};

    struct Count(AtomicUsize, AtomicUsize);
    impl Task for Count {
        fn run(&self, worker: usize, workers: usize) {
            self.0.fetch_add(1, Ordering::Relaxed);
            self.1.fetch_add(worker + workers, Ordering::Relaxed);
        }
    }

    #[test]
    fn a_value_on_its_line_fills_it() {
        assert_eq!(align_of::<CacheLine<u8>>(), 128);
        assert_eq!(size_of::<CacheLine<[u8; 80]>>(), 128);
    }

    #[test]
    fn every_worker_runs_each_task_once() {
        let pool = Pool::new(4, None);
        assert!(pool.is_ok());
        let Ok(pool) = pool else { return };
        let count = Arc::new(Count(AtomicUsize::new(0), AtomicUsize::new(0)));
        let task: Arc<dyn Task> = count.clone();
        assert!(pool.run(&task));
        assert!(pool.run(&task));
        assert_eq!(count.0.load(Ordering::Relaxed), 8);
        assert_eq!(count.1.load(Ordering::Relaxed), 2 * (6 + 16));
        drop(task);
        assert_eq!(Arc::strong_count(&count), 1);
    }
}
