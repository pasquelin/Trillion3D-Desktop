//! The window of preparation (`docs/design/ordonnanceur.md` amendment 72): what kind of window
//! is open, as the one who opens it says. The window itself comes with the lot that writes it;
//! its kind is shared from now on with the window of loading of the modules
//! (`docs/design/core.md` amendment 90 point 2 (a)), which names it when it opens.

use t3dd_reflect::Reflect;

/// The kind of a window of preparation, as the one who opens it says it: one enumeration for
/// the window of loading of the modules and for the window of preparation of the scheduler.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, Reflect)]
#[reflect(name = "task.window_kind")]
pub enum WindowKind {
    /// No track of simulation plays: the screen of loading.
    #[default]
    LoadingScreen,
    /// A window opened while the game plays: a progressive loading.
    InPlay,
}

impl WindowKind {
    /// Its name, as the arguments of the commands write it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::LoadingScreen => "loading_screen",
            Self::InPlay => "in_play",
        }
    }
}
