//! The tests of the native pipelines (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/009-gpu-lectures-gpu-vers-processeur-ex.md` §3.14, §12 and `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`), on the
//! reference backend: the creation in the background, its states and its counters, the refusal of
//! a recording of a pipeline not ready, what the layer keeps with a pipeline, the key folded, the
//! ends that wake their watcher, the cache of the driver; and, through the module and its
//! scheduler, the creation as an indivisible work.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;
use t3dd_base::test_support::allocations_of;

use t3dd_collections::{ContentHash, NameId, intern};
use t3dd_frame::conductor::WakeHandle;
use t3dd_gpu_words::{
    BlendFactor, BlendOp, BlendState, BlendTerm, PathId, PrimitiveKind, WRITE_ALL,
};

use super::*;
use crate::backend::{BackendOptions, DeviceOptions, GpuBackend};
use crate::model::error::GpuError;
use crate::model::handles::AdapterId;
use crate::model::identity::{AdapterKind, ApiFamily, FloorVerdict, GpuAdapterInfo};
use crate::pipeline::cache::CacheRefusal;
use crate::pipeline::cache::file::cache_file;
use crate::pipeline::cache::file::tests::fresh_folder;
use crate::pipeline::desc::{
    CompareOp, CullMode, DepthState, FieldSource, ReadField, ShaderStages, StencilFace,
    StencilState, TARGET_SHAPE_COLORS, TargetBlend,
};
use crate::pipeline::key::{DynamicStates, key_of};
use crate::reference::seal::tests::{Sealed, seal};
use crate::reference::{ALL_LINKS, ReferenceBackend, simulated_profile};
use crate::settings::pipeline::GpuPipelineSettings;
use crate::system::GpuSystem;
use crate::tape::recorder::{PassHeader, PassRegion};
use t3dd_module::BackgroundStep;

/// The bytes of the artifacts of the tests: the reference never runs them, it hashes them.
const KERNEL: &[u8] = b"the bytes of a kernel";
const VERTEX: &[u8] = b"the bytes of a stage of vertices";
const FRAGMENT: &[u8] = b"the bytes of a stage of fragments";

/// A name of the tests, interned.
fn name(text: &str) -> NameId {
    intern(text).unwrap_or_else(|error| panic!("a name: {error}"))
}

/// The package of the three artifacts of the tests, needing nothing.
fn package() -> Sealed {
    seal(&[(KERNEL, &[]), (VERTEX, &[]), (FRAGMENT, &[])])
}

/// The adapter of the tests, of `column`, carrying every link.
fn adapter_on(column: ApiFamily) -> GpuAdapterInfo {
    crate::test_support::adapter_of(
        1,
        AdapterKind::Discrete,
        FloorVerdict::Meets,
        simulated_profile(column, ALL_LINKS),
    )
}

/// A device of the reference opened on `adapter` with `options`, its creations run by the test.
fn device_with(adapter: GpuAdapterInfo, options: &DeviceOptions) -> GpuDevice {
    let backend: Box<dyn GpuBackend> = Box::new(ReferenceBackend::new(vec![adapter]));
    let mut system = GpuSystem::new(backend, None)
        .unwrap_or_else(|error| panic!("the backend lists its adapter: {error}"));
    let device = system
        .open(AdapterId(1), options)
        .unwrap_or_else(|error| panic!("the device opens: {error}"));
    device.create_by_hand();
    device
}

/// A device of the reference of Vulkan's column, its creations run by the test.
fn device() -> GpuDevice {
    device_with(adapter_on(ApiFamily::Vulkan), &DeviceOptions::default())
}

/// A device of the reference of Vulkan's column whose watchers hold the fewest ends
/// (`gpu.pipeline.ends_per_watcher` at its lowest), its creations run by the test.
fn device_with_lowest_ends() -> GpuDevice {
    let options = DeviceOptions {
        pipelines: PipelineOptions {
            pipeline: GpuPipelineSettings {
                ends_per_watcher: crate::settings::pipeline::ENDS_PER_WATCHER_LOWEST,
                ..GpuPipelineSettings::default()
            },
            ..PipelineOptions::default()
        },
        ..DeviceOptions::default()
    };
    device_with(adapter_on(ApiFamily::Vulkan), &options)
}

/// Runs every creation waiting, as the works would.
fn run_all(device: &GpuDevice) {
    while device.creation_step() == CreationStep::Ran {}
}

/// The fixed state of the tests: triangles, nothing tested, no blending.
fn fixed() -> FixedState {
    FixedState {
        raster: crate::pipeline::desc::RasterState::default(),
        depth: None,
        stencil: None,
        blend: [TargetBlend {
            blend: None,
            write_mask: WRITE_ALL,
        }; TARGET_SHAPE_COLORS],
        topology: PrimitiveKind::Triangles,
        samples: 1,
        alpha_to_coverage: false,
    }
}

/// A computation on the kernel of `sealed`.
fn kernel_desc(sealed: &Sealed) -> PipelineDesc<'_> {
    PipelineDesc {
        name: name("tests.kernel"),
        kind: PipelineKind::Compute {
            kernel: StageEntry {
                artifact: sealed.artifact(KERNEL, 0),
                entry: name("main"),
            },
            group: [8, 8, 1],
        },
        constants: &[],
        fixed: fixed(),
        targets: TargetShape::Flexible,
        push_bytes: 16,
        reads: PipelineReads::default(),
        pieces: PieceUse::Whole,
        fallbacks: PipelineFallbacks::default(),
        account: t3dd_alloc::declare_account("test.gpu.pipelines")
            .unwrap_or_else(|_| panic!("an account")),
    }
}

/// A drawing on the vertices and fragments of `sealed`, writing `colors` targets of color.
fn render_desc(sealed: &Sealed, colors: usize) -> PipelineDesc<'_> {
    let mut formats = [None; TARGET_SHAPE_COLORS];
    for format in formats.iter_mut().take(colors) {
        *format = Some(crate::memory::kinds::TextureFormat::Rgba8Unorm);
    }
    PipelineDesc {
        name: name("tests.render"),
        kind: PipelineKind::Render {
            vertex: StageEntry {
                artifact: sealed.artifact(VERTEX, 1),
                entry: name("vertices"),
            },
            fragment: Some(StageEntry {
                artifact: sealed.artifact(FRAGMENT, 2),
                entry: name("fragments"),
            }),
        },
        targets: TargetShape::Fixed {
            colors: formats,
            depth: None,
        },
        ..kernel_desc(sealed)
    }
}

/// A pipeline of render of the tests made at once on `device`, ready, writing one target of
/// colour: the reference runs no shader, a draw only needs one posed.
pub(crate) fn render_pipeline(device: &GpuDevice) -> PipelineId {
    let sealed = package();
    let id = device.create_pipeline_now(&render_desc(&sealed, 1));
    assert_eq!(device.pipeline_state(id), PipelineState::Ready);
    id
}

/// A pipeline of compute of the tests made at once on `device`, ready: the reference runs no
/// shader, a pass of compute only needs one posed.
pub(crate) fn compute_pipeline(device: &GpuDevice) -> PipelineId {
    let sealed = package();
    let id = device.create_pipeline_now(&kernel_desc(&sealed));
    assert_eq!(device.pipeline_state(id), PipelineState::Ready);
    id
}

/// A pipeline of the tests asked on `device` and made at once, whose creation fails: its kernel is
/// not the artifact its package seals at its index.
pub(crate) fn failed_pipeline(device: &GpuDevice) -> PipelineId {
    let sealed = package();
    let mut forged = kernel_desc(&sealed);
    if let PipelineKind::Compute { kernel, .. } = &mut forged.kind {
        kernel.artifact.bytes = VERTEX;
    }
    let id = device.create_pipeline_now(&forged);
    assert!(matches!(
        device.pipeline_state(id),
        PipelineState::Failed { .. }
    ));
    id
}

/// Whether recording `id` in a pass of `device` is taken.
fn recorded(device: &GpuDevice, id: PipelineId) -> Result<(), GpuError> {
    let mut pass = device
        .begin_compute(&PassHeader::main(1, PassRegion::without()))
        .unwrap_or_else(|error| panic!("a pass: {error}"));
    pass.set_pipeline(id)
}

/// `no_pipeline_created_after_load` (C-3, the blocking test): every pipeline asked before
/// `mark_loading_done` counts nothing after the loading, and a pipeline asked after it counts
/// once, said by its entry and by the counter the event reads.
#[test]
fn no_pipeline_created_after_load() {
    let sealed = package();
    let device = device();
    let ids: Vec<_> = (0..3)
        .map(|_| device.create_pipeline(&kernel_desc(&sealed)))
        .collect();
    run_all(&device);
    device.mark_loading_done();
    let counts = device.pipeline_counts();
    assert_eq!((counts.asked, counts.ready, counts.after_load), (3, 3, 0));
    assert!(
        ids.iter()
            .all(|id| device.pipeline_state(*id) == PipelineState::Ready)
    );
    let late = device.create_pipeline(&kernel_desc(&sealed));
    assert_eq!(device.pipeline_counts().after_load, 1);
    let after_load = device
        .pipelines
        .shared
        .table
        .read_entry(late, |entry| entry.after_load);
    assert_eq!(after_load, Some(true));
    // A second end of the loading changes nothing.
    device.mark_loading_done();
    assert_eq!(device.pipeline_counts().after_load, 1);
}

/// `pipeline_not_ready_is_refused`: a pipeline pending is refused at the recording, never
/// waited for; once ready it is taken, and a failed one is refused for good.
#[test]
fn pipeline_not_ready_is_refused() {
    let sealed = package();
    let device = device();
    let id = device.create_pipeline(&kernel_desc(&sealed));
    assert_eq!(device.pipeline_state(id), PipelineState::Pending);
    assert_eq!(
        recorded(&device, id),
        Err(GpuError::PipelineNotReady { pending: true })
    );
    assert_eq!(
        device.handles().resolve(handle_word(id)),
        crate::Resolved::Stale
    );
    run_all(&device);
    assert_eq!(recorded(&device, id), Ok(()));
    assert!(matches!(
        device.handles().resolve(handle_word(id)),
        crate::Resolved::Live(_)
    ));
    let mut forged = kernel_desc(&sealed);
    if let PipelineKind::Compute { kernel, .. } = &mut forged.kind {
        kernel.artifact.bytes = VERTEX;
    }
    let failed = device.create_pipeline(&forged);
    run_all(&device);
    assert_eq!(
        recorded(&device, failed),
        Err(GpuError::PipelineNotReady { pending: false })
    );
}

/// The path of an image allocates nothing for a pipeline (D4, C-2): the recording of a pipeline
/// ready, the refusal of one pending, the resolution of its handle by an encoder, its state read,
/// and the ends taken into a vector that holds them.
#[test]
fn pipeline_on_the_image_path_allocates_nothing() {
    let sealed = package();
    let device = device();
    let ready = device.create_pipeline(&kernel_desc(&sealed));
    run_all(&device);
    let pending = device.create_pipeline(&kernel_desc(&sealed));
    let ends = device.watch_pipeline_ends(WakeHandle::of_current_thread());
    let mut ended = Vec::with_capacity(4);
    let mut pass = device
        .begin_compute(&PassHeader::main(1, PassRegion::without()))
        .unwrap_or_else(|error| panic!("a pass: {error}"));
    // The first command settles the chunk of the tape.
    assert_eq!(pass.set_pipeline(ready), Ok(()));
    let handles = device.handles();
    let described = render_desc(&sealed, 1);
    let counted = allocations_of!(|| {
        // The key a description is deduplicated by: hashed in pieces, nothing allocated.
        let _key = device.pipeline_key(&described);
        assert_eq!(pass.set_pipeline(ready), Ok(()));
        assert!(pass.set_pipeline(pending).is_err());
        assert!(matches!(
            handles.resolve(handle_word(ready)),
            crate::Resolved::Live(_)
        ));
        assert_eq!(device.pipeline_state(ready), PipelineState::Ready);
        ends.take(&mut ended);
    });
    assert_eq!(counted, 0, "nothing of a pipeline allocates in an image");
}

/// The word of a tape that names `id`.
fn handle_word(id: PipelineId) -> crate::HandleWord {
    crate::HandleWord::of(crate::HandleKind::Pipeline, id.raw())
}

/// `old_pipeline_stays_until_new_is_ready` (D10, T-EDI-11): while the new pipeline of a recipe
/// is made, the old one stays recorded and resolved; the new one is taken only once ready.
#[test]
fn old_pipeline_stays_until_new_is_ready() {
    let sealed = package();
    let device = device();
    let old = device.create_pipeline(&kernel_desc(&sealed));
    run_all(&device);
    let new = device.create_pipeline(&render_desc(&sealed, 1));
    assert_eq!(recorded(&device, old), Ok(()));
    assert!(recorded(&device, new).is_err());
    run_all(&device);
    assert_eq!(recorded(&device, old), Ok(()));
    assert_eq!(recorded(&device, new), Ok(()));
}

/// `unsealed_artifact_is_refused`: bytes that are not those their table names never reach the
/// realization: the pipeline fails, `gpu.artifact_unsealed`, naming the artifact.
#[test]
fn unsealed_artifact_is_refused() {
    let sealed = package();
    let device = device();
    let mut forged = render_desc(&sealed, 1);
    if let PipelineKind::Render { fragment, .. } = &mut forged.kind
        && let Some(fragment) = fragment
    {
        fragment.artifact.bytes = b"bytes changed after their seal";
    }
    let id = device.create_pipeline(&forged);
    run_all(&device);
    assert_eq!(
        device.pipeline_state(id),
        PipelineState::Failed {
            error: GpuError::ArtifactUnsealed { artifact: Some(2) }
        }
    );
    // An index past the table is refused alike.
    let mut past = kernel_desc(&sealed);
    if let PipelineKind::Compute { kernel, .. } = &mut past.kind {
        kernel.artifact.index = 9;
    }
    let id = device.create_pipeline(&past);
    run_all(&device);
    assert_eq!(
        device.pipeline_state(id),
        PipelineState::Failed {
            error: GpuError::ArtifactUnsealed { artifact: Some(9) }
        }
    );
}

/// What the layer keeps with a pipeline, its reads among them.
fn reads() -> PipelineReads {
    PipelineReads {
        fields: Arc::new([ReadField {
            source: FieldSource::PushData,
            field: 2,
            read: true,
            stages: ShaderStages::VERTEX.with(ShaderStages::FRAGMENT),
        }]),
        layouts: Arc::new([ContentHash::of(b"a layout")]),
    }
}

/// `pipeline_reads_targets_and_fallbacks_are_kept` (G-S2): the reads, the shape of the targets and
/// the fallbacks given at the creation are read back, ready or not; a handle no slot holds is
/// refused.
#[test]
fn pipeline_reads_targets_and_fallbacks_are_kept() {
    let sealed = package();
    let device = device();
    let branching = device.create_pipeline(&kernel_desc(&sealed));
    let neutral = device.create_pipeline(&kernel_desc(&sealed));
    let desc = PipelineDesc {
        reads: reads(),
        fallbacks: PipelineFallbacks {
            branching: Some(branching),
            neutral: Some(neutral),
        },
        ..render_desc(&sealed, 2)
    };
    let id = device.create_pipeline(&desc);
    assert_eq!(device.pipeline_reads(id), Ok(reads()));
    assert_eq!(device.pipeline_targets(id), Ok(desc.targets));
    assert_eq!(device.pipeline_fallbacks(id), Ok(desc.fallbacks));
    run_all(&device);
    assert_eq!(device.pipeline_reads(id), Ok(reads()));
    let stale = PipelineId::from_raw(t3dd_base::RawHandle::new(
        id.raw().index(),
        core::num::NonZeroU32::MAX,
    ));
    assert_eq!(
        device.pipeline_reads(stale),
        Err(GpuError::StaleHandle { object: "pipeline" })
    );
}

/// `fallback_must_be_a_live_pipeline` (G-S2): a fallback that names no pipeline of the device, or
/// one that failed, makes the creation fail at once, before any native call.
#[test]
fn fallback_must_be_a_live_pipeline() {
    let sealed = package();
    let device = device();
    let other = device_with(adapter_on(ApiFamily::Vulkan), &DeviceOptions::default());
    let elsewhere = other.create_pipeline(&kernel_desc(&sealed));
    let _ = other.create_pipeline(&kernel_desc(&sealed));
    let desc = PipelineDesc {
        fallbacks: PipelineFallbacks {
            branching: None,
            neutral: Some(PipelineId::from_raw(t3dd_base::RawHandle::new(
                elsewhere.raw().index() + 1,
                elsewhere.raw().generation(),
            ))),
        },
        ..kernel_desc(&sealed)
    };
    let id = device.create_pipeline(&desc);
    assert_eq!(
        device.pipeline_state(id),
        PipelineState::Failed {
            error: GpuError::StaleHandle {
                object: "fallback pipeline"
            }
        }
    );
    // A live pipeline of the device is taken, pending or ready.
    let live = device.create_pipeline(&kernel_desc(&sealed));
    let taken = device.create_pipeline(&PipelineDesc {
        fallbacks: PipelineFallbacks {
            branching: Some(live),
            neutral: None,
        },
        ..kernel_desc(&sealed)
    });
    run_all(&device);
    assert_eq!(device.pipeline_state(taken), PipelineState::Ready);
}

/// `pipeline_key_folds_dynamic_states` (G-S3 (c)): two descriptions that differ only by a state
/// the device sets at each draw give one key; by a state it does not, two; the name, the reads and
/// the fallbacks never change the key.
#[test]
fn pipeline_key_folds_dynamic_states() {
    let sealed = package();
    let culled = |cull| PipelineDesc {
        fixed: FixedState {
            raster: crate::pipeline::desc::RasterState {
                cull,
                ..Default::default()
            },
            ..fixed()
        },
        ..render_desc(&sealed, 1)
    };
    let (front, back) = (culled(CullMode::Front), culled(CullMode::Back));
    assert_ne!(
        key_of(&front, DynamicStates::NONE),
        key_of(&back, DynamicStates::NONE)
    );
    assert_eq!(
        key_of(&front, DynamicStates::CULL),
        key_of(&back, DynamicStates::CULL)
    );
    // The device says what it folds.
    let mut adapter = adapter_on(ApiFamily::Vulkan);
    adapter.profile.limits.dynamic_states = DynamicStates::CULL.with(DynamicStates::DEPTH);
    let device = device_with(adapter, &DeviceOptions::default());
    assert_eq!(device.pipeline_key(&front), device.pipeline_key(&back));
    let depth = |compare| PipelineDesc {
        fixed: FixedState {
            depth: Some(DepthState {
                compare,
                write: true,
            }),
            ..fixed()
        },
        ..render_desc(&sealed, 1)
    };
    assert_eq!(
        device.pipeline_key(&depth(CompareOp::Less)),
        device.pipeline_key(&depth(CompareOp::Greater))
    );
    let blended = PipelineDesc {
        fixed: FixedState {
            blend: [TargetBlend {
                blend: Some(BlendState {
                    color: BlendTerm {
                        source: BlendFactor::SourceAlpha,
                        destination: BlendFactor::OneMinusSourceAlpha,
                        op: BlendOp::Add,
                    },
                    alpha: BlendTerm {
                        source: BlendFactor::One,
                        destination: BlendFactor::Zero,
                        op: BlendOp::Add,
                    },
                }),
                write_mask: WRITE_ALL,
            }; TARGET_SHAPE_COLORS],
            ..fixed()
        },
        ..render_desc(&sealed, 1)
    };
    assert_ne!(
        device.pipeline_key(&blended),
        device.pipeline_key(&render_desc(&sealed, 1))
    );
    let renamed = PipelineDesc {
        name: name("tests.another_name"),
        reads: reads(),
        ..render_desc(&sealed, 1)
    };
    assert_eq!(
        device.pipeline_key(&renamed),
        device.pipeline_key(&render_desc(&sealed, 1))
    );
    // A computation keeps no fixed state in its key.
    assert_eq!(
        device.pipeline_key(&PipelineDesc {
            fixed: front.fixed,
            ..kernel_desc(&sealed)
        }),
        device.pipeline_key(&kernel_desc(&sealed))
    );
}

/// The targets a device carries beyond its count are refused before any native call
/// (`gpu.targets_beyond_limit`).
#[test]
fn targets_beyond_the_device_are_refused() {
    let sealed = package();
    let mut adapter = adapter_on(ApiFamily::Vulkan);
    adapter.profile.limits.color_targets = 4;
    let device = device_with(adapter, &DeviceOptions::default());
    let id = device.create_pipeline(&render_desc(&sealed, 5));
    assert_eq!(
        device.pipeline_state(id),
        PipelineState::Failed {
            error: GpuError::TargetsBeyondLimit {
                asked: 5,
                carried: 4
            }
        }
    );
    let id = device.create_pipeline(&render_desc(&sealed, 4));
    run_all(&device);
    assert_eq!(device.pipeline_state(id), PipelineState::Ready);
}

/// `stencil_refused_under_metal_until_its_lot` (G-S3 (d)): on a device of Metal's column, a
/// stencil or several samples are refused before any native call
/// (`gpu.stencil_or_samples_unsupported`), the realization of Metal making neither until
/// `metal-gabarit-echantillons`; the same description is made on another column.
#[test]
fn stencil_refused_under_metal_until_its_lot() {
    let sealed = package();
    let stencil = PipelineDesc {
        fixed: FixedState {
            stencil: Some(StencilState {
                front: StencilFace::default(),
                back: StencilFace::default(),
                read_mask: u8::MAX,
                write_mask: u8::MAX,
            }),
            ..fixed()
        },
        ..render_desc(&sealed, 1)
    };
    let samples = PipelineDesc {
        fixed: FixedState {
            samples: 4,
            ..fixed()
        },
        ..render_desc(&sealed, 1)
    };
    let metal = device_with(adapter_on(ApiFamily::Metal), &DeviceOptions::default());
    for desc in [&stencil, &samples] {
        let id = metal.create_pipeline(desc);
        assert_eq!(
            metal.pipeline_state(id),
            PipelineState::Failed {
                error: GpuError::StencilOrSamplesUnsupported
            }
        );
    }
    let vulkan = device();
    let ids = [&stencil, &samples].map(|desc| vulkan.create_pipeline(desc));
    run_all(&vulkan);
    assert!(
        ids.iter()
            .all(|id| vulkan.pipeline_state(*id) == PipelineState::Ready)
    );
}

/// `pipeline_end_wakes_its_watcher`: the end of a creation, ready or failed, reaches each watcher,
/// which is woken and takes it at its service point.
#[test]
fn pipeline_end_wakes_its_watcher() {
    let sealed = package();
    let device = device();
    let ends = device.watch_pipeline_ends(WakeHandle::of_current_thread());
    let made = device.create_pipeline(&kernel_desc(&sealed));
    let refused = device.create_pipeline(&PipelineDesc {
        fallbacks: PipelineFallbacks {
            branching: Some(PipelineTable::full_table_id()),
            neutral: None,
        },
        ..kernel_desc(&sealed)
    });
    run_all(&device);
    let mut ended = Vec::new();
    assert!(!ends.take(&mut ended));
    // The refusal before any native call ended first, at its request.
    assert_eq!(ended, [refused, made]);
    // A park of this thread returns at once: the wakes left their token.
    std::thread::park_timeout(std::time::Duration::from_secs(5));
    ended.clear();
    assert!(!ends.take(&mut ended) && ended.is_empty());
}

/// `full_end_queue_asks_a_full_reread`: past the ends a watcher holds, the end is not lost: the
/// watcher is told to read every state again.
#[test]
fn full_end_queue_asks_a_full_reread() {
    let sealed = package();
    let device = device_with_lowest_ends();
    let ends = device.watch_pipeline_ends(WakeHandle::of_current_thread());
    let asked = crate::settings::pipeline::ENDS_PER_WATCHER_LOWEST + 1;
    let ids: Vec<_> = (0..asked)
        .map(|_| device.create_pipeline(&kernel_desc(&sealed)))
        .collect();
    run_all(&device);
    let mut ended = Vec::new();
    assert!(ends.take(&mut ended), "a full queue asks a full reread");
    assert_eq!(ended, ids[..ended.len()]);
    assert!(
        ids.iter()
            .all(|id| device.pipeline_state(*id) == PipelineState::Ready)
    );
}

/// A full table gives the handle of the slot of its refusals, whose state says why.
#[test]
fn a_full_table_says_so_through_the_handle() {
    let sealed = package();
    let options = DeviceOptions {
        objects: crate::settings::memory::ObjectOptions {
            objects: crate::GpuHandleSettings {
                max_pipelines: crate::GpuHandleSettings::MAX_PIPELINES_RANGE
                    .start()
                    .to_owned(),
                ..Default::default()
            },
            ..Default::default()
        },
        ..DeviceOptions::default()
    };
    let device = device_with(adapter_on(ApiFamily::Vulkan), &options);
    let slots = *crate::GpuHandleSettings::MAX_PIPELINES_RANGE.start();
    // `gpu.objects.max_pipelines` pipelines held: the slot of the refusals is one more.
    let ids: Vec<_> = (0..slots)
        .map(|_| device.create_pipeline(&kernel_desc(&sealed)))
        .collect();
    assert!(
        ids.iter()
            .all(|id| device.pipeline_state(*id) == PipelineState::Pending)
    );
    let full = device.create_pipeline(&kernel_desc(&sealed));
    assert!(matches!(
        device.pipeline_state(full),
        PipelineState::Failed {
            error: GpuError::TableFull { capacity, .. }
        } if capacity == slots
    ));
    // The ask refused counts, as an ask and as a failure.
    let counts = device.pipeline_counts();
    assert_eq!((counts.asked, counts.failed), (u64::from(slots) + 1, 1));
}

/// Constat G1 of the review: an end that finds the queue of a watcher full between two steps of its
/// `take` is never lost: it is said by `reread` or the watcher is woken again.
#[test]
fn an_end_between_two_steps_of_take_is_never_lost() {
    let sealed = package();
    let device = Arc::new(device_with_lowest_ends());
    let ends = device.watch_pipeline_ends(WakeHandle::of_current_thread());
    let full = crate::settings::pipeline::ENDS_PER_WATCHER_LOWEST;
    for _ in 0..full {
        device.create_pipeline(&kernel_desc(&sealed));
    }
    run_all(&device);
    // One more ends between the two steps of the next take, the queue full.
    let late = device.create_pipeline(&kernel_desc(&sealed));
    let ending = Arc::clone(&device);
    crate::pipeline::state::BETWEEN_STEPS_OF_TAKE.with(|step| {
        step.set(Some(Box::new(move || {
            run_all(&ending);
        })));
    });
    let mut ended = Vec::new();
    let reread = ends.take(&mut ended);
    assert_eq!(device.pipeline_state(late), PipelineState::Ready);
    assert!(
        reread || ends.woken(),
        "the end is said now, or the watcher is woken for the next take"
    );
}

/// Constat G1 of the conformity: a post refused because the works of the module are all held
/// (`module.background_busy`), no work of creation running, leaves the creations pending; the end
/// of a work, at node S3, posts the works again and they are made.
#[test]
fn a_busy_refusal_keeps_the_creations_for_the_next_end_of_a_work() {
    let sealed = package();
    let device = device();
    device.refuse_posts_as_busy();
    let ids: Vec<_> = (0..3)
        .map(|_| device.create_pipeline(&kernel_desc(&sealed)))
        .collect();
    let shared = &device.pipelines.shared;
    assert_eq!(
        shared.running.load(Ordering::SeqCst),
        0,
        "the place refused given back"
    );
    assert!(
        ids.iter()
            .all(|id| device.pipeline_state(*id) == PipelineState::Pending)
    );
    // The works free again: the end of a work at node S3 posts them.
    device.create_by_hand();
    device.resume_pipeline_creation();
    run_all(&device);
    assert!(
        ids.iter()
            .all(|id| device.pipeline_state(*id) == PipelineState::Ready)
    );
}

/// Constat A of the review of the conformity: a post refused by any other code than
/// `module.background_busy`, no work running, refuses the creations waiting, naming the code.
#[test]
fn another_refusal_of_a_post_refuses_the_creations() {
    let sealed = package();
    let device = device();
    device.refuse_posts_with(t3dd_tasks::codes::JOB_TABLE_FULL);
    let id = device.create_pipeline(&kernel_desc(&sealed));
    assert!(matches!(
        device.pipeline_state(id),
        PipelineState::Failed {
            error: GpuError::PathBlocked { reason, .. }
        } if reason == t3dd_tasks::codes::JOB_TABLE_FULL.as_str()
    ));
}

/// Constat D: a panic in the call of a creation leaves no dead entry of its bytes.
#[test]
fn a_panic_in_a_creation_forgets_its_bytes() {
    let sealed = package();
    let device = device();
    device.create_pipeline(&kernel_desc(&sealed));
    let shared = &device.pipelines.shared;
    assert_eq!(shared.artifact_bytes.kept(), 1);
    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        // As `run_one`: the guard, then the creation taken, then a panic in its call.
        let _forget = ForgetOnUnwind(&shared.artifact_bytes);
        let _creation = shared.queue.pop();
        panic!("a call of the driver that panics");
    }));
    assert!(unwound.is_err());
    assert_eq!(shared.artifact_bytes.kept(), 0);
}

/// An unarmed device says why its creations are refused: opened outside the module.
#[test]
fn an_unarmed_device_says_why() {
    let sealed = package();
    let device = device();
    device.unarm();
    let id = device.create_pipeline(&kernel_desc(&sealed));
    assert!(matches!(
        device.pipeline_state(id),
        PipelineState::Failed {
            error: GpuError::PathBlocked { reason, .. }
        } if reason.contains("outside the module")
    ));
}

/// The bytes of the kernel of a compute `creation`.
fn kernel_bytes(creation: Option<Box<Creation>>) -> Option<Arc<[u8]>> {
    match creation.map(|creation| creation.kind) {
        Some(OwnedKind::Compute { kernel, .. }) => Some(kernel.bytes),
        _ => None,
    }
}

/// Constat M1 of the conformity: two creations of one artifact share one copy of its bytes.
#[test]
fn creations_of_one_artifact_share_its_bytes() {
    let sealed = package();
    let device = device();
    device.create_pipeline(&kernel_desc(&sealed));
    device.create_pipeline(&kernel_desc(&sealed));
    let shared = &device.pipelines.shared;
    let (first, second) = (
        kernel_bytes(shared.queue.pop()),
        kernel_bytes(shared.queue.pop()),
    );
    assert!(matches!((&first, &second), (Some(a), Some(b)) if Arc::ptr_eq(a, b)));
    // Bytes given under the artifact but not equal are a copy apart, which the realization
    // compares with the table.
    let mut forged = kernel_desc(&sealed);
    if let PipelineKind::Compute { kernel, .. } = &mut forged.kind {
        kernel.artifact.bytes = VERTEX;
    }
    device.create_pipeline(&forged);
    let third = kernel_bytes(shared.queue.pop());
    assert!(matches!((&first, &third), (Some(a), Some(c)) if !Arc::ptr_eq(a, c)));
    // The forged copy never took the place of the shared one: the artifact asked again shares it.
    device.create_pipeline(&kernel_desc(&sealed));
    let fourth = kernel_bytes(shared.queue.pop());
    assert!(matches!((&first, &fourth), (Some(a), Some(d)) if Arc::ptr_eq(a, d)));
    drop((first, second, third, fourth));
    // Once no creation holds them, the bytes and their entry go.
    device.create_pipeline(&kernel_desc(&sealed));
    assert_eq!(shared.artifact_bytes.kept(), 1);
    run_all(&device);
    assert_eq!(shared.artifact_bytes.kept(), 0);
}

/// Constat M5 of the conformity: a pipeline made says the bytes its native object holds, where the
/// API says it (the reference: the bytes of its artifacts).
#[test]
fn a_pipeline_made_says_its_bytes() {
    let sealed = package();
    let device = device();
    let id = device.create_pipeline(&render_desc(&sealed, 1));
    run_all(&device);
    let bytes = device
        .pipelines
        .shared
        .table
        .read_entry(id, |entry| entry.bytes);
    let artifacts = u64::try_from(VERTEX.len() + FRAGMENT.len()).unwrap_or(0);
    assert_eq!(bytes, Some(Some(artifacts)));
}

/// The bytes the account `name` holds now.
fn account_bytes(name: &'static str) -> u64 {
    t3dd_alloc::declare_account(name)
        .unwrap_or_else(|_| panic!("an account"))
        .stats()
        .reserved_bytes
}

/// `released_pipeline_waits_for_its_last_submission`: a pipeline given back is stale at once for
/// every caller, its native object kept by the realization until the card passed the last
/// submission that may have bound it, given back at the next service point after it, and its memory
/// leaves its account then; its slot is taken again only after. Fault seen failing: the native
/// object given back at once, or its account never lowered.
#[test]
fn released_pipeline_waits_for_its_last_submission() {
    const ACCOUNT: &str = "test.gpu.pipelines.released";
    let sealed = package();
    let device = device();
    let desc = PipelineDesc {
        account: t3dd_alloc::declare_account(ACCOUNT).unwrap_or_else(|_| panic!("an account")),
        ..kernel_desc(&sealed)
    };
    let id = device.create_pipeline(&desc);
    run_all(&device);
    let bytes = u64::try_from(KERNEL.len()).unwrap_or(0);
    assert_eq!(account_bytes(ACCOUNT), bytes);
    let native = device
        .pipelines
        .shared
        .table
        .live(id.raw())
        .unwrap_or_else(|| panic!("a native object"));
    // A batch that may bind it is in flight on the main queue.
    let main = device.queues().native(crate::QueueRole::Main);
    let realization = crate::retire::tests::reference(&device);
    let value = realization.simulate_submission(main);
    assert_eq!(device.release_pipeline(id), Ok(()));
    let stale = GpuError::StaleHandle { object: "pipeline" };
    assert_eq!(
        device.pipeline_state(id),
        PipelineState::Failed { error: stale }
    );
    assert_eq!(recorded(&device, id), Err(stale));
    assert_eq!(device.release_pipeline(id), Err(stale));
    assert_eq!(device.pipeline_counts().released, 1);
    // The card has not passed it: the native object and its memory stay, its slot is not free.
    device.serve_objects();
    assert_eq!(device.backend_ref().pipeline_bytes(native), Some(bytes));
    assert_eq!(account_bytes(ACCOUNT), bytes);
    let other = device.create_pipeline(&kernel_desc(&sealed));
    assert_ne!(other.raw().index(), id.raw().index());
    // Passed: given back at the next service point.
    realization.simulate_progress(main, value);
    let report = device.serve_objects();
    assert_eq!(report.released, 1);
    assert_eq!(device.backend_ref().pipeline_bytes(native), None);
    assert_eq!(account_bytes(ACCOUNT), 0);
    // Its slot is taken again, under its next generation: the handle of before stays stale.
    let again = device.create_pipeline(&desc);
    assert_eq!(again.raw().index(), id.raw().index());
    assert_ne!(again, id);
    run_all(&device);
    assert_eq!(device.pipeline_state(again), PipelineState::Ready);
    assert_eq!(
        device.pipeline_state(id),
        PipelineState::Failed { error: stale }
    );
}

/// `pipeline_used_as_fallback_is_not_released`: a pipeline a held pipeline falls back on, and one
/// whose creation runs, are refused (`gpu.pipeline_in_use`), nothing changed; once the pipeline
/// that falls back on it is given back, it is. A pipeline whose creation failed holds no native
/// object: freed at once. Fault seen failing: a fallback given back under a pipeline that still
/// draws with it.
#[test]
fn pipeline_used_as_fallback_is_not_released() {
    let sealed = package();
    let device = device();
    let fallback = device.create_pipeline(&kernel_desc(&sealed));
    let pending = |device: &GpuDevice| device.release_pipeline(fallback);
    assert_eq!(
        pending(&device),
        Err(GpuError::PipelineInUse { pending: true })
    );
    run_all(&device);
    let falls_back = device.create_pipeline(&PipelineDesc {
        fallbacks: PipelineFallbacks {
            branching: None,
            neutral: Some(fallback),
        },
        ..kernel_desc(&sealed)
    });
    run_all(&device);
    assert_eq!(
        device.release_pipeline(fallback),
        Err(GpuError::PipelineInUse { pending: false })
    );
    assert_eq!(device.pipeline_state(fallback), PipelineState::Ready);
    assert_eq!(device.pipeline_counts().released, 0);
    assert_eq!(device.release_pipeline(falls_back), Ok(()));
    assert_eq!(device.release_pipeline(fallback), Ok(()));
    // A failed creation (its fallback given back): no native object, its slot free at once, taken
    // again.
    let failed = device.create_pipeline(&PipelineDesc {
        fallbacks: PipelineFallbacks {
            branching: None,
            neutral: Some(fallback),
        },
        ..kernel_desc(&sealed)
    });
    assert!(matches!(
        device.pipeline_state(failed),
        PipelineState::Failed { .. }
    ));
    assert_eq!(device.release_pipeline(failed), Ok(()));
    assert_eq!(device.pipeline_counts().released, 3);
    let again = device.create_pipeline(&kernel_desc(&sealed));
    assert_eq!(again.raw().index(), failed.raw().index());
    // The slot of the refusals of a full table names no pipeline.
    assert_eq!(
        device.release_pipeline(PipelineTable::full_table_id()),
        Err(GpuError::StaleHandle { object: "pipeline" })
    );
}

/// Pipelines given back wake the watchers of the ends once, at the next service point of the
/// objects, no end told, saying it (`take_given_back`): their fallbacks lost a user or their slots
/// are free, and a module retries at once what waited for that, never by a period. Fault seen
/// failing: a fallback forgotten by a module never given back until an unrelated point of
/// service; then one pass over the watchers per pipeline given back.
#[test]
fn pipelines_given_back_wake_the_watchers_once() {
    let sealed = package();
    let device = device();
    let ends = device.watch_pipeline_ends(WakeHandle::of_current_thread());
    let fallback = device.create_pipeline(&kernel_desc(&sealed));
    let falls_back = device.create_pipeline(&PipelineDesc {
        fallbacks: PipelineFallbacks {
            branching: None,
            neutral: Some(fallback),
        },
        ..kernel_desc(&sealed)
    });
    run_all(&device);
    let mut ended = Vec::new();
    let _ = ends.take(&mut ended);
    assert!(!ends.woken());
    assert_eq!(device.release_pipeline(falls_back), Ok(()));
    assert_eq!(device.release_pipeline(fallback), Ok(()));
    // Asked of the service point, said there once for both.
    assert!(!ends.woken());
    assert!(!ends.take_given_back());
    assert_eq!(device.pipeline_counts().retiring, 2);
    device.serve_objects();
    assert!(ends.woken());
    assert!(ends.take_given_back());
    assert!(!ends.take_given_back());
    assert_eq!(device.pipeline_counts().retiring, 0);
    ended.clear();
    assert!(!ends.take(&mut ended));
    assert!(ended.is_empty());
    // Nothing given back since: the next service point wakes nobody.
    device.serve_objects();
    assert!(!ends.woken());
}

/// `loading_done_read_by_a_module`
/// (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/009-gpu-lectures-gpu-vers-processeur-ex.md`
/// §3.14): the end of the loading the host says is read by a module, one load, from the moment it
/// is said; the watchers of the ends are woken by it, so that a module reads it at once. Fault seen
/// failing: a module that learns the end of the loading only at an unrelated point of service.
#[test]
fn loading_done_read_by_a_module() {
    let device = device();
    let ends = device.watch_pipeline_ends(WakeHandle::of_current_thread());
    assert!(!device.loading_done());
    assert!(!ends.woken());
    device.mark_loading_done();
    assert!(device.loading_done());
    assert!(ends.woken());
    let mut ended = Vec::new();
    assert!(!ends.take(&mut ended));
    assert!(ended.is_empty());
}

/// A request never waits for the lock of the shared bytes: held by another thread, its bytes are
/// copied apart, unshared, at once.
#[test]
fn a_held_lock_of_the_bytes_copies_apart_at_once() {
    let device = Arc::new(device());
    let shared = Arc::clone(&device.pipelines.shared);
    let asking = Arc::clone(&device);
    let (sent, done) = std::sync::mpsc::channel();
    std::thread::scope(|scope| {
        // Held inside the scope: a failure unwinds through it and lets the requests go on.
        let held = shared.artifact_bytes.by_artifact.locked();
        scope.spawn(move || {
            let package = package();
            asking.create_pipeline(&kernel_desc(&package));
            asking.create_pipeline(&kernel_desc(&package));
            assert!(sent.send(()).is_ok());
        });
        // The lock stays held: the requests end without it, or the test fails at the limit.
        let ended = done.recv_timeout(t3dd_base::test_support::TEST_WAIT_LIMIT);
        assert!(ended.is_ok(), "the requests did not wait for the lock");
        assert!(
            held.is_empty(),
            "nothing written under a lock it never took"
        );
    });
    let (first, second) = (
        kernel_bytes(shared.queue.pop()),
        kernel_bytes(shared.queue.pop()),
    );
    assert!(matches!((&first, &second), (Some(a), Some(b)) if !Arc::ptr_eq(a, b) && a == b));
}

/// A post that panics puts its mark down: a work dropped afterwards on the thread is never taken
/// for one refused at its post.
#[test]
fn a_panic_in_a_post_puts_the_mark_down() {
    let unwound = std::panic::catch_unwind(|| {
        posting(|| panic!("a post that panics"));
    });
    assert!(unwound.is_err());
    assert!(!POSTING.with(core::cell::Cell::get));
}

/// Constat G2 of the review: a work dropped without its `Done` (cancelled before its first step)
/// gives its place back; the last one to leave on a cancel refuses the creations still asked.
#[test]
fn a_cancelled_work_gives_its_place_back() {
    let sealed = package();
    let device = device();
    let id = device.create_pipeline(&kernel_desc(&sealed));
    let shared = &device.pipelines.shared;
    assert!(shared.enter());
    let work = CreationWork::new(shared);
    drop(work);
    assert_eq!(shared.running.load(Ordering::SeqCst), 0);
    assert!(matches!(
        device.pipeline_state(id),
        PipelineState::Failed {
            error: GpuError::PathBlocked { .. }
        }
    ));
}

/// Constat G2 of the review: a step that panics in the middle of a creation ends it `Failed` and
/// gives the place of its work back, the creations still asked kept for the next works.
#[test]
fn a_panic_in_a_creation_fails_it_and_gives_the_place_back() {
    let sealed = package();
    let device = device();
    let stopped = device.create_pipeline(&kernel_desc(&sealed));
    let kept = device.create_pipeline(&kernel_desc(&sealed));
    let shared = &device.pipelines.shared;
    assert!(shared.enter());
    let mut work = CreationWork::new(shared);
    // As a step that panicked in its call: the creation taken, the work dropped.
    let taken = shared.queue.pop().map(|creation| creation.id);
    assert_eq!(taken, Some(stopped));
    work.running = taken;
    // Dropped as its step unwinds.
    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(move || {
        let _work = work;
        panic!("a step that panics in its call");
    }));
    assert!(unwound.is_err());
    assert_eq!(shared.running.load(Ordering::SeqCst), 0);
    assert!(matches!(
        device.pipeline_state(stopped),
        PipelineState::Failed {
            error: GpuError::NativeRefused { .. }
        }
    ));
    assert_eq!(device.pipeline_state(kept), PipelineState::Pending);
    run_all(&device);
    assert_eq!(device.pipeline_state(kept), PipelineState::Ready);
}

/// A work that answers `Done` lets the pipelines go and gives its place back once.
#[test]
fn a_work_done_lets_the_pipelines_go() {
    let sealed = package();
    let device = device();
    device.create_pipeline(&kernel_desc(&sealed));
    let shared = &device.pipelines.shared;
    assert!(shared.enter());
    let mut work = CreationWork::new(shared);
    assert_eq!(work.advance(false), BackgroundStep::Continue);
    assert_eq!(work.advance(false), BackgroundStep::Done);
    assert!(work.shared.is_none());
    drop(work);
    assert_eq!(shared.running.load(Ordering::SeqCst), 0);
}

/// Constat G3 of the review: the realization is the device's alone: a work still holding the
/// pipelines does not keep it past the device, and the creations still asked are refused.
#[test]
fn the_realization_ends_with_its_device() {
    let sealed = package();
    let device = device();
    let id = device.create_pipeline(&kernel_desc(&sealed));
    let shared = Arc::clone(&device.pipelines.shared);
    assert!(shared.enter());
    let mut work = CreationWork::new(&shared);
    let realization = Arc::downgrade(&device.backend);
    drop(device);
    assert!(
        realization.upgrade().is_none(),
        "the realization ended with its device"
    );
    assert!(matches!(
        shared.table.state(id),
        PipelineState::Failed {
            error: GpuError::PathBlocked { .. }
        }
    ));
    assert_eq!(work.advance(false), BackgroundStep::Done);
}

/// The rule of `gpu.pipeline_cache.max_bytes` bounds the writing (constats M4 and C, DEC-264): a
/// cache past twice its last writing and past the floor of a first cache is refused, the former
/// one kept and the size refused kept beside it, the refusal naming the rule; the next attempt
/// may reach twice that size, and writes it: a cache at most doubles at each attempt, never stuck.
#[test]
fn a_cache_refused_is_written_at_the_next_attempt() {
    let folder = fresh_folder("grows");
    write_one(&folder, 1);
    let settings = crate::settings::pipeline::GpuPipelineCacheSettings {
        first_bytes: crate::settings::pipeline::CACHE_BYTES_LOWEST,
        ..Default::default()
    };
    let options = DeviceOptions {
        pipelines: PipelineOptions {
            cache: settings.clone(),
            cache_folder: Some(folder.clone()),
            ..PipelineOptions::default()
        },
        ..DeviceOptions::default()
    };
    // Keys enough for more than the floor, 1 MiB, against a last cache of one key.
    let keys: Vec<u8> = (0_u32..40_000)
        .flat_map(|key| ContentHash::of(&key.to_le_bytes()).0)
        .collect();
    let archive = seal(&[(&keys, &[])]);
    let device = device_with(adapter_of_driver(1), &options);
    assert_eq!(device.load_archive(&archive.artifact(&keys, 0)), Ok(()));
    device.create_pipeline(&render_desc(&package(), 1));
    run_all(&device);
    let identity = *device.identity();
    let last = crate::pipeline::cache::file::written_bytes(&folder, &identity);
    let pipelines = &crate::retire::tests::reference(&device).pipelines;
    let refused = pipelines.store_cache(&identity, &settings);
    assert!(matches!(
        refused,
        Err(GpuError::OutOfBounds { what }) if what.contains(crate::GpuPipelineCacheSettings::FIRST_BYTES_NAME)
    ));
    assert_eq!(
        crate::pipeline::cache::file::written_bytes(&folder, &identity),
        last
    );
    let held = crate::pipeline::cache::file::refused_bytes_of(&folder, &identity);
    assert!(held > crate::settings::pipeline::CACHE_BYTES_LOWEST);
    // The next attempt: twice the size refused, written whole, the size refused forgotten.
    assert!(pipelines.store_cache(&identity, &settings).is_ok());
    assert_eq!(
        crate::pipeline::cache::file::written_bytes(&folder, &identity),
        held
    );
    assert_eq!(
        crate::pipeline::cache::file::refused_bytes_of(&folder, &identity),
        0
    );
    drop(device);
    let again = device_with(adapter_of_driver(1), &cached_in(&folder));
    assert!(matches!(again.pipeline_cache_load(), CacheLoad::Loaded { bytes } if bytes == held));
    drop(again);
    drop(fs::remove_dir_all(folder));
}

/// A creation that failed leaves the cache as it was: nothing to write.
#[test]
fn a_failed_creation_writes_no_cache() {
    let folder = fresh_folder("failed");
    let sealed = package();
    let device = device_with(adapter_of_driver(1), &cached_in(&folder));
    let mut forged = kernel_desc(&sealed);
    if let PipelineKind::Compute { kernel, .. } = &mut forged.kind {
        kernel.artifact.bytes = VERTEX;
    }
    device.create_pipeline(&forged);
    run_all(&device);
    assert!(!device.pipelines.shared.cache_to_write());
    drop(device);
    drop(fs::remove_dir_all(folder));
}

/// The end of the loading writes the cache once the creations asked before are made, never before.
#[test]
fn the_cache_waits_for_the_creations_of_the_loading() {
    let sealed = package();
    let device = device();
    device.create_pipeline(&kernel_desc(&sealed));
    device.mark_loading_done();
    let shared = &device.pipelines.shared;
    assert!(
        shared.cache.after_loading.load(Ordering::SeqCst),
        "a creation waits"
    );
    run_all(&device);
    device.resume_pipeline_creation();
    assert!(!shared.cache.after_loading.load(Ordering::SeqCst));
}

/// The reads given with a pipeline are kept and given back without a copy.
#[test]
fn the_reads_are_never_copied() {
    let sealed = package();
    let device = device();
    let desc = PipelineDesc {
        reads: reads(),
        ..kernel_desc(&sealed)
    };
    let id = device.create_pipeline(&desc);
    let kept = device.pipeline_reads(id).unwrap_or_default();
    assert!(Arc::ptr_eq(&kept.fields, &desc.reads.fields));
    assert!(Arc::ptr_eq(&kept.layouts, &desc.reads.layouts));
}

/// A refusal before any call of the driver says no time of a call; a target after a missing one is
/// refused.
#[test]
fn a_shape_with_a_hole_is_refused_without_a_call() {
    let sealed = package();
    let device = device();
    let mut desc = render_desc(&sealed, 1);
    if let TargetShape::Fixed { colors, .. } = &mut desc.targets {
        colors[2] = colors[0];
    }
    let id = device.create_pipeline(&desc);
    assert!(matches!(
        device.pipeline_state(id),
        PipelineState::Failed {
            error: GpuError::InvalidDescription { .. }
        }
    ));
    let took = device
        .pipelines
        .shared
        .table
        .read_entry(id, |entry| entry.took);
    assert_eq!(took, Some(None));
}

/// A pipeline that tests depth on targets whose shape has no format of depth is refused at its
/// creation, before any call of the driver (spec `331-carte-graphique-metal-dessin-et-calcul`
/// point 6): no pass could pose it. On a shape left flexible, the format is the pass's: taken.
/// Fault seen failing: the pipeline made, every pose of it skipped at the encoding.
#[test]
fn a_depth_test_without_a_target_of_depth_is_refused() {
    let sealed = package();
    let device = device();
    let tested = |targets| PipelineDesc {
        fixed: FixedState {
            depth: Some(DepthState {
                compare: CompareOp::Less,
                write: true,
            }),
            ..fixed()
        },
        targets,
        ..render_desc(&sealed, 1)
    };
    let fixed_shape = render_desc(&sealed, 1).targets;
    let id = device.create_pipeline_now(&tested(fixed_shape));
    assert!(
        matches!(
            device.pipeline_state(id),
            PipelineState::Failed {
                error: GpuError::InvalidDescription { .. }
            }
        ),
        "{:?}",
        device.pipeline_state(id)
    );
    let took = device
        .pipelines
        .shared
        .table
        .read_entry(id, |entry| entry.took);
    assert_eq!(took, Some(None));
    let flexible = device.create_pipeline_now(&tested(TargetShape::Flexible));
    assert_eq!(device.pipeline_state(flexible), PipelineState::Ready);
}

/// `an_integer_target_refuses_a_blend_and_a_clear_past_zero` (G-R3.9): two refusals by name. A
/// pipeline that blends into its integer target is refused at its creation, before any call of the
/// driver; the same blending on the float target beside it, and an integer target without a
/// blending, are taken. A clear of an integer target to anything but zero, a value that is not a
/// number included, skips its pass at the encoding; to zero, it runs, as any clear of a float
/// target of the same size does. Faults seen failing: each check taken out, the pipeline made, the
/// pass encoded.
#[test]
fn an_integer_target_refuses_a_blend_and_a_clear_past_zero() {
    use t3dd_gpu_words::{BlendFactor, BlendOp, BlendState, BlendTerm};

    use crate::backend::objects::NativeQueue;
    use crate::backend::submit::BatchKind;
    use crate::memory::kinds::{TextureDesc, TextureUsage};
    use crate::retire::tests::{encoded_on, submitted_on, texture_desc};
    use crate::tape::format::{
        ColorAttachment, LoadAction, RenderPassDesc, StoreAction, TextureRegion,
    };
    use crate::tape::recorder::PassRecorder;

    /// Fixed (test): the main native queue of the reference.
    const MAIN: NativeQueue = NativeQueue(0);

    let sealed = package();
    let device = device();
    let over = BlendTerm {
        source: BlendFactor::One,
        destination: BlendFactor::One,
        op: BlendOp::Add,
    };
    // The state of the pipeline that blends into the target `blended`, its first target of
    // integers, its second of floats.
    let made = |blended: Option<usize>| {
        let mut desc = render_desc(&sealed, 2);
        if let TargetShape::Fixed { colors, .. } = &mut desc.targets {
            colors[0] = Some(TextureFormat::R32Uint);
        }
        if let Some(target) = blended {
            desc.fixed.blend[target].blend = Some(BlendState {
                color: over,
                alpha: over,
            });
        }
        let id = device.create_pipeline_now(&desc);
        device.pipeline_state(id)
    };
    assert_eq!(
        made(Some(0)),
        PipelineState::Failed {
            error: super::BLENDED_INTEGER_TARGET
        }
    );
    assert_eq!(made(Some(1)), PipelineState::Ready);
    assert_eq!(made(None), PipelineState::Ready);

    // The commands encoded of a pass that clears a target of `format` to `colour`, and its skip.
    let cleared = |format, colour| {
        let target = device
            .create_texture(
                &TextureDesc {
                    format,
                    usage: TextureUsage::RENDER_TARGET,
                    ..texture_desc(2)
                },
                None,
            )
            .unwrap_or_else(|error| panic!("a target: {error}"));
        let pass = RenderPassDesc {
            colors: &[ColorAttachment {
                target: TextureRegion::corner(target),
                load: LoadAction::Clear(colour),
                store: StoreAction::Store,
            }],
            depth: None,
            resumes: false,
            suspends: false,
        };
        let tape = device
            .begin_render(&pass, &PassHeader::main(1, PassRegion::without()))
            .and_then(PassRecorder::finish)
            .unwrap_or_else(|error| panic!("a pass: {error}"));
        let (batch, report) = encoded_on(&device, MAIN, BatchKind::Background, &[&tape]);
        assert!(submitted_on(&device, MAIN, batch).is_ok());
        (report.commands, report.first_skip)
    };
    for colour in [[1.0, 0.0, 0.0, 0.0], [0.0, 0.0, 0.0, 1.0], [f32::NAN; 4]] {
        assert_eq!(
            cleared(TextureFormat::R32Uint, colour),
            (0, Some(crate::INTEGER_CLEAR_PAST_ZERO)),
            "{colour:?}"
        );
    }
    assert_eq!(cleared(TextureFormat::R32Uint, [0.0; 4]), (1, None));
    assert_eq!(cleared(TextureFormat::R32Float, [1.0; 4]), (1, None));
}

/// The key reads a float by its value: `-0.0` as `0.0`, and every NaN as one.
#[test]
fn the_key_reads_floats_by_value() {
    let sealed = package();
    let biased = |slope: f32| PipelineDesc {
        fixed: FixedState {
            raster: crate::pipeline::desc::RasterState {
                bias: crate::pipeline::desc::DepthBias {
                    constant: 1,
                    slope,
                    clamp: 0.0,
                },
                ..Default::default()
            },
            ..fixed()
        },
        ..render_desc(&sealed, 1)
    };
    let key = |slope| key_of(&biased(slope), DynamicStates::NONE);
    assert_eq!(key(-0.0), key(0.0));
    assert_eq!(key(f32::NAN), key(-f32::NAN));
    assert_ne!(key(1.0), key(0.0));
}

/// The reference keys a pipeline as the device does, folded by what it sets at each draw.
#[test]
fn the_reference_keys_as_its_device() {
    let sealed = package();
    let mut adapter = adapter_on(ApiFamily::Vulkan);
    adapter.profile.limits.dynamic_states = DynamicStates::CULL;
    let device = device_with(adapter, &DeviceOptions::default());
    let desc = render_desc(&sealed, 1);
    device.create_pipeline(&desc);
    run_all(&device);
    assert_eq!(
        crate::retire::tests::reference(&device)
            .pipelines
            .cache_bytes(),
        device.pipeline_key(&desc).0.0
    );
}

/// The options of a device whose cache lives under `folder`.
fn cached_in(folder: &std::path::Path) -> DeviceOptions {
    DeviceOptions {
        pipelines: PipelineOptions {
            cache_folder: Some(folder.to_path_buf()),
            ..PipelineOptions::default()
        },
        ..DeviceOptions::default()
    }
}

/// An adapter of Vulkan's column whose driver is of `version`.
fn adapter_of_driver(version: u64) -> GpuAdapterInfo {
    let mut adapter = adapter_on(ApiFamily::Vulkan);
    adapter.driver.driver_version = version;
    adapter
}

/// A device that made one pipeline, under `folder`, its driver of `version`, its cache written as
/// it drops: the file of its identity.
fn write_one(folder: &std::path::Path, version: u64) -> PathBuf {
    let sealed = package();
    let device = device_with(adapter_of_driver(version), &cached_in(folder));
    device.create_pipeline(&kernel_desc(&sealed));
    run_all(&device);
    let file = cache_file(folder, device.identity());
    drop(device);
    file
}

/// `pipeline_cache_written_only_from_api_bytes` (§3.14, F27): the file holds the header of the
/// engine and, after it, exactly the bytes the API gave, nothing the caller gave.
#[test]
fn pipeline_cache_written_only_from_api_bytes() {
    let folder = fresh_folder("api");
    let sealed = package();
    let device = device_with(adapter_of_driver(1), &cached_in(&folder));
    assert_eq!(device.pipeline_cache_load(), CacheLoad::Absent);
    let id = device.create_pipeline(&kernel_desc(&sealed));
    run_all(&device);
    device.store_pipeline_cache_now();
    let api = crate::retire::tests::reference(&device)
        .pipelines
        .cache_bytes();
    let written = fs::read(cache_file(&folder, device.identity())).unwrap_or_default();
    assert!(written.ends_with(&api) && written.len() > api.len());
    // The bytes the API gave are the key of the pipeline made.
    assert_eq!(api, key_of(&kernel_desc(&sealed), DynamicStates::NONE).0.0);
    assert_eq!(device.pipeline_state(id), PipelineState::Ready);
    drop(device);
    drop(fs::remove_dir_all(folder));
}

/// `pipeline_cache_rejects_truncated_or_foreign_file` (§3.14, P102): a file cut short, its content
/// changed, or of another identity gives an empty cache, never a call with its bytes.
#[test]
fn pipeline_cache_rejects_truncated_or_foreign_file() {
    let folder = fresh_folder("refused");
    let file = write_one(&folder, 1);
    let whole = fs::read(&file).unwrap_or_default();
    let opened = |bytes: &[u8]| {
        assert!(fs::write(&file, bytes).is_ok());
        let device = device_with(adapter_of_driver(1), &cached_in(&folder));
        device.pipeline_cache_load()
    };
    assert!(matches!(opened(&whole), CacheLoad::Loaded { .. }));
    assert_eq!(
        opened(&whole[..whole.len() - 1]),
        CacheLoad::Refused(CacheRefusal::Truncated)
    );
    let mut changed = whole.clone();
    if let Some(last) = changed.last_mut() {
        *last ^= 1;
    }
    assert_eq!(opened(&changed), CacheLoad::Refused(CacheRefusal::Corrupt));
    assert_eq!(opened(b"T3DD"), CacheLoad::Refused(CacheRefusal::Truncated));
    assert_eq!(
        opened(b"not a cache"),
        CacheLoad::Refused(CacheRefusal::OtherForm)
    );
    // The file of another driver, put in the place of this one's.
    let foreign = write_one(&folder, 2);
    let theirs = fs::read(&foreign).unwrap_or_default();
    assert_eq!(opened(&theirs), CacheLoad::Refused(CacheRefusal::Foreign));
    drop(fs::remove_dir_all(folder));
}

/// `pipeline_cache_survives_driver_change` (§3.14): a driver updated finds no cache once, makes
/// its pipelines again, writes its own, and finds it at the next launch.
#[test]
fn pipeline_cache_survives_driver_change() {
    let folder = fresh_folder("driver");
    write_one(&folder, 1);
    let updated = device_with(adapter_of_driver(2), &cached_in(&folder));
    assert_eq!(updated.pipeline_cache_load(), CacheLoad::Absent);
    drop(updated);
    write_one(&folder, 2);
    let again = device_with(adapter_of_driver(2), &cached_in(&folder));
    assert!(matches!(again.pipeline_cache_load(), CacheLoad::Loaded { bytes } if bytes > 0));
    drop(again);
    drop(fs::remove_dir_all(folder));
}

/// `unsealed_pipeline_cache_is_not_loaded` (§3.14, P118): an archive prepared off the game enters
/// only sealed: one whose bytes are not those of its table is refused, and the cache holds nothing
/// of it; the sealed one is taken.
#[test]
fn unsealed_pipeline_cache_is_not_loaded() {
    let sealed_kernel = package();
    let key = key_of(&kernel_desc(&sealed_kernel), DynamicStates::NONE)
        .0
        .0;
    let archive = seal(&[(&key, &[])]);
    let device = device();
    let before = crate::retire::tests::reference(&device)
        .pipelines
        .cache_bytes();
    let mut forged = archive.artifact(&key, 0);
    let changed = [0_u8; 32];
    forged.bytes = &changed;
    assert_eq!(
        device.load_archive(&forged),
        Err(GpuError::ArtifactUnsealed { artifact: Some(0) })
    );
    assert_eq!(
        crate::retire::tests::reference(&device)
            .pipelines
            .cache_bytes(),
        before
    );
    assert_eq!(device.load_archive(&archive.artifact(&key, 0)), Ok(()));
    assert_eq!(
        crate::retire::tests::reference(&device)
            .pipelines
            .cache_bytes(),
        key
    );
}

/// The paths of the tests are those the reference seal reads.
#[test]
fn a_need_of_another_column_is_absent() {
    let device = device();
    let (absent, off) = device
        .capabilities()
        .missing_needs(t3dd_gpu_words::PathSet::EMPTY.with(PathId::DXR));
    assert!(absent.contains(PathId::DXR) && off.is_empty());
}

/// The traits of the works that create: an indivisible step, which blocks nothing, waited for by a
/// person until the end of the loading.
#[test]
fn creation_traits_are_indivisible() {
    let device = device();
    let shared = &device.pipelines.shared;
    let before = shared.creation_traits();
    assert!(before.indivisible && !before.blocking);
    // A step of preparation, before and after the loading.
    assert!(before.preparation, "a creation is no step of preparation");
    assert_eq!(before.priority, JobPriority::Interactive);
    device.mark_loading_done();
    let after = shared.creation_traits();
    assert_eq!(after.priority, JobPriority::Normal);
    assert!(after.preparation);
}

/// Constat 1 of the second round of the review: a creation asked while every work running is in a
/// call of the driver gets a work of its own at once, never waiting for the call before it.
#[test]
fn a_creation_asked_during_a_call_gets_a_work_at_once() {
    let sealed = package();
    let device = device();
    let shared = &device.pipelines.shared;
    let first = device.create_pipeline(&kernel_desc(&sealed));
    assert!(shared.enter(), "a work for the first");
    // The work takes the first and is in its call of the driver.
    let taken = shared.queue.pop().map(|creation| creation.id);
    assert_eq!(taken, Some(first));
    shared.calling.fetch_add(1, Ordering::SeqCst);
    device.create_pipeline(&kernel_desc(&sealed));
    assert!(
        shared.enter(),
        "the second does not wait for the call of the first"
    );
    assert!(
        !shared.enter(),
        "never a work for nothing: one creation waits, one work is free"
    );
    shared.calling.fetch_sub(1, Ordering::SeqCst);
}

/// Constat 2 of the second round of the review: the pipelines close before any other part of the
/// device drops: the creations still asked are refused while every part is there.
#[test]
fn the_pipelines_close_first_of_the_device() {
    let sealed = package();
    let device = device();
    let id = device.create_pipeline(&kernel_desc(&sealed));
    let shared = Arc::clone(&device.pipelines.shared);
    let seen = Arc::new(std::sync::Mutex::new(None));
    let noted = Arc::clone(&seen);
    crate::pipeline::AT_DEVICE_CLOSE.with(|step| {
        step.set(Some(Box::new(move |device: &GpuDevice| {
            let state = device.pipeline_state(id);
            let objects_there = device.objects.sizes.max_pipelines > 0;
            *noted.locked() = Some((state, objects_there));
        })));
    });
    drop(device);
    let seen = *seen.locked();
    assert!(matches!(
        seen,
        Some((
            PipelineState::Failed {
                error: GpuError::PathBlocked { .. }
            },
            true
        ))
    ));
    assert!(shared.closed.load(Ordering::SeqCst));
}

/// The close of a device waits for the creation the driver runs, which nothing cuts short: it ends
/// only after it. So a stop is as long as that creation, and what bounds it is the bound of the stop
/// itself (`engine.stop.first_signal_exit_ms`, request 170), never an early end of the device.
#[test]
fn the_close_waits_for_the_creation_the_driver_runs() {
    let device = device();
    let shared = Arc::clone(&device.pipelines.shared);
    let creation = shared.cache.lock.read();
    let (closed, close) = std::sync::mpsc::channel();
    let closing = std::thread::spawn(move || {
        drop(device);
        let _sent = closed.send(());
    });
    assert_eq!(
        close.recv_timeout(std::time::Duration::from_millis(50)),
        Err(std::sync::mpsc::RecvTimeoutError::Timeout),
        "the device closed during a creation"
    );
    drop(creation);
    assert_eq!(
        close.recv_timeout(t3dd_base::test_support::TEST_WAIT_LIMIT),
        Ok(())
    );
    assert!(closing.join().is_ok());
    assert!(shared.closed.load(Ordering::SeqCst));
}

/// Constat 7 of the second round of the review: a refused post is said again once a work ended.
#[test]
fn a_refusal_is_said_again_after_a_work_ended() {
    let device = device();
    let shared = &device.pipelines.shared;
    shared.refusal_said.store(true, Ordering::SeqCst);
    device.resume_pipeline_creation();
    assert!(!shared.refusal_said.load(Ordering::SeqCst));
}

/// Constat 11 of the second round of the review: the settings of a cache off are not read.
#[test]
fn a_cache_off_reads_none_of_its_settings() {
    let with = |cache_folder: Option<PathBuf>| DeviceOptions {
        pipelines: PipelineOptions {
            cache: crate::settings::pipeline::GpuPipelineCacheSettings {
                keep_identities: 0,
                ..Default::default()
            },
            cache_folder,
            ..PipelineOptions::default()
        },
        ..DeviceOptions::default()
    };
    let backend: Box<dyn GpuBackend> =
        Box::new(ReferenceBackend::new(vec![adapter_on(ApiFamily::Vulkan)]));
    let mut system = GpuSystem::new(backend, None)
        .unwrap_or_else(|error| panic!("the backend lists its adapter: {error}"));
    assert!(system.open(AdapterId(1), &with(None)).is_ok());
    let folder = fresh_folder("settings-off");
    assert!(matches!(
        system.open(AdapterId(1), &with(Some(folder.clone()))),
        Err(GpuError::SettingOutOfRange { .. })
    ));
    drop(fs::remove_dir_all(folder));
}

/// A panic in the call of the driver leaves no work counted in a call: the guard gives it back as
/// the thread unwinds.
#[test]
fn a_panic_in_a_call_leaves_no_call_counted() {
    let device = device();
    let shared = &device.pipelines.shared;
    let unwound = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        let _calling = shared.calling_guard();
        assert_eq!(shared.calling.load(Ordering::SeqCst), 1);
        panic!("a call of the driver that panics");
    }));
    assert!(unwound.is_err());
    assert_eq!(shared.calling.load(Ordering::SeqCst), 0);
    // A step that finds nothing gives its count back too.
    assert_eq!(device.creation_step(), CreationStep::Empty);
    assert_eq!(shared.calling.load(Ordering::SeqCst), 0);
}

mod through_the_module {
    //! The creation through the module and its scheduler: posted as works of the background,
    //! played by the workers of service, ready with no step of the test.

    use t3dd_base::test_support::TEST_WAIT_LIMIT;
    use t3dd_module::ServiceContext;

    use super::*;
    use crate::module::GpuModule;
    use crate::module::tests::{
        Start, commands, device_of, host_of, new_world, present, realization, scheduler,
        serve_point,
    };

    type Outcome<T = ()> = Result<T, Box<dyn std::error::Error>>;

    fn metal(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
        Ok(Box::new(ReferenceBackend::new(vec![adapter_on(
            ApiFamily::Metal,
        )])))
    }
    fn vulkan(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
        Ok(Box::new(ReferenceBackend::new(vec![adapter_on(
            ApiFamily::Vulkan,
        )])))
    }
    fn direct3d(_: &BackendOptions) -> Result<Box<dyn GpuBackend>, GpuError> {
        Ok(Box::new(ReferenceBackend::new(vec![adapter_on(
            ApiFamily::D3d12,
        )])))
    }

    static ON_METAL: GpuModule = GpuModule::new(&[realization(metal)], None);
    static P_METAL: t3dd_module::PresentModule = present(&ON_METAL);
    static ON_VULKAN: GpuModule = GpuModule::new(&[realization(vulkan)], None);
    static P_VULKAN: t3dd_module::PresentModule = present(&ON_VULKAN);
    static ON_DIRECT3D: GpuModule = GpuModule::new(&[realization(direct3d)], None);
    static P_DIRECT3D: t3dd_module::PresentModule = present(&ON_DIRECT3D);

    /// `creation_is_an_indivisible_job_on_every_api`: on every column, a pipeline asked of the
    /// device of the module is made by a work of the background, without any step of the caller,
    /// and its end wakes its watcher.
    #[test]
    fn creation_is_an_indivisible_job_on_every_api() -> Outcome {
        let scheduler = scheduler()?;
        let commands = commands()?;
        for present in [&P_METAL, &P_VULKAN, &P_DIRECT3D] {
            let mut host = host_of(present, &Start::on(Vec::new()), &scheduler, &commands)?;
            let mut world = new_world(&host)?;
            let mut ctx = ServiceContext::main(&mut world);
            if serve_point(&mut host, &mut ctx).failed > 0 {
                return Err("the installation of the module failed".into());
            }
            let device = device_of(ctx.world)?;
            let ends = device.watch_pipeline_ends(WakeHandle::of_current_thread());
            let sealed = package();
            let ids: Vec<_> = (0..12)
                .map(|_| device.create_pipeline(&kernel_desc(&sealed)))
                .collect();
            let mut ended = Vec::new();
            let all_ready = t3dd_base::test_support::until_within(
                TEST_WAIT_LIMIT,
                std::time::Duration::from_millis(1),
                &mut || {
                    ends.take(&mut ended);
                    serve_point(&mut host, &mut ctx);
                    ids.iter()
                        .all(|id| device.pipeline_state(*id) == PipelineState::Ready)
                },
            );
            assert!(all_ready, "every pipeline made by the works of the module");
            ends.take(&mut ended);
            ended.sort_unstable_by_key(|id| id.raw().index());
            assert_eq!(ended, ids);
            drop(device);
            host.stop_all(&mut ctx, t3dd_module::ChangeCause::HostStop);
        }
        Ok(())
    }

    /// `module_woken_at_each_pipeline_end`
    /// (`docs/specs/P3-rendu-3d-editeur-et-personnages/334-modules-porte-de-chargement/001-modules-porte-de-chargement.md`):
    /// a module watches the ends by its point of service; one end puts the pipeline in its ring and
    /// asks its service once, without an allocation. Fault seen failing: a module told nothing
    /// until it polls.
    #[test]
    fn module_woken_at_each_pipeline_end() -> Outcome {
        let scheduler = scheduler()?;
        let commands = commands()?;
        let mut host = host_of(&P_VULKAN, &Start::on(Vec::new()), &scheduler, &commands)?;
        let mut world = new_world(&host)?;
        let mut ctx = ServiceContext::main(&mut world);
        if serve_point(&mut host, &mut ctx).failed > 0 {
            return Err("the installation of the module failed".into());
        }
        let device = device_of(ctx.world)?;
        let requester = ctx
            .world
            .resource::<crate::commands::status::GpuState>()?
            .asked
            .requester
            .clone()
            .ok_or("what asks the service of the module")?;
        device.create_by_hand();
        let ends = device.watch_pipeline_ends_for(requester);
        serve_point(&mut host, &mut ctx);
        assert!(!host.board().pending());
        let sealed = package();
        let id = device.create_pipeline(&kernel_desc(&sealed));
        assert!(!host.board().pending(), "nothing ended yet");
        assert_eq!(device.creation_step(), CreationStep::Ran);
        assert!(host.board().pending(), "the end asks the service");
        let mut ended = Vec::with_capacity(4);
        assert!(!ends.take(&mut ended));
        assert_eq!(ended, [id]);
        serve_point(&mut host, &mut ctx);
        assert!(!host.board().pending());
        ended.clear();
        // One end, one ask, nothing allocated.
        let shared = &device.pipelines.shared;
        let counted = allocations_of!(|| shared.ends.tell(id));
        assert_eq!(counted, 0);
        assert!(host.board().pending());
        assert!(!ends.take(&mut ended));
        assert_eq!(ended, [id]);
        drop(ends);
        drop(device);
        host.stop_all(&mut ctx, t3dd_module::ChangeCause::HostStop);
        Ok(())
    }
}
