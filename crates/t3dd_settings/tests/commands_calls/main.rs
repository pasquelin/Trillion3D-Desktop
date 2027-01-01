//! The commands `setting.*` (`docs/specs/P1-coeur-du-moteur/001-socle-du-moteur-et-reglages/171-reglages-surface-de-commande.md` §9, `001-socle-du-moteur-et-reglages/191-reglages-decision-016-validation.md`; lot L4b), called as
//! a client calls them: through the registry of commands, the boundary of the main track, the
//! service batch that lends the settings service, and the jobs of the files.

mod admin_writes;
mod all_projects;
#[cfg(feature = "author-files")]
mod author;
mod choice_lists;
mod exchange;
mod fact_limit;
#[cfg(feature = "author-files")]
mod files;
mod host;
mod keyed;
mod later;
mod order;
#[path = "../choices/pick_choice.rs"]
mod pick_choice;
mod plain_hosts;
mod player;
#[cfg(feature = "author-files")]
mod profile_tables;
mod public_answers;
mod surface;
mod way_back;
