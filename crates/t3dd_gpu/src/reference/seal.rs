//! The seal of the artifacts of shaders, on the reference backend (`docs/design/gpu.md` §3.14,
//! amendment 67 line 9, G-S9): the reference verifies a package as the boundaries do, so that a
//! test of the reference proves the road of the game. It never runs the bytes of an artifact: it
//! hashes them.
//!
//! - **The signature** of the table, Ed25519, under the key of the build `gpu.shader.trust_key`,
//!   read from `T3DD_GPU_SHADER_TRUST_KEY` when the crate is built (`option_env!`, DEC-094), never
//!   at run time; without it, no key is trusted and every package is refused.
//! - **At the creation**, the BLAKE3 hash of each artifact, computed on the bytes given, compared
//!   with its table; the capabilities it needs, by the names of the table of paths, compared with
//!   what the device turned on at its opening.
//!
//! **The form of the signed table** (amendment 62 line 13 (b)): a word of 32 bits little-endian,
//! the version `1`; the count of the artifacts; then, per artifact in the order of the package,
//! its BLAKE3 hash (32 bytes), the count of the capabilities it needs and each of them, its length
//! before its bytes of UTF-8. A second reading of the form the boundary of Metal reads too
//! (amendment 67 line 9 (d)); the test `reference_reads_the_table_form_of_the_writer` holds it
//! against the same bytes as the writer's, and one crate of the form is followed by line 13 bis.

use t3dd_base::{HEX_DIGITS_PER_BYTE, hex_digit_value};
use t3dd_collections::{CONTENT_HASH_BYTES, ContentHash};
use t3dd_gpu_words::{PathId, PathSet};

use crate::model::capability::GpuCapabilities;
use crate::model::error::GpuError;
use crate::pipeline::desc::{SIGNATURE_BYTES, SealedArtifact, VerifiedPackage};

/// Fixed (format): the version of the signed table this module reads, its first word.
const TABLE_VERSION: u32 = 1;

/// Fixed (format): the bytes of a count or of a length of the signed table: a word of 32 bits.
const WORD_BYTES: usize = size_of::<u32>();

/// Fixed (format): the bytes of an Ed25519 public key, written in lowercase hexadecimal in the
/// build setting `gpu.shader.trust_key`: two digits a byte.
const KEY_BYTES: usize = ed25519_compact::PublicKey::BYTES;

/// Fixed (format): the bits of one hexadecimal digit.
const NIBBLE_BITS: u32 = 4;

/// The public key every package is verified under (`gpu.shader.trust_key`, a setting of build):
/// read from the variable when the crate is built, never at run time; absent or empty, no package
/// is ever accepted.
const TRUST_KEY: Option<&str> = option_env!("T3DD_GPU_SHADER_TRUST_KEY");

/// What the signed table says of one artifact.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct ArtifactSeal {
    /// The BLAKE3 hash of its bytes.
    hash: ContentHash,
    /// The paths it needs.
    needs: PathSet,
}

/// The proof the reference gives a verified package: the table it read once its signature held.
/// No constructor outside this module: a package of another realization, or forged, holds none.
#[derive(Debug)]
pub(crate) struct ReferenceSeal {
    artifacts: Box<[ArtifactSeal]>,
}

/// The bytes of the signed table not yet read.
struct TableReader<'t>(&'t [u8]);

/// The refusal of a table outside its seal.
const UNSEALED_TABLE: GpuError = GpuError::ArtifactUnsealed { artifact: None };

impl<'t> TableReader<'t> {
    fn take(&mut self, bytes: usize) -> Result<&'t [u8], GpuError> {
        let (taken, rest) = self.0.split_at_checked(bytes).ok_or(UNSEALED_TABLE)?;
        self.0 = rest;
        Ok(taken)
    }

    fn array<const N: usize>(&mut self) -> Result<[u8; N], GpuError> {
        let (taken, rest) = self.0.split_first_chunk::<N>().ok_or(UNSEALED_TABLE)?;
        self.0 = rest;
        Ok(*taken)
    }

    fn word(&mut self) -> Result<u32, GpuError> {
        self.array::<WORD_BYTES>().map(u32::from_le_bytes)
    }
}

/// Reads the signed table: refused (`gpu.artifact_unsealed`) for another version, a table cut
/// short or longer than it says, a name no path has. Off the image: it allocates.
fn read_table(table: &[u8]) -> Result<Box<[ArtifactSeal]>, GpuError> {
    let mut reader = TableReader(table);
    if reader.word()? != TABLE_VERSION {
        return Err(UNSEALED_TABLE);
    }
    let count = reader.word()?;
    // The count comes from the table: the room asked is capped by what its bytes can hold.
    let fits = reader.0.len() / (CONTENT_HASH_BYTES + WORD_BYTES);
    let mut artifacts =
        Vec::with_capacity(usize::try_from(count).map_or(fits, |count| count.min(fits)));
    for _ in 0..count {
        let hash = ContentHash(reader.array::<CONTENT_HASH_BYTES>()?);
        let mut needs = PathSet::EMPTY;
        for _ in 0..reader.word()? {
            let length = usize::try_from(reader.word()?).map_err(|_| UNSEALED_TABLE)?;
            needs = needs.with(PathId::named(reader.take(length)?).ok_or(UNSEALED_TABLE)?);
        }
        artifacts.push(ArtifactSeal { hash, needs });
    }
    if !reader.0.is_empty() {
        return Err(UNSEALED_TABLE);
    }
    Ok(artifacts.into_boxed_slice())
}

/// The public key written in `text`, 64 lowercase hexadecimal digits; none for any other text.
fn key_of(text: &str) -> Option<ed25519_compact::PublicKey> {
    let text = text.as_bytes();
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

/// Verifies `table` under the key of the build.
pub(super) fn verify_package(
    table: &[u8],
    signature: &[u8; SIGNATURE_BYTES],
) -> Result<VerifiedPackage, GpuError> {
    verify_under(TRUST_KEY.and_then(key_of).as_ref(), table, signature)
}

/// Verifies `table` under `key`: its signature, then its form. `None`: no key trusted, every
/// package refused. One signature verified, one hash of the table, the table read.
fn verify_under(
    key: Option<&ed25519_compact::PublicKey>,
    table: &[u8],
    signature: &[u8; SIGNATURE_BYTES],
) -> Result<VerifiedPackage, GpuError> {
    let key = key.ok_or(UNSEALED_TABLE)?;
    key.verify(table, &ed25519_compact::Signature::new(*signature))
        .map_err(|_| UNSEALED_TABLE)?;
    let artifacts = read_table(table)?;
    let count = u32::try_from(artifacts.len()).map_err(|_| UNSEALED_TABLE)?;
    Ok(VerifiedPackage::from_proof(
        ContentHash::of(table),
        count,
        Box::new(ReferenceSeal { artifacts }),
    ))
}

/// Compares `artifact` with its table, as a boundary does before any native call: the proof of its
/// package is the reference's, its index in the table, what it needs turned on by the device of
/// `capabilities`, then its bytes hashed and compared. Off the image, at the creation.
///
/// # Errors
///
/// `gpu.artifact_unsealed`; `gpu.artifact_needs_unsupported`, naming each capability missing.
pub(super) fn check_artifact(
    artifact: &SealedArtifact<'_>,
    capabilities: &GpuCapabilities,
) -> Result<(), GpuError> {
    let unsealed = GpuError::ArtifactUnsealed {
        artifact: Some(artifact.index),
    };
    let seal = artifact
        .package
        .proof()
        .downcast_ref::<ReferenceSeal>()
        .and_then(|proof| proof.artifacts.get(usize::try_from(artifact.index).ok()?))
        .ok_or(unsealed)?;
    let (absent, not_turned_on) = capabilities.missing_needs(seal.needs);
    if !absent.is_empty() || !not_turned_on.is_empty() {
        return Err(GpuError::ArtifactNeedsUnsupported {
            artifact: artifact.index,
            absent,
            not_turned_on,
        });
    }
    if ContentHash::of(artifact.bytes) != seal.hash {
        return Err(unsealed);
    }
    Ok(())
}

#[cfg(test)]
pub(crate) mod tests;
