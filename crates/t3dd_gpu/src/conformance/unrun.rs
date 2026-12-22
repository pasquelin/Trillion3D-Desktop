//! A render pipeline that runs nothing, for the tests of the crates that record draws through the
//! layer: ready at once on the reference, without the sealed test shaders.

use t3dd_alloc::MemoryAccount;
use t3dd_collections::{NameId, intern};

use super::sealed::render_desc;
use crate::device::GpuDevice;
use crate::memory::kinds::TextureFormat;
use crate::model::handles::PipelineId;
use crate::pipeline::desc::SealedArtifact;
use crate::reference::seal::unrun::package_of;

/// Fixed (test): the bytes of the artifact, which the reference hashes and never runs.
const ARTIFACT: &[u8] = b"an artifact that runs nothing";
/// Fixed (test): its function of vertices.
const VERTEX_ENTRY: &str = "unrun_vertex";
/// Fixed (test): its function of fragments.
const FRAGMENT_ENTRY: &str = "unrun_fragment";

/// A pipeline of `device`, a device of the reference, that draws into one target of `color` with a
/// block of pushed data of `push_bytes`; made at once, named `name`, counted in `account`. Its
/// state says how its creation ended; another realization refuses it (`gpu.artifact_unsealed`).
///
/// # Panics
///
/// When the table of names refuses the names of its functions.
pub fn unrun_pipeline(
    device: &GpuDevice,
    color: TextureFormat,
    push_bytes: u32,
    name: NameId,
    account: MemoryAccount,
) -> PipelineId {
    let package = package_of(ARTIFACT);
    let artifact = SealedArtifact {
        bytes: ARTIFACT,
        package: &package,
        index: 0,
    };
    let [vertex, fragment] = [VERTEX_ENTRY, FRAGMENT_ENTRY]
        .map(|entry| intern(entry).unwrap_or_else(|error| panic!("the name {entry}: {error:?}")));
    device.create_pipeline_now(&render_desc(
        (artifact, vertex, fragment),
        (color, None),
        None,
        (push_bytes, name, account),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conformance::open_reference;
    use crate::pipeline::state::PipelineState;

    /// The pipeline of the tests is ready at once on the reference. Fault to be seen: its artifact
    /// hashed otherwise than its table says, the pipeline refused as unsealed.
    #[test]
    fn a_pipeline_that_runs_nothing_is_ready_at_once() {
        let device = open_reference().unwrap_or_else(|error| panic!("the device: {error}"));
        let name = intern("gpu.tests.unrun").unwrap_or_else(|error| panic!("a name: {error:?}"));
        let account = t3dd_alloc::declare_account("gpu.tests.unrun")
            .unwrap_or_else(|error| panic!("an account: {error:?}"));
        let pipeline = unrun_pipeline(&device, TextureFormat::Bgra8Unorm, 16, name, account);
        assert_eq!(device.pipeline_state(pipeline), PipelineState::Ready);
    }
}
