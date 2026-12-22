//! The variant with branches against the specialized ones, on the card
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/013-shaders-et-pipelines/003-porte-de-chargement-repli-et-paquets.md`
//! §3.9): the same image, within the tolerance of its target. The image is computed into two
//! buffers, its steps of 8 bits and its reals, read back whole.

use t3dd_alloc::MemoryAccount;
use t3dd_base::test_support::{TEST_WAIT_LIMIT, TestFolder};
use t3dd_collections::{NameId, intern};
use t3dd_gpu::conformance::{COPY_TO_COMPUTE, NO_ADAPTER_AT_THE_FLOOR, ServedCard};
use t3dd_gpu::{
    FixedState, PieceUse, PipelineDesc, PipelineFallbacks, PipelineId, PipelineKind, PipelineReads,
    PipelineState, PrimitiveKind, RasterState, SealedArtifact, StageEntry, TARGET_SHAPE_COLORS,
    TargetBlend, TargetShape, WRITE_ALL,
};
use t3dd_shader_package::read_package;

use super::chain::{package, trial};
use crate::tests::Outcome;
use crate::variants::BRANCHING_AXIS;

/// Fixed (test): the sides of the image, and its pixels.
const SIZE: [u32; 2] = [96, 64];
const PIXELS: u32 = SIZE[0] * SIZE[1];
/// Fixed (format): the threads of a group along each side, as `paint.slang` writes them.
const GROUP: u32 = 8;
/// Fixed (format): the values of the axis `curve`, as `manifest.toml` writes them.
const CURVES: u32 = 3;
/// Fixed (format): the bytes of a word.
const WORD_BYTES: u32 = 4;
/// Fixed (format): the bytes of the block of pushed data of `paint.slang`.
const PUSH_BYTES: u32 = 32;
/// Fixed (test): the words of the reals of a pixel.
const REALS: u32 = 4;
/// Fixed (test): the tolerance of a target of 8 bits, in steps (`shader.check.branching_tolerance`).
const STEPS: u32 = 1;
/// Fixed (test): the tolerance of a target of reals (`shader.check.branching_tolerance_relative`).
const RELATIVE: f32 = 1.0 / 1024.0;
/// Fixed (format): under it, the smallest normal real of 16 bits, a difference is measured as it is.
const FLOOR: f32 = 1.0 / 16_384.0;

/// The pipeline of the computation `entry` of `artifact`, of the block of `paint.slang`.
pub(super) fn computation(
    artifact: SealedArtifact<'_>,
    entry: NameId,
    account: MemoryAccount,
) -> PipelineDesc<'_> {
    PipelineDesc {
        name: entry,
        kind: PipelineKind::Compute {
            kernel: StageEntry { artifact, entry },
            group: [GROUP, GROUP, 1],
        },
        constants: &[],
        fixed: FixedState {
            raster: RasterState::default(),
            depth: None,
            stencil: None,
            blend: [TargetBlend {
                blend: None,
                write_mask: WRITE_ALL,
            }; TARGET_SHAPE_COLORS],
            topology: PrimitiveKind::Triangles,
            samples: 1,
            alpha_to_coverage: false,
        },
        targets: TargetShape::Flexible,
        push_bytes: PUSH_BYTES,
        reads: PipelineReads::default(),
        pieces: PieceUse::Whole,
        fallbacks: PipelineFallbacks::default(),
        account,
    }
}

/// An image: its steps of 8 bits per channel, and its reals.
struct Image {
    steps: Vec<u8>,
    reals: Vec<f32>,
}

/// A device of Metal, for the images; `None`, said "skipped", without an adapter at the floor.
fn open_card() -> Outcome<Option<ServedCard>> {
    let bytes = PIXELS * REALS * WORD_BYTES;
    let realization = &t3dd_gpu_metal::REALIZATION;
    let card = ServedCard::open(realization, "test.shader_build", bytes, TEST_WAIT_LIMIT)?;
    if card.is_none() {
        eprintln!("skipped: {NO_ADAPTER_AT_THE_FLOOR}");
    }
    Ok(card)
}

/// The image the pipeline computes, the axis given as pushed data too.
fn image(card: &ServedCard, pipeline: PipelineId, curve: u32) -> Outcome<Image> {
    let steps_bytes = u64::from(PIXELS * WORD_BYTES);
    let reals_bytes = u64::from(PIXELS * REALS * WORD_BYTES);
    let (steps, steps_rank) = card.buffer(steps_bytes)?;
    let (reals, reals_rank) = card.buffer(reals_bytes)?;
    // `Tint`: its colour, its strength, then the columns of its matrix.
    let tint = [
        0.9_f32, 0.4, 0.1, 0.35, //
        0.8, 0.1, 0.0, 0.0, //
        0.1, 0.7, 0.2, 0.0, //
        0.1, 0.2, 0.8, 0.0, //
        0.02, 0.01, 0.03, 1.0,
    ]
    .map(f32::to_le_bytes)
    .concat();
    let (tints, tints_rank) = card.buffer(u64::try_from(tint.len())?)?;
    card.write(tints, &tint)?;
    let ranks = [steps_rank.0, reals_rank.0, tints_rank.0];
    let push = [SIZE[0], SIZE[1], ranks[0], ranks[1], ranks[2], curve, 0, 0]
        .map(u32::to_le_bytes)
        .concat();
    card.compute(&mut |pass| {
        pass.cuts(&[COPY_TO_COMPUTE]);
        pass.set_pipeline(pipeline)?;
        pass.push_data(&push)?;
        pass.dispatch([SIZE[0].div_ceil(GROUP), SIZE[1].div_ceil(GROUP), 1]);
        Ok(())
    })?;
    let read = card.read(reals, reals_bytes)?;
    Ok(Image {
        steps: card.read(steps, steps_bytes)?,
        reals: read
            .as_chunks::<4>()
            .0
            .iter()
            .map(|word| f32::from_le_bytes(*word))
            .collect(),
    })
}

/// For each value of the axis `curve`, the image of its specialized variant and that of the variant
/// with branches; `None` when the machine cannot compute them, said "skipped".
fn images(label: &str) -> Outcome<Option<Vec<[Image; 2]>>> {
    let folder = TestFolder::new(label);
    let Some(request) = trial(folder.path()) else {
        return Ok(None);
    };
    let bytes = package(&request)?;
    let read = read_package(&bytes)?;
    let Some(card) = open_card()? else {
        return Ok(None);
    };
    let verified = card
        .device()
        .verify_package(read.signed_table(), read.signature())?;
    let recipe = read
        .recipes()
        .iter()
        .find(|recipe| recipe.name.as_str() == "trial.paint")
        .ok_or("the recipe")?;
    let entry = intern("paint").map_err(|error| format!("{error:?}"))?;
    let pipeline = |variant: usize| -> Outcome<PipelineId> {
        let index = recipe.variants[variant].stages[0].artifact.to_native();
        let artifact = SealedArtifact {
            bytes: &read.artifacts()[usize::try_from(index)?].bytes,
            package: &verified,
            index,
        };
        let made = card
            .device()
            .create_pipeline_now(&computation(artifact, entry, card.account()));
        assert_eq!(card.device().pipeline_state(made), PipelineState::Ready);
        Ok(made)
    };
    let branching = usize::try_from(recipe.branching.to_native())?;
    assert_eq!(branching, usize::try_from(CURVES)?);
    assert!(
        recipe
            .axes
            .iter()
            .any(|axis| axis.name.as_str() == BRANCHING_AXIS)
    );
    let with_branches = pipeline(branching)?;
    let mut images = Vec::new();
    for curve in 0..CURVES {
        let specialized = pipeline(usize::try_from(curve)?)?;
        images.push([
            image(&card, specialized, curve)?,
            image(&card, with_branches, curve)?,
        ]);
    }
    Ok(Some(images))
}

/// Whether two reals of a target are the same within the tolerance: relative above the floor,
/// absolute under it.
fn same_real(one: f32, other: f32) -> bool {
    let scale = one.abs().max(other.abs()).max(FLOOR);
    (one - other).abs() <= scale * RELATIVE
}

/// The variant with branches gives, on a target of 8 bits, the image of each specialized one within
/// one step per channel; the three images differ from one another. Faults: an axis given to the
/// wrong field of the pushed data, every image that of the first value; the variant with branches
/// compiled at a value.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn branching_matches_specialized_image() -> Outcome {
    let Some(images) = images("sealed-branching")? else {
        return Ok(());
    };
    for (curve, [specialized, branching]) in images.iter().enumerate() {
        let far = specialized
            .steps
            .iter()
            .zip(&branching.steps)
            .filter(|(one, other)| u32::from(one.abs_diff(**other)) > STEPS);
        assert_eq!(far.count(), 0, "the channels too far, curve {curve}");
    }
    assert!(images[0][0].steps != images[1][0].steps);
    assert!(images[1][0].steps != images[2][0].steps);
    Ok(())
}

/// On a target of reals the difference is measured against the value: a bright one may differ by
/// more than a dark one, and a dark one is not lost. Faults: one absolute bound for every value, a
/// light of 8 refused for its last bit and a wrong dark one taken.
#[test]
#[ignore = "run by the step sealed-draw of tools/check.sh, with the sealed test shaders"]
fn float_targets_compared_with_relative_tolerance() -> Outcome {
    assert!(same_real(8.0, 8.0 + 8.0 * RELATIVE * 0.5));
    assert!(!same_real(8.0, 8.0 + 8.0 * RELATIVE * 2.0));
    assert!(!same_real(0.001, 0.0015));
    assert!(same_real(0.0, FLOOR * RELATIVE * 0.5));
    let Some(images) = images("sealed-reals")? else {
        return Ok(());
    };
    for (curve, [specialized, branching]) in images.iter().enumerate() {
        let far = specialized
            .reals
            .iter()
            .zip(&branching.reals)
            .find(|(one, other)| !same_real(**one, **other));
        assert_eq!(far, None, "curve {curve}");
        let brightest = specialized.reals.iter().copied().fold(0.0, f32::max);
        assert!(
            brightest > 1.0,
            "the target holds more than one: {brightest}"
        );
    }
    Ok(())
}
