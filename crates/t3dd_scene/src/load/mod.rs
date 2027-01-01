//! Loading: a job in steps that reads a document block by block, helped by one job per slice of
//! its file, resolves it and plans its
//! projection off the frame; what it reports; the blocks of the modules the host does not
//! take; the peak it reaches, estimated before it starts.
//!
//! Written by the lot scene-L4 (docs/specs/P1-coeur-du-moteur/006-scenes-et-sauvegarde/005-projection-chargement-et-enregistrement.md §3.12, §3.18, §6).

mod estimate;
mod hosts;
mod job;
mod report;
mod slices;

pub use estimate::{LoadAdmission, admit_loading, estimate_peak};
pub use hosts::ModulesNotHosted;
pub use job::{LoadJob, LoadRequest};
pub use report::{IssueDocument, LoadIssue, LoadReport};
pub use slices::DecodeSlices;
