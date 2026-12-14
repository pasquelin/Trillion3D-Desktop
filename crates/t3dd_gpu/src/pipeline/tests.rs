//! The tests of the native pipelines (`docs/design/gpu.md` §3.14, §12 and amendment 67), on the
//! reference backend: the creation in the background, its states and its counters, the refusal of
//! a recording of a pipeline not ready, what the layer keeps with a pipeline, the key folded, the
//! ends that wake their watcher, the cache of the driver; and, through the module and its
//! scheduler, the creation as an indivisible work.

use std::fs;
use std::path::PathBuf;
use std::sync::Arc;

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
use crate::pipeline::cache::tests::fresh_folder;
use crate::pipeline::cache::{CacheRefusal, cache_file};
use crate::pipeline::desc::{
    CompareOp, CullMode, DepthState, FieldSource, PipelineSort, ReadField, ShaderStages,
    StencilFace, StencilState, TARGET_SHAPE_COLORS, TargetBlend,
};
use crate::pipeline::key::{DynamicStates, key_of};
use crate::reference::seal::tests::{Sealed, seal};
use crate::reference::{ALL_LINKS, ReferenceBackend, simulated_profile};
use crate::settings::pipeline::GpuPipelineSettings;
use crate::system::GpuSystem;
use crate::tape::recorder::{PassHeader, PassRegion};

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
    let counted = allocation_counter::measure(|| {
        assert_eq!(pass.set_pipeline(ready), Ok(()));
        assert!(pass.set_pipeline(pending).is_err());
        assert!(matches!(
            handles.resolve(handle_word(ready)),
            crate::Resolved::Live(_)
        ));
        assert_eq!(device.pipeline_state(ready), PipelineState::Ready);
        ends.take(&mut ended);
    });
    assert_eq!(
        counted.count_total, 0,
        "nothing of a pipeline allocates in an image"
    );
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
        fields: Box::new([ReadField {
            source: FieldSource::PushData,
            field: 2,
            read: true,
            stages: ShaderStages::VERTEX.with(ShaderStages::FRAGMENT),
        }]),
        layouts: Box::new([ContentHash::of(b"a layout")]),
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
/// (`gpu.targets_beyond_limit`, amendment 67 line 2 (b)).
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

/// `pipeline_end_wakes_its_watcher` (amendment 67 line 7): the end of a creation, ready or failed,
/// reaches each watcher, which is woken and takes it at its service point.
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

/// `full_end_queue_asks_a_full_reread` (amendment 67 line 7): past the ends a watcher holds, the
/// end is not lost: the watcher is told to read every state again.
#[test]
fn full_end_queue_asks_a_full_reread() {
    let sealed = package();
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
    let device = device_with(adapter_on(ApiFamily::Vulkan), &options);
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
    // One slot is the refusals' own.
    let ids: Vec<_> = (1..slots)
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
            error: GpuError::TableFull { .. }
        }
    ));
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
    assert_eq!(before.priority, JobPriority::Interactive);
    device.mark_loading_done();
    assert_eq!(shared.creation_traits().priority, JobPriority::Normal);
    assert_eq!(
        crate::pipeline::desc::PipelineSort::Compute.as_str(),
        PipelineSort::Compute.as_str()
    );
}

mod through_the_module {
    //! The creation through the module and its scheduler: posted as works of the background,
    //! played by the workers of service, ready with no step of the test.

    use t3dd_base::TrackId;
    use t3dd_base::test_support::TEST_WAIT_LIMIT;
    use t3dd_ecs::World;
    use t3dd_module::ServiceContext;

    use super::*;
    use crate::commands::status::GpuState;
    use crate::module::GpuModule;
    use crate::module::tests::{
        Start, commands, host_of, new_world, present, realization, scheduler, serve_point,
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

    /// The device of the module in `world`.
    fn device_of(world: &World) -> Outcome<Arc<GpuDevice>> {
        Ok(world
            .resource::<GpuState>()?
            .device()
            .map_err(|_| "the state reaches the device of the module")?)
    }

    /// `creation_is_an_indivisible_job_on_every_api` (amendment 67 line 7): on every column, a
    /// pipeline asked of the device of the module is made by a work of the background, without any
    /// step of the caller, and its end wakes its watcher.
    #[test]
    fn creation_is_an_indivisible_job_on_every_api() -> Outcome {
        let scheduler = scheduler()?;
        let commands = commands()?;
        for present in [&P_METAL, &P_VULKAN, &P_DIRECT3D] {
            let mut host = host_of(present, &Start::on(Vec::new()), &scheduler, &commands)?;
            let mut world = new_world(&host)?;
            let mut ctx = ServiceContext {
                track: TrackId::MAIN,
                world: &mut world,
                output: None,
            };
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
}
