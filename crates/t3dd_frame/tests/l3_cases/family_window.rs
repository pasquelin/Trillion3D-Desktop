//! The share of a node of a family is a window of the rows of its first query
//! (`docs/specs/P1-coeur-du-moteur/096-boucle-d-image-noeud-parallele/001-boucle-d-image-noeud-parallele.md`):
//! the rows served follow the world and the quota, never the cut of the node nor its workers;
//! each share served once, from where the step before stopped; the passes of a step on the same
//! rows; a change waits for its window; what a family `predicted` may do.

use std::sync::Mutex;

use t3dd_base::TickIndex;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_ecs::query::{QueryState, RowsChanged};
use t3dd_ecs::{DeferredWriter, EcsError, Query, World, system};
use t3dd_frame::family::{FamilyCadence, StepQuota};
use t3dd_frame::step::{StepSystem, StepTarget, StepTemplate};
use t3dd_frame::track::{ReplayedValues, StepValue};

use super::family::{add_marks, count, family, track_in};
use super::trial::{Mark, play, trial_world, trial_world_with_l1d};
use crate::l2_common::within;

/// What one call of a system of these tests was given: the name of its system, the step, the
/// pass, the units of its node, and the values of the marks its walk gave it.
#[derive(Clone, PartialEq, Eq, Debug)]
struct Call {
    name: &'static str,
    tick: u64,
    pass: u32,
    units: u32,
    values: Vec<u64>,
}

/// The calls of every system of these tests: each test reads those of its own.
static CALLS: Mutex<Vec<Call>> = Mutex::new(Vec::new());

/// Notes the call of `name`, which walked `values`, and reports them served.
fn note(name: &'static str, quota: &StepQuota<'_>, values: Vec<u64>) {
    quota.served(t3dd_base::saturated_u32(values.len()));
    CALLS.locked().push(Call {
        name,
        tick: quota.tick().0,
        pass: quota.pass(),
        units: quota.units(),
        values,
    });
}

/// Takes the calls of the systems whose name starts with `prefix`, in their order.
fn take_calls(prefix: &str) -> Vec<Call> {
    let mut calls = CALLS.locked();
    let (own, others) = core::mem::take(&mut *calls)
        .into_iter()
        .partition(|call| call.name.starts_with(prefix));
    *calls = others;
    own
}

/// The values the calls of `name` at the step `tick` and the pass `pass` were given, sorted,
/// none twice.
fn served(calls: &[Call], name: &str, tick: u64, pass: u32) -> Vec<u64> {
    let mut values: Vec<u64> = calls
        .iter()
        .filter(|call| (call.name, call.tick, call.pass) == (name, tick, pass))
        .flat_map(|call| call.values.iter().copied())
        .collect();
    values.sort_unstable();
    assert!(
        values.windows(2).all(|pair| pair[0] < pair[1]),
        "{name}, step {tick}: a row served twice"
    );
    values
}

/// The values of the window of `len` rows from `start` among `rows` marks, whose values are
/// their ranks: counted here, apart from the engine, sorted.
fn window(start: u64, len: u64, rows: u64) -> Vec<u64> {
    let mut values: Vec<u64> = (0..len.min(rows)).map(|at| (start + at) % rows).collect();
    values.sort_unstable();
    values
}

/// The values a query gave, chunk by chunk.
macro_rules! values_of {
    ($marks:ident) => {{
        let mut values = Vec::new();
        $marks.for_each(|mark| values.push(mark.value))?;
        values
    }};
}

/// Two members of one family; the second records changes of structure, so that a node cut
/// calls it once per block.
#[system(module = "trial", family = "trial_window")]
fn window_a(quota: StepQuota<'_>, mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    note("window.a", &quota, values_of!(marks));
    Ok(())
}

#[system(module = "trial", family = "trial_window")]
fn window_b(
    mut marks: Query<'_, &Mark>,
    _deferred: &mut DeferredWriter<'_>,
    quota: StepQuota<'_>,
) -> Result<(), EcsError> {
    note("window.b", &quota, values_of!(marks));
    Ok(())
}

#[system(module = "trial", family = "trial_cut")]
fn cut(quota: StepQuota<'_>, mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    note("cut", &quota, values_of!(marks));
    Ok(())
}

#[system(module = "trial", family = "trial_fewer")]
fn fewer(quota: StepQuota<'_>, mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    note("fewer", &quota, values_of!(marks));
    Ok(())
}

#[system(module = "trial", family = "trial_repeat")]
fn repeat(quota: StepQuota<'_>, mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    note("repeat", &quota, values_of!(marks));
    Ok(())
}

#[system(module = "trial", family = "trial_changed")]
fn changed(
    quota: StepQuota<'_>,
    mut marks: Query<'_, &Mark, RowsChanged<Mark>>,
) -> Result<(), EcsError> {
    note("changed", &quota, values_of!(marks));
    Ok(())
}

/// A member `predicted` whose query reads.
#[system(module = "trial", family = "trial_foretold", predicted)]
fn foretold(quota: StepQuota<'_>, mut marks: Query<'_, &Mark>) -> Result<(), EcsError> {
    note("foretold", &quota, values_of!(marks));
    Ok(())
}

/// A member `predicted` without a query.
#[system(module = "trial", family = "trial_foretold", predicted)]
fn foretold_alone(quota: StepQuota<'_>) {
    note("foretold.alone", &quota, Vec::new());
}

/// A member `predicted` whose first query writes: refused.
#[system(module = "trial", family = "trial_foretold", predicted)]
fn foretold_writer(quota: StepQuota<'_>, mut marks: Query<'_, &mut Mark>) -> Result<(), EcsError> {
    marks.for_each(|mut mark| mark.value += 1)?;
    quota.served(1);
    Ok(())
}

/// Gives `world` the quotas `quotas` of its one family, each from its step.
fn impose(world: &mut World, quotas: &[(u64, u32)]) {
    let mut values = ReplayedValues::with_capacity(quotas.len());
    for &(tick, quota) in quotas {
        let value = StepValue::Quota {
            family: 0,
            quota: Some(quota),
        };
        assert!(
            values.push(TickIndex(tick), value).is_ok(),
            "the values have room"
        );
    }
    if let Err(error) = world.insert_resource(values) {
        panic!("the values enter the world: {error}");
    }
}

/// The workers of frame and the first level of cache, in bytes, which sizes the blocks of a
/// query: one and four workers, big blocks and small ones.
const MACHINES: [(u32, u32); 4] = [
    (1, 128 * 1024),
    (4, 128 * 1024),
    (1, 4 * 1024),
    (4, 4 * 1024),
];

/// Fixed (test): the marks of the world, many blocks of a query, and those added in the course
/// of the run.
const MARKS: u64 = 20_000;
const MARKS_ADDED: u64 = 777;

/// Fixed (test): the step the marks are added before, and the steps played.
const ADDED_AT: u64 = 6;
const STEPS: u64 = 12;

/// Fixed (test): the quotas imposed, from their step: a share inside a block, across blocks, of
/// more than the rows, and uneven between the two members.
const QUOTAS: [(u64, u32); 4] = [(0, 9_001), (3, 31), (4, 50_000), (5, 13_337)];

#[test]
fn family_window_same_rows_any_cut_and_workers() {
    within(|| {
        for (workers, l1d) in MACHINES {
            let machine = format!("{workers} workers, {l1d} bytes");
            let mut world = trial_world_with_l1d(l1d);
            impose(&mut world, &QUOTAS);
            let systems = [&WINDOW_A, &WINDOW_B].map(StepSystem::core);
            let declared = family("trial_window", FamilyCadence::EveryStep, None);
            let (mut rig, track) = track_in(workers, &systems, declared, world);
            add_marks(&mut rig, track, 0..MARKS);
            let start = rig.conductor.time();
            play(&mut rig, start, 0..ADDED_AT);
            add_marks(&mut rig, track, MARKS..MARKS + MARKS_ADDED);
            play(&mut rig, start, ADDED_AT..STEPS);
            let calls = take_calls("window.");
            // Every machine is held to one model, counted apart: the same rows on each.
            for (member, name) in [(0, "window.a"), (1, "window.b")] {
                let mut cursor = 0;
                for tick in 0..STEPS {
                    let quota = QUOTAS
                        .iter()
                        .rev()
                        .find(|(from, _)| *from <= tick)
                        .map_or(0, |(_, quota)| u64::from(*quota));
                    let share = quota / 2 + u64::from(member < quota % 2);
                    let rows = if tick < ADDED_AT {
                        MARKS
                    } else {
                        MARKS + MARKS_ADDED
                    };
                    assert_eq!(
                        served(&calls, name, tick, 0),
                        window(cursor, share, rows),
                        "{name}, step {tick}, {machine}"
                    );
                    cursor = (cursor + share.min(rows)) % rows;
                }
            }
            // The node is cut: the member that records changes is called block by block.
            let blocks = calls
                .iter()
                .filter(|call| (call.name, call.tick) == ("window.b", 4))
                .count();
            assert!(blocks > 1, "one call of the whole window, {machine}");
        }
    });
}

#[test]
fn family_share_served_once_whatever_the_cut() {
    within(|| {
        for (workers, l1d) in MACHINES {
            let machine = format!("{workers} workers, {l1d} bytes");
            let (mut rig, track) = track_in(
                workers,
                &[StepSystem::core(&CUT)],
                family("trial_cut", FamilyCadence::EveryStep, None),
                trial_world_with_l1d(l1d),
            );
            add_marks(&mut rig, track, 0..MARKS);
            let start = rig.conductor.time();
            play(&mut rig, start, 0..6);
            let calls = take_calls("cut");
            // The quota its regulator computes, whatever it is: the tasks of a step serve the
            // share of the node once between them, from where the step before stopped.
            let mut cursor = 0;
            for tick in 0..6 {
                let units = calls
                    .iter()
                    .find(|call| call.tick == tick)
                    .map(|call| u64::from(call.units));
                let Some(units) = units else {
                    panic!("step {tick} served nothing, {machine}");
                };
                assert_eq!(
                    served(&calls, "cut", tick, 0),
                    window(cursor, units, MARKS),
                    "step {tick}, {machine}"
                );
                cursor = (cursor + units.min(MARKS)) % MARKS;
            }
        }
    });
}

#[test]
fn rows_destroyed_leave_the_same_windows_on_any_machine() {
    within(|| {
        let share = 9_001;
        let left: Vec<u64> = (0..MARKS).filter(|value| value % 3 != 0).collect();
        let mut first = None;
        for (workers, l1d) in MACHINES {
            let machine = format!("{workers} workers, {l1d} bytes");
            let mut world = trial_world_with_l1d(l1d);
            impose(&mut world, &[(0, share)]);
            let (mut rig, track) = track_in(
                workers,
                &[StepSystem::core(&FEWER)],
                family("trial_fewer", FamilyCadence::EveryStep, None),
                world,
            );
            let made = add_marks(&mut rig, track, 0..MARKS);
            let start = rig.conductor.time();
            // The cursor is past the rows there are once one mark in three is destroyed.
            play(&mut rig, start, 0..2);
            let lot = rig.home_lot(track);
            for entity in made.into_iter().step_by(3) {
                assert_eq!(lot.world.destroy_now(entity), Ok(()));
            }
            play(&mut rig, start, 2..5);
            let calls = take_calls("fewer");
            let steps: Vec<Vec<u64>> = (2..5)
                .map(|tick| served(&calls, "fewer", tick, 0))
                .collect();
            for rows in &steps {
                assert_eq!(t3dd_base::saturated_u32(rows.len()), share, "{machine}");
            }
            // Two windows hold more than the rows left: each was served, and no other.
            let mut all = steps[..2].concat();
            all.sort_unstable();
            all.dedup();
            assert_eq!(all, left, "{machine}");
            assert_eq!(
                first.get_or_insert_with(|| steps.clone()),
                &steps,
                "{machine}"
            );
        }
    });
}

#[test]
fn passes_of_a_step_serve_the_same_rows() {
    within(|| {
        // Eleven units over three passes: four, four and three; every pass serves three rows.
        let mut world = trial_world();
        impose(&mut world, &[(0, 11)]);
        let (mut rig, track) = track_in(
            2,
            &[StepSystem::core(&REPEAT)],
            family("trial_repeat", FamilyCadence::SubSteps(count(3)), None),
            world,
        );
        add_marks(&mut rig, track, 0..10);
        let start = rig.conductor.time();
        play(&mut rig, start, 0..5);
        let calls = take_calls("repeat");
        for tick in 0..5 {
            for pass in 0..3 {
                assert_eq!(
                    served(&calls, "repeat", tick, pass),
                    window(tick * 3, 3, 10),
                    "step {tick}, pass {pass}"
                );
            }
        }
        assert!(calls.iter().all(|call| call.units == 3), "{calls:?}");
    });
}

#[test]
fn a_change_out_of_the_window_waits_for_its_window() {
    within(|| {
        let mut world = trial_world();
        impose(&mut world, &[(0, 10)]);
        let (mut rig, track) = track_in(
            2,
            &[StepSystem::core(&CHANGED)],
            family("trial_changed", FamilyCadence::EveryStep, None),
            world,
        );
        // Ten steps to the lap. Marks far enough apart to be in chunks of their own would not
        // change the test: a chunk marked whole gives the rows of the window it holds.
        add_marks(&mut rig, track, 0..100);
        let start = rig.conductor.time();
        play(&mut rig, start, 0..10);
        let calls = take_calls("changed");
        for tick in 0..10 {
            assert_eq!(
                served(&calls, "changed", tick, 0),
                window(tick * 10, 10, 100)
            );
        }
        // A lap where nothing changed serves nothing.
        play(&mut rig, start, 10..20);
        let calls = take_calls("changed");
        assert!(calls.iter().all(|call| call.values.is_empty()), "{calls:?}");
        // The mark of the rank 55 changes: out of the windows of the five steps after, seen by
        // the sixth.
        let world = &mut rig.home_lot(track).world;
        let since = world.version();
        let wrote = QueryState::<&mut Mark>::new(world.types()).and_then(|mut state| {
            world.query(&mut state, since)?.for_each(|mut mark| {
                if mark.value == 55 {
                    mark.value = 1_055;
                }
            })
        });
        assert_eq!(wrote, Ok(()));
        play(&mut rig, start, 20..30);
        let calls = take_calls("changed");
        assert!(
            served(&calls, "changed", 25, 0).contains(&1_055),
            "the change was lost: {calls:?}"
        );
    });
}

#[test]
fn a_predicted_family_keeps_every_row_and_never_writes_by_rank() {
    within(|| {
        // Its cursor is its module's, put back by a going back of the world: one call, every
        // row, the share of the node in its units.
        let mut world = trial_world_with_l1d(4 * 1024);
        impose(&mut world, &[(0, 9)]);
        let systems = [&FORETOLD, &FORETOLD_ALONE].map(StepSystem::core);
        let declared = || family("trial_foretold", FamilyCadence::EveryStep, None);
        let (mut rig, track) = track_in(4, &systems, declared(), world);
        add_marks(&mut rig, track, 0..MARKS);
        let start = rig.conductor.time();
        play(&mut rig, start, 0..2);
        let calls = take_calls("foretold");
        assert_eq!(calls.len(), 4, "one call of each at each step");
        for tick in 0..2 {
            assert_eq!(served(&calls, "foretold", tick, 0), window(0, MARKS, MARKS));
        }
        for call in &calls {
            let share = if call.name == "foretold" { 5 } else { 4 };
            assert_eq!(call.units, share, "{}", call.name);
        }
        // One that writes its first query is refused, its reason said, in a world that has the
        // authority as in any other.
        let world = trial_world();
        let refused = StepTemplate::ordinary().with_families(declared()).assemble(
            &StepTarget::of(&world),
            &[StepSystem::core(&FORETOLD_WRITER)],
        );
        match refused {
            Ok(_) => panic!("a predicted writer took a share of rows"),
            Err(error) => assert!(
                error
                    .to_string()
                    .contains("`predicted` whose first query writes"),
                "{error}"
            ),
        }
    });
}
