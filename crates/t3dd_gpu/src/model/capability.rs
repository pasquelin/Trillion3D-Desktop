//! What a device carries: the profile a backend reads at the listing (limits, memory, the
//! links of each cell of the table of paths it carries), and the capabilities of an open
//! device, a value of that device and never a global table: the generation it speaks and one
//! state per capability, chosen once at its opening.

use crate::backend::DeviceOptions;
use crate::model::error::GpuError;
use crate::model::identity::{ApiFamily, GpuAdapterInfo, GpuApiLevel};
use crate::model::path::{
    BlockReason, LinkSet, PathForce, PathId, PathState, RowInput, Technique, link_rank,
};
use crate::pipeline::desc::NeedsPaths;
use crate::pipeline::key::DynamicStates;
use crate::settings::base::{MetalApi, VulkanBinding};

/// The limits an adapter gives, read and never written: imposed by the hardware.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct GpuLimits {
    /// Cases of the resource table it can hold.
    pub resource_slots: u32,
    /// Cases of the sampler table it can hold.
    pub sampler_slots: u32,
    /// The largest buffer, in bytes.
    pub max_buffer_bytes: u64,
    /// The longest side of a 2D texture, in pixels.
    pub max_texture_2d_side: u32,
    /// The most threads of one compute group.
    pub max_group_threads: u32,
    /// The size of one descriptor of the resource table, in bytes, where the API gives one.
    pub descriptor_bytes: u32,
    /// The step a slice of the upload ring is aligned on, at least 1, not always a power of
    /// two: the smallest that makes a slice the valid source of any copy the realization
    /// takes; its `upload_write` applies this same value. A multiple of
    /// `buffer_to_texture_align_bytes`: a slice of the ring is the source of a copy to a texture.
    pub upload_align_bytes: u32,
    /// The step of the offset in the buffer of a copy from a texture to a buffer, at least 1: the
    /// offset is a common multiple of it and of the texel of the format (16 under Metal; 512 under
    /// Direct3D 12 without unrestricted pitches; 1 under Vulkan and WebGPU, the formats of depth
    /// and stencil at 4).
    pub texture_to_buffer_align_bytes: u32,
    /// The step of the offset in the buffer of a copy from a buffer to a texture, at least 1, as
    /// the step of the other way (1 under Metal; 512 under Direct3D 12 without unrestricted
    /// pitches).
    pub buffer_to_texture_align_bytes: u32,
    /// The step of the rows of a copy between a buffer and a texture, both ways, at least 1: the
    /// bytes from a row to the next are a common multiple of it and of the texel (1 under Metal and
    /// Vulkan; 256 under Direct3D 12 without unrestricted pitches and under WebGPU).
    pub copy_row_pitch_align_bytes: u32,
    /// The most bytes one view of a buffer names, at least 1 (the largest buffer under Metal, whose
    /// view is an address; Vulkan `maxStorageBufferRange`, 2^27 bytes guaranteed): a region of the
    /// upload ring never passes it, so that one view reads it whole.
    pub buffer_view_bytes: u64,
    /// The step of the first byte of a view of a part of a buffer, at least 1 (16 under Metal;
    /// Vulkan `minStorageBufferOffsetAlignment`, at most 256): a region of the upload ring starts on
    /// it.
    pub buffer_view_align_bytes: u32,
    /// The targets of color a pass of the device writes at once, as the API reads them (Metal 8,
    /// Direct3D 12 8, Vulkan `maxColorAttachments`); a pipeline is compared with it brought to
    /// `TARGET_SHAPE_COLORS` at most (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2 (b)).
    pub color_targets: u32,
    /// The states of a pipeline the device sets at each draw rather than in its pipeline, which
    /// the key of a pipeline folds (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2 (c)): only those the API carries **and**
    /// the realization sets from the tapes it encodes; none while no command of a tape sets one.
    pub dynamic_states: DynamicStates,
}

/// A limit of bytes as a step: a limit of zero counts as one, the one writing of that rule.
#[inline]
pub(crate) const fn step_of_limit(limit: u32) -> u32 {
    if limit == 0 { 1 } else { limit }
}

/// A limit of bytes as a step of 64 bits, at least 1 ([`step_of_limit`]).
#[inline]
pub(crate) const fn widen_limit(limit: u32) -> u64 {
    step_of_limit(limit) as u64
}

/// The memory of an adapter, read at the listing.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AdapterMemory {
    /// The memory of the device, in bytes (the processor's, where it is unified).
    pub device_bytes: u64,
    /// The memory the system lets the engine keep resident, in bytes, as listed.
    pub budget_bytes: u64,
}

/// What an adapter carries, as its backend reads it at the listing, opening a device there
/// if the API reads some capability only so. The generation it carries is `driver.api`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CapabilityProfile {
    /// The column of the table of paths it follows.
    pub column: ApiFamily,
    /// Its family, as the fact `gpu.family` says it: the Apple family, the Vulkan level, the
    /// shader model.
    pub family: &'static str,
    /// For each capability, the links of the cell of its column it carries.
    pub links: [LinkSet; Technique::COUNT],
    /// Whether it renders by tiles.
    pub tile_based: bool,
    /// The tier of render passes, under Direct3D 12 alone.
    pub render_pass_tier: Option<u8>,
    /// Its memory.
    pub memory: AdapterMemory,
    /// Its limits.
    pub limits: GpuLimits,
}

/// The rank of `argument_table` in the binding cell of Metal, read from the table.
const METAL4_BINDING: usize = binding_rank(ApiFamily::Metal, PathId::ARGUMENT_TABLE);
/// The rank of `argument_buffer` in the binding cell of Metal, read from the table.
const METAL3_BINDING: usize = binding_rank(ApiFamily::Metal, PathId::ARGUMENT_BUFFER);
/// The rank of `descriptor_heap` in the binding cell of Vulkan, read from the table.
const VULKAN_HEAP: usize = binding_rank(ApiFamily::Vulkan, PathId::DESCRIPTOR_HEAP);
/// The rank of `descriptor_buffer` in the binding cell of Vulkan, read from the table.
const VULKAN_BUFFER: usize = binding_rank(ApiFamily::Vulkan, PathId::DESCRIPTOR_BUFFER);
/// The rank of `descriptor_indexing` in the binding cell of Vulkan, read from the table.
const VULKAN_INDEXING: usize = binding_rank(ApiFamily::Vulkan, PathId::DESCRIPTOR_INDEXING);

/// The rank of `path` in the binding cell of `family`.
const fn binding_rank(family: ApiFamily, path: PathId) -> usize {
    link_rank(Technique::Binding, family, path)
}

/// Fixed (structure): the queues besides the main one, each native or folded into it.
const OTHER_QUEUES: [Technique; 3] = [
    Technique::AsyncCompute,
    Technique::CopyQueue,
    Technique::BackgroundQueue,
];

/// The capabilities of an open device: its profile, the generation it speaks, and one state
/// per capability. Fixed at the opening, read without synchronisation by every thread.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GpuCapabilities {
    profile: CapabilityProfile,
    api: GpuApiLevel,
    paths: [PathState; Technique::COUNT],
    /// The highest level of driving by the GPU in use, from `paths`.
    indirect_level: u8,
    /// The paths turned on at the opening, and those carried turned on or not: read once, at the
    /// opening, what each creation of a pipeline compares the needs of its artifacts with
    /// (`missing_needs`, constat M2 of the conformity of `gpu-L6`).
    pub(crate) needs_paths: NeedsPaths,
}

impl GpuCapabilities {
    /// The capabilities of a device opened on `adapter` under `options`: off the frame, once
    /// per opening.
    ///
    /// # Errors
    ///
    /// `gpu.path_blocked` when the binding is blocked: the device does not open.
    pub fn select(adapter: &GpuAdapterInfo, options: &DeviceOptions) -> Result<Self, GpuError> {
        let profile = adapter.profile;
        let column = profile.column;
        let on_metal = column == ApiFamily::Metal;
        let metal3 = on_metal
            && match options.metal_api {
                MetalApi::Metal3 => true,
                MetalApi::Metal4 => false,
                MetalApi::Auto => !profile.links[Technique::Binding.rank()].carries(METAL4_BINDING),
            };
        let binding_link = match (column, options.metal_api, options.vulkan_binding) {
            (ApiFamily::Metal, MetalApi::Metal4, _) => Some(METAL4_BINDING),
            (ApiFamily::Metal, MetalApi::Metal3, _) => Some(METAL3_BINDING),
            (ApiFamily::Vulkan, _, VulkanBinding::Heap) => Some(VULKAN_HEAP),
            (ApiFamily::Vulkan, _, VulkanBinding::Buffer) => Some(VULKAN_BUFFER),
            (ApiFamily::Vulkan, _, VulkanBinding::Indexing) => Some(VULKAN_INDEXING),
            _ => None,
        };
        let select_row = |technique: Technique, carried| {
            technique.row().select(RowInput {
                column,
                carried,
                metal3,
                force: options.paths.get(technique),
                requested: binding_link.filter(|_| technique == Technique::Binding),
            })
        };
        let mut paths = Technique::ALL.map(|technique| match technique {
            // Its extension comes with the module of work graphs, which `select` does not
            // receive yet.
            Technique::IndirectLevel3 => PathState::Blocked(BlockReason::ModuleNotChosen),
            // Never presumed: folded until a measured policy says a pair wins.
            Technique::AsyncCompute if options.paths.get(technique) == PathForce::Follow => {
                select_row(technique, LinkSet::NONE)
            }
            _ => select_row(technique, profile.links[technique.rank()]),
        });
        // The synchronisation between queues follows the queues: with none native besides
        // the main one, there is nothing to synchronise, and it is folded.
        let native_queue = |queue: Technique| {
            paths[queue.rank()]
                .path()
                .is_some_and(|path| Some(path) != queue.row().fallback)
        };
        if !OTHER_QUEUES.into_iter().any(native_queue) {
            paths[Technique::QueueSync.rank()] = select_row(Technique::QueueSync, LinkSet::NONE);
        }
        if let PathState::Blocked(reason) = paths[Technique::Binding.rank()] {
            return Err(GpuError::PathBlocked {
                capability: Technique::Binding.name(),
                reason: reason.text(),
            });
        }
        let api = match (adapter.driver.api, on_metal, metal3) {
            (GpuApiLevel::Reference, _, _) => GpuApiLevel::Reference,
            (_, true, true) => GpuApiLevel::Metal3,
            (_, true, false) => GpuApiLevel::Metal4,
            (api, false, _) => api,
        };
        let indirect_level = Technique::ALL
            .into_iter()
            .zip(paths)
            .filter_map(|(technique, state)| {
                technique
                    .indirect_level()
                    .filter(|_| state.path().is_some())
            })
            .max()
            .unwrap_or_default();
        Ok(Self {
            profile,
            api,
            paths,
            indirect_level,
            needs_paths: NeedsPaths::default(),
        }
        .with_needs_paths())
    }

    /// The generation the device speaks: the value of the fact `gpu.api`.
    pub fn api(&self) -> GpuApiLevel {
        self.api
    }

    /// The profile read at the listing.
    pub fn profile(&self) -> &CapabilityProfile {
        &self.profile
    }

    /// The state of `technique`: one indexed load.
    pub fn path(&self, technique: Technique) -> PathState {
        self.paths[technique.rank()]
    }

    /// Whether `technique` goes by `path`: one byte compared.
    pub fn takes(&self, technique: Technique, path: PathId) -> bool {
        self.path(technique).path() == Some(path)
    }

    /// The highest level of driving by the GPU in use, 0 for none: the fact
    /// `gpu.indirect_level`, one field read.
    pub fn indirect_level(&self) -> u8 {
        self.indirect_level
    }
}

#[cfg(test)]
mod tests {
    use t3dd_settings::KeyedSetting;

    use super::*;
    use crate::model::identity::{AdapterKind, FloorVerdict};
    use crate::reference::{ALL_LINKS, simulated_profile};
    use crate::settings::base::{
        BackgroundQueueChoice, GpuPathSettings, GpuQueueSettings, PathForceChoice,
        PathSettingValues, QueueChoice, force_key,
    };
    use crate::test_support::adapter_of;

    /// An adapter of `column` carrying `links`, of the generation `api`.
    fn adapter(
        column: ApiFamily,
        api: GpuApiLevel,
        links: [LinkSet; Technique::COUNT],
    ) -> GpuAdapterInfo {
        let mut adapter = adapter_of(
            1,
            AdapterKind::Discrete,
            FloorVerdict::Meets,
            simulated_profile(column, links),
        );
        adapter.driver.api = api;
        adapter
    }

    /// Every link carried but, for `technique`, only the links of `ranks`.
    fn all_but(technique: Technique, ranks: &[usize]) -> [LinkSet; Technique::COUNT] {
        let mut all = ALL_LINKS;
        all[technique.rank()] = ranks
            .iter()
            .fold(LinkSet::NONE, |links, &rank| links.with(rank));
        all
    }

    /// The capabilities of `adapter` under `options`.
    fn caps(adapter: &GpuAdapterInfo, options: &DeviceOptions) -> GpuCapabilities {
        GpuCapabilities::select(adapter, options)
            .unwrap_or_else(|error| panic!("the device opens: {error}"))
    }

    /// The options with `metal_api` and `vulkan_binding`.
    fn options(metal_api: MetalApi, vulkan_binding: VulkanBinding) -> DeviceOptions {
        DeviceOptions {
            metal_api,
            vulkan_binding,
            ..DeviceOptions::default()
        }
    }

    /// Checks each `(technique, state)` of `cases` on `caps`.
    fn check(caps: &GpuCapabilities, cases: &[(Technique, PathState)]) {
        for &(technique, state) in cases {
            assert_eq!(caps.path(technique), state, "{technique:?}");
        }
    }

    use PathState::{Blocked, Forced, Taken};

    #[test]
    fn capability_paths_follow_profiles() {
        let defaults = DeviceOptions::default();
        // Metal 4: the links Metal 4 only lead their chain.
        let metal4 = caps(
            &adapter(ApiFamily::Metal, GpuApiLevel::Metal4, ALL_LINKS),
            &defaults,
        );
        assert_eq!(metal4.api(), GpuApiLevel::Metal4);
        check(
            &metal4,
            &[
                (Technique::Binding, Taken(PathId::ARGUMENT_TABLE)),
                (Technique::Cuts, Taken(PathId::QUEUE_BARRIER)),
                (Technique::IndirectLevel1, Taken(PathId::ICB_RANGE_ADDRESS)),
                (Technique::Sparse, Taken(PathId::PLACEMENT_SPARSE)),
                (Technique::CooperativeMatrix, Taken(PathId::TENSOR)),
                (Technique::Timing, Taken(PathId::COUNTER_HEAP)),
                (
                    Technique::NativePipelineCache,
                    Taken(PathId::PIPELINE_ARCHIVE),
                ),
                (Technique::BackgroundQueue, Taken(PathId::SLICES)),
                (Technique::SamplerFeedback, Taken(PathId::SOFTWARE_FEEDBACK)),
                (Technique::AsyncCompute, Taken(PathId::MAIN_QUEUE)),
                (
                    Technique::IndirectLevel3,
                    Blocked(BlockReason::ModuleNotChosen),
                ),
            ],
        );
        assert!(metal4.takes(Technique::Binding, PathId::ARGUMENT_TABLE));
        // Metal 3, the argument table not carried: every link Metal 4 only is left out.
        let metal3 = caps(
            &adapter(
                ApiFamily::Metal,
                GpuApiLevel::Metal4,
                all_but(Technique::Binding, &[1]),
            ),
            &defaults,
        );
        assert_eq!(metal3.api(), GpuApiLevel::Metal3);
        check(
            &metal3,
            &[
                (Technique::Binding, Taken(PathId::ARGUMENT_BUFFER)),
                (Technique::Cuts, Taken(PathId::FENCE_AND_MEMORY_BARRIER)),
                (Technique::IndirectLevel1, Taken(PathId::ICB_RANGE_OFFSET)),
                (Technique::Sparse, Taken(PathId::SPARSE_TEXTURE)),
                (
                    Technique::CooperativeMatrix,
                    Taken(PathId::SIMDGROUP_MATRIX),
                ),
                (Technique::Timing, Taken(PathId::STAGE_BOUNDARY_SAMPLES)),
                (
                    Technique::NativePipelineCache,
                    Taken(PathId::BINARY_ARCHIVE),
                ),
            ],
        );
        // Vulkan: each link of the binding chain; a card without a heap takes the next.
        let vulkan = |binding: &[usize]| {
            caps(
                &adapter(
                    ApiFamily::Vulkan,
                    GpuApiLevel::Vulkan13,
                    all_but(Technique::Binding, binding),
                ),
                &defaults,
            )
        };
        assert!(vulkan(&[0, 1, 2]).takes(Technique::Binding, PathId::DESCRIPTOR_HEAP));
        assert!(vulkan(&[1, 2]).takes(Technique::Binding, PathId::DESCRIPTOR_BUFFER));
        assert!(vulkan(&[2]).takes(Technique::Binding, PathId::DESCRIPTOR_INDEXING));
        let level1 = |links: &[usize]| {
            caps(
                &adapter(
                    ApiFamily::Vulkan,
                    GpuApiLevel::Vulkan14,
                    all_but(Technique::IndirectLevel1, links),
                ),
                &defaults,
            )
        };
        assert!(level1(&[1]).takes(Technique::IndirectLevel1, PathId::MULTI_DRAW_ZEROED));
        assert!(level1(&[]).takes(Technique::IndirectLevel1, PathId::INDIRECT_LOOP));
        let bare = caps(
            &adapter(
                ApiFamily::Vulkan,
                GpuApiLevel::Vulkan13,
                all_but(Technique::IndirectLevel2, &[]),
            ),
            &defaults,
        );
        assert_eq!(bare.api(), GpuApiLevel::Vulkan13);
        check(
            &bare,
            &[
                (Technique::IndirectLevel2, Blocked(BlockReason::NotCarried)),
                (
                    Technique::NativePipelineCache,
                    Taken(PathId::PIPELINE_BINARY),
                ),
            ],
        );
        assert_eq!(bare.indirect_level(), 1);
        // Direct3D 12.
        let d3d12 = caps(
            &adapter(ApiFamily::D3d12, GpuApiLevel::D3d12Sm66, ALL_LINKS),
            &defaults,
        );
        check(
            &d3d12,
            &[
                (Technique::FileToGpu, Taken(PathId::DIRECT_STORAGE)),
                (
                    Technique::CooperativeMatrix,
                    Taken(PathId::SHADER_MODEL_MATRIX),
                ),
                (Technique::Binding, Taken(PathId::DESCRIPTOR_HEAP)),
            ],
        );
        assert_eq!(d3d12.indirect_level(), 2);
        // A console: its kit, but the compute queue never presumed and level 3.
        let console = caps(
            &adapter(ApiFamily::Console, GpuApiLevel::Reference, ALL_LINKS),
            &defaults,
        );
        for technique in Technique::ALL {
            let state = console.path(technique);
            let expected = match technique {
                Technique::AsyncCompute => Taken(PathId::MAIN_QUEUE),
                Technique::IndirectLevel3 => Blocked(BlockReason::ModuleNotChosen),
                _ => Taken(PathId::KIT),
            };
            assert_eq!(state, expected, "{technique:?}");
        }
        // The export's contract never assumes the tables by index, mesh nor rays.
        let web = caps(
            &adapter(ApiFamily::WebGpu, GpuApiLevel::Reference, ALL_LINKS),
            &defaults,
        );
        assert_eq!(web.api(), GpuApiLevel::Reference);
        check(
            &web,
            &[
                (Technique::Binding, Taken(PathId::BOUNDED)),
                (Technique::QueueSync, Taken(PathId::FOLDED_QUEUE)),
                (Technique::Mesh, Taken(PathId::COMPUTE_AND_INDIRECT)),
                (Technique::Rays, Taken(PathId::SOFTWARE_RAYS)),
                (Technique::Timing, Taken(PathId::TIMESTAMP_QUERY)),
            ],
        );
        // No binding: the device does not open.
        assert_eq!(
            GpuCapabilities::select(
                &adapter(
                    ApiFamily::Vulkan,
                    GpuApiLevel::Vulkan13,
                    all_but(Technique::Binding, &[])
                ),
                &defaults,
            ),
            Err(GpuError::PathBlocked {
                capability: "binding",
                reason: "not_carried"
            })
        );
    }

    #[test]
    fn binding_link_follows_settings_and_profile() {
        let full_metal = adapter(ApiFamily::Metal, GpuApiLevel::Metal4, ALL_LINKS);
        let spoken3 = caps(&full_metal, &options(MetalApi::Metal3, VulkanBinding::Auto));
        assert_eq!(spoken3.api(), GpuApiLevel::Metal3);
        check(
            &spoken3,
            &[
                (Technique::Binding, Forced(PathId::ARGUMENT_BUFFER)),
                (Technique::Cuts, Taken(PathId::FENCE_AND_MEMORY_BARRIER)),
            ],
        );
        let spoken4 = caps(&full_metal, &options(MetalApi::Metal4, VulkanBinding::Auto));
        assert_eq!(spoken4.api(), GpuApiLevel::Metal4);
        assert_eq!(
            spoken4.path(Technique::Binding),
            Forced(PathId::ARGUMENT_TABLE)
        );
        let blocked = Err(GpuError::PathBlocked {
            capability: "binding",
            reason: "forced_not_carried",
        });
        let without_table = adapter(
            ApiFamily::Metal,
            GpuApiLevel::Metal4,
            all_but(Technique::Binding, &[1]),
        );
        assert_eq!(
            GpuCapabilities::select(
                &without_table,
                &options(MetalApi::Metal4, VulkanBinding::Auto)
            ),
            blocked
        );
        let indexing_only = adapter(
            ApiFamily::Vulkan,
            GpuApiLevel::Vulkan13,
            all_but(Technique::Binding, &[2]),
        );
        assert_eq!(
            GpuCapabilities::select(
                &indexing_only,
                &options(MetalApi::Auto, VulkanBinding::Heap)
            ),
            blocked
        );
        let indexed = caps(
            &indexing_only,
            &options(MetalApi::Auto, VulkanBinding::Indexing),
        );
        assert_eq!(
            indexed.path(Technique::Binding),
            Forced(PathId::DESCRIPTOR_INDEXING)
        );
        let full_vulkan = adapter(ApiFamily::Vulkan, GpuApiLevel::Vulkan14, ALL_LINKS);
        let buffer = caps(
            &full_vulkan,
            &options(MetalApi::Auto, VulkanBinding::Buffer),
        );
        assert_eq!(
            buffer.path(Technique::Binding),
            Forced(PathId::DESCRIPTOR_BUFFER)
        );
        assert_eq!(buffer.api(), GpuApiLevel::Vulkan14);
    }

    /// The forces of the settings at their defaults, then `change`d.
    fn forces_with(
        change: impl FnOnce(
            &mut GpuQueueSettings,
            &mut t3dd_tasks::Choice,
            &mut Option<u8>,
            &mut KeyedSetting<PathForceChoice>,
        ),
    ) -> DeviceOptions {
        let mut queue = GpuQueueSettings::default();
        let mut tile = t3dd_tasks::Choice::Auto;
        let mut max_level = None;
        let mut force = GpuPathSettings::default().force;
        change(&mut queue, &mut tile, &mut max_level, &mut force);
        let paths = PathSettingValues {
            queue: &queue,
            tile,
            mesh: Default::default(),
            rays: Default::default(),
            indirect_max_level: max_level,
            force: &force,
        }
        .forces()
        .unwrap_or_else(|capability| panic!("{capability} takes the value written"));
        DeviceOptions {
            paths,
            ..DeviceOptions::default()
        }
    }

    #[test]
    fn settings_force_the_paths() {
        let d3d12 = adapter(ApiFamily::D3d12, GpuApiLevel::D3d12Sm66, ALL_LINKS);
        // At their defaults the settings leave every capability to what is read; level 3
        // waits for its module.
        let defaults = caps(&d3d12, &forces_with(|_, _, _, _| {}));
        check(
            &defaults,
            &[
                (
                    Technique::IndirectLevel2,
                    Taken(PathId::EXECUTE_INDIRECT_STATE),
                ),
                (
                    Technique::IndirectLevel3,
                    Blocked(BlockReason::ModuleNotChosen),
                ),
                (Technique::Alias, Taken(PathId::PLACED)),
            ],
        );
        // Level 2 turned off by the bound; level 3 still waits for its module.
        let bounded = caps(&d3d12, &forces_with(|_, _, level, _| *level = Some(1)));
        assert_eq!(bounded.path(Technique::IndirectLevel2), Forced(PathId::OFF));
        assert_eq!(bounded.indirect_level(), 1);
        // A queue native or folded, a capability off, a fallback forced, a native chain forced.
        let partial = all_but(Technique::TileMemory, &[]);
        let forced = caps(
            &adapter(ApiFamily::D3d12, GpuApiLevel::D3d12Sm66, partial),
            &forces_with(|queue, tile, _, force| {
                queue.copy = QueueChoice::Fold;
                queue.compute = QueueChoice::Native;
                *tile = t3dd_tasks::Choice::On;
                force_key(force, Technique::Alias, PathForceChoice::Off);
                force_key(force, Technique::Timing, PathForceChoice::CommandBuffer);
                force_key(force, Technique::Sparse, PathForceChoice::Native);
            }),
        );
        check(
            &forced,
            &[
                (Technique::AsyncCompute, Forced(PathId::COMPUTE_QUEUE)),
                (Technique::CopyQueue, Forced(PathId::MAIN_QUEUE)),
                (Technique::Alias, Forced(PathId::OFF)),
                (Technique::Timing, Forced(PathId::COMMAND_BUFFER)),
                (Technique::Sparse, Forced(PathId::RESERVED)),
                (
                    Technique::TileMemory,
                    Blocked(BlockReason::ForcedNotCarried),
                ),
            ],
        );
        // `native` asks for the first link the card carries in the generation it speaks.
        let sparse_native = forces_with(|_, _, _, force| {
            force_key(force, Technique::Sparse, PathForceChoice::Native);
        });
        let metal4 = adapter(ApiFamily::Metal, GpuApiLevel::Metal4, ALL_LINKS);
        assert_eq!(
            caps(&metal4, &sparse_native).path(Technique::Sparse),
            Forced(PathId::PLACEMENT_SPARSE)
        );
        let mut metal3_options = sparse_native;
        metal3_options.metal_api = MetalApi::Metal3;
        let placement_only = adapter(
            ApiFamily::Metal,
            GpuApiLevel::Metal4,
            all_but(Technique::Sparse, &[0]),
        );
        assert_eq!(
            caps(&placement_only, &metal3_options).path(Technique::Sparse),
            Blocked(BlockReason::ForcedNotCarried)
        );
        // The alias of transients forced to its native chain by its own name.
        let placed = forces_with(|_, _, _, force| {
            force_key(force, Technique::Alias, PathForceChoice::Placed);
        });
        assert_eq!(
            caps(&d3d12, &placed).path(Technique::Alias),
            Forced(PathId::PLACED)
        );
        // A force a row does not take is refused by the capability's name; the diagnosis of a
        // fault is forced to its fallback or off by its own settings.
        let mut refused = crate::model::path::PathForces::FOLLOW;
        assert_eq!(
            refused.set(Technique::Binding, PathForce::Off),
            Err("binding")
        );
        for force in [PathForce::Fallback, PathForce::Off] {
            assert_eq!(refused.set(Technique::FaultDiagnosis, force), Ok(()));
        }
        assert_eq!(
            refused.set(Technique::FaultDiagnosis, PathForce::Native),
            Err("fault_diagnosis")
        );
    }

    #[test]
    fn the_synchronisation_of_queues_follows_the_queues() {
        let d3d12 = adapter(ApiFamily::D3d12, GpuApiLevel::D3d12Sm66, ALL_LINKS);
        // A native copy queue: the queues are synchronised natively.
        let defaults = caps(&d3d12, &forces_with(|_, _, _, _| {}));
        assert_eq!(defaults.path(Technique::QueueSync), Taken(PathId::FENCE));
        // Every queue folded into the main one, by setting or for want of one: nothing to
        // synchronise.
        let folded = forces_with(|queue, _, _, _| {
            queue.copy = QueueChoice::Fold;
            queue.background = BackgroundQueueChoice::Slices;
        });
        assert_eq!(
            caps(&d3d12, &folded).path(Technique::QueueSync),
            Taken(PathId::FOLDED_QUEUE)
        );
        let mut one_queue = all_but(Technique::CopyQueue, &[]);
        one_queue[Technique::BackgroundQueue.rank()] = LinkSet::NONE;
        let alone = adapter(ApiFamily::Vulkan, GpuApiLevel::Vulkan13, one_queue);
        assert_eq!(
            caps(&alone, &forces_with(|_, _, _, _| {})).path(Technique::QueueSync),
            Taken(PathId::FOLDED_QUEUE)
        );
        // The compute queue forced native is a second queue.
        let compute = forces_with(|queue, _, _, _| {
            queue.copy = QueueChoice::Fold;
            queue.background = BackgroundQueueChoice::Off;
            queue.compute = QueueChoice::Native;
        });
        assert_eq!(
            caps(&d3d12, &compute).path(Technique::QueueSync),
            Taken(PathId::FENCE)
        );
    }
}
