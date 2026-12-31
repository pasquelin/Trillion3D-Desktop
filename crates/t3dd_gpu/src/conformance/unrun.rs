//! Pipelines that run nothing, for the tests of the crates that record draws and computations through
//! the layer: ready at once on the reference, without the sealed test shaders.

use t3dd_alloc::MemoryAccount;
use t3dd_collections::{NameId, intern};

use super::sealed::{desc, render_desc};
use crate::device::GpuDevice;
use crate::memory::kinds::TextureFormat;
use crate::model::handles::PipelineId;
use crate::pipeline::desc::{PipelineKind, SealedArtifact, StageEntry, TargetShape};
use crate::reference::seal::unrun::package_of;

/// Fixed (test): the bytes of the artifact, which the reference hashes and never runs.
const ARTIFACT: &[u8] = b"an artifact that runs nothing";
/// Fixed (test): its function of vertices.
const VERTEX_ENTRY: &str = "unrun_vertex";
/// Fixed (test): its function of fragments.
const FRAGMENT_ENTRY: &str = "unrun_fragment";

/// Fixed (test): its function of computation.
const KERNEL_ENTRY: &str = "unrun_kernel";
/// Fixed (structure): the group of its function of computation: one thread, never run.
const KERNEL_GROUP: [u32; 3] = [1; 3];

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

/// A pipeline of computation of `device`, as [`unrun_pipeline`] makes one of draws.
///
/// # Panics
///
/// When the table of names refuses the name of its function.
pub fn unrun_kernel(
    device: &GpuDevice,
    push_bytes: u32,
    name: NameId,
    account: MemoryAccount,
) -> PipelineId {
    let package = package_of(ARTIFACT);
    let entry =
        intern(KERNEL_ENTRY).unwrap_or_else(|error| panic!("the name {KERNEL_ENTRY}: {error:?}"));
    device.create_pipeline_now(&desc(
        PipelineKind::Compute {
            kernel: StageEntry {
                artifact: SealedArtifact {
                    bytes: ARTIFACT,
                    package: &package,
                    index: 0,
                },
                entry,
            },
            group: KERNEL_GROUP,
        },
        (TargetShape::Flexible, None),
        (push_bytes, name, account),
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::conformance::open_reference;
    use crate::pipeline::state::PipelineState;

    /// The pipelines of the tests are ready at once on the reference. Fault to be seen: its artifact
    /// hashed otherwise than its table says, the pipelines refused as unsealed.
    #[test]
    fn a_pipeline_that_runs_nothing_is_ready_at_once() {
        let device = open_reference().unwrap_or_else(|error| panic!("the device: {error}"));
        let name = intern("gpu.tests.unrun").unwrap_or_else(|error| panic!("a name: {error:?}"));
        let account = t3dd_alloc::declare_account("gpu.tests.unrun")
            .unwrap_or_else(|error| panic!("an account: {error:?}"));
        let pipeline = unrun_pipeline(&device, TextureFormat::Bgra8Unorm, 16, name, account);
        assert_eq!(device.pipeline_state(pipeline), PipelineState::Ready);
        let kernel = unrun_kernel(&device, 16, name, account);
        assert_eq!(device.pipeline_state(kernel), PipelineState::Ready);
    }
}
