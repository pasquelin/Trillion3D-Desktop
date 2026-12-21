//! The settings of the windows, each declared once with its default, its bounds, its sources and
//! when it takes effect (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/026-presentation-surface-de-commande.md` §9; `reglages.md` §3.3).

mod base;

pub use base::{
    ClosePolicy, TITLE_MAX_BYTES_LEAST, TITLE_MAX_BYTES_MOST, WINDOW_MAX_MOST, WindowBaseSettings,
    WindowDisplaySettings, WindowModeKind, WindowScrollSettings,
};
