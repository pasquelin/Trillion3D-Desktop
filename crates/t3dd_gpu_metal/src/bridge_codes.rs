//! The codes of the refusals of the boundary, held equal to the codes the layer declares.
//!
//! The boundary writes the code of each of its refusals as text: it is a crate apart, under the
//! layer, which does not see the declarations of `t3dd_gpu::codes`. This crate sees both, and
//! checks at compile time that each code the boundary writes is the one declared
//! (`t3dd_base::named_below!`, `docs/design/reglages.md` amendment 61): a code renamed on one
//! side alone does not compile. The codes the boundary writes and the layer does not declare
//! (`gpu.device_opens_exhausted`, `gpu.readback_unavailable`, `gpu.view_not_allowed`,
//! `gpu.pool_busy`, `gpu.not_watch_thread`, `gpu.pool_mismatch`,
//! `gpu.surface.button_row_invalid`, and those of the drawing, `gpu.cut_missing`,
//! `gpu.access_records_full`, `gpu.access_undeclared`, `gpu.artifact_unsealed`,
//! `gpu.artifact_needs_unsupported`, which `gpu-L5` and `metal-dessin` declare) are the
//! boundary's own, written once, there, with no declaration to meet: the function `refusal` of
//! this crate turns each into an error of the layer.
//!
//! The names of the capabilities an artifact may need, which the boundary knows by a closed list
//! (`KNOWN_NEED_NAMES`), are held equal to the names of the table of the paths the same way
//! (`docs/design/gpu.md` amendment 65 line 15).

use t3dd_gpu::{PathId, codes};
use t3dd_metal_bridge::{
    BridgeError, DECLARED_ACCESSES_MOST, KNOWN_NEED_NAMES, PUSH_DATA_MOST_BYTES, PoolExhausted,
    Reservoir, SAMPLER_CASES_LEAST, UploadFull,
};

t3dd_base::named_below! {
    codes::WRONG_DEVICE.as_str() => BridgeError::WrongDevice.code(),
    codes::STALE_HANDLE.as_str() => BridgeError::StaleHandle.code(),
    codes::ALREADY_RETIRING.as_str() => BridgeError::AlreadyRetiring.code(),
    codes::USE_AFTER_DESTROY.as_str() => BridgeError::NotLive.code(),
    codes::TABLE_FULL.as_str() => BridgeError::TableFull.code(),
    codes::PROCESSOR_MEMORY_REFUSED.as_str() => BridgeError::ProcessorMemoryRefused { bytes: 0 }.code(),
    codes::INVALID_DESCRIPTION.as_str() => BridgeError::InvalidDescription.code(),
    codes::READBACK_IN_USE.as_str() => BridgeError::ReadbackInUse.code(),
    codes::READBACK_NOT_REQUESTED.as_str() => BridgeError::ReadbackNotRequested.code(),
    codes::READBACK_ABANDONED.as_str() => BridgeError::ReadbackAbandoned.code(),
    codes::QUEUE_BUSY.as_str() => BridgeError::QueueBusy.code(),
    codes::UNKNOWN_QUEUE.as_str() => BridgeError::UnknownQueue.code(),
    codes::WAIT_NOT_SUBMITTED.as_str() => BridgeError::WaitNotSubmitted.code(),
    codes::ADAPTER_NOT_FOUND.as_str() => BridgeError::AdapterNotFound.code(),
    codes::ADAPTER_BELOW_FLOOR.as_str() => BridgeError::BelowFloor.code(),
    codes::PATH_BLOCKED.as_str() => BridgeError::PathBlocked.code(),
    codes::NATIVE_REFUSED.as_str() => BridgeError::NativeRefused.code(),
    codes::OUT_OF_BOUNDS.as_str() => BridgeError::OutOfBounds.code(),
    codes::USAGE_MISMATCH.as_str() => BridgeError::UsageMismatch.code(),
    codes::CASE_TAKEN.as_str() => BridgeError::CaseTaken.code(),
    codes::NOT_RESIDENT_YET.as_str() => BridgeError::NotResidentYet.code(),
    codes::POOL_EXHAUSTED.as_str() => BridgeError::PoolExhausted.code(),
    codes::NOT_MAIN_THREAD.as_str() => BridgeError::NotMainThread.code(),
    codes::SURFACE_WINDOW_KIND_UNSUPPORTED.as_str() => BridgeError::WindowKindUnsupported.code(),
    codes::SURFACE_WINDOW_UNAVAILABLE.as_str() => BridgeError::WindowUnavailable.code(),
    codes::SURFACE_LINK_ENDED.as_str() => BridgeError::LinkEnded.code(),
    codes::SURFACE_LINK_OUT_OF_BOUNDS.as_str() => BridgeError::LinkOutOfBounds.code(),
    codes::SURFACE_IMAGE_STALE.as_str() => BridgeError::SurfaceImageStale.code(),
    codes::SURFACE_TARGET_TIME_WITH_LINK.as_str() => BridgeError::TargetTimeWithLink.code(),
    codes::UPLOAD_FULL.as_str() => UploadFull { requested: 0, remaining: 0 }.code(),
    codes::POOL_EXHAUSTED.as_str() => PoolExhausted { reservoir: Reservoir::Spare, size: 0 }.code(),
}

/// The paths of the names the boundary knows, in the order of its list (`KNOWN_NEED_NAMES`).
const KNOWN_NEED_PATHS: [PathId; KNOWN_NEED_NAMES.len()] = [
    PathId::MESH_SHADER,
    PathId::SIMDGROUP_MATRIX,
    PathId::SHADER_INT64,
    PathId::RAY_QUERY,
    PathId::DXR,
    PathId::COOPERATIVE_MATRIX,
    PathId::SHADER_MODEL_MATRIX,
    PathId::FRAGMENT_SHADING_RATE,
    PathId::VARIABLE_RATE_SHADING,
    PathId::WORK_GRAPHS,
];

// Each name the boundary knows is the name of its path, in the same order: a name changed on one
// side alone, or a path added to one list alone, does not compile.
const _: () = {
    let mut index = 0;
    while index < KNOWN_NEED_NAMES.len() {
        assert!(
            t3dd_base::same_text(
                KNOWN_NEED_PATHS[index].name().as_bytes(),
                KNOWN_NEED_NAMES[index].as_bytes()
            ),
            "a name the boundary of Metal knows differs from the name of its path"
        );
        index += 1;
    }
};

// The most bytes of a block of push data the boundary takes is the upper bound of the setting
// `gpu.push_data_bytes`, never a second value (amendment 65 line 4 (d)).
const _: () = assert!(PUSH_DATA_MOST_BYTES as u64 == t3dd_gpu::PUSH_DATA_HIGHEST);

// The accesses one declaration of a pass carries at most, for which the boundary reserves its
// lists once, are the most the tape of a pass holds (amendment 65 line 18).
const _: () = assert!(DECLARED_ACCESSES_MOST as u64 == t3dd_gpu::DECLARED_ACCESSES_MOST as u64);

// The cases of samplers the boundary binds as zeros are the fewest the table of the samplers holds,
// the lower bound of `gpu.table.sampler_slots` (amendment 65 line 4 (e)).
const _: () = assert!(SAMPLER_CASES_LEAST == t3dd_gpu::SAMPLER_SLOTS_LOWEST);
