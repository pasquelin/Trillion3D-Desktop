//! The base settings of the module `gpu`: which backend, which adapter, which device, and
//! what forces the table of paths. Each default and each bound is written once, here; the
//! module reads them into `DeviceOptions` and into the choice of the adapter.

use t3dd_reflect::{Reflect, Reflected};
use t3dd_settings::{
    CombinationError, KeyedSetting, SettingChoice, SettingSetValue, SettingType, Settings,
};

use crate::model::path::{INDIRECT_LEVELS, PATH_FORCE_SETTING, PathForce, PathForces, Technique};

/// Which realization opens the devices (`gpu.backend`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "gpu.backend_choice")]
pub enum BackendChoice {
    /// The realization of the platform: Metal under Apple, Direct3D 12 under Windows, Vulkan
    /// elsewhere.
    #[default]
    Auto,
    /// Metal.
    Metal,
    /// Vulkan.
    Vulkan,
    /// Direct3D 12.
    D3d12,
    /// A console's realization, brought by its maker's crate of module.
    Console,
    /// The reference backend, on the processor (tests, and integration without a graphics
    /// card).
    Reference,
}

impl BackendChoice {
    /// The text form: the name the reflection publishes for the value, the one `gpu.backend`
    /// takes.
    pub(crate) const fn as_str(self) -> &'static str {
        <Self as Reflected>::TYPE_DESC.variants[self as usize].name
    }
}

/// What a host without a window opens (`gpu.headless`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, SettingChoice, Reflect)]
#[reflect(name = "gpu.headless_choice")]
pub enum HeadlessChoice {
    /// A device without surface: rendering off screen, captures, tests.
    Offscreen,
    /// No device: the host capability `gpu` is absent.
    None,
}

/// Which Metal a device speaks (`gpu.metal.api`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "gpu.metal_api_choice")]
pub enum MetalApi {
    /// Metal 4 where the family and the system carry it, Metal 3 otherwise.
    #[default]
    Auto,
    /// Metal 4.
    Metal4,
    /// Metal 3.
    Metal3,
}

/// The way of binding under Vulkan (`gpu.vulkan.binding`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "gpu.vulkan_binding_choice")]
pub enum VulkanBinding {
    /// The first of the chain the device carries.
    #[default]
    Auto,
    /// The descriptor heap.
    Heap,
    /// The descriptor buffer.
    Buffer,
    /// Indexing, updated after binding.
    Indexing,
}

/// A queue folded or not (`gpu.queue.compute`, `gpu.queue.copy`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "gpu.queue_choice")]
pub enum QueueChoice {
    /// The rule of the queue: the copy queue native where a distinct one exists, folded
    /// otherwise; the compute queue folded while no measured policy shows a winning pair.
    #[default]
    Auto,
    /// The native queue.
    Native,
    /// Folded into the main queue.
    Fold,
}

/// The background queue (`gpu.queue.background`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "gpu.background_queue_choice")]
pub enum BackgroundQueueChoice {
    /// A native queue at low priority where it is read, bounded slices otherwise.
    #[default]
    Auto,
    /// The native queue at low priority.
    Native,
    /// Bounded slices after the image.
    Slices,
    /// No background work on the GPU.
    Off,
}

/// A capability on or off (`gpu.tile.mode`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "gpu.on_off_choice")]
pub enum OnOffChoice {
    /// As the device carries it.
    #[default]
    Auto,
    /// On, or blocked where the device does not carry it.
    On,
    /// Off.
    Off,
}

/// A capability that may only be turned off (`gpu.mesh.mode`, `gpu.rays.mode`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "gpu.auto_off_choice")]
pub enum AutoOffChoice {
    /// As the device carries it.
    #[default]
    Auto,
    /// Off.
    Off,
}

/// The value of `gpu.path.force` for one capability: one of the paths of its row, or `off`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "gpu.path_force_choice")]
pub enum PathForceChoice {
    /// Follow what the device carries.
    #[default]
    Auto,
    /// The native path.
    Native,
    /// Turned off.
    Off,
    /// Placed resources (`alias`).
    Placed,
    /// Times at the start and the end of a command buffer (`timing`).
    CommandBuffer,
    /// A copy through the processor's memory (`shared_surface`).
    CpuCopy,
}

impl PathForceChoice {
    /// The text form: the name the reflection publishes for the value, the one a row of the
    /// table of paths names its forces by.
    pub(crate) const fn as_str(self) -> &'static str {
        <Self as Reflected>::TYPE_DESC.variants[self as usize].name
    }
}

/// Fixed (format): the set of keys of `gpu.path.force`, the capabilities of the table of
/// paths without a setting of their own, in the order of the table.
pub const PATH_FORCE_KEYS: &str = "gpu_path_capabilities";

/// The capabilities `gpu.path.force` takes as keys, in the order of their ranks.
pub(crate) fn path_force_keys() -> impl Iterator<Item = Technique> {
    Technique::ALL
        .into_iter()
        .filter(|technique| technique.row().forced_by == PATH_FORCE_SETTING)
}

/// The settings `gpu.*` of the backend and the host.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "gpu.settings", version = 1, default)]
#[settings(domain = "gpu", group = none)]
pub struct GpuSettings {
    /// Which realization opens the devices; `auto` is the first realization of the binary
    /// that lists an adapter at the floor. A realization that is not in the binary is refused
    /// by its name when the module is prepared: the registry does not know the list.
    #[setting(default = BackendChoice::Auto, machine = none,
              origin = "reasoning: auto is the rule applied at the preparation, the first realization of the binary that lists an adapter at the floor, Direct3D 12 before Vulkan under Windows",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the system of the module is made with its backend"))]
    pub backend: BackendChoice,

    /// What a host without a window opens: a device without surface, or none.
    #[setting(default = by_host(development = HeadlessChoice::Offscreen, shipped = HeadlessChoice::None),
              machine = none,
              origin = "reasoning: a tool without a window still renders images of tests",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(host, reason = "the capabilities of the host follow it"))]
    pub headless: HeadlessChoice,
}

/// The settings `gpu.adapter.*`: which adapter a device opens on.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "gpu.adapter_settings", version = 1, default)]
#[settings(domain = "gpu.adapter", group = none)]
pub struct GpuAdapterSettings {
    /// `auto`, `rank:<n>` (the rank in `gpu.adapter.list`, in decimal) or `id:<x>` (the
    /// identifier of the adapter, in lowercase hexadecimal). A choice that names no adapter
    /// at the floor takes the rule of `auto`, and says so.
    #[reflect(pattern = "^(auto|rank:(0|[1-9][0-9]{0,8})|id:(0|[1-9a-f][0-9a-f]{0,15}))$")]
    #[setting(default = String::from(ADAPTER_CHOICE_AUTO), machine = none,
              origin = "reasoning: the adapter of the window's display if it is a high performance one, the high performance one otherwise",
              sources = "project, platform, user, session", writer = player,
              takes_effect = reload(module, reason = "the device opens on the adapter chosen"))]
    pub choice: String,

    /// Whether `auto` may choose an adapter that runs on the processor.
    #[setting(default = by_host(development = true, shipped = false), machine = none,
              origin = "reasoning: the integration renders on software drivers, a player never without knowing it",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the device opens on the adapter chosen"))]
    pub allow_software: bool,
}

/// Setting default (gpu.adapter.choice): the rule of the choice.
pub const ADAPTER_CHOICE_AUTO: &str = "auto";

/// The setting `gpu.metal.api`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "gpu.metal_settings", version = 1, default)]
#[settings(domain = "gpu.metal", group = none)]
pub struct GpuMetalSettings {
    /// Which Metal a device speaks; `auto` is Metal 4 where the family and the system carry it.
    #[setting(default = MetalApi::Auto, machine = none,
              origin = "to_measure: bench/gpu-enregistrement; Metal 4 is the main way by decision",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the device is opened on one Metal"))]
    pub api: MetalApi,
}

/// The setting `gpu.vulkan.binding`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "gpu.vulkan_settings", version = 1, default)]
#[settings(domain = "gpu.vulkan", group = none)]
pub struct GpuVulkanSettings {
    /// The way of binding under Vulkan; `auto` is the first of the chain the device carries.
    #[setting(default = VulkanBinding::Auto, machine = none,
              origin = "reasoning: the head of the chain the device carries, by decision",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the tables are made at the opening"))]
    pub binding: VulkanBinding,
}

/// The settings `gpu.queue.*`: which logical queues are native.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "gpu.queue_settings", version = 1, default)]
#[settings(domain = "gpu.queue", group = none)]
pub struct GpuQueueSettings {
    /// The compute queue: `auto` folds it into the main queue while no measured policy
    /// shows a pair that wins; `native` forces the native queue.
    #[setting(default = QueueChoice::Auto, machine = none,
              origin = "reasoning: never presumed, folded while no measured policy shows a winning pair (B-GPU-3)",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the queues are made at the opening"))]
    pub compute: QueueChoice,

    /// The copy queue: native, or folded into the main queue.
    #[setting(default = QueueChoice::Auto, machine = none,
              origin = "reasoning: native where a distinct copy queue exists",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the queues are made at the opening"))]
    pub copy: QueueChoice,

    /// The background queue: native at low priority, bounded slices, or off.
    #[setting(default = BackgroundQueueChoice::Auto, machine = none,
              origin = "reasoning: native at low priority where it is read, slices otherwise",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the queues are made at the opening"))]
    pub background: BackgroundQueueChoice,
}

/// The setting `gpu.tile.mode`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "gpu.tile_settings", version = 1, default)]
#[settings(domain = "gpu.tile", group = none)]
pub struct GpuTileSettings {
    /// The tile memory: as read, on, or off.
    #[setting(default = OnOffChoice::Auto, machine = none,
              origin = "reasoning: the capability read",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the paths are chosen at the opening"))]
    pub mode: OnOffChoice,
}

/// The setting `gpu.mesh.mode`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "gpu.mesh_settings", version = 1, default)]
#[settings(domain = "gpu.mesh", group = none)]
pub struct GpuMeshSettings {
    /// Mesh shaders: as read, or off.
    #[setting(default = AutoOffChoice::Auto, machine = none,
              origin = "reasoning: the capability read",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the paths are chosen at the opening"))]
    pub mode: AutoOffChoice,
}

/// The setting `gpu.rays.mode`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "gpu.rays_settings", version = 1, default)]
#[settings(domain = "gpu.rays", group = none)]
pub struct GpuRaysSettings {
    /// Rays: as read, or off.
    #[setting(default = AutoOffChoice::Auto, machine = none,
              origin = "reasoning: the capability read",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the paths are chosen at the opening"))]
    pub mode: AutoOffChoice,
}

/// Setting bound (gpu.indirect.max_level): level 1, carried everywhere.
pub const INDIRECT_MAX_LEVEL_LOWEST: u8 = INDIRECT_LEVELS[0];
/// Setting bound (gpu.indirect.max_level): level 3, the work graphs.
pub const INDIRECT_MAX_LEVEL_HIGHEST: u8 = INDIRECT_LEVELS[2];
/// Setting default (gpu.indirect.max_level): the rule takes at most level 2; level 3 is the
/// module `gpu_work_graphs`, off by default.
pub const INDIRECT_MAX_LEVEL_RULE_CAP: u8 = INDIRECT_LEVELS[1];

/// The setting `gpu.indirect.max_level`.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "gpu.indirect_settings", version = 1, default)]
#[settings(domain = "gpu.indirect", group = none)]
pub struct GpuIndirectSettings {
    /// The highest level of driving by the GPU. Empty (`{}` in a file, `null` in JSON): the
    /// rule, the highest level the device carries, at most 2.
    #[reflect(range(INDIRECT_MAX_LEVEL_LOWEST..=INDIRECT_MAX_LEVEL_HIGHEST), unit = "count(levels)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: empty is the rule, the highest level carried, at most 2",
              sources = "project, platform, user, session", writer = author,
              takes_effect = reload(module, reason = "the paths are chosen at the opening"))]
    pub max_level: Option<u8>,
}

/// The setting `gpu.path.force`, one value per capability of the table without a setting of
/// its own.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "gpu.path_settings", version = 1, default)]
#[settings(domain = "gpu.path", group = none, check = path_forces_valid)]
pub struct GpuPathSettings {
    /// For each capability, one of the paths of its row, or `off`; `auto` follows what the
    /// device carries.
    #[setting(default = PathForceChoice::Auto, machine = none,
              origin = "reasoning: every capability follows what is read",
              sources = "project, platform, user, session", writer = author,
              keys = "gpu_path_capabilities",
              takes_effect = reload(module, reason = "the paths are chosen at the opening"))]
    pub force: KeyedSetting<PathForceChoice>,
}

/// The settings `gpu.path.force` refuses: the one setting of the set.
const PATH_FORCE_IN_CAUSE: &[&str] = &[PATH_FORCE_SETTING];

/// The check of `gpu.path.force`: each value is a path of its row, or `off` where the row
/// takes it.
fn path_forces_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    for (key, technique) in path_force_keys().enumerate() {
        let value = PathForceChoice::from_value(&set.read_keyed(GpuPathSettings::FORCE.field, key));
        if let Ok(value) = value
            && technique.row().force_named(value).is_none()
        {
            return Err(CombinationError {
                settings: PATH_FORCE_IN_CAUSE,
                reason: technique.row().force_refusal,
            });
        }
    }
    Ok(())
}

/// The values of the settings the table of paths reads.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct PathSettingValues<'a> {
    /// `gpu.queue.*`.
    pub queue: &'a GpuQueueSettings,
    /// `gpu.tile.mode`.
    pub tile: OnOffChoice,
    /// `gpu.mesh.mode`.
    pub mesh: AutoOffChoice,
    /// `gpu.rays.mode`.
    pub rays: AutoOffChoice,
    /// `gpu.indirect.max_level`.
    pub indirect_max_level: Option<u8>,
    /// `gpu.path.force`.
    pub force: &'a KeyedSetting<PathForceChoice>,
}

impl PathSettingValues<'_> {
    /// What the settings force on the table of paths; refused with the capability's name
    /// when a value of `gpu.path.force` is not a path of its row (the check of the set
    /// refuses it first).
    pub fn forces(&self) -> Result<PathForces, &'static str> {
        let mut forces = PathForces::FOLLOW;
        let queue = |choice| match choice {
            QueueChoice::Auto => PathForce::Follow,
            QueueChoice::Native => PathForce::Native,
            QueueChoice::Fold => PathForce::Fallback,
        };
        forces.set(Technique::AsyncCompute, queue(self.queue.compute))?;
        forces.set(Technique::CopyQueue, queue(self.queue.copy))?;
        forces.set(
            Technique::BackgroundQueue,
            match self.queue.background {
                BackgroundQueueChoice::Auto => PathForce::Follow,
                BackgroundQueueChoice::Native => PathForce::Native,
                BackgroundQueueChoice::Slices => PathForce::Fallback,
                BackgroundQueueChoice::Off => PathForce::Off,
            },
        )?;
        forces.set(
            Technique::TileMemory,
            match self.tile {
                OnOffChoice::Auto => PathForce::Follow,
                OnOffChoice::On => PathForce::Native,
                OnOffChoice::Off => PathForce::Off,
            },
        )?;
        let auto_off = |choice| match choice {
            AutoOffChoice::Auto => PathForce::Follow,
            AutoOffChoice::Off => PathForce::Off,
        };
        forces.set(Technique::Mesh, auto_off(self.mesh))?;
        forces.set(Technique::Rays, auto_off(self.rays))?;
        forces.bound_indirect_level(
            self.indirect_max_level
                .unwrap_or(INDIRECT_MAX_LEVEL_RULE_CAP),
        );
        for (key, technique) in path_force_keys().enumerate() {
            let force = technique
                .row()
                .force_named(*self.force.get(key))
                .ok_or(technique.name())?;
            forces.set(technique, force)?;
        }
        Ok(forces)
    }
}

/// Writes `value` for the key of `technique` in `force`: the one helper of the tests of the
/// crate that force a path.
#[cfg(test)]
pub(crate) fn force_key(
    force: &mut KeyedSetting<PathForceChoice>,
    technique: Technique,
    value: PathForceChoice,
) {
    let Some(key) = path_force_keys().position(|key| key == technique) else {
        panic!("{technique:?} is a key of gpu.path.force");
    };
    if let Err(error) = force.write(key, &value.to_value()) {
        panic!("a choice is written: {error:?}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_refusal_lists_what_its_row_takes() {
        let variants = <PathForceChoice as Reflected>::TYPE_DESC.variants;
        // Each rank gives a choice, the one the reflection names at that rank: red if the derive
        // skips a rank, or reads them in another order than their names.
        let values: Vec<PathForceChoice> = variants
            .iter()
            .enumerate()
            .map(|(rank, variant)| {
                let Some(value) = PathForceChoice::from_rank(rank) else {
                    panic!("no choice of rank {rank}");
                };
                assert_eq!(value.as_str(), variant.name, "{rank}");
                value
            })
            .collect();
        for technique in path_force_keys() {
            let row = technique.row();
            let mut taken: Vec<&str> = values
                .iter()
                .filter(|&&value| row.force_named(value).is_some())
                .map(|value| value.as_str())
                .collect();
            taken.sort_unstable();
            let listed = row
                .force_refusal
                .strip_prefix(&format!("gpu.path.force.{} takes: ", technique.name()))
                .map(|values| {
                    let mut listed: Vec<&str> = values.split(", ").collect();
                    listed.sort_unstable();
                    listed
                });
            assert_eq!(listed, Some(taken), "{technique:?}");
        }
        assert_eq!(
            Technique::Alias.row().force_refusal,
            "gpu.path.force.alias takes: auto, placed, off"
        );
        assert_eq!(
            Technique::Timing.row().force_refusal,
            "gpu.path.force.timing takes: auto, native, command_buffer"
        );
    }

    #[test]
    fn a_path_outside_its_row_is_refused_by_name() {
        let mut settings = GpuPathSettings::default();
        assert_eq!(path_forces_valid(&settings), Ok(()));
        for (technique, value) in [
            (Technique::Alias, PathForceChoice::Off),
            (Technique::Timing, PathForceChoice::CommandBuffer),
            (Technique::SharedSurface, PathForceChoice::CpuCopy),
            (Technique::Sparse, PathForceChoice::Native),
        ] {
            force_key(&mut settings.force, technique, value);
        }
        assert_eq!(path_forces_valid(&settings), Ok(()));
        // `placed` belongs to the alias of transients, not to sparse resources.
        force_key(
            &mut settings.force,
            Technique::Sparse,
            PathForceChoice::Placed,
        );
        let Err(refusal) = path_forces_valid(&settings) else {
            panic!("refused");
        };
        assert_eq!(refusal.settings, PATH_FORCE_IN_CAUSE);
        assert_eq!(
            refusal.reason,
            "gpu.path.force.sparse takes: auto, native, off"
        );
        let values = PathSettingValues {
            queue: &GpuQueueSettings::default(),
            tile: OnOffChoice::Auto,
            mesh: AutoOffChoice::Auto,
            rays: AutoOffChoice::Auto,
            indirect_max_level: None,
            force: &settings.force,
        };
        assert_eq!(values.forces(), Err("sparse"));
    }

    #[test]
    fn the_keys_of_path_force_are_the_rows_it_forces() {
        // The set of keys the module declares is the one the setting names.
        assert_eq!(
            GpuPathSettings::FORCE.decl().and_then(|decl| decl.keys),
            Some(PATH_FORCE_KEYS)
        );
        let keys: Vec<&str> = path_force_keys().map(Technique::name).collect();
        assert_eq!(
            keys,
            [
                "alias",
                "sparse",
                "sampler_feedback",
                "file_to_gpu",
                "cooperative_matrix",
                "variable_rate",
                "timing",
                "native_pipeline_cache",
                "multi_gpu",
                "shared_surface",
                "multiview",
                "atomic64",
                "forward_progress",
                "hdr_output",
            ]
        );
    }
}
