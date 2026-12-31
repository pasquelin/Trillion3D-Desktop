//! The settings the service point and the step read, and their readers
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/009-surface-de-commande.md` §9): the weight of the quota of the families and the budget of each
//! family, read by node 1 when their copies change; the caps of the swap of the game code, read
//! by the node of the hook at each swap; the budget of a lot of service, read by node S1 of the
//! main track's lot. None asks to compile again nor to restart.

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
              origin = "to_measure: bench/pnj-… (non-player characters) and bench/physique-… (physics) measure the default each module gives its family; a cost of computing per step is said as a part of the step; a key whose module gave none takes a tenth of the step, so that ten such families fill one step at most",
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

/// Setting bound (frame.service.budget_fraction): the budget of a lot of service is at most
/// the whole nominal step.
pub const SERVICE_BUDGET_FRACTION_LEAST: u32 = 1;

/// Setting bound (frame.service.budget_fraction): the budget of a lot of service is at least a
/// sixty-fourth of the nominal step.
pub const SERVICE_BUDGET_FRACTION_MOST: u32 = 64;

/// The settings `frame.service.*`: the budget of a lot of service, and the waits after a lot of
/// service that failed.
#[derive(Clone, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "frame.service_settings", version = 1, default)]
#[settings(domain = "frame.service", group = none)]
pub struct FrameServiceSettings {
    /// The budget of a lot of service: the nominal step of its track divided by this. The global
    /// commands of its node S2 stop at the end of the budget: what is not begun by then waits
    /// for the next lot, in its order (the first always begins). What the lot takes up to the
    /// end of its node S2 is measured against it, and a lot past it is counted.
    #[reflect(range(SERVICE_BUDGET_FRACTION_LEAST..=SERVICE_BUDGET_FRACTION_MOST), unit = "none")]
    #[setting(default = 4, machine = none,
              origin = "to_measure: bench/frame-pipeline (frame.service.deferred_ticks); a lot of a quarter of the nominal step leaves three quarters to the step it delays: a track never takes more than a step of delay from one service, but the first, which installs the whole launch, and its catching up absorbs it at the next lot",
              scope = track, sources = "project", writer = author,
              takes_effect = next_boundary)]
    pub budget_fraction: u32,
    /// The wait before the next lot of service of a track whose lot of service failed, in
    /// milliseconds, doubled at each failure in a row up to `fail_retry_max_ms`; served again,
    /// the count starts over. 0: the rule of a lot the scheduler refused, the shorter of the
    /// nominal step of the track and of the period of an image; for a track with neither,
    /// `fail_retry_max_ms` from the first failure.
    #[reflect(range(0..=SERVICE_FAIL_RETRY_MOST_MS), unit = "ms")]
    #[setting(default = 0, machine = none,
              origin = "reasoning: a lot that failed is tried again by the rule of a lot refused, a step or an image later, never at each cycle; the doubling bounds the cost of a lot that fails every time",
              scope = track, sources = "project", writer = author,
              takes_effect = next_boundary)]
    pub fail_retry_ms: u32,
    /// The longest wait before the next lot of service of a track whose lots of service fail
    /// in a row, in milliseconds: the track is tried again at least this often, never given up.
    #[reflect(range(1..=SERVICE_FAIL_RETRY_MOST_MS), unit = "ms")]
    #[setting(default = 1000, machine = none,
              origin = "reasoning: a second at most between two tries keeps a track that failed coming back soon after its fault is gone, at a cost of one lot a second while it lasts",
              scope = track, sources = "project", writer = author,
              takes_effect = next_boundary)]
    pub fail_retry_max_ms: u32,
}

/// Setting bound (frame.service.fail_retry_max_ms): a minute at most between two tries of a lot
/// of service that failed, the most of `frame.service.fail_retry_ms` too.
pub const SERVICE_FAIL_RETRY_MOST_MS: u32 = 60_000;
