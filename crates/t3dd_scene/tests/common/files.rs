//! The files of a project, in memory, as the index of the documents reads them. Each test
//! file that builds an index takes this file as a module of its own, by its path: a file of the
//! tests holds only what it uses.

use t3dd_scene::index::DocumentFiles;

/// The files of a project, in memory: a path and its text.
pub struct MemoryFiles(Vec<(String, String)>);

impl MemoryFiles {
    /// The files `files`: each a path and its text.
    pub fn new(files: &[(&str, &str)]) -> Self {
        Self(
            files
                .iter()
                .map(|&(path, text)| (path.to_owned(), text.to_owned()))
                .collect(),
        )
    }

    /// The text of the file `path`.
    pub fn text(&self, path: &str) -> Option<&str> {
        self.0
            .iter()
            .find(|(name, _)| name == path)
            .map(|(_, text)| text.as_str())
    }
}

impl DocumentFiles for MemoryFiles {
    fn list(&mut self, root: &str, found: &mut dyn FnMut(&str)) {
        for (path, _) in &self.0 {
            if path
                .strip_prefix(root)
                .is_some_and(|rest| rest.starts_with('/'))
            {
                found(path);
            }
        }
    }

    fn read_head(&mut self, path: &str, out: &mut String) -> bool {
        out.clear();
        match self.text(path) {
            Some(text) => {
                out.push_str(text);
                true
            }
            None => false,
        }
    }
}
