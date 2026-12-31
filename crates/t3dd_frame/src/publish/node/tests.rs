//! The publication in the graph of a step, on the test's thread (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md` §3.7,
//! §3.9, §12): what a step publishes, by how many parts, with which flags, under which
//! settings, and at what cost; the graph runs where the allocations are counted.

use core::sync::atomic::Ordering;
use std::collections::BTreeSet;
use std::sync::Arc;
use t3dd_base::test_support::Outcome;

use crate::clock::SimInstant;
use t3dd_base::{TickIndex, TrackId};
use t3dd_ecs::change::{VersionRange, WorldVersion};
use t3dd_ecs::query::QueryState;
use t3dd_ecs::settings::EcsSpatialSettings;
use t3dd_ecs::spatial::{GlobalPlacement, ParentLink, Placement, SPATIAL_RESOURCES, SPATIAL_TYPES};
use t3dd_ecs::{
    Component, EcsError, EntityHandle, FrozenTypes, ReflectedValues, SameBits, TypeRegistry, World,
};
use t3dd_math::{Quat, Vec3, WorldPosition};
use t3dd_settings::{DeclIndex, PublishTarget, PublishedCopies, SettingValue, SettingsVersion};
use t3dd_tasks::{GraphSlot, PlanInput, RunInput, RunOutcome, VersionBase};

use super::{Publication, PublishCursor, PublishFeed, PublishNode, PublishReserves};
use crate::conductor::TrackLot;
use crate::publish::channel::KeptLane;
use crate::publish::{
    CpuInterpolated, DISPLAY_SET_TYPES, GoneLanes, LatePresented, TransformRecord, flags,
};
use crate::ring::FrameSlot;
use crate::settings::FramePublishSettings;
use crate::step::tests::settings::TrialSettings;
use crate::step::tests::{
    TestScheduler, arm, commands, counted_rounds, lot_in, one_step, play, scheduler, step_lot,
};
use crate::step::{
    PublishPolicy, STEP_RESOURCES, StepSystem, StepTarget, StepTemplate, StepVariant,
};

/// The motion of the tests, shared with the tests of integration.
#[path = "drift.rs"]
mod drift;

use drift::{DRIFT, DRIFT_TYPES, Drift};

/// A cache of first level small enough that a few hundred entities fill several blocks.
const SMALL_L1D: u32 = 4 * 1024;

/// The entities of the scenes of the tests.
const ENTITIES: u32 = 600;

/// A world of the placement, the display sets, the drift and the resources of the step, whose
/// blocks are sized for a cache of `l1d` bytes, that keeps its hierarchy, at its first version.
fn world(l1d: u32) -> Outcome<World> {
    world_with(l1d, true)
}

/// The same, with the resources of the step (its clock among them) only when `step` says so.
fn world_with(l1d: u32, step: bool) -> Outcome<World> {
    Ok(World::new(
        &freeze(step)?,
        &t3dd_ecs::test_support::test_rules_with_l1d(l1d),
    )?)
}

/// A freeze of the placement, the display sets, the drift, and the resources of the step when
/// `step` says so: each call gives another freeze.
fn freeze(step: bool) -> Outcome<FrozenTypes> {
    let mut types = TypeRegistry::new();
    types.declare(&SPATIAL_TYPES);
    types.declare_resources(&SPATIAL_RESOURCES);
    types.declare(&DISPLAY_SET_TYPES);
    types.declare(&DRIFT_TYPES);
    if step {
        types.declare_resources(&STEP_RESOURCES);
    }
    Ok(types.freeze()?)
}

/// A placement at `x` on the first axis, scaled by `scale`, turned by `turn` about the third.
fn placed(x: f64, scale: [f32; 3], turn: f32) -> Placement {
    Placement {
        position: WorldPosition::from_array([x, 0.0, 0.0]),
        rotation: Quat::from_axis_angle(Vec3::from_array([0.0, 0.0, 1.0]), turn),
        scale: Vec3::from_array(scale),
    }
}

/// An entity placed `local` under `parent` if any, in the display sets `late` and `cpu`.
fn spawn(
    world: &mut World,
    local: Placement,
    parent: Option<EntityHandle>,
    late: bool,
    cpu: bool,
) -> Result<EntityHandle, EcsError> {
    let global = GlobalPlacement::default();
    let link = parent.map(|parent| ParentLink { parent });
    let mut values: Vec<(&'static t3dd_ecs::ComponentDecl, &dyn t3dd_reflect::Reflect)> =
        vec![(Placement::DECL, &local), (GlobalPlacement::DECL, &global)];
    if let Some(link) = &link {
        values.push((ParentLink::DECL, link));
    }
    if late {
        values.push((LatePresented::DECL, &LatePresented));
    }
    if cpu {
        values.push((CpuInterpolated::DECL, &CpuInterpolated));
    }
    world.create_now(&mut ReflectedValues(&values))
}

/// `count` entities in a row on the first axis, outside the display sets.
fn row_of(world: &mut World, count: u32) -> Result<Vec<EntityHandle>, EcsError> {
    (0..count)
        .map(|at| {
            spawn(
                world,
                placed(f64::from(at), [1.0; 3], 0.0),
                None,
                false,
                false,
            )
        })
        .collect()
}

/// The blocks of the global placements of `world`: what the publication cuts into parts.
fn blocks_of(world: &World) -> Outcome<u32> {
    let mut query = QueryState::<&GlobalPlacement>::new(world.types())?;
    Ok(query.plan_world(world)?.blocks)
}

/// Moves `entities` of `world` by `metres` on the first axis, out of a step: a write of the
/// game between two lots.
fn shift(world: &mut World, entities: &BTreeSet<EntityHandle>, metres: f64) -> Outcome {
    shift_in::<Placement>(world, entities, metres, |placement| &mut placement.position)
}

/// Moves `entities` of `world` by `metres` on the first axis of the position `position` reads
/// in their `T`, out of a step.
fn shift_in<T: Component + SameBits + Copy>(
    world: &mut World,
    entities: &BTreeSet<EntityHandle>,
    metres: f64,
    position: fn(&mut T) -> &mut WorldPosition,
) -> Outcome {
    let mut query = QueryState::<&mut T>::new(world.types())?;
    let since = world.version();
    world.query(&mut query, since)?.for_each_chunk(|view| {
        let rows = view.entities();
        let mut values = view.split();
        for (at, entity) in rows.iter().enumerate() {
            if entities.contains(entity)
                && let Some(mut row) = values.row_mut(at)
            {
                let mut moved = *row;
                let held = position(&mut moved);
                let [x, y, z] = held.to_array();
                *held = WorldPosition::from_array([x + metres, y, z]);
                row.set_if_changed(moved);
            }
        }
    })?;
    Ok(())
}

/// What one step published.
#[derive(Clone, Debug, Default, PartialEq)]
struct Seen {
    transforms: Vec<TransformRecord>,
    sets: Vec<TransformRecord>,
    lanes: usize,
    complete: bool,
}

impl Seen {
    /// The instances of its records of every entity changed.
    fn instances(&self) -> Vec<u32> {
        self.transforms
            .iter()
            .map(|record| record.instance)
            .collect()
    }

    /// Its record of `entity`, if it published one.
    fn of(&self, entity: EntityHandle) -> Option<&TransformRecord> {
        let index = entity.raw().index();
        self.transforms
            .iter()
            .find(|record| record.instance == index)
    }
}

/// The records of the transforms `slot` holds, step after step, lane after lane.
fn transforms_in(slot: &FrameSlot) -> Vec<TransformRecord> {
    slot.steps()
        .flat_map(|step| step.transforms.iter().flat_map(|lane| lane.iter().copied()))
        .collect()
}

/// A graph of steps on the test's thread, and the lot it plays.
struct Bench {
    test: TestScheduler,
    graph: GraphSlot,
    input: Option<Box<dyn RunInput>>,
    base: VersionBase,
    feed: Arc<PublishFeed>,
    next: u64,
}

impl Bench {
    /// The graph of `template` with `systems` in `world`, its copies of the settings `copies`
    /// installed first (with the index of the names of their registry), those of a track born
    /// with the defaults when none are given.
    fn new(
        world: World,
        template: StepTemplate,
        systems: &[StepSystem],
        copies: Option<(PublishedCopies, &DeclIndex)>,
    ) -> Outcome<Self> {
        if copies.is_some() {
            return Self::with_copies(world, template, systems, copies);
        }
        let mut settings = registry();
        let copies = settings.track_born(TrackId::MAIN, "publish_world");
        Self::with_copies(
            world,
            template,
            systems,
            Some((copies, settings.decl_index())),
        )
    }

    /// The graph of `template` with `systems` in `world`, `copies` installed first if any.
    fn with_copies(
        mut world: World,
        template: StepTemplate,
        systems: &[StepSystem],
        copies: Option<(PublishedCopies, &DeclIndex)>,
    ) -> Outcome<Self> {
        if let Some((copies, index)) = copies {
            world.install_settings(copies, index)?;
        }
        let test = scheduler()?;
        let base = world.version().0;
        let graph = template.assemble(&StepTarget::of(&world), systems)?;
        let feed = Arc::clone(graph.publication().ok_or("a world that publishes")?);
        let bound = graph
            .compile(&test.0, None)?
            .bind(&mut world)
            .map_err(|refused| refused.error.to_string())?;
        let slot = test.0.reserve_graph_slot()?;
        if test.0.install_graph(slot, bound).is_err() {
            return Err("the graph was not installed".into());
        }
        Ok(Self {
            test,
            graph: slot,
            input: Some(Box::new(step_lot(world))),
            base: VersionBase(base),
            feed,
            next: 0,
        })
    }

    /// The lot of the bench.
    fn lot(&mut self) -> Outcome<&mut TrackLot> {
        lot_in(&mut **self.input.as_mut().ok_or("the lot is home")?)
    }

    /// Plays a lot of `ticks` steps, `before` given the lot first: how it ended.
    fn launch(
        &mut self,
        ticks: u32,
        before: impl FnOnce(&mut TrackLot) -> Outcome,
    ) -> Outcome<RunOutcome> {
        let first = TickIndex(self.next);
        let lot = self.lot()?;
        arm(lot, first, ticks);
        before(lot)?;
        let input = self.input.take().ok_or("the lot is home")?;
        let (_, me, port, keep) = &mut self.test;
        let back = play(me, *port, keep, self.graph, self.base, input)?;
        self.base = back.report.version_base_end;
        self.input = Some(back.input);
        Ok(back.outcome)
    }

    /// Plays a lot of `ticks` steps, `before` given the lot first: what each step published.
    fn play(
        &mut self,
        ticks: u32,
        before: impl FnOnce(&mut TrackLot) -> Outcome,
    ) -> Outcome<Vec<Seen>> {
        let outcome = self.launch(ticks, before)?;
        if !matches!(outcome, RunOutcome::Done) {
            return Err(format!("the lot ended in {outcome:?}").into());
        }
        self.next += u64::from(ticks);
        let slot = self.lot()?.slot.as_ref().ok_or("the slot of the lot")?;
        Ok(slot
            .steps()
            .map(|step| Seen {
                transforms: step
                    .transforms
                    .iter()
                    .flat_map(|lane| lane.iter().copied())
                    .collect(),
                sets: step
                    .sets
                    .iter()
                    .flat_map(|lane| lane.iter().copied())
                    .collect(),
                lanes: step.transforms.len(),
                complete: step.complete,
            })
            .collect())
    }

    /// Plays one step, `before` given the world first: what it published.
    fn step(&mut self, before: impl FnOnce(&mut World) -> Outcome) -> Outcome<Seen> {
        let mut seen = self.play(1, |lot| before(&mut lot.world))?;
        seen.pop().ok_or_else(|| "a step published".into())
    }

    /// The rows the slot of the last lot published sheared.
    fn sheared(&mut self) -> Outcome<u64> {
        let slot = self.lot()?.slot.as_ref().ok_or("the slot of the lot")?;
        Ok(slot.publication().sheared_rows())
    }

    /// Puts the version `version` makes for the track in its mailbox, due at its next step.
    fn deliver(&mut self, mut version: SettingsVersion) -> Outcome {
        let delta = version
            .take_delta(PublishTarget::Track(TrackId::MAIN))
            .ok_or("a buffer for the track")?;
        let at = TickIndex(self.next);
        if self.lot()?.mailbox.push(delta, at).is_err() {
            return Err("the mailbox is full".into());
        }
        Ok(())
    }
}

/// The registry of the two sets the publication reads.
fn registry() -> TrialSettings {
    TrialSettings::of(&[
        ("frame", FramePublishSettings::DECL),
        ("ecs", EcsSpatialSettings::DECL),
    ])
}

/// Writes `threads` threads to the publication, in the session.
fn write_threads(registry: &mut TrialSettings, threads: u64) -> Outcome<SettingsVersion> {
    registry
        .write(FramePublishSettings::THREADS_NAME, threads)
        .map_err(|replies| format!("a version of the threads: {replies}").into())
}

/// Writes the tolerance of the shear, in the file of the project.
fn write_tolerance(registry: &mut TrialSettings, tolerance: f64) -> Outcome<SettingsVersion> {
    registry
        .apply_with(|index, made| {
            commands::project_write(
                index,
                EcsSpatialSettings::SHEAR_TOLERANCE_NAME,
                SettingValue::Float(tolerance),
                made,
            )
        })
        .map_err(Into::into)
}

/// The copies of the track at its birth, the publication on `threads` threads, and the registry
/// that made them.
fn born_with_threads(threads: u64) -> Outcome<(PublishedCopies, TrialSettings)> {
    let mut registry = registry();
    // No version when the value is already the default.
    let _ = registry.write(FramePublishSettings::THREADS_NAME, threads);
    Ok((
        registry.track_born(TrackId::MAIN, "publish_world"),
        registry,
    ))
}

/// The ordinary template, its publication of `cases` cases: as many as the threads a test sets,
/// for a scheduler of the tests without as many places.
fn cased(cases: u64) -> StepTemplate {
    let cases = u32::try_from(cases)
        .ok()
        .and_then(core::num::NonZeroU32::new);
    StepTemplate::ordinary().publish_cases(cases.unwrap_or(core::num::NonZeroU32::MIN))
}

/// The ordinary template with the drift.
fn drifting() -> [StepSystem; 1] {
    [StepSystem::core(&DRIFT)]
}

#[test]
fn never_wins_every_merge() {
    let (old, new) = (
        PublishCursor::at(WorldVersion(3)),
        PublishCursor::at(WorldVersion(9)),
    );
    let never = PublishCursor::NEVER;
    // « Never » is older than every version, in both orders: a complete publication waiting
    // is never lost to a merge.
    for version in [old, new, PublishCursor::at(WorldVersion(0))] {
        assert_eq!(PublishCursor::older(never, version), never);
        assert_eq!(PublishCursor::older(version, never), never);
    }
    assert_eq!(PublishCursor::older(never, never), never);
    // Two versions: the older, in both orders.
    assert_eq!(PublishCursor::older(old, new), old);
    assert_eq!(PublishCursor::older(new, old), old);
    assert_eq!(never.since(), None);
    assert_eq!(new.since(), Some(WorldVersion(9)));
}

#[test]
fn publish_copies_only_moved() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let entities = row_of(&mut world, ENTITIES)?;
    let mut bench = Bench::new(world, StepTemplate::ordinary(), &[], None)?;
    // The first step publishes every entity: each arrived.
    let first = bench.step(|_| Ok(()))?;
    assert_eq!(first.transforms.len(), entities.len());
    // A tenth moves at each step: only that tenth is published, at its new place.
    for round in 0..10_usize {
        let moved: BTreeSet<EntityHandle> =
            entities.iter().copied().skip(round).step_by(10).collect();
        let seen = bench.step(|world| shift(world, &moved, 0.5))?;
        let published: BTreeSet<u32> = seen.instances().into_iter().collect();
        let expected: BTreeSet<u32> = moved.iter().map(|entity| entity.raw().index()).collect();
        assert_eq!(published, expected, "round {round}");
        assert_eq!(seen.transforms.len(), moved.len(), "each once");
        for entity in &moved {
            let record = seen.of(*entity).ok_or("its record")?;
            let at = f64::from(entity.raw().index()) + 0.5;
            assert_eq!(record.position().to_array()[0], at);
        }
    }
    Ok(())
}

#[test]
fn a_row_born_before_the_first_step_is_published() -> Outcome {
    // Placed at the origin without a turn before any step: the propagation never changes its
    // global placement, so only the complete publication that opens the run gives it.
    let mut world = world(SMALL_L1D)?;
    let still = spawn(&mut world, Placement::default(), None, false, true)?;
    let mut bench = Bench::new(world, StepTemplate::ordinary(), &[], None)?;
    let first = bench.step(|_| Ok(()))?;
    assert!(first.complete);
    let record = first.of(still).ok_or("the still entity")?;
    assert!(record.has(flags::CPU_MEMBER));
    assert_eq!(first.sets.len(), 1);
    // Never again: it does not move.
    for _ in 0..3 {
        assert_eq!(bench.step(|_| Ok(()))?, Seen::default());
    }
    Ok(())
}

#[test]
fn a_complete_step_replaces_the_state() -> Outcome {
    use crate::interp::{CpuInterpolation, DisplayInstant, InterpolationMode};
    let account = t3dd_alloc::declare_account("test.frame.publish.consumer")?;
    let mut consumer = CpuInterpolation::new(TrackId::MAIN, account, 4, 8);
    let mut out = t3dd_alloc::FrameBuffer::new(account, 4);
    // A first world of two entities followed, the first step of its graph.
    let mut world = world(SMALL_L1D)?;
    let gone = spawn(&mut world, placed(1.0, [1.0; 3], 0.0), None, false, true)?;
    let _ = spawn(&mut world, placed(2.0, [1.0; 3], 0.0), None, false, true)?;
    let mut bench = Bench::new(world, StepTemplate::ordinary(), &[], None)?;
    let _ = bench.step(|_| Ok(()))?;
    consumer.apply(bench.lot()?.slot.as_ref().ok_or("the slot")?);
    let latest = DisplayInstant {
        tau: SimInstant(0),
        fraction: 0.0,
    };
    consumer.sample(latest, InterpolationMode::Latest, &mut out);
    assert_eq!(consumer.members(), 2);
    // The world is replaced: its first index is not followed, its second is, far away. Its
    // graph is new: its first step, the next of the track, is complete.
    let mut world = self::world(SMALL_L1D)?;
    let _ = spawn(&mut world, placed(50.0, [1.0; 3], 0.0), None, false, false)?;
    let kept = spawn(&mut world, placed(90.0, [1.0; 3], 0.0), None, false, true)?;
    let mut bench = Bench::new(world, StepTemplate::ordinary(), &[], None)?;
    bench.next = 1;
    let seen = bench.step(|_| Ok(()))?;
    assert!(seen.complete);
    let slot = bench.lot()?.slot.as_ref().ok_or("the slot")?;
    let step = slot.steps().next().ok_or("a step")?.clock;
    consumer.apply(slot);
    // Half the step in: the entity the complete step left out is no longer held, and the one it
    // gives enters at its place, never slid from the state of the index before.
    let half = SimInstant(step.start.0 + (step.end.0 - step.start.0) / 2);
    let instant = DisplayInstant {
        tau: half,
        fraction: 0.5,
    };
    consumer.sample(instant, InterpolationMode::Interpolate, &mut out);
    assert_eq!(consumer.members(), 1);
    let shown: Vec<(u32, f64)> = out
        .iter()
        .map(|shown| (shown.instance, shown.position.to_array()[0]))
        .collect();
    assert_eq!(shown, [(kept.raw().index(), 90.0)]);
    assert_ne!(gone.raw().index(), kept.raw().index());
    Ok(())
}

#[test]
fn a_complete_publication_without_rows_still_marks_its_step() -> Outcome {
    // A world that publishes, without a placed row.
    let world = world(SMALL_L1D)?;
    let mut bench = Bench::new(world, StepTemplate::ordinary(), &[], None)?;
    let first = bench.step(|_| Ok(()))?;
    assert!(first.complete, "the step is marked complete");
    assert!(first.transforms.is_empty() && first.sets.is_empty());
    // The cursor moved: the steps after open no run again, and plan nothing.
    assert_ne!(bench.feed.cursor(), PublishCursor::NEVER);
    for _ in 0..3 {
        assert_eq!(bench.step(|_| Ok(()))?, Seen::default());
        assert_eq!(bench.feed.output.cases(), 0);
    }
    Ok(())
}

/// What `threads` threads publish of the same scene over a few steps: the first, every entity;
/// then a third of them moved at each step, and one in seven that drifts.
fn scene_on(threads: u64) -> Outcome<(Vec<Seen>, u32)> {
    let mut world = world(SMALL_L1D)?;
    let entities = row_of(&mut world, ENTITIES)?;
    for at in 0..ENTITIES / 7 {
        let entity = spawn(
            &mut world,
            placed(-f64::from(at), [1.0; 3], 0.0),
            None,
            false,
            false,
        )?;
        world.insert_now(entity, Drift { metres: 0.25 })?;
    }
    let blocks = blocks_of(&world)?;
    let (copies, settings) = born_with_threads(threads)?;
    let mut bench = Bench::new(
        world,
        cased(threads),
        &drifting(),
        Some((copies, settings.decl_index())),
    )?;
    let mut seen = vec![bench.step(|_| Ok(()))?];
    for round in 0..4_usize {
        let moved: BTreeSet<EntityHandle> =
            entities.iter().copied().skip(round).step_by(3).collect();
        seen.push(bench.step(|world| shift(world, &moved, 1.0))?);
    }
    Ok((seen, blocks))
}

#[test]
fn publish_walks_each_block_once() -> Outcome {
    for threads in [1, 2, 5] {
        let (seen, blocks) = scene_on(threads)?;
        assert!(blocks >= 5, "the scene spans {blocks} blocks");
        for (step, published) in seen.iter().enumerate() {
            // Each row the step changed once, never twice: each block was walked once.
            let instances = published.instances();
            let distinct: BTreeSet<u32> = instances.iter().copied().collect();
            assert_eq!(
                distinct.len(),
                instances.len(),
                "step {step}, {threads} threads"
            );
        }
        // The first step publishes every row of every block.
        let first = seen.first().ok_or("a first step")?;
        assert_eq!(first.transforms.len(), (ENTITIES + ENTITIES / 7) as usize);
    }
    Ok(())
}

#[test]
fn publish_records_do_not_depend_on_threads() -> Outcome {
    let (one, _) = scene_on(1)?;
    for threads in [2, 5] {
        let (other, _) = scene_on(threads)?;
        for (step, (alone, many)) in one.iter().zip(&other).enumerate() {
            assert_eq!(
                alone.transforms, many.transforms,
                "step {step}, {threads} threads"
            );
            assert_eq!(alone.sets, many.sets, "step {step}, {threads} threads");
        }
    }
    Ok(())
}

#[test]
fn publish_runs_on_at_most_its_threads() -> Outcome {
    for threads in [1, 2, 5] {
        let (seen, blocks) = scene_on(threads)?;
        let most = usize::try_from(threads)?;
        // One lane per part, at most as many parts as threads; every part holds a record when
        // every block does.
        assert!(
            seen.iter().all(|step| step.lanes <= most),
            "{threads} threads"
        );
        let first = seen.first().ok_or("a first step")?;
        assert_eq!(first.lanes, most.min(usize::try_from(blocks)?));
    }
    // The plan itself: as many parts as threads, never more, never more than blocks.
    let mut world = world(SMALL_L1D)?;
    let _ = row_of(&mut world, ENTITIES)?;
    let blocks = blocks_of(&world)?;
    let (node, feed) = bound_node(&world, blocks + 3)?;
    for threads in [1, 2, 5, blocks + 3] {
        feed.threads.store(threads, Ordering::Relaxed);
        feed.generation.fetch_add(1, Ordering::Release);
        let plan = node.plan_at(WorldVersion(world.version().0 + 1));
        assert_eq!(plan.blocks, threads.min(blocks), "{threads} threads");
        feed.close_round();
    }
    Ok(())
}

#[test]
fn publish_cases_follow_the_participant_places() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let _ = row_of(&mut world, ENTITIES)?;
    let capacity = |template: StepTemplate| -> Outcome<u32> {
        let graph = template.assemble(&StepTarget::of(&world), &[])?;
        Ok(graph
            .publication()
            .ok_or("a world that publishes")?
            .output
            .capacity())
    };
    // A template not given its cases holds one; given n, n.
    assert_eq!(capacity(StepTemplate::ordinary())?, 1);
    for cases in [2, 5, 12] {
        assert_eq!(u64::from(capacity(cased(cases))?), cases);
    }
    // Fewer cases than places: said; as many or more: nothing said.
    let places = u32::try_from(scheduler()?.0.participant_slots())?;
    let cases = |n: u32| core::num::NonZeroU32::new(n).ok_or("one case at least");
    assert_eq!(super::say_cases_short(cases(1)?, places), places > 1);
    assert!(super::say_cases_short(cases(3)?, 4));
    assert!(!super::say_cases_short(cases(4)?, 4));
    assert!(!super::say_cases_short(cases(5)?, 4));
    // The parts never pass the cases: five threads, one case, one lane.
    let blocks = blocks_of(&world)?;
    assert!(blocks >= 5);
    let (copies, settings) = born_with_threads(5)?;
    let mut bench = Bench::new(
        world,
        StepTemplate::ordinary(),
        &[],
        Some((copies, settings.decl_index())),
    )?;
    assert_eq!(bench.step(|_| Ok(()))?.lanes, 1);
    Ok(())
}

/// The trim brings only the cases the last plan wrote to the room of the reserve; the cases past
/// them, which a plan of this many parts never writes, only give back their room past twice it,
/// never made
/// (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/012-ecarts-risques-et-questions.md` `010-reglages.md` A71).
#[test]
fn the_trim_raises_only_the_cases_a_plan_writes() -> Outcome {
    let world = world(64)?;
    let (_node, feed) = bound_node(&world, 4)?;
    let account = t3dd_alloc::declare_account("test.frame.cases_trim").map_err(|_| "an account")?;
    // The cases of a peak: the first one written, two past it swollen, the last empty.
    feed.output.begin(4).map_err(|_| "a round")?;
    for (part, room) in [(0, 16), (1, 4_096), (2, 4_096), (3, 0)] {
        feed.output
            .write(part, |case| {
                case.transforms.open = t3dd_alloc::FrameBuffer::new(account, room)
            })
            .map_err(|_| "a case")?;
    }
    feed.close_round();
    feed.last_parts.store(1, Ordering::Relaxed);
    let mut reserves = crate::publish::PublishReserves::default();
    reserves.transforms.note_step(1, 100, account);
    let bytes = feed.bring_cases(&mut reserves);
    feed.output.begin(4).map_err(|_| "a round")?;
    let mut rooms = Vec::new();
    for part in 0..4 {
        feed.output
            .write(part, |case| rooms.push(case.transforms.open.capacity()))
            .map_err(|_| "a case")?;
    }
    feed.close_round();
    assert_eq!(rooms[0], 128, "the case written raised to the room");
    assert!(
        rooms[1] <= 128 && rooms[2] <= 128,
        "the cases past it given back: {rooms:?}"
    );
    assert_eq!(rooms[3], 0, "a case never written is never made");
    assert_eq!(bytes.made, 128 * size_of::<TransformRecord>() as u64);
    Ok(())
}

/// Node 9 of `world`, made and bound as the template and the binding make it, and its feed.
fn bound_node(world: &World, cases: u32) -> Outcome<(PublishNode, Arc<PublishFeed>)> {
    let cases = core::num::NonZeroU32::new(cases).ok_or("one case at least")?;
    let mut publication =
        Publication::of(world.types(), world.id(), PublishPolicy::EveryStep, cases)?
            .ok_or("a world that publishes")?;
    let mut node = publication.node.take().ok_or("the node")?;
    let mut binding = world.storage_binding()?;
    t3dd_tasks::FrameTask::bind(&mut node, &mut binding)
        .map_err(|error| format!("bound: {:?}", error.code))?;
    Ok((node, publication.feed()))
}

/// Plays node 9 of `node` alone in the step `tick` of `world`, no propagation with it: the
/// version it planned at and the parts it planned, or the fault its parts gave.
fn played(node: &PublishNode, world: &mut World, tick: u64) -> Outcome<(WorldVersion, u32)> {
    let mut outcome: Outcome<(WorldVersion, u32)> = Err("the step was not played".into());
    one_step(world, tick, |_, boundary| {
        let version = WorldVersion(boundary.0 + 1);
        let parts = node.plan_at(version).blocks;
        outcome = match node.run_parts(0..parts) {
            Ok(()) => Ok((version, parts)),
            Err(fault) => Err(format!("{:?}", fault.code).into()),
        };
    })?;
    outcome
}

/// Runs node 10 of `feed` in the step of two versions from `start` into a new slot, closed:
/// the records of the transforms it handed over.
fn handed_over(feed: &PublishFeed, start: WorldVersion) -> Outcome<Vec<TransformRecord>> {
    let mut slot = FrameSlot::new(TrackId::MAIN, 4);
    let step = VersionRange::starting(start, 2);
    let _ = feed.hand_over(
        Some(&mut slot),
        Some(step),
        &mut crate::publish::PublishReserves::default(),
    )?;
    slot.close_tick(crate::clock::SimClock::default())
        .map_err(|_| "the index of the slot")?;
    Ok(transforms_in(&slot))
}

/// Node 9 bound directly on a world whose types took new keys since it was built, without the
/// preparation of the systems that would refuse before it: refused, no share taken
/// (docs/specs/P1-coeur-du-moteur/002-boucle-d-image/003-graphe-d-un-pas.md A33); built on
/// the types of the world, it binds. The half of node 2 is in the tests of `step/reads.rs`.
#[test]
fn frame_nodes_built_for_other_types_are_refused() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let mut publication = Publication::of(
        world.types(),
        world.id(),
        PublishPolicy::EveryStep,
        core::num::NonZeroU32::MIN,
    )?
    .ok_or("a world that publishes")?;
    let mut old = publication.node.take().ok_or("the node")?;
    world.rekey(&freeze(true)?)?;
    let mut binding = world.storage_binding()?;
    let refused = t3dd_tasks::FrameTask::bind(&mut old, &mut binding)
        .err()
        .map(|error| error.code);
    assert_eq!(refused, Some(t3dd_ecs::codes::TYPES_CHANGED));
    assert_eq!(world.status()?.storage_shares, 0);
    drop(binding);
    let _bound = bound_node(&world, 1)?;
    assert_eq!(world.status()?.storage_shares, 1);
    Ok(())
}

#[test]
fn publish_plans_nothing_when_nothing_moved() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let _ = row_of(&mut world, ENTITIES)?;
    let (node, feed) = bound_node(&world, 1)?;
    let next = WorldVersion(world.version().0 + 1);
    let input = PlanInput {
        participants: 1,
        version: next.0,
    };
    // Published up to now: nothing moved since. The state of the plan held elsewhere: a plan
    // that borrowed it would be refused; it does not even try.
    feed.move_cursor(PublishCursor::at(world.version()));
    {
        let _held = node
            .state
            .try_borrow_mut()
            .map_err(|_| "the state is free")?;
        let generation = feed.generation();
        assert_eq!(t3dd_tasks::FrameTask::plan(&node, &input).blocks, 0);
        assert!(!node.refused.load(Ordering::Relaxed));
        assert_eq!(feed.output.cases(), 0, "no round begun");
        assert_eq!(feed.generation(), generation);
    }
    // One entity more, born past the version published: the plan has work.
    one_step(&mut world, 1, |_, _| {})?;
    let _ = row_of(&mut world, 1)?;
    let input = PlanInput {
        participants: 1,
        version: world.version().0 + 1,
    };
    assert!(t3dd_tasks::FrameTask::plan(&node, &input).blocks > 0);
    // In the graph: steps where nothing moves publish no lane, and their node 9 plans nothing:
    // no round begun, no version planned, no setting read.
    let mut bench = Bench::new(world, StepTemplate::ordinary(), &[], None)?;
    let _ = bench.step(|_| Ok(()))?;
    let planned = |feed: &PublishFeed| feed.planned.load(Ordering::Relaxed);
    let (at_rest, generation) = (planned(&bench.feed), bench.feed.generation());
    for _ in 0..4 {
        let seen = bench.step(|_| Ok(()))?;
        assert_eq!(seen, Seen::default());
        assert_eq!(planned(&bench.feed), at_rest, "a round planned");
        assert_eq!(bench.feed.generation(), generation);
        assert_eq!(bench.feed.output.cases(), 0);
    }
    Ok(())
}

#[test]
fn publish_moves_its_cursor_without_work() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let (node, feed) = bound_node(&world, 1)?;
    feed.move_cursor(PublishCursor::at(world.version()));
    // An entity of a display set born without a placement: a type watched moves, yet no row is
    // there to publish.
    one_step(&mut world, 0, |_, _| {})?;
    world.create_now(&mut ReflectedValues(&[(
        LatePresented::DECL,
        &LatePresented,
    )]))?;
    let next = WorldVersion(world.version().0 + 1);
    assert_eq!(node.plan_at(next).blocks, 0);
    // No round to hand over: the plan moved the cursor itself.
    assert_eq!(feed.output.cases(), 0, "no round begun");
    assert_eq!(feed.cursor(), PublishCursor::at(next));
    // The steps after plan nothing, without even borrowing the state of the plan.
    let _held = node
        .state
        .try_borrow_mut()
        .map_err(|_| "the state is free")?;
    for later in 1..4 {
        let version = WorldVersion(next.0 + later);
        assert_eq!(node.plan_at(version).blocks, 0);
        assert!(!node.refused.load(Ordering::Relaxed));
    }
    Ok(())
}

#[test]
fn publish_refused_plan_fails_its_one_task_once() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let _ = row_of(&mut world, ENTITIES)?;
    let (node, _feed) = bound_node(&world, 1)?;
    let next = WorldVersion(world.version().0 + 1);
    // The state of the plan held elsewhere while rows moved: the plan gives one block, whose
    // task gives the fault.
    let held = node
        .state
        .try_borrow_mut()
        .map_err(|_| "the state is free")?;
    assert_eq!(node.plan_at(next).blocks, 1);
    drop(held);
    let busy = Some(t3dd_base::HasErrorCode::code(&EcsError::Busy));
    let fault = |run: Result<(), t3dd_tasks::TaskFault>| run.err().map(|fault| fault.code);
    assert_eq!(fault(node.run_parts(0..1)), busy);
    // Said once: the task that gave it lowered the flag.
    assert!(!node.refused.load(Ordering::Relaxed));
    // Then all goes well: a sound plan, and its one task gives no fault.
    assert_eq!(played(&node, &mut world, 1)?.1, 1);
    Ok(())
}

#[test]
fn a_failed_step_hands_over_nothing() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let _ = row_of(&mut world, ENTITIES)?;
    // One row whose global placement is sheared: no propagation runs in these steps.
    let sheared = GlobalPlacement {
        position: WorldPosition::ORIGIN,
        linear: t3dd_math::Mat3::from_cols(
            Vec3::from_array([1.0, 0.0, 0.0]),
            Vec3::from_array([0.5, 1.0, 0.0]),
            Vec3::from_array([0.0, 0.0, 1.0]),
        ),
    };
    world.create_now(&mut ReflectedValues(&[
        (Placement::DECL, &Placement::default()),
        (GlobalPlacement::DECL, &sheared),
    ]))?;
    let (node, feed) = bound_node(&world, 1)?;
    let mut slot = FrameSlot::new(TrackId::MAIN, 4);
    // Node 9 plays in the step `tick` of the world; the node 10 that runs next is that of the
    // step `later` versions on: its own when `later` is 0. What it planned at, and the rows
    // node 10 handed over sheared.
    let publish =
        |world: &mut World, slot: &mut FrameSlot, tick: u64, later: u64| -> Outcome<(u64, u64)> {
            let (version, parts) = played(&node, world, tick)?;
            if parts == 0 {
                return Err("no part planned".into());
            }
            let step = VersionRange::starting(WorldVersion(version.0 + later), 2);
            let sheared = feed.hand_over(
                Some(slot),
                Some(step),
                &mut crate::publish::PublishReserves::default(),
            )?;
            Ok((version.0, sheared))
        };
    // A step whose node 9 wrote its round, then failed: the node 10 of a later step, whose node
    // 9 planned nothing, finds that round; it closes it and gives nothing.
    let (_, sheared) = publish(&mut world, &mut slot, 1, 10)?;
    assert_eq!(sheared, 0, "no sheared row handed over");
    assert_eq!(feed.output.cases(), 0, "the round closed");
    assert_eq!(slot.publication().transforms().used(), 0, "nothing given");
    assert_eq!(feed.cursor(), PublishCursor::NEVER, "the cursor stays");
    // Its records thrown: no case holds one for a round to come.
    let capacity = feed.output.capacity();
    feed.output.begin(capacity)?;
    for case in feed.output.read_in_order() {
        let case = case.value().ok_or("a case read")?;
        assert!(case.transforms.open.is_empty() && case.sets.open.is_empty());
    }
    feed.close_round();
    // The next publication gives those rows again, in its own step, still complete: the run
    // of publications was never opened.
    let (next, sheared) = publish(&mut world, &mut slot, 2, 0)?;
    assert_eq!(sheared, 1, "the sheared row, handed over");
    assert_eq!(slot.publication().sheared_rows(), 1);
    assert!(slot.publication().transforms().used() > 0);
    assert_eq!(feed.cursor(), PublishCursor::at(WorldVersion(next)));
    slot.close_tick(crate::clock::SimClock::default())
        .map_err(|_| "the index of the slot")?;
    assert!(slot.steps().all(|step| step.complete));
    // A row destroyed and one born, whose step fails after node 9: its notices are thrown with
    // the cases, the cursor stays, and the next publication says the disappearance again,
    // once.
    let gone = row_of(&mut world, 1)?;
    let _ = publish(&mut world, &mut slot, 3, 0)?;
    world.destroy_now(gone[0])?;
    let _ = row_of(&mut world, 1)?;
    let cursor = feed.cursor();
    let mut fresh = FrameSlot::new(TrackId::MAIN, 4);
    let _ = publish(&mut world, &mut fresh, 4, 10)?;
    assert_eq!(fresh.publication().transforms().used(), 0, "nothing given");
    assert_eq!(fresh.publication().sets().used(), 0, "nothing given");
    assert_eq!(feed.cursor(), cursor, "the cursor stays");
    let _ = row_of(&mut world, 1)?;
    let _ = publish(&mut world, &mut fresh, 5, 0)?;
    fresh
        .close_tick(crate::clock::SimClock::default())
        .map_err(|_| "the index of the slot")?;
    let said: Vec<u32> = transforms_in(&fresh)
        .iter()
        .filter(|record| record.has(flags::VANISHED))
        .map(|record| record.instance)
        .collect();
    assert_eq!(said, [gone[0].raw().index()]);
    Ok(())
}

#[test]
fn a_jump_of_a_failed_step_is_published_again() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let rows = row_of(&mut world, ENTITIES)?;
    let jumper = spawn(&mut world, placed(300.0, [1.0; 3], 0.0), None, false, false)?;
    let jumpers = BTreeSet::from([jumper]);
    let (node, feed) = bound_node(&world, 1)?;
    // Node 9 plays in the step `tick`; its step fails before node 10 when `handed` is none;
    // otherwise the node 10 of the step `later` versions on runs next, its own when `later` is
    // 0: the record of the jumper in the slot it fills, if any. No propagation runs in these
    // steps: the test writes the global placement itself.
    let publish =
        |world: &mut World, tick: u64, handed: Option<u64>| -> Outcome<Option<TransformRecord>> {
            let (version, _) = played(&node, world, tick)?;
            let Some(later) = handed else {
                return Ok(None);
            };
            // The record of the row at its index, never the disappearance of the one before.
            let index = jumper.raw().index();
            Ok(handed_over(&feed, WorldVersion(version.0 + later))?
                .into_iter()
                .find(|record| record.instance == index && !record.has(flags::VANISHED)))
        };
    let jump = |world: &mut World| -> Outcome {
        world.mark_jump_now(jumper)?;
        shift_in::<GlobalPlacement>(world, &jumpers, 50.0, |global| &mut global.position)
    };
    let teleports = |record: Option<TransformRecord>| -> Outcome<bool> {
        Ok(record
            .ok_or("the record of the jumper")?
            .has(flags::TELEPORT))
    };
    // The run opened: the jumper published once, without a jump.
    assert!(!teleports(publish(&mut world, 1, Some(0))?)?);
    // A jump, whose step fails after node 9: the walk cleared its bit.
    jump(&mut world)?;
    assert_eq!(publish(&mut world, 2, None)?, None);
    assert!(!world.jumped(jumper)?);
    // The next step publishes the jumper again, its jump with it: it never slides.
    assert!(teleports(publish(&mut world, 3, Some(0))?)?);
    // Moved after: no jump carried anymore.
    shift_in::<GlobalPlacement>(&mut world, &jumpers, 1.0, |global| &mut global.position)?;
    assert!(!teleports(publish(&mut world, 4, Some(0))?)?);
    // A jump whose round the node 10 of a later step throws: carried as well.
    jump(&mut world)?;
    assert_eq!(publish(&mut world, 5, Some(10))?, None);
    assert!(teleports(publish(&mut world, 6, Some(0))?)?);
    // Two steps fail in a row: the jump of the first is kept through the second.
    jump(&mut world)?;
    assert_eq!(publish(&mut world, 7, None)?, None);
    assert_eq!(publish(&mut world, 8, None)?, None);
    assert!(teleports(publish(&mut world, 9, Some(0))?)?);
    // A move without a jump, whose step fails: the jumps handed over are not carried again.
    shift_in::<GlobalPlacement>(&mut world, &jumpers, 1.0, |global| &mut global.position)?;
    assert_eq!(publish(&mut world, 10, None)?, None);
    assert!(!teleports(publish(&mut world, 11, Some(0))?)?);
    // A jump whose step fails, then every row gone: the next plan throws the round and opens
    // one for the disappearances alone, without a part; its step fails too, and the cursor
    // stays.
    jump(&mut world)?;
    assert_eq!(publish(&mut world, 12, None)?, None);
    for row in rows {
        world.destroy_now(row)?;
    }
    world.destroy_now(jumper)?;
    let cursor = feed.cursor();
    assert_eq!(publish(&mut world, 13, None)?, None);
    assert_eq!(
        feed.output.cases(),
        1,
        "a round of the disappearances alone"
    );
    assert_eq!(feed.cursor(), cursor, "a failed step moves no cursor");
    // Without a row walked, the plan forgot the jump carried: no record of its round could
    // take it (`004-point-de-service-et-publication.md` A21.33).
    assert!(
        feed.carried_mut()?.is_empty(),
        "the jump carried is forgotten"
    );
    // The jump of the row gone is forgotten with it: another entity, born at its index, whose
    // step fails without a jump, is published after its disappearance without one.
    let other = spawn(&mut world, placed(400.0, [1.0; 3], 0.0), None, false, false)?;
    assert_eq!(other.raw().index(), jumper.raw().index());
    assert_eq!(publish(&mut world, 14, None)?, None);
    assert!(!teleports(publish(&mut world, 15, Some(0))?)?);
    // A jump whose step fails, then a fault of construction when the next plan throws that
    // round: the round stays, and the plan after throws it and carries the jump.
    let others = BTreeSet::from([other]);
    world.mark_jump_now(other)?;
    shift_in::<GlobalPlacement>(&mut world, &others, 50.0, |global| &mut global.position)?;
    assert_eq!(publish(&mut world, 16, None)?, None);
    let held = feed.carried_mut()?;
    assert!(publish(&mut world, 17, None).is_err(), "the throw refused");
    drop(held);
    assert!(teleports(publish(&mut world, 18, Some(0))?)?);
    Ok(())
}

#[test]
fn a_publication_refused_its_room_moves_its_cursor_without_work() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let (mut node, feed) = bound_node(&world, 1)?;
    drop(feed);
    // The cases refused their room: a publication of no case.
    let feed = Arc::get_mut(&mut node.feed).ok_or("the feed alone")?;
    feed.account.block_given_back(feed.output.room());
    let account = feed.account;
    feed.output = t3dd_tasks::BlockOutput::with_capacity(0, || super::PartCase::new(account));
    assert_eq!(feed.output.capacity(), 0);
    feed.move_cursor(PublishCursor::at(world.version()));
    // An entity of a display set born without a placement, in a world without a placed row: a
    // type watched moves, nothing to publish. The step never fails: the cursor moves as with
    // room.
    one_step(&mut world, 0, |_, _| {})?;
    let unplaced = world.create_now(&mut ReflectedValues(&[(
        LatePresented::DECL,
        &LatePresented,
    )]))?;
    let next = WorldVersion(world.version().0 + 1);
    assert_eq!(node.plan_at(next).blocks, 0);
    assert_eq!(node.feed.output.cases(), 0);
    assert_eq!(node.feed.cursor(), PublishCursor::at(next));
    // A placed row born, nothing removed: rows to publish without room fail the step, the
    // cursor kept, never moved past the birth.
    one_step(&mut world, 1, |_, _| {})?;
    let row = spawn(&mut world, placed(1.0, [1.0; 3], 0.0), None, false, false)?;
    let moved = WorldVersion(world.version().0 + 1);
    assert_eq!(node.plan_at(moved).blocks, 1);
    assert!(node.run_parts(0..1).is_err());
    assert_eq!(node.feed.cursor(), PublishCursor::at(next));
    // Something to tell as well: the step fails at its round, the cursor where it was.
    one_step(&mut world, 2, |_, _| {})?;
    world.destroy_now(unplaced)?;
    let later = WorldVersion(world.version().0 + 1);
    assert_eq!(node.plan_at(later).blocks, 1);
    assert!(node.run_parts(0..1).is_err());
    assert_eq!(node.feed.cursor(), PublishCursor::at(next));
    // The room back: the row is published, and the disappearance.
    let feed = Arc::get_mut(&mut node.feed).ok_or("the feed alone")?;
    feed.output = t3dd_tasks::BlockOutput::with_capacity(1, || super::PartCase::new(account));
    feed.account.block_taken(feed.output.room());
    let (version, _) = played(&node, &mut world, 3)?;
    let index = row.raw().index();
    let published = handed_over(&node.feed, version)?;
    assert!(
        published.iter().any(|record| record.instance == index),
        "the row born"
    );
    let gone = unplaced.raw().index();
    assert!(
        published
            .iter()
            .any(|record| record.instance == gone && record.has(flags::VANISHED))
    );
    assert_eq!(node.feed.cursor(), PublishCursor::at(version));
    Ok(())
}

#[test]
fn publish_flags_entry_exit_and_jump() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let _ = row_of(&mut world, 40)?;
    let follower = spawn(&mut world, placed(100.0, [1.0; 3], 0.0), None, false, true)?;
    let presented = spawn(&mut world, placed(200.0, [1.0; 3], 0.0), None, true, false)?;
    let jumper = spawn(&mut world, placed(300.0, [1.0; 3], 0.0), None, false, false)?;
    let late = world.types().key_of::<LatePresented>().ok_or("late")?;
    let cpu = world.types().key_of::<CpuInterpolated>().ok_or("cpu")?;
    let mut bench = Bench::new(world, StepTemplate::ordinary(), &[], None)?;
    // The first step opens the run complete: born in their sets, members, in the lanes of the
    // sets, never entered.
    let first = bench.step(|_| Ok(()))?;
    assert!(first.complete);
    let record = first.of(follower).ok_or("the follower")?;
    assert!(record.has(flags::CPU_MEMBER) && !record.has(flags::CPU_IN));
    let record = first.of(presented).ok_or("the presented")?;
    assert!(record.has(flags::LATE_MEMBER) && !record.has(flags::LATE_IN));
    assert_eq!(first.sets.len(), 2);
    // Out of their sets, without moving: published with their exit, still in the lanes of the
    // sets, no longer members.
    let out = bench.step(|world| {
        world.set_enabled_now(follower, cpu, false)?;
        world.set_enabled_now(presented, late, false)?;
        Ok(())
    })?;
    assert_eq!(out.transforms.len(), 2);
    let record = out.of(follower).ok_or("the follower")?;
    assert!(record.has(flags::CPU_OUT) && !record.has(flags::CPU_MEMBER));
    let record = out.of(presented).ok_or("the presented")?;
    assert!(record.has(flags::LATE_OUT) && !record.has(flags::LATE_MEMBER));
    assert_eq!(out.sets.len(), 2);
    // Back in: entered again.
    let back = bench.step(|world| {
        world.set_enabled_now(follower, cpu, true)?;
        Ok(())
    })?;
    let record = back.of(follower).ok_or("the follower")?;
    assert!(record.has(flags::CPU_IN | flags::CPU_MEMBER));
    assert!(back.of(presented).is_none());
    // A jump: published once with its flag, then cleared in the walk.
    let jumped = bench.step(|world| {
        world.mark_jump_now(jumper)?;
        shift(world, &BTreeSet::from([jumper]), 50.0)
    })?;
    let record = jumped.of(jumper).ok_or("the jumper")?;
    assert!(record.has(flags::TELEPORT));
    assert!(jumped.sets.is_empty(), "the jumper is in no set");
    // The step after: the bit cleared, the global placement unchanged, nothing published.
    let after = bench.step(|world| {
        assert!(!world.jumped(jumper)?);
        Ok(())
    })?;
    assert!(after.of(jumper).is_none());
    // Moved again: published without the flag.
    let moved = bench.step(|world| shift(world, &BTreeSet::from([jumper]), 1.0))?;
    assert!(!moved.of(jumper).ok_or("the jumper")?.has(flags::TELEPORT));
    assert!(!bench.lot()?.world.jumped(jumper)?);
    Ok(())
}

/// A parent stretched by `stretch` on its first axis, and its child turned an eighth of a turn
/// under it: the child is sheared, the more the stretch.
fn sheared_pair(world: &mut World, stretch: f32) -> Outcome<EntityHandle> {
    let parent = spawn(
        world,
        placed(0.0, [stretch, 1.0, 1.0], 0.0),
        None,
        false,
        false,
    )?;
    let turn = core::f32::consts::FRAC_PI_4;
    Ok(spawn(
        world,
        placed(1.0, [1.0; 3], turn),
        Some(parent),
        false,
        false,
    )?)
}

#[test]
fn publish_reads_its_settings_at_the_first_step() -> Outcome {
    // A child sheared by a thousandth: sheared under the default tolerance, not under 0.005.
    // The copies are installed at the first version of the world: that version is no proof
    // they were ever read.
    let mut registry = registry();
    let _ = write_threads(&mut registry, 2)?;
    let _ = write_tolerance(&mut registry, 0.005)?;
    let mut world = world(SMALL_L1D)?;
    world.install_settings(
        registry.track_born(TrackId::MAIN, "publish_world"),
        registry.decl_index(),
    )?;
    let _ = row_of(&mut world, ENTITIES)?;
    let child = sheared_pair(&mut world, 1.001)?;
    let blocks = blocks_of(&world)?;
    let mut bench = Bench::with_copies(world, cased(2), &[], None)?;
    // Its very first step publishes under them: two parts, the child not sheared.
    let first = bench.step(|_| Ok(()))?;
    assert!(blocks >= 2);
    assert_eq!(first.lanes, 2);
    assert!(!first.of(child).ok_or("the child")?.has(flags::SHEARED));
    assert_eq!(bench.sheared()?, 0);
    // The same scene born with the defaults: sheared, and counted.
    let mut world = self::world(SMALL_L1D)?;
    let _ = row_of(&mut world, ENTITIES)?;
    let child = sheared_pair(&mut world, 1.001)?;
    let mut settings = self::registry();
    let copies = settings.track_born(TrackId::MAIN, "publish_world");
    let mut bench = Bench::new(
        world,
        StepTemplate::ordinary(),
        &[],
        Some((copies, settings.decl_index())),
    )?;
    let first = bench.step(|_| Ok(()))?;
    assert!(first.of(child).ok_or("the child")?.has(flags::SHEARED));
    assert_eq!(bench.sheared()?, 1);
    Ok(())
}

#[test]
fn a_world_without_publish_settings_fails_its_first_step() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let _ = row_of(&mut world, ENTITIES)?;
    // The copies of the tolerance of the shear alone: none of `frame.publish`.
    let mut settings = TrialSettings::of(&[("ecs", EcsSpatialSettings::DECL)]);
    let copies = settings.track_born(TrackId::MAIN, "bare");
    let mut bench = Bench::with_copies(
        world,
        StepTemplate::ordinary(),
        &[],
        Some((copies, settings.decl_index())),
    )?;
    // A lot without a step, a pause, publishes nothing: it does not fail for the copy.
    let paused = bench.launch(0, |_| Ok(()))?;
    assert!(
        !matches!(paused, RunOutcome::Failed { .. }),
        "the pause ended in {paused:?}"
    );
    assert_eq!(bench.feed.generation(), 0);
    // Its first step fails by its code, at node 1, and every one after: nothing is ever noted
    // read, nothing published.
    for _ in 0..2 {
        let outcome = bench.launch(1, |_| Ok(()))?;
        let RunOutcome::Failed { code, .. } = outcome else {
            return Err(format!("the step ended in {outcome:?}").into());
        };
        assert_eq!(code, crate::publish::codes::PUBLISH_SETTINGS_MISSING);
        assert_eq!(bench.feed.generation(), 0);
        assert_eq!(bench.feed.cursor(), PublishCursor::NEVER);
        let slot = bench.lot()?.slot.as_ref().ok_or("the slot")?;
        assert_eq!(slot.ticks(), 0);
    }
    // A world without the display sets publishes nothing: no publication in its graph.
    let mut types = TypeRegistry::new();
    types.declare(&SPATIAL_TYPES);
    types.declare_resources(&SPATIAL_RESOURCES);
    types.declare_resources(&STEP_RESOURCES);
    let world = World::new(
        &types.freeze()?,
        &t3dd_ecs::test_support::test_rules_with_l1d(SMALL_L1D),
    )?;
    let graph = StepTemplate::ordinary().assemble(&StepTarget::of(&world), &[])?;
    assert!(graph.publication().is_none());
    Ok(())
}

#[test]
fn a_full_index_hands_nothing_over() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let _ = row_of(&mut world, ENTITIES)?;
    let mut bench = Bench::new(world, StepTemplate::ordinary(), &[], None)?;
    // A slot whose index has no room left: node 10 refuses the step before it hands the
    // publication over, so the cursor stays and the next publication gives those rows again.
    let outcome = bench.launch(1, |lot| {
        let mut full = crate::ring::FrameSlot::new(TrackId::MAIN, 1);
        full.restart(TickIndex(0));
        full.close_tick(crate::clock::SimClock::default())
            .map_err(|_| "a slot of one step")?;
        lot.slot = Some(full);
        Ok(())
    })?;
    let RunOutcome::Failed { code, .. } = outcome else {
        return Err(format!("the step ended in {outcome:?}").into());
    };
    assert_eq!(code, crate::step::codes::SEGMENT_INDEX_FULL);
    assert_eq!(bench.feed.cursor(), PublishCursor::NEVER);
    let slot = bench.lot()?.slot.as_ref().ok_or("the slot")?;
    assert_eq!(
        slot.publication().transforms().used(),
        0,
        "nothing handed over"
    );
    // The failed step left as the hook of end of the runs leaves it; the next step, its slot
    // emptied when the lot is armed, gives those rows again, still a complete publication: the
    // run was never opened.
    bench.lot()?.world.abandon_step();
    let next = bench.step(|_| Ok(()))?;
    assert!(next.complete);
    assert_eq!(next.transforms.len(), ENTITIES as usize);
    Ok(())
}

#[test]
fn a_world_without_the_clock_of_the_step_closes_its_steps() -> Outcome {
    let mut world = world_with(SMALL_L1D, false)?;
    let entities = row_of(&mut world, 40)?;
    let mut bench = Bench::new(world, StepTemplate::ordinary(), &[], None)?;
    // Its steps close under the clock of the plan, as node 1 takes it, and publish: the two
    // steps of a lot at two numbers that follow each other, the first with every entity.
    let seen = bench.play(2, |_| Ok(()))?;
    assert_eq!(seen.len(), 2);
    assert_eq!(seen[0].transforms.len(), entities.len());
    let slot = bench.lot()?.slot.as_ref().ok_or("the slot")?;
    let clocks: Vec<TickIndex> = slot.steps().map(|step| step.clock.tick).collect();
    assert_eq!(clocks, [TickIndex(0), TickIndex(1)]);
    Ok(())
}

#[test]
fn publication_refuses_a_query_error() -> Outcome {
    let world = world(SMALL_L1D)?;
    let types = world.types();
    // A world of every type the publication reads, whose query is refused: the publication is
    // refused by that code, never taken for a world that publishes nothing.
    let refusal = EcsError::QueryTooManyData { most: 1 };
    let made = Publication::of_queries(
        types,
        world.id(),
        PublishPolicy::EveryStep,
        core::num::NonZeroU32::MIN,
        |_| Err(EcsError::QueryTooManyData { most: 1 }),
    );
    assert_eq!(
        made.err()
            .map(|error| t3dd_base::HasErrorCode::code(&error)),
        Some(t3dd_base::HasErrorCode::code(&refusal))
    );
    // Its own queries are made.
    let made = Publication::of(
        types,
        world.id(),
        PublishPolicy::EveryStep,
        core::num::NonZeroU32::MIN,
    )?;
    assert!(made.is_some());
    Ok(())
}

#[test]
fn publish_settings_read_once_per_change() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let entities = row_of(&mut world, ENTITIES)?;
    let mut registry = registry();
    let copies = registry.track_born(TrackId::MAIN, "publish_world");
    let mut bench = Bench::new(
        world,
        cased(3),
        &drifting(),
        Some((copies, registry.decl_index())),
    )?;
    let _ = bench.step(|_| Ok(()))?;
    assert_eq!(bench.feed.generation(), 1, "read at the first step");
    let some: BTreeSet<EntityHandle> = entities.iter().copied().step_by(4).collect();
    for _ in 0..5 {
        let _ = bench.step(|world| shift(world, &some, 1.0))?;
    }
    assert_eq!(bench.feed.generation(), 1, "nothing changed: nothing read");
    // A version of the threads: read once, at the step it applies to, which publishes under it.
    let version = write_threads(&mut registry, 3)?;
    bench.deliver(version)?;
    let seen = bench.step(|world| shift(world, &entities.iter().copied().collect(), 1.0))?;
    assert_eq!(bench.feed.generation(), 2);
    assert_eq!(seen.lanes, 3);
    for _ in 0..5 {
        let _ = bench.step(|world| shift(world, &some, 1.0))?;
    }
    assert_eq!(bench.feed.generation(), 2, "read once per change");
    Ok(())
}

#[test]
fn publish_last_of_lot_only() -> Outcome {
    for policy in [PublishPolicy::LastOfLot, PublishPolicy::EveryStep] {
        let mut world = world(SMALL_L1D)?;
        let _ = row_of(&mut world, 30)?;
        let drifter = spawn(&mut world, placed(-5.0, [1.0; 3], 0.0), None, false, false)?;
        world.insert_now(drifter, Drift { metres: 1.0 })?;
        let still = spawn(&mut world, placed(-9.0, [1.0; 3], 0.0), None, false, true)?;
        let variant = StepVariant {
            publish: policy,
            ..StepVariant::default()
        };
        let mut bench = Bench::new(world, StepTemplate::new(variant), &drifting(), None)?;
        let _ = bench.play(3, |_| Ok(()))?;
        // A lot of three steps: the still entity moved before it, the drifter at each step.
        let seen = bench.play(3, |lot| {
            shift(&mut lot.world, &BTreeSet::from([still]), 1.0)
        })?;
        assert_eq!(seen.len(), 3);
        let drifted = |step: &Seen| {
            step.of(drifter)
                .map(|record| record.position().to_array()[0])
        };
        match policy {
            PublishPolicy::LastOfLot => {
                assert!(seen.iter().take(2).all(|step| *step == Seen::default()));
                let last = seen.last().ok_or("the last step")?;
                // Everything the lot changed, at its last state.
                assert_eq!(drifted(last), Some(-5.0 + 6.0));
                assert!(last.of(still).is_some());
                assert_eq!(last.sets.len(), 1);
            }
            PublishPolicy::EveryStep => {
                let positions: Vec<Option<f64>> = seen.iter().map(drifted).collect();
                assert_eq!(positions, [Some(-1.0), Some(0.0), Some(1.0)]);
                assert!(seen.first().and_then(|step| step.of(still)).is_some());
            }
        }
    }
    Ok(())
}

#[test]
fn publish_allocates_nothing_once_warm() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let _ = row_of(&mut world, ENTITIES)?;
    for at in 0..ENTITIES / 10 {
        let entity = spawn(
            &mut world,
            placed(-f64::from(at), [1.0; 3], 0.0),
            None,
            true,
            true,
        )?;
        world.insert_now(entity, Drift { metres: 0.5 })?;
    }
    let _ = sheared_pair(&mut world, 2.0)?;
    let (copies, settings) = born_with_threads(3)?;
    world.install_settings(copies, settings.decl_index())?;
    let mut test = scheduler()?;
    let bound = cased(3)
        .assemble(&StepTarget::of(&world), &drifting())?
        .compile(&test.0, None)?
        .bind(&mut world)
        .map_err(|refused| refused.error.to_string())?;
    let ticks = 4;
    let mut before = |lot: &mut TrackLot, round: u32| -> Outcome {
        arm(lot, TickIndex(u64::from(round) * u64::from(ticks)), ticks);
        Ok(())
    };
    let mut after = |lot: &mut TrackLot, round: u32| -> Outcome {
        // Every step past the first lot published the drifters, by parts.
        let slot = lot.slot.as_ref().ok_or("the slot")?;
        let published: usize = slot
            .steps()
            .map(|step| step.transforms.iter().map(|lane| lane.len()).sum::<usize>())
            .sum();
        assert!(published > 0, "round {round}");
        Ok(())
    };
    let _ = counted_rounds(
        &mut test,
        bound,
        Box::new(step_lot(world)),
        6,
        &mut before,
        &mut after,
    )?;
    Ok(())
}

#[test]
fn display_sets_follow_toggles() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let late = world.types().key_of::<LatePresented>().ok_or("late")?;
    let cpu = world.types().key_of::<CpuInterpolated>().ok_or("cpu")?;
    // Each entity has both switches; some start out of a set.
    let mut members = Vec::new();
    for at in 0..48_u32 {
        let entity = spawn(
            &mut world,
            placed(f64::from(at), [1.0; 3], 0.0),
            None,
            true,
            true,
        )?;
        world.set_enabled_now(entity, late, at % 3 == 0)?;
        world.set_enabled_now(entity, cpu, at % 2 == 0)?;
        members.push(entity);
    }
    let mut bench = Bench::new(world, StepTemplate::ordinary(), &[], None)?;
    // What the stage knows of each set, from the lanes of the sets alone.
    let mut stage_late = BTreeSet::new();
    let mut stage_cpu = BTreeSet::new();
    let mut draws = t3dd_base::test_support::Draws::new(0x9e37_79b9);
    for step in 0..40_u32 {
        let seen = bench.step(|world| {
            // A few entities flipped in or out, none moved.
            for _ in 0..3 {
                let at = draws.below(members.len());
                let key = if draws.number() & 1 == 0 { late } else { cpu };
                let entity = members[at];
                let on = world.is_enabled(entity, key)?;
                world.set_enabled_now(entity, key, !on)?;
            }
            Ok(())
        })?;
        for record in &seen.sets {
            let follow = |set: &mut BTreeSet<u32>, member: u32| {
                if record.has(member) {
                    set.insert(record.instance);
                } else {
                    set.remove(&record.instance);
                }
            };
            follow(&mut stage_late, flags::LATE_MEMBER);
            follow(&mut stage_cpu, flags::CPU_MEMBER);
        }
        // The sets of the world after the step.
        let world = &bench.lot()?.world;
        let in_world = |key| -> Outcome<BTreeSet<u32>> {
            let mut set = BTreeSet::new();
            for entity in &members {
                if world.is_enabled(*entity, key)? {
                    set.insert(entity.raw().index());
                }
            }
            Ok(set)
        };
        assert_eq!(stage_late, in_world(late)?, "step {step}");
        assert_eq!(stage_cpu, in_world(cpu)?, "step {step}");
    }
    Ok(())
}

/// What is gone is said: the disappearances and the exits by removal, read in the structure log.
mod disappearances;

/// The trim of the lot of service lent only a slot no step wrote measures no need: the reserve
/// keeps the share asked of the need the steps marked, the slots in agreement, and at 0 gives
/// everything back.
#[test]
fn a_trim_of_slots_never_written_keeps_the_share_asked() {
    /// Fixed (test): the steps a slot of the test holds.
    const STEPS: usize = 4;
    let Ok(account) = t3dd_alloc::declare_account("test.frame.trim_never_written") else {
        panic!("an account");
    };
    let mut reserves = PublishReserves::default();
    let mut slots = [FrameSlot::new(TrackId::MAIN, STEPS)];
    reserves.transforms.follow_ring(2, None);
    slots[0]
        .publication_mut()
        .transforms_mut()
        .settle(&mut reserves.transforms, STEPS);
    slots[0].restart(TickIndex(0));
    reserves.transforms.note_step(1, 1_000, account);
    let _made = reserves.transforms.fill(STEPS - 1);
    for (keep_permille, room) in [(1_000, 1_024), (500, 512), (500, 512), (0, 0)] {
        let (_, transforms, sets) = slots[0].trim_measured(
            keep_permille,
            reserves.reserved(),
            &mut GoneLanes::default(),
        );
        assert!(transforms.is_none(), "nothing measured");
        let _bytes = reserves.trim((transforms, sets), (keep_permille, false), &mut slots, None);
        assert_eq!(reserves.transforms.room(), room, "at {keep_permille}");
    }
    reserves.take_gone(&mut GoneLanes::default());
    assert_eq!(account.stats().reserved_bytes, 0, "everything given back");
}

/// The trim after a peak frees none of the buffers of the peak, however many they are: they leave
/// whole in what `take_gone` gives, for a worker the steps do not wait for, and nothing is freed
/// before it falls.
#[test]
fn a_trim_after_a_peak_frees_nothing_itself() {
    /// Fixed (test): the steps a slot of the test holds.
    const STEPS: usize = 4;
    let Ok(account) = t3dd_alloc::declare_account("test.frame.trim_frees_nothing") else {
        panic!("an account");
    };
    let mut reserves = PublishReserves::default();
    let mut slots = [FrameSlot::new(TrackId::MAIN, STEPS)];
    reserves.transforms.follow_ring(1, None);
    reserves.transforms.note_step(1, 1_000, account);
    let _made = reserves.transforms.fill(STEPS - 1);
    let peak = account.stats().reserved_bytes;
    reserves.open_window();
    reserves.transforms.note_step(1, 8, account);
    let bytes = reserves.trim((None, None), (1_000, true), &mut slots, None);
    assert_eq!(reserves.transforms.room(), 8);
    assert!(bytes.freed > bytes.made);
    assert!(account.stats().reserved_bytes >= peak, "freed in the trim");
    reserves.take_gone(&mut GoneLanes::default());
    assert!(account.stats().reserved_bytes * 10 < peak, "freed apart");
}

/// Plays in `slot`, started again, a lot of one step that publishes `case`, as node 10 does.
fn lot_of_one_step(
    slot: &mut FrameSlot,
    case: &mut t3dd_alloc::FrameBuffer<TransformRecord>,
    reserves: &mut PublishReserves,
) {
    slot.restart(TickIndex(0));
    let steps = slot.capacity();
    let (need, account) = (case.len(), case.account());
    let reserve = &mut reserves.transforms;
    let lanes = slot.publication_mut().transforms_mut();
    lanes.settle(reserve, steps);
    lanes.exchange_reserved(case, reserve);
    reserve.note_step(1, need, account);
    let _made = reserve.fill(steps - 1);
    assert!(slot.close_tick(crate::clock::SimClock::default()).is_ok());
}

/// A slot out while the marks rose keeps its part through a trim played after the ring grew, no
/// step in between: taken then, it allocates nothing. The slots added are made at the marks (the
/// steps published twice) or below them (once).
#[test]
fn a_slot_out_keeps_its_part_when_a_stage_is_added_before_a_trim() {
    /// Fixed (test): the steps a slot of the test holds.
    const STEPS: usize = 8;
    let Ok(account) = t3dd_alloc::declare_account("test.frame.trim_after_growth") else {
        panic!("an account");
    };
    let case_of = |count: usize| {
        let mut case = t3dd_alloc::FrameBuffer::new(account, 1_024);
        for _ in 0..count {
            case.push(TransformRecord::default());
        }
        case
    };
    for risen_lots in [2, 1] {
        let order = crate::ring::RingOrder::new(0, 0);
        let Ok(mut ring) = crate::ring::FrameRing::new(TrackId::MAIN, 3, STEPS, order) else {
            panic!("a ring");
        };
        let mut reserves = PublishReserves::default();
        reserves.follow_ring(&mut ring);
        let Some(mut out) = ring.take_for_steps(TickIndex(0)) else {
            panic!("a slot");
        };
        lot_of_one_step(&mut out, &mut case_of(60), &mut reserves);
        for _ in 0..risen_lots {
            let Some(mut slot) = ring.take_for_steps(TickIndex(0)) else {
                panic!("a slot");
            };
            lot_of_one_step(&mut slot, &mut case_of(1_000), &mut reserves);
            ring.publish(slot, &[]);
        }
        ring.grow_to(4);
        let mut lent = Vec::new();
        ring.lend_free(&mut lent, &mut reserves);
        assert_eq!(lent.len(), 3, "every slot but the one out");
        let mut kept = None;
        for slot in &mut lent {
            let (_, transforms, _) =
                slot.trim_measured(1_000, reserves.reserved(), &mut GoneLanes::default());
            kept = crate::publish::KeptLanes::join(kept, transforms);
        }
        let _bytes = reserves.trim((kept, None), (1_000, false), &mut lent, None);
        assert_eq!(reserves.transforms.room(), 1_024);
        let mut case = case_of(1_000);
        let counted = t3dd_base::test_support::allocations_of!(|| {
            lot_of_one_step(&mut out, &mut case, &mut reserves);
        });
        assert_eq!(
            counted, 0,
            "the slot out allocated ({risen_lots} lots at the rise)"
        );
    }
}

/// A lot that goes on in the slot of a late view allocates nothing at its steps: the lanes and
/// the room of its index were made as it left (`PublishFeed::make_ready`,
/// `FrameSlot::reserve_steps`).
#[test]
fn a_step_during_a_delay_allocates_nothing() {
    let Ok(account) = t3dd_alloc::declare_account("test.frame.ring_delay") else {
        panic!("an account");
    };
    let mut slot = FrameSlot::new(TrackId::MAIN, 2);
    let mut reserves = PublishReserves::default();
    let mut case = t3dd_alloc::FrameBuffer::new(account, 64);
    let steps = 4;
    let mut counted = 0;
    for lot in 0..10 {
        slot.reserve_steps(steps);
        reserves.make_ready(&mut slot, steps);
        let made = t3dd_base::test_support::allocations_of!(|| {
            for _ in 0..steps {
                case.recycle();
                case.push(TransformRecord::default());
                let reserve = &mut reserves.transforms;
                let lanes = slot.publication_mut().transforms_mut();
                lanes.exchange_reserved(&mut case, reserve);
                reserve.note_step(1, 1, account);
                assert!(slot.close_tick(crate::clock::SimClock::default()).is_ok());
            }
        });
        // The first lot raises the marks of the reserve.
        counted += if lot == 0 { 0 } else { made };
    }
    assert_eq!(slot.ticks(), 40);
    assert_eq!(counted, 0);
}

/// After a trim, a step that says again what a late view missed holds a record in more parts than any
/// step since, and fills lanes the slot kept from before the trim, longer than the room: it moves no
/// mark of the reserve, which would make every spare again in the step, makes no lane, and its
/// records come in the order of the rows.
#[test]
fn a_late_step_after_a_trim_moves_no_mark() -> Outcome {
    /// Fixed (test): the rows that move at a step, side by side in one part.
    const MOVED: usize = 4;
    let mut world = world(SMALL_L1D)?;
    let rows = row_of(&mut world, ENTITIES)?;
    let (copies, settings) = born_with_threads(3)?;
    let copies = Some((copies, settings.decl_index()));
    let mut bench = Bench::new(world, cased(3), &[], copies)?;
    let first = bench.step(|_| Ok(()))?;
    assert_eq!(first.lanes, 3, "every part holds a record");
    let from = |at: usize| -> BTreeSet<EntityHandle> {
        rows.iter().copied().skip(at).take(MOVED).collect()
    };
    // The memory of that step given back, down to what a step since needs: the slot of the lot is
    // out, and keeps its lanes.
    bench.lot()?.reserves.open_window();
    let _ = bench.step(|world| shift(world, &from(0), 1.0))?;
    let feed = Arc::clone(&bench.feed);
    let reserves = &mut bench.lot()?.reserves;
    let _bytes = reserves.trim((None, None), (1_000, true), &mut [], Some(&feed));
    let marks = reserves.transforms.marks();
    assert_eq!((marks.width, reserves.transforms.room()), (1, MOVED));
    // What the view misses: steps of one part each, over the three parts.
    let since = feed.cursor();
    let mut wanted = BTreeSet::new();
    let mut missed = 0;
    for at in [0, 20, 40, 300, 320, 560, 580] {
        let moved = from(at);
        let seen = bench.step(|world| shift(world, &moved, 1.0))?;
        assert_eq!(seen.lanes, 1, "one part holds the rows from {at}");
        missed += seen.transforms.len();
        wanted.extend(moved.iter().map(|entity| entity.raw().index()));
    }
    let lanes_made = |lot: &TrackLot| {
        let slot = lot.slot.as_ref();
        slot.map(|slot| slot.publication().transforms().family().grown())
    };
    let made = lanes_made(bench.lot()?);
    let own = from(60);
    wanted.extend(own.iter().map(|entity| entity.raw().index()));
    let said = bench.play(1, |lot| {
        shift(&mut lot.world, &own, 1.0)?;
        let slot = lot.slot.as_mut().ok_or("the slot of the lot")?;
        let room = &mut crate::publish::PublicationRoom::default();
        lot.reserves
            .ready_pieces(slot, ([missed, 0], 1), Some(&feed), room);
        lot.set_rejoin(Some(since));
        Ok(())
    })?;
    let said = said.first().ok_or("the step that says again")?;
    let wanted: Vec<u32> = wanted.into_iter().collect();
    assert_eq!(
        said.instances(),
        wanted,
        "each row once, in the order of the rows"
    );
    let lot = bench.lot()?;
    assert_eq!(lot.reserves.transforms.marks(), marks, "a mark moved");
    assert_eq!(lot.reserves.transforms.room(), MOVED, "the room moved");
    assert_eq!(lanes_made(lot), made, "a lane made in the step");
    Ok(())
}

/// A trim that gives everything back leaves no room to say again in: no lane is made ready, the
/// step that writes raises the marks.
#[test]
fn no_lane_is_made_ready_at_no_room() -> Outcome {
    let account = t3dd_alloc::declare_account("test.frame.no_room")?;
    let mut reserves = PublishReserves::default();
    reserves.mark_placements(16, account);
    let _bytes = reserves.trim((None, None), (0, false), &mut [], None);
    assert_eq!(reserves.transforms.room(), 0);
    let mut slot = FrameSlot::new(TrackId::MAIN, 4);
    let room = &mut crate::publish::PublicationRoom::default();
    reserves.ready_pieces(&mut slot, ([1_000, 0], 1), None, room);
    assert!(!reserves.holds_pieces());
    Ok(())
}

/// The step that says again what a late view missed fails after node 9, a jump in a lane its case
/// filled: the launch that takes the lanes back throws the round first, and the next step publishes
/// the jump.
#[test]
fn a_jump_in_a_lane_of_a_failed_late_step_is_published_again() -> Outcome {
    /// Fixed (test): the room of the lanes, many times less than the rows of the scene.
    const ROOM: usize = 16;
    let mut world = world(SMALL_L1D)?;
    let rows = row_of(&mut world, ENTITIES)?;
    let jumper = *rows.first().ok_or("a row")?;
    let (node, feed) = bound_node(&world, 1)?;
    let (version, _) = played(&node, &mut world, 1)?;
    let _ = handed_over(&feed, version)?;
    let account = t3dd_alloc::declare_account("test.frame.late_jump")?;
    let mut reserves = PublishReserves::default();
    reserves.mark_placements(ROOM, account);
    let lanes = rows.len().div_ceil(ROOM);
    reserves
        .pieces
        .transforms
        .fill(lanes, &mut reserves.transforms);
    feed.output.begin(1)?;
    feed.output.write(0, |case| {
        case.transforms.open = t3dd_alloc::FrameBuffer::new(account, ROOM);
    })?;
    feed.close_round();
    feed.rejoin(feed.cursor(), &mut reserves);
    world.mark_jump_now(jumper)?;
    let all: BTreeSet<EntityHandle> = rows.iter().copied().collect();
    shift_in::<GlobalPlacement>(&mut world, &all, 50.0, |global| &mut global.position)?;
    let _failed = played(&node, &mut world, 2)?;
    assert!(!world.jumped(jumper)?, "the walk cleared its bit");
    feed.take_pieces(&mut reserves);
    assert!(feed.pieces()?.is_empty(), "the lanes taken back");
    let (version, _) = played(&node, &mut world, 3)?;
    let index = jumper.raw().index();
    let record = handed_over(&feed, version)?
        .into_iter()
        .find(|record| record.instance == index)
        .ok_or("the record of the jumper")?;
    assert!(record.has(flags::TELEPORT), "its jump lost");
    Ok(())
}

/// The lanes made ready for a step that says again go back to the spares when that step never came,
/// its lot cut short: the next launch takes them.
#[test]
fn the_lanes_of_a_late_step_that_never_came_go_back() -> Outcome {
    let account = t3dd_alloc::declare_account("test.frame.late_cut")?;
    let mut reserves = PublishReserves::default();
    reserves.transforms.note_step(1, 16, account);
    let _made = reserves.transforms.fill(8);
    let spares = reserves.transforms.spares();
    let mut slot = FrameSlot::new(TrackId::MAIN, 4);
    let room = &mut crate::publish::PublicationRoom::default();
    reserves.ready_pieces(&mut slot, ([64, 0], 1), None, room);
    assert!(reserves.holds_pieces() && reserves.transforms.spares() < spares);
    let order = crate::ring::RingOrder::new(0, 0);
    let mut ring = crate::ring::FrameRing::new(TrackId::MAIN, 3, 4, order).map_err(|_| "a ring")?;
    reserves.follow_ring(&mut ring);
    assert!(!reserves.holds_pieces());
    assert_eq!(reserves.transforms.spares(), spares);
    Ok(())
}

/// A complete publication, opened while a view is late, leaves nothing to say again.
#[test]
fn a_complete_publication_leaves_nothing_to_say_again() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let _ = row_of(&mut world, ENTITIES)?;
    let (node, feed) = bound_node(&world, 1)?;
    feed.rejoin(
        PublishCursor::at(world.version()),
        &mut PublishReserves::default(),
    );
    let _complete = played(&node, &mut world, 1)?;
    assert!(!feed.rejoins(), "said by the complete publication");
    Ok(())
}

/// A step that raises the room raises the lanes made ready for the step of its lot that says again,
/// still to come, and leaves the spares whole.
#[test]
fn a_rise_raises_the_lanes_made_ready() -> Outcome {
    let mut world = world(SMALL_L1D)?;
    let _ = row_of(&mut world, ENTITIES)?;
    let (node, feed) = bound_node(&world, 1)?;
    let (version, _) = played(&node, &mut world, 1)?;
    let account = t3dd_alloc::declare_account("test.frame.late_rise")?;
    let mut reserves = PublishReserves::default();
    reserves.mark_placements(16, account);
    let ready = &mut reserves.pieces.transforms;
    ready.fill(2, &mut reserves.transforms);
    let mut slot = FrameSlot::new(TrackId::MAIN, 4);
    let step = VersionRange::starting(version, 2);
    let _ = feed.hand_over(Some(&mut slot), Some(step), &mut reserves)?;
    let room = reserves.transforms.room();
    assert!(room > 16, "the room rose");
    assert_eq!(reserves.transforms.spares(), 3, "a spare for each step");
    let mut ready = reserves.pieces.transforms.drain();
    assert!(ready.all(|lane| lane.capacity() >= room));
    Ok(())
}

/// More steps of spares asked, the marks where they were: the spares of those steps are made, and
/// none for the lanes the slots hold already.
#[test]
fn more_steps_of_spares_make_no_lane_for_the_slots() -> Outcome {
    /// Fixed (test): the steps a slot of the test holds.
    const STEPS: usize = 8;
    let account = t3dd_alloc::declare_account("test.frame.more_spares")?;
    let mut reserves = PublishReserves::default();
    let reserve = &mut reserves.transforms;
    reserve.follow_ring(3, None);
    reserve.note_step(1, 16, account);
    let _made = reserve.fill(4);
    for _ in 0..3 {
        let mut slot = FrameSlot::new(TrackId::MAIN, STEPS);
        slot.publication_mut()
            .transforms_mut()
            .settle(reserve, STEPS);
    }
    for steps in [4, 6] {
        let _made = reserve.fill(steps);
        assert_eq!(reserve.spares(), steps);
    }
    Ok(())
}

/// What came between the last step of a slot and the launch of its next lot.
#[derive(Clone, Copy, Debug)]
enum Between {
    Nothing,
    Rise,
    Trim,
}

/// Each `Between`, the spares of the reserve there, then away.
fn before_the_launch() -> impl Iterator<Item = (Between, bool)> {
    [Between::Nothing, Between::Rise, Between::Trim]
        .into_iter()
        .flat_map(|one| [(one, true), (one, false)])
}

/// The lanes a consumer took and gave none for are made at the launch of the next lot of the slot,
/// whatever moved the marks since: its step allocates nothing, the spares stay whole, and the slot
/// tells no shape before that step.
#[test]
fn lanes_a_consumer_took_are_made_before_the_step() -> Outcome {
    /// Fixed (test): the steps a slot of the test holds.
    const STEPS: usize = 4;
    let account = t3dd_alloc::declare_account("test.frame.late_taken")?;
    let case_of = || {
        let mut case = t3dd_alloc::FrameBuffer::new(account, 64);
        case.push(TransformRecord::default());
        case
    };
    for (between, full) in before_the_launch() {
        let mut reserves = PublishReserves::default();
        reserves.transforms.follow_ring(1, None);
        let mut slot = FrameSlot::new(TrackId::MAIN, STEPS);
        // The lanes of the slot taken for an empty vector after each lot: the second one takes the
        // part the reserve kept for the slot.
        for _ in 0..2 {
            lot_of_one_step(&mut slot, &mut case_of(), &mut reserves);
            let family = slot.publication_mut().transforms_mut().family_mut();
            family.take_family(&mut Vec::new());
        }
        slot.restart(TickIndex(1));
        let spares = reserves.transforms.spares();
        match between {
            Between::Nothing => {}
            Between::Rise => {
                reserves.transforms.note_step(1, 128, account);
                let _made = reserves.transforms.fill(STEPS - 1);
            }
            Between::Trim => {
                let _bytes = reserves.trim((None, None), (1_000, false), &mut [], None);
            }
        }
        if !full {
            // The spares away, as after a long delay.
            let held = reserves.transforms.spares();
            let away = &mut reserves.pieces.transforms;
            away.fill(held, &mut reserves.transforms);
        }
        let told = slot.publication().transforms().family().shape();
        reserves.make_missing(&mut slot);
        let shape = slot.publication().transforms().family().shape();
        assert_eq!(shape, told, "a shape told before the step: {between:?}");
        let mut case = case_of();
        let counted = t3dd_base::test_support::allocations_of!(|| {
            lot_of_one_step(&mut slot, &mut case, &mut reserves);
        });
        assert_eq!(
            counted, 0,
            "a lane made in the step, spares full: {full}, between: {between:?}"
        );
        if full {
            assert_eq!(
                reserves.transforms.spares(),
                spares,
                "a spare lost: {between:?}"
            );
        }
    }
    Ok(())
}

/// The lanes of a channel a consumer took and gave none for are made at the launch of the next lot
/// of the slot, as those of the placements are: its step allocates nothing, whatever moved the
/// marks since and whether the spares are there.
#[test]
fn channel_lanes_a_consumer_took_are_made_before_the_step() {
    /// Fixed (test): the steps a slot of the test holds.
    const STEPS: usize = 4;
    /// Fixed (test): the room of the cases of the channel, and the need that raises it.
    const ROOM: usize = 64;
    const RAISED: usize = 2 * ROOM;
    let channel = crate::test_support::test_channel("test.frame.late_taken_channel");
    let rank = channel.rank().raw();
    let account = channel.account();
    let cases_of = || {
        [(); 2].map(|()| {
            let mut case = t3dd_alloc::FrameBuffer::new(account, RAISED);
            case.push(1_u32);
            case
        })
    };
    // A lot of one step that writes both families of the channel.
    let lot = |slot: &mut FrameSlot,
               [head, blocks]: &mut [t3dd_alloc::FrameBuffer<u32>; 2],
               reserves: &mut PublishReserves| {
        slot.restart(TickIndex(0));
        let channels = slot.publication_mut().channels_mut();
        reserves.channels.ready_table(channels);
        let Some(reserve) = reserves.channels.of(channel) else {
            panic!("the reserves of the channel");
        };
        let Some(lanes) = channels.lanes_mut(channel, reserve) else {
            panic!("the lanes of the channel");
        };
        for (family, case, reserve) in [
            (&mut lanes.head, head, &mut reserve.head),
            (&mut lanes.blocks, blocks, &mut reserve.blocks),
        ] {
            family.exchange_reserved(case, ROOM, reserve);
            reserve.note_case(ROOM);
        }
        let _rooms = reserves.channels.end_step(rank, channels, STEPS - 1);
        assert!(slot.close_tick(crate::clock::SimClock::default()).is_ok());
    };
    for (between, full) in before_the_launch() {
        let mut reserves = PublishReserves::default();
        reserves.channels.follow_ring(1, 1);
        let mut slot = FrameSlot::new(TrackId::MAIN, STEPS);
        // The lanes of the slot taken for an empty package after each lot.
        for _ in 0..2 {
            lot(&mut slot, &mut cases_of(), &mut reserves);
            let mut empty = KeptLane::empty::<u32>(account, STEPS);
            let channels = slot.publication_mut().channels_mut();
            assert!(channels.take_lane(rank, &mut empty, 1), "lanes to take");
        }
        slot.restart(TickIndex(1));
        if let Between::Trim = between {
            let _bytes = reserves.trim((None, None), (1_000, false), &mut [], None);
        }
        let Some(reserve) = reserves.channels.of(channel) else {
            panic!("the reserves of the channel");
        };
        for family in [&mut reserve.head, &mut reserve.blocks] {
            if let Between::Rise = between {
                family.note_step(1, RAISED, account);
                let _made = family.fill(STEPS - 1);
            }
            if !full {
                // The spares away, as after a long delay.
                for _ in 0..family.spares() {
                    drop(family.spare_or_made());
                }
            }
        }
        reserves.make_missing(&mut slot);
        let mut cases = cases_of();
        let counted = t3dd_base::test_support::allocations_of!(|| {
            lot(&mut slot, &mut cases, &mut reserves);
        });
        assert_eq!(
            counted, 0,
            "a lane made in the step, spares full: {full}, between: {between:?}"
        );
    }
}

/// Three backlogs as deep as a slot holds in a ring whose stages show every step, the first read
/// and its slot free: the launch of the next lot takes its lanes back, and the third, in a slot
/// already taken, allocates nothing.
#[test]
fn the_lanes_of_a_backlog_read_serve_another_slot() {
    /// Fixed (test): the steps a slot of the test holds.
    const STEPS: usize = 8;
    let Ok(account) = t3dd_alloc::declare_account("test.frame.backlogs_in_turn") else {
        panic!("an account");
    };
    let order = crate::ring::RingOrder::new(1, 1);
    let Ok(mut ring) = crate::ring::FrameRing::new(TrackId::MAIN, 3, STEPS, order) else {
        panic!("a ring");
    };
    let mut reserves = PublishReserves::default();
    reserves.follow_ring(&mut ring);
    let mut case = t3dd_alloc::FrameBuffer::new(account, 64);
    case.push(TransformRecord::default());
    let mut backlog = |slot: &mut FrameSlot, reserves: &mut PublishReserves| {
        slot.restart(TickIndex(0));
        for _ in 0..STEPS {
            let reserve = &mut reserves.transforms;
            let lanes = slot.publication_mut().transforms_mut();
            lanes.settle(reserve, STEPS);
            if case.is_empty() {
                case.push(TransformRecord::default());
            }
            lanes.exchange_reserved(&mut case, reserve);
            case.recycle();
            reserve.note_step(1, 1, account);
            let _made = reserve.fill(STEPS - 1);
            assert!(slot.close_tick(crate::clock::SimClock::default()).is_ok());
        }
    };
    let mut slots: Vec<FrameSlot> = (0..3)
        .filter_map(|_| ring.take_for_steps(TickIndex(0)))
        .collect();
    let [first, second, third] = &mut slots[..] else {
        panic!("three slots");
    };
    // Warm: every slot took its part.
    for slot in [&mut *first, &mut *second, &mut *third] {
        lot_of_one_step(
            slot,
            &mut t3dd_alloc::FrameBuffer::new(account, 64),
            &mut reserves,
        );
    }
    backlog(first, &mut reserves);
    backlog(second, &mut reserves);
    let read = slots.remove(0);
    ring.publish(read, &[]);
    let mut image = Vec::new();
    // In lockstep, so that the stage takes the only slot published.
    ring.take_for_image(0, true, |slot| {
        image.push(slot);
        Ok(())
    });
    assert_eq!(image.len(), 1, "the first backlog read");
    for slot in image {
        ring.read_by(slot, 0, &[]);
    }
    let third = slots.last_mut();
    let counted = t3dd_base::test_support::allocations_of!(|| {
        reserves.follow_ring(&mut ring);
        if let Some(third) = third {
            backlog(third, &mut reserves);
        }
    });
    assert_eq!(counted, 0, "a third backlog allocated");
}

/// A step of fewer parts raises the room: the cases past its parts, which a later step of more
/// parts hands over, hold it too; a case never used is not made.
#[test]
fn the_cases_past_the_parts_of_a_rise_hold_the_room() -> Outcome {
    let account = t3dd_alloc::declare_account("test.frame.idle_cases")?;
    let cases = core::num::NonZeroU32::new(4).ok_or("cases")?;
    let feed = PublishFeed::new(PublishPolicy::EveryStep, cases, account);
    feed.output.begin(3)?;
    for part in 0..3 {
        feed.output.write(part, |case| {
            case.transforms.open = t3dd_alloc::FrameBuffer::new(account, 4);
        })?;
    }
    let mut reserves = PublishReserves::default();
    reserves.transforms.note_step(1, 64, account);
    feed.output.begin(1)?;
    feed.raise_cases(&reserves, 1)?;
    feed.output.begin(4)?;
    let mut rooms = Vec::new();
    for part in 0..4 {
        feed.output
            .write(part, |case| rooms.push(case.transforms.open.capacity()))?;
    }
    assert_eq!(rooms, [64, 64, 64, 0]);
    Ok(())
}

/// A stage taken out then added again after a trim: the spares of its backlogs are made with it
/// once more, so that the next step makes none. Spares the reserve has no room for are given back
/// at the next step, never kept by the ring.
#[test]
fn a_stage_added_again_after_a_trim_has_its_spares_made_with_it() {
    /// Fixed (test): the steps a slot of the test holds.
    const STEPS: usize = 8;
    let Ok(account) = t3dd_alloc::declare_account("test.frame.stage_added_again") else {
        panic!("an account");
    };
    let (none, skipping) = (
        crate::ring::RingOrder::new(0, 0),
        crate::ring::RingOrder::new(1, 0),
    );
    let Ok(mut ring) = crate::ring::FrameRing::new(TrackId::MAIN, 3, STEPS, none) else {
        panic!("a ring");
    };
    let mut reserves = PublishReserves::default();
    let mut case = t3dd_alloc::FrameBuffer::new(account, 64);
    let mut lot = |ring: &mut crate::ring::FrameRing, reserves: &mut PublishReserves| {
        reserves.follow_ring(ring);
        let Some(mut slot) = ring.take_for_steps(TickIndex(0)) else {
            panic!("a slot");
        };
        case.recycle();
        case.push(TransformRecord::default());
        lot_of_one_step(&mut slot, &mut case, reserves);
        ring.publish(slot, &[]);
    };
    for _ in 0..4 {
        lot(&mut ring, &mut reserves);
    }
    for round in 0..2 {
        ring.reorder(skipping, &[]);
        ring.grow_to(3);
        let counted = t3dd_base::test_support::allocations_of!(|| {
            lot(&mut ring, &mut reserves);
        });
        assert_eq!(counted, 0, "the stage added, round {round}");
        assert!(ring.ahead_mut().0.is_empty(), "the spares made ahead taken");
        // The stage taken out, its slot free again, then a trim.
        ring.reorder(none, &[0]);
        let mut lent = Vec::new();
        ring.lend_free(&mut lent, &mut reserves);
        let mut kept = None;
        for slot in &mut lent {
            let (_, transforms, _) =
                slot.trim_measured(1_000, reserves.reserved(), &mut GoneLanes::default());
            kept = crate::publish::KeptLanes::join(kept, transforms);
        }
        let _bytes = reserves.trim((kept, None), (1_000, false), &mut lent, None);
        ring.take_back_lent(&mut lent);
    }
}

/// The marks rose in the lot out while a stage was added: the spares made with it do not fit the
/// reserve. The next step gives them back, and the ring keeps none.
#[test]
fn spares_made_ahead_that_do_not_fit_are_given_back() {
    /// Fixed (test): the steps a slot of the test holds, and the lanes the step that rises writes.
    const STEPS: usize = 8;
    const WIDE: usize = 16;
    let Ok(account) = t3dd_alloc::declare_account("test.frame.spares_that_do_not_fit") else {
        panic!("an account");
    };
    let mut reserve = super::LaneReserve::<TransformRecord>::default();
    reserve.follow_ring(3, None);
    reserve.follow_backlogs(1, &mut Vec::new());
    reserve.note_step(WIDE, 1, account);
    let _made = reserve.fill(STEPS - 1);
    let mut ahead: Vec<_> = (0..STEPS)
        .map(|_| t3dd_alloc::FrameBuffer::new(account, 64))
        .collect();
    reserve.follow_backlogs(3, &mut ahead);
    assert!(ahead.is_empty(), "none left to the ring");
    let _made = reserve.fill(STEPS - 1);
    let spares = u64::try_from(reserve.spares() * size_of::<TransformRecord>()).unwrap_or(0);
    assert_eq!(
        account.stats().reserved_bytes,
        spares,
        "only the spares held"
    );
}
