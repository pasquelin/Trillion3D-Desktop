//! What the threads of a transport did, counted for the tests: the rounds of each thread, the
//! lines passed, the steps of each tree in their order, the bytes of output read; and the lever
//! that makes the thread of the transport fall.

use core::sync::atomic::{AtomicBool, AtomicU64, AtomicUsize, Ordering};
use std::cell::RefCell;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use t3dd_base::sync::MutexThroughPoison;

/// A step of a tree, in its order.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum TreeStep {
    /// The last signal sent to its group, or its job terminated.
    Signalled,
    /// Its leader reaped, or the handle of its job given back.
    Reaped,
}

/// The counts of one transport.
#[derive(Default)]
pub(crate) struct Probe {
    /// The returns of the waits of the thread of the transport.
    pub(crate) transport_rounds: AtomicU64,
    /// The leaders the waiting thread took.
    pub(crate) waiter_rounds: AtomicU64,
    /// The pauses of the waiting thread before a frozen child is looked at again.
    pub(crate) looks_again: AtomicU64,
    /// The returns of the waits of the reading thread.
    pub(crate) reader_rounds: AtomicU64,
    /// The complete lines the reading thread passed.
    pub(crate) lines: AtomicU64,
    /// The calls and readings launched.
    pub(crate) launches: AtomicU64,
    /// The bytes of the standard output read, all calls together.
    pub(crate) output_bytes: AtomicUsize,
    /// The threads born at the last birth.
    pub(crate) threads: AtomicUsize,
    /// The steps of the trees, in their order, each with the number of the launch it follows.
    pub(crate) steps: Mutex<Vec<(u64, TreeStep)>>,
    /// The files of the outputs of the calls launched, in their order.
    pub(crate) outputs: Mutex<Vec<PathBuf>>,
    /// The thread of the transport falls after its next launch.
    pub(crate) fall: AtomicBool,
    /// The waiting thread falls at the next leader it is given.
    pub(crate) waiter_falls: AtomicBool,
    /// The thread of the transport falls at the next cancel it hears.
    pub(crate) fall_at_cancel: AtomicBool,
    /// The error stream of a child a test launched outside any job, handed to the transport in
    /// place of the stream of its next call.
    pub(crate) foreign: Mutex<Option<std::process::ChildStderr>>,
    /// A reading thread fallen is held before it says it is gone, until the thread of the
    /// transport lets it go (`release_gone`).
    pub(crate) hold_gone: AtomicBool,
    /// Woken once the reading thread held may go.
    gone_release: super::TrialWake,
    /// The reading thread ends at the next pipe it is given, as a fault of the system would end
    /// it.
    pub(crate) reader_falls: AtomicBool,
    /// The reading thread ends once the stream of its next call is done, before the next call is
    /// given to it.
    pub(crate) reader_falls_after_call: AtomicBool,
}

thread_local! {
    /// The probe of the transport made last on this thread: what a test takes after
    /// `provider_declaration`.
    static LAST: RefCell<Option<Arc<Probe>>> = const { RefCell::new(None) };
}

impl Probe {
    /// The probe of a transport made now, kept for the test of this thread.
    pub(crate) fn made() -> Arc<Self> {
        let probe = Arc::new(Self::default());
        LAST.with_borrow_mut(|last| *last = Some(Arc::clone(&probe)));
        probe
    }

    /// The probe of the transport made last on this thread.
    pub(crate) fn last() -> Option<Arc<Self>> {
        LAST.with_borrow(Clone::clone)
    }

    /// A return of the wait of the thread of the transport.
    pub(crate) fn transport_round(&self) {
        self.transport_rounds.fetch_add(1, Ordering::SeqCst);
    }

    /// A leader taken by the waiting thread.
    pub(crate) fn waiter_round(&self) {
        self.waiter_rounds.fetch_add(1, Ordering::SeqCst);
    }

    /// A pause before a frozen child is looked at again (never under Windows, which waits on the
    /// handle of the leader, without a pause).
    pub(crate) fn looked_again(&self) {
        self.looks_again.fetch_add(1, Ordering::SeqCst);
    }

    /// A return of the wait of the reading thread.
    pub(crate) fn reader_round(&self) {
        self.reader_rounds.fetch_add(1, Ordering::SeqCst);
    }

    /// A complete line passed.
    pub(crate) fn line_passed(&self) {
        self.lines.fetch_add(1, Ordering::SeqCst);
    }

    /// A launch: whether the thread of the transport falls now.
    pub(crate) fn launched(&self) -> bool {
        self.launches.fetch_add(1, Ordering::SeqCst);
        self.fall.swap(false, Ordering::SeqCst)
    }

    /// `bytes` of output read.
    pub(crate) fn output_read(&self, bytes: usize) {
        self.output_bytes.fetch_add(bytes, Ordering::SeqCst);
    }

    /// `count` threads born at a birth.
    pub(crate) fn threads_born(&self, count: usize) {
        self.threads.store(count, Ordering::SeqCst);
    }

    /// A step of a tree.
    pub(crate) fn step(&self, step: TreeStep) {
        let launch = Self::count(&self.launches);
        self.steps.locked().push((launch, step));
    }

    /// The file of the output of a call launched.
    pub(crate) fn output(&self, path: &Path) {
        self.outputs.locked().push(path.to_path_buf());
    }

    /// The files of the outputs of the calls launched so far.
    pub(crate) fn outputs(&self) -> Vec<PathBuf> {
        self.outputs.locked().clone()
    }

    /// The steps of the trees so far, in their order, each with the number of its launch.
    pub(crate) fn steps(&self) -> Vec<(u64, TreeStep)> {
        self.steps.locked().clone()
    }

    /// The error stream a test handed for the next call, taken.
    pub(crate) fn foreign_stream(&self) -> Option<std::process::ChildStderr> {
        self.foreign.locked().take()
    }

    /// Holds the reading thread that ends, when a test asks, until it is released, at most the
    /// limit of the tests.
    pub(crate) fn hold_until_released(&self) {
        if !self.hold_gone.swap(false, Ordering::SeqCst) {
            return;
        }
        self.gone_release
            .wait_past(0, std::time::Instant::now() + super::TEST_WAIT_LIMIT);
    }

    /// Lets the reading thread held go: the thread of the transport is about to join it.
    pub(crate) fn release_gone(&self) {
        self.gone_release.wake();
    }

    /// A count.
    pub(crate) fn count(counter: &AtomicU64) -> u64 {
        counter.load(Ordering::SeqCst)
    }
}
