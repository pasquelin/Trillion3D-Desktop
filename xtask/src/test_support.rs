//! What the tests of several modules share: a directory that lasts one test.

use std::env;
use std::fs;
use std::path::{Path, PathBuf};
use std::process;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::error::{Error, Result};

/// Numbers the directories of one test process, so that two tests never share one.
static NEXT_DIRECTORY: AtomicUsize = AtomicUsize::new(0);

/// A directory of the system's temporary directory, removed with everything it holds
/// when the test that created it ends.
pub struct TemporaryDirectory {
    path: PathBuf,
}

impl TemporaryDirectory {
    /// Creates an empty directory whose name carries `label`.
    pub fn create(label: &str) -> Result<Self> {
        let number = NEXT_DIRECTORY.fetch_add(1, Ordering::Relaxed);
        let name = format!("xtask-test-{label}-{}-{number}", process::id());
        let path = env::temp_dir().join(name);
        fs::create_dir(&path).map_err(Error::io("create directory", &path))?;
        Ok(Self { path })
    }

    /// The directory.
    pub fn path(&self) -> &Path {
        &self.path
    }

    /// Writes a file under the directory, creating the directories that lead to it.
    pub fn write(&self, relative: &str, content: &str) -> Result<()> {
        let path = self.path.join(relative);
        if let Some(parent) = path.parent() {
            fs::create_dir_all(parent).map_err(Error::io("create directory", parent))?;
        }
        fs::write(&path, content).map_err(Error::io("write", &path))
    }

    /// Reads a file under the directory.
    pub fn read(&self, relative: &str) -> Result<String> {
        let path = self.path.join(relative);
        fs::read_to_string(&path).map_err(Error::io("read", &path))
    }
}

impl Drop for TemporaryDirectory {
    fn drop(&mut self) {
        // A test directory that cannot be removed is left to the system's own cleaning of
        // its temporary directory: the outcome of the test does not depend on it.
        let _ = fs::remove_dir_all(&self.path);
    }
}
