//! The reader of the boundary (docs/design/core.md amendment 25 point 14, frame.md amendment
//! 12 point 59): the budget of the commands of a boundary and the bounds of node 1, read from
//! the two sets that declare them (`command.*` and `command.play.*`), the rules `auto` of
//! `command.play.max_per_tick` and `command.play.pending_capacity` played on the rate of the
//! track. The facade hands it to the conductor; node 1 reads the sets through it when they
//! change, never at a step where nothing changed.

use t3dd_base::{MS_PER_SECOND, NS_PER_SECOND, Rate};
use t3dd_command::settings::bounds::PLAY_PENDING_CAPACITY_MOST;
use t3dd_command::{BoundaryBudget, PlayLimits};
use t3dd_settings::{SettingSetDecl, SettingSetValue, SettingType};

use crate::settings::command::{CommandPlaySettings, CommandSettings, LateChoice};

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

/// The duration of one step at `rate`, in nanoseconds.
fn step_ns(rate: Rate) -> u64 {
    let ns = (u128::from(NS_PER_SECOND) * u128::from(rate.den()))
        .checked_div(u128::from(rate.num()))
        .unwrap_or(u128::MAX);
    u64::try_from(ns).unwrap_or(u64::MAX)
}

/// The budget and the bounds of node 1 the sets give, at `rate`: `command.play.max_per_tick`
/// empty is ⌈`max_per_second` ÷ the rate⌉, at least one; `command.play.pending_capacity`
/// empty is that times the players times the steps of the lead, at least one step, at most
/// its upper bound.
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
        step_ns: step_ns(rate),
    };
    let declared = CommandPlaySettings::default();
    let per_second =
        whole(play, CommandPlaySettings::MAX_PER_SECOND.field).unwrap_or(declared.max_per_second);
    let (num, den) = (u64::from(rate.num()), u64::from(rate.den()));
    let max_per_tick = whole(play, CommandPlaySettings::MAX_PER_TICK.field).unwrap_or_else(|| {
        let ticks = ceiling_div(u64::from(per_second) * den, num);
        max_tick_or_one(u32::try_from(ticks).unwrap_or(u32::MAX))
    });
    let max_lead_ms =
        whole(play, CommandPlaySettings::MAX_LEAD_MS.field).unwrap_or(declared.max_lead_ms);
    let max_players =
        whole(play, CommandPlaySettings::MAX_PLAYERS.field).unwrap_or(declared.max_players);
    let pending_capacity =
        whole(play, CommandPlaySettings::PENDING_CAPACITY.field).unwrap_or_else(|| {
            let lead_steps = ceiling_div(u64::from(max_lead_ms) * num, den * MS_PER_SECOND)
                .max(LEAD_STEPS_LEAST);
            let pending =
                u64::from(max_tick_or_one(max_per_tick)) * u64::from(max_players) * lead_steps;
            u32::try_from(pending.min(u64::from(PLAY_PENDING_CAPACITY_MOST)))
                .unwrap_or(PLAY_PENDING_CAPACITY_MOST)
        });
    let late_policy = match LateChoice::from_value(
        &play.read(CommandPlaySettings::LATE_POLICY.field),
    ) {
        Ok(choice) => choice.policy(),
        Err(_) => {
            t3dd_journal::journal!(
                warn,
                "engine",
                "command.play.late_policy is not a choice of its own: the main track keeps its declared default"
            );
            declared.late_policy.policy()
        }
    };
    let seq_sources_per_player = whole(play, CommandPlaySettings::SEQ_SOURCES_PER_PLAYER.field)
        .unwrap_or(declared.seq_sources_per_player);
    (
        boundary,
        PlayLimits {
            max_per_tick,
            max_lead_ms,
            late_policy,
            max_players,
            pending_capacity,
            seq_sources_per_player,
        },
    )
}

/// Fixed (structure): a lead holds at least the step it falls in.
const LEAD_STEPS_LEAST: u64 = 1;

/// `dividend` divided by `divisor`, rounded up; the most a count holds when the divisor is
/// none (a rate of no step, which its type refuses).
fn ceiling_div(dividend: u64, divisor: u64) -> u64 {
    dividend.checked_div(divisor).map_or(u64::MAX, |whole| {
        whole.saturating_add(u64::from(whole.saturating_mul(divisor) < dividend))
    })
}

/// A count of actions per step, never zero: its lower bound is one.
fn max_tick_or_one(ticks: u32) -> u32 {
    ticks.max(t3dd_command::settings::bounds::PLAY_MAX_PER_TICK_LEAST)
}
