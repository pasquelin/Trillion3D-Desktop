//! The one setting of the workers of the test programs of the crate. Its own module, so that
//! only the programs that set their workers include it.

use t3dd_tasks::{Count, SchedulerConfig};

/// The settings of a test: `frame` workers of frame and `service` of service, the probe off
/// (its own tests turn it on).
pub fn workers(frame: u32, service: u32) -> SchedulerConfig {
    let mut config = SchedulerConfig::default();
    config.throttle.probe = false;
    config.frame_workers = Count::Set(frame);
    config.service_workers = Count::Set(service);
    config
}
