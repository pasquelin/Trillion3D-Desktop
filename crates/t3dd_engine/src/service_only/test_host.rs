//! A host of a unit test: its files in memory, its own, so that nothing of the person running the
//! tests is read or written and no test leaves its storage to another; one host at a time in the
//! process, the hosts sharing the globals of the foundation.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use t3dd_base::{HostKind, HostProfile};
use t3dd_command::persist::{PendingNames, StorageLock};
use t3dd_command::{
    MemoryStorage, StorageBackend, StorageError, StorageOp, StoragePath, StorageResult,
    StorageRoot, StorageStart, StorageTicket, StorageWake,
};

use crate::boot::{HostLaunch, RunningHost, start_on};

/// Never two hosts together.
pub(crate) static ONE_AT_A_TIME: Mutex<()> = Mutex::new(());

/// A host of a unit test, alone in the process while it lives. Its fields drop in their order:
/// the host first, the hold on the process last, a test that fails included.
pub(crate) struct TestHost {
    /// The host.
    pub(crate) host: RunningHost,
    /// Its files, which the test may make answer later or fail.
    pub(crate) files: Arc<MemoryStorage>,
    /// The hold on the process.
    _alone: MutexGuard<'static, ()>,
}

thread_local! {
    /// The files of the host the test of this thread starts.
    static FILES: RefCell<Option<Arc<MemoryStorage>>> = const { RefCell::new(None) };
}

/// The storage of the host of a test: its files in memory, shared by the reader of the start
/// and the registry of commands.
struct Shared(Arc<MemoryStorage>);

impl StorageBackend for Shared {
    fn begin(&self, op: StorageOp<'_>, wake: StorageWake) -> StorageStart {
        self.0.begin(op, wake)
    }
    fn take(&self, ticket: StorageTicket) -> Option<StorageResult> {
        self.0.take(ticket)
    }
    fn woken(&self, out: &mut dyn FnMut(StorageWake)) {
        self.0.woken(out);
    }
    fn answers_at_once(&self) -> bool {
        self.0.answers_at_once()
    }
    fn try_lock(&self, path: &StoragePath) -> Result<Option<StorageLock>, StorageError> {
        self.0.try_lock(path)
    }
    fn write_locked(
        &self,
        path: &StoragePath,
        bytes: &[u8],
        sync: bool,
    ) -> Result<Option<StorageLock>, StorageError> {
        self.0.write_locked(path, bytes, sync)
    }
    fn create_locked(
        &self,
        path: &StoragePath,
        attempts: u32,
    ) -> Result<StorageLock, StorageError> {
        self.0.create_locked(path, attempts)
    }
    fn pending_names(&self) -> Option<&PendingNames> {
        self.0.pending_names()
    }
}

/// The storage of the host of the test of this thread, on any roots.
fn files_of_the_test(_roots: Vec<(StorageRoot, PathBuf)>) -> Box<dyn StorageBackend> {
    let files = FILES
        .with(|files| files.borrow().clone())
        .unwrap_or_default();
    Box::new(Shared(files))
}

/// A host of the kind `tool` on a project in memory, its three folders of the user given, with
/// `more` arguments; the reading of the pressure off unless `more` turns it on. It waits for
/// the host of another test to end.
pub(crate) fn host(more: &[&str]) -> TestHost {
    let alone = ONE_AT_A_TIME.lock().unwrap_or_else(PoisonError::into_inner);
    let files = Arc::new(MemoryStorage::new());
    FILES.with(|held| *held.borrow_mut() = Some(Arc::clone(&files)));
    let folder = |name: &str| format!("--fact=os.user_{name}_dir=\"/t3dd-test/{name}\"");
    let mut arguments = vec![
        String::from("--project=/t3dd-test/project"),
        folder("config"),
        folder("data"),
        folder("cache"),
        String::from("--set=memory.pressure.poll_interval_ms=0"),
    ];
    arguments.extend(more.iter().map(|argument| (*argument).to_owned()));
    let launch = HostLaunch {
        kind: HostKind::Tool,
        profile: HostProfile::Headless,
        arguments,
        sets: &[],
    };
    match start_on(launch, files_of_the_test) {
        Ok(host) => TestHost {
            host,
            files,
            _alone: alone,
        },
        Err(error) => panic!("the host starts: {}", crate::error_text(&error)),
    }
}
