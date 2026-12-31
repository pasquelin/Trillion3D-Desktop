//! The thread of the file of the journal, beside a conductor: made the first time the journal has a
//! file (`journal.file`), it writes the file (`t3dd_journal::serve_file`), so that a slow disk never
//! holds the drain, which the conductor plays itself without a worker of service. Without a file,
//! no thread is made. A thread refused leaves the file to the drains.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, channel};
use std::sync::{Arc, Mutex, Weak};

use t3dd_base::NanoDuration;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_settings::SettingsRegistry;
use t3dd_tasks::{DedicatedSpec, DedicatedThread, Scheduler};

use crate::settings::foundation::StopSettings;
use crate::settings::resolved;

/// Fixed (structure): the name of the thread, as `task.thread.list` shows it.
pub(super) const JOURNAL_FILE_THREAD: &str = "journal-file";

/// Whether the journal of a host with a conductor writes a file, and the thread that writes it.
pub(crate) struct JournalFile {
    held: AtomicBool,
    scheduler: Weak<Scheduler>,
    thread: Mutex<Option<FileThread>>,
    /// What the stop waits for the thread at least, whatever the files of the player left of its
    /// due (`engine.stop.last_drain_ms`): its last records say how the stop went.
    last_drain: NanoDuration,
}

/// The thread, once made.
struct FileThread {
    thread: DedicatedThread,
    /// Nothing is ever sent: it falls as the body ends.
    ended: Receiver<()>,
}

impl JournalFile {
    /// The file of the journal of a host that starts on `scheduler`, which has one when `held`.
    pub(super) fn new(held: bool, scheduler: &Arc<Scheduler>, registry: &SettingsRegistry) -> Self {
        let last_drain = resolved::<StopSettings>(registry, StopSettings::DECL).last_drain_ms;
        let file = Self {
            held: AtomicBool::new(false),
            scheduler: Arc::downgrade(scheduler),
            thread: Mutex::new(None),
            last_drain: NanoDuration::from_millis(u64::from(last_drain)),
        };
        file.follow(held);
        file
    }

    /// The journal has a file (`held`), or none any more: its thread made the first time. It is
    /// kept, asleep, once the file is gone.
    pub(super) fn follow(&self, held: bool) {
        // Relaxed: read by the stop, once every lot is back.
        self.held.store(held, Ordering::Relaxed);
        if !held {
            return;
        }
        let mut thread = self.thread.locked();
        if thread.is_some() {
            return;
        }
        let Some(scheduler) = self.scheduler.upgrade() else {
            return;
        };
        let (alive, ended) = channel::<()>();
        let made = scheduler.spawn_dedicated(
            DedicatedSpec::sleeping_service(JOURNAL_FILE_THREAD),
            Box::new(move |context| {
                let _alive = alive;
                let _served = t3dd_journal::serve_file(&|| context.should_stop());
            }),
        );
        match made {
            Ok(made) => {
                *thread = Some(FileThread {
                    thread: made,
                    ended,
                });
            }
            Err(refused) => t3dd_journal::journal!(
                warn,
                crate::CHANNEL,
                "the file of the journal has no thread of its own, a slow disk may delay an image: {}",
                refused.to_string()
            ),
        }
    }

    /// Whether the journal writes a file, which the stop closes.
    pub(super) fn held(&self) -> bool {
        self.held.load(Ordering::Relaxed)
    }

    /// Ends the thread, all its records written, and gives the file back to the drains: waits for it
    /// `left`, and `engine.stop.last_drain_ms` at least. A disk that still holds it then keeps the
    /// file: `close_journal_file` says so.
    pub(super) fn end(&self, left: NanoDuration) {
        let Some(file) = self.thread.locked().take() else {
            return;
        };
        file.thread.request_stop();
        let _served = t3dd_journal::wake_file_thread();
        let most = core::time::Duration::from_nanos(left.0.max(self.last_drain.0));
        // Held, it ends on its own once its disk lets it go.
        let _held = file.ended.recv_timeout(most) == Err(RecvTimeoutError::Timeout);
    }
}

impl Drop for JournalFile {
    /// A start refused, or a panic of the thread of the conductor: its last records are written
    /// before whoever closes the file then, or the end of the process, comes.
    fn drop(&mut self) {
        self.end(NanoDuration(0));
    }
}
