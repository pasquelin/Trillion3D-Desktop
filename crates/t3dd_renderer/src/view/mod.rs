//! A view: what it is seen from, what lights it, and the passes that draw it
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/004-vues-et-niveaux-de-detail.md`
//! §3.8, `005-groupes-de-tramage-et-dessins-indirects.md` §3.16).

pub mod camera;
pub(crate) mod contribution;
pub(crate) mod counts;
pub mod culling;
pub mod desc;
pub(crate) mod head;
pub mod held;
pub mod hooks;
pub mod light;
pub mod pane;
pub mod passes;
pub mod resources;
pub mod sections;
pub(crate) mod switches;
pub mod table;
