//! The command that undoes a write of the world, named in its answer with its arguments
//! (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md
//! precision 32): each test makes the call, then the one its answer names, and reads the world as
//! it was.

use t3dd_base::test_support::Outcome;
use t3dd_ecs::commands::*;
use t3dd_ecs::spatial::Placement;
use t3dd_ecs::{EntityHandle, FingerprintForm};

use crate::support::{Bench, text};
use crate::values::{fleet, held, made};

/// The components and the links of `entities`, as the commands read them.
fn read(bench: &mut Bench, entities: &[&str]) -> Outcome<Vec<(EntityGetResult, String)>> {
    let mut rows = Vec::new();
    for entity in entities {
        let args = format!(r#"{{"entity":"{entity}"}}"#);
        let whole: EntityGetResult = bench.call(EntityGetCommand::NAME, &args)?;
        let links: RelationListResult = bench.call(EntityRelationListCommand::NAME, &args)?;
        rows.push((whole, format!("{links:?}")));
    }
    Ok(rows)
}

/// A value, a field, a resource, a seed, a parent: the command undoes itself with what was there.
#[test]
fn set_way_back_round_trips() -> Outcome {
    let mut bench = fleet()?;
    let craft = made(
        &mut bench,
        r#"[{"type":"fleet.craft","value":{"fuel":4,"drift":1.5}},{"type":"fleet.note","value":{"mark":3}}]"#,
    )?;
    let parent = bench.spawn(Placement::default(), None)?;
    let first = text(bench.spawn(Placement::default(), Some(parent))?);
    let second = text(bench.spawn(Placement::default(), Some(parent))?);
    let wind = r#"{"type":"fleet.wind"}"#;
    let _: RandomSetResult = bench.call(WorldRandomSetCommand::NAME, r#"{"seed":"7"}"#)?;
    let entities = [craft.as_str(), first.as_str(), second.as_str()];
    let before = read(&mut bench, &entities)?;
    let blown: ValueResult = bench.call(WorldResourceGetCommand::NAME, wind)?;
    let content = bench.world.fingerprint(FingerprintForm::Content)?;
    for (command, args) in [
        (
            ComponentSetCommand::NAME,
            format!(r#"{{"entity":"{craft}","type":"fleet.craft","field":"/fuel","value":9}}"#),
        ),
        (
            ComponentSetCommand::NAME,
            format!(r#"{{"entity":"{craft}","type":"fleet.note","value":{{"mark":8}}}}"#),
        ),
        (
            WorldResourceSetCommand::NAME,
            r#"{"type":"fleet.wind","field":"/speed","value":12}"#.to_owned(),
        ),
        (WorldRandomSetCommand::NAME, r#"{"seed":"2a"}"#.to_owned()),
        (
            EntitySetParentCommand::NAME,
            format!(r#"{{"entity":"{first}","keep_global":true}}"#),
        ),
        (
            EntitySetParentCommand::NAME,
            format!(
                r#"{{"entity":"{second}","parent":"{}","position":0}}"#,
                text(parent)
            ),
        ),
    ] {
        assert_eq!(bench.undone(command, &args)?, command, "{args}");
        assert_eq!(read(&mut bench, &entities)?, before, "{command} {args}");
    }
    let again: ValueResult = bench.call(WorldResourceGetCommand::NAME, wind)?;
    assert_eq!(again, blown);
    let seed: RandomSetResult = bench.call(WorldRandomSetCommand::NAME, r#"{"seed":"7"}"#)?;
    assert_eq!(seed.seed_before, "7");
    assert_eq!(bench.world.fingerprint(FingerprintForm::Content)?, content);
    // The children stand in their order.
    let parent_of = |entity: &str| {
        format!(
            r#"{{"entity":"{entity}","parent":"{}","position":0}}"#,
            text(parent)
        )
    };
    let moved: SetParentResult = bench.call(EntitySetParentCommand::NAME, &parent_of(&first))?;
    assert!(!moved.changed, "the first child is still the first");
    Ok(())
}

/// A pair made, its payload replaced, the pair itself replaced, then removed.
#[test]
fn relation_way_back_round_trips() -> Outcome {
    let mut bench = fleet()?;
    let (target, source) = bench.target_and_source()?;
    let (elsewhere, _) = bench.target_and_source()?;
    let (add, remove) = (
        EntityRelationAddCommand::NAME,
        EntityRelationRemoveCommand::NAME,
    );
    let pair = |ty: &str, target: EntityHandle, payload: &str| {
        format!(
            r#"{{"type":"{ty}","source":"{}","target":"{}"{payload}}}"#,
            text(source),
            text(target)
        )
    };
    let source_text = text(source);
    let entities = [source_text.as_str()];
    let bare = read(&mut bench, &entities)?;
    let rank = |rank: u32| {
        pair(
            "game.knows",
            target,
            &format!(r#","payload":{{"rank":{rank}}}"#),
        )
    };
    assert_eq!(bench.undone(add, &rank(4))?, remove);
    assert_eq!(read(&mut bench, &entities)?, bare, "the pair made is gone");
    bench.way_back(add, &rank(4))?;
    bench.way_back(add, &pair("game.follows", target, ""))?;
    let linked = read(&mut bench, &entities)?;
    for (command, args) in [
        (add, rank(9)),
        (add, pair("game.follows", elsewhere, "")),
        (remove, pair("game.knows", target, "")),
        (remove, pair("game.follows", target, "")),
    ] {
        assert_eq!(bench.undone(command, &args)?, add, "{args}");
        assert_eq!(read(&mut bench, &entities)?, linked, "{command} {args}");
    }
    // A pair made already changes nothing: nothing to undo.
    let same = pair("game.follows", target, "");
    assert!(bench.way_back(add, &same)?.is_null());
    Ok(())
}

/// A component removed, added, or replaced, its switch with it.
#[test]
fn component_remove_way_back_round_trips() -> Outcome {
    let mut bench = fleet()?;
    let entity = made(
        &mut bench,
        r#"[{"type":"fleet.note","value":{"mark":3}},{"type":"fleet.lamp","value":{"reach":2.0}}]"#,
    )?;
    let named = |ty: &str| format!(r#""entity":"{entity}","type":"{ty}""#);
    let lamp = named("fleet.lamp");
    let _: SwitchResult = bench.call(ComponentDisableCommand::NAME, &format!("{{{lamp}}}"))?;
    let entities = [entity.as_str()];
    let before = read(&mut bench, &entities)?;
    let (add, set, remove) = (
        ComponentAddCommand::NAME,
        ComponentSetCommand::NAME,
        ComponentRemoveCommand::NAME,
    );
    for (command, args, back) in [
        (remove, format!("{{{}}}", named("fleet.note")), add),
        // Put back switched off, as it was.
        (remove, format!("{{{lamp}}}"), add),
        (
            add,
            format!(r#"{{{},"value":{{"mark":7}}}}"#, named("fleet.note")),
            set,
        ),
        (add, format!(r#"{{{lamp},"value":{{"reach":5.0}}}}"#), set),
        (
            add,
            format!(r#"{{{lamp},"value":{{"reach":5.0}},"enabled":true}}"#),
            add,
        ),
        (add, format!(r#"{{{}}}"#, named("fleet.craft")), remove),
    ] {
        assert_eq!(bench.undone(command, &args)?, back, "{args}");
        let rows = read(&mut bench, &entities)?;
        // The number of the archetype is the world's own; what it holds is the entity's.
        assert_eq!(rows[0].0.components, before[0].0.components, "{args}");
    }
    assert_eq!(held(&mut bench, &entity, "fleet.note")?, r#"{"mark":3}"#);
    // A switch asked of a type without one is refused before anything is written.
    assert_eq!(
        bench.refusal(
            add,
            &format!(r#"{{{},"enabled":true}}"#, named("fleet.note"))
        )?,
        "ecs.not_toggle"
    );
    Ok(())
}

/// A value, a seed or a component written as it was takes nothing away. Fault this test is made to
/// see: the call named all the same as its own way back.
#[test]
fn a_value_written_as_it_was_names_no_way_back() -> Outcome {
    let mut bench = fleet()?;
    let craft = made(
        &mut bench,
        r#"[{"type":"fleet.craft","value":{"fuel":4,"drift":1.5}}]"#,
    )?;
    let wind = r#"{"type":"fleet.wind","field":"/speed","value":12}"#.to_owned();
    for (command, args) in [
        (
            ComponentSetCommand::NAME,
            format!(r#"{{"entity":"{craft}","type":"fleet.craft","field":"/fuel","value":9}}"#),
        ),
        (
            ComponentAddCommand::NAME,
            format!(
                r#"{{"entity":"{craft}","type":"fleet.craft","value":{{"fuel":5,"drift":2.5}}}}"#
            ),
        ),
        (WorldResourceSetCommand::NAME, wind),
        (WorldRandomSetCommand::NAME, r#"{"seed":"2a"}"#.to_owned()),
    ] {
        assert!(!bench.way_back(command, &args)?.is_null(), "{command}");
        assert!(bench.way_back(command, &args)?.is_null(), "{command}");
    }
    Ok(())
}

/// What nothing puts back says so in its answer: an entity destroyed, a value JSON cannot say. Fault
/// this test is made to see: the value JSON cannot say passed over in silence.
#[test]
fn a_loss_of_the_running_world_is_said() -> Outcome {
    let mut bench = fleet()?;
    let entity = made(&mut bench, r#"[{"type":"fleet.lamp"}]"#)?;
    let handle = EntityHandle::parse(&entity).map_err(|_| "a handle")?;
    bench.world.insert_now(
        handle,
        crate::values::Lamp {
            reach: f64::INFINITY,
        },
    )?;
    let lost = bench.way_back(
        ComponentRemoveCommand::NAME,
        &format!(r#"{{"entity":"{entity}","type":"fleet.lamp"}}"#),
    )?;
    let gone = bench.way_back(
        EntityDestroyCommand::NAME,
        &format!(r#"{{"entities":["{entity}"]}}"#),
    )?;
    for said in [lost, gone] {
        assert!(said["command"].is_null(), "{said}");
        assert!(
            said["reason"]
                .as_str()
                .is_some_and(|reason| !reason.is_empty()),
            "{said}"
        );
    }
    Ok(())
}
