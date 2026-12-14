//! The table of paths: for each capability, the chain of paths each family of API offers, in
//! the order of preference, its fallback, and how a setting forces it.
//!
//! A path is a byte, the rank of its name in one table of names: a capability is read in a
//! frame by one indexed load and compared by one byte, never by a text. The names serve the
//! commands, the messages and the settings only.

use core::fmt;

use t3dd_base::{is_name_segment, same_text};

use crate::model::identity::ApiFamily;
use crate::settings::base::{GpuPathSettings, PathForceChoice};

/// A path: the rank of its name in `PATH_NAMES`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct PathId(u8);

/// Writes the one table of path names and one constant of `PathId` per name, in the same
/// order: a name is written once.
macro_rules! path_names {
    ($($constant:ident = $name:literal,)*) => {
        /// Fixed (format): the names of the paths, by rank; `off` is rank 0.
        static PATH_NAMES: &[&str] = &[$($name,)*];

        impl PathId {
            $(
                #[doc = concat!("The path `", $name, "`.")]
                pub const $constant: Self = Self::of($name);
            )*
        }
    };
}

path_names! {
    OFF = "off",
    ARGUMENT_TABLE = "argument_table",
    ARGUMENT_BUFFER = "argument_buffer",
    DESCRIPTOR_HEAP = "descriptor_heap",
    DESCRIPTOR_BUFFER = "descriptor_buffer",
    DESCRIPTOR_INDEXING = "descriptor_indexing",
    KIT = "kit",
    BOUNDED = "bounded",
    SHARED_EVENT = "shared_event",
    TIMELINE_SEMAPHORE = "timeline_semaphore",
    FENCE = "fence",
    FOLDED_QUEUE = "folded_queue",
    QUEUE_BARRIER = "queue_barrier",
    FENCE_AND_MEMORY_BARRIER = "fence_and_memory_barrier",
    SYNCHRONIZATION2 = "synchronization2",
    ENHANCED_BARRIER = "enhanced_barrier",
    IMPLICIT = "implicit",
    SECOND_QUEUE = "second_queue",
    COMPUTE_FAMILY = "compute_family",
    COMPUTE_QUEUE = "compute_queue",
    MAIN_QUEUE = "main_queue",
    COPY_QUEUE = "copy_queue",
    TRANSFER_FAMILY = "transfer_family",
    GLOBAL_PRIORITY = "global_priority",
    IDLE_PRIORITY = "idle_priority",
    SLICES = "slices",
    ICB_RANGE_ADDRESS = "icb_range_address",
    ICB_RANGE_OFFSET = "icb_range_offset",
    DRAW_INDIRECT_COUNT = "draw_indirect_count",
    MULTI_DRAW_ZEROED = "multi_draw_zeroed",
    EXECUTE_INDIRECT = "execute_indirect",
    DRAW_INDIRECT = "draw_indirect",
    INDIRECT_LOOP = "indirect_loop",
    INDIRECT_PIPELINE_COMMANDS = "indirect_pipeline_commands",
    GENERATED_COMMANDS = "generated_commands",
    EXECUTE_INDIRECT_STATE = "execute_indirect_state",
    SHADER_ENQUEUE = "shader_enqueue",
    WORK_GRAPHS = "work_graphs",
    MESH_SHADER = "mesh_shader",
    COMPUTE_AND_INDIRECT = "compute_and_indirect",
    MEMORYLESS = "memoryless",
    LAZILY_ALLOCATED = "lazily_allocated",
    RENDER_PASS = "render_pass",
    SEPARATE_PASSES = "separate_passes",
    PLACEMENT_HEAP = "placement_heap",
    BOUND_AT_OFFSET = "bound_at_offset",
    PLACED = "placed",
    DEDICATED = "dedicated",
    PLACEMENT_SPARSE = "placement_sparse",
    SPARSE_TEXTURE = "sparse_texture",
    SPARSE_BINDING = "sparse_binding",
    RESERVED = "reserved",
    SOFTWARE_TABLE = "software_table",
    SAMPLER_FEEDBACK = "sampler_feedback",
    SOFTWARE_FEEDBACK = "software_feedback",
    IO_QUEUE = "io_queue",
    DIRECT_STORAGE = "direct_storage",
    ENGINE_READ_AND_UPLOAD = "engine_read_and_upload",
    INTERSECTOR = "intersector",
    RAY_QUERY = "ray_query",
    DXR = "dxr",
    SOFTWARE_RAYS = "software_rays",
    TENSOR = "tensor",
    SIMDGROUP_MATRIX = "simdgroup_matrix",
    COOPERATIVE_MATRIX = "cooperative_matrix",
    SHADER_MODEL_MATRIX = "shader_model_matrix",
    PLAIN_COMPUTE = "plain_compute",
    RASTERIZATION_RATE_MAP = "rasterization_rate_map",
    FRAGMENT_SHADING_RATE = "fragment_shading_rate",
    VARIABLE_RATE_SHADING = "variable_rate_shading",
    FULL_RATE = "full_rate",
    COUNTER_HEAP = "counter_heap",
    STAGE_BOUNDARY_SAMPLES = "stage_boundary_samples",
    TIMESTAMP_QUERY = "timestamp_query",
    COMMAND_BUFFER = "command_buffer",
    MARKERS_AND_ENCODER_STATUS = "markers_and_encoder_status",
    DEVICE_FAULT = "device_fault",
    DRED = "dred",
    DEVICE_LOST_REPORT = "device_lost_report",
    MARKERS_ONLY = "markers_only",
    PIPELINE_ARCHIVE = "pipeline_archive",
    BINARY_ARCHIVE = "binary_archive",
    PIPELINE_BINARY = "pipeline_binary",
    PIPELINE_CACHE = "pipeline_cache",
    PIPELINE_LIBRARY = "pipeline_library",
    COMPILE_AT_LOAD = "compile_at_load",
    EXTERNAL_MEMORY = "external_memory",
    SHARED_HEAP = "shared_heap",
    SINGLE_GPU = "single_gpu",
    SHARED_SURFACE = "shared_surface",
    SHARED_HANDLE = "shared_handle",
    CPU_COPY = "cpu_copy",
    VERTEX_AMPLIFICATION = "vertex_amplification",
    MULTIVIEW = "multiview",
    VIEW_INSTANCING = "view_instancing",
    PASS_PER_VIEW = "pass_per_view",
    ATOMIC64 = "atomic64",
    SHADER_INT64 = "shader_int64",
    TWO_WRITES = "two_writes",
    DEPTH_COPY = "depth_copy",
    WHOLE_SUBRESOURCE_COPY = "whole_subresource_copy",
    FORWARD_PROGRESS = "forward_progress",
    LOCK_FREE = "lock_free",
    EXTENDED_RANGE = "extended_range",
    SWAPCHAIN_COLORSPACE = "swapchain_colorspace",
    DXGI_COLORSPACE = "dxgi_colorspace",
    BROWSER = "browser",
    SDR = "sdr",
    COMPOSITOR_SERVICES = "compositor_services",
    OPENXR_VULKAN = "openxr_vulkan",
    OPENXR_D3D12 = "openxr_d3d12",
}

// Every rank fits the byte of a `PathId`; every name is one segment of a name of the engine,
// and none is written twice (`PathId::of` takes the first).
const _: () = {
    assert!(PATH_NAMES.len() <= 1 << u8::BITS);
    let mut rank = 0;
    while rank < PATH_NAMES.len() {
        assert!(is_name_segment(PATH_NAMES[rank]));
        let mut other = rank + 1;
        while other < PATH_NAMES.len() {
            assert!(!same_text(
                PATH_NAMES[rank].as_bytes(),
                PATH_NAMES[other].as_bytes()
            ));
            other += 1;
        }
        rank += 1;
    }
};

impl PathId {
    /// The path named `name`; a name outside the table fails the build.
    const fn of(name: &str) -> Self {
        let mut rank = 0;
        while rank < PATH_NAMES.len() {
            if same_text(PATH_NAMES[rank].as_bytes(), name.as_bytes()) {
                return Self(rank as u8);
            }
            rank += 1;
        }
        panic!("a path is named in PATH_NAMES")
    }

    /// Its name: for the commands, the messages and the settings. Constant: the names the
    /// boundary of Metal writes are held equal to it at compile time (`t3dd_gpu_metal`).
    pub const fn name(self) -> &'static str {
        PATH_NAMES[self.0 as usize]
    }
}

impl fmt::Display for PathId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Why a capability has no path.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum BlockReason {
    /// The device carries none of its links, and its row has no fallback.
    NotCarried,
    /// A setting asks for a link the device does not carry.
    ForcedNotCarried,
    /// The module that brings it is not chosen.
    ModuleNotChosen,
}

impl BlockReason {
    /// Its text, for the commands and the refusals.
    pub const fn text(self) -> &'static str {
        match self {
            Self::NotCarried => "not_carried",
            Self::ForcedNotCarried => "forced_not_carried",
            Self::ModuleNotChosen => "module_not_chosen",
        }
    }
}

/// The state of one capability on one device: two bytes.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PathState {
    /// The path chosen by what was read.
    Taken(PathId),
    /// The path a setting forced (`PathId::OFF` when it turned the capability off).
    Forced(PathId),
    /// No path, and why.
    Blocked(BlockReason),
}

const _: () = assert!(core::mem::size_of::<PathState>() == core::mem::size_of::<u16>());

impl PathState {
    /// The path in use, if any: `None` when blocked or turned off.
    pub fn path(self) -> Option<PathId> {
        match self {
            Self::Taken(path) | Self::Forced(path) if path != PathId::OFF => Some(path),
            Self::Taken(_) | Self::Forced(_) | Self::Blocked(_) => None,
        }
    }
}

/// How a setting asks a capability to go.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub(crate) enum PathForce {
    /// Follow what the device carries.
    #[default]
    Follow,
    /// The first link the device carries, or blocked.
    Native,
    /// Its fallback, whatever the device carries.
    Fallback,
    /// Turned off.
    Off,
}

/// One link of a chain: a path, and whether only Metal 4 speaks it.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Link {
    /// The path.
    pub path: PathId,
    /// Whether the link is Metal 4 only: left out when the device speaks Metal 3.
    pub metal4_only: bool,
}

/// The links of a cell a device carries: bit `i` is link `i` of the cell of its column.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct LinkSet(u8);

impl LinkSet {
    /// No link.
    pub const NONE: Self = Self(0);
    /// Every link.
    pub const ALL: Self = Self(u8::MAX);

    /// This set with link `rank` of the cell carried too: how a realization writes what it
    /// read, link by link (`Technique::row`, `PathRow::cell`). A rank past the links a set
    /// holds is past every cell and adds nothing, as `carries` reads nothing there.
    pub const fn with(self, rank: usize) -> Self {
        if rank < u8::BITS as usize {
            Self(self.0 | 1 << rank)
        } else {
            self
        }
    }

    /// Whether link `rank` is carried.
    pub const fn carries(self, rank: usize) -> bool {
        rank < u8::BITS as usize && self.0 & (1 << rank) != 0
    }
}

/// One line of the table of paths.
#[derive(Clone, Copy, Debug)]
pub struct PathRow {
    /// The capability, as the commands and the key of `gpu.path.force` name it.
    pub(crate) capability: &'static str,
    /// The settings that force it; empty when nothing forces it.
    pub(crate) forced_by: &'static str,
    /// The chain of each column, in the order of `ApiFamily::ALL`, most preferred first;
    /// empty where the family has no native path.
    pub(crate) cells: [&'static [Link]; ApiFamily::ALL.len()],
    /// Its fallback, when no link is carried.
    pub(crate) fallback: Option<PathId>,
    /// What forces its native chain, if a setting may.
    pub(crate) native_force: Option<ForceBy>,
    /// What forces its fallback, if a setting may.
    pub(crate) fallback_force: Option<ForceBy>,
    /// Whether a setting may turn it off.
    pub(crate) may_turn_off: bool,
    /// The refusal of a value of `gpu.path.force` outside the row, with the values it takes;
    /// empty for a row that key does not force.
    pub(crate) force_refusal: &'static str,
}

/// What forces a row to one of its paths.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum ForceBy {
    /// A setting of the row's own, whose type says which of its values asks which force.
    OwnSetting,
    /// This value of `gpu.path.force`.
    PathForce(PathForceChoice),
}

impl PathRow {
    /// The chain of the column `family`.
    pub fn cell(&self, family: ApiFamily) -> &'static [Link] {
        self.cells[family.rank()]
    }

    /// The force a value of `gpu.path.force` asks of this row (`auto` follows); `None` when
    /// the row does not take that value. One byte compared per force.
    pub(crate) fn force_named(&self, value: PathForceChoice) -> Option<PathForce> {
        let by = Some(ForceBy::PathForce(value));
        if value == PathForceChoice::Auto {
            Some(PathForce::Follow)
        } else if self.native_force == by {
            Some(PathForce::Native)
        } else if self.fallback_force == by {
            Some(PathForce::Fallback)
        } else if self.may_turn_off && value == PathForceChoice::Off {
            Some(PathForce::Off)
        } else {
            None
        }
    }

    /// Whether a setting may ask `force` of this row.
    pub(crate) fn takes(&self, force: PathForce) -> bool {
        match force {
            PathForce::Follow => true,
            PathForce::Native => self.native_force.is_some(),
            PathForce::Fallback => self.fallback_force.is_some(),
            PathForce::Off => self.may_turn_off,
        }
    }
}

/// The template of `gpu.path.force.*`, by its declaration, around its key: the name of the
/// setting of one capability is the first part (its dot last), the capability, then the second.
const PATH_FORCE_PARTS: (&str, &str) =
    t3dd_settings::key_template_parts(GpuPathSettings::FORCE_NAME);
/// The keyed setting that forces the rows without a setting of their own, as the rows and the
/// cause of a refusal name it: the first part of its template, less the dot that leads to the key.
pub(crate) const PATH_FORCE_SETTING: &str = {
    let head = PATH_FORCE_PARTS.0;
    let (setting, dot) = head.split_at(head.len() - KEY_DOT.len());
    assert!(
        same_text(dot.as_bytes(), KEY_DOT.as_bytes()) && PATH_FORCE_PARTS.1.is_empty(),
        "the key of a setting per key is its last segment"
    );
    setting
};
/// Fixed (format): the separator of the segments of a name, before the key of a setting per key.
const KEY_DOT: &str = ".";
/// Fixed (format): what follows the capability in that refusal.
const REFUSAL_TAKES: &str = " takes: ";
/// Fixed (format): what separates two values in that refusal.
const REFUSAL_SEPARATOR: &str = ", ";

/// The length of the refusal of `capability`, which takes `values`.
const fn refusal_len(capability: &str, values: &[PathForceChoice]) -> usize {
    let mut len = PATH_FORCE_PARTS.0.len()
        + capability.len()
        + PATH_FORCE_PARTS.1.len()
        + REFUSAL_TAKES.len();
    let mut at = 0;
    while at < values.len() {
        if at > 0 {
            len += REFUSAL_SEPARATOR.len();
        }
        len += values[at].as_str().len();
        at += 1;
    }
    len
}

/// The refusal of `capability`, which takes `values`, by the names the reflection gives them:
/// `gpu.path.force.<capability> takes: auto, ...`. Built at compile time.
const fn refusal_bytes<const N: usize>(capability: &str, values: &[PathForceChoice]) -> [u8; N] {
    let mut out = [0; N];
    let mut end = t3dd_base::put_text(&mut out, 0, PATH_FORCE_PARTS.0);
    end = t3dd_base::put_text(&mut out, end, capability);
    end = t3dd_base::put_text(&mut out, end, PATH_FORCE_PARTS.1);
    end = t3dd_base::put_text(&mut out, end, REFUSAL_TAKES);
    let mut at = 0;
    while at < values.len() {
        if at > 0 {
            end = t3dd_base::put_text(&mut out, end, REFUSAL_SEPARATOR);
        }
        end = t3dd_base::put_text(&mut out, end, values[at].as_str());
        at += 1;
    }
    out
}

/// `bytes` as a text; a refusal is built from texts, so it always is one.
const fn refusal_text(bytes: &'static [u8]) -> &'static str {
    match core::str::from_utf8(bytes) {
        Ok(text) => text,
        Err(_) => panic!("a refusal is built from texts"),
    }
}

/// A capability: one line of the table of paths.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Technique {
    /// The binding by tables.
    Binding,
    /// The synchronisation between queues.
    QueueSync,
    /// The cuts of synchronisation within a queue.
    Cuts,
    /// The asynchronous compute queue.
    AsyncCompute,
    /// The copy queue.
    CopyQueue,
    /// The background queue at low priority.
    BackgroundQueue,
    /// Driving by the GPU, level 1: a count of draws written by the GPU.
    IndirectLevel1,
    /// Driving by the GPU, level 2: a pipeline per command.
    IndirectLevel2,
    /// Driving by the GPU, level 3: work graphs.
    IndirectLevel3,
    /// Mesh and amplification shaders.
    Mesh,
    /// The tile memory.
    TileMemory,
    /// The alias of transients.
    Alias,
    /// Sparse resources.
    Sparse,
    /// Sampler feedback.
    SamplerFeedback,
    /// The direct read of a file to the card.
    FileToGpu,
    /// Rays.
    Rays,
    /// Cooperative matrices, packed dot products.
    CooperativeMatrix,
    /// Variable rate shading, fragment density.
    VariableRate,
    /// GPU time.
    Timing,
    /// The diagnosis of a fault.
    FaultDiagnosis,
    /// The native pipeline cache.
    NativePipelineCache,
    /// Several GPUs.
    MultiGpu,
    /// Surfaces shared between processes.
    SharedSurface,
    /// Several views, amplification.
    Multiview,
    /// 64-bit atomics.
    Atomic64,
    /// The guaranteed forward progress of compute threads.
    ForwardProgress,
    /// HDR up to the display.
    HdrOutput,
    /// The session of a headset.
    XrSession,
    /// The copy of rows into a texture of depth.
    DepthTextureCopy,
    /// The copies out of a texture of depth: its reading into a buffer or a case, its copy
    /// into another texture of depth of its format.
    DepthTextureRead,
}

/// A link every generation speaks.
const fn link(path: PathId) -> Link {
    Link {
        path,
        metal4_only: false,
    }
}

/// A link only Metal 4 speaks.
const fn metal4(path: PathId) -> Link {
    Link {
        path,
        metal4_only: true,
    }
}

/// A row nothing forces.
const fn unforced(
    capability: &'static str,
    cells: [&'static [Link]; ApiFamily::ALL.len()],
    fallback: Option<PathId>,
) -> PathRow {
    PathRow {
        capability,
        forced_by: "",
        cells,
        fallback,
        native_force: None,
        fallback_force: None,
        may_turn_off: false,
        force_refusal: "",
    }
}

/// A row `gpu.path.force` forces: to its native chain (`Native`, or the value given), and off
/// or to its fallback (by the value given). Its refusal is built here from the same values,
/// by the names the reflection gives them: the names are written once, by their type.
macro_rules! forced_by_path {
    (@row $capability:literal, $cells:expr, $fallback:expr, $native:ident,
     $fallback_force:expr, $may_turn_off:literal, $last:ident) => {
        PathRow {
            capability: $capability,
            forced_by: PATH_FORCE_SETTING,
            cells: $cells,
            fallback: Some($fallback),
            native_force: Some(ForceBy::PathForce(PathForceChoice::$native)),
            fallback_force: $fallback_force,
            may_turn_off: $may_turn_off,
            force_refusal: {
                const VALUES: &[PathForceChoice] = &[
                    PathForceChoice::Auto,
                    PathForceChoice::$native,
                    PathForceChoice::$last,
                ];
                static TEXT: [u8; refusal_len($capability, VALUES)] =
                    refusal_bytes($capability, VALUES);
                refusal_text(&TEXT)
            },
        }
    };
    ($capability:literal, $cells:expr, $fallback:expr) => {
        forced_by_path!(@row $capability, $cells, $fallback, Native, None, true, Off)
    };
    ($capability:literal, $cells:expr, $fallback:expr, native $native:ident) => {
        forced_by_path!(@row $capability, $cells, $fallback, $native, None, true, Off)
    };
    ($capability:literal, $cells:expr, $fallback:expr, fallback $fallback_force:ident) => {
        forced_by_path!(
            @row $capability, $cells, $fallback, Native,
            Some(ForceBy::PathForce(PathForceChoice::$fallback_force)), false, $fallback_force
        )
    };
}

/// The one link of every cell of the console column: the kit's interface.
const KIT: &[Link] = &[link(PathId::KIT)];
/// No native path.
const NONE: &[Link] = &[];

/// The table of paths, one row per `Technique`, in its order. Columns: Metal, Vulkan,
/// Direct3D 12, console, WebGPU (simulated: the export's contract).
static PATH_TABLE: [PathRow; Technique::COUNT] = [
    PathRow {
        capability: "binding",
        forced_by: t3dd_base::joined_text!(
            crate::GpuVulkanSettings::BINDING_NAME,
            ", ",
            crate::GpuMetalSettings::API_NAME
        ),
        cells: [
            &[
                metal4(PathId::ARGUMENT_TABLE),
                link(PathId::ARGUMENT_BUFFER),
            ],
            &[
                link(PathId::DESCRIPTOR_HEAP),
                link(PathId::DESCRIPTOR_BUFFER),
                link(PathId::DESCRIPTOR_INDEXING),
            ],
            &[link(PathId::DESCRIPTOR_HEAP)],
            KIT,
            &[link(PathId::BOUNDED)],
        ],
        fallback: None,
        native_force: None,
        fallback_force: None,
        may_turn_off: false,
        force_refusal: "",
    },
    unforced(
        "queue_sync",
        [
            &[link(PathId::SHARED_EVENT)],
            &[link(PathId::TIMELINE_SEMAPHORE)],
            &[link(PathId::FENCE)],
            KIT,
            NONE,
        ],
        Some(PathId::FOLDED_QUEUE),
    ),
    unforced(
        "cuts",
        [
            &[
                metal4(PathId::QUEUE_BARRIER),
                link(PathId::FENCE_AND_MEMORY_BARRIER),
            ],
            &[link(PathId::SYNCHRONIZATION2)],
            &[link(PathId::ENHANCED_BARRIER)],
            KIT,
            &[link(PathId::IMPLICIT)],
        ],
        None,
    ),
    PathRow {
        capability: "async_compute",
        forced_by: crate::GpuQueueSettings::COMPUTE_NAME,
        cells: [
            &[link(PathId::SECOND_QUEUE)],
            &[link(PathId::COMPUTE_FAMILY)],
            &[link(PathId::COMPUTE_QUEUE)],
            KIT,
            NONE,
        ],
        fallback: Some(PathId::MAIN_QUEUE),
        native_force: Some(ForceBy::OwnSetting),
        fallback_force: Some(ForceBy::OwnSetting),
        may_turn_off: false,
        force_refusal: "",
    },
    PathRow {
        capability: "copy_queue",
        forced_by: crate::GpuQueueSettings::COPY_NAME,
        cells: [
            &[link(PathId::COPY_QUEUE)],
            &[link(PathId::TRANSFER_FAMILY)],
            &[link(PathId::COPY_QUEUE)],
            KIT,
            NONE,
        ],
        fallback: Some(PathId::MAIN_QUEUE),
        native_force: Some(ForceBy::OwnSetting),
        fallback_force: Some(ForceBy::OwnSetting),
        may_turn_off: false,
        force_refusal: "",
    },
    PathRow {
        capability: "background_queue",
        forced_by: crate::GpuQueueSettings::BACKGROUND_NAME,
        cells: [
            NONE,
            &[link(PathId::GLOBAL_PRIORITY)],
            &[link(PathId::IDLE_PRIORITY)],
            KIT,
            NONE,
        ],
        fallback: Some(PathId::SLICES),
        native_force: Some(ForceBy::OwnSetting),
        fallback_force: Some(ForceBy::OwnSetting),
        may_turn_off: true,
        force_refusal: "",
    },
    PathRow {
        capability: "indirect_level1",
        forced_by: crate::GpuIndirectSettings::MAX_LEVEL_NAME,
        cells: [
            &[
                metal4(PathId::ICB_RANGE_ADDRESS),
                link(PathId::ICB_RANGE_OFFSET),
            ],
            &[
                link(PathId::DRAW_INDIRECT_COUNT),
                link(PathId::MULTI_DRAW_ZEROED),
            ],
            &[link(PathId::EXECUTE_INDIRECT)],
            KIT,
            &[link(PathId::DRAW_INDIRECT)],
        ],
        fallback: Some(PathId::INDIRECT_LOOP),
        native_force: None,
        fallback_force: None,
        may_turn_off: false,
        force_refusal: "",
    },
    PathRow {
        capability: "indirect_level2",
        forced_by: crate::GpuIndirectSettings::MAX_LEVEL_NAME,
        cells: [
            &[link(PathId::INDIRECT_PIPELINE_COMMANDS)],
            &[link(PathId::GENERATED_COMMANDS)],
            &[link(PathId::EXECUTE_INDIRECT_STATE)],
            KIT,
            NONE,
        ],
        fallback: None,
        native_force: None,
        fallback_force: None,
        may_turn_off: true,
        force_refusal: "",
    },
    PathRow {
        capability: "indirect_level3",
        forced_by: crate::GpuIndirectSettings::MAX_LEVEL_NAME,
        cells: [
            NONE,
            &[link(PathId::SHADER_ENQUEUE)],
            &[link(PathId::WORK_GRAPHS)],
            NONE,
            NONE,
        ],
        fallback: None,
        native_force: None,
        fallback_force: None,
        may_turn_off: true,
        force_refusal: "",
    },
    PathRow {
        capability: "mesh",
        forced_by: crate::GpuMeshSettings::MODE_NAME,
        cells: [
            &[link(PathId::MESH_SHADER)],
            &[link(PathId::MESH_SHADER)],
            &[link(PathId::MESH_SHADER)],
            KIT,
            NONE,
        ],
        fallback: Some(PathId::COMPUTE_AND_INDIRECT),
        native_force: None,
        fallback_force: None,
        may_turn_off: true,
        force_refusal: "",
    },
    PathRow {
        capability: "tile_memory",
        forced_by: crate::GpuTileSettings::MODE_NAME,
        cells: [
            &[link(PathId::MEMORYLESS)],
            &[link(PathId::LAZILY_ALLOCATED)],
            &[link(PathId::RENDER_PASS)],
            KIT,
            NONE,
        ],
        fallback: Some(PathId::SEPARATE_PASSES),
        native_force: Some(ForceBy::OwnSetting),
        fallback_force: None,
        may_turn_off: true,
        force_refusal: "",
    },
    forced_by_path!(
        "alias",
        [
            &[link(PathId::PLACEMENT_HEAP)],
            &[link(PathId::BOUND_AT_OFFSET)],
            &[link(PathId::PLACED)],
            KIT,
            NONE,
        ],
        PathId::DEDICATED,
        native Placed
    ),
    forced_by_path!(
        "sparse",
        [
            &[
                metal4(PathId::PLACEMENT_SPARSE),
                link(PathId::SPARSE_TEXTURE),
            ],
            &[link(PathId::SPARSE_BINDING)],
            &[link(PathId::RESERVED)],
            KIT,
            NONE,
        ],
        PathId::SOFTWARE_TABLE
    ),
    forced_by_path!(
        "sampler_feedback",
        [NONE, NONE, &[link(PathId::SAMPLER_FEEDBACK)], KIT, NONE],
        PathId::SOFTWARE_FEEDBACK
    ),
    forced_by_path!(
        "file_to_gpu",
        [
            &[link(PathId::IO_QUEUE)],
            NONE,
            &[link(PathId::DIRECT_STORAGE)],
            KIT,
            NONE,
        ],
        PathId::ENGINE_READ_AND_UPLOAD
    ),
    PathRow {
        capability: "rays",
        forced_by: crate::GpuRaysSettings::MODE_NAME,
        cells: [
            &[link(PathId::INTERSECTOR)],
            &[link(PathId::RAY_QUERY)],
            &[link(PathId::DXR)],
            KIT,
            NONE,
        ],
        fallback: Some(PathId::SOFTWARE_RAYS),
        native_force: None,
        fallback_force: None,
        may_turn_off: true,
        force_refusal: "",
    },
    forced_by_path!(
        "cooperative_matrix",
        [
            &[metal4(PathId::TENSOR), link(PathId::SIMDGROUP_MATRIX)],
            &[link(PathId::COOPERATIVE_MATRIX)],
            &[link(PathId::SHADER_MODEL_MATRIX)],
            KIT,
            NONE,
        ],
        PathId::PLAIN_COMPUTE
    ),
    forced_by_path!(
        "variable_rate",
        [
            &[link(PathId::RASTERIZATION_RATE_MAP)],
            &[link(PathId::FRAGMENT_SHADING_RATE)],
            &[link(PathId::VARIABLE_RATE_SHADING)],
            KIT,
            NONE,
        ],
        PathId::FULL_RATE
    ),
    forced_by_path!(
        "timing",
        [
            &[
                metal4(PathId::COUNTER_HEAP),
                link(PathId::STAGE_BOUNDARY_SAMPLES),
            ],
            &[link(PathId::TIMESTAMP_QUERY)],
            &[link(PathId::TIMESTAMP_QUERY)],
            KIT,
            &[link(PathId::TIMESTAMP_QUERY)],
        ],
        PathId::COMMAND_BUFFER,
        fallback CommandBuffer
    ),
    PathRow {
        capability: "fault_diagnosis",
        // Settings of the design no set declares yet (docs/design/gpu.md, amendment 10, line 20:
        // the lot that declares them wires this force): written until then, then taken from
        // their constants as the other rows.
        forced_by: "gpu.diag.markers, gpu.diag.api_fault_trail",
        cells: [
            &[link(PathId::MARKERS_AND_ENCODER_STATUS)],
            &[link(PathId::DEVICE_FAULT)],
            &[link(PathId::DRED)],
            KIT,
            &[link(PathId::DEVICE_LOST_REPORT)],
        ],
        fallback: Some(PathId::MARKERS_ONLY),
        native_force: None,
        fallback_force: Some(ForceBy::OwnSetting),
        may_turn_off: true,
        force_refusal: "",
    },
    forced_by_path!(
        "native_pipeline_cache",
        [
            &[
                metal4(PathId::PIPELINE_ARCHIVE),
                link(PathId::BINARY_ARCHIVE),
            ],
            &[link(PathId::PIPELINE_BINARY), link(PathId::PIPELINE_CACHE)],
            &[link(PathId::PIPELINE_LIBRARY)],
            KIT,
            NONE,
        ],
        PathId::COMPILE_AT_LOAD
    ),
    forced_by_path!(
        "multi_gpu",
        [
            &[link(PathId::SHARED_EVENT)],
            &[link(PathId::EXTERNAL_MEMORY)],
            &[link(PathId::SHARED_HEAP)],
            KIT,
            NONE,
        ],
        PathId::SINGLE_GPU
    ),
    forced_by_path!(
        "shared_surface",
        [
            &[link(PathId::SHARED_SURFACE)],
            &[link(PathId::EXTERNAL_MEMORY)],
            &[link(PathId::SHARED_HANDLE)],
            KIT,
            NONE,
        ],
        PathId::CPU_COPY,
        fallback CpuCopy
    ),
    forced_by_path!(
        "multiview",
        [
            &[link(PathId::VERTEX_AMPLIFICATION)],
            &[link(PathId::MULTIVIEW)],
            &[link(PathId::VIEW_INSTANCING)],
            KIT,
            NONE,
        ],
        PathId::PASS_PER_VIEW
    ),
    forced_by_path!(
        "atomic64",
        [
            &[link(PathId::ATOMIC64)],
            &[link(PathId::SHADER_INT64)],
            &[link(PathId::ATOMIC64)],
            KIT,
            NONE,
        ],
        PathId::TWO_WRITES
    ),
    forced_by_path!(
        "forward_progress",
        [&[link(PathId::FORWARD_PROGRESS)], NONE, NONE, KIT, NONE],
        PathId::LOCK_FREE
    ),
    forced_by_path!(
        "hdr_output",
        [
            &[link(PathId::EXTENDED_RANGE)],
            &[link(PathId::SWAPCHAIN_COLORSPACE)],
            &[link(PathId::DXGI_COLORSPACE)],
            KIT,
            &[link(PathId::BROWSER)],
        ],
        PathId::SDR
    ),
    unforced(
        "xr_session",
        [
            &[link(PathId::COMPOSITOR_SERVICES)],
            &[link(PathId::OPENXR_VULKAN)],
            &[link(PathId::OPENXR_D3D12)],
            KIT,
            NONE,
        ],
        None,
    ),
    // WebGPU writes no rows of a buffer into a texture of `depth32float`: a copy into one comes
    // only from another texture of its format, which `depth_texture_read` carries.
    unforced(
        "depth_texture_copy",
        [
            &[link(PathId::DEPTH_COPY)],
            &[link(PathId::DEPTH_COPY)],
            &[link(PathId::WHOLE_SUBRESOURCE_COPY)],
            KIT,
            NONE,
        ],
        None,
    ),
    // WebGPU reads the aspect of depth of a texture into a buffer, and copies between two.
    unforced(
        "depth_texture_read",
        [
            &[link(PathId::DEPTH_COPY)],
            &[link(PathId::DEPTH_COPY)],
            &[link(PathId::WHOLE_SUBRESOURCE_COPY)],
            KIT,
            &[link(PathId::DEPTH_COPY)],
        ],
        None,
    ),
];

const _: () = {
    let mut row = 0;
    while row < PATH_TABLE.len() {
        let mut column = 0;
        while column < ApiFamily::ALL.len() {
            assert!(PATH_TABLE[row].cells[column].len() <= u8::BITS as usize);
            column += 1;
        }
        row += 1;
    }
};

/// Fixed (format): the longest name of a capability in the table, in bytes, read off the table
/// at compile time: the bound of a name of capability given in an argument. The assertion
/// makes the cast exact.
pub(crate) const CAPABILITY_NAME_MAX_BYTES: u32 = {
    let mut longest = 0;
    let mut row = 0;
    while row < PATH_TABLE.len() {
        let bytes = PATH_TABLE[row].capability.len();
        if bytes > longest {
            longest = bytes;
        }
        row += 1;
    }
    assert!(longest <= u32::MAX as usize);
    longest as u32
};

/// Fixed (format): the three levels of driving by the GPU, in order.
pub(crate) const INDIRECT_LEVELS: [u8; 3] = [1, 2, 3];

t3dd_base::define_choice_table!(Technique {
    Binding,
    QueueSync,
    Cuts,
    AsyncCompute,
    CopyQueue,
    BackgroundQueue,
    IndirectLevel1,
    IndirectLevel2,
    IndirectLevel3,
    Mesh,
    TileMemory,
    Alias,
    Sparse,
    SamplerFeedback,
    FileToGpu,
    Rays,
    CooperativeMatrix,
    VariableRate,
    Timing,
    FaultDiagnosis,
    NativePipelineCache,
    MultiGpu,
    SharedSurface,
    Multiview,
    Atomic64,
    ForwardProgress,
    HdrOutput,
    XrSession,
    DepthTextureCopy,
    DepthTextureRead
});

impl Technique {
    /// Fixed (structure): the number of capabilities.
    pub const COUNT: usize = Self::ALL.len();

    /// Its line of the table.
    pub fn row(self) -> &'static PathRow {
        &PATH_TABLE[self.rank()]
    }

    /// Its name, as the commands say it.
    pub fn name(self) -> &'static str {
        self.row().capability
    }

    /// The capability named `name` in the table: what `gpu.capability.get` reads.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|technique| technique.name() == name)
    }

    /// The level of driving by the GPU this capability is, if it is one.
    pub(crate) const fn indirect_level(self) -> Option<u8> {
        match self {
            Self::IndirectLevel1 => Some(INDIRECT_LEVELS[0]),
            Self::IndirectLevel2 => Some(INDIRECT_LEVELS[1]),
            Self::IndirectLevel3 => Some(INDIRECT_LEVELS[2]),
            _ => None,
        }
    }
}

/// The rank of `path` in the chain of `technique` under `family`: a path outside that chain
/// fails the build where the rank is a constant.
pub(crate) const fn link_rank(technique: Technique, family: ApiFamily, path: PathId) -> usize {
    let cell = PATH_TABLE[technique.rank()].cells[family.rank()];
    let mut rank = 0;
    while rank < cell.len() {
        if cell[rank].path.0 == path.0 {
            return rank;
        }
        rank += 1;
    }
    panic!("the path is a link of the cell")
}

/// What the settings force, one value per capability, in the order of the table.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct PathForces([PathForce; Technique::COUNT]);

impl PathForces {
    /// Nothing forced: every capability follows what the device carries.
    pub(crate) const FOLLOW: Self = Self([PathForce::Follow; Technique::COUNT]);

    /// What is forced for `technique`.
    pub(crate) fn get(&self, technique: Technique) -> PathForce {
        self.0[technique.rank()]
    }

    /// Forces `technique`; refused, with the capability's name, when its row does not take
    /// `force`.
    pub(crate) fn set(
        &mut self,
        technique: Technique,
        force: PathForce,
    ) -> Result<(), &'static str> {
        if technique.row().takes(force) {
            self.0[technique.rank()] = force;
            Ok(())
        } else {
            Err(technique.name())
        }
    }

    /// Turns off the levels of driving by the GPU above `max_level`.
    pub(crate) fn bound_indirect_level(&mut self, max_level: u8) {
        for technique in Technique::ALL {
            if technique
                .indirect_level()
                .is_some_and(|level| level > max_level)
                && technique.row().may_turn_off
            {
                self.0[technique.rank()] = PathForce::Off;
            }
        }
    }
}

/// What one row of the selection receives besides its row.
#[derive(Clone, Copy, Debug)]
pub(crate) struct RowInput {
    /// The column of the device.
    pub column: ApiFamily,
    /// The links of the cell the device carries.
    pub carried: LinkSet,
    /// Whether the device speaks Metal 3: the links Metal 4 only are left out.
    pub metal3: bool,
    /// The force of the settings.
    pub force: PathForce,
    /// The link a setting asks for by its rank in the cell, if one does.
    pub requested: Option<usize>,
}

impl PathRow {
    /// The state of this row on a device, under the settings: the pure selection, the same
    /// for every backend.
    pub(crate) fn select(&self, input: RowInput) -> PathState {
        let cell = self.cell(input.column);
        let usable = |rank: usize| {
            cell.get(rank)
                .filter(|link| input.carried.carries(rank) && !(input.metal3 && link.metal4_only))
                .map(|link| link.path)
        };
        let first_usable = || (0..cell.len()).find_map(usable);
        let forced_link = |path: Option<PathId>| {
            path.map_or(
                PathState::Blocked(BlockReason::ForcedNotCarried),
                PathState::Forced,
            )
        };
        if let Some(rank) = input.requested {
            return forced_link(usable(rank));
        }
        let force = if self.takes(input.force) {
            input.force
        } else {
            PathForce::Follow
        };
        match force {
            PathForce::Native => forced_link(first_usable()),
            PathForce::Fallback => self.fallback.map_or(
                PathState::Blocked(BlockReason::NotCarried),
                PathState::Forced,
            ),
            PathForce::Off => PathState::Forced(PathId::OFF),
            PathForce::Follow => match (first_usable(), self.fallback) {
                (Some(path), _) | (None, Some(path)) => PathState::Taken(path),
                (None, None) => PathState::Blocked(BlockReason::NotCarried),
            },
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_set_carries_the_links_written_into_it() {
        let links = LinkSet::NONE.with(0).with(2);
        let carried: Vec<usize> = (0..u8::BITS as usize)
            .filter(|&rank| links.carries(rank))
            .collect();
        assert_eq!(carried, [0, 2]);
        // Past the links a set holds: nothing added, nothing read.
        let past = u8::BITS as usize;
        assert_eq!(links.with(past), links);
        assert!(!LinkSet::ALL.carries(past));
    }

    #[test]
    fn each_capability_names_its_own_row() {
        for technique in Technique::ALL {
            // The variant's own name, in `snake_case`: written apart from the table.
            let mut spoken = String::new();
            for letter in format!("{technique:?}").chars() {
                if letter.is_ascii_uppercase() && !spoken.is_empty() {
                    spoken.push('_');
                }
                spoken.push(letter.to_ascii_lowercase());
            }
            assert_eq!(technique.name(), spoken);
            assert_eq!(Technique::named(&spoken), Some(technique));
        }
    }

    /// The table of the design, transcribed: for each capability, the chain of each column
    /// (Metal, Vulkan, Direct3D 12, console, WebGPU; `*` marks a link Metal 4 only, `-` no
    /// native path), then its fallback (`-`: none).
    const DESIGN_TABLE: [(&str, [&str; 5], &str); Technique::COUNT] = [
        (
            "binding",
            [
                "argument_table* argument_buffer",
                "descriptor_heap descriptor_buffer descriptor_indexing",
                "descriptor_heap",
                "kit",
                "bounded",
            ],
            "-",
        ),
        (
            "queue_sync",
            ["shared_event", "timeline_semaphore", "fence", "kit", "-"],
            "folded_queue",
        ),
        (
            "cuts",
            [
                "queue_barrier* fence_and_memory_barrier",
                "synchronization2",
                "enhanced_barrier",
                "kit",
                "implicit",
            ],
            "-",
        ),
        (
            "async_compute",
            [
                "second_queue",
                "compute_family",
                "compute_queue",
                "kit",
                "-",
            ],
            "main_queue",
        ),
        (
            "copy_queue",
            ["copy_queue", "transfer_family", "copy_queue", "kit", "-"],
            "main_queue",
        ),
        (
            "background_queue",
            ["-", "global_priority", "idle_priority", "kit", "-"],
            "slices",
        ),
        (
            "indirect_level1",
            [
                "icb_range_address* icb_range_offset",
                "draw_indirect_count multi_draw_zeroed",
                "execute_indirect",
                "kit",
                "draw_indirect",
            ],
            "indirect_loop",
        ),
        (
            "indirect_level2",
            [
                "indirect_pipeline_commands",
                "generated_commands",
                "execute_indirect_state",
                "kit",
                "-",
            ],
            "-",
        ),
        (
            "indirect_level3",
            ["-", "shader_enqueue", "work_graphs", "-", "-"],
            "-",
        ),
        (
            "mesh",
            ["mesh_shader", "mesh_shader", "mesh_shader", "kit", "-"],
            "compute_and_indirect",
        ),
        (
            "tile_memory",
            ["memoryless", "lazily_allocated", "render_pass", "kit", "-"],
            "separate_passes",
        ),
        (
            "alias",
            ["placement_heap", "bound_at_offset", "placed", "kit", "-"],
            "dedicated",
        ),
        (
            "sparse",
            [
                "placement_sparse* sparse_texture",
                "sparse_binding",
                "reserved",
                "kit",
                "-",
            ],
            "software_table",
        ),
        (
            "sampler_feedback",
            ["-", "-", "sampler_feedback", "kit", "-"],
            "software_feedback",
        ),
        (
            "file_to_gpu",
            ["io_queue", "-", "direct_storage", "kit", "-"],
            "engine_read_and_upload",
        ),
        (
            "rays",
            ["intersector", "ray_query", "dxr", "kit", "-"],
            "software_rays",
        ),
        (
            "cooperative_matrix",
            [
                "tensor* simdgroup_matrix",
                "cooperative_matrix",
                "shader_model_matrix",
                "kit",
                "-",
            ],
            "plain_compute",
        ),
        (
            "variable_rate",
            [
                "rasterization_rate_map",
                "fragment_shading_rate",
                "variable_rate_shading",
                "kit",
                "-",
            ],
            "full_rate",
        ),
        (
            "timing",
            [
                "counter_heap* stage_boundary_samples",
                "timestamp_query",
                "timestamp_query",
                "kit",
                "timestamp_query",
            ],
            "command_buffer",
        ),
        (
            "fault_diagnosis",
            [
                "markers_and_encoder_status",
                "device_fault",
                "dred",
                "kit",
                "device_lost_report",
            ],
            "markers_only",
        ),
        (
            "native_pipeline_cache",
            [
                "pipeline_archive* binary_archive",
                "pipeline_binary pipeline_cache",
                "pipeline_library",
                "kit",
                "-",
            ],
            "compile_at_load",
        ),
        (
            "multi_gpu",
            ["shared_event", "external_memory", "shared_heap", "kit", "-"],
            "single_gpu",
        ),
        (
            "shared_surface",
            [
                "shared_surface",
                "external_memory",
                "shared_handle",
                "kit",
                "-",
            ],
            "cpu_copy",
        ),
        (
            "multiview",
            [
                "vertex_amplification",
                "multiview",
                "view_instancing",
                "kit",
                "-",
            ],
            "pass_per_view",
        ),
        (
            "atomic64",
            ["atomic64", "shader_int64", "atomic64", "kit", "-"],
            "two_writes",
        ),
        (
            "forward_progress",
            ["forward_progress", "-", "-", "kit", "-"],
            "lock_free",
        ),
        (
            "hdr_output",
            [
                "extended_range",
                "swapchain_colorspace",
                "dxgi_colorspace",
                "kit",
                "browser",
            ],
            "sdr",
        ),
        (
            "xr_session",
            [
                "compositor_services",
                "openxr_vulkan",
                "openxr_d3d12",
                "kit",
                "-",
            ],
            "-",
        ),
        (
            "depth_texture_copy",
            [
                "depth_copy",
                "depth_copy",
                "whole_subresource_copy",
                "kit",
                "-",
            ],
            "-",
        ),
        (
            "depth_texture_read",
            [
                "depth_copy",
                "depth_copy",
                "whole_subresource_copy",
                "kit",
                "depth_copy",
            ],
            "-",
        ),
    ];

    #[test]
    fn depth_copies_have_their_rows() {
        let copy = Technique::named("depth_texture_copy");
        let read = Technique::named("depth_texture_read");
        assert_eq!(copy, Some(Technique::DepthTextureCopy));
        assert_eq!(read, Some(Technique::DepthTextureRead));
        for technique in [Technique::DepthTextureCopy, Technique::DepthTextureRead] {
            let row = technique.row();
            for family in [ApiFamily::Metal, ApiFamily::Vulkan, ApiFamily::D3d12] {
                assert!(
                    !row.cell(family).is_empty(),
                    "{} has a link under {family:?}",
                    row.capability
                );
            }
            assert_eq!(row.fallback, None, "one path per API, no fallback");
        }
        // WebGPU reads a texture of depth and copies between two, but writes no rows into one.
        let web = |technique: Technique| technique.row().cell(ApiFamily::WebGpu).len();
        assert_eq!(web(Technique::DepthTextureRead), 1);
        assert_eq!(web(Technique::DepthTextureCopy), 0);
    }

    #[test]
    fn the_table_is_the_one_of_the_design() {
        for (technique, (name, cells, fallback)) in Technique::ALL.into_iter().zip(DESIGN_TABLE) {
            let row = technique.row();
            assert_eq!(row.capability, name);
            for (family, design) in ApiFamily::ALL.into_iter().zip(cells) {
                let written: Vec<String> = row
                    .cell(family)
                    .iter()
                    .map(|link| {
                        let mark = if link.metal4_only { "*" } else { "" };
                        format!("{}{mark}", link.path)
                    })
                    .collect();
                let written = if written.is_empty() {
                    String::from("-")
                } else {
                    written.join(" ")
                };
                assert_eq!(written, design, "{name}, {family:?}");
            }
            assert_eq!(row.fallback.map_or("-", PathId::name), fallback, "{name}");
        }
    }
}
