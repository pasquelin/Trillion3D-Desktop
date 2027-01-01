//! The command, the topic and the settings of the going back (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md §9, `020-decoupage-en-lots.md` precision 75 points 6 and 7):
//! the set of the going back reaches a host by the one list of the sets of
//! the world, `world.rollback.status` answers through the registry the terminal, MCP and UTCP
//! all call (C-8), `world.rolled_back` says a going back, and each setting is read, shown and
//! has its effect (C-9).

use std::num::NonZeroU32;

use t3dd_base::test_support::Outcome;
use t3dd_base::{Nanos, TickIndex, TrackId};
use t3dd_command::test_support::{KeptAnswers, local_person, result_of};
use t3dd_command::{
    BoundaryBudget, BoundaryInput, BoundaryReads, CallRequest, CallTicket, NoDocuments, PlayLimits,
    Registry, SourceId, apply_surface_writes, boundary_read_count, play_boundary_reads,
};
use t3dd_ecs::rollback::commands::{ROLLED_BACK, RollbackStatusResult, WorldRollbackStatusCommand};
use t3dd_ecs::rollback::{EcsRollbackSettings, RollbackScope};
use t3dd_ecs::{Component, ReflectedValues, World};
use t3dd_settings::SettingValue;

use crate::support::{Speed, open_window, open_window_on, open_window_with, rewind_world, step};

/// A registry of the sets of commands a host inscribes: the core's, then the world's.
fn world_registry() -> Outcome<Registry> {
    let sets: Vec<&'static t3dd_command::CommandSet> = core::iter::once(&t3dd_command::CORE_SET)
        .chain(t3dd_ecs::commands::inscribed_sets())
        .collect();
    Ok(t3dd_command::test_support::test_registry(
        &sets,
        Vec::new(),
    )?)
}

/// The answer of `name` called with `args` on `world`, through the registry of the sets of the
/// world, as every door calls it — the terminal, MCP and UTCP —: the gate, the writes of node 1
/// on the world, then the reads of node 2 on the world.
pub fn call_by_the_registry(
    world: &mut World,
    name: &str,
    args: &str,
) -> Outcome<Box<t3dd_command::Envelope>> {
    let registry = world_registry()?;
    let rate = NonZeroU32::new(registry.host().steps_per_second).ok_or("a rate of steps")?;
    let limits = PlayLimits::with_rules(rate);
    let mut track = registry
        .open_track(TrackId::MAIN, &limits)
        .map_err(|error| format!("the main track opens: {error:?}"))?;
    world.insert_resource(BoundaryReads::new(&track))?;
    let mut source = local_person(true);
    let invocation = match registry.call(&mut source, CallRequest::json(name, args)) {
        CallTicket::Ready(envelope) => return Ok(envelope),
        CallTicket::Queued(invocation) => invocation,
    };
    let step_ns = 1_000_000_000 / u64::from(registry.host().steps_per_second.max(1));
    apply_surface_writes(
        &registry,
        BoundaryInput {
            world,
            steps: &mut NoDocuments,
            tick: TickIndex(0),
            opens_step: true,
            track: TrackId::MAIN,
            budget: BoundaryBudget::with_defaults(step_ns),
            play_limits: limits,
            commands: &mut track,
            hook: None,
            owner_state: None,
        },
    );
    let reads = boundary_read_count(world);
    play_boundary_reads(&registry, &*world, 0..reads, Nanos(u64::MAX));
    KeptAnswers::default()
        .take(&registry, invocation)
        .ok_or_else(|| format!("{name} gave no answer").into())
}

/// The answer of `world.rollback.status` on `world`, through the registry.
fn status_by_the_registry(world: &mut World) -> Outcome<RollbackStatusResult> {
    let name = WorldRollbackStatusCommand::NAME;
    let envelope = call_by_the_registry(world, name, "{}")?;
    Ok(result_of(name, &envelope)?)
}

#[test]
fn rollback_status_answers_through_the_registry() -> Outcome {
    let mut world = rewind_world()?;
    open_window(&mut world, 12, RollbackScope::Marked)?;
    let entity = world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(1))]))?;
    for tick in 1..4_u64 {
        step(&mut world, tick, |world| world.insert_now(entity, Speed(2)))?;
    }
    world.rollback_to(TickIndex(1))?;
    let answer = status_by_the_registry(&mut world)?;
    let status = world.rollback_status();
    assert_eq!(answer.window, 12);
    assert_eq!(answer.scope, "marked");
    assert_eq!(answer.floor, status.floor.0);
    assert_eq!(answer.floor_reason, status.floor_reason.name());
    assert_eq!(answer.newest, 1);
    assert_eq!(answer.restores, 1);
    assert_eq!(answer.last_depth, 2);
    Ok(())
}

#[test]
fn the_set_of_the_going_back_reaches_a_host() -> Outcome {
    // The one list a host inscribes holds the set of the going back, under the option.
    assert!(
        t3dd_ecs::commands::inscribed_sets()
            .any(|set| core::ptr::eq(set, &t3dd_ecs::rollback::commands::SET))
    );
    let registry = world_registry()?;
    assert!(registry.topic(ROLLED_BACK.name).is_some());
    t3dd_command::test_support::assert_names_pinned(
        &t3dd_ecs::rollback::commands::SET,
        &["world.rollback.status"],
    );
    Ok(())
}

#[test]
fn a_going_back_is_said() -> Outcome {
    let registry = world_registry()?;
    let topic = registry.topic(ROLLED_BACK.name).ok_or("the topic")?;
    registry
        .subscribe(SourceId::live(9), &[topic])
        .ok_or("a subscription")?;
    let mut sorter = registry.event_sorter().ok_or("the sorter")?;
    let mut world = rewind_world()?;
    open_window(&mut world, 8, RollbackScope::All)?;
    let entity = world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(1))]))?;
    for tick in 1..4_u64 {
        step(&mut world, tick, |world| world.insert_now(entity, Speed(2)))?;
    }
    // Nothing to say before a going back; once, after it.
    assert!(!world.tell_rolled_back(&registry, TrackId::MAIN, TickIndex(3)));
    let report = world.rollback_to(TickIndex(1))?;
    assert!(world.tell_rolled_back(&registry, TrackId::MAIN, TickIndex(1)));
    assert!(!world.tell_rolled_back(&registry, TrackId::MAIN, TickIndex(1)));
    registry.sort_events(&mut sorter);
    let read = registry.read_events(&[topic], 0, 8);
    let words = read.events.first().ok_or("an event")?.payload;
    assert_eq!(words.get(..3), Some(&[3, 1, report.changes()][..]));
    Ok(())
}

#[test]
fn rollback_settings_shown_in_editor() -> Outcome {
    // The set is in the one list the facade and the editor read.
    assert!(
        t3dd_ecs::settings::inscribed_sets()
            .any(|set| core::ptr::eq(set, EcsRollbackSettings::DECL))
    );
    // The settings of this lot, under their names.
    let names: Vec<&str> = EcsRollbackSettings::DECL
        .settings
        .iter()
        .map(|setting| setting.name)
        .collect();
    assert_eq!(
        names,
        [
            EcsRollbackSettings::WINDOW_TICKS_NAME,
            EcsRollbackSettings::MAX_BYTES_NAME,
            EcsRollbackSettings::MEMORY_FRACTION_NAME,
            EcsRollbackSettings::DERIVED_FLOOR_BYTES_NAME,
            EcsRollbackSettings::DERIVED_CAP_BYTES_NAME,
            EcsRollbackSettings::BLOCK_COPY_MARGIN_NAME,
        ]
    );
    // Each is read, and has its effect: the window opened by `window_ticks`, the part of the
    // bound of the memory by `max_bytes`.
    let mut world = rewind_world()?;
    open_window(&mut world, 5, RollbackScope::All)?;
    assert_eq!(world.rollback_window(), 5);
    assert_eq!(world.rollback_status().window, 5);
    assert_eq!(
        world.rollback_status().share_bytes,
        world.rollback_rules()?.max_bytes
    );
    let mut small = rewind_world()?;
    open_window_with(
        &mut small,
        &[
            (
                EcsRollbackSettings::WINDOW_TICKS_NAME,
                SettingValue::Unsigned(16),
            ),
            (
                EcsRollbackSettings::MAX_BYTES_NAME,
                SettingValue::Unsigned(t3dd_ecs::rollback::ROLLBACK_BYTES_LEAST),
            ),
        ],
        RollbackScope::All,
    )?;
    assert_eq!(
        small.rollback_status().share_bytes,
        t3dd_ecs::rollback::ROLLBACK_BYTES_LEAST
    );
    Ok(())
}

/// Fixed (structure): the memory allowed to the process the machine of the test says, 16 GiB.
const ALLOWED_BYTES: u64 = 16 << 30;

/// The bound of the memory `max_bytes` derives, for a world whose set `ecs.rollback` holds
/// `values` besides a window, on a machine that allows `ALLOWED_BYTES`.
fn derived_max_bytes(values: &[(&'static str, SettingValue)]) -> Outcome<u64> {
    let mut written = vec![(
        EcsRollbackSettings::WINDOW_TICKS_NAME,
        SettingValue::Unsigned(4),
    )];
    written.extend_from_slice(values);
    let mut world = rewind_world()?;
    let facts = t3dd_settings::FactSet::new().with(
        t3dd_settings::fact_names::MEMORY_ALLOWED_BYTES,
        t3dd_settings::FactValue::Unsigned(ALLOWED_BYTES),
    );
    open_window_on(&mut world, &written, facts, RollbackScope::All)?;
    Ok(world.rollback_rules()?.max_bytes)
}

#[test]
fn the_rule_of_the_bound_reads_its_three_settings() -> Outcome {
    let least = t3dd_ecs::rollback::ROLLBACK_BYTES_LEAST;
    let most = t3dd_ecs::rollback::ROLLBACK_BYTES_MOST;
    // A floor and a cap that meet: the bound is theirs, whatever the share.
    let pinned = least.saturating_mul(3);
    assert_eq!(
        derived_max_bytes(&[
            (
                EcsRollbackSettings::DERIVED_FLOOR_BYTES_NAME,
                SettingValue::Unsigned(pinned),
            ),
            (
                EcsRollbackSettings::DERIVED_CAP_BYTES_NAME,
                SettingValue::Unsigned(pinned),
            ),
        ])?,
        pinned
    );
    // Between the widest floor and cap, the share moves the bound: a greater share, a greater
    // bound.
    let open = |fraction: f64| {
        [
            (
                EcsRollbackSettings::MEMORY_FRACTION_NAME,
                SettingValue::Float(fraction),
            ),
            (
                EcsRollbackSettings::DERIVED_FLOOR_BYTES_NAME,
                SettingValue::Unsigned(least),
            ),
            (
                EcsRollbackSettings::DERIVED_CAP_BYTES_NAME,
                SettingValue::Unsigned(most),
            ),
        ]
    };
    // A share of 1/16: the bound is a sixteenth of the memory allowed.
    let share = 0.0625;
    assert_eq!(derived_max_bytes(&open(share))?, ALLOWED_BYTES / 16);
    let small = derived_max_bytes(&open(0.000_015_258_789_062_5))?;
    assert!(small < derived_max_bytes(&open(share))?);
    Ok(())
}
