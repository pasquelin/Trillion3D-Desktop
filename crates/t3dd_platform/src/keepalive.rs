//! What keeps a window of the system alive (`docs/design/presentation.md` §3.7): at most two
//! holders, the main thread, which alone calls the window, and the surface of the presentation,
//! which only reads its handles for the length of its calls (`raw-window-handle` 0.6). A shared
//! hold of infrastructure, off the data of the game: one per window, taken off an image, its
//! holders counted by `window.list`. The last hold is always dropped on the main thread, which
//! drops its own only once the surface is destroyed: a window of the system is never destroyed on
//! another thread (under macOS, that thread would block).

use std::sync::Arc;

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};

/// What a window of a realisation gives: its two handles, to read on any thread.
pub trait NativeHandles: HasWindowHandle + HasDisplayHandle + Send + Sync {}

impl<T: HasWindowHandle + HasDisplayHandle + Send + Sync> NativeHandles for T {}

/// The shared hold of a window of the system.
#[derive(Clone)]
pub struct WindowKeepAlive {
    native: Arc<dyn NativeHandles>,
}

impl core::fmt::Debug for WindowKeepAlive {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("WindowKeepAlive")
            .field("holders", &self.holders())
            .finish()
    }
}

impl WindowKeepAlive {
    /// The first hold of `native`: the main thread's.
    pub fn new(native: Arc<dyn NativeHandles>) -> Self {
        Self { native }
    }

    /// The holders of the window now.
    pub fn holders(&self) -> u32 {
        u32::try_from(Arc::strong_count(&self.native)).unwrap_or(u32::MAX)
    }
}

impl HasWindowHandle for WindowKeepAlive {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        self.native.window_handle()
    }
}

impl HasDisplayHandle for WindowKeepAlive {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        self.native.display_handle()
    }
}
