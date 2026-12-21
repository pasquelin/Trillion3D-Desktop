//! The names of the paths of the table of paths (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/003-gpu-table-des-chemins-dec-142-dec-14.md` §3.5): a path is a byte,
//! the rank of its name in one table of names, so that a capability is read in a frame by one
//! indexed load and compared by one byte, never by a text. The table of the paths itself, its
//! chains, its links and its rules, is the layer's (`t3dd_gpu`); the names are words the
//! boundaries say too, written once here.

use core::fmt;

use t3dd_base::{is_name_segment, same_text};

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

    /// Its name: for the commands, the messages and the settings, and for the capabilities a
    /// boundary knows by name (the needs of a sealed artifact under Metal).
    pub const fn name(self) -> &'static str {
        PATH_NAMES[self.rank()]
    }

    /// Its rank in the table of names: what a constant function compares, where `==` is not
    /// constant.
    pub const fn rank(self) -> usize {
        self.0 as usize
    }

    /// The count of the paths: every rank is below it.
    pub const COUNT: usize = PATH_NAMES.len();

    /// The path whose name is `name`, as a table signed for shaders writes it: `None` for a name
    /// no path has. A walk of the table of names, off the image (at the verification of a package
    /// of shaders).
    pub fn named(name: &[u8]) -> Option<Self> {
        let rank = PATH_NAMES
            .iter()
            .position(|known| known.as_bytes() == name)?;
        u8::try_from(rank).ok().map(Self)
    }
}

impl fmt::Display for PathId {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.name())
    }
}

/// Fixed (format): the paths an artifact of shaders may name in its signed table as what it needs
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/009-gpu-lectures-gpu-vers-processeur-ex.md` §3.14, amendment 62 line 13 (b)): the one closed list the boundaries and
/// the reference backend accept; a table that names any other path is refused as a whole. The
/// capabilities the chain of compilation writes: the meshes, the matrices of a group of threads
/// (Metal), the integers of 64 bits, the queries of rays; and the paths of the other APIs, which an
/// artifact may need and a device of one API refuses by name rather than give to its driver.
pub const SEALED_NEEDS: [PathId; 10] = [
    PathId::MESH_SHADER,
    PathId::SIMDGROUP_MATRIX,
    PathId::SHADER_INT64,
    PathId::RAY_QUERY,
    PathId::DXR,
    PathId::COOPERATIVE_MATRIX,
    PathId::SHADER_MODEL_MATRIX,
    PathId::FRAGMENT_SHADING_RATE,
    PathId::VARIABLE_RATE_SHADING,
    PathId::WORK_GRAPHS,
];

impl PathId {
    /// The path an artifact of shaders needs, named `name` in its signed table: one of
    /// [`SEALED_NEEDS`], `None` for any other name.
    pub fn sealed_need(name: &[u8]) -> Option<Self> {
        Self::named(name).filter(|path| SEALED_NEEDS.contains(path))
    }
}

/// Fixed (structure): the words of a [`PathSet`], each of 64 paths.
const SET_WORDS: usize = PathId::COUNT.div_ceil(u64::BITS as usize);

/// A set of paths, one bit per rank: what an artifact of shaders needs, what a device carries or
/// turned on. Words of 64 bits, aligned as a word: a refusal that carries two sets stays small.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct PathSet([u64; SET_WORDS]);

impl PathSet {
    /// No path.
    pub const EMPTY: Self = Self([0; SET_WORDS]);

    /// The word and the bit of `path`.
    const fn place(path: PathId) -> (usize, u64) {
        let rank = path.rank();
        (rank / u64::BITS as usize, 1 << (rank % u64::BITS as usize))
    }

    /// This set with `path` in it.
    #[must_use]
    pub const fn with(mut self, path: PathId) -> Self {
        let (word, bit) = Self::place(path);
        self.0[word] |= bit;
        self
    }

    /// Whether `path` is in it.
    pub const fn contains(self, path: PathId) -> bool {
        let (word, bit) = Self::place(path);
        self.0[word] & bit != 0
    }

    /// Whether it holds no path.
    pub fn is_empty(self) -> bool {
        self.0.iter().all(|word| *word == 0)
    }

    /// The paths of this set that `other` does not hold.
    #[must_use]
    pub fn without(self, other: Self) -> Self {
        let mut left = self;
        for (word, removed) in left.0.iter_mut().zip(other.0) {
            *word &= !removed;
        }
        left
    }

    /// The paths of this set that `other` holds too.
    #[must_use]
    pub fn and(self, other: Self) -> Self {
        let mut kept = self;
        for (word, held) in kept.0.iter_mut().zip(other.0) {
            *word &= held;
        }
        kept
    }

    /// Its paths, by rank.
    pub fn paths(self) -> impl Iterator<Item = PathId> {
        (0..PathId::COUNT).filter_map(move |rank| {
            let path = PathId(u8::try_from(rank).ok()?);
            self.contains(path).then_some(path)
        })
    }
}

impl fmt::Display for PathSet {
    /// Its names, by rank, a space between two.
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        for (index, path) in self.paths().enumerate() {
            if index > 0 {
                f.write_str(" ")?;
            }
            f.write_str(path.name())?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::{PathId, PathSet};

    /// A path is found by its name, and a name no path has finds none.
    #[test]
    fn a_path_is_found_by_its_name() {
        assert_eq!(PathId::named(b"mesh_shader"), Some(PathId::MESH_SHADER));
        assert_eq!(PathId::named(b"off"), Some(PathId::OFF));
        assert_eq!(PathId::named(b"a_name_nobody_wrote"), None);
        assert_eq!(PathId::named(b"mesh_shader "), None);
    }

    /// A set keeps its paths, says them by name in their order, and takes another away.
    #[test]
    fn a_set_of_paths_holds_and_names_its_paths() {
        let last = PathId::OPENXR_D3D12;
        let set = PathSet::EMPTY
            .with(PathId::DXR)
            .with(last)
            .with(PathId::MESH_SHADER);
        assert!(set.contains(last) && set.contains(PathId::DXR));
        assert!(!set.contains(PathId::RAY_QUERY));
        assert_eq!(set.to_string(), "mesh_shader dxr openxr_d3d12");
        let left = set.without(PathSet::EMPTY.with(PathId::DXR));
        assert_eq!(
            left.paths().collect::<Vec<_>>(),
            [PathId::MESH_SHADER, last]
        );
        assert_eq!(
            set.and(PathSet::EMPTY.with(last)),
            PathSet::EMPTY.with(last)
        );
        assert!(PathSet::EMPTY.is_empty() && !set.is_empty());
    }
}
