//! The tests of the system that need no sealed package: the refusals made before the seal, the
//! shapes, the policies. Those that create from a package verified under the key of the build are
//! sealed (`crate::sealed_tests`).

use core::num::NonZeroUsize;

use t3dd_base::HasErrorCode;
use t3dd_base::test_support::handle_at;
use t3dd_gpu::conformance::open_reference;
use t3dd_shader_package::format::*;
use t3dd_shader_package::{PACKAGE_FORMAT_VERSION, write_package};

use super::*;
use crate::variants::UnforeseenQueue;

/// The structure the tests say compiled in the game.
const DRAW_PUSH: &str = "DrawPush";

/// The layout of [`DRAW_PUSH`] compiled in the game.
static LAYOUTS: [(&str, ContentHash); 1] = [(DRAW_PUSH, ContentHash([3; 32]))];

pub(crate) fn config() -> ShaderConfig {
    ShaderConfig {
        fallback: UnforeseenFallback::Branching,
        order: PrepareOrder::LongestFirst,
        in_flight: 4,
        policy: AfterLoadPolicy::Never,
        capture: true,
        development: false,
        keep_bytes: true,
        distinct_slots: 64,
    }
}

pub(crate) fn system() -> ShaderSystem {
    let Ok(account) = t3dd_alloc::declare_account("shader.test") else {
        panic!("an account of the tests");
    };
    ShaderSystem::new(
        config(),
        &LAYOUTS,
        account,
        UnforeseenQueue::new(NonZeroUsize::MIN.saturating_add(15)),
    )
}

/// A package whose one interface reads [`DRAW_PUSH`] with the layout `hash`, and whose signature
/// no key holds.
pub(crate) fn package(hash: [u8; 32]) -> PackageBytes {
    let package = Package {
        header: Header {
            format_version: PACKAGE_FORMAT_VERSION,
            api: PackageApi::Metal,
            compiler: "test".to_owned(),
        },
        seal: Seal {
            table: vec![1, 0, 0, 0, 0, 0, 0, 0],
            signature: [0; SIGNATURE_BYTES],
        },
        artifacts: Vec::new(),
        interfaces: vec![Interface {
            structures: vec![SharedStructure {
                name: DRAW_PUSH.to_owned(),
                layout_hash: hash,
            }],
            push_bytes: 16,
            fields: Vec::new(),
        }],
        recipes: Vec::new(),
        inventory: Inventory::default(),
        archives: Vec::new(),
    };
    let Ok(bytes) = write_package(&package) else {
        panic!("the package of the test is written");
    };
    bytes
}

/// `layout_mismatch_refused_at_load`: a structure whose layout in the package differs from the
/// one compiled in the game refuses the package at its loading, naming it, before its seal is
/// even read; nothing is declared. Fault seen failing: a check left to the draw.
#[test]
fn layout_mismatch_refused_at_load() {
    let Ok(device) = open_reference() else {
        panic!("the reference device");
    };
    let mut system = system();
    let Err(refused) = prepare_package("test.package", package([4; 32]), system.layouts()) else {
        panic!("a mismatch is refused");
    };
    assert_eq!(
        refused,
        ShaderError::LayoutMismatch {
            interface: 0,
            structure: 0
        }
    );
    assert_eq!(refused.code(), crate::codes::LAYOUT_MISMATCH);
    // The same layout passes that check, and meets the seal: no key signed it.
    let Ok(prepared) = prepare_package("test.package", package([3; 32]), system.layouts()) else {
        panic!("the layout compiled in the game is taken");
    };
    let Err(sealed) = system.load_package(&device, prepared) else {
        panic!("an unsigned package is refused");
    };
    assert!(system.packages().is_empty());
    assert_eq!(system.counts().packages_refused, 1);
    assert_eq!(sealed, ShaderError::PackageRefused { part: "seal" });
}

/// `unknown_pipeline_in_a_shape_is_refused`: a shape that holds a pipeline the module did not
/// give is refused, naming its owner, and nothing of it is admitted.
#[test]
fn unknown_pipeline_in_a_shape_is_refused() {
    let mut system = system();
    let foreign = PipelineId::from_raw(handle_at(7));
    assert_eq!(
        system.admit_shape(&[foreign], OwnerKey(42)),
        Err(ShaderError::UnknownPipeline { owner: 42 })
    );
    assert_eq!(system.admit_shape(&[], OwnerKey(42)), Ok(()));
    assert_eq!(system.load_gate().pending(), 0);
}

/// `wait_offline_refused_on_real_time_clock`: `wait_offline` under a clock of real time is
/// refused and the policy before kept; under a clock that is not, it is taken.
#[test]
fn wait_offline_refused_on_real_time_clock() {
    let mut system = system();
    let asked = ShaderConfig {
        policy: AfterLoadPolicy::WaitOffline,
        ..config()
    };
    assert_eq!(
        system.configure(asked, true),
        Err(ShaderError::WaitOfflineRefused)
    );
    assert_eq!(system.config().policy, AfterLoadPolicy::Never);
    assert_eq!(system.configure(asked, false), Ok(()));
    assert_eq!(system.config().policy, AfterLoadPolicy::WaitOffline);
}

/// A recipe no package declares is refused; an unknown package is refused at its unloading.
#[test]
fn unknown_recipe_and_package_are_refused() {
    let Ok(device) = open_reference() else {
        panic!("the reference device");
    };
    let mut system = system();
    let recipe = RecipeId::from_raw(handle_at(0));
    assert_eq!(
        system.request(&device, recipe, AxisValues(0), Need::ForLoad, OwnerKey(1)),
        Err(ShaderError::UnknownRecipe)
    );
    assert_eq!(
        system.unload_package(PackageId::from_raw(handle_at(0))),
        Err(ShaderError::UnknownPackage)
    );
}

/// The stages of a variant are placed by its sort, a stage the sort does not take refused.
#[test]
fn stages_follow_the_sort() {
    let Ok(name) = t3dd_collections::intern("main") else {
        panic!("a name");
    };
    let stage = |artifact, stage| StageRef {
        artifact,
        stage,
        entry: name,
    };
    let render = [
        stage(0, ArchivedStageCopy::Fragment),
        stage(1, ArchivedStageCopy::Vertex),
    ];
    let Some(placed) = stages_of(Sort::Render, &render) else {
        panic!("a render variant");
    };
    assert_eq!(placed[0].map(|stage| stage.artifact), Some(1));
    assert_eq!(placed[2].map(|stage| stage.artifact), Some(0));
    assert!(stages_of(Sort::Compute([1, 1, 1]), &render).is_none());
    assert!(
        stages_of(
            Sort::Render,
            &[
                stage(0, ArchivedStageCopy::Vertex),
                stage(1, ArchivedStageCopy::Vertex)
            ]
        )
        .is_none()
    );
}

/// `clear_forgets_the_capture` (`shader.inventory.clear`): the cases captured at a point of
/// service are forgotten, the room kept; a case seen again after is new again.
#[test]
fn clear_forgets_the_capture() {
    let Ok(device) = open_reference() else {
        panic!("the reference device");
    };
    let mut system = system();
    let recipe = RecipeId::from_raw(handle_at(0));
    system
        .unforeseen_queue()
        .deposit(crate::variants::Unforeseen {
            recipe,
            values: AxisValues(5),
        });
    let (_, drained) = system.serve(&device);
    assert_eq!(drained.new_cases, 1);
    assert_eq!(system.known_cases().distinct(), 1);
    system.clear_capture();
    assert_eq!(system.known_cases().distinct(), 0);
    system
        .unforeseen_queue()
        .deposit(crate::variants::Unforeseen {
            recipe,
            values: AxisValues(5),
        });
    assert_eq!(system.serve(&device).1.new_cases, 1);
}
