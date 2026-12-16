//! `prepared_at_load_then_drawn_without_creation` (§12): the package of test shaders, verified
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

use super::TestShaders;
use crate::order::PrepareOrder;
use crate::recipe::{AxisValues, Need, OwnerKey, PipelineQuality};
use crate::system::{AfterLoadPolicy, ShaderConfig, ShaderSystem, prepare_package};
use crate::variants::{UnforeseenFallback, UnforeseenQueue};

/// The module `gpu` the tests host, under the name `gpu`.
static GPU: PresentModule = PresentModule::new(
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

/// The variant `values` of the triangle: its two stages in the one artifact of the triangle.
pub(super) fn triangle_variant(shaders: &TestShaders, values: u64) -> Variant {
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
    let interface_of = |name: &str| match name {
        "write_args" => 1,
        _ => 0,
    };
    let package = Package {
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
    };
    let Ok(bytes) = write_package(&package) else {
        panic!("the package of the test is written");
    };
    bytes
}

/// A host of the module `gpu` on the reference backend, prepared on `scheduler`.
pub(super) fn gpu_host(scheduler: &t3dd_tasks::Scheduler) -> ModuleHost {
    let clock = MonotonicClock::start();
    let Ok(mut host) = ModuleHost::declare(
        &[&GPU],
        NO_MODULES,
        host_values(TEST_DEDICATED_THREADS),
        clock,
    ) else {
        panic!("the module gpu is declared");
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
                panic!("the commands of the module gpu");
            };
        }
    }
    let Ok(registry) = builder.freeze() else {
        panic!("the registry of the test");
    };
    let settings: [Box<dyn SettingSetValue>; 1] = [Box::new(GpuSettings {
        backend: BackendChoice::Reference,
        ..GpuSettings::default()
    })];
    let given = PrepareGiven {
        facts: &FactSet::new(),
        settings: &settings,
        clock,
    };
    let Ok(()) = prepare(&mut host, scheduler, &Arc::new(registry), &given, &|_| true) else {
        panic!("the module gpu is prepared on the reference backend");
    };
    host
}

/// One point of service of the host, as the facade makes it.
pub(super) fn serve(host: &mut ModuleHost, ctx: &mut ServiceContext<'_>) {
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
fn prepared_at_load_then_drawn_without_creation() {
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
    let gate = system.load_gate();
    assert_eq!(gate.pending(), 3);
    let _ = system.serve(&device);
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
        let _ = system.serve(&device);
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
    let (_, drained) = system.serve(&device);
    assert_eq!(drained.new_cases, 1);

    // The table built from what was made gives the specialized triangle, ready.
    let (builder, fallback_rule, capture) = system.table_builder();
    let table = builder.build(fallback_rule, capture, system.unforeseen_queue());
    assert_eq!(table.get(triangle, AxisValues(1)), Some(resolved));
    drop(host);
    scheduler.stop();
}
