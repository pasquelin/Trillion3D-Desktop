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

use std::path::{Path, PathBuf};

use t3dd_collections::ContentHash;
use t3dd_shader_package::format::SIGNATURE_BYTES;

/// Fixed (format): the variable that names the folder of the package (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`
/// point 5).
const PACKAGE_VARIABLE: &str = "T3DD_TEST_SHADERS";

/// Fixed (format): what a sealed test says without the package (`docs/specs/P1-coeur-du-moteur/008-modules-et-compilation/001-workspace-sommaire-et-validation.md`
/// point 1).
const NO_PACKAGE: &str = "skipped: no sealed test shaders (run cargo xtask call \
                          dev.test_shaders.generate and export what it says)";

/// The package of test shaders: its signed table, its signature, and its artifacts in the order
/// of its table.
struct TestShaders {
    table: Vec<u8>,
    signature: [u8; SIGNATURE_BYTES],
    /// Per artifact of the table: its name and its bytes.
    artifacts: Vec<(String, Vec<u8>)>,
}

impl TestShaders {
    /// The package of the folder the variable names; none, said, without it.
    fn read() -> Option<Self> {
        let found =
            std::env::var_os(PACKAGE_VARIABLE).map(|folder| Self::read_in(&PathBuf::from(folder)));
        if found.is_none() {
            eprintln!("{NO_PACKAGE}");
        }
        found
    }

    /// The package of `folder`: a file that cannot be read fails the test, the package was asked
    /// for and is not there. Each artifact is placed at the rank of its hash in the table.
    fn read_in(folder: &Path) -> Self {
        let read = |name: &str| {
            std::fs::read(folder.join(name)).unwrap_or_else(|error| {
                panic!("{PACKAGE_VARIABLE} names {folder:?}, whose {name} is unreadable: {error}")
            })
        };
        let table = read("table");
        let signature: [u8; SIGNATURE_BYTES] = read("signature")
            .try_into()
            .unwrap_or_else(|_| panic!("the signature of {folder:?} has not its length"));
        let Some(head) = t3dd_gpu_words::SealTable::open(&table) else {
            panic!("the table of {folder:?} is not one");
        };
        let mut hashes: Vec<ContentHash> = Vec::new();
        let Some(()) = head.read(&mut |entry| hashes.push(entry.hash)) else {
            panic!("the table of {folder:?} cannot be read");
        };
        let mut artifacts: Vec<Option<(String, Vec<u8>)>> = vec![None; hashes.len()];
        for name in [
            "depth_pair",
            "read_span",
            "read_texels",
            "sample_case",
            "triangle",
            "write_args",
            "write_id",
        ] {
            let bytes = read(&format!("{name}.metallib"));
            let hash = ContentHash::of(&bytes);
            let Some(rank) = hashes.iter().position(|listed| *listed == hash) else {
                panic!("{name}.metallib of {folder:?} is not in its table");
            };
            artifacts[rank] = Some((name.to_owned(), bytes));
        }
        Self {
            table,
            signature,
            artifacts: artifacts.into_iter().flatten().collect(),
        }
    }

    /// The rank of the artifact `name` in the table.
    fn rank(&self, name: &str) -> u32 {
        let Some(rank) = self.artifacts.iter().position(|(listed, _)| listed == name) else {
            panic!("the package holds {name}");
        };
        t3dd_base::saturated_u32(rank)
    }
}
