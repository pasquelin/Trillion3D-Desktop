//! The service lot of the main track on the test's thread, where the allocations are counted
//! (`docs/specs/P1-coeur-du-moteur/002-boucle-d-image/001-frame-sommaire-et-validation.md` §6: a service with no module to install allocates nothing).

use core::num::NonZeroUsize;
use std::sync::Arc;
use t3dd_base::test_support::Outcome;
use t3dd_base::test_support::allocations_of;

use t3dd_alloc::{FrameBuffer, TrimScope};
use t3dd_base::{NanoDuration, Nanos, Rate, TickIndex, TrackId};
use t3dd_command::CallSource;
use t3dd_ecs::{TypeRegistry, World};
use t3dd_settings::commands::{SETTING_MODULE, SettingsService, UserSettings};
use t3dd_settings::test_support::user_profile;
use t3dd_settings::{Address, Lookup, SettingSetDecl, SettingValue, SettingsPublisher, TrackDelta};
use t3dd_tasks::RunInput;

use super::{MainSettings, ServiceTemplate};
use crate::clock::{RateAnchor, SimClock, SimStep};
use crate::conductor::{
    ConductorDrive, FrameConductor, FrameSettings, LotKind, LotTrim, MainServiceLoad, NoServices,
    ParkWaiter, ServiceBundle, ServiceDemand, TrackLot,
};
use crate::publish::{GoneLanes, Reserved, TransformRecord};
use crate::ring::FrameSlot;
use crate::settings::{FramePipelineSettings, FrameReloadSettings};
use crate::step::tests::commands::{
    SAVES_SOURCE, project_write, test_commands, test_settings_service,
};
use crate::step::tests::facts::{named_session_write, registry_of};
use crate::step::tests::settings::{born, world_value};
use crate::step::tests::trim::{TRIM_TYPES, Weight, lanes_account, leave_room, still_given_back};
use crate::step::tests::{AroundLot, counted_rounds, lot_in, nothing, scheduler, world};
use crate::step::{FRAME_MODULE, StepTarget};

/// The list of the worlds lent to node S2 goes from one pass to the next with its room: nothing is
/// allocated for it, a pass with worlds after the other.
#[test]
fn the_room_of_the_worlds_lent_is_kept() -> Outcome {
    let mut lent = [world(1)?, world(1)?];
    let mut room = super::nodes::emptied(Vec::with_capacity(lent.len()));
    let allocations = allocations_of!(|| {
        for _ in 0..3 {
            let mut worlds: Vec<(TrackId, &mut World)> = core::mem::take(&mut room);
            worlds.extend(lent.iter_mut().map(|world| (TrackId::MAIN, world)));
            room = super::nodes::emptied(worlds);
        }
    });
    assert_eq!(allocations, 0, "the list loses its room");
    assert!(room.is_empty() && room.capacity() >= lent.len());
    Ok(())
}

/// A settings service of no set.
fn settings() -> SettingsService {
    test_settings_service(registry_of(&[]))
}

/// Plays `rounds` lots of service of the main track whose world is `world` and whose settings
/// service is `settings`, and asserts that the lots after the first two allocate nothing;
/// `before` runs before each lot, `after` after it, both off the count. The lots carry what a
/// host gives (`MainSettings`): the global commands node S2 passes over, their record, and the
/// source the due saves start by at node S1.
fn counted_service(
    rounds: u32,
    world: World,
    settings: SettingsService,
    before: &mut AroundLot<'_>,
    after: &mut AroundLot<'_>,
) -> Outcome<Box<dyn RunInput>> {
    let load = MainServiceLoad::new(2, 1);
    counted_service_of(
        load,
        rounds,
        world,
        settings,
        StoreNodes::Without,
        (before, after),
    )
}

/// The main service state a conductor of the default settings makes, with the room the
/// conductor reserves in it; the conductor closed.
fn conductor_load() -> Outcome<MainServiceLoad> {
    let (scheduler, attached, _, _) = scheduler()?;
    let waiter = Box::new(ParkWaiter::new(
        scheduler.clock(),
        NanoDuration(0),
        NonZeroUsize::MIN,
    ));
    let mut conductor = FrameConductor::new(
        &FrameSettings::default(),
        waiter,
        attached,
        &scheduler,
        ConductorDrive::Owned,
    )?;
    let load = conductor
        .main_service_load()
        .map(|load| core::mem::replace(load, MainServiceLoad::new(0, 0)))
        .ok_or("the main service state of the conductor")?;
    conductor.close(&scheduler, &mut NoServices)?;
    Ok(load)
}

/// The nodes of the trim of the stores in the graph of the lots of a test.
#[derive(Clone, Copy, PartialEq, Eq)]
enum StoreNodes {
    /// The graph is not compiled for the world: it has none.
    Without,
    /// Compiled for the world, absent from the lots.
    Absent,
    /// Compiled for the world and present, as the conductor makes them for a lot that trims.
    Present,
}

/// `counted_service`, the lots carrying the main service state `load`; the graph compiled with
/// `nodes`.
fn counted_service_of(
    mut load: MainServiceLoad,
    rounds: u32,
    mut world: World,
    settings: SettingsService,
    nodes: StoreNodes,
    (before, after): (&mut AroundLot<'_>, &mut AroundLot<'_>),
) -> Outcome<Box<dyn RunInput>> {
    let mut test = scheduler()?;
    let commands = Arc::new(test_commands(None));
    let (Some(global_record), Some(global)) =
        (commands.open_global_record(), commands.open_global())
    else {
        return Err("the global record and the state of node S2 open".into());
    };
    let mut template = ServiceTemplate::main(Arc::clone(&commands));
    if nodes != StoreNodes::Without {
        template = template.for_world(&StepTarget::of(&world));
    }
    let bound = template.bound(&test.0, &mut world)?;
    if nodes == StoreNodes::Present {
        bound
            .trim
            .as_ref()
            .ok_or("the nodes of the trim of the stores")?
            .set_present();
    }
    let rate = Rate::whole(120);
    let mut lot = TrackLot::new(
        TrackId::MAIN,
        world,
        crate::step::TrackBoundary::new(crate::conductor::FrameSettings::default().track_clock),
        RateAnchor::at_birth(rate),
        SimStep::of_rate(rate),
        8,
    );
    MainSettings {
        service: Box::new(settings),
        global_record,
        global,
        saves: CallSource::interface(SAVES_SOURCE),
        fanout: None,
    }
    .place(&mut load);
    lot.service.main = Some(Box::new(load));
    let mut armed = |lot: &mut TrackLot, round: u32| -> Outcome {
        lot.prepare(LotKind::Service, true);
        before(lot, round)
    };
    counted_rounds(
        &mut test,
        bound.graph,
        Box::new(lot),
        rounds,
        &mut armed,
        after,
    )
}

#[test]
fn service_at_rest_allocates_nothing() -> Outcome {
    let mut input = counted_service(4, world(0)?, settings(), &mut nothing, &mut nothing)?;
    let lot = lot_in(&mut *input)?;
    let Some(load) = lot.service.main.as_deref() else {
        return Err("the main state came back".into());
    };
    // Nothing waited: no version, nothing on the route, no deadline, no swap.
    assert!(load.route.is_empty());
    assert_eq!(load.due.0, None);
    assert_eq!(
        (
            load.counts.swaps,
            load.counts.swaps_failed,
            load.counts.swaps_overran
        ),
        (0, 0, 0)
    );
    assert_eq!(lot.plan.first, TickIndex(0));
    Ok(())
}

/// The size of the test: the versions the return of the buffers is counted over.
const VERSIONS: u32 = 1_000;

#[test]
fn applied_settings_go_back_without_allocation() -> Outcome {
    let (world, service) = main_world_of(FrameReloadSettings::DECL)?;
    // Before each lot: a write waits; the buffer of the version before, applied by a step,
    // waits in the list of returns.
    let applied: core::cell::RefCell<Option<TrackDelta>> = core::cell::RefCell::new(None);
    let mut before = |lot: &mut TrackLot, round: u32| -> Outcome {
        let service = lot
            .service
            .main
            .as_deref_mut()
            .and_then(|load| load.settings.as_deref_mut())
            .ok_or("the settings service")?;
        let entry = named_session_write(
            FrameReloadSettings::MAX_PAUSE_STEPS_NAME,
            SettingValue::Unsigned(u64::from(round % 2 + 1)),
        );
        if service.push(entry).is_err() {
            return Err("the service took the write".into());
        }
        if let Some(delta) = applied.borrow_mut().take()
            && lot.returns.push(delta).is_err()
        {
            return Err("the list of returns took the buffer".into());
        }
        Ok(())
    };
    // After each lot: the buffer of the version on the route is applied, as its step would. No
    // fan-out: a version deposited calls none.
    let mut after = |lot: &mut TrackLot, _: u32| -> Outcome {
        assert!(lot.returns.is_empty(), "S1 gave the buffer back");
        let load = lot.service.main.as_deref_mut().ok_or("the main state")?;
        assert!(load.fanout.is_none());
        let mut routed = load.route.drain();
        let entry = routed.next().ok_or("a buffer on the route")?;
        assert!(routed.next().is_none());
        drop(routed);
        let mut delta = entry.delta;
        lot.world.apply_delta(&mut delta);
        *applied.borrow_mut() = Some(delta);
        Ok(())
    };
    let mut input = counted_service(VERSIONS, world, service, &mut before, &mut after)?;
    let lot = lot_in(&mut *input)?;
    // The last version applied: written at the last round, 999 % 2 + 1.
    assert_eq!(
        world_value(&lot.world, FrameReloadSettings::MAX_PAUSE_STEPS),
        Some(SettingValue::Unsigned(u64::from((VERSIONS - 1) % 2 + 1)))
    );
    Ok(())
}

#[test]
fn user_settings_given_back_in_p1() -> Outcome {
    // A settings service of the settings of a user profile, a profile born in it.
    let mut registry = registry_of(&[(SETTING_MODULE.0, UserSettings::DECL)]);
    let profile = user_profile("player");
    let _copies = registry.user_born(profile, None);
    let service = test_settings_service(registry);
    let setting = UserSettings::FOLLOW_PLATFORM_NAME;
    let address = format!("{setting}@user:{profile}");
    // Before each lot: a write of the profile waits, the value of the round before turned.
    let mut before = |lot: &mut TrackLot, round: u32| -> Outcome {
        let service = lot
            .service
            .main
            .as_deref_mut()
            .and_then(|load| load.settings.as_deref_mut())
            .ok_or("the settings service")?;
        let entry = named_session_write(&address, SettingValue::Bool(round.is_multiple_of(2)));
        if service.push(entry).is_err() {
            return Err("the service took the write".into());
        }
        Ok(())
    };
    // After each lot: no owner holds copies per profile, so node S2 gave the buffer of the
    // profile back to the service at once, and none is on the route; given back, it serves the
    // next version without an allocation.
    let mut after = |lot: &mut TrackLot, _: u32| -> Outcome {
        let load = lot.service.main.as_deref().ok_or("the main state")?;
        assert!(load.route.is_empty(), "a buffer of a profile on the route");
        Ok(())
    };
    let mut input = counted_service(VERSIONS, world(0)?, service, &mut before, &mut after)?;
    let lot = lot_in(&mut *input)?;
    let service = lot
        .service
        .main
        .as_deref()
        .and_then(|load| load.settings.as_deref())
        .ok_or("the settings service")?;
    let registry = service.registry();
    let Lookup::Found { key, .. } = registry.decl_index().lookup(setting) else {
        return Err("the setting of the profile".into());
    };
    // The last value written runs for the profile: written at the last round.
    assert_eq!(
        registry.effective(key, Address::User(profile)),
        Some(&SettingValue::Bool((VERSIONS - 1).is_multiple_of(2)))
    );
    Ok(())
}

/// The deadline node S6 writes after one lot of service whose main state carries the due of the
/// modules `modules_due`, as node S3 poses it, and whose settings service has a file of a player
/// to write when `save_due`.
fn service_due_after(modules_due: Option<Nanos>, save_due: bool) -> Outcome<Option<Nanos>> {
    let mut before = |lot: &mut TrackLot, _: u32| -> Outcome {
        let load = lot.service.main.as_deref_mut().ok_or("the main state")?;
        load.modules_due = modules_due;
        if save_due {
            // The file of the player changed: its save is due after the delay of the saves.
            let service = load.settings.as_deref_mut().ok_or("the settings service")?;
            service.mark_user_changed(None);
        }
        Ok(())
    };
    let mut input = counted_service(1, world(0)?, settings(), &mut before, &mut nothing)?;
    let lot = lot_in(&mut *input)?;
    let load = lot.service.main.as_deref().ok_or("the main state")?;
    Ok(load.due.0)
}

/// Node S6 writes the deadline of the lot at the nearer of the deadline of the settings service
/// and the due of the modules node S3 posed: either alone, or the nearer of both.
#[test]
fn the_service_due_is_the_nearer_of_settings_and_modules() -> Outcome {
    assert_eq!(service_due_after(None, false)?, None);
    // The due of the modules alone.
    let modules = Nanos(1_000);
    assert_eq!(service_due_after(Some(modules), false)?, Some(modules));
    // The deadline of the settings alone: the file of the player, written later than the lot.
    let settings = service_due_after(None, true)?.ok_or("a file of the player to write")?;
    assert!(settings > Nanos(0), "{settings:?}");
    // The origin of the clock comes before any deadline of the settings; its last instant after.
    let nearest = Nanos(0);
    assert_eq!(service_due_after(Some(nearest), true)?, Some(nearest));
    let last = Nanos(u64::MAX);
    let nearer = service_due_after(Some(last), true)?.ok_or("the deadline of the lot")?;
    assert!(nearer < last, "the deadline of the settings is the nearer");
    Ok(())
}

/// A settings service of the frame's set `decl`, and the world of the main track born in it.
fn main_world_of(decl: &'static SettingSetDecl) -> Outcome<(World, SettingsService)> {
    let mut registry = registry_of(&[(FRAME_MODULE.0, decl)]);
    let mut world = world(0)?;
    world.install_settings(
        born(&mut registry, TrackId::MAIN, "main"),
        registry.decl_index(),
    )?;
    Ok((world, test_settings_service(registry)))
}

#[test]
fn the_waits_of_a_ring_reload_take_the_room_reserved() -> Outcome {
    let (world, service) = main_world_of(FramePipelineSettings::DECL)?;
    // Before the lot: a value that waits for the reload of the ring of the track, and the room
    // the conductor reserved in the list node S2 tells the waits in.
    let room = core::cell::Cell::new(0);
    let mut before = |lot: &mut TrackLot, _: u32| -> Outcome {
        let load = lot.service.main.as_deref_mut().ok_or("the main state")?;
        room.set(load.clock_waits.capacity());
        let service = load.settings.as_deref_mut().ok_or("the settings service")?;
        let entry = project_write(
            service.registry().decl_index(),
            FramePipelineSettings::MAX_PENDING_TICKS_NAME,
            SettingValue::Unsigned(5),
            1,
        );
        if service.push(entry).is_err() {
            return Err("the service took the write".into());
        }
        Ok(())
    };
    // After it: node S2 told the wait of the track, within the room reserved.
    let mut after = |lot: &mut TrackLot, _: u32| -> Outcome {
        let load = lot.service.main.as_deref().ok_or("the main state")?;
        assert_eq!(load.clock_waits.len(), 1, "the wait of the track told");
        assert_eq!(load.clock_waits.capacity(), room.get());
        Ok(())
    };
    counted_service_of(
        conductor_load()?,
        1,
        world,
        service,
        StoreNodes::Without,
        (&mut before, &mut after),
    )?;
    Ok(())
}

/// The entities made then destroyed in a world of the trim tests: chunks emptied well past the
/// spare ones.
const EMPTIED: u64 = 50_000;

/// A world of the types of the trim tests whose store keeps emptied chunks.
fn emptied_world() -> Outcome<World> {
    let mut types = TypeRegistry::new();
    types.declare(&TRIM_TYPES);
    let mut world = World::new(&types.freeze()?, &crate::step::tests::facts::test_rules())?;
    leave_room(&mut world, EMPTIED, |value| Weight { value });
    Ok(world)
}

/// A lot of service without the trim, in a graph compiled for the world with the nodes of the
/// trim of its stores, allocates nothing and walks no store, even with the request of the world
/// raised: the nodes of the stores are absent but in a lot that trims, the scheduler ends them
/// on the spot.
#[test]
fn a_lot_without_trim_allocates_nothing_and_walks_nothing() -> Outcome {
    let world = emptied_world()?;
    let mut raised = |lot: &mut TrackLot, _: u32| -> Outcome {
        lot.world.set_trim_requested(true);
        Ok(())
    };
    let mut input = counted_service_of(
        MainServiceLoad::new(2, 1),
        4,
        world,
        settings(),
        StoreNodes::Absent,
        (&mut raised, &mut nothing),
    )?;
    let lot = lot_in(&mut *input)?;
    assert_eq!(lot.world.take_trimmed_by_nodes(), 0, "no store walked");
    assert!(
        still_given_back(&mut lot.world, TrimScope::Pools) > 0,
        "the store kept its emptied chunks"
    );
    Ok(())
}

/// Node S5 of a lot that trims the world frees none of its memory: the lot carries the task that
/// does, for a worker of the background; the next lot, with nothing left to give, carries none.
#[test]
fn a_whole_trim_leaves_the_memory_of_the_world_to_a_task() -> Outcome {
    let mut before = |lot: &mut TrackLot, _: u32| -> Outcome {
        lot.world.set_trim_requested(true);
        lot.service.bundle = Some(ServiceBundle::new(TrackId::MAIN, ServiceDemand::TRIM));
        Ok(())
    };
    let tasks = core::cell::RefCell::new(Vec::new());
    let mut after = |lot: &mut TrackLot, _: u32| -> Outcome {
        tasks.borrow_mut().push(lot.service.gone.take());
        Ok(())
    };
    let world = emptied_world()?;
    let held = world.status()?.resident_bytes;
    let mut input = counted_service_of(
        MainServiceLoad::new(2, 1),
        2,
        world,
        settings(),
        StoreNodes::Absent,
        (&mut before, &mut after),
    )?;
    let lot = lot_in(&mut *input)?;
    let given = i64::try_from(held - lot.world.status()?.resident_bytes)?;
    assert!(given > 0);
    let mut tasks = tasks.into_inner().into_iter();
    let first = tasks.next().flatten().ok_or("the task of the first lot")?;
    let freed = allocation_counter::measure(|| drop(first)).bytes_current;
    // The task holds the chunks and the lists of the entities, the bulk of it; the log of these
    // rows, kept above half of its block, is cut in place.
    assert!(freed < -given / 3, "{freed} freed by the task of {given}");
    assert!(tasks.all(|task| task.is_none()), "nothing left to give");
    Ok(())
}

/// A trim asked with a scope gives back what the scope covers and nothing else, and its answer
/// names each owner: the pools leave the free slots, the buffers leave the chunks of the stores.
/// Without the node of the modules the answer is not done.
#[test]
fn a_trim_asked_answers_by_its_scope() -> Outcome {
    for scope in [TrimScope::Pools, TrimScope::Buffers, TrimScope::All] {
        let mut before = |lot: &mut TrackLot, _: u32| -> Outcome {
            lot.world.set_trim_requested(true);
            let mut bundle = ServiceBundle::new(TrackId::MAIN, ServiceDemand::TRIM);
            bundle.trim = Some(Box::new(LotTrim::new(scope)));
            lot.service.bundle = Some(bundle);
            lot.service.trim_slots.push(swollen_slot()?.0);
            Ok(())
        };
        let mut after = |lot: &mut TrackLot, _: u32| -> Outcome {
            let trim = lot
                .service
                .bundle
                .take()
                .and_then(|bundle| bundle.trim)
                .ok_or("the trim came back")?;
            let given = |owner: &str| {
                trim.report()
                    .given_back()
                    .iter()
                    .find(|(name, _)| *name == owner)
                    .map_or(0, |(_, bytes)| *bytes)
            };
            assert_eq!(given("ecs.stores") > 0, scope.covers_pools(), "{scope:?}");
            assert_eq!(
                given("frame.slots") > 0,
                scope.covers_buffers(),
                "{scope:?}"
            );
            assert!(!trim.served() && !trim.finished(), "no node of the modules");
            let mut slot = lot.service.trim_slots.pop().ok_or("the slot came back")?;
            let kept = if scope.covers_buffers() { NEED } else { PEAK };
            // All the room it still held, given back now.
            let held = slot.release_capacity_keeping(0) / size_of::<TransformRecord>();
            assert_eq!(held, kept, "{scope:?}");
            Ok(())
        };
        let mut input = counted_service_of(
            MainServiceLoad::new(2, 1),
            1,
            emptied_world()?,
            settings(),
            StoreNodes::Present,
            (&mut before, &mut after),
        )?;
        assert_eq!(
            still_given_back(&mut lot_in(&mut *input)?.world, TrimScope::Pools) == 0,
            scope.covers_pools(),
            "the emptied chunks after {scope:?}"
        );
    }
    Ok(())
}

/// Fixed (structure): the values of the block a node after S5 gives up in the test of
/// `ServiceLoad::free_apart`, and of the buffer node S5 gave up before it.
const APART_ROOM: usize = 4_096;

/// What a node after S5 gives up (the trim of the modules) joins the task node S5 made: the lot
/// frees nothing, neither of it nor of that task, and the task frees both. An empty room changes
/// nothing. Fault seen failing: the task of node S5 was replaced, and its buffer freed in the
/// lot.
#[test]
fn what_a_node_after_the_trim_gives_up_joins_the_task() -> Outcome {
    let mut load = crate::conductor::ServiceLoad::default();
    load.free_apart(t3dd_ecs::RoomToFree::default());
    assert!(load.gone.is_none(), "nothing to free");
    let mut lanes = GoneLanes::default();
    lanes.add(&mut vec![FrameBuffer::<u64>::new(
        lanes_account(),
        APART_ROOM,
    )]);
    load.gone = lanes.into_task();
    let mut room = t3dd_ecs::RoomToFree::default();
    room.add(Box::new(Vec::<u64>::with_capacity(APART_ROOM)));
    let handed = allocation_counter::measure(|| load.free_apart(room));
    let frees = i64::try_from(handed.count_total)? - handed.count_current;
    assert_eq!(frees, 0, "{handed:?}");
    let task = load.gone.take().ok_or("the task")?;
    let both = i64::try_from(2 * APART_ROOM * size_of::<u64>())?;
    let freed = allocation_counter::measure(|| drop(task)).bytes_current;
    assert!(freed <= -both, "{freed} bytes freed of {both}");
    Ok(())
}

/// What a lot of one step of `records` records leaves in the first lane of `slot`, through the
/// case `case`, as the closing node of a step does: the case emptied and filled, exchanged
/// against the lane, then the step closed in the index of the slot.
fn publish_into(slot: &mut FrameSlot, case: &mut FrameBuffer<TransformRecord>, records: usize) {
    slot.restart(TickIndex(0));
    case.recycle();
    for _ in 0..records {
        case.push(TransformRecord::default());
    }
    slot.publication_mut().transforms_mut().exchange(case);
    assert!(
        slot.close_tick(SimClock::default()).is_ok(),
        "the step closed"
    );
}

/// The room of the first lane of `slot`, read by exchanging it against an empty case.
fn first_lane_room(slot: &mut FrameSlot) -> Outcome<usize> {
    let mut case = FrameBuffer::new(lanes_account(), 0);
    slot.publication_mut().transforms_mut().exchange(&mut case);
    Ok(case.capacity())
}

/// The records a lot of the trim tests publishes, and the room of the peak before it.
const NEED: usize = 64;
const PEAK: usize = 8_192;

/// A free slot whose first lane held `NEED` records at its last lot, with the room of a peak of
/// `PEAK`, and the case of the step that filled it.
fn swollen_slot() -> Outcome<(FrameSlot, FrameBuffer<TransformRecord>)> {
    let mut slot = FrameSlot::new(TrackId::MAIN, 8);
    let mut case = FrameBuffer::new(lanes_account(), PEAK);
    publish_into(&mut slot, &mut case, NEED);
    Ok((slot, case))
}

/// Node S5 of a lot that trims gives back the room of the lanes of the free slots the lot
/// carries above their need, by `frame.pipeline.trim_keep_permille` read in the copies of the
/// world: at its default, 1 000, a lot of the same size allocates nothing after the trim; at 0,
/// everything goes back.
#[test]
fn a_trim_keeps_the_last_need() -> Outcome {
    let (world, service) = main_world_of(FramePipelineSettings::DECL)?;
    let cases = core::cell::RefCell::new(Vec::new());
    // Before each lot: the lot trims and carries a swollen free slot; at the first, the share
    // kept is lowered to 0 for the lots after it.
    let mut before = |lot: &mut TrackLot, round: u32| -> Outcome {
        lot.service.bundle = Some(ServiceBundle::new(TrackId::MAIN, ServiceDemand::TRIM));
        let (slot, case) = swollen_slot()?;
        lot.service.trim_slots.push(slot);
        cases.borrow_mut().push(case);
        if round == 0 {
            let load = lot.service.main.as_deref_mut().ok_or("the main state")?;
            let service = load.settings.as_deref_mut().ok_or("the settings service")?;
            let entry = project_write(
                service.registry().decl_index(),
                FramePipelineSettings::TRIM_KEEP_PERMILLE_NAME,
                SettingValue::Unsigned(0),
                1,
            );
            if service.push(entry).is_err() {
                return Err("the service took the write".into());
            }
        }
        Ok(())
    };
    let mut after = |lot: &mut TrackLot, round: u32| -> Outcome {
        let mut slot = lot.service.trim_slots.pop().ok_or("the slot came back")?;
        let mut case = cases.borrow_mut().pop().ok_or("the case of the slot")?;
        if round == 0 {
            // The default: the lane kept its need, never the peak; a lot of the same size goes
            // round without allocating, the case and the lane trading their buffers.
            let counted = allocations_of!(|| {
                for _ in 0..4 {
                    publish_into(&mut slot, &mut case, NEED);
                }
            });
            assert_eq!(counted, 0, "a lot of the same size after the trim");
            slot.release_capacity_keeping(1_000);
            assert_eq!(first_lane_room(&mut slot)?, NEED);
            // The version of the lot applied to the world, as its step would.
            let load = lot.service.main.as_deref_mut().ok_or("the main state")?;
            for entry in load.route.drain() {
                let mut delta = entry.delta;
                lot.world.apply_delta(&mut delta);
            }
        } else {
            // At 0 thousandths, everything went back.
            assert_eq!(first_lane_room(&mut slot)?, 0);
        }
        Ok(())
    };
    counted_service_of(
        conductor_load()?,
        2,
        world,
        service,
        StoreNodes::Without,
        (&mut before, &mut after),
    )?;
    Ok(())
}

/// A second trim before a lot takes the slot again keeps the same need: at the same share it
/// gives nothing; at a lower share, it gives back down to that share of the need; a lot that
/// takes the slot again gives it a need of its own.
#[test]
fn a_second_trim_keeps_the_need_of_the_last_lot() -> Outcome {
    let record = size_of::<TransformRecord>();
    let (mut slot, mut case) = swollen_slot()?;
    assert_eq!(slot.release_capacity_keeping(1_000), (PEAK - NEED) * record);
    assert_eq!(
        slot.release_capacity_keeping(1_000),
        0,
        "nothing more to give"
    );
    assert_eq!(slot.release_capacity_keeping(1_000 / 2), NEED / 2 * record);
    assert_eq!(first_lane_room(&mut slot)?, NEED / 2);
    // A lot of the whole need takes the slot: a trim keeps that need again.
    publish_into(&mut slot, &mut case, NEED);
    slot.release_capacity_keeping(1_000);
    assert_eq!(first_lane_room(&mut slot)?, NEED);
    Ok(())
}

/// A trim asked out of any peak frees none of the buffers it gives up in the lot, which the steps of
/// the track wait for: those of the reserve of the publication, and those of the slots the reserve
/// does not bring, leave with the lot.
#[test]
fn a_trim_asked_leaves_its_buffers_with_the_lot() -> Outcome {
    for marked in [true, false] {
        let (world, service) = main_world_of(FramePipelineSettings::DECL)?;
        let mut before = |lot: &mut TrackLot, _: u32| -> Outcome {
            lot.service.bundle = Some(ServiceBundle::new(TrackId::MAIN, ServiceDemand::TRIM));
            let (slot, _case) = swollen_slot()?;
            lot.service.trim_slots.push(slot);
            if marked {
                lot.reserves.mark_placements(PEAK, lanes_account());
            }
            Ok(())
        };
        let mut after = |lot: &mut TrackLot, _: u32| -> Outcome {
            assert!(
                lot.service.gone.is_some(),
                "freed in the lot, reserve marked: {marked}"
            );
            Ok(())
        };
        counted_service_of(
            conductor_load()?,
            1,
            world,
            service,
            StoreNodes::Without,
            (&mut before, &mut after),
        )?;
    }
    Ok(())
}

/// A slot trimmed again at a lower share, without a lot between, leaves the buffers it gives up
/// whole too, though no need is measured.
#[test]
fn a_second_trim_leaves_its_buffers_whole() -> Outcome {
    let (mut slot, _case) = swollen_slot()?;
    slot.release_capacity_keeping(1_000);
    let mut gone = GoneLanes::default();
    let (given, _, _) = slot.trim_measured(500, Reserved::default(), &mut gone);
    assert!(given > 0 && !gone.is_empty(), "{given} bytes");
    assert_eq!(first_lane_room(&mut slot)?, NEED / 2);
    Ok(())
}

/// A slot freed by a lot that played no step holds the lanes of the lot before, which no lot
/// measured since: a trim gives nothing back, and a lot of the same shape after it allocates
/// nothing.
#[test]
fn a_slot_freed_without_a_step_keeps_its_lanes() -> Outcome {
    let (mut slot, mut case) = swollen_slot()?;
    // A lot of steps takes it and plays none: it is free again, its index empty.
    slot.restart(TickIndex(1));
    assert_eq!(slot.release_capacity_keeping(1_000), 0);
    let counted = allocations_of!(|| {
        for _ in 0..4 {
            publish_into(&mut slot, &mut case, NEED);
        }
    });
    assert_eq!(counted, 0, "a lot of the same shape after the trim");
    Ok(())
}

/// A slot freed by a lot that played no step, trimmed at 0 thousandths, gives everything back:
/// without a need measured, its room stands for its need.
#[test]
fn a_slot_freed_without_a_step_gives_everything_at_zero() -> Outcome {
    let (mut slot, _case) = swollen_slot()?;
    slot.restart(TickIndex(1));
    assert_eq!(
        slot.release_capacity_keeping(0),
        PEAK * size_of::<TransformRecord>()
    );
    assert_eq!(first_lane_room(&mut slot)?, 0);
    Ok(())
}
