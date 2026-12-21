//! The conformance suite of the layer played on Metal against the reference backend
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/015-gpu-temps-gpu-marqueurs-diagnostic-en.md` §3.23, lot `metal-L1`): every case gives the bytes of the reference, or
//! is refused by its name, never wrong.
#![cfg(any(
    target_os = "macos",
    target_os = "ios",
    target_os = "tvos",
    target_os = "visionos"
))]

use core::time::Duration;
use std::time::Instant;

use t3dd_base::test_support::TEST_WAIT_LIMIT;
use t3dd_gpu::conformance::{
    CaseComparison, CaseFailure, CaseOutcome, NO_ADAPTER_AT_THE_FLOOR, open_auto_device, play,
    play_against_reference,
};
use t3dd_gpu::{DeviceOptions, GpuDevice, GpuError};

/// How long service points run before a case is played again.
const SETTLE: Duration = Duration::from_millis(50);

/// A device of Metal on the adapter `auto` chooses; `None`, said "skipped", on a machine without
/// an adapter at the floor: the case is then skipped, never failed (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
/// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2 (b)).
fn metal_device() -> Option<Result<GpuDevice, GpuError>> {
    match open_auto_device(&t3dd_gpu_metal::REALIZATION, &DeviceOptions::default()) {
        Ok(Some(device)) => Some(Ok(device)),
        Ok(None) => {
            eprintln!("skipped: {NO_ADAPTER_AT_THE_FLOOR}");
            None
        }
        Err(error) => Some(Err(error)),
    }
}

/// The refusal a case failed with, if any.
const fn refusal(outcome: CaseOutcome) -> Option<GpuError> {
    match outcome {
        CaseOutcome::Failed(failure) => failure.refusal,
        CaseOutcome::Played { .. }
        | CaseOutcome::SkippedAndCounted { .. }
        | CaseOutcome::Unplayable { .. } => None,
    }
}

/// The cases admitted refused, each by the one capability it is refused for: the surfaces off
/// screen, which Metal does not make (a layer lives in a view: refused by
/// `gpu.surface.window_kind_unsupported`, the conductor's grant of the second part of `metal-L1`),
/// and the indirect draws until `metal-L2` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 10 (d),
/// `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2).
const REFUSED_BY_NAME: [(&str, Admitted); 6] = [
    (
        "indirect_batch_count_from_gpu",
        Admitted::Blocked("draw_indirect"),
    ),
    (
        "an_offscreen_surface_presents_with_its_times",
        Admitted::Offscreen,
    ),
    ("an_image_let_go_comes_back", Admitted::Offscreen),
    ("an_image_of_a_chain_passed_is_refused", Admitted::Offscreen),
    ("an_output_is_checked_before_its_copy", Admitted::Offscreen),
    (
        "images_and_mode_kept_or_refused_by_name",
        Admitted::Offscreen,
    ),
];

/// Whether the case `name` ended in `outcome` is a refusal by name, never a wrong result: a case
/// of [`REFUSED_BY_NAME`] blocked on its own capability. Every other case that does not agree with
/// the reference is wrong, a case of the list refused otherwise too.
fn refused_by_name(name: &str, outcome: CaseOutcome) -> bool {
    let admitted = match refusal(outcome) {
        Some(GpuError::PathBlocked { capability, .. }) => Admitted::Blocked(capability),
        Some(GpuError::SurfaceWindowKindUnsupported { kind: "offscreen" }) => Admitted::Offscreen,
        _ => return false,
    };
    REFUSED_BY_NAME.contains(&(name, admitted))
}

/// The refusal a case of [`REFUSED_BY_NAME`] is admitted with.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Admitted {
    /// A path blocked, by the capability it names.
    Blocked(&'static str),
    /// A surface off screen, which Metal does not make.
    Offscreen,
}

/// `comparison` played again on `device` while the pools of the background run short, each
/// time after service points for [`SETTLE`]: the pools a case before held come back once the card
/// let them go, and a refusal counted makes the reservoir grow at the next service point, within
/// its bound. Never past `TEST_WAIT_LIMIT`.
fn played_with_pools(device: &GpuDevice, mut comparison: CaseComparison) -> CaseComparison {
    let deadline = Instant::now() + TEST_WAIT_LIMIT;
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
        comparison.played = play(device, comparison.case, TEST_WAIT_LIMIT);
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
    let compared = play_against_reference(&device, TEST_WAIT_LIMIT);
    let Ok(compared) = compared else {
        panic!("the reference opens: {compared:?}");
    };
    let mut wrong = Vec::new();
    for comparison in compared {
        let comparison = played_with_pools(&device, comparison);
        let name = comparison.case.name();
        let agrees = comparison.agrees();
        eprintln!("{name}: agrees {agrees}: {:?}", comparison.played);
        if !agrees && !refused_by_name(name, comparison.played) {
            wrong.push((name, comparison.played));
        }
    }
    assert!(wrong.is_empty(), "cases with a wrong result: {wrong:#?}");
}

/// `refused_by_name_admits_only_its_cases` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2), without a
/// card: a case is admitted refused only by its own capability. Fault seen failing: the admission
/// by the capability alone.
#[test]
fn refused_by_name_admits_only_its_cases() {
    let refused = |refusal| {
        CaseOutcome::Failed(CaseFailure {
            what: "every command is encoded",
            refusal: Some(refusal),
        })
    };
    let blocked = |capability| {
        refused(GpuError::PathBlocked {
            capability,
            reason: "not carried yet",
        })
    };
    let indirect = "indirect_batch_count_from_gpu";
    assert!(refused_by_name(indirect, blocked("draw_indirect")));
    assert!(!refused_by_name(
        "a_buffer_copy_arrives_whole",
        blocked("draw_indirect")
    ));
    assert!(!refused_by_name(
        indirect,
        refused(GpuError::UsageMismatch {
            what: "a command refused"
        })
    ));
    let offscreen = refused(GpuError::SurfaceWindowKindUnsupported { kind: "offscreen" });
    assert!(!refused_by_name(indirect, offscreen));
    assert!(refused_by_name("an_image_let_go_comes_back", offscreen));
    assert!(!refused_by_name(
        "an_image_let_go_comes_back",
        refused(GpuError::SurfaceWindowKindUnsupported { kind: "xlib" })
    ));
    assert!(!refused_by_name(
        "an_image_let_go_comes_back",
        blocked("offscreen")
    ));
    assert!(!refused_by_name(
        "an_image_let_go_comes_back",
        blocked("draw_indirect")
    ));
}
