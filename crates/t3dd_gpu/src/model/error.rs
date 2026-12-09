//! The refusals of the layer: one code each, one meaning each, the Rust variant named alike.
//!
//! An error is small and `Copy`: it carries only static texts and numbers, so that giving it
//! back allocates nothing. Each code says what to do in its documentation; the commands carry
//! the same text to whoever called them.

use core::fmt;

use t3dd_alloc::AccountsFull;
use t3dd_base::{ErrorCode, HasErrorCode};
use t3dd_collections::NameError;

use crate::model::handles::{AdapterAsked, AdapterId};
use crate::settings::base::BackendChoice;

/// The codes of the domain `gpu` that the device and its adapters give.
pub mod codes {
    use t3dd_base::ErrorCode;

    t3dd_base::error_code!(
        /// An adapter under the floor of its API: listed with what it misses, never chosen.
        /// What to do: choose an adapter whose verdict is `meets` (`gpu.adapter.list`).
        pub ADAPTER_BELOW_FLOOR = "gpu.adapter_below_floor"
    );
    t3dd_base::error_code!(
        /// The adapter asked for is not in the list (an identifier absent, a rank past its
        /// end). What to do: read the adapters again (`gpu.adapter.reread`) and choose one of
        /// the list.
        pub ADAPTER_NOT_FOUND = "gpu.adapter_not_found"
    );
    t3dd_base::error_code!(
        /// No adapter of the list meets the floor, or the only ones run on the processor and
        /// `gpu.adapter.allow_software` refuses them. What to do: read the verdict of each
        /// adapter in the journal, channel gpu (`journal.read`), written as the module blocks;
        /// on a machine of tests, allow the adapters that run on the processor; once an adapter
        /// is there, turn the module off and on.
        pub NO_USABLE_ADAPTER = "gpu.no_usable_adapter"
    );
    t3dd_base::error_code!(
        /// A path the device does not carry, or that a setting turned off. What to do: read
        /// its reason (`gpu.capability.get`), and change the setting that forces it.
        pub PATH_BLOCKED = "gpu.path_blocked"
    );
    t3dd_base::error_code!(
        /// The API refused to make an object. What to do: read the journal of the device.
        pub NATIVE_REFUSED = "gpu.native_refused"
    );
    t3dd_base::error_code!(
        /// A table of the device is full: its cases, or its handles of one kind. It never
        /// grows while the device runs. What to do: give objects back, or raise the setting it
        /// names, which takes effect at the next opening.
        pub TABLE_FULL = "gpu.table_full"
    );
    t3dd_base::error_code!(
        /// A resource not resident yet: a buffer view asked on a buffer that awaits its
        /// residency. Nothing was taken. What to do: make the view again once `buffer_state`
        /// says `Ready`, an image later.
        pub NOT_RESIDENT_YET = "gpu.not_resident_yet"
    );
    t3dd_base::error_code!(
        /// A handle whose object is gone: given back, its slot taken again, or of another
        /// device. What to do: drop the handle.
        pub STALE_HANDLE = "gpu.stale_handle"
    );
    t3dd_base::error_code!(
        /// An object destroyed twice. What to do: destroy it once.
        pub ALREADY_RETIRING = "gpu.already_retiring"
    );
    t3dd_base::error_code!(
        /// An object named after its destruction. What to do: name a live object.
        pub USE_AFTER_DESTROY = "gpu.use_after_destroy"
    );
    t3dd_base::error_code!(
        /// A range, an index of a case or a placement outside its resource, its table or its
        /// heap. What to do: keep it inside.
        pub OUT_OF_BOUNDS = "gpu.out_of_bounds"
    );
    t3dd_base::error_code!(
        /// A description refused for another reason than its bounds: a size of zero, a kind
        /// of memory that does not fit. What to do: read the reason and correct the
        /// description.
        pub INVALID_DESCRIPTION = "gpu.invalid_description"
    );
    t3dd_base::error_code!(
        /// A resource asked for a use it was not made for. What to do: make it with that use.
        pub USAGE_MISMATCH = "gpu.usage_mismatch"
    );
    t3dd_base::error_code!(
        /// The case asked for a view or a sampler holds one already. What to do: take a free
        /// case.
        pub CASE_TAKEN = "gpu.case_taken"
    );
    t3dd_base::error_code!(
        /// The region of the upload ring of this image is full: it never grows while the
        /// device runs. What to do: send less in this image, or raise
        /// `gpu.upload.bytes_per_image`, which takes effect when the ring is made again.
        pub UPLOAD_FULL = "gpu.upload_full"
    );
    t3dd_base::error_code!(
        /// A region of the upload ring written again after its image was submitted: the GPU
        /// may read it already, nothing is written. What to do: write into the region of the
        /// image in progress.
        pub REGION_SUBMITTED = "gpu.region_submitted"
    );
    t3dd_base::error_code!(
        /// The queue of retirements, or its second queue, is full: every place of
        /// `gpu.retire.capacity` is taken, the destruction was refused, nothing marked. What to
        /// do: destroy it again after the next service point, or raise
        /// `gpu.retire.capacity`.
        pub RETIRE_FULL = "gpu.retire_full"
    );
    t3dd_base::error_code!(
        /// The realization `gpu.backend` names is not in this binary, or the binary holds no
        /// realization of its platform for `auto`. What to do: choose a realization the binary
        /// holds, as the refusal lists them (`gpu.backend`), or a binary that holds the one
        /// asked; `auto` takes only the realizations of the platform, never `reference`.
        pub BACKEND_ABSENT = "gpu.backend_absent"
    );
    t3dd_base::error_code!(
        /// A name of the layer (an adapter's, an extension's, that of a part of the device that
        /// takes memory of its own) the table of interned names refused; the API refused
        /// nothing. What to do: read the code of the table it carries (`name.table_full`,
        /// `name.too_long`); for a name too long, raise `name.max_bytes`.
        pub NAME_REFUSED = "gpu.name_refused"
    );
    t3dd_base::error_code!(
        /// An account of the memory a part of the device asks (the blocks of its heaps, its
        /// upload ring) could not be declared: the table of the accounts of the process is
        /// full (`memory.accounts_full`); off the frame, when the part is made. What to do:
        /// declare fewer accounts in the modules of the project.
        pub ACCOUNT_REFUSED = "gpu.account_refused"
    );
    t3dd_base::error_code!(
        /// The system refused the processor memory a part of the device keeps for itself; the
        /// API refused nothing, and nothing was made on the card. What to do: free processor
        /// memory, or ask for a smaller object; the error of the system is in the journal,
        /// channel gpu.
        pub PROCESSOR_MEMORY_REFUSED = "gpu.processor_memory_refused"
    );
    t3dd_base::error_code!(
        /// A size of the device set outside the range of its setting by a code that does not
        /// go through the registry (the options of the objects filled by hand): never brought
        /// back in silence. What to do: set it inside the range the message gives
        /// (`setting.out_of_range` for the registry).
        pub SETTING_OUT_OF_RANGE = "gpu.setting_out_of_range"
    );
    t3dd_base::error_code!(
        /// The reservoir of chunks of the tapes was empty while a pass recorded: the whole pass
        /// is refused, never half of it, and the commands it lost are counted. What to do:
        /// skip the pass for this image, and raise `gpu.tape.chunks`, which takes effect at the
        /// next opening.
        pub TAPE_FULL = "gpu.tape_full"
    );
    t3dd_base::error_code!(
        /// The submission token of the queue is held: nothing was submitted, the batches are
        /// left as they were. What to do: submit them again once the token is given back.
        pub QUEUE_BUSY = "gpu.queue_busy"
    );
    t3dd_base::error_code!(
        /// A batch, a kept form or a ring of another device. What to do: give it to the device
        /// that made it.
        pub WRONG_DEVICE = "gpu.wrong_device"
    );
    t3dd_base::error_code!(
        /// Every case of the ring of reading back is taken, each by a ticket not read nor
        /// abandoned yet; counted, nothing recorded. What to do: read or abandon the tickets
        /// already given, or make the ring with more cases.
        pub READBACK_FULL = "gpu.readback_full"
    );
    t3dd_base::error_code!(
        /// A case of a ring of reading back that a writer or a reader holds: written by a batch
        /// not finished, borrowed, or abandoned while its copy runs on the card. The command
        /// that would write it is skipped; the ring is not given back. What to do: read or
        /// abandon its ticket, then try again after the next service point.
        pub READBACK_IN_USE = "gpu.readback_in_use"
    );
    t3dd_base::error_code!(
        /// A case of a ring of reading back that nothing was asked of: no copy written there,
        /// or its bytes read already. What to do: read a ticket once, the one `read_back` gave.
        pub READBACK_NOT_REQUESTED = "gpu.readback_not_requested"
    );
    t3dd_base::error_code!(
        /// A case of a ring of reading back abandoned by its ticket: nothing is to read. What
        /// to do: drop the ticket.
        pub READBACK_ABANDONED = "gpu.readback_abandoned"
    );
    t3dd_base::error_code!(
        /// A tape that writes a case of a ring of reading back is never kept: each submission
        /// again would write the case without asking it. What to do: record that pass anew at
        /// each image, or keep it without its reading back.
        pub KEPT_TAPE_WRITES_READBACK = "gpu.kept_tape_writes_readback"
    );
    t3dd_base::error_code!(
        /// A reservoir the image needs is empty: the image is skipped before anything is
        /// recorded or submitted, and no image of the chain is taken. What to do: nothing for an
        /// image; the refusal names the reservoir and the settings that size it.
        pub POOL_EXHAUSTED = "gpu.pool_exhausted"
    );
    t3dd_base::error_code!(
        /// A tape that reads the upload ring is never kept: each submission again would read
        /// bytes the ring gave to another image since. The tape is given back, nothing kept.
        /// What to do: send the lasting bytes once into a buffer of your own and keep the tape
        /// that reads that buffer.
        pub KEPT_TAPE_NAMES_UPLOAD_RING = "gpu.kept_tape_names_upload_ring"
    );
    t3dd_base::error_code!(
        /// A wait for the card asked on a thread of the image: a frame worker, the conductor,
        /// or a thread that runs a task of the frame bands; nothing waited for. What to do: ask
        /// it from a background job or a tool.
        pub WAIT_IN_FRAME = "gpu.wait_in_frame"
    );
    t3dd_base::error_code!(
        /// A submission outside an image, a lease of a background region or a reread after a
        /// call that held a token, asked on a thread of the image; nothing encoded. What to do:
        /// make it from a background job or a tool.
        pub BACKGROUND_IN_FRAME = "gpu.background_in_frame"
    );
    t3dd_base::error_code!(
        /// The value waited for is not reached at the deadline. It is not a hang, which
        /// `gpu.watch.hang_ms` says. What to do: wait again, or ask a longer delay, up to
        /// `gpu.wait.max_ms`.
        pub WAIT_TIMED_OUT = "gpu.wait_timed_out"
    );
    t3dd_base::error_code!(
        /// A rank of queue the device has not. What to do: name a queue of the device
        /// (`gpu.queue.list`).
        pub UNKNOWN_QUEUE = "gpu.unknown_queue"
    );
    t3dd_base::error_code!(
        /// A wait for a value not submitted yet on its queue: it would never come. What to do:
        /// wait for a value the queue was given (`gpu.queue.list` says the last).
        pub WAIT_NOT_SUBMITTED = "gpu.wait_not_submitted"
    );
    t3dd_base::error_code!(
        /// Every background region of the upload ring is leased or waits for its value; nothing
        /// taken, counted. What to do: try again after the next service point, or raise
        /// `gpu.upload.background_regions`.
        pub UPLOAD_REGION_BUSY = "gpu.upload_region_busy"
    );
    t3dd_base::error_code!(
        /// A call that touches the display layer, made off the main thread; nothing done. What
        /// to do: call it from the main thread, with its `MainThreadToken`.
        pub NOT_MAIN_THREAD = "gpu.not_main_thread"
    );
    t3dd_base::error_code!(
        /// The window of the surface is unavailable: the system took the native window back (an
        /// application sent to the background); nothing executed. What to do: destroy the
        /// surface, and make it again when the window comes back.
        pub SURFACE_WINDOW_UNAVAILABLE = "gpu.surface.window_unavailable"
    );
    t3dd_base::error_code!(
        /// A window of a kind the realization does not take; nothing made. What to do: give the
        /// window of the platform (AppKit under macOS, UIKit under the other systems of Apple).
        pub SURFACE_WINDOW_KIND_UNSUPPORTED = "gpu.surface.window_kind_unsupported"
    );
    t3dd_base::error_code!(
        /// The surface refuses the path `copy`, and no other path is left; nothing made nor
        /// changed. What to do: read the paths tried and the refusal of each in the message;
        /// choose a path the surface takes in `gpu.surface.final_copy`.
        pub SURFACE_COPY_UNSUPPORTED = "gpu.surface.copy_unsupported"
    );
    t3dd_base::error_code!(
        /// An image whose size, format or path are no longer those of its chain: let go, never
        /// held.
        /// What to do: acquire again; after a change of size, once the chain is recreated.
        pub SURFACE_IMAGE_STALE = "gpu.surface.image_stale"
    );
    t3dd_base::error_code!(
        /// A target time, or a least duration, given to a present while the surface has a live
        /// display link, or a display link asked while a present at a time waits; nothing
        /// presented. What to do: present without a time under a link, or end the link.
        pub SURFACE_TARGET_TIME_WITH_LINK = "gpu.surface.target_time_with_link"
    );
    t3dd_base::error_code!(
        /// A control of a display link whose surface is destroyed or whose link was replaced;
        /// nothing done. What to do: drop the control, and use the one of the live link.
        pub SURFACE_LINK_ENDED = "gpu.surface.link_ended"
    );
    t3dd_base::error_code!(
        /// A latency or a range of rates of a display link outside what the API takes; nothing
        /// changed. What to do: give a value within the bounds the message names.
        pub SURFACE_LINK_OUT_OF_BOUNDS = "gpu.surface.link_out_of_bounds"
    );
    t3dd_base::error_code!(
        /// A gate of the image asked of a device whose watcher does not run (never started, or
        /// ended as the device closes); nothing given. What to do: for a device opened outside
        /// the module, start its watcher (`GpuDevice::start_watch_on`); for the device of the
        /// module, ask again once `module_device` gives another device.
        pub DEVICE_UNWATCHED = "gpu.device_unwatched"
    );

    /// Every code of this list, in the order above.
    pub static ALL: &[&ErrorCode] = &[
        &ADAPTER_BELOW_FLOOR,
        &ADAPTER_NOT_FOUND,
        &NO_USABLE_ADAPTER,
        &PATH_BLOCKED,
        &NATIVE_REFUSED,
        &TABLE_FULL,
        &NOT_RESIDENT_YET,
        &STALE_HANDLE,
        &ALREADY_RETIRING,
        &USE_AFTER_DESTROY,
        &OUT_OF_BOUNDS,
        &INVALID_DESCRIPTION,
        &USAGE_MISMATCH,
        &CASE_TAKEN,
        &UPLOAD_FULL,
        &REGION_SUBMITTED,
        &RETIRE_FULL,
        &BACKEND_ABSENT,
        &NAME_REFUSED,
        &ACCOUNT_REFUSED,
        &PROCESSOR_MEMORY_REFUSED,
        &SETTING_OUT_OF_RANGE,
        &TAPE_FULL,
        &QUEUE_BUSY,
        &WRONG_DEVICE,
        &READBACK_FULL,
        &READBACK_IN_USE,
        &READBACK_NOT_REQUESTED,
        &READBACK_ABANDONED,
        &KEPT_TAPE_WRITES_READBACK,
        &POOL_EXHAUSTED,
        &KEPT_TAPE_NAMES_UPLOAD_RING,
        &WAIT_IN_FRAME,
        &BACKGROUND_IN_FRAME,
        &WAIT_TIMED_OUT,
        &UNKNOWN_QUEUE,
        &WAIT_NOT_SUBMITTED,
        &UPLOAD_REGION_BUSY,
        &NOT_MAIN_THREAD,
        &SURFACE_WINDOW_UNAVAILABLE,
        &SURFACE_WINDOW_KIND_UNSUPPORTED,
        &SURFACE_COPY_UNSUPPORTED,
        &SURFACE_IMAGE_STALE,
        &SURFACE_TARGET_TIME_WITH_LINK,
        &SURFACE_LINK_ENDED,
        &SURFACE_LINK_OUT_OF_BOUNDS,
        &DEVICE_UNWATCHED,
    ];
}

/// A refusal of the layer.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GpuError {
    /// `gpu.adapter_below_floor`: the adapter misses what the floor asks.
    AdapterBelowFloor {
        /// The adapter refused.
        adapter: AdapterId,
        /// What it misses: a dotted path of the published fact and the value asked
        /// (`gpu.family.apple7`, `system.version`).
        missing: &'static str,
        /// Why, in words.
        reason: &'static str,
    },
    /// `gpu.adapter_not_found`: the list has no adapter of this rank or identifier.
    AdapterNotFound {
        /// The adapter asked for.
        asked: AdapterAsked,
    },
    /// `gpu.no_usable_adapter`: no adapter meets the floor and may be taken.
    NoUsableAdapter {
        /// The adapters listed.
        listed: u32,
        /// The adapters listed under the floor.
        below_floor: u32,
        /// The adapters at the floor that run on the processor, refused by
        /// `gpu.adapter.allow_software`.
        software_refused: u32,
    },
    /// `gpu.path_blocked`: a path the device does not carry or a setting turned off.
    PathBlocked {
        /// The capability, as the table of paths names it.
        capability: &'static str,
        /// Why (`BlockReason::text`).
        reason: &'static str,
    },
    /// `gpu.native_refused`: the API refused to make an object.
    NativeRefused {
        /// What the API was asked to make.
        object: &'static str,
    },
    /// `gpu.table_full`: a table of the device is full.
    TableFull {
        /// The table.
        table: &'static str,
        /// Its size.
        capacity: u32,
        /// The setting that fixes it.
        setting: &'static str,
    },
    /// `gpu.not_resident_yet`: a buffer view on a buffer that awaits its residency.
    NotResidentYet,
    /// `gpu.stale_handle`: the object is gone.
    StaleHandle {
        /// What the handle named.
        object: &'static str,
    },
    /// `gpu.already_retiring`: the object is destroyed already.
    AlreadyRetiring,
    /// `gpu.use_after_destroy`: the object is retiring.
    UseAfterDestroy {
        /// What was named.
        object: &'static str,
    },
    /// `gpu.out_of_bounds`: outside its resource, its table or its heap.
    OutOfBounds {
        /// What was outside.
        what: &'static str,
    },
    /// `gpu.invalid_description`: a description refused.
    InvalidDescription {
        /// Why.
        reason: &'static str,
    },
    /// `gpu.invalid_description`: a configuration of a surface asks more images than the
    /// surface was made with.
    MoreImagesThanMade {
        /// The images the surface was made with.
        made: u32,
    },
    /// `gpu.usage_mismatch`: a use the resource was not made for.
    UsageMismatch {
        /// The use asked.
        what: &'static str,
    },
    /// `gpu.case_taken`: the case holds an object already.
    CaseTaken,
    /// `gpu.upload_full`: the region of the upload ring of this image is full.
    UploadFull {
        /// The bytes asked.
        asked: u64,
        /// The bytes left in the region.
        left: u64,
    },
    /// `gpu.region_submitted`: a region of the upload ring written again after its image was
    /// submitted.
    RegionSubmitted,
    /// `gpu.retire_full`: every place of the queue of retirements is taken.
    RetireFull {
        /// Its size, `gpu.retire.capacity`.
        capacity: u32,
    },
    /// `gpu.backend_absent`: the realization asked is not in this binary.
    BackendAbsent {
        /// The value of `gpu.backend` that named it.
        asked: &'static str,
    },
    /// `gpu.name_refused`: the table of interned names refused a name of the layer.
    NameRefused {
        /// What could not be named.
        what: &'static str,
        /// Why the table refused it.
        error: NameError,
    },
    /// `gpu.account_refused`: the table of the accounts of the process refused an account the
    /// layer asked.
    AccountRefused {
        /// What had no account.
        what: &'static str,
        /// Why the table refused it.
        error: AccountsFull,
    },
    /// `gpu.processor_memory_refused`: the system refused the processor memory a part of the
    /// device keeps for itself; the API refused nothing.
    ProcessorMemoryRefused {
        /// What did not get its memory.
        what: &'static str,
        /// The bytes asked.
        bytes: u64,
    },
    /// `gpu.setting_out_of_range`: a size set outside the range of its setting.
    SettingOutOfRange {
        /// The key of the setting.
        key: &'static str,
        /// The value set.
        value: u64,
        /// The lowest value of its range.
        lowest: u64,
        /// The highest value of its range.
        highest: u64,
    },
    /// `gpu.setting_out_of_range`, naming `gpu.tape.chunks`: the reservoir of chunks set passes
    /// its ceiling, `gpu.tape.reservoir_max_bytes`; refused before it is made.
    ReservoirPastItsCeiling {
        /// `gpu.tape.chunks` × `gpu.tape.chunk_bytes`.
        bytes: u64,
        /// `gpu.tape.reservoir_max_bytes`.
        ceiling: u64,
    },
    /// `gpu.setting_out_of_range`, naming `gpu.tape.commands_per_image`: the reservoir the rules
    /// give for the worst image passes the memory allowed to the process.
    WorstImagePastMemory {
        /// The bytes of the reservoir of the rules.
        bytes: u64,
        /// `memory.allowed_bytes`.
        allowed: u64,
    },
    /// `gpu.tape_full`: the reservoir of chunks was empty while a pass recorded; the pass is
    /// refused whole.
    TapeFull {
        /// The commands the pass lost.
        dropped: u32,
        /// The chunks of the reservoir, set by `gpu.tape.chunks`.
        chunks: u32,
    },
    /// `gpu.queue_busy`: the submission token of the queue is held; nothing was submitted.
    QueueBusy,
    /// `gpu.wrong_device`: an object of another device.
    WrongDevice {
        /// What was given.
        object: &'static str,
    },
    /// `gpu.readback_full`: every case of the ring of reading back is taken.
    ReadbackFull {
        /// The cases of the ring.
        slots: u32,
    },
    /// `gpu.readback_in_use`: a case a writer or a reader holds.
    ReadbackInUse,
    /// `gpu.readback_not_requested`: a case nothing was asked of.
    ReadbackNotRequested,
    /// `gpu.readback_abandoned`: a case abandoned by its ticket.
    ReadbackAbandoned,
    /// `gpu.kept_tape_writes_readback`: a tape that writes a case of reading back, never kept.
    KeptTapeWritesReadback,
    /// `gpu.pool_exhausted`: a reservoir the image needs is empty; the image is skipped; or, at
    /// `create_surface`, the reserves of presentation at their bound (`present_reserves`),
    /// nothing made.
    PoolExhausted {
        /// The reservoir: `image_case`, the cases where an image deposits its batches;
        /// `present_reserves`, the reserves of presentation of the main queue.
        reservoir: &'static str,
        /// Its places.
        size: u32,
    },
    /// `gpu.kept_tape_names_upload_ring`: a tape that reads the upload ring, never kept.
    KeptTapeNamesUploadRing,
    /// `gpu.wait_in_frame`: a wait for the card asked on a thread of the image.
    WaitInFrame {
        /// What the thread is to the image.
        thread: &'static str,
    },
    /// `gpu.background_in_frame`: a submission outside an image asked on a thread of the image.
    BackgroundInFrame {
        /// What the thread is to the image.
        thread: &'static str,
    },
    /// `gpu.wait_timed_out`: the value waited for is not reached at the deadline.
    WaitTimedOut {
        /// The value waited for.
        value: u64,
        /// The value the queue reached at the deadline.
        reached: u64,
    },
    /// `gpu.unknown_queue`: a rank of queue the device has not.
    UnknownQueue {
        /// The rank given.
        queue: u32,
    },
    /// `gpu.wait_not_submitted`: a wait for a value not submitted yet on its queue.
    WaitNotSubmitted {
        /// The value waited for.
        value: u64,
        /// The last value submitted on the queue.
        submitted: u64,
    },
    /// `gpu.upload_region_busy`: every background region is leased or waits for its value.
    UploadRegionBusy {
        /// The background regions of the ring, `gpu.upload.background_regions`.
        regions: u32,
    },
    /// `gpu.not_main_thread`: a call that touches the display layer made off the main thread.
    NotMainThread {
        /// The call.
        what: &'static str,
    },
    /// `gpu.surface.window_unavailable`: the system took the native window back.
    SurfaceWindowUnavailable,
    /// `gpu.surface.window_kind_unsupported`: a window of a kind the realization does not take.
    SurfaceWindowKindUnsupported {
        /// The kind received, in lower case (`xlib`, `win32`).
        kind: &'static str,
    },
    /// `gpu.surface.copy_unsupported`: the surface refuses `copy`, and no other path is left.
    SurfaceCopyUnsupported {
        /// Why the surface refuses `copy`.
        reason: &'static str,
        /// The refusal of `direct`, when it was tried before.
        direct: Option<ErrorCode>,
        /// The refusal of `compose`, when it was tried.
        compose: Option<ErrorCode>,
    },
    /// `gpu.surface.image_stale`: an image whose size, format or path no longer match its chain.
    SurfaceImageStale,
    /// `gpu.surface.target_time_with_link`: a target time under a live display link.
    SurfaceTargetTimeWithLink,
    /// `gpu.surface.link_ended`: a control of a display link that ended.
    SurfaceLinkEnded,
    /// `gpu.surface.link_out_of_bounds`: a value of a display link outside what the API takes.
    SurfaceLinkOutOfBounds {
        /// The value, and its bounds, in words.
        what: &'static str,
    },
    /// `gpu.device_unwatched`: the watcher of the device does not run.
    DeviceUnwatched {
        /// Why, in words.
        why: &'static str,
    },
}

impl HasErrorCode for GpuError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::AdapterBelowFloor { .. } => codes::ADAPTER_BELOW_FLOOR,
            Self::AdapterNotFound { .. } => codes::ADAPTER_NOT_FOUND,
            Self::NoUsableAdapter { .. } => codes::NO_USABLE_ADAPTER,
            Self::PathBlocked { .. } => codes::PATH_BLOCKED,
            Self::NativeRefused { .. } => codes::NATIVE_REFUSED,
            Self::TableFull { .. } => codes::TABLE_FULL,
            Self::NotResidentYet => codes::NOT_RESIDENT_YET,
            Self::StaleHandle { .. } => codes::STALE_HANDLE,
            Self::AlreadyRetiring => codes::ALREADY_RETIRING,
            Self::UseAfterDestroy { .. } => codes::USE_AFTER_DESTROY,
            Self::OutOfBounds { .. } => codes::OUT_OF_BOUNDS,
            Self::InvalidDescription { .. } | Self::MoreImagesThanMade { .. } => {
                codes::INVALID_DESCRIPTION
            }
            Self::UsageMismatch { .. } => codes::USAGE_MISMATCH,
            Self::CaseTaken => codes::CASE_TAKEN,
            Self::UploadFull { .. } => codes::UPLOAD_FULL,
            Self::RegionSubmitted => codes::REGION_SUBMITTED,
            Self::RetireFull { .. } => codes::RETIRE_FULL,
            Self::BackendAbsent { .. } => codes::BACKEND_ABSENT,
            Self::NameRefused { .. } => codes::NAME_REFUSED,
            Self::AccountRefused { .. } => codes::ACCOUNT_REFUSED,
            Self::ProcessorMemoryRefused { .. } => codes::PROCESSOR_MEMORY_REFUSED,
            Self::SettingOutOfRange { .. }
            | Self::ReservoirPastItsCeiling { .. }
            | Self::WorstImagePastMemory { .. } => codes::SETTING_OUT_OF_RANGE,
            Self::TapeFull { .. } => codes::TAPE_FULL,
            Self::QueueBusy => codes::QUEUE_BUSY,
            Self::WrongDevice { .. } => codes::WRONG_DEVICE,
            Self::ReadbackFull { .. } => codes::READBACK_FULL,
            Self::ReadbackInUse => codes::READBACK_IN_USE,
            Self::ReadbackNotRequested => codes::READBACK_NOT_REQUESTED,
            Self::ReadbackAbandoned => codes::READBACK_ABANDONED,
            Self::KeptTapeWritesReadback => codes::KEPT_TAPE_WRITES_READBACK,
            Self::PoolExhausted { .. } => codes::POOL_EXHAUSTED,
            Self::KeptTapeNamesUploadRing => codes::KEPT_TAPE_NAMES_UPLOAD_RING,
            Self::WaitInFrame { .. } => codes::WAIT_IN_FRAME,
            Self::BackgroundInFrame { .. } => codes::BACKGROUND_IN_FRAME,
            Self::WaitTimedOut { .. } => codes::WAIT_TIMED_OUT,
            Self::UnknownQueue { .. } => codes::UNKNOWN_QUEUE,
            Self::WaitNotSubmitted { .. } => codes::WAIT_NOT_SUBMITTED,
            Self::UploadRegionBusy { .. } => codes::UPLOAD_REGION_BUSY,
            Self::NotMainThread { .. } => codes::NOT_MAIN_THREAD,
            Self::SurfaceWindowUnavailable => codes::SURFACE_WINDOW_UNAVAILABLE,
            Self::SurfaceWindowKindUnsupported { .. } => codes::SURFACE_WINDOW_KIND_UNSUPPORTED,
            Self::SurfaceCopyUnsupported { .. } => codes::SURFACE_COPY_UNSUPPORTED,
            Self::SurfaceImageStale => codes::SURFACE_IMAGE_STALE,
            Self::SurfaceTargetTimeWithLink => codes::SURFACE_TARGET_TIME_WITH_LINK,
            Self::SurfaceLinkEnded => codes::SURFACE_LINK_ENDED,
            Self::SurfaceLinkOutOfBounds { .. } => codes::SURFACE_LINK_OUT_OF_BOUNDS,
            Self::DeviceUnwatched { .. } => codes::DEVICE_UNWATCHED,
        }
    }
}

impl fmt::Display for GpuError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let code = self.code();
        match self {
            Self::AdapterBelowFloor {
                adapter,
                missing,
                reason,
            } => write!(
                f,
                "{code}: adapter {adapter} misses {missing} ({reason}); choose an adapter that meets the floor"
            ),
            Self::AdapterNotFound { asked } => write!(
                f,
                "{code}: no adapter {asked}; read the adapters again and choose one of the list"
            ),
            Self::NoUsableAdapter {
                listed,
                below_floor,
                software_refused,
            } => write!(
                f,
                "{code}: {listed} listed, {below_floor} under the floor, {software_refused} refused as software"
            ),
            Self::PathBlocked { capability, reason } => {
                write!(f, "{code}: {capability} is blocked: {reason}")
            }
            Self::NativeRefused { object } => {
                write!(f, "{code}: the API refused to make {object}")
            }
            Self::TableFull {
                table,
                capacity,
                setting,
            } => write!(
                f,
                "{code}: the table of {table} is full ({capacity}, set by {setting}); give objects back or raise the setting"
            ),
            Self::NotResidentYet => write!(
                f,
                "{code}: the buffer awaits its residency; make the view again once buffer_state says ready"
            ),
            Self::StaleHandle { object } => write!(f, "{code}: the {object} is gone"),
            Self::AlreadyRetiring => write!(f, "{code}: the object is destroyed already"),
            Self::UseAfterDestroy { object } => {
                write!(f, "{code}: the {object} is named after its destruction")
            }
            Self::OutOfBounds { what } => write!(f, "{code}: {what} is out of bounds"),
            Self::InvalidDescription { reason } => {
                write!(f, "{code}: the description is refused: {reason}")
            }
            Self::MoreImagesThanMade { made } => write!(
                f,
                "{code}: the description is refused: more images than the {made} the surface was made with; make the surface again to go past {made}"
            ),
            Self::UsageMismatch { what } => {
                write!(f, "{code}: {what} asks a use the resource was not made for")
            }
            Self::CaseTaken => write!(f, "{code}: the case holds an object already"),
            Self::UploadFull { asked, left } => write!(
                f,
                "{code}: {asked} bytes asked, {left} left in the region of this image"
            ),
            Self::RegionSubmitted => write!(
                f,
                "{code}: the region was submitted already, nothing written; write into the region of the image in progress"
            ),
            Self::RetireFull { capacity } => write!(
                f,
                "{code}: the queue of retirements is full ({capacity}, set by gpu.retire.capacity); destroy again after the next service point"
            ),
            Self::BackendAbsent { asked } if *asked == BackendChoice::Auto.as_str() => write!(
                f,
                "{code}: no realization of its platform is in this binary, and auto takes only those"
            ),
            Self::BackendAbsent { asked } => {
                write!(f, "{code}: the realization {asked} is not in this binary")
            }
            Self::NameRefused { what, error } => write!(
                f,
                "{code}: {what} could not be named ({}: {error})",
                error.code()
            ),
            Self::AccountRefused { what, error } => write!(
                f,
                "{code}: {what} has no account of the memory ({}: {error})",
                error.code()
            ),
            Self::ProcessorMemoryRefused { what, bytes } => write!(
                f,
                "{code}: the system refused {bytes} bytes of processor memory for {what}; its \
                 error is in the journal, channel gpu"
            ),
            Self::SettingOutOfRange {
                key,
                value,
                lowest,
                highest,
            } => write!(
                f,
                "{code}: {key} = {value} is outside its range, {lowest} to {highest}; set it inside"
            ),
            Self::ReservoirPastItsCeiling { bytes, ceiling } => write!(
                f,
                "{code}: gpu.tape.chunks × gpu.tape.chunk_bytes is {bytes} bytes, above gpu.tape.reservoir_max_bytes ({ceiling} bytes); read it with setting.get, lower gpu.tape.chunks"
            ),
            Self::WorstImagePastMemory { bytes, allowed } => write!(
                f,
                "{code}: gpu.tape.commands_per_image gives a reservoir of {bytes} bytes for the worst image, above the memory allowed to the process ({allowed} bytes); lower it"
            ),
            Self::TapeFull { dropped, chunks } => write!(
                f,
                "{code}: the pass is refused whole, {dropped} commands lost; the reservoir of {chunks} chunks is set by gpu.tape.chunks"
            ),
            Self::QueueBusy => write!(
                f,
                "{code}: the submission token of the queue is held, nothing submitted; submit again once it is given back"
            ),
            Self::WrongDevice { object } => write!(
                f,
                "{code}: the {object} is of another device; give it to the device that made it"
            ),
            Self::ReadbackFull { slots } => write!(
                f,
                "{code}: the {slots} cases of the ring are taken; read or abandon a ticket, or make the ring larger"
            ),
            Self::ReadbackInUse => write!(
                f,
                "{code}: the case is written, borrowed or abandoned while its copy runs; read or abandon its ticket"
            ),
            Self::ReadbackNotRequested => write!(
                f,
                "{code}: nothing was asked of the case, or it was read already"
            ),
            Self::ReadbackAbandoned => {
                write!(f, "{code}: the case was abandoned; drop the ticket")
            }
            Self::KeptTapeWritesReadback => write!(
                f,
                "{code}: a tape that reads back to the processor is recorded at each image, never kept"
            ),
            Self::PoolExhausted { reservoir, size } => write!(
                f,
                "{code}: the reservoir {reservoir} of {size} places is empty; the image is skipped, nothing recorded nor submitted"
            ),
            Self::KeptTapeNamesUploadRing => write!(
                f,
                "{code}: a tape that reads the upload ring is never kept; send the lasting bytes once into a buffer of your own and keep the tape that reads it"
            ),
            Self::WaitInFrame { thread } => write!(
                f,
                "{code}: a GPU wait asked on {thread}; ask it from a background job or a tool"
            ),
            Self::BackgroundInFrame { thread } => write!(
                f,
                "{code}: a submission outside an image asked on {thread}; make it from a background job or a tool"
            ),
            Self::WaitTimedOut { value, reached } => write!(
                f,
                "{code}: the value {value} is not reached at the deadline ({reached} reached); not a hang, which gpu.watch.hang_ms says; wait again, or ask a longer delay, up to gpu.wait.max_ms"
            ),
            Self::UnknownQueue { queue } => write!(
                f,
                "{code}: the device has no queue of rank {queue}; name a queue of gpu.queue.list"
            ),
            Self::WaitNotSubmitted { value, submitted } => write!(
                f,
                "{code}: the value {value} is not submitted on its queue (the last is {submitted}); it would never come"
            ),
            Self::UploadRegionBusy { regions } => write!(
                f,
                "{code}: the {regions} background regions are leased or wait for their value; try again after the next service point, or raise gpu.upload.background_regions"
            ),
            Self::NotMainThread { what } => write!(
                f,
                "{code}: {what} touches the display layer off the main thread; call it from the main thread"
            ),
            Self::SurfaceWindowUnavailable => write!(
                f,
                "{code}: the system took the window of the surface back, nothing executed; destroy the surface and make it again when the window comes back"
            ),
            Self::SurfaceWindowKindUnsupported { kind } => write!(
                f,
                "{code}: a window of kind {kind} is not taken by this realization; give the window of the platform"
            ),
            Self::SurfaceCopyUnsupported {
                reason,
                direct,
                compose,
            } => {
                write!(f, "{code}: the surface refuses copy ({reason})")?;
                if let Some(direct) = direct {
                    write!(f, "; direct tried, refused by {direct}")?;
                }
                match compose {
                    Some(compose) => write!(f, "; compose tried, refused by {compose}")?,
                    None => write!(f, "; compose not tried")?,
                }
                write!(
                    f,
                    "; no path left, nothing made; choose a path the surface takes in gpu.surface.final_copy"
                )
            }
            Self::SurfaceImageStale => write!(
                f,
                "{code}: the size or the format of the image are no longer those of its chain; it is let go, acquire again"
            ),
            Self::SurfaceTargetTimeWithLink => write!(
                f,
                "{code}: a target time and a live display link exclude each other; present without a time, or end the link"
            ),
            Self::SurfaceLinkEnded => write!(
                f,
                "{code}: the display link ended (its surface destroyed or its link replaced); use the control of the live link"
            ),
            Self::SurfaceLinkOutOfBounds { what } => {
                write!(f, "{code}: {what} is outside what the API takes")
            }
            Self::DeviceUnwatched { why } => write!(
                f,
                "{code}: the device gives no gate of the image, {why}; start its watcher, or ask the device the module holds now"
            ),
        }
    }
}

impl std::error::Error for GpuError {}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_refusal_gives_its_own_code() {
        let refusals = [
            GpuError::AdapterBelowFloor {
                adapter: AdapterId(1),
                missing: "gpu.family.apple7",
                reason: "Mac with an Intel processor (family Mac2)",
            },
            GpuError::AdapterNotFound {
                asked: AdapterAsked::Id(AdapterId(1)),
            },
            GpuError::NoUsableAdapter {
                listed: 3,
                below_floor: 2,
                software_refused: 1,
            },
            GpuError::PathBlocked {
                capability: "alias",
                reason: "not_carried",
            },
            GpuError::NativeRefused { object: "device" },
            GpuError::TableFull {
                table: "views",
                capacity: 1_024,
                setting: "gpu.table.resource_slots",
            },
            GpuError::NotResidentYet,
            GpuError::StaleHandle { object: "buffer" },
            GpuError::AlreadyRetiring,
            GpuError::UseAfterDestroy { object: "buffer" },
            GpuError::OutOfBounds {
                what: "a placement in its heap",
            },
            GpuError::InvalidDescription {
                reason: "a buffer has bytes",
            },
            GpuError::UsageMismatch {
                what: "a view a shader writes through",
            },
            GpuError::CaseTaken,
            GpuError::UploadFull { asked: 2, left: 1 },
            GpuError::RegionSubmitted,
            GpuError::RetireFull { capacity: 1_024 },
            GpuError::BackendAbsent { asked: "metal" },
            GpuError::NameRefused {
                what: "the name of an adapter",
                error: NameError::TableFull,
            },
            GpuError::AccountRefused {
                what: "the upload ring",
                error: AccountsFull,
            },
            GpuError::ProcessorMemoryRefused {
                what: "the copy of a buffer of ranges",
                bytes: 4_096,
            },
            GpuError::SettingOutOfRange {
                key: "gpu.retire.capacity",
                value: 4,
                lowest: 1_024,
                highest: 16_777_216,
            },
            GpuError::TapeFull {
                dropped: 3,
                chunks: 16,
            },
            GpuError::QueueBusy,
            GpuError::WrongDevice { object: "batch" },
            GpuError::ReadbackFull { slots: 64 },
            GpuError::ReadbackInUse,
            GpuError::ReadbackNotRequested,
            GpuError::ReadbackAbandoned,
            GpuError::KeptTapeWritesReadback,
            GpuError::PoolExhausted {
                reservoir: "image_case",
                size: 3,
            },
            GpuError::KeptTapeNamesUploadRing,
            GpuError::WaitInFrame {
                thread: "a frame worker",
            },
            GpuError::BackgroundInFrame {
                thread: "the conductor",
            },
            GpuError::WaitTimedOut {
                value: 4,
                reached: 3,
            },
            GpuError::UnknownQueue { queue: 9 },
            GpuError::WaitNotSubmitted {
                value: 5,
                submitted: 4,
            },
            GpuError::UploadRegionBusy { regions: 1 },
            GpuError::NotMainThread {
                what: "resize_layer",
            },
            GpuError::SurfaceWindowUnavailable,
            GpuError::SurfaceWindowKindUnsupported { kind: "xlib" },
            GpuError::SurfaceCopyUnsupported {
                reason: "the layer is a target of rendering only",
                direct: None,
                compose: Some(codes::PATH_BLOCKED),
            },
            GpuError::SurfaceImageStale,
            GpuError::SurfaceTargetTimeWithLink,
            GpuError::SurfaceLinkEnded,
            GpuError::SurfaceLinkOutOfBounds {
                what: "a latency of 4 images (1 to 2)",
            },
            GpuError::DeviceUnwatched {
                why: "its watcher does not run",
            },
        ];
        assert_eq!(refusals.len(), codes::ALL.len());
        for (refusal, code) in refusals.iter().zip(codes::ALL) {
            assert_eq!(refusal.code(), **code);
            assert!(refusal.to_string().starts_with(code.as_str()));
        }
        let rank = GpuError::AdapterNotFound {
            asked: AdapterAsked::Rank(4),
        };
        assert_eq!(
            rank.to_string(),
            "gpu.adapter_not_found: no adapter rank:4; read the adapters again and choose one of the list"
        );
        assert_eq!(
            refusals[2].to_string(),
            "gpu.no_usable_adapter: 3 listed, 2 under the floor, 1 refused as software"
        );
    }
}
