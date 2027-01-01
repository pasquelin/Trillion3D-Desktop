//! The settings of the going back (`ecs.rollback.*`, docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md §9, `020-decoupage-en-lots.md` precision 75 point
//! 6): declared once here, with their reader, and inscribed by the one list a host reads
//! (`settings::inscribed_sets`), under the option `rollback`.
//!
//! - `ecs.rollback.window_ticks`: the steps a world that predicts keeps to go back in, per
//!   track; `auto`, none written, is 0 for a world that does not predict, and the window a
//!   predicting track writes for itself when it turns predicting (`frame.resim.enable`,
//!   ⌈`command.play.max_lead_ms` × `frame.sim.rate_hz` ÷ 1 000⌉ steps).
//! - `ecs.rollback.max_bytes`: the bytes the photos of every world that predicts hold, for the
//!   whole process, shared in equal parts (`World::set_rollback_share`); its rule is a share of
//!   the memory allowed to the process between a floor and a cap, each a setting
//!   (`memory_fraction`, `derived_floor_bytes`, `derived_cap_bytes`), the rule of
//!   `ecs.log.max_bytes` written once (`log_max_bytes_rule`).
//! - `ecs.rollback.block_copy_margin`: the bias between the two forms of the photo (`forms`).

use t3dd_reflect::Reflect;
use t3dd_settings::fact_names::MEMORY_ALLOWED_BYTES;
use t3dd_settings::{CombinationError, FactView, SettingSetValue, SettingValue, Settings};

use crate::entity::world::World;
use crate::registry::error::EcsError;
use crate::registry::rules::log_max_bytes_rule;

/// Setting bound (ecs.rollback.window_ticks): the most steps a window keeps: the greatest rule
/// `auto` (2 000 ms at 1 000 steps per second) gives 2 000, under it.
pub const WINDOW_TICKS_MOST: u32 = 4_096;

/// Setting bound (ecs.rollback.max_bytes): the least bytes the photos of the process hold.
pub const ROLLBACK_BYTES_LEAST: u64 = 1_048_576;

/// Setting bound (ecs.rollback.max_bytes): the most bytes the photos of the process hold.
pub const ROLLBACK_BYTES_MOST: u64 = 4_294_967_296;

/// `ecs.rollback.max_bytes`: a share of the memory allowed to the process, between a floor and a
/// cap, each a setting: the rule of `ecs.log.max_bytes`, written once.
fn rollback_max_bytes(view: &FactView<'_>) -> SettingValue {
    let fraction = view
        .setting_float(EcsRollbackSettings::MEMORY_FRACTION_NAME)
        .unwrap_or(EcsRollbackSettings::MEMORY_FRACTION_DEFAULT);
    SettingValue::Unsigned(log_max_bytes_rule(
        view.unsigned(MEMORY_ALLOWED_BYTES).unwrap_or(0),
        fraction,
        view.setting_unsigned(EcsRollbackSettings::DERIVED_FLOOR_BYTES_NAME)
            .unwrap_or(EcsRollbackSettings::DERIVED_FLOOR_BYTES_DEFAULT),
        view.setting_unsigned(EcsRollbackSettings::DERIVED_CAP_BYTES_NAME)
            .unwrap_or(EcsRollbackSettings::DERIVED_CAP_BYTES_DEFAULT),
    ))
}

/// The cap of the rule of the bound of the photos stays at or above its floor (REG-6).
fn rollback_settings_valid(set: &dyn SettingSetValue) -> Result<(), CombinationError> {
    CombinationError::unless_at_most(
        set,
        (
            EcsRollbackSettings::DERIVED_FLOOR_BYTES.field,
            EcsRollbackSettings::DERIVED_CAP_BYTES.field,
        ),
        CombinationError {
            settings: &[
                EcsRollbackSettings::DERIVED_CAP_BYTES_NAME,
                EcsRollbackSettings::DERIVED_FLOOR_BYTES_NAME,
            ],
            reason: "the cap of the rule of the bound of the photos stays at or above its floor",
        },
    )
}

/// The settings of the domain `ecs.rollback`: the window of a world that predicts and the bound
/// of the memory of the photos. The set is also what a world reads, from its published copy
/// when it reads one, from the defaults of the declaration otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ecs.rollback_settings", version = 1, default)]
#[settings(domain = "ecs.rollback", group = none, check = rollback_settings_valid)]
pub struct EcsRollbackSettings {
    /// The steps a world that predicts keeps to go back in; `auto`, none written, is 0 for a
    /// world that does not predict (the world of authority, solo or server, and the mirror
    /// track), which captures nothing; a track that turns predicting writes for itself
    /// ⌈`command.play.max_lead_ms` × `frame.sim.rate_hz` ÷ 1 000⌉ (30 steps at 120 steps per
    /// second for 250 ms), one setting giving the lead allowed to an action and the depth of the
    /// going back.
    #[reflect(range(0..=WINDOW_TICKS_MOST), unit = "count(steps)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: cover the longest round trip corrected (24 steps at 200 ms); derived from command.play.max_lead_ms and frame.sim.rate_hz by the track that turns predicting",
              scope = track, sources = "project, session", writer = author,
              takes_effect = reload(resource("rollback_ring"), reason = "the shadow columns and the segments are reserved for the window when the world turns predicting"))]
    pub window_ticks: Option<u32>,

    /// The bytes the photos of every world that predicts hold, for the whole process, shared in
    /// equal parts between them (`World::set_rollback_share`): `memory_fraction` of the memory
    /// allowed to the process, between `derived_floor_bytes` and `derived_cap_bytes` (64 MiB for
    /// 16 GiB allowed). A world whose part falls gives its oldest segments back at its next
    /// photo, and its floor rises; past its part, likewise.
    #[reflect(range(ROLLBACK_BYTES_LEAST..=ROLLBACK_BYTES_MOST), unit = "bytes")]
    #[setting(default = derived(rollback_max_bytes,
                                reads = [MEMORY_ALLOWED_BYTES, EcsRollbackSettings::MEMORY_FRACTION_NAME, EcsRollbackSettings::DERIVED_FLOOR_BYTES_NAME, EcsRollbackSettings::DERIVED_CAP_BYTES_NAME]),
              origin = "fact: memory.allowed_bytes; to_measure: bench/ecs-instantane",
              sources = "project, session", writer = author)]
    pub max_bytes: u64,

    /// The share of the memory allowed to the process the rule of `ecs.rollback.max_bytes`
    /// gives the photos: 1/256, eight times the estimated cost for 64 steps of 2 000
    /// entities changed at each step on a machine of 16 GiB.
    #[reflect(range(0.0000152587890625..=0.0625), unit = "ratio")]
    #[setting(default = 0.00390625, machine = none,
              origin = "reasoning: docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md §9, eight times the estimate of the cost of a step at 120 Hz for 64 steps of 2 000 entities",
              sources = "project", writer = author)]
    pub memory_fraction: f64,

    /// The least bound the rule of `ecs.rollback.max_bytes` gives.
    #[reflect(range(ROLLBACK_BYTES_LEAST..=ROLLBACK_BYTES_MOST), unit = "bytes")]
    #[setting(default = ROLLBACK_BYTES_LEAST, machine = none,
              origin = "reasoning: a small machine still keeps a few steps of photos",
              sources = "project", writer = author)]
    pub derived_floor_bytes: u64,

    /// The greatest bound the rule of `ecs.rollback.max_bytes` gives; refused under the floor.
    #[reflect(range(ROLLBACK_BYTES_LEAST..=ROLLBACK_BYTES_MOST), unit = "bytes")]
    #[setting(default = 1_073_741_824, machine = none,
              origin = "reasoning: docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md §9, a large machine does not give the photos more than 1 GiB",
              sources = "project", writer = author)]
    pub derived_cap_bytes: u64,

    /// How much dearer the photo of a whole block may be before the photo of a step keeps its
    /// rows one by one: a block is kept whole when the share of its rows changed × the cost of a
    /// row alone passes this margin × the cost of a row of a whole block, both timed at start on
    /// this machine. 1 takes the form expected the cheaper; under it, blocks sooner; over it,
    /// later. Never what a going back gives.
    #[reflect(range(0.25..=4.0), unit = "ratio")]
    #[setting(default = 1.0, machine = none,
              origin = "reasoning: docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md §9, the cheaper form expected, without a bias; checked by bench/ecs-instantane",
              sources = "project, session", writer = author)]
    pub block_copy_margin: f64,
}

impl EcsRollbackSettings {
    /// The rules of `copy`, a published copy of the set `ecs.rollback`; the defaults of the
    /// declaration without one: the one decoding of the copy, for every reader.
    pub(crate) fn of_copy(copy: Option<&dyn SettingSetValue>) -> Self {
        copy.and_then(|copy| t3dd_reflect::value_as::<EcsRollbackSettings>(copy))
            .copied()
            .unwrap_or_default()
    }
}

impl World {
    /// The settings of the going back this world reads: its published copy of the set
    /// `ecs.rollback`, the defaults of the declaration without one.
    pub fn rollback_rules(&self) -> Result<EcsRollbackSettings, EcsError> {
        let mut rules = EcsRollbackSettings::of_copy(None);
        self.with_settings(EcsRollbackSettings::DECL, &mut |copy, _| {
            rules = EcsRollbackSettings::of_copy(Some(copy));
        })?;
        Ok(rules)
    }
}
