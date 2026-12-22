//! The packages refused, kept with their path and their reason until they load: what
//! `shader.status`, `shader.package.list` and `shader.package.load` say of them. An event is heard
//! only by who follows it already, and a refusal of the opening comes before anyone does.

use std::collections::VecDeque;
use std::path::{Path, PathBuf};

use t3dd_shader_package::PackageError;

use crate::error::{RELOAD_REMEDY, ShaderError};

/// One package refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Refusal {
    /// The path read: a package, or a folder that could not be listed.
    pub(crate) path: PathBuf,
    /// The same path made absolute: what two spellings of one path share.
    place: PathBuf,
    /// Why.
    pub(crate) error: ShaderError,
    /// Whether a loaded package waits for the bytes read again: kept until it has them, or is
    /// unloaded.
    loaded: bool,
}

impl Refusal {
    /// What a person does of it.
    pub(crate) fn remedy(&self) -> &'static str {
        // A limit raised is enough: the reading is asked again by the setting that changes.
        let too_large = matches!(
            self.error,
            ShaderError::Package(PackageError::TooLarge { .. })
        );
        if self.loaded && !too_large {
            RELOAD_REMEDY
        } else {
            self.error.remedy()
        }
    }
}

/// `path` made absolute, without a look at the disk.
pub(crate) fn place_of(path: &Path) -> PathBuf {
    std::path::absolute(path).unwrap_or_else(|_| path.to_path_buf())
}

/// The packages refused that did not load since, the last refused last: one entry per path.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct Refusals {
    kept: VecDeque<Refusal>,
}

impl Refusals {
    /// Keeps the refusal of `path`, in the place of the one before of the same path; past `most`,
    /// the oldest are forgotten. Whether it is news: `false` when the same refusal of the same path
    /// was kept already.
    pub(crate) fn note(
        &mut self,
        path: &Path,
        error: ShaderError,
        loaded: bool,
        most: usize,
    ) -> bool {
        let place = place_of(path);
        let known = self.kept.iter().any(|refusal| {
            refusal.place == place && refusal.error == error && (refusal.loaded || !loaded)
        });
        let loaded = loaded
            || self
                .kept
                .iter()
                .any(|refusal| refusal.loaded && refusal.place == place);
        self.kept.retain(|refusal| refusal.place != place);
        self.kept.push_back(Refusal {
            path: path.to_path_buf(),
            place,
            error,
            loaded,
        });
        self.bound(most);
        !known
    }

    /// Keeps the `most` last refusals, the oldest given up.
    pub(crate) fn bound(&mut self, most: usize) {
        let over = self.kept.len().saturating_sub(most);
        self.kept.drain(..over);
    }

    /// Forgets the refusal of `path`: it loaded.
    pub(crate) fn forget(&mut self, path: &Path) {
        if !self.kept.is_empty() {
            let place = place_of(path);
            self.kept.retain(|refusal| refusal.place != place);
        }
    }

    /// Forgets the refusal of `path`, whose package is loaded and whose file is whole again, unless
    /// it is the one of the bytes that package still waits for.
    pub(crate) fn forget_unloaded(&mut self, path: &Path) {
        let place = place_of(path);
        self.kept
            .retain(|refusal| refusal.loaded || refusal.place != place);
    }

    /// Forgets that the loaded package of `path` waits for its bytes: it is unloaded.
    pub(crate) fn unloaded(&mut self, path: &Path) {
        let place = place_of(path);
        self.kept
            .retain(|refusal| !refusal.loaded || refusal.place != place);
    }

    /// Forgets the refusal of the folder `folder`, listed now, and those of the packages it holds
    /// no more; one of `files`, the packages it holds, is kept until its own reading ends, and one
    /// of a loaded package that waits for its bytes until it has them.
    pub(crate) fn listed(&mut self, folder: &Path, files: &[PathBuf]) {
        if self.kept.is_empty() {
            return;
        }
        let folder = place_of(folder);
        let files: Vec<PathBuf> = files.iter().map(|file| place_of(file)).collect();
        self.kept.retain(|refusal| {
            refusal.loaded
                || (refusal.place != folder
                    && (refusal.place.parent() != Some(&folder) || files.contains(&refusal.place)))
        });
    }

    /// The last refusal of `path`, or of a package of the folder `path`.
    pub(crate) fn of(&self, path: &Path) -> Option<&Refusal> {
        let place = place_of(path);
        self.kept
            .iter()
            .rev()
            .find(|refusal| refusal.place == place || refusal.place.parent() == Some(&place))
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

    /// What to do follows the cause: the text of a refusal never sends to a second one. Fault seen
    /// failing: one hint for every refusal of the reading, a package too large told to look at the
    /// rights of its file.
    #[test]
    fn each_cause_says_what_mends_it() {
        for (error, names) in [
            (
                ShaderError::Package(PackageError::TooLarge {
                    bytes: 2,
                    max_bytes: 1,
                }),
                "shader.package.max_bytes",
            ),
            (ShaderError::Package(PackageError::NotAFile), "folder"),
        ] {
            assert!(
                error.remedy().contains(names),
                "{error}: {}",
                error.remedy()
            );
        }
    }

    /// The refusals kept are those still true: one per path, forgotten once the package loads or
    /// leaves its folder, the oldest given up past the bound; the same refusal again is no news.
    /// Two spellings of a path are one. The bytes a loaded package waits for are asked by its
    /// unloading, and that refusal outlives its file read whole again.
    /// Faults seen failing: a package loaded still said refused; a list that grows at each reading.
    #[test]
    fn a_refusal_is_kept_until_its_package_loads() {
        let seal = ShaderError::PackageRefused {
            part: crate::error::SEAL_PART,
        };
        let mut refusals = Refusals::default();
        assert!(refusals.note(Path::new("game/a"), ShaderError::NoDevice, false, 3));
        assert!(refusals.note(Path::new("game/b"), seal, false, 3));
        assert!(
            refusals.note(Path::new("game/a"), seal, false, 3),
            "another cause"
        );
        assert!(
            !refusals.note(Path::new("game/a"), seal, false, 3),
            "no news"
        );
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
        refusals.forget(&place_of(Path::new("game/a")));
        assert_eq!(
            refusals.last().map(|kept| &*kept.path),
            Some(Path::new("game/b"))
        );
        assert!(refusals.note(Path::new("other/c"), seal, false, 3));
        refusals.listed(Path::new("game"), &[PathBuf::from("game/b")]);
        assert_eq!(refusals.iter().count(), 2, "the folder holds it still");
        refusals.listed(Path::new("game"), &[]);
        assert_eq!(refusals.iter().count(), 1, "the folder holds it no more");
        for name in ["d", "e", "f"] {
            assert!(refusals.note(Path::new(name), seal, false, 3));
        }
        assert_eq!(refusals.iter().count(), 3);
        assert_eq!(
            refusals.of(Path::new("other/c")),
            None,
            "the oldest given up"
        );
        assert!(
            refusals.note(Path::new("d"), seal, true, 3),
            "bytes awaited"
        );
        refusals.forget_unloaded(Path::new("d"));
        refusals.forget_unloaded(Path::new("e"));
        let left: Vec<_> = refusals.iter().map(|kept| &*kept.path).collect();
        assert_eq!(left, [Path::new("f"), Path::new("d")]);
        assert_eq!(
            refusals.last().map(Refusal::remedy),
            Some(RELOAD_REMEDY),
            "a loading alone would be refused"
        );
        let large = ShaderError::Package(PackageError::TooLarge {
            bytes: 2,
            max_bytes: 1,
        });
        assert!(refusals.note(Path::new("d"), large, false, 3));
        assert_eq!(
            refusals.last().map(Refusal::remedy),
            Some(large.remedy()),
            "unloaded, it would be lost"
        );
        refusals.forget_unloaded(Path::new("d"));
        refusals.listed(Path::new("."), &[]);
        let left: Vec<_> = refusals.iter().map(|kept| &*kept.path).collect();
        assert_eq!(
            left,
            [Path::new("d")],
            "still awaited, its file gone or not"
        );
        refusals.unloaded(Path::new("d"));
        assert_eq!(refusals.iter().count(), 0, "the package is unloaded");
    }
}
