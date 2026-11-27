//! The service lot of the main track on the test's thread, where the allocations are counted
//! (`docs/design/frame.md` §6: a service with no module to install allocates nothing).

use std::sync::Arc;

use t3dd_base::{HostKind, HostProfile, NameKey, Rate, SessionSeed, TickIndex, TrackId};
use t3dd_command::{
    CallSource, Capabilities, CommandSettingsValues, HostFacts, Registry, RegistryBuilder,
    ShippedOutput,
};
use t3dd_ecs::World;
use t3dd_settings::commands::SettingsService;
use t3dd_settings::{
    EntryValue, SettingTarget, SettingValue, SettingsBuilder, SettingsEntry, SettingsPublisher,
    Source, TrackDelta, WriteRequest,
};
use t3dd_tasks::{RunInput, RunOutcome, VersionBase};

use super::ServiceTemplate;
use crate::clock::{RateAnchor, SimStep};
use crate::conductor::{LotKind, MainServiceLoad, TrackLot};
use crate::settings::FrameReloadSettings;
use crate::step::FRAME_MODULE;
use crate::step::tests::{Outcome, lot_in, play, scheduler, world};

/// The facts of the host of the tests.
fn host() -> HostFacts {
    HostFacts {
        kind: HostKind::Game,
        profile: HostProfile::Development,
        output: ShippedOutput::Development,
        capabilities: Capabilities::NONE,
        caller_may_wait: true,
        session_seed: SessionSeed(0x5e),
        steps_per_second: 120,
        project_fingerprint: 0x5e7,
    }
}

/// A registry of commands with nothing declared.
fn commands() -> Outcome<Registry> {
    let settings = CommandSettingsValues::with_rules(None, 1 << 30);
    Ok(RegistryBuilder::new(&[], &settings, host()).freeze()?)
}

/// A settings service of no set.
fn settings() -> Outcome<SettingsService> {
    let (registry, _) =
        SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development).freeze()?;
    let compiler = registry.profile_compiler();
    Ok(SettingsService::new(
        registry,
        compiler,
        CallSource::interface(9).id(),
    ))
}

/// What runs around a lot of service of a test, off the count.
type AroundLot<'a> = dyn FnMut(&mut TrackLot, u32) -> Outcome + 'a;

/// Plays `rounds` lots of service of the main track whose world is `world` and whose settings
/// service is `settings`, and asserts that the lots after the first two allocate nothing;
/// `before` runs before each lot, `after` after it, both off the count.
fn counted_service(
    rounds: u32,
    world: World,
    settings: SettingsService,
    before: &mut AroundLot<'_>,
    after: &mut AroundLot<'_>,
) -> Outcome<Box<dyn RunInput>> {
    let (scheduler, mut me, port, keep) = scheduler()?;
    let commands = Arc::new(commands()?);
    let bound =
        ServiceTemplate::main(Arc::clone(&commands), scheduler.clock()).bound(&scheduler)?;
    let slot = scheduler.reserve_graph_slot()?;
    if scheduler.install_graph(slot, bound.graph).is_err() {
        return Err("the graph of service was not installed".into());
    }
    let rate = Rate::whole(120);
    let mut lot = TrackLot::new(
        TrackId::from_raw(0),
        world,
        RateAnchor::at_birth(rate),
        SimStep::of_rate(rate),
        8,
    );
    let mut load = MainServiceLoad::new(2);
    load.settings = Some(Box::new(settings));
    lot.service.main = Some(Box::new(load));
    let mut input: Box<dyn RunInput> = Box::new(lot);
    let mut base = VersionBase(0);
    for round in 0..rounds {
        lot_in(&mut *input)?.prepare(LotKind::Service, true);
        before(lot_in(&mut *input)?, round)?;
        let mut back = None;
        let counted = allocation_counter::measure(|| {
            back = Some(play(&mut me, port, &keep, slot, base, input));
        });
        let back = back.ok_or("the lot came back")??;
        assert!(
            matches!(back.outcome, RunOutcome::Done),
            "{:?}",
            back.outcome
        );
        base = back.report.version_base_end;
        input = back.input;
        after(lot_in(&mut *input)?, round)?;
        if round >= 2 {
            assert_eq!(counted.count_total, 0, "a lot of service, round {round}");
        }
    }
    scheduler.release_graph_slot(slot)?;
    Ok(input)
}

/// Nothing to do around a lot.
fn nothing(_: &mut TrackLot, _: u32) -> Outcome {
    Ok(())
}

#[test]
fn service_at_rest_allocates_nothing() -> Outcome {
    let mut input = counted_service(4, world(0)?, settings()?, &mut nothing, &mut nothing)?;
    let lot = lot_in(&mut *input)?;
    let Some(load) = lot.service.main.as_deref() else {
        return Err("the main state came back".into());
    };
    // Nothing waited: no version, nothing on the route, no deadline, no swap.
    assert!(load.route.is_empty());
    assert_eq!(load.due.0, None);
    assert_eq!((load.swaps, load.swaps_overran), (0, 0));
    assert_eq!(lot.plan.first, TickIndex(0));
    Ok(())
}

/// The size of the test: the versions the return of the buffers is counted over (amendment 7).
const VERSIONS: u32 = 1_000;

#[test]
fn applied_settings_go_back_without_allocation() -> Outcome {
    // A settings service of `frame.reload.*`, the world of the main track born in it.
    let mut builder = SettingsBuilder::new(&[], HostKind::Game, HostProfile::Development);
    builder.add_set(FRAME_MODULE, FrameReloadSettings::DECL)?;
    let (mut registry, _) = builder.freeze()?;
    let track = TrackId::from_raw(0);
    let mut world = world(0)?;
    world.install_settings(registry.track_born(track, Some(NameKey::new("main")?), None))?;
    let compiler = registry.profile_compiler();
    let service = SettingsService::new(registry, compiler, CallSource::interface(9).id());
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
        let entry = SettingsEntry::Write(WriteRequest {
            target: SettingTarget::Name(Box::from("frame.reload.max_pause_steps")),
            value: EntryValue::Value(SettingValue::Unsigned(u64::from(round % 2 + 1))),
            source: Source::Session,
            dry_run: false,
        });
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
    // After each lot: the buffer of the version on the route is applied, as its step would.
    let mut after = |lot: &mut TrackLot, _: u32| -> Outcome {
        assert!(lot.returns.is_empty(), "S1 gave the buffer back");
        let load = lot.service.main.as_deref_mut().ok_or("the main state")?;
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
