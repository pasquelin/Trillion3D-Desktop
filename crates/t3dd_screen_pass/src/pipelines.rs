//! The pipelines of the final pass: one per profile and format, asked while the game loads and
//! never after (PF.8); and, per format of the standard range, the one that lays what a painted
//! interface shows over a view, which no shipped game holds.
//!
//! The table is read and moved at points of service only. A profile no output takes yet keeps its
//! line, blocked: it is written, said, and never created.

use t3dd_base::{ErrorCode, HasErrorCode as _};
use t3dd_gpu::{GpuDevice, OwnerHead, OwnerKey, PipelineId, PipelineState, TextureFormat};
use t3dd_present::{FinalProfile, SDR_FORMATS};
use t3dd_shader::{AxisValues, Need, PipelineQuality, RecipeDecl, ShaderError, ShaderSystem};

use crate::error::ScreenPassError;
use crate::shaders::generated::{
    SCREEN_PASS_COVER_BGRA8, SCREEN_PASS_COVER_RGBA8, SCREEN_PASS_FINAL_BGRA8,
    SCREEN_PASS_FINAL_RGBA8, SCREEN_PASS_FINAL_RGBA16F,
};

/// Fixed (structure): the owner of the pipelines of the pass in `shader`, the one of its module.
pub(crate) const OWNER: OwnerKey = OwnerKey::new(OwnerHead::ScreenPass, 0);

/// Fixed (format): the format the profiles of a high range are tried in, off screen, until the
/// outputs of a high range name theirs.
const HIGH_RANGE_FORMAT: TextureFormat = TextureFormat::Rgba16Float;

/// Where the pipelines come from: the module `shader` and its device, or what a test gives.
pub(crate) trait Supply {
    /// The pipeline of `values` of `recipe`, asked for the loading: that one, never a fallback,
    /// which would draw other colours.
    fn prepare(
        &mut self,
        recipe: &RecipeDecl,
        values: AxisValues,
    ) -> Result<PipelineId, ShaderError>;

    /// What `pipeline` is now.
    fn state(&self, pipeline: PipelineId) -> PipelineState;

    /// Whether the loading ended: what no package gave by then is absent.
    fn loading_done(&self) -> bool;
}

/// The module `shader`, serving one device.
pub(crate) struct Shaders<'a> {
    pub(crate) system: &'a mut ShaderSystem,
    pub(crate) device: &'a GpuDevice,
    /// Whether `shader` said it does not serve that device yet.
    pub(crate) unserved: bool,
}

impl Supply for Shaders<'_> {
    fn prepare(
        &mut self,
        recipe: &RecipeDecl,
        values: AxisValues,
    ) -> Result<PipelineId, ShaderError> {
        let id = self.system.declare(recipe)?;
        let resolved = self
            .system
            .request(self.device, id, values, Need::ForLoad, OWNER)
            .inspect_err(|error| self.unserved |= *error == ShaderError::NoDevice)?;
        match resolved.quality {
            PipelineQuality::Specialized => Ok(resolved.pipeline),
            PipelineQuality::Branching | PipelineQuality::Neutral => Err(ShaderError::NotPrepared),
        }
    }

    fn state(&self, pipeline: PipelineId) -> PipelineState {
        self.device.pipeline_state(pipeline)
    }

    fn loading_done(&self) -> bool {
        self.device.loading_done()
    }
}

/// Where the pipeline of one line stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum LineState {
    /// No package gives its recipe yet, or its creation waits for a place.
    Waiting,
    /// Its creation runs.
    Asked(PipelineId),
    /// It draws.
    Ready(PipelineId),
    /// The loading ended and no package gave its recipe.
    Absent,
    /// Refused, by this code.
    Refused(ErrorCode),
    /// Its profile is closed: never asked.
    Blocked,
}

impl LineState {
    /// Its name, as `screen_pass.status` says it.
    pub(crate) const fn name(self) -> &'static str {
        match self {
            Self::Waiting | Self::Asked(_) => "waiting",
            Self::Ready(_) => "ready",
            Self::Absent | Self::Refused(_) => "refused",
            Self::Blocked => "blocked",
        }
    }

    /// Why nothing can be drawn with it; `None` once it draws.
    pub(crate) const fn refusal(self) -> Option<ScreenPassError> {
        match self {
            Self::Ready(_) => None,
            Self::Waiting | Self::Asked(_) => Some(ScreenPassError::NotReady),
            Self::Absent => Some(ScreenPassError::ShaderAbsent),
            Self::Refused(cause) => Some(ScreenPassError::PipelineRefused { cause }),
            Self::Blocked => Some(ScreenPassError::ProfileBlocked),
        }
    }

    /// Whether it will not draw unless something is done: what the event of the module says.
    const fn unavailable(self) -> bool {
        matches!(self, Self::Absent | Self::Refused(_))
    }
}

/// What a pipeline of the pass draws.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Draws {
    /// The image of the engine.
    View,
    /// What a painted interface shows over it.
    Covers,
}

/// One pipeline of the pass.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Line {
    pub(crate) draws: Draws,
    pub(crate) profile: FinalProfile,
    pub(crate) format: TextureFormat,
    recipe: &'static RecipeDecl,
    pub(crate) state: LineState,
}

impl Line {
    fn new(profile: FinalProfile, format: TextureFormat) -> Option<Self> {
        Some(Self {
            draws: Draws::View,
            profile,
            format,
            recipe: recipe_for(format)?,
            state: Self::first_state(profile),
        })
    }

    /// The line that lays the covers of a view in an output of `format`.
    fn covers(format: TextureFormat) -> Option<Self> {
        Some(Self {
            draws: Draws::Covers,
            recipe: cover_recipe_for(format)?,
            ..Self::new(FinalProfile::Sdr, format)?
        })
    }

    /// Its state before anything is asked.
    const fn first_state(profile: FinalProfile) -> LineState {
        if profile.blocked().is_some() {
            LineState::Blocked
        } else {
            LineState::Waiting
        }
    }

    /// Its value of the axis `profile`: 0, the standard range, for a recipe without that axis.
    fn values(&self) -> AxisValues {
        AxisValues(self.profile.wide_word())
    }

    /// Its state now: what draws and what is closed stay; a creation is read; everything else is
    /// asked again, since a package may have come.
    fn next(&self, supply: &mut dyn Supply) -> LineState {
        let pipeline = match self.state {
            LineState::Ready(_) | LineState::Blocked => return self.state,
            LineState::Asked(pipeline) => pipeline,
            LineState::Waiting | LineState::Absent | LineState::Refused(_) => {
                match supply.prepare(self.recipe, self.values()) {
                    Ok(pipeline) => pipeline,
                    // The device not served by `shader` yet, or the table of the layer full: asked
                    // again at a next service, which a pipeline given back asks.
                    Err(ShaderError::NoDevice | ShaderError::PipelinesFull) => {
                        return LineState::Waiting;
                    }
                    Err(ShaderError::UnknownRecipe | ShaderError::NotPrepared)
                        if !supply.loading_done() =>
                    {
                        return LineState::Waiting;
                    }
                    Err(ShaderError::UnknownRecipe) => return LineState::Absent,
                    Err(error) => return LineState::Refused(error.code()),
                }
            }
        };
        match supply.state(pipeline) {
            PipelineState::Pending => LineState::Asked(pipeline),
            PipelineState::Ready => LineState::Ready(pipeline),
            PipelineState::Failed { error } => LineState::Refused(error.code()),
        }
    }
}

/// The recipe that writes `format`; `None` for a format the pass does not write.
pub(crate) fn recipe_for(format: TextureFormat) -> Option<&'static RecipeDecl> {
    match format {
        TextureFormat::Bgra8Unorm => Some(&SCREEN_PASS_FINAL_BGRA8),
        TextureFormat::Rgba8Unorm => Some(&SCREEN_PASS_FINAL_RGBA8),
        HIGH_RANGE_FORMAT => Some(&SCREEN_PASS_FINAL_RGBA16F),
        _ => None,
    }
}

/// The recipe that lays the covers of a view in `format`; `None` for a format no painter writes.
pub(crate) fn cover_recipe_for(format: TextureFormat) -> Option<&'static RecipeDecl> {
    match format {
        TextureFormat::Bgra8Unorm => Some(&SCREEN_PASS_COVER_BGRA8),
        TextureFormat::Rgba8Unorm => Some(&SCREEN_PASS_COVER_RGBA8),
        _ => None,
    }
}

/// What a line says when it stops drawing, or never will: its format and the code.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Unavailable {
    pub(crate) format: TextureFormat,
    pub(crate) code: ErrorCode,
}

/// The pipelines of the pass on one device.
#[derive(Debug)]
pub(crate) struct Pipelines {
    lines: Vec<Line>,
}

impl Pipelines {
    /// Every line, nothing asked yet: the standard range in each format of an output, then the
    /// closed profiles, then the covers in each format of the standard range.
    pub(crate) fn new() -> Self {
        let standard = SDR_FORMATS
            .into_iter()
            .map(|format| (FinalProfile::Sdr, format));
        let closed = FinalProfile::ALL
            .iter()
            .filter(|profile| **profile != FinalProfile::Sdr)
            .map(|profile| (*profile, HIGH_RANGE_FORMAT));
        Self {
            lines: standard
                .chain(closed)
                .filter_map(|(profile, format)| Line::new(profile, format))
                .chain(SDR_FORMATS.into_iter().filter_map(Line::covers))
                .collect(),
        }
    }

    /// Forgets every pipeline: another device, or none.
    pub(crate) fn forget(&mut self) {
        for line in &mut self.lines {
            line.state = Line::first_state(line.profile);
        }
    }

    /// Moves every line by what `supply` says now, telling `say` each one of a view that will not
    /// draw, once as it becomes so: those of the covers are absent of every shipped game, and the
    /// plan of a painted window says it. Without the sampler of a stretched read, refused by the
    /// code `sampler`, a pipeline made for a view draws nothing: its line is refused by that code.
    /// Whether a line moved.
    pub(crate) fn serve(
        &mut self,
        supply: &mut dyn Supply,
        sampler: Option<ErrorCode>,
        say: &mut dyn FnMut(Unavailable),
    ) -> bool {
        let mut moved = false;
        for line in &mut self.lines {
            let next = match (line.next(supply), sampler) {
                (LineState::Ready(_), Some(code)) if line.draws == Draws::View => {
                    LineState::Refused(code)
                }
                (next, _) => next,
            };
            if next == line.state {
                continue;
            }
            moved = true;
            line.state = next;
            if line.draws == Draws::View
                && next.unavailable()
                && let Some(refusal) = next.refusal()
            {
                say(Unavailable {
                    format: line.format,
                    code: refusal.code(),
                });
            }
        }
        moved
    }

    /// The pipeline of `draws` that writes `format` under `profile`.
    pub(crate) fn pipeline(
        &self,
        draws: Draws,
        profile: FinalProfile,
        format: TextureFormat,
    ) -> Result<PipelineId, ScreenPassError> {
        let wanted = (draws, profile, format);
        let line = self
            .lines
            .iter()
            .find(|line| (line.draws, line.profile, line.format) == wanted)
            .ok_or(ScreenPassError::FormatUnserved { format })?;
        match line.state {
            LineState::Ready(pipeline) => Ok(pipeline),
            state => Err(state.refusal().unwrap_or(ScreenPassError::NotReady)),
        }
    }

    /// Its lines, for the status.
    pub(crate) fn lines(&self) -> &[Line] {
        &self.lines
    }
}

/// The codes a line may be said by, for the text of the status: the code of the pass, then its
/// cause when the module `shader` or the layer gave one.
pub(crate) fn reason_of(line: &Line) -> Option<String> {
    let refusal = line.state.refusal()?;
    let code = refusal.code().as_str();
    let cause = match refusal {
        ScreenPassError::PipelineRefused { cause } => Some(cause.as_str()),
        ScreenPassError::ProfileBlocked => line.profile.blocked(),
        _ => None,
    };
    Some(match cause {
        Some(cause) => format!("{code}: {cause}"),
        None => code.to_owned(),
    })
}
