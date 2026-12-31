//! The final pass of one output, declared in the contribution of whoever produces the image (PF.5),
//! and what it records at each image (PF.7, PF.9, PF.11).
//!
//! The source is in linear light, in the space its producer says. The pass writes the whole output:
//! the values cleaned, brought to linear sRGB, softened by the tone curve, encoded for the screen,
//! dithered. The copy of the output to the screen stays `present`'s.
//!
//! Under an interface painted by the processor, the same pass lays over the view what the interface
//! shows there, one draw per rectangle, blended: no pass, no copy and no texture of the view more.
//!
//! An image reads three atomic words (the curve and the dither, the extent of the source, the cell of
//! the output), writes 80 bytes and draws one triangle. Nothing is allocated, nothing is waited for;
//! when none of them moved, the pass is skipped and the output is presented again as it is.

use std::sync::Arc;

use t3dd_base::mix::{mix_into, split_mix};
use t3dd_base::{ColorSpace, ErrorCode, HasErrorCode as _, NameKey, PERMILLE_U32, TransferCurve};
use t3dd_gpu::{
    DrawArgs, EXTENT_AXES, LoadAction, PipelineId, SamplerIndex, StoreAction, TextureFormat,
};
use t3dd_math::{AXES, Mat3, VEC4_AXES};
use t3dd_present::{
    Area, DRAWN_OUTPUT, OutputCounters, OutputShared, ToneCurve, ViewPlace, declare_covers,
};
use t3dd_render_graph::{
    CurrentTextures, DeclaredTexture, DeclaredTextureDesc, Extent, ImageFacts, ImportedTexture,
    OutputExtent, PassContext, PassRecord, PassSetBuilder, ReadStage, RecordFault, Stamp, Use,
    UseToken,
};

use crate::error::ScreenPassError;
use crate::shaders::generated::{CoverPush, FinalPassPush};
use crate::shaders::{FLAG_DITHER, FLAG_EXACT_READ, FLAG_NEUTRAL_CURVE};
use crate::state::Stretched;

/// Fixed (format): the name of the pass, as `render_graph.pass.list` says it.
pub const FINAL_PASS: NameKey = match NameKey::new("present_final") {
    Ok(key) => key,
    Err(_) => panic!("`present_final` is a name key"),
};

/// Fixed (format): the texture of the graph the pass writes for a window painted by the processor.
const UNDER_INTERFACE: NameKey = match NameKey::new("present_view_drawn") {
    Ok(key) => key,
    Err(_) => panic!("`present_view_drawn` is a name key"),
};

/// Fixed (math): the one triangle that covers the output, its three corners made by the shader.
pub(crate) const TRIANGLE: DrawArgs = DrawArgs {
    vertex_count: 3,
    instance_count: 1,
    first_vertex: 0,
    first_instance: 0,
};

/// Fixed (math): the two triangles of a rectangle, their corners made by the shader.
pub(crate) const RECTANGLE: DrawArgs = DrawArgs {
    vertex_count: 6,
    ..TRIANGLE
};

/// Fixed (math): the side of the clip space, from -1 to 1.
const CLIP_SPAN: f32 = 2.0;

/// Fixed (standard): the light of a white sheet in the standard range.
const SDR_PAPER_WHITE: f32 = 1.0;

/// Fixed (format): the bits of a side of the source in the stamp.
const SIDE_BITS: u32 = 24;
/// Fixed (format): the mask of a side in the stamp.
const SIDE_MASK: u64 = (1 << SIDE_BITS) - 1;
/// Fixed (format): the bits of the flags in the stamp.
const FLAG_BITS: u32 = 4;
/// Fixed (format): the bits of the rank of the space in the stamp.
const SPACE_BITS: u32 = 8;

/// The part of the source its producer drew for an image: a source may be larger than what is drawn
/// in it.
#[derive(Clone, Debug)]
pub enum SourceExtent {
    /// As large as the output of the graph at that image.
    Output,
    /// What the producer publishes, read once per image.
    Published(OutputExtent),
}

/// The image a final pass shows.
#[derive(Clone, Debug)]
pub struct ScreenSource {
    /// The texture, as the contribution of the producer declares it.
    pub texture: DeclaredTexture,
    /// Its space of colour: a linear one the engine knows.
    pub color_space: ColorSpace,
    /// The part of it drawn, from its first corner.
    pub extent: SourceExtent,
}

/// The final pass of one output, planned for the format the output has now: its pipeline is made.
/// Given by `ScreenPass::plan`, off the image.
#[derive(Debug)]
pub struct ScreenPassPlan {
    pub(crate) output: Arc<OutputShared>,
    pub(crate) format: TextureFormat,
    pub(crate) pipeline: PipelineId,
    /// What lays the covers of a view; `None` for an output nobody painted then.
    pub(crate) covers: Option<PipelineId>,
    pub(crate) samplers: Stretched<SamplerIndex>,
}

impl ScreenPassPlan {
    /// Declares the pass in `set`, the contribution of the producer of `source`, after the passes
    /// that draw it. It imports the output of the window, under `t3dd_present::DRAWN_OUTPUT`, and
    /// leaves it ready to be copied to the screen.
    ///
    /// A contribution holds one final pass, and so does a window: a second one is refused by the
    /// graph (`render_graph.name_taken`).
    ///
    /// # Errors
    ///
    /// `screen_pass.color_space_unserved`, nothing declared: a source that is not in linear light, or
    /// in a space a project named.
    pub fn declare(
        self,
        set: &mut PassSetBuilder,
        source: ScreenSource,
    ) -> Result<(), ScreenPassError> {
        let space = SourceSpace::of(source.color_space)?;
        let output = set.import_texture(
            DRAWN_OUTPUT,
            ImportedTexture::Current(self.output.output_cell().clone()),
            Use::CopySource,
            Use::CopySource,
        );
        self.draw(set, (source, space), Target::Output(output));
        Ok(())
    }

    /// Declares the pass in `set` for a window whose interface is painted by the processor: it writes
    /// a texture of the graph, given back, encoded for the screen, for
    /// `t3dd_present::declare_painted`, which copies it under the interface. The source is read texel
    /// for pixel from its first corner: the part it draws there is at that corner of the texture.
    ///
    /// What the interface shows over the view (`t3dd_present::ViewPlace::over`) is laid over it
    /// there, blended by the opacity of each pixel: the pass that sends it
    /// (`t3dd_present::declare_covers`) is declared here too.
    ///
    /// # Errors
    ///
    /// Those of [`Self::declare`]; `screen_pass.not_ready` for a plan made before the output had a
    /// painter.
    pub fn declare_under_interface(
        self,
        set: &mut PassSetBuilder,
        texture: DeclaredTexture,
        color_space: ColorSpace,
    ) -> Result<DeclaredTexture, ScreenPassError> {
        let space = SourceSpace::of(color_space)?;
        let pipeline = self.covers.ok_or(ScreenPassError::NotReady)?;
        // A texture just made by this set, exported once: nothing for the graph to refuse.
        let painted = declare_covers(set, &self.output, self.format)
            .map_err(|_| ScreenPassError::NotReady)?;
        let drawn = set.texture(
            UNDER_INTERFACE,
            &DeclaredTextureDesc {
                extent: Extent::OutputScaled {
                    permille: PERMILLE_U32,
                },
                format: self.format,
                mips: 1,
                layers: 1,
                samples: 1,
            },
        );
        let source = ScreenSource {
            texture,
            color_space,
            extent: SourceExtent::Output,
        };
        let target = Target::UnderInterface {
            drawn,
            painted,
            pipeline,
        };
        self.draw(set, (source, space), target);
        Ok(drawn)
    }

    /// Declares the pass that writes `target`.
    fn draw(
        self,
        set: &mut PassSetBuilder,
        (source, space): (ScreenSource, SourceSpace),
        target: Target,
    ) {
        let (target, output, over) = match target {
            Target::Output(output) => (output, Some(output), None),
            Target::UnderInterface {
                drawn,
                painted,
                pipeline,
            } => (drawn, None, Some((painted, pipeline))),
        };
        let mut pass = set.pass(FINAL_PASS);
        let read = pass
            .sample(source.texture, ReadStage::Fragment, None)
            .token();
        let written = pass
            .color(target, LoadAction::DontCare, StoreAction::Store)
            .token();
        pass.full_write(written).pipeline(self.pipeline);
        let covers = over.map(|(painted, pipeline)| Covers {
            pipeline,
            read: pass.sample(painted, ReadStage::Fragment, None).token(),
        });
        if let Some(covers) = &covers {
            pass.pipeline(covers.pipeline);
        }
        if output.is_some() {
            // Nothing new, nothing drawn: the output keeps its image, presented again when asked.
            pass.optional().keeps_output();
        }
        pass.record(Box::new(FinalPass {
            shared: self.output,
            format: self.format,
            pipeline: self.pipeline,
            samplers: self.samplers,
            space,
            extent: source.extent,
            output,
            covers,
            read,
            written,
        }));
    }
}

/// Where a final pass draws.
enum Target {
    /// The output of the window, as the contribution imports it.
    Output(DeclaredTexture),
    /// The texture `drawn` of the graph, the covers of `painted` laid over it by `pipeline`.
    UnderInterface {
        drawn: DeclaredTexture,
        painted: DeclaredTexture,
        pipeline: PipelineId,
    },
}

/// What lays the interface over the view.
struct Covers {
    pipeline: PipelineId,
    /// The read of the texture that holds what the interface shows.
    read: UseToken,
}

/// The space of a source, read once as the pass is declared.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct SourceSpace {
    /// Its rank among the spaces the engine knows.
    rank: u8,
    /// The matrix to linear sRGB, by lines, each padded to four parts.
    to_srgb: [[f32; VEC4_AXES]; AXES],
}

impl SourceSpace {
    /// The space `color_space`, refused when it is not linear or not known.
    pub(crate) fn of(color_space: ColorSpace) -> Result<Self, ScreenPassError> {
        let refused = ScreenPassError::ColorSpaceUnserved { color_space };
        let rank = ColorSpace::KNOWN
            .iter()
            .position(|known| *known == color_space)
            .and_then(|rank| u8::try_from(rank).ok())
            .ok_or(refused)?;
        let linear = color_space
            .data()
            .is_some_and(|data| data.transfer == TransferCurve::Linear);
        if !linear {
            return Err(refused);
        }
        let matrix = t3dd_math::color_space::linear_matrix(color_space, ColorSpace::LinearSrgb)
            .ok_or(refused)?;
        Ok(Self {
            rank,
            to_srgb: lines_of(matrix),
        })
    }
}

/// The lines of `matrix`, each padded with a zero.
fn lines_of(matrix: Mat3) -> [[f32; VEC4_AXES]; AXES] {
    let [x, y, z] = [matrix.x_axis, matrix.y_axis, matrix.z_axis].map(t3dd_math::Vec3::to_array);
    core::array::from_fn(|line| [x[line], y[line], z[line], 0.0])
}

/// The code of the final pass.
struct FinalPass {
    shared: Arc<OutputShared>,
    /// The format its pipeline writes.
    format: TextureFormat,
    pipeline: PipelineId,
    samplers: Stretched<SamplerIndex>,
    space: SourceSpace,
    extent: SourceExtent,
    /// The output of the window, as the contribution imports it; `None` for a texture of the graph.
    output: Option<DeclaredTexture>,
    covers: Option<Covers>,
    /// Its read of the source.
    read: UseToken,
    /// Its write of the output.
    written: UseToken,
}

impl FinalPass {
    /// The flags the settings of the output give now.
    fn flags(&self) -> u32 {
        let curve = match self.shared.tone_curve() {
            ToneCurve::Neutral => FLAG_NEUTRAL_CURVE,
            ToneCurve::None => 0,
        };
        let dither = if self.shared.dithers() {
            FLAG_DITHER
        } else {
            0
        };
        curve | dither
    }

    /// The sampler of a stretched read, by the filter the setting of the output asks now.
    fn sampler(&self) -> SamplerIndex {
        self.samplers.of(self.shared.stretch_filter())
    }

    /// The part of the source drawn at the image of `facts`.
    fn source_size(&self, facts: &ImageFacts) -> [u32; EXTENT_AXES] {
        match &self.extent {
            SourceExtent::Output => facts.extent(),
            SourceExtent::Published(extent) => extent.read(),
        }
    }

    /// Lays each rectangle the interface shows over the view, in the target of the image.
    fn lay_covers(&self, ctx: &mut PassContext<'_>, covers: &Covers) -> Result<(), RecordFault> {
        let Some(view) = self.shared.view_place() else {
            return Ok(());
        };
        if view.covers().is_empty() {
            return Ok(());
        }
        ctx.set_pipeline(covers.pipeline)
            .map_err(|error| RecordFault { code: error.code() })?;
        // A texture of the graph has the extent its form was made for, not that of the image.
        let target = ctx.facts().capacity();
        let painted = ctx.bind(covers.read);
        let mut laid = Ok(());
        view.over(&mut |part| {
            if laid.is_err() {
                return;
            }
            let mut push = cover_push(&view, part, target);
            push.set_painted(painted);
            laid = ctx.recorder().push_data(bytemuck::bytes_of(&push));
            ctx.recorder().draw(&RECTANGLE);
        });
        laid.map_err(|error| RecordFault { code: error.code() })
    }
}

/// The block of pushed data that lays `part`, a rectangle of the window over `view`, in a target of
/// `target` pixels whose first one is the corner of the view. The caller writes the index of the
/// painted texture.
pub(crate) fn cover_push(
    view: &ViewPlace,
    part: Area,
    [width, height]: [u32; EXTENT_AXES],
) -> CoverPush {
    let corner = [view.area().x, view.area().y];
    // From -1 at the first edge of the target to 1 at its last one.
    let along = |edge: u32, side: u32| CLIP_SPAN * edge as f32 / side.max(1) as f32 - 1.0;
    let [left, top] = [part.x - corner[0], part.y - corner[1]];
    CoverPush {
        edges: [
            along(left, width),
            -along(top, height),
            along(left + part.w, width),
            -along(top + part.h, height),
        ],
        corner,
        ..CoverPush::default()
    }
}

/// The stamp of what a recording depends on besides the graph: the flags, the space and the drawn
/// part of the source, each in its bits, then the case of the sampler: its commands name it. The
/// bits are mixed before the case joins them, which is added: the next case never passes for the next
/// flag. A mix equal to `Stamp::ALWAYS`, one in 2^64, only records again.
pub(crate) fn stamp_of(
    flags: u32,
    space: u8,
    [width, height]: [u32; EXTENT_AXES],
    sampler: SamplerIndex,
) -> Stamp {
    let side = |side: u32| u64::from(side) & SIDE_MASK;
    let sizes = (side(height) << SIDE_BITS) | side(width);
    let read = (((sizes << SPACE_BITS) | u64::from(space)) << FLAG_BITS) | u64::from(flags);
    Stamp(mix_into(split_mix(read), u64::from(sampler.0)))
}

/// The block of pushed data of an image: `flags` of the settings, the source drawn over
/// `source_size` texels, the output of `output_size` pixels, which it always covers whole. The caller
/// writes the indices of the source and of its sampler.
pub(crate) fn push_of(
    space: &SourceSpace,
    flags: u32,
    source_size: [u32; EXTENT_AXES],
    output_size: [u32; EXTENT_AXES],
) -> FinalPassPush {
    // A part of the source of no texel is read as its first one: never a division by the output's.
    let source_size = source_size.map(|side| side.max(1));
    let exact = if source_size == output_size {
        FLAG_EXACT_READ
    } else {
        0
    };
    let [to_srgb_red, to_srgb_green, to_srgb_blue] = space.to_srgb;
    FinalPassPush {
        to_srgb_red,
        to_srgb_green,
        to_srgb_blue,
        source_scale: core::array::from_fn(|axis| {
            source_size[axis] as f32 / output_size[axis].max(1) as f32
        }),
        source_size,
        flags: flags | exact,
        paper_white: SDR_PAPER_WHITE,
        ..FinalPassPush::default()
    }
}

impl PassRecord for FinalPass {
    fn stamp(&self, image: &ImageFacts) -> Stamp {
        let drawn = stamp_of(
            self.flags(),
            self.space.rank,
            self.source_size(image),
            self.sampler(),
        );
        if self.covers.is_some() {
            // The rectangles laid; what they hold is a content the graph follows.
            Stamp(mix_into(drawn.0, self.shared.view_placed()))
        } else {
            drawn
        }
    }

    /// Due when the output is there, in the format the pipeline writes. In another one, counted, the
    /// window keeps its image until the producer plans again: never a wrong picture.
    fn due(&self, _image: &ImageFacts, current: &CurrentTextures<'_>) -> bool {
        let Some(output) = self.output else {
            return true;
        };
        let Some(output) = current.get(output) else {
            return false;
        };
        let same = output.format == self.format;
        if !same {
            OutputCounters::count(&self.shared.counters.format_mismatch);
        }
        same
    }

    fn record(
        &self,
        ctx: &mut PassContext<'_>,
        _items: core::ops::Range<u32>,
    ) -> Result<(), RecordFault> {
        let fault = |code: ErrorCode| RecordFault { code };
        let written = match self.output {
            // Never recorded without its output: not due then.
            Some(_) => {
                ctx.current(self.written)
                    .ok_or_else(|| fault(t3dd_render_graph::codes::UNKNOWN_RESOURCE))?
                    .extent
            }
            None => ctx.facts().extent(),
        };
        let mut push = push_of(
            &self.space,
            self.flags(),
            self.source_size(ctx.facts()),
            written,
        );
        push.set_source(ctx.bind(self.read));
        push.set_sampler(self.sampler());
        ctx.set_pipeline(self.pipeline)
            .map_err(|error| fault(error.code()))?;
        ctx.recorder()
            .push_data(bytemuck::bytes_of(&push))
            .map_err(|error| fault(error.code()))?;
        ctx.recorder().draw(&TRIANGLE);
        match &self.covers {
            Some(covers) => self.lay_covers(ctx, covers),
            None => Ok(()),
        }
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::test_support::{handle_at, name_key};
    use t3dd_platform::WindowId;
    use t3dd_render_graph::ContributionId;

    use super::*;

    /// A view that moves, or a cover of it, has its pass recorded again, whatever its covers hold: the
    /// rectangles laid are in its commands. Fault to be seen: the place left out of the stamp, a bar
    /// that closes still drawn.
    #[test]
    fn a_view_placed_again_is_drawn_again() {
        let shared = Arc::new(OutputShared::new(WindowId::from_raw(handle_at(0))));
        let mut set = PassSetBuilder::new(ContributionId(1), 1);
        let texture = set.import_texture(
            name_key("test_source"),
            ImportedTexture::Current(shared.output_cell().clone()),
            Use::CopySource,
            Use::CopySource,
        );
        let mut pass = set.pass(FINAL_PASS);
        let token = pass.sample(texture, ReadStage::Fragment, None).token();
        let pipeline = PipelineId::from_raw(handle_at(1));
        let space = SourceSpace::of(ColorSpace::LinearSrgb)
            .unwrap_or_else(|error| panic!("a linear space: {error}"));
        let drawn = FinalPass {
            shared: Arc::clone(&shared),
            format: TextureFormat::Bgra8Unorm,
            pipeline,
            samplers: Stretched {
                smooth: SamplerIndex(0),
                sharp: SamplerIndex(1),
            },
            space,
            extent: SourceExtent::Output,
            output: None,
            covers: Some(Covers {
                pipeline,
                read: token,
            }),
            read: token,
            written: token,
        };
        let stamp = || drawn.stamp(&ImageFacts::default());
        t3dd_present::test_support::place_view(&shared, Area::new(0, 0, 8, 8));
        let first = stamp();
        assert_eq!(stamp(), first, "nothing moved");
        t3dd_present::test_support::place_view(&shared, Area::new(2, 0, 8, 8));
        assert_ne!(stamp(), first, "moved");
    }
}
