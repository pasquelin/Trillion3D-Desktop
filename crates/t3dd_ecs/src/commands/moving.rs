//! `entity.move` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md
//! precision 52 point 6): entities taken out of the world of one track (`World::extract`) and
//! made in the world of another, both lent at node S2. Everything that can be refused is
//! refused before an entity leaves: the worlds, the types, the entities, an identity the world
//! of arrival holds already, its room.

use t3dd_base::{TickIndex, TrackId, message};
use t3dd_command::{
    COMMAND_DESCRIBE, CommandError, InvocationId, LENT_TRACKS_MOST, LendRefusal, Plan, Registry,
    WorldAccess, codes,
};

use crate::change::WorldVersion;
use crate::change::log::LogPosition;
use crate::commands::ENTITY_MOVED;
use crate::commands::forms::{
    ChangeCursor, ChangeListArgs, EntityMoveArgs, EntityMoveResult, VersionWindow,
};
use crate::commands::observe::{change_list, dense_types};
use crate::commands::reach::{entity_of, invalid, refused, type_of, write_world};
use crate::commands::reads::{EntityFilter, Page, Side, kind_text};
use crate::deferred::batch::CreationBatch;
use crate::deferred::{ExtractMode, ExtractSelection};
use crate::entity::EntityHandle;
use crate::entity::observer::{BatchOrigin, StructureKind};
use crate::entity::world::{World, WorldCells, identity_at};
use crate::identity::StableIdentity;
use crate::registry::ComponentKey;
use crate::registry::error::EcsError;
use crate::spatial::ParentLink;

/// Fixed (format): the `mode` of a move that leaves the entities in the first world too.
pub(crate) const MODE_COPY: &str = "copy";

/// The tracks `args` names, the one left then the one joined: two distinct ones.
pub(crate) fn tracks_of(args: &EntityMoveArgs) -> Result<(TrackId, TrackId), CommandError> {
    let track = |number: u32| {
        u16::try_from(number)
            .map(TrackId::from_raw)
            .map_err(|_| invalid("a track is a number `frame.track.list` gives"))
    };
    let (from, to) = (track(args.from_track)?, track(args.to_track)?);
    if from == to {
        return Err(invalid(
            "`from_track` and `to_track` name the same track: entities move between two worlds",
        ));
    }
    Ok((from, to))
}

/// The refusal of a world not lent to the call.
pub(crate) fn not_lent(refusal: LendRefusal) -> CommandError {
    match refusal {
        LendRefusal::PairRunning => refused(EcsError::PairRunning),
        LendRefusal::NotLent => CommandError::new(
            codes::UNAVAILABLE,
            message!("the worlds of these two tracks are not lent to this call here"; hint_command = COMMAND_DESCRIBE),
        ),
    }
}

/// What `entity.move` takes, decided.
struct Taken {
    mode: ExtractMode,
    /// The entities named or kept by the filter, their descendants with them when the
    /// hierarchy is followed.
    asked: Vec<EntityHandle>,
    /// The types of link followed.
    follow: Vec<ComponentKey>,
    /// Every entity that leaves or is copied, those the links add with them.
    chosen: Vec<EntityHandle>,
    /// Those the links that destroy their source added.
    closed: u32,
    /// The entities of `chosen` that keep their stable identity.
    identities: u32,
}

/// `entity.move` with `args` between the worlds of `from` and of `to`, decided.
fn taken(from: &WorldCells, to: &WorldCells, args: &EntityMoveArgs) -> Result<Taken, CommandError> {
    if from.pair_running() || to.pair_running() {
        return Err(refused(EcsError::PairRunning));
    }
    let mode = if args.mode == MODE_COPY {
        ExtractMode::Copy
    } else {
        ExtractMode::Move
    };
    let mut asked = Vec::new();
    if args.entities.is_empty() {
        if args.with.is_empty() && args.without.is_empty() {
            return Err(invalid(
                "name the entities in `entities`, or the types they have in `with` or `without`",
            ));
        }
        from.list_entities(
            &EntityFilter {
                with: &dense_types(from, &args.with)?,
                without: &dense_types(from, &args.without)?,
                changed: None,
                enabled: None,
            },
            Page {
                skip: 0,
                limit: usize::MAX,
            },
            &mut asked,
        )
        .map_err(refused)?;
    } else {
        if !(args.with.is_empty() && args.without.is_empty()) {
            return Err(invalid(
                "`with` and `without` choose entities when `entities` names none: give one or the other",
            ));
        }
        for entity in &args.entities {
            asked.push(entity_of(from, entity)?);
        }
    }
    let parent = from.types.key_of::<ParentLink>();
    let mut follow = Vec::with_capacity(args.follow.len());
    let mut descend = false;
    for name in &args.follow {
        let key = type_of(from, name)?;
        if Some(key) == parent {
            descend = true;
        } else if from.types.decl(key).map_err(refused)?.relation.is_none() {
            return Err(refused(EcsError::NotRelation));
        } else {
            follow.push(key);
        }
    }
    if descend {
        with_descendants(from, &mut asked)?;
    }
    let (chosen, closed) = from
        .selection(&ExtractSelection::entities(&asked, &follow), mode)
        .map_err(refused)?;
    let identities = identities_free(from, to, &chosen)?;
    // An entity that left has nowhere to come back to: the room is known before it leaves.
    let count = t3dd_base::saturated_u32(chosen.len()).saturating_sub(to.abandoned.count());
    if !to.entities().map_err(refused)?.has_room(count) {
        return Err(refused(EcsError::Full));
    }
    Ok(Taken {
        mode,
        asked,
        follow,
        chosen,
        closed,
        identities,
    })
}

/// Adds to `asked` the descendants of its entities, each once.
fn with_descendants(cells: &WorldCells, asked: &mut Vec<EntityHandle>) -> Result<(), CommandError> {
    let mut seen: t3dd_collections::FastSet<EntityHandle> = asked.iter().copied().collect();
    let mut next = 0;
    while let Some(&entity) = asked.get(next) {
        next += 1;
        cells
            .hierarchy_of(entity, Side::Target, &mut |child| {
                if seen.insert(child) {
                    asked.push(child);
                }
            })
            .map_err(refused)?;
    }
    Ok(())
}

/// How many of `chosen` have a stable identity the world of `to` keeps; refused when it holds
/// one of them already.
fn identities_free(
    from: &WorldCells,
    to: &WorldCells,
    chosen: &[EntityHandle],
) -> Result<u32, CommandError> {
    if to.types.key_of::<StableIdentity>().is_none() {
        return Ok(0);
    }
    let entities = from.entities().map_err(refused)?;
    let held = to.index().map_err(refused)?;
    let mut kept = 0_u32;
    for &entity in chosen {
        let at = entities.locate(entity).map_err(refused)?;
        if let Some(id) = identity_at(from, at).map_err(refused)? {
            if let Some(existing) = held.find(id) {
                return Err(refused(EcsError::IdentityTaken { existing }));
            }
            kept = kept.saturating_add(1);
        }
    }
    Ok(kept)
}

/// The plan of `entity.move` between the worlds of `from` and of `to`.
pub(crate) fn entity_move_plan(
    from: &WorldCells,
    to: &WorldCells,
    args: &EntityMoveArgs,
) -> Result<Plan, CommandError> {
    let decided = taken(from, to, args)?;
    let count = decided.chosen.len();
    let mut changes = vec![format!(
        "{} would keep their stable identity",
        decided.identities
    )];
    if decided.closed > 0 {
        changes.push(format!(
            "{} would come because a link destroys them with an entity taken",
            decided.closed
        ));
    }
    let (from_track, to_track) = (args.from_track, args.to_track);
    Ok(Plan {
        summary: match decided.mode {
            ExtractMode::Move => format!(
                "{count} entities would leave the world of track {from_track} for that of track {to_track}"
            ),
            ExtractMode::Copy => format!(
                "{count} entities of the world of track {from_track} would be copied into that of track {to_track}"
            ),
        },
        changes,
        ..Plan::default()
    })
}

/// The records the log of `cells` holds at `version` now: where the next one lands.
fn log_rank(cells: &WorldCells, version: WorldVersion) -> Result<u32, CommandError> {
    let mut count = 0_u32;
    cells
        .log_from_while(LogPosition { version, rank: 0 }, &mut |at, _| {
            if at == version {
                count = count.saturating_add(1);
            }
            true
        })
        .map_err(refused)?;
    Ok(count)
}

/// `entity.move` between two worlds lent, `from` then `to`: at most `limit` of the new handles
/// in the result, the log of the world of arrival giving every one.
pub(crate) fn entity_move(
    [from, to]: [&mut dyn WorldAccess; LENT_TRACKS_MOST],
    args: &EntityMoveArgs,
    limit: usize,
) -> Result<EntityMoveResult, CommandError> {
    let (from, to) = (write_world(from)?, write_world(to)?);
    let decided = taken(&from.cells, &to.cells, args)?;
    let mut batch = CreationBatch::new(to.types());
    // Nothing leaves before what the world of arrival can refuse is known: its log is read
    // first.
    let version = to.version();
    let rank = log_rank(&to.cells, version)?;
    let report = from
        .extract(
            &ExtractSelection::entities(&decided.asked, &decided.follow),
            decided.mode,
            &mut batch,
        )
        .map_err(refused)?;
    let count = arrive(to, &mut batch)?;
    let window = VersionWindow {
        from: version.0.saturating_sub(1),
        to: to.version().0,
    };
    let listed = change_list(
        &to.cells,
        &ChangeListArgs {
            after: window.from,
            kinds: vec![kind_text(StructureKind::Create).to_owned()],
            cursor: Some(ChangeCursor {
                version: version.0,
                rank,
            }),
            ..ChangeListArgs::default()
        },
        limit,
    )?;
    let entities: Vec<String> = listed.records.into_iter().map(|row| row.entity).collect();
    Ok(EntityMoveResult {
        count,
        more: u32::try_from(entities.len()).unwrap_or(u32::MAX) < count,
        entities,
        arrived: window,
        next: listed.next,
        identities_kept: decided.identities,
        dangling_refs: report.dangling_refs,
        types_absent: batch
            .types_absent()
            .iter()
            .map(|name| (*name).to_owned())
            .collect(),
    })
}

/// Applies `batch` whole to `to`, out of the frame: the entities made.
fn arrive(to: &mut World, batch: &mut CreationBatch) -> Result<u32, CommandError> {
    let origin = BatchOrigin::Service {
        owner: crate::MODULE_NAME,
    };
    let mut count = 0_u32;
    loop {
        let step = to.apply_creation_batch(batch, origin).map_err(refused)?;
        let lost = step
            .identities_refused
            .saturating_add(step.values_refused)
            .saturating_add(step.handles_refused);
        count = count.saturating_add(step.rows_applied.saturating_sub(lost));
        if step.done() {
            return Ok(count);
        }
    }
}

/// Says `entity.moved`: the tracks, the count and the window of `result`.
pub(crate) fn tell_moved(
    registry: &Registry,
    (track, tick, invocation): (TrackId, TickIndex, InvocationId),
    args: &EntityMoveArgs,
    result: &EntityMoveResult,
) {
    if let Some(topic) = registry.topic(ENTITY_MOVED.name) {
        registry.emit(
            topic,
            track,
            tick,
            invocation,
            [
                u64::from(args.from_track),
                u64::from(args.to_track),
                u64::from(result.count),
                result.arrived.from,
                result.arrived.to,
                0,
            ],
        );
    }
}
