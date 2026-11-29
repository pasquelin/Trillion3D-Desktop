//! What the API of the system shows: the adapters, listed at start and at each change, and
//! the opening of a device on one of them. One per process, made by the module; everything
//! here runs off the frame.

use core::any::Any;

use crate::backend::{DeviceOptions, GpuBackend};
use crate::device::GpuDevice;
use crate::model::capability::GpuCapabilities;
use crate::model::error::GpuError;
use crate::model::handles::{AdapterId, DisplayId};
use crate::model::identity::{AdapterKind, FloorVerdict, GpuAdapterInfo, OsVersion};

/// The adapters added and removed by a new reading of the list.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct AdapterChange {
    /// The adapters the new list has and the former had not.
    pub added: Vec<AdapterId>,
    /// The adapters the former list had and the new has not.
    pub removed: Vec<AdapterId>,
}

impl AdapterChange {
    /// What changed from `before` to `after`.
    pub fn between(before: &[GpuAdapterInfo], after: &[GpuAdapterInfo]) -> Self {
        let missing_from = |list: &[GpuAdapterInfo], id| list.iter().all(|other| other.id != id);
        Self {
            added: after
                .iter()
                .map(|adapter| adapter.id)
                .filter(|&id| missing_from(before, id))
                .collect(),
            removed: before
                .iter()
                .map(|adapter| adapter.id)
                .filter(|&id| missing_from(after, id))
                .collect(),
        }
    }

    /// Whether nothing changed.
    pub fn is_empty(&self) -> bool {
        self.added.is_empty() && self.removed.is_empty()
    }
}

/// Which adapter a device opens on (`gpu.adapter.choice`).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum AdapterChoice {
    /// The adapter that drives the display of the window if it is a high performance one;
    /// the high performance one otherwise.
    Auto,
    /// The adapter of this rank in the list.
    Rank(u32),
    /// The adapter of this identifier.
    Id(AdapterId),
}

/// Fixed (structure): the kinds of adapter from the least performance promised to the most;
/// `auto` prefers the last.
const PERFORMANCE_ORDER: [AdapterKind; 4] = [
    AdapterKind::Software,
    AdapterKind::Virtual,
    AdapterKind::Integrated,
    AdapterKind::Discrete,
];

/// How much performance a kind of adapter promises, the higher the better.
fn performance(kind: AdapterKind) -> Option<usize> {
    PERFORMANCE_ORDER.iter().position(|&other| other == kind)
}

/// The system side of the layer: its backend and the adapters it lists.
pub struct GpuSystem {
    backend: Box<dyn GpuBackend>,
    adapters: Vec<GpuAdapterInfo>,
    os_version: u64,
}

impl GpuSystem {
    /// A system over `backend`, its adapters listed at once. `os_version` is the fact
    /// `os.version`, read once at start; it goes into the identity of every adapter, under
    /// every API (0 when the fact is absent).
    ///
    /// # Errors
    ///
    /// What the backend refused when it listed its adapters.
    pub fn new(
        mut backend: Box<dyn GpuBackend>,
        os_version: Option<OsVersion>,
    ) -> Result<Self, GpuError> {
        let os_version = os_version.map_or(0, OsVersion::packed);
        let adapters = list(backend.as_mut(), os_version)?;
        Ok(Self {
            backend,
            adapters,
            os_version,
        })
    }

    /// The adapters, as last listed: every one, those under the floor with what they miss.
    pub fn adapters(&self) -> &[GpuAdapterInfo] {
        &self.adapters
    }

    /// Lists the adapters again, off the frame, and says what changed.
    ///
    /// # Errors
    ///
    /// What the backend refused; the former list is kept.
    pub fn reread_adapters(&mut self) -> Result<AdapterChange, GpuError> {
        let adapters = list(self.backend.as_mut(), self.os_version)?;
        let change = AdapterChange::between(&self.adapters, &adapters);
        self.adapters = adapters;
        Ok(change)
    }

    /// The adapter `choice` names among those that meet the floor; `None` when none
    /// qualifies, which blocks the module with its reason. `auto` takes an adapter that runs
    /// on the processor only if `allow_software`, and prefers the adapter that drives
    /// `window_display` when it is the one of highest performance.
    pub fn choose(
        &self,
        choice: AdapterChoice,
        allow_software: bool,
        window_display: Option<DisplayId>,
    ) -> Option<AdapterId> {
        let usable = |adapter: &&GpuAdapterInfo| adapter.floor == FloorVerdict::Meets;
        match choice {
            AdapterChoice::Rank(rank) => usize::try_from(rank)
                .ok()
                .and_then(|rank| self.adapters.get(rank))
                .filter(usable)
                .map(|adapter| adapter.id),
            AdapterChoice::Id(id) => self
                .adapters
                .iter()
                .filter(usable)
                .find(|adapter| adapter.id == id)
                .map(|adapter| adapter.id),
            AdapterChoice::Auto => self
                .adapters
                .iter()
                .filter(usable)
                .filter(|adapter| allow_software || adapter.kind != AdapterKind::Software)
                .max_by_key(|adapter| {
                    let drives_window =
                        window_display.is_some_and(|display| adapter.displays.contains(&display));
                    (performance(adapter.kind), drives_window)
                })
                .map(|adapter| adapter.id),
        }
    }

    /// Opens a device on `adapter`, off the frame; its capabilities are chosen here, once,
    /// from what the adapter carries and what `options` force.
    ///
    /// # Errors
    ///
    /// `gpu.adapter_not_found` when no adapter of the list has this identifier;
    /// `gpu.adapter_below_floor`, with what it misses, when the adapter is under the floor;
    /// what the backend refused.
    pub fn open(
        &mut self,
        adapter: AdapterId,
        options: &DeviceOptions,
    ) -> Result<GpuDevice, GpuError> {
        let info = self
            .adapters
            .iter()
            .find(|info| info.id == adapter)
            .ok_or(GpuError::AdapterNotFound { adapter })?;
        if let FloorVerdict::Below { missing } = info.floor {
            return Err(GpuError::AdapterBelowFloor { adapter, missing });
        }
        let capabilities = GpuCapabilities::select(info.profile, &options.paths);
        let backend = self.backend.open(adapter, options)?;
        Ok(GpuDevice::new(backend, adapter, capabilities))
    }

    /// The realization itself, cold: only the realization names its type, so only it can find
    /// it again by `downcast_ref`.
    pub fn realization(&self) -> &dyn Any {
        self.backend.as_any()
    }
}

impl core::fmt::Debug for GpuSystem {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("GpuSystem")
            .field("adapters", &self.adapters)
            .field("os_version", &self.os_version)
            .finish_non_exhaustive()
    }
}

/// The adapters of `backend`, each stamped with the version of the system.
fn list(backend: &mut dyn GpuBackend, os_version: u64) -> Result<Vec<GpuAdapterInfo>, GpuError> {
    let mut adapters = backend.adapters()?;
    for adapter in &mut adapters {
        adapter.driver.os_version = os_version;
    }
    Ok(adapters)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::model::identity::ApiFamily;
    use crate::model::path::TechniqueSet;
    use crate::reference::{
        ReferenceBackend, ReferenceDevice, simulated_adapter, simulated_profile,
    };

    /// What an adapter misses in these tests.
    const MISSING: &str = "gpu.family.apple7";

    /// An adapter `id` of `kind` and `floor`, of the column `column` carrying `carried`.
    fn adapter(
        id: u64,
        kind: AdapterKind,
        floor: FloorVerdict,
        column: ApiFamily,
        carried: TechniqueSet,
    ) -> GpuAdapterInfo {
        simulated_adapter(
            AdapterId(id),
            kind,
            floor,
            simulated_profile(column, carried),
        )
        .unwrap_or_else(|error| {
            panic!(
                "{}: {error:?}",
                "the name of a simulated adapter is interned"
            )
        })
    }

    /// An adapter `id` of `kind` at the floor, of the column of Direct3D 12, carrying nothing.
    fn plain(id: u64, kind: AdapterKind) -> GpuAdapterInfo {
        adapter(
            id,
            kind,
            FloorVerdict::Meets,
            ApiFamily::D3d12,
            TechniqueSet::EMPTY,
        )
    }

    /// A system over the reference backend listing `adapters`.
    fn system(adapters: Vec<GpuAdapterInfo>, os: Option<OsVersion>) -> GpuSystem {
        GpuSystem::new(Box::new(ReferenceBackend::new(adapters)), os).unwrap_or_else(|error| {
            panic!("{}: {error:?}", "the reference backend lists its adapters")
        })
    }

    #[test]
    fn adapter_below_floor_is_named() {
        let below = FloorVerdict::Below { missing: MISSING };
        let mut system = system(
            vec![
                adapter(
                    1,
                    AdapterKind::Discrete,
                    below,
                    ApiFamily::Metal,
                    TechniqueSet::all(),
                ),
                plain(2, AdapterKind::Integrated),
            ],
            None,
        );
        // Listed, with what it misses.
        assert_eq!(system.adapters()[0].floor, below);
        // Never chosen, though it promises the most: by rule, by rank, by identifier.
        assert_eq!(
            system.choose(AdapterChoice::Auto, true, None),
            Some(AdapterId(2))
        );
        assert_eq!(system.choose(AdapterChoice::Rank(0), true, None), None);
        assert_eq!(
            system.choose(AdapterChoice::Id(AdapterId(1)), true, None),
            None
        );
        // Refused by its name when asked to open.
        assert_eq!(
            system.open(AdapterId(1), &DeviceOptions::default()).err(),
            Some(GpuError::AdapterBelowFloor {
                adapter: AdapterId(1),
                missing: MISSING
            })
        );
        // No adapter at the floor: nothing chosen, which blocks the module.
        let none = self::system(
            vec![adapter(
                1,
                AdapterKind::Discrete,
                below,
                ApiFamily::Vulkan,
                TechniqueSet::all(),
            )],
            None,
        );
        assert_eq!(none.choose(AdapterChoice::Auto, true, None), None);
    }

    #[test]
    fn auto_prefers_performance_then_the_window_display() {
        let mut integrated = plain(1, AdapterKind::Integrated);
        integrated.displays = Box::new([DisplayId(7)]);
        let software = plain(2, AdapterKind::Software);
        let mut drives = plain(3, AdapterKind::Discrete);
        drives.displays = Box::new([DisplayId(8)]);
        let other = plain(4, AdapterKind::Discrete);
        let system = system(vec![integrated, software.clone(), other, drives], None);
        // The window's adapter is integrated: a high performance one is taken instead.
        let taken = system.choose(AdapterChoice::Auto, false, Some(DisplayId(7)));
        assert!(matches!(taken, Some(AdapterId(3 | 4))), "{taken:?}");
        // Two high performance ones: the one that drives the window.
        assert_eq!(
            system.choose(AdapterChoice::Auto, false, Some(DisplayId(8))),
            Some(AdapterId(3))
        );
        // An adapter on the processor alone is taken only where it is allowed.
        let alone = self::system(vec![software], None);
        assert_eq!(alone.choose(AdapterChoice::Auto, false, None), None);
        assert_eq!(
            alone.choose(AdapterChoice::Auto, true, None),
            Some(AdapterId(2))
        );
    }

    #[test]
    fn two_devices_side_by_side() {
        let mut system = system(
            vec![
                adapter(
                    1,
                    AdapterKind::Discrete,
                    FloorVerdict::Meets,
                    ApiFamily::Vulkan,
                    TechniqueSet::all(),
                ),
                adapter(
                    2,
                    AdapterKind::Integrated,
                    FloorVerdict::Meets,
                    ApiFamily::Metal,
                    TechniqueSet::EMPTY,
                ),
            ],
            None,
        );
        let options = DeviceOptions::default();
        let first = system
            .open(AdapterId(1), &options)
            .unwrap_or_else(|error| panic!("{}: {error:?}", "the first opens"));
        let second = system
            .open(AdapterId(2), &options)
            .unwrap_or_else(|error| panic!("{}: {error:?}", "the second opens"));
        let again = system.open(AdapterId(1), &options).unwrap_or_else(|error| {
            panic!("{}: {error:?}", "a second device on one adapter opens")
        });
        // Each its own capabilities, chosen from its own adapter.
        assert_ne!(first.capabilities(), second.capabilities());
        assert_eq!(first.capabilities(), again.capabilities());
        assert_eq!(first.capabilities().profile().column, ApiFamily::Vulkan);
        assert_eq!(second.capabilities().profile().column, ApiFamily::Metal);
        // Each its own realization, which its own crate alone finds again.
        let adapter_of = |device: &GpuDevice| {
            device
                .realization()
                .downcast_ref::<ReferenceDevice>()
                .map(ReferenceDevice::adapter)
        };
        assert_eq!(adapter_of(&first), Some(AdapterId(1)));
        assert_eq!(adapter_of(&second), Some(AdapterId(2)));
        assert_eq!(adapter_of(&again), Some(AdapterId(1)));
        // Closing one leaves the others whole.
        drop(first);
        assert_eq!(adapter_of(&again), Some(AdapterId(1)));
        assert_eq!(second.adapter(), AdapterId(2));
        assert!(
            system
                .realization()
                .downcast_ref::<ReferenceBackend>()
                .is_some()
        );
    }

    #[test]
    fn an_adapter_that_left_is_not_found() {
        let mut system = system(vec![plain(1, AdapterKind::Discrete)], None);
        assert_eq!(
            system.open(AdapterId(9), &DeviceOptions::default()).err(),
            Some(GpuError::AdapterNotFound {
                adapter: AdapterId(9)
            })
        );
        let change = system
            .reread_adapters()
            .unwrap_or_else(|error| panic!("{}: {error:?}", "the list is read again"));
        assert!(change.is_empty());
        let before = [
            plain(1, AdapterKind::Discrete),
            plain(2, AdapterKind::Discrete),
        ];
        let after = [
            plain(2, AdapterKind::Discrete),
            plain(3, AdapterKind::Discrete),
        ];
        assert_eq!(
            AdapterChange::between(&before, &after),
            AdapterChange {
                added: vec![AdapterId(3)],
                removed: vec![AdapterId(1)],
            }
        );
    }

    #[test]
    fn every_adapter_carries_the_version_of_the_system() {
        let version = |text| OsVersion::parse(text).unwrap_or_else(|| panic!("a version"));
        let adapters = || {
            vec![
                plain(1, AdapterKind::Discrete),
                plain(2, AdapterKind::Integrated),
            ]
        };
        let newer = system(adapters(), Some(version("15.2.1")));
        let older = system(adapters(), Some(version("15.2.0")));
        for (new, old) in newer.adapters().iter().zip(older.adapters()) {
            assert_eq!(new.driver.os_version, version("15.2.1").packed());
            assert_ne!(new.driver, old.driver);
        }
        let unread = system(adapters(), None);
        assert!(
            unread
                .adapters()
                .iter()
                .all(|adapter| adapter.driver.os_version == 0)
        );
    }
}
