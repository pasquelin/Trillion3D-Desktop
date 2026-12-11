//! The device and the surface of a test of a window, written once for the tests of the
//! realizations and of the crates above them: a scheduler and a device watched on it
//! ([`watched_device`]), and a surface made on any shared window that gives the handles of a
//! window and of its display ([`window_surface`]), lent through a window type a surface takes.

use core::fmt;
use std::sync::Arc;

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};

use t3dd_collections::NameId;
use t3dd_tasks::{NativeThreads, Scheduler, SchedulerConfig, TaskError};
use t3dd_topology::CpuTopology;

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
struct LentWindow(Arc<dyn LendableWindow>);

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

/// Why [`watched_device`] gave no device.
#[derive(Debug)]
pub enum WatchRefusal {
    /// The scheduler did not start.
    Scheduler(TaskError),
    /// The device did not open.
    Device(GpuError),
    /// Its watcher did not start.
    Watcher(GpuError),
}

impl fmt::Display for WatchRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Scheduler(error) => write!(f, "a scheduler: {error}"),
            Self::Device(error) => write!(f, "a device: {error:?}"),
            Self::Watcher(error) => write!(f, "the watcher: {error:?}"),
        }
    }
}

/// A scheduler started with `config` on the machine `topology`, on the threads of the system, and
/// the device `open` gives, its watcher started on that scheduler; `None` when `open` gives none
/// (no adapter at the floor). The scheduler comes first: on any early return the device, whose
/// watcher runs on it, goes before it, and a caller that keeps both lets the device go first.
///
/// # Errors
///
/// The refusal of the scheduler, of the opening or of the watcher.
pub fn watched_device(
    config: &SchedulerConfig,
    topology: &CpuTopology,
    open: &dyn Fn() -> Result<Option<GpuDevice>, GpuError>,
) -> Result<Option<(Scheduler, Arc<GpuDevice>)>, WatchRefusal> {
    let scheduler = Scheduler::start_with(config, topology, Box::new(NativeThreads))
        .map_err(WatchRefusal::Scheduler)?;
    let Some(device) = open().map_err(WatchRefusal::Device)? else {
        return Ok(None);
    };
    let device = Arc::new(device);
    device
        .start_watch_on(&scheduler)
        .map_err(WatchRefusal::Watcher)?;
    Ok(Some((scheduler, device)))
}
