//! How a command of this crate writes a file of the project. The rule of the commands is
//! that a write keeps the previous copy, and the command registry is the one that holds
//! that copy (`PersistCtx::replace_files`, docs/design/commandes.md §3.4.1): the `t3dd` tool
//! gives this crate a writer that goes through it. This crate never writes a project file
//! any other way.

use std::path::Path;

use t3dd_base::EngineError;

/// Writes the files of a project, each replaced whole; the writer keeps the copy it
/// replaces. A command that writes several files writes them in the order it gives them.
pub trait ProjectWriter {
    /// Replaces the file at `path` by `bytes`, creating its directory if needed.
    fn replace_file(&mut self, path: &Path, bytes: &[u8]) -> Result<(), EngineError>;
}
