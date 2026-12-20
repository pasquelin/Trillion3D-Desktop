//! The global allocator of a program: chosen per target by the project, installed by one
//! line, read back by `memory.info`.
//!
//! Installing a global allocator takes the `GlobalAlloc` trait, which Rust marks `unsafe`
//! to implement; the word is written by the library (`mimalloc`, and `cap` for the
//! counting allocator), never here. Our code writes only a declaration,
//! `#[global_allocator] static …`, in the program, through `install_engine_allocator!`.

use std::ffi::{OsString, c_long};
use std::fmt;
use std::sync::OnceLock;

use t3dd_base::{ErrorCode, HasErrorCode};

use crate::codes;
use crate::direct::HugePageAdvice;

t3dd_base::define_choice_table! {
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
    read docs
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

    /// The choice this one comes to on a target whose system is `target_os` (as
    /// `cfg(target_os)` names it) and which is or is not in the WebAssembly family: `auto`
    /// becomes `system` on the systems of [`SYSTEM_ALLOCATOR_SYSTEMS`] and in WebAssembly,
    /// `mimalloc` elsewhere; any other choice stays. None when the choice has no build on
    /// that target: mimalloc, of either version, in WebAssembly, where
    /// `install_engine_allocator!` refuses to compile. For a tool that writes the line of
    /// another target than its own; `install_engine_allocator!(auto)` follows the same rule
    /// by `cfg`. `mimalloc_v2` also needs the option [`MIMALLOC_V2_OPTION`] of this crate,
    /// which the target does not tell: the tool checks it in the game's resolved graph.
    pub fn for_target(self, target_os: &str, wasm_family: bool) -> Option<AllocatorChoice> {
        match self {
            Self::Auto if wasm_family || SYSTEM_ALLOCATOR_SYSTEMS.contains(&target_os) => {
                Some(Self::System)
            }
            Self::Auto => Some(Self::Mimalloc),
            Self::Mimalloc | Self::MimallocV2 if wasm_family => None,
            chosen => Some(chosen),
        }
    }

    /// What this choice installs on the target this crate is built for, by the rule of
    /// [`Self::for_target`] on this target. None where `install_engine_allocator!` does not
    /// compile with this choice: mimalloc in WebAssembly, and `mimalloc_v2` without the
    /// option [`MIMALLOC_V2_OPTION`]. One allocator per process: with that option on, every
    /// mimalloc is version 2.
    pub fn resolve_for_this_target(self) -> Option<InstalledAllocator> {
        let wasm_family = cfg!(target_family = "wasm");
        match self.for_target(std::env::consts::OS, wasm_family)? {
            Self::System => Some(InstalledAllocator::System),
            Self::MimallocV2 if !MIMALLOC_V2_BUILT => None,
            Self::Auto | Self::Mimalloc | Self::MimallocV2 => Some(MIMALLOC_BUILT),
        }
    }
}

/// Setting default (memory.allocator): the part of the rule of `auto` that names systems,
/// those on which `memory.allocator = auto` takes the system's allocator, as
/// `cfg(target_os)` names them. On these phones and tablets the system's allocator tags
/// memory in hardware, where the hardware has it, which a replacement allocator would
/// bypass (DEC-153). WebAssembly takes it too, by its family; everywhere else, `auto` takes
/// mimalloc.
pub const SYSTEM_ALLOCATOR_SYSTEMS: &[&str] = &["ios", "android"];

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

/// What the program said it installs; nothing until it says it (`say_installed_choice`).
static INSTALLED_CHOICE: OnceLock<AllocatorChoice> = OnceLock::new();

/// Says the allocator this program installs: the constant `ENGINE_ALLOCATOR` its line
/// `install_engine_allocator!` writes. A library cannot see the line of the program it is linked
/// into: the program gives it, by the builder of the engine or here, before its host starts. Said
/// once per process, as the allocator is installed: the first one stays.
pub fn say_installed_choice(choice: AllocatorChoice) {
    INSTALLED_CHOICE.get_or_init(|| choice);
}

/// The choice this program was built with, as it said it (`say_installed_choice`); `system` when
/// it said none: a program without the line runs on the system's allocator.
pub fn installed_choice() -> AllocatorChoice {
    INSTALLED_CHOICE
        .get()
        .copied()
        .unwrap_or(AllocatorChoice::System)
}

/// The option of this crate that builds mimalloc version 2, as its manifest names it: a
/// tool that writes `install_engine_allocator!(mimalloc_v2)` for a game checks that the game
/// turns it on, since the line does not compile without it.
pub const MIMALLOC_V2_OPTION: &str = "mimalloc-v2";

/// Whether this crate was built with the option `mimalloc-v2`: one allocator per process,
/// so every mimalloc of the process is then version 2.
pub const MIMALLOC_V2_BUILT: bool = cfg!(feature = "mimalloc-v2");

/// The mimalloc this crate links: version 2 with the option `mimalloc-v2`, else version 3.
const MIMALLOC_BUILT: InstalledAllocator = if MIMALLOC_V2_BUILT {
    InstalledAllocator::Mimalloc2
} else {
    InstalledAllocator::Mimalloc3
};

/// Fixed (format): mimalloc counts its version as major × 10000 + minor × 100 + patch; the
/// major version is the version divided by this.
pub const MIMALLOC_VERSION_MAJOR_UNIT: u32 = 10_000;

/// Fixed (standard): the variable through which what launches the process sets mimalloc's
/// purge delay, and its older name, which mimalloc still reads; the engine reads it back,
/// it cannot set it in time (mimalloc reads its options as it loads).
pub const PURGE_DELAY_VARIABLES: [&str; 2] = ["MIMALLOC_PURGE_DELAY", "MIMALLOC_RESET_DELAY"];

/// Fixed (standard): the variable through which what launches the process asks mimalloc
/// for the large pages of the system (Windows, with the right to lock pages), and its older
/// name, which mimalloc still reads.
pub const LARGE_PAGES_VARIABLES: [&str; 2] =
    ["MIMALLOC_ALLOW_LARGE_OS_PAGES", "MIMALLOC_LARGE_OS_PAGES"];

/// `memory.allocator_readings_unavailable`: mimalloc runs, and its version and its statistics
/// are not read, because the engine does not take, on this target, the interface of mimalloc
/// that reads them (the option `extended` of the crate `mimalloc`, under the condition of the
/// readings of this crate's manifest). A capability the platform does not carry; the
/// allocator itself is the same on every target.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct MimallocReadingsUnavailable;

impl HasErrorCode for MimallocReadingsUnavailable {
    fn code(&self) -> ErrorCode {
        codes::ALLOCATOR_READINGS_UNAVAILABLE
    }
}

impl fmt::Display for MimallocReadingsUnavailable {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(
            "the engine does not take, on this target, the interface of mimalloc that reads its version and its statistics: with version 3 of the library it does not build here",
        )
    }
}

/// What `memory.info` says of the global allocator.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AllocatorInfo {
    /// Which one runs.
    pub installed: InstalledAllocator,
    /// Its version, as mimalloc counts it (`30302` for 3.3.2: see
    /// `MIMALLOC_VERSION_MAJOR_UNIT`); none for the system's, and none where
    /// `readings_unavailable` says why.
    pub version: Option<u32>,
    /// The purge delay set before launch, if any, in milliseconds, as mimalloc reads it: a
    /// negative value means "never purge". None when the system's allocator runs, on which
    /// the variable acts on nothing.
    pub purge_delay_ms: Option<i64>,
    /// Its statistics as JSON (mimalloc 3 only); none where `readings_unavailable` says why.
    /// Allocates: in a command, never in a frame.
    pub stats_json: Option<String>,
    /// Said when mimalloc runs and yet neither its version nor its statistics are read, where
    /// [`MIMALLOC_READINGS_BUILT`] is false; `None` where they are read, and when the
    /// system's allocator runs, which has neither.
    pub readings_unavailable: Option<MimallocReadingsUnavailable>,
    /// Where huge pages come from the allocator (Windows): served to mimalloc's own memory
    /// when it runs and what launched the process asked its large pages, else refused with
    /// the reason; `None` elsewhere. A direct buffer, mapped outside the allocator, never
    /// gets them.
    pub large_pages: Option<HugePageAdvice>,
}

/// Reads what `memory.info` says of the global allocator `installed`. Allocates.
pub fn allocator_info(installed: InstalledAllocator) -> AllocatorInfo {
    allocator_info_with(installed, MIMALLOC_READINGS, mimalloc_variable)
}

/// `allocator_info`, with `readings` what reads mimalloc on this build, `None` where the
/// interface that reads it does not build, and `variable` what reads the environment. The
/// system's allocator has neither mimalloc's readings nor its purge delay: none is read.
fn allocator_info_with(
    installed: InstalledAllocator,
    readings: Option<MimallocReadings>,
    variable: impl Fn(&str) -> Option<OsString>,
) -> AllocatorInfo {
    let (version, stats_json, readings_unavailable) = match readings {
        _ if !installed.is_mimalloc() => (None, None, None),
        Some(read) => {
            let (version, stats_json) = read();
            (Some(version), stats_json, None)
        }
        None => (None, None, Some(MimallocReadingsUnavailable)),
    };
    let purge_delay_ms = if installed.is_mimalloc() {
        mimalloc_option_in(&PURGE_DELAY_VARIABLES, variable)
    } else {
        None
    };
    AllocatorInfo {
        installed,
        version,
        purge_delay_ms,
        stats_json,
        readings_unavailable,
        large_pages: large_pages_here(installed),
    }
}

/// What reads mimalloc: its version, and its statistics as JSON where its version gives them.
type MimallocReadings = fn() -> (u32, Option<String>);

/// Writes the items after `reads` where this build reads mimalloc, and those after `elsewhere`
/// on every other target, under the one condition `$reads_here`: the list of targets is written
/// once, for the reading, its absence and the module that reads.
macro_rules! where_mimalloc_reads {
    (($reads_here:meta) reads { $($reads:item)* } elsewhere { $($elsewhere:item)* }) => {
        $( #[cfg($reads_here)] $reads )*
        $( #[cfg(not($reads_here))] $elsewhere )*
    };
}

// In version 3, the targets where the manifest takes the interface `extended` of mimalloc; in
// version 2, every target but WebAssembly.
where_mimalloc_reads! {
    (any(
        any(
            target_arch = "x86",
            target_arch = "x86_64",
            target_arch = "mips",
            target_arch = "mips64",
            target_arch = "sparc64",
            all(target_arch = "aarch64", target_os = "macos"),
            all(
                any(
                    target_arch = "aarch64",
                    target_arch = "arm",
                    target_arch = "powerpc",
                    target_arch = "powerpc64",
                    target_arch = "riscv32",
                    target_arch = "riscv64",
                    target_arch = "s390x"
                ),
                not(any(windows, target_vendor = "apple", target_os = "vita"))
            )
        ),
        all(feature = "mimalloc-v2", not(target_family = "wasm"))
    ))
    reads {
        /// The readings of mimalloc on this target: in version 3 under the condition of the
        /// readings of the manifest, in version 2 on every target but WebAssembly.
        const MIMALLOC_READINGS: Option<MimallocReadings> = Some(mimalloc_readings::read);

        /// The readings of mimalloc through its interface `extended`.
        mod mimalloc_readings {
            /// The version of the mimalloc linked in, and its statistics as JSON.
            pub(super) fn read() -> (u32, Option<String>) {
                (mimalloc::MiMalloc.version(), stats_json())
            }

            /// mimalloc's statistics, as JSON: version 3 only.
            #[cfg(not(feature = "mimalloc-v2"))]
            fn stats_json() -> Option<String> {
                mimalloc::MiMalloc::stats_json()
                    .ok()
                    .map(|json| json.to_string_lossy().into_owned())
            }

            /// Version 2 gives no statistics as JSON.
            #[cfg(feature = "mimalloc-v2")]
            fn stats_json() -> Option<String> {
                None
            }
        }
    }
    elsewhere {
        /// None elsewhere: in WebAssembly, where mimalloc is not linked, and, in version 3, where
        /// the interface that reads it does not build.
        const MIMALLOC_READINGS: Option<MimallocReadings> = None;
    }
}

/// Whether this build reads mimalloc's version, and in version 3 its statistics: where it
/// does not, `allocator_info` says [`MimallocReadingsUnavailable`] while mimalloc runs.
pub const MIMALLOC_READINGS_BUILT: bool = MIMALLOC_READINGS.is_some();

/// Windows: what mimalloc's large pages give. The variables are read once, as mimalloc
/// reads them once, as it loads.
#[cfg(target_os = "windows")]
fn large_pages_here(installed: InstalledAllocator) -> Option<HugePageAdvice> {
    static READ_ONCE: std::sync::OnceLock<Option<i64>> = std::sync::OnceLock::new();
    let asked =
        *READ_ONCE.get_or_init(|| mimalloc_option_in(&LARGE_PAGES_VARIABLES, mimalloc_variable));
    Some(large_pages_of(installed, asked))
}

/// Elsewhere, huge pages do not come from the allocator.
#[cfg(not(target_os = "windows"))]
const fn large_pages_here(_installed: InstalledAllocator) -> Option<HugePageAdvice> {
    None
}

/// What mimalloc's large pages give the allocator's memory: served when the allocator is
/// mimalloc and what launched the process asked them (`asked`, the value of the variable
/// as mimalloc reads it); refused with the reason otherwise.
#[cfg(any(target_os = "windows", test))]
fn large_pages_of(installed: InstalledAllocator, asked: Option<i64>) -> HugePageAdvice {
    if !installed.is_mimalloc() {
        HugePageAdvice::Unavailable {
            reason: "large pages come from mimalloc here, and the program runs on the system's allocator",
        }
    } else if asked.is_some_and(|value| value != 0) {
        HugePageAdvice::ServedByAllocator
    } else {
        HugePageAdvice::Unavailable {
            reason: "mimalloc serves large pages only when what launches the process sets `MIMALLOC_ALLOW_LARGE_OS_PAGES`",
        }
    }
}

/// The value of a mimalloc option set by the first of `names` that `variable` finds in the
/// environment, as mimalloc reads it at its start (`mimalloc_option_of`); `None` when none
/// is set or its text is one mimalloc refuses. A value that is not text is one mimalloc
/// refuses: the older names are not tried, as mimalloc stops at the first name found.
fn mimalloc_option_in(names: &[&str], variable: impl Fn(&str) -> Option<OsString>) -> Option<i64> {
    let value = names.iter().find_map(|name| variable(name))?;
    value.to_str().and_then(mimalloc_option_of)
}

/// Windows: the variable by its name, which the system compares without case.
#[cfg(target_os = "windows")]
fn mimalloc_variable(name: &str) -> Option<OsString> {
    set_under_windows(std::env::var_os(name))
}

/// Under Windows, mimalloc takes an empty variable for an absent one.
#[cfg(any(target_os = "windows", test))]
fn set_under_windows(value: Option<OsString>) -> Option<OsString> {
    value.filter(|value| !value.is_empty())
}

/// Elsewhere: the first variable of the environment named `name` in any case, as mimalloc
/// looks it up; an empty one is set.
#[cfg(not(target_os = "windows"))]
fn mimalloc_variable(name: &str) -> Option<OsString> {
    variable_named(std::env::vars_os(), name)
}

/// The value of the first variable of `environment` whose name is `name`, case aside.
#[cfg(any(not(target_os = "windows"), test))]
fn variable_named(
    environment: impl IntoIterator<Item = (OsString, OsString)>,
    name: &str,
) -> Option<OsString> {
    environment.into_iter().find_map(|(key, value)| {
        key.as_encoded_bytes()
            .eq_ignore_ascii_case(name.as_bytes())
            .then_some(value)
    })
}

/// The largest C `long`, where `strtol` stops a number: 32 bits under Windows, 64 on other
/// 64-bit systems. Computed from its width, so that no conversion is written per system.
const C_LONG_MAX: i64 = i64::MAX >> (i64::BITS - c_long::BITS);
/// The smallest C `long`.
const C_LONG_MIN: i64 = -C_LONG_MAX - 1;

/// The value mimalloc gives an option from the text of its variable: empty, `1`, `TRUE`,
/// `YES` or `ON` (in any case) are 1; `0`, `FALSE`, `NO` or `OFF` are 0; else a signed
/// decimal number, after the white space the C library skips before a number and with
/// nothing after it, kept as it is (a negative purge delay means "never purge"); `None`
/// otherwise, as mimalloc then ignores the variable. A number past the C `long` (32 bits
/// under Windows, 64 on other 64-bit systems) is kept at its nearest bound, as `strtol`
/// does.
pub(crate) fn mimalloc_option_of(text: &str) -> Option<i64> {
    /// Fixed (standard): the words mimalloc reads as true.
    const ON: [&str; 4] = ["1", "TRUE", "YES", "ON"];
    /// Fixed (standard): the words mimalloc reads as false.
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
    Some(value.clamp(C_LONG_MIN, C_LONG_MAX))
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
/// compile. In WebAssembly, `mimalloc` and `mimalloc_v2` do not compile either: WebAssembly
/// takes the system's allocator, which `memory.allocator = auto` or `system` gives.
///
/// The line also writes the constant `ENGINE_ALLOCATOR`, the choice installed. The program gives it
/// to the builder of the engine (`EngineBuilder::allocator`), or to [`say_installed_choice`]:
/// `memory.allocator` then shows it. A program that never reads it is told by the compiler
/// (`dead_code`).
///
/// ```
/// t3dd_alloc::install_engine_allocator!(auto);
/// # fn main() {
/// t3dd_alloc::say_installed_choice(ENGINE_ALLOCATOR);
/// assert_eq!(t3dd_alloc::installed_choice(), t3dd_alloc::AllocatorChoice::Auto);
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
        $crate::install_engine_allocator!(@choice Auto);
        #[cfg(any(target_os = "ios", target_os = "android", target_family = "wasm"))]
        $crate::install_engine_allocator!(@system);
        #[cfg(not(any(target_os = "ios", target_os = "android", target_family = "wasm")))]
        $crate::install_engine_allocator!(@mimalloc);
    };
    (mimalloc) => {
        $crate::install_engine_allocator!(@choice Mimalloc);
        $crate::install_engine_allocator!(@mimalloc);
    };
    (system) => {
        $crate::install_engine_allocator!(@choice System);
        $crate::install_engine_allocator!(@system);
    };
    (@choice $choice:ident) => {
        /// The global allocator this program installs, for the builder of the engine.
        pub const ENGINE_ALLOCATOR: $crate::AllocatorChoice = $crate::AllocatorChoice::$choice;
    };
    (@mimalloc) => {
        #[cfg(target_family = "wasm")]
        compile_error!(
            "`memory.allocator = mimalloc` has no build in WebAssembly: WebAssembly takes the system's allocator; set `memory.allocator` to `auto` or `system` for this target"
        );
        #[cfg(not(target_family = "wasm"))]
        #[global_allocator]
        static ENGINE_GLOBAL_ALLOCATOR: $crate::allocator::macro_support::MiMalloc =
            $crate::allocator::macro_support::MiMalloc;
    };
    (mimalloc_v2) => {
        $crate::install_engine_allocator!(@choice MimallocV2);
        #[cfg(target_family = "wasm")]
        compile_error!(
            "`memory.allocator = mimalloc_v2` has no build in WebAssembly: WebAssembly takes the system's allocator; set `memory.allocator` to `auto` or `system` for this target"
        );
        #[cfg(not(target_family = "wasm"))]
        const _: () = assert!(
            $crate::allocator::MIMALLOC_V2_BUILT,
            "install_engine_allocator!(mimalloc_v2) needs the option `mimalloc-v2` of t3dd_alloc"
        );
        #[cfg(not(target_family = "wasm"))]
        $crate::install_engine_allocator!(@mimalloc);
    };
    (@system) => {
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
        let (long_min, long_max) = (C_LONG_MIN, C_LONG_MAX);
        // The bounds are the C `long`'s of this target, compared as text (one type or two).
        assert_eq!(long_max.to_string(), c_long::MAX.to_string());
        assert_eq!(long_min.to_string(), c_long::MIN.to_string());
        assert_eq!(mimalloc_option_of("99999999999999999999"), Some(long_max));
        assert_eq!(mimalloc_option_of("-99999999999999999999"), Some(long_min));
        assert_eq!(
            mimalloc_option_of("4294967296"),
            Some(4_294_967_296_i64.min(long_max))
        );
        assert_eq!(
            mimalloc_option_of("-4294967296"),
            Some((-4_294_967_296_i64).max(long_min))
        );
    }

    fn environment(pairs: &[(&str, &str)]) -> Vec<(OsString, OsString)> {
        pairs
            .iter()
            .map(|(key, value)| (OsString::from(key), OsString::from(value)))
            .collect()
    }

    #[test]
    fn a_variable_is_found_as_mimalloc_finds_it() {
        // Outside Windows: names compared case aside, the first one found wins, and an
        // empty value is set (it reads as 1).
        let unix = environment(&[
            ("PATH", "/bin"),
            ("mimalloc_reset_delay", "50"),
            ("Mimalloc_Purge_Delay", "250"),
        ]);
        let lookup = |name: &str| variable_named(unix.clone(), name);
        assert_eq!(
            mimalloc_option_in(&PURGE_DELAY_VARIABLES, lookup),
            Some(250)
        );
        let older = environment(&[("MIMALLOC_RESET_DELAY", "50")]);
        let lookup = |name: &str| variable_named(older.clone(), name);
        assert_eq!(mimalloc_option_in(&PURGE_DELAY_VARIABLES, lookup), Some(50));
        let empty = environment(&[("MIMALLOC_PURGE_DELAY", ""), ("MIMALLOC_RESET_DELAY", "50")]);
        let lookup = |name: &str| variable_named(empty.clone(), name);
        assert_eq!(mimalloc_option_in(&PURGE_DELAY_VARIABLES, lookup), Some(1));
        // Under Windows, an empty variable is absent: the older name is read.
        let lookup = |name: &str| set_under_windows(variable_named(empty.clone(), name));
        assert_eq!(mimalloc_option_in(&PURGE_DELAY_VARIABLES, lookup), Some(50));
        let lookup = |_: &str| set_under_windows(Some(OsString::new()));
        assert_eq!(mimalloc_option_in(&PURGE_DELAY_VARIABLES, lookup), None);
    }

    #[cfg(unix)]
    #[test]
    fn a_value_that_is_not_text_is_refused_without_reading_the_older_name() {
        use std::os::unix::ffi::OsStringExt;
        let mut not_text = environment(&[("MIMALLOC_RESET_DELAY", "50")]);
        not_text.insert(
            0,
            (
                OsString::from("MIMALLOC_PURGE_DELAY"),
                OsString::from_vec(vec![0x32, 0xff]),
            ),
        );
        let lookup = |name: &str| variable_named(not_text.clone(), name);
        assert_eq!(mimalloc_option_in(&PURGE_DELAY_VARIABLES, lookup), None);
    }

    #[test]
    fn large_pages_are_the_allocator_s_only_when_mimalloc_runs_and_they_are_asked() {
        for mimalloc in [InstalledAllocator::Mimalloc3, InstalledAllocator::Mimalloc2] {
            assert_eq!(
                large_pages_of(mimalloc, Some(1)),
                HugePageAdvice::ServedByAllocator
            );
            for not_asked in [None, Some(0)] {
                let advice = large_pages_of(mimalloc, not_asked);
                assert!(
                    matches!(advice, HugePageAdvice::Unavailable { reason } if reason.contains("MIMALLOC_ALLOW_LARGE_OS_PAGES")),
                    "{advice:?}"
                );
                assert_eq!(advice.code(), Some(crate::codes::HUGE_PAGES_UNAVAILABLE));
            }
        }
        let system = large_pages_of(InstalledAllocator::System, Some(1));
        assert!(
            matches!(system, HugePageAdvice::Unavailable { .. }),
            "{system:?}"
        );
        let here = allocator_info(InstalledAllocator::System).large_pages;
        assert_eq!(here.is_some(), cfg!(target_os = "windows"), "{here:?}");
    }

    #[test]
    fn each_choice_resolves_on_this_target() {
        // Written apart from the rule, by `cfg`: what `install_engine_allocator!` compiles.
        let wasm = cfg!(target_family = "wasm");
        let phone = cfg!(any(target_os = "ios", target_os = "android"));
        let mimalloc = if MIMALLOC_V2_BUILT {
            InstalledAllocator::Mimalloc2
        } else {
            InstalledAllocator::Mimalloc3
        };
        assert_eq!(
            AllocatorChoice::System.resolve_for_this_target(),
            Some(InstalledAllocator::System)
        );
        assert_eq!(
            AllocatorChoice::Mimalloc.resolve_for_this_target(),
            (!wasm).then_some(mimalloc)
        );
        assert_eq!(
            AllocatorChoice::MimallocV2.resolve_for_this_target(),
            (!wasm && MIMALLOC_V2_BUILT).then_some(InstalledAllocator::Mimalloc2)
        );
        assert_eq!(
            AllocatorChoice::Auto.resolve_for_this_target(),
            Some(if phone || wasm {
                InstalledAllocator::System
            } else {
                mimalloc
            })
        );
    }

    #[test]
    fn the_choice_for_a_target_follows_its_rule() {
        for (os, wasm, auto) in [
            ("ios", false, AllocatorChoice::System),
            ("android", false, AllocatorChoice::System),
            ("unknown", true, AllocatorChoice::System),
            ("macos", false, AllocatorChoice::Mimalloc),
            ("windows", false, AllocatorChoice::Mimalloc),
            ("linux", false, AllocatorChoice::Mimalloc),
        ] {
            assert_eq!(
                AllocatorChoice::Auto.for_target(os, wasm),
                Some(auto),
                "{os}"
            );
            assert_eq!(
                AllocatorChoice::System.for_target(os, wasm),
                Some(AllocatorChoice::System)
            );
            for forced in [AllocatorChoice::Mimalloc, AllocatorChoice::MimallocV2] {
                // Mimalloc has no build in WebAssembly: refused before a build says so.
                let expected = (!wasm).then_some(forced);
                assert_eq!(forced.for_target(os, wasm), expected, "{os}");
            }
        }
    }

    /// The systems a `cfg(any(...))` that opens just after `opening` in `source` names by
    /// `target_os`, and whether it names the WebAssembly family.
    fn systems_of_cfg(source: &str, opening: &str) -> (Vec<String>, bool) {
        let after = source.split_once(opening).map_or("", |(_, after)| after);
        let condition = after
            .split_once("))")
            .map_or("", |(condition, _)| condition);
        let systems = condition
            .split("target_os = \"")
            .skip(1)
            .filter_map(|rest| rest.split_once('"').map(|(os, _)| os.to_owned()))
            .collect();
        (systems, condition.contains("target_family = \"wasm\""))
    }

    /// `text` without its white space.
    fn without_blanks(text: &str) -> String {
        text.chars().filter(|c| !c.is_whitespace()).collect()
    }

    /// The condition written just above the first `item` of `text`: what sits between the
    /// last `opening` before the item and the `closing` that ends right at the item. Empty
    /// when the condition is not wrapped so.
    fn condition_above<'a>(text: &'a str, item: &str, opening: &str, closing: &str) -> &'a str {
        let before = text.split_once(item).map_or("", |(before, _)| before);
        before
            .rfind(opening)
            .and_then(|start| before[start + opening.len()..].strip_suffix(closing))
            .unwrap_or("")
    }

    #[test]
    fn the_readings_condition_is_written_once() {
        // The condition of the readings is written three times: the two tables of mimalloc in
        // the manifest, the first with `extended`, the second its negation outside
        // WebAssembly; and here once, where version 2 also takes them, for the readings, their
        // module and, negated, their absence. Version 2 keeps `extended` everywhere.
        let manifest = without_blanks(include_str!("../Cargo.toml"));
        let source = without_blanks(include_str!("allocator.rs"));
        let version_2 = r#",all(feature="mimalloc-v2",not(target_family="wasm"))"#;
        let places: [(&str, &str, &str, &str); 3] = [
            (
                &manifest,
                r#"]mimalloc={workspace=true,features=["extended"]}"#,
                "[target.'cfg(",
                ")'.dependencies",
            ),
            (
                &manifest,
                "]mimalloc={workspace=true}",
                r#"[target.'cfg(all(not(target_family="wasm"),not("#,
                ")))'.dependencies",
            ),
            (
                &source,
                "))reads{",
                "where_mimalloc_reads!{(any(",
                version_2,
            ),
        ];
        let written = condition_above(places[0].0, places[0].1, places[0].2, places[0].3);
        assert!(written.starts_with("any(target_arch="), "{written}");
        for (text, item, opening, closing) in places {
            assert_eq!(
                condition_above(text, item, opening, closing),
                written,
                "{item}"
            );
        }
        let option_start = format!("{MIMALLOC_V2_OPTION} = ");
        let option = include_str!("../Cargo.toml")
            .lines()
            .find(|line| line.starts_with(&option_start))
            .unwrap_or("");
        assert!(option.contains(r#""mimalloc/extended""#), "{option}");
    }

    #[test]
    fn readings_that_do_not_build_are_said_unavailable() {
        for mimalloc in [InstalledAllocator::Mimalloc3, InstalledAllocator::Mimalloc2] {
            let info = allocator_info_with(mimalloc, None, no_variable);
            assert_eq!(info.version, None, "{info:?}");
            assert_eq!(info.stats_json, None, "{info:?}");
            let unavailable = info.readings_unavailable.map(|said| said.code());
            assert_eq!(unavailable, Some(codes::ALLOCATOR_READINGS_UNAVAILABLE));
            assert!(codes::ALL.contains(&&codes::ALLOCATOR_READINGS_UNAVAILABLE));
            let read: MimallocReadings = || (30_302, Some(String::from("{}")));
            let info = allocator_info_with(mimalloc, Some(read), no_variable);
            assert_eq!(info.version, Some(30_302), "{info:?}");
            assert_eq!(info.stats_json.as_deref(), Some("{}"));
            assert_eq!(info.readings_unavailable, None);
        }
        // The system's allocator has neither reading: nothing is missing.
        let never: MimallocReadings = || panic!("the system's allocator is not mimalloc");
        for readings in [None, Some(never)] {
            let info = allocator_info_with(InstalledAllocator::System, readings, no_variable);
            assert_eq!(
                (info.version, info.stats_json, info.readings_unavailable),
                (None, None, None)
            );
        }
    }

    /// An environment where no variable is set.
    fn no_variable(_: &str) -> Option<OsString> {
        None
    }

    #[test]
    fn the_purge_delay_is_said_only_when_mimalloc_runs() {
        let set = environment(&[("MIMALLOC_PURGE_DELAY", "250")]);
        let lookup = |name: &str| variable_named(set.clone(), name);
        for mimalloc in [InstalledAllocator::Mimalloc3, InstalledAllocator::Mimalloc2] {
            let info = allocator_info_with(mimalloc, None, lookup);
            assert_eq!(info.purge_delay_ms, Some(250), "{info:?}");
        }
        // On the system's allocator the variable acts on nothing: it is not read.
        let never = |name: &str| -> Option<OsString> {
            panic!("{name} is read while the system's allocator runs")
        };
        let info = allocator_info_with(InstalledAllocator::System, None, never);
        assert_eq!(info.purge_delay_ms, None, "{info:?}");
    }

    #[test]
    fn the_option_of_mimalloc_v2_is_the_one_of_the_manifest() {
        let manifest = include_str!("../Cargo.toml");
        assert!(
            manifest.contains(&format!("\n{MIMALLOC_V2_OPTION} = ")),
            "{MIMALLOC_V2_OPTION}"
        );
    }

    #[test]
    fn the_rule_of_auto_is_written_once_in_meaning() {
        // The rule is written twice: the list a tool reads, and the `cfg` of the macro and
        // of its other branch. All name the same systems.
        let source = include_str!("allocator.rs");
        let listed: Vec<String> = SYSTEM_ALLOCATOR_SYSTEMS
            .iter()
            .copied()
            .map(String::from)
            .collect();
        for opening in [
            "(@choice Auto);\n        #[cfg(any(",
            "install_engine_allocator!(@system);\n        #[cfg(not(any(",
        ] {
            let (systems, wasm) = systems_of_cfg(source, opening);
            assert_eq!(systems, listed, "{opening}");
            assert!(wasm, "{opening}");
        }
        for os in &listed {
            assert_eq!(
                AllocatorChoice::Auto.for_target(os, false),
                Some(AllocatorChoice::System),
                "{os}"
            );
        }
    }

    #[test]
    fn the_info_of_mimalloc_names_its_version() {
        let info = allocator_info(InstalledAllocator::Mimalloc3);
        let major = info.version.unwrap_or(0) / MIMALLOC_VERSION_MAJOR_UNIT;
        if !MIMALLOC_READINGS_BUILT {
            assert_eq!(major, 0, "{info:?}");
            assert_eq!(info.readings_unavailable, Some(MimallocReadingsUnavailable));
        } else if MIMALLOC_V2_BUILT {
            assert_eq!(major, 2, "{info:?}");
            assert_eq!(info.stats_json, None);
            assert_eq!(info.readings_unavailable, None);
        } else {
            assert_eq!(major, 3, "{info:?}");
            assert_eq!(info.readings_unavailable, None);
            assert!(info.stats_json.is_some_and(|json| json.contains('{')));
        }
        assert_eq!(allocator_info(InstalledAllocator::System).version, None);
    }

    #[test]
    fn mimalloc_is_read_on_x86_64_and_on_macos_on_arm() {
        // A witness, not the rule: the engine is measured and checked on these targets
        // today, so a fault copied the same into the five writings of the condition shows here.
        if cfg!(any(
            target_arch = "x86_64",
            all(target_arch = "aarch64", target_os = "macos")
        )) {
            let info = allocator_info(MIMALLOC_BUILT);
            assert!(info.version.is_some(), "{info:?}");
            assert_eq!(info.readings_unavailable, None);
        }
    }
}
