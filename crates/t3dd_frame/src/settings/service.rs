//! The settings the service point and the step read, declared by the lots frame-L3 and
//! frame-L3b, their readers (`docs/design/frame.md` §9, amendment 12 point 66, amendment 13
//! point 75): the weight of the quota of the families and the budget of each family, read by
//! node 1 when their copies change; the caps of the swap of the game code, read by the node of
//! the hook at each swap. None asks to compile again nor to restart.

use t3dd_reflect::Reflect;
use t3dd_settings::{KeyedSetting, Settings};

use crate::family::{FAMILY_BUDGET_DEFAULT_PERMILLE, FAMILY_BUDGET_LEAST, FAMILY_BUDGET_MOST};

/// The settings `frame.family.*` common to every family.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.family_settings", version = 1, default)]
#[settings(domain = "frame.family", group = none)]
pub struct FrameFamilySettings {
    /// The weight of a new measure in the mean duration of a unit of work of a family, from
    /// which the quota of each step is computed.
    #[reflect(range(0.00390625..=1.0), unit = "none")]
    #[setting(default = 0.125, machine = none,
              origin = "to_measure: bench/pnj-…, which says whether the quota follows a load that changes without swinging; the weight of a new measure in the mean duration per unit, as task.cost_learning_weight; what comes out is recorded, so a replay does not depend on the machine",
              sources = "project", writer = author,
              takes_effect = next_boundary)]
    pub quota_weight: f64,
}

/// The budget of each family of systems, `frame.family.<family>.budget_permille`: one key per
/// family, each with the default its module declares with the family, given at the freeze by
/// the host (`frame_families`).
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.family_budgets", version = 1, default)]
#[settings(domain = "frame.family", group = none)]
pub struct FrameFamilyBudgets {
    /// The time a family may spend at each step, in thousandths of the nominal step: what
    /// does not fit waits for the next step.
    #[reflect(range(FAMILY_BUDGET_LEAST..=FAMILY_BUDGET_MOST), unit = "count(thousandths)")]
    #[setting(default = FAMILY_BUDGET_DEFAULT_PERMILLE, machine = none,
              origin = "reasoning: a cost of computing per step is said as a part of the step; each module gives its family its own default, measured by its bench",
              scope = track, sources = "project, platform, session", writer = author,
              keys = "frame_families", name = "frame.family.*.budget_permille",
              takes_effect = next_boundary)]
    pub budget_permille: KeyedSetting<u32>,
}

/// The settings `frame.reload.*`: the caps of a swap of the game code between two steps.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.reload_settings", version = 1, default)]
#[settings(domain = "frame.reload", group = none)]
pub struct FrameReloadSettings {
    /// The cap of the whole pause of a swap of the game code, its photo included, in nominal
    /// steps of the track: past it, the steps start again late and the swap is said to have
    /// overrun.
    #[reflect(range(1..=10_000), unit = "ticks")]
    #[setting(default = 30, machine = none,
              origin = "to_measure: prep-recharge-code; 30 steps are 250 ms at 120 steps a second, under what an author takes for a hang; in steps, it follows the rate",
              sources = "user, session", writer = author,
              takes_effect = next_boundary)]
    pub max_pause_steps: u32,

    /// The cap of the photo of reload taken by a swap, in thousandths of the nominal step: a
    /// whole step at most, so that it stays in one lot of service.
    #[reflect(range(1..=100_000), unit = "count(thousandths)")]
    #[setting(default = 1000, machine = none,
              origin = "to_measure: prep-etat-recharge (10^3, 10^5, 10^6 entities); a whole step at most, so that the photo stays in one lot of service",
              sources = "user, session", writer = author,
              takes_effect = next_boundary)]
    pub snapshot_max_permille: u32,
}
