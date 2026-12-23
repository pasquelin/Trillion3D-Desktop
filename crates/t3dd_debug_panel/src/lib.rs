//! The module `debug_panel`: a panel of measures drawn over the windows of a game in development
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/011-affichage-a-l-ecran-et-latence/004-mires-les-familles-de-l-image-le-cadre.md`
//! §3.15): the images per second really shown, the mean and the worst time between two images, the
//! time the processor and the card spent, the memory of the program and of the card, the size of the
//! image.
//!
//! - `meter`: what the notes of an output give.
//! - `lines`: the figures in words, one table: a figure more is one entry there.
//! - `font`, `picture`: the words as a picture.
//! - `sheet`: the buffer of the card that holds the picture, and the way of a picture to it.
//! - `contribution`: the passes that send the picture and lay it over the image of a window.
//! - `drawer`: the thread that does all the rest, off the image.
//! - `module`: the module, and the windows it follows.
//!
//! A program that shows the figures in an interface of its own runs [`MEASURING`]: the same thread,
//! the same figures and the same commands, without a picture, a buffer or a pass.
//!
//! A module a project chooses, kept to its outputs for development. Hidden (`debug_panel.visible`,
//! or the command `debug_panel.visibility.set`), it has no thread, no pass and no buffer, and nothing of
//! an image is noted for it.

pub(crate) mod commands;
pub(crate) mod contribution;
pub(crate) mod drawer;
pub(crate) mod font;
pub(crate) mod lines;
pub(crate) mod meter;
pub mod module;
pub(crate) mod picture;
pub mod settings;
pub(crate) mod sheet;

pub use module::{DebugPanelModule, MEASURING, MODULE, MODULE_NAME};
pub use settings::DebugPanelSettings;

/// Fixed (format): the journal channel of the module.
pub(crate) const CHANNEL: &str = "debug_panel";
