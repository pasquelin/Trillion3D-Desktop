//! The commands `world.*`: the archetypes and what their chunks hold, the resources, the
//! structure log after a version, the fingerprint on the world and on a share alike, the seed
//! set and set back, the types frozen again and the world given their keys; the trees of the
//! world and what the propagation did, read as the table counts them.

use t3dd_base::test_support::Outcome;
use t3dd_base::test_support::allocations_of;
use t3dd_ecs::commands::{
    ArchetypeListResult, ChangeListResult, EntityListResult, FingerprintResult, RandomSetResult,
    ResourceListResult, TypesReloadResult,
};
use t3dd_ecs::spatial::{HierarchyStatus, Placement};
use t3dd_ecs::{Component, ReflectedValues};

use t3dd_ecs::commands::ChangeRow;
use t3dd_ecs::component_set;
use t3dd_reflect::Reflect;

use crate::support::{Bench, Health, Visible, declared, text};
use t3dd_ecs::commands::{
    EntityListCommand, WorldArchetypeListCommand, WorldChangeListCommand,
    WorldGetFingerprintCommand, WorldHierarchyStatusCommand, WorldRandomSetCommand,
    WorldResourceListCommand, WorldTypesReloadCommand,
};

/// A type a reload of the code of the game adds.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "extra.mark")]
struct Mark(u32);

/// The module of the type a reload adds.
static EXTRA: t3dd_ecs::ComponentSet = component_set!(extra: Mark);

#[test]
fn archetypes_say_their_rows_and_bytes() -> Outcome {
    let mut bench = Bench::new()?;
    for at in 0..3_u32 {
        bench
            .world
            .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(at))]))?;
    }
    let listed: ArchetypeListResult =
        bench.call(WorldArchetypeListCommand::NAME, r#"{"limit":100}"#)?;
    let health = listed
        .archetypes
        .iter()
        .find(|row| row.types == ["game.health"])
        .ok_or("the archetype of health alone")?;
    assert_eq!(health.rows, 3);
    assert!(health.chunks >= 1 && health.rows_per_chunk >= 3);
    assert!(health.used_bytes > 0);
    assert!(health.empty_bytes < health.used_bytes);
    assert!(health.group_key.is_empty());
    let paged: ArchetypeListResult =
        bench.call_on_share(WorldArchetypeListCommand::NAME, r#"{"limit":1}"#)?;
    assert_eq!(paged.archetypes.len(), 1);
    assert_eq!(paged.archetypes[0], listed.archetypes[0]);
    assert!(paged.next.is_some() == (listed.archetypes.len() > 1));
    Ok(())
}

#[test]
fn resources_listed_with_their_versions() -> Outcome {
    let mut bench = Bench::new()?;
    let spatial: ResourceListResult =
        bench.call(WorldResourceListCommand::NAME, r#"{"module":"spatial"}"#)?;
    assert!(!spatial.resources.is_empty());
    assert!(spatial.resources.iter().all(|row| row.module == "spatial"));
    let every: ResourceListResult = bench.call_on_share(WorldResourceListCommand::NAME, "{}")?;
    assert!(every.resources.len() >= spatial.resources.len());
    Ok(())
}

#[test]
fn change_list_reads_the_log_by_kind_and_type() -> Outcome {
    let mut bench = Bench::new()?;
    // A step played moves the version of the boundary on: the changes made at it come after
    // the version before.
    let after = bench.world.version().0;
    let step = crate::track::next(&bench.world);
    crate::track::track_step(&mut bench.world, step)?;
    let entity = bench
        .world
        .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(1))]))?;
    bench.world.insert_now(entity, Visible)?;
    let every: ChangeListResult = bench.call(
        WorldChangeListCommand::NAME,
        &format!(r#"{{"after":"{after}","limit":100}}"#),
    )?;
    let kinds: Vec<&str> = every.records.iter().map(|row| row.kind.as_str()).collect();
    assert_eq!(kinds, vec!["create", "add"]);
    assert!(every.records.iter().all(|row| row.entity == text(entity)));
    assert_eq!(every.records[1].r#type, "game.visible");
    let added: ChangeListResult = bench.call_on_share(
        WorldChangeListCommand::NAME,
        &format!(r#"{{"after":"{after}","kinds":["add"],"types":["game.visible"],"limit":100}}"#),
    )?;
    assert_eq!(added.records.len(), 1);
    let one: ChangeListResult = bench.call(
        WorldChangeListCommand::NAME,
        &format!(r#"{{"after":"{after}","limit":1}}"#),
    )?;
    let cursor = one.next.ok_or("a next page")?;
    assert_eq!(one.records.len(), 1);
    assert_eq!(cursor.rank, 1, "the second record of the version");
    // The next page, from the cursor, at the same version: nothing lost, nothing twice.
    let two: ChangeListResult = bench.call(
        WorldChangeListCommand::NAME,
        &format!(
            r#"{{"after":"{after}","limit":1,"cursor":{{"version":"{}","rank":{}}}}}"#,
            cursor.version, cursor.rank
        ),
    )?;
    assert_eq!(two.records.len(), 1);
    assert_eq!(two.records[0].kind, "add");
    assert_eq!(
        two.records[0].version, one.records[0].version,
        "one version, two pages"
    );
    assert_eq!(two.next, None);
    assert_eq!(
        bench.refusal(
            WorldChangeListCommand::NAME,
            r#"{"after":"0","kinds":["moved"],"limit":1}"#
        )?,
        "command.invalid_arguments"
    );
    Ok(())
}

#[test]
fn fingerprint_same_on_world_and_share() -> Outcome {
    let mut bench = Bench::new()?;
    bench
        .world
        .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(7))]))?;
    let args = r#"{"form":"layout","by_component":true,"components":["game.health"]}"#;
    let on_world: FingerprintResult = bench.call(WorldGetFingerprintCommand::NAME, args)?;
    let on_share: FingerprintResult =
        bench.call_on_share(WorldGetFingerprintCommand::NAME, args)?;
    assert_eq!(on_world, on_share);
    assert_eq!(on_world.components.len(), 1);
    assert_eq!(on_world.components[0].r#type, "game.health");
    let content: FingerprintResult = bench.call(
        WorldGetFingerprintCommand::NAME,
        r#"{"form":"content","by_component":true,"keys":"identity"}"#,
    )?;
    assert_ne!(content.fingerprint, on_world.fingerprint);
    Ok(())
}

#[test]
fn seed_set_and_set_back() -> Outcome {
    let mut bench = Bench::new()?;
    let set: RandomSetResult = bench.call(WorldRandomSetCommand::NAME, r#"{"seed":"2a"}"#)?;
    assert_eq!(set.seed, "2a");
    let back: RandomSetResult = bench.call(
        WorldRandomSetCommand::NAME,
        &format!(r#"{{"seed":"{}"}}"#, set.seed_before),
    )?;
    assert_eq!(
        (back.seed.as_str(), back.seed_before.as_str()),
        (set.seed_before.as_str(), "2a")
    );
    assert_eq!(
        bench.refusal(WorldRandomSetCommand::NAME, r#"{"seed":"not hex"}"#)?,
        "command.invalid_arguments"
    );
    Ok(())
}

#[test]
fn types_reload_gives_the_world_new_keys() -> Outcome {
    // The same declarations: nothing renumbered.
    let mut same = Bench::new()?;
    let kept = same.world.types().stamp();
    let nothing: TypesReloadResult = same.call(WorldTypesReloadCommand::NAME, "{}")?;
    assert!(!nothing.rekeyed);
    assert_eq!(same.world.types().stamp(), kept, "no key changed");
    let mut reloaded_types = declared();
    reloaded_types.declare(&EXTRA);
    let mut bench = Bench::publishing(reloaded_types)?;
    let entity = bench
        .world
        .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(3))]))?;
    let stamp = bench.world.types().stamp();
    let plan = bench.plan(WorldTypesReloadCommand::NAME, "{}")?;
    assert_eq!(
        bench.world.types().stamp(),
        stamp,
        "a dry run changes nothing"
    );
    assert!(!plan.summary.is_empty());
    let reloaded: TypesReloadResult = bench.call(WorldTypesReloadCommand::NAME, "{}")?;
    assert!(reloaded.rekeyed);
    assert_ne!(bench.world.types().stamp(), stamp);
    let listed: EntityListResult = bench.call(
        EntityListCommand::NAME,
        r#"{"with":["game.health"],"limit":10}"#,
    )?;
    assert_eq!(listed.entities, vec![text(entity)]);
    Ok(())
}

#[test]
fn types_reload_refused_while_a_share_lives() -> Outcome {
    let mut reloaded_types = declared();
    reloaded_types.declare(&EXTRA);
    let mut bench = Bench::publishing(reloaded_types)?;
    // Refused while a share of the storage lives, the world as it was.
    let share = bench.world.storage_binding()?.share();
    let held = bench.world.types().stamp();
    assert_eq!(
        bench.refusal(WorldTypesReloadCommand::NAME, "{}")?,
        "ecs.rekey_refused"
    );
    drop(share);
    assert_eq!(bench.world.types().stamp(), held);
    Ok(())
}

#[test]
fn a_pair_of_a_link_is_never_cut() -> Outcome {
    let mut bench = Bench::new()?;
    let step = crate::track::next(&bench.world);
    crate::track::track_step(&mut bench.world, step)?;
    let after = bench.world.version().0 - 1;
    let [source, target] = [1_u32, 2].map(|at| {
        bench
            .world
            .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(at))]))
    });
    let (source, target) = (source?, target?);
    let follows = bench
        .world
        .types()
        .key_of::<crate::support::Follows>()
        .ok_or("declared")?;
    bench
        .world
        .relate_now(follows, source, target, &crate::support::Follows)?;
    let relate: ChangeListResult = bench.call(
        WorldChangeListCommand::NAME,
        &format!(r#"{{"after":"{after}","kinds":["relate"],"limit":1}}"#),
    )?;
    let kinds: Vec<&str> = relate.records.iter().map(|row| row.kind.as_str()).collect();
    assert_eq!(
        kinds,
        vec!["relate", "link_target"],
        "the target kept with its link"
    );
    assert_eq!(relate.records[1].entity, text(target));
    // A page of three that ends on the link: its target comes with it, a fourth line.
    let pages: ChangeListResult = bench.call(
        WorldChangeListCommand::NAME,
        &format!(r#"{{"after":"{after}","limit":3}}"#),
    )?;
    let kinds: Vec<&str> = pages.records.iter().map(|row| row.kind.as_str()).collect();
    assert_eq!(kinds, vec!["create", "create", "relate", "link_target"]);
    Ok(())
}

#[test]
fn fingerprint_refuses_an_unknown_type() -> Outcome {
    let mut bench = Bench::new()?;
    assert_eq!(
        bench.refusal(
            WorldGetFingerprintCommand::NAME,
            r#"{"form":"layout","by_component":true,"components":["game.nothing"]}"#,
        )?,
        "ecs.unknown_type"
    );
    Ok(())
}

#[test]
fn a_fingerprint_read_again_allocates_no_room() -> Outcome {
    let mut bench = Bench::new()?;
    for at in 0..8_u32 {
        bench.world.create_now(&mut ReflectedValues(&[
            (Health::DECL, &Health(at)),
            (
                t3dd_ecs::StableIdentity::DECL,
                &t3dd_ecs::StableIdentity(t3dd_base::StableId::from_bits(u128::from(at) + 1)),
            ),
        ]))?;
    }
    let world = &bench.world;
    let first = world.fingerprint(t3dd_ecs::FingerprintForm::Content)?;
    let allocations = allocations_of!(|| {
        assert_eq!(
            world.fingerprint(t3dd_ecs::FingerprintForm::Content),
            Ok(first)
        );
    });
    assert_eq!(allocations, 0, "the room of the world is kept");
    Ok(())
}

/// Every record after `after` of the kinds `kinds`, page after page of `limit`, each page
/// resumed at the cursor of the one before.
fn by_pages(bench: &mut Bench, after: u64, kinds: &str, limit: u32) -> Outcome<Vec<ChangeRow>> {
    let mut rows = Vec::new();
    let mut cursor = String::new();
    loop {
        let page: ChangeListResult = bench.call(
            WorldChangeListCommand::NAME,
            &format!(r#"{{"after":"{after}","kinds":{kinds},"limit":{limit}{cursor}}}"#),
        )?;
        rows.extend(page.records);
        match page.next {
            Some(next) => {
                cursor = format!(
                    r#","cursor":{{"version":"{}","rank":{}}}"#,
                    next.version, next.rank
                );
            }
            None => return Ok(rows),
        }
    }
}

#[test]
fn a_long_log_read_page_by_page_loses_nothing() -> Outcome {
    let mut bench = Bench::new()?;
    let step = crate::track::next(&bench.world);
    crate::track::track_step(&mut bench.world, step)?;
    let after = bench.world.version().0 - 1;
    // Many records at one version, then at the next ones.
    for round in 0..3_u32 {
        for at in 0..200_u32 {
            let entity = bench
                .world
                .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(at))]))?;
            if at % 3 == 0 {
                bench.world.insert_now(entity, Visible)?;
            }
        }
        if round < 2 {
            let step = crate::track::next(&bench.world);
            crate::track::track_step(&mut bench.world, step)?;
        }
    }
    let whole = by_pages(&mut bench, after, "[]", 10_000)?;
    assert_eq!(whole.len(), 3 * (200 + 67));
    for limit in [1, 7, 64, 199] {
        assert_eq!(
            by_pages(&mut bench, after, "[]", limit)?,
            whole,
            "pages of {limit}"
        );
    }
    let added = by_pages(&mut bench, after, r#"["add"]"#, 11)?;
    assert_eq!(added.len(), 3 * 67);
    Ok(())
}

#[test]
fn link_targets_asked_are_kept() -> Outcome {
    let mut bench = Bench::new()?;
    let step = crate::track::next(&bench.world);
    crate::track::track_step(&mut bench.world, step)?;
    let after = bench.world.version().0 - 1;
    let [source, target] = [1_u32, 2].map(|at| {
        bench
            .world
            .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(at))]))
    });
    let (source, target) = (source?, target?);
    let follows = bench
        .world
        .types()
        .key_of::<crate::support::Follows>()
        .ok_or("declared")?;
    bench
        .world
        .relate_now(follows, source, target, &crate::support::Follows)?;
    let targets: ChangeListResult = bench.call(
        WorldChangeListCommand::NAME,
        &format!(r#"{{"after":"{after}","kinds":["link_target"],"limit":10}}"#),
    )?;
    let kinds: Vec<&str> = targets
        .records
        .iter()
        .map(|row| row.kind.as_str())
        .collect();
    assert_eq!(kinds, vec!["link_target"]);
    assert_eq!(targets.records[0].entity, text(target));
    Ok(())
}

/// `game.health`, the same type of Rust, now declared a switch: the same shape, another
/// declaration.
static SWITCHED_HEALTH: t3dd_ecs::ComponentDecl = t3dd_ecs::ComponentDecl::of_cloneable::<Health>()
    .with_tracking(t3dd_ecs::Tracking::Rows)
    .toggled();

/// The game whose health became a switch.
static SWITCHED: t3dd_ecs::ComponentSet = t3dd_ecs::ComponentSet {
    module: "game",
    components: &[
        &SWITCHED_HEALTH,
        Visible::DECL,
        crate::support::Follows::DECL,
        crate::support::Knows::DECL,
        crate::support::Tethered::DECL,
    ],
};

#[test]
fn a_declaration_changed_at_the_same_shape_is_no_reload_of_nothing() -> Outcome {
    let mut changed = t3dd_ecs::TypeRegistry::new();
    changed.declare(&t3dd_ecs::spatial::SPATIAL_TYPES);
    changed.declare(&SWITCHED);
    changed.declare_resources(&t3dd_ecs::spatial::SPATIAL_RESOURCES);
    let mut bench = Bench::publishing(changed)?;
    let stamp = bench.world.types().stamp();
    let (code, text) = bench.refusal_text(WorldTypesReloadCommand::NAME, "{}")?;
    assert_eq!(code, "ecs.rekey_refused", "never `rekeyed: false`");
    assert!(text.contains("declared otherwise"), "the reason: {text}");
    assert_eq!(bench.world.types().stamp(), stamp, "the world as it was");
    Ok(())
}

/// `world.hierarchy.status` reads what the table of the hierarchy counts, on the world and on a
/// share of its storage alike: the trees, their nodes and their depth as the keeper made them,
/// and what `World::hierarchy_status` says, the same numbers (the lot ecs-L7d).
#[test]
fn the_hierarchy_status_reads_the_table() -> Outcome {
    let mut bench = Bench::new()?;
    let empty: HierarchyStatus = bench.call(WorldHierarchyStatusCommand::NAME, "{}")?;
    assert_eq!((empty.trees, empty.nodes, empty.depth), (0, 0, 0));
    let root = bench.spawn(Placement::default(), None)?;
    let child = bench.spawn(Placement::default(), Some(root))?;
    bench.spawn(Placement::default(), Some(child))?;
    let other = bench.spawn(Placement::default(), None)?;
    bench.spawn(Placement::default(), Some(other))?;
    let status: HierarchyStatus = bench.call(WorldHierarchyStatusCommand::NAME, "{}")?;
    assert_eq!((status.trees, status.nodes, status.depth), (2, 5, 2));
    assert!(status.applications > empty.applications);
    assert_eq!(status, bench.world.hierarchy_status()?);
    let on_share: HierarchyStatus = bench.call_on_share(WorldHierarchyStatusCommand::NAME, "{}")?;
    assert_eq!(on_share, status);
    Ok(())
}
