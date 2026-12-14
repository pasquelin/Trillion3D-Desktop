//! The seal of the artifacts of shaders (`docs/design/gpu.md` §3.14, "Seuls des artefacts scellés
//! entrent dans le pilote"; F8, P18, P94, P119 of the audit; amendment 62 lines 3 (a), 4 and 13).
//!
//! Only sealed bytes reach the driver. A package of artifacts comes with a **signed table**: per
//! artifact, the BLAKE3 hash of its `metallib` and the capabilities of the device it needs; the
//! table is signed by Ed25519 off the process of the game, after the validator of the API passed
//! each artifact. The boundary checks the signature **once per package**
//! ([`BridgeDevice::verify_package`]), under the public key fixed when the crate is built (the
//! build setting `gpu.shader.trust_key`, read by `option_env!`, P94): no function receives a key.
//! The verified state **is** the value [`VerifiedPackage`], which only this module makes. Each
//! artifact is then compared at the making of its library: the capabilities it needs with those
//! the device carries (P119), then the hash of the very bytes Metal reads with the table (P18):
//! the bytes are copied once into the data Metal is given, hashed on that copy, and only then
//! given to `newLibraryWithData:error:`.
//!
//! **The form of the signed table** (amendment 62 line 13 (b); written by the one writer of the
//! repository, the tooling of the test shaders, `workspace.md` amendment 50 point 5): a word of
//! 32 bits little-endian, the version `1`; the count of the artifacts; then, per artifact in the
//! order of the package, its BLAKE3 hash (32 bytes), the count of the capabilities it needs and
//! each of them, its length before its bytes of UTF-8. This module is its one reader.
//!
//! **The names of the capabilities** are those of the table of the paths of the engine (§3.5).
//! The boundary knows a closed list of them, each with how Metal says whether the device carries
//! it; a name it does not know is refused at the verification of the package (it asks what the
//! boundary cannot say it offers; `workspace.md` amendment 50 point 14). Under Metal nothing is
//! turned on at the opening: what a device carries is what is enabled, read once at the opening.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{MTLDevice, MTLGPUFamily, MTLLibrary};
use t3dd_base::{HEX_DIGITS_PER_BYTE, hex_digit_value};

use crate::BridgeError;
use crate::device::BridgeDevice;

/// Fixed (format): the bytes of an Ed25519 signature (RFC 8032).
pub const SIGNATURE_BYTES: usize = 64;

/// Fixed (format): the version of the signed table this module reads, its first word.
const TABLE_VERSION: u32 = 1;

/// Fixed (format): the bytes of a BLAKE3 hash.
const HASH_BYTES: usize = t3dd_collections::CONTENT_HASH_BYTES;

/// Fixed (format): the bytes of a count or of a length of the signed table: a word of 32 bits.
const WORD_BYTES: usize = size_of::<u32>();

/// Fixed (format): the bytes of an Ed25519 public key, written in lowercase hexadecimal in the
/// build setting `gpu.shader.trust_key`: two digits a byte.
const KEY_BYTES: usize = ed25519_compact::PublicKey::BYTES;

/// Fixed (format): the bits of one hexadecimal digit.
const NIBBLE_BITS: u32 = 4;

/// The public key every package is verified under (`gpu.shader.trust_key`, a setting of build,
/// P94): read from the variable when the crate is built, never at run time; absent or empty, no
/// package is ever accepted.
const TRUST_KEY: Option<&str> = option_env!("T3DD_GPU_SHADER_TRUST_KEY");

/// How Metal says whether a device carries a capability.
#[derive(Debug, Clone, Copy)]
enum Reading {
    /// The device supports one of these families, the first family of Apple that carries the
    /// capability and the family of the Macs that carried it (DEC-148: every family that carries it
    /// is read, none is assumed).
    Families(&'static [MTLGPUFamily]),
    /// The device says it traces rays (`supportsRaytracing`).
    Rays,
    /// A path of another API, which no device of Metal carries.
    OtherApi,
}

/// A capability the boundary knows: its name in the table of the paths, and how it is read.
#[derive(Debug, Clone, Copy)]
struct Need {
    name: &'static str,
    reading: Reading,
}

/// Fixed (format): the capabilities an artifact may need, by the names of the table of the paths
/// (`crates/t3dd_gpu/src/model/path.rs`, §3.5), the bit of each its rank here; the names are held
/// equal to the table's by `t3dd_gpu_metal` (`bridge_codes.rs`). Each capability is read on every
/// family that carries it (*Metal Feature Set Tables*, edition of 2026-10-23, read on 2026-12-14:
/// "Mesh shading" and "SIMD-scoped matrix multiply operations" from Apple7, "64-bit integer math"
/// from Apple3; the family `Mac2`, which this edition no longer lists, carried all three in the
/// editions before, and is read too; a mesh is carried by the family `Metal3`, which both hold);
/// the queries of rays on `supportsRaytracing` ("Ray tracing in compute pipelines" from Apple6, a
/// question the device answers itself). The paths of the other APIs are never carried under Metal,
/// so an artifact that needs one is refused by name rather than given to the driver.
const KNOWN_NEEDS: [Need; 10] = [
    Need {
        name: "mesh_shader",
        reading: Reading::Families(&[
            MTLGPUFamily::Metal3,
            MTLGPUFamily::Apple7,
            MTLGPUFamily::Mac2,
        ]),
    },
    Need {
        name: "simdgroup_matrix",
        reading: Reading::Families(&[MTLGPUFamily::Apple7, MTLGPUFamily::Mac2]),
    },
    Need {
        name: "shader_int64",
        reading: Reading::Families(&[MTLGPUFamily::Apple3, MTLGPUFamily::Mac2]),
    },
    Need {
        name: "ray_query",
        reading: Reading::Rays,
    },
    Need {
        name: "dxr",
        reading: Reading::OtherApi,
    },
    Need {
        name: "cooperative_matrix",
        reading: Reading::OtherApi,
    },
    Need {
        name: "shader_model_matrix",
        reading: Reading::OtherApi,
    },
    Need {
        name: "fragment_shading_rate",
        reading: Reading::OtherApi,
    },
    Need {
        name: "variable_rate_shading",
        reading: Reading::OtherApi,
    },
    Need {
        name: "work_graphs",
        reading: Reading::OtherApi,
    },
];

/// The names of the capabilities the boundary knows, in the order of their bits: what
/// `t3dd_gpu_metal` holds equal to the names of the table of the paths.
pub const KNOWN_NEED_NAMES: [&str; KNOWN_NEEDS.len()] = {
    let mut names = [""; KNOWN_NEEDS.len()];
    let mut index = 0;
    while index < KNOWN_NEEDS.len() {
        names[index] = KNOWN_NEEDS[index].name;
        index += 1;
    }
    names
};

// Every known capability has a bit of a `NeedSet`.
const _: () = assert!(KNOWN_NEEDS.len() <= u64::BITS as usize);

/// A set of capabilities of the device, by the bit of each in the closed list of the boundary.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct NeedSet(u64);

impl NeedSet {
    /// Whether the set holds nothing.
    pub fn is_empty(self) -> bool {
        self.0 == 0
    }

    /// The names of the capabilities of the set, in the order of the list.
    pub fn names(self) -> impl Iterator<Item = &'static str> {
        KNOWN_NEEDS
            .iter()
            .enumerate()
            .filter(move |(bit, _)| self.0 & (1 << bit) != 0)
            .map(|(_, need)| need.name)
    }

    /// The capabilities of this set that `carried` does not hold.
    fn missing_from(self, carried: Self) -> Self {
        Self(self.0 & !carried.0)
    }

    /// The bit of the capability named `name`: refused if the boundary does not know it.
    pub(crate) fn of_name(name: &[u8]) -> Result<Self, BridgeError> {
        KNOWN_NEEDS
            .iter()
            .position(|need| need.name.as_bytes() == name)
            .map(|bit| Self(1 << bit))
            .ok_or(BridgeError::ArtifactUnsealed)
    }
}

/// The capabilities the device carries, read once at its opening (P119): under Metal what a device
/// carries is what it offers; nothing is turned on at the opening. A few messages, off the image.
pub(crate) fn carried_needs(device: &ProtocolObject<dyn MTLDevice>) -> NeedSet {
    let mut carried = 0;
    for (bit, need) in KNOWN_NEEDS.iter().enumerate() {
        let held = match need.reading {
            Reading::Families(families) => {
                families.iter().any(|family| device.supportsFamily(*family))
            }
            Reading::Rays => device.supportsRaytracing(),
            Reading::OtherApi => false,
        };
        if held {
            carried |= 1 << bit;
        }
    }
    NeedSet(carried)
}

/// What the signed table says of one artifact.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct ArtifactSeal {
    /// The BLAKE3 hash of its bytes.
    hash: [u8; HASH_BYTES],
    /// The capabilities it needs.
    needs: NeedSet,
}

/// A package whose signed table the boundary verified (§3.14): the only proof that an artifact may
/// reach the driver. Made by [`BridgeDevice::verify_package`] alone: no public constructor, no
/// `Default`, no `Clone`. It keeps the BLAKE3 hash of the bytes of its table, under which it is
/// known, never under a name the caller gives, and per artifact its hash and what it needs.
#[derive(Debug, PartialEq, Eq)]
pub struct VerifiedPackage {
    table_hash: [u8; HASH_BYTES],
    artifacts: Box<[ArtifactSeal]>,
}

impl VerifiedPackage {
    /// The count of the artifacts of the package.
    pub fn artifacts(&self) -> usize {
        self.artifacts.len()
    }

    /// The BLAKE3 hash of the bytes of its signed table: what the package is known by.
    pub fn table_hash(&self) -> [u8; HASH_BYTES] {
        self.table_hash
    }

    fn seal(&self, index: u32) -> Option<&ArtifactSeal> {
        self.artifacts.get(usize::try_from(index).ok()?)
    }

    /// The index of the artifact whose hash is that of `bytes`, for the tests that find an
    /// artifact of a package by its bytes.
    #[cfg(test)]
    pub(crate) fn index_of(&self, bytes: &[u8]) -> Option<u32> {
        let hash = *blake3::hash(bytes).as_bytes();
        let index = self.artifacts.iter().position(|seal| seal.hash == hash)?;
        u32::try_from(index).ok()
    }

    /// A package of `artifacts`, as a verified table would give them, for the tests of the
    /// comparisons made after the verification.
    #[cfg(test)]
    pub(crate) fn for_tests(artifacts: &[([u8; HASH_BYTES], NeedSet)]) -> Self {
        Self {
            table_hash: [0; HASH_BYTES],
            artifacts: artifacts
                .iter()
                .map(|&(hash, needs)| ArtifactSeal { hash, needs })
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

/// The bytes of the signed table not yet read.
struct TableReader<'t>(&'t [u8]);

impl<'t> TableReader<'t> {
    /// The next `bytes` bytes: refused past the end of the table.
    fn take(&mut self, bytes: usize) -> Result<&'t [u8], BridgeError> {
        let (taken, rest) = self
            .0
            .split_at_checked(bytes)
            .ok_or(BridgeError::ArtifactUnsealed)?;
        self.0 = rest;
        Ok(taken)
    }

    /// The next `N` bytes, as an array: refused past the end of the table.
    fn array<const N: usize>(&mut self) -> Result<[u8; N], BridgeError> {
        let (taken, rest) = self
            .0
            .split_first_chunk::<N>()
            .ok_or(BridgeError::ArtifactUnsealed)?;
        self.0 = rest;
        Ok(*taken)
    }

    /// The next word of 32 bits, little-endian.
    fn word(&mut self) -> Result<u32, BridgeError> {
        self.array::<WORD_BYTES>().map(u32::from_le_bytes)
    }
}

/// Reads the signed table: its version, its artifacts, their hashes and their needs. Refused
/// (`gpu.artifact_unsealed`) for any other version, a table cut short or longer than it says, a
/// name the boundary does not know (a name of bytes that are not UTF-8 among them). Off the image:
/// it allocates.
fn read_table(table: &[u8]) -> Result<Box<[ArtifactSeal]>, BridgeError> {
    let mut reader = TableReader(table);
    if reader.word()? != TABLE_VERSION {
        return Err(BridgeError::ArtifactUnsealed);
    }
    let count = reader.word()?;
    // The count comes from the table: the room asked is capped by the artifacts its bytes can hold.
    let fits = reader.0.len() / (HASH_BYTES + WORD_BYTES);
    let mut artifacts =
        Vec::with_capacity(usize::try_from(count).map_or(fits, |count| count.min(fits)));
    for _ in 0..count {
        let hash = reader.array::<HASH_BYTES>()?;
        let mut needs = NeedSet::default();
        for _ in 0..reader.word()? {
            let length =
                usize::try_from(reader.word()?).map_err(|_| BridgeError::ArtifactUnsealed)?;
            needs.0 |= NeedSet::of_name(reader.take(length)?)?.0;
        }
        artifacts.push(ArtifactSeal { hash, needs });
    }
    if !reader.0.is_empty() {
        return Err(BridgeError::ArtifactUnsealed);
    }
    Ok(artifacts.into_boxed_slice())
}

/// The public key of the build (`gpu.shader.trust_key`), its 64 lowercase hexadecimal digits read
/// (the one text of the writer, `t3dd_base::write_hex`); none when the variable was absent, empty
/// or not a key, so that every package is refused.
fn trust_key() -> Option<ed25519_compact::PublicKey> {
    let text = TRUST_KEY?.as_bytes();
    if text.len() != KEY_BYTES * HEX_DIGITS_PER_BYTE {
        return None;
    }
    let mut key = [0; KEY_BYTES];
    let (pairs, _) = text.as_chunks::<HEX_DIGITS_PER_BYTE>();
    for (byte, &[high, low]) in key.iter_mut().zip(pairs) {
        *byte = (hex_digit_value(high)? << NIBBLE_BITS) | hex_digit_value(low)?;
    }
    Some(ed25519_compact::PublicKey::new(key))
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
        let key = trust_key().ok_or(BridgeError::ArtifactUnsealed)?;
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
        let missing = seal.needs.missing_from(self.pipeline_home().carried());
        if !missing.is_empty() {
            return Err(BridgeError::ArtifactNeedsUnsupported {
                artifact: artifact.index,
                missing,
            });
        }
        // The one copy: the bytes Metal reads are those hashed, nothing writes them after.
        let copy: Box<[u8]> = artifact.bytes.into();
        if blake3::hash(&copy).as_bytes() != &seal.hash {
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

    /// A table of `artifacts`, each its hash and the names it needs, in the form of the writer.
    fn table_of(artifacts: &[([u8; HASH_BYTES], &[&str])]) -> Vec<u8> {
        let word = |count: usize| u32::try_from(count).unwrap_or(u32::MAX).to_le_bytes();
        let mut table = Vec::new();
        table.extend_from_slice(&TABLE_VERSION.to_le_bytes());
        table.extend_from_slice(&word(artifacts.len()));
        for (hash, needs) in artifacts {
            table.extend_from_slice(hash);
            table.extend_from_slice(&word(needs.len()));
            for need in *needs {
                table.extend_from_slice(&word(need.len()));
                table.extend_from_slice(need.as_bytes());
            }
        }
        table
    }

    /// `unknown_need_is_refused` (§3.14; `workspace.md` amendment 50 point 14): a table that names
    /// a capability the boundary does not know is refused as a whole; one that names known ones
    /// gives each artifact its needs. Read on the reader of the table, which the verification
    /// calls once the signature holds.
    #[test]
    fn unknown_need_is_refused() {
        let known = table_of(&[([1; HASH_BYTES], &["mesh_shader", "dxr"]), ([2; 32], &[])]);
        let read = read_table(&known).ok().unwrap_or_default();
        assert_eq!(read.len(), 2);
        let names: Vec<_> = read[0].needs.names().collect();
        assert_eq!(names, ["mesh_shader", "dxr"]);
        assert!(read[1].needs.is_empty());
        let unknown = table_of(&[([1; HASH_BYTES], &["a_name_nobody_wrote"])]);
        assert_eq!(
            read_table(&unknown).err(),
            Some(BridgeError::ArtifactUnsealed)
        );
    }

    /// `table_of_another_form_is_refused` (§3.14): another version, a table cut short, bytes past
    /// its end, a name that is not a name: each refused, never read in part.
    #[test]
    fn table_of_another_form_is_refused() {
        let good = table_of(&[([3; HASH_BYTES], &["ray_query"])]);
        let mut versioned = good.clone();
        versioned[0] = 2;
        let short = &good[..good.len() - 1];
        let mut long = good.clone();
        long.push(0);
        let mut not_utf8 = table_of(&[([3; HASH_BYTES], &["ray_query"])]);
        let last = not_utf8.len() - 1;
        not_utf8[last] = 0xff;
        for table in [&versioned[..], short, &long[..], &not_utf8[..]] {
            assert_eq!(read_table(table).err(), Some(BridgeError::ArtifactUnsealed));
        }
        assert!(read_table(&good).is_ok());
    }
}
