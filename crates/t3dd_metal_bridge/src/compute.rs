//! The pass of compute and its dispatches
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/042-gpu-suite-metal-pont-l1-frontiere-metal.md`
//! §14, lot `metal-pont-dessin`; F16g of the audit: P19, P45, P52, P68, P138, P139, P214).
//!
//! A pass of compute poses, at its start, the addresses the boundary owns (P138), then takes its
//! pipeline, its block of push data, and its dispatches, direct or indirect (the GPU reads the
//! three counts of groups at an address). A cut given while it is open stays in it: under Metal 4,
//! the barrier of the queue then the barrier of the encoder before the next dispatch; under Metal
//! 3, the wait for the fence of the queue then a barrier of memory
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/005-gpu-files-compteurs-coupures-de-sync.md`
//! §3.9), the dispatches before the cut keeping their overlap.

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{
    MTL4CommandBuffer, MTL4CommandEncoder, MTL4ComputeCommandEncoder, MTLBuffer, MTLCommandBuffer,
    MTLCommandEncoder, MTLComputeCommandEncoder, MTLSize,
};

use crate::BridgeError;
use crate::argument_table::{Binding, pose};
use crate::cut::PassKinds;
use crate::device::BridgeDevice;
use crate::draw::{
    ComputeWork, OpenWork, PosedCompute, indirect_arguments, on_either_encoder, push_fits,
};
use crate::encode::{NativeBatch, Parts, as_buffer};
use crate::memory::NativeObject;
use crate::table::NativeSlot;
use t3dd_gpu_words::GROUP_AXES;

/// The bytes of the arguments of one indirect dispatch: a word of 32 bits for the groups along
/// each axis (`MTLDispatchThreadgroupsIndirectArguments`).
pub const DISPATCH_ARGUMENTS_BYTES: u64 = (GROUP_AXES * size_of::<u32>()) as u64;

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
    // encoder; the buffer is the table of resources or one of the two blocks of zeros of the
    // device, resident from the opening and alive with it, or, for a block of push data, any live
    // buffer of the device with the use of a shader read, ready (so resident, P180), read in the
    // guard of the batch, the offset and the block inside it (checked by `bind`); the offset a
    // multiple of `upload_slice_alignment` (16 bytes), which every device of the floor meets:
    // Apple7 (DEC-241, question 4) asks 4, and leaves out the family Mac2, which asks 32 of a
    // constant buffer (P19); P68 — alive until the GPU is done (invariant 1); the shader reads
    // it as the form says, its contents the caller's.
    unsafe { encoder.setBuffer_offset_atIndex(Some(buffer), offset, binding.index()) };
}

/// The cut that holds back the dispatches, if one waits, written in the open pass of compute of
/// `native`.
fn write_dispatch_cut(native: &mut crate::encode::BatchNative) {
    if let Some(cut) = native.take_cut(PassKinds::COMPUTE) {
        let written = match (&native.compute, &native.parts) {
            (Some(ComputeEncoder::Metal4(encoder)), _) => crate::cut::metal4_barriers_in_pass(
                ProtocolObject::from_ref(&**encoder),
                cut,
                PassKinds::COMPUTE,
            ),
            (Some(ComputeEncoder::Metal3(encoder)), Parts::Metal3 { fence, .. }) => {
                crate::cut::metal3_compute_cut_in_pass(encoder, fence)
            }
            _ => 0,
        };
        native.cut_written_in_pass(cut, PassKinds::COMPUTE);
        native.count_cut_messages(written);
    }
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
    /// Opens a pass of compute (F16g): the open pass of compute, if any, goes on as a new pass,
    /// taking the declaration armed for it, if any; any other pass ends first. The cut that holds
    /// back the dispatches is written at its start (P139); the boundary poses its addresses (P138).
    /// A pass without a declaration armed is not tested, the pass that goes on included. Refused,
    /// the declaration armed for it is let go with it. One encoder, a few messages.
    pub fn begin_compute(&mut self, device: &BridgeDevice) -> Result<(), BridgeError> {
        let opened = self.open_compute(device);
        if opened.is_err() {
            self.parts.native.declared.disarm();
        }
        opened
    }

    /// [`Self::begin_compute`], the declaration armed left to its caller on a refusal.
    fn open_compute(&mut self, device: &BridgeDevice) -> Result<(), BridgeError> {
        self.check(device)?;
        let native = &mut self.parts.native;
        if native.compute.is_some() {
            native.declared.pass_opened();
            return Ok(());
        }
        native.end_pass();
        let bindings = device.bind_table().pass_bindings();
        let made = native.open_encoder(PassKinds::COMPUTE, |parts, cut| match parts {
            Parts::Metal4 { buffer, tables, .. } => buffer.computeCommandEncoder().map(|encoder| {
                let written = crate::cut::Written::metal4(ProtocolObject::from_ref(&*encoder), cut);
                for (binding, _, address) in bindings {
                    pose(&tables.compute, binding, address);
                }
                encoder.setArgumentTable(Some(&tables.compute));
                (ComputeEncoder::Metal4(encoder), written)
            }),
            Parts::Metal3 {
                buffer: Some(buffer),
                fence,
                ..
            } => buffer.computeCommandEncoder().map(|encoder| {
                let written = crate::cut::metal3_compute_opens(&encoder, fence, cut.is_some());
                for (binding, bound, _) in bindings {
                    metal3_bind(&encoder, binding, bound, 0);
                }
                (ComputeEncoder::Metal3(encoder), written)
            }),
            // Never: a command is encoded only in an open batch.
            Parts::Metal3 { buffer: None, .. } => None,
        })?;
        native.compute = Some(made);
        native.declared.pass_opened();
        native.work = OpenWork::Compute(ComputeWork {
            pipeline: None,
            push: t3dd_gpu_words::PUSH_DATA_HIGHEST_U32,
        });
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
        on_either_encoder!(&self.parts.native.compute, ComputeEncoder, encoder => {
            encoder.setComputePipelineState(&posed.native);
        });
        work.pipeline = Some(PosedCompute {
            group: size_of_group(posed.group_size),
            push_bytes: posed.push_bytes,
        });
        self.parts.native.work = OpenWork::Compute(work);
        Ok(())
    }

    /// The pipeline posed in the open pass of compute, its block of push data bound within its
    /// block (P45): refused outside a pass of compute or without a pipeline
    /// (`gpu.invalid_description`), and past the block (`gpu.out_of_bounds`).
    fn posed_compute(&self) -> Result<PosedCompute, BridgeError> {
        let OpenWork::Compute(ComputeWork {
            pipeline: Some(posed),
            push,
        }) = self.parts.native.work
        else {
            return Err(BridgeError::InvalidDescription);
        };
        push_fits(push, posed.push_bytes)?;
        Ok(posed)
    }

    /// [`Self::posed_compute`]; then the cut that holds back the dispatches, if one waits, written
    /// in the pass.
    fn ready_to_dispatch(&mut self) -> Result<PosedCompute, BridgeError> {
        let posed = self.posed_compute()?;
        write_dispatch_cut(&mut self.parts.native);
        Ok(posed)
    }

    /// Dispatches `groups` groups of the size of the posed pipeline in the open pass of compute
    /// (F16g; P45, P52): its pipeline posed, its push data within its block; a dispatch of no group
    /// does nothing, without a native call. A cut waiting is written first. One message.
    pub fn dispatch(&mut self, groups: [u32; GROUP_AXES]) -> Result<(), BridgeError> {
        if groups.contains(&0) {
            // Checked as a dispatch is, then nothing to run.
            return self.posed_compute().map(drop);
        }
        let posed = self.ready_to_dispatch()?;
        let grid = size_of_group(groups);
        on_either_encoder!(&self.parts.native.compute, ComputeEncoder, encoder => {
            encoder.dispatchThreadgroups_threadsPerThreadgroup(grid, posed.group);
        });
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
        let posed = self.posed_compute()?;
        let NativeBatch { parts, guard } = self;
        let native = &mut parts.native;
        let (read, address, at) = indirect_arguments(
            guard,
            device,
            &native.declared,
            args,
            offset,
            DISPATCH_ARGUMENTS_BYTES,
        )?;
        let buffer: &ProtocolObject<dyn MTLBuffer> = &as_buffer(&read)?.native.0;
        // The arguments checked, the cut waiting is written: a refused dispatch writes nothing.
        write_dispatch_cut(native);
        match native.compute.as_ref() {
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
                // SAFETY: P214, P52, P215, P68 — held as for the dispatch of Metal 4 just above,
                // by the same checks, the buffer and the offset given to Metal 3.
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
        }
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
