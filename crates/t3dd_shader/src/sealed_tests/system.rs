//! The sealed tests of the system that need packages verified under the key of the build: the
//! unloading of a package whose creations wait at the gate, the bytes given back once nothing
//! waits and read again for a creation after the gate, the neutral matter another package draws
//! with, and the order of the gate across packages.

use core::num::NonZeroUsize;
use core::sync::atomic::{AtomicBool, Ordering};
use core::time::Duration;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use t3dd_base::test_support::{Lift, TEST_WAIT_LIMIT, allocations_of, held_until, until_within};
use t3dd_command::{JobPriority, JobStep};
use t3dd_gpu::{GpuDevice, PipelineId};
use t3dd_module::ServiceContext;
use t3dd_module::test_support::types_of;
use t3dd_shader_package::format::{CullRecord, DrawSlot, InventoryEntry, Reach, Recipe};
use t3dd_tasks::{JobSpawner, JobTraits, SteppedJob, TaskContext};

use super::TestShaders;
use super::load::{
    gpu_host_with, package_of, package_value, package_with, same_triangle, serve, shipped,
    test_recipes, written,
};
use crate::error::ShaderError;
use crate::order::PrepareOrder;
use crate::recipe::{AxisValues, Need, PackageId, PipelineQuality, RecipeId, owner_key};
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

/// The package of the test recipes whose inventory holds the triangle's variant 0 alone.
pub(super) fn one_shipped(shaders: &TestShaders) -> t3dd_shader_package::PackageBytes {
    package_with(shaders, test_recipes(shaders), vec![shipped(0, 0, 10)])
}

/// The package of the test recipes with an empty inventory.
pub(super) fn none_shipped(shaders: &TestShaders) -> t3dd_shader_package::PackageBytes {
    package_with(shaders, test_recipes(shaders), Vec::new())
}

/// Loads `bytes` into `system`: the recipe of the triangle they declare.
pub(super) fn loaded_triangle(
    system: &mut ShaderSystem,
    device: &GpuDevice,
    bytes: t3dd_shader_package::PackageBytes,
) -> RecipeId {
    let _ = load(system, device, bytes);
    triangle_of(system)
}

/// Loads `bytes` into `system`, then prepares its inventory and serves until the gate opens: the
/// recipe of the triangle they declare.
pub(super) fn opened_triangle(
    system: &mut ShaderSystem,
    device: &GpuDevice,
    host: &mut dyn FnMut(),
    bytes: t3dd_shader_package::PackageBytes,
) -> RecipeId {
    let triangle = loaded_triangle(system, device, bytes);
    let _ = system.prepare_inventory();
    until_open(system, device, host);
    triangle
}

/// The recipe of the triangle declared by a package loaded into `system`.
#[track_caller]
pub(super) fn triangle_of(system: &ShaderSystem) -> RecipeId {
    recipe_of(system, "test.triangle")
}

/// The recipe of the kernel declared by a package loaded into `system`.
#[track_caller]
pub(super) fn kernel_of(system: &ShaderSystem) -> RecipeId {
    recipe_of(system, "test.kernel")
}

/// The recipe `name` declared by a package loaded into `system`; a failure of the test, said,
/// when it is not declared.
#[track_caller]
fn recipe_of(system: &ShaderSystem, name: &str) -> RecipeId {
    match system.recipe_named(name) {
        Some(recipe) => recipe,
        None => panic!("the recipe {name} is declared"),
    }
}

/// The package of the one drawn recipe of the tests, its inventory empty.
fn drawn_shipped(shaders: &TestShaders) -> t3dd_shader_package::PackageBytes {
    package_with(
        shaders,
        vec![slotted(shaders, "test.drawn", false)],
        Vec::new(),
    )
}

/// Runs `test` on the device the module `gpu` opens on the reference backend, with a point of
/// service of the host to call; skipped, said, without the sealed test shaders.
pub(super) fn on_device(test: impl FnOnce(&TestShaders, &GpuDevice, &mut dyn FnMut())) {
    on_device_with(Vec::new(), test);
}

/// `on_device`, the module `gpu` reading `extra` too.
pub(super) fn on_device_with(
    extra: Vec<Box<dyn t3dd_settings::SettingSetValue>>,
    test: impl FnOnce(&TestShaders, &GpuDevice, &mut dyn FnMut()),
) {
    on_device_spawning(extra, |shaders, device, host, _spawner| {
        test(shaders, device, host);
    });
}

/// `on_device_with`, the test given what starts a job on the one worker of service, which makes
/// the creations.
pub(super) fn on_device_spawning(
    extra: Vec<Box<dyn t3dd_settings::SettingSetValue>>,
    test: impl FnOnce(&TestShaders, &GpuDevice, &mut dyn FnMut(), &JobSpawner),
) {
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
    let mut host = gpu_host_with(&scheduler, extra);
    let Ok(mut world) = t3dd_ecs::test_support::test_world(types_of(&host)) else {
        panic!("the world of the test");
    };
    let mut ctx = ServiceContext::main(&mut world);
    serve(&mut host, &mut ctx);
    let Some(device) = t3dd_gpu::module_device(ctx.world).and_then(|device| device.upgrade())
    else {
        panic!("the module gpu opened its device");
    };
    test(
        &shaders,
        &device,
        &mut || serve(&mut host, &mut ctx),
        &scheduler.job_spawner(),
    );
    drop(host);
    scheduler.stop();
}

/// The one worker of service of a test, which makes the creations, kept from them once `hold` is
/// called, until `go` is raised: a creation asked meanwhile stays pending.
#[derive(Clone, Default)]
pub(super) struct HeldWorker {
    held: Arc<AtomicBool>,
    go: Arc<AtomicBool>,
}

impl HeldWorker {
    /// What lets the worker go once dropped, the test failed or not.
    pub(super) fn let_go(&self) -> Lift<'_> {
        Lift::releasing(&self.go)
    }

    /// Holds the worker, and waits until it is.
    pub(super) fn hold(&self, spawner: &JobSpawner) {
        let posted = spawner.spawn_job(
            Box::new(self.clone()),
            JobTraits {
                priority: JobPriority::Normal,
                blocking: true,
                indivisible: false,
                preparation: false,
            },
        );
        assert!(posted.is_ok(), "the holder is posted: {posted:?}");
        let held = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            self.held.load(Ordering::Acquire)
        });
        assert!(held, "the worker of service takes the holder");
    }
}

impl SteppedJob for HeldWorker {
    fn step(&mut self, _ctx: &TaskContext<'_>) -> JobStep {
        self.held.store(true, Ordering::Release);
        held_until(&self.go);
        JobStep::Done
    }
}

/// Waits until the layer has no creation pending.
fn until_none_pending(device: &GpuDevice) {
    let ended = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
        device.pipeline_counts().pending == 0
    });
    assert!(ended, "the creation asked ends");
}

/// When the first creation handed to the layer ends, beside the point of service that asks it.
#[derive(Clone, Copy, Debug)]
enum FirstEnd {
    /// Before its state is first read, within its asking.
    WithinItsAsking,
    /// After that point of service, its end never read.
    Unread,
    /// Never before the unloading.
    Never,
}

/// Serves `system` and the host until the gate is open.
pub(super) fn until_open(system: &mut ShaderSystem, device: &GpuDevice, host: &mut dyn FnMut()) {
    let gate = system.gate();
    let opened = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
        host();
        let _ = system.serve(device, &[], true);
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
    on_device_spawning(Vec::new(), |shaders, device, host, spawner| {
        let worker = HeldWorker::default();
        let let_go = worker.let_go();
        let mut system = system_of(config());
        let package = load(&mut system, device, package_of(shaders));
        assert_eq!(system.prepare_inventory(), 3);
        let gate = system.gate();
        // The first creation in flight until the package is unloaded, its worker held.
        worker.hold(spawner);
        let _ = system.serve(device, &[], true);
        assert_eq!(system.waiting(), (2, 1));
        system.pause(true);
        let counted = allocations_of!(|| {
            let _ = system.serve(device, &[], true);
        });
        assert_eq!(counted, 0);
        assert_eq!(system.unload_package(package), Ok(()));
        assert_eq!(system.waiting(), (0, 0));
        assert!(gate.is_open());
        assert_eq!(gate.failed(), 0);
        drop(let_go);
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
        let _ = system.serve(device, &[], true);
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
        let triangle = triangle_of(&system);
        assert_eq!(system.prepare_inventory(), 2);
        until_open(&mut system, device, host);
        system.mark_loading_done();
        assert_eq!(system.packages()[0].held_bytes, 0);
        let Ok(fallback) = system.request(
            device,
            triangle,
            AxisValues(1),
            Need::OnDemand,
            owner_key(3),
        ) else {
            panic!("the late creation falls back");
        };
        assert_eq!(fallback.quality, PipelineQuality::Branching);
        let reread = system.take_reread();
        assert_eq!(reread, vec![(package, PathBuf::from(PATH))]);
        // Asked again while it is read: not read twice.
        let _ = system.request(
            device,
            triangle,
            AxisValues(1),
            Need::OnDemand,
            owner_key(3),
        );
        assert!(system.take_reread().is_empty());
        assert_eq!(
            system.restore_bytes(package, reread_package(bytes())),
            Ok(())
        );
        let Ok(created) = system.request(
            device,
            triangle,
            AxisValues(1),
            Need::OnDemand,
            owner_key(3),
        ) else {
            panic!("the late creation is made from the bytes read again");
        };
        assert_eq!(created.quality, PipelineQuality::Specialized);
        assert_eq!(system.counts().created, 3);
        // Given back again once the creation that waited for them is out. Fault seen failing:
        // the bytes read again kept for good, against `keep_bytes`.
        let ended = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            host();
            let _ = system.serve(device, &[], true);
            system.waiting() == (0, 0)
        });
        assert!(ended);
        let _ = system.serve(device, &[], true);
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
        let drawn = load(&mut system, device, drawn_shipped(shaders));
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
        let triangle = loaded_triangle(&mut system, device, bytes);
        assert_eq!(system.prepare_inventory(), 2);
        until_open(&mut system, device, host);
        system.mark_loading_done();
        assert_eq!(system.packages()[0].held_bytes, 0);
        // A variant declared and not made: the policy refuses it, its fallback answers.
        let _ = system.request(
            device,
            triangle,
            AxisValues(1),
            Need::OnDemand,
            owner_key(3),
        );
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
        let _ = system.serve(device, &[], true);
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
        let _ = load(&mut system, device, drawn_shipped(shaders));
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
        let _ = system.serve(device, &[], true);
        assert_eq!(system.packages()[0].held_bytes, 0);
        // The package drawn from keeps its bytes: only the neutral matter's are given back.
        let keep = ShaderConfig {
            policy: AfterLoadPolicy::Background,
            ..config()
        };
        assert_eq!(system.configure(keep, true), Ok(()));
        let _ = load(&mut system, device, drawn_shipped(shaders));
        until_open(&mut system, device, host);
        let drawn = recipe_of(&system, "test.drawn");
        let asked = system.request(device, drawn, AxisValues(0), Need::OnDemand, owner_key(4));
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
        let triangle = triangle_of(&system);
        assert_eq!(system.prepare_inventory(), 2);
        until_open(&mut system, device, host);
        system.mark_loading_done();
        let ask = |system: &mut ShaderSystem| {
            let _ = system.request(
                device,
                triangle,
                AxisValues(1),
                Need::OnDemand,
                owner_key(3),
            );
            system.take_reread().len()
        };
        assert_eq!(ask(&mut system), 1);
        // Another package at its path: its hash is not the one loaded.
        let changed = one_shipped(shaders);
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

/// After the loading, a creation `shader.prepare.run` queued whose neutral matter's package gave
/// its bytes back waits for them, read again, at the head of its queue, outside the gate; once they
/// are back it is created, and the gate never closes. Fault seen failing: the creation failed, and
/// nothing asked the package read again.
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
        let _ = system.serve(device, &[], true);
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
        let gate = system.gate();
        let _ = system.serve(device, &[], true);
        assert_eq!(system.take_reread(), vec![(neutral, PathBuf::from(PATH))]);
        // After the loading it waits outside the gate, in its queue.
        assert_eq!(system.waiting(), (1, 0));
        assert_eq!(system.counts().created, 0);
        assert_eq!(
            system.restore_bytes(neutral, reread_package(neutral_bytes())),
            Ok(())
        );
        let settled = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            host();
            let _ = system.serve(device, &[], true);
            system.waiting() == (0, 0)
        });
        assert!(settled);
        assert_eq!((gate.closings(), gate.failed()), (0, 0));
        assert_eq!(system.counts().failed, 0);
        assert_eq!(
            system.counts().ready,
            2,
            "the neutral matter and the drawn variant"
        );
    });
}

/// After the loading, creations queued by `shader.prepare.run` that wait for bytes read again keep
/// to `shader.prepare.in_flight`: none leaves its queue while they wait, and once the bytes are
/// back they are created one place at a time; a request parked beside them waits on its own,
/// uncounted in the queue. Fault seen failing: the whole queue created in one burst past the
/// limit.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn parked_creations_keep_to_the_limit() {
    on_device_spawning(Vec::new(), |shaders, device, host, spawner| {
        let worker = HeldWorker::default();
        let let_go = worker.let_go();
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
        let _ = system.serve(device, &[], true);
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
        let gate = system.gate();
        let _ = system.serve(device, &[], true);
        assert_eq!(system.take_reread(), vec![(neutral, PathBuf::from(PATH))]);
        // One parked, one still in the queue: the limit is one.
        assert_eq!(system.waiting(), (2, 0));
        // The longest first: the first recipe, parked; a request for it parks beside, uncounted.
        let _ = system.request(device, first, AxisValues(0), Need::OnDemand, owner_key(4));
        assert_eq!(system.waiting(), (2, 0));
        assert_eq!(
            system.restore_bytes(neutral, reread_package(neutral_bytes())),
            Ok(())
        );
        // The first creation in flight while it is counted, its worker held.
        worker.hold(spawner);
        let _ = system.serve(device, &[], true);
        let (_, in_flight) = system.waiting();
        assert_eq!(in_flight, 1, "one place in flight, the others wait");
        drop(let_go);
        let settled = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            host();
            let _ = system.serve(device, &[], true);
            let (_, in_flight) = system.waiting();
            assert!(in_flight <= 1, "never past the limit");
            system.waiting() == (0, 0)
        });
        assert!(settled);
        assert_eq!((gate.closings(), gate.failed()), (0, 0));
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

/// A page of `shader.pipeline.list` resumes at the number of creation its cursor names: the
/// pipelines of a package unloaded between two pages shift none of those after them. Fault seen
/// failing: a cursor that was a rank among the pipelines made, so that the pipelines of the other
/// package, moved down by the unloading, were never listed.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_page_of_the_list_survives_an_unloading() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        let first = load(&mut system, device, package_of(shaders));
        // The triangle again, under another name and another fixed state: its own pipelines.
        let mut other = test_recipes(shaders);
        other.truncate(1);
        other[0].name.push_str(".culled");
        other[0].fixed.cull = CullRecord::Back;
        let _ = load(
            &mut system,
            device,
            package_with(shaders, other, vec![shipped(0, 0, 10), shipped(0, 1, 10)]),
        );
        assert_eq!(system.prepare_inventory(), 5);
        until_open(&mut system, device, host);
        let numbers: Vec<u64> = system.pipelines_from(0).map(|(serial, _)| serial).collect();
        assert_eq!(numbers, vec![1, 2, 3, 4, 5]);
        // A first page of two: its cursor, the number of the third.
        let Some((cursor, _)) = system.pipelines_from(0).nth(2) else {
            panic!("a third pipeline");
        };
        let of_first: Vec<_> = system
            .recipes()
            .iter()
            .filter(|line| line.package == first)
            .map(|line| line.id)
            .collect();
        let kept: Vec<u64> = system
            .pipelines_from(0)
            .filter(|(_, line)| !of_first.contains(&line.recipe))
            .map(|(serial, _)| serial)
            .collect();
        assert_eq!(system.unload_package(first), Ok(()));
        let after: Vec<u64> = system
            .pipelines_from(cursor)
            .map(|(serial, _)| serial)
            .collect();
        let expected: Vec<u64> = kept
            .into_iter()
            .filter(|serial| *serial >= cursor)
            .collect();
        assert!(!expected.is_empty());
        assert_eq!(after, expected);
    });
}

/// A creation that counts in the gate and finds its pipeline made already and failed outside the
/// gate counts that failure: by a variant whose key folds to it, and by a request of the same
/// variant. Fault seen failing: the gate opened with no failure, the pipeline it waited for
/// failed.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn the_gate_sees_a_failure_made_before_it() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        let package = failing_package(shaders, twin_triangles(shaders), Vec::new());
        let triangle = loaded_triangle(&mut system, device, package);
        let gate = system.gate();
        let _ = failed_outside_gate(&mut system, device, host, triangle);
        assert_eq!((gate.pending(), gate.failed()), (0, 0));
        // The other value folds to the failed pipeline: the gate counts its failure once.
        let shared = system.request(device, triangle, AxisValues(1), Need::ForLoad, owner_key(2));
        assert!(shared.is_ok(), "{shared:?}");
        assert_eq!(system.counts().deduplicated, 1);
        assert_eq!((gate.pending(), gate.failed()), (0, 1));
        // Asked again for the loading, the same failure is not counted twice.
        let again = system.request(device, triangle, AxisValues(0), Need::ForLoad, owner_key(3));
        assert!(again.is_ok(), "{again:?}");
        assert_eq!((gate.pending(), gate.failed()), (0, 1));
        assert_eq!(gate.closings(), 1);
    });
}

/// A request of the same variant made already outside the gate and failed, asked for the loading,
/// counts its failure in the gate. Fault seen failing: the gate open with no failure.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_request_for_the_loading_sees_a_failure_made_before() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        let package = failing_none_shipped(shaders);
        let triangle = loaded_triangle(&mut system, device, package);
        let gate = system.gate();
        let _ = failed_outside_gate(&mut system, device, host, triangle);
        assert_eq!(gate.failed(), 0);
        let again = system.request(device, triangle, AxisValues(0), Need::ForLoad, owner_key(2));
        assert!(again.is_ok(), "{again:?}");
        assert_eq!((gate.pending(), gate.failed()), (0, 1));
    });
}

/// Per need, the pipelines asked are those asked of the layer: once nothing is pending, each is
/// ready or failed, a variant that shares a pipeline by its folded key and a request answered by a
/// pipeline made counting none. Fault seen failing: two asked for one ready, each entry of the
/// queue and each request counted.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn the_needs_count_the_pipelines_asked_of_the_layer() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        let twins = twin_triangles(shaders);
        let inventory = vec![shipped(0, 0, 10), shipped(0, 1, 10), shipped(1, 0, 10)];
        let triangle =
            loaded_triangle(&mut system, device, package_with(shaders, twins, inventory));
        assert_eq!(system.prepare_inventory(), 3);
        until_open(&mut system, device, host);
        let asked = system.request(
            device,
            triangle,
            AxisValues(1),
            Need::OnDemand,
            owner_key(1),
        );
        assert!(asked.is_ok(), "{asked:?}");
        let counts = system.counts();
        assert_eq!((counts.created, counts.deduplicated), (2, 1));
        let for_load = counts.per_need[Need::ForLoad.rank()];
        assert_eq!(
            (for_load.requested, for_load.ready, for_load.failed),
            (2, 2, 0)
        );
        assert_eq!(counts.per_need[Need::OnDemand.rank()].requested, 0);
    });
}

/// The recipes by their names, built once for a list of the cases captured, give each live recipe
/// under its name, and none of a package unloaded. Fault seen failing: a name kept for a recipe
/// gone.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn the_recipes_are_found_by_their_names() {
    on_device(|shaders, device, _host| {
        let mut system = system_of(config());
        let package = load(&mut system, device, package_of(shaders));
        let by_name = system.recipes_by_name();
        assert_eq!(by_name.len(), 2);
        for name in ["test.triangle", "test.kernel"] {
            let Ok(id) = t3dd_collections::intern(name) else {
                panic!("a name interned");
            };
            assert_eq!(by_name.get(&id).copied(), system.recipe_named(name));
        }
        assert_eq!(system.unload_package(package), Ok(()));
        assert!(system.recipes_by_name().is_empty());
    });
}

/// The package of the test recipes with an empty inventory, whose creations the layer refuses.
pub(super) fn failing_none_shipped(shaders: &TestShaders) -> t3dd_shader_package::PackageBytes {
    failing_package(shaders, test_recipes(shaders), Vec::new())
}

/// A package of `recipes` and `inventory` whose creations the layer refuses: more pushed bytes
/// than any device carries.
fn failing_package(
    shaders: &TestShaders,
    recipes: Vec<Recipe>,
    inventory: Vec<InventoryEntry>,
) -> t3dd_shader_package::PackageBytes {
    let mut package = package_value(shaders, recipes, inventory);
    package.interfaces[0].push_bytes = u32::MAX;
    written(&package)
}

/// The recipes of the test shaders, the two variants of the triangle folded to one key.
pub(super) fn twin_triangles(shaders: &TestShaders) -> Vec<Recipe> {
    let mut recipes = test_recipes(shaders);
    recipes[0].variants = vec![same_triangle(shaders, 0), same_triangle(shaders, 1)];
    recipes
}

/// The value 0 of `recipe` asked outside the gate, served until its creation failed: its pipeline.
fn failed_outside_gate(
    system: &mut ShaderSystem,
    device: &GpuDevice,
    host: &mut dyn FnMut(),
    recipe: RecipeId,
) -> PipelineId {
    let Ok(asked) = system.request(device, recipe, AxisValues(0), Need::OnDemand, owner_key(1))
    else {
        panic!("the recipe is asked");
    };
    let failed = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
        host();
        let _ = system.serve(device, &[], true);
        system.counts().failed == 1
    });
    assert!(failed, "the creation fails");
    asked.pipeline
}

/// After the loading, a run and a request of one variant that wait for the bytes of its neutral
/// matter, in either order, make one pipeline, outside the gate: the gate never closes again, and
/// the failure of that pipeline is counted once, by the module. Fault seen failing: two creations
/// of one variant; the gate closed again after the loading.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_run_and_a_request_after_the_loading_make_one_pipeline() {
    on_device(|shaders, device, host| {
        for queue_first in [false, true] {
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
            let _ = system.serve(device, &[], true);
            assert_eq!(system.packages()[0].held_bytes, 0);
            // A creation after the loading may now be asked; the bytes of the next package stay.
            let late = ShaderConfig {
                policy: AfterLoadPolicy::Background,
                ..config()
            };
            assert_eq!(system.configure(late, true), Ok(()));
            // The drawn recipe, whose creations the layer refuses.
            let drawn = failing_package(
                shaders,
                vec![slotted(shaders, "test.drawn", false)],
                vec![shipped(0, 0, 10)],
            );
            let _ = load(&mut system, device, drawn);
            let recipe = recipe_of(&system, "test.drawn");
            let gate = system.gate();
            let request = |system: &mut ShaderSystem| {
                let _ = system.request(device, recipe, AxisValues(0), Need::OnDemand, owner_key(1));
            };
            if !queue_first {
                request(&mut system);
            }
            assert_eq!(system.prepare_inventory(), 1);
            let _ = system.serve(device, &[], true);
            if queue_first {
                request(&mut system);
            }
            assert_eq!(system.take_reread(), vec![(neutral, PathBuf::from(PATH))]);
            assert_eq!(
                system.restore_bytes(neutral, reread_package(neutral_bytes())),
                Ok(())
            );
            let settled = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
                host();
                let _ = system.serve(device, &[], true);
                system.waiting() == (0, 0)
            });
            assert!(settled);
            let counts = system.counts();
            // The neutral matter and the drawn variant, each created once.
            assert_eq!(
                (counts.created, counts.failed),
                (2, 1),
                "queue first: {queue_first}"
            );
            assert_eq!((gate.closings(), gate.failed()), (0, 0));
        }
    });
}

/// After the loading, a request for the loading enters nothing in the gate: neither a pipeline it
/// creates nor one made already and pending. Fault seen failing: the gate closed again after the
/// loading by a request.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn nothing_enters_the_gate_after_the_loading() {
    on_device(|shaders, device, _host| {
        let background = ShaderConfig {
            policy: AfterLoadPolicy::Background,
            ..config()
        };
        let mut system = system_of(background);
        let triangle = loaded_triangle(&mut system, device, package_of(shaders));
        system.mark_loading_done();
        assert_eq!(system.configure(background, true), Ok(()));
        let gate = system.gate();
        for (values, need) in [(0, Need::OnDemand), (0, Need::ForLoad), (1, Need::ForLoad)] {
            let asked = system.request(device, triangle, AxisValues(values), need, owner_key(1));
            assert!(asked.is_ok(), "{asked:?}");
        }
        assert_eq!(system.counts().created, 2);
        assert_eq!((gate.pending(), gate.closings()), (0, 0));
    });
}

/// One pipeline that two variants share by their folded key counts one failure in the gate,
/// whether the second variant takes it while it is pending or once it failed. Fault seen failing:
/// two failures for one pipeline, its own end and the place given back by the second variant.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_shared_pipeline_fails_once_in_the_gate() {
    on_device(|shaders, device, host| {
        // The variant 0 the longest, made and failed before the variant 1 is taken; then the
        // variant 1 the longest, which takes the variant 0 while it is pending.
        for (zero, one) in [(20, 10), (10, 20)] {
            let mut system = system_of(config());
            let inventory = vec![shipped(0, 0, zero), shipped(0, 1, one)];
            let _ = load(
                &mut system,
                device,
                failing_package(shaders, twin_triangles(shaders), inventory),
            );
            assert_eq!(system.prepare_inventory(), 2);
            let gate = system.gate();
            until_open(&mut system, device, host);
            let counts = system.counts();
            assert_eq!(
                (counts.created, counts.deduplicated, counts.failed),
                (1, 1, 1)
            );
            assert_eq!(gate.failed(), 1, "lengths {zero} and {one}");
        }
    });
}

/// A compiled shape admitted during the loading whose pipeline failed outside the gate counts that
/// failure in the gate. Fault seen failing: only a pending pipeline entered, the failure unseen.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_shape_admitted_sees_a_failure_made_before() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        let package = failing_none_shipped(shaders);
        let triangle = loaded_triangle(&mut system, device, package);
        let pipeline = failed_outside_gate(&mut system, device, host, triangle);
        let gate = system.gate();
        assert_eq!(gate.failed(), 0);
        assert_eq!(
            system.admit_shape(device.id(), &[pipeline], owner_key(2)),
            Ok(())
        );
        assert_eq!((gate.pending(), gate.failed()), (0, 1));
    });
}

/// A package unloaded while a creation of the gate is pending leaves the count of the pipelines
/// asked equal to those ready plus those failed, under every need, whenever the first creation
/// ends: within its asking (its place in flight is free at once, and the same point of service
/// hands the triangle with its variant with branches), after it but unread, or not at all. Fault
/// seen failing: the pipeline forgotten still counted as asked, its end never read; and, by the
/// first order, a test that took the first creation for one always in flight.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn an_unloading_keeps_asked_equal_to_ended() {
    for (first_end, waiting, asked, ready) in [
        (FirstEnd::WithinItsAsking, (0, 2), 3, 1),
        (FirstEnd::Unread, (2, 1), 1, 0),
        (FirstEnd::Never, (2, 1), 1, 0),
    ] {
        on_device_spawning(Vec::new(), |shaders, device, _host, spawner| {
            let worker = HeldWorker::default();
            let _let_go = worker.let_go();
            let mut system = system_of(config());
            let package = load(&mut system, device, package_of(shaders));
            assert_eq!(system.prepare_inventory(), 3);
            match first_end {
                FirstEnd::WithinItsAsking => {
                    let (worker, spawner) = (worker.clone(), spawner.clone());
                    let mut first = true;
                    system.run_after_asked(Box::new(move |device| {
                        // The first ends before it is read; the worker makes none of the others.
                        if core::mem::take(&mut first) {
                            until_none_pending(device);
                            worker.hold(&spawner);
                        }
                    }));
                }
                // Held while it is asked, so that the point of service never reads its end.
                FirstEnd::Unread | FirstEnd::Never => worker.hold(spawner),
            }
            let _ = system.serve(device, &[], true);
            if matches!(first_end, FirstEnd::Unread) {
                worker.go.store(true, Ordering::Release);
                until_none_pending(device);
            }
            assert_eq!(system.waiting(), waiting, "{first_end:?}");
            let counted = system.counts().per_need[Need::ForLoad.rank()];
            assert_eq!(
                (counted.requested, counted.ready, counted.failed),
                (asked, ready, 0),
                "{first_end:?}"
            );
            assert_eq!(system.unload_package(package), Ok(()));
            for need in Need::ALL {
                let counted = system.counts().per_need[need.rank()];
                assert_eq!(
                    counted.requested,
                    counted.ready + counted.failed,
                    "{first_end:?}, {need:?}"
                );
            }
        });
    }
}

/// After the loading, with the pause on, a request for the loading is outside the gate and waits
/// for the resumption like any other: nothing is created until then. Fault seen failing: every
/// request for the loading exempted from the pause, created while paused.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn the_pause_holds_a_request_for_the_loading_after_it() {
    on_device(|shaders, device, host| {
        let mut system = system_of(ShaderConfig {
            policy: AfterLoadPolicy::Background,
            ..config()
        });
        let triangle = loaded_triangle(&mut system, device, one_shipped(shaders));
        assert_eq!(system.prepare_inventory(), 1);
        until_open(&mut system, device, host);
        system.mark_loading_done();
        system.pause(true);
        let created = system.counts().created;
        let asked = system.request(device, triangle, AxisValues(1), Need::ForLoad, owner_key(2));
        assert!(asked.is_ok(), "{asked:?}");
        let _ = system.serve(device, &[], true);
        assert_eq!(
            system.counts().created,
            created,
            "nothing created while paused"
        );
        system.pause(false);
        let _ = system.serve(device, &[], true);
        assert_eq!(
            system.counts().created,
            created + 1,
            "created at the resumption"
        );
        assert!(system.gate().is_open());
    });
}

/// A neutral matter loaded after the loading and never made hides nothing: the table and a
/// request take the last neutral matter of the slot that is made. Fault seen failing: the last
/// one loaded taken whether made or not, the drawn recipe left without its neutral fallback.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_late_neutral_matter_never_made_hides_nothing() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        let _ = load(
            &mut system,
            device,
            package_with(
                shaders,
                vec![slotted(shaders, "test.neutral_made", true)],
                vec![shipped(0, 0, 10)],
            ),
        );
        assert_eq!(system.prepare_inventory(), 1);
        until_open(&mut system, device, host);
        system.mark_loading_done();
        let Some(made) = system.recipe_named("test.neutral_made") else {
            panic!("the first neutral matter is declared");
        };
        let Ok(made) = system.request(device, made, AxisValues(0), Need::OnDemand, owner_key(1))
        else {
            panic!("the first neutral matter is made");
        };
        // A second neutral matter of the same slot, and the drawn recipe, after the loading:
        // nothing of them is created (policy `never`).
        let _ = load(
            &mut system,
            device,
            package_with(
                shaders,
                vec![
                    slotted(shaders, "test.neutral_late", true),
                    slotted(shaders, "test.drawn", false),
                ],
                Vec::new(),
            ),
        );
        let drawn = recipe_of(&system, "test.drawn");
        let (builder, fallback, capture, _) = system.table_builder();
        let table = builder.build(fallback, capture, system.unforeseen_queue());
        let Some(resolved) = table.get(drawn, AxisValues(0)) else {
            panic!("the drawn recipe falls back to the neutral matter made");
        };
        assert_eq!(
            (resolved.pipeline, resolved.quality),
            (made.pipeline, PipelineQuality::Neutral)
        );
        let Ok(asked) = system.request(device, drawn, AxisValues(0), Need::OnDemand, owner_key(2))
        else {
            panic!("a request falls back to the neutral matter made");
        };
        assert_eq!(
            (asked.pipeline, asked.quality),
            (made.pipeline, PipelineQuality::Neutral)
        );
    });
}

/// The gate of a shipped game creates no entry kept for development; that of a host of development
/// creates them too. Fault: the reach of an entry not read, the shipped game creates all three.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn the_gate_of_a_shipped_game_leaves_out_development() {
    on_device(|shaders, device, host| {
        let kept = |recipe, values| InventoryEntry {
            reach: Reach::DevelopmentOnly,
            ..shipped(recipe, values, 10)
        };
        for (development, prepared) in [(false, 1), (true, 3)] {
            let mut system = system_of(ShaderConfig {
                development,
                ..config()
            });
            let inventory = vec![shipped(0, 0, 10), kept(0, 1), kept(1, 0)];
            let package = package_with(shaders, test_recipes(shaders), inventory);
            let _ = load(&mut system, device, package);
            assert_eq!(system.prepare_inventory(), prepared, "{development}");
            until_open(&mut system, device, host);
            assert_eq!(system.counts().ready, u64::from(prepared), "{development}");
        }
    });
}

/// In a host of development, `shader.prepare.run` after the loading queues outside the gate: the
/// gate never closes again, the pause holds the creations, and they are made at the resumption.
/// Fault seen failing: the gate closed again after the loading, its creations going on through
/// the pause, and the late gate said.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_run_after_the_loading_stays_outside_the_gate() {
    on_device(|shaders, device, host| {
        let mut system = system_of(ShaderConfig {
            development: true,
            ..config()
        });
        let _ = load(&mut system, device, package_of(shaders));
        system.mark_loading_done();
        let gate = system.gate();
        system.pause(true);
        assert_eq!(system.prepare_run(), Ok(3));
        assert_eq!((gate.pending(), gate.closings()), (0, 0));
        host();
        let _ = system.serve(device, &[], true);
        assert_eq!(system.counts().created, 0, "held by the pause");
        assert_eq!(system.waiting(), (3, 0));
        system.pause(false);
        let settled = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            host();
            let _ = system.serve(device, &[], true);
            system.waiting() == (0, 0)
        });
        assert!(settled);
        assert_eq!(system.counts().ready, 3);
        assert_eq!((gate.pending(), gate.closings()), (0, 0));
    });
}

/// The neutral matter served is the last ready one of its slot: a later one that failed never
/// hides it. Fault seen failing: the last made taken, failed, the drawn recipe left without its
/// neutral fallback.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_failed_neutral_matter_hides_nothing() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        let _ = load(
            &mut system,
            device,
            package_with(
                shaders,
                vec![slotted(shaders, "test.neutral_ready", true)],
                vec![shipped(0, 0, 10)],
            ),
        );
        // A later neutral matter of the same slot, whose creation the layer refuses.
        let _ = load(
            &mut system,
            device,
            failing_package(
                shaders,
                vec![slotted(shaders, "test.neutral_failed", true)],
                vec![shipped(0, 0, 10)],
            ),
        );
        let _ = load(&mut system, device, drawn_shipped(shaders));
        assert_eq!(system.prepare_inventory(), 2);
        until_open(&mut system, device, host);
        assert_eq!(system.counts().failed, 1);
        let (Some(ready), Some(drawn)) = (
            system.recipe_named("test.neutral_ready"),
            system.recipe_named("test.drawn"),
        ) else {
            panic!("the recipes are declared");
        };
        let Ok(ready) = system.request(device, ready, AxisValues(0), Need::OnDemand, owner_key(1))
        else {
            panic!("the first neutral matter is made");
        };
        let (builder, fallback, capture, _) = system.table_builder();
        let table = builder.build(fallback, capture, system.unforeseen_queue());
        let Some(resolved) = table.get(drawn, AxisValues(0)) else {
            panic!("the drawn recipe falls back to the neutral matter ready");
        };
        assert_eq!(
            (resolved.pipeline, resolved.quality),
            (ready.pipeline, PipelineQuality::Neutral)
        );
    });
}

/// After the loading, `shader.prepare.run` queues the entries of a package whose bytes were given
/// back too, asks them read again, and creates them, asked ahead; one whose reading again is
/// refused is let go and counted. Fault seen failing: `queued: 0` answered in silence; the
/// creations counted for the loading.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_run_after_the_loading_reads_its_bytes_again() {
    on_device(|shaders, device, host| {
        for refused in [false, true] {
            let config = ShaderConfig {
                keep_bytes: Some(false),
                development: true,
                ..config()
            };
            let mut system = system_of(config);
            let bytes = || package_of(shaders);
            let package = load(&mut system, device, bytes());
            system.mark_loading_done();
            let _ = system.serve(device, &[], true);
            assert_eq!(system.packages()[0].held_bytes, 0);
            assert_eq!(system.prepare_run(), Ok(3));
            let _ = system.serve(device, &[], true);
            assert_eq!(system.take_reread(), vec![(package, PathBuf::from(PATH))]);
            let back = if refused {
                // Another package at its path: its hash is not the one loaded.
                one_shipped(shaders)
            } else {
                bytes()
            };
            let restored = system.restore_bytes(package, reread_package(back));
            assert_eq!(restored.is_err(), refused);
            let settled = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
                host();
                let _ = system.serve(device, &[], true);
                system.waiting() == (0, 0)
            });
            assert!(settled);
            let counts = system.counts();
            if refused {
                assert_eq!((counts.created, counts.later_dropped), (0, 3));
            } else {
                assert_eq!((counts.ready, counts.later_dropped), (3, 0));
                let ahead = counts.per_need[Need::Ahead.rank()];
                assert_eq!((ahead.requested, ahead.ready), (3, 3));
                assert_eq!(counts.per_need[Need::ForLoad.rank()].requested, 0);
            }
            assert_eq!(system.gate().closings(), 0);
        }
    });
}

/// An entry of a queue whose fallbacks are still to create waits until all fit in the places in
/// flight: never more created at once than `shader.prepare.in_flight` allows, once something is in
/// flight. Fault seen failing: the entry and its two fallbacks handed beside another creation,
/// four in flight under a limit of two.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn the_fallbacks_count_against_the_limit() {
    on_device_spawning(Vec::new(), |shaders, device, host, spawner| {
        let worker = HeldWorker::default();
        let let_go = worker.let_go();
        let mut system = system_of(ShaderConfig {
            in_flight: 2,
            ..config()
        });
        let Some(kernel) = test_recipes(shaders).into_iter().nth(1) else {
            panic!("the kernel of the test");
        };
        let _ = load(
            &mut system,
            device,
            package_with(
                shaders,
                vec![
                    slotted(shaders, "test.neutral", true),
                    slotted(shaders, "test.drawn", false),
                    kernel,
                ],
                // The kernel the longest, first; then the drawn variant 1, which needs its
                // variant with branches and the neutral matter too.
                vec![shipped(1, 1, 10), shipped(2, 0, 900)],
            ),
        );
        assert_eq!(system.prepare_inventory(), 2);
        // The kernel in flight while the counts are read, its worker held.
        worker.hold(spawner);
        let _ = system.serve(device, &[], true);
        assert_eq!(
            system.waiting(),
            (1, 1),
            "the drawn variant waits for its places"
        );
        drop(let_go);
        until_open(&mut system, device, host);
        // The variant with branches of the drawn recipe shares the neutral matter's pipeline.
        assert_eq!(system.counts().ready, 3);
    });
}
