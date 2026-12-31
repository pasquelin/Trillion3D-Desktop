//! For the tests only: a tree of files written by hand under the temporary folder of the
//! system, as the kernel would write it, removed when dropped; and the machine a description
//! of the tests must build (`machine`).

use std::path::Path;

use t3dd_base::test_support::TestFolder;

use crate::description::TopologyDescription;
use crate::topology::CpuTopology;

/// The values of the tests, written once (the folder `values`): the files the unit tests read.
pub(crate) mod values {
    pub(crate) mod levels;
    pub(crate) mod workers;
}

/// A tree of files, removed when dropped.
pub(crate) struct Tree(TestFolder);

impl Tree {
    /// An empty tree, named after `name`, this process and a count.
    pub(crate) fn new(name: &str) -> Self {
        Self(TestFolder::new(&format!("t3dd_topology_{name}")))
    }

    /// The root of the tree.
    pub(crate) fn root(&self) -> &Path {
        self.0.path()
    }

    /// Writes `text` to the file `path`, under the root, with its folders.
    pub(crate) fn write(&self, path: &str, text: &str) {
        t3dd_base::test_support::write_file(&self.root().join(path), text);
    }
}

/// The topology `description` builds; fails with `what` and the refusal when it builds none.
#[track_caller]
pub(crate) fn machine(description: &TopologyDescription, what: &str) -> CpuTopology {
    match CpuTopology::from_description(description) {
        Ok(topology) => topology,
        Err(error) => panic!("{what}: {error}"),
    }
}
