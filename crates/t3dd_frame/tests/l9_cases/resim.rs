//! A track that goes back and plays its steps again: the same world, the same clock, nothing said
//! nor counted twice, in one lot or in several, and the branch it left played again.

use core::time::Duration;

use t3dd_base::test_support::allocations_of;
use t3dd_base::{TickIndex, TrackId};
use t3dd_collections::ContentHash;
use t3dd_command::test_support::listen;
use t3dd_command::{SourceId, Status, WayBack};
use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::QueryState;
use t3dd_ecs::spatial::{GlobalPlacement, ParentLink, Placement};
use t3dd_ecs::test_support::{placement_from_root, reflected, test_rules};
use t3dd_ecs::{
    BatchOrigin, CellKey, Component, CreationBatch, DeferredWriter, EcsError, EntityHandle,
    Predicted, Query, ReflectedValues, Resource, ResourceSet, SameBits, TypeRegistry, World,
    system,
};
use t3dd_frame::commands::{FramePauseCommand, FrameResumeCommand, TRACK_STEPPED};
use t3dd_frame::pairing::{PairParts, PairSpec, TrackPair};
use t3dd_frame::resim::codes;
use t3dd_frame::resim::commands::{
    FrameResimEnableCommand, FrameResimRunCommand, FrameResimStatusCommand,
    FrameRollbackReplayCommand, FrameRollbackRestoreCommand, RESIMULATED, REWOUND, ResimRunResult,
    ResimStatusResult, SET,
};
use t3dd_frame::service::CompiledTrackGraphs;
use t3dd_frame::settings::FrameRollbackSettings;
use t3dd_frame::step::{STEP_RESOURCES, StepSystem, StepTarget, StepTemplate};
use t3dd_math::{Quat, Vec3, WorldPosition};
use t3dd_reflect::Reflect;
use t3dd_settings::SettingValue;

use super::bench::{AWAKE, Bench, Service, WORKERS, assert_failed, paused_at, result_of};
use super::rewind::actions::MarkCommand;
use super::rewind::{
    HASTEN, MARCH, MEDDLE, MarkArgs, Marks, RESOURCES, Speed, TYPES, asked, at, bench, bench_on,
    done, enable, held, mark, play, restore, track, track_of, world,
};
use crate::l2_common::facts::named_session_write;
use crate::l2_common::settings::TrialSettings;
use crate::l2_common::{within, world_of};

/// Sends a game action at each third step, as a game does.
#[system(module = "rewind", always, predicted, touches(), destroys_with())]
fn tell(
    marks: t3dd_ecs::ResourceRead<'_, Marks>,
    deferred: &mut DeferredWriter<'_>,
) -> Result<(), EcsError> {
    if marks.steps.is_multiple_of(3) {
        deferred.send::<MarkCommand>(MarkArgs { digit: 4 });
    }
    Ok(())
}

/// Fixed (test): what a step of `linger` takes at least, more than half the budget of a burst at 120
/// steps a second.
const LEAST: Duration = Duration::from_millis(3);

/// Takes its time.
#[system(module = "rewind", always, predicted)]
fn linger() {
    std::thread::sleep(LEAST);
}

/// Moves each placement by its place in the world, as the step before left it.
#[system(module = "rewind", always, predicted)]
fn drift(mut placed: Query<'_, (&mut Placement, &GlobalPlacement)>) -> Result<(), EcsError> {
    placed.for_each(|(mut placement, global)| {
        let [x, y, z] = placement.position.to_array();
        let [far, _, _] = global.position.to_array();
        placement.position = WorldPosition::from_array([x + far * 0.5 + 1.0, y, z]);
    })
}

/// Plays again the steps of `track` after `from`.
fn run(bench: &mut Bench, track: TrackId, from: u64) -> ResimRunResult {
    let args = format!("{{\"from_tick\":\"{from}\"}}");
    result_of(&done(bench, track, FrameResimRunCommand::NAME, &args))
}

/// What `track` says of its bursts.
fn status(bench: &mut Bench, track: TrackId) -> ResimStatusResult {
    result_of(&done(bench, track, FrameResimStatusCommand::NAME, "{}"))
}

/// Twelve steps of `track`, a game action before each third one.
fn play_marked(bench: &mut Bench, track: TrackId) {
    for digit in 1..=4 {
        mark(bench, track, digit);
        play(bench, track, 3);
    }
}

/// Nothing changed since, the steps played again give the same world, at whatever step they begin;
/// the clock stays where it was and the next steps are those of a track never taken back. Faults
/// caught: an action played twice, an entity born twice, a step too many.
#[test]
fn resim_without_change_is_identity() {
    within(|| {
        let mut bench = bench();
        let (one, other) = (
            track(&mut bench, "l9.again"),
            track(&mut bench, "l9.straight"),
        );
        for track in [one, other] {
            enable(&mut bench, track);
            play_marked(&mut bench, track);
        }
        let (next, _) = at(&bench, one);
        let before = held(&mut bench, one);
        for back in 2..=12 {
            let from = next - back;
            let said = run(&mut bench, one, from);
            assert_eq!((said.from, said.to, said.steps), (from, next - 1, back - 1));
            assert_eq!(at(&bench, one), (next, true));
            assert_eq!(held(&mut bench, one), before, "from {from}");
        }
        let args = format!("{{\"from_tick\":\"{}\"}}", next - 1);
        let nothing = asked(&mut bench, one, FrameResimRunCommand::NAME, &args);
        assert_eq!(nothing.status, Status::Unchanged, "nothing to play");
        for track in [one, other] {
            play_marked(&mut bench, track);
        }
        assert_eq!(held(&mut bench, one), held(&mut bench, other));
        let said = status(&mut bench, one);
        assert!(said.predicting && said.bursts == 11, "{said:?}");
    });
}

/// The entity a system made at a step played again is there once, as the one it destroyed is gone.
/// Fault caught: births applied on top of those not undone.
#[test]
fn resim_spawn_by_predicted_system_not_duplicated() {
    within(|| {
        let mut bench = bench();
        let track = track(&mut bench, "l9.born_once");
        enable(&mut bench, track);
        play(&mut bench, track, 8);
        let speeds = |bench: &mut Bench| {
            let world = &mut bench.rig.home_lot(track).world;
            let counted = QueryState::<&Speed>::new(world.types()).and_then(|mut state| {
                let mut count = 0_u32;
                world
                    .query(&mut state, WorldVersion(0))?
                    .for_each(|_| count += 1)?;
                Ok(count)
            });
            counted.unwrap_or_else(|error| panic!("the speeds: {error}"))
        };
        assert_eq!(
            speeds(&mut bench),
            4,
            "three, and the one of the eighth step"
        );
        let (next, _) = at(&bench, track);
        run(&mut bench, track, next - 6);
        assert_eq!(speeds(&mut bench), 4);
    });
}

/// The steps played again say nothing outside the track but that they were: no topic, no answer, no
/// action of a system counted twice. Fault caught: the commands a system sent applied on top of
/// those the journal holds.
#[test]
fn resim_has_no_outside_effects() {
    within(|| {
        let mut bench = bench();
        let systems = [
            StepSystem::core(&AWAKE),
            StepSystem::core(&MARCH),
            StepSystem::core(&TELL),
        ];
        let track = track_of(&mut bench, "l9.silent", &systems);
        let names = [RESIMULATED.name, REWOUND.name, TRACK_STEPPED.name];
        let (topics, mut sorter) = listen(bench.registry(), &names, SourceId::live(5))
            .unwrap_or_else(|said| panic!("{said}"));
        enable(&mut bench, track);
        play_marked(&mut bench, track);
        bench.registry().sort_events(&mut sorter);
        let heard = bench
            .registry()
            .read_events(&topics, 0, usize::MAX)
            .events
            .len();
        let (next, _) = at(&bench, track);
        let before = held(&mut bench, track);
        run(&mut bench, track, next - 9);
        assert_eq!(held(&mut bench, track), before);
        bench.registry().sort_events(&mut sorter);
        let events = bench.registry().read_events(&topics, 0, usize::MAX).events;
        let said: Vec<_> = events
            .iter()
            .skip(heard)
            .map(|event| event.payload[..4].to_vec())
            .collect();
        let raw = u64::from(track.to_raw());
        assert_eq!(said, [[raw, next - 9, next - 1, 8].to_vec()]);
    });
}

/// A burst longer than its budget leaves in several lots, and gives the same world. Fault caught: a
/// burst that always leaves whole.
#[test]
fn resim_spreads_over_lots() {
    within(|| {
        let mut bench = bench();
        let systems = [
            StepSystem::core(&AWAKE),
            StepSystem::core(&MARCH),
            StepSystem::core(&HASTEN),
            StepSystem::core(&LINGER),
        ];
        let track = track_of(&mut bench, "l9.spread", &systems);
        enable(&mut bench, track);
        play(&mut bench, track, 10);
        let (next, _) = at(&bench, track);
        let before = held(&mut bench, track);
        // What a step costs is not known yet: the first burst leaves whole, and teaches it.
        run(&mut bench, track, next - 9);
        assert_eq!(status(&mut bench, track).spread, 0);
        run(&mut bench, track, next - 9);
        assert_eq!(held(&mut bench, track), before);
        let said = status(&mut bench, track);
        assert_eq!((said.bursts, said.spread, said.last_steps), (2, 1, 8));
    });
}

/// In the scope of the entities marked, a world where none is goes back to nothing and plays nothing
/// again. Fault caught: a query of the steps played again that sees an entity not marked.
#[test]
fn resim_on_unmarked_track_is_identity() {
    within(|| {
        let mut bench = bench();
        let mut types = TypeRegistry::new();
        types.declare(&TYPES);
        types.declare_resources(&STEP_RESOURCES);
        types.declare_resources(&RESOURCES);
        let mut world = world_of(&types, &test_rules());
        let made = world
            .insert_resource(Marks::default())
            .and_then(|()| world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(5))])));
        assert!(made.is_ok(), "{made:?}");
        assert!(world.types().key_of::<Predicted>().is_some());
        let systems = [StepSystem::core(&AWAKE), StepSystem::core(&HASTEN)];
        let (track, _) = bench.track_in("l9.unmarked", true, Service::Idle, &systems, world);
        let marked = r#"{"scope":"marked"}"#;
        done(&mut bench, track, FrameResimEnableCommand::NAME, marked);
        play(&mut bench, track, 8);
        let (next, _) = at(&bench, track);
        let before = held(&mut bench, track);
        assert_eq!(run(&mut bench, track, next - 6).steps, 5);
        assert_eq!(held(&mut bench, track), before);
        assert_eq!(at(&bench, track), (next, true));
    });
}

/// A graph of steps whose systems break the rule of the scope is refused to a track that predicts,
/// which plays on with its own; given back what it was, the track takes it. Fault caught: a rule
/// judged when the window opens alone.
#[test]
fn resim_check_reruns_on_recompile() {
    within(|| {
        let mut bench = bench();
        let track = track(&mut bench, "l9.recompiled");
        enable(&mut bench, track);
        play(&mut bench, track, 4);
        let broken = |bench: &mut Bench| {
            let target = StepTarget::of(&bench.rig.home_lot(track).world);
            let step = StepTemplate::ordinary()
                .assemble(
                    &target,
                    &[StepSystem::core(&AWAKE), StepSystem::core(&MEDDLE)],
                )
                .and_then(|graph| graph.compile(&bench.rig.scheduler, None))
                .unwrap_or_else(|error| panic!("the step compiles: {error}"));
            let graphs = CompiledTrackGraphs {
                step: Some(step),
                service: None,
                authority: None,
            };
            Box::new(graphs)
        };
        let Some(step) = broken(&mut bench).step else {
            panic!("a graph of steps");
        };
        let refused = step.bind(&mut bench.rig.home_lot(track).world);
        let code = refused.err().map(|refused| refused.error.code);
        assert_eq!(code, Some(codes::RESIM_UNPREDICTED_WRITER));
        let (next, _) = at(&bench, track);
        let before = held(&mut bench, track);
        play(&mut bench, track, 2);
        run(&mut bench, track, next - 1);
        restore(&mut bench, track, next - 1);
        assert_eq!(held(&mut bench, track), before);
        // Its window given back, nothing refuses the graph.
        let off = t3dd_frame::resim::commands::FrameResimDisableCommand::NAME;
        done(&mut bench, track, off, "{}");
        let graphs = broken(&mut bench);
        assert!(bench.hand_graphs(track, graphs).is_none(), "it was bound");
    });
}

/// A placement at `x` on the first axis.
fn placed(x: f64) -> Placement {
    Placement {
        position: WorldPosition::from_array([x, 0.0, 0.0]),
        rotation: Quat::IDENTITY,
        scale: Vec3::ONE,
    }
}

/// A track whose systems move what stands in the world, and its entities: a parent and its child.
fn track_placed(bench: &mut Bench, name: &str) -> (TrackId, [EntityHandle; 2]) {
    let mut world = world();
    let made = world
        .create_now(&mut ReflectedValues(&[(Placement::DECL, &placed(1.0))]))
        .and_then(|parent| {
            let child = world.create_now(&mut ReflectedValues(&[
                (Placement::DECL, &placed(2.0)),
                (ParentLink::DECL, &ParentLink { parent }),
            ]))?;
            Ok([parent, child])
        })
        .unwrap_or_else(|error| panic!("the entities: {error}"));
    let systems = [StepSystem::core(&AWAKE), StepSystem::core(&DRIFT)];
    let (track, _) = bench.track_in(name, true, Service::Idle, &systems, world);
    (track, made)
}

/// The places in the world of `made`, each the one its chain of parents gives.
fn places(bench: &mut Bench, track: TrackId, made: [EntityHandle; 2]) -> [GlobalPlacement; 2] {
    let world = &bench.rig.home_lot(track).world;
    made.map(|entity| {
        let held = reflected::<GlobalPlacement>(world, entity)
            .unwrap_or_else(|error| panic!("the place: {error}"));
        let computed = placement_from_root(world, entity).unwrap_or_else(|error| panic!("{error}"));
        assert!(held.same_bits(&computed), "{held:?}, {computed:?}");
        held
    })
}

/// Whether two sets of places hold the same bits.
fn same(one: &[GlobalPlacement; 2], other: &[GlobalPlacement; 2]) -> bool {
    one.iter()
        .zip(other)
        .all(|(one, other)| one.same_bits(other))
}

/// A system that reads the place in the world reads at a step played again what it read at first:
/// the end of the step before. Fault caught: the propagation left out of the steps played again.
#[test]
fn resim_reads_world_position_like_first_pass() {
    within(|| {
        let mut bench = bench();
        let (track, made) = track_placed(&mut bench, "l9.places");
        enable(&mut bench, track);
        play(&mut bench, track, 9);
        let before = places(&mut bench, track, made);
        let (next, _) = at(&bench, track);
        run(&mut bench, track, next - 7);
        assert!(same(&places(&mut bench, track, made), &before));
    });
}

/// Gone back and paused, each place in the world is the one of its step, and follows from the
/// placements set back. Fault caught: a place computed from a placement undone.
#[test]
fn rewind_keeps_world_position_coherent() {
    within(|| {
        let mut bench = bench();
        let (track, made) = track_placed(&mut bench, "l9.coherent");
        enable(&mut bench, track);
        play(&mut bench, track, 4);
        let (next, _) = at(&bench, track);
        let before = places(&mut bench, track, made);
        play(&mut bench, track, 5);
        let after = places(&mut bench, track, made);
        assert!(!same(&before, &after));
        restore(&mut bench, track, next - 1);
        assert!(same(&places(&mut bench, track, made), &before));
    });
}

/// What went back jumps: the image that follows does not slide from where it was. Once a step is
/// played and published, it jumps no more. Fault caught: a jump left unmarked.
#[test]
fn rewind_publishes_a_teleport() {
    within(|| {
        let mut bench = bench();
        let (track, made) = track_placed(&mut bench, "l9.jumps");
        enable(&mut bench, track);
        play(&mut bench, track, 6);
        let jumped = |bench: &mut Bench| {
            let world = &bench.rig.home_lot(track).world;
            made.map(|entity| world.jumped(entity).ok())
        };
        assert_eq!(jumped(&mut bench), [Some(false); 2]);
        let (next, _) = at(&bench, track);
        restore(&mut bench, track, next - 4);
        assert_eq!(jumped(&mut bench), [Some(true); 2]);
    });
}

/// A burst asked while the track plays ends where the track was, and the track plays on; the actions
/// applied at the boundary of the call come after the steps played again. Fault caught: an action
/// applied before them, or twice.
#[test]
fn an_action_of_the_boundary_of_a_burst_comes_after_it() {
    within(|| {
        let mut bench = bench();
        let (one, other) = (
            track(&mut bench, "l9.owed"),
            track(&mut bench, "l9.owes_not"),
        );
        for track in [one, other] {
            enable(&mut bench, track);
            play_marked(&mut bench, track);
        }
        let (next, _) = at(&bench, one);
        let args = format!("{{\"from_tick\":\"{}\"}}", next - 5);
        let call = bench.call(one, FrameResimRunCommand::NAME, &args);
        mark(&mut bench, one, 7);
        assert_eq!(bench.final_answer(call).status, Status::Done);
        mark(&mut bench, other, 7);
        for track in [one, other] {
            play(&mut bench, track, 3);
        }
        assert_eq!(held(&mut bench, one), held(&mut bench, other));
        // And a track that plays goes on: the action, applied at the very boundary of the call, is
        // applied again at its step.
        let order = held(&mut bench, one).0.order;
        done(&mut bench, one, FrameResumeCommand::NAME, "{}");
        bench.steps_of_time(4);
        let (now, _) = at(&bench, one);
        let args = format!("{{\"from_tick\":\"{}\"}}", now - 4);
        let call = bench.call(one, FrameResimRunCommand::NAME, &args);
        mark(&mut bench, one, 7);
        assert_eq!(bench.final_answer(call).status, Status::Done);
        bench.steps_of_time(4);
        let pause = bench.call(one, FramePauseCommand::NAME, "{}");
        let at = paused_at(&bench.final_answer(pause));
        let marks = held(&mut bench, one).0;
        assert_eq!(marks.steps, at);
        assert_ne!(marks.order, order, "the action of the boundary is lost");
    });
}

/// An action applied at the boundary of a pause comes after the steps of each burst asked there. Fault
/// caught: an action lost by a burst whose own boundary applied none.
#[test]
fn an_action_of_the_boundary_of_a_pause_comes_after_each_burst() {
    within(|| {
        let mut bench = bench();
        let track = track(&mut bench, "l9.owed_paused");
        enable(&mut bench, track);
        play_marked(&mut bench, track);
        let before = held(&mut bench, track).0.order;
        done(&mut bench, track, FrameResumeCommand::NAME, "{}");
        bench.steps_of_time(4);
        let pause = bench.call(track, FramePauseCommand::NAME, "{}");
        mark(&mut bench, track, 7);
        let next = paused_at(&bench.final_answer(pause));
        let order = held(&mut bench, track).0.order;
        assert_ne!(order, before, "applied before the pause");
        for _ in 0..2 {
            run(&mut bench, track, next - 5);
        }
        play(&mut bench, track, 1);
        assert_eq!(held(&mut bench, track).0.order, order, "the action is lost");
    });
}

/// A track that played eight steps of actions past the step it then went back to: it, that step, the
/// step it plays next and its world, as it left them.
fn gone_back(bench: &mut Bench, name: &str) -> (TrackId, u64, (u64, (Marks, ContentHash))) {
    let track = track(bench, name);
    enable(bench, track);
    play_marked(bench, track);
    let (left_at, _) = at(bench, track);
    let left = held(bench, track);
    let to = left_at - 8;
    restore(bench, track, to);
    (track, to, (left_at, left))
}

/// What a going back left is played again the same, type by type, to the step it was left at. Fault
/// caught: a branch that loses its clock.
#[test]
fn rollback_restore_then_replay_gives_the_same_world() {
    within(|| {
        let mut bench = bench();
        let (track, to, (left_at, left)) = gone_back(&mut bench, "l9.branch");
        assert_ne!(held(&mut bench, track), left);
        let name = FrameRollbackReplayCommand::NAME;
        let said: ResimRunResult = result_of(&done(&mut bench, track, name, "{}"));
        assert_eq!((said.from, said.to), (to, left_at - 1));
        assert_eq!(at(&bench, track), (left_at, true));
        assert_eq!(held(&mut bench, track), left);
    });
}

/// What was played since the going back is left in turn, and comes back the same way, as often as
/// asked. Fault caught: two branches mixed.
#[test]
fn rollback_replay_twice_swaps_branches() {
    within(|| {
        let mut bench = bench();
        let (track, _, (left_at, left)) = gone_back(&mut bench, "l9.branches");
        mark(&mut bench, track, 9);
        play(&mut bench, track, 4);
        let (since_at, _) = at(&bench, track);
        let since = held(&mut bench, track);
        let name = FrameRollbackReplayCommand::NAME;
        for (next, world) in [(left_at, left), (since_at, since), (left_at, left)] {
            done(&mut bench, track, name, "{}");
            assert_eq!(at(&bench, track), (next, true));
            assert_eq!(held(&mut bench, track), world);
        }
    });
}

/// Never left, or once the step it parted at is out of the window, a branch is refused by its name.
/// Fault caught: a branch kept past the window.
#[test]
fn rollback_branch_expires_beyond_the_window() {
    within(|| {
        let mut bench = bench();
        let name = FrameRollbackReplayCommand::NAME;
        let fresh = track(&mut bench, "l9.no_branch");
        enable(&mut bench, fresh);
        let answer = asked(&mut bench, fresh, name, "{}");
        assert_failed(&answer, codes::ROLLBACK_NO_BRANCH);
        let (track, ..) = gone_back(&mut bench, "l9.expired");
        play(&mut bench, track, 40);
        let before = held(&mut bench, track);
        let answer = asked(&mut bench, track, name, "{}");
        assert_failed(&answer, codes::ROLLBACK_BRANCH_EXPIRED);
        assert_eq!(held(&mut bench, track), before);
    });
}

/// A going back and the branch played again take no memory on the thread that conducts, once each
/// place was taken. Fault caught: a branch copied in a new buffer.
#[test]
fn rollback_restore_and_replay_allocate_nothing() {
    within(|| {
        let mut bench = bench();
        let (track, to, _) = gone_back(&mut bench, "l9.frugal_branch");
        let replay = FrameRollbackReplayCommand::NAME;
        // The first burst takes its places.
        done(&mut bench, track, replay, "{}");
        let args = format!("{{\"tick\":\"{to}\"}}");
        for (name, args) in [
            (FrameRollbackRestoreCommand::NAME, args.as_str()),
            (replay, "{}"),
        ] {
            let call = bench.call(track, name, args);
            let count = allocations_of!(|| bench.steps_of_time(20));
            assert_eq!(bench.final_answer(call).status, Status::Done, "{name}");
            // The command that undoes it, named in its answer, holds one place.
            assert!(count <= 1, "{name}: {count}");
        }
    });
}

/// A going back names the command that undoes it, and so does the branch played again. In a world that
/// keeps no branch it says what is lost, and nothing is played again. Fault caught: a way back named
/// where no branch is kept.
#[test]
fn rollback_without_keep_says_no_way_back() {
    within(|| {
        let mut bench = bench();
        let (restore, replay) = (
            FrameRollbackRestoreCommand::NAME,
            FrameRollbackReplayCommand::NAME,
        );
        let mut settings = TrialSettings::of(&[("frame", FrameRollbackSettings::DECL)]);
        let _ = settings.applied(|_, _| {
            named_session_write("frame.rollback.keep_abandoned", SettingValue::Bool(false))
        });
        let copies = settings.track_born(TrackId::MAIN, "l9_forgets");
        let mut forgets = world();
        let installed = forgets.install_settings(copies, settings.decl_index());
        assert!(installed.is_ok(), "{installed:?}");
        let systems = [StepSystem::core(&AWAKE), StepSystem::core(&MARCH)];
        let keeps = track(&mut bench, "l9.keeps");
        let forgets = bench
            .track_in("l9.forgets", true, Service::Idle, &systems, forgets)
            .0;
        for (track, kind) in [(keeps, "command"), (forgets, "none")] {
            enable(&mut bench, track);
            play(&mut bench, track, 6);
            let answer = done(&mut bench, track, restore, r#"{"tick":"2"}"#);
            let said = answer.json_value(bench.registry());
            assert_eq!(said["way_back"]["kind"], kind, "{said}");
            if track == keeps {
                assert_eq!(said["way_back"]["command"], replay, "{said}");
                done(&mut bench, track, replay, "{}");
            } else {
                let answer = asked(&mut bench, track, replay, "{}");
                assert_failed(&answer, codes::ROLLBACK_NO_BRANCH);
            }
        }
    });
}

/// Each command of the going back that takes something away says how it comes back, or that nothing
/// undoes it; the two that take nothing away say neither. Fault caught: a mark left out.
#[test]
fn resim_commands_carry_their_mark() {
    for command in SET.commands {
        let said = match command.name {
            "frame.resim.enable" | "frame.resim.status" => command.way_back.is_none(),
            "frame.resim.run" | "frame.resim.disable" => matches!(
                command.way_back,
                Some(WayBack::Never { reason, loses_work: false }) if !reason.is_empty()
            ),
            _ => matches!(
                command.way_back,
                Some(WayBack::Command { command, when: Some(_) })
                    if command == FrameRollbackReplayCommand::NAME
            ),
        };
        assert!(said, "{}: {:?}", command.name, command.way_back);
    }
}

/// A step not kept, and a track that keeps none, are refused, the world unchanged.
#[test]
fn a_burst_from_a_step_not_kept_is_refused() {
    within(|| {
        let mut bench = bench();
        let track = track(&mut bench, "l9.too_far");
        let name = FrameResimRunCommand::NAME;
        let answer = asked(&mut bench, track, name, r#"{"from_tick":"0"}"#);
        assert_failed(&answer, codes::NO_ROLLBACK_WINDOW);
        enable(&mut bench, track);
        play(&mut bench, track, 40);
        let before = held(&mut bench, track);
        let answer = asked(&mut bench, track, name, r#"{"from_tick":"1"}"#);
        assert_failed(&answer, t3dd_ecs::codes::ROLLBACK_TOO_OLD);
        let answer = asked(&mut bench, track, name, r#"{"from_tick":"4000"}"#);
        assert_failed(&answer, t3dd_command::codes::INVALID_ARGUMENTS);
        assert_eq!(held(&mut bench, track), before);
    });
}

/// The same bursts on one worker and on several. Fault caught: an order that depends on the workers.
#[test]
fn a_burst_gives_the_same_world_on_any_count_of_workers() {
    within(|| {
        let [alone, shared] = [1, WORKERS].map(|workers| {
            let mut bench = bench_on(workers);
            let track = track(&mut bench, "l9.workers");
            enable(&mut bench, track);
            play_marked(&mut bench, track);
            let (next, _) = at(&bench, track);
            run(&mut bench, track, next - 7);
            held(&mut bench, track)
        });
        assert_eq!(alone, shared);
    });
}

/// A track that predicts plays, goes back and plays again without an allocation on the thread that
/// conducts nor in its world, once each place was taken. Faults caught: a buffer that grows at each
/// step kept, or at each going back.
#[test]
fn a_track_that_predicts_allocates_nothing() {
    within(|| {
        // No worker: this thread plays the steps, and its count holds them.
        let mut bench = bench_on(0);
        let track = track(&mut bench, "l9.frugal");
        enable(&mut bench, track);
        play(&mut bench, track, 40);
        let (next, _) = at(&bench, track);
        // The first burst takes its places.
        run(&mut bench, track, next - 6);
        let world = &mut bench.rig.home_lot(track).world;
        let mut gone = Ok(());
        let count = allocations_of!(|| {
            gone = world
                .rollback_to(TickIndex(next - 3))
                .and_then(|_| world.mark_rollback_jumps())
                .map(|_| ());
        });
        assert!(gone.is_ok(), "{gone:?}");
        assert_eq!(count, 0, "the world gone back");
        run(&mut bench, track, next - 6);
        done(&mut bench, track, FrameResumeCommand::NAME, "{}");
        bench.steps_of_time(100);
        let count = allocations_of!(|| bench.steps_of_time(400));
        assert_eq!(count, 0, "the steps kept");
        // The call and its answer allocate, whatever the steps it plays again.
        let bursts = [4, 10].map(|back| {
            let (next, _) = at(&bench, track);
            let args = format!("{{\"from_tick\":\"{}\"}}", next - back);
            let call = bench.call(track, FrameResimRunCommand::NAME, &args);
            let count = allocations_of!(|| bench.steps_of_time(20));
            assert_eq!(bench.final_answer(call).status, Status::Done);
            count
        });
        assert_eq!(bursts[0], bursts[1], "the steps played again");
    });
}

/// The actions the cells entered by: a cell enters when one comes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "rewind.cells")]
#[resource(predicted)]
struct Cells(u64);

static CELL_RESOURCES: ResourceSet = ResourceSet {
    module: "rewind",
    resources: &[Cells::DECL],
    events: &[],
};

/// Fixed (test): the rows of a cell.
const CELL_ROWS: u32 = 64;

/// Lets a cell in at the step of an action of the game: its rows follow from that action alone.
#[system(
    module = "rewind",
    exclusive,
    predicted,
    touches(Speed),
    destroys_with(Speed)
)]
fn let_in(world: &mut World) -> Result<(), EcsError> {
    let order = world.resource::<Marks>()?.order;
    if world.resource::<Cells>()?.0 == order {
        return Ok(());
    }
    world.resource_mut::<Cells>()?.0 = order;
    let speed = world
        .types()
        .key_of::<Speed>()
        .ok_or(EcsError::UnknownType)?;
    let mut batch = CreationBatch::new(world.types());
    let section = batch.section(&[speed])?;
    for row in 0..CELL_ROWS {
        batch
            .column(section, speed)?
            .push_reflected(&Speed(i64::from(row) ^ order.cast_signed()))?;
    }
    // A cell enters whole.
    batch.group(&[(section, 0, CELL_ROWS)])?;
    let origin = BatchOrigin::Cell {
        cell: CellKey::default(),
        version: ContentHash::of(&order.to_le_bytes()),
    };
    world.apply_creation_batch(&mut batch, origin)?;
    Ok(())
}

/// A cell that entered at a dated step is undone by a going back, then enters again the same as the
/// steps are played again; it never raises the oldest step kept. Fault caught: a cell taken for a
/// load, which no going back crosses.
#[test]
fn dated_cell_entry_replays_under_rewind() {
    within(|| {
        let mut bench = bench();
        let mut types = TypeRegistry::new();
        types.declare(&TYPES);
        types.declare_resources(&STEP_RESOURCES);
        types.declare_resources(&RESOURCES);
        types.declare_resources(&CELL_RESOURCES);
        let mut world = world_of(&types, &test_rules());
        let made = world
            .insert_resource(Marks::default())
            .and_then(|()| world.insert_resource(Cells::default()));
        assert!(made.is_ok(), "{made:?}");
        let systems = [
            StepSystem::core(&AWAKE),
            StepSystem::core(&LET_IN),
            StepSystem::core(&HASTEN),
        ];
        let track = bench
            .track_in("l9.cell", true, Service::Idle, &systems, world)
            .0;
        enable(&mut bench, track);
        play(&mut bench, track, 10);
        let (before, _) = at(&bench, track);
        let empty = held(&mut bench, track);
        let floor = status(&mut bench, track).floor;
        mark(&mut bench, track, 5);
        play(&mut bench, track, 10);
        let entered = held(&mut bench, track);
        assert_ne!(entered.1, empty.1, "the cell entered");
        assert_eq!(status(&mut bench, track).floor, floor);
        run(&mut bench, track, before - 4);
        assert_eq!(held(&mut bench, track), entered);
        restore(&mut bench, track, before - 1);
        assert_eq!(held(&mut bench, track), empty, "the cell is undone");
    });
}

/// The wave of the game still to come, and how its batches were cut.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "rewind.wave")]
#[resource(predicted)]
struct Wave {
    /// The steps before it comes.
    wait: u32,
    /// The rows still to come.
    left: u32,
    /// The steps that applied a part of it.
    cuts: u32,
    /// The rows of each part, folded in their order.
    parts: u64,
}

static WAVE_RESOURCES: ResourceSet = ResourceSet {
    module: "rewind",
    resources: &[Wave::DECL],
    events: &[],
};

/// Fixed (test): the rows of the wave, of a group, and those a step applies at most.
const WAVE: (u32, u32, u32) = (1_000, 10, 155);

/// Makes the wave by one batch of the game at each step, cut by the bound of the rows.
#[system(
    module = "rewind",
    exclusive,
    predicted,
    touches(Speed),
    destroys_with(Speed)
)]
fn surge(world: &mut World) -> Result<(), EcsError> {
    let mut wave = *world.resource::<Wave>()?;
    if wave.wait > 0 {
        wave.wait -= 1;
    } else if wave.left > 0 {
        let speed = world
            .types()
            .key_of::<Speed>()
            .ok_or(EcsError::UnknownType)?;
        let mut batch = CreationBatch::new(world.types());
        let section = batch.section(&[speed])?;
        for row in 0..wave.left {
            batch
                .column(section, speed)?
                .push_reflected(&Speed(i64::from(row)))?;
        }
        let group = WAVE.1;
        for first in (0..wave.left).step_by(usize::try_from(group).unwrap_or(1)) {
            batch.group(&[(section, first, group)])?;
        }
        let progress = world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
        wave.left -= progress.rows_applied;
        wave.cuts += 1;
        wave.parts = t3dd_base::mix::mix_into(wave.parts, u64::from(progress.rows_applied));
    }
    *world.resource_mut::<Wave>()? = wave;
    Ok(())
}

/// A wave of the game is cut at the same steps when it is played alone, on the two tracks of a
/// pair, and played again after a going back. Fault caught: a cut that follows the clock, or a batch
/// played again whole.
#[test]
fn world_batch_same_cuts_solo_pair_burst() {
    within(|| {
        let mut bench = bench();
        let systems = [
            StepSystem::core(&AWAKE),
            StepSystem::core(&SURGE),
            StepSystem::core(&HASTEN),
        ];
        let waved = |bench: &mut Bench, name: &str, service: Service| {
            let mut types = TypeRegistry::new();
            types.declare(&TYPES);
            types.declare_resources(&STEP_RESOURCES);
            types.declare_resources(&RESOURCES);
            types.declare_resources(&WAVE_RESOURCES);
            let mut rules = test_rules();
            rules.world_batch_rows_per_step = WAVE.2;
            let mut world = world_of(&types, &rules);
            let wave = Wave {
                wait: 4,
                left: WAVE.0,
                ..Wave::default()
            };
            let made = world
                .insert_resource(Marks::default())
                .and_then(|()| world.insert_resource(wave));
            assert!(made.is_ok(), "{made:?}");
            bench.track_in(name, true, service, &systems, world).0
        };
        let cut = |bench: &mut Bench, track| {
            let wave = bench
                .rig
                .home_lot(track)
                .world
                .resource::<Wave>()
                .map(|wave| *wave);
            wave.unwrap_or_else(|error| panic!("the wave: {error}"))
        };
        let solo = waved(&mut bench, "l9.wave.solo", Service::Idle);
        let mirror = waved(&mut bench, "l9.wave.mirror", Service::Idle);
        let authority = waved(&mut bench, "l9.wave.authority", Service::Checked);
        let pair = TrackPair { authority, mirror };
        let parts = PairParts::new(
            bench.registry(),
            PairSpec {
                max_ticks: 4,
                queue_capacity: 64,
            },
        );
        if let Err(error) = bench.rig.conductor.pair_tracks(pair, parts) {
            panic!("the pair forms: {error}");
        }
        enable(&mut bench, solo);
        play(&mut bench, solo, 16);
        play(&mut bench, mirror, 16);
        let first = (cut(&mut bench, solo), held(&mut bench, solo).1);
        // 150 rows at each of six steps, whole groups, then the last 100.
        assert_eq!((first.0.left, first.0.cuts), (0, 7));
        for track in [mirror, authority] {
            assert_eq!((cut(&mut bench, track), held(&mut bench, track).1), first);
        }
        let (next, _) = at(&bench, solo);
        run(&mut bench, solo, next - 14);
        assert_eq!((cut(&mut bench, solo), held(&mut bench, solo).1), first);
    });
}
