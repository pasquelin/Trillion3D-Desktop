//! GPU-driven renderer: GPU scene, culling, visibility buffer.
//!
//! Work package P3. Design: `docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/001-renderer-sommaire-et-validation.md`.
//!
//! The scene lives on the card. A step publishes what changed of it ([`scene::extract`]); the
//! intake of an image applies it to the model the processor keeps ([`scene::intake`],
//! [`scene::model`]) and plans the copy of 64 bytes per entity that moved
//! ([`scene::step_records`]). The card places the instances, chooses what a view sees, writes
//! itself how much there is to draw (`shaders/`), and the processor records one draw per view.

pub mod codes;
pub mod commands;
pub mod component;
pub mod cull;
pub mod error;
pub mod pipelines;
pub mod scene;
pub mod settings;
pub mod state;
pub mod view;

/// The structures shared with the shaders, mirrors of their Slang source.
pub mod shaders {
    pub mod generated;
}

#[cfg(test)]
mod shared_layout_tests;
