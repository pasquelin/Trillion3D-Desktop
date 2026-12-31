//! The package of an artifact that runs nothing, for the suite and the tests of the crates that draw
//! through the layer: the reference hashes an artifact and never runs its bytes, so a pipeline of
//! such a package is made, bound and drawn with as any other, without the sealed test shaders.
//!
//! Only under the option `conformance`, which no shipped build turns on; its proof is the
//! reference's, which every other realization refuses.

use t3dd_collections::ContentHash;
use t3dd_gpu_words::{PathSet, SealEntry};

use super::ReferenceSeal;
use crate::pipeline::desc::VerifiedPackage;

/// The package whose one artifact is `artifact`, which needs no path. Off the image.
pub(crate) fn package_of(artifact: &[u8]) -> VerifiedPackage {
    let hash = ContentHash::of(artifact);
    VerifiedPackage::from_proof(
        hash,
        1,
        Box::new(ReferenceSeal {
            artifacts: Box::new([SealEntry {
                hash,
                needs: PathSet::EMPTY,
            }]),
        }),
    )
}
