//! The boundary between the engine and Metal: the one place where the engine calls the
//! graphics API of the Apple systems and their presentation layer.
//!
//! Work package P2. Design: `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (§10 and its appendix, the audit of each
//! native call; §14).
//!
//! A boundary crate wraps a library that is not Rust and offers a safe interface over it; no
//! logic of the engine lives here, and the crate uses no crate of the engine but crates of data
//! without state: among them `t3dd_gpu_words`, the words of the GPU it shares with the layer (the
//! kinds of memory, the uses, the formats, the words of a surface, the codes of its refusals),
//! which it takes as they are and turns into native values only where it calls Metal. Its one
//! user is the Metal backend of the engine, `t3dd_gpu_metal`, which stays in safe Rust.
//!
//! What the crate holds, and how it is held:
//!
//! - it owns every native object it creates; none leaves it, the caller only handles slots
//!   (`NativeSlot`: rank, generation and device tag), and releasing a slot is the only way to
//!   free one;
//! - an object is given back to the system only once every queue has passed the value at
//!   which it may have been seen, and once no batch being encoded may still name it (the
//!   epochs and the retire counter);
//! - a readback slot is read only through a borrow that its writer's completion allows
//!   (`MappedRead`);
//! - a native queue is submitted to only by the holder of its submission token, and the value
//!   a submission signals is given by the crate, never by the caller.
//!
//! Every public function is safe. Each precondition of a native call is held by a type, by
//! ownership, or by a check of this crate, as the audit of the design writes it; what the
//! audit says is not held, or not verified, is written as such on the function.
//!
//! The code exists only on the Apple systems that have Metal; on every other system the
//! crate is empty, and this text, documented there too, links to none of its items.
//!
//! It holds the device and its queues, the shared events and their notifications, buffers,
//! textures, heaps and placement, views and the table of resources, the residency set, command
//! pools and batches, the clearing pass and the copies, the upload ring, the readback slots, the
//! submission; the seal of the artifacts of shaders, the pipelines of render and of compute made
//! from them, the states of depth and stencil, the passes of drawing and of compute, their draws
//! and dispatches, direct and indirect, the times of the card, and the check of the declared accesses of a submission
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`); and the presentation layer of a window; under macOS, the place of the three buttons
//! of the system of that window, in a row of its own header (F35), and, in the full screen of the
//! system, the head of that window held whole: the detached title bar hidden, three buttons made by
//! AppKit on the row and their signs, the band of the menu bar read (F36); a menu of the system
//! opened at a point of a window (F37); an alert or a box of files of the system attached to a window
//! (F38); a window shown without the keyboard (F39); the notifications of the system, and the click of
//! a person on one (F40); the bubble of help of the system over a window (F41); the end
//! of the loop of windows (F42); whether a window is in sight (F43).
//!
//! **Every `unsafe` of the crate** is a native call of the audit (its `// SAFETY:` names the line
//! P of the audit it rests on and what holds it), or a mark `Send` or `Sync` of the `unsafe` of
//! structure (P171 to P176; P174, the allocator of Metal 4, held by the mark P173 of the parts of a
//! batch, which own it), on a wrapper of ours, as small as can be. The table of the
//! native objects holds none (`arc-swap`).

// The crate exists only on the Apple systems that have Metal: one condition, here.
#![cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]

mod access;
mod argument_table;
mod autorelease;
mod budget;
mod commit_times;
mod compute;
mod counters;
mod cut;
mod depth_stencil;
mod device;
mod display;
mod draw;
mod encode;
mod epoch;
mod event;
mod full_screen_head;
#[cfg(target_os = "macos")]
mod key_signs;
mod memory;
mod pipeline;
mod pool;
mod queue;
mod readback;
mod residency;
mod sampler;
mod seal;
#[cfg(test)]
mod sealed_tests;
mod surface;
#[cfg(target_os = "macos")]
mod system_menu;
#[cfg(target_os = "macos")]
mod system_notification;
#[cfg(target_os = "macos")]
mod system_sheet;
#[cfg(target_os = "macos")]
mod system_tip;
mod table;
#[cfg(all(target_os = "macos", feature = "test-support", debug_assertions))]
pub mod test_kit;
mod times;
mod upload;
mod window_buttons;
#[cfg(target_os = "macos")]
mod window_sight;
#[cfg(target_os = "macos")]
mod windows_at_exit;

// The surface of the crate: the functions of the audit it holds (F1 to F43) and the types
// they take and give; nothing else is public.
pub use access::{
    ACCESS_RECORD_BYTES, AccessCheck, AccessCheckReport, AccessEntry, AccessMask, CutEntry,
    LastAccess, PassEntry, QueueRole, StageMask, SubmitEntry, WaitEntry,
};
pub use budget::MemoryBudget;
pub use commit_times::{CommitReader, CommitTimes};
pub use compute::DISPATCH_ARGUMENTS_BYTES;
pub use counters::TimestampClock;
pub use cut::{Cut, PassKinds};
pub use depth_stencil::{CompareOp, DepthStencilDesc, FACES, StencilFace, StencilOp};
pub use device::{
    AdapterInfo, AppleFamily, BridgeDevice, DeviceId, FloorVerdict, MISSING_APPLE_FAMILY,
    MISSING_ARGUMENT_BUFFERS, MISSING_SYSTEM_VERSION, OpenOptions, OpenedDevice, adapters,
    kept_at_close, open,
};
pub use display::drives_display;
pub use draw::{
    BindAddresses, ColorAttachmentDesc, CullFaces, DEPTH_BIAS_VALUES, DRAW_ARGUMENTS_BYTES,
    DepthAttachmentDesc, DrawCall, FrontWinding, INDIRECT_ARGUMENTS_ALIGNMENT, LoadOp, PushData,
    RasterState, RenderTargets, SCISSOR_VALUES, StoreOp, VIEWPORT_VALUES,
};
#[cfg(all(feature = "hold-on-gpu", debug_assertions))]
pub use encode::GpuHold;
pub use encode::{
    APPLE_COLOR_TARGETS_PER_PASS, APPLE_TEXTURE_TO_BUFFER_ALIGNMENT, BufferCopy, BufferFill,
    BufferToTexture, ClearColor, CommandPool, NativeBatch, ReadSource, SpentBatch, TextureCopy,
    TextureToBuffer,
};
pub use epoch::{BatchKind, KeptObjects, KeptStale, KeptVerifyError, ServiceReport};
pub use event::{WakeOutcome, WatchBell, Watcher};
pub use full_screen_head::{
    BarState, FullScreenHead, HeadAnswer, HeadGivenBack, MenuBand, UnheldWhy, enter_full_screen,
    hold_full_screen_head, leave_full_screen, read_menu_band, release_full_screen_head,
    show_full_screen_signs,
};
#[cfg(target_os = "macos")]
pub use key_signs::{KeyLayout, sign_of_key};
pub use memory::{
    APPLE_BUFFER_VIEW_ALIGNMENT, BufferDesc, BufferUsage, Footprint, HeapCreator, HeapDesc,
    MemoryKind, NewHeap, ResourceDesc, TextureDesc, TextureFormat, TextureUsage, ViewDesc,
    ViewPart,
};
pub use pipeline::{ColorTargetState, ComputePipelineDesc, RenderPipelineDesc, ShaderEntry};
pub use pool::{
    BackgroundPool, BackgroundPools, BackgroundRefusal, FramePool, PoolCounts, PoolExhausted,
    PoolSizes, PresentReserves, Reservoir,
};
pub use queue::{ApiPath, NativeQueue, NativeWait};
pub use readback::{MappedRead, ReadOutcome, ReadRingId, ReadSlot};
pub use residency::{ServiceError, ServicePoint};
pub use seal::{SIGNATURE_BYTES, SealedArtifact, VerifiedPackage};
pub use surface::{
    APPLE_LINK_LATENCY_FRAMES, BridgeSurface, DisplayLinkControl, DisplayLinkDesc, DisplayLinkSink,
    FinalCopy, FrameRateRange, HdrMetadata, LayerDesc, LayerExtent, LinkUpdate, MainThreadMarker,
    SurfaceColorSpace, SurfaceCounters, SurfaceImage, SurfaceTimes, create_surface, main_thread,
    media_time,
};
#[cfg(target_os = "macos")]
pub use system_menu::pop_up_menu;
#[cfg(target_os = "macos")]
pub use system_notification::{
    NotificationAnswered, NotificationCenter, NotificationInFront, NotificationInFrontRule,
    NotificationPermission, NotificationPress, NotificationPressed, NotificationWords,
    application_bundle,
};
#[cfg(target_os = "macos")]
pub use system_sheet::{
    BoxMaker, Sheet, SheetEnded, SheetOpening, SystemBox, open_sheet, show_without_focus,
};
#[cfg(target_os = "macos")]
pub use system_tip::{pointer_in_window, set_system_tip};
#[cfg(feature = "table-measure")]
pub use table::take_table_time;
pub use table::{NativeSlot, NotYet, ReleaseRefusal, prime_this_thread};
pub use times::{PresentedKind, PresentedTime, PresentedTimesMode};
pub use upload::{
    RegionOutcome, RetireOutcome, SliceRefused, UploadFull, UploadRing, UploadSlice,
    upload_slice_alignment,
};
pub use window_buttons::{
    ButtonsPlacement, TitleBarPlace, place_system_buttons, restore_system_buttons,
};
#[cfg(target_os = "macos")]
pub use window_sight::window_in_sight;
#[cfg(target_os = "macos")]
pub use windows_at_exit::closes_release_no_window;

/// Keeps a native object until the end of the process: a count of it is taken and never
/// given back. For what the GPU may still read or write when its owner dies (P4).
pub(crate) fn keep_forever<T: objc2::Message>(object: &objc2::rc::Retained<T>) {
    let _ = objc2::rc::Retained::into_raw(objc2::rc::Retained::clone(object));
}

use t3dd_gpu_words::codes;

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
    /// The system refused the processor memory a table of the device keeps for itself, at the
    /// opening (`gpu.processor_memory_refused`); Metal refused nothing.
    ProcessorMemoryRefused {
        /// The bytes asked.
        bytes: u64,
    },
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
    /// after the next service point (`gpu.not_resident_yet`). A view of a buffer refused so is made
    /// again once the buffer is ready.
    NotResidentYet,
    /// A batch given back to another pool than its own (`gpu.pool_mismatch`).
    PoolMismatch,
    /// The reserves of presentation a surface brings past the places of the reserves of its queue
    /// (`gpu.pool_exhausted`, F21 `create_surface`), on both paths; nothing made. The places are
    /// read by [`BridgeDevice::present_reserve_places`].
    PoolExhausted,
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
    /// An image of a surface whose size, format or path no longer matches its layer, made before a
    /// change of the layer and delivered after it, or an image without a texture: let go, never
    /// held (`gpu.surface.image_stale`, P84, P150). An image of another surface, or of a chain
    /// recreated since it was taken, is a stale handle (`gpu.stale_handle`, P87).
    SurfaceImageStale,
    /// A presentation at a time, or after a minimum duration, asked of a surface that has a live
    /// display link (`gpu.surface.target_time_with_link`, P158).
    TargetTimeWithLink,
    /// The row of the buttons of the system refused by the plan of the caller (judged alone, or
    /// lower than a button read), a value to write that is not finite, or a plan that keeps the
    /// buttons a call just made; refused before anything is written
    /// (`gpu.surface.button_row_invalid`, F35 and F36).
    ButtonRowInvalid,
    /// An access declared to a submission not ordered after the last one of its resource, neither
    /// by the cut at the border of its pass nor by a wait of the submission (`gpu.cut_missing`,
    /// §3.9): refused before any native call.
    CutMissing {
        /// The index of the pass in the submission.
        pass: u32,
        /// The index of the access declared among the accesses of that pass: the access, and its
        /// resource, are those the caller declared there (the refusal stays small: every result
        /// of the boundary carries it).
        access: u32,
        /// The last access of the resource it is not ordered after.
        last: LastAccess,
    },
    /// A target, or a buffer of indirect arguments, named by a command of a pass whose declaration
    /// does not hold it with a compatible access (`gpu.access_undeclared`, §3.9 "Ce que l'encodage
    /// vérifie en plus"): the command is refused, nothing written.
    AccessUndeclared {
        /// The resource.
        resource: NativeSlot,
    },
    /// The table of the records of the check of the declared accesses is full: the buffer or the
    /// texture is not made (`gpu.access_records_full`, §3.9; set by
    /// `gpu.validate.access_memory_permille`).
    AccessRecordsFull {
        /// The records of the table.
        capacity: u32,
    },
    /// Bytes or a table outside their seal: a signature that does not verify under the key of the
    /// build, a table of another form or naming a capability the boundary does not know, bytes whose
    /// hash is not the table's, an index past the package (`gpu.artifact_unsealed`, §3.14, P18).
    ArtifactUnsealed,
    /// An artifact needs what the device does not carry (`gpu.artifact_needs_unsupported`, §3.14,
    /// P119): under Metal, absent from the device, nothing being turned on at the opening.
    ArtifactNeedsUnsupported {
        /// The index of the artifact in its package.
        artifact: u32,
        /// The capabilities missing, by their paths.
        missing: t3dd_gpu_words::PathSet,
    },
    /// A stencil, or more than one sample per pixel, asked while the boundary makes no format of
    /// depth and stencil and no texture of several samples (`gpu.stencil_or_samples_unsupported`,
    /// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
    /// §14, lot `metal-gabarit-echantillons`): the lot `metal-gabarit-echantillons` makes them.
    StencilOrSamplesUnsupported,
}

/// Fixed (structure): the most bytes a refusal of the boundary takes. Every result of the boundary
/// carries a `BridgeError`, a value copied, never boxed: its largest case, `CutMissing` (two
/// indexes and a `LastAccess` of a value of 64 bits, two masks, a queue and a flag, the compiler
/// packing its fields), sets it; a case larger would be refused here before it costs every call.
const BRIDGE_ERROR_MOST_BYTES: usize = 40;

const _: () = assert!(size_of::<BridgeError>() <= BRIDGE_ERROR_MOST_BYTES);

impl BridgeError {
    /// The stable code of the refusal; constant: each is a constant of `t3dd_gpu_words::codes`,
    /// never a second text, those the layer declares and those of the boundary alone, which the
    /// realization turns into a refusal of the layer.
    pub const fn code(self) -> &'static str {
        match self {
            Self::WrongDevice => codes::WRONG_DEVICE.as_str(),
            Self::StaleHandle => codes::STALE_HANDLE.as_str(),
            Self::AlreadyRetiring => codes::ALREADY_RETIRING.as_str(),
            Self::NotLive => codes::USE_AFTER_DESTROY.as_str(),
            Self::TableFull => codes::TABLE_FULL.as_str(),
            Self::ProcessorMemoryRefused { .. } => codes::PROCESSOR_MEMORY_REFUSED.as_str(),
            Self::DeviceOpensExhausted => codes::DEVICE_OPENS_EXHAUSTED.as_str(),
            Self::InvalidDescription => codes::INVALID_DESCRIPTION.as_str(),
            Self::ReadbackInUse => codes::READBACK_IN_USE.as_str(),
            Self::ReadbackNotRequested => codes::READBACK_NOT_REQUESTED.as_str(),
            Self::ReadbackUnavailable => codes::READBACK_UNAVAILABLE.as_str(),
            Self::ReadbackAbandoned => codes::READBACK_ABANDONED.as_str(),
            Self::QueueBusy => codes::QUEUE_BUSY.as_str(),
            Self::UnknownQueue => codes::UNKNOWN_QUEUE.as_str(),
            Self::WaitNotSubmitted => codes::WAIT_NOT_SUBMITTED.as_str(),
            Self::AdapterNotFound => codes::ADAPTER_NOT_FOUND.as_str(),
            Self::BelowFloor => codes::ADAPTER_BELOW_FLOOR.as_str(),
            Self::PathBlocked => codes::PATH_BLOCKED.as_str(),
            Self::NativeRefused => codes::NATIVE_REFUSED.as_str(),
            Self::OutOfBounds => codes::OUT_OF_BOUNDS.as_str(),
            Self::UsageMismatch => codes::USAGE_MISMATCH.as_str(),
            Self::ViewNotAllowed => codes::VIEW_NOT_ALLOWED.as_str(),
            Self::CaseTaken => codes::CASE_TAKEN.as_str(),
            Self::PoolBusy => codes::POOL_BUSY.as_str(),
            Self::NotWatchThread => codes::NOT_WATCH_THREAD.as_str(),
            Self::NotResidentYet => codes::NOT_RESIDENT_YET.as_str(),
            Self::PoolMismatch => codes::POOL_MISMATCH.as_str(),
            Self::PoolExhausted => codes::POOL_EXHAUSTED.as_str(),
            Self::NotMainThread => codes::NOT_MAIN_THREAD.as_str(),
            Self::WindowKindUnsupported => codes::SURFACE_WINDOW_KIND_UNSUPPORTED.as_str(),
            Self::WindowUnavailable => codes::SURFACE_WINDOW_UNAVAILABLE.as_str(),
            Self::LinkEnded => codes::SURFACE_LINK_ENDED.as_str(),
            Self::LinkOutOfBounds => codes::SURFACE_LINK_OUT_OF_BOUNDS.as_str(),
            Self::SurfaceImageStale => codes::SURFACE_IMAGE_STALE.as_str(),
            Self::TargetTimeWithLink => codes::SURFACE_TARGET_TIME_WITH_LINK.as_str(),
            Self::ButtonRowInvalid => codes::SURFACE_BUTTON_ROW_INVALID.as_str(),
            Self::CutMissing { .. } => codes::CUT_MISSING.as_str(),
            Self::AccessUndeclared { .. } => codes::ACCESS_UNDECLARED.as_str(),
            Self::AccessRecordsFull { .. } => codes::ACCESS_RECORDS_FULL.as_str(),
            Self::ArtifactUnsealed => codes::ARTIFACT_UNSEALED.as_str(),
            Self::ArtifactNeedsUnsupported { .. } => codes::ARTIFACT_NEEDS_UNSUPPORTED.as_str(),
            Self::StencilOrSamplesUnsupported => codes::STENCIL_OR_SAMPLES_UNSUPPORTED.as_str(),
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
#[cfg(test)]
#[path = "../tests/common.rs"]
pub(crate) mod common;

/// What the tests share: a result taken whole, or the test fails with what it held; a flag
/// raised when a thread of test ends, even by a failure, so that the threads waiting for it end
/// too rather than spin; a wait for a fact, bounded only by the delay of a fault.
#[cfg(test)]
pub(crate) mod test_support {
    use core::sync::atomic::{AtomicBool, Ordering};

    /// The identity of the adapter of the machine that takes Metal 4; on a machine without one,
    /// `None`, said by the test, which is then not played, never failed. The words are not
    /// `skipped:`: the step `bridge-alloc` fails on those, and a Mac without Metal 4 is a machine
    /// the engine serves as well as any other.
    pub(crate) fn metal4_adapter() -> Option<u64> {
        let found = crate::common::paths()
            .into_iter()
            .find(|(_, api)| *api == crate::ApiPath::Metal4)
            .map(|(adapter, _)| adapter);
        if found.is_none() {
            eprintln!("not played: no adapter of this machine takes Metal 4");
        }
        found
    }

    /// Waits until `fact` holds, yielding the core; the delay only bounds a fault.
    pub(crate) fn wait_until(what: &str, mut fact: impl FnMut() -> bool) {
        let start = std::time::Instant::now();
        while !fact() {
            assert!(start.elapsed() < crate::common::FAULT_DELAY, "{what}");
            std::thread::yield_now();
        }
    }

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
        #[track_caller]
        fn must(self) -> T {
            match self {
                Ok(value) => value,
                Err(error) => panic!("{error:?}"),
            }
        }
    }

    impl<T> Must<T> for Option<T> {
        #[track_caller]
        fn must(self) -> T {
            match self {
                Some(value) => value,
                None => panic!("nothing where a value was needed"),
            }
        }
    }
}
