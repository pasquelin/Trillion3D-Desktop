//! `entity.move` (docs/specs/P1-coeur-du-moteur/004-monde-entites-et-composants/013-surface-de-commande.md
//! precision 52 point 6): entities passed between the worlds of two tracks lent at node S2.

use core::any::{Any, TypeId};
use std::collections::BTreeSet;

use t3dd_base::test_support::Outcome;
use t3dd_base::{StableId, TrackId};
use t3dd_command::test_support::{KeptAnswers, TestServiceLot, local_person, result_of};
use t3dd_command::{
    CallRequest, CallSource, CallTicket, Envelope, LendRefusal, LentReads, LentWorlds, Plan,
    Registry, Status, WorldAccess, WorldRead,
};
use t3dd_ecs::commands::*;
use t3dd_ecs::spatial::{GlobalPlacement, ParentLink, Placement};
use t3dd_ecs::test_support::{reflected, test_rules, test_world, type_key};
use t3dd_ecs::{Component, EntityHandle, FingerprintForm, ReflectedValues, StableIdentity, World};
use t3dd_reflect::Reflect;

use crate::support::{Follows, Health, Tethered, declared, text};
use crate::values::{ENTITIES, fleet_types};

/// The track of the second world.
const SECOND: TrackId = TrackId::from_raw(1);

/// The worlds of two tracks, lent as the service lot of a host lends them.
struct Lent {
    worlds: [World; 2],
}

impl Lent {
    fn rank(track: TrackId) -> Result<usize, LendRefusal> {
        match track {
            TrackId::MAIN => Ok(0),
            SECOND => Ok(1),
            _ => Err(LendRefusal::NotLent),
        }
    }
}

impl WorldRead for Lent {
    fn with_resource(&self, id: TypeId, f: &mut dyn FnMut(&dyn Any)) -> bool {
        self.worlds[0].with_resource(id, f)
    }

    fn as_any(&self) -> &dyn Any {
        self
    }

    fn lent_reads(&self) -> Option<&dyn LentReads> {
        Some(self)
    }
}

impl WorldAccess for Lent {
    fn with_resource_mut(&mut self, id: TypeId, f: &mut dyn FnMut(&mut dyn Any)) -> bool {
        self.worlds[0].with_resource_mut(id, f)
    }

    fn as_any_mut(&mut self) -> &mut dyn Any {
        self
    }

    fn lent_worlds(&mut self) -> Option<&mut dyn LentWorlds> {
        Some(self)
    }
}

impl LentWorlds for Lent {
    fn has(&self, track: TrackId) -> bool {
        Self::rank(track).is_ok()
    }

    fn may_lend(&self, _track: TrackId) -> Result<(), LendRefusal> {
        Ok(())
    }

    fn want(&mut self, _track: TrackId) {}

    fn world(&mut self, track: TrackId) -> Result<&mut dyn WorldAccess, LendRefusal> {
        Ok(&mut self.worlds[Self::rank(track)?])
    }

    fn two(&mut self, a: TrackId, b: TrackId) -> Result<[&mut dyn WorldAccess; 2], LendRefusal> {
        let [first, second] = self
            .worlds
            .get_disjoint_mut([Self::rank(a)?, Self::rank(b)?])
            .map_err(|_| LendRefusal::NotLent)?;
        Ok([first, second])
    }
}

impl LentReads for Lent {
    fn read(&self, track: TrackId) -> Result<&dyn WorldRead, LendRefusal> {
        Ok(&self.worlds[Self::rank(track)?])
    }
}

/// Two worlds of a host, its registry and its service lot.
struct Service {
    registry: Registry,
    lot: TestServiceLot,
    lent: Lent,
    source: CallSource,
    answers: KeptAnswers,
}

impl Service {
    /// The first world holds the types of the fleet, the second those of the bench: a type of
    /// the fleet is absent there.
    fn new() -> Outcome<Self> {
        let registry = t3dd_command::test_support::test_registry(
            &[&t3dd_command::CORE_SET, &SET],
            vec![Box::new(declared())],
        )?;
        let lot = TestServiceLot::open(&registry)?;
        registry
            .open_track(
                SECOND,
                &t3dd_command::PlayLimits::with_rules(
                    core::num::NonZeroU32::new(registry.host().steps_per_second).ok_or("a rate")?,
                ),
            )
            .map_err(|error| format!("the second track opens: {error:?}"))?;
        Ok(Self {
            registry,
            lot,
            lent: Lent {
                worlds: [test_world(fleet_types())?, test_world(declared())?],
            },
            source: local_person(true),
            answers: KeptAnswers::default(),
        })
    }

    fn answer(&mut self, request: CallRequest<'_>) -> Outcome<Box<Envelope>> {
        match self.registry.call(&mut self.source, request) {
            CallTicket::Ready(envelope) => Ok(envelope),
            CallTicket::Queued(invocation) => {
                self.lot.run(&self.registry, &mut self.lent);
                Ok(self
                    .answers
                    .take(&self.registry, invocation)
                    .ok_or("an answer")?)
            }
        }
    }

    /// The result of a move, whose answer says what nothing undoes: the handles left. A copy takes
    /// nothing away. Fault this check is made to see: a move that says it takes nothing away.
    fn call(&mut self, args: &str) -> Outcome<EntityMoveResult> {
        let envelope = self.answer(CallRequest::json(EntityMoveCommand::NAME, args))?;
        let back = envelope.json_value(&self.registry)["way_back"].clone();
        let copies = args.contains(r#""mode":"copy""#);
        assert_eq!(back["kind"] == "none", !copies, "{args}: {back}");
        assert_eq!(back.is_null(), copies, "{args}: {back}");
        Ok(result_of(EntityMoveCommand::NAME, &envelope)?)
    }

    /// The code the move is refused with; the two worlds are left as they were.
    fn refusal(&mut self, args: &str) -> Outcome<String> {
        let before = self.layouts()?;
        let envelope = self.answer(CallRequest::json(EntityMoveCommand::NAME, args))?;
        assert_ne!(envelope.status, Status::Done, "{args}");
        assert_eq!(before, self.layouts()?, "nothing moved: {args}");
        let error = envelope.error.as_ref().ok_or("an error")?;
        Ok(error.0.code.as_str().to_owned())
    }

    /// The fingerprint of the layout of each world.
    fn layouts(&self) -> Outcome<[t3dd_collections::ContentHash; 2]> {
        let of = |world: &World| world.fingerprint(FingerprintForm::Layout);
        Ok([of(&self.lent.worlds[0])?, of(&self.lent.worlds[1])?])
    }
}

/// The handle `text` writes.
fn handle(text: &str) -> Outcome<EntityHandle> {
    Ok(EntityHandle::parse(text).map_err(|_| "a handle")?)
}

/// The arguments of a move from the track `from` to the other, `rest` besides.
fn from(from: u32, rest: &str) -> String {
    format!(r#"{{"from_track":{from},"to_track":{},{rest}}}"#, 1 - from)
}

/// The identity of the tests of number `n`.
fn identity(n: u64) -> StableId {
    StableId::from_parts(n, 7)
}

/// An entity of `world` of health `life`, of identity `n`, under `parent`.
fn spawn(
    world: &mut World,
    life: u32,
    n: u64,
    parent: Option<EntityHandle>,
) -> Outcome<EntityHandle> {
    let (health, id) = (Health(life), StableIdentity(identity(n)));
    let (local, global) = (Placement::default(), GlobalPlacement::default());
    let mut values: Vec<(_, &dyn Reflect)> = vec![
        (Health::DECL, &health),
        (StableIdentity::DECL, &id),
        (Placement::DECL, &local),
        (GlobalPlacement::DECL, &global),
    ];
    let link = parent.map(|parent| ParentLink { parent });
    if let Some(link) = &link {
        values.push((ParentLink::DECL, link));
    }
    Ok(world.create_now(&mut ReflectedValues(&values))?)
}

#[test]
fn entity_move_round_trips_between_two_tracks() -> Outcome {
    let mut service = Service::new()?;
    let world = &mut service.lent.worlds[0];
    let root = spawn(world, 1, 1, None)?;
    let child = spawn(world, 2, 2, Some(root))?;
    let follower = spawn(world, 3, 3, None)?;
    let tethered = spawn(world, 4, 4, None)?;
    let stays = spawn(world, 5, 5, None)?;
    world.relate_now(type_key::<Follows>(world)?, follower, root, &Follows)?;
    world.relate_now(type_key::<Tethered>(world)?, tethered, root, &Tethered)?;
    // A link to an entity left behind: it names nothing in the other world.
    world.relate_now(type_key::<Follows>(world)?, child, stays, &Follows)?;
    let content = world.fingerprint(FingerprintForm::Content)?;
    let args = from(
        0,
        &format!(
            r#""entities":["{}"],"mode":"move","follow":["spatial.parent","game.follows"]"#,
            text(root)
        ),
    );
    let envelope = service.answer(CallRequest::json(EntityMoveCommand::NAME, &args).dry_run())?;
    let plan: Plan = result_of(EntityMoveCommand::NAME, &envelope)?;
    assert!(plan.summary.starts_with("4 entities"), "{plan:?}");
    assert!(
        service.lent.worlds[0].contains(root),
        "a dry run moves nothing"
    );
    let gone = service.call(&args)?;
    assert_eq!(
        (gone.count, gone.identities_kept, gone.dangling_refs),
        (4, 4, 1)
    );
    assert!(!gone.more && gone.next.is_none());
    assert_eq!(gone.entities.len(), 4);
    let left = &service.lent.worlds[0];
    assert!(left.contains(stays));
    for entity in [root, child, follower, tethered] {
        assert!(!left.contains(entity));
    }
    // Their identities, their values, their tree and their links are in the other world.
    let there = &service.lent.worlds[1];
    let found = |n| there.find_stable(identity(n)).ok_or("arrived");
    let (new_root, new_child) = (found(1)?, found(2)?);
    assert_eq!(reflected::<Health>(there, new_child)?, Health(2));
    assert_eq!(there.parent_of(new_child)?, Some(new_root));
    let mut targets = Vec::new();
    there.for_each_target(type_key::<Follows>(there)?, found(3)?, &mut |target, _| {
        targets.push(target);
    })?;
    assert_eq!(targets, [new_root]);
    let arrived: BTreeSet<EntityHandle> = gone
        .entities
        .iter()
        .map(|text| handle(text))
        .collect::<Outcome<_>>()?;
    let expected = [found(1)?, found(2)?, found(3)?, found(4)?];
    assert_eq!(arrived, BTreeSet::from(expected));
    // Back in the first world, the same content, the link left behind apart.
    let named: Vec<String> = gone
        .entities
        .iter()
        .map(|entity| format!("\"{entity}\""))
        .collect();
    let back = service.call(&from(
        1,
        &format!(r#""entities":[{}],"mode":"move""#, named.join(",")),
    ))?;
    assert_eq!((back.count, back.identities_kept), (4, 4));
    assert!(
        expected
            .iter()
            .all(|&entity| !service.lent.worlds[1].contains(entity))
    );
    let home = &mut service.lent.worlds[0];
    let home_child = home.find_stable(identity(2)).ok_or("back")?;
    home.relate_now(type_key::<Follows>(home)?, home_child, stays, &Follows)?;
    assert_eq!(home.fingerprint(FingerprintForm::Content)?, content);
    Ok(())
}

#[test]
fn entity_move_gives_every_new_handle() -> Outcome {
    let mut service = Service::new()?;
    let limit = usize::try_from(service.registry.page_limit(0))?;
    let count = limit + 5;
    // The world of arrival made entities at the same version already: never given as arrived.
    let before =
        service.lent.worlds[1].create_now(&mut ReflectedValues(&[(Health::DECL, &Health(0))]))?;
    for life in 0..u32::try_from(count)? {
        service.lent.worlds[0]
            .create_now(&mut ReflectedValues(&[(Health::DECL, &Health(life))]))?;
    }
    let moved = service.call(&from(0, r#""with":["game.health"],"mode":"move""#))?;
    assert_eq!(usize::try_from(moved.count)?, count);
    assert_eq!(moved.entities.len(), limit);
    assert!(moved.more);
    let next = moved.next.ok_or("the rest of the log")?;
    let mut handles: BTreeSet<EntityHandle> = moved
        .entities
        .iter()
        .map(|text| handle(text))
        .collect::<Outcome<_>>()?;
    assert_eq!(handles.len(), limit);
    // The rest by `world.change.list`, from the cursor given.
    let [_, arrival] = service.lent.worlds;
    let mut bench = crate::support::Bench::on(arrival)?;
    let rest: ChangeListResult = bench.call(
        WorldChangeListCommand::NAME,
        &format!(
            r#"{{"after":"{}","kinds":["create"],"cursor":{{"version":"{}","rank":{}}}}}"#,
            moved.arrived.from, next.version, next.rank
        ),
    )?;
    for row in &rest.records {
        assert!(handles.insert(handle(&row.entity)?), "given once");
    }
    assert_eq!(handles.len(), count);
    assert!(!handles.contains(&before));
    Ok(())
}

#[test]
fn entity_move_copy_keeps_the_source() -> Outcome {
    let mut service = Service::new()?;
    let world = &mut service.lent.worlds[0];
    let entity = spawn(world, 6, 6, None)?;
    world.insert_now(entity, crate::values::Note { mark: 2 })?;
    let layout = world.fingerprint(FingerprintForm::Layout)?;
    let args = from(
        0,
        &format!(r#""entities":["{}"],"mode":"copy""#, identity(6)),
    );
    let copied = service.call(&args)?;
    assert_eq!((copied.count, copied.identities_kept), (1, 1));
    assert_eq!(copied.types_absent, ["fleet.note"]);
    assert_eq!(
        service.lent.worlds[0].fingerprint(FingerprintForm::Layout)?,
        layout
    );
    assert_eq!(
        reflected::<Health>(&service.lent.worlds[1], handle(&copied.entities[0])?)?,
        Health(6)
    );
    // The identity is there now: refused, in both modes, before anything leaves.
    assert_eq!(service.refusal(&args)?, "ecs.identity_taken");
    assert_eq!(
        service.refusal(&args.replace("copy", "move"))?,
        "ecs.identity_taken"
    );
    Ok(())
}

#[test]
fn entity_move_brings_the_descendants_by_the_hierarchy_alone() -> Outcome {
    let mut service = Service::new()?;
    let world = &mut service.lent.worlds[0];
    let root = spawn(world, 6, 6, None)?;
    let child = spawn(world, 7, 7, Some(root))?;
    let args = from(
        0,
        &format!(
            r#""entities":["{}"],"mode":"move","follow":["spatial.parent"]"#,
            text(root)
        ),
    );
    assert_eq!(service.call(&args)?.count, 2);
    assert!(!service.lent.worlds[0].contains(child));
    Ok(())
}

#[test]
fn entity_move_refused_in_a_running_pair() -> Outcome {
    let mut service = Service::new()?;
    let entity = spawn(&mut service.lent.worlds[0], 1, 1, None)?;
    let args = from(
        0,
        &format!(r#""entities":["{}"],"mode":"move""#, text(entity)),
    );
    for side in [0, 1] {
        service.lent.worlds[side].set_pair_running(true);
        assert_eq!(service.refusal(&args)?, "world.pair_running");
        service.lent.worlds[side].set_pair_running(false);
    }
    // The same track twice, no entity chosen, a type that is no link, a world not lent.
    for (args, code) in [
        (
            r#"{"entities":["0v1"],"from_track":0,"to_track":0,"mode":"move"}"#.to_owned(),
            "command.invalid_arguments",
        ),
        (from(0, r#""mode":"move""#), "command.invalid_arguments"),
        (
            from(
                0,
                &format!(
                    r#""entities":["{}"],"mode":"move","follow":["game.health"]"#,
                    text(entity)
                ),
            ),
            "ecs.not_relation",
        ),
    ] {
        assert_eq!(service.refusal(&args)?, code, "{args}");
    }
    assert_eq!(service.call(&args)?.count, 1);
    Ok(())
}

#[test]
fn entity_move_into_a_full_world_takes_nothing_away() -> Outcome {
    let mut service = Service::new()?;
    let mut rules = test_rules();
    rules.entity_max = ENTITIES;
    let mut small = World::new(&declared().freeze()?, &rules)?;
    for _ in 2..ENTITIES {
        small.create_now(&mut ReflectedValues(&[]))?;
    }
    let first = spawn(&mut small, 1, 1, None)?;
    spawn(&mut small, 2, 2, None)?;
    // One index freed: the table is at its end, its free list holds one place.
    small.destroy_now(first)?;
    service.lent.worlds[1] = small;
    let from_world = &mut service.lent.worlds[0];
    let (third, fourth) = (
        spawn(from_world, 3, 3, None)?,
        spawn(from_world, 4, 4, None)?,
    );
    let both = from(
        0,
        &format!(
            r#""entities":["{}","{}"],"mode":"move""#,
            text(third),
            text(fourth)
        ),
    );
    assert_eq!(service.refusal(&both)?, "ecs.full");
    let one = from(
        0,
        &format!(r#""entities":["{}"],"mode":"move""#, text(third)),
    );
    assert_eq!(service.call(&one)?.count, 1);
    Ok(())
}
