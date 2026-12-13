//! The settings of the windows, each declared once with its default, its bounds, its sources and
//! when it takes effect (`docs/design/presentation.md` §9; `reglages.md` §3.3).

mod base;

pub use base::{
    ClosePolicy, TITLE_MAX_BYTES_LEAST, TITLE_MAX_BYTES_MOST, WINDOW_MAX_MOST, WindowBaseSettings,
    WindowDisplaySettings, WindowModeKind, WindowScrollSettings,
};
