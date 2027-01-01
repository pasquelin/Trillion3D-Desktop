//! A track that predicts and goes back: its window, its world, its clock, its journal and its
//! families back at one step, what refuses it, and what it costs its game: nothing.

use t3dd_base::{HostSet, KnownModule, ModuleName, TickIndex, TrackId};
use t3dd_collections::ContentHash;
use t3dd_command::test_support::listen;
use t3dd_command::{DateTarget, Envelope, SourceId, Status, command_args, command_set};
use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::query::QueryState;
use t3dd_ecs::{
    BatchOrigin, Component, ComponentFilter, ComponentSet, CreationBatch, EcsError, EntityHandle,
    IdentityKeys, Query, ReflectedValues, Resource, ResourceSet, TypeRegistry, World,
    component_set, system,
};
use t3dd_frame::commands::{FRAME_SET, FramePauseCommand, FrameStepCommand, TRACK_ROLE_CHANGED};
use t3dd_frame::conductor::FrameSettings;
use t3dd_frame::resim::codes;
use t3dd_frame::resim::commands::{
    FrameResimDisableCommand, FrameResimEnableCommand, FrameRollbackReplayCommand,
    FrameRollbackRestoreCommand, REWOUND, ResimEnableResult, RollbackRestoreResult, SET,
};
use t3dd_frame::step::{STEP_RESOURCES, StepSystem};
use t3dd_frame::track::{TrackRole, TrackState};
use t3dd_reflect::Reflect;

use super::bench::{AWAKE, Bench, Service, WORKERS, assert_failed, paused_at, result_of};
use super::commands::commands_on;
use crate::l2_common::{within, world_of};

/// A speed, predicted.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "rewind.speed")]
#[component(predicted)]
pub(super) struct Speed(pub(super) i64);

/// A tag, not predicted.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "rewind.tag")]
struct Tag(u32);

pub(super) static TYPES: ComponentSet = component_set!(rewind: Speed, Tag);

/// What the steps and the game actions of the tests write, predicted.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "rewind.marks")]
#[resource(predicted)]
pub(super) struct Marks {
    /// The steps played.
    pub(super) steps: u64,
    /// The digits of the game actions, folded in their order with the step each was applied at.
    pub(super) order: u64,
    /// The entity the steps made last, and have not destroyed.
    last: Option<EntityHandle>,
}

pub(super) static RESOURCES: ResourceSet = ResourceSet {
    module: "rewind",
    resources: &[Marks::DECL],
    events: &[],
};

/// The digit a game action gives.
#[command_args]
#[reflect(name = "rewind.mark_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct MarkArgs {
    /// The digit.
    #[reflect(range(0..=9))]
    pub digit: u32,
}

/// The game action of the tests.
#[command_set(module = "rewind")]
pub(super) mod actions {
    use t3dd_command::{CommandError, NoResult, ObserveCtx, Plan, PlayCtx, with_resource_mut};

    use super::{MarkArgs, Marks};

    /// Fold a digit in the marks of the world.
    #[command(name = "rewind.mark.run", play = input, alloc_free,
              example(args = r#"{"digit": 1}"#))]
    pub fn mark(args: &MarkArgs, ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
        with_resource_mut::<Marks, _>(ctx.world(), |marks| {
            let said = marks
                .steps
                .wrapping_mul(10)
                .wrapping_add(u64::from(args.digit));
            marks.order = marks
                .order
                .wrapping_mul(t3dd_base::mix::GAMMA)
                .wrapping_add(said);
        })?;
        Ok(NoResult::default())
    }

    /// What `rewind.mark.run` would change.
    #[plan]
    pub fn mark_plan(_args: &MarkArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }
}

/// Counts the step, makes an entity at each fourth one and destroys it two steps later.
#[system(
    module = "rewind",
    exclusive,
    predicted,
    touches(Speed),
    destroys_with(Speed)
)]
pub(super) fn march(world: &mut World) -> Result<(), EcsError> {
    let mut marks = world.resource_mut::<Marks>()?;
    marks.steps += 1;
    let steps = marks.steps;
    let gone = if steps % 4 == 2 {
        marks.last.take()
    } else {
        None
    };
    drop(marks);
    if let Some(gone) = gone {
        world.destroy_now(gone)?;
    }
    if steps % 4 == 0 {
        let speed = Speed(i64::try_from(steps).unwrap_or(0));
        let born = world.create_now(&mut ReflectedValues(&[(Speed::DECL, &speed)]))?;
        world.resource_mut::<Marks>()?.last = Some(born);
    }
    Ok(())
}

/// Moves every speed.
#[system(module = "rewind", always, predicted)]
pub(super) fn hasten(mut speeds: Query<'_, &mut Speed>) -> Result<(), EcsError> {
    speeds.for_each(|mut speed| speed.0 = speed.0.wrapping_mul(3).wrapping_add(1))
}

/// Writes a type not predicted, though predicted itself.
#[system(module = "rewind", always, predicted)]
fn leak(mut tags: Query<'_, &mut Tag>) -> Result<(), EcsError> {
    tags.for_each(|mut tag| tag.0 = tag.0.wrapping_add(1))
}

/// Writes a type predicted, though not predicted itself.
#[system(module = "rewind", always)]
pub(super) fn meddle(mut speeds: Query<'_, &mut Speed>) -> Result<(), EcsError> {
    speeds.for_each(|mut speed| speed.0 = speed.0.wrapping_add(1))
}

/// The modules the registry of these tests knows.
pub(super) static DIRECTORY: &[KnownModule] = &[
    KnownModule {
        name: ModuleName("rewind"),
        extra_domains: &[],
        hosts: HostSet::ALL,
    },
    KnownModule {
        name: ModuleName("frame"),
        extra_domains: &[],
        hosts: HostSet::ALL,
    },
];

/// Fixed (test): the digits of the actions of a test.
const DIGITS: u32 = 6;

pub(super) fn bench() -> Bench {
    bench_on(WORKERS)
}

/// The bench of these tests on `workers` workers of the frame; on none, the thread of the test plays
/// the steps itself.
pub(super) fn bench_on(workers: u32) -> Bench {
    let registry = commands_on(None, DIRECTORY, &[&actions::SET, &FRAME_SET, &SET]);
    Bench::played_by(workers, &FrameSettings::default(), registry)
}

/// A world of the types of the tests, of three entities.
pub(super) fn world() -> World {
    let mut types = TypeRegistry::new();
    types.declare(&TYPES);
    types.declare_resources(&STEP_RESOURCES);
    types.declare_resources(&RESOURCES);
    let mut world = world_of(&types, &t3dd_ecs::test_support::test_rules());
    let filled = world.insert_resource(Marks::default()).and_then(|()| {
        for speed in 1..=3 {
            world.create_now(&mut ReflectedValues(&[
                (Speed::DECL, &Speed(speed)),
                (Tag::DECL, &Tag(0)),
            ]))?;
        }
        Ok(())
    });
    if let Err(error) = filled {
        panic!("the world of the tests: {error}");
    }
    world
}

/// A paused track `name` of `systems`.
pub(super) fn track_of(bench: &mut Bench, name: &str, systems: &[StepSystem]) -> TrackId {
    bench
        .track_in(name, true, Service::Idle, systems, world())
        .0
}

/// A paused track `name` whose every system is predicted but the one that keeps it awake.
pub(super) fn track(bench: &mut Bench, name: &str) -> TrackId {
    let systems = [
        StepSystem::core(&AWAKE),
        StepSystem::core(&MARCH),
        StepSystem::core(&HASTEN),
    ];
    track_of(bench, name, &systems)
}

/// Calls `name` and gives its answer, which succeeded.
#[track_caller]
pub(super) fn done(bench: &mut Bench, track: TrackId, name: &str, args: &str) -> Box<Envelope> {
    let call = bench.call(track, name, args);
    let answer = bench.final_answer(call);
    assert_eq!(answer.status, Status::Done, "{answer:?}");
    answer
}

/// Calls `name` and gives its answer, whatever it says.
pub(super) fn asked(bench: &mut Bench, track: TrackId, name: &str, args: &str) -> Box<Envelope> {
    let call = bench.call(track, name, args);
    bench.final_answer(call)
}

/// Opens the window of `track`, by the rule of its settings.
pub(super) fn enable(bench: &mut Bench, track: TrackId) -> ResimEnableResult {
    result_of(&done(bench, track, FrameResimEnableCommand::NAME, "{}"))
}

/// Plays `steps` steps of a paused track.
pub(super) fn play(bench: &mut Bench, track: TrackId, steps: u64) {
    let args = format!("{{\"steps\":{steps}}}");
    done(bench, track, FrameStepCommand::NAME, &args);
}

/// Takes `track` back to the end of `tick`.
pub(super) fn restore(bench: &mut Bench, track: TrackId, tick: u64) -> RollbackRestoreResult {
    let args = format!("{{\"tick\":\"{tick}\"}}");
    result_of(&done(
        bench,
        track,
        FrameRollbackRestoreCommand::NAME,
        &args,
    ))
}

/// Gives `track` the game action `digit`, at its next step.
pub(super) fn mark(bench: &mut Bench, track: TrackId, digit: u32) {
    let _ = bench.call(track, "rewind.mark.run", &format!("{{\"digit\":{digit}}}"));
}

/// What the world of `track` holds of predicted: its marks and the print of its speeds. The number
/// of its last entity is left: a birth undone then played again takes a new generation at its index,
/// so that a handle kept from before never names it.
pub(super) fn held(bench: &mut Bench, track: TrackId) -> (Marks, ContentHash) {
    let world = &bench.rig.home_lot(track).world;
    let marks = match world.resource::<Marks>() {
        Ok(marks) => Marks {
            last: None,
            ..*marks
        },
        Err(error) => panic!("the marks: {error}"),
    };
    let mut out = [("", ContentHash::of(b""))];
    let named = ComponentFilter::Named(&["rewind.speed"]);
    match world.fingerprint_components(&named, IdentityKeys::Layout, &mut out) {
        Ok(print) => assert_eq!(print.written, 1),
        Err(error) => panic!("the speeds: {error}"),
    }
    let [(_, print)] = out;
    (marks, print)
}

/// The game of `track`: the steps it played, its game actions, its speeds in their order. The numbers
/// of its entities are left: a track that keeps its steps gives the number of an entity destroyed to
/// another later than a track that keeps none.
fn game(bench: &mut Bench, track: TrackId) -> (u64, u64, Vec<i64>) {
    let world = &mut bench.rig.home_lot(track).world;
    let marks = world.resource::<Marks>().map(|marks| *marks);
    let read = QueryState::<&Speed>::new(world.types()).and_then(|mut state| {
        let mut speeds = Vec::new();
        world
            .query(&mut state, WorldVersion(0))?
            .for_each(|speed| speeds.push(speed.0))?;
        speeds.sort_unstable();
        Ok((marks?, speeds))
    });
    match read {
        Ok((marks, speeds)) => (marks.steps, marks.order, speeds),
        Err(error) => panic!("the game: {error}"),
    }
}

/// The next step of `track`, and whether it is paused there.
pub(super) fn at(bench: &Bench, track: TrackId) -> (u64, bool) {
    let next = bench.rig.sim(track).clock.next_tick();
    (
        next.0,
        bench.state(track) == TrackState::Paused { at: next },
    )
}

/// The track goes back: its world, its clock and its journal at the step asked, the actions dated
/// later still to come; played again without an action, the same steps give the same world. Faults
/// caught: a clock left ahead, an action kept in the order past the step gone back to, a dated
/// action lost.
#[test]
fn rollback_restore_rewinds_clock_and_log() {
    within(|| {
        let mut bench = bench();
        let track = track(&mut bench, "l9.back");
        let (topics, mut sorter) = listen(bench.registry(), &[REWOUND.name], SourceId::live(5))
            .unwrap_or_else(|said| panic!("{said}"));
        play(&mut bench, track, 3);
        let opened = enable(&mut bench, track);
        assert_eq!((opened.window, opened.floor), (30, 2));
        for digit in 1..=DIGITS {
            mark(&mut bench, track, digit);
            play(&mut bench, track, 1);
        }
        let (from, _) = at(&bench, track);
        let before = held(&mut bench, track);
        play(&mut bench, track, 7);
        let after = held(&mut bench, track);
        assert_ne!(before, after);
        mark(&mut bench, track, 9);
        play(&mut bench, track, 3);
        let late = bench.call_at(
            track,
            "rewind.mark.run",
            r#"{"digit":5}"#,
            DateTarget::Tick(TickIndex(from + 12)),
        );
        let back = restore(&mut bench, track, from - 1);
        assert_eq!(back.next_tick, from);
        assert!(back.births_undone > 0 && back.restored > 0, "{back:?}");
        assert_eq!(at(&bench, track), (from, true));
        assert_eq!(held(&mut bench, track), before);
        let kept = bench
            .rig
            .home_lot(track)
            .boundary
            .play_log()
            .map(|log| (log.len(), log.branch()));
        let digits = usize::try_from(DIGITS).unwrap_or(0);
        let branch = (TickIndex(from - 1), TickIndex(from + 9));
        assert_eq!(kept, Some((digits, Some(branch))));
        // The same steps again, without an action: the same world.
        play(&mut bench, track, 7);
        assert_eq!(held(&mut bench, track), after);
        let order = held(&mut bench, track).0.order;
        play(&mut bench, track, 6);
        assert_ne!(held(&mut bench, track).0.order, order, "the dated action");
        assert_eq!(bench.final_answer(late).status, Status::Done);
        bench.registry().sort_events(&mut sorter);
        let said = bench.registry().read_events(&topics, 0, usize::MAX).events;
        let said: Vec<_> = said.iter().map(|event| event.payload[1]).collect();
        assert_eq!(said, [from - 1]);
    });
}

/// Gone back over births and deaths, the entities are those of the step, at each step of the
/// window. Fault caught: an entity born after the step that stays.
#[test]
fn rewind_all_scope_restores_births_and_deaths() {
    within(|| {
        let mut bench = bench();
        let track = track(&mut bench, "l9.births");
        enable(&mut bench, track);
        let mut each = Vec::new();
        for _ in 0..20 {
            play(&mut bench, track, 1);
            each.push((at(&bench, track).0, held(&mut bench, track)));
        }
        let mut undone = (0, 0);
        while let Some((next, was)) = each.pop() {
            let back = restore(&mut bench, track, next - 1);
            undone.0 += back.births_undone;
            undone.1 += back.deaths_undone;
            assert_eq!(held(&mut bench, track), was, "step {next}");
        }
        assert!(undone.0 > 0 && undone.1 > 0, "{undone:?}");
    });
}

/// A track that plays goes back at a boundary where game actions wait: they do not reach the world
/// gone back to, and the track plays on. Fault caught: an action of the step left applied to the
/// step gone back to, or lost for the branch.
#[test]
fn an_action_of_the_boundary_of_the_going_back_goes_with_it() {
    within(|| {
        let mut bench = bench();
        let track = track(&mut bench, "l9.boundary");
        enable(&mut bench, track);
        play(&mut bench, track, 12);
        let to = at(&bench, track).0 - 5;
        let marks = held(&mut bench, track).0;
        let resume = bench.call(track, t3dd_frame::commands::FrameResumeCommand::NAME, "{}");
        assert_eq!(bench.final_answer(resume).status, Status::Done);
        let args = format!("{{\"tick\":\"{to}\"}}");
        let back = bench.call(track, FrameRollbackRestoreCommand::NAME, &args);
        mark(&mut bench, track, 7);
        assert_eq!(bench.final_answer(back).status, Status::Done);
        bench.steps_of_time(3);
        let pause = bench.call(track, FramePauseCommand::NAME, "{}");
        let at = paused_at(&bench.final_answer(pause));
        let now = held(&mut bench, track).0;
        // A step of this world is one more in its marks: it played every one since.
        assert_eq!(now.steps, at, "{marks:?}");
        assert_eq!(now.order, 0, "the action stayed");
        // The branch brings it back: applied at the step that opens where the branch was left.
        let replay = bench.call(track, FrameRollbackReplayCommand::NAME, "{}");
        assert_eq!(bench.final_answer(replay).status, Status::Done);
        play(&mut bench, track, 1);
        assert_ne!(held(&mut bench, track).0.order, 0, "the action is lost");
    });
}

/// A batch of a service is never undone: the track does not go back past it.
#[test]
fn rewind_before_load_refused() {
    within(|| {
        let mut bench = bench();
        let track = track(&mut bench, "l9.load");
        enable(&mut bench, track);
        play(&mut bench, track, 4);
        let world = &mut bench.rig.home_lot(track).world;
        let loaded = || -> Result<(), EcsError> {
            let speed = world
                .types()
                .key_of::<Speed>()
                .ok_or(EcsError::UnknownType)?;
            let mut batch = CreationBatch::new(world.types());
            let section = batch.section(&[speed])?;
            batch.column(section, speed)?.push_reflected(&Speed(40))?;
            batch.group(&[(section, 0, 1)])?;
            let owner = ModuleName("scene");
            world.apply_creation_batch(&mut batch, BatchOrigin::Service { owner })?;
            Ok(())
        };
        if let Err(error) = { loaded }() {
            panic!("the batch: {error}");
        }
        play(&mut bench, track, 3);
        let answer = asked(
            &mut bench,
            track,
            FrameRollbackRestoreCommand::NAME,
            r#"{"tick":"1"}"#,
        );
        assert_failed(&answer, t3dd_ecs::codes::ROLLBACK_BEFORE_LOAD);
        // Nothing moved.
        assert_eq!(at(&bench, track), (7, true));
        restore(&mut bench, track, 5);
    });
}

/// The steps a track does not keep, and those it has not played, are refused; so is every step of a
/// track that keeps none.
#[test]
fn a_step_not_kept_is_refused() {
    within(|| {
        let mut bench = bench();
        let track = track(&mut bench, "l9.refused");
        play(&mut bench, track, 2);
        let name = FrameRollbackRestoreCommand::NAME;
        let answer = asked(&mut bench, track, name, r#"{"tick":"1"}"#);
        assert_failed(&answer, codes::NO_ROLLBACK_WINDOW);
        enable(&mut bench, track);
        play(&mut bench, track, 2);
        let answer = asked(&mut bench, track, name, r#"{"tick":"0"}"#);
        assert_failed(&answer, t3dd_ecs::codes::ROLLBACK_TOO_OLD);
        let answer = asked(&mut bench, track, name, r#"{"tick":"4"}"#);
        assert_failed(&answer, t3dd_command::codes::INVALID_ARGUMENTS);
        assert_eq!(at(&bench, track), (4, true));
        assert_eq!(restore(&mut bench, track, 3).next_tick, 4);
    });
}

/// A track made predicting, then given back what it was, plays the same game as one never asked;
/// asked twice, nothing changes. Fault caught: a photo that writes what it reads.
#[test]
fn resim_enable_changes_nothing() {
    within(|| {
        let mut bench = bench();
        let plain = track(&mut bench, "l9.plain");
        let predicting = track(&mut bench, "l9.predicting");
        let (topics, mut sorter) =
            listen(&bench.status, &[TRACK_ROLE_CHANGED.name], SourceId::live(6))
                .unwrap_or_else(|said| panic!("{said}"));
        enable(&mut bench, predicting);
        assert_eq!(
            bench.rig.sim(predicting).role,
            TrackRole::Predicting { authority: None }
        );
        let again = asked(&mut bench, predicting, FrameResimEnableCommand::NAME, "{}");
        assert_eq!(again.status, Status::Unchanged, "{again:?}");
        for turn in 0..40 {
            for track in [plain, predicting] {
                mark(&mut bench, track, turn % 10);
                play(&mut bench, track, 3);
            }
        }
        assert_eq!(game(&mut bench, plain), game(&mut bench, predicting));
        done(&mut bench, predicting, FrameResimDisableCommand::NAME, "{}");
        assert_eq!(bench.rig.sim(predicting).role, TrackRole::Authority);
        assert_eq!(
            bench.rig.home_lot(predicting).world.rollback_status().bytes,
            0
        );
        let again = asked(&mut bench, predicting, FrameResimDisableCommand::NAME, "{}");
        assert_eq!(again.status, Status::Unchanged, "{again:?}");
        for track in [plain, predicting] {
            play(&mut bench, track, 9);
        }
        assert_eq!(game(&mut bench, plain), game(&mut bench, predicting));
        bench.status.sort_events(&mut sorter);
        let said = bench.status.read_events(&topics, 0, usize::MAX).events;
        let said: Vec<_> = said.iter().map(|event| event.payload[1]).collect();
        assert_eq!(said, [2, 0], "predicting, then authority");
    });
}

/// A world that declares nothing predicted keeps no step.
#[test]
fn resim_enable_refused_without_predicted_types() {
    within(|| {
        let mut bench = {
            let sets = [&super::tally::calls::SET, &FRAME_SET, &SET];
            let registry = commands_on(None, super::bench::DIRECTORY, &sets);
            Bench::played_by(WORKERS, &FrameSettings::default(), registry)
        };
        let track = bench.track("l9.nothing", true);
        let answer = asked(&mut bench, track, FrameResimEnableCommand::NAME, "{}");
        assert_failed(&answer, codes::RESIM_NOTHING_TO_TRACK);
        assert_eq!(bench.rig.sim(track).role, TrackRole::Authority);
    });
}

/// A track of a group never goes back alone.
#[test]
fn resim_enable_refused_in_group() {
    within(|| {
        let mut bench = bench();
        let one = track(&mut bench, "l9.one");
        let two = track(&mut bench, "l9.two");
        let group = t3dd_frame::track::TrackGroup {
            tracks: t3dd_collections::InlineVec::from_slice(&[one, two])
                .unwrap_or_else(|| panic!("two tracks")),
            check: None,
        };
        if let Err(error) = bench.rig.conductor.form_group(group) {
            panic!("the group forms: {error}");
        }
        for (name, args) in [
            (FrameResimEnableCommand::NAME, "{}"),
            (FrameRollbackRestoreCommand::NAME, r#"{"tick":"0"}"#),
        ] {
            let answer = asked(&mut bench, one, name, args);
            assert_failed(&answer, codes::RESIM_IN_GROUP);
        }
    });
}

/// The scope of every entity is refused while `systems` holds one that breaks its rule; the scope of
/// the marked ones is not.
#[track_caller]
fn assert_rule_broken(name: &str, system: StepSystem) {
    let mut bench = bench();
    let track = track_of(&mut bench, name, &[StepSystem::core(&AWAKE), system]);
    let answer = asked(&mut bench, track, FrameResimEnableCommand::NAME, "{}");
    assert_failed(&answer, codes::RESIM_UNPREDICTED_WRITER);
    assert_eq!(bench.rig.home_lot(track).world.rollback_window(), 0);
    let marked = r#"{"scope":"marked"}"#;
    done(&mut bench, track, FrameResimEnableCommand::NAME, marked);
}

#[test]
fn resim_rejects_unpredicted_structural_writer() {
    within(|| assert_rule_broken("l9.meddle", StepSystem::core(&MEDDLE)));
}

#[test]
fn resim_rejects_predicted_writer_of_local_type() {
    within(|| assert_rule_broken("l9.leak", StepSystem::core(&LEAK)));
}

/// The bound of the memory is one for the process: each track that predicts holds to an equal part,
/// counted again when one begins or ends.
#[test]
fn rollback_share_split_between_predicting_tracks() {
    within(|| {
        let mut bench = bench();
        let one = track(&mut bench, "l9.share.one");
        let two = track(&mut bench, "l9.share.two");
        let share = |bench: &mut Bench, track| {
            play(bench, track, 1);
            bench
                .rig
                .home_lot(track)
                .world
                .rollback_status()
                .share_bytes
        };
        enable(&mut bench, one);
        let whole = share(&mut bench, one);
        enable(&mut bench, two);
        for track in [one, two] {
            assert_eq!(share(&mut bench, track), whole / 2);
        }
        done(&mut bench, one, FrameResimDisableCommand::NAME, "{}");
        assert_eq!(share(&mut bench, two), whole);
    });
}
