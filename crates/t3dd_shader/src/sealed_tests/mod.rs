//! The tests of the module that read the package of test shaders the tooling seals
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/007-plan-de-tests-et-de-mesures.md` §12, §14): its artifacts, its signed table and its
//! signature, verified for real under the key of the build, put into a package of the format of the
//! engine, loaded and prepared by the system on a device the module `gpu` opens and arms. Each is
//! ignored by default and run by the step `sealed-draw` of `tools/check.sh`, which exports the folder
//! of the package (`T3DD_TEST_SHADERS`) and the key of the build (`T3DD_GPU_SHADER_TRUST_KEY`);
//! without the folder each says it is skipped, never fails; a folder named whose files cannot be
//! read fails it.
//!
//! The device is the reference backend of the layer, opened by the module `gpu` as a game opens its
//! own: the realization of Metal creates no pipeline yet, and the reference verifies a package and
//! hashes each artifact as the boundaries do, so that the road of the game is the one proved.

mod life;
pub(crate) mod load;
pub(crate) mod loading;
mod system;

use t3dd_gpu::conformance::SealedPackage;
use t3dd_shader_package::format::SIGNATURE_BYTES;

/// The package of test shaders: its signed table, its signature, and its artifacts in the order
/// of its table.
struct TestShaders {
    table: Vec<u8>,
    signature: [u8; SIGNATURE_BYTES],
    /// Per artifact of the table: its name and its bytes.
    artifacts: Vec<(String, Vec<u8>)>,
}

impl TestShaders {
    /// The package of the folder the variable names; none, said, without it. Each artifact is
    /// placed at the rank of its hash in the table.
    fn read() -> Option<Self> {
        let package = SealedPackage::for_a_test()?;
        let mut artifacts: Vec<(u32, String, Vec<u8>)> = [
            "depth_pair",
            "read_span",
            "read_texels",
            "sample_case",
            "triangle",
            "write_args",
            "write_id",
        ]
        .into_iter()
        .map(|name| {
            let (bytes, rank) = package
                .artifact(name)
                .unwrap_or_else(|fault| panic!("{fault}"));
            (rank, name.to_owned(), bytes)
        })
        .collect();
        artifacts.sort_by_key(|(rank, _, _)| *rank);
        Some(Self {
            table: package.table().to_vec(),
            signature: *package.signature(),
            artifacts: artifacts
                .into_iter()
                .map(|(_, name, bytes)| (name, bytes))
                .collect(),
        })
    }

    /// The rank of the artifact `name` in the table.
    fn rank(&self, name: &str) -> u32 {
        let Some(rank) = self.artifacts.iter().position(|(listed, _)| listed == name) else {
            panic!("the package holds {name}");
        };
        t3dd_base::saturated_u32(rank)
    }
}
