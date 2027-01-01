//! The settings of the scene, each declared once with its default and its bounds, by the
//! derivation of `t3dd_settings` (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/009-surface-de-commande.md §9, `001-socle-du-moteur-et-reglages/197-reglages-decision-019-je-veux-pas-de-valeurs-en-dur.md`).
//!
//! One file per lot that declares
//! (`001-socle-du-moteur-et-reglages/194-reglages-decision-019-2-reglages-amendement-19-suite-2.md`
//! point 13): a declaration is born with its reader, and no file is shared between two lots.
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
pub use merge::SceneMergeSettings;
pub use save::{
    SaveMigrate, SceneFileSettings, SceneInlineArraySettings, SceneSaveSettingSets,
    SceneSaveSettings,
};
