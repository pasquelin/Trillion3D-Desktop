//! The packages refused, kept with their path and their reason until they load: what
//! `shader.status`, `shader.package.list` and `shader.package.load` say of them. An event is heard
//! only by who follows it already, and a refusal of the opening comes before anyone does.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use crate::error::ShaderError;

/// One package refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Refusal {
    /// The path read: a package, or a folder that could not be listed.
    pub(crate) path: PathBuf,
    /// Why.
    pub(crate) error: ShaderError,
}

/// The packages refused that did not load since, the last refused last: one entry per path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Refusals {
    kept: VecDeque<Refusal>,
}

impl Refusals {
    /// Keeps the refusal of `path`, in the place of the one before of the same path; past `most`,
    /// the oldest are forgotten.
    pub(crate) fn note(&mut self, path: &Path, error: ShaderError, most: usize) {
        self.forget(path);
        self.kept.push_back(Refusal {
            path: path.to_path_buf(),
            error,
        });
        let over = self.kept.len().saturating_sub(most);
        self.kept.drain(..over);
    }

    /// Forgets the refusal of `path`: it loaded.
    pub(crate) fn forget(&mut self, path: &Path) {
        self.kept.retain(|refusal| refusal.path != path);
    }

    /// Forgets the refusals of the folder `folder` and of its packages: it was listed, and each
    /// package it holds now is read again.
    pub(crate) fn forget_folder(&mut self, folder: &Path) {
        self.kept
            .retain(|refusal| refusal.path != folder && refusal.path.parent() != Some(folder));
    }

    /// The last refusal of `path`, or of a package of the folder `path`.
    pub(crate) fn of(&self, path: &Path) -> Option<&Refusal> {
        self.kept
            .iter()
            .rev()
            .find(|refusal| refusal.path == path || refusal.path.parent() == Some(path))
    }

    /// The last refusal.
    pub(crate) fn last(&self) -> Option<&Refusal> {
        self.kept.back()
    }

    /// The refusals kept, the last refused last.
    pub(crate) fn iter(&self) -> impl Iterator<Item = &Refusal> {
        self.kept.iter()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The refusals kept are those still true: one per path, forgotten once the package loads or
    /// its folder is listed again, the oldest given up past the bound. Faults seen failing: a
    /// package loaded still said refused; a list that grows at each reading.
    #[test]
    fn a_refusal_is_kept_until_its_package_loads() {
        let seal = ShaderError::PackageRefused {
            part: crate::error::SEAL_PART,
        };
        let mut refusals = Refusals::default();
        refusals.note(Path::new("game/a"), ShaderError::NoDevice, 3);
        refusals.note(Path::new("game/b"), seal, 3);
        refusals.note(Path::new("game/a"), seal, 3);
        assert_eq!(refusals.iter().count(), 2, "one per path");
        assert_eq!(
            refusals.of(Path::new("game/a")).map(|kept| kept.error),
            Some(seal)
        );
        assert_eq!(
            refusals.of(Path::new("game")).map(|kept| &*kept.path),
            Some(Path::new("game/a")),
            "a folder gives the last refused of its packages"
        );
        refusals.forget(Path::new("game/a"));
        assert_eq!(
            refusals.last().map(|kept| &*kept.path),
            Some(Path::new("game/b"))
        );
        refusals.note(Path::new("other/c"), seal, 3);
        refusals.forget_folder(Path::new("game"));
        assert_eq!(refusals.iter().count(), 1, "the folder is read again");
        for name in ["d", "e", "f"] {
            refusals.note(Path::new(name), seal, 3);
        }
        assert_eq!(refusals.iter().count(), 3);
        assert_eq!(
            refusals.of(Path::new("other/c")),
            None,
            "the oldest given up"
        );
    }
}
