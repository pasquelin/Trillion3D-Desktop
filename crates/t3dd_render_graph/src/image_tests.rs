//! The tests of the plan of an image (`docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/004-empreintes-et-bandes-gardees.md` §3.13, §12), each named by
//! the fault it catches.

use core::sync::atomic::{AtomicU64, Ordering};
use std::sync::Arc;

use t3dd_base::test_support::{allocations_of, handle_at, name_key};
use t3dd_gpu::{ApiFamily, LoadAction, StoreAction, TextureFormat, TextureId};

use crate::compile::{CompileInput, CompiledRenderGraph, CutsMode, OrderMode, compile};
use crate::current::{CurrentTexture, FirstEntry, TextureCell};
use crate::declare::{
    ContributionId, DeclaredTexture, ImportedTexture, PassSetBuilder, ReadStage, Use,
};
use crate::error::RenderGraphError;
use crate::image::{ImagePlan, PassDecision, PlanSwitches, SkipReason};
use crate::record::{ImageFacts, PassContext, PassRecord, RecordFault, Stamp};
use crate::test_kit::{
    Flat, SWITCHES, ShownWindow, blit_pass, clear_pass, copy_pass, named_texture, position, whole,
};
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

/// The input of a small graph of the tests on `api`: in the declared order, the cuts precise,
/// aliased, in the arena of the device, two images in flight, a capacity of 8 by 8 and caps of 64
/// passes and resources.
pub(crate) fn small_input(api: ApiFamily) -> CompileInput {
    CompileInput {
        api,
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
    }
}

/// The window of the tests imported into `builder`, the one texture read through the cell
/// `version`, entering and leaving presented.
fn presented_window(builder: &mut PassSetBuilder, version: VersionCell) -> DeclaredTexture {
    builder.import_texture(
        name_key("window"),
        ImportedTexture::Fixed {
            texture: TextureId::from_raw(handle_at(1)),
            version,
        },
        Use::Present,
        Use::Present,
    )
}

/// The scene, its glow optional when `glow_optional`.
fn scene(glow_optional: bool) -> Result<Scene, RenderGraphError> {
    let camera = Arc::new(AtomicU64::new(1));
    let interface = Arc::new(AtomicU64::new(1));
    let output_version = VersionCell::new();
    let desc = whole(TextureFormat::Rgba16Float);
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let depth = builder.texture(name_key("depth"), &desc);
    let lit = builder.texture(name_key("lit"), &desc);
    let view = builder.texture(name_key("view"), &desc);
    let glow = builder.texture(name_key("glow"), &desc);
    builder.export_texture(view, Use::Sampled(ReadStage::Fragment))?;
    let out = presented_window(&mut builder, output_version.clone());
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
    clear_pass(
        &mut builder,
        "interface",
        out,
        Box::new(Stamped(Arc::clone(&interface))),
    );
    let form = compile(&[builder.finish()?], &small_input(ApiFamily::Metal), &Flat)?;
    Ok(Scene {
        form,
        camera,
        interface,
        output_version,
    })
}

/// The facts of the image `image`.
fn facts(image: u64) -> ImageFacts {
    ImageFacts {
        image,
        form: 1,
        extent: [8, 8],
        capacity: [8, 8],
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
    let counted = allocations_of!(|| {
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
    assert_eq!(counted, 0, "the plan of an image allocates nothing");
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
                plan.decision(position(&scene.form, name)),
                Some(PassDecision::Skip(_))
            ),
            "{name} is not submitted"
        );
    }
    assert_eq!(
        plan.decision(position(&scene.form, "interface")),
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
        plan.decision(position(&scene.form, "view_pass")),
        Some(PassDecision::Skip(SkipReason::Unchanged))
    );
    scene.camera.store(2, Ordering::Relaxed);
    run(&mut plan, &scene.form, 3, &mut kept);
    for name in ["depth_pass", "lighting", "view_pass"] {
        assert_eq!(
            plan.decision(position(&scene.form, name)),
            Some(PassDecision::Record),
            "{name} records the moved camera"
        );
    }
    run(&mut plan, &scene.form, 4, &mut kept);
    assert_eq!(
        plan.decision(position(&scene.form, "view_pass")),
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
    let glow = position(&scene.form, "glow_make");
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
        plan.decision(position(&scene.form, "view_pass")),
        Some(PassDecision::Skip(SkipReason::Optional)),
        "the view, which reads the glow, is in its group"
    );
    assert_eq!(
        plan.decision(position(&scene.form, "interface")),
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
    let interface = position(&scene.form, "interface");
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

/// A pass skipped for an import whose producer is gone leaves the transient it writes empty: the pass
/// that reads it is skipped too, and both record again once the import is back. Fault seen failing:
/// the reader recorded on a content no pass of the image wrote.
#[test]
fn a_transient_a_lost_import_left_unwritten_is_read_by_no_pass() -> Result<(), RenderGraphError> {
    let shared = VersionCell::new();
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let desc = whole(TextureFormat::Rgba16Float);
    let lit = builder.texture(name_key("lit"), &desc);
    let other = builder.import_texture(
        name_key("other"),
        ImportedTexture::Fixed {
            texture: TextureId::from_raw(handle_at(2)),
            version: shared.clone(),
        },
        Use::Present,
        Use::Present,
    );
    let out = presented_window(&mut builder, VersionCell::new());
    let still = || Box::new(Stamped(Arc::new(AtomicU64::new(1))));
    let mut pass = builder.pass(name_key("both"));
    pass.color(lit, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.color(other, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    pass.record(still());
    let mut pass = builder.pass(name_key("show"));
    pass.sample(lit, ReadStage::Fragment, None);
    pass.color(out, LoadAction::DontCare, StoreAction::Store);
    pass.record(still());
    let form = compile(&[builder.finish()?], &small_input(ApiFamily::Vulkan), &Flat)?;
    let mut plan = ImagePlan::new(&form);
    let mut kept = Vec::new();
    let decided =
        |plan: &ImagePlan| ["both", "show"].map(|pass| plan.decision(position(&form, pass)));
    run(&mut plan, &form, 1, &mut kept);
    assert_eq!(decided(&plan), [Some(PassDecision::Record); 2]);
    shared.mark_lost();
    run(&mut plan, &form, 2, &mut kept);
    assert_eq!(
        decided(&plan),
        [SkipReason::ImportLost, SkipReason::ImportAbsent]
            .map(|reason| Some(PassDecision::Skip(reason)))
    );
    shared.publish(0);
    run(&mut plan, &form, 3, &mut kept);
    assert_eq!(decided(&plan)[0], Some(PassDecision::Record));
    assert!(!matches!(
        decided(&plan)[1],
        Some(PassDecision::Skip(_)) | None
    ));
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
        ..SWITCHES
    };
    let scene = scene(false)?;
    let form = &scene.form;
    let lighting = position(form, "lighting");
    let lighting_rank = t3dd_base::saturated_u32(lighting);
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
        .filter(|unit| unit.0 == lighting_rank)
        .collect();
    assert_eq!(
        units,
        [
            (lighting_rank, 0, 3),
            (lighting_rank, 1, 3),
            (lighting_rank, 2, 3)
        ]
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
            TextureId::from_raw(handle_at(1)),
            TextureId::from_raw(handle_at(2)),
        ]),
        Use::Undefined,
        Use::Present,
    );
    clear_pass(
        &mut builder,
        "clear",
        out,
        Box::new(Stamped(Arc::clone(&stamp))),
    );
    let form = compile(&[builder.finish()?], &small_input(ApiFamily::Metal), &Flat)?;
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
        PassDecision::Skip(SkipReason::ImportLost),
        PassDecision::Skip(SkipReason::NotDue),
        PassDecision::Skip(SkipReason::ImportAbsent),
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
    let out = presented_window(&mut builder, version.clone());
    let stamp = Arc::new(AtomicU64::new(1));
    clear_pass(
        &mut builder,
        "base",
        out,
        Box::new(Stamped(Arc::clone(&stamp))),
    );
    let mut pass = builder.pass(name_key("overlay"));
    pass.color(out, LoadAction::Load, StoreAction::Store);
    pass.optional();
    pass.record(Box::new(Stamped(Arc::clone(&stamp))));
    let form = compile(&[builder.finish()?], &small_input(ApiFamily::Metal), &Flat)?;
    let overlay = position(&form, "overlay");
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

/// An optional pass says itself whether it is due: not due while a texture misses, recorded once
/// both are there, skipped as unchanged after, run for another texture and for the same one
/// published again: the one is recorded, the other, whose content alone changed, taken back. Fault
/// seen failing: the answer « not due » ignored, the copy recorded without a source.
#[test]
fn a_pass_not_due_is_skipped() -> Result<(), RenderGraphError> {
    let window = ShownWindow::new();
    let form = compile(
        &[window.contribution()],
        &small_input(ApiFamily::Metal),
        &Flat,
    )?;
    let mut plan = ImagePlan::new(&form);
    let mut kept = Vec::new();
    let mut decided = |image: u64| {
        run(&mut plan, &form, image, &mut kept);
        plan.decision(0)
    };
    let not_due = Some(PassDecision::Skip(SkipReason::NotDue));
    let unchanged = Some(PassDecision::Skip(SkipReason::Unchanged));
    window.output.publish(Some(named_texture(1, 8)));
    assert_eq!(decided(1), not_due);
    window.shown.publish(Some(named_texture(2, 8)));
    assert_eq!(decided(2), Some(PassDecision::Record));
    assert_eq!(decided(3), unchanged);
    window.output.publish(Some(named_texture(3, 4)));
    assert_eq!(decided(4), Some(PassDecision::Record), "another output");
    window.shown.publish(window.shown.read());
    assert_eq!(decided(5), Some(PassDecision::Reuse), "published again");
    window.shown.publish(None);
    assert_eq!(decided(6), not_due);
    Ok(())
}

/// A pass that is not optional and touches an empty cell is skipped, and what reads the
/// transient it would have written with it; the rest records; all record once the texture
/// comes. Fault seen failing: the pass recorded on the neutral texture; its reader recorded on a
/// transient never written.
#[test]
fn a_pass_on_an_empty_cell_is_skipped_with_its_readers() -> Result<(), RenderGraphError> {
    let cell = TextureCell::new(FirstEntry::AsDeclared);
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let given = builder.import_texture(
        name_key("given"),
        ImportedTexture::Current(cell.clone()),
        Use::CopySource,
        Use::CopySource,
    );
    let grabbed = builder.texture(name_key("grabbed"), &whole(TextureFormat::Rgba8Unorm));
    let out = presented_window(&mut builder, VersionCell::new());
    let stamp = Arc::new(AtomicU64::new(1));
    clear_pass(
        &mut builder,
        "base",
        out,
        Box::new(Stamped(Arc::clone(&stamp))),
    );
    copy_pass(
        &mut builder,
        "grab",
        given,
        grabbed,
        Box::new(Stamped(Arc::clone(&stamp))),
    );
    blit_pass(&mut builder, "show", grabbed, out);
    let form = compile(&[builder.finish()?], &small_input(ApiFamily::Metal), &Flat)?;
    let mut plan = ImagePlan::new(&form);
    let mut kept = Vec::new();
    run(&mut plan, &form, 1, &mut kept);
    let absent = Some(PassDecision::Skip(SkipReason::ImportAbsent));
    assert_eq!(plan.decision(position(&form, "grab")), absent);
    assert_eq!(plan.decision(position(&form, "show")), absent);
    assert_eq!(
        plan.decision(position(&form, "base")),
        Some(PassDecision::Record)
    );
    assert_eq!((plan.counts().skipped, plan.counts().absent), (2, 2));
    cell.publish(Some(named_texture(2, 8)));
    run(&mut plan, &form, 2, &mut kept);
    for name in ["grab", "show"] {
        assert_eq!(
            plan.decision(position(&form, name)),
            Some(PassDecision::Record),
            "{name}"
        );
    }
    Ok(())
}

/// A form whose first pass follows the camera, read by passes whose commands do not name it, with a
/// texture of its own per image in flight and an import read; and what the tests change of it.
struct Chain {
    form: CompiledRenderGraph,
    camera: Arc<AtomicU64>,
    lighting: Arc<AtomicU64>,
    /// The version of the import the lighting reads.
    sky: VersionCell,
    /// The current import the last pass writes.
    shown: TextureCell,
}

/// The passes of [`Chain`] after the camera's, in their order.
const FOLLOWING: [&str; 3] = ["lighting", "view", "compose"];

/// The chain, compiled for `api`.
fn chain(api: ApiFamily) -> Result<Chain, RenderGraphError> {
    let camera = Arc::new(AtomicU64::new(1));
    let lighting = Arc::new(AtomicU64::new(1));
    let sky_version = VersionCell::new();
    let shown = TextureCell::new(FirstEntry::WithoutContent);
    let desc = whole(TextureFormat::Rgba16Float);
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let depth = builder.texture(name_key("depth"), &desc);
    let lit = builder.texture(name_key("lit"), &desc);
    let view = builder.texture(name_key("view"), &desc);
    let sampled = Use::Sampled(ReadStage::Fragment);
    let sky = builder.import_texture(
        name_key("sky"),
        ImportedTexture::Fixed {
            texture: TextureId::from_raw(handle_at(5)),
            version: sky_version.clone(),
        },
        sampled,
        sampled,
    );
    let taa = builder.import_texture(
        name_key("taa"),
        ImportedTexture::Varying(vec![
            TextureId::from_raw(handle_at(6)),
            TextureId::from_raw(handle_at(7)),
        ]),
        sampled,
        sampled,
    );
    let given = builder.import_texture(
        name_key("given"),
        ImportedTexture::Current(shown.clone()),
        Use::Color,
        Use::Color,
    );
    let still = || Box::new(Stamped(Arc::new(AtomicU64::new(1))));
    let mut pass = builder.pass(name_key("depth_pass"));
    pass.depth(depth, LoadAction::Clear([1.0; 4]), StoreAction::Store, true);
    pass.record(Box::new(Stamped(Arc::clone(&camera))));
    let mut pass = builder.pass(name_key("lighting"));
    pass.sample(depth, ReadStage::Fragment, None);
    pass.sample(sky, ReadStage::Fragment, None);
    pass.sample(taa, ReadStage::Fragment, None);
    pass.color(lit, LoadAction::DontCare, StoreAction::Store);
    pass.record(Box::new(Stamped(Arc::clone(&lighting))));
    let mut pass = builder.pass(name_key("view"));
    pass.sample(lit, ReadStage::Fragment, None);
    pass.color(view, LoadAction::DontCare, StoreAction::Store);
    pass.keeps_output();
    pass.record(still());
    let mut pass = builder.pass(name_key("compose"));
    pass.sample(view, ReadStage::Fragment, None);
    pass.color(given, LoadAction::DontCare, StoreAction::Store);
    pass.record(still());
    let form = compile(&[builder.finish()?], &small_input(api), &Flat)?;
    shown.publish(Some(named_texture(8, 8)));
    Ok(Chain {
        form,
        camera,
        lighting,
        sky: sky_version,
        shown,
    })
}

/// What a test changes of a chain: its name, the change, and the decisions of [`FOLLOWING`] then.
type Change<'a> = (&'static str, &'a dyn Fn(), Decisions);

/// The decisions of the passes of [`FOLLOWING`].
type Decisions = [Option<PassDecision>; 3];

/// The decisions of the passes of `chain` after the camera's.
fn following(plan: &ImagePlan, chain: &Chain) -> Decisions {
    FOLLOWING.map(|name| plan.decision(position(&chain.form, name)))
}

/// A camera that moves at every image records its own pass and no other: what the passes after it
/// read has another content, of the same objects, and their kept commands read it. They run all the
/// same, the one that keeps its output too; the content of an import, a texture of another turn, the
/// same texture given again record nothing either. Fault seen failing: the versions read mixed into
/// what decides of a kept tape (issue 112), every pass after the camera recorded at each image.
#[test]
fn a_moved_camera_records_its_own_pass_alone() -> Result<(), RenderGraphError> {
    let chain = chain(ApiFamily::Metal)?;
    let mut plan = ImagePlan::new(&chain.form);
    let mut kept = Vec::new();
    // Each turn of the textures of an image in flight has a tape of its own.
    for image in 0..2 {
        run(&mut plan, &chain.form, image, &mut kept);
    }
    for image in 2..12 {
        chain.camera.store(image, Ordering::Relaxed);
        chain.sky.publish(image);
        chain.shown.publish(chain.shown.read());
        run(&mut plan, &chain.form, image, &mut kept);
        assert_eq!(
            plan.decision(position(&chain.form, "depth_pass")),
            Some(PassDecision::Record)
        );
        assert_eq!(
            following(&plan, &chain),
            [Some(PassDecision::Reuse); 3],
            "image {image}"
        );
        assert_eq!((plan.counts().recorded, plan.counts().kept), (1, 3));
    }
    Ok(())
}

/// Whatever the commands of a pass name records it again, at each of its turns, and it alone: its
/// stamp; the texture of a current import, its size, its format; an import whose producer is gone,
/// read through another object, then is back; the size of the image, for every pass. Never a tape
/// recorded before the change, even when it comes back to what it was two images ago in another
/// turn. Fault seen failing: each of these left out of the encoding in turn, the tape recorded with
/// the object before submitted.
#[test]
fn what_the_commands_name_records_the_pass_again() -> Result<(), RenderGraphError> {
    let chain = chain(ApiFamily::Metal)?;
    let [record, reuse] = [PassDecision::Record, PassDecision::Reuse].map(Some);
    let (lighting, compose) = ([record, reuse, reuse], [reuse, reuse, record]);
    let format = CurrentTexture {
        format: TextureFormat::Rgba16Float,
        ..named_texture(9, 4)
    };
    let changes: [Change<'_>; 7] = [
        (
            "the stamp",
            &|| chain.lighting.store(2, Ordering::Relaxed),
            lighting,
        ),
        (
            "the texture",
            &|| chain.shown.publish(Some(named_texture(9, 8))),
            compose,
        ),
        (
            "its size",
            &|| chain.shown.publish(Some(named_texture(9, 4))),
            compose,
        ),
        ("its format", &|| chain.shown.publish(Some(format)), compose),
        (
            "the texture before",
            &|| chain.shown.publish(Some(named_texture(8, 8))),
            compose,
        ),
        ("the producer gone", &|| chain.sky.mark_lost(), lighting),
        ("the producer back", &|| chain.sky.publish(0), lighting),
    ];
    let mut plan = ImagePlan::new(&chain.form);
    let mut kept = Vec::new();
    let mut image = 0;
    let mut two = |what: &str, change: &dyn Fn(), then: Decisions| {
        change();
        // Every pass runs at each image.
        for turn in 0..4 {
            chain.camera.store(image + 1, Ordering::Relaxed);
            run(&mut plan, &chain.form, image, &mut kept);
            image += 1;
            let mut wanted = [reuse; 3];
            for (rank, (wanted, then)) in wanted.iter_mut().zip(then).enumerate() {
                // The lighting alone reads the textures of the image in flight: two turns.
                if turn == 0 || (turn == 1 && rank == 0) {
                    *wanted = then;
                }
            }
            assert_eq!(following(&plan, &chain), wanted, "{what}, turn {turn}");
        }
    };
    two("the first images", &|| {}, [record; 3]);
    for (what, change, then) in changes {
        two(what, change, then);
    }
    // The size of the image, that the code of every pass reads.
    let resized = ImageFacts {
        extent: [4, 8],
        ..facts(image)
    };
    plan.plan(&chain.form, &resized, SWITCHES, &[], &mut |_| true, &[]);
    assert_eq!(following(&plan, &chain), [record; 3], "the size");
    Ok(())
}

/// A pass that takes the first entry of a texture just made records, whatever tape it kept: that
/// tape leaves from the layout the import declares. Another pass that reads the texture after it is
/// taken back. Fault seen failing: the tape of an image before taken back for a texture that never
/// had the layout it leaves from.
#[test]
fn a_first_entry_is_never_a_kept_tape() -> Result<(), RenderGraphError> {
    let chain = chain(ApiFamily::Vulkan)?;
    let mut plan = ImagePlan::new(&chain.form);
    let mut kept = Vec::new();
    // The entry is never confirmed: each image is the first one of the texture.
    for image in 0..4 {
        chain.camera.store(image + 1, Ordering::Relaxed);
        run(&mut plan, &chain.form, image, &mut kept);
        assert_eq!(
            plan.decision(position(&chain.form, "compose")),
            Some(PassDecision::Record),
            "image {image}"
        );
    }
    assert_eq!(
        plan.decision(position(&chain.form, "view")),
        Some(PassDecision::Reuse)
    );
    Ok(())
}
