//! The table of policy of a device (§3.11, §3.12): what depends on the card — the cuts precise or
//! coarse, the scope of the arena of the transients — decided by a measure of that card, never
//! presumed (DEC-148). A card never measured takes the safe default, and its status says
//! « unmeasured ». The measures themselves are the lot `graphe-politiques`; the fusion is the lot
//! `graphe-tuiles`; the asynchronous compute, `graphe-politiques`.

use crate::compile::CutsMode;

/// How a line of the table was decided.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PolicyChoice {
    /// By a measure on this card: the gain of the choice taken, in thousandths (negative: the
    /// other choice lost by that much).
    Measured {
        /// The gain, in thousandths.
        gain_permille: i32,
    },
    /// Forced by `render_graph.policy.set`.
    Forced,
    /// Never measured: the safe default.
    Unmeasured,
}

impl PolicyChoice {
    /// Its name, for the commands.
    pub const fn as_str(self) -> &'static str {
        match self {
            Self::Measured { .. } => "measured",
            Self::Forced => "forced",
            Self::Unmeasured => "unmeasured",
        }
    }
}

/// The scope of the arena of the transients (`render_graph.arena.scope`, §3.10).
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ArenaScope {
    /// One arena per device, shared by every output and every image in flight.
    Device,
    /// One arena per image in flight: no wait at the entry of an image on the one before.
    Image,
}

/// The table of policy of one device: each line its value and how it was decided.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct MeasuredPolicy {
    /// The cuts.
    pub cuts: (CutsMode, PolicyChoice),
    /// The scope of the arena.
    pub arena: (ArenaScope, PolicyChoice),
}

impl Default for MeasuredPolicy {
    /// A card never measured: precise cuts (the case two discrete cards and the example of Khronos
    /// give winning), one arena per device (the memory first).
    fn default() -> Self {
        Self {
            cuts: (CutsMode::Precise, PolicyChoice::Unmeasured),
            arena: (ArenaScope::Device, PolicyChoice::Unmeasured),
        }
    }
}

/// A choice of a setting of mode: by the table, or forced to a value.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub(crate) enum ByPolicy<T> {
    /// The table of the device decides.
    Auto,
    /// This value, whatever the table says.
    Forced(T),
}

impl MeasuredPolicy {
    /// The cuts a form takes under `setting`.
    pub(crate) fn cuts_under(&self, setting: ByPolicy<CutsMode>) -> CutsMode {
        match setting {
            ByPolicy::Auto => self.cuts.0,
            ByPolicy::Forced(mode) => mode,
        }
    }

    /// The scope of the arena under `setting`.
    pub(crate) fn arena_under(&self, setting: ByPolicy<ArenaScope>) -> ArenaScope {
        match setting {
            ByPolicy::Auto => self.arena.0,
            ByPolicy::Forced(scope) => scope,
        }
    }
}
