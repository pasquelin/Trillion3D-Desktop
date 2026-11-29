//! What a device carries: the profile a backend reads (limits, memory, the native paths it
//! has), and the capabilities of an open device, a value of that device and never a global
//! table: the profile with one state per line of the table of paths.

use crate::model::identity::{ApiFamily, GpuApiLevel};
use crate::model::path::{PathForces, PathState, Technique, TechniqueSet, select_paths};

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
}

/// The memory of an adapter, read.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct AdapterMemory {
    /// The memory of the device, in bytes (the processor's, where it is unified).
    pub device_bytes: u64,
    /// The memory the system lets the engine keep resident, in bytes; read again when the
    /// system says it changed.
    pub budget_bytes: u64,
}

/// What an adapter carries, as its backend reads it, without opening a device where the API
/// allows it. The reference backend takes any profile: that is how every path is tested on a
/// machine that does not carry it.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct CapabilityProfile {
    /// The generation of API.
    pub api: GpuApiLevel,
    /// The column of the table of paths it follows.
    pub column: ApiFamily,
    /// Its family, as the fact `gpu.family` says it: the Apple family, the Vulkan level, the
    /// shader model.
    pub family: &'static str,
    /// The capabilities whose native path it carries.
    pub carried: TechniqueSet,
    /// Whether it renders by tiles.
    pub tile_based: bool,
    /// The tier of render passes, under Direct3D 12 alone.
    pub render_pass_tier: Option<u8>,
    /// Its memory.
    pub memory: AdapterMemory,
    /// Its limits.
    pub limits: GpuLimits,
}

/// The capabilities of an open device: its profile, and one state per line of the table of
/// paths, chosen once at the opening.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GpuCapabilities {
    profile: CapabilityProfile,
    paths: [PathState; Technique::ALL.len()],
}

impl GpuCapabilities {
    /// The capabilities of a device of `profile` under `forces`.
    pub fn select(profile: CapabilityProfile, forces: &PathForces) -> Self {
        Self {
            profile,
            paths: select_paths(profile.column, profile.carried, forces),
        }
    }

    /// The profile read.
    pub fn profile(&self) -> &CapabilityProfile {
        &self.profile
    }

    /// The state of `technique`.
    pub fn path(&self, technique: Technique) -> PathState {
        self.paths[technique.rank()]
    }

    /// Every capability and its state, in the order of the table.
    pub fn paths(&self) -> impl Iterator<Item = (Technique, PathState)> + '_ {
        Technique::ALL.into_iter().zip(self.paths)
    }

    /// The highest level of driving by the GPU in use: the fact `gpu.indirect_level`.
    pub fn indirect_level(&self) -> u8 {
        self.paths()
            .filter_map(|(technique, state)| {
                technique
                    .indirect_level()
                    .filter(|_| state.path().is_some())
            })
            .max()
            .unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use t3dd_settings::{KeyedSetting, choice_value};

    use super::*;
    use crate::model::path::{
        PathForce, PathId, REASON_FORCED_NOT_CARRIED, REASON_NOT_CARRIED, TechniqueSet,
    };
    use crate::reference::simulated_profile;
    use crate::settings::base::{
        GpuPathSettings, GpuQueueSettings, OnOffChoice, PathForceChoice, PathSettingValues,
        QueueChoice, path_force_keys,
    };

    /// The capabilities of a simulated device of `column` carrying `carried` under `forces`.
    fn caps(column: ApiFamily, carried: TechniqueSet, forces: &PathForces) -> GpuCapabilities {
        GpuCapabilities::select(simulated_profile(column, carried), forces)
    }

    /// The profiles simulated for one column: all carried, none, and each one missing.
    fn profiles() -> impl Iterator<Item = TechniqueSet> {
        [TechniqueSet::all(), TechniqueSet::EMPTY]
            .into_iter()
            .chain(Technique::ALL.map(|missing| TechniqueSet::all().without(missing)))
    }

    /// `name` taken.
    fn taken(name: &str, state: PathState) -> bool {
        matches!(state, PathState::Taken(path) if path.name() == name)
    }

    /// The forces of the settings at their defaults, then `change`d.
    fn forces_with(
        change: impl FnOnce(&mut GpuQueueSettings, &mut OnOffChoice, &mut KeyedSetting<PathForceChoice>),
    ) -> PathForces {
        let mut queue = GpuQueueSettings::default();
        let mut tile = OnOffChoice::Auto;
        let mut force = GpuPathSettings::default().force;
        change(&mut queue, &mut tile, &mut force);
        PathSettingValues {
            queue: &queue,
            tile,
            mesh: Default::default(),
            rays: Default::default(),
            indirect_max_level: None,
            force: &force,
        }
        .forces()
        .unwrap_or_else(|error| panic!("{}: {error:?}", "the values are paths of their rows"))
    }

    /// Writes `value` for the key of `technique` in `force`.
    fn force_key(
        force: &mut KeyedSetting<PathForceChoice>,
        technique: Technique,
        value: PathForceChoice,
    ) {
        let key = path_force_keys()
            .position(|key| key == technique)
            .unwrap_or_else(|| panic!("a key of gpu.path.force"));
        let rank = PathForceChoice::ALL
            .iter()
            .position(|&choice| choice == value)
            .unwrap_or_else(|| panic!("a value of the choice"));
        force
            .write(key, &choice_value(rank))
            .unwrap_or_else(|error| panic!("{}: {error:?}", "a choice is written"));
    }

    #[test]
    fn capability_paths_follow_profiles() {
        // Every row, every column, every profile: the native path of the column where it is
        // carried, the fallback of the row otherwise, blocked with its reason only where the
        // row has none.
        for column in ApiFamily::COLUMNS {
            for carried in profiles() {
                let caps = caps(column, carried, &PathForces::FOLLOW);
                for (technique, state) in caps.paths() {
                    let row = technique.row();
                    let native = row
                        .native_of(column)
                        .filter(|_| carried.contains(technique));
                    match (native, row.fallback) {
                        (Some(path), _) | (None, Some(path)) => {
                            assert_eq!(state, PathState::Taken(path), "{technique:?} {column:?}");
                        }
                        (None, None) => assert_eq!(
                            state,
                            PathState::Blocked {
                                capability: row.capability,
                                reason: REASON_NOT_CARRIED
                            }
                        ),
                    }
                }
            }
        }
        // Lines of the table, read as written.
        let all = TechniqueSet::all();
        let metal = caps(ApiFamily::Metal, all, &PathForces::FOLLOW);
        assert!(taken("argument_table", metal.path(Technique::Binding)));
        assert!(taken("slices", metal.path(Technique::BackgroundQueue)));
        assert!(taken(
            "software_feedback",
            metal.path(Technique::SamplerFeedback)
        ));
        assert!(taken("intersector", metal.path(Technique::Rays)));
        let bare_vulkan = caps(ApiFamily::Vulkan, TechniqueSet::EMPTY, &PathForces::FOLLOW);
        assert!(taken(
            "indirect_loop",
            bare_vulkan.path(Technique::IndirectLevel1)
        ));
        assert!(bare_vulkan.path(Technique::IndirectLevel2).path().is_none());
        assert!(taken(
            "compute_and_indirect",
            bare_vulkan.path(Technique::Mesh)
        ));
        assert_eq!(bare_vulkan.indirect_level(), 1);
        // The export's contract never assumes the tables by index, mesh nor rays.
        let web = caps(ApiFamily::WebGpu, all, &PathForces::FOLLOW);
        assert!(taken("bounded", web.path(Technique::Binding)));
        assert!(taken("compute_and_indirect", web.path(Technique::Mesh)));
        assert!(taken("software_rays", web.path(Technique::Rays)));
        let d3d12 = caps(ApiFamily::D3d12, all, &PathForces::FOLLOW);
        assert!(taken("direct_storage", d3d12.path(Technique::FileToGpu)));
        assert_eq!(d3d12.indirect_level(), 3);
    }

    #[test]
    fn settings_force_the_paths() {
        let all = TechniqueSet::all();
        // At their defaults, the settings leave every capability to what is read, but level 3
        // of driving by the GPU, which its own module turns on.
        let defaults = caps(ApiFamily::D3d12, all, &forces_with(|_, _, _| {}));
        assert_eq!(
            defaults.path(Technique::IndirectLevel3),
            PathState::Forced(PathId::OFF)
        );
        assert_eq!(defaults.indirect_level(), 2);
        assert!(taken("placed", defaults.path(Technique::Alias)));
        // A queue folded, a capability off, a fallback forced, a native path forced.
        let forces = forces_with(|queue, tile, force| {
            queue.compute = QueueChoice::Fold;
            *tile = OnOffChoice::On;
            force_key(force, Technique::Alias, PathForceChoice::Off);
            force_key(force, Technique::Timing, PathForceChoice::CommandBuffer);
            force_key(force, Technique::Sparse, PathForceChoice::Native);
        });
        let forced = caps(
            ApiFamily::D3d12,
            all.without(Technique::TileMemory)
                .without(Technique::Sparse),
            &forces,
        );
        assert!(
            matches!(forced.path(Technique::AsyncCompute), PathState::Forced(path) if path.name() == "main_queue")
        );
        assert_eq!(
            forced.path(Technique::Alias),
            PathState::Forced(PathId::OFF)
        );
        assert!(
            matches!(forced.path(Technique::Timing), PathState::Forced(path) if path.name() == "command_buffer")
        );
        let not_carried = |capability| PathState::Blocked {
            capability,
            reason: REASON_FORCED_NOT_CARRIED,
        };
        assert_eq!(
            forced.path(Technique::TileMemory),
            not_carried("tile_memory")
        );
        assert_eq!(forced.path(Technique::Sparse), not_carried("sparse"));
        // A force a row does not take is refused by the capability's name.
        let mut refused = PathForces::FOLLOW;
        assert_eq!(
            refused.set(Technique::Binding, PathForce::Off),
            Err("binding")
        );
    }
}
