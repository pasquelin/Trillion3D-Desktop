//! The service lot of the main track on the test's thread, where the allocations are counted
//! (`docs/design/frame.md` §6: a service with no module to install allocates nothing).

use core::num::NonZeroUsize;
use std::sync::Arc;

use t3dd_base::{NameKey, NanoDuration, Nanos, Rate, TickIndex, TrackId};
use t3dd_command::CallSource;
use t3dd_ecs::World;
use t3dd_settings::commands::{SETTING_MODULE, SettingsService, UserSettings};
use t3dd_settings::{Address, Lookup, SettingValue, SettingsPublisher, TrackDelta, UserProfileId};
use t3dd_tasks::RunInput;

use super::{MainSettings, ServiceTemplate};
use crate::clock::{RateAnchor, SimStep};
use crate::conductor::{
    ConductorDrive, FrameConductor, FrameSettings, LotKind, MainServiceLoad, NoServices,
    ParkWaiter, TrackLot,
};
use crate::settings::{FramePipelineSettings, FrameReloadSettings};
use crate::step::FRAME_MODULE;
use crate::step::tests::commands::{
    SAVES_SOURCE, project_write, test_commands, test_settings_service,
};
use crate::step::tests::facts::{registry_of, session_write};
use crate::step::tests::{AroundLot, Outcome, counted_rounds, lot_in, nothing, scheduler, world};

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
    counted_service_of(load, rounds, world, settings, (before, after))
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

/// `counted_service`, the lots carrying the main service state `load`.
fn counted_service_of(
    mut load: MainServiceLoad,
    rounds: u32,
    world: World,
    settings: SettingsService,
    (before, after): (&mut AroundLot<'_>, &mut AroundLot<'_>),
) -> Outcome<Box<dyn RunInput>> {
    let mut test = scheduler()?;
    let commands = Arc::new(test_commands());
    let (Some(global_record), Some(global)) =
        (commands.open_global_record(), commands.open_global())
    else {
        return Err("the global record and the state of node S2 open".into());
    };
    let bound = ServiceTemplate::main(Arc::clone(&commands), test.0.clock()).bound(&test.0)?;
    let rate = Rate::whole(120);
    let mut lot = TrackLot::new(
        TrackId::from_raw(0),
        world,
        crate::step::TrackBoundary::new(crate::conductor::FrameSettings::default().track_clock()),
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
        (load.swaps, load.swaps_failed, load.swaps_overran),
        (0, 0, 0)
    );
    assert_eq!(lot.plan.first, TickIndex(0));
    Ok(())
}

/// The size of the test: the versions the return of the buffers is counted over.
const VERSIONS: u32 = 1_000;

#[test]
fn applied_settings_go_back_without_allocation() -> Outcome {
    // A settings service of `frame.reload.*`, the world of the main track born in it.
    let mut registry = registry_of(&[(FRAME_MODULE.0, FrameReloadSettings::DECL)]);
    let track = TrackId::from_raw(0);
    let mut world = world(0)?;
    world.install_settings(registry.track_born(track, Some(NameKey::new("main")?), None))?;
    let service = test_settings_service(registry);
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
        let entry = session_write(
            "frame.reload.max_pause_steps",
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
    let mut pause = 0;
    let _ = lot
        .world
        .with_settings(FrameReloadSettings::DECL, &mut |copy, _| {
            if let SettingValue::Unsigned(steps) =
                copy.read(FrameReloadSettings::MAX_PAUSE_STEPS.field)
            {
                pause = steps;
            }
        });
    // The last version applied: written at the last round, 999 % 2 + 1.
    assert_eq!(pause, u64::from((VERSIONS - 1) % 2 + 1));
    Ok(())
}

#[test]
fn user_settings_given_back_in_p1() -> Outcome {
    // A settings service of the settings of a user profile, a profile born in it.
    let mut registry = registry_of(&[(SETTING_MODULE.0, UserSettings::DECL)]);
    let profile = UserProfileId(NameKey::new("player")?);
    let _copies = registry.user_born(profile, None);
    let service = test_settings_service(registry);
    let setting = "setting.user.follow_platform";
    let address = format!("{setting}@user:{profile}");
    // Before each lot: a write of the profile waits, the value of the round before turned.
    let mut before = |lot: &mut TrackLot, round: u32| -> Outcome {
        let service = lot
            .service
            .main
            .as_deref_mut()
            .and_then(|load| load.settings.as_deref_mut())
            .ok_or("the settings service")?;
        let entry = session_write(&address, SettingValue::Bool(round.is_multiple_of(2)));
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

#[test]
fn the_waits_of_a_ring_reload_take_the_room_reserved() -> Outcome {
    // A settings service of `frame.pipeline.*`, the world of the main track born in it.
    let mut registry = registry_of(&[(FRAME_MODULE.0, FramePipelineSettings::DECL)]);
    let track = TrackId::from_raw(0);
    let mut world = world(0)?;
    world.install_settings(registry.track_born(track, Some(NameKey::new("main")?), None))?;
    let service = test_settings_service(registry);
    // Before the lot: a value that waits for the reload of the ring of the track, and the room
    // the conductor reserved in the list node S2 tells the waits in.
    let room = core::cell::Cell::new(0);
    let mut before = |lot: &mut TrackLot, _: u32| -> Outcome {
        let load = lot.service.main.as_deref_mut().ok_or("the main state")?;
        room.set(load.clock_waits.capacity());
        let service = load.settings.as_deref_mut().ok_or("the settings service")?;
        let entry = project_write(
            service.registry().decl_index(),
            "frame.pipeline.max_pending_ticks",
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
        (&mut before, &mut after),
    )?;
    Ok(())
}
