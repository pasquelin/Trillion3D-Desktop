//! What the API of the system shows: the adapters, listed at start and at each change, and
//! the opening of a device on one of them. One per process, made by the module; everything
//! here runs off the frame.

use core::any::Any;
use core::cmp::Reverse;
use core::fmt;

use t3dd_base::{DisplayKey, MonotonicClock, read_unsigned_decimal};

use crate::backend::{DeviceOptions, GpuBackend};
use crate::device::GpuDevice;
use crate::model::capability::GpuCapabilities;
use crate::model::error::GpuError;
use crate::model::handles::{ASKED_ID, ASKED_RANK, AdapterAsked, AdapterId};
use crate::model::identity::{
    AdapterKind, DriverIdentity, FloorVerdict, GpuAdapterInfo, OsVersion,
};
use crate::settings::base::ADAPTER_CHOICE_AUTO;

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
    pub(crate) fn between(before: &[GpuAdapterInfo], after: &[GpuAdapterInfo]) -> Self {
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

/// Which adapter a device opens on (`gpu.adapter.choice`): `auto`, `rank:<n>` in decimal, or
/// `id:<x>` in lowercase hexadecimal, one written form for each value.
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

/// Fixed (format): the most digits of a rank, nine, which `u32` always holds.
const RANK_DIGITS: usize = 9;
/// Fixed (format): the base of the digits of an identifier.
const ID_RADIX: u32 = 16;

impl AdapterChoice {
    /// Reads a text of the pattern of `gpu.adapter.choice` (the registry refuses any other
    /// first); every rank of the pattern holds in `u32`. `None` for a text outside it.
    pub fn parse(text: &str) -> Option<Self> {
        if text == ADAPTER_CHOICE_AUTO {
            return Some(Self::Auto);
        }
        if let Some(digits) = text.strip_prefix(ASKED_RANK) {
            if digits.len() > RANK_DIGITS {
                return None;
            }
            return read_unsigned_decimal(digits)
                .and_then(|rank| u32::try_from(rank).ok())
                .map(Self::Rank);
        }
        // Lowercase hexadecimal digits alone, at least one, without a leading zero: the one
        // text of each identifier, as the canonical decimals of the engine.
        let digits = text.strip_prefix(ASKED_ID)?;
        let lower_hex = |byte: &u8| byte.is_ascii_digit() || (b'a'..=b'f').contains(byte);
        if digits.is_empty()
            || !digits.as_bytes().iter().all(lower_hex)
            || matches!(digits.as_bytes(), [b'0', _, ..])
        {
            return None;
        }
        u64::from_str_radix(digits, ID_RADIX)
            .ok()
            .map(|id| Self::Id(AdapterId(id)))
    }
}

impl fmt::Display for AdapterChoice {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Auto => f.write_str(ADAPTER_CHOICE_AUTO),
            Self::Rank(rank) => AdapterAsked::Rank(*rank).fmt(f),
            Self::Id(id) => AdapterAsked::Id(*id).fmt(f),
        }
    }
}

/// How much performance a kind of adapter promises, from the least to the most: what `auto`
/// prefers, high performance first.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Performance {
    /// The processor.
    Processor,
    /// An adapter a virtual machine gives, through its host.
    Virtual,
    /// An adapter that shares the processor's chip and memory.
    SharedChip,
    /// A card of its own.
    OwnCard,
}

/// How much performance `kind` promises; every kind is ranked, by the compiler's check.
fn performance(kind: AdapterKind) -> Performance {
    match kind {
        AdapterKind::Software => Performance::Processor,
        AdapterKind::Virtual => Performance::Virtual,
        AdapterKind::Integrated => Performance::SharedChip,
        AdapterKind::Discrete => Performance::OwnCard,
    }
}

/// The system side of the layer: its backend and the adapters it lists.
pub struct GpuSystem {
    adapters: Vec<GpuAdapterInfo>,
    os_version: u64,
    /// The clock of the engine: the module's, or the system's own for a system made outside
    /// the module; given to each device it opens.
    clock: MonotonicClock,
    backend: Box<dyn GpuBackend>,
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
            adapters,
            os_version,
            clock: MonotonicClock::start(),
            backend,
        })
    }

    /// Takes `clock`, the clock of the engine, for the devices it opens next: what the module
    /// gives at its preparation.
    pub(crate) fn set_clock(&mut self, clock: MonotonicClock) {
        self.clock = clock;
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

    /// The adapter `choice` names. A rank or an identifier opens the adapter it names at the
    /// floor, one on the processor included: the choice is explicit. `auto` takes an adapter
    /// on the processor only if `allow_software`, and prefers the adapter that drives
    /// `window_display` among those of highest performance; between equals, the lowest rank,
    /// the one the system lists first.
    ///
    /// # Errors
    ///
    /// `gpu.adapter_not_found` for a rank past the list or an identifier absent;
    /// `gpu.adapter_below_floor` for an adapter under the floor; `gpu.no_usable_adapter` when
    /// `auto` finds none, with what it saw: the adapters listed, those under the floor, and
    /// those on the processor it refused.
    pub fn choose(
        &self,
        choice: AdapterChoice,
        allow_software: bool,
        window_display: Option<DisplayKey>,
    ) -> Result<AdapterId, GpuError> {
        match choice {
            AdapterChoice::Rank(rank) => usize::try_from(rank)
                .ok()
                .and_then(|rank| self.adapters.get(rank))
                .ok_or(GpuError::AdapterNotFound {
                    asked: AdapterAsked::Rank(rank),
                })
                .and_then(at_floor),
            AdapterChoice::Id(id) => find_adapter(&self.adapters, id).and_then(at_floor),
            AdapterChoice::Auto => {
                let usable = self
                    .adapters
                    .iter()
                    .filter(|adapter| adapter.floor == FloorVerdict::Meets);
                let software = |adapter: &&GpuAdapterInfo| adapter.kind == AdapterKind::Software;
                // `min_by_key` keeps the first of equals: at a tie, the lowest rank, the one
                // the system lists first because it prefers it.
                usable
                    .clone()
                    .filter(|adapter| allow_software || !software(adapter))
                    .min_by_key(|adapter| {
                        let drives_window = window_display
                            .is_some_and(|display| adapter.displays.contains(&display));
                        Reverse((performance(adapter.kind), drives_window))
                    })
                    .map(|adapter| adapter.id)
                    .ok_or_else(|| GpuError::NoUsableAdapter {
                        listed: count(self.adapters.len()),
                        below_floor: count(
                            self.adapters
                                .iter()
                                .filter(|adapter| adapter.floor != FloorVerdict::Meets)
                                .count(),
                        ),
                        software_refused: count(usable.filter(software).count()),
                    })
            }
        }
    }

    /// Opens a device on `adapter`, off the frame: its capabilities are chosen here, once,
    /// and the backend opens exactly what they say.
    ///
    /// # Errors
    ///
    /// `gpu.adapter_not_found` when no adapter of the list has this identifier;
    /// `gpu.adapter_below_floor`, with what it misses, when the adapter is under the floor;
    /// `gpu.path_blocked` when its binding is blocked, before any call to the backend; what
    /// the backend refused.
    pub fn open(
        &mut self,
        adapter: AdapterId,
        options: &DeviceOptions,
    ) -> Result<GpuDevice, GpuError> {
        let info = find_adapter(&self.adapters, adapter)?;
        at_floor(info)?;
        let capabilities = GpuCapabilities::select(info, options)?;
        let identity = DriverIdentity {
            api: capabilities.api(),
            ..info.driver
        };
        let backend = self.backend.open(adapter, &capabilities, options)?;
        GpuDevice::new(
            info.clone(),
            identity,
            capabilities,
            options,
            backend,
            self.clock,
        )
    }

    /// The realization itself, cold: only the realization names its type, so only it can find
    /// it again by `downcast_ref`.
    pub fn realization(&self) -> &dyn Any {
        self.backend.as_any()
    }
}

impl fmt::Debug for GpuSystem {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("GpuSystem")
            .field("adapters", &self.adapters)
            .field("os_version", &self.os_version)
            .finish_non_exhaustive()
    }
}

/// The adapter `id` of `adapters`; `gpu.adapter_not_found` when none has it.
pub(crate) fn find_adapter(
    adapters: &[GpuAdapterInfo],
    id: AdapterId,
) -> Result<&GpuAdapterInfo, GpuError> {
    adapters
        .iter()
        .find(|adapter| adapter.id == id)
        .ok_or(GpuError::AdapterNotFound {
            asked: AdapterAsked::Id(id),
        })
}

/// `adapter`'s identifier if it meets the floor; `gpu.adapter_below_floor`, with what it
/// misses and why, otherwise.
fn at_floor(adapter: &GpuAdapterInfo) -> Result<AdapterId, GpuError> {
    match adapter.floor {
        FloorVerdict::Meets => Ok(adapter.id),
        FloorVerdict::Below { missing, reason } => Err(GpuError::AdapterBelowFloor {
            adapter: adapter.id,
            missing,
            reason,
        }),
    }
}

/// `adapters` as a count of a refusal: no list holds more adapters than `u32` counts, and
/// one that did would say the most it counts.
fn count(adapters: usize) -> u32 {
    t3dd_base::saturated_u32(adapters)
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
    use t3dd_collections::intern;
    use t3dd_reflect::Reflected;

    use super::*;
    use crate::backend::RuntimeConstraints;
    use crate::model::identity::{ApiFamily, GpuApiLevel};
    use crate::model::path::{LinkSet, PathId, Technique};
    use crate::reference::{ReferenceBackend, ReferenceDevice};
    use crate::settings::base::{GpuAdapterSettings, MetalApi};
    use crate::test_support::{BELOW, adapter};

    /// An adapter `id` of `kind` at the floor, of the column of Direct3D 12.
    fn plain(id: u64, kind: AdapterKind) -> GpuAdapterInfo {
        adapter(id, kind, FloorVerdict::Meets, ApiFamily::D3d12)
    }

    /// A system over the reference backend listing `adapters`.
    fn system(adapters: Vec<GpuAdapterInfo>, os: Option<OsVersion>) -> GpuSystem {
        GpuSystem::new(Box::new(ReferenceBackend::new(adapters)), os)
            .unwrap_or_else(|error| panic!("the reference backend lists its adapters: {error}"))
    }

    #[test]
    fn adapter_below_floor_is_named() {
        let mut system = system(
            vec![
                adapter(1, AdapterKind::Discrete, BELOW, ApiFamily::Metal),
                plain(2, AdapterKind::Integrated),
            ],
            None,
        );
        // Listed, with what it misses and why.
        assert_eq!(system.adapters()[0].floor, BELOW);
        let refusal = Err(GpuError::AdapterBelowFloor {
            adapter: AdapterId(1),
            missing: "gpu.family.apple7",
            reason: "Mac with an Intel processor (family Mac2)",
        });
        // Never chosen, though it promises the most: by rule, by rank, by identifier.
        assert_eq!(
            system.choose(AdapterChoice::Auto, true, None),
            Ok(AdapterId(2))
        );
        assert_eq!(system.choose(AdapterChoice::Rank(0), true, None), refusal);
        assert_eq!(
            system.choose(AdapterChoice::Id(AdapterId(1)), true, None),
            refusal
        );
        // Refused by its name when asked to open.
        assert_eq!(
            system.open(AdapterId(1), &DeviceOptions::default()).err(),
            refusal.err()
        );
        // No adapter at the floor: nothing chosen, by name.
        let none = self::system(
            vec![adapter(1, AdapterKind::Discrete, BELOW, ApiFamily::Vulkan)],
            None,
        );
        assert_eq!(
            none.choose(AdapterChoice::Auto, true, None),
            Err(GpuError::NoUsableAdapter {
                listed: 1,
                below_floor: 1,
                software_refused: 0
            })
        );
    }

    #[test]
    fn a_refusal_names_the_adapter_as_the_choice_reads_it() {
        let system = system(
            vec![adapter(
                0x1f,
                AdapterKind::Discrete,
                BELOW,
                ApiFamily::Metal,
            )],
            None,
        );
        let refusal = match system.choose(AdapterChoice::Rank(0), true, None) {
            Err(error) => error.to_string(),
            Ok(id) => panic!("{id} is under the floor"),
        };
        // The number the refusal writes, copied into `gpu.adapter.choice`, names this adapter.
        let written = refusal
            .split_whitespace()
            .find(|word| word.starts_with(ASKED_ID));
        assert_eq!(
            written.and_then(AdapterChoice::parse),
            Some(AdapterChoice::Id(AdapterId(0x1f))),
            "{refusal}"
        );
    }

    #[test]
    fn auto_prefers_performance_then_the_window_display() {
        let mut integrated = plain(1, AdapterKind::Integrated);
        integrated.displays = Box::new([DisplayKey(7)]);
        let software = plain(2, AdapterKind::Software);
        let mut drives = plain(3, AdapterKind::Discrete);
        drives.displays = Box::new([DisplayKey(8)]);
        let other = plain(4, AdapterKind::Discrete);
        // The window's adapter is integrated: the high performance one is taken instead.
        let one_card = system(
            vec![integrated.clone(), software.clone(), drives.clone()],
            None,
        );
        assert_eq!(
            one_card.choose(AdapterChoice::Auto, false, Some(DisplayKey(7))),
            Ok(AdapterId(3))
        );
        // Two high performance ones: the one that drives the window, though listed after.
        let system = system(vec![integrated, software.clone(), other, drives], None);
        assert_eq!(
            system.choose(AdapterChoice::Auto, false, Some(DisplayKey(8))),
            Ok(AdapterId(3))
        );
        // An adapter on the processor: taken by `auto` only where allowed, always when named.
        let alone = self::system(vec![software], None);
        assert_eq!(
            alone.choose(AdapterChoice::Auto, false, None),
            Err(GpuError::NoUsableAdapter {
                listed: 1,
                below_floor: 0,
                software_refused: 1
            })
        );
        assert_eq!(
            alone.choose(AdapterChoice::Auto, true, None),
            Ok(AdapterId(2))
        );
        assert_eq!(
            alone.choose(AdapterChoice::Rank(0), false, None),
            Ok(AdapterId(2))
        );
        assert_eq!(
            alone.choose(AdapterChoice::Rank(1), false, None),
            Err(GpuError::AdapterNotFound {
                asked: AdapterAsked::Rank(1)
            })
        );
    }

    #[test]
    fn auto_takes_the_lowest_rank_on_a_tie() {
        let mut integrated = plain(1, AdapterKind::Integrated);
        integrated.displays = Box::new([DisplayKey(7)]);
        // Two cards of their own, the higher identifier listed first: the rank decides, never
        // the identifier.
        let system = system(
            vec![
                integrated,
                plain(9, AdapterKind::Discrete),
                plain(4, AdapterKind::Discrete),
            ],
            None,
        );
        // No display given.
        assert_eq!(
            system.choose(AdapterChoice::Auto, false, None),
            Ok(AdapterId(9))
        );
        // A display that neither card drives.
        assert_eq!(
            system.choose(AdapterChoice::Auto, false, Some(DisplayKey(7))),
            Ok(AdapterId(9))
        );
        // Two adapters on the processor's chip: the first listed.
        let shared = self::system(
            vec![
                plain(6, AdapterKind::Integrated),
                plain(2, AdapterKind::Integrated),
            ],
            None,
        );
        assert_eq!(
            shared.choose(AdapterChoice::Auto, false, None),
            Ok(AdapterId(6))
        );
    }

    #[test]
    fn adapter_choice_text_round_trips() {
        let pattern = <GpuAdapterSettings as Reflected>::TYPE_DESC
            .fields
            .iter()
            .find(|field| field.name == "choice")
            .and_then(|field| field.pattern)
            .unwrap_or_else(|| panic!("gpu.adapter.choice has a pattern"));
        // The pattern the registry checks, compiled with the type, admits exactly what `parse`
        // reads.
        let admitted = |text: &str| {
            assert_eq!(
                pattern.matches(text),
                AdapterChoice::parse(text).is_some(),
                "{text}"
            );
        };
        for choice in [
            AdapterChoice::Auto,
            AdapterChoice::Rank(0),
            AdapterChoice::Rank(17),
            AdapterChoice::Id(AdapterId(0)),
            AdapterChoice::Id(AdapterId(0x1f)),
            AdapterChoice::Id(AdapterId(u64::MAX)),
        ] {
            assert_eq!(AdapterChoice::parse(&choice.to_string()), Some(choice));
            admitted(&choice.to_string());
        }
        assert_eq!(AdapterChoice::Id(AdapterId(0x1f)).to_string(), "id:1f");
        // Nine digits at most: every rank of the pattern holds in `u32`.
        assert_eq!(
            AdapterChoice::parse("rank:999999999"),
            Some(AdapterChoice::Rank(999_999_999))
        );
        admitted("rank:999999999");
        for outside in [
            "rank:9999999999",
            "rank:1000000000",
            "",
            "Auto",
            "rank:",
            "rank:01",
            "rank:-1",
            "rank:+1",
            "id:",
            "id:01",
            "id:1F",
            "id:x",
            "id:10000000000000000",
            "1",
        ] {
            assert_eq!(AdapterChoice::parse(outside), None, "{outside}");
            admitted(outside);
        }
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
                ),
                adapter(
                    2,
                    AdapterKind::Integrated,
                    FloorVerdict::Meets,
                    ApiFamily::Metal,
                ),
            ],
            None,
        );
        let options = DeviceOptions::default();
        let open = |system: &mut GpuSystem, id| {
            system
                .open(AdapterId(id), &options)
                .unwrap_or_else(|error| panic!("adapter {id} opens: {error}"))
        };
        let first = open(&mut system, 1);
        let second = open(&mut system, 2);
        let again = open(&mut system, 1);
        // Each its own capabilities, chosen from its own adapter.
        assert_ne!(first.capabilities(), second.capabilities());
        assert_eq!(first.capabilities(), again.capabilities());
        assert!(
            first
                .capabilities()
                .takes(Technique::Binding, PathId::DESCRIPTOR_HEAP)
        );
        assert!(
            second
                .capabilities()
                .takes(Technique::Binding, PathId::ARGUMENT_TABLE)
        );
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
        // Each realization opened exactly what the selection chose for it.
        for device in [&first, &second, &again] {
            let opened = device
                .realization()
                .downcast_ref::<ReferenceDevice>()
                .map(ReferenceDevice::capabilities);
            assert_eq!(opened, Some(device.capabilities()));
        }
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
    fn device_identity_carries_the_generation_spoken() {
        let mut metal = adapter(
            1,
            AdapterKind::Integrated,
            FloorVerdict::Meets,
            ApiFamily::Metal,
        );
        metal.driver.api = GpuApiLevel::Metal4;
        let reference = adapter(
            2,
            AdapterKind::Software,
            FloorVerdict::Meets,
            ApiFamily::Metal,
        );
        let mut system = system(vec![metal, reference], OsVersion::parse("15.2"));
        let metal3 = DeviceOptions {
            metal_api: MetalApi::Metal3,
            ..DeviceOptions::default()
        };
        let open = |system: &mut GpuSystem, id, options: &DeviceOptions| {
            system
                .open(AdapterId(id), options)
                .unwrap_or_else(|error| panic!("adapter {id} opens: {error}"))
        };
        let listed = system.adapters()[0].driver;
        let spoken3 = open(&mut system, 1, &metal3);
        assert_eq!(
            *spoken3.identity(),
            DriverIdentity {
                api: GpuApiLevel::Metal3,
                ..listed
            }
        );
        let spoken4 = open(&mut system, 1, &DeviceOptions::default());
        assert_eq!(spoken4.identity().api, GpuApiLevel::Metal4);
        assert_ne!(spoken3.identity(), spoken4.identity());
        // The reference backend keeps its own generation, whatever column it simulates.
        assert_eq!(
            open(&mut system, 2, &metal3).identity().api,
            GpuApiLevel::Reference
        );
    }

    #[test]
    fn the_constraints_of_a_runtime_reach_the_device() {
        let mut system = system(vec![plain(1, AdapterKind::Discrete)], None);
        let extension = intern("ext_one").unwrap_or_else(|error| panic!("{error:?}"));
        let runtime = RuntimeConstraints {
            instance_extensions: Box::new([extension]),
            device_extensions: Box::default(),
            api_version: (1, 3),
            adapter: Some(AdapterId(1)),
        };
        let options = DeviceOptions {
            runtime: Some(runtime.clone()),
            ..DeviceOptions::default()
        };
        let device = system
            .open(AdapterId(1), &options)
            .unwrap_or_else(|error| panic!("the device opens: {error}"));
        let reached = device
            .realization()
            .downcast_ref::<ReferenceDevice>()
            .and_then(ReferenceDevice::runtime);
        assert_eq!(reached, Some(&runtime));
    }

    /// `a_device_gives_the_fiche_of_its_adapter` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`): the fiche
    /// the device gives is the one the listing gave its adapter, read without an allocation; a
    /// realization that cannot say which display its adapter drives leaves the answer to the
    /// displays of that fiche, and none listed says nothing. Faults seen failing: the fiche of
    /// the first adapter listed given whatever the adapter opened; the displays listed not read
    /// when the realization cannot say.
    #[test]
    fn a_device_gives_the_fiche_of_its_adapter() {
        let mut drives = plain(3, AdapterKind::Discrete);
        drives.displays = Box::new([DisplayKey(8)]);
        let mut system = system(vec![plain(1, AdapterKind::Integrated), drives], None);
        let device = system
            .open(AdapterId(3), &DeviceOptions::default())
            .unwrap_or_else(|error| panic!("the device opens: {error}"));
        let mut read = None;
        let counted = t3dd_base::test_support::allocations_of!(|| {
            read = Some(device.adapter_info().id);
        });
        assert_eq!(counted, 0, "no allocation");
        assert_eq!(read, Some(AdapterId(3)));
        assert_eq!(device.adapter_info(), &system.adapters()[1]);
        assert_eq!(device.drives_display(DisplayKey(8)), Some(true));
        assert_eq!(device.drives_display(DisplayKey(7)), Some(false));
        let other = system
            .open(AdapterId(1), &DeviceOptions::default())
            .unwrap_or_else(|error| panic!("the device opens: {error}"));
        assert_eq!(other.drives_display(DisplayKey(8)), None, "nothing listed");
    }

    #[test]
    fn an_adapter_that_left_is_not_found() {
        let mut system = system(vec![plain(1, AdapterKind::Discrete)], None);
        assert_eq!(
            system.open(AdapterId(9), &DeviceOptions::default()).err(),
            Some(GpuError::AdapterNotFound {
                asked: AdapterAsked::Id(AdapterId(9))
            })
        );
        let change = system
            .reread_adapters()
            .unwrap_or_else(|error| panic!("the list is read again: {error}"));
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
                removed: vec![AdapterId(1)]
            }
        );
    }

    #[test]
    fn every_adapter_carries_the_version_of_the_system() {
        let version =
            |text| OsVersion::parse(text).unwrap_or_else(|| panic!("{text} is a version"));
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

    #[test]
    fn a_device_without_binding_does_not_open() {
        let mut bare = plain(1, AdapterKind::Discrete);
        bare.profile.links[Technique::Binding.rank()] = LinkSet::NONE;
        let mut system = system(vec![bare], None);
        assert_eq!(
            system.open(AdapterId(1), &DeviceOptions::default()).err(),
            Some(GpuError::PathBlocked {
                capability: "binding",
                reason: "not_carried"
            })
        );
    }
}
