//! The one writing of a package (§3.10), under the option `write`: the tool that prepares the game
//! and the tooling turn it on, never the game nor the module `shader`. The archived form is
//! written in one pass, in the order of the fields of the format; the same package gives the same
//! bytes, with no timestamp.

use core::fmt;

use rkyv::rancor;

use crate::format::Package;
use crate::read::PackageBytes;

/// Why a package could not be written.
#[derive(Debug)]
pub struct WriteError {
    /// What the archiver said.
    pub reason: String,
}

impl fmt::Display for WriteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "the package could not be written: {}", self.reason)
    }
}

impl std::error::Error for WriteError {}

/// Writes `package`: its fixed header (mark, version, hash of the archived form), then its
/// archived form, in a buffer aligned for its reading.
///
/// # Errors
///
/// What the archiver refuses (a length past the relative pointers of the format).
pub fn write_package(package: &Package) -> Result<PackageBytes, WriteError> {
    rkyv::to_bytes::<rancor::Error>(package)
        .map(|archived| PackageBytes::of_archived(&archived))
        .map_err(|error| WriteError {
            reason: error.to_string(),
        })
}
