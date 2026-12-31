//! The tests of the lot ecs-L10c of `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/020-decoupage-en-lots.md` (precision 75 point 16): the two forms of the photo of
//! a block, the links given back by a going back, and the content of a cell that its service no
//! longer gives.
#![cfg(feature = "rollback")]

#[path = "common/rewind.rs"]
#[expect(
    dead_code,
    reason = "the bench of the going back is shared by the programs of tests; these run no system alone"
)]
mod rewind;

use core::cell::Cell;

use t3dd_base::TickIndex;
use t3dd_base::test_support::{Outcome, allocations_of};
use t3dd_collections::ContentHash;
use t3dd_ecs::rollback::{
    CellContent, EcsRollbackSettings, PhotoCosts, RollbackScope, calibrate_photo,
};
use t3dd_ecs::{
    BatchOrigin, CellKey, Component, ComponentKey, CreationBatch, EcsError, EntityHandle,
    FingerprintForm, ReflectedValues, RelationOrder, SystemId, TypeRegistry, World, component_set,
};
use t3dd_reflect::{Reflect, value_as};
use t3dd_settings::SettingValue;
use t3dd_tasks::NodeRank;

use rewind::{last_photo_allocations, open_window, open_window_with, read, step};

/// A speed, predicted.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "photo.speed")]
#[component(predicted)]
struct Speed(i64);

/// A place among the sources of a target, predicted.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "photo.rank")]
#[component(
    predicted,
    relation(targets = "one", on_target_destroyed = "remove", ordered)
)]
struct Rank(u32);

impl RelationOrder for Rank {
    fn order_key(&self) -> u32 {
        self.0
    }
}

/// A link to several targets, kept without its target once it is destroyed, predicted.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "photo.aims")]
#[component(
    predicted,
    relation(targets = "many", on_target_destroyed = "keep_dangling")
)]
struct Aims(u32);

/// A link of a source destroyed with its target, predicted.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "photo.tied")]
#[component(
    predicted,
    relation(targets = "one", on_target_destroyed = "destroy_source")
)]
struct Tied(u32);

/// A link not predicted.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "photo.likes")]
#[component(relation(targets = "many", on_target_destroyed = "remove"))]
struct Likes(u32);

/// The types of the tests.
static PHOTO: t3dd_ecs::ComponentSet = component_set!(photo: Speed, Rank, Aims, Tied, Likes);

/// A world of the types of the tests.
fn photo_world() -> Result<World, EcsError> {
    let mut types = TypeRegistry::new();
    types.declare(&t3dd_ecs::spatial::SPATIAL_TYPES);
    types.declare(&PHOTO);
    types.declare_resources(&t3dd_ecs::spatial::SPATIAL_RESOURCES);
    t3dd_ecs::test_support::test_world(types)
}

/// The key of `T` in `world`.
fn key_of<T: Component>(world: &World) -> Outcome<ComponentKey> {
    Ok(world.types().key_of::<T>().ok_or("a type of the tests")?)
}

/// `count` entities of a speed.
fn speeds(world: &mut World, count: i64) -> Result<Vec<EntityHandle>, EcsError> {
    (0..count)
        .map(|at| world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(at))])))
        .collect()
}

/// The links of the type `T` of `entities`: for each, its targets, then its sources, each with
/// its payload, in their order.
type LinksOf<T> = Vec<(Vec<(EntityHandle, T)>, Vec<(EntityHandle, T)>)>;

/// Reads them.
fn links_of<T: Component + Copy>(world: &World, entities: &[EntityHandle]) -> Outcome<LinksOf<T>> {
    let key = key_of::<T>(world)?;
    let mut all = Vec::new();
    for &entity in entities {
        let (mut targets, mut sources) = (Vec::new(), Vec::new());
        world.for_each_target(key, entity, &mut |target, payload| {
            targets.extend(value_as::<T>(payload).map(|payload| (target, *payload)));
        })?;
        world.for_each_source(key, entity, &mut |source, payload| {
            sources.extend(value_as::<T>(payload).map(|payload| (source, *payload)));
        })?;
        all.push((targets, sources));
    }
    Ok(all)
}

/// Names `again` in `links` wherever they name `undone`.
fn renamed(links: &mut LinksOf<Tied>, undone: EntityHandle, again: EntityHandle) {
    for (targets, sources) in links {
        for (entity, _) in targets.iter_mut().chain(sources) {
            if *entity == undone {
                *entity = again;
            }
        }
    }
}

/// Every link of the predicted types of `entities`.
type EveryLink = (LinksOf<Rank>, LinksOf<Aims>, LinksOf<Tied>);

/// Reads them.
fn every_link(world: &World, entities: &[EntityHandle]) -> Outcome<EveryLink> {
    Ok((
        links_of(world, entities)?,
        links_of(world, entities)?,
        links_of(world, entities)?,
    ))
}

/// What one step does to the world.
type Step<'a> = &'a dyn Fn(&mut World) -> Result<(), EcsError>;

#[test]
fn predicted_link_accepted() -> Outcome {
    let world = photo_world()?;
    let rank = key_of::<Rank>(&world)?;
    assert!(world.types().decl(rank)?.predicted);
    Ok(())
}

#[test]
fn relation_rollback_exact() -> Outcome {
    let mut world = photo_world()?;
    let (rank, aims, tied) = (
        key_of::<Rank>(&world)?,
        key_of::<Aims>(&world)?,
        key_of::<Tied>(&world)?,
    );
    let all = speeds(&mut world, 10)?;
    let &[a, b, c, d, e, f, g, h, i, j] = all.as_slice() else {
        return Err("ten entities".into());
    };
    for (source, order) in [(b, 3), (c, 1), (d, 2)] {
        world.relate_now(rank, source, a, &Rank(order))?;
    }
    for target in [f, g, h] {
        world.relate_now(aims, e, target, &Aims(1))?;
    }
    world.relate_now(tied, i, j, &Tied(1))?;
    open_window(&mut world, 16, RollbackScope::All)?;
    let mut seen = vec![every_link(&world, &all)?];
    let last_born = Cell::new(EntityHandle::DANGLING);
    let steps: [Step<'_>; 7] = [
        // The first of the ring of a target undone, and one linked in the middle.
        &|world| {
            world.unrelate_now(rank, c, a)?;
            world.relate_now(rank, e, a, &Rank(2))
        },
        // A payload that moves its pair, and one that replaces its target.
        &|world| {
            world.relate_now(rank, b, a, &Rank(0))?;
            world.relate_now(rank, d, f, &Rank(9))
        },
        // Two targets destroyed: their pairs dangle.
        &|world| {
            world.destroy_now(g)?;
            world.destroy_now(f)
        },
        // The source of the pairs that dangle destroyed.
        &|world| world.destroy_now(e),
        // The target of an ordered link destroyed.
        &|world| world.destroy_now(a),
        // A target that takes its source with it.
        &|world| world.destroy_now(j),
        // A link to an entity born in the step.
        &|world| {
            let born = world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(0))]))?;
            last_born.set(born);
            world.relate_now(tied, h, born, &Tied(2))
        },
    ];
    for (at, play) in steps.iter().enumerate() {
        step(&mut world, u64::try_from(at)? + 1, play)?;
        seen.push(every_link(&world, &all)?);
    }
    assert!(!world.contains(i));
    // Back one step at a time, then forward again and back at once.
    for at in (0..seen.len()).rev() {
        let report = world.rollback_to(TickIndex(u64::try_from(at)?))?;
        assert_eq!(Some(&every_link(&world, &all)?), seen.get(at), "step {at}");
        assert_eq!(
            report.links > 0,
            at + 1 < seen.len(),
            "step {at}: {report:?}"
        );
    }
    // Played again, the steps give the same links to the same handles, but for the entity born in
    // them: its birth was undone, so it is born again under a new handle, and the one undone names
    // nothing for ever (§3.17.2, « Revenir au pas N »).
    let undone = last_born.get();
    assert!(!world.contains(undone));
    for (at, play) in steps.iter().enumerate() {
        step(&mut world, u64::try_from(at)? + 1, play)?;
        let mut before = seen.get(at + 1).ok_or("a step")?.clone();
        renamed(&mut before.2, undone, last_born.get());
        assert_eq!(every_link(&world, &all)?, before, "step {at} again");
    }
    assert_ne!(last_born.get(), undone);
    assert!(world.contains(last_born.get()) && !world.contains(undone));
    world.rollback_to(TickIndex(0))?;
    assert_eq!(Some(&every_link(&world, &all)?), seen.first());
    Ok(())
}

#[test]
fn links_without_their_target_come_back_in_their_order() -> Outcome {
    let mut world = photo_world()?;
    let aims = key_of::<Aims>(&world)?;
    let all = speeds(&mut world, 5)?;
    let &[source, a, b, c, stays] = all.as_slice() else {
        return Err("five entities".into());
    };
    for (target, mark) in [(a, 1), (b, 2), (c, 3), (stays, 4)] {
        world.relate_now(aims, source, target, &Aims(mark))?;
    }
    // Neither is followed; one has a link without its target already.
    let apart = world.create_now(&mut ReflectedValues(&[]))?;
    let passing = world.create_now(&mut ReflectedValues(&[]))?;
    world.relate_now(aims, apart, a, &Aims(8))?;
    for target in [a, b, c] {
        world.destroy_now(target)?;
    }
    open_window(&mut world, 8, RollbackScope::All)?;
    let before = links_of::<Aims>(&world, &[source, stays, apart])?;
    step(&mut world, 1, |world| world.destroy_now(source))?;
    // A target born and linked, a target not followed linked then destroyed, by a source followed
    // and by one that is not: nothing of them stays.
    step(&mut world, 2, |world| {
        let born = world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(0))]))?;
        world.relate_now(aims, stays, born, &Aims(5))?;
        world.relate_now(aims, apart, born, &Aims(6))?;
        world.relate_now(aims, stays, passing, &Aims(7))
    })?;
    step(&mut world, 3, |world| world.destroy_now(passing))?;
    assert_eq!(links_of::<Aims>(&world, &[stays])?[0].0.len(), 2);
    world.rollback_to(TickIndex(1))?;
    world.rollback_to(TickIndex(0))?;
    assert_eq!(links_of::<Aims>(&world, &[source, stays, apart])?, before);
    Ok(())
}

#[test]
fn a_link_passed_to_a_target_not_followed_comes_back() -> Outcome {
    let mut world = photo_world()?;
    let rank = key_of::<Rank>(&world)?;
    let [followed] = speeds(&mut world, 1)?[..] else {
        return Err("one entity".into());
    };
    // Without a predicted type, the scope `all` follows neither.
    let (source, other) = (
        world.create_now(&mut ReflectedValues(&[]))?,
        world.create_now(&mut ReflectedValues(&[]))?,
    );
    let all = [followed, source, other];
    world.relate_now(rank, source, followed, &Rank(1))?;
    open_window(&mut world, 8, RollbackScope::All)?;
    let before = links_of::<Rank>(&world, &all)?;
    step(&mut world, 1, |world| {
        world.relate_now(rank, source, other, &Rank(2))
    })?;
    step(&mut world, 2, |world| {
        world.relate_now(rank, source, followed, &Rank(3))
    })?;
    world.rollback_to(TickIndex(1))?;
    assert_eq!(
        links_of::<Rank>(&world, &[source])?[0].0,
        [(other, Rank(2))]
    );
    world.rollback_to(TickIndex(0))?;
    assert_eq!(links_of::<Rank>(&world, &all)?, before);
    Ok(())
}

#[test]
fn an_entity_brought_back_finds_its_links_not_predicted() -> Outcome {
    let mut world = photo_world()?;
    let likes = key_of::<Likes>(&world)?;
    let all = speeds(&mut world, 3)?;
    let &[a, b, c] = all.as_slice() else {
        return Err("three entities".into());
    };
    world.relate_now(likes, a, b, &Likes(1))?;
    world.relate_now(likes, c, a, &Likes(2))?;
    open_window(&mut world, 8, RollbackScope::All)?;
    let before = links_of::<Likes>(&world, &all)?;
    step(&mut world, 1, |world| world.destroy_now(a))?;
    // A link not predicted made between entities that stay is not undone.
    step(&mut world, 2, |world| {
        world.relate_now(likes, b, c, &Likes(3))
    })?;
    world.rollback_to(TickIndex(1))?;
    assert_eq!(links_of::<Likes>(&world, &[b])?[0].0, [(c, Likes(3))]);
    world.unrelate_now(likes, b, c)?;
    world.rollback_to(TickIndex(0))?;
    assert_eq!(links_of::<Likes>(&world, &all)?, before);
    Ok(())
}

#[test]
fn the_links_allocate_nothing_once_warm() -> Outcome {
    let mut world = photo_world()?;
    let rank = key_of::<Rank>(&world)?;
    let all = speeds(&mut world, 41)?;
    let (&target, sources) = all.split_first().ok_or("entities")?;
    let (at_once, deferred) = sources.split_at(20);
    let writer = world.add_writer(SystemId(NodeRank(1)))?;
    open_window(&mut world, 4, RollbackScope::All)?;
    // The links written in the step, at once and by the deferred changes of a system, made,
    // undone and given another payload while the window notes them; then the photo.
    let mut last = (u64::MAX, u64::MAX);
    for tick in 1..40_u64 {
        let order = Rank(u32::from(tick % 2 == 0));
        let mut written = 0;
        step(&mut world, tick, |world| {
            let mut done = Ok(());
            written = allocations_of!(|| {
                done = (|| {
                    for (at, &source) in at_once.iter().enumerate() {
                        if at % 2 == 0 {
                            world.unrelate_now(rank, source, target)?;
                        }
                        world.relate_now(rank, source, target, &order)?;
                    }
                    world.begin_writes(writer, 1)?;
                    world.write_deferred(writer, 0, 0, &mut |changes| {
                        for (at, &source) in deferred.iter().enumerate() {
                            if at % 2 == 0 {
                                changes.unrelate::<Rank>(source, target);
                            }
                            changes.relate(source, target, order);
                        }
                    })?;
                    world.write_queued_now().map(|_| ())
                })();
            });
            done
        })?;
        last = (written, last_photo_allocations());
    }
    assert_eq!(links_of::<Rank>(&world, &[target])?[0].1.len(), 40);
    assert_eq!(last, (0, 0));
    Ok(())
}

/// A world whose rows of a speed change by a tenth, a half, all, then twice by the same tenth,
/// at `costs`: what each step back gives, and the rows the photos kept. A photo
/// reads again the rows written at its own version (`TypedPhoto::since`), as those of a step are
/// here: the first reads every row, made at the version the window opened at, and the fourth
/// those of the third. The fifth alone sees a tenth.
fn played(costs: Option<PhotoCosts>, margin: Option<f64>) -> Outcome<(Vec<ContentHash>, u64)> {
    let mut world = photo_world()?;
    let all = speeds(&mut world, 1_000)?;
    let window = (
        EcsRollbackSettings::WINDOW_TICKS_NAME,
        SettingValue::Unsigned(16),
    );
    let margin = margin.map(|margin| {
        (
            EcsRollbackSettings::BLOCK_COPY_MARGIN_NAME,
            SettingValue::Float(margin),
        )
    });
    let values: Vec<_> = [Some(window), margin].into_iter().flatten().collect();
    open_window_with(&mut world, &values, RollbackScope::All)?;
    if let Some(costs) = costs {
        world.set_photo_costs(costs)?;
    }
    for (tick, every) in [(1_u64, 10), (2, 2), (3, 1), (4, 10), (5, 10)] {
        step(&mut world, tick, |world| {
            for (at, &entity) in all.iter().enumerate() {
                if at % every == 0 {
                    world.insert_now(entity, Speed(i64::try_from(tick).unwrap_or(0) * 7_000))?;
                }
            }
            Ok(())
        })?;
    }
    let mut kept = 0_u64;
    let mut given = Vec::new();
    for tick in (0..5_u64).rev() {
        kept += u64::from(world.rollback_to(TickIndex(tick))?.rows);
        given.push(world.fingerprint(FingerprintForm::Layout)?);
        let mut sum = 0;
        for &entity in &all {
            sum += read::<Speed>(&world, entity)?.ok_or("a speed")?.0;
        }
        if tick == 0 {
            assert_eq!(sum, (0..1_000).sum::<i64>());
        }
    }
    Ok((given, kept))
}

/// Costs that keep whole a block of which more than `share` of the rows changed.
fn past(share: f64) -> PhotoCosts {
    PhotoCosts {
        row_ns: 1.0,
        block_ns: share,
    }
}

#[test]
fn photo_forms_agree() -> Outcome {
    let (rows, least) = played(None, None)?;
    let (blocks, most) = played(Some(past(0.01)), None)?;
    let (mixed, _) = played(Some(past(0.3)), None)?;
    assert_eq!(blocks, rows);
    assert_eq!(mixed, rows);
    // The two forms were taken: a block kept whole holds the rows that did not change too.
    assert!(most > least, "{most} rows by blocks, {least} by marks");
    Ok(())
}

#[test]
fn the_margin_moves_the_choice_of_the_form() -> Outcome {
    // A tenth of the rows, past 0.05: blocks; the margin at its most asks for a fifth.
    let (sooner, blocks) = played(Some(past(0.05)), Some(1.0))?;
    let (later, rows) = played(Some(past(0.05)), Some(4.0))?;
    assert_eq!(sooner, later);
    assert!(blocks > rows, "{blocks} rows, {rows} with the margin");
    Ok(())
}

#[test]
fn the_costs_of_the_forms_are_timed_and_checked() -> Outcome {
    let mut world = photo_world()?;
    let spatial = t3dd_ecs::settings::EcsSpatialSettings {
        calibration_nodes: 256,
        calibration_rounds: 1,
        ..t3dd_ecs::settings::EcsSpatialSettings::default()
    };
    let costs = calibrate_photo(world.types(), world.rules(), &spatial)?;
    assert!(costs.row_ns > 0.0 && costs.block_ns > 0.0, "{costs:?}");
    world.set_photo_costs(costs)?;
    for refused in [0.0, -1.0, f64::NAN, f64::INFINITY] {
        assert!(
            world
                .set_photo_costs(PhotoCosts {
                    block_ns: refused,
                    ..costs
                })
                .is_err()
        );
    }
    Ok(())
}

/// A service that gives the content of one version alone.
struct OneVersion(ContentHash);

impl CellContent for OneVersion {
    fn gives(&self, _cell: CellKey, version: ContentHash) -> bool {
        version == self.0
    }
}

#[test]
fn rollback_refused_when_cell_unavailable() -> Outcome {
    let mut world = photo_world()?;
    let speed = key_of::<Speed>(&world)?;
    let cell = CellKey::new(2, 3, 4, 5)?;
    let (baked, saved) = (ContentHash::of(b"baked"), ContentHash::of(b"saved"));
    open_window(&mut world, 8, RollbackScope::All)?;
    step(&mut world, 1, |_| Ok(()))?;
    step(&mut world, 2, |world| {
        let mut batch = CreationBatch::new(world.types());
        let section = batch.section(&[speed])?;
        batch.column(section, speed)?.push_reflected(&Speed(1))?;
        batch.group(&[(section, 0, 1)])?;
        let origin = BatchOrigin::Cell {
            cell,
            version: baked,
        };
        world.apply_creation_batch(&mut batch, origin)?;
        Ok(())
    })?;
    step(&mut world, 3, |_| Ok(()))?;
    let loaded = world.fingerprint(FingerprintForm::Layout)?;
    // Another version now: refused past the entry, the cell named, and nothing changed.
    world.set_cell_content(Some(Box::new(OneVersion(saved))));
    assert_eq!(
        world.rollback_to(TickIndex(1)).err(),
        Some(EcsError::RollbackCellUnavailable { cell })
    );
    assert_eq!(world.fingerprint(FingerprintForm::Layout)?, loaded);
    // A step at the entry or after it needs no cell again.
    world.rollback_to(TickIndex(2))?;
    // The same version given again: the world goes back.
    world.set_cell_content(Some(Box::new(OneVersion(baked))));
    world.rollback_to(TickIndex(1))?;
    assert_ne!(world.fingerprint(FingerprintForm::Layout)?, loaded);
    Ok(())
}
