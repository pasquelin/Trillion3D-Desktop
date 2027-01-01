//! What reads again the files `backup.restore` puts back: a layer above this crate holds what some
//! files say (the settings), and this crate does not know it. The host publishes one
//! [`PutBackReader`] with its registry; a host without one puts the files back, and nothing more.

use crate::context::{ControlCtx, EditCtx, JobCtx};
use crate::decl::Prepared;
use crate::error::CommandError;
use crate::persist::{StoragePath, WrittenFiles};

/// An entry of a file put back that is not in force, with why.
#[crate::command_result]
#[reflect(name = "backup.refused_entry", default)]
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PutBackRefused {
    /// The entry, or the file when it is not read at all.
    #[reflect(untrusted)]
    pub name: String,
    /// The code of the refusal.
    #[reflect(trusted)]
    pub code: String,
    /// Why, with the place in the file when there is one.
    #[reflect(untrusted)]
    pub message: String,
}

/// What came of reading again the files put back.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PutBackRead {
    /// The files read again, as `root:path`.
    pub files: Vec<String>,
    /// The entries read that changed.
    pub changed: u32,
    /// What is in a file put back and not in force.
    pub refused: Vec<PutBackRefused>,
}

/// The three steps that read again the files put back, each where `backup.restore` plays it. The
/// state the first hands on reaches the two others; they touch nothing of a file they do not know.
#[derive(Clone, Copy)]
pub struct PutBackReader {
    /// At node S2, before the job: what the job needs, for the file of this path alone when the call
    /// names one. [`Prepared::Later`] when another job holds it.
    pub prepare: fn(Option<&StoragePath>, &mut ControlCtx<'_>) -> Result<Prepared, CommandError>,
    /// In the job, once the files are on the disk. An error is one of the storage that answers
    /// later: a file that does not read is an entry refused, since it is put back all the same.
    pub read: fn(&WrittenFiles, &mut PutBackRead, &mut JobCtx<'_>) -> Result<(), CommandError>,
    /// At node S2, after the job, whatever became of it: what was read put in force, and what
    /// `prepare` took given back.
    pub apply: fn(&mut PutBackRead, &mut EditCtx<'_>) -> Result<(), CommandError>,
}
