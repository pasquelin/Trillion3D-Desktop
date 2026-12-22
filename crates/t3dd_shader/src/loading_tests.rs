//! The test of a host that installs the module `shader` (core decision 090, row 5; gpu decision
//! 080, row 4; spec 334, point 1): without a package, the gate empty, the first window of loading
//! closes, the module `gpu` says the loading ended to its device, the module `shader` follows it,
//! and no pipeline counts after the loading. Its sealed twins, with packages, are in
//! `sealed_tests/loading.rs`. And the test of a package refused by its seal, which needs no key: said
//! by the journal, the commands and the event (#151).
//!
//! - core decision 090: `docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/001-core-sommaire-et-validation.md`
//! - gpu decision 080: `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
//! - spec 334: `docs/specs/P3-rendu-3d-editeur-et-personnages/334-modules-porte-de-chargement/001-modules-porte-de-chargement.md`

use t3dd_base::HasErrorCode as _;
use t3dd_command::test_support::{CommandGate, Heard};
use t3dd_ecs::World;
use t3dd_reflect::Reflect;

use crate::commands::{PackageList, PackageLoadAsked, StatusResult};
use crate::error::{SEAL_PART, ShaderError};
use crate::module::ShaderState;
use crate::module::tests::SHADER;
use crate::sealed_tests::load::GPU;
use crate::sealed_tests::loading::{Loading, folder_of};
use crate::system::tests::package;

/// `host_with_shader_ends_its_loading`: a host of `gpu` and `shader`, its first window armed as
/// the facade arms it, ends its loading: the window closes, the device is told, the module follows
/// the end of the loading of the layer, and nothing is created after it. Fault seen failing: no
/// module calls `mark_loading_done`, the module `shader` in its loading for ever.
#[test]
fn host_with_shader_ends_its_loading() {
    let mut loading = Loading::hosted(&[&GPU, &SHADER], Vec::new());
    let closed = loading.serve_until_first_closed();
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

/// The result of the command `name` called with `args` on `world`, read as `T`.
fn result<T: Reflect + Clone>(
    gate: &mut CommandGate,
    world: &mut World,
    name: &str,
    args: &str,
) -> T {
    gate.result(world, name, args)
        .unwrap_or_else(|error| panic!("{name}: {error}"))
}

/// `refused_package_is_said`: a package no key of the program verifies, read at the opening, is
/// said refused with its path, its part and what to do by `shader.package.list` and
/// `shader.status`, and in the journal; `shader.package.load` of the same path gives the refusal
/// already known, and a client that followed the event before the call receives it once. Fault seen
/// failing: a line of the journal at each reading; a refusal said by its event alone, an empty list, a status that counts nothing, and
/// no line in the journal: an empty window without a word.
#[test]
fn refused_package_is_said() {
    let (folder, settings) = folder_of(&package([3; 32]), "shader_refused_by_seal");
    let name = format!("test.{}", t3dd_shader_package::PACKAGE_EXTENSION);
    let file = folder.path().join(&name);
    let before = t3dd_journal::newest_sequence();
    let mut loading = Loading::hosted(&[&GPU, &SHADER], vec![settings]);
    let commands = std::sync::Arc::clone(&loading.commands);
    let mut gate =
        CommandGate::open(&commands).unwrap_or_else(|error| panic!("the gate opens: {error}"));
    let refused = |loading: &Loading| loading.state(|state| state.system.counts().packages_refused);
    assert!(loading.serve_until_first_closed(), "the module opens");
    assert!(loading.serve_until(|loading| refused(loading) == 1));

    let seal = ShaderError::PackageRefused { part: SEAL_PART };
    let path = file.to_string_lossy();
    let world = &mut loading.world;
    let list: PackageList = result(&mut gate, world, "shader.package.list", "{}");
    assert!(list.packages.is_empty(), "nothing of it is loaded");
    let [kept] = list.refused.as_slice() else {
        panic!("one package refused: {:?}", list.refused);
    };
    assert_eq!(
        (&*kept.path, &*kept.code, &*kept.reason),
        (&*path, seal.code().as_str(), &*seal.to_string())
    );
    assert!(kept.reason.contains("seal"), "the part: {}", kept.reason);
    assert!(
        kept.hint.contains("shader_build.key.create"),
        "what to do: {}",
        kept.hint
    );
    let status: StatusResult = result(&mut gate, world, "shader.status", "{}");
    assert_eq!(status.packages_refused, 1);
    assert_eq!(status.last_package_refusal.as_ref(), Some(kept));

    let mut heard = Heard::of(&commands, &["shader.package_refused"])
        .unwrap_or_else(|error| panic!("the event is followed: {error}"));
    // A path of Windows holds backslashes, which JSON escapes.
    let args = format!("{{\"path\":\"{}\"}}", path.replace('\\', "\\\\"));
    let asked: PackageLoadAsked = result(&mut gate, world, "shader.package.load", &args);
    assert_eq!(asked.refused_before.as_ref(), Some(kept));
    assert!(loading.serve_until(|loading| refused(loading) == 2));
    let words = [crate::codes::rank_of(seal.code()), 0, 0, 0, 0, 0];
    assert_eq!(heard.since(&commands, 4), [(0, words)]);
    let list: PackageList = result(&mut gate, &mut loading.world, "shader.package.list", "{}");
    assert_eq!(list.refused.len(), 1, "one entry per path");

    t3dd_journal::test_support::settle();
    let (lines, read) = t3dd_journal::test_support::messages_after(before, Some(crate::CHANNEL));
    let said: Vec<&String> = lines.iter().filter(|line| line.contains(&name)).collect();
    assert_eq!(said.len(), 1, "one line per cause: {lines:?}, {read:?}");
    for part in [
        "seal",
        "T3DD_GPU_SHADER_TRUST_KEY",
        "shader_build.key.create",
    ] {
        assert!(
            said.iter().all(|line| line.contains(part)),
            "{part}: {said:?}"
        );
    }
    drop(gate);
    loading.end();
}

/// A package refused by its reading is said by the journal with its whole code and its whole cause,
/// whatever its name is long. Fault seen failing: the whole reason first, the code cut.
#[test]
fn a_line_of_the_journal_keeps_its_code_and_its_cause() {
    let name = "a_package_of_a_name_longer_than_what_a_record_holds";
    let before = t3dd_journal::newest_sequence();
    let mut loading = Loading::hosted(&[&GPU, &SHADER], Vec::new());
    assert!(loading.serve_until_first_closed(), "the module opens");
    {
        let Ok(mut state) = loading.world.resource_mut::<ShaderState>() else {
            panic!("the module shader is installed");
        };
        state.ask_load(name.into());
    }
    let refused = |loading: &Loading| loading.state(|state| state.system.counts().packages_refused);
    assert!(loading.serve_until(|loading| refused(loading) == 1));
    let error = loading.state(|state| state.refusals.last().map(|kept| kept.error));
    let error = error.unwrap_or_else(|| panic!("the refusal is kept"));
    t3dd_journal::test_support::settle();
    let (lines, read) = t3dd_journal::test_support::messages_after(before, Some(crate::CHANNEL));
    let said = format!("({}), {}: a_pack", error.code(), error.cause());
    assert!(
        lines.iter().any(|line| line.contains(&said)),
        "{said}: {lines:?}, {read:?}"
    );
    loading.end();
}
