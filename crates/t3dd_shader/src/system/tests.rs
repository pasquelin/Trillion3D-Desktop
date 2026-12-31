//! The tests of the system that need no sealed package: the refusals made before the seal, the
//! shapes, the policies. Those that create from a package verified under the key of the build are
//! sealed (`crate::sealed_tests`).

use core::num::NonZeroUsize;

use t3dd_base::HasErrorCode;
use t3dd_base::test_support::handle_at;
use t3dd_gpu::conformance::open_reference;
use t3dd_shader_package::format::*;
use t3dd_shader_package::write_package;

use super::*;
use crate::recipe::owner_key;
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
        keep_bytes: Some(true),
        reload: false,
        distinct_slots: 64,
    }
}

pub(crate) fn system() -> ShaderSystem {
    system_of(config())
}

/// [`system`] configured by `config`.
pub(crate) fn system_of(config: ShaderConfig) -> ShaderSystem {
    let Ok(account) = t3dd_alloc::declare_account("shader.test") else {
        panic!("an account of the tests");
    };
    let mut system = ShaderSystem::new(
        config,
        account,
        UnforeseenQueue::new(NonZeroUsize::MIN.saturating_add(15)),
        t3dd_base::MonotonicClock::start(),
    );
    system.note_layouts(&LAYOUTS);
    system
}

/// A package whose one interface reads [`DRAW_PUSH`] with the layout `hash`, and whose signature
/// no key holds.
pub(crate) fn package(hash: [u8; 32]) -> PackageBytes {
    package_sized(hash, 0)
}

/// [`package`] with one artifact of `artifact_bytes` bytes when it is not 0, read by no recipe.
pub(crate) fn package_sized(hash: [u8; 32], artifact_bytes: usize) -> PackageBytes {
    let artifacts = if artifact_bytes == 0 {
        Vec::new()
    } else {
        vec![Artifact {
            bytes: (0..artifact_bytes).map(|at| (at % 241) as u8).collect(),
            interface: 0,
        }]
    };
    let package = Package {
        header: Header {
            api: PackageApi::Metal,
            compiler: "test".to_owned(),
        },
        seal: Seal {
            table: vec![1, 0, 0, 0, 0, 0, 0, 0],
            signature: [0; SIGNATURE_BYTES],
        },
        artifacts,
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
    let Err(refused) = prepare_package(
        Path::new("test.package"),
        package([4; 32]),
        system.layouts(),
    ) else {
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
    let Ok(prepared) = prepare_package(
        Path::new("test.package"),
        package([3; 32]),
        system.layouts(),
    ) else {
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
        system.admit_shape(DeviceId(0), &[foreign], owner_key(42)),
        Err(ShaderError::UnknownPipeline {
            owner: owner_key(42).word()
        })
    );
    assert_eq!(system.admit_shape(DeviceId(0), &[], owner_key(42)), Ok(()));
    assert_eq!(system.gate().pending(), 0);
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
    // Asked again under a clock of real time, it is refused even when it is the policy in force.
    // Fault seen failing: a refusal said only when the policy changed.
    assert_eq!(
        system.configure(asked, true),
        Err(ShaderError::WaitOfflineRefused)
    );
}

/// A device the module does not serve (`013-shaders-et-pipelines/005-api-publique.md` R4.2): a
/// request is refused (`shader.no_device`), a release gives back nothing, and its gate waits for
/// nothing, while the gate of the device served waits for what entered it. Fault seen failing: the
/// state of the device served given for any device named.
#[test]
fn a_device_not_served_is_refused_and_holds_nothing() {
    let (Ok(served), Ok(other)) = (open_reference(), open_reference()) else {
        panic!("two reference devices");
    };
    assert_ne!(served.id(), other.id());
    let mut system = system();
    system.serve_device(served.id());
    let recipe = RecipeId::from_raw(handle_at(0));
    assert_eq!(
        system.request(&other, recipe, AxisValues(0), Need::ForLoad, owner_key(1)),
        Err(ShaderError::NoDevice)
    );
    assert_eq!(system.release(other.id(), owner_key(1)), 0);
    system.gate().enter();
    assert_eq!(system.load_gate(served.id()).pending(), 1);
    let idle = system.load_gate(other.id());
    assert_eq!(idle.pending(), 0);
    assert!(idle.is_open());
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
        system.request(&device, recipe, AxisValues(0), Need::ForLoad, owner_key(1)),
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
    let render = [stage(0, Stage::Fragment), stage(1, Stage::Vertex)];
    let Some(placed) = stages_of(Sort::Render, &render) else {
        panic!("a render variant");
    };
    assert_eq!(placed[0].map(|stage| stage.artifact), Some(1));
    assert_eq!(placed[2].map(|stage| stage.artifact), Some(0));
    assert!(stages_of(Sort::Compute([1, 1, 1]), &render).is_none());
    assert!(
        stages_of(
            Sort::Render,
            &[stage(0, Stage::Vertex), stage(1, Stage::Vertex)]
        )
        .is_none()
    );
}

/// `clear_forgets_the_capture` (`shader.inventory.clear`): the cases deposited and not yet
/// taken are forgotten with the capture (the forgetting of the cases captured is
/// `unforeseen_counted_once`). Fault seen failing: a deposit left in the queue, captured at
/// the next point of service after the clearing.
#[test]
fn clear_forgets_the_capture() {
    let mut system = system();
    system
        .unforeseen_queue()
        .deposit(crate::variants::Unforeseen {
            recipe: RecipeId::from_raw(handle_at(0)),
            values: AxisValues(5),
        });
    system.clear_capture();
    assert_eq!(system.known_cases().distinct(), 0);
    assert_eq!(system.unforeseen_queue().take(), None);
}

/// `wait_offline` given at the start is refused as by `configure`: every output is real time.
/// Fault seen failing: a system made with `wait_offline` that kept it.
#[test]
fn wait_offline_refused_from_the_start() {
    let Ok(account) = t3dd_alloc::declare_account("shader.test") else {
        panic!("an account of the tests");
    };
    let system = ShaderSystem::new(
        ShaderConfig {
            policy: AfterLoadPolicy::WaitOffline,
            ..config()
        },
        account,
        UnforeseenQueue::new(NonZeroUsize::MIN),
        t3dd_base::MonotonicClock::start(),
    );
    assert_eq!(system.config().policy, AfterLoadPolicy::Never);
}

/// The rule of `keep_bytes` reads the policy in force: a `wait_offline` refused under a clock of
/// real time keeps `never`, and the bytes go back. Fault seen failing: the rule read on the policy
/// asked, the bytes kept for a policy refused.
#[test]
fn the_bytes_follow_the_policy_in_force() {
    let mut system = system();
    let asked = ShaderConfig {
        policy: AfterLoadPolicy::WaitOffline,
        keep_bytes: None,
        ..config()
    };
    assert!(asked.keeps_bytes());
    assert_eq!(
        system.configure(asked, true),
        Err(ShaderError::WaitOfflineRefused)
    );
    assert_eq!(system.config().policy, AfterLoadPolicy::Never);
    assert!(!system.config().keeps_bytes());
}

/// After the loading, the bytes are due back when a configuration gives them back, and no longer
/// due when the next one keeps them. Fault seen failing: a due raised and never lowered, the bytes
/// given back under `keep`.
#[test]
fn the_bytes_due_follow_the_configuration() {
    let mut system = system();
    let release = ShaderConfig {
        keep_bytes: Some(false),
        ..config()
    };
    assert_eq!(system.configure(release, true), Ok(()));
    assert!(!system.release_due, "nothing due before the loading ends");
    system.loading_done = true;
    assert_eq!(system.configure(release, true), Ok(()));
    assert!(system.release_due);
    assert_eq!(system.configure(config(), true), Ok(()));
    assert!(!system.release_due);
}

/// A reading again is asked once until it ends, and asked again only after a reading lost or
/// ended. Fault seen failing: a package asked again at each request while its reading was in
/// flight, read twice and more.
#[test]
fn a_reading_again_is_asked_once() {
    let mut system = system();
    let package = PackageId::from_raw(handle_at(0));
    let woken = std::sync::Arc::new(core::sync::atomic::AtomicU32::new(0));
    let count = std::sync::Arc::clone(&woken);
    system.wake_with(Box::new(move || {
        count.fetch_add(1, core::sync::atomic::Ordering::Relaxed);
    }));
    system.ask_reread(package);
    system.ask_reread(package);
    assert_eq!(system.reread, vec![package]);
    assert_eq!(woken.load(core::sync::atomic::Ordering::Relaxed), 1);
    // Taken without a package loaded at its handle: nothing to read, nothing in flight.
    assert!(system.take_reread().is_empty());
    system.reread.clear();
    system.rereading.push(package);
    system.ask_reread(package);
    assert!(system.reread.is_empty(), "not asked while it is read again");
    system.reread_lost(package);
    system.ask_reread(package);
    assert_eq!(system.reread, vec![package]);
    assert_eq!(woken.load(core::sync::atomic::Ordering::Relaxed), 2);
}

/// After the loading, a shipped game refuses `shader.prepare.run` by its code, and queues nothing;
/// a host of development prepares. Fault seen failing: the whole inventory created after the
/// loading of a shipped game.
#[test]
fn prepare_run_refused_after_the_loading_of_a_shipped_game() {
    let mut shipped = system();
    assert_eq!(shipped.prepare_run(), Ok(0));
    shipped.mark_loading_done();
    let refused = shipped.prepare_run();
    assert_eq!(refused, Err(ShaderError::PrepareAfterLoad));
    assert_eq!(
        refused.map_err(|error| error.code()),
        Err(crate::codes::PREPARE_AFTER_LOAD)
    );
    let mut development = system_of(ShaderConfig {
        development: true,
        ..config()
    });
    development.mark_loading_done();
    assert_eq!(development.prepare_run(), Ok(0));
}

/// One rule says whether a host creates after the loading, read by a request and by
/// `shader.prepare.run`, and by the plan of the run without changing anything: a host of
/// development, or a policy that creates. Fault seen failing: a run refused under `background`,
/// where a request creates; a plan that said yes where the run refuses.
#[test]
fn one_rule_creates_after_the_loading() {
    for (development, policy, creates) in [
        (false, AfterLoadPolicy::Never, false),
        (false, AfterLoadPolicy::FastLink, false),
        (false, AfterLoadPolicy::Background, true),
        (true, AfterLoadPolicy::Never, true),
    ] {
        let config = ShaderConfig {
            development,
            policy,
            ..config()
        };
        assert_eq!(config.creates_after_load(), creates, "{policy:?}");
        let mut system = system_of(config);
        assert_eq!(system.prepare_run_allowed(), Ok(()));
        system.mark_loading_done();
        let expected = if creates {
            Ok(())
        } else {
            Err(ShaderError::PrepareAfterLoad)
        };
        // The plan's reading and the run agree.
        assert_eq!(system.prepare_run_allowed(), expected, "{policy:?}");
        assert_eq!(system.prepare_run().map(|_| ()), expected, "{policy:?}");
    }
}

/// A structure a recipe of the code reads is known from its declaration on, even before any
/// package holds the recipe: a package read later with another layout is refused at its loading.
/// Fault: the structures of the declarations left out of the check of a package, whose mismatch is
/// found by none until its recipe is declared again.
#[test]
fn a_declared_structure_checks_the_packages_read_later() {
    let Ok(account) = t3dd_alloc::declare_account("shader.test") else {
        panic!("an account of the tests");
    };
    let mut system = ShaderSystem::new(
        config(),
        account,
        UnforeseenQueue::new(NonZeroUsize::MIN),
        t3dd_base::MonotonicClock::start(),
    );
    let of = |system: &ShaderSystem, hash: [u8; 32]| {
        prepare_package(Path::new("test.package"), package(hash), system.layouts()).is_ok()
    };
    assert!(of(&system, [4; 32]), "nothing is compiled in the game yet");
    let declared = system.declare(&RecipeDecl {
        name: "test.later",
        entries: &[],
        axes: &[],
        fixed: t3dd_gpu::FixedState {
            raster: t3dd_gpu::RasterState::default(),
            depth: None,
            stencil: None,
            blend: [t3dd_gpu::TargetBlend {
                blend: None,
                write_mask: t3dd_gpu::WRITE_ALL,
            }; t3dd_gpu::TARGET_SHAPE_COLORS],
            topology: t3dd_gpu::PrimitiveKind::Triangles,
            samples: 1,
            alpha_to_coverage: false,
        },
        targets: TargetShape::Flexible,
        structures: &LAYOUTS,
    });
    assert_eq!(declared, Err(ShaderError::UnknownRecipe));
    assert!(!of(&system, [4; 32]));
    assert!(of(&system, [3; 32]));
}
