//! The package of the sealed test shaders as the tooling lays it in its folder: its signed table,
//! its signature, its artifacts by their names. Written once here, for the suite
//! ([`super::SealedShaders`]) and for the sealed tests of the crates above the layer (the kernels,
//! the final pass, the module of the shaders; specs `333-carte-graphique-noyaux-somme-prefixe-et-tri`
//! and `335-affichage-passe-finale-en-sdr`), never by a copy of their own.
//!
//! Off the frame: reading the package reads files and allocates.

use core::fmt;
use std::path::{Path, PathBuf};

use t3dd_collections::ContentHash;
use t3dd_gpu_words::SealTable;

use crate::device::GpuDevice;
use crate::model::error::GpuError;
use crate::pipeline::desc::{SIGNATURE_BYTES, VerifiedPackage};

/// Fixed (format): the variable that names the folder of the sealed test shaders
/// (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/amendements/048-le-sceau-des-shaders-d-essai-dev-test-shaders-seal-la-cle.md` point 5).
pub const TEST_SHADERS_VARIABLE: &str = "T3DD_TEST_SHADERS";
/// Fixed (format): what a case or a test that draws says without them.
pub const NO_TEST_SHADERS: &str = "no sealed test shaders under the key of this build (run cargo xtask call \
     dev.test_shaders.generate and export what it says)";

/// Fixed (format): the file of the signed table of the package.
const TABLE_FILE: &str = "table";
/// Fixed (format): the file of the signature of the table.
const SIGNATURE_FILE: &str = "signature";
/// Fixed (format): the ending of the file of an artifact, after its name.
const ARTIFACT_ENDING: &str = ".metallib";

/// What is wrong in a package that was asked for.
#[derive(Clone, PartialEq, Eq, Debug)]
pub enum PackageFault {
    /// A file of the folder is not there, or is not what its name says: its path, and why.
    Unreadable(String),
    /// An artifact is not in the signed table: its path.
    Unlisted(String),
}

impl fmt::Display for PackageFault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let (file, fault) = match self {
            Self::Unreadable(file) => (file, "is unreadable"),
            Self::Unlisted(file) => (file, "is not in its signed table"),
        };
        write!(
            f,
            "{TEST_SHADERS_VARIABLE} names a package whose {file} {fault}"
        )
    }
}

/// The path of the file `name` of `folder`, as a fault says it.
fn shown(folder: &Path, name: &str) -> String {
    folder.join(name).display().to_string()
}

/// The fault of the file `name` of `folder`, unreadable for `why`.
fn unreadable(folder: &Path, name: &str, why: &dyn fmt::Display) -> PackageFault {
    PackageFault::Unreadable(format!("{} ({why})", shown(folder, name)))
}

/// The bytes of the file `name` of `folder`.
fn file_of(folder: &Path, name: &str) -> Result<Vec<u8>, PackageFault> {
    std::fs::read(folder.join(name)).map_err(|error| unreadable(folder, name, &error))
}

/// The package of the sealed test shaders: its folder, its signed table, read, and its signature.
pub struct SealedPackage {
    folder: PathBuf,
    table: Vec<u8>,
    signature: [u8; SIGNATURE_BYTES],
    /// The hash of each artifact, in the order of the table.
    hashes: Vec<ContentHash>,
}

impl SealedPackage {
    /// The package of the folder [`TEST_SHADERS_VARIABLE`] names; `None` without the variable.
    ///
    /// # Errors
    ///
    /// A file that cannot be read, or a table that is not one: the package was asked for.
    pub fn open() -> Result<Option<Self>, PackageFault> {
        std::env::var_os(TEST_SHADERS_VARIABLE)
            .map(|folder| Self::open_in(PathBuf::from(folder)))
            .transpose()
    }

    /// The package of a sealed test: `None`, said "skipped", without the variable.
    ///
    /// # Panics
    ///
    /// On what [`SealedPackage::open`] refuses: the test fails.
    pub fn for_a_test() -> Option<Self> {
        let package = Self::open().unwrap_or_else(|fault| panic!("{fault}"));
        if package.is_none() {
            eprintln!("skipped: {NO_TEST_SHADERS}");
        }
        package
    }

    /// The package of `folder`.
    fn open_in(folder: PathBuf) -> Result<Self, PackageFault> {
        let table = file_of(&folder, TABLE_FILE)?;
        let signature = <[u8; SIGNATURE_BYTES]>::try_from(file_of(&folder, SIGNATURE_FILE)?)
            .map_err(|_| unreadable(&folder, SIGNATURE_FILE, &"not the length of a signature"))?;
        let mut hashes = Vec::new();
        SealTable::open(&table)
            .and_then(|head| head.read(&mut |entry| hashes.push(entry.hash)))
            .ok_or_else(|| unreadable(&folder, TABLE_FILE, &"not a signed table"))?;
        Ok(Self {
            folder,
            table,
            signature,
            hashes,
        })
    }

    /// Its signed table.
    pub fn table(&self) -> &[u8] {
        &self.table
    }

    /// The signature of its table.
    pub fn signature(&self) -> &[u8; SIGNATURE_BYTES] {
        &self.signature
    }

    /// The bytes of the artifact `name` and its rank in the signed table, found by its hash.
    ///
    /// # Errors
    ///
    /// Its file cannot be read, or the table does not list it.
    pub fn artifact(&self, name: &str) -> Result<(Vec<u8>, u32), PackageFault> {
        let file = format!("{name}{ARTIFACT_ENDING}");
        let bytes = file_of(&self.folder, &file)?;
        let hash = ContentHash::of(&bytes);
        match self.hashes.iter().position(|listed| *listed == hash) {
            Some(rank) => Ok((bytes, t3dd_base::saturated_u32(rank))),
            None => Err(PackageFault::Unlisted(shown(&self.folder, &file))),
        }
    }

    /// The artifacts `names`, in that order, each as [`SealedPackage::artifact`] gives it.
    ///
    /// # Errors
    ///
    /// A file that cannot be read, wherever it stands among them; else an artifact the table does
    /// not list.
    pub(super) fn artifacts<const COUNT: usize>(
        &self,
        names: [&str; COUNT],
    ) -> Result<[(Vec<u8>, u32); COUNT], PackageFault> {
        let mut refused = None;
        let read = names.map(|name| {
            self.artifact(name).unwrap_or_else(|fault| {
                if !matches!(refused, Some(PackageFault::Unreadable(_))) {
                    refused = Some(fault);
                }
                (Vec::new(), 0)
            })
        });
        refused.map_or(Ok(read), Err)
    }

    /// The package verified by `device`, under the key of the build.
    ///
    /// # Errors
    ///
    /// What the layer refuses: a table signed by another key.
    pub fn verified(&self, device: &GpuDevice) -> Result<VerifiedPackage, GpuError> {
        device.verify_package(&self.table, &self.signature)
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::TestFolder;
    use t3dd_gpu_words::{SealWritten, write_seal_table};

    use super::*;

    /// Writes `bytes` in the file `name` of `folder`.
    fn write(folder: &TestFolder, name: &str, bytes: &[u8]) {
        std::fs::write(folder.path().join(name), bytes)
            .unwrap_or_else(|error| panic!("{name} is written: {error}"));
    }

    /// What reading the package of `folder` refuses.
    fn refused(folder: &TestFolder) -> Option<PackageFault> {
        SealedPackage::open_in(folder.path().to_path_buf()).err()
    }

    /// Each artifact is found at its rank in the table; each fault names its file whole and says
    /// what is wrong with it.
    #[test]
    fn a_package_gives_its_artifacts_and_names_its_faults() {
        let folder = TestFolder::new("sealed-package");
        let path = |name: &str| folder.path().join(name).display().to_string();
        assert!(matches!(
            refused(&folder),
            Some(PackageFault::Unreadable(why)) if why.starts_with(&path(TABLE_FILE))
        ));

        let artifacts: [&[u8]; 2] = [b"first", b"second"];
        let written = artifacts.map(|bytes| SealWritten {
            hash: ContentHash::of(bytes),
            needs: &[],
        });
        let mut table = Vec::new();
        let whole = write_seal_table(&written, &mut |bytes| table.extend_from_slice(bytes));
        assert_eq!(whole, Ok(()), "the table fits its words");
        write(&folder, TABLE_FILE, &table);
        write(&folder, SIGNATURE_FILE, &[0; SIGNATURE_BYTES - 1]);
        assert!(matches!(
            refused(&folder),
            Some(PackageFault::Unreadable(why)) if why.starts_with(&path(SIGNATURE_FILE))
        ));

        write(&folder, SIGNATURE_FILE, &[0; SIGNATURE_BYTES]);
        write(&folder, "first.metallib", artifacts[0]);
        write(&folder, "second.metallib", artifacts[1]);
        write(&folder, "other.metallib", b"other");
        let package = SealedPackage::open_in(folder.path().to_path_buf())
            .unwrap_or_else(|fault| panic!("{fault}"));
        assert_eq!(package.artifact("first"), Ok((artifacts[0].to_vec(), 0)));
        assert_eq!(package.artifact("second"), Ok((artifacts[1].to_vec(), 1)));
        assert_eq!(
            package.artifact("other"),
            Err(PackageFault::Unlisted(path("other.metallib")))
        );
        assert_eq!(
            package.artifacts(["second", "first"]),
            Ok([(artifacts[1].to_vec(), 1), (artifacts[0].to_vec(), 0)])
        );
        assert_eq!(
            package.artifacts(["first", "other"]),
            Err(PackageFault::Unlisted(path("other.metallib")))
        );
        for names in [["other", "missing"], ["missing", "other"]] {
            assert!(
                matches!(
                    package.artifacts(names),
                    Err(PackageFault::Unreadable(why)) if why.starts_with(&path("missing.metallib"))
                ),
                "a file that is not there is said before an artifact out of the table: {names:?}"
            );
        }

        write(&folder, TABLE_FILE, &table[..table.len() - 1]);
        let fault = format!("{} (not a signed table)", path(TABLE_FILE));
        assert_eq!(refused(&folder), Some(PackageFault::Unreadable(fault)));
    }
}
