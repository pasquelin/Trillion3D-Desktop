//! The global commands at node S2 of the main track (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/004-point-de-service-et-publication.md` §3.8): a global
//! command the boundary of the main track accepted runs at node S2 of the lot of service that
//! follows, on what the lot lends, and is written to the global ring at the step whose boundary
//! accepted it, never the next one.

use std::sync::Arc;

use t3dd_base::{PlayerId, TrackId};
use t3dd_command::{
    CallRecordEntry, CallRequest, CallSource, InvocationId, PlayerTable, Registry, Status,
};
use t3dd_ecs::World;
use t3dd_frame::conductor::FrameSettings;
use t3dd_frame::service::{ServiceTemplate, SettingsFanout};
use t3dd_frame::step::{StepSystem, StepTemplate};

use super::boundary::{AWAKE, tally_of, tally_world};
use super::service::serve_settings;
use super::tally::calls::AddGlobalDigitCommand;
use super::tally::{TALLY_READER, tally_commands_on};
use super::trial::{add_track_in, play, service_graph};
use crate::l2_common::settings::TrialTrack;
use crate::l2_common::{Rig, within};

/// A conductor whose main track, the first, holds a tally, plays the commands of the tally at
/// its boundary and carries the settings service: the rig, the registry of the commands, the
/// track.
fn global_rig() -> (Rig, Arc<Registry>, TrackId) {
    served_tally_rig(tally_world(), None)
}

/// A conductor whose main track, the first, of the world `world`, plays the commands of the
/// tally at its boundary and carries a settings service of the settings of the tests, in which
/// it is born `main`, with the fan-out `fanout`: the rig, the registry of the commands, the
/// track.
pub(crate) fn served_tally_rig(
    world: World,
    fanout: Option<Box<dyn SettingsFanout>>,
) -> (Rig, Arc<Registry>, TrackId) {
    let rig = Rig::new(2, &FrameSettings::default());
    // The registry on the clock of the scheduler, as the facade builds it.
    let registry = Arc::new(tally_commands_on(Some(rig.scheduler.clock())));
    served_rig_of(rig, registry, world, fanout)
}

/// The rig of `served_tally_rig`, on `rig`, its commands those of `registry`.
fn served_rig_of(
    mut rig: Rig,
    registry: Arc<Registry>,
    world: World,
    fanout: Option<Box<dyn SettingsFanout>>,
) -> (Rig, Arc<Registry>, TrackId) {
    let template = StepTemplate::ordinary().with_commands(Arc::clone(&registry), TALLY_READER);
    let service = ServiceTemplate::main(Arc::clone(&registry));
    let service = service_graph(&rig, service);
    let (main, _) = add_track_in(
        &mut rig,
        "l3b.global",
        template,
        &[StepSystem::core(&AWAKE)],
        false,
        service,
        world,
    );
    if let Err(error) = rig.conductor.open_boundary(main) {
        panic!("the boundary opens: {error}");
    }
    let sets = [("trial", TrialTrack::DECL)];
    serve_settings(
        &mut rig,
        &registry,
        &[(main, "main")],
        &sets,
        |_| {},
        fanout,
    );
    (rig, registry, main)
}

/// The source of calls of the tests of the boundary.
pub(crate) fn calls_source() -> CallSource {
    CallSource::interface(9)
}

/// Calls `tally.global.add` with `digit` from `source`: queued for the boundary of the main
/// track.
fn add_global(registry: &Registry, source: &mut CallSource, digit: u32) -> InvocationId {
    let args = format!(r#"{{"digit": {digit}}}"#);
    t3dd_command::test_support::queued(registry.call(
        source,
        CallRequest::json(AddGlobalDigitCommand::NAME, &args),
    ))
}

/// The entries of the global ring for `invocation`.
fn recorded(registry: &Registry, invocation: InvocationId) -> Vec<CallRecordEntry> {
    registry
        .global_calls_page(0, usize::MAX)
        .calls
        .into_iter()
        .filter(|call| call.source == invocation.source.to_word() && call.seq == invocation.seq)
        .collect()
}

#[test]
fn s2_calls_written_to_the_global_ring() {
    within(|| {
        let (mut rig, registry, main) = global_rig();
        let mut source = calls_source();
        let start = rig.conductor.time();
        play(&mut rig, start, 0..1);
        let digit = 7;
        let invocation = add_global(&registry, &mut source, digit);
        // The boundary of the next step accepts it, and asks for the lot of service whose node
        // S2 runs it on the world of the main track.
        play(&mut rig, start, 1..2);
        assert_eq!(tally_of(&mut rig, main), u64::from(digit));
        let answer = registry.take_outbound();
        assert!(
            answer.is_some_and(
                |answer| answer.invocation == invocation && answer.status == Status::Done
            )
        );
        // Written once to the global ring.
        assert_eq!(recorded(&registry, invocation).len(), 1);
    });
}

#[test]
fn a_global_call_is_recorded_at_the_step_that_accepted_it() {
    within(|| {
        let (mut rig, registry, main) = global_rig();
        let mut source = calls_source();
        let start = rig.conductor.time();
        play(&mut rig, start, 0..3);
        // The step whose boundary accepts the call: the next one the main track plays.
        let accepting = rig.conductor.track_steps(main);
        let invocation = add_global(&registry, &mut source, 4);
        play(&mut rig, start, 3..5);
        let ticks: Vec<u64> = recorded(&registry, invocation)
            .iter()
            .map(|call| call.tick)
            .collect();
        assert_eq!(accepting.map(|step| vec![step]), Some(ticks));
    });
}

/// Fixed (test): how much older the origin of the clock of the registry is than the
/// scheduler's: past the budget of a lot of service, a fraction of a step.
const OLDER_ORIGIN: std::time::Duration = std::time::Duration::from_millis(50);

/// The lot of service dates its budget on the clock of its registry, and the global pass
/// compares its end on the same (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md` amendment 35 point 7): a registry whose clock is 50
/// ms older than the scheduler's — its instants larger by 50 ms —, a budget of the lot shorter
/// than that, two global commands: the pass plays both in the lot that follows the boundary
/// that accepted them.
#[test]
fn the_service_lot_reads_the_clock_of_its_registry() {
    within(|| {
        let older = t3dd_base::MonotonicClock::start();
        std::thread::sleep(OLDER_ORIGIN);
        let rig = Rig::new(2, &FrameSettings::default());
        let registry = Arc::new(tally_commands_on(Some(older)));
        let (mut rig, registry, main) = served_rig_of(rig, registry, tally_world(), None);
        let mut source = calls_source();
        let start = rig.conductor.time();
        play(&mut rig, start, 0..1);
        let first = add_global(&registry, &mut source, 3);
        let second = add_global(&registry, &mut source, 4);
        play(&mut rig, start, 1..2);
        // The tally writes its digits one after the other.
        assert_eq!(tally_of(&mut rig, main), 34, "both played in the lot");
        let mut done = Vec::new();
        while let Some(answer) = registry.take_outbound() {
            if answer.status == Status::Done {
                done.push(answer.invocation);
            }
        }
        assert!(
            done.contains(&first) && done.contains(&second),
            "both answered"
        );
    });
}

/// The players of the world of `track`, by their numbers.
fn players_of(rig: &mut Rig, track: TrackId) -> Vec<PlayerId> {
    let lot = rig.home_lot(track);
    let Ok(players) = lot.world.resource::<PlayerTable>() else {
        panic!("the world of the track has its players");
    };
    players.rows().iter().map(|row| row.id).collect()
}

/// The main track, added by the host and its boundary opened by `open_boundary`, has its table of
/// players with player 0 before its first step, as a track born has it (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md`
/// amendment 72); its boundary opened again keeps that table, the players added since included.
#[test]
fn the_main_track_has_its_player_zero() {
    within(|| {
        let (mut rig, _, main) = global_rig();
        assert_eq!(rig.conductor.track_steps(main), Some(0), "before step 0");
        assert_eq!(players_of(&mut rig, main), vec![PlayerId::FIRST_LOCAL]);
        let added = {
            let lot = rig.home_lot(main);
            let Ok(mut players) = lot.world.resource_mut::<PlayerTable>() else {
                panic!("the world of the track has its players");
            };
            players.add(false)
        };
        let Some(added) = added else {
            panic!("the table has a place for a second player");
        };
        if let Err(error) = rig.conductor.open_boundary(main) {
            panic!("the boundary opens again: {error}");
        }
        assert_eq!(
            players_of(&mut rig, main),
            vec![PlayerId::FIRST_LOCAL, added],
            "the table kept, never made again"
        );
    });
}
