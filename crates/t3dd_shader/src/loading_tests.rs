//! The test of a host that installs the module `shader` (core decision 090, row 5; gpu decision
//! 080, row 4; spec 334, point 1): without a package, the gate empty, the first window of loading
//! closes, the module `gpu` says the loading ended to its device, the module `shader` follows it,
//! and no pipeline counts after the loading. Its sealed twins, with packages, are in
//! `sealed_tests/loading.rs`.
//!
//! - core decision 090: `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/137-core-decision-090-validation.md`
//! - gpu decision 080: `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/169-gpu-decision-080-gpu-pipelines-vie-ce-que-le-code-de-lamendeme.md`
//! - spec 334: `docs/specs/P3-rendu-3d-editeur-et-personnages/334-modules-porte-de-chargement/001-modules-porte-de-chargement.md`

use t3dd_module::LoadingPhase;

use crate::module::tests::SHADER;
use crate::sealed_tests::load::GPU;
use crate::sealed_tests::loading::Loading;

/// `host_with_shader_ends_its_loading`: a host of `gpu` and `shader`, its first window armed as
/// the facade arms it, ends its loading: the window closes, the device is told, the module follows
/// the end of the loading of the layer, and nothing is created after it. Fault seen failing: no
/// module calls `mark_loading_done`, the module `shader` in its loading for ever.
#[test]
fn host_with_shader_ends_its_loading() {
    let mut loading = Loading::hosted(&[&GPU, &SHADER], Vec::new());
    let closed =
        loading.serve_until(|loading| matches!(loading.phase(), LoadingPhase::Closed { epoch: 1 }));
    assert!(closed, "the first window closes");
    let device = loading.device();
    let followed = loading.serve_until(|loading| {
        device.loading_done() && loading.state(|state| state.system.loading_done())
    });
    assert!(followed, "the device told, the module follows it");
    assert_eq!(
        device.pipeline_counts().after_load,
        0,
        "nothing created after the loading"
    );
    drop(device);
    loading.end();
}
