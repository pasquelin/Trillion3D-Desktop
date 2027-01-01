//! The bodies of the commands that read the world, and the plans of those that write it: each
//! reads the cells of the world or of the share of its storage (`reach::read_cells`), never
//! writes them.

use t3dd_collections::{BitSet, CONTENT_HASH_BYTES, ContentHash, find_name};
use t3dd_command::{CommandError, Plan, ValueText};
use t3dd_reflect::{FieldDesc, FieldFlags, NumericRange, Reflect, TypeKind};

use crate::change::WorldVersion;
use crate::change::log::LogPosition;
use crate::commands::forms::ChangeCursor;
use crate::commands::forms::{
    ArchetypeListArgs, ArchetypeListResult, ArchetypeRow, ChangeListArgs, ChangeListResult,
    ChangeRow, ComponentDescribeResult, ComponentListArgs, ComponentListResult, ComponentRow,
    EntityDestroyArgs, EntityListArgs, EntityListResult, EntitySearchArgs, EntitySearchResult,
    FieldRow, FingerprintArgs, FingerprintResult, FingerprintRow, RandomSetArgs, RelationAddArgs,
    RelationArgs, RelationListArgs, RelationListResult, RelationRow, ResourceListArgs,
    ResourceListResult, ResourceRow, SetParentArgs, SwitchArgs,
};
use crate::commands::forms::{
    EventListArgs, EventListResult, EventReaderRow, EventRow, TypesReloadOutcomeRow,
    WorldStatusResult,
};
use crate::commands::reach::{entity_of, entity_text, invalid, refused, type_of};
use crate::commands::reads::{EntityFilter, KINDS, Page, Side, kind_text};
use crate::commands::values::{filled, keep_read_only, place_of, plain, refuse_parent_link, said};
use crate::commands::write::{seed_of, seed_text};
use crate::entity::EntityHandle;
use crate::entity::observer::StructureKind;
use crate::entity::world::{ReloadOutlook, TypesReloadOutcome, WorldCells, index_of};
use crate::fingerprint::{ComponentFilter, FingerprintForm, IdentityKeys};
use crate::registry::RekeyReport;
use crate::registry::decl::OnTargetDestroyed;
use crate::registry::decl::{
    ComponentDecl, RelationDecl, RelationTargets, Role, Storage, Tracking,
};
use crate::registry::error::{BorrowNow, EcsError};
use crate::registry::frozen::FrozenTypes;
use crate::registry::rules::RuleField;
use crate::registry::{ArchetypeId, ComponentKey};
use crate::spatial::{
    ChildPlace, DEEPEST, GlobalPlacement, HierarchyStatus, HierarchyTable, PARENT_LINK_NAME,
    ParentLink,
};
use t3dd_base::HasErrorCode;
use t3dd_math::{Affine, Vec3};

// ----- entities ------------------------------------------------------------------------------

/// The keys of the types `names`, each living in the archetypes.
pub(crate) fn dense_types(
    cells: &WorldCells,
    names: &[String],
) -> Result<Vec<ComponentKey>, CommandError> {
    names
        .iter()
        .map(|name| {
            let key = type_of(cells, name)?;
            cells.in_archetypes(key).map_err(refused)?;
            Ok(key)
        })
        .collect()
}

/// `entity.list`.
pub(crate) fn entity_list(
    cells: &WorldCells,
    args: &EntityListArgs,
    limit: usize,
) -> Result<EntityListResult, CommandError> {
    let with = dense_types(cells, &args.with)?;
    let without = dense_types(cells, &args.without)?;
    let enabled = match &args.enabled {
        Some(name) => {
            let key = type_of(cells, name)?;
            cells.in_archetypes(key).map_err(refused)?;
            if !cells.types.decl(key).map_err(refused)?.toggle {
                return Err(refused(EcsError::NotToggle));
            }
            Some(key)
        }
        None => None,
    };
    let changed = match args.changed_since {
        Some(_) if with.is_empty() => {
            return Err(invalid(
                "`changed_since` reads the rows of the types of `with`: name at least one",
            ));
        }
        Some(since) => Some(
            cells
                .changed_entities(&with, WorldVersion(since))
                .map_err(refused)?,
        ),
        None => None,
    };
    let skip = args.cursor.unwrap_or(0);
    let mut entities = Vec::new();
    let total = cells
        .list_entities(
            &EntityFilter {
                with: &with,
                without: &without,
                changed: changed.as_ref(),
                enabled,
            },
            Page { skip, limit },
            &mut entities,
        )
        .map_err(refused)?;
    let end = skip.saturating_add(u64::try_from(entities.len()).unwrap_or(u64::MAX));
    Ok(EntityListResult {
        entities: entities.into_iter().map(entity_text).collect(),
        total,
        next: (end < total).then_some(end),
    })
}

/// `entity.search`.
pub(crate) fn entity_search(
    cells: &WorldCells,
    args: &EntitySearchArgs,
    limit: usize,
) -> Result<EntitySearchResult, CommandError> {
    let mut found = Vec::new();
    let mut more = false;
    match (&args.stable_id, &args.name) {
        (None, None) => {
            return Err(invalid("name what to search: `stable_id`, `name`, or both"));
        }
        (Some(id), name) => {
            let id = t3dd_base::StableId::parse(id)
                .map_err(|_| invalid("a stable identity is `<16 hex>-<16 hex>`"))?;
            let held = cells.index().map_err(refused)?.find(id);
            if let Some(entity) = held {
                let named = match name {
                    // A name never interned names no entity.
                    Some(name) => match find_name(name) {
                        Some(name) => cells.is_named(entity, name).map_err(refused)?,
                        None => false,
                    },
                    None => true,
                };
                if named {
                    found.push(entity);
                }
            }
        }
        (None, Some(name)) => {
            // A name never interned names no entity.
            if let Some(name) = find_name(name) {
                more = cells
                    .entities_named(name, limit, &mut found)
                    .map_err(refused)?;
            }
        }
    }
    Ok(EntitySearchResult {
        entities: found.into_iter().map(entity_text).collect(),
        more,
    })
}

/// What `entity.destroy` does, decided before anything is written: the entities it destroys,
/// each once, deepest first (each before its parent; with `recursive`, each named entity and its
/// descendants), and the children it detaches, each with the parent it leaves, side by side.
pub(crate) struct Destruction {
    /// The entities destroyed, in the order of the write.
    pub(crate) destroyed: Vec<EntityHandle>,
    /// The children detached, each with the parent it leaves; the children of one parent side by
    /// side, so that the write reads the place of that parent once.
    pub(crate) detached: Vec<(EntityHandle, EntityHandle)>,
    /// The entities destroyed, by index.
    pub(crate) gone: BitSet,
}

/// Fixed (format): the ancestors of an entity at most, the bound of a walk up a tree: the
/// deepest depth a slot of the table of the hierarchy can say, plus one. A walk never loops,
/// whether the world keeps its hierarchy or not.
const ANCESTORS_MOST: usize = DEEPEST as usize + 1;

/// The ancestors of `entity`, from its parent up to its root, at most `most`.
fn ancestors(
    cells: &WorldCells,
    entity: EntityHandle,
    most: usize,
    out: &mut Vec<EntityHandle>,
) -> Result<(), CommandError> {
    out.clear();
    let mut at = entity;
    while out.len() < most
        && let Some(parent) = cells.parent_of(at).map_err(refused)?
    {
        out.push(parent);
        at = parent;
    }
    Ok(())
}

/// `entity.destroy` with `args`, decided: every entity named live. The depth of each entity is
/// that of the entity named it descends from, read once by a walk up, plus its level in the walk
/// of its tree: no walk up per entity destroyed.
pub(crate) fn destruction(
    cells: &WorldCells,
    args: &EntityDestroyArgs,
) -> Result<Destruction, CommandError> {
    // Each entity with its depth: that of the entity named, then one more per level below it.
    let mut depths: Vec<(usize, EntityHandle)> = Vec::new();
    let mut taken = BitSet::with_capacity(0);
    let mut chain = Vec::new();
    for text in &args.entities {
        let entity = entity_of(cells, text)?;
        if !taken.insert(index_of(entity)) {
            continue;
        }
        ancestors(cells, entity, ANCESTORS_MOST, &mut chain)?;
        let mut at = depths.len();
        depths.push((chain.len(), entity));
        while args.recursive
            && let Some(&(depth, parent)) = depths.get(at)
        {
            cells
                .for_each_child(parent, &mut |child, _| {
                    if taken.insert(index_of(child)) {
                        depths.push((depth.saturating_add(1), child));
                    }
                })
                .map_err(refused)?;
            at += 1;
        }
    }
    // Deepest first: each entity goes before its parent, whatever the trees named.
    depths.sort_by_key(|&(depth, _)| core::cmp::Reverse(depth));
    let destroyed: Vec<EntityHandle> = depths.into_iter().map(|(_, entity)| entity).collect();
    let mut detached = Vec::new();
    if !args.recursive {
        for &entity in &destroyed {
            cells
                .for_each_child(entity, &mut |child, _| {
                    if !taken.contains(index_of(child)) {
                        detached.push((child, entity));
                    }
                })
                .map_err(refused)?;
        }
    }
    Ok(Destruction {
        destroyed,
        detached,
        gone: taken,
    })
}

/// Whether an entity `decided` destroys is the target of a link that destroys its source with
/// it, a source not destroyed already: then more entities go than `decided` names. What the plan
/// says; the write counts the cascade as it goes.
fn may_cascade(cells: &WorldCells, decided: &Destruction) -> Result<bool, CommandError> {
    for &key in cells.relations_by_name.iter() {
        if cells.relation_rules.of(key) != OnTargetDestroyed::DestroySource {
            continue;
        }
        // The pairs of the type borrowed once; a type without a pair is passed.
        let pairs = cells
            .pairs(key)
            .map_err(refused)?
            .shared()
            .map_err(refused)?;
        if pairs.len() == 0 {
            continue;
        }
        let mut found = false;
        for &entity in &decided.destroyed {
            // A source destroyed already goes by itself.
            pairs.sources_of(entity, &mut |source, _| {
                found |= !decided.gone.contains(index_of(source));
            });
            if found {
                return Ok(true);
            }
        }
    }
    Ok(false)
}

/// The plan of `entity.destroy`: the same checks as its write, its lists of at most `limit`
/// lines each, in the order of the write.
pub(crate) fn entity_destroy_plan(
    cells: &WorldCells,
    args: &EntityDestroyArgs,
    limit: usize,
) -> Result<Plan, CommandError> {
    let decided = destruction(cells, args)?;
    let mut changes: Vec<String> = decided
        .destroyed
        .iter()
        .take(limit)
        .map(|entity| format!("destroy {entity}"))
        .collect();
    changes.extend(
        decided
            .detached
            .iter()
            .take(limit)
            .map(|(child, _)| format!("detach {child}")),
    );
    let cascade = if may_cascade(cells, &decided)? {
        ", more if links destroy their sources with them,"
    } else {
        ""
    };
    Ok(Plan {
        summary: format!(
            "{} entities would be destroyed{cascade} and {} children detached",
            decided.destroyed.len(),
            decided.detached.len()
        ),
        changes,
        ..Plan::default()
    })
}

/// The place of `entity` in the world, composed from the placements of its chain of parents
/// down to it, by the one composition of the propagation: right before the first propagation
/// too, when its global placement is not written yet. An entity without a placement has the
/// neutral one; `None` for an entity that has none and no parent. The walk up stops at the
/// deepest depth a slot of the table can say.
pub(crate) fn chain_place(
    cells: &WorldCells,
    entity: EntityHandle,
) -> Result<Option<GlobalPlacement>, CommandError> {
    let mut chain = Vec::new();
    ancestors(cells, entity, ANCESTORS_MOST, &mut chain)?;
    let mut place: Option<GlobalPlacement> = None;
    for &at in chain.iter().rev().chain(core::iter::once(&entity)) {
        let local = cells.placement_of(at).map_err(refused)?;
        place = match (place, local) {
            (Some(frame), local) => Some(frame.then_local(&local.unwrap_or_default())),
            (None, Some(local)) => Some(GlobalPlacement::of_root(&local)),
            (None, None) => None,
        };
    }
    Ok(place)
}

/// The inverse of the linear part of the place of `parent` in the world, and that place: what
/// keeps a child where it is under it. A parent scaled to nothing cannot hold a child in
/// place: refused.
fn parent_frame(
    cells: &WorldCells,
    parent: EntityHandle,
) -> Result<(GlobalPlacement, Affine), CommandError> {
    let frame = chain_place(cells, parent)?.unwrap_or_default();
    let inverse = Affine::from_mat3_translation(frame.linear, Vec3::ZERO)
        .try_inverse()
        .ok_or_else(|| {
            invalid("the new parent is scaled to nothing: a child cannot keep its place under it")
        })?;
    Ok((frame, inverse))
}

/// The children of `parent`, in their order, `left_out` left out.
pub(crate) fn children_of(
    cells: &WorldCells,
    parent: EntityHandle,
    left_out: EntityHandle,
) -> Result<Vec<EntityHandle>, CommandError> {
    let mut children = Vec::new();
    cells
        .for_each_child(parent, &mut |child, _| {
            if child != left_out {
                children.push(child);
            }
        })
        .map_err(refused)?;
    Ok(children)
}

/// The rank of `child` among the children of its parent; 0 without a parent.
pub(crate) fn rank_of(cells: &WorldCells, child: EntityHandle) -> Result<u32, CommandError> {
    let Some(parent) = cells.parent_of(child).map_err(refused)? else {
        return Ok(0);
    };
    let mut rank = 0_u32;
    let mut seen = false;
    cells
        .for_each_child(parent, &mut |at, _| {
            if at == child {
                seen = true;
            } else if !seen {
                rank = rank.saturating_add(1);
            }
        })
        .map_err(refused)?;
    Ok(rank)
}

/// What `entity.set_parent` decides, before anything is written: the plan and the write read
/// the same, and refuse the same.
pub(crate) struct ParentMove {
    /// The child.
    pub(crate) child: EntityHandle,
    /// The new parent; none detaches.
    pub(crate) parent: Option<EntityHandle>,
    /// The parent before.
    pub(crate) parent_before: Option<EntityHandle>,
    /// The rank among the children of the parent before.
    pub(crate) position_before: u32,
    /// The place among the children of the new parent.
    pub(crate) place: ChildPlace,
    /// The rank among the children of the new parent after.
    pub(crate) position: u32,
    /// Whether the child is at that parent and that rank already: nothing to write.
    pub(crate) unchanged: bool,
    /// With `keep_global`, the place of the new parent in the world and the inverse of its
    /// linear part (`parent_frame`), read once for the check and the write.
    pub(crate) frame: Option<(GlobalPlacement, Affine)>,
}

/// What `entity.set_parent` with `args` would do, every refusal of its write said first: a
/// child or a parent that no longer exists, a parent refused (`ecs.parent_refused`), a parent
/// scaled to nothing with `keep_global`.
pub(crate) fn parent_move(
    cells: &WorldCells,
    args: &SetParentArgs,
) -> Result<ParentMove, CommandError> {
    let child = entity_of(cells, &args.entity)?;
    let parent = args
        .parent
        .as_deref()
        .map(|parent| entity_of(cells, parent))
        .transpose()?;
    let parent_before = cells.parent_of(child).map_err(refused)?;
    let position_before = rank_of(cells, child)?;
    let (place, position) = match parent {
        Some(parent) => {
            cells.check_parent(child, parent).map_err(refused)?;
            let siblings = children_of(cells, parent, child)?;
            let last = siblings.len();
            let rank = args
                .position
                .map_or(last, |rank| usize::try_from(rank).unwrap_or(usize::MAX))
                .min(last);
            let place = match siblings.get(rank) {
                Some(_) if rank == 0 => ChildPlace::First,
                Some(&next) => ChildPlace::Before(next),
                None => ChildPlace::Last,
            };
            (place, t3dd_base::saturated_u32(rank))
        }
        None => (ChildPlace::Last, 0),
    };
    let unchanged = parent == parent_before && position == position_before;
    let frame = match (parent, args.keep_global, unchanged) {
        (Some(parent), true, false) => Some(parent_frame(cells, parent)?),
        _ => None,
    };
    Ok(ParentMove {
        child,
        parent,
        parent_before,
        position_before,
        place,
        position,
        unchanged,
        frame,
    })
}

/// The plan of `entity.set_parent`.
pub(crate) fn entity_set_parent_plan(
    cells: &WorldCells,
    args: &SetParentArgs,
) -> Result<Plan, CommandError> {
    let decided = parent_move(cells, args)?;
    let child = decided.child;
    let summary = match (decided.unchanged, decided.parent) {
        (true, _) => format!("{child} is at this place already: nothing would change"),
        (false, Some(parent)) => format!(
            "{child} would be the child {} of {parent}",
            decided.position
        ),
        (false, None) => format!("{child} would be detached"),
    };
    let mut changes = Vec::new();
    if !decided.unchanged
        && let Some(before) = decided.parent_before
    {
        changes.push(format!("{child} leaves {before}"));
    }
    Ok(Plan {
        summary,
        changes,
        ..Plan::default()
    })
}

/// The type of link `name`, its declaration of link, its source and its target.
pub(crate) fn pair_of(
    cells: &WorldCells,
    name: &str,
    source: &str,
    target: &str,
) -> Result<(ComponentKey, RelationDecl, EntityHandle, EntityHandle), CommandError> {
    let key = type_of(cells, name)?;
    refuse_parent_link(cells, key, EcsError::NotRelation.code())?;
    let link = cells
        .types
        .decl(key)
        .map_err(refused)?
        .relation
        .ok_or_else(|| refused(EcsError::NotRelation))?;
    Ok((
        key,
        link,
        entity_of(cells, source)?,
        entity_of(cells, target)?,
    ))
}

/// What a link of a source to a target meets, the same for the plan and the write.
#[derive(Default)]
pub(crate) struct LinkState {
    /// The payload of the pair, when the two are linked already.
    pub(crate) held: Option<ValueText>,
    /// Otherwise, for a type of one target, the target whose pair the link replaces, and the
    /// payload of that pair.
    pub(crate) replaced: Option<(EntityHandle, ValueText)>,
}

/// The state of the pair of `source` and `target` by `key`.
pub(crate) fn link_state(
    cells: &WorldCells,
    key: ComponentKey,
    link: RelationDecl,
    source: EntityHandle,
    target: EntityHandle,
) -> Result<LinkState, CommandError> {
    let mut held = None;
    let mut first = None;
    cells
        .pairs_of(key, source, Side::Source, &mut |other, payload| {
            if other == target {
                held = Some(said(payload));
            } else if link.targets == RelationTargets::One && first.is_none() {
                first = Some((other, said(payload)));
            }
        })
        .map_err(refused)?;
    let replaced = first.filter(|_| held.is_none());
    Ok(LinkState { held, replaced })
}

/// What `entity.relation.add` with some arguments does, everything it can refuse refused.
pub(crate) struct LinkMade {
    pub(crate) key: ComponentKey,
    pub(crate) link: RelationDecl,
    pub(crate) source: EntityHandle,
    pub(crate) target: EntityHandle,
    /// The payload written; `None` for a pair made already, left as it is.
    pub(crate) payload: Option<Box<dyn Reflect>>,
    pub(crate) state: LinkState,
}

/// `entity.relation.add` with `args`, decided: the payload is that given, read over the
/// starting value of the type (`ecs.not_copyable` for a type without one).
pub(crate) fn link_made(
    cells: &WorldCells,
    args: &RelationAddArgs,
) -> Result<LinkMade, CommandError> {
    let (key, link, source, target) = pair_of(cells, &args.r#type, &args.source, &args.target)?;
    let state = link_state(cells, key, link, source, target)?;
    let desc = cells.types.decl(key).map_err(refused)?.desc;
    let mut made =
        filled(desc, &args.payload).map_err(|error| error.at_field(place_of(args, "payload")))?;
    let mut fields = Ok(());
    cells
        .pairs_of(key, source, Side::Source, &mut |other, payload| {
            if other == target {
                fields = keep_read_only(&mut *made, payload);
            }
        })
        .map_err(refused)?;
    fields.map_err(|error| refused(EcsError::Reflect(error)))?;
    let kept = state.held.is_some() && args.payload.json().is_none();
    Ok(LinkMade {
        key,
        link,
        source,
        target,
        payload: (!kept).then_some(made),
        state,
    })
}

/// The plan of `entity.relation.add`.
pub(crate) fn relation_add_plan(
    cells: &WorldCells,
    args: &RelationAddArgs,
) -> Result<Plan, CommandError> {
    let decided = link_made(cells, args)?;
    let (source, target) = (decided.source, decided.target);
    let mut changes = Vec::new();
    if let Some((old, payload)) = &decided.state.replaced {
        changes.push(format!(
            "the pair of {source} to {old} would be replaced, its payload {}",
            plain(payload)
        ));
    }
    let summary = match (&decided.payload, &decided.state.held) {
        (None, _) => format!("{source} is linked to {target} already"),
        (Some(made), held) => {
            if let Some(held) = held {
                changes.push(format!("before {}", plain(held)));
            }
            changes.push(format!("after {}", plain(&said(&**made))));
            if held.is_some() {
                format!("the payload of the link of {source} to {target} would be replaced")
            } else {
                format!("{source} would be linked to {target}")
            }
        }
    };
    Ok(Plan {
        summary,
        changes,
        ..Plan::default()
    })
}

/// The plan of `entity.relation.remove`.
pub(crate) fn relation_remove_plan(
    cells: &WorldCells,
    args: &RelationArgs,
) -> Result<Plan, CommandError> {
    let (key, link, source, target) = pair_of(cells, &args.r#type, &args.source, &args.target)?;
    let held = link_state(cells, key, link, source, target)?.held;
    Ok(Plan {
        summary: if held.is_some() {
            format!("the link of {source} to {target} would be undone")
        } else {
            format!("{source} is not linked to {target}")
        },
        changes: held
            .iter()
            .map(|held| format!("before {}", plain(held)))
            .collect(),
        ..Plan::default()
    })
}

/// `entity.relation.list`.
pub(crate) fn relation_list(
    cells: &WorldCells,
    args: &RelationListArgs,
    limit: usize,
) -> Result<RelationListResult, CommandError> {
    let entity = entity_of(cells, &args.entity)?;
    let side = if args.side == "target" {
        Side::Target
    } else {
        Side::Source
    };
    let only = args
        .r#type
        .as_deref()
        .map(|name| type_of(cells, name))
        .transpose()?;
    let parent_link = cells.types.key_of::<ParentLink>();
    let skip = args.cursor.unwrap_or(0);
    let mut pairs = Vec::new();
    let mut seen = 0_u64;
    // A payload is written for the pairs of the page only.
    let mut take = |name: &'static str, other: EntityHandle, payload: Option<&dyn Reflect>| {
        if seen >= skip && pairs.len() < limit {
            pairs.push(RelationRow {
                r#type: name.to_owned(),
                other: entity_text(other),
                payload: payload.map(said).filter(|payload| payload.json().is_some()),
            });
        }
        seen = seen.saturating_add(1);
    };
    for &key in cells.types.keys_by_name() {
        if only.is_some_and(|only| only != key) {
            continue;
        }
        let decl = cells.types.decl(key).map_err(refused)?;
        if Some(key) == parent_link {
            cells
                .hierarchy_of(entity, side, &mut |other| {
                    take(PARENT_LINK_NAME, other, None)
                })
                .map_err(refused)?;
        } else if decl.relation.is_some() {
            cells
                .pairs_of(key, entity, side, &mut |other, payload| {
                    take(decl.desc.stable_name, other, Some(payload));
                })
                .map_err(refused)?;
        } else if only.is_some() {
            return Err(refused(EcsError::NotRelation));
        }
    }
    let end = skip.saturating_add(u64::try_from(pairs.len()).unwrap_or(u64::MAX));
    Ok(RelationListResult {
        pairs,
        next: (end < seen).then_some(end),
    })
}

// ----- components ----------------------------------------------------------------------------

/// What `component.list` says of the type of `key`.
fn component_row(cells: &WorldCells, key: ComponentKey) -> Result<ComponentRow, EcsError> {
    let decl: &ComponentDecl = cells.types.decl(key)?;
    Ok(ComponentRow {
        name: decl.desc.stable_name.to_owned(),
        module: cells.types.module(key)?.to_owned(),
        storage: match decl.storage {
            Storage::Dense => "dense",
            Storage::Keyed => "keyed",
        }
        .to_owned(),
        tracking: match cells.types.tracking(key)? {
            Tracking::Rows => "rows",
            Tracking::Chunks => "chunks",
        }
        .to_owned(),
        role: match decl.role {
            Role::Authored => "authored",
            Role::Runtime => "runtime",
            Role::Derived => "derived",
        }
        .to_owned(),
        toggle: decl.toggle,
        replicated: decl.replicated,
        predicted: decl.predicted,
        relation: decl.relation.is_some(),
        version: decl.desc.version,
    })
}

/// `component.list`.
pub(crate) fn component_list(
    cells: &WorldCells,
    args: &ComponentListArgs,
) -> Result<ComponentListResult, CommandError> {
    let mut types = Vec::new();
    for &key in cells.types.keys_by_name() {
        let module = cells.types.module(key).map_err(refused)?;
        if args.module.as_deref().is_some_and(|asked| asked != module) {
            continue;
        }
        types.push(component_row(cells, key).map_err(refused)?);
    }
    Ok(ComponentListResult { types })
}

/// The text of a range of numbers, `least..=most`.
pub(crate) fn range_text(range: NumericRange) -> String {
    match range {
        NumericRange::Signed { min, max } => format!("{min}..={max}"),
        NumericRange::Unsigned { min, max } => format!("{min}..={max}"),
        NumericRange::Float { min, max } => format!("{min}..={max}"),
    }
}

/// What `component.describe` says of one field.
fn field_row(field: &FieldDesc) -> FieldRow {
    FieldRow {
        name: field.name.to_owned(),
        aliases: field
            .aliases
            .iter()
            .map(|alias| (*alias).to_owned())
            .collect(),
        kind: field.value_kind.label().to_owned(),
        r#type: (field.kind)().stable_name.to_owned(),
        range: field.range.map(range_text).unwrap_or_default(),
        length: field
            .length
            .map(|length| format!("{}..={}", length.min, length.max))
            .unwrap_or_default(),
        unit: field.unit.map(|unit| unit.to_string()).unwrap_or_default(),
        read_only: field.flags.contains(FieldFlags::READ_ONLY),
    }
}

/// `component.describe`.
pub(crate) fn component_describe(
    cells: &WorldCells,
    key: ComponentKey,
) -> Result<ComponentDescribeResult, CommandError> {
    let desc = cells.types.decl(key).map_err(refused)?.desc;
    Ok(ComponentDescribeResult {
        row: component_row(cells, key).map_err(refused)?,
        aliases: desc
            .aliases
            .iter()
            .map(|alias| (*alias).to_owned())
            .collect(),
        shape: match desc.kind {
            TypeKind::Struct => "struct",
            TypeKind::Enum => "enum",
            TypeKind::Tuple => "tuple",
            TypeKind::Opaque => "opaque",
        }
        .to_owned(),
        kind: desc.value_kind.label().to_owned(),
        shape_hash: desc.shape_hash,
        fields: desc.fields.iter().map(field_row).collect(),
        variants: desc
            .variants
            .iter()
            .map(|variant| variant.name.to_owned())
            .collect(),
        default_value: desc
            .default_value
            .map(|made| said(&*made()))
            .filter(|value| value.json().is_some()),
    })
}

/// The plan of `component.enable` (`on`) or `component.disable`.
pub(crate) fn switch_plan(
    cells: &WorldCells,
    args: &SwitchArgs,
    on: bool,
) -> Result<Plan, CommandError> {
    let entity = entity_of(cells, &args.entity)?;
    let key = type_of(cells, &args.r#type)?;
    if !cells.types.decl(key).map_err(refused)?.toggle {
        return Err(refused(EcsError::NotToggle));
    }
    let at = cells
        .entities()
        .map_err(refused)?
        .locate(entity)
        .map_err(refused)?;
    let now = cells
        .stores
        .switch(key, at.archetype, at.row)
        .map_err(refused)?;
    let word = if on { "on" } else { "off" };
    Ok(Plan {
        summary: if now == on {
            format!("the switch {} of {entity} is {word} already", args.r#type)
        } else {
            format!("the switch {} of {entity} would be {word}", args.r#type)
        },
        ..Plan::default()
    })
}

// ----- the world -----------------------------------------------------------------------------

/// `world.archetype.list`.
pub(crate) fn archetype_list(
    cells: &WorldCells,
    args: &ArchetypeListArgs,
    limit: usize,
) -> Result<ArchetypeListResult, CommandError> {
    let archetypes = cells.archetypes.shared().map_err(refused)?;
    let first = args.cursor.unwrap_or(0);
    let mut rows = Vec::new();
    for (archetype, described) in archetypes.iter() {
        if u64::from(archetype.raw()) < first {
            continue;
        }
        if rows.len() == limit {
            return Ok(ArchetypeListResult {
                archetypes: rows,
                next: Some(u64::from(archetype.raw())),
            });
        }
        rows.push(archetype_row(cells, archetype, described)?);
    }
    Ok(ArchetypeListResult {
        archetypes: rows,
        next: None,
    })
}

/// What `world.archetype.list` says of `archetype`.
fn archetype_row(
    cells: &WorldCells,
    archetype: ArchetypeId,
    described: &crate::registry::archetype::Archetype,
) -> Result<ArchetypeRow, CommandError> {
    let counts = cells.archetype_counts(archetype).map_err(refused)?;
    Ok(ArchetypeRow {
        archetype: archetype.raw(),
        types: described
            .by_name()
            .iter()
            .map(|&key| cells.types.name_of(key).to_owned())
            .collect(),
        rows: counts.rows,
        chunks: counts.chunks,
        rows_per_chunk: described.rows_per_chunk(),
        used_bytes: counts.used_bytes,
        empty_bytes: counts.empty_bytes,
        group_key: described
            .group_key()
            .map(|key| cells.types.name_of(key).to_owned())
            .unwrap_or_default(),
    })
}

/// `world.resource.list`.
pub(crate) fn resource_list(cells: &WorldCells, args: &ResourceListArgs) -> ResourceListResult {
    let declared = cells.types.resources();
    let resources = declared
        .keys()
        .filter_map(|key| {
            let decl = declared.decl(key)?;
            let module = declared.module(key)?;
            if args.module.as_deref().is_some_and(|asked| asked != module) {
                return None;
            }
            Some(ResourceRow {
                name: decl.desc.stable_name.to_owned(),
                module: module.to_owned(),
                version: cells.resource_version_at(key).0,
                predicted: decl.predicted,
                changes_every_step: decl.changes_every_step,
            })
        })
        .collect();
    ResourceListResult { resources }
}

/// `world.hierarchy.status`: the counts the table of the hierarchy keeps, read in shared mode.
pub(crate) fn hierarchy_status(cells: &WorldCells) -> Result<HierarchyStatus, CommandError> {
    let key = cells
        .types
        .resources()
        .key_or_unknown::<HierarchyTable>()
        .map_err(refused)?;
    Ok(cells
        .read_resource::<HierarchyTable>(key)
        .map_err(refused)?
        .status())
}

/// `world.change.list`: the records the filter keeps from the cursor (after `args.after`
/// without one), at most `limit` (one more to end a pair of a link), the read of the log
/// stopped at the first record past the page, whose place in the log is the next cursor: the
/// next page starts there, found by searches by halves, the pages before never read again. A
/// `link_target` follows the record of its link and is kept with it; asked by `kinds`, every
/// one of the types asked is kept.
pub(crate) fn change_list(
    cells: &WorldCells,
    args: &ChangeListArgs,
    limit: usize,
) -> Result<ChangeListResult, CommandError> {
    let mut kinds = Vec::with_capacity(args.kinds.len());
    for asked in &args.kinds {
        let kind = KINDS
            .iter()
            .copied()
            .find(|kind| kind_text(*kind) == asked.as_str())
            .ok_or_else(|| {
                invalid("a kind of record is `create`, `destroy`, `add`, `remove`, `relate`, `unrelate`, `link_target` or `replace`")
            })?;
        kinds.push(kind);
    }
    let types = args
        .types
        .iter()
        .map(|name| type_of(cells, name))
        .collect::<Result<Vec<_>, _>>()?;
    let at = match args.cursor {
        Some(cursor) => LogPosition {
            version: WorldVersion(cursor.version),
            rank: cursor.rank,
        },
        None => LogPosition {
            version: WorldVersion(args.after).next(),
            rank: 0,
        },
    };
    let mut records = Vec::new();
    let mut next = None;
    // The place of the record read in the log: its version and its rank among its records.
    let mut place = (at.version.0, at.rank);
    let mut first = true;
    // Whether the record before was a link kept: its target follows it.
    let mut link_kept = false;
    let read = cells
        .log_from_while(at, &mut |version, record| {
            if first {
                first = false;
                if version.0 != place.0 {
                    place = (version.0, 0);
                }
            } else if version.0 == place.0 {
                place.1 = place.1.saturating_add(1);
            } else {
                place = (version.0, 0);
            }
            let kind = record.kind();
            let asked = (kinds.is_empty() || kinds.contains(&kind))
                && (types.is_empty() || record.key().is_some_and(|key| types.contains(&key)));
            let follows = kind == StructureKind::LinkTarget && link_kept;
            let kept = if kind == StructureKind::LinkTarget {
                follows || (!kinds.is_empty() && asked)
            } else {
                asked
            };
            link_kept = kept && matches!(kind, StructureKind::Relate | StructureKind::Unrelate);
            if !kept {
                return true;
            }
            if records.len() >= limit && !follows {
                next = Some(ChangeCursor {
                    version: place.0,
                    rank: place.1,
                });
                return false;
            }
            records.push(ChangeRow {
                version: version.0,
                kind: kind_text(kind).to_owned(),
                entity: entity_text(record.entity()),
                r#type: record
                    .key()
                    .map(|key| cells.types.name_of(key).to_owned())
                    .unwrap_or_default(),
            });
            true
        })
        .map_err(refused)?;
    Ok(ChangeListResult {
        records,
        next,
        gap_start: read.gap.map(|gap| gap.start.0),
        gap_end: read.gap.map(|gap| gap.end.0),
    })
}

/// `world.get_fingerprint`: each type of `components` named by its stable name or a former one,
/// refused when the world has none of that name, with `by_component` or not.
pub(crate) fn fingerprint(
    cells: &WorldCells,
    args: &FingerprintArgs,
) -> Result<FingerprintResult, CommandError> {
    let form = if args.form == "content" {
        FingerprintForm::Content
    } else {
        FingerprintForm::Layout
    };
    // Every name checked first, by component or not: a name the world does not know is
    // refused before any walk. Kept as a list only for the fingerprints by component.
    let names = if args.by_component {
        args.components
            .iter()
            .map(|name| type_of(cells, name).map(|key| cells.types.name_of(key)))
            .collect::<Result<Vec<&str>, _>>()?
    } else {
        for name in &args.components {
            type_of(cells, name)?;
        }
        Vec::new()
    };
    let whole = cells.fingerprint(form).map_err(refused)?;
    let mut components = Vec::new();
    if args.by_component {
        let keys = match args.keys.as_deref() {
            Some("identity") => IdentityKeys::Identity,
            _ => IdentityKeys::Layout,
        };
        let filter = if names.is_empty() {
            ComponentFilter::All
        } else {
            ComponentFilter::Named(&names)
        };
        let mut out = vec![("", ContentHash([0; CONTENT_HASH_BYTES])); cells.types.len()];
        let written = cells
            .fingerprint_components(&filter, keys, &mut out)
            .map_err(refused)?;
        out.truncate(written.written);
        components = out
            .into_iter()
            .map(|(name, hash)| FingerprintRow {
                r#type: name.to_owned(),
                fingerprint: hash.to_string(),
            })
            .collect();
    }
    Ok(FingerprintResult {
        fingerprint: whole.to_string(),
        components,
    })
}

/// The plan of `world.random.set`.
pub(crate) fn random_set_plan(
    cells: &WorldCells,
    args: &RandomSetArgs,
) -> Result<Plan, CommandError> {
    let seed = seed_of(&args.seed)?;
    let before = seed_text(cells.seed_now().map_err(refused)?);
    Ok(Plan {
        summary: format!(
            "the seed of the world would be {}, in place of {before}",
            seed_text(seed)
        ),
        ..Plan::default()
    })
}

/// The plan of `world.types.reload`: the dry run, on the cells of the world, of the reload to
/// `frozen` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 52 point 10 (c)).
pub(crate) fn types_reload_plan(
    cells: &WorldCells,
    frozen: &FrozenTypes,
) -> Result<Plan, CommandError> {
    let summary = match cells.reload_outlook(frozen).map_err(refused)? {
        ReloadOutlook::Same => String::from(
            "nothing would change: the declarations are those of the world, every type keeps its key",
        ),
        ReloadOutlook::PairRunning => String::from(
            "refused: the world is one side of a running pair (world.pair_running); stop the pair first",
        ),
        ReloadOutlook::Refused { ty, reason } => {
            let subject =
                ty.map_or_else(|| String::from("a type"), |ty| format!("the type `{ty}`"));
            format!(
                "refused, nothing would change: {subject} {}; {}",
                reason.cause(),
                reason.remedy()
            )
        }
        ReloadOutlook::BindingOpen => String::from(
            "refused: a graph is bound to the world (ecs.binding_open), the host running; reload the types where no graph is bound",
        ),
        ReloadOutlook::Rekeys { kept, added } => format!(
            "the {kept} types kept would take their new keys and {added} types would be added; the archetypes and the records of the log are counted by the reload",
        ),
    };
    Ok(Plan {
        summary,
        ..Plan::default()
    })
}

// ----- state of the world --------------------------------------------------------------------

/// The name of the variant `value` holds, as its reflection writes it.
fn variant_name(value: &dyn Reflect) -> &'static str {
    value
        .variant_rank()
        .and_then(|rank| value.type_desc().variants.get(rank))
        .map_or("", |variant| variant.name)
}

/// The outcome of a reload of the types, as `world.status` gives it.
fn reload_row(outcome: &TypesReloadOutcome) -> TypesReloadOutcomeRow {
    match outcome.result {
        Ok(report) => TypesReloadOutcomeRow {
            invocation: outcome.invocation,
            rekeyed: report != RekeyReport::default(),
            types: report.types_kept.saturating_add(report.types_added),
            archetypes: report.archetypes,
            log_records: report.log_records,
            refused: String::new(),
        },
        Err(error) => TypesReloadOutcomeRow {
            invocation: outcome.invocation,
            refused: error.code().as_str().to_owned(),
            ..TypesReloadOutcomeRow::default()
        },
    }
}

/// `world.status`: what the cells of the world say, read in shared mode, on the world as on a
/// share (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md precision 52 point 2).
pub(crate) fn world_status(cells: &WorldCells) -> Result<WorldStatusResult, CommandError> {
    let status = cells.status().map_err(refused)?;
    Ok(WorldStatusResult {
        world: status.world.raw(),
        entities: status.entities,
        reserved: status.reserved,
        archetypes: status.archetypes,
        chunks: status.chunks,
        resident_bytes: status.resident_bytes,
        chunk_target_bytes: status.chunk_target_bytes,
        chunk_rule_read_the_cache: status.chunk_rule_read_the_cache,
        identities: status.identities,
        identities_refused: status.identities_refused,
        values_refused: status.values_refused,
        storage_shares: status.storage_shares,
        storage_binding_open: status.storage_binding_open > 0,
        trim_kept_bytes: status.trim_kept_bytes,
        keyed_values: status.keyed_values,
        links: status.links,
        version: status.version.0,
        log_gaps: status.log_gaps,
        log_oversized_steps: status.log_oversized_steps,
        deferred_refused: status.deferred_refused,
        authority_refused: status.authority_refused,
        rows_unsaid: status.rows_unsaid,
        rows_unsaid_first: status.rows_unsaid_first.unwrap_or_default().to_owned(),
        oversized_groups: status.oversized_groups,
        world_batch_over_budget: status.world_batch_over_budget,
        events_lost: status.events_lost,
        tail_empty_bytes: status.tail_empty_bytes,
        chunk_used_bytes: status.chunk_used_bytes,
        tail_fragmented_warnings: status.tail_fragmented_warnings,
        rules_waiting: RuleField::ALL
            .iter()
            .filter(|field| status.rules_waiting.contains(**field))
            .map(|field| {
                field
                    .setting()
                    .map_or(FACTS_WAITING, |setting| setting.name())
                    .to_owned()
            })
            .collect(),
        authority_check_waiting: status
            .authority_check_waiting
            .map_or("", |mode| variant_name(&mode))
            .to_owned(),
        types_waiting: status.types_waiting,
        last_types_reload: status.last_types_reload.as_ref().map(reload_row),
    })
}

/// Fixed (format): the name `world.status` gives the facts of the machine when they wait, as
/// the rules read them.
const FACTS_WAITING: &str = "facts";

/// `world.event.list`: the declared types of events from the cursor, at most `limit`, each with
/// its queues and its readers, read in shared mode, on the world as on a share.
pub(crate) fn event_list(
    cells: &WorldCells,
    args: &EventListArgs,
    limit: usize,
) -> Result<EventListResult, CommandError> {
    let declared = cells.types.events();
    let start = usize::try_from(args.cursor.unwrap_or(0)).unwrap_or(usize::MAX);
    let mut events = Vec::new();
    let mut next = None;
    for key in declared.keys().skip(start) {
        let (Some(decl), Some(module)) = (declared.decl(key), declared.module(key)) else {
            continue;
        };
        if args.module.as_deref().is_some_and(|asked| asked != module) {
            continue;
        }
        if events.len() >= limit {
            next = Some(u32::from(key.raw()));
            break;
        }
        let mut readers = Vec::new();
        let mut queued = Vec::new();
        cells
            .event_readers(
                key,
                &mut |name, lost| {
                    readers.push(EventReaderRow {
                        name: name.to_owned(),
                        lost,
                    });
                },
                &mut |length| queued.push(u64::try_from(length).unwrap_or(u64::MAX)),
            )
            .map_err(refused)?;
        events.push(EventRow {
            name: decl.desc.stable_name.to_owned(),
            module: module.to_owned(),
            bytes: u64::try_from(decl.value_bytes()).unwrap_or(u64::MAX),
            presentation: decl.presentation,
            steps_kept: t3dd_base::saturated_u32(queued.len()),
            queued,
            readers,
        });
    }
    Ok(EventListResult { events, next })
}
