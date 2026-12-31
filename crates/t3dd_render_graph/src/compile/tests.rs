//! The tests of the compilation (`docs/specs/P3-rendu-3d-editeur-et-personnages/012-graphe-de-rendu/007-plan-de-tests-et-de-mesures.md` §12), each named by the fault it
//! catches.

use t3dd_base::test_support::{handle_at, name_key};
use t3dd_gpu::{
    AccessMask, ApiFamily, Layout, LoadAction, PassKind, StageMask, StoreAction, SubresourceRange,
    TextureFormat, TextureId, TextureUsage,
};

use crate::compile::cuts::FormCut;
use crate::compile::memory::Placed;
use crate::compile::replay::{ReplayFinding, replay, replay_every_skip};
use crate::compile::{
    CompileInput, CompiledRenderGraph, CutsMode, Footprint, FootprintSource, OrderMode,
    ResourceShape, compile,
};
use crate::current::{FirstEntry, TextureCell};
use crate::declare::{
    ContributionId, DeclaredBufferDesc, DeclaredResource, DeclaredTexture, DeclaredTextureDesc,
    ImportedTexture, PassSet, PassSetBuilder, ReadStage, Use,
};
use crate::error::RenderGraphError;
use crate::test_kit::{
    Nothing, blit_pass, clear_pass, copy_pass, declared, position, scaled, texel_bytes, whole,
};
use crate::version::VersionCell;

/// Fixed (test): the alignment of every resource of the footprints of the tests.
const ALIGN: u64 = 256;
/// Fixed (test): the extent of the output of the tests.
const CAPACITY: [u32; 2] = [64, 32];

/// The footprints of the tests: the texels of the texture, every level counted at full size,
/// rounded up to `ALIGN`.
struct Texels;

impl FootprintSource for Texels {
    fn footprint(&self, shape: &ResourceShape) -> Result<Footprint, RenderGraphError> {
        Ok(Footprint {
            bytes: texel_bytes(shape).div_ceil(ALIGN) * ALIGN,
            align: ALIGN,
        })
    }
}

/// The input of the tests on `api`: the small input, ordered by memory, on a larger capacity
/// and under larger caps.
fn input(api: ApiFamily) -> CompileInput {
    CompileInput {
        order: OrderMode::Memory,
        capacity: CAPACITY,
        limit_passes: 4_096,
        limit_resources: 16_384,
        ..crate::image_tests::small_input(api)
    }
}

/// The output of the tests: an imported texture, entering and leaving presented.
fn output(builder: &mut PassSetBuilder) -> DeclaredTexture {
    builder.import_texture(
        name_key("output"),
        ImportedTexture::Fixed {
            texture: TextureId::from_raw(handle_at(1)),
            version: VersionCell::new(),
        },
        Use::Present,
        Use::Present,
    )
}

/// Compiles the one contribution `set` on `api`.
fn compiled(set: PassSet, input: &CompileInput) -> Result<CompiledRenderGraph, RenderGraphError> {
    compile(&[set], input, &Texels)
}

/// A clear of `target` by the pass `name`, recording nothing.
fn clear(builder: &mut PassSetBuilder, name: &str, target: DeclaredTexture) {
    clear_pass(builder, name, target, Box::new(Nothing));
}

/// A copy of `from` into `to` by the pass `name`, recording nothing.
fn copy(builder: &mut PassSetBuilder, name: &str, from: DeclaredTexture, to: DeclaredTexture) {
    copy_pass(builder, name, from, to, Box::new(Nothing));
}

/// The transients `one`, `two` and `three`, each made from the one before by a pass of its own,
/// the last copied into the output: the first and the third of lives apart.
fn chain_of_three() -> Result<PassSet, RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = output(&mut builder);
    let one = builder.texture(name_key("one"), &whole(TextureFormat::Rgba8Unorm));
    let two = builder.texture(name_key("two"), &whole(TextureFormat::Rgba8Unorm));
    let three = builder.texture(name_key("three"), &whole(TextureFormat::Rgba8Unorm));
    clear(&mut builder, "make_one", one);
    blit_pass(&mut builder, "middle", one, two);
    blit_pass(&mut builder, "last", two, three);
    copy(&mut builder, "present", three, out);
    builder.finish()
}

/// The range of the resource `name` of `form` in its arena.
#[track_caller]
fn placed(form: &CompiledRenderGraph, name: &str) -> Placed {
    let found = form
        .resources
        .iter()
        .find(|resource| resource.name == name_key(name))
        .and_then(|resource| resource.placed);
    match found {
        Some(placed) => placed,
        None => panic!("{name} is placed"),
    }
}

/// The halves `joined`, cleared together, read together into a half `middle` that a texture of
/// the whole extent `big` grows from, copied into the output; compiled in the declared order
/// under D3D12: `big` takes bytes the halves held before. The form, and the rank of `big`.
fn half_alias_form(joined: &[&str]) -> Result<(CompiledRenderGraph, u32), RenderGraphError> {
    let half = scaled(TextureFormat::Rgba8Unorm, 500);
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = output(&mut builder);
    let halves: Vec<DeclaredTexture> = joined
        .iter()
        .map(|name| builder.texture(name_key(name), &half))
        .collect();
    let middle = builder.texture(name_key("middle"), &half);
    let big = builder.texture(name_key("big"), &whole(TextureFormat::Rgba16Float));
    let mut make = builder.pass(name_key("make"));
    for &one in &halves {
        make.color(one, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    }
    make.record(Box::new(Nothing));
    let mut join = builder.pass(name_key("join"));
    for &one in &halves {
        join.sample(one, ReadStage::Fragment, None);
    }
    join.color(middle, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    join.record(Box::new(Nothing));
    blit_pass(&mut builder, "grow", middle, big);
    copy(&mut builder, "present", big, out);
    let form = compiled(
        builder.finish()?,
        &CompileInput {
            order: OrderMode::Declared,
            ..input(ApiFamily::D3d12)
        },
    )?;
    // The output, the halves, the middle, then the big one.
    let big = t3dd_base::saturated_u32(halves.len() + 2);
    Ok((form, big))
}

/// The occupant the cut of alias of `big` at the pass `grow` names: `Some(None)` when it names
/// none and waits for everything before.
fn grow_alias(form: &CompiledRenderGraph, big: u32) -> Option<Option<u32>> {
    form.entry_at(position(form, "grow"))
        .iter()
        .find_map(|cut| match cut {
            FormCut::Alias { before, after } if *after == big => Some(*before),
            _ => None,
        })
}

/// A buffer `vertices` exported, filled by the pass `fill` — written whole first then read and
/// written by `grow` when `written_first`, read and written at once otherwise — then read with
/// indirect arguments imported by a draw into `scene`, read at the same pixel by a pass into the
/// output.
fn buffers_and_local_read(written_first: bool) -> Result<PassSet, RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = output(&mut builder);
    let args = builder.import_buffer(
        name_key("args"),
        crate::declare::ImportedBuffer::Fixed {
            buffer: t3dd_gpu::BufferId::from_raw(handle_at(3)),
            version: VersionCell::new(),
        },
        Use::IndirectArgs,
        Use::IndirectArgs,
    );
    let vertices = builder.buffer(
        name_key("vertices"),
        &crate::declare::DeclaredBufferDesc { bytes: 1_024 },
    );
    builder.export_buffer(vertices, Use::VertexIndex)?;
    let scene = builder.texture(name_key("scene"), &whole(TextureFormat::Rgba8Unorm));
    let mut fill = builder.pass(name_key("fill"));
    if written_first {
        fill.storage_write_buffer(vertices, ReadStage::Compute);
        fill.record(Box::new(Nothing));
        let mut grow = builder.pass(name_key("grow"));
        grow.storage_rw_buffer(vertices, ReadStage::Compute);
        grow.record(Box::new(Nothing));
    } else {
        fill.storage_rw_buffer(vertices, ReadStage::Compute);
        fill.record(Box::new(Nothing));
    }
    let mut draw = builder.pass(name_key("draw"));
    draw.indirect_args(args);
    draw.vertex_or_index(vertices);
    draw.color(scene, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    draw.record(Box::new(Nothing));
    let mut shade = builder.pass(name_key("shade"));
    shade.local_read(scene);
    shade.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    shade.record(Box::new(Nothing));
    builder.finish()
}

/// A clear, a blur reading it at `stage`, a copy into the output: three passes, two transients.
fn chain(stage: ReadStage) -> PassSet {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let scene = builder.texture(name_key("scene"), &whole(TextureFormat::Rgba16Float));
    let blurred = builder.texture(name_key("blurred"), &whole(TextureFormat::Rgba16Float));
    let out = output(&mut builder);
    clear(&mut builder, "draw", scene);
    let mut blur = builder.pass(name_key("blur"));
    blur.sample(scene, stage, None);
    blur.color(blurred, LoadAction::DontCare, StoreAction::Store);
    blur.record(Box::new(Nothing));
    copy(&mut builder, "present", blurred, out);
    declared(builder)
}

/// The kind of a pass follows from its uses. Fault seen failing: a pass with a target taken for
/// a compute pass.
#[test]
fn pass_kind_is_derived() -> Result<(), RenderGraphError> {
    let form = compiled(chain(ReadStage::Fragment), &input(ApiFamily::Metal))?;
    let kinds: Vec<PassKind> = form.pass_summaries().map(|pass| pass.kind).collect();
    assert_eq!(kinds, [PassKind::Render, PassKind::Render, PassKind::Copy]);
    Ok(())
}

/// Every cut comes from a declaration, and the reader of a write waits for it. Fault seen
/// failing: the cut of the blur dropped, the blur reading the scene before its clear ends.
#[test]
fn cuts_are_derived_never_written() -> Result<(), RenderGraphError> {
    let form = compiled(chain(ReadStage::Fragment), &input(ApiFamily::Vulkan))?;
    let blur = position(&form, "blur");
    let waits = form.entry_at(blur).iter().any(|cut| {
        matches!(cut, FormCut::Stages { before, .. } if before.contains(StageMask::COLOR_OUTPUT))
    });
    assert!(waits, "the blur waits for the colour written by the draw");
    assert!(replay(&form).is_empty(), "the form replays right");
    Ok(())
}

/// A read by the fragments alone gives a cut that does not stop the vertices. Fault seen
/// failing: every read waited at every shader stage.
#[test]
fn read_stage_narrows_the_cut() -> Result<(), RenderGraphError> {
    let form = compiled(chain(ReadStage::Fragment), &input(ApiFamily::Vulkan))?;
    let blur = position(&form, "blur");
    let after = form.entry_at(blur).iter().find_map(|cut| match cut {
        FormCut::Stages { after, .. } => Some(*after),
        _ => None,
    });
    let after = after.unwrap_or_else(|| panic!("the blur has a cut of stages"));
    assert!(after.contains(StageMask::FRAGMENT));
    assert!(
        !after.contains(StageMask::VERTEX),
        "the vertices are not stopped"
    );
    Ok(())
}

/// No cut of layout under Metal, which ignores layouts; one under Vulkan. Fault seen failing:
/// the cuts of layout made for every API.
#[test]
fn metal_form_has_no_layout_cut() -> Result<(), RenderGraphError> {
    let metal = compiled(chain(ReadStage::Fragment), &input(ApiFamily::Metal))?;
    assert!(
        !metal
            .cuts
            .iter()
            .any(|cut| matches!(cut, FormCut::Layout { .. })),
        "no cut of layout under Metal"
    );
    let vulkan = compiled(chain(ReadStage::Fragment), &input(ApiFamily::Vulkan))?;
    assert!(
        vulkan.cuts.iter().any(|cut| matches!(
            cut,
            FormCut::Layout {
                to: Layout::ShaderRead,
                ..
            }
        )),
        "the scene goes to the layout of a read under Vulkan"
    );
    Ok(())
}

/// A use of one level of a texture of twelve costs one interval, and its cut of layout names
/// that level alone. Fault seen failing: a cut of layout over every level.
#[test]
fn one_mip_costs_one_range() -> Result<(), RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let mips = builder.texture(
        name_key("chain"),
        &DeclaredTextureDesc {
            mips: 12,
            ..whole(TextureFormat::Rgba16Float)
        },
    );
    let out = output(&mut builder);
    let mut fill = builder.pass(name_key("fill"));
    let token = fill.storage_write(mips, ReadStage::Compute, None);
    fill.full_write(token.token());
    fill.record(Box::new(Nothing));
    let level = SubresourceRange {
        first_mip: 3,
        mips: 1,
        first_layer: 0,
        layers: 1,
    };
    let mut read = builder.pass(name_key("read"));
    read.sample(mips, ReadStage::Compute, Some(level));
    read.copy_to(DeclaredResource::Texture(out));
    read.record(Box::new(Nothing));
    let form = compiled(builder.finish()?, &input(ApiFamily::Vulkan))?;
    let reader = position(&form, "read");
    assert_eq!(form.uses_at(reader).len(), 2, "one use, one interval each");
    let ranges: Vec<SubresourceRange> = form
        .entry_at(reader)
        .iter()
        .filter_map(|cut| match cut {
            FormCut::Layout { range, .. } if *range != SubresourceRange::FIRST_LEVEL => {
                Some(*range)
            }
            _ => None,
        })
        .collect();
    assert_eq!(ranges, [level], "the level read alone changes its layout");
    assert!(replay(&form).is_empty());
    Ok(())
}

/// A read with no write before refuses the compilation. Fault seen failing: the read accepted,
/// a texture of garbage sampled.
#[test]
fn read_before_write_is_refused() -> Result<(), RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let scene = builder.texture(name_key("scene"), &whole(TextureFormat::Rgba8Unorm));
    let out = output(&mut builder);
    copy(&mut builder, "present", scene, out);
    let refused = compiled(builder.finish()?, &input(ApiFamily::Metal));
    assert!(matches!(
        refused,
        Err(RenderGraphError::ReadBeforeWrite { .. })
    ));
    Ok(())
}

/// A pass whose results reach no root is culled and said with what nothing reads. Fault seen
/// failing: the pass culled in silence.
#[test]
fn a_culled_pass_is_said() -> Result<(), RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let scene = builder.texture(name_key("scene"), &whole(TextureFormat::Rgba8Unorm));
    let unused = builder.texture(name_key("unused"), &whole(TextureFormat::Rgba8Unorm));
    let out = output(&mut builder);
    clear(&mut builder, "draw", scene);
    clear(&mut builder, "lost", unused);
    copy(&mut builder, "present", scene, out);
    let form = compiled(builder.finish()?, &input(ApiFamily::Metal))?;
    assert_eq!(
        form.culled(),
        [(name_key("lost"), Some(name_key("unused")))]
    );
    assert_eq!(form.passes.len(), 2);
    Ok(())
}

/// The footprints of the tests, on a card that takes no texture of floats.
struct NoFloats;

impl FootprintSource for NoFloats {
    fn footprint(&self, shape: &ResourceShape) -> Result<Footprint, RenderGraphError> {
        match shape {
            ResourceShape::Texture {
                format: TextureFormat::Rgba16Float,
                ..
            } => Err(RenderGraphError::Refused {
                code: t3dd_gpu::codes::INVALID_DESCRIPTION,
            }),
            _ => Texels.footprint(shape),
        }
    }
}

/// A transient that only a culled pass touches is never made: its footprint is not asked, and a
/// card that would refuse it does not refuse the form. Fault seen failing: every resource asked.
#[test]
fn a_transient_of_a_culled_pass_is_not_asked() -> Result<(), RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let scene = builder.texture(name_key("scene"), &whole(TextureFormat::Rgba8Unorm));
    let unused = builder.texture(name_key("unused"), &whole(TextureFormat::Rgba16Float));
    let out = output(&mut builder);
    clear(&mut builder, "draw", scene);
    clear(&mut builder, "lost", unused);
    copy(&mut builder, "present", scene, out);
    let form = compile(&[builder.finish()?], &input(ApiFamily::Metal), &NoFloats)?;
    assert_eq!(form.passes.len(), 2);
    Ok(())
}

/// The memory order lowers the peak under the declared order on a graph whose declaration keeps
/// two large textures alive together. Fault seen failing: the memory order equal to the
/// declared one.
#[test]
fn memory_order_lowers_the_peak() -> Result<(), RenderGraphError> {
    let declare = || -> Result<PassSet, RenderGraphError> {
        let mut builder = PassSetBuilder::new(ContributionId(1), 0);
        let out = output(&mut builder);
        let big_a = builder.texture(name_key("big_a"), &whole(TextureFormat::Rgba32Float));
        let big_b = builder.texture(name_key("big_b"), &whole(TextureFormat::Rgba32Float));
        let small = builder.texture(name_key("small"), &whole(TextureFormat::Rgba8Unorm));
        // Declared: both big ones made first, then each read.
        clear(&mut builder, "make_a", big_a);
        clear(&mut builder, "make_b", big_b);
        blit_pass(&mut builder, "use_a", big_a, small);
        let mut use_b = builder.pass(name_key("use_b"));
        use_b.sample(big_b, ReadStage::Fragment, None);
        use_b.color(small, LoadAction::Load, StoreAction::Store);
        use_b.record(Box::new(Nothing));
        copy(&mut builder, "present", small, out);
        builder.finish()
    };
    let mut memory = input(ApiFamily::Metal);
    memory.alias = true;
    let declared = CompileInput {
        order: OrderMode::Declared,
        ..memory
    };
    let by_memory = compiled(declare()?, &memory)?;
    let as_declared = compiled(declare()?, &declared)?;
    assert!(
        by_memory.lower_bound() < as_declared.lower_bound(),
        "peak by memory {} under the declared one {}",
        by_memory.lower_bound(),
        as_declared.lower_bound()
    );
    assert!(replay(&by_memory).is_empty() && replay(&as_declared).is_empty());
    Ok(())
}

/// A pass anchored after another stays after it, in both orders. Fault seen failing: the
/// anchors read by the declared order alone.
#[test]
fn anchors_hold_in_both_orders() -> Result<(), RenderGraphError> {
    for order in [OrderMode::Memory, OrderMode::Declared] {
        let mut builder = PassSetBuilder::new(ContributionId(1), 0);
        let out = output(&mut builder);
        let late = builder.texture(name_key("late"), &whole(TextureFormat::Rgba8Unorm));
        let early = builder.texture(name_key("early"), &whole(TextureFormat::Rgba8Unorm));
        // Declared first, anchored after the pass declared second.
        let mut first = builder.pass(name_key("first"));
        first.color(late, LoadAction::Clear([0.0; 4]), StoreAction::Store);
        first.anchor_after(name_key("second"));
        first.record(Box::new(Nothing));
        clear(&mut builder, "second", early);
        let mut join = builder.pass(name_key("join"));
        join.sample(late, ReadStage::Fragment, None);
        join.sample(early, ReadStage::Fragment, None);
        join.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
        join.record(Box::new(Nothing));
        let form = compiled(
            builder.finish()?,
            &CompileInput {
                order,
                ..input(ApiFamily::Metal)
            },
        )?;
        assert!(
            position(&form, "second") < position(&form, "first"),
            "the anchor holds in {order:?}"
        );
    }
    Ok(())
}

/// Two transients of lives apart share their range, and the second carries its cut of alias, on
/// every API: naming the first in an arena per image in flight, which no other image touches;
/// naming none (« everything before ») in the arena of the device, whose bytes the images in
/// flight and the other outputs share too. Fault seen failing: each transient at its own range;
/// in the arena of the device, a cut of alias that names the one occupant of the image alone,
/// the writes of another output on the same bytes left unordered.
#[test]
fn aliased_transients_share_ranges_on_every_backend() -> Result<(), RenderGraphError> {
    for (api, scope) in [ApiFamily::Metal, ApiFamily::Vulkan, ApiFamily::D3d12]
        .into_iter()
        .flat_map(|api| {
            [
                crate::policy::ArenaScope::Device,
                crate::policy::ArenaScope::Image,
            ]
            .map(|scope| (api, scope))
        })
    {
        let form = compiled(
            chain_of_three()?,
            &CompileInput {
                arena: scope,
                ..input(api)
            },
        )?;
        assert!(
            placed(&form, "one").overlaps(placed(&form, "three")),
            "one and three share their range under {api:?}, {scope:?}"
        );
        let named = match scope {
            crate::policy::ArenaScope::Image => Some(1),
            crate::policy::ArenaScope::Device => None,
        };
        let alias = form.entry_at(position(&form, "last")).iter().any(|cut| {
            *cut == FormCut::Alias {
                before: named,
                after: 3,
            }
        });
        assert!(
            alias,
            "three takes the range of one under {api:?}, {scope:?}"
        );
        assert!(form.region_arena_bytes() < form.transient_sum());
        assert!(replay(&form).is_empty(), "{:?}", replay(&form));
    }
    Ok(())
}

/// The first pass of a transient writing it in part gets a discard at its entry; a first pass
/// that reads its content is refused. Fault seen failing: a partial first write left without
/// its discard, garbage left in the range.
#[test]
fn first_use_of_an_aliased_resource_initializes_it() -> Result<(), RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = output(&mut builder);
    let partial = builder.texture(name_key("partial"), &whole(TextureFormat::Rgba8Unorm));
    let mut write = builder.pass(name_key("write"));
    write.storage_write(partial, ReadStage::Compute, None);
    write.record(Box::new(Nothing));
    copy(&mut builder, "present", partial, out);
    let form = compiled(builder.finish()?, &input(ApiFamily::Vulkan))?;
    assert!(
        form.entry_at(position(&form, "write"))
            .iter()
            .any(|cut| matches!(cut, FormCut::Discard { resource: 1 })),
        "a partial first write is preceded by a discard"
    );
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = output(&mut builder);
    let reread = builder.texture(name_key("reread"), &whole(TextureFormat::Rgba8Unorm));
    let mut both = builder.pass(name_key("both"));
    both.storage_rw(reread, ReadStage::Compute, None);
    both.record(Box::new(Nothing));
    copy(&mut builder, "present", reread, out);
    assert!(matches!(
        compiled(builder.finish()?, &input(ApiFamily::Vulkan)),
        Err(RenderGraphError::AliasedReadUninitialized { .. })
    ));
    Ok(())
}

/// An optional pass whose group reaches the output without a fallback is refused; with a pass
/// that clears the output, its group holds what reads its transients. Fault seen failing: the
/// group of the optional pass without its reader.
#[test]
fn optional_pass_skips_its_group() -> Result<(), RenderGraphError> {
    let declare = |fallback: bool| -> Result<PassSet, RenderGraphError> {
        let mut builder = PassSetBuilder::new(ContributionId(1), 0);
        let out = output(&mut builder);
        let glow = builder.texture(name_key("glow"), &whole(TextureFormat::Rgba8Unorm));
        if fallback {
            clear(&mut builder, "clear", out);
        }
        let mut make = builder.pass(name_key("glow_make"));
        make.color(glow, LoadAction::Clear([0.0; 4]), StoreAction::Store);
        make.optional();
        make.record(Box::new(Nothing));
        copy(&mut builder, "glow_add", glow, out);
        builder.finish()
    };
    assert!(matches!(
        compiled(declare(false)?, &input(ApiFamily::Metal)),
        Err(RenderGraphError::OptionalReachesOutput { .. })
    ));
    let form = compiled(declare(true)?, &input(ApiFamily::Metal))?;
    let make = position(&form, "glow_make");
    let add = t3dd_base::saturated_u32(position(&form, "glow_add"));
    assert!(
        form.group_at(make).contains(&add),
        "the reader of the glow is in its group"
    );
    Ok(())
}

/// Coarse cuts compile a form the strict replay accepts. Fault seen failing: the first pass of
/// a coarse form left without a wait on the image before.
#[test]
fn coarse_cuts_compile_a_correct_form() -> Result<(), RenderGraphError> {
    for api in [ApiFamily::Metal, ApiFamily::Vulkan, ApiFamily::D3d12] {
        let form = compiled(
            chain(ReadStage::Fragment),
            &CompileInput {
                cuts: CutsMode::Coarse,
                ..input(api)
            },
        )?;
        assert!(replay(&form).is_empty(), "{api:?}: {:?}", replay(&form));
    }
    Ok(())
}

/// The strict replay sees a cut missing. Fault seen failing: a replay that accepts a form whose
/// reader does not wait.
#[test]
fn replay_sees_a_missing_cut() -> Result<(), RenderGraphError> {
    let mut form = compiled(chain(ReadStage::Fragment), &input(ApiFamily::Vulkan))?;
    form.cuts
        .retain(|cut| !matches!(cut, FormCut::Stages { .. }));
    // The ranges of the cuts of each pass no longer hold: the replay reads them as they are.
    let findings = replay(&form);
    assert!(
        findings.iter().any(|finding| matches!(
            finding,
            ReplayFinding::MissingCut { .. }
                | ReplayFinding::WrongLayout { .. }
                | ReplayFinding::AliasWithoutCut { .. }
        )),
        "the replay finds the form wrong"
    );
    Ok(())
}

/// A tiny generator of numbers, of a fixed seed: the same graphs at each run.
struct Draws(u64);

impl Draws {
    /// The next number under `bound`.
    fn below(&mut self, bound: u32) -> u32 {
        // The sequence of the one mixer of the foundation (SplitMix64).
        let drawn = t3dd_base::mix::next(&mut self.0);
        u32::try_from(drawn % u64::from(bound.max(1))).unwrap_or(0)
    }
}

/// A graph drawn from `draws`: transients written then read at random stages, some of several
/// levels read one level at a time, the last copied into the output. When it `skips`, the output is
/// cleared first and drawn over by some passes, some transients are exported, and some passes are
/// optional or keep what they wrote.
fn drawn(draws: &mut Draws, skips: bool) -> Result<PassSet, RenderGraphError> {
    let formats = [
        TextureFormat::Rgba8Unorm,
        TextureFormat::Rgba16Float,
        TextureFormat::R32Float,
    ];
    let stages = [
        ReadStage::Vertex,
        ReadStage::Fragment,
        ReadStage::Compute,
        ReadStage::Any,
    ];
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = output(&mut builder);
    let count = 4 + draws.below(if skips { 4 } else { 8 });
    if skips {
        clear(&mut builder, "base", out);
    }
    let mut made: Vec<(DeclaredTexture, u32)> = Vec::new();
    for pass in 0..count {
        let mips = 1 + draws.below(3);
        let format = formats[usize::try_from(draws.below(3)).unwrap_or(0)];
        let target = builder.texture(
            name_key(&format!("t{pass}")),
            &DeclaredTextureDesc {
                mips,
                ..scaled(format, 250 * (1 + draws.below(4)))
            },
        );
        let reads: Vec<(DeclaredTexture, u32, ReadStage, u32)> = (0..draws.below(3))
            .filter_map(|_| {
                let pick =
                    usize::try_from(draws.below(u32::try_from(made.len()).unwrap_or(1).max(1)))
                        .ok()?;
                let (texture, levels) = *made.get(pick)?;
                let stage = stages[usize::try_from(draws.below(4)).unwrap_or(0)];
                Some((texture, levels, stage, draws.below(levels)))
            })
            .collect();
        let compute = draws.below(2) == 0;
        // Now and then, a texture made before is drawn over, its content kept: a write after
        // the reads of the passes before.
        let over = if made.is_empty() || draws.below(3) != 0 {
            None
        } else {
            let pick = usize::try_from(draws.below(u32::try_from(made.len()).unwrap_or(1))).ok();
            pick.and_then(|pick| made.get(pick).copied())
                .filter(|(texture, _)| !reads.iter().any(|read| read.0 == *texture))
        };
        let exported = skips && draws.below(4) == 0;
        if exported {
            builder.export_texture(target, Use::CopySource)?;
        }
        let shown = skips && !compute && draws.below(3) == 0;
        let skipped = if skips { draws.below(5) } else { 4 };
        let mut declared = builder.pass(name_key(&format!("p{pass}")));
        match skipped {
            0 | 1 => {
                declared.optional();
            }
            2 => {
                declared.keeps_output();
            }
            _ => {}
        }
        if shown {
            declared.color(out, LoadAction::Load, StoreAction::Store);
        }
        for (texture, levels, stage, level) in reads {
            let range = (levels > 1).then_some(SubresourceRange {
                first_mip: level,
                mips: 1,
                first_layer: 0,
                layers: 1,
            });
            declared.sample(texture, stage, range);
        }
        if let Some((texture, _)) = over {
            declared.color(texture, LoadAction::Load, StoreAction::Store);
        }
        if compute {
            let token = declared.storage_write(target, ReadStage::Compute, None);
            declared.full_write(token.token());
        } else {
            declared.color(target, LoadAction::DontCare, StoreAction::Store);
        }
        declared.record(Box::new(Nothing));
        made.push((target, mips));
    }
    let mut last = builder.pass(name_key("present"));
    for (texture, _) in &made {
        last.copy_from(DeclaredResource::Texture(*texture));
    }
    last.copy_to(DeclaredResource::Texture(out));
    last.record(Box::new(Nothing));
    builder.finish()
}

/// Every form compiled from drawn graphs, for every API, both orders, both modes of cuts, with
/// and without the sharing of memory, replays right against the strict model. Fault seen
/// failing: the write after a read of a shared range left without its wait.
#[test]
fn strict_replay_accepts_every_compiled_form() -> Result<(), RenderGraphError> {
    let mut draws = Draws(0x7233_d000_0001);
    for _ in 0..48 {
        let set = drawn(&mut draws, false)?;
        for api in [
            ApiFamily::Metal,
            ApiFamily::Vulkan,
            ApiFamily::D3d12,
            ApiFamily::WebGpu,
        ] {
            for order in [OrderMode::Memory, OrderMode::Declared] {
                for cuts in [CutsMode::Precise, CutsMode::Coarse] {
                    for alias in [true, false] {
                        let form = compile(
                            core::slice::from_ref(&set),
                            &CompileInput {
                                order,
                                cuts,
                                alias,
                                ..input(api)
                            },
                            &Texels,
                        )?;
                        let findings = replay(&form);
                        assert!(
                            findings.is_empty(),
                            "{api:?} {order:?} {cuts:?} alias {alias}: {findings:?}"
                        );
                        assert!(form.arena_bytes() >= form.lower_bound());
                    }
                }
            }
        }
    }
    Ok(())
}

/// Every form compiled from drawn graphs whose passes an image may skip replays right for every set
/// of the passes skipped, after an image that ran them all and after one that skipped the same.
/// Fault seen failing: each cut posed as if every pass before it ran.
#[test]
fn drawn_forms_are_right_whatever_is_skipped() -> Result<(), RenderGraphError> {
    let mut draws = Draws(0x7233_d000_0153);
    let mut played = 0;
    for drawn_at in 0..400 {
        let set = drawn(&mut draws, true)?;
        match right_whatever_is_skipped(&set) {
            Ok(()) => played += 1,
            // An optional pass whose group writes the output last: refused, as it must.
            Err(RenderGraphError::OptionalReachesOutput { .. }) => {}
            Err(error) => panic!("graph {drawn_at}: {error:?}"),
        }
    }
    assert!(played > 100, "{played} graphs played alone");
    Ok(())
}

/// A name given twice, an anchor that names nothing, a cycle of anchors, an export never
/// written: each refused by its code. Fault seen failing: a cycle of anchors that loops.
#[test]
fn bad_declarations_are_refused_by_their_code() -> Result<(), RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    builder.texture(name_key("same"), &whole(TextureFormat::Rgba8Unorm));
    builder.texture(name_key("same"), &whole(TextureFormat::Rgba8Unorm));
    assert!(matches!(
        builder.finish(),
        Err(RenderGraphError::NameTaken { .. })
    ));

    let cyclic = |first_after: &str| -> Result<PassSet, RenderGraphError> {
        let mut builder = PassSetBuilder::new(ContributionId(1), 0);
        let out = output(&mut builder);
        let mut first = builder.pass(name_key("first"));
        first.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
        first.anchor_after(name_key(first_after));
        first.record(Box::new(Nothing));
        let mut second = builder.pass(name_key("second"));
        second.color(out, LoadAction::Load, StoreAction::Store);
        second.record(Box::new(Nothing));
        builder.finish()
    };
    assert!(matches!(
        compiled(cyclic("second")?, &input(ApiFamily::Metal)),
        Err(RenderGraphError::Cycle { .. })
    ));
    assert!(matches!(
        compiled(cyclic("nobody")?, &input(ApiFamily::Metal)),
        Err(RenderGraphError::UnknownAnchor { .. })
    ));

    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let view = builder.texture(name_key("view"), &whole(TextureFormat::Rgba8Unorm));
    builder.export_texture(view, Use::Sampled(ReadStage::Fragment))?;
    assert!(matches!(
        compiled(builder.finish()?, &input(ApiFamily::Metal)),
        Err(RenderGraphError::ExportNeverWritten { .. })
    ));
    Ok(())
}

/// Under coarse cuts, the first pass of the image waits for everything before it too: the
/// arena and the imports are shared with the image before. Fault seen failing: the first pass
/// of a coarse form left without its cut « everything before everything ».
#[test]
fn coarse_first_pass_waits_for_the_image_before() -> Result<(), RenderGraphError> {
    let form = compiled(
        chain(ReadStage::Fragment),
        &CompileInput {
            cuts: CutsMode::Coarse,
            ..input(ApiFamily::Vulkan)
        },
    )?;
    assert!(
        form.entry_at(0).iter().any(|cut| matches!(
            cut,
            FormCut::Stages { before, after, .. }
                if *before == StageMask::ALL && *after == StageMask::ALL
        )),
        "{:?}",
        form.entry_at(0)
    );
    Ok(())
}

/// A texture used on one level of its own levels never gets a cut of layout over an empty
/// range: the layouts are tracked over the levels and layers it has, never past them. Fault
/// seen failing: the map of the layouts started over every level, its parts past the texture
/// turned into cuts of no level.
#[test]
fn layout_cuts_never_name_an_empty_range() -> Result<(), RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = output(&mut builder);
    let view = builder.texture(name_key("view"), &whole(TextureFormat::Rgba8Unorm));
    builder.export_texture(view, Use::Sampled(ReadStage::Fragment))?;
    let mut write = builder.pass(name_key("write"));
    let token = write.storage_write(view, ReadStage::Compute, None);
    write.full_write(token.token());
    write.record(Box::new(Nothing));
    let mut read = builder.pass(name_key("read"));
    read.sample(
        view,
        ReadStage::Fragment,
        Some(SubresourceRange::FIRST_LEVEL),
    );
    read.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    read.record(Box::new(Nothing));
    let form = compiled(builder.finish()?, &input(ApiFamily::Vulkan))?;
    let empty: Vec<&FormCut> = form
        .cuts
        .iter()
        .filter(|cut| {
            matches!(cut, FormCut::Layout { range, .. } if range.mips == 0 || range.layers == 0)
        })
        .collect();
    assert!(empty.is_empty(), "{empty:?}");
    assert!(replay(&form).is_empty(), "{:?}", replay(&form));
    Ok(())
}

/// An exported texture a pass of the image also reads: the first write of the next image waits for
/// that read too, not for the use outside alone. Fault to see failing: the use outside taken as the
/// only reader since the last write, the copy of the image before left without a cut.
#[test]
fn the_first_write_waits_for_the_last_reads_of_the_image_before() -> Result<(), RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = output(&mut builder);
    let view = builder.texture(name_key("view"), &whole(TextureFormat::Rgba8Unorm));
    builder.export_texture(view, Use::Sampled(ReadStage::Fragment))?;
    let mut draw = builder.pass(name_key("draw"));
    draw.color(view, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    draw.record(Box::new(Nothing));
    copy(&mut builder, "read", view, out);
    let form = compiled(builder.finish()?, &input(ApiFamily::Metal))?;
    let waits = |stage| {
        let cuts = form.entry_at(position(&form, "draw"));
        cuts.iter()
            .any(|cut| matches!(cut, FormCut::Stages { before, .. } if before.contains(stage)))
    };
    assert!(waits(StageMask::COPY), "{:?}", form.entry_at(0));
    assert!(waits(Use::Sampled(ReadStage::Fragment).access().stages));
    // And for the write before those reads: the pass that reads may have been skipped.
    let written = form.entry_at(position(&form, "draw")).iter().any(|cut| {
        matches!(cut, FormCut::Stages { before_access, .. }
            if before_access.contains(AccessMask::COLOR_WRITE))
    });
    assert!(written, "{:?}", form.entry_at(0));
    assert!(replay(&form).is_empty(), "{:?}", replay(&form));
    Ok(())
}

/// An exported buffer no pass of the image reads: its first write waits for its write in the image
/// before, the accesses of that write named, since the use outside is declared by nobody. Fault seen
/// failing: the use outside taken alone, the card refused each image after the first
/// (`gpu.cut_missing`).
#[test]
fn the_first_write_waits_for_the_write_of_the_image_before() -> Result<(), RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let kept = builder.buffer(name_key("kept"), &DeclaredBufferDesc { bytes: 16 });
    builder.export_buffer(kept, Use::CopySource)?;
    let mut fill = builder.pass(name_key("fill"));
    let _ = fill.copy_to(DeclaredResource::Buffer(kept));
    fill.record(Box::new(Nothing));
    let form = compiled(builder.finish()?, &input(ApiFamily::Metal))?;
    let entry = form.entry_at(position(&form, "fill"));
    let waits = entry.iter().any(|cut| {
        matches!(cut, FormCut::Stages { before, before_access, .. }
            if before.contains(StageMask::COPY)
                && before_access.contains(AccessMask::COPY_WRITE))
    });
    assert!(waits, "{entry:?}");
    assert!(replay(&form).is_empty(), "{:?}", replay(&form));
    Ok(())
}

/// What a pass that keeps its output writes enters each image as its last use left it, never as
/// a content « undefined » that a layout from nothing would throw away. Fault seen failing: the
/// output kept read as undefined at the next image, its content lost under Vulkan.
#[test]
fn a_kept_output_enters_by_its_last_use() -> Result<(), RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = output(&mut builder);
    let view = builder.texture(name_key("view"), &whole(TextureFormat::Rgba8Unorm));
    let mut draw = builder.pass(name_key("draw"));
    draw.color(view, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    draw.keeps_output();
    draw.record(Box::new(Nothing));
    copy(&mut builder, "present", view, out);
    let form = compiled(builder.finish()?, &input(ApiFamily::Vulkan))?;
    let view = form
        .resources
        .iter()
        .find(|resource| resource.name == name_key("view"))
        .unwrap_or_else(|| panic!("the view is a resource"));
    assert_eq!(view.leave, Some(Use::CopySource), "its last use, the copy");
    let undefined = form.entry_at(position(&form, "draw")).iter().any(|cut| {
        matches!(
            cut,
            FormCut::Layout {
                from: Layout::Undefined,
                ..
            }
        )
    });
    assert!(!undefined, "{:?}", form.entry_at(0));
    assert!(replay(&form).is_empty(), "{:?}", replay(&form));
    Ok(())
}

/// A texture exported to be shown may also be copied outside the graph, said once, without a pass that
/// names a copy; one that does not leave the graph is refused. Fault to see failing: the use left out
/// of those the texture is made for, and a command that writes the image to a file refused by the card.
#[test]
fn a_texture_shown_may_be_copied_outside() -> Result<(), RenderGraphError> {
    let usage = |copied: bool| {
        let mut builder = PassSetBuilder::new(ContributionId(1), 0);
        let out = output(&mut builder);
        let view = builder.texture(name_key("view"), &whole(TextureFormat::Rgba8Unorm));
        assert!(matches!(
            builder.copied_outside(view),
            Err(RenderGraphError::NotExportable { .. })
        ));
        builder.export_texture(view, Use::Sampled(ReadStage::Fragment))?;
        if copied {
            builder.copied_outside(view)?;
        }
        clear(&mut builder, "draw", view);
        clear(&mut builder, "show", out);
        let form = compiled(builder.finish()?, &input(ApiFamily::Vulkan))?;
        let shape = form
            .resources
            .iter()
            .find(|resource| resource.name == name_key("view"))
            .and_then(|resource| resource.shape);
        match shape {
            Some(ResourceShape::Texture { usage, .. }) => {
                Ok::<_, RenderGraphError>(usage.contains(TextureUsage::COPY_SOURCE))
            }
            _ => panic!("the view is sized"),
        }
    };
    assert_eq!((usage(false)?, usage(true)?), (false, true));
    Ok(())
}

/// The uses of the card of a history hold what both of its layers are used for, and those of an
/// export what it leaves for. Fault seen failing: the layer of the image before sampled from a
/// texture made for writes alone, an export read outside from a texture not made to be read.
#[test]
fn a_texture_is_made_for_its_leave_and_its_twin_layer() -> Result<(), RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = output(&mut builder);
    let history = builder.history(name_key("taa"), &whole(TextureFormat::Rgba16Float), 2);
    let view = builder.texture(name_key("view"), &whole(TextureFormat::Rgba8Unorm));
    builder.export_texture(view, Use::CopySource)?;
    let mut resolve = builder.pass(name_key("resolve"));
    resolve.previous(history, ReadStage::Compute);
    resolve.current(history);
    resolve.record(Box::new(Nothing));
    clear(&mut builder, "draw", view);
    clear(&mut builder, "show", out);
    let form = compiled(builder.finish()?, &input(ApiFamily::Vulkan))?;
    let usage_of = |name: &str| {
        form.resources
            .iter()
            .find_map(|resource| match resource.shape {
                Some(ResourceShape::Texture { usage, .. }) if resource.name == name_key(name) => {
                    Some(usage)
                }
                _ => None,
            })
            .unwrap_or_else(|| panic!("{name} is sized"))
    };
    let taa = usage_of("taa");
    assert!(taa.contains(TextureUsage::SHADER_READ), "{taa:?}");
    assert!(taa.contains(TextureUsage::SHADER_WRITE), "{taa:?}");
    let view = usage_of("view");
    assert!(view.contains(TextureUsage::COPY_SOURCE), "{view:?}");
    Ok(())
}

/// A change of layout between two reads waits for the first read, as a write would: the layout
/// is rewritten under it. The same toward the layout of the presentation. Fault seen failing: a
/// texture moved from a read by the fragments to the source of a copy while the fragments still
/// read it.
#[test]
fn a_change_of_layout_waits_like_a_write() -> Result<(), RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = output(&mut builder);
    let scene = builder.texture(name_key("scene"), &whole(TextureFormat::Rgba8Unorm));
    let blurred = builder.texture(name_key("blurred"), &whole(TextureFormat::Rgba8Unorm));
    clear(&mut builder, "draw", scene);
    blit_pass(&mut builder, "blur", scene, blurred);
    let mut both = builder.pass(name_key("both"));
    both.copy_from(DeclaredResource::Texture(scene));
    both.copy_from(DeclaredResource::Texture(blurred));
    both.copy_to(DeclaredResource::Texture(out));
    both.record(Box::new(Nothing));
    let form = compiled(
        builder.finish()?,
        &CompileInput {
            order: OrderMode::Declared,
            ..input(ApiFamily::Vulkan)
        },
    )?;
    let waits = form.entry_at(position(&form, "both")).iter().any(
        |cut| matches!(cut, FormCut::Stages { before, .. } if before.contains(StageMask::FRAGMENT)),
    );
    assert!(waits, "{:?}", form.entry_at(position(&form, "both")));
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let shown = builder.import_texture(
        name_key("shown"),
        ImportedTexture::Fixed {
            texture: TextureId::from_raw(handle_at(2)),
            version: VersionCell::new(),
        },
        Use::Sampled(ReadStage::Fragment),
        Use::Present,
    );
    let out = output(&mut builder);
    copy(&mut builder, "present", shown, out);
    let form = compiled(builder.finish()?, &input(ApiFamily::Vulkan))?;
    let leaves = form.exit_at(0).iter().any(
        |cut| matches!(cut, FormCut::Stages { before, .. } if before.contains(StageMask::COPY)),
    );
    assert!(leaves, "{:?}", form.exit_at(0));
    assert!(replay(&form).is_empty(), "{:?}", replay(&form));
    Ok(())
}

/// A transient that takes bytes held before by two others names neither: its cut of alias
/// waits for everything before. Fault seen failing: the latest of the two named, the bytes of
/// the other left unordered.
#[test]
fn an_alias_over_two_occupants_names_none() -> Result<(), RenderGraphError> {
    let (form, big) = half_alias_form(&["one", "two"])?;
    let placed = |name| placed(&form, name);
    assert!(placed("big").overlaps(placed("one")) && placed("big").overlaps(placed("two")));
    assert_eq!(
        grow_alias(&form, big),
        Some(None),
        "{:?}",
        form.entry_at(position(&form, "grow"))
    );
    Ok(())
}

/// A resource that leaves the image after a read carries to its exit the writes made before:
/// the use outside sees them. Fault seen failing: an export written then read leaves with no
/// access made visible to its reader outside.
#[test]
fn a_resource_read_last_leaves_with_its_writes() -> Result<(), RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = output(&mut builder);
    let view = builder.texture(name_key("view"), &whole(TextureFormat::Rgba8Unorm));
    builder.export_texture(view, Use::CopySource)?;
    clear(&mut builder, "draw", view);
    blit_pass(&mut builder, "show", view, out);
    let form = compiled(builder.finish()?, &input(ApiFamily::Vulkan))?;
    let carried = form
        .exit_at(position(&form, "show"))
        .iter()
        .any(|cut| match cut {
            FormCut::Stages {
                before_access,
                after_access,
                ..
            } => {
                before_access.contains(AccessMask::COLOR_WRITE)
                    && after_access.contains(AccessMask::COPY_READ)
            }
            _ => false,
        });
    assert!(carried, "{:?}", form.exit_at(position(&form, "show")));
    assert!(replay(&form).is_empty(), "{:?}", replay(&form));
    Ok(())
}

/// Every transient placed carries its cut of alias at its first pass, even one whose bytes no
/// other transient of its form shares: its object is shared by every image in flight, whatever
/// the scope of its arena; the strict replay sees one missing. Fault seen failing: in an arena of
/// the output's own, a transient alone in its bytes left without a cut, its image racing the
/// image before on the same object.
#[test]
fn every_placed_transient_carries_its_alias() -> Result<(), RenderGraphError> {
    let alone = CompileInput {
        alias: false,
        arena: crate::policy::ArenaScope::Device,
        ..input(ApiFamily::D3d12)
    };
    let mut form = compiled(chain(ReadStage::Fragment), &alone)?;
    let placed = form
        .resources
        .iter()
        .filter(|resource| resource.placed.is_some())
        .count();
    let aliases = form
        .cuts
        .iter()
        .filter(|cut| matches!(cut, FormCut::Alias { .. }))
        .count();
    assert_eq!(aliases, placed, "one cut of alias per transient placed");
    assert!(replay(&form).is_empty(), "{:?}", replay(&form));
    form.cuts
        .retain(|cut| !matches!(cut, FormCut::Alias { .. }));
    let findings = replay(&form);
    assert!(
        findings
            .iter()
            .any(|finding| matches!(finding, ReplayFinding::AliasWithoutCut { .. })),
        "{findings:?}"
    );
    Ok(())
}

/// The strict replay says each wrong layout once per pass and resource. Fault seen failing: one
/// finding per use, a pass that samples two levels said twice.
#[test]
fn replay_says_a_wrong_layout_once() -> Result<(), RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let mips = builder.texture(
        name_key("chain"),
        &DeclaredTextureDesc {
            mips: 4,
            ..whole(TextureFormat::Rgba16Float)
        },
    );
    let out = output(&mut builder);
    let mut fill = builder.pass(name_key("fill"));
    let token = fill.storage_write(mips, ReadStage::Compute, None);
    fill.full_write(token.token());
    fill.record(Box::new(Nothing));
    let mut read = builder.pass(name_key("read"));
    for level in 0..2 {
        read.sample(
            mips,
            ReadStage::Compute,
            Some(SubresourceRange {
                first_mip: level,
                mips: 1,
                first_layer: 0,
                layers: 1,
            }),
        );
    }
    read.copy_to(DeclaredResource::Texture(out));
    read.record(Box::new(Nothing));
    let mut form = compiled(builder.finish()?, &input(ApiFamily::Vulkan))?;
    form.cuts
        .retain(|cut| !matches!(cut, FormCut::Layout { .. }));
    let findings = replay(&form);
    let mut seen = Vec::new();
    for finding in &findings {
        assert!(!seen.contains(finding), "{findings:?}");
        seen.push(*finding);
    }
    assert!(!findings.is_empty());
    Ok(())
}

/// A declaration of concurrent writes that names no pass is refused. Fault seen failing: the
/// unknown name dropped, the writes ordered without the author knowing.
#[test]
fn concurrent_writes_with_an_unknown_pass_are_refused() -> Result<(), RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = output(&mut builder);
    let mut first = builder.pass(name_key("first"));
    first.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    first.concurrent_writes(name_key("nobody"));
    first.record(Box::new(Nothing));
    assert!(matches!(
        compiled(builder.finish()?, &input(ApiFamily::Metal)),
        Err(RenderGraphError::UnknownAnchor { .. })
    ));
    Ok(())
}

/// A buffer written in part by its first pass gets no discard: no API reads one on a buffer.
/// Fault seen failing: a discard of a buffer compiled, then dropped at the binding.
#[test]
fn a_buffer_is_never_discarded() -> Result<(), RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = output(&mut builder);
    let data = builder.buffer(
        name_key("data"),
        &crate::declare::DeclaredBufferDesc { bytes: 4_096 },
    );
    let mut write = builder.pass(name_key("write"));
    write.storage_write_buffer(data, ReadStage::Compute);
    write.record(Box::new(Nothing));
    let mut read = builder.pass(name_key("read"));
    read.storage_read_buffer(data, ReadStage::Compute);
    read.copy_to(DeclaredResource::Texture(out));
    read.record(Box::new(Nothing));
    let form = compiled(builder.finish()?, &input(ApiFamily::Vulkan))?;
    assert!(
        !form
            .cuts
            .iter()
            .any(|cut| matches!(cut, FormCut::Discard { .. })),
        "{:?}",
        form.cuts
    );
    Ok(())
}

/// An unordered read takes the general layout a storage view asks, as an unordered write: no
/// change of layout between them. Fault seen failing: a storage read in the layout of a filtered
/// read, refused by the API.
#[test]
fn a_storage_read_takes_the_general_layout() -> Result<(), RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = output(&mut builder);
    let data = builder.texture(name_key("data"), &whole(TextureFormat::R32Float));
    let mut write = builder.pass(name_key("write"));
    let token = write.storage_write(data, ReadStage::Compute, None);
    write.full_write(token.token());
    write.record(Box::new(Nothing));
    let mut read = builder.pass(name_key("read"));
    read.storage_read(data, ReadStage::Compute, None);
    read.copy_to(DeclaredResource::Texture(out));
    read.record(Box::new(Nothing));
    let form = compiled(builder.finish()?, &input(ApiFamily::Vulkan))?;
    let reader = position(&form, "read");
    assert!(
        form.uses_at(reader)
            .iter()
            .any(|used| used.resource == 1 && used.access.layout == Layout::General)
    );
    assert!(
        !form
            .entry_at(reader)
            .iter()
            .any(|cut| matches!(cut, FormCut::Layout { resource: 1, .. })),
        "{:?}",
        form.entry_at(reader)
    );
    Ok(())
}

/// A depth bound read only but cleared at its load is written whole: what reads it before
/// waits for nothing it writes, and it initializes the range. Fault seen failing: a cleared depth
/// taken for a read, the write of its clear left unordered after the passes that read it.
#[test]
fn a_cleared_depth_read_only_is_a_write() -> Result<(), RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = output(&mut builder);
    let depth = builder.texture(name_key("depth"), &whole(TextureFormat::Depth32Float));
    let mut test = builder.pass(name_key("test"));
    test.depth(
        depth,
        LoadAction::Clear([1.0; 4]),
        StoreAction::Store,
        false,
    );
    test.color(out, LoadAction::Clear([0.0; 4]), StoreAction::Store);
    test.record(Box::new(Nothing));
    let form = compiled(builder.finish()?, &input(ApiFamily::Vulkan))?;
    let used = form
        .uses_at(0)
        .iter()
        .find(|used| used.resource == 1)
        .map(|used| used.access)
        .unwrap_or_else(|| panic!("the depth is used"));
    assert!(used.writes && used.whole && !used.reads, "{used:?}");
    Ok(())
}

/// An unordered write may name one level: its interval is that level alone. A pass without
/// uses is a compute pass, never a copy. Fault seen failing: a storage write on a level taken for
/// the whole texture; an empty pass encoded as a copy.
#[test]
fn a_storage_use_takes_a_range_and_an_empty_pass_computes() -> Result<(), RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = output(&mut builder);
    let chain = builder.texture(
        name_key("chain"),
        &DeclaredTextureDesc {
            mips: 4,
            ..whole(TextureFormat::Rgba16Float)
        },
    );
    let level = SubresourceRange {
        first_mip: 2,
        mips: 1,
        first_layer: 0,
        layers: 1,
    };
    let mut fill = builder.pass(name_key("fill"));
    fill.storage_write(chain, ReadStage::Compute, Some(level));
    fill.record(Box::new(Nothing));
    let mut read = builder.pass(name_key("read"));
    read.sample(chain, ReadStage::Compute, Some(level));
    read.copy_to(DeclaredResource::Texture(out));
    read.anchor_after(name_key("idle"));
    read.record(Box::new(Nothing));
    let idle = builder.pass(name_key("idle"));
    idle.record(Box::new(Nothing));
    let set = builder.finish()?;
    let empty = set
        .passes
        .iter()
        .find(|pass| pass.name == name_key("idle"))
        .map(|pass| crate::declare::pass_kind(pass.uses.iter()));
    assert_eq!(empty, Some(PassKind::Compute));
    let form = compiled(set, &input(ApiFamily::Vulkan))?;
    let filled = form
        .uses_at(position(&form, "fill"))
        .iter()
        .find(|used| used.resource == 1)
        .map(|used| used.interval)
        .unwrap_or_else(|| panic!("the chain is written"));
    assert_eq!(filled.mips, [2, 3]);
    Ok(())
}

/// A use of a resource the contribution does not hold is refused by its own code. Fault seen
/// failing: an unknown rank refused as a resource of the wrong kind.
#[test]
fn a_use_of_an_unknown_resource_is_refused_by_its_code() {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let mut other = PassSetBuilder::new(ContributionId(2), 0);
    let stranger = other.texture(name_key("stranger"), &whole(TextureFormat::Rgba8Unorm));
    let mut pass = builder.pass(name_key("pass"));
    pass.sample(stranger, ReadStage::Fragment, None);
    pass.record(Box::new(Nothing));
    assert!(matches!(
        builder.finish(),
        Err(RenderGraphError::UnknownResource)
    ));
}

/// A resource that leaves for a use that rewrites it waits for every read since its last write,
/// not only for its last pass: two reads in a row have no cut between them. Fault seen failing:
/// the exit waiting for the last pass and the last write alone, the read of the pass before
/// racing the write outside.
#[test]
fn a_rewriting_leave_waits_for_every_read_since_the_write() -> Result<(), RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = output(&mut builder);
    let view = builder.texture(name_key("view"), &whole(TextureFormat::Rgba8Unorm));
    builder.export_texture(view, Use::StorageWrite(ReadStage::Compute))?;
    clear(&mut builder, "draw", view);
    blit_pass(&mut builder, "first", view, out);
    let mut second = builder.pass(name_key("second"));
    second.sample(view, ReadStage::Vertex, None);
    second.color(out, LoadAction::Load, StoreAction::Store);
    second.record(Box::new(Nothing));
    let form = compiled(
        builder.finish()?,
        &CompileInput {
            order: OrderMode::Declared,
            ..input(ApiFamily::Vulkan)
        },
    )?;
    let waits = form.exit_at(position(&form, "second")).iter().any(
        |cut| matches!(cut, FormCut::Stages { before, .. } if before.contains(StageMask::FRAGMENT)),
    );
    assert!(waits, "{:?}", form.exit_at(position(&form, "second")));
    assert!(replay(&form).is_empty(), "{:?}", replay(&form));
    Ok(())
}

/// A transient that takes bytes held before by one other names it only when that one held all
/// of them. Fault seen failing: an occupant of a part of the bytes named, the rest of them left
/// unordered after what held them in the image before.
#[test]
fn an_alias_names_an_occupant_only_of_all_its_bytes() -> Result<(), RenderGraphError> {
    let (form, big) = half_alias_form(&["one"])?;
    let placed = |name| placed(&form, name);
    assert!(placed("big").overlaps(placed("one")) && !placed("one").covers(placed("big")));
    assert_eq!(
        grow_alias(&form, big),
        Some(None),
        "{:?}",
        form.entry_at(position(&form, "grow"))
    );
    Ok(())
}

/// A range on an import is refused by its own code: the graph does not hold the levels of an
/// import. Fault seen failing: a range on an import cut as if it had one level and one layer,
/// its cut of layout over a range it may not have.
#[test]
fn a_range_on_an_import_is_refused() {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = output(&mut builder);
    let mut pass = builder.pass(name_key("read"));
    pass.sample(
        out,
        ReadStage::Fragment,
        Some(SubresourceRange {
            first_mip: 1,
            mips: 1,
            first_layer: 0,
            layers: 1,
        }),
    );
    pass.record(Box::new(Nothing));
    assert!(matches!(
        builder.finish(),
        Err(RenderGraphError::RangeOnImport { .. })
    ));
}

/// In an arena per image in flight, which no other image touches, a transient alone in its bytes
/// carries no cut of alias and its passes keep a tape per region of the upload ring (each region
/// its own objects, whatever the images in flight of the output); one whose bytes another of the
/// image shares carries its cut. Fault seen failing: the transients of an arena per image named
/// alike at every case, a tape kept for the objects of another case.
#[test]
fn an_arena_per_image_has_its_objects_per_case() -> Result<(), RenderGraphError> {
    let per_image = CompileInput {
        arena: crate::policy::ArenaScope::Image,
        alias: false,
        images_in_flight: 2,
        regions: 3,
        ..input(ApiFamily::D3d12)
    };
    let form = compiled(chain(ReadStage::Fragment), &per_image)?;
    assert!(
        !form
            .cuts
            .iter()
            .any(|cut| matches!(cut, FormCut::Alias { .. })),
        "no other image touches its bytes"
    );
    assert_eq!(form.passes.first().map(|pass| pass.kept_places), Some(3));
    assert!(replay(&form).is_empty(), "{:?}", replay(&form));
    let shared = compiled(
        chain_of_three()?,
        &CompileInput {
            alias: true,
            ..per_image
        },
    )?;
    assert!(
        shared
            .cuts
            .iter()
            .any(|cut| matches!(cut, FormCut::Alias { .. })),
        "the bytes of the scene shared within the image"
    );
    assert!(replay(&shared).is_empty(), "{:?}", replay(&shared));
    Ok(())
}

/// Every combination of the settings of shape — the order, the cuts, the sharing of memory, the
/// scope of the arena — on every simulated column of capacities compiles forms the strict replay
/// accepts. Fault seen failing: a combination of an arena per image and precise cuts leaving a
/// transient of shared bytes without its cut of alias.
#[test]
fn every_setting_combination_compiles_the_strict_replay() -> Result<(), RenderGraphError> {
    let mut draws = Draws(0x7233_d000_0002);
    let sets: Vec<PassSet> = (0..12)
        .map(|_| drawn(&mut draws, false))
        .collect::<Result<_, _>>()?;
    for set in &sets {
        for api in [
            ApiFamily::Metal,
            ApiFamily::Vulkan,
            ApiFamily::D3d12,
            ApiFamily::Console,
            ApiFamily::WebGpu,
        ] {
            for order in [OrderMode::Memory, OrderMode::Declared] {
                for cuts in [CutsMode::Precise, CutsMode::Coarse] {
                    for alias in [true, false] {
                        for arena in [
                            crate::policy::ArenaScope::Device,
                            crate::policy::ArenaScope::Image,
                        ] {
                            let form = compile(
                                core::slice::from_ref(set),
                                &CompileInput {
                                    order,
                                    cuts,
                                    alias,
                                    arena,
                                    ..input(api)
                                },
                                &Texels,
                            )?;
                            let findings = replay(&form);
                            assert!(
                                findings.is_empty(),
                                "{api:?} {order:?} {cuts:?} alias {alias} {arena:?}: {findings:?}"
                            );
                        }
                    }
                }
            }
        }
    }
    Ok(())
}

/// On one queue, two transients that share bytes never live at once: the placement keeps the
/// lives of the occupants of a range apart, on drawn graphs. The form on two queues, its lives
/// stretched to the point of synchronization, comes with the asynchronous queue. Fault seen
/// failing: two transients placed on the same bytes while both live.
#[test]
fn aliased_transients_on_two_queues_never_overlap_in_time() -> Result<(), RenderGraphError> {
    let mut draws = Draws(0x7233_d000_0003);
    for _ in 0..24 {
        let form = compiled(drawn(&mut draws, false)?, &input(ApiFamily::D3d12))?;
        for (one, first) in form.resources.iter().enumerate() {
            for second in form.resources.iter().skip(one + 1) {
                if let (Some(a), Some(b), Some(life_a), Some(life_b)) =
                    (first.placed, second.placed, first.life, second.life)
                {
                    assert!(
                        !(a.overlaps(b) && crate::compile::memory::meet(life_a, life_b)),
                        "{} and {} share bytes while both live",
                        first.name.as_str(),
                        second.name.as_str()
                    );
                }
            }
        }
    }
    Ok(())
}

/// The uses of buffers — an import, an export, indirect arguments, vertices, a storage read and
/// written — and a read of a target at the same pixel each give their access, and their form
/// replays right. Fault seen failing: a buffer imported or exported refused, an indirect read
/// waiting at the shaders rather than at the reading of the arguments.
#[test]
fn the_uses_of_buffers_and_of_a_local_read_give_their_access() -> Result<(), RenderGraphError> {
    // A buffer written read and written at its first pass, never initialized: refused.
    assert!(matches!(
        buffers_and_local_read(false).and_then(|set| compiled(set, &input(ApiFamily::Vulkan))),
        Err(RenderGraphError::AliasedReadUninitialized { .. })
            | Err(RenderGraphError::ReadBeforeWrite { .. })
    ));
    let form = compiled(buffers_and_local_read(true)?, &input(ApiFamily::Vulkan))?;
    let draw = position(&form, "draw");
    let stages: Vec<StageMask> = form
        .uses_at(draw)
        .iter()
        .map(|used| used.access.stages)
        .collect();
    assert!(stages.contains(&StageMask::INDIRECT), "{stages:?}");
    assert!(stages.contains(&StageMask::VERTEX), "{stages:?}");
    let shade = position(&form, "shade");
    assert!(
        form.uses_at(shade)
            .iter()
            .any(|used| used.access.layout == Layout::ColorTarget
                && used.access.reads
                && !used.access.writes)
    );
    let exported = form
        .resources
        .iter()
        .find(|resource| resource.name == name_key("vertices"))
        .map(|resource| (resource.leave, resource.exits));
    assert_eq!(exported, Some((Some(Use::VertexIndex), true)));
    assert!(replay(&form).is_empty(), "{:?}", replay(&form));
    Ok(())
}

/// An arena per image in flight weighs one arena per region of the upload ring: its bytes, its
/// budget and its warning count each. Fault seen failing: the arena of one case alone counted,
/// a form three times its arena found under the budget, its warning silent.
#[test]
fn an_arena_per_image_counts_every_case_against_the_budget() -> Result<(), RenderGraphError> {
    let shared = compiled(chain(ReadStage::Fragment), &input(ApiFamily::D3d12))?;
    let one = shared.arena_bytes();
    let kept = shared.kept_bytes();
    assert!(one > 0, "the chain has transients");
    let regions = 3;
    let per_image = |budget_bytes, warn_permille| CompileInput {
        arena: crate::policy::ArenaScope::Image,
        regions,
        budget_bytes,
        warn_permille,
        ..input(ApiFamily::D3d12)
    };
    let every = one * u64::from(regions) + kept;
    let form = compiled(chain(ReadStage::Fragment), &per_image(u64::MAX, 250))?;
    assert_eq!(form.arena_bytes(), one * u64::from(regions));
    assert_eq!(form.region_arena_bytes(), one, "what one region weighs");
    assert!(matches!(
        compiled(chain(ReadStage::Fragment), &per_image(every - 1, 250)),
        Err(RenderGraphError::MemoryOverBudget { bytes }) if bytes == every
    ));
    // A warning past half of a budget four times what one case weighs: silent for one case,
    // said for every case.
    assert!(one > kept, "the transients weigh more than what is kept");
    let budget = (one + kept) * 4;
    let warned = compiled(chain(ReadStage::Fragment), &per_image(budget, 500))?;
    assert!(warned.warns(), "{every} bytes against {budget}");
    Ok(())
}

/// The transients whose bytes another shares, found by one sort and one sweep, are those every
/// pair would find: a range nested under a longer one, a chain of ranges each meeting the next,
/// ranges of another class at the same offsets, a resource not placed.
/// Fault seen failing: a sweep that compared each range with the one before it only, a range
/// nested under a longer one past its neighbour left without its cut.
#[test]
fn aliased_ranges_are_found_by_one_sweep() {
    use crate::compile::cuts::aliased;
    use crate::compile::memory::Placed;
    use crate::policy::ArenaScope;
    let at = |class, offset, bytes| {
        Some(Placed {
            class,
            offset,
            bytes,
        })
    };
    let slots = [
        // A long range, then two under it that do not meet each other.
        at(0, 0, 100),
        at(0, 10, 10),
        at(0, 50, 10),
        // A chain: each meets the next.
        at(0, 200, 20),
        at(0, 210, 20),
        at(0, 225, 20),
        // Alone, right past the chain.
        at(0, 245, 5),
        // Another class at the same offsets: alone in its class.
        at(1, 0, 100),
        None,
    ];
    let pairs: Vec<bool> = slots
        .iter()
        .enumerate()
        .map(|(one, slot)| {
            slot.is_some_and(|mine| {
                slots.iter().enumerate().any(|(other, slot)| {
                    other != one && slot.is_some_and(|theirs| theirs.overlaps(mine))
                })
            })
        })
        .collect();
    assert_eq!(
        pairs,
        [true, true, true, true, true, true, false, false, false]
    );
    assert_eq!(aliased(slots.iter().copied(), ArenaScope::Image), pairs);
    let placed: Vec<bool> = slots.iter().map(Option::is_some).collect();
    assert_eq!(aliased(slots.iter().copied(), ArenaScope::Device), placed);
}

/// A current import read by a shader, or used as a depth target, refuses the compilation, the
/// pass and the import named: its cell holds no view. A copy and a colour target pass, and the
/// strict replay finds nothing. Fault seen failing: the check taken out, the shader given the
/// neutral texture without a word.
#[test]
fn a_shader_read_of_a_current_texture_is_refused() -> Result<(), RenderGraphError> {
    let compile_with = |uses: &dyn Fn(&mut PassSetBuilder, DeclaredTexture, DeclaredTexture)| {
        let mut builder = PassSetBuilder::new(ContributionId(1), 0);
        let shown = builder.import_texture(
            name_key("shown"),
            ImportedTexture::Current(TextureCell::new(FirstEntry::AsDeclared)),
            Use::CopySource,
            Use::CopySource,
        );
        let out = output(&mut builder);
        uses(&mut builder, shown, out);
        compiled(builder.finish()?, &input(ApiFamily::Vulkan))
    };
    let refusal = |pass: &str| {
        Some(RenderGraphError::CurrentImportUse {
            pass: name_key(pass),
            resource: name_key("shown"),
        })
    };
    let sampled = compile_with(&|builder, shown, out| blit_pass(builder, "read", shown, out));
    assert_eq!(sampled.err(), refusal("read"));
    let depth = compile_with(&|builder, shown, _| {
        let mut pass = builder.pass(name_key("depth"));
        pass.depth(shown, LoadAction::Clear([1.0; 4]), StoreAction::Store, true);
        pass.record(Box::new(Nothing));
    });
    assert_eq!(depth.err(), refusal("depth"));
    let form = compile_with(&|builder, shown, out| {
        clear(builder, "paint", shown);
        copy(builder, "send", shown, out);
    })?;
    assert_eq!(replay(&form), []);
    Ok(())
}

/// The form of `set` under every API, replayed for every set of the passes an image may skip.
fn right_whatever_is_skipped(set: &PassSet) -> Result<(), RenderGraphError> {
    for api in [ApiFamily::Metal, ApiFamily::Vulkan, ApiFamily::D3d12] {
        for cuts in [CutsMode::Precise, CutsMode::Coarse] {
            let input = CompileInput { cuts, ..input(api) };
            let form = compile(core::slice::from_ref(set), &input, &Texels)?;
            let findings = replay_every_skip(&form, MOST_REASONS);
            assert!(findings.is_empty(), "{api:?} {cuts:?}: {findings:?}");
        }
    }
    Ok(())
}

/// Fixed (test): the most reasons to skip whose every set is played: two to that power.
const MOST_REASONS: usize = 7;

/// An optional pass drawn over the output is the last to touch it: switched off, the output still
/// leaves in the layout of its use outside, and the image after finds it there. Fault seen failing:
/// the leave of the output posed by the pass skipped alone, the output left a colour target.
#[test]
fn an_output_leaves_right_without_its_last_optional_pass() -> Result<(), RenderGraphError> {
    let mut builder = PassSetBuilder::new(ContributionId(1), 0);
    let out = output(&mut builder);
    clear(&mut builder, "base", out);
    let mut over = builder.pass(name_key("over"));
    over.color(out, LoadAction::Load, StoreAction::Store);
    over.optional();
    over.record(Box::new(Nothing));
    let set = builder.finish()?;
    right_whatever_is_skipped(&set)?;
    let form = compiled(set, &input(ApiFamily::Vulkan))?;
    let leaves = form.exit_at(position(&form, "base")).iter();
    let presented = leaves
        .filter(|cut| {
            matches!(
                cut,
                FormCut::Layout {
                    to: Layout::Present,
                    ..
                }
            )
        })
        .count();
    assert_eq!(presented, 1, "the base alone gives a right output");
    Ok(())
}

/// A texture drawn at each image, exported, and read last by an optional pass; one kept from one
/// image to the next, its writer at rest while a pass reads it. Fault seen failing: the export left
/// a colour target when its reader is skipped, the reader of the kept one leaving from the layout of
/// a write that never ran.
#[test]
fn a_kept_texture_is_right_whichever_pass_rests() -> Result<(), RenderGraphError> {
    for (rests, reads_last) in [(false, true), (true, false), (true, true)] {
        let mut builder = PassSetBuilder::new(ContributionId(1), 0);
        let out = output(&mut builder);
        let view = builder.texture(name_key("view"), &whole(TextureFormat::Rgba8Unorm));
        builder.export_texture(view, Use::CopySource)?;
        let mut draw = builder.pass(name_key("draw"));
        draw.color(view, LoadAction::Clear([0.0; 4]), StoreAction::Store);
        if rests {
            draw.keeps_output();
        }
        draw.record(Box::new(Nothing));
        clear(&mut builder, "base", out);
        let mut show = builder.pass(name_key("show"));
        show.sample(view, ReadStage::Fragment, None);
        show.color(out, LoadAction::Load, StoreAction::Store);
        if reads_last {
            show.optional();
        }
        show.record(Box::new(Nothing));
        right_whatever_is_skipped(&builder.finish()?)?;
    }
    Ok(())
}

/// An optional pass that changes the layout of a transient between two passes that always run, the
/// first a compute pass whose writes the last must see. Fault seen failing: the last pass leaving
/// from the layout of the pass skipped, and waiting for that pass alone.
#[test]
fn a_transient_is_right_without_the_pass_between() -> Result<(), RenderGraphError> {
    for writes in [false, true] {
        let mut builder = PassSetBuilder::new(ContributionId(1), 0);
        let out = output(&mut builder);
        let scene = builder.texture(name_key("scene"), &whole(TextureFormat::Rgba8Unorm));
        let mut make = builder.pass(name_key("make"));
        let token = make.storage_write(scene, ReadStage::Compute, None);
        make.full_write(token.token());
        make.record(Box::new(Nothing));
        clear(&mut builder, "base", out);
        let mut between = builder.pass(name_key("between"));
        if writes {
            between.color(scene, LoadAction::Load, StoreAction::Store);
        } else {
            between.sample(scene, ReadStage::Fragment, None);
            between.color(out, LoadAction::Load, StoreAction::Store);
        }
        between.optional();
        between.record(Box::new(Nothing));
        let mut last = builder.pass(name_key("last"));
        last.copy_from(DeclaredResource::Texture(scene));
        last.copy_to(DeclaredResource::Texture(out));
        last.record(Box::new(Nothing));
        // A pass between that writes the scene has the last pass in its group: refused elsewhere
        // when nothing else writes the output, right here for the base does.
        right_whatever_is_skipped(&builder.finish()?)?;
    }
    Ok(())
}
