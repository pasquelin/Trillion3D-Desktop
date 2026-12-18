//! The aids the tests of the crate share: the passes and the footprints of the tests, the
//! descriptions of their textures, their passes of one use, the account of their objects, the
//! thread and the slots of their graphs. Built for the tests alone.

use t3dd_base::test_support::name_key;
use t3dd_gpu::{LoadAction, StoreAction, TextureFormat};
use t3dd_tasks::{AttachedRole, AttachedThread, BoundGraph, CoreOccupancy, GraphSlot, Scheduler};

use crate::compile::{CompiledRenderGraph, Footprint, FootprintSource, ResourceShape};
use crate::declare::{
    DeclaredResource, DeclaredTexture, DeclaredTextureDesc, Extent, PassSet, PassSetBuilder,
    ReadStage, UseToken,
};
use crate::image::PlanSwitches;
use crate::record::{PassContext, PassRecord, RecordFault};

/// Fixed (test): every switch of the image on: the skips, the kept tapes, the cut of long passes.
pub(crate) const SWITCHES: PlanSwitches = PlanSwitches {
    skip_unchanged: true,
    kept: true,
    split: true,
};

/// Fixed (test): the switches of an image whose every pass records at each image: no kept tape.
pub(crate) const WITHOUT_KEPT: PlanSwitches = PlanSwitches {
    kept: false,
    ..SWITCHES
};

/// A pass that records nothing.
pub(crate) struct Nothing;

impl PassRecord for Nothing {
    fn record(
        &self,
        _ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        Ok(())
    }
}

/// Every resource a kibibyte.
pub(crate) struct Flat;

impl FootprintSource for Flat {
    fn footprint(&self, _shape: &ResourceShape) -> Footprint {
        Footprint {
            bytes: 1_024,
            align: 256,
        }
    }
}

/// The bytes of the texels of `shape`, every level counted at full size; those of a buffer as
/// they are.
pub(crate) fn texel_bytes(shape: &ResourceShape) -> u64 {
    match *shape {
        ResourceShape::Texture {
            extent,
            mips,
            layers,
            samples,
            format,
            ..
        } => {
            u64::from(extent[0])
                * u64::from(extent[1])
                * u64::from(mips)
                * u64::from(layers)
                * u64::from(samples)
                * format.texel_bytes()
        }
        ResourceShape::Buffer { bytes } => bytes,
    }
}

/// A texture of `format`, one level, of `permille` of the output's extent.
pub(crate) fn scaled(format: TextureFormat, permille: u32) -> DeclaredTextureDesc {
    DeclaredTextureDesc {
        extent: Extent::OutputScaled { permille },
        format,
        mips: 1,
        layers: 1,
        samples: 1,
    }
}

/// A texture of `format` of the output's extent, one level.
pub(crate) fn whole(format: TextureFormat) -> DeclaredTextureDesc {
    scaled(format, 1_000)
}

/// The position of the pass `name` in `form`.
#[track_caller]
pub(crate) fn position(form: &CompiledRenderGraph, name: &str) -> usize {
    match form.pass_names().position(|pass| pass == name_key(name)) {
        Some(position) => position,
        None => panic!("the pass {name} is in the form"),
    }
}

/// The account of the objects the tests make.
#[track_caller]
pub(crate) fn test_account() -> t3dd_alloc::MemoryAccount {
    match t3dd_alloc::declare_account("render_graph.tests") {
        Ok(account) => account,
        Err(error) => panic!("an account: {error:?}"),
    }
}

/// The name `text` of an object the tests make.
#[track_caller]
pub(crate) fn test_name(text: &str) -> t3dd_collections::NameId {
    match t3dd_collections::intern(text) {
        Ok(name) => name,
        Err(error) => panic!("a name: {error:?}"),
    }
}

/// The contribution `builder` declared, refused by none of its rules.
#[track_caller]
pub(crate) fn declared(builder: PassSetBuilder) -> PassSet {
    match builder.finish() {
        Ok(set) => set,
        Err(error) => panic!("declared: {error}"),
    }
}

/// A clear of `target` by the pass `name`, recorded by `record`: the token of its use.
pub(crate) fn clear_pass(
    builder: &mut PassSetBuilder,
    name: &str,
    target: DeclaredTexture,
    record: Box<dyn PassRecord>,
) -> UseToken {
    let mut pass = builder.pass(name_key(name));
    let token = pass
        .color(target, LoadAction::Clear([0.0; 4]), StoreAction::Store)
        .token();
    pass.record(record);
    token
}

/// A copy of `from` into `to` by the pass `name`, recorded by `record`.
pub(crate) fn copy_pass(
    builder: &mut PassSetBuilder,
    name: &str,
    from: DeclaredTexture,
    to: DeclaredTexture,
    record: Box<dyn PassRecord>,
) {
    let mut pass = builder.pass(name_key(name));
    pass.copy_from(DeclaredResource::Texture(from));
    pass.copy_to(DeclaredResource::Texture(to));
    pass.record(record);
}

/// The pass `name` that samples `from` in its fragments and paints `to`, cleared first,
/// recording nothing.
pub(crate) fn blit_pass(
    builder: &mut PassSetBuilder,
    name: &str,
    from: DeclaredTexture,
    to: DeclaredTexture,
) {
    let mut pass = builder.pass(name_key(name));
    pass.sample(from, ReadStage::Fragment, None);
    pass.color(to, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Box::new(Nothing));
}

/// The thread of the test, a participant of `scheduler`.
#[track_caller]
pub(crate) fn attach(scheduler: &Scheduler) -> AttachedThread {
    match scheduler
        .attach_current_thread(AttachedRole::Participant("test"), CoreOccupancy::Sleeping)
    {
        Ok(me) => me,
        Err(error) => panic!("attached: {error}"),
    }
}

/// A slot of a graph of `scheduler`, empty.
#[track_caller]
pub(crate) fn reserve(scheduler: &Scheduler) -> GraphSlot {
    match scheduler.reserve_graph_slot() {
        Ok(slot) => slot,
        Err(error) => panic!("a slot: {error}"),
    }
}

/// Installs `graph` on `scheduler` at a slot of its own: the slot.
#[track_caller]
pub(crate) fn install(scheduler: &Scheduler, graph: BoundGraph) -> GraphSlot {
    let slot = reserve(scheduler);
    install_at(scheduler, slot, graph);
    slot
}

/// Installs `graph` on `scheduler` at `slot`, empty.
#[track_caller]
pub(crate) fn install_at(scheduler: &Scheduler, slot: GraphSlot, graph: BoundGraph) {
    if let Err(refused) = scheduler.install_graph(slot, graph) {
        panic!("installed: {}", refused.error);
    }
}
