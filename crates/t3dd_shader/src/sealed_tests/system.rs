//! The sealed tests of the system that need packages verified under the key of the build: the
//! unloading of a package whose creations wait at the gate, the bytes given back once nothing
//! waits and read again for a creation after the gate, the neutral matter another package draws
//! with, and the order of the gate across packages.

use core::num::NonZeroUsize;
use core::time::Duration;
use std::path::{Path, PathBuf};

use t3dd_base::test_support::{TEST_WAIT_LIMIT, allocations_of, until_within};
use t3dd_gpu::GpuDevice;
use t3dd_module::ServiceContext;
use t3dd_module::test_support::types_of;
use t3dd_shader_package::format::{DrawSlot, Recipe};

use super::TestShaders;
use super::load::{gpu_host, package_of, package_with, serve, shipped, test_recipes};
use crate::error::ShaderError;
use crate::order::PrepareOrder;
use crate::recipe::{AxisValues, Need, OwnerKey, PackageId, PipelineQuality, RecipeId};
use crate::system::{AfterLoadPolicy, ShaderConfig, ShaderSystem, prepare_package, reread_package};
use crate::variants::{UnforeseenFallback, UnforeseenQueue};

/// Fixed (format): the path the packages of these tests are said read from.
pub(super) const PATH: &str = "test.t3dshaders";

/// The configuration of these tests: one creation at a time, the bytes kept.
pub(super) fn config() -> ShaderConfig {
    ShaderConfig {
        fallback: UnforeseenFallback::Branching,
        order: PrepareOrder::LongestFirst,
        in_flight: 1,
        policy: AfterLoadPolicy::Never,
        capture: true,
        development: false,
        keep_bytes: Some(true),
        reload: false,
        distinct_slots: 64,
    }
}

/// A system of `config`.
pub(super) fn system_of(config: ShaderConfig) -> ShaderSystem {
    let Ok(account) = t3dd_alloc::declare_account("shader.sealed_system") else {
        panic!("an account of the test");
    };
    ShaderSystem::new(
        config,
        &[],
        account,
        UnforeseenQueue::new(NonZeroUsize::MIN.saturating_add(15)),
        t3dd_base::MonotonicClock::start(),
    )
}

/// Loads `bytes` into `system`: its identifier.
pub(super) fn load(
    system: &mut ShaderSystem,
    device: &GpuDevice,
    bytes: t3dd_shader_package::PackageBytes,
) -> PackageId {
    let Ok(prepared) = prepare_package(Path::new(PATH), bytes, system.layouts()) else {
        panic!("the package of the test shaders is prepared");
    };
    let loaded = system.load_package(device, prepared);
    let Ok(package) = loaded else {
        panic!("verified under the key of the build: {loaded:?}");
    };
    package
}

/// Runs `test` on the device the module `gpu` opens on the reference backend, with a point of
/// service of the host to call; skipped, said, without the sealed test shaders.
pub(super) fn on_device(test: impl FnOnce(&TestShaders, &GpuDevice, &mut dyn FnMut())) {
    let Some(shaders) = TestShaders::read() else {
        return;
    };
    let Ok(topology) =
        t3dd_topology::CpuTopology::given_one_level(t3dd_topology::test_support::TEST_CORES)
    else {
        panic!("the machine of the test");
    };
    let Ok(scheduler) = t3dd_tasks::test_support::test_scheduler(&topology) else {
        panic!("the scheduler of the test");
    };
    let mut host = gpu_host(&scheduler);
    let Ok(mut world) = t3dd_ecs::test_support::test_world(types_of(&host)) else {
        panic!("the world of the test");
    };
    let mut ctx = ServiceContext::main(&mut world);
    serve(&mut host, &mut ctx);
    let Some(device) = t3dd_gpu::module_device(ctx.world).and_then(|device| device.upgrade())
    else {
        panic!("the module gpu opened its device");
    };
    test(&shaders, &device, &mut || serve(&mut host, &mut ctx));
    drop(host);
    scheduler.stop();
}

/// Serves `system` and the host until the gate is open.
pub(super) fn until_open(system: &mut ShaderSystem, device: &GpuDevice, host: &mut dyn FnMut()) {
    let gate = system.load_gate();
    let opened = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
        host();
        let _ = system.serve(device);
        gate.is_open()
    });
    assert!(opened, "the gate opens: {} still pending", gate.pending());
}

/// A point of service that only reads the creations in flight allocates nothing; a package
/// unloaded while its creations wait in the queue of the gate takes them out of it, the gate
/// opened without a failure, a creation still pending leaving it as ended; the same package loaded
/// again into the slots freed prepares whole. Fault seen failing: a buffer made at each point of
/// service; the queue and the gate kept for recipes gone, the gate never open, or a recipe of the
/// slot made again from an entry of the one before.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn unloading_leaves_the_queue_and_the_gate() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        let package = load(&mut system, device, package_of(shaders));
        assert_eq!(system.prepare_inventory(), 3);
        let gate = system.load_gate();
        let _ = system.serve(device);
        assert_eq!(system.waiting(), (2, 1));
        system.pause(true);
        let counted = allocations_of!(|| {
            let _ = system.serve(device);
        });
        assert_eq!(counted, 0);
        assert_eq!(system.unload_package(package), Ok(()));
        assert_eq!(system.waiting(), (0, 0));
        assert!(gate.is_open());
        assert_eq!(gate.failed(), 0);
        system.pause(false);
        let _ = load(&mut system, device, package_of(shaders));
        assert_eq!(system.prepare_inventory(), 3);
        until_open(&mut system, device, host);
        assert_eq!(gate.failed(), 0);
        assert_eq!(system.counts().failed, 0);
    });
}

/// Given back at the end of the loading while creations still wait, the bytes are given back at
/// the point of service that ends the last one. Fault seen failing: bytes kept for good when the
/// loading ended before its gate.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn bytes_given_back_once_nothing_waits() {
    on_device(|shaders, device, host| {
        let mut system = system_of(ShaderConfig {
            keep_bytes: Some(false),
            ..config()
        });
        let _ = load(&mut system, device, package_of(shaders));
        assert_eq!(system.prepare_inventory(), 3);
        system.mark_loading_done();
        assert!(system.packages()[0].held_bytes > 0);
        until_open(&mut system, device, host);
        let _ = system.serve(device);
        assert_eq!(system.packages()[0].held_bytes, 0);
    });
}

/// A creation after the gate under a policy that creates, its bytes given back, falls back now and
/// asks its package read again; once read again, it is created. Fault seen failing: a creation
/// refused for good once the bytes were given back.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn bytes_read_again_for_a_late_creation() {
    on_device(|shaders, device, host| {
        let mut system = system_of(ShaderConfig {
            keep_bytes: Some(false),
            policy: AfterLoadPolicy::Background,
            ..config()
        });
        let bytes = || {
            package_with(
                shaders,
                test_recipes(shaders),
                vec![shipped(0, 0, 10), shipped(1, 0, 900)],
            )
        };
        let package = load(&mut system, device, bytes());
        let Some(triangle) = system.recipe_named("test.triangle") else {
            panic!("the recipe of the triangle is declared");
        };
        assert_eq!(system.prepare_inventory(), 2);
        until_open(&mut system, device, host);
        system.mark_loading_done();
        assert_eq!(system.packages()[0].held_bytes, 0);
        let Ok(fallback) =
            system.request(device, triangle, AxisValues(1), Need::OnDemand, OwnerKey(3))
        else {
            panic!("the late creation falls back");
        };
        assert_eq!(fallback.quality, PipelineQuality::Branching);
        let reread = system.take_reread();
        assert_eq!(reread, vec![(package, PathBuf::from(PATH))]);
        // Asked again while it is read: not read twice.
        let _ = system.request(device, triangle, AxisValues(1), Need::OnDemand, OwnerKey(3));
        assert!(system.take_reread().is_empty());
        assert_eq!(
            system.restore_bytes(package, reread_package(bytes())),
            Ok(())
        );
        let Ok(created) =
            system.request(device, triangle, AxisValues(1), Need::OnDemand, OwnerKey(3))
        else {
            panic!("the late creation is made from the bytes read again");
        };
        assert_eq!(created.quality, PipelineQuality::Specialized);
        assert_eq!(system.counts().created, 3);
        // Given back again once the creation that waited for them is out. Fault seen failing:
        // the bytes read again kept for good, against `keep_bytes`.
        let ended = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            host();
            let _ = system.serve(device);
            system.waiting() == (0, 0)
        });
        assert!(ended);
        let _ = system.serve(device);
        assert_eq!(system.packages()[0].held_bytes, 0);
    });
}

/// The recipe `name` of the triangle drawing for the slot `slot`, a neutral matter or not.
pub(super) fn slotted(shaders: &TestShaders, name: &str, neutral: bool) -> Recipe {
    let Some(mut recipe) = test_recipes(shaders).into_iter().next() else {
        panic!("the recipes of the test");
    };
    recipe.name = name.to_owned();
    recipe.neutral = neutral;
    recipe.slot = Some(DrawSlot {
        family: "mesh".to_owned(),
        pass: "opaque".to_owned(),
    });
    recipe
}

/// The package that holds the neutral matter of a slot another package draws for is not unloaded
/// while that package lives: its fallback would go with it. Fault seen failing: the neutral matter
/// unloaded, the other package left without its fallback.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn the_neutral_matter_of_another_package_stays() {
    on_device(|shaders, device, _host| {
        let mut system = system_of(config());
        let neutral = load(
            &mut system,
            device,
            package_with(
                shaders,
                vec![slotted(shaders, "test.neutral", true)],
                Vec::new(),
            ),
        );
        let drawn = load(
            &mut system,
            device,
            package_with(
                shaders,
                vec![slotted(shaders, "test.drawn", false)],
                Vec::new(),
            ),
        );
        assert_eq!(
            system.unload_package(neutral),
            Err(ShaderError::PackageInUse { holders: 1 })
        );
        assert_eq!(system.unload_package(drawn), Ok(()));
        assert_eq!(system.unload_package(neutral), Ok(()));
    });
}

/// In the order `declared`, the entries of the package loaded first all come before those of the
/// next. Fault seen failing: a rank of declaration per package, which mixed the two inventories.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn the_declared_order_spans_the_packages() {
    on_device(|shaders, device, _host| {
        let mut system = system_of(ShaderConfig {
            order: PrepareOrder::Declared,
            ..config()
        });
        let first = load(&mut system, device, package_of(shaders));
        // The same recipes under other names: a name is loaded once.
        let mut renamed = test_recipes(shaders);
        for recipe in &mut renamed {
            recipe.name.push_str(".second");
        }
        let inventory = vec![shipped(0, 0, 10), shipped(0, 1, 20), shipped(1, 0, 900)];
        let _ = load(
            &mut system,
            device,
            package_with(shaders, renamed, inventory),
        );
        system.pause(true);
        assert_eq!(system.prepare_inventory(), 6);
        let of_first: Vec<RecipeId> = system
            .recipes()
            .iter()
            .filter(|line| line.package == first)
            .map(|line| line.id)
            .collect();
        let order: Vec<bool> = system
            .queued_recipes()
            .iter()
            .map(|recipe| of_first.contains(recipe))
            .collect();
        assert_eq!(order, vec![true, true, true, false, false, false]);
    });
}

/// Under the policy `never`, a request after the loading whose bytes were given back is refused,
/// never read again. Fault seen failing: the bytes given back looked at before the policy, the
/// package read again for a creation the policy refuses.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn no_reading_again_under_never() {
    on_device(|shaders, device, host| {
        let mut system = system_of(ShaderConfig {
            keep_bytes: Some(false),
            ..config()
        });
        let inventory = vec![shipped(0, 0, 10), shipped(1, 0, 900)];
        let bytes = package_with(shaders, test_recipes(shaders), inventory);
        let _ = load(&mut system, device, bytes);
        assert_eq!(system.prepare_inventory(), 2);
        until_open(&mut system, device, host);
        system.mark_loading_done();
        assert_eq!(system.packages()[0].held_bytes, 0);
        let Some(triangle) = system.recipe_named("test.triangle") else {
            panic!("the recipe of the triangle is declared");
        };
        // A variant declared and not made: the policy refuses it, its fallback answers.
        let _ = system.request(device, triangle, AxisValues(1), Need::OnDemand, OwnerKey(3));
        assert!(system.take_reread().is_empty());
        assert_eq!(system.counts().refused_after_load, 1);
    });
}

/// A package loaded after the loading gives its bytes back too, once nothing waits. Fault seen
/// failing: bytes due at the end of the loading only, kept for good by a package loaded later.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_package_loaded_late_gives_its_bytes_back() {
    on_device(|shaders, device, host| {
        let mut system = system_of(ShaderConfig {
            keep_bytes: Some(false),
            ..config()
        });
        system.mark_loading_done();
        let _ = load(&mut system, device, package_of(shaders));
        assert!(system.packages()[0].held_bytes > 0);
        until_open(&mut system, device, host);
        let _ = system.serve(device);
        assert_eq!(system.packages()[0].held_bytes, 0);
    });
}

/// The neutral matter of a slot is kept while another loaded package holds one too: the one loaded
/// last draws, the one before takes over when it goes. Fault seen failing: one neutral matter per
/// slot, the one before forgotten, the slot left without fallback or the unloading refused.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn another_neutral_matter_takes_over() {
    on_device(|shaders, device, _host| {
        let mut system = system_of(config());
        let neutral = |system: &mut ShaderSystem, name: &str| {
            load(
                system,
                device,
                package_with(shaders, vec![slotted(shaders, name, true)], Vec::new()),
            )
        };
        let first = neutral(&mut system, "test.neutral_first");
        let second = neutral(&mut system, "test.neutral_second");
        let _ = load(
            &mut system,
            device,
            package_with(
                shaders,
                vec![slotted(shaders, "test.drawn", false)],
                Vec::new(),
            ),
        );
        assert_eq!(system.unload_package(second), Ok(()));
        // The first took over: it now holds the fallback of the drawn recipe.
        assert_eq!(
            system.unload_package(first),
            Err(ShaderError::PackageInUse { holders: 1 })
        );
    });
}

/// A creation whose own bytes are kept but whose neutral matter's package gave its bytes back asks
/// that package read again, and falls back meanwhile. Fault seen failing: the creation of the
/// fallback from bytes given back, the main creation failed.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn the_neutral_matter_bytes_are_read_again() {
    on_device(|shaders, device, host| {
        let mut system = system_of(ShaderConfig {
            keep_bytes: Some(false),
            policy: AfterLoadPolicy::Background,
            ..config()
        });
        let neutral = load(
            &mut system,
            device,
            package_with(
                shaders,
                vec![slotted(shaders, "test.neutral", true)],
                Vec::new(),
            ),
        );
        system.mark_loading_done();
        let _ = system.serve(device);
        assert_eq!(system.packages()[0].held_bytes, 0);
        // The package drawn from keeps its bytes: only the neutral matter's are given back.
        let keep = ShaderConfig {
            policy: AfterLoadPolicy::Background,
            ..config()
        };
        assert_eq!(system.configure(keep, true), Ok(()));
        let _ = load(
            &mut system,
            device,
            package_with(
                shaders,
                vec![slotted(shaders, "test.drawn", false)],
                Vec::new(),
            ),
        );
        until_open(&mut system, device, host);
        let Some(drawn) = system.recipe_named("test.drawn") else {
            panic!("the drawn recipe is declared");
        };
        let asked = system.request(device, drawn, AxisValues(0), Need::OnDemand, OwnerKey(4));
        assert_eq!(asked, Err(ShaderError::NotPrepared));
        assert_eq!(system.counts().failed, 0);
        let reread = system.take_reread();
        assert_eq!(reread.len(), 1);
        assert_eq!(reread[0].0, neutral);
    });
}

/// A reading again refused (here, a file changed since its loading) is not asked again at each
/// request, until a setting changes. Fault seen failing: the package read again, refused and
/// counted at every image, without end.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_refused_reading_again_is_not_asked_again() {
    on_device(|shaders, device, host| {
        let config = ShaderConfig {
            keep_bytes: Some(false),
            policy: AfterLoadPolicy::Background,
            ..config()
        };
        let mut system = system_of(config);
        let inventory = || vec![shipped(0, 0, 10), shipped(1, 0, 900)];
        let package = load(
            &mut system,
            device,
            package_with(shaders, test_recipes(shaders), inventory()),
        );
        let Some(triangle) = system.recipe_named("test.triangle") else {
            panic!("the recipe of the triangle is declared");
        };
        assert_eq!(system.prepare_inventory(), 2);
        until_open(&mut system, device, host);
        system.mark_loading_done();
        let ask = |system: &mut ShaderSystem| {
            let _ = system.request(device, triangle, AxisValues(1), Need::OnDemand, OwnerKey(3));
            system.take_reread().len()
        };
        assert_eq!(ask(&mut system), 1);
        // Another package at its path: its hash is not the one loaded.
        let changed = package_with(shaders, test_recipes(shaders), vec![shipped(0, 0, 10)]);
        assert!(
            system
                .restore_bytes(package, reread_package(changed))
                .is_err()
        );
        assert_eq!(ask(&mut system), 0);
        assert_eq!(ask(&mut system), 0);
        assert_eq!(system.configure(config, true), Ok(()));
        assert_eq!(ask(&mut system), 1);
    });
}

/// A creation of the queue of the gate whose neutral matter's package gave its bytes back waits
/// for them, read again, with its place in the gate; once they are back it is created, and the
/// gate opens without a failure. Fault seen failing: the creation failed in the gate, and nothing
/// asked the package read again.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_queued_creation_waits_for_its_neutral_matter() {
    on_device(|shaders, device, host| {
        let mut system = system_of(ShaderConfig {
            keep_bytes: Some(false),
            ..config()
        });
        let neutral_bytes = || {
            package_with(
                shaders,
                vec![slotted(shaders, "test.neutral", true)],
                Vec::new(),
            )
        };
        let neutral = load(&mut system, device, neutral_bytes());
        system.mark_loading_done();
        let _ = system.serve(device);
        assert_eq!(system.packages()[0].held_bytes, 0);
        assert_eq!(system.configure(config(), true), Ok(()));
        let _ = load(
            &mut system,
            device,
            package_with(
                shaders,
                vec![slotted(shaders, "test.drawn", false)],
                vec![shipped(0, 1, 10)],
            ),
        );
        assert_eq!(system.prepare_inventory(), 1);
        let gate = system.load_gate();
        let _ = system.serve(device);
        assert_eq!(system.take_reread(), vec![(neutral, PathBuf::from(PATH))]);
        assert_eq!(gate.failed(), 0);
        assert!(!gate.is_open(), "it waits with its place in the gate");
        assert_eq!(
            system.restore_bytes(neutral, reread_package(neutral_bytes())),
            Ok(())
        );
        until_open(&mut system, device, host);
        assert_eq!(gate.failed(), 0);
        assert_eq!(system.counts().failed, 0);
    });
}

/// Creations parked for bytes read again keep to `shader.prepare.in_flight`: no more leave the
/// queue than it allows while they wait, and once the bytes are back they are created one place at
/// a time; a request parked beside them is not counted in the queue of the gate. Fault seen
/// failing: the whole queue parked at once, then created in one burst past the limit; a request
/// counted as waiting in the gate.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn parked_creations_keep_to_the_limit() {
    on_device(|shaders, device, host| {
        let mut system = system_of(ShaderConfig {
            keep_bytes: Some(false),
            ..config()
        });
        let neutral_bytes = || {
            package_with(
                shaders,
                vec![slotted(shaders, "test.neutral", true)],
                Vec::new(),
            )
        };
        let neutral = load(&mut system, device, neutral_bytes());
        system.mark_loading_done();
        let _ = system.serve(device);
        assert_eq!(system.packages()[0].held_bytes, 0);
        let background = ShaderConfig {
            policy: AfterLoadPolicy::Background,
            ..config()
        };
        assert_eq!(system.configure(background, true), Ok(()));
        let _ = load(
            &mut system,
            device,
            package_with(
                shaders,
                vec![
                    slotted(shaders, "test.first", false),
                    slotted(shaders, "test.second", false),
                ],
                vec![shipped(0, 0, 20), shipped(1, 0, 10)],
            ),
        );
        let Some(first) = system.recipe_named("test.first") else {
            panic!("the recipe drawn first is declared");
        };
        assert_eq!(system.prepare_inventory(), 2);
        let gate = system.load_gate();
        let _ = system.serve(device);
        assert_eq!(system.take_reread(), vec![(neutral, PathBuf::from(PATH))]);
        // One parked, one still in the queue: the limit is one.
        assert_eq!(system.waiting(), (2, 0));
        // The longest first: the first recipe, parked; a request for it parks beside, uncounted.
        let _ = system.request(device, first, AxisValues(0), Need::OnDemand, OwnerKey(4));
        assert_eq!(system.waiting(), (2, 0));
        assert_eq!(
            system.restore_bytes(neutral, reread_package(neutral_bytes())),
            Ok(())
        );
        let _ = system.serve(device);
        let (queued, in_flight) = system.waiting();
        assert_eq!(queued, 1, "the second waits for a place in flight");
        assert!(in_flight >= 1);
        until_open(&mut system, device, host);
        assert_eq!(gate.failed(), 0);
        assert_eq!(system.counts().failed, 0);
    });
}

/// A recipe name loaded already from another package is refused at the loading: a recipe is
/// known by its name. Fault seen failing: two recipes of one name, their captured cases mixed.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_recipe_name_loads_once() {
    on_device(|shaders, device, _host| {
        let mut system = system_of(config());
        let _ = load(&mut system, device, package_of(shaders));
        let Ok(prepared) = prepare_package(Path::new(PATH), package_of(shaders), system.layouts())
        else {
            panic!("the package is prepared");
        };
        assert_eq!(
            system.load_package(device, prepared),
            Err(ShaderError::PackageRefused {
                part: "recipe name loaded already"
            })
        );
        assert_eq!(system.packages().len(), 1);
    });
}
