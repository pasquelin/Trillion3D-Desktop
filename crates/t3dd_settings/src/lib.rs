//! The registry of settings: every tunable value is declared once, with its default, its
//! bounds, its sources and its scope; read in a system as a plain field; changed by one writer
//! at a time, applied at the next step of each world.
//!
//! Work package P1. Design: `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/165-reglages-architecture.md` (§3, §4; lot L1 of §14).
//!
//! - **The declaration** (`SettingSetDecl`, `SettingDecl`): static data, written by the
//!   derivation `Settings` or by hand; the default is written once, in the `Default` of the
//!   set, or as a rule on the facts of the machine (`DefaultRule::Derived`, DEC-105).
//! - **Seven sources** in a fixed order (default, all projects, project, platform, scene, user,
//!   session), one rule for the profiles chosen in each, the limits of the device on top, the
//!   values imposed on a world that does not decide (DEC-136); the provenance of each value.
//! - **The facts** of the machine (`FactSet`), never written by an author; the derived
//!   defaults follow them when they change; the synthetic machines prove it.
//! - **The admitted types** (`SettingType`): scalars, rates, color spaces, name keys, texts,
//!   the small vectors of the maths, optional values, lists (`SettingList`, held in the form
//!   a version moves) and settings per key (`KeyedSetting`, one setting per key of a set
//!   known at the freeze).
//! - **One writer**: the settings task (`SettingsRegistry::apply_batch`) applies a batch of
//!   writes, clears, swapped sources, facts and reloads, and gives back a version: one buffer
//!   per world, output or user profile, applied at step 1c through `SettingsPublisher`,
//!   without resolution, lookup or allocation.
//! - Nothing happens when nothing changes; no lock, no shared count; no `unsafe`.

extern crate self as t3dd_settings;

mod address;
pub mod codes;
pub mod commands;
mod containers;
mod decl;
#[cfg(doctest)]
mod derive_refusals;
mod fact;
pub mod file;
mod index;
mod own;
mod registry;
mod source;
mod synthetic;
// The aids the tests of other crates share, behind two barriers: the option `test-support`,
// which only a `[dev-dependencies]` asks, and the debug assertions, which no shipped build has.
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub mod test_support;
mod value;

pub use address::{Address, AddressInvalid, TrackName, UserProfileId};
pub use commands::SETTING_SETS;
pub use commands::edit::{PLATFORMS_FOLDER, PROFILES_FOLDER, PROJECT_FILE, SETTINGS_FOLDER};
pub use containers::{KeyedSetting, SettingList, key_template_parts};
pub use decl::{
    BoundTexts, CombinationError, DefaultContext, DefaultOrigin, DefaultRule, Deprecation,
    FactLimit, FieldBits, FieldIndex, GroupName, MachineRule, OnlyIn, ReloadTarget, Scope, Selects,
    SetCheck, SetOutweighs, SettingDecl, SettingRef, SettingSetDecl, SettingSetValue, SettingTexts,
    Source, SourceSet, TakesEffect, Writer,
};
pub use fact::{
    CpuLevel, DEVICE_CLASSES, FactMembers, FactSet, FactValue, FactView, KNOWN_FACTS, KnownFact,
    Means, PRESSURE_LEVELS, THERMAL_STATES, fact_names, fact_providers, known_fact, name_matches,
};
pub use file::{AUTHOR_EXTENSION, AUTHOR_EXTENSION_NAME};
pub use index::{DeclIndex, DeclaredKey, KeyDefault, Lookup, SettingKey, Suggestions};
pub use own::{ProfileLimitPolicy, RegistrySettings};
pub use registry::device::{DeviceLimit, LimitOrigin, LimitSide};
pub use registry::kind::{ScalarKind, SettingKind, Shape};
pub use registry::publish::{
    PublishTarget, PublishedCopies, SettingsPublisher, SettingsVersion, TrackDelta,
};
pub use registry::types::{
    Candidate, Cause, ClearOutcome, ClearRequest, ClearWhat, FactsOutcome, Note, Outweighing,
    Position, Provenance, ProvenanceRow, ReadRequest, Refusal, Reloaded, ReplyOutcome,
    SettingChanged, SettingTarget, SettingsBatch, SettingsEntry, SettingsReply, SwapOutcome,
    VersionOut, WriteOutcome, WriteRequest, WriteStatus,
};
pub use registry::{
    CommandLineSetting, CompiledShape, FactLimitFault, FreezeReport, ImposedValues, KeySetFault,
    ProfileCompiler, SettingsBuilder, SettingsError, SettingsRegistry, value_before_freeze,
};
pub use source::{
    ConditionTest, EntryValue, FileCondition, FileEntry, FileError, FileLayer, FileLimit,
    FileOrigin, FilePosition, InlineWriting, KeptEntry, ParsedSettingsFile, PreparedSource,
    ProfileDef, SourceEntry, SourceSnapshot, ValueOrigin, prepare_source,
};
#[cfg(feature = "author-files")]
pub use synthetic::{SyntheticMachine, synthetic_machines};
// The table of a closed choice `#[derive(SettingChoice)]` has written when asked for it: the one
// writing of a table, whichever crate the derivation runs in.
pub use t3dd_base::{TickIndex, TrackId, define_choice_table};
pub use t3dd_settings_macros::{SettingChoice, Settings};
pub use value::{KindMismatch, PackedKey, SettingType, SettingValue, choice_value};

/// Fixed (format): the channel of the journal of the settings, which its crate writes and the
/// facade lists with its owner: another name than `commands::SETTING_MODULE`, a channel of the
/// journal, that happens to be the same word; one may change without the other.
pub const CHANNEL: &str = "setting";
