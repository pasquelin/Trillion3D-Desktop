//! Every Apple system (amendment 1): the class of the calling thread read back, and the
//! energy state, through the safe functions of `objc2-foundation` (`NSThread`,
//! `NSProcessInfo`). macOS measured; iOS, iPadOS, tvOS, visionOS, watchOS designed.

use objc2_foundation::{NSProcessInfo, NSQualityOfService, NSThread};

use crate::class::{ReadBack, ThreadClass};
use crate::energy::{EnergyState, ThermalLevel};

/// The class of the calling thread, read by the system (its quality of service).
pub(crate) fn current_class() -> ReadBack {
    match NSThread::currentThread().qualityOfService() {
        NSQualityOfService::UserInteractive => ReadBack::Exact(ThreadClass::Critical),
        NSQualityOfService::UserInitiated => ReadBack::Exact(ThreadClass::Prompt),
        NSQualityOfService::Default => ReadBack::Exact(ThreadClass::Standard),
        NSQualityOfService::Utility => ReadBack::Exact(ThreadClass::Economy),
        NSQualityOfService::Background => ReadBack::Exact(ThreadClass::Idle),
        _ => ReadBack::NotReadable,
    }
}

/// The low power mode and the thermal state of the system.
pub(crate) fn read_energy() -> EnergyState {
    let process = NSProcessInfo::processInfo();
    EnergyState {
        low_power: Some(process.isLowPowerModeEnabled()),
        thermal: Some(ThermalLevel::from_apple_state(process.thermalState().0)),
        absent: Vec::new(),
    }
}
