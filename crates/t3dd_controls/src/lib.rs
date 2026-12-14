//! The controls of the interface, each written once (DEC-265): every field, list, tree, table,
//! menu, tab, button and line the editor shows, and that what is made with the engine can take
//! without the editor (docs/design/editeur.md §3.2, §3.5, §3.11).
//!
//! A control keeps its state, made once off the images; `event` gives what the person meant
//! (an intention the host turns into a command); `draw` draws it at the same rectangle on the
//! composed image ([`canvas`]); what opens over the content is described by `surface` and drawn by
//! the host in a window of the system. The look comes from [`widgets::Look`].
//!
//! Work package P3b, lot E1 (`editeur-composants`). Design: `docs/design/editeur.md`.

pub mod canvas;
pub mod font;
pub mod icons;
pub mod numbers;
pub mod settings;
pub mod snapshot;
pub mod text;
pub mod theme;
pub mod variants;
pub mod widgets;

#[cfg(test)]
mod public_surface_tests;

#[cfg(test)]
mod module_tests;

/// Fixed (format): the name of the module, as its manifest declares it: the one its sets are
/// frozen under, and the one the editor puts in force.
pub const MODULE_NAME: t3dd_base::ModuleName = t3dd_base::ModuleName("controls");
