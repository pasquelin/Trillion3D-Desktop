//! The sealed tests of what the module takes of the layer by `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` (lot
//! `gpu-pipelines-vie`): the gate opened by the ends of the creations the layer gives, never by a
//! reading of every creation in flight, a creation refused by a full table waiting for a place; the
//! pipelines no content asks given back by `shader.trim`, and those of a package unloaded, once a
//! table that no longer names them is published.

use core::time::Duration;

use t3dd_base::test_support::{Lift, TEST_WAIT_LIMIT, until_within};
use t3dd_frame::conductor::WakeHandle;
use t3dd_gpu::{GpuError, GpuHandleSettings, PipelineFallbacks, PipelineId, PipelineState};

use super::load::{package_of, package_value, package_with, shipped, test_recipes, written};
use super::system::{
    HeldWorker, config, load, on_device, on_device_spawning, on_device_with, system_of, until_open,
};
use crate::error::ShaderError;
use crate::recipe::{AxisValues, Need, OwnerKey, PipelineQuality};
use crate::system::ShaderSystem;

/// `shader_gate_opens_without_polling` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1, `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` amendment
/// 3 point 15): the gate opens on the ends the layer gives, one at a time as `in_flight` allows;
/// a point of service given no end reads no creation, so that a creation ended but not told
/// leaves the gate as it is. Fault seen failing: a point of service that reads every creation in
/// flight, as the polling did.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn shader_gate_opens_without_polling() {
    on_device_spawning(Vec::new(), |shaders, device, host, spawner| {
        let worker = HeldWorker::default();
        let let_go = Lift::releasing(&worker.go);
        let ends = device.watch_pipeline_ends(WakeHandle::of_current_thread());
        let mut system = system_of(config());
        let _ = load(&mut system, device, package_of(shaders));
        assert_eq!(system.prepare_inventory(), 3);
        let gate = system.gate();
        // The first creation handed to the layer (one in flight at most), its worker held: the
        // point of service that asks it never reads its end.
        worker.hold(spawner);
        let _ = system.serve(device, &[], false);
        assert_eq!(system.waiting(), (2, 1));
        drop(let_go);
        // Made by the works of the module gpu, its end in the ring of the watcher.
        let made = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            host();
            device.pipeline_counts().pending == 0
        });
        assert!(made, "the first creation ends");
        // Told nothing, the point of service reads nothing: the gate waits as it was.
        let pending = gate.pending();
        let _ = system.serve(device, &[], false);
        assert_eq!(gate.pending(), pending);
        assert_eq!(system.waiting(), (2, 1));
        // Told by the ends alone, the gate opens.
        until_open_by_the_ends(&mut system, device, &ends, host);
        assert_eq!(gate.failed(), 0);
        assert_eq!(system.waiting(), (0, 0));
    });
}

/// Serves `system` on the ends `ends` gives alone, never a reading of every creation in flight,
/// with the host, until the gate is open.
fn until_open_by_the_ends(
    system: &mut ShaderSystem,
    device: &t3dd_gpu::GpuDevice,
    ends: &t3dd_gpu::PipelineEnds,
    host: &mut dyn FnMut(),
) {
    let gate = system.gate();
    let mut ended: Vec<PipelineId> = Vec::new();
    let opened = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
        host();
        let reread = ends.take(&mut ended);
        if ends.take_given_back() {
            system.note_given_back();
        }
        let _ = system.serve(device, &ended, reread);
        ended.clear();
        gate.is_open()
    });
    assert!(opened, "the gate opens: {} still pending", gate.pending());
}

/// The settings of the module `gpu` of the tests of a full table: `gpu.objects.max_pipelines` at
/// its lowest.
fn lowest_table() -> Vec<Box<dyn t3dd_settings::SettingSetValue>> {
    vec![Box::new(GpuHandleSettings {
        max_pipelines: GpuHandleSettings::MAX_PIPELINES_RANGE.start().to_owned(),
        ..GpuHandleSettings::default()
    })]
}

/// Fills the table of the pipelines of the layer apart from `system`, with its kernel, until the
/// layer refuses, then waits until every filler is made: the fillers.
fn fill_the_table(
    system: &ShaderSystem,
    device: &t3dd_gpu::GpuDevice,
    host: &mut dyn FnMut(),
) -> Vec<PipelineId> {
    fill_the_table_with(system, device, host, "test.kernel")
}

/// `fill_the_table` with the kernel `kernel`, by its name.
fn fill_the_table_with(
    system: &ShaderSystem,
    device: &t3dd_gpu::GpuDevice,
    host: &mut dyn FnMut(),
    kernel: &str,
) -> Vec<PipelineId> {
    let Some(kernel) = system.recipe_named(kernel) else {
        panic!("the kernel is declared");
    };
    let mut fillers: Vec<PipelineId> = Vec::new();
    let full = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
        let made = system.create_apart(device, kernel, 0, PipelineFallbacks::default());
        let Ok(made) = made else {
            panic!("the kernel is described: {made:?}");
        };
        let refused = matches!(
            device.pipeline_state(made),
            PipelineState::Failed {
                error: GpuError::TableFull { .. }
            }
        );
        if !refused {
            fillers.push(made);
        }
        refused
    });
    assert!(full, "the table of the layer is full");
    let made = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
        host();
        device.pipeline_counts().pending == 0
    });
    assert!(made, "the fillers are made");
    fillers
}

/// A table of pipelines of the layer full (`gpu.objects.max_pipelines` at its lowest, filled
/// apart) is a wait, never a failure, while the layer may give a place back (a pipeline waits for
/// the card): a creation it refuses (by a handle no end is ever told of) is neither kept nor
/// indexed, it stays in the queue of the gate, a request for the loading is parked and answered
/// by its chain of fallback (`shader.pipelines_full` when it has none), and the point of service
/// hands no more; once the layer gives pipelines back, the gate opens on the ends alone, the
/// request parked made too, nothing failed. Fault seen failing: a creation refused by a full table
/// kept pending; every entry failed for good; a request for the loading taken out of the gate and
/// counted failed, never asked again.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_full_table_of_the_layer_waits_for_a_place() {
    on_device_with(lowest_table(), |shaders, device, host| {
        let ends = device.watch_pipeline_ends(WakeHandle::of_current_thread());
        let mut system = system_of(config());
        let _ = load(&mut system, device, package_of(shaders));
        let mut fillers = fill_the_table(&system, device, host);
        // One filler given back, its place free only once the card passed it: the table may give
        // a place back.
        let Some(first) = fillers.pop() else {
            panic!("the table holds fillers");
        };
        assert_eq!(device.release_pipeline(first), Ok(()));
        assert_eq!(system.prepare_inventory(), 3);
        let gate = system.gate();
        // A request for the loading: parked, answered by nothing prepared yet, its entry kept.
        let Some(triangle) = system.recipe_named("test.triangle") else {
            panic!("the triangle is declared");
        };
        assert_eq!(
            system.request(device, triangle, AxisValues(1), Need::ForLoad, OwnerKey(1)),
            Err(ShaderError::PipelinesFull)
        );
        assert_eq!(system.waiting(), (3, 0));
        assert_eq!(gate.failed(), 0);
        // Refused for now: nothing kept, the entries wait in the queue, the gate closed.
        for _ in 0..3 {
            let _ = system.serve(device, &[], false);
        }
        assert!(system.awaits_room());
        assert_eq!(system.waiting(), (3, 0));
        assert_eq!(system.pipelines().count(), 0);
        assert!(!gate.is_open());
        assert_eq!(gate.failed(), 0);
        // The fillers given back: places free once the card passed them.
        for filler in fillers {
            assert_eq!(device.release_pipeline(filler), Ok(()));
        }
        until_open_by_the_ends(&mut system, device, &ends, host);
        assert_eq!(gate.failed(), 0);
        assert_eq!(system.waiting(), (0, 0));
        assert_eq!(system.pipelines().count(), 3);
        assert!(!system.awaits_room());
        // The request parked is answered by the pipeline made.
        let asked = system.request(device, triangle, AxisValues(1), Need::ForLoad, OwnerKey(1));
        assert_eq!(
            asked.map(|resolved| resolved.quality),
            Ok(PipelineQuality::Specialized)
        );
    });
}

/// A table of pipelines of the layer smaller than the inventory, with nothing that may give a
/// place back (no creation in flight, nothing forgotten, nothing waiting for the card): the
/// entries left in the queue of the gate fail with `shader.pipelines_full`, the gate opens and
/// the loading ends on their fallbacks, counted. Fault seen failing: a gate never open, a loading
/// without end.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_table_smaller_than_the_inventory_ends_the_loading() {
    on_device_with(lowest_table(), |shaders, device, host| {
        let mut system = system_of(config());
        let _ = load(&mut system, device, package_of(shaders));
        let _ = fill_the_table(&system, device, host);
        assert_eq!(system.prepare_inventory(), 3);
        let gate = system.gate();
        // A request of an entry of the gate, refused for lack of a place: parked, its entry kept.
        let Some(triangle) = system.recipe_named("test.triangle") else {
            panic!("the triangle is declared");
        };
        assert_eq!(
            system.request(device, triangle, AxisValues(1), Need::ForLoad, OwnerKey(1)),
            Err(ShaderError::PipelinesFull)
        );
        assert_eq!(system.parked_count(), 1);
        let asked = device.pipeline_counts().asked;
        let _ = system.serve(device, &[], false);
        assert!(gate.is_open());
        assert_eq!(gate.failed(), 3);
        assert_eq!(system.counts().failed_for_room, 3);
        assert_eq!(system.waiting(), (0, 0));
        assert_eq!(system.pipelines().count(), 0);
        // The request parked fails with its entry: no bytes held back, no gate entered again.
        assert_eq!(system.parked_count(), 0);
        // The point of service asked the layer once: the head of the queue and its fallback.
        assert!(device.pipeline_counts().asked - asked <= 2);
    });
}

/// `trim_gives_back_unowned_pipelines` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2, `docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/001-shaders-et-pipelines-sommaire-et-validation.md` amendment
/// 4): `shader.trim` forgets the specialized pipelines no owner asks and no entry of a loaded
/// inventory names; an owned one, one the inventory prepared, and the fallbacks of a loaded recipe
/// stay. A pipeline forgotten stays with the layer, drawn, until a table that no longer names it
/// is published; then it is given back, stale for every caller and counted released. The
/// pipelines of a package unloaded go the same way. Fault seen failing: a pipeline given back while
/// the table the passes read still names it, or one forgotten by the module and kept by the layer.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn trim_gives_back_unowned_pipelines() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        // The inventory prepares the variant with branches of the triangle and the kernel only.
        let bytes = package_with(
            shaders,
            test_recipes(shaders),
            vec![shipped(0, 0, 10), shipped(1, 0, 900)],
        );
        let package = load(&mut system, device, bytes);
        assert_eq!(system.prepare_inventory(), 2);
        let Some(triangle) = system.recipe_named("test.triangle") else {
            panic!("the triangle is declared");
        };
        // The variant 1, asked during the loading, by a content that lets it go later.
        let asked = system.request(device, triangle, AxisValues(1), Need::ForLoad, OwnerKey(1));
        let Ok(asked) = asked else {
            panic!("the variant 1 is asked: {asked:?}");
        };
        until_open(&mut system, device, host);
        system.mark_loading_done();
        assert_eq!(asked.quality, PipelineQuality::Specialized);
        let made = system.pipelines().count();
        let released = device.pipeline_counts().released;
        // Owned, it stays.
        assert_eq!(system.trim(), 0);
        assert_eq!(system.release(device.id(), OwnerKey(1)), 1);
        // No content asks it: forgotten by the module, still drawn until a table without it.
        assert_eq!(system.trim(), 1);
        assert_eq!(system.pipelines().count(), made - 1);
        assert_eq!(system.trim(), 0);
        let _ = system.serve(device, &[], false);
        assert_eq!(device.pipeline_state(asked.pipeline), PipelineState::Ready);
        assert_eq!(device.pipeline_counts().released, released);
        // The table that no longer names it published: given back, stale for every caller.
        let (_, _, _, build) = system.table_builder();
        system.table_published(build);
        assert!(system.give_back_due());
        let _ = system.serve(device, &[], false);
        assert!(!system.give_back_due());
        assert_eq!(device.pipeline_counts().released, released + 1);
        assert_eq!(
            device.pipeline_state(asked.pipeline),
            PipelineState::Failed {
                error: GpuError::StaleHandle { object: "pipeline" }
            }
        );
        // The package unloaded: its pipelines given back once a table without them is published.
        assert_eq!(system.unload_package(package), Ok(()));
        let _ = system.serve(device, &[], false);
        assert_eq!(device.pipeline_counts().released, released + 1);
        let (_, _, _, build) = system.table_builder();
        system.table_published(build);
        let _ = system.serve(device, &[], false);
        host();
        assert_eq!(
            device.pipeline_counts().released,
            released + u64::try_from(made).unwrap_or(u64::MAX)
        );
    });
}

/// A pipeline forgotten that a pipeline held still falls back on waits without a due of service
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`: never a period); the layer wakes the watchers of the ends as it takes a
/// pipeline back, and the next point of service gives the fallback back. Fault seen failing: a
/// wake every `shader.prepare.retry_ms` for the whole session while the fallback is held.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_forgotten_fallback_held_waits_for_the_layer_without_a_period() {
    on_device(|shaders, device, host| {
        let ends = device.watch_pipeline_ends(WakeHandle::of_current_thread());
        let mut system = system_of(config());
        let package = load(&mut system, device, package_of(shaders));
        assert_eq!(system.prepare_inventory(), 3);
        until_open(&mut system, device, host);
        let Some(triangle) = system.recipe_named("test.triangle") else {
            panic!("the triangle is declared");
        };
        let Some(branching) = system
            .pipelines()
            .find(|line| line.quality == PipelineQuality::Branching && line.recipe == triangle)
            .map(|line| line.pipeline)
        else {
            panic!("the variant with branches of the triangle is made");
        };
        // A pipeline the module does not know holds the variant with branches as its fallback.
        let holder = system.create_apart(
            device,
            triangle,
            1,
            PipelineFallbacks {
                branching: Some(branching),
                neutral: None,
            },
        );
        let Ok(holder) = holder else {
            panic!("the holder is asked: {holder:?}");
        };
        let made = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            host();
            device.pipeline_state(holder) == PipelineState::Ready
        });
        assert!(made, "the holder is made");
        let released = device.pipeline_counts().released;
        assert_eq!(system.unload_package(package), Ok(()));
        let (_, _, _, build) = system.table_builder();
        system.table_published(build);
        let _ = system.serve(device, &[], false);
        // Every pipeline of the package given back but the fallback held: owed, without a due.
        assert_eq!(device.pipeline_counts().released, released + 2);
        assert!(system.give_back_held());
        assert!(!system.give_back_due());
        // The holder given back: a point of service the layer did not wake for it tries nothing.
        assert_eq!(device.release_pipeline(holder), Ok(()));
        let _ = system.serve(device, &[], false);
        assert_eq!(device.pipeline_counts().released, released + 3);
        assert!(system.give_back_held());
        // The service point of the layer wakes the watchers once, saying pipelines given back:
        // the fallback given back at the next point of service.
        let mut ended: Vec<PipelineId> = Vec::new();
        let _ = ends.take(&mut ended);
        host();
        assert!(ends.take_given_back());
        system.note_given_back();
        let _ = system.serve(device, &[], false);
        assert_eq!(device.pipeline_counts().released, released + 4);
        assert!(!system.give_back_held());
        assert!(!system.give_back_due());
    });
}

/// The test shaders as a second package: its recipes renamed (`test.triangle.second`,
/// `test.kernel.second`), its whole inventory.
fn second_package(shaders: &super::TestShaders) -> t3dd_shader_package::PackageBytes {
    let mut recipes = test_recipes(shaders);
    for recipe in &mut recipes {
        recipe.name.push_str(".second");
    }
    package_with(
        shaders,
        recipes,
        vec![shipped(0, 0, 10), shipped(0, 1, 20), shipped(1, 0, 900)],
    )
}

/// A pipeline given back by the module whose creation had failed frees its place at once
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 2, no native object): a package unloaded during the loading, on a
/// table full, makes the creations waiting for a place asked again in the same point of service,
/// never failed. Fault seen failing: the wait noted before taken for the answer of the layer, and
/// every entry of the gate failed while a place was free.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_place_freed_by_a_failed_pipeline_is_taken_at_once() {
    on_device_spawning(lowest_table(), |shaders, device, host, spawner| {
        let worker = HeldWorker::default();
        let _let_go = Lift::releasing(&worker.go);
        let mut system = system_of(config());
        // A package whose triangle the layer refuses before any call (its pushed data past the
        // device), each refusal holding a place; its kernel is made.
        let mut refused = package_value(
            shaders,
            test_recipes(shaders),
            vec![shipped(0, 0, 10), shipped(0, 1, 20)],
        );
        refused.interfaces[0].push_bytes = 1 << 20;
        let first = load(&mut system, device, written(&refused));
        assert_eq!(system.prepare_inventory(), 2);
        until_open(&mut system, device, host);
        let gate = system.gate();
        assert_eq!(gate.failed(), 2);
        let _ = fill_the_table(&system, device, host);
        // A second package, its entries in the gate, a request for the loading refused for lack
        // of a place.
        let second = load(&mut system, device, second_package(shaders));
        assert_eq!(system.prepare_package_inventory(second), 3);
        let Some(triangle) = system.recipe_named("test.triangle.second") else {
            panic!("the triangle of the second package is declared");
        };
        assert_eq!(
            system.request(device, triangle, AxisValues(1), Need::ForLoad, OwnerKey(1)),
            Err(ShaderError::PipelinesFull)
        );
        assert!(system.awaits_room());
        // The first package unloaded: its failed pipelines given back, their places free at once.
        assert_eq!(system.unload_package(first), Ok(()));
        let (_, _, _, build) = system.table_builder();
        system.table_published(build);
        // What is asked stays in flight while it is counted, its worker held.
        worker.hold(spawner);
        let _ = system.serve(device, &[], false);
        assert_eq!(system.counts().failed_for_room, 0);
        // The head of the queue asked with its fallback: the two places freed taken.
        assert!(
            system.waiting().1 >= 1,
            "a creation of the second package in flight"
        );
        assert_eq!(gate.failed(), 2);
    });
}

/// A fallback forgotten and held frees no place: on a table full with nothing else that may give
/// one back, the layer is asked once more, and its refusal fails the entries left in the gate,
/// the loading ending on their fallbacks. Fault seen failing: a forgotten fallback held counted
/// for ever as a place to come, the gate never open.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_held_fallback_lets_a_full_table_end_the_loading() {
    on_device_with(lowest_table(), |shaders, device, host| {
        let mut system = system_of(config());
        let first = load(&mut system, device, package_of(shaders));
        assert_eq!(system.prepare_inventory(), 3);
        until_open(&mut system, device, host);
        let Some(triangle) = system.recipe_named("test.triangle") else {
            panic!("the triangle is declared");
        };
        let Some(branching) = system
            .pipelines()
            .find(|line| line.quality == PipelineQuality::Branching && line.recipe == triangle)
            .map(|line| line.pipeline)
        else {
            panic!("the variant with branches of the triangle is made");
        };
        // A pipeline the module does not know holds the variant with branches as its fallback.
        let holder = system.create_apart(
            device,
            triangle,
            1,
            PipelineFallbacks {
                branching: Some(branching),
                neutral: None,
            },
        );
        assert!(holder.is_ok());
        let second = load(&mut system, device, second_package(shaders));
        // The first package unloaded: all given back but the fallback held, the card past them.
        assert_eq!(system.unload_package(first), Ok(()));
        let (_, _, _, build) = system.table_builder();
        system.table_published(build);
        let _ = system.serve(device, &[], false);
        assert!(system.give_back_held());
        let passed = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            host();
            device.pipeline_counts().retiring == 0
        });
        assert!(passed, "the card passed the pipelines given back");
        let _ = fill_the_table_with(&system, device, host, "test.kernel.second");
        assert_eq!(system.prepare_package_inventory(second), 3);
        let gate = system.gate();
        let _ = system.serve(device, &[], false);
        assert!(system.give_back_held());
        assert!(gate.is_open());
        assert_eq!(system.counts().failed_for_room, 3);
        assert_eq!(system.waiting(), (0, 0));
    });
}

/// A pipeline given back frees, in the same giving back, the fallback it held: the variant with
/// branches of a recipe, refused while its specialized variant holds it, is tried again in the
/// same pass once that variant is given back. Fault seen failing: the fallback marked held and
/// skipped until the next wake of the layer, counted as a place to come, a full table failing the
/// gate meanwhile.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn a_fallback_freed_by_its_holder_is_given_back_at_once() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        let package = load(&mut system, device, package_of(shaders));
        assert_eq!(system.prepare_inventory(), 3);
        until_open(&mut system, device, host);
        let made = system.pipelines().count();
        let released = device.pipeline_counts().released;
        assert_eq!(system.unload_package(package), Ok(()));
        let (_, _, _, build) = system.table_builder();
        system.table_published(build);
        let _ = system.serve(device, &[], false);
        assert_eq!(
            device.pipeline_counts().released,
            released + u64::try_from(made).unwrap_or(u64::MAX)
        );
        assert!(!system.give_back_held());
    });
}
