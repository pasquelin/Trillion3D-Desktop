//! What the tests of the crate share.

use std::io::Read;
use std::path::{Path, PathBuf};

use t3dd_base::EngineError;

use crate::writer::ProjectWriter;

/// A reader of bytes that notes the largest read asked of it.
pub(crate) struct NotingReader<'b> {
    /// The bytes it reads.
    pub(crate) bytes: &'b [u8],
    /// The largest read asked so far.
    pub(crate) largest: usize,
}

impl Read for NotingReader<'_> {
    fn read(&mut self, buf: &mut [u8]) -> std::io::Result<usize> {
        self.largest = self.largest.max(buf.len());
        self.bytes.read(buf)
    }
}

/// A writer that notes the files it is asked to write, and writes none.
#[derive(Default)]
pub(crate) struct NotingWriter(pub(crate) Vec<PathBuf>);

impl ProjectWriter for NotingWriter {
    fn replace_file(&mut self, path: &Path, _bytes: &[u8]) -> Result<(), EngineError> {
        self.0.push(path.to_path_buf());
        Ok(())
    }

    fn create_file(&mut self, path: &Path, bytes: &[u8]) -> Result<bool, EngineError> {
        self.replace_file(path, bytes).map(|()| true)
    }
}
