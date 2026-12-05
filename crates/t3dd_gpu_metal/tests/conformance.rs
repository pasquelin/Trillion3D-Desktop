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
use std::time::Instant;

use t3dd_gpu::conformance::{
    CaseComparison, CaseOutcome, ConformanceCase, play, play_against_reference,
};
use t3dd_gpu::{AdapterChoice, BackendOptions, DeviceOptions, GpuDevice, GpuError, GpuSystem};

/// How long a case waits for the card.
const PATIENCE: Duration = Duration::from_secs(5);
/// How long service points run before a case is played again.
const SETTLE: Duration = Duration::from_millis(50);

/// A device of Metal on the adapter `auto` chooses; `None`, said "skipped", on a machine without
/// an adapter at the floor: the case is then skipped, never failed (`docs/design/gpu.md`
/// amendment 22 line 2 (b)).
fn metal_device() -> Option<Result<GpuDevice, GpuError>> {
    let opened = (t3dd_gpu_metal::REALIZATION.make)(&BackendOptions::default())
        .and_then(|backend| GpuSystem::new(backend, None))
        .and_then(|system| {
            system
                .choose(AdapterChoice::Auto, false, None)
                .map(|adapter| (system, adapter))
        });
    match opened {
        Ok((mut system, adapter)) => Some(system.open(adapter, &DeviceOptions::default())),
        Err(GpuError::NoUsableAdapter { .. }) => {
            eprintln!("skipped: no adapter of this machine meets the floor");
            None
        }
        Err(error) => Some(Err(error)),
    }
}

/// The refusal a case failed with, if any.
const fn refusal(outcome: CaseOutcome) -> Option<GpuError> {
    match outcome {
        CaseOutcome::Failed(failure) => failure.refusal,
        CaseOutcome::Played { .. } | CaseOutcome::SkippedAndCounted { .. } => None,
    }
}

/// Whether `outcome` of `case` is a refusal by name, never a wrong result: a path the boundary
/// does not carry yet (a fill, a copy between textures or into a part of one, the kept forms,
/// the surface of the second part of the lot); or, for the two cases that name an object of its
/// own allocation in the image of its creation, before the service point that makes it resident,
/// the refusal of that object, until the suite waits for the residency itself (`docs/design/
/// gpu.md` amendment 20 line 10 (b), lot `gpu-metal-accords`).
fn refused_by_name(case: ConformanceCase, outcome: CaseOutcome) -> bool {
    match refusal(outcome) {
        Some(GpuError::PathBlocked { .. }) => true,
        Some(GpuError::NotResidentYet) => matches!(
            case,
            ConformanceCase::TextureClear | ConformanceCase::UploadSlices
        ),
        _ => false,
    }
}

/// `comparison` played again on `device` while the pools of the background run short, each
/// time after service points for [`SETTLE`]: the pools a case before held come back once the card
/// let them go, and a refusal counted makes the reservoir grow at the next service point, within
/// its bound. Never past [`PATIENCE`].
fn played_with_pools(device: &GpuDevice, mut comparison: CaseComparison) -> CaseComparison {
    let deadline = Instant::now() + PATIENCE;
    while matches!(
        refusal(comparison.played),
        Some(GpuError::PoolExhausted { .. })
    ) && Instant::now() < deadline
    {
        let settled = Instant::now();
        while settled.elapsed() < SETTLE {
            let _ = device.serve_objects();
            std::thread::yield_now();
        }
        comparison.played = play(device, comparison.case, PATIENCE);
    }
    comparison
}

#[test]
fn no_case_gives_a_wrong_result() {
    let Some(device) = metal_device() else {
        return;
    };
    let Ok(device) = device else {
        panic!("a device of Metal opens: {device:?}");
    };
    let compared = play_against_reference(&device, PATIENCE);
    let Ok(compared) = compared else {
        panic!("the reference opens: {compared:?}");
    };
    let mut wrong = Vec::new();
    for comparison in compared {
        let comparison = played_with_pools(&device, comparison);
        let name = comparison.case.name();
        let agrees = comparison.agrees();
        eprintln!("{name}: agrees {agrees}: {:?}", comparison.played);
        if !agrees && !refused_by_name(comparison.case, comparison.played) {
            wrong.push((name, comparison.played));
        }
    }
    assert!(wrong.is_empty(), "cases with a wrong result: {wrong:#?}");
}
