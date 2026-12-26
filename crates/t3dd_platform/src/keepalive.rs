//! The shared hold of a native window (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/018-presentation-la-fenetre.md` §3.7, amendment 22 point 10).
//!
//! A window of the system is held by the main thread, which alone calls it, by the surface of the
//! graphics card, which only reads its handles during its own calls, and, under Linux, by the thread of a
//! box of files open over it, which reads them to name it to the desktop. The
//! hold is infrastructure, one per window, taken off an image; `window.list` says how many hold a
//! window. The native window is destroyed when the last holder lets go, and the order of the
//! loop makes that last holder the main thread: a surface gives its hold back before the window
//! closes (`SurfaceLine::release`). The thread of a box lets go as its window closes, maybe the last: the
//! systems it serves let any thread destroy a window. A hold keeps the connection to the screen too, which
//! its handles read: it may be let go after the loop ended.

use std::sync::Arc;

use raw_window_handle::{
    DisplayHandle, HandleError, HasDisplayHandle, HasWindowHandle, WindowHandle,
};

/// What a realisation holds of a window: its handles, readable from any thread.
pub trait HeldWindow: HasWindowHandle + HasDisplayHandle + Send + Sync {}

impl<T: HasWindowHandle + HasDisplayHandle + Send + Sync> HeldWindow for T {}

/// The shared hold of one native window: cloned by the surface made on it, dropped by the surface
/// as it ends, on the main thread where the system asks it; cloned under Linux for the thread of a box of
/// files too, which drops it itself.
#[derive(Clone)]
pub struct WindowKeepAlive {
    window: Arc<dyn HeldWindow>,
}

impl WindowKeepAlive {
    /// The hold of `window`, which the realisation keeps a clone of.
    pub fn new(window: Arc<dyn HeldWindow>) -> Self {
        Self { window }
    }

    /// The holders of the window now: the realisation's, each surface's, and that of a box of files.
    pub fn holders(&self) -> u32 {
        t3dd_base::saturated_u32(Arc::strong_count(&self.window))
    }
}

impl core::fmt::Debug for WindowKeepAlive {
    fn fmt(&self, f: &mut core::fmt::Formatter<'_>) -> core::fmt::Result {
        f.debug_struct("WindowKeepAlive")
            .field("holders", &self.holders())
            .finish()
    }
}

impl HasWindowHandle for WindowKeepAlive {
    fn window_handle(&self) -> Result<WindowHandle<'_>, HandleError> {
        self.window.window_handle()
    }
}

impl HasDisplayHandle for WindowKeepAlive {
    fn display_handle(&self) -> Result<DisplayHandle<'_>, HandleError> {
        self.window.display_handle()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conformance::NoHandles;

    /// The holders a window says follow its clones: the realisation's hold, then a surface's.
    /// Fault seen failing: `holders` read as 1 whatever the clones.
    #[test]
    fn the_holders_of_a_window_follow_its_clones() {
        let window: Arc<dyn HeldWindow> = Arc::new(NoHandles);
        let main = WindowKeepAlive::new(window);
        assert_eq!(main.holders(), 1);
        let surface = main.clone();
        assert_eq!(main.holders(), 2);
        drop(surface);
        assert_eq!(main.holders(), 1);
    }
}
