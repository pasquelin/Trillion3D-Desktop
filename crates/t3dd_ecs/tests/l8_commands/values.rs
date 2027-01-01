//! The commands that read and write a value whose type the call names (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md
//! precision 52 point 1): a component, a resource, an event, the payload of a link, given and
//! read back as JSON; each write says what it replaced, and that puts it back.

use t3dd_base::StableId;
use t3dd_base::test_support::Outcome;
use t3dd_command::ValueText;
use t3dd_ecs::commands::*;
use t3dd_ecs::test_support::test_rules;
use t3dd_ecs::{
    Component, ComponentSet, EntityHandle, Event, FingerprintForm, ReflectedValues, Resource,
    ResourceSet, SameBits, TypeRegistry, World, component_set,
};
use t3dd_reflect::Reflect;

use crate::support::{Bench, declared, text};
use crate::track;

/// Where a craft was made: a value inside another.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, SameBits)]
#[reflect(name = "fleet.origin", default)]
pub struct Origin {
    pub dock: u32,
    #[reflect(read_only)]
    pub serial: u32,
}

/// A craft: a bounded field, a field no command writes, a value inside, an optional one.
#[derive(Clone, Copy, PartialEq, Debug, Reflect, Component)]
#[reflect(name = "fleet.craft", default)]
pub struct Craft {
    #[reflect(range(0..=100))]
    pub fuel: u32,
    #[reflect(read_only)]
    pub hull: u32,
    pub origin: Origin,
    pub drift: Option<f64>,
}

impl Default for Craft {
    fn default() -> Self {
        Self {
            fuel: 10,
            hull: 7,
            origin: Origin::default(),
            drift: None,
        }
    }
}

/// A note, kept by entity.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "fleet.note", default)]
#[component(storage = "keyed")]
pub struct Note {
    pub mark: u32,
}

/// The wind: a resource the world holds.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "fleet.wind", default)]
pub struct Wind {
    #[reflect(range(0..=30))]
    pub speed: u32,
    pub gust: u32,
}

/// The tide: a resource declared and never placed.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Resource)]
#[reflect(name = "fleet.tide", default)]
pub struct Tide {
    pub height: u32,
}

/// A signal sent between crafts.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Event)]
#[reflect(name = "fleet.signal", default)]
pub struct Signal {
    #[reflect(range(0..=9))]
    pub code: u32,
}

/// A lamp: a number no range bounds, a switch per row.
#[derive(Clone, Copy, PartialEq, Debug, Default, Reflect, Component)]
#[reflect(name = "fleet.lamp", default)]
#[component(toggle)]
pub struct Lamp {
    pub reach: f64,
}

/// A beam that starts from a number without a JSON.
#[derive(Clone, Copy, PartialEq, Debug, Reflect, Component)]
#[reflect(name = "fleet.beam", default)]
pub struct Beam {
    pub reach: f64,
}

impl Default for Beam {
    fn default() -> Self {
        Self {
            reach: f64::INFINITY,
        }
    }
}

/// A marker that declares no starting value.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Reflect, Component)]
#[reflect(name = "fleet.seal")]
pub struct Seal;

/// A craft towed by another.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect, Component)]
#[reflect(name = "fleet.tow", default)]
#[component(relation(targets = "many", on_target_destroyed = "remove"))]
pub struct Tow {
    pub length: u32,
    #[reflect(read_only)]
    pub serial: u32,
}

/// The entities a small world holds: the least `ecs.entity.max` admits.
pub const ENTITIES: u32 = 1024;

static FLEET: ComponentSet = component_set!(fleet: Craft, Note, Lamp, Beam, Seal, Tow);

static FLEET_RESOURCES: ResourceSet = ResourceSet {
    module: "fleet",
    resources: &[Wind::DECL, Tide::DECL],
    events: &[<Signal as Event>::DECL],
};

/// The types of the bench and those of the fleet.
pub fn fleet_types() -> TypeRegistry {
    let mut types = declared();
    types.declare(&FLEET);
    types.declare_resources(&FLEET_RESOURCES);
    types
}

/// A bench whose world holds the types of the fleet and its wind.
pub fn fleet() -> Outcome<Bench> {
    let mut bench = Bench::holding(fleet_types(), declared())?;
    bench.world.insert_resource(Wind { speed: 5, gust: 1 })?;
    Ok(bench)
}

/// The JSON `value` holds: compact, its fields in the order of the type.
fn json(value: &ValueText) -> Outcome<&str> {
    Ok(value.json().ok_or("a value")?)
}

/// The value of `ty` of `entity`, as `component.get` reads it.
pub fn held(bench: &mut Bench, entity: &str, ty: &str) -> Outcome<String> {
    let got: ValueResult = bench.call(
        ComponentGetCommand::NAME,
        &format!(r#"{{"entity":"{entity}","type":"{ty}"}}"#),
    )?;
    Ok(json(&got.value)?.to_owned())
}

/// An entity made by `entity.create` with `components`.
pub fn made(bench: &mut Bench, components: &str) -> Outcome<String> {
    let created: EntityCreateResult = bench.call(
        EntityCreateCommand::NAME,
        &format!(r#"{{"components":{components}}}"#),
    )?;
    Ok(created.entities.into_iter().next().ok_or("an entity")?)
}

#[test]
fn entities_are_created_with_their_values_and_read_back() -> Outcome {
    let mut bench = fleet()?;
    let parent = made(&mut bench, r#"[{"type":"spatial.placement"}]"#)?;
    let args = format!(
        r#"{{"components":[{{"type":"fleet.craft","value":{{"fuel":42,"origin":{{"dock":3}}}}}},{{"type":"fleet.note","value":{{"mark":8}}}},{{"type":"game.visible"}},{{"type":"spatial.placement"}}],"parent":"{parent}","count":3}}"#
    );
    let live = bench.world.fingerprint(FingerprintForm::Layout)?;
    let plan = bench.plan(EntityCreateCommand::NAME, &args)?;
    assert!(plan.summary.starts_with("3 entities"), "{plan:?}");
    assert_eq!(
        bench.world.fingerprint(FingerprintForm::Layout)?,
        live,
        "a dry run makes nothing"
    );
    let created: EntityCreateResult = bench.call(EntityCreateCommand::NAME, &args)?;
    assert_eq!(created.entities.len(), 3);
    for entity in &created.entities {
        let got: EntityGetResult = bench.call_on_share(
            EntityGetCommand::NAME,
            &format!(r#"{{"entity":"{entity}"}}"#),
        )?;
        assert_eq!(&got.entity, entity);
        assert_eq!(got.archetype, created.archetype);
        let row = |name: &str| got.components.iter().find(|row| row.r#type == name);
        // The fields not named keep the starting value of the type.
        assert_eq!(
            json(&row("fleet.craft").ok_or("held")?.value)?,
            r#"{"fuel":42,"hull":7,"origin":{"dock":3,"serial":0},"drift":null}"#
        );
        assert_eq!(
            json(&row("fleet.note").ok_or("held")?.value)?,
            r#"{"mark":8}"#
        );
        assert_eq!(row("fleet.note").ok_or("held")?.enabled, None);
        assert!(row("game.visible").ok_or("held")?.enabled.is_some());
        assert_eq!(
            bench
                .world
                .parent_of(EntityHandle::parse(entity).map_err(|_| "a handle")?)?
                .map(text),
            Some(parent.clone())
        );
    }
    // Only the types asked; one the entity does not have is refused.
    let one = &created.entities[0];
    let some: EntityGetResult = bench.call(
        EntityGetCommand::NAME,
        &format!(r#"{{"entity":"{one}","types":["fleet.note"]}}"#),
    )?;
    assert_eq!(some.components.len(), 1);
    assert_eq!(
        bench.refusal(
            EntityGetCommand::NAME,
            &format!(r#"{{"entity":"{one}","types":["game.health"]}}"#)
        )?,
        "ecs.no_component"
    );
    Ok(())
}

#[test]
fn an_entity_takes_the_stable_identity_given() -> Outcome {
    let mut bench = fleet()?;
    let id = StableId::from_parts(1, 2).to_string();
    let given = format!(r#""type":"identity.stable_identity","value":"{id}""#);
    let args = format!(r#"{{"components":[{{{given}}}]}}"#);
    let live = bench.world.fingerprint(FingerprintForm::Layout)?;
    let _ = bench.plan(EntityCreateCommand::NAME, &args)?;
    assert_eq!(bench.world.fingerprint(FingerprintForm::Layout)?, live);
    let created: EntityCreateResult = bench.call(EntityCreateCommand::NAME, &args)?;
    assert_eq!(created.stable_id.as_ref(), Some(&id));
    let entity = &created.entities[0];
    let read = |bench: &mut Bench| -> Outcome<Option<String>> {
        let got: EntityGetResult = bench.call(
            EntityGetCommand::NAME,
            &format!(r#"{{"entity":"{entity}"}}"#),
        )?;
        Ok(got.stable_id)
    };
    assert_eq!(read(&mut bench)?.as_ref(), Some(&id));
    // Held already: refused for another entity, by the dry run as by the call, nothing made.
    let live = bench.world.fingerprint(FingerprintForm::Layout)?;
    assert_eq!(
        bench.plan_refusal(EntityCreateCommand::NAME, &args)?,
        "ecs.identity_taken"
    );
    assert_eq!(
        bench.refusal(EntityCreateCommand::NAME, &args)?,
        "ecs.identity_taken"
    );
    assert_eq!(bench.world.fingerprint(FingerprintForm::Layout)?, live);
    // Taken off, it comes back with the value given by the removal.
    let named = format!(r#""entity":"{entity}","type":"identity.stable_identity""#);
    let gone: ComponentRemoveResult =
        bench.call(ComponentRemoveCommand::NAME, &format!("{{{named}}}"))?;
    assert_eq!(read(&mut bench)?, None);
    let back = format!(r#"{{{named},"value":{}}}"#, json(&gone.value_before)?);
    let _: ComponentAddResult = bench.call(ComponentAddCommand::NAME, &back)?;
    assert_eq!(read(&mut bench)?.as_ref(), Some(&id));
    // Held already: neither given to another entity, nor written over the one of another.
    let bare: EntityCreateResult = bench.call(EntityCreateCommand::NAME, r#"{"components":[]}"#)?;
    let other = StableId::from_parts(3, 4).to_string();
    let named_other: EntityCreateResult = bench.call(
        EntityCreateCommand::NAME,
        &args.replace(id.as_str(), &other),
    )?;
    let live = bench.world.fingerprint(FingerprintForm::Layout)?;
    for (command, holder) in [
        (ComponentAddCommand::NAME, &bare.entities[0]),
        (ComponentSetCommand::NAME, &named_other.entities[0]),
    ] {
        let taken = format!(r#"{{"entity":"{holder}",{given}}}"#);
        assert_eq!(
            bench.plan_refusal(command, &taken)?,
            "ecs.identity_taken",
            "{command}"
        );
        assert_eq!(
            bench.refusal(command, &taken)?,
            "ecs.identity_taken",
            "{command}"
        );
    }
    assert_eq!(bench.world.fingerprint(FingerprintForm::Layout)?, live);
    // It starts from nothing: never made up.
    let (code, said) = bench.refusal_text(
        EntityCreateCommand::NAME,
        r#"{"components":[{"type":"identity.stable_identity"}]}"#,
    )?;
    assert_eq!(code, "command.invalid_arguments");
    assert!(said.contains("value"), "{said}");
    Ok(())
}

#[test]
fn a_creation_refused_makes_nothing_and_says_where() -> Outcome {
    let mut bench = fleet()?;
    let live = bench.world.fingerprint(FingerprintForm::Layout)?;
    let (code, said) = bench.refusal_text(
        EntityCreateCommand::NAME,
        r#"{"components":[{"type":"fleet.note"},{"type":"fleet.craft","value":{"fuel":101}}],"count":2}"#,
    )?;
    assert_eq!(code, "command.invalid_arguments");
    assert!(said.contains("fuel") && said.contains("0..=100"), "{said}");
    for (args, code) in [
        (
            r#"{"components":[{"type":"fleet.note"},{"type":"fleet.note"}]}"#,
            "ecs.duplicate_component",
        ),
        (
            r#"{"components":[{"type":"game.follows"}]}"#,
            "ecs.wrong_type",
        ),
        (
            r#"{"components":[{"type":"spatial.parent"}]}"#,
            "ecs.wrong_type",
        ),
        (
            r#"{"components":[{"type":"fleet.none"}]}"#,
            "ecs.unknown_type",
        ),
        (
            r#"{"components":[{"type":"fleet.craft","value":{"wings":2}}]}"#,
            "command.invalid_arguments",
        ),
        (r#"{"parent":"900v1"}"#, "command.stale_reference"),
        (
            r#"{"components":[{"type":"identity.stable_identity","value":"0000000000000001-0000000000000002"}],"count":2}"#,
            "command.invalid_arguments",
        ),
    ] {
        assert_eq!(
            bench.refusal(EntityCreateCommand::NAME, args)?,
            code,
            "{args}"
        );
    }
    assert_eq!(bench.world.fingerprint(FingerprintForm::Layout)?, live);
    Ok(())
}

#[test]
fn a_creation_the_world_cannot_hold_whole_leaves_no_entity() -> Outcome {
    let mut bench = fleet()?;
    let mut rules = test_rules();
    rules.entity_max = ENTITIES;
    bench.world = World::new(&fleet_types().freeze()?, &rules)?;
    // Room is left for two.
    for _ in 2..ENTITIES {
        bench.world.create_now(&mut ReflectedValues(&[]))?;
    }
    assert_eq!(
        bench.refusal(EntityCreateCommand::NAME, r#"{"count":3}"#)?,
        "ecs.full"
    );
    assert_eq!(bench.world.status()?.entities, ENTITIES - 2);
    let made: EntityCreateResult = bench.call(EntityCreateCommand::NAME, r#"{"count":2}"#)?;
    assert_eq!(made.entities.len(), 2);
    Ok(())
}

#[test]
fn a_component_is_written_whole_or_by_field_and_put_back() -> Outcome {
    let mut bench = fleet()?;
    let entity = made(
        &mut bench,
        r#"[{"type":"fleet.craft","value":{"fuel":42,"hull":3,"origin":{"dock":1,"serial":9}}}]"#,
    )?;
    let start = held(&mut bench, &entity, "fleet.craft")?;
    let set = |rest: &str| format!(r#"{{"entity":"{entity}","type":"fleet.craft",{rest}}}"#);
    // One field, inside a value: the others stay.
    let args = set(r#""field":"/origin/dock","value":6"#);
    let plan = bench.plan(ComponentSetCommand::NAME, &args)?;
    assert_eq!(plan.changes, ["before 1", "after 6"]);
    assert_eq!(held(&mut bench, &entity, "fleet.craft")?, start);
    let done: ValueSetResult = bench.call(ComponentSetCommand::NAME, &args)?;
    assert_eq!((json(&done.value)?, json(&done.value_before)?), ("6", "1"));
    let part: ValueResult =
        bench.call_on_share(ComponentGetCommand::NAME, &set(r#""field":"/origin""#))?;
    assert_eq!(json(&part.value)?, r#"{"dock":6,"serial":9}"#);
    let _: ValueSetResult = bench.call(
        ComponentSetCommand::NAME,
        &set(&format!(
            r#""field":"/origin/dock","value":{}"#,
            json(&done.value_before)?
        )),
    )?;
    assert_eq!(held(&mut bench, &entity, "fleet.craft")?, start);
    // The whole value: the starting value for what it does not name, the fields no command
    // writes kept at every depth.
    let done: ValueSetResult = bench.call(
        ComponentSetCommand::NAME,
        &set(r#""value":{"drift":0.5,"hull":99,"origin":{"serial":99}}"#),
    )?;
    assert_eq!(
        json(&done.value)?,
        r#"{"fuel":10,"hull":3,"origin":{"dock":0,"serial":9},"drift":0.5}"#
    );
    // The value of a field that holds one no command writes: that one is kept too.
    let done: ValueSetResult = bench.call(
        ComponentSetCommand::NAME,
        &set(r#""field":"/origin","value":{"dock":2,"serial":99}"#),
    )?;
    assert_eq!(json(&done.value)?, r#"{"dock":2,"serial":9}"#);
    // An optional field is emptied by `null`.
    let done: ValueSetResult = bench.call(
        ComponentSetCommand::NAME,
        &set(r#""field":"/drift","value":null"#),
    )?;
    assert_eq!(json(&done.value_before)?, "0.5");
    // The value given back by the first write puts everything back.
    let _: ValueSetResult = bench.call(
        ComponentSetCommand::NAME,
        &set(&format!(r#""value":{start}"#)),
    )?;
    assert_eq!(held(&mut bench, &entity, "fleet.craft")?, start);
    // Refused, nothing written: past the range, whole or by field; a field no command writes; a
    // field the type does not have; no value; a type the entity does not have; a link.
    for (rest, said) in [
        (r#""value":{"fuel":101}"#, "0..=100"),
        (r#""field":"/fuel","value":101"#, "0..=100"),
        (r#""field":"/hull","value":1"#, "read-only"),
        (r#""field":"/origin/serial","value":1"#, "read-only"),
        (r#""field":"/wings","value":1"#, "/wings"),
        (r#""field":"/fuel""#, "value"),
        (r#""field":"/fuel","value":"full""#, "kind"),
    ] {
        let (code, text) = bench.refusal_text(ComponentSetCommand::NAME, &set(rest))?;
        assert_eq!(code, "command.invalid_arguments", "{rest}");
        assert!(text.contains(said), "{rest}: {text}");
    }
    assert_eq!(held(&mut bench, &entity, "fleet.craft")?, start);
    for (ty, code) in [
        ("fleet.note", "ecs.no_component"),
        ("game.follows", "ecs.wrong_type"),
        ("spatial.parent", "ecs.wrong_type"),
    ] {
        assert_eq!(
            bench.refusal(
                ComponentSetCommand::NAME,
                &format!(r#"{{"entity":"{entity}","type":"{ty}","value":{{}}}}"#)
            )?,
            code,
            "{ty}"
        );
    }
    Ok(())
}

#[test]
fn a_component_added_removed_and_replaced_says_the_value_before() -> Outcome {
    let mut bench = fleet()?;
    // In the archetypes, then keyed by entity.
    for (ty, value) in [
        (
            "fleet.craft",
            r#"{"fuel":4,"hull":2,"origin":{"dock":1,"serial":5},"drift":1.5}"#,
        ),
        ("fleet.note", r#"{"mark":3}"#),
    ] {
        let entity = made(&mut bench, r#"[{"type":"game.health"}]"#)?;
        let named = format!(r#""entity":"{entity}","type":"{ty}""#);
        let give = format!(r#"{{{named},"value":{value}}}"#);
        let take = format!("{{{named}}}");
        assert!(
            bench
                .plan(ComponentAddCommand::NAME, &give)?
                .summary
                .contains("would be added")
        );
        let added: ComponentAddResult = bench.call(ComponentAddCommand::NAME, &give)?;
        assert!(!added.replaced && added.value_before.is_none(), "{ty}");
        assert_eq!(json(&added.value)?, value, "{ty}");
        // The starting value over it: replaced, and said.
        assert!(
            bench
                .plan(ComponentAddCommand::NAME, &take)?
                .summary
                .contains("would be replaced")
        );
        let over: ComponentAddResult = bench.call(ComponentAddCommand::NAME, &take)?;
        assert!(over.replaced, "{ty}");
        assert_eq!(over.archetype, added.archetype);
        assert_eq!(
            json(over.value_before.as_ref().ok_or("a value before")?)?,
            value
        );
        let _: ValueSetResult = bench.call(ComponentSetCommand::NAME, &give)?;
        let before = held(&mut bench, &entity, ty)?;
        assert!(
            bench
                .plan(ComponentRemoveCommand::NAME, &take)?
                .summary
                .contains("would be removed")
        );
        let gone: ComponentRemoveResult = bench.call(ComponentRemoveCommand::NAME, &take)?;
        assert_eq!(json(&gone.value_before)?, before, "{ty}");
        assert_eq!(
            bench.refusal(ComponentGetCommand::NAME, &take)?,
            "ecs.no_component"
        );
        // The value given back puts the component back, the fields no command changes included.
        let back = format!(r#"{{{named},"value":{}}}"#, json(&gone.value_before)?);
        let _: ComponentAddResult = bench.call(ComponentAddCommand::NAME, &back)?;
        assert_eq!(held(&mut bench, &entity, ty)?, before, "{ty}");
    }
    Ok(())
}

#[test]
fn a_value_without_json_keeps_no_command_from_its_work() -> Outcome {
    let mut bench = fleet()?;
    let entity = made(&mut bench, r#"[{"type":"fleet.lamp"}]"#)?;
    let handle = EntityHandle::parse(&entity).map_err(|_| "a handle")?;
    let lamp = format!(r#""entity":"{entity}","type":"fleet.lamp""#);
    let endless = Lamp {
        reach: f64::INFINITY,
    };
    bench.world.insert_now(handle, endless)?;
    bench.world.insert_now(handle, Seal)?;
    // The others are read; the marker is listed, and removed.
    let whole = format!(r#"{{"entity":"{entity}"}}"#);
    let got: EntityGetResult = bench.call(EntityGetCommand::NAME, &whole)?;
    let seen: Vec<_> = got
        .components
        .iter()
        .map(|row| (row.r#type.as_str(), row.value.json()))
        .collect();
    assert_eq!(seen, [("fleet.lamp", None), ("fleet.seal", None)]);
    let seal = format!(r#"{{"entity":"{entity}","type":"fleet.seal"}}"#);
    let _: ComponentRemoveResult = bench.call(ComponentRemoveCommand::NAME, &seal)?;
    assert_eq!(
        bench.refusal(ComponentRemoveCommand::NAME, &seal)?,
        "ecs.no_component"
    );
    // Replaced, and removed: the switch the row had is said.
    let set: ValueSetResult = bench.call(
        ComponentSetCommand::NAME,
        &format!(r#"{{{lamp},"value":{{"reach":2.0}}}}"#),
    )?;
    assert!(set.value_before.json().is_none());
    assert_eq!(json(&set.value)?, r#"{"reach":2.0}"#);
    bench.world.insert_now(handle, endless)?;
    let _: SwitchResult = bench.call(ComponentDisableCommand::NAME, &format!("{{{lamp}}}"))?;
    let gone: ComponentRemoveResult =
        bench.call(ComponentRemoveCommand::NAME, &format!("{{{lamp}}}"))?;
    assert_eq!(gone.enabled_before, Some(false));
    assert!(gone.value_before.json().is_none());
    Ok(())
}

#[test]
fn a_type_says_the_value_it_starts_from() -> Outcome {
    let mut bench = fleet()?;
    let craft: ComponentDescribeResult =
        bench.call(ComponentDescribeCommand::NAME, r#"{"type":"fleet.craft"}"#)?;
    assert_eq!(
        json(craft.default_value.as_ref().ok_or("a starting value")?)?,
        r#"{"fuel":10,"hull":7,"origin":{"dock":0,"serial":0},"drift":null}"#
    );
    // One without a JSON never keeps the type from being described.
    let beam: ComponentDescribeResult =
        bench.call(ComponentDescribeCommand::NAME, r#"{"type":"fleet.beam"}"#)?;
    assert_eq!((beam.fields.len(), beam.default_value), (1, None));
    Ok(())
}

#[test]
fn a_resource_is_read_written_and_put_back() -> Outcome {
    let mut bench = fleet()?;
    let whole = r#"{"type":"fleet.wind"}"#;
    let got: ValueResult = bench.call_on_share(WorldResourceGetCommand::NAME, whole)?;
    let start = json(&got.value)?.to_owned();
    assert_eq!(start, r#"{"speed":5,"gust":1}"#);
    let args = r#"{"type":"fleet.wind","field":"/speed","value":12}"#;
    assert_eq!(
        bench.plan(WorldResourceSetCommand::NAME, args)?.changes,
        ["before 5", "after 12"]
    );
    let before = bench.world.version();
    let set: ValueSetResult = bench.call(WorldResourceSetCommand::NAME, args)?;
    assert_eq!((json(&set.value)?, json(&set.value_before)?), ("12", "5"));
    assert_eq!(
        *bench.world.resource::<Wind>()?,
        Wind { speed: 12, gust: 1 }
    );
    // Written as the game writes it: what reads the resource sees it changed.
    let listed: ResourceListResult =
        bench.call(WorldResourceListCommand::NAME, r#"{"module":"fleet"}"#)?;
    let row = listed
        .resources
        .iter()
        .find(|row| row.name == "fleet.wind")
        .ok_or("listed")?;
    assert!(row.version >= before.0, "{row:?}");
    let _: ValueSetResult = bench.call(
        WorldResourceSetCommand::NAME,
        &format!(r#"{{"type":"fleet.wind","value":{start}}}"#),
    )?;
    assert_eq!(*bench.world.resource::<Wind>()?, Wind { speed: 5, gust: 1 });
    for (args, code) in [
        (
            r#"{"type":"fleet.wind","field":"/speed","value":31}"#,
            "command.invalid_arguments",
        ),
        (r#"{"type":"fleet.tide","value":{}}"#, "ecs.no_component"),
        (r#"{"type":"fleet.none","value":{}}"#, "ecs.unknown_type"),
    ] {
        assert_eq!(
            bench.refusal(WorldResourceSetCommand::NAME, args)?,
            code,
            "{args}"
        );
    }
    let (_, said) =
        bench.refusal_text(WorldResourceGetCommand::NAME, r#"{"type":"fleet.tide"}"#)?;
    assert!(said.contains("resource"), "never said of an entity: {said}");
    assert_eq!(*bench.world.resource::<Wind>()?, Wind { speed: 5, gust: 1 });
    Ok(())
}

#[test]
fn events_are_written_and_read_by_pages_with_their_step() -> Outcome {
    let mut bench = fleet()?;
    track::track_step(&mut bench.world, track::at(4))?;
    let add = |code: u32| format!(r#"{{"type":"fleet.signal","value":{{"code":{code}}}}}"#);
    let plan = bench.plan(WorldEventAddCommand::NAME, &add(1))?;
    assert_eq!(plan.changes, [r#"after {"code":1}"#]);
    // Added between two steps: events of the step that opens next.
    for (rank, code) in (0..).zip([1, 2, 3]) {
        let kept: EventKept = bench.call(WorldEventAddCommand::NAME, &add(code))?;
        assert_eq!((kept.number, kept.step, kept.rank), (rank, 5, rank));
        assert_eq!(json(&kept.value)?, format!(r#"{{"code":{code}}}"#));
    }
    track::track_step(&mut bench.world, track::at(5))?;
    let later: EventKept = bench.call(WorldEventAddCommand::NAME, &add(4))?;
    assert_eq!((later.number, later.step, later.rank), (3, 6, 0));
    // Page after page, on the world and on a share.
    let mut seen = Vec::new();
    let mut cursor = None;
    loop {
        let from = cursor.map_or(String::new(), |next: u64| format!(r#","cursor":"{next}""#));
        let page: EventReadResult = bench.call_on_share(
            WorldEventReadCommand::NAME,
            &format!(r#"{{"type":"fleet.signal","limit":3{from}}}"#),
        )?;
        assert_eq!(page.lost, 0);
        assert!(page.events.len() <= 3);
        if page.events.is_empty() {
            assert_eq!(page.next, 4);
            break;
        }
        cursor = Some(page.next);
        seen.extend(page.events.iter().map(|event| (event.step, event.rank)));
    }
    assert_eq!(seen, [(5, 0), (5, 1), (5, 2), (6, 0)]);
    // The queues past their window: what a cursor misses is counted, and only then.
    for tick in 6..40 {
        track::track_step(&mut bench.world, track::at(tick))?;
    }
    let past: EventReadResult = bench.call(
        WorldEventReadCommand::NAME,
        r#"{"type":"fleet.signal","cursor":"1"}"#,
    )?;
    assert_eq!((past.events.len(), past.next, past.lost), (0, 4, 3));
    let oldest: EventReadResult =
        bench.call(WorldEventReadCommand::NAME, r#"{"type":"fleet.signal"}"#)?;
    assert_eq!((oldest.next, oldest.lost), (4, 0));
    assert_eq!(
        bench.refusal(WorldEventAddCommand::NAME, &add(10))?,
        "command.invalid_arguments"
    );
    assert_eq!(
        bench.refusal(WorldEventReadCommand::NAME, r#"{"type":"fleet.craft"}"#)?,
        "ecs.unknown_type"
    );
    Ok(())
}

#[test]
fn a_link_carries_its_payload_and_gives_it_back() -> Outcome {
    let mut bench = fleet()?;
    let (target, source) = bench.target_and_source()?;
    let named = |ty: &str, target: EntityHandle| {
        format!(
            r#""type":"{ty}","source":"{}","target":"{}""#,
            text(source),
            text(target)
        )
    };
    let knows = named("game.knows", target);
    let pay = |payload: &str| format!(r#"{{{knows},"payload":{payload}}}"#);
    let added: RelationResult =
        bench.call(EntityRelationAddCommand::NAME, &pay(r#"{"rank":4}"#))?;
    assert!(added.changed && added.payload_before.is_none());
    assert_eq!(
        json(added.payload.as_ref().ok_or("a payload")?)?,
        r#"{"rank":4}"#
    );
    // The same pair without a payload stays as it is; with another, its payload is replaced.
    let same: RelationResult =
        bench.call(EntityRelationAddCommand::NAME, &format!("{{{knows}}}"))?;
    assert!(!same.changed);
    assert_eq!(same.payload, added.payload);
    let plan = bench.plan(EntityRelationAddCommand::NAME, &pay(r#"{"rank":9}"#))?;
    assert!(plan.summary.contains("payload"), "{plan:?}");
    let other: RelationResult =
        bench.call(EntityRelationAddCommand::NAME, &pay(r#"{"rank":9}"#))?;
    assert!(other.changed);
    assert_eq!(other.payload_before, added.payload);
    let listed: RelationListResult = bench.call_on_share(
        EntityRelationListCommand::NAME,
        &format!(r#"{{"entity":"{}","type":"game.knows"}}"#, text(source)),
    )?;
    assert_eq!(listed.pairs.len(), 1);
    assert_eq!(listed.pairs[0].payload, other.payload);
    let gone: RelationResult =
        bench.call(EntityRelationRemoveCommand::NAME, &format!("{{{knows}}}"))?;
    assert!(gone.changed && gone.payload.is_none());
    assert_eq!(gone.payload_before, other.payload);
    let back: RelationResult = bench.call(
        EntityRelationAddCommand::NAME,
        &pay(gone
            .payload_before
            .as_ref()
            .and_then(ValueText::json)
            .ok_or("a payload")?),
    )?;
    assert_eq!(back.payload, other.payload);
    // One target: the pair replaced gives its payload with its target.
    let first = format!("{{{}}}", named("game.follows", target));
    let _: RelationResult = bench.call(EntityRelationAddCommand::NAME, &first)?;
    let (elsewhere, _) = bench.target_and_source()?;
    let moved: RelationResult = bench.call(
        EntityRelationAddCommand::NAME,
        &format!("{{{}}}", named("game.follows", elsewhere)),
    )?;
    assert_eq!(moved.replaced_target, Some(text(target)));
    assert!(moved.payload_before.is_some());
    // A field no command writes keeps its value in a payload replaced.
    let tow = bench.world.types().key_of::<Tow>().ok_or("a link")?;
    let held = Tow {
        length: 1,
        serial: 9,
    };
    bench.world.relate_now(tow, source, target, &held)?;
    let towed: RelationResult = bench.call(
        EntityRelationAddCommand::NAME,
        &format!(
            r#"{{{},"payload":{{"length":3,"serial":4}}}}"#,
            named("fleet.tow", target)
        ),
    )?;
    assert_eq!(
        json(towed.payload.as_ref().ok_or("a payload")?)?,
        r#"{"length":3,"serial":9}"#
    );
    Ok(())
}
