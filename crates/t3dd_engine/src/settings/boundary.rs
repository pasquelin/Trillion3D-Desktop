//! The reader of the boundary: the budget of the commands of a boundary and the bounds of node 1,
//! read from the two sets that declare them (`command.*` and `command.play.*`), the rules `auto` of
//! `command.play.max_per_tick` and `command.play.pending_capacity` those of `t3dd_command`, played
//! on the rate of the track. The facade hands it to the conductor; node 1 reads the sets through it
//! when they change, never at a step where nothing changed.

use t3dd_base::Rate;
use t3dd_command::{BoundaryBudget, LatePolicy, PlayLimits, PlayValues};
use t3dd_settings::{SettingSetDecl, SettingSetValue, SettingType};

use crate::settings::command::{CommandPlaySettings, CommandSettings};

/// What node 1 reads: two declarations of sets and the function that reads them. `Copy`: the
/// template of a step holds it.
#[derive(Clone, Copy)]
pub struct BoundarySettingsReader {
    /// The set of the budget of a boundary (`command.*`).
    pub budget: &'static SettingSetDecl,
    /// The set of the bounds of node 1 (`command.play.*`).
    pub play: &'static SettingSetDecl,
    /// Reads the two sets, at the rate of the track.
    pub read: fn(&dyn SettingSetValue, &dyn SettingSetValue, Rate) -> (BoundaryBudget, PlayLimits),
}

/// The reader of the boundary of the facade.
pub const BOUNDARY_READER: BoundarySettingsReader = BoundarySettingsReader {
    budget: CommandSettings::DECL,
    play: CommandPlaySettings::DECL,
    read: read_boundary,
};

/// A whole number of the set `set`, field `field`, in 32 bits; `None` where it is empty.
fn whole(set: &dyn SettingSetValue, field: t3dd_settings::FieldIndex) -> Option<u32> {
    set.read(field)
        .as_unsigned()
        .and_then(|value| u32::try_from(value).ok())
}

/// The budget and the bounds of node 1 the sets give, at `rate`: the values read, and the
/// rules `auto` of `t3dd_command` (`PlayLimits::from_values`) for those left empty.
pub fn read_boundary(
    budget: &dyn SettingSetValue,
    play: &dyn SettingSetValue,
    rate: Rate,
) -> (BoundaryBudget, PlayLimits) {
    let defaults = CommandSettings::default();
    let boundary = BoundaryBudget {
        budget_permille: whole(budget, CommandSettings::BOUNDARY_BUDGET_PERMILLE.field)
            .unwrap_or(defaults.boundary_budget_permille),
        busy_retry_permille: whole(budget, CommandSettings::BUSY_RETRY_PERMILLE.field)
            .unwrap_or(defaults.busy_retry_permille),
        undo_wait_permille: whole(budget, CommandSettings::UNDO_WAIT_PERMILLE.field)
            .unwrap_or(defaults.undo_wait_permille),
        // The duration of one step: the instant the second step starts at.
        step_ns: u64::try_from(rate.instant_ns(1)).unwrap_or(u64::MAX),
    };
    let declared = CommandPlaySettings::default();
    let late_policy =
        match LatePolicy::from_value(&play.read(CommandPlaySettings::LATE_POLICY.field)) {
            Ok(policy) => policy,
            Err(_) => {
                t3dd_journal::journal!(
                    warn,
                    crate::CHANNEL,
                    t3dd_base::joined_text!(
                        CommandPlaySettings::LATE_POLICY_NAME,
                        " is not a choice of its own: the main track keeps its declared default"
                    )
                );
                declared.late_policy
            }
        };
    let values = PlayValues {
        max_per_second: whole(play, CommandPlaySettings::MAX_PER_SECOND.field)
            .unwrap_or(declared.max_per_second),
        max_per_tick: whole(play, CommandPlaySettings::MAX_PER_TICK.field),
        max_lead_ms: whole(play, CommandPlaySettings::MAX_LEAD_MS.field)
            .unwrap_or(declared.max_lead_ms),
        late_policy,
        max_players: whole(play, CommandPlaySettings::MAX_PLAYERS.field)
            .unwrap_or(declared.max_players),
        pending_capacity: whole(play, CommandPlaySettings::PENDING_CAPACITY.field),
        seq_sources_per_player: whole(play, CommandPlaySettings::SEQ_SOURCES_PER_PLAYER.field)
            .unwrap_or(declared.seq_sources_per_player),
        held_per_player: whole(play, CommandPlaySettings::HELD_PER_PLAYER.field)
            .unwrap_or(declared.held_per_player),
        pair_queue_capacity: whole(play, CommandPlaySettings::PAIR_QUEUE_CAPACITY.field),
        log_capacity: whole(play, CommandPlaySettings::LOG_CAPACITY.field),
    };
    (boundary, PlayLimits::from_values(values, rate))
}
