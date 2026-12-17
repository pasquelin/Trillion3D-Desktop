//! `whole_inventory_prepared_before_load_done` (§12, C-3), and the other sealed tests of §12 the
//! reference backend allows: the package of test shaders, verified
//! under the key of the build, loaded by the system; the gate prepares the whole inventory on a
//! device the module `gpu` opened and armed; a creation asked for the loading while it waits in the
//! queue passes to its head; the gate opens once every creation ended, none failed; after the
//! loading, an unforeseen combination is drawn by the variant with branches without a creation.

use core::num::NonZeroUsize;
use core::time::Duration;
use std::sync::Arc;

use t3dd_base::test_support::{TEST_WAIT_LIMIT, until_within};
use t3dd_base::{HostKind, HostSet, MonotonicClock, NO_MODULES};
use t3dd_command::{Capabilities, HostFacts};
use t3dd_gpu::{BackendChoice, GpuSettings};
use t3dd_module::test_support::{
    PrepareGiven, TEST_DEDICATED_THREADS, host_values, prepare, types_of,
};
use t3dd_module::{ModuleHost, PresentModule, ServeLent, ServiceContext};
use t3dd_settings::{FactSet, SettingSetValue};
use t3dd_shader_package::format::*;
use t3dd_shader_package::write_package;

use std::path::Path;

use t3dd_gpu::GpuDevice;

use super::TestShaders;
use super::system::{PATH, config, load, on_device, system_of, until_open};
use crate::order::PrepareOrder;
use crate::recipe::{AxisValues, Need, OwnerKey, PipelineQuality};
use crate::system::{AfterLoadPolicy, ShaderConfig, ShaderSystem, prepare_package};
use crate::variants::{UnforeseenFallback, UnforeseenQueue};

/// The module `gpu` the tests host, under the name `gpu`.
pub(crate) static GPU: PresentModule = PresentModule::new(
    t3dd_gpu::MODULE_NAME,
    &[],
    HostSet::of(&[HostKind::Game]),
    &t3dd_gpu_module::MODULE,
);

/// The fixed state of the recipes of the test: triangles, nothing tested, one target written whole.
pub(super) fn fixed() -> FixedStateRecord {
    FixedStateRecord {
        cull: CullRecord::None,
        front_clockwise: false,
        fill: FillRecord::Solid,
        bias_constant: 0,
        bias_slope: 0.0,
        bias_clamp: 0.0,
        depth_clamp: false,
        depth: None,
        stencil: None,
        blend: vec![TargetBlendRecord {
            blend: None,
            write_mask: 0xF,
        }],
        topology: TopologyRecord::Triangles,
        samples: 1,
        alpha_to_coverage: false,
    }
}

/// The variant `values` of the triangle: its two stages in the one artifact of the triangle, and,
/// past the variant 0, its values as a constant, so that each variant is its own native object.
pub(super) fn triangle_variant(shaders: &TestShaders, values: u64) -> Variant {
    let mut variant = same_triangle(shaders, values);
    if values > 0 {
        variant.constants = vec![ConstantRecord {
            id: 0,
            value: u32::try_from(values).unwrap_or(u32::MAX),
        }];
    }
    variant
}

/// The variant `values` of the triangle without a constant: every such variant folds to one key.
pub(super) fn same_triangle(shaders: &TestShaders, values: u64) -> Variant {
    let artifact = shaders.rank("triangle");
    Variant {
        values,
        stages: vec![
            StageRecord {
                artifact,
                stage: Stage::Vertex,
                entry: "triangle_vertex".to_owned(),
            },
            StageRecord {
                artifact,
                stage: Stage::Fragment,
                entry: "triangle_fragment".to_owned(),
            },
        ],
        constants: Vec::new(),
    }
}

/// An entry of the inventory reachable by the shipped game, of `creation_micros` measured.
pub(super) fn shipped(recipe: u32, values: u64, creation_micros: u64) -> InventoryEntry {
    InventoryEntry {
        recipe,
        values,
        reach: Reach::Shipped,
        stats: VariantStats {
            creation_micros,
            ..VariantStats::default()
        },
    }
}

/// The package of the engine made of the test shaders: a triangle of two variants on one axis
/// with branches (the variant with branches is the value 0), and a kernel; the three in the
/// inventory, the kernel measured the longest.
pub(super) fn package_of(shaders: &TestShaders) -> t3dd_shader_package::PackageBytes {
    package_with(
        shaders,
        test_recipes(shaders),
        vec![shipped(0, 0, 10), shipped(0, 1, 20), shipped(1, 0, 900)],
    )
}

/// The recipes of [`package_of`]: the triangle, then the kernel.
pub(super) fn test_recipes(shaders: &TestShaders) -> Vec<Recipe> {
    vec![
        Recipe {
            name: "test.triangle".to_owned(),
            sort: PipelineSortRecord::Render,
            group: [0; 3],
            axes: vec![Axis {
                name: "tint".to_owned(),
                values: 2,
                kind: AxisKindRecord::Program,
                first_bit: 0,
                bits: 1,
                changes_interface: false,
            }],
            fixed: fixed(),
            targets: TargetShapeRecord {
                flexible: false,
                colors: vec!["rgba8_unorm".to_owned()],
                depth: None,
            },
            variants: vec![triangle_variant(shaders, 0), triangle_variant(shaders, 1)],
            branching: 0,
            slot: None,
            neutral: false,
            engine: false,
        },
        Recipe {
            name: "test.kernel".to_owned(),
            sort: PipelineSortRecord::Compute,
            group: [1, 1, 1],
            axes: Vec::new(),
            fixed: fixed(),
            targets: TargetShapeRecord {
                flexible: false,
                colors: Vec::new(),
                depth: None,
            },
            variants: vec![Variant {
                values: 0,
                stages: vec![StageRecord {
                    artifact: shaders.rank("write_args"),
                    stage: Stage::Compute,
                    entry: "write_args".to_owned(),
                }],
                constants: Vec::new(),
            }],
            branching: 0,
            slot: None,
            neutral: false,
            engine: false,
        },
    ]
}

/// A package of the test shaders that declares `recipes` and the entries `inventory`.
pub(super) fn package_with(
    shaders: &TestShaders,
    recipes: Vec<Recipe>,
    inventory: Vec<InventoryEntry>,
) -> t3dd_shader_package::PackageBytes {
    written(&package_value(shaders, recipes, inventory))
}

/// `package`, written by the one writer of the format.
pub(super) fn written(package: &Package) -> t3dd_shader_package::PackageBytes {
    let Ok(bytes) = write_package(package) else {
        panic!("the package of the test is written");
    };
    bytes
}

/// The package of the test shaders that declares `recipes` and the entries `inventory`, before
/// its writing.
pub(super) fn package_value(
    shaders: &TestShaders,
    recipes: Vec<Recipe>,
    inventory: Vec<InventoryEntry>,
) -> Package {
    let interface_of = |name: &str| match name {
        "write_args" => 1,
        _ => 0,
    };
    Package {
        header: Header {
            api: PackageApi::Metal,
            compiler: "slangc (test shaders)".to_owned(),
        },
        seal: Seal {
            table: shaders.table.clone(),
            signature: shaders.signature,
        },
        artifacts: shaders
            .artifacts
            .iter()
            .map(|(name, bytes)| Artifact {
                bytes: bytes.clone(),
                interface: interface_of(name),
            })
            .collect(),
        interfaces: vec![
            Interface {
                structures: Vec::new(),
                push_bytes: 16,
                fields: Vec::new(),
            },
            Interface {
                structures: Vec::new(),
                push_bytes: 32,
                fields: Vec::new(),
            },
        ],
        recipes,
        inventory: Inventory { entries: inventory },
        archives: Vec::new(),
    }
}

/// A host of the module `gpu` on the reference backend, prepared on `scheduler`.
pub(super) fn gpu_host(scheduler: &t3dd_tasks::Scheduler) -> ModuleHost {
    gpu_host_with(scheduler, Vec::new())
}

/// A host of the module `gpu` on the reference backend, prepared on `scheduler`, reading `extra`
/// beside the choice of its backend.
pub(super) fn gpu_host_with(
    scheduler: &t3dd_tasks::Scheduler,
    extra: Vec<Box<dyn SettingSetValue>>,
) -> ModuleHost {
    host_of_modules(scheduler, &[&GPU], extra)
}

/// A host of `modules` (the module `gpu` on the reference backend among them), prepared on
/// `scheduler`, reading `extra` beside the choice of the backend of `gpu`.
pub(crate) fn host_of_modules(
    scheduler: &t3dd_tasks::Scheduler,
    modules: &[&'static PresentModule],
    extra: Vec<Box<dyn SettingSetValue>>,
) -> ModuleHost {
    let clock = MonotonicClock::start();
    let Ok(mut host) = ModuleHost::declare(
        modules,
        NO_MODULES,
        host_values(TEST_DEDICATED_THREADS),
        clock,
    ) else {
        panic!("the modules of the test are declared");
    };
    let mut builder = t3dd_command::test_support::test_registry_builder(
        NO_MODULES,
        HostFacts {
            capabilities: Capabilities::GPU,
            ..HostFacts::for_tests()
        },
    );
    for (_, declared) in host.declarations() {
        for set in declared.command_sets() {
            let Ok(()) = builder.add_set(set) else {
                panic!("the commands of the modules of the test");
            };
        }
    }
    let Ok(registry) = builder.freeze() else {
        panic!("the registry of the test");
    };
    let mut settings: Vec<Box<dyn SettingSetValue>> = vec![Box::new(GpuSettings {
        backend: BackendChoice::Reference,
        ..GpuSettings::default()
    })];
    settings.extend(extra);
    let given = PrepareGiven {
        facts: &FactSet::new(),
        settings: &settings,
        clock,
    };
    let Ok(()) = prepare(&mut host, scheduler, &Arc::new(registry), &given, &|_| true) else {
        panic!("the modules of the test are prepared, gpu on the reference backend");
    };
    host
}

/// One point of service of the host, as the facade makes it.
pub(crate) fn serve(host: &mut ModuleHost, ctx: &mut ServiceContext<'_>) {
    let wanted = host.board().wanted_generation();
    host.graphs_in_force(wanted);
    let _ = host.serve(
        ctx,
        ServeLent {
            settings: None,
            budget: None,
        },
    );
}

#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn whole_inventory_prepared_before_load_done() {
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
    let Ok(account) = t3dd_alloc::declare_account("shader.sealed_test") else {
        panic!("an account of the test");
    };
    let config = ShaderConfig {
        fallback: UnforeseenFallback::Branching,
        order: PrepareOrder::LongestFirst,
        // One creation at a time: the others wait in the queue, so that one can pass to its head.
        in_flight: 1,
        policy: AfterLoadPolicy::Never,
        capture: true,
        development: false,
        keep_bytes: Some(true),
        reload: false,
        distinct_slots: 64,
    };
    let mut system = ShaderSystem::new(
        config,
        &[],
        account,
        UnforeseenQueue::new(NonZeroUsize::MIN.saturating_add(15)),
        t3dd_base::MonotonicClock::start(),
    );
    let Ok(prepared) = prepare_package(
        std::path::Path::new("test.t3dshaders"),
        package_of(&shaders),
        system.layouts(),
    ) else {
        panic!("the package of the test shaders is prepared");
    };
    let loaded = system.load_package(&device, prepared);
    assert!(
        loaded.is_ok(),
        "verified under the key of the build: {loaded:?}"
    );
    let Some(triangle) = system.recipe_named("test.triangle") else {
        panic!("the recipe of the triangle is declared");
    };

    // The gate takes the three entries; the kernel, the longest, is handed first.
    assert_eq!(system.prepare_inventory(), 3);
    let gate = system.gate();
    assert_eq!(gate.pending(), 3);
    let _ = system.serve(&device, &[], true);
    assert_eq!(system.waiting(), (2, 1));

    // The specialized triangle, still queued, is asked for the loading: it passes to the head with
    // its variant with branches, both created now, their places in the gate kept.
    let Ok(resolved) = system.request(&device, triangle, AxisValues(1), Need::ForLoad, OwnerKey(7))
    else {
        panic!("the triangle is created at its request");
    };
    assert_eq!(resolved.quality, PipelineQuality::Specialized);
    assert_eq!(system.waiting(), (0, 3));
    assert_eq!(gate.pending(), 3);

    // Served until every creation ended: the gate opens, none failed.
    let opened = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
        serve(&mut host, &mut ctx);
        let _ = system.serve(&device, &[], true);
        gate.is_open()
    });
    assert!(opened, "the gate opens: {} still pending", gate.pending());
    assert_eq!(gate.failed(), 0);
    let counts = system.counts();
    assert_eq!((counts.created, counts.ready, counts.failed), (3, 3, 0));

    // After the loading, an unforeseen value is drawn by the variant with branches, created
    // before: nothing is created, and the layer counts no creation after the loading (C-3).
    system.mark_loading_done();
    device.mark_loading_done();
    let Ok(fallback) = system.request(
        &device,
        triangle,
        AxisValues(3),
        Need::OnDemand,
        OwnerKey(8),
    ) else {
        panic!("the unforeseen value falls back");
    };
    assert_eq!(fallback.quality, PipelineQuality::Branching);
    assert_eq!(system.counts().created, 3);
    assert_eq!(device.pipeline_counts().after_load, 0);
    let (_, drained) = system.serve(&device, &[], true);
    assert_eq!(drained.new_cases, 1);

    // The table built from what was made gives the specialized triangle, ready.
    let (builder, fallback_rule, capture, _) = system.table_builder();
    let table = builder.build(fallback_rule, capture, system.unforeseen_queue());
    assert_eq!(table.get(triangle, AxisValues(1)), Some(resolved));
    drop(host);
    scheduler.stop();
}

// ----- the sealed tests of §12 the reference backend allows -------------------------------------

/// The table of the variants built from what `system` made now, as the module publishes it.
fn table_of(system: &mut ShaderSystem) -> crate::variants::VariantTable {
    let (builder, fallback, capture, _) = system.table_builder();
    builder.build(fallback, capture, system.unforeseen_queue())
}

/// Serves `system` and the host until nothing is in flight.
fn until_settled(system: &mut ShaderSystem, device: &GpuDevice, host: &mut dyn FnMut()) {
    let settled = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
        host();
        let _ = system.serve(device, &[], true);
        system.waiting() == (0, 0)
    });
    assert!(settled, "every creation ends");
}

/// `nothing_created_after_load_by_default` (§12, C-3): after the loading, under the default
/// policy `never`, a combination the gate did not make is drawn by its variant with branches and
/// nothing is created, by the module nor by the layer. Fault seen failing: a creation after the
/// loading, which moves the counter of C-3.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn nothing_created_after_load_by_default() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        let _ = load(
            &mut system,
            device,
            package_with(shaders, test_recipes(shaders), vec![shipped(0, 0, 10)]),
        );
        let Some(triangle) = system.recipe_named("test.triangle") else {
            panic!("the recipe of the triangle is declared");
        };
        assert_eq!(system.prepare_inventory(), 1);
        until_open(&mut system, device, host);
        system.mark_loading_done();
        device.mark_loading_done();
        let created = system.counts().created;
        // The variant 1 is declared but not in the inventory: nothing creates it now.
        let Ok(drawn) =
            system.request(device, triangle, AxisValues(1), Need::OnDemand, OwnerKey(1))
        else {
            panic!("the variant with branches answers");
        };
        assert_eq!(drawn.quality, PipelineQuality::Branching);
        assert_eq!(system.counts().created, created);
        assert_eq!(system.counts().refused_after_load, 1);
        assert_eq!(device.pipeline_counts().after_load, 0);
    });
}

/// `package_in_use_is_not_unloaded` (§12): a package one of whose pipelines has an owner is not
/// unloaded, and its refusal names the owner; once released, it unloads. Fault seen failing: a
/// package unloaded under a pass that draws with it.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn package_in_use_is_not_unloaded() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        let package = load(&mut system, device, package_of(shaders));
        let Some(triangle) = system.recipe_named("test.triangle") else {
            panic!("the recipe of the triangle is declared");
        };
        let _ = system.prepare_inventory();
        until_open(&mut system, device, host);
        let Ok(_) = system.request(device, triangle, AxisValues(1), Need::ForLoad, OwnerKey(42))
        else {
            panic!("the triangle is given");
        };
        assert_eq!(
            system.unload_package(package),
            Err(crate::ShaderError::PackageInUse { holders: 1 })
        );
        let Ok((owners, recipes)) = system.package_holders(package) else {
            panic!("the package is loaded");
        };
        assert_eq!(owners, vec![OwnerKey(42)]);
        assert!(recipes.is_empty());
        assert_eq!(system.release(device.id(), OwnerKey(42)), 1);
        assert_eq!(system.unload_package(package), Ok(()));
        assert!(system.recipe_named("test.triangle").is_none());
    });
}

/// `package_load_unload_round_trip` (§12): a package loaded, prepared, unloaded, then loaded
/// again from the same bytes declares the same recipes and prepares its whole inventory again,
/// the gate opening each time without a failure. Fault seen failing: a recipe or an entry of the
/// first loading left behind, the second loading refused as a name loaded already.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn package_load_unload_round_trip() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        for _ in 0..2 {
            let package = load(&mut system, device, package_of(shaders));
            assert_eq!(system.prepare_inventory(), 3);
            until_open(&mut system, device, host);
            assert_eq!(system.gate().failed(), 0);
            assert_eq!(system.pipelines().count(), 3);
            assert_eq!(system.unload_package(package), Ok(()));
            assert_eq!(system.pipelines().count(), 0);
            assert!(system.recipe_named("test.kernel").is_none());
            assert!(system.packages().is_empty());
        }
        assert_eq!(system.counts().packages_loaded, 2);
    });
}

/// `shape_pipeline_list_admitted_into_the_gate` (§12, S1): the pipelines a compiled shape holds,
/// asked outside the gate and still pending during the loading, enter the gate when the shape is
/// admitted, its owner held; a pipeline the module did not give refuses the whole list. Fault
/// seen failing: a shape drawn before its pipelines were ready, the gate already open.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn shape_pipeline_list_admitted_into_the_gate() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        let _ = load(
            &mut system,
            device,
            package_with(shaders, test_recipes(shaders), Vec::new()),
        );
        let Some(kernel) = system.recipe_named("test.kernel") else {
            panic!("the kernel is declared");
        };
        let Ok(asked) = system.request(device, kernel, AxisValues(0), Need::Ahead, OwnerKey(5))
        else {
            panic!("the kernel is created ahead");
        };
        let gate = system.gate();
        assert!(gate.is_open(), "asked ahead, it is outside the gate");
        let stranger = t3dd_gpu::PipelineId::from_raw(t3dd_base::RawHandle::new(
            4_000,
            core::num::NonZeroU32::MIN,
        ));
        assert_eq!(
            system.admit_shape(device.id(), &[asked.pipeline, stranger], OwnerKey(9)),
            Err(crate::ShaderError::UnknownPipeline { owner: 9 })
        );
        assert!(gate.is_open(), "a list refused admits nothing");
        assert_eq!(
            system.admit_shape(device.id(), &[asked.pipeline], OwnerKey(9)),
            Ok(())
        );
        assert_eq!(gate.pending(), 1, "the shape's pipeline enters the gate");
        until_open(&mut system, device, host);
        assert_eq!(gate.failed(), 0);
        let Ok((owners, _)) = system.package_holders(system.packages()[0].id) else {
            panic!("the package is loaded");
        };
        assert_eq!(owners, vec![OwnerKey(5), OwnerKey(9)]);
    });
}

/// `pipelines_stay_resident_by_default` (§12, Q-10): a pipeline whose owners all released it
/// stays made; asked again, it is given without a creation. Fault seen failing: a pipeline given
/// back at its last release, created again after the loading.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn pipelines_stay_resident_by_default() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        let _ = load(&mut system, device, package_of(shaders));
        let Some(triangle) = system.recipe_named("test.triangle") else {
            panic!("the recipe of the triangle is declared");
        };
        let _ = system.prepare_inventory();
        until_open(&mut system, device, host);
        system.mark_loading_done();
        let Ok(first) =
            system.request(device, triangle, AxisValues(1), Need::OnDemand, OwnerKey(3))
        else {
            panic!("the triangle is given");
        };
        assert_eq!(system.release(device.id(), OwnerKey(3)), 1);
        assert_eq!(system.unowned(), 3);
        let created = system.counts().created;
        let Ok(again) =
            system.request(device, triangle, AxisValues(1), Need::OnDemand, OwnerKey(4))
        else {
            panic!("the triangle is given again");
        };
        assert_eq!(again, first);
        assert_eq!(system.counts().created, created);
    });
}

/// `prepared_key_is_the_drawn_key` (§12, §3.4): the pipeline the gate prepared for a recipe and
/// its values is the one the table of the variants gives to the draw of those values; two
/// variants whose description folds to one key on the device share one pipeline, created once.
/// Fault seen failing: a second native object for one key; a draw that missed what was prepared.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn prepared_key_is_the_drawn_key() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        let mut twins = test_recipes(shaders);
        twins[0].variants = vec![same_triangle(shaders, 0), same_triangle(shaders, 1)];
        let _ = load(
            &mut system,
            device,
            package_with(shaders, twins, vec![shipped(0, 0, 10), shipped(0, 1, 10)]),
        );
        let Some(triangle) = system.recipe_named("test.triangle") else {
            panic!("the recipe of the triangle is declared");
        };
        assert_eq!(system.prepare_inventory(), 2);
        until_open(&mut system, device, host);
        let counts = system.counts();
        assert_eq!((counts.created, counts.deduplicated), (1, 1));
        let table = table_of(&mut system);
        let (Some(zero), Some(one)) = (
            table.get(triangle, AxisValues(0)),
            table.get(triangle, AxisValues(1)),
        ) else {
            panic!("both values are drawn");
        };
        assert_eq!(zero.pipeline, one.pipeline);
        assert_eq!(one.quality, PipelineQuality::Specialized);
        let Ok(asked) =
            system.request(device, triangle, AxisValues(1), Need::OnDemand, OwnerKey(2))
        else {
            panic!("the variant is given");
        };
        assert_eq!(asked.pipeline, one.pipeline);
    });
}

/// `level_switch_creates_nothing` (§12): after the loading, a change of level draws other values
/// the inventory prepared: each is given by the table and by a request, nothing is created by the
/// module nor by the layer. Fault seen failing: a creation at the switch.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn level_switch_creates_nothing() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        let _ = load(&mut system, device, package_of(shaders));
        let Some(triangle) = system.recipe_named("test.triangle") else {
            panic!("the recipe of the triangle is declared");
        };
        let _ = system.prepare_inventory();
        until_open(&mut system, device, host);
        system.mark_loading_done();
        device.mark_loading_done();
        let created = system.counts().created;
        let table = table_of(&mut system);
        for level in [0, 1, 0, 1] {
            let Some(drawn) = table.get(triangle, AxisValues(level)) else {
                panic!("the level {level} is drawn");
            };
            assert_eq!(drawn.quality, PipelineQuality::Specialized);
            let Ok(asked) = system.request(
                device,
                triangle,
                AxisValues(level),
                Need::OnDemand,
                OwnerKey(6),
            ) else {
                panic!("the level {level} is given");
            };
            assert_eq!(asked, drawn);
        }
        assert_eq!(system.counts().created, created);
        assert_eq!(device.pipeline_counts().after_load, 0);
    });
}

/// `compute_pipelines_prepared_at_load` (§12): a computation of the inventory is prepared by the
/// gate like a drawing, ready before the gate opens. Fault seen failing: the kernels left to their
/// first launch.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn compute_pipelines_prepared_at_load() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        let _ = load(
            &mut system,
            device,
            package_with(shaders, test_recipes(shaders), vec![shipped(1, 0, 900)]),
        );
        let Some(kernel) = system.recipe_named("test.kernel") else {
            panic!("the kernel is declared");
        };
        assert_eq!(system.prepare_inventory(), 1);
        until_open(&mut system, device, host);
        let table = table_of(&mut system);
        let Some(drawn) = table.get(kernel, AxisValues(0)) else {
            panic!("the kernel is ready at the opening of the gate");
        };
        assert_eq!(drawn.quality, PipelineQuality::Specialized);
        let Some(filled) = system.pipeline_description(drawn.pipeline) else {
            panic!("the module made it");
        };
        assert_eq!((filled.sort, filled.group), ("compute", [1, 1, 1]));
    });
}

/// `unforeseen_draws_with_branching` and `gpu_chosen_list_slot_falls_back_without_waiting` (§12,
/// D6): a combination the package does not hold is drawn at once by the variant with branches,
/// deposited and counted; a list the card chooses from fills each slot with the best ready
/// pipeline, the unforeseen slot with the variant with branches, without a creation nor a wait.
/// Fault seen failing: a slot left empty, or a creation asked at the draw.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn unforeseen_draws_with_branching() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        let _ = load(&mut system, device, package_of(shaders));
        let Some(triangle) = system.recipe_named("test.triangle") else {
            panic!("the recipe of the triangle is declared");
        };
        let Some(kernel) = system.recipe_named("test.kernel") else {
            panic!("the kernel is declared");
        };
        let _ = system.prepare_inventory();
        until_open(&mut system, device, host);
        system.mark_loading_done();
        let created = system.counts().created;
        let table = table_of(&mut system);
        let Some(branching) = table.get(triangle, AxisValues(0)) else {
            panic!("the variant with branches is ready");
        };
        let Some(unforeseen) = table.get(triangle, AxisValues(3)) else {
            panic!("an unforeseen combination is drawn");
        };
        assert_eq!(unforeseen.quality, PipelineQuality::Branching);
        assert_eq!(unforeseen.pipeline, branching.pipeline);
        let slots = [
            (triangle, AxisValues(1)),
            (triangle, AxisValues(3)),
            (kernel, AxisValues(0)),
        ];
        let mut out = [branching.pipeline; 3];
        assert_eq!(
            table.fill_list(&slots, &mut out),
            crate::variants::ListFill::Ready
        );
        assert_eq!(out[1], branching.pipeline);
        assert_ne!(out[0], branching.pipeline);
        assert_eq!(system.counts().created, created);
        let (_, drained) = system.serve(device, &[], true);
        assert_eq!(
            drained.new_cases, 1,
            "one case, deposited twice, captured once"
        );
        assert_eq!(system.unforeseen_queue().fallbacks(), 2);
    });
}

/// `no_image_waits_on_a_pipeline` (§12, C-11): a lookup of a variant whose creation is still
/// pending answers at once, by a ready fallback or by nothing (the pass skipped, counted), never
/// by waiting for the creation. Fault seen failing: a lookup that waited for the layer.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn no_image_waits_on_a_pipeline() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        let _ = load(
            &mut system,
            device,
            package_with(shaders, test_recipes(shaders), Vec::new()),
        );
        let Some(triangle) = system.recipe_named("test.triangle") else {
            panic!("the recipe of the triangle is declared");
        };
        let Ok(_) = system.request(device, triangle, AxisValues(1), Need::ForLoad, OwnerKey(1))
        else {
            panic!("the triangle is asked");
        };
        // Built before the module read any end: every candidate is pending as the table sees it.
        let table = table_of(&mut system);
        let skipped = system.unforeseen_queue().skipped();
        assert_eq!(table.get(triangle, AxisValues(1)), None);
        assert_eq!(system.unforeseen_queue().skipped(), skipped + 1);
        until_settled(&mut system, device, host);
        let table = table_of(&mut system);
        assert_eq!(
            table
                .get(triangle, AxisValues(1))
                .map(|drawn| drawn.quality),
            Some(PipelineQuality::Specialized)
        );
    });
}

/// `shared_struct_layout_checked_at_load` (§12, §3.7): a package whose shared structure has the
/// layout compiled in the game loads; one whose layout differs is refused at its loading
/// (`shader.layout_mismatch`), before its seal, naming its interface and its structure. Fault seen
/// failing: a mismatch found at a draw, or a package verified before its layouts.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn shared_struct_layout_checked_at_load() {
    let Some(shaders) = TestShaders::read() else {
        return;
    };
    let compiled = t3dd_collections::ContentHash::of(b"DrawPush, layout 1");
    let layouts = [("DrawPush", compiled)];
    let with_layout = |hash: [u8; 32]| {
        let mut package = package_value(&shaders, test_recipes(&shaders), Vec::new());
        package.interfaces[0].structures = vec![SharedStructure {
            name: "DrawPush".to_owned(),
            layout_hash: hash,
        }];
        written(&package)
    };
    let same = prepare_package(Path::new(PATH), with_layout(compiled.0), &layouts);
    assert!(same.is_ok(), "the same layout loads: {same:?}");
    let other = prepare_package(Path::new(PATH), with_layout([9; 32]), &layouts);
    assert_eq!(
        other.map(|_| ()),
        Err(crate::ShaderError::LayoutMismatch {
            interface: 0,
            structure: 0
        })
    );
}

/// The pause of the preparation (`shader.prepare.pause`) suspends the creations outside the gate
/// only: the gate's go on and it opens; a creation asked after the loading waits, parked, until
/// the resumption, then is created. Fault seen failing: the gate held by the pause, the loading
/// never done.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn the_pause_holds_only_what_is_outside_the_gate() {
    on_device(|shaders, device, host| {
        let mut system = system_of(ShaderConfig {
            policy: AfterLoadPolicy::Background,
            ..config()
        });
        let _ = load(
            &mut system,
            device,
            package_with(shaders, test_recipes(shaders), vec![shipped(0, 0, 10)]),
        );
        let Some(triangle) = system.recipe_named("test.triangle") else {
            panic!("the recipe of the triangle is declared");
        };
        system.pause(true);
        assert_eq!(system.prepare_inventory(), 1);
        until_open(&mut system, device, host);
        system.mark_loading_done();
        let created = system.counts().created;
        let Ok(fallback) =
            system.request(device, triangle, AxisValues(1), Need::OnDemand, OwnerKey(2))
        else {
            panic!("the variant with branches answers while paused");
        };
        assert_eq!(fallback.quality, PipelineQuality::Branching);
        let _ = system.serve(device, &[], true);
        assert_eq!(
            system.counts().created,
            created,
            "nothing outside the gate while paused"
        );
        system.pause(false);
        let _ = system.serve(device, &[], true);
        assert_eq!(
            system.counts().created,
            created + 1,
            "created at the resumption"
        );
    });
}

/// `ShaderSystem::declare`: the recipe the code declares binds to the recipe of the same name a
/// loaded package declares, its entry points, axes, fixed state and targets checked once; an entry
/// point the package does not hold is refused (`shader.unknown_entry`), naming its stage. Fault
/// seen failing: a declaration bound by its name alone.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_declared_recipe_binds_to_its_package() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        let _ = load(&mut system, device, package_of(shaders));
        let Some(triangle) = system.recipe_named("test.triangle") else {
            panic!("the recipe of the triangle is declared");
        };
        let _ = system.prepare_inventory();
        until_open(&mut system, device, host);
        let Ok(made) = system.request(device, triangle, AxisValues(0), Need::ForLoad, OwnerKey(1))
        else {
            panic!("the triangle is given");
        };
        let (Some(filled), Ok(targets)) = (
            system.pipeline_description(made.pipeline),
            device.pipeline_targets(made.pipeline),
        ) else {
            panic!("the module made it, the layer keeps its targets");
        };
        let declared = crate::RecipeDecl {
            name: "test.triangle",
            entries: &[
                (Stage::Vertex, "triangle_vertex"),
                (Stage::Fragment, "triangle_fragment"),
            ],
            axes: &["tint"],
            fixed: filled.fixed,
            targets,
            structures: &[],
        };
        assert_eq!(system.declare(&declared), Ok(triangle));
        let missing = crate::RecipeDecl {
            entries: &[(Stage::Fragment, "triangle_vertex")],
            ..declared
        };
        assert_eq!(
            system.declare(&missing),
            Err(crate::ShaderError::UnknownEntry { stage: "fragment" })
        );
        let unknown = crate::RecipeDecl {
            name: "test.absent",
            ..declared
        };
        assert_eq!(
            system.declare(&unknown),
            Err(crate::ShaderError::UnknownRecipe)
        );
    });
}

/// A structure the code declares with another layout than the package's is named by the ranks the
/// package gives it: its interface, and its place there, not its place in the declaration; one
/// the package does not read is refused by its part. Fault seen failing: the rank in the list of
/// the declaration, and the interface always 0.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_declared_structure_is_named_by_the_package() {
    on_device(|shaders, device, _host| {
        let mut system = system_of(config());
        let mut package = package_value(shaders, test_recipes(shaders), Vec::new());
        // The kernel reads the interface 1, whose second structure is `test.second`.
        package.interfaces[1].structures = ["test.first", "test.second"]
            .into_iter()
            .map(|name| SharedStructure {
                name: name.to_owned(),
                layout_hash: [7; 32],
            })
            .collect();
        let _ = load(&mut system, device, written(&package));
        let Some(kernel) = system.recipe_named("test.kernel") else {
            panic!("the recipe of the kernel is declared");
        };
        let Ok(made) = system.request(device, kernel, AxisValues(0), Need::OnDemand, OwnerKey(1))
        else {
            panic!("the kernel is given");
        };
        let (Some(filled), Ok(targets)) = (
            system.pipeline_description(made.pipeline),
            device.pipeline_targets(made.pipeline),
        ) else {
            panic!("the module made it, the layer keeps its targets");
        };
        let declared = crate::RecipeDecl {
            name: "test.kernel",
            entries: &[(Stage::Compute, "write_args")],
            axes: &[],
            fixed: filled.fixed,
            targets,
            structures: &[
                ("test.second", t3dd_collections::ContentHash([7; 32])),
                ("test.first", t3dd_collections::ContentHash([7; 32])),
            ],
        };
        assert_eq!(system.declare(&declared), Ok(kernel));
        let other = crate::RecipeDecl {
            structures: &[("test.second", t3dd_collections::ContentHash([8; 32]))],
            ..declared
        };
        assert_eq!(
            system.declare(&other),
            Err(crate::ShaderError::LayoutMismatch {
                interface: 1,
                structure: 1
            })
        );
        let absent = crate::RecipeDecl {
            structures: &[("test.absent", t3dd_collections::ContentHash([7; 32]))],
            ..declared
        };
        assert_eq!(
            system.declare(&absent),
            Err(crate::ShaderError::PackageRefused {
                part: "shared structure the package does not read"
            })
        );
    });
}

/// A package loaded after the loading, under the policy `never`, declares its recipes and creates
/// nothing: its inventory is not queued, and the layer creates nothing after the loading (C-3, §9:
/// `shader.package.load` creates no pipeline). Fault seen failing: the inventory of a package
/// loaded late queued and created at the next point of service.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_package_loaded_after_the_loading_creates_nothing() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        let _ = load(
            &mut system,
            device,
            package_with(shaders, test_recipes(shaders), vec![shipped(0, 0, 10)]),
        );
        assert_eq!(system.prepare_inventory(), 1);
        until_open(&mut system, device, host);
        system.mark_loading_done();
        device.mark_loading_done();
        let created = system.counts().created;
        let mut renamed = test_recipes(shaders);
        for recipe in &mut renamed {
            recipe.name.push_str(".late");
        }
        let late = load(
            &mut system,
            device,
            package_with(shaders, renamed, vec![shipped(0, 0, 10), shipped(1, 0, 10)]),
        );
        assert!(system.recipe_named("test.triangle.late").is_some());
        assert_eq!(system.prepare_package_inventory(late), 0);
        host();
        let _ = system.serve(device, &[], true);
        assert_eq!(system.counts().created, created);
        assert_eq!(device.pipeline_counts().after_load, 0);
        assert!(system.gate().is_open());
    });
}
