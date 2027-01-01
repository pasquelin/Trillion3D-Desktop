//! The effects of a track that predicts, as a module that plays them hears them: each once, however
//! often its step was played.

use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use t3dd_base::TrackId;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_ecs::{
    EcsError, Event, EventInbox, Resource, ResourceRead, ResourceSet, TypeRegistry, World, system,
};
use t3dd_frame::clock::SimClock;
use t3dd_frame::effects::{EffectBook, EffectOutbox, EffectTold};
use t3dd_frame::resim::commands::{
    FrameResimDisableCommand, FrameResimRunCommand, FrameResimStatusCommand, ResimStatusResult,
};
use t3dd_frame::step::{STEP_RESOURCES, StepSystem};
use t3dd_reflect::Reflect;

use super::bench::{AWAKE, Bench, Service, result_of};
use super::rewind::{MARCH, Marks, TYPES, at, bench, done, enable, play};
use crate::l2_common::{within, world_of};

/// A spark: whether it is of every step, or of the steps of one side of the switch.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default, Reflect, Event)]
#[reflect(name = "rewind.sparked")]
#[event(presentation)]
struct Spark(u32);

static RESOURCES: ResourceSet = ResourceSet {
    module: "rewind",
    resources: &[Marks::DECL],
    events: &[Spark::DECL],
};

/// What a correction changes: the steps played while it is on send another spark.
static SWITCH: AtomicBool = AtomicBool::new(false);

/// What was heard of a spark: whether it plays, the step it is of, the spark and how late it came; a
/// cancelled one is named by what was heard when it played.
type Said = (bool, u64, u32, u64);

/// What the module heard, in its order, with the name of each spark played.
static HEARD: Mutex<Vec<(Said, u64)>> = Mutex::new(Vec::new());

/// Sends the spark of every step, then the one of the side of the switch.
#[system(module = "rewind", always, predicted, after = "rewind.march")]
fn spark(mut sparks: EffectOutbox<'_, '_, Spark>) {
    sparks.emit(1, Spark(1));
    let side = if SWITCH.load(Ordering::Relaxed) { 3 } else { 2 };
    sparks.emit(u64::from(side), Spark(side));
}

/// The module that plays the sparks.
#[system(module = "rewind", always, after = "rewind.spark")]
fn hear(
    clock: ResourceRead<'_, SimClock>,
    book: ResourceRead<'_, EffectBook>,
    mut inbox: EventInbox<'_, Spark>,
) -> Result<(), EcsError> {
    let mut heard = HEARD.locked();
    book.read(clock.tick, &mut inbox, |told| match told {
        EffectTold::Play { id, value, late_by } => {
            heard.push(((true, id.step.0, value.0, late_by), id.key));
        }
        EffectTold::Cancel { id, .. } => {
            let played = heard
                .iter()
                .find(|((_, step, ..), key)| *key == id.key && *step == id.step.0);
            let spark = played.map_or(0, |((_, _, spark, _), _)| *spark);
            heard.push(((false, id.step.0, spark, 0), id.key));
        }
    })?;
    Ok(())
}

/// A paused track of those systems.
fn sparkling(bench: &mut Bench) -> TrackId {
    let mut types = TypeRegistry::new();
    types.declare(&TYPES);
    types.declare_resources(&STEP_RESOURCES);
    types.declare_resources(&RESOURCES);
    let mut world: World = world_of(&types, &t3dd_ecs::test_support::test_rules());
    let filled = world
        .insert_resource(Marks::default())
        .and_then(|()| EffectBook::follow::<Spark>(&mut world));
    if let Err(error) = filled {
        panic!("the world of the sparks: {error}");
    }
    let systems = [
        StepSystem::core(&AWAKE),
        StepSystem::core(&MARCH),
        StepSystem::core(&SPARK),
        StepSystem::core(&HEAR),
    ];
    bench
        .track_in("l9.sparks", true, Service::Idle, &systems, world)
        .0
}

/// What was heard since the last look.
fn heard() -> Vec<Said> {
    HEARD.locked().iter().map(|(said, _)| *said).collect()
}

/// A step played again sends nothing twice: the sparks it sent are left, the one a correction made
/// appear comes late, the one it took away is cancelled, and one too old is dropped and counted.
/// Every step is heard once around the opening and the closing of the window. Faults caught: a key
/// that changes when its step is played again, a spark of the step of the opening heard twice or
/// never, a correction told in the steps played again, where nobody hears it.
#[test]
fn an_effect_is_played_once_and_a_correction_is_told() {
    within(|| {
        let mut bench = bench();
        let track = sparkling(&mut bench);
        play(&mut bench, track, 3);
        enable(&mut bench, track);
        play(&mut bench, track, 17);
        let (next, _) = at(&bench, track);
        let run = |bench: &mut Bench, back: u64| {
            let args = format!("{{\"from_tick\":\"{}\"}}", next - back);
            done(bench, track, FrameResimRunCommand::NAME, &args);
        };
        // The same steps: nothing is told of them.
        run(&mut bench, 6);
        play(&mut bench, track, 1);
        let mut first = heard();
        first.sort_unstable();
        let last = first.last().map_or(0, |said| said.1);
        let expected: Vec<Said> = (first[0].1..=last)
            .flat_map(|step| [1, 2].map(|spark| (true, step, spark, 0)))
            .collect();
        assert_eq!(first, expected, "each step once");
        // Another side: three steps near, then steps of which the oldest are past the bound.
        SWITCH.store(true, Ordering::Relaxed);
        let before = heard().len();
        run(&mut bench, 4);
        play(&mut bench, track, 1);
        let told = heard().split_off(before);
        let corrected: Vec<Said> = told
            .iter()
            .filter(|said| said.1 < next && (!said.0 || said.3 > 0 || said.2 == 3))
            .copied()
            .collect();
        for step in next - 3..next {
            assert!(corrected.contains(&(false, step, 2, 0)), "{step}: {told:?}");
            assert!(
                corrected
                    .iter()
                    .any(|said| said.0 && said.1 == step && said.2 == 3 && said.3 > 0),
                "{step}: {told:?}"
            );
        }
        assert!(
            !told
                .iter()
                .any(|said| said.0 && said.1 < next && said.2 == 1),
            "{told:?}"
        );
        run(&mut bench, 16);
        let status: ResimStatusResult = result_of(&done(
            &mut bench,
            track,
            FrameResimStatusCommand::NAME,
            "{}",
        ));
        play(&mut bench, track, 1);
        let status_after: ResimStatusResult = result_of(&done(
            &mut bench,
            track,
            FrameResimStatusCommand::NAME,
            "{}",
        ));
        assert!(
            status_after.effects_dropped > 0
                && status.effects_dropped <= status_after.effects_dropped,
            "{status:?} {status_after:?}"
        );
        // Closed, the module hears its inbox again: each step once.
        let before = heard().len();
        done(&mut bench, track, FrameResimDisableCommand::NAME, "{}");
        play(&mut bench, track, 4);
        let mut after: Vec<u64> = heard()
            .split_off(before)
            .iter()
            .filter(|said| said.2 == 1)
            .map(|said| said.1)
            .collect();
        after.sort_unstable();
        let steps: Vec<u64> = (after[0]..).take(after.len()).collect();
        assert!(after == steps && steps.len() >= 3, "{after:?}");
    });
}
