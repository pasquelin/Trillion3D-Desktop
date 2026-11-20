//! The global allocator of a program: chosen per target by the project, installed by one
//! line, read back by `memory.info`.
//!
//! Installing a global allocator takes the `GlobalAlloc` trait, which Rust marks `unsafe`
//! to implement; the word is written by the library (`mimalloc`, and `cap` for the
//! counting allocator), never here. Our code writes only a declaration,
//! `#[global_allocator] static …`, in the program, through `install_engine_allocator!`.

/// The allocator a project chooses for a target (`memory.allocator`).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum AllocatorChoice {
    /// `auto`: the system's allocator on iOS, iPadOS and Android, whose hardware memory
    /// tagging a replacement allocator would bypass, and in WebAssembly; mimalloc
    /// (version 3) elsewhere.
    Auto,
    /// `mimalloc`: mimalloc, version 3 unless the option `mimalloc-v2` is on.
    Mimalloc,
    /// `mimalloc_v2`: mimalloc version 2, through the option `mimalloc-v2` of this crate.
    MimallocV2,
    /// `system`: the allocator of the system.
    System,
}

impl AllocatorChoice {
    /// The text form.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Auto => "auto",
            Self::Mimalloc => "mimalloc",
            Self::MimallocV2 => "mimalloc_v2",
            Self::System => "system",
        }
    }

    /// What this choice installs on the target this crate is built for.
    pub const fn resolve_for_this_target(self) -> InstalledAllocator {
        match self {
            Self::Auto
                if cfg!(any(
                    target_os = "ios",
                    target_os = "android",
                    target_family = "wasm"
                )) =>
            {
                InstalledAllocator::System
            }
            Self::Auto | Self::Mimalloc | Self::MimallocV2 => MIMALLOC_BUILT,
            Self::System => InstalledAllocator::System,
        }
    }
}

/// The allocator a program runs on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum InstalledAllocator {
    /// mimalloc, version 3.
    Mimalloc3,
    /// mimalloc, version 2.
    Mimalloc2,
    /// The system's allocator.
    System,
}

impl InstalledAllocator {
    /// Its name, as `memory.info` gives it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Mimalloc3 => "mimalloc",
            Self::Mimalloc2 => "mimalloc_v2",
            Self::System => "system",
        }
    }

    /// Whether it is mimalloc, whatever its version.
    pub const fn is_mimalloc(self) -> bool {
        matches!(self, Self::Mimalloc3 | Self::Mimalloc2)
    }
}

/// Whether this crate was built with the option `mimalloc-v2`: one allocator per process,
/// so every mimalloc of the process is then version 2.
pub const MIMALLOC_V2_BUILT: bool = cfg!(feature = "mimalloc-v2");

/// The mimalloc this crate links: version 2 with the option `mimalloc-v2`, else version 3.
const MIMALLOC_BUILT: InstalledAllocator = if MIMALLOC_V2_BUILT {
    InstalledAllocator::Mimalloc2
} else {
    InstalledAllocator::Mimalloc3
};

/// mimalloc counts its version as major × 10000 + minor × 100 + patch: the major version
/// is the version divided by this.
pub const MIMALLOC_VERSION_MAJOR_UNIT: u32 = 10_000;

/// The variable through which what launches the process sets mimalloc's purge delay; the
/// engine reads it back, it cannot set it in time (mimalloc reads its options as it loads).
pub const PURGE_DELAY_VARIABLE: &str = "MIMALLOC_PURGE_DELAY";

/// The variable through which what launches the process asks mimalloc for the large pages
/// of the system (Windows, with the right to lock pages), and its older name, which
/// mimalloc still reads.
pub const LARGE_PAGES_VARIABLES: [&str; 2] =
    ["MIMALLOC_ALLOW_LARGE_OS_PAGES", "MIMALLOC_LARGE_OS_PAGES"];

/// What `memory.info` says of the global allocator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AllocatorInfo {
    /// Which one runs.
    pub installed: InstalledAllocator,
    /// Its version, as mimalloc counts it (`30302` for 3.3.2: see
    /// `MIMALLOC_VERSION_MAJOR_UNIT`); none for the system's.
    pub version: Option<u32>,
    /// The purge delay set before launch, if any, in milliseconds, as mimalloc reads it: a
    /// negative value means "never purge".
    pub purge_delay_ms: Option<i64>,
    /// Its statistics as JSON (mimalloc 3 only). Allocates: in a command, never in a frame.
    pub stats_json: Option<String>,
}

/// Reads what `memory.info` says of the global allocator `installed`. Allocates.
pub fn allocator_info(installed: InstalledAllocator) -> AllocatorInfo {
    let mimalloc = installed.is_mimalloc();
    AllocatorInfo {
        installed,
        version: if mimalloc { mimalloc_version() } else { None },
        purge_delay_ms: mimalloc_option_set(&[PURGE_DELAY_VARIABLE]),
        stats_json: if mimalloc {
            mimalloc_stats_json()
        } else {
            None
        },
    }
}

/// The value of a mimalloc option set by the first of `names` found in the environment, as
/// mimalloc reads it at its start (`mimalloc_option_of`); `None` when none is set or its
/// text is one mimalloc refuses.
pub(crate) fn mimalloc_option_set(names: &[&str]) -> Option<i64> {
    names
        .iter()
        .find_map(|name| std::env::var(name).ok())
        .and_then(|text| mimalloc_option_of(&text))
}

/// The value mimalloc gives an option from the text of its variable: empty, `1`, `TRUE`,
/// `YES` or `ON` (in any case) are 1; `0`, `FALSE`, `NO` or `OFF` are 0; else a signed
/// decimal number, after the white space the C library skips before a number and with
/// nothing after it, kept as it is (a negative purge delay means "never purge"); `None`
/// otherwise, as mimalloc then ignores the variable. A number past 64 bits is kept at the
/// nearest bound, as the C library does.
pub(crate) fn mimalloc_option_of(text: &str) -> Option<i64> {
    const ON: [&str; 4] = ["1", "TRUE", "YES", "ON"];
    const OFF: [&str; 4] = ["0", "FALSE", "NO", "OFF"];
    if text.is_empty() || ON.iter().any(|word| text.eq_ignore_ascii_case(word)) {
        return Some(1);
    }
    if OFF.iter().any(|word| text.eq_ignore_ascii_case(word)) {
        return Some(0);
    }
    // The white space of C: space, tab, line feed, vertical tab, form feed, return.
    let number = text.trim_start_matches([' ', '\t', '\n', '\u{b}', '\u{c}', '\r']);
    let (negative, digits) = match number.as_bytes().first() {
        Some(b'-') => (true, number.get(1..)?),
        Some(b'+') => (false, number.get(1..)?),
        _ => (false, number),
    };
    if digits.is_empty() || !digits.bytes().all(|byte| byte.is_ascii_digit()) {
        return None;
    }
    let magnitude = digits.parse::<u64>().unwrap_or(u64::MAX);
    let value = if negative {
        0_i64.checked_sub_unsigned(magnitude).unwrap_or(i64::MIN)
    } else {
        i64::try_from(magnitude).unwrap_or(i64::MAX)
    };
    Some(value)
}

/// The version of the mimalloc linked in.
#[cfg(not(target_family = "wasm"))]
fn mimalloc_version() -> Option<u32> {
    Some(mimalloc::MiMalloc.version())
}

#[cfg(target_family = "wasm")]
fn mimalloc_version() -> Option<u32> {
    None
}

/// mimalloc's statistics, as JSON: version 3 only.
#[cfg(all(not(target_family = "wasm"), not(feature = "mimalloc-v2")))]
fn mimalloc_stats_json() -> Option<String> {
    mimalloc::MiMalloc::stats_json()
        .ok()
        .map(|json| json.to_string_lossy().into_owned())
}

#[cfg(any(target_family = "wasm", feature = "mimalloc-v2"))]
fn mimalloc_stats_json() -> Option<String> {
    None
}

/// What `install_engine_allocator!` names, so that the program needs no dependency of its
/// own on the allocators. Not part of the interface.
#[doc(hidden)]
pub mod macro_support {
    #[cfg(not(target_family = "wasm"))]
    pub use mimalloc::MiMalloc;
    pub use std::alloc::System;
}

/// Installs the global allocator of the program: the one line that does it. Takes the
/// project's choice for the target, `memory.allocator`, as the generated module list
/// writes it: `auto`, `mimalloc`, `mimalloc_v2` or `system`. `auto` turns into a choice by
/// target: the system's allocator on iOS, iPadOS, Android and WebAssembly, mimalloc
/// elsewhere. `mimalloc_v2` needs the option `mimalloc-v2` of this crate, else it does not
/// compile. In WebAssembly, `mimalloc` and `mimalloc_v2` do not compile either: the browser
/// takes the target's allocator, which `memory.allocator = auto` or `system` gives.
///
/// ```
/// t3dd_alloc::install_engine_allocator!(auto);
/// # fn main() {
/// let values = vec![1_u8; 1024];
/// assert_eq!(values.len(), 1024);
/// # }
/// ```
///
/// An unknown choice does not compile:
///
/// ```compile_fail
/// t3dd_alloc::install_engine_allocator!(fastest);
/// # fn main() {}
/// ```
#[macro_export]
macro_rules! install_engine_allocator {
    (auto) => {
        #[cfg(any(target_os = "ios", target_os = "android", target_family = "wasm"))]
        $crate::install_engine_allocator!(system);
        #[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))]
        $crate::install_engine_allocator!(mimalloc);
    };
    (mimalloc) => {
        #[cfg(target_family = "wasm")]
        compile_error!(
            "`memory.allocator = mimalloc` has no build in WebAssembly: the browser takes the target's allocator; set `memory.allocator` to `auto` or `system` for this target"
        );
        #[cfg(not(target_family = "wasm"))]
        #[global_allocator]
        static ENGINE_GLOBAL_ALLOCATOR: $crate::allocator::macro_support::MiMalloc =
            $crate::allocator::macro_support::MiMalloc;
    };
    (mimalloc_v2) => {
        #[cfg(target_family = "wasm")]
        compile_error!(
            "`memory.allocator = mimalloc_v2` has no build in WebAssembly: the browser takes the target's allocator; set `memory.allocator` to `auto` or `system` for this target"
        );
        #[cfg(not(target_family = "wasm"))]
        const _: () = assert!(
            $crate::allocator::MIMALLOC_V2_BUILT,
            "install_engine_allocator!(mimalloc_v2) needs the option `mimalloc-v2` of t3dd_alloc"
        );
        #[cfg(not(target_family = "wasm"))]
        $crate::install_engine_allocator!(mimalloc);
    };
    (system) => {
        #[global_allocator]
        static ENGINE_GLOBAL_ALLOCATOR: $crate::allocator::macro_support::System =
            $crate::allocator::macro_support::System;
    };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_option_is_read_as_mimalloc_reads_it() {
        for on in ["", "1", "true", "TRUE", "Yes", "on"] {
            assert_eq!(mimalloc_option_of(on), Some(1), "{on:?}");
        }
        for off in ["0", "false", "NO", "Off"] {
            assert_eq!(mimalloc_option_of(off), Some(0), "{off:?}");
        }
        assert_eq!(mimalloc_option_of("250"), Some(250));
        assert_eq!(mimalloc_option_of("-1"), Some(-1));
        assert_eq!(mimalloc_option_of("+7"), Some(7));
        // The C library skips white space before a number, never after it.
        assert_eq!(mimalloc_option_of("  42"), Some(42));
        assert_eq!(mimalloc_option_of(" 0 "), None);
        assert_eq!(mimalloc_option_of("42 "), None);
        for refused in ["soon", "1.5", "0x10", "-", " ", "12ms"] {
            assert_eq!(mimalloc_option_of(refused), None, "{refused:?}");
        }
        assert_eq!(mimalloc_option_of("99999999999999999999"), Some(i64::MAX));
        assert_eq!(mimalloc_option_of("-99999999999999999999"), Some(i64::MIN));
    }

    #[test]
    fn each_choice_resolves_on_this_target() {
        let mimalloc = MIMALLOC_BUILT;
        assert_eq!(
            AllocatorChoice::System.resolve_for_this_target(),
            InstalledAllocator::System
        );
        assert_eq!(
            AllocatorChoice::Mimalloc.resolve_for_this_target(),
            mimalloc
        );
        let phone = cfg!(any(target_os = "ios", target_os = "android"));
        assert_eq!(
            AllocatorChoice::Auto.resolve_for_this_target(),
            if phone {
                InstalledAllocator::System
            } else {
                mimalloc
            }
        );
    }

    #[test]
    fn the_info_of_mimalloc_names_its_version() {
        let info = allocator_info(InstalledAllocator::Mimalloc3);
        let major = info.version.unwrap_or(0) / MIMALLOC_VERSION_MAJOR_UNIT;
        if MIMALLOC_V2_BUILT {
            assert_eq!(major, 2, "{info:?}");
            assert_eq!(info.stats_json, None);
        } else {
            assert_eq!(major, 3, "{info:?}");
            assert!(info.stats_json.is_some_and(|json| json.contains('{')));
        }
        assert_eq!(allocator_info(InstalledAllocator::System).version, None);
    }
}
