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
//!   ([`NativeSlot`]: rank, generation and device tag), and releasing a slot is the only way to
//!   free one;
//! - an object is given back to the system only once every queue has passed the value at
//!   which it may have been seen, and once no batch being encoded may still name it (the
//!   epochs and the retire counter);
//! - a readback slot is read only through a borrow that its writer's completion allows
//!   ([`MappedRead`]);
//! - a native queue is submitted to only by the holder of its submission token, and the value
//!   a submission signals is given by the crate, never by the caller.
//!
//! Every public function is safe. Each precondition of a native call is held by a type, by
//! ownership, or by a check of this crate, as the audit of the design writes it; what the
//! audit says is not held, or not verified, is written as such on the function.
//!
//! The code exists only on the Apple systems that have Metal; on every other system the
//! crate is empty.
//!
//! This lot (`metal-pont-L1`, first part) holds the device and its queues, the shared events and
//! their notifications, buffers, textures, heaps and placement, views and the table of resources,
//! the residency set, command pools and batches, the clearing pass and the copies, the readback
//! slots, the submission; the presentation layer comes with its second part.
//!
//! **Every `unsafe` of the crate** is a native call of the audit (its `// SAFETY:` names the line
//! P of the audit it rests on and what holds it), or a mark `Send` or `Sync` of the `unsafe` of
//! structure (P171 to P176; P174, the allocator of Metal 4, held by the mark P173 of the parts of a
//! batch, which own it), on a wrapper of ours, as small as can be. The table of the
//! native objects holds none (`arc-swap`).

#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
mod autorelease;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
mod cut;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
mod device;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
mod encode;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
mod epoch;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
mod event;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
mod memory;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
mod pool;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
mod queue;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
mod readback;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
mod residency;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
mod surface;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
mod table;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
mod times;
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
mod upload;

// The surface of the crate, the functions of F1 to F32 of the audit written so far, and the types
// they take and
// give; nothing else is public.
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub use cut::{Cut, PassStages};
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub use device::{
    AdapterInfo, AppleFamily, BridgeDevice, DeviceId, FloorVerdict, OpenOptions, OpenedDevice,
    adapters, kept_at_close, open,
};
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub use encode::{
    BufferCopy, BufferToTexture, ClearColor, CommandPool, NativeBatch, ReadSource, SpentBatch,
};
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub use epoch::{BatchKind, KeptObjects, KeptStale, KeptVerifyError, ServiceReport};
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub use event::{WakeOutcome, Watcher};
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub use memory::{
    BufferDesc, BufferUsage, HeapCreator, HeapDesc, MemoryKind, NewHeap, TextureDesc,
    TextureFormat, TextureUsage, ViewDesc,
};
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub use pool::{BackgroundPool, FramePool, PoolCounts, PoolExhausted, PoolSizes, Reservoir};
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub use queue::{ApiPath, NativeQueue, NativeWait};
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub use readback::{MappedRead, ReadOutcome, ReadRingId, ReadSlot};
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub use residency::{ServiceError, ServicePoint};
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub use surface::{
    APPLE_LINK_LATENCY_FRAMES, BridgeSurface, DisplayLinkControl, DisplayLinkDesc, DisplayLinkSink,
    FinalCopy, FrameRateRange, HdrMetadata, LayerColorSpace, LayerDesc, LayerExtent, LinkUpdate,
    MainThreadMarker, SurfaceCounters, SurfaceImage, SurfaceTimes, create_surface, main_thread,
};
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub use table::{NativeSlot, NotYet, ReleaseRefusal, prime_this_thread};
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub use times::{HISTORY_PARTS, PresentedKind, PresentedTime, PresentedTimesMode};
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub use upload::{RegionOutcome, UploadFull, UploadRing, UploadSlice};

/// Keeps a native object until the end of the process: a count of it is taken and never given
/// back. For what the GPU may still read or write when its owner dies (P4).
#[cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]
pub(crate) fn keep_forever<T: objc2::Message>(object: &objc2::rc::Retained<T>) {
    let _ = objc2::rc::Retained::into_raw(objc2::rc::Retained::clone(object));
}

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
    /// A description refused for another reason than its bounds: a format, a kind, a size of
    /// zero (`gpu.invalid_description`).
    InvalidDescription,
    /// The readback slot is borrowed, or written by a batch not yet done
    /// (`gpu.readback_in_use`, §3.13 transition 1).
    ReadbackInUse,
    /// The readback slot is free: nothing was requested of it, to borrow or to give up
    /// (`gpu.readback_not_requested`).
    ReadbackNotRequested,
    /// The readback slots have no memory: of another device, or given back
    /// (`gpu.readback_unavailable`).
    ReadbackUnavailable,
    /// The readback slot was given up, before or while it was borrowed (`gpu.readback_abandoned`).
    ReadbackAbandoned,
    /// The submission token of the queue is held by another submitter (`gpu.queue_busy`).
    QueueBusy,
    /// A queue index past the queues of the device (`gpu.unknown_queue`).
    UnknownQueue,
    /// A wait on a value its queue has not been submitted yet (`gpu.wait_not_submitted`).
    WaitNotSubmitted,
    /// No adapter of that identity (`gpu.adapter_not_found`).
    AdapterNotFound,
    /// The adapter or the system is below the floor (`gpu.adapter_below_floor`).
    BelowFloor,
    /// The system has no floor decided, tvOS and visionOS (`gpu.system_floor_undecided`,
    /// question 10 of §13.4).
    SystemFloorUndecided,
    /// The path asked is not taken by the adapter (`gpu.path_blocked`).
    PathBlocked,
    /// Metal refused to make the object: it gave none (`gpu.native_refused`).
    NativeRefused,
    /// A range, an index of a case or of a readback slot, or a placement, past its resource, its
    /// table or its heap, or not aligned as the API asks (`gpu.out_of_bounds`).
    OutOfBounds,
    /// A resource is used for a use it was not created with, or is of the wrong sort
    /// (`gpu.usage_mismatch`).
    UsageMismatch,
    /// A view a shader writes, on memory the processor sees (`gpu.view_not_allowed`, P17).
    ViewNotAllowed,
    /// The case of the table of resources is held by another view (`gpu.case_taken`, P15).
    CaseTaken,
    /// A batch of the pool is out, or its last one is not done on the GPU (`gpu.pool_busy`):
    /// the worker takes a spare pool, without waiting.
    PoolBusy,
    /// The watcher is called from another thread than the one bound to it
    /// (`gpu.not_watch_thread`).
    NotWatchThread,
    /// A resource of its own allocation not yet in the committed residency set: it may be named
    /// after the next service point (`gpu.not_resident_yet`).
    NotResidentYet,
    /// A batch given back to another pool than its own (`gpu.pool_mismatch`).
    PoolMismatch,
    /// A call of the presentation layer off the main thread (`gpu.not_main_thread`, P154).
    NotMainThread,
    /// A window handle of a kind the boundary does not attach, or a view of another class than
    /// the one of the system (`gpu.surface.window_kind_unsupported`, P169, P170).
    WindowKindUnsupported,
    /// The view a surface was attached to is gone: nothing is changed
    /// (`gpu.surface.window_unavailable`, §3.20).
    WindowUnavailable,
    /// A setting of a display link whose link is ended: its surface destroyed, or its link
    /// replaced by a second one (`gpu.surface.link_ended`, P185).
    LinkEnded,
    /// A latency of the display link other than 1 or 2 images, or a range of rates refused
    /// (`gpu.surface.link_out_of_bounds`, P155).
    LinkOutOfBounds,
    /// An image of a surface whose size or format no longer matches its layer, made before a
    /// change of the layer and delivered after it, or an image without a texture: let go, never
    /// held (`gpu.surface.image_stale`, P84, P150). An image of another surface, or of a chain
    /// recreated since it was taken, is a stale handle (`gpu.stale_handle`, P87).
    SurfaceImageStale,
    /// A presentation at a time, or after a minimum duration, asked of a surface that has a live
    /// display link (`gpu.surface.target_time_with_link`, P158).
    TargetTimeWithLink,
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
            Self::ReadbackUnavailable => "gpu.readback_unavailable",
            Self::ReadbackAbandoned => "gpu.readback_abandoned",
            Self::QueueBusy => "gpu.queue_busy",
            Self::UnknownQueue => "gpu.unknown_queue",
            Self::WaitNotSubmitted => "gpu.wait_not_submitted",
            Self::AdapterNotFound => "gpu.adapter_not_found",
            Self::BelowFloor => "gpu.adapter_below_floor",
            Self::SystemFloorUndecided => "gpu.system_floor_undecided",
            Self::PathBlocked => "gpu.path_blocked",
            Self::NativeRefused => "gpu.native_refused",
            Self::OutOfBounds => "gpu.out_of_bounds",
            Self::UsageMismatch => "gpu.usage_mismatch",
            Self::ViewNotAllowed => "gpu.view_not_allowed",
            Self::CaseTaken => "gpu.case_taken",
            Self::PoolBusy => "gpu.pool_busy",
            Self::NotWatchThread => "gpu.not_watch_thread",
            Self::NotResidentYet => "gpu.not_resident_yet",
            Self::PoolMismatch => "gpu.pool_mismatch",
            Self::NotMainThread => "gpu.not_main_thread",
            Self::WindowKindUnsupported => "gpu.surface.window_kind_unsupported",
            Self::WindowUnavailable => "gpu.surface.window_unavailable",
            Self::LinkEnded => "gpu.surface.link_ended",
            Self::LinkOutOfBounds => "gpu.surface.link_out_of_bounds",
            Self::SurfaceImageStale => "gpu.surface.image_stale",
            Self::TargetTimeWithLink => "gpu.surface.target_time_with_link",
        }
    }
}

impl core::fmt::Display for BridgeError {
    fn fmt(&self, formatter: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        formatter.write_str(self.code())
    }
}

impl std::error::Error for BridgeError {}

/// The helpers the tests of the crate share with its test binary (`tests/common.rs`).
#[cfg(all(
    test,
    any(
        target_os = "macos",
        target_os = "ios",
        target_os = "tvos",
        target_os = "visionos"
    )
))]
#[path = "../tests/common.rs"]
pub(crate) mod common;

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
