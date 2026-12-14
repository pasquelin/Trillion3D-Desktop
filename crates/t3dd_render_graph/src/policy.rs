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
    /// One arena per image in flight of the device for each output, taken by the region of the
    /// upload ring of the image: its transients are its own, so that an image never waits at its
    /// entry for the image before.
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

impl MeasuredPolicy {
    /// The cuts a form takes under `setting`: forced to a value, or by the table (`None`).
    pub(crate) fn cuts_under(&self, setting: Option<CutsMode>) -> CutsMode {
        setting.unwrap_or(self.cuts.0)
    }

    /// The scope of the arena under `setting`: forced to a value, or by the table (`None`).
    pub(crate) fn arena_under(&self, setting: Option<ArenaScope>) -> ArenaScope {
        setting.unwrap_or(self.arena.0)
    }
}
