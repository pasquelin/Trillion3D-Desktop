//! New keys refused, and what was built for the old keys refused after them: a refusal leaves
//! the world as it was, whatever the check that refuses.

use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Arc, Mutex};
use t3dd_base::test_support::Outcome;

use t3dd_base::ErrorCode;
use t3dd_base::sync::MutexThroughPoison;
use t3dd_ecs::change::WorldVersion;
use t3dd_ecs::deferred::{ApplyPoint, SystemId, apply_nodes, trim_nodes};
use t3dd_ecs::query::QueryState;
use t3dd_ecs::test_support::reflected;
use t3dd_ecs::{
    AuthorityCheck, BatchOrigin, ComponentKey, CreationBatch, EcsError, EventDecl, GraphSlot,
    GraphSystems, Query, RekeyRefusal, RekeyReport, ResourceDecl, ResourceSet, StorageBinding,
    StructureKind, SystemSetup, TestWorld, World, codes, system,
};
use t3dd_tasks::{NodeKind, NodeRank, NodeSpec};

use crate::support::{
    Anchor, Bundle, FIRST, FIRST_COSMETIC, FIRST_DENSE_HEAT, FIRST_DERIVED, FIRST_EVENTS_ONLY,
    FIRST_HEAT_TAKEN, FIRST_LONE, FIRST_NEXT, FIRST_RESHAPED, FIRST_RESOURCES,
    FIRST_RESOURCES_EVERY_STEP, FIRST_RESOURCES_PRESENTED, FIRST_RESOURCES_WIDE,
    FIRST_RESOURCES_WIDE_PING, FIRST_RETRACKED, FIRST_SINGLE, FIRST_UNHEATED, FIRST_UNLINKED,
    FIRST_UNRECORDED, FIRST_WIDE, IN_ORDER, Keeper, LISTENER, Mark, Modules, Pong, REVERSED,
    SECOND, SECOND_DARK, SECOND_RESOURCES, SECOND_RESOURCES_SILENT, SECOND_UNGROUPED, Score, Seen,
    Sight, Speed, Spot, edges_followed, log_after, member, next_boundary, peopled, rows_of, sight,
    step_after, type_key, types, world,
};

/// Moves every speed on: a parallel system of the trial.
#[system(module = "first", always)]
fn nudge(mut speeds: Query<'_, &mut Speed>) -> Result<(), EcsError> {
    speeds.for_each(|mut speed| speed.x += 1.0)?;
    Ok(())
}

/// Reads the world alone: an exclusive system of the trial.
#[system(module = "first", exclusive)]
fn survey(world: &mut World) -> Result<(), EcsError> {
    world.status().map(drop)
}

/// What a refused rekey leaves: the world as the tests see it, the freeze of its types, the key
/// of each type by its stable name, and its structure log.
#[derive(PartialEq, Debug)]
struct Whole {
    sight: Sight,
    stamp: u64,
    keys: Vec<(&'static str, ComponentKey)>,
    log: (Vec<Seen>, bool),
}

/// What `world` is, whole, its log read after `since`.
fn whole(world: &World, since: WorldVersion) -> Result<Whole, EcsError> {
    let types = world.types();
    Ok(Whole {
        sight: sight(world)?,
        stamp: types.stamp(),
        keys: types.keys().map(|key| (types.name_of(key), key)).collect(),
        log: log_after(world, since)?,
    })
}

/// The code of the refusal of `node` bound to `binding`, if it is refused.
fn bind_refusal(node: NodeSpec, binding: &mut StorageBinding) -> Option<ErrorCode> {
    let bound = match node.kind {
        NodeKind::Parallel(mut task) => task.bind(binding),
        NodeKind::Exclusive(mut task) => task.bind(binding),
        NodeKind::Milestone => Ok(()),
    };
    bound.err().map(|refused| refused.code)
}

/// The refusal of a rekey for the type `ty`, for `reason`.
fn refused(ty: &'static str, reason: RekeyRefusal) -> EcsError {
    EcsError::RekeyRefused {
        ty: Some(ty),
        reason,
    }
}

#[test]
fn rekey_refused_leaves_world_unchanged() -> Outcome {
    let (mut world, made) = peopled(512)?;
    let since = next_boundary(&mut world)?;
    let one = *made.first().ok_or("an entity")?;
    world.insert_now(one, Anchor(77))?;
    // An observer that keeps the key of the anchor, and the reader of the pongs held by hand:
    // neither is told of new keys a refusal does not give.
    let records = Arc::new(Mutex::new(Vec::new()));
    let anchor = Arc::new(Mutex::new(Some(type_key::<Anchor>(&world)?)));
    world.add_structure_observer(Box::new(Keeper {
        records: Arc::clone(&records),
        anchor: Arc::clone(&anchor),
    }));
    let reader = world.event_reader::<Pong>(LISTENER).ok_or("the reader")?;
    let before = whole(&world, since)?;
    // Each check refuses at its own place: a shape, a declaration, a keyed type held and gone,
    // a link held and gone, a resource held and gone, an event held and gone, a type held and gone
    // whose name another type takes (the gone one is named, never as another shape of the other).
    let refusals = [
        (
            Modules {
                components: &[&FIRST_WIDE, &SECOND],
                resources: IN_ORDER.resources,
            },
            refused("first.speed", RekeyRefusal::LayoutChanged),
        ),
        (
            Modules {
                components: &[&SECOND, &FIRST_UNRECORDED],
                resources: REVERSED.resources,
            },
            refused("first.anchor", RekeyRefusal::DeclarationChanged),
        ),
        (
            Modules {
                components: &[&FIRST_UNHEATED, &SECOND],
                resources: IN_ORDER.resources,
            },
            refused("first.heat", RekeyRefusal::TypeGone),
        ),
        (
            Modules {
                components: &[&FIRST_UNLINKED, &SECOND],
                resources: IN_ORDER.resources,
            },
            refused("first.leads", RekeyRefusal::TypeGone),
        ),
        (
            Modules {
                components: IN_ORDER.components,
                resources: &[&FIRST_EVENTS_ONLY, &SECOND_RESOURCES],
            },
            refused("first.score", RekeyRefusal::TypeGone),
        ),
        (
            Modules {
                components: &[&FIRST_HEAT_TAKEN, &SECOND],
                resources: IN_ORDER.resources,
            },
            refused("first.heat", RekeyRefusal::TypeGone),
        ),
        (
            Modules {
                components: REVERSED.components,
                resources: &[&SECOND_RESOURCES_SILENT, &FIRST_RESOURCES],
            },
            refused("second.pong", RekeyRefusal::TypeGone),
        ),
    ];
    for (modules, refusal) in refusals {
        assert_eq!(world.rekey(&types(&modules)?).err(), Some(refusal));
        assert_eq!(whole(&world, since)?, before, "{refusal}");
    }
    // A dense type gone while an archetype holds it.
    let without_second = Modules {
        components: &[&FIRST],
        resources: IN_ORDER.resources,
    };
    let gone = world.rekey(&types(&without_second)?).err();
    assert!(
        matches!(
            gone,
            Some(EcsError::RekeyRefused {
                ty: Some(ty),
                reason: RekeyRefusal::TypeGone,
            }) if ty.starts_with("second.")
        ),
        "{gone:?}"
    );
    assert_eq!(whole(&world, since)?, before);
    // What the view of the world does not read, as it was: the observer told nothing, the
    // anchor replayed at once by an application (one record of its replacement), a birth given
    // its companion, the reader held by hand reading through its identifier.
    let anchor_key = type_key::<Anchor>(&world)?;
    assert_eq!(*anchor.locked(), Some(anchor_key));
    let marks = rows_of::<Mark>(&mut world)?;
    let writer = world.add_writer(SystemId(NodeRank(1)))?;
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.insert(one, Anchor(78));
        deferred.insert(one, Anchor(78));
        deferred.create(&mut Bundle {
            spot: Some(Spot(1)),
            ..Bundle::default()
        });
    })?;
    records.locked().clear();
    world.write_queued_now()?;
    let seen = core::mem::take(&mut *records.locked());
    let replaced = seen
        .iter()
        .filter(|&&seen| seen == (StructureKind::Replace, Some(anchor_key)))
        .count();
    assert_eq!(replaced, 1);
    assert_eq!(rows_of::<Mark>(&mut world)?, marks + 1);
    let pong = world.types().events().key_of::<Pong>().ok_or("pong")?;
    world.add_event(pong, &Pong { value: 5 })?;
    let mut pongs = Vec::new();
    world
        .event_inbox::<Pong>(reader)?
        .for_each(|pong| pongs.push(pong.value));
    assert_eq!(pongs, [5]);
    // Refused so many times, the world still takes new keys, whole.
    let held = whole(&world, since)?;
    world.rekey(&types(&REVERSED)?)?;
    assert_eq!(whole(&world, since)?.sight, held.sight);
    Ok(())
}

/// A type renamed to the name of one the same reload takes away keeps its values, when the world
/// holds none of the type gone: each type is matched with itself first, then by its name.
#[test]
fn a_type_renamed_to_the_name_of_one_gone_is_taken() -> Outcome {
    let mut world = world()?;
    let held = world.create_now(&mut Bundle {
        speed: Some(Speed { x: 3.0 }),
        ..Bundle::default()
    })?;
    let heat_taken = Modules {
        components: &[&FIRST_HEAT_TAKEN, &SECOND],
        resources: IN_ORDER.resources,
    };
    let report = world.rekey(&types(&heat_taken)?)?;
    assert_eq!((report.types_added, report.types_forgotten), (0, 1));
    assert_eq!(
        world.types().name_of(type_key::<Speed>(&world)?),
        "first.heat"
    );
    assert_eq!(reflected::<Speed>(&world, held)?, Speed { x: 3.0 });
    Ok(())
}

/// A value whose former name is the name of the score.
#[derive(Clone, Copy, Debug, Default, t3dd_reflect::Reflect)]
#[reflect(name = "first.rank", alias("first.score"))]
struct Rank(u32);

/// Two values of one former name.
#[derive(Clone, Copy, Debug, Default, t3dd_reflect::Reflect)]
#[reflect(name = "first.grade", alias("first.level"))]
struct Grade(u32);

/// The second of them.
#[derive(Clone, Copy, Debug, Default, t3dd_reflect::Reflect)]
#[reflect(name = "first.stage", alias("first.level"))]
struct Stage(u32);

/// A former name of a resource or of an event names one type only, as that of a component: the
/// name of another type, or the former name of another, is refused at the freeze.
#[test]
fn a_former_name_of_two_resources_or_events_is_refused() {
    static SCORE: ResourceDecl = ResourceDecl::of::<Score>();
    static RANK: ResourceDecl = ResourceDecl::of::<Rank>();
    static GRADE: ResourceDecl = ResourceDecl::of::<Grade>();
    static STAGE: ResourceDecl = ResourceDecl::of::<Stage>();
    static SCORE_SAID: EventDecl = EventDecl::of::<Score>();
    static RANK_SAID: EventDecl = EventDecl::of::<Rank>();
    static GRADE_SAID: EventDecl = EventDecl::of::<Grade>();
    static STAGE_SAID: EventDecl = EventDecl::of::<Stage>();
    const fn set(
        resources: &'static [&'static ResourceDecl],
        events: &'static [&'static EventDecl],
    ) -> ResourceSet {
        ResourceSet {
            module: "first",
            resources,
            events,
        }
    }
    static SETS: [(ResourceSet, &str); 4] = [
        (set(&[&SCORE, &RANK], &[]), "first.score"),
        (set(&[&GRADE, &STAGE], &[]), "first.level"),
        (set(&[], &[&SCORE_SAID, &RANK_SAID]), "first.score"),
        (set(&[], &[&GRADE_SAID, &STAGE_SAID]), "first.level"),
    ];
    for (set, twice) in &SETS {
        let mut registry = t3dd_ecs::TypeRegistry::new();
        registry.declare_resources(set);
        match registry.freeze().err() {
            Some(EcsError::DuplicateType { name, .. }) => assert_eq!(name, *twice),
            other => panic!("{twice}: {other:?}"),
        }
    }
}

#[test]
fn rekey_refused_while_shares_live() -> Outcome {
    let mut world = world()?;
    let reversed = types(&REVERSED)?;
    let since = next_boundary(&mut world)?;
    let before = whole(&world, since)?;
    // A binding open, then a share it gave that outlives it.
    let mut binding = world.storage_binding()?;
    assert_eq!(world.rekey(&reversed).err(), Some(EcsError::BindingOpen));
    let share = binding.share();
    drop(binding);
    assert_eq!(
        world.rekey(&reversed).err(),
        Some(EcsError::RekeyRefused {
            ty: None,
            reason: RekeyRefusal::SharesAlive { shares: 1 },
        })
    );
    assert_eq!(whole(&world, since)?, before);
    // The share let go: taken.
    drop(share);
    world.rekey(&reversed)?;
    assert_eq!(world.types().stamp(), reversed.stamp());
    Ok(())
}

#[test]
fn rekey_refused_in_a_step_or_while_changes_wait() -> Outcome {
    let mut world = world()?;
    let held = world.create_now(&mut member(0))?;
    let reversed = types(&REVERSED)?;
    let since = next_boundary(&mut world)?;
    // A deferred change that waits for its application.
    let writer = world.add_writer(SystemId(NodeRank(1)))?;
    world.begin_writes(writer, 1)?;
    world.write_deferred(writer, 0, 0, &mut |deferred| {
        deferred.insert(held, Anchor(3));
    })?;
    let before = whole(&world, since)?;
    assert_eq!(
        world.rekey(&reversed).err(),
        Some(EcsError::RekeyRefused {
            ty: None,
            reason: RekeyRefusal::DeferredPending,
        })
    );
    assert_eq!(whole(&world, since)?, before);
    world.write_queued_now()?;
    // A step open.
    world.open_step(step_after(&world), crate::track::next(&world))?;
    let in_step = whole(&world, since)?;
    assert_eq!(world.rekey(&reversed).err(), Some(EcsError::StepOpen));
    assert_eq!(whole(&world, since)?, in_step);
    world.abandon_step();
    world.rekey(&reversed)?;
    // A command a system sent, applied, waiting for the next step to run.
    let sender = world.add_writer(SystemId(NodeRank(2)))?;
    world.begin_writes(sender, 1)?;
    world.write_deferred(sender, 0, 0, &mut |deferred| {
        deferred.send::<reload::WaitCommand>(WaitArgs { count: 1 });
    })?;
    world.write_queued_now()?;
    let waiting = whole(&world, since)?;
    assert_eq!(
        world.rekey(&types(&IN_ORDER)?).err(),
        Some(EcsError::RekeyRefused {
            ty: None,
            reason: RekeyRefusal::DeferredPending,
        })
    );
    assert_eq!(whole(&world, since)?, waiting);
    Ok(())
}

/// What the command of the trial takes.
#[t3dd_command::command_args]
#[reflect(name = "reload.wait_args", default)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct WaitArgs {
    /// A count, read by no one.
    #[reflect(range(0..=9))]
    pub count: u32,
}

/// The command of the trial: one a system sends, which waits for the next step.
#[t3dd_command::command_set(module = "reload")]
pub mod reload {
    use t3dd_command::{CommandError, NoResult, ObserveCtx, Plan, PlayCtx};

    use super::WaitArgs;

    /// Do nothing, at the next step.
    #[command(name = "reload.wait", play = input, rate = 30 per second, alloc_free,
              example(args = r#"{"count": 1}"#))]
    pub fn wait(_args: WaitArgs, _ctx: &mut PlayCtx<'_>) -> Result<NoResult, CommandError> {
        Ok(NoResult::default())
    }

    /// What `reload.wait` would change: nothing.
    #[plan]
    pub fn wait_plan(_args: &WaitArgs, _ctx: &ObserveCtx<'_>) -> Result<Plan, CommandError> {
        Ok(Plan::default())
    }
}

#[test]
fn rekey_layout_change_refused() -> Outcome {
    let (mut world, _) = peopled(64)?;
    let since = next_boundary(&mut world)?;
    let before = whole(&world, since)?;
    // A component, an event, then a resource, of the same stable name and another shape: their
    // rows and their values cannot keep their places; the migration of the scene carries them.
    // The component also of the same Rust type, its shape alone changed, then its version
    // alone: what a reload of the code of its library gives.
    for (modules, ty) in [
        (
            Modules {
                components: &[&FIRST_RESHAPED, &SECOND],
                resources: IN_ORDER.resources,
            },
            "first.speed",
        ),
        (
            Modules {
                components: &[&FIRST_NEXT, &SECOND],
                resources: IN_ORDER.resources,
            },
            "first.speed",
        ),
        (
            Modules {
                components: &[&FIRST_WIDE, &SECOND],
                resources: IN_ORDER.resources,
            },
            "first.speed",
        ),
        (
            Modules {
                components: IN_ORDER.components,
                resources: &[&FIRST_RESOURCES_WIDE_PING, &SECOND_RESOURCES],
            },
            "first.ping",
        ),
        (
            Modules {
                components: IN_ORDER.components,
                resources: &[&FIRST_RESOURCES_WIDE, &SECOND_RESOURCES],
            },
            "first.score",
        ),
    ] {
        assert_eq!(
            world.rekey(&types(&modules)?).err(),
            Some(refused(ty, RekeyRefusal::LayoutChanged))
        );
        assert_eq!(whole(&world, since)?, before);
    }
    Ok(())
}

#[test]
fn rekey_declaration_change_refused() -> Outcome {
    let (mut world, _) = peopled(64)?;
    let since = next_boundary(&mut world)?;
    let before = whole(&world, since)?;
    // The record of the replacements, the companion, the switch off at birth, a resource that
    // changes at each step, an event of presentation, the storage, the marks, the role, the
    // class, the group key, the link: each declared otherwise is refused, with its type.
    for (modules, ty) in [
        (
            Modules {
                components: &[&FIRST_DENSE_HEAT, &SECOND],
                resources: IN_ORDER.resources,
            },
            "first.heat",
        ),
        (
            Modules {
                components: &[&FIRST_RETRACKED, &SECOND],
                resources: IN_ORDER.resources,
            },
            "first.mark",
        ),
        (
            Modules {
                components: &[&FIRST_DERIVED, &SECOND],
                resources: IN_ORDER.resources,
            },
            "first.mark",
        ),
        (
            Modules {
                components: &[&FIRST_COSMETIC, &SECOND],
                resources: IN_ORDER.resources,
            },
            "first.mark",
        ),
        (
            Modules {
                components: &[&FIRST, &SECOND_UNGROUPED],
                resources: IN_ORDER.resources,
            },
            "second.band",
        ),
        (
            Modules {
                components: &[&FIRST_SINGLE, &SECOND],
                resources: IN_ORDER.resources,
            },
            "first.leads",
        ),
        (
            Modules {
                components: &[&FIRST_UNRECORDED, &SECOND],
                resources: IN_ORDER.resources,
            },
            "first.anchor",
        ),
        (
            Modules {
                components: &[&FIRST_LONE, &SECOND],
                resources: IN_ORDER.resources,
            },
            "first.spot",
        ),
        (
            Modules {
                components: &[&FIRST, &SECOND_DARK],
                resources: IN_ORDER.resources,
            },
            "second.lamp",
        ),
        (
            Modules {
                components: IN_ORDER.components,
                resources: &[&FIRST_RESOURCES_EVERY_STEP, &SECOND_RESOURCES],
            },
            "first.score",
        ),
        (
            Modules {
                components: IN_ORDER.components,
                resources: &[&FIRST_RESOURCES_PRESENTED, &SECOND_RESOURCES],
            },
            "first.ping",
        ),
    ] {
        assert_eq!(
            world.rekey(&types(&modules)?).err(),
            Some(refused(ty, RekeyRefusal::DeclarationChanged))
        );
        assert_eq!(whole(&world, since)?, before);
    }
    Ok(())
}

#[test]
fn old_types_refused_after_rekey() -> Outcome {
    let mut world = world()?;
    world.create_now(&mut member(0))?;
    let old = world.types().clone();
    let speed = type_key::<Speed>(&world)?;
    // What a host built for the types before: systems and their graph, a query, a batch.
    let nudge = NUDGE.build_for(&SystemSetup::new(world.id(), &old, NodeRank(1)))?;
    let survey = SURVEY.build_for(&SystemSetup::new(world.id(), &old, NodeRank(2)))?;
    let mut systems = GraphSystems::new(world.id(), &old);
    systems.add(NodeRank(1), &NUDGE, &nudge)?;
    // A graph of the nodes of a point of application alone, and one of the nodes of the trim
    // alone: no system in them refuses for them.
    let apply = apply_nodes(
        world.id(),
        &old,
        ApplyPoint::AfterSimulate,
        world.authority_check(),
    );
    let trim = trim_nodes(world.id(), &old);
    assert!(!apply.stores.is_empty() && !trim.stores.is_empty());
    let mut query = QueryState::<&Speed>::new(&old)?;
    let mut batch = CreationBatch::new(&old);
    let section = batch.section(&[speed])?;
    batch
        .column(section, speed)?
        .push_reflected(&Speed { x: 2.0 })?;
    batch.group(&[(section, 0, 1)])?;
    world.rekey(&types(&REVERSED)?)?;
    // Each refused where it meets the world: the preparation, the query, the binding of each
    // node, the batch.
    assert_eq!(
        world.prepare_systems(GraphSlot(0), &systems).err(),
        Some(EcsError::TypesChanged)
    );
    assert_eq!(
        world.query(&mut query, WorldVersion(0)).err(),
        Some(EcsError::TypesChanged)
    );
    let mut binding = world.storage_binding()?;
    let built = [nudge, survey].map(t3dd_ecs::BuiltSystem::into_node_spec);
    // Every node that takes a share: the node of entities and log takes none, its plan refuses.
    let deferred = core::iter::once(apply.plan)
        .chain(apply.stores)
        .chain(trim.stores);
    for node in built.into_iter().chain(deferred) {
        let name = node.name;
        assert_eq!(
            bind_refusal(node, &mut binding),
            Some(codes::TYPES_CHANGED),
            "{name}"
        );
    }
    // A refused node took no share.
    assert_eq!(world.status()?.storage_shares, 0);
    drop(binding);
    assert_eq!(
        world
            .apply_creation_batch(&mut batch, BatchOrigin::World)
            .err(),
        Some(EcsError::WrongType)
    );
    // Built again from the types of the world: prepared, bound, run.
    let new = world.types().clone();
    let nudge = NUDGE.build_for(&SystemSetup::new(world.id(), &new, NodeRank(1)))?;
    let mut systems = GraphSystems::new(world.id(), &new);
    systems.add(NodeRank(1), &NUDGE, &nudge)?;
    world.prepare_systems(GraphSlot(0), &systems)?;
    let mut binding = world.storage_binding()?;
    let NodeKind::Parallel(mut task) = nudge.into_node_spec().kind else {
        return Err("a parallel node".into());
    };
    task.bind(&mut binding)
        .map_err(|refused| format!("not bound: {}", refused.code))?;
    drop(binding);
    let mut query = QueryState::<&Speed>::new(&new)?;
    let mut rows = 0;
    world
        .query(&mut query, WorldVersion(0))?
        .for_each(|_| rows += 1)?;
    assert_eq!(rows, 1);
    world.run_system_alone(&NUDGE)?;
    Ok(())
}

#[test]
fn a_split_batch_is_refused_after_rekey() -> Outcome {
    // A batch of the world cut into groups of one row per step, as a loading is.
    let mut rules = crate::page_rules::page_rules();
    rules.world_batch_rows_per_step = 1;
    let mut world = World::new(&types(&IN_ORDER)?, &rules)?;
    let speed = type_key::<Speed>(&world)?;
    let mut batch = CreationBatch::new(world.types());
    let section = batch.section(&[speed])?;
    for x in [1.0, 2.0] {
        batch.column(section, speed)?.push_reflected(&Speed { x })?;
    }
    batch.group(&[(section, 0, 1)])?;
    batch.group(&[(section, 1, 1)])?;
    // Its rows reference each other: a handle is reserved for each at its first application.
    let leads = type_key::<crate::support::Leads>(&world)?;
    batch.link(leads, (section, 0), (section, 1), &crate::support::Leads)?;
    let first = world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
    assert_eq!((first.groups_applied, first.groups_left), (1, 1));
    assert_eq!(world.status()?.reserved, 1);
    // The types take new keys between two steps of the loading: the rest of the batch is
    // refused, what it created stays.
    world.rekey(&types(&REVERSED)?)?;
    assert_eq!(
        world
            .apply_creation_batch(&mut batch, BatchOrigin::World)
            .err(),
        Some(EcsError::TypesChanged)
    );
    assert_eq!(world.status()?.entities, 1);
    assert_eq!(speeds(&mut world)?, [1.0]);
    // Cancelled, as any batch given up: its reserved handles given back, and called again after
    // other new keys, an empty progress.
    assert_eq!(world.cancel_creation_batch(&mut batch)?, 1);
    assert_eq!(world.status()?.reserved, 0);
    world.rekey(&types(&IN_ORDER)?)?;
    let after = world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
    assert_eq!((after.groups_applied, after.rows_applied), (0, 0));
    Ok(())
}

/// The speeds of the rows of `world`, read at the key of their type.
fn speeds(world: &mut World) -> Result<Vec<f32>, EcsError> {
    let mut state = QueryState::<&Speed>::new(world.types())?;
    let mut found = Vec::new();
    world
        .query(&mut state, WorldVersion(0))?
        .for_each(|speed| found.push(speed.x))?;
    Ok(found)
}

#[test]
fn a_done_batch_gives_an_empty_progress_after_rekey() -> Outcome {
    let mut world = world()?;
    let speed = type_key::<Speed>(&world)?;
    let mut batch = CreationBatch::new(world.types());
    let section = batch.section(&[speed])?;
    batch
        .column(section, speed)?
        .push_reflected(&Speed { x: 3.0 })?;
    batch.group(&[(section, 0, 1)])?;
    let done = world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
    assert_eq!(done.groups_left, 0);
    // Nothing left to apply: called again after new keys, nothing to refuse.
    world.rekey(&types(&REVERSED)?)?;
    let again = world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
    assert_eq!((again.groups_applied, again.rows_applied), (0, 0));
    assert_eq!(speeds(&mut world)?, [3.0]);
    Ok(())
}

#[test]
fn a_rekey_to_the_same_freeze_changes_nothing() -> Outcome {
    let (mut world, _) = peopled(64)?;
    let types = world.types().clone();
    // A graph prepared for the types of the world.
    let nudge = NUDGE.build_for(&SystemSetup::new(world.id(), &types, NodeRank(1)))?;
    let mut systems = GraphSystems::new(world.id(), &types);
    systems.add(NodeRank(1), &NUDGE, &nudge)?;
    world.prepare_systems(GraphSlot(0), &systems)?;
    let since = next_boundary(&mut world)?;
    let before = whole(&world, since)?;
    // The same freeze: an empty report, the world as it was, the graph still bound.
    assert_eq!(world.rekey(&types)?, RekeyReport::default());
    assert_eq!(whole(&world, since)?, before);
    let mut binding = world.storage_binding()?;
    assert_eq!(bind_refusal(nudge.into_node_spec(), &mut binding), None);
    Ok(())
}

/// A test world of the types in order, its chunks of a page of the machine.
fn test_world() -> Result<TestWorld, EcsError> {
    TestWorld::new(
        IN_ORDER.components,
        IN_ORDER.resources,
        &crate::page_rules::page_rules(),
    )
}

#[test]
fn a_test_world_runs_its_systems_after_rekey() -> Outcome {
    let mut world = test_world()?;
    let one = world.create_now(&mut member(0))?;
    let speed_of = |world: &World| reflected::<Speed>(world, one);
    // New keys given to the world itself, before any system ran: the first run builds its
    // system for them.
    World::rekey(&mut world, &types(&REVERSED)?)?;
    world.run(&NUDGE)?;
    let mut speed = speed_of(&world)?;
    // New keys refused, then taken, through the test world: the system kept, built again,
    // runs on as before after each.
    let wide = Modules {
        components: &[&FIRST_WIDE, &SECOND],
        resources: IN_ORDER.resources,
    };
    assert_eq!(
        world.rekey(&types(&wide)?).err(),
        Some(refused("first.speed", RekeyRefusal::LayoutChanged))
    );
    world.run(&NUDGE)?;
    speed.x += 1.0;
    assert_eq!(speed_of(&world)?, speed);
    world.rekey(&types(&IN_ORDER)?)?;
    world.run(&NUDGE)?;
    speed.x += 1.0;
    assert_eq!(speed_of(&world)?, speed);
    Ok(())
}

/// New keys, or a mode of authority, refused while a system kept cannot be built for the types the
/// world already has: the refusal is said, not the failure of the building it would hide behind.
#[test]
fn a_test_world_says_the_refusal_before_the_system_it_cannot_build() -> Outcome {
    let mut world = test_world()?;
    world.run(&NUDGE)?;
    // New keys without the type of the system: taken by the world, the system not built.
    let without_first = Modules {
        components: &[&SECOND],
        resources: &[],
    };
    assert_eq!(
        world.rekey(&types(&without_first)?).err(),
        Some(EcsError::UnknownType)
    );
    let share = world.storage_binding()?.share();
    assert_eq!(
        world.rekey(&types(&IN_ORDER)?).err(),
        Some(EcsError::RekeyRefused {
            ty: None,
            reason: RekeyRefusal::SharesAlive { shares: 1 },
        })
    );
    drop(share);
    let binding = world.storage_binding()?;
    assert_eq!(
        world.set_authority_check(AuthorityCheck::Remote).err(),
        Some(EcsError::AuthorityWhileBound)
    );
    drop(binding);
    // Nothing refused: the failure of the building is what is said.
    assert_eq!(
        world.set_authority_check(AuthorityCheck::Remote).err(),
        Some(EcsError::UnknownType)
    );
    // The types of the system back, it runs again.
    world.rekey(&types(&IN_ORDER)?)?;
    world.run(&NUDGE)?;
    Ok(())
}

/// The runs of `watch`: what a test reads to know whether the system ran again as at its first
/// run, or was left alone for nothing changed.
static WATCHED: AtomicU32 = AtomicU32::new(0);

/// Reads the speeds, only when one changed: a system of the trial a test world keeps.
#[system(module = "first")]
fn watch(_speeds: Query<'_, &Speed>) {
    WATCHED.fetch_add(1, Ordering::Relaxed);
}

#[test]
fn a_test_world_keeps_its_systems_for_the_same_freeze_or_a_step() -> Outcome {
    let mut world = test_world()?;
    world.create_now(&mut member(0))?;
    // Run once, then again with nothing changed: the second run reads nothing.
    world.run(&WATCH)?;
    let first = WATCHED.load(Ordering::Relaxed);
    assert!(first > 0);
    world.run(&WATCH)?;
    assert_eq!(WATCHED.load(Ordering::Relaxed), first);
    // The freeze the world has: an empty report, and the system kept does not run again as at
    // its first run.
    let same = world.types().clone();
    assert_eq!(world.rekey(&same)?, RekeyReport::default());
    world.run(&WATCH)?;
    assert_eq!(WATCHED.load(Ordering::Relaxed), first);
    // A step open: refused before the system is let go.
    let step = step_after(&world);
    let time = crate::track::next(&world);
    world.open_step(step, time)?;
    assert_eq!(
        world.rekey(&types(&REVERSED)?).err(),
        Some(EcsError::StepOpen)
    );
    world.abandon_step();
    world.run(&WATCH)?;
    assert_eq!(WATCHED.load(Ordering::Relaxed), first);
    Ok(())
}

#[test]
fn refused_rekeys_keep_the_edges_of_the_archetypes() -> Outcome {
    // A refusal at each place it may come from: a shape, a declaration, an archetype that holds
    // a type gone. The moves of the second member then go through the same edges as without.
    let refusing = [
        Modules {
            components: &[&FIRST_WIDE, &SECOND],
            resources: IN_ORDER.resources,
        },
        Modules {
            components: &[&FIRST_UNRECORDED, &SECOND],
            resources: IN_ORDER.resources,
        },
        Modules {
            components: &[&FIRST],
            resources: IN_ORDER.resources,
        },
    ];
    let refused = edges_followed(|world| {
        for modules in &refusing {
            if world.rekey(&types(modules)?).is_ok() {
                return Err("a rekey accepted that should be refused".into());
            }
        }
        Ok(())
    })?;
    assert_eq!(refused, edges_followed(|_| Ok(()))?);
    Ok(())
}

#[test]
fn a_batch_cancelled_before_its_first_application_stays_done() -> Outcome {
    let mut world = world()?;
    let speed = type_key::<Speed>(&world)?;
    let leads = type_key::<crate::support::Leads>(&world)?;
    // A batch whose rows reference each other, cancelled before any application.
    let mut batch = CreationBatch::new(world.types());
    let section = batch.section(&[speed])?;
    for x in [1.0, 2.0] {
        batch.column(section, speed)?.push_reflected(&Speed { x })?;
    }
    batch.group(&[(section, 0, 2)])?;
    batch.link(leads, (section, 0), (section, 1), &crate::support::Leads)?;
    assert_eq!(world.cancel_creation_batch(&mut batch)?, 0);
    // Called again, without new keys then with: an empty progress, no handle reserved.
    for rekeyed in [false, true] {
        if rekeyed {
            world.rekey(&types(&REVERSED)?)?;
        }
        let progress = world.apply_creation_batch(&mut batch, BatchOrigin::World)?;
        assert_eq!((progress.groups_applied, progress.rows_applied), (0, 0));
        assert_eq!(world.status()?.reserved, 0);
        assert_eq!(world.status()?.entities, 0);
    }
    Ok(())
}
