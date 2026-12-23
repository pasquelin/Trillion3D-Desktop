//! The cases of the two tables: taken from the queue of free cases of their table of handles,
//! written by the realization straight into the table the GPU reads, given back only after
//! their retirement passed the counters (the realization writes the neutral value of the sort
//! of the view first). A case is never moved, a table never copied, never grown. The upload ring takes
//! two cases per region of its own at the opening and keeps them for the life of the device
//! (`memory/upload_ring.rs`): a view of a region is never a [`ViewId`] of this table.
//!
//! What a creation pays, off the frame: one pop of a lock-free queue, one indirect call (the
//! realization writes one descriptor), the store of the case's word. A view of a buffer asks
//! one more indirect call, the readiness of its buffer. A sampler pays first a lock that no
//! destruction and no image takes, and a walk of the samplers held.

use t3dd_base::sync::MutexThroughPoison;

use crate::backend::objects::CreateRequest;
use crate::binding::{SamplerDesc, SamplerId, ViewDesc, ViewId, ViewResource};
use crate::device::GpuDevice;
use crate::model::error::GpuError;
use crate::model::handles::{BindIndex, SamplerIndex};
use crate::retire::{ViewInfo, retired_of};

impl GpuDevice {
    /// Makes a view of `view.resource` in a free case of the resource table: the index a
    /// shader reads. The view keeps its resource alive until it is released. A view of a
    /// texture that awaits its residency reserves its case, which holds the neutral texture
    /// until the service point that makes it resident. Off the frame.
    ///
    /// # Errors
    ///
    /// `gpu.table_full` when every case is taken (`gpu.table.resource_slots`);
    /// `gpu.not_resident_yet` for a view of a buffer whose `buffer_state` is
    /// `AwaitingResidency`, nothing taken (make it again once it says `Ready`, an image
    /// later); `gpu.stale_handle`, `gpu.use_after_destroy` for a resource gone or retiring;
    /// `gpu.usage_mismatch`: what the realization refused.
    pub fn create_view(&self, view: &ViewDesc) -> Result<ViewId, GpuError> {
        let objects = &self.objects;
        let backend = self.backend_ref();
        if let ViewResource::Buffer(buffer) = view.resource {
            let (_, native) = objects.buffers.live(buffer.raw(), "buffer")?;
            if !backend.is_ready(native) {
                return Err(GpuError::NotResidentYet);
            }
        }
        let case = objects.views.take()?;
        // The dependant is taken before anything native is made: one compare-exchange that
        // holds only on the live resource of this generation, so that a view never names a
        // resource being destroyed, nor the next occupant of its slot.
        let taken = match view.resource {
            ViewResource::Buffer(buffer) => objects.buffers.take_dependant(buffer.raw(), "buffer"),
            ViewResource::Texture(texture) => {
                objects.textures.take_dependant(texture.raw(), "texture")
            }
        };
        let native = match taken {
            Ok((_, native)) => native,
            Err(error) => {
                objects.views.put_back(case);
                return Err(error);
            }
        };
        match backend.create(&CreateRequest::View {
            desc: view,
            resource: native,
            case: BindIndex(case),
        }) {
            Ok(made) => {
                let handle = objects.views.publish(
                    case,
                    made,
                    ViewInfo {
                        resource: view.resource,
                    },
                );
                Ok(ViewId::from_raw(handle))
            }
            Err(error) => {
                let (kind, held) = retired_of(view.resource);
                objects.dependant_left(kind, held);
                objects.views.put_back(case);
                Err(error)
            }
        }
    }

    /// A sampler of `desc`: the live one of an equal description, one more use taken on it, or a
    /// new one in a free case of the sampler table. Each call is one use, given back by one
    /// `destroy`; the case comes back after the last one, once every queue passed it. A
    /// description whose sampler retires takes a new case. Off the frame: one creation of a
    /// sampler at a time, and an equal description allocates nothing.
    ///
    /// # Errors
    ///
    /// `gpu.table_full` when every case is taken (`gpu.table.sampler_slots`); what the
    /// realization refused.
    pub fn create_sampler(&self, desc: &SamplerDesc) -> Result<SamplerId, GpuError> {
        let objects = &self.objects;
        let _one_at_a_time = objects.sampler_creation.locked();
        if let Some(handle) = objects.samplers.share(desc, "sampler") {
            return Ok(SamplerId::from_raw(handle));
        }
        let case = objects.samplers.take()?;
        match self.backend_ref().create(&CreateRequest::Sampler {
            desc,
            case: SamplerIndex(case),
        }) {
            Ok(made) => {
                let handle = objects.samplers.publish(case, made, *desc);
                Ok(SamplerId::from_raw(handle))
            }
            Err(error) => {
                objects.samplers.put_back(case);
                Err(error)
            }
        }
    }
}
