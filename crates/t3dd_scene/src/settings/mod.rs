//! The settings of the scene, each declared once with its default and its bounds, by the
//! derivation of `t3dd_settings` (docs/design/scene.md §9, amendment 19).
//!
//! One file per lot that declares (docs/design/reglages.md amendment 19 point 13): a
//! declaration is born with its reader, and no file is shared between two lots.
//!
//! - `document`: the settings the merged lots read (lot levee-scene), `SceneDocumentSettings`;
//! - `load`, `edit`, `save`, `merge`: those of the lots scene-L4, L5, L6 and L10;
//! - `commands`: those of the commands and of the module (lot scene-L7), which inscribes them
//!   all.

mod commands;
mod document;
mod edit;
mod load;
mod merge;
mod save;

pub use document::{
    QUERY_ANCESTOR_WINDOW, QUERY_ANCESTOR_WINDOW_DEFAULT, QUERY_ANCESTOR_WINDOW_LEAST,
    QUERY_ANCESTOR_WINDOW_MOST, SceneCompositionSettings, SceneDiffSettings, SceneDocumentSettings,
    SceneDocumentsSettings, SceneIndexSettings, SceneQuerySettings, SceneSourceKeySettings,
    SettingOutOfRange,
};
pub use edit::SceneEditSettings;
pub use load::{
    OnError, Resume, Reveal, SceneLoadSettingSets, SceneLoadSettings, ScenePlaySettings, StableIds,
};
pub use save::{
    SaveMigrate, SceneFileSettings, SceneInlineArraySettings, SceneSaveSettingSets,
    SceneSaveSettings,
};
