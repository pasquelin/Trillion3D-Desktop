//! The pipelines of the reference backend (`docs/design/gpu.md` amendment 67 line 9): made by the
//! same road as on a card (a work of the background of the module, one indivisible step each),
//! their artifacts compared with their sealed table first. The reference runs no shader: its
//! native object of a pipeline is a slot that keeps the key of its description.
//!
//! **Its cache** is the one a driver would produce: the keys of the pipelines it made, which its
//! "API" gives as the bytes of its cache, written and read back by the form of `pipeline::cache`,
//! a file it names under the folder the device received at its opening. A cache read gives it the
//! keys it holds.

use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use t3dd_collections::{CONTENT_HASH_BYTES, ContentHash};

use crate::backend::objects::NativeSlot;
use crate::model::capability::GpuCapabilities;
use crate::model::error::GpuError;
use crate::model::identity::DriverIdentity;
use crate::pipeline::cache::{
    CacheLoad, CacheRefusal, cache_file, read_cache, write_cache, written_bytes,
};
use crate::pipeline::desc::{PipelineDesc, SealedArtifact};
use crate::pipeline::key::{DynamicStates, PipelineKey, key_of};
use crate::reference::seal::check_artifact;
use crate::settings::pipeline::GpuPipelineCacheSettings;

/// Fixed (structure): the generation of every native slot of a pipeline of the reference: a slot
/// is never given back.
const GENERATION: u32 = 1;

/// The pipelines of a device of the reference.
#[derive(Debug)]
pub(crate) struct ReferencePipelines {
    /// The number of its device, which its native slots carry.
    device: u32,
    /// The keys of the pipelines made, by rank of their native slot.
    made: Mutex<Vec<PipelineKey>>,
    /// The keys its cache holds: read at the opening, from archives, and made since.
    cached: Mutex<Vec<ContentHash>>,
    /// The folder of its cache, received at the opening; none: no cache.
    folder: Option<PathBuf>,
}

impl ReferencePipelines {
    /// The pipelines of the device `device`, its cache under `folder`.
    pub(super) fn new(device: u32, folder: Option<PathBuf>) -> Self {
        Self {
            device,
            made: Mutex::new(Vec::new()),
            cached: Mutex::new(Vec::new()),
            folder,
        }
    }

    fn made(&self) -> MutexGuard<'_, Vec<PipelineKey>> {
        self.made.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn cached(&self) -> MutexGuard<'_, Vec<ContentHash>> {
        self.cached.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// Makes the pipeline `desc` describes: each artifact compared with its table first.
    pub(super) fn create(
        &self,
        desc: &PipelineDesc<'_>,
        capabilities: &GpuCapabilities,
    ) -> Result<NativeSlot, GpuError> {
        for stage in desc.kind.stages() {
            check_artifact(&stage.artifact, capabilities)?;
        }
        let key = key_of(desc, DynamicStates::NONE);
        let mut made = self.made();
        let rank = u32::try_from(made.len()).map_err(|_| GpuError::NativeRefused {
            object: "a pipeline past the ranks of the reference",
        })?;
        made.push(key);
        Ok(NativeSlot::new(rank, GENERATION, self.device))
    }

    /// Takes the keys an archive sealed as an artifact holds: compared with its table first.
    pub(super) fn load_archive(
        &self,
        archive: &SealedArtifact<'_>,
        capabilities: &GpuCapabilities,
    ) -> Result<(), GpuError> {
        check_artifact(archive, capabilities)?;
        let keys = keys_of(archive.bytes).ok_or(GpuError::ArtifactUnsealed {
            artifact: Some(archive.index),
        })?;
        self.hold(keys);
        Ok(())
    }

    /// Holds `keys` in its cache.
    fn hold(&self, keys: impl Iterator<Item = ContentHash>) {
        let mut cached = self.cached();
        cached.extend(keys);
        cached.sort_unstable();
        cached.dedup();
    }

    /// What its "API" gives as the bytes of its cache: the keys it holds and those it made, each
    /// once, in order.
    pub(crate) fn cache_bytes(&self) -> Vec<u8> {
        let made: Vec<ContentHash> = self.made().iter().map(|key| key.0).collect();
        self.hold(made.into_iter());
        self.cached().iter().flat_map(|key| key.0).collect()
    }

    /// Reads its cache of `identity` (F27): the file it names under its folder, checked; refused,
    /// the cache stays empty.
    pub(super) fn load_cache(
        &self,
        identity: &DriverIdentity,
        settings: &GpuPipelineCacheSettings,
    ) -> CacheLoad {
        let Some(folder) = &self.folder else {
            return CacheLoad::Off;
        };
        let Ok(max_bytes) = settings.max_bytes_for(written_bytes(folder, identity)) else {
            return CacheLoad::Refused(CacheRefusal::Oversized);
        };
        match read_cache(&cache_file(folder, identity), identity, max_bytes) {
            Ok(content) => match keys_of(&content) {
                Some(keys) => {
                    self.hold(keys);
                    CacheLoad::Loaded {
                        bytes: u64::try_from(content.len()).unwrap_or(u64::MAX),
                    }
                }
                // Bytes its API would not have given: ignored, as a driver ignores a cache it
                // does not read.
                None => CacheLoad::Refused(CacheRefusal::OtherForm),
            },
            Err(load) => load,
        }
    }

    /// Writes its cache of `identity` (F27) with what its "API" gives now: its bytes written.
    pub(super) fn store_cache(
        &self,
        identity: &DriverIdentity,
        settings: &GpuPipelineCacheSettings,
    ) -> Result<u64, GpuError> {
        let Some(folder) = &self.folder else {
            return Err(GpuError::PathBlocked {
                capability: "native_pipeline_cache",
                reason: "no folder of cache: the cache is off",
            });
        };
        let content = self.cache_bytes();
        let max_bytes = settings.max_bytes_for(written_bytes(folder, identity))?;
        if u64::try_from(content.len()).unwrap_or(u64::MAX) > max_bytes {
            return Err(GpuError::SettingOutOfRange {
                key: GpuPipelineCacheSettings::MAX_BYTES_NAME,
                value: u64::try_from(content.len()).unwrap_or(u64::MAX),
                lowest: 0,
                highest: max_bytes,
            });
        }
        write_cache(folder, identity, &content, settings.keep()?.get()).map_err(|_| {
            GpuError::NativeRefused {
                object: "the file of the cache of pipelines",
            }
        })
    }
}

/// The keys `bytes` holds, each of 32 bytes; `None` when they are not whole keys.
fn keys_of(bytes: &[u8]) -> Option<impl Iterator<Item = ContentHash> + '_> {
    let (keys, rest) = bytes.as_chunks::<CONTENT_HASH_BYTES>();
    rest.is_empty()
        .then(|| keys.iter().map(|key| ContentHash(*key)))
}
