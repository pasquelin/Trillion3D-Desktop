//! The aids drawn over the image of a view, outside its scene: lines, boxes, spheres of lines,
//! arrows, handles, and the grid of the floor
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/005-groupes-de-tramage-et-dessins-indirects.md`
//! §3.18). Who wants some gives batches ([`HelperBatch`]) by `RenderViews::set_helpers`; a batch is
//! one draw. A view without a batch has no pass for them, and batches that do not change cost an
//! image nothing: neither a byte sent nor a command recorded.
//!
//! - `batch`: what is asked, and its form for the card;
//! - `given`: the batches of a view, those of its module and those of the commands;
//! - `feed`: from who gives them to the head of an image, without waiting;
//! - `card`: the records on the card, and the draws of the image under way;
//! - `passes`: the copy, then the draws, in the section `Helpers`;
//! - `grid`: the reckoning of the grid on the processor, for the tests.

pub mod batch;
pub(crate) mod card;
pub(crate) mod feed;
pub(crate) mod given;
#[cfg(any(test, all(feature = "test-support", debug_assertions)))]
pub mod grid;
pub(crate) mod passes;

pub use batch::{GridLines, HelperBatch, HelperDepth, HelperItem, HelperKind};
