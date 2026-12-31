//! The settings `ecs.spatial.*`, read by their reader from the copy the world holds: each
//! changes what it rules.

use t3dd_base::test_support::Outcome;
use t3dd_base::{HostKind, TrackId};
use t3dd_ecs::World;
use t3dd_ecs::settings::EcsSpatialSettings;
use t3dd_ecs::spatial::{GlobalPlacement, PROPAGATE};
use t3dd_math::{Mat3, Vec3, WorldPosition};
use t3dd_settings::commands::SettingsSearch;
use t3dd_settings::test_support::registry_of_sets;
use t3dd_settings::{FactSet, SettingValue};

use crate::support::{CHEAPER_BY_LEVELS, LEVELS, all_exact, chain, place, placement, spawn, world};

/// Gives `world` the copy of `ecs.spatial.*` where the setting `name` is `value`, written in
/// the file of the project, and applies its rules.
fn set(world: &mut World, name: &str, value: f64) -> Outcome {
    set_value(world, name, SettingValue::Float(value))
}

/// `set`, for a setting of any value.
fn set_value(world: &mut World, name: &str, value: SettingValue) -> Outcome {
    let mut registry = registry_of_sets(
        HostKind::Game,
        &[(t3dd_ecs::MODULE_NAME.0, EcsSpatialSettings::DECL)],
        FactSet::new(),
        Some(&[(name, value)]),
    )?;
    world.install_settings(
        registry.track_born(TrackId::MAIN, None, None),
        registry.decl_index(),
    )?;
    world.apply_spatial_rules()?;
    Ok(())
}

/// Ten trees of ten nodes, two of them moved: 20 dirty nodes of 100. With a node four times
/// cheaper by levels, a margin of 1 keeps the dirty trees (100 < 80 is false), a margin of 2
/// goes by levels (100 < 160).
#[test]
fn the_margin_of_the_levels_changes_the_form() -> Outcome {
    for (margin, by_levels) in [(1.0, false), (2.0, true)] {
        let mut world = world()?;
        world.set_propagation_costs(CHEAPER_BY_LEVELS)?;
        set(
            &mut world,
            EcsSpatialSettings::LEVEL_PASS_MARGIN_NAME,
            margin,
        )?;
        assert_eq!(world.spatial_rules()?.level_pass_margin, margin);
        let mut roots = Vec::new();
        for tree in 0..10 {
            let root = spawn(
                &mut world,
                placement([f64::from(tree); 3], 0.0, [1.0; 3]),
                None,
            )?;
            for node in 0..9 {
                spawn(
                    &mut world,
                    placement([f64::from(node); 3], 0.1, [1.0; 3]),
                    Some(root),
                )?;
            }
            roots.push(root);
        }
        world.run(&PROPAGATE)?;
        let before = world.hierarchy_status()?;
        for &root in &roots[..2] {
            place(&mut world, root, placement([7.0; 3], 0.2, [1.0; 3]))?;
        }
        world.run(&PROPAGATE)?;
        let after = world.hierarchy_status()?;
        assert_eq!(after.level_runs - before.level_runs, u64::from(by_levels));
        assert_eq!(
            after.dirty_tree_runs - before.dirty_tree_runs,
            u64::from(!by_levels)
        );
    }
    Ok(())
}

/// A linear part slightly sheared (the dot product of its normed columns about 5·10⁻³): sheared
/// under the default tolerance, not under one of 10⁻².
#[test]
fn the_shear_tolerance_changes_what_is_sheared() -> Outcome {
    let slanted = GlobalPlacement {
        position: WorldPosition::ORIGIN,
        linear: Mat3::from_cols(Vec3::X, Vec3::new(0.005, 1.0, 0.0), Vec3::Z),
    };
    for (tolerance, sheared) in [(None, true), (Some(0.01), false)] {
        let mut world = world()?;
        if let Some(tolerance) = tolerance {
            set(
                &mut world,
                EcsSpatialSettings::SHEAR_TOLERANCE_NAME,
                tolerance,
            )?;
        }
        let rules = world.spatial_rules()?;
        assert_eq!(slanted.is_sheared(rules.shear_tolerance), sheared);
    }
    Ok(())
}

/// A chain of six nodes moved at its root, by depths: two passes when
/// `ecs.spatial.depth_passes` is 2 (the last doing the depths 1 to 5 in turn), four when it is
/// 4; the same placements, exact, either way.
#[test]
fn the_passes_by_depths_follow_their_setting() -> Outcome {
    for passes in [2_u32, 4] {
        let mut world = world()?;
        world.set_propagation_costs(LEVELS)?;
        set_value(
            &mut world,
            EcsSpatialSettings::DEPTH_PASSES_NAME,
            SettingValue::Unsigned(u64::from(passes)),
        )?;
        assert_eq!(world.spatial_rules()?.depth_passes, passes);
        let chain = chain(&mut world, 6)?;
        let root = chain[0];
        world.run(&PROPAGATE)?;
        let before = world.hierarchy_status()?;
        place(&mut world, root, placement([3.0; 3], 0.3, [1.0; 3]))?;
        world.run(&PROPAGATE)?;
        let after = world.hierarchy_status()?;
        assert_eq!(after.level_runs - before.level_runs, 1);
        assert_eq!(after.depth_passes - before.depth_passes, u64::from(passes));
        assert_eq!(after.nodes_computed - before.nodes_computed, 6);
        all_exact(&mut world, &chain)?;
    }
    Ok(())
}

/// The coverage of the settings lists, among the defaults still to measure, every setting of
/// `ecs.spatial` the design says to measure, each with its bench or its measure: an origin has
/// the kind of its first prefix only (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/007-placement-hierarchie-replication-et-reflexion.md precision 31 point 14 (d)).
#[test]
fn the_coverage_lists_the_spatial_settings_to_measure() -> Outcome {
    let registry = registry_of_sets(
        HostKind::Game,
        &[(t3dd_ecs::MODULE_NAME.0, EcsSpatialSettings::DECL)],
        FactSet::new(),
        None,
    )?;
    let coverage = SettingsSearch::coverage_of(&registry);
    for name in [
        EcsSpatialSettings::SHEAR_TOLERANCE_NAME,
        EcsSpatialSettings::CALIBRATION_NODES_NAME,
        EcsSpatialSettings::DEPTH_PASSES_NAME,
        EcsSpatialSettings::CALIBRATION_MIN_TICKS_NAME,
        EcsSpatialSettings::PAGE_MERGE_FILL_NAME,
    ] {
        let prefix = format!("{name}: ");
        assert!(
            coverage
                .to_measure
                .iter()
                .any(|line| line.starts_with(&prefix)),
            "{name} is not listed to measure: {:?}",
            coverage.to_measure
        );
    }
    Ok(())
}
