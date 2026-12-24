//! GPU-driven renderer: GPU scene, culling, visibility buffer.
//!
//! Work package P3. Design: `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`.
//!
//! The scene lives on the card. A step publishes what changed of it ([`scene::extract`]); the
//! intake of an image applies it to the model the processor keeps ([`scene::intake`],
//! [`scene::model`]) and plans the copy of 64 bytes per entity that moved
//! ([`scene::step_records`]). The card places the instances, chooses what a view sees, writes
//! itself how much there is to draw (`shaders/`), and the processor records one draw per view.
//!
//! The module `render` ([`module`]) gives each output of a window one contribution for the views
//! asked of it ([`state::RenderModule`], [`view::table::RenderViews`]); another module adds its passes
//! to a section of them ([`view::hooks::SectionHook`]).

pub mod codes;
pub mod commands;
pub mod component;
pub mod cull;
pub mod error;
pub mod helpers;
pub mod module;
pub mod pipelines;
pub mod policy;
pub mod raster;
pub mod scene;
pub mod settings;
pub mod state;
pub mod view;

pub use error::RenderError;
pub use helpers::{GridLines, HelperBatch, HelperDepth, HelperItem, HelperKind};
pub use module::{MODULE, MODULE_NAME};
pub use state::{RenderModule, render_views};
pub use view::camera::{CameraPlace, Projection};
pub use view::desc::{
    ALL_LAYERS, CameraSource, ViewChange, ViewDesc, ViewExtent, ViewKind, ViewOutputId, ViewRules,
};
pub use view::held::HeldCamera;
pub use view::hooks::{HookId, SectionHook, ViewFacts, ViewSection};
pub use view::pane::{Pane, PaneImage, PaneView};
pub use view::resources::ViewResources;
pub use view::table::{OffscreenOutput, RenderViews, ViewImage};

/// The structures shared with the shaders, mirrors of their Slang source.
pub mod shaders {
    pub mod generated;
}

/// The conductor, the stages and the settings of the tests of the frame loop, shared whole.
#[cfg(test)]
#[expect(
    dead_code,
    reason = "the helpers of the tests of the frame loop, shared whole: the tests of a step use their scheduler, their conductor and their stages only"
)]
#[path = "../../t3dd_frame/tests/l2_common/mod.rs"]
mod l2_common;
#[cfg(test)]
mod shared_layout_tests;
