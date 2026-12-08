//! The commands `world.*`: the archetypes and what their chunks hold, the resources, the
//! structure log after a version, the fingerprint on the world and on a share alike, the seed
//! set and set back, the types frozen again and the world given their keys.

use t3dd_ecs::commands::{
    ArchetypeListResult, ChangeListResult, EntityListResult, FingerprintResult, RandomSetResult,
    ResourceListResult, TypesReloadResult,
};
use t3dd_ecs::{Component, ReflectedValues};

use crate::support::{Bench, Health, Outcome, Visible, text};

#[test]
fn archetypes_say_their_rows_and_bytes() -> Outcome {
    let mut bench = Bench::new()?;
    for at in 0..3_u32 {
        bench
            .world
            .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(at))]))?;
    }
    let listed: ArchetypeListResult = bench.call("world.archetype.list", r#"{"limit":100}"#)?;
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
        bench.call_on_share("world.archetype.list", r#"{"limit":1}"#)?;
    assert_eq!(paged.archetypes.len(), 1);
    assert_eq!(paged.archetypes[0], listed.archetypes[0]);
    assert!(paged.next.is_some() == (listed.archetypes.len() > 1));
    Ok(())
}

#[test]
fn resources_listed_with_their_versions() -> Outcome {
    let mut bench = Bench::new()?;
    let spatial: ResourceListResult =
        bench.call("world.resource.list", r#"{"module":"spatial"}"#)?;
    assert!(!spatial.resources.is_empty());
    assert!(spatial.resources.iter().all(|row| row.module == "spatial"));
    let every: ResourceListResult = bench.call_on_share("world.resource.list", "{}")?;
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
        "world.change.list",
        &format!(r#"{{"after":"{after}","limit":100}}"#),
    )?;
    let kinds: Vec<&str> = every.records.iter().map(|row| row.kind.as_str()).collect();
    assert_eq!(kinds, vec!["create", "add"]);
    assert!(every.records.iter().all(|row| row.entity == text(entity)));
    assert_eq!(every.records[1].r#type, "game.visible");
    let added: ChangeListResult = bench.call_on_share(
        "world.change.list",
        &format!(r#"{{"after":"{after}","kinds":["add"],"types":["game.visible"],"limit":100}}"#),
    )?;
    assert_eq!(added.records.len(), 1);
    let one: ChangeListResult = bench.call(
        "world.change.list",
        &format!(r#"{{"after":"{after}","limit":1}}"#),
    )?;
    assert_eq!((one.records.len(), one.more), (1, true));
    assert_eq!(
        bench.refusal(
            "world.change.list",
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
    let on_world: FingerprintResult = bench.call("world.get_fingerprint", args)?;
    let on_share: FingerprintResult = bench.call_on_share("world.get_fingerprint", args)?;
    assert_eq!(on_world, on_share);
    assert_eq!(on_world.components.len(), 1);
    assert_eq!(on_world.components[0].r#type, "game.health");
    let content: FingerprintResult = bench.call(
        "world.get_fingerprint",
        r#"{"form":"content","by_component":true,"keys":"identity"}"#,
    )?;
    assert_ne!(content.fingerprint, on_world.fingerprint);
    Ok(())
}

#[test]
fn seed_set_and_set_back() -> Outcome {
    let mut bench = Bench::new()?;
    let set: RandomSetResult = bench.call("world.random.set", r#"{"seed":"2a"}"#)?;
    assert_eq!(set.seed, "2a");
    let back: RandomSetResult = bench.call(
        "world.random.set",
        &format!(r#"{{"seed":"{}"}}"#, set.seed_before),
    )?;
    assert_eq!(
        (back.seed.as_str(), back.seed_before.as_str()),
        (set.seed_before.as_str(), "2a")
    );
    assert_eq!(
        bench.refusal("world.random.set", r#"{"seed":"not hex"}"#)?,
        "command.invalid_arguments"
    );
    Ok(())
}

#[test]
fn types_reload_gives_the_world_new_keys() -> Outcome {
    let mut bench = Bench::new()?;
    let entity = bench
        .world
        .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(3))]))?;
    let stamp = bench.world.types().stamp();
    let plan = bench.plan("world.types.reload", "{}")?;
    assert_eq!(
        bench.world.types().stamp(),
        stamp,
        "a dry run changes nothing"
    );
    assert!(!plan.summary.is_empty());
    let reloaded: TypesReloadResult = bench.call("world.types.reload", "{}")?;
    assert!(reloaded.rekeyed);
    assert_ne!(bench.world.types().stamp(), stamp);
    let listed: EntityListResult =
        bench.call("entity.list", r#"{"with":["game.health"],"limit":10}"#)?;
    assert_eq!(listed.entities, vec![text(entity)]);
    // Refused while a share of the storage lives, the world as it was.
    let share = bench.world.storage_binding()?.share();
    let held = bench.world.types().stamp();
    assert_eq!(
        bench.refusal("world.types.reload", "{}")?,
        "ecs.rekey_refused"
    );
    drop(share);
    assert_eq!(bench.world.types().stamp(), held);
    Ok(())
}
