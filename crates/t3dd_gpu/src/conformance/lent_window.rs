//! A window of the tests lent to a surface, written once for the tests of the realizations and of
//! the crates above them: any shared window that gives the handles of a window and of its display
//! is lent through [`LentWindow`], which is the window type a surface takes (`SurfaceWindow`).

use std::sync::Arc;

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};

use t3dd_collections::NameId;

use crate::tape::format::EXTENT_AXES;
use crate::{
    FinalPath, GpuDevice, GpuError, GpuSurface, SurfaceColorSpace, SurfaceDesc, SurfaceTarget,
    SurfaceWindow, TextureFormat,
};

/// A window a test may lend to a surface: it gives the handles of a window and of its display,
/// and is shared between threads.
pub trait LendableWindow: HasWindowHandle + HasDisplayHandle + Send + Sync {}

impl<W: HasWindowHandle + HasDisplayHandle + Send + Sync> LendableWindow for W {}

/// The window of a test, shared, lent to a surface.
pub struct LentWindow(pub Arc<dyn LendableWindow>);

impl HasWindowHandle for LentWindow {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        self.0.window_handle()
    }
}

impl HasDisplayHandle for LentWindow {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        self.0.display_handle()
    }
}

impl SurfaceWindow for LentWindow {}

/// The surface `name` the tests of a window make on `window` with `device`: of `extent` and
/// `format`, opaque, in sRGB of the standard range, on the path `copy`, its images and its mode of
/// presentation those the realization chooses.
///
/// # Errors
///
/// The refusal of the surface.
pub fn window_surface(
    device: &GpuDevice,
    window: Arc<dyn LendableWindow>,
    name: NameId,
    extent: [u32; EXTENT_AXES],
    format: TextureFormat,
) -> Result<GpuSurface, GpuError> {
    device.create_surface(
        SurfaceTarget::Window(Box::new(LentWindow(window))),
        &SurfaceDesc {
            name,
            extent,
            format,
            color_space: SurfaceColorSpace::Srgb,
            extended_range: false,
            opaque: true,
            wants: FinalPath::Copy,
            images: None,
            present_mode: None,
        },
    )
}
