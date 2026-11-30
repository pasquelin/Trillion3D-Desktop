//! The cases of the two tables: taken from the queue of free cases of their table of handles,
//! written by the realization straight into the table the GPU reads, given back only after
//! their retirement passed the counters (the realization writes the neutral value of the sort
//! of the view first). A case is never moved, a table never copied, never grown.
//!
//! What a creation pays, off the frame: one pop of a lock-free queue, one indirect call (the
//! realization writes one descriptor), the store of the case's word. A view of a buffer asks
//! one more indirect call, the readiness of its buffer.

use crate::backend::objects::CreateRequest;
use crate::binding::{SamplerDesc, ViewDesc, ViewResource};
use crate::device::GpuDevice;
use crate::model::error::GpuError;
use crate::model::handles::{BindIndex, SamplerIndex};
use crate::retire::ViewInfo;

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
    pub fn create_view(&self, view: &ViewDesc) -> Result<BindIndex, GpuError> {
        let objects = &self.objects;
        let backend = self.backend_ref();
        let (resource, slots) = match view.resource {
            ViewResource::Buffer(buffer) => {
                let (index, native) = objects.buffers.live(buffer.raw(), "buffer")?;
                if !backend.is_ready(native) {
                    return Err(GpuError::NotResidentYet);
                }
                ((index, native), &objects.buffers)
            }
            ViewResource::Texture(texture) => (
                objects.textures.live(texture.raw(), "texture")?,
                &objects.textures,
            ),
        };
        let (index, native) = resource;
        let case = objects.views.take()?;
        slots.add_dependant(index);
        match backend.create(&CreateRequest::View {
            desc: view,
            resource: native,
            case: BindIndex(case),
        }) {
            Ok(made) => {
                objects.views.publish(
                    case,
                    made,
                    ViewInfo {
                        resource: view.resource,
                    },
                );
                Ok(BindIndex(case))
            }
            Err(error) => {
                let held = match view.resource {
                    ViewResource::Buffer(buffer) => buffer.raw(),
                    ViewResource::Texture(texture) => texture.raw(),
                };
                slots.drop_dependant(held);
                objects.views.put_back(case);
                Err(error)
            }
        }
    }

    /// Makes a sampler of `desc` in a free case of the sampler table. Off the frame.
    ///
    /// # Errors
    ///
    /// `gpu.table_full` when every case is taken (`gpu.table.sampler_slots`); what the
    /// realization refused.
    pub fn create_sampler(&self, desc: &SamplerDesc) -> Result<SamplerIndex, GpuError> {
        let objects = &self.objects;
        let case = objects.samplers.take()?;
        match self.backend_ref().create(&CreateRequest::Sampler {
            desc,
            case: SamplerIndex(case),
        }) {
            Ok(made) => {
                objects.samplers.publish(case, made, *desc);
                Ok(SamplerIndex(case))
            }
            Err(error) => {
                objects.samplers.put_back(case);
                Err(error)
            }
        }
    }
}
