//! The sealed tests of what the module takes of the layer by `gpu.md` amendment 78 (lot
//! `gpu-pipelines-vie`): the gate opened by the ends of the creations the layer gives, never by a
//! reading of every creation in flight; the pipelines no content asks given back by
//! `shader.trim`, and those of a package unloaded given back at the next point of service.

use core::time::Duration;

use t3dd_base::test_support::{TEST_WAIT_LIMIT, until_within};
use t3dd_frame::conductor::WakeHandle;
use t3dd_gpu::{GpuError, PipelineId, PipelineState};

use super::load::package_of;
use super::system::{config, load, on_device, system_of, until_open};
use crate::recipe::{AxisValues, Need, OwnerKey, PipelineQuality};

/// `shader_gate_opens_without_polling` (amendment 78 line 1, `shaders-et-pipelines.md` amendment
/// 3 point 15): the gate opens on the ends the layer gives, one at a time as `in_flight` allows;
/// a point of service given no end reads no creation, so that a creation ended but not told
/// leaves the gate as it is. Fault seen failing: a point of service that reads every creation in
/// flight, as the polling did.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn shader_gate_opens_without_polling() {
    on_device(|shaders, device, host| {
        let ends = device.watch_pipeline_ends(WakeHandle::of_current_thread());
        let mut system = system_of(config());
        let _ = load(&mut system, device, package_of(shaders));
        assert_eq!(system.prepare_inventory(), 3);
        let gate = system.gate();
        // The first creation handed to the layer (one in flight at most).
        let _ = system.serve(device, &[], false);
        assert_eq!(system.waiting(), (2, 1));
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
        let mut ended: Vec<PipelineId> = Vec::new();
        let opened = until_within(TEST_WAIT_LIMIT, Duration::ZERO, &mut || {
            host();
            let reread = ends.take(&mut ended);
            let _ = system.serve(device, &ended, reread);
            ended.clear();
            gate.is_open()
        });
        assert!(opened, "the gate opens: {} still pending", gate.pending());
        assert_eq!(gate.failed(), 0);
        assert_eq!(system.waiting(), (0, 0));
    });
}

/// `trim_gives_back_unowned_pipelines` (amendment 78 line 2): `shader.trim` gives back to the
/// layer the specialized pipelines no content asks, which the layer then says stale and counts
/// released; an owned one and the fallbacks of a loaded recipe stay. The pipelines of a package
/// unloaded are given back at the next point of service. Fault seen failing: the pipelines counted
/// and kept, or forgotten by the module while the layer kept them.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn trim_gives_back_unowned_pipelines() {
    on_device(|shaders, device, host| {
        let mut system = system_of(config());
        let package = load(&mut system, device, package_of(shaders));
        assert_eq!(system.prepare_inventory(), 3);
        until_open(&mut system, device, host);
        system.mark_loading_done();
        let specialized: Vec<PipelineId> = system
            .pipelines()
            .filter(|line| line.quality == PipelineQuality::Specialized)
            .map(|line| line.pipeline)
            .collect();
        assert_eq!(specialized.len(), 1, "the variant 1 of the triangle");
        let made = system.pipelines().count();
        let released = device.pipeline_counts().released;
        // Owned, it stays.
        let Some(triangle) = system.recipe_named("test.triangle") else {
            panic!("the triangle is declared");
        };
        let owned = system.request(device, triangle, AxisValues(1), Need::OnDemand, OwnerKey(1));
        assert_eq!(owned.map(|resolved| resolved.pipeline), Ok(specialized[0]));
        assert_eq!(system.trim(device), 0);
        assert_eq!(system.release(device.id(), OwnerKey(1)), 1);
        // No content asks it: given back, stale for every caller, forgotten by the module.
        assert_eq!(system.trim(device), 1);
        assert_eq!(device.pipeline_counts().released, released + 1);
        assert_eq!(
            device.pipeline_state(specialized[0]),
            PipelineState::Failed {
                error: GpuError::StaleHandle { object: "pipeline" }
            }
        );
        assert_eq!(system.pipelines().count(), made - 1);
        assert_eq!(system.trim(device), 0);
        // The package unloaded: its pipelines given back at the next point of service.
        assert_eq!(system.unload_package(package), Ok(()));
        let _ = system.serve(device, &[], false);
        host();
        assert_eq!(
            device.pipeline_counts().released,
            released + u64::try_from(made).unwrap_or(u64::MAX)
        );
    });
}
