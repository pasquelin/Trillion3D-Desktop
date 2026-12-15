//! The tests of the seal on the reference backend (`docs/design/gpu.md` amendment 67 line 9,
//! G-S9), and the packages the tests of the pipelines verify: signed by a key of the tests and
//! verified under it, the reading of the key of the build aside (`verify_under`), so that every
//! road of the verification is played without the private key of the machine.

use t3dd_collections::{CONTENT_HASH_BYTES, ContentHash};
use t3dd_gpu_words::{PathId, PathSet};

use super::*;
use crate::backend::DeviceOptions;
use crate::model::identity::ApiFamily;
use crate::pipeline::desc::{SIGNATURE_BYTES, SealedArtifact, VerifiedPackage};
use crate::reference::{ALL_LINKS, simulated_profile};
use crate::settings::base::{AutoOffChoice, GpuPathSettings, GpuQueueSettings, PathSettingValues};

/// Fixed (test): the seed of the key of the tests; never the key of a machine.
const TEST_SEED: [u8; 32] = [7; 32];

/// The key pair of the tests.
fn test_keys() -> ed25519_compact::KeyPair {
    ed25519_compact::KeyPair::from_seed(ed25519_compact::Seed::new(TEST_SEED))
}

/// The signed table of `artifacts` (their hashes and the names they need), in the form of the
/// writer.
fn table_of(artifacts: &[(ContentHash, &[&str])]) -> Vec<u8> {
    let word = |count: usize| u32::try_from(count).unwrap_or(u32::MAX).to_le_bytes();
    let mut table = Vec::new();
    table.extend_from_slice(&TABLE_VERSION.to_le_bytes());
    table.extend_from_slice(&word(artifacts.len()));
    for (hash, needs) in artifacts {
        table.extend_from_slice(&hash.0);
        table.extend_from_slice(&word(needs.len()));
        for need in *needs {
            table.extend_from_slice(&word(need.len()));
            table.extend_from_slice(need.as_bytes());
        }
    }
    table
}

/// `table` signed by the key of the tests.
fn signed(table: &[u8]) -> [u8; SIGNATURE_BYTES] {
    *test_keys().sk.sign(table, None)
}

/// A package verified under the key of the tests.
pub(crate) struct Sealed {
    package: VerifiedPackage,
}

impl Sealed {
    /// The artifact `index` of the package, of `bytes`.
    pub(crate) fn artifact<'p>(&'p self, bytes: &'p [u8], index: u32) -> SealedArtifact<'p> {
        SealedArtifact {
            bytes,
            package: &self.package,
            index,
        }
    }
}

/// The package of `artifacts` (their bytes and the names they need), signed and verified under the
/// key of the tests.
pub(crate) fn seal(artifacts: &[(&[u8], &[&str])]) -> Sealed {
    let hashed: Vec<(ContentHash, &[&str])> = artifacts
        .iter()
        .map(|(bytes, needs)| (ContentHash::of(bytes), *needs))
        .collect();
    let table = table_of(&hashed);
    let package = verify_under(Some(&test_keys().pk), &table, &signed(&table))
        .unwrap_or_else(|error| panic!("the package of the tests verifies: {error}"));
    Sealed { package }
}

/// A device of the reference of Vulkan's column, `gpu.mesh.mode = off`.
fn without_mesh() -> crate::device::GpuDevice {
    let queue = GpuQueueSettings::default();
    let force = GpuPathSettings::default().force;
    let paths = PathSettingValues {
        queue: &queue,
        tile: Default::default(),
        mesh: AutoOffChoice::Off,
        rays: Default::default(),
        indirect_max_level: None,
        force: &force,
    }
    .forces()
    .unwrap_or_else(|capability| panic!("{capability} takes the value written"));
    crate::retire::tests::device(&DeviceOptions {
        paths,
        ..DeviceOptions::default()
    })
}

/// `reference_refuses_an_unsealed_artifact`: bytes changed after their seal, or a package whose
/// proof is not the reference's, never pass.
#[test]
fn reference_refuses_an_unsealed_artifact() {
    let sealed = seal(&[(b"kernel", &[])]);
    let capabilities = without_mesh().capabilities().to_owned();
    assert_eq!(
        check_artifact(&sealed.artifact(b"kernel", 0), &capabilities),
        Ok(())
    );
    assert_eq!(
        check_artifact(&sealed.artifact(b"kernel!", 0), &capabilities),
        Err(GpuError::ArtifactUnsealed { artifact: Some(0) })
    );
    let forged = VerifiedPackage::from_proof(ContentHash::of(b"forged"), 1, Box::new(0_u8));
    let foreign = SealedArtifact {
        bytes: b"kernel",
        package: &forged,
        index: 0,
    };
    assert_eq!(
        check_artifact(&foreign, &capabilities),
        Err(GpuError::ArtifactUnsealed { artifact: Some(0) })
    );
}

/// `reference_refuses_a_foreign_key`: a table signed by another key, or whose bytes changed after
/// they were signed, is refused as a whole.
#[test]
fn reference_refuses_a_foreign_key() {
    let table = table_of(&[(ContentHash::of(b"kernel"), &[])]);
    let other =
        ed25519_compact::KeyPair::from_seed(ed25519_compact::Seed::new([TEST_SEED[0] + 1; 32]));
    let theirs = *other.sk.sign(&table, None);
    let unsealed = Err(GpuError::ArtifactUnsealed { artifact: None });
    assert_eq!(
        verify_under(Some(&test_keys().pk), &table, &theirs).map(|package| package.artifacts()),
        unsealed
    );
    let mut changed = table.clone();
    changed.push(0);
    assert_eq!(
        verify_under(Some(&test_keys().pk), &changed, &signed(&table))
            .map(|package| package.artifacts()),
        unsealed
    );
    assert_eq!(
        verify_under(Some(&test_keys().pk), &table, &signed(&table))
            .map(|package| (package.artifacts(), package.table_hash())),
        Ok((1, ContentHash::of(&table)))
    );
}

/// `reference_refuses_a_capability_it_lacks`: an artifact that needs what the device does not
/// carry, or carries turned off, is refused before anything, naming each; a name no path has
/// refuses the table.
#[test]
fn reference_refuses_a_capability_it_lacks() {
    let sealed = seal(&[(b"meshes", &["mesh_shader", "dxr"]), (b"plain", &[])]);
    let device = without_mesh();
    let capabilities = device.capabilities();
    assert_eq!(
        check_artifact(&sealed.artifact(b"meshes", 0), capabilities),
        Err(GpuError::ArtifactNeedsUnsupported {
            artifact: 0,
            absent: PathSet::EMPTY.with(PathId::DXR),
            not_turned_on: PathSet::EMPTY.with(PathId::MESH_SHADER),
        })
    );
    assert_eq!(
        check_artifact(&sealed.artifact(b"plain", 1), capabilities),
        Ok(())
    );
    // A path of the table that no artifact may need is refused as a name nobody wrote: the one
    // closed list of the boundaries (`SEALED_NEEDS`).
    for name in ["a_name_nobody_wrote", "argument_table"] {
        let refused = table_of(&[(ContentHash::of(b"x"), &[name])]);
        assert_eq!(
            verify_under(Some(&test_keys().pk), &refused, &signed(&refused))
                .map(|package| package.artifacts()),
            Err(GpuError::ArtifactUnsealed { artifact: None })
        );
    }
    let unknown = table_of(&[(ContentHash::of(b"x"), &["a_name_nobody_wrote"])]);
    assert_eq!(
        verify_under(Some(&test_keys().pk), &unknown, &signed(&unknown))
            .map(|package| package.artifacts()),
        Err(GpuError::ArtifactUnsealed { artifact: None })
    );
    // On a device that carries the meshes turned on, only the path of another API is missing.
    let full = crate::retire::tests::device(&DeviceOptions::default());
    let profile = simulated_profile(ApiFamily::Vulkan, ALL_LINKS);
    assert_eq!(full.capabilities().profile().column, profile.column);
    assert_eq!(
        check_artifact(&sealed.artifact(b"meshes", 0), full.capabilities()),
        Err(GpuError::ArtifactNeedsUnsupported {
            artifact: 0,
            absent: PathSet::EMPTY.with(PathId::DXR),
            not_turned_on: PathSet::EMPTY,
        })
    );
}

/// The table of two artifacts the writer of the repository writes byte for byte
/// (`shaders-et-pipelines.md` §12, `signed_table_form_is_unchanged`): the version 1, the count 2,
/// then the hash of 32 bytes `0x11`, one need `mesh_shader`, then the hash of 32 bytes `0x22`,
/// no need.
fn writer_table() -> Vec<u8> {
    [
        &[1, 0, 0, 0][..],
        &[2, 0, 0, 0],
        &[0x11; CONTENT_HASH_BYTES],
        &[1, 0, 0, 0],
        &[11, 0, 0, 0],
        b"mesh_shader",
        &[0x22; CONTENT_HASH_BYTES],
        &[0, 0, 0, 0],
    ]
    .concat()
}

/// `reference_reads_the_table_form_of_the_writer` (amendment 67 line 9 (d)): the reference reads
/// the very bytes the writer's own test fixes, a form changed on one side fails one of the two.
#[test]
fn reference_reads_the_table_form_of_the_writer() {
    let writer = writer_table();
    assert_eq!(
        read_table(&writer),
        Ok(vec![
            ArtifactSeal {
                hash: ContentHash([0x11; CONTENT_HASH_BYTES]),
                needs: PathSet::EMPTY.with(PathId::MESH_SHADER),
            },
            ArtifactSeal {
                hash: ContentHash([0x22; CONTENT_HASH_BYTES]),
                needs: PathSet::EMPTY,
            },
        ]
        .into_boxed_slice())
    );
    assert_eq!(
        table_of(&[
            (ContentHash([0x11; CONTENT_HASH_BYTES]), &["mesh_shader"]),
            (ContentHash([0x22; CONTENT_HASH_BYTES]), &[]),
        ]),
        writer
    );
    // Cut short, longer, or of another version: refused, never read in part.
    let unsealed = Err(GpuError::ArtifactUnsealed { artifact: None });
    assert_eq!(read_table(&writer[..writer.len() - 1]), unsealed);
    let mut longer = writer.clone();
    longer.push(0);
    assert_eq!(read_table(&longer), unsealed);
    let mut versioned = writer;
    versioned[0] = 2;
    assert_eq!(read_table(&versioned), unsealed);
}

/// `reference_without_key_trusts_nothing` (amendment 67 line 9 (c)): without a key of the build no
/// package is ever verified, and a key that is not one is no key.
#[test]
fn reference_without_key_trusts_nothing() {
    let table = table_of(&[(ContentHash::of(b"kernel"), &[])]);
    assert_eq!(
        verify_under(None, &table, &signed(&table)).map(|package| package.artifacts()),
        Err(GpuError::ArtifactUnsealed { artifact: None })
    );
    assert!(key_of("").is_none());
    assert!(key_of("not a key").is_none());
    let mut upper = String::new();
    for _ in 0..KEY_BYTES {
        upper.push_str("AB");
    }
    assert!(
        key_of(&upper).is_none(),
        "one text per key: lowercase alone"
    );
    let mut written = [0_u8; KEY_BYTES * t3dd_base::HEX_DIGITS_PER_BYTE];
    t3dd_base::write_hex(test_keys().pk.as_ref(), &mut written);
    let text = core::str::from_utf8(&written).unwrap_or_default();
    assert_eq!(key_of(text), Some(test_keys().pk));
}
