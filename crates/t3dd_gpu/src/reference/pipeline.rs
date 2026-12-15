//! The pipelines of the reference backend (`docs/design/gpu.md` amendment 67 line 9): made by the
//! same road as on a card (a work of the background of the module, one indivisible step each),
//! their artifacts compared with their sealed table first. The reference runs no shader: its
//! native object of a pipeline is a slot that keeps the key of its description.
//!
//! **Its cache** is the one a driver would produce: the keys of the pipelines it made, which its
//! "API" gives as the bytes of its cache, written and read back by the form of `pipeline::cache`,
//! a file it names under the folder the device received at its opening. A cache read gives it the
//! keys it holds.

use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::{Mutex, MutexGuard, PoisonError};

use t3dd_collections::{CONTENT_HASH_BYTES, ContentHash};

use crate::backend::objects::NativeSlot;
use crate::model::capability::GpuCapabilities;
use crate::model::error::GpuError;
use crate::model::identity::DriverIdentity;
use crate::pipeline::cache::file::{
    cache_file, read_cache, refused_bytes_of, write_cache, write_refused, written_bytes,
};
use crate::pipeline::cache::{CacheLoad, CacheRefusal};
use crate::pipeline::desc::{PipelineDesc, SealedArtifact};
use crate::pipeline::key::key_of;
use crate::reference::seal::check_artifact;
use crate::settings::pipeline::GpuPipelineCacheSettings;

/// Fixed (structure): the generation of every native slot of a pipeline of the reference: a slot
/// is never given back.
const GENERATION: u32 = 1;

/// What the pipelines of a device of the reference keep, under one lock.
#[derive(Debug, Default)]
struct Kept {
    /// The bytes of each pipeline made, by the rank of its native slot: the bytes of its
    /// artifacts, what the reference holds in place of a binary of the driver.
    made: Vec<u64>,
    /// The keys its cache holds, each once, in order: read at the opening, from archives, and
    /// made since.
    keys: BTreeSet<ContentHash>,
}

impl Kept {
    /// The bytes of its cache: its keys, in order, in one array sized once.
    fn cache_bytes(&self) -> Vec<u8> {
        let mut bytes = Vec::with_capacity(self.keys.len().saturating_mul(CONTENT_HASH_BYTES));
        for key in &self.keys {
            bytes.extend_from_slice(&key.0);
        }
        bytes
    }
}

/// The pipelines of a device of the reference.
#[derive(Debug)]
pub(crate) struct ReferencePipelines {
    /// The number of its device, which its native slots carry.
    device: u32,
    /// The pipelines made and the keys its cache holds.
    kept: Mutex<Kept>,
    /// The folder of its cache, received at the opening; none: no cache.
    folder: Option<PathBuf>,
}

impl ReferencePipelines {
    /// The pipelines of the device `device`, its cache under `folder`.
    pub(super) fn new(device: u32, folder: Option<PathBuf>) -> Self {
        Self {
            device,
            kept: Mutex::new(Kept::default()),
            folder,
        }
    }

    fn kept(&self) -> MutexGuard<'_, Kept> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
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
        // The key the layer gives too: folded by what the device sets at each draw.
        let key = key_of(desc, capabilities.profile().limits.dynamic_states);
        let bytes = desc
            .kind
            .stages()
            .map(|stage| u64::try_from(stage.artifact.bytes.len()).unwrap_or(u64::MAX))
            .fold(0, u64::saturating_add);
        let mut kept = self.kept();
        let rank = u32::try_from(kept.made.len()).map_err(|_| GpuError::NativeRefused {
            object: "a pipeline past the ranks of the reference",
        })?;
        kept.made.push(bytes);
        kept.keys.insert(key.0);
        Ok(NativeSlot::new(rank, GENERATION, self.device))
    }

    /// The bytes the pipeline of `native` holds, when it is one of this device.
    pub(super) fn bytes_of(&self, native: NativeSlot) -> Option<u64> {
        if native.device() != self.device || native.generation() != GENERATION {
            return None;
        }
        let rank = usize::try_from(native.rank()).ok()?;
        self.kept().made.get(rank).copied()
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
        self.kept().keys.extend(keys);
        Ok(())
    }

    /// For the tests: what its "API" gives as the bytes of its cache, the keys it holds and those
    /// it made, each once, in order, as its writing builds them.
    #[cfg(test)]
    pub(crate) fn cache_bytes(&self) -> Vec<u8> {
        self.kept().cache_bytes()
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
        let Ok(max_bytes) = settings.read_limit() else {
            // Checked at the opening of the device, which refuses it first.
            return CacheLoad::Refused(CacheRefusal::SettingOutOfRange);
        };
        match read_cache(&cache_file(folder, identity), identity, max_bytes) {
            Ok(content) => match keys_of(&content) {
                Some(keys) => {
                    self.kept().keys.extend(keys);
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
    pub(crate) fn store_cache(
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
        let max_bytes = settings.write_limit(
            written_bytes(folder, identity),
            refused_bytes_of(folder, identity),
        )?;
        let keep = settings.keep()?.get();
        let orphan_age = settings.orphan_age()?;
        // Counted and built under one hold of the lock: refused bytes are never built.
        let content = {
            let kept = self.kept();
            let bytes = u64::try_from(kept.keys.len().saturating_mul(CONTENT_HASH_BYTES))
                .unwrap_or(u64::MAX);
            if bytes > max_bytes {
                // Kept: the next bound is twice it, so that the cache is never stuck. A size not
                // kept leaves the rule as it is, said by the refusal alone.
                drop(write_refused(folder, identity, bytes));
                return Err(GpuError::OutOfBounds {
                    what: past_bound(settings),
                });
            }
            kept.cache_bytes()
        };
        write_cache(folder, identity, &content, keep, orphan_age).map_err(|_| {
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

/// What a writing of the cache past its bound names: `gpu.pipeline_cache.max_bytes` when it is
/// set, else the rule, twice the last cache written or refused, at least
/// `gpu.pipeline_cache.first_bytes`.
fn past_bound(settings: &GpuPipelineCacheSettings) -> &'static str {
    if settings.max_bytes.is_some() {
        t3dd_base::joined_text!(
            "the cache of pipelines, past ",
            GpuPipelineCacheSettings::MAX_BYTES_NAME
        )
    } else {
        t3dd_base::joined_text!(
            "the cache of pipelines, past twice the last cache written or refused, at least ",
            GpuPipelineCacheSettings::FIRST_BYTES_NAME
        )
    }
}
