//! The boundary between the engine and Metal: the one place where the engine calls the
//! graphics API of the Apple systems and their presentation layer.
//!
//! Work package P2. Design: `docs/design/gpu.md` (§10 and its appendix, the audit of each
//! native call; §14, lots `metal-pont-L1` and `metal-pont-L2`).
//!
//! A boundary crate wraps a library that is not Rust and offers a safe interface over it; no
//! logic of the engine lives here, and the crate uses no crate of the engine. Its one user is
//! the Metal backend of the engine, `t3dd_gpu_metal`, which stays in safe Rust.
//!
//! What the crate holds, and how it is held:
//!
//! - it owns every native object it creates; none leaves it, the caller only handles slots
//!   (rank, generation and device tag), and releasing a slot is the only way to free one
//!   ([`table`]);
//! - an object is given back to the system only once every queue has passed the value at
//!   which it may have been seen, and once no batch being encoded may still name it (the
//!   epochs and the retire counter, [`epoch`]);
//! - a readback slot is read only through a borrow that its writer's completion allows
//!   ([`readback`]);
//! - a native queue is submitted to only by the holder of its submission token, and the value
//!   a submission signals is given by the crate, never by the caller ([`queue`]).
//!
//! Every public function is safe. Each precondition of a native call is held by a type, by
//! ownership, or by a check of this crate, as the audit of the design writes it; what the
//! audit says is not held, or not verified, is written as such on the function.
//!
//! The code exists only on the Apple systems that have Metal; on every other system the
//! crate is empty.
//!
//! This first part holds the mechanisms made of atomics alone: device identities, epochs,
//! the metadata of the table of native objects, the states of the readback slots and the
//! submission tokens. None of them calls Metal, and none holds a native object yet.

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub mod device;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub mod epoch;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub mod queue;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub mod readback;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub mod table;

/// A refusal of the boundary: the call was not made, nothing native was touched.
///
/// Each refusal has a stable code, the one the engine reports.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum BridgeError {
    /// A value of another device was given to this one (`gpu.wrong_device`, invariant 7).
    WrongDevice,
    /// The slot's generation is not the live one: its object was released and the slot taken
    /// again (`gpu.stale_handle`, §3.12 point 7).
    StaleHandle,
    /// The object is already being retired (`gpu.already_retiring`, §3.12 point 7).
    AlreadyRetiring,
    /// The object is not live: retiring, or being released (`gpu.use_after_destroy`).
    NotLive,
    /// Every slot of the table is taken (`gpu.table_full`).
    TableFull,
    /// The process opened as many devices as a device tag can tell apart (§10 invariant 7).
    DeviceOpensExhausted,
    /// A size the caller gave is not one the boundary takes (`gpu.invalid_description`).
    InvalidDescription,
    /// The readback slot is borrowed, or written by a batch not yet done
    /// (`gpu.readback_in_use`, §3.13 transition 1).
    ReadbackInUse,
    /// The readback slot is in no state the call can act on (`gpu.readback_not_requested`).
    ReadbackNotRequested,
    /// The submission token of the queue is held by another submitter (`gpu.queue_busy`).
    QueueBusy,
    /// A queue index past the queues of the device (`gpu.unknown_queue`).
    UnknownQueue,
    /// A wait on a value its queue has not been submitted yet (`gpu.wait_not_submitted`).
    WaitNotSubmitted,
}

impl BridgeError {
    /// The stable code of the refusal.
    pub fn code(self) -> &'static str {
        match self {
            Self::WrongDevice => "gpu.wrong_device",
            Self::StaleHandle => "gpu.stale_handle",
            Self::AlreadyRetiring => "gpu.already_retiring",
            Self::NotLive => "gpu.use_after_destroy",
            Self::TableFull => "gpu.table_full",
            Self::DeviceOpensExhausted => "gpu.device_opens_exhausted",
            Self::InvalidDescription => "gpu.invalid_description",
            Self::ReadbackInUse => "gpu.readback_in_use",
            Self::ReadbackNotRequested => "gpu.readback_not_requested",
            Self::QueueBusy => "gpu.queue_busy",
            Self::UnknownQueue => "gpu.unknown_queue",
            Self::WaitNotSubmitted => "gpu.wait_not_submitted",
        }
    }
}

impl core::fmt::Display for BridgeError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for BridgeError {}

/// What the tests share: a result taken whole, or the test fails with what it held; a flag
/// raised when a thread of test ends, even by a failure, so that the threads waiting for it end
/// too rather than spin.
#[cfg(test)]
pub(crate) mod test_support {
    use core::sync::atomic::{AtomicBool, Ordering};

    /// Raises its flag when it dies, at the end of its thread or during a failure.
    pub(crate) struct RaiseOnDrop<'f>(pub(crate) &'f AtomicBool);

    impl Drop for RaiseOnDrop<'_> {
        fn drop(&mut self) {
            self.0.store(true, Ordering::Release);
        }
    }

    /// A value the test needs, or the failure of the test.
    pub(crate) trait Must<T> {
        /// The value, or a panic that shows what came instead.
        fn must(self) -> T;
    }

    impl<T, E: core::fmt::Debug> Must<T> for Result<T, E> {
        fn must(self) -> T {
            match self {
                Ok(value) => value,
                Err(error) => panic!("{error:?}"),
            }
        }
    }

    impl<T> Must<T> for Option<T> {
        fn must(self) -> T {
            match self {
                Some(value) => value,
                None => panic!("nothing where a value was needed"),
            }
        }
    }
}
