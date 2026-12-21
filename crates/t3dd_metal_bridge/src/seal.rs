//! The seal of the artifacts of shaders (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/009-gpu-lectures-gpu-vers-processeur-ex.md` §3.14, "Seuls des artefacts scellés
//! entrent dans le pilote"; F8, P18, P94, P119 of the audit; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` lines 3 (a), 4 and 13).
//!
//! Only sealed bytes reach the driver. A package of artifacts comes with a **signed table**: per
//! artifact, the BLAKE3 hash of its `metallib` and the capabilities of the device it needs; the
//! table is signed by Ed25519 off the process of the game, after the validator of the API passed
//! each artifact. The boundary checks the signature **once per package**
//! ([`BridgeDevice::verify_package`]), under the public key fixed when the crate is built (the
//! build setting `gpu.shader.trust_key`, read when this crate is built by
//! `t3dd_gpu_words::build_trust_key!`, P94): no function receives a key.
//! The verified state **is** the value [`VerifiedPackage`], which only this module makes. Each
//! artifact is then compared at the making of its library: the capabilities it needs with those
//! the device carries (P119), then the hash of the very bytes Metal reads with the table (P18):
//! the bytes are copied once into the data Metal is given, hashed on that copy, and only then
//! given to `newLibraryWithData:error:`.
//!
//! **The form of the signed table** (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 13 (b); written by the one writer of the
//! repository, the tooling of the test shaders, `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` point 5) and the key
//! of the build are written once, in `t3dd_gpu_words` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1), for the writer and
//! for both readers, this module and the reference backend of the layer: a word of 32 bits
//! little-endian, the version `1`; the count of the artifacts; then, per artifact in the order of
//! the package, its BLAKE3 hash (32 bytes), the count of the capabilities it needs and each of
//! them, its length before its bytes of UTF-8.
//!
//! **The names of the capabilities** are those of the table of the paths of the engine (§3.5).
//! The boundary knows a closed list of them, each with how Metal says whether the device carries
//! it; a name it does not know is refused at the verification of the package (it asks what the
//! boundary cannot say it offers; `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` point 14). Under Metal nothing is
//! turned on at the opening: what a device carries is what is enabled, read once at the opening.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{MTLDevice, MTLGPUFamily, MTLLibrary};
use t3dd_collections::CONTENT_HASH_BYTES;
pub use t3dd_gpu_words::SIGNATURE_BYTES;
use t3dd_gpu_words::{PathId, PathSet, SEALED_NEEDS, SealEntry, SealTable};

use crate::BridgeError;
use crate::device::BridgeDevice;

/// How Metal says whether a device carries a capability.
#[derive(Debug, Clone, Copy)]
enum Reading {
    /// The device supports one of these families: every family that carries the capability
    /// (DEC-148: none is assumed).
    Families(&'static [MTLGPUFamily]),
    /// The device says it traces rays (`supportsRaytracing`).
    Rays,
    /// A path of another API, which no device of Metal carries.
    OtherApi,
}

/// Fixed (format): how Metal says whether a device carries each path an artifact may need, in the
/// order of `SEALED_NEEDS` (`t3dd_gpu_words`, the one closed list of the boundaries and of the
/// reference backend; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` and `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`). Each capability is read on every
/// family that carries it, as Apple's tables list them: the edition of 2022-06-06, the last that
/// has a column `Mac2` (archived by the Wayback Machine on 2023-05-30, read on 2026-12-14), gives
/// "Mesh shading" on `Metal3`, Apple7, Apple8 and `Mac2`, all of which carry `Metal3`, read alone;
/// "SIMD-scoped matrix multiply operations" on Apple7 and Apple8, **not** on `Mac2`; "64-bit
/// integer math" on `Metal3` and on Apple3 to Apple8. The edition of 2026-10-23 says the same from
/// Apple7, Apple7 and Apple3. The queries of rays on `supportsRaytracing` ("Ray tracing in compute
/// pipelines" from Apple6, a question the device answers itself). The paths of the other APIs are
/// never carried under Metal, so an artifact that needs one is refused by name rather than given
/// to the driver.
const READINGS: [(PathId, Reading); SEALED_NEEDS.len()] = [
    (
        PathId::MESH_SHADER,
        Reading::Families(&[MTLGPUFamily::Metal3]),
    ),
    (
        PathId::SIMDGROUP_MATRIX,
        Reading::Families(&[MTLGPUFamily::Apple7]),
    ),
    (
        PathId::SHADER_INT64,
        Reading::Families(&[MTLGPUFamily::Apple3, MTLGPUFamily::Metal3]),
    ),
    (PathId::RAY_QUERY, Reading::Rays),
    (PathId::DXR, Reading::OtherApi),
    (PathId::COOPERATIVE_MATRIX, Reading::OtherApi),
    (PathId::SHADER_MODEL_MATRIX, Reading::OtherApi),
    (PathId::FRAGMENT_SHADING_RATE, Reading::OtherApi),
    (PathId::VARIABLE_RATE_SHADING, Reading::OtherApi),
    (PathId::WORK_GRAPHS, Reading::OtherApi),
];

// Each path of the closed list is read, in its order: a path added to the list without its reading
// stops the compilation.
const _: () = {
    let mut rank = 0;
    while rank < SEALED_NEEDS.len() {
        assert!(READINGS[rank].0.rank() == SEALED_NEEDS[rank].rank());
        rank += 1;
    }
};

/// The capabilities the device carries, read once at its opening (P119): under Metal what a device
/// carries is what it offers; nothing is turned on at the opening. A few messages, off the image.
pub(crate) fn carried_needs(device: &ProtocolObject<dyn MTLDevice>) -> PathSet {
    READINGS
        .iter()
        .filter(|(_, reading)| match reading {
            Reading::Families(families) => {
                families.iter().any(|family| device.supportsFamily(*family))
            }
            Reading::Rays => device.supportsRaytracing(),
            Reading::OtherApi => false,
        })
        .fold(PathSet::EMPTY, |carried, (path, _)| carried.with(*path))
}

/// A package whose signed table the boundary verified (§3.14): the only proof that an artifact may
/// reach the driver. Made by [`BridgeDevice::verify_package`] alone: no public constructor, no
/// `Default`, no `Clone`. It keeps the BLAKE3 hash of the bytes of its table, under which it is
/// known, never under a name the caller gives, and per artifact its hash and what it needs.
#[derive(Debug, PartialEq, Eq)]
pub struct VerifiedPackage {
    table_hash: [u8; CONTENT_HASH_BYTES],
    artifacts: Box<[SealEntry]>,
}

impl VerifiedPackage {
    /// The count of the artifacts of the package.
    pub fn artifacts(&self) -> usize {
        self.artifacts.len()
    }

    /// The BLAKE3 hash of the bytes of its signed table: what the package is known by.
    pub fn table_hash(&self) -> [u8; CONTENT_HASH_BYTES] {
        self.table_hash
    }

    fn seal(&self, index: u32) -> Option<&SealEntry> {
        self.artifacts.get(usize::try_from(index).ok()?)
    }

    /// The index of the artifact whose hash is that of `bytes`, for the tests that find an
    /// artifact of a package by its bytes.
    #[cfg(test)]
    pub(crate) fn index_of(&self, bytes: &[u8]) -> Option<u32> {
        let hash = *blake3::hash(bytes).as_bytes();
        let index = self.artifacts.iter().position(|seal| seal.hash.0 == hash)?;
        u32::try_from(index).ok()
    }

    /// A package of `artifacts`, as a verified table would give them, for the tests of the
    /// comparisons made after the verification.
    #[cfg(test)]
    pub(crate) fn for_tests(artifacts: &[([u8; CONTENT_HASH_BYTES], PathSet)]) -> Self {
        Self {
            table_hash: [0; CONTENT_HASH_BYTES],
            artifacts: artifacts
                .iter()
                .map(|&(hash, needs)| SealEntry {
                    hash: t3dd_collections::ContentHash(hash),
                    needs,
                })
                .collect(),
        }
    }
}

/// An artifact of a verified package: its bytes, given from anywhere (a file, a download), the
/// package, and its index in the table. Nothing is trusted of it until its library is made, which
/// compares it with the table.
#[derive(Debug, Clone, Copy)]
pub struct SealedArtifact<'p> {
    /// The bytes of the `metallib`.
    pub bytes: &'p [u8],
    /// The verified package it belongs to.
    pub package: &'p VerifiedPackage,
    /// Its index in the table of the package.
    pub index: u32,
}

/// Reads the signed table (`t3dd_gpu_words::SealTable`): its version, its artifacts, their hashes
/// and their needs. Refused (`gpu.artifact_unsealed`) for any other version, a table cut short or
/// longer than it says, a name the boundary does not know (a name of bytes that are not UTF-8
/// among them). Off the image: it allocates.
fn read_table(table: &[u8]) -> Result<Box<[SealEntry]>, BridgeError> {
    let head = SealTable::open(table).ok_or(BridgeError::ArtifactUnsealed)?;
    let mut artifacts = Vec::with_capacity(head.room());
    head.read(&mut |entry| artifacts.push(entry))
        .ok_or(BridgeError::ArtifactUnsealed)?;
    Ok(artifacts.into_boxed_slice())
}

impl BridgeDevice {
    /// Verifies the signed table of a package (F8 `verify_package`; §3.14, P18, P94): the signature
    /// under the public key of the build, then the table read. Gives the [`VerifiedPackage`], kept
    /// under the BLAKE3 hash of the bytes of the table. Refused (`gpu.artifact_unsealed`): a
    /// signature that does not verify under the key of the build (or no key in the build), a
    /// table of another form, or one that names a capability the boundary does not know. No native
    /// call. Off the image, on a worker of service: one signature verified, one hash of the table,
    /// and the table read (an allocation per package).
    pub fn verify_package(
        &self,
        table: &[u8],
        signature: &[u8; SIGNATURE_BYTES],
    ) -> Result<VerifiedPackage, BridgeError> {
        let key = t3dd_gpu_words::build_trust_key!()
            .map(ed25519_compact::PublicKey::new)
            .ok_or(BridgeError::ArtifactUnsealed)?;
        let signature = ed25519_compact::Signature::new(*signature);
        key.verify(table, &signature)
            .map_err(|_| BridgeError::ArtifactUnsealed)?;
        Ok(VerifiedPackage {
            table_hash: *blake3::hash(table).as_bytes(),
            artifacts: read_table(table)?,
        })
    }

    /// The library of `artifact` (P18, P119): the index inside its package; what it needs carried
    /// by this device (`gpu.artifact_needs_unsupported`, which names the capabilities missing);
    /// then its bytes copied once into the data Metal reads, hashed on that copy and compared with
    /// the table (`gpu.artifact_unsealed`); only then `newLibraryWithData:error:` on that data
    /// (`gpu.native_refused` when Metal refuses it). Every refusal before any native call. Off the
    /// image: the copy allocates.
    pub(crate) fn sealed_library(
        &self,
        artifact: &SealedArtifact<'_>,
    ) -> Result<Retained<ProtocolObject<dyn MTLLibrary>>, BridgeError> {
        let seal = artifact
            .package
            .seal(artifact.index)
            .ok_or(BridgeError::ArtifactUnsealed)?;
        let missing = seal.needs.without(self.pipeline_home().carried());
        if !missing.is_empty() {
            return Err(BridgeError::ArtifactNeedsUnsupported {
                artifact: artifact.index,
                missing,
            });
        }
        // The one copy: the bytes Metal reads are those hashed, nothing writes them after.
        let copy: Box<[u8]> = artifact.bytes.into();
        if blake3::hash(&copy).as_bytes() != &seal.hash.0 {
            return Err(BridgeError::ArtifactUnsealed);
        }
        let data = dispatch2::DispatchData::from_boxed(copy);
        // A message of the binding, safe; what it gives to be released later goes in the pool of
        // the call (P181), made by the caller.
        self.native()
            .newLibraryWithData_error(&data)
            .map_err(|_| BridgeError::NativeRefused)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    use t3dd_collections::ContentHash;
    use t3dd_gpu_words::{SealWritten, write_seal_table};

    /// A table of `artifacts`, each its hash and the names it needs, by the one writer of the
    /// form.
    fn table_of(artifacts: &[([u8; CONTENT_HASH_BYTES], &[&str])]) -> Vec<u8> {
        let written: Vec<SealWritten<'_>> = artifacts
            .iter()
            .map(|&(hash, needs)| SealWritten {
                hash: ContentHash(hash),
                needs,
            })
            .collect();
        let mut table = Vec::new();
        let whole = write_seal_table(&written, &mut |bytes| table.extend_from_slice(bytes));
        assert_eq!(whole, Ok(()), "the tables of the tests fit their words");
        table
    }

    /// `unknown_need_is_refused` (§3.14; `docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md` point 14): a table that names
    /// a capability the boundary does not know is refused as a whole; one that names known ones
    /// gives each artifact its needs. Read on the reader of the table, which the verification
    /// calls once the signature holds.
    #[test]
    fn unknown_need_is_refused() {
        let known = table_of(&[
            ([1; CONTENT_HASH_BYTES], &["mesh_shader", "dxr"]),
            ([2; 32], &[]),
        ]);
        let read = read_table(&known).ok().unwrap_or_default();
        assert_eq!(read.len(), 2);
        let paths: Vec<_> = read[0].needs.paths().collect();
        assert_eq!(paths, [PathId::MESH_SHADER, PathId::DXR]);
        assert!(read[1].needs.is_empty());
        let unknown = table_of(&[([1; CONTENT_HASH_BYTES], &["a_name_nobody_wrote"])]);
        assert_eq!(
            read_table(&unknown).err(),
            Some(BridgeError::ArtifactUnsealed)
        );
    }

    /// `table_of_another_form_is_refused` (§3.14): another version, a table cut short, bytes past
    /// its end, a name that is not a name: each refused, never read in part.
    #[test]
    fn table_of_another_form_is_refused() {
        let good = table_of(&[([3; CONTENT_HASH_BYTES], &["ray_query"])]);
        let mut versioned = good.clone();
        versioned[0] = 2;
        let short = &good[..good.len() - 1];
        let mut long = good.clone();
        long.push(0);
        let mut not_utf8 = table_of(&[([3; CONTENT_HASH_BYTES], &["ray_query"])]);
        let last = not_utf8.len() - 1;
        not_utf8[last] = 0xff;
        for table in [&versioned[..], short, &long[..], &not_utf8[..]] {
            assert_eq!(read_table(table).err(), Some(BridgeError::ArtifactUnsealed));
        }
        assert!(read_table(&good).is_ok());
    }
}
