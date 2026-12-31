//! Foundation types: handles, ids, time, errors, module names and hosts, the units every
//! crate counts in, the one reading of a numeric build setting, the one reading of the
//! text of a caught panic, the one writing of a set of flags (`define_flags!`) and of the
//! table of a closed choice (`define_choice_table!`), the placement of the frame workers
//! (`Placement`), a choice the reflection and the settings name, the one taking of a lock of
//! the standard library through poison (`sync`), the one answer of whether a path still names
//! a lock file held open (`still_names`), the one way a program says a line on its standard streams
//! (`say!`, `say_error!`), and the one answer of whether a lock refused says that
//! the disk keeps none (`keeps_no_lock`, by the system's errors of `NO_LOCK_ERRORS`; what a write
//! does there: the rule "Disque sans verrou" of
//! `docs/specs/P1-coeur-du-moteur/007-commandes-et-pilotage/004-commandes-la-declaration-d-une-commande.md`).
//!
//! Work package P1. Design: `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/004-core-t3dd-base-handles-identifiants-t.md` (§3.3, §3.12, §3.13, §3.16, §4;
//! `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` and `007-commandes-et-pilotage/010-commandes-api-publique.md`, §15).
//!
//! No dependency of the engine, and a single third-party one, `quanta`, the source of the
//! stopwatch of one thread (`ThreadStopwatch`, durations only, never leaving its thread)
//! and, in the browser only, of the monotonic clock; elsewhere `MonotonicClock`, the clock
//! of every instant compared across threads, reads `std::time::Instant`. Every crate of the
//! engine depends on this one, so it stays the shortest to rebuild. Nothing here draws
//! randomness or starts a thread, and nothing allocates but an error message built off
//! the frame and a line said to the person. The text forms are stable from one version to the
//! next, written into the caller's buffer and read back strictly: each value has one text.
//! Encoded arguments copy their values, texts included, and hold no reference: they turn into
//! words and back without `unsafe`.

mod anchor;
mod args;
mod build_setting;
mod choice_table;
mod disk_root;
mod error;
pub mod exit_status;
mod extension;
mod field_path;
mod flags;
mod fnv;
#[cfg(not(target_family = "wasm"))]
mod folder;
mod handle;
mod id;
mod integer;
mod json_file;
mod label;
// A lock file held open: how it is opened, and whether its path still names it, written once.
// Absent from the web: a page has no file, and its storage goes through the storage backend. Under
// the analysis for the web, which judges the host side too when a crate of macros depends on this
// one, that side states that it expects the files of the system refused there.
#[cfg(not(target_family = "wasm"))]
#[cfg_attr(
    all(
        t3dd_web_analysis,
        not(all(target_arch = "wasm32", target_os = "unknown"))
    ),
    expect(
        clippy::disallowed_types,
        reason = "the lock files of the host side: never compiled for the browser"
    )
)]
mod lock_file;
mod message;
pub mod mix;
mod module;
pub mod noise;
mod panic_text;
mod placement;
mod rate;
// What a program says on its standard streams, never a panic nor a wait during an image.
mod said;
// The locks of the standard library taken through poison, written once (`007-commandes-et-pilotage/010-commandes-api-publique.md`).
pub mod sync;
// The aids the tests share: the bound of a wait with the option alone, the others behind the debug
// assertions too (`docs/regles/07-conventions-rust.md`).
#[cfg(any(test, feature = "test-support"))]
pub mod test_support;
mod text;
mod time;
mod timecode;
mod units;
mod wall;

pub use anchor::{RateAnchor, SimInstant, first_tick_from, tick_at, tick_start};
pub use args::{
    ArgKind, ArgValue, ArgValues, ArgWriter, ArgsView, ENCODED_ARGS_SLOTS, ENCODED_ARGS_WORDS,
    EncodeArg, EncodedArgs, MESSAGE_ARGS_SLOTS, MessageArgs, NameLookup, NoNames, write_formatted,
};
pub use build_setting::{
    BUILD_VALUE_LEAST, BUILD_VALUE_MOST, BUILD_VARIABLE_PREFIX, BuildSetting, BuildSettingFault,
    BuildSettingMessage, BuildSettingRefusal,
};
pub use choice_table::CHOICE_RANKS;
pub use disk_root::{DiskForm, disk_root, in_disk_form};
pub use error::{BaseError, CodeList, ErrorCode, HasErrorCode, codes, is_valid_error_code};
pub use extension::{
    EXTENSION_API_RANGE_TEXT_BYTES, EXTENSION_API_VERSION_TEXT_BYTES, ExtensionApiRange,
    ExtensionApiVersion, ExtensionTrust,
};
pub use field_path::{FIELD_PATH_BYTES, FieldPath, FieldPathFull, FieldPathSteps};
pub use fnv::Fnv;
#[cfg(not(target_family = "wasm"))]
pub use folder::same_folder;
pub use handle::{RAW_HANDLE_TEXT_BYTES, RawHandle};
pub use id::{
    ASSET_ID_TEXT_BYTES, AssetId, DisplayKey, IdSource, PlayerId, SESSION_SEED_TEXT_BYTES,
    STABLE_ID_TEXT_BYTES, SessionCounter, SessionSeed, StableId,
};
pub use integer::{
    exact_u8_of_u32, exact_u8_of_usize, exact_u16_of_usize, exact_u32_of_u64, exact_u32_of_usize,
    exact_usize_of_u64, greatest_common_divisor_u32, greatest_common_divisor_u64, high_half,
    low_half, pair_of_word, saturated_u8, saturated_u8_of, saturated_u8_of_u16,
    saturated_u8_of_u32, saturated_u16, saturated_u16_of_u32, saturated_u16_of_u128, saturated_u32,
    saturated_u32_of, saturated_u32_of_u128, saturated_u64, word_of_halves, word_of_pair,
};
pub use json_file::{JSON_EXTENSION, JSON_EXTENSION_NAME};
pub use label::{
    COLOR_SPACE_TEXT_BYTES, Chromaticity, ColorSpace, ColorSpaceData, DOTTED_NAME_MIN_SEGMENTS,
    MODULE_NAME_RULE, NAME_KEY_MAX_BYTES, NAME_MAX_BYTES, NameKey, PhotometricUnit, TransferCurve,
    is_dotted_name, is_name_segment, name_distance, same_text,
};
#[cfg(windows)]
pub use lock_file::LOCK_FILE_SHARING;
#[cfg(not(target_family = "wasm"))]
pub use lock_file::{
    NO_LOCK_ERRORS, keeps_no_lock, let_go_lock_file, lock_want_may_pass, share_lock_file,
    still_names,
};
pub use message::{
    BuiltDetail, BuiltMessage, CODE_SEPARATOR, EngineError, ErrorMessage, MessageTemplate,
    write_code_head,
};
pub use module::{
    FINGERPRINT_PART_BYTES, HostKind, HostProfile, HostSet, InitialState, KnownModule,
    LoadFingerprint, ModuleName, NO_MODULES, ShippedOutput,
};
pub use panic_text::panic_text;
pub use placement::Placement;
pub use rate::{AtomicRate, RATE_TEXT_BYTES, Rate, RationalTime, Rounding};
pub use said::{HeldStream, StreamWriter, hold_errors, hold_output, say, say_error, settle_lines};
pub use text::{
    DECIMAL_64_BYTES, DECIMAL_BASE, HEX_DIGITS_PER_BYTE, StackText, hex_digit_value, put_text,
    read_signed_decimal, read_unsigned_decimal, write_hex, write_signed_decimal,
    write_unsigned_decimal,
};
pub use time::{
    FrameIndex, MonotonicClock, NanoDuration, Nanos, ThreadStopwatch, TickIndex, TrackId,
};
pub use timecode::{TIMECODE_TEXT_BYTES, Timecode, TimecodeFormat};
pub use units::{
    GIB, KIB, KIB_U32, MIB, MS_PER_SECOND, NS_PER_MS, NS_PER_SECOND, NS_PER_US, PERMILLE,
    PERMILLE_U32, US_PER_MS, US_PER_SECOND, nanoseconds_from_seconds, processing_units_seen,
    seconds_from_nanoseconds,
};
pub use wall::{
    DATE_TEXT_BYTES, TimeScale, UTC_TIME_TEXT_BYTES, UtcClock, UtcTime, WallClock, WallSource,
    WallTime,
};
