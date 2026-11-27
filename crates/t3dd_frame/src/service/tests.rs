//! The service lot of the main track on the test's thread, where the allocations are counted
//! (`docs/design/frame.md` §6: a service with no module to install allocates nothing).

use std::sync::Arc;

use t3dd_base::{HostKind, HostProfile, Rate, SessionSeed, TickIndex, TrackId};
use t3dd_command::{
    CallSource, Capabilities, CommandSettingsValues, HostFacts, Registry, RegistryBuilder,
    ShippedOutput,
};
use t3dd_settings::SettingsBuilder;
use t3dd_settings::commands::SettingsService;
use t3dd_tasks::{RunInput, RunOutcome, VersionBase};

use super::{FrameReloadSettings, ServiceTemplate};
use crate::clock::{RateAnchor, SimStep};
use crate::conductor::{LotKind, MainServiceLoad, TrackLot};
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
pub(crate) fn commands() -> Outcome<Registry> {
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

#[test]
fn service_at_rest_allocates_nothing() -> Outcome {
    let (scheduler, mut me, port, keep) = scheduler()?;
    let commands = Arc::new(commands()?);
    let bound = ServiceTemplate::main(
        Arc::clone(&commands),
        scheduler.clock(),
        &FrameReloadSettings::default(),
    )
    .bound(&scheduler)?;
    let slot = scheduler.reserve_graph_slot()?;
    if scheduler.install_graph(slot, bound).is_err() {
        return Err("the graph of service was not installed".into());
    }
    let rate = Rate::whole(120);
    let mut lot = TrackLot::new(
        TrackId::from_raw(0),
        world(0)?,
        RateAnchor::at_birth(rate),
        SimStep::of_rate(rate),
        8,
    );
    let mut load = MainServiceLoad::new(2);
    load.settings = Some(Box::new(settings()?));
    lot.service.main = Some(Box::new(load));
    let mut input: Box<dyn RunInput> = Box::new(lot);
    let mut base = VersionBase(0);
    for round in 0..4 {
        lot_in(&mut *input)?.prepare(LotKind::Service, true);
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
        if round >= 2 {
            assert_eq!(counted.count_total, 0, "a lot of service at rest");
        }
    }
    let lot = lot_in(&mut *input)?;
    let Some(load) = lot.service.main.as_deref() else {
        return Err("the main state came back".into());
    };
    // Nothing waited: no version, nothing on the route, no deadline.
    assert!(load.route.is_empty());
    assert_eq!(load.due.0, None);
    assert_eq!(lot.plan.first, TickIndex(0));
    scheduler.release_graph_slot(slot)?;
    Ok(())
}
