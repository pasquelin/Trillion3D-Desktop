//! Every Apple system (`005-ordonnanceur-de-taches/amendements/001-les-dependances-propres-a-macos-et-le-mode-d-economie.md`): the class of the calling thread read back, and the
//! energy state, through the safe functions of `objc2-foundation` (`NSThread`,
//! `NSProcessInfo`). macOS measured; iOS, iPadOS, tvOS, visionOS, watchOS designed.

use objc2::rc::autoreleasepool;
use objc2_foundation::{NSProcessInfo, NSQualityOfService, NSThread};

use crate::class::{ReadBack, ThreadClass};
use crate::energy::{EnergyState, ThermalLevel};

/// The class of the calling thread, read by the system (its quality of service). In a pool of
/// its own: what the system hands back is released at once, on a thread that has no pool.
pub(crate) fn current_class() -> ReadBack {
    autoreleasepool(|_| match NSThread::currentThread().qualityOfService() {
        NSQualityOfService::UserInteractive => ReadBack::Exact(ThreadClass::Critical),
        NSQualityOfService::UserInitiated => ReadBack::Exact(ThreadClass::Prompt),
        NSQualityOfService::Default => ReadBack::Exact(ThreadClass::Standard),
        NSQualityOfService::Utility => ReadBack::Exact(ThreadClass::Economy),
        NSQualityOfService::Background => ReadBack::Exact(ThreadClass::Idle),
        _ => ReadBack::NotReadable,
    })
}

/// The low power mode and the thermal state of the system, in a pool of its own (read again
/// every rereading of the topology).
pub(crate) fn read_energy() -> EnergyState {
    autoreleasepool(|_| {
        let process = NSProcessInfo::processInfo();
        EnergyState {
            low_power: Some(process.isLowPowerModeEnabled()),
            thermal: Some(ThermalLevel::from_apple_state(process.thermalState().0)),
            absent: Vec::new(),
        }
    })
}
