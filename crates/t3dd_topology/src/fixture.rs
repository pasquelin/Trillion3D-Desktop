//! For the tests only: a tree of files written by hand under the temporary folder of the
//! system, as the kernel would write it, removed when dropped.

use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// The values of the tests, written once (the folder `values`): the files the unit tests read.
pub(crate) mod values {
    pub(crate) mod levels;
    pub(crate) mod workers;
}

/// The trees made by this process, to keep their names apart.
static TREES: AtomicU64 = AtomicU64::new(0);

/// A tree of files, removed when dropped.
pub(crate) struct Tree {
    root: PathBuf,
}

impl Tree {
    /// An empty tree, named after `name`, this process and a count.
    pub(crate) fn new(name: &str) -> Self {
        let count = TREES.fetch_add(1, Ordering::Relaxed);
        let root = std::env::temp_dir().join(format!(
            "t3dd_topology_{name}_{}_{count}",
            std::process::id()
        ));
        // A tree left by a run that stopped short is replaced.
        let _ = fs::remove_dir_all(&root);
        if let Err(error) = fs::create_dir_all(&root) {
            panic!("cannot make {}: {error}", root.display());
        }
        Self { root }
    }

    /// The root of the tree.
    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// Writes `text` to the file `path`, under the root, with its folders.
    pub(crate) fn write(&self, path: &str, text: &str) {
        let file = self.root.join(path);
        if let Some(folder) = file.parent()
            && let Err(error) = fs::create_dir_all(folder)
        {
            panic!("cannot make {}: {error}", folder.display());
        }
        if let Err(error) = fs::write(&file, text) {
            panic!("cannot write {}: {error}", file.display());
        }
    }
}

impl Drop for Tree {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.root);
    }
}
