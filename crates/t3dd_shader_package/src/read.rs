//! The checked reading of a package (§3.10): its bytes read whole into a buffer aligned for the
//! archived form, checked once (the byte check of `rkyv`, then the ranks of the format), then read
//! in place, without deserializing anything.

use core::fmt;
use std::io::{self, Read};
use std::path::Path;

use rkyv::rancor;
use rkyv::util::AlignedVec;
use t3dd_base::{ErrorCode, HasErrorCode};

use crate::codes;
use crate::format::{
    AXIS_VALUE_BITS, ArchivedArtifact, ArchivedInterface, ArchivedPackage, ArchivedRecipe,
    PackageApi, SIGNATURE_BYTES, STAGES_PER_PIPELINE,
};

/// Fixed (format): the version of the format of a package. A change of the archived types makes
/// it rise; a package of another version is refused (`shader.package_version`).
pub const PACKAGE_FORMAT_VERSION: u32 = 1;

/// Fixed (format): the extension of the file of a package, which the reading of a folder takes.
pub const PACKAGE_EXTENSION: &str = "t3dshaders";

/// Fixed (format): the alignment of the buffer a package is read into, the one `rkyv` gives its
/// own buffers (`AlignedVec::ALIGNMENT`), enough for every archived type of the format.
const PACKAGE_ALIGNMENT: usize = AlignedVec::<16>::ALIGNMENT;

/// The bytes of a package, read whole, in a buffer aligned for the archived form. Owned: the module
/// keeps them as long as the package lives, or gives them back after the gate (§3.10).
pub struct PackageBytes {
    bytes: AlignedVec<PACKAGE_ALIGNMENT>,
}

impl PackageBytes {
    /// Reads the file at `path` whole, in one buffer of its length. Blocking: a work of the
    /// background calls it, never a step of an image.
    ///
    /// # Errors
    ///
    /// `shader.package_unreadable` when the file cannot be opened or read.
    pub fn read_file(path: &Path) -> Result<Self, PackageError> {
        let unreadable = |error: io::Error| PackageError::Unreadable { kind: error.kind() };
        let mut file = std::fs::File::open(path).map_err(unreadable)?;
        let length = file.metadata().map_err(unreadable)?.len();
        let capacity = usize::try_from(length).map_err(|_| PackageError::Unreadable {
            kind: io::ErrorKind::FileTooLarge,
        })?;
        let mut bytes = AlignedVec::<PACKAGE_ALIGNMENT>::with_capacity(capacity);
        bytes
            .extend_from_reader(&mut file.by_ref())
            .map_err(unreadable)?;
        Ok(Self { bytes })
    }

    /// The bytes of `slice`, copied into an aligned buffer: a package given from memory (a
    /// download, the tooling).
    pub fn copy_of(slice: &[u8]) -> Self {
        let mut bytes = AlignedVec::<PACKAGE_ALIGNMENT>::with_capacity(slice.len());
        bytes.extend_from_slice(slice);
        Self { bytes }
    }

    /// Its bytes.
    pub fn as_slice(&self) -> &[u8] {
        self.bytes.as_slice()
    }

    /// Its length in bytes.
    pub fn len(&self) -> usize {
        self.bytes.len()
    }

    /// Whether it holds no byte.
    pub fn is_empty(&self) -> bool {
        self.bytes.is_empty()
    }

    /// The bytes as the writer made them, already aligned.
    #[cfg(any(test, feature = "write"))]
    pub(crate) fn from_aligned(bytes: AlignedVec<PACKAGE_ALIGNMENT>) -> Self {
        Self { bytes }
    }
}

impl fmt::Debug for PackageBytes {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PackageBytes")
            .field("len", &self.bytes.len())
            .finish_non_exhaustive()
    }
}

/// A package checked once and read in place: every rank it holds points inside its list, so a
/// reader indexes it without checking again.
#[derive(Clone, Copy)]
pub struct PackageView<'p> {
    archived: &'p ArchivedPackage,
}

impl<'p> PackageView<'p> {
    /// The API of its artifacts.
    pub fn api(&self) -> PackageApi {
        self.archived.header.api.to_native()
    }

    /// The identity of the compiler that made its artifacts.
    pub fn compiler(&self) -> &'p str {
        self.archived.header.compiler.as_str()
    }

    /// The bytes of its signed table, as the tool wrote them.
    pub fn signed_table(&self) -> &'p [u8] {
        self.archived.seal.table.as_slice()
    }

    /// The signature of its signed table.
    pub fn signature(&self) -> &'p [u8; SIGNATURE_BYTES] {
        &self.archived.seal.signature
    }

    /// Its artifacts, in the order of the signed table.
    pub fn artifacts(&self) -> &'p [ArchivedArtifact] {
        self.archived.artifacts.as_slice()
    }

    /// Its interfaces.
    pub fn interfaces(&self) -> &'p [ArchivedInterface] {
        self.archived.interfaces.as_slice()
    }

    /// Its recipes.
    pub fn recipes(&self) -> &'p [ArchivedRecipe] {
        self.archived.recipes.as_slice()
    }

    /// Its whole archived form: inventory and archives.
    pub fn archived(&self) -> &'p ArchivedPackage {
        self.archived
    }

    /// The bytes the artifacts of the package hold, all together: what `shader.package.list`
    /// says it keeps.
    pub fn artifact_bytes(&self) -> u64 {
        self.artifacts()
            .iter()
            .map(|artifact| u64::try_from(artifact.bytes.len()).unwrap_or(u64::MAX))
            .sum()
    }
}

impl fmt::Debug for PackageView<'_> {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("PackageView")
            .field("api", &self.api())
            .field("artifacts", &self.artifacts().len())
            .field("recipes", &self.recipes().len())
            .finish_non_exhaustive()
    }
}

/// Checks the bytes of a package once and gives the view that reads them in place: the byte check
/// of `rkyv` (every pointer, length and enumeration of the archived form), the version of the
/// format, and every rank of the format inside its list.
///
/// # Errors
///
/// `shader.package_malformed` for bytes that are not a package, or a rank past its list, naming
/// the part; `shader.package_version` for another version of the format.
pub fn read_package(bytes: &PackageBytes) -> Result<PackageView<'_>, PackageError> {
    #[cfg(test)]
    tests::count_check();
    let archived =
        rkyv::access::<ArchivedPackage, rancor::Error>(bytes.as_slice()).map_err(|_| {
            PackageError::Malformed {
                part: "archived form",
                rank: 0,
            }
        })?;
    let version = archived.header.format_version.to_native();
    if version != PACKAGE_FORMAT_VERSION {
        return Err(PackageError::Version {
            found: version,
            expected: PACKAGE_FORMAT_VERSION,
        });
    }
    check_ranks(archived)?;
    Ok(PackageView { archived })
}

/// A rank that must lie inside a list of `len`.
fn inside(rank: u32, len: usize) -> bool {
    usize::try_from(rank).is_ok_and(|rank| rank < len)
}

/// Every rank of the format inside its list, every axis inside the word of the values.
fn check_ranks(package: &ArchivedPackage) -> Result<(), PackageError> {
    let malformed = |part: &'static str, rank: usize| PackageError::Malformed {
        part,
        rank: t3dd_base::saturated_u32(rank),
    };
    let artifacts = package.artifacts.len();
    let interfaces = package.interfaces.len();
    for (rank, artifact) in package.artifacts.iter().enumerate() {
        if !inside(artifact.interface.to_native(), interfaces) {
            return Err(malformed("artifact interface", rank));
        }
    }
    for (rank, recipe) in package.recipes.iter().enumerate() {
        let mut taken = 0_u64;
        for axis in recipe.axes.iter() {
            let first = u32::from(axis.first_bit);
            let bits = u32::from(axis.bits);
            let end = first + bits;
            let fits = bits > 0 && end <= AXIS_VALUE_BITS;
            let mask = if fits {
                (u64::MAX >> (AXIS_VALUE_BITS - bits)) << first
            } else {
                0
            };
            let holds_values =
                fits && (bits >= u32::BITS || axis.values.to_native() <= 1_u32 << bits);
            if !holds_values || taken & mask != 0 || axis.values.to_native() == 0 {
                return Err(malformed("recipe axis", rank));
            }
            taken |= mask;
        }
        if !inside(recipe.branching.to_native(), recipe.variants.len()) {
            return Err(malformed("recipe branching variant", rank));
        }
        for variant in recipe.variants.iter() {
            let stages_fit = !variant.stages.is_empty()
                && variant.stages.len() <= STAGES_PER_PIPELINE
                && variant
                    .stages
                    .iter()
                    .all(|stage| inside(stage.artifact.to_native(), artifacts));
            if !stages_fit || variant.values.to_native() & !taken != 0 {
                return Err(malformed("recipe variant", rank));
            }
        }
    }
    for (rank, entry) in package.inventory.entries.iter().enumerate() {
        if !inside(entry.recipe.to_native(), package.recipes.len()) {
            return Err(malformed("inventory recipe", rank));
        }
    }
    for (rank, archive) in package.archives.iter().enumerate() {
        if let Some(artifact) = archive.artifact.as_ref()
            && !inside(artifact.to_native(), artifacts)
        {
            return Err(malformed("archive artifact", rank));
        }
    }
    Ok(())
}

/// Why a package was refused. Small and `Copy`: it never allocates.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[non_exhaustive]
pub enum PackageError {
    /// `shader.package_unreadable`: the file could not be read.
    Unreadable {
        /// What the system said.
        kind: io::ErrorKind,
    },
    /// `shader.package_malformed`: not a package, or a rank past its list.
    Malformed {
        /// The part of the format that is wrong.
        part: &'static str,
        /// The rank of the wrong item in its list.
        rank: u32,
    },
    /// `shader.package_version`: another version of the format.
    Version {
        /// The version the package was written in.
        found: u32,
        /// The version this engine reads.
        expected: u32,
    },
}

impl HasErrorCode for PackageError {
    fn code(&self) -> ErrorCode {
        match self {
            Self::Unreadable { .. } => codes::PACKAGE_UNREADABLE,
            Self::Malformed { .. } => codes::PACKAGE_MALFORMED,
            Self::Version { .. } => codes::PACKAGE_VERSION,
        }
    }
}

impl fmt::Display for PackageError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::Unreadable { kind } => write!(f, "the package could not be read: {kind}"),
            Self::Malformed { part, rank } => {
                write!(f, "the package is malformed: {part} at rank {rank}")
            }
            Self::Version { found, expected } => write!(
                f,
                "the package is of format version {found}; this engine reads version {expected}"
            ),
        }
    }
}

impl std::error::Error for PackageError {}

#[cfg(test)]
mod tests;
