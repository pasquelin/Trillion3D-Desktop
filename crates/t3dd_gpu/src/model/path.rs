//! The table of paths: for each capability, the path each family of API takes, its fallback,
//! and how a setting forces it; and the pure selection that turns what a device carries and
//! what the settings force into one state per capability.
//!
//! The selection runs once, when a device opens, off the frame. A capability is never left
//! out in silence: it is taken, forced, or blocked with its reason, and `gpu.capability.list`
//! reads it so.

use core::fmt;

use crate::model::identity::ApiFamily;

/// A path, by its name: what `gpu.capability.list` says and what a setting forces.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PathId(&'static str);

impl PathId {
    /// Fixed (format): the path of a capability a setting turned off.
    pub const OFF: Self = Self("off");

    /// The name of the path.
    pub const fn name(self) -> &'static str {
        self.0
    }
}

impl fmt::Display for PathId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

/// The state of one capability on one device.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PathState {
    /// The path the device carries, chosen by what was read.
    Taken(PathId),
    /// The path a setting forced (`PathId::OFF` when it turned the capability off).
    Forced(PathId),
    /// No path: the device does not carry the capability, and it has no fallback, or a
    /// setting forced a path the device does not carry.
    Blocked {
        /// The capability, as the table names it.
        capability: &'static str,
        /// Why, in words.
        reason: &'static str,
    },
}

impl PathState {
    /// The path in use, if any: `None` when blocked or turned off.
    pub fn path(self) -> Option<PathId> {
        match self {
            Self::Taken(path) | Self::Forced(path) if path != PathId::OFF => Some(path),
            Self::Taken(_) | Self::Forced(_) | Self::Blocked { .. } => None,
        }
    }
}

/// Fixed (format): the reason of a capability the device does not carry and that has no
/// fallback.
pub const REASON_NOT_CARRIED: &str = "the device does not carry it, and it has no fallback";
/// Fixed (format): the reason of a capability forced to a native path the device does not
/// carry.
pub const REASON_FORCED_NOT_CARRIED: &str =
    "a setting forces its native path, which the device does not carry";

/// How a setting asks a capability to go.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub enum PathForce {
    /// Follow what the device carries.
    #[default]
    Follow,
    /// The native path of its family of API, or blocked.
    Native,
    /// Its fallback, whatever the device carries.
    Fallback,
    /// Turned off.
    Off,
}

/// One line of the table of paths.
#[derive(Clone, Copy, Debug)]
pub struct PathRow {
    /// The capability, as `gpu.capability.*` and the key of `gpu.path.force` name it.
    pub capability: &'static str,
    /// The setting that forces it; empty when nothing forces it (one path per API).
    pub forced_by: &'static str,
    /// Its native path per family of API, in the order of `ApiFamily::COLUMNS`; `None` where
    /// the family has none.
    pub native: [Option<PathId>; ApiFamily::COLUMNS.len()],
    /// Its fallback, when the native path is absent.
    pub fallback: Option<PathId>,
    /// The name a setting gives its native path (`native`, or `placed` for the alias of
    /// transients); empty when no setting forces it.
    pub native_force: &'static str,
    /// The name a setting gives its fallback (`command_buffer`, `cpu_copy`), if a setting may
    /// force it.
    pub fallback_force: Option<&'static str>,
    /// Whether a setting may turn it off.
    pub may_turn_off: bool,
}

impl PathRow {
    /// The native path of the column `family`.
    pub fn native_of(&self, family: ApiFamily) -> Option<PathId> {
        self.native[family.column()]
    }

    /// The force a setting value names for this row (`native`, `placed`, `off`,
    /// `command_buffer`, `cpu_copy`, or `auto` to follow); `None` when the row does not take
    /// that value, refused by its name.
    pub fn force_named(&self, value: &str) -> Option<PathForce> {
        if value == FOLLOW_NAME {
            Some(PathForce::Follow)
        } else if !self.native_force.is_empty() && value == self.native_force {
            Some(PathForce::Native)
        } else if self.fallback_force == Some(value) {
            Some(PathForce::Fallback)
        } else if self.may_turn_off && value == PathId::OFF.name() {
            Some(PathForce::Off)
        } else {
            None
        }
    }

    /// Whether a setting may ask `force` of this row.
    pub fn takes(&self, force: PathForce) -> bool {
        match force {
            PathForce::Follow => true,
            PathForce::Native => !self.native_force.is_empty(),
            PathForce::Fallback => self.fallback_force.is_some(),
            PathForce::Off => self.may_turn_off,
        }
    }

    /// The state of this row on a device of the column `family` that carries the native path
    /// or not, under `force`. A force the row does not take is read as following.
    pub fn select(&self, family: ApiFamily, carried: bool, force: PathForce) -> PathState {
        let native = self.native_of(family).filter(|_| carried);
        let blocked = |reason| PathState::Blocked {
            capability: self.capability,
            reason,
        };
        let force = if self.takes(force) {
            force
        } else {
            PathForce::Follow
        };
        match force {
            PathForce::Follow => match (native, self.fallback) {
                (Some(path), _) | (None, Some(path)) => PathState::Taken(path),
                (None, None) => blocked(REASON_NOT_CARRIED),
            },
            PathForce::Native => native.map_or(blocked(REASON_FORCED_NOT_CARRIED), |path| {
                PathState::Forced(path)
            }),
            PathForce::Fallback => self
                .fallback
                .map_or(blocked(REASON_NOT_CARRIED), PathState::Forced),
            PathForce::Off => PathState::Forced(PathId::OFF),
        }
    }
}

/// Fixed (format): the value of `gpu.path.force` that follows what the device carries.
pub const FOLLOW_NAME: &str = "auto";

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
}

/// Shortens the table below: a path named once.
const fn path(name: &'static str) -> Option<PathId> {
    Some(PathId(name))
}

/// Fixed (format): the name of the native path a setting forces.
const NATIVE: &str = "native";

/// A row that nothing forces.
const fn unforced(
    capability: &'static str,
    native: [Option<PathId>; ApiFamily::COLUMNS.len()],
    fallback: Option<PathId>,
) -> PathRow {
    PathRow {
        capability,
        forced_by: "",
        native,
        fallback,
        native_force: "",
        fallback_force: None,
        may_turn_off: false,
    }
}

/// A row `gpu.path.force` forces to `native` or `off`.
const fn native_or_off(
    capability: &'static str,
    native: [Option<PathId>; ApiFamily::COLUMNS.len()],
    fallback: Option<PathId>,
) -> PathRow {
    PathRow {
        capability,
        forced_by: PATH_FORCE_SETTING,
        native,
        fallback,
        native_force: NATIVE,
        fallback_force: None,
        may_turn_off: true,
    }
}

/// Fixed (format): the keyed setting that forces the rows without a setting of their own.
pub const PATH_FORCE_SETTING: &str = "gpu.path.force";

/// The table of paths, one row per `Technique`, in its order. Columns: Metal, Vulkan,
/// Direct3D 12, WebGPU (simulated: the export's contract).
pub static PATH_TABLE: [PathRow; Technique::ALL.len()] = [
    unforced(
        "binding",
        [
            path("argument_table"),
            path("descriptor_heap"),
            path("descriptor_heap"),
            path("bounded"),
        ],
        None,
    ),
    unforced(
        "queue_sync",
        [
            path("shared_event"),
            path("timeline_semaphore"),
            path("fence"),
            None,
        ],
        path("folded_queue"),
    ),
    unforced(
        "cuts",
        [
            path("queue_barrier"),
            path("synchronization2"),
            path("enhanced_barrier"),
            path("implicit"),
        ],
        None,
    ),
    PathRow {
        capability: "async_compute",
        forced_by: "gpu.queue.compute",
        native: [
            path("second_queue"),
            path("compute_family"),
            path("compute_queue"),
            None,
        ],
        fallback: path("main_queue"),
        native_force: NATIVE,
        fallback_force: Some("fold"),
        may_turn_off: false,
    },
    PathRow {
        capability: "copy_queue",
        forced_by: "gpu.queue.copy",
        native: [
            path("copy_queue"),
            path("transfer_family"),
            path("copy_queue"),
            None,
        ],
        fallback: path("main_queue"),
        native_force: NATIVE,
        fallback_force: Some("fold"),
        may_turn_off: false,
    },
    PathRow {
        capability: "background_queue",
        forced_by: "gpu.queue.background",
        native: [None, path("global_priority"), path("idle_priority"), None],
        fallback: path("slices"),
        native_force: NATIVE,
        fallback_force: Some("slices"),
        may_turn_off: true,
    },
    PathRow {
        capability: "indirect_level1",
        forced_by: INDIRECT_LEVEL_SETTING,
        native: [
            path("indirect_command_buffer"),
            path("draw_indirect_count"),
            path("execute_indirect"),
            path("draw_indirect"),
        ],
        fallback: path("indirect_loop"),
        native_force: "",
        fallback_force: None,
        may_turn_off: false,
    },
    PathRow {
        capability: "indirect_level2",
        forced_by: INDIRECT_LEVEL_SETTING,
        native: [
            path("indirect_pipeline_commands"),
            path("generated_commands"),
            path("execute_indirect_state"),
            None,
        ],
        fallback: None,
        native_force: "",
        fallback_force: None,
        may_turn_off: true,
    },
    PathRow {
        capability: "indirect_level3",
        forced_by: INDIRECT_LEVEL_SETTING,
        native: [None, path("shader_enqueue"), path("work_graphs"), None],
        fallback: None,
        native_force: "",
        fallback_force: None,
        may_turn_off: true,
    },
    PathRow {
        capability: "mesh",
        forced_by: "gpu.mesh.mode",
        native: [
            path("mesh_shader"),
            path("mesh_shader"),
            path("mesh_shader"),
            None,
        ],
        fallback: path("compute_and_indirect"),
        native_force: "",
        fallback_force: None,
        may_turn_off: true,
    },
    PathRow {
        capability: "tile_memory",
        forced_by: "gpu.tile.mode",
        native: [
            path("memoryless"),
            path("lazily_allocated"),
            path("render_pass"),
            None,
        ],
        fallback: path("separate_passes"),
        native_force: "on",
        fallback_force: None,
        may_turn_off: true,
    },
    PathRow {
        capability: "alias",
        forced_by: PATH_FORCE_SETTING,
        native: [
            path("placement_heap"),
            path("bound_at_offset"),
            path("placed"),
            None,
        ],
        fallback: path("dedicated"),
        native_force: "placed",
        fallback_force: None,
        may_turn_off: true,
    },
    native_or_off(
        "sparse",
        [
            path("sparse_texture"),
            path("sparse_binding"),
            path("reserved"),
            None,
        ],
        path("software_table"),
    ),
    native_or_off(
        "sampler_feedback",
        [None, None, path("sampler_feedback"), None],
        path("software_feedback"),
    ),
    native_or_off(
        "file_to_gpu",
        [path("io_queue"), None, path("direct_storage"), None],
        path("engine_read_and_upload"),
    ),
    PathRow {
        capability: "rays",
        forced_by: "gpu.rays.mode",
        native: [path("intersector"), path("ray_query"), path("dxr"), None],
        fallback: path("software_rays"),
        native_force: "",
        fallback_force: None,
        may_turn_off: true,
    },
    native_or_off(
        "cooperative_matrix",
        [
            path("simdgroup_matrix"),
            path("cooperative_matrix"),
            path("wave_matrix"),
            None,
        ],
        path("plain_compute"),
    ),
    native_or_off(
        "variable_rate",
        [
            path("rasterization_rate_map"),
            path("fragment_shading_rate"),
            path("variable_rate_shading"),
            None,
        ],
        path("full_rate"),
    ),
    PathRow {
        capability: "timing",
        forced_by: PATH_FORCE_SETTING,
        native: [
            path("counter_heap"),
            path("timestamp_query"),
            path("timestamp_query"),
            path("timestamp_query"),
        ],
        fallback: path("command_buffer"),
        native_force: NATIVE,
        fallback_force: Some("command_buffer"),
        may_turn_off: false,
    },
    PathRow {
        capability: "fault_diagnosis",
        forced_by: "gpu.diag.markers",
        native: [
            path("markers_and_encoder_status"),
            path("device_fault"),
            path("dred"),
            path("device_lost_report"),
        ],
        fallback: path("markers_only"),
        native_force: "",
        fallback_force: None,
        may_turn_off: false,
    },
    native_or_off(
        "native_pipeline_cache",
        [
            path("binary_archive"),
            path("pipeline_cache"),
            path("pipeline_library"),
            None,
        ],
        path("compile_at_load"),
    ),
    native_or_off(
        "multi_gpu",
        [
            path("shared_event"),
            path("external_memory"),
            path("shared_heap"),
            None,
        ],
        path("single_gpu"),
    ),
    PathRow {
        capability: "shared_surface",
        forced_by: PATH_FORCE_SETTING,
        native: [
            path("shared_surface"),
            path("external_memory"),
            path("shared_handle"),
            None,
        ],
        fallback: path("cpu_copy"),
        native_force: NATIVE,
        fallback_force: Some("cpu_copy"),
        may_turn_off: false,
    },
    native_or_off(
        "multiview",
        [
            path("vertex_amplification"),
            path("multiview"),
            path("view_instancing"),
            None,
        ],
        path("pass_per_view"),
    ),
    native_or_off(
        "atomic64",
        [
            path("atomic64"),
            path("shader_int64"),
            path("atomic64"),
            None,
        ],
        path("two_writes"),
    ),
    native_or_off(
        "forward_progress",
        [path("forward_progress"), None, None, None],
        path("lock_free"),
    ),
    native_or_off(
        "hdr_output",
        [
            path("extended_range"),
            path("swapchain_colorspace"),
            path("dxgi_colorspace"),
            path("browser"),
        ],
        path("sdr"),
    ),
    unforced(
        "xr_session",
        [
            path("compositor_services"),
            path("openxr_vulkan"),
            path("openxr_d3d12"),
            None,
        ],
        None,
    ),
];

/// Fixed (format): the setting that bounds the levels of driving by the GPU.
pub const INDIRECT_LEVEL_SETTING: &str = "gpu.indirect.max_level";

impl Technique {
    /// Fixed (structure): every capability, in the order of the table.
    pub const ALL: [Self; 28] = [
        Self::Binding,
        Self::QueueSync,
        Self::Cuts,
        Self::AsyncCompute,
        Self::CopyQueue,
        Self::BackgroundQueue,
        Self::IndirectLevel1,
        Self::IndirectLevel2,
        Self::IndirectLevel3,
        Self::Mesh,
        Self::TileMemory,
        Self::Alias,
        Self::Sparse,
        Self::SamplerFeedback,
        Self::FileToGpu,
        Self::Rays,
        Self::CooperativeMatrix,
        Self::VariableRate,
        Self::Timing,
        Self::FaultDiagnosis,
        Self::NativePipelineCache,
        Self::MultiGpu,
        Self::SharedSurface,
        Self::Multiview,
        Self::Atomic64,
        Self::ForwardProgress,
        Self::HdrOutput,
        Self::XrSession,
    ];

    /// Its rank in the table.
    pub const fn rank(self) -> usize {
        self as usize
    }

    /// Its line of the table.
    pub fn row(self) -> &'static PathRow {
        &PATH_TABLE[self.rank()]
    }

    /// The capability named `name` in the table.
    pub fn named(name: &str) -> Option<Self> {
        Self::ALL
            .into_iter()
            .find(|technique| technique.row().capability == name)
    }

    /// The level of driving by the GPU this capability is, if it is one.
    pub const fn indirect_level(self) -> Option<u8> {
        match self {
            Self::IndirectLevel1 => Some(INDIRECT_LEVELS[0]),
            Self::IndirectLevel2 => Some(INDIRECT_LEVELS[1]),
            Self::IndirectLevel3 => Some(INDIRECT_LEVELS[2]),
            _ => None,
        }
    }
}

/// Fixed (format): the three levels of driving by the GPU, in order.
pub const INDIRECT_LEVELS: [u8; 3] = [1, 2, 3];

/// A set of capabilities: what a device carries natively.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct TechniqueSet(u32);

const _: () = assert!(Technique::ALL.len() <= u32::BITS as usize);

impl TechniqueSet {
    /// No capability.
    pub const EMPTY: Self = Self(0);

    /// Every capability.
    pub const fn all() -> Self {
        Self(u32::MAX >> (u32::BITS as usize - Technique::ALL.len()))
    }

    /// This set with `technique`.
    #[must_use]
    pub const fn with(self, technique: Technique) -> Self {
        Self(self.0 | (1 << technique as u32))
    }

    /// This set without `technique`.
    #[must_use]
    pub const fn without(self, technique: Technique) -> Self {
        Self(self.0 & !(1 << technique as u32))
    }

    /// Whether the set holds `technique`.
    pub const fn contains(self, technique: Technique) -> bool {
        self.0 & (1 << technique as u32) != 0
    }
}

/// What the settings force, one value per capability, in the order of the table.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct PathForces([PathForce; Technique::ALL.len()]);

impl PathForces {
    /// Nothing forced: every capability follows what the device carries.
    pub const FOLLOW: Self = Self([PathForce::Follow; Technique::ALL.len()]);

    /// What is forced for `technique`.
    pub fn get(&self, technique: Technique) -> PathForce {
        self.0[technique.rank()]
    }

    /// Forces `technique`; refused, with the capability's name, when its row does not take
    /// `force`.
    pub fn set(&mut self, technique: Technique, force: PathForce) -> Result<(), &'static str> {
        if technique.row().takes(force) {
            self.0[technique.rank()] = force;
            Ok(())
        } else {
            Err(technique.row().capability)
        }
    }

    /// Turns off the levels of driving by the GPU above `max_level`.
    pub fn bound_indirect_level(&mut self, max_level: u8) {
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

/// The state of every capability on a device of the column `family` that carries `carried`,
/// under `forces`: the pure selection, the same for every backend.
pub fn select_paths(
    family: ApiFamily,
    carried: TechniqueSet,
    forces: &PathForces,
) -> [PathState; Technique::ALL.len()] {
    Technique::ALL.map(|technique| {
        technique
            .row()
            .select(family, carried.contains(technique), forces.get(technique))
    })
}
