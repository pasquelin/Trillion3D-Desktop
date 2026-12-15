//! The tests of the plan of an image (`docs/design/render-graph.md` §3.13, §12), each named by
//! the fault it catches.

use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_base::test_support::name_key;
use t3dd_gpu::{ApiFamily, LoadAction, StoreAction, TextureFormat, TextureId};

use crate::compile::{CompileInput, CompiledRenderGraph, CutsMode, OrderMode, compile};
use crate::declare::{
    ContributionId, DeclaredTextureDesc, Extent, ImportedTexture, PassSetBuilder, ReadStage, Use,
};
use crate::error::RenderGraphError;
use crate::image::{ImagePlan, PassDecision, PlanSwitches, SkipReason};
use crate::nodes_tests::Flat;
use crate::record::{ImageFacts, PassContext, PassRecord, RecordFault, Stamp};
use crate::version::VersionCell;

/// Fixed (test): the images of a window of the test of the allocations.
const WINDOW: u64 = 100;

/// A pass whose stamp is the word it shares with its test.
struct Stamped(Arc<AtomicU64>);

impl PassRecord for Stamped {
    fn stamp(&self, _image: &ImageFacts) -> Stamp {
        Stamp(self.0.load(Ordering::Relaxed))
    }

    fn record(
        &self,
        _ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        Ok(())
    }
}

/// The view of an editor and its window: a depth and a lighting that serve only the view, the
/// view kept and exported, and a pass of the interface into the output of the window.
struct Scene {
    form: CompiledRenderGraph,
    camera: Arc<AtomicU64>,
    interface: Arc<AtomicU64>,
    output_version: VersionCell,
}

/// The positions of the passes of `Scene`, in the order of submission.
fn at(form: &CompiledRenderGraph, name: &str) -> usize {
    form.pass_names()
        .position(|pass| pass == name_key(name))
        .unwrap_or_else(|| panic!("{name} is in the form"))
}

/// The scene, its glow optional when `glow_optional`.
fn scene(glow_optional: bool) -> Result<Scene, RenderGraphError> {
    let camera = Arc::new(AtomicU64::new(1));
    let interface = Arc::new(AtomicU64::new(1));
    let output_version = VersionCell::new();
    let desc = DeclaredTextureDesc {
        extent: Extent::OutputScaled { permille: 1_000 },
        format: TextureFormat::Rgba16Float,
        mips: 1,
        layers: 1,
        samples: 1,
    };
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let depth = builder.texture(name_key("depth"), &desc);
    let lit = builder.texture(name_key("lit"), &desc);
    let view = builder.texture(name_key("view"), &desc);
    let glow = builder.texture(name_key("glow"), &desc);
    builder.export_texture(view, Use::Sampled(ReadStage::Fragment))?;
    let out = builder.import_texture(
        name_key("window"),
        ImportedTexture::Fixed {
            texture: TextureId::from_raw(t3dd_base::RawHandle::new(1, core::num::NonZeroU32::MIN)),
            version: output_version.clone(),
        },
        Use::Present,
        Use::Present,
    );
    let mut pass = builder.pass(name_key("depth_pass"));
    pass.depth(depth, LoadAction::Clear([1.0; 4]), StoreAction::Store, true);
    pass.record(Box::new(Stamped(Arc::clone(&camera))));
    let mut pass = builder.pass(name_key("lighting"));
    pass.sample(depth, ReadStage::Fragment, None);
    pass.color(lit, LoadAction::DontCare, StoreAction::Store);
    pass.splittable(8);
    pass.record(Box::new(Stamped(Arc::clone(&camera))));
    let mut pass = builder.pass(name_key("glow_make"));
    pass.sample(lit, ReadStage::Fragment, None);
    pass.color(glow, LoadAction::DontCare, StoreAction::Store);
    if glow_optional {
        pass.optional();
    }
    pass.record(Box::new(Stamped(Arc::clone(&camera))));
    let mut pass = builder.pass(name_key("view_pass"));
    pass.sample(lit, ReadStage::Fragment, None);
    pass.sample(glow, ReadStage::Fragment, None);
    pass.color(view, LoadAction::DontCare, StoreAction::Store);
    pass.keeps_output();
    pass.record(Box::new(Stamped(Arc::clone(&camera))));
    let mut pass = builder.pass(name_key("interface"));
    pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Box::new(Stamped(Arc::clone(&interface))));
    let form = compile(
        &[builder.finish()?],
        &CompileInput {
            api: ApiFamily::Metal,
            order: OrderMode::Declared,
            cuts: CutsMode::Precise,
            alias: true,
            arena: crate::policy::ArenaScope::Device,
            capacity: [8, 8],
            images_in_flight: 2,
            regions: 2,
            budget_bytes: u64::MAX,
            warn_permille: 250,
            limit_passes: 64,
            limit_resources: 64,
            max_units: 4,
            block_align: 256,
        },
        &Flat,
    )?;
    Ok(Scene {
        form,
        camera,
        interface,
        output_version,
    })
}

/// The switches of the tests: the skips and the kept tapes on.
const SWITCHES: PlanSwitches = PlanSwitches {
    skip_unchanged: true,
    kept: true,
    split: true,
};

/// The facts of the image `image`.
fn facts(image: u64) -> ImageFacts {
    ImageFacts {
        image,
        extent: [8, 8],
        region: 0,
        case: u32::try_from(image % 2).unwrap_or(0),
        layer: 0,
    }
}

/// Plans `image` with the kept tapes of `kept`, then keeps the tape of every pass recorded or
/// taken back, as the taking back of the list does.
fn run(plan: &mut ImagePlan, form: &CompiledRenderGraph, image: u64, kept: &mut Vec<bool>) {
    run_off(plan, form, image, kept, &[]);
}

/// `run`, the optional passes `off` switched off, by position.
fn run_off(
    plan: &mut ImagePlan,
    form: &CompiledRenderGraph,
    image: u64,
    kept: &mut Vec<bool>,
    off: &[core::sync::atomic::AtomicBool],
) {
    let facts = facts(image);
    kept.resize(usize::try_from(form.kept_places()).unwrap_or(0), false);
    plan.plan(
        form,
        &facts,
        SWITCHES,
        off,
        &mut |place| {
            kept.get_mut(usize::try_from(place).unwrap_or(usize::MAX))
                .is_some_and(core::mem::take)
        },
        &[],
    );
    for position in 0..form.passes.len() {
        if matches!(
            plan.decision(position),
            Some(PassDecision::Record | PassDecision::Reuse)
        ) && let Some(place) = ImagePlan::kept_place(form, position, &facts, 0)
            && let Some(slot) = kept.get_mut(usize::try_from(place).unwrap_or(usize::MAX))
        {
            *slot = true;
        }
    }
}

/// An image where nothing changed records nothing: the view and what serves only it are skipped,
/// the interface takes its kept tape back; and the plan allocates nothing over a window of
/// images. Fault seen failing: the versions of the import mixed with the number of the image,
/// every pass recorded again.
#[test]
fn still_image_records_nothing_and_allocates_nothing() -> Result<(), RenderGraphError> {
    let scene = scene(false)?;
    let mut plan = ImagePlan::new(&scene.form);
    let mut kept = Vec::new();
    run(&mut plan, &scene.form, 1, &mut kept);
    assert_eq!(
        plan.counts().recorded,
        5,
        "the first image records everything"
    );
    run(&mut plan, &scene.form, 2, &mut kept);
    run(&mut plan, &scene.form, 3, &mut kept);
    assert_eq!(plan.counts().recorded, 0, "a still image records nothing");
    assert!(plan.units().is_empty());
    let counted = allocation_counter::measure(|| {
        for image in 4..4 + WINDOW {
            plan.plan(
                &scene.form,
                &facts(image),
                SWITCHES,
                &[],
                &mut |_| true,
                &[],
            );
        }
    });
    assert_eq!(
        counted.count_total, 0,
        "the plan of an image allocates nothing"
    );
    Ok(())
}

/// A kept view, unchanged, submits none of its passes: neither the view nor the depth, the
/// lighting and the glow that serve only it. Fault seen failing: the backward pass left out, the
/// depth and the lighting recorded at every image.
#[test]
fn unchanged_view_submits_none_of_its_passes() -> Result<(), RenderGraphError> {
    let scene = scene(false)?;
    let mut plan = ImagePlan::new(&scene.form);
    let mut kept = Vec::new();
    for image in 1..=3 {
        scene.interface.store(image, Ordering::Relaxed);
        run(&mut plan, &scene.form, image, &mut kept);
    }
    for name in ["depth_pass", "lighting", "glow_make", "view_pass"] {
        assert!(
            matches!(
                plan.decision(at(&scene.form, name)),
                Some(PassDecision::Skip(_))
            ),
            "{name} is not submitted"
        );
    }
    assert_eq!(
        plan.decision(at(&scene.form, "interface")),
        Some(PassDecision::Record),
        "the interface that changed records"
    );
    Ok(())
}

/// A moved camera records the view again; the next still image skips it again. Fault seen
/// failing: a kept output skipped on its stamp alone, its new camera never drawn.
#[test]
fn kept_output_skips_its_passes() -> Result<(), RenderGraphError> {
    let scene = scene(false)?;
    let mut plan = ImagePlan::new(&scene.form);
    let mut kept = Vec::new();
    run(&mut plan, &scene.form, 1, &mut kept);
    run(&mut plan, &scene.form, 2, &mut kept);
    assert_eq!(
        plan.decision(at(&scene.form, "view_pass")),
        Some(PassDecision::Skip(SkipReason::Unchanged))
    );
    scene.camera.store(2, Ordering::Relaxed);
    run(&mut plan, &scene.form, 3, &mut kept);
    for name in ["depth_pass", "lighting", "view_pass"] {
        assert_eq!(
            plan.decision(at(&scene.form, name)),
            Some(PassDecision::Record),
            "{name} records the moved camera"
        );
    }
    run(&mut plan, &scene.form, 4, &mut kept);
    assert_eq!(
        plan.decision(at(&scene.form, "view_pass")),
        Some(PassDecision::Skip(SkipReason::Unchanged))
    );
    Ok(())
}

/// An optional pass switched off skips its group: the glow, and nothing else. Fault seen failing:
/// the switch read for the pass alone, its readers recording a texture never written.
#[test]
fn optional_pass_switched_off_skips_its_group() -> Result<(), RenderGraphError> {
    let scene = scene(true)?;
    let mut plan = ImagePlan::new(&scene.form);
    let glow = at(&scene.form, "glow_make");
    let off: Vec<core::sync::atomic::AtomicBool> = (0..scene.form.passes.len())
        .map(|position| core::sync::atomic::AtomicBool::new(position == glow))
        .collect();
    let facts = facts(1);
    plan.plan(&scene.form, &facts, SWITCHES, &off, &mut |_| false, &[]);
    assert_eq!(
        plan.decision(glow),
        Some(PassDecision::Skip(SkipReason::Optional))
    );
    assert_eq!(
        plan.decision(at(&scene.form, "view_pass")),
        Some(PassDecision::Skip(SkipReason::Optional)),
        "the view, which reads the glow, is in its group"
    );
    assert_eq!(
        plan.decision(at(&scene.form, "interface")),
        Some(PassDecision::Record)
    );
    Ok(())
}

/// An import whose producer is gone is counted; the pass that writes it is skipped, and records
/// again once the import is back, never taking back the tape it kept before the loss. Fault seen
/// failing: a pass that writes a lost import recorded with the object of a producer gone; on its
/// return, its tape kept before the loss taken back, the loss in none of its inputs.
#[test]
fn a_lost_import_from_another_process_is_counted_and_skips_its_writer()
-> Result<(), RenderGraphError> {
    let scene = scene(false)?;
    let mut plan = ImagePlan::new(&scene.form);
    let mut kept = Vec::new();
    let interface = at(&scene.form, "interface");
    run(&mut plan, &scene.form, 1, &mut kept);
    run(&mut plan, &scene.form, 2, &mut kept);
    assert_eq!(plan.decision(interface), Some(PassDecision::Reuse));
    scene.output_version.mark_lost();
    run(&mut plan, &scene.form, 3, &mut kept);
    assert_eq!(plan.counts().imports_lost, 1);
    assert_eq!(
        plan.decision(interface),
        Some(PassDecision::Skip(SkipReason::ImportLost))
    );
    scene.output_version.publish(0);
    run(&mut plan, &scene.form, 4, &mut kept);
    assert_eq!(plan.counts().imports_lost, 0);
    assert_eq!(
        plan.decision(interface),
        Some(PassDecision::Record),
        "back: recorded, the tape kept before the loss not taken back"
    );
    run(&mut plan, &scene.form, 5, &mut kept);
    assert_eq!(plan.decision(interface), Some(PassDecision::Reuse));
    Ok(())
}

/// A pass of items cut into units enters the plan once per unit, each with its own place of kept
/// tape and its own share of the items; cut the same and unchanged, it takes all its tapes back;
/// cut otherwise, it records again. Fault seen failing: the units of a pass sharing one place,
/// the tape of the first unit taken back for each.
#[test]
fn a_long_pass_is_cut_into_units_each_kept_apart() -> Result<(), RenderGraphError> {
    // The view not skipped when unchanged: what is planned is the lighting itself.
    const KEEP_ONLY: PlanSwitches = PlanSwitches {
        skip_unchanged: false,
        kept: true,
        split: true,
    };
    let scene = scene(false)?;
    let form = &scene.form;
    let lighting = at(form, "lighting");
    let position = u32::try_from(lighting).unwrap_or(u32::MAX);
    let places: Vec<u32> = (0..3)
        .filter_map(|unit| ImagePlan::kept_place(form, lighting, &facts(1), unit))
        .collect();
    assert_eq!(places.len(), 3);
    assert!(
        places[0] != places[1] && places[1] != places[2],
        "{places:?}"
    );
    let mut plan = ImagePlan::new(form);
    let mut counts = vec![1; form.passes.len()];
    if let Some(count) = counts.get_mut(lighting) {
        *count = 3;
    }
    plan.plan(form, &facts(1), KEEP_ONLY, &[], &mut |_| false, &counts);
    let units: Vec<(u32, u32, u32)> = plan
        .units()
        .iter()
        .map(|&word| ImagePlan::unit_of(word))
        .filter(|unit| unit.0 == position)
        .collect();
    assert_eq!(
        units,
        [(position, 0, 3), (position, 1, 3), (position, 2, 3)]
    );
    plan.plan(form, &facts(2), KEEP_ONLY, &[], &mut |_| true, &counts);
    assert_eq!(plan.decision(lighting), Some(PassDecision::Reuse));
    if let Some(count) = counts.get_mut(lighting) {
        *count = 2;
    }
    plan.plan(form, &facts(3), KEEP_ONLY, &[], &mut |_| true, &counts);
    assert_eq!(
        plan.decision(lighting),
        Some(PassDecision::Record),
        "cut otherwise, its kept tapes do not fit"
    );
    Ok(())
}

/// A pass that writes a texture of a case per image in flight keeps a tape per case: one recorded
/// for another stamp is never taken back, even when the case between had this stamp. Fault seen
/// failing: the inputs of the last image kept per pass, the tape of the case recorded two images
/// ago taken back for an input it never had.
#[test]
fn a_kept_tape_of_a_case_is_taken_back_only_for_its_own_inputs() -> Result<(), RenderGraphError> {
    let stamp = Arc::new(AtomicU64::new(1));
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = builder.import_texture(
        name_key("window"),
        ImportedTexture::Varying(vec![
            TextureId::from_raw(t3dd_base::RawHandle::new(1, core::num::NonZeroU32::MIN)),
            TextureId::from_raw(t3dd_base::RawHandle::new(2, core::num::NonZeroU32::MIN)),
        ]),
        Use::Undefined,
        Use::Present,
    );
    let mut pass = builder.pass(name_key("clear"));
    pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Box::new(Stamped(Arc::clone(&stamp))));
    let form = compile(
        &[builder.finish()?],
        &CompileInput {
            api: ApiFamily::Metal,
            order: OrderMode::Declared,
            cuts: CutsMode::Precise,
            alias: true,
            arena: crate::policy::ArenaScope::Device,
            capacity: [8, 8],
            images_in_flight: 2,
            regions: 2,
            budget_bytes: u64::MAX,
            warn_permille: 250,
            limit_passes: 64,
            limit_resources: 64,
            max_units: 4,
            block_align: 256,
        },
        &Flat,
    )?;
    let mut plan = ImagePlan::new(&form);
    let mut kept = Vec::new();
    run(&mut plan, &form, 0, &mut kept);
    stamp.store(2, Ordering::Relaxed);
    run(&mut plan, &form, 1, &mut kept);
    run(&mut plan, &form, 2, &mut kept);
    assert_eq!(
        plan.decision(0),
        Some(PassDecision::Record),
        "the tape of case 0 was recorded for the stamp 1"
    );
    run(&mut plan, &form, 3, &mut kept);
    assert_eq!(plan.decision(0), Some(PassDecision::Reuse));
    Ok(())
}

#[test]
fn every_decision_reads_back_from_its_byte() {
    for decision in [
        PassDecision::Record,
        PassDecision::Reuse,
        PassDecision::Skip(SkipReason::Unchanged),
        PassDecision::Skip(SkipReason::Optional),
        PassDecision::Skip(SkipReason::Unread),
    ] {
        assert_ne!(decision.byte(), PassDecision::NONE_BYTE);
        assert_eq!(PassDecision::of_byte(decision.byte()), Some(decision));
    }
    assert_eq!(PassDecision::of_byte(PassDecision::NONE_BYTE), None);
}

/// An optional pass that writes a lost import, switched off at the same image, forgets its kept
/// tapes all the same: switched on again once the import is back, it records. Fault seen
/// failing: the forgetting tied to the decision « import lost », which the switch of the optional
/// pass overrode, the tape kept before the loss taken back.
#[test]
fn a_switched_off_writer_of_a_lost_import_forgets_its_tapes() -> Result<(), RenderGraphError> {
    let version = VersionCell::new();
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = builder.import_texture(
        name_key("window"),
        ImportedTexture::Fixed {
            texture: TextureId::from_raw(t3dd_base::RawHandle::new(1, core::num::NonZeroU32::MIN)),
            version: version.clone(),
        },
        Use::Present,
        Use::Present,
    );
    let stamp = Arc::new(AtomicU64::new(1));
    let mut pass = builder.pass(name_key("base"));
    pass.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(Box::new(Stamped(Arc::clone(&stamp))));
    let mut pass = builder.pass(name_key("overlay"));
    pass.color(out, LoadAction::Load, StoreAction::Store);
    pass.optional();
    pass.record(Box::new(Stamped(Arc::clone(&stamp))));
    let form = compile(
        &[builder.finish()?],
        &CompileInput {
            api: ApiFamily::Metal,
            order: OrderMode::Declared,
            cuts: CutsMode::Precise,
            alias: true,
            arena: crate::policy::ArenaScope::Device,
            capacity: [8, 8],
            images_in_flight: 2,
            regions: 2,
            budget_bytes: u64::MAX,
            warn_permille: 250,
            limit_passes: 64,
            limit_resources: 64,
            max_units: 4,
            block_align: 256,
        },
        &Flat,
    )?;
    let overlay = at(&form, "overlay");
    let off: Vec<core::sync::atomic::AtomicBool> = (0..form.passes.len())
        .map(|_| core::sync::atomic::AtomicBool::new(false))
        .collect();
    let mut plan = ImagePlan::new(&form);
    let mut kept = Vec::new();
    run_off(&mut plan, &form, 1, &mut kept, &off);
    run_off(&mut plan, &form, 2, &mut kept, &off);
    assert_eq!(plan.decision(overlay), Some(PassDecision::Reuse));
    version.mark_lost();
    if let Some(flag) = off.get(overlay) {
        flag.store(true, Ordering::Relaxed);
    }
    run_off(&mut plan, &form, 3, &mut kept, &off);
    assert_eq!(
        plan.decision(overlay),
        Some(PassDecision::Skip(SkipReason::Optional))
    );
    version.publish(0);
    if let Some(flag) = off.get(overlay) {
        flag.store(false, Ordering::Relaxed);
    }
    run_off(&mut plan, &form, 4, &mut kept, &off);
    assert_eq!(
        plan.decision(overlay),
        Some(PassDecision::Record),
        "its tape kept before the loss forgotten"
    );
    Ok(())
}
