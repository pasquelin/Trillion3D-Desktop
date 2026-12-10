//! Who an adapter is: its kind, its driver, the generation of API it speaks, its verdict
//! against the floor, and the key the pipeline cache keeps (`DriverIdentity`).

use t3dd_base::{DisplayKey, read_unsigned_decimal};
use t3dd_collections::{NameError, NameId, intern};

use crate::model::capability::CapabilityProfile;
use crate::model::handles::AdapterId;

/// What kind of adapter it is.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AdapterKind {
    /// Shares its memory and its chip with the processor.
    Integrated,
    /// A card of its own.
    Discrete,
    /// Runs on the processor (a software driver, or the reference backend).
    Software,
    /// Given by a virtual machine.
    Virtual,
}

impl AdapterKind {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Integrated => "integrated",
            Self::Discrete => "discrete",
            Self::Software => "software",
            Self::Virtual => "virtual",
        }
    }
}

/// The generation of API a device speaks: the value of the fact `gpu.api`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum GpuApiLevel {
    /// Metal 4, the main way under Apple.
    Metal4,
    /// Metal 3, the way written for the families and systems Metal 4 does not reach.
    Metal3,
    /// Vulkan 1.3, the floor of Vulkan.
    Vulkan13,
    /// Vulkan 1.4.
    Vulkan14,
    /// Direct3D 12 at shader model 6.6 with enhanced barriers, its floor.
    D3d12Sm66,
    /// The reference backend, on the processor.
    Reference,
}

impl GpuApiLevel {
    /// The text form, the value of the fact `gpu.api`.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Metal4 => "metal4",
            Self::Metal3 => "metal3",
            Self::Vulkan13 => "vulkan13",
            Self::Vulkan14 => "vulkan14",
            Self::D3d12Sm66 => "d3d12",
            Self::Reference => "reference",
        }
    }
}

/// A column of the table of paths: one family of API. A device names its column in its
/// profile; the reference backend takes the column of the profile it simulates.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ApiFamily {
    /// Metal, on the five systems of Apple of the floor.
    Metal,
    /// Vulkan, on Linux, Android and Windows.
    Vulkan,
    /// Direct3D 12, on Windows and Xbox.
    D3d12,
    /// A console, through its maker's kit: its backend says in its profile what the kit
    /// carries.
    Console,
    /// WebGPU, the contract of the export, simulated by the reference backend.
    WebGpu,
}

impl ApiFamily {
    /// Fixed (structure): the columns, in the order of the table.
    pub(crate) const COLUMNS: [Self; 5] = [
        Self::Metal,
        Self::Vulkan,
        Self::D3d12,
        Self::Console,
        Self::WebGpu,
    ];

    /// The column the realizations of the target this crate is built for take: Metal on the
    /// systems of Apple, Direct3D 12 on Windows, WebGPU on the web, Vulkan on every other
    /// target. The target chooses the realizations a binary holds, so it chooses their column
    /// too: no fact is read, and the reference backend simulates this column. A console's own
    /// crate of module makes its reference backend on the column of consoles itself.
    pub const PLATFORM: Self = if cfg!(target_vendor = "apple") {
        Self::Metal
    } else if cfg!(target_os = "windows") {
        Self::D3d12
    } else if cfg!(target_family = "wasm") {
        Self::WebGpu
    } else {
        Self::Vulkan
    };

    /// Its rank among the columns.
    pub(crate) const fn column(self) -> usize {
        self as usize
    }
}

// Each family stands at its own column: a device never reads the chains of another.
const _: () = {
    let mut column = 0;
    while column < ApiFamily::COLUMNS.len() {
        assert!(ApiFamily::COLUMNS[column].column() == column);
        column += 1;
    }
};

/// Fixed (format): the bits of each part of a packed system version, major, minor and patch,
/// 16 bits each, in the order of comparison.
const OS_VERSION_PART_BITS: u32 = u16::BITS;

/// The version of the system, as the fact `os.version` gives it once at start: major, minor
/// and patch.
#[derive(Clone, Copy, PartialEq, Eq, Hash, PartialOrd, Ord, Debug)]
pub struct OsVersion {
    /// The major number.
    pub major: u16,
    /// The minor number.
    pub minor: u16,
    /// The patch number.
    pub patch: u16,
}

impl OsVersion {
    /// Reads `major[.minor[.patch]]`: decimal numbers that fit 16 bits, written with digits
    /// alone and without a leading zero, a missing part read as zero. `None` for any other
    /// text.
    pub fn parse(text: &str) -> Option<Self> {
        let number =
            |part: &str| read_unsigned_decimal(part).and_then(|value| u16::try_from(value).ok());
        let mut parts = text.split('.');
        let major = number(parts.next()?)?;
        let minor = parts.next().map_or(Some(0), number)?;
        let patch = parts.next().map_or(Some(0), number)?;
        if parts.next().is_some() {
            return None;
        }
        Some(Self {
            major,
            minor,
            patch,
        })
    }

    /// The packed form `DriverIdentity::os_version` holds: a newer system gives a larger
    /// number.
    pub const fn packed(self) -> u64 {
        ((self.major as u64) << (OS_VERSION_PART_BITS + OS_VERSION_PART_BITS))
            | ((self.minor as u64) << OS_VERSION_PART_BITS)
            | self.patch as u64
    }
}

/// The identity of a driver: the key the pipeline cache keeps, so that a new driver, a new
/// system or another card makes another key.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct DriverIdentity {
    /// The vendor, as the API numbers it.
    pub vendor: u32,
    /// The device, as the API numbers it.
    pub device: u32,
    /// The version of the driver.
    pub driver_version: u64,
    /// The version of the system, packed (`OsVersion::packed`): left 0 by a backend and
    /// written by the system from the fact `os.version` when it lists the adapters.
    pub os_version: u64,
    /// The generation of API: listed, the highest the adapter carries; for an open device
    /// (`GpuDevice::identity`), the generation it speaks.
    pub api: GpuApiLevel,
}

/// The verdict of an adapter against the floor of its API.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum FloorVerdict {
    /// It meets the floor: it can be chosen.
    Meets,
    /// It misses something: listed with what, never chosen. `missing` is a dotted path, the
    /// published fact followed by the value asked (`gpu.family.apple7`), or `system.version`.
    Below {
        /// What it misses.
        missing: &'static str,
        /// Why, in words (`Mac with an Intel processor (family Mac2)`).
        reason: &'static str,
    },
}

/// Fixed (format): the mark that ends the name of an adapter cut to `name.max_bytes`, so that a
/// person sees the name is cut; counted in `name.max_bytes`.
const ADAPTER_NAME_CUT_MARK: &str = "\u{2026}";

/// Interns the name of an adapter, `text`, as the system gives it. A name longer than
/// `name.max_bytes` is cut at the last boundary of a character that leaves room for
/// `ADAPTER_NAME_CUT_MARK`, the mark added, then interned: an adapter is never refused for the
/// length of its name. The bound is the one the refusal of the interning names. Off the frame,
/// when the adapters are listed: a cut name costs the one text it is written in.
///
/// # Errors
///
/// When the table of interned names is full (`name.table_full`).
pub fn intern_adapter_name(text: &str) -> Result<NameId, NameError> {
    let max_bytes = match intern(text) {
        Err(NameError::TooLong { max_bytes, .. }) => max_bytes,
        interned => return interned,
    };
    // The bound is under the length of `text`, which fits in a `usize`.
    let room = usize::try_from(max_bytes).map_or(text.len(), |room| room.min(text.len()));
    // A bound too small to hold the mark keeps only what fits of the name.
    let Some(kept_room) = room.checked_sub(ADAPTER_NAME_CUT_MARK.len()) else {
        return intern(&text[..text.floor_char_boundary(room)]);
    };
    let kept = &text[..text.floor_char_boundary(kept_room)];
    let mut cut = String::with_capacity(kept.len() + ADAPTER_NAME_CUT_MARK.len());
    cut.push_str(kept);
    cut.push_str(ADAPTER_NAME_CUT_MARK);
    intern(&cut)
}

/// An adapter, as listed: read off the frame, once at start and at each change of the list.
#[derive(Clone, PartialEq, Debug)]
pub struct GpuAdapterInfo {
    /// Its identifier, stable across the session.
    pub id: AdapterId,
    /// Its kind.
    pub kind: AdapterKind,
    /// Its name.
    pub name: NameId,
    /// Its driver.
    pub driver: DriverIdentity,
    /// Whether its memory is the processor's.
    pub unified_memory: bool,
    /// Its verdict against the floor.
    pub floor: FloorVerdict,
    /// The displays it drives, by the identifier the system gives each, without a cap: read off
    /// the frame, where the realization lists them (DXGI by its outputs). Empty under Metal: the
    /// module `gpu` does not know the displays and no module gives them to it; the card of a
    /// display is asked display by display, when a surface is made
    /// (`GpuDevice::drives_display`; `docs/design/gpu.md` amendment 50).
    pub displays: Box<[DisplayKey]>,
    /// What it carries, read without opening a device where the API allows it.
    pub profile: CapabilityProfile,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_platform_column_is_that_of_the_target() {
        #[cfg(target_vendor = "apple")]
        let expected = ApiFamily::Metal;
        #[cfg(target_os = "windows")]
        let expected = ApiFamily::D3d12;
        #[cfg(target_family = "wasm")]
        let expected = ApiFamily::WebGpu;
        #[cfg(not(any(target_vendor = "apple", target_os = "windows", target_family = "wasm")))]
        let expected = ApiFamily::Vulkan;
        assert_eq!(ApiFamily::PLATFORM, expected);
    }

    #[test]
    fn a_newer_system_packs_to_a_larger_number() {
        let older = OsVersion::parse("15.7.3").map(OsVersion::packed);
        let newer = OsVersion::parse("16.0").map(OsVersion::packed);
        assert!(older < newer);
        assert_eq!(
            OsVersion::parse("2"),
            Some(OsVersion {
                major: 2,
                minor: 0,
                patch: 0
            })
        );
    }

    #[test]
    fn a_version_outside_its_form_is_not_read() {
        for text in [
            "", "15.", "15.x", "1.2.3.4", "70000", "-1", "+1", "15.+2", "01", "15.02",
        ] {
            assert_eq!(OsVersion::parse(text), None, "{text}");
        }
    }
}
