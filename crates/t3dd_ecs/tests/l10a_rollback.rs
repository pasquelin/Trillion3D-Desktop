//! The tests of the lot ecs-L10a of `docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/008-multijoueur-par-defaut-et-liens-entre-entites.md` (§3.17.2, `020-decoupage-en-lots.md` precision 75): the photo of a
//! step, going back, the graveyard by the three paths, the floor and what raises it, the scope
//! `marked`, the resources `predicted`, and what none of it costs when the window is zero.
#![cfg(feature = "rollback")]

#[path = "l10a_rollback/commands.rs"]
mod commands;
#[path = "l10a_rollback/exact.rs"]
mod exact;
#[path = "l10a_rollback/hierarchy.rs"]
mod hierarchy;
#[path = "common/rewind.rs"]
mod rewind;
#[path = "l10a_rollback/support.rs"]
mod support;

#[path = "common/track.rs"]
#[expect(
    dead_code,
    reason = "the track of the tests is shared by every program of tests; these play no step by hand"
)]
mod track;

#[path = "common/runner.rs"]
#[expect(
    dead_code,
    reason = "the bench of a step is shared by the programs of tests; these use only `Runner` and `world_back`"
)]
mod runner;

use t3dd_base::TickIndex;
use t3dd_base::test_support::{Outcome, allocations_of};
use t3dd_ecs::rollback::{FloorReason, RollbackScope};
use t3dd_ecs::{BatchOrigin, Component, EcsError, Predicted, ReflectedValues, WorldSeed};

use support::{Badge, Load, Speed, Tag, open_window, read, rewind_world, speeds, step};

#[test]
fn snapshot_restore_roundtrip() -> Outcome {
    let mut world = rewind_world()?;
    open_window(&mut world, 16, RollbackScope::All)?;
    let mut made = Vec::new();
    step(&mut world, 1, |world| {
        for at in 0..4_i64 {
            made.push(world.create_now(&mut ReflectedValues(&[
                (Speed::DECL, &Speed(at)),
                (Tag::DECL, &Tag(10)),
            ]))?);
        }
        Ok(())
    })?;
    let at_one = speeds(&world, &made)?;
    let mut later = None;
    step(&mut world, 2, |world| {
        world.insert_now(made[0], Speed(100))?;
        world.insert_now(made[1], Speed(200))?;
        Ok(())
    })?;
    step(&mut world, 3, |world| {
        world.insert_now(made[0], Speed(101))?;
        world.destroy_now(made[2])?;
        later = Some(world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(7))]))?);
        world.remove_now(
            made[3],
            world.types().key_of::<Tag>().ok_or(EcsError::UnknownType)?,
        )?;
        Ok(())
    })?;
    step(&mut world, 4, |world| {
        world.insert_now(made[1], Speed(300))?;
        world.insert_now(made[3], Speed(33))?;
        Ok(())
    })?;
    let report = world.rollback_to(TickIndex(1))?;
    assert_eq!((report.from, report.to), (TickIndex(4), TickIndex(1)));
    assert_eq!(speeds(&world, &made)?, at_one);
    // The entity destroyed came back with its handle, the one born after went for good.
    assert!(world.contains(made[2]));
    assert!(!world.contains(later.ok_or("later")?));
    assert_eq!(report.deaths_undone, 1);
    assert_eq!(report.births_undone, 1);
    assert_eq!(report.removals_undone, 1);
    // Its component not predicted came back too: the whole entity.
    assert_eq!(read::<Tag>(&world, made[2])?, Some(Tag(10)));
    assert_eq!(read::<Tag>(&world, made[3])?, Some(Tag(10)));
    // Played again, the same steps give the same world.
    step(&mut world, 2, |world| {
        world.insert_now(made[0], Speed(100))?;
        Ok(())
    })?;
    world.rollback_to(TickIndex(1))?;
    assert_eq!(speeds(&world, &made)?, at_one);
    Ok(())
}

#[test]
fn rollback_costs_nothing_when_off() -> Outcome {
    let mut world = rewind_world()?;
    // The option built, the window zero: nothing captured, no going back, no sink.
    open_window(&mut world, 0, RollbackScope::All)?;
    assert_eq!(world.rollback_window(), 0);
    let entity = world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(1))]))?;
    step(&mut world, 1, |world| world.insert_now(entity, Speed(2)))?;
    assert_eq!(
        world.rollback_to(TickIndex(0)).err(),
        Some(EcsError::RollbackOff)
    );
    let index = entity.raw().index();
    world.destroy_now(entity)?;
    // No sink: the index goes straight to the free list.
    let next = world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(3))]))?;
    assert_eq!(next.raw().index(), index);
    let allocations = allocations_of!(|| {
        let _captured = world.capture_now();
    });
    assert_eq!(allocations, 0);
    assert_eq!(world.rollback_status().window, 0);
    Ok(())
}

#[test]
fn rollback_allocates_nothing() -> Outcome {
    let mut world = rewind_world()?;
    open_window(&mut world, 8, RollbackScope::All)?;
    let mut made = Vec::new();
    step(&mut world, 1, |world| {
        for at in 0..64_i64 {
            made.push(world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(at))]))?);
        }
        Ok(())
    })?;
    // Two rounds warm the room of the shadows and of the segments; the third allocates
    // nothing, neither the photo of a step nor the going back.
    let mut counted = (0, 0);
    for round in 0..3 {
        let mut photo_allocations = 0;
        for tick in 2..6_u64 {
            step(&mut world, tick, |world| {
                for (at, entity) in made.iter().enumerate() {
                    let value = i64::try_from(at).unwrap_or(0) * i64::try_from(tick).unwrap_or(0);
                    world.insert_now(*entity, Speed(value))?;
                }
                Ok(())
            })?;
            photo_allocations += support::last_photo_allocations();
        }
        let mut restored = Ok(());
        let restore_allocations = allocations_of!(|| {
            restored = world.rollback_to(TickIndex(1)).map(|_| ());
        });
        restored?;
        if round == 2 {
            counted = (photo_allocations, restore_allocations);
        }
    }
    assert_eq!(counted, (0, 0));
    Ok(())
}

#[test]
fn structure_rollback_allocates_nothing() -> Outcome {
    let mut world = rewind_world()?;
    open_window(&mut world, 8, RollbackScope::All)?;
    let tag = world.types().key_of::<Tag>().ok_or("tag")?;
    let speed = world.types().key_of::<Speed>().ok_or("speed")?;
    let mut kept = Vec::with_capacity(32);
    step(&mut world, 1, |world| {
        for at in 0..32_i64 {
            kept.push(world.create_now(&mut ReflectedValues(&[
                (Speed::DECL, &Speed(at)),
                (Tag::DECL, &Tag(1)),
            ]))?);
        }
        Ok(())
    })?;
    let mut born = Vec::with_capacity(16);
    // Rounds of births, deaths, additions and removals of entities followed, then a going
    // back: the first rounds warm the room (the graveyard, the records, the shadows); the last
    // allocates nothing, neither the changes followed (the observer, the graveyard), nor the
    // photo, nor the going back (an entity brought back, a birth undone, a component taken off
    // or given back).
    let mut last = (u64::MAX, u64::MAX, u64::MAX);
    for _round in 0..4 {
        born.clear();
        let mut changes = 0;
        let mut photos = 0;
        step(&mut world, 2, |world| {
            let mut done = Ok(());
            changes += allocations_of!(|| {
                done = (|| {
                    for at in 0..16_i64 {
                        born.push(world.create_now(&mut ReflectedValues(&[
                            (Speed::DECL, &Speed(at)),
                            (Tag::DECL, &Tag(2)),
                        ]))?);
                    }
                    for entity in &kept[..8] {
                        world.insert_now(*entity, Load([1; 4]))?;
                    }
                    for entity in &kept[8..16] {
                        world.remove_now(*entity, tag)?;
                    }
                    Ok(())
                })();
            });
            done
        })?;
        photos += support::last_photo_allocations();
        step(&mut world, 3, |world| {
            let mut done = Ok(());
            changes += allocations_of!(|| {
                done = (|| {
                    for entity in kept[16..24].iter().chain(&born[..8]) {
                        world.destroy_now(*entity)?;
                    }
                    for entity in &kept[24..28] {
                        world.remove_now(*entity, speed)?;
                    }
                    Ok(())
                })();
            });
            done
        })?;
        photos += support::last_photo_allocations();
        let mut restored = Ok(());
        let restore = allocations_of!(|| {
            restored = world.rollback_to(TickIndex(1)).map(|_| ());
        });
        restored?;
        last = (changes, photos, restore);
    }
    assert_eq!(last, (0, 0, 0));
    // The going back is exact all the same.
    for (at, entity) in kept.iter().enumerate() {
        assert_eq!(
            read::<Speed>(&world, *entity)?,
            Some(Speed(i64::try_from(at)?))
        );
        assert_eq!(read::<Tag>(&world, *entity)?, Some(Tag(1)));
        assert_eq!(read::<Load>(&world, *entity)?, None);
    }
    assert!(born.iter().all(|entity| !world.contains(*entity)));
    Ok(())
}

#[test]
fn unfollowed_deaths_leave_the_floor_where_it_is() -> Outcome {
    let mut world = rewind_world()?;
    open_window(&mut world, 16, RollbackScope::All)?;
    // A bound that holds the steps of the resources and nothing more: the values of the
    // effects kept for nothing (five steps of 64 values) would pass it and raise the floor.
    world.set_rollback_share(256)?;
    for tick in 1..6_u64 {
        step(&mut world, tick, |world| {
            // Local effects: no type `predicted`, born and dead in the step, never followed.
            for _ in 0..64 {
                let effect = world.create_now(&mut ReflectedValues(&[(Tag::DECL, &Tag(3))]))?;
                world.destroy_now(effect)?;
            }
            Ok(())
        })?;
    }
    let status = world.rollback_status();
    assert_eq!(status.floor_reason, FloorReason::Start);
    assert_eq!(status.given_back, 0);
    world.rollback_to(TickIndex(0))?;
    Ok(())
}

#[test]
fn players_rollback_allocates_nothing() -> Outcome {
    let mut world = rewind_world()?;
    let limits =
        t3dd_command::PlayLimits::with_rules(core::num::NonZeroU32::new(120).ok_or("a rate")?);
    world.insert_resource(t3dd_command::PlayerTable::new(&limits)?)?;
    open_window(&mut world, 8, RollbackScope::All)?;
    let mut counted = 0;
    for round in 0..3 {
        for tick in 1..4_u64 {
            step(&mut world, tick, |world| {
                world.resource_mut::<t3dd_command::PlayerTable>()?.add(true);
                Ok(())
            })?;
        }
        let mut restored = Ok(());
        let allocations = allocations_of!(|| {
            restored = world.rollback_to(TickIndex(0)).map(|_| ());
        });
        restored?;
        if round == 2 {
            counted = allocations;
        }
    }
    assert_eq!(counted, 0);
    Ok(())
}

#[test]
fn random_same_after_rollback() -> Outcome {
    let mut world = rewind_world()?;
    world.set_world_seed(WorldSeed([1, 2]))?;
    open_window(&mut world, 8, RollbackScope::All)?;
    let drawn = world.random().draw(7, TickIndex(3), 0);
    step(&mut world, 1, |world| {
        world.set_world_seed(WorldSeed([9, 9]))
    })?;
    assert_ne!(world.random().draw(7, TickIndex(3), 0), drawn);
    world.rollback_to(TickIndex(0))?;
    // The seed came back, and the key of the generator with it.
    assert_eq!(world.random().draw(7, TickIndex(3), 0), drawn);
    Ok(())
}

#[test]
fn destroyed_predicted_index_frozen_until_floor() -> Outcome {
    // The three paths of a destruction: deferred, at once in an exclusive node, and by the
    // command of the boundary (which destroys at once).
    for path in [
        support::Path::Deferred,
        support::Path::Immediate,
        support::Path::Command,
    ] {
        let mut world = rewind_world()?;
        let writer = support::deferred_writer(&mut world)?;
        // Four steps: the step of the destruction stays above the floor for three more.
        open_window(&mut world, 4, RollbackScope::All)?;
        let doomed = world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(5))]))?;
        step(&mut world, 1, |_| Ok(()))?;
        support::destroy_by(&mut world, path, 2, doomed, writer)?;
        assert!(!world.contains(doomed));
        let index = doomed.raw().index();
        // While its step is above the floor, no entity takes its index.
        for tick in 3..6_u64 {
            step(&mut world, tick, |world| {
                let made = world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(0))]))?;
                assert_ne!(made.raw().index(), index, "{path:?}");
                Ok(())
            })?;
        }
        // A going back brings it back with its handle.
        world.rollback_to(TickIndex(1))?;
        assert!(world.contains(doomed), "{path:?}");
        assert_eq!(read::<Speed>(&world, doomed)?, Some(Speed(5)));
        // Destroyed again, then its step passes under the floor: its index is given back.
        support::destroy_by(&mut world, path, 2, doomed, writer)?;
        let mut taken = false;
        for tick in 3..10_u64 {
            step(&mut world, tick, |world| {
                let made = world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(0))]))?;
                taken |= made.raw().index() == index;
                Ok(())
            })?;
        }
        assert!(taken, "{path:?}");
    }
    Ok(())
}

#[test]
fn revived_entity_keeps_identity_authority_switch() -> Outcome {
    let mut world = rewind_world()?;
    let id = t3dd_base::StableId::from_bits(0x5151_7777);
    let entity = world.create_now(&mut ReflectedValues(&[
        (Speed::DECL, &Speed(1)),
        (
            t3dd_ecs::StableIdentity::DECL,
            &t3dd_ecs::StableIdentity(id),
        ),
        (
            t3dd_ecs::Authority::DECL,
            &t3dd_ecs::Authority {
                owner: t3dd_ecs::MachineId(3),
            },
        ),
        (Predicted::DECL, &Predicted),
    ]))?;
    world.insert_now(entity, Badge(77))?;
    // Its switch off, other than at its birth: it comes back off.
    let predicted = world.types().key_of::<Predicted>().ok_or("predicted")?;
    world.set_enabled_now(entity, predicted, false)?;
    // The window opens on the world as it is: the entity is there at its floor.
    open_window(&mut world, 8, RollbackScope::All)?;
    step(&mut world, 1, |world| world.destroy_now(entity))?;
    assert_eq!(world.find_stable(id), None);
    world.rollback_to(TickIndex(0))?;
    assert!(world.contains(entity));
    // Its identity back in its index, its authority, its switch and its keyed name.
    assert_eq!(world.find_stable(id), Some(entity));
    assert_eq!(
        read::<t3dd_ecs::Authority>(&world, entity)?.map(|authority| authority.owner),
        Some(t3dd_ecs::MachineId(3))
    );
    assert!(!world.is_enabled(entity, predicted)?);
    assert_eq!(read::<Badge>(&world, entity)?, Some(Badge(77)));
    Ok(())
}

#[test]
fn extract_move_raises_the_floor() -> Outcome {
    let mut world = rewind_world()?;
    let mut other = rewind_world()?;
    open_window(&mut world, 8, RollbackScope::All)?;
    let leaving = world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(1))]))?;
    step(&mut world, 1, |_| Ok(()))?;
    step(&mut world, 2, |world| {
        support::move_out(world, &mut other, leaving)?;
        Ok(())
    })?;
    // Its rows went into the other world: never back past this step.
    assert_eq!(
        world.rollback_to(TickIndex(1)).err(),
        Some(EcsError::RollbackBeforeLoad {
            at: TickIndex(2),
            owner: t3dd_ecs::MODULE_NAME,
        })
    );
    assert_eq!(world.rollback_status().floor_reason, FloorReason::LeftWhole);
    Ok(())
}

#[test]
fn rollback_never_crosses_a_service_batch() -> Outcome {
    let mut world = rewind_world()?;
    open_window(&mut world, 8, RollbackScope::All)?;
    step(&mut world, 1, |_| Ok(()))?;
    step(&mut world, 2, |world| {
        support::apply_batch(
            world,
            BatchOrigin::Service {
                owner: t3dd_base::ModuleName("scene"),
            },
            4,
        )
    })?;
    step(&mut world, 3, |_| Ok(()))?;
    assert_eq!(
        world.rollback_to(TickIndex(1)).err(),
        Some(EcsError::RollbackBeforeLoad {
            at: TickIndex(2),
            owner: t3dd_base::ModuleName("scene"),
        })
    );
    // At the step of the batch, or after it: accepted.
    world.rollback_to(TickIndex(2))?;
    Ok(())
}

#[test]
fn cell_batch_does_not_raise_floor() -> Outcome {
    let mut world = rewind_world()?;
    open_window(&mut world, 8, RollbackScope::All)?;
    step(&mut world, 1, |_| Ok(()))?;
    let before = world.rollback_status().floor;
    step(&mut world, 2, |world| {
        support::apply_batch(world, support::cell_origin(), 8)
    })?;
    assert_eq!(world.rollback_status().floor, before);
    Ok(())
}

#[test]
fn cell_batch_rewound_and_replayed() -> Outcome {
    let mut world = rewind_world()?;
    open_window(&mut world, 8, RollbackScope::All)?;
    step(&mut world, 1, |_| Ok(()))?;
    let empty = world.fingerprint(t3dd_ecs::FingerprintForm::Layout)?;
    step(&mut world, 2, |world| {
        support::apply_batch(world, support::cell_origin(), 8)
    })?;
    let loaded = support::fingerprint_of_speeds(&world)?;
    world.rollback_to(TickIndex(1))?;
    assert_eq!(world.fingerprint(t3dd_ecs::FingerprintForm::Layout)?, empty);
    // Played again, the same batch gives the same rows.
    step(&mut world, 2, |world| {
        support::apply_batch(world, support::cell_origin(), 8)
    })?;
    assert_eq!(support::fingerprint_of_speeds(&world)?, loaded);
    Ok(())
}

#[test]
fn world_batch_rewound_and_replayed() -> Outcome {
    let mut world = rewind_world()?;
    open_window(&mut world, 64, RollbackScope::All)?;
    step(&mut world, 40, |_| Ok(()))?;
    let before = support::fingerprint_of_speeds(&world)?;
    // A wave of 1 000 entities applied at step 50 by an exclusive system predicted.
    for tick in 41..50_u64 {
        step(&mut world, tick, |_| Ok(()))?;
    }
    support::step_by_system(&mut world, 50, &support::WAVE)?;
    let waved = support::fingerprint_of_speeds(&world)?;
    assert_ne!(waved, before);
    world.rollback_to(TickIndex(40))?;
    assert_eq!(support::fingerprint_of_speeds(&world)?, before);
    // The same system played again over the same steps makes the same wave.
    for tick in 41..50_u64 {
        step(&mut world, tick, |_| Ok(()))?;
    }
    support::step_by_system(&mut world, 50, &support::WAVE)?;
    assert_eq!(support::fingerprint_of_speeds(&world)?, waved);
    Ok(())
}

#[test]
fn rollback_all_scope_exact() -> Outcome {
    let mut world = rewind_world()?;
    open_window(&mut world, 16, RollbackScope::All)?;
    let mut made = Vec::new();
    step(&mut world, 1, |world| {
        for at in 0..32_i64 {
            made.push(world.create_now(&mut ReflectedValues(&[
                (Speed::DECL, &Speed(at)),
                (Load::DECL, &Load([at; 4])),
            ]))?);
        }
        Ok(())
    })?;
    let mut prints = vec![support::fingerprint_of_speeds(&world)?];
    for tick in 2..10_u64 {
        step(&mut world, tick, |world| {
            for (at, entity) in made.iter().enumerate() {
                if at % usize::try_from(tick).unwrap_or(1) == 0 {
                    let value = i64::try_from(tick * 1_000).unwrap_or(0);
                    world.insert_now(*entity, Speed(value))?;
                    world.insert_now(*entity, Load([value; 4]))?;
                }
            }
            Ok(())
        })?;
        prints.push(support::fingerprint_of_speeds(&world)?);
    }
    // Back to each step, from the newest down: the world of that step, exactly.
    for tick in (1..9_u64).rev() {
        world.rollback_to(TickIndex(tick))?;
        let at = usize::try_from(tick - 1).unwrap_or(0);
        assert_eq!(
            Some(&support::fingerprint_of_speeds(&world)?),
            prints.get(at)
        );
    }
    Ok(())
}

#[test]
fn resim_on_unmarked_world_is_identity() -> Outcome {
    let mut world = rewind_world()?;
    open_window(&mut world, 16, RollbackScope::Marked)?;
    // No entity carries the switch: none is followed, nothing goes back.
    let mut made = Vec::new();
    step(&mut world, 1, |world| {
        for at in 0..8_i64 {
            made.push(world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(at))]))?);
        }
        Ok(())
    })?;
    for tick in 2..5_u64 {
        step(&mut world, tick, |world| {
            for entity in &made {
                world.insert_now(*entity, Speed(i64::try_from(tick).unwrap_or(0)))?;
            }
            Ok(())
        })?;
    }
    let now = speeds(&world, &made)?;
    let report = world.rollback_to(TickIndex(1))?;
    assert_eq!(report.rows, 0);
    assert_eq!(speeds(&world, &made)?, now);
    Ok(())
}

#[test]
fn predicted_toggle_in_window() -> Outcome {
    let mut world = rewind_world()?;
    open_window(&mut world, 16, RollbackScope::Marked)?;
    let predicted = world.types().key_of::<Predicted>().ok_or("predicted")?;
    let entity = world.create_now(&mut ReflectedValues(&[
        (Speed::DECL, &Speed(1)),
        (Predicted::DECL, &Predicted),
    ]))?;
    world.set_enabled_now(entity, predicted, false)?;
    step(&mut world, 1, |world| world.insert_now(entity, Speed(2)))?;
    // Turned on at step 3: its values of the end of step 2 are kept with the switch.
    step(&mut world, 2, |world| world.insert_now(entity, Speed(3)))?;
    step(&mut world, 3, |world| {
        world.set_enabled_now(entity, predicted, true)?;
        world.insert_now(entity, Speed(4))
    })?;
    step(&mut world, 4, |world| world.insert_now(entity, Speed(5)))?;
    // Back to 2: exact, the switch off again.
    world.rollback_to(TickIndex(2))?;
    assert_eq!(read::<Speed>(&world, entity)?, Some(Speed(3)));
    assert!(!world.is_enabled(entity, predicted)?);
    // Back to the step before the mark: not older, not counted.
    assert_eq!(world.rollback_status().unmarked_before_floor, 0);
    // Turned off at step 4: still followed, a going back to 3 puts it back exactly, switch on.
    step(&mut world, 3, |world| {
        world.set_enabled_now(entity, predicted, true)?;
        world.insert_now(entity, Speed(40))
    })?;
    step(&mut world, 4, |world| {
        world.set_enabled_now(entity, predicted, false)?;
        world.insert_now(entity, Speed(50))
    })?;
    step(&mut world, 5, |world| world.insert_now(entity, Speed(60)))?;
    world.rollback_to(TickIndex(3))?;
    assert_eq!(read::<Speed>(&world, entity)?, Some(Speed(40)));
    assert!(world.is_enabled(entity, predicted)?);
    // Back older than the step before the switch was turned on: counted.
    world.rollback_to(TickIndex(1))?;
    assert_eq!(world.rollback_status().unmarked_before_floor, 1);
    Ok(())
}

#[test]
fn floor_follows_the_window_and_the_share() -> Outcome {
    let mut world = rewind_world()?;
    open_window(&mut world, 4, RollbackScope::All)?;
    let entity = world.create_now(&mut ReflectedValues(&[(Speed::DECL, &Speed(0))]))?;
    for tick in 1..10_u64 {
        step(&mut world, tick, |world| {
            world.insert_now(entity, Speed(i64::try_from(tick).unwrap_or(0)))
        })?;
    }
    let status = world.rollback_status();
    assert_eq!(status.floor, TickIndex(5));
    assert_eq!(status.floor_reason, FloorReason::Window);
    assert_eq!(
        world.rollback_to(TickIndex(4)).err(),
        Some(EcsError::RollbackTooOld {
            floor: TickIndex(5)
        })
    );
    // A part of the bound of the memory under what the window holds: the oldest steps go.
    world.set_rollback_share(1)?;
    step(&mut world, 10, |world| world.insert_now(entity, Speed(10)))?;
    let status = world.rollback_status();
    assert_eq!(status.floor_reason, FloorReason::Memory);
    assert!(status.given_back > 0);
    Ok(())
}

#[test]
fn family_cursor_rolls_back_with_world() -> Outcome {
    // The cursor of a family lives in a resource of its module, predicted when the family is
    // (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/001-ecs-sommaire-et-validation.md §13): the photo of the resources brings it back.
    let mut world = rewind_world()?;
    world.insert_resource(support::FamilyCursor(0))?;
    open_window(&mut world, 8, RollbackScope::All)?;
    for tick in 1..5_u64 {
        step(&mut world, tick, |world| {
            world.insert_resource(support::FamilyCursor(tick * 3))
        })?;
    }
    world.rollback_to(TickIndex(2))?;
    assert_eq!(
        world.resource::<support::FamilyCursor>()?.0,
        support::FamilyCursor(6).0
    );
    Ok(())
}

#[test]
fn capture_nodes_one_per_predicted_store_then_the_close() -> Outcome {
    let world = rewind_world()?;
    let nodes = t3dd_ecs::rollback::capture_nodes(world.id(), world.types(), RollbackScope::All);
    // The speed, the load, the placement, the global placement and the parent: the types
    // `predicted` with a column; then one exclusive node that closes the step.
    assert_eq!(nodes.stores.len(), 5);
    assert!(
        nodes
            .stores
            .iter()
            .all(|node| node.name == "ecs.rollback.photo.store")
    );
    assert_eq!(nodes.close.name, "ecs.rollback.photo.close");
    let mut spec = t3dd_tasks::GraphSpec::default();
    assert_eq!(nodes.append_to(&mut spec), 0..6);
    Ok(())
}
