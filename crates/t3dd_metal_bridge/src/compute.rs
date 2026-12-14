//! The pass of compute and its dispatches (`docs/design/gpu.md` amendment 62 line 3 (e); F16g of
//! the audit: P19, P45, P52, P68, P138, P139, P214).
//!
//! A pass of compute poses, at its start, the addresses the boundary owns (P138), then takes its
//! pipeline, its block of push data, and its dispatches, direct or indirect (the GPU reads the
//! three counts of groups at an address). A cut given while it is open stays in it: under Metal 4,
//! the barrier of the queue then the barrier of the encoder before the next dispatch; under Metal
//! 3, the wait for the fence of the queue then a barrier of memory (amendment 5 line 1), the
//! dispatches before the cut keeping their overlap.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{
    MTL4CommandBuffer, MTL4CommandEncoder, MTL4ComputeCommandEncoder, MTLBuffer, MTLCommandBuffer,
    MTLCommandEncoder, MTLComputeCommandEncoder, MTLSize,
};

use crate::BridgeError;
use crate::argument_table::{Binding, pose};
use crate::cut::PassStages;
use crate::device::BridgeDevice;
use crate::draw::{ComputeWork, OpenWork, PosedCompute, indirect_arguments, push_fits};
use crate::encode::{NativeBatch, Parts};
use crate::memory::NativeObject;
use crate::table::NativeSlot;

/// Fixed (format): the bytes of the arguments of one indirect dispatch, three words of 32 bits (the
/// groups along each axis; `MTLDispatchThreadgroupsIndirectArguments`).
pub const DISPATCH_ARGUMENTS_BYTES: u64 = 3 * 4;

/// Fixed (structure): the axes of a group of threads and of a grid of groups.
pub const GROUP_AXES: usize = 3;

/// The pass of compute open in a batch.
#[derive(Debug)]
pub(crate) enum ComputeEncoder {
    Metal4(Retained<ProtocolObject<dyn MTL4ComputeCommandEncoder>>),
    Metal3(Retained<ProtocolObject<dyn MTLComputeCommandEncoder>>),
}

impl ComputeEncoder {
    pub(crate) fn end(self) {
        match self {
            Self::Metal4(encoder) => encoder.endEncoding(),
            Self::Metal3(encoder) => encoder.endEncoding(),
        }
    }
}

/// Binds `buffer` at `offset` at `binding` of the pass of compute `encoder` of Metal 3.
pub(crate) fn metal3_bind(
    encoder: &ProtocolObject<dyn MTLComputeCommandEncoder>,
    binding: Binding,
    buffer: &ProtocolObject<dyn MTLBuffer>,
    offset: usize,
) {
    // SAFETY: P138, P19 — the binding is one of the three of the form, below the 31 buffers of an
    // encoder; the buffer is the table of resources or the neutral buffer of the device, resident
    // from the opening and alive with it, or a ring read in the open guard of the batch, ready, so
    // resident (P180), the offset inside it (checked by `bind`); P68 — alive until the GPU is done
    // (invariant 1); the shader reads it as the form says, its contents the caller's.
    unsafe { encoder.setBuffer_offset_atIndex(Some(buffer), offset, binding.index()) };
}

/// The size of a group of `group` as Metal takes it.
fn size_of_group(group: [u32; GROUP_AXES]) -> MTLSize {
    MTLSize {
        width: group[0] as usize,
        height: group[1] as usize,
        depth: group[2] as usize,
    }
}

impl NativeBatch {
    /// Opens a pass of compute (F16g): the open pass of compute, if any, goes on; any other pass
    /// ends first. The cut that holds back the dispatches is written at its start (P139); the
    /// boundary poses its addresses (P138). One encoder, a few messages.
    pub fn begin_compute(&mut self, device: &BridgeDevice) -> Result<(), BridgeError> {
        self.check(device)?;
        let native = &mut self.parts.native;
        if native.compute.is_some() {
            return Ok(());
        }
        native.end_pass();
        let refused = native.refusal_injected();
        let cut = native.take_cut(PassStages::COMPUTE);
        let bind = device.bind_table();
        let resources = bind.cases_buffer();
        let samplers = bind.samplers_stand_in();
        // Given to be released later: a pool where a command makes an encoder (P181).
        let made = crate::autorelease::per_call(|| match &native.parts {
            _ if refused => None,
            Parts::Metal4 { buffer, tables, .. } => buffer.computeCommandEncoder().map(|encoder| {
                let written = cut.map_or(0, |cut| {
                    crate::cut::metal4_barrier(ProtocolObject::from_ref(&*encoder), cut)
                });
                let table = &tables.compute;
                pose(table, Binding::Resources, resources.gpuAddress());
                pose(table, Binding::Samplers, samplers.gpuAddress());
                pose(table, Binding::Push, samplers.gpuAddress());
                encoder.setArgumentTable(Some(table));
                (ComputeEncoder::Metal4(encoder), written)
            }),
            Parts::Metal3 {
                buffer: Some(buffer),
                fence,
                ..
            } => buffer.computeCommandEncoder().map(|encoder| {
                let written =
                    cut.map_or(0, |_| crate::cut::metal3_compute_consumes(&encoder, fence));
                for (binding, bound) in [
                    (Binding::Resources, resources),
                    (Binding::Samplers, samplers),
                    (Binding::Push, samplers),
                ] {
                    metal3_bind(&encoder, binding, bound, 0);
                }
                (ComputeEncoder::Metal3(encoder), written)
            }),
            // Never: a command is encoded only in an open batch.
            Parts::Metal3 { buffer: None, .. } => None,
        });
        let Some((made, written)) = made else {
            native.put_back_cut(cut);
            return Err(BridgeError::NativeRefused);
        };
        native.count_cut_messages(written);
        native.pass_opened(cut.is_some());
        native.compute = Some(made);
        native.work = OpenWork::Compute(ComputeWork::default());
        Ok(())
    }

    /// Poses the compute pipeline `pipeline` in the open pass of compute (F16b; P44): a live
    /// compute pipeline of this device (`gpu.usage_mismatch`); outside a pass of compute,
    /// `gpu.invalid_description`. One read of the table, one message.
    pub fn set_compute_pipeline(
        &mut self,
        device: &BridgeDevice,
        pipeline: NativeSlot,
    ) -> Result<(), BridgeError> {
        self.check(device)?;
        let OpenWork::Compute(mut work) = self.parts.native.work else {
            return Err(BridgeError::InvalidDescription);
        };
        let read = device.table().read(&self.guard, pipeline)?;
        let NativeObject::ComputePipeline(posed) = &*read else {
            return Err(BridgeError::UsageMismatch);
        };
        match &self.parts.native.compute {
            Some(ComputeEncoder::Metal4(encoder)) => encoder.setComputePipelineState(&posed.native),
            Some(ComputeEncoder::Metal3(encoder)) => encoder.setComputePipelineState(&posed.native),
            None => return Err(BridgeError::InvalidDescription),
        }
        work.pipeline = Some(PosedCompute {
            group: size_of_group(posed.group_size),
            push_bytes: posed.push_bytes,
        });
        self.parts.native.work = OpenWork::Compute(work);
        Ok(())
    }

    /// The pipeline posed in the open pass of compute, its block of push data within its block
    /// (P45); then the cut that holds back the dispatches, if one waits, written in the pass.
    fn ready_to_dispatch(&mut self) -> Result<PosedCompute, BridgeError> {
        let native = &mut self.parts.native;
        let OpenWork::Compute(ComputeWork {
            pipeline: Some(posed),
            push,
        }) = native.work
        else {
            return Err(BridgeError::InvalidDescription);
        };
        push_fits(push, posed.push_bytes)?;
        if let Some(cut) = native.take_cut(PassStages::COMPUTE) {
            let written = match (&native.compute, &native.parts) {
                (Some(ComputeEncoder::Metal4(encoder)), _) => crate::cut::metal4_barriers_in_pass(
                    ProtocolObject::from_ref(&**encoder),
                    cut,
                    PassStages::COMPUTE,
                ),
                (Some(ComputeEncoder::Metal3(encoder)), Parts::Metal3 { fence, .. }) => {
                    crate::cut::metal3_compute_consumes(encoder, fence)
                }
                _ => 0,
            };
            native.count_cut_messages(written);
        }
        Ok(posed)
    }

    /// Dispatches `groups` groups of the size of the posed pipeline in the open pass of compute
    /// (F16g; P45, P52): its pipeline posed, its push data within its block; a dispatch of no group
    /// does nothing, without a native call. A cut waiting is written first. One message.
    pub fn dispatch(&mut self, groups: [u32; GROUP_AXES]) -> Result<(), BridgeError> {
        if groups.contains(&0) {
            // Checked as a dispatch is, then nothing to run.
            let OpenWork::Compute(ComputeWork {
                pipeline: Some(posed),
                push,
            }) = self.parts.native.work
            else {
                return Err(BridgeError::InvalidDescription);
            };
            return push_fits(push, posed.push_bytes);
        }
        let posed = self.ready_to_dispatch()?;
        let grid = size_of_group(groups);
        match &self.parts.native.compute {
            Some(ComputeEncoder::Metal4(encoder)) => {
                encoder.dispatchThreadgroups_threadsPerThreadgroup(grid, posed.group);
            }
            Some(ComputeEncoder::Metal3(encoder)) => {
                encoder.dispatchThreadgroups_threadsPerThreadgroup(grid, posed.group);
            }
            None => return Err(BridgeError::InvalidDescription),
        }
        Ok(())
    }

    /// Dispatches the groups whose three counts the GPU reads at `offset` of the buffer `args`
    /// (F16g; P52, P214): in the open pass of compute, as [`Self::dispatch`]; the buffer a live
    /// buffer of this device, ready, with the use `INDIRECT`, the offset aligned on four bytes and
    /// the twelve bytes inside the buffer (`gpu.usage_mismatch`, `gpu.out_of_bounds`). The counts
    /// the GPU wrote are the card's (P215). One read of the table, one message.
    pub fn dispatch_indirect(
        &mut self,
        device: &BridgeDevice,
        args: NativeSlot,
        offset: u64,
    ) -> Result<(), BridgeError> {
        self.check(device)?;
        let posed = self.ready_to_dispatch()?;
        let compute = self.parts.native.compute.as_ref();
        indirect_arguments(
            self,
            device,
            args,
            offset,
            DISPATCH_ARGUMENTS_BYTES,
            |buffer, address, at| match compute {
                Some(ComputeEncoder::Metal4(encoder)) => {
                    // SAFETY: P214 — the address is that of a live buffer of this device, ready
                    // (resident), with the use `INDIRECT`, aligned on 4, its twelve bytes inside the
                    // buffer (checked by `indirect_arguments`); P52 — the size of a group is the
                    // pipeline's, checked against the device and the pipeline at its making; the
                    // counts the GPU wrote are the card's (P215); P68 — read live in the open guard.
                    unsafe {
                        encoder.dispatchThreadgroupsWithIndirectBuffer_threadsPerThreadgroup(
                            address,
                            posed.group,
                        );
                    }
                    Ok(())
                }
                Some(ComputeEncoder::Metal3(encoder)) => {
                    // SAFETY: P214, P52, P215, P68 — held as for the dispatch of Metal 4 just
                    // above, by the same checks, the buffer and the offset given to Metal 3.
                    unsafe {
                        encoder
                            .dispatchThreadgroupsWithIndirectBuffer_indirectBufferOffset_threadsPerThreadgroup(
                                buffer,
                                at,
                                posed.group,
                            );
                    }
                    Ok(())
                }
                None => Err(BridgeError::InvalidDescription),
            },
        )?
    }

    /// Ends the open pass of compute: its encoder ended (under Metal 3, updating the fence of the
    /// queue, P139). Nothing outside a pass of compute.
    pub fn end_compute(&mut self) {
        let native = &mut self.parts.native;
        if native.compute.is_some() {
            native.end_pass();
        }
    }
}
