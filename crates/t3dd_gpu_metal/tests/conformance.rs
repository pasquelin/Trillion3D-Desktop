//! The conformance suite of the layer played on Metal against the reference backend
//! (`docs/design/gpu.md` §3.23, lot `metal-L1`): every case gives the bytes of the reference, or
//! is refused by its name, never wrong.
#![cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]

use core::time::Duration;

use t3dd_gpu::conformance::{CaseOutcome, play_against_reference};
use t3dd_gpu::{
    AdapterChoice, BackendOptions, DeviceOptions, GpuDevice, GpuError, GpuSystem, SkipReason,
};

/// How long a case waits for the card.
const PATIENCE: Duration = Duration::from_secs(5);

/// A device of Metal on the adapter `auto` chooses.
fn metal_device() -> Result<GpuDevice, GpuError> {
    let backend = (t3dd_gpu_metal::REALIZATION.make)(&BackendOptions::default())?;
    let mut system = GpuSystem::new(backend, None)?;
    let adapter = system.choose(AdapterChoice::Auto, false, None)?;
    system.open(adapter, &DeviceOptions::default())
}

/// Whether `outcome` is a refusal by name, never a wrong result: a path the boundary does not
/// carry yet (a fill, a copy between textures or into a part of one, the kept forms, the surface
/// of the second part of the lot), or an allocation of its own named before the service point
/// that makes it resident, which the suite does not wait for yet.
fn refused_by_name(outcome: CaseOutcome) -> bool {
    match outcome {
        CaseOutcome::SkippedAndCounted {
            reason: SkipReason::PathBlocked | SkipReason::NotResidentYet,
        } => true,
        CaseOutcome::Failed(failure) => matches!(
            failure.refusal,
            Some(
                GpuError::PathBlocked { .. }
                    | GpuError::NotResidentYet
                    | GpuError::PoolExhausted { .. }
            )
        ),
        CaseOutcome::Played { .. } | CaseOutcome::SkippedAndCounted { .. } => false,
    }
}

#[test]
fn no_case_gives_a_wrong_result() {
    let device = metal_device();
    let Ok(device) = device else {
        panic!("a device of Metal opens: {device:?}");
    };
    let compared = play_against_reference(&device, PATIENCE);
    let Ok(compared) = compared else {
        panic!("the reference opens: {compared:?}");
    };
    let mut wrong = Vec::new();
    for comparison in &compared {
        let name = comparison.case.name();
        let agrees = comparison.agrees();
        eprintln!("{name}: agrees {agrees}: {:?}", comparison.played);
        if !agrees && !refused_by_name(comparison.played) {
            wrong.push((name, comparison.played));
        }
    }
    assert!(wrong.is_empty(), "cases with a wrong result: {wrong:#?}");
}
