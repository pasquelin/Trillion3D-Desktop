//! The settings of the registry itself, `setting.*`, those its own code reads
//! (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/171-reglages-surface-de-commande.md` §9, table « Réglages »). Declared by the derivation, as any
//! crate declares its settings (`001-socle-du-moteur-et-reglages/197-reglages-decision-019-je-veux-pas-de-valeurs-en-dur.md`, point 17): defaults and bounds are written once,
//! in the attributes. The registry resolves them like any other set and reads their values
//! from its own resolution.

use t3dd_reflect::Reflect;

use crate::index::{DeclIndex, Lookup, SettingKey};
use crate::source::EntryValue;
use crate::{SettingChoice, SettingValue, Settings};

/// Setting bound (setting.max_list_items): the most items a list of settings may hold. A
/// reading that may come before the cap is resolved, or may raise it itself, reads at it; the
/// registry then judges each list at the cap resolved.
pub(crate) const LIST_ITEMS_MOST: u32 = 1_048_576;

/// Whether `entry`, the value of an entry, holds a list past `cap` items, or a list of lists
/// one of which is: the one judgment of a list read at the most the cap admits.
pub(crate) fn entry_past_cap(entry: &EntryValue, cap: u32) -> bool {
    fn past(value: &SettingValue, cap: u32) -> bool {
        match value {
            SettingValue::List(items) => {
                u32::try_from(items.len()).map_or(true, |len| len > cap)
                    || items.iter().any(|item| past(item, cap))
            }
            _ => false,
        }
    }
    matches!(entry, EntryValue::Value(value) if past(value, cap))
}

/// What happens to a value of a profile beyond a limit of the device.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, SettingChoice, Reflect)]
#[reflect(name = "setting.profile_limit_policy", version = 1, default)]
pub enum ProfileLimitPolicy {
    /// Brought to the limit, with the warning `setting.clamped`.
    #[default]
    Clamp,
    /// Not applied: the next position gives the value.
    Refuse,
}

/// The settings the registry reads.
#[derive(Clone, PartialEq, Debug, Settings, Reflect)]
#[reflect(name = "setting.registry_settings", version = 1, default)]
#[settings(domain = "setting", group = none)]
pub struct RegistrySettings {
    /// Whether this build reads and edits the author's TOML files. Off in a shipped game,
    /// which reads only its prepared table and the player's file.
    #[setting(default = true, machine = none,
              origin = "measure: reading the author's TOML files against reading the prepared \
                        table (bench/resultats/P1/prep-reglages-formats.json)",
              writer = author,
              takes_effect = build(value = cfg!(feature = "author-files"),
                                   reason = "the reader of the files of the author is compiled \
                                             in or left out"))]
    pub author_files: bool,

    /// The longest text a setting holds; a longer text is data, not a setting.
    #[reflect(range(16..=1_048_576), unit = "bytes")]
    #[setting(default = crate::commands::forms::PATH_BYTES as u32, machine = none,
              origin = "standard: PATH_MAX of Linux, 4096 bytes: the longest path of the systems \
                        aimed at",
              sources = "project", writer = author, admin)]
    pub max_text_bytes: u32,

    /// The longest list a setting holds; a longer list is data, not a setting.
    #[reflect(range(1..=LIST_ITEMS_MOST), unit = "count(items)")]
    #[setting(default = 1_024, machine = none,
              origin = "reasoning: past a thousand items a list is data, not a setting",
              sources = "project", writer = author, admin)]
    pub max_list_items: u32,

    /// The most memory a reader of values keeps from one value to the next, to read the next
    /// one without asking the system for memory. Past it, the largest pieces are given back as
    /// soon as the value is read. At 0, nothing is kept.
    #[reflect(range(0..=1_073_741_824), unit = "bytes")]
    #[setting(default = 1_048_576, machine = none,
              origin = "reasoning: holds the longest list setting.max_list_items admits by \
                        default, 1024 items, at 1024 bytes each; a larger value is rare, and \
                        reading it costs far more than asking for its memory again",
              sources = "project", writer = author)]
    pub reader_kept_bytes: u32,

    /// The longest chain of parents of a profile.
    #[reflect(range(1..=64), unit = "count(profiles)")]
    #[setting(default = 8, machine = none,
              origin = "reasoning: past eight parents an author no longer reads a chain",
              sources = "project", writer = author,
              takes_effect = reload(resource("settings_files"),
                                    reason = "read when the files of settings are loaded"))]
    pub max_profile_depth: u32,

    /// What happens to a profile value beyond a device limit: brought to the limit with a
    /// warning, or refused.
    #[setting(default = ProfileLimitPolicy::Clamp, machine = none,
              origin = "reasoning: a profile written for a big machine stays usable on a small \
                        one, and says so",
              sources = "project, session", writer = author,
              takes_effect = reload(resource("settings_files"),
                                    reason = "read when the files of settings are loaded"))]
    pub profile_limit_policy: ProfileLimitPolicy,

    /// How many names close to an unknown name an answer proposes, at most.
    #[reflect(range(0..=crate::index::SUGGESTIONS_MAX), unit = "count(names)")]
    #[setting(default = 3, machine = none,
              origin = "reasoning: enough for a typo and a rename, read at a glance",
              sources = "user, session", writer = player)]
    pub suggestions: u32,

    /// How many edits of one letter still make a name a typo of another.
    #[reflect(range(0..=8), unit = "count(edits)")]
    #[setting(default = 2, machine = none,
              origin = "reasoning: one forgotten letter and one swap of two neighbours",
              sources = "user, session", writer = player)]
    pub suggestion_max_distance: u32,

    /// How long a fact that gives back resources (more cores, more memory) must hold before it
    /// applies; a fact that takes resources away applies at once.
    #[reflect(range(0..=60_000), unit = "ms")]
    #[setting(default = 2_000, machine = none, origin = "to_measure: prep-ordonnanceur, part E",
              sources = "project, session", writer = author)]
    pub fact_settle_ms: u32,

    /// How many changed fields the buffer of one world holds without growing.
    #[reflect(range(64..=1_048_576), unit = "count(fields)")]
    #[setting(default = 4_096, machine = none,
              origin = "to_measure: bench/reglages, scenario profile",
              sources = "project", writer = author,
              takes_effect = reload(host, reason = "the buffers of the versions are made at the \
                                                    start"))]
    pub delta_capacity: u32,

    /// Past this time, the journal names the slow steps of building the settings registry. A
    /// warning threshold, not a budget.
    #[reflect(range(1..=60_000), unit = "ms")]
    #[setting(default = 100, machine = none,
              origin = "reasoning: what a person perceives as immediate",
              sources = "project, session", writer = author,
              takes_effect = reload(host, reason = "read when the registry freezes"))]
    pub freeze_warn_ms: u32,

    /// Whether `setting.changed` carries the former and the new value of a scalar.
    #[setting(default = true, machine = none,
              origin = "reasoning: a client that follows the changes need not read each value \
                        again",
              sources = "session", writer = author)]
    pub event_values: bool,
}

impl RegistrySettings {
    /// What a launch reads its files and its command line with, before the freeze resolves
    /// the settings of the registry: the defaults, the cap of every list at the most it admits,
    /// so that a project that raises it keeps its long lists. The registry judges each list at
    /// the cap resolved.
    pub fn reading_at_launch() -> Self {
        Self {
            max_list_items: LIST_ITEMS_MOST,
            ..Self::default()
        }
    }

    /// The key of `setting.max_list_items` in `index`: the one way its entry is found in a file
    /// of the project, by the registry when the file arrives and by a check of the file.
    pub(crate) fn list_cap_key(index: &DeclIndex) -> Option<SettingKey> {
        match index.lookup(Self::MAX_LIST_ITEMS.decl()?.name) {
            Lookup::Found { key, .. } => Some(key),
            _ => None,
        }
    }

    /// The cap of every list a file of the project brings, from `admitted`, its entry of
    /// `setting.max_list_items` once admitted: its number, or the default when it has none.
    /// The one writing of it, for a reload of the project and for a check of its file; never
    /// the cap in force, which may come from the entry the file just took away.
    pub(crate) fn list_cap_brought(admitted: Option<&EntryValue>) -> u32 {
        let fallback = Self::default().max_list_items;
        match admitted {
            Some(EntryValue::Value(SettingValue::Unsigned(cap))) => {
                u32::try_from(*cap).unwrap_or(fallback)
            }
            _ => fallback,
        }
    }
}
