//! The part of the presentation a device of Metal holds (`docs/design/gpu.md` §3.20, F21).
//!
//! The surface of Metal, its layer on the path `copy`, comes with the second part of the lot
//! `metal-L1`: until then, a surface is refused by its name.

use t3dd_gpu::{
    DeviceSurfaceBackend, FinalPath, GpuError, SurfaceBackend, SurfaceDesc, SurfaceMaking,
    SurfaceTarget,
};
use t3dd_metal_bridge as bridge;

use crate::device::MetalDevice;

impl DeviceSurfaceBackend for MetalDevice {
    fn create_surface(
        &self,
        _target: &SurfaceTarget,
        _desc: &SurfaceDesc,
        _path: FinalPath,
        _making: SurfaceMaking,
    ) -> Result<Box<dyn SurfaceBackend>, GpuError> {
        Err(GpuError::PathBlocked {
            capability: "surface",
            reason: "the surface of Metal comes with the second part of its lot",
        })
    }

    fn on_main_thread(&self) -> bool {
        bridge::main_thread().is_ok()
    }
}
