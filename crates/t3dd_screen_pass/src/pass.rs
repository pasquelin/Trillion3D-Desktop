//! The final pass of one output, declared in the contribution of whoever produces the image (PF.5),
//! and what it records at each image (PF.7, PF.9, PF.11).
//!
//! The source is in linear light, in the space its producer says. The pass writes the whole output:
//! the values cleaned, brought to linear sRGB, softened by the tone curve, encoded for the screen,
//! dithered. The copy of the output to the screen stays `present`'s.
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
use t3dd_present::{DRAWN_OUTPUT, OutputCounters, OutputShared, ToneCurve};
use t3dd_render_graph::{
    CurrentTextures, DeclaredTexture, DeclaredTextureDesc, Extent, ImageFacts, ImportedTexture,
    OutputExtent, PassContext, PassRecord, PassSetBuilder, ReadStage, RecordFault, Stamp, Use,
    UseToken,
};

use crate::error::ScreenPassError;
use crate::shaders::generated::FinalPassPush;
use crate::shaders::{FLAG_DITHER, FLAG_EXACT_READ, FLAG_NEUTRAL_CURVE};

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
    pub(crate) sampler: SamplerIndex,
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
        self.draw(set, (source, space), output, Some(output));
        Ok(())
    }

    /// Declares the pass in `set` for a window whose interface is painted by the processor: it writes
    /// a texture of the graph, given back, encoded for the screen, for
    /// `t3dd_present::declare_painted`, which copies it under the interface. The source is read texel
    /// for pixel from its first corner: the part it draws there is at that corner of the texture.
    ///
    /// # Errors
    ///
    /// Those of [`Self::declare`].
    pub fn declare_under_interface(
        self,
        set: &mut PassSetBuilder,
        texture: DeclaredTexture,
        color_space: ColorSpace,
    ) -> Result<DeclaredTexture, ScreenPassError> {
        let space = SourceSpace::of(color_space)?;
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
        self.draw(set, (source, space), drawn, None);
        Ok(drawn)
    }

    /// Declares the pass that writes `target`; `output` is the output of the window when it is it.
    fn draw(
        self,
        set: &mut PassSetBuilder,
        (source, space): (ScreenSource, SourceSpace),
        target: DeclaredTexture,
        output: Option<DeclaredTexture>,
    ) {
        let mut pass = set.pass(FINAL_PASS);
        let read = pass
            .sample(source.texture, ReadStage::Fragment, None)
            .token();
        let written = pass
            .color(target, LoadAction::DontCare, StoreAction::Store)
            .token();
        pass.full_write(written).pipeline(self.pipeline);
        if output.is_some() {
            // Nothing new, nothing drawn: the output keeps its image, presented again when asked.
            pass.optional().keeps_output();
        }
        pass.record(Box::new(FinalPass {
            shared: self.output,
            format: self.format,
            pipeline: self.pipeline,
            sampler: self.sampler,
            space,
            extent: source.extent,
            output,
            read,
            written,
        }));
    }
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
    sampler: SamplerIndex,
    space: SourceSpace,
    extent: SourceExtent,
    /// The output of the window, as the contribution imports it; `None` for a texture of the graph.
    output: Option<DeclaredTexture>,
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

    /// The part of the source drawn at the image of `facts`.
    fn source_size(&self, facts: &ImageFacts) -> [u32; EXTENT_AXES] {
        match &self.extent {
            SourceExtent::Output => facts.extent(),
            SourceExtent::Published(extent) => extent.read(),
        }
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
        stamp_of(
            self.flags(),
            self.space.rank,
            self.source_size(image),
            self.sampler,
        )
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
        push.set_sampler(self.sampler);
        ctx.set_pipeline(self.pipeline)
            .map_err(|error| fault(error.code()))?;
        ctx.recorder()
            .push_data(bytemuck::bytes_of(&push))
            .map_err(|error| fault(error.code()))?;
        ctx.recorder().draw(&TRIANGLE);
        Ok(())
    }
}
