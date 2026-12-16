//! The commands `component.*`: the declared types and their descriptions; a switch turned on
//! and off, each the way back of the other.

use t3dd_base::test_support::Outcome;
use t3dd_ecs::commands::{ComponentDescribeResult, ComponentListResult, SwitchResult};
use t3dd_ecs::{Component, ReflectedValues};

use crate::support::{Bench, Health, Visible, text};
use t3dd_ecs::commands::{
    ComponentDescribeCommand, ComponentDisableCommand, ComponentEnableCommand, ComponentListCommand,
};

#[test]
fn component_list_and_describe() -> Outcome {
    let mut bench = Bench::new()?;
    let game: ComponentListResult =
        bench.call(ComponentListCommand::NAME, r#"{"module":"game"}"#)?;
    let names: Vec<&str> = game.types.iter().map(|row| row.name.as_str()).collect();
    assert_eq!(
        names,
        vec![
            "game.follows",
            "game.health",
            "game.knows",
            "game.tethered",
            "game.visible"
        ]
    );
    let visible = game
        .types
        .iter()
        .find(|row| row.name == "game.visible")
        .ok_or("listed")?;
    assert!(visible.toggle && !visible.relation);
    let follows = game
        .types
        .iter()
        .find(|row| row.name == "game.follows")
        .ok_or("listed")?;
    assert!(follows.relation);
    let every: ComponentListResult = bench.call_on_share(ComponentListCommand::NAME, "{}")?;
    assert!(every.types.len() > game.types.len());
    let knows: ComponentDescribeResult =
        bench.call(ComponentDescribeCommand::NAME, r#"{"type":"game.knows"}"#)?;
    assert_eq!(knows.shape, "struct");
    assert_eq!(knows.fields.len(), 1);
    assert_eq!(
        (
            knows.fields[0].name.as_str(),
            knows.fields[0].r#type.as_str()
        ),
        ("rank", "std.u32")
    );
    assert_eq!(
        bench.refusal(ComponentDescribeCommand::NAME, r#"{"type":"game.nothing"}"#)?,
        "ecs.unknown_type"
    );
    Ok(())
}

#[test]
fn switches_turn_and_turn_back() -> Outcome {
    let mut bench = Bench::new()?;
    let entity = bench.world.create_now(&mut ReflectedValues(&[
        (Health::DECL, &Health(1)),
        (Visible::DECL, &Visible),
    ]))?;
    let visible = bench.world.types().key_of::<Visible>().ok_or("declared")?;
    let args = format!(r#"{{"entity":"{}","type":"game.visible"}}"#, text(entity));
    let start = bench.world.is_enabled(entity, visible)?;
    let off: SwitchResult = bench.call(ComponentDisableCommand::NAME, &args)?;
    assert_eq!(off.switched, u32::from(start));
    assert!(!bench.world.is_enabled(entity, visible)?);
    let again: SwitchResult = bench.call(ComponentDisableCommand::NAME, &args)?;
    assert_eq!(again.switched, 0, "already off");
    let plan = bench.plan(ComponentEnableCommand::NAME, &args)?;
    assert!(plan.summary.contains("would be on"), "{plan:?}");
    assert!(
        !bench.world.is_enabled(entity, visible)?,
        "a dry run changes nothing"
    );
    let on: SwitchResult = bench.call(ComponentEnableCommand::NAME, &args)?;
    assert_eq!(on.switched, 1);
    assert!(bench.world.is_enabled(entity, visible)?);
    assert_eq!(
        bench.refusal(
            ComponentEnableCommand::NAME,
            &format!(r#"{{"entity":"{}","type":"game.health"}}"#, text(entity)),
        )?,
        "ecs.not_toggle"
    );
    Ok(())
}
