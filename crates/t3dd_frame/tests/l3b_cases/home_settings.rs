//! What the programs that watch the service of the main track (the cases of l3b and the idle
//! service) share, written once and taken by its path: the settings service of the main track at
//! home, the wait for the calibrated wake and a measure of the costs of the propagation.

use t3dd_ecs::spatial::PropagationCosts;
use t3dd_settings::commands::SettingsService;

use crate::l2_common::{Rig, wait_for};

/// A measure of the costs of the propagation as the facade gives it, before the conductor
/// completes it with its frame workers and the wake.
pub const FACADE_MEASURE: PropagationCosts = PropagationCosts {
    dirty_trees_ns: 1.0,
    levels_ns: 1.0,
    workers: 0,
    wake_ns: 0.0,
};

/// Waits until the scheduler of `rig` has calibrated its wake.
pub fn wait_calibrated(rig: &Rig) {
    wait_for("the calibrated wake", || {
        rig.scheduler.wake_cost().is_some()
    });
}

/// The settings service of the main track of `rig`, at home: the test fails here when it is
/// out.
pub fn home_settings(rig: &mut Rig) -> &mut SettingsService {
    match rig
        .conductor
        .main_service_load()
        .and_then(|load| load.settings.as_deref_mut())
    {
        Some(service) => service,
        None => panic!("the settings service is home"),
    }
}
