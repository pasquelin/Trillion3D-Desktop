//! The setting of the links between entities (docs/design/ecs.md amendment 52 point 4,
//! amendment 79 point 1): its keys follow the types of link, its value is what the plan and the
//! destruction at once both read, and it takes effect at the boundary its version is applied at.

use t3dd_base::test_support::Outcome;
use t3dd_base::{HostKind, HostProfile, TrackId};
use t3dd_ecs::settings::{
    EcsRelationSettings, RELATION_KEYS, RELATION_SETS, RelationKeyRefusal, relation_keys,
};
use t3dd_ecs::spatial::{HierarchyTable, SPATIAL_RESOURCES, SPATIAL_TYPES};
use t3dd_ecs::test_support::{test_world, type_key};
use t3dd_ecs::{
    Component, ComponentSet, EcsError, EntityHandle, OnTargetDestroyed, SystemId, TypeRegistry,
    World, component_set,
};
use t3dd_reflect::Reflect;
use t3dd_settings::test_support::project_swap;
use t3dd_settings::{
    PublishTarget, SettingType, SettingsBatch, SettingsBuilder, SettingsRegistry, TrackDelta,
    VersionOut,
};
use t3dd_tasks::NodeRank;

use crate::support::{Follows, GAME, Health};

/// A tie between two entities, kept dangling when its target goes, under a key of its own.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "bond.ties")]
#[component(relation(
    targets = "many",
    on_target_destroyed = "keep_dangling",
    setting_key = "ties"
))]
struct Ties;

/// A second type that gives the key of `Ties`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "bond.knots")]
#[component(relation(targets = "one", on_target_destroyed = "remove", setting_key = "ties"))]
struct Knots;

/// A type whose key is no name of one segment: declared by hand, the derivation refusing such a
/// key where it is written.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "bond.loops")]
struct Loops;

impl Component for Loops {
    const DECL: &'static t3dd_ecs::ComponentDecl =
        &t3dd_ecs::ComponentDecl::of_cloneable::<Loops>().with_relation(t3dd_ecs::RelationDecl {
            targets: t3dd_ecs::RelationTargets::One,
            on_target_destroyed: OnTargetDestroyed::Remove,
            ordered: false,
            setting_key: Some("two.segments"),
        });
}

/// The type `Ties` renamed: another stable name, which gives another key, at the same rank
/// among the links of its world.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "bond.tied")]
#[component(relation(targets = "many", on_target_destroyed = "remove"))]
struct Tied;

/// The module of the ties.
static BOND: ComponentSet = component_set!(bond: Ties);

/// The module of the ties, its type renamed.
static RENAMED: ComponentSet = component_set!(bond: Tied);

/// A module two of whose types give the same key.
static TANGLED: ComponentSet = component_set!(bond: Ties, Knots);

/// A module one of whose types gives a key that is no name.
static LOOPED: ComponentSet = component_set!(bond: Loops);

/// The sets of the world of these tests: the socle's, the game's and the ties'.
fn sets() -> Vec<&'static ComponentSet> {
    let mut types = TypeRegistry::new();
    types.declare(&GAME);
    types.declare(&BOND);
    types.component_sets().to_vec()
}

/// The world of these tests, without copies of the settings.
fn bare_world() -> Outcome<World> {
    world_of(&BOND)
}

/// A world of the socle, of the game and of `bond`, without copies of the settings.
fn world_of(bond: &'static ComponentSet) -> Outcome<World> {
    let mut types = TypeRegistry::new();
    types.declare(&SPATIAL_TYPES);
    types.declare(&GAME);
    types.declare(bond);
    types.declare_resources(&SPATIAL_RESOURCES);
    let mut world = test_world(types)?;
    world.set_lanes(1)?;
    Ok(world)
}

/// The registry of the setting of the links of the world of these tests.
fn registry() -> Outcome<SettingsRegistry> {
    let mut builder = SettingsBuilder::new(&[], HostKind::Tool, HostProfile::Development);
    let keys = relation_keys(&sets()).map_err(|refused| refused.to_string())?;
    builder.declare_keys(RELATION_KEYS, &keys);
    for set in RELATION_SETS {
        builder.add_set(t3dd_ecs::MODULE_NAME, set)?;
    }
    Ok(builder.freeze()?.0)
}

/// The world of these tests, with its copies of the settings of `registry`.
fn world_with_copies(registry: &mut SettingsRegistry) -> Outcome<World> {
    copies_for(bare_world()?, registry)
}

/// `world` given its copies of the settings of `registry`, its types of link named in it.
fn copies_for(mut world: World, registry: &mut SettingsRegistry) -> Outcome<World> {
    world.install_settings(
        registry.track_born(TrackId::MAIN, None, None),
        registry.decl_index(),
    )?;
    Ok(world)
}

/// The version of the settings that gives `rule` to the key `key` in the project file, for the
/// main track; `made` tells the content of the file apart.
fn version(
    registry: &mut SettingsRegistry,
    key: &str,
    rule: OnTargetDestroyed,
    made: u64,
) -> Outcome<TrackDelta> {
    let (head, tail) =
        t3dd_settings::key_template_parts(EcsRelationSettings::ON_TARGET_DESTROYED_NAME);
    let name = format!("{head}{key}{tail}");
    let mut batch = SettingsBatch::new();
    batch.push(
        made,
        project_swap(registry.decl_index(), &[(&name, rule.to_value())], made),
    );
    let mut out = VersionOut::new();
    let mut version = registry
        .apply_batch(&mut batch, &mut out)
        .ok_or("a version")?;
    Ok(version
        .take_delta(PublishTarget::Track(TrackId::MAIN))
        .ok_or("a buffer for the main track")?)
}

/// How the destruction of a target left its source: alive or not, and its targets.
#[derive(Debug, PartialEq, Eq)]
struct Left {
    alive: bool,
    targets: Vec<EntityHandle>,
}

/// A target and a source that follows it in `world`.
fn pair(world: &mut World) -> Outcome<(EntityHandle, EntityHandle)> {
    let mut values = t3dd_ecs::ReflectedValues(&[(Health::DECL, &Health(1))]);
    let target = world.create_now(&mut values)?;
    let mut values = t3dd_ecs::ReflectedValues(&[(Health::DECL, &Health(2))]);
    let source = world.create_now(&mut values)?;
    world.relate_now(type_key::<Follows>(world)?, source, target, &Follows)?;
    Ok((target, source))
}

/// What became of `source` in `world`.
fn left(world: &World, source: EntityHandle) -> Outcome<Left> {
    let mut targets = Vec::new();
    if world.contains(source) {
        world.for_each_target(type_key::<Follows>(world)?, source, &mut |target, _| {
            targets.push(target);
        })?;
    }
    Ok(Left {
        alive: world.contains(source),
        targets,
    })
}

/// Destroys the target of a new pair at once.
fn destroyed_at_once(world: &mut World) -> Outcome<Left> {
    let (target, source) = pair(world)?;
    world.destroy_now(target)?;
    left(world, source)
}

/// Destroys the target of a new pair by the plan of the deferred changes.
fn destroyed_by_the_plan(world: &mut World) -> Outcome<Left> {
    let (target, source) = pair(world)?;
    let writer = world.add_writer(SystemId(NodeRank(1)))?;
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| deferred.destroy(target))?;
    world.write_queued_now()?;
    left(world, source)
}

#[test]
fn relation_keys_follow_the_relation_types() -> Outcome {
    let keys = relation_keys(&sets()).map_err(|refused| refused.to_string())?;
    let named: Vec<(&str, _)> = keys
        .iter()
        .map(|key| {
            (
                key.key.as_str(),
                key.default.as_ref().map(|given| given.value.clone()),
            )
        })
        .collect();
    // In the order of the stable names, the hierarchy apart; each its declared rule.
    assert_eq!(
        named,
        vec![
            ("ties", Some(OnTargetDestroyed::KeepDangling.to_value())),
            ("game_follows", Some(OnTargetDestroyed::Remove.to_value())),
            ("game_knows", Some(OnTargetDestroyed::Remove.to_value())),
            (
                "game_tethered",
                Some(OnTargetDestroyed::DestroySource.to_value())
            ),
        ]
    );
    // The registry holds one setting per key, found by its name, at its default.
    let registry = registry()?;
    let (head, tail) =
        t3dd_settings::key_template_parts(EcsRelationSettings::ON_TARGET_DESTROYED_NAME);
    for (key, default) in &named {
        let value =
            t3dd_settings::test_support::effective_value(&registry, &format!("{head}{key}{tail}"));
        assert_eq!(Some(value), default.clone(), "{key}");
    }
    assert_eq!(RELATION_KEYS, "relation_types");
    // Two types of one key, a key that is no name: refused, the types named.
    assert_eq!(
        relation_keys(&[&TANGLED]),
        Err(RelationKeyRefusal::Twice {
            first: "bond.knots",
            second: "bond.ties",
        })
    );
    assert_eq!(
        relation_keys(&[&LOOPED]),
        Err(RelationKeyRefusal::NotAName {
            ty: "bond.loops",
            key: "two.segments",
        })
    );
    Ok(())
}

#[test]
fn on_target_destroyed_follows_its_setting() -> Outcome {
    let expected = |rule: OnTargetDestroyed| match rule {
        OnTargetDestroyed::Remove => Left {
            alive: true,
            targets: Vec::new(),
        },
        OnTargetDestroyed::DestroySource => Left {
            alive: false,
            targets: Vec::new(),
        },
        OnTargetDestroyed::KeepDangling => Left {
            alive: true,
            targets: vec![EntityHandle::DANGLING],
        },
    };
    let mut registry = registry()?;
    let mut at_once = world_with_copies(&mut registry)?;
    let mut by_plan = world_with_copies(&mut registry)?;
    // Each choice in turn, each a change of the one before (the type declares `remove`).
    let choices = [
        OnTargetDestroyed::KeepDangling,
        OnTargetDestroyed::DestroySource,
        OnTargetDestroyed::Remove,
    ];
    for (made, rule) in (1..).zip(choices) {
        let mut delta = version(&mut registry, "game_follows", rule, made)?;
        at_once.apply_settings_delta(&mut delta)?;
        by_plan.apply_settings_delta(&mut delta)?;
        let now = destroyed_at_once(&mut at_once)?;
        let planned = destroyed_by_the_plan(&mut by_plan)?;
        assert_eq!(
            now, planned,
            "{rule:?}: the plan and the destruction at once agree"
        );
        assert_eq!(now, expected(rule), "{rule:?}");
    }
    Ok(())
}

#[test]
fn the_relation_rule_takes_effect_at_the_next_boundary() -> Outcome {
    let mut registry = registry()?;
    let mut world = world_with_copies(&mut registry)?;
    let mut delta = version(
        &mut registry,
        "game_follows",
        OnTargetDestroyed::KeepDangling,
        1,
    )?;
    // Written, not applied yet: the link goes with its target, as its type declares, by the
    // plan as at once.
    assert!(destroyed_at_once(&mut world)?.targets.is_empty());
    assert!(destroyed_by_the_plan(&mut world)?.targets.is_empty());
    // Applied at the boundary: from then on, the link stays, its target dangling.
    world.apply_settings_delta(&mut delta)?;
    assert_eq!(
        destroyed_by_the_plan(&mut world)?.targets,
        vec![EntityHandle::DANGLING]
    );
    assert_eq!(
        destroyed_at_once(&mut world)?.targets,
        vec![EntityHandle::DANGLING]
    );
    // A world without copies keeps the rule each type declares.
    let mut bare = bare_world()?;
    assert!(destroyed_at_once(&mut bare)?.targets.is_empty());
    Ok(())
}

/// A type of link renamed since the keys were declared finds no key of its name: it keeps the
/// rule it declares, never the one of the type that had its rank. Fault caught: the rules taken
/// by rank, `bond.tied` taking the rule of `ties`, which destroys its source.
#[test]
fn a_renamed_link_never_takes_the_rule_of_another() -> Outcome {
    let mut registry = registry()?;
    let mut world = copies_for(world_of(&RENAMED)?, &mut registry)?;
    let mut delta = version(&mut registry, "ties", OnTargetDestroyed::DestroySource, 1)?;
    world.apply_settings_delta(&mut delta)?;
    let mut values = t3dd_ecs::ReflectedValues(&[(Health::DECL, &Health(1))]);
    let target = world.create_now(&mut values)?;
    let mut values = t3dd_ecs::ReflectedValues(&[(Health::DECL, &Health(2))]);
    let source = world.create_now(&mut values)?;
    world.relate_now(type_key::<Tied>(&world)?, source, target, &Tied)?;
    world.destroy_now(target)?;
    assert!(
        world.contains(source),
        "the source kept, as `bond.tied` declares"
    );
    let mut targets = 0;
    world.for_each_target(type_key::<Tied>(&world)?, source, &mut |_, _| targets += 1)?;
    assert_eq!(targets, 0, "the link removed, as `bond.tied` declares");
    Ok(())
}

/// Copies refused leave the world as it was: here the table of the hierarchy read by a share,
/// the rules of the placement not written (`Busy`). Fault caught: the copies placed and the keys
/// of the links named before the refusal, the world reading settings it was refused.
#[test]
fn copies_refused_leave_the_world_as_it_was() -> Outcome {
    let mut registry = registry()?;
    let mut world = bare_world()?;
    let before = world.settings_changed_at();
    let share = world.storage_binding()?.share();
    let read = share.resource_read::<HierarchyTable>()?;
    let installed = world.install_settings(
        registry.track_born(TrackId::MAIN, None, None),
        registry.decl_index(),
    );
    assert_eq!(installed, Err(EcsError::Busy));
    drop(read);
    drop(share);
    assert_eq!(world.settings_version(EcsRelationSettings::DECL)?, None);
    assert_eq!(world.settings_changed_at(), before);
    Ok(())
}
