//! A storage of the tests that looks at what it is asked, or answers in its place, before it gives
//! it to the storage in memory it wraps: what each watching storage of the tests sees is its spy,
//! the relay of every method of the backend is written once.

use std::sync::Arc;

use crate::persist::{
    MemoryStorage, PendingNames, StorageBackend, StorageError, StorageLock, StorageOp, StoragePath,
    StorageResult, StorageStart, StorageTicket, StorageWake,
};

/// A lock asked of a spied storage.
pub(crate) enum LockAsked<'a> {
    /// A try of the lock of `path` (`try_lock`).
    Try(&'a StoragePath),
    /// A write of `path` under its lock, synced when `sync` (`write_locked`).
    Write { path: &'a StoragePath, sync: bool },
    /// A creation of `path` held by its lock, in at most `attempts` (`create_locked`).
    Create {
        path: &'a StoragePath,
        attempts: u32,
    },
}

/// What a spied storage looks at before the storage in memory is asked; by default nothing, every
/// operation given as it comes.
pub(crate) trait StorageSpy: Send + Sync {
    /// Before `op` begins on `storage`: the start that takes its place, or `None` to begin it.
    fn begin(&self, _storage: &MemoryStorage, _op: &StorageOp<'_>) -> Option<StorageStart> {
        None
    }

    /// Before a lock reaches the storage: a refusal in its place, or `Ok` to ask it.
    fn lock(&self, _asked: LockAsked<'_>) -> Result<(), StorageError> {
        Ok(())
    }
}

/// The storage in memory `inner`, each operation shown first to `spy`.
pub(crate) struct Spied<S> {
    pub(crate) inner: Arc<MemoryStorage>,
    pub(crate) spy: S,
}

impl<S: StorageSpy> StorageBackend for Spied<S> {
    fn begin(&self, op: StorageOp<'_>, wake: StorageWake) -> StorageStart {
        match self.spy.begin(&self.inner, &op) {
            Some(start) => start,
            None => self.inner.begin(op, wake),
        }
    }

    fn take(&self, ticket: StorageTicket) -> Option<StorageResult> {
        self.inner.take(ticket)
    }

    fn woken(&self, out: &mut dyn FnMut(StorageWake)) {
        self.inner.woken(out);
    }

    fn answers_at_once(&self) -> bool {
        self.inner.answers_at_once()
    }

    fn holds_root(&self, root: crate::persist::StorageRoot) -> bool {
        self.inner.holds_root(root)
    }

    fn link_out_of_project(&self, path: &StoragePath) -> Result<Option<String>, StorageError> {
        self.inner.link_out_of_project(path)
    }

    fn try_lock(&self, path: &StoragePath) -> Result<Option<StorageLock>, StorageError> {
        self.spy.lock(LockAsked::Try(path))?;
        self.inner.try_lock(path)
    }

    fn write_locked(
        &self,
        path: &StoragePath,
        bytes: &[u8],
        sync: bool,
    ) -> Result<Option<StorageLock>, StorageError> {
        self.spy.lock(LockAsked::Write { path, sync })?;
        self.inner.write_locked(path, bytes, sync)
    }

    fn create_locked(
        &self,
        path: &StoragePath,
        attempts: u32,
    ) -> Result<StorageLock, StorageError> {
        self.spy.lock(LockAsked::Create { path, attempts })?;
        self.inner.create_locked(path, attempts)
    }

    fn pending_names(&self) -> Option<&PendingNames> {
        self.inner.pending_names()
    }
}
