//! The three addresses a shader reads, posed by the boundary at each pass of render or of compute
//! (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/003-gpu-table-des-chemins-dec-142-dec-14.md` §3.7; P19, P138 of the audit, P179 held by the mark P173; `docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md`
//! lines 3 (c) and 10 (a)).
//!
//! A shader of the engine sees three buffers, at three bindings fixed by the form of the shaders:
//! the buffer of the identifiers of the resources (the table of resources of the boundary), the
//! buffer of the identifiers of the samplers (the table of samplers), and the block of its push
//! data, a range of an upload ring. Nothing else is bound, per resource or per
//! draw.
//!
//! - **Metal 4**: one argument table per kind of encoder (render, compute), made with the native
//!   parts of a batch, off the image, and kept by them from batch to batch: it moves between
//!   threads with them, under the mark P173. The pass sets its table once, at its start, after
//!   posing the two addresses of the boundary in it (P138); the address of the push data is posed
//!   again before a draw or a dispatch that has some: Metal takes a snapshot of the table at each
//!   draw, dispatch or execution (page `setArgumentTable(_:stages:)`, read on 2026-12-14), so one
//!   table serves every draw of the pass. The table is made without initialized bindings: the
//!   boundary poses the two addresses before any command reads them, and a draw without push data
//!   reads the address of the last block posed, or the neutral buffer posed at the start.
//! - **Metal 3**: the same three buffers, bound on the encoder at the same indices (the table of
//!   resources is an argument buffer of the second tier of the same form, the floor of the
//!   systems). The push data is bound by its address in the upload ring, as under Metal 4, never
//!   copied inline: the boundary never reads on the processor bytes a recorder may still write
//!   (`docs/specs/P2-fenetre-carte-graphique-et-affichage/010-carte-graphique/001-gpu-sommaire-et-validation.md` line 4).

use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2_metal::{MTL4ArgumentTable, MTL4ArgumentTableDescriptor, MTLDevice};

use crate::BridgeError;
use crate::keep_forever;

/// Fixed (format): the binding of the buffer of the identifiers of the resources, in every shader of
/// the engine (`[[buffer(0)]]`): the form of the shaders, never a setting.
const RESOURCES_BINDING: usize = 0;

/// Fixed (format): the binding of the buffer of the identifiers of the samplers (`[[buffer(1)]]`).
const SAMPLERS_BINDING: usize = 1;

/// Fixed (format): the binding of the block of push data (`[[buffer(2)]]`).
const PUSH_BINDING: usize = 2;

/// Fixed (format): the bindings of a table: the three above, its `maxBufferBindCount` (at most 31,
/// page `maxBufferBindCount`, read on 2026-12-14).
const BINDINGS: usize = 3;

const _: () =
    assert!(RESOURCES_BINDING < BINDINGS && SAMPLERS_BINDING < BINDINGS && PUSH_BINDING < BINDINGS);

/// Fixed (structure): the argument tables of a set of parts: for render, for compute.
pub(crate) const ARGUMENT_TABLES: usize = 2;

/// The two argument tables of the native parts of a batch of Metal 4: not `Send` by themselves
/// (P179), moved with their parts under the mark P173.
#[derive(Debug)]
pub(crate) struct ArgumentTables {
    /// For the passes of render.
    pub(crate) render: Retained<ProtocolObject<dyn MTL4ArgumentTable>>,
    /// For the passes of compute.
    pub(crate) compute: Retained<ProtocolObject<dyn MTL4ArgumentTable>>,
}

impl ArgumentTables {
    /// The two tables, of three bindings of buffers each, made off the image with the parts of a
    /// pool (`gpu.native_refused` if Metal makes none).
    pub(crate) fn new(device: &ProtocolObject<dyn MTLDevice>) -> Result<Self, BridgeError> {
        let descriptor = MTL4ArgumentTableDescriptor::new();
        descriptor.setMaxBufferBindCount(BINDINGS);
        let make = || {
            device
                .newArgumentTableWithDescriptor_error(&descriptor)
                .map_err(|_| BridgeError::NativeRefused)
        };
        Ok(Self {
            render: make()?,
            compute: make()?,
        })
    }

    /// The same tables, held a second time: one count more of each, no message.
    pub(crate) fn retained_again(&self) -> Self {
        Self {
            render: Retained::clone(&self.render),
            compute: Retained::clone(&self.compute),
        }
    }

    /// Keeps both until the end of the process, with the commands that may have read them (P4).
    /// The objects kept.
    pub(crate) fn keep(&self) -> usize {
        let tables: [_; ARGUMENT_TABLES] = [&self.render, &self.compute];
        for table in tables {
            keep_forever(table);
        }
        tables.len()
    }
}

/// Poses `address` at `binding` of `table`, one of the three bindings of the form.
pub(crate) fn pose(table: &ProtocolObject<dyn MTL4ArgumentTable>, binding: Binding, address: u64) {
    // SAFETY: P138 — the binding is one of the three of the form, below the `maxBufferBindCount`
    // the table was made with (`BINDINGS`, checked when the crate compiles); the address is the
    // address on the GPU of a buffer resident on this device: one of the two tables or the
    // block of zeros, in the residency set of the device from its opening, or a range of a
    // buffer of the device with the use of a shader read, read in the open guard of the batch,
    // ready, so resident (P180), inside its buffer (P19,
    // checked by the caller); P179 — the table is used by the one thread that holds its parts
    // (mark P173).
    unsafe { table.setAddress_atIndex(address, binding.index()) };
}

/// One of the three bindings of the form.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Binding {
    /// The buffer of the identifiers of the resources.
    Resources,
    /// The buffer of the identifiers of the samplers.
    Samplers,
    /// The block of push data.
    Push,
}

impl Binding {
    /// Its index, in the tables of Metal 4 and on the encoders of Metal 3.
    pub(crate) const fn index(self) -> usize {
        match self {
            Self::Resources => RESOURCES_BINDING,
            Self::Samplers => SAMPLERS_BINDING,
            Self::Push => PUSH_BINDING,
        }
    }
}
