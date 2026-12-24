//! The pipelines of the render: asked while the game loads and never after
//! (`docs/specs/P3-rendu-3d-editeur-et-personnages/014-rendu-de-la-scene/003-architecture.md`
//! §3.2). Moved at points of service only; an image finds them made or declares nothing.

use t3dd_base::{ErrorCode, HasErrorCode as _};
use t3dd_gpu::{GpuDevice, OwnerHead, OwnerKey, PipelineId, PipelineState};
use t3dd_gpu_kernels::{Kernel, ScanPipelines};
use t3dd_shader::{AxisValues, Need, PipelineQuality, RecipeDecl, ShaderError, ShaderSystem};

use crate::helpers::passes::HelperPipelines;
use crate::scene::passes::ScenePipelines;
use crate::shaders::generated::{
    RENDER_APPLY_MOVES, RENDER_APPLY_STEPS, RENDER_CULL_INSTANCES, RENDER_CULL_MESHLETS,
    RENDER_GRID, RENDER_HELPERS, RENDER_RASTER_INSTANCES, RENDER_RASTER_TWO_SIDED,
    RENDER_SHADE_PLAIN, RENDER_SORT_GROUPS, RENDER_VIEW_SETUP, RENDER_WRITE_GROUPS,
    RENDER_WRITE_MESHLET_DISPATCH,
};
use crate::view::passes::ViewPipelines;

/// Fixed (structure): the owner of the pipelines of the render in `shader`.
pub(crate) const OWNER: OwnerKey = OwnerKey::new(OwnerHead::Render, 0);

/// Fixed (structure): every recipe the render asks: its own, and those of the shared kernels it
/// records.
pub(crate) const RECIPES: [&RecipeDecl; 17] = [
    &RENDER_APPLY_MOVES,
    &RENDER_APPLY_STEPS,
    &RENDER_VIEW_SETUP,
    &RENDER_CULL_INSTANCES,
    Kernel::ScanReduce.recipe(),
    Kernel::ScanSpine.recipe(),
    Kernel::ScanDownsweep.recipe(),
    &RENDER_WRITE_MESHLET_DISPATCH,
    &RENDER_CULL_MESHLETS,
    &RENDER_WRITE_GROUPS,
    &RENDER_SORT_GROUPS,
    Kernel::ArgsEncode.recipe(),
    &RENDER_RASTER_INSTANCES,
    &RENDER_RASTER_TWO_SIDED,
    &RENDER_SHADE_PLAIN,
    &RENDER_HELPERS,
    &RENDER_GRID,
];

/// Where the pipelines come from: the module `shader` and its device, or what a test gives.
pub(crate) trait Supply {
    /// The pipeline of `recipe`, asked for the loading: that one, never a fallback.
    ///
    /// # Errors
    ///
    /// What `shader` refuses.
    fn prepare(&mut self, recipe: &RecipeDecl) -> Result<PipelineId, ShaderError>;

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
    fn prepare(&mut self, recipe: &RecipeDecl) -> Result<PipelineId, ShaderError> {
        let id = self.system.declare(recipe)?;
        let resolved = self
            .system
            .request(self.device, id, AxisValues(0), Need::ForLoad, OWNER)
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

/// Where one pipeline stands.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum LineState {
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
}

impl LineState {
    /// Its name, as `render.status` says it.
    pub const fn name(self) -> &'static str {
        match self {
            Self::Waiting | Self::Asked(_) => "waiting",
            Self::Ready(_) => "ready",
            Self::Absent | Self::Refused(_) => "refused",
        }
    }

    /// Its state now: a pipeline made stays; a creation is read; everything else is asked again,
    /// since a package may have come.
    fn next(self, recipe: &RecipeDecl, supply: &mut dyn Supply) -> Self {
        let pipeline = match self {
            Self::Ready(_) => return self,
            Self::Asked(pipeline) => pipeline,
            Self::Waiting | Self::Absent | Self::Refused(_) => match supply.prepare(recipe) {
                Ok(pipeline) => pipeline,
                Err(ShaderError::NoDevice | ShaderError::PipelinesFull) => return Self::Waiting,
                Err(ShaderError::UnknownRecipe | ShaderError::NotPrepared)
                    if !supply.loading_done() =>
                {
                    return Self::Waiting;
                }
                Err(ShaderError::UnknownRecipe) => return Self::Absent,
                Err(error) => return Self::Refused(error.code()),
            },
        };
        match supply.state(pipeline) {
            PipelineState::Pending => Self::Asked(pipeline),
            PipelineState::Ready => Self::Ready(pipeline),
            PipelineState::Failed { error } => Self::Refused(error.code()),
        }
    }
}

/// The pipelines of the render, once each is made.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Pipelines {
    /// Those of the section of the scene.
    pub scene: ScenePipelines,
    /// Those of the views.
    pub views: ViewPipelines,
    /// Those of the aids; `None` while one is missing: a view is drawn without its aids then.
    pub helpers: Option<HelperPipelines>,
}

/// The pipelines of the render on one device, in the order of `RECIPES`.
#[derive(Debug)]
pub(crate) struct PipelineTable {
    lines: [LineState; RECIPES.len()],
}

impl Default for PipelineTable {
    fn default() -> Self {
        Self {
            lines: [LineState::Waiting; RECIPES.len()],
        }
    }
}

impl PipelineTable {
    /// Moves every line by what `supply` says now. Whether one moved.
    pub(crate) fn serve(&mut self, supply: &mut dyn Supply) -> bool {
        let mut moved = false;
        for (line, recipe) in self.lines.iter_mut().zip(RECIPES) {
            let next = line.next(recipe, supply);
            moved |= next != *line;
            *line = next;
        }
        moved
    }

    /// The pipelines, once every one of the scene and of the views draws: a view with one missing would
    /// show nothing right.
    pub(crate) fn ready(&self) -> Option<Pipelines> {
        let mut made = [None; RECIPES.len()];
        for (made, line) in made.iter_mut().zip(self.lines) {
            if let LineState::Ready(pipeline) = line {
                *made = Some(pipeline);
            }
        }
        let [
            apply_moves,
            apply_steps,
            view_setup,
            cull_instances,
            reduce,
            spine,
            downsweep,
            write_meshlet_dispatch,
            cull_meshlets,
            write_groups,
            sort_groups,
            encode_draws,
            one_sided,
            two_sided,
            shade_plain,
            items,
            grid,
        ] = made;
        Some(Pipelines {
            scene: ScenePipelines {
                apply_moves: apply_moves?,
                apply_steps: apply_steps?,
            },
            views: ViewPipelines {
                view_setup: view_setup?,
                cull_instances: cull_instances?,
                spread: ScanPipelines {
                    reduce: reduce?,
                    spine: spine?,
                    downsweep: downsweep?,
                },
                write_meshlet_dispatch: write_meshlet_dispatch?,
                cull_meshlets: cull_meshlets?,
                write_groups: write_groups?,
                sort_groups: sort_groups?,
                encode_draws: encode_draws?,
                raster: [one_sided?, two_sided?],
                shade_plain: shade_plain?,
            },
            helpers: items
                .zip(grid)
                .map(|(items, grid)| HelperPipelines { items, grid }),
        })
    }

    /// Each recipe with where it stands.
    pub(crate) fn lines(&self) -> impl Iterator<Item = (&'static str, LineState)> + '_ {
        RECIPES.iter().map(|recipe| recipe.name).zip(self.lines)
    }
}

#[cfg(test)]
mod tests {
    use t3dd_base::RawHandle;

    use super::*;

    /// The packages that make the pipelines of rank under `made`.
    struct Packages {
        made: u32,
        asked: u32,
        done: bool,
    }

    impl Supply for Packages {
        fn prepare(&mut self, recipe: &RecipeDecl) -> Result<PipelineId, ShaderError> {
            self.asked += 1;
            let rank = RECIPES.iter().position(|held| held.name == recipe.name);
            let rank = t3dd_base::saturated_u32(rank.unwrap_or(usize::MAX));
            if rank < self.made {
                Ok(PipelineId::from_raw(RawHandle::new(
                    rank,
                    core::num::NonZeroU32::MIN,
                )))
            } else {
                Err(ShaderError::UnknownRecipe)
            }
        }

        fn state(&self, _pipeline: PipelineId) -> PipelineState {
            PipelineState::Ready
        }

        fn loading_done(&self) -> bool {
            self.done
        }
    }

    /// Nothing is given while a pipeline of a view is missing, and a view is given without its aids
    /// while one of theirs is; a pipeline made is never asked again; one no package gives is absent once
    /// the loading ended. Fault to see failing: a view declared with the pipelines there are; the
    /// recipes ready asked at each point of service.
    #[test]
    fn a_view_waits_for_every_pipeline() {
        /// Fixed (test): the recipes of the aids, the last ones.
        const AIDS: u32 = 2;
        let mut table = PipelineTable::default();
        let all = t3dd_base::saturated_u32(RECIPES.len());
        let mut supply = Packages {
            made: all - AIDS - 1,
            asked: 0,
            done: false,
        };
        assert!(table.serve(&mut supply));
        assert_eq!(table.ready(), None);
        supply.done = true;
        assert!(table.serve(&mut supply));
        assert_eq!(table.lines[RECIPES.len() - 1], LineState::Absent);
        supply.made = all - 1;
        assert!(table.serve(&mut supply));
        assert!(table.ready().is_some_and(|made| made.helpers.is_none()));
        supply.made = all;
        assert!(table.serve(&mut supply));
        assert!(table.ready().is_some_and(|made| made.helpers.is_some()));
        let asked = supply.asked;
        assert_eq!(asked, all + 2 * (AIDS + 1) + 1);
        assert!(!table.serve(&mut supply));
        assert_eq!(supply.asked, asked);
    }
}
