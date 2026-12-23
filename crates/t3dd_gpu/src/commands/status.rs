//! What the commands `gpu.*` read: the state of the module, a resource of the world of the
//! main track that its installation places and its stop takes out. Every answer is written
//! here when something changes (the installation, a new reading of the adapters), off the
//! frame: a command reads a copy, and nothing is computed per image.

use core::sync::atomic::Ordering;
use std::sync::{Arc, Weak};

use t3dd_base::HasErrorCode;
use t3dd_ecs::{Resource, ResourceSet, World};
use t3dd_module::ServiceRequester;
use t3dd_reflect::{Reflect, Reflected};

use crate::backend::objects::NativeQueue;
use crate::device::GpuDevice;
use crate::image_gate::{DeviceId, devices_kept};
use crate::memory::heap::TrimReport;
use crate::model::capability::GpuCapabilities;
use crate::model::error::GpuError;
use crate::model::handles::AdapterId;
use crate::model::identity::{FloorVerdict, GpuAdapterInfo, OsVersion};
use crate::model::path::{PathState, Technique};
use crate::system::{AdapterChange, AdapterChoice, GpuSystem};

/// The name of the state of the module, as its installation registers it: its stable name.
pub(crate) const STATE_RESOURCE: &str = <GpuState as Resource>::DECL.desc.stable_name;

/// Fixed (format): what `gpu.status` says of a device open.
const STATE_OPEN: &str = "open";
/// Fixed (format): what `gpu.status` says of a host that opens no device.
const STATE_OFF: &str = "off";
/// Fixed (format): what `gpu.status` says of a module that waits for an adapter.
pub(crate) const STATE_BLOCKED: &str = "blocked";
/// Fixed (format): why a host opens no device.
const OFF_DETAIL: &str = t3dd_base::joined_text!(
    crate::GpuSettings::HEADLESS_NAME,
    " is none: no device in a host without a window"
);

/// Fixed (format): why the state of the module reaches no device once the module that owned it
/// is gone: what `gpu.status` says then, and what the commands of the device refuse with.
pub(crate) const CLOSED_DETAIL: &str = t3dd_base::joined_text!(
    "the device of the module ",
    crate::MODULE_NAME.0,
    " is closed"
);
/// Fixed (format): what `gpu.status` says of a fact `os.version` absent.
const OS_VERSION_ABSENT: &str = "absent";
/// Fixed (format): the verdict of an adapter at the floor, and under it.
const FLOOR_MEETS: &str = "meets";
const FLOOR_BELOW: &str = "below";
/// The state of a capability on the device, as `gpu.capability.*` write it and as the filter of
/// `gpu.capability.list` takes it: its name is the one the reflection publishes.
#[t3dd_command::command_args]
#[reflect(name = "gpu.capability_state", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum CapabilityState {
    /// Its path is the one read from the adapter (`taken`).
    #[default]
    Taken,
    /// A setting forces its path (`forced`).
    Forced,
    /// No path serves it (`blocked`).
    Blocked,
}

t3dd_base::define_choice_table!(pub(crate) CapabilityState { Taken, Forced, Blocked });

impl CapabilityState {
    /// Its name, as `gpu.capability.*` write it: the name of its rank in the reflection.
    pub(crate) fn name(self) -> &'static str {
        <Self as Reflected>::TYPE_DESC.variants[self.rank()].name
    }
}

/// A choice of adapter that named no adapter at the floor, and what was opened instead.
#[t3dd_command::command_result]
#[reflect(name = "gpu.choice_fallback", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ChoiceFallback {
    /// The choice asked, as `gpu.adapter.choice` writes it (`rank:<n>`, `id:<x>`).
    #[reflect(trusted)]
    pub(crate) asked: String,
    /// Why it named nothing: `gpu.adapter_not_found` or `gpu.adapter_below_floor`.
    #[reflect(trusted)]
    pub(crate) code: String,
}

/// What `gpu.status` answers.
#[t3dd_command::command_result]
#[reflect(name = "gpu.status_result", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct GpuStatus {
    /// `open`, `off` or `blocked`. `off` says no device to read: none in this host
    /// (`gpu.headless = none`), or the device closed, the module that owned it gone; `detail`
    /// says which.
    #[reflect(trusted)]
    pub(crate) state: String,
    /// Off, why; blocked, the capability it misses (`gpu.adapter`), its reason said by the host
    /// in its journal as it blocks the module (`module.blocked`), and the verdict of each
    /// adapter where `hint_command` reads it; empty when open.
    #[reflect(trusted)]
    pub(crate) detail: String,
    /// Blocked, the command that says more: `journal.read`, the verdict of each adapter on the
    /// channel `gpu`; empty in the other states.
    #[reflect(trusted)]
    pub(crate) hint_command: String,
    /// The realization the device opened on (`metal`, `vulkan`, `d3d12`, `console`,
    /// `reference`); empty without a device.
    #[reflect(trusted)]
    pub(crate) realization: String,
    /// The generation of API the device speaks; empty without a device.
    #[reflect(trusted)]
    pub(crate) api: String,
    /// The adapter opened, `id:<x>`; empty without a device.
    #[reflect(trusted)]
    pub(crate) adapter: String,
    /// The choice of adapter that named nothing at the floor, when the rule of `auto` was
    /// taken instead.
    pub(crate) choice_fallback: Option<ChoiceFallback>,
    /// The version of the system the identities carry, `major.minor.patch`, or `absent` when
    /// the fact `os.version` is; empty when the module holds no state (blocked); the fact
    /// itself is read by `setting.fact.list`.
    #[reflect(trusted)]
    pub(crate) os_version: String,
    /// The retirement of the objects of the device, read on it at the call.
    pub(crate) retire: RetireStatus,
    /// The epochs of the device as its last service point read them, read on it at the call.
    pub(crate) epochs: EpochsStatus,
    /// The encoding of the images of the device, read on it at the call.
    pub(crate) encode: EncodeStatus,
    /// The kept forms of the device, read on it at the call.
    pub(crate) kept: KeptStatus,
    /// The watcher of the device, read on it at the call.
    pub(crate) watch: WatchStatus,
    /// The reservoirs of the device, read on it at the call.
    pub(crate) pools: PoolsStatus,
    /// The table of the native objects of the realization, read on it at the call.
    pub(crate) native_table: NativeTableStatus,
    /// The gate of the image of the device, read on it at the call.
    pub(crate) image_gate: ImageGateStatus,
    /// The validation of the API (`gpu.validate.api`): `off` when not asked, `on` when in force,
    /// `needs_relaunch` when asked and not in force (the process is to be launched again with
    /// it); empty without a device. `gpu.validate.status` says the verifier.
    #[reflect(trusted)]
    pub(crate) api_validation: String,
    /// The check of the declared accesses at each submission
    /// (`gpu.validate.declared_accesses`): `on`, or `off`, an exception the project chose, said
    /// at the opening too; empty without a device.
    #[reflect(trusted)]
    pub(crate) declared_access_check: String,
    /// The history of the ranges of timing of the card, read on it at the call.
    pub(crate) timing: TimingHistoryStatus,
    /// The devices of this process kept until its end, their watcher having stopped waiting for
    /// a task of an image that did not leave the gate; read at the call, with or without a
    /// device.
    pub(crate) devices_kept: u64,
}

/// The history of the ranges of timing of the card, as `gpu.status` says it: read when the
/// command is called, a snapshot; `gpu.timing.get` says the ranges.
#[t3dd_command::command_result]
#[reflect(name = "gpu.timing_history_status", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct TimingHistoryStatus {
    /// Its places now: `gpu.timing.history_images` × `gpu.timing.ranges_per_image`, at most
    /// `gpu.timing.range_history_bytes` ÷ 56; 0 without a device.
    pub(crate) places: u64,
    /// The images it holds now.
    pub(crate) images_held: u32,
    /// Whether `gpu.timing.range_history_bytes`, a ceiling of safety, cut the size the
    /// settings ask: the history reaches less far back than `gpu.timing.history_ms`.
    pub(crate) capped: bool,
    /// The sizes that ceiling cut since the opening.
    pub(crate) cuts: u64,
}

/// The gate of the image of the device, as `gpu.status` says it: read when the command is
/// called, a snapshot.
#[t3dd_command::command_result]
#[reflect(name = "gpu.image_gate_status", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct ImageGateStatus {
    /// Whether the gate is closed: the device ends, no task of an image enters.
    pub(crate) closed: bool,
    /// The tasks of an image inside the gate now, each holding the device.
    pub(crate) inside: u32,
    /// The closings whose wait for the tasks inside passed `gpu.device.image_exit_warn_ms`.
    pub(crate) late_image_exits: u64,
    /// The closings whose wait passed `gpu.device.close_wait_ms`: the device kept until the end
    /// of the process.
    pub(crate) image_exits_abandoned: u64,
    /// The lists of tapes left by a fault of a node, emptied back to their case by the next
    /// image.
    pub(crate) image_tapes_recovered: u64,
    /// The lends of a list refused because a list of another output was lent
    /// (`gpu.usage_mismatch`): a fault of construction, the image ended without the card.
    pub(crate) lends_refused: u64,
}

/// The table of the native objects of the realization, as `gpu.status` says it: read when the
/// command is called, a snapshot.
#[t3dd_command::command_result]
#[reflect(name = "gpu.native_table_status", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct NativeTableStatus {
    /// The slots of the table; 0 without a device.
    pub(crate) slots: u64,
    /// The slots whose generations are spent, never given back: they serve no more; 0 without a
    /// device.
    pub(crate) spent_slots: u64,
    /// The epoch the device reached, every object retired at it or before given back at the
    /// next release; absent for a realization that keeps no epochs (the reference), and
    /// without a device.
    pub(crate) reached_epoch: Option<u64>,
}

/// The watcher of the device, as `gpu.status` says it.
#[t3dd_command::command_result]
#[reflect(name = "gpu.watch_status", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct WatchStatus {
    /// The service points ended since the opening; 0 without a device.
    pub(crate) service_points: u64,
}

/// The reservoirs of the device, as `gpu.status` says them.
#[t3dd_command::command_result]
#[reflect(name = "gpu.pools_status", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct PoolsStatus {
    /// The background reservoir of each native queue, in the order of their ranks; empty without
    /// a device.
    pub(crate) background: Vec<BackgroundReserves>,
}

/// The background reservoir of one native queue, as `gpu.status` says it: read when the command
/// is called, so a snapshot while work is in flight; only `free` equal to `places`, read at rest,
/// says every reserve came back.
#[t3dd_command::command_result]
#[reflect(name = "gpu.background_reserves", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct BackgroundReserves {
    /// The rank of the native queue.
    pub(crate) queue: u32,
    /// The reserves free at the call; 0 for a queue without a background reservoir.
    pub(crate) free: u32,
    /// The reserves the reservoir holds when every one is back, the reserves the surfaces brought
    /// included: under Metal, its starting size and the growths made; under the reference, its
    /// whole capacity from the start (the starting size × the growth allowed). Either way, `free`
    /// equal to `places` says every reserve came back. 0 for a queue without a background
    /// reservoir.
    pub(crate) places: u32,
}

/// What `pools` of `gpu.status` says of `device` now: one read of the realization per native
/// queue. Off the frame: it allocates its list.
pub(crate) fn pools_status_of(device: &GpuDevice) -> PoolsStatus {
    let backend = device.backend_ref();
    PoolsStatus {
        background: (0..device.queues().native_count())
            .map(|queue| {
                let count = backend.count_background_reserves(NativeQueue(queue));
                BackgroundReserves {
                    queue,
                    free: count.free,
                    places: count.places,
                }
            })
            .collect(),
    }
}

/// `status`, the copy written at the last change, with what `gpu.status` reads on `device` at the
/// call. Off the frame: it allocates its lists.
pub(crate) fn live_status(mut status: GpuStatus, device: &GpuDevice) -> GpuStatus {
    status.retire.waiting_on_views = device.waiting_on_views();
    status.retire.exhausted_slots = device.exhausted_slots();
    let [held_ms, open_batches, open_background, stalls] = device.epoch_reading();
    status.epochs = EpochsStatus {
        held_ms,
        open_batches,
        open_background,
        stalls,
    };
    status.encode = encode_status_of(device);
    status.kept = kept_status_of(device);
    status.watch.service_points = device.count_service_points();
    status.pools = pools_status_of(device);
    let table = device.native_table();
    status.native_table = NativeTableStatus {
        slots: table.slots,
        spent_slots: table.spent_slots,
        reached_epoch: table.reached_epoch,
    };
    status.image_gate = device.gate.reading();
    device
        .verify
        .api_validation_text()
        .clone_into(&mut status.api_validation);
    device
        .verify
        .declared_access_text()
        .clone_into(&mut status.declared_access_check);
    let timing = device.timing_counts();
    status.timing = TimingHistoryStatus {
        places: timing.history_places,
        images_held: timing.images_held,
        capped: timing.history_capped,
        cuts: timing.history_cuts,
    };
    status
}

/// The kept forms of the device, as `gpu.status` says it.
#[t3dd_command::command_result]
#[reflect(name = "gpu.kept_status", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct KeptStatus {
    /// The kept forms the realization refused for its kept reservoir empty
    /// (`gpu.pool_exhausted`), since the opening; a refusal for a table full does not count
    /// here; 0 without a device.
    pub(crate) pools_empty: u64,
}

/// The encoding of the images of the device, as `gpu.status` says it.
#[t3dd_command::command_result]
#[reflect(name = "gpu.encode_status", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct EncodeStatus {
    /// The commands the images skipped at their encoding since the opening, by reason; those
    /// skipped for a resource not resident yet are counted with the residency.
    pub(crate) skipped: SkippedCommands,
    /// The bound of the cases of image, B, fixed at the opening: the most parts of the encoding
    /// whose reserves of image have their places in `gpu.pools.max_per_queue` (at its rule,
    /// `task.max_participants`); 0 without a device.
    pub(crate) case_bound: u32,
    /// `gpu.pools.image_cases` at the opening: the parts whose reserves of image were made
    /// then; 0 without a device.
    pub(crate) image_cases: u32,
    /// The kept tapes encoded in an image instead of resubmitted since the opening (no part,
    /// no form, a form refused, past the budget of closures): a still scene reads it unchanged.
    pub(crate) kept_reencoded: u64,
    /// The parts whose reserves of image the last image had; 0 without a device.
    pub(crate) image_cases_reserved: u32,
    /// The growths of the cases of image refused at the service point since the opening, each
    /// said in the journal (channel `gpu`).
    pub(crate) image_case_growth_refused: u64,
    /// The images refused since the opening for a cycle of their waits on the submissions of
    /// the image (`ImageTapes::wait_this_image`), on every realization alike.
    pub(crate) wait_cycles: u64,
    /// The images refused since the opening for a cycle of waits that the folding of the
    /// queues alone makes, which separate queues would pass: the one refusal that depends on
    /// the machine.
    pub(crate) folded_wait_cycles: u64,
}

/// The commands skipped at their encoding since the opening, by reason; 0 without a device.
#[t3dd_command::command_result]
#[reflect(name = "gpu.skipped_commands", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct SkippedCommands {
    /// Naming an object whose handle is gone (`gpu.stale_handle`).
    pub(crate) stale_handle: u64,
    /// Naming an object destroyed (`gpu.use_after_destroy`).
    pub(crate) use_after_destroy: u64,
    /// At fault, each refused by its own code, said in the journal (channel `gpu`); an image
    /// tape that names a background region counts here.
    pub(crate) faulty: u64,
    /// Asking an operation the realization does not encode (`gpu.path_blocked`).
    pub(crate) path_blocked: u64,
}

/// What `encode` of `gpu.status` says of `device` now.
pub(crate) fn encode_status_of(device: &GpuDevice) -> EncodeStatus {
    // In the order of `SkipReason::ALL`.
    let [
        stale_handle,
        use_after_destroy,
        _not_resident,
        faulty,
        path_blocked,
    ] = device.image.skipped();
    EncodeStatus {
        skipped: SkippedCommands {
            stale_handle,
            use_after_destroy,
            faulty,
            path_blocked,
        },
        case_bound: device.image.case_bound,
        image_cases: device.image.image_cases,
        kept_reencoded: device.image.kept_reencoded(),
        // Relaxed: a count shown, never a proof.
        image_cases_reserved: device.image.reserved_parts.load(Ordering::Relaxed),
        image_case_growth_refused: device.image.image_case_growth_refused(),
        wait_cycles: device.image.wait_cycles(),
        folded_wait_cycles: device.image.folded_wait_cycles(),
    }
}

/// What `kept` of `gpu.status` says of `device` now: one atomic load.
pub(crate) fn kept_status_of(device: &GpuDevice) -> KeptStatus {
    KeptStatus {
        pools_empty: device.kept_pools_empty(),
    }
}

/// The retirement of the objects of the device, as `gpu.status` says it.
#[t3dd_command::command_result]
#[reflect(name = "gpu.retire_status", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct RetireStatus {
    /// The buffers and textures destroyed that wait on their views, which hold them until they
    /// are destroyed too; 0 without a device.
    pub(crate) waiting_on_views: u32,
    /// The cases of names exhausted since the opening, their generation at its end: they serve no
    /// more; 0 without a device.
    pub(crate) exhausted_slots: u32,
}

/// The epochs of the device, as `gpu.status` says them (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line
/// 2).
#[t3dd_command::command_result]
#[reflect(name = "gpu.epochs_status", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct EpochsStatus {
    /// Since when the epochs do not advance, in milliseconds, at the last service point that read
    /// them; 0 when they advance, when that service point read nothing, and without a device.
    pub(crate) held_ms: u64,
    /// The batches open that hold them then.
    pub(crate) open_batches: u64,
    /// Those of them that are background batches.
    pub(crate) open_background: u64,
    /// The epochs said by `gpu.epoch_stalled` since the opening.
    pub(crate) stalls: u64,
}

/// One adapter, as `gpu.adapter.list` says it.
#[t3dd_command::command_result]
#[reflect(name = "gpu.adapter_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct AdapterEntry {
    /// Its identifier, as `gpu.adapter.choice` takes it: `id:<x>`.
    #[reflect(trusted)]
    pub(crate) id: String,
    /// Its rank in the list, as `gpu.adapter.choice` takes it: `rank:<n>`.
    #[reflect(trusted)]
    pub(crate) rank: String,
    /// `discrete`, `integrated`, `virtual` or `software`.
    #[reflect(trusted)]
    pub(crate) kind: String,
    /// Its name, as its driver gives it.
    #[reflect(untrusted)]
    pub(crate) name: String,
    /// The vendor, as the API numbers it.
    pub(crate) vendor: u32,
    /// The device, as the API numbers it.
    pub(crate) device: u32,
    /// The version of its driver.
    pub(crate) driver_version: u64,
    /// The version of the system in its identity, packed: 16 bits for each of major, minor
    /// and patch.
    pub(crate) os_version: u64,
    /// The highest generation of API it carries.
    #[reflect(trusted)]
    pub(crate) api: String,
    /// Its family, as the fact `gpu.family` says it.
    #[reflect(trusted)]
    pub(crate) family: String,
    /// Whether its memory is the processor's.
    pub(crate) unified_memory: bool,
    /// Its memory, in bytes.
    pub(crate) device_bytes: u64,
    /// The budget the system gives, in bytes, as listed.
    pub(crate) budget_bytes: u64,
    /// The displays it drives, by their keys.
    pub(crate) displays: Vec<u64>,
    /// `meets` or `below`.
    #[reflect(trusted)]
    pub(crate) floor: String,
    /// Under the floor, what it misses (`gpu.family.apple7`, `system.version`); else empty.
    #[reflect(trusted)]
    pub(crate) missing: String,
    /// Under the floor, why; else empty.
    #[reflect(trusted)]
    pub(crate) reason: String,
    /// Whether the device of the module is open on it.
    pub(crate) opened: bool,
}

/// What `gpu.adapter.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "gpu.adapter_list", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct AdapterList {
    /// The adapters, in the order of the list: every one, those under the floor with what
    /// they miss.
    pub(crate) adapters: Vec<AdapterEntry>,
    /// The number of the last reading `gpu.adapter.reread` asked that is done; 0 before the
    /// first. The reading `n` is done once this is at least `n`.
    pub(crate) last_reread: u64,
    /// What the last reading of the list asked by `gpu.adapter.reread` changed.
    pub(crate) last_change: AdapterChangeEntry,
}

/// What a reading of the adapters changed.
#[t3dd_command::command_result]
#[reflect(name = "gpu.adapter_change", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct AdapterChangeEntry {
    /// The adapters the list gained, `id:<x>`; none when the reading failed.
    #[reflect(trusted)]
    pub(crate) added: Vec<String>,
    /// The adapters the list lost, `id:<x>`; none when the reading failed.
    #[reflect(trusted)]
    pub(crate) removed: Vec<String>,
    /// The code of the refusal of the backend when the last reading failed, the list kept;
    /// empty otherwise.
    #[reflect(trusted)]
    pub(crate) refused: String,
}

/// One capability of the table of paths on the device, as `gpu.capability.*` say it.
#[t3dd_command::command_result]
#[reflect(name = "gpu.capability_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CapabilityEntry {
    /// The capability, as the table of paths names it.
    #[reflect(trusted)]
    pub(crate) name: String,
    /// `taken` (read), `forced` (by a setting) or `blocked`.
    #[reflect(trusted)]
    pub(crate) state: String,
    /// The path in use; empty when blocked or turned off.
    #[reflect(trusted)]
    pub(crate) path: String,
    /// Why it is blocked; empty otherwise.
    #[reflect(trusted)]
    pub(crate) reason: String,
    /// The settings that may force it; empty when nothing does.
    #[reflect(trusted)]
    pub(crate) forced_by: String,
}

/// The limits the device read.
#[t3dd_command::command_result]
#[reflect(name = "gpu.limits", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct LimitsEntry {
    /// The cases of the table of resources.
    pub(crate) resource_slots: u32,
    /// The cases of the table of samplers.
    pub(crate) sampler_slots: u32,
    /// The largest buffer, in bytes.
    pub(crate) max_buffer_bytes: u64,
    /// The largest side of a texture of two dimensions, in pixels.
    pub(crate) max_texture_2d_side: u32,
    /// The most threads of a group.
    pub(crate) max_group_threads: u32,
    /// The size of a descriptor, in bytes; 0 where the API writes none.
    pub(crate) descriptor_bytes: u32,
    /// The step of the offset in the buffer of a copy from a texture to a buffer, in bytes.
    pub(crate) texture_to_buffer_align_bytes: u32,
    /// The step of the offset in the buffer of a copy from a buffer to a texture, in bytes.
    pub(crate) buffer_to_texture_align_bytes: u32,
    /// The step of the rows of a copy between a buffer and a texture, in bytes.
    pub(crate) copy_row_pitch_align_bytes: u32,
}

/// What `gpu.capability.list` answers.
#[t3dd_command::command_result]
#[reflect(name = "gpu.capability_list", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct CapabilityList {
    /// Each capability of the table of paths, in the order of the table.
    pub(crate) capabilities: Vec<CapabilityEntry>,
    /// The highest level of driving by the GPU in use, after `gpu.indirect.max_level`.
    pub(crate) indirect_level: u8,
    /// The limits read.
    pub(crate) limits: LimitsEntry,
}

/// What a command asked the module, read at its next service.
#[derive(Clone, Debug, Default)]
pub(crate) struct Asked {
    /// The number of the last reading of the adapters asked: one more at each
    /// `gpu.adapter.reread`; 0 before the first.
    pub(crate) reread: u64,
    /// What asks the service of the module: held here for its commands.
    pub(crate) requester: Option<ServiceRequester>,
    /// What the trims of `gpu.memory.trim` did since the last service point, which takes it:
    /// the sum of their bytes given back, and the blocks the last one saw refused (each trim
    /// takes again every block refused before it); nothing when there was none.
    pub(crate) trims: TrimReport,
    /// Whether a trim asked the upload ring back to the size of its setting: the service point
    /// takes it once the ring changed.
    pub(crate) ring_trim: bool,
}

/// The state of the module `gpu`, as its commands read it: what the device and the adapters
/// were at the last change, what the commands asked, and the device itself, which the module
/// alone owns.
#[derive(Debug, Reflect, Resource)]
#[reflect(name = "gpu.state")]
pub(crate) struct GpuState {
    pub(crate) status: GpuStatus,
    pub(crate) adapters: AdapterList,
    pub(crate) capabilities: CapabilityList,
    #[reflect(skip)]
    pub(crate) asked: Asked,
    /// The device of the module, which a command reaches through it, with its number in the
    /// module: both taken once at the preparation, after its watcher started, so that
    /// `module_devices` gives the number without reaching the device; the weak reference keeps
    /// nothing alive. `None` in a host that opens no device.
    #[reflect(skip)]
    device: Option<(DeviceId, Weak<GpuDevice>)>,
}

/// The devices of the module `gpu` in a world, each by its number in the module and a weak
/// reference that keeps nothing alive (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4): what
/// `module_devices` gives. A concrete type, read from the state of the module, without an
/// allocation; one device today, several with the lot of the several GPUs.
#[derive(Debug)]
pub struct ModuleDevices {
    /// The devices left to give.
    left: core::option::IntoIter<(DeviceId, Weak<GpuDevice>)>,
}

impl Iterator for ModuleDevices {
    type Item = (DeviceId, Weak<GpuDevice>);

    fn next(&mut self) -> Option<Self::Item> {
        self.left.next()
    }
}

/// The devices of the module `gpu` in `world`, each by its number (`DeviceId`) and a weak
/// reference, as `module_device` gives the first: none when `world` holds no state of the module
/// or when the host opens no device. One read of a resource of the world, then one copy of a weak
/// reference per device; never on the path of an image. The same rules as `module_device` hold
/// for a tool that upgrades a reference.
pub fn module_devices(world: &World) -> ModuleDevices {
    let device = world
        .resource::<GpuState>()
        .ok()
        .and_then(|state| state.device.clone());
    ModuleDevices {
        left: device.into_iter(),
    }
}

/// The device of the module `gpu` in `world`, for code outside the layer that needs it off the
/// frame (a tool, an editor, what builds the graph of an image): a copy of the weak reference the
/// state of the module holds. `None` when `world` holds no state of the module (not installed,
/// or stopped) or when the host opens no device (`gpu.headless = none`); `gpu.status` says why.
/// One read of a resource of the world and one copy of a weak reference; never on the path of an
/// image.
///
/// The module alone owns the device, and this reference keeps nothing alive. A tool upgrades it
/// for one step of its work and lets the strong reference go at the end of that step; it lets it
/// go before every service point it serves and before the stop of the host, then upgrades it
/// again: a service point may take the module down (a panic), and a device the tool still held
/// would stay open past the end of its module, closed on the tool's thread instead of its
/// watcher's. A reference that no longer upgrades says the device closed.
pub fn module_device(world: &World) -> Option<Weak<GpuDevice>> {
    Some(
        world
            .resource::<GpuState>()
            .ok()?
            .device
            .as_ref()?
            .1
            .clone(),
    )
}

/// Why the state reaches no device.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum NoDevice {
    /// The host opens none (`gpu.headless = none`).
    NotInThisHost,
    /// The device of the module is closed: the module that owned it is gone.
    Closed,
}

/// The resources of the module `gpu`, for the registry of the types of its world: its state.
/// The module declares them; the facade passes them to that registry before it freezes it.
pub(crate) static GPU_RESOURCES: ResourceSet = ResourceSet {
    module: crate::MODULE_NAME.0,
    resources: &[GpuState::DECL],
    events: &[],
};

impl GpuState {
    /// The state of a host that opens no device (`gpu.headless = none`).
    pub(crate) fn without_device(os_version: Option<OsVersion>) -> Self {
        Self {
            status: GpuStatus {
                state: STATE_OFF.to_owned(),
                detail: OFF_DETAIL.to_owned(),
                os_version: os_version_text(os_version),
                ..GpuStatus::default()
            },
            adapters: AdapterList::default(),
            capabilities: CapabilityList::default(),
            asked: Asked::default(),
            device: None,
        }
    }

    /// The state of `device`, open on `system` as `opened` says, and `requester`, what asks
    /// the service of the module. It keeps a weak reference to `device`, which the module owns.
    pub(crate) fn open(
        system: &GpuSystem,
        device: &Arc<GpuDevice>,
        opened: OpenedBy,
        requester: ServiceRequester,
    ) -> Self {
        Self {
            status: GpuStatus {
                state: STATE_OPEN.to_owned(),
                detail: String::new(),
                hint_command: String::new(),
                realization: opened.realization.to_owned(),
                api: device.identity().api.as_str().to_owned(),
                adapter: device.adapter().to_string(),
                choice_fallback: opened.fallback.map(|(asked, code)| ChoiceFallback {
                    asked: asked.to_string(),
                    code: code.as_str().to_owned(),
                }),
                os_version: os_version_text(opened.os_version),
                retire: RetireStatus::default(),
                epochs: EpochsStatus::default(),
                encode: EncodeStatus::default(),
                kept: KeptStatus::default(),
                watch: WatchStatus::default(),
                pools: PoolsStatus::default(),
                native_table: NativeTableStatus::default(),
                image_gate: ImageGateStatus::default(),
                api_validation: String::new(),
                declared_access_check: String::new(),
                timing: TimingHistoryStatus::default(),
                devices_kept: 0,
            },
            adapters: AdapterList {
                adapters: adapter_entries(system, device),
                last_reread: 0,
                last_change: AdapterChangeEntry::default(),
            },
            capabilities: capability_list(device.capabilities()),
            asked: Asked {
                reread: 0,
                requester: Some(requester),
                trims: TrimReport::default(),
                ring_trim: false,
            },
            device: Some((device.id(), Arc::downgrade(device))),
        }
    }

    /// The device of the module, while it is open: one atomic operation. The caller drops it
    /// before it returns, and never keeps it.
    pub(crate) fn device(&self) -> Result<Arc<GpuDevice>, NoDevice> {
        self.device
            .as_ref()
            .ok_or(NoDevice::NotInThisHost)?
            .1
            .upgrade()
            .ok_or(NoDevice::Closed)
    }

    /// What `gpu.status` answers now: the copy written at the last change, what waits on its
    /// views read on the device (0 without it), and the devices of the process kept. A copy that says `open` whose device is closed,
    /// the module that owned it gone, gives the form of a state without a device instead: `off`,
    /// and why; any other copy is given as it is.
    pub(crate) fn status_now(&self) -> GpuStatus {
        let mut status = match self.device() {
            Ok(device) => live_status(self.status.clone(), &device),
            Err(NoDevice::Closed) if self.status.state == STATE_OPEN => GpuStatus {
                state: STATE_OFF.to_owned(),
                detail: CLOSED_DETAIL.to_owned(),
                os_version: self.status.os_version.clone(),
                ..GpuStatus::default()
            },
            Err(_) => self.status.clone(),
        };
        status.devices_kept = devices_kept();
        status
    }

    /// Asks a new reading of the adapters: its number.
    pub(crate) fn ask_reread(&mut self) -> u64 {
        self.asked.reread = self.asked.reread.saturating_add(1);
        self.asked.reread
    }

    /// The number of the last reading of the adapters asked, when it is not done yet: one
    /// reading does every one asked before it.
    pub(crate) fn reread_due(&self) -> Option<u64> {
        let asked = self.asked.reread;
        (asked > self.adapters.last_reread).then_some(asked)
    }

    /// Writes what the reading `number` of the adapters of `system` gave: the list as it is
    /// now, and what changed; or the refusal of the backend, the list kept and nothing said
    /// changed.
    pub(crate) fn read_again(
        &mut self,
        system: &GpuSystem,
        device: &GpuDevice,
        number: u64,
        reading: Result<AdapterChange, GpuError>,
    ) {
        self.adapters.last_reread = number;
        let last = &mut self.adapters.last_change;
        match reading {
            Ok(change) => {
                let ids = |ids: &[AdapterId]| ids.iter().map(ToString::to_string).collect();
                last.added = ids(&change.added);
                last.removed = ids(&change.removed);
                last.refused.clear();
                self.adapters.adapters = adapter_entries(system, device);
            }
            Err(error) => {
                last.added.clear();
                last.removed.clear();
                last.refused = error.code().as_str().to_owned();
            }
        }
    }
}

/// How the device of the module was opened: on which realization, from which choice, with
/// which version of the system.
#[derive(Clone, Copy, Debug)]
pub(crate) struct OpenedBy {
    /// The value of `gpu.backend` of the realization.
    pub(crate) realization: &'static str,
    /// The choice that named nothing at the floor, and why, when `auto` was taken instead.
    pub(crate) fallback: Option<(AdapterChoice, t3dd_base::ErrorCode)>,
    /// The version of the system, from the fact `os.version`.
    pub(crate) os_version: Option<OsVersion>,
}

/// `version` as `gpu.status` writes it.
fn os_version_text(version: Option<OsVersion>) -> String {
    version.map_or_else(
        || OS_VERSION_ABSENT.to_owned(),
        |version| format!("{}.{}.{}", version.major, version.minor, version.patch),
    )
}

/// The adapters of `system`, `device` open on one of them.
fn adapter_entries(system: &GpuSystem, device: &GpuDevice) -> Vec<AdapterEntry> {
    system
        .adapters()
        .iter()
        .enumerate()
        .map(|(rank, adapter)| adapter_entry(rank, adapter, device))
        .collect()
}

/// The entry of `adapter`, at `rank` in its list.
fn adapter_entry(rank: usize, adapter: &GpuAdapterInfo, device: &GpuDevice) -> AdapterEntry {
    let rank = t3dd_base::saturated_u32(rank);
    let (floor, missing, reason) = match adapter.floor {
        FloorVerdict::Meets => (FLOOR_MEETS, "", ""),
        FloorVerdict::Below { missing, reason } => (FLOOR_BELOW, missing, reason),
    };
    let profile = &adapter.profile;
    AdapterEntry {
        id: adapter.id.to_string(),
        rank: AdapterChoice::Rank(rank).to_string(),
        kind: adapter.kind.as_str().to_owned(),
        name: adapter.name.text().to_owned(),
        vendor: adapter.driver.vendor,
        device: adapter.driver.device,
        driver_version: adapter.driver.driver_version,
        os_version: adapter.driver.os_version,
        api: adapter.driver.api.as_str().to_owned(),
        family: profile.family.to_owned(),
        unified_memory: adapter.unified_memory,
        device_bytes: profile.memory.device_bytes,
        budget_bytes: profile.memory.budget_bytes,
        displays: adapter.displays.iter().map(|display| display.0).collect(),
        floor: floor.to_owned(),
        missing: missing.to_owned(),
        reason: reason.to_owned(),
        opened: device.adapter() == adapter.id,
    }
}

/// The capabilities of a device, in the order of the table of paths.
fn capability_list(capabilities: &GpuCapabilities) -> CapabilityList {
    let limits = capabilities.profile().limits;
    CapabilityList {
        capabilities: Technique::ALL
            .into_iter()
            .map(|technique| capability_entry(technique, capabilities.path(technique)))
            .collect(),
        indirect_level: capabilities.indirect_level(),
        limits: LimitsEntry {
            resource_slots: limits.resource_slots,
            sampler_slots: limits.sampler_slots,
            max_buffer_bytes: limits.max_buffer_bytes,
            max_texture_2d_side: limits.max_texture_2d_side,
            max_group_threads: limits.max_group_threads,
            descriptor_bytes: limits.descriptor_bytes,
            texture_to_buffer_align_bytes: limits.texture_to_buffer_align_bytes,
            buffer_to_texture_align_bytes: limits.buffer_to_texture_align_bytes,
            copy_row_pitch_align_bytes: limits.copy_row_pitch_align_bytes,
        },
    }
}

/// The entry of `technique`, in `state`.
fn capability_entry(technique: Technique, state: PathState) -> CapabilityEntry {
    let (said, reason) = match state {
        PathState::Taken(_) => (CapabilityState::Taken, ""),
        PathState::Forced(_) => (CapabilityState::Forced, ""),
        PathState::Blocked(reason) => (CapabilityState::Blocked, reason.text()),
    };
    CapabilityEntry {
        name: technique.name().to_owned(),
        state: said.name().to_owned(),
        path: state
            .path()
            .map_or_else(String::new, |path| path.name().to_owned()),
        reason: reason.to_owned(),
        forced_by: technique.row().forced_by.to_owned(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::backend::DeviceOptions;
    use crate::queue::QueueRole;
    use crate::retire::tests::device;

    /// `native_table` of `gpu.status` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 9 (d)), on the
    /// reference: its slots, none spent, no epochs. Fault seen failing: the field not filled,
    /// the command says 0 slots.
    #[test]
    fn status_says_the_native_table() {
        let device = device(&DeviceOptions::default());
        let status = live_status(GpuStatus::default(), &device);
        let table = device.native_table();
        assert!(table.slots > 0, "{table:?}");
        assert_eq!(
            status.native_table,
            NativeTableStatus {
                slots: table.slots,
                spent_slots: 0,
                reached_epoch: None,
            }
        );
    }

    /// `timing` of `gpu.status` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/015-gpu-temps-gpu-marqueurs-diagnostic-en.md` line 5): the size of the
    /// history of the ranges, and a ceiling that cuts it said and counted. Fault seen failing:
    /// the cut said by `gpu.timing.get` alone.
    #[test]
    fn the_status_says_the_history_of_the_times_and_its_cuts() {
        use crate::settings::timing::GpuTimingSettings;
        let device = device(&DeviceOptions::default());
        let status = live_status(GpuStatus::default(), &device);
        assert_eq!(
            status.timing,
            TimingHistoryStatus {
                places: 64_000,
                images_held: 2_000,
                capped: false,
                cuts: 0,
            }
        );
        let resized = device.timing.carry(&GpuTimingSettings {
            range_history_bytes: 65_536,
            ..GpuTimingSettings::default()
        });
        assert!(resized, "a size asked anew");
        device.serve_timing();
        let status = live_status(GpuStatus::default(), &device);
        assert_eq!(
            status.timing,
            TimingHistoryStatus {
                places: 65_536 / 56,
                images_held: 65_536 / 56 / 32,
                capped: true,
                cuts: 1,
            }
        );
    }

    /// `pools.background` of `gpu.status` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 5 (c)): one
    /// entry per native queue, in their order; at rest, the background reservoir of the main
    /// queue of the reference full, every other queue without one. Fault seen failing: the entries
    /// read on the main queue alone, each queue says its reserves.
    #[test]
    fn the_status_says_the_background_reserves_of_each_queue() {
        let device = device(&DeviceOptions::default());
        let queues = device.queues();
        let main = queues.native(QueueRole::Main).0;
        let pools = pools_status_of(&device);
        let ranks: Vec<u32> = pools.background.iter().map(|entry| entry.queue).collect();
        assert_eq!(ranks, (0..queues.native_count()).collect::<Vec<_>>());
        for entry in &pools.background {
            if entry.queue == main {
                assert!(entry.places > 0, "{entry:?}");
                assert_eq!(entry.free, entry.places, "at rest: {entry:?}");
            } else {
                assert_eq!((entry.free, entry.places), (0, 0), "{entry:?}");
            }
        }
    }
}
