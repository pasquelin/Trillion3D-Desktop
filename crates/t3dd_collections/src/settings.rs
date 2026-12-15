//! The values of the name settings, as plain values.
//!
//! The settings themselves (`name.*`) are declared by the facade, which owns the settings
//! of the crates of layer 0: their names, bounds, scopes and the moment each takes effect.
//! This crate gives what the declaration needs, written once: the default of the setting
//! whose value does not depend on the machine (a constant `Setting default (<key>):`), the
//! rule of the one that does (`crate::rules`), the bounds of each (constants `Setting bound
//! (<key>):`, `NAME_MAX_BYTES_*` here, `rules::INTERN_SHARDS_*`), and the plain values the
//! facade hands back. The values arrive checked by the registry: none is brought back within
//! its bounds here.

use crate::rules;

/// Setting default (name.max_bytes): a name is an identifier, never a path; 255 bytes is the
/// longest file name component the three desktop systems accept, so that a name can always
/// become a file name.
pub const DEFAULT_NAME_MAX_BYTES: u32 = 255;

/// Setting bound (name.max_bytes): a name of one byte.
pub const NAME_MAX_BYTES_LOWEST: u32 = 1;

/// Setting bound (name.max_bytes): the longest path most systems accept, far past any
/// identifier.
pub const NAME_MAX_BYTES_HIGHEST: u32 = 4096;

/// The values of the name settings that this crate reads, as the facade hands them over.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NameSettingsValues {
    /// `name.max_bytes`: the longest name, in bytes.
    pub max_bytes: u32,
    /// `name.intern_shards`: the shards of the interning table.
    pub intern_shards: u32,
}

impl NameSettingsValues {
    /// Every default: the fixed one, and the rule on the processing units the process may
    /// use (the fact `cpu.available_total`).
    pub fn with_rules(available_processing_units: u32) -> Self {
        Self {
            max_bytes: DEFAULT_NAME_MAX_BYTES,
            intern_shards: rules::intern_shards_rule(available_processing_units),
        }
    }
}

/// The names of the settings this crate names, which the facade declares (this crate lies
/// below the settings): its refusals and those of the crates above it that do not see the
/// facade cite them. The facade checks at compile time that each of its declarations holds
/// the same name, so that a reader here or above takes this constant, never a copy.
pub mod names {
    /// `name.max_bytes`.
    pub const NAME_MAX_BYTES: &str = "name.max_bytes";
}
