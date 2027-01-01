//! The command that undoes a write of the world, named in the answer with its arguments
//! (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md
//! precision 52 point 7). Each is made of what the answer says already: nothing is read again.
//! A call that changed nothing names none.

use t3dd_command::{CallSite, ValueText};

use crate::commands::forms::{
    ComponentAddArgs, ComponentAddResult, ComponentRemoveArgs, ComponentRemoveResult,
    ComponentSetArgs, EntityMoveArgs, RandomSetArgs, RandomSetResult, RelationAddArgs,
    RelationArgs, RelationResult, ResourceSetArgs, SetParentArgs, SetParentResult, ValueSetResult,
};
use crate::commands::moving::MODE_COPY;
use crate::commands::{
    ComponentAddCommand, ComponentRemoveCommand, ComponentSetCommand, EntityRelationAddCommand,
    EntityRelationRemoveCommand, EntitySetParentCommand, WorldRandomSetCommand,
    WorldResourceSetCommand,
};

/// The value before as an argument, in place of `now`; none when nothing is to be put back (the
/// same value), or can be (a value without JSON): it is said.
fn replaced(before: &ValueText, now: &ValueText, site: &mut CallSite<'_>) -> Option<ValueText> {
    if before.json().is_some() && before == now {
        site.took_nothing();
        return None;
    }
    given(before, site)
}

/// The value before as an argument; where it has no JSON, says that nothing puts it back.
fn given(before: &ValueText, site: &mut CallSite<'_>) -> Option<ValueText> {
    if before.json().is_none() {
        site.not_undone(
            "the value before has no JSON: a number that is not finite, or a marker without a \
             starting value"
                .to_owned(),
            false,
        );
        return None;
    }
    Some(before.clone())
}

/// `component.set`, by itself with the value before.
pub(crate) fn component_set(
    args: &ComponentSetArgs,
    result: &ValueSetResult,
    site: &mut CallSite<'_>,
) {
    if let Some(value) = replaced(&result.value_before, &result.value, site) {
        let back = ComponentSetArgs {
            value,
            ..args.clone()
        };
        site.undone_by(ComponentSetCommand::NAME, &back);
    }
}

/// `world.resource.set`, by itself with the value before.
pub(crate) fn resource_set(
    args: &ResourceSetArgs,
    result: &ValueSetResult,
    site: &mut CallSite<'_>,
) {
    if let Some(value) = replaced(&result.value_before, &result.value, site) {
        let back = ResourceSetArgs {
            value,
            ..args.clone()
        };
        site.undone_by(WorldResourceSetCommand::NAME, &back);
    }
}

/// `component.add`: an addition by `component.remove`, a replacement by `component.set` with the
/// value before, or by itself when its switch changed too.
pub(crate) fn component_add(
    args: &ComponentAddArgs,
    result: &ComponentAddResult,
    site: &mut CallSite<'_>,
) {
    let Some(before) = &result.value_before else {
        let back = ComponentRemoveArgs {
            entity: args.entity.clone(),
            r#type: args.r#type.clone(),
        };
        site.undone_by(ComponentRemoveCommand::NAME, &back);
        return;
    };
    let same_switch = result.enabled == result.enabled_before;
    let value = if same_switch {
        replaced(before, &result.value, site)
    } else {
        given(before, site)
    };
    let Some(value) = value else {
        return;
    };
    if same_switch {
        let back = ComponentSetArgs {
            entity: args.entity.clone(),
            r#type: args.r#type.clone(),
            field: None,
            value,
        };
        site.undone_by(ComponentSetCommand::NAME, &back);
    } else {
        let back = ComponentAddArgs {
            value,
            enabled: result.enabled_before,
            ..args.clone()
        };
        site.undone_by(ComponentAddCommand::NAME, &back);
    }
}

/// `component.remove`, by `component.add` with the value and the switch before.
pub(crate) fn component_remove(
    args: &ComponentRemoveArgs,
    result: &ComponentRemoveResult,
    site: &mut CallSite<'_>,
) {
    if let Some(value) = given(&result.value_before, site) {
        let back = ComponentAddArgs {
            entity: args.entity.clone(),
            r#type: args.r#type.clone(),
            value,
            enabled: result.enabled_before,
        };
        site.undone_by(ComponentAddCommand::NAME, &back);
    }
}

/// `entity.set_parent`, by itself with the parent and the rank before.
pub(crate) fn set_parent(args: &SetParentArgs, result: &SetParentResult, site: &mut CallSite<'_>) {
    if !result.changed {
        site.took_nothing();
        return;
    }
    let back = SetParentArgs {
        entity: args.entity.clone(),
        position: result
            .parent_before
            .as_ref()
            .map(|_| result.position_before),
        parent: result.parent_before.clone(),
        keep_global: args.keep_global,
    };
    site.undone_by(EntitySetParentCommand::NAME, &back);
}

/// `entity.relation.add`: a pair made by `entity.relation.remove`; a pair replaced, or a payload
/// replaced, by itself with what it was.
pub(crate) fn relation_add(
    args: &RelationAddArgs,
    result: &RelationResult,
    site: &mut CallSite<'_>,
) {
    if !result.changed {
        site.took_nothing();
        return;
    }
    let Some(before) = &result.payload_before else {
        let back = RelationArgs {
            r#type: args.r#type.clone(),
            source: args.source.clone(),
            target: args.target.clone(),
        };
        site.undone_by(EntityRelationRemoveCommand::NAME, &back);
        return;
    };
    let target = result.replaced_target.as_ref().unwrap_or(&args.target);
    pair_back(&args.r#type, &args.source, target, before, site);
}

/// `entity.relation.remove`, by `entity.relation.add` with the payload before.
pub(crate) fn relation_remove(
    args: &RelationArgs,
    result: &RelationResult,
    site: &mut CallSite<'_>,
) {
    if let (true, Some(before)) = (result.changed, &result.payload_before) {
        pair_back(&args.r#type, &args.source, &args.target, before, site);
    } else {
        site.took_nothing();
    }
}

/// The pair of `source` and `target` put back with the payload `before`.
fn pair_back(ty: &str, source: &str, target: &str, before: &ValueText, site: &mut CallSite<'_>) {
    if let Some(payload) = given(before, site) {
        let back = RelationAddArgs {
            r#type: ty.to_owned(),
            source: source.to_owned(),
            target: target.to_owned(),
            payload,
        };
        site.undone_by(EntityRelationAddCommand::NAME, &back);
    }
}

/// `world.random.set`, by itself with the seed before.
pub(crate) fn random_set(result: &RandomSetResult, site: &mut CallSite<'_>) {
    if result.seed == result.seed_before {
        site.took_nothing();
        return;
    }
    let back = RandomSetArgs {
        seed: result.seed_before.clone(),
    };
    site.undone_by(WorldRandomSetCommand::NAME, &back);
}

/// `entity.move`: a copy takes nothing away; a move ends the handles the entities had.
pub(crate) fn entity_move(args: &EntityMoveArgs, site: &mut CallSite<'_>) {
    if args.mode != MODE_COPY {
        site.not_undone(
            "the handles the entities had in the world they left, the links to an entity left \
             behind and the types the other world does not have"
                .to_owned(),
            false,
        );
    } else {
        site.took_nothing();
    }
}
