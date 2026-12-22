//! The seal of the artifacts of shaders, on the reference backend (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/009-gpu-lectures-gpu-vers-processeur-ex.md` §3.14,
//! `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 9, G-S9): the reference verifies a package as the boundaries do, so that a
//! test of the reference proves the road of the game. It never runs the bytes of an artifact: it
//! hashes them.
//!
//! - **The signature** of the table, Ed25519, under the key of the build `gpu.shader.trust_key`,
//!   read from `T3DD_GPU_SHADER_TRUST_KEY` when `t3dd_gpu` is built (`option_env!`, DEC-094),
//!   by `t3dd_gpu_words::build_trust_key!`, which the boundary of Metal calls too, never at run
//!   time (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 1); without it, no key is trusted and every package is refused.
//! - **At the creation**, the BLAKE3 hash of each artifact, computed on the bytes given, compared
//!   with its table; the capabilities it needs, by the names of the table of paths, compared with
//!   what the device turned on at its opening.
//!
//! **The form of the signed table** (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 13 (b)): a word of 32 bits little-endian,
//! the version `1`; the count of the artifacts; then, per artifact in the order of the package,
//! its BLAKE3 hash (32 bytes), the count of the capabilities it needs and each of them, its length
//! before its bytes of UTF-8. Written once, reader and writer, in `t3dd_gpu_words` (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
//! line 1), which the boundary of Metal and the writer of the tooling take too; its bytes are held
//! there by one test, and `reference_reads_the_table_form_of_the_writer` holds this reading
//! against what the writer writes.

use t3dd_collections::ContentHash;
use t3dd_gpu_words::{SealEntry, SealTable};

use crate::model::capability::GpuCapabilities;
use crate::model::error::GpuError;
use crate::pipeline::desc::{SIGNATURE_BYTES, SealedArtifact, VerifiedPackage};

/// The proof the reference gives a verified package: the table it read once its signature held.
/// No constructor outside this module: a package of another realization, or forged, holds none.
#[derive(Debug)]
pub(crate) struct ReferenceSeal {
    artifacts: Box<[SealEntry]>,
}

/// The refusal of a table outside its seal.
const UNSEALED_TABLE: GpuError = GpuError::ArtifactUnsealed { artifact: None };

/// Reads the signed table (`t3dd_gpu_words::SealTable`): refused (`gpu.artifact_unsealed`) for
/// another version, a table cut short or longer than it says, a name no path has. Off the image:
/// it allocates.
fn read_table(table: &[u8]) -> Result<Box<[SealEntry]>, GpuError> {
    let head = SealTable::open(table).ok_or(UNSEALED_TABLE)?;
    let mut artifacts = Vec::with_capacity(head.room());
    head.read(&mut |entry| artifacts.push(entry))
        .ok_or(UNSEALED_TABLE)?;
    Ok(artifacts.into_boxed_slice())
}

/// Verifies `table` under the key of the build.
pub(super) fn verify_package(
    table: &[u8],
    signature: &[u8; SIGNATURE_BYTES],
) -> Result<VerifiedPackage, GpuError> {
    verify_under(
        t3dd_gpu_words::build_trust_key!()
            .map(ed25519_compact::PublicKey::new)
            .as_ref(),
        table,
        signature,
    )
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
#[cfg(any(test, feature = "conformance"))]
pub(crate) mod unrun;
