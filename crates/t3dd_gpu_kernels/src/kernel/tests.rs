//! The kernels of the artifact and the limits of a device.

use super::*;

/// Fixed (test): the Slang source of the kernels.
const SOURCE: &str = include_str!("../../shaders/kernels.slang");

/// Every kernel names a function of the source, each once, in the order of the set, and the recipe
/// that makes its pipeline. Fault to see failing: the recipes of the mark and of the scatter exchanged.
#[test]
fn every_kernel_names_a_function_of_the_source() {
    for (rank, kernel) in Kernel::ALL.into_iter().enumerate() {
        assert_eq!(kernel.rank(), rank);
        let head = format!("void {}(", kernel.function());
        assert_eq!(SOURCE.matches(&head).count(), 1, "{kernel:?}");
        let recipe = kernel.recipe();
        assert_eq!(
            recipe.name,
            format!("gpu_kernels.{}", kernel.function()),
            "{kernel:?}"
        );
        assert!(
            matches!(recipe.entries, [(_, entry)] if *entry == kernel.function()),
            "{kernel:?}"
        );
    }
    assert_eq!(
        SOURCE.matches("[shader(\"compute\")]").count(),
        Kernel::COUNT
    );
}

/// A device that runs fewer threads in a group than the kernels is refused, naming both.
#[test]
fn a_device_with_small_groups_is_refused() {
    let limits = |most| GpuLimits {
        resource_slots: 0,
        sampler_slots: 0,
        max_buffer_bytes: 0,
        buffer_view_bytes: 0,
        buffer_view_align_bytes: 1,
        max_texture_2d_side: 0,
        max_group_threads: most,
        descriptor_bytes: 0,
        upload_align_bytes: 1,
        texture_to_buffer_align_bytes: 1,
        buffer_to_texture_align_bytes: 1,
        copy_row_pitch_align_bytes: 1,
        color_targets: 0,
        dynamic_states: t3dd_gpu::DynamicStates::NONE,
    };
    assert_eq!(check_limits(&limits(GROUP_THREADS)), Ok(()));
    assert_eq!(
        check_limits(&limits(GROUP_THREADS - 1)),
        Err(KernelError::GroupTooSmall {
            needed: GROUP_THREADS,
            most: GROUP_THREADS - 1
        })
    );
}
