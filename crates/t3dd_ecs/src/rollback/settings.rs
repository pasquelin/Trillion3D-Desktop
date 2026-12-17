//! The settings of the going back (`ecs.rollback.*`, docs/design/ecs.md §9, amendment 75 point
//! 6): declared once here, with their reader, and inscribed by the one list a host reads
//! (`settings::inscribed_sets`), under the option `rollback`.
//!
//! - `ecs.rollback.window_ticks`: the steps a world that predicts keeps to go back in, per
//!   track; `auto`, none written, is 0 for a world that does not predict, and the window a
//!   predicting track writes for itself when it turns predicting (`frame.resim.enable`,
//!   ⌈`command.play.max_lead_ms` × `frame.sim.rate_hz` ÷ 1 000⌉ steps).
//! - `ecs.rollback.max_bytes`: the bytes the photos of every world that predicts hold, for the
//!   whole process, shared in equal parts (`World::set_rollback_share`).

use t3dd_reflect::Reflect;
use t3dd_settings::fact_names::MEMORY_ALLOWED_BYTES;
use t3dd_settings::{FactView, SettingSetValue, SettingValue, Settings};

use crate::entity::world::World;
use crate::registry::error::EcsError;

/// Setting bound (ecs.rollback.window_ticks): the most steps a window keeps: the greatest rule
/// `auto` (2 000 ms at 1 000 steps per second) gives 2 000, under it.
pub const WINDOW_TICKS_MOST: u32 = 4_096;

/// Setting bound (ecs.rollback.max_bytes): the least bytes the photos of the process hold.
pub const ROLLBACK_BYTES_LEAST: u64 = 1_048_576;

/// Setting bound (ecs.rollback.max_bytes): the most bytes the photos of the process hold.
pub const ROLLBACK_BYTES_MOST: u64 = 4_294_967_296;

/// Fixed (rule of ecs.rollback.max_bytes, docs/design/ecs.md §9): the part of the memory
/// allowed to the process the photos take, 1/256: 64 MiB for 16 GiB allowed, eight times the
/// estimate of the study for 64 steps of 2 000 entities.
const MEMORY_SHARE_DIVISOR: u64 = 256;

/// Fixed (rule of ecs.rollback.max_bytes, docs/design/ecs.md §9): the least the rule gives,
/// 1 MiB, the bound of the setting.
const DERIVED_FLOOR_BYTES: u64 = ROLLBACK_BYTES_LEAST;

/// Fixed (rule of ecs.rollback.max_bytes, docs/design/ecs.md §9): the most the rule gives,
/// 1 GiB.
const DERIVED_CAP_BYTES: u64 = 1_073_741_824;

/// The rule of `ecs.rollback.max_bytes` on the memory allowed to the process: 1/256 of it,
/// between 1 MiB and 1 GiB.
pub(crate) fn rollback_max_bytes_rule(allowed: u64) -> u64 {
    (allowed / MEMORY_SHARE_DIVISOR).clamp(DERIVED_FLOOR_BYTES, DERIVED_CAP_BYTES)
}

/// `ecs.rollback.max_bytes`: the rule on the fact it reads.
fn rollback_max_bytes(view: &FactView<'_>) -> SettingValue {
    SettingValue::Unsigned(rollback_max_bytes_rule(
        view.unsigned(MEMORY_ALLOWED_BYTES).unwrap_or(0),
    ))
}

/// The settings of the domain `ecs.rollback`: the window of a world that predicts and the bound
/// of the memory of the photos. The set is also what a world reads, from its published copy
/// when it reads one, from the defaults of the declaration otherwise.
#[derive(Clone, Copy, Debug, PartialEq, Settings, Reflect)]
#[reflect(name = "ecs.rollback_settings", version = 1, default)]
#[settings(domain = "ecs.rollback", group = none)]
pub struct EcsRollbackSettings {
    /// The steps a world that predicts keeps to go back in; `auto`, none written, is 0 for a
    /// world that does not predict (the world of authority, solo or server, and the mirror
    /// track), which captures nothing; a track that turns predicting writes for itself
    /// ⌈`command.play.max_lead_ms` × `frame.sim.rate_hz` ÷ 1 000⌉ (30 steps at 120 steps per
    /// second for 250 ms), one setting giving the lead allowed to an action and the depth of the
    /// going back.
    #[reflect(range(0..=WINDOW_TICKS_MOST), unit = "count(steps)")]
    #[setting(default = None, machine = none,
              origin = "reasoning: cover the longest round trip corrected, after docs/references/etude-multijoueur.md (« Coût d'une mauvaise prédiction »: 24 steps at 200 ms); derived from command.play.max_lead_ms and frame.sim.rate_hz by the track that turns predicting",
              scope = track, sources = "project, session", writer = author,
              takes_effect = reload(resource("rollback_ring"), reason = "the shadow columns and the segments are reserved for the window when the world turns predicting"))]
    pub window_ticks: Option<u32>,

    /// The bytes the photos of every world that predicts hold, for the whole process, shared in
    /// equal parts between them (`World::set_rollback_share`): 1/256 of the memory allowed to
    /// the process, between 1 MiB and 1 GiB. A world whose part falls gives its oldest segments
    /// back at its next photo, and its floor rises; past its part, likewise.
    #[reflect(range(ROLLBACK_BYTES_LEAST..=ROLLBACK_BYTES_MOST), unit = "bytes")]
    #[setting(default = derived(rollback_max_bytes, reads = [MEMORY_ALLOWED_BYTES]),
              origin = "to_measure: bench/ecs-instantane",
              sources = "project, session", writer = author)]
    pub max_bytes: u64,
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
